use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, State};
use tauri_plugin_updater::UpdaterExt;
use tokio::sync::Mutex as AsyncMutex;

use crate::models::{AppUpdateInfo, AppUpdateProgressEvent};

pub const APP_UPDATE_PROGRESS_EVENT: &str = "app-update-progress";
const MAX_RELEASE_NOTES_CHARS: usize = 1200;
const PROGRESS_EMIT_MIN_INTERVAL_MS: u64 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum UpdaterPhase {
    Idle = 0,
    Checking = 1,
    Installing = 2,
}

#[derive(Default)]
pub struct UpdaterSharedState {
    phase: Arc<AtomicU8>,
    cached_update: AsyncMutex<Option<tauri_plugin_updater::Update>>,
}

pub struct UpdaterPhaseGuard {
    phase: Arc<AtomicU8>,
}

impl Drop for UpdaterPhaseGuard {
    fn drop(&mut self) {
        self.phase
            .store(UpdaterPhase::Idle as u8, Ordering::Release);
    }
}

impl UpdaterSharedState {
    pub fn current_phase(&self) -> UpdaterPhase {
        match self.phase.load(Ordering::Acquire) {
            1 => UpdaterPhase::Checking,
            2 => UpdaterPhase::Installing,
            _ => UpdaterPhase::Idle,
        }
    }

    pub fn try_begin(&self, next: UpdaterPhase) -> Result<UpdaterPhaseGuard, String> {
        if next == UpdaterPhase::Idle {
            return Err(String::from("Invalid updater state transition"));
        }
        match self.phase.compare_exchange(
            UpdaterPhase::Idle as u8,
            next as u8,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => Ok(UpdaterPhaseGuard {
                phase: Arc::clone(&self.phase),
            }),
            Err(1) => Err(String::from("An update check is already in progress.")),
            Err(2) => Err(String::from("An update is already being installed.")),
            Err(_) => Err(String::from("Updater is currently busy.")),
        }
    }
}

pub fn sanitize_release_notes(raw: Option<&str>) -> Option<String> {
    let raw = raw?;
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut cleaned = String::with_capacity(normalized.len().min(MAX_RELEASE_NOTES_CHARS));
    let mut consecutive_newlines = 0u8;

    for ch in normalized.chars() {
        if ch == '\n' {
            consecutive_newlines = consecutive_newlines.saturating_add(1);
            if consecutive_newlines <= 2 {
                cleaned.push('\n');
            }
            continue;
        }
        if ch.is_control() {
            continue;
        }
        consecutive_newlines = 0;
        cleaned.push(ch);
    }

    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.chars().count() <= MAX_RELEASE_NOTES_CHARS {
        return Some(trimmed.to_string());
    }

    let truncated: String = trimmed
        .chars()
        .take(MAX_RELEASE_NOTES_CHARS.saturating_sub(3))
        .collect();
    Some(format!("{}...", truncated.trim_end()))
}

pub fn compute_download_percent(downloaded: u64, total: Option<u64>) -> Option<u8> {
    let total = total.filter(|&bytes| bytes > 0)?;
    let pct = ((u128::from(downloaded) * 100) / u128::from(total)).min(100);
    Some(pct as u8)
}

pub fn format_updater_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("signature") || lower.contains("minisign") || lower.contains("pubkey") {
        return String::from(
            "Update signature verification failed. The download was aborted for safety.",
        );
    }
    if lower.contains("404") || lower.contains("not found") || lower.contains("no release") {
        return String::from("Update metadata is currently unavailable on GitHub Releases.");
    }
    if lower.contains("dns")
        || lower.contains("connect")
        || lower.contains("network")
        || lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("error sending request")
        || lower.contains("offline")
    {
        return String::from(
            "Unable to connect to GitHub Releases. Check your internet connection.",
        );
    }
    if lower.contains("checksum") || lower.contains("hash") || lower.contains("corrupt") {
        return String::from("Downloaded update package appears corrupted. Please try again.");
    }
    String::from("Unable to complete update right now. Please try again later.")
}

fn format_update_date(update: &tauri_plugin_updater::Update) -> Option<String> {
    let dt = update.date?;
    Some(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        dt.year(),
        u8::from(dt.month()),
        dt.day(),
        dt.hour(),
        dt.minute(),
        dt.second()
    ))
}

fn emit_progress(
    app: &AppHandle,
    stage: &str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    percent: Option<u8>,
    message: Option<String>,
) {
    let _ = app.emit(
        APP_UPDATE_PROGRESS_EVENT,
        &AppUpdateProgressEvent {
            stage: stage.to_string(),
            downloaded_bytes,
            total_bytes,
            percent,
            message,
        },
    );
}

#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[tauri::command]
pub async fn check_for_app_update(
    app: AppHandle,
    state: State<'_, UpdaterSharedState>,
) -> Result<AppUpdateInfo, String> {
    let _guard = state.try_begin(UpdaterPhase::Checking)?;
    let current_version = get_app_version();

    let updater = app.updater().map_err(|err| {
        tracing::warn!(target: "limzshell::updater", "Failed to initialize updater: {err}");
        format_updater_error(&err.to_string())
    })?;

    let maybe_update = updater.check().await.map_err(|err| {
        tracing::warn!(target: "limzshell::updater", "Update check failed: {err}");
        format_updater_error(&err.to_string())
    })?;

    match maybe_update {
        Some(update) => {
            let info = AppUpdateInfo {
                available: true,
                current_version,
                latest_version: Some(update.version.clone()),
                release_date: format_update_date(&update),
                release_notes: sanitize_release_notes(update.body.as_deref()),
            };
            let mut cache = state.cached_update.lock().await;
            *cache = Some(update);
            tracing::info!(
                target: "limzshell::updater",
                "Update available: {:?}",
                info.latest_version
            );
            Ok(info)
        }
        None => {
            let mut cache = state.cached_update.lock().await;
            *cache = None;
            Ok(AppUpdateInfo {
                available: false,
                current_version,
                latest_version: None,
                release_date: None,
                release_notes: None,
            })
        }
    }
}

#[tauri::command]
pub async fn install_app_update(
    app: AppHandle,
    state: State<'_, UpdaterSharedState>,
) -> Result<(), String> {
    let _guard = state.try_begin(UpdaterPhase::Installing)?;

    let cached = {
        let mut guard = state.cached_update.lock().await;
        guard.take()
    };

    let update = match cached {
        Some(u) => u,
        None => {
            let updater = app.updater().map_err(|err| {
                let msg = format_updater_error(&err.to_string());
                emit_progress(&app, "error", 0, None, None, Some(msg.clone()));
                msg
            })?;
            match updater.check().await {
                Ok(Some(u)) => u,
                Ok(None) => {
                    let msg = String::from("LimzShell is already up to date.");
                    emit_progress(&app, "error", 0, None, None, Some(msg.clone()));
                    return Err(msg);
                }
                Err(err) => {
                    tracing::warn!(target: "limzshell::updater", "Pre-install check failed: {err}");
                    let msg = format_updater_error(&err.to_string());
                    emit_progress(&app, "error", 0, None, None, Some(msg.clone()));
                    return Err(msg);
                }
            }
        }
    };

    tracing::info!(
        target: "limzshell::updater",
        "Starting download for version {}",
        update.version
    );
    emit_progress(&app, "downloading", 0, None, Some(0), None);

    let downloaded_acc = Arc::new(AtomicU64::new(0));
    let total_acc = Arc::new(AtomicU64::new(0));
    let last_emit = std::sync::Mutex::new((Instant::now(), 0u8));

    let app_chunk = app.clone();
    let downloaded_chunk = Arc::clone(&downloaded_acc);
    let total_chunk = Arc::clone(&total_acc);

    let app_finish = app.clone();
    let downloaded_finish = Arc::clone(&downloaded_acc);
    let total_finish = Arc::clone(&total_acc);

    let bytes = update
        .download(
            move |chunk_len, content_length| {
                let downloaded = downloaded_chunk
                    .fetch_add(chunk_len as u64, Ordering::Relaxed)
                    .saturating_add(chunk_len as u64);
                if let Some(total) = content_length {
                    total_chunk.store(total, Ordering::Relaxed);
                }
                let total_opt = match total_chunk.load(Ordering::Relaxed) {
                    0 => content_length,
                    n => Some(n),
                };
                let pct = compute_download_percent(downloaded, total_opt);

                let should_emit = if let Ok(mut guard) = last_emit.lock() {
                    let elapsed_ok =
                        guard.0.elapsed() >= Duration::from_millis(PROGRESS_EMIT_MIN_INTERVAL_MS);
                    let pct_val = pct.unwrap_or(0);
                    let pct_jumped = pct_val >= 100 || pct_val.saturating_sub(guard.1) >= 2;
                    if elapsed_ok || pct_jumped {
                        guard.0 = Instant::now();
                        guard.1 = pct_val;
                        true
                    } else {
                        false
                    }
                } else {
                    false
                };

                if should_emit {
                    emit_progress(&app_chunk, "downloading", downloaded, total_opt, pct, None);
                }
            },
            move || {
                let downloaded = downloaded_finish.load(Ordering::Relaxed);
                let total_opt = match total_finish.load(Ordering::Relaxed) {
                    0 => None,
                    n => Some(n),
                };
                emit_progress(
                    &app_finish,
                    "verifying",
                    downloaded,
                    total_opt,
                    Some(100),
                    None,
                );
            },
        )
        .await
        .map_err(|err| {
            tracing::error!(target: "limzshell::updater", "Download/verify failed: {err}");
            let msg = format_updater_error(&err.to_string());
            emit_progress(&app, "error", 0, None, None, Some(msg.clone()));
            msg
        })?;

    let final_len = bytes.len() as u64;
    emit_progress(
        &app,
        "installing",
        final_len,
        Some(final_len),
        Some(100),
        None,
    );

    tracing::info!(
        target: "limzshell::updater",
        "Payload verified ({} bytes); restoring Windows OS state before installer handoff",
        final_len
    );

    // CRITICAL: NSIS `update.install(&bytes)` exits this process immediately on Windows.
    // Restore Windows Taskbar, all monitor work areas, cloaked flyouts, keyboard hooks,
    // and stop the watchdog before handing off to the installer.
    crate::os::taskbar::shutdown_and_restore(Some(&app));

    update.install(&bytes).map_err(|err| {
        tracing::error!(target: "limzshell::updater", "Installer handoff failed: {err}");
        let msg = format_updater_error(&err.to_string());
        emit_progress(
            &app,
            "error",
            final_len,
            Some(final_len),
            None,
            Some(msg.clone()),
        );
        msg
    })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_release_notes_strips_control_chars_and_truncates() {
        assert_eq!(sanitize_release_notes(None), None);
        assert_eq!(sanitize_release_notes(Some("   \r\n\t  ")), None);
        assert_eq!(
            sanitize_release_notes(Some("Line 1\x07\r\n\r\n\r\nLine 2\x1b")),
            Some(String::from("Line 1\n\nLine 2"))
        );

        let long = "x".repeat(1500);
        let cleaned = sanitize_release_notes(Some(&long)).unwrap();
        assert!(cleaned.chars().count() <= 1200);
        assert!(cleaned.ends_with("..."));
    }

    #[test]
    fn compute_download_percent_handles_bounds_and_zero_total() {
        assert_eq!(compute_download_percent(500, None), None);
        assert_eq!(compute_download_percent(500, Some(0)), None);
        assert_eq!(compute_download_percent(0, Some(1000)), Some(0));
        assert_eq!(compute_download_percent(250, Some(1000)), Some(25));
        assert_eq!(compute_download_percent(1500, Some(1000)), Some(100));
        assert_eq!(
            compute_download_percent(u64::MAX / 2, Some(u64::MAX - 1)),
            Some(50)
        );
    }

    #[test]
    fn updater_shared_state_prevents_concurrent_operations_and_resets_on_drop() {
        let state = UpdaterSharedState::default();
        assert_eq!(state.current_phase(), UpdaterPhase::Idle);

        {
            let _guard = state.try_begin(UpdaterPhase::Checking).unwrap();
            assert_eq!(state.current_phase(), UpdaterPhase::Checking);
            assert!(state.try_begin(UpdaterPhase::Checking).is_err());
            assert!(state.try_begin(UpdaterPhase::Installing).is_err());
        }

        assert_eq!(state.current_phase(), UpdaterPhase::Idle);

        {
            let _guard = state.try_begin(UpdaterPhase::Installing).unwrap();
            assert_eq!(state.current_phase(), UpdaterPhase::Installing);
            assert!(state.try_begin(UpdaterPhase::Checking).is_err());
        }

        assert_eq!(state.current_phase(), UpdaterPhase::Idle);
    }

    #[test]
    fn format_updater_error_returns_friendly_messages() {
        let offline = format_updater_error("error sending request for url: dns error");
        assert!(offline.to_ascii_lowercase().contains("connect"));

        let missing = format_updater_error("status 404 Not Found");
        assert!(missing.to_ascii_lowercase().contains("unavailable"));

        let sig = format_updater_error("signature verification failed");
        assert!(sig.to_ascii_lowercase().contains("signature"));
    }
}
