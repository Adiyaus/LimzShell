mod host;
mod layout;
mod render;
mod render_controls;
#[cfg(test)]
mod tests;
mod types;
mod wnd_proc;

pub use host::SettingsHost;

use windows::core::{w, PCWSTR};

pub(super) const SETTINGS_CLASS_NAME: PCWSTR = w!("LimzShellNativeSettings");
pub(super) const WM_DISPLAYCHANGE: u32 = 0x007E;
pub(super) const SETTINGS_WINDOW_TITLE: PCWSTR = w!("LimzShell Settings");
pub(super) const SETTINGS_W: f32 = 700.0;
pub(super) const SETTINGS_H: f32 = 540.0;
pub(super) const SIDEBAR_W: f32 = 188.0;
pub(super) const HEADER_H: f32 = 46.0;
pub(super) const CONTENT_PAD_X: f32 = 18.0;
pub(super) const CONTENT_X: f32 = SIDEBAR_W + CONTENT_PAD_X;
pub(super) const CONTENT_W: f32 = SETTINGS_W - SIDEBAR_W - CONTENT_PAD_X * 2.0;
pub(super) const SETTINGS_BOTTOM_PAD: f32 = 18.0;
pub(super) const ROW_H: f32 = 44.0;
pub(super) const EYEBROW_H: f32 = 14.0;
pub(super) const EYEBROW_GAP: f32 = 7.0;
pub(super) const QUIT_CONFIRM_TIMEOUT_MS: u64 = 3000;
pub(super) const TIMER_QUIT_CONFIRM_ID: usize = 301;
pub(super) const TIMER_RESET_CONFIRM_ID: usize = 302;
