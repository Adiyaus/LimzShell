use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[cfg(test)]
pub(crate) mod ts_export;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub struct MediaState {
    pub has_session: bool,
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub thumbnail_base64: Option<String>,
    pub position_secs: f64,
    pub duration_secs: f64,
    #[serde(default)]
    #[ts(type = "number")]
    pub position_ms: u64,
    #[serde(default)]
    #[ts(type = "number")]
    pub duration_ms: u64,
    #[serde(default)]
    pub can_seek: bool,
    pub source_app: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub enum PomodoroPhase {
    #[default]
    Idle,
    Focus,
    ShortBreak,
    LongBreak,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub struct PomodoroState {
    pub phase: PomodoroPhase,
    pub is_running: bool,
    #[ts(type = "number")]
    pub remaining_secs: u64,
    #[ts(type = "number")]
    pub total_secs: u64,
    pub completed_sessions: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum BatterySourceKind {
    Laptop,
    BluetoothLe,
    BluetoothClassic,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BatteryDevice {
    pub id: String,
    pub name: String,
    pub percentage: u8,
    pub is_charging: bool,
    pub source: BatterySourceKind,
    pub estimated_minutes_remaining: Option<u32>,
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StashItem {
    pub id: String,
    pub name: String,
    pub path: String,
    pub extension: String,
    pub is_dir: bool,
    #[ts(type = "number")]
    pub size_bytes: u64,
    pub mime_hint: Option<String>,
    pub thumbnail_base64: Option<String>,
    #[ts(type = "number")]
    pub added_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum DropzoneImageFormat {
    Png,
    Jpeg,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
pub enum DropzoneResizePreset {
    Original,
    Max1920,
    Max1280,
    Max800,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DropzoneActionResult {
    pub action: String,
    pub output_paths: Vec<String>,
    pub summary: String,
    #[ts(type = "number")]
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum ClipboardItemKind {
    Text,
    Image,
    Files,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardItem {
    pub id: String,
    pub kind: ClipboardItemKind,
    pub preview_text: String,
    pub thumbnail_base64: Option<String>,
    #[ts(type = "number")]
    pub timestamp: u64,
    pub pinned: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ProcessUsage {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    #[ts(type = "number")]
    pub memory_mb: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AppResourceUsage {
    pub app_key: String,
    pub name: String,
    pub icon_base64: Option<String>,
    #[ts(type = "number")]
    pub memory_mb: u64,
    pub cpu_percent: f32,
    pub process_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub struct SystemStats {
    pub cpu_usage_percent: f32,
    #[ts(type = "number")]
    pub memory_used_mb: u64,
    #[ts(type = "number")]
    pub memory_total_mb: u64,
    pub memory_usage_percent: f32,
    #[ts(type = "number")]
    pub uptime_secs: u64,
    pub top_processes: Vec<ProcessUsage>,
    pub running_apps: Vec<AppResourceUsage>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct RunningApp {
    #[ts(type = "number")]
    pub hwnd: isize,
    pub title: String,
    pub process_name: String,
    pub executable_path: Option<String>,
    pub icon_base64: Option<String>,
    pub is_minimized: bool,
    pub is_focused: bool,
    pub app_key: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WindowPreview {
    #[ts(type = "number")]
    pub hwnd: isize,
    pub title: String,
    pub is_minimized: bool,
    pub thumbnail_base64: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub struct QuickControlsState {
    pub volume_percent: u8,
    pub is_muted: bool,
    pub brightness_supported: bool,
    pub brightness_percent: Option<u8>,
    pub wifi_connected: bool,
    pub wifi_enabled: bool,
    pub bluetooth_enabled: bool,
    pub network_label: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AudioOutputDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AudioSessionVolume {
    pub session_id: String,
    pub pid: u32,
    pub app_key: String,
    pub name: String,
    pub icon_base64: Option<String>,
    pub volume_percent: u8,
    pub is_muted: bool,
    pub is_system_sounds: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub struct MicrophoneStatus {
    pub available: bool,
    pub muted: bool,
    pub device_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub struct PrivacyIndicatorState {
    pub mic_active: bool,
    pub camera_active: bool,
    pub mic_apps: Vec<String>,
    pub camera_apps: Vec<String>,
    pub mic_muted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub enum NotificationSource {
    Internal,
    Windows,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ShellNotification {
    pub id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    #[ts(type = "number")]
    pub timestamp_ms: u64,
    pub source: NotificationSource,
    pub is_read: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub struct NotificationsState {
    pub items: Vec<ShellNotification>,
    pub unread_count: u32,
    pub dnd_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WifiNetwork {
    pub ssid: String,
    pub signal_quality: u8,
    pub is_secured: bool,
    pub security_label: String,
    pub is_connected: bool,
    pub has_profile: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct BluetoothDeviceInfo {
    pub id: String,
    pub name: String,
    pub device_kind: String,
    pub is_connected: bool,
    pub battery_percent: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WindowsPinnedApp {
    pub id: String,
    pub app_key: String,
    pub name: String,
    pub launch_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub args: Option<String>,
    pub icon_base64: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DockRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    #[ts(type = "number")]
    pub hwnd: isize,
    pub title: String,
    pub process_name: String,
    pub executable_path: Option<String>,
    pub is_minimized: bool,
    pub is_focused: bool,
    pub monitor_id: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub enum FullscreenMode {
    #[default]
    None,
    BorderlessOrVideo,
    ExclusiveGame,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EdgePeekEvent {
    pub peeking: bool,
    #[serde(default)]
    pub alert_peek_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub struct FullscreenEvent {
    pub is_fullscreen: bool,
    #[serde(default)]
    pub mode: FullscreenMode,
    pub reason: Option<String>,
    #[ts(type = "number | null")]
    pub foreground_hwnd: Option<isize>,
    pub bypass_hooks: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "lowercase")]
pub enum MaximizedDockBehavior {
    #[default]
    AutoHide,
    WorkArea,
    Float,
}

fn default_enable_custom_hooks() -> bool {
    true
}

fn default_suppress_native_toasts() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct TaskbarSettings {
    pub hide_taskbar: bool,
    pub maximized_behavior: MaximizedDockBehavior,
    #[serde(default = "default_enable_custom_hooks")]
    pub enable_custom_hooks: bool,
    #[serde(default = "default_suppress_native_toasts")]
    pub suppress_native_toasts: bool,
}

impl Default for TaskbarSettings {
    fn default() -> Self {
        Self {
            hide_taskbar: true,
            maximized_behavior: MaximizedDockBehavior::AutoHide,
            enable_custom_hooks: true,
            suppress_native_toasts: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "lowercase")]
pub enum ShellSizePreset {
    Compact,
    #[default]
    Default,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
pub enum EdgeIndicatorMode {
    #[serde(rename = "off")]
    Off,
    #[serde(rename = "maximize-only")]
    MaximizeOnly,
    #[default]
    #[serde(rename = "always")]
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "lowercase")]
pub enum PomodoroChimeVolume {
    Low,
    #[default]
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "lowercase")]
pub enum ShellAnimationStyle {
    Snappy,
    #[default]
    Smooth,
    Reduced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "lowercase")]
pub enum WeatherLocationMode {
    #[default]
    Auto,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "lowercase")]
pub enum AccentColorPreset {
    #[default]
    Indigo,
    Emerald,
    Amber,
    Rose,
    Ice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "kebab-case")]
pub enum SurfaceThemePreset {
    #[default]
    Obsidian,
    LiquidGlass,
    DaylightGlass,
    CyberHud,
    WarmStudio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "kebab-case")]
pub enum ShellShapeProfile {
    #[default]
    Pill,
    Squircle,
    Sharp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "kebab-case")]
pub enum ShellBorderStyle {
    #[default]
    Subtle,
    Crisp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "kebab-case")]
pub enum TopPillLayoutMode {
    #[default]
    Floating,
    Notch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "kebab-case")]
pub enum BottomDockLayoutMode {
    #[default]
    Floating,
    AttachedIsland,
    FullWidthBar,
    TopFloatingSplit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "lowercase")]
pub enum CaffeinePreset {
    #[default]
    Off,
    M30,
    H1,
    H2,
    Indefinite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub struct CaffeineStatus {
    pub active: bool,
    pub preset: CaffeinePreset,
    #[ts(type = "number | null")]
    pub expires_at_ms: Option<u64>,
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

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct MonitorInfo {
    pub id: String,
    pub name: String,
    pub width: u32,
    pub height: u32,
    pub x: i32,
    pub y: i32,
    pub scale_factor: f64,
    pub is_primary: bool,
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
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
    #[ts(type = "150 | 280 | 450")]
    pub cursor_peek_delay_ms: u64,
    pub show_idle_battery: bool,
    pub notification_expand_enabled: bool,
    #[ts(type = "3000 | 4500 | 7000")]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct InstalledApp {
    pub id: String,
    pub name: String,
    pub launch_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub args: Option<String>,
    pub icon_base64: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AppLaunchStat {
    pub app_key: String,
    pub launch_count: u32,
    #[ts(type = "number")]
    pub last_launched_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SystemCommandResult {
    pub kind: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct StartPomodoroEvent {
    pub minutes: u32,
    pub auto_start: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SwitcherOpenEvent {
    pub windows: Vec<RunningApp>,
    #[ts(type = "number")]
    pub initial_index: usize,
    pub reverse: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SwitcherStepEvent {
    pub reverse: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default, TS)]
#[serde(rename_all = "camelCase")]
pub struct DockVisibilityEvent {
    pub auto_hidden: bool,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct EmergencyRestoreEvent {
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SystemVolumeEvent {
    pub level: u8,
    pub muted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct SystemBrightnessEvent {
    pub level: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct DockControlsOpenEvent {
    pub open: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AccurateLocation {
    pub city: String,
    pub latitude: f64,
    pub longitude: f64,
    #[ts(type = "\"windows_location\" | \"ip\" | \"manual\"")]
    pub source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateInfo {
    pub available: bool,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_date: Option<String>,
    pub release_notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateProgressEvent {
    #[ts(type = "\"downloading\" | \"verifying\" | \"installing\" | \"error\"")]
    pub stage: String,
    #[ts(type = "number")]
    pub downloaded_bytes: u64,
    #[ts(type = "number | null")]
    pub total_bytes: Option<u64>,
    pub percent: Option<u8>,
    pub message: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_models_serialize_to_expected_camel_case_keys() {
        let media = serde_json::to_value(MediaState::default()).unwrap();
        assert!(media.get("hasSession").is_some());
        assert!(media.get("thumbnailBase64").is_some());
        assert!(media.get("sourceApp").is_some());

        let pomo = serde_json::to_value(PomodoroState {
            phase: PomodoroPhase::ShortBreak,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(pomo["phase"], "shortBreak");
        assert!(pomo.get("remainingSecs").is_some());
        assert!(pomo.get("completedSessions").is_some());

        let battery = serde_json::to_value(BatteryDevice {
            id: "bat-0".into(),
            name: "Laptop".into(),
            percentage: 85,
            is_charging: true,
            source: BatterySourceKind::BluetoothLe,
            estimated_minutes_remaining: Some(90),
            connected: true,
        })
        .unwrap();
        assert_eq!(battery["source"], "bluetoothLe");
        assert!(battery.get("isCharging").is_some());
        assert!(battery.get("estimatedMinutesRemaining").is_some());

        let fs = serde_json::to_value(FullscreenEvent::default()).unwrap();
        assert!(fs.get("isFullscreen").is_some());
        assert_eq!(fs.get("mode").and_then(|v| v.as_str()), Some("none"));
        assert!(fs.get("foregroundHwnd").is_some());
        assert!(fs.get("bypassHooks").is_some());

        let stash = serde_json::to_value(StashItem {
            id: "s-1".into(),
            name: "photo.png".into(),
            path: "C:\\photo.png".into(),
            extension: "png".into(),
            is_dir: false,
            size_bytes: 2048,
            mime_hint: Some("image/png".into()),
            thumbnail_base64: None,
            added_at_ms: 100,
        })
        .unwrap();
        assert!(stash.get("isDir").is_some());
        assert!(stash.get("thumbnailBase64").is_some());

        let dz_fmt = serde_json::to_value(DropzoneImageFormat::Jpeg).unwrap();
        assert_eq!(dz_fmt, "jpeg");
        let dz_resize = serde_json::to_value(DropzoneResizePreset::Max1280).unwrap();
        assert_eq!(dz_resize, "max1280");
        let dz_res = serde_json::to_value(DropzoneActionResult {
            action: "zip".into(),
            output_paths: vec!["C:\\Archive.zip".into()],
            summary: "Zipped 1 file into Archive.zip".into(),
            total_bytes: 512,
        })
        .unwrap();
        assert!(dz_res.get("outputPaths").is_some());
        assert!(dz_res.get("totalBytes").is_some());

        let app = serde_json::to_value(RunningApp {
            hwnd: 42,
            title: "Editor".into(),
            process_name: "code.exe".into(),
            executable_path: Some("C:\\code.exe".into()),
            icon_base64: None,
            is_minimized: false,
            is_focused: true,
            app_key: "code".into(),
        })
        .unwrap();
        assert!(app.get("processName").is_some());
        assert!(app.get("isFocused").is_some());
        assert!(app.get("appKey").is_some());

        let controls = serde_json::to_value(QuickControlsState::default()).unwrap();
        assert!(controls.get("volumePercent").is_some());
        assert!(controls.get("brightnessSupported").is_some());
        assert!(controls.get("bluetoothEnabled").is_some());

        let wifi = serde_json::to_value(WifiNetwork {
            ssid: "Office-5G".into(),
            signal_quality: 88,
            is_secured: true,
            security_label: "WPA2".into(),
            is_connected: true,
            has_profile: true,
        })
        .unwrap();
        assert!(wifi.get("signalQuality").is_some());
        assert!(wifi.get("isSecured").is_some());
        assert!(wifi.get("securityLabel").is_some());
        assert!(wifi.get("isConnected").is_some());
        assert!(wifi.get("hasProfile").is_some());

        let bt = serde_json::to_value(BluetoothDeviceInfo {
            id: "bt-1".into(),
            name: "Sony XM5".into(),
            device_kind: "audio".into(),
            is_connected: true,
            battery_percent: Some(85),
        })
        .unwrap();
        assert!(bt.get("deviceKind").is_some());
        assert!(bt.get("isConnected").is_some());
        assert!(bt.get("batteryPercent").is_some());

        let pin = serde_json::to_value(WindowsPinnedApp {
            id: "pin-1".into(),
            app_key: "code".into(),
            name: "Visual Studio Code".into(),
            launch_path: "C:\\Code.exe".into(),
            args: None,
            icon_base64: None,
        })
        .unwrap();
        assert!(pin.get("appKey").is_some());
        assert!(pin.get("launchPath").is_some());
        assert!(pin.get("args").is_none());
        assert!(pin.get("iconBase64").is_some());

        let preview = serde_json::to_value(WindowPreview {
            hwnd: 1234,
            title: "Editor".into(),
            is_minimized: true,
            thumbnail_base64: Some("data:image/jpeg;base64,abc".into()),
        })
        .unwrap();
        assert_eq!(preview["hwnd"], 1234);
        assert_eq!(preview["title"], "Editor");
        assert_eq!(preview["isMinimized"], true);
        assert_eq!(preview["thumbnailBase64"], "data:image/jpeg;base64,abc");

        let tb = serde_json::to_value(TaskbarSettings::default()).unwrap();
        assert_eq!(tb["hideTaskbar"], true);
        assert_eq!(tb["maximizedBehavior"], "autohide");
        assert_eq!(tb["enableCustomHooks"], true);
        assert_eq!(tb["suppressNativeToasts"], true);

        let tb_workarea = serde_json::to_value(TaskbarSettings {
            hide_taskbar: false,
            maximized_behavior: MaximizedDockBehavior::WorkArea,
            enable_custom_hooks: false,
            suppress_native_toasts: false,
        })
        .unwrap();
        assert_eq!(tb_workarea["hideTaskbar"], false);
        assert_eq!(tb_workarea["maximizedBehavior"], "workarea");
        assert_eq!(tb_workarea["enableCustomHooks"], false);
        assert_eq!(tb_workarea["suppressNativeToasts"], false);

        // Legacy config JSON without `enableCustomHooks` / `suppressNativeToasts` must default both to `true`.
        let legacy: TaskbarSettings =
            serde_json::from_str(r#"{"hideTaskbar":true,"maximizedBehavior":"float"}"#).unwrap();
        assert!(legacy.enable_custom_hooks);
        assert!(legacy.suppress_native_toasts);

        let app_item = serde_json::to_value(InstalledApp {
            id: "app-1".into(),
            name: "Visual Studio Code".into(),
            launch_path: "C:\\Code.exe".into(),
            args: None,
            icon_base64: None,
            source: "startMenu".into(),
        })
        .unwrap();
        assert_eq!(app_item["launchPath"], "C:\\Code.exe");
        assert!(app_item.get("args").is_none());

        let vis = serde_json::to_value(DockVisibilityEvent {
            auto_hidden: true,
            reason: Some("maximized".into()),
        })
        .unwrap();
        assert_eq!(vis["autoHidden"], true);
        assert_eq!(vis["reason"], "maximized");

        let emg = serde_json::to_value(EmergencyRestoreEvent {
            message: "Windows Taskbar Restored".into(),
        })
        .unwrap();
        assert_eq!(emg["message"], "Windows Taskbar Restored");

        let clip = serde_json::to_value(ClipboardItem {
            id: "clip-1".into(),
            kind: ClipboardItemKind::Image,
            preview_text: "Image 1200x800".into(),
            thumbnail_base64: Some("data:image/png;base64,abc".into()),
            timestamp: 1_765_540_000_000,
            pinned: true,
        })
        .unwrap();
        assert_eq!(clip["kind"], "image");
        assert_eq!(clip["previewText"], "Image 1200x800");
        assert_eq!(clip["thumbnailBase64"], "data:image/png;base64,abc");
        assert_eq!(clip["timestamp"], 1_765_540_000_000u64);
        assert_eq!(clip["pinned"], true);

        let app_usage = serde_json::to_value(AppResourceUsage {
            app_key: "chrome".into(),
            name: "Google Chrome".into(),
            icon_base64: Some("data:image/png;base64,abc".into()),
            memory_mb: 1420,
            cpu_percent: 4.5,
            process_count: 18,
        })
        .unwrap();
        assert_eq!(app_usage["appKey"], "chrome");
        assert_eq!(app_usage["memoryMb"], 1420);
        assert_eq!(app_usage["cpuPercent"], 4.5);
        assert_eq!(app_usage["processCount"], 18);

        let audio_dev = serde_json::to_value(AudioOutputDevice {
            id: "dev-1".into(),
            name: "Headphones (XM5)".into(),
            is_default: true,
        })
        .unwrap();
        assert_eq!(audio_dev["isDefault"], true);

        let audio_sess = serde_json::to_value(AudioSessionVolume {
            session_id: "chrome".into(),
            pid: 4242,
            app_key: "chrome".into(),
            name: "Google Chrome".into(),
            icon_base64: None,
            volume_percent: 72,
            is_muted: false,
            is_system_sounds: false,
        })
        .unwrap();
        assert_eq!(audio_sess["sessionId"], "chrome");
        assert_eq!(audio_sess["volumePercent"], 72);
        assert_eq!(audio_sess["isMuted"], false);
        assert_eq!(audio_sess["isSystemSounds"], false);

        let notif_state = serde_json::to_value(NotificationsState {
            items: vec![ShellNotification {
                id: "internal-1".into(),
                app_name: "LimzShell".into(),
                title: "Focus Complete".into(),
                body: "25m session finished".into(),
                timestamp_ms: 1_765_540_000_000,
                source: NotificationSource::Internal,
                is_read: false,
            }],
            unread_count: 1,
            dnd_enabled: false,
        })
        .unwrap();
        assert_eq!(notif_state["unreadCount"], 1);
        assert_eq!(notif_state["dndEnabled"], false);
        assert_eq!(notif_state["items"][0]["appName"], "LimzShell");
        assert_eq!(notif_state["items"][0]["timestampMs"], 1_765_540_000_000u64);
        assert_eq!(notif_state["items"][0]["source"], "internal");
        assert_eq!(notif_state["items"][0]["isRead"], false);

        let loc = serde_json::to_value(AccurateLocation {
            city: "Bandung".into(),
            latitude: -6.9175,
            longitude: 107.6191,
            source: "windows_location".into(),
        })
        .unwrap();
        assert_eq!(loc["city"], "Bandung");
        assert_eq!(loc["source"], "windows_location");

        let vol = serde_json::to_value(SystemVolumeEvent {
            level: 62,
            muted: false,
        })
        .unwrap();
        assert_eq!(vol["level"], 62);
        assert_eq!(vol["muted"], false);

        let bri = serde_json::to_value(SystemBrightnessEvent { level: 85 }).unwrap();
        assert_eq!(bri["level"], 85);

        let ctrl_open = serde_json::to_value(DockControlsOpenEvent { open: true }).unwrap();
        assert_eq!(ctrl_open["open"], true);

        let custom = serde_json::to_value(ShellCustomizationConfig::default()).unwrap();
        assert_eq!(custom["topPillSize"], "default");
        assert_eq!(custom["bottomDockSize"], "default");
        assert_eq!(custom["edgeIndicatorMode"], "always");
        assert_eq!(custom["autoHidePillInFullscreen"], true);
        assert_eq!(custom["topPillIdleAutoHide"], false);
        assert_eq!(custom["bottomDockIdleAutoHide"], false);
        assert_eq!(custom["cursorEdgePeekEnabled"], true);
        assert_eq!(custom["cursorPeekDelayMs"], 280);
        assert_eq!(custom["showIdleBattery"], true);
        assert_eq!(custom["notificationExpandEnabled"], true);
        assert_eq!(custom["notificationBannerDurationMs"], 4500);
        assert_eq!(custom["suppressNativeToasts"], true);
        assert_eq!(custom["hardwareHudEnabled"], true);
        assert_eq!(custom["pomodoroChimeEnabled"], true);
        assert_eq!(custom["pomodoroChimeVolume"], "medium");
        assert_eq!(custom["animationStyle"], "smooth");
        assert_eq!(custom["weatherLocationMode"], "auto");
        assert_eq!(custom["weatherManualCity"], "");
        assert_eq!(custom["targetMonitorId"], "primary");
        assert_eq!(custom["accentColor"], "indigo");
        assert_eq!(custom["surfaceTheme"], "obsidian");
        assert_eq!(custom["shapeProfile"], "pill");
        assert_eq!(custom["borderStyle"], "subtle");

        let mon = serde_json::to_value(MonitorInfo {
            id: r"\\.\DISPLAY2@1920,0:1920x1080".into(),
            name: "Display 2".into(),
            width: 1920,
            height: 1080,
            x: 1920,
            y: 0,
            scale_factor: 1.25,
            is_primary: false,
        })
        .unwrap();
        assert_eq!(mon["id"], r"\\.\DISPLAY2@1920,0:1920x1080");
        assert_eq!(mon["scaleFactor"], 1.25);
        assert_eq!(mon["isPrimary"], false);

        let partial: ShellCustomizationConfig = serde_json::from_str(
            r#"{"topPillSize":"large","edgeIndicatorMode":"maximize-only","cursorPeekDelayMs":999,"notificationBannerDurationMs":1234,"weatherLocationMode":"manual","weatherManualCity":"  Bandung \n  Barat  ","targetMonitorId":"  \u0000\\\\.\\DISPLAY2@1920,0:1920x1080\r\n  "}"#,
        )
        .unwrap();
        let sanitized = partial.sanitized();
        assert_eq!(sanitized.top_pill_size, ShellSizePreset::Large);
        assert_eq!(sanitized.bottom_dock_size, ShellSizePreset::Default);
        assert!(!sanitized.top_pill_idle_auto_hide);
        assert!(!sanitized.bottom_dock_idle_auto_hide);
        assert_eq!(
            sanitized.edge_indicator_mode,
            EdgeIndicatorMode::MaximizeOnly
        );
        assert_eq!(sanitized.cursor_peek_delay_ms, 280);
        assert_eq!(sanitized.notification_banner_duration_ms, 4500);
        assert_eq!(sanitized.weather_location_mode, WeatherLocationMode::Manual);
        assert_eq!(sanitized.weather_manual_city, "Bandung Barat");
        assert_eq!(
            sanitized.target_monitor_id,
            r"\\.\DISPLAY2@1920,0:1920x1080"
        );
        // Legacy JSON omitting accentColor and v1.6.0 theme/shape/border fields must default cleanly.
        assert_eq!(sanitized.accent_color, AccentColorPreset::Indigo);
        assert_eq!(sanitized.surface_theme, SurfaceThemePreset::Obsidian);
        assert_eq!(sanitized.shape_profile, ShellShapeProfile::Pill);
        assert_eq!(sanitized.border_style, ShellBorderStyle::Subtle);

        for (raw, expected) in [
            ("\"indigo\"", AccentColorPreset::Indigo),
            ("\"emerald\"", AccentColorPreset::Emerald),
            ("\"amber\"", AccentColorPreset::Amber),
            ("\"rose\"", AccentColorPreset::Rose),
            ("\"ice\"", AccentColorPreset::Ice),
        ] {
            let parsed: AccentColorPreset = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_string(&parsed).unwrap(), raw);
        }
    }

    #[test]
    fn surface_theme_shape_and_border_enums_roundtrip_and_backward_compat_v151() {
        assert_eq!(SurfaceThemePreset::default(), SurfaceThemePreset::Obsidian);
        assert_eq!(ShellShapeProfile::default(), ShellShapeProfile::Pill);
        assert_eq!(ShellBorderStyle::default(), ShellBorderStyle::Subtle);

        for (raw, expected) in [
            ("\"obsidian\"", SurfaceThemePreset::Obsidian),
            ("\"liquid-glass\"", SurfaceThemePreset::LiquidGlass),
            ("\"daylight-glass\"", SurfaceThemePreset::DaylightGlass),
            ("\"cyber-hud\"", SurfaceThemePreset::CyberHud),
            ("\"warm-studio\"", SurfaceThemePreset::WarmStudio),
        ] {
            let parsed: SurfaceThemePreset = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_string(&parsed).unwrap(), raw);
        }

        for (raw, expected) in [
            ("\"pill\"", ShellShapeProfile::Pill),
            ("\"squircle\"", ShellShapeProfile::Squircle),
            ("\"sharp\"", ShellShapeProfile::Sharp),
        ] {
            let parsed: ShellShapeProfile = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_string(&parsed).unwrap(), raw);
        }

        for (raw, expected) in [
            ("\"subtle\"", ShellBorderStyle::Subtle),
            ("\"crisp\"", ShellBorderStyle::Crisp),
        ] {
            let parsed: ShellBorderStyle = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_string(&parsed).unwrap(), raw);
        }

        assert!(serde_json::from_str::<SurfaceThemePreset>("\"unknown-theme\"").is_err());
        assert!(serde_json::from_str::<ShellShapeProfile>("\"hexagon\"").is_err());
        assert!(serde_json::from_str::<ShellBorderStyle>("\"thick\"").is_err());

        // Exact v1.5.1 config JSON without surfaceTheme/shapeProfile/borderStyle.
        let v151_json = r#"{
            "topPillSize": "compact",
            "bottomDockSize": "large",
            "edgeIndicatorMode": "always",
            "autoHidePillInFullscreen": true,
            "topPillIdleAutoHide": false,
            "bottomDockIdleAutoHide": false,
            "cursorEdgePeekEnabled": true,
            "cursorPeekDelayMs": 280,
            "showIdleBattery": true,
            "notificationExpandEnabled": true,
            "notificationBannerDurationMs": 4500,
            "suppressNativeToasts": true,
            "hardwareHudEnabled": true,
            "pomodoroChimeEnabled": true,
            "pomodoroChimeVolume": "medium",
            "animationStyle": "smooth",
            "weatherLocationMode": "auto",
            "weatherManualCity": "",
            "targetMonitorId": "primary",
            "accentColor": "emerald"
        }"#;
        let loaded_v151: ShellCustomizationConfig = serde_json::from_str(v151_json).unwrap();
        assert_eq!(loaded_v151.accent_color, AccentColorPreset::Emerald);
        assert_eq!(loaded_v151.surface_theme, SurfaceThemePreset::Obsidian);
        assert_eq!(loaded_v151.shape_profile, ShellShapeProfile::Pill);
        assert_eq!(loaded_v151.border_style, ShellBorderStyle::Subtle);

        // Full roundtrip with non-default Sprint A appearance fields.
        let custom = ShellCustomizationConfig {
            surface_theme: SurfaceThemePreset::DaylightGlass,
            shape_profile: ShellShapeProfile::Squircle,
            border_style: ShellBorderStyle::Crisp,
            accent_color: AccentColorPreset::Ice,
            ..ShellCustomizationConfig::default()
        };
        let serialized = serde_json::to_string(&custom).unwrap();
        let roundtripped: ShellCustomizationConfig = serde_json::from_str(&serialized).unwrap();
        assert_eq!(roundtripped, custom);
    }

    #[test]
    fn layout_mode_enums_roundtrip_and_backward_compat_v15x() {
        assert_eq!(TopPillLayoutMode::default(), TopPillLayoutMode::Floating);
        assert_eq!(
            BottomDockLayoutMode::default(),
            BottomDockLayoutMode::Floating
        );

        for (raw, expected) in [
            ("\"floating\"", TopPillLayoutMode::Floating),
            ("\"notch\"", TopPillLayoutMode::Notch),
        ] {
            let parsed: TopPillLayoutMode = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_string(&parsed).unwrap(), raw);
        }

        for (raw, expected) in [
            ("\"floating\"", BottomDockLayoutMode::Floating),
            ("\"attached-island\"", BottomDockLayoutMode::AttachedIsland),
            ("\"full-width-bar\"", BottomDockLayoutMode::FullWidthBar),
        ] {
            let parsed: BottomDockLayoutMode = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_string(&parsed).unwrap(), raw);
        }

        assert!(serde_json::from_str::<TopPillLayoutMode>("\"docked\"").is_err());
        assert!(serde_json::from_str::<BottomDockLayoutMode>("\"stretched\"").is_err());

        // Legacy v1.5.x JSON without topPillLayoutMode / bottomDockLayoutMode defaults to Floating.
        let legacy_json =
            r#"{"topPillSize":"default","bottomDockSize":"default","accentColor":"indigo"}"#;
        let loaded: ShellCustomizationConfig = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(loaded.top_pill_layout_mode, TopPillLayoutMode::Floating);
        assert_eq!(
            loaded.bottom_dock_layout_mode,
            BottomDockLayoutMode::Floating
        );

        // Full roundtrip with Notch + FullWidthBar.
        let custom = ShellCustomizationConfig {
            top_pill_layout_mode: TopPillLayoutMode::Notch,
            bottom_dock_layout_mode: BottomDockLayoutMode::FullWidthBar,
            ..ShellCustomizationConfig::default()
        };
        let value = serde_json::to_value(&custom).unwrap();
        assert_eq!(value["topPillLayoutMode"], "notch");
        assert_eq!(value["bottomDockLayoutMode"], "full-width-bar");
        let roundtripped: ShellCustomizationConfig = serde_json::from_value(value).unwrap();
        assert_eq!(roundtripped, custom);
    }

    #[test]
    fn sanitize_target_monitor_id_handles_empty_control_chars_and_length_cap() {
        assert_eq!(sanitize_target_monitor_id(""), "primary");
        assert_eq!(sanitize_target_monitor_id("   \n\t  "), "primary");
        assert_eq!(sanitize_target_monitor_id("PRIMARY"), "primary");
        assert_eq!(
            sanitize_target_monitor_id("  \u{0000}\\\\.\\DISPLAY1@0,0:1920x1080\r\n "),
            r"\\.\DISPLAY1@0,0:1920x1080"
        );
        let overlong = "a".repeat(200);
        assert_eq!(sanitize_target_monitor_id(&overlong).len(), 128);
    }

    #[test]
    fn microphone_and_privacy_models_serialize_to_camel_case() {
        let mic = serde_json::to_value(MicrophoneStatus {
            available: true,
            muted: true,
            device_name: Some("USB Mic".into()),
        })
        .unwrap();
        assert_eq!(mic["available"], true);
        assert_eq!(mic["muted"], true);
        assert_eq!(mic["deviceName"], "USB Mic");

        let privacy = serde_json::to_value(PrivacyIndicatorState {
            mic_active: true,
            camera_active: false,
            mic_apps: vec!["Discord".into()],
            camera_apps: vec![],
            mic_muted: true,
        })
        .unwrap();
        assert_eq!(privacy["micActive"], true);
        assert_eq!(privacy["cameraActive"], false);
        assert_eq!(privacy["micApps"][0], "Discord");
        assert_eq!(privacy["cameraApps"].as_array().unwrap().len(), 0);
        assert_eq!(privacy["micMuted"], true);
    }

    #[test]
    fn sanitize_shell_scale_percent_clamps_and_snaps_to_step_5() {
        assert_eq!(sanitize_shell_scale_percent(0), 75);
        assert_eq!(sanitize_shell_scale_percent(74), 75);
        assert_eq!(sanitize_shell_scale_percent(75), 75);
        assert_eq!(sanitize_shell_scale_percent(77), 75);
        assert_eq!(sanitize_shell_scale_percent(78), 80);
        assert_eq!(sanitize_shell_scale_percent(97), 95);
        assert_eq!(sanitize_shell_scale_percent(98), 100);
        assert_eq!(sanitize_shell_scale_percent(100), 100);
        assert_eq!(sanitize_shell_scale_percent(102), 100);
        assert_eq!(sanitize_shell_scale_percent(103), 105);
        assert_eq!(sanitize_shell_scale_percent(113), 115);
        assert_eq!(sanitize_shell_scale_percent(115), 115);
        assert_eq!(sanitize_shell_scale_percent(250), 115);
    }

    #[test]
    fn shell_customization_scale_fields_backward_compat_v160_and_sanitize() {
        let v160_json = r#"{
            "topPillSize": "default",
            "bottomDockSize": "compact",
            "surfaceTheme": "obsidian",
            "shapeProfile": "pill",
            "borderStyle": "subtle",
            "topPillLayoutMode": "floating",
            "bottomDockLayoutMode": "floating"
        }"#;
        let loaded: ShellCustomizationConfig = serde_json::from_str(v160_json).unwrap();
        assert_eq!(loaded.top_pill_scale_percent, 100);
        assert_eq!(loaded.bottom_dock_scale_percent, 100);

        let dirty: ShellCustomizationConfig =
            serde_json::from_str(r#"{"topPillScalePercent":62,"bottomDockScalePercent":113}"#)
                .unwrap();
        let clean = dirty.sanitized();
        assert_eq!(clean.top_pill_scale_percent, 75);
        assert_eq!(clean.bottom_dock_scale_percent, 115);

        let serialized = serde_json::to_value(&clean).unwrap();
        assert_eq!(serialized["topPillScalePercent"], 75);
        assert_eq!(serialized["bottomDockScalePercent"], 115);
    }
}
