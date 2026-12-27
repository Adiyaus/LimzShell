use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use limzshell_core::os::flyout_cloak::cloaked_flyout_state_path;
use limzshell_core::os::taskbar::{read_primary_original_work_area, work_area_state_path};
use windows::core::HSTRING;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Threading::{
    CreateEventW, SetEvent, CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW, DETACHED_PROCESS,
};

pub fn clean_exit_event_name(pid: u32) -> String {
    format!("Local\\LimzShell_v2_CleanExit_{pid}")
}

pub fn resolve_sibling_watchdog_path(current_exe: &Path) -> Option<PathBuf> {
    let dir = current_exe.parent()?;
    let candidate = dir.join("limzshell-watchdog.exe");
    if candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

pub struct WatchdogGuard {
    clean_exit_event: Option<HANDLE>,
    signaled: bool,
}

impl WatchdogGuard {
    /// Creates the clean-exit sentinel event and spawns sibling `limzshell-watchdog.exe` if present.
    pub fn spawn_if_present() -> Self {
        let pid = std::process::id();
        let event_name = clean_exit_event_name(pid);
        let event_w = HSTRING::from(&event_name);
        let clean_exit_event = unsafe { CreateEventW(None, true, false, &event_w) }
            .ok()
            .filter(|h| !h.is_invalid());

        let watchdog_path = std::env::current_exe()
            .ok()
            .and_then(|exe| resolve_sibling_watchdog_path(&exe));

        if let Some(watchdog_exe) = watchdog_path {
            let pid_arg = pid.to_string();
            let work_arg = read_primary_original_work_area()
                .map(|r| format!("{},{},{},{}", r.left, r.top, r.right, r.bottom));
            let work_area_state = work_area_state_path();
            let flyout_state = cloaked_flyout_state_path();

            let spawn_with_flags = |flags: u32| {
                let mut cmd = Command::new(&watchdog_exe);
                cmd.arg("--pid")
                    .arg(&pid_arg)
                    .arg("--clean-exit-event")
                    .arg(&event_name);
                if let Some(ref wa) = work_arg {
                    cmd.arg("--work-area").arg(wa);
                }
                if let Some(ref wa_state) = work_area_state {
                    cmd.arg("--work-area-state").arg(wa_state);
                }
                if let Some(ref fl_state) = flyout_state {
                    cmd.arg("--flyout-state").arg(fl_state);
                }
                cmd.creation_flags(flags);
                cmd.spawn()
            };

            let base_flags = CREATE_NO_WINDOW.0 | DETACHED_PROCESS.0;
            let _ = spawn_with_flags(base_flags | CREATE_BREAKAWAY_FROM_JOB.0)
                .or_else(|_| spawn_with_flags(base_flags));
        }

        Self {
            clean_exit_event,
            signaled: false,
        }
    }

    /// Signals the clean-exit sentinel so the watchdog exits without running crash recovery.
    pub fn signal_clean_exit(&mut self) {
        if self.signaled {
            return;
        }
        self.signaled = true;
        if let Some(handle) = self.clean_exit_event {
            if !handle.is_invalid() {
                unsafe {
                    let _ = SetEvent(handle);
                }
            }
        }
    }
}

impl Drop for WatchdogGuard {
    fn drop(&mut self) {
        if let Some(handle) = self.clean_exit_event.take() {
            if !handle.is_invalid() {
                unsafe {
                    let _ = CloseHandle(handle);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_exit_event_name_matches_watchdog_protocol() {
        assert_eq!(
            clean_exit_event_name(1234),
            "Local\\LimzShell_v2_CleanExit_1234"
        );
    }

    #[test]
    fn resolve_sibling_watchdog_path_returns_none_when_missing() {
        let missing = PathBuf::from("C:\\DefinitelyMissingDir_LimzShell\\limzshell-native.exe");
        assert_eq!(resolve_sibling_watchdog_path(&missing), None);
    }
}
