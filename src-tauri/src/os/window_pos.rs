use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWCP_DONOTROUND, DWMWA_BORDER_COLOR,
    DWMWA_COLOR_NONE, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::System::Power::{
    RegisterPowerSettingNotification, UnregisterPowerSettingNotification, HPOWERNOTIFY,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, SetFocus, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, GetCursorPos, GetForegroundWindow,
    GetWindowLongPtrW, GetWindowThreadProcessId, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, ASFW_ANY, DEVICE_NOTIFY_WINDOW_HANDLE, GWL_EXSTYLE, GWL_STYLE,
    HWND_TOPMOST, PBT_APMPOWERSTATUSCHANGE, PBT_POWERSETTINGCHANGE, STYLESTRUCT,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, WM_MENUCHAR, WM_NCACTIVATE, WM_NCCALCSIZE,
    WM_NCDESTROY, WM_NCPAINT, WM_POWERBROADCAST, WM_STYLECHANGING, WS_BORDER, WS_CAPTION,
    WS_DLGFRAME, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT, WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPED,
    WS_POPUP, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE,
};

use windows::core::GUID;

use crate::models::{
    sanitize_cursor_peek_delay_ms, sanitize_notification_banner_duration_ms,
    DockControlsOpenEvent, DockRect, EdgePeekEvent, FullscreenMode, ShellCustomizationConfig,
};
use crate::os::fullscreen::RectBounds;

const GUID_ACDC_POWER_SOURCE: GUID = GUID::from_u128(0x5d3e9a59_e9d5_4b00_a6bd_ff34ff516548);
const GUID_BATTERY_PERCENTAGE_REMAINING: GUID =
    GUID::from_u128(0xa7ad8041_b45a_4cae_87a3_eecbb468a9e1);

pub const TOP_PILL_CANVAS_WIDTH: f64 = 476.0;
pub const TOP_PILL_CANVAS_HEIGHT: f64 = 276.0;
const TOP_MARGIN_LOGICAL: f64 = 2.0;
const PILL_HIT_TEST_ACTIVE_MS: u64 = 20;
const PILL_HIT_TEST_IDLE_MS: u64 = 40;
const PILL_HIT_TEST_NEAR_MARGIN_PX: i32 = 40;

pub const BOTTOM_DOCK_CANVAS_WIDTH: f64 = 1380.0;
pub const BOTTOM_DOCK_CANVAS_HEIGHT: f64 = 560.0;
const DEFAULT_DOCK_WIDTH: f64 = 840.0;
const DEFAULT_DOCK_HEIGHT: f64 = 120.0;
const MIN_DOCK_WIDTH: f64 = 240.0;
const MAX_DOCK_WIDTH: f64 = 1600.0;
const MIN_DOCK_HEIGHT: f64 = 44.0;
const MAX_DOCK_HEIGHT: f64 = 580.0;
const BOTTOM_MARGIN_LOGICAL: f64 = 8.0;
const BOTTOM_MARGIN_TASKBAR_HIDDEN_LOGICAL: f64 = 3.0;

const FULLSCREEN_HIDE_DELAY_MS: u64 = 260;
const FULLSCREEN_TOPMOST_SETTLE_MS: u64 = 350;
const HIT_TEST_ACTIVE_MS: u64 = 18;
const HIT_TEST_IDLE_MS: u64 = 32;
const HIT_TEST_NEAR_MARGIN_PX: i32 = 40;
const DOCK_HOVER_HYSTERESIS_PX: f64 = 6.0;

pub const TOP_PILL_PEEK_CHANGED_EVENT: &str = "top-pill-peek-changed";
pub const BOTTOM_DOCK_PEEK_CHANGED_EVENT: &str = "bottom-dock-peek-changed";
pub const DOCK_CONTROLS_OPEN_CHANGED_EVENT: &str = "dock-controls-open-changed";
const EDGE_PEEK_DWELL_MS: u64 = 280;
const EDGE_PEEK_HIDE_GRACE_MS: u64 = 400;
const TOP_PILL_PEEK_EDGE_PX: i32 = 2;
const TOP_PILL_PEEK_BAND_HALF_LOGICAL: f64 = 200.0;
const BOTTOM_DOCK_PEEK_EDGE_PX: i32 = 2;
const BOTTOM_DOCK_PEEK_BAND_HALF_LOGICAL: f64 = 400.0;

static TOP_PILL_HWND: AtomicIsize = AtomicIsize::new(0);
static POWER_NOTIFY_HANDLES: OnceLock<Mutex<Vec<isize>>> = OnceLock::new();
static CURSOR_EDGE_PEEK_ENABLED: AtomicBool = AtomicBool::new(true);
static CURSOR_PEEK_DELAY_MS: AtomicU64 = AtomicU64::new(EDGE_PEEK_DWELL_MS);
static NOTIFICATION_EXPAND_ENABLED: AtomicBool = AtomicBool::new(true);
static NOTIFICATION_BANNER_DURATION_MS: AtomicU64 = AtomicU64::new(4500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum OverlayHwndMode {
    InteractiveVisible = 0,
    EdgeIndicatorClickThrough = 1,
    ExclusiveHidden = 2,
}

impl OverlayHwndMode {
    fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Self::EdgeIndicatorClickThrough,
            2 => Self::ExclusiveHidden,
            _ => Self::InteractiveVisible,
        }
    }
}

fn fullscreen_mode_to_u8(mode: FullscreenMode) -> u8 {
    match mode {
        FullscreenMode::None => 0,
        FullscreenMode::BorderlessOrVideo => 1,
        FullscreenMode::ExclusiveGame => 2,
    }
}

fn fullscreen_mode_from_u8(raw: u8) -> FullscreenMode {
    match raw {
        1 => FullscreenMode::BorderlessOrVideo,
        2 => FullscreenMode::ExclusiveGame,
        _ => FullscreenMode::None,
    }
}

#[derive(Debug, Clone, Default)]
pub struct EdgePeekTracker {
    pub peeking: bool,
    dwell_started: Option<Instant>,
    leave_started: Option<Instant>,
}

impl EdgePeekTracker {
    pub fn step(
        &mut self,
        now: Instant,
        can_peek: bool,
        in_trigger_zone: bool,
        keep_open: bool,
        dwell_ms: u64,
        grace_ms: u64,
    ) -> Option<bool> {
        self.step_with_alert(now, can_peek, in_trigger_zone, keep_open, false, dwell_ms, grace_ms)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step_with_alert(
        &mut self,
        now: Instant,
        can_peek: bool,
        in_trigger_zone: bool,
        keep_open: bool,
        alert_peeking: bool,
        dwell_ms: u64,
        grace_ms: u64,
    ) -> Option<bool> {
        if !can_peek {
            self.dwell_started = None;
            self.leave_started = None;
            if self.peeking {
                self.peeking = false;
                return Some(false);
            }
            return None;
        }

        if alert_peeking {
            self.dwell_started = None;
            self.leave_started = None;
            if !self.peeking {
                self.peeking = true;
                return Some(true);
            }
            return None;
        }

        if !self.peeking {
            self.leave_started = None;
            if in_trigger_zone {
                let start = *self.dwell_started.get_or_insert(now);
                if now.saturating_duration_since(start).as_millis() >= dwell_ms as u128 {
                    self.peeking = true;
                    self.dwell_started = None;
                    return Some(true);
                }
            } else {
                self.dwell_started = None;
            }
            return None;
        }

        self.dwell_started = None;
        if in_trigger_zone || keep_open {
            self.leave_started = None;
            return None;
        }

        let leave_start = *self.leave_started.get_or_insert(now);
        if now.saturating_duration_since(leave_start).as_millis() >= grace_ms as u128 {
            self.peeking = false;
            self.leave_started = None;
            return Some(false);
        }
        None
    }

    fn is_dwelling(&self) -> bool {
        !self.peeking && self.dwell_started.is_some()
    }
}

pub fn is_cursor_in_top_pill_peek_zone(
    cursor_x: i32,
    cursor_y: i32,
    monitor: RectBounds,
    scale_factor: f64,
) -> bool {
    let mon_w = monitor.right - monitor.left;
    if mon_w <= 0 || monitor.bottom <= monitor.top {
        return false;
    }
    if cursor_y < monitor.top || cursor_y > monitor.top + TOP_PILL_PEEK_EDGE_PX {
        return false;
    }
    let scale = normalize_scale(scale_factor);
    let desired_half = (TOP_PILL_PEEK_BAND_HALF_LOGICAL * scale).round() as i32;
    let max_half = ((mon_w as f64) * 0.35).round() as i32;
    let half_band = desired_half.min(max_half).max(40);
    let center_x = monitor.left + mon_w / 2;
    cursor_x >= center_x - half_band && cursor_x <= center_x + half_band
}

pub fn is_cursor_in_bottom_dock_peek_zone(
    cursor_x: i32,
    cursor_y: i32,
    monitor: RectBounds,
    work_area: RectBounds,
    scale_factor: f64,
    hide_taskbar: bool,
    is_fullscreen: bool,
) -> bool {
    let mon_w = monitor.right - monitor.left;
    if mon_w <= 0 || monitor.bottom <= monitor.top {
        return false;
    }
    let edge_y = if hide_taskbar || is_fullscreen {
        monitor.bottom
    } else {
        work_area.bottom
    };
    if cursor_y < edge_y - BOTTOM_DOCK_PEEK_EDGE_PX || cursor_y > edge_y + BOTTOM_DOCK_PEEK_EDGE_PX {
        return false;
    }
    let scale = normalize_scale(scale_factor);
    let desired_half = (BOTTOM_DOCK_PEEK_BAND_HALF_LOGICAL * scale).round() as i32;
    let max_half = ((mon_w as f64) * 0.42).round() as i32;
    let half_band = desired_half.min(max_half).max(120);
    let center_x = monitor.left + mon_w / 2;
    cursor_x >= center_x - half_band && cursor_x <= center_x + half_band
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TopPillPhysicalBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub struct OverlayWindowCore {
    last_bounds: Mutex<Option<TopPillPhysicalBounds>>,
    monitor_rect: Mutex<Option<RectBounds>>,
    work_rect: Mutex<Option<RectBounds>>,
    scale_factor: Mutex<f64>,
    base_ex_style: Mutex<Option<i32>>,
    hide_generation: AtomicU64,
    fullscreen_mode: AtomicU8,
    hide_in_borderless_fullscreen: AtomicBool,
    auto_hidden: AtomicBool,
    edge_peeking: AtomicBool,
    effective_mode: AtomicU8,
}

impl OverlayWindowCore {
    fn new() -> Self {
        Self {
            last_bounds: Mutex::new(None),
            monitor_rect: Mutex::new(None),
            work_rect: Mutex::new(None),
            scale_factor: Mutex::new(1.0),
            base_ex_style: Mutex::new(None),
            hide_generation: AtomicU64::new(0),
            fullscreen_mode: AtomicU8::new(0),
            hide_in_borderless_fullscreen: AtomicBool::new(true),
            auto_hidden: AtomicBool::new(false),
            edge_peeking: AtomicBool::new(false),
            effective_mode: AtomicU8::new(OverlayHwndMode::InteractiveVisible as u8),
        }
    }

    fn fullscreen_mode(&self) -> FullscreenMode {
        fullscreen_mode_from_u8(self.fullscreen_mode.load(Ordering::Acquire))
    }

    fn can_peek(&self) -> bool {
        let fs = self.fullscreen_mode();
        let hidden_for_borderless = fs == FullscreenMode::BorderlessOrVideo
            && self.hide_in_borderless_fullscreen.load(Ordering::Acquire);
        fs != FullscreenMode::ExclusiveGame
            && (hidden_for_borderless || self.auto_hidden.load(Ordering::Acquire))
    }

    fn desired_hwnd_mode(&self) -> OverlayHwndMode {
        let fs = self.fullscreen_mode();
        if fs == FullscreenMode::ExclusiveGame {
            return OverlayHwndMode::ExclusiveHidden;
        }
        let hidden_for_borderless = fs == FullscreenMode::BorderlessOrVideo
            && self.hide_in_borderless_fullscreen.load(Ordering::Acquire);
        if hidden_for_borderless || self.auto_hidden.load(Ordering::Acquire) {
            if self.edge_peeking.load(Ordering::Acquire) {
                OverlayHwndMode::InteractiveVisible
            } else {
                OverlayHwndMode::EdgeIndicatorClickThrough
            }
        } else {
            OverlayHwndMode::InteractiveVisible
        }
    }

    fn is_hidden(&self) -> bool {
        self.desired_hwnd_mode() != OverlayHwndMode::InteractiveVisible
    }
}

pub struct TopPillLayoutState {
    core: OverlayWindowCore,
    interactive_rects: Mutex<Vec<DockRect>>,
    alert_peek_until: Mutex<Option<Instant>>,
    is_dragging_out: AtomicBool,
    is_expanded: AtomicBool,
}

impl Default for TopPillLayoutState {
    fn default() -> Self {
        Self {
            core: OverlayWindowCore::new(),
            interactive_rects: Mutex::new(Vec::new()),
            alert_peek_until: Mutex::new(None),
            is_dragging_out: AtomicBool::new(false),
            is_expanded: AtomicBool::new(false),
        }
    }
}

pub struct BottomDockLayoutState {
    core: OverlayWindowCore,
    interactive_rects: Mutex<Vec<DockRect>>,
    has_active_overlay: AtomicBool,
    controls_open: AtomicBool,
    hide_taskbar_active: AtomicBool,
}

impl Default for BottomDockLayoutState {
    fn default() -> Self {
        Self {
            core: OverlayWindowCore::new(),
            interactive_rects: Mutex::new(Vec::new()),
            has_active_overlay: AtomicBool::new(false),
            controls_open: AtomicBool::new(false),
            hide_taskbar_active: AtomicBool::new(false),
        }
    }
}

pub fn compute_dock_bottom_margin_logical(hide_taskbar: bool) -> f64 {
    if hide_taskbar {
        BOTTOM_MARGIN_TASKBAR_HIDDEN_LOGICAL
    } else {
        BOTTOM_MARGIN_LOGICAL
    }
}

pub fn sanitize_bottom_dock_logical_size(width: f64, height: f64) -> (f64, f64) {
    sanitize_logical_size(
        width,
        height,
        DEFAULT_DOCK_WIDTH,
        DEFAULT_DOCK_HEIGHT,
        MIN_DOCK_WIDTH,
        MAX_DOCK_WIDTH,
        MIN_DOCK_HEIGHT,
        MAX_DOCK_HEIGHT,
    )
}

#[allow(clippy::too_many_arguments)]
fn sanitize_logical_size(
    width: f64,
    height: f64,
    default_w: f64,
    default_h: f64,
    min_w: f64,
    max_w: f64,
    min_h: f64,
    max_h: f64,
) -> (f64, f64) {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return (default_w, default_h);
    }
    (width.clamp(min_w, max_w), height.clamp(min_h, max_h))
}

pub fn compute_top_centered_bounds(
    monitor_x: i32,
    monitor_y: i32,
    monitor_width: u32,
    scale_factor: f64,
    logical_width: f64,
    logical_height: f64,
    top_offset_logical: f64,
) -> TopPillPhysicalBounds {
    let scale = normalize_scale(scale_factor);
    let width = (logical_width.max(1.0) * scale).round().max(1.0) as u32;
    let height = (logical_height.max(1.0) * scale).round().max(1.0) as u32;
    let x = monitor_x + ((monitor_width as i64 - width as i64) / 2) as i32;
    let y = monitor_y + (top_offset_logical * scale).round() as i32;
    TopPillPhysicalBounds {
        x,
        y,
        width,
        height,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn compute_bottom_centered_bounds(
    work_x: i32,
    work_y: i32,
    work_width: u32,
    work_height: u32,
    scale_factor: f64,
    logical_width: f64,
    logical_height: f64,
    bottom_margin_logical: f64,
) -> TopPillPhysicalBounds {
    let scale = normalize_scale(scale_factor);
    let margin_px = (bottom_margin_logical * scale).round() as i64;
    let max_phys_w = (work_width as i64).max(1) as u32;
    let max_phys_h = ((work_height as i64) - margin_px).max(120).min(work_height as i64) as u32;
    let width = ((logical_width.max(1.0) * scale).round().max(1.0) as u32).min(max_phys_w);
    let height = ((logical_height.max(1.0) * scale).round().max(1.0) as u32).min(max_phys_h);
    let x = work_x + ((work_width as i64 - width as i64) / 2) as i32;
    let work_bottom = work_y as i64 + work_height as i64;
    let y = ((work_bottom - height as i64 - margin_px).max(work_y as i64)) as i32;
    TopPillPhysicalBounds {
        x,
        y,
        width,
        height,
    }
}

pub fn is_point_in_interactive_rects_with_margin(
    cursor_x: i32,
    cursor_y: i32,
    bounds: TopPillPhysicalBounds,
    scale_factor: f64,
    rects: &[DockRect],
    margin_logical: f64,
) -> bool {
    if rects.is_empty() {
        return false;
    }
    let scale = normalize_scale(scale_factor);
    let rel_x = (cursor_x - bounds.x) as f64 / scale;
    let rel_y = (cursor_y - bounds.y) as f64 / scale;
    let margin = margin_logical.max(0.0);
    if rel_x < -margin || rel_y < -margin {
        return false;
    }
    rects.iter().any(|r| {
        r.width > 0.0
            && r.height > 0.0
            && rel_x >= r.x - margin
            && rel_x <= r.x + r.width + margin
            && rel_y >= r.y - margin
            && rel_y <= r.y + r.height + margin
    })
}

pub fn is_point_in_interactive_rects(
    cursor_x: i32,
    cursor_y: i32,
    bounds: TopPillPhysicalBounds,
    scale_factor: f64,
    rects: &[DockRect],
) -> bool {
    is_point_in_interactive_rects_with_margin(cursor_x, cursor_y, bounds, scale_factor, rects, 0.0)
}

fn normalize_scale(scale_factor: f64) -> f64 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    }
}

const FRAMELESS_SUBCLASS_ID: usize = 0x4C49_4D5A;

pub fn enforce_frameless_style_bits(style: isize, ensure_visible: bool) -> isize {
    let strip_mask: u32 = WS_CAPTION.0
        | WS_THICKFRAME.0
        | WS_MINIMIZEBOX.0
        | WS_MAXIMIZEBOX.0
        | WS_SYSMENU.0
        | WS_BORDER.0
        | WS_DLGFRAME.0
        | WS_OVERLAPPED.0;
    let mut next = (style as u32) & !strip_mask;
    next |= WS_POPUP.0;
    if ensure_visible {
        next |= WS_VISIBLE.0;
    }
    next as isize
}

pub fn enforce_frameless_ex_style_bits(ex_style: isize) -> isize {
    let strip_mask: u32 = WS_EX_APPWINDOW.0 | WS_EX_WINDOWEDGE.0;
    let next = ((ex_style as u32) & !strip_mask) | WS_EX_TOOLWINDOW.0;
    next as isize
}

fn power_notify_handles() -> &'static Mutex<Vec<isize>> {
    POWER_NOTIFY_HANDLES.get_or_init(|| Mutex::new(Vec::new()))
}

fn unregister_power_notifications() {
    if let Ok(mut guard) = power_notify_handles().lock() {
        for raw in guard.drain(..) {
            if raw != 0 {
                unsafe {
                    let _ = UnregisterPowerSettingNotification(HPOWERNOTIFY(raw));
                }
            }
        }
    }
}

/// Registers `WM_POWERBROADCAST` power setting notifications on `top-pill`'s HWND for instant AC plug/unplug events.
pub fn register_top_pill_power_notifications(app: &AppHandle) {
    let Some(window) = app.get_webview_window("top-pill") else {
        return;
    };
    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd_val = raw_hwnd.0 as isize;
    TOP_PILL_HWND.store(hwnd_val, Ordering::Release);

    if let Ok(mut guard) = power_notify_handles().lock() {
        if !guard.is_empty() {
            return;
        }
        let handle = HANDLE(raw_hwnd.0);
        unsafe {
            for guid in [GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING] {
                if let Ok(notify) =
                    RegisterPowerSettingNotification(handle, &guid, DEVICE_NOTIFY_WINDOW_HANDLE)
                {
                    if !notify.is_invalid() {
                        guard.push(notify.0 as isize);
                    }
                }
            }
        }
    }
}

/// Intercepts Windows non-client messages, style mutations, and instant `WM_POWERBROADCAST` events.
unsafe extern "system" fn frameless_subclass_proc(
    hwnd: HWND,
    umsg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    uid_subclass: usize,
    _dw_ref_data: usize,
) -> LRESULT {
    match umsg {
        WM_NCCALCSIZE => {
            if wparam.0 != 0 {
                return LRESULT(0);
            }
            LRESULT(0)
        }
        WM_NCPAINT => LRESULT(0),
        WM_NCACTIVATE => LRESULT(1),
        // Suppress Alt+<key> mnemonic system menu / beep in focused frameless bottom-dock switcher.
        WM_MENUCHAR => LRESULT((1 << 16) as isize),
        WM_POWERBROADCAST => {
            let wp = wparam.0 as u32;
            if hwnd.0 as isize == TOP_PILL_HWND.load(Ordering::Acquire)
                && (wp == PBT_APMPOWERSTATUSCHANGE || wp == PBT_POWERSETTINGCHANGE)
            {
                crate::commands::battery::notify_power_status_changed();
            }
            DefSubclassProc(hwnd, umsg, wparam, lparam)
        }
        WM_STYLECHANGING => {
            if wparam.0 as i32 == GWL_STYLE.0 && lparam.0 != 0 {
                let style_struct = &mut *(lparam.0 as *mut STYLESTRUCT);
                style_struct.styleNew =
                    enforce_frameless_style_bits(style_struct.styleNew as isize, false) as u32;
            } else if wparam.0 as i32 == GWL_EXSTYLE.0 && lparam.0 != 0 {
                let style_struct = &mut *(lparam.0 as *mut STYLESTRUCT);
                style_struct.styleNew =
                    enforce_frameless_ex_style_bits(style_struct.styleNew as isize) as u32;
            }
            DefSubclassProc(hwnd, umsg, wparam, lparam)
        }
        WM_NCDESTROY => {
            if hwnd.0 as isize == TOP_PILL_HWND.swap(0, Ordering::AcqRel) {
                unregister_power_notifications();
            }
            let _ = RemoveWindowSubclass(hwnd, Some(frameless_subclass_proc), uid_subclass);
            DefSubclassProc(hwnd, umsg, wparam, lparam)
        }
        _ => DefSubclassProc(hwnd, umsg, wparam, lparam),
    }
}

fn disable_dwm_frame_artifacts(hwnd: HWND) {
    let nc_policy = DWMNCRP_DISABLED.0;
    let corner_pref = DWMWCP_DONOTROUND.0;
    let border_none = DWMWA_COLOR_NONE;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &nc_policy as *const i32 as *const _,
            size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner_pref as *const i32 as *const _,
            size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_none as *const u32 as *const _,
            size_of::<u32>() as u32,
        );
    }
}

fn apply_frameless_win32_style(
    window: &WebviewWindow,
    force_frame_changed: bool,
    ensure_visible: bool,
) {
    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(raw_hwnd.0);

    unsafe {
        // Layer 1: Force WS_POPUP + strip all frame/caption bits; keep WS_EX_TOOLWINDOW.
        let current_style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let next_style = enforce_frameless_style_bits(current_style, ensure_visible);
        let style_changed = (next_style as u32) != (current_style as u32);
        if style_changed {
            SetWindowLongPtrW(hwnd, GWL_STYLE, next_style);
        }

        let current_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next_ex = enforce_frameless_ex_style_bits(current_ex);
        let ex_changed = (next_ex as u32) != (current_ex as u32);
        if ex_changed {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex);
        }

        // Layer 2: Disable DWM non-client rendering, window corner rounding, and border color.
        disable_dwm_frame_artifacts(hwnd);

        // Layer 3: Install Win32 subclass to swallow WM_NCCALCSIZE / WM_NCPAINT / WM_NCACTIVATE.
        let _ = SetWindowSubclass(hwnd, Some(frameless_subclass_proc), FRAMELESS_SUBCLASS_ID, 0);

        if style_changed || ex_changed || force_frame_changed {
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

fn is_window_expected_visible(app: &AppHandle, window: &WebviewWindow, label: &str) -> bool {
    if let Some(mode) = with_overlay_core(app, label, |c| c.desired_hwnd_mode()) {
        return mode != OverlayHwndMode::ExclusiveHidden;
    }
    window.is_visible().unwrap_or(false)
}

/// Applies the 3-layer frameless Win32 defense immediately on the caller (main) thread during setup.
pub fn enforce_window_frameless_sync(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let ensure_visible = is_window_expected_visible(app, &window, label);
    apply_frameless_win32_style(&window, true, ensure_visible);
}

/// Explicitly strips native Win32 frame/caption styles, disables DWM NC rendering, and installs subclassing.
pub fn enforce_window_frameless(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let app_handle = app.clone();
    let win_label = label.to_string();
    let _ = app.run_on_main_thread(move || {
        let ensure_visible = is_window_expected_visible(&app_handle, &window, &win_label);
        apply_frameless_win32_style(&window, true, ensure_visible);
    });
}

/// Acquires OS keyboard focus safely on `bottom-dock` (no synthetic `VK_MENU` injection) for Search & Switcher.
pub fn focus_bottom_dock(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("bottom-dock")
        .ok_or_else(|| String::from("bottom-dock window is not registered"))?;
    let app_handle = app.clone();
    let win = window.clone();

    app.run_on_main_thread(move || {
        let is_fullscreen_hidden = with_overlay_core(&app_handle, "bottom-dock", |core| {
            core.fullscreen_mode() != FullscreenMode::None
        })
        .unwrap_or(false);
        if is_fullscreen_hidden || !crate::os::hooks::is_center_overlay_active() {
            return;
        }
        apply_frameless_win32_style(&win, false, true);
        if let Ok(raw_hwnd) = win.hwnd() {
            let hwnd = HWND(raw_hwnd.0);
            unsafe {
                let current_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                if (current_ex as u32 & WS_EX_NOACTIVATE.0) != 0 {
                    SetWindowLongPtrW(
                        hwnd,
                        GWL_EXSTYLE,
                        ((current_ex as u32) & !WS_EX_NOACTIVATE.0) as isize,
                    );
                }
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let fg = GetForegroundWindow();
                let fg_tid = if fg.0.is_null() {
                    0
                } else {
                    GetWindowThreadProcessId(fg, None)
                };
                let cur_tid = GetCurrentThreadId();
                let should_attach = fg_tid != 0 && fg_tid != cur_tid && fg != hwnd;
                let attached = should_attach && AttachThreadInput(cur_tid, fg_tid, true).as_bool();

                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
                );
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
                let _ = BringWindowToTop(hwnd);
                let _ = SetFocus(hwnd);
                let _ = win.set_focus();

                if attached {
                    let _ = AttachThreadInput(cur_tid, fg_tid, false);
                }
            }
        } else {
            let _ = win.set_focus();
        }
    })
    .map_err(|e| format!("failed to focus bottom-dock: {e}"))
}

fn resolve_primary_monitor(
    app: &AppHandle,
    window: &WebviewWindow,
    label: &str,
) -> Result<tauri::Monitor, String> {
    window
        .primary_monitor()
        .map_err(|e| format!("failed to query primary monitor for {label}: {e}"))?
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())
        .ok_or_else(|| format!("no active monitor available for {label}"))
}

fn monitor_rects_from_tauri(monitor: &tauri::Monitor) -> (RectBounds, RectBounds) {
    let pos = monitor.position();
    let size = monitor.size();
    let mon_rect = RectBounds {
        left: pos.x,
        top: pos.y,
        right: pos.x + size.width as i32,
        bottom: pos.y + size.height as i32,
    };
    let work = monitor.work_area();
    let work_rect = RectBounds {
        left: work.position.x,
        top: work.position.y,
        right: work.position.x + work.size.width as i32,
        bottom: work.position.y + work.size.height as i32,
    };
    (mon_rect, work_rect)
}

fn resolve_top_pill_bounds(
    app: &AppHandle,
    window: &WebviewWindow,
    logical_width: f64,
    logical_height: f64,
) -> Result<(TopPillPhysicalBounds, f64, RectBounds, RectBounds), String> {
    let monitor = resolve_primary_monitor(app, window, "top-pill")?;
    let pos = monitor.position();
    let size = monitor.size();
    let scale = monitor.scale_factor();
    let (mon_rect, work_rect) = monitor_rects_from_tauri(&monitor);

    Ok((
        compute_top_centered_bounds(
            pos.x,
            pos.y,
            size.width,
            scale,
            logical_width,
            logical_height,
            TOP_MARGIN_LOGICAL,
        ),
        scale,
        mon_rect,
        work_rect,
    ))
}

fn resolve_bottom_dock_bounds(
    app: &AppHandle,
    window: &WebviewWindow,
    logical_width: f64,
    logical_height: f64,
) -> Result<(TopPillPhysicalBounds, f64, RectBounds, RectBounds), String> {
    let monitor = resolve_primary_monitor(app, window, "bottom-dock")?;
    let scale = monitor.scale_factor();
    let (mon_rect, work_rect) = monitor_rects_from_tauri(&monitor);
    let taskbar_hidden = app
        .try_state::<BottomDockLayoutState>()
        .map(|s| s.hide_taskbar_active.load(Ordering::Acquire))
        .unwrap_or(false);
    let margin = compute_dock_bottom_margin_logical(taskbar_hidden);

    let (area_x, area_y, area_w, area_h) = if taskbar_hidden {
        let pos = monitor.position();
        let size = monitor.size();
        (pos.x, pos.y, size.width, size.height)
    } else {
        let work = monitor.work_area();
        (
            work.position.x,
            work.position.y,
            work.size.width,
            work.size.height,
        )
    };

    Ok((
        compute_bottom_centered_bounds(
            area_x,
            area_y,
            area_w,
            area_h,
            scale,
            logical_width,
            logical_height,
            margin,
        ),
        scale,
        mon_rect,
        work_rect,
    ))
}

fn apply_physical_bounds_on_main_thread(
    app: &AppHandle,
    window: &WebviewWindow,
    bounds: TopPillPhysicalBounds,
    label: &str,
) -> Result<(), String> {
    let app_handle = app.clone();
    let win_label = label.to_string();
    let win = window.clone();
    app.run_on_main_thread(move || {
        let ensure_visible = with_overlay_core(&app_handle, &win_label, |c| {
            c.desired_hwnd_mode() != OverlayHwndMode::ExclusiveHidden
        })
        .unwrap_or(true);
        apply_frameless_win32_style(&win, false, ensure_visible);
        if let Ok(raw_hwnd) = win.hwnd() {
            let hwnd = HWND(raw_hwnd.0);
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    bounds.x,
                    bounds.y,
                    bounds.width as i32,
                    bounds.height as i32,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    })
    .map_err(|e| format!("failed to schedule {label} bounds update: {e}"))
}

fn sync_overlay_visibility(
    app: &AppHandle,
    label: &str,
    bounds_if_showing: impl FnOnce() -> Option<TopPillPhysicalBounds>,
) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("{label} window is not registered"))?;

    let (next_mode, changed, generation) = with_overlay_core(app, label, |core| {
        let next = core.desired_hwnd_mode();
        let prev = OverlayHwndMode::from_u8(core.effective_mode.swap(next as u8, Ordering::AcqRel));
        let gen = core.hide_generation.fetch_add(1, Ordering::SeqCst) + 1;
        (next, prev != next, gen)
    })
    .unwrap_or((OverlayHwndMode::InteractiveVisible, false, 0));

    if !changed {
        return Ok(());
    }

    let bounds = if next_mode == OverlayHwndMode::ExclusiveHidden {
        None
    } else {
        bounds_if_showing()
    };
    let app_handle = app.clone();
    let win = window.clone();
    let win_label = label.to_string();

    match next_mode {
        OverlayHwndMode::ExclusiveHidden => {
            app.run_on_main_thread(move || {
                apply_frameless_win32_style(&win, false, false);
                if let Ok(raw_hwnd) = win.hwnd() {
                    let hwnd = HWND(raw_hwnd.0);
                    unsafe {
                        let current_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                        let clean_base = enforce_frameless_ex_style_bits(
                            (current_ex as u32 & !(WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0)) as isize,
                        );
                        let _ = with_overlay_core(&app_handle, &win_label, |core| {
                            if let Ok(mut base) = core.base_ex_style.lock() {
                                if base.is_none() {
                                    *base = Some(clean_base as i32);
                                }
                            }
                        });
                        let passthrough_ex = clean_base
                            | (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0) as isize;
                        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, passthrough_ex);
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                        );
                    }
                }
            })
            .map_err(|e| format!("failed to apply click-through hide for {label}: {e}"))?;

            let delayed_app = app.clone();
            let delayed_label = label.to_string();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(FULLSCREEN_HIDE_DELAY_MS)).await;
                let should_hide = with_overlay_core(&delayed_app, &delayed_label, |core| {
                    core.hide_generation.load(Ordering::SeqCst) == generation
                        && core.desired_hwnd_mode() == OverlayHwndMode::ExclusiveHidden
                })
                .unwrap_or(false);
                if !should_hide {
                    return;
                }
                if let Some(win) = delayed_app.get_webview_window(&delayed_label) {
                    let _ = delayed_app.run_on_main_thread(move || {
                        if let Ok(raw_hwnd) = win.hwnd() {
                            unsafe {
                                let _ = ShowWindow(HWND(raw_hwnd.0), SW_HIDE);
                            }
                        }
                    });
                }
            });
        }
        OverlayHwndMode::EdgeIndicatorClickThrough => {
            app.run_on_main_thread(move || {
                apply_frameless_win32_style(&win, false, true);
                if let Ok(raw_hwnd) = win.hwnd() {
                    let hwnd = HWND(raw_hwnd.0);
                    unsafe {
                        let current_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                        let clean_base = enforce_frameless_ex_style_bits(
                            (current_ex as u32 & !(WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0)) as isize,
                        );
                        let _ = with_overlay_core(&app_handle, &win_label, |core| {
                            if let Ok(mut base) = core.base_ex_style.lock() {
                                if base.is_none() {
                                    *base = Some(clean_base as i32);
                                }
                            }
                        });
                        let passthrough_ex = clean_base
                            | (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0) as isize;
                        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, passthrough_ex);
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        if let Some(b) = bounds {
                            let _ = SetWindowPos(
                                hwnd,
                                HWND_TOPMOST,
                                b.x,
                                b.y,
                                b.width as i32,
                                b.height as i32,
                                SWP_NOACTIVATE | SWP_FRAMECHANGED,
                            );
                        } else {
                            let _ = SetWindowPos(
                                hwnd,
                                HWND_TOPMOST,
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                            );
                        }
                    }
                }
            })
            .map_err(|e| format!("failed to apply edge indicator click-through for {label}: {e}"))?;

            // Re-assert TOPMOST once after fullscreen window transition settles so Edge Indicator stays visible over video.
            let settle_app = app.clone();
            let settle_label = label.to_string();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(FULLSCREEN_TOPMOST_SETTLE_MS)).await;
                let still_edge = with_overlay_core(&settle_app, &settle_label, |core| {
                    core.hide_generation.load(Ordering::SeqCst) == generation
                        && core.desired_hwnd_mode() == OverlayHwndMode::EdgeIndicatorClickThrough
                })
                .unwrap_or(false);
                if !still_edge {
                    return;
                }
                if let Some(win) = settle_app.get_webview_window(&settle_label) {
                    let _ = settle_app.run_on_main_thread(move || {
                        if let Ok(raw_hwnd) = win.hwnd() {
                            unsafe {
                                let _ = SetWindowPos(
                                    HWND(raw_hwnd.0),
                                    HWND_TOPMOST,
                                    0,
                                    0,
                                    0,
                                    0,
                                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                                );
                            }
                        }
                    });
                }
            });
        }
        OverlayHwndMode::InteractiveVisible => {
            app.run_on_main_thread(move || {
                apply_frameless_win32_style(&win, false, true);
                if let Ok(raw_hwnd) = win.hwnd() {
                    let hwnd = HWND(raw_hwnd.0);
                    unsafe {
                        let saved_base = with_overlay_core(&app_handle, &win_label, |core| {
                            core.base_ex_style.lock().ok().and_then(|g| *g)
                        })
                        .flatten();

                        let restored_raw = saved_base.map(|v| v as isize).unwrap_or_else(|| {
                            (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32
                                & !(WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0))
                                as isize
                        });
                        let restored_ex = enforce_frameless_ex_style_bits(restored_raw);
                        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, restored_ex);
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        if let Some(b) = bounds {
                            let _ = SetWindowPos(
                                hwnd,
                                HWND_TOPMOST,
                                b.x,
                                b.y,
                                b.width as i32,
                                b.height as i32,
                                SWP_NOACTIVATE | SWP_FRAMECHANGED,
                            );
                        } else {
                            let _ = SetWindowPos(
                                hwnd,
                                HWND_TOPMOST,
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                            );
                        }
                    }
                }
            })
            .map_err(|e| format!("failed to restore {label}: {e}"))?;
        }
    }

    Ok(())
}

fn with_overlay_core<R>(
    app: &AppHandle,
    label: &str,
    f: impl FnOnce(&OverlayWindowCore) -> R,
) -> Option<R> {
    match label {
        "top-pill" => app
            .try_state::<TopPillLayoutState>()
            .map(|s| f(&s.core)),
        "bottom-dock" => app
            .try_state::<BottomDockLayoutState>()
            .map(|s| f(&s.core)),
        _ => None,
    }
}

/// Centers `top-pill` along the top edge of the primary monitor with fixed canvas dimensions.
pub fn position_top_pill(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("top-pill")
        .ok_or_else(|| String::from("top-pill window is not registered"))?;
    let (bounds, scale, mon_rect, work_rect) =
        resolve_top_pill_bounds(app, &window, TOP_PILL_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT)?;

    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        if let Ok(mut guard) = state.core.last_bounds.lock() {
            *guard = Some(bounds);
        }
        if let Ok(mut m_guard) = state.core.monitor_rect.lock() {
            *m_guard = Some(mon_rect);
        }
        if let Ok(mut w_guard) = state.core.work_rect.lock() {
            *w_guard = Some(work_rect);
        }
        if let Ok(mut s_guard) = state.core.scale_factor.lock() {
            *s_guard = scale;
        }
    }

    apply_physical_bounds_on_main_thread(app, &window, bounds, "top-pill")
}

/// Updates `top-pill` hit-tested interactive capsule rectangles without resizing the native HWND.
#[tauri::command]
pub fn set_top_pill_interactive_rects(
    app: AppHandle,
    rects: Vec<DockRect>,
    is_expanded: Option<bool>,
) -> Result<(), String> {
    let sanitized: Vec<DockRect> = rects
        .into_iter()
        .filter(|r| {
            r.x.is_finite()
                && r.y.is_finite()
                && r.width.is_finite()
                && r.height.is_finite()
                && r.width > 0.0
                && r.height > 0.0
        })
        .collect();

    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        if let Ok(mut guard) = state.interactive_rects.lock() {
            *guard = sanitized;
        }
        if let Some(expanded) = is_expanded {
            state.is_expanded.store(expanded, Ordering::Release);
        }
    }
    Ok(())
}

/// Marks whether `top-pill` is running an outbound OLE `SHDoDragDrop` so transparent margins pass drops through.
pub fn set_top_pill_dragging_out(app: &AppHandle, dragging: bool) {
    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        state.is_dragging_out.store(dragging, Ordering::Release);
    }
}

/// Computes whether `top-pill` should ignore cursor input for transparent regions outside the active pill.
#[allow(clippy::too_many_arguments)]
pub fn compute_top_pill_should_ignore(
    cursor_x: i32,
    cursor_y: i32,
    bounds: TopPillPhysicalBounds,
    scale_factor: f64,
    rects: &[DockRect],
    left_button_held: bool,
    last_ignore: Option<bool>,
    is_dragging_out: bool,
) -> bool {
    if is_point_in_interactive_rects(cursor_x, cursor_y, bounds, scale_factor, rects) {
        return false;
    }
    if !is_dragging_out && left_button_held && last_ignore == Some(false) {
        return false;
    }
    true
}

/// Applies live customization parameters (`cursorEdgePeekEnabled`, `cursorPeekDelayMs`,
/// `autoHidePillInFullscreen`, `notificationExpandEnabled`, `notificationBannerDurationMs`) at runtime.
pub fn apply_customization_runtime(app: &AppHandle, config: &ShellCustomizationConfig) {
    CURSOR_EDGE_PEEK_ENABLED.store(config.cursor_edge_peek_enabled, Ordering::Release);
    CURSOR_PEEK_DELAY_MS.store(
        sanitize_cursor_peek_delay_ms(config.cursor_peek_delay_ms),
        Ordering::Release,
    );
    NOTIFICATION_EXPAND_ENABLED.store(config.notification_expand_enabled, Ordering::Release);
    NOTIFICATION_BANNER_DURATION_MS.store(
        sanitize_notification_banner_duration_ms(config.notification_banner_duration_ms),
        Ordering::Release,
    );

    let mut emit_peek_clear = false;
    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        state
            .core
            .hide_in_borderless_fullscreen
            .store(config.auto_hide_pill_in_fullscreen, Ordering::Release);
        if !config.notification_expand_enabled || !config.auto_hide_pill_in_fullscreen {
            if let Ok(mut guard) = state.alert_peek_until.lock() {
                *guard = None;
            }
        }
        if !state.core.can_peek() {
            emit_peek_clear = state.core.edge_peeking.swap(false, Ordering::AcqRel);
        }
    }
    if emit_peek_clear {
        let _ = app.emit_to(
            "top-pill",
            TOP_PILL_PEEK_CHANGED_EVENT,
            &EdgePeekEvent { peeking: false },
        );
    }
    let _ = sync_overlay_visibility(app, "top-pill", || {
        let window = app.get_webview_window("top-pill")?;
        resolve_top_pill_bounds(app, &window, TOP_PILL_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT)
            .ok()
            .map(|b| b.0)
    });
}

/// Briefly peeks `top-pill` during `BorderlessOrVideo` fullscreen for incoming notifications.
/// Strictly suppressed (100% hidden) during `ExclusiveGame` (`QUNS_RUNNING_D3D_FULL_SCREEN`).
pub fn trigger_top_pill_alert_peek(app: &AppHandle, fallback_duration_ms: u64) {
    if !NOTIFICATION_EXPAND_ENABLED.load(Ordering::Acquire) {
        return;
    }
    let Some(state) = app.try_state::<TopPillLayoutState>() else {
        return;
    };
    if state.core.fullscreen_mode() != FullscreenMode::BorderlessOrVideo
        || !state
            .core
            .hide_in_borderless_fullscreen
            .load(Ordering::Acquire)
    {
        return;
    }
    let banner_ms = NOTIFICATION_BANNER_DURATION_MS.load(Ordering::Acquire);
    let duration_ms = if banner_ms > 0 {
        banner_ms.saturating_add(300)
    } else {
        fallback_duration_ms
    };
    let deadline = Instant::now() + Duration::from_millis(duration_ms.max(500));
    if let Ok(mut guard) = state.alert_peek_until.lock() {
        *guard = Some(deadline);
    }
    sync_top_pill_peek_state(app, true);
}

/// Clears any active incoming-notification peek timeout immediately (e.g. when user dismisses banner).
#[tauri::command]
pub fn clear_top_pill_alert_peek(app: AppHandle) {
    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        if let Ok(mut guard) = state.alert_peek_until.lock() {
            *guard = None;
        }
    }
}

/// Updates `top-pill` fullscreen visibility mode (`None`, `BorderlessOrVideo`, `ExclusiveGame`).
pub fn set_top_pill_fullscreen_mode(app: &AppHandle, mode: FullscreenMode) -> Result<(), String> {
    let mut emit_peek_clear = false;
    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        state
            .core
            .fullscreen_mode
            .store(fullscreen_mode_to_u8(mode), Ordering::Release);
        if mode != FullscreenMode::BorderlessOrVideo {
            if let Ok(mut guard) = state.alert_peek_until.lock() {
                *guard = None;
            }
            emit_peek_clear = state.core.edge_peeking.swap(false, Ordering::AcqRel);
        }
    }
    if emit_peek_clear {
        let _ = app.emit_to("top-pill", TOP_PILL_PEEK_CHANGED_EVENT, &EdgePeekEvent { peeking: false });
    }
    sync_overlay_visibility(app, "top-pill", || {
        let window = app.get_webview_window("top-pill")?;
        resolve_top_pill_bounds(app, &window, TOP_PILL_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT)
            .ok()
            .map(|b| b.0)
    })
}

/// Centers `bottom-dock` along the bottom work-area edge of the primary monitor with fixed canvas dimensions.
pub fn position_bottom_dock(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("bottom-dock")
        .ok_or_else(|| String::from("bottom-dock window is not registered"))?;
    let (bounds, scale, mon_rect, work_rect) = resolve_bottom_dock_bounds(
        app,
        &window,
        BOTTOM_DOCK_CANVAS_WIDTH,
        BOTTOM_DOCK_CANVAS_HEIGHT,
    )?;

    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        if let Ok(mut guard) = state.core.last_bounds.lock() {
            *guard = Some(bounds);
        }
        if let Ok(mut m_guard) = state.core.monitor_rect.lock() {
            *m_guard = Some(mon_rect);
        }
        if let Ok(mut w_guard) = state.core.work_rect.lock() {
            *w_guard = Some(work_rect);
        }
        if let Ok(mut s_guard) = state.core.scale_factor.lock() {
            *s_guard = scale;
        }
    }

    apply_physical_bounds_on_main_thread(app, &window, bounds, "bottom-dock")
}

/// Updates `bottom-dock` hit-tested interactive capsule/popover rects without resizing the native HWND.
#[tauri::command]
pub fn set_bottom_dock_interactive_rects(
    app: AppHandle,
    interactive_rects: Vec<DockRect>,
    has_active_overlay: Option<bool>,
    is_controls_open: Option<bool>,
) -> Result<(), String> {
    let sanitized: Vec<DockRect> = interactive_rects
        .into_iter()
        .filter(|r| {
            r.x.is_finite()
                && r.y.is_finite()
                && r.width.is_finite()
                && r.height.is_finite()
                && r.width > 0.0
                && r.height > 0.0
        })
        .collect();

    let mut controls_changed: Option<bool> = None;
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        if let Ok(mut rects_guard) = state.interactive_rects.lock() {
            *rects_guard = sanitized;
        }
        if let Some(overlay_open) = has_active_overlay {
            state
                .has_active_overlay
                .store(overlay_open, Ordering::Release);
        }
        if let Some(open) = is_controls_open {
            if state.controls_open.swap(open, Ordering::AcqRel) != open {
                controls_changed = Some(open);
            }
        }
    }

    if let Some(open) = controls_changed {
        let _ = app.emit_to(
            "top-pill",
            DOCK_CONTROLS_OPEN_CHANGED_EVENT,
            &DockControlsOpenEvent { open },
        );
    }

    Ok(())
}

/// Computes whether `bottom-dock` should ignore cursor input, using hysteresis when already hovered.
pub fn compute_bottom_dock_should_ignore(
    cursor_x: i32,
    cursor_y: i32,
    bounds: TopPillPhysicalBounds,
    scale_factor: f64,
    rects: &[DockRect],
    left_button_held: bool,
    last_ignore: Option<bool>,
) -> bool {
    if rects.is_empty() {
        return true;
    }
    if left_button_held && last_ignore == Some(false) {
        return false;
    }
    let margin = if last_ignore == Some(false) {
        DOCK_HOVER_HYSTERESIS_PX
    } else {
        0.0
    };
    !is_point_in_interactive_rects_with_margin(
        cursor_x,
        cursor_y,
        bounds,
        scale_factor,
        rects,
        margin,
    )
}

/// Detects a fresh click outside all island rects while an island is expanded so it collapses cleanly.
#[allow(clippy::too_many_arguments)]
pub fn should_emit_bottom_dock_outside_click(
    cursor_x: i32,
    cursor_y: i32,
    bounds: TopPillPhysicalBounds,
    scale_factor: f64,
    rects: &[DockRect],
    has_active_overlay: bool,
    prev_mouse_down: bool,
    mouse_down: bool,
) -> bool {
    if !has_active_overlay || prev_mouse_down || !mouse_down || rects.is_empty() {
        return false;
    }
    !is_point_in_interactive_rects_with_margin(cursor_x, cursor_y, bounds, scale_factor, rects, 0.0)
}

fn current_bottom_dock_bounds(app: &AppHandle) -> Option<TopPillPhysicalBounds> {
    let window = app.get_webview_window("bottom-dock")?;
    resolve_bottom_dock_bounds(
        app,
        &window,
        BOTTOM_DOCK_CANVAS_WIDTH,
        BOTTOM_DOCK_CANVAS_HEIGHT,
    )
    .ok()
    .map(|b| b.0)
}

/// Updates `bottom-dock` fullscreen visibility mode (`None`, `BorderlessOrVideo`, `ExclusiveGame`).
pub fn set_bottom_dock_fullscreen_mode(app: &AppHandle, mode: FullscreenMode) -> Result<(), String> {
    let mut emit_peek_clear = false;
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state
            .core
            .fullscreen_mode
            .store(fullscreen_mode_to_u8(mode), Ordering::Release);
        if mode == FullscreenMode::ExclusiveGame || !state.core.can_peek() {
            emit_peek_clear = state.core.edge_peeking.swap(false, Ordering::AcqRel);
        }
    }
    if emit_peek_clear {
        let _ = app.emit_to(
            "bottom-dock",
            BOTTOM_DOCK_PEEK_CHANGED_EVENT,
            &EdgePeekEvent { peeking: false },
        );
    }
    sync_overlay_visibility(app, "bottom-dock", || current_bottom_dock_bounds(app))
}

/// Hides/restores `bottom-dock` for maximized-window auto-hide without overriding fullscreen priority.
pub fn set_bottom_dock_auto_hidden(app: &AppHandle, hidden: bool) -> Result<(), String> {
    let mut emit_peek_clear = false;
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state.core.auto_hidden.store(hidden, Ordering::Release);
        if !state.core.can_peek() {
            emit_peek_clear = state.core.edge_peeking.swap(false, Ordering::AcqRel);
        }
    }
    if emit_peek_clear {
        let _ = app.emit_to(
            "bottom-dock",
            BOTTOM_DOCK_PEEK_CHANGED_EVENT,
            &EdgePeekEvent { peeking: false },
        );
    }
    sync_overlay_visibility(app, "bottom-dock", || current_bottom_dock_bounds(app))
}

/// Returns `true` when both `top-pill` and `bottom-dock` are hidden and not peeking (so background pollers can pause).
pub fn are_all_overlays_hidden_and_idle(app: &AppHandle) -> bool {
    let pill_hidden = app
        .try_state::<TopPillLayoutState>()
        .map(|s| s.core.is_hidden())
        .unwrap_or(false);
    let dock_hidden = app
        .try_state::<BottomDockLayoutState>()
        .map(|s| s.core.is_hidden())
        .unwrap_or(false);
    pill_hidden && dock_hidden
}

/// Updates whether the Windows taskbar is hidden so `bottom-dock` anchors to monitor edge vs work area.
pub fn set_bottom_dock_taskbar_hidden_flag(app: &AppHandle, taskbar_hidden: bool) {
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state
            .hide_taskbar_active
            .store(taskbar_hidden, Ordering::Release);
    }
    let _ = position_bottom_dock(app);
}

/// Returns `true` when any dock popover/context-menu/preview is open or cursor is over the dock strip.
pub fn is_bottom_dock_cursor_inside_or_overlay_open(
    app: &AppHandle,
    cursor_x: i32,
    cursor_y: i32,
) -> bool {
    let Some(state) = app.try_state::<BottomDockLayoutState>() else {
        return false;
    };
    if state.has_active_overlay.load(Ordering::Acquire) {
        return true;
    }
    let bounds = state.core.last_bounds.lock().ok().and_then(|g| *g);
    let scale = state
        .core
        .scale_factor
        .lock()
        .ok()
        .map(|g| *g)
        .unwrap_or(1.0);
    let Some(b) = bounds else {
        return false;
    };
    let rects = state
        .interactive_rects
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    if !rects.is_empty() {
        return is_point_in_interactive_rects_with_margin(cursor_x, cursor_y, b, scale, &rects, 14.0);
    }
    let norm_scale = normalize_scale(scale);
    let pad = (14.0 * norm_scale).round() as i32;
    let capsule_band_h = (64.0 * norm_scale).round() as i32;
    let center_band_w = ((640.0 * norm_scale).round() as i32).min(b.width as i32);
    let band_x = b.x + ((b.width as i32 - center_band_w) / 2);
    let capsule_top = (b.y + b.height as i32 - capsule_band_h).max(b.y);
    cursor_x >= band_x - pad
        && cursor_x <= band_x + center_band_w + pad
        && cursor_y >= capsule_top - pad
        && cursor_y <= b.y + b.height as i32 + pad
}

/// Toggles Win32 click-through (`WS_EX_TRANSPARENT | WS_EX_LAYERED`) directly via `GWL_EXSTYLE`
/// instead of `tao`'s `set_ignore_cursor_events`, avoiding `tao` overwriting `GWL_STYLE` with `WS_CAPTION`.
fn set_overlay_click_through(
    app: &AppHandle,
    label: &str,
    window: &WebviewWindow,
    ignore: bool,
) -> bool {
    let app_handle = app.clone();
    let win_label = label.to_string();
    let win = window.clone();
    app.run_on_main_thread(move || {
        let is_hidden =
            with_overlay_core(&app_handle, &win_label, |core| core.is_hidden()).unwrap_or(false);
        if is_hidden {
            return;
        }
        apply_frameless_win32_style(&win, false, true);
        if let Ok(raw_hwnd) = win.hwnd() {
            let hwnd = HWND(raw_hwnd.0);
            unsafe {
                let current_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let base_ex = enforce_frameless_ex_style_bits(current_ex) as u32;
                let passthrough_bits = WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0;
                let next_ex = if ignore {
                    base_ex | passthrough_bits
                } else {
                    base_ex & !passthrough_bits
                };
                if next_ex != (current_ex as u32) {
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex as isize);
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                    );
                }
            }
        }
    })
    .is_ok()
}

fn set_bottom_dock_click_through(app: &AppHandle, window: &WebviewWindow, ignore: bool) -> bool {
    set_overlay_click_through(app, "bottom-dock", window, ignore)
}

fn sync_top_pill_peek_state(app: &AppHandle, peeking: bool) {
    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        state.core.edge_peeking.store(peeking, Ordering::Release);
    }
    let _ = app.emit_to(
        "top-pill",
        TOP_PILL_PEEK_CHANGED_EVENT,
        &EdgePeekEvent { peeking },
    );
    let _ = sync_overlay_visibility(app, "top-pill", || {
        let window = app.get_webview_window("top-pill")?;
        resolve_top_pill_bounds(app, &window, TOP_PILL_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT)
            .ok()
            .map(|b| b.0)
    });
}

fn sync_bottom_dock_peek_state(app: &AppHandle, peeking: bool) {
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state.core.edge_peeking.store(peeking, Ordering::Release);
    }
    let _ = app.emit_to(
        "bottom-dock",
        BOTTOM_DOCK_PEEK_CHANGED_EVENT,
        &EdgePeekEvent { peeking },
    );
    let _ = sync_overlay_visibility(app, "bottom-dock", || current_bottom_dock_bounds(app));
}

/// Hit-tests `GetCursorPos` against `top-pill`'s active visual capsule rectangle and handles
/// Cursor Edge Peek during `BorderlessOrVideo` fullscreen without blocking top-edge browser clicks.
pub fn start_top_pill_hit_tester(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-pill-hittest"))
        .spawn(move || {
            let mut last_ignore: Option<bool> = None;
            let mut peek_tracker = EdgePeekTracker::default();

            loop {
                let mut sleep_ms = PILL_HIT_TEST_IDLE_MS;

                if let (Some(state), Some(window)) = (
                    app_handle.try_state::<TopPillLayoutState>(),
                    app_handle.get_webview_window("top-pill"),
                ) {
                    let fs_mode = state.core.fullscreen_mode();
                    if fs_mode == FullscreenMode::ExclusiveGame {
                        if let Some(false) = peek_tracker.step(
                            Instant::now(),
                            false,
                            false,
                            false,
                            EDGE_PEEK_DWELL_MS,
                            EDGE_PEEK_HIDE_GRACE_MS,
                        ) {
                            sync_top_pill_peek_state(&app_handle, false);
                        }
                        last_ignore = None;
                        std::thread::sleep(Duration::from_millis(120));
                        continue;
                    }

                    let bounds = state.core.last_bounds.lock().ok().and_then(|g| *g);
                    let mon_rect = state.core.monitor_rect.lock().ok().and_then(|g| *g);
                    let scale = state
                        .core
                        .scale_factor
                        .lock()
                        .ok()
                        .map(|g| *g)
                        .unwrap_or(1.0);
                    let can_peek = state.core.can_peek();
                    let peek_enabled = CURSOR_EDGE_PEEK_ENABLED.load(Ordering::Acquire);
                    let dwell_ms = CURSOR_PEEK_DELAY_MS.load(Ordering::Acquire);

                    let mut pt = POINT::default();
                    let has_cursor = unsafe { GetCursorPos(&mut pt).is_ok() };
                    let rects = state
                        .interactive_rects
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default();

                    let mut alert_peeking_active = false;
                    if can_peek {
                        let now = Instant::now();
                        let alert_peeking = state
                            .alert_peek_until
                            .lock()
                            .ok()
                            .and_then(|mut g| {
                                match *g {
                                    Some(until) if now < until => Some(true),
                                    Some(_) => {
                                        *g = None;
                                        None
                                    }
                                    None => None,
                                }
                            })
                            .unwrap_or(false);
                        alert_peeking_active = alert_peeking;
                        let in_zone = peek_enabled
                            && has_cursor
                            && mon_rect
                                .map(|m| is_cursor_in_top_pill_peek_zone(pt.x, pt.y, m, scale))
                                .unwrap_or(false);
                        let cursor_in_pill = has_cursor
                            && bounds
                                .map(|b| {
                                    is_point_in_interactive_rects_with_margin(
                                        pt.x, pt.y, b, scale, &rects, 6.0,
                                    )
                                })
                                .unwrap_or(false);
                        let is_expanded = state.is_expanded.load(Ordering::Acquire);
                        let keep_open = cursor_in_pill || is_expanded;
                        if let Some(next_peek) = peek_tracker.step_with_alert(
                            now,
                            true,
                            in_zone,
                            keep_open,
                            alert_peeking,
                            dwell_ms,
                            EDGE_PEEK_HIDE_GRACE_MS,
                        ) {
                            sync_top_pill_peek_state(&app_handle, next_peek);
                            if !next_peek {
                                last_ignore = None;
                            }
                        }
                    } else if let Some(false) = peek_tracker.step(
                        Instant::now(),
                        false,
                        false,
                        false,
                        dwell_ms,
                        EDGE_PEEK_HIDE_GRACE_MS,
                    ) {
                        sync_top_pill_peek_state(&app_handle, false);
                    }

                    if state.core.is_hidden() {
                        last_ignore = None;
                        if peek_tracker.is_dwelling() {
                            sleep_ms = PILL_HIT_TEST_ACTIVE_MS;
                        } else if !can_peek || (!peek_enabled && !alert_peeking_active) {
                            sleep_ms = 120;
                        }
                        std::thread::sleep(Duration::from_millis(sleep_ms));
                        continue;
                    }

                    if let (Some(b), true) = (bounds, has_cursor) {
                        let near_window = pt.x >= b.x - PILL_HIT_TEST_NEAR_MARGIN_PX
                            && pt.x <= b.x + b.width as i32 + PILL_HIT_TEST_NEAR_MARGIN_PX
                            && pt.y >= b.y - PILL_HIT_TEST_NEAR_MARGIN_PX
                            && pt.y <= b.y + b.height as i32 + PILL_HIT_TEST_NEAR_MARGIN_PX;

                        if near_window {
                            sleep_ms = PILL_HIT_TEST_ACTIVE_MS;
                        }

                        let left_button_held =
                            unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
                        let dragging_out = state.is_dragging_out.load(Ordering::Acquire);

                        let should_ignore = compute_top_pill_should_ignore(
                            pt.x,
                            pt.y,
                            b,
                            scale,
                            &rects,
                            left_button_held,
                            last_ignore,
                            dragging_out,
                        );

                        if last_ignore != Some(should_ignore)
                            && set_overlay_click_through(
                                &app_handle,
                                "top-pill",
                                &window,
                                should_ignore,
                            )
                        {
                            last_ignore = Some(should_ignore);
                        }
                    }
                }

                std::thread::sleep(Duration::from_millis(sleep_ms));
            }
        });
}

/// Hit-tests the mouse cursor against `bottom-dock`'s interactive zone & popover rectangles and
/// handles Cursor Edge Peek during `BorderlessOrVideo` fullscreen and Maximize Auto-Hide.
pub fn start_bottom_dock_hit_tester(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-dock-hittest"))
        .spawn(move || {
            let mut last_ignore: Option<bool> = None;
            let mut prev_mouse_down = false;
            let mut peek_tracker = EdgePeekTracker::default();

            loop {
                let mut sleep_ms = HIT_TEST_IDLE_MS;

                if let (Some(state), Some(window)) = (
                    app_handle.try_state::<BottomDockLayoutState>(),
                    app_handle.get_webview_window("bottom-dock"),
                ) {
                    let fs_mode = state.core.fullscreen_mode();
                    if fs_mode == FullscreenMode::ExclusiveGame {
                        if let Some(false) = peek_tracker.step(
                            Instant::now(),
                            false,
                            false,
                            false,
                            EDGE_PEEK_DWELL_MS,
                            EDGE_PEEK_HIDE_GRACE_MS,
                        ) {
                            sync_bottom_dock_peek_state(&app_handle, false);
                        }
                        last_ignore = None;
                        prev_mouse_down = false;
                        std::thread::sleep(Duration::from_millis(120));
                        continue;
                    }

                    let bounds = state.core.last_bounds.lock().ok().and_then(|g| *g);
                    let mon_rect = state.core.monitor_rect.lock().ok().and_then(|g| *g);
                    let work_rect = state.core.work_rect.lock().ok().and_then(|g| *g);
                    let scale = state
                        .core
                        .scale_factor
                        .lock()
                        .ok()
                        .map(|g| *g)
                        .unwrap_or(1.0);
                    let has_active_overlay = state.has_active_overlay.load(Ordering::Acquire);
                    let can_peek = state.core.can_peek();
                    let peek_enabled = CURSOR_EDGE_PEEK_ENABLED.load(Ordering::Acquire);
                    let dwell_ms = CURSOR_PEEK_DELAY_MS.load(Ordering::Acquire);
                    let hide_taskbar = state.hide_taskbar_active.load(Ordering::Acquire);

                    let mut pt = POINT::default();
                    let has_cursor = unsafe { GetCursorPos(&mut pt).is_ok() };
                    let rects = state
                        .interactive_rects
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default();

                    if can_peek {
                        let in_zone = peek_enabled
                            && has_cursor
                            && mon_rect
                                .map(|m| {
                                    is_cursor_in_bottom_dock_peek_zone(
                                        pt.x,
                                        pt.y,
                                        m,
                                        work_rect.unwrap_or(m),
                                        scale,
                                        hide_taskbar,
                                        fs_mode != FullscreenMode::None,
                                    )
                                })
                                .unwrap_or(false);
                        let cursor_in_dock = has_cursor
                            && bounds
                                .map(|b| {
                                    is_point_in_interactive_rects_with_margin(
                                        pt.x, pt.y, b, scale, &rects, 8.0,
                                    )
                                })
                                .unwrap_or(false);
                        let keep_open = has_active_overlay || cursor_in_dock;
                        if let Some(next_peek) = peek_tracker.step(
                            Instant::now(),
                            true,
                            in_zone,
                            keep_open,
                            dwell_ms,
                            EDGE_PEEK_HIDE_GRACE_MS,
                        ) {
                            sync_bottom_dock_peek_state(&app_handle, next_peek);
                            if !next_peek {
                                last_ignore = None;
                                prev_mouse_down = false;
                            }
                        }
                    } else if let Some(false) = peek_tracker.step(
                        Instant::now(),
                        false,
                        false,
                        false,
                        dwell_ms,
                        EDGE_PEEK_HIDE_GRACE_MS,
                    ) {
                        sync_bottom_dock_peek_state(&app_handle, false);
                    }

                    if state.core.is_hidden() {
                        last_ignore = None;
                        prev_mouse_down = false;
                        if peek_tracker.is_dwelling() {
                            sleep_ms = HIT_TEST_ACTIVE_MS;
                        } else if !can_peek || !peek_enabled {
                            sleep_ms = 120;
                        }
                        std::thread::sleep(Duration::from_millis(sleep_ms));
                        continue;
                    }

                    if let (Some(b), true) = (bounds, has_cursor) {
                        let near_window = pt.x >= b.x - HIT_TEST_NEAR_MARGIN_PX
                            && pt.x <= b.x + b.width as i32 + HIT_TEST_NEAR_MARGIN_PX
                            && pt.y >= b.y - HIT_TEST_NEAR_MARGIN_PX
                            && pt.y <= b.y + b.height as i32 + HIT_TEST_NEAR_MARGIN_PX;

                        if near_window || has_active_overlay {
                            sleep_ms = HIT_TEST_ACTIVE_MS;
                        }

                        let left_button_held =
                            unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
                        let right_button_held =
                            unsafe { (GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16 & 0x8000) != 0 };
                        let mouse_down = left_button_held || right_button_held;

                        if should_emit_bottom_dock_outside_click(
                            pt.x,
                            pt.y,
                            b,
                            scale,
                            &rects,
                            has_active_overlay,
                            prev_mouse_down,
                            mouse_down,
                        ) {
                            let _ = app_handle.emit_to("bottom-dock", "bottom-dock-outside-click", ());
                        }
                        prev_mouse_down = mouse_down;

                        let should_ignore = compute_bottom_dock_should_ignore(
                            pt.x,
                            pt.y,
                            b,
                            scale,
                            &rects,
                            left_button_held,
                            last_ignore,
                        );

                        if last_ignore != Some(should_ignore)
                            && set_bottom_dock_click_through(&app_handle, &window, should_ignore)
                        {
                            last_ignore = Some(should_ignore);
                        }
                    }
                }

                std::thread::sleep(Duration::from_millis(sleep_ms));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_top_centered_bounds_handles_dpi_and_negative_monitor_origins() {
        assert_eq!(
            compute_top_centered_bounds(0, 0, 1920, 1.0, 240.0, 50.0, 4.0),
            TopPillPhysicalBounds {
                x: 840,
                y: 4,
                width: 240,
                height: 50,
            }
        );

        assert_eq!(
            compute_top_centered_bounds(0, 0, 3840, 1.5, 240.0, 50.0, 4.0),
            TopPillPhysicalBounds {
                x: 1740,
                y: 6,
                width: 360,
                height: 75,
            }
        );

        assert_eq!(
            compute_top_centered_bounds(-2560, 120, 2560, 1.25, 360.0, 200.0, 4.0),
            TopPillPhysicalBounds {
                x: -1505,
                y: 125,
                width: 450,
                height: 250,
            }
        );
    }

    #[test]
    fn compute_bottom_centered_bounds_respects_work_area_and_dpi() {
        assert_eq!(
            compute_bottom_centered_bounds(0, 0, 1920, 1032, 1.0, 840.0, 64.0, 8.0),
            TopPillPhysicalBounds {
                x: 540,
                y: 960,
                width: 840,
                height: 64,
            }
        );

        assert_eq!(
            compute_bottom_centered_bounds(0, 0, 3840, 2088, 1.5, 800.0, 60.0, 8.0),
            TopPillPhysicalBounds {
                x: 1320,
                y: 1986,
                width: 1200,
                height: 90,
            }
        );
    }

    #[test]
    fn is_point_in_interactive_rects_passes_gaps_and_hits_capsules() {
        let bounds = TopPillPhysicalBounds {
            x: 500,
            y: 900,
            width: 1200,
            height: 300,
        };
        let rects = vec![
            DockRect {
                x: 10.0,
                y: 160.0,
                width: 120.0,
                height: 40.0,
            },
            DockRect {
                x: 200.0,
                y: 160.0,
                width: 300.0,
                height: 40.0,
            },
        ];

        // Inside left capsule (1.25x DPI -> physical offset x = 500 + 20*1.25 = 525, y = 900 + 180*1.25 = 1125)
        assert!(is_point_in_interactive_rects(525, 1125, bounds, 1.25, &rects));
        // Transparent gap between left (10..130) and center (200..500) -> x = 160 -> physical x = 500 + 200 = 700
        assert!(!is_point_in_interactive_rects(700, 1125, bounds, 1.25, &rects));
        // Transparent space above closed/empty area
        assert!(!is_point_in_interactive_rects(550, 950, bounds, 1.25, &rects));
    }

    #[test]
    fn is_point_in_interactive_rects_passes_headroom_and_empty_rects() {
        let bounds = TopPillPhysicalBounds {
            x: 540,
            y: 904,
            width: 840,
            height: 120,
        };
        let dock_row_rect = vec![DockRect {
            x: 120.0,
            y: 64.0,
            width: 600.0,
            height: 48.0,
        }];

        // Empty rects must remain click-through before frontend mounts
        assert!(!is_point_in_interactive_rects(700, 980, bounds, 1.0, &[]));
        // Transparent top headroom (y = 920 -> rel_y = 16) passes clicks through
        assert!(!is_point_in_interactive_rects(700, 920, bounds, 1.0, &dock_row_rect));
        // Actual anchored dock capsule (y = 990 -> rel_y = 86) receives clicks
        assert!(is_point_in_interactive_rects(700, 990, bounds, 1.0, &dock_row_rect));
    }

    #[test]
    fn compute_top_pill_should_ignore_handles_drag_in_drag_out_and_empty_rects() {
        let bounds = TopPillPhysicalBounds {
            x: 722,
            y: 4,
            width: 476,
            height: 276,
        };
        let capsule = vec![DockRect {
            x: 138.0,
            y: 0.0,
            width: 200.0,
            height: 40.0,
        }];

        assert_eq!(TOP_PILL_CANVAS_WIDTH, 476.0);
        assert_eq!(TOP_PILL_CANVAS_HEIGHT, 276.0);
        // Empty rects before mount remain click-through.
        assert!(compute_top_pill_should_ignore(
            860, 20, bounds, 1.0, &[], false, None, false
        ));
        // Inside active capsule receives pointer events.
        assert!(!compute_top_pill_should_ignore(
            960, 20, bounds, 1.0, &capsule, false, Some(true), false
        ));
        // Transparent side area outside capsule stays click-through.
        assert!(compute_top_pill_should_ignore(
            750, 20, bounds, 1.0, &capsule, false, Some(false), false
        ));
        // Transparent lower area below idle capsule stays click-through.
        assert!(compute_top_pill_should_ignore(
            960, 120, bounds, 1.0, &capsule, false, Some(false), false
        ));
        // While dragging inside/from explorer (not dragging out), left-button hold keeps capture.
        assert!(!compute_top_pill_should_ignore(
            750, 120, bounds, 1.0, &capsule, true, Some(false), false
        ));
        // During SHDoDragDrop drag-out from Stash, leaving capsule restores click-through immediately.
        assert!(compute_top_pill_should_ignore(
            960, 120, bounds, 1.0, &capsule, true, Some(false), true
        ));
    }

    #[test]
    fn sanitize_logical_size_clamps_and_handles_non_finite_values() {
        assert_eq!(sanitize_bottom_dock_logical_size(f64::INFINITY, 60.0), (840.0, 120.0));
    }

    #[test]
    fn compute_bottom_dock_should_ignore_applies_hysteresis_and_drag_retention() {
        let bounds = TopPillPhysicalBounds {
            x: 360,
            y: 572,
            width: 1200,
            height: 500,
        };
        let capsule = vec![DockRect {
            x: 300.0,
            y: 440.0,
            width: 600.0,
            height: 48.0,
        }];

        assert_eq!(BOTTOM_DOCK_CANVAS_WIDTH, 1380.0);
        assert_eq!(BOTTOM_DOCK_CANVAS_HEIGHT, 560.0);
        assert_eq!(DOCK_HOVER_HYSTERESIS_PX, 6.0);

        // Empty rects before frontend mounts stay click-through.
        assert!(compute_bottom_dock_should_ignore(
            960, 1030, bounds, 1.0, &[], false, None
        ));

        // Inside capsule is interactive.
        assert!(!compute_bottom_dock_should_ignore(
            960, 1030, bounds, 1.0, &capsule, false, Some(true)
        ));

        // 5px above capsule (y = 572 + 435 = 1007) stays click-through when entering from outside...
        assert!(compute_bottom_dock_should_ignore(
            960, 1007, bounds, 1.0, &capsule, false, Some(true)
        ));
        // ...but stays interactive (hysteresis <= 6px) when already inside to stop edge flapping.
        assert!(!compute_bottom_dock_should_ignore(
            960, 1007, bounds, 1.0, &capsule, false, Some(false)
        ));

        // 12px outside (y = 572 + 428 = 1000) restores click-through when mouse button is up...
        assert!(compute_bottom_dock_should_ignore(
            960, 1000, bounds, 1.0, &capsule, false, Some(false)
        ));
        // ...but holds capture while left mouse button is dragged (sliders).
        assert!(!compute_bottom_dock_should_ignore(
            960, 1000, bounds, 1.0, &capsule, true, Some(false)
        ));
    }

    #[test]
    fn should_emit_bottom_dock_outside_click_detects_fresh_outside_clicks_only() {
        let bounds = TopPillPhysicalBounds {
            x: 340,
            y: 512,
            width: 1240,
            height: 560,
        };
        let islands = vec![
            DockRect {
                x: 220.0,
                y: 496.0,
                width: 170.0,
                height: 52.0,
            },
            DockRect {
                x: 402.0,
                y: 496.0,
                width: 440.0,
                height: 52.0,
            },
            DockRect {
                x: 854.0,
                y: 200.0,
                width: 332.0,
                height: 348.0,
            },
        ];

        // Fresh left/right click outside all 3 islands while overlay is open -> emit dismiss.
        assert!(should_emit_bottom_dock_outside_click(
            120, 200, bounds, 1.0, &islands, true, false, true
        ));
        // Clicking inside an active island does not emit outside click.
        assert!(!should_emit_bottom_dock_outside_click(
            340 + 900,
            512 + 280,
            bounds,
            1.0,
            &islands,
            true,
            false,
            true,
        ));
        // Holding mouse button while dragging slider out of bounds does not dismiss.
        assert!(!should_emit_bottom_dock_outside_click(
            120, 200, bounds, 1.0, &islands, true, true, true
        ));
        // Idle dock with no expanded island does not emit outside click.
        assert!(!should_emit_bottom_dock_outside_click(
            120, 200, bounds, 1.0, &islands, false, false, true
        ));
    }

    #[test]
    fn compute_bottom_centered_bounds_clamps_fixed_canvas_on_compact_displays() {
        let clamped = compute_bottom_centered_bounds(0, 0, 1280, 720, 1.5, 1200.0, 500.0, 8.0);
        assert!(clamped.width <= 1280);
        assert!(clamped.height <= 720);
        assert!(clamped.x >= 0);
        assert!(clamped.y >= 0);
    }

    #[test]
    fn strip_frameless_style_bits_removes_caption_frame_and_box_flags() {
        use windows::Win32::UI::WindowsAndMessaging::{
            WS_BORDER, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_DLGFRAME, WS_OVERLAPPED, WS_POPUP,
            WS_VISIBLE,
        };
        let expected_popup =
            (WS_POPUP.0 | WS_VISIBLE.0 | WS_CLIPSIBLINGS.0 | WS_CLIPCHILDREN.0) as isize;
        let polluted = (WS_OVERLAPPED.0
            | WS_CLIPSIBLINGS.0
            | WS_CLIPCHILDREN.0
            | WS_CAPTION.0
            | WS_THICKFRAME.0
            | WS_SYSMENU.0
            | WS_MINIMIZEBOX.0
            | WS_MAXIMIZEBOX.0
            | WS_BORDER.0
            | WS_DLGFRAME.0) as isize;
        assert_eq!(enforce_frameless_style_bits(polluted, true), expected_popup);
        assert_eq!(
            enforce_frameless_style_bits(expected_popup & !(WS_VISIBLE.0 as isize), false),
            expected_popup & !(WS_VISIBLE.0 as isize)
        );
    }

    #[test]
    fn enforce_frameless_ex_style_bits_sets_toolwindow_and_strips_app_edge_flags() {
        use windows::Win32::UI::WindowsAndMessaging::{
            WS_EX_ACCEPTFILES, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_EX_WINDOWEDGE,
        };
        let polluted = (WS_EX_APPWINDOW.0
            | WS_EX_WINDOWEDGE.0
            | WS_EX_NOACTIVATE.0
            | WS_EX_ACCEPTFILES.0) as isize;
        let expected = (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_ACCEPTFILES.0) as isize;
        assert_eq!(enforce_frameless_ex_style_bits(polluted), expected);
    }

    #[test]
    fn compute_dock_bottom_margin_adapts_to_taskbar_visibility() {
        assert_eq!(compute_dock_bottom_margin_logical(true), 3.0);
        assert_eq!(compute_dock_bottom_margin_logical(false), 8.0);
    }

    #[test]
    fn cursor_peek_zones_restrict_to_center_edges_and_ignore_corners() {
        let mon = RectBounds {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let work = RectBounds {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };

        // Top Pill: top edge center triggers; top-right Close X and top-left tabs do NOT trigger.
        assert!(is_cursor_in_top_pill_peek_zone(960, 0, mon, 1.0));
        assert!(is_cursor_in_top_pill_peek_zone(1140, 2, mon, 1.0));
        assert!(!is_cursor_in_top_pill_peek_zone(1900, 0, mon, 1.0));
        assert!(!is_cursor_in_top_pill_peek_zone(80, 0, mon, 1.0));
        assert!(!is_cursor_in_top_pill_peek_zone(960, 8, mon, 1.0));

        // Bottom Dock: bottom edge horizontal band triggers; corners and mid-screen do NOT trigger.
        assert!(is_cursor_in_bottom_dock_peek_zone(960, 1079, mon, work, 1.0, true, true));
        assert!(is_cursor_in_bottom_dock_peek_zone(1260, 1078, mon, work, 1.0, true, false));
        assert!(!is_cursor_in_bottom_dock_peek_zone(40, 1079, mon, work, 1.0, true, true));
        assert!(!is_cursor_in_bottom_dock_peek_zone(1890, 1079, mon, work, 1.0, true, true));
        assert!(!is_cursor_in_bottom_dock_peek_zone(960, 1060, mon, work, 1.0, true, true));
    }

    #[test]
    fn edge_peek_tracker_enforces_280ms_dwell_400ms_grace_and_exclusive_block() {
        let mut tracker = EdgePeekTracker::default();
        let t0 = Instant::now();

        // Brief flick (< 280ms) does not peek.
        assert_eq!(tracker.step(t0, true, true, false, 280, 400), None);
        assert_eq!(
            tracker.step(t0 + Duration::from_millis(200), true, true, false, 280, 400),
            None
        );
        // Leaving resets dwell timer.
        assert_eq!(
            tracker.step(t0 + Duration::from_millis(210), true, false, false, 280, 400),
            None
        );
        // Re-entering and dwelling >= 280ms activates peek.
        let t1 = t0 + Duration::from_millis(300);
        assert_eq!(tracker.step(t1, true, true, false, 280, 400), None);
        assert_eq!(
            tracker.step(t1 + Duration::from_millis(285), true, true, false, 280, 400),
            Some(true)
        );
        assert!(tracker.peeking);

        // Moving inside pill/dock interactive rect holds peek open indefinitely.
        assert_eq!(
            tracker.step(t1 + Duration::from_millis(900), true, false, true, 280, 400),
            None
        );

        // Leaving interactive rect starts 400ms grace timer.
        let t_leave = t1 + Duration::from_millis(1000);
        assert_eq!(tracker.step(t_leave, true, false, false, 280, 400), None);
        assert_eq!(
            tracker.step(t_leave + Duration::from_millis(350), true, false, false, 280, 400),
            None
        );
        assert_eq!(
            tracker.step(t_leave + Duration::from_millis(405), true, false, false, 280, 400),
            Some(false)
        );
        assert!(!tracker.peeking);

        // ExclusiveGame (can_peek = false) cancels active peek immediately.
        let t2 = t_leave + Duration::from_millis(500);
        assert_eq!(tracker.step(t2, true, true, false, 280, 400), None);
        assert_eq!(
            tracker.step(t2 + Duration::from_millis(285), true, true, false, 280, 400),
            Some(true)
        );
        assert_eq!(
            tracker.step(t2 + Duration::from_millis(290), false, true, true, 280, 400),
            Some(false)
        );
        assert!(!tracker.peeking);

        // Alert peek opens immediately (0ms dwell) during BorderlessOrVideo and collapses after grace when alert ends.
        let t3 = t2 + Duration::from_millis(500);
        assert_eq!(
            tracker.step_with_alert(t3, true, false, false, true, 280, 400),
            Some(true)
        );
        assert!(tracker.peeking);
        assert_eq!(
            tracker.step_with_alert(t3 + Duration::from_millis(200), true, false, false, false, 280, 400),
            None
        );
        assert_eq!(
            tracker.step_with_alert(t3 + Duration::from_millis(620), true, false, false, false, 280, 400),
            Some(false)
        );
        assert!(!tracker.peeking);
    }

    #[test]
    fn overlay_window_core_respects_auto_hide_pill_in_fullscreen_and_peek_delay_presets() {
        let core = OverlayWindowCore::new();
        core.fullscreen_mode.store(
            fullscreen_mode_to_u8(FullscreenMode::BorderlessOrVideo),
            Ordering::Release,
        );

        // Default (hide_in_borderless_fullscreen = true): click-through edge indicator & peekable
        assert_eq!(core.desired_hwnd_mode(), OverlayHwndMode::EdgeIndicatorClickThrough);
        assert!(core.can_peek());

        // When autoHidePillInFullscreen = false: Top Pill stays InteractiveVisible in borderless video
        core.hide_in_borderless_fullscreen.store(false, Ordering::Release);
        assert_eq!(core.desired_hwnd_mode(), OverlayHwndMode::InteractiveVisible);
        assert!(!core.can_peek());

        // Exclusive D3D game always hides completely regardless of autoHidePillInFullscreen
        core.fullscreen_mode.store(
            fullscreen_mode_to_u8(FullscreenMode::ExclusiveGame),
            Ordering::Release,
        );
        assert_eq!(core.desired_hwnd_mode(), OverlayHwndMode::ExclusiveHidden);
        assert!(!core.can_peek());

        // Sanitize peek delay & notification banner presets
        assert_eq!(sanitize_cursor_peek_delay_ms(150), 150);
        assert_eq!(sanitize_cursor_peek_delay_ms(280), 280);
        assert_eq!(sanitize_cursor_peek_delay_ms(450), 450);
        assert_eq!(sanitize_cursor_peek_delay_ms(90), 280);

        assert_eq!(sanitize_notification_banner_duration_ms(3000), 3000);
        assert_eq!(sanitize_notification_banner_duration_ms(4500), 4500);
        assert_eq!(sanitize_notification_banner_duration_ms(7000), 7000);
        assert_eq!(sanitize_notification_banner_duration_ms(500), 4500);
    }
}
