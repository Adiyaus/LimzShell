use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2,
    SHGetKnownFolderItem, KF_FLAG_DEFAULT, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
};
use windows::core::{BSTR, GUID, Interface, PWSTR};

use crate::commands::stash::copy_unicode_text_to_clipboard;
use crate::commands::system::{
    activate_window_hwnd, collect_running_apps_ordered, extract_shell_item_image_base64,
    launch_app, parse_taskbar_lnk_pin, strip_apps_folder_prefix, update_installed_apps_allowlist,
    AppsSharedState,
};
use crate::models::{InstalledApp, RunningApp, StartPomodoroEvent, SystemCommandResult};
use crate::os::{fullscreen, hooks, taskbar, wic, window_pos};

pub const START_POMODORO_EVENT: &str = "start-pomodoro";
const MAX_START_MENU_DEPTH: usize = 6;
const ICON_CACHE_LIMIT: usize = 512;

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
    &["rekam suara", "perekam suara", "sound recorder", "voice recorder"],
    &["berkas", "penjelajah berkas", "file explorer"],
];

#[derive(Default)]
pub struct SearchAppsState {
    apps: Mutex<Vec<InstalledApp>>,
    loaded: AtomicBool,
    scan_lock: tokio::sync::Mutex<()>,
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
        ".bat", ".cmd", ".ps1", ".psm1", ".psd1", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh",
        ".hta", ".scr", ".pif", ".reg", ".com", ".cpl", ".msp", ".lnk",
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

#[derive(Debug, Clone)]
pub struct AppIndexCandidate {
    pub name: String,
    pub launch_path: String,
    pub args: Option<String>,
    pub icon_base64: Option<String>,
    pub source: &'static str,
    pub dedup_target_hint: Option<String>,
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

#[derive(Default)]
struct PreIndexedIconKeys {
    names: HashSet<String>,
    targets: HashSet<String>,
    exes: HashSet<String>,
}

impl PreIndexedIconKeys {
    fn from_candidates(candidates: &[AppIndexCandidate]) -> Self {
        let mut keys = Self::default();
        for c in candidates {
            if c.icon_base64.is_none() {
                continue;
            }
            keys.names.insert(c.name.trim().to_ascii_lowercase());
            let args_norm = c.args.as_deref().unwrap_or("").trim().to_ascii_lowercase();
            let launch_norm = c.launch_path.trim().to_ascii_lowercase();
            keys.targets.insert(format!("{launch_norm}::{args_norm}"));
            if args_norm.is_empty() && strip_apps_folder_prefix(&launch_norm).is_none() {
                keys.exes.insert(launch_norm);
            }
        }
        keys
    }

    fn has_icon_for(&self, name: &str, launch_path: &str, target_hint: Option<&str>) -> bool {
        if self.names.contains(&name.trim().to_ascii_lowercase()) {
            return true;
        }
        let target_key = format!("{}::", launch_path.trim().to_ascii_lowercase());
        if self.targets.contains(&target_key) {
            return true;
        }
        if let Some(hint) = target_hint {
            if self.exes.contains(&hint.trim().to_ascii_lowercase()) {
                return true;
            }
        }
        false
    }
}

/// Enumerates UWP, MSIX, and inbox Windows 11 apps from `FOLDERID_AppsFolder` without blocking startup on COM failures.
fn collect_apps_folder_candidates(
    icon_cache: Option<&Mutex<HashMap<String, Option<String>>>>,
    pre_indexed_with_icon: Option<&PreIndexedIconKeys>,
    max_icon_extracts: Option<usize>,
) -> Vec<AppIndexCandidate> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    let Ok(folder) = (unsafe {
        SHGetKnownFolderItem::<_, IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, HANDLE::default())
    }) else {
        return Vec::new();
    };
    let Ok(enum_items) =
        (unsafe { folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) })
    else {
        return Vec::new();
    };

    let wic_factory = wic::create_wic_factory();
    let mut extracted_count = 0usize;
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

        let Some(name) = (unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY).ok() })
            .and_then(read_pwstr_and_free)
        else {
            continue;
        };
        if is_noise_shortcut_name(&name) {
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

        let Some(aumid) = aumid else {
            continue;
        };
        let aumid = strip_apps_folder_prefix(&aumid)
            .map(str::to_string)
            .unwrap_or(aumid);
        if aumid.is_empty() {
            continue;
        }

        let target_hint = item2
            .as_ref()
            .and_then(|i2| read_shell_item2_string_prop(i2, &PKEY_LINK_TARGET_PARSING_PATH));
        if let Some(ref hint) = target_hint {
            if !is_valid_launch_target(hint) {
                continue;
            }
        }

        let launch_path = format!("shell:AppsFolder\\{aumid}");
        if !is_valid_launch_target(&launch_path) {
            continue;
        }

        let already_has_icon = pre_indexed_with_icon
            .is_some_and(|keys| keys.has_icon_for(&name, &launch_path, target_hint.as_deref()));

        let icon_base64 = if already_has_icon {
            None
        } else {
            let cache_key = launch_path.to_ascii_lowercase();
            let cached_icon = icon_cache.and_then(|cache| {
                cache
                    .lock()
                    .ok()
                    .and_then(|g| g.get(&cache_key).cloned())
                    .flatten()
            });

            cached_icon.or_else(|| {
                if max_icon_extracts.is_some_and(|limit| extracted_count >= limit) {
                    return None;
                }
                extracted_count += 1;
                let extracted =
                    extract_shell_item_image_base64(&item, 48, wic_factory.as_ref());
                if let Some(cache) = icon_cache {
                    if let Ok(mut guard) = cache.lock() {
                        if guard.len() >= ICON_CACHE_LIMIT {
                            guard.clear();
                        }
                        guard.insert(cache_key, extracted.clone());
                    }
                }
                extracted
            })
        };

        candidates.push(AppIndexCandidate {
            name,
            launch_path,
            args: None,
            icon_base64,
            source: "appsFolder",
            dedup_target_hint: target_hint,
        });
    }

    candidates
}

/// Merges and deduplicates `.lnk` and `AppsFolder` app candidates by normalized name, target+args, AUMID, and exe path.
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
        let args_norm = cand.args.as_deref().unwrap_or("").trim().to_ascii_lowercase();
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
        if let Some(aumid) = aumid_key {
            seen_aumids.insert(aumid, idx);
        }
        if let Some(exe) = exe_no_args_key {
            seen_exes_no_args.insert(exe, idx);
        }

        results.push(InstalledApp {
            id: String::new(),
            name: trimmed_name.to_string(),
            launch_path: trimmed_launch.to_string(),
            args: cand.args,
            icon_base64: cand.icon_base64,
            source: cand.source.to_string(),
        });
    }

    results.sort_by(|a, b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    for (i, app) in results.iter_mut().enumerate() {
        app.id = format!("app-{i}");
    }
    results
}

/// Expands a search query with bidirectional Indonesian <-> English Windows app aliases.
pub fn expand_bilingual_query_terms(raw_query: &str) -> Vec<String> {
    let q = raw_query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }

    let mut terms = vec![q.clone()];
    for group in BILINGUAL_ALIAS_GROUPS {
        let matched = group.iter().any(|alias| {
            *alias == q
                || (q.len() >= 3 && alias.starts_with(&q))
                || (alias.len() >= 3 && q.contains(alias))
        });
        if matched {
            for alias in *group {
                let s = (*alias).to_string();
                if !terms.contains(&s) {
                    terms.push(s);
                }
            }
        }
    }
    terms
}

/// Scores an indexed application against `query` using direct matching plus bilingual ID <-> EN aliases.
pub fn score_app_query(query: &str, app_name: &str, launch_path: &str) -> u32 {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return 1;
    }

    let name_lower = app_name.trim().to_ascii_lowercase();
    let path_tail = Path::new(launch_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let score_term = |term: &str, is_alias: bool| -> u32 {
        let base = if name_lower == term {
            100
        } else if name_lower.starts_with(term) {
            88
        } else if name_lower
            .split(|c: char| c.is_whitespace() || c == '-' || c == '_' || c == '.')
            .any(|w| w.starts_with(term))
        {
            76
        } else if name_lower.contains(term) {
            64
        } else if !path_tail.is_empty() && path_tail.starts_with(term) {
            52
        } else if !path_tail.is_empty() && path_tail.contains(term) {
            42
        } else {
            0
        };
        if is_alias && base > 0 {
            (base * 9) / 10
        } else {
            base
        }
    };

    let mut best = 0u32;
    for (idx, term) in expand_bilingual_query_terms(&q).into_iter().enumerate() {
        best = best.max(score_term(&term, idx > 0));
    }
    best
}

pub fn filter_installed_apps_by_query<'a>(
    apps: &'a [InstalledApp],
    query: &str,
) -> Vec<&'a InstalledApp> {
    let mut scored: Vec<(u32, &'a InstalledApp)> = apps
        .iter()
        .filter_map(|app| {
            let s = score_app_query(query, &app.name, &app.launch_path);
            (s > 0).then_some((s, app))
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.1.name.to_ascii_lowercase().cmp(&b.1.name.to_ascii_lowercase()))
    });
    scored.into_iter().map(|(_, app)| app).collect()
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

    let mut candidates = Vec::new();
    for lnk in lnk_paths {
        let stem = lnk.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if is_noise_shortcut_name(stem) {
            continue;
        }
        let Some(parsed) = parse_taskbar_lnk_pin(&lnk, icon_cache) else {
            continue;
        };
        candidates.push(AppIndexCandidate {
            name: parsed.name,
            launch_path: parsed.launch_path,
            args: parsed.args,
            icon_base64: parsed.icon_base64,
            source: "startMenu",
            dedup_target_hint: None,
        });
    }

    let pre_indexed = PreIndexedIconKeys::from_candidates(&candidates);
    candidates.extend(collect_apps_folder_candidates(
        icon_cache,
        Some(&pre_indexed),
        None,
    ));
    merge_and_deduplicate_apps(candidates)
}

/// Pre-warms the Start Menu + AppsFolder app index asynchronously shortly after startup.
pub fn start_installed_apps_prewarm(app: &AppHandle) {
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(320)).await;
        let state_opt = app_handle.try_state::<SearchAppsState>();
        let _scan_guard = match state_opt.as_ref() {
            Some(state) => Some(state.scan_lock.lock().await),
            None => None,
        };
        if let Some(state) = state_opt.as_ref() {
            if state.loaded.load(Ordering::Acquire) {
                return;
            }
        }
        let scan_app = app_handle.clone();
        if let Ok(apps) = tokio::task::spawn_blocking(move || collect_installed_apps(&scan_app)).await
        {
            update_installed_apps_allowlist(&app_handle, &apps);
            if let Some(state) = state_opt.as_ref() {
                if let Ok(mut guard) = state.apps.lock() {
                    *guard = apps;
                }
                state.loaded.store(true, Ordering::Release);
            }
        }
    });
}

/// Returns cached installed Start Menu + AppsFolder applications (single-flight with startup prewarm).
#[tauri::command]
pub async fn get_installed_apps(
    app: AppHandle,
    force_refresh: Option<bool>,
) -> Result<Vec<InstalledApp>, String> {
    let refresh = force_refresh.unwrap_or(false);
    let state_opt = app.try_state::<SearchAppsState>();
    if !refresh {
        if let Some(state) = state_opt.as_ref() {
            if state.loaded.load(Ordering::Acquire) {
                if let Ok(guard) = state.apps.lock() {
                    return Ok(guard.clone());
                }
            }
        }
    }

    let _scan_guard = match state_opt.as_ref() {
        Some(state) => Some(state.scan_lock.lock().await),
        None => None,
    };

    if !refresh {
        if let Some(state) = state_opt.as_ref() {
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

    update_installed_apps_allowlist(&app, &apps);
    if let Some(state) = state_opt.as_ref() {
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

#[tauri::command]
pub fn hide_window_switcher(app: AppHandle, from_blur: Option<bool>) -> Result<(), String> {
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

    #[test]
    fn merge_and_deduplicate_apps_dedups_lnk_vs_apps_folder_and_enriches_icon() {
        let candidates = vec![
            AppIndexCandidate {
                name: "Visual Studio Code".into(),
                launch_path: "C:\\Users\\Demo\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe".into(),
                args: None,
                icon_base64: None,
                source: "startMenu",
                dedup_target_hint: None,
            },
            AppIndexCandidate {
                name: "Windows Terminal".into(),
                launch_path: "shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into(),
                args: None,
                icon_base64: Some("data:image/png;base64,wt".into()),
                source: "startMenu",
                dedup_target_hint: None,
            },
            // Duplicate by exe target hint + missing icon enrichment
            AppIndexCandidate {
                name: "VS Code".into(),
                launch_path: "shell:AppsFolder\\Microsoft.VisualStudioCode".into(),
                args: None,
                icon_base64: Some("data:image/png;base64,vscode".into()),
                source: "appsFolder",
                dedup_target_hint: Some("C:\\Users\\Demo\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe".into()),
            },
            // Duplicate by AUMID
            AppIndexCandidate {
                name: "Terminal".into(),
                launch_path: "shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into(),
                args: None,
                icon_base64: None,
                source: "appsFolder",
                dedup_target_hint: None,
            },
            // Distinct UWP inbox app
            AppIndexCandidate {
                name: "Camera".into(),
                launch_path: "shell:AppsFolder\\Microsoft.WindowsCamera_8wekyb3d8bbwe!App".into(),
                args: None,
                icon_base64: Some("data:image/png;base64,cam".into()),
                source: "appsFolder",
                dedup_target_hint: None,
            },
        ];

        let merged = merge_and_deduplicate_apps(candidates);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].name, "Camera");
        assert_eq!(merged[0].source, "appsFolder");
        assert_eq!(merged[1].name, "Visual Studio Code");
        assert_eq!(merged[1].icon_base64.as_deref(), Some("data:image/png;base64,vscode"));
        assert_eq!(merged[2].name, "Windows Terminal");
    }

    #[test]
    fn bilingual_search_aliases_resolve_indonesian_and_english_queries() {
        let apps = vec![
            InstalledApp {
                id: "app-0".into(),
                name: "Camera".into(),
                launch_path: "shell:AppsFolder\\Microsoft.WindowsCamera_8wekyb3d8bbwe!App".into(),
                args: None,
                icon_base64: None,
                source: "appsFolder".into(),
            },
            InstalledApp {
                id: "app-1".into(),
                name: "Calculator".into(),
                launch_path: "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(),
                args: None,
                icon_base64: None,
                source: "appsFolder".into(),
            },
            InstalledApp {
                id: "app-2".into(),
                name: "Sound Recorder".into(),
                launch_path: "shell:AppsFolder\\Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe!App".into(),
                args: None,
                icon_base64: None,
                source: "appsFolder".into(),
            },
            InstalledApp {
                id: "app-3".into(),
                name: "File Explorer".into(),
                launch_path: "C:\\Windows\\explorer.exe".into(),
                args: None,
                icon_base64: None,
                source: "startMenu".into(),
            },
            InstalledApp {
                id: "app-4".into(),
                name: "Kamera".into(),
                launch_path: "shell:AppsFolder\\Localized.Kamera!App".into(),
                args: None,
                icon_base64: None,
                source: "appsFolder".into(),
            },
        ];

        let cam_hits = filter_installed_apps_by_query(&apps, "kamera");
        assert!(cam_hits.iter().any(|a| a.name == "Camera"));
        assert_eq!(cam_hits[0].name, "Kamera");

        let partial_cam_hits = filter_installed_apps_by_query(&apps, "kam");
        assert!(partial_cam_hits.iter().any(|a| a.name == "Camera"));

        let rev_hits = filter_installed_apps_by_query(&apps, "camera");
        assert!(rev_hits.iter().any(|a| a.name == "Kamera"));

        assert_eq!(filter_installed_apps_by_query(&apps, "kalkulator")[0].name, "Calculator");
        assert_eq!(filter_installed_apps_by_query(&apps, "rekam suara")[0].name, "Sound Recorder");
        assert_eq!(filter_installed_apps_by_query(&apps, "berkas")[0].name, "File Explorer");
        assert!(expand_bilingual_query_terms("pengaturan").iter().any(|t| t == "settings"));
    }

    #[test]
    fn apps_folder_com_enumeration_succeeds_and_produces_valid_entries() {
        let entries = collect_apps_folder_candidates(None, None, Some(8));
        let mut icons_found = 0usize;
        for entry in &entries {
            assert!(!entry.name.trim().is_empty());
            assert!(
                entry.launch_path.starts_with("shell:AppsFolder\\"),
                "unexpected launch path: {}",
                entry.launch_path
            );
            if let Some(icon) = &entry.icon_base64 {
                assert!(icon.starts_with("data:image/png;base64,"));
                icons_found += 1;
            }
        }
        // On a Windows desktop session, AppsFolder exposes inbox/UWP apps (e.g. Settings/Calculator).
        assert!(
            !entries.is_empty(),
            "FOLDERID_AppsFolder enumeration should return Windows apps on Windows 11"
        );
        assert!(
            icons_found > 0,
            "IShellItemImageFactory::GetImage should extract PNG icons for AppsFolder items"
        );
    }
}