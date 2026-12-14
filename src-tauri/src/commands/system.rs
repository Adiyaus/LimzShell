use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;
use windows::Win32::Foundation::{
    CloseHandle, BOOL, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HANDLE, HWND, LPARAM, SIZE, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, MonitorFromWindow, HBITMAP, HGDIOBJ, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::Graphics::Imaging::IWICImagingFactory;
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_ALL, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW,
    RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_EXPAND_SZ,
    REG_OPTION_NON_VOLATILE, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    CREATE_NO_WINDOW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};
use windows::Win32::UI::Shell::{
    ApplicationActivationManager, ExtractIconExW, IApplicationActivationManager, IShellItem,
    IShellItemImageFactory, IShellLinkW, SHCreateItemFromParsingName, SHGetFileInfoW,
    ShellExecuteW, ShellLink, AO_NONE, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON,
    SIIGBF_ICONONLY, SIIGBF_RESIZETOFIT, SLGP_RAWPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, DestroyIcon, EnumChildWindows,
    EnumWindows, GetClassLongPtrW, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindow, IsWindowVisible, PostMessageW, SendMessageTimeoutW, SetForegroundWindow, ShowWindow,
    ASFW_ANY, GCLP_HICON, GCLP_HICONSM, GWL_EXSTYLE, GW_OWNER, HICON, ICON_BIG, ICON_SMALL,
    ICON_SMALL2, SMTO_ABORTIFHUNG, SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWNORMAL, WM_CLOSE,
    WM_GETICON, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows::core::{w, BSTR, GUID, Interface, PCWSTR, PWSTR};

#[cfg(test)]
use crate::models::ProcessUsage;
use crate::models::{
    AppResourceUsage, InstalledApp, RunningApp, ShellCustomizationConfig, SystemStats, WindowInfo,
    WindowsPinnedApp,
};
use crate::os::wic::{
    hbitmap_to_png_data_uri_with_factory, hicon_to_png_data_uri, to_wide_null,
};

const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};

pub const RUNNING_APPS_CHANGED_EVENT: &str = "running-apps-changed";
pub const SHELL_CUSTOMIZATION_UPDATED_EVENT: &str = "shell-customization-updated";
const APPS_POLL_INTERVAL_MS: u64 = 1500;
const ICON_CACHE_LIMIT: usize = 512;

#[derive(Default)]
pub struct ShellCustomizationSharedState {
    config: Mutex<ShellCustomizationConfig>,
    config_path: Mutex<Option<PathBuf>>,
}

pub struct SystemSharedState {
    sys: Mutex<System>,
}

impl Default for SystemSharedState {
    fn default() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        Self {
            sys: Mutex::new(sys),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizedLaunchEntry {
    pub launch_path: String,
    pub args: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum NormalizedLaunchTarget {
    AppsFolder {
        canonical_key: String,
        aumid: String,
    },
    FileSystem {
        lexical_key: String,
        canonical_key: Option<String>,
        is_bare_exe: bool,
        clean_path: String,
    },
}

#[derive(Default)]
pub struct LaunchAllowlist {
    installed: HashMap<String, Vec<AuthorizedLaunchEntry>>,
    taskbar_pins: HashMap<String, Vec<AuthorizedLaunchEntry>>,
    running_apps: HashMap<String, Vec<AuthorizedLaunchEntry>>,
    pinned_apps: HashMap<String, Vec<AuthorizedLaunchEntry>>,
    persisted_pins: Vec<AuthorizedLaunchEntry>,
}

const DEFAULT_PINNED_BARE_EXES: &[&str] = &["explorer.exe", "powershell.exe", "notepad.exe"];

fn has_disallowed_shell_chars(raw: &str, allow_semicolon: bool) -> bool {
    raw.chars().any(|c| {
        c.is_control()
            || matches!(c, '"' | '\'' | '<' | '>' | '|' | '&' | '`' | '$')
            || (!allow_semicolon && c == ';')
    })
}

fn has_non_drive_uri_scheme(raw: &str) -> bool {
    if raw.contains("://") {
        return true;
    }
    if let Some(colon_idx) = raw.find(':') {
        let bytes = raw.as_bytes();
        // Only valid colon in a Windows filesystem path is `<DriveLetter>:\...` or `<DriveLetter>:/...`.
        let is_drive_root = colon_idx == 1
            && bytes[0].is_ascii_alphabetic()
            && matches!(bytes.get(2), Some(b'\\') | Some(b'/'));
        return !is_drive_root;
    }
    false
}

fn is_allowed_launch_extension(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe") || ext.eq_ignore_ascii_case("msc"))
}

fn normalize_windows_slashes(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_slash = false;
    for ch in raw.chars() {
        let mapped = if ch == '/' { '\\' } else { ch };
        if mapped == '\\' {
            if !prev_slash {
                out.push('\\');
            }
            prev_slash = true;
        } else {
            out.push(mapped);
            prev_slash = false;
        }
    }
    out
}

fn canonicalize_local_fs_key(clean_path: &str) -> Result<Option<String>, String> {
    let path = Path::new(clean_path);
    if !path.is_file() {
        return Ok(None);
    }
    let Ok(canon) = fs::canonicalize(path) else {
        return Ok(None);
    };
    let canon_str = canon.to_string_lossy();
    if canon_str.starts_with(r"\\?\UNC\") {
        return Err(String::from("Network UNC executable paths are not allowed"));
    }
    let stripped = strip_windows_verbatim_prefix(&canon_str);
    if stripped.starts_with(r"\\") {
        return Err(String::from("Network UNC executable paths are not allowed"));
    }
    Ok(Some(stripped.to_ascii_lowercase()))
}

fn normalize_launch_target(raw_path: &str) -> Result<NormalizedLaunchTarget, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err(String::from("Launch path is empty"));
    }

    if let Some(aumid) = strip_apps_folder_prefix(trimmed) {
        if aumid.starts_with('\\')
            || aumid.starts_with('/')
            || aumid.contains("..")
            || has_disallowed_shell_chars(aumid, true)
        {
            return Err(format!("Invalid AppsFolder AUMID: {trimmed}"));
        }
        return Ok(NormalizedLaunchTarget::AppsFolder {
            canonical_key: format!("shell:appsfolder\\{}", aumid.to_ascii_lowercase()),
            aumid: aumid.to_string(),
        });
    }

    if has_disallowed_shell_chars(trimmed, false) {
        return Err(format!("Launch path contains disallowed characters: {trimmed}"));
    }
    if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
        return Err(format!("Network or verbatim paths are not allowed: {trimmed}"));
    }
    if has_non_drive_uri_scheme(trimmed) {
        return Err(format!("Disallowed URI scheme in launch path: {trimmed}"));
    }

    let clean_path = normalize_windows_slashes(trimmed);
    if clean_path.contains("..")
        || Path::new(&clean_path)
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!("Path traversal is not allowed in launch path: {trimmed}"));
    }
    if !is_allowed_launch_extension(&clean_path) {
        return Err(format!(
            "Unsupported launch target type (only .exe, .msc, or AppsFolder AUMID allowed): {trimmed}"
        ));
    }

    let is_bare_exe = !clean_path.contains('\\') && !clean_path.contains(':');
    let bytes = clean_path.as_bytes();
    let is_rooted_drive =
        bytes.len() >= 4 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\';
    if !is_bare_exe && !is_rooted_drive {
        return Err(format!("Launch path must be an absolute local path: {trimmed}"));
    }
    if is_bare_exe && !clean_path.to_ascii_lowercase().ends_with(".exe") {
        return Err(format!("Bare launch target must be an .exe filename: {trimmed}"));
    }

    let canonical_key = if is_rooted_drive {
        canonicalize_local_fs_key(&clean_path)?
    } else {
        None
    };

    Ok(NormalizedLaunchTarget::FileSystem {
        lexical_key: clean_path.to_ascii_lowercase(),
        canonical_key,
        is_bare_exe,
        clean_path,
    })
}

pub fn normalize_launch_args(raw_args: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = raw_args else {
        return Ok(None);
    };
    if raw.chars().any(char::is_control) {
        return Err(String::from("Launch arguments contain invalid control characters"));
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        Ok(None)
    } else {
        Ok(Some(trimmed.to_string()))
    }
}

fn args_match(expected: Option<&str>, actual: Option<&str>) -> bool {
    expected.map(str::trim).filter(|s| !s.is_empty())
        == actual.map(str::trim).filter(|s| !s.is_empty())
}

fn insert_allowlist_entry(
    map: &mut HashMap<String, Vec<AuthorizedLaunchEntry>>,
    key: String,
    entry: &AuthorizedLaunchEntry,
) {
    let bucket = map.entry(key).or_default();
    if !bucket.iter().any(|existing| {
        existing.launch_path.eq_ignore_ascii_case(&entry.launch_path)
            && args_match(existing.args.as_deref(), entry.args.as_deref())
    }) {
        bucket.push(entry.clone());
    }
}

fn register_validated_entry(
    map: &mut HashMap<String, Vec<AuthorizedLaunchEntry>>,
    raw_path: &str,
    raw_args: Option<&str>,
) -> Option<AuthorizedLaunchEntry> {
    let norm_target = normalize_launch_target(raw_path).ok()?;
    let norm_args = normalize_launch_args(raw_args).ok()?;
    match norm_target {
        NormalizedLaunchTarget::AppsFolder {
            canonical_key,
            aumid,
        } => {
            let entry = AuthorizedLaunchEntry {
                launch_path: format!("shell:AppsFolder\\{aumid}"),
                args: norm_args,
            };
            insert_allowlist_entry(map, canonical_key, &entry);
            Some(entry)
        }
        NormalizedLaunchTarget::FileSystem {
            lexical_key,
            canonical_key,
            is_bare_exe,
            clean_path,
        } => {
            let resolved_str = if is_bare_exe {
                resolve_executable_on_path(&clean_path)
                    .map(|p| strip_windows_verbatim_prefix(&p.to_string_lossy()))
                    .unwrap_or(clean_path)
            } else {
                clean_path
            };
            let entry = AuthorizedLaunchEntry {
                launch_path: resolved_str.clone(),
                args: norm_args,
            };
            insert_allowlist_entry(map, lexical_key, &entry);
            if let Some(ck) = canonical_key {
                insert_allowlist_entry(map, ck, &entry);
            }
            let resolved_lower = resolved_str.to_ascii_lowercase();
            insert_allowlist_entry(map, resolved_lower, &entry);
            Some(entry)
        }
    }
}

fn find_matching_in_map(
    map: &HashMap<String, Vec<AuthorizedLaunchEntry>>,
    key: &str,
    req_args: Option<&str>,
) -> Option<AuthorizedLaunchEntry> {
    map.get(key)?.iter().find(|entry| args_match(entry.args.as_deref(), req_args)).cloned()
}

impl LaunchAllowlist {
    pub fn replace_installed_apps(&mut self, apps: &[InstalledApp]) {
        let mut next = HashMap::new();
        for app in apps {
            let _ = register_validated_entry(&mut next, &app.launch_path, app.args.as_deref());
        }
        self.installed = next;
    }

    pub fn replace_taskbar_pins(&mut self, pins: &[WindowsPinnedApp]) {
        let mut next = HashMap::new();
        for pin in pins {
            let _ = register_validated_entry(&mut next, &pin.launch_path, pin.args.as_deref());
        }
        self.taskbar_pins = next;
    }

    pub fn replace_running_apps(&mut self, apps: &[RunningApp]) {
        let mut next = HashMap::new();
        for app in apps {
            if let Some(exe) = app.executable_path.as_deref() {
                let _ = register_validated_entry(&mut next, exe, None);
            }
        }
        self.running_apps = next;
    }

    pub fn load_persisted_pins(&mut self, entries: Vec<AuthorizedLaunchEntry>) {
        let mut next = HashMap::new();
        let mut persisted = Vec::new();
        for entry in entries {
            if let Some(valid) =
                register_validated_entry(&mut next, &entry.launch_path, entry.args.as_deref())
            {
                if !persisted.contains(&valid) {
                    persisted.push(valid);
                }
            }
        }
        self.pinned_apps = next;
        self.persisted_pins = persisted;
    }

    pub fn sync_validated_pins(&mut self, requested: &[WindowsPinnedApp]) -> Vec<AuthorizedLaunchEntry> {
        let mut next_map = HashMap::new();
        let mut next_list = Vec::new();

        for pin in requested {
            let Ok(norm_args) = normalize_launch_args(pin.args.as_deref()) else {
                continue;
            };
            let Ok(norm_target) = normalize_launch_target(&pin.launch_path) else {
                continue;
            };

            let is_default_pin = match &norm_target {
                NormalizedLaunchTarget::FileSystem {
                    lexical_key,
                    is_bare_exe: true,
                    ..
                } => {
                    norm_args.is_none()
                        && DEFAULT_PINNED_BARE_EXES
                            .iter()
                            .any(|d| d.eq_ignore_ascii_case(lexical_key))
                }
                _ => false,
            };

            let authorized = if is_default_pin {
                register_validated_entry(&mut next_map, &pin.launch_path, None)
            } else if let Ok(existing) = self.authorize(&pin.launch_path, norm_args.as_deref()) {
                register_validated_entry(
                    &mut next_map,
                    &existing.launch_path,
                    existing.args.as_deref(),
                )
            } else {
                None
            };

            if let Some(valid) = authorized {
                if !next_list.contains(&valid) {
                    next_list.push(valid);
                }
            }
        }

        self.pinned_apps = next_map;
        self.persisted_pins = next_list.clone();
        next_list
    }

    pub fn authorize(
        &self,
        raw_path: &str,
        raw_args: Option<&str>,
    ) -> Result<AuthorizedLaunchEntry, String> {
        let norm_target = normalize_launch_target(raw_path)?;
        let norm_args = normalize_launch_args(raw_args)?;
        let req_args = norm_args.as_deref();

        let lookup_keys: Vec<String> = match &norm_target {
            NormalizedLaunchTarget::AppsFolder { canonical_key, .. } => vec![canonical_key.clone()],
            NormalizedLaunchTarget::FileSystem {
                lexical_key,
                canonical_key,
                is_bare_exe,
                clean_path,
            } => {
                let mut keys = vec![lexical_key.clone()];
                if let Some(ck) = canonical_key {
                    if !keys.contains(ck) {
                        keys.push(ck.clone());
                    }
                }
                if *is_bare_exe {
                    if let Some(resolved) = resolve_executable_on_path(clean_path) {
                        let resolved_str = strip_windows_verbatim_prefix(&resolved.to_string_lossy());
                        let resolved_key = resolved_str.to_ascii_lowercase();
                        if !keys.contains(&resolved_key) {
                            keys.push(resolved_key);
                        }
                        if let Ok(Some(ck)) = canonicalize_local_fs_key(&resolved_str) {
                            if !keys.contains(&ck) {
                                keys.push(ck);
                            }
                        }
                    }
                }
                keys
            }
        };

        for map in [
            &self.installed,
            &self.taskbar_pins,
            &self.pinned_apps,
            &self.running_apps,
        ] {
            for key in &lookup_keys {
                if let Some(found) = find_matching_in_map(map, key, req_args) {
                    return Ok(found);
                }
            }
        }

        Err(format!(
            "Launch target is not in the authorized application allowlist: {}",
            raw_path.trim()
        ))
    }
}

#[derive(Default)]
pub struct AppsSharedState {
    pub(crate) icon_cache: Mutex<HashMap<String, Option<String>>>,
    last_apps: Mutex<Vec<RunningApp>>,
    refresh_notify: Arc<Notify>,
    pub(crate) launch_allowlist: Mutex<LaunchAllowlist>,
    validated_pins_path: Mutex<Option<PathBuf>>,
}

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

#[derive(Debug, Clone)]
pub struct ProcessSample {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
}

#[cfg(test)]
pub fn rank_top_processes(mut rows: Vec<ProcessUsage>, limit: usize) -> Vec<ProcessUsage> {
    rows.retain(|p| p.pid != 0 && !p.name.trim().is_empty());
    rows.sort_by(|a, b| {
        b.cpu_percent
            .partial_cmp(&a.cpu_percent)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.memory_mb.cmp(&a.memory_mb))
            .then_with(|| a.name.cmp(&b.name))
    });
    rows.truncate(limit);
    rows
}

pub fn format_clean_app_name(
    app_key: &str,
    exe_path: Option<&str>,
    window_title: Option<&str>,
) -> String {
    let key = app_key.trim().to_ascii_lowercase();
    let known = match key.as_str() {
        "chrome" => Some("Google Chrome"),
        "msedge" => Some("Microsoft Edge"),
        "firefox" => Some("Firefox"),
        "brave" => Some("Brave"),
        "opera" => Some("Opera"),
        "code" => Some("Visual Studio Code"),
        "antigravity" => Some("Antigravity"),
        "cursor" => Some("Cursor"),
        "windsurf" => Some("Windsurf"),
        "explorer" => Some("File Explorer"),
        "windowsterminal" | "wt" => Some("Windows Terminal"),
        "powershell" | "pwsh" => Some("PowerShell"),
        "cmd" => Some("Command Prompt"),
        "notepad" => Some("Notepad"),
        "taskmgr" => Some("Task Manager"),
        "spotify" => Some("Spotify"),
        "discord" => Some("Discord"),
        "slack" => Some("Slack"),
        "telegram" => Some("Telegram"),
        "whatsapp" => Some("WhatsApp"),
        "obsidian" => Some("Obsidian"),
        "figma" => Some("Figma"),
        "steam" => Some("Steam"),
        "vlc" => Some("VLC Media Player"),
        "notion" => Some("Notion"),
        _ => None,
    };
    if let Some(name) = known {
        return name.to_string();
    }

    let key_alnum: String = key.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if let Some(title) = window_title {
        if let Some(tail) = title
            .rsplit(" — ")
            .next()
            .filter(|s| *s != title)
            .or_else(|| title.rsplit(" - ").next().filter(|s| *s != title))
        {
            let trimmed = tail.trim();
            let tail_alnum: String = trimmed
                .to_ascii_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect();
            if !trimmed.is_empty()
                && trimmed.len() <= 36
                && !key_alnum.is_empty()
                && (tail_alnum == key_alnum || tail_alnum.contains(&key_alnum))
            {
                return trimmed.to_string();
            }
        }
    }

    let stem = exe_path
        .and_then(|p| Path::new(p).file_stem().and_then(|s| s.to_str()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(if app_key.trim().is_empty() {
            "Application"
        } else {
            app_key.trim()
        });

    let words: Vec<String> = stem
        .split(['_', '-'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => {
                    format!("{}{}", first.to_uppercase(), chars.as_str())
                }
                None => String::new(),
            }
        })
        .collect();
    if words.is_empty() {
        String::from("Application")
    } else {
        words.join(" ")
    }
}

pub fn aggregate_running_app_usage(
    open_apps: &[RunningApp],
    processes: &[ProcessSample],
) -> Vec<AppResourceUsage> {
    struct AppAccumulator<'a> {
        primary: &'a RunningApp,
        memory_bytes: u64,
        cpu_percent: f32,
        process_count: u32,
    }

    let mut grouped: HashMap<String, AppAccumulator<'_>> = HashMap::new();
    for win in open_apps {
        let key = win.app_key.trim().to_ascii_lowercase();
        if key.is_empty() {
            continue;
        }
        grouped
            .entry(key)
            .and_modify(|acc| {
                let replace = (win.is_focused && !acc.primary.is_focused)
                    || (win.is_focused == acc.primary.is_focused
                        && !win.is_minimized
                        && acc.primary.is_minimized)
                    || (acc.primary.icon_base64.is_none() && win.icon_base64.is_some());
                if replace {
                    acc.primary = win;
                }
            })
            .or_insert(AppAccumulator {
                primary: win,
                memory_bytes: 0,
                cpu_percent: 0.0,
                process_count: 0,
            });
    }

    for proc_item in processes {
        if proc_item.pid == 0 {
            continue;
        }
        let key = normalize_app_key(&proc_item.name);
        if let Some(acc) = grouped.get_mut(&key) {
            acc.memory_bytes = acc.memory_bytes.saturating_add(proc_item.memory_bytes);
            acc.cpu_percent += proc_item.cpu_percent.max(0.0);
            acc.process_count = acc.process_count.saturating_add(1);
        }
    }

    let mut rows: Vec<AppResourceUsage> = grouped
        .into_iter()
        .map(|(app_key, acc)| AppResourceUsage {
            app_key: app_key.clone(),
            name: format_clean_app_name(
                &app_key,
                acc.primary.executable_path.as_deref(),
                Some(acc.primary.title.as_str()),
            ),
            icon_base64: acc.primary.icon_base64.clone(),
            memory_mb: acc.memory_bytes / (1024 * 1024),
            cpu_percent: (acc.cpu_percent * 10.0).round() / 10.0,
            process_count: acc.process_count.max(1),
        })
        .collect();

    rows.sort_by(|a, b| {
        b.memory_mb
            .cmp(&a.memory_mb)
            .then_with(|| {
                b.cpu_percent
                    .partial_cmp(&a.cpu_percent)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    rows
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

fn read_window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

pub(crate) fn read_window_title(hwnd: HWND) -> String {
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

pub(crate) fn resolve_process_exe_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? };
    let _guard = HandleGuard(handle);
    let mut buf = vec![0u16; 1024];
    let mut size = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut size)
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

fn resolve_executable_on_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim().trim_matches('"');
    if trimmed.is_empty() {
        return None;
    }
    let direct = Path::new(trimmed);
    if direct.is_file() {
        return Some(direct.to_path_buf());
    }

    let path_env = env::var_os("PATH")?;
    for dir in env::split_paths(&path_env) {
        let candidate = dir.join(trimmed);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    // Standard Windows locations (WindowsApps / System32)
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

pub(crate) fn extract_shell_item_image_base64(
    item: &IShellItem,
    max_dim: u32,
    wic_factory: Option<&IWICImagingFactory>,
) -> Option<String> {
    let factory: IShellItemImageFactory = item.cast().ok()?;
    let size = SIZE {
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
    hbitmap_to_png_data_uri_with_factory(wic_factory, hbm, max_dim)
}

fn extract_apps_folder_icon_base64(aumid: &str) -> Option<String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let parsing_path = format!("shell:AppsFolder\\{aumid}");
    let wide = to_wide_null(&parsing_path);
    let item: IShellItem =
        unsafe { SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).ok()? };
    extract_shell_item_image_base64(&item, 48, None)
}

fn extract_shell_icon_base64(path: &str) -> Option<String> {
    if let Some(aumid) = strip_apps_folder_prefix(path) {
        return extract_apps_folder_icon_base64(aumid);
    }
    let resolved = resolve_executable_on_path(path);
    let target = resolved
        .as_deref()
        .and_then(|p| p.to_str())
        .unwrap_or(path);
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
    hicon_to_png_data_uri(shfi.hIcon, 48)
}

fn extract_hwnd_borrowed_icon_base64(hwnd: HWND) -> Option<String> {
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
            if let Some(uri) = hicon_to_png_data_uri(hicon, 48) {
                return Some(uri);
            }
        }
    }

    for gclp in [GCLP_HICON, GCLP_HICONSM] {
        let raw = unsafe { GetClassLongPtrW(hwnd, gclp) };
        if raw != 0 {
            let hicon = HICON(raw as *mut _);
            if let Some(uri) = hicon_to_png_data_uri(hicon, 48) {
                return Some(uri);
            }
        }
    }
    None
}

fn get_or_extract_icon(
    cache_opt: Option<&Mutex<HashMap<String, Option<String>>>>,
    hwnd: Option<HWND>,
    exe_path: Option<&str>,
) -> Option<String> {
    let cache_key = exe_path
        .filter(|p| !p.trim().is_empty())
        .map(|p| p.to_ascii_lowercase());

    if let (Some(cache), Some(key)) = (cache_opt, cache_key.as_ref()) {
        if let Ok(guard) = cache.lock() {
            if let Some(cached) = guard.get(key) {
                if cached.is_some() {
                    return cached.clone();
                }
            }
        }
    }

    let extracted = exe_path
        .and_then(extract_shell_icon_base64)
        .or_else(|| hwnd.and_then(extract_hwnd_borrowed_icon_base64));

    if let (Some(cache), Some(key)) = (cache_opt, cache_key) {
        if let Ok(mut guard) = cache.lock() {
            if guard.len() >= ICON_CACHE_LIMIT {
                guard.clear();
            }
            guard.insert(key, extracted.clone());
        }
    }

    extracted
}

pub(crate) fn resolve_app_icon_for_exe(app: &AppHandle, exe_path: &str) -> Option<String> {
    let state = app.try_state::<AppsSharedState>();
    let cache = state.as_ref().map(|s| &s.icon_cache);
    get_or_extract_icon(cache, None, Some(exe_path))
}

fn collect_running_apps(app: Option<&AppHandle>) -> Vec<RunningApp> {
    struct EnumContext<'a> {
        current_pid: u32,
        foreground: HWND,
        icon_cache: Option<&'a Mutex<HashMap<String, Option<String>>>>,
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
            if GetWindowRect(hwnd, &mut rect).is_ok() {
                if rect.right - rect.left <= 0 || rect.bottom - rect.top <= 0 {
                    return BOOL(1);
                }
            }
        }

        let effective_pid = if class_name == "ApplicationFrameWindow" {
            resolve_uwp_child_pid(hwnd, pid)
        } else {
            pid
        };

        let executable_path = resolve_process_exe_path(effective_pid)
            .or_else(|| resolve_process_exe_path(pid));

        let process_name = executable_path
            .as_deref()
            .and_then(|p| Path::new(p).file_name().and_then(|n| n.to_str()))
            .unwrap_or("app")
            .to_string();

        let app_key = normalize_app_key(executable_path.as_deref().unwrap_or(&process_name));
        let icon_base64 =
            get_or_extract_icon(ctx.icon_cache, Some(hwnd), executable_path.as_deref());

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

    let apps_state = app.and_then(|a| a.try_state::<AppsSharedState>());
    let icon_cache = apps_state.as_ref().map(|s| &s.icon_cache);

    let mut ctx = EnumContext {
        current_pid: std::process::id(),
        foreground: unsafe { GetForegroundWindow() },
        icon_cache,
        apps: Vec::new(),
    };

    unsafe {
        let _ = EnumWindows(
            Some(enum_proc),
            LPARAM(&mut ctx as *mut EnumContext<'_> as isize),
        );
    }

    if let Some(state) = apps_state.as_ref() {
        if let Ok(mut guard) = state.launch_allowlist.lock() {
            guard.replace_running_apps(&ctx.apps);
        }
    }

    ctx.apps
}

/// Places `preferred_fg` at index 0 (when present) so index 1 always represents the previous app.
pub fn order_windows_mru(mut apps: Vec<RunningApp>, preferred_fg: Option<isize>) -> Vec<RunningApp> {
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

/// Enumerates visible windows in Z-order with optional foreground handle promoted to slot 0.
pub(crate) fn collect_running_apps_ordered(
    app: Option<&AppHandle>,
    preferred_fg: Option<isize>,
) -> Vec<RunningApp> {
    let apps = collect_running_apps(app);
    order_windows_mru(apps, preferred_fg)
}

fn trigger_apps_refresh(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppsSharedState>() {
        state.refresh_notify.notify_one();
    }
}

/// Starts a lightweight watcher emitting `running-apps-changed` only when open app state differs.
pub fn start_running_apps_watcher(app: &AppHandle) {
    let app_handle = app.clone();
    let notify = app
        .try_state::<AppsSharedState>()
        .map(|s| Arc::clone(&s.refresh_notify))
        .unwrap_or_else(|| Arc::new(Notify::new()));

    tauri::async_runtime::spawn(async move {
        loop {
            let app_clone = app_handle.clone();
            if let Ok(apps) =
                tokio::task::spawn_blocking(move || collect_running_apps(Some(&app_clone))).await
            {
                let mut changed = false;
                if let Some(state) = app_handle.try_state::<AppsSharedState>() {
                    if let Ok(mut guard) = state.last_apps.lock() {
                        if *guard != apps {
                            *guard = apps.clone();
                            changed = true;
                        }
                    }
                }
                if changed {
                    let _ = app_handle.emit(RUNNING_APPS_CHANGED_EVENT, &apps);
                }
            }

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(APPS_POLL_INTERVAL_MS)) => {}
                _ = notify.notified() => {
                    tokio::time::sleep(Duration::from_millis(90)).await;
                }
            }
        }
    });
}

/// Collects CPU, memory, uptime, and optionally top 5 resource-consuming processes via `sysinfo`.
#[tauri::command]
pub async fn get_system_stats(
    app: AppHandle,
    include_processes: Option<bool>,
) -> Result<SystemStats, String> {
    let include_procs = include_processes.unwrap_or(false);

    tokio::task::spawn_blocking(move || {
        let state = app
            .try_state::<SystemSharedState>()
            .ok_or_else(|| String::from("System state is not initialized"))?;
        let mut sys = state
            .sys
            .lock()
            .map_err(|_| String::from("System state lock poisoned"))?;

        sys.refresh_memory();
        sys.refresh_cpu_usage();

        let running_apps = if include_procs {
            sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_cpu().with_memory(),
            );
            let cpu_count = sys.cpus().len().max(1) as f32;
            let samples: Vec<ProcessSample> = sys
                .processes()
                .iter()
                .map(|(pid, proc_info)| ProcessSample {
                    pid: pid.as_u32(),
                    name: proc_info.name().to_string_lossy().into_owned(),
                    cpu_percent: (proc_info.cpu_usage() / cpu_count).max(0.0),
                    memory_bytes: proc_info.memory(),
                })
                .collect();
            let open_apps = collect_running_apps(Some(&app));
            aggregate_running_app_usage(&open_apps, &samples)
        } else {
            Vec::new()
        };

        let memory_total_mb = sys.total_memory() / (1024 * 1024);
        let memory_used_mb = sys.used_memory() / (1024 * 1024);
        let memory_usage_percent = if memory_total_mb > 0 {
            (memory_used_mb as f32 / memory_total_mb as f32) * 100.0
        } else {
            0.0
        };

        Ok(SystemStats {
            cpu_usage_percent: sys.global_cpu_usage(),
            memory_used_mb,
            memory_total_mb,
            memory_usage_percent,
            uptime_secs: System::uptime(),
            top_processes: Vec::new(),
            running_apps,
        })
    })
    .await
    .map_err(|e| format!("System stats task failed: {e}"))?
}

/// Enumerates visible top-level desktop apps with cached PNG icons for the Bottom Dock.
#[tauri::command]
pub async fn get_running_apps(app: AppHandle) -> Result<Vec<RunningApp>, String> {
    let app_clone = app.clone();
    let apps = tokio::task::spawn_blocking(move || collect_running_apps(Some(&app_clone)))
        .await
        .map_err(|e| format!("Running apps enumeration failed: {e}"))?;

    if let Some(state) = app.try_state::<AppsSharedState>() {
        if let Ok(mut guard) = state.last_apps.lock() {
            *guard = apps.clone();
        }
    }
    Ok(apps)
}

fn wide_buf_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

fn expand_windows_env_vars(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.contains('%') {
        return trimmed.to_string();
    }
    let wide_in = to_wide_null(trimmed);
    let mut out_buf = [0u16; 1024];
    let written = unsafe { ExpandEnvironmentStringsW(PCWSTR(wide_in.as_ptr()), Some(&mut out_buf)) };
    if written == 0 || written as usize > out_buf.len() {
        return trimmed.to_string();
    }
    wide_buf_to_string(&out_buf)
}

fn extract_icon_from_location(icon_path: &str, icon_index: i32) -> Option<String> {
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
    hicon_to_png_data_uri(large_icon, 48)
}

pub(crate) fn parse_taskbar_lnk_pin(
    lnk_path: &Path,
    icon_cache: Option<&Mutex<HashMap<String, Option<String>>>>,
) -> Option<WindowsPinnedApp> {
    let lnk_str = lnk_path.to_str()?;
    let stem = lnk_path.file_stem().and_then(|s| s.to_str()).unwrap_or("App");
    let display_name = clean_shortcut_display_name(stem);

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let shell_link: IShellLinkW =
        unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()? };
    let persist: IPersistFile = shell_link.cast().ok()?;
    let lnk_wide = to_wide_null(lnk_str);
    unsafe {
        persist
            .Load(PCWSTR(lnk_wide.as_ptr()), STGM_READ)
            .ok()?;
    }

    let mut path_buf = [0u16; 1024];
    let _ = unsafe { shell_link.GetPath(&mut path_buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32) };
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

    let cache_key = launch_path.to_ascii_lowercase();
    let cached_icon = icon_cache.and_then(|cache| {
        cache
            .lock()
            .ok()
            .and_then(|g| g.get(&cache_key).cloned())
            .flatten()
    });

    let icon_base64 = cached_icon.or_else(|| {
        let extracted = extract_icon_from_location(&icon_loc, icon_index)
            .or_else(|| extract_shell_icon_base64(lnk_str))
            .or_else(|| {
                if !target_path.is_empty() {
                    extract_shell_icon_base64(&target_path)
                } else {
                    extract_shell_icon_base64(&launch_path)
                }
            });

        if let Some(cache) = icon_cache {
            if let Ok(mut guard) = cache.lock() {
                if guard.len() >= ICON_CACHE_LIMIT {
                    guard.clear();
                }
                guard.insert(cache_key, extracted.clone());
            }
        }
        extracted
    });

    Some(WindowsPinnedApp {
        id: format!("winpin-{app_key}"),
        app_key,
        name: display_name,
        launch_path,
        args,
        icon_base64,
    })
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

/// Always activates/restores a target window to the foreground (never toggles to minimize).
pub(crate) fn activate_window_hwnd(app: &AppHandle, hwnd: isize) -> Result<(), String> {
    let target = HWND(hwnd as *mut _);
    if !unsafe { IsWindow(target).as_bool() } {
        trigger_apps_refresh(app);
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

    trigger_apps_refresh(app);
    Ok(())
}

/// Focuses an existing window (restoring if minimized) or minimizes it if already foreground.
#[tauri::command]
pub async fn focus_or_toggle_window(app: AppHandle, hwnd: isize) -> Result<(), String> {
    let target = HWND(hwnd as *mut _);
    if !unsafe { IsWindow(target).as_bool() } {
        trigger_apps_refresh(&app);
        return Err(String::from("Window no longer exists"));
    }

    unsafe {
        let fg = GetForegroundWindow();
        if fg == target && !IsIconic(target).as_bool() {
            let _ = ShowWindow(target, SW_MINIMIZE);
            trigger_apps_refresh(&app);
            return Ok(());
        }
    }

    activate_window_hwnd(&app, hwnd)
}

/// Requests a graceful close (`WM_CLOSE`) on the target window.
#[tauri::command]
pub async fn close_window(app: AppHandle, hwnd: isize) -> Result<(), String> {
    let target = HWND(hwnd as *mut _);
    if !unsafe { IsWindow(target).as_bool() } {
        trigger_apps_refresh(&app);
        return Err(String::from("Window no longer exists"));
    }
    unsafe {
        PostMessageW(target, WM_CLOSE, WPARAM(0), LPARAM(0))
            .map_err(|e| format!("Failed to send WM_CLOSE: {e}"))?;
    }
    trigger_apps_refresh(&app);
    Ok(())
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

fn resolve_validated_pins_path(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(config_dir) = app.path().app_config_dir() {
        return Some(config_dir.join("validated-pins.json"));
    }
    env::var_os("APPDATA")
        .map(|dir| PathBuf::from(dir).join("LimzShell").join("validated-pins.json"))
}

fn load_validated_pins_from_disk(path: Option<&PathBuf>) -> Vec<AuthorizedLaunchEntry> {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct StoredPinEntry {
        launch_path: String,
        #[serde(default)]
        args: Option<String>,
    }

    let Some(file_path) = path else {
        return Vec::new();
    };
    let Ok(raw) = fs::read_to_string(file_path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<StoredPinEntry>>(&raw)
        .unwrap_or_default()
        .into_iter()
        .map(|e| AuthorizedLaunchEntry {
            launch_path: e.launch_path,
            args: e.args,
        })
        .collect()
}

fn save_validated_pins_to_disk(path: Option<&PathBuf>, entries: &[AuthorizedLaunchEntry]) {
    #[derive(serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    struct StoredPinEntry<'a> {
        launch_path: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        args: Option<&'a str>,
    }

    let Some(file_path) = path else {
        return;
    };
    if let Some(parent) = file_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let payload: Vec<StoredPinEntry<'_>> = entries
        .iter()
        .map(|e| StoredPinEntry {
            launch_path: &e.launch_path,
            args: e.args.as_deref(),
        })
        .collect();
    if let Ok(json) = serde_json::to_string_pretty(&payload) {
        let _ = fs::write(file_path, json);
    }
}

pub fn init_launch_allowlist(app: &AppHandle) {
    let path = resolve_validated_pins_path(app);
    let persisted = load_validated_pins_from_disk(path.as_ref());
    if let Some(state) = app.try_state::<AppsSharedState>() {
        if let Ok(mut p_guard) = state.validated_pins_path.lock() {
            *p_guard = path;
        }
        if let Ok(mut guard) = state.launch_allowlist.lock() {
            guard.load_persisted_pins(persisted);
        }
    }
}

pub(crate) fn update_installed_apps_allowlist(app: &AppHandle, apps: &[InstalledApp]) {
    if let Some(state) = app.try_state::<AppsSharedState>() {
        if let Ok(mut guard) = state.launch_allowlist.lock() {
            guard.replace_installed_apps(apps);
        }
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
        guard.installed.is_empty() || guard.taskbar_pins.is_empty()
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
pub async fn launch_app(
    app: AppHandle,
    path: String,
    args: Option<String>,
) -> Result<(), String> {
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

            try_authorize().map_err(|_| first_err)?
        }
    };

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
    .map_err(|e| format!("Launch task failed: {e}"))??;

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

/// Enumerates visible top-level desktop windows (Phase 0/4 `WindowInfo` contract).
#[tauri::command]
pub async fn list_open_windows(app: AppHandle) -> Result<Vec<WindowInfo>, String> {
    let apps = get_running_apps(app).await?;
    Ok(apps
        .into_iter()
        .map(|a| {
            let monitor = unsafe {
                let hmon = MonitorFromWindow(HWND(a.hwnd as *mut _), MONITOR_DEFAULTTONEAREST);
                if hmon.is_invalid() {
                    None
                } else {
                    Some(format!("{:?}", hmon.0))
                }
            };
            WindowInfo {
                hwnd: a.hwnd,
                title: a.title,
                process_name: a.process_name,
                executable_path: a.executable_path,
                is_minimized: a.is_minimized,
                is_focused: a.is_focused,
                monitor_id: monitor,
            }
        })
        .collect())
}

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

pub(crate) fn strip_windows_verbatim_prefix(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(unc) = trimmed.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{unc}")
    } else if let Some(rest) = trimmed.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        trimmed.to_string()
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
        return Err(format!("Failed to query LimzShell Run entry: {query_err:?}"));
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
        return Err(format!("Failed to open StartupApproved Run key: {open_err:?}"));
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
    Ok(is_startup_approved_bytes_enabled(&buf[..read_bytes as usize]))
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
        return Err(format!("Failed to open/create Windows Run key: {create_err:?}"));
    }
    let guard = RegKeyGuard(hkey);

    let set_err =
        unsafe { RegSetValueExW(guard.0, AUTOSTART_VALUE_NAME, 0, REG_SZ, Some(&bytes)) };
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
        return Err(format!("Failed to open StartupApproved Run key: {open_err:?}"));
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

/// Auto-heals stale Run path or missing `--autostart` arg on production startup (without overriding user disable).
pub(crate) fn auto_heal_autostart_on_launch() {
    if cfg!(debug_assertions) {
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
    let Ok(exe_path) = std::env::current_exe() else {
        return;
    };
    let clean_exe = clean_executable_path(&exe_path);
    if !clean_exe.is_file() {
        return;
    }
    let expected = format_autostart_command(&clean_exe);
    if existing != expected {
        if let Err(err) = write_run_autostart_command(&expected) {
            log_autostart_error("auto_heal_run_entry", &err);
        }
    }
}

/// Checks whether LimzShell is configured AND approved to launch on Windows sign-in (`HKCU\...\Run`).
#[tauri::command]
pub fn get_autostart_enabled() -> Result<bool, String> {
    let Some(command) = read_run_autostart_command()? else {
        return Ok(false);
    };
    let Some(exe_path) = parse_autostart_exe_path(&command) else {
        return Ok(false);
    };
    if !exe_path.is_file() {
        return Ok(false);
    }
    is_autostart_approved_in_registry()
}

/// Enables or disables LimzShell startup via `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
/// and keeps `StartupApproved\Run` synchronized without requiring admin elevation.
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
        let command = format_autostart_command(&clean_exe);
        write_run_autostart_command(&command)?;
        set_startup_approved_enabled(true)?;
        return Ok(true);
    }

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
    Ok(false)
}

fn resolve_customization_path(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(config_dir) = app.path().app_config_dir() {
        return Some(config_dir.join("shell-customization.json"));
    }
    env::var_os("APPDATA")
        .map(|dir| PathBuf::from(dir).join("LimzShell").join("shell-customization.json"))
}

fn load_customization_from_disk(path: Option<&PathBuf>) -> Option<ShellCustomizationConfig> {
    let file_path = path?;
    let raw = fs::read_to_string(file_path).ok()?;
    serde_json::from_str::<ShellCustomizationConfig>(&raw)
        .ok()
        .map(ShellCustomizationConfig::sanitized)
}

fn save_customization_to_disk(path: Option<&PathBuf>, config: &ShellCustomizationConfig) {
    let Some(file_path) = path else {
        return;
    };
    if let Some(parent) = file_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(config) {
        let _ = fs::write(file_path, json);
    }
}

pub fn current_hardware_hud_enabled(app: &AppHandle) -> bool {
    app.try_state::<ShellCustomizationSharedState>()
        .and_then(|s| s.config.lock().ok().map(|g| g.hardware_hud_enabled))
        .unwrap_or(true)
}

pub fn current_weather_location_settings(
    app: &AppHandle,
) -> (crate::models::WeatherLocationMode, String) {
    app.try_state::<ShellCustomizationSharedState>()
        .and_then(|s| {
            s.config
                .lock()
                .ok()
                .map(|g| (g.weather_location_mode, g.weather_manual_city.clone()))
        })
        .unwrap_or_default()
}

pub fn sync_customization_suppress_native_toasts(
    app: &AppHandle,
    suppress_native_toasts: bool,
) {
    let mut updated_snapshot: Option<ShellCustomizationConfig> = None;
    if let Some(state) = app.try_state::<ShellCustomizationSharedState>() {
        if let Ok(mut guard) = state.config.lock() {
            if guard.suppress_native_toasts != suppress_native_toasts {
                guard.suppress_native_toasts = suppress_native_toasts;
                let path = state.config_path.lock().ok().and_then(|p| p.clone());
                save_customization_to_disk(path.as_ref(), &guard);
                updated_snapshot = Some(guard.clone());
            }
        }
    }
    if let Some(cfg) = updated_snapshot {
        let _ = app.emit(SHELL_CUSTOMIZATION_UPDATED_EVENT, &cfg);
    }
}

fn apply_customization_to_backend(app: &AppHandle, config: &ShellCustomizationConfig) {
    crate::os::window_pos::apply_customization_runtime(app, config);
    let emergency_restored = crate::os::taskbar::is_session_emergency_restored(app);
    crate::os::flyout_cloak::set_hardware_osd_suppression_enabled(
        !emergency_restored && config.hardware_hud_enabled,
    );
    crate::os::taskbar::sync_suppress_native_toasts_from_customization(
        app,
        config.suppress_native_toasts,
    );
}

/// Loads persisted `shell-customization.json` on startup and applies runtime hooks to `window_pos` & `flyout_cloak`.
pub fn init_shell_customization(app: &AppHandle) {
    let path = resolve_customization_path(app);
    let loaded = load_customization_from_disk(path.as_ref()).unwrap_or_else(|| {
        ShellCustomizationConfig {
            suppress_native_toasts: crate::os::taskbar::current_persisted_suppress_native_toasts(
                app,
            ),
            ..ShellCustomizationConfig::default()
        }
    });

    if let Some(state) = app.try_state::<ShellCustomizationSharedState>() {
        if let Ok(mut p_guard) = state.config_path.lock() {
            *p_guard = path;
        }
        if let Ok(mut c_guard) = state.config.lock() {
            *c_guard = loaded.clone();
        }
    }

    apply_customization_to_backend(app, &loaded);
}

#[tauri::command]
pub fn get_shell_customization(app: AppHandle) -> ShellCustomizationConfig {
    app.try_state::<ShellCustomizationSharedState>()
        .and_then(|s| s.config.lock().ok().map(|g| g.clone()))
        .unwrap_or_default()
}

#[tauri::command]
pub fn set_shell_customization(
    app: AppHandle,
    config: ShellCustomizationConfig,
) -> Result<ShellCustomizationConfig, String> {
    let sanitized = config.sanitized();
    if let Some(state) = app.try_state::<ShellCustomizationSharedState>() {
        if let Ok(mut guard) = state.config.lock() {
            *guard = sanitized.clone();
        }
        let path = state.config_path.lock().ok().and_then(|p| p.clone());
        save_customization_to_disk(path.as_ref(), &sanitized);
    }

    apply_customization_to_backend(&app, &sanitized);
    let _ = app.emit(SHELL_CUSTOMIZATION_UPDATED_EVENT, &sanitized);
    Ok(sanitized)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_include_window_flags_filters_ghost_tool_cloaked_and_self_windows() {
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
            false,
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
            true,
            0,
            false,
            "Dialog",
            "Owned"
        ));
        assert!(should_include_window_flags(
            true,
            WS_EX_APPWINDOW.0 as i32,
            true,
            0,
            false,
            "App",
            "Forced AppWindow"
        ));
        assert!(!should_include_window_flags(
            true,
            0,
            false,
            0,
            true,
            "WebView",
            "LimzShell"
        ));
        assert!(!should_include_window_flags(
            true,
            0,
            false,
            0,
            false,
            "Shell_TrayWnd",
            "Taskbar"
        ));
        assert!(!should_include_window_flags(
            true,
            0,
            false,
            0,
            false,
            "Notepad",
            "   "
        ));
    }

    #[test]
    fn rank_top_processes_sorts_by_cpu_then_memory_and_excludes_idle_pid_zero() {
        let rows = vec![
            ProcessUsage {
                pid: 0,
                name: "System Idle Process".into(),
                cpu_percent: 90.0,
                memory_mb: 0,
            },
            ProcessUsage {
                pid: 100,
                name: "chrome.exe".into(),
                cpu_percent: 12.5,
                memory_mb: 600,
            },
            ProcessUsage {
                pid: 200,
                name: "code.exe".into(),
                cpu_percent: 12.5,
                memory_mb: 950,
            },
            ProcessUsage {
                pid: 300,
                name: "rust-analyzer.exe".into(),
                cpu_percent: 28.0,
                memory_mb: 400,
            },
        ];

        let top = rank_top_processes(rows, 2);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].pid, 300);
        assert_eq!(top[1].pid, 200);
    }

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
        assert_eq!(clean_shortcut_display_name("Google Chrome"), "Google Chrome");
        assert_eq!(clean_shortcut_display_name("  "), "App");
    }

    #[test]
    fn resolve_pin_target_and_key_handles_exe_uwp_aumid_and_skips_self() {
        assert_eq!(
            resolve_pin_target_and_key("C:\\Program Files\\Mozilla Firefox\\firefox.exe", None, "Firefox"),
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
    fn order_windows_mru_promotes_preferred_foreground_to_slot_zero() {
        let apps = vec![
            RunningApp {
                hwnd: 10,
                title: "Topmost Tool".into(),
                process_name: "tool.exe".into(),
                executable_path: None,
                icon_base64: None,
                is_minimized: false,
                is_focused: false,
                app_key: "tool".into(),
            },
            RunningApp {
                hwnd: 20,
                title: "Previous App".into(),
                process_name: "code.exe".into(),
                executable_path: None,
                icon_base64: None,
                is_minimized: false,
                is_focused: false,
                app_key: "code".into(),
            },
            RunningApp {
                hwnd: 30,
                title: "Active Browser".into(),
                process_name: "chrome.exe".into(),
                executable_path: None,
                icon_base64: None,
                is_minimized: false,
                is_focused: false,
                app_key: "chrome".into(),
            },
        ];

        let ordered = order_windows_mru(apps, Some(30));
        assert_eq!(ordered.iter().map(|a| a.hwnd).collect::<Vec<_>>(), vec![30, 10, 20]);
        assert!(ordered[0].is_focused);
        assert!(!ordered[1].is_focused);
    }

    #[test]
    fn format_clean_app_name_normalizes_known_apps_titles_and_fallbacks() {
        assert_eq!(
            format_clean_app_name("chrome", Some("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"), Some("Docs - Google Chrome")),
            "Google Chrome"
        );
        assert_eq!(
            format_clean_app_name("antigravity", Some("C:\\Antigravity.exe"), Some("main.rs - LimzShell - Antigravity")),
            "Antigravity"
        );
        assert_eq!(
            format_clean_app_name("obsidian", Some("C:\\Obsidian.exe"), Some("Notes - Obsidian v1.6")),
            "Obsidian"
        );
        assert_eq!(
            format_clean_app_name("my_custom_editor", Some("C:\\my_custom_editor.exe"), None),
            "My Custom Editor"
        );
    }

    #[test]
    fn aggregate_running_app_usage_groups_child_processes_and_filters_headless() {
        let open_apps = vec![
            RunningApp {
                hwnd: 1,
                title: "GitHub - Google Chrome".into(),
                process_name: "chrome.exe".into(),
                executable_path: Some("C:\\chrome.exe".into()),
                icon_base64: Some("data:image/png;base64,chrome".into()),
                is_minimized: false,
                is_focused: true,
                app_key: "chrome".into(),
            },
            RunningApp {
                hwnd: 2,
                title: "LimzShell - Visual Studio Code".into(),
                process_name: "Code.exe".into(),
                executable_path: Some("C:\\Code.exe".into()),
                icon_base64: None,
                is_minimized: false,
                is_focused: false,
                app_key: "code".into(),
            },
        ];

        let procs = vec![
            ProcessSample { pid: 10, name: "chrome.exe".into(), cpu_percent: 2.0, memory_bytes: 600 * 1024 * 1024 },
            ProcessSample { pid: 11, name: "chrome.exe".into(), cpu_percent: 1.5, memory_bytes: 424 * 1024 * 1024 },
            ProcessSample { pid: 12, name: "chrome.exe".into(), cpu_percent: 0.5, memory_bytes: 512 * 1024 },
            ProcessSample { pid: 20, name: "Code.exe".into(), cpu_percent: 3.1, memory_bytes: 1800 * 1024 * 1024 },
            ProcessSample { pid: 21, name: "Code.exe".into(), cpu_percent: 0.9, memory_bytes: 300 * 1024 * 1024 },
            // Background service with no open window must be excluded
            ProcessSample { pid: 30, name: "svchost.exe".into(), cpu_percent: 8.0, memory_bytes: 900 * 1024 * 1024 },
        ];

        let grouped = aggregate_running_app_usage(&open_apps, &procs);
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped[0].app_key, "code");
        assert_eq!(grouped[0].name, "Visual Studio Code");
        assert_eq!(grouped[0].memory_mb, 2100);
        assert_eq!(grouped[0].process_count, 2);

        assert_eq!(grouped[1].app_key, "chrome");
        assert_eq!(grouped[1].name, "Google Chrome");
        assert_eq!(grouped[1].memory_mb, 1024);
        assert_eq!(grouped[1].process_count, 3);
        assert_eq!(grouped[1].icon_base64.as_deref(), Some("data:image/png;base64,chrome"));
    }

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
        assert!(is_startup_approved_bytes_enabled(&[0x02, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(is_startup_approved_bytes_enabled(&[0x06, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!is_startup_approved_bytes_enabled(&[0x03, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!is_startup_approved_bytes_enabled(&[0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
        assert!(!is_startup_approved_bytes_enabled(&[0x07, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]));
    }

    #[test]
    fn strip_apps_folder_prefix_extracts_aumid_case_insensitively() {
        assert_eq!(
            strip_apps_folder_prefix("shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"),
            Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App")
        );
        assert_eq!(
            strip_apps_folder_prefix("SHELL:APPSFOLDER\\Microsoft.WindowsCamera_8wekyb3d8bbwe!App"),
            Some("Microsoft.WindowsCamera_8wekyb3d8bbwe!App")
        );
        assert_eq!(strip_apps_folder_prefix("shell:AppsFolder\\"), None);
        assert_eq!(strip_apps_folder_prefix("C:\\Windows\\notepad.exe"), None);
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
                launch_path: "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(),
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
        // Must remain zed -> windowscalculator -> alpha (NEVER sorted A-Z)
        assert_eq!(keys, vec!["zed", "windowscalculator", "alpha"]);
    }

    #[test]
    fn launch_allowlist_rejects_arbitrary_or_injected_targets_and_accepts_authorized_apps() {
        let mut allowlist = LaunchAllowlist::default();
        allowlist.replace_installed_apps(&[
            InstalledApp {
                id: "app-0".into(),
                name: "Visual Studio Code".into(),
                launch_path: r"C:\Program Files\Microsoft VS Code\Code.exe".into(),
                args: None,
                icon_base64: None,
                source: "startMenu".into(),
            },
            InstalledApp {
                id: "app-1".into(),
                name: "Calculator".into(),
                launch_path: r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".into(),
                args: None,
                icon_base64: None,
                source: "appsFolder".into(),
            },
            InstalledApp {
                id: "app-2".into(),
                name: "Camera".into(),
                launch_path: r"shell:AppsFolder\Microsoft.WindowsCamera_8wekyb3d8bbwe!App".into(),
                args: None,
                icon_base64: None,
                source: "appsFolder".into(),
            },
            InstalledApp {
                id: "app-3".into(),
                name: "Settings".into(),
                launch_path: r"shell:AppsFolder\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel".into(),
                args: None,
                icon_base64: None,
                source: "appsFolder".into(),
            },
            InstalledApp {
                id: "app-4".into(),
                name: "Dev Tool".into(),
                launch_path: r"C:\Tools\devtool.exe".into(),
                args: Some("--profile=work".into()),
                icon_base64: None,
                source: "startMenu".into(),
            },
        ]);
        allowlist.replace_running_apps(&[RunningApp {
            hwnd: 99,
            title: "Firefox".into(),
            process_name: "firefox.exe".into(),
            executable_path: Some(r"C:\Program Files\Mozilla Firefox\firefox.exe".into()),
            icon_base64: None,
            is_minimized: false,
            is_focused: true,
            app_key: "firefox".into(),
        }]);

        // Reject arbitrary executables, interpreters, scripts, UNC shares, URLs, and traversal
        assert!(allowlist.authorize(r"C:\Windows\System32\cmd.exe", None).is_err());
        assert!(allowlist.authorize("powershell.exe", None).is_err());
        assert!(allowlist.authorize("powershell.exe", Some("-Command calc")).is_err());
        assert!(allowlist.authorize(r"C:\Temp\unindexed.exe", None).is_err());
        assert!(allowlist.authorize(r"C:\Temp\payload.bat", None).is_err());
        assert!(allowlist.authorize(r"C:\Temp\payload.ps1", None).is_err());
        assert!(allowlist.authorize(r"\\evil-host\share\evil.exe", None).is_err());
        assert!(allowlist.authorize("https://evil.example/app.exe", None).is_err());
        assert!(allowlist.authorize("file:///C:/Windows/notepad.exe", None).is_err());
        assert!(allowlist.authorize(r"C:\Program Files\Microsoft VS Code\..\Evil\evil.exe", None).is_err());

        // Reject argument injection against allowlisted apps
        assert!(allowlist
            .authorize(
                r"C:\Program Files\Microsoft VS Code\Code.exe",
                Some("--gpu-launcher=cmd.exe")
            )
            .is_err());
        assert!(allowlist
            .authorize(r"C:\Tools\devtool.exe", Some("--profile=evil"))
            .is_err());
        assert!(allowlist
            .authorize(
                r"C:\Program Files\Mozilla Firefox\firefox.exe",
                Some("--headless")
            )
            .is_err());

        // Accept normalized Win32, exact-arg shortcut, UWP/MSIX AUMIDs, and running apps
        let code = allowlist
            .authorize("c:/program files/microsoft vs code/code.exe", None)
            .unwrap();
        assert_eq!(code.launch_path, r"C:\Program Files\Microsoft VS Code\Code.exe");

        assert!(allowlist
            .authorize(r"C:\Tools\devtool.exe", Some("--profile=work"))
            .is_ok());
        assert!(allowlist
            .authorize(
                r"SHELL:APPSFOLDER\microsoft.windowscalculator_8wekyb3d8bbwe!app",
                None
            )
            .is_ok());
        assert!(allowlist
            .authorize(
                r"shell:AppsFolder\Microsoft.WindowsCamera_8wekyb3d8bbwe!App",
                None
            )
            .is_ok());
        assert!(allowlist
            .authorize(
                r"shell:AppsFolder\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
                None
            )
            .is_ok());
        assert!(allowlist
            .authorize(r"C:\Program Files\Mozilla Firefox\firefox.exe", None)
            .is_ok());

        // Pin sync rejects spoofed pins while keeping validated indexed and default pins
        let synced = allowlist.sync_validated_pins(&[
            WindowsPinnedApp {
                id: "pin-evil".into(),
                app_key: "cmd".into(),
                name: "Fake Cmd".into(),
                launch_path: r"C:\Windows\System32\cmd.exe".into(),
                args: Some("/c calc".into()),
                icon_base64: None,
            },
            WindowsPinnedApp {
                id: "pin-exp".into(),
                app_key: "explorer".into(),
                name: "File Explorer".into(),
                launch_path: "explorer.exe".into(),
                args: None,
                icon_base64: None,
            },
            WindowsPinnedApp {
                id: "pin-cam".into(),
                app_key: "windowscamera".into(),
                name: "Camera".into(),
                launch_path: r"shell:AppsFolder\Microsoft.WindowsCamera_8wekyb3d8bbwe!App".into(),
                args: None,
                icon_base64: None,
            },
        ]);
        assert_eq!(synced.len(), 2);
        assert!(allowlist.authorize("explorer.exe", None).is_ok());
        assert!(allowlist.authorize(r"C:\Windows\System32\cmd.exe", Some("/c calc")).is_err());
    }
}
