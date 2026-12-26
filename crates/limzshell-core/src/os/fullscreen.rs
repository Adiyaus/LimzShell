use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Shell::{SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetClassNameW, GetForegroundWindow, GetMessageW, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
    KillTimer, PostThreadMessageW, SetTimer, TranslateMessage, CHILDID_SELF,
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_SYSTEM_FOREGROUND, GWL_EXSTYLE, GWL_STYLE, MSG,
    OBJID_WINDOW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WM_QUIT, WM_TIMER,
    WS_CAPTION, WS_DLGFRAME, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_THICKFRAME,
};

use crate::events::{ShellEvent, ShellEventSink};
use crate::models::{FullscreenEvent, FullscreenMode};
pub use crate::os::flyout_cloak::RectBounds;

pub const FULLSCREEN_EXIT_HYSTERESIS_MS: u64 = 300;
const MONITORINFOF_PRIMARY: u32 = 0x1;
const WM_APP_FULLSCREEN_CHECK: u32 = WM_APP + 40;
const TIMER_FULLSCREEN_FALLBACK_ID: usize = 1;
const FULLSCREEN_FALLBACK_MS: u32 = 1200;

static WATCHER_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static WATCHER_RUNNING: AtomicBool = AtomicBool::new(false);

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

pub struct FullscreenDetection {
    pub event: FullscreenEvent,
    pub pid: u32,
    pub is_zoomed: bool,
    pub style: u32,
    pub ex_style: u32,
    pub win_rect: Option<RectBounds>,
    pub dwm_rect: Option<RectBounds>,
    pub monitor_rect: Option<RectBounds>,
    pub work_rect: Option<RectBounds>,
    pub is_primary: bool,
    pub quns_val: Option<i32>,
    pub evaluated_hwnd: Option<isize>,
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

pub fn detect_fullscreen_for_hwnd(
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

pub fn detect_fullscreen_detail(
    last_fullscreen_hwnd: Option<isize>,
    target_monitor: Option<RectBounds>,
) -> FullscreenDetection {
    let fg = unsafe { GetForegroundWindow() };
    if !fg.0.is_null() && unsafe { IsWindow(fg).as_bool() } {
        let mut pid: u32 = 0;
        unsafe {
            GetWindowThreadProcessId(fg, Some(&mut pid));
        }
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

pub fn detect_fullscreen_state() -> FullscreenEvent {
    detect_fullscreen_detail(None, None).event
}

unsafe extern "system" fn fullscreen_win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 || hwnd.0.is_null() {
        return;
    }
    if event == EVENT_OBJECT_LOCATIONCHANGE && hwnd != GetForegroundWindow() {
        return;
    }
    let tid = WATCHER_THREAD_ID.load(Ordering::Acquire);
    if tid != 0 {
        let _ = PostThreadMessageW(tid, WM_APP_FULLSCREEN_CHECK, WPARAM(0), LPARAM(0));
    }
}

/// Starts an event-driven WinEvent foreground watcher emitting `ShellEvent::FullscreenChanged`.
pub fn start_fullscreen_watcher(
    sink: Arc<dyn ShellEventSink>,
    target_monitor_provider: Arc<dyn Fn() -> Option<RectBounds> + Send + Sync>,
) {
    if WATCHER_RUNNING.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-fullscreen-watch"))
        .spawn(move || unsafe {
            let tid = GetCurrentThreadId();
            WATCHER_THREAD_ID.store(tid, Ordering::Release);

            let fg_hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(fullscreen_win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            let loc_hook = SetWinEventHook(
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                None,
                Some(fullscreen_win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );

            let timer_id = SetTimer(
                HWND::default(),
                TIMER_FULLSCREEN_FALLBACK_ID,
                FULLSCREEN_FALLBACK_MS,
                None,
            );

            let mut last_state: Option<(bool, FullscreenMode)> = None;
            let mut last_emitted = FullscreenEvent::default();
            let mut last_fs_hwnd: Option<isize> = None;
            let mut hysteresis = FullscreenHysteresis::new(FULLSCREEN_EXIT_HYSTERESIS_MS);
            let mut last_check = Instant::now() - Duration::from_secs(1);

            let mut evaluate = |force: bool| {
                let now = Instant::now();
                if !force && now.saturating_duration_since(last_check).as_millis() < 60 {
                    return;
                }
                last_check = now;
                let target_mon = target_monitor_provider();
                let detected = detect_fullscreen_detail(last_fs_hwnd, target_mon);
                if detected.event.is_fullscreen {
                    last_fs_hwnd = detected.evaluated_hwnd;
                }
                let effective_mode = hysteresis.step(now, detected.event.mode);
                let event = if effective_mode == detected.event.mode {
                    if effective_mode == FullscreenMode::None {
                        last_fs_hwnd = None;
                    }
                    detected.event
                } else {
                    last_emitted.clone()
                };

                let next_state = (event.is_fullscreen, event.mode);
                let changed = match last_state {
                    Some(prev) => prev != next_state,
                    None => event.is_fullscreen,
                };
                if changed {
                    last_state = Some(next_state);
                    last_emitted = event.clone();
                    crate::os::flyout_cloak::set_fullscreen_active(event.is_fullscreen);
                    sink.emit(ShellEvent::FullscreenChanged(event));
                } else if last_state.is_none() {
                    last_state = Some((false, FullscreenMode::None));
                }
            };

            evaluate(true);

            let mut msg = MSG::default();
            loop {
                let ret = GetMessageW(&mut msg, HWND::default(), 0, 0);
                if ret.0 <= 0 {
                    break;
                }
                if msg.message == WM_APP_FULLSCREEN_CHECK || msg.message == WM_TIMER {
                    evaluate(msg.message == WM_TIMER);
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if timer_id != 0 {
                let _ = KillTimer(HWND::default(), timer_id);
            }
            if !fg_hook.is_invalid() {
                let _ = UnhookWinEvent(fg_hook);
            }
            if !loc_hook.is_invalid() {
                let _ = UnhookWinEvent(loc_hook);
            }
            WATCHER_THREAD_ID.store(0, Ordering::Release);
            WATCHER_RUNNING.store(false, Ordering::Release);
        });
}

/// Stops the `limzshell-core` fullscreen watcher thread cleanly.
pub fn stop_fullscreen_watcher() {
    let tid = WATCHER_THREAD_ID.swap(0, Ordering::AcqRel);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
    WATCHER_RUNNING.store(false, Ordering::Release);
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
    fn classify_fullscreen_mode_respects_target_monitor_and_overhang() {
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
        let overhang = RectBounds {
            left: -8,
            top: -8,
            right: 1928,
            bottom: 1088,
        };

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
                true,
                0x9400_0000,
                false,
                primary,
                primary,
                primary,
                primary,
                true,
            ),
            FullscreenMode::ExclusiveGame
        );
    }

    #[test]
    fn fullscreen_hysteresis_holds_mode_until_exit_delay_elapses() {
        let t0 = Instant::now();
        let mut h = FullscreenHysteresis::new(300);
        assert_eq!(
            h.step(t0, FullscreenMode::BorderlessOrVideo),
            FullscreenMode::BorderlessOrVideo
        );
        assert_eq!(
            h.step(t0 + Duration::from_millis(120), FullscreenMode::None),
            FullscreenMode::BorderlessOrVideo
        );
        assert_eq!(
            h.step(t0 + Duration::from_millis(450), FullscreenMode::None),
            FullscreenMode::None
        );
    }
}
