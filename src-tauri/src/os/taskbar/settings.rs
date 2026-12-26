use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;

use crate::models::{DockVisibilityEvent, MaximizedDockBehavior, TaskbarSettings};
use crate::os::{flyout_cloak, hooks, window_pos};

use super::autohide::set_dock_auto_hidden;
use super::restore::{
    hide_windows_taskbar, restore_windows_taskbar, shutdown_and_restore, trigger_emergency_restore,
};
use super::workarea::sync_work_area_for_settings;

pub const TASKBAR_SETTINGS_CHANGED_EVENT: &str = "taskbar-settings-changed";

pub struct TaskbarSharedState {
    settings: Mutex<TaskbarSettings>,
    settings_path: Mutex<Option<PathBuf>>,
    session_emergency_restored: AtomicBool,
    auto_hidden: AtomicBool,
    pub(super) overlay_autohide_override: AtomicBool,
    last_non_self_hwnd: Mutex<Option<isize>>,
    watcher_notify: Arc<Notify>,
}

impl Default for TaskbarSharedState {
    fn default() -> Self {
        Self {
            settings: Mutex::new(TaskbarSettings::default()),
            settings_path: Mutex::new(None),
            session_emergency_restored: AtomicBool::new(false),
            auto_hidden: AtomicBool::new(false),
            overlay_autohide_override: AtomicBool::new(false),
            last_non_self_hwnd: Mutex::new(None),
            watcher_notify: Arc::new(Notify::new()),
        }
    }
}

impl TaskbarSharedState {
    pub(super) fn effective_settings(&self) -> TaskbarSettings {
        let persisted = self
            .settings
            .lock()
            .ok()
            .map(|g| g.clone())
            .unwrap_or_default();
        let emergency_restored = self.session_emergency_restored.load(Ordering::Acquire);
        resolve_effective_taskbar_settings(&persisted, emergency_restored)
    }

    pub(super) fn init_loaded(&self, path: Option<PathBuf>, loaded: TaskbarSettings) {
        self.session_emergency_restored
            .store(false, Ordering::Release);
        if let Ok(mut path_guard) = self.settings_path.lock() {
            *path_guard = path;
        }
        if let Ok(mut settings_guard) = self.settings.lock() {
            *settings_guard = loaded;
        }
    }

    pub(super) fn set_emergency_restored(&self, restored: bool) {
        self.session_emergency_restored
            .store(restored, Ordering::Release);
    }

    pub(super) fn swap_auto_hidden(&self, hidden: bool) -> bool {
        self.auto_hidden.swap(hidden, Ordering::AcqRel)
    }

    pub(super) fn set_overlay_autohide_override(&self, hold: bool) {
        self.overlay_autohide_override
            .store(hold, Ordering::Release);
    }

    pub(super) fn last_non_self_hwnd(&self) -> Option<isize> {
        self.last_non_self_hwnd.lock().ok().and_then(|g| *g)
    }

    pub(super) fn set_last_non_self_hwnd(&self, hwnd: isize) {
        if let Ok(mut guard) = self.last_non_self_hwnd.lock() {
            *guard = Some(hwnd);
        }
    }

    pub(super) fn watcher_notify(&self) -> Arc<Notify> {
        Arc::clone(&self.watcher_notify)
    }

    pub(super) fn notify_watcher(&self) {
        self.watcher_notify.notify_one();
    }
}

pub fn resolve_effective_taskbar_settings(
    persisted: &TaskbarSettings,
    session_emergency_restored: bool,
) -> TaskbarSettings {
    TaskbarSettings {
        hide_taskbar: persisted.hide_taskbar && !session_emergency_restored,
        maximized_behavior: persisted.maximized_behavior,
        enable_custom_hooks: persisted.enable_custom_hooks,
        suppress_native_toasts: persisted.suppress_native_toasts && !session_emergency_restored,
    }
}

pub fn apply_ui_taskbar_settings_update(
    persisted: &TaskbarSettings,
    session_emergency_restored: bool,
    requested_hide_taskbar: bool,
    requested_maximized_behavior: MaximizedDockBehavior,
    requested_enable_custom_hooks: Option<bool>,
    requested_suppress_native_toasts: Option<bool>,
) -> (TaskbarSettings, bool, TaskbarSettings) {
    // Only an explicit UI toggle resets the in-memory emergency override or changes persisted hide_taskbar.
    let next_emergency_restored = if requested_hide_taskbar {
        false
    } else {
        session_emergency_restored
    };
    let next_persisted = TaskbarSettings {
        hide_taskbar: if requested_hide_taskbar {
            true
        } else if session_emergency_restored {
            persisted.hide_taskbar
        } else {
            false
        },
        maximized_behavior: requested_maximized_behavior,
        enable_custom_hooks: requested_enable_custom_hooks.unwrap_or(persisted.enable_custom_hooks),
        suppress_native_toasts: requested_suppress_native_toasts
            .unwrap_or(persisted.suppress_native_toasts),
    };
    let effective = resolve_effective_taskbar_settings(&next_persisted, next_emergency_restored);
    (next_persisted, next_emergency_restored, effective)
}

pub(super) fn resolve_settings_path(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(config_dir) = app.path().app_config_dir() {
        return Some(config_dir.join("taskbar-settings.json"));
    }
    std::env::var_os("APPDATA").map(|dir| {
        PathBuf::from(dir)
            .join("LimzShell")
            .join("taskbar-settings.json")
    })
}

pub(super) fn load_settings_from_disk(path: Option<&PathBuf>) -> TaskbarSettings {
    let Some(file_path) = path else {
        return TaskbarSettings::default();
    };
    fs::read_to_string(file_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<TaskbarSettings>(&raw).ok())
        .unwrap_or_default()
}

fn save_settings_to_disk(path: Option<&PathBuf>, settings: &TaskbarSettings) {
    let Some(file_path) = path else {
        return;
    };
    if let Some(parent) = file_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = fs::write(file_path, json);
    }
}

pub(super) fn apply_settings_to_os(app: &AppHandle, settings: &TaskbarSettings) {
    if settings.hide_taskbar {
        let _ = hide_windows_taskbar();
    } else {
        let _ = restore_windows_taskbar();
    }

    let emergency_restored = app
        .try_state::<TaskbarSharedState>()
        .map(|s| s.session_emergency_restored.load(Ordering::Acquire))
        .unwrap_or(false);
    flyout_cloak::set_emergency_restored(emergency_restored);
    flyout_cloak::set_toast_suppression_enabled(settings.suppress_native_toasts);
    flyout_cloak::set_hardware_osd_suppression_enabled(
        !emergency_restored && crate::commands::system::current_hardware_hud_enabled(app),
    );

    sync_work_area_for_settings(app, settings);
    window_pos::set_bottom_dock_taskbar_hidden_flag(app, settings.hide_taskbar);
    hooks::set_hooks_enabled(Some(app), settings.enable_custom_hooks);

    if settings.maximized_behavior != MaximizedDockBehavior::AutoHide
        && !crate::commands::system::current_bottom_dock_idle_auto_hide(app)
    {
        set_dock_auto_hidden(app, false, None);
    }

    if let Some(state) = app.try_state::<TaskbarSharedState>() {
        state.notify_watcher();
    }
}

/// Returns whether emergency restore (`Ctrl+Alt+Shift+R`) is active for the current session.
pub fn is_session_emergency_restored(app: &AppHandle) -> bool {
    app.try_state::<TaskbarSharedState>()
        .map(|s| s.session_emergency_restored.load(Ordering::Acquire))
        .unwrap_or(false)
}

/// Returns the persisted `suppress_native_toasts` value from `TaskbarSharedState`.
pub fn current_persisted_suppress_native_toasts(app: &AppHandle) -> bool {
    app.try_state::<TaskbarSharedState>()
        .and_then(|s| s.settings.lock().ok().map(|g| g.suppress_native_toasts))
        .unwrap_or(true)
}

/// Synchronizes `suppress_native_toasts` into `TaskbarSharedState` + `flyout_cloak` when updated via `ShellCustomizationConfig`.
pub fn sync_suppress_native_toasts_from_customization(
    app: &AppHandle,
    suppress_native_toasts: bool,
) {
    let mut changed_effective: Option<TaskbarSettings> = None;
    if let Some(state) = app.try_state::<TaskbarSharedState>() {
        let mut persisted_changed = false;
        if let Ok(mut guard) = state.settings.lock() {
            if guard.suppress_native_toasts != suppress_native_toasts {
                guard.suppress_native_toasts = suppress_native_toasts;
                persisted_changed = true;
            }
            if persisted_changed {
                let path = state.settings_path.lock().ok().and_then(|p| p.clone());
                save_settings_to_disk(path.as_ref(), &guard);
            }
        }
        let effective = state.effective_settings();
        flyout_cloak::set_toast_suppression_enabled(effective.suppress_native_toasts);
        if persisted_changed {
            changed_effective = Some(effective);
        }
    } else {
        flyout_cloak::set_toast_suppression_enabled(suppress_native_toasts);
    }

    if let Some(effective) = changed_effective {
        let _ = app.emit(TASKBAR_SETTINGS_CHANGED_EVENT, &effective);
    }
}

/// Returns the current effective Shell & Taskbar state for the active session.
#[tauri::command]
pub fn get_taskbar_settings(app: AppHandle) -> TaskbarSettings {
    app.try_state::<TaskbarSharedState>()
        .map(|s| s.effective_settings())
        .unwrap_or_default()
}

/// Updates Shell & Taskbar configuration live and persists user preference locally.
#[tauri::command]
pub fn set_taskbar_settings(
    app: AppHandle,
    hide_taskbar: bool,
    maximized_behavior: MaximizedDockBehavior,
    enable_custom_hooks: Option<bool>,
    suppress_native_toasts: Option<bool>,
) -> Result<TaskbarSettings, String> {
    let effective = if let Some(state) = app.try_state::<TaskbarSharedState>() {
        let current_persisted = state
            .settings
            .lock()
            .ok()
            .map(|g| g.clone())
            .unwrap_or_default();
        let was_restored = state.session_emergency_restored.load(Ordering::Acquire);
        let (next_persisted, next_restored, effective) = apply_ui_taskbar_settings_update(
            &current_persisted,
            was_restored,
            hide_taskbar,
            maximized_behavior,
            enable_custom_hooks,
            suppress_native_toasts,
        );

        state
            .session_emergency_restored
            .store(next_restored, Ordering::Release);
        if let Ok(mut guard) = state.settings.lock() {
            *guard = next_persisted.clone();
        }
        let path = state.settings_path.lock().ok().and_then(|p| p.clone());
        save_settings_to_disk(path.as_ref(), &next_persisted);
        effective
    } else {
        TaskbarSettings {
            hide_taskbar,
            maximized_behavior,
            enable_custom_hooks: enable_custom_hooks.unwrap_or(true),
            suppress_native_toasts: suppress_native_toasts.unwrap_or(true),
        }
    };

    apply_settings_to_os(&app, &effective);
    if let Some(toast_pref) = suppress_native_toasts {
        crate::commands::system::sync_customization_suppress_native_toasts(&app, toast_pref);
    }
    let _ = app.emit(TASKBAR_SETTINGS_CHANGED_EVENT, &effective);
    Ok(effective)
}

/// Returns current maximized auto-hide visibility state for `bottom-dock`.
#[tauri::command]
pub fn get_dock_visibility_state(app: AppHandle) -> DockVisibilityEvent {
    let auto_hidden = app
        .try_state::<TaskbarSharedState>()
        .map(|s| s.auto_hidden.load(Ordering::Acquire))
        .unwrap_or(false);
    DockVisibilityEvent {
        auto_hidden,
        reason: if auto_hidden {
            Some(String::from("maximized"))
        } else {
            None
        },
    }
}

/// Immediately restores the Windows taskbar and turns `hide_taskbar` off (same as `Ctrl+Alt+Shift+R`).
#[tauri::command]
pub fn emergency_restore_taskbar(app: AppHandle) -> TaskbarSettings {
    trigger_emergency_restore(&app)
}

/// Restores the native Windows taskbar synchronously and quits LimzShell cleanly.
#[tauri::command]
pub fn quit_limzshell(app: AppHandle) {
    shutdown_and_restore(Some(&app));
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emergency_restore_override_preserves_disk_preference_and_allows_rehide() {
        let persisted = TaskbarSettings {
            hide_taskbar: true,
            maximized_behavior: MaximizedDockBehavior::AutoHide,
            enable_custom_hooks: true,
            suppress_native_toasts: true,
        };

        let effective_after_restore = resolve_effective_taskbar_settings(&persisted, true);
        assert!(!effective_after_restore.hide_taskbar);
        assert!(!effective_after_restore.suppress_native_toasts);
        assert!(persisted.hide_taskbar);
        assert!(persisted.suppress_native_toasts);

        let (persisted_after_mode, restored_still_on, effective_after_mode) =
            apply_ui_taskbar_settings_update(
                &persisted,
                true,
                false,
                MaximizedDockBehavior::WorkArea,
                Some(false),
                None,
            );
        assert!(persisted_after_mode.hide_taskbar);
        assert_eq!(
            persisted_after_mode.maximized_behavior,
            MaximizedDockBehavior::WorkArea
        );
        assert!(!persisted_after_mode.enable_custom_hooks);
        assert!(persisted_after_mode.suppress_native_toasts);
        assert!(restored_still_on);
        assert!(!effective_after_mode.hide_taskbar);

        let (persisted_rehidden, restored_cleared, effective_rehidden) =
            apply_ui_taskbar_settings_update(
                &persisted_after_mode,
                restored_still_on,
                true,
                MaximizedDockBehavior::WorkArea,
                None,
                Some(false),
            );
        assert!(persisted_rehidden.hide_taskbar);
        assert!(!persisted_rehidden.enable_custom_hooks);
        assert!(!persisted_rehidden.suppress_native_toasts);
        assert!(!restored_cleared);
        assert!(effective_rehidden.hide_taskbar);
        assert!(!effective_rehidden.suppress_native_toasts);

        let (persisted_off, restored_off, effective_off) = apply_ui_taskbar_settings_update(
            &persisted_rehidden,
            restored_cleared,
            false,
            MaximizedDockBehavior::Float,
            Some(true),
            Some(true),
        );
        assert!(!persisted_off.hide_taskbar);
        assert!(persisted_off.enable_custom_hooks);
        assert!(persisted_off.suppress_native_toasts);
        assert!(!restored_off);
        assert!(!effective_off.hide_taskbar);
    }
}
