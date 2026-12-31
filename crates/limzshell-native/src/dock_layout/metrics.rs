use limzshell_core::models::{ShellShapeProfile, ShellSizePreset};

use crate::dock_state::{
    dock_app_slot_and_icon_size, dock_island_radius, dock_resting_height,
    right_controls_target_height, BarPosition, CenterDockExpandMode, ControlCenterSubView,
    DockExpandMode, BOTTOM_DOCK_FLOATING_MARGIN_Y, CENTER_ALTTAB_BODY_HEIGHT,
    CENTER_ALTTAB_MAX_BODY_WIDTH, CENTER_WINSEARCH_BODY_HEIGHT, CENTER_WINSEARCH_BODY_WIDTH,
    LEFT_SYSTEM_EXPAND_HEIGHT, LEFT_SYSTEM_EXPAND_WIDTH, LEFT_WEATHER_EXPAND_HEIGHT,
    LEFT_WEATHER_EXPAND_WIDTH, RIGHT_CONTROLS_EXPAND_WIDTH, RIGHT_SETTINGS_EXPAND_HEIGHT,
    RIGHT_SETTINGS_EXPAND_WIDTH,
};
use crate::layout::RectF;

use super::types::{DockHitTarget, DockLayout, RestingCapsuleWidths};

pub fn slider_ratio_from_x(lx: f32, track: RectF) -> f32 {
    if track.width <= 1.0 {
        return 0.0;
    }
    ((lx - track.x) / track.width).clamp(0.0, 1.0)
}

pub fn dock_expanded_capsule_radius(shape: ShellShapeProfile) -> f32 {
    match shape {
        ShellShapeProfile::Pill => 20.0,
        ShellShapeProfile::Squircle => 16.0,
        ShellShapeProfile::Sharp => 8.0,
    }
}

pub const DOCK_TOOLTIP_DWELL_MS: u32 = 350;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockTooltipTimerAction {
    None,
    Arm(u32),
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DockTooltipSpec {
    pub text: &'static str,
    pub rect: RectF,
}

#[derive(Debug, Default)]
pub struct DockTooltipState {
    candidate: DockHitTarget,
    visible: Option<DockHitTarget>,
}

impl DockTooltipState {
    pub fn visible_target(&self) -> Option<DockHitTarget> {
        self.visible
    }

    pub fn on_hover_changed(
        &mut self,
        target: DockHitTarget,
        blocked: bool,
    ) -> DockTooltipTimerAction {
        if blocked || resting_bar_tooltip_label(target, false).is_none() {
            let had_any = self.candidate != DockHitTarget::Outside || self.visible.is_some();
            self.candidate = DockHitTarget::Outside;
            self.visible = None;
            return if had_any {
                DockTooltipTimerAction::Cancel
            } else {
                DockTooltipTimerAction::None
            };
        }
        if self.candidate == target {
            return DockTooltipTimerAction::None;
        }
        self.candidate = target;
        self.visible = None;
        DockTooltipTimerAction::Arm(DOCK_TOOLTIP_DWELL_MS)
    }

    pub fn on_timer_fired(&mut self, blocked: bool) -> bool {
        if blocked || resting_bar_tooltip_label(self.candidate, false).is_none() {
            let changed = self.visible.is_some();
            self.candidate = DockHitTarget::Outside;
            self.visible = None;
            return changed;
        }
        if self.visible == Some(self.candidate) {
            return false;
        }
        self.visible = Some(self.candidate);
        true
    }

    pub fn dismiss(&mut self) -> bool {
        let had = self.candidate != DockHitTarget::Outside || self.visible.is_some();
        self.candidate = DockHitTarget::Outside;
        self.visible = None;
        had
    }
}

pub fn resting_bar_tooltip_label(
    target: DockHitTarget,
    caffeine_active: bool,
) -> Option<&'static str> {
    match target {
        DockHitTarget::LeftCaffeineHit => Some(if caffeine_active {
            "Caffeine: On"
        } else {
            "Caffeine: Off"
        }),
        DockHitTarget::WinSearchButton => Some("Search Apps (Win)"),
        DockHitTarget::OpenSettings => Some("Settings"),
        DockHitTarget::LeftCpuRamHit => Some("System Monitor"),
        DockHitTarget::RightVolumeHit => Some("Scroll to adjust volume"),
        DockHitTarget::RightBrightnessHit => Some("Scroll to adjust brightness"),
        DockHitTarget::RightStatusHit => Some("Control Center"),
        _ => None,
    }
}

pub fn dock_tooltip_target_rect(layout: &DockLayout, target: DockHitTarget) -> Option<RectF> {
    match target {
        DockHitTarget::LeftCaffeineHit => Some(layout.caffeine_btn),
        DockHitTarget::WinSearchButton => Some(layout.win_search_btn),
        DockHitTarget::OpenSettings => Some(layout.right_settings_island),
        DockHitTarget::LeftCpuRamHit => Some(layout.left_cpu_ram_hit),
        DockHitTarget::RightVolumeHit => Some(layout.volume_btn),
        DockHitTarget::RightBrightnessHit => Some(layout.brightness_btn),
        DockHitTarget::RightStatusHit => Some(layout.right_status_btn),
        _ => None,
    }
}

pub fn compute_dock_tooltip_rect(
    target_rect: RectF,
    text: &str,
    bar_position: BarPosition,
    canvas_width: f32,
    canvas_height: f32,
) -> RectF {
    let edge_margin = 8.0_f32;
    let height = 24.0_f32;
    let width = ((text.chars().count() as f32) * 6.4 + 18.0)
        .clamp(56.0, 210.0)
        .min((canvas_width - edge_margin * 2.0).max(56.0));
    let centered_x = target_rect.x + (target_rect.width - width) * 0.5;
    let max_x = (canvas_width - edge_margin - width).max(edge_margin);
    let x = centered_x.clamp(edge_margin, max_x);
    let gap = 6.0_f32;
    let y = match bar_position {
        BarPosition::Top => {
            (target_rect.bottom() + gap).min((canvas_height - height - 4.0).max(4.0))
        }
        BarPosition::Bottom => (target_rect.y - gap - height).max(4.0),
    };
    RectF {
        x,
        y,
        width,
        height,
    }
}

pub const RESTING_CPU_METRIC_WIDTH: f32 = 60.0;
pub const RESTING_RAM_METRIC_WIDTH: f32 = 60.0;
pub const RESTING_VOLUME_WIDTH: f32 = 60.0;
pub const RESTING_BRIGHTNESS_WIDTH: f32 = 58.0;

/// Returns resting capsule widths in DIPs for the 4 modular side capsules.
pub fn dock_resting_island_widths(
    row_height: f32,
    has_privacy_active: bool,
) -> RestingCapsuleWidths {
    let pad_x = 10.0;
    let cpu_w = RESTING_CPU_METRIC_WIDTH;
    let ram_w = RESTING_RAM_METRIC_WIDTH;
    let privacy_w = if has_privacy_active { 14.0 } else { 0.0 };
    let caff_w = 26.0;
    let stats_w = pad_x * 2.0 + cpu_w + 4.0 + ram_w + privacy_w + 6.0 + caff_w;

    let weather_w = pad_x * 2.0 + 108.0;

    let vol_w = RESTING_VOLUME_WIDTH;
    let bright_w = RESTING_BRIGHTNESS_WIDTH;
    let status_icons_w = 38.0;
    let controls_w = pad_x * 2.0 + vol_w + bright_w + status_icons_w + 12.0;

    let settings_w = row_height.max(38.0);

    RestingCapsuleWidths {
        stats_w,
        weather_w,
        controls_w,
        settings_w,
    }
}

pub type CapsuleTargetMetrics = (f32, f32, f32);

#[allow(clippy::too_many_arguments)]
pub fn dock_target_island_metrics(
    expand_mode: DockExpandMode,
    cc_subview: ControlCenterSubView,
    mixer_count: usize,
    size: ShellSizePreset,
    scale_percent: u16,
    shape: ShellShapeProfile,
    has_privacy_active: bool,
    canvas_width: f32,
    canvas_height: f32,
) -> (
    CapsuleTargetMetrics,
    CapsuleTargetMetrics,
    CapsuleTargetMetrics,
) {
    let row_h = dock_resting_height(size, scale_percent);
    let rest = dock_resting_island_widths(row_h, has_privacy_active);
    let rest_r = dock_island_radius(row_h, shape);
    let exp_r = dock_expanded_capsule_radius(shape);
    let max_w = (canvas_width - 16.0).max(220.0);
    let max_h = (canvas_height - BOTTOM_DOCK_FLOATING_MARGIN_Y - 8.0).max(row_h);

    let left_stats_target = match expand_mode {
        DockExpandMode::LeftSystem => (
            LEFT_SYSTEM_EXPAND_WIDTH.min(max_w),
            LEFT_SYSTEM_EXPAND_HEIGHT.min(max_h),
            exp_r,
        ),
        _ => (rest.stats_w, row_h, rest_r),
    };

    let left_weather_target = match expand_mode {
        DockExpandMode::LeftWeather => (
            LEFT_WEATHER_EXPAND_WIDTH.min(max_w),
            LEFT_WEATHER_EXPAND_HEIGHT.min(max_h),
            exp_r,
        ),
        _ => (rest.weather_w, row_h, rest_r),
    };

    let right_controls_target = match expand_mode {
        DockExpandMode::RightControls => (
            RIGHT_CONTROLS_EXPAND_WIDTH.min(max_w),
            right_controls_target_height(cc_subview, mixer_count).min(max_h),
            exp_r,
        ),
        _ => (rest.controls_w, row_h, rest_r),
    };

    (
        left_stats_target,
        left_weather_target,
        right_controls_target,
    )
}

pub fn right_settings_target_metrics(
    expand_mode: DockExpandMode,
    size: ShellSizePreset,
    scale_percent: u16,
    shape: ShellShapeProfile,
    canvas_width: f32,
    canvas_height: f32,
) -> CapsuleTargetMetrics {
    let row_h = dock_resting_height(size, scale_percent);
    let rest_w = row_h.max(38.0);
    let rest_r = dock_island_radius(row_h, shape);
    let exp_r = dock_expanded_capsule_radius(shape);
    let max_w = (canvas_width - 16.0).max(460.0);
    let max_h = (canvas_height - BOTTOM_DOCK_FLOATING_MARGIN_Y - 8.0).max(360.0);

    match expand_mode {
        DockExpandMode::RightSettings => (
            RIGHT_SETTINGS_EXPAND_WIDTH.min(max_w),
            RIGHT_SETTINGS_EXPAND_HEIGHT.min(max_h),
            exp_r,
        ),
        _ => (rest_w, row_h, rest_r),
    }
}

pub fn center_dock_resting_width(
    size: ShellSizePreset,
    scale_percent: u16,
    app_count: usize,
    separator_idx: Option<usize>,
) -> f32 {
    let (slot_size, _) = dock_app_slot_and_icon_size(size, scale_percent);
    let pad_x = 10.0;
    let slot_gap = 4.0;
    let sep_w = if separator_idx.is_some() { 11.0 } else { 0.0 };
    let visible_slots = app_count.min(18);
    let search_btn_section_w = slot_size + 9.0;
    let apps_inner_w = search_btn_section_w
        + if visible_slots == 0 {
            48.0
        } else {
            (visible_slots as f32) * slot_size
                + ((visible_slots.saturating_sub(1)) as f32) * slot_gap
                + sep_w
        };
    pad_x * 2.0 + apps_inner_w
}

#[allow(clippy::too_many_arguments)]
pub fn center_dock_target_metrics(
    center_mode: CenterDockExpandMode,
    size: ShellSizePreset,
    scale_percent: u16,
    shape: ShellShapeProfile,
    app_count: usize,
    separator_idx: Option<usize>,
    alttab_body_width_dip: f32,
    canvas_width: f32,
    canvas_height: f32,
) -> CapsuleTargetMetrics {
    let row_h = dock_resting_height(size, scale_percent);
    let rest_w = center_dock_resting_width(size, scale_percent, app_count, separator_idx);
    let rest_r = dock_island_radius(row_h, shape);
    let exp_r = dock_expanded_capsule_radius(shape);
    let max_h = (canvas_height - BOTTOM_DOCK_FLOATING_MARGIN_Y - 6.0).max(row_h);
    let max_w = (canvas_width - 16.0).max(240.0);

    match center_mode {
        CenterDockExpandMode::None => (rest_w.min(max_w), row_h, rest_r),
        CenterDockExpandMode::WinSearch => (
            CENTER_WINSEARCH_BODY_WIDTH.max(rest_w).min(max_w),
            (row_h + 1.0 + CENTER_WINSEARCH_BODY_HEIGHT).min(max_h),
            exp_r,
        ),
        CenterDockExpandMode::AltTab => {
            let body_w = alttab_body_width_dip.clamp(260.0, CENTER_ALTTAB_MAX_BODY_WIDTH);
            (
                body_w.max(rest_w).min(max_w),
                (row_h + 1.0 + CENTER_ALTTAB_BODY_HEIGHT).min(max_h),
                exp_r,
            )
        }
    }
}
