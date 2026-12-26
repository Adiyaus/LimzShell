use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Mutex;
use std::time::Instant;

use tauri::{AppHandle, Manager};

use crate::models::{DockRect, FullscreenMode};
use crate::os::fullscreen::RectBounds;

pub mod bounds_math;
pub mod hit_test;
pub mod monitor;
pub mod positioning;
pub mod subclass;
pub mod visibility;

pub use crate::os::taskbar::DOCK_RESERVED_BOTTOM_LOGICAL;
pub use hit_test::*;
pub use positioning::*;
pub use subclass::*;
pub use visibility::*;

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
    pub(super) total_hide_in_fullscreen: bool,
    pub(super) overlay_active: AtomicBool,
    pub(super) auto_hidden: AtomicBool,
    pub(super) edge_peeking: AtomicBool,
    pub(super) suppressed: AtomicBool,
    pub(super) effective_mode: AtomicU8,
}

impl OverlayWindowCore {
    fn new(total_hide_in_fullscreen: bool) -> Self {
        Self {
            last_bounds: Mutex::new(None),
            monitor_rect: Mutex::new(None),
            work_rect: Mutex::new(None),
            scale_factor: Mutex::new(1.0),
            base_ex_style: Mutex::new(None),
            hide_generation: AtomicU64::new(0),
            fullscreen_mode: AtomicU8::new(0),
            hide_in_borderless_fullscreen: AtomicBool::new(true),
            total_hide_in_fullscreen,
            overlay_active: AtomicBool::new(false),
            auto_hidden: AtomicBool::new(false),
            edge_peeking: AtomicBool::new(false),
            suppressed: AtomicBool::new(false),
            effective_mode: AtomicU8::new(OverlayHwndMode::InteractiveVisible as u8),
        }
    }

    pub(super) fn fullscreen_mode(&self) -> FullscreenMode {
        fullscreen_mode_from_u8(self.fullscreen_mode.load(Ordering::Acquire))
    }

    pub(super) fn can_peek(&self) -> bool {
        if self.suppressed.load(Ordering::Acquire) {
            return false;
        }
        let fs = self.fullscreen_mode();
        let hidden_for_borderless = fs == FullscreenMode::BorderlessOrVideo
            && self.hide_in_borderless_fullscreen.load(Ordering::Acquire);
        fs != FullscreenMode::ExclusiveGame
            && (hidden_for_borderless || self.auto_hidden.load(Ordering::Acquire))
    }

    pub(super) fn desired_hwnd_mode(&self) -> OverlayHwndMode {
        if self.suppressed.load(Ordering::Acquire) {
            return OverlayHwndMode::ExclusiveHidden;
        }
        let fs = self.fullscreen_mode();
        if fs == FullscreenMode::ExclusiveGame {
            return OverlayHwndMode::ExclusiveHidden;
        }
        if self.overlay_active.load(Ordering::Acquire) {
            return OverlayHwndMode::InteractiveVisible;
        }
        let hidden_for_borderless = fs == FullscreenMode::BorderlessOrVideo
            && self.hide_in_borderless_fullscreen.load(Ordering::Acquire);
        if hidden_for_borderless {
            if self.edge_peeking.load(Ordering::Acquire) {
                OverlayHwndMode::InteractiveVisible
            } else if self.total_hide_in_fullscreen {
                OverlayHwndMode::ExclusiveHidden
            } else {
                OverlayHwndMode::EdgeIndicatorClickThrough
            }
        } else if self.auto_hidden.load(Ordering::Acquire) {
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
            core: OverlayWindowCore::new(true),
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
    pub(super) alert_peek_until: Mutex<Option<Instant>>,
    pub(super) alert_peek_only: AtomicBool,
    pub(super) is_dragging_out: AtomicBool,
    pub(super) has_active_overlay: AtomicBool,
    pub(super) controls_open: AtomicBool,
    pub(super) hide_taskbar_active: AtomicBool,
}

impl Default for BottomDockLayoutState {
    fn default() -> Self {
        Self {
            core: OverlayWindowCore::new(false),
            interactive_rects: Mutex::new(Vec::new()),
            alert_peek_until: Mutex::new(None),
            alert_peek_only: AtomicBool::new(false),
            is_dragging_out: AtomicBool::new(false),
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
        "top-pill" => app.try_state::<TopPillLayoutState>().map(|s| f(&s.core)),
        "bottom-dock" => app.try_state::<BottomDockLayoutState>().map(|s| f(&s.core)),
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
        let pill_core = OverlayWindowCore::new(true);
        pill_core.fullscreen_mode.store(
            fullscreen_mode_to_u8(FullscreenMode::BorderlessOrVideo),
            Ordering::Release,
        );

        // Top Pill hides completely (no edge indicator / no TOPMOST loop) during BorderlessOrVideo while staying peekable.
        assert_eq!(
            pill_core.desired_hwnd_mode(),
            OverlayHwndMode::ExclusiveHidden
        );
        assert!(pill_core.can_peek());
        pill_core.edge_peeking.store(true, Ordering::Release);
        assert_eq!(
            pill_core.desired_hwnd_mode(),
            OverlayHwndMode::InteractiveVisible
        );
        pill_core.edge_peeking.store(false, Ordering::Release);

        // When autoHidePillInFullscreen = false: Top Pill stays InteractiveVisible in borderless video.
        pill_core
            .hide_in_borderless_fullscreen
            .store(false, Ordering::Release);
        assert_eq!(
            pill_core.desired_hwnd_mode(),
            OverlayHwndMode::InteractiveVisible
        );
        assert!(!pill_core.can_peek());

        // Exclusive D3D game always hides completely regardless of autoHidePillInFullscreen.
        pill_core.fullscreen_mode.store(
            fullscreen_mode_to_u8(FullscreenMode::ExclusiveGame),
            Ordering::Release,
        );
        assert_eq!(
            pill_core.desired_hwnd_mode(),
            OverlayHwndMode::ExclusiveHidden
        );
        assert!(!pill_core.can_peek());

        // Bottom Dock in BorderlessOrVideo reveals immediately when Search/Switcher overlay opens.
        let dock_core = OverlayWindowCore::new(false);
        dock_core.fullscreen_mode.store(
            fullscreen_mode_to_u8(FullscreenMode::BorderlessOrVideo),
            Ordering::Release,
        );
        assert_eq!(
            dock_core.desired_hwnd_mode(),
            OverlayHwndMode::EdgeIndicatorClickThrough
        );
        dock_core.overlay_active.store(true, Ordering::Release);
        assert_eq!(
            dock_core.desired_hwnd_mode(),
            OverlayHwndMode::InteractiveVisible
        );

        // Idle auto-hide on Top Pill uses click-through peekable mode when not fullscreen.
        pill_core.fullscreen_mode.store(
            fullscreen_mode_to_u8(FullscreenMode::None),
            Ordering::Release,
        );
        pill_core.auto_hidden.store(true, Ordering::Release);
        assert_eq!(
            pill_core.desired_hwnd_mode(),
            OverlayHwndMode::EdgeIndicatorClickThrough
        );
        assert!(pill_core.can_peek());

        // Sanitize peek delay & notification banner presets.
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
