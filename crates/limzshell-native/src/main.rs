#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(not(test), deny(clippy::unwrap_used))]

mod alt_tab;
mod bridge;
mod dock_graphics;
mod dock_layout;
mod dock_state;
mod dock_window;
mod drop_target;
mod gpu;
mod graphics;
mod icons;
mod layout;
mod pomodoro;
mod settings_window;
mod spring;
mod state_machine;
mod theme;
mod win_search;
mod window;

use std::cell::RefCell;
use std::ptr::null_mut;
use std::rc::Rc;

use limzshell_core::models::{BottomDockLayoutMode, ShellCustomizationConfig};
use limzshell_core::os::flyout_cloak::RectBounds;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE, WM_QUIT,
};

use crate::alt_tab::AltTabSwitcherHost;
use crate::bridge::CoreBridge;
use crate::dock_state::BOTTOM_DOCK_FLOATING_MARGIN_Y;
use crate::dock_window::{primary_monitor_rect_and_scale, BottomDockHost};
use crate::gpu::SharedGraphicsDevice;
use crate::settings_window::SettingsHost;
use crate::win_search::WinSearchHost;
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

    let mut live_config = CoreBridge::load_startup_customization();
    let (primary_rect, primary_scale) = primary_monitor_rect_and_scale();
    let primary_bounds: RectBounds = primary_rect.into();

    // Single shared GPU device + single CoreBridge shared across all 5 native HWNDs.
    let gpu = Rc::new(RefCell::new(SharedGraphicsDevice::new()?));
    let core = Rc::new(RefCell::new(CoreBridge::start(
        &live_config,
        Some(primary_bounds),
        primary_scale,
    )));

    let top_pill = TopPillHost::create(Rc::clone(&gpu), Rc::clone(&core), live_config.clone())?;
    let bottom_dock =
        BottomDockHost::create(Rc::clone(&gpu), Rc::clone(&core), live_config.clone())?;
    let win_search = WinSearchHost::create(Rc::clone(&gpu), Rc::clone(&core), &live_config)?;
    let alt_tab = AltTabSwitcherHost::create(Rc::clone(&gpu), Rc::clone(&core), &live_config)?;
    let settings = SettingsHost::create(Rc::clone(&gpu), Rc::clone(&core), live_config.clone())?;

    sync_top_split_host_mode(&top_pill, &bottom_dock);
    sync_overlay_and_top_split_lockstep(&top_pill, &bottom_dock, &win_search, &alt_tab);
    let _ = gpu.borrow().commit();

    let mut msg = MSG::default();
    let mut was_animating = false;

    'event_loop: loop {
        sync_cross_window_commands(
            &mut live_config,
            &top_pill,
            &bottom_dock,
            &win_search,
            &alt_tab,
            &settings,
        );

        let any_animating = top_pill.is_animating()
            || bottom_dock.is_animating()
            || win_search.is_animating()
            || alt_tab.is_animating();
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
            sync_cross_window_commands(
                &mut live_config,
                &top_pill,
                &bottom_dock,
                &win_search,
                &alt_tab,
                &settings,
            );
            let top_rendered = top_pill.step_and_render();
            win_search.step_animation();
            alt_tab.step_animation();
            restore_center_dock_if_overlays_settled(&bottom_dock, &win_search, &alt_tab);
            sync_overlay_and_top_split_lockstep(&top_pill, &bottom_dock, &win_search, &alt_tab);
            let dock_rendered = bottom_dock.step_and_render();
            let search_rendered = win_search.render_if_dirty();
            let alttab_rendered = alt_tab.render_if_dirty();
            let settings_rendered = settings.render_if_dirty();
            if top_rendered
                || dock_rendered
                || search_rendered
                || alttab_rendered
                || settings_rendered
            {
                let _ = gpu.borrow().commit();
            }
            // Single VBlank sync paired with Present(0, 0) + 1x DComp::Commit().
            unsafe {
                let _ = DwmFlush();
            }
        } else {
            was_animating = false;
            restore_center_dock_if_overlays_settled(&bottom_dock, &win_search, &alt_tab);
            sync_overlay_and_top_split_lockstep(&top_pill, &bottom_dock, &win_search, &alt_tab);
            let top_rendered = top_pill.render_if_dirty();
            let dock_rendered = bottom_dock.render_if_dirty();
            let search_rendered = win_search.render_if_dirty();
            let alttab_rendered = alt_tab.render_if_dirty();
            let settings_rendered = settings.render_if_dirty();
            if top_rendered
                || dock_rendered
                || search_rendered
                || alttab_rendered
                || settings_rendered
            {
                let _ = gpu.borrow().commit();
            }
            let any_overlay_open =
                win_search.is_visible() || alt_tab.is_visible() || settings.is_visible();
            if bottom_dock.is_animating() || top_pill.is_animating() || any_overlay_open {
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

    // Explicit fail-safe teardown restores taskbar, flyouts, keyboard hooks, and background watchers.
    core.borrow_mut().shutdown();
    Ok(())
}

fn restore_center_dock_if_overlays_settled(
    bottom_dock: &BottomDockHost,
    win_search: &WinSearchHost,
    alt_tab: &AltTabSwitcherHost,
) {
    let search_done = win_search.take_ready_to_restore_dock();
    let alttab_done = alt_tab.take_ready_to_restore_dock();
    if (search_done || alttab_done) && !win_search.is_visible() && !alt_tab.is_visible() {
        bottom_dock.restore_center_dock_from_overlay();
    }
}

fn sync_top_split_host_mode(top_pill: &TopPillHost, bottom_dock: &BottomDockHost) {
    if bottom_dock.layout_mode() == BottomDockLayoutMode::TopFloatingSplit {
        top_pill.set_top_split_mode(Some(bottom_dock.top_split_resting_height_dip()));
    } else {
        top_pill.set_top_split_mode(None);
    }
}

fn sync_overlay_and_top_split_lockstep(
    top_pill: &TopPillHost,
    bottom_dock: &BottomDockHost,
    win_search: &WinSearchHost,
    alt_tab: &AltTabSwitcherHost,
) {
    let is_top_split = bottom_dock.layout_mode() == BottomDockLayoutMode::TopFloatingSplit;
    let pill_expanded = if is_top_split {
        let pill_w = top_pill.current_live_width_dip();
        let expanded = top_pill.is_expanded_or_banner();
        if expanded {
            bottom_dock.close_active_flyout();
        }
        let _ = bottom_dock.sync_top_split_pill_width(pill_w);
        expanded
    } else {
        false
    };

    let active_overlay_w = if win_search.is_visible() {
        Some(win_search.live_width_dip())
    } else if alt_tab.is_visible() {
        Some(alt_tab.live_width_dip())
    } else {
        None
    };

    let sync = bottom_dock.sync_center_overlay_live_width(active_overlay_w);
    if is_top_split {
        if let Some(pill_x_dip) = sync.top_split_pill_anchor_x_dip {
            // Keep TopPill below an active Center overlay so narrow-screen clamping never occludes it.
            top_pill.sync_top_split_anchor_x(
                pill_x_dip,
                BOTTOM_DOCK_FLOATING_MARGIN_Y,
                pill_expanded && active_overlay_w.is_none(),
            );
        }
    }
    if win_search.is_visible() {
        win_search.sync_anchor_center_x_px(sync.center_slot_center_x_px);
    } else if alt_tab.is_visible() {
        alt_tab.sync_anchor_center_x_px(sync.center_slot_center_x_px);
    }
}

fn sync_cross_window_commands(
    live_config: &mut ShellCustomizationConfig,
    top_pill: &TopPillHost,
    bottom_dock: &BottomDockHost,
    win_search: &WinSearchHost,
    alt_tab: &AltTabSwitcherHost,
    settings: &SettingsHost,
) {
    if let Some(theme) = top_pill.take_pending_theme_sync() {
        live_config.surface_theme = theme;
        bottom_dock.apply_theme_live(theme);
        win_search.apply_theme_live(theme, live_config);
        alt_tab.apply_theme_live(theme, live_config);
        settings.sync_external_config(live_config);
    }
    if let Some(pill_layout) = top_pill.take_pending_pill_layout_sync() {
        live_config.top_pill_layout_mode = pill_layout;
        settings.sync_external_config(live_config);
    }
    if top_pill.take_pending_dock_layout_cycle() {
        win_search.force_hide_immediate();
        alt_tab.force_hide_immediate();
        let _ = win_search.take_ready_to_restore_dock();
        let _ = alt_tab.take_ready_to_restore_dock();
        bottom_dock.restore_center_dock_from_overlay();
        live_config.bottom_dock_layout_mode = bottom_dock.cycle_layout_mode_live();
        sync_top_split_host_mode(top_pill, bottom_dock);
        sync_overlay_and_top_split_lockstep(top_pill, bottom_dock, win_search, alt_tab);
        settings.sync_external_config(live_config);
    }
    if top_pill.take_pending_toggle_search() || win_search.take_pending_toggle_request() {
        if win_search.is_open_or_opening() {
            win_search.close_animated(true);
        } else {
            if alt_tab.is_visible() {
                alt_tab.force_hide_immediate();
                let _ = alt_tab.take_ready_to_restore_dock();
            }
            let _ = bottom_dock.sync_center_overlay_live_width(None);
            let anchor = bottom_dock.center_dock_anchor_snapshot();
            win_search.open_from_dock(anchor);
            bottom_dock.suspend_center_dock_for_overlay();
            sync_overlay_and_top_split_lockstep(top_pill, bottom_dock, win_search, alt_tab);
        }
    }
    if let Some(reverse) = alt_tab.take_pending_open_request() {
        if win_search.is_visible() {
            win_search.force_hide_immediate();
            let _ = win_search.take_ready_to_restore_dock();
        }
        let _ = bottom_dock.sync_center_overlay_live_width(None);
        let anchor = bottom_dock.center_dock_anchor_snapshot();
        if alt_tab.open_from_dock(anchor, reverse) {
            bottom_dock.suspend_center_dock_for_overlay();
            sync_overlay_and_top_split_lockstep(top_pill, bottom_dock, win_search, alt_tab);
        } else if !win_search.is_visible() {
            bottom_dock.restore_center_dock_from_overlay();
        }
    }
    if top_pill.take_pending_toggle_settings() {
        settings.toggle();
    }
    if bottom_dock.take_pending_collapse_top_pill() {
        top_pill.collapse_if_expanded();
    }
    if bottom_dock.take_pending_open_settings() {
        settings.open();
    }
    if let Some(updated) = settings.take_pending_broadcast() {
        let dock_mode_changed =
            live_config.bottom_dock_layout_mode != updated.bottom_dock_layout_mode;
        if dock_mode_changed {
            win_search.force_hide_immediate();
            alt_tab.force_hide_immediate();
            let _ = win_search.take_ready_to_restore_dock();
            let _ = alt_tab.take_ready_to_restore_dock();
            bottom_dock.restore_center_dock_from_overlay();
        }
        *live_config = updated.clone();
        top_pill.apply_customization_live(&updated);
        bottom_dock.apply_customization_live(&updated);
        win_search.apply_customization_live(&updated);
        alt_tab.apply_customization_live(&updated);
        sync_top_split_host_mode(top_pill, bottom_dock);
        sync_overlay_and_top_split_lockstep(top_pill, bottom_dock, win_search, alt_tab);
    }
}
