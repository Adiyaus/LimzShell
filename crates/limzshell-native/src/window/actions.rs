use limzshell_core::models::PomodoroPhase;
use limzshell_core::services::media::MediaAction;

use crate::graphics::StashListEntry;
use crate::layout::HitTarget;
use crate::pomodoro::{
    stop_completion_chime, FOCUS_PRESET_MINUTES, LONG_BREAK_MINUTES, SHORT_BREAK_MINUTES,
};
use crate::state_machine::{ActiveTab, StashFilter, TimerAction};

use super::state::TopPillState;

pub(super) fn handle_click_target(state: &mut TopPillState, target: HitTarget) {
    match target {
        HitTarget::Outside | HitTarget::MediaSeekTrack => {}
        HitTarget::PillBody | HitTarget::HeaderBar => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::Close => {
            if state.machine.close_manual() {
                state.recompute_layouts_and_targets(false);
            }
        }
        HitTarget::TabMedia => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.switch_active_tab(ActiveTab::Media);
        }
        HitTarget::TabPomodoro => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.switch_active_tab(ActiveTab::Pomodoro);
        }
        HitTarget::TabStash => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.switch_active_tab(ActiveTab::Stash);
        }
        HitTarget::TabBattery => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.switch_active_tab(ActiveTab::Battery);
        }
        HitTarget::TabNotifications => {
            let action = state.machine.on_pill_click(
                state.media.has_session,
                state.pomodoro.phase,
                state.pomodoro.is_running,
            );
            state.apply_timer_action(action);
            state.switch_active_tab(ActiveTab::Notifications);
        }
        HitTarget::MediaPrev => {
            if state.media.has_session {
                state.core.borrow().send_media_action(MediaAction::Previous);
            }
        }
        HitTarget::MediaPlayPause => {
            if state.media.has_session {
                state
                    .core
                    .borrow()
                    .send_media_action(MediaAction::PlayPause);
            }
        }
        HitTarget::MediaNext => {
            if state.media.has_session {
                state.core.borrow().send_media_action(MediaAction::Next);
            }
        }
        HitTarget::PomoPresetFocus => {
            state
                .pomodoro
                .select_preset(PomodoroPhase::Focus, FOCUS_PRESET_MINUTES);
            state.sync_pomodoro_timer();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::PomoPresetShort => {
            state
                .pomodoro
                .select_preset(PomodoroPhase::ShortBreak, SHORT_BREAK_MINUTES);
            state.sync_pomodoro_timer();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::PomoPresetLong => {
            state
                .pomodoro
                .select_preset(PomodoroPhase::LongBreak, LONG_BREAK_MINUTES);
            state.sync_pomodoro_timer();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::PomoToggleRun => {
            state.pomodoro.toggle_run();
            state.sync_pomodoro_timer();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::PomoReset => {
            state.pomodoro.reset();
            state.sync_pomodoro_timer();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::PomoSkip => {
            let _ = state.pomodoro.skip();
            state.sync_pomodoro_timer();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::BatteryScan => {
            state.core.borrow().refresh_batteries_async();
        }
        HitTarget::NotifToggleDnd => {
            state.notifications = state.core.borrow().toggle_dnd();
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::NotifClearAll => {
            state.notifications = state.core.borrow().clear_all_notifications();
            state.notif_scroll_target = 0.0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::NotifDismissRow(idx) => {
            if let Some(id) = state.notifications.items.get(idx).map(|n| n.id.clone()) {
                state.notifications = state.core.borrow().dismiss_notification(&id);
                state.recompute_layouts_and_targets(true);
            }
        }
        HitTarget::StashFilterAll => {
            state.machine.stash_filter = StashFilter::All;
            state.stash_scroll_target = 0.0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::StashFilterClipboard => {
            state.machine.stash_filter = StashFilter::Clipboard;
            state.stash_scroll_target = 0.0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::StashFilterFiles => {
            state.machine.stash_filter = StashFilter::Files;
            state.stash_scroll_target = 0.0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::StashClearUnpinned => {
            let (stash_items, clip_items) =
                state.core.borrow().clear_unpinned_stash_and_clipboard();
            state.stash_items = stash_items;
            state.clipboard_items = clip_items;
            state.stash_scroll_target = 0.0;
            state.recompute_layouts_and_targets(true);
        }
        HitTarget::StashRowCopy(idx) => {
            let action = state
                .filtered_stash_entries()
                .get(idx)
                .map(|entry| match *entry {
                    StashListEntry::File(f) => (true, f.path.clone()),
                    StashListEntry::Clipboard(c) => (false, c.id.clone()),
                });
            if let Some((is_file, key)) = action {
                if is_file {
                    state.core.borrow().copy_stash_file_async(key);
                } else {
                    state.core.borrow().copy_clipboard_item_async(key);
                }
            }
        }
        HitTarget::StashRowPin(idx) => {
            let clip_id = state
                .filtered_stash_entries()
                .get(idx)
                .and_then(|entry| match *entry {
                    StashListEntry::Clipboard(c) => Some(c.id.clone()),
                    StashListEntry::File(_) => None,
                });
            if let Some(id) = clip_id {
                state.clipboard_items = state.core.borrow().toggle_pin_clipboard_item(&id);
                state.recompute_layouts_and_targets(true);
            }
        }
        HitTarget::StashRowZip(idx) => {
            let file_path =
                state
                    .filtered_stash_entries()
                    .get(idx)
                    .and_then(|entry| match *entry {
                        StashListEntry::File(f) => Some(f.path.clone()),
                        StashListEntry::Clipboard(_) => None,
                    });
            if let Some(path) = file_path {
                state.core.borrow().dropzone_zip_async(path);
            }
        }
        HitTarget::StashRowConvertPng(idx) => {
            let file_path =
                state
                    .filtered_stash_entries()
                    .get(idx)
                    .and_then(|entry| match *entry {
                        StashListEntry::File(f) => Some(f.path.clone()),
                        StashListEntry::Clipboard(_) => None,
                    });
            if let Some(path) = file_path {
                state.core.borrow().dropzone_convert_png_async(path);
            }
        }
        HitTarget::StashRowReveal(idx) => {
            let file_path =
                state
                    .filtered_stash_entries()
                    .get(idx)
                    .and_then(|entry| match *entry {
                        StashListEntry::File(f) => Some(f.path.clone()),
                        StashListEntry::Clipboard(_) => None,
                    });
            if let Some(path) = file_path {
                state.core.borrow().dropzone_reveal_async(path);
            }
        }
        HitTarget::StashRowDelete(idx) => {
            let target = state
                .filtered_stash_entries()
                .get(idx)
                .map(|entry| match *entry {
                    StashListEntry::File(f) => (true, f.id.clone()),
                    StashListEntry::Clipboard(c) => (false, c.id.clone()),
                });
            if let Some((is_file, id)) = target {
                if is_file {
                    state.stash_items = state.core.borrow().remove_stash_item(&id);
                } else {
                    state.clipboard_items = state.core.borrow().delete_clipboard_item(&id);
                }
                state.recompute_layouts_and_targets(true);
            }
        }
        HitTarget::IncomingNotifOpen => {
            let action = state.machine.open_incoming_notification();
            state.apply_timer_action(action);
            if state.notifications.unread_count > 0 {
                state.notifications = state.core.borrow().mark_notifications_read();
            }
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::IncomingNotifDismiss => {
            state.machine.dismiss_incoming_notification();
            state.apply_timer_action(TimerAction::CancelNotificationExpire);
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::AlertPrimary => {
            stop_completion_chime();
            if let Some(alert) = state.machine.pomodoro_alert {
                state.pomodoro.start_next_from_alert(alert.finished_phase);
                state.sync_pomodoro_timer();
            }
            state.machine.resolve_pomodoro_alert();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::AlertDismiss => {
            stop_completion_chime();
            state.machine.resolve_pomodoro_alert();
            state.recompute_layouts_and_targets(false);
        }
        HitTarget::ToastDismiss => {
            state.machine.expire_system_toast();
            state.apply_timer_action(TimerAction::CancelToastExpire);
            state.recompute_layouts_and_targets(false);
        }
    }
}
