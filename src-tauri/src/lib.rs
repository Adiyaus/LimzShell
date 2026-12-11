use std::sync::Arc;

pub mod commands;
pub mod models;
pub mod os;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(os::window_pos::TopPillLayoutState::default())
        .manage(Arc::new(commands::media::MediaSharedState::default()))
        .manage(os::fullscreen::FullscreenSharedState::default())
        .setup(|app| {
            os::init_os_subsystems(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::media::get_current_media,
            commands::media::media_play_pause,
            commands::media::media_next,
            commands::media::media_previous,
            commands::media::get_media_state,
            commands::media::media_control,
            os::window_pos::set_top_pill_bounds,
            os::fullscreen::get_fullscreen_state,
            commands::battery::get_battery_devices,
            commands::system::get_system_stats,
            commands::system::list_open_windows,
            commands::stash::get_stash_items,
            commands::stash::add_stash_item,
            commands::stash::remove_stash_item,
            commands::stash::clear_stash,
        ])
        .run(tauri::generate_context!())
        .expect("error while running LimzShell application");
}
