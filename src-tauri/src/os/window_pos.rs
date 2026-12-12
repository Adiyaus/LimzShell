use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWCP_DONOTROUND, DWMWA_BORDER_COLOR,
    DWMWA_COLOR_NONE, DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, SetFocus, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, GetCursorPos, GetForegroundWindow,
    GetWindowLongPtrW, GetWindowThreadProcessId, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, ASFW_ANY, GWL_EXSTYLE, GWL_STYLE, HWND_TOPMOST, STYLESTRUCT,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, WM_MENUCHAR, WM_NCACTIVATE, WM_NCCALCSIZE,
    WM_NCDESTROY, WM_NCPAINT, WM_STYLECHANGING, WS_BORDER, WS_CAPTION, WS_DLGFRAME,
    WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_POPUP, WS_SYSMENU,
    WS_THICKFRAME, WS_VISIBLE,
};

use crate::models::DockRect;

pub const TOP_PILL_CANVAS_WIDTH: f64 = 476.0;
pub const TOP_PILL_CANVAS_HEIGHT: f64 = 276.0;
const TOP_MARGIN_LOGICAL: f64 = 4.0;
const PILL_HIT_TEST_ACTIVE_MS: u64 = 20;
const PILL_HIT_TEST_IDLE_MS: u64 = 40;
const PILL_HIT_TEST_NEAR_MARGIN_PX: i32 = 40;

pub const BOTTOM_DOCK_CANVAS_WIDTH: f64 = 1240.0;
pub const BOTTOM_DOCK_CANVAS_HEIGHT: f64 = 560.0;
const DEFAULT_DOCK_WIDTH: f64 = 840.0;
const DEFAULT_DOCK_HEIGHT: f64 = 120.0;
const MIN_DOCK_WIDTH: f64 = 240.0;
const MAX_DOCK_WIDTH: f64 = 1600.0;
const MIN_DOCK_HEIGHT: f64 = 44.0;
const MAX_DOCK_HEIGHT: f64 = 580.0;
const BOTTOM_MARGIN_LOGICAL: f64 = 8.0;
const BOTTOM_MARGIN_TASKBAR_HIDDEN_LOGICAL: f64 = 3.0;

pub const SEARCH_OVERLAY_WIDTH: f64 = 640.0;
pub const SEARCH_OVERLAY_HEIGHT: f64 = 440.0;
pub const SWITCHER_OVERLAY_WIDTH: f64 = 920.0;
pub const SWITCHER_OVERLAY_HEIGHT: f64 = 380.0;

const FULLSCREEN_HIDE_DELAY_MS: u64 = 260;
const HIT_TEST_ACTIVE_MS: u64 = 18;
const HIT_TEST_IDLE_MS: u64 = 32;
const HIT_TEST_NEAR_MARGIN_PX: i32 = 40;
const DOCK_HOVER_HYSTERESIS_PX: f64 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TopPillPhysicalBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub struct OverlayWindowCore {
    last_bounds: Mutex<Option<TopPillPhysicalBounds>>,
    scale_factor: Mutex<f64>,
    base_ex_style: Mutex<Option<i32>>,
    hide_generation: AtomicU64,
    fullscreen_hidden: AtomicBool,
    auto_hidden: AtomicBool,
    effective_hidden: AtomicBool,
}

impl OverlayWindowCore {
    fn new() -> Self {
        Self {
            last_bounds: Mutex::new(None),
            scale_factor: Mutex::new(1.0),
            base_ex_style: Mutex::new(None),
            hide_generation: AtomicU64::new(0),
            fullscreen_hidden: AtomicBool::new(false),
            auto_hidden: AtomicBool::new(false),
            effective_hidden: AtomicBool::new(false),
        }
    }

    fn is_hidden(&self) -> bool {
        self.fullscreen_hidden.load(Ordering::Acquire) || self.auto_hidden.load(Ordering::Acquire)
    }
}

pub struct TopPillLayoutState {
    core: OverlayWindowCore,
    interactive_rects: Mutex<Vec<DockRect>>,
    is_dragging_out: AtomicBool,
}

impl Default for TopPillLayoutState {
    fn default() -> Self {
        Self {
            core: OverlayWindowCore::new(),
            interactive_rects: Mutex::new(Vec::new()),
            is_dragging_out: AtomicBool::new(false),
        }
    }
}

pub struct BottomDockLayoutState {
    core: OverlayWindowCore,
    interactive_rects: Mutex<Vec<DockRect>>,
    has_active_overlay: AtomicBool,
    hide_taskbar_active: AtomicBool,
}

impl Default for BottomDockLayoutState {
    fn default() -> Self {
        Self {
            core: OverlayWindowCore::new(),
            interactive_rects: Mutex::new(Vec::new()),
            has_active_overlay: AtomicBool::new(false),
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

pub fn compute_center_bounds(
    monitor_x: i32,
    monitor_y: i32,
    monitor_width: u32,
    monitor_height: u32,
    scale_factor: f64,
    logical_width: f64,
    logical_height: f64,
) -> TopPillPhysicalBounds {
    let scale = normalize_scale(scale_factor);
    let max_phys_w = ((monitor_width as i64) - (32.0 * scale).round() as i64).max(320) as u32;
    let max_phys_h = ((monitor_height as i64) - (48.0 * scale).round() as i64).max(240) as u32;
    let width = ((logical_width.max(1.0) * scale).round().max(1.0) as u32).min(max_phys_w);
    let height = ((logical_height.max(1.0) * scale).round().max(1.0) as u32).min(max_phys_h);
    let x = monitor_x + ((monitor_width as i64 - width as i64) / 2) as i32;
    let y = monitor_y + ((monitor_height as i64 - height as i64) / 2) as i32;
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

/// Intercepts Windows non-client messages and style mutations so OS titlebars can never redraw.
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
        // Suppress Alt+<key> mnemonic system menu / beep in focused frameless overlays (e.g. switcher-overlay).
        WM_MENUCHAR => LRESULT((1 << 16) as isize),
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
    if let Some(hidden) = with_overlay_core(app, label, |c| c.is_hidden()) {
        return !hidden;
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

/// Applies 3-layer frameless defense on startup-hidden overlays without setting `WS_VISIBLE`.
pub fn enforce_hidden_overlay_frameless_sync(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    apply_frameless_win32_style(&window, true, false);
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

fn center_overlay_logical_size(label: &str) -> (f64, f64) {
    match label {
        "search-overlay" => (SEARCH_OVERLAY_WIDTH, SEARCH_OVERLAY_HEIGHT),
        "switcher-overlay" => (SWITCHER_OVERLAY_WIDTH, SWITCHER_OVERLAY_HEIGHT),
        _ => (SEARCH_OVERLAY_WIDTH, SEARCH_OVERLAY_HEIGHT),
    }
}

fn resolve_center_overlay_bounds(
    app: &AppHandle,
    window: &WebviewWindow,
    label: &str,
) -> Result<TopPillPhysicalBounds, String> {
    let monitor = resolve_primary_monitor(app, window, label)?;
    let pos = monitor.position();
    let size = monitor.size();
    let scale = monitor.scale_factor();
    let (logical_w, logical_h) = center_overlay_logical_size(label);
    Ok(compute_center_bounds(
        pos.x,
        pos.y,
        size.width,
        size.height,
        scale,
        logical_w,
        logical_h,
    ))
}

/// Centers a modal overlay (`search-overlay` / `switcher-overlay`) on the primary monitor.
pub fn position_center_overlay(app: &AppHandle, label: &str) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("{label} window is not registered"))?;
    let bounds = resolve_center_overlay_bounds(app, &window, label)?;
    let ensure_visible = window.is_visible().unwrap_or(false);
    let win = window.clone();
    app.run_on_main_thread(move || {
        apply_frameless_win32_style(&win, false, ensure_visible);
        if let Ok(raw_hwnd) = win.hwnd() {
            unsafe {
                let _ = SetWindowPos(
                    HWND(raw_hwnd.0),
                    HWND_TOPMOST,
                    bounds.x,
                    bounds.y,
                    bounds.width as i32,
                    bounds.height as i32,
                    SWP_NOACTIVATE,
                );
            }
        }
    })
    .map_err(|e| format!("failed to schedule {label} center positioning: {e}"))
}

fn is_center_overlay_expected_open(label: &str) -> bool {
    match label {
        "search-overlay" => crate::os::hooks::is_search_overlay_open(),
        "switcher-overlay" => crate::os::hooks::is_switcher_ui_open(),
        _ => true,
    }
}

/// Shows a centered overlay window (`search-overlay` / `switcher-overlay`) and acquires OS keyboard focus reliably.
pub fn show_and_focus_overlay(app: &AppHandle, label: &str) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("{label} window is not registered"))?;
    let bounds = resolve_center_overlay_bounds(app, &window, label)?;
    let win = window.clone();
    let win_label = label.to_string();

    app.run_on_main_thread(move || {
        if !is_center_overlay_expected_open(&win_label) {
            return;
        }
        apply_frameless_win32_style(&win, false, false);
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
                    bounds.x,
                    bounds.y,
                    bounds.width as i32,
                    bounds.height as i32,
                    SWP_SHOWWINDOW | SWP_FRAMECHANGED,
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
    .map_err(|e| format!("failed to show and focus {label}: {e}"))
}

/// Hides an overlay window (`search-overlay` / `switcher-overlay`) without altering its frameless state.
pub fn hide_overlay_window(app: &AppHandle, label: &str) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("{label} window is not registered"))?;
    let win = window.clone();
    let win_label = label.to_string();
    app.run_on_main_thread(move || {
        if is_center_overlay_expected_open(&win_label) {
            return;
        }
        if let Ok(raw_hwnd) = win.hwnd() {
            unsafe {
                let _ = ShowWindow(HWND(raw_hwnd.0), SW_HIDE);
            }
        }
    })
    .map_err(|e| format!("failed to hide {label}: {e}"))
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

fn resolve_top_pill_bounds(
    app: &AppHandle,
    window: &WebviewWindow,
    logical_width: f64,
    logical_height: f64,
) -> Result<(TopPillPhysicalBounds, f64), String> {
    let monitor = resolve_primary_monitor(app, window, "top-pill")?;
    let pos = monitor.position();
    let size = monitor.size();
    let scale = monitor.scale_factor();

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
    ))
}

fn resolve_bottom_dock_bounds(
    app: &AppHandle,
    window: &WebviewWindow,
    logical_width: f64,
    logical_height: f64,
) -> Result<(TopPillPhysicalBounds, f64), String> {
    let monitor = resolve_primary_monitor(app, window, "bottom-dock")?;
    let scale = monitor.scale_factor();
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
        let ensure_visible =
            !with_overlay_core(&app_handle, &win_label, |c| c.is_hidden()).unwrap_or(false);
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

    let (hidden, changed, generation) = with_overlay_core(app, label, |core| {
        let next_hidden = core.is_hidden();
        let prev_hidden = core.effective_hidden.swap(next_hidden, Ordering::AcqRel);
        let gen = core.hide_generation.fetch_add(1, Ordering::SeqCst) + 1;
        (next_hidden, prev_hidden != next_hidden, gen)
    })
    .unwrap_or((false, false, 0));

    if !changed {
        return Ok(());
    }

    let bounds = if hidden { None } else { bounds_if_showing() };
    let app_handle = app.clone();
    let win = window.clone();
    let win_label = label.to_string();

    if hidden {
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
                core.hide_generation.load(Ordering::SeqCst) == generation && core.is_hidden()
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
    } else {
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
    let (bounds, scale) =
        resolve_top_pill_bounds(app, &window, TOP_PILL_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT)?;

    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        if let Ok(mut guard) = state.core.last_bounds.lock() {
            *guard = Some(bounds);
        }
        if let Ok(mut s_guard) = state.core.scale_factor.lock() {
            *s_guard = scale;
        }
    }

    apply_physical_bounds_on_main_thread(app, &window, bounds, "top-pill")
}

/// Updates `top-pill` hit-tested interactive capsule rectangles without resizing the native HWND.
#[tauri::command]
pub fn set_top_pill_interactive_rects(app: AppHandle, rects: Vec<DockRect>) -> Result<(), String> {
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

/// Disables/restores mouse interaction and visibility of `top-pill` during fullscreen transitions.
pub fn set_top_pill_fullscreen_hidden(app: &AppHandle, hidden: bool) -> Result<(), String> {
    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        state.core.fullscreen_hidden.store(hidden, Ordering::Release);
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
    let (bounds, scale) = resolve_bottom_dock_bounds(
        app,
        &window,
        BOTTOM_DOCK_CANVAS_WIDTH,
        BOTTOM_DOCK_CANVAS_HEIGHT,
    )?;

    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        if let Ok(mut guard) = state.core.last_bounds.lock() {
            *guard = Some(bounds);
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

    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        if let Ok(mut rects_guard) = state.interactive_rects.lock() {
            *rects_guard = sanitized;
        }
        if let Some(overlay_open) = has_active_overlay {
            state
                .has_active_overlay
                .store(overlay_open, Ordering::Release);
        }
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

/// Disables/restores mouse interaction and visibility of `bottom-dock` during fullscreen transitions.
pub fn set_bottom_dock_fullscreen_hidden(app: &AppHandle, hidden: bool) -> Result<(), String> {
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state.core.fullscreen_hidden.store(hidden, Ordering::Release);
    }
    sync_overlay_visibility(app, "bottom-dock", || current_bottom_dock_bounds(app))
}

/// Hides/restores `bottom-dock` for maximized-window auto-hide without overriding fullscreen priority.
pub fn set_bottom_dock_auto_hidden(app: &AppHandle, hidden: bool) -> Result<(), String> {
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state.core.auto_hidden.store(hidden, Ordering::Release);
    }
    sync_overlay_visibility(app, "bottom-dock", || current_bottom_dock_bounds(app))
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

/// Hit-tests `GetCursorPos` against `top-pill`'s active visual capsule rectangle so transparent
/// surrounding space never intercepts clicks over browser tabs or top-edge apps.
pub fn start_top_pill_hit_tester(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-pill-hittest"))
        .spawn(move || {
            let mut last_ignore: Option<bool> = None;

            loop {
                let mut sleep_ms = PILL_HIT_TEST_IDLE_MS;

                if let (Some(state), Some(window)) = (
                    app_handle.try_state::<TopPillLayoutState>(),
                    app_handle.get_webview_window("top-pill"),
                ) {
                    if state.core.is_hidden() {
                        last_ignore = None;
                        std::thread::sleep(Duration::from_millis(PILL_HIT_TEST_IDLE_MS));
                        continue;
                    }

                    let bounds = state.core.last_bounds.lock().ok().and_then(|g| *g);
                    let scale = state
                        .core
                        .scale_factor
                        .lock()
                        .ok()
                        .map(|g| *g)
                        .unwrap_or(1.0);

                    if let Some(b) = bounds {
                        let mut pt = POINT::default();
                        if unsafe { GetCursorPos(&mut pt).is_ok() } {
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
                            let rects = state
                                .interactive_rects
                                .lock()
                                .map(|g| g.clone())
                                .unwrap_or_default();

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
                }

                std::thread::sleep(Duration::from_millis(sleep_ms));
            }
        });
}

/// Hit-tests the mouse cursor against `bottom-dock`'s interactive zone & popover rectangles so
/// transparent gaps and closed popover regions pass clicks cleanly through to apps behind.
pub fn start_bottom_dock_hit_tester(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-dock-hittest"))
        .spawn(move || {
            let mut last_ignore: Option<bool> = None;
            let mut prev_mouse_down = false;

            loop {
                let mut sleep_ms = HIT_TEST_IDLE_MS;

                if let (Some(state), Some(window)) = (
                    app_handle.try_state::<BottomDockLayoutState>(),
                    app_handle.get_webview_window("bottom-dock"),
                ) {
                    if state.core.is_hidden() {
                        last_ignore = None;
                        prev_mouse_down = false;
                        std::thread::sleep(Duration::from_millis(HIT_TEST_IDLE_MS));
                        continue;
                    }

                    let bounds = state.core.last_bounds.lock().ok().and_then(|g| *g);
                    let scale = state
                        .core
                        .scale_factor
                        .lock()
                        .ok()
                        .map(|g| *g)
                        .unwrap_or(1.0);
                    let has_active_overlay = state.has_active_overlay.load(Ordering::Acquire);

                    if let Some(b) = bounds {
                        let mut pt = POINT::default();
                        if unsafe { GetCursorPos(&mut pt).is_ok() } {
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
                            let rects = state
                                .interactive_rects
                                .lock()
                                .map(|g| g.clone())
                                .unwrap_or_default();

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

        assert_eq!(BOTTOM_DOCK_CANVAS_WIDTH, 1240.0);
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
    fn compute_center_bounds_handles_dpi_negative_origin_and_clamping() {
        assert_eq!(
            compute_center_bounds(0, 0, 1920, 1080, 1.0, 640.0, 440.0),
            TopPillPhysicalBounds {
                x: 640,
                y: 320,
                width: 640,
                height: 440,
            }
        );

        assert_eq!(
            compute_center_bounds(-2560, 0, 2560, 1440, 1.25, 920.0, 380.0),
            TopPillPhysicalBounds {
                x: -1855,
                y: 482,
                width: 1150,
                height: 475,
            }
        );

        // On a small scaled viewport (1280x720 physical @ 1.5x), bounds clamp within monitor margins.
        let clamped = compute_center_bounds(0, 0, 1280, 720, 1.5, 920.0, 380.0);
        assert!(clamped.width <= 1280 - 48);
        assert!(clamped.height <= 720 - 72);
        assert!(clamped.x >= 0);
        assert!(clamped.y >= 0);
    }
}
