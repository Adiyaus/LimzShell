use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use limzshell_core::models::{AppLaunchStat, InstalledApp};
use limzshell_core::os::wic::image_bytes_to_rgba;
use limzshell_core::services::search::fuzzy_search_apps;
use limzshell_core::services::stash::copy_unicode_text_to_clipboard;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, KillTimer, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow,
    HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW,
};

use crate::bridge::CoreBridge;
use crate::dock_state::PendingPowerConfirm;
use crate::dock_window::EmbeddedBodySnapshot;
use crate::gpu::{ensure_lazy_window_surface, SharedGraphicsDevice, WindowRenderSurface};
use crate::layout::RectF;
use crate::spring::{
    compute_dock_overlay_window_pos, DockCenterAnchorSnapshot, OverlayMorphPhase,
    OverlayMorphState, MAX_DT_SECS,
};
use crate::theme::ThemePalette;
use crate::window::{apply_window_region, compute_dock_overlay_region_rects, RegionRect};

use super::calc::{evaluate_quick_calc, QuickCalcResult};
use super::list::{
    az_jump_rail_metrics, build_flat_az_list, search_power_button_rects,
    select_frequent_app_indices, FlatAzEntry,
};
use super::render::{create_d2d_bitmap_rgba, SearchFormats};
use super::{
    AZ_LETTERS, AZ_RAIL_HEIGHT, AZ_RAIL_TOP_OFFSET, CARET_BLINK_MS, MAX_SEARCH_ICON_CACHE,
    SEARCH_BODY_HEIGHT_DIP, SEARCH_BODY_WIDTH_DIP, SEARCH_CANVAS_HEIGHT_DIP,
    SEARCH_CANVAS_WIDTH_DIP, SEARCH_EDGE_INSET_DIP, TIMER_SEARCH_CARET_ID,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SearchHit {
    #[default]
    None,
    ClearBtn,
    CalcResult,
    FreqApp(usize),
    ListRow(usize),
    AzLetter(usize),
    PowerLock,
    PowerSleep,
    PowerRestart,
    PowerShutdown,
    PowerConfirmYes,
    PowerConfirmCancel,
}

pub(super) struct WinSearchState {
    pub(super) hwnd: HWND,
    pub(super) scale: f32,
    pub(super) prev_foreground: Option<HWND>,
    pub(super) palette: ThemePalette,
    pub(super) gpu: Rc<RefCell<SharedGraphicsDevice>>,
    pub(super) surface: Option<WindowRenderSurface>,
    pub(super) formats: SearchFormats,
    pub(super) core: Rc<RefCell<CoreBridge>>,
    pub(super) icon_bitmaps: HashMap<String, ID2D1Bitmap1>,
    pub(super) apps: Vec<InstalledApp>,
    pub(super) launch_stats: Vec<AppLaunchStat>,
    pub(super) frequent_indices: Vec<usize>,
    pub(super) flat_az: Vec<FlatAzEntry>,
    pub(super) filtered_indices: Vec<usize>,
    pub(super) calc_result: Option<QuickCalcResult>,
    pub(super) query: String,
    pub(super) cursor_pos: usize,
    pub(super) caret_visible: bool,
    pub(super) selected_row: usize,
    pub(super) scroll_offset: usize,
    pub(super) hovered: SearchHit,
    pub(super) power_confirm: PendingPowerConfirm,
    pub(super) morph: OverlayMorphState,
    pub(super) anchor_monitor_rect: RECT,
    pub(super) win_y_px: i32,
    pub(super) last_win_x_px: Option<i32>,
    pub(super) last_win_y_px: Option<i32>,
    pub(super) embedded_w: f32,
    pub(super) embedded_h: f32,
    pub(super) embedded_alpha: f32,
    pub(super) capsule_center_x: f32,
    pub(super) last_frame: Instant,
    pub(super) last_region_sig: Vec<RegionRect>,
    pub(super) pending_toggle_request: bool,
    pub(super) dirty: bool,
}

impl WinSearchState {
    pub(super) fn body_origin(&self) -> (f32, f32) {
        let bx = ((self.embedded_w - SEARCH_BODY_WIDTH_DIP) * 0.5).max(0.0);
        (bx, 0.0)
    }

    pub(super) fn rebuild_views(&mut self) {
        self.frequent_indices = select_frequent_app_indices(&self.apps, &self.launch_stats, 5);
        self.flat_az = build_flat_az_list(&self.apps);
        if self.query.trim().is_empty() {
            self.filtered_indices.clear();
            self.calc_result = None;
        } else {
            self.calc_result = evaluate_quick_calc(&self.query);
            self.filtered_indices =
                fuzzy_search_apps(&self.apps, &self.query, &self.launch_stats, 40);
        }
        self.selected_row = 0;
        self.scroll_offset = 0;
        self.dirty = true;
    }

    pub(super) fn visible_list_capacity(&self) -> usize {
        if self.query.trim().is_empty() || self.calc_result.is_some() {
            10
        } else {
            12
        }
    }

    pub(super) fn total_list_rows(&self) -> usize {
        if self.query.trim().is_empty() {
            self.flat_az.len()
        } else {
            self.filtered_indices.len() + usize::from(self.calc_result.is_some())
        }
    }

    pub(super) fn ensure_icon(&mut self, launch_path: &str) {
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let key = launch_path.trim().to_ascii_lowercase();
        if key.is_empty() || self.icon_bitmaps.contains_key(&key) {
            return;
        }
        if self.icon_bitmaps.len() >= MAX_SEARCH_ICON_CACHE {
            if let Some(first) = self.icon_bitmaps.keys().next().cloned() {
                self.icon_bitmaps.remove(&first);
            }
        }
        if let Some(png) = self.core.borrow().get_installed_app_icon_png(launch_path) {
            if let Some((w, h, rgba)) = image_bytes_to_rgba(&png, 48) {
                if let Some(bmp) = create_d2d_bitmap_rgba(&surface.d2d_ctx, w, h, &rgba) {
                    self.icon_bitmaps.insert(key, bmp);
                }
            }
        }
    }

    pub(super) fn sync_window_region(&mut self) {
        if !self.morph.is_visible() || self.embedded_w <= 2.0 || self.embedded_h <= 2.0 {
            apply_window_region(self.hwnd, &[], &mut self.last_region_sig);
            return;
        }
        let rect = RectF {
            x: 0.0,
            y: 0.0,
            width: self.embedded_w.min(SEARCH_CANVAS_WIDTH_DIP),
            height: self.embedded_h.min(SEARCH_CANVAS_HEIGHT_DIP),
        };
        let rects = compute_dock_overlay_region_rects(rect, 12.0, self.scale);
        apply_window_region(self.hwnd, &rects, &mut self.last_region_sig);
    }

    pub(super) fn sync_embedded_body(&mut self, body: Option<EmbeddedBodySnapshot>) {
        if !self.morph.is_visible() {
            return;
        }
        let Some(body) = body else {
            self.embedded_w = 0.0;
            self.embedded_h = 0.0;
            self.embedded_alpha = 0.0;
            self.sync_window_region();
            return;
        };
        self.morph.unfold_downward = body.unfold_downward;
        if self.last_win_x_px != Some(body.screen_x_px)
            || self.last_win_y_px != Some(body.screen_y_px)
        {
            self.last_win_x_px = Some(body.screen_x_px);
            self.last_win_y_px = Some(body.screen_y_px);
            self.win_y_px = body.screen_y_px;
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    body.screen_x_px,
                    body.screen_y_px,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE,
                );
            }
        }
        let next_alpha = ((body.expand_progress - 0.10) / 0.90).clamp(0.0, 1.0);
        if (self.embedded_w - body.width_dip).abs() > 0.25
            || (self.embedded_h - body.height_dip).abs() > 0.25
            || (self.embedded_alpha - next_alpha).abs() > 0.01
        {
            self.embedded_w = body.width_dip;
            self.embedded_h = body.height_dip;
            self.embedded_alpha = next_alpha;
            self.dirty = true;
            self.sync_window_region();
        }
    }

    pub(super) fn open_from_dock(&mut self, anchor: DockCenterAnchorSnapshot) {
        if self.morph.is_open_or_opening() {
            return;
        }
        let fg = unsafe { GetForegroundWindow() };
        if !fg.0.is_null() && fg != self.hwnd {
            self.prev_foreground = Some(fg);
        }

        {
            let c = self.core.borrow();
            self.apps = c.installed_apps_snapshot();
            self.launch_stats = c.launch_stats_snapshot();
            if self.apps.is_empty() {
                c.refresh_installed_apps_async();
            }
        }
        self.query.clear();
        self.cursor_pos = 0;
        self.caret_visible = true;
        self.power_confirm = PendingPowerConfirm::None;
        self.rebuild_views();

        let scale = if anchor.scale.is_finite() && anchor.scale > 0.25 {
            anchor.scale
        } else {
            1.0
        };
        let w_px = (SEARCH_CANVAS_WIDTH_DIP * scale).round().max(1.0) as u32;
        let h_px = (SEARCH_CANVAS_HEIGHT_DIP * scale).round().max(1.0) as u32;
        self.scale = scale;
        if ensure_lazy_window_surface(
            &mut self.surface,
            &self.gpu,
            self.hwnd,
            true,
            w_px,
            h_px,
            scale,
        ) {
            self.icon_bitmaps.clear();
        }

        let (win_x, win_y, center_x) = compute_dock_overlay_window_pos(
            anchor,
            SEARCH_CANVAS_WIDTH_DIP,
            SEARCH_CANVAS_HEIGHT_DIP,
            SEARCH_EDGE_INSET_DIP,
        );
        self.anchor_monitor_rect = anchor.monitor_rect;
        self.win_y_px = win_y;
        self.last_win_x_px = Some(win_x);
        self.last_win_y_px = Some(win_y);
        self.embedded_w = SEARCH_BODY_WIDTH_DIP;
        self.embedded_h = SEARCH_BODY_HEIGHT_DIP;
        self.embedded_alpha = 1.0;
        self.capsule_center_x = center_x;
        self.morph.begin_open(
            anchor,
            SEARCH_BODY_WIDTH_DIP,
            SEARCH_BODY_HEIGHT_DIP,
            20.0,
            false,
        );
        self.last_frame = Instant::now();
        self.dirty = true;
        self.sync_window_region();
        let _ = self.render_if_dirty();
        let _ = self.gpu.borrow().commit();

        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                win_x,
                win_y,
                w_px as i32,
                h_px as i32,
                SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetTimer(self.hwnd, TIMER_SEARCH_CARET_ID, CARET_BLINK_MS, None);
        }
    }

    pub(super) fn begin_close(&mut self, restore_focus: bool) {
        if !self.morph.is_open_or_opening() {
            return;
        }
        self.power_confirm = PendingPowerConfirm::None;
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_SEARCH_CARET_ID);
            if restore_focus {
                if let Some(prev) = self.prev_foreground.take() {
                    let _ = SetForegroundWindow(prev);
                }
            } else {
                self.prev_foreground = None;
            }
        }
        self.morph.begin_close(false);
        self.last_frame = Instant::now();
        self.dirty = true;
        if self.morph.phase == OverlayMorphPhase::Hidden {
            self.finish_hide_cleanup();
        }
    }

    pub(super) fn force_hide_immediate(&mut self) {
        if !self.morph.is_visible() {
            return;
        }
        self.morph.begin_close(true);
        self.finish_hide_cleanup();
    }

    pub(super) fn finish_hide_cleanup(&mut self) {
        self.power_confirm = PendingPowerConfirm::None;
        self.prev_foreground = None;
        self.icon_bitmaps.clear();
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_SEARCH_CARET_ID);
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.sync_window_region();
    }

    pub(super) fn launch_app_by_index(&mut self, app_idx: usize) {
        let Some(app) = self.apps.get(app_idx).cloned() else {
            return;
        };
        // Launch target immediately (zero latency) while running reverse morph back to Center Apps Dock.
        {
            let c = self.core.borrow();
            c.record_app_launch_async(&app.launch_path);
            c.launch_app_async(app.launch_path, app.args);
        }
        self.begin_close(false);
    }

    pub(super) fn copy_calc_result_and_close(&mut self) {
        if let Some(ref calc) = self.calc_result {
            let _ = copy_unicode_text_to_clipboard(&calc.plain);
            self.begin_close(true);
        }
    }

    pub(super) fn launch_selected_row(&mut self) {
        if self.query.trim().is_empty() {
            if let Some(FlatAzEntry::App(idx)) = self.flat_az.get(self.selected_row) {
                self.launch_app_by_index(*idx);
            } else if let Some(&idx) = self.frequent_indices.first() {
                self.launch_app_by_index(idx);
            }
        } else if self.calc_result.is_some() {
            if self.selected_row == 0 {
                self.copy_calc_result_and_close();
            } else if let Some(&idx) = self.filtered_indices.get(self.selected_row - 1) {
                self.launch_app_by_index(idx);
            }
        } else if let Some(&idx) = self.filtered_indices.get(self.selected_row) {
            self.launch_app_by_index(idx);
        }
    }

    pub(super) fn jump_to_az_letter(&mut self, letter: char) {
        if let Some(pos) = self
            .flat_az
            .iter()
            .position(|e| matches!(e, FlatAzEntry::Header(c) if *c == letter))
        {
            let max_s = self
                .flat_az
                .len()
                .saturating_sub(self.visible_list_capacity());
            self.scroll_offset = pos.min(max_s);
            self.selected_row = (pos + 1).min(self.flat_az.len().saturating_sub(1));
            self.dirty = true;
        }
    }

    pub(super) fn hit_test(&self, lx: f32, ly: f32) -> SearchHit {
        if !self.morph.is_open_or_opening() {
            return SearchHit::None;
        }
        let (bx, by) = self.body_origin();
        let bw = SEARCH_BODY_WIDTH_DIP;

        let clear_r = RectF {
            x: bx + bw - 42.0,
            y: by + 21.0,
            width: 24.0,
            height: 24.0,
        };
        if !self.query.is_empty() && clear_r.contains(lx, ly) {
            return SearchHit::ClearBtn;
        }

        // Power footer at bottom (`by + 518..544`).
        let foot_y = by + SEARCH_BODY_HEIGHT_DIP - 38.0;
        if ly >= foot_y && ly <= foot_y + 26.0 {
            if self.power_confirm == PendingPowerConfirm::None {
                let rects = search_power_button_rects(bx, bw, foot_y);
                let hits = [
                    SearchHit::PowerLock,
                    SearchHit::PowerSleep,
                    SearchHit::PowerRestart,
                    SearchHit::PowerShutdown,
                ];
                for (r, hit) in rects.into_iter().zip(hits) {
                    if r.contains(lx, ly) {
                        return hit;
                    }
                }
            } else {
                let cancel_r = RectF {
                    x: bx + bw - 16.0 - 62.0,
                    y: foot_y,
                    width: 62.0,
                    height: 26.0,
                };
                let yes_r = RectF {
                    x: cancel_r.x - 6.0 - 70.0,
                    y: foot_y,
                    width: 70.0,
                    height: 26.0,
                };
                if yes_r.contains(lx, ly) {
                    return SearchHit::PowerConfirmYes;
                }
                if cancel_r.contains(lx, ly) {
                    return SearchHit::PowerConfirmCancel;
                }
            }
            return SearchHit::None;
        }

        if self.query.trim().is_empty() {
            // 5-column Frequent Apps grid (`by + 84..146`).
            let grid_y = by + 84.0;
            let cell_w = (bw - 32.0 - 32.0) / 5.0;
            if ly >= grid_y && ly <= grid_y + 62.0 {
                for i in 0..self.frequent_indices.len().min(5) {
                    let cx = bx + 16.0 + (i as f32) * (cell_w + 8.0);
                    if lx >= cx && lx <= cx + cell_w {
                        return SearchHit::FreqApp(i);
                    }
                }
            }

            // A-Z Jump Rail on right edge (27 slots, slot_height >= 13.5 DIP).
            let rail_x = bx + bw - 30.0;
            let rail_y0 = by + AZ_RAIL_TOP_OFFSET;
            if lx >= rail_x
                && lx <= rail_x + 22.0
                && ly >= rail_y0
                && ly <= rail_y0 + AZ_RAIL_HEIGHT
            {
                let (step, _) = az_jump_rail_metrics();
                let idx = ((ly - rail_y0) / step)
                    .floor()
                    .clamp(0.0, (AZ_LETTERS.len() - 1) as f32) as usize;
                return SearchHit::AzLetter(idx);
            }

            // All Apps A-Z list (10 visible rows).
            let list_y = by + 172.0;
            let row_h = 33.0;
            if lx >= bx + 16.0 && lx <= rail_x - 8.0 && ly >= list_y && ly < list_y + 10.0 * row_h {
                let row = ((ly - list_y) / row_h).floor() as usize;
                return SearchHit::ListRow(row);
            }
        } else {
            let mut list_y = by + 68.0;
            if self.calc_result.is_some() {
                let calc_r = RectF {
                    x: bx + 16.0,
                    y: list_y,
                    width: bw - 32.0,
                    height: 46.0,
                };
                if calc_r.contains(lx, ly) {
                    return SearchHit::CalcResult;
                }
                list_y += 54.0;
            }
            let cap = self.visible_list_capacity() as f32;
            let row_h = 36.0;
            if lx >= bx + 16.0 && lx <= bx + bw - 16.0 && ly >= list_y && ly < list_y + cap * row_h
            {
                let row = ((ly - list_y) / row_h).floor() as usize;
                return SearchHit::ListRow(row);
            }
        }

        SearchHit::None
    }

    pub(super) fn on_animation_wakeup(&mut self) {
        self.last_frame = Instant::now();
    }

    pub(super) fn step_animation(&mut self) {
        if !self.morph.is_visible() {
            return;
        }
        let now = Instant::now();
        let dt = now
            .saturating_duration_since(self.last_frame)
            .as_secs_f32()
            .min(MAX_DT_SECS);
        self.last_frame = now;
        if self.morph.step(dt, false) {
            self.dirty = true;
            if self.morph.phase == OverlayMorphPhase::Hidden {
                self.finish_hide_cleanup();
                return;
            }
            self.sync_window_region();
        }
    }
}
