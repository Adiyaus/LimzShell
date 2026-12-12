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
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_THICKFRAME,
};

use crate::models::FullscreenEvent;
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
    let has_caption_bits = (style & WS_CAPTION.0) != 0;
    let has_thickframe = (style & WS_THICKFRAME.0) != 0;
    // Maximized windows (even frameless browsers) and windows retaining caption/thickframe are not fullscreen.
    is_zoomed || has_caption_bits || has_thickframe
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
    if win_rect.right <= win_rect.left
        || win_rect.bottom <= win_rect.top
        || monitor_rect.right <= monitor_rect.left
        || monitor_rect.bottom <= monitor_rect.top
    {
        return false;
    }
    win_rect.left <= monitor_rect.left
        && win_rect.top <= monitor_rect.top
        && win_rect.right >= monitor_rect.right
        && win_rect.bottom >= monitor_rect.bottom
}

fn foreground_window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn extended_or_window_rect(hwnd: HWND) -> Option<RectBounds> {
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
        return Some(rect.into());
    }
    unsafe { GetWindowRect(hwnd, &mut rect) }
        .ok()
        .map(|_| rect.into())
}

fn not_fullscreen(foreground_hwnd: Option<isize>) -> FullscreenEvent {
    FullscreenEvent {
        is_fullscreen: false,
        reason: None,
        foreground_hwnd,
        bypass_hooks: false,
    }
}

struct FullscreenDetection {
    event: FullscreenEvent,
    is_zoomed: bool,
    style: u32,
    quns_val: Option<i32>,
}

fn detect_fullscreen_detail() -> FullscreenDetection {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() || !unsafe { IsWindow(hwnd).as_bool() } {
        return FullscreenDetection {
            event: FullscreenEvent::default(),
            is_zoomed: false,
            style: 0,
            quns_val: None,
        };
    }
    let foreground_hwnd = Some(hwnd.0 as isize);
    let is_zoomed = unsafe { IsZoomed(hwnd).as_bool() };
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) as u32 };

    let detail_false = |quns_val: Option<i32>| FullscreenDetection {
        event: not_fullscreen(foreground_hwnd),
        is_zoomed,
        style,
        quns_val,
    };

    // Rule 1: Ignore LimzShell's own windows and Windows desktop/taskbar shell classes.
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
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

    let Some(rect) = extended_or_window_rect(hwnd) else {
        return detail_false(None);
    };
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return detail_false(None);
    }

    // Only exclusive Direct3D fullscreen (`QUNS_RUNNING_D3D_FULL_SCREEN`) bypasses style/zoom checks.
    // Never treat `QUNS_BUSY` as fullscreen: Win11 reports `QUNS_BUSY` for maximized frameless browsers when taskbar is hidden.
    let quns_raw = unsafe { SHQueryUserNotificationState() }.ok();
    let quns_val = quns_raw.map(|q| q.0);
    if quns_raw == Some(QUNS_RUNNING_D3D_FULL_SCREEN) {
        return FullscreenDetection {
            event: FullscreenEvent {
                is_fullscreen: true,
                reason: Some(String::from("QUNS_RUNNING_D3D_FULL_SCREEN")),
                foreground_hwnd,
                bypass_hooks: true,
            },
            is_zoomed,
            style,
            quns_val,
        };
    }

    let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 };
    let is_tool_only = (ex_style & WS_EX_TOOLWINDOW.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0;
    if is_tool_only {
        return detail_false(quns_val);
    }

    // Rule 2: Maximized (`SW_SHOWMAXIMIZED`) desktop windows are never fullscreen.
    if is_zoomed {
        return detail_false(quns_val);
    }

    // Rule 3: Borderless fullscreen requires `!is_zoomed`, full monitor coverage, and no normal frame bits.
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut monitor_info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let has_monitor = unsafe { GetMonitorInfoW(monitor, &mut monitor_info).as_bool() };

    let is_rect_fullscreen = if has_monitor {
        let is_normal_or_maximized = is_normal_or_maximized_window_style(style, is_zoomed);
        is_window_fullscreen_rect(
            rect,
            monitor_info.rcMonitor.into(),
            monitor_info.rcWork.into(),
            is_normal_or_maximized,
        )
    } else {
        false
    };

    FullscreenDetection {
        event: FullscreenEvent {
            is_fullscreen: is_rect_fullscreen,
            reason: if is_rect_fullscreen {
                Some(String::from("FOREGROUND_MONITOR_RECT"))
            } else {
                None
            },
            foreground_hwnd,
            bypass_hooks: is_rect_fullscreen,
        },
        is_zoomed,
        style,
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

/// Starts a lightweight 350ms background watcher that emits `fullscreen-changed` only on state transitions.
pub fn start_fullscreen_watcher(app: &AppHandle) {
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut last_fullscreen: Option<bool> = None;

        loop {
            let detected = detect_fullscreen_detail();
            let event = detected.event;

            if let Some(state) = app_handle.try_state::<FullscreenSharedState>() {
                if let Ok(mut guard) = state.last_event.lock() {
                    *guard = event.clone();
                }
            }

            let changed = match last_fullscreen {
                Some(prev) => prev != event.is_fullscreen,
                None => event.is_fullscreen,
            };

            if changed {
                last_fullscreen = Some(event.is_fullscreen);
                #[cfg(debug_assertions)]
                {
                    let title = event
                        .foreground_hwnd
                        .map(|raw| {
                            crate::commands::system::read_window_title(HWND(raw as *mut _))
                        })
                        .filter(|t| !t.is_empty())
                        .unwrap_or_else(|| {
                            event
                                .reason
                                .clone()
                                .unwrap_or_else(|| String::from("none"))
                        });
                    let quns_val = detected.quns_val.unwrap_or_else(|| {
                        unsafe { SHQueryUserNotificationState() }
                            .map(|q| q.0)
                            .unwrap_or(-1)
                    });
                    eprintln!(
                        "[FULLSCREEN] State changed -> {} (title: {}, zoomed={}, style=0x{:X}, quns={})",
                        event.is_fullscreen, title, detected.is_zoomed, detected.style, quns_val
                    );
                }
                hooks::set_fullscreen_bypass(Some(&app_handle), event.is_fullscreen);
                let _ = window_pos::set_top_pill_fullscreen_hidden(&app_handle, event.is_fullscreen);
                let _ = window_pos::set_bottom_dock_fullscreen_hidden(&app_handle, event.is_fullscreen);
                let _ = app_handle.emit(FULLSCREEN_CHANGED_EVENT, &event);
            } else if last_fullscreen.is_none() {
                last_fullscreen = Some(false);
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
    }
}
