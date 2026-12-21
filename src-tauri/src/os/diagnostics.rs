use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tauri::AppHandle;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::EnvFilter;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_DWORD,
    REG_SZ, REG_VALUE_TYPE,
};

use crate::commands::system::{get_autostart_enabled, get_shell_customization, wide_buf_to_string};
use crate::os::taskbar::get_taskbar_settings;

const MAX_LOG_FILES: usize = 5;
const DIAGNOSTICS_TAIL_LINES: usize = 120;
const LOG_FILE_PREFIX: &str = "limzshell";
const LOG_FILE_SUFFIX: &str = "log";

static BOOT_INSTANT: OnceLock<Instant> = OnceLock::new();
static LOG_INIT: OnceLock<bool> = OnceLock::new();

struct DiagRegKeyGuard(HKEY);

impl Drop for DiagRegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

pub fn resolve_log_dir() -> Option<PathBuf> {
    env::var_os("LOCALAPPDATA").map(|base| PathBuf::from(base).join("LimzShell").join("logs"))
}

/// Initializes daily rolling non-blocking file logging once; returns the guard to keep alive until exit.
pub fn init_logging() -> Option<WorkerGuard> {
    BOOT_INSTANT.get_or_init(Instant::now);
    if LOG_INIT.get().is_some() {
        return None;
    }

    let log_dir = resolve_log_dir()?;
    if fs::create_dir_all(&log_dir).is_err() {
        let _ = LOG_INIT.set(false);
        return None;
    }

    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(LOG_FILE_PREFIX)
        .filename_suffix(LOG_FILE_SUFFIX)
        .max_log_files(MAX_LOG_FILES)
        .build(&log_dir)
        .ok()?;

    let (non_blocking, guard) = tracing_appender::non_blocking(appender);
    let default_filter = if cfg!(debug_assertions) {
        "debug,tao=warn,wry=warn,hyper=warn,reqwest=warn"
    } else {
        "info"
    };
    let env_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(default_filter));

    let init_res = tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .with_ansi(false)
        .with_target(true)
        .with_level(true)
        .with_writer(non_blocking)
        .try_init();

    let _ = LOG_INIT.set(init_res.is_ok());
    if init_res.is_ok() {
        Some(guard)
    } else {
        None
    }
}

pub fn log_boot_step(step: &str) {
    let elapsed_ms = BOOT_INSTANT.get_or_init(Instant::now).elapsed().as_millis();
    tracing::info!(target: "limzshell::boot", "[BOOT] +{elapsed_ms}ms {step}");
}

fn read_reg_sz(hkey: HKEY, name: PCWSTR) -> Option<String> {
    let mut val_type = REG_VALUE_TYPE::default();
    let mut byte_len: u32 = 0;
    let q = unsafe {
        RegQueryValueExW(
            hkey,
            name,
            None,
            Some(&mut val_type),
            None,
            Some(&mut byte_len),
        )
    };
    if q != ERROR_SUCCESS || val_type != REG_SZ || byte_len < 2 {
        return None;
    }
    let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
    let mut read_len = byte_len;
    let r = unsafe {
        RegQueryValueExW(
            hkey,
            name,
            None,
            Some(&mut val_type),
            Some(buf.as_mut_ptr().cast::<u8>()),
            Some(&mut read_len),
        )
    };
    if r != ERROR_SUCCESS {
        return None;
    }
    let text = wide_buf_to_string(&buf);
    (!text.is_empty()).then_some(text)
}

fn read_reg_dword(hkey: HKEY, name: PCWSTR) -> Option<u32> {
    let mut val_type = REG_VALUE_TYPE::default();
    let mut value: u32 = 0;
    let mut byte_len = std::mem::size_of::<u32>() as u32;
    let r = unsafe {
        RegQueryValueExW(
            hkey,
            name,
            None,
            Some(&mut val_type),
            Some((&mut value as *mut u32).cast::<u8>()),
            Some(&mut byte_len),
        )
    };
    (r == ERROR_SUCCESS && val_type == REG_DWORD).then_some(value)
}

fn read_windows_os_summary() -> String {
    let mut hkey = HKEY::default();
    let err = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if err != ERROR_SUCCESS {
        return String::from("Windows (version unavailable)");
    }
    let guard = DiagRegKeyGuard(hkey);
    let product = read_reg_sz(guard.0, w!("ProductName")).unwrap_or_else(|| "Windows".into());
    let display = read_reg_sz(guard.0, w!("DisplayVersion")).unwrap_or_else(|| "unknown".into());
    let build = read_reg_sz(guard.0, w!("CurrentBuild")).unwrap_or_else(|| "unknown".into());
    let ubr = read_reg_dword(guard.0, w!("UBR"));
    match ubr {
        Some(rev) => format!("{product} {display} (build {build}.{rev})"),
        None => format!("{product} {display} (build {build})"),
    }
}

pub fn redact_user_paths(input: &str, user_profile: Option<&str>) -> String {
    let Some(profile) = user_profile.map(str::trim).filter(|s| !s.is_empty()) else {
        return input.to_string();
    };
    let lower_input = input.to_ascii_lowercase();
    let lower_profile = profile.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0usize;

    while let Some(rel_idx) = lower_input[cursor..].find(&lower_profile) {
        let abs_idx = cursor + rel_idx;
        out.push_str(&input[cursor..abs_idx]);
        out.push_str("%USERPROFILE%");
        cursor = abs_idx + lower_profile.len();
    }
    out.push_str(&input[cursor..]);
    out
}

pub fn tail_lines(text: &str, limit: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(limit);
    lines[start..]
        .iter()
        .map(|line| (*line).to_string())
        .collect()
}

fn find_latest_log_file(log_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(log_dir).ok()?;
    let mut candidates: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|name| {
                        name.starts_with(LOG_FILE_PREFIX) && name.contains(LOG_FILE_SUFFIX)
                    })
        })
        .collect();
    candidates.sort_by(|a, b| {
        let am = fs::metadata(a).and_then(|m| m.modified()).ok();
        let bm = fs::metadata(b).and_then(|m| m.modified()).ok();
        bm.cmp(&am).then_with(|| b.file_name().cmp(&a.file_name()))
    });
    candidates.into_iter().next()
}

fn read_recent_log_tail(log_dir: Option<&Path>, limit: usize) -> (String, Vec<String>) {
    let Some(dir) = log_dir else {
        return (String::from("unavailable"), Vec::new());
    };
    let Some(latest) = find_latest_log_file(dir) else {
        return (String::from("no log file yet"), Vec::new());
    };
    let file_name = latest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("limzshell.log")
        .to_string();
    let Ok(contents) = fs::read_to_string(&latest) else {
        return (file_name, Vec::new());
    };
    (file_name, tail_lines(&contents, limit))
}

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

pub struct DiagnosticsReportInput<'a> {
    pub version: &'a str,
    pub unix_secs: u64,
    pub os_summary: &'a str,
    pub monitors: &'a [String],
    pub config_lines: &'a [String],
    pub log_name: &'a str,
    pub log_tail: &'a [String],
    pub user_profile: Option<&'a str>,
}

pub fn format_diagnostics_report_text(input: &DiagnosticsReportInput<'_>) -> String {
    let mut sections = vec![
        String::from("# LimzShell Diagnostics Report"),
        format!("version={}", input.version),
        format!("generatedUnixSecs={}", input.unix_secs),
        format!("os={}", input.os_summary),
        String::from("logDir=%LOCALAPPDATA%\\LimzShell\\logs"),
        String::new(),
        String::from("## Monitors"),
    ];
    sections.extend(input.monitors.iter().cloned());
    sections.push(String::new());
    sections.push(String::from("## Active Configuration"));
    sections.extend(input.config_lines.iter().cloned());
    sections.push(String::new());
    sections.push(format!(
        "## Recent Logs ({}, last {} lines)",
        input.log_name,
        input.log_tail.len()
    ));
    if input.log_tail.is_empty() {
        sections.push(String::from("none"));
    } else {
        sections.extend(input.log_tail.iter().cloned());
    }
    redact_user_paths(&sections.join("\n"), input.user_profile)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_lines_keeps_only_last_n_lines() {
        let input = "l1\nl2\nl3\nl4\nl5";
        assert_eq!(tail_lines(input, 3), vec!["l3", "l4", "l5"]);
        assert_eq!(tail_lines(input, 10), vec!["l1", "l2", "l3", "l4", "l5"]);
    }

    #[test]
    fn redact_user_paths_masks_profile_prefix_case_insensitively() {
        let raw = r"err at C:\Users\Alice\AppData\Local\LimzShell\logs\limzshell.log and c:\users\alice\Desktop";
        assert_eq!(
            redact_user_paths(raw, Some(r"C:\Users\Alice")),
            r"err at %USERPROFILE%\AppData\Local\LimzShell\logs\limzshell.log and %USERPROFILE%\Desktop"
        );
    }

    #[test]
    fn diagnostics_report_formats_sections_without_clipboard_data() {
        let report = format_diagnostics_report_text(&DiagnosticsReportInput {
            version: "1.2.3",
            unix_secs: 1_700_000_000,
            os_summary: "Windows 11 Pro 24H2 (build 26100.1)",
            monitors: &[String::from(
                "- DISPLAY1: 1920x1080 @ (0, 0), scale=1.00 (100%), primary=true",
            )],
            config_lines: &[String::from("hideTaskbar=true")],
            log_name: "limzshell.2026-12-19.log",
            log_tail: &[String::from("INFO boot ok")],
            user_profile: Some(r"C:\Users\Demo"),
        });
        assert!(report.contains("version=1.2.3"));
        assert!(report.contains("## Monitors"));
        assert!(report.contains("## Active Configuration"));
        assert!(report.contains("## Recent Logs (limzshell.2026-12-19.log, last 1 lines)"));
        assert!(!report.to_ascii_lowercase().contains("clipboard"));
    }
}
