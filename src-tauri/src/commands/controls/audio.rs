use tauri::{AppHandle, Emitter, Manager};

pub use limzshell_core::services::controls::{
    apply_microphone_mute_core, deduplicate_and_sort_audio_sessions, is_audio_endpoint_not_found,
    read_microphone_status_core as read_microphone_status, should_sync_secondary_capture_device,
    RawAudioSessionEntry,
};
pub use limzshell_core::services::hud::{percent_to_scalar, scalar_to_percent};

use crate::commands::system::AppsSharedState;
use crate::models::{AudioOutputDevice, AudioSessionVolume, MicrophoneStatus};

use super::MIC_STATUS_CHANGED_EVENT;

/// Sets Windows master render endpoint volume (`0..=100`).
#[tauri::command]
pub async fn set_master_volume(percent: u8) -> Result<u8, String> {
    tokio::task::spawn_blocking(move || {
        limzshell_core::services::hud::set_master_volume_blocking(percent)
    })
    .await
    .map_err(|e| format!("Volume update task failed: {e}"))?
}

/// Sets Windows master render endpoint mute state.
#[tauri::command]
pub async fn set_master_mute(muted: bool) -> Result<bool, String> {
    tokio::task::spawn_blocking(move || {
        limzshell_core::services::hud::set_master_mute_blocking(muted)
    })
    .await
    .map_err(|e| format!("Mute update task failed: {e}"))?
}

/// Enumerates active Windows audio output devices (`eRender`) and marks the current default endpoint.
#[tauri::command]
pub async fn list_audio_output_devices() -> Result<Vec<AudioOutputDevice>, String> {
    tokio::task::spawn_blocking(limzshell_core::services::controls::list_audio_output_devices_core)
        .await
        .map_err(|e| format!("Audio output devices query failed: {e}"))?
}

/// Switches the default Windows audio output endpoint across console, multimedia, and call roles.
#[tauri::command]
pub async fn set_default_audio_device(device_id: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || {
        limzshell_core::services::controls::set_default_audio_device_core(&device_id)
    })
    .await
    .map_err(|e| format!("Switch default audio device failed: {e}"))?
}

/// Lists per-app audio sessions on the default render endpoint (`IAudioSessionManager2`).
#[tauri::command]
pub async fn list_audio_sessions(app: AppHandle) -> Result<Vec<AudioSessionVolume>, String> {
    tokio::task::spawn_blocking(move || {
        let apps_state = app.try_state::<AppsSharedState>();
        let icon_cache = apps_state.as_ref().map(|s| &s.icon_cache);
        limzshell_core::services::controls::list_audio_sessions_core(icon_cache, true)
    })
    .await
    .map_err(|e| format!("Audio session mixer query failed: {e}"))?
}

/// Sets volume (`0..=100`) on all active Core Audio sessions belonging to `session_id` (`app_key`).
#[tauri::command]
pub async fn set_app_session_volume(session_id: String, percent: u8) -> Result<u8, String> {
    tokio::task::spawn_blocking(move || {
        limzshell_core::services::controls::set_app_session_volume_core(&session_id, percent)
    })
    .await
    .map_err(|e| format!("App volume update failed: {e}"))?
}

/// Sets mute state on all active Core Audio sessions belonging to `session_id` (`app_key`).
#[tauri::command]
pub async fn set_app_session_mute(session_id: String, muted: bool) -> Result<bool, String> {
    tokio::task::spawn_blocking(move || {
        limzshell_core::services::controls::set_app_session_mute_core(&session_id, muted)
    })
    .await
    .map_err(|e| format!("App mute update failed: {e}"))?
}

/// Returns current default microphone availability, mute state, and friendly name.
#[tauri::command]
pub async fn get_microphone_status() -> Result<MicrophoneStatus, String> {
    tokio::task::spawn_blocking(read_microphone_status)
        .await
        .map_err(|e| format!("Microphone status query failed: {e}"))
}

/// Sets global microphone mute state on default capture endpoints and emits `mic-status-changed`.
#[tauri::command]
pub async fn set_microphone_mute(app: AppHandle, muted: bool) -> Result<MicrophoneStatus, String> {
    let status = tokio::task::spawn_blocking(move || apply_microphone_mute_core(muted))
        .await
        .map_err(|e| format!("Microphone mute update failed: {e}"))??;
    if status.available {
        let _ = app.emit(MIC_STATUS_CHANGED_EVENT, &status);
    }
    Ok(status)
}

/// Toggles global microphone mute state on default capture endpoints and emits `mic-status-changed`.
#[tauri::command]
pub async fn toggle_microphone_mute(app: AppHandle) -> Result<MicrophoneStatus, String> {
    let status = tokio::task::spawn_blocking(|| {
        let current = read_microphone_status();
        if !current.available {
            return Ok(current);
        }
        apply_microphone_mute_core(!current.muted)
    })
    .await
    .map_err(|e| format!("Microphone mute toggle failed: {e}"))??;
    if status.available {
        let _ = app.emit(MIC_STATUS_CHANGED_EVENT, &status);
    }
    Ok(status)
}
