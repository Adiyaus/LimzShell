use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::{size_of, ManuallyDrop};
use std::ptr::null_mut;
use std::rc::Rc;
use std::time::Instant;

use limzshell_core::models::{
    AppLaunchStat, InstalledApp, ShellCustomizationConfig, SurfaceThemePreset,
};
use limzshell_core::os::wic::image_bytes_to_rgba;
use limzshell_core::services::controls::PowerAction;
use limzshell_core::services::search::{
    compute_frecency_score, fuzzy_search_apps, group_apps_az, normalize_stat_app_key,
};
use limzshell_core::services::stash::copy_unicode_text_to_clipboard;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{
    GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_NONE,
    D2D1_BITMAP_PROPERTIES1, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LEFT,
    VK_RETURN, VK_RIGHT, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetForegroundWindow, GetWindowLongPtrW,
    KillTimer, LoadCursorW, RegisterClassExW, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, SWP_NOACTIVATE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, WA_INACTIVE, WM_ACTIVATE, WM_CHAR, WM_DESTROY, WM_DPICHANGED,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_TIMER, WNDCLASSEXW,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::bridge::{
    CoreBridge, CORE_EVENT_INSTALLED_APPS, CORE_EVENT_WIN_SEARCH_TOGGLE, WM_APP_CORE_EVENT,
};
use crate::dock_state::PendingPowerConfirm;
use crate::dock_window::{primary_monitor_rect_and_scale, EmbeddedBodySnapshot};
use crate::gpu::{
    ensure_lazy_window_surface, is_device_lost, SharedGraphicsDevice, WindowRenderSurface,
};
use crate::icons::{draw_lucide_centered, LucideIcon};
use crate::layout::RectF;
use crate::spring::{
    compute_dock_overlay_window_pos, DockCenterAnchorSnapshot, OverlayMorphPhase,
    OverlayMorphState, MAX_DT_SECS,
};
use crate::theme::{Rgba, ThemePalette};
use crate::window::{
    apply_window_region, compute_dock_overlay_region_rects, decode_lparam_coords, RegionRect,
};

const SEARCH_CLASS_NAME: PCWSTR = w!("LimzShellNativeWinSearch");
const WM_DISPLAYCHANGE: u32 = 0x007E;
const SEARCH_WINDOW_TITLE: PCWSTR = w!("LimzShell WinSearch");
const SEARCH_BODY_WIDTH_DIP: f32 = 604.0;
const SEARCH_BODY_HEIGHT_DIP: f32 = 556.0;
const SEARCH_EDGE_INSET_DIP: f32 = 2.0;
const SEARCH_CANVAS_WIDTH_DIP: f32 = SEARCH_BODY_WIDTH_DIP + 4.0;
const SEARCH_CANVAS_HEIGHT_DIP: f32 = SEARCH_BODY_HEIGHT_DIP + 6.0;
const TIMER_SEARCH_CARET_ID: usize = 301;
const CARET_BLINK_MS: u32 = 530;
const MAX_SEARCH_ICON_CACHE: usize = 48;

const AZ_RAIL_TOP_OFFSET: f32 = 144.0;
const AZ_RAIL_HEIGHT: f32 = 366.0;
const AZ_ACTIVE_PILL_HEIGHT: f32 = 13.0;

const AZ_LETTERS: &[char] = &[
    'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R', 'S',
    'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '#',
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlatAzEntry {
    Header(char),
    App(usize),
}

pub fn build_flat_az_list(apps: &[InstalledApp]) -> Vec<FlatAzEntry> {
    let groups = group_apps_az(apps);
    let mut out = Vec::with_capacity(apps.len() + groups.len());
    for (ch, indices) in groups {
        out.push(FlatAzEntry::Header(ch));
        for idx in indices {
            out.push(FlatAzEntry::App(idx));
        }
    }
    out
}

pub fn select_frequent_app_indices(
    apps: &[InstalledApp],
    stats: &[AppLaunchStat],
    max_cols: usize,
) -> Vec<usize> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let mut scored: Vec<(usize, f64)> = apps
        .iter()
        .enumerate()
        .filter_map(|(idx, app)| {
            let key = normalize_stat_app_key(&app.launch_path)?;
            let stat = stats.iter().find(|s| s.app_key == key)?;
            Some((
                idx,
                compute_frecency_score(stat.launch_count, stat.last_launched_ms, now_ms),
            ))
        })
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<usize> = scored.into_iter().take(max_cols).map(|(i, _)| i).collect();
    if out.len() < max_cols {
        for idx in 0..apps.len() {
            if !out.contains(&idx) {
                out.push(idx);
                if out.len() >= max_cols {
                    break;
                }
            }
        }
    }
    out
}

/// Computes the 4 proportional Power button rects in the WinSearch footer (zero truncation).
pub fn search_power_button_rects(body_x: f32, body_w: f32, foot_y: f32) -> [RectF; 4] {
    let widths = [66.0_f32, 70.0, 80.0, 94.0];
    let gap = 6.0;
    let total_w: f32 = widths.iter().sum::<f32>() + gap * 3.0;
    let mut px = body_x + body_w - 16.0 - total_w;
    let mut out = [RectF::default(); 4];
    for (i, w) in widths.into_iter().enumerate() {
        out[i] = RectF {
            x: px,
            y: foot_y,
            width: w,
            height: 26.0,
        };
        px += w + gap;
    }
    out
}

/// Returns `(slot_height, active_pill_height)` for the 27-slot A-Z jump rail.
pub fn az_jump_rail_metrics() -> (f32, f32) {
    let slot_h = AZ_RAIL_HEIGHT / (AZ_LETTERS.len() as f32);
    (slot_h, AZ_ACTIVE_PILL_HEIGHT)
}

/// Pure query editor helper (IME/Unicode safe via char indices).
pub fn apply_query_backspace(query: &mut String, cursor: &mut usize, ctrl_held: bool) {
    let chars: Vec<char> = query.chars().collect();
    let cur = (*cursor).min(chars.len());
    if cur == 0 {
        return;
    }
    let start = if ctrl_held {
        let mut i = cur;
        while i > 0 && chars[i - 1].is_whitespace() {
            i -= 1;
        }
        while i > 0 && !chars[i - 1].is_whitespace() {
            i -= 1;
        }
        i
    } else {
        cur - 1
    };
    let mut next = String::with_capacity(query.len());
    for (idx, ch) in chars.into_iter().enumerate() {
        if idx < start || idx >= cur {
            next.push(ch);
        }
    }
    *query = next;
    *cursor = start;
}

pub fn apply_query_insert_char(query: &mut String, cursor: &mut usize, ch: char) {
    let mut chars: Vec<char> = query.chars().collect();
    let cur = (*cursor).min(chars.len());
    chars.insert(cur, ch);
    *query = chars.into_iter().collect();
    *cursor = cur + 1;
}

const MAX_CALC_INPUT_LEN: usize = 128;
const MAX_CALC_DEPTH: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickCalcResult {
    pub display: String,
    pub plain: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum CalcTok {
    Num(f64),
    Plus,
    Minus,
    Mul,
    Div,
    Mod,
    LParen,
    RParen,
}

fn tokenize_quick_calc(input: &str) -> Option<Vec<CalcTok>> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_CALC_INPUT_LEN {
        return None;
    }
    let chars: Vec<char> = trimmed.chars().collect();
    let mut tokens = Vec::with_capacity(16);
    let mut i = 0usize;
    let mut binary_ops = 0usize;

    while i < chars.len() {
        let ch = chars[i];
        if ch.is_whitespace() {
            i += 1;
            continue;
        }
        if ch.is_ascii_digit() || ch == '.' {
            let start = i;
            let mut has_dot = false;
            let mut has_digit = false;
            let mut buf = String::new();
            while i < chars.len() {
                let c = chars[i];
                if c.is_ascii_digit() {
                    has_digit = true;
                    buf.push(c);
                    i += 1;
                } else if c == '.' && !has_dot {
                    has_dot = true;
                    buf.push(c);
                    i += 1;
                } else if c == ',' && has_digit && !has_dot {
                    // Grouping comma only valid when followed by a digit.
                    if chars.get(i + 1).is_some_and(|n| n.is_ascii_digit()) {
                        i += 1;
                    } else {
                        return None;
                    }
                } else {
                    break;
                }
            }
            if !has_digit || i == start {
                return None;
            }
            // Reject identifiers glued directly to numbers (e.g. "1Password") except shorthand 'x'/'X'.
            if let Some(&next) = chars.get(i) {
                if next.is_alphabetic() && next != 'x' && next != 'X' {
                    return None;
                }
            }
            let val: f64 = buf.parse().ok()?;
            if !val.is_finite() {
                return None;
            }
            tokens.push(CalcTok::Num(val));
            continue;
        }
        match ch {
            '+' => {
                if matches!(tokens.last(), Some(CalcTok::Num(_) | CalcTok::RParen)) {
                    binary_ops += 1;
                }
                tokens.push(CalcTok::Plus);
                i += 1;
            }
            '-' | '\u{2212}' => {
                if matches!(tokens.last(), Some(CalcTok::Num(_) | CalcTok::RParen)) {
                    binary_ops += 1;
                }
                tokens.push(CalcTok::Minus);
                i += 1;
            }
            '*' | '\u{00D7}' => {
                binary_ops += 1;
                tokens.push(CalcTok::Mul);
                i += 1;
            }
            'x' | 'X' => {
                // Treat 'x'/'X' as multiplication only between numeric/paren operands.
                let prev_ok = matches!(tokens.last(), Some(CalcTok::Num(_) | CalcTok::RParen));
                let mut look = i + 1;
                while look < chars.len() && chars[look].is_whitespace() {
                    look += 1;
                }
                let next_ok = chars
                    .get(look)
                    .is_some_and(|c| c.is_ascii_digit() || matches!(c, '.' | '(' | '+' | '-'));
                if !prev_ok || !next_ok {
                    return None;
                }
                binary_ops += 1;
                tokens.push(CalcTok::Mul);
                i += 1;
            }
            '/' | '\u{00F7}' => {
                binary_ops += 1;
                tokens.push(CalcTok::Div);
                i += 1;
            }
            '%' => {
                binary_ops += 1;
                tokens.push(CalcTok::Mod);
                i += 1;
            }
            '(' => {
                tokens.push(CalcTok::LParen);
                i += 1;
            }
            ')' => {
                tokens.push(CalcTok::RParen);
                i += 1;
            }
            _ => return None,
        }
    }

    if binary_ops == 0 {
        return None;
    }
    Some(tokens)
}

struct CalcParser<'a> {
    tokens: &'a [CalcTok],
    pos: usize,
    depth: usize,
}

impl<'a> CalcParser<'a> {
    fn peek(&self) -> Option<CalcTok> {
        self.tokens.get(self.pos).copied()
    }

    fn parse_expr(&mut self) -> Option<f64> {
        let mut lhs = self.parse_term()?;
        while let Some(tok) = self.peek() {
            match tok {
                CalcTok::Plus => {
                    self.pos += 1;
                    lhs += self.parse_term()?;
                }
                CalcTok::Minus => {
                    self.pos += 1;
                    lhs -= self.parse_term()?;
                }
                _ => break,
            }
            if !lhs.is_finite() {
                return None;
            }
        }
        Some(lhs)
    }

    fn parse_term(&mut self) -> Option<f64> {
        let mut lhs = self.parse_unary()?;
        while let Some(tok) = self.peek() {
            match tok {
                CalcTok::Mul => {
                    self.pos += 1;
                    lhs *= self.parse_unary()?;
                }
                CalcTok::Div => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    lhs /= rhs;
                }
                CalcTok::Mod => {
                    self.pos += 1;
                    let rhs = self.parse_unary()?;
                    if rhs == 0.0 {
                        return None;
                    }
                    lhs %= rhs;
                }
                _ => break,
            }
            if !lhs.is_finite() {
                return None;
            }
        }
        Some(lhs)
    }

    fn parse_unary(&mut self) -> Option<f64> {
        if self.depth >= MAX_CALC_DEPTH {
            return None;
        }
        match self.peek()? {
            CalcTok::Plus => {
                self.pos += 1;
                self.depth += 1;
                let v = self.parse_unary();
                self.depth -= 1;
                v
            }
            CalcTok::Minus => {
                self.pos += 1;
                self.depth += 1;
                let v = self.parse_unary().map(|n| -n);
                self.depth -= 1;
                v
            }
            _ => self.parse_primary(),
        }
    }

    fn parse_primary(&mut self) -> Option<f64> {
        match self.peek()? {
            CalcTok::Num(v) => {
                self.pos += 1;
                Some(v)
            }
            CalcTok::LParen => {
                if self.depth >= MAX_CALC_DEPTH {
                    return None;
                }
                self.pos += 1;
                self.depth += 1;
                let val = self.parse_expr()?;
                self.depth -= 1;
                if self.peek() != Some(CalcTok::RParen) {
                    return None;
                }
                self.pos += 1;
                Some(val)
            }
            _ => None,
        }
    }
}

fn format_grouped_int(int_part: &str) -> String {
    let bytes = int_part.as_bytes();
    let mut out = String::with_capacity(int_part.len() + int_part.len() / 3);
    for (idx, &b) in bytes.iter().enumerate() {
        if idx > 0 && (bytes.len() - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

fn format_calc_value(value: f64) -> Option<QuickCalcResult> {
    if !value.is_finite() {
        return None;
    }
    // Snap near-zero and near-integer floating artifacts (e.g. 1500 * 107.3 -> 160950.00000000003).
    let clean = if value.abs() < 1e-12 {
        0.0
    } else {
        (value * 1e9).round() / 1e9
    };
    if !clean.is_finite() || clean.abs() > 1e15 {
        return None;
    }
    let neg = clean.is_sign_negative() && clean != 0.0;
    let abs_v = clean.abs();
    let raw = if (abs_v - abs_v.round()).abs() < 1e-9 {
        format!("{}", abs_v.round() as i64)
    } else {
        let s = format!("{abs_v:.9}");
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        trimmed.to_string()
    };
    let sign = if neg { "-" } else { "" };
    let plain = format!("{sign}{raw}");
    let grouped = if let Some((int_p, frac_p)) = raw.split_once('.') {
        format!("{sign}{}.{frac_p}", format_grouped_int(int_p))
    } else {
        format!("{sign}{}", format_grouped_int(&raw))
    };
    Some(QuickCalcResult {
        display: format!("= {grouped}"),
        plain,
    })
}

pub fn evaluate_quick_calc(query: &str) -> Option<QuickCalcResult> {
    let tokens = tokenize_quick_calc(query)?;
    let mut parser = CalcParser {
        tokens: &tokens,
        pos: 0,
        depth: 0,
    };
    let val = parser.parse_expr()?;
    if parser.pos != tokens.len() {
        return None;
    }
    format_calc_value(val)
}

struct SearchFormats {
    input: IDWriteTextFormat,
    section: IDWriteTextFormat,
    item: IDWriteTextFormat,
    small: IDWriteTextFormat,
    center_small: IDWriteTextFormat,
    trailing_small: IDWriteTextFormat,
    calc_value: IDWriteTextFormat,
    rail: IDWriteTextFormat,
    monogram: IDWriteTextFormat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum SearchHit {
    #[default]
    None,
    ClearBtn,
    CalcResult,
    FreqApp(usize),
    ListRow(usize),
    AzLetter(usize),
    PowerLock,
    PowerSleep,
    PowerRestart,
    PowerShutdown,
    PowerConfirmYes,
    PowerConfirmCancel,
}

struct WinSearchState {
    hwnd: HWND,
    scale: f32,
    prev_foreground: Option<HWND>,
    palette: ThemePalette,
    gpu: Rc<RefCell<SharedGraphicsDevice>>,
    surface: Option<WindowRenderSurface>,
    formats: SearchFormats,
    core: Rc<RefCell<CoreBridge>>,
    icon_bitmaps: HashMap<String, ID2D1Bitmap1>,
    apps: Vec<InstalledApp>,
    launch_stats: Vec<AppLaunchStat>,
    frequent_indices: Vec<usize>,
    flat_az: Vec<FlatAzEntry>,
    filtered_indices: Vec<usize>,
    calc_result: Option<QuickCalcResult>,
    query: String,
    cursor_pos: usize,
    caret_visible: bool,
    selected_row: usize,
    scroll_offset: usize,
    hovered: SearchHit,
    power_confirm: PendingPowerConfirm,
    morph: OverlayMorphState,
    anchor_monitor_rect: RECT,
    win_y_px: i32,
    last_win_x_px: Option<i32>,
    last_win_y_px: Option<i32>,
    embedded_w: f32,
    embedded_h: f32,
    embedded_alpha: f32,
    capsule_center_x: f32,
    last_frame: Instant,
    last_region_sig: Vec<RegionRect>,
    pending_toggle_request: bool,
    dirty: bool,
}

impl WinSearchState {
    fn body_origin(&self) -> (f32, f32) {
        let bx = ((self.embedded_w - SEARCH_BODY_WIDTH_DIP) * 0.5).max(0.0);
        (bx, 0.0)
    }

    fn rebuild_views(&mut self) {
        self.frequent_indices = select_frequent_app_indices(&self.apps, &self.launch_stats, 5);
        self.flat_az = build_flat_az_list(&self.apps);
        if self.query.trim().is_empty() {
            self.filtered_indices.clear();
            self.calc_result = None;
        } else {
            self.calc_result = evaluate_quick_calc(&self.query);
            self.filtered_indices =
                fuzzy_search_apps(&self.apps, &self.query, &self.launch_stats, 40);
        }
        self.selected_row = 0;
        self.scroll_offset = 0;
        self.dirty = true;
    }

    fn visible_list_capacity(&self) -> usize {
        if self.query.trim().is_empty() || self.calc_result.is_some() {
            10
        } else {
            12
        }
    }

    fn total_list_rows(&self) -> usize {
        if self.query.trim().is_empty() {
            self.flat_az.len()
        } else {
            self.filtered_indices.len() + usize::from(self.calc_result.is_some())
        }
    }

    fn ensure_icon(&mut self, launch_path: &str) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let key = launch_path.trim().to_ascii_lowercase();
        if key.is_empty() || self.icon_bitmaps.contains_key(&key) {
            return;
        }
        if self.icon_bitmaps.len() >= MAX_SEARCH_ICON_CACHE {
            if let Some(first) = self.icon_bitmaps.keys().next().cloned() {
                self.icon_bitmaps.remove(&first);
            }
        }
        if let Some(png) = self.core.borrow().get_installed_app_icon_png(launch_path) {
            if let Some((w, h, rgba)) = image_bytes_to_rgba(&png, 48) {
                if let Some(bmp) = create_d2d_bitmap_rgba(&surface.d2d_ctx, w, h, &rgba) {
                    self.icon_bitmaps.insert(key, bmp);
                }
            }
        }
    }

    fn sync_window_region(&mut self) {
        if !self.morph.is_visible() || self.embedded_w <= 2.0 || self.embedded_h <= 2.0 {
            apply_window_region(self.hwnd, &[], &mut self.last_region_sig);
            return;
        }
        let rect = RectF {
            x: 0.0,
            y: 0.0,
            width: self.embedded_w.min(SEARCH_CANVAS_WIDTH_DIP),
            height: self.embedded_h.min(SEARCH_CANVAS_HEIGHT_DIP),
        };
        let rects = compute_dock_overlay_region_rects(rect, 12.0, self.scale);
        apply_window_region(self.hwnd, &rects, &mut self.last_region_sig);
    }

    fn sync_embedded_body(&mut self, body: Option<EmbeddedBodySnapshot>) {
        if !self.morph.is_visible() {
            return;
        }
        let Some(body) = body else {
            self.embedded_w = 0.0;
            self.embedded_h = 0.0;
            self.embedded_alpha = 0.0;
            self.sync_window_region();
            return;
        };
        self.morph.unfold_downward = body.unfold_downward;
        if self.last_win_x_px != Some(body.screen_x_px)
            || self.last_win_y_px != Some(body.screen_y_px)
        {
            self.last_win_x_px = Some(body.screen_x_px);
            self.last_win_y_px = Some(body.screen_y_px);
            self.win_y_px = body.screen_y_px;
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    body.screen_x_px,
                    body.screen_y_px,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE,
                );
            }
        }
        let next_alpha = ((body.expand_progress - 0.10) / 0.90).clamp(0.0, 1.0);
        if (self.embedded_w - body.width_dip).abs() > 0.25
            || (self.embedded_h - body.height_dip).abs() > 0.25
            || (self.embedded_alpha - next_alpha).abs() > 0.01
        {
            self.embedded_w = body.width_dip;
            self.embedded_h = body.height_dip;
            self.embedded_alpha = next_alpha;
            self.dirty = true;
            self.sync_window_region();
        }
    }

    fn open_from_dock(&mut self, anchor: DockCenterAnchorSnapshot) {
        if self.morph.is_open_or_opening() {
            return;
        }
        let fg = unsafe { GetForegroundWindow() };
        if !fg.0.is_null() && fg != self.hwnd {
            self.prev_foreground = Some(fg);
        }

        {
            let c = self.core.borrow();
            self.apps = c.installed_apps_snapshot();
            self.launch_stats = c.launch_stats_snapshot();
            if self.apps.is_empty() {
                c.refresh_installed_apps_async();
            }
        }
        self.query.clear();
        self.cursor_pos = 0;
        self.caret_visible = true;
        self.power_confirm = PendingPowerConfirm::None;
        self.rebuild_views();

        let scale = if anchor.scale.is_finite() && anchor.scale > 0.25 {
            anchor.scale
        } else {
            1.0
        };
        let w_px = (SEARCH_CANVAS_WIDTH_DIP * scale).round().max(1.0) as u32;
        let h_px = (SEARCH_CANVAS_HEIGHT_DIP * scale).round().max(1.0) as u32;
        self.scale = scale;
        if ensure_lazy_window_surface(
            &mut self.surface,
            &self.gpu,
            self.hwnd,
            true,
            w_px,
            h_px,
            scale,
        ) {
            self.icon_bitmaps.clear();
        }

        let (win_x, win_y, center_x) = compute_dock_overlay_window_pos(
            anchor,
            SEARCH_CANVAS_WIDTH_DIP,
            SEARCH_CANVAS_HEIGHT_DIP,
            SEARCH_EDGE_INSET_DIP,
        );
        self.anchor_monitor_rect = anchor.monitor_rect;
        self.win_y_px = win_y;
        self.last_win_x_px = Some(win_x);
        self.last_win_y_px = Some(win_y);
        self.embedded_w = SEARCH_BODY_WIDTH_DIP;
        self.embedded_h = SEARCH_BODY_HEIGHT_DIP;
        self.embedded_alpha = 1.0;
        self.capsule_center_x = center_x;
        self.morph.begin_open(
            anchor,
            SEARCH_BODY_WIDTH_DIP,
            SEARCH_BODY_HEIGHT_DIP,
            20.0,
            false,
        );
        self.last_frame = Instant::now();
        self.dirty = true;
        self.sync_window_region();
        let _ = self.render_if_dirty();
        let _ = self.gpu.borrow().commit();

        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                win_x,
                win_y,
                w_px as i32,
                h_px as i32,
                SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetTimer(self.hwnd, TIMER_SEARCH_CARET_ID, CARET_BLINK_MS, None);
        }
    }

    fn begin_close(&mut self, restore_focus: bool) {
        if !self.morph.is_open_or_opening() {
            return;
        }
        self.power_confirm = PendingPowerConfirm::None;
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_SEARCH_CARET_ID);
            if restore_focus {
                if let Some(prev) = self.prev_foreground.take() {
                    let _ = SetForegroundWindow(prev);
                }
            } else {
                self.prev_foreground = None;
            }
        }
        self.morph.begin_close(false);
        self.last_frame = Instant::now();
        self.dirty = true;
        if self.morph.phase == OverlayMorphPhase::Hidden {
            self.finish_hide_cleanup();
        }
    }

    fn force_hide_immediate(&mut self) {
        if !self.morph.is_visible() {
            return;
        }
        self.morph.begin_close(true);
        self.finish_hide_cleanup();
    }

    fn finish_hide_cleanup(&mut self) {
        self.power_confirm = PendingPowerConfirm::None;
        self.prev_foreground = None;
        self.icon_bitmaps.clear();
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_SEARCH_CARET_ID);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.sync_window_region();
    }

    fn launch_app_by_index(&mut self, app_idx: usize) {
        let Some(app) = self.apps.get(app_idx).cloned() else {
            return;
        };
        // Launch target immediately (zero latency) while running reverse morph back to Center Apps Dock.
        {
            let c = self.core.borrow();
            c.record_app_launch_async(&app.launch_path);
            c.launch_app_async(app.launch_path, app.args);
        }
        self.begin_close(false);
    }

    fn copy_calc_result_and_close(&mut self) {
        if let Some(ref calc) = self.calc_result {
            let _ = copy_unicode_text_to_clipboard(&calc.plain);
            self.begin_close(true);
        }
    }

    fn launch_selected_row(&mut self) {
        if self.query.trim().is_empty() {
            if let Some(FlatAzEntry::App(idx)) = self.flat_az.get(self.selected_row) {
                self.launch_app_by_index(*idx);
            } else if let Some(&idx) = self.frequent_indices.first() {
                self.launch_app_by_index(idx);
            }
        } else if self.calc_result.is_some() {
            if self.selected_row == 0 {
                self.copy_calc_result_and_close();
            } else if let Some(&idx) = self.filtered_indices.get(self.selected_row - 1) {
                self.launch_app_by_index(idx);
            }
        } else if let Some(&idx) = self.filtered_indices.get(self.selected_row) {
            self.launch_app_by_index(idx);
        }
    }

    fn jump_to_az_letter(&mut self, letter: char) {
        if let Some(pos) = self
            .flat_az
            .iter()
            .position(|e| matches!(e, FlatAzEntry::Header(c) if *c == letter))
        {
            let max_s = self
                .flat_az
                .len()
                .saturating_sub(self.visible_list_capacity());
            self.scroll_offset = pos.min(max_s);
            self.selected_row = (pos + 1).min(self.flat_az.len().saturating_sub(1));
            self.dirty = true;
        }
    }

    fn hit_test(&self, lx: f32, ly: f32) -> SearchHit {
        if !self.morph.is_open_or_opening() {
            return SearchHit::None;
        }
        let (bx, by) = self.body_origin();
        let bw = SEARCH_BODY_WIDTH_DIP;

        let clear_r = RectF {
            x: bx + bw - 42.0,
            y: by + 21.0,
            width: 24.0,
            height: 24.0,
        };
        if !self.query.is_empty() && clear_r.contains(lx, ly) {
            return SearchHit::ClearBtn;
        }

        // Power footer at bottom (`by + 518..544`).
        let foot_y = by + SEARCH_BODY_HEIGHT_DIP - 38.0;
        if ly >= foot_y && ly <= foot_y + 26.0 {
            if self.power_confirm == PendingPowerConfirm::None {
                let rects = search_power_button_rects(bx, bw, foot_y);
                let hits = [
                    SearchHit::PowerLock,
                    SearchHit::PowerSleep,
                    SearchHit::PowerRestart,
                    SearchHit::PowerShutdown,
                ];
                for (r, hit) in rects.into_iter().zip(hits) {
                    if r.contains(lx, ly) {
                        return hit;
                    }
                }
            } else {
                let cancel_r = RectF {
                    x: bx + bw - 16.0 - 62.0,
                    y: foot_y,
                    width: 62.0,
                    height: 26.0,
                };
                let yes_r = RectF {
                    x: cancel_r.x - 6.0 - 70.0,
                    y: foot_y,
                    width: 70.0,
                    height: 26.0,
                };
                if yes_r.contains(lx, ly) {
                    return SearchHit::PowerConfirmYes;
                }
                if cancel_r.contains(lx, ly) {
                    return SearchHit::PowerConfirmCancel;
                }
            }
            return SearchHit::None;
        }

        if self.query.trim().is_empty() {
            // 5-column Frequent Apps grid (`by + 84..146`).
            let grid_y = by + 84.0;
            let cell_w = (bw - 32.0 - 32.0) / 5.0;
            if ly >= grid_y && ly <= grid_y + 62.0 {
                for i in 0..self.frequent_indices.len().min(5) {
                    let cx = bx + 16.0 + (i as f32) * (cell_w + 8.0);
                    if lx >= cx && lx <= cx + cell_w {
                        return SearchHit::FreqApp(i);
                    }
                }
            }

            // A-Z Jump Rail on right edge (27 slots, slot_height >= 13.5 DIP).
            let rail_x = bx + bw - 30.0;
            let rail_y0 = by + AZ_RAIL_TOP_OFFSET;
            if lx >= rail_x
                && lx <= rail_x + 22.0
                && ly >= rail_y0
                && ly <= rail_y0 + AZ_RAIL_HEIGHT
            {
                let (step, _) = az_jump_rail_metrics();
                let idx = ((ly - rail_y0) / step)
                    .floor()
                    .clamp(0.0, (AZ_LETTERS.len() - 1) as f32) as usize;
                return SearchHit::AzLetter(idx);
            }

            // All Apps A-Z list (10 visible rows).
            let list_y = by + 172.0;
            let row_h = 33.0;
            if lx >= bx + 16.0 && lx <= rail_x - 8.0 && ly >= list_y && ly < list_y + 10.0 * row_h {
                let row = ((ly - list_y) / row_h).floor() as usize;
                return SearchHit::ListRow(row);
            }
        } else {
            let mut list_y = by + 68.0;
            if self.calc_result.is_some() {
                let calc_r = RectF {
                    x: bx + 16.0,
                    y: list_y,
                    width: bw - 32.0,
                    height: 46.0,
                };
                if calc_r.contains(lx, ly) {
                    return SearchHit::CalcResult;
                }
                list_y += 54.0;
            }
            let cap = self.visible_list_capacity() as f32;
            let row_h = 36.0;
            if lx >= bx + 16.0 && lx <= bx + bw - 16.0 && ly >= list_y && ly < list_y + cap * row_h
            {
                let row = ((ly - list_y) / row_h).floor() as usize;
                return SearchHit::ListRow(row);
            }
        }

        SearchHit::None
    }

    fn on_animation_wakeup(&mut self) {
        self.last_frame = Instant::now();
    }

    fn step_animation(&mut self) {
        if !self.morph.is_visible() {
            return;
        }
        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.last_frame)
            .as_secs_f32()
            .min(MAX_DT_SECS);
        self.last_frame = now;
        if self.morph.step(dt, false) {
            self.dirty = true;
            if self.morph.phase == OverlayMorphPhase::Hidden {
                self.finish_hide_cleanup();
                return;
            }
            self.sync_window_region();
        }
    }

    fn render_if_dirty(&mut self) -> bool {
        if !self.morph.is_visible() || !self.dirty {
            return false;
        }
        self.dirty = false;

        if self.morph.is_open_or_opening() {
            let mut to_load = Vec::new();
            if self.query.trim().is_empty() {
                for &idx in &self.frequent_indices {
                    if let Some(a) = self.apps.get(idx) {
                        to_load.push(a.launch_path.clone());
                    }
                }
                for entry in self
                    .flat_az
                    .iter()
                    .skip(self.scroll_offset)
                    .take(self.visible_list_capacity())
                {
                    if let FlatAzEntry::App(idx) = entry {
                        if let Some(a) = self.apps.get(*idx) {
                            to_load.push(a.launch_path.clone());
                        }
                    }
                }
            } else {
                for &idx in self
                    .filtered_indices
                    .iter()
                    .skip(self.scroll_offset)
                    .take(self.visible_list_capacity())
                {
                    if let Some(a) = self.apps.get(idx) {
                        to_load.push(a.launch_path.clone());
                    }
                }
            }
            for path in to_load {
                self.ensure_icon(&path);
            }
        }

        let w_px = (SEARCH_CANVAS_WIDTH_DIP * self.scale).round().max(1.0) as u32;
        let h_px = (SEARCH_CANVAS_HEIGHT_DIP * self.scale).round().max(1.0) as u32;
        if ensure_lazy_window_surface(
            &mut self.surface,
            &self.gpu,
            self.hwnd,
            true,
            w_px,
            h_px,
            self.scale,
        ) {
            self.icon_bitmaps.clear();
        }
        if self.surface.is_none() {
            return false;
        }

        let res = self.draw_frame();
        if let Err(err) = res {
            if is_device_lost(err.code()) {
                self.surface = None;
                self.icon_bitmaps.clear();
                let _ = self.gpu.borrow_mut().recreate();
                if ensure_lazy_window_surface(
                    &mut self.surface,
                    &self.gpu,
                    self.hwnd,
                    true,
                    w_px,
                    h_px,
                    self.scale,
                ) {
                    let _ = self.draw_frame();
                }
            }
        }
        true
    }

    fn draw_frame(&self) -> windows::core::Result<()> {
        let Some(surface) = self.surface.as_ref() else {
            return Ok(());
        };
        let ctx = &surface.d2d_ctx;
        let p = self.palette;
        let clip_rect = RectF {
            x: 0.0,
            y: 0.0,
            width: self.embedded_w.clamp(1.0, SEARCH_CANVAS_WIDTH_DIP),
            height: self.embedded_h.clamp(1.0, SEARCH_CANVAS_HEIGHT_DIP),
        };
        let content_alpha = (self.morph.content_alpha() * self.embedded_alpha).clamp(0.0, 1.0);
        let settle_y = self.morph.content_settle_y();

        unsafe {
            ctx.BeginDraw();
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            // Zero outer shell/border: seamlessly merges inside BottomDockHost's unified center_island.
            if content_alpha > 0.02 && self.embedded_w > 8.0 && self.embedded_h > 8.0 {
                let clip_geom: windows::Win32::Graphics::Direct2D::ID2D1Geometry = self
                    .gpu
                    .borrow()
                    .d2d_factory
                    .CreateRoundedRectangleGeometry(&rr(clip_rect, 14.0))?
                    .into();
                let layer = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: to_d2d_rect(clip_rect),
                    geometricMask: ManuallyDrop::new(Some(clip_geom)),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: content_alpha,
                    opacityBrush: ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                };
                ctx.PushLayer(&layer, None);
                ctx.SetTransform(&Matrix3x2::translation(0.0, settle_y));
                self.draw_interior_content(p);
                ctx.SetTransform(&Matrix3x2::identity());
                ctx.PopLayer();
                let _ = ManuallyDrop::into_inner(layer.geometricMask);
                let _ = ManuallyDrop::into_inner(layer.opacityBrush);
            }

            ctx.EndDraw(None, None)?;
            let hr = surface.swap_chain.Present(0, DXGI_PRESENT(0));
            if hr.is_err() {
                return Err(windows::core::Error::from(hr));
            }
        }
        Ok(())
    }

    fn draw_interior_content(&self, p: ThemePalette) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let ctx = &surface.d2d_ctx;
        let (bx, by) = self.body_origin();
        let w = SEARCH_BODY_WIDTH_DIP;
        let h = SEARCH_BODY_HEIGHT_DIP;

        unsafe {
            // Recessed Search Input Well (calm hairline border, zero neon cyan).
            let bar = RectF {
                x: bx + 16.0,
                y: by + 14.0,
                width: w - 32.0,
                height: 38.0,
            };
            surface.solid_brush.SetColor(&p.input_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(bar, 11.0), &surface.solid_brush);
            let bar_border = if self.query.is_empty() {
                p.input_border
            } else {
                p.input_focus_border
            };
            surface.solid_brush.SetColor(&bar_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(bar, 11.0), &surface.solid_brush, 1.0, None);

            {
                let gpu = self.gpu.borrow();
                draw_lucide_centered(
                    ctx,
                    &gpu,
                    &surface.solid_brush,
                    LucideIcon::Search,
                    bar.x + 19.0,
                    bar.y + bar.height * 0.5,
                    15.0,
                    p.text_secondary,
                );
            }

            let input_text_r = RectF {
                x: bar.x + 36.0,
                y: bar.y,
                width: bar.width - 66.0,
                height: bar.height,
            };
            if self.query.is_empty() {
                self.draw_text(
                    "Search installed apps...",
                    &self.formats.input,
                    input_text_r,
                    p.text_muted,
                );
            } else {
                self.draw_text(
                    &self.query,
                    &self.formats.input,
                    input_text_r,
                    p.text_primary,
                );
                let clear_r = RectF {
                    x: bx + w - 42.0,
                    y: by + 21.0,
                    width: 24.0,
                    height: 24.0,
                };
                if self.hovered == SearchHit::ClearBtn {
                    surface.solid_brush.SetColor(&p.hover_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(clear_r, 6.0), &surface.solid_brush);
                }
                let gpu = self.gpu.borrow();
                draw_lucide_centered(
                    ctx,
                    &gpu,
                    &surface.solid_brush,
                    LucideIcon::X,
                    clear_r.x + clear_r.width * 0.5,
                    clear_r.y + clear_r.height * 0.5,
                    13.0,
                    if self.hovered == SearchHit::ClearBtn {
                        p.text_primary
                    } else {
                        p.text_secondary
                    },
                );
            }

            if self.caret_visible {
                let prefix_chars = self.cursor_pos.min(self.query.chars().count());
                let approx_x = input_text_r.x + (prefix_chars as f32) * 7.8;
                let cx = approx_x.min(input_text_r.right() - 2.0);
                surface.solid_brush.SetColor(&p.text_primary.to_d2d());
                ctx.DrawLine(
                    D2D_POINT_2F {
                        x: cx,
                        y: bar.y + 9.0,
                    },
                    D2D_POINT_2F {
                        x: cx,
                        y: bar.bottom() - 9.0,
                    },
                    &surface.solid_brush,
                    1.4,
                    None,
                );
            }

            surface.solid_brush.SetColor(&p.divider.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: bx + 16.0,
                    y: by + 58.0,
                },
                D2D_POINT_2F {
                    x: bx + w - 16.0,
                    y: by + 58.0,
                },
                &surface.solid_brush,
                1.0,
                None,
            );

            if self.query.trim().is_empty() {
                // Section 1: 5-Column Frequent Apps Grid (borderless soft surface).
                self.draw_text(
                    "Frequent Apps",
                    &self.formats.section,
                    RectF {
                        x: bx + 16.0,
                        y: by + 64.0,
                        width: 200.0,
                        height: 16.0,
                    },
                    p.text_secondary,
                );
                let cell_w = (w - 32.0 - 32.0) / 5.0;
                for (i, &app_idx) in self.frequent_indices.iter().take(5).enumerate() {
                    let Some(app) = self.apps.get(app_idx) else {
                        continue;
                    };
                    let hov = self.hovered == SearchHit::FreqApp(i);
                    let cell = RectF {
                        x: bx + 16.0 + (i as f32) * (cell_w + 8.0),
                        y: if hov { by + 83.0 } else { by + 84.0 },
                        width: cell_w,
                        height: 62.0,
                    };
                    let bg = if hov { p.hover_bg } else { p.card_bg };
                    surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(cell, 10.0), &surface.solid_brush);

                    let icon_r = RectF {
                        x: cell.x + (cell.width - 32.0) * 0.5,
                        y: cell.y + 6.0,
                        width: 32.0,
                        height: 32.0,
                    };
                    self.draw_app_icon_or_monogram(app, icon_r, p);
                    let lbl_r = RectF {
                        x: cell.x + 5.0,
                        y: cell.y + 41.0,
                        width: cell.width - 10.0,
                        height: 17.0,
                    };
                    self.draw_text(
                        &app.name,
                        &self.formats.center_small,
                        lbl_r,
                        if hov { p.text_primary } else { p.text_body },
                    );
                }

                // Section 2: All Apps (A-Z) + non-overlapping 27-slot Jump Rail.
                self.draw_text(
                    "All Apps",
                    &self.formats.section,
                    RectF {
                        x: bx + 16.0,
                        y: by + 152.0,
                        width: 200.0,
                        height: 16.0,
                    },
                    p.text_secondary,
                );
                let rail_x = bx + w - 30.0;
                let row_w = rail_x - (bx + 24.0);
                let list_y = by + 172.0;
                let mut active_az_letter: Option<char> = None;
                for entry in self.flat_az.iter().take(self.scroll_offset + 1).rev() {
                    if let FlatAzEntry::Header(ch) = entry {
                        active_az_letter = Some(*ch);
                        break;
                    }
                }
                for (vis_i, entry) in self
                    .flat_az
                    .iter()
                    .skip(self.scroll_offset)
                    .take(10)
                    .enumerate()
                {
                    let ry = list_y + (vis_i as f32) * 33.0;
                    let row_r = RectF {
                        x: bx + 16.0,
                        y: ry,
                        width: row_w,
                        height: 31.0,
                    };
                    match entry {
                        FlatAzEntry::Header(ch) => {
                            let hdr = ch.to_string();
                            self.draw_text(
                                &hdr,
                                &self.formats.section,
                                RectF {
                                    x: row_r.x + 4.0,
                                    y: row_r.y,
                                    width: 22.0,
                                    height: row_r.height,
                                },
                                p.text_secondary,
                            );
                            surface.solid_brush.SetColor(&p.divider.to_d2d());
                            ctx.DrawLine(
                                D2D_POINT_2F {
                                    x: row_r.x + 24.0,
                                    y: row_r.y + row_r.height * 0.5,
                                },
                                D2D_POINT_2F {
                                    x: row_r.right() - 4.0,
                                    y: row_r.y + row_r.height * 0.5,
                                },
                                &surface.solid_brush,
                                1.0,
                                None,
                            );
                        }
                        FlatAzEntry::App(app_idx) => {
                            let Some(app) = self.apps.get(*app_idx) else {
                                continue;
                            };
                            let abs_i = self.scroll_offset + vis_i;
                            let is_sel = abs_i == self.selected_row;
                            let is_hov = self.hovered == SearchHit::ListRow(vis_i);
                            if is_sel || is_hov {
                                let bg = if is_sel { p.tile_active_bg } else { p.hover_bg };
                                surface.solid_brush.SetColor(&bg.to_d2d());
                                ctx.FillRoundedRectangle(&rr(row_r, 8.0), &surface.solid_brush);
                            }
                            if is_sel {
                                let bar_r = RectF {
                                    x: row_r.x + 2.0,
                                    y: row_r.y + 6.0,
                                    width: 2.5,
                                    height: 19.0,
                                };
                                surface.solid_brush.SetColor(&p.accent.to_d2d());
                                ctx.FillRoundedRectangle(&rr(bar_r, 1.25), &surface.solid_brush);
                            }
                            let icon_r = RectF {
                                x: row_r.x + 10.0,
                                y: row_r.y + 4.5,
                                width: 22.0,
                                height: 22.0,
                            };
                            self.draw_app_icon_or_monogram(app, icon_r, p);
                            self.draw_text(
                                &app.name,
                                &self.formats.item,
                                RectF {
                                    x: icon_r.right() + 10.0,
                                    y: row_r.y,
                                    width: row_r.width - 46.0,
                                    height: row_r.height,
                                },
                                if is_sel { p.text_primary } else { p.text_body },
                            );
                        }
                    }
                }

                // A-Z Jump Rail (`slot_height >= 13.5 DIP`, `18x13 DIP` active pill, zero overlap).
                let rail_y0 = by + AZ_RAIL_TOP_OFFSET;
                let (step, pill_h) = az_jump_rail_metrics();
                let active_pill_bg = if p.is_light {
                    Rgba::from_hex(0x0F172A, 0.12)
                } else {
                    Rgba::from_hex(0xFFFFFF, 0.14)
                };
                for (i, ch) in AZ_LETTERS.iter().enumerate() {
                    let slot_y = rail_y0 + (i as f32) * step;
                    let lr = RectF {
                        x: rail_x + 2.0,
                        y: slot_y + (step - pill_h) * 0.5,
                        width: 18.0,
                        height: pill_h,
                    };
                    let is_active_ch = active_az_letter == Some(*ch);
                    let is_hov_ch = self.hovered == SearchHit::AzLetter(i);
                    if is_hov_ch || is_active_ch {
                        surface.solid_brush.SetColor(&active_pill_bg.to_d2d());
                        ctx.FillRoundedRectangle(&rr(lr, 4.0), &surface.solid_brush);
                    }
                    let col = if is_hov_ch || is_active_ch {
                        p.text_primary
                    } else {
                        p.text_muted
                    };
                    self.draw_text(&ch.to_string(), &self.formats.rail, lr, col);
                }
            } else {
                // Optional Quick Calculator Result card at top of query results.
                let mut list_y = by + 68.0;
                let has_calc = self.calc_result.is_some();
                if let Some(ref calc) = self.calc_result {
                    let calc_r = RectF {
                        x: bx + 16.0,
                        y: list_y,
                        width: w - 32.0,
                        height: 46.0,
                    };
                    let is_sel = self.selected_row == 0;
                    let is_hov = self.hovered == SearchHit::CalcResult;
                    let bg = if is_sel {
                        p.tile_active_bg
                    } else if is_hov {
                        p.hover_bg
                    } else {
                        p.card_bg
                    };
                    let bdr = if is_sel { p.accent } else { p.card_border };
                    surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(calc_r, 10.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&bdr.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(calc_r, 10.0), &surface.solid_brush, 1.0, None);
                    if is_sel {
                        let bar_r = RectF {
                            x: calc_r.x + 2.0,
                            y: calc_r.y + 10.0,
                            width: 2.5,
                            height: 26.0,
                        };
                        surface.solid_brush.SetColor(&p.accent.to_d2d());
                        ctx.FillRoundedRectangle(&rr(bar_r, 1.25), &surface.solid_brush);
                    }
                    self.draw_text(
                        &calc.display,
                        &self.formats.calc_value,
                        RectF {
                            x: calc_r.x + 14.0,
                            y: calc_r.y,
                            width: calc_r.width - 120.0,
                            height: calc_r.height,
                        },
                        p.text_primary,
                    );
                    self.draw_text(
                        "Enter to copy",
                        &self.formats.trailing_small,
                        RectF {
                            x: calc_r.right() - 104.0,
                            y: calc_r.y,
                            width: 90.0,
                            height: calc_r.height,
                        },
                        p.text_muted,
                    );
                    list_y += 54.0;
                }

                // Fuzzy search results list.
                if self.filtered_indices.is_empty() && !has_calc {
                    self.draw_text(
                        "No matching apps found",
                        &self.formats.item,
                        RectF {
                            x: bx + 20.0,
                            y: by + 88.0,
                            width: w - 40.0,
                            height: 28.0,
                        },
                        p.text_muted,
                    );
                } else {
                    let app_scroll = if has_calc {
                        self.scroll_offset.saturating_sub(1)
                    } else {
                        self.scroll_offset
                    };
                    let cap = self.visible_list_capacity();
                    for (vis_i, &app_idx) in self
                        .filtered_indices
                        .iter()
                        .skip(app_scroll)
                        .take(cap)
                        .enumerate()
                    {
                        let Some(app) = self.apps.get(app_idx) else {
                            continue;
                        };
                        let ry = list_y + (vis_i as f32) * 36.0;
                        let row_r = RectF {
                            x: bx + 16.0,
                            y: ry,
                            width: w - 32.0,
                            height: 34.0,
                        };
                        let abs_i = app_scroll + vis_i + usize::from(has_calc);
                        let is_sel = abs_i == self.selected_row;
                        let is_hov = self.hovered == SearchHit::ListRow(vis_i);
                        if is_sel || is_hov {
                            let bg = if is_sel { p.tile_active_bg } else { p.hover_bg };
                            surface.solid_brush.SetColor(&bg.to_d2d());
                            ctx.FillRoundedRectangle(&rr(row_r, 8.0), &surface.solid_brush);
                        }
                        if is_sel {
                            let bar_r = RectF {
                                x: row_r.x + 2.0,
                                y: row_r.y + 7.0,
                                width: 2.5,
                                height: 20.0,
                            };
                            surface.solid_brush.SetColor(&p.accent.to_d2d());
                            ctx.FillRoundedRectangle(&rr(bar_r, 1.25), &surface.solid_brush);
                        }
                        let icon_r = RectF {
                            x: row_r.x + 10.0,
                            y: row_r.y + 6.0,
                            width: 22.0,
                            height: 22.0,
                        };
                        self.draw_app_icon_or_monogram(app, icon_r, p);
                        self.draw_text(
                            &app.name,
                            &self.formats.item,
                            RectF {
                                x: icon_r.right() + 10.0,
                                y: row_r.y,
                                width: row_r.width - 48.0,
                                height: row_r.height,
                            },
                            if is_sel { p.text_primary } else { p.text_body },
                        );
                    }
                }
            }

            // Footer divider + subtle keycaps + non-truncating Power buttons.
            let foot_y = by + h - 38.0;
            surface.solid_brush.SetColor(&p.divider.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: bx + 16.0,
                    y: foot_y - 8.0,
                },
                D2D_POINT_2F {
                    x: bx + w - 16.0,
                    y: foot_y - 8.0,
                },
                &surface.solid_brush,
                1.0,
                None,
            );

            // Subtle keycap hints on left.
            let enter_cap = RectF {
                x: bx + 16.0,
                y: foot_y + 3.0,
                width: 38.0,
                height: 20.0,
            };
            surface.solid_brush.SetColor(&p.card_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(enter_cap, 5.0), &surface.solid_brush);
            surface.solid_brush.SetColor(&p.card_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(enter_cap, 5.0), &surface.solid_brush, 1.0, None);
            self.draw_text(
                "Enter",
                &self.formats.center_small,
                enter_cap,
                p.text_secondary,
            );
            self.draw_text(
                "Launch",
                &self.formats.small,
                RectF {
                    x: enter_cap.right() + 6.0,
                    y: foot_y,
                    width: 44.0,
                    height: 26.0,
                },
                p.text_muted,
            );

            let esc_cap = RectF {
                x: enter_cap.right() + 56.0,
                y: foot_y + 3.0,
                width: 30.0,
                height: 20.0,
            };
            surface.solid_brush.SetColor(&p.card_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(esc_cap, 5.0), &surface.solid_brush);
            surface.solid_brush.SetColor(&p.card_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(esc_cap, 5.0), &surface.solid_brush, 1.0, None);
            self.draw_text("Esc", &self.formats.center_small, esc_cap, p.text_secondary);
            self.draw_text(
                "Close",
                &self.formats.small,
                RectF {
                    x: esc_cap.right() + 6.0,
                    y: foot_y,
                    width: 40.0,
                    height: 26.0,
                },
                p.text_muted,
            );

            if self.power_confirm == PendingPowerConfirm::None {
                let rects = search_power_button_rects(bx, w, foot_y);
                let items = [
                    (
                        "Lock",
                        LucideIcon::Lock,
                        p.semantic_ice,
                        p.semantic_ice_soft,
                        SearchHit::PowerLock,
                    ),
                    (
                        "Sleep",
                        LucideIcon::Moon,
                        p.semantic_violet,
                        p.semantic_violet_soft,
                        SearchHit::PowerSleep,
                    ),
                    (
                        "Restart",
                        LucideIcon::RotateCw,
                        p.semantic_amber,
                        p.semantic_amber_soft,
                        SearchHit::PowerRestart,
                    ),
                    (
                        "Shut down",
                        LucideIcon::Power,
                        p.semantic_crimson,
                        p.semantic_crimson_soft,
                        SearchHit::PowerShutdown,
                    ),
                ];
                let gpu = self.gpu.borrow();
                for (r, (label, icon, tone, hover_tint, hit)) in rects.into_iter().zip(items) {
                    let hov = self.hovered == hit;
                    let bg = if hov { hover_tint } else { p.card_bg };
                    let bdr = if hov {
                        tone.with_alpha(0.45)
                    } else {
                        p.card_border
                    };
                    surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(r, 7.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&bdr.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(r, 7.0), &surface.solid_brush, 1.0, None);
                    draw_lucide_centered(
                        ctx,
                        &gpu,
                        &surface.solid_brush,
                        icon,
                        r.x + 12.0,
                        r.y + r.height * 0.5,
                        12.0,
                        if hov { tone } else { tone.with_alpha(0.82) },
                    );
                    self.draw_text(
                        label,
                        &self.formats.small,
                        RectF {
                            x: r.x + 21.0,
                            y: r.y,
                            width: r.width - 23.0,
                            height: r.height,
                        },
                        if hov { tone } else { p.text_body },
                    );
                }
            } else {
                let (prompt, tone, soft) = match self.power_confirm {
                    PendingPowerConfirm::Restart => {
                        ("Confirm Restart?", p.semantic_amber, p.semantic_amber_soft)
                    }
                    PendingPowerConfirm::Shutdown => (
                        "Confirm Shutdown?",
                        p.semantic_crimson,
                        p.semantic_crimson_soft,
                    ),
                    PendingPowerConfirm::None => ("", p.text_primary, p.interactive_bg),
                };
                let cancel_r = RectF {
                    x: bx + w - 16.0 - 62.0,
                    y: foot_y,
                    width: 62.0,
                    height: 26.0,
                };
                let yes_r = RectF {
                    x: cancel_r.x - 6.0 - 70.0,
                    y: foot_y,
                    width: 70.0,
                    height: 26.0,
                };
                self.draw_text(
                    prompt,
                    &self.formats.item,
                    RectF {
                        x: yes_r.x - 138.0,
                        y: foot_y,
                        width: 132.0,
                        height: 26.0,
                    },
                    tone,
                );
                let yes_bg = if self.hovered == SearchHit::PowerConfirmYes {
                    tone.with_alpha(if p.is_light { 0.22 } else { 0.28 })
                } else {
                    soft
                };
                surface.solid_brush.SetColor(&yes_bg.to_d2d());
                ctx.FillRoundedRectangle(&rr(yes_r, 7.0), &surface.solid_brush);
                surface
                    .solid_brush
                    .SetColor(&tone.with_alpha(0.50).to_d2d());
                ctx.DrawRoundedRectangle(&rr(yes_r, 7.0), &surface.solid_brush, 1.0, None);
                self.draw_text("Confirm", &self.formats.center_small, yes_r, tone);

                surface.solid_brush.SetColor(&p.interactive_bg.to_d2d());
                ctx.FillRoundedRectangle(&rr(cancel_r, 7.0), &surface.solid_brush);
                self.draw_text(
                    "Cancel",
                    &self.formats.center_small,
                    cancel_r,
                    p.text_secondary,
                );
            }
        }
    }

    fn draw_app_icon_or_monogram(&self, app: &InstalledApp, rect: RectF, p: ThemePalette) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let key = app.launch_path.trim().to_ascii_lowercase();
        if let Some(bmp) = self.icon_bitmaps.get(&key) {
            unsafe {
                surface.d2d_ctx.DrawBitmap(
                    bmp,
                    Some(&to_d2d_rect(rect)),
                    1.0,
                    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                    None,
                    None,
                );
            }
        } else {
            unsafe {
                surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                surface
                    .d2d_ctx
                    .FillRoundedRectangle(&rr(rect, 6.0), &surface.solid_brush);
            }
            let init = app
                .name
                .chars()
                .find(|c| c.is_alphanumeric())
                .map(|c| c.to_ascii_uppercase().to_string())
                .unwrap_or_else(|| String::from("A"));
            self.draw_text(&init, &self.formats.monogram, rect, p.text_primary);
        }
    }

    fn draw_text(&self, text: &str, fmt: &IDWriteTextFormat, rect: RectF, color: Rgba) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let wide: Vec<u16> = HSTRING::from(text).as_wide().to_vec();
        unsafe {
            surface.solid_brush.SetColor(&color.to_d2d());
            surface.d2d_ctx.DrawText(
                &wide,
                fmt,
                &to_d2d_rect(rect),
                &surface.solid_brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

pub struct WinSearchHost {
    hwnd: HWND,
    state: *mut WinSearchState,
}

impl WinSearchHost {
    pub fn create(
        gpu: Rc<RefCell<SharedGraphicsDevice>>,
        core: Rc<RefCell<CoreBridge>>,
        config: &ShellCustomizationConfig,
    ) -> Result<Self, String> {
        let hinstance = unsafe { GetModuleHandleW(None) }
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
        let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }
            .map_err(|e| format!("LoadCursorW failed: {e}"))?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(search_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: cursor,
            lpszClassName: SEARCH_CLASS_NAME,
            ..Default::default()
        };
        if unsafe { RegisterClassExW(&wc) } == 0
            && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS
        {
            return Err(String::from("RegisterClassExW(WinSearch) failed"));
        }

        let (_, scale) = primary_monitor_rect_and_scale();
        let w_px = (SEARCH_CANVAS_WIDTH_DIP * scale).round().max(1.0) as u32;
        let h_px = (SEARCH_CANVAS_HEIGHT_DIP * scale).round().max(1.0) as u32;

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                SEARCH_CLASS_NAME,
                SEARCH_WINDOW_TITLE,
                WS_POPUP,
                0,
                0,
                w_px as i32,
                h_px as i32,
                None,
                None,
                hinstance,
                None,
            )
        }
        .map_err(|e| format!("CreateWindowExW(WinSearch) failed: {e}"))?;

        let formats = {
            let dev = gpu.borrow();
            SearchFormats {
                input: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    14.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                section: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                item: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    12.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                small: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                center_small: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    10.5,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                trailing_small: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                )?,
                calc_value: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    16.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                rail: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    9.5,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                monogram: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    12.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
            }
        };

        core.borrow().register_win_search_hwnd(hwnd);
        core.borrow().refresh_installed_apps_async();

        let palette = ThemePalette::resolve(
            config.surface_theme,
            config.accent_color,
            config.border_style,
        );
        let state_ptr = Box::into_raw(Box::new(WinSearchState {
            hwnd,
            scale,
            prev_foreground: None,
            palette,
            gpu,
            surface: None,
            formats,
            core,
            icon_bitmaps: HashMap::new(),
            apps: Vec::new(),
            launch_stats: Vec::new(),
            frequent_indices: Vec::new(),
            flat_az: Vec::new(),
            filtered_indices: Vec::new(),
            calc_result: None,
            query: String::new(),
            cursor_pos: 0,
            caret_visible: true,
            selected_row: 0,
            scroll_offset: 0,
            hovered: SearchHit::None,
            power_confirm: PendingPowerConfirm::None,
            morph: OverlayMorphState::default(),
            anchor_monitor_rect: RECT::default(),
            win_y_px: 0,
            last_win_x_px: None,
            last_win_y_px: None,
            embedded_w: 0.0,
            embedded_h: 0.0,
            embedded_alpha: 0.0,
            capsule_center_x: SEARCH_CANVAS_WIDTH_DIP * 0.5,
            last_frame: Instant::now(),
            last_region_sig: Vec::new(),
            pending_toggle_request: false,
            dirty: false,
        }));
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            let _ = ShowWindow(hwnd, SW_HIDE);
        }

        Ok(Self {
            hwnd,
            state: state_ptr,
        })
    }

    pub fn open_from_dock(&self, anchor: DockCenterAnchorSnapshot) {
        unsafe { (*self.state).open_from_dock(anchor) };
    }

    pub fn close_animated(&self, restore_focus: bool) {
        unsafe { (*self.state).begin_close(restore_focus) };
    }

    pub fn force_hide_immediate(&self) {
        unsafe { (*self.state).force_hide_immediate() };
    }

    pub fn is_open_or_opening(&self) -> bool {
        unsafe { (*self.state).morph.is_open_or_opening() }
    }

    pub fn sync_embedded_body(&self, body: Option<EmbeddedBodySnapshot>) {
        unsafe { (*self.state).sync_embedded_body(body) };
    }

    pub fn is_visible(&self) -> bool {
        unsafe { (*self.state).morph.is_visible() }
    }

    pub fn is_animating(&self) -> bool {
        unsafe { (*self.state).morph.is_animating() }
    }

    pub fn take_pending_toggle_request(&self) -> bool {
        unsafe {
            let st = &mut *self.state;
            let req = st.pending_toggle_request;
            st.pending_toggle_request = false;
            req
        }
    }

    pub fn on_animation_wakeup(&self) {
        unsafe { (*self.state).on_animation_wakeup() };
    }

    pub fn step_animation(&self) {
        unsafe { (*self.state).step_animation() };
    }

    pub fn render_if_dirty(&self) -> bool {
        unsafe { (*self.state).render_if_dirty() }
    }

    pub fn apply_theme_live(&self, theme: SurfaceThemePreset, config: &ShellCustomizationConfig) {
        unsafe {
            let st = &mut *self.state;
            st.palette = ThemePalette::resolve(theme, config.accent_color, config.border_style);
            if st.morph.is_visible() {
                st.dirty = true;
            }
        }
    }

    pub fn apply_customization_live(&self, config: &ShellCustomizationConfig) {
        self.apply_theme_live(config.surface_theme, config);
    }
}

impl Drop for WinSearchHost {
    fn drop(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_SEARCH_CARET_ID);
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            if !self.state.is_null() {
                let _ = Box::from_raw(self.state);
                self.state = null_mut();
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn search_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WinSearchState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_APP_CORE_EVENT => {
            match wparam.0 {
                CORE_EVENT_WIN_SEARCH_TOGGLE => {
                    // Defer to main.rs so Center Apps Dock anchor & same-VBlank swap stay coordinated.
                    st.pending_toggle_request = true;
                }
                CORE_EVENT_INSTALLED_APPS => {
                    st.apps = st.core.borrow().installed_apps_snapshot();
                    st.launch_stats = st.core.borrow().launch_stats_snapshot();
                    st.rebuild_views();
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE && st.morph.is_open_or_opening() {
                st.begin_close(false);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_SEARCH_CARET_ID && st.morph.is_open_or_opening() {
                st.caret_visible = !st.caret_visible;
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_CHAR => {
            if !st.morph.is_open_or_opening() {
                return LRESULT(0);
            }
            let code = wparam.0 as u32;
            if let Some(ch) = char::from_u32(code) {
                if !ch.is_control() {
                    apply_query_insert_char(&mut st.query, &mut st.cursor_pos, ch);
                    st.caret_visible = true;
                    st.rebuild_views();
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if !st.morph.is_open_or_opening() {
                return LRESULT(0);
            }
            let vk = wparam.0 as u16;
            let ctrl = (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0;
            if vk == VK_ESCAPE.0 {
                st.begin_close(true);
            } else if vk == VK_RETURN.0 {
                st.launch_selected_row();
            } else if vk == VK_BACK.0 {
                apply_query_backspace(&mut st.query, &mut st.cursor_pos, ctrl);
                st.caret_visible = true;
                st.rebuild_views();
            } else if vk == VK_DELETE.0 {
                let len = st.query.chars().count();
                if st.cursor_pos < len {
                    let mut chars: Vec<char> = st.query.chars().collect();
                    chars.remove(st.cursor_pos);
                    st.query = chars.into_iter().collect();
                    st.rebuild_views();
                }
            } else if vk == VK_LEFT.0 {
                st.cursor_pos = st.cursor_pos.saturating_sub(1);
                st.caret_visible = true;
                st.dirty = true;
            } else if vk == VK_RIGHT.0 {
                st.cursor_pos = (st.cursor_pos + 1).min(st.query.chars().count());
                st.caret_visible = true;
                st.dirty = true;
            } else if vk == VK_HOME.0 {
                st.cursor_pos = 0;
                st.dirty = true;
            } else if vk == VK_END.0 || (ctrl && vk == 0x41) {
                st.cursor_pos = st.query.chars().count();
                st.dirty = true;
            } else if vk == VK_DOWN.0 {
                let total = st.total_list_rows();
                if total > 0 {
                    st.selected_row = (st.selected_row + 1).min(total - 1);
                    let cap = st.visible_list_capacity();
                    if st.selected_row >= st.scroll_offset + cap {
                        st.scroll_offset = st.selected_row + 1 - cap;
                    }
                    st.dirty = true;
                }
            } else if vk == VK_UP.0 {
                st.selected_row = st.selected_row.saturating_sub(1);
                if st.selected_row < st.scroll_offset {
                    st.scroll_offset = st.selected_row;
                }
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let hit = st.hit_test(cx as f32 / st.scale, cy as f32 / st.scale);
            if hit != st.hovered {
                st.hovered = hit;
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP => {
            if msg == WM_LBUTTONUP {
                let (cx, cy) = decode_lparam_coords(lparam);
                let hit = st.hit_test(cx as f32 / st.scale, cy as f32 / st.scale);
                match hit {
                    SearchHit::ClearBtn => {
                        st.query.clear();
                        st.cursor_pos = 0;
                        st.rebuild_views();
                    }
                    SearchHit::CalcResult => {
                        st.copy_calc_result_and_close();
                    }
                    SearchHit::FreqApp(i) => {
                        if let Some(&idx) = st.frequent_indices.get(i) {
                            st.launch_app_by_index(idx);
                        }
                    }
                    SearchHit::ListRow(vis_i) => {
                        if st.query.trim().is_empty() {
                            let abs_i = st.scroll_offset + vis_i;
                            if let Some(FlatAzEntry::App(idx)) = st.flat_az.get(abs_i) {
                                st.launch_app_by_index(*idx);
                            }
                        } else {
                            let app_scroll = if st.calc_result.is_some() {
                                st.scroll_offset.saturating_sub(1)
                            } else {
                                st.scroll_offset
                            };
                            if let Some(&idx) = st.filtered_indices.get(app_scroll + vis_i) {
                                st.launch_app_by_index(idx);
                            }
                        }
                    }
                    SearchHit::AzLetter(i) => {
                        if let Some(&ch) = AZ_LETTERS.get(i) {
                            st.jump_to_az_letter(ch);
                        }
                    }
                    SearchHit::PowerLock => {
                        st.core
                            .borrow()
                            .execute_power_action_async(PowerAction::Lock);
                        st.begin_close(false);
                    }
                    SearchHit::PowerSleep => {
                        st.core
                            .borrow()
                            .execute_power_action_async(PowerAction::Sleep);
                        st.begin_close(false);
                    }
                    SearchHit::PowerRestart => {
                        st.power_confirm = PendingPowerConfirm::Restart;
                        st.dirty = true;
                    }
                    SearchHit::PowerShutdown => {
                        st.power_confirm = PendingPowerConfirm::Shutdown;
                        st.dirty = true;
                    }
                    SearchHit::PowerConfirmYes => {
                        let act = match st.power_confirm {
                            PendingPowerConfirm::Restart => Some(PowerAction::Restart),
                            PendingPowerConfirm::Shutdown => Some(PowerAction::Shutdown),
                            PendingPowerConfirm::None => None,
                        };
                        if let Some(a) = act {
                            st.core.borrow().execute_power_action_async(a);
                        }
                        st.begin_close(false);
                    }
                    SearchHit::PowerConfirmCancel => {
                        st.power_confirm = PendingPowerConfirm::None;
                        st.dirty = true;
                    }
                    SearchHit::None => {}
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as u16) as i16;
            let max_s = st
                .total_list_rows()
                .saturating_sub(st.visible_list_capacity());
            if delta < 0 {
                st.scroll_offset = (st.scroll_offset + 2).min(max_s);
            } else {
                st.scroll_offset = st.scroll_offset.saturating_sub(2);
            }
            st.dirty = true;
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if new_dpi > 0 {
                st.scale = (new_dpi as f32 / 96.0).clamp(0.5, 4.0);
                if st.morph.is_visible() {
                    st.dirty = true;
                }
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            if st.morph.is_visible() {
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn create_d2d_bitmap_rgba(
    ctx: &windows::Win32::Graphics::Direct2D::ID2D1DeviceContext,
    w: u32,
    h: u32,
    rgba: &[u8],
) -> Option<ID2D1Bitmap1> {
    let expected = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
    if w == 0 || h == 0 || rgba.len() < expected {
        return None;
    }
    let mut pbgra = vec![0u8; expected];
    for (src, dst) in rgba[..expected]
        .as_chunks::<4>()
        .0
        .iter()
        .zip(pbgra.as_chunks_mut::<4>().0.iter_mut())
    {
        let a = src[3] as u16;
        dst[0] = ((src[2] as u16 * a + 127) / 255) as u8;
        dst[1] = ((src[1] as u16 * a + 127) / 255) as u8;
        dst[2] = ((src[0] as u16 * a + 127) / 255) as u8;
        dst[3] = src[3];
    }
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.0,
        dpiY: 96.0,
        bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
        colorContext: ManuallyDrop::new(None),
    };
    let res = unsafe {
        ctx.CreateBitmap(
            D2D_SIZE_U {
                width: w,
                height: h,
            },
            Some(pbgra.as_ptr().cast()),
            w * 4,
            &props,
        )
    };
    let _ = ManuallyDrop::into_inner(props.colorContext);
    res.ok()
}

fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn rr(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_edit_supports_unicode_insert_and_ctrl_backspace() {
        let mut q = String::new();
        let mut cur = 0usize;
        for ch in "visual studio".chars() {
            apply_query_insert_char(&mut q, &mut cur, ch);
        }
        assert_eq!(q, "visual studio");
        assert_eq!(cur, 13);

        apply_query_backspace(&mut q, &mut cur, true);
        assert_eq!(q, "visual ");
        assert_eq!(cur, 7);

        apply_query_backspace(&mut q, &mut cur, false);
        assert_eq!(q, "visual");
        assert_eq!(cur, 6);
    }

    #[test]
    fn select_frequent_apps_returns_up_to_five_ranked_by_frecency() {
        let apps: Vec<InstalledApp> = (0..6)
            .map(|i| InstalledApp {
                id: format!("a{i}"),
                name: format!("App {i}"),
                launch_path: format!(r"C:\App{i}.exe"),
                args: None,
                icon_base64: None,
                source: "startMenu".into(),
            })
            .collect();
        let stats = vec![AppLaunchStat {
            app_key: r"c:\app4.exe".into(),
            launch_count: 20,
            last_launched_ms: u64::MAX / 2,
        }];
        let top = select_frequent_app_indices(&apps, &stats, 5);
        assert_eq!(top.len(), 5);
        assert_eq!(top[0], 4);
    }

    #[test]
    fn az_jump_rail_has_no_vertical_overlap_for_all_27_letters() {
        let (slot_h, pill_h) = az_jump_rail_metrics();
        assert!(
            slot_h >= 13.5,
            "A-Z rail slot_height too cramped: {slot_h:.2}"
        );
        assert!(
            pill_h <= slot_h,
            "Active pill ({pill_h:.2}) exceeds slot height ({slot_h:.2})"
        );
        const {
            assert!(AZ_RAIL_TOP_OFFSET + AZ_RAIL_HEIGHT <= SEARCH_BODY_HEIGHT_DIP - 42.0);
        }
    }

    #[test]
    fn win_search_power_buttons_fit_all_four_labels_without_truncation() {
        let rects = search_power_button_rects(20.0, SEARCH_BODY_WIDTH_DIP, 518.0);
        assert!(rects[0].width >= 64.0, "Lock button too narrow");
        assert!(rects[1].width >= 68.0, "Sleep button too narrow");
        assert!(rects[2].width >= 78.0, "Restart button too narrow");
        assert!(rects[3].width >= 90.0, "Shut down button too narrow");
        for pair in rects.windows(2) {
            assert!(pair[0].right() < pair[1].x, "Power buttons overlap");
        }
    }

    #[test]
    fn quick_calc_evaluates_precedence_parens_decimals_unary_and_shorthand() {
        assert_eq!(
            evaluate_quick_calc("2 + 3 * 4"),
            Some(QuickCalcResult {
                display: String::from("= 14"),
                plain: String::from("14"),
            })
        );
        assert_eq!(
            evaluate_quick_calc("(2 + 3) * 4"),
            Some(QuickCalcResult {
                display: String::from("= 20"),
                plain: String::from("20"),
            })
        );
        assert_eq!(
            evaluate_quick_calc("((10.5 - 2.5) * 3) / 4"),
            Some(QuickCalcResult {
                display: String::from("= 6"),
                plain: String::from("6"),
            })
        );
        assert_eq!(
            evaluate_quick_calc("-5 + 12"),
            Some(QuickCalcResult {
                display: String::from("= 7"),
                plain: String::from("7"),
            })
        );
        assert_eq!(
            evaluate_quick_calc("-(3 + 4) * 2"),
            Some(QuickCalcResult {
                display: String::from("= -14"),
                plain: String::from("-14"),
            })
        );
        assert_eq!(
            evaluate_quick_calc("17 % 5"),
            Some(QuickCalcResult {
                display: String::from("= 2"),
                plain: String::from("2"),
            })
        );
        assert_eq!(
            evaluate_quick_calc("1,500 x 107.3"),
            Some(QuickCalcResult {
                display: String::from("= 160,950"),
                plain: String::from("160950"),
            })
        );
        assert_eq!(
            evaluate_quick_calc("10 / 4"),
            Some(QuickCalcResult {
                display: String::from("= 2.5"),
                plain: String::from("2.5"),
            })
        );
    }

    #[test]
    fn quick_calc_rejects_app_names_bare_numbers_div_zero_and_abuse() {
        for rejected in [
            "7-Zip",
            "1Password",
            "2026",
            "42",
            "-42",
            "100%",
            "10 / 0",
            "10 % 0",
            "5 / (3 - 3)",
            "notepad",
            "1 +",
            "",
        ] {
            assert_eq!(
                evaluate_quick_calc(rejected),
                None,
                "expected None for query `{rejected}`"
            );
        }
        let deep = format!("{}1+1{}", "(".repeat(40), ")".repeat(40));
        assert_eq!(evaluate_quick_calc(&deep), None);
        let huge = "999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999999 * 10";
        assert_eq!(evaluate_quick_calc(huge), None);
    }
}
