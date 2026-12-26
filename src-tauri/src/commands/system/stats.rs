use std::mem::size_of;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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

pub use limzshell_core::services::stats::{
    aggregate_running_app_usage, format_clean_app_name, should_release_process_table,
    ProcessSample, SystemMetricsInner, SystemSharedState, PROCESS_TABLE_IDLE_COOLDOWN,
};

use crate::models::{RunningApp, SystemStats, WindowInfo};

use super::apps::{get_or_extract_icon, normalize_app_key, BoundedIconCache};
use super::{AppsSharedState, HandleGuard};

pub const RUNNING_APPS_CHANGED_EVENT: &str = "running-apps-changed";
const APPS_POLL_INTERVAL_MS: u64 = 1500;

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

/// Collects CPU, memory, uptime, and optionally per-app resource usage via `limzshell-core`.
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
        let sample = state.sample_metrics(include_procs, Instant::now())?;

        let running_apps = if include_procs {
            let open_apps = collect_running_apps(Some(&app));
            aggregate_running_app_usage(&open_apps, &sample.process_samples)
        } else {
            Vec::new()
        };

        Ok(SystemStats {
            cpu_usage_percent: sample.cpu_usage_percent,
            memory_used_mb: sample.memory_used_mb,
            memory_total_mb: sample.memory_total_mb,
            memory_usage_percent: sample.memory_usage_percent,
            uptime_secs: sample.uptime_secs,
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
}
