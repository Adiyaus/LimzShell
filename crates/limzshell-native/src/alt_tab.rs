use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, ManuallyDrop};
use std::ptr::null_mut;
use std::rc::Rc;
use std::time::Instant;

use limzshell_core::models::{RunningApp, ShellCustomizationConfig, SurfaceThemePreset};
use limzshell_core::os::wic::image_bytes_to_rgba;
use limzshell_core::services::preview::RawWindowPreviewBgra;
use limzshell_core::services::switcher::step_switcher_index;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{
    GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::{D2D1_COLOR_F, D2D_RECT_F};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_DRAW_TEXT_OPTIONS_CLIP, D2D1_ELLIPSE,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_DELETE;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, LoadCursorW, PostMessageW,
    RegisterClassExW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_USERDATA, HWND_TOPMOST,
    IDC_ARROW, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WM_CLOSE,
    WM_DESTROY, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::bridge::{
    CoreBridge, CORE_EVENT_ALT_TAB_CANCEL, CORE_EVENT_ALT_TAB_CLOSE_SELECTED,
    CORE_EVENT_ALT_TAB_COMMIT, CORE_EVENT_ALT_TAB_STEP, CORE_EVENT_PREVIEW_READY,
    WM_APP_CORE_EVENT,
};
use crate::dock_graphics::{create_bitmap_from_pbgra, create_bitmap_from_rgba};
use crate::dock_state::{CENTER_ALTTAB_BODY_HEIGHT, CENTER_ALTTAB_MAX_BODY_WIDTH};
use crate::dock_window::{primary_monitor_rect_and_scale, EmbeddedBodySnapshot};
use crate::gpu::{
    ensure_lazy_window_surface, is_device_lost, SharedGraphicsDevice, WindowRenderSurface,
};
use crate::icons::{draw_lucide_centered, LucideIcon};
use crate::layout::RectF;
use crate::spring::{
    compute_dock_overlay_window_pos, DockCenterAnchorSnapshot, OverlayMorphPhase,
    OverlayMorphState, SpringValue, MAX_DT_SECS,
};
use crate::theme::{Rgba, ThemePalette};
use crate::window::{
    apply_window_region, compute_dock_overlay_region_rects, decode_lparam_coords, RegionRect,
};

const ALTTAB_CLASS_NAME: PCWSTR = w!("LimzShellNativeAltTab");
const WM_DISPLAYCHANGE: u32 = 0x007E;
const ALTTAB_WINDOW_TITLE: PCWSTR = w!("LimzShell AltTab Switcher");
const ALTTAB_MAX_BODY_WIDTH_DIP: f32 = CENTER_ALTTAB_MAX_BODY_WIDTH;
const ALTTAB_BODY_HEIGHT_DIP: f32 = CENTER_ALTTAB_BODY_HEIGHT;
const ALTTAB_CANVAS_WIDTH_DIP: f32 = ALTTAB_MAX_BODY_WIDTH_DIP + 4.0;
const ALTTAB_CANVAS_HEIGHT_DIP: f32 = ALTTAB_BODY_HEIGHT_DIP + 4.0;
const MAX_VISIBLE_CARDS: usize = 5;
const CARD_WIDTH_DIP: f32 = 164.0;
const CARD_HEIGHT_DIP: f32 = 152.0;
const CARD_GAP_DIP: f32 = 10.0;
const DECK_PAD_X_DIP: f32 = 14.0;
const DECK_HEADER_HEIGHT_DIP: f32 = 28.0;
const DECK_BOTTOM_PAD_DIP: f32 = 12.0;

#[derive(Debug, Clone, PartialEq)]
pub struct AltTabDeckLayout {
    pub cards: Vec<RectF>,
    pub total_content_width: f32,
    pub max_scroll_x: f32,
}

pub fn compute_alttab_target_body_width(window_count: usize) -> f32 {
    let visible = window_count.clamp(1, MAX_VISIBLE_CARDS);
    let cards_w =
        (visible as f32) * CARD_WIDTH_DIP + ((visible.saturating_sub(1)) as f32) * CARD_GAP_DIP;
    (cards_w + DECK_PAD_X_DIP * 2.0).clamp(260.0, ALTTAB_MAX_BODY_WIDTH_DIP)
}

pub fn remove_switcher_item<T>(
    items: &mut Vec<T>,
    selected_idx: &mut usize,
    remove_idx: usize,
) -> Option<T> {
    if remove_idx >= items.len() {
        return None;
    }
    let removed = items.remove(remove_idx);
    if items.is_empty() {
        *selected_idx = 0;
    } else if remove_idx < *selected_idx {
        *selected_idx = selected_idx.saturating_sub(1);
    } else {
        *selected_idx = (*selected_idx).min(items.len() - 1);
    }
    Some(removed)
}

fn card_close_button_rect(card: RectF) -> RectF {
    RectF {
        x: card.right() - 22.0,
        y: card.y + 6.0,
        width: 16.0,
        height: 16.0,
    }
}

pub fn compute_horizontal_deck_layout(
    count: usize,
    viewport_w: f32,
    viewport_h: f32,
) -> AltTabDeckLayout {
    if count == 0 {
        return AltTabDeckLayout {
            cards: Vec::new(),
            total_content_width: 0.0,
            max_scroll_x: 0.0,
        };
    }
    let cards_span_w =
        (count as f32) * CARD_WIDTH_DIP + ((count.saturating_sub(1)) as f32) * CARD_GAP_DIP;
    let total_content_width = cards_span_w + DECK_PAD_X_DIP * 2.0;
    let max_scroll_x = (total_content_width - viewport_w).max(0.0);
    let origin_x = if max_scroll_x <= 0.0 {
        ((viewport_w - cards_span_w) * 0.5).max(DECK_PAD_X_DIP)
    } else {
        DECK_PAD_X_DIP
    };
    let avail_card_h = (viewport_h - DECK_HEADER_HEIGHT_DIP - DECK_BOTTOM_PAD_DIP).max(80.0);
    let card_h = avail_card_h.min(CARD_HEIGHT_DIP);
    let card_y = DECK_HEADER_HEIGHT_DIP + ((avail_card_h - card_h) * 0.5).max(0.0);

    let cards = (0..count)
        .map(|i| RectF {
            x: origin_x + (i as f32) * (CARD_WIDTH_DIP + CARD_GAP_DIP),
            y: card_y,
            width: CARD_WIDTH_DIP,
            height: card_h,
        })
        .collect();

    AltTabDeckLayout {
        cards,
        total_content_width,
        max_scroll_x,
    }
}

pub fn compute_target_scroll_x(
    deck: &AltTabDeckLayout,
    selected_idx: usize,
    viewport_w: f32,
) -> f32 {
    if deck.max_scroll_x <= 0.0 {
        return 0.0;
    }
    let Some(card) = deck.cards.get(selected_idx) else {
        return 0.0;
    };
    let card_center = card.x + card.width * 0.5;
    (card_center - viewport_w * 0.5).clamp(0.0, deck.max_scroll_x)
}

struct AltTabFormats {
    header: IDWriteTextFormat,
    hint: IDWriteTextFormat,
    title: IDWriteTextFormat,
    badge: IDWriteTextFormat,
}

struct AltTabState {
    hwnd: HWND,
    scale: f32,
    palette: ThemePalette,
    gpu: Rc<RefCell<SharedGraphicsDevice>>,
    surface: Option<WindowRenderSurface>,
    formats: AltTabFormats,
    core: Rc<RefCell<CoreBridge>>,
    windows: Vec<RunningApp>,
    selected_idx: usize,
    hovered_card: Option<usize>,
    hovered_close_card: Option<usize>,
    highlight_x: SpringValue,
    scroll_x: SpringValue,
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
    pending_open_reverse: Option<bool>,
    /// Preview and icon bitmaps are strictly dropped on close settle to preserve idle memory budget.
    preview_bitmaps: HashMap<isize, ID2D1Bitmap1>,
    icon_bitmaps: HashMap<isize, ID2D1Bitmap1>,
    dirty: bool,
}

impl AltTabState {
    fn target_body_width(&self) -> f32 {
        compute_alttab_target_body_width(self.windows.len())
    }

    fn active_viewport(&self) -> (f32, f32) {
        let w = if self.embedded_w > 20.0 {
            self.embedded_w
        } else {
            self.target_body_width()
        };
        let h = if self.embedded_h > 20.0 {
            self.embedded_h
        } else {
            ALTTAB_BODY_HEIGHT_DIP
        };
        (w, h)
    }

    fn deck_layout(&self) -> AltTabDeckLayout {
        let (w, h) = self.active_viewport();
        compute_horizontal_deck_layout(self.windows.len(), w, h)
    }

    fn visible_card_rects(&self) -> Vec<(usize, RectF)> {
        let (avail_w, _) = self.active_viewport();
        let deck = self.deck_layout();
        let scroll = self.scroll_x.position;
        deck.cards
            .into_iter()
            .enumerate()
            .filter_map(|(idx, card)| {
                let shifted = RectF {
                    x: card.x - scroll,
                    ..card
                };
                (shifted.right() >= 0.0 && shifted.x <= avail_w).then_some((idx, shifted))
            })
            .collect()
    }

    fn sync_selection_springs(&mut self, snap: bool) {
        let (avail_w, _) = self.active_viewport();
        let deck = self.deck_layout();
        let target_scroll = compute_target_scroll_x(&deck, self.selected_idx, avail_w);
        let target_highlight = deck
            .cards
            .get(self.selected_idx)
            .map(|c| c.x)
            .unwrap_or(DECK_PAD_X_DIP);
        if snap {
            self.scroll_x.snap_to(target_scroll);
            self.highlight_x.snap_to(target_highlight);
        } else {
            self.scroll_x.set_target(target_scroll);
            self.highlight_x.set_target(target_highlight);
        }
    }

    fn request_nearby_previews(&self) {
        let len = self.windows.len();
        if len == 0 {
            return;
        }
        let start = self.selected_idx.saturating_sub(3);
        let end = (self.selected_idx + 4).min(len);
        let core = self.core.borrow();
        for win in &self.windows[start..end] {
            if !self.preview_bitmaps.contains_key(&win.hwnd) {
                core.request_alt_tab_preview_async(win.hwnd, self.hwnd);
            }
        }
    }

    fn load_window_icons(&mut self) {
        self.icon_bitmaps.clear();
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let core = self.core.borrow();
        for win in &self.windows {
            let key = win
                .executable_path
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(win.app_key.as_str());
            let hwnd = Some(HWND(win.hwnd as *mut c_void));
            if let Some(png) = core.get_app_icon_png_bytes(key, hwnd) {
                if let Some((w, h, rgba)) = image_bytes_to_rgba(&png, 32) {
                    if let Some(bmp) = create_bitmap_from_rgba(&surface.d2d_ctx, w, h, &rgba) {
                        self.icon_bitmaps.insert(win.hwnd, bmp);
                    }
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
            width: self.embedded_w.min(ALTTAB_CANVAS_WIDTH_DIP),
            height: self.embedded_h.min(ALTTAB_CANVAS_HEIGHT_DIP),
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
            self.sync_selection_springs(false);
            self.dirty = true;
            self.sync_window_region();
        }
    }

    fn open_from_dock(&mut self, anchor: DockCenterAnchorSnapshot, reverse: bool) -> bool {
        self.windows = self.core.borrow().collect_switcher_windows();
        if self.windows.is_empty() {
            self.core.borrow().set_switcher_active(false);
            return false;
        }
        self.selected_idx = if self.windows.len() > 1 {
            if reverse {
                self.windows.len() - 1
            } else {
                1
            }
        } else {
            0
        };
        self.hovered_card = None;
        self.hovered_close_card = None;
        self.preview_bitmaps.clear();

        let scale = if anchor.scale.is_finite() && anchor.scale > 0.25 {
            anchor.scale
        } else {
            1.0
        };
        let w_px = (ALTTAB_CANVAS_WIDTH_DIP * scale).round().max(1.0) as u32;
        let h_px = (ALTTAB_CANVAS_HEIGHT_DIP * scale).round().max(1.0) as u32;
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
            self.preview_bitmaps.clear();
            self.icon_bitmaps.clear();
        }

        self.load_window_icons();
        self.request_nearby_previews();

        let (win_x, win_y, center_x) = compute_dock_overlay_window_pos(
            anchor,
            ALTTAB_CANVAS_WIDTH_DIP,
            ALTTAB_CANVAS_HEIGHT_DIP,
            2.0,
        );
        self.anchor_monitor_rect = anchor.monitor_rect;
        self.win_y_px = win_y;
        self.last_win_x_px = Some(win_x);
        self.last_win_y_px = Some(win_y);
        self.capsule_center_x = center_x;
        let target_w = self.target_body_width();
        self.embedded_w = target_w;
        self.embedded_h = ALTTAB_BODY_HEIGHT_DIP;
        self.embedded_alpha = 1.0;
        self.morph
            .begin_open(anchor, target_w, ALTTAB_BODY_HEIGHT_DIP, 16.0, false);

        self.sync_selection_springs(true);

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
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        true
    }

    fn step_selection(&mut self, reverse: bool) {
        self.selected_idx = step_switcher_index(self.selected_idx, self.windows.len(), reverse);
        self.sync_selection_springs(false);
        self.request_nearby_previews();
        self.last_frame = Instant::now();
        self.dirty = true;
    }

    fn close_window_at(&mut self, idx: usize) {
        if !self.morph.is_open_or_opening() {
            return;
        }
        let Some(removed) = remove_switcher_item(&mut self.windows, &mut self.selected_idx, idx)
        else {
            return;
        };
        // Non-blocking WM_CLOSE so apps with "Save changes?" prompts handle dismissal safely.
        unsafe {
            let _ = PostMessageW(
                HWND(removed.hwnd as *mut c_void),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
        }
        self.preview_bitmaps.remove(&removed.hwnd);
        self.icon_bitmaps.remove(&removed.hwnd);
        self.hovered_card = None;
        self.hovered_close_card = None;
        if self.windows.is_empty() {
            self.begin_close();
        } else {
            self.sync_selection_springs(false);
            self.request_nearby_previews();
            self.last_frame = Instant::now();
            self.dirty = true;
        }
    }

    fn on_commit(&mut self) {
        if !self.morph.is_open_or_opening() {
            return;
        }
        let target = self.windows.get(self.selected_idx).map(|w| w.hwnd);
        // Activate target window immediately (zero latency) while reverse-morphing back to Center Apps Dock.
        if let Some(h) = target {
            self.core.borrow().activate_window(h);
        }
        self.begin_close();
    }

    fn begin_close(&mut self) {
        if !self.morph.is_open_or_opening() {
            return;
        }
        self.hovered_card = None;
        self.hovered_close_card = None;
        self.core.borrow().set_switcher_active(false);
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
        self.core.borrow().set_switcher_active(false);
        self.morph.begin_close(true);
        self.finish_hide_cleanup();
    }

    fn finish_hide_cleanup(&mut self) {
        self.hovered_card = None;
        self.hovered_close_card = None;
        self.preview_bitmaps.clear();
        self.icon_bitmaps.clear();
        self.windows.clear();
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.sync_window_region();
    }

    fn upload_preview(&mut self, frame: &RawWindowPreviewBgra) {
        if !self.morph.is_open_or_opening() {
            return;
        }
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        if let Some(bmp) =
            create_bitmap_from_pbgra(&surface.d2d_ctx, frame.width, frame.height, &frame.pbgra)
        {
            self.preview_bitmaps.insert(frame.hwnd, bmp);
            self.dirty = true;
        }
    }

    fn is_animating(&self) -> bool {
        self.morph.is_animating()
            || (self.morph.is_visible()
                && (!self.highlight_x.is_settled(0.4, 1.0) || !self.scroll_x.is_settled(0.4, 1.0)))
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
        if !self.highlight_x.is_settled(0.4, 1.0) {
            self.highlight_x.step(dt, false);
            if self.highlight_x.is_settled(0.4, 1.0) {
                self.highlight_x.snap_to(self.highlight_x.target);
            }
            self.dirty = true;
        }
        if !self.scroll_x.is_settled(0.4, 1.0) {
            self.scroll_x.step(dt, false);
            if self.scroll_x.is_settled(0.4, 1.0) {
                self.scroll_x.snap_to(self.scroll_x.target);
            }
            self.dirty = true;
        }
    }

    fn render_if_dirty(&mut self) -> bool {
        if !self.morph.is_visible() || !self.dirty {
            return false;
        }
        self.dirty = false;
        let w_px = (ALTTAB_CANVAS_WIDTH_DIP * self.scale).round().max(1.0) as u32;
        let h_px = (ALTTAB_CANVAS_HEIGHT_DIP * self.scale).round().max(1.0) as u32;
        if ensure_lazy_window_surface(
            &mut self.surface,
            &self.gpu,
            self.hwnd,
            true,
            w_px,
            h_px,
            self.scale,
        ) {
            self.preview_bitmaps.clear();
            self.icon_bitmaps.clear();
        }
        if self.surface.is_none() {
            return false;
        }
        let res = self.draw_frame();
        if let Err(err) = res {
            if is_device_lost(err.code()) {
                self.surface = None;
                self.preview_bitmaps.clear();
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
            width: self.embedded_w.clamp(1.0, ALTTAB_CANVAS_WIDTH_DIP),
            height: self.embedded_h.clamp(1.0, ALTTAB_CANVAS_HEIGHT_DIP),
        };
        let content_alpha = (self.morph.content_alpha() * self.embedded_alpha).clamp(0.0, 1.0);

        unsafe {
            ctx.BeginDraw();
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            // Zero outer shell/border: merges inside BottomDockHost's vertical center_island.
            if content_alpha > 0.02
                && !self.windows.is_empty()
                && self.embedded_w > 8.0
                && self.embedded_h > 8.0
            {
                let clip_geom: windows::Win32::Graphics::Direct2D::ID2D1Geometry = self
                    .gpu
                    .borrow()
                    .d2d_factory
                    .CreateRoundedRectangleGeometry(&rr(clip_rect, 12.0))?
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
                self.draw_cards_interior(p);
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

    fn draw_cards_interior(&self, p: ThemePalette) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let ctx = &surface.d2d_ctx;
        let (avail_w, _) = self.active_viewport();
        let deck = self.deck_layout();
        if deck.cards.is_empty() {
            return;
        }
        let sample_card = deck.cards[0];
        let scroll = self.scroll_x.position;

        // Compact header strip: window counter + keyboard hint.
        let header_r = RectF {
            x: DECK_PAD_X_DIP,
            y: 7.0,
            width: (avail_w - DECK_PAD_X_DIP * 2.0).max(80.0),
            height: 16.0,
        };
        let counter = format!(
            "Windows \u{00B7} {} / {}",
            self.selected_idx + 1,
            self.windows.len()
        );
        self.draw_text(&counter, &self.formats.header, header_r, p.text_secondary);
        if avail_w >= 340.0 {
            self.draw_text(
                "Tab / \u{2190} \u{2192} \u{00B7} Del Close \u{00B7} Esc",
                &self.formats.hint,
                header_r,
                p.text_muted,
            );
        }

        unsafe {
            // Spring-animated selection highlight sliding horizontally in deck space.
            let sel_r = RectF {
                x: self.highlight_x.position - scroll,
                y: sample_card.y,
                width: sample_card.width,
                height: sample_card.height,
            };
            surface.solid_brush.SetColor(&p.tile_active_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(sel_r, 12.0), &surface.solid_brush);
            surface.solid_brush.SetColor(&p.tile_active_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(sel_r, 12.0), &surface.solid_brush, 1.0, None);
            let sel_bar = RectF {
                x: sel_r.x + 22.0,
                y: sel_r.bottom() - 2.0,
                width: (sel_r.width - 44.0).max(16.0),
                height: 2.0,
            };
            surface.solid_brush.SetColor(&p.accent.to_d2d());
            ctx.FillRoundedRectangle(&rr(sel_bar, 1.0), &surface.solid_brush);

            for (abs_i, content_card) in deck.cards.into_iter().enumerate() {
                let card = RectF {
                    x: content_card.x - scroll,
                    ..content_card
                };
                if card.right() < -4.0 || card.x > avail_w + 4.0 {
                    continue;
                }
                let Some(win) = self.windows.get(abs_i) else {
                    continue;
                };
                if abs_i != self.selected_idx {
                    let bg = if self.hovered_card == Some(abs_i) {
                        p.hover_bg
                    } else {
                        p.card_bg
                    };
                    surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(card, 12.0), &surface.solid_brush);
                    surface.solid_brush.SetColor(&p.card_border.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(card, 12.0), &surface.solid_brush, 1.0, None);
                }

                // App icon (16x16) + truncated window title.
                let icon_r = RectF {
                    x: card.x + 8.0,
                    y: card.y + 7.0,
                    width: 16.0,
                    height: 16.0,
                };
                if let Some(icon_bmp) = self.icon_bitmaps.get(&win.hwnd) {
                    ctx.DrawBitmap(
                        icon_bmp,
                        Some(&to_d2d_rect(icon_r)),
                        1.0,
                        D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                        None,
                        None,
                    );
                } else {
                    surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(icon_r, 4.0), &surface.solid_brush);
                    let initial: String = win
                        .title
                        .chars()
                        .find(|c| c.is_alphanumeric())
                        .map(|c| c.to_ascii_uppercase().to_string())
                        .unwrap_or_else(|| String::from("W"));
                    self.draw_text(&initial, &self.formats.badge, icon_r, p.text_secondary);
                }

                let is_hovered = self.hovered_card == Some(abs_i);
                let title_r = RectF {
                    x: card.x + 28.0,
                    y: card.y + 7.0,
                    width: (card.width - if is_hovered { 54.0 } else { 36.0 }).max(20.0),
                    height: 17.0,
                };
                self.draw_text(
                    &win.title,
                    &self.formats.title,
                    title_r,
                    if abs_i == self.selected_idx {
                        p.text_primary
                    } else {
                        p.text_body
                    },
                );

                if is_hovered {
                    let close_r = card_close_button_rect(card);
                    let close_hov = self.hovered_close_card == Some(abs_i);
                    let close_bg = if close_hov {
                        p.semantic_crimson_soft
                    } else {
                        p.hover_bg
                    };
                    let close_fg = if close_hov {
                        p.semantic_crimson
                    } else {
                        p.text_secondary
                    };
                    let cx = close_r.x + close_r.width * 0.5;
                    let cy = close_r.y + close_r.height * 0.5;
                    let circle = D2D1_ELLIPSE {
                        point: windows::Win32::Graphics::Direct2D::Common::D2D_POINT_2F {
                            x: cx,
                            y: cy,
                        },
                        radiusX: close_r.width * 0.5,
                        radiusY: close_r.height * 0.5,
                    };
                    surface.solid_brush.SetColor(&close_bg.to_d2d());
                    ctx.FillEllipse(&circle, &surface.solid_brush);
                    if close_hov {
                        surface
                            .solid_brush
                            .SetColor(&p.semantic_crimson.with_alpha(0.55).to_d2d());
                        ctx.DrawEllipse(&circle, &surface.solid_brush, 1.0, None);
                    }
                    let gpu = self.gpu.borrow();
                    draw_lucide_centered(
                        ctx,
                        &gpu,
                        &surface.solid_brush,
                        LucideIcon::X,
                        cx,
                        cy,
                        9.5,
                        close_fg,
                    );
                }

                // Rounded-clipped thumbnail frame (concentric R_inner = 12 - 6 = 6).
                let thumb_r = RectF {
                    x: card.x + 6.0,
                    y: card.y + 29.0,
                    width: (card.width - 12.0).max(24.0),
                    height: (card.height - 39.0).max(24.0),
                };
                let thumb_rr = rr(thumb_r, 6.0);
                surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                ctx.FillRoundedRectangle(&thumb_rr, &surface.solid_brush);

                if let Some(bmp) = self.preview_bitmaps.get(&win.hwnd) {
                    if let Ok(clip) = self
                        .gpu
                        .borrow()
                        .d2d_factory
                        .CreateRoundedRectangleGeometry(&thumb_rr)
                    {
                        let layer = D2D1_LAYER_PARAMETERS1 {
                            contentBounds: to_d2d_rect(thumb_r),
                            geometricMask: ManuallyDrop::new(Some(clip.into())),
                            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                            maskTransform: Matrix3x2::identity(),
                            opacity: 1.0,
                            opacityBrush: ManuallyDrop::new(None),
                            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                        };
                        ctx.PushLayer(&layer, None);
                        ctx.DrawBitmap(
                            bmp,
                            Some(&to_d2d_rect(thumb_r)),
                            1.0,
                            D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                            None,
                            None,
                        );
                        ctx.PopLayer();
                        let _ = ManuallyDrop::into_inner(layer.geometricMask);
                        let _ = ManuallyDrop::into_inner(layer.opacityBrush);
                    }
                } else {
                    let badge = if win.is_minimized {
                        "Minimized"
                    } else {
                        win.process_name.as_str()
                    };
                    self.draw_text(badge, &self.formats.badge, thumb_r, p.text_secondary);
                }

                surface.solid_brush.SetColor(&p.divider.to_d2d());
                ctx.DrawRoundedRectangle(&thumb_rr, &surface.solid_brush, 1.0, None);
            }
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

pub struct AltTabSwitcherHost {
    hwnd: HWND,
    state: *mut AltTabState,
}

impl AltTabSwitcherHost {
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
            lpfnWndProc: Some(alttab_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: cursor,
            lpszClassName: ALTTAB_CLASS_NAME,
            ..Default::default()
        };
        if unsafe { RegisterClassExW(&wc) } == 0
            && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS
        {
            return Err(String::from("RegisterClassExW(AltTab) failed"));
        }

        let (_, scale) = primary_monitor_rect_and_scale();
        let w_px = (ALTTAB_CANVAS_WIDTH_DIP * scale).round().max(1.0) as u32;
        let h_px = (ALTTAB_CANVAS_HEIGHT_DIP * scale).round().max(1.0) as u32;

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                ALTTAB_CLASS_NAME,
                ALTTAB_WINDOW_TITLE,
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
        .map_err(|e| format!("CreateWindowExW(AltTab) failed: {e}"))?;

        let formats = {
            let dev = gpu.borrow();
            AltTabFormats {
                header: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                hint: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    10.5,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                )?,
                title: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    11.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                badge: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
            }
        };

        core.borrow().register_alt_tab_hwnd(hwnd);

        let palette = ThemePalette::resolve(
            config.surface_theme,
            config.accent_color,
            config.border_style,
        );
        let state_ptr = Box::into_raw(Box::new(AltTabState {
            hwnd,
            scale,
            palette,
            gpu,
            surface: None,
            formats,
            core,
            windows: Vec::new(),
            selected_idx: 0,
            hovered_card: None,
            hovered_close_card: None,
            highlight_x: SpringValue::new(0.0, 520.0, 38.0, 0.75),
            scroll_x: SpringValue::new(0.0, 420.0, 36.0, 0.80),
            morph: OverlayMorphState::default(),
            anchor_monitor_rect: RECT::default(),
            win_y_px: 0,
            last_win_x_px: None,
            last_win_y_px: None,
            embedded_w: 0.0,
            embedded_h: 0.0,
            embedded_alpha: 0.0,
            capsule_center_x: ALTTAB_CANVAS_WIDTH_DIP * 0.5,
            last_frame: Instant::now(),
            last_region_sig: Vec::new(),
            pending_open_reverse: None,
            preview_bitmaps: HashMap::new(),
            icon_bitmaps: HashMap::new(),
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

    pub fn open_from_dock(&self, anchor: DockCenterAnchorSnapshot, reverse: bool) -> bool {
        unsafe { (*self.state).open_from_dock(anchor, reverse) }
    }

    pub fn force_hide_immediate(&self) {
        unsafe { (*self.state).force_hide_immediate() };
    }

    pub fn take_pending_open_request(&self) -> Option<bool> {
        unsafe { (*self.state).pending_open_reverse.take() }
    }

    pub fn is_animating(&self) -> bool {
        unsafe { (*self.state).is_animating() }
    }

    pub fn sync_embedded_body(&self, body: Option<EmbeddedBodySnapshot>) {
        unsafe { (*self.state).sync_embedded_body(body) };
    }

    pub fn target_body_width_dip(&self) -> f32 {
        unsafe { (*self.state).target_body_width() }
    }

    pub fn is_open_or_opening(&self) -> bool {
        unsafe { (*self.state).morph.is_open_or_opening() }
    }

    pub fn is_visible(&self) -> bool {
        unsafe { (*self.state).morph.is_visible() }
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

impl Drop for AltTabSwitcherHost {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            if !self.state.is_null() {
                let _ = Box::from_raw(self.state);
                self.state = null_mut();
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn alttab_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AltTabState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_APP_CORE_EVENT => {
            match wparam.0 {
                CORE_EVENT_ALT_TAB_STEP => {
                    let reverse = lparam.0 != 0;
                    if st.morph.is_open_or_opening() {
                        st.step_selection(reverse);
                    } else {
                        // Defer open to main.rs for Center Apps Dock anchor snapshot + same-VBlank swap.
                        st.pending_open_reverse = Some(reverse);
                    }
                }
                CORE_EVENT_ALT_TAB_COMMIT => {
                    st.on_commit();
                }
                CORE_EVENT_ALT_TAB_CANCEL => {
                    st.begin_close();
                }
                CORE_EVENT_ALT_TAB_CLOSE_SELECTED => {
                    if st.morph.is_open_or_opening() {
                        let idx = st.selected_idx;
                        st.close_window_at(idx);
                    }
                }
                CORE_EVENT_PREVIEW_READY => {
                    let frame = st.core.borrow().take_ready_preview();
                    if let Some(frame) = frame {
                        st.upload_preview(&frame);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_DELETE.0 && st.morph.is_open_or_opening() {
                let idx = st.selected_idx;
                st.close_window_at(idx);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / st.scale;
            let ly = cy as f32 / st.scale;
            let hit_card = st
                .visible_card_rects()
                .into_iter()
                .find(|(_, r)| r.contains(lx, ly));
            let next_card = hit_card.map(|(i, _)| i);
            let next_close =
                hit_card.and_then(|(i, r)| card_close_button_rect(r).contains(lx, ly).then_some(i));
            if next_card != st.hovered_card || next_close != st.hovered_close_card {
                st.hovered_card = next_card;
                st.hovered_close_card = next_close;
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / st.scale;
            let ly = cy as f32 / st.scale;
            if let Some((abs_i, card_r)) = st
                .visible_card_rects()
                .into_iter()
                .find(|(_, r)| r.contains(lx, ly))
            {
                if card_close_button_rect(card_r).contains(lx, ly) {
                    st.close_window_at(abs_i);
                } else {
                    st.selected_idx = abs_i;
                    st.on_commit();
                }
            }
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / st.scale;
            let ly = cy as f32 / st.scale;
            if let Some((abs_i, _)) = st
                .visible_card_rects()
                .into_iter()
                .find(|(_, r)| r.contains(lx, ly))
            {
                st.close_window_at(abs_i);
            }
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
    fn horizontal_deck_places_cards_side_by_side_and_centers_when_fitting() {
        let viewport_w = compute_alttab_target_body_width(3);
        let deck = compute_horizontal_deck_layout(3, viewport_w, ALTTAB_BODY_HEIGHT_DIP);
        assert_eq!(deck.cards.len(), 3);
        assert_eq!(deck.max_scroll_x, 0.0);
        for i in 0..2 {
            assert!(
                deck.cards[i + 1].x > deck.cards[i].right(),
                "cards must be arranged horizontally without overlap"
            );
            assert!((deck.cards[i + 1].y - deck.cards[i].y).abs() < 0.01);
            assert!((deck.cards[i + 1].height - deck.cards[i].height).abs() < 0.01);
        }
        for idx in 0..3 {
            assert_eq!(compute_target_scroll_x(&deck, idx, viewport_w), 0.0);
        }
    }

    #[test]
    fn horizontal_deck_scrolls_smoothly_to_keep_selected_card_in_viewport() {
        let viewport_w = compute_alttab_target_body_width(8);
        let deck = compute_horizontal_deck_layout(8, viewport_w, ALTTAB_BODY_HEIGHT_DIP);
        assert_eq!(deck.cards.len(), 8);
        assert!(deck.max_scroll_x > 200.0);

        let mut prev_scroll = 0.0_f32;
        for idx in 0..8 {
            let target_scroll = compute_target_scroll_x(&deck, idx, viewport_w);
            assert!(target_scroll >= prev_scroll - 0.01);
            prev_scroll = target_scroll;

            let card = deck.cards[idx];
            let vis_left = card.x - target_scroll;
            let vis_right = card.right() - target_scroll;
            assert!(
                vis_left >= 0.0 && vis_right <= viewport_w + 0.5,
                "selected card {idx} [{vis_left}..{vis_right}] escaped viewport [0..{viewport_w}]"
            );
        }
        assert!(
            compute_target_scroll_x(&deck, 5, viewport_w)
                > compute_target_scroll_x(&deck, 2, viewport_w)
        );
    }

    #[test]
    fn target_body_width_scales_with_window_count_and_clamps_to_bounds() {
        let w1 = compute_alttab_target_body_width(1);
        let w2 = compute_alttab_target_body_width(2);
        let w3 = compute_alttab_target_body_width(3);
        let w5 = compute_alttab_target_body_width(5);
        let w9 = compute_alttab_target_body_width(9);

        assert!(w1 >= 260.0);
        assert!(w2 > w1);
        assert!(w3 > w2);
        assert!(w5 > w3);
        assert!((w5 - ALTTAB_MAX_BODY_WIDTH_DIP).abs() < 0.01);
        assert!((w9 - ALTTAB_MAX_BODY_WIDTH_DIP).abs() < 0.01);
    }

    #[test]
    fn remove_switcher_item_clamps_and_recalculates_selected_index() {
        // Remove first element while selected is middle -> selected shifts left by 1.
        let mut items = vec![10, 20, 30, 40];
        let mut sel = 2usize;
        assert_eq!(remove_switcher_item(&mut items, &mut sel, 0), Some(10));
        assert_eq!(items, vec![20, 30, 40]);
        assert_eq!(sel, 1);

        // Remove middle (currently selected) -> selected stays at same index (now 40).
        assert_eq!(remove_switcher_item(&mut items, &mut sel, 1), Some(30));
        assert_eq!(items, vec![20, 40]);
        assert_eq!(sel, 1);

        // Remove last (currently selected) -> selected clamps to new last index (0).
        assert_eq!(remove_switcher_item(&mut items, &mut sel, 1), Some(40));
        assert_eq!(items, vec![20]);
        assert_eq!(sel, 0);

        // Remove final remaining item -> list becomes empty, selected stays 0.
        assert_eq!(remove_switcher_item(&mut items, &mut sel, 0), Some(20));
        assert!(items.is_empty());
        assert_eq!(sel, 0);

        // Out-of-bounds remove is a safe no-op.
        assert_eq!(remove_switcher_item(&mut items, &mut sel, 0), None);
        assert_eq!(sel, 0);
    }
}
