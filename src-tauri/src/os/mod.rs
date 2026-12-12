use tauri::{AppHandle, Manager, WindowEvent};

use crate::commands::{battery, media, system};

pub mod fullscreen;
pub mod hooks;
pub mod taskbar;
pub mod wic;
pub mod window_pos;

/// Initializes native Windows OS integration subsystems for Phase 1 & Phase 2.
pub fn init_os_subsystems(app: &AppHandle) {
    window_pos::enforce_window_frameless_sync(app, "top-pill");
    window_pos::enforce_window_frameless_sync(app, "bottom-dock");
    let _ = window_pos::position_top_pill(app);
    let _ = window_pos::position_bottom_dock(app);

    if let Some(top_pill) = app.get_webview_window("top-pill") {
        let app_handle = app.clone();
        top_pill.on_window_event(move |event| match event {
            WindowEvent::ScaleFactorChanged { .. } => {
                window_pos::enforce_window_frameless(&app_handle, "top-pill");
                let _ = window_pos::position_top_pill(&app_handle);
            }
            WindowEvent::Focused(true) => {
                window_pos::enforce_window_frameless(&app_handle, "top-pill");
            }
            _ => {}
        });
    }

    if let Some(bottom_dock) = app.get_webview_window("bottom-dock") {
        let app_handle = app.clone();
        bottom_dock.on_window_event(move |event| match event {
            WindowEvent::ScaleFactorChanged { .. } => {
                window_pos::enforce_window_frameless(&app_handle, "bottom-dock");
                taskbar::refresh_work_area_on_display_change(&app_handle);
                let _ = window_pos::position_bottom_dock(&app_handle);
            }
            WindowEvent::Focused(true) => {
                window_pos::enforce_window_frameless(&app_handle, "bottom-dock");
            }
            _ => {}
        });
    }

    media::start_media_watcher(app);
    battery::start_battery_watcher(app);
    fullscreen::start_fullscreen_watcher(app);
    system::start_running_apps_watcher(app);
    window_pos::start_bottom_dock_hit_tester(app);
    taskbar::init_taskbar_subsystem(app);
}
