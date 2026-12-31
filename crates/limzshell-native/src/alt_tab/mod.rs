mod host;
mod layout;
mod render;
#[cfg(test)]
mod tests;

pub use host::AltTabSwitcherHost;

use windows::core::{w, PCWSTR};

use crate::dock_state::{CENTER_ALTTAB_BODY_HEIGHT, CENTER_ALTTAB_MAX_BODY_WIDTH};

pub(super) const ALTTAB_CLASS_NAME: PCWSTR = w!("LimzShellNativeAltTab");
pub(super) const WM_DISPLAYCHANGE: u32 = 0x007E;
pub(super) const ALTTAB_WINDOW_TITLE: PCWSTR = w!("LimzShell AltTab Switcher");
pub(super) const ALTTAB_MAX_BODY_WIDTH_DIP: f32 = CENTER_ALTTAB_MAX_BODY_WIDTH;
pub(super) const ALTTAB_BODY_HEIGHT_DIP: f32 = CENTER_ALTTAB_BODY_HEIGHT;
pub(super) const ALTTAB_CANVAS_WIDTH_DIP: f32 = ALTTAB_MAX_BODY_WIDTH_DIP + 4.0;
pub(super) const ALTTAB_CANVAS_HEIGHT_DIP: f32 = ALTTAB_BODY_HEIGHT_DIP + 4.0;
pub(super) const MAX_VISIBLE_CARDS: usize = 5;
pub(super) const CARD_WIDTH_DIP: f32 = 164.0;
pub(super) const CARD_HEIGHT_DIP: f32 = 152.0;
pub(super) const CARD_GAP_DIP: f32 = 10.0;
pub(super) const DECK_PAD_X_DIP: f32 = 14.0;
pub(super) const DECK_HEADER_HEIGHT_DIP: f32 = 28.0;
pub(super) const DECK_BOTTOM_PAD_DIP: f32 = 12.0;
