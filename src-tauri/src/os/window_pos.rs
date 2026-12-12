use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Manager, WebviewWindow};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
    DWMWA_NCRENDERING_POLICY,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowLongPtrW, GetWindowLongW, SetWindowLongPtrW, SetWindowLongW,
    SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_STYLE, HWND_TOPMOST, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE, WS_CAPTION,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_SYSMENU,
    WS_THICKFRAME,
};

use crate::models::DockRect;

const DEFAULT_PILL_WIDTH: f64 = 240.0;
const DEFAULT_PILL_HEIGHT: f64 = 50.0;
const MIN_PILL_WIDTH: f64 = 140.0;
const MAX_PILL_WIDTH: f64 = 720.0;
const MIN_PILL_HEIGHT: f64 = 36.0;
const MAX_PILL_HEIGHT: f64 = 420.0;
const TOP_MARGIN_LOGICAL: f64 = 4.0;

const DEFAULT_DOCK_WIDTH: f64 = 840.0;
const DEFAULT_DOCK_HEIGHT: f64 = 120.0;
const MIN_DOCK_WIDTH: f64 = 240.0;
const MAX_DOCK_WIDTH: f64 = 1600.0;
const MIN_DOCK_HEIGHT: f64 = 44.0;
const MAX_DOCK_HEIGHT: f64 = 520.0;
const BOTTOM_MARGIN_LOGICAL: f64 = 8.0;

const FULLSCREEN_HIDE_DELAY_MS: u64 = 260;
const HIT_TEST_ACTIVE_MS: u64 = 24;
const HIT_TEST_IDLE_MS: u64 = 80;
const HIT_TEST_NEAR_MARGIN_PX: i32 = 36;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TopPillPhysicalBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub struct OverlayWindowCore {
    logical_size: Mutex<(f64, f64)>,
    last_bounds: Mutex<Option<TopPillPhysicalBounds>>,
    scale_factor: Mutex<f64>,
    base_ex_style: Mutex<Option<i32>>,
    hide_generation: AtomicU64,
    fullscreen_hidden: AtomicBool,
}

impl OverlayWindowCore {
    fn new(default_width: f64, default_height: f64) -> Self {
        Self {
            logical_size: Mutex::new((default_width, default_height)),
            last_bounds: Mutex::new(None),
            scale_factor: Mutex::new(1.0),
            base_ex_style: Mutex::new(None),
            hide_generation: AtomicU64::new(0),
            fullscreen_hidden: AtomicBool::new(false),
        }
    }
}

pub struct TopPillLayoutState {
    core: OverlayWindowCore,
}

impl Default for TopPillLayoutState {
    fn default() -> Self {
        Self {
            core: OverlayWindowCore::new(DEFAULT_PILL_WIDTH, DEFAULT_PILL_HEIGHT),
        }
    }
}

pub struct BottomDockLayoutState {
    core: OverlayWindowCore,
    interactive_rects: Mutex<Vec<DockRect>>,
}

impl Default for BottomDockLayoutState {
    fn default() -> Self {
        Self {
            core: OverlayWindowCore::new(DEFAULT_DOCK_WIDTH, DEFAULT_DOCK_HEIGHT),
            interactive_rects: Mutex::new(Vec::new()),
        }
    }
}

pub fn sanitize_top_pill_logical_size(width: f64, height: f64) -> (f64, f64) {
    sanitize_logical_size(
        width,
        height,
        DEFAULT_PILL_WIDTH,
        DEFAULT_PILL_HEIGHT,
        MIN_PILL_WIDTH,
        MAX_PILL_WIDTH,
        MIN_PILL_HEIGHT,
        MAX_PILL_HEIGHT,
    )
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
    let width = (logical_width.max(1.0) * scale).round().max(1.0) as u32;
    let height = (logical_height.max(1.0) * scale).round().max(1.0) as u32;
    let x = work_x + ((work_width as i64 - width as i64) / 2) as i32;
    let work_bottom = work_y as i64 + work_height as i64;
    let margin_px = (bottom_margin_logical * scale).round() as i64;
    let y = (work_bottom - height as i64 - margin_px) as i32;
    TopPillPhysicalBounds {
        x,
        y,
        width,
        height,
    }
}

pub fn is_point_in_interactive_rects(
    cursor_x: i32,
    cursor_y: i32,
    bounds: TopPillPhysicalBounds,
    scale_factor: f64,
    rects: &[DockRect],
) -> bool {
    let scale = normalize_scale(scale_factor);
    let rel_x = (cursor_x - bounds.x) as f64 / scale;
    let rel_y = (cursor_y - bounds.y) as f64 / scale;
    if rel_x < 0.0 || rel_y < 0.0 {
        return false;
    }
    if rects.is_empty() {
        return false;
    }
    rects.iter().any(|r| {
        r.width > 0.0
            && r.height > 0.0
            && rel_x >= r.x
            && rel_x <= r.x + r.width
            && rel_y >= r.y
            && rel_y <= r.y + r.height
    })
}

fn normalize_scale(scale_factor: f64) -> f64 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    }
}

pub fn strip_frameless_style_bits(style: isize) -> isize {
    let strip_mask = (WS_CAPTION.0
        | WS_THICKFRAME.0
        | WS_SYSMENU.0
        | WS_MINIMIZEBOX.0
        | WS_MAXIMIZEBOX.0) as isize;
    style & !strip_mask
}

fn disable_dwm_frame_artifacts(window: &WebviewWindow) {
    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(raw_hwnd.0);
    let nc_policy = DWMNCRP_DISABLED.0;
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
            DWMWA_BORDER_COLOR,
            &border_none as *const u32 as *const _,
            size_of::<u32>() as u32,
        );
    }
}

fn apply_frameless_win32_style(window: &WebviewWindow, force_frame_changed: bool) {
    if force_frame_changed {
        let _ = window.set_decorations(false);
        let _ = window.set_shadow(false);
        let _ = window.set_resizable(false);
    }
    disable_dwm_frame_artifacts(window);

    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(raw_hwnd.0);
    unsafe {
        let current_style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let next_style = strip_frameless_style_bits(current_style);
        if next_style != current_style {
            SetWindowLongPtrW(hwnd, GWL_STYLE, next_style);
        }
        if next_style != current_style || force_frame_changed {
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

/// Explicitly strips native Win32 frame/caption styles and forces DWM frame recalculation.
pub fn enforce_window_frameless(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let _ = app.run_on_main_thread(move || {
        apply_frameless_win32_style(&window, true);
    });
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
    let work = monitor.work_area();
    let scale = monitor.scale_factor();

    Ok((
        compute_bottom_centered_bounds(
            work.position.x,
            work.position.y,
            work.size.width,
            work.size.height,
            scale,
            logical_width,
            logical_height,
            BOTTOM_MARGIN_LOGICAL,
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
    let win = window.clone();
    app.run_on_main_thread(move || {
        apply_frameless_win32_style(&win, false);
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

fn current_core_size(core: &OverlayWindowCore, fallback: (f64, f64)) -> (f64, f64) {
    core.logical_size
        .lock()
        .ok()
        .map(|guard| *guard)
        .unwrap_or(fallback)
}

fn apply_overlay_fullscreen_hidden(
    app: &AppHandle,
    label: &str,
    hidden: bool,
    bounds: Option<TopPillPhysicalBounds>,
) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("{label} window is not registered"))?;

    let generation = with_overlay_core(app, label, |core| {
        core.fullscreen_hidden.store(hidden, Ordering::Release);
        core.hide_generation.fetch_add(1, Ordering::SeqCst) + 1
    })
    .unwrap_or(0);

    let app_handle = app.clone();
    let win = window.clone();
    let win_label = label.to_string();

    if hidden {
        app.run_on_main_thread(move || {
            apply_frameless_win32_style(&win, false);
            if let Ok(raw_hwnd) = win.hwnd() {
                let hwnd = HWND(raw_hwnd.0);
                unsafe {
                    let current_ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
                    let _ = with_overlay_core(&app_handle, &win_label, |core| {
                        if let Ok(mut base) = core.base_ex_style.lock() {
                            if base.is_none() {
                                *base = Some(current_ex);
                            }
                        }
                    });
                    let passthrough_ex = current_ex
                        | WS_EX_TRANSPARENT.0 as i32
                        | WS_EX_LAYERED.0 as i32
                        | WS_EX_NOACTIVATE.0 as i32;
                    SetWindowLongW(hwnd, GWL_EXSTYLE, passthrough_ex);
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
        .map_err(|e| format!("failed to apply fullscreen click-through for {label}: {e}"))?;

        let delayed_app = app.clone();
        let delayed_label = label.to_string();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(FULLSCREEN_HIDE_DELAY_MS)).await;
            let still_current = with_overlay_core(&delayed_app, &delayed_label, |core| {
                core.hide_generation.load(Ordering::SeqCst) == generation
            })
            .unwrap_or(false);
            if !still_current {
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
            apply_frameless_win32_style(&win, false);
            if let Ok(raw_hwnd) = win.hwnd() {
                let hwnd = HWND(raw_hwnd.0);
                unsafe {
                    let saved_base = with_overlay_core(&app_handle, &win_label, |core| {
                        core.base_ex_style.lock().ok().and_then(|g| *g)
                    })
                    .flatten();

                    let restored_ex = saved_base.unwrap_or_else(|| {
                        GetWindowLongW(hwnd, GWL_EXSTYLE)
                            & !(WS_EX_TRANSPARENT.0 as i32
                                | WS_EX_LAYERED.0 as i32
                                | WS_EX_NOACTIVATE.0 as i32)
                    });
                    SetWindowLongW(hwnd, GWL_EXSTYLE, restored_ex);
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
        .map_err(|e| format!("failed to restore {label} after fullscreen: {e}"))?;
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

/// Centers `top-pill` along the top edge of the primary monitor with exact DPI scaling.
pub fn position_top_pill(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("top-pill")
        .ok_or_else(|| String::from("top-pill window is not registered"))?;
    let (logical_w, logical_h) = app
        .try_state::<TopPillLayoutState>()
        .map(|s| current_core_size(&s.core, (DEFAULT_PILL_WIDTH, DEFAULT_PILL_HEIGHT)))
        .unwrap_or((DEFAULT_PILL_WIDTH, DEFAULT_PILL_HEIGHT));
    let (bounds, scale) = resolve_top_pill_bounds(app, &window, logical_w, logical_h)?;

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

/// Dynamically resizes and re-centers `top-pill` around its active content capsule.
#[tauri::command]
pub fn set_top_pill_bounds(app: AppHandle, width: f64, height: f64) -> Result<(), String> {
    let (sanitized_w, sanitized_h) = sanitize_top_pill_logical_size(width, height);
    let window = app
        .get_webview_window("top-pill")
        .ok_or_else(|| String::from("top-pill window is not registered"))?;

    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        if let Ok(mut guard) = state.core.logical_size.lock() {
            *guard = (sanitized_w, sanitized_h);
        }
    }

    let (bounds, scale) = resolve_top_pill_bounds(&app, &window, sanitized_w, sanitized_h)?;

    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        if let Ok(mut s_guard) = state.core.scale_factor.lock() {
            *s_guard = scale;
        }
        if let Ok(mut guard) = state.core.last_bounds.lock() {
            if *guard == Some(bounds) {
                return Ok(());
            }
            *guard = Some(bounds);
        }
    }

    apply_physical_bounds_on_main_thread(&app, &window, bounds, "top-pill")
}

/// Disables/restores mouse interaction and visibility of `top-pill` during fullscreen transitions.
pub fn set_top_pill_fullscreen_hidden(app: &AppHandle, hidden: bool) -> Result<(), String> {
    let bounds = if hidden {
        None
    } else {
        let window = app.get_webview_window("top-pill");
        let (w, h) = app
            .try_state::<TopPillLayoutState>()
            .map(|s| current_core_size(&s.core, (DEFAULT_PILL_WIDTH, DEFAULT_PILL_HEIGHT)))
            .unwrap_or((DEFAULT_PILL_WIDTH, DEFAULT_PILL_HEIGHT));
        window.and_then(|win| resolve_top_pill_bounds(app, &win, w, h).ok().map(|b| b.0))
    };
    apply_overlay_fullscreen_hidden(app, "top-pill", hidden, bounds)
}

/// Centers `bottom-dock` along the bottom work-area edge of the primary monitor with exact DPI scaling.
pub fn position_bottom_dock(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("bottom-dock")
        .ok_or_else(|| String::from("bottom-dock window is not registered"))?;
    let (logical_w, logical_h) = app
        .try_state::<BottomDockLayoutState>()
        .map(|s| current_core_size(&s.core, (DEFAULT_DOCK_WIDTH, DEFAULT_DOCK_HEIGHT)))
        .unwrap_or((DEFAULT_DOCK_WIDTH, DEFAULT_DOCK_HEIGHT));
    let (bounds, scale) = resolve_bottom_dock_bounds(app, &window, logical_w, logical_h)?;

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

/// Updates `bottom-dock` window dimensions and hit-tested interactive capsule/popover rects.
#[tauri::command]
pub fn set_bottom_dock_layout(
    app: AppHandle,
    width: f64,
    height: f64,
    interactive_rects: Vec<DockRect>,
) -> Result<(), String> {
    let (sanitized_w, sanitized_h) = sanitize_bottom_dock_logical_size(width, height);
    let window = app
        .get_webview_window("bottom-dock")
        .ok_or_else(|| String::from("bottom-dock window is not registered"))?;

    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        if let Ok(mut guard) = state.core.logical_size.lock() {
            *guard = (sanitized_w, sanitized_h);
        }
        if let Ok(mut rects_guard) = state.interactive_rects.lock() {
            *rects_guard = interactive_rects;
        }
    }

    let (bounds, scale) = resolve_bottom_dock_bounds(&app, &window, sanitized_w, sanitized_h)?;

    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        if let Ok(mut s_guard) = state.core.scale_factor.lock() {
            *s_guard = scale;
        }
        if let Ok(mut guard) = state.core.last_bounds.lock() {
            if *guard == Some(bounds) {
                return Ok(());
            }
            *guard = Some(bounds);
        }
    }

    apply_physical_bounds_on_main_thread(&app, &window, bounds, "bottom-dock")
}

/// Disables/restores mouse interaction and visibility of `bottom-dock` during fullscreen transitions.
pub fn set_bottom_dock_fullscreen_hidden(app: &AppHandle, hidden: bool) -> Result<(), String> {
    let bounds = if hidden {
        None
    } else {
        let window = app.get_webview_window("bottom-dock");
        let (w, h) = app
            .try_state::<BottomDockLayoutState>()
            .map(|s| current_core_size(&s.core, (DEFAULT_DOCK_WIDTH, DEFAULT_DOCK_HEIGHT)))
            .unwrap_or((DEFAULT_DOCK_WIDTH, DEFAULT_DOCK_HEIGHT));
        window.and_then(|win| resolve_bottom_dock_bounds(app, &win, w, h).ok().map(|b| b.0))
    };
    apply_overlay_fullscreen_hidden(app, "bottom-dock", hidden, bounds)
}

/// Hit-tests the mouse cursor against `bottom-dock`'s interactive zone & popover rectangles so
/// transparent gaps and closed popover regions pass clicks cleanly through to apps behind.
pub fn start_bottom_dock_hit_tester(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-dock-hittest"))
        .spawn(move || {
            let mut last_ignore: Option<bool> = None;

            loop {
                let mut sleep_ms = HIT_TEST_IDLE_MS;

                if let (Some(state), Some(window)) = (
                    app_handle.try_state::<BottomDockLayoutState>(),
                    app_handle.get_webview_window("bottom-dock"),
                ) {
                    if state.core.fullscreen_hidden.load(Ordering::Acquire) {
                        last_ignore = Some(true);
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

                    if let Some(b) = bounds {
                        let mut pt = POINT::default();
                        if unsafe { GetCursorPos(&mut pt).is_ok() } {
                            let near_window = pt.x >= b.x - HIT_TEST_NEAR_MARGIN_PX
                                && pt.x <= b.x + b.width as i32 + HIT_TEST_NEAR_MARGIN_PX
                                && pt.y >= b.y - HIT_TEST_NEAR_MARGIN_PX
                                && pt.y <= b.y + b.height as i32 + HIT_TEST_NEAR_MARGIN_PX;

                            if near_window {
                                sleep_ms = HIT_TEST_ACTIVE_MS;
                            }

                            let left_button_held =
                                unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };

                            let should_ignore = if left_button_held && last_ignore == Some(false) {
                                false
                            } else {
                                let rects = state
                                    .interactive_rects
                                    .lock()
                                    .map(|g| g.clone())
                                    .unwrap_or_default();
                                !is_point_in_interactive_rects(pt.x, pt.y, b, scale, &rects)
                            };

                            if last_ignore != Some(should_ignore) {
                                if window.set_ignore_cursor_events(should_ignore).is_ok() {
                                    last_ignore = Some(should_ignore);
                                }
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
    fn sanitize_logical_size_clamps_and_handles_non_finite_values() {
        assert_eq!(sanitize_top_pill_logical_size(f64::NAN, 80.0), (240.0, 50.0));
        assert_eq!(sanitize_top_pill_logical_size(50.0, 10.0), (140.0, 36.0));
        assert_eq!(sanitize_top_pill_logical_size(1200.0, 900.0), (720.0, 420.0));
        assert_eq!(sanitize_top_pill_logical_size(348.4, 196.2), (348.4, 196.2));
        assert_eq!(sanitize_bottom_dock_logical_size(f64::INFINITY, 60.0), (840.0, 120.0));
    }

    #[test]
    fn strip_frameless_style_bits_removes_caption_frame_and_box_flags() {
        use windows::Win32::UI::WindowsAndMessaging::{
            WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_POPUP, WS_VISIBLE,
        };
        let base_popup =
            (WS_POPUP.0 | WS_VISIBLE.0 | WS_CLIPSIBLINGS.0 | WS_CLIPCHILDREN.0) as isize;
        let polluted = base_popup
            | (WS_CAPTION.0
                | WS_THICKFRAME.0
                | WS_SYSMENU.0
                | WS_MINIMIZEBOX.0
                | WS_MAXIMIZEBOX.0) as isize;
        assert_eq!(strip_frameless_style_bits(polluted), base_popup);
        assert_eq!(strip_frameless_style_bits(base_popup), base_popup);
    }
}
