use tauri::{AppHandle, Manager, WindowEvent};

use crate::commands::{battery, media, system};

pub mod fullscreen;
pub mod hooks;
pub mod taskbar;
pub mod wic;
pub mod window_pos;

/// Initializes native Windows OS integration subsystems for Phase 1 & Phase 2.
pub fn init_os_subsystems(app: &AppHandle) {
    let _ = window_pos::position_top_pill(app);
    let _ = window_pos::position_bottom_dock(app);

    if let Some(top_pill) = app.get_webview_window("top-pill") {
        let app_handle = app.clone();
        top_pill.on_window_event(move |event| {
            if matches!(event, WindowEvent::ScaleFactorChanged { .. }) {
                let _ = window_pos::position_top_pill(&app_handle);
            }
        });
    }

    if let Some(bottom_dock) = app.get_webview_window("bottom-dock") {
        let app_handle = app.clone();
        bottom_dock.on_window_event(move |event| {
            if matches!(event, WindowEvent::ScaleFactorChanged { .. }) {
                let _ = window_pos::position_bottom_dock(&app_handle);
            }
        });
    }

    media::start_media_watcher(app);
    battery::start_battery_watcher(app);
    fullscreen::start_fullscreen_watcher(app);
    system::start_running_apps_watcher(app);
    window_pos::start_bottom_dock_hit_tester(app);
}
