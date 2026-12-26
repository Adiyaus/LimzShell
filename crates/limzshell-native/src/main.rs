#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

mod bridge;
mod drop_target;
mod graphics;
mod layout;
mod pomodoro;
mod spring;
mod state_machine;
mod theme;
mod window;

use std::ptr::null_mut;

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE, WM_QUIT,
};

use crate::window::TopPillHost;

struct ComStaGuard {
    should_uninit: bool,
}

impl ComStaGuard {
    fn init() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

impl Drop for ComStaGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

fn main() {
    if let Err(err) = run() {
        eprintln!("limzshell-native fatal error: {err}");
    }
}

fn run() -> Result<(), String> {
    let _com = ComStaGuard::init();
    let host = TopPillHost::create()?;
    let mut msg = MSG::default();
    let mut was_animating = false;

    'event_loop: loop {
        if host.is_animating() {
            if !was_animating {
                host.on_animation_wakeup();
                was_animating = true;
            }
            while unsafe { PeekMessageW(&mut msg, HWND(null_mut()), 0, 0, PM_REMOVE) }.as_bool() {
                if msg.message == WM_QUIT {
                    break 'event_loop;
                }
                unsafe {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            host.step_and_render();
            // Single VBlank sync paired with Present(0, 0) + DComp::Commit().
            unsafe {
                let _ = DwmFlush();
            }
        } else {
            was_animating = false;
            host.render_if_dirty();
            host.schedule_gpu_trim_if_idle();
            let ret = unsafe { GetMessageW(&mut msg, HWND(null_mut()), 0, 0) };
            if ret.0 <= 0 {
                break 'event_loop;
            }
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    Ok(())
}
