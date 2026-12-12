use std::sync::Arc;

pub mod commands;
pub mod models;
pub mod os;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    os::taskbar::install_panic_restore_hook();

    let app = tauri::Builder::default()
        // Disable tao Raw Input registration so Windows keeps delivering WH_KEYBOARD_LL events when LimzShell windows hold focus.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .manage(os::window_pos::TopPillLayoutState::default())
        .manage(os::window_pos::BottomDockLayoutState::default())
        .manage(os::taskbar::TaskbarSharedState::default())
        .manage(Arc::new(commands::media::MediaSharedState::default()))
        .manage(os::fullscreen::FullscreenSharedState::default())
        .manage(commands::stash::StashSharedState::default())
        .manage(commands::stash::ClipboardSharedState::default())
        .manage(commands::battery::BatterySharedState::default())
        .manage(commands::notifications::NotificationsSharedState::default())
        .manage(commands::system::SystemSharedState::default())
        .manage(commands::system::AppsSharedState::default())
        .manage(commands::search::SearchAppsState::default())
        .manage(commands::preview::WindowPreviewCache::default())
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
            os::window_pos::set_top_pill_interactive_rects,
            os::window_pos::set_bottom_dock_interactive_rects,
            os::fullscreen::get_fullscreen_state,
            os::taskbar::get_taskbar_settings,
            os::taskbar::set_taskbar_settings,
            os::taskbar::get_dock_visibility_state,
            os::taskbar::emergency_restore_taskbar,
            os::taskbar::quit_limzshell,
            commands::battery::get_battery_devices,
            commands::system::get_system_stats,
            commands::system::open_task_manager,
            commands::system::list_open_windows,
            commands::system::get_running_apps,
            commands::system::get_app_icon,
            commands::system::get_windows_taskbar_pins,
            commands::system::focus_or_toggle_window,
            commands::system::close_window,
            commands::system::launch_app,
            commands::weather::get_accurate_location,
            commands::search::get_installed_apps,
            commands::search::launch_search_app,
            commands::search::execute_system_command,
            commands::search::copy_search_result,
            commands::search::hide_search_overlay,
            commands::search::toggle_search_overlay,
            commands::search::hide_switcher_overlay,
            commands::search::set_switcher_sticky_mode,
            commands::search::sync_switcher_selection,
            commands::search::commit_switcher_window,
            commands::search::get_switcher_windows,
            commands::preview::get_window_preview,
            commands::preview::get_app_window_previews,
            commands::controls::get_quick_controls_state,
            commands::controls::set_master_volume,
            commands::controls::set_master_mute,
            commands::controls::list_audio_output_devices,
            commands::controls::set_default_audio_device,
            commands::controls::list_audio_sessions,
            commands::controls::set_app_session_volume,
            commands::controls::set_app_session_mute,
            commands::notifications::get_notifications_state,
            commands::notifications::push_shell_notification,
            commands::notifications::dismiss_notification,
            commands::notifications::clear_all_notifications,
            commands::notifications::mark_notifications_read,
            commands::notifications::set_dnd_enabled,
            commands::controls::set_brightness,
            commands::controls::toggle_wifi_radio,
            commands::controls::list_wifi_networks,
            commands::controls::connect_wifi,
            commands::controls::disconnect_wifi,
            commands::controls::toggle_bluetooth_radio,
            commands::controls::list_bluetooth_devices,
            commands::controls::open_windows_settings,
            commands::controls::trigger_quick_settings,
            commands::stash::get_stash_items,
            commands::stash::add_stash_item,
            commands::stash::remove_stash_item,
            commands::stash::clear_stash,
            commands::stash::open_stash_item,
            commands::stash::copy_stash_item_to_clipboard,
            commands::stash::start_stash_drag,
            commands::stash::get_clipboard_history,
            commands::stash::copy_clipboard_item,
            commands::stash::toggle_pin_clipboard_item,
            commands::stash::delete_clipboard_item,
            commands::stash::clear_clipboard_history,
        ])
        .build(tauri::generate_context!())
        .expect("error while building LimzShell application");

    app.run(|app_handle, event| {
        if matches!(
            event,
            tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
        ) {
            os::taskbar::shutdown_and_restore(Some(app_handle));
        }
    });
}
