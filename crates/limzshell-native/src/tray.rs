use std::collections::VecDeque;
use std::mem::size_of;
use std::ptr::null_mut;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, POINT, WPARAM,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, GetCursorPos, GetWindowLongPtrW, LoadIconW, LoadImageW, PostMessageW,
    PostQuitMessage, RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow,
    SetWindowLongPtrW, TrackPopupMenu, GWLP_USERDATA, HICON, IDI_APPLICATION, IMAGE_ICON,
    LR_DEFAULTSIZE, LR_SHARED, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN, TPM_LEFTALIGN,
    TPM_RIGHTBUTTON, WM_APP, WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONDBLCLK,
    WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSEXW, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::single_instance::activate_instance_message_id;

const TRAY_CLASS_NAME: PCWSTR = w!("LimzShellNativeTray");
const TRAY_WINDOW_TITLE: PCWSTR = w!("LimzShell Tray");
const TRAY_TOOLTIP: &str = concat!("LimzShell ", env!("CARGO_PKG_VERSION"));
const TRAY_ICON_UID: u32 = 1;
const WM_APP_TRAY_ICON: u32 = WM_APP + 40;

const MENU_OPEN_SETTINGS: usize = 1001;
const MENU_TOGGLE_BAR_POS: usize = 1002;
const MENU_CHECK_UPDATES: usize = 1003;
const MENU_RESTART: usize = 1005;
// Installer (windows/installer/limzshell-v2.nsi) relies on TRAY_CLASS_NAME ("LimzShellNativeTray") and ID 1004 for graceful quit.
const MENU_RESTORE_AND_QUIT: usize = 1004;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    ToggleSettings,
    OpenSettings,
    ToggleBarPosition,
    CheckForUpdates,
    Restart,
    Quit,
}

struct TrayState {
    hwnd: HWND,
    icon: HICON,
    owns_icon: bool,
    taskbar_created_msg: u32,
    activate_instance_msg: u32,
    commands: VecDeque<TrayCommand>,
}

impl TrayState {
    fn register_icon(&self) -> bool {
        let nid = build_notify_icon_data(self.hwnd, self.icon);
        unsafe { Shell_NotifyIconW(NIM_ADD, &nid).as_bool() }
    }

    fn unregister_icon(&self) {
        let nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_ICON_UID,
            ..Default::default()
        };
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }

    fn show_context_menu(&self) {
        let Ok(menu) = (unsafe { CreatePopupMenu() }) else {
            return;
        };
        unsafe {
            let _ = AppendMenuW(menu, MF_STRING, MENU_OPEN_SETTINGS, w!("Open Settings"));
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                MENU_TOGGLE_BAR_POS,
                w!("Toggle Bar Position (Top / Bottom)"),
            );
            let _ = AppendMenuW(menu, MF_STRING, MENU_CHECK_UPDATES, w!("Check for Updates"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, MENU_RESTART, w!("Restart LimzShell"));
            let _ = AppendMenuW(
                menu,
                MF_STRING,
                MENU_RESTORE_AND_QUIT,
                w!("Restore Taskbar & Quit"),
            );

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                None,
            );
            // Required by TrackPopupMenu so subsequent clicks outside dismiss cleanly.
            let _ = PostMessageW(self.hwnd, WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
        }
    }
}

fn build_notify_icon_data(hwnd: HWND, icon: HICON) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: TRAY_ICON_UID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_APP_TRAY_ICON,
        hIcon: icon,
        ..Default::default()
    };
    for (slot, unit) in nid
        .szTip
        .iter_mut()
        .zip(TRAY_TOOLTIP.encode_utf16().take(127))
    {
        *slot = unit;
    }
    nid
}

fn load_tray_icon() -> (HICON, bool) {
    if let Ok(hinstance) = unsafe { GetModuleHandleW(None) } {
        // Win32 MAKEINTRESOURCEW(1) encodes integer resource ID 1 in the low word.
        #[allow(clippy::manual_dangling_ptr)]
        let res_id = PCWSTR(1usize as *const u16);
        if let Ok(handle) =
            unsafe { LoadImageW(hinstance, res_id, IMAGE_ICON, 0, 0, LR_DEFAULTSIZE) }
        {
            if !handle.is_invalid() {
                return (HICON(handle.0), true);
            }
        }
    }
    let fallback = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap_or_default();
    let _ = LR_SHARED;
    (fallback, false)
}

pub struct TrayHost {
    hwnd: HWND,
    state: *mut TrayState,
}

impl TrayHost {
    pub fn create() -> Result<Self, String> {
        let hinstance = unsafe { GetModuleHandleW(None) }
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: TRAY_CLASS_NAME,
            ..Default::default()
        };
        if unsafe { RegisterClassExW(&wc) } == 0
            && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS
        {
            return Err(String::from("RegisterClassExW(Tray) failed"));
        }

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                TRAY_CLASS_NAME,
                TRAY_WINDOW_TITLE,
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                hinstance,
                None,
            )
        }
        .map_err(|e| format!("CreateWindowExW(Tray) failed: {e}"))?;

        let (icon, owns_icon) = load_tray_icon();
        let taskbar_created_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
        let activate_instance_msg = activate_instance_message_id();

        let boxed = Box::new(TrayState {
            hwnd,
            icon,
            owns_icon,
            taskbar_created_msg,
            activate_instance_msg,
            commands: VecDeque::new(),
        });
        if !boxed.register_icon() {
            unsafe {
                if boxed.owns_icon && !boxed.icon.is_invalid() {
                    let _ = DestroyIcon(boxed.icon);
                }
                let _ = DestroyWindow(hwnd);
            }
            return Err(String::from("Shell_NotifyIconW(NIM_ADD) failed"));
        }

        let state_ptr = Box::into_raw(boxed);
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
        }

        Ok(Self {
            hwnd,
            state: state_ptr,
        })
    }

    pub fn poll_command(&self) -> Option<TrayCommand> {
        unsafe { (*self.state).commands.pop_front() }
    }
}

impl Drop for TrayHost {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            if !self.state.is_null() {
                let st = Box::from_raw(self.state);
                st.unregister_icon();
                if st.owns_icon && !st.icon.is_invalid() {
                    let _ = DestroyIcon(st.icon);
                }
                self.state = null_mut();
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TrayState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    if st.taskbar_created_msg != 0 && msg == st.taskbar_created_msg {
        let _ = st.register_icon();
        return LRESULT(0);
    }
    if st.activate_instance_msg != 0 && msg == st.activate_instance_msg {
        st.commands.push_back(TrayCommand::OpenSettings);
        return LRESULT(0);
    }

    match msg {
        WM_APP_TRAY_ICON => {
            let mouse_msg = (lparam.0 as u32) & 0xFFFF;
            match mouse_msg {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    st.commands.push_back(TrayCommand::ToggleSettings);
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    st.show_context_menu();
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd_id = wparam.0 & 0xFFFF;
            match cmd_id {
                MENU_OPEN_SETTINGS => st.commands.push_back(TrayCommand::OpenSettings),
                MENU_TOGGLE_BAR_POS => st.commands.push_back(TrayCommand::ToggleBarPosition),
                MENU_CHECK_UPDATES => st.commands.push_back(TrayCommand::CheckForUpdates),
                MENU_RESTART => {
                    st.commands.push_back(TrayCommand::Restart);
                    PostQuitMessage(0);
                }
                MENU_RESTORE_AND_QUIT => {
                    st.commands.push_back(TrayCommand::Quit);
                    PostQuitMessage(0);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
