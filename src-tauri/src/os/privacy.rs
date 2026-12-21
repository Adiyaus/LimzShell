use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    REG_QWORD, REG_VALUE_TYPE,
};

use crate::commands::controls::audio::read_microphone_status;
use crate::models::PrivacyIndicatorState;
use crate::os::wic::to_wide_null;

pub const PRIVACY_STATUS_CHANGED_EVENT: &str = "privacy-status-changed";
pub const MAX_PRIVACY_APPS: usize = 4;
const PRIVACY_POLL_INTERVAL: Duration = Duration::from_millis(1500);
const CONSENT_MICROPHONE_PATH: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";
const CONSENT_WEBCAM_PATH: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\webcam";

struct HKeyGuard(HKEY);

impl Drop for HKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

pub fn is_consent_entry_active(last_used_start: u64, last_used_stop: u64) -> bool {
    last_used_start > 0 && last_used_stop == 0
}

fn split_camel_words(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 4);
    let chars: Vec<char> = raw.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if i > 0 && ch.is_uppercase() {
            let prev = chars[i - 1];
            let next_is_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
            if prev.is_lowercase() || (prev.is_uppercase() && next_is_lower) {
                out.push(' ');
            }
        }
        out.push(ch);
    }
    out
}

fn format_friendly_stem(stem: &str) -> Option<String> {
    let trimmed = stem.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let known = match lower.as_str() {
        "obs64" | "obs32" | "obs" => Some("OBS"),
        "chrome" => Some("Chrome"),
        "msedge" => Some("Edge"),
        "firefox" => Some("Firefox"),
        "discord" => Some("Discord"),
        "zoom" => Some("Zoom"),
        "ms-teams" | "msteams" | "teams" => Some("MS Teams"),
        "slack" => Some("Slack"),
        "skype" => Some("Skype"),
        "telegram" => Some("Telegram"),
        "whatsapp" => Some("WhatsApp"),
        "code" => Some("VS Code"),
        "audacity" => Some("Audacity"),
        "voicemeeter" => Some("Voicemeeter"),
        _ => None,
    };
    if let Some(mapped) = known {
        return Some(mapped.to_string());
    }

    let spaced = split_camel_words(&trimmed.replace(['_', '-'], " "));
    let words: Vec<String> = spaced
        .split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) if w.chars().all(|c| !c.is_uppercase()) => {
                    format!("{}{}", first.to_uppercase(), chars.as_str())
                }
                Some(_) => w.to_string(),
                None => String::new(),
            }
        })
        .filter(|w| !w.is_empty())
        .collect();
    if words.is_empty() {
        None
    } else {
        Some(words.join(" "))
    }
}

pub fn clean_non_packaged_app_name(raw_subkey: &str) -> Option<String> {
    let normalized = raw_subkey.trim().replace('#', "\\");
    if normalized.is_empty() {
        return None;
    }
    let file_name = normalized
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or(normalized.as_str())
        .trim();
    let stem = if file_name.to_ascii_lowercase().ends_with(".exe") {
        &file_name[..file_name.len().saturating_sub(4)]
    } else {
        file_name
    };
    format_friendly_stem(stem)
}

pub fn clean_packaged_app_name(raw_subkey: &str) -> Option<String> {
    let trimmed = raw_subkey.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("NonPackaged") {
        return None;
    }
    let base = trimmed
        .rsplit_once('_')
        .map(|(prefix, _)| prefix)
        .unwrap_or(trimmed);
    let without_vendor = base
        .strip_prefix("Microsoft.")
        .or_else(|| base.strip_prefix("Windows."))
        .filter(|rest| !rest.is_empty())
        .unwrap_or(base);
    format_friendly_stem(without_vendor)
}

pub fn normalize_active_app_names(names: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for raw in names {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let key = trimmed.to_ascii_lowercase();
        if seen.insert(key) {
            result.push(trimmed.to_string());
        }
    }
    result.sort_by_key(|a| a.to_ascii_lowercase());
    result.truncate(MAX_PRIVACY_APPS);
    result
}

pub fn has_privacy_state_changed(
    prev: &PrivacyIndicatorState,
    next: &PrivacyIndicatorState,
) -> bool {
    prev != next
}

fn open_hkcu_subkey(path: &str) -> Option<HKeyGuard> {
    let wide = to_wide_null(path);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(wide.as_ptr()),
            0,
            KEY_READ,
            &mut hkey,
        )
    };
    if status == ERROR_SUCCESS && !hkey.is_invalid() {
        Some(HKeyGuard(hkey))
    } else {
        None
    }
}

fn open_child_subkey(parent: HKEY, name: &str) -> Option<HKeyGuard> {
    let wide = to_wide_null(name);
    let mut hkey = HKEY::default();
    let status = unsafe { RegOpenKeyExW(parent, PCWSTR(wide.as_ptr()), 0, KEY_READ, &mut hkey) };
    if status == ERROR_SUCCESS && !hkey.is_invalid() {
        Some(HKeyGuard(hkey))
    } else {
        None
    }
}

fn read_reg_qword(hkey: HKEY, value_name: &str) -> Option<u64> {
    let wide = to_wide_null(value_name);
    let mut value_type = REG_VALUE_TYPE(0);
    let mut bytes = [0u8; 8];
    let mut size = bytes.len() as u32;
    let status = unsafe {
        RegQueryValueExW(
            hkey,
            PCWSTR(wide.as_ptr()),
            None,
            Some(&mut value_type),
            Some(bytes.as_mut_ptr()),
            Some(&mut size),
        )
    };
    if status == ERROR_SUCCESS && value_type == REG_QWORD && size == 8 {
        Some(u64::from_le_bytes(bytes))
    } else {
        None
    }
}

fn enumerate_subkey_names(hkey: HKEY) -> Vec<String> {
    let mut names = Vec::new();
    let mut buf = [0u16; 512];
    for index in 0..512u32 {
        let mut len = buf.len() as u32;
        let status = unsafe {
            RegEnumKeyExW(
                hkey,
                index,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
                None,
                PWSTR::null(),
                None,
                None,
            )
        };
        if status != ERROR_SUCCESS {
            break;
        }
        let name = String::from_utf16_lossy(&buf[..len as usize]);
        if !name.is_empty() {
            names.push(name);
        }
    }
    names
}

fn read_active_consent_apps(consent_root_path: &str) -> Vec<String> {
    let Some(root_guard) = open_hkcu_subkey(consent_root_path) else {
        return Vec::new();
    };
    let mut active_apps = Vec::new();

    for subkey in enumerate_subkey_names(root_guard.0) {
        if subkey.eq_ignore_ascii_case("NonPackaged") {
            if let Some(np_guard) = open_child_subkey(root_guard.0, &subkey) {
                for np_entry in enumerate_subkey_names(np_guard.0) {
                    if let Some(entry_guard) = open_child_subkey(np_guard.0, &np_entry) {
                        let start = read_reg_qword(entry_guard.0, "LastUsedTimeStart").unwrap_or(0);
                        let stop = read_reg_qword(entry_guard.0, "LastUsedTimeStop").unwrap_or(0);
                        if is_consent_entry_active(start, stop) {
                            if let Some(clean) = clean_non_packaged_app_name(&np_entry) {
                                active_apps.push(clean);
                            }
                        }
                    }
                }
            }
            continue;
        }

        if let Some(entry_guard) = open_child_subkey(root_guard.0, &subkey) {
            let start = read_reg_qword(entry_guard.0, "LastUsedTimeStart").unwrap_or(0);
            let stop = read_reg_qword(entry_guard.0, "LastUsedTimeStop").unwrap_or(0);
            if is_consent_entry_active(start, stop) {
                if let Some(clean) = clean_packaged_app_name(&subkey) {
                    active_apps.push(clean);
                }
            }
        }
    }

    normalize_active_app_names(active_apps)
}

/// Passively reads active microphone & webcam usage from Windows CapabilityAccessManager Registry
/// without touching physical camera devices, combined with capture-endpoint mute status.
fn read_privacy_snapshot() -> PrivacyIndicatorState {
    let mic_apps = read_active_consent_apps(CONSENT_MICROPHONE_PATH);
    let camera_apps = read_active_consent_apps(CONSENT_WEBCAM_PATH);
    let mic_active = !mic_apps.is_empty();
    let camera_active = !camera_apps.is_empty();
    let mic_muted = if mic_active {
        read_microphone_status().muted
    } else {
        false
    };

    PrivacyIndicatorState {
        mic_active,
        camera_active,
        mic_apps,
        camera_apps,
        mic_muted,
    }
}

enum PrivacyCommand {
    GetStatus {
        reply: Sender<PrivacyIndicatorState>,
    },
    RefreshNow,
    Shutdown,
}

struct PrivacyWorker {
    tx: Sender<PrivacyCommand>,
    join_handle: Option<JoinHandle<()>>,
}

static PRIVACY_WORKER: OnceLock<Mutex<Option<PrivacyWorker>>> = OnceLock::new();

fn worker_cell() -> &'static Mutex<Option<PrivacyWorker>> {
    PRIVACY_WORKER.get_or_init(|| Mutex::new(None))
}

fn run_privacy_loop<FRead, FEmit>(
    rx: Receiver<PrivacyCommand>,
    poll_interval: Duration,
    mut read_state: FRead,
    mut emit_state: FEmit,
) where
    FRead: FnMut() -> PrivacyIndicatorState,
    FEmit: FnMut(PrivacyIndicatorState),
{
    let mut last_state = read_state();

    loop {
        match rx.recv_timeout(poll_interval) {
            Ok(PrivacyCommand::GetStatus { reply }) => {
                let _ = reply.send(last_state.clone());
            }
            Ok(PrivacyCommand::RefreshNow) | Err(RecvTimeoutError::Timeout) => {
                let next_state = read_state();
                if has_privacy_state_changed(&last_state, &next_state) {
                    last_state = next_state.clone();
                    emit_state(next_state);
                }
            }
            Ok(PrivacyCommand::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

/// Starts the dedicated passive `limzshell-privacy` monitor thread (diff-only IPC, 0% CPU idle).
pub fn init_privacy_subsystem(app: &AppHandle) {
    let Ok(mut guard) = worker_cell().lock() else {
        return;
    };
    if guard.is_some() {
        return;
    }

    let (tx, rx) = mpsc::channel::<PrivacyCommand>();
    let app_handle = app.clone();
    let spawn_result = thread::Builder::new()
        .name(String::from("limzshell-privacy"))
        .spawn(move || {
            run_privacy_loop(
                rx,
                PRIVACY_POLL_INTERVAL,
                read_privacy_snapshot,
                move |st| {
                    let _ = app_handle.emit(PRIVACY_STATUS_CHANGED_EVENT, &st);
                },
            );
        });

    match spawn_result {
        Ok(join_handle) => {
            *guard = Some(PrivacyWorker {
                tx,
                join_handle: Some(join_handle),
            });
        }
        Err(err) => {
            tracing::warn!(
                target: "limzshell::privacy",
                "Failed to spawn limzshell-privacy worker thread: {err}"
            );
        }
    }
}

/// Wakes the privacy monitor to refresh immediately (e.g., after toggling global microphone mute).
pub fn notify_privacy_refresh() {
    if let Ok(guard) = worker_cell().lock() {
        if let Some(worker) = guard.as_ref() {
            let _ = worker.tx.send(PrivacyCommand::RefreshNow);
        }
    }
}

/// Signals `limzshell-privacy` to exit and joins the thread cleanly during shutdown or auto-update.
pub fn shutdown_privacy_monitor() {
    let worker = worker_cell().lock().ok().and_then(|mut g| g.take());
    if let Some(mut w) = worker {
        let _ = w.tx.send(PrivacyCommand::Shutdown);
        if let Some(handle) = w.join_handle.take() {
            let _ = handle.join();
        }
    }
}

/// Returns the current passive microphone & camera privacy indicator state.
#[tauri::command]
pub fn get_privacy_status(app: AppHandle) -> PrivacyIndicatorState {
    init_privacy_subsystem(&app);
    let tx = match worker_cell()
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|w| w.tx.clone()))
    {
        Some(tx) => tx,
        None => return PrivacyIndicatorState::default(),
    };
    let (reply_tx, reply_rx) = mpsc::channel();
    if tx
        .send(PrivacyCommand::GetStatus { reply: reply_tx })
        .is_err()
    {
        return PrivacyIndicatorState::default();
    }
    reply_rx
        .recv_timeout(Duration::from_secs(2))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[test]
    fn is_consent_entry_active_requires_positive_start_and_zero_stop() {
        assert!(is_consent_entry_active(133_500_000_000_000_000, 0));
        assert!(!is_consent_entry_active(0, 0));
        assert!(!is_consent_entry_active(
            133_500_000_000_000_000,
            133_500_000_000_100_000
        ));
        assert!(!is_consent_entry_active(0, 133_500_000_000_100_000));
    }

    #[test]
    fn clean_non_packaged_app_name_extracts_friendly_name_from_hash_encoded_path() {
        assert_eq!(
            clean_non_packaged_app_name(
                "C:#Users#User#AppData#Local#Discord#app-1.0.9000#Discord.exe"
            ),
            Some("Discord".to_string())
        );
        assert_eq!(
            clean_non_packaged_app_name("C:#Program Files#Google#Chrome#Application#chrome.exe"),
            Some("Chrome".to_string())
        );
        assert_eq!(
            clean_non_packaged_app_name("C:#Program Files#obs-studio#bin#64bit#obs64.exe"),
            Some("OBS".to_string())
        );
        assert_eq!(clean_non_packaged_app_name("   "), None);
    }

    #[test]
    fn clean_packaged_app_name_formats_aumid_and_skips_nonpackaged_container() {
        assert_eq!(clean_packaged_app_name("NonPackaged"), None);
        assert_eq!(
            clean_packaged_app_name("Microsoft.WindowsCamera_8wekyb3d8bbwe"),
            Some("Windows Camera".to_string())
        );
        assert_eq!(
            clean_packaged_app_name("MSTeams_8wekyb3d8bbwe"),
            Some("MS Teams".to_string())
        );
        assert_eq!(clean_packaged_app_name(""), None);
    }

    #[test]
    fn normalize_active_app_names_deduplicates_sorts_and_caps_at_max() {
        let names = vec![
            "Zoom".into(),
            "discord".into(),
            "Discord".into(),
            "Chrome".into(),
            "OBS".into(),
            "Teams".into(),
            "   ".into(),
        ];
        assert_eq!(
            normalize_active_app_names(names),
            vec!["Chrome", "discord", "OBS", "Teams"]
        );
    }

    #[test]
    fn has_privacy_state_changed_detects_diffs_accurately() {
        let a = PrivacyIndicatorState::default();
        let b = PrivacyIndicatorState {
            mic_active: true,
            mic_apps: vec!["Discord".into()],
            ..Default::default()
        };
        assert!(!has_privacy_state_changed(&a, &a));
        assert!(has_privacy_state_changed(&a, &b));
    }

    #[test]
    fn worker_loop_emits_only_on_diff_and_stops_cleanly_on_shutdown() {
        let (tx, rx) = mpsc::channel::<PrivacyCommand>();
        let reads = Arc::new(AtomicUsize::new(0));
        let emitted = Arc::new(Mutex::new(Vec::<PrivacyIndicatorState>::new()));

        let reads_clone = Arc::clone(&reads);
        let emitted_clone = Arc::clone(&emitted);

        let handle = thread::spawn(move || {
            run_privacy_loop(
                rx,
                Duration::from_millis(20),
                move || {
                    let n = reads_clone.fetch_add(1, Ordering::SeqCst);
                    if n == 0 {
                        PrivacyIndicatorState::default()
                    } else {
                        PrivacyIndicatorState {
                            mic_active: true,
                            camera_active: false,
                            mic_apps: vec!["Discord".into()],
                            camera_apps: vec![],
                            mic_muted: false,
                        }
                    }
                },
                move |state| {
                    emitted_clone.lock().unwrap().push(state);
                },
            );
        });

        tx.send(PrivacyCommand::RefreshNow).unwrap();
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(PrivacyCommand::GetStatus { reply: reply_tx })
            .unwrap();
        let current = reply_rx.recv_timeout(Duration::from_secs(1)).unwrap();
        assert!(current.mic_active);

        tx.send(PrivacyCommand::RefreshNow).unwrap();
        tx.send(PrivacyCommand::Shutdown).unwrap();
        handle.join().unwrap();

        let events = emitted.lock().unwrap().clone();
        assert_eq!(events.len(), 1);
        assert!(events[0].mic_active);
    }
}
