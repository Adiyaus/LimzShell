use std::collections::HashSet;
use std::env;
use std::fs;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use windows::core::{w, Interface, BSTR, GUID, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP, HGDIOBJ};
use windows::Win32::Graphics::Imaging::IWICImagingFactory;
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_ALL, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};
use windows::Win32::UI::Shell::{
    ApplicationActivationManager, ExtractIconExW, IApplicationActivationManager, IShellItem,
    IShellItemImageFactory, IShellLinkW, SHCreateItemFromParsingName, SHGetFileInfoW,
    ShellExecuteW, ShellLink, AO_NONE, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SIIGBF_ICONONLY,
    SIIGBF_RESIZETOFIT, SLGP_RAWPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, DestroyIcon, DispatchMessageW, EnumChildWindows,
    EnumWindows, GetClassLongPtrW, GetClassNameW, GetForegroundWindow, GetMessageW, GetWindow,
    GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    IsIconic, IsWindow, IsWindowVisible, KillTimer, PostMessageW, PostThreadMessageW,
    SendMessageTimeoutW, SetForegroundWindow, SetTimer, ShowWindow, TranslateMessage, ASFW_ANY,
    CHILDID_SELF, EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY, EVENT_OBJECT_NAMECHANGE,
    EVENT_SYSTEM_FOREGROUND, GCLP_HICON, GCLP_HICONSM, GWL_EXSTYLE, GW_OWNER, HICON, ICON_BIG,
    ICON_SMALL, ICON_SMALL2, MSG, OBJID_WINDOW, SMTO_ABORTIFHUNG, SW_MINIMIZE, SW_RESTORE, SW_SHOW,
    SW_SHOWNORMAL, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WM_CLOSE, WM_GETICON,
    WM_QUIT, WM_TIMER, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

use crate::events::{ShellEvent, ShellEventSink};
use crate::models::{RunningApp, WindowsPinnedApp};
use crate::os::wic::{
    hbitmap_to_png_bytes_with_factory, hicon_to_png_bytes, png_bytes_to_data_uri, to_wide_null,
};
use crate::services::customization::{APP_CONFIG_FALLBACK_DIR, APP_CONFIG_IDENTIFIER_DIR};
use crate::services::icon_cache::BoundedIconCache;
use crate::services::stats::normalize_app_key;

pub const DOCK_PINNED_APPS_FILENAME: &str = "dock-pinned-apps.json";

const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};

const WM_APP_APPS_DIRTY: u32 = WM_APP + 50;
const TIMER_APPS_DEBOUNCE_ID: usize = 1;
const APPS_DEBOUNCE_MS: u32 = 120;

static APPS_WATCHER_TID: AtomicU32 = AtomicU32::new(0);
static APPS_WATCHER_RUNNING: AtomicBool = AtomicBool::new(false);

struct HandleGuard(HANDLE);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

struct OwnedIconGuard(HICON);
impl Drop for OwnedIconGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DestroyIcon(self.0);
            }
        }
    }
}

struct OwnedBitmapGuard(HBITMAP);
impl Drop for OwnedBitmapGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.0 .0));
            }
        }
    }
}

pub fn wide_buf_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

pub fn expand_windows_env_vars(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.contains('%') {
        return trimmed.to_string();
    }
    let wide_in = to_wide_null(trimmed);
    let mut out_buf = [0u16; 1024];
    let written =
        unsafe { ExpandEnvironmentStringsW(PCWSTR(wide_in.as_ptr()), Some(&mut out_buf)) };
    if written == 0 || written as usize > out_buf.len() {
        return trimmed.to_string();
    }
    wide_buf_to_string(&out_buf)
}

pub fn strip_windows_verbatim_prefix(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(unc) = trimmed.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(rest) = trimmed.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn strip_apps_folder_prefix(path: &str) -> Option<&str> {
    let trimmed = path.trim();
    const PREFIX: &str = "shell:appsfolder\\";
    if trimmed.len() <= PREFIX.len() {
        return None;
    }
    if trimmed
        .get(..PREFIX.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(PREFIX))
    {
        let aumid = trimmed[PREFIX.len()..].trim();
        if !aumid.is_empty() {
            return Some(aumid);
        }
    }
    None
}

pub fn resolve_executable_on_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return None;
    }
    let direct = Path::new(trimmed);
    if direct.is_file() {
        return Some(direct.to_path_buf());
    }

    if let Some(path_env) = env::var_os("PATH") {
        for dir in env::split_paths(&path_env) {
            let candidate = dir.join(trimmed);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    if let Ok(local_app) = env::var("LOCALAPPDATA") {
        let wa = Path::new(&local_app)
            .join("Microsoft")
            .join("WindowsApps")
            .join(trimmed);
        if wa.is_file() {
            return Some(wa);
        }
    }
    if let Ok(win_dir) = env::var("SystemRoot") {
        let root_candidate = Path::new(&win_dir).join(trimmed);
        if root_candidate.is_file() {
            return Some(root_candidate);
        }
        let sys32_candidate = Path::new(&win_dir).join("System32").join(trimmed);
        if sys32_candidate.is_file() {
            return Some(sys32_candidate);
        }
    }
    None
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

pub fn default_pinned_apps() -> Vec<WindowsPinnedApp> {
    vec![
        WindowsPinnedApp {
            id: String::from("pin-explorer"),
            app_key: String::from("explorer"),
            name: String::from("File Explorer"),
            launch_path: String::from("explorer.exe"),
            args: None,
            icon_base64: None,
        },
        WindowsPinnedApp {
            id: String::from("pin-powershell"),
            app_key: String::from("powershell"),
            name: String::from("PowerShell"),
            launch_path: String::from("powershell.exe"),
            args: None,
            icon_base64: None,
        },
        WindowsPinnedApp {
            id: String::from("pin-notepad"),
            app_key: String::from("notepad"),
            name: String::from("Notepad"),
            launch_path: String::from("notepad.exe"),
            args: None,
            icon_base64: None,
        },
    ]
}

pub fn resolve_pinned_apps_path() -> Option<PathBuf> {
    let appdata = env::var_os("APPDATA")?;
    let primary = PathBuf::from(&appdata)
        .join(APP_CONFIG_IDENTIFIER_DIR)
        .join(DOCK_PINNED_APPS_FILENAME);
    if primary.exists() {
        return Some(primary);
    }
    let fallback = PathBuf::from(appdata)
        .join(APP_CONFIG_FALLBACK_DIR)
        .join(DOCK_PINNED_APPS_FILENAME);
    if fallback.exists() {
        return Some(fallback);
    }
    Some(primary)
}

pub fn load_pinned_apps_from_disk(path: &Path) -> Option<Vec<WindowsPinnedApp>> {
    let raw = fs::read_to_string(path).ok()?;
    let parsed = serde_json::from_str::<Vec<WindowsPinnedApp>>(&raw).ok()?;
    Some(deduplicate_windows_pins_preserving_order(parsed))
}

pub fn save_pinned_apps_to_disk(path: &Path, pins: &[WindowsPinnedApp]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create pinned apps directory: {e}"))?;
    }
    let compact: Vec<WindowsPinnedApp> = pins
        .iter()
        .map(|p| WindowsPinnedApp {
            id: p.id.clone(),
            app_key: p.app_key.clone(),
            name: p.name.clone(),
            launch_path: p.launch_path.clone(),
            args: p.args.clone(),
            icon_base64: None,
        })
        .collect();
    let json = serde_json::to_string_pretty(&compact)
        .map_err(|e| format!("failed to serialize pinned apps: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json.as_bytes()).map_err(|e| format!("failed to write temp pins: {e}"))?;
    if fs::rename(&tmp, path).is_err() {
        fs::write(path, json.as_bytes()).map_err(|e| format!("failed to write pins: {e}"))?;
        let _ = fs::remove_file(&tmp);
    }
    Ok(())
}

pub fn pin_app_to_list(pins: &mut Vec<WindowsPinnedApp>, app: WindowsPinnedApp) -> bool {
    let key = app.app_key.trim().to_ascii_lowercase();
    if key.is_empty() || pins.iter().any(|p| p.app_key.eq_ignore_ascii_case(&key)) {
        return false;
    }
    pins.push(app);
    true
}

pub fn unpin_app_from_list(pins: &mut Vec<WindowsPinnedApp>, app_key: &str) -> bool {
    let before = pins.len();
    pins.retain(|p| !p.app_key.eq_ignore_ascii_case(app_key.trim()));
    pins.len() != before
}

/// Moves a pinned app from `from_idx` to `to_idx` while preserving exact order of all other items.
pub fn reorder_pinned_app_in_list(
    pins: &mut Vec<WindowsPinnedApp>,
    from_idx: usize,
    to_idx: usize,
) -> bool {
    if from_idx == to_idx || from_idx >= pins.len() || to_idx >= pins.len() {
        return false;
    }
    let item = pins.remove(from_idx);
    pins.insert(to_idx, item);
    true
}

pub fn extract_shell_item_image_png_bytes(
    item: &IShellItem,
    max_dim: u32,
    wic_factory: Option<&IWICImagingFactory>,
) -> Option<Vec<u8>> {
    let factory: IShellItemImageFactory = item.cast().ok()?;
    let size = windows::Win32::Foundation::SIZE {
        cx: max_dim as i32,
        cy: max_dim as i32,
    };
    let hbm = unsafe {
        factory
            .GetImage(size, SIIGBF_ICONONLY | SIIGBF_RESIZETOFIT)
            .or_else(|_| factory.GetImage(size, SIIGBF_RESIZETOFIT))
            .ok()?
    };
    let _bmp_guard = OwnedBitmapGuard(hbm);
    hbitmap_to_png_bytes_with_factory(wic_factory, hbm, max_dim)
}

fn extract_apps_folder_icon_png_bytes(aumid: &str) -> Option<Vec<u8>> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let parsing_path = format!("shell:AppsFolder\\{aumid}");
    let wide = to_wide_null(&parsing_path);
    let item: IShellItem =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()? };
    extract_shell_item_image_png_bytes(&item, 48, None)
}

pub fn extract_shell_icon_png_bytes(path: &str) -> Option<Vec<u8>> {
    if let Some(aumid) = strip_apps_folder_prefix(path) {
        return extract_apps_folder_icon_png_bytes(aumid);
    }
    let resolved = resolve_executable_on_path(path);
    let target = resolved.as_deref().and_then(|p| p.to_str()).unwrap_or(path);
    let wide = to_wide_null(target);
    let mut shfi = SHFILEINFOW::default();
    let ok = unsafe {
        SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if ok == 0 || shfi.hIcon.is_invalid() {
        return None;
    }
    let _icon_guard = OwnedIconGuard(shfi.hIcon);
    hicon_to_png_bytes(shfi.hIcon, 48)
}

pub fn extract_hwnd_borrowed_icon_png_bytes(hwnd: HWND) -> Option<Vec<u8>> {
    for icon_kind in [ICON_BIG, ICON_SMALL2, ICON_SMALL] {
        let mut result: usize = 0;
        let sent = unsafe {
            SendMessageTimeoutW(
                hwnd,
                WM_GETICON,
                WPARAM(icon_kind as usize),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                40,
                Some(&mut result),
            )
        };
        if sent.0 != 0 && result != 0 {
            let hicon = HICON(result as *mut _);
            if let Some(bytes) = hicon_to_png_bytes(hicon, 48) {
                return Some(bytes);
            }
        }
    }

    for gclp in [GCLP_HICON, GCLP_HICONSM] {
        let raw = unsafe { GetClassLongPtrW(hwnd, gclp) };
        if raw != 0 {
            let hicon = HICON(raw as *mut _);
            if let Some(bytes) = hicon_to_png_bytes(hicon, 48) {
                return Some(bytes);
            }
        }
    }
    None
}

pub fn extract_icon_from_location_png_bytes(icon_path: &str, icon_index: i32) -> Option<Vec<u8>> {
    let expanded = expand_windows_env_vars(icon_path);
    if expanded.is_empty() {
        return None;
    }
    let resolved = resolve_executable_on_path(&expanded);
    let target = resolved
        .as_deref()
        .and_then(|p| p.to_str())
        .unwrap_or(&expanded);
    let wide = to_wide_null(target);
    let mut large_icon = HICON::default();
    let extracted = unsafe {
        ExtractIconExW(
            PCWSTR(wide.as_ptr()),
            icon_index,
            Some(&mut large_icon),
            None,
            1,
        )
    };
    if extracted == 0 || large_icon.is_invalid() {
        return None;
    }
    let _guard = OwnedIconGuard(large_icon);
    hicon_to_png_bytes(large_icon, 48)
}

/// Resolves raw compressed PNG bytes from `BoundedIconCache` or extracts them via Win32 (zero Base64).
pub fn get_or_extract_icon_png_bytes(
    cache_opt: Option<&Mutex<BoundedIconCache>>,
    hwnd: Option<HWND>,
    exe_path: Option<&str>,
) -> Option<Vec<u8>> {
    let cache_key = exe_path
        .filter(|p| !p.trim().is_empty())
        .map(|p| p.to_ascii_lowercase());

    if let (Some(cache), Some(key)) = (cache_opt, cache_key.as_ref()) {
        if let Ok(mut guard) = cache.lock() {
            if let Some(entry) = guard.get_png_bytes(key) {
                return entry.clone();
            }
        }
    }

    let extracted = exe_path
        .and_then(extract_shell_icon_png_bytes)
        .or_else(|| hwnd.and_then(extract_hwnd_borrowed_icon_png_bytes));

    if let (Some(cache), Some(key)) = (cache_opt, cache_key) {
        if let Ok(mut guard) = cache.lock() {
            guard.insert_png_bytes(key, extracted.clone());
        }
    }

    extracted
}

/// Resolves an on-demand PNG data URI for Tauri IPC using the shared raw-PNG `BoundedIconCache`.
pub fn get_or_extract_icon_data_uri(
    cache_opt: Option<&Mutex<BoundedIconCache>>,
    hwnd: Option<HWND>,
    exe_path: Option<&str>,
) -> Option<String> {
    let cache_key = exe_path
        .filter(|p| !p.trim().is_empty())
        .map(|p| p.to_ascii_lowercase());

    if let (Some(cache), Some(key)) = (cache_opt, cache_key.as_ref()) {
        if let Ok(mut guard) = cache.lock() {
            if let Some(Some(uri)) = guard.get_data_uri(key) {
                return Some(uri);
            }
        }
    }

    let extracted = exe_path
        .and_then(extract_shell_icon_png_bytes)
        .or_else(|| hwnd.and_then(extract_hwnd_borrowed_icon_png_bytes));

    let uri = extracted.as_deref().map(png_bytes_to_data_uri);

    if let (Some(cache), Some(key)) = (cache_opt, cache_key) {
        if let Ok(mut guard) = cache.lock() {
            guard.insert_png_bytes(key, extracted);
        }
    }

    uri
}

pub struct ParsedLnkMetadata {
    pub pin: WindowsPinnedApp,
    pub icon_location: Option<(String, i32)>,
}

pub fn parse_taskbar_lnk_pin_ex(
    lnk_path: &Path,
    icon_cache: Option<&Mutex<BoundedIconCache>>,
    extract_icon: bool,
    encode_data_uri: bool,
) -> Option<ParsedLnkMetadata> {
    let lnk_str = lnk_path.to_str()?;
    let stem = lnk_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("App");
    let display_name = clean_shortcut_display_name(stem);

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let shell_link: IShellLinkW =
        unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()? };
    let persist: IPersistFile = shell_link.cast().ok()?;
    let lnk_wide = to_wide_null(lnk_str);
    unsafe {
        persist.Load(PCWSTR(lnk_wide.as_ptr()), STGM_READ).ok()?;
    }

    let mut path_buf = [0u16; 1024];
    let _ =
        unsafe { shell_link.GetPath(&mut path_buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32) };
    let mut target_path = expand_windows_env_vars(&wide_buf_to_string(&path_buf));
    if target_path.is_empty() {
        path_buf.fill(0);
        let _ = unsafe { shell_link.GetPath(&mut path_buf, std::ptr::null_mut(), 0) };
        target_path = expand_windows_env_vars(&wide_buf_to_string(&path_buf));
    }

    let mut args_buf = [0u16; 1024];
    let _ = unsafe { shell_link.GetArguments(&mut args_buf) };
    let args_str = wide_buf_to_string(&args_buf);
    let args = if args_str.is_empty() {
        None
    } else {
        Some(args_str)
    };

    let mut icon_buf = [0u16; 1024];
    let mut icon_index = 0i32;
    let _ = unsafe { shell_link.GetIconLocation(&mut icon_buf, &mut icon_index) };
    let icon_loc = wide_buf_to_string(&icon_buf);

    let aumid: Option<String> = shell_link.cast::<IPropertyStore>().ok().and_then(|store| {
        let pv = unsafe { store.GetValue(&PKEY_APP_USER_MODEL_ID).ok()? };
        BSTR::try_from(&pv)
            .ok()
            .map(|b| b.to_string().trim().to_string())
            .filter(|s| !s.is_empty())
    });

    let (launch_path, app_key) =
        resolve_pin_target_and_key(&target_path, aumid.as_deref(), &display_name)?;

    let icon_location = (!icon_loc.is_empty()).then(|| (icon_loc.clone(), icon_index));

    let icon_base64 = if extract_icon {
        let cache_key = launch_path.to_ascii_lowercase();
        let cached_bytes = icon_cache.and_then(|cache| {
            cache
                .lock()
                .ok()
                .and_then(|mut g| g.get_png_bytes(&cache_key).cloned())
                .flatten()
        });

        let bytes = cached_bytes.or_else(|| {
            let extracted = extract_icon_from_location_png_bytes(&icon_loc, icon_index)
                .or_else(|| extract_shell_icon_png_bytes(lnk_str))
                .or_else(|| {
                    if !target_path.is_empty() {
                        extract_shell_icon_png_bytes(&target_path)
                    } else {
                        extract_shell_icon_png_bytes(&launch_path)
                    }
                });
            if let Some(cache) = icon_cache {
                if let Ok(mut guard) = cache.lock() {
                    guard.insert_png_bytes(cache_key, extracted.clone());
                }
            }
            extracted
        });

        if encode_data_uri {
            bytes.as_deref().map(png_bytes_to_data_uri)
        } else {
            None
        }
    } else {
        None
    };

    Some(ParsedLnkMetadata {
        pin: WindowsPinnedApp {
            id: format!("winpin-{app_key}"),
            app_key,
            name: display_name,
            launch_path,
            args,
            icon_base64,
        },
        icon_location,
    })
}

pub fn collect_windows_taskbar_pins_core(
    icon_cache: Option<&Mutex<BoundedIconCache>>,
    encode_data_uri: bool,
) -> Vec<WindowsPinnedApp> {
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

    // Sort oldest-first by shortcut timestamp to approximate user pin order; break ties by filename.
    lnk_paths.sort_by(|a, b| {
        let ts = |p: &PathBuf| {
            fs::metadata(p)
                .ok()
                .and_then(|m| m.created().or_else(|_| m.modified()).ok())
        };
        let name_key = |p: &PathBuf| {
            p.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_ascii_lowercase()
        };
        match (ts(a), ts(b)) {
            (Some(ta), Some(tb)) if ta != tb => ta.cmp(&tb),
            _ => name_key(a).cmp(&name_key(b)),
        }
    });

    let parsed: Vec<WindowsPinnedApp> = lnk_paths
        .iter()
        .filter_map(|lnk| {
            let mut pin = parse_taskbar_lnk_pin_ex(lnk, icon_cache, true, encode_data_uri)?.pin;
            pin.id = format!("winpin-{}", pin.app_key);
            Some(pin)
        })
        .collect();

    deduplicate_windows_pins_preserving_order(parsed)
}

pub fn should_include_window_flags(
    visible: bool,
    ex_style: i32,
    has_owner: bool,
    cloaked: u32,
    same_pid: bool,
    class_name: &str,
    title: &str,
) -> bool {
    if !visible || same_pid || cloaked != 0 || title.trim().is_empty() {
        return false;
    }
    if matches!(
        class_name,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "Windows.UI.Core.CoreWindow"
            | "DV2ControlHost"
            | "TopLevelWindowForOverflowXamlIsland"
    ) {
        return false;
    }
    let is_tool_window = (ex_style & (WS_EX_TOOLWINDOW.0 as i32)) != 0;
    let is_app_window = (ex_style & (WS_EX_APPWINDOW.0 as i32)) != 0;
    if is_tool_window && !is_app_window {
        return false;
    }
    if has_owner && !is_app_window {
        return false;
    }
    true
}

fn read_window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

pub fn read_window_title(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len as usize) + 1];
    let read_len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if read_len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..read_len as usize])
}

pub fn resolve_process_exe_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? };
    let _guard = HandleGuard(handle);
    let mut buf = vec![0u16; 1024];
    let mut size = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok()
    };
    if !ok || size == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..size as usize]))
}

fn resolve_uwp_child_pid(frame_hwnd: HWND, frame_pid: u32) -> u32 {
    struct SearchState {
        frame_pid: u32,
        found_pid: u32,
    }

    unsafe extern "system" fn enum_child_cb(child: HWND, lparam: LPARAM) -> BOOL {
        let state = &mut *(lparam.0 as *mut SearchState);
        let mut child_pid = 0u32;
        GetWindowThreadProcessId(child, Some(&mut child_pid));
        if child_pid != 0 && child_pid != state.frame_pid {
            state.found_pid = child_pid;
            return BOOL(0);
        }
        BOOL(1)
    }

    let mut state = SearchState {
        frame_pid,
        found_pid: frame_pid,
    };
    unsafe {
        let _ = EnumChildWindows(
            frame_hwnd,
            Some(enum_child_cb),
            LPARAM(&mut state as *mut SearchState as isize),
        );
    }
    state.found_pid
}

/// Enumerates visible top-level windows. When `encode_data_uri` is false (native path), icons are
/// cached as raw PNG bytes inside `icon_cache` and `RunningApp.icon_base64` stays `None`.
pub fn collect_running_apps_core(
    icon_cache: Option<&Mutex<BoundedIconCache>>,
    encode_data_uri: bool,
) -> Vec<RunningApp> {
    struct EnumContext<'a> {
        current_pid: u32,
        foreground: HWND,
        icon_cache: Option<&'a Mutex<BoundedIconCache>>,
        encode_data_uri: bool,
        apps: Vec<RunningApp>,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut EnumContext<'_>);
        let visible = IsWindowVisible(hwnd).as_bool();
        if !visible {
            return BOOL(1);
        }

        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let same_pid = pid == ctx.current_pid;

        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let has_owner = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.0.is_null());

        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            size_of::<u32>() as u32,
        );

        let class_name = read_window_class(hwnd);
        let title = read_window_title(hwnd);

        if !should_include_window_flags(
            visible,
            ex_style,
            has_owner,
            cloaked,
            same_pid,
            &class_name,
            &title,
        ) {
            return BOOL(1);
        }

        let is_minimized = IsIconic(hwnd).as_bool();
        if !is_minimized {
            let mut rect = windows::Win32::Foundation::RECT::default();
            if GetWindowRect(hwnd, &mut rect).is_ok()
                && (rect.right - rect.left <= 0 || rect.bottom - rect.top <= 0)
            {
                return BOOL(1);
            }
        }

        let effective_pid = if class_name == "ApplicationFrameWindow" {
            resolve_uwp_child_pid(hwnd, pid)
        } else {
            pid
        };

        let executable_path =
            resolve_process_exe_path(effective_pid).or_else(|| resolve_process_exe_path(pid));

        let process_name = executable_path
            .as_deref()
            .and_then(|p| Path::new(p).file_name().and_then(|n| n.to_str()))
            .unwrap_or("app")
            .to_string();

        let app_key = normalize_app_key(executable_path.as_deref().unwrap_or(&process_name));
        let icon_base64 = if ctx.encode_data_uri {
            get_or_extract_icon_data_uri(ctx.icon_cache, Some(hwnd), executable_path.as_deref())
        } else {
            let _ = get_or_extract_icon_png_bytes(
                ctx.icon_cache,
                Some(hwnd),
                executable_path.as_deref(),
            );
            None
        };

        ctx.apps.push(RunningApp {
            hwnd: hwnd.0 as isize,
            title,
            process_name,
            executable_path,
            icon_base64,
            is_minimized,
            is_focused: hwnd == ctx.foreground,
            app_key,
        });

        BOOL(1)
    }

    let mut ctx = EnumContext {
        current_pid: std::process::id(),
        foreground: unsafe { GetForegroundWindow() },
        icon_cache,
        encode_data_uri,
        apps: Vec::new(),
    };

    unsafe {
        let _ = EnumWindows(
            Some(enum_proc),
            LPARAM(&mut ctx as *mut EnumContext<'_> as isize),
        );
    }

    ctx.apps
}

pub fn order_windows_mru(
    mut apps: Vec<RunningApp>,
    preferred_fg: Option<isize>,
) -> Vec<RunningApp> {
    if let Some(fg_hwnd) = preferred_fg {
        if let Some(pos) = apps.iter().position(|a| a.hwnd == fg_hwnd) {
            let mut active = apps.remove(pos);
            for item in &mut apps {
                item.is_focused = false;
            }
            active.is_focused = true;
            apps.insert(0, active);
        }
    }
    apps
}

pub fn activate_window_hwnd_core(hwnd: isize) -> Result<(), String> {
    let target = HWND(hwnd as *mut _);
    if !unsafe { IsWindow(target).as_bool() } {
        return Err(String::from("Window no longer exists"));
    }

    unsafe {
        let fg = GetForegroundWindow();
        if IsIconic(target).as_bool() {
            let _ = ShowWindow(target, SW_RESTORE);
        } else {
            let _ = ShowWindow(target, SW_SHOW);
        }
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let fg_tid = if fg.0.is_null() {
            0
        } else {
            GetWindowThreadProcessId(fg, None)
        };
        let cur_tid = GetCurrentThreadId();
        let attached =
            fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, true).as_bool();
        let _ = SetForegroundWindow(target);
        let _ = BringWindowToTop(target);
        if attached {
            let _ = AttachThreadInput(cur_tid, fg_tid, false);
        }
    }
    notify_running_apps_changed();
    Ok(())
}

pub fn minimize_window_hwnd_core(hwnd: isize) -> Result<(), String> {
    let target = HWND(hwnd as *mut _);
    if !unsafe { IsWindow(target).as_bool() } {
        return Err(String::from("Window no longer exists"));
    }
    unsafe {
        let _ = ShowWindow(target, SW_MINIMIZE);
    }
    notify_running_apps_changed();
    Ok(())
}

pub fn focus_or_toggle_window_core(hwnd: isize) -> Result<(), String> {
    let target = HWND(hwnd as *mut _);
    if !unsafe { IsWindow(target).as_bool() } {
        return Err(String::from("Window no longer exists"));
    }
    unsafe {
        let fg = GetForegroundWindow();
        if fg == target && !IsIconic(target).as_bool() {
            let _ = ShowWindow(target, SW_MINIMIZE);
            notify_running_apps_changed();
            return Ok(());
        }
    }
    activate_window_hwnd_core(hwnd)
}

pub fn close_window_hwnd_core(hwnd: isize) -> Result<(), String> {
    let target = HWND(hwnd as *mut _);
    if !unsafe { IsWindow(target).as_bool() } {
        return Err(String::from("Window no longer exists"));
    }
    unsafe {
        PostMessageW(target, WM_CLOSE, WPARAM(0), LPARAM(0))
            .map_err(|e| format!("Failed to send WM_CLOSE: {e}"))?;
    }
    notify_running_apps_changed();
    Ok(())
}

pub fn shell_execute_open(path: &str, args: Option<&str>) -> Result<(), String> {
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

pub fn activate_uwp_application(aumid: &str, args: Option<&str>) -> Result<(), String> {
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

pub fn launch_app_target_blocking(launch_path: &str, args: Option<&str>) -> Result<(), String> {
    let trimmed = launch_path.trim();
    if trimmed.is_empty() {
        return Err(String::from("Launch path is empty"));
    }
    let args_ref = args.map(str::trim).filter(|s| !s.is_empty());
    if let Some(aumid) = strip_apps_folder_prefix(trimmed) {
        if activate_uwp_application(aumid, args_ref).is_ok() {
            notify_running_apps_changed();
            return Ok(());
        }
    }
    let res = shell_execute_open(trimmed, args_ref);
    if res.is_ok() {
        notify_running_apps_changed();
    }
    res
}

unsafe extern "system" fn apps_win_event_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 || hwnd.0.is_null() {
        return;
    }
    let tid = APPS_WATCHER_TID.load(Ordering::Acquire);
    if tid != 0 {
        let _ = PostThreadMessageW(tid, WM_APP_APPS_DIRTY, WPARAM(0), LPARAM(0));
    }
}

pub fn notify_running_apps_changed() {
    let tid = APPS_WATCHER_TID.load(Ordering::Acquire);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_APP_APPS_DIRTY, WPARAM(0), LPARAM(0));
        }
    }
}

/// Starts an event-driven WinEvent watcher (`CREATE`/`DESTROY`/`NAMECHANGE`/`FOREGROUND`, 120ms debounce)
/// emitting `ShellEvent::DockAppsUpdated` with zero idle polling.
pub fn start_running_apps_watcher(
    icon_cache: Arc<Mutex<BoundedIconCache>>,
    sink: Arc<dyn ShellEventSink>,
    encode_data_uri: bool,
) {
    if APPS_WATCHER_RUNNING.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-apps-watch"))
        .spawn(move || unsafe {
            let tid = GetCurrentThreadId();
            APPS_WATCHER_TID.store(tid, Ordering::Release);

            let fg_hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(apps_win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            let create_destroy_hook = SetWinEventHook(
                EVENT_OBJECT_CREATE,
                EVENT_OBJECT_DESTROY,
                None,
                Some(apps_win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            let name_hook = SetWinEventHook(
                EVENT_OBJECT_NAMECHANGE,
                EVENT_OBJECT_NAMECHANGE,
                None,
                Some(apps_win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );

            let mut last_apps = collect_running_apps_core(Some(&icon_cache), encode_data_uri);
            sink.emit(ShellEvent::DockAppsUpdated(last_apps.clone()));

            let mut debounce_timer: usize = 0;
            let mut msg = MSG::default();
            loop {
                let ret = GetMessageW(&mut msg, HWND::default(), 0, 0);
                if ret.0 <= 0 {
                    break;
                }
                if msg.message == WM_APP_APPS_DIRTY {
                    if debounce_timer == 0 {
                        debounce_timer = SetTimer(
                            HWND::default(),
                            TIMER_APPS_DEBOUNCE_ID,
                            APPS_DEBOUNCE_MS,
                            None,
                        );
                    }
                    continue;
                }
                if msg.message == WM_TIMER && debounce_timer != 0 {
                    let _ = KillTimer(HWND::default(), debounce_timer);
                    debounce_timer = 0;
                    let next_apps = collect_running_apps_core(Some(&icon_cache), encode_data_uri);
                    if next_apps != last_apps {
                        last_apps = next_apps.clone();
                        sink.emit(ShellEvent::DockAppsUpdated(next_apps));
                    }
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if debounce_timer != 0 {
                let _ = KillTimer(HWND::default(), debounce_timer);
            }
            if !fg_hook.is_invalid() {
                let _ = UnhookWinEvent(fg_hook);
            }
            if !create_destroy_hook.is_invalid() {
                let _ = UnhookWinEvent(create_destroy_hook);
            }
            if !name_hook.is_invalid() {
                let _ = UnhookWinEvent(name_hook);
            }
            APPS_WATCHER_TID.store(0, Ordering::Release);
            APPS_WATCHER_RUNNING.store(false, Ordering::Release);
        });
}

pub fn stop_running_apps_watcher() {
    let tid = APPS_WATCHER_TID.swap(0, Ordering::AcqRel);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
    APPS_WATCHER_RUNNING.store(false, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn pinned_apps_roundtrip_persistence_and_ordering() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("limzshell_pins_test_{nanos}"));
        let path = dir.join(DOCK_PINNED_APPS_FILENAME);

        let mut pins = default_pinned_apps();
        assert!(pin_app_to_list(
            &mut pins,
            WindowsPinnedApp {
                id: String::from("pin-code"),
                app_key: String::from("code"),
                name: String::from("Visual Studio Code"),
                launch_path: String::from(r"C:\Program Files\Microsoft VS Code\Code.exe"),
                args: None,
                icon_base64: Some(String::from("data:image/png;base64,ignored")),
            }
        ));
        assert!(!pin_app_to_list(
            &mut pins,
            WindowsPinnedApp {
                id: String::from("pin-code-dup"),
                app_key: String::from("CODE"),
                name: String::from("VS Code"),
                launch_path: String::from(r"C:\Program Files\Microsoft VS Code\Code.exe"),
                args: None,
                icon_base64: None,
            }
        ));
        assert!(unpin_app_from_list(&mut pins, "notepad"));

        save_pinned_apps_to_disk(&path, &pins).expect("save pins");
        let loaded = load_pinned_apps_from_disk(&path).expect("load pins");
        let keys: Vec<&str> = loaded.iter().map(|p| p.app_key.as_str()).collect();
        assert_eq!(keys, vec!["explorer", "powershell", "code"]);
        assert!(loaded.iter().all(|p| p.icon_base64.is_none()));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reorder_pinned_app_in_list_moves_left_right_guards_bounds_and_persists_exact_order() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("limzshell_reorder_test_{nanos}"));
        let path = dir.join(DOCK_PINNED_APPS_FILENAME);

        let mut pins = default_pinned_apps(); // ["explorer", "powershell", "notepad"]
        assert!(!reorder_pinned_app_in_list(&mut pins, 1, 1));
        assert!(!reorder_pinned_app_in_list(&mut pins, 3, 0));
        assert!(!reorder_pinned_app_in_list(&mut pins, 0, 3));

        // Move right: index 0 ("explorer") -> index 2
        assert!(reorder_pinned_app_in_list(&mut pins, 0, 2));
        let keys: Vec<&str> = pins.iter().map(|p| p.app_key.as_str()).collect();
        assert_eq!(keys, vec!["powershell", "notepad", "explorer"]);

        // Move left: index 1 ("notepad") -> index 0 (non-alphabetical order)
        assert!(reorder_pinned_app_in_list(&mut pins, 1, 0));
        let keys: Vec<&str> = pins.iter().map(|p| p.app_key.as_str()).collect();
        assert_eq!(keys, vec!["notepad", "powershell", "explorer"]);

        save_pinned_apps_to_disk(&path, &pins).expect("save reordered pins");
        let loaded = load_pinned_apps_from_disk(&path).expect("reload reordered pins");
        let loaded_keys: Vec<&str> = loaded.iter().map(|p| p.app_key.as_str()).collect();
        assert_eq!(loaded_keys, vec!["notepad", "powershell", "explorer"]);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn should_include_window_flags_filters_cloaked_tool_and_shell_windows() {
        assert!(should_include_window_flags(
            true,
            0,
            false,
            0,
            false,
            "Notepad",
            "notes.txt"
        ));
        assert!(!should_include_window_flags(
            true,
            0,
            false,
            1,
            false,
            "ApplicationFrameWindow",
            "Settings"
        ));
        assert!(!should_include_window_flags(
            true,
            WS_EX_TOOLWINDOW.0 as i32,
            false,
            0,
            false,
            "Popup",
            "Helper"
        ));
        assert!(!should_include_window_flags(
            true,
            0,
            false,
            0,
            true,
            "LimzShellNativeBottomDock",
            "LimzShell"
        ));
    }

    #[test]
    fn resolve_pin_target_and_key_handles_uwp_and_skips_self() {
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
            resolve_pin_target_and_key(r"C:\Apps\limzshell.exe", None, "LimzShell"),
            None
        );
    }
}
