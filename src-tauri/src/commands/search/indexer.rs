use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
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

use crate::commands::system::{
    expand_windows_env_vars, extract_icon_from_location_png_bytes, extract_shell_icon_png_bytes,
    extract_shell_item_image_png_bytes, is_safe_launcher_uri, parse_taskbar_lnk_pin_ex,
    strip_apps_folder_prefix, strip_windows_verbatim_prefix, update_installed_apps_allowlist,
    wide_buf_to_string, AppsSharedState, BoundedIconCache,
};
use crate::models::InstalledApp;
use crate::os::wic;

pub use super::filtering::{
    expand_bilingual_query_terms, filter_installed_apps_by_query, is_app_index_stale,
    is_noise_executable_target, is_noise_shortcut_name, is_valid_launch_target,
    merge_and_deduplicate_apps, parse_start_menu_url_shortcut, prepare_icon_batch_requests,
    score_app_query, should_skip_app_path_exe, AppIndexCandidate, ParsedUrlShortcut,
};

pub const INSTALLED_APPS_UPDATED_EVENT: &str = "installed-apps-updated";
pub const MAX_ICON_BATCH_SIZE: usize = 32;
const MAX_START_MENU_DEPTH: usize = 6;
const APP_INDEX_TTL: Duration = Duration::from_secs(5 * 60);
const APP_PATHS_SUBKEY: PCWSTR = w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\App Paths");

const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};

const PKEY_LINK_TARGET_PARSING_PATH: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afbf25),
    pid: 2,
};

#[derive(Debug, Clone)]
struct AppIconHint {
    icon_location: Option<(String, i32)>,
    lnk_path: Option<PathBuf>,
}

#[derive(Default)]
pub struct SearchAppsState {
    apps: Mutex<Vec<InstalledApp>>,
    icon_hints: Mutex<HashMap<String, AppIconHint>>,
    loaded: AtomicBool,
    refreshing: AtomicBool,
    last_indexed_at: Mutex<Option<Instant>>,
    scan_lock: tokio::sync::Mutex<()>,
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

fn format_app_path_display_name(subkey_name: &str, exe_path: &str) -> String {
    let raw_stem = Path::new(subkey_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .or_else(|| Path::new(exe_path).file_stem().and_then(|s| s.to_str()))
        .unwrap_or("App")
        .trim();
    let cleaned = raw_stem.replace(['_', '-'], " ");
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        String::from("App")
    } else {
        trimmed.to_string()
    }
}

fn collect_registry_app_paths_candidates(
    pre_indexed_exes: &HashSet<String>,
) -> Vec<AppIndexCandidate> {
    let mut out = Vec::new();
    let mut seen_exes = HashSet::new();

    for hive in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        let mut root_key = HKEY::default();
        let open_err = unsafe { RegOpenKeyExW(hive, APP_PATHS_SUBKEY, 0, KEY_READ, &mut root_key) };
        if open_err != ERROR_SUCCESS {
            continue;
        }
        let root_guard = SearchRegKeyGuard(root_key);

        let mut index = 0u32;
        loop {
            let mut name_buf = [0u16; 256];
            let mut name_len = name_buf.len() as u32;
            let enum_err = unsafe {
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
            if enum_err == ERROR_NO_MORE_ITEMS {
                break;
            }
            index += 1;
            if enum_err != ERROR_SUCCESS || name_len == 0 {
                continue;
            }

            let subkey_name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            let mut wide_name: Vec<u16> = subkey_name.encode_utf16().collect();
            wide_name.push(0);
            let mut subkey = HKEY::default();
            let sub_err = unsafe {
                RegOpenKeyExW(
                    root_guard.0,
                    PCWSTR(wide_name.as_ptr()),
                    0,
                    KEY_READ,
                    &mut subkey,
                )
            };
            if sub_err != ERROR_SUCCESS {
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
            {
                continue;
            }
            if !Path::new(&clean_exe).is_file() {
                continue;
            }
            let display_name = format_app_path_display_name(&subkey_name, &clean_exe);
            if is_noise_shortcut_name(&display_name) {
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

/// Enumerates UWP, MSIX, and inbox Windows 11 apps from `FOLDERID_AppsFolder` without blocking startup on COM failures.
fn collect_apps_folder_candidates(
    icon_cache: Option<&Mutex<BoundedIconCache>>,
    max_icon_extracts: Option<usize>,
) -> Vec<AppIndexCandidate> {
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

    let skip_all_icons = max_icon_extracts == Some(0);
    let wic_factory = if skip_all_icons {
        None
    } else {
        wic::create_wic_factory()
    };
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

        let icon_base64 = if skip_all_icons {
            None
        } else {
            let cache_key = launch_path.to_ascii_lowercase();
            let cached_icon = icon_cache.and_then(|cache| {
                cache
                    .lock()
                    .ok()
                    .and_then(|mut g| g.get_data_uri(&cache_key))
                    .flatten()
            });

            cached_icon.or_else(|| {
                if max_icon_extracts.is_some_and(|limit| extracted_count >= limit) {
                    return None;
                }
                extracted_count += 1;
                let extracted = extract_shell_item_image_png_bytes(&item, 48, wic_factory.as_ref());
                let uri = extracted.as_deref().map(wic::png_bytes_to_data_uri);
                if let Some(cache) = icon_cache {
                    if let Ok(mut guard) = cache.lock() {
                        guard.insert_png_bytes(cache_key, extracted);
                    }
                }
                uri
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

fn collect_installed_apps() -> (Vec<InstalledApp>, HashMap<String, AppIconHint>) {
    let started = Instant::now();
    let mut lnk_paths = Vec::new();
    let mut url_paths = Vec::new();
    for dir in start_menu_directories() {
        if dir.is_dir() {
            collect_start_menu_shortcuts_recursive(&dir, 0, &mut lnk_paths, &mut url_paths);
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
    url_paths.sort_by(|a, b| {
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

    let mut candidates = Vec::new();
    let mut icon_hints: HashMap<String, AppIconHint> = HashMap::new();
    let mut lnk_count = 0usize;
    for lnk in lnk_paths {
        let stem = lnk.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if is_noise_shortcut_name(stem) {
            continue;
        }
        let Some(parsed) = parse_taskbar_lnk_pin_ex(&lnk, None, false) else {
            continue;
        };
        if is_noise_executable_target(&parsed.pin.launch_path, parsed.pin.args.as_deref()) {
            continue;
        }
        let hint_key = parsed.pin.launch_path.trim().to_ascii_lowercase();
        icon_hints.entry(hint_key).or_insert_with(|| AppIconHint {
            icon_location: parsed.icon_location,
            lnk_path: Some(lnk),
        });
        lnk_count += 1;
        candidates.push(AppIndexCandidate {
            name: parsed.pin.name,
            launch_path: parsed.pin.launch_path,
            args: parsed.pin.args,
            icon_base64: None,
            source: "startMenu",
            dedup_target_hint: None,
        });
    }

    let mut url_count = 0usize;
    for url_file in url_paths {
        let stem = url_file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if is_noise_shortcut_name(stem) {
            continue;
        }
        let Ok(contents) = fs::read_to_string(&url_file) else {
            continue;
        };
        let Some(parsed) = parse_start_menu_url_shortcut(&contents) else {
            continue;
        };
        if let Some(icon_file) = parsed.icon_file {
            icon_hints
                .entry(parsed.url.trim().to_ascii_lowercase())
                .or_insert(AppIconHint {
                    icon_location: Some((icon_file, parsed.icon_index)),
                    lnk_path: None,
                });
        }
        url_count += 1;
        candidates.push(AppIndexCandidate {
            name: stem.trim().to_string(),
            launch_path: parsed.url,
            args: None,
            icon_base64: None,
            source: "startMenuUrl",
            dedup_target_hint: None,
        });
    }

    let apps_folder = collect_apps_folder_candidates(None, Some(0));
    let apps_folder_count = apps_folder.len();
    candidates.extend(apps_folder);

    let mut indexed_exes = HashSet::new();
    for c in &candidates {
        if strip_apps_folder_prefix(&c.launch_path).is_none()
            && !is_safe_launcher_uri(&c.launch_path)
        {
            indexed_exes.insert(c.launch_path.trim().to_ascii_lowercase());
        }
        if let Some(hint) = c.dedup_target_hint.as_deref() {
            indexed_exes.insert(hint.trim().to_ascii_lowercase());
        }
    }
    let app_paths = collect_registry_app_paths_candidates(&indexed_exes);
    let app_paths_count = app_paths.len();
    candidates.extend(app_paths);

    let merged = merge_and_deduplicate_apps(candidates);
    tracing::info!(
        target: "limzshell::search",
        "Indexed {} apps (lazy icons) in {}ms (lnk={}, url={}, apps_folder={}, app_paths={})",
        merged.len(),
        started.elapsed().as_millis(),
        lnk_count,
        url_count,
        apps_folder_count,
        app_paths_count
    );
    (merged, icon_hints)
}

fn store_indexed_apps(
    app: &AppHandle,
    apps: Vec<InstalledApp>,
    icon_hints: HashMap<String, AppIconHint>,
) {
    update_installed_apps_allowlist(app, &apps);
    if let Some(state) = app.try_state::<SearchAppsState>() {
        if let Ok(mut guard) = state.apps.lock() {
            *guard = apps;
        }
        if let Ok(mut hints_guard) = state.icon_hints.lock() {
            *hints_guard = icon_hints;
        }
        if let Ok(mut ts_guard) = state.last_indexed_at.lock() {
            *ts_guard = Some(Instant::now());
        }
        state.loaded.store(true, Ordering::Release);
    }
}

fn spawn_background_apps_refresh(app: AppHandle) {
    let Some(state) = app.try_state::<SearchAppsState>() else {
        return;
    };
    if state.refreshing.swap(true, Ordering::AcqRel) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let state_opt = app.try_state::<SearchAppsState>();
        let _scan_guard = match state_opt.as_ref() {
            Some(state) => Some(state.scan_lock.lock().await),
            None => None,
        };
        if let Ok((apps, hints)) = tokio::task::spawn_blocking(collect_installed_apps).await {
            store_indexed_apps(&app, apps.clone(), hints);
            let _ = app.emit_to("bottom-dock", INSTALLED_APPS_UPDATED_EVENT, &apps);
        }
        if let Some(state) = state_opt.as_ref() {
            state.refreshing.store(false, Ordering::Release);
        }
    });
}

/// Pre-warms the Start Menu, `.url`, AppsFolder, and Registry App Paths index asynchronously after startup.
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
        if let Ok((apps, hints)) = tokio::task::spawn_blocking(collect_installed_apps).await {
            store_indexed_apps(&app_handle, apps, hints);
        }
    });
}

/// Returns cached installed apps metadata (`iconBase64: None`) immediately and refreshes asynchronously when stale.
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
                let stale = state
                    .last_indexed_at
                    .lock()
                    .ok()
                    .map(|ts| is_app_index_stale(*ts, Instant::now(), APP_INDEX_TTL))
                    .unwrap_or(true);
                let cached = state.apps.lock().ok().map(|guard| guard.clone());
                if let Some(list) = cached {
                    if stale {
                        spawn_background_apps_refresh(app.clone());
                    }
                    return Ok(list);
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

    let (apps, hints) = tokio::task::spawn_blocking(collect_installed_apps)
        .await
        .map_err(|e| format!("Failed to index Start Menu apps: {e}"))?;

    store_indexed_apps(&app, apps.clone(), hints);

    Ok(apps)
}

/// Lazily resolves PNG data URI icons for up to `MAX_ICON_BATCH_SIZE` allowlisted app paths/AUMIDs.
#[tauri::command]
pub async fn get_app_icons_batch(
    app: AppHandle,
    paths: Vec<String>,
) -> Result<HashMap<String, String>, String> {
    let requested = prepare_icon_batch_requests(&paths, MAX_ICON_BATCH_SIZE);
    if requested.is_empty() {
        return Ok(HashMap::new());
    }

    tokio::task::spawn_blocking(move || {
        let Some(apps_state) = app.try_state::<AppsSharedState>() else {
            return HashMap::new();
        };
        let search_state = app.try_state::<SearchAppsState>();
        let mut results = HashMap::with_capacity(requested.len());

        for req_path in requested {
            let authorized_path = apps_state
                .launch_allowlist
                .lock()
                .ok()
                .and_then(|guard| guard.authorize_icon_path(&req_path));
            let Some(canonical_path) = authorized_path else {
                continue;
            };

            let cache_key = canonical_path.to_ascii_lowercase();
            let cached_hit = apps_state
                .icon_cache
                .lock()
                .ok()
                .and_then(|mut guard| guard.get_data_uri(&cache_key));
            if let Some(cached_opt) = cached_hit {
                if let Some(uri) = cached_opt {
                    results.insert(req_path, uri);
                }
                continue;
            }

            let req_lower = req_path.to_ascii_lowercase();
            let hint = search_state.as_ref().and_then(|state| {
                state.icon_hints.lock().ok().and_then(|guard| {
                    guard
                        .get(&cache_key)
                        .or_else(|| guard.get(&req_lower))
                        .cloned()
                })
            });

            let extracted = hint
                .as_ref()
                .and_then(|h| {
                    h.icon_location
                        .as_ref()
                        .and_then(|(loc, idx)| extract_icon_from_location_png_bytes(loc, *idx))
                        .or_else(|| {
                            h.lnk_path
                                .as_deref()
                                .and_then(|p| p.to_str())
                                .and_then(extract_shell_icon_png_bytes)
                        })
                })
                .or_else(|| {
                    if is_safe_launcher_uri(&canonical_path) {
                        None
                    } else {
                        extract_shell_icon_png_bytes(&canonical_path)
                    }
                });
            let uri = extracted.as_deref().map(wic::png_bytes_to_data_uri);

            if let Ok(mut guard) = apps_state.icon_cache.lock() {
                guard.insert_png_bytes(cache_key, extracted);
            }
            if let Some(uri) = uri {
                results.insert(req_path, uri);
            }
        }

        results
    })
    .await
    .map_err(|e| format!("Failed to resolve batch app icons: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_filter_accepts_revo_and_dell_support_while_filtering_real_uninstallers() {
        assert!(!is_noise_shortcut_name("Revo Uninstaller"));
        assert!(!is_noise_shortcut_name("Dell SupportAssist"));
        assert!(!is_noise_shortcut_name("Visual Studio Code"));
        assert!(!is_noise_shortcut_name("Helper Tool"));
        assert!(!is_noise_shortcut_name("Windows Terminal"));

        assert!(is_noise_shortcut_name("Uninstall Visual Studio Code"));
        assert!(is_noise_shortcut_name("Uninstall MyApp"));
        assert!(is_noise_shortcut_name("Remove MyApp"));
        assert!(is_noise_shortcut_name("Hapus Aplikasi"));
        assert!(is_noise_shortcut_name("Repair Tool"));
        assert!(is_noise_shortcut_name("Git Release Notes"));
        assert!(is_noise_shortcut_name("Python 3.12 Manuals (64-bit)"));
        assert!(is_noise_shortcut_name("LimzShell"));
        assert!(is_noise_shortcut_name("App Help"));

        assert!(!is_noise_executable_target(
            r"C:\Program Files\VS Revo Group\Revo Uninstaller\RevoUnin.exe",
            None
        ));
        assert!(!is_noise_executable_target(
            r"C:\Program Files\Dell\SupportAssistAgent\SupportAssist.exe",
            None
        ));
        assert!(is_noise_executable_target(
            r"C:\Apps\Demo\unins000.exe",
            None
        ));
        assert!(is_noise_executable_target(r"C:\Apps\Demo\uninst.exe", None));
        assert!(is_noise_executable_target(
            r"C:\Apps\Demo\uninstall.exe",
            None
        ));
        assert!(is_noise_executable_target(
            r"C:\Windows\System32\msiexec.exe",
            Some("/x {12345678-1234-1234-1234-1234567890AB}")
        ));
    }

    #[test]
    fn start_menu_url_parser_and_app_paths_filter_enforce_safe_targets() {
        let steam = parse_start_menu_url_shortcut(
            "[InternetShortcut]\r\nURL=steam://rungameid/730\r\nIconFile=C:\\Games\\cs2.ico\r\nIconIndex=0\r\n",
        )
        .unwrap();
        assert_eq!(steam.url, "steam://rungameid/730");
        assert_eq!(steam.icon_file.as_deref(), Some("C:\\Games\\cs2.ico"));
        assert_eq!(steam.icon_index, 0);

        let epic = parse_start_menu_url_shortcut(
            "[InternetShortcut]\nURL=com.epicgames.launcher://apps/fn?action=launch&silent=true\n",
        )
        .unwrap();
        assert_eq!(
            epic.url,
            "com.epicgames.launcher://apps/fn?action=launch&silent=true"
        );

        assert!(
            parse_start_menu_url_shortcut("[InternetShortcut]\nURL=https://evil.example\n")
                .is_none()
        );
        assert!(
            parse_start_menu_url_shortcut("[InternetShortcut]\nURL=file:///C:/cmd.exe\n").is_none()
        );
        assert!(parse_start_menu_url_shortcut(
            "[InternetShortcut]\nURL=steam://rungameid/1;calc\n"
        )
        .is_none());

        assert!(should_skip_app_path_exe(r"C:\Windows\System32\cmd.exe"));
        assert!(should_skip_app_path_exe(r"C:\Windows\System32\msiexec.exe"));
        assert!(should_skip_app_path_exe(r"C:\Apps\limzshell.exe"));
        assert!(!should_skip_app_path_exe(
            r"C:\Program Files\Notepad++\notepad++.exe"
        ));
    }

    #[test]
    fn app_index_ttl_detects_staleness() {
        let now = Instant::now();
        assert!(is_app_index_stale(None, now, APP_INDEX_TTL));
        assert!(!is_app_index_stale(
            Some(now),
            now + Duration::from_secs(60),
            APP_INDEX_TTL
        ));
        assert!(is_app_index_stale(
            Some(now),
            now + APP_INDEX_TTL + Duration::from_secs(1),
            APP_INDEX_TTL
        ));
    }

    #[test]
    fn valid_launch_target_accepts_exe_uwp_and_launcher_uri_and_skips_docs_or_msiexec() {
        assert!(is_valid_launch_target("C:\\Program Files\\Code\\Code.exe"));
        assert!(is_valid_launch_target(
            "shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"
        ));
        assert!(is_valid_launch_target("steam://rungameid/730"));
        assert!(!is_valid_launch_target("https://evil.example"));
        assert!(!is_valid_launch_target("C:\\Games\\cs2.url"));
        assert!(!is_valid_launch_target(
            "C:\\Windows\\System32\\msiexec.exe"
        ));
        assert!(!is_valid_launch_target("C:\\Docs\\readme.html"));
        assert!(!is_valid_launch_target("C:\\Docs\\manual.pdf"));
    }

    #[test]
    fn merge_and_deduplicate_apps_dedups_lnk_vs_apps_folder_and_enriches_icon() {
        let candidates = vec![
            AppIndexCandidate {
                name: "Visual Studio Code".into(),
                launch_path:
                    "C:\\Users\\Demo\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe".into(),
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
                dedup_target_hint: Some(
                    "C:\\Users\\Demo\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe".into(),
                ),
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
        assert_eq!(
            merged[1].icon_base64.as_deref(),
            Some("data:image/png;base64,vscode")
        );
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
                launch_path: "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
                    .into(),
                args: None,
                icon_base64: None,
                source: "appsFolder".into(),
            },
            InstalledApp {
                id: "app-2".into(),
                name: "Sound Recorder".into(),
                launch_path: "shell:AppsFolder\\Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe!App"
                    .into(),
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

        assert_eq!(
            filter_installed_apps_by_query(&apps, "kalkulator")[0].name,
            "Calculator"
        );
        assert_eq!(
            filter_installed_apps_by_query(&apps, "rekam suara")[0].name,
            "Sound Recorder"
        );
        assert_eq!(
            filter_installed_apps_by_query(&apps, "berkas")[0].name,
            "File Explorer"
        );
        assert!(expand_bilingual_query_terms("pengaturan")
            .iter()
            .any(|t| t == "settings"));
    }

    #[test]
    fn apps_folder_com_enumeration_succeeds_and_produces_valid_entries() {
        let entries = collect_apps_folder_candidates(None, Some(8));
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

    #[test]
    fn prepare_icon_batch_requests_deduplicates_case_insensitively_and_clamps_to_max() {
        let mut raw = vec![
            String::from("   "),
            String::from("C:\\Apps\\Alpha.exe"),
            String::from("c:\\apps\\alpha.exe"),
            String::from("  C:\\Apps\\Beta.exe  "),
        ];
        for idx in 0..40 {
            raw.push(format!("C:\\Apps\\App{idx}.exe"));
        }

        let batch = prepare_icon_batch_requests(&raw, MAX_ICON_BATCH_SIZE);
        assert_eq!(batch.len(), MAX_ICON_BATCH_SIZE);
        assert_eq!(batch[0], "C:\\Apps\\Alpha.exe");
        assert_eq!(batch[1], "C:\\Apps\\Beta.exe");
        assert_eq!(batch[2], "C:\\Apps\\App0.exe");
    }
}
