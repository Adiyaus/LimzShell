use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::commands::stash::copy_unicode_text_to_clipboard;
use crate::commands::system::launch_app;
use crate::models::{StartPomodoroEvent, SystemCommandResult};
use crate::os::{fullscreen, hooks, taskbar, window_pos};

pub const START_POMODORO_EVENT: &str = "start-pomodoro";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedSystemCommand {
    Pomodoro { minutes: u32 },
    Lock,
    Sleep,
    Restart,
    Shutdown,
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
    launch_app(app.clone(), path.clone(), args).await?;
    let _ = super::launch_stats::record_authorized_app_launch(&app, &path);
    Ok(())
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
            let target = window_pos::active_pill_window_label(&app);
            let _ = app.emit_to(
                target,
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
pub fn toggle_search_panel(app: AppHandle) -> Result<bool, String> {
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
pub fn hide_search_panel(app: AppHandle, from_blur: Option<bool>) -> Result<(), String> {
    if from_blur.unwrap_or(false) {
        hooks::dismiss_search_on_blur(&app);
        return Ok(());
    }
    collapse_search_in_dock(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(
            parse_system_command("lock"),
            Some(ParsedSystemCommand::Lock)
        );
        assert_eq!(
            parse_system_command("sleep"),
            Some(ParsedSystemCommand::Sleep)
        );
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
