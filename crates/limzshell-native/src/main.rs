#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

mod bridge;
mod dock_graphics;
mod dock_layout;
mod dock_state;
mod dock_window;
mod drop_target;
mod gpu;
mod graphics;
mod layout;
mod pomodoro;
mod spring;
mod state_machine;
mod theme;
mod window;

use std::cell::RefCell;
use std::ptr::null_mut;
use std::rc::Rc;

use limzshell_core::models::BottomDockLayoutMode;
use limzshell_core::os::flyout_cloak::RectBounds;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE, WM_QUIT,
};

use crate::bridge::CoreBridge;
use crate::dock_state::BOTTOM_DOCK_FLOATING_MARGIN_Y;
use crate::dock_window::{primary_monitor_rect_and_scale, BottomDockHost};
use crate::gpu::SharedGraphicsDevice;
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

    let config = CoreBridge::load_startup_customization();
    let (primary_rect, primary_scale) = primary_monitor_rect_and_scale();
    let primary_bounds: RectBounds = primary_rect.into();

    // Single shared GPU device + single CoreBridge shared across both native HWNDs.
    let gpu = Rc::new(RefCell::new(SharedGraphicsDevice::new()?));
    let core = Rc::new(RefCell::new(CoreBridge::start(
        &config,
        Some(primary_bounds),
        primary_scale,
    )));

    let top_pill = TopPillHost::create(Rc::clone(&gpu), Rc::clone(&core), config.clone())?;
    let bottom_dock = BottomDockHost::create(Rc::clone(&gpu), Rc::clone(&core), config)?;

    sync_top_split_host_mode(&top_pill, &bottom_dock);
    sync_top_split_lockstep(&top_pill, &bottom_dock);
    let _ = gpu.borrow().commit();

    let mut msg = MSG::default();
    let mut was_animating = false;

    'event_loop: loop {
        sync_cross_window_commands(&top_pill, &bottom_dock);

        let any_animating = top_pill.is_animating() || bottom_dock.is_animating();
        if any_animating {
            if !was_animating {
                top_pill.on_animation_wakeup();
                bottom_dock.on_animation_wakeup();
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
            sync_cross_window_commands(&top_pill, &bottom_dock);
            let top_rendered = top_pill.step_and_render();
            sync_top_split_lockstep(&top_pill, &bottom_dock);
            let dock_rendered = bottom_dock.step_and_render();
            if top_rendered || dock_rendered {
                let _ = gpu.borrow().commit();
            }
            // Single VBlank sync paired with Present(0, 0) + 1x DComp::Commit().
            unsafe {
                let _ = DwmFlush();
            }
        } else {
            was_animating = false;
            sync_top_split_lockstep(&top_pill, &bottom_dock);
            let top_rendered = top_pill.render_if_dirty();
            let dock_rendered = bottom_dock.render_if_dirty();
            if top_rendered || dock_rendered {
                let _ = gpu.borrow().commit();
            }
            if bottom_dock.is_animating() || top_pill.is_animating() {
                top_pill.cancel_gpu_trim();
            } else {
                top_pill.schedule_gpu_trim_if_idle();
            }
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

    // Explicit fail-safe teardown restores taskbar, flyouts, and background watchers.
    core.borrow_mut().shutdown();
    Ok(())
}

fn sync_top_split_host_mode(top_pill: &TopPillHost, bottom_dock: &BottomDockHost) {
    if bottom_dock.layout_mode() == BottomDockLayoutMode::TopFloatingSplit {
        top_pill.set_top_split_mode(Some(bottom_dock.top_split_resting_height_dip()));
    } else {
        top_pill.set_top_split_mode(None);
    }
}

fn sync_top_split_lockstep(top_pill: &TopPillHost, bottom_dock: &BottomDockHost) {
    if bottom_dock.layout_mode() != BottomDockLayoutMode::TopFloatingSplit {
        return;
    }
    let pill_w = top_pill.current_live_width_dip();
    let expanded = top_pill.is_expanded_or_banner();
    if expanded {
        bottom_dock.close_active_flyout();
    }
    if let Some(center_x_dip) = bottom_dock.sync_top_split_pill_width(pill_w) {
        top_pill.sync_top_split_anchor_x(center_x_dip, BOTTOM_DOCK_FLOATING_MARGIN_Y, expanded);
    }
}

fn sync_cross_window_commands(top_pill: &TopPillHost, bottom_dock: &BottomDockHost) {
    if let Some(theme) = top_pill.take_pending_theme_sync() {
        bottom_dock.apply_theme_live(theme);
    }
    if top_pill.take_pending_dock_layout_cycle() {
        let _ = bottom_dock.cycle_layout_mode_live();
        sync_top_split_host_mode(top_pill, bottom_dock);
        sync_top_split_lockstep(top_pill, bottom_dock);
    }
    if bottom_dock.take_pending_collapse_top_pill() {
        top_pill.collapse_if_expanded();
    }
}
