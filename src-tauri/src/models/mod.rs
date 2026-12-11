use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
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
    pub source_app: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PomodoroPhase {
    #[default]
    Idle,
    Focus,
    ShortBreak,
    LongBreak,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PomodoroState {
    pub phase: PomodoroPhase,
    pub is_running: bool,
    pub remaining_secs: u64,
    pub total_secs: u64,
    pub completed_sessions: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BatterySourceKind {
    Laptop,
    BluetoothLe,
    BluetoothClassic,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StashItem {
    pub id: String,
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub mime_hint: Option<String>,
    pub added_at_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SystemStats {
    pub cpu_usage_percent: f32,
    pub memory_used_mb: u64,
    pub memory_total_mb: u64,
    pub memory_usage_percent: f32,
    pub uptime_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowInfo {
    pub hwnd: isize,
    pub title: String,
    pub process_name: String,
    pub executable_path: Option<String>,
    pub is_minimized: bool,
    pub is_focused: bool,
    pub monitor_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct FullscreenEvent {
    pub is_fullscreen: bool,
    pub reason: Option<String>,
    pub foreground_hwnd: Option<isize>,
    pub bypass_hooks: bool,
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
        assert!(fs.get("foregroundHwnd").is_some());
        assert!(fs.get("bypassHooks").is_some());
    }
}
