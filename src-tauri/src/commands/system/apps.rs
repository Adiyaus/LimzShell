use std::collections::HashSet;
use std::env;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use tauri::{AppHandle, Manager};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::{
    ApplicationActivationManager, IApplicationActivationManager, ShellExecuteW, AO_NONE,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::models::WindowsPinnedApp;
use crate::os::wic::to_wide_null;

use super::allowlist::save_validated_pins_to_disk;
pub use super::allowlist::{
    init_launch_allowlist, is_safe_launcher_uri, normalize_launch_args, strip_apps_folder_prefix,
    AuthorizedLaunchEntry, LaunchAllowlist,
};
pub use super::icon_cache::{BoundedIconCache, ICON_CACHE_CAPACITY};
use super::stats::{collect_running_apps, trigger_apps_refresh};
pub(crate) use super::win32_icons::get_or_extract_icon;
use super::win32_icons::parse_taskbar_lnk_pin;
use super::AppsSharedState;

pub fn normalize_app_key(process_or_path: &str) -> String {
    let base = Path::new(process_or_path.trim())
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(process_or_path.trim());
    let lower = base.to_ascii_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
}

pub fn clean_shortcut_display_name(raw_stem: &str) -> String {
    let trimmed = raw_stem.trim();
    let cleaned = trimmed
        .strip_suffix(" - Shortcut")
        .or_else(|| trimmed.strip_suffix(" - shortcut"))
        .unwrap_or(trimmed)
        .trim();
    if cleaned.is_empty() {
        String::from("App")
    } else {
        cleaned.to_string()
    }
}

pub fn resolve_pin_target_and_key(
    target_path: &str,
    aumid: Option<&str>,
    lnk_stem: &str,
) -> Option<(String, String)> {
    let trimmed_target = target_path.trim();
    if !trimmed_target.is_empty() {
        let app_key = normalize_app_key(trimmed_target);
        if app_key.is_empty() || app_key == "limzshell" {
            return None;
        }
        return Some((trimmed_target.to_string(), app_key));
    }

    let trimmed_aumid = aumid.map(str::trim).filter(|s| !s.is_empty())?;
    let launch_path = format!("shell:AppsFolder\\{trimmed_aumid}");

    let app_key = if let Some((pkg, app_id)) = trimmed_aumid.split_once('!') {
        let clean_app_id = app_id.trim();
        if !clean_app_id.is_empty()
            && !clean_app_id.eq_ignore_ascii_case("App")
            && !clean_app_id.eq_ignore_ascii_case("Application")
            && !clean_app_id.contains('.')
        {
            normalize_app_key(clean_app_id)
        } else {
            let pkg_base = pkg.split('_').next().unwrap_or(pkg);
            let pkg_tail = pkg_base.rsplit('.').next().unwrap_or(pkg_base);
            normalize_app_key(pkg_tail)
        }
    } else {
        normalize_app_key(lnk_stem)
    };

    if app_key.is_empty() || app_key == "limzshell" {
        return None;
    }

    Some((launch_path, app_key))
}

/// Deduplicates Windows pins while strictly preserving caller's ordered array.
pub fn deduplicate_windows_pins_preserving_order(
    pins: Vec<WindowsPinnedApp>,
) -> Vec<WindowsPinnedApp> {
    let mut seen_keys = HashSet::new();
    let mut result = Vec::with_capacity(pins.len());
    for mut pin in pins {
        let key = pin.app_key.trim().to_ascii_lowercase();
        if key.is_empty() || !seen_keys.insert(key.clone()) {
            continue;
        }
        if pin.id.trim().is_empty() {
            pin.id = format!("winpin-{key}");
        }
        result.push(pin);
    }
    result
}

fn collect_windows_taskbar_pins(app: &AppHandle) -> Vec<WindowsPinnedApp> {
    let Some(appdata) = env::var_os("APPDATA") else {
        return Vec::new();
    };
    let taskbar_dir = PathBuf::from(appdata)
        .join("Microsoft")
        .join("Internet Explorer")
        .join("Quick Launch")
        .join("User Pinned")
        .join("TaskBar");

    let Ok(entries) = fs::read_dir(&taskbar_dir) else {
        return Vec::new();
    };

    let mut lnk_paths: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
        })
        .collect();

    lnk_paths.sort_by(|a, b| {
        a.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .cmp(
                &b.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase(),
            )
    });

    let apps_state = app.try_state::<AppsSharedState>();
    let icon_cache = apps_state.as_ref().map(|s| &s.icon_cache);

    let parsed: Vec<WindowsPinnedApp> = lnk_paths
        .iter()
        .filter_map(|lnk| {
            let mut pin = parse_taskbar_lnk_pin(lnk, icon_cache)?;
            pin.id = format!("winpin-{}", pin.app_key);
            Some(pin)
        })
        .collect();

    let deduped = deduplicate_windows_pins_preserving_order(parsed);
    if let Some(state) = apps_state {
        if let Ok(mut guard) = state.launch_allowlist.lock() {
            guard.replace_taskbar_pins(&deduped);
        }
    }
    deduped
}

/// Reads pinned `.lnk` shortcuts from the Windows 11 Taskbar `User Pinned\TaskBar` folder.
#[tauri::command]
pub async fn get_windows_taskbar_pins(app: AppHandle) -> Result<Vec<WindowsPinnedApp>, String> {
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || collect_windows_taskbar_pins(&app_clone))
        .await
        .map_err(|e| format!("Failed to read Windows taskbar pins: {e}"))
}

/// Resolves and caches an icon PNG data URI for a pinned executable path or name.
#[tauri::command]
pub async fn get_app_icon(app: AppHandle, path: String) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || {
        let state = app.try_state::<AppsSharedState>();
        let cache = state.as_ref().map(|s| &s.icon_cache);
        get_or_extract_icon(cache, None, Some(&path))
    })
    .await
    .map_err(|e| format!("App icon extraction failed: {e}"))
}

fn shell_execute_open(path: &str, args: Option<&str>) -> Result<(), String> {
    let file_wide = to_wide_null(path);
    let args_wide = args
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(to_wide_null);

    let instance = unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(file_wide.as_ptr()),
            args_wide
                .as_ref()
                .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (instance.0 as isize) <= 32 {
        return Err(format!("Failed to launch '{path}'"));
    }
    Ok(())
}

fn activate_uwp_application(aumid: &str, args: Option<&str>) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mgr: IApplicationActivationManager =
            CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_ALL)
                .map_err(|e| format!("CoCreateInstance(ApplicationActivationManager): {e}"))?;
        let aumid_wide = to_wide_null(aumid);
        let args_wide = args
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(to_wide_null);
        mgr.ActivateApplication(
            PCWSTR(aumid_wide.as_ptr()),
            args_wide
                .as_ref()
                .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr())),
            AO_NONE,
        )
        .map(|_| ())
        .map_err(|e| format!("ActivateApplication('{aumid}'): {e}"))
    }
}

/// Validates and registers user-pinned dock apps into the backend launch allowlist.
#[tauri::command]
pub async fn sync_pinned_apps_allowlist(
    app: AppHandle,
    pins: Vec<WindowsPinnedApp>,
) -> Result<usize, String> {
    let needs_index_hydration = {
        let state = app
            .try_state::<AppsSharedState>()
            .ok_or_else(|| String::from("Apps state is not initialized"))?;
        let guard = state
            .launch_allowlist
            .lock()
            .map_err(|_| String::from("Apps allowlist lock poisoned"))?;
        guard.needs_index_hydration()
    };

    if needs_index_hydration {
        let _ = crate::commands::search::get_installed_apps(app.clone(), Some(false)).await;
        let app_clone = app.clone();
        let _ = tokio::task::spawn_blocking(move || collect_windows_taskbar_pins(&app_clone)).await;
    }

    let state = app
        .try_state::<AppsSharedState>()
        .ok_or_else(|| String::from("Apps state is not initialized"))?;
    let validated = {
        let mut guard = state
            .launch_allowlist
            .lock()
            .map_err(|_| String::from("Apps allowlist lock poisoned"))?;
        guard.sync_validated_pins(&pins)
    };
    let path = state
        .validated_pins_path
        .lock()
        .ok()
        .and_then(|p| p.clone());
    save_validated_pins_to_disk(path.as_ref(), &validated);
    Ok(validated.len())
}

/// Launches an allowlisted application, executable, or `shell:AppsFolder\<AUMID>` UWP/MSIX app cleanly.
#[tauri::command]
pub async fn launch_app(app: AppHandle, path: String, args: Option<String>) -> Result<(), String> {
    let trimmed = path.trim().to_string();
    if trimmed.is_empty() {
        return Err(String::from("Launch path is empty"));
    }

    let try_authorize = || -> Result<AuthorizedLaunchEntry, String> {
        let state = app
            .try_state::<AppsSharedState>()
            .ok_or_else(|| String::from("Apps state is not initialized"))?;
        let guard = state
            .launch_allowlist
            .lock()
            .map_err(|_| String::from("Apps allowlist lock poisoned"))?;
        guard.authorize(&trimmed, args.as_deref())
    };

    let authorized = match try_authorize() {
        Ok(entry) => entry,
        Err(first_err) => {
            // Hydrate Start Menu / AppsFolder, Taskbar pins, and Running Apps on early startup calls before rejecting.
            let _ = crate::commands::search::get_installed_apps(app.clone(), Some(false)).await;
            let app_clone = app.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let _ = collect_windows_taskbar_pins(&app_clone);
                let _ = collect_running_apps(Some(&app_clone));
            })
            .await;

            match try_authorize() {
                Ok(entry) => entry,
                Err(_) => {
                    tracing::warn!(target: "limzshell::apps", path = %trimmed, "launch_app rejected by allowlist: {first_err}");
                    return Err(first_err);
                }
            }
        }
    };

    let launch_target = authorized.launch_path.clone();
    tokio::task::spawn_blocking(move || {
        let args_ref = authorized
            .args
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if let Some(aumid) = strip_apps_folder_prefix(&authorized.launch_path) {
            if activate_uwp_application(aumid, args_ref).is_ok() {
                return Ok(());
            }
        }
        shell_execute_open(&authorized.launch_path, args_ref)
    })
    .await
    .map_err(|e| format!("Launch task failed: {e}"))?
    .map_err(|err| {
        tracing::warn!(target: "limzshell::apps", path = %launch_target, "launch_app failed: {err}");
        err
    })?;

    trigger_apps_refresh(&app);
    Ok(())
}

/// Opens Windows Task Manager safely via `ShellExecuteW` with `cmd /C start` UAC-safe fallback.
#[tauri::command]
pub async fn open_task_manager() -> Result<(), String> {
    tokio::task::spawn_blocking(|| {
        let instance = unsafe {
            ShellExecuteW(
                HWND::default(),
                w!("open"),
                w!("taskmgr.exe"),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (instance.0 as isize) > 32 {
            return Ok(());
        }

        Command::new("cmd")
            .args(["/C", "start", "", "taskmgr.exe"])
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open Task Manager: {e}"))
    })
    .await
    .map_err(|e| format!("Task Manager launch failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_app_key_extracts_lowercase_stem() {
        assert_eq!(normalize_app_key("C:\\Windows\\explorer.EXE"), "explorer");
        assert_eq!(normalize_app_key("wt.exe"), "wt");
        assert_eq!(normalize_app_key("Spotify"), "spotify");
    }

    #[test]
    fn clean_shortcut_display_name_strips_shortcut_suffix() {
        assert_eq!(
            clean_shortcut_display_name("Visual Studio Code - Shortcut"),
            "Visual Studio Code"
        );
        assert_eq!(
            clean_shortcut_display_name("Google Chrome"),
            "Google Chrome"
        );
        assert_eq!(clean_shortcut_display_name("  "), "App");
    }

    #[test]
    fn resolve_pin_target_and_key_handles_exe_uwp_aumid_and_skips_self() {
        assert_eq!(
            resolve_pin_target_and_key(
                "C:\\Program Files\\Mozilla Firefox\\firefox.exe",
                None,
                "Firefox"
            ),
            Some((
                String::from("C:\\Program Files\\Mozilla Firefox\\firefox.exe"),
                String::from("firefox")
            ))
        );
        assert_eq!(
            resolve_pin_target_and_key(
                "",
                Some("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"),
                "Terminal"
            ),
            Some((
                String::from("shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"),
                String::from("windowsterminal")
            ))
        );
        assert_eq!(
            resolve_pin_target_and_key("C:\\Apps\\limzshell.exe", None, "LimzShell"),
            None
        );
    }

    #[test]
    fn deduplicate_windows_pins_preserves_custom_non_alphabetical_order() {
        let custom_order = vec![
            WindowsPinnedApp {
                id: "pin-zed".into(),
                app_key: "zed".into(),
                name: "Zed".into(),
                launch_path: "C:\\Zed.exe".into(),
                args: None,
                icon_base64: None,
            },
            WindowsPinnedApp {
                id: "pin-calc".into(),
                app_key: "windowscalculator".into(),
                name: "Calculator".into(),
                launch_path: "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
                    .into(),
                args: None,
                icon_base64: None,
            },
            WindowsPinnedApp {
                id: "pin-zed-dup".into(),
                app_key: "ZED".into(),
                name: "Zed Duplicate".into(),
                launch_path: "C:\\Zed.exe".into(),
                args: None,
                icon_base64: None,
            },
            WindowsPinnedApp {
                id: "pin-alpha".into(),
                app_key: "alpha".into(),
                name: "Alpha".into(),
                launch_path: "C:\\Alpha.exe".into(),
                args: None,
                icon_base64: None,
            },
        ];

        let preserved = deduplicate_windows_pins_preserving_order(custom_order);
        let keys: Vec<&str> = preserved.iter().map(|p| p.app_key.as_str()).collect();
        assert_eq!(keys, vec!["zed", "windowscalculator", "alpha"]);
    }
}
