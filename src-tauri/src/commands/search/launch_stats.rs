use std::cmp::Ordering;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager};

use crate::commands::system::AppsSharedState;
use crate::models::AppLaunchStat;

pub const MAX_LAUNCH_STATS_ENTRIES: usize = 120;
const FRECENCY_HALF_LIFE_HOURS: f64 = 72.0;

#[derive(Default)]
struct AppLaunchStatsInner {
    loaded: bool,
    file_path: Option<PathBuf>,
    stats: Vec<AppLaunchStat>,
}

#[derive(Default)]
pub struct AppLaunchStatsState {
    inner: Mutex<AppLaunchStatsInner>,
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn resolve_launch_stats_path(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(config_dir) = app.path().app_config_dir() {
        return Some(config_dir.join("app-launch-stats.json"));
    }
    env::var_os("APPDATA").map(|dir| {
        PathBuf::from(dir)
            .join("LimzShell")
            .join("app-launch-stats.json")
    })
}

/// Normalizes an application launch path/AUMID into a stable case-insensitive stat key.
pub fn normalize_stat_app_key(raw_path: &str) -> Option<String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed.len() > 512 || trimmed.chars().any(char::is_control) {
        return None;
    }
    let normalized: String = trimmed
        .chars()
        .map(|c| if c == '/' { '\\' } else { c })
        .collect::<String>()
        .to_ascii_lowercase();
    if normalized.is_empty() {
        None
    } else {
        Some(normalized)
    }
}

/// Computes a frecency score combining total launch frequency with exponential recency decay.
pub fn compute_frecency_score(launch_count: u32, last_launched_ms: u64, now_ms: u64) -> f64 {
    if launch_count == 0 {
        return 0.0;
    }
    let age_ms = now_ms.saturating_sub(last_launched_ms);
    let age_hours = (age_ms as f64) / 3_600_000.0;
    let decay = 0.5_f64.powf(age_hours / FRECENCY_HALF_LIFE_HOURS);
    (launch_count as f64) * (0.35 + 1.65 * decay)
}

pub fn sort_launch_stats_by_frecency(stats: &mut [AppLaunchStat], now_ms: u64) {
    stats.sort_by(|a, b| {
        let sa = compute_frecency_score(a.launch_count, a.last_launched_ms, now_ms);
        let sb = compute_frecency_score(b.launch_count, b.last_launched_ms, now_ms);
        sb.partial_cmp(&sa)
            .unwrap_or(Ordering::Equal)
            .then_with(|| b.last_launched_ms.cmp(&a.last_launched_ms))
            .then_with(|| a.app_key.cmp(&b.app_key))
    });
}

/// Updates or inserts a launch stat and evicts the lowest-frecency entry if over `max_entries`.
pub fn record_launch_stat_in_vec(
    stats: &mut Vec<AppLaunchStat>,
    normalized_key: &str,
    now_ms: u64,
    max_entries: usize,
) {
    let cap = max_entries.max(1);
    if let Some(existing) = stats.iter_mut().find(|s| s.app_key == normalized_key) {
        existing.launch_count = existing.launch_count.saturating_add(1);
        existing.last_launched_ms = existing.last_launched_ms.max(now_ms);
    } else {
        stats.push(AppLaunchStat {
            app_key: normalized_key.to_string(),
            launch_count: 1,
            last_launched_ms: now_ms,
        });
    }

    sort_launch_stats_by_frecency(stats, now_ms);
    if stats.len() > cap {
        stats.truncate(cap);
    }
}

pub fn load_stats_from_file(path: &Path) -> Vec<AppLaunchStat> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(parsed) = serde_json::from_str::<Vec<AppLaunchStat>>(&raw) else {
        return Vec::new();
    };
    let mut cleaned: Vec<AppLaunchStat> =
        Vec::with_capacity(parsed.len().min(MAX_LAUNCH_STATS_ENTRIES));
    for item in parsed {
        let Some(key) = normalize_stat_app_key(&item.app_key) else {
            continue;
        };
        if item.launch_count == 0 {
            continue;
        }
        if let Some(existing) = cleaned.iter_mut().find(|s| s.app_key == key) {
            existing.launch_count = existing.launch_count.saturating_add(item.launch_count);
            existing.last_launched_ms = existing.last_launched_ms.max(item.last_launched_ms);
        } else {
            cleaned.push(AppLaunchStat {
                app_key: key,
                launch_count: item.launch_count,
                last_launched_ms: item.last_launched_ms,
            });
        }
    }
    sort_launch_stats_by_frecency(&mut cleaned, now_epoch_ms());
    cleaned.truncate(MAX_LAUNCH_STATS_ENTRIES);
    cleaned
}

/// Atomically persists launch stats to disk by writing a sibling temp file and renaming it into place.
pub fn save_stats_to_file_atomic(path: &Path, stats: &[AppLaunchStat]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create launch stats directory: {e}"))?;
    }
    let json = serde_json::to_string(stats)
        .map_err(|e| format!("Failed to serialize launch stats: {e}"))?;
    let tmp_name = format!(
        "{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("app-launch-stats.json")
    );
    let tmp_path = path.with_file_name(tmp_name);
    fs::write(&tmp_path, json).map_err(|e| format!("Failed to write temp launch stats: {e}"))?;
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to finalize launch stats file: {err}"));
    }
    Ok(())
}

fn ensure_stats_loaded(app: &AppHandle, inner: &mut AppLaunchStatsInner) {
    if inner.loaded {
        return;
    }
    let path = resolve_launch_stats_path(app);
    if let Some(ref p) = path {
        inner.stats = load_stats_from_file(p);
    }
    inner.file_path = path;
    inner.loaded = true;
}

/// Records an already-authorized app launch and schedules atomic persistence on a blocking worker.
pub fn record_authorized_app_launch(app: &AppHandle, raw_path: &str) -> Vec<AppLaunchStat> {
    let Some(key) = normalize_stat_app_key(raw_path) else {
        return Vec::new();
    };
    let Some(state) = app.try_state::<AppLaunchStatsState>() else {
        return Vec::new();
    };
    let now_ms = now_epoch_ms();
    let (snapshot, file_path) = {
        let Ok(mut guard) = state.inner.lock() else {
            return Vec::new();
        };
        ensure_stats_loaded(app, &mut guard);
        record_launch_stat_in_vec(&mut guard.stats, &key, now_ms, MAX_LAUNCH_STATS_ENTRIES);
        (guard.stats.clone(), guard.file_path.clone())
    };

    if let Some(path) = file_path {
        let to_save = snapshot.clone();
        tauri::async_runtime::spawn_blocking(move || {
            if let Err(err) = save_stats_to_file_atomic(&path, &to_save) {
                tracing::warn!(target: "limzshell::search", "{err}");
            }
        });
    }

    snapshot
}

/// Returns persisted application launch statistics sorted by frecency descending.
#[tauri::command]
pub async fn get_app_launch_stats(app: AppHandle) -> Result<Vec<AppLaunchStat>, String> {
    tokio::task::spawn_blocking(move || {
        let Some(state) = app.try_state::<AppLaunchStatsState>() else {
            return Vec::new();
        };
        let Ok(mut guard) = state.inner.lock() else {
            return Vec::new();
        };
        ensure_stats_loaded(&app, &mut guard);
        sort_launch_stats_by_frecency(&mut guard.stats, now_epoch_ms());
        guard.stats.clone()
    })
    .await
    .map_err(|e| format!("Failed to load app launch stats: {e}"))
}

/// Records a launch for an allowlist-validated application path and returns updated frecency stats.
#[tauri::command]
pub async fn record_app_launch(app: AppHandle, path: String) -> Result<Vec<AppLaunchStat>, String> {
    let authorized = app
        .try_state::<AppsSharedState>()
        .and_then(|s| {
            s.launch_allowlist
                .lock()
                .ok()
                .and_then(|guard| guard.authorize_icon_path(&path))
        })
        .ok_or_else(|| String::from("App launch stat target is not in the authorized allowlist"))?;

    Ok(record_authorized_app_launch(&app, &authorized))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_stat_app_key_normalizes_slashes_case_and_rejects_invalid() {
        assert_eq!(
            normalize_stat_app_key("  C:/Program Files/App/App.exe  ").as_deref(),
            Some(r"c:\program files\app\app.exe")
        );
        assert_eq!(
            normalize_stat_app_key("shell:AppsFolder\\Microsoft.WindowsTerminal!App").as_deref(),
            Some("shell:appsfolder\\microsoft.windowsterminal!app")
        );
        assert_eq!(normalize_stat_app_key("   "), None);
        assert_eq!(normalize_stat_app_key("C:\\bad\0path.exe"), None);
    }

    #[test]
    fn frecency_favors_recent_and_frequent_launches_and_enforces_cap_eviction() {
        let now = 1_750_000_000_000u64;
        let hour = 3_600_000u64;

        let recent_score = compute_frecency_score(2, now - hour, now);
        let stale_score = compute_frecency_score(2, now - (240 * hour), now);
        assert!(recent_score > stale_score);

        let high_freq = compute_frecency_score(10, now - (12 * hour), now);
        let low_freq = compute_frecency_score(1, now, now);
        assert!(high_freq > low_freq);

        let mut stats = Vec::new();
        record_launch_stat_in_vec(&mut stats, "c:\\old.exe", now - (500 * hour), 3);
        record_launch_stat_in_vec(&mut stats, "c:\\mid.exe", now - (24 * hour), 3);
        record_launch_stat_in_vec(&mut stats, "c:\\hot.exe", now - hour, 3);
        record_launch_stat_in_vec(&mut stats, "c:\\hot.exe", now, 3);
        // Fourth distinct entry must evict the lowest-frecency entry (`c:\old.exe`).
        record_launch_stat_in_vec(&mut stats, "c:\\new.exe", now, 3);

        assert_eq!(stats.len(), 3);
        assert_eq!(stats[0].app_key, "c:\\hot.exe");
        assert_eq!(stats[0].launch_count, 2);
        assert!(!stats.iter().any(|s| s.app_key == "c:\\old.exe"));
    }

    #[test]
    fn atomic_persistence_roundtrips_cleanly_without_leaving_temp_files() {
        let temp_dir = env::temp_dir().join(format!(
            "limzshell_launch_stats_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&temp_dir);
        let target = temp_dir.join("app-launch-stats.json");
        let tmp = temp_dir.join("app-launch-stats.json.tmp");

        let sample = vec![
            AppLaunchStat {
                app_key: String::from(r"c:\apps\code.exe"),
                launch_count: 5,
                last_launched_ms: 1_750_000_000_000,
            },
            AppLaunchStat {
                app_key: String::from("shell:appsfolder\\microsoft.windowsterminal!app"),
                launch_count: 2,
                last_launched_ms: 1_750_000_050_000,
            },
        ];

        save_stats_to_file_atomic(&target, &sample).expect("atomic save must succeed");
        assert!(target.is_file());
        assert!(
            !tmp.exists(),
            "temp file must not remain after atomic rename"
        );

        let loaded = load_stats_from_file(&target);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].app_key, r"c:\apps\code.exe");
        assert_eq!(loaded[0].launch_count, 5);

        let _ = fs::remove_dir_all(&temp_dir);
    }
}
