use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};

pub use limzshell_core::services::notifications::{
    clean_notification_app_name, fetch_windows_notifications, filetime_to_unix_ms,
    is_arrived_notification_eligible, merge_notifications_snapshot, parse_toast_xml_texts,
    read_wpndatabase_from_dir, stop_notification_watcher, unescape_xml_entities,
    NotificationsSharedState,
};

use crate::models::{NotificationsState, ShellNotification};
use crate::os::{tauri_event_sink, window_pos};

pub const NOTIFICATIONS_UPDATED_EVENT: &str = "notifications-updated";
pub const NOTIFICATION_ARRIVED_EVENT: &str = "notification-arrived";
const INCOMING_NOTIFICATION_PEEK_MS: u64 = 4600;

fn emit_notifications_snapshot(app: &AppHandle, snapshot: &NotificationsState) {
    let _ = app.emit(NOTIFICATIONS_UPDATED_EVENT, snapshot);
}

pub(crate) fn emit_incoming_notification_banner(app: &AppHandle, notification: &ShellNotification) {
    window_pos::trigger_top_pill_alert_peek(app, INCOMING_NOTIFICATION_PEEK_MS);
    let target = window_pos::active_pill_window_label(app);
    let _ = app.emit_to(target, NOTIFICATION_ARRIVED_EVENT, notification);
}

pub fn start_notification_watcher(app: &AppHandle) {
    let Some(state) = app.try_state::<Arc<NotificationsSharedState>>() else {
        return;
    };
    limzshell_core::services::notifications::start_notification_watcher(
        Arc::clone(&state),
        tauri_event_sink(app),
    );
}

#[tauri::command]
pub async fn get_notifications_state(app: AppHandle) -> Result<NotificationsState, String> {
    let windows_items = tokio::task::spawn_blocking(fetch_windows_notifications)
        .await
        .map_err(|e| format!("Notification refresh failed: {e}"))?;
    let state = app
        .try_state::<Arc<NotificationsSharedState>>()
        .ok_or_else(|| String::from("Notifications state not initialized"))?;
    let (snapshot, arrived) = state.sync_windows_items(windows_items);
    if let Some(snap) = snapshot {
        emit_notifications_snapshot(&app, &snap);
    }
    if let Some(notif) = arrived {
        emit_incoming_notification_banner(&app, &notif);
    }
    state.current_snapshot()
}

#[tauri::command]
pub async fn push_shell_notification(
    app: AppHandle,
    id: Option<String>,
    app_name: String,
    title: String,
    body: String,
    suppress_banner: Option<bool>,
) -> Result<NotificationsState, String> {
    let state = app
        .try_state::<Arc<NotificationsSharedState>>()
        .ok_or_else(|| String::from("Notifications state not initialized"))?;
    let (snapshot, banner) =
        state.push_internal(id, app_name, title, body, suppress_banner.unwrap_or(false))?;
    emit_notifications_snapshot(&app, &snapshot);
    if let Some(entry) = banner {
        emit_incoming_notification_banner(&app, &entry);
    }
    Ok(snapshot)
}

#[tauri::command]
pub async fn dismiss_notification(
    app: AppHandle,
    id: String,
) -> Result<NotificationsState, String> {
    let state = app
        .try_state::<Arc<NotificationsSharedState>>()
        .ok_or_else(|| String::from("Notifications state not initialized"))?;
    let snapshot = state.dismiss(&id)?;
    emit_notifications_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn clear_all_notifications(app: AppHandle) -> Result<NotificationsState, String> {
    let state = app
        .try_state::<Arc<NotificationsSharedState>>()
        .ok_or_else(|| String::from("Notifications state not initialized"))?;
    let snapshot = state.clear_all()?;
    emit_notifications_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn mark_notifications_read(app: AppHandle) -> Result<NotificationsState, String> {
    let state = app
        .try_state::<Arc<NotificationsSharedState>>()
        .ok_or_else(|| String::from("Notifications state not initialized"))?;
    let snapshot = state.mark_all_read()?;
    emit_notifications_snapshot(&app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn set_dnd_enabled(app: AppHandle, enabled: bool) -> Result<NotificationsState, String> {
    let state = app
        .try_state::<Arc<NotificationsSharedState>>()
        .ok_or_else(|| String::from("Notifications state not initialized"))?;
    let snapshot = state.set_dnd(enabled)?;
    emit_notifications_snapshot(&app, &snapshot);
    Ok(snapshot)
}
