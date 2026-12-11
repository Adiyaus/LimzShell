use crate::models::MediaState;

/// Retrieves the active WinRT SMTC media session state (Phase 1 implementation).
#[tauri::command]
pub async fn get_media_state() -> Result<MediaState, String> {
    Ok(MediaState::default())
}

/// Sends a playback transport command (`play_pause`, `next`, `previous`) to SMTC (Phase 1).
#[tauri::command]
pub async fn media_control(action: String) -> Result<bool, String> {
    match action.as_str() {
        "play_pause" | "next" | "previous" => Ok(false),
        other => Err(format!("Unsupported media control action: {other}")),
    }
}
