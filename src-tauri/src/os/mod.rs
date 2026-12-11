use tauri::{AppHandle, Manager, WindowEvent};

use crate::commands::media;

pub mod fullscreen;
pub mod hooks;
pub mod taskbar;
pub mod window_pos;

/// Initializes native Windows OS integration subsystems for Phase 1.
pub fn init_os_subsystems(app: &AppHandle) {
    let _ = window_pos::position_top_pill(app);

    if let Some(top_pill) = app.get_webview_window("top-pill") {
        let app_handle = app.clone();
        top_pill.on_window_event(move |event| {
            if matches!(event, WindowEvent::ScaleFactorChanged { .. }) {
                let _ = window_pos::position_top_pill(&app_handle);
            }
        });
    }

    media::start_media_watcher(app);
    fullscreen::start_fullscreen_watcher(app);
}
