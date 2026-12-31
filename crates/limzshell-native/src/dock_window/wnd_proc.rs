use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
use std::time::Instant;

use limzshell_core::services::controls::PowerAction;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{ClientToScreen, ScreenToClient};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallNextHookEx, CreatePopupMenu, DefWindowProcW, DestroyMenu, GetWindowLongPtrW,
    KillTimer, LoadCursorW, PostMessageW, SetCursor, SetForegroundWindow, TrackPopupMenu,
    GWLP_USERDATA, HHOOK, HTCLIENT, HTTRANSPARENT, IDC_ARROW, IDC_HAND, MA_NOACTIVATE, MF_GRAYED,
    MF_SEPARATOR, MF_STRING, MSLLHOOKSTRUCT, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
    WM_CAPTURECHANGED, WM_DESTROY, WM_DPICHANGED, WM_ENDSESSION, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCHITTEST, WM_QUERYENDSESSION, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SETCURSOR, WM_SETTINGCHANGE,
    WM_TIMER,
};

use crate::bridge::WM_APP_CORE_EVENT;
use crate::dock_layout::{hit_test_dock_point, DockHitTarget};
use crate::dock_state::{
    local_today, step_calendar_month, ControlCenterSubView, DockExpandMode, PendingPowerConfirm,
    PreviewTimerAction,
};
use crate::window::decode_lparam_coords;

use super::monitor::{clamp_dpi_scale, query_nominal_frame_dt_secs, query_reduced_motion};
use super::state::{
    apply_idle_hide_timer_tick, resolve_dock_hover_action, ActivePinDrag, ActiveSliderDrag,
    BottomDockState, DockHoverAction,
};
use super::{
    MENU_CMD_CLOSE_WINDOW, MENU_CMD_MOVE_LEFT, MENU_CMD_MOVE_RIGHT, MENU_CMD_TOGGLE_PIN,
    PIN_DRAG_THRESHOLD_DIP, TIMER_IDLE_HIDE_ID, TIMER_IDLE_POLL_ID, TIMER_MIXER_POLL_ID,
    TIMER_PREVIEW_CLOSE_ID, TIMER_PREVIEW_OPEN_ID, TIMER_TOOLTIP_DWELL_ID,
    WM_APP_DOCK_CLICK_OUTSIDE, WM_DISPLAYCHANGE, WM_MOUSELEAVE,
};

// Lock-free atomics for the on-demand click-outside WH_MOUSE_LL hook (active ONLY while a flyout is open).
pub(super) static DOCK_HOOK_HWND: AtomicIsize = AtomicIsize::new(0);
pub(super) static DOCK_FLY_L: AtomicI32 = AtomicI32::new(0);
pub(super) static DOCK_FLY_T: AtomicI32 = AtomicI32::new(0);
pub(super) static DOCK_FLY_R: AtomicI32 = AtomicI32::new(0);
pub(super) static DOCK_FLY_B: AtomicI32 = AtomicI32::new(0);
pub(super) static DOCK_TRIG_L: AtomicI32 = AtomicI32::new(0);
pub(super) static DOCK_TRIG_T: AtomicI32 = AtomicI32::new(0);
pub(super) static DOCK_TRIG_R: AtomicI32 = AtomicI32::new(0);
pub(super) static DOCK_TRIG_B: AtomicI32 = AtomicI32::new(0);

pub(super) unsafe extern "system" fn dock_click_outside_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN || msg == WM_MBUTTONDOWN {
            let raw_hwnd = DOCK_HOOK_HWND.load(Ordering::Acquire);
            if raw_hwnd != 0 && lparam.0 != 0 {
                let info = &*(lparam.0 as *const MSLLHOOKSTRUCT);
                let in_fly = info.pt.x >= DOCK_FLY_L.load(Ordering::Relaxed)
                    && info.pt.x <= DOCK_FLY_R.load(Ordering::Relaxed)
                    && info.pt.y >= DOCK_FLY_T.load(Ordering::Relaxed)
                    && info.pt.y <= DOCK_FLY_B.load(Ordering::Relaxed);
                let in_trig = info.pt.x >= DOCK_TRIG_L.load(Ordering::Relaxed)
                    && info.pt.x <= DOCK_TRIG_R.load(Ordering::Relaxed)
                    && info.pt.y >= DOCK_TRIG_T.load(Ordering::Relaxed)
                    && info.pt.y <= DOCK_TRIG_B.load(Ordering::Relaxed);
                if !in_fly && !in_trig {
                    let hwnd = HWND(raw_hwnd as *mut c_void);
                    let _ = PostMessageW(hwnd, WM_APP_DOCK_CLICK_OUTSIDE, WPARAM(0), LPARAM(0));
                }
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

pub(super) unsafe extern "system" fn dock_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut BottomDockState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *ptr;

    match msg {
        WM_NCHITTEST => {
            if state.effective_fullscreen_hidden() && state.animator.hide_progress.position > 0.85 {
                return LRESULT(HTTRANSPARENT as isize);
            }
            let (sx, sy) = decode_lparam_coords(lparam);
            let mut pt = POINT { x: sx, y: sy };
            if !ScreenToClient(hwnd, &mut pt).as_bool() {
                return LRESULT(HTTRANSPARENT as isize);
            }
            let lx = pt.x as f32 / state.scale;
            let ly = pt.y as f32 / state.scale;
            if !state.has_active_fullscreen_override()
                && state.idle_hide.hidden
                && state.animator.hide_progress.position > 0.85
            {
                return if state.layout.idle_reveal_strip.contains(lx, ly) {
                    LRESULT(HTCLIENT as isize)
                } else {
                    LRESULT(HTTRANSPARENT as isize)
                };
            }
            let hit = hit_test_dock_point(&state.layout, lx, ly);
            if hit == DockHitTarget::Outside {
                // Keep hover bridge inside center_island <-> preview_card interactive while preview is open.
                if state.preview.visible {
                    if let Some(ref preview) = state.layout.preview_card {
                        let min_y = preview.card.y.min(state.layout.center_island.y);
                        let max_y = preview
                            .card
                            .bottom()
                            .max(state.layout.center_island.bottom());
                        let bx0 = preview.card.x.min(state.layout.center_island.x);
                        let bx1 = preview.card.right().max(state.layout.center_island.right());
                        if lx >= bx0 && lx <= bx1 && ly >= min_y && ly <= max_y {
                            return LRESULT(HTCLIENT as isize);
                        }
                    }
                }
                LRESULT(HTTRANSPARENT as isize)
            } else {
                LRESULT(HTCLIENT as isize)
            }
        }
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_SETCURSOR => {
            let interactive = matches!(
                state.hovered,
                DockHitTarget::LeftCpuRamHit
                    | DockHitTarget::LeftWeatherHit
                    | DockHitTarget::LeftCaffeineHit
                    | DockHitTarget::WinSearchButton
                    | DockHitTarget::AppSlot(_)
                    | DockHitTarget::RightVolumeHit
                    | DockHitTarget::RightBrightnessHit
                    | DockHitTarget::RightStatusHit
                    | DockHitTarget::OpenSettings
                    | DockHitTarget::PreviewCardBody
                    | DockHitTarget::PreviewCloseButton
                    | DockHitTarget::PanelCollapseButton
                    | DockHitTarget::LeftTabSystem
                    | DockHitTarget::LeftTabWeather
                    | DockHitTarget::LeftSystemCaffeineButton
                    | DockHitTarget::LeftSystemTaskManagerButton
                    | DockHitTarget::LeftWeatherRefreshButton
                    | DockHitTarget::CalendarPrevMonth
                    | DockHitTarget::CalendarNextMonth
                    | DockHitTarget::CalendarToday
                    | DockHitTarget::RightControlsMuteButton
                    | DockHitTarget::RightControlsVolumeSlider
                    | DockHitTarget::RightControlsBrightnessSlider
                    | DockHitTarget::CcAudioOutputChip
                    | DockHitTarget::CcWifiToggle
                    | DockHitTarget::CcWifiExpand
                    | DockHitTarget::CcBtToggle
                    | DockHitTarget::CcBtExpand
                    | DockHitTarget::CcMicToggle
                    | DockHitTarget::CcSettingsButton
                    | DockHitTarget::CcAppMute(_)
                    | DockHitTarget::CcAppSlider(_)
                    | DockHitTarget::CcPowerLock
                    | DockHitTarget::CcPowerSleep
                    | DockHitTarget::CcPowerRestart
                    | DockHitTarget::CcPowerShutdown
                    | DockHitTarget::CcPowerConfirmYes
                    | DockHitTarget::CcPowerConfirmCancel
                    | DockHitTarget::CcSubViewBack
                    | DockHitTarget::CcSubViewScan
                    | DockHitTarget::CcSubViewRow(_)
            ) || state.slider_drag != ActiveSliderDrag::None;
            let cursor_id = if interactive { IDC_HAND } else { IDC_ARROW };
            if let Ok(cur) = LoadCursorW(None, cursor_id) {
                let _ = SetCursor(cur);
            }
            LRESULT(1)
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

            if state.idle_hide.hidden && !state.fullscreen_hidden {
                state.hovered = DockHitTarget::IdleEdgeReveal;
                if state.idle_hide.poll_reveal_dwell(true, Instant::now()) {
                    state
                        .animator
                        .set_fullscreen_hidden(state.effective_hidden());
                    state.last_frame = Instant::now();
                    state.recompute_layout();
                }
                return LRESULT(0);
            }
            state.sync_idle_auto_hide();

            if state.slider_drag != ActiveSliderDrag::None {
                state.handle_slider_value_at_x(lx, false);
                return LRESULT(0);
            }

            if let Some((from_idx, start_x)) = state.pin_drag_candidate {
                if state.active_pin_drag.is_none() && (lx - start_x).abs() > PIN_DRAG_THRESHOLD_DIP
                {
                    let _ = SetCapture(hwnd);
                    if state.preview.force_close() {
                        state.animator.set_preview_visible(
                            false,
                            state.preview.anchor_center_x,
                            true,
                        );
                        state.graphics.clear_preview_bitmap();
                    }
                    state.active_pin_drag = Some(ActivePinDrag {
                        from_idx,
                        target_idx: from_idx,
                        start_x,
                        current_x: lx,
                    });
                    state.dismiss_tooltip();
                }
            }
            if let Some(ref mut drag) = state.active_pin_drag {
                let pinned_count = state.pinned_apps.len().min(state.layout.app_slots.len());
                drag.current_x = lx;
                if pinned_count > 0 {
                    let mut best_idx = 0usize;
                    let mut best_dist = f32::MAX;
                    for (i, r) in state.layout.app_slots.iter().take(pinned_count).enumerate() {
                        let dist = (lx - (r.x + r.width * 0.5)).abs();
                        if dist < best_dist {
                            best_dist = dist;
                            best_idx = i;
                        }
                    }
                    drag.target_idx = best_idx;
                }
                state.dirty = true;
                return LRESULT(0);
            }

            let next_hit = hit_test_dock_point(&state.layout, lx, ly);
            if next_hit != state.hovered {
                state.hovered = next_hit;
                let over_slot = matches!(next_hit, DockHitTarget::AppSlot(_));
                state.animator.set_hover_slot_active(over_slot);
                state.last_frame = Instant::now();
                state.dirty = true;

                let blocked = state.is_tooltip_blocked();
                let had_tooltip = state.tooltip.visible_target().is_some();
                let tt_action = state.tooltip.on_hover_changed(next_hit, blocked);
                state.apply_tooltip_timer_action(tt_action);
                if had_tooltip && state.tooltip.visible_target().is_none() {
                    state.sync_window_region();
                }

                if !state.expand_mode.is_open() {
                    match resolve_dock_hover_action(next_hit) {
                        DockHoverAction::InspectAppSlot(idx) => {
                            if let (Some(slot), Some(slot_rect)) =
                                (state.slots.get(idx), state.layout.app_slots.get(idx))
                            {
                                if let Some(target_hwnd) = slot.primary_hwnd {
                                    let center_x = slot_rect.x + slot_rect.width * 0.5;
                                    let action = state.preview.on_hover_running_slot(
                                        &slot.app_key,
                                        target_hwnd,
                                        &slot.active_title,
                                        slot.is_minimized,
                                        center_x,
                                    );
                                    state.apply_preview_action(action);
                                } else {
                                    let action = state.preview.on_hover_non_running_or_outside();
                                    state.apply_preview_action(action);
                                }
                            }
                        }
                        DockHoverAction::KeepPreviewOpen => {
                            state.apply_preview_action(PreviewTimerAction::CancelAll);
                        }
                        DockHoverAction::ClosePreview => {
                            let action = state.preview.on_hover_non_running_or_outside();
                            state.apply_preview_action(action);
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            state.tracking_mouse = false;
            state.hovered = DockHitTarget::Outside;
            state.pressed = DockHitTarget::Outside;
            state.animator.set_hover_slot_active(false);
            state.dismiss_tooltip();
            let action = state.preview.on_hover_non_running_or_outside();
            state.apply_preview_action(action);
            state.sync_idle_auto_hide();
            state.dirty = true;
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            state.dismiss_tooltip();
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / state.scale;
            let ly = cy as f32 / state.scale;

            if state.idle_hide.hidden && !state.fullscreen_hidden {
                state.hovered = DockHitTarget::IdleEdgeReveal;
                state.reveal_from_idle();
                return LRESULT(0);
            }
            state.sync_idle_auto_hide();
            let target = hit_test_dock_point(&state.layout, lx, ly);

            if target == DockHitTarget::RightControlsVolumeSlider {
                state.slider_drag = ActiveSliderDrag::Volume;
                state.pressed = target;
                let _ = SetCapture(hwnd);
                state.handle_slider_value_at_x(lx, true);
                return LRESULT(0);
            }
            if target == DockHitTarget::RightControlsBrightnessSlider && state.brightness_supported
            {
                state.slider_drag = ActiveSliderDrag::Brightness;
                state.pressed = target;
                let _ = SetCapture(hwnd);
                state.handle_slider_value_at_x(lx, true);
                return LRESULT(0);
            }
            if let DockHitTarget::CcAppSlider(row_idx) = target {
                state.slider_drag = ActiveSliderDrag::AppMixer(row_idx);
                state.pressed = target;
                let _ = SetCapture(hwnd);
                state.handle_slider_value_at_x(lx, true);
                return LRESULT(0);
            }

            if let DockHitTarget::AppSlot(idx) = target {
                if state.slots.get(idx).is_some_and(|s| s.is_pinned) {
                    state.pin_drag_candidate = Some((idx, lx));
                }
            }
            state.pressed = target;
            state.dirty = true;
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / state.scale;
            let ly = cy as f32 / state.scale;

            if state.idle_hide.hidden && !state.fullscreen_hidden {
                state.hovered = DockHitTarget::IdleEdgeReveal;
                state.reveal_from_idle();
                return LRESULT(0);
            }
            state.sync_idle_auto_hide();

            if state.slider_drag != ActiveSliderDrag::None {
                let was_hud_slider = matches!(
                    state.slider_drag,
                    ActiveSliderDrag::Volume | ActiveSliderDrag::Brightness
                );
                state.handle_slider_value_at_x(lx, true);
                if was_hud_slider {
                    state.last_cc_hud_dispatch = Some(Instant::now());
                }
                state.slider_drag = ActiveSliderDrag::None;
                state.pressed = DockHitTarget::Outside;
                let _ = ReleaseCapture();
                state.dirty = true;
                return LRESULT(0);
            }

            state.pin_drag_candidate = None;
            if let Some(drag) = state.active_pin_drag.take() {
                state.pressed = DockHitTarget::Outside;
                let _ = ReleaseCapture();
                if state.core.borrow().reorder_pinned_apps(
                    &mut state.pinned_apps,
                    drag.from_idx,
                    drag.target_idx,
                ) {
                    state.rebuild_slots_and_icons();
                } else {
                    state.dirty = true;
                }
                return LRESULT(0);
            }

            let target = hit_test_dock_point(&state.layout, lx, ly);
            let pressed = state.pressed;
            state.pressed = DockHitTarget::Outside;
            state.dirty = true;
            if target == pressed {
                match target {
                    DockHitTarget::PanelCollapseButton => {
                        state.set_expand_mode(DockExpandMode::None);
                    }
                    DockHitTarget::LeftTabSystem => {
                        state.set_expand_mode(DockExpandMode::LeftSystem);
                    }
                    DockHitTarget::LeftTabWeather => {
                        state.set_expand_mode(DockExpandMode::LeftWeather);
                    }
                    DockHitTarget::LeftCpuRamHit => {
                        let next = state.expand_mode.toggle(DockExpandMode::LeftSystem);
                        state.set_expand_mode(next);
                    }
                    DockHitTarget::LeftWeatherHit => {
                        let next = state.expand_mode.toggle(DockExpandMode::LeftWeather);
                        state.set_expand_mode(next);
                    }
                    DockHitTarget::LeftCaffeineHit | DockHitTarget::LeftSystemCaffeineButton => {
                        state.caffeine = state.core.borrow().toggle_caffeine();
                        state.dirty = true;
                    }
                    DockHitTarget::LeftSystemTaskManagerButton => {
                        state.core.borrow().launch_task_manager();
                        state.set_expand_mode(DockExpandMode::None);
                    }
                    DockHitTarget::LeftWeatherRefreshButton => {
                        state.core.borrow().refresh_weather_async();
                    }
                    DockHitTarget::CalendarPrevMonth => {
                        let (y, m) = step_calendar_month(
                            state.calendar_view_year,
                            state.calendar_view_month,
                            -1,
                        );
                        state.calendar_view_year = y;
                        state.calendar_view_month = m;
                        state.recompute_layout();
                    }
                    DockHitTarget::CalendarNextMonth => {
                        let (y, m) = step_calendar_month(
                            state.calendar_view_year,
                            state.calendar_view_month,
                            1,
                        );
                        state.calendar_view_year = y;
                        state.calendar_view_month = m;
                        state.recompute_layout();
                    }
                    DockHitTarget::CalendarToday => {
                        let now_date = local_today();
                        state.today = now_date;
                        state.calendar_view_year = now_date.year;
                        state.calendar_view_month = now_date.month;
                        state.recompute_layout();
                    }
                    DockHitTarget::RightVolumeHit
                    | DockHitTarget::RightBrightnessHit
                    | DockHitTarget::RightStatusHit => {
                        let next = state.expand_mode.toggle(DockExpandMode::RightControls);
                        state.set_expand_mode(next);
                    }
                    DockHitTarget::RightControlsMuteButton => {
                        state.last_cc_hud_dispatch = Some(Instant::now());
                        state.core.borrow().toggle_master_mute_async();
                    }
                    DockHitTarget::CcAudioOutputChip => {
                        state.cc_subview = ControlCenterSubView::AudioOutputs;
                        state.subview_scroll = 0;
                        state.core.borrow().refresh_audio_outputs_async();
                        state.sync_morph_targets(false);
                        state.last_frame = Instant::now();
                        state.recompute_layout();
                    }
                    DockHitTarget::CcWifiToggle => {
                        state.core.borrow().toggle_wifi_radio_async();
                    }
                    DockHitTarget::CcWifiExpand => {
                        state.cc_subview = ControlCenterSubView::WifiList;
                        state.subview_scroll = 0;
                        state.core.borrow().refresh_wifi_list_async(false);
                        state.sync_morph_targets(false);
                        state.last_frame = Instant::now();
                        state.recompute_layout();
                    }
                    DockHitTarget::CcBtToggle => {
                        state.core.borrow().toggle_bluetooth_radio_async();
                    }
                    DockHitTarget::CcBtExpand => {
                        state.cc_subview = ControlCenterSubView::BluetoothList;
                        state.subview_scroll = 0;
                        state.core.borrow().refresh_bt_list_async();
                        state.sync_morph_targets(false);
                        state.last_frame = Instant::now();
                        state.recompute_layout();
                    }
                    DockHitTarget::CcMicToggle => {
                        state.core.borrow().toggle_microphone_mute_async();
                    }
                    DockHitTarget::CcSettingsButton | DockHitTarget::OpenSettings => {
                        state.pending_open_settings = true;
                    }
                    DockHitTarget::CcAppMute(row_idx) => {
                        if let Some(sess) =
                            state.audio_sessions.get_mut(state.mixer_scroll + row_idx)
                        {
                            let next_muted = !sess.is_muted;
                            sess.is_muted = next_muted;
                            let sid = sess.session_id.clone();
                            state
                                .core
                                .borrow()
                                .set_app_session_mute_async(sid, next_muted);
                            state.dirty = true;
                        }
                    }
                    DockHitTarget::CcPowerLock => {
                        state.set_expand_mode(DockExpandMode::None);
                        state
                            .core
                            .borrow()
                            .execute_power_action_async(PowerAction::Lock);
                    }
                    DockHitTarget::CcPowerSleep => {
                        state.set_expand_mode(DockExpandMode::None);
                        state
                            .core
                            .borrow()
                            .execute_power_action_async(PowerAction::Sleep);
                    }
                    DockHitTarget::CcPowerRestart => {
                        state.power_confirm = PendingPowerConfirm::Restart;
                        state.recompute_layout();
                    }
                    DockHitTarget::CcPowerShutdown => {
                        state.power_confirm = PendingPowerConfirm::Shutdown;
                        state.recompute_layout();
                    }
                    DockHitTarget::CcPowerConfirmYes => {
                        let act = match state.power_confirm {
                            PendingPowerConfirm::Restart => Some(PowerAction::Restart),
                            PendingPowerConfirm::Shutdown => Some(PowerAction::Shutdown),
                            PendingPowerConfirm::None => None,
                        };
                        state.power_confirm = PendingPowerConfirm::None;
                        state.set_expand_mode(DockExpandMode::None);
                        if let Some(a) = act {
                            state.core.borrow().execute_power_action_async(a);
                        }
                    }
                    DockHitTarget::CcPowerConfirmCancel => {
                        state.power_confirm = PendingPowerConfirm::None;
                        state.recompute_layout();
                    }
                    DockHitTarget::CcSubViewBack => {
                        state.cc_subview = ControlCenterSubView::Main;
                        state.subview_scroll = 0;
                        state.sync_morph_targets(false);
                        state.last_frame = Instant::now();
                        state.recompute_layout();
                    }
                    DockHitTarget::CcSubViewScan => {
                        if state.cc_subview == ControlCenterSubView::WifiList {
                            state.core.borrow().refresh_wifi_list_async(true);
                        } else if state.cc_subview == ControlCenterSubView::BluetoothList {
                            state.core.borrow().refresh_bt_list_async();
                        } else if state.cc_subview == ControlCenterSubView::AudioOutputs {
                            state.core.borrow().refresh_audio_outputs_async();
                        }
                    }
                    DockHitTarget::CcSubViewRow(idx) => {
                        if state.cc_subview == ControlCenterSubView::WifiList {
                            if let Some(net) = state.wifi_networks.get(state.subview_scroll + idx) {
                                if net.is_connected {
                                    state.core.borrow().disconnect_wifi_async();
                                } else {
                                    state.core.borrow().connect_wifi_async(net.ssid.clone());
                                }
                            }
                        } else if state.cc_subview == ControlCenterSubView::AudioOutputs {
                            let target_id = state
                                .audio_outputs
                                .get(state.subview_scroll + idx)
                                .map(|d| d.id.clone());
                            if let Some(id) = target_id {
                                for dev in &mut state.audio_outputs {
                                    dev.is_default = dev.id == id;
                                }
                                state.core.borrow().set_default_audio_output_async(id);
                                state.dirty = true;
                            }
                        }
                    }
                    DockHitTarget::WinSearchButton => {
                        state.set_expand_mode(DockExpandMode::None);
                        state.pending_toggle_search = true;
                    }
                    DockHitTarget::AppSlot(idx) => {
                        state.set_expand_mode(DockExpandMode::None);
                        if let Some(slot) = state.slots.get(idx) {
                            if let Some(target_hwnd) = slot.primary_hwnd {
                                state.core.borrow().focus_or_toggle_window(target_hwnd);
                            } else if let Some(ref lp) = slot.launch_path {
                                state
                                    .core
                                    .borrow()
                                    .launch_app_async(lp.clone(), slot.args.clone());
                            }
                        }
                    }
                    DockHitTarget::PreviewCardBody => {
                        if let Some(target_hwnd) = state.preview.target_hwnd {
                            state.core.borrow().activate_window(target_hwnd);
                            if state.preview.force_close() {
                                state.animator.set_preview_visible(
                                    false,
                                    state.preview.anchor_center_x,
                                    false,
                                );
                                state.recompute_layout();
                            }
                        }
                    }
                    DockHitTarget::PreviewCloseButton => {
                        if let Some(target_hwnd) = state.preview.target_hwnd {
                            state.core.borrow().close_window(target_hwnd);
                            if state.preview.force_close() {
                                state.animator.set_preview_visible(
                                    false,
                                    state.preview.anchor_center_x,
                                    false,
                                );
                                state.graphics.clear_preview_bitmap();
                                state.recompute_layout();
                            }
                        }
                    }
                    _ => {}
                }
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            if state.slider_drag != ActiveSliderDrag::None
                || state.active_pin_drag.is_some()
                || state.pin_drag_candidate.is_some()
            {
                state.slider_drag = ActiveSliderDrag::None;
                state.active_pin_drag = None;
                state.pin_drag_candidate = None;
                state.pressed = DockHitTarget::Outside;
                state.dirty = true;
            }
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let target = hit_test_dock_point(
                &state.layout,
                cx as f32 / state.scale,
                cy as f32 / state.scale,
            );
            if let DockHitTarget::AppSlot(idx) = target {
                if let Some(target_hwnd) = state.slots.get(idx).and_then(|s| s.primary_hwnd) {
                    state.core.borrow().close_window(target_hwnd);
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let target = hit_test_dock_point(
                &state.layout,
                cx as f32 / state.scale,
                cy as f32 / state.scale,
            );
            if let DockHitTarget::AppSlot(idx) = target {
                if let Some(slot) = state.slots.get(idx).cloned() {
                    let mut pt = POINT { x: cx, y: cy };
                    let _ = ClientToScreen(hwnd, &mut pt);
                    if let Ok(hmenu) = CreatePopupMenu() {
                        if slot.is_pinned {
                            let left_flags = if idx == 0 {
                                MF_STRING | MF_GRAYED
                            } else {
                                MF_STRING
                            };
                            let right_flags = if idx + 1 >= state.pinned_apps.len() {
                                MF_STRING | MF_GRAYED
                            } else {
                                MF_STRING
                            };
                            let _ =
                                AppendMenuW(hmenu, left_flags, MENU_CMD_MOVE_LEFT, w!("Move Left"));
                            let _ = AppendMenuW(
                                hmenu,
                                right_flags,
                                MENU_CMD_MOVE_RIGHT,
                                w!("Move Right"),
                            );
                            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                            let _ = AppendMenuW(
                                hmenu,
                                MF_STRING,
                                MENU_CMD_TOGGLE_PIN,
                                w!("Unpin from Dock"),
                            );
                        } else {
                            let _ = AppendMenuW(
                                hmenu,
                                MF_STRING,
                                MENU_CMD_TOGGLE_PIN,
                                w!("Pin to Dock"),
                            );
                        }
                        if slot.primary_hwnd.is_some() {
                            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, PCWSTR::null());
                            let _ = AppendMenuW(
                                hmenu,
                                MF_STRING,
                                MENU_CMD_CLOSE_WINDOW,
                                w!("Close Window"),
                            );
                        }
                        let _ = SetForegroundWindow(hwnd);
                        state.context_menu_open = true;
                        state.sync_idle_auto_hide();
                        let cmd = TrackPopupMenu(
                            hmenu,
                            TPM_LEFTALIGN | TPM_RETURNCMD | TPM_NONOTIFY,
                            pt.x,
                            pt.y,
                            0,
                            hwnd,
                            None,
                        );
                        state.context_menu_open = false;
                        state.sync_idle_auto_hide();
                        let _ = DestroyMenu(hmenu);
                        match cmd.0 as usize {
                            MENU_CMD_MOVE_LEFT if idx > 0 => {
                                if state.core.borrow().reorder_pinned_apps(
                                    &mut state.pinned_apps,
                                    idx,
                                    idx - 1,
                                ) {
                                    state.rebuild_slots_and_icons();
                                }
                            }
                            MENU_CMD_MOVE_RIGHT if idx + 1 < state.pinned_apps.len() => {
                                if state.core.borrow().reorder_pinned_apps(
                                    &mut state.pinned_apps,
                                    idx,
                                    idx + 1,
                                ) {
                                    state.rebuild_slots_and_icons();
                                }
                            }
                            MENU_CMD_TOGGLE_PIN => {
                                state.core.borrow().toggle_pin_app(
                                    &mut state.pinned_apps,
                                    &slot.app_key,
                                    &slot.name,
                                    slot.launch_path.as_deref(),
                                );
                                state.rebuild_slots_and_icons();
                            }
                            MENU_CMD_CLOSE_WINDOW => {
                                if let Some(target_hwnd) = slot.primary_hwnd {
                                    state.core.borrow().close_window(target_hwnd);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as u16) as i16;
            if matches!(
                state.hovered,
                DockHitTarget::RightVolumeHit | DockHitTarget::RightControlsVolumeSlider
            ) {
                if state.expand_mode == DockExpandMode::RightControls
                    || state.hovered == DockHitTarget::RightControlsVolumeSlider
                {
                    state.last_cc_hud_dispatch = Some(Instant::now());
                }
                let step = if delta > 0 { 2 } else { -2 };
                state.core.borrow().adjust_master_volume_delta_async(step);
            } else if matches!(
                state.hovered,
                DockHitTarget::RightBrightnessHit | DockHitTarget::RightControlsBrightnessSlider
            ) {
                if state.expand_mode == DockExpandMode::RightControls
                    || state.hovered == DockHitTarget::RightControlsBrightnessSlider
                {
                    state.last_cc_hud_dispatch = Some(Instant::now());
                }
                let step = if delta > 0 { 5 } else { -5 };
                state.core.borrow().adjust_brightness_delta_async(step);
            } else if state.expand_mode == DockExpandMode::RightControls {
                if state.cc_subview == ControlCenterSubView::Main && state.audio_sessions.len() > 3
                {
                    let max_s = state.audio_sessions.len().saturating_sub(3);
                    if delta < 0 {
                        state.mixer_scroll = (state.mixer_scroll + 1).min(max_s);
                    } else {
                        state.mixer_scroll = state.mixer_scroll.saturating_sub(1);
                    }
                    state.recompute_layout();
                } else if state.cc_subview != ControlCenterSubView::Main {
                    let total = match state.cc_subview {
                        ControlCenterSubView::WifiList => state.wifi_networks.len(),
                        ControlCenterSubView::BluetoothList => state.bt_devices.len(),
                        ControlCenterSubView::AudioOutputs => state.audio_outputs.len(),
                        ControlCenterSubView::Main => 0,
                    };
                    let max_s = total.saturating_sub(6);
                    if delta < 0 {
                        state.subview_scroll = (state.subview_scroll + 1).min(max_s);
                    } else {
                        state.subview_scroll = state.subview_scroll.saturating_sub(1);
                    }
                    state.recompute_layout();
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 && state.expand_mode.is_open() {
                state.set_expand_mode(DockExpandMode::None);
            }
            LRESULT(0)
        }
        WM_APP_DOCK_CLICK_OUTSIDE => {
            if state.expand_mode.is_open() {
                state.set_expand_mode(DockExpandMode::None);
            }
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_MIXER_POLL_ID => {
                    if state.expand_mode == DockExpandMode::RightControls
                        && state.cc_subview == ControlCenterSubView::Main
                    {
                        state.core.borrow().refresh_audio_sessions_async();
                    } else {
                        let _ = KillTimer(hwnd, TIMER_MIXER_POLL_ID);
                    }
                }
                TIMER_PREVIEW_OPEN_ID => {
                    let _ = KillTimer(hwnd, TIMER_PREVIEW_OPEN_ID);
                    if !state.expand_mode.is_open() {
                        if let Some(target_hwnd) = state.preview.on_open_timer_fired() {
                            state.dismiss_tooltip();
                            state.animator.set_preview_visible(
                                true,
                                state.preview.anchor_center_x,
                                true,
                            );
                            state
                                .core
                                .borrow()
                                .request_window_preview_async(target_hwnd);
                            state.last_frame = Instant::now();
                            state.recompute_layout();
                        }
                    }
                }
                TIMER_PREVIEW_CLOSE_ID => {
                    let _ = KillTimer(hwnd, TIMER_PREVIEW_CLOSE_ID);
                    if state.preview.on_close_timer_fired() {
                        state.animator.set_preview_visible(
                            false,
                            state.preview.anchor_center_x,
                            false,
                        );
                        state.last_frame = Instant::now();
                        state.recompute_layout();
                    }
                }
                TIMER_IDLE_HIDE_ID => {
                    let _ = KillTimer(hwnd, TIMER_IDLE_HIDE_ID);
                    if state.fullscreen_hidden {
                        state.idle_hide.timer_armed = false;
                        return LRESULT(0);
                    }
                    let keep_visible = state.should_keep_visible_for_idle_hide();
                    if apply_idle_hide_timer_tick(
                        &mut state.idle_hide,
                        state.fullscreen_hidden,
                        keep_visible,
                    ) {
                        state
                            .animator
                            .set_fullscreen_hidden(state.effective_hidden());
                        state.last_frame = Instant::now();
                        state.recompute_layout();
                    }
                }
                TIMER_IDLE_POLL_ID => {
                    if !state.idle_hide.enabled || state.fullscreen_hidden {
                        state.sync_idle_poll_timer();
                    } else if state.idle_hide.hidden {
                        let in_strip = state.is_cursor_in_idle_reveal_strip();
                        if state.idle_hide.poll_reveal_dwell(in_strip, Instant::now()) {
                            state
                                .animator
                                .set_fullscreen_hidden(state.effective_hidden());
                            state.last_frame = Instant::now();
                            state.recompute_layout();
                        }
                    } else {
                        state.sync_idle_auto_hide();
                    }
                }
                TIMER_TOOLTIP_DWELL_ID => {
                    let _ = KillTimer(hwnd, TIMER_TOOLTIP_DWELL_ID);
                    let blocked = state.is_tooltip_blocked();
                    if state.tooltip.on_timer_fired(blocked) {
                        state.dirty = true;
                        state.sync_window_region();
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_APP_CORE_EVENT => {
            state.sync_from_core_event(wparam.0);
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if new_dpi > 0 {
                state.scale = clamp_dpi_scale(new_dpi);
                state.nominal_frame_dt = query_nominal_frame_dt_secs();
                state.reposition_and_resize();
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            state.nominal_frame_dt = query_nominal_frame_dt_secs();
            state.pending_display_change = true;
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            state.reduced_motion = query_reduced_motion();
            LRESULT(0)
        }
        WM_QUERYENDSESSION => {
            state.core.borrow_mut().shutdown();
            LRESULT(1)
        }
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                state.core.borrow_mut().shutdown();
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
