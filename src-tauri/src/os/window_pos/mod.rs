use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use tauri::{AppHandle, Manager};

use crate::models::{DockRect, FullscreenMode};
use crate::os::fullscreen::RectBounds;

pub mod hit_test;
pub mod positioning;
pub mod subclass;

pub use crate::os::taskbar::DOCK_RESERVED_BOTTOM_LOGICAL;
pub use hit_test::*;
pub use positioning::*;
pub use subclass::*;

pub const TOP_PILL_CANVAS_WIDTH: f64 = 476.0;
pub const TOP_PILL_CANVAS_HEIGHT: f64 = 276.0;
pub const BOTTOM_DOCK_CANVAS_WIDTH: f64 = 1380.0;
pub const BOTTOM_DOCK_CANVAS_HEIGHT: f64 = 560.0;

pub const TOP_PILL_PEEK_CHANGED_EVENT: &str = "top-pill-peek-changed";
pub const BOTTOM_DOCK_PEEK_CHANGED_EVENT: &str = "bottom-dock-peek-changed";
pub const DOCK_CONTROLS_OPEN_CHANGED_EVENT: &str = "dock-controls-open-changed";

pub(super) const EDGE_PEEK_DWELL_MS: u64 = 280;
pub(super) const EDGE_PEEK_HIDE_GRACE_MS: u64 = 400;

pub(super) static CURSOR_EDGE_PEEK_ENABLED: AtomicBool = AtomicBool::new(true);
pub(super) static CURSOR_PEEK_DELAY_MS: AtomicU64 = AtomicU64::new(EDGE_PEEK_DWELL_MS);
pub(super) static NOTIFICATION_EXPAND_ENABLED: AtomicBool = AtomicBool::new(true);
pub(super) static NOTIFICATION_BANNER_DURATION_MS: AtomicU64 = AtomicU64::new(4500);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum OverlayHwndMode {
    InteractiveVisible = 0,
    EdgeIndicatorClickThrough = 1,
    ExclusiveHidden = 2,
}

impl OverlayHwndMode {
    pub(super) fn from_u8(raw: u8) -> Self {
        match raw {
            1 => Self::EdgeIndicatorClickThrough,
            2 => Self::ExclusiveHidden,
            _ => Self::InteractiveVisible,
        }
    }
}

pub(super) fn fullscreen_mode_to_u8(mode: FullscreenMode) -> u8 {
    match mode {
        FullscreenMode::None => 0,
        FullscreenMode::BorderlessOrVideo => 1,
        FullscreenMode::ExclusiveGame => 2,
    }
}

pub(super) fn fullscreen_mode_from_u8(raw: u8) -> FullscreenMode {
    match raw {
        1 => FullscreenMode::BorderlessOrVideo,
        2 => FullscreenMode::ExclusiveGame,
        _ => FullscreenMode::None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TopPillPhysicalBounds {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub struct OverlayWindowCore {
    pub(super) last_bounds: Mutex<Option<TopPillPhysicalBounds>>,
    pub(super) monitor_rect: Mutex<Option<RectBounds>>,
    pub(super) work_rect: Mutex<Option<RectBounds>>,
    pub(super) scale_factor: Mutex<f64>,
    pub(super) base_ex_style: Mutex<Option<i32>>,
    pub(super) hide_generation: AtomicU64,
    pub(super) fullscreen_mode: AtomicU8,
    pub(super) hide_in_borderless_fullscreen: AtomicBool,
    pub(super) auto_hidden: AtomicBool,
    pub(super) edge_peeking: AtomicBool,
    pub(super) effective_mode: AtomicU8,
}

impl OverlayWindowCore {
    fn new() -> Self {
        Self {
            last_bounds: Mutex::new(None),
            monitor_rect: Mutex::new(None),
            work_rect: Mutex::new(None),
            scale_factor: Mutex::new(1.0),
            base_ex_style: Mutex::new(None),
            hide_generation: AtomicU64::new(0),
            fullscreen_mode: AtomicU8::new(0),
            hide_in_borderless_fullscreen: AtomicBool::new(true),
            auto_hidden: AtomicBool::new(false),
            edge_peeking: AtomicBool::new(false),
            effective_mode: AtomicU8::new(OverlayHwndMode::InteractiveVisible as u8),
        }
    }

    pub(super) fn fullscreen_mode(&self) -> FullscreenMode {
        fullscreen_mode_from_u8(self.fullscreen_mode.load(Ordering::Acquire))
    }

    pub(super) fn can_peek(&self) -> bool {
        let fs = self.fullscreen_mode();
        let hidden_for_borderless = fs == FullscreenMode::BorderlessOrVideo
            && self.hide_in_borderless_fullscreen.load(Ordering::Acquire);
        fs != FullscreenMode::ExclusiveGame
            && (hidden_for_borderless || self.auto_hidden.load(Ordering::Acquire))
    }

    pub(super) fn desired_hwnd_mode(&self) -> OverlayHwndMode {
        let fs = self.fullscreen_mode();
        if fs == FullscreenMode::ExclusiveGame {
            return OverlayHwndMode::ExclusiveHidden;
        }
        let hidden_for_borderless = fs == FullscreenMode::BorderlessOrVideo
            && self.hide_in_borderless_fullscreen.load(Ordering::Acquire);
        if hidden_for_borderless || self.auto_hidden.load(Ordering::Acquire) {
            if self.edge_peeking.load(Ordering::Acquire) {
                OverlayHwndMode::InteractiveVisible
            } else {
                OverlayHwndMode::EdgeIndicatorClickThrough
            }
        } else {
            OverlayHwndMode::InteractiveVisible
        }
    }

    pub(super) fn is_hidden(&self) -> bool {
        self.desired_hwnd_mode() != OverlayHwndMode::InteractiveVisible
    }
}

pub struct TopPillLayoutState {
    pub(super) core: OverlayWindowCore,
    pub(super) interactive_rects: Mutex<Vec<DockRect>>,
    pub(super) alert_peek_until: Mutex<Option<Instant>>,
    pub(super) is_dragging_out: AtomicBool,
    pub(super) is_expanded: AtomicBool,
}

impl Default for TopPillLayoutState {
    fn default() -> Self {
        Self {
            core: OverlayWindowCore::new(),
            interactive_rects: Mutex::new(Vec::new()),
            alert_peek_until: Mutex::new(None),
            is_dragging_out: AtomicBool::new(false),
            is_expanded: AtomicBool::new(false),
        }
    }
}

pub struct BottomDockLayoutState {
    pub(super) core: OverlayWindowCore,
    pub(super) interactive_rects: Mutex<Vec<DockRect>>,
    pub(super) has_active_overlay: AtomicBool,
    pub(super) controls_open: AtomicBool,
    pub(super) hide_taskbar_active: AtomicBool,
}

impl Default for BottomDockLayoutState {
    fn default() -> Self {
        Self {
            core: OverlayWindowCore::new(),
            interactive_rects: Mutex::new(Vec::new()),
            has_active_overlay: AtomicBool::new(false),
            controls_open: AtomicBool::new(false),
            hide_taskbar_active: AtomicBool::new(false),
        }
    }
}

pub(super) fn with_overlay_core<R>(
    app: &AppHandle,
    label: &str,
    f: impl FnOnce(&OverlayWindowCore) -> R,
) -> Option<R> {
    match label {
        "top-pill" => app
            .try_state::<TopPillLayoutState>()
            .map(|s| f(&s.core)),
        "bottom-dock" => app
            .try_state::<BottomDockLayoutState>()
            .map(|s| f(&s.core)),
        _ => None,
    }
}

pub(super) fn normalize_scale(scale_factor: f64) -> f64 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{sanitize_cursor_peek_delay_ms, sanitize_notification_banner_duration_ms};

    #[test]
    fn overlay_window_core_respects_auto_hide_pill_in_fullscreen_and_peek_delay_presets() {
        let core = OverlayWindowCore::new();
        core.fullscreen_mode.store(
            fullscreen_mode_to_u8(FullscreenMode::BorderlessOrVideo),
            Ordering::Release,
        );

        // Default (hide_in_borderless_fullscreen = true): click-through edge indicator & peekable
        assert_eq!(core.desired_hwnd_mode(), OverlayHwndMode::EdgeIndicatorClickThrough);
        assert!(core.can_peek());

        // When autoHidePillInFullscreen = false: Top Pill stays InteractiveVisible in borderless video
        core.hide_in_borderless_fullscreen.store(false, Ordering::Release);
        assert_eq!(core.desired_hwnd_mode(), OverlayHwndMode::InteractiveVisible);
        assert!(!core.can_peek());

        // Exclusive D3D game always hides completely regardless of autoHidePillInFullscreen
        core.fullscreen_mode.store(
            fullscreen_mode_to_u8(FullscreenMode::ExclusiveGame),
            Ordering::Release,
        );
        assert_eq!(core.desired_hwnd_mode(), OverlayHwndMode::ExclusiveHidden);
        assert!(!core.can_peek());

        // Sanitize peek delay & notification banner presets
        assert_eq!(sanitize_cursor_peek_delay_ms(150), 150);
        assert_eq!(sanitize_cursor_peek_delay_ms(280), 280);
        assert_eq!(sanitize_cursor_peek_delay_ms(450), 450);
        assert_eq!(sanitize_cursor_peek_delay_ms(90), 280);

        assert_eq!(sanitize_notification_banner_duration_ms(3000), 3000);
        assert_eq!(sanitize_notification_banner_duration_ms(4500), 4500);
        assert_eq!(sanitize_notification_banner_duration_ms(7000), 7000);
        assert_eq!(sanitize_notification_banner_duration_ms(500), 4500);
    }
}
