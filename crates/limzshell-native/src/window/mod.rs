mod actions;
mod host;
mod region;
mod state;
mod sync;
#[cfg(test)]
mod tests;
mod wnd_proc;

pub use host::TopPillHost;
#[cfg(test)]
pub use region::compute_pill_window_bounds;
pub use region::{
    apply_window_region, compute_dock_overlay_region_rects, decode_lparam_coords, RegionRect,
    WINDOW_REGION_MARGIN_PX,
};

use windows::core::{w, PCWSTR};
use windows::Win32::UI::WindowsAndMessaging::WM_APP;

pub(super) const CLASS_NAME: PCWSTR = w!("LimzShellNativeTopPill");
pub(super) const WINDOW_TITLE: PCWSTR = w!("LimzShell Native Top Pill");

pub(super) const TIMER_CLOCK_ID: usize = 1;
pub(super) const TIMER_HOVER_EXPAND_ID: usize = 2;
pub(super) const TIMER_HOVER_COLLAPSE_ID: usize = 3;
pub(super) const TIMER_TOAST_EXPIRE_ID: usize = 4;
pub(super) const TIMER_POMODORO_TICK_ID: usize = 5;
pub(super) const TIMER_NOTIF_EXPIRE_ID: usize = 6;
pub(super) const TIMER_HUD_EXPIRE_ID: usize = 7;
pub(super) const TIMER_GPU_TRIM_ID: usize = 8;

pub(super) const GPU_TRIM_COOLDOWN_MS: u32 = 8000;
pub(super) const WM_DISPLAYCHANGE: u32 = 0x007E;

pub(super) const HOTKEY_QUIT_ID: i32 = 1;
pub(super) const HOTKEY_TOGGLE_ID: i32 = 2;
pub(super) const HOTKEY_THEME_ID: i32 = 3;
pub(super) const HOTKEY_DOCK_LAYOUT_ID: i32 = 5;
pub(super) const HOTKEY_SEARCH_ID: i32 = 6;
pub(super) const HOTKEY_SETTINGS_ID: i32 = 7;
pub(super) const VK_OEM_COMMA_U32: u32 = 0xBC;

pub(super) const WM_MOUSEHWHEEL: u32 = 0x020E;
pub(super) const WM_MOUSELEAVE: u32 = 0x02A3;
pub(super) const WM_APP_CLICK_OUTSIDE: u32 = WM_APP + 2;
pub(super) const WM_APP_PILL_WHEEL: u32 = WM_APP + 4;
pub(super) const WM_APP_PILL_HWHEEL: u32 = WM_APP + 5;

pub(super) const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
pub(super) const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

// Lock-free atomics for the on-demand WH_MOUSE_LL hook while expanded.
