use std::os::windows::process::CommandExt;
use std::process::Command;

use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

use crate::os::taskbar::restore_windows_taskbar_core;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerAction {
    Lock,
    Sleep,
    Restart,
    Shutdown,
}

pub fn parse_power_action(raw: &str) -> Option<PowerAction> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "lock" => Some(PowerAction::Lock),
        "sleep" => Some(PowerAction::Sleep),
        "restart" | "reboot" => Some(PowerAction::Restart),
        "shutdown" | "poweroff" => Some(PowerAction::Shutdown),
        _ => None,
    }
}

/// Executes a validated Windows power action safely, restoring the Windows Taskbar before Restart/Shutdown.
pub fn execute_power_action_core(action: PowerAction) -> Result<&'static str, String> {
    match action {
        PowerAction::Lock => {
            Command::new("rundll32.exe")
                .arg("user32.dll,LockWorkStation")
                .creation_flags(CREATE_NO_WINDOW.0)
                .spawn()
                .map_err(|e| format!("Failed to lock workstation: {e}"))?;
            Ok("Workstation locked")
        }
        PowerAction::Sleep => {
            unsafe {
                let _ = SetSuspendState(false, false, false);
            }
            Ok("Entering sleep")
        }
        PowerAction::Restart => {
            restore_windows_taskbar_core();
            Command::new("shutdown.exe")
                .args(["/r", "/t", "0"])
                .creation_flags(CREATE_NO_WINDOW.0)
                .spawn()
                .map_err(|e| format!("Failed to restart system: {e}"))?;
            Ok("Restarting Windows")
        }
        PowerAction::Shutdown => {
            restore_windows_taskbar_core();
            Command::new("shutdown.exe")
                .args(["/s", "/t", "0"])
                .creation_flags(CREATE_NO_WINDOW.0)
                .spawn()
                .map_err(|e| format!("Failed to shut down system: {e}"))?;
            Ok("Shutting down Windows")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_power_action_accepts_known_aliases_and_rejects_unknown() {
        assert_eq!(parse_power_action("lock"), Some(PowerAction::Lock));
        assert_eq!(parse_power_action("Sleep"), Some(PowerAction::Sleep));
        assert_eq!(parse_power_action("reboot"), Some(PowerAction::Restart));
        assert_eq!(parse_power_action("poweroff"), Some(PowerAction::Shutdown));
        assert_eq!(parse_power_action("format c:"), None);
    }
}
