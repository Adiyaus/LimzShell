use std::sync::Arc;

use tauri::{AppHandle, Manager};

pub use limzshell_core::services::media::{
    clamp_seek_position_ms, compute_seek_target_ticks, compute_timeline_secs, detect_image_mime,
    encode_thumbnail_bytes_with_downscaler, format_source_app_name, invalidate_stale_media_on_skip,
    is_same_media_track, ms_to_windows_ticks, perform_seek_position, perform_transport_command,
    read_live_snapshot_from_smtc, sanitize_media_state, should_refresh_thumbnail, MediaAction,
    MediaSharedState, MAX_THUMBNAIL_FALLBACK_BYTES, MEDIA_CHANGED_EVENT, MEDIA_THUMBNAIL_MAX_DIM,
};

use crate::models::MediaState;
use crate::os::tauri_event_sink;

fn invalidate_and_resync_after_skip(app: &AppHandle) {
    let Some(shared) = app.try_state::<Arc<MediaSharedState>>() else {
        return;
    };
    let sink = tauri_event_sink(app);
    limzshell_core::services::media::invalidate_and_resync_after_skip(&shared, sink.as_ref());
}

/// Starts the event-driven WinRT SMTC watcher thread (zero tight polling).
pub fn start_media_watcher(app: &AppHandle) {
    let shared = app
        .try_state::<Arc<MediaSharedState>>()
        .map(|s| Arc::clone(&s))
        .unwrap_or_else(|| Arc::new(MediaSharedState::default()));
    limzshell_core::services::media::start_media_watcher(shared, tauri_event_sink(app));
}

/// Retrieves the active WinRT SMTC media session state.
#[tauri::command]
pub async fn get_current_media(app: AppHandle) -> Result<MediaState, String> {
    if let Some(shared) = app.try_state::<Arc<MediaSharedState>>() {
        if let Some(state) = shared.current_state_if_ready() {
            return Ok(state);
        }
    }

    tokio::task::spawn_blocking(read_live_snapshot_from_smtc)
        .await
        .map_err(|e| format!("media snapshot task failed: {e}"))
}

/// Seeks the active SMTC media session to `position_ms` (clamped to `[0, duration_ms]`).
#[tauri::command]
pub async fn seek_media_position(app: AppHandle, position_ms: u64) -> Result<(), String> {
    let applied = tokio::task::spawn_blocking(move || perform_seek_position(position_ms))
        .await
        .map_err(|e| format!("media seek task failed: {e}"))??;

    if let Some((clamped_ms, target_ticks)) = applied {
        if let Some(shared) = app.try_state::<Arc<MediaSharedState>>() {
            let sink = tauri_event_sink(&app);
            shared.apply_seek_update(sink.as_ref(), clamped_ms, target_ticks);
        }
    }

    Ok(())
}

/// Toggles play/pause on the active Windows SMTC media session.
#[tauri::command]
pub async fn media_play_pause() -> Result<bool, String> {
    tokio::task::spawn_blocking(|| perform_transport_command("play_pause"))
        .await
        .map_err(|e| format!("media play/pause task failed: {e}"))?
}

/// Skips to the next track on the active Windows SMTC media session.
#[tauri::command]
pub async fn media_next(app: AppHandle) -> Result<bool, String> {
    let executed = tokio::task::spawn_blocking(|| perform_transport_command("next"))
        .await
        .map_err(|e| format!("media next task failed: {e}"))??;
    if executed {
        invalidate_and_resync_after_skip(&app);
    }
    Ok(executed)
}

/// Skips to the previous track on the active Windows SMTC media session.
#[tauri::command]
pub async fn media_previous(app: AppHandle) -> Result<bool, String> {
    let executed = tokio::task::spawn_blocking(|| perform_transport_command("previous"))
        .await
        .map_err(|e| format!("media previous task failed: {e}"))??;
    if executed {
        invalidate_and_resync_after_skip(&app);
    }
    Ok(executed)
}

/// Alias command preserved for Phase 0 IPC compatibility (`get_current_media`).
#[tauri::command]
pub async fn get_media_state(app: AppHandle) -> Result<MediaState, String> {
    get_current_media(app).await
}

/// Dispatches transport control action (`play_pause`, `next`, `previous`) to SMTC.
#[tauri::command]
pub async fn media_control(app: AppHandle, action: String) -> Result<bool, String> {
    let is_skip = action == "next" || action == "previous";
    let executed = tokio::task::spawn_blocking(move || perform_transport_command(&action))
        .await
        .map_err(|e| format!("media control task failed: {e}"))??;
    if executed && is_skip {
        invalidate_and_resync_after_skip(&app);
    }
    Ok(executed)
}
