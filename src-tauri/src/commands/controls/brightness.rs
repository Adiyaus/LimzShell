/// Adjusts screen brightness via WMI (`WmiMonitorBrightnessMethods`) or DXVA2 DDC/CI fallback.
#[tauri::command]
pub async fn set_brightness(percent: u8) -> Result<u8, String> {
    tokio::task::spawn_blocking(move || {
        limzshell_core::services::hud::set_brightness_blocking(percent)
    })
    .await
    .map_err(|e| format!("Brightness update task failed: {e}"))?
}
