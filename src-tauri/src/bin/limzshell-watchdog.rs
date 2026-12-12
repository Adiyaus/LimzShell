#![windows_subsystem = "windows"]

use std::ffi::c_void;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, RECT};
use windows::Win32::System::Threading::{
    OpenProcess, WaitForSingleObject, INFINITE, PROCESS_SYNCHRONIZE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, ShowWindow, SystemParametersInfoW, SPIF_SENDCHANGE, SPI_SETWORKAREA, SW_SHOW,
};
use windows::core::{w, PCWSTR};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct WatchdogConfig {
    pid: u32,
    work_area: Option<RECT>,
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

fn parse_watchdog_args<I, S>(args: I) -> Option<WatchdogConfig>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut pid: Option<u32> = None;
    let mut work_area: Option<RECT> = None;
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
        }
    }

    pid.map(|pid| WatchdogConfig { pid, work_area })
}

fn restore_taskbar_windows() {
    for class_name in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut after = HWND::default();
        for _ in 0..32 {
            let found = unsafe { FindWindowExW(HWND::default(), after, class_name, PCWSTR::null()) };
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
    if let Some(rect) = cfg.work_area {
        restore_work_area(rect);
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
}
