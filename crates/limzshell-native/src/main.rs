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
mod single_instance;
mod spring;
mod state_machine;
mod theme;
mod tray;
mod watchdog;
mod win_search;
mod window;

use std::cell::RefCell;
use std::io::Write;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::rc::Rc;
use std::time::{Duration, Instant};

use limzshell_core::models::ShellCustomizationConfig;
use limzshell_core::os::flyout_cloak::RectBounds;
use windows::core::w;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowW, GetMessageW, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
    WM_QUIT,
};

use crate::alt_tab::AltTabSwitcherHost;
use crate::bridge::CoreBridge;
use crate::dock_state::{CenterDockExpandMode, DockExpandMode};
use crate::dock_window::{resolve_target_monitor_rect_and_scale, BottomDockHost};
use crate::gpu::SharedGraphicsDevice;
use crate::settings_window::SettingsHost;
use crate::single_instance::SingleInstanceGuard;
use crate::tray::{TrayCommand, TrayHost};
use crate::watchdog::WatchdogGuard;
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

const AUTOSTART_READY_TIMEOUT: Duration = Duration::from_secs(30);
const AUTOSTART_INIT_RETRY_BUDGET: Duration = Duration::from_secs(30);
const AUTOSTART_SHELL_POLL_INTERVAL: Duration = Duration::from_millis(50);

fn startup_log_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    let dir = PathBuf::from(base).join("LimzShell");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir.join("startup.log"))
}

fn epoch_secs_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn init_autostart_breadcrumb_log(boot_started: Instant) {
    let Some(path) = startup_log_path() else {
        return;
    };
    let ts = epoch_secs_now();
    let elapsed_ms = boot_started.elapsed().as_millis();
    let _ = std::fs::write(
        path,
        format!("epoch={ts} elapsed_ms={elapsed_ms} stage=boot_enter\n"),
    );
}

fn log_autostart_breadcrumb(is_autostart: bool, boot_started: Instant, stage: &str) {
    if !is_autostart {
        return;
    }
    let Some(path) = startup_log_path() else {
        return;
    };
    let ts = epoch_secs_now();
    let elapsed_ms = boot_started.elapsed().as_millis();
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "epoch={ts} elapsed_ms={elapsed_ms} stage={stage}");
    }
}

fn write_startup_error_log(is_autostart: bool, boot_started: Instant, err: &str) {
    let Some(path) = startup_log_path() else {
        return;
    };
    let ts = epoch_secs_now();
    let elapsed_ms = boot_started.elapsed().as_millis();
    let line =
        format!("epoch={ts} elapsed_ms={elapsed_ms} error=limzshell-native fatal error: {err}\n");
    if is_autostart {
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            let _ = file.write_all(line.as_bytes());
            return;
        }
    }
    let _ = std::fs::write(path, line);
}

fn wait_for_shell_ready_on_autostart() {
    let deadline = Instant::now() + AUTOSTART_READY_TIMEOUT;
    while Instant::now() < deadline {
        if unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.is_ok_and(|hwnd| !hwnd.0.is_null()) {
            return;
        }
        std::thread::sleep(AUTOSTART_SHELL_POLL_INTERVAL);
    }
}

fn retry_if_autostart<T, F>(is_autostart: bool, mut op: F) -> Result<T, String>
where
    F: FnMut() -> Result<T, String>,
{
    if !is_autostart {
        return op();
    }
    let deadline = Instant::now() + AUTOSTART_INIT_RETRY_BUDGET;
    let mut backoff_ms = 250u64;
    loop {
        match op() {
            Ok(v) => return Ok(v),
            Err(err) => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    return Err(err);
                }
                std::thread::sleep(Duration::from_millis(backoff_ms).min(remaining));
                backoff_ms = (backoff_ms * 2).min(1000);
            }
        }
    }
}

fn main() {
    if std::env::args().any(|a| a == "--register-autostart") {
        let code = match limzshell_core::os::autostart::set_autostart_enabled(true) {
            Ok(true) => 0,
            Ok(false) | Err(_) => 1,
        };
        std::process::exit(code);
    }
    if std::env::args().any(|a| a == "--unregister-autostart") {
        let code = match limzshell_core::os::autostart::set_autostart_enabled(false) {
            Ok(_) => 0,
            Err(_) => 1,
        };
        std::process::exit(code);
    }

    let boot_started = Instant::now();
    let is_autostart = std::env::args().any(|a| a == "--autostart");
    if let Err(err) = run(is_autostart, boot_started) {
        write_startup_error_log(is_autostart, boot_started, &err);
        eprintln!("limzshell-native fatal error: {err}");
    }
}

fn run(is_autostart: bool, boot_started: Instant) -> Result<(), String> {
    if is_autostart {
        init_autostart_breadcrumb_log(boot_started);
    }
    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(parent) = exe_path.parent() {
            let _ = std::env::set_current_dir(parent);
        }
    }
    log_autostart_breadcrumb(is_autostart, boot_started, "cwd_set");

    let Some(single_instance) = SingleInstanceGuard::acquire_or_signal_existing()? else {
        return Ok(());
    };
    log_autostart_breadcrumb(is_autostart, boot_started, "single_instance_ok");

    let _log_guard = if std::env::args().any(|a| a == "--debug-log") {
        limzshell_core::os::diagnostics::init_logging()
    } else {
        None
    };
    let _com = ComStaGuard::init();

    if is_autostart {
        // Early logon can run before Explorer/DWM finish initializing.
        wait_for_shell_ready_on_autostart();
        log_autostart_breadcrumb(is_autostart, boot_started, "shell_tray_ready");
    }

    let mut live_config = CoreBridge::load_startup_customization();
    let (target_rect, target_scale) =
        resolve_target_monitor_rect_and_scale(&live_config.target_monitor_id);
    let target_bounds: RectBounds = target_rect.into();

    // Single shared GPU device + single CoreBridge shared across all 5 native HWNDs.
    let gpu = Rc::new(RefCell::new(retry_if_autostart(is_autostart, || {
        SharedGraphicsDevice::new()
    })?));
    log_autostart_breadcrumb(is_autostart, boot_started, "gpu_ready");

    let core = Rc::new(RefCell::new(CoreBridge::start(
        &live_config,
        Some(target_bounds),
        target_scale,
    )));
    let mut watchdog = WatchdogGuard::spawn_if_present();
    log_autostart_breadcrumb(is_autostart, boot_started, "core_ready");

    let tray = retry_if_autostart(is_autostart, TrayHost::create)?;
    log_autostart_breadcrumb(is_autostart, boot_started, "tray_ready");

    let top_pill = retry_if_autostart(is_autostart, || {
        TopPillHost::create(Rc::clone(&gpu), Rc::clone(&core), live_config.clone())
    })?;
    let bottom_dock = retry_if_autostart(is_autostart, || {
        BottomDockHost::create(Rc::clone(&gpu), Rc::clone(&core), live_config.clone())
    })?;
    let win_search = retry_if_autostart(is_autostart, || {
        WinSearchHost::create(Rc::clone(&gpu), Rc::clone(&core), &live_config)
    })?;
    let alt_tab = retry_if_autostart(is_autostart, || {
        AltTabSwitcherHost::create(Rc::clone(&gpu), Rc::clone(&core), &live_config)
    })?;
    let settings = retry_if_autostart(is_autostart, || {
        SettingsHost::create(Rc::clone(&gpu), Rc::clone(&core), live_config.clone())
    })?;
    log_autostart_breadcrumb(is_autostart, boot_started, "windows_ready");

    sync_overlay_and_pill_lockstep(&top_pill, &bottom_dock, &win_search, &alt_tab, &settings);
    let _ = gpu.borrow().commit();
    log_autostart_breadcrumb(is_autostart, boot_started, "event_loop_enter");

    let mut msg = MSG::default();
    let mut was_animating = false;
    let mut restart_requested = false;

    'event_loop: loop {
        sync_cross_window_commands(
            &mut live_config,
            &top_pill,
            &bottom_dock,
            &win_search,
            &alt_tab,
            &settings,
            &tray,
            &mut restart_requested,
        );

        let any_animating = top_pill.is_animating()
            || bottom_dock.is_animating()
            || win_search.is_animating()
            || alt_tab.is_animating();
        if any_animating {
            if !was_animating {
                top_pill.on_animation_wakeup();
                bottom_dock.on_animation_wakeup();
                win_search.on_animation_wakeup();
                alt_tab.on_animation_wakeup();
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
                &tray,
                &mut restart_requested,
            );
            let top_rendered = top_pill.step_and_render();
            bottom_dock.step_animation();
            win_search.step_animation();
            alt_tab.step_animation();
            sync_overlay_and_pill_lockstep(
                &top_pill,
                &bottom_dock,
                &win_search,
                &alt_tab,
                &settings,
            );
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
            // Single VBlank sync paired with Present(0, 0) + 1x DComp::Commit().
            unsafe {
                let _ = DwmFlush();
            }
        } else {
            was_animating = false;
            sync_overlay_and_pill_lockstep(
                &top_pill,
                &bottom_dock,
                &win_search,
                &alt_tab,
                &settings,
            );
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

    // Drain any final tray command (e.g. Restart posted right before PostQuitMessage).
    while let Some(cmd) = tray.poll_command() {
        if cmd == TrayCommand::Restart {
            restart_requested = true;
        }
    }

    // Explicit fail-safe teardown restores taskbar, flyouts, keyboard hooks, and background watchers.
    core.borrow_mut().shutdown();
    watchdog.signal_clean_exit();

    // Release UI hosts and SingleInstanceGuard mutex BEFORE respawning on Restart.
    drop(settings);
    drop(alt_tab);
    drop(win_search);
    drop(bottom_dock);
    drop(top_pill);
    drop(tray);
    drop(single_instance);

    if restart_requested {
        if let Ok(exe_path) = std::env::current_exe() {
            let _ = std::process::Command::new(exe_path).spawn();
        }
    }
    Ok(())
}

fn sync_overlay_and_pill_lockstep(
    top_pill: &TopPillHost,
    bottom_dock: &BottomDockHost,
    win_search: &WinSearchHost,
    alt_tab: &AltTabSwitcherHost,
    settings: &SettingsHost,
) {
    top_pill.set_hardware_hud_suppressed(bottom_dock.should_suppress_hardware_hud());
    let pill_w = top_pill.current_live_width_dip();
    let pill_expanded = top_pill.is_expanded_or_banner();
    if top_pill.is_interactive_expanded() {
        bottom_dock.close_active_flyout();
    }
    let _ = bottom_dock.sync_pill_width(pill_w);

    let sync = bottom_dock.sync_center_anchor();
    let search_open = win_search.is_open_or_opening();
    let alttab_open = alt_tab.is_open_or_opening();
    let external_keep_visible = pill_expanded
        || top_pill.is_cursor_inside()
        || search_open
        || alttab_open
        || settings.is_visible();
    bottom_dock.sync_external_idle_keep_visible(external_keep_visible);

    bottom_dock.set_search_open(search_open);
    if search_open {
        bottom_dock.set_center_expand_mode(CenterDockExpandMode::WinSearch, 0.0);
    } else if alttab_open {
        bottom_dock.set_center_expand_mode(
            CenterDockExpandMode::AltTab,
            alt_tab.target_body_width_dip(),
        );
    } else {
        bottom_dock.set_center_expand_mode(CenterDockExpandMode::None, 0.0);
    }

    let body = bottom_dock.center_body_snapshot();
    let (hide_offset_y_dip, hide_settled) = bottom_dock.hide_motion_snapshot();
    top_pill.sync_pill_anchor_x(
        sync.pill_anchor_x_dip,
        hide_offset_y_dip,
        hide_settled,
        pill_expanded,
    );
    if win_search.is_visible() {
        win_search.sync_embedded_body(body);
    } else if alt_tab.is_visible() {
        alt_tab.sync_embedded_body(body);
    }
    if settings.take_pending_close_notify()
        && bottom_dock.expand_mode() == DockExpandMode::RightSettings
    {
        bottom_dock.set_expand_mode(DockExpandMode::None);
    }
    if settings.is_visible() {
        settings.sync_embedded_body(bottom_dock.settings_body_snapshot());
    }
}

fn open_settings_embedded(
    top_pill: &TopPillHost,
    bottom_dock: &BottomDockHost,
    win_search: &WinSearchHost,
    alt_tab: &AltTabSwitcherHost,
    settings: &SettingsHost,
    check_updates: bool,
) {
    if win_search.is_visible() {
        win_search.force_hide_immediate();
    }
    if alt_tab.is_visible() {
        alt_tab.force_hide_immediate();
    }
    top_pill.collapse_if_expanded();
    bottom_dock.set_expand_mode(DockExpandMode::RightSettings);
    let body = bottom_dock.settings_body_snapshot();
    if check_updates {
        settings.open_embedded_and_check_updates(body);
    } else {
        settings.open_embedded(body);
    }
}

fn toggle_settings_embedded(
    top_pill: &TopPillHost,
    bottom_dock: &BottomDockHost,
    win_search: &WinSearchHost,
    alt_tab: &AltTabSwitcherHost,
    settings: &SettingsHost,
) {
    if settings.is_visible() || bottom_dock.expand_mode() == DockExpandMode::RightSettings {
        settings.close_embedded();
        if bottom_dock.expand_mode() == DockExpandMode::RightSettings {
            bottom_dock.set_expand_mode(DockExpandMode::None);
        }
    } else {
        open_settings_embedded(top_pill, bottom_dock, win_search, alt_tab, settings, false);
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_target_monitor_to_all_hosts(
    live_config: &ShellCustomizationConfig,
    top_pill: &TopPillHost,
    bottom_dock: &BottomDockHost,
    win_search: &WinSearchHost,
    alt_tab: &AltTabSwitcherHost,
    settings: &SettingsHost,
) {
    let (target_rect, target_scale) =
        resolve_target_monitor_rect_and_scale(&live_config.target_monitor_id);
    bottom_dock.reposition_to_monitor(target_rect, target_scale);
    top_pill.reposition_to_monitor(target_rect, target_scale);
    win_search.sync_target_monitor(target_rect, target_scale);
    alt_tab.sync_target_monitor(target_rect, target_scale);
    settings.sync_target_monitor(
        target_rect,
        target_scale,
        bottom_dock.settings_body_snapshot(),
    );
    sync_overlay_and_pill_lockstep(top_pill, bottom_dock, win_search, alt_tab, settings);
}

#[allow(clippy::too_many_arguments)]
fn sync_cross_window_commands(
    live_config: &mut ShellCustomizationConfig,
    top_pill: &TopPillHost,
    bottom_dock: &BottomDockHost,
    win_search: &WinSearchHost,
    alt_tab: &AltTabSwitcherHost,
    settings: &SettingsHost,
    tray: &TrayHost,
    restart_requested: &mut bool,
) {
    let mut toggle_bar_pos = top_pill.take_pending_dock_layout_cycle();
    while let Some(cmd) = tray.poll_command() {
        match cmd {
            TrayCommand::ToggleSettings => {
                toggle_settings_embedded(top_pill, bottom_dock, win_search, alt_tab, settings);
            }
            TrayCommand::OpenSettings => {
                open_settings_embedded(top_pill, bottom_dock, win_search, alt_tab, settings, false);
            }
            TrayCommand::ToggleBarPosition => toggle_bar_pos = true,
            TrayCommand::CheckForUpdates => {
                open_settings_embedded(top_pill, bottom_dock, win_search, alt_tab, settings, true);
            }
            TrayCommand::Restart => {
                *restart_requested = true;
            }
            TrayCommand::Quit => {}
        }
    }
    if let Some(theme) = top_pill.take_pending_theme_sync() {
        live_config.surface_theme = theme;
        bottom_dock.apply_theme_live(theme);
        win_search.apply_theme_live(theme, live_config);
        alt_tab.apply_theme_live(theme, live_config);
        settings.sync_external_config(live_config);
    }
    if toggle_bar_pos {
        win_search.force_hide_immediate();
        alt_tab.force_hide_immediate();
        settings.close_embedded();
        let next_pos = bottom_dock.toggle_bar_position_live();
        next_pos.apply_to_config(live_config);
        top_pill.set_bar_position(next_pos);
        sync_overlay_and_pill_lockstep(top_pill, bottom_dock, win_search, alt_tab, settings);
        settings.sync_external_config(live_config);
    }
    if top_pill.take_pending_toggle_search()
        || bottom_dock.take_pending_toggle_search()
        || win_search.take_pending_toggle_request()
    {
        if win_search.is_open_or_opening() {
            win_search.close_animated(true);
        } else {
            if alt_tab.is_visible() {
                alt_tab.force_hide_immediate();
            }
            if settings.is_visible() {
                settings.close_embedded();
            }
            top_pill.collapse_if_expanded();
            bottom_dock.close_active_flyout();
            bottom_dock.set_search_open(true);
            bottom_dock.set_center_expand_mode(CenterDockExpandMode::WinSearch, 0.0);
            let anchor = bottom_dock.center_dock_anchor_snapshot();
            win_search.open_from_dock(anchor);
            sync_overlay_and_pill_lockstep(top_pill, bottom_dock, win_search, alt_tab, settings);
        }
    }
    if let Some(reverse) = alt_tab.take_pending_open_request() {
        if win_search.is_visible() {
            win_search.force_hide_immediate();
        }
        if settings.is_visible() {
            settings.close_embedded();
        }
        top_pill.collapse_if_expanded();
        bottom_dock.close_active_flyout();
        bottom_dock.set_center_expand_mode(
            CenterDockExpandMode::AltTab,
            alt_tab.target_body_width_dip(),
        );
        let anchor = bottom_dock.center_dock_anchor_snapshot();
        if alt_tab.open_from_dock(anchor, reverse) {
            sync_overlay_and_pill_lockstep(top_pill, bottom_dock, win_search, alt_tab, settings);
        } else {
            bottom_dock.set_center_expand_mode(CenterDockExpandMode::None, 0.0);
        }
    }
    if top_pill.take_pending_toggle_settings() || bottom_dock.take_pending_open_settings() {
        toggle_settings_embedded(top_pill, bottom_dock, win_search, alt_tab, settings);
    }
    if bottom_dock.take_pending_collapse_top_pill() {
        top_pill.collapse_if_expanded();
    }
    if let Some(updated) = settings.take_pending_broadcast() {
        let dock_mode_changed =
            live_config.bottom_dock_layout_mode != updated.bottom_dock_layout_mode;
        let monitor_changed = live_config.target_monitor_id != updated.target_monitor_id;
        if dock_mode_changed {
            win_search.force_hide_immediate();
            alt_tab.force_hide_immediate();
            settings.close_embedded();
        } else if monitor_changed {
            win_search.force_hide_immediate();
            alt_tab.force_hide_immediate();
        }
        *live_config = updated.clone();
        top_pill.apply_customization_live(&updated);
        bottom_dock.apply_customization_live(&updated);
        win_search.apply_customization_live(&updated);
        alt_tab.apply_customization_live(&updated);
        if monitor_changed {
            apply_target_monitor_to_all_hosts(
                live_config,
                top_pill,
                bottom_dock,
                win_search,
                alt_tab,
                settings,
            );
        } else {
            sync_overlay_and_pill_lockstep(top_pill, bottom_dock, win_search, alt_tab, settings);
        }
    }
    if bottom_dock.take_pending_display_change() || top_pill.take_pending_display_change() {
        settings.refresh_monitors();
        apply_target_monitor_to_all_hosts(
            live_config,
            top_pill,
            bottom_dock,
            win_search,
            alt_tab,
            settings,
        );
    }
}
