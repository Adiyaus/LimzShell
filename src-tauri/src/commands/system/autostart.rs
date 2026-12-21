use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_EXPAND_SZ,
    REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
};

use crate::os::wic::to_wide_null;

use super::autostart_task;
use super::{expand_windows_env_vars, strip_windows_verbatim_prefix, wide_buf_to_string};

const AUTOSTART_RUN_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const AUTOSTART_APPROVED_SUBKEY: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const AUTOSTART_VALUE_NAME: PCWSTR = w!("LimzShell");
const AUTOSTART_ARG: &str = "--autostart";
const STARTUP_APPROVED_ENABLED_BYTES: [u8; 12] = [0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
const AUTOSTART_LOG_MAX_BYTES: u64 = 16 * 1024;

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

pub(crate) fn log_autostart_error(context: &str, detail: &str) {
    tracing::warn!(target: "limzshell::autostart", context, "{detail}");
    let Some(local_app) = env::var_os("LOCALAPPDATA") else {
        return;
    };
    let dir = PathBuf::from(local_app).join("LimzShell");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let log_path = dir.join("autostart.log");
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let line = format!("[{ts}] [{context}] {detail}\n");
    let truncate = fs::metadata(&log_path)
        .map(|m| m.len() >= AUTOSTART_LOG_MAX_BYTES)
        .unwrap_or(false);
    if truncate {
        let _ = fs::write(&log_path, line);
    } else if let Ok(mut file) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        use std::io::Write;
        let _ = file.write_all(line.as_bytes());
    }
}

pub(crate) fn clean_executable_path(exe_path: &Path) -> PathBuf {
    PathBuf::from(strip_windows_verbatim_prefix(&exe_path.to_string_lossy()))
}

pub(crate) fn format_autostart_command(exe_path: &Path) -> String {
    let clean = clean_executable_path(exe_path);
    format!("\"{}\" {AUTOSTART_ARG}", clean.display())
}

pub(crate) fn parse_autostart_exe_path(command: &str) -> Option<PathBuf> {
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
    let clean = strip_windows_verbatim_prefix(raw_exe);
    if clean.is_empty() {
        None
    } else {
        Some(PathBuf::from(clean))
    }
}

pub(crate) fn is_startup_approved_bytes_enabled(bytes: &[u8]) -> bool {
    match bytes.first().copied() {
        None => true,
        Some(first) => matches!(first, 0x00 | 0x02 | 0x06),
    }
}

pub(crate) fn autostart_utf16_bytes(command: &str) -> Vec<u8> {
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
    if query_err == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if query_err != ERROR_SUCCESS {
        return Err(format!(
            "Failed to query LimzShell Run entry: {query_err:?}"
        ));
    }
    if byte_len < 2 {
        return Ok(None);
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
        return Ok(None);
    }
    if val_type == REG_EXPAND_SZ {
        Ok(Some(expand_windows_env_vars(&raw)))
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
    if query_err == ERROR_FILE_NOT_FOUND {
        return Ok(true);
    }
    if query_err != ERROR_SUCCESS {
        return Err(format!(
            "Failed to query StartupApproved LimzShell entry: {query_err:?}"
        ));
    }
    if byte_len == 0 {
        return Ok(true);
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

fn delete_legacy_run_entry() -> Result<(), String> {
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

fn try_migrate_legacy_run_to_task_scheduler(clean_exe: &Path, existing_cmd: &str) {
    match autostart_task::register_autostart_task(clean_exe) {
        Ok(()) => {
            let _ = delete_legacy_run_entry();
            tracing::info!(
                target: "limzshell::autostart",
                "Migrated autostart from HKCU\\Run to Task Scheduler ({}, LeastPrivilege, PT0S)",
                autostart_task::AUTOSTART_TASK_NAME
            );
        }
        Err(err) => {
            log_autostart_error("migrate_run_to_task_scheduler", &err);
            let expected = format_autostart_command(clean_exe);
            if existing_cmd != expected {
                if let Err(write_err) = write_run_autostart_command(&expected) {
                    log_autostart_error("auto_heal_run_entry", &write_err);
                }
            }
        }
    }
}

/// Auto-heals or migrates legacy `HKCU\Run` startup entries to `LimzShellAutoStart` on production launch.
pub(crate) fn auto_heal_autostart_on_launch() {
    if cfg!(debug_assertions) {
        return;
    }
    let Ok(exe_path) = std::env::current_exe() else {
        return;
    };
    let clean_exe = clean_executable_path(&exe_path);
    if !clean_exe.is_file() {
        return;
    }

    if let Ok(Some((task_exe, enabled))) = autostart_task::query_autostart_task() {
        if enabled && task_exe != clean_exe {
            if let Err(err) = autostart_task::register_autostart_task(&clean_exe) {
                log_autostart_error("auto_heal_task_scheduler", &err);
            }
        }
        if read_run_autostart_command().ok().flatten().is_some() {
            let _ = delete_legacy_run_entry();
        }
        return;
    }

    let existing = match read_run_autostart_command() {
        Ok(Some(cmd)) => cmd,
        Ok(None) => return,
        Err(err) => {
            log_autostart_error("read_run_entry", &err);
            return;
        }
    };
    match is_autostart_approved_in_registry() {
        Ok(true) => {}
        Ok(false) => return,
        Err(err) => {
            log_autostart_error("read_startup_approved", &err);
            return;
        }
    }
    try_migrate_legacy_run_to_task_scheduler(&clean_exe, &existing);
}

/// Checks whether LimzShell is configured to launch on Windows sign-in (Task Scheduler or legacy `HKCU\Run`).
#[tauri::command]
pub fn get_autostart_enabled() -> Result<bool, String> {
    if let Ok(Some((task_exe, enabled))) = autostart_task::query_autostart_task() {
        return Ok(enabled && task_exe.is_file());
    }

    let Some(command) = read_run_autostart_command()? else {
        return Ok(false);
    };
    let Some(exe_path) = parse_autostart_exe_path(&command) else {
        return Ok(false);
    };
    if !exe_path.is_file() {
        return Ok(false);
    }
    let approved = is_autostart_approved_in_registry()?;
    if approved && !cfg!(debug_assertions) {
        if let Ok(current_exe) = std::env::current_exe() {
            let clean_exe = clean_executable_path(&current_exe);
            if clean_exe.is_file() {
                try_migrate_legacy_run_to_task_scheduler(&clean_exe, &command);
            }
        }
    }
    Ok(approved)
}

/// Enables or disables instant startup via per-user `LeastPrivilege` Task Scheduler (`PT0S`),
/// cleaning legacy `HKCU\Run` entries to prevent double-launch and falling back to `HKCU\Run` if blocked.
#[tauri::command]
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
        match autostart_task::register_autostart_task(&clean_exe) {
            Ok(()) => {
                let _ = delete_legacy_run_entry();
                tracing::info!(
                    target: "limzshell::autostart",
                    "Registered Task Scheduler startup ({}, LeastPrivilege, PT0S)",
                    autostart_task::AUTOSTART_TASK_NAME
                );
                return Ok(true);
            }
            Err(task_err) => {
                log_autostart_error("register_task_scheduler_fallback", &task_err);
                let command = format_autostart_command(&clean_exe);
                write_run_autostart_command(&command)?;
                set_startup_approved_enabled(true)?;
                return Ok(true);
            }
        }
    }

    if let Err(err) = autostart_task::delete_autostart_task() {
        log_autostart_error("delete_task_scheduler", &err);
    }
    delete_legacy_run_entry()?;
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_autostart_command_quotes_path_strips_verbatim_and_encodes_utf16() {
        let cmd = format_autostart_command(Path::new(
            r"\\?\C:\Users\Dev User\AppData\Local\LimzShell\limzshell.exe",
        ));
        assert_eq!(
            cmd,
            r#""C:\Users\Dev User\AppData\Local\LimzShell\limzshell.exe" --autostart"#
        );

        let bytes = autostart_utf16_bytes(&cmd);
        assert_eq!(bytes.len(), (cmd.encode_utf16().count() + 1) * 2);
        assert_eq!(&bytes[bytes.len() - 2..], &[0, 0]);

        let unc = format_autostart_command(Path::new(r"\\?\UNC\server\share\limzshell.exe"));
        assert_eq!(unc, r#""\\server\share\limzshell.exe" --autostart"#);
    }

    #[test]
    fn parse_autostart_exe_path_handles_quoted_unquoted_and_args() {
        assert_eq!(
            parse_autostart_exe_path(
                r#""C:\Users\Dev User\AppData\Local\LimzShell\limzshell.exe" --autostart"#
            ),
            Some(PathBuf::from(
                r"C:\Users\Dev User\AppData\Local\LimzShell\limzshell.exe"
            ))
        );
        assert_eq!(
            parse_autostart_exe_path(r"\\?\C:\LimzShell\limzshell.exe --autostart"),
            Some(PathBuf::from(r"C:\LimzShell\limzshell.exe"))
        );
        assert_eq!(parse_autostart_exe_path("   "), None);
    }

    #[test]
    fn startup_approved_byte_flags_distinguish_enabled_and_disabled() {
        assert!(is_startup_approved_bytes_enabled(&[]));
        assert!(is_startup_approved_bytes_enabled(&[
            0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]));
        assert!(is_startup_approved_bytes_enabled(&[
            0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]));
        assert!(!is_startup_approved_bytes_enabled(&[
            0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]));
        assert!(!is_startup_approved_bytes_enabled(&[
            0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]));
        assert!(!is_startup_approved_bytes_enabled(&[
            0x07, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0
        ]));
    }
}
