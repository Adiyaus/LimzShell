mod host;
mod monitor;
mod state;
mod sync;
#[cfg(test)]
mod tests;
mod wnd_proc;

pub use host::BottomDockHost;
pub(crate) use monitor::{
    enumerate_monitors, query_nominal_frame_dt_secs, query_reduced_motion,
    resolve_target_monitor_rect_and_scale,
};

use std::time::Duration;

use windows::core::{w, PCWSTR};
use windows::Win32::UI::WindowsAndMessaging::WM_APP;

pub(super) const DOCK_CLASS_NAME: PCWSTR = w!("LimzShellNativeBottomDock");
pub(super) const DOCK_WINDOW_TITLE: PCWSTR = w!("LimzShell Native Bottom Dock");

pub(super) const TIMER_PREVIEW_OPEN_ID: usize = 102;
pub(super) const TIMER_PREVIEW_CLOSE_ID: usize = 103;
pub(super) const TIMER_MIXER_POLL_ID: usize = 104;
pub(super) const TIMER_IDLE_HIDE_ID: usize = 105;
pub(super) const TIMER_IDLE_POLL_ID: usize = 106;
pub(super) const TIMER_TOOLTIP_DWELL_ID: usize = 107;
pub(super) const MIXER_POLL_INTERVAL_MS: u32 = 1500;
pub(super) const IDLE_POLL_INTERVAL_MS: u32 = 120;
pub(super) const WM_MOUSELEAVE: u32 = 0x02A3;
pub(super) const WM_DISPLAYCHANGE: u32 = 0x007E;
pub(super) const WM_APP_DOCK_CLICK_OUTSIDE: u32 = WM_APP + 3;

pub(super) const SLIDER_DISPATCH_MIN_INTERVAL: Duration = Duration::from_millis(24);

pub(super) const PIN_DRAG_THRESHOLD_DIP: f32 = 6.0;
pub(super) const MENU_CMD_MOVE_LEFT: usize = 1001;
pub(super) const MENU_CMD_MOVE_RIGHT: usize = 1002;
pub(super) const MENU_CMD_TOGGLE_PIN: usize = 1003;
pub(super) const MENU_CMD_CLOSE_WINDOW: usize = 1004;

#[derive(Debug, Clone, Copy)]
pub struct CenterOverlaySyncResult {
    pub pill_anchor_x_dip: f32,
}

/// Live screen-space rect of an embedded body sub-rect for zero-gap WinSearch, Alt+Tab, or Settings.
#[derive(Debug, Clone, Copy)]
pub struct EmbeddedBodySnapshot {
    pub screen_x_px: i32,
    pub screen_y_px: i32,
    pub width_dip: f32,
    pub height_dip: f32,
    pub radius_dip: f32,
    pub expand_progress: f32,
    pub unfold_downward: bool,
}
