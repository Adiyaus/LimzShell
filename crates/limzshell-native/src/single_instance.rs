use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, LPARAM, WPARAM,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, RegisterWindowMessageW};

pub const SINGLE_INSTANCE_MUTEX_NAME: PCWSTR = w!("Local\\LimzShell_v2_SingleInstance");
pub const ACTIVATE_INSTANCE_MSG_NAME: PCWSTR = w!("LimzShell_v2_Activate");
const TRAY_WINDOW_CLASS: PCWSTR = w!("LimzShellNativeTray");

pub fn activate_instance_message_id() -> u32 {
    unsafe { RegisterWindowMessageW(ACTIVATE_INSTANCE_MSG_NAME) }
}

pub struct SingleInstanceGuard {
    mutex: HANDLE,
}

impl SingleInstanceGuard {
    /// Acquires the process-wide single-instance mutex.
    /// Returns `Ok(None)` if another instance already owns the mutex (after signaling it).
    pub fn acquire_or_signal_existing() -> Result<Option<Self>, String> {
        let mutex = unsafe { CreateMutexW(None, false, SINGLE_INSTANCE_MUTEX_NAME) }
            .map_err(|e| format!("CreateMutexW failed: {e}"))?;
        let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if already_exists {
            if !mutex.is_invalid() {
                unsafe {
                    let _ = CloseHandle(mutex);
                }
            }
            signal_existing_instance();
            return Ok(None);
        }
        Ok(Some(Self { mutex }))
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.mutex.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.mutex);
            }
            self.mutex = HANDLE::default();
        }
    }
}

fn signal_existing_instance() {
    let msg_id = activate_instance_message_id();
    if msg_id == 0 {
        return;
    }
    if let Ok(hwnd) = unsafe { FindWindowW(TRAY_WINDOW_CLASS, PCWSTR::null()) } {
        if !hwnd.0.is_null() {
            unsafe {
                let _ = PostMessageW(hwnd, msg_id, WPARAM(0), LPARAM(0));
            }
        }
    }
}
