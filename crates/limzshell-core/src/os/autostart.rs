use std::path::{Path, PathBuf};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_OPTION_NON_VOLATILE, REG_SZ,
    REG_VALUE_TYPE,
};

#[cfg(test)]
use super::autostart_task::{
    build_autostart_task_xml, decode_schtasks_output, encode_utf16_le_bom,
    parse_task_command_and_enabled,
};
use super::autostart_task::{delete_autostart_task, query_autostart_task, register_autostart_task};
use crate::os::wic::to_wide_null;

const AUTOSTART_RUN_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const AUTOSTART_APPROVED_SUBKEY: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const AUTOSTART_VALUE_NAME: PCWSTR = w!("LimzShell");
const AUTOSTART_ARG: &str = "--autostart";
const STARTUP_APPROVED_ENABLED_BYTES: [u8; 12] = [0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];

struct RegKeyGuard(HKEY);

impl Drop for RegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

pub fn strip_verbatim_prefix(raw: &str) -> String {
    if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(stripped) = raw.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        raw.to_string()
    }
}

pub fn clean_executable_path(exe_path: &Path) -> PathBuf {
    PathBuf::from(strip_verbatim_prefix(&exe_path.to_string_lossy()))
}

pub fn format_autostart_command(exe_path: &Path) -> String {
    let clean = clean_executable_path(exe_path);
    format!("\"{}\" {AUTOSTART_ARG}", clean.display())
}

pub fn parse_autostart_exe_path(command: &str) -> Option<PathBuf> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return None;
    }
    let raw_exe = if let Some(rest) = trimmed.strip_prefix('"') {
        let end = rest.find('"')?;
        &rest[..end]
    } else {
        let lower = trimmed.to_ascii_lowercase();
        if let Some(idx) = lower.find(".exe") {
            &trimmed[..idx + 4]
        } else {
            trimmed.split_whitespace().next()?
        }
    };
    let clean = strip_verbatim_prefix(raw_exe);
    if clean.is_empty() {
        None
    } else {
        Some(PathBuf::from(clean))
    }
}

pub fn is_startup_approved_bytes_enabled(bytes: &[u8]) -> bool {
    match bytes.first().copied() {
        None => true,
        Some(first) => matches!(first, 0x00 | 0x02 | 0x06),
    }
}

fn wide_buf_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

fn autostart_utf16_bytes(command: &str) -> Vec<u8> {
    to_wide_null(command)
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn read_run_autostart_command() -> Result<Option<String>, String> {
    let mut hkey = HKEY::default();
    let open_err = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            AUTOSTART_RUN_SUBKEY,
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if open_err == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if open_err != ERROR_SUCCESS {
        return Err(format!("Failed to open Windows Run key: {open_err:?}"));
    }
    let guard = RegKeyGuard(hkey);

    let mut val_type = REG_VALUE_TYPE::default();
    let mut byte_len: u32 = 0;
    let query_err = unsafe {
        RegQueryValueExW(
            guard.0,
            AUTOSTART_VALUE_NAME,
            None,
            Some(&mut val_type),
            None,
            Some(&mut byte_len),
        )
    };
    if query_err == ERROR_FILE_NOT_FOUND || byte_len < 2 {
        return Ok(None);
    }
    if query_err != ERROR_SUCCESS {
        return Err(format!(
            "Failed to query LimzShell Run entry: {query_err:?}"
        ));
    }

    let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
    let mut read_bytes = byte_len;
    let read_err = unsafe {
        RegQueryValueExW(
            guard.0,
            AUTOSTART_VALUE_NAME,
            None,
            Some(&mut val_type),
            Some(buf.as_mut_ptr().cast::<u8>()),
            Some(&mut read_bytes),
        )
    };
    if read_err == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if read_err != ERROR_SUCCESS {
        return Err(format!("Failed to read LimzShell Run entry: {read_err:?}"));
    }

    let raw = wide_buf_to_string(&buf);
    if raw.is_empty() {
        Ok(None)
    } else {
        Ok(Some(raw))
    }
}

fn is_autostart_approved_in_registry() -> Result<bool, String> {
    let mut hkey = HKEY::default();
    let open_err = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            AUTOSTART_APPROVED_SUBKEY,
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if open_err == ERROR_FILE_NOT_FOUND {
        return Ok(true);
    }
    if open_err != ERROR_SUCCESS {
        return Err(format!(
            "Failed to open StartupApproved Run key: {open_err:?}"
        ));
    }
    let guard = RegKeyGuard(hkey);

    let mut val_type = REG_VALUE_TYPE::default();
    let mut byte_len: u32 = 0;
    let query_err = unsafe {
        RegQueryValueExW(
            guard.0,
            AUTOSTART_VALUE_NAME,
            None,
            Some(&mut val_type),
            None,
            Some(&mut byte_len),
        )
    };
    if query_err == ERROR_FILE_NOT_FOUND || byte_len == 0 {
        return Ok(true);
    }
    if query_err != ERROR_SUCCESS {
        return Err(format!(
            "Failed to query StartupApproved LimzShell entry: {query_err:?}"
        ));
    }

    let mut buf = vec![0u8; byte_len as usize];
    let mut read_bytes = byte_len;
    let read_err = unsafe {
        RegQueryValueExW(
            guard.0,
            AUTOSTART_VALUE_NAME,
            None,
            Some(&mut val_type),
            Some(buf.as_mut_ptr()),
            Some(&mut read_bytes),
        )
    };
    if read_err == ERROR_FILE_NOT_FOUND {
        return Ok(true);
    }
    if read_err != ERROR_SUCCESS {
        return Err(format!(
            "Failed to read StartupApproved LimzShell entry: {read_err:?}"
        ));
    }
    Ok(is_startup_approved_bytes_enabled(
        &buf[..read_bytes as usize],
    ))
}

fn write_run_autostart_command(command: &str) -> Result<(), String> {
    let bytes = autostart_utf16_bytes(command);
    let mut hkey = HKEY::default();
    let create_err = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            AUTOSTART_RUN_SUBKEY,
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut hkey,
            None,
        )
    };
    if create_err != ERROR_SUCCESS {
        return Err(format!(
            "Failed to open/create Windows Run key: {create_err:?}"
        ));
    }
    let guard = RegKeyGuard(hkey);
    let set_err = unsafe { RegSetValueExW(guard.0, AUTOSTART_VALUE_NAME, 0, REG_SZ, Some(&bytes)) };
    if set_err != ERROR_SUCCESS {
        return Err(format!("Failed to write LimzShell Run entry: {set_err:?}"));
    }
    Ok(())
}

fn set_startup_approved_enabled(enabled: bool) -> Result<(), String> {
    if enabled {
        let mut hkey = HKEY::default();
        let create_err = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                AUTOSTART_APPROVED_SUBKEY,
                0,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut hkey,
                None,
            )
        };
        if create_err != ERROR_SUCCESS {
            return Err(format!(
                "Failed to open/create StartupApproved Run key: {create_err:?}"
            ));
        }
        let guard = RegKeyGuard(hkey);
        let set_err = unsafe {
            RegSetValueExW(
                guard.0,
                AUTOSTART_VALUE_NAME,
                0,
                REG_BINARY,
                Some(&STARTUP_APPROVED_ENABLED_BYTES),
            )
        };
        if set_err != ERROR_SUCCESS {
            return Err(format!(
                "Failed to update StartupApproved LimzShell entry: {set_err:?}"
            ));
        }
        return Ok(());
    }

    let mut hkey = HKEY::default();
    let open_err = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            AUTOSTART_APPROVED_SUBKEY,
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if open_err == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    if open_err != ERROR_SUCCESS {
        return Err(format!(
            "Failed to open StartupApproved Run key: {open_err:?}"
        ));
    }
    let guard = RegKeyGuard(hkey);
    let del_err = unsafe { RegDeleteValueW(guard.0, AUTOSTART_VALUE_NAME) };
    if del_err == ERROR_SUCCESS || del_err == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(format!(
            "Failed to clear StartupApproved LimzShell entry: {del_err:?}"
        ))
    }
}

fn delete_run_entry() -> Result<(), String> {
    let mut hkey = HKEY::default();
    let open_err = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            AUTOSTART_RUN_SUBKEY,
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if open_err != ERROR_FILE_NOT_FOUND {
        if open_err != ERROR_SUCCESS {
            return Err(format!("Failed to open Windows Run key: {open_err:?}"));
        }
        let guard = RegKeyGuard(hkey);
        let del_err = unsafe { RegDeleteValueW(guard.0, AUTOSTART_VALUE_NAME) };
        if del_err != ERROR_SUCCESS && del_err != ERROR_FILE_NOT_FOUND {
            return Err(format!("Failed to delete LimzShell Run entry: {del_err:?}"));
        }
    }
    let _ = set_startup_approved_enabled(false);
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutostartState {
    Enabled,
    Disabled,
    DisabledByWindows,
    StalePath,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AutostartBackend {
    ScheduledTask,
    RegistryRun,
}

pub fn evaluate_autostart_state(
    command: Option<&str>,
    approved: bool,
    file_exists: impl Fn(&Path) -> bool,
) -> AutostartState {
    let Some(raw) = command.map(str::trim).filter(|s| !s.is_empty()) else {
        return AutostartState::Disabled;
    };
    let Some(exe_path) = parse_autostart_exe_path(raw) else {
        return AutostartState::StalePath;
    };
    if !file_exists(&exe_path) {
        return AutostartState::StalePath;
    }
    if !approved {
        return AutostartState::DisabledByWindows;
    }
    AutostartState::Enabled
}

pub fn evaluate_hybrid_autostart_state(
    task: Option<(&Path, bool)>,
    run_command: Option<&str>,
    run_approved: bool,
    file_exists: impl Fn(&Path) -> bool,
) -> (AutostartState, Option<AutostartBackend>) {
    if let Some((task_exe, task_enabled)) = task {
        if !file_exists(task_exe) {
            return (
                AutostartState::StalePath,
                Some(AutostartBackend::ScheduledTask),
            );
        }
        if !task_enabled {
            return (
                AutostartState::DisabledByWindows,
                Some(AutostartBackend::ScheduledTask),
            );
        }
        return (
            AutostartState::Enabled,
            Some(AutostartBackend::ScheduledTask),
        );
    }

    let run_state = evaluate_autostart_state(run_command, run_approved, file_exists);
    let backend = if run_state == AutostartState::Disabled {
        None
    } else {
        Some(AutostartBackend::RegistryRun)
    };
    (run_state, backend)
}

pub fn autostart_status_note_for_state(state: AutostartState) -> &'static str {
    autostart_status_note_for_hybrid(state, Some(AutostartBackend::RegistryRun))
}

pub fn autostart_status_note_for_hybrid(
    state: AutostartState,
    backend: Option<AutostartBackend>,
) -> &'static str {
    match (state, backend) {
        (AutostartState::Enabled, Some(AutostartBackend::ScheduledTask)) => {
            "Instant sign-in via Task Scheduler (PT0S)"
        }
        (AutostartState::Enabled, _) => "Enabled at Windows sign-in (Run key fallback)",
        (AutostartState::Disabled, _) => "Launch LimzShell automatically at sign-in",
        (AutostartState::DisabledByWindows, Some(AutostartBackend::ScheduledTask)) => {
            "Disabled in Task Scheduler; toggle on to re-enable"
        }
        (AutostartState::DisabledByWindows, _) => {
            "Blocked in Windows Startup Apps; toggle on to re-enable"
        }
        (AutostartState::StalePath, _) => {
            "Startup entry points to a missing path; toggle on to repair"
        }
    }
}

pub fn autostart_state_and_backend() -> Result<(AutostartState, Option<AutostartBackend>), String> {
    let task = query_autostart_task().unwrap_or(None);
    let run_cmd = read_run_autostart_command()?;
    let run_approved = is_autostart_approved_in_registry()?;
    Ok(evaluate_hybrid_autostart_state(
        task.as_ref().map(|(p, en)| (p.as_path(), *en)),
        run_cmd.as_deref(),
        run_approved,
        |p| p.is_file(),
    ))
}

pub fn autostart_state() -> Result<AutostartState, String> {
    Ok(autostart_state_and_backend()?.0)
}

pub fn autostart_status_note() -> &'static str {
    match autostart_state_and_backend() {
        Ok((state, backend)) => autostart_status_note_for_hybrid(state, backend),
        Err(_) => "Could not read Windows startup status",
    }
}

/// Returns true if LimzShell is enabled at sign-in via Task Scheduler or `HKCU\Run`.
pub fn is_autostart_enabled() -> Result<bool, String> {
    Ok(autostart_state()? == AutostartState::Enabled)
}

/// Enables or disables zero-UAC Windows sign-in autostart.
/// Prefers per-user `LeastPrivilege` Task Scheduler (`PT0S`) and falls back to `HKCU\Run`.
pub fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
    if enabled {
        let exe_path = std::env::current_exe()
            .map_err(|e| format!("Failed to resolve current executable: {e}"))?;
        let clean_exe = clean_executable_path(&exe_path);
        if !clean_exe.is_file() {
            return Err(format!(
                "Resolved executable does not exist: {}",
                clean_exe.display()
            ));
        }
        match register_autostart_task(&clean_exe) {
            Ok(()) => {
                // Remove HKCU\Run so Task Scheduler and Run never double-launch.
                let _ = delete_run_entry();
                return Ok(true);
            }
            Err(task_err) => {
                tracing::warn!(
                    "Task Scheduler autostart unavailable, falling back to HKCU\\Run: {task_err}"
                );
                let command = format_autostart_command(&clean_exe);
                write_run_autostart_command(&command)?;
                set_startup_approved_enabled(true)?;
                return is_autostart_enabled();
            }
        }
    }

    let task_res = delete_autostart_task();
    delete_run_entry()?;
    if let Err(err) = task_res {
        tracing::warn!("failed to remove Task Scheduler autostart entry: {err}");
    }
    Ok(false)
}

fn paths_equal_ci(a: &Path, b: &Path) -> bool {
    clean_executable_path(a)
        .to_string_lossy()
        .eq_ignore_ascii_case(&clean_executable_path(b).to_string_lossy())
}

/// Repairs the active autostart path on production launch if LimzShell moved or upgraded.
/// Runs off the UI thread; avoids writing when the existing entry already matches.
pub fn sync_autostart_path_if_enabled() {
    if cfg!(debug_assertions) {
        return;
    }
    let Ok(current_exe) = std::env::current_exe() else {
        return;
    };
    let clean_exe = clean_executable_path(&current_exe);
    if !clean_exe.is_file() {
        return;
    }

    if let Ok(Some((task_exe, task_enabled))) = query_autostart_task() {
        if task_enabled {
            if !paths_equal_ci(&task_exe, &clean_exe) {
                if let Err(err) = register_autostart_task(&clean_exe) {
                    tracing::warn!("failed to repair Task Scheduler autostart path: {err}");
                }
            }
            if matches!(read_run_autostart_command(), Ok(Some(_))) {
                let _ = delete_run_entry();
            }
        }
        return;
    }

    let existing = match read_run_autostart_command() {
        Ok(Some(cmd)) => cmd,
        Ok(None) => return,
        Err(err) => {
            tracing::warn!("autostart sync skipped: {err}");
            return;
        }
    };
    if !is_autostart_approved_in_registry().unwrap_or(false) {
        return;
    }
    // Upgrade legacy HKCU\Run autostart to instant Task Scheduler; fall back to path sync.
    if register_autostart_task(&clean_exe).is_ok() {
        let _ = delete_run_entry();
        return;
    }
    let expected = format_autostart_command(&clean_exe);
    if existing != expected {
        if let Err(err) = write_run_autostart_command(&expected) {
            tracing::warn!("failed to repair autostart Run entry: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_autostart_command_quotes_spaces_and_strips_verbatim_prefix() {
        let cmd = format_autostart_command(Path::new(
            r"\\?\C:\Users\Dev User\AppData\Local\LimzShell\limzshell-native.exe",
        ));
        assert_eq!(
            cmd,
            r#""C:\Users\Dev User\AppData\Local\LimzShell\limzshell-native.exe" --autostart"#
        );

        let unc = format_autostart_command(Path::new(r"\\?\UNC\server\share\limzshell-native.exe"));
        assert_eq!(unc, r#""\\server\share\limzshell-native.exe" --autostart"#);
    }

    #[test]
    fn parse_autostart_exe_path_handles_quoted_and_unquoted_commands() {
        assert_eq!(
            parse_autostart_exe_path(
                r#""C:\Users\Dev User\AppData\Local\LimzShell\limzshell-native.exe" --autostart"#
            ),
            Some(PathBuf::from(
                r"C:\Users\Dev User\AppData\Local\LimzShell\limzshell-native.exe"
            ))
        );
        assert_eq!(
            parse_autostart_exe_path(r"\\?\C:\LimzShell\limzshell-native.exe --autostart"),
            Some(PathBuf::from(r"C:\LimzShell\limzshell-native.exe"))
        );
        assert_eq!(parse_autostart_exe_path("   "), None);
    }

    #[test]
    fn startup_approved_byte_flags_distinguish_enabled_and_disabled() {
        assert!(is_startup_approved_bytes_enabled(&[]));
        assert!(is_startup_approved_bytes_enabled(&[
            0x00, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]));
        assert!(is_startup_approved_bytes_enabled(&[
            0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]));
        assert!(is_startup_approved_bytes_enabled(&[
            0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]));
        assert!(!is_startup_approved_bytes_enabled(&[
            0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]));
        assert!(!is_startup_approved_bytes_enabled(&[
            0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]));
    }

    #[test]
    fn parse_and_clean_handle_unquoted_paths_with_spaces() {
        let cleaned = clean_executable_path(Path::new(
            r"\\?\C:\Program Files\Limz Shell\limzshell-native.exe",
        ));
        assert_eq!(
            cleaned,
            PathBuf::from(r"C:\Program Files\Limz Shell\limzshell-native.exe")
        );
        assert_eq!(
            parse_autostart_exe_path(
                r"C:\Program Files\Limz Shell\limzshell-native.exe --autostart"
            ),
            Some(PathBuf::from(
                r"C:\Program Files\Limz Shell\limzshell-native.exe"
            ))
        );
    }

    #[test]
    fn evaluate_autostart_state_distinguishes_enabled_disabled_blocked_and_stale() {
        let valid_cmd =
            r#""C:\Users\Dev\AppData\Local\LimzShell\limzshell-native.exe" --autostart"#;

        assert_eq!(
            evaluate_autostart_state(None, true, |_| true),
            AutostartState::Disabled
        );
        assert_eq!(
            evaluate_autostart_state(Some("   "), true, |_| true),
            AutostartState::Disabled
        );
        assert_eq!(
            evaluate_autostart_state(Some(valid_cmd), true, |_| true),
            AutostartState::Enabled
        );
        assert_eq!(
            evaluate_autostart_state(Some(valid_cmd), false, |_| true),
            AutostartState::DisabledByWindows
        );
        assert_eq!(
            evaluate_autostart_state(Some(valid_cmd), true, |_| false),
            AutostartState::StalePath
        );
        assert_eq!(
            evaluate_autostart_state(Some(r#""C:\Broken\no-closing-quote.exe"#), true, |_| true),
            AutostartState::StalePath
        );
    }

    #[test]
    fn autostart_status_note_is_clear_and_free_of_em_dashes() {
        for state in [
            AutostartState::Enabled,
            AutostartState::Disabled,
            AutostartState::DisabledByWindows,
            AutostartState::StalePath,
        ] {
            let note = autostart_status_note_for_state(state);
            assert!(!note.trim().is_empty());
            assert!(!note.contains('—'));
        }
        assert!(
            autostart_status_note_for_state(AutostartState::DisabledByWindows)
                .contains("Windows Startup Apps")
        );
    }

    #[test]
    fn hybrid_autostart_task_xml_uses_pt0s_least_privilege_and_utf16_bom() {
        let exe = Path::new(r#"\\?\C:\Apps\R&D <Test>'s "Shell"\limzshell-native.exe"#);
        let xml = build_autostart_task_xml(exe, r#"DESKTOP\A&B<User>"#);

        assert!(xml.contains("<Delay>PT0S</Delay>"));
        assert!(xml.contains("<RunLevel>LeastPrivilege</RunLevel>"));
        assert!(xml.contains("<LogonType>InteractiveToken</LogonType>"));
        assert!(!xml.contains("HighestAvailable"));
        assert!(xml.contains("<Priority>4</Priority>"));
        assert!(xml.contains("<Arguments>--autostart</Arguments>"));
        assert!(xml.contains(r#"<UserId>DESKTOP\A&amp;B&lt;User&gt;</UserId>"#));
        assert!(xml.contains(
            r#"<Command>C:\Apps\R&amp;D &lt;Test&gt;&apos;s &quot;Shell&quot;\limzshell-native.exe</Command>"#
        ));

        let bom = encode_utf16_le_bom(&xml);
        assert_eq!(&bom[..2], &[0xFF, 0xFE]);
        let decoded = decode_schtasks_output(&bom);
        let (parsed_path, enabled) =
            parse_task_command_and_enabled(&decoded).expect("should parse generated XML");
        assert_eq!(
            parsed_path,
            PathBuf::from(r#"C:\Apps\R&D <Test>'s "Shell"\limzshell-native.exe"#)
        );
        assert!(enabled);
    }

    #[test]
    fn evaluate_hybrid_autostart_prefers_task_scheduler_and_falls_back_to_run_key() {
        let exe_ok = PathBuf::from(r"C:\Users\Dev\AppData\Local\LimzShell\limzshell-native.exe");
        let run_cmd = r#""C:\Users\Dev\AppData\Local\LimzShell\limzshell-native.exe" --autostart"#;

        assert_eq!(
            evaluate_hybrid_autostart_state(Some((&exe_ok, true)), None, true, |_| true),
            (
                AutostartState::Enabled,
                Some(AutostartBackend::ScheduledTask)
            )
        );
        assert_eq!(
            evaluate_hybrid_autostart_state(Some((&exe_ok, true)), Some(run_cmd), true, |_| true),
            (
                AutostartState::Enabled,
                Some(AutostartBackend::ScheduledTask)
            )
        );
        assert_eq!(
            evaluate_hybrid_autostart_state(Some((&exe_ok, false)), None, true, |_| true),
            (
                AutostartState::DisabledByWindows,
                Some(AutostartBackend::ScheduledTask)
            )
        );
        assert_eq!(
            evaluate_hybrid_autostart_state(Some((&exe_ok, true)), None, true, |_| false),
            (
                AutostartState::StalePath,
                Some(AutostartBackend::ScheduledTask)
            )
        );
        assert_eq!(
            evaluate_hybrid_autostart_state(None, Some(run_cmd), true, |_| true),
            (AutostartState::Enabled, Some(AutostartBackend::RegistryRun))
        );
        assert_eq!(
            evaluate_hybrid_autostart_state(None, Some(run_cmd), false, |_| true),
            (
                AutostartState::DisabledByWindows,
                Some(AutostartBackend::RegistryRun)
            )
        );
        assert_eq!(
            evaluate_hybrid_autostart_state(None, None, true, |_| true),
            (AutostartState::Disabled, None)
        );
    }

    #[test]
    fn hybrid_autostart_status_notes_are_clean_and_em_dash_free() {
        for (state, backend) in [
            (
                AutostartState::Enabled,
                Some(AutostartBackend::ScheduledTask),
            ),
            (AutostartState::Enabled, Some(AutostartBackend::RegistryRun)),
            (AutostartState::Disabled, None),
            (
                AutostartState::DisabledByWindows,
                Some(AutostartBackend::ScheduledTask),
            ),
            (
                AutostartState::DisabledByWindows,
                Some(AutostartBackend::RegistryRun),
            ),
            (
                AutostartState::StalePath,
                Some(AutostartBackend::ScheduledTask),
            ),
        ] {
            let note = autostart_status_note_for_hybrid(state, backend);
            assert!(!note.trim().is_empty());
            assert!(!note.contains('—'));
        }
    }
}
