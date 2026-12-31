mod calc;
mod host;
mod list;
mod render;
mod state;
#[cfg(test)]
mod tests;

pub use host::WinSearchHost;

use windows::core::{w, PCWSTR};

pub(super) const SEARCH_CLASS_NAME: PCWSTR = w!("LimzShellNativeWinSearch");
pub(super) const WM_DISPLAYCHANGE: u32 = 0x007E;
pub(super) const SEARCH_WINDOW_TITLE: PCWSTR = w!("LimzShell WinSearch");
pub(super) const SEARCH_BODY_WIDTH_DIP: f32 = 604.0;
pub(super) const SEARCH_BODY_HEIGHT_DIP: f32 = 556.0;
pub(super) const SEARCH_EDGE_INSET_DIP: f32 = 2.0;
pub(super) const SEARCH_CANVAS_WIDTH_DIP: f32 = SEARCH_BODY_WIDTH_DIP + 4.0;
pub(super) const SEARCH_CANVAS_HEIGHT_DIP: f32 = SEARCH_BODY_HEIGHT_DIP + 6.0;
pub(super) const TIMER_SEARCH_CARET_ID: usize = 301;
pub(super) const CARET_BLINK_MS: u32 = 530;
pub(super) const MAX_SEARCH_ICON_CACHE: usize = 48;

pub(super) const AZ_RAIL_TOP_OFFSET: f32 = 144.0;
pub(super) const AZ_RAIL_HEIGHT: f32 = 366.0;
pub(super) const AZ_ACTIVE_PILL_HEIGHT: f32 = 13.0;

pub(super) const AZ_LETTERS: &[char] = &[
    'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R', 'S',
    'T', 'U', 'V', 'W', 'X', 'Y', 'Z', '#',
];
