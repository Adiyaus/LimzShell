use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tokio::sync::Notify;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP, HGDIOBJ};
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};

use crate::models::RunningApp;
use crate::os::wic::to_wide_null;

pub mod allowlist;
pub mod apps;
pub mod autostart;
mod autostart_task;
pub mod customization;
pub mod icon_cache;
pub mod stats;
mod win32_icons;

pub(crate) use allowlist::update_installed_apps_allowlist;
pub use allowlist::*;

pub use apps::*;
pub use icon_cache::*;
pub(crate) use win32_icons::{
    extract_icon_from_location_png_bytes, extract_shell_icon_png_bytes,
    extract_shell_item_image_png_bytes, parse_taskbar_lnk_pin_ex, resolve_app_icon_for_exe,
};

pub use autostart::*;
pub(crate) use autostart::{auto_heal_autostart_on_launch, log_autostart_error};

pub use customization::*;

pub use stats::*;
pub(crate) use stats::{
    activate_window_hwnd, collect_running_apps_ordered, read_window_title, resolve_process_exe_path,
};

#[derive(Default)]
pub struct AppsSharedState {
    pub(crate) icon_cache: Mutex<BoundedIconCache>,
    pub(super) last_apps: Mutex<Vec<RunningApp>>,
    pub(super) refresh_notify: Arc<Notify>,
    pub(crate) launch_allowlist: Mutex<LaunchAllowlist>,
    pub(super) validated_pins_path: Mutex<Option<PathBuf>>,
}

pub(super) struct HandleGuard(pub(super) HANDLE);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

pub(super) struct OwnedIconGuard(pub(super) HICON);

impl Drop for OwnedIconGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DestroyIcon(self.0);
            }
        }
    }
}

pub(super) struct OwnedBitmapGuard(pub(super) HBITMAP);

impl Drop for OwnedBitmapGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.0 .0));
            }
        }
    }
}

pub(crate) fn wide_buf_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len]).trim().to_string()
}

pub(crate) fn expand_windows_env_vars(raw: &str) -> String {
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
