use std::mem::size_of;
use std::sync::Mutex;
use std::time::{Duration, Instant};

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
    IsIconic, IsWindow, IsWindowVisible, IsZoomed, GWL_EXSTYLE, GWL_STYLE, WS_CAPTION, WS_DLGFRAME,
    WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_THICKFRAME,
};

use crate::models::{FullscreenEvent, FullscreenMode};
use crate::os::{hooks, window_pos};

pub const FULLSCREEN_CHANGED_EVENT: &str = "fullscreen-changed";
const FULLSCREEN_POLL_INTERVAL_MS: u64 = 350;
const FULLSCREEN_EXIT_HYSTERESIS_MS: u64 = 300;
const MONITORINFOF_PRIMARY: u32 = 0x1;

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

pub fn is_normal_or_maximized_window_style(style: u32, _is_zoomed: bool) -> bool {
    let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0 || (style & WS_DLGFRAME.0) != 0;
    let has_thickframe = (style & WS_THICKFRAME.0) != 0;
    // Allow frameless WS_POPUP (including WS_POPUP | WS_MAXIMIZE) when monitor bounds match without overhang.
    has_caption || has_thickframe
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
    if covers_monitor_bounds(dwm_rect, monitor_rect)
        && covers_monitor_bounds(win_rect, monitor_rect)
    {
        FullscreenMode::BorderlessOrVideo
    } else {
        FullscreenMode::None
    }
}

pub fn matches_target_monitor(
    window_monitor: RectBounds,
    target_monitor: Option<RectBounds>,
    is_primary: bool,
) -> bool {
    match target_monitor {
        Some(target) => window_monitor == target,
        None => is_primary,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn classify_fullscreen_mode_for_monitor(
    quns_d3d_exclusive: bool,
    style: u32,
    is_zoomed: bool,
    win_rect: RectBounds,
    dwm_rect: RectBounds,
    monitor_rect: RectBounds,
    work_rect: RectBounds,
    is_target_monitor: bool,
) -> FullscreenMode {
    // Only fullscreen windows on the active target monitor hide LimzShell overlays.
    if !is_target_monitor {
        return FullscreenMode::None;
    }
    classify_fullscreen_mode(
        quns_d3d_exclusive,
        style,
        is_zoomed,
        win_rect,
        dwm_rect,
        monitor_rect,
        work_rect,
    )
}

#[derive(Debug, Clone)]
pub struct FullscreenHysteresis {
    active_mode: FullscreenMode,
    exit_started_at: Option<Instant>,
    exit_delay_ms: u64,
}

impl FullscreenHysteresis {
    pub fn new(exit_delay_ms: u64) -> Self {
        Self {
            active_mode: FullscreenMode::None,
            exit_started_at: None,
            exit_delay_ms,
        }
    }

    pub fn step(&mut self, now: Instant, raw_mode: FullscreenMode) -> FullscreenMode {
        if raw_mode != FullscreenMode::None {
            self.exit_started_at = None;
            self.active_mode = raw_mode;
            return raw_mode;
        }
        if self.active_mode == FullscreenMode::None {
            return FullscreenMode::None;
        }
        let started = *self.exit_started_at.get_or_insert(now);
        if now.saturating_duration_since(started).as_millis() >= self.exit_delay_ms as u128 {
            self.exit_started_at = None;
            self.active_mode = FullscreenMode::None;
        }
        self.active_mode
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
    is_primary: bool,
    quns_val: Option<i32>,
    evaluated_hwnd: Option<isize>,
}

fn empty_detection() -> FullscreenDetection {
    FullscreenDetection {
        event: FullscreenEvent::default(),
        pid: 0,
        is_zoomed: false,
        style: 0,
        ex_style: 0,
        win_rect: None,
        dwm_rect: None,
        monitor_rect: None,
        work_rect: None,
        is_primary: false,
        quns_val: None,
        evaluated_hwnd: None,
    }
}

fn detect_fullscreen_for_hwnd(
    hwnd: HWND,
    target_monitor: Option<RectBounds>,
) -> FullscreenDetection {
    if hwnd.0.is_null() || !unsafe { IsWindow(hwnd).as_bool() } {
        return empty_detection();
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
        is_primary: false,
        quns_val,
        evaluated_hwnd: foreground_hwnd,
    };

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

    let is_tool_only = (ex_style & WS_EX_TOOLWINDOW.0) != 0 && (ex_style & WS_EX_APPWINDOW.0) == 0;
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut monitor_info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let has_monitor = unsafe { GetMonitorInfoW(monitor, &mut monitor_info).as_bool() };
    let is_primary = has_monitor && (monitor_info.dwFlags & MONITORINFOF_PRIMARY) != 0;
    let monitor_rect: Option<RectBounds> = has_monitor.then_some(monitor_info.rcMonitor.into());
    let work_rect = has_monitor.then_some(monitor_info.rcWork.into());
    let is_target_monitor = monitor_rect
        .map(|rect| matches_target_monitor(rect, target_monitor, is_primary))
        .unwrap_or(false);

    // Only exclusive Direct3D fullscreen (`QUNS_RUNNING_D3D_FULL_SCREEN`) on the active target monitor bypasses hooks.
    // Never treat `QUNS_BUSY` as fullscreen: Win11 reports it whenever the native taskbar is hidden.
    let quns_raw = unsafe { SHQueryUserNotificationState() }.ok();
    let quns_val = quns_raw.map(|q| q.0);
    if quns_raw == Some(QUNS_RUNNING_D3D_FULL_SCREEN) {
        let mode = if has_monitor {
            classify_fullscreen_mode_for_monitor(
                true,
                style,
                is_zoomed,
                win_rect,
                dwm_rect,
                monitor_info.rcMonitor.into(),
                monitor_info.rcWork.into(),
                is_target_monitor,
            )
        } else {
            FullscreenMode::None
        };
        let is_fs = mode != FullscreenMode::None;
        return FullscreenDetection {
            event: FullscreenEvent {
                is_fullscreen: is_fs,
                mode,
                reason: is_fs.then(|| String::from("QUNS_RUNNING_D3D_FULL_SCREEN")),
                foreground_hwnd,
                bypass_hooks: mode == FullscreenMode::ExclusiveGame,
            },
            pid,
            is_zoomed,
            style,
            ex_style,
            win_rect: Some(win_rect),
            dwm_rect: Some(dwm_rect),
            monitor_rect,
            work_rect,
            is_primary,
            quns_val,
            evaluated_hwnd: foreground_hwnd,
        };
    }

    if is_tool_only {
        return detail_false(quns_val);
    }

    let mode = if has_monitor {
        classify_fullscreen_mode_for_monitor(
            false,
            style,
            is_zoomed,
            win_rect,
            dwm_rect,
            monitor_info.rcMonitor.into(),
            monitor_info.rcWork.into(),
            is_target_monitor,
        )
    } else {
        FullscreenMode::None
    };
    let is_rect_fullscreen = mode != FullscreenMode::None;

    FullscreenDetection {
        event: FullscreenEvent {
            is_fullscreen: is_rect_fullscreen,
            mode,
            reason: is_rect_fullscreen.then(|| String::from("FOREGROUND_MONITOR_RECT")),
            foreground_hwnd,
            bypass_hooks: mode == FullscreenMode::ExclusiveGame,
        },
        pid,
        is_zoomed,
        style,
        ex_style,
        win_rect: Some(win_rect),
        dwm_rect: Some(dwm_rect),
        monitor_rect,
        work_rect,
        is_primary,
        quns_val,
        evaluated_hwnd: foreground_hwnd,
    }
}

fn detect_fullscreen_detail(
    last_fullscreen_hwnd: Option<isize>,
    target_monitor: Option<RectBounds>,
) -> FullscreenDetection {
    let fg = unsafe { GetForegroundWindow() };
    if !fg.0.is_null() && unsafe { IsWindow(fg).as_bool() } {
        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(fg, Some(&mut pid));
        }
        // Keep the last target-monitor fullscreen window active while our own overlay briefly holds focus.
        if pid == std::process::id() {
            if let Some(prev_raw) = last_fullscreen_hwnd {
                let prev = HWND(prev_raw as *mut std::ffi::c_void);
                let prev_det = detect_fullscreen_for_hwnd(prev, target_monitor);
                if prev_det.event.is_fullscreen {
                    return prev_det;
                }
            }
            return empty_detection();
        }
        return detect_fullscreen_for_hwnd(fg, target_monitor);
    }
    empty_detection()
}

/// Inspects `SHQueryUserNotificationState`, window zoom/style flags, and primary monitor bounds.
pub fn detect_fullscreen_state() -> FullscreenEvent {
    detect_fullscreen_detail(None, None).event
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
        let mut last_emitted_event = FullscreenEvent::default();
        let mut last_fullscreen_hwnd: Option<isize> = None;
        let mut hysteresis = FullscreenHysteresis::new(FULLSCREEN_EXIT_HYSTERESIS_MS);

        loop {
            let target_monitor = window_pos::current_target_monitor_rect(&app_handle);
            let detected = detect_fullscreen_detail(last_fullscreen_hwnd, target_monitor);
            if detected.event.is_fullscreen {
                last_fullscreen_hwnd = detected.evaluated_hwnd;
            }
            let effective_mode = hysteresis.step(Instant::now(), detected.event.mode);
            let event = if effective_mode == detected.event.mode {
                if effective_mode == FullscreenMode::None {
                    last_fullscreen_hwnd = None;
                }
                detected.event
            } else {
                last_emitted_event.clone()
            };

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
                last_emitted_event = event.clone();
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
                    "[FULLSCREEN] mode={:?} exe={} primary={} zoomed={} style=0x{:X} ex_style=0x{:X} rect={:?} dwm={:?} rcMonitor={:?} rcWork={:?} quns={} reason={:?}",
                    event.mode,
                    exe_name,
                    detected.is_primary,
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
                // Only bypass custom keyboard hooks for exclusive D3D fullscreen; borderless games keep Alt+Tab/Win alive.
                hooks::set_fullscreen_bypass(
                    Some(&app_handle),
                    event.mode == FullscreenMode::ExclusiveGame,
                );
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
    fn normal_or_maximized_styles_reject_framed_windows_and_allow_borderless_popup() {
        assert!(is_normal_or_maximized_window_style(
            WS_CAPTION.0 | WS_THICKFRAME.0,
            true
        ));
        assert!(is_normal_or_maximized_window_style(WS_CAPTION.0, false));
        assert!(is_normal_or_maximized_window_style(WS_THICKFRAME.0, true));
        assert!(is_normal_or_maximized_window_style(WS_THICKFRAME.0, false));
        // Borderless WS_POPUP games/videos (including WS_POPUP | WS_MAXIMIZE) pass style check; overhang/rect still guard normal windows.
        assert!(!is_normal_or_maximized_window_style(0x9400_0000, false));
        assert!(!is_normal_or_maximized_window_style(0x9500_0000, true));
        assert!(!is_normal_or_maximized_window_style(0x1500_0000, true));
    }

    #[test]
    fn classify_fullscreen_mode_matches_magic_chess_popup_maximize_and_multi_monitor() {
        let primary = RectBounds {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let secondary = RectBounds {
            left: 1920,
            top: 0,
            right: 3840,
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

        // Real target diagnostic fixture: MagicChessGoGo.exe (style=0x94000000, zoomed=false, quns=2, primary).
        assert_eq!(
            classify_fullscreen_mode_for_monitor(
                false,
                0x9400_0000,
                false,
                primary,
                primary,
                primary,
                primary,
                true,
            ),
            FullscreenMode::BorderlessOrVideo
        );
        // Borderless WS_POPUP | WS_MAXIMIZE covering primary rcMonitor.
        assert_eq!(
            classify_fullscreen_mode_for_monitor(
                false,
                0x9500_0000,
                true,
                primary,
                primary,
                primary,
                primary,
                true,
            ),
            FullscreenMode::BorderlessOrVideo
        );
        // Fullscreen video/game on secondary monitor (primary=false) must never hide primary overlays.
        assert_eq!(
            classify_fullscreen_mode_for_monitor(
                false,
                0x9400_0000,
                false,
                secondary,
                secondary,
                secondary,
                secondary,
                false,
            ),
            FullscreenMode::None
        );
        // When secondary monitor IS the active target monitor, fullscreen on secondary hides overlays
        // while fullscreen on non-target primary does not.
        assert!(matches_target_monitor(secondary, Some(secondary), false));
        assert!(!matches_target_monitor(primary, Some(secondary), true));
        assert!(matches_target_monitor(primary, None, true));
        assert!(!matches_target_monitor(secondary, None, false));
        assert_eq!(
            classify_fullscreen_mode_for_monitor(
                false,
                0x9400_0000,
                false,
                secondary,
                secondary,
                secondary,
                secondary,
                matches_target_monitor(secondary, Some(secondary), false),
            ),
            FullscreenMode::BorderlessOrVideo
        );
        assert_eq!(
            classify_fullscreen_mode_for_monitor(
                false,
                0x9400_0000,
                false,
                primary,
                primary,
                primary,
                primary,
                matches_target_monitor(primary, Some(secondary), true),
            ),
            FullscreenMode::None
        );
        assert_eq!(
            classify_fullscreen_mode_for_monitor(
                true,
                0x9400_0000,
                false,
                secondary,
                secondary,
                secondary,
                secondary,
                false,
            ),
            FullscreenMode::None
        );
        // Normal maximized Chrome/IDE with WS_CAPTION|WS_THICKFRAME, overhang, or rcWork bounds -> None.
        assert_eq!(
            classify_fullscreen_mode_for_monitor(
                false,
                0x15C7_0000,
                true,
                overhang,
                primary,
                primary,
                primary,
                true,
            ),
            FullscreenMode::None
        );
        assert_eq!(
            classify_fullscreen_mode_for_monitor(
                false,
                0x15C7_0000,
                true,
                work,
                work,
                primary,
                work,
                true,
            ),
            FullscreenMode::None
        );
        assert_eq!(
            classify_fullscreen_mode_for_monitor(
                false,
                0x1404_0000,
                false,
                primary,
                primary,
                primary,
                work,
                true,
            ),
            FullscreenMode::None
        );
        // Browser F11 / HTML5 fullscreen and Exclusive D3D on primary monitor.
        assert_eq!(
            classify_fullscreen_mode_for_monitor(
                false,
                0x1400_0000,
                false,
                primary,
                primary,
                primary,
                primary,
                true,
            ),
            FullscreenMode::BorderlessOrVideo
        );
        assert_eq!(
            classify_fullscreen_mode_for_monitor(
                true,
                0x15C7_0000,
                true,
                overhang,
                primary,
                primary,
                work,
                true,
            ),
            FullscreenMode::ExclusiveGame
        );
    }

    #[test]
    fn fullscreen_hysteresis_enters_immediately_and_debounces_brief_exit_flicker() {
        let mut h = FullscreenHysteresis::new(300);
        let t0 = Instant::now();
        assert_eq!(
            h.step(t0, FullscreenMode::BorderlessOrVideo),
            FullscreenMode::BorderlessOrVideo
        );
        // Brief None dip holds BorderlessOrVideo until exit delay elapses.
        assert_eq!(
            h.step(t0 + Duration::from_millis(50), FullscreenMode::None),
            FullscreenMode::BorderlessOrVideo
        );
        assert_eq!(
            h.step(
                t0 + Duration::from_millis(200),
                FullscreenMode::BorderlessOrVideo
            ),
            FullscreenMode::BorderlessOrVideo
        );
        // Sustained None past 300ms exits cleanly.
        assert_eq!(
            h.step(t0 + Duration::from_millis(250), FullscreenMode::None),
            FullscreenMode::BorderlessOrVideo
        );
        assert_eq!(
            h.step(t0 + Duration::from_millis(560), FullscreenMode::None),
            FullscreenMode::None
        );
    }
}
