use std::sync::atomic::Ordering;
use std::sync::Arc;

use super::CoreBridge;
use limzshell_core::events::ShellEvent;
use limzshell_core::models::{ShellCustomizationConfig, TaskbarSettings};
use limzshell_core::os::autostart::{
    autostart_status_note as os_autostart_status_note,
    is_autostart_enabled as os_is_autostart_enabled,
    set_autostart_enabled as os_set_autostart_enabled,
};
use limzshell_core::os::flyout_cloak::{
    set_hardware_osd_suppression_enabled, set_toast_suppression_enabled, RectBounds,
};
use limzshell_core::os::keyboard_hook::set_hook_interception_flags;
use limzshell_core::os::keyboard_hook::set_switcher_active_core;
use limzshell_core::os::taskbar::{
    apply_native_work_area_reservation, hide_windows_taskbar_core,
    resolve_default_taskbar_settings_path, restore_windows_taskbar_core,
    save_taskbar_settings_to_disk, TaskbarHideHookGuard,
};
use limzshell_core::services::customization::{
    resolve_default_customization_path, save_customization_to_path,
};
use limzshell_core::services::notifications::effective_toast_suppression_enabled;
use limzshell_core::services::updater::{
    check_latest_release_blocking, current_app_version, download_and_verify_installer_blocking,
    launch_verified_installer, UpdaterPhase, UpdaterStatus,
};

impl CoreBridge {
    pub fn is_autostart_enabled(&self) -> bool {
        os_is_autostart_enabled().unwrap_or(false)
    }

    pub fn autostart_status_note(&self) -> &'static str {
        os_autostart_status_note()
    }

    pub fn set_autostart_enabled(&self, enabled: bool) -> bool {
        os_set_autostart_enabled(enabled).unwrap_or_else(|_| self.is_autostart_enabled())
    }

    pub fn updater_status_snapshot(&self) -> UpdaterStatus {
        self.latest_updater
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn check_for_updates_async(&self) {
        if self.updater_busy.swap(true, Ordering::AcqRel) {
            return;
        }
        let sink = Arc::clone(&self.sink);
        let busy = Arc::clone(&self.updater_busy);
        sink.emit(ShellEvent::UpdateStatusUpdated(UpdaterStatus {
            current_version: current_app_version().to_string(),
            phase: UpdaterPhase::Checking,
        }));
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-updater-check"))
            .spawn(move || {
                let next_phase = match check_latest_release_blocking() {
                    Ok(Some(info)) => UpdaterPhase::UpdateAvailable {
                        latest_version: info.version,
                        installer_name: info.installer_name,
                        installer_url: info.installer_url,
                        checksums_url: info.checksums_url,
                    },
                    Ok(None) => UpdaterPhase::UpToDate,
                    Err(err) => UpdaterPhase::Error(err),
                };
                sink.emit(ShellEvent::UpdateStatusUpdated(UpdaterStatus {
                    current_version: current_app_version().to_string(),
                    phase: next_phase,
                }));
                busy.store(false, Ordering::Release);
            });
    }

    pub fn download_update_async(&self) {
        let current = self.updater_status_snapshot();
        let UpdaterPhase::UpdateAvailable {
            latest_version,
            installer_name,
            installer_url,
            checksums_url,
        } = current.phase
        else {
            return;
        };
        if self.updater_busy.swap(true, Ordering::AcqRel) {
            return;
        }
        let sink = Arc::clone(&self.sink);
        let busy = Arc::clone(&self.updater_busy);
        sink.emit(ShellEvent::UpdateStatusUpdated(UpdaterStatus {
            current_version: current_app_version().to_string(),
            phase: UpdaterPhase::Downloading {
                latest_version: latest_version.clone(),
                percent: 0,
            },
        }));
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-updater-dl"))
            .spawn(move || {
                let sink_prog = Arc::clone(&sink);
                let ver_prog = latest_version.clone();
                let res = download_and_verify_installer_blocking(
                    &installer_name,
                    &installer_url,
                    checksums_url.as_deref(),
                    move |percent| {
                        sink_prog.emit(ShellEvent::UpdateStatusUpdated(UpdaterStatus {
                            current_version: current_app_version().to_string(),
                            phase: UpdaterPhase::Downloading {
                                latest_version: ver_prog.clone(),
                                percent,
                            },
                        }));
                    },
                );
                let next_phase = match res {
                    Ok(installer_path) => UpdaterPhase::ReadyToInstall {
                        latest_version,
                        installer_path,
                    },
                    Err(err) => UpdaterPhase::Error(err),
                };
                sink.emit(ShellEvent::UpdateStatusUpdated(UpdaterStatus {
                    current_version: current_app_version().to_string(),
                    phase: next_phase,
                }));
                busy.store(false, Ordering::Release);
            });
    }

    pub fn install_downloaded_update(&self) -> Result<(), String> {
        let status = self.updater_status_snapshot();
        let UpdaterPhase::ReadyToInstall { installer_path, .. } = status.phase else {
            return Err(String::from("No verified update ready to install."));
        };
        launch_verified_installer(&installer_path)
    }

    pub fn taskbar_settings(&self) -> TaskbarSettings {
        self.taskbar_settings.clone()
    }

    pub fn hook_flags(&self) -> (bool, bool) {
        (self.intercept_win_key, self.intercept_alt_tab)
    }

    pub fn set_hook_flags(&mut self, intercept_win: bool, intercept_alt_tab: bool) {
        self.intercept_win_key = intercept_win;
        self.intercept_alt_tab = intercept_alt_tab;
        self.taskbar_settings.enable_custom_hooks = intercept_win || intercept_alt_tab;
        set_hook_interception_flags(intercept_win, intercept_alt_tab);
        save_taskbar_settings_to_disk(
            resolve_default_taskbar_settings_path().as_deref(),
            &self.taskbar_settings,
        );
    }

    pub fn set_switcher_active(&self, active: bool) {
        set_switcher_active_core(active);
    }

    pub fn save_and_apply_customization(
        &mut self,
        config: &ShellCustomizationConfig,
        hide_taskbar: bool,
        monitor: RectBounds,
        scale: f32,
    ) {
        if let Some(path) = resolve_default_customization_path() {
            let _ = save_customization_to_path(&path, config);
        }
        self.suppress_native_toasts_pref
            .store(config.suppress_native_toasts, Ordering::Release);
        if let Ok(access) = self.notification_access.lock() {
            set_toast_suppression_enabled(effective_toast_suppression_enabled(
                config.suppress_native_toasts,
                *access,
            ));
        }
        set_hardware_osd_suppression_enabled(config.hardware_hud_enabled);
        if let Ok(mut guard) = self.active_target_monitor.lock() {
            *guard = Some(monitor);
        }

        if hide_taskbar != self.taskbar_settings.hide_taskbar {
            self.taskbar_settings.hide_taskbar = hide_taskbar;
            if hide_taskbar {
                hide_windows_taskbar_core();
                let _ = apply_native_work_area_reservation(
                    monitor,
                    scale as f64,
                    true,
                    self.taskbar_settings.maximized_behavior,
                    config,
                );
                if self._taskbar_hook.is_none() {
                    self._taskbar_hook = Some(TaskbarHideHookGuard::install_on_current_ui_thread());
                }
            } else {
                self._taskbar_hook = None;
                restore_windows_taskbar_core();
            }
        } else if hide_taskbar {
            let _ = apply_native_work_area_reservation(
                monitor,
                scale as f64,
                true,
                self.taskbar_settings.maximized_behavior,
                config,
            );
        }
        self.taskbar_settings.suppress_native_toasts = config.suppress_native_toasts;
        save_taskbar_settings_to_disk(
            resolve_default_taskbar_settings_path().as_deref(),
            &self.taskbar_settings,
        );
    }
}
