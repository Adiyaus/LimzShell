use std::collections::HashMap;
use std::sync::Arc;

use tauri::{AppHandle, Manager};

pub use limzshell_core::services::battery::{
    battery_from_power_status, clean_bluetooth_device_name, collect_all_batteries,
    extract_bt_address_from_instance_id, is_pnp_bt_device_connected, merge_battery_devices,
    notify_power_status_changed, replace_laptop_battery, BatterySharedState, BATTERY_UPDATED_EVENT,
};

use crate::models::BatteryDevice;
use crate::os::tauri_event_sink;

/// Returns cached (or freshly collected) Bluetooth device battery percentages keyed by lowercase name.
pub(crate) fn bt_battery_lookup_by_name(app: &AppHandle) -> HashMap<String, u8> {
    let state = app.try_state::<BatterySharedState>();
    limzshell_core::services::battery::bt_battery_lookup_by_name(state.as_deref())
}

/// Starts a lightweight 15-second battery monitor plus an instant `WM_POWERBROADCAST` listener.
pub fn start_battery_watcher(app: &AppHandle) {
    let shared = app
        .try_state::<BatterySharedState>()
        .map(|s| (*s).clone())
        .unwrap_or_default();
    let pause_app = app.clone();
    limzshell_core::services::battery::start_battery_watcher(
        shared,
        tauri_event_sink(app),
        Arc::new(move || crate::os::window_pos::are_all_overlays_hidden_and_idle(&pause_app)),
    );
}

/// Queries laptop power status and connected Bluetooth peripheral batteries.
#[tauri::command]
pub async fn get_battery_devices(app: AppHandle) -> Result<Vec<BatteryDevice>, String> {
    if let Some(state) = app.try_state::<BatterySharedState>() {
        if let Some(cached) = state.cached_devices_if_ready() {
            return Ok(cached);
        }
    }

    let snapshot = tokio::task::spawn_blocking(collect_all_batteries)
        .await
        .map_err(|e| format!("Battery query failed: {e}"))?;

    if let Some(state) = app.try_state::<BatterySharedState>() {
        state.store_snapshot(snapshot.clone());
    }

    Ok(snapshot)
}
