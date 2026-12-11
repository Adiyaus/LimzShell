use std::mem::size_of;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Manager, WebviewWindow};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
    DWMWA_NCRENDERING_POLICY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongW, SetWindowLongW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE,
    SW_SHOWNOACTIVATE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
};

const DEFAULT_PILL_WIDTH: f64 = 240.0;
const DEFAULT_PILL_HEIGHT: f64 = 50.0;
const MIN_PILL_WIDTH: f64 = 140.0;
const MAX_PILL_WIDTH: f64 = 720.0;
const MIN_PILL_HEIGHT: f64 = 36.0;
const MAX_PILL_HEIGHT: f64 = 420.0;
const TOP_MARGIN_LOGICAL: f64 = 4.0;
const FULLSCREEN_HIDE_DELAY_MS: u64 = 260;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TopPillPhysicalBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub struct TopPillLayoutState {
    logical_size: Mutex<(f64, f64)>,
    last_bounds: Mutex<Option<TopPillPhysicalBounds>>,
    base_ex_style: Mutex<Option<i32>>,
    hide_generation: AtomicU64,
}

impl Default for TopPillLayoutState {
    fn default() -> Self {
        Self {
            logical_size: Mutex::new((DEFAULT_PILL_WIDTH, DEFAULT_PILL_HEIGHT)),
            last_bounds: Mutex::new(None),
            base_ex_style: Mutex::new(None),
            hide_generation: AtomicU64::new(0),
        }
    }
}

pub fn sanitize_top_pill_logical_size(width: f64, height: f64) -> (f64, f64) {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return (DEFAULT_PILL_WIDTH, DEFAULT_PILL_HEIGHT);
    }
    (
        width.clamp(MIN_PILL_WIDTH, MAX_PILL_WIDTH),
        height.clamp(MIN_PILL_HEIGHT, MAX_PILL_HEIGHT),
    )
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
    let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    };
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

fn resolve_top_pill_bounds(
    app: &AppHandle,
    window: &WebviewWindow,
    logical_width: f64,
    logical_height: f64,
) -> Result<TopPillPhysicalBounds, String> {
    let monitor = window
        .primary_monitor()
        .map_err(|e| format!("failed to query primary monitor: {e}"))?
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())
        .ok_or_else(|| String::from("no active monitor available for top-pill"))?;

    let pos = monitor.position();
    let size = monitor.size();
    let scale = monitor.scale_factor();

    Ok(compute_top_centered_bounds(
        pos.x,
        pos.y,
        size.width,
        scale,
        logical_width,
        logical_height,
        TOP_MARGIN_LOGICAL,
    ))
}

fn apply_physical_bounds_on_main_thread(
    app: &AppHandle,
    window: &WebviewWindow,
    bounds: TopPillPhysicalBounds,
) -> Result<(), String> {
    let win = window.clone();
    app.run_on_main_thread(move || {
        disable_dwm_frame_artifacts(&win);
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
    .map_err(|e| format!("failed to schedule top-pill bounds update: {e}"))
}

fn current_logical_size(app: &AppHandle) -> (f64, f64) {
    app.try_state::<TopPillLayoutState>()
        .and_then(|state| state.logical_size.lock().ok().map(|guard| *guard))
        .unwrap_or((DEFAULT_PILL_WIDTH, DEFAULT_PILL_HEIGHT))
}

/// Centers `top-pill` along the top edge of the primary monitor with exact DPI scaling.
pub fn position_top_pill(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("top-pill")
        .ok_or_else(|| String::from("top-pill window is not registered"))?;
    let (logical_w, logical_h) = current_logical_size(app);
    let bounds = resolve_top_pill_bounds(app, &window, logical_w, logical_h)?;

    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        if let Ok(mut guard) = state.last_bounds.lock() {
            *guard = Some(bounds);
        }
    }

    apply_physical_bounds_on_main_thread(app, &window, bounds)
}

/// Dynamically resizes and re-centers `top-pill` around its active content capsule.
#[tauri::command]
pub fn set_top_pill_bounds(app: AppHandle, width: f64, height: f64) -> Result<(), String> {
    let (sanitized_w, sanitized_h) = sanitize_top_pill_logical_size(width, height);
    let window = app
        .get_webview_window("top-pill")
        .ok_or_else(|| String::from("top-pill window is not registered"))?;

    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        if let Ok(mut guard) = state.logical_size.lock() {
            *guard = (sanitized_w, sanitized_h);
        }
    }

    let bounds = resolve_top_pill_bounds(&app, &window, sanitized_w, sanitized_h)?;

    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        if let Ok(mut guard) = state.last_bounds.lock() {
            if *guard == Some(bounds) {
                return Ok(());
            }
            *guard = Some(bounds);
        }
    }

    apply_physical_bounds_on_main_thread(&app, &window, bounds)
}

/// Disables/restores mouse interaction and visibility of `top-pill` during fullscreen transitions
/// without stealing focus from foreground apps.
pub fn set_top_pill_fullscreen_hidden(app: &AppHandle, hidden: bool) -> Result<(), String> {
    let window = app
        .get_webview_window("top-pill")
        .ok_or_else(|| String::from("top-pill window is not registered"))?;

    let generation = app
        .try_state::<TopPillLayoutState>()
        .map(|s| s.hide_generation.fetch_add(1, Ordering::SeqCst) + 1)
        .unwrap_or(0);

    let app_handle = app.clone();
    let win = window.clone();

    if hidden {
        app.run_on_main_thread(move || {
            if let Ok(raw_hwnd) = win.hwnd() {
                let hwnd = HWND(raw_hwnd.0);
                unsafe {
                    let current_ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
                    if let Some(state) = app_handle.try_state::<TopPillLayoutState>() {
                        if let Ok(mut base) = state.base_ex_style.lock() {
                            if base.is_none() {
                                *base = Some(current_ex);
                            }
                        }
                    }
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
        .map_err(|e| format!("failed to apply fullscreen click-through: {e}"))?;

        let delayed_app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(FULLSCREEN_HIDE_DELAY_MS)).await;
            let still_current = delayed_app
                .try_state::<TopPillLayoutState>()
                .map(|s| s.hide_generation.load(Ordering::SeqCst) == generation)
                .unwrap_or(false);
            if !still_current {
                return;
            }
            if let Some(win) = delayed_app.get_webview_window("top-pill") {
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
        let (logical_w, logical_h) = current_logical_size(app);
        let bounds = resolve_top_pill_bounds(app, &window, logical_w, logical_h).ok();

        app.run_on_main_thread(move || {
            if let Ok(raw_hwnd) = win.hwnd() {
                let hwnd = HWND(raw_hwnd.0);
                unsafe {
                    let restored_ex = app_handle
                        .try_state::<TopPillLayoutState>()
                        .and_then(|s| s.base_ex_style.lock().ok().and_then(|g| *g))
                        .unwrap_or_else(|| {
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
        .map_err(|e| format!("failed to restore top-pill after fullscreen: {e}"))?;
    }

    Ok(())
}

/// Centers `bottom-dock` along the bottom edge of the primary monitor (Phase 2 implementation).
pub fn position_bottom_dock(app: &AppHandle) -> Result<(), String> {
    let _window = app
        .get_webview_window("bottom-dock")
        .ok_or_else(|| String::from("bottom-dock window is not registered"))?;
    Ok(())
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
    fn sanitize_logical_size_clamps_and_handles_non_finite_values() {
        assert_eq!(sanitize_top_pill_logical_size(f64::NAN, 80.0), (240.0, 50.0));
        assert_eq!(sanitize_top_pill_logical_size(50.0, 10.0), (140.0, 36.0));
        assert_eq!(sanitize_top_pill_logical_size(1200.0, 900.0), (720.0, 420.0));
        assert_eq!(sanitize_top_pill_logical_size(348.4, 196.2), (348.4, 196.2));
    }
}
