use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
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
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub position_ms: u64,
    #[serde(default)]
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub duration_ms: u64,
    #[serde(default)]
    pub can_seek: bool,
    pub source_app: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum PomodoroPhase {
    #[default]
    Idle,
    Focus,
    ShortBreak,
    LongBreak,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct PomodoroState {
    pub phase: PomodoroPhase,
    pub is_running: bool,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub remaining_secs: u64,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub total_secs: u64,
    pub completed_sessions: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StartPomodoroEvent {
    pub minutes: u32,
    pub auto_start: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum NotificationSource {
    Internal,
    Windows,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct ShellNotification {
    pub id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    #[cfg_attr(feature = "ts-export", ts(type = "number"))]
    pub timestamp_ms: u64,
    pub source: NotificationSource,
    pub is_read: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-export", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct NotificationsState {
    pub items: Vec<ShellNotification>,
    pub unread_count: u32,
    pub dnd_enabled: bool,
}
