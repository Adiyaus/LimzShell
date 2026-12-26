use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum ShellSizePreset {
    Compact,
    #[default]
    Default,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
pub enum EdgeIndicatorMode {
    #[serde(rename = "off")]
    Off,
    #[serde(rename = "maximize-only")]
    MaximizeOnly,
    #[default]
    #[serde(rename = "always")]
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum PomodoroChimeVolume {
    Low,
    #[default]
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum ShellAnimationStyle {
    Snappy,
    #[default]
    Smooth,
    Reduced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum WeatherLocationMode {
    #[default]
    Auto,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum AccentColorPreset {
    #[default]
    Indigo,
    Emerald,
    Amber,
    Rose,
    Ice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum SurfaceThemePreset {
    #[default]
    Obsidian,
    LiquidGlass,
    DaylightGlass,
    CyberHud,
    WarmStudio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum ShellShapeProfile {
    #[default]
    Pill,
    Squircle,
    Sharp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum ShellBorderStyle {
    #[default]
    Subtle,
    Crisp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum TopPillLayoutMode {
    #[default]
    Floating,
    Notch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "kebab-case")]
pub enum BottomDockLayoutMode {
    #[default]
    Floating,
    AttachedIsland,
    FullWidthBar,
    TopFloatingSplit,
}

pub const TARGET_MONITOR_PRIMARY: &str = "primary";

pub fn sanitize_target_monitor_id(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(128)
        .collect();
    if cleaned.is_empty() || cleaned.eq_ignore_ascii_case(TARGET_MONITOR_PRIMARY) {
        String::from(TARGET_MONITOR_PRIMARY)
    } else {
        cleaned
    }
}

pub fn sanitize_weather_manual_city(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    cleaned.chars().take(80).collect()
}

pub fn sanitize_cursor_peek_delay_ms(raw: u64) -> u64 {
    match raw {
        150 | 280 | 450 => raw,
        _ => 280,
    }
}

pub fn sanitize_notification_banner_duration_ms(raw: u64) -> u64 {
    match raw {
        3000 | 4500 | 7000 => raw,
        _ => 4500,
    }
}

fn default_shell_scale_percent() -> u16 {
    100
}

pub fn sanitize_shell_scale_percent(value: u16) -> u16 {
    let clamped = value.clamp(75, 115);
    ((clamped + 2) / 5) * 5
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase", default)]
pub struct ShellCustomizationConfig {
    pub top_pill_size: ShellSizePreset,
    pub bottom_dock_size: ShellSizePreset,
    #[serde(default = "default_shell_scale_percent")]
    pub top_pill_scale_percent: u16,
    #[serde(default = "default_shell_scale_percent")]
    pub bottom_dock_scale_percent: u16,
    pub edge_indicator_mode: EdgeIndicatorMode,
    pub auto_hide_pill_in_fullscreen: bool,
    pub top_pill_idle_auto_hide: bool,
    pub bottom_dock_idle_auto_hide: bool,
    pub cursor_edge_peek_enabled: bool,
    #[cfg_attr(feature = "ts-export", ts(type = "150 | 280 | 450"))]
    pub cursor_peek_delay_ms: u64,
    pub show_idle_battery: bool,
    pub notification_expand_enabled: bool,
    #[cfg_attr(feature = "ts-export", ts(type = "3000 | 4500 | 7000"))]
    pub notification_banner_duration_ms: u64,
    pub suppress_native_toasts: bool,
    pub hardware_hud_enabled: bool,
    pub pomodoro_chime_enabled: bool,
    pub pomodoro_chime_volume: PomodoroChimeVolume,
    pub animation_style: ShellAnimationStyle,
    pub weather_location_mode: WeatherLocationMode,
    pub weather_manual_city: String,
    pub target_monitor_id: String,
    pub accent_color: AccentColorPreset,
    #[serde(default)]
    pub surface_theme: SurfaceThemePreset,
    #[serde(default)]
    pub shape_profile: ShellShapeProfile,
    #[serde(default)]
    pub border_style: ShellBorderStyle,
    #[serde(default)]
    pub top_pill_layout_mode: TopPillLayoutMode,
    #[serde(default)]
    pub bottom_dock_layout_mode: BottomDockLayoutMode,
}

impl Default for ShellCustomizationConfig {
    fn default() -> Self {
        Self {
            top_pill_size: ShellSizePreset::Default,
            bottom_dock_size: ShellSizePreset::Default,
            top_pill_scale_percent: default_shell_scale_percent(),
            bottom_dock_scale_percent: default_shell_scale_percent(),
            edge_indicator_mode: EdgeIndicatorMode::Always,
            auto_hide_pill_in_fullscreen: true,
            top_pill_idle_auto_hide: false,
            bottom_dock_idle_auto_hide: false,
            cursor_edge_peek_enabled: true,
            cursor_peek_delay_ms: 280,
            show_idle_battery: true,
            notification_expand_enabled: true,
            notification_banner_duration_ms: 4500,
            suppress_native_toasts: true,
            hardware_hud_enabled: true,
            pomodoro_chime_enabled: true,
            pomodoro_chime_volume: PomodoroChimeVolume::Medium,
            animation_style: ShellAnimationStyle::Smooth,
            weather_location_mode: WeatherLocationMode::Auto,
            weather_manual_city: String::new(),
            target_monitor_id: String::from(TARGET_MONITOR_PRIMARY),
            accent_color: AccentColorPreset::Indigo,
            surface_theme: SurfaceThemePreset::Obsidian,
            shape_profile: ShellShapeProfile::Pill,
            border_style: ShellBorderStyle::Subtle,
            top_pill_layout_mode: TopPillLayoutMode::Floating,
            bottom_dock_layout_mode: BottomDockLayoutMode::Floating,
        }
    }
}

impl ShellCustomizationConfig {
    pub fn sanitized(mut self) -> Self {
        self.top_pill_scale_percent = sanitize_shell_scale_percent(self.top_pill_scale_percent);
        self.bottom_dock_scale_percent =
            sanitize_shell_scale_percent(self.bottom_dock_scale_percent);
        self.cursor_peek_delay_ms = sanitize_cursor_peek_delay_ms(self.cursor_peek_delay_ms);
        self.notification_banner_duration_ms =
            sanitize_notification_banner_duration_ms(self.notification_banner_duration_ms);
        self.weather_manual_city = sanitize_weather_manual_city(&self.weather_manual_city);
        self.target_monitor_id = sanitize_target_monitor_id(&self.target_monitor_id);
        self
    }
}
