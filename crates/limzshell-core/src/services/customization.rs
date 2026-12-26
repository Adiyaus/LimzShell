use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::models::ShellCustomizationConfig;

pub const SHELL_CUSTOMIZATION_UPDATED_EVENT: &str = "shell-customization-updated";
pub const SHELL_CUSTOMIZATION_FILENAME: &str = "shell-customization.json";
pub const APP_CONFIG_IDENTIFIER_DIR: &str = "com.limzshell.app";
pub const APP_CONFIG_FALLBACK_DIR: &str = "LimzShell";

/// Resolves the shared `shell-customization.json` path matching Tauri v2's `%APPDATA%\com.limzshell.app`.
pub fn resolve_default_customization_path() -> Option<PathBuf> {
    let appdata = env::var_os("APPDATA")?;
    let primary = PathBuf::from(&appdata)
        .join(APP_CONFIG_IDENTIFIER_DIR)
        .join(SHELL_CUSTOMIZATION_FILENAME);
    if primary.exists() {
        return Some(primary);
    }
    let fallback = PathBuf::from(appdata)
        .join(APP_CONFIG_FALLBACK_DIR)
        .join(SHELL_CUSTOMIZATION_FILENAME);
    if fallback.exists() {
        return Some(fallback);
    }
    Some(primary)
}

/// Reads and sanitizes `ShellCustomizationConfig` from `path`, returning `None` if absent or corrupt.
pub fn load_customization_from_path(path: &Path) -> Option<ShellCustomizationConfig> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str::<ShellCustomizationConfig>(&raw)
        .ok()
        .map(ShellCustomizationConfig::sanitized)
}

/// Loads customization from an explicit path or the shared default path, falling back to defaults.
pub fn load_customization_or_default(path: Option<&Path>) -> ShellCustomizationConfig {
    let loaded = match path {
        Some(explicit) => load_customization_from_path(explicit),
        None => resolve_default_customization_path()
            .as_deref()
            .and_then(load_customization_from_path),
    };
    loaded.unwrap_or_default()
}

/// Sanitizes and atomically persists `ShellCustomizationConfig` to `path`.
pub fn save_customization_to_path(
    path: &Path,
    config: &ShellCustomizationConfig,
) -> Result<ShellCustomizationConfig, String> {
    let sanitized = config.clone().sanitized();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create config directory: {e}"))?;
    }
    let json = serde_json::to_string_pretty(&sanitized)
        .map_err(|e| format!("failed to serialize customization config: {e}"))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json.as_bytes())
        .map_err(|e| format!("failed to write temporary config file: {e}"))?;
    if fs::rename(&tmp_path, path).is_err() {
        fs::write(path, json.as_bytes())
            .map_err(|e| format!("failed to write customization config: {e}"))?;
        let _ = fs::remove_file(&tmp_path);
    }
    Ok(sanitized)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        AccentColorPreset, ShellBorderStyle, ShellShapeProfile, ShellSizePreset,
        SurfaceThemePreset, TopPillLayoutMode,
    };
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_file(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir()
            .join(format!("limzshell_custom_test_{label}_{nanos}"))
            .join(SHELL_CUSTOMIZATION_FILENAME)
    }

    #[test]
    fn roundtrip_save_and_load_sanitizes_scale_and_preserves_appearance() {
        let path = unique_temp_file("roundtrip");
        let dirty = ShellCustomizationConfig {
            top_pill_size: ShellSizePreset::Large,
            top_pill_scale_percent: 113,
            bottom_dock_scale_percent: 60,
            surface_theme: SurfaceThemePreset::DaylightGlass,
            accent_color: AccentColorPreset::Emerald,
            shape_profile: ShellShapeProfile::Squircle,
            border_style: ShellBorderStyle::Crisp,
            top_pill_layout_mode: TopPillLayoutMode::Notch,
            show_idle_battery: false,
            pomodoro_chime_enabled: false,
            ..ShellCustomizationConfig::default()
        };

        let saved = save_customization_to_path(&path, &dirty).expect("save succeeds");
        assert_eq!(saved.top_pill_scale_percent, 115);
        assert_eq!(saved.bottom_dock_scale_percent, 75);

        let loaded = load_customization_from_path(&path).expect("load succeeds");
        assert_eq!(loaded, saved);
        assert_eq!(loaded.surface_theme, SurfaceThemePreset::DaylightGlass);
        assert_eq!(loaded.top_pill_layout_mode, TopPillLayoutMode::Notch);
        assert!(!loaded.show_idle_battery);
        assert!(!loaded.pomodoro_chime_enabled);

        let _ = std::fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn missing_or_corrupt_file_falls_back_to_default_config() {
        let missing = unique_temp_file("missing");
        assert!(load_customization_from_path(&missing).is_none());
        assert_eq!(
            load_customization_or_default(Some(&missing)),
            ShellCustomizationConfig::default()
        );

        let corrupt = unique_temp_file("corrupt");
        std::fs::create_dir_all(corrupt.parent().expect("parent")).expect("create dir");
        std::fs::write(&corrupt, "{ not valid json !!!").expect("write corrupt");
        assert!(load_customization_from_path(&corrupt).is_none());
        assert_eq!(
            load_customization_or_default(Some(&corrupt)),
            ShellCustomizationConfig::default()
        );

        let _ = std::fs::remove_dir_all(corrupt.parent().expect("parent"));
    }

    #[test]
    fn scale_clamping_snaps_to_5_percent_steps_between_75_and_115() {
        let path = unique_temp_file("scale_clamp");
        std::fs::create_dir_all(path.parent().expect("parent")).expect("create dir");
        std::fs::write(
            &path,
            r#"{"topPillScalePercent":78,"bottomDockScalePercent":140}"#,
        )
        .expect("write raw json");

        let loaded = load_customization_from_path(&path).expect("load succeeds");
        assert_eq!(loaded.top_pill_scale_percent, 80);
        assert_eq!(loaded.bottom_dock_scale_percent, 115);

        let _ = std::fs::remove_dir_all(path.parent().expect("parent"));
    }

    #[test]
    fn default_path_uses_tauri_identifier_directory_under_appdata() {
        let path = resolve_default_customization_path().expect("APPDATA resolves on Windows");
        let path_str = path.to_string_lossy();
        assert!(
            path_str.ends_with(SHELL_CUSTOMIZATION_FILENAME),
            "unexpected path: {path_str}"
        );
        assert!(
            path_str.contains(APP_CONFIG_IDENTIFIER_DIR)
                || path_str.contains(APP_CONFIG_FALLBACK_DIR),
            "expected LimzShell config dir in: {path_str}"
        );
    }

    #[test]
    fn monitor_id_and_display_name_helpers_match_contract() {
        assert_eq!(
            build_deterministic_monitor_id(Some(r"\\.\DISPLAY1"), 0, 0, 1920, 1080),
            r"\\.\DISPLAY1@0,0:1920x1080"
        );
        assert_eq!(
            build_deterministic_monitor_id(None, 1920, 0, 1920, 1080),
            "monitor@1920,0:1920x1080"
        );
        assert_eq!(
            format_monitor_display_name(Some(r"\\.\DISPLAY2"), 2),
            "Display 2"
        );
        assert_eq!(format_monitor_display_name(None, 3), "Display 3");
    }
}
