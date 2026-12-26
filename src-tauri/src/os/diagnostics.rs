use std::env;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::AppHandle;

pub use limzshell_core::os::diagnostics::{
    format_diagnostics_report_text, init_logging, log_boot_step, read_recent_log_tail,
    read_windows_os_summary, redact_user_paths, resolve_log_dir, tail_lines,
    DiagnosticsReportInput, DIAGNOSTICS_TAIL_LINES,
};

use crate::commands::system::{get_autostart_enabled, get_shell_customization};
use crate::os::taskbar::get_taskbar_settings;

fn format_monitors_section(app: &AppHandle) -> Vec<String> {
    let primary_name = app
        .primary_monitor()
        .ok()
        .flatten()
        .and_then(|m| m.name().map(|n| n.to_string()));
    let monitors = app.available_monitors().unwrap_or_default();
    if monitors.is_empty() {
        return vec![String::from("- unavailable")];
    }

    monitors
        .into_iter()
        .enumerate()
        .map(|(idx, monitor)| {
            let name = monitor
                .name()
                .map(|n| n.to_string())
                .unwrap_or_else(|| format!("Monitor {}", idx + 1));
            let is_primary = primary_name.as_deref() == Some(name.as_str());
            let size = monitor.size();
            let pos = monitor.position();
            let scale = monitor.scale_factor();
            let dpi_pct = (scale * 100.0).round() as u32;
            format!(
                "- {name}: {}x{} @ ({}, {}), scale={scale:.2} ({dpi_pct}%), primary={is_primary}",
                size.width, size.height, pos.x, pos.y
            )
        })
        .collect()
}

/// Returns a privacy-redacted diagnostic report (version, OS, monitors, active config, and tail of active log).
#[tauri::command]
pub fn get_diagnostics_report(app: AppHandle) -> Result<String, String> {
    let unix_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let os_summary = read_windows_os_summary();
    let monitors = format_monitors_section(&app);
    let tb = get_taskbar_settings(app.clone());
    let cfg = get_shell_customization(app.clone());
    let autostart = get_autostart_enabled().unwrap_or(false);

    let config_lines = vec![
        format!("autostartEnabled={autostart}"),
        format!("hideTaskbar={}", tb.hide_taskbar),
        format!("maximizedBehavior={:?}", tb.maximized_behavior),
        format!("enableCustomHooks={}", tb.enable_custom_hooks),
        format!("suppressNativeToasts={}", tb.suppress_native_toasts),
        format!("topPillSize={:?}", cfg.top_pill_size),
        format!("bottomDockSize={:?}", cfg.bottom_dock_size),
        format!("edgeIndicatorMode={:?}", cfg.edge_indicator_mode),
        format!(
            "autoHidePillInFullscreen={}",
            cfg.auto_hide_pill_in_fullscreen
        ),
        format!("topPillIdleAutoHide={}", cfg.top_pill_idle_auto_hide),
        format!("bottomDockIdleAutoHide={}", cfg.bottom_dock_idle_auto_hide),
        format!("cursorEdgePeekEnabled={}", cfg.cursor_edge_peek_enabled),
        format!("cursorPeekDelayMs={}", cfg.cursor_peek_delay_ms),
        format!(
            "notificationExpandEnabled={}",
            cfg.notification_expand_enabled
        ),
        format!(
            "notificationBannerDurationMs={}",
            cfg.notification_banner_duration_ms
        ),
        format!("hardwareHudEnabled={}", cfg.hardware_hud_enabled),
        format!("animationStyle={:?}", cfg.animation_style),
        format!(
            "weatherLocationMode={:?} (manualCitySet={})",
            cfg.weather_location_mode,
            !cfg.weather_manual_city.trim().is_empty()
        ),
    ];

    let log_dir = resolve_log_dir();
    let (log_name, log_tail) = read_recent_log_tail(log_dir.as_deref(), DIAGNOSTICS_TAIL_LINES);
    let user_profile = env::var("USERPROFILE").ok();

    Ok(format_diagnostics_report_text(&DiagnosticsReportInput {
        version: env!("CARGO_PKG_VERSION"),
        unix_secs,
        os_summary: &os_summary,
        monitors: &monitors,
        config_lines: &config_lines,
        log_name: &log_name,
        log_tail: &log_tail,
        user_profile: user_profile.as_deref(),
    }))
}
