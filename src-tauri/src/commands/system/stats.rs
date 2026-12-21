use std::collections::HashMap;
use std::mem::size_of;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;
use windows::core::PWSTR;
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, EnumChildWindows, EnumWindows, GetClassNameW,
    GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PostMessageW,
    SetForegroundWindow, ShowWindow, ASFW_ANY, GWL_EXSTYLE, GW_OWNER, SW_MINIMIZE, SW_RESTORE,
    SW_SHOW, WM_CLOSE, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};

#[cfg(test)]
use crate::models::ProcessUsage;
use crate::models::{AppResourceUsage, RunningApp, SystemStats, WindowInfo};

use super::apps::{get_or_extract_icon, normalize_app_key, BoundedIconCache};
use super::{AppsSharedState, HandleGuard};

pub const RUNNING_APPS_CHANGED_EVENT: &str = "running-apps-changed";
const APPS_POLL_INTERVAL_MS: u64 = 1500;
const PROCESS_TABLE_IDLE_COOLDOWN: Duration = Duration::from_secs(10);

/// Decides whether the lazy `sysinfo::System` process table should be dropped after idle cooldown.
pub fn should_release_process_table(
    has_process_table: bool,
    include_processes: bool,
    last_used_at: Option<Instant>,
    now: Instant,
    cooldown: Duration,
) -> bool {
    if !has_process_table || include_processes {
        return false;
    }
    match last_used_at {
        None => true,
        Some(ts) => now.saturating_duration_since(ts) >= cooldown,
    }
}

struct SystemMetricsInner {
    sys: System,
    proc_sys: Option<System>,
    last_proc_query_at: Option<Instant>,
}

impl SystemMetricsInner {
    fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        Self {
            sys,
            proc_sys: None,
            last_proc_query_at: None,
        }
    }

    fn sample(
        &mut self,
        include_processes: bool,
        now: Instant,
    ) -> (f32, u64, u64, f32, Vec<ProcessSample>) {
        self.sys.refresh_memory();
        self.sys.refresh_cpu_usage();

        let samples = if include_processes {
            let proc_sys = self.proc_sys.get_or_insert_with(System::new);
            proc_sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_cpu().with_memory(),
            );
            self.last_proc_query_at = Some(now);

            let cpu_count = self.sys.cpus().len().max(1) as f32;
            proc_sys
                .processes()
                .iter()
                .map(|(pid, proc_info)| ProcessSample {
                    pid: pid.as_u32(),
                    name: proc_info.name().to_string_lossy().into_owned(),
                    cpu_percent: (proc_info.cpu_usage() / cpu_count).max(0.0),
                    memory_bytes: proc_info.memory(),
                })
                .collect()
        } else {
            if should_release_process_table(
                self.proc_sys.is_some(),
                false,
                self.last_proc_query_at,
                now,
                PROCESS_TABLE_IDLE_COOLDOWN,
            ) {
                self.proc_sys = None;
                self.last_proc_query_at = None;
            }
            Vec::new()
        };

        let memory_total_mb = self.sys.total_memory() / (1024 * 1024);
        let memory_used_mb = self.sys.used_memory() / (1024 * 1024);
        let memory_usage_percent = if memory_total_mb > 0 {
            (memory_used_mb as f32 / memory_total_mb as f32) * 100.0
        } else {
            0.0
        };

        (
            self.sys.global_cpu_usage(),
            memory_used_mb,
            memory_total_mb,
            memory_usage_percent,
            samples,
        )
    }
}

pub struct SystemSharedState {
    inner: Mutex<SystemMetricsInner>,
}

impl Default for SystemSharedState {
    fn default() -> Self {
        Self {
            inner: Mutex::new(SystemMetricsInner::new()),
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
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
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

pub(super) fn collect_running_apps(app: Option<&AppHandle>) -> Vec<RunningApp> {
    struct EnumContext<'a> {
        current_pid: u32,
        foreground: HWND,
        icon_cache: Option<&'a Mutex<BoundedIconCache>>,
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

/// Enumerates visible windows in Z-order with optional foreground handle promoted to slot 0.
pub(crate) fn collect_running_apps_ordered(
    app: Option<&AppHandle>,
    preferred_fg: Option<isize>,
) -> Vec<RunningApp> {
    let apps = collect_running_apps(app);
    order_windows_mru(apps, preferred_fg)
}

pub(super) fn trigger_apps_refresh(app: &AppHandle) {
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
        let (
            cpu_usage_percent,
            memory_used_mb,
            memory_total_mb,
            memory_usage_percent,
            process_samples,
        ) = {
            let mut inner = state
                .inner
                .lock()
                .map_err(|_| String::from("System state lock poisoned"))?;
            inner.sample(include_procs, Instant::now())
        };

        let running_apps = if include_procs {
            let open_apps = collect_running_apps(Some(&app));
            aggregate_running_app_usage(&open_apps, &process_samples)
        } else {
            Vec::new()
        };

        Ok(SystemStats {
            cpu_usage_percent,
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
            true, 0, true, 0, false, "Dialog", "Owned"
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
            true, 0, false, 0, false, "Notepad", "   "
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
        assert_eq!(
            ordered.iter().map(|a| a.hwnd).collect::<Vec<_>>(),
            vec![30, 10, 20]
        );
        assert!(ordered[0].is_focused);
        assert!(!ordered[1].is_focused);
    }

    #[test]
    fn format_clean_app_name_normalizes_known_apps_titles_and_fallbacks() {
        assert_eq!(
            format_clean_app_name(
                "chrome",
                Some("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"),
                Some("Docs - Google Chrome")
            ),
            "Google Chrome"
        );
        assert_eq!(
            format_clean_app_name(
                "antigravity",
                Some("C:\\Antigravity.exe"),
                Some("main.rs - LimzShell - Antigravity")
            ),
            "Antigravity"
        );
        assert_eq!(
            format_clean_app_name(
                "obsidian",
                Some("C:\\Obsidian.exe"),
                Some("Notes - Obsidian v1.6")
            ),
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
            ProcessSample {
                pid: 10,
                name: "chrome.exe".into(),
                cpu_percent: 2.0,
                memory_bytes: 600 * 1024 * 1024,
            },
            ProcessSample {
                pid: 11,
                name: "chrome.exe".into(),
                cpu_percent: 1.5,
                memory_bytes: 424 * 1024 * 1024,
            },
            ProcessSample {
                pid: 12,
                name: "chrome.exe".into(),
                cpu_percent: 0.5,
                memory_bytes: 512 * 1024,
            },
            ProcessSample {
                pid: 20,
                name: "Code.exe".into(),
                cpu_percent: 3.1,
                memory_bytes: 1800 * 1024 * 1024,
            },
            ProcessSample {
                pid: 21,
                name: "Code.exe".into(),
                cpu_percent: 0.9,
                memory_bytes: 300 * 1024 * 1024,
            },
            // Background service with no open window must be excluded
            ProcessSample {
                pid: 30,
                name: "svchost.exe".into(),
                cpu_percent: 8.0,
                memory_bytes: 900 * 1024 * 1024,
            },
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
        assert_eq!(
            grouped[1].icon_base64.as_deref(),
            Some("data:image/png;base64,chrome")
        );
    }

    #[test]
    fn should_release_process_table_respects_active_flag_and_idle_cooldown() {
        let t0 = Instant::now();
        let cooldown = Duration::from_secs(10);

        // Not allocated -> never needs release
        assert!(!should_release_process_table(
            false,
            false,
            Some(t0),
            t0 + Duration::from_secs(30),
            cooldown
        ));
        // Actively querying processes -> keep table
        assert!(!should_release_process_table(
            true,
            true,
            Some(t0),
            t0 + Duration::from_secs(30),
            cooldown
        ));
        // Idle within cooldown -> keep warm
        assert!(!should_release_process_table(
            true,
            false,
            Some(t0),
            t0 + Duration::from_secs(9),
            cooldown
        ));
        // Idle at/past cooldown -> release
        assert!(should_release_process_table(
            true,
            false,
            Some(t0),
            t0 + Duration::from_secs(10),
            cooldown
        ));
        // Missing timestamp -> release defensively
        assert!(should_release_process_table(
            true, false, None, t0, cooldown
        ));
    }

    #[test]
    fn system_metrics_inner_releases_idle_process_table_without_disturbing_cpu_or_memory() {
        let mut metrics = SystemMetricsInner::new();
        assert!(metrics.proc_sys.is_none());
        assert!(metrics.sys.processes().is_empty());

        let t0 = Instant::now();
        let (cpu_active, mem_used, mem_total, mem_pct, samples) = metrics.sample(true, t0);
        assert!(metrics.proc_sys.is_some());
        assert!(metrics.sys.processes().is_empty());
        assert!(!samples.is_empty());
        assert!(mem_total > 0);
        assert!(mem_used <= mem_total);
        assert!(cpu_active.is_finite() && cpu_active >= 0.0);
        assert!(mem_pct.is_finite() && (0.0..=100.0).contains(&mem_pct));

        // Idle within cooldown keeps process table warm.
        let (_, _, _, _, idle_warm_samples) = metrics.sample(false, t0 + Duration::from_secs(4));
        assert!(idle_warm_samples.is_empty());
        assert!(metrics.proc_sys.is_some());

        // Idle past cooldown releases process table completely while CPU/RAM remain valid.
        let (cpu_after, mem_used_after, mem_total_after, _, idle_released_samples) = metrics
            .sample(
                false,
                t0 + PROCESS_TABLE_IDLE_COOLDOWN + Duration::from_secs(1),
            );
        assert!(idle_released_samples.is_empty());
        assert!(metrics.proc_sys.is_none());
        assert!(metrics.sys.processes().is_empty());
        assert_eq!(mem_total_after, mem_total);
        assert!(mem_used_after > 0);
        assert!(cpu_after.is_finite() && cpu_after >= 0.0);

        // Re-opening System Monitor cleanly rebuilds process table.
        let (_, _, _, _, reopened_samples) = metrics.sample(
            true,
            t0 + PROCESS_TABLE_IDLE_COOLDOWN + Duration::from_secs(2),
        );
        assert!(metrics.proc_sys.is_some());
        assert!(!reopened_samples.is_empty());
    }
}
