use crate::models::BatteryDevice;

/// Queries laptop power status and connected Bluetooth peripheral batteries (Phase 2).
#[tauri::command]
pub async fn get_battery_devices() -> Result<Vec<BatteryDevice>, String> {
    Ok(Vec::new())
}
