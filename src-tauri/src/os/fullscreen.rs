use std::mem::size_of;
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowThreadProcessId,
    IsIconic, IsWindow, IsWindowVisible, IsZoomed, GWL_EXSTYLE, GWL_STYLE, WS_CAPTION,
    WS_DLGFRAME, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_POPUP, WS_THICKFRAME,
};

use crate::models::{FullscreenEvent, FullscreenMode};
use crate::os::{hooks, window_pos};

pub const FULLSCREEN_CHANGED_EVENT: &str = "fullscreen-changed";
const FULLSCREEN_POLL_INTERVAL_MS: u64 = 350;

#[derive(Default)]
pub struct FullscreenSharedState {
    last_event: Mutex<FullscreenEvent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectBounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<RECT> for RectBounds {
    fn from(rect: RECT) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }
}

pub fn is_ignored_shell_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
    )
}

pub fn is_normal_or_maximized_window_style(style: u32, is_zoomed: bool) -> bool {
    let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0 || (style & WS_DLGFRAME.0) != 0;
    let has_thickframe = (style & WS_THICKFRAME.0) != 0;
    let is_popup = (style & WS_POPUP.0) != 0;
    // Windows retaining caption/dlgframe/thickframe are framed desktop windows.
    // Maximized WS_POPUP frameless windows are also excluded; browsers like tao/Chromium that strip
    // frame styles while leaving WS_MAXIMIZE set are allowed only when exact monitor bounds match without overhang.
    has_caption || has_thickframe || (is_zoomed && is_popup)
}

fn has_valid_bounds(rect: RectBounds) -> bool {
    rect.right > rect.left && rect.bottom > rect.top
}

fn covers_monitor_bounds(rect: RectBounds, monitor_rect: RectBounds) -> bool {
    has_valid_bounds(rect)
        && has_valid_bounds(monitor_rect)
        && rect.left <= monitor_rect.left
        && rect.top <= monitor_rect.top
        && rect.right >= monitor_rect.right
        && rect.bottom >= monitor_rect.bottom
}

/// Maximized framed windows overhang monitor bounds by invisible DWM resize borders (~7-9px on all 4 edges).
pub fn has_maximized_frame_overhang(win_rect: RectBounds, monitor_rect: RectBounds) -> bool {
    has_valid_bounds(win_rect)
        && has_valid_bounds(monitor_rect)
        && win_rect.left < monitor_rect.left - 1
        && win_rect.top < monitor_rect.top - 1
        && win_rect.right > monitor_rect.right + 1
        && win_rect.bottom > monitor_rect.bottom + 1
}

pub fn classify_fullscreen_mode(
    quns_d3d_exclusive: bool,
    style: u32,
    is_zoomed: bool,
    win_rect: RectBounds,
    dwm_rect: RectBounds,
    monitor_rect: RectBounds,
    work_rect: RectBounds,
) -> FullscreenMode {
    if quns_d3d_exclusive {
        return FullscreenMode::ExclusiveGame;
    }
    if is_normal_or_maximized_window_style(style, is_zoomed) {
        return FullscreenMode::None;
    }
    if has_maximized_frame_overhang(win_rect, monitor_rect) {
        return FullscreenMode::None;
    }
    let _ = work_rect;
    if covers_monitor_bounds(dwm_rect, monitor_rect) && covers_monitor_bounds(win_rect, monitor_rect) {
        FullscreenMode::BorderlessOrVideo
    } else {
        FullscreenMode::None
    }
}

pub fn is_window_fullscreen_rect(
    win_rect: RectBounds,
    monitor_rect: RectBounds,
    _work_rect: RectBounds,
    is_normal_or_maximized: bool,
) -> bool {
    if is_normal_or_maximized {
        return false;
    }
    covers_monitor_bounds(win_rect, monitor_rect)
}

fn foreground_window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn read_window_rect(hwnd: HWND) -> Option<RectBounds> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut rect) }
        .ok()
        .map(|_| rect.into())
}

fn read_extended_frame_rect(hwnd: HWND) -> Option<RectBounds> {
    let mut rect = RECT::default();
    let dwm_res = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut _,
            size_of::<RECT>() as u32,
        )
    };
    if dwm_res.is_ok() {
        Some(rect.into())
    } else {
        None
    }
}

fn not_fullscreen(foreground_hwnd: Option<isize>) -> FullscreenEvent {
    FullscreenEvent {
        is_fullscreen: false,
        mode: FullscreenMode::None,
        reason: None,
        foreground_hwnd,
        bypass_hooks: false,
    }
}

struct FullscreenDetection {
    event: FullscreenEvent,
    pid: u32,
    is_zoomed: bool,
    style: u32,
    ex_style: u32,
    win_rect: Option<RectBounds>,
    dwm_rect: Option<RectBounds>,
    monitor_rect: Option<RectBounds>,
    work_rect: Option<RectBounds>,
    quns_val: Option<i32>,
}

fn detect_fullscreen_detail() -> FullscreenDetection {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() || !unsafe { IsWindow(hwnd).as_bool() } {
        return FullscreenDetection {
            event: FullscreenEvent::default(),
            pid: 0,
            is_zoomed: false,
            style: 0,
            ex_style: 0,
            win_rect: None,
            dwm_rect: None,
            monitor_rect: None,
            work_rect: None,
            quns_val: None,
        };
    }
    let foreground_hwnd = Some(hwnd.0 as isize);
    let is_zoomed = unsafe { IsZoomed(hwnd).as_bool() };
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 };
    let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }

    let detail_false = |quns_val: Option<i32>| FullscreenDetection {
        event: not_fullscreen(foreground_hwnd),
        pid,
        is_zoomed,
        style,
        ex_style,
        win_rect: None,
        dwm_rect: None,
        monitor_rect: None,
        work_rect: None,
        quns_val,
    };

    // Rule 1: Ignore LimzShell's own windows and Windows desktop/taskbar shell classes.
    if pid == 0 || pid == std::process::id() {
        return detail_false(None);
    }

    let class_name = foreground_window_class(hwnd);
    if is_ignored_shell_class(&class_name) {
        return detail_false(None);
    }

    let is_visible_unminimized =
        unsafe { IsWindowVisible(hwnd).as_bool() && !IsIconic(hwnd).as_bool() };
    if !is_visible_unminimized {
        return detail_false(None);
    }

    let mut cloaked: u32 = 0;
    let _ = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            size_of::<u32>() as u32,
        )
    };
    if cloaked != 0 {
        return detail_false(None);
    }

    let Some(win_rect) = read_window_rect(hwnd) else {
        return detail_false(None);
    };
    let dwm_rect = read_extended_frame_rect(hwnd).unwrap_or(win_rect);
    if !has_valid_bounds(win_rect) || !has_valid_bounds(dwm_rect) {
        return detail_false(None);
    }

    // Only exclusive Direct3D fullscreen (`QUNS_RUNNING_D3D_FULL_SCREEN`) bypasses style/zoom checks.
    // Never treat `QUNS_BUSY` as fullscreen: Win11 reports `QUNS_BUSY` for maximized frameless browsers when taskbar is hidden.
    let quns_raw = unsafe { SHQueryUserNotificationState() }.ok();
    let quns_val = quns_raw.map(|q| q.0);
    if quns_raw == Some(QUNS_RUNNING_D3D_FULL_SCREEN) {
        let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
        let mut monitor_info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let has_monitor = unsafe { GetMonitorInfoW(monitor, &mut monitor_info).as_bool() };
        return FullscreenDetection {
            event: FullscreenEvent {
                is_fullscreen: true,
                mode: FullscreenMode::ExclusiveGame,
                reason: Some(String::from("QUNS_RUNNING_D3D_FULL_SCREEN")),
                foreground_hwnd,
                bypass_hooks: true,
            },
            pid,
            is_zoomed,
            style,
            ex_style,
            win_rect: Some(win_rect),
            dwm_rect: Some(dwm_rect),
            monitor_rect: has_monitor.then_some(monitor_info.rcMonitor.into()),
            work_rect: has_monitor.then_some(monitor_info.rcWork.into()),
            quns_val,
        };
    }

    let is_tool_only = (ex_style & WS_EX_TOOLWINDOW.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0;
    if is_tool_only {
        return detail_false(quns_val);
    }

    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut monitor_info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let has_monitor = unsafe { GetMonitorInfoW(monitor, &mut monitor_info).as_bool() };

    let monitor_rect = has_monitor.then_some(monitor_info.rcMonitor.into());
    let work_rect = has_monitor.then_some(monitor_info.rcWork.into());

    let mode = if has_monitor {
        classify_fullscreen_mode(
            false,
            style,
            is_zoomed,
            win_rect,
            dwm_rect,
            monitor_info.rcMonitor.into(),
            monitor_info.rcWork.into(),
        )
    } else {
        FullscreenMode::None
    };
    let is_rect_fullscreen = mode != FullscreenMode::None;

    FullscreenDetection {
        event: FullscreenEvent {
            is_fullscreen: is_rect_fullscreen,
            mode,
            reason: if is_rect_fullscreen {
                Some(String::from("FOREGROUND_MONITOR_RECT"))
            } else {
                None
            },
            foreground_hwnd,
            bypass_hooks: is_rect_fullscreen,
        },
        pid,
        is_zoomed,
        style,
        ex_style,
        win_rect: Some(win_rect),
        dwm_rect: Some(dwm_rect),
        monitor_rect,
        work_rect,
        quns_val,
    }
}

/// Inspects `SHQueryUserNotificationState`, window zoom/style flags, and monitor bounds.
pub fn detect_fullscreen_state() -> FullscreenEvent {
    detect_fullscreen_detail().event
}

/// Returns the latest detected fullscreen state so the frontend can sync on mount.
#[tauri::command]
pub fn get_fullscreen_state(app: AppHandle) -> FullscreenEvent {
    app.try_state::<FullscreenSharedState>()
        .and_then(|s| s.last_event.lock().ok().map(|g| g.clone()))
        .unwrap_or_else(detect_fullscreen_state)
}

/// Returns `true` when Smart Fullscreen Auto-Hide is currently hiding shell overlays.
pub fn is_fullscreen_active(app: &AppHandle) -> bool {
    app.try_state::<FullscreenSharedState>()
        .and_then(|s| s.last_event.lock().ok().map(|g| g.is_fullscreen))
        .unwrap_or(false)
}

/// Returns the active fullscreen mode (`None`, `BorderlessOrVideo`, or `ExclusiveGame`).
pub fn current_fullscreen_mode(app: &AppHandle) -> FullscreenMode {
    app.try_state::<FullscreenSharedState>()
        .and_then(|s| s.last_event.lock().ok().map(|g| g.mode))
        .unwrap_or(FullscreenMode::None)
}

/// Starts a lightweight 350ms background watcher that emits `fullscreen-changed` only on state transitions.
pub fn start_fullscreen_watcher(app: &AppHandle) {
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut last_state: Option<(bool, FullscreenMode)> = None;

        loop {
            let detected = detect_fullscreen_detail();
            let event = detected.event;

            if let Some(state) = app_handle.try_state::<FullscreenSharedState>() {
                if let Ok(mut guard) = state.last_event.lock() {
                    *guard = event.clone();
                }
            }

            let next_state = (event.is_fullscreen, event.mode);
            let changed = match last_state {
                Some(prev) => prev != next_state,
                None => event.is_fullscreen,
            };

            if changed {
                last_state = Some(next_state);
                let exe_name = crate::commands::system::resolve_process_exe_path(detected.pid)
                    .and_then(|p| {
                        std::path::Path::new(&p)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| String::from("unknown"));
                let quns_val = detected.quns_val.unwrap_or_else(|| {
                    unsafe { SHQueryUserNotificationState() }
                        .map(|q| q.0)
                        .unwrap_or(-1)
                });
                tracing::info!(
                    target: "limzshell::fullscreen",
                    "[FULLSCREEN] mode={:?} exe={} zoomed={} style=0x{:X} ex_style=0x{:X} rect={:?} dwm={:?} rcMonitor={:?} rcWork={:?} quns={} reason={:?}",
                    event.mode,
                    exe_name,
                    detected.is_zoomed,
                    detected.style,
                    detected.ex_style,
                    detected.win_rect,
                    detected.dwm_rect,
                    detected.monitor_rect,
                    detected.work_rect,
                    quns_val,
                    event.reason
                );
                crate::os::flyout_cloak::set_fullscreen_active(event.is_fullscreen);
                hooks::set_fullscreen_bypass(Some(&app_handle), event.is_fullscreen);
                let _ = window_pos::set_top_pill_fullscreen_mode(&app_handle, event.mode);
                let _ = window_pos::set_bottom_dock_fullscreen_mode(&app_handle, event.mode);
                let _ = app_handle.emit(FULLSCREEN_CHANGED_EVENT, &event);
            } else if last_state.is_none() {
                last_state = Some((false, FullscreenMode::None));
            }

            tokio::time::sleep(Duration::from_millis(FULLSCREEN_POLL_INTERVAL_MS)).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_ignored_shell_class_filters_desktop_and_taskbar_classes() {
        assert!(is_ignored_shell_class("Progman"));
        assert!(is_ignored_shell_class("WorkerW"));
        assert!(is_ignored_shell_class("Shell_TrayWnd"));
        assert!(is_ignored_shell_class("Shell_SecondaryTrayWnd"));
        assert!(!is_ignored_shell_class("Chrome_WidgetWin_1"));
    }

    #[test]
    fn is_window_fullscreen_rect_distinguishes_maximized_from_fullscreen() {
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

        assert!(!is_window_fullscreen_rect(
            RectBounds {
                left: 100,
                top: 80,
                right: 1400,
                bottom: 900,
            },
            mon,
            work,
            false
        ));

        assert!(!is_window_fullscreen_rect(work, mon, work, true));
        assert!(!is_window_fullscreen_rect(mon, mon, mon, true));
        assert!(is_window_fullscreen_rect(mon, mon, work, false));

        let sec = RectBounds {
            left: -2560,
            top: 0,
            right: 0,
            bottom: 1440,
        };
        assert!(is_window_fullscreen_rect(sec, sec, sec, false));

        let empty = RectBounds {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        assert!(!is_window_fullscreen_rect(empty, mon, work, false));
    }

    #[test]
    fn normal_or_maximized_styles_reject_false_positive_fullscreen() {
        // Standard maximized window (WS_CAPTION | WS_THICKFRAME, IsZoomed)
        assert!(is_normal_or_maximized_window_style(
            WS_CAPTION.0 | WS_THICKFRAME.0,
            true
        ));
        // Maximized custom-frameless browser (no WS_CAPTION, no WS_THICKFRAME, IsZoomed)
        assert!(is_normal_or_maximized_window_style(0x9400_0000, true));
        // Window with WS_CAPTION only (e.g. non-resizable or snapped to full monitor)
        assert!(is_normal_or_maximized_window_style(WS_CAPTION.0, false));
        // Custom-chrome maximized window with WS_THICKFRAME without WS_CAPTION
        assert!(is_normal_or_maximized_window_style(WS_THICKFRAME.0, true));
        // Non-maximized window retaining WS_THICKFRAME is still framed, not fullscreen
        assert!(is_normal_or_maximized_window_style(WS_THICKFRAME.0, false));
        // True borderless fullscreen (video / F11 / borderless game): no WS_CAPTION, no WS_THICKFRAME, not zoomed
        assert!(!is_normal_or_maximized_window_style(0x9400_0000, false));
        // Browser/Tauri (e.g. Zephium/tao/Chromium) entering fullscreen while maximized keeps WS_MAXIMIZE without WS_POPUP or frame bits
        assert!(!is_normal_or_maximized_window_style(0x1500_0000, true));
    }

    #[test]
    fn classify_fullscreen_mode_distinguishes_maximized_html5_f11_and_d3d() {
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
        let overhang = RectBounds {
            left: -8,
            top: -8,
            right: 1928,
            bottom: 1088,
        };

        // 1) Normal maximized Chromium/Edge/Zephium with taskbar hidden (dwm_rect == mon, overhang win_rect, WS_CAPTION|WS_THICKFRAME) -> None
        assert_eq!(
            classify_fullscreen_mode(false, 0x15C7_0000, true, overhang, mon, mon, mon),
            FullscreenMode::None
        );
        // 2) Maximized WS_POPUP custom-frameless browser -> None (QUNS_BUSY must never bypass hooks)
        assert_eq!(
            classify_fullscreen_mode(false, 0x9500_0000, true, mon, mon, mon, mon),
            FullscreenMode::None
        );
        // 3) Normal unzoomed window with WS_THICKFRAME covering monitor -> None
        assert_eq!(
            classify_fullscreen_mode(false, 0x1404_0000, false, mon, mon, mon, work),
            FullscreenMode::None
        );
        // 4) Chrome/Edge F11 / YouTube HTML5 fullscreen (unzoomed, no WS_CAPTION/WS_THICKFRAME, exact monitor rect) -> BorderlessOrVideo
        assert_eq!(
            classify_fullscreen_mode(false, 0x1400_0000, false, mon, mon, mon, mon),
            FullscreenMode::BorderlessOrVideo
        );
        // 5) Zephium/tao/Chromium entering HTML5/F11 fullscreen from maximized (WS_MAXIMIZE retained, !WS_POPUP, frame stripped, exact monitor rect) -> BorderlessOrVideo
        assert_eq!(
            classify_fullscreen_mode(false, 0x1500_0000, true, mon, mon, mon, mon),
            FullscreenMode::BorderlessOrVideo
        );
        // 6) Exclusive D3D game (QUNS_RUNNING_D3D_FULL_SCREEN) -> ExclusiveGame
        assert_eq!(
            classify_fullscreen_mode(true, 0x15C7_0000, true, overhang, mon, mon, work),
            FullscreenMode::ExclusiveGame
        );
    }
}
