use std::sync::Arc;

pub mod commands;
pub mod models;
pub mod os;

struct SingleInstanceGuard(windows::Win32::Foundation::HANDLE);

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

fn try_acquire_named_mutex(name: windows::core::PCWSTR) -> Option<SingleInstanceGuard> {
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, HANDLE,
    };
    use windows::Win32::System::Threading::CreateMutexW;

    unsafe {
        match CreateMutexW(None, false, name) {
            Ok(handle) => {
                if GetLastError() == ERROR_ALREADY_EXISTS {
                    let _ = CloseHandle(handle);
                    return None;
                }
                Some(SingleInstanceGuard(handle))
            }
            Err(err) if err.code() == ERROR_ACCESS_DENIED.into() => None,
            Err(_) => Some(SingleInstanceGuard(HANDLE::default())),
        }
    }
}

pub fn run() {
    let _log_guard = os::diagnostics::init_logging();
    os::diagnostics::log_boot_step("logging_ready");

    let launched_via_autostart = std::env::args().any(|arg| arg == "--autostart");
    let Some(_instance_guard) =
        try_acquire_named_mutex(windows::core::w!("Local\\LimzShell_SingleInstance_Mutex"))
    else {
        tracing::info!(target: "limzshell::boot", "Another instance holds the single-instance mutex; exiting");
        return;
    };
    os::diagnostics::log_boot_step("single_instance_acquired");

    os::taskbar::install_panic_restore_hook();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Disable tao Raw Input registration so Windows keeps delivering WH_KEYBOARD_LL events when LimzShell windows hold focus.
        .device_event_filter(tauri::DeviceEventFilter::Always)
        .manage(os::window_pos::TopPillLayoutState::default())
        .manage(os::window_pos::BottomDockLayoutState::default())
        .manage(os::taskbar::TaskbarSharedState::default())
        .manage(Arc::new(commands::media::MediaSharedState::default()))
        .manage(os::fullscreen::FullscreenSharedState::default())
        .manage(Arc::new(commands::stash::StashSharedState::default()))
        .manage(Arc::new(commands::stash::ClipboardSharedState::default()))
        .manage(commands::battery::BatterySharedState::default())
        .manage(Arc::new(
            commands::notifications::NotificationsSharedState::default(),
        ))
        .manage(commands::system::SystemSharedState::default())
        .manage(commands::system::AppsSharedState::default())
        .manage(commands::system::ShellCustomizationSharedState::default())
        .manage(commands::search::SearchAppsState::default())
        .manage(commands::search::AppLaunchStatsState::default())
        .manage(commands::preview::WindowPreviewCache::default())
        .manage(commands::updater::UpdaterSharedState::default())
        .setup(move |app| {
            os::init_os_subsystems(app.handle(), launched_via_autostart);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::media::get_current_media,
            commands::media::media_play_pause,
            commands::media::media_next,
            commands::media::media_previous,
            commands::media::seek_media_position,
            commands::media::get_media_state,
            commands::media::media_control,
            os::window_pos::set_top_pill_interactive_rects,
            os::window_pos::clear_top_pill_alert_peek,
            os::window_pos::set_bottom_dock_interactive_rects,
            os::diagnostics::get_diagnostics_report,
            os::caffeine::get_caffeine_status,
            os::caffeine::set_caffeine_preset,
            os::privacy::get_privacy_status,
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
            commands::system::sync_pinned_apps_allowlist,
            commands::system::get_autostart_enabled,
            commands::system::set_autostart_enabled,
            commands::system::get_shell_customization,
            commands::system::set_shell_customization,
            commands::system::list_available_monitors,
            commands::weather::get_accurate_location,
            commands::search::get_installed_apps,
            commands::search::get_app_icons_batch,
            commands::search::get_app_launch_stats,
            commands::search::record_app_launch,
            commands::search::launch_search_app,
            commands::search::execute_system_command,
            commands::search::copy_search_result,
            commands::search::hide_search_panel,
            commands::search::toggle_search_panel,
            commands::search::hide_window_switcher,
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
            commands::controls::get_microphone_status,
            commands::controls::set_microphone_mute,
            commands::controls::toggle_microphone_mute,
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
            commands::dropzone::dropzone_zip_files,
            commands::dropzone::dropzone_process_images,
            commands::dropzone::dropzone_reveal_path,
            commands::updater::get_app_version,
            commands::updater::check_for_app_update,
            commands::updater::install_app_update,
        ])
        .build(tauri::generate_context!())
        .unwrap_or_else(|err| {
            tracing::error!(target: "limzshell::boot", "tauri_build failed: {err}");
            commands::system::log_autostart_error("tauri_build", &format!("{err}"));
            panic!("error while building LimzShell application: {err}");
        });
    os::diagnostics::log_boot_step("tauri_built");

    app.run(|app_handle, event| {
        if matches!(
            event,
            tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
        ) {
            os::taskbar::shutdown_and_restore(Some(app_handle));
        }
    });
}

#[cfg(test)]
#[test]
#[ignore]
fn export_ipc_bindings() {
    models::ts_export::export_ipc_bindings_to_disk();
}

#[cfg(test)]
#[test]
fn ipc_bindings_are_in_sync() {
    models::ts_export::assert_ipc_bindings_in_sync();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_instance_mutex_blocks_second_handle_until_first_drops() {
        let wide: Vec<u16> = format!("Local\\LimzShell_Test_Mutex_{}\0", std::process::id())
            .encode_utf16()
            .collect();
        let name = windows::core::PCWSTR(wide.as_ptr());

        let first = try_acquire_named_mutex(name);
        assert!(first.is_some());
        assert!(try_acquire_named_mutex(name).is_none());

        drop(first);
        let reacquired = try_acquire_named_mutex(name);
        assert!(reacquired.is_some());
    }
}
