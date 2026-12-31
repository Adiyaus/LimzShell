use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};

use limzshell_core::services::media::progress_ratio;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE, VK_LEFT,
    VK_RIGHT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DefWindowProcW, GetWindowLongPtrW, KillTimer, LoadCursorW, PostMessageW,
    PostQuitMessage, SetCursor, GWLP_USERDATA, HHOOK, HTCLIENT, HTTRANSPARENT, IDC_ARROW, IDC_HAND,
    MA_NOACTIVATE, MSLLHOOKSTRUCT, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, WM_CAPTURECHANGED,
    WM_DESTROY, WM_DPICHANGED, WM_ENDSESSION, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_POWERBROADCAST,
    WM_QUERYENDSESSION, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE, WM_TIMER,
};

use crate::bridge::{
    CORE_EVENT_BATTERY, CORE_EVENT_CLIPBOARD, CORE_EVENT_DROPZONE_FEEDBACK, CORE_EVENT_FULLSCREEN,
    CORE_EVENT_HARDWARE_HUD, CORE_EVENT_INCOMING_NOTIFICATION, CORE_EVENT_MEDIA,
    CORE_EVENT_NOTIFICATIONS, CORE_EVENT_STASH, CORE_EVENT_UPDATER, WM_APP_CORE_EVENT,
};
use crate::dock_window::{query_nominal_frame_dt_secs, query_reduced_motion};
use crate::drop_target::{
    DROP_EVENT_DROPPED, DROP_EVENT_ENTER, DROP_EVENT_LEAVE, WM_APP_DROP_EVENT,
};
use crate::layout::{hit_test_tab_scroll_edge_zone, seek_ratio_from_x, HitTarget};
use crate::pomodoro::stop_completion_chime;
use crate::state_machine::{ActiveTab, TimerAction, TopPillMode};

use super::actions::handle_click_target;
use super::region::decode_lparam_coords;
use super::state::TopPillState;
use super::{
    HOTKEY_DOCK_LAYOUT_ID, HOTKEY_QUIT_ID, HOTKEY_SEARCH_ID, HOTKEY_SETTINGS_ID, HOTKEY_THEME_ID,
    HOTKEY_TOGGLE_ID, TIMER_CLOCK_ID, TIMER_GPU_TRIM_ID, TIMER_HOVER_COLLAPSE_ID,
    TIMER_HOVER_EXPAND_ID, TIMER_HUD_EXPIRE_ID, TIMER_NOTIF_EXPIRE_ID, TIMER_POMODORO_TICK_ID,
    TIMER_TOAST_EXPIRE_ID, WM_APP_CLICK_OUTSIDE, WM_APP_PILL_HWHEEL, WM_APP_PILL_WHEEL,
    WM_DISPLAYCHANGE, WM_MOUSEHWHEEL, WM_MOUSELEAVE,
};

pub(super) static HOOK_TARGET_HWND: AtomicIsize = AtomicIsize::new(0);
pub(super) static HOOK_CLOSE_ON_OUTSIDE_CLICK: AtomicBool = AtomicBool::new(false);
pub(super) static HOOK_RECT_LEFT: AtomicI32 = AtomicI32::new(0);
pub(super) static HOOK_RECT_TOP: AtomicI32 = AtomicI32::new(0);
pub(super) static HOOK_RECT_RIGHT: AtomicI32 = AtomicI32::new(0);
pub(super) static HOOK_RECT_BOTTOM: AtomicI32 = AtomicI32::new(0);

pub(super) unsafe extern "system" fn click_outside_mouse_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 && lparam.0 != 0 {
        let msg = wparam.0 as u32;
        let is_click = msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN || msg == WM_MBUTTONDOWN;
        let is_wheel = msg == WM_MOUSEWHEEL || msg == WM_MOUSEHWHEEL;
        if (is_click && HOOK_CLOSE_ON_OUTSIDE_CLICK.load(Ordering::Relaxed)) || is_wheel {
            let raw_hwnd = HOOK_TARGET_HWND.load(Ordering::Acquire);
            if raw_hwnd != 0 {
                let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                let l = HOOK_RECT_LEFT.load(Ordering::Relaxed);
                let t = HOOK_RECT_TOP.load(Ordering::Relaxed);
                let r = HOOK_RECT_RIGHT.load(Ordering::Relaxed);
                let b = HOOK_RECT_BOTTOM.load(Ordering::Relaxed);
                let inside = info.pt.x >= l && info.pt.x <= r && info.pt.y >= t && info.pt.y <= b;
                let hwnd = HWND(raw_hwnd as *mut c_void);
                if is_click && !inside {
                    let _ = PostMessageW(hwnd, WM_APP_CLICK_OUTSIDE, WPARAM(0), LPARAM(0));
                } else if is_wheel && inside {
                    let target_msg = if msg == WM_MOUSEHWHEEL {
                        WM_APP_PILL_HWHEEL
                    } else {
                        WM_APP_PILL_WHEEL
                    };
                    let packed_pt = (((info.pt.y as i16 as u16) as usize) << 16)
                        | ((info.pt.x as i16 as u16) as usize);
                    let _ = PostMessageW(
                        hwnd,
                        target_msg,
                        WPARAM(info.mouseData as usize),
                        LPARAM(packed_pt as isize),
                    );
                    return LRESULT(1);
                }
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

pub(super) unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TopPillState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *ptr;

    match msg {
        WM_NCHITTEST => {
            let (sx, sy) = decode_lparam_coords(lparam);
            let mut pt = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut pt);
            let lx = pt.x as f32 / state.scale;
            let ly = pt.y as f32 / state.scale;
            if state.hit_test_client_logical(lx, ly) == HitTarget::Outside {
                LRESULT(HTTRANSPARENT as isize)
            } else {
                LRESULT(HTCLIENT as isize)
            }
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            let hit_area = (lparam.0 & 0xFFFF) as u16 as u32;
            if hit_area == HTCLIENT {
                let interactive = match state.hovered {
                    HitTarget::Outside | HitTarget::HeaderBar => false,
                    HitTarget::PillBody => state.machine.mode() == TopPillMode::Idle,
                    HitTarget::MediaPrev | HitTarget::MediaPlayPause | HitTarget::MediaNext => {
                        state.media.has_session
                    }
                    HitTarget::MediaSeekTrack => {
                        state.media.has_session
                            && state.media.can_seek
                            && state.core.borrow().live_timeline_secs().1 > 0.0
                    }
                    _ => true,
                };
                let cursor_id = if interactive || state.seeking {
                    IDC_HAND
                } else {
                    IDC_ARROW
                };
                if let Ok(cursor) = LoadCursorW(None, cursor_id) {
                    SetCursor(cursor);
                    return LRESULT(1);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            if !state.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tme).is_ok() {
                    state.tracking_mouse = true;
                }
            }
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / state.scale;
            let ly = cy as f32 / state.scale;

            if state.seeking {
                state.seek_preview_ratio =
                    seek_ratio_from_x(lx, state.expanded_layout.media.seek_track);
                state
                    .animator
                    .set_media_progress(state.seek_preview_ratio, true);
                state.dirty = true;
                return LRESULT(0);
            }

            let target = state.hit_test_client_logical(lx, ly);
            let now_inside = target != HitTarget::Outside;
            if now_inside && !state.cursor_inside_pill {
                state.cursor_inside_pill = true;
                state.note_user_interaction();
                let action = if state.machine.mode() == TopPillMode::Idle {
                    state.machine.on_hover_enter_idle()
                } else {
                    state.machine.on_pointer_reenter()
                };
                state.apply_timer_action(action);
            } else if !now_inside && state.cursor_inside_pill {
                state.cursor_inside_pill = false;
                let action = state.machine.on_pointer_leave();
                state.apply_timer_action(action);
            }

            let next_edge = if state.machine.is_expanded() {
                hit_test_tab_scroll_edge_zone(state.expanded_layout.pill, lx, ly)
            } else {
                None
            };
            if next_edge != state.hovered_tab_edge {
                if next_edge.is_none() {
                    state.tab_wheel.reset();
                }
                state.hovered_tab_edge = next_edge;
                state.dirty = true;
            }

            if target != state.hovered {
                state.hovered = target;
                let hover_highlight = !matches!(
                    target,
                    HitTarget::Outside | HitTarget::PillBody | HitTarget::HeaderBar
                );
                state
                    .animator
                    .trigger_hover_transition(hover_highlight, state.reduced_motion);
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            state.tracking_mouse = false;
            state.cursor_inside_pill = false;
            state.tab_wheel.reset();
            let action = state.machine.on_pointer_leave();
            state.apply_timer_action(action);
            if state.hovered != HitTarget::Outside
                || state.pressed != HitTarget::Outside
                || state.hovered_tab_edge.is_some()
            {
                state.hovered = HitTarget::Outside;
                state.hovered_tab_edge = None;
                state.pressed = HitTarget::Outside;
                state
                    .animator
                    .trigger_hover_transition(false, state.reduced_motion);
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / state.scale;
            let ly = cy as f32 / state.scale;
            let target = state.hit_test_client_logical(lx, ly);

            if target == HitTarget::MediaSeekTrack {
                let (_, dur_secs) = state.core.borrow().live_timeline_secs();
                if state.media.has_session && state.media.can_seek && dur_secs > 0.0 {
                    state.seeking = true;
                    state.seek_preview_ratio =
                        seek_ratio_from_x(lx, state.expanded_layout.media.seek_track);
                    let _ = SetCapture(hwnd);
                    state.dirty = true;
                    return LRESULT(0);
                }
            }

            if target != state.pressed {
                state.pressed = target;
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / state.scale;
            let ly = cy as f32 / state.scale;

            if state.seeking {
                state.seeking = false;
                let _ = ReleaseCapture();
                let ratio = seek_ratio_from_x(lx, state.expanded_layout.media.seek_track);
                state.animator.set_media_progress(ratio, true);
                let (_, dur_secs) = state.core.borrow().live_timeline_secs();
                if dur_secs > 0.0 {
                    let target_ms = (ratio as f64 * dur_secs * 1000.0).round().max(0.0) as u64;
                    state.core.borrow().send_media_seek(target_ms);
                }
                state.dirty = true;
                return LRESULT(0);
            }

            let target = state.hit_test_client_logical(lx, ly);
            let was_pressed = state.pressed;
            state.pressed = HitTarget::Outside;
            state.dirty = true;

            if target == was_pressed {
                handle_click_target(state, target);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            if state.seeking {
                state.seeking = false;
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let target =
                state.hit_test_client_logical(cx as f32 / state.scale, cy as f32 / state.scale);
            if target != HitTarget::Outside {
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL | WM_APP_PILL_WHEEL | WM_APP_PILL_HWHEEL => {
            let is_horizontal = matches!(msg, WM_MOUSEHWHEEL | WM_APP_PILL_HWHEEL);
            let wheel_delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16;
            let (sx, sy) = decode_lparam_coords(lparam);
            let mut pt = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut pt);
            let lx = pt.x as f32 / state.scale;
            let ly = pt.y as f32 / state.scale;
            state.handle_expanded_wheel(lx, ly, wheel_delta, is_horizontal);
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 {
                if state.machine.close_manual() {
                    state.recompute_layouts_and_targets(false);
                } else if state.machine.resolve_pomodoro_alert() {
                    stop_completion_chime();
                    state.recompute_layouts_and_targets(false);
                } else if state.machine.dismiss_incoming_notification() {
                    state.apply_timer_action(TimerAction::CancelNotificationExpire);
                    state.recompute_layouts_and_targets(false);
                } else if state.machine.expire_hardware_hud() {
                    state.apply_timer_action(TimerAction::CancelHudExpire);
                    state.recompute_layouts_and_targets(false);
                } else if state.machine.expire_system_toast() {
                    state.apply_timer_action(TimerAction::CancelToastExpire);
                    state.recompute_layouts_and_targets(false);
                }
            } else if state.machine.is_expanded() && vk == VK_LEFT.0 {
                let next = state.machine.active_tab.step(-1);
                state.switch_active_tab(next);
            } else if state.machine.is_expanded() && vk == VK_RIGHT.0 {
                let next = state.machine.active_tab.step(1);
                state.switch_active_tab(next);
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            match wparam.0 as i32 {
                HOTKEY_QUIT_ID => {
                    state.core.borrow_mut().shutdown();
                    PostQuitMessage(0);
                }
                HOTKEY_TOGGLE_ID => {
                    let action = state.machine.toggle_manual_hotkey(
                        state.media.has_session,
                        state.pomodoro.phase,
                        state.pomodoro.is_running,
                    );
                    state.apply_timer_action(action);
                    state.recompute_layouts_and_targets(false);
                    state.sync_window_visibility();
                }
                HOTKEY_THEME_ID => state.cycle_theme_live(),
                HOTKEY_DOCK_LAYOUT_ID => {
                    state.pending_dock_layout_cycle = true;
                }
                HOTKEY_SEARCH_ID => {
                    state.pending_toggle_search = true;
                }
                HOTKEY_SETTINGS_ID => {
                    state.pending_toggle_settings = true;
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            state.core.borrow_mut().shutdown();
            LRESULT(1)
        }
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                state.core.borrow_mut().shutdown();
                PostQuitMessage(0);
            }
            LRESULT(0)
        }
        WM_APP_CLICK_OUTSIDE => {
            if state.machine.close_manual() {
                state.recompute_layouts_and_targets(false);
                state.sync_window_visibility();
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 >> 16) & 0xFFFF) as u32;
            state.nominal_frame_dt = query_nominal_frame_dt_secs();
            state.handle_dpi_changed(new_dpi);
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            state.nominal_frame_dt = query_nominal_frame_dt_secs();
            state.pending_display_change = true;
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            let event = wparam.0 as u32;
            state.core.borrow().notify_power_changed();
            if event == PBT_APMRESUMEAUTOMATIC || event == PBT_APMRESUMESUSPEND {
                state.nominal_frame_dt = query_nominal_frame_dt_secs();
                state.refresh_clock_strings();
                state.schedule_clock_timer();
                state.dirty = true;
            }
            LRESULT(1)
        }
        WM_SETTINGCHANGE => {
            state.reduced_motion = query_reduced_motion();
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_CLOCK_ID => {
                    state.refresh_clock_strings();
                    state.schedule_clock_timer();
                    if state.machine.is_expanded()
                        && state.machine.active_tab == ActiveTab::Media
                        && state.media.has_session
                        && !state.seeking
                    {
                        let (pos, dur) = state.core.borrow().live_timeline_secs();
                        state
                            .animator
                            .set_media_progress(progress_ratio(pos, dur), state.reduced_motion);
                    }
                    state.dirty = true;
                }
                TIMER_HOVER_EXPAND_ID => {
                    let _ = KillTimer(hwnd, TIMER_HOVER_EXPAND_ID);
                    if state.machine.on_hover_expand_timer_fired(
                        state.cursor_inside_pill,
                        state.media.has_session,
                        state.pomodoro.phase,
                        state.pomodoro.is_running,
                    ) {
                        state.recompute_layouts_and_targets(false);
                    }
                }
                TIMER_HOVER_COLLAPSE_ID => {
                    let _ = KillTimer(hwnd, TIMER_HOVER_COLLAPSE_ID);
                    if state
                        .machine
                        .on_auto_collapse_timer_fired(state.cursor_inside_pill)
                    {
                        state.recompute_layouts_and_targets(false);
                    }
                }
                TIMER_TOAST_EXPIRE_ID => {
                    let _ = KillTimer(hwnd, TIMER_TOAST_EXPIRE_ID);
                    if state.machine.expire_system_toast() {
                        state.recompute_layouts_and_targets(false);
                    }
                }
                TIMER_POMODORO_TICK_ID => {
                    state.handle_pomodoro_tick();
                }
                TIMER_NOTIF_EXPIRE_ID => {
                    let _ = KillTimer(hwnd, TIMER_NOTIF_EXPIRE_ID);
                    if state.machine.dismiss_incoming_notification() {
                        state.recompute_layouts_and_targets(false);
                    }
                }
                TIMER_HUD_EXPIRE_ID => {
                    let _ = KillTimer(hwnd, TIMER_HUD_EXPIRE_ID);
                    if state.machine.expire_hardware_hud() {
                        state.recompute_layouts_and_targets(false);
                    }
                }
                TIMER_GPU_TRIM_ID => {
                    let _ = KillTimer(hwnd, TIMER_GPU_TRIM_ID);
                    let cmd = state.gpu_trim.on_timer_fired(state.animator.is_active());
                    state.apply_gpu_trim_command(cmd);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_CORE_EVENT => {
            match wparam.0 {
                CORE_EVENT_MEDIA => state.sync_media_from_bridge(),
                CORE_EVENT_BATTERY => state.sync_batteries_from_bridge(),
                CORE_EVENT_NOTIFICATIONS => state.sync_notifications_from_bridge(),
                CORE_EVENT_INCOMING_NOTIFICATION => {
                    state.handle_incoming_notification_from_bridge()
                }
                CORE_EVENT_STASH => state.sync_stash_from_bridge(),
                CORE_EVENT_CLIPBOARD => state.sync_clipboard_from_bridge(),
                CORE_EVENT_HARDWARE_HUD => state.handle_hardware_hud_from_bridge(),
                CORE_EVENT_DROPZONE_FEEDBACK => state.handle_dropzone_feedback_from_bridge(),
                CORE_EVENT_FULLSCREEN => state.handle_fullscreen_from_bridge(),
                CORE_EVENT_UPDATER => state.handle_updater_from_bridge(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_DROP_EVENT => {
            match wparam.0 {
                DROP_EVENT_ENTER => {
                    if state.machine.on_drag_enter() {
                        state.recompute_layouts_and_targets(false);
                    }
                }
                DROP_EVENT_LEAVE => {
                    if state.machine.on_drag_leave() {
                        state.recompute_layouts_and_targets(false);
                    }
                }
                DROP_EVENT_DROPPED => {
                    let paths = state.drop_target.take_dropped_paths();
                    if !paths.is_empty() {
                        state.core.borrow().add_dropped_files_async(paths);
                    }
                    let action = state.machine.on_drag_drop_files();
                    state.apply_timer_action(action);
                    state.recompute_layouts_and_targets(false);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
