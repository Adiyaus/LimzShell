use std::env;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager};

use crate::models::{
    BottomDockLayoutMode, MonitorInfo, ShellCustomizationConfig, TopPillLayoutMode,
    WeatherLocationMode, TARGET_MONITOR_PRIMARY,
};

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

pub fn current_target_monitor_id(app: &AppHandle) -> String {
    app.try_state::<ShellCustomizationSharedState>()
        .and_then(|s| s.config.lock().ok().map(|g| g.target_monitor_id.clone()))
        .unwrap_or_else(|| String::from(TARGET_MONITOR_PRIMARY))
}

pub fn current_top_pill_layout_mode(app: &AppHandle) -> TopPillLayoutMode {
    app.try_state::<ShellCustomizationSharedState>()
        .and_then(|s| s.config.lock().ok().map(|g| g.top_pill_layout_mode))
        .unwrap_or_default()
}

pub fn current_bottom_dock_layout_mode(app: &AppHandle) -> BottomDockLayoutMode {
    app.try_state::<ShellCustomizationSharedState>()
        .and_then(|s| s.config.lock().ok().map(|g| g.bottom_dock_layout_mode))
        .unwrap_or_default()
}

pub fn current_shell_customization(app: &AppHandle) -> ShellCustomizationConfig {
    app.try_state::<ShellCustomizationSharedState>()
        .and_then(|s| s.config.lock().ok().map(|g| g.clone()))
        .unwrap_or_default()
}

pub fn build_deterministic_monitor_id(
    name: Option<&str>,
    x: i32,
    y: i32,
    width: u32,
    height: u32,
) -> String {
    let cleaned_name: String = name
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string();
    let identity = if cleaned_name.is_empty() {
        "monitor"
    } else {
        cleaned_name.as_str()
    };
    format!("{identity}@{x},{y}:{width}x{height}")
        .chars()
        .take(128)
        .collect()
}

pub fn format_monitor_display_name(raw_name: Option<&str>, index_1_based: usize) -> String {
    let cleaned: String = raw_name
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string();
    if cleaned.is_empty() {
        return format!("Display {index_1_based}");
    }
    let stripped = cleaned.strip_prefix(r"\\.\").unwrap_or(&cleaned);
    if let Some(num) = stripped
        .strip_prefix("DISPLAY")
        .or_else(|| stripped.strip_prefix("display"))
    {
        if !num.is_empty() && num.chars().all(|c| c.is_ascii_digit()) {
            return format!("Display {num}");
        }
    }
    stripped.to_string()
}

pub(crate) fn monitor_info_from_tauri(
    monitor: &tauri::Monitor,
    primary_bounds: Option<(i32, i32, u32, u32)>,
    index_1_based: usize,
) -> MonitorInfo {
    let pos = monitor.position();
    let size = monitor.size();
    let raw_name = monitor.name().map(String::as_str);
    let is_primary = match primary_bounds {
        Some((px, py, pw, ph)) => {
            pos.x == px && pos.y == py && size.width == pw && size.height == ph
        }
        None => pos.x == 0 && pos.y == 0,
    };
    MonitorInfo {
        id: build_deterministic_monitor_id(raw_name, pos.x, pos.y, size.width, size.height),
        name: format_monitor_display_name(raw_name, index_1_based),
        width: size.width,
        height: size.height,
        x: pos.x,
        y: pos.y,
        scale_factor: monitor.scale_factor(),
        is_primary,
    }
}

#[tauri::command]
pub fn list_available_monitors(app: AppHandle) -> Vec<MonitorInfo> {
    let primary_bounds = app.primary_monitor().ok().flatten().map(|m| {
        let p = m.position();
        let s = m.size();
        (p.x, p.y, s.width, s.height)
    });
    let Ok(monitors) = app.available_monitors() else {
        return Vec::new();
    };
    monitors
        .iter()
        .enumerate()
        .map(|(idx, m)| monitor_info_from_tauri(m, primary_bounds, idx + 1))
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_deterministic_monitor_id_uses_identity_position_and_resolution() {
        assert_eq!(
            build_deterministic_monitor_id(Some(r"\\.\DISPLAY1"), 0, 0, 1920, 1080),
            r"\\.\DISPLAY1@0,0:1920x1080"
        );
        assert_eq!(
            build_deterministic_monitor_id(Some(r"\\.\DISPLAY2"), -2560, 0, 2560, 1440),
            r"\\.\DISPLAY2@-2560,0:2560x1440"
        );
        assert_eq!(
            build_deterministic_monitor_id(None, 1920, 0, 1920, 1080),
            "monitor@1920,0:1920x1080"
        );
        assert_eq!(
            build_deterministic_monitor_id(Some("  \u{0000}  "), 0, 0, 1280, 720),
            "monitor@0,0:1280x720"
        );
    }

    #[test]
    fn format_monitor_display_name_cleans_windows_device_prefixes() {
        assert_eq!(
            format_monitor_display_name(Some(r"\\.\DISPLAY1"), 1),
            "Display 1"
        );
        assert_eq!(
            format_monitor_display_name(Some(r"\\.\DISPLAY12"), 2),
            "Display 12"
        );
        assert_eq!(
            format_monitor_display_name(Some("DELL U2723QE"), 2),
            "DELL U2723QE"
        );
        assert_eq!(format_monitor_display_name(None, 3), "Display 3");
    }
}
