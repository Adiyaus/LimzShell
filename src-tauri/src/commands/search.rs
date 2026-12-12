use std::collections::HashSet;
use std::env;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::commands::stash::copy_unicode_text_to_clipboard;
use crate::commands::system::{
    activate_window_hwnd, collect_running_apps_ordered, launch_app, parse_taskbar_lnk_pin,
    AppsSharedState,
};
use crate::models::{InstalledApp, RunningApp, StartPomodoroEvent, SystemCommandResult};
use crate::os::{fullscreen, hooks, taskbar, window_pos};

pub const START_POMODORO_EVENT: &str = "start-pomodoro";
const MAX_START_MENU_DEPTH: usize = 6;

#[derive(Default)]
pub struct SearchAppsState {
    apps: Mutex<Vec<InstalledApp>>,
    loaded: AtomicBool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedSystemCommand {
    Pomodoro { minutes: u32 },
    Lock,
    Sleep,
    Restart,
    Shutdown,
}

/// Filters out uninstallers, documentation, help links, and LimzShell itself from Start Menu results.
pub fn is_noise_shortcut_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return true;
    }
    const IGNORED_KEYWORDS: &[&str] = &[
        "uninstall",
        "unins0",
        "readme",
        "read me",
        "release notes",
        "changelog",
        "documentation",
        "manual",
        "license",
        "website",
        "visit ",
        "support",
        "repair",
        "modify",
        "limzshell",
    ];
    if IGNORED_KEYWORDS.iter().any(|kw| lower.contains(kw)) {
        return true;
    }
    lower == "help"
        || lower.starts_with("help ")
        || lower.ends_with(" help")
        || lower.contains(" help ")
}

/// Rejects document/installer targets that should not surface as launchable apps.
pub fn is_valid_launch_target(launch_path: &str) -> bool {
    let lower = launch_path.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if lower.starts_with("shell:appsfolder\\") {
        return true;
    }
    if lower.ends_with("msiexec.exe") || lower.contains("\\msiexec.exe") {
        return false;
    }
    const DOC_EXTS: &[&str] = &[
        ".txt", ".md", ".pdf", ".chm", ".hlp", ".html", ".htm", ".url", ".rtf", ".doc", ".docx",
    ];
    !DOC_EXTS.iter().any(|ext| lower.ends_with(ext))
}

/// Parses quick command input (`pomo 25`, `timer 10`, `lock`, `sleep`, `restart`, `shutdown`).
pub fn parse_system_command(raw: &str) -> Option<ParsedSystemCommand> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = trimmed.split_whitespace();
    let head = parts.next()?;
    match head {
        "lock" => Some(ParsedSystemCommand::Lock),
        "sleep" => Some(ParsedSystemCommand::Sleep),
        "restart" | "reboot" => Some(ParsedSystemCommand::Restart),
        "shutdown" | "poweroff" => Some(ParsedSystemCommand::Shutdown),
        "pomo" | "pomodoro" | "timer" => {
            let mins = parts
                .next()
                .and_then(|s| s.trim_end_matches('m').parse::<u32>().ok())
                .unwrap_or(25)
                .clamp(1, 180);
            Some(ParsedSystemCommand::Pomodoro { minutes: mins })
        }
        _ => None,
    }
}

fn collect_lnk_files_recursive(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > MAX_START_MENU_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_lnk_files_recursive(&path, depth + 1, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
        {
            out.push(path);
        }
    }
}

fn start_menu_directories() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(program_data) = env::var_os("PROGRAMDATA") {
        dirs.push(
            PathBuf::from(program_data)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    if let Some(app_data) = env::var_os("APPDATA") {
        dirs.push(
            PathBuf::from(app_data)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    dirs
}

fn collect_installed_apps(app: &AppHandle) -> Vec<InstalledApp> {
    let mut lnk_paths = Vec::new();
    for dir in start_menu_directories() {
        if dir.is_dir() {
            collect_lnk_files_recursive(&dir, 0, &mut lnk_paths);
        }
    }

    lnk_paths.sort_by(|a, b| {
        a.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .cmp(
                &b.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase(),
            )
    });

    let apps_state = app.try_state::<AppsSharedState>();
    let icon_cache = apps_state.as_ref().map(|s| &s.icon_cache);

    let mut seen_names = HashSet::new();
    let mut seen_targets = HashSet::new();
    let mut results = Vec::new();

    for lnk in lnk_paths {
        let stem = lnk.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if is_noise_shortcut_name(stem) {
            continue;
        }
        let Some(parsed) = parse_taskbar_lnk_pin(&lnk, icon_cache) else {
            continue;
        };
        if is_noise_shortcut_name(&parsed.name) || !is_valid_launch_target(&parsed.launch_path) {
            continue;
        }

        let name_key = parsed.name.trim().to_ascii_lowercase();
        let target_key = format!(
            "{}::{}",
            parsed.launch_path.trim().to_ascii_lowercase(),
            parsed
                .args
                .as_deref()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        );
        if !seen_names.insert(name_key) || !seen_targets.insert(target_key) {
            continue;
        }

        results.push(InstalledApp {
            id: format!("app-{}", results.len()),
            name: parsed.name,
            launch_path: parsed.launch_path,
            args: parsed.args,
            icon_base64: parsed.icon_base64,
            source: String::from("startMenu"),
        });
    }

    results.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    results
}

/// Pre-warms the Start Menu app index asynchronously shortly after startup.
pub fn start_installed_apps_prewarm(app: &AppHandle) {
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(320)).await;
        let scan_app = app_handle.clone();
        if let Ok(apps) = tokio::task::spawn_blocking(move || collect_installed_apps(&scan_app)).await
        {
            if let Some(state) = app_handle.try_state::<SearchAppsState>() {
                if let Ok(mut guard) = state.apps.lock() {
                    *guard = apps;
                }
                state.loaded.store(true, Ordering::Release);
            }
        }
    });
}

/// Returns cached installed Start Menu applications (or scans immediately on first request / refresh).
#[tauri::command]
pub async fn get_installed_apps(
    app: AppHandle,
    force_refresh: Option<bool>,
) -> Result<Vec<InstalledApp>, String> {
    let refresh = force_refresh.unwrap_or(false);
    if !refresh {
        if let Some(state) = app.try_state::<SearchAppsState>() {
            if state.loaded.load(Ordering::Acquire) {
                if let Ok(guard) = state.apps.lock() {
                    return Ok(guard.clone());
                }
            }
        }
    }

    let scan_app = app.clone();
    let apps = tokio::task::spawn_blocking(move || collect_installed_apps(&scan_app))
        .await
        .map_err(|e| format!("Failed to index Start Menu apps: {e}"))?;

    if let Some(state) = app.try_state::<SearchAppsState>() {
        if let Ok(mut guard) = state.apps.lock() {
            *guard = apps.clone();
        }
        state.loaded.store(true, Ordering::Release);
    }

    Ok(apps)
}

fn collapse_search_in_dock(app: &AppHandle) {
    hooks::set_search_overlay_open(false);
    let _ = app.emit_to("bottom-dock", hooks::SEARCH_CLOSE_EVENT, ());
    taskbar::sync_overlay_autohide_override(app);
}

/// Launches an installed app from Search Launcher and collapses Center Island in `bottom-dock`.
#[tauri::command]
pub async fn launch_search_app(
    app: AppHandle,
    path: String,
    args: Option<String>,
) -> Result<(), String> {
    collapse_search_in_dock(&app);
    launch_app(app, path, args).await
}

/// Executes a Search Launcher quick command (`pomo <m>`, `lock`, `sleep`, `restart`, `shutdown`).
#[tauri::command]
pub async fn execute_system_command(
    app: AppHandle,
    cmd: String,
) -> Result<SystemCommandResult, String> {
    let parsed = parse_system_command(&cmd)
        .ok_or_else(|| format!("Unsupported system command: '{}'", cmd.trim()))?;

    collapse_search_in_dock(&app);

    match parsed {
        ParsedSystemCommand::Pomodoro { minutes } => {
            let _ = app.emit_to(
                "top-pill",
                START_POMODORO_EVENT,
                &StartPomodoroEvent {
                    minutes,
                    auto_start: true,
                },
            );
            Ok(SystemCommandResult {
                kind: String::from("pomodoro"),
                message: format!("Focus timer started ({minutes}m)"),
            })
        }
        ParsedSystemCommand::Lock => {
            Command::new("rundll32.exe")
                .arg("user32.dll,LockWorkStation")
                .creation_flags(CREATE_NO_WINDOW.0)
                .spawn()
                .map_err(|e| format!("Failed to lock workstation: {e}"))?;
            Ok(SystemCommandResult {
                kind: String::from("lock"),
                message: String::from("Workstation locked"),
            })
        }
        ParsedSystemCommand::Sleep => {
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(90)).await;
                let _ = tokio::task::spawn_blocking(|| unsafe {
                    let _ = SetSuspendState(false, false, false);
                })
                .await;
            });
            Ok(SystemCommandResult {
                kind: String::from("sleep"),
                message: String::from("Entering sleep"),
            })
        }
        ParsedSystemCommand::Restart => {
            let _ = taskbar::restore_windows_taskbar();
            Command::new("shutdown.exe")
                .args(["/r", "/t", "0"])
                .creation_flags(CREATE_NO_WINDOW.0)
                .spawn()
                .map_err(|e| format!("Failed to restart system: {e}"))?;
            Ok(SystemCommandResult {
                kind: String::from("restart"),
                message: String::from("Restarting Windows"),
            })
        }
        ParsedSystemCommand::Shutdown => {
            let _ = taskbar::restore_windows_taskbar();
            Command::new("shutdown.exe")
                .args(["/s", "/t", "0"])
                .creation_flags(CREATE_NO_WINDOW.0)
                .spawn()
                .map_err(|e| format!("Failed to shut down system: {e}"))?;
            Ok(SystemCommandResult {
                kind: String::from("shutdown"),
                message: String::from("Shutting down Windows"),
            })
        }
    }
}

/// Copies a Search Launcher inline calculator result to the Windows clipboard cleanly.
#[tauri::command]
pub async fn copy_search_result(text: String) -> Result<(), String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(String::from("Nothing to copy"));
    }
    copy_unicode_text_to_clipboard(trimmed)
}

#[tauri::command]
pub fn toggle_search_overlay(app: AppHandle) -> Result<bool, String> {
    if fullscreen::is_fullscreen_active(&app) {
        return Ok(false);
    }

    if hooks::is_search_overlay_open() {
        collapse_search_in_dock(&app);
        return Ok(false);
    }

    hooks::set_switcher_overlay_state(false, false);
    hooks::set_search_overlay_open(true);
    taskbar::sync_overlay_autohide_override(&app);
    let _ = app.emit_to("bottom-dock", hooks::SEARCH_OPEN_EVENT, ());
    if let Err(err) = window_pos::focus_bottom_dock(&app) {
        collapse_search_in_dock(&app);
        return Err(err);
    }
    Ok(true)
}

#[tauri::command]
pub fn hide_search_overlay(app: AppHandle, from_blur: Option<bool>) -> Result<(), String> {
    if from_blur.unwrap_or(false) {
        hooks::dismiss_search_on_blur(&app);
        return Ok(());
    }
    collapse_search_in_dock(&app);
    Ok(())
}

#[tauri::command]
pub fn hide_switcher_overlay(app: AppHandle, from_blur: Option<bool>) -> Result<(), String> {
    if from_blur.unwrap_or(false) {
        hooks::dismiss_switcher_on_blur(&app);
        return Ok(());
    }
    hooks::set_switcher_overlay_state(false, false);
    let _ = app.emit_to("bottom-dock", hooks::SWITCHER_CANCEL_EVENT, ());
    taskbar::sync_overlay_autohide_override(&app);
    Ok(())
}

#[tauri::command]
pub fn set_switcher_sticky_mode(sticky: bool) -> Result<(), String> {
    hooks::set_switcher_sticky_flag(sticky);
    Ok(())
}

#[tauri::command]
pub fn sync_switcher_selection(hwnd: Option<isize>, custom_filtered: Option<bool>) -> Result<(), String> {
    hooks::set_switcher_selected_hwnd(hwnd, custom_filtered.unwrap_or(false));
    Ok(())
}

#[tauri::command]
pub async fn commit_switcher_window(app: AppHandle, hwnd: isize) -> Result<(), String> {
    hooks::set_switcher_overlay_state(false, false);
    let _ = app.emit_to("bottom-dock", hooks::SWITCHER_CANCEL_EVENT, ());
    let res = activate_window_hwnd(&app, hwnd);
    taskbar::sync_overlay_autohide_override(&app);
    res
}

#[tauri::command]
pub async fn get_switcher_windows(app: AppHandle) -> Result<Vec<RunningApp>, String> {
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || collect_running_apps_ordered(Some(&app_clone), None))
        .await
        .map_err(|e| format!("Failed to enumerate switcher windows: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_filter_rejects_uninstall_help_readme_and_self() {
        assert!(is_noise_shortcut_name("Uninstall Visual Studio Code"));
        assert!(is_noise_shortcut_name("Git Release Notes"));
        assert!(is_noise_shortcut_name("Python 3.12 Manuals (64-bit)"));
        assert!(is_noise_shortcut_name("LimzShell"));
        assert!(is_noise_shortcut_name("App Help"));
        assert!(!is_noise_shortcut_name("Visual Studio Code"));
        assert!(!is_noise_shortcut_name("Helper Tool"));
        assert!(!is_noise_shortcut_name("Windows Terminal"));
    }

    #[test]
    fn valid_launch_target_accepts_exe_and_uwp_and_skips_docs_or_msiexec() {
        assert!(is_valid_launch_target("C:\\Program Files\\Code\\Code.exe"));
        assert!(is_valid_launch_target(
            "shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"
        ));
        assert!(!is_valid_launch_target("C:\\Windows\\System32\\msiexec.exe"));
        assert!(!is_valid_launch_target("C:\\Docs\\readme.html"));
        assert!(!is_valid_launch_target("C:\\Docs\\manual.pdf"));
    }

    #[test]
    fn parse_system_command_handles_pomo_defaults_clamping_and_power_actions() {
        assert_eq!(
            parse_system_command("pomo 25"),
            Some(ParsedSystemCommand::Pomodoro { minutes: 25 })
        );
        assert_eq!(
            parse_system_command("timer 10m"),
            Some(ParsedSystemCommand::Pomodoro { minutes: 10 })
        );
        assert_eq!(
            parse_system_command("pomo"),
            Some(ParsedSystemCommand::Pomodoro { minutes: 25 })
        );
        assert_eq!(
            parse_system_command("pomo 999"),
            Some(ParsedSystemCommand::Pomodoro { minutes: 180 })
        );
        assert_eq!(parse_system_command("lock"), Some(ParsedSystemCommand::Lock));
        assert_eq!(parse_system_command("sleep"), Some(ParsedSystemCommand::Sleep));
        assert_eq!(
            parse_system_command("restart"),
            Some(ParsedSystemCommand::Restart)
        );
        assert_eq!(
            parse_system_command("shutdown"),
            Some(ParsedSystemCommand::Shutdown)
        );
        assert_eq!(parse_system_command("chrome"), None);
    }
}