use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager};

use crate::models::{ShellCustomizationConfig, WeatherLocationMode};

pub const SHELL_CUSTOMIZATION_UPDATED_EVENT: &str = "shell-customization-updated";

#[derive(Default)]
pub struct ShellCustomizationSharedState {
    config: Mutex<ShellCustomizationConfig>,
    config_path: Mutex<Option<PathBuf>>,
}

fn resolve_customization_path(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(config_dir) = app.path().app_config_dir() {
        return Some(config_dir.join("shell-customization.json"));
    }
    env::var_os("APPDATA").map(|dir| {
        PathBuf::from(dir)
            .join("LimzShell")
            .join("shell-customization.json")
    })
}

fn load_customization_from_disk(path: Option<&PathBuf>) -> Option<ShellCustomizationConfig> {
    let file_path = path?;
    let raw = fs::read_to_string(file_path).ok()?;
    serde_json::from_str::<ShellCustomizationConfig>(&raw)
        .ok()
        .map(ShellCustomizationConfig::sanitized)
}

fn save_customization_to_disk(path: Option<&PathBuf>, config: &ShellCustomizationConfig) {
    let Some(file_path) = path else {
        return;
    };
    if let Some(parent) = file_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(config) {
        let _ = fs::write(file_path, json);
    }
}

pub fn current_hardware_hud_enabled(app: &AppHandle) -> bool {
    app.try_state::<ShellCustomizationSharedState>()
        .and_then(|s| s.config.lock().ok().map(|g| g.hardware_hud_enabled))
        .unwrap_or(true)
}

pub fn current_bottom_dock_idle_auto_hide(app: &AppHandle) -> bool {
    app.try_state::<ShellCustomizationSharedState>()
        .and_then(|s| s.config.lock().ok().map(|g| g.bottom_dock_idle_auto_hide))
        .unwrap_or(false)
}

pub fn current_weather_location_settings(app: &AppHandle) -> (WeatherLocationMode, String) {
    app.try_state::<ShellCustomizationSharedState>()
        .and_then(|s| {
            s.config
                .lock()
                .ok()
                .map(|g| (g.weather_location_mode, g.weather_manual_city.clone()))
        })
        .unwrap_or_default()
}

pub fn sync_customization_suppress_native_toasts(app: &AppHandle, suppress_native_toasts: bool) {
    let mut updated_snapshot: Option<ShellCustomizationConfig> = None;
    if let Some(state) = app.try_state::<ShellCustomizationSharedState>() {
        if let Ok(mut guard) = state.config.lock() {
            if guard.suppress_native_toasts != suppress_native_toasts {
                guard.suppress_native_toasts = suppress_native_toasts;
                let path = state.config_path.lock().ok().and_then(|p| p.clone());
                save_customization_to_disk(path.as_ref(), &guard);
                updated_snapshot = Some(guard.clone());
            }
        }
    }
    if let Some(cfg) = updated_snapshot {
        let _ = app.emit(SHELL_CUSTOMIZATION_UPDATED_EVENT, &cfg);
    }
}

fn apply_customization_to_backend(app: &AppHandle, config: &ShellCustomizationConfig) {
    crate::os::window_pos::apply_customization_runtime(app, config);
    let emergency_restored = crate::os::taskbar::is_session_emergency_restored(app);
    crate::os::flyout_cloak::set_hardware_osd_suppression_enabled(
        !emergency_restored && config.hardware_hud_enabled,
    );
    crate::os::taskbar::sync_suppress_native_toasts_from_customization(
        app,
        config.suppress_native_toasts,
    );
}

/// Loads persisted `shell-customization.json` on startup and applies runtime hooks to `window_pos` & `flyout_cloak`.
pub fn init_shell_customization(app: &AppHandle) {
    let path = resolve_customization_path(app);
    let loaded =
        load_customization_from_disk(path.as_ref()).unwrap_or_else(|| ShellCustomizationConfig {
            suppress_native_toasts: crate::os::taskbar::current_persisted_suppress_native_toasts(
                app,
            ),
            ..ShellCustomizationConfig::default()
        });

    if let Some(state) = app.try_state::<ShellCustomizationSharedState>() {
        if let Ok(mut p_guard) = state.config_path.lock() {
            *p_guard = path;
        }
        if let Ok(mut c_guard) = state.config.lock() {
            *c_guard = loaded.clone();
        }
    }

    apply_customization_to_backend(app, &loaded);
}

#[tauri::command]
pub fn get_shell_customization(app: AppHandle) -> ShellCustomizationConfig {
    app.try_state::<ShellCustomizationSharedState>()
        .and_then(|s| s.config.lock().ok().map(|g| g.clone()))
        .unwrap_or_default()
}

#[tauri::command]
pub fn set_shell_customization(
    app: AppHandle,
    config: ShellCustomizationConfig,
) -> Result<ShellCustomizationConfig, String> {
    let sanitized = config.sanitized();
    if let Some(state) = app.try_state::<ShellCustomizationSharedState>() {
        if let Ok(mut guard) = state.config.lock() {
            *guard = sanitized.clone();
        }
        let path = state.config_path.lock().ok().and_then(|p| p.clone());
        save_customization_to_disk(path.as_ref(), &sanitized);
    }

    apply_customization_to_backend(&app, &sanitized);
    let _ = app.emit(SHELL_CUSTOMIZATION_UPDATED_EVENT, &sanitized);
    Ok(sanitized)
}
