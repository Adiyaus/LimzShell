use serde::{Deserialize, Serialize};
use ts_rs::TS;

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
