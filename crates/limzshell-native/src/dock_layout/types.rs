use crate::dock_state::{BarPosition, ControlCenterSubView, DockExpandMode};
use crate::layout::RectF;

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
