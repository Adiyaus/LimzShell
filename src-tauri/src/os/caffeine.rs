use tauri::AppHandle;

pub use limzshell_core::os::caffeine::{
    preset_duration, shutdown_caffeine, CaffeineStateMachine, CAFFEINE_STATUS_CHANGED_EVENT,
};

use crate::models::{CaffeinePreset, CaffeineStatus};
use crate::os::tauri_event_sink;

pub fn init_caffeine_subsystem(app: &AppHandle) {
    limzshell_core::os::caffeine::init_caffeine_subsystem(tauri_event_sink(app));
}

#[tauri::command]
pub fn get_caffeine_status(app: AppHandle) -> CaffeineStatus {
    limzshell_core::os::caffeine::get_caffeine_status(tauri_event_sink(&app))
}

#[tauri::command]
pub fn set_caffeine_preset(
    app: AppHandle,
    preset: CaffeinePreset,
) -> Result<CaffeineStatus, String> {
    limzshell_core::os::caffeine::set_caffeine_preset(tauri_event_sink(&app), preset)
}
