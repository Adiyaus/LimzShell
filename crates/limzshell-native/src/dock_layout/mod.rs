mod hit_test;
mod metrics;
mod panels;
#[cfg(test)]
mod tests;
mod types;

pub use hit_test::{compute_dock_region_rects, hit_test_dock_point};
pub use metrics::{
    center_dock_target_metrics, compute_dock_tooltip_rect, dock_target_island_metrics,
    dock_tooltip_target_rect, resting_bar_tooltip_label, right_settings_target_metrics,
    slider_ratio_from_x, DockTooltipSpec, DockTooltipState, DockTooltipTimerAction,
};
pub use panels::compute_dock_layout;
pub use types::{
    DockHitTarget, DockLayout, IslandMorphState, LeftSystemPanelLayout, LeftWeatherPanelLayout,
    PreviewCardLayout, RightControlsPanelLayout,
};
