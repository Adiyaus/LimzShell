use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

use crate::models::FullscreenEvent;

/// Inspects `SHQueryUserNotificationState` and foreground window handle (expanded with `MONITORINFO` in Phase 1).
pub fn detect_fullscreen_state() -> FullscreenEvent {
    let foreground_hwnd = unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            None
        } else {
            Some(hwnd.0 as isize)
        }
    };

    let state = unsafe { SHQueryUserNotificationState() }.ok();
    let (is_fullscreen, reason) = match state {
        Some(s) if s == QUNS_RUNNING_D3D_FULL_SCREEN => {
            (true, Some(String::from("QUNS_RUNNING_D3D_FULL_SCREEN")))
        }
        Some(s) if s == QUNS_BUSY => (true, Some(String::from("QUNS_BUSY"))),
        _ => (false, None),
    };

    FullscreenEvent {
        is_fullscreen,
        reason,
        foreground_hwnd,
        bypass_hooks: is_fullscreen,
    }
}
