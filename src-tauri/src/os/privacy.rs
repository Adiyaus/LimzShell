use std::sync::Arc;

use tauri::AppHandle;

pub use limzshell_core::os::privacy::{
    clean_non_packaged_app_name, clean_packaged_app_name, has_privacy_state_changed,
    is_consent_entry_active, normalize_active_app_names, notify_privacy_refresh,
    shutdown_privacy_monitor, MAX_PRIVACY_APPS, PRIVACY_STATUS_CHANGED_EVENT,
};

use crate::commands::controls::audio::read_microphone_status;
use crate::models::PrivacyIndicatorState;
use crate::os::tauri_event_sink;

fn mic_muted_reader() -> limzshell_core::os::privacy::MicMutedReader {
    Arc::new(|| read_microphone_status().muted)
}

pub fn init_privacy_subsystem(app: &AppHandle) {
    limzshell_core::os::privacy::init_privacy_subsystem(tauri_event_sink(app), mic_muted_reader());
}

#[tauri::command]
pub fn get_privacy_status(app: AppHandle) -> PrivacyIndicatorState {
    limzshell_core::os::privacy::get_privacy_status(tauri_event_sink(&app), mic_muted_reader())
}
