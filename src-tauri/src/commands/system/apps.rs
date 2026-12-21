use std::collections::{HashMap, HashSet};
use std::env;
use std::fs;
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use tauri::{AppHandle, Manager};
use windows::core::{w, Interface, BSTR, GUID, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, SIZE, WPARAM};
use windows::Win32::Graphics::Imaging::IWICImagingFactory;
use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_ALL, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};
use windows::Win32::UI::Shell::{
    ApplicationActivationManager, ExtractIconExW, IApplicationActivationManager, IShellItem,
    IShellItemImageFactory, IShellLinkW, SHCreateItemFromParsingName, SHGetFileInfoW,
    ShellExecuteW, ShellLink, AO_NONE, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SIIGBF_ICONONLY,
    SIIGBF_RESIZETOFIT, SLGP_RAWPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassLongPtrW, SendMessageTimeoutW, GCLP_HICON, GCLP_HICONSM, HICON, ICON_BIG, ICON_SMALL,
    ICON_SMALL2, SMTO_ABORTIFHUNG, SW_SHOWNORMAL, WM_GETICON,
};

use crate::models::{InstalledApp, RunningApp, WindowsPinnedApp};
use crate::os::wic::{hbitmap_to_png_data_uri_with_factory, hicon_to_png_data_uri, to_wide_null};

use super::stats::{collect_running_apps, trigger_apps_refresh};
use super::{
    expand_windows_env_vars, strip_windows_verbatim_prefix, wide_buf_to_string, AppsSharedState,
    OwnedBitmapGuard, OwnedIconGuard,
};

const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};
pub const ICON_CACHE_CAPACITY: usize = 128;
const DEFAULT_PINNED_BARE_EXES: &[&str] = &["explorer.exe", "powershell.exe", "notepad.exe"];
const SAFE_LAUNCHER_URI_SCHEMES: &[&str] = &["steam://", "com.epicgames.launcher://"];

#[derive(Debug, Clone)]
struct CachedIconEntry {
    value: Option<String>,
    last_used: u64,
}

/// Bounded in-memory LRU cache for PNG data URI app icons.
#[derive(Debug)]
pub struct BoundedIconCache {
    capacity: usize,
    tick: u64,
    entries: HashMap<String, CachedIconEntry>,
}

impl Default for BoundedIconCache {
    fn default() -> Self {
        Self::with_capacity(ICON_CACHE_CAPACITY)
    }
}

impl BoundedIconCache {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            tick: 0,
            entries: HashMap::new(),
        }
    }

    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.wrapping_add(1);
        self.tick
    }

    pub fn get(&mut self, key: &str) -> Option<&Option<String>> {
        let tick = self.next_tick();
        let entry = self.entries.get_mut(key)?;
        entry.last_used = tick;
        Some(&entry.value)
    }

    pub fn insert(&mut self, key: String, value: Option<String>) {
        let tick = self.next_tick();
        if !self.entries.contains_key(&key) && self.entries.len() >= self.capacity {
            if let Some(lru_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone())
            {
                self.entries.remove(&lru_key);
            }
        }
        self.entries.insert(
            key,
            CachedIconEntry {
                value,
                last_used: tick,
            },
        );
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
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
    LauncherUri {
        canonical_key: String,
        uri: String,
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

/// Validates safe game-launcher URIs parsed from trusted Start Menu `.url` files.
pub fn is_safe_launcher_uri(raw: &str) -> bool {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    let Some(scheme) = SAFE_LAUNCHER_URI_SCHEMES
        .iter()
        .find(|s| lower.starts_with(**s))
    else {
        return false;
    };
    let rest = &trimmed[scheme.len()..];
    if rest.is_empty() || rest.contains("..") {
        return false;
    }
    rest.bytes().all(|b| {
        b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'.' | b'_' | b'~' | b':' | b'/' | b'?' | b'=' | b'%' | b'&' | b'+' | b'-'
            )
    })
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

    if is_safe_launcher_uri(trimmed) {
        return Ok(NormalizedLaunchTarget::LauncherUri {
            canonical_key: trimmed.to_ascii_lowercase(),
            uri: trimmed.to_string(),
        });
    }

    if has_disallowed_shell_chars(trimmed, false) {
        return Err(format!(
            "Launch path contains disallowed characters: {trimmed}"
        ));
    }
    if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
        return Err(format!(
            "Network or verbatim paths are not allowed: {trimmed}"
        ));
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
        return Err(format!(
            "Path traversal is not allowed in launch path: {trimmed}"
        ));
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
        return Err(format!(
            "Launch path must be an absolute local path: {trimmed}"
        ));
    }
    if is_bare_exe && !clean_path.to_ascii_lowercase().ends_with(".exe") {
        return Err(format!(
            "Bare launch target must be an .exe filename: {trimmed}"
        ));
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
        return Err(String::from(
            "Launch arguments contain invalid control characters",
        ));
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
        existing
            .launch_path
            .eq_ignore_ascii_case(&entry.launch_path)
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
        NormalizedLaunchTarget::LauncherUri { canonical_key, uri } => {
            if norm_args.is_some() {
                return None;
            }
            let entry = AuthorizedLaunchEntry {
                launch_path: uri,
                args: None,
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
    map.get(key)?
        .iter()
        .find(|entry| args_match(entry.args.as_deref(), req_args))
        .cloned()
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

    pub fn sync_validated_pins(
        &mut self,
        requested: &[WindowsPinnedApp],
    ) -> Vec<AuthorizedLaunchEntry> {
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

    fn build_lookup_keys(norm_target: &NormalizedLaunchTarget) -> Vec<String> {
        match norm_target {
            NormalizedLaunchTarget::AppsFolder { canonical_key, .. }
            | NormalizedLaunchTarget::LauncherUri { canonical_key, .. } => {
                vec![canonical_key.clone()]
            }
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
                        let resolved_str =
                            strip_windows_verbatim_prefix(&resolved.to_string_lossy());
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
        }
    }

    /// Validates that `raw_path` belongs to an allowlisted app for safe read-only icon extraction.
    pub fn authorize_icon_path(&self, raw_path: &str) -> Option<String> {
        let norm_target = normalize_launch_target(raw_path).ok()?;
        let lookup_keys = Self::build_lookup_keys(&norm_target);
        for map in [
            &self.installed,
            &self.taskbar_pins,
            &self.pinned_apps,
            &self.running_apps,
        ] {
            for key in &lookup_keys {
                if let Some(entry) = map.get(key).and_then(|bucket| bucket.first()) {
                    return Some(entry.launch_path.clone());
                }
            }
        }
        None
    }

    pub fn authorize(
        &self,
        raw_path: &str,
        raw_args: Option<&str>,
    ) -> Result<AuthorizedLaunchEntry, String> {
        let norm_target = normalize_launch_target(raw_path)?;
        let norm_args = normalize_launch_args(raw_args)?;
        let req_args = norm_args.as_deref();

        if matches!(norm_target, NormalizedLaunchTarget::LauncherUri { .. }) && req_args.is_some() {
            return Err(String::from("Launcher URIs do not accept extra arguments"));
        }

        let lookup_keys = Self::build_lookup_keys(&norm_target);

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

pub(crate) fn extract_shell_icon_base64(path: &str) -> Option<String> {
    if let Some(aumid) = strip_apps_folder_prefix(path) {
        return extract_apps_folder_icon_base64(aumid);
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

pub(crate) fn get_or_extract_icon(
    cache_opt: Option<&Mutex<BoundedIconCache>>,
    hwnd: Option<HWND>,
    exe_path: Option<&str>,
) -> Option<String> {
    let cache_key = exe_path
        .filter(|p| !p.trim().is_empty())
        .map(|p| p.to_ascii_lowercase());

    if let (Some(cache), Some(key)) = (cache_opt, cache_key.as_ref()) {
        if let Ok(mut guard) = cache.lock() {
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

pub(crate) fn extract_icon_from_location(icon_path: &str, icon_index: i32) -> Option<String> {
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

pub(crate) struct ParsedLnkMetadata {
    pub pin: WindowsPinnedApp,
    pub icon_location: Option<(String, i32)>,
}

pub(crate) fn parse_taskbar_lnk_pin_ex(
    lnk_path: &Path,
    icon_cache: Option<&Mutex<BoundedIconCache>>,
    extract_icon: bool,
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
        let cached_icon = icon_cache.and_then(|cache| {
            cache
                .lock()
                .ok()
                .and_then(|mut g| g.get(&cache_key).cloned())
                .flatten()
        });

        cached_icon.or_else(|| {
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
                    guard.insert(cache_key, extracted.clone());
                }
            }
            extracted
        })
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

pub(crate) fn parse_taskbar_lnk_pin(
    lnk_path: &Path,
    icon_cache: Option<&Mutex<BoundedIconCache>>,
) -> Option<WindowsPinnedApp> {
    parse_taskbar_lnk_pin_ex(lnk_path, icon_cache, true).map(|meta| meta.pin)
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

fn resolve_validated_pins_path(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(config_dir) = app.path().app_config_dir() {
        return Some(config_dir.join("validated-pins.json"));
    }
    env::var_os("APPDATA").map(|dir| {
        PathBuf::from(dir)
            .join("LimzShell")
            .join("validated-pins.json")
    })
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
    fn strip_apps_folder_prefix_extracts_aumid_case_insensitively() {
        assert_eq!(
            strip_apps_folder_prefix(
                "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
            ),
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
        assert!(allowlist
            .authorize(r"C:\Windows\System32\cmd.exe", None)
            .is_err());
        assert!(allowlist.authorize("powershell.exe", None).is_err());
        assert!(allowlist
            .authorize("powershell.exe", Some("-Command calc"))
            .is_err());
        assert!(allowlist.authorize(r"C:\Temp\unindexed.exe", None).is_err());
        assert!(allowlist.authorize(r"C:\Temp\payload.bat", None).is_err());
        assert!(allowlist.authorize(r"C:\Temp\payload.ps1", None).is_err());
        assert!(allowlist
            .authorize(r"\\evil-host\share\evil.exe", None)
            .is_err());
        assert!(allowlist
            .authorize("https://evil.example/app.exe", None)
            .is_err());
        assert!(allowlist
            .authorize("file:///C:/Windows/notepad.exe", None)
            .is_err());
        assert!(allowlist
            .authorize(r"C:\Program Files\Microsoft VS Code\..\Evil\evil.exe", None)
            .is_err());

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
        assert_eq!(
            code.launch_path,
            r"C:\Program Files\Microsoft VS Code\Code.exe"
        );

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
        assert!(allowlist
            .authorize(r"C:\Windows\System32\cmd.exe", Some("/c calc"))
            .is_err());
    }

    #[test]
    fn launch_allowlist_supports_legit_apps_and_indexed_launcher_uris() {
        let mut allowlist = LaunchAllowlist::default();
        allowlist.replace_installed_apps(&[
            InstalledApp {
                id: "app-revo".into(),
                name: "Revo Uninstaller".into(),
                launch_path: r"C:\Program Files\VS Revo Group\Revo Uninstaller\RevoUnin.exe".into(),
                args: None,
                icon_base64: None,
                source: "startMenu".into(),
            },
            InstalledApp {
                id: "app-dell".into(),
                name: "Dell SupportAssist".into(),
                launch_path: r"C:\Program Files\Dell\SupportAssistAgent\SupportAssist.exe".into(),
                args: None,
                icon_base64: None,
                source: "appPaths".into(),
            },
            InstalledApp {
                id: "app-steam".into(),
                name: "Counter-Strike 2".into(),
                launch_path: "steam://rungameid/730".into(),
                args: None,
                icon_base64: None,
                source: "startMenuUrl".into(),
            },
            InstalledApp {
                id: "app-epic".into(),
                name: "Fortnite".into(),
                launch_path: "com.epicgames.launcher://apps/fn?action=launch&silent=true".into(),
                args: None,
                icon_base64: None,
                source: "startMenuUrl".into(),
            },
        ]);

        assert!(allowlist
            .authorize(
                r"C:\Program Files\VS Revo Group\Revo Uninstaller\RevoUnin.exe",
                None
            )
            .is_ok());
        assert!(allowlist
            .authorize(
                r"C:\Program Files\Dell\SupportAssistAgent\SupportAssist.exe",
                None
            )
            .is_ok());
        assert!(allowlist.authorize("steam://rungameid/730", None).is_ok());
        assert!(allowlist.authorize("STEAM://RUNGAMEID/730", None).is_ok());
        assert!(allowlist
            .authorize(
                "com.epicgames.launcher://apps/fn?action=launch&silent=true",
                None
            )
            .is_ok());

        // Reject unindexed launcher URIs, extra args on launcher URIs, and unsafe schemes.
        assert!(allowlist.authorize("steam://rungameid/999", None).is_err());
        assert!(allowlist
            .authorize("steam://rungameid/730", Some("--override"))
            .is_err());
        assert!(allowlist
            .authorize("steam://rungameid/730;calc", None)
            .is_err());
        assert!(allowlist.authorize("javascript:alert(1)", None).is_err());
        assert!(allowlist.authorize(r"C:\Temp\random.exe", None).is_err());
    }

    #[test]
    fn bounded_icon_cache_evicts_least_recently_used_entry_and_respects_capacity() {
        let mut cache = BoundedIconCache::with_capacity(3);
        cache.insert("a".into(), Some("icon-a".into()));
        cache.insert("b".into(), Some("icon-b".into()));
        cache.insert("c".into(), Some("icon-c".into()));

        // Access "a" so "b" becomes least recently used.
        assert_eq!(cache.get("a"), Some(&Some("icon-a".to_string())));

        cache.insert("d".into(), Some("icon-d".into()));
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.get("b"), None);
        assert_eq!(cache.get("a"), Some(&Some("icon-a".to_string())));
        assert_eq!(cache.get("c"), Some(&Some("icon-c".to_string())));
        assert_eq!(cache.get("d"), Some(&Some("icon-d".to_string())));

        // Updating existing entry keeps length unchanged.
        cache.insert("c".into(), Some("icon-c-v2".into()));
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.get("c"), Some(&Some("icon-c-v2".to_string())));
    }

    #[test]
    fn launch_allowlist_icon_path_authorizes_indexed_apps_and_rejects_arbitrary_paths() {
        let mut allowlist = LaunchAllowlist::default();
        allowlist.replace_installed_apps(&[
            InstalledApp {
                id: "app-0".into(),
                name: "Dev Tool".into(),
                launch_path: r"C:\Tools\devtool.exe".into(),
                args: Some("--profile=work".into()),
                icon_base64: None,
                source: "startMenu".into(),
            },
            InstalledApp {
                id: "app-1".into(),
                name: "Calculator".into(),
                launch_path: r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
                    .into(),
                args: None,
                icon_base64: None,
                source: "appsFolder".into(),
            },
            InstalledApp {
                id: "app-2".into(),
                name: "Counter-Strike 2".into(),
                launch_path: "steam://rungameid/730".into(),
                args: None,
                icon_base64: None,
                source: "startMenuUrl".into(),
            },
        ]);

        // Authorized even when shortcut has args, or is AppsFolder / safe launcher URI.
        assert_eq!(
            allowlist
                .authorize_icon_path("c:/tools/devtool.exe")
                .as_deref(),
            Some(r"C:\Tools\devtool.exe")
        );
        assert!(allowlist
            .authorize_icon_path(r"SHELL:APPSFOLDER\microsoft.windowscalculator_8wekyb3d8bbwe!app")
            .is_some());
        assert_eq!(
            allowlist
                .authorize_icon_path("STEAM://RUNGAMEID/730")
                .as_deref(),
            Some("steam://rungameid/730")
        );

        // Rejects arbitrary executables, UNC shares, traversal, scripts, and unindexed URIs.
        assert!(allowlist
            .authorize_icon_path(r"C:\Windows\System32\cmd.exe")
            .is_none());
        assert!(allowlist
            .authorize_icon_path(r"\\evil-host\share\secret.exe")
            .is_none());
        assert!(allowlist
            .authorize_icon_path(r"C:\Tools\..\Windows\notepad.exe")
            .is_none());
        assert!(allowlist
            .authorize_icon_path("https://evil.example/icon.png")
            .is_none());
        assert!(allowlist
            .authorize_icon_path("steam://rungameid/999")
            .is_none());
        assert!(allowlist.authorize_icon_path("   ").is_none());
    }
}
