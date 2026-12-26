use tauri::AppHandle;

pub use limzshell_core::services::controls::{
    deduplicate_and_sort_wifi_networks, merge_and_sort_bluetooth_devices,
    read_network_and_radios_core as read_network_and_radios, WifiNetworkCandidate,
};

use crate::commands::battery::bt_battery_lookup_by_name;
use crate::models::{BluetoothDeviceInfo, WifiNetwork};

/// Attempts to toggle the Wi-Fi radio via WinRT `Radio::SetStateAsync`; returns new enabled state.
#[tauri::command]
pub async fn toggle_wifi_radio() -> Result<bool, String> {
    tokio::task::spawn_blocking(limzshell_core::services::controls::toggle_wifi_radio_core)
        .await
        .map_err(|e| format!("Wi-Fi toggle task failed: {e}"))?
}

/// Scans and lists available Wi-Fi networks using Win32 Native Wi-Fi API.
#[tauri::command]
pub async fn list_wifi_networks(trigger_scan: Option<bool>) -> Result<Vec<WifiNetwork>, String> {
    let do_scan = trigger_scan.unwrap_or(false);
    tokio::task::spawn_blocking(move || {
        limzshell_core::services::controls::list_wifi_networks_core(do_scan)
    })
    .await
    .map_err(|e| format!("Wi-Fi scan task failed: {e}"))?
}

/// Connects to a saved Wi-Fi profile matching `ssid` via `WlanConnect` (with silent `netsh` fallback).
#[tauri::command]
pub async fn connect_wifi(ssid: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        limzshell_core::services::controls::connect_wifi_core(&ssid)
    })
    .await
    .map_err(|e| format!("Wi-Fi connect task failed: {e}"))?
}

/// Disconnects active WLAN interfaces via Win32 `WlanDisconnect`.
#[tauri::command]
pub async fn disconnect_wifi() -> Result<(), String> {
    tokio::task::spawn_blocking(limzshell_core::services::controls::disconnect_wifi_core)
        .await
        .map_err(|e| format!("Wi-Fi disconnect task failed: {e}"))?
}

/// Attempts to toggle the Bluetooth radio via WinRT `Radio::SetStateAsync`; returns new enabled state.
#[tauri::command]
pub async fn toggle_bluetooth_radio() -> Result<bool, String> {
    tokio::task::spawn_blocking(limzshell_core::services::controls::toggle_bluetooth_radio_core)
        .await
        .map_err(|e| format!("Bluetooth toggle task failed: {e}"))?
}

/// Lists paired Bluetooth Classic and BLE devices with live connection status and battery info.
#[tauri::command]
pub async fn list_bluetooth_devices(app: AppHandle) -> Result<Vec<BluetoothDeviceInfo>, String> {
    tokio::task::spawn_blocking(move || {
        let battery_map = bt_battery_lookup_by_name(&app);
        limzshell_core::services::controls::list_bluetooth_devices_core(&battery_map)
    })
    .await
    .map_err(|e| format!("Bluetooth devices query failed: {e}"))
}
