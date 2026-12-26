use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use windows::core::{w, Interface, BSTR, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_NO_MORE_ITEMS, ERROR_SUCCESS, HANDLE};
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER,
    HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2,
    SHGetKnownFolderItem, KF_FLAG_DEFAULT, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
};

use crate::models::{AppLaunchStat, InstalledApp};
use crate::services::apps::{
    expand_windows_env_vars, extract_icon_from_location_png_bytes, extract_shell_icon_png_bytes,
    extract_shell_item_image_png_bytes, parse_taskbar_lnk_pin_ex, strip_apps_folder_prefix,
    strip_windows_verbatim_prefix, wide_buf_to_string,
};
use crate::services::icon_cache::BoundedIconCache;

pub const MAX_LAUNCH_STATS_ENTRIES: usize = 120;
const FRECENCY_HALF_LIFE_HOURS: f64 = 72.0;
const MAX_START_MENU_DEPTH: usize = 6;
const APP_PATHS_SUBKEY: PCWSTR = w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths");

const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};
const PKEY_LINK_TARGET_PARSING_PATH: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afbf25),
    pid: 2,
};

const BILINGUAL_ALIAS_GROUPS: &[&[&str]] = &[
    &["kamera", "camera"],
    &["kalkulator", "calculator"],
    &["pengaturan", "settings"],
    &["foto", "photos", "photo"],
    &["catatan", "notepad"],
    &["jam", "clock"],
    &["kalender", "calendar"],
    &["cuaca", "weather"],
    &["toko", "store"],
    &[
        "rekam suara",
        "perekam suara",
        "sound recorder",
        "voice recorder",
    ],
    &["berkas", "penjelajah berkas", "file explorer"],
];

pub fn is_safe_launcher_uri(raw: &str) -> bool {
    let lower = raw.trim().to_ascii_lowercase();
    lower.starts_with("steam://") || lower.starts_with("com.epicgames.launcher://")
}

#[derive(Debug, Clone)]
pub struct AppIndexCandidate {
    pub name: String,
    pub launch_path: String,
    pub args: Option<String>,
    pub icon_base64: Option<String>,
    pub source: &'static str,
    pub dedup_target_hint: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrlShortcut {
    pub url: String,
    pub icon_file: Option<String>,
    pub icon_index: i32,
}

#[derive(Debug, Clone)]
pub struct AppIconHint {
    pub icon_location: Option<(String, i32)>,
    pub lnk_path: Option<PathBuf>,
}

pub fn is_noise_shortcut_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() || lower.contains("limzshell") {
        return true;
    }
    const EXACT_NOISE: &[&str] = &[
        "uninstall",
        "remove",
        "hapus",
        "repair",
        "readme",
        "read me",
        "help",
        "manual",
        "manuals",
        "documentation",
        "website",
        "changelog",
        "release notes",
        "license",
    ];
    if EXACT_NOISE.contains(&lower.as_str()) {
        return true;
    }
    const PREFIX_NOISE: &[&str] = &[
        "uninstall ",
        "remove ",
        "hapus ",
        "repair ",
        "visit ",
        "help ",
    ];
    if PREFIX_NOISE.iter().any(|p| lower.starts_with(p)) {
        return true;
    }
    const PHRASE_NOISE: &[&str] = &["release notes", "read me", "changelog"];
    if PHRASE_NOISE.iter().any(|p| lower.contains(p)) {
        return true;
    }
    lower.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| {
        matches!(
            w,
            "readme" | "documentation" | "website" | "help" | "manuals" | "license"
        )
    })
}

pub fn is_noise_executable_target(launch_path: &str, args: Option<&str>) -> bool {
    let lower = launch_path.trim().to_ascii_lowercase();
    let basename = Path::new(&lower)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&lower);
    if matches!(basename, "uninst.exe" | "uninstall.exe") {
        return true;
    }
    if let Some(mid) = basename
        .strip_prefix("unins")
        .and_then(|s| s.strip_suffix(".exe"))
    {
        if !mid.is_empty() && mid.bytes().all(|b| b.is_ascii_digit()) {
            return true;
        }
    }
    if basename == "msiexec.exe" {
        if let Some(arg_str) = args {
            let arg_lower = arg_str.to_ascii_lowercase();
            return arg_lower
                .split_whitespace()
                .any(|tok| tok == "/x" || tok.starts_with("/x{") || tok == "-x");
        }
        return true;
    }
    false
}

pub fn is_valid_launch_target(launch_path: &str) -> bool {
    let trimmed = launch_path.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if lower.starts_with("shell:appsfolder\\") || is_safe_launcher_uri(trimmed) {
        return true;
    }
    if lower.contains("://") || lower.starts_with("javascript:") || lower.starts_with("file:") {
        return false;
    }
    if lower.ends_with("msiexec.exe") || lower.contains("\\msiexec.exe") {
        return false;
    }
    const DOC_EXTS: &[&str] = &[
        ".txt", ".md", ".pdf", ".chm", ".hlp", ".html", ".htm", ".url", ".rtf", ".doc", ".docx",
        ".bat", ".cmd", ".ps1", ".psm1", ".psd1", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh",
        ".hta", ".scr", ".pif", ".reg", ".com", ".cpl", ".msp", ".lnk",
    ];
    !DOC_EXTS.iter().any(|ext| lower.ends_with(ext))
}

pub fn parse_start_menu_url_shortcut(contents: &str) -> Option<ParsedUrlShortcut> {
    let mut in_section = false;
    let mut url: Option<String> = None;
    let mut icon_file: Option<String> = None;
    let mut icon_index = 0i32;

    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_section = line.eq_ignore_ascii_case("[InternetShortcut]");
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key_t = key.trim();
        let val_t = val.trim();
        if key_t.eq_ignore_ascii_case("URL") {
            url = Some(val_t.to_string());
        } else if key_t.eq_ignore_ascii_case("IconFile") && !val_t.is_empty() {
            icon_file = Some(val_t.to_string());
        } else if key_t.eq_ignore_ascii_case("IconIndex") {
            icon_index = val_t.parse::<i32>().unwrap_or(0);
        }
    }

    let candidate_url = url?;
    if !is_safe_launcher_uri(&candidate_url) {
        return None;
    }
    Some(ParsedUrlShortcut {
        url: candidate_url,
        icon_file,
        icon_index,
    })
}

pub fn should_skip_app_path_exe(exe_path: &str) -> bool {
    let lower = exe_path.trim().to_ascii_lowercase();
    let basename = Path::new(&lower)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&lower);
    matches!(
        basename,
        "cmd.exe"
            | "cscript.exe"
            | "wscript.exe"
            | "mshta.exe"
            | "msiexec.exe"
            | "rundll32.exe"
            | "regsvr32.exe"
            | "dllhost.exe"
            | "conhost.exe"
            | "iediagcmd.exe"
            | "ieinstal.exe"
            | "setup.exe"
            | "install.exe"
            | "limzshell.exe"
            | "limzshell-watchdog.exe"
            | "limzshell-native.exe"
    )
}

pub fn merge_and_deduplicate_apps(candidates: Vec<AppIndexCandidate>) -> Vec<InstalledApp> {
    let mut seen_names: HashMap<String, usize> = HashMap::new();
    let mut seen_targets: HashMap<String, usize> = HashMap::new();
    let mut seen_aumids: HashMap<String, usize> = HashMap::new();
    let mut seen_exes_no_args: HashMap<String, usize> = HashMap::new();
    let mut results: Vec<InstalledApp> = Vec::new();

    for cand in candidates {
        let trimmed_name = cand.name.trim();
        let trimmed_launch = cand.launch_path.trim();
        if trimmed_name.is_empty()
            || is_noise_shortcut_name(trimmed_name)
            || !is_valid_launch_target(trimmed_launch)
        {
            continue;
        }

        let name_key = trimmed_name.to_ascii_lowercase();
        let args_norm = cand
            .args
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let target_key = format!("{}::{}", trimmed_launch.to_ascii_lowercase(), args_norm);
        let aumid_key = strip_apps_folder_prefix(trimmed_launch).map(|s| s.to_ascii_lowercase());
        let exe_no_args_key = if args_norm.is_empty() {
            cand.dedup_target_hint
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    if strip_apps_folder_prefix(trimmed_launch).is_none() {
                        Some(trimmed_launch)
                    } else {
                        None
                    }
                })
                .map(|s| s.to_ascii_lowercase())
        } else {
            None
        };

        let existing_idx = seen_names
            .get(&name_key)
            .copied()
            .or_else(|| seen_targets.get(&target_key).copied())
            .or_else(|| aumid_key.as_ref().and_then(|k| seen_aumids.get(k).copied()))
            .or_else(|| {
                exe_no_args_key
                    .as_ref()
                    .and_then(|k| seen_exes_no_args.get(k).copied())
            });

        if let Some(idx) = existing_idx {
            if results[idx].icon_base64.is_none() && cand.icon_base64.is_some() {
                results[idx].icon_base64 = cand.icon_base64;
            }
            continue;
        }

        let idx = results.len();
        seen_names.insert(name_key, idx);
        seen_targets.insert(target_key, idx);
        if let Some(ak) = aumid_key {
            seen_aumids.insert(ak, idx);
        }
        if let Some(ek) = exe_no_args_key {
            seen_exes_no_args.insert(ek, idx);
        }

        results.push(InstalledApp {
            id: format!("app-{idx}"),
            name: trimmed_name.to_string(),
            launch_path: trimmed_launch.to_string(),
            args: cand.args.filter(|s| !s.trim().is_empty()),
            icon_base64: cand.icon_base64,
            source: cand.source.to_string(),
        });
    }

    results.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.launch_path.cmp(&b.launch_path))
    });
    for (idx, item) in results.iter_mut().enumerate() {
        item.id = format!("app-{idx}");
    }
    results
}

pub fn expand_bilingual_query_terms(query: &str) -> Vec<String> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut terms = vec![q.clone()];
    for group in BILINGUAL_ALIAS_GROUPS {
        if group
            .iter()
            .any(|alias| alias.starts_with(&q) || *alias == q)
        {
            for alias in *group {
                if !terms.iter().any(|t| t == alias) {
                    terms.push((*alias).to_string());
                }
            }
        }
    }
    terms
}

pub fn score_app_query(app: &InstalledApp, query: &str) -> Option<i32> {
    let terms = expand_bilingual_query_terms(query);
    if terms.is_empty() {
        return Some(0);
    }
    let name_lower = app.name.to_ascii_lowercase();
    let path_stem = Path::new(&app.launch_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let mut best: Option<i32> = None;
    for (term_idx, term) in terms.iter().enumerate() {
        let alias_penalty = if term_idx == 0 { 0 } else { 15 };
        let candidate_score = if name_lower == *term {
            Some(1000 - alias_penalty)
        } else if name_lower.starts_with(term) {
            Some(850 - alias_penalty)
        } else if name_lower
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word.starts_with(term))
        {
            Some(700 - alias_penalty)
        } else if name_lower.contains(term) {
            Some(520 - alias_penalty)
        } else if !path_stem.is_empty() && path_stem.contains(term) {
            Some(360 - alias_penalty)
        } else if is_subsequence(term, &name_lower) {
            Some(220 - alias_penalty)
        } else {
            None
        };
        if let Some(sc) = candidate_score {
            best = Some(best.map_or(sc, |prev| prev.max(sc)));
        }
    }
    best
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut hay_chars = haystack.chars();
    for nc in needle.chars() {
        if !hay_chars.any(|hc| hc == nc) {
            return false;
        }
    }
    true
}

/// Fuzzy searches installed apps and returns indices ranked by match score then frecency.
pub fn fuzzy_search_apps(
    apps: &[InstalledApp],
    query: &str,
    stats: &[AppLaunchStat],
    limit: usize,
) -> Vec<usize> {
    let now_ms = now_epoch_ms();
    let frecency_map: HashMap<&str, f64> = stats
        .iter()
        .map(|s| {
            (
                s.app_key.as_str(),
                compute_frecency_score(s.launch_count, s.last_launched_ms, now_ms),
            )
        })
        .collect();

    let mut scored: Vec<(usize, i32, f64)> = apps
        .iter()
        .enumerate()
        .filter_map(|(idx, app)| {
            let base = score_app_query(app, query)?;
            let key = normalize_stat_app_key(&app.launch_path).unwrap_or_default();
            let frec = frecency_map.get(key.as_str()).copied().unwrap_or(0.0);
            Some((idx, base, frec))
        })
        .collect();

    scored.sort_by(|a, b| {
        b.1.cmp(&a.1)
            .then_with(|| b.2.partial_cmp(&a.2).unwrap_or(Ordering::Equal))
            .then_with(|| {
                apps[a.0]
                    .name
                    .to_ascii_lowercase()
                    .cmp(&apps[b.0].name.to_ascii_lowercase())
            })
    });
    scored.into_iter().take(limit).map(|(i, _, _)| i).collect()
}

/// Groups sorted installed apps by leading uppercase letter (`'A'..='Z'` or `'#'`).
pub fn group_apps_az(apps: &[InstalledApp]) -> Vec<(char, Vec<usize>)> {
    let mut groups: BTreeMap<char, Vec<usize>> = BTreeMap::new();
    for (idx, app) in apps.iter().enumerate() {
        let first = app
            .name
            .trim()
            .chars()
            .next()
            .map(|c| c.to_ascii_uppercase())
            .filter(|c| c.is_ascii_alphabetic())
            .unwrap_or('#');
        groups.entry(first).or_default().push(idx);
    }
    let mut out: Vec<(char, Vec<usize>)> =
        groups.into_iter().filter(|(ch, _)| *ch != '#').collect();
    // Place '#' at the end if present.
    let hash_indices: Vec<usize> = apps
        .iter()
        .enumerate()
        .filter(|(_, a)| {
            !a.name
                .trim()
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
        })
        .map(|(i, _)| i)
        .collect();
    if !hash_indices.is_empty() {
        out.push(('#', hash_indices));
    }
    out
}

fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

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
    (!normalized.is_empty()).then_some(normalized)
}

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

/// Resolves the shared v1.7.1 / v2.0 `app-launch-stats.json` path under `%APPDATA%`.
pub fn resolve_default_launch_stats_path() -> Option<PathBuf> {
    let appdata = env::var_os("APPDATA")?;
    let tauri_path = PathBuf::from(&appdata)
        .join("com.limzshell.app")
        .join("app-launch-stats.json");
    if tauri_path.exists() {
        return Some(tauri_path);
    }
    let fallback = PathBuf::from(appdata)
        .join("LimzShell")
        .join("app-launch-stats.json");
    if fallback.exists() {
        return Some(fallback);
    }
    Some(tauri_path)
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

struct SearchRegKeyGuard(HKEY);
impl Drop for SearchRegKeyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

fn collect_start_menu_shortcuts_recursive(
    dir: &Path,
    depth: usize,
    lnk_out: &mut Vec<PathBuf>,
    url_out: &mut Vec<PathBuf>,
) {
    if depth > MAX_START_MENU_DEPTH {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_start_menu_shortcuts_recursive(&path, depth + 1, lnk_out, url_out);
        } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            if ext.eq_ignore_ascii_case("lnk") {
                lnk_out.push(path);
            } else if ext.eq_ignore_ascii_case("url") {
                url_out.push(path);
            }
        }
    }
}

fn start_menu_directories() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(pd) = env::var_os("PROGRAMDATA") {
        dirs.push(
            PathBuf::from(pd)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    if let Some(ad) = env::var_os("APPDATA") {
        dirs.push(
            PathBuf::from(ad)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs"),
        );
    }
    dirs
}

fn read_registry_default_string(subkey: HKEY) -> Option<String> {
    let mut val_type = REG_VALUE_TYPE::default();
    let mut byte_len: u32 = 0;
    let query_err = unsafe {
        RegQueryValueExW(
            subkey,
            PCWSTR::null(),
            None,
            Some(&mut val_type),
            None,
            Some(&mut byte_len),
        )
    };
    if query_err != ERROR_SUCCESS
        || byte_len < 2
        || (val_type != REG_SZ && val_type != REG_EXPAND_SZ)
    {
        return None;
    }
    let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
    let mut read_bytes = byte_len;
    let read_err = unsafe {
        RegQueryValueExW(
            subkey,
            PCWSTR::null(),
            None,
            Some(&mut val_type),
            Some(buf.as_mut_ptr().cast::<u8>()),
            Some(&mut read_bytes),
        )
    };
    if read_err != ERROR_SUCCESS {
        return None;
    }
    let raw = wide_buf_to_string(&buf);
    if raw.is_empty() {
        return None;
    }
    let expanded = if val_type == REG_EXPAND_SZ {
        expand_windows_env_vars(&raw)
    } else {
        raw
    };
    let cleaned = expanded.trim().trim_matches('"').trim();
    (!cleaned.is_empty()).then(|| cleaned.to_string())
}

fn collect_registry_app_paths_candidates(
    pre_indexed_exes: &HashSet<String>,
) -> Vec<AppIndexCandidate> {
    let mut out = Vec::new();
    let mut seen_exes = HashSet::new();

    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let mut root_key = HKEY::default();
        if unsafe { RegOpenKeyExW(hive, APP_PATHS_SUBKEY, 0, KEY_READ, &mut root_key) }
            != ERROR_SUCCESS
        {
            continue;
        }
        let root_guard = SearchRegKeyGuard(root_key);
        let mut index = 0u32;
        loop {
            let mut name_buf = [0u16; 256];
            let mut name_len = name_buf.len() as u32;
            let err = unsafe {
                RegEnumKeyExW(
                    root_guard.0,
                    index,
                    PWSTR(name_buf.as_mut_ptr()),
                    &mut name_len,
                    None,
                    PWSTR::null(),
                    None,
                    None,
                )
            };
            if err == ERROR_NO_MORE_ITEMS {
                break;
            }
            index += 1;
            if err != ERROR_SUCCESS || name_len == 0 {
                continue;
            }
            let subkey_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            let mut wide_name: Vec<u16> = subkey_name.encode_utf16().collect();
            wide_name.push(0);
            let mut subkey = HKEY::default();
            if unsafe {
                RegOpenKeyExW(
                    root_guard.0,
                    PCWSTR(wide_name.as_ptr()),
                    0,
                    KEY_READ,
                    &mut subkey,
                )
            } != ERROR_SUCCESS
            {
                continue;
            }
            let sub_guard = SearchRegKeyGuard(subkey);
            let Some(raw_exe) = read_registry_default_string(sub_guard.0) else {
                continue;
            };
            let clean_exe = strip_windows_verbatim_prefix(&raw_exe);
            if clean_exe.starts_with(r"\\")
                || clean_exe.contains("..")
                || !clean_exe.to_ascii_lowercase().ends_with(".exe")
                || !is_valid_launch_target(&clean_exe)
                || is_noise_executable_target(&clean_exe, None)
                || should_skip_app_path_exe(&clean_exe)
                || !Path::new(&clean_exe).is_file()
            {
                continue;
            }
            let raw_stem = Path::new(&subkey_name)
                .file_stem()
                .and_then(|s| s.to_str())
                .or_else(|| Path::new(&clean_exe).file_stem().and_then(|s| s.to_str()))
                .unwrap_or("App")
                .replace(['_', '-'], " ");
            let display_name = raw_stem.trim().to_string();
            if display_name.is_empty() || is_noise_shortcut_name(&display_name) {
                continue;
            }
            let exe_key = clean_exe.to_ascii_lowercase();
            if pre_indexed_exes.contains(&exe_key) || !seen_exes.insert(exe_key) {
                continue;
            }
            out.push(AppIndexCandidate {
                name: display_name,
                launch_path: clean_exe,
                args: None,
                icon_base64: None,
                source: "appPaths",
                dedup_target_hint: None,
            });
        }
    }
    out
}

fn read_pwstr_and_free(pwstr: PWSTR) -> Option<String> {
    if pwstr.is_null() {
        return None;
    }
    let text = unsafe { pwstr.to_string().ok() }
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    unsafe { CoTaskMemFree(Some(pwstr.0.cast())) };
    text
}

fn read_shell_item2_string_prop(item2: &IShellItem2, key: &PROPERTYKEY) -> Option<String> {
    let pv = unsafe { item2.GetProperty(key).ok()? };
    BSTR::try_from(&pv)
        .ok()
        .map(|b| b.to_string().trim().to_string())
        .filter(|s| !s.is_empty())
}

fn collect_apps_folder_candidates() -> Vec<AppIndexCandidate> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let Ok(folder) = (unsafe {
        SHGetKnownFolderItem::<_, IShellItem>(
            &FOLDERID_AppsFolder,
            KF_FLAG_DEFAULT,
            HANDLE::default(),
        )
    }) else {
        return Vec::new();
    };
    let Ok(enum_items) =
        (unsafe { folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) })
    else {
        return Vec::new();
    };

    let mut candidates = Vec::new();
    let mut batch: [Option<IShellItem>; 1] = [None];

    loop {
        let mut fetched = 0u32;
        let hr = unsafe { enum_items.Next(&mut batch, Some(&mut fetched)) };
        let Some(item) = batch[0].take() else {
            break;
        };
        if hr.is_err() || fetched == 0 {
            break;
        }
        let name = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY).ok() }
            .and_then(read_pwstr_and_free)
            .unwrap_or_default();
        if name.is_empty() || is_noise_shortcut_name(&name) {
            continue;
        }
        let item2 = item.cast::<IShellItem2>().ok();
        let aumid = item2
            .as_ref()
            .and_then(|i2| read_shell_item2_string_prop(i2, &PKEY_APP_USER_MODEL_ID))
            .or_else(|| {
                unsafe { item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING).ok() }
                    .and_then(read_pwstr_and_free)
            });
        let Some(aumid_str) = aumid.filter(|s| !s.is_empty()) else {
            continue;
        };
        let target_hint = item2
            .as_ref()
            .and_then(|i2| read_shell_item2_string_prop(i2, &PKEY_LINK_TARGET_PARSING_PATH))
            .map(|p| strip_windows_verbatim_prefix(&p));
        let launch_path = if aumid_str
            .to_ascii_lowercase()
            .starts_with("shell:appsfolder\\")
        {
            aumid_str
        } else {
            format!("shell:AppsFolder\\{aumid_str}")
        };
        candidates.push(AppIndexCandidate {
            name,
            launch_path,
            args: None,
            icon_base64: None,
            source: "appsFolder",
            dedup_target_hint: target_hint,
        });
    }
    candidates
}

/// Indexes installed Windows apps from Start Menu `.lnk`/`.url`, `AppsFolder`, and Registry `App Paths`.
pub fn index_installed_apps_core() -> (Vec<InstalledApp>, HashMap<String, AppIconHint>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let mut lnk_paths = Vec::new();
    let mut url_paths = Vec::new();
    for dir in start_menu_directories() {
        collect_start_menu_shortcuts_recursive(&dir, 0, &mut lnk_paths, &mut url_paths);
    }

    let mut candidates = Vec::new();
    let mut icon_hints: HashMap<String, AppIconHint> = HashMap::new();
    let mut pre_indexed_exes = HashSet::new();

    for lnk in lnk_paths {
        if let Some(parsed) = parse_taskbar_lnk_pin_ex(&lnk, None, false, false) {
            let pin = parsed.pin;
            let icon_loc = parsed.icon_location;
            if is_noise_shortcut_name(&pin.name)
                || !is_valid_launch_target(&pin.launch_path)
                || is_noise_executable_target(&pin.launch_path, pin.args.as_deref())
            {
                continue;
            }
            let key = pin.launch_path.to_ascii_lowercase();
            pre_indexed_exes.insert(key.clone());
            icon_hints.entry(key).or_insert(AppIconHint {
                icon_location: icon_loc,
                lnk_path: Some(lnk),
            });
            candidates.push(AppIndexCandidate {
                name: pin.name,
                launch_path: pin.launch_path,
                args: pin.args,
                icon_base64: None,
                source: "startMenu",
                dedup_target_hint: None,
            });
        }
    }

    for url_path in url_paths {
        let Ok(contents) = fs::read_to_string(&url_path) else {
            continue;
        };
        let Some(parsed) = parse_start_menu_url_shortcut(&contents) else {
            continue;
        };
        let name = url_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .trim()
            .to_string();
        if name.is_empty() || is_noise_shortcut_name(&name) {
            continue;
        }
        let key = parsed.url.to_ascii_lowercase();
        if let Some(icon_f) = parsed.icon_file {
            icon_hints.entry(key).or_insert(AppIconHint {
                icon_location: Some((icon_f, parsed.icon_index)),
                lnk_path: None,
            });
        }
        candidates.push(AppIndexCandidate {
            name,
            launch_path: parsed.url,
            args: None,
            icon_base64: None,
            source: "startMenuUrl",
            dedup_target_hint: None,
        });
    }

    candidates.extend(collect_apps_folder_candidates());
    candidates.extend(collect_registry_app_paths_candidates(&pre_indexed_exes));

    let apps = merge_and_deduplicate_apps(candidates);
    (apps, icon_hints)
}

/// Extracts raw PNG icon bytes for an indexed app (reusing `BoundedIconCache`, zero Base64).
pub fn extract_installed_app_icon_png_core(
    launch_path: &str,
    hint: Option<&AppIconHint>,
    icon_cache: Option<&Mutex<BoundedIconCache>>,
) -> Option<Vec<u8>> {
    let key = launch_path.trim().to_ascii_lowercase();
    if key.is_empty() {
        return None;
    }
    if let Some(cache) = icon_cache {
        if let Ok(mut guard) = cache.lock() {
            if let Some(cached) = guard.get_png_bytes(&key) {
                return cached.clone();
            }
        }
    }

    let extracted = if let Some(aumid) = strip_apps_folder_prefix(launch_path) {
        extract_apps_folder_icon_png(aumid)
    } else if let Some(h) = hint {
        h.icon_location
            .as_ref()
            .and_then(|(p, idx)| extract_icon_from_location_png_bytes(p, *idx))
            .or_else(|| {
                h.lnk_path
                    .as_deref()
                    .and_then(|p| p.to_str())
                    .and_then(extract_shell_icon_png_bytes)
            })
            .or_else(|| extract_shell_icon_png_bytes(launch_path))
    } else {
        extract_shell_icon_png_bytes(launch_path)
    };

    if let Some(cache) = icon_cache {
        if let Ok(mut guard) = cache.lock() {
            guard.insert_png_bytes(key, extracted.clone());
        }
    }
    extracted
}

fn extract_apps_folder_icon_png(aumid: &str) -> Option<Vec<u8>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let parsing = format!("shell:AppsFolder\\{aumid}");
    let wide = crate::os::wic::to_wide_null(&parsing);
    let item: IShellItem = unsafe {
        windows::Win32::UI::Shell::SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None)
    }
    .ok()?;
    let wic = crate::os::wic::create_wic_factory();
    extract_shell_item_image_png_bytes(&item, 48, wic.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_app(name: &str, path: &str) -> InstalledApp {
        InstalledApp {
            id: String::new(),
            name: name.into(),
            launch_path: path.into(),
            args: None,
            icon_base64: None,
            source: "startMenu".into(),
        }
    }

    #[test]
    fn noise_filters_allow_revo_uninstaller_and_block_uninstaller_stubs() {
        assert!(!is_noise_shortcut_name("Revo Uninstaller"));
        assert!(!is_noise_executable_target(r"C:\Apps\RevoUnin.exe", None));
        assert!(is_noise_shortcut_name("Uninstall Foo"));
        assert!(is_noise_executable_target(r"C:\Apps\unins000.exe", None));
    }

    #[test]
    fn fuzzy_search_ranks_prefix_and_bilingual_aliases_and_groups_az() {
        let apps = vec![
            sample_app("1Password", r"C:\1Password.exe"),
            sample_app("Calculator", r"shell:AppsFolder\Calc"),
            sample_app("Visual Studio Code", r"C:\Code.exe"),
        ];
        let stats = vec![AppLaunchStat {
            app_key: r"c:\code.exe".into(),
            launch_count: 10,
            last_launched_ms: now_epoch_ms(),
        }];
        let res = fuzzy_search_apps(&apps, "kalkulator", &stats, 10);
        assert_eq!(res, vec![1]);

        let groups = group_apps_az(&apps);
        assert_eq!(groups[0].0, 'C');
        assert_eq!(groups[1].0, 'V');
        assert_eq!(groups[2].0, '#');
    }
}
