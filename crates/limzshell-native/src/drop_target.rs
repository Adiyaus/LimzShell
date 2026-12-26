use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::{Arc, Mutex};

use windows::core::implement;
use windows::Win32::Foundation::{HWND, LPARAM, POINTL, WPARAM};
use windows::Win32::System::Com::{IDataObject, DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
use windows::Win32::System::Ole::{
    IDropTarget, IDropTarget_Impl, OleInitialize, OleUninitialize, RegisterDragDrop,
    ReleaseStgMedium, RevokeDragDrop, CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_DROP_EVENT: u32 = WM_APP + 3;
pub const DROP_EVENT_ENTER: usize = 1;
pub const DROP_EVENT_LEAVE: usize = 2;
pub const DROP_EVENT_DROPPED: usize = 3;

const MAX_DROPPED_FILES: u32 = 64;

fn hdrop_format_etc() -> FORMATETC {
    FORMATETC {
        cfFormat: CF_HDROP.0,
        ptd: null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    }
}

fn data_object_has_files(data_obj: Option<&IDataObject>) -> bool {
    let Some(obj) = data_obj else {
        return false;
    };
    let fmt = hdrop_format_etc();
    unsafe { obj.QueryGetData(&fmt).is_ok() }
}

fn extract_dropped_paths(data_obj: Option<&IDataObject>) -> Vec<String> {
    let Some(obj) = data_obj else {
        return Vec::new();
    };
    let fmt = hdrop_format_etc();
    let Ok(mut medium) = (unsafe { obj.GetData(&fmt) }) else {
        return Vec::new();
    };

    let mut paths = Vec::new();
    if medium.tymed == TYMED_HGLOBAL.0 as u32 {
        let hglobal = unsafe { medium.u.hGlobal };
        if !hglobal.is_invalid() {
            let hdrop = HDROP(hglobal.0);
            let count = unsafe { DragQueryFileW(hdrop, u32::MAX, None) };
            for idx in 0..count.min(MAX_DROPPED_FILES) {
                let len = unsafe { DragQueryFileW(hdrop, idx, None) };
                if len == 0 || len > 4096 {
                    continue;
                }
                let mut buf = vec![0u16; (len + 1) as usize];
                let copied = unsafe { DragQueryFileW(hdrop, idx, Some(&mut buf)) };
                if copied > 0 {
                    let path = String::from_utf16_lossy(&buf[..copied as usize]);
                    if !path.trim().is_empty() {
                        paths.push(path);
                    }
                }
            }
        }
    }

    unsafe {
        ReleaseStgMedium(&mut medium);
    }
    paths
}

#[implement(IDropTarget)]
struct PillDropTarget {
    hwnd_raw: isize,
    dropped_paths: Arc<Mutex<Vec<String>>>,
}

impl PillDropTarget {
    fn post_event(&self, kind: usize) {
        if self.hwnd_raw != 0 {
            let hwnd = HWND(self.hwnd_raw as *mut c_void);
            unsafe {
                let _ = PostMessageW(hwnd, WM_APP_DROP_EVENT, WPARAM(kind), LPARAM(0));
            }
        }
    }
}

impl IDropTarget_Impl for PillDropTarget_Impl {
    fn DragEnter(
        &self,
        pdataobj: Option<&IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let has_files = data_object_has_files(pdataobj);
        if !pdweffect.is_null() {
            unsafe {
                *pdweffect = if has_files {
                    DROPEFFECT_COPY
                } else {
                    DROPEFFECT_NONE
                };
            }
        }
        if has_files {
            self.post_event(DROP_EVENT_ENTER);
        }
        Ok(())
    }

    fn DragOver(
        &self,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        if !pdweffect.is_null() {
            unsafe {
                *pdweffect = DROPEFFECT_COPY;
            }
        }
        Ok(())
    }

    fn DragLeave(&self) -> windows::core::Result<()> {
        self.post_event(DROP_EVENT_LEAVE);
        Ok(())
    }

    fn Drop(
        &self,
        pdataobj: Option<&IDataObject>,
        _grfkeystate: MODIFIERKEYS_FLAGS,
        _pt: &POINTL,
        pdweffect: *mut DROPEFFECT,
    ) -> windows::core::Result<()> {
        let paths = extract_dropped_paths(pdataobj);
        let accepted = !paths.is_empty();
        if !pdweffect.is_null() {
            unsafe {
                *pdweffect = if accepted {
                    DROPEFFECT_COPY
                } else {
                    DROPEFFECT_NONE
                };
            }
        }
        if accepted {
            if let Ok(mut guard) = self.dropped_paths.lock() {
                guard.extend(paths);
            }
            self.post_event(DROP_EVENT_DROPPED);
        } else {
            self.post_event(DROP_EVENT_LEAVE);
        }
        Ok(())
    }
}

pub struct DropTargetGuard {
    hwnd: HWND,
    registered: bool,
    ole_initialized: bool,
    dropped_paths: Arc<Mutex<Vec<String>>>,
}

impl DropTargetGuard {
    pub fn register(hwnd: HWND) -> Self {
        let dropped_paths = Arc::new(Mutex::new(Vec::new()));
        let ole_initialized = unsafe { OleInitialize(None) }.is_ok();
        let registered = if ole_initialized {
            let target: IDropTarget = PillDropTarget {
                hwnd_raw: hwnd.0 as isize,
                dropped_paths: Arc::clone(&dropped_paths),
            }
            .into();
            unsafe { RegisterDragDrop(hwnd, &target).is_ok() }
        } else {
            false
        };

        Self {
            hwnd,
            registered,
            ole_initialized,
            dropped_paths,
        }
    }

    pub fn take_dropped_paths(&self) -> Vec<String> {
        self.dropped_paths
            .lock()
            .map(|mut guard| std::mem::take(&mut *guard))
            .unwrap_or_default()
    }

    pub fn unregister(&mut self) {
        if self.registered {
            self.registered = false;
            unsafe {
                let _ = RevokeDragDrop(self.hwnd);
            }
        }
        if self.ole_initialized {
            self.ole_initialized = false;
            unsafe {
                OleUninitialize();
            }
        }
    }
}

impl Drop for DropTargetGuard {
    fn drop(&mut self) {
        self.unregister();
    }
}
