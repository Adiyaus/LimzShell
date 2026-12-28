use std::sync::Arc;

use limzshell_core::events::{HardwareHudKind, ShellEvent, ShellEventSink};
use limzshell_core::models::{SystemBrightnessEvent, SystemVolumeEvent};
use tauri::{AppHandle, Emitter, Manager, WindowEvent};

use crate::commands::{battery, controls, media, notifications, search, stash, system};

pub(crate) struct TauriEventSink(AppHandle);

impl ShellEventSink for TauriEventSink {
    fn emit(&self, event: ShellEvent) {
        match event {
            ShellEvent::MediaUpdated(state) => {
                let _ = self.0.emit(media::MEDIA_CHANGED_EVENT, &state);
            }
            ShellEvent::BatteryUpdated(devices) => {
                let _ = self.0.emit(battery::BATTERY_UPDATED_EVENT, &devices);
            }
            ShellEvent::CaffeineUpdated(status) => {
                let _ = self
                    .0
                    .emit(caffeine::CAFFEINE_STATUS_CHANGED_EVENT, &status);
            }
            ShellEvent::PrivacyUpdated(state) => {
                let _ = self.0.emit(privacy::PRIVACY_STATUS_CHANGED_EVENT, &state);
            }
            ShellEvent::NotificationsUpdated(snapshot) => {
                let _ = self
                    .0
                    .emit(notifications::NOTIFICATIONS_UPDATED_EVENT, &snapshot);
            }
            ShellEvent::IncomingNotification(notif) => {
                notifications::emit_incoming_notification_banner(&self.0, &notif);
            }
            ShellEvent::StashUpdated(items) => {
                let _ = self.0.emit(stash::STASH_UPDATED_EVENT, &items);
            }
            ShellEvent::ClipboardUpdated(items) => {
                let _ = self.0.emit(stash::CLIPBOARD_UPDATED_EVENT, &items);
            }
            ShellEvent::HardwareHudUpdated(ev) => match ev.kind {
                HardwareHudKind::Volume => {
                    let _ = self.0.emit(
                        controls::SYSTEM_VOLUME_CHANGED_EVENT,
                        &SystemVolumeEvent {
                            level: ev.level,
                            muted: ev.muted,
                        },
                    );
                }
                HardwareHudKind::Brightness => {
                    let _ = self.0.emit(
                        controls::SYSTEM_BRIGHTNESS_CHANGED_EVENT,
                        &SystemBrightnessEvent { level: ev.level },
                    );
                }
            },
            ShellEvent::DockAppsUpdated(apps) => {
                let _ = self.0.emit(system::RUNNING_APPS_CHANGED_EVENT, &apps);
            }
            ShellEvent::FullscreenChanged(ev) => {
                let _ = self.0.emit(fullscreen::FULLSCREEN_CHANGED_EVENT, &ev);
            }
            ShellEvent::WeatherUpdated(_)
            | ShellEvent::StatsUpdated(_)
            | ShellEvent::WinSearchToggle
            | ShellEvent::AltTabStep { .. }
            | ShellEvent::AltTabCommit
            | ShellEvent::AltTabCancel
            | ShellEvent::AltTabCloseSelected
            | ShellEvent::AudioSessionsUpdated(_)
            | ShellEvent::NetworkRadioUpdated(_)
            | ShellEvent::SettingsUpdated(_)
            | ShellEvent::UpdateStatusUpdated(_) => {}
        }
    }
}

pub(crate) fn tauri_event_sink(app: &AppHandle) -> Arc<dyn ShellEventSink> {
    Arc::new(TauriEventSink(app.clone()))
}

pub mod caffeine;
pub mod diagnostics;
pub mod flyout_cloak;
pub mod fullscreen;
pub mod hooks;
pub mod privacy;
pub mod taskbar;
pub mod webview_memory;
pub mod wic;
pub mod window_pos;

/// Initializes native Windows OS integration subsystems for Phase 1 & Phase 2.
pub fn init_os_subsystems(app: &AppHandle, launched_via_autostart: bool) {
    diagnostics::log_boot_step("init_os_subsystems_start");
    system::auto_heal_autostart_on_launch();
    window_pos::enforce_window_frameless_sync(app, "top-pill");
    window_pos::enforce_window_frameless_sync(app, "bottom-dock");
    window_pos::register_top_pill_power_notifications(app);
    if let Err(err) = window_pos::position_top_pill(app) {
        tracing::warn!(target: "limzshell::window_pos", "position_top_pill failed: {err}");
    }
    if let Err(err) = window_pos::position_bottom_dock(app) {
        tracing::warn!(target: "limzshell::window_pos", "position_bottom_dock failed: {err}");
    }
    diagnostics::log_boot_step("windows_positioned");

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
            WindowEvent::Focused(false) => {
                hooks::handle_bottom_dock_blur(&app_handle);
            }
            _ => {}
        });
    }

    media::start_media_watcher(app);
    caffeine::init_caffeine_subsystem(app);
    privacy::init_privacy_subsystem(app);
    battery::start_battery_watcher(app);
    controls::start_controls_watchers(app);
    notifications::start_notification_watcher(app);
    stash::start_clipboard_watcher(app);
    fullscreen::start_fullscreen_watcher(app);
    flyout_cloak::start_flyout_cloak_watcher();
    system::start_running_apps_watcher(app);
    diagnostics::log_boot_step("watchers_started");
    window_pos::start_unified_overlay_hit_tester(app);
    taskbar::init_taskbar_subsystem(app, launched_via_autostart);
    diagnostics::log_boot_step("taskbar_initialized");
    system::init_shell_customization(app);
    webview_memory::set_memory_usage_target(
        app,
        "top-pill",
        webview_memory::WebViewMemoryTarget::Low,
    );
    webview_memory::set_memory_usage_target(
        app,
        "bottom-dock",
        webview_memory::WebViewMemoryTarget::Low,
    );
    system::init_launch_allowlist(app);
    search::start_installed_apps_prewarm(app);
    if let Err(err) = hooks::install_keyboard_hook(app) {
        tracing::warn!(target: "limzshell::hooks", "Keyboard hook warning: {err}");
        if launched_via_autostart {
            system::log_autostart_error("install_keyboard_hook", &err);
        }
    }
    diagnostics::log_boot_step("init_os_subsystems_done");
}
