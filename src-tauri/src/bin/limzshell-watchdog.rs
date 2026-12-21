#![windows_subsystem = "windows"]

use std::ffi::c_void;
use std::fs;
use std::mem::size_of;
use std::path::{Path, PathBuf};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};
use windows::Win32::Graphics::Gdi::{SetWindowRgn, HRGN};
use windows::Win32::System::Threading::{
    OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetClassNameW, GetWindowTextW, IsWindow, SetWindowPos, ShowWindow,
    ShowWindowAsync, SystemParametersInfoW, SPIF_SENDCHANGE, SPI_SETWORKAREA, SWP_ASYNCWINDOWPOS,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_SHOW, SW_SHOWNA,
};

const OFFSCREEN_THRESHOLD: i32 = -10000;

#[derive(Debug, Clone, PartialEq, Eq)]
struct WatchdogConfig {
    pid: u32,
    work_area: Option<RECT>,
    work_area_state_path: Option<PathBuf>,
    flyout_state_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CloakedFlyoutEntry {
    hwnd_raw: isize,
    orig_left: i32,
    orig_top: i32,
    orig_was_visible: bool,
    is_toast: bool,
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

fn parse_work_area_rect(raw: &str) -> Option<RECT> {
    let mut parts = raw.split(',');
    let left: i32 = parts.next()?.trim().parse().ok()?;
    let top: i32 = parts.next()?.trim().parse().ok()?;
    let right: i32 = parts.next()?.trim().parse().ok()?;
    let bottom: i32 = parts.next()?.trim().parse().ok()?;
    if parts.next().is_some() || right <= left || bottom <= top {
        return None;
    }
    Some(RECT {
        left,
        top,
        right,
        bottom,
    })
}

fn parse_non_empty_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

fn parse_watchdog_args<I, S>(args: I) -> Option<WatchdogConfig>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut pid: Option<u32> = None;
    let mut work_area: Option<RECT> = None;
    let mut work_area_state_path: Option<PathBuf> = None;
    let mut flyout_state_path: Option<PathBuf> = None;
    let mut iter = args.into_iter().skip(1);

    while let Some(arg) = iter.next() {
        let s = arg.as_ref();
        if s == "--pid" {
            if let Some(val) = iter.next() {
                pid = val.as_ref().trim().parse::<u32>().ok().filter(|&p| p > 0);
            }
        } else if let Some(val) = s.strip_prefix("--pid=") {
            pid = val.trim().parse::<u32>().ok().filter(|&p| p > 0);
        } else if s == "--work-area" {
            if let Some(val) = iter.next() {
                work_area = parse_work_area_rect(val.as_ref());
            }
        } else if let Some(val) = s.strip_prefix("--work-area=") {
            work_area = parse_work_area_rect(val);
        } else if s == "--work-area-state" {
            if let Some(val) = iter.next() {
                work_area_state_path = parse_non_empty_path(val.as_ref());
            }
        } else if let Some(val) = s.strip_prefix("--work-area-state=") {
            work_area_state_path = parse_non_empty_path(val);
        } else if s == "--flyout-state" {
            if let Some(val) = iter.next() {
                flyout_state_path = parse_non_empty_path(val.as_ref());
            }
        } else if let Some(val) = s.strip_prefix("--flyout-state=") {
            flyout_state_path = parse_non_empty_path(val);
        }
    }

    pid.map(|pid| WatchdogConfig {
        pid,
        work_area,
        work_area_state_path,
        flyout_state_path,
    })
}

fn parse_flag_bit(raw: &str) -> Option<bool> {
    match raw.trim() {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

fn parse_cloaked_flyout_state(raw: &str) -> Vec<CloakedFlyoutEntry> {
    let mut entries = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split(',');
        let Some(hwnd_raw) = parts
            .next()
            .and_then(|v| v.trim().parse::<isize>().ok())
            .filter(|&h| h != 0)
        else {
            continue;
        };
        let Some(orig_left) = parts.next().and_then(|v| v.trim().parse::<i32>().ok()) else {
            continue;
        };
        let Some(orig_top) = parts.next().and_then(|v| v.trim().parse::<i32>().ok()) else {
            continue;
        };
        let Some(orig_was_visible) = parts.next().and_then(parse_flag_bit) else {
            continue;
        };
        let Some(is_toast) = parts.next().and_then(parse_flag_bit) else {
            continue;
        };
        if parts.next().is_some() {
            continue;
        }
        entries.push(CloakedFlyoutEntry {
            hwnd_raw,
            orig_left,
            orig_top,
            orig_was_visible,
            is_toast,
        });
    }
    entries
}

fn is_safe_flyout_restore_target(class_name: &str, title: &str) -> bool {
    let class_allowed = matches!(
        class_name,
        "Windows.UI.Core.CoreWindow"
            | "Xaml_WindowedPopupClass"
            | "XamlExplorerHostIslandWindow"
            | "TopLevelWindowForOverflowXamlIsland"
    );
    if !class_allowed {
        return false;
    }

    let lower = title.to_ascii_lowercase();
    let excluded = lower == "windows shell experience host"
        || lower.contains("notification center")
        || lower.contains("action center")
        || lower.contains("quick settings")
        || lower.contains("control center")
        || lower == "calendar"
        || lower.contains("task switching")
        || lower.contains("desktopwindowxaml")
        || lower == "start"
        || lower == "search";

    !excluded
}

fn read_window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn read_window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn restore_cloaked_flyouts_from_file(path: &Path) {
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    let entries = parse_cloaked_flyout_state(&raw);
    for entry in entries {
        let hwnd = HWND(entry.hwnd_raw as *mut c_void);
        if !unsafe { IsWindow(hwnd).as_bool() } {
            continue;
        }
        let class_name = read_window_class(hwnd);
        let title = read_window_title(hwnd);
        if !is_safe_flyout_restore_target(&class_name, &title) {
            continue;
        }

        unsafe {
            let _ = SetWindowRgn(hwnd, HRGN::default(), true);
            if entry.orig_left > OFFSCREEN_THRESHOLD && entry.orig_top > OFFSCREEN_THRESHOLD {
                let _ = SetWindowPos(
                    hwnd,
                    HWND::default(),
                    entry.orig_left,
                    entry.orig_top,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
                );
            }
            let uncloak: u32 = 0;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_CLOAK,
                (&uncloak as *const u32).cast::<c_void>(),
                size_of::<u32>() as u32,
            );
            if entry.is_toast && entry.orig_was_visible {
                let _ = ShowWindowAsync(hwnd, SW_SHOWNA);
            }
        }
    }
    let _ = fs::remove_file(path);
}

fn restore_taskbar_windows() {
    for class_name in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut after = HWND::default();
        for _ in 0..32 {
            let found =
                unsafe { FindWindowExW(HWND::default(), after, class_name, PCWSTR::null()) };
            match found {
                Ok(hwnd) if !hwnd.0.is_null() => {
                    unsafe {
                        let _ = ShowWindow(hwnd, SW_SHOW);
                    }
                    after = hwnd;
                }
                _ => break,
            }
        }
    }
}

fn parse_work_area_state(raw: &str) -> Vec<RECT> {
    raw.lines()
        .filter_map(|line| parse_work_area_rect(line.trim()))
        .collect()
}

fn restore_work_areas_from_file(path: &Path) -> bool {
    let Ok(raw) = fs::read_to_string(path) else {
        return false;
    };
    let rects = parse_work_area_state(&raw);
    for rect in &rects {
        restore_work_area(*rect);
    }
    let _ = fs::remove_file(path);
    !rects.is_empty()
}

fn restore_work_area(mut rect: RECT) {
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_SETWORKAREA,
            0,
            Some((&mut rect as *mut RECT).cast::<c_void>()),
            SPIF_SENDCHANGE,
        );
    }
}

fn main() {
    let Some(cfg) = parse_watchdog_args(std::env::args()) else {
        std::process::exit(1);
    };

    if let Ok(handle) = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, cfg.pid) } {
        if !handle.is_invalid() {
            let _guard = HandleGuard(handle);
            unsafe {
                let _ = WaitForSingleObject(handle, INFINITE);
            }
        }
    }

    restore_taskbar_windows();
    let restored_from_state = cfg
        .work_area_state_path
        .as_deref()
        .map(restore_work_areas_from_file)
        .unwrap_or(false);
    if !restored_from_state {
        if let Some(rect) = cfg.work_area {
            restore_work_area(rect);
        }
    }
    if let Some(ref state_path) = cfg.flyout_state_path {
        restore_cloaked_flyouts_from_file(state_path);
    }
    std::process::exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_watchdog_args_parses_pid_and_optional_work_area() {
        let cfg = parse_watchdog_args([
            "limzshell-watchdog.exe",
            "--pid",
            "4242",
            "--work-area",
            "0,0,1920,1032",
        ])
        .expect("should parse pid and work-area");
        assert_eq!(cfg.pid, 4242);
        assert_eq!(
            cfg.work_area,
            Some(RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1032,
            })
        );

        let equals_cfg = parse_watchdog_args([
            "limzshell-watchdog.exe",
            "--pid=777",
            "--work-area=-1920,0,0,1040",
        ])
        .expect("should parse --flag=value syntax");
        assert_eq!(equals_cfg.pid, 777);
        assert_eq!(
            equals_cfg.work_area,
            Some(RECT {
                left: -1920,
                top: 0,
                right: 0,
                bottom: 1040,
            })
        );

        let pid_only = parse_watchdog_args(["limzshell-watchdog.exe", "--pid", "99"])
            .expect("should allow omitted work-area");
        assert_eq!(pid_only.pid, 99);
        assert_eq!(pid_only.work_area, None);
    }

    #[test]
    fn parse_watchdog_args_rejects_missing_or_invalid_inputs() {
        assert!(parse_watchdog_args(["limzshell-watchdog.exe"]).is_none());
        assert!(parse_watchdog_args(["limzshell-watchdog.exe", "--pid", "0"]).is_none());
        assert!(parse_watchdog_args(["limzshell-watchdog.exe", "--pid", "abc"]).is_none());

        let bad_rect = parse_watchdog_args([
            "limzshell-watchdog.exe",
            "--pid",
            "123",
            "--work-area",
            "100,100,100,200",
        ])
        .expect("pid stays valid even if work-area rect is invalid");
        assert_eq!(bad_rect.pid, 123);
        assert_eq!(bad_rect.work_area, None);
    }

    #[test]
    fn parse_watchdog_args_parses_optional_flyout_state_path() {
        let cfg = parse_watchdog_args([
            "limzshell-watchdog.exe",
            "--pid",
            "512",
            "--flyout-state",
            "C:\\Users\\Test\\AppData\\Local\\LimzShell\\cloaked-flyouts.state",
        ])
        .expect("should parse --flyout-state");
        assert_eq!(
            cfg.flyout_state_path,
            Some(PathBuf::from(
                "C:\\Users\\Test\\AppData\\Local\\LimzShell\\cloaked-flyouts.state"
            ))
        );

        let equals_cfg = parse_watchdog_args([
            "limzshell-watchdog.exe",
            "--pid=512",
            "--flyout-state=C:\\Temp\\flyouts.state",
        ])
        .expect("should parse --flyout-state=value");
        assert_eq!(
            equals_cfg.flyout_state_path,
            Some(PathBuf::from("C:\\Temp\\flyouts.state"))
        );

        let empty_cfg =
            parse_watchdog_args(["limzshell-watchdog.exe", "--pid=512", "--flyout-state="])
                .expect("empty flyout-state should be ignored");
        assert_eq!(empty_cfg.flyout_state_path, None);
    }

    #[test]
    fn parse_watchdog_args_parses_optional_work_area_state_path() {
        let cfg = parse_watchdog_args([
            "limzshell-watchdog.exe",
            "--pid",
            "512",
            "--work-area-state",
            "C:\\Users\\Test\\AppData\\Local\\LimzShell\\work-areas.state",
        ])
        .expect("should parse --work-area-state");
        assert_eq!(
            cfg.work_area_state_path,
            Some(PathBuf::from(
                "C:\\Users\\Test\\AppData\\Local\\LimzShell\\work-areas.state"
            ))
        );

        let equals_cfg = parse_watchdog_args([
            "limzshell-watchdog.exe",
            "--pid=512",
            "--work-area-state=C:\\Temp\\work-areas.state",
        ])
        .expect("should parse --work-area-state=value");
        assert_eq!(
            equals_cfg.work_area_state_path,
            Some(PathBuf::from("C:\\Temp\\work-areas.state"))
        );

        let empty_cfg =
            parse_watchdog_args(["limzshell-watchdog.exe", "--pid=512", "--work-area-state="])
                .expect("empty work-area-state should be ignored");
        assert_eq!(empty_cfg.work_area_state_path, None);
    }

    #[test]
    fn parse_work_area_state_parses_multiple_monitors_and_skips_invalid_lines() {
        let raw = "\n0,0,1920,1032\n-2560,0,0,1400\n100,100,100,200\nbad,line\n1920,0,3840,1040\n";
        let rects = parse_work_area_state(raw);
        assert_eq!(
            rects,
            vec![
                RECT {
                    left: 0,
                    top: 0,
                    right: 1920,
                    bottom: 1032,
                },
                RECT {
                    left: -2560,
                    top: 0,
                    right: 0,
                    bottom: 1400,
                },
                RECT {
                    left: 1920,
                    top: 0,
                    right: 3840,
                    bottom: 1040,
                },
            ]
        );
    }

    #[test]
    fn parse_cloaked_flyout_state_parses_valid_entries_and_skips_malformed_lines() {
        let raw =
            "\n12345,1425,870,1,1\n67890,814,1003,1,0\n0,100,100,1,1\nbad,line\n99999,10,20,2,0\n";
        let entries = parse_cloaked_flyout_state(raw);
        assert_eq!(
            entries,
            vec![
                CloakedFlyoutEntry {
                    hwnd_raw: 12345,
                    orig_left: 1425,
                    orig_top: 870,
                    orig_was_visible: true,
                    is_toast: true,
                },
                CloakedFlyoutEntry {
                    hwnd_raw: 67890,
                    orig_left: 814,
                    orig_top: 1003,
                    orig_was_visible: true,
                    is_toast: false,
                },
            ]
        );
    }

    #[test]
    fn is_safe_flyout_restore_target_only_allows_flyout_classes_and_excludes_interactive_shells() {
        assert!(is_safe_flyout_restore_target(
            "Windows.UI.Core.CoreWindow",
            "New notification"
        ));
        assert!(is_safe_flyout_restore_target(
            "XamlExplorerHostIslandWindow",
            ""
        ));
        assert!(is_safe_flyout_restore_target(
            "Xaml_WindowedPopupClass",
            "Pemberitahuan baru"
        ));
        assert!(is_safe_flyout_restore_target(
            "TopLevelWindowForOverflowXamlIsland",
            ""
        ));

        // Unrelated UWP/Win32 classes must never be touched
        assert!(!is_safe_flyout_restore_target(
            "ApplicationFrameWindow",
            "Settings"
        ));
        assert!(!is_safe_flyout_restore_target("Notepad", ""));

        // Interactive shell flyouts must never be touched
        assert!(!is_safe_flyout_restore_target(
            "Windows.UI.Core.CoreWindow",
            "Windows Shell Experience Host"
        ));
        assert!(!is_safe_flyout_restore_target(
            "Windows.UI.Core.CoreWindow",
            "Quick settings"
        ));
        assert!(!is_safe_flyout_restore_target(
            "Windows.UI.Core.CoreWindow",
            "Calendar"
        ));
        assert!(!is_safe_flyout_restore_target(
            "XamlExplorerHostIslandWindow",
            "Task Switching"
        ));
        assert!(!is_safe_flyout_restore_target(
            "Windows.UI.Core.CoreWindow",
            "Start"
        ));
    }
}
