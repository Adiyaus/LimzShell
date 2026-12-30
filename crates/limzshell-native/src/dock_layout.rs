use limzshell_core::models::{ShellShapeProfile, ShellSizePreset};

use crate::dock_state::{
    dock_app_slot_and_icon_size, dock_island_gap, dock_island_radius, dock_resting_height,
    right_controls_target_height, BarPosition, CenterDockExpandMode, ControlCenterSubView,
    DockExpandMode, PendingPowerConfirm, BOTTOM_DOCK_FLOATING_MARGIN_Y, CENTER_ALTTAB_BODY_HEIGHT,
    CENTER_ALTTAB_MAX_BODY_WIDTH, CENTER_WINSEARCH_BODY_HEIGHT, CENTER_WINSEARCH_BODY_WIDTH,
    FLYOUT_GAP_Y, HOVER_PREVIEW_CARD_HEIGHT, HOVER_PREVIEW_CARD_WIDTH, IDLE_INDICATOR_HEIGHT_DIP,
    IDLE_INDICATOR_WIDTH_DIP, IDLE_REVEAL_STRIP_HEIGHT_DIP, LEFT_SYSTEM_EXPAND_HEIGHT,
    LEFT_SYSTEM_EXPAND_WIDTH, LEFT_WEATHER_EXPAND_HEIGHT, LEFT_WEATHER_EXPAND_WIDTH,
    MORPH_CONTENT_SETTLE_DIP, RIGHT_CONTROLS_EXPAND_WIDTH, RIGHT_CONTROLS_MIXER_ROW_HEIGHT,
    RIGHT_SETTINGS_EXPAND_HEIGHT, RIGHT_SETTINGS_EXPAND_WIDTH,
};
use crate::layout::RectF;
use crate::window::{RegionRect, WINDOW_REGION_MARGIN_PX};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DockHitTarget {
    #[default]
    Outside,
    LeftStatsIslandBody,
    LeftWeatherIslandBody,
    LeftCpuRamHit,
    LeftWeatherHit,
    LeftCaffeineHit,
    CenterIslandBody,
    WinSearchButton,
    AppSlot(usize),
    RightControlsIslandBody,
    RightVolumeHit,
    RightBrightnessHit,
    RightStatusHit,
    OpenSettings,
    PreviewCardBody,
    PreviewCloseButton,
    PanelCollapseButton,
    LeftTabSystem,
    LeftTabWeather,
    LeftSystemCaffeineButton,
    LeftSystemTaskManagerButton,
    LeftWeatherRefreshButton,
    CalendarPrevMonth,
    CalendarNextMonth,
    CalendarToday,
    CalendarDay(usize),
    RightControlsMuteButton,
    RightControlsVolumeSlider,
    RightControlsBrightnessSlider,
    CcAudioOutputChip,
    CcWifiToggle,
    CcWifiExpand,
    CcBtToggle,
    CcBtExpand,
    CcMicToggle,
    CcSettingsButton,
    CcAppMute(usize),
    CcAppSlider(usize),
    CcPowerLock,
    CcPowerSleep,
    CcPowerRestart,
    CcPowerShutdown,
    CcPowerConfirmYes,
    CcPowerConfirmCancel,
    CcSubViewBack,
    CcSubViewScan,
    CcSubViewRow(usize),
    IdleEdgeReveal,
}

#[derive(Debug, Clone, Default)]
pub struct PreviewCardLayout {
    pub card: RectF,
    pub title: RectF,
    pub close_btn: RectF,
    pub thumb_frame: RectF,
}

#[derive(Debug, Clone, Default)]
pub struct LeftSystemPanelLayout {
    pub bounds: RectF,
    pub header_title: RectF,
    pub tab_weather_btn: RectF,
    pub collapse_btn: RectF,
    pub cpu_card: RectF,
    pub cpu_bar: RectF,
    pub ram_card: RectF,
    pub ram_bar: RectF,
    pub proc_header: RectF,
    pub task_manager_btn: RectF,
    pub proc_rows: Vec<RectF>,
    pub mic_chip: RectF,
    pub cam_chip: RectF,
    pub caffeine_btn: RectF,
}

#[derive(Debug, Clone, Default)]
pub struct LeftWeatherPanelLayout {
    pub bounds: RectF,
    pub header_city: RectF,
    pub tab_system_btn: RectF,
    pub refresh_btn: RectF,
    pub collapse_btn: RectF,
    pub icon_rect: RectF,
    pub temp_rect: RectF,
    pub condition_rect: RectF,
    pub detail_rect: RectF,
    pub calendar_divider_y: f32,
    pub calendar_today_header: RectF,
    pub calendar_month_label: RectF,
    pub calendar_prev_btn: RectF,
    pub calendar_today_btn: Option<RectF>,
    pub calendar_next_btn: RectF,
    pub calendar_weekday_rects: [RectF; 7],
    pub calendar_day_rects: Vec<RectF>,
}

#[derive(Debug, Clone, Default)]
pub struct MixerRowLayout {
    pub mute_btn: RectF,
    pub name_rect: RectF,
    pub slider_track: RectF,
    pub slider_hit: RectF,
    pub pct_rect: RectF,
}

#[derive(Debug, Clone, Default)]
pub struct RightControlsPanelLayout {
    pub bounds: RectF,
    pub subview: ControlCenterSubView,
    pub header_title: RectF,
    pub collapse_btn: RectF,
    // Main view controls:
    pub wifi_toggle: RectF,
    pub wifi_expand: RectF,
    pub bt_toggle: RectF,
    pub bt_expand: RectF,
    pub mic_toggle: RectF,
    pub settings_btn: RectF,
    pub vol_mute_btn: RectF,
    pub vol_label: RectF,
    pub vol_output_chip: RectF,
    pub vol_value: RectF,
    pub vol_slider_track: RectF,
    pub vol_slider_hit: RectF,
    pub bright_icon_rect: RectF,
    pub bright_label: RectF,
    pub bright_value: RectF,
    pub bright_slider_track: RectF,
    pub bright_slider_hit: RectF,
    pub mixer_header: RectF,
    pub mixer_rows: Vec<MixerRowLayout>,
    pub power_lock: RectF,
    pub power_sleep: RectF,
    pub power_restart: RectF,
    pub power_shutdown: RectF,
    pub power_confirm_label: RectF,
    pub power_confirm_yes: RectF,
    pub power_confirm_cancel: RectF,
    // Subview (Wi-Fi / Bluetooth list):
    pub subview_back: RectF,
    pub subview_title: RectF,
    pub subview_scan: RectF,
    pub subview_rows: Vec<RectF>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RestingCapsuleWidths {
    pub stats_w: f32,
    pub weather_w: f32,
    pub controls_w: f32,
    pub settings_w: f32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct IslandMorphState {
    pub left_stats_expand: f32,
    pub left_stats_width: f32,
    pub left_stats_height: f32,
    pub left_stats_radius: f32,
    pub left_weather_expand: f32,
    pub left_weather_width: f32,
    pub left_weather_height: f32,
    pub left_weather_radius: f32,
    pub right_controls_expand: f32,
    pub right_controls_width: f32,
    pub right_controls_height: f32,
    pub right_controls_radius: f32,
    pub right_settings_expand: f32,
    pub right_settings_width: f32,
    pub right_settings_height: f32,
    pub right_settings_radius: f32,
    pub center_expand: f32,
    pub center_width: f32,
    pub center_height: f32,
    pub center_radius: f32,
}

#[derive(Debug, Clone, Default)]
pub struct DockLayout {
    pub bar_position: BarPosition,
    pub row_y: f32,
    pub row_height: f32,
    pub left_stats_island: RectF,
    pub left_stats_radius: f32,
    pub left_stats_expand_progress: f32,
    pub left_weather_island: RectF,
    pub left_weather_radius: f32,
    pub left_weather_expand_progress: f32,
    pub left_cpu_ram_hit: RectF,
    pub cpu_rect: RectF,
    pub ram_rect: RectF,
    pub weather_rect: RectF,
    pub privacy_dot: RectF,
    pub caffeine_btn: RectF,
    pub center_island: RectF,
    pub center_radius: f32,
    pub center_expand_progress: f32,
    /// Zero-gap embedded interior rect inside `center_island` for WinSearch or Alt+Tab.
    pub center_body_rect: Option<RectF>,
    /// Horizontal hairline divider `(x1, y1, x2, y2)` separating Pinned Apps from the embedded body.
    pub center_divider_line: Option<(f32, f32, f32, f32)>,
    pub win_search_btn: RectF,
    pub win_search_divider_x: f32,
    pub app_slots: Vec<RectF>,
    pub icon_size: f32,
    pub separator_x: Option<f32>,
    pub right_controls_island: RectF,
    pub right_controls_radius: f32,
    pub right_controls_expand_progress: f32,
    pub right_settings_island: RectF,
    pub right_settings_radius: f32,
    pub right_settings_expand_progress: f32,
    pub volume_btn: RectF,
    pub brightness_btn: RectF,
    pub right_status_btn: RectF,
    /// Transparent slot reserved for `TopPillHost` (excluded from Dock HRGN in both Top and Bottom).
    pub pill_slot: RectF,
    /// Subtle centered edge pill shown only while idle-hidden (never in fullscreen).
    pub idle_indicator_rect: RectF,
    /// Edge hover hit-strip active only while idle-hidden so touching the monitor edge reveals the bar.
    pub idle_reveal_strip: RectF,
    pub preview_card: Option<PreviewCardLayout>,
    pub left_system_panel: Option<LeftSystemPanelLayout>,
    pub left_weather_panel: Option<LeftWeatherPanelLayout>,
    pub right_controls_panel: Option<RightControlsPanelLayout>,
}

impl DockLayout {
    pub fn active_expanded_rect(&self, mode: DockExpandMode) -> Option<RectF> {
        match mode {
            DockExpandMode::LeftSystem => Some(self.left_stats_island),
            DockExpandMode::LeftWeather => Some(self.left_weather_island),
            DockExpandMode::RightControls => Some(self.right_controls_island),
            DockExpandMode::RightSettings => Some(self.right_settings_island),
            DockExpandMode::None => None,
        }
    }

    pub fn pill_center_x(&self) -> f32 {
        self.pill_slot.x + self.pill_slot.width * 0.5
    }
}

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

#[allow(clippy::too_many_arguments)]
pub fn compute_dock_layout(
    canvas_width: f32,
    canvas_height: f32,
    size: ShellSizePreset,
    scale_percent: u16,
    shape: ShellShapeProfile,
    bar_position: BarPosition,
    app_count: usize,
    separator_idx: Option<usize>,
    has_privacy_active: bool,
    live_pill_width_dip: f32,
    preview_anchor_x: Option<f32>,
    expand_mode: DockExpandMode,
    center_expand_mode: CenterDockExpandMode,
    cc_subview: ControlCenterSubView,
    cc_power_confirm: PendingPowerConfirm,
    mixer_visible_count: usize,
    subview_visible_count: usize,
    calendar_show_today: bool,
    morph: IslandMorphState,
    hide_offset_y: f32,
) -> DockLayout {
    let row_height = dock_resting_height(size, scale_percent);
    let gap = dock_island_gap(size);
    let (slot_size, icon_size) = dock_app_slot_and_icon_size(size, scale_percent);
    let unfold_down = bar_position.unfolds_downward();

    let base_y = if unfold_down {
        BOTTOM_DOCK_FLOATING_MARGIN_Y
    } else {
        (canvas_height - row_height - BOTTOM_DOCK_FLOATING_MARGIN_Y).max(0.0)
    };
    let row_y = if unfold_down {
        base_y - hide_offset_y
    } else {
        base_y + hide_offset_y
    };

    let pad_x = 10.0;
    let slot_gap = 4.0;
    let sep_w = if separator_idx.is_some() { 11.0 } else { 0.0 };

    let rest = dock_resting_island_widths(row_height, has_privacy_active);
    let rest_r = dock_island_radius(row_height, shape);

    let left_stats_expand = morph.left_stats_expand.clamp(0.0, 1.0);
    let left_weather_expand = morph.left_weather_expand.clamp(0.0, 1.0);
    let right_controls_expand = morph.right_controls_expand.clamp(0.0, 1.0);
    let right_settings_expand = morph.right_settings_expand.clamp(0.0, 1.0);

    let cur_stats_w = if morph.left_stats_width > 1.0 {
        morph.left_stats_width
    } else {
        rest.stats_w
    };
    let cur_stats_h = if morph.left_stats_height > 1.0 {
        morph.left_stats_height.max(row_height)
    } else {
        row_height
    };
    let cur_stats_r = if morph.left_stats_radius > 0.0 {
        morph.left_stats_radius
    } else {
        rest_r
    };

    let cur_weather_w = if morph.left_weather_width > 1.0 {
        morph.left_weather_width
    } else {
        rest.weather_w
    };
    let cur_weather_h = if morph.left_weather_height > 1.0 {
        morph.left_weather_height.max(row_height)
    } else {
        row_height
    };
    let cur_weather_r = if morph.left_weather_radius > 0.0 {
        morph.left_weather_radius
    } else {
        rest_r
    };

    let cur_controls_w = if morph.right_controls_width > 1.0 {
        morph.right_controls_width
    } else {
        rest.controls_w
    };
    let cur_controls_h = if morph.right_controls_height > 1.0 {
        morph.right_controls_height.max(row_height)
    } else {
        row_height
    };
    let cur_controls_r = if morph.right_controls_radius > 0.0 {
        morph.right_controls_radius
    } else {
        rest_r
    };

    let cur_settings_w = if morph.right_settings_width > 1.0 {
        morph.right_settings_width
    } else {
        rest.settings_w
    };
    let cur_settings_h = if morph.right_settings_height > 1.0 {
        morph.right_settings_height.max(row_height)
    } else {
        row_height
    };
    let cur_settings_r = if morph.right_settings_radius > 0.0 {
        morph.right_settings_radius
    } else {
        rest_r
    };

    // Anchor Y: Top locks top edge at `row_y` (grows downward); Bottom locks bottom edge (grows upward).
    let stats_y = if unfold_down {
        row_y
    } else {
        (row_y + row_height - cur_stats_h).max(4.0)
    };
    let weather_y = if unfold_down {
        row_y
    } else {
        (row_y + row_height - cur_weather_h).max(4.0)
    };
    let controls_y = if unfold_down {
        row_y
    } else {
        (row_y + row_height - cur_controls_h).max(4.0)
    };
    let settings_y = if unfold_down {
        row_y
    } else {
        (row_y + row_height - cur_settings_h).max(4.0)
    };

    let visible_slots = app_count.min(18);
    let center_natural_w = center_dock_resting_width(size, scale_percent, app_count, separator_idx);
    let center_expand = morph.center_expand.clamp(0.0, 1.0);
    let cur_center_w = if morph.center_width > 1.0 {
        morph.center_width
    } else {
        center_natural_w
    };
    let cur_center_h = if morph.center_height > 1.0 {
        morph.center_height.max(row_height)
    } else {
        row_height
    };
    let cur_center_r = if morph.center_radius > 0.0 {
        morph.center_radius
    } else {
        rest_r
    };
    let center_y = if unfold_down {
        row_y
    } else {
        (row_y + row_height - cur_center_h).max(4.0)
    };

    let edge_pad = 8.0;
    let pill_w = if live_pill_width_dip.is_finite() && live_pill_width_dip > 72.0 {
        live_pill_width_dip.clamp(120.0, 466.0)
    } else {
        188.0
    };
    let avail = (canvas_width - edge_pad * 2.0).max(320.0);
    let settings_w = cur_settings_w.min(avail);
    let stats_w = cur_stats_w.min((avail - pill_w - 220.0).max(120.0));
    let weather_w = cur_weather_w.min((avail - pill_w - 220.0).max(64.0));
    let controls_w = cur_controls_w.min((avail - pill_w - 220.0).max(140.0));
    let max_apps_w =
        (avail - stats_w - weather_w - pill_w - controls_w - settings_w - gap * 5.0).max(64.0);
    let cw = cur_center_w.min(max_apps_w);
    let total_w = stats_w + weather_w + pill_w + cw + controls_w + settings_w + gap * 5.0;
    let start_x = ((canvas_width - total_w) * 0.5).max(edge_pad);

    let left_stats_island = RectF {
        x: start_x,
        y: stats_y,
        width: stats_w,
        height: cur_stats_h,
    };
    let left_weather_island = RectF {
        x: left_stats_island.right() + gap,
        y: weather_y,
        width: weather_w,
        height: cur_weather_h,
    };
    let pill_slot = RectF {
        x: left_weather_island.right() + gap,
        y: row_y,
        width: pill_w,
        height: row_height,
    };
    let center_island = RectF {
        x: pill_slot.right() + gap,
        y: center_y,
        width: cw,
        height: cur_center_h,
    };
    let right_controls_x = center_island.right() + gap;
    let right_controls_island = RectF {
        x: right_controls_x,
        y: controls_y,
        width: controls_w,
        height: cur_controls_h,
    };
    let max_settings_x = (canvas_width - edge_pad - settings_w).max(edge_pad);
    let right_settings_island = RectF {
        x: (right_controls_island.right() + gap).min(max_settings_x),
        y: settings_y,
        width: settings_w,
        height: cur_settings_h,
    };

    // Resting sub-rects inside Left Stats capsule (`CPU + RAM + Privacy + Caffeine`).
    let cpu_w = RESTING_CPU_METRIC_WIDTH;
    let ram_w = RESTING_RAM_METRIC_WIDTH;
    let privacy_w = if has_privacy_active { 14.0 } else { 0.0 };
    let caff_w = 26.0;
    let rest_stats_y = if unfold_down {
        left_stats_island.y
    } else {
        left_stats_island.bottom() - row_height
    };
    let mut lx = left_stats_island.x + pad_x;
    let cpu_rect = RectF {
        x: lx,
        y: rest_stats_y,
        width: cpu_w,
        height: row_height,
    };
    lx += cpu_w + 4.0;
    let ram_rect = RectF {
        x: lx,
        y: rest_stats_y,
        width: ram_w,
        height: row_height,
    };
    let left_cpu_ram_hit = RectF {
        x: cpu_rect.x - 4.0,
        y: rest_stats_y + 4.0,
        width: (ram_rect.right() - cpu_rect.x) + 8.0,
        height: (row_height - 8.0).max(20.0),
    };
    lx += ram_w + 4.0;
    let privacy_dot = if has_privacy_active {
        let r = RectF {
            x: lx + 3.0,
            y: rest_stats_y + (row_height - 8.0) * 0.5,
            width: 8.0,
            height: 8.0,
        };
        lx += privacy_w;
        r
    } else {
        RectF::default()
    };
    let caff_btn_h = (row_height - 10.0).clamp(22.0, 28.0);
    let caffeine_btn = RectF {
        x: (left_stats_island.right() - pad_x - caff_w).max(lx),
        y: rest_stats_y + (row_height - caff_btn_h) * 0.5,
        width: caff_w,
        height: caff_btn_h,
    };

    // Resting sub-rect inside Left Weather capsule.
    let rest_weather_y = if unfold_down {
        left_weather_island.y
    } else {
        left_weather_island.bottom() - row_height
    };
    let weather_rect = RectF {
        x: left_weather_island.x + 6.0,
        y: rest_weather_y + 4.0,
        width: (left_weather_island.width - 12.0).max(20.0),
        height: (row_height - 8.0).max(20.0),
    };

    // Center [WinSearch Btn | divider | App Slots] symmetrically across resting and expanded widths.
    let available_w = (center_island.width - pad_x * 2.0).max(0.0);
    let mut fitted_slots = 0usize;
    let mut strip_width = slot_size;
    let mut cursor_w = slot_size + 9.0;
    for idx in 0..visible_slots {
        let extra_sep = if separator_idx == Some(idx) {
            sep_w
        } else {
            0.0
        };
        if cursor_w + extra_sep + slot_size > available_w + 0.5 {
            break;
        }
        cursor_w += extra_sep + slot_size;
        strip_width = cursor_w;
        fitted_slots += 1;
        cursor_w += slot_gap;
    }

    let strip_start_x = center_island.x + ((center_island.width - strip_width) * 0.5).max(pad_x);
    let mut app_slots = Vec::with_capacity(fitted_slots);
    let mut separator_x = None;
    let slot_y = row_y + (row_height - slot_size) * 0.5;
    let win_search_btn = RectF {
        x: strip_start_x,
        y: slot_y,
        width: slot_size,
        height: slot_size,
    };
    let win_search_divider_x = win_search_btn.right() + 4.5;
    let mut sx = win_search_btn.right() + 9.0;

    for idx in 0..fitted_slots {
        if separator_idx == Some(idx) {
            separator_x = Some(sx + 5.0);
            sx += sep_w;
        }
        app_slots.push(RectF {
            x: sx,
            y: slot_y,
            width: slot_size,
            height: slot_size,
        });
        sx += slot_size + slot_gap;
    }

    // Zero-gap vertical embedded body & horizontal hairline divider inside `center_island` for WinSearch / Alt+Tab.
    let (center_body_rect, center_divider_line) = if center_expand > 0.02
        && matches!(
            center_expand_mode,
            CenterDockExpandMode::WinSearch | CenterDockExpandMode::AltTab
        ) {
        let div_y = if unfold_down {
            row_y + row_height
        } else {
            row_y - 1.0
        };
        let body = if unfold_down {
            let top = div_y + 1.0;
            let h = (center_island.bottom() - 1.0 - top).max(0.0);
            RectF {
                x: center_island.x + 1.0,
                y: top,
                width: (center_island.width - 2.0).max(0.0),
                height: h,
            }
        } else {
            let top = center_island.y + 1.0;
            let h = (div_y - top).max(0.0);
            RectF {
                x: center_island.x + 1.0,
                y: top,
                width: (center_island.width - 2.0).max(0.0),
                height: h,
            }
        };
        let div_line = (
            center_island.x + 12.0,
            div_y,
            center_island.right() - 12.0,
            div_y,
        );
        (
            (body.width > 8.0 && body.height > 8.0).then_some(body),
            Some(div_line),
        )
    } else {
        (None, None)
    };

    // Resting sub-rects inside Right Controls capsule: Volume + Brightness + Wi-Fi/BT status icons.
    let rest_right_y = if unfold_down {
        right_controls_island.y
    } else {
        right_controls_island.bottom() - row_height
    };
    let ctrl_h = (row_height - 10.0).clamp(22.0, 30.0);
    let ctrl_y = rest_right_y + (row_height - ctrl_h) * 0.5;
    let vol_w = RESTING_VOLUME_WIDTH;
    let bright_w = RESTING_BRIGHTNESS_WIDTH;
    let status_icons_w = 38.0;

    let volume_btn = RectF {
        x: right_controls_island.x + pad_x,
        y: ctrl_y,
        width: vol_w,
        height: ctrl_h,
    };
    let brightness_btn = RectF {
        x: volume_btn.right() + 6.0,
        y: ctrl_y,
        width: bright_w,
        height: ctrl_h,
    };
    let right_status_btn = RectF {
        x: brightness_btn.right() + 6.0,
        y: ctrl_y,
        width: status_icons_w,
        height: ctrl_h,
    };

    // Hover Preview Card (mutually exclusive with expanded islands).
    let preview_card = if expand_mode == DockExpandMode::None {
        preview_anchor_x.map(|anchor_x| {
            let card_x = (anchor_x - HOVER_PREVIEW_CARD_WIDTH * 0.5).clamp(
                8.0,
                (canvas_width - HOVER_PREVIEW_CARD_WIDTH - 8.0).max(8.0),
            );
            let card_y = if unfold_down {
                (row_y + row_height + FLYOUT_GAP_Y)
                    .min((canvas_height - HOVER_PREVIEW_CARD_HEIGHT - 4.0).max(4.0))
            } else {
                (row_y - HOVER_PREVIEW_CARD_HEIGHT - FLYOUT_GAP_Y).max(4.0)
            };
            let card = RectF {
                x: card_x,
                y: card_y,
                width: HOVER_PREVIEW_CARD_WIDTH,
                height: HOVER_PREVIEW_CARD_HEIGHT,
            };
            let header = RectF {
                x: card.x + 10.0,
                y: card.y + 6.0,
                width: card.width - 20.0,
                height: 22.0,
            };
            let close_btn = RectF {
                x: header.right() - 20.0,
                y: header.y + 1.0,
                width: 20.0,
                height: 20.0,
            };
            let title = RectF {
                x: header.x,
                y: header.y,
                width: (header.width - 24.0).max(20.0),
                height: header.height,
            };
            let thumb_frame = RectF {
                x: card.x + 8.0,
                y: header.bottom() + 4.0,
                width: card.width - 16.0,
                height: (card.bottom() - 8.0 - (header.bottom() + 4.0)).max(40.0),
            };
            PreviewCardLayout {
                card,
                title,
                close_btn,
                thumb_frame,
            }
        })
    } else {
        None
    };

    let stats_settle =
        (1.0 - left_stats_expand) * MORPH_CONTENT_SETTLE_DIP * if unfold_down { -1.0 } else { 1.0 };
    let weather_settle = (1.0 - left_weather_expand)
        * MORPH_CONTENT_SETTLE_DIP
        * if unfold_down { -1.0 } else { 1.0 };
    let right_settle = (1.0 - right_controls_expand)
        * MORPH_CONTENT_SETTLE_DIP
        * if unfold_down { -1.0 } else { 1.0 };

    // In-place expanded LeftSystem panel inside `left_stats_island`.
    let left_system_panel = if expand_mode == DockExpandMode::LeftSystem && left_stats_expand > 0.05
    {
        let bounds = left_stats_island;
        let ix = bounds.x + 14.0;
        let iw = (bounds.width - 28.0).max(160.0);
        let mut cy = bounds.y + 14.0 + stats_settle;

        // Unified header bar (height 24): icon + title on left, Weather tab + Collapse on right.
        let collapse_btn = RectF {
            x: ix + iw - 24.0,
            y: cy,
            width: 24.0,
            height: 24.0,
        };
        let tab_weather_btn = RectF {
            x: collapse_btn.x - 6.0 - 62.0,
            y: cy + 1.0,
            width: 62.0,
            height: 22.0,
        };
        let header_title = RectF {
            x: ix + 20.0,
            y: cy,
            width: (tab_weather_btn.x - 8.0 - (ix + 20.0)).max(60.0),
            height: 24.0,
        };
        cy += 34.0;

        // 2 side-by-side recessed stat cards (CPU & Memory), height 62.
        let card_gap = 8.0;
        let card_w = (iw - card_gap) * 0.5;
        let cpu_card = RectF {
            x: ix,
            y: cy,
            width: card_w,
            height: 62.0,
        };
        let cpu_bar = RectF {
            x: cpu_card.x + 10.0,
            y: cpu_card.bottom() - 13.0,
            width: (cpu_card.width - 20.0).max(32.0),
            height: 5.0,
        };
        let ram_card = RectF {
            x: cpu_card.right() + card_gap,
            y: cy,
            width: card_w,
            height: 62.0,
        };
        let ram_bar = RectF {
            x: ram_card.x + 10.0,
            y: ram_card.bottom() - 13.0,
            width: (ram_card.width - 20.0).max(32.0),
            height: 5.0,
        };
        cy += 72.0;

        // Top Processes header + right-aligned Task Manager pill + 5 rows.
        let tm_w = 96.0;
        let task_manager_btn = RectF {
            x: ix + iw - tm_w,
            y: cy - 1.0,
            width: tm_w,
            height: 18.0,
        };
        let proc_header = RectF {
            x: ix,
            y: cy,
            width: (task_manager_btn.x - 8.0 - ix).max(80.0),
            height: 16.0,
        };
        cy += 18.0;
        let mut proc_rows = Vec::with_capacity(5);
        for _ in 0..5 {
            proc_rows.push(RectF {
                x: ix,
                y: cy,
                width: iw,
                height: 19.0,
            });
            cy += 20.0;
        }
        cy += 12.0;

        // Footer: Mic chip + Cam chip on left, Keep Awake button on right (height 26).
        let caffeine_btn = RectF {
            x: ix + iw - 92.0,
            y: cy,
            width: 92.0,
            height: 26.0,
        };
        let mic_chip = RectF {
            x: ix,
            y: cy + 1.0,
            width: 78.0,
            height: 24.0,
        };
        let cam_chip = RectF {
            x: mic_chip.right() + 6.0,
            y: cy + 1.0,
            width: 78.0,
            height: 24.0,
        };

        Some(LeftSystemPanelLayout {
            bounds,
            header_title,
            tab_weather_btn,
            collapse_btn,
            cpu_card,
            cpu_bar,
            ram_card,
            ram_bar,
            proc_header,
            task_manager_btn,
            proc_rows,
            mic_chip,
            cam_chip,
            caffeine_btn,
        })
    } else {
        None
    };

    // In-place expanded LeftWeather panel (Weather Compact Hero + Interactive Mini Calendar).
    let left_weather_panel =
        if expand_mode == DockExpandMode::LeftWeather && left_weather_expand > 0.05 {
            let bounds = left_weather_island;
            let ix = bounds.x + 14.0;
            let iw = (bounds.width - 28.0).max(160.0);
            let mut cy = bounds.y + 14.0 + weather_settle;

            // Header bar: map-pin + city | System pill + Refresh + Collapse.
            let collapse_btn = RectF {
                x: ix + iw - 24.0,
                y: cy,
                width: 24.0,
                height: 24.0,
            };
            let refresh_btn = RectF {
                x: collapse_btn.x - 6.0 - 24.0,
                y: cy,
                width: 24.0,
                height: 24.0,
            };
            let tab_system_btn = RectF {
                x: refresh_btn.x - 6.0 - 56.0,
                y: cy + 1.0,
                width: 56.0,
                height: 22.0,
            };
            let header_city = RectF {
                x: ix + 18.0,
                y: cy,
                width: (tab_system_btn.x - 6.0 - (ix + 18.0)).max(60.0),
                height: 24.0,
            };
            cy += 32.0;

            // Compact weather hero (temperature + condition + weather icon + compact detail strip).
            let icon_rect = RectF {
                x: ix + iw - 44.0,
                y: cy + 2.0,
                width: 44.0,
                height: 44.0,
            };
            let temp_rect = RectF {
                x: ix,
                y: cy,
                width: (icon_rect.x - 10.0 - ix).max(80.0),
                height: 30.0,
            };
            let condition_rect = RectF {
                x: ix,
                y: cy + 31.0,
                width: (icon_rect.x - 10.0 - ix).max(80.0),
                height: 16.0,
            };
            let detail_rect = RectF {
                x: ix,
                y: cy + 52.0,
                width: iw,
                height: 20.0,
            };
            cy += 78.0;

            let calendar_divider_y = cy + 4.0;
            cy += 12.0;

            // Today full date header (e.g. "Sunday, 27 December 2026").
            let calendar_today_header = RectF {
                x: ix,
                y: cy,
                width: iw,
                height: 18.0,
            };
            cy += 22.0;

            // Month navigation row: "December 2026" on left, [Today] [<] [>] on right.
            let calendar_next_btn = RectF {
                x: ix + iw - 24.0,
                y: cy,
                width: 24.0,
                height: 24.0,
            };
            let calendar_prev_btn = RectF {
                x: calendar_next_btn.x - 4.0 - 24.0,
                y: cy,
                width: 24.0,
                height: 24.0,
            };
            let calendar_today_btn = if calendar_show_today {
                Some(RectF {
                    x: calendar_prev_btn.x - 6.0 - 46.0,
                    y: cy + 1.0,
                    width: 46.0,
                    height: 22.0,
                })
            } else {
                None
            };
            let nav_left_limit = calendar_today_btn
                .map(|r| r.x - 6.0)
                .unwrap_or(calendar_prev_btn.x - 6.0);
            let calendar_month_label = RectF {
                x: ix,
                y: cy,
                width: (nav_left_limit - ix).max(80.0),
                height: 24.0,
            };
            cy += 28.0;

            // 7 weekday header columns ("Mo Tu We Th Fr Sa Su").
            let col_w = iw / 7.0;
            let mut calendar_weekday_rects = [RectF::default(); 7];
            for (c, slot) in calendar_weekday_rects.iter_mut().enumerate() {
                *slot = RectF {
                    x: ix + (c as f32) * col_w,
                    y: cy,
                    width: col_w,
                    height: 16.0,
                };
            }
            cy += 18.0;

            // 6 x 7 day cells (ends at y + 360 -> 16 DIP bottom padding inside 376 DIP panel).
            let cell_h = 26.0;
            let mut calendar_day_rects = Vec::with_capacity(42);
            for row in 0..6 {
                let ry = cy + (row as f32) * cell_h;
                for col in 0..7 {
                    calendar_day_rects.push(RectF {
                        x: ix + (col as f32) * col_w,
                        y: ry,
                        width: col_w,
                        height: cell_h,
                    });
                }
            }

            Some(LeftWeatherPanelLayout {
                bounds,
                header_city,
                tab_system_btn,
                refresh_btn,
                collapse_btn,
                icon_rect,
                temp_rect,
                condition_rect,
                detail_rect,
                calendar_divider_y,
                calendar_today_header,
                calendar_month_label,
                calendar_prev_btn,
                calendar_today_btn,
                calendar_next_btn,
                calendar_weekday_rects,
                calendar_day_rects,
            })
        } else {
            None
        };

    // In-place expanded RightControls panel inside `right_controls_island`.
    let right_controls_panel =
        if expand_mode == DockExpandMode::RightControls && right_controls_expand > 0.05 {
            let bounds = right_controls_island;
            let ix = bounds.x + 14.0;
            let iw = (bounds.width - 28.0).max(200.0);
            let mut cy = bounds.y + 14.0 + right_settle;

            let collapse_btn = RectF {
                x: ix + iw - 24.0,
                y: cy,
                width: 24.0,
                height: 24.0,
            };

            if cc_subview != ControlCenterSubView::Main {
                let subview_back = RectF {
                    x: ix,
                    y: cy,
                    width: 60.0,
                    height: 24.0,
                };
                let subview_scan = RectF {
                    x: collapse_btn.x - 6.0 - 52.0,
                    y: cy,
                    width: 52.0,
                    height: 24.0,
                };
                let subview_title = RectF {
                    x: subview_back.right() + 8.0,
                    y: cy,
                    width: (subview_scan.x - 8.0 - (subview_back.right() + 8.0)).max(60.0),
                    height: 24.0,
                };
                cy += 36.0;
                let row_count = subview_visible_count.min(6);
                let mut subview_rows = Vec::with_capacity(row_count);
                for _ in 0..row_count {
                    subview_rows.push(RectF {
                        x: ix,
                        y: cy,
                        width: iw,
                        height: 36.0,
                    });
                    cy += 40.0;
                }
                Some(RightControlsPanelLayout {
                    bounds,
                    subview: cc_subview,
                    header_title: subview_title,
                    collapse_btn,
                    subview_back,
                    subview_title,
                    subview_scan,
                    subview_rows,
                    ..Default::default()
                })
            } else {
                // Header bar: Control Center | Mic Mute pill + Settings gear + Collapse.
                let settings_btn = RectF {
                    x: collapse_btn.x - 6.0 - 24.0,
                    y: cy,
                    width: 24.0,
                    height: 24.0,
                };
                let mic_toggle = RectF {
                    x: settings_btn.x - 6.0 - 62.0,
                    y: cy,
                    width: 62.0,
                    height: 24.0,
                };
                let header_title = RectF {
                    x: ix + 20.0,
                    y: cy,
                    width: (mic_toggle.x - 8.0 - (ix + 20.0)).max(80.0),
                    height: 24.0,
                };
                cy += 34.0;

                // Row 1: Two spacious Quick Setting Tiles (Wi-Fi split + Bluetooth split), height 44.
                let tile_h = 44.0;
                let tile_gap = 8.0;
                let tile_w = (iw - tile_gap) * 0.5;
                let chev_w = 24.0;

                let wifi_toggle = RectF {
                    x: ix,
                    y: cy,
                    width: (tile_w - chev_w).max(60.0),
                    height: tile_h,
                };
                let wifi_expand = RectF {
                    x: wifi_toggle.right(),
                    y: cy,
                    width: chev_w,
                    height: tile_h,
                };
                let bt_toggle = RectF {
                    x: wifi_expand.right() + tile_gap,
                    y: cy,
                    width: (tile_w - chev_w).max(60.0),
                    height: tile_h,
                };
                let bt_expand = RectF {
                    x: bt_toggle.right(),
                    y: cy,
                    width: chev_w,
                    height: tile_h,
                };
                cy += tile_h + 12.0;

                // Row 2: Master Volume slider (height 32, aligned icon column + clickable output chip).
                let vol_mute_btn = RectF {
                    x: ix,
                    y: cy + 3.0,
                    width: 26.0,
                    height: 26.0,
                };
                let slider_x = vol_mute_btn.right() + 10.0;
                let slider_w = (ix + iw - slider_x).max(100.0);
                let vol_label_w = 48.0;
                let vol_val_w = 42.0;
                let vol_label = RectF {
                    x: slider_x,
                    y: cy,
                    width: vol_label_w,
                    height: 15.0,
                };
                let vol_value = RectF {
                    x: slider_x + slider_w - vol_val_w,
                    y: cy,
                    width: vol_val_w,
                    height: 15.0,
                };
                let chip_x = vol_label.right() + 6.0;
                let chip_w = (vol_value.x - 6.0 - chip_x).max(60.0);
                let vol_output_chip = RectF {
                    x: chip_x,
                    y: cy - 1.5,
                    width: chip_w,
                    height: 18.0,
                };
                let vol_slider_track = RectF {
                    x: slider_x,
                    y: cy + 20.5,
                    width: slider_w,
                    height: 5.0,
                };
                let vol_slider_hit = vol_slider_track.inflated(6.0, 9.0);
                cy += 40.0;

                // Row 3: Brightness slider (aligned with Volume icon and slider_x).
                let bright_icon_rect = RectF {
                    x: ix,
                    y: cy + 3.0,
                    width: 26.0,
                    height: 26.0,
                };
                let bright_label = RectF {
                    x: slider_x,
                    y: cy,
                    width: slider_w - 46.0,
                    height: 15.0,
                };
                let bright_value = RectF {
                    x: slider_x + slider_w - 46.0,
                    y: cy,
                    width: 46.0,
                    height: 15.0,
                };
                let bright_slider_track = RectF {
                    x: slider_x,
                    y: cy + 20.5,
                    width: slider_w,
                    height: 5.0,
                };
                let bright_slider_hit = bright_slider_track.inflated(6.0, 9.0);
                cy += 44.0;

                // Row 4: Per-App Audio Mixer (strictly locked 4-column grid).
                let mixer_header = RectF {
                    x: ix,
                    y: cy,
                    width: iw,
                    height: 16.0,
                };
                cy += 20.0;
                let vis_mixer = mixer_visible_count.clamp(1, 3);
                let mut mixer_rows = Vec::with_capacity(mixer_visible_count.min(3));
                let col_icon_w = 24.0;
                let col_name_x = ix + col_icon_w + 6.0;
                let col_name_w = 102.0;
                let col_pct_w = 36.0;
                let col_pct_x = ix + iw - col_pct_w;
                let col_slider_x = col_name_x + col_name_w + 6.0;
                let col_slider_w = (col_pct_x - 6.0 - col_slider_x).max(60.0);

                for i in 0..mixer_visible_count.min(3) {
                    let ry = cy + (i as f32) * RIGHT_CONTROLS_MIXER_ROW_HEIGHT;
                    let mute_btn = RectF {
                        x: ix,
                        y: ry + 3.0,
                        width: col_icon_w,
                        height: 24.0,
                    };
                    let name_rect = RectF {
                        x: col_name_x,
                        y: ry + 2.0,
                        width: col_name_w,
                        height: 26.0,
                    };
                    let pct_rect = RectF {
                        x: col_pct_x,
                        y: ry + 2.0,
                        width: col_pct_w,
                        height: 26.0,
                    };
                    let slider_track = RectF {
                        x: col_slider_x,
                        y: ry + 12.5,
                        width: col_slider_w,
                        height: 5.0,
                    };
                    let slider_hit = slider_track.inflated(5.0, 9.0);
                    mixer_rows.push(MixerRowLayout {
                        mute_btn,
                        name_rect,
                        slider_track,
                        slider_hit,
                        pct_rect,
                    });
                }
                cy += (vis_mixer as f32) * RIGHT_CONTROLS_MIXER_ROW_HEIGHT + 12.0;

                // Row 5: Semantic Power Menu (or inline two-step confirm), height 30.
                let p_h = 30.0;
                let (
                    power_lock,
                    power_sleep,
                    power_restart,
                    power_shutdown,
                    power_confirm_label,
                    power_confirm_yes,
                    power_confirm_cancel,
                ) = if cc_power_confirm == PendingPowerConfirm::None {
                    // Proportional widths prevent truncation on "Shut down" and "Restart".
                    let gap = 6.0;
                    let avail = (iw - gap * 3.0).max(260.0);
                    let w_lock = (avail * 0.205).round();
                    let w_sleep = (avail * 0.215).round();
                    let w_restart = (avail * 0.255).round();
                    let w_shutdown = (avail - w_lock - w_sleep - w_restart).max(86.0);
                    let r0 = RectF {
                        x: ix,
                        y: cy,
                        width: w_lock,
                        height: p_h,
                    };
                    let r1 = RectF {
                        x: r0.right() + gap,
                        y: cy,
                        width: w_sleep,
                        height: p_h,
                    };
                    let r2 = RectF {
                        x: r1.right() + gap,
                        y: cy,
                        width: w_restart,
                        height: p_h,
                    };
                    let r3 = RectF {
                        x: r2.right() + gap,
                        y: cy,
                        width: w_shutdown,
                        height: p_h,
                    };
                    (
                        r0,
                        r1,
                        r2,
                        r3,
                        RectF::default(),
                        RectF::default(),
                        RectF::default(),
                    )
                } else {
                    let cancel_w = 60.0;
                    let yes_w = 68.0;
                    let cancel = RectF {
                        x: ix + iw - cancel_w,
                        y: cy,
                        width: cancel_w,
                        height: p_h,
                    };
                    let yes = RectF {
                        x: cancel.x - 6.0 - yes_w,
                        y: cy,
                        width: yes_w,
                        height: p_h,
                    };
                    let lbl = RectF {
                        x: ix,
                        y: cy,
                        width: (yes.x - 6.0 - ix).max(80.0),
                        height: p_h,
                    };
                    (
                        RectF::default(),
                        RectF::default(),
                        RectF::default(),
                        RectF::default(),
                        lbl,
                        yes,
                        cancel,
                    )
                };

                Some(RightControlsPanelLayout {
                    bounds,
                    subview: ControlCenterSubView::Main,
                    header_title,
                    collapse_btn,
                    wifi_toggle,
                    wifi_expand,
                    bt_toggle,
                    bt_expand,
                    mic_toggle,
                    settings_btn,
                    vol_mute_btn,
                    vol_label,
                    vol_output_chip,
                    vol_value,
                    vol_slider_track,
                    vol_slider_hit,
                    bright_icon_rect,
                    bright_label,
                    bright_value,
                    bright_slider_track,
                    bright_slider_hit,
                    mixer_header,
                    mixer_rows,
                    power_lock,
                    power_sleep,
                    power_restart,
                    power_shutdown,
                    power_confirm_label,
                    power_confirm_yes,
                    power_confirm_cancel,
                    ..Default::default()
                })
            }
        } else {
            None
        };

    let idle_indicator_rect = RectF {
        x: ((canvas_width - IDLE_INDICATOR_WIDTH_DIP) * 0.5).max(8.0),
        y: if unfold_down {
            3.0
        } else {
            (canvas_height - 3.0 - IDLE_INDICATOR_HEIGHT_DIP).max(0.0)
        },
        width: IDLE_INDICATOR_WIDTH_DIP,
        height: IDLE_INDICATOR_HEIGHT_DIP,
    };
    let idle_reveal_strip = RectF {
        x: 0.0,
        y: if unfold_down {
            0.0
        } else {
            (canvas_height - IDLE_REVEAL_STRIP_HEIGHT_DIP).max(0.0)
        },
        width: canvas_width,
        height: IDLE_REVEAL_STRIP_HEIGHT_DIP,
    };

    DockLayout {
        bar_position,
        row_y,
        row_height,
        left_stats_island,
        left_stats_radius: cur_stats_r,
        left_stats_expand_progress: left_stats_expand,
        left_weather_island,
        left_weather_radius: cur_weather_r,
        left_weather_expand_progress: left_weather_expand,
        left_cpu_ram_hit,
        cpu_rect,
        ram_rect,
        weather_rect,
        privacy_dot,
        caffeine_btn,
        center_island,
        center_radius: cur_center_r,
        center_expand_progress: center_expand,
        center_body_rect,
        center_divider_line,
        win_search_btn,
        win_search_divider_x,
        app_slots,
        icon_size,
        separator_x,
        right_controls_island,
        right_controls_radius: cur_controls_r,
        right_controls_expand_progress: right_controls_expand,
        right_settings_island,
        right_settings_radius: cur_settings_r,
        right_settings_expand_progress: right_settings_expand,
        volume_btn,
        brightness_btn,
        right_status_btn,
        pill_slot,
        idle_indicator_rect,
        idle_reveal_strip,
        preview_card,
        left_system_panel,
        left_weather_panel,
        right_controls_panel,
    }
}

/// Computes physical-pixel HRGN rects for `BottomDockHost`'s `SetWindowRgn`.
/// Excludes transparent gaps and the `TopPillHost` slot to preserve cross-process click-through.
pub fn compute_dock_region_rects(
    layout: &DockLayout,
    shape: ShellShapeProfile,
    fullscreen_hidden: bool,
    idle_hidden: bool,
    preview_open: bool,
    scale: f32,
) -> Vec<RegionRect> {
    if fullscreen_hidden {
        return Vec::new();
    }
    if idle_hidden {
        let mut out = Vec::with_capacity(1);
        if let Some(r) = RegionRect::from_logical(layout.idle_reveal_strip, 0, 0.0, scale) {
            out.push(r);
        }
        return out;
    }
    let mut rects = Vec::with_capacity(7);
    let _ = shape;

    for (island, corner_r) in [
        (layout.left_stats_island, layout.left_stats_radius),
        (layout.left_weather_island, layout.left_weather_radius),
        (layout.center_island, layout.center_radius),
        (layout.right_controls_island, layout.right_controls_radius),
        (layout.right_settings_island, layout.right_settings_radius),
    ] {
        if let Some(r) = RegionRect::from_logical(island, WINDOW_REGION_MARGIN_PX, corner_r, scale)
        {
            rects.push(r);
        }
    }

    if preview_open {
        if let Some(ref preview) = layout.preview_card {
            if let Some(r) =
                RegionRect::from_logical(preview.card, WINDOW_REGION_MARGIN_PX, 12.0, scale)
            {
                rects.push(r);
            }
            let bridge_y1 = if preview.card.y > layout.center_island.bottom() {
                preview.card.y
            } else {
                layout.center_island.y
            };
            let bridge_top = if preview.card.y > layout.center_island.bottom() {
                layout.center_island.bottom()
            } else {
                preview.card.bottom()
            };
            let bridge_h = (bridge_y1 - bridge_top).max(0.0);
            if bridge_h > 0.5 {
                let bx0 = preview.card.x.max(layout.center_island.x);
                let bx1 = preview.card.right().min(layout.center_island.right());
                let bridge = RectF {
                    x: bx0,
                    y: bridge_top,
                    width: (bx1 - bx0).max(24.0),
                    height: bridge_h,
                };
                if let Some(r) = RegionRect::from_logical(bridge, 1, 0.0, scale) {
                    rects.push(r);
                }
            }
        }
    }

    rects
}

/// Precision `WM_NCHITTEST` target resolution: returns `Outside` (`HTTRANSPARENT`) in all gaps
/// between islands, in the `TopPillHost` slot, and outside morphed capsules / preview cards.
pub fn hit_test_dock_point(layout: &DockLayout, lx: f32, ly: f32) -> DockHitTarget {
    if let Some(ref sys) = layout.left_system_panel {
        if sys.collapse_btn.contains(lx, ly) {
            return DockHitTarget::PanelCollapseButton;
        }
        if sys.tab_weather_btn.contains(lx, ly) {
            return DockHitTarget::LeftTabWeather;
        }
        if sys.task_manager_btn.contains(lx, ly) {
            return DockHitTarget::LeftSystemTaskManagerButton;
        }
        if sys.caffeine_btn.contains(lx, ly) {
            return DockHitTarget::LeftSystemCaffeineButton;
        }
        if sys.bounds.contains(lx, ly) {
            return DockHitTarget::LeftStatsIslandBody;
        }
    }

    if let Some(ref wx) = layout.left_weather_panel {
        if wx.collapse_btn.contains(lx, ly) {
            return DockHitTarget::PanelCollapseButton;
        }
        if wx.tab_system_btn.contains(lx, ly) {
            return DockHitTarget::LeftTabSystem;
        }
        if wx.refresh_btn.contains(lx, ly) {
            return DockHitTarget::LeftWeatherRefreshButton;
        }
        if wx.calendar_prev_btn.contains(lx, ly) {
            return DockHitTarget::CalendarPrevMonth;
        }
        if wx.calendar_next_btn.contains(lx, ly) {
            return DockHitTarget::CalendarNextMonth;
        }
        if let Some(today_btn) = wx.calendar_today_btn {
            if today_btn.contains(lx, ly) {
                return DockHitTarget::CalendarToday;
            }
        }
        for (idx, cell) in wx.calendar_day_rects.iter().enumerate() {
            if cell.contains(lx, ly) {
                return DockHitTarget::CalendarDay(idx);
            }
        }
        if wx.bounds.contains(lx, ly) {
            return DockHitTarget::LeftWeatherIslandBody;
        }
    }

    if let Some(ref ctrl) = layout.right_controls_panel {
        if ctrl.collapse_btn.contains(lx, ly) {
            return DockHitTarget::PanelCollapseButton;
        }
        if ctrl.subview != ControlCenterSubView::Main {
            if ctrl.subview_back.contains(lx, ly) {
                return DockHitTarget::CcSubViewBack;
            }
            if ctrl.subview_scan.width > 0.0 && ctrl.subview_scan.contains(lx, ly) {
                return DockHitTarget::CcSubViewScan;
            }
            for (idx, row) in ctrl.subview_rows.iter().enumerate() {
                if row.contains(lx, ly) {
                    return DockHitTarget::CcSubViewRow(idx);
                }
            }
            if ctrl.bounds.contains(lx, ly) {
                return DockHitTarget::RightControlsIslandBody;
            }
        } else {
            if ctrl.wifi_toggle.contains(lx, ly) {
                return DockHitTarget::CcWifiToggle;
            }
            if ctrl.wifi_expand.contains(lx, ly) {
                return DockHitTarget::CcWifiExpand;
            }
            if ctrl.bt_toggle.contains(lx, ly) {
                return DockHitTarget::CcBtToggle;
            }
            if ctrl.bt_expand.contains(lx, ly) {
                return DockHitTarget::CcBtExpand;
            }
            if ctrl.mic_toggle.contains(lx, ly) {
                return DockHitTarget::CcMicToggle;
            }
            if ctrl.settings_btn.contains(lx, ly) {
                return DockHitTarget::CcSettingsButton;
            }
            if ctrl.vol_mute_btn.contains(lx, ly) {
                return DockHitTarget::RightControlsMuteButton;
            }
            if ctrl.vol_output_chip.contains(lx, ly) {
                return DockHitTarget::CcAudioOutputChip;
            }
            if ctrl.vol_slider_hit.contains(lx, ly) {
                return DockHitTarget::RightControlsVolumeSlider;
            }
            if ctrl.bright_slider_hit.contains(lx, ly) {
                return DockHitTarget::RightControlsBrightnessSlider;
            }
            for (idx, row) in ctrl.mixer_rows.iter().enumerate() {
                if row.mute_btn.contains(lx, ly) {
                    return DockHitTarget::CcAppMute(idx);
                }
                if row.slider_hit.contains(lx, ly) {
                    return DockHitTarget::CcAppSlider(idx);
                }
            }
            if ctrl.power_confirm_yes.width > 0.0 && ctrl.power_confirm_yes.contains(lx, ly) {
                return DockHitTarget::CcPowerConfirmYes;
            }
            if ctrl.power_confirm_cancel.width > 0.0 && ctrl.power_confirm_cancel.contains(lx, ly) {
                return DockHitTarget::CcPowerConfirmCancel;
            }
            if ctrl.power_lock.width > 0.0 && ctrl.power_lock.contains(lx, ly) {
                return DockHitTarget::CcPowerLock;
            }
            if ctrl.power_sleep.width > 0.0 && ctrl.power_sleep.contains(lx, ly) {
                return DockHitTarget::CcPowerSleep;
            }
            if ctrl.power_restart.width > 0.0 && ctrl.power_restart.contains(lx, ly) {
                return DockHitTarget::CcPowerRestart;
            }
            if ctrl.power_shutdown.width > 0.0 && ctrl.power_shutdown.contains(lx, ly) {
                return DockHitTarget::CcPowerShutdown;
            }
            if ctrl.bounds.contains(lx, ly) {
                return DockHitTarget::RightControlsIslandBody;
            }
        }
    }

    if let Some(ref preview) = layout.preview_card {
        if preview.close_btn.contains(lx, ly) {
            return DockHitTarget::PreviewCloseButton;
        }
        if preview.card.contains(lx, ly) {
            return DockHitTarget::PreviewCardBody;
        }
    }

    if layout.left_stats_expand_progress <= 0.05 {
        if layout.caffeine_btn.contains(lx, ly) {
            return DockHitTarget::LeftCaffeineHit;
        }
        if layout.left_cpu_ram_hit.contains(lx, ly) {
            return DockHitTarget::LeftCpuRamHit;
        }
    }
    if layout.left_stats_island.contains(lx, ly) {
        return DockHitTarget::LeftStatsIslandBody;
    }

    if layout.left_weather_expand_progress <= 0.05 && layout.weather_rect.contains(lx, ly) {
        return DockHitTarget::LeftWeatherHit;
    }
    if layout.left_weather_island.contains(lx, ly) {
        return DockHitTarget::LeftWeatherIslandBody;
    }

    if layout.win_search_btn.contains(lx, ly) {
        return DockHitTarget::WinSearchButton;
    }
    for (idx, slot) in layout.app_slots.iter().enumerate() {
        if slot.contains(lx, ly) {
            return DockHitTarget::AppSlot(idx);
        }
    }
    if layout.center_island.contains(lx, ly) {
        return DockHitTarget::CenterIslandBody;
    }

    if layout.right_controls_expand_progress <= 0.05 {
        if layout.volume_btn.contains(lx, ly) {
            return DockHitTarget::RightVolumeHit;
        }
        if layout.brightness_btn.contains(lx, ly) {
            return DockHitTarget::RightBrightnessHit;
        }
        if layout.right_status_btn.contains(lx, ly) {
            return DockHitTarget::RightStatusHit;
        }
    }
    if layout.right_controls_island.contains(lx, ly) {
        return DockHitTarget::RightControlsIslandBody;
    }

    if layout.right_settings_island.contains(lx, ly) {
        return DockHitTarget::OpenSettings;
    }

    DockHitTarget::Outside
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock_state::BOTTOM_DOCK_CANVAS_HEIGHT;

    fn resting_morph(privacy: bool) -> IslandMorphState {
        let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
            DockExpandMode::None,
            ControlCenterSubView::Main,
            0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            privacy,
            1920.0,
            440.0,
        );
        IslandMorphState {
            left_stats_expand: 0.0,
            left_stats_width: sw,
            left_stats_height: sh,
            left_stats_radius: sr,
            left_weather_expand: 0.0,
            left_weather_width: ww,
            left_weather_height: wh,
            left_weather_radius: wr,
            right_controls_expand: 0.0,
            right_controls_width: rw,
            right_controls_height: rh,
            right_controls_radius: rr,
            ..Default::default()
        }
    }

    #[test]
    fn split_five_capsules_hit_targets_and_transparent_click_through_gaps() {
        let morph = resting_morph(true);
        let gap = dock_island_gap(ShellSizePreset::Default);
        for pos in [BarPosition::Top, BarPosition::Bottom] {
            let layout = compute_dock_layout(
                1920.0,
                440.0,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                pos,
                4,
                Some(2),
                true,
                188.0,
                None,
                DockExpandMode::None,
                CenterDockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                false,
                morph,
                0.0,
            );
            let mid_y = layout.row_y + layout.row_height * 0.5;

            // All 5 inter-capsule gaps and the TopPill slot must be Outside (click-through).
            let gap_xs = [
                layout.left_stats_island.right() + gap * 0.5,
                layout.left_weather_island.right() + gap * 0.5,
                layout.pill_center_x(),
                layout.pill_slot.right() + gap * 0.5,
                layout.center_island.right() + gap * 0.5,
                layout.right_controls_island.right() + gap * 0.5,
            ];
            for gx in gap_xs {
                assert_eq!(
                    hit_test_dock_point(&layout, gx, mid_y),
                    DockHitTarget::Outside,
                    "Gap at x={gx} must be click-through"
                );
            }

            // HRGN must contain all 5 BottomDockHost capsules and exclude all gaps + pill_slot.
            let rects = compute_dock_region_rects(
                &layout,
                ShellShapeProfile::Pill,
                false,
                false,
                false,
                1.0,
            );
            assert_eq!(rects.len(), 5);
            for capsule in [
                layout.left_stats_island,
                layout.left_weather_island,
                layout.center_island,
                layout.right_controls_island,
                layout.right_settings_island,
            ] {
                let cx = (capsule.x + capsule.width * 0.5) as i32;
                let cy = (capsule.y + capsule.height * 0.5) as i32;
                assert!(rects.iter().any(|r| r.contains_px(cx, cy)));
            }
            for gx in gap_xs {
                assert!(
                    !rects.iter().any(|r| r.contains_px(gx as i32, mid_y as i32)),
                    "HRGN must exclude gap/pill at x={gx}"
                );
            }

            assert_eq!(
                hit_test_dock_point(
                    &layout,
                    layout.left_cpu_ram_hit.x + 8.0,
                    layout.left_cpu_ram_hit.y + 8.0
                ),
                DockHitTarget::LeftCpuRamHit
            );
            assert_eq!(
                hit_test_dock_point(
                    &layout,
                    layout.weather_rect.x + 8.0,
                    layout.weather_rect.y + 8.0
                ),
                DockHitTarget::LeftWeatherHit
            );
            assert_eq!(
                hit_test_dock_point(
                    &layout,
                    layout.caffeine_btn.x + 5.0,
                    layout.caffeine_btn.y + 5.0
                ),
                DockHitTarget::LeftCaffeineHit
            );
            assert_eq!(
                hit_test_dock_point(
                    &layout,
                    layout.volume_btn.x + 8.0,
                    layout.volume_btn.y + 8.0
                ),
                DockHitTarget::RightVolumeHit
            );
            assert_eq!(
                hit_test_dock_point(
                    &layout,
                    layout.brightness_btn.x + 8.0,
                    layout.brightness_btn.y + 8.0
                ),
                DockHitTarget::RightBrightnessHit
            );
            assert_eq!(
                hit_test_dock_point(
                    &layout,
                    layout.right_status_btn.x + 8.0,
                    layout.right_status_btn.y + 8.0
                ),
                DockHitTarget::RightStatusHit
            );
            assert_eq!(
                hit_test_dock_point(
                    &layout,
                    layout.win_search_btn.x + layout.win_search_btn.width * 0.5,
                    layout.win_search_btn.y + layout.win_search_btn.height * 0.5
                ),
                DockHitTarget::WinSearchButton
            );
            assert!(
                layout.win_search_divider_x > layout.win_search_btn.right()
                    && layout.win_search_divider_x < layout.app_slots[0].x
            );
            assert_eq!(
                hit_test_dock_point(
                    &layout,
                    layout.right_settings_island.x + layout.right_settings_island.width * 0.5,
                    layout.right_settings_island.y + layout.right_settings_island.height * 0.5
                ),
                DockHitTarget::OpenSettings
            );
        }
    }

    #[test]
    fn in_place_morph_anchors_bottom_upward_and_top_downward_without_overlap() {
        let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
            DockExpandMode::LeftSystem,
            ControlCenterSubView::Main,
            0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            false,
            1920.0,
            440.0,
        );
        let bot = compute_dock_layout(
            1920.0,
            440.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            BarPosition::Bottom,
            6,
            None,
            false,
            188.0,
            None,
            DockExpandMode::LeftSystem,
            CenterDockExpandMode::None,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            0,
            0,
            false,
            IslandMorphState {
                left_stats_expand: 1.0,
                left_stats_width: sw,
                left_stats_height: sh,
                left_stats_radius: sr,
                left_weather_expand: 0.0,
                left_weather_width: ww,
                left_weather_height: wh,
                left_weather_radius: wr,
                right_controls_expand: 0.0,
                right_controls_width: rw,
                right_controls_height: rh,
                right_controls_radius: rr,
                ..Default::default()
            },
            0.0,
        );
        assert!((bot.left_stats_island.bottom() - (bot.row_y + bot.row_height)).abs() < 0.5);
        assert!(bot.left_stats_island.y < bot.row_y);
        assert!(bot.left_stats_island.right() < bot.left_weather_island.x);
        assert!((bot.left_weather_island.height - bot.row_height).abs() < 0.5);
        assert!(bot.left_system_panel.is_some());
        assert!(bot.left_weather_panel.is_none());

        let ((sw2, sh2, sr2), (ww2, wh2, wr2), (rw2, rh2, rr2)) = dock_target_island_metrics(
            DockExpandMode::LeftWeather,
            ControlCenterSubView::Main,
            0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            false,
            1920.0,
            440.0,
        );
        let top = compute_dock_layout(
            1920.0,
            440.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            BarPosition::Top,
            6,
            None,
            false,
            200.0,
            None,
            DockExpandMode::LeftWeather,
            CenterDockExpandMode::None,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            0,
            0,
            false,
            IslandMorphState {
                left_stats_expand: 0.0,
                left_stats_width: sw2,
                left_stats_height: sh2,
                left_stats_radius: sr2,
                left_weather_expand: 1.0,
                left_weather_width: ww2,
                left_weather_height: wh2,
                left_weather_radius: wr2,
                right_controls_expand: 0.0,
                right_controls_width: rw2,
                right_controls_height: rh2,
                right_controls_radius: rr2,
                ..Default::default()
            },
            0.0,
        );
        assert!((top.left_weather_island.y - BOTTOM_DOCK_FLOATING_MARGIN_Y).abs() < 0.5);
        assert!(top.left_weather_island.bottom() > top.row_y + top.row_height);
        assert!(top.left_stats_island.right() < top.left_weather_island.x);
        assert!((top.left_stats_island.height - top.row_height).abs() < 0.5);
        assert!(top.left_weather_island.right() < top.pill_slot.x);
        assert!(top.left_weather_panel.is_some());
        assert!(top.left_system_panel.is_none());

        let rects =
            compute_dock_region_rects(&top, ShellShapeProfile::Pill, false, false, false, 1.0);
        assert_eq!(rects.len(), 5);
        assert!(!rects.iter().any(|r| r.contains_px(20, 20)));
        assert!(!rects.iter().any(|r| r.contains_px(1890, 20)));
        assert!(!rects
            .iter()
            .any(|r| r.contains_px(top.pill_center_x() as i32, 20)));
        assert!(rects.iter().any(|r| r.contains_px(
            (top.left_weather_island.x + 40.0) as i32,
            (top.left_weather_island.y + 80.0) as i32
        )));
    }

    fn expanded_layout_for(
        mode: DockExpandMode,
        subview: ControlCenterSubView,
        mixer_count: usize,
        bar_position: BarPosition,
    ) -> DockLayout {
        let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
            mode,
            subview,
            mixer_count,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            false,
            1920.0,
            440.0,
        );
        compute_dock_layout(
            1920.0,
            440.0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            bar_position,
            5,
            None,
            false,
            188.0,
            None,
            mode,
            CenterDockExpandMode::None,
            subview,
            PendingPowerConfirm::None,
            mixer_count,
            4,
            false,
            IslandMorphState {
                left_stats_expand: if mode == DockExpandMode::LeftSystem {
                    1.0
                } else {
                    0.0
                },
                left_stats_width: sw,
                left_stats_height: sh,
                left_stats_radius: sr,
                left_weather_expand: if mode == DockExpandMode::LeftWeather {
                    1.0
                } else {
                    0.0
                },
                left_weather_width: ww,
                left_weather_height: wh,
                left_weather_radius: wr,
                right_controls_expand: if mode == DockExpandMode::RightControls {
                    1.0
                } else {
                    0.0
                },
                right_controls_width: rw,
                right_controls_height: rh,
                right_controls_radius: rr,
                ..Default::default()
            },
            0.0,
        )
    }

    #[test]
    fn expanded_panels_have_collapse_hit_targets_and_zero_dead_space() {
        for pos in [BarPosition::Top, BarPosition::Bottom] {
            let sys_lay = expanded_layout_for(
                DockExpandMode::LeftSystem,
                ControlCenterSubView::Main,
                0,
                pos,
            );
            let sys = sys_lay.left_system_panel.as_ref().expect("left system");
            assert!(sys.collapse_btn.width >= 20.0 && sys.collapse_btn.height >= 20.0);
            assert_eq!(
                hit_test_dock_point(
                    &sys_lay,
                    sys.collapse_btn.x + sys.collapse_btn.width * 0.5,
                    sys.collapse_btn.y + sys.collapse_btn.height * 0.5
                ),
                DockHitTarget::PanelCollapseButton
            );
            assert_eq!(
                hit_test_dock_point(
                    &sys_lay,
                    sys.tab_weather_btn.x + sys.tab_weather_btn.width * 0.5,
                    sys.tab_weather_btn.y + sys.tab_weather_btn.height * 0.5
                ),
                DockHitTarget::LeftTabWeather
            );
            let sys_pad = sys.bounds.bottom() - sys.caffeine_btn.bottom();
            assert!(
                (10.0..=18.0).contains(&sys_pad),
                "LeftSystem bottom dead space out of range: {sys_pad}"
            );

            let wx_lay = expanded_layout_for(
                DockExpandMode::LeftWeather,
                ControlCenterSubView::Main,
                0,
                pos,
            );
            let wx = wx_lay.left_weather_panel.as_ref().expect("left weather");
            assert!(wx.collapse_btn.width >= 20.0 && wx.collapse_btn.height >= 20.0);
            assert_eq!(
                hit_test_dock_point(
                    &wx_lay,
                    wx.collapse_btn.x + wx.collapse_btn.width * 0.5,
                    wx.collapse_btn.y + wx.collapse_btn.height * 0.5
                ),
                DockHitTarget::PanelCollapseButton
            );
            assert_eq!(
                hit_test_dock_point(
                    &wx_lay,
                    wx.tab_system_btn.x + wx.tab_system_btn.width * 0.5,
                    wx.tab_system_btn.y + wx.tab_system_btn.height * 0.5
                ),
                DockHitTarget::LeftTabSystem
            );
            let wx_pad = wx.bounds.bottom()
                - wx.calendar_day_rects
                    .last()
                    .map(|r| r.bottom())
                    .unwrap_or(wx.detail_rect.bottom());
            assert!(
                (10.0..=18.0).contains(&wx_pad),
                "LeftWeather bottom dead space out of range: {wx_pad}"
            );

            for rows in [1usize, 2, 3] {
                let rc_lay = expanded_layout_for(
                    DockExpandMode::RightControls,
                    ControlCenterSubView::Main,
                    rows,
                    pos,
                );
                let ctrl = rc_lay
                    .right_controls_panel
                    .as_ref()
                    .expect("right controls");
                assert!(ctrl.collapse_btn.width >= 20.0 && ctrl.collapse_btn.height >= 20.0);
                assert_eq!(
                    hit_test_dock_point(
                        &rc_lay,
                        ctrl.collapse_btn.x + ctrl.collapse_btn.width * 0.5,
                        ctrl.collapse_btn.y + ctrl.collapse_btn.height * 0.5
                    ),
                    DockHitTarget::PanelCollapseButton
                );
                let rc_pad = ctrl.bounds.bottom() - ctrl.power_lock.bottom();
                assert!(
                    (10.0..=18.0).contains(&rc_pad),
                    "RightControls ({rows} rows) bottom dead space out of range: {rc_pad}"
                );
                assert!(
                    (rc_lay.right_settings_island.height - rc_lay.row_height).abs() < 0.5,
                    "Settings capsule must stay resting while RightControls expands"
                );
            }

            for sub in [
                ControlCenterSubView::WifiList,
                ControlCenterSubView::BluetoothList,
            ] {
                let sub_lay = expanded_layout_for(DockExpandMode::RightControls, sub, 0, pos);
                let ctrl = sub_lay.right_controls_panel.as_ref().expect("subview");
                assert!(ctrl.collapse_btn.width >= 20.0 && ctrl.collapse_btn.height >= 20.0);
                assert_eq!(
                    hit_test_dock_point(
                        &sub_lay,
                        ctrl.collapse_btn.x + ctrl.collapse_btn.width * 0.5,
                        ctrl.collapse_btn.y + ctrl.collapse_btn.height * 0.5
                    ),
                    DockHitTarget::PanelCollapseButton
                );
                assert_eq!(
                    hit_test_dock_point(
                        &sub_lay,
                        ctrl.subview_back.x + ctrl.subview_back.width * 0.5,
                        ctrl.subview_back.y + ctrl.subview_back.height * 0.5
                    ),
                    DockHitTarget::CcSubViewBack
                );
            }
        }
    }

    #[test]
    fn app_mixer_rows_have_strictly_identical_slider_column_alignment() {
        let rc_lay = expanded_layout_for(
            DockExpandMode::RightControls,
            ControlCenterSubView::Main,
            3,
            BarPosition::Bottom,
        );
        let ctrl = rc_lay
            .right_controls_panel
            .as_ref()
            .expect("right controls");
        assert_eq!(ctrl.mixer_rows.len(), 3);
        let first_x = ctrl.mixer_rows[0].slider_track.x;
        let first_w = ctrl.mixer_rows[0].slider_track.width;
        let first_name_w = ctrl.mixer_rows[0].name_rect.width;
        let first_pct_x = ctrl.mixer_rows[0].pct_rect.x;
        assert!(first_w >= 80.0);
        for row in &ctrl.mixer_rows {
            assert!((row.slider_track.x - first_x).abs() < 0.001);
            assert!((row.slider_track.width - first_w).abs() < 0.001);
            assert!((row.name_rect.width - first_name_w).abs() < 0.001);
            assert!((row.pct_rect.x - first_pct_x).abs() < 0.001);
            assert!((row.slider_track.height - 5.0).abs() < 0.001);
        }
    }

    #[test]
    fn control_center_power_buttons_never_truncate_labels() {
        let rc_lay = expanded_layout_for(
            DockExpandMode::RightControls,
            ControlCenterSubView::Main,
            2,
            BarPosition::Bottom,
        );
        let ctrl = rc_lay
            .right_controls_panel
            .as_ref()
            .expect("right controls");
        assert!(ctrl.power_lock.width >= 64.0);
        assert!(ctrl.power_sleep.width >= 68.0);
        assert!(ctrl.power_restart.width >= 80.0);
        assert!(ctrl.power_shutdown.width >= 90.0);
        assert!(ctrl.power_shutdown.right() <= ctrl.bounds.right() - 13.5);
    }

    #[test]
    fn pill_expand_displaces_all_six_slots_in_both_top_and_bottom() {
        let morph = resting_morph(false);
        let gap = dock_island_gap(ShellSizePreset::Default);

        for pos in [BarPosition::Top, BarPosition::Bottom] {
            let pill_idle = compute_dock_layout(
                1920.0,
                440.0,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                pos,
                6,
                None,
                false,
                180.0,
                None,
                DockExpandMode::None,
                CenterDockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                false,
                morph,
                0.0,
            );
            let pill_exp = compute_dock_layout(
                1920.0,
                440.0,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                pos,
                6,
                None,
                false,
                420.0,
                None,
                DockExpandMode::None,
                CenterDockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                false,
                morph,
                0.0,
            );
            assert!(pill_exp.left_stats_island.x < pill_idle.left_stats_island.x - 100.0);
            assert!(pill_exp.left_weather_island.x < pill_idle.left_weather_island.x - 100.0);
            assert!(pill_exp.center_island.x > pill_idle.center_island.x + 100.0);
            assert!(pill_exp.right_controls_island.x > pill_idle.right_controls_island.x + 100.0);
            assert!(pill_exp.right_settings_island.x > pill_idle.right_settings_island.x + 100.0);
            assert!(
                ((pill_exp.left_weather_island.x - pill_exp.left_stats_island.right()) - gap).abs()
                    < 0.5
            );
            assert!(
                ((pill_exp.pill_slot.x - pill_exp.left_weather_island.right()) - gap).abs() < 0.5
            );
            assert!(((pill_exp.center_island.x - pill_exp.pill_slot.right()) - gap).abs() < 0.5);
            assert!(
                ((pill_exp.right_controls_island.x - pill_exp.center_island.right()) - gap).abs()
                    < 0.5
            );
            assert!(
                ((pill_exp.right_settings_island.x - pill_exp.right_controls_island.right()) - gap)
                    .abs()
                    < 0.5
            );
        }
    }

    #[test]
    fn unified_center_island_expands_vertically_for_winsearch_and_alttab_without_overlap() {
        let gap = dock_island_gap(ShellSizePreset::Default);
        let base_morph = resting_morph(false);

        // Both WinSearch and AltTab expand vertically: downward on Top, upward on Bottom.
        for (mode, alttab_w, min_body_h) in [
            (CenterDockExpandMode::WinSearch, 0.0_f32, 400.0_f32),
            (CenterDockExpandMode::AltTab, 540.0_f32, 180.0_f32),
        ] {
            for pos in [BarPosition::Top, BarPosition::Bottom] {
                let (cw, ch, cr) = center_dock_target_metrics(
                    mode,
                    ShellSizePreset::Default,
                    100,
                    ShellShapeProfile::Pill,
                    5,
                    None,
                    alttab_w,
                    1920.0,
                    BOTTOM_DOCK_CANVAS_HEIGHT,
                );
                let mut morph = base_morph;
                morph.center_expand = 1.0;
                morph.center_width = cw;
                morph.center_height = ch;
                morph.center_radius = cr;

                let lay = compute_dock_layout(
                    1920.0,
                    BOTTOM_DOCK_CANVAS_HEIGHT,
                    ShellSizePreset::Default,
                    100,
                    ShellShapeProfile::Pill,
                    pos,
                    5,
                    None,
                    false,
                    188.0,
                    None,
                    DockExpandMode::None,
                    mode,
                    ControlCenterSubView::Main,
                    PendingPowerConfirm::None,
                    0,
                    0,
                    false,
                    morph,
                    0.0,
                );

                assert!(
                    lay.center_island.height > lay.row_height + min_body_h,
                    "{mode:?} ({pos:?}) must expand vertically, got height {}",
                    lay.center_island.height
                );
                let body = lay.center_body_rect.expect("embedded body rect");
                assert!(body.x >= lay.center_island.x);
                assert!(body.right() <= lay.center_island.right());
                assert!(body.y >= lay.center_island.y);
                assert!(body.bottom() <= lay.center_island.bottom());

                let (dx1, dy1, dx2, dy2) = lay
                    .center_divider_line
                    .expect("horizontal hairline divider");
                assert!(
                    (dy1 - dy2).abs() < 0.01 && dx2 > dx1 + 20.0,
                    "{mode:?} ({pos:?}) divider must be horizontal, got ({dx1}, {dy1}) -> ({dx2}, {dy2})"
                );

                if pos == BarPosition::Top {
                    assert!((lay.center_island.y - lay.row_y).abs() < 0.5);
                    assert!(body.y >= lay.row_y + lay.row_height);
                    for slot in &lay.app_slots {
                        assert!(slot.bottom() <= body.y);
                    }
                } else {
                    assert!(
                        (lay.center_island.bottom() - (lay.row_y + lay.row_height)).abs() < 0.5
                    );
                    assert!(body.bottom() <= lay.row_y);
                    for slot in &lay.app_slots {
                        assert!(slot.y >= body.bottom());
                    }
                }

                // Pinned apps & WinSearch button remain live and non-overlapping with body.
                assert_eq!(lay.app_slots.len(), 5);
                assert_eq!(
                    hit_test_dock_point(
                        &lay,
                        lay.win_search_btn.x + 8.0,
                        lay.win_search_btn.y + 8.0
                    ),
                    DockHitTarget::WinSearchButton
                );
                assert!(((lay.center_island.x - lay.pill_slot.right()) - gap).abs() < 0.5);
                assert!(
                    ((lay.right_controls_island.x - lay.center_island.right()) - gap).abs() < 0.5
                );
                assert!(lay.right_settings_island.right() <= 1920.0 - 7.5);
            }
        }

        // AltTab target width scales with requested deck width, clamped to [rest_w, max_w].
        let (w_small, _, _) = center_dock_target_metrics(
            CenterDockExpandMode::AltTab,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            3,
            None,
            358.0,
            1920.0,
            BOTTOM_DOCK_CANVAS_HEIGHT,
        );
        let (w_large, _, _) = center_dock_target_metrics(
            CenterDockExpandMode::AltTab,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            3,
            None,
            888.0,
            1920.0,
            BOTTOM_DOCK_CANVAS_HEIGHT,
        );
        assert!(w_large > w_small + 300.0);
    }

    #[test]
    fn left_weather_panel_calendar_controls_have_non_overlapping_bounds_and_hit_targets() {
        let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
            DockExpandMode::LeftWeather,
            ControlCenterSubView::Main,
            0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            false,
            1920.0,
            BOTTOM_DOCK_CANVAS_HEIGHT,
        );
        let lay = compute_dock_layout(
            1920.0,
            BOTTOM_DOCK_CANVAS_HEIGHT,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            BarPosition::Bottom,
            5,
            None,
            false,
            188.0,
            None,
            DockExpandMode::LeftWeather,
            CenterDockExpandMode::None,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            0,
            0,
            true,
            IslandMorphState {
                left_stats_width: sw,
                left_stats_height: sh,
                left_stats_radius: sr,
                left_weather_expand: 1.0,
                left_weather_width: ww,
                left_weather_height: wh,
                left_weather_radius: wr,
                right_controls_width: rw,
                right_controls_height: rh,
                right_controls_radius: rr,
                ..Default::default()
            },
            0.0,
        );
        let wx = lay.left_weather_panel.as_ref().expect("left weather");
        let today_btn = wx.calendar_today_btn.expect("today button visible");
        assert_eq!(wx.calendar_day_rects.len(), 42);
        assert!(wx.calendar_month_label.right() < today_btn.x);
        assert!(today_btn.right() < wx.calendar_prev_btn.x);
        assert!(wx.calendar_prev_btn.right() < wx.calendar_next_btn.x);
        assert!(wx.calendar_next_btn.right() <= wx.bounds.right() - 13.5);
        assert!(wx.detail_rect.bottom() < wx.calendar_divider_y);
        assert!(wx.calendar_divider_y < wx.calendar_today_header.y);

        assert_eq!(
            hit_test_dock_point(
                &lay,
                wx.calendar_prev_btn.x + wx.calendar_prev_btn.width * 0.5,
                wx.calendar_prev_btn.y + wx.calendar_prev_btn.height * 0.5
            ),
            DockHitTarget::CalendarPrevMonth
        );
        assert_eq!(
            hit_test_dock_point(
                &lay,
                wx.calendar_next_btn.x + wx.calendar_next_btn.width * 0.5,
                wx.calendar_next_btn.y + wx.calendar_next_btn.height * 0.5
            ),
            DockHitTarget::CalendarNextMonth
        );
        assert_eq!(
            hit_test_dock_point(
                &lay,
                today_btn.x + today_btn.width * 0.5,
                today_btn.y + today_btn.height * 0.5
            ),
            DockHitTarget::CalendarToday
        );
        assert_eq!(
            hit_test_dock_point(
                &lay,
                wx.calendar_day_rects[10].x + 8.0,
                wx.calendar_day_rects[10].y + 8.0
            ),
            DockHitTarget::CalendarDay(10)
        );
    }

    #[test]
    fn idle_auto_hide_region_includes_edge_strip_and_fullscreen_returns_empty() {
        let morph = resting_morph(false);
        for pos in [BarPosition::Top, BarPosition::Bottom] {
            let lay = compute_dock_layout(
                1920.0,
                BOTTOM_DOCK_CANVAS_HEIGHT,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                pos,
                5,
                None,
                false,
                188.0,
                None,
                DockExpandMode::None,
                CenterDockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                false,
                morph,
                0.0,
            );
            // Idle hidden outside fullscreen exposes the full-width edge reveal strip while keeping the visual indicator centered.
            let idle_rects =
                compute_dock_region_rects(&lay, ShellShapeProfile::Pill, false, true, false, 1.0);
            assert_eq!(idle_rects.len(), 1);
            assert_eq!(lay.idle_reveal_strip.x, 0.0);
            assert!((lay.idle_reveal_strip.width - 1920.0).abs() < 0.5);
            let ind_cx = (lay.idle_indicator_rect.x + lay.idle_indicator_rect.width * 0.5) as i32;
            let ind_cy = (lay.idle_indicator_rect.y + lay.idle_indicator_rect.height * 0.5) as i32;
            assert!(idle_rects[0].contains_px(ind_cx, ind_cy));
            assert!(idle_rects[0].contains_px(20, ind_cy));
            assert!(idle_rects[0].contains_px(1900, ind_cy));

            // Fullscreen hidden always returns empty (zero edge indicator).
            let fs_rects =
                compute_dock_region_rects(&lay, ShellShapeProfile::Pill, true, true, false, 1.0);
            assert!(fs_rects.is_empty());
        }
    }

    #[test]
    fn right_settings_in_place_morph_clamps_to_screen_and_updates_hrgn() {
        for pos in [BarPosition::Top, BarPosition::Bottom] {
            for canvas_w in [1920.0_f32, 1280.0_f32] {
                let (sw, sh, sr) = right_settings_target_metrics(
                    DockExpandMode::RightSettings,
                    ShellSizePreset::Default,
                    100,
                    ShellShapeProfile::Pill,
                    canvas_w,
                    BOTTOM_DOCK_CANVAS_HEIGHT,
                );
                assert!((sw - RIGHT_SETTINGS_EXPAND_WIDTH).abs() < 0.5);
                assert!((sh - RIGHT_SETTINGS_EXPAND_HEIGHT).abs() < 0.5);

                let mut morph = resting_morph(false);
                morph.right_settings_expand = 1.0;
                morph.right_settings_width = sw;
                morph.right_settings_height = sh;
                morph.right_settings_radius = sr;

                let lay = compute_dock_layout(
                    canvas_w,
                    BOTTOM_DOCK_CANVAS_HEIGHT,
                    ShellSizePreset::Default,
                    100,
                    ShellShapeProfile::Pill,
                    pos,
                    5,
                    None,
                    false,
                    188.0,
                    None,
                    DockExpandMode::RightSettings,
                    CenterDockExpandMode::None,
                    ControlCenterSubView::Main,
                    PendingPowerConfirm::None,
                    0,
                    0,
                    false,
                    morph,
                    0.0,
                );

                assert!(lay.right_settings_island.x >= 8.0);
                assert!(lay.right_settings_island.right() <= canvas_w - 7.5);
                if pos == BarPosition::Top {
                    assert!((lay.right_settings_island.y - lay.row_y).abs() < 0.5);
                    assert!(lay.right_settings_island.bottom() <= BOTTOM_DOCK_CANVAS_HEIGHT);
                } else {
                    assert!(
                        (lay.right_settings_island.bottom() - (lay.row_y + lay.row_height)).abs()
                            < 0.5
                    );
                    assert!(lay.right_settings_island.y >= 4.0);
                }
                assert_eq!(
                    lay.active_expanded_rect(DockExpandMode::RightSettings),
                    Some(lay.right_settings_island)
                );

                let rects = compute_dock_region_rects(
                    &lay,
                    ShellShapeProfile::Pill,
                    false,
                    false,
                    false,
                    1.0,
                );
                assert_eq!(rects.len(), 5);
                let cx =
                    (lay.right_settings_island.x + lay.right_settings_island.width * 0.5) as i32;
                let cy =
                    (lay.right_settings_island.y + lay.right_settings_island.height * 0.5) as i32;
                assert!(rects.iter().any(|r| r.contains_px(cx, cy)));
            }
        }
    }

    #[test]
    fn right_controls_audio_output_chip_and_subview_bounds_and_hit_testing() {
        let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
            DockExpandMode::RightControls,
            ControlCenterSubView::Main,
            2,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            false,
            1920.0,
            BOTTOM_DOCK_CANVAS_HEIGHT,
        );
        let main_lay = compute_dock_layout(
            1920.0,
            BOTTOM_DOCK_CANVAS_HEIGHT,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            BarPosition::Bottom,
            5,
            None,
            false,
            188.0,
            None,
            DockExpandMode::RightControls,
            CenterDockExpandMode::None,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            2,
            0,
            false,
            IslandMorphState {
                left_stats_width: sw,
                left_stats_height: sh,
                left_stats_radius: sr,
                left_weather_width: ww,
                left_weather_height: wh,
                left_weather_radius: wr,
                right_controls_expand: 1.0,
                right_controls_width: rw,
                right_controls_height: rh,
                right_controls_radius: rr,
                ..Default::default()
            },
            0.0,
        );
        let ctrl = main_lay
            .right_controls_panel
            .as_ref()
            .expect("right controls main");
        assert!(ctrl.vol_output_chip.width >= 90.0);
        assert!(ctrl.vol_label.right() <= ctrl.vol_output_chip.x);
        assert!(ctrl.vol_output_chip.right() <= ctrl.vol_value.x);
        assert!(ctrl.vol_output_chip.bottom() <= ctrl.vol_slider_track.y);
        assert_eq!(
            hit_test_dock_point(
                &main_lay,
                ctrl.vol_output_chip.x + ctrl.vol_output_chip.width * 0.5,
                ctrl.vol_output_chip.y + ctrl.vol_output_chip.height * 0.5
            ),
            DockHitTarget::CcAudioOutputChip
        );

        let ((sw2, sh2, sr2), (ww2, wh2, wr2), (rw2, rh2, rr2)) = dock_target_island_metrics(
            DockExpandMode::RightControls,
            ControlCenterSubView::AudioOutputs,
            0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            false,
            1920.0,
            BOTTOM_DOCK_CANVAS_HEIGHT,
        );
        let sub_lay = compute_dock_layout(
            1920.0,
            BOTTOM_DOCK_CANVAS_HEIGHT,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            BarPosition::Bottom,
            5,
            None,
            false,
            188.0,
            None,
            DockExpandMode::RightControls,
            CenterDockExpandMode::None,
            ControlCenterSubView::AudioOutputs,
            PendingPowerConfirm::None,
            0,
            3,
            false,
            IslandMorphState {
                left_stats_width: sw2,
                left_stats_height: sh2,
                left_stats_radius: sr2,
                left_weather_width: ww2,
                left_weather_height: wh2,
                left_weather_radius: wr2,
                right_controls_expand: 1.0,
                right_controls_width: rw2,
                right_controls_height: rh2,
                right_controls_radius: rr2,
                ..Default::default()
            },
            0.0,
        );
        let sub = sub_lay
            .right_controls_panel
            .as_ref()
            .expect("right controls audio outputs subview");
        assert_eq!(sub.subview, ControlCenterSubView::AudioOutputs);
        assert_eq!(sub.subview_rows.len(), 3);
        assert_eq!(
            hit_test_dock_point(
                &sub_lay,
                sub.subview_rows[1].x + 20.0,
                sub.subview_rows[1].y + 12.0
            ),
            DockHitTarget::CcSubViewRow(1)
        );
    }

    #[test]
    fn left_system_task_manager_button_bounds_non_overlap_and_hit_testing() {
        let ((sw, sh, sr), (ww, wh, wr), (rw, rh, rr)) = dock_target_island_metrics(
            DockExpandMode::LeftSystem,
            ControlCenterSubView::Main,
            0,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            false,
            1920.0,
            BOTTOM_DOCK_CANVAS_HEIGHT,
        );
        let lay = compute_dock_layout(
            1920.0,
            BOTTOM_DOCK_CANVAS_HEIGHT,
            ShellSizePreset::Default,
            100,
            ShellShapeProfile::Pill,
            BarPosition::Bottom,
            5,
            None,
            false,
            188.0,
            None,
            DockExpandMode::LeftSystem,
            CenterDockExpandMode::None,
            ControlCenterSubView::Main,
            PendingPowerConfirm::None,
            0,
            0,
            false,
            IslandMorphState {
                left_stats_expand: 1.0,
                left_stats_width: sw,
                left_stats_height: sh,
                left_stats_radius: sr,
                left_weather_width: ww,
                left_weather_height: wh,
                left_weather_radius: wr,
                right_controls_width: rw,
                right_controls_height: rh,
                right_controls_radius: rr,
                ..Default::default()
            },
            0.0,
        );
        let sys = lay.left_system_panel.as_ref().expect("left system panel");
        assert!(sys.task_manager_btn.width >= 88.0);
        assert!(sys.task_manager_btn.height >= 16.0);
        assert!(sys.proc_header.right() <= sys.task_manager_btn.x);
        assert!(sys.task_manager_btn.right() <= sys.bounds.right() - 13.5);
        assert!(sys.task_manager_btn.bottom() <= sys.proc_rows[0].y + 0.5);
        assert!(sys.bounds.bottom() - sys.caffeine_btn.bottom() <= 16.0);
        assert_eq!(
            hit_test_dock_point(
                &lay,
                sys.task_manager_btn.x + sys.task_manager_btn.width * 0.5,
                sys.task_manager_btn.y + sys.task_manager_btn.height * 0.5
            ),
            DockHitTarget::LeftSystemTaskManagerButton
        );
    }

    #[test]
    fn center_pinned_apps_strip_centers_symmetrically_across_resting_and_expanded_modes() {
        let base_morph = resting_morph(false);

        for pos in [BarPosition::Top, BarPosition::Bottom] {
            // Resting (center_expand == 0.0): strip fills capsule without clipping.
            let rest_lay = compute_dock_layout(
                1920.0,
                BOTTOM_DOCK_CANVAS_HEIGHT,
                ShellSizePreset::Default,
                100,
                ShellShapeProfile::Pill,
                pos,
                5,
                Some(3),
                false,
                188.0,
                None,
                DockExpandMode::None,
                CenterDockExpandMode::None,
                ControlCenterSubView::Main,
                PendingPowerConfirm::None,
                0,
                0,
                false,
                base_morph,
                0.0,
            );
            assert_eq!(rest_lay.app_slots.len(), 5);
            let rest_last = rest_lay.app_slots.last().expect("resting slots");
            assert!(rest_lay.win_search_btn.x >= rest_lay.center_island.x + 9.5);
            assert!(rest_last.right() <= rest_lay.center_island.right() - 9.5);
            assert!(
                ((rest_lay.win_search_btn.x - rest_lay.center_island.x)
                    - (rest_lay.center_island.right() - rest_last.right()))
                .abs()
                    <= 1.0
            );

            // Expanded WinSearch & Alt+Tab (center_expand == 1.0): symmetric left/right margins <= 1.0 DIP.
            for (mode, alttab_w) in [
                (CenterDockExpandMode::WinSearch, 0.0_f32),
                (CenterDockExpandMode::AltTab, 540.0_f32),
            ] {
                let (cw, ch, cr) = center_dock_target_metrics(
                    mode,
                    ShellSizePreset::Default,
                    100,
                    ShellShapeProfile::Pill,
                    5,
                    Some(3),
                    alttab_w,
                    1920.0,
                    BOTTOM_DOCK_CANVAS_HEIGHT,
                );
                let mut morph = base_morph;
                morph.center_expand = 1.0;
                morph.center_width = cw;
                morph.center_height = ch;
                morph.center_radius = cr;

                let lay = compute_dock_layout(
                    1920.0,
                    BOTTOM_DOCK_CANVAS_HEIGHT,
                    ShellSizePreset::Default,
                    100,
                    ShellShapeProfile::Pill,
                    pos,
                    5,
                    Some(3),
                    false,
                    188.0,
                    None,
                    DockExpandMode::None,
                    mode,
                    ControlCenterSubView::Main,
                    PendingPowerConfirm::None,
                    0,
                    0,
                    false,
                    morph,
                    0.0,
                );

                assert_eq!(lay.app_slots.len(), 5);
                let last_slot = lay.app_slots.last().expect("expanded slots");
                let left_margin = lay.win_search_btn.x - lay.center_island.x;
                let right_margin = lay.center_island.right() - last_slot.right();
                assert!(
                    (left_margin - right_margin).abs() <= 1.0,
                    "{mode:?} ({pos:?}) asymmetric strip margins: left={left_margin:.2}, right={right_margin:.2}"
                );
                assert!(
                    (lay.win_search_divider_x - (lay.win_search_btn.right() + 4.5)).abs() < 0.01
                );

                // Hit-test accuracy at the new centered coordinates.
                assert_eq!(
                    hit_test_dock_point(
                        &lay,
                        lay.win_search_btn.x + lay.win_search_btn.width * 0.5,
                        lay.win_search_btn.y + lay.win_search_btn.height * 0.5
                    ),
                    DockHitTarget::WinSearchButton
                );
                for (idx, slot) in lay.app_slots.iter().enumerate() {
                    assert_eq!(
                        hit_test_dock_point(
                            &lay,
                            slot.x + slot.width * 0.5,
                            slot.y + slot.height * 0.5
                        ),
                        DockHitTarget::AppSlot(idx)
                    );
                }
            }
        }
    }

    #[test]
    fn dock_tooltip_dwell_transitions_and_auto_dismiss_when_blocked() {
        let mut tt = DockTooltipState::default();
        assert_eq!(tt.visible_target(), None);

        // Hovering an informative target arms the 350ms dwell timer.
        assert_eq!(
            tt.on_hover_changed(DockHitTarget::LeftCaffeineHit, false),
            DockTooltipTimerAction::Arm(DOCK_TOOLTIP_DWELL_MS)
        );
        assert_eq!(tt.visible_target(), None);

        // Firing the timer reveals the tooltip for that target.
        assert!(tt.on_timer_fired(false));
        assert_eq!(tt.visible_target(), Some(DockHitTarget::LeftCaffeineHit));
        assert_eq!(
            resting_bar_tooltip_label(DockHitTarget::LeftCaffeineHit, true),
            Some("Caffeine: On")
        );
        assert_eq!(
            resting_bar_tooltip_label(DockHitTarget::LeftCaffeineHit, false),
            Some("Caffeine: Off")
        );
        assert_eq!(
            resting_bar_tooltip_label(DockHitTarget::WinSearchButton, false),
            Some("Search Apps (Win)")
        );
        assert_eq!(
            resting_bar_tooltip_label(DockHitTarget::OpenSettings, false),
            Some("Settings")
        );
        assert_eq!(
            resting_bar_tooltip_label(DockHitTarget::LeftCpuRamHit, false),
            Some("System Monitor")
        );
        assert_eq!(
            resting_bar_tooltip_label(DockHitTarget::RightVolumeHit, false),
            Some("Scroll to adjust volume")
        );
        assert_eq!(
            resting_bar_tooltip_label(DockHitTarget::RightBrightnessHit, false),
            Some("Scroll to adjust brightness")
        );
        assert_eq!(
            resting_bar_tooltip_label(DockHitTarget::RightStatusHit, false),
            Some("Control Center")
        );

        // When an overlay/flyout opens (blocked = true), tooltip auto-dismisses.
        assert_eq!(
            tt.on_hover_changed(DockHitTarget::LeftCaffeineHit, true),
            DockTooltipTimerAction::Cancel
        );
        assert_eq!(tt.visible_target(), None);

        // Timer firing while blocked never shows tooltip.
        assert_eq!(
            tt.on_hover_changed(DockHitTarget::WinSearchButton, false),
            DockTooltipTimerAction::Arm(DOCK_TOOLTIP_DWELL_MS)
        );
        assert!(!tt.on_timer_fired(true));
        assert_eq!(tt.visible_target(), None);

        // Moving to Outside cancels dwell and clears visibility.
        assert_eq!(
            tt.on_hover_changed(DockHitTarget::RightVolumeHit, false),
            DockTooltipTimerAction::Arm(DOCK_TOOLTIP_DWELL_MS)
        );
        assert!(tt.on_timer_fired(false));
        assert_eq!(
            tt.on_hover_changed(DockHitTarget::Outside, false),
            DockTooltipTimerAction::Cancel
        );
        assert_eq!(tt.visible_target(), None);
    }

    #[test]
    fn dock_tooltip_rect_clamps_horizontally_and_anchors_inside_screen() {
        let canvas_w = 1280.0_f32;
        let canvas_h = BOTTOM_DOCK_CANVAS_HEIGHT;

        // Top bar near left edge: tooltip sits below target and clamps >= 8.0.
        let left_edge_target = RectF {
            x: 2.0,
            y: 6.0,
            width: 26.0,
            height: 36.0,
        };
        let top_left = compute_dock_tooltip_rect(
            left_edge_target,
            "Scroll to adjust brightness",
            BarPosition::Top,
            canvas_w,
            canvas_h,
        );
        assert!(top_left.x >= 8.0, "left clamp failed: {}", top_left.x);
        assert!(
            top_left.y >= left_edge_target.bottom() + 4.0,
            "Top bar tooltip must sit below capsule: y={}",
            top_left.y
        );

        // Bottom bar near right edge: tooltip sits above target and clamps <= canvas_w - 8.0.
        let right_edge_target = RectF {
            x: canvas_w - 28.0,
            y: canvas_h - 44.0,
            width: 24.0,
            height: 38.0,
        };
        let bot_right = compute_dock_tooltip_rect(
            right_edge_target,
            "Scroll to adjust brightness",
            BarPosition::Bottom,
            canvas_w,
            canvas_h,
        );
        assert!(
            bot_right.right() <= canvas_w - 8.0 + 0.01,
            "right clamp failed: right={} canvas_w={}",
            bot_right.right(),
            canvas_w
        );
        assert!(
            bot_right.bottom() <= right_edge_target.y - 4.0,
            "Bottom bar tooltip must sit above capsule: bottom={} target_y={}",
            bot_right.bottom(),
            right_edge_target.y
        );
    }

    #[test]
    fn resting_bar_numeric_boxes_fit_100_percent_without_clipping() {
        for preset in [
            ShellSizePreset::Compact,
            ShellSizePreset::Default,
            ShellSizePreset::Large,
        ] {
            for scale in [75u16, 100, 115] {
                let lay = compute_dock_layout(
                    1920.0,
                    BOTTOM_DOCK_CANVAS_HEIGHT,
                    preset,
                    scale,
                    ShellShapeProfile::Pill,
                    BarPosition::Bottom,
                    4,
                    None,
                    false,
                    188.0,
                    None,
                    DockExpandMode::None,
                    CenterDockExpandMode::None,
                    ControlCenterSubView::Main,
                    PendingPowerConfirm::None,
                    0,
                    0,
                    false,
                    IslandMorphState::default(),
                    0.0,
                );
                // CPU/RAM value slot = width - 25.0 >= 34.0 DIP (fits "100%" in 11.5pt tabular SemiBold).
                assert!(lay.cpu_rect.width - 25.0 >= 34.0);
                assert!(lay.ram_rect.width - 25.0 >= 34.0);
                // Volume & Brightness value slots >= 35.0 DIP (fits "100%" / "Mute").
                assert!(lay.volume_btn.width - 23.0 >= 35.0);
                assert!(lay.brightness_btn.width - 22.0 >= 35.0);
            }
        }
    }
}
