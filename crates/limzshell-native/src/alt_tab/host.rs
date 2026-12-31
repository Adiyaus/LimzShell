use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use std::rc::Rc;
use std::time::Instant;

use limzshell_core::models::{RunningApp, ShellCustomizationConfig, SurfaceThemePreset};
use limzshell_core::os::wic::image_bytes_to_rgba;
use limzshell_core::services::preview::RawWindowPreviewBgra;
use limzshell_core::services::switcher::step_switcher_index;
use windows::Win32::Foundation::{
    GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, WPARAM,
};
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap1;
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_DELETE;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, LoadCursorW, PostMessageW,
    RegisterClassExW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_USERDATA, HWND_TOPMOST,
    IDC_ARROW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE,
    SW_SHOWNOACTIVATE, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONUP, WM_MBUTTONUP,
    WM_MOUSEMOVE, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};

use crate::bridge::{
    CoreBridge, CORE_EVENT_ALT_TAB_CANCEL, CORE_EVENT_ALT_TAB_CLOSE_SELECTED,
    CORE_EVENT_ALT_TAB_COMMIT, CORE_EVENT_ALT_TAB_STEP, CORE_EVENT_PREVIEW_READY,
    WM_APP_CORE_EVENT,
};
use crate::dock_graphics::{create_bitmap_from_pbgra, create_bitmap_from_rgba};
use crate::dock_window::{resolve_target_monitor_rect_and_scale, EmbeddedBodySnapshot};
use crate::gpu::{ensure_lazy_window_surface, SharedGraphicsDevice, WindowRenderSurface};
use crate::layout::RectF;
use crate::spring::{
    compute_dock_overlay_window_pos, DockCenterAnchorSnapshot, OverlayMorphPhase,
    OverlayMorphState, SpringValue, MAX_DT_SECS,
};
use crate::theme::ThemePalette;
use crate::window::{
    apply_window_region, compute_dock_overlay_region_rects, decode_lparam_coords, RegionRect,
};

use super::layout::{
    card_close_button_rect, compute_alttab_target_body_width, compute_horizontal_deck_layout,
    compute_target_scroll_x, remove_switcher_item, AltTabDeckLayout,
};
use super::render::AltTabFormats;
use super::{
    ALTTAB_BODY_HEIGHT_DIP, ALTTAB_CANVAS_HEIGHT_DIP, ALTTAB_CANVAS_WIDTH_DIP, ALTTAB_CLASS_NAME,
    ALTTAB_WINDOW_TITLE, DECK_PAD_X_DIP, WM_DISPLAYCHANGE,
};

pub(super) struct AltTabState {
    pub(super) hwnd: HWND,
    pub(super) scale: f32,
    pub(super) palette: ThemePalette,
    pub(super) gpu: Rc<RefCell<SharedGraphicsDevice>>,
    pub(super) surface: Option<WindowRenderSurface>,
    pub(super) formats: AltTabFormats,
    pub(super) core: Rc<RefCell<CoreBridge>>,
    pub(super) windows: Vec<RunningApp>,
    pub(super) selected_idx: usize,
    pub(super) hovered_card: Option<usize>,
    pub(super) hovered_close_card: Option<usize>,
    pub(super) highlight_x: SpringValue,
    pub(super) scroll_x: SpringValue,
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
    pub(super) pending_open_reverse: Option<bool>,
    /// Preview and icon bitmaps are strictly dropped on close settle to preserve idle memory budget.
    pub(super) preview_bitmaps: HashMap<isize, ID2D1Bitmap1>,
    pub(super) icon_bitmaps: HashMap<isize, ID2D1Bitmap1>,
    pub(super) dirty: bool,
}

impl AltTabState {
    pub(super) fn target_body_width(&self) -> f32 {
        compute_alttab_target_body_width(self.windows.len())
    }

    pub(super) fn active_viewport(&self) -> (f32, f32) {
        let w = if self.embedded_w > 20.0 {
            self.embedded_w
        } else {
            self.target_body_width()
        };
        let h = if self.embedded_h > 20.0 {
            self.embedded_h
        } else {
            ALTTAB_BODY_HEIGHT_DIP
        };
        (w, h)
    }

    pub(super) fn deck_layout(&self) -> AltTabDeckLayout {
        let (w, h) = self.active_viewport();
        compute_horizontal_deck_layout(self.windows.len(), w, h)
    }

    pub(super) fn visible_card_rects(&self) -> Vec<(usize, RectF)> {
        let (avail_w, _) = self.active_viewport();
        let deck = self.deck_layout();
        let scroll = self.scroll_x.position;
        deck.cards
            .into_iter()
            .enumerate()
            .filter_map(|(idx, card)| {
                let shifted = RectF {
                    x: card.x - scroll,
                    ..card
                };
                (shifted.right() >= 0.0 && shifted.x <= avail_w).then_some((idx, shifted))
            })
            .collect()
    }

    pub(super) fn sync_selection_springs(&mut self, snap: bool) {
        let (avail_w, _) = self.active_viewport();
        let deck = self.deck_layout();
        let target_scroll = compute_target_scroll_x(&deck, self.selected_idx, avail_w);
        let target_highlight = deck
            .cards
            .get(self.selected_idx)
            .map(|c| c.x)
            .unwrap_or(DECK_PAD_X_DIP);
        if snap {
            self.scroll_x.snap_to(target_scroll);
            self.highlight_x.snap_to(target_highlight);
        } else {
            self.scroll_x.set_target(target_scroll);
            self.highlight_x.set_target(target_highlight);
        }
    }

    pub(super) fn request_nearby_previews(&self) {
        let len = self.windows.len();
        if len == 0 {
            return;
        }
        let start = self.selected_idx.saturating_sub(3);
        let end = (self.selected_idx + 4).min(len);
        let core = self.core.borrow();
        for win in &self.windows[start..end] {
            if !self.preview_bitmaps.contains_key(&win.hwnd) {
                core.request_alt_tab_preview_async(win.hwnd, self.hwnd);
            }
        }
    }

    pub(super) fn load_window_icons(&mut self) {
        self.icon_bitmaps.clear();
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        let core = self.core.borrow();
        for win in &self.windows {
            let key = win
                .executable_path
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .unwrap_or(win.app_key.as_str());
            let hwnd = Some(HWND(win.hwnd as *mut c_void));
            if let Some(png) = core.get_app_icon_png_bytes(key, hwnd) {
                if let Some((w, h, rgba)) = image_bytes_to_rgba(&png, 32) {
                    if let Some(bmp) = create_bitmap_from_rgba(&surface.d2d_ctx, w, h, &rgba) {
                        self.icon_bitmaps.insert(win.hwnd, bmp);
                    }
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
            width: self.embedded_w.min(ALTTAB_CANVAS_WIDTH_DIP),
            height: self.embedded_h.min(ALTTAB_CANVAS_HEIGHT_DIP),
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
            self.sync_selection_springs(false);
            self.dirty = true;
            self.sync_window_region();
        }
    }

    pub(super) fn open_from_dock(
        &mut self,
        anchor: DockCenterAnchorSnapshot,
        reverse: bool,
    ) -> bool {
        self.windows = self.core.borrow().collect_switcher_windows();
        if self.windows.is_empty() {
            self.core.borrow().set_switcher_active(false);
            return false;
        }
        self.selected_idx = if self.windows.len() > 1 {
            if reverse {
                self.windows.len() - 1
            } else {
                1
            }
        } else {
            0
        };
        self.hovered_card = None;
        self.hovered_close_card = None;
        self.preview_bitmaps.clear();

        let scale = if anchor.scale.is_finite() && anchor.scale > 0.25 {
            anchor.scale
        } else {
            1.0
        };
        let w_px = (ALTTAB_CANVAS_WIDTH_DIP * scale).round().max(1.0) as u32;
        let h_px = (ALTTAB_CANVAS_HEIGHT_DIP * scale).round().max(1.0) as u32;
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
            self.preview_bitmaps.clear();
            self.icon_bitmaps.clear();
        }

        self.load_window_icons();
        self.request_nearby_previews();

        let (win_x, win_y, center_x) = compute_dock_overlay_window_pos(
            anchor,
            ALTTAB_CANVAS_WIDTH_DIP,
            ALTTAB_CANVAS_HEIGHT_DIP,
            2.0,
        );
        self.anchor_monitor_rect = anchor.monitor_rect;
        self.win_y_px = win_y;
        self.last_win_x_px = Some(win_x);
        self.last_win_y_px = Some(win_y);
        self.capsule_center_x = center_x;
        let target_w = self.target_body_width();
        self.embedded_w = target_w;
        self.embedded_h = ALTTAB_BODY_HEIGHT_DIP;
        self.embedded_alpha = 1.0;
        self.morph
            .begin_open(anchor, target_w, ALTTAB_BODY_HEIGHT_DIP, 16.0, false);

        self.sync_selection_springs(true);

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
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
        true
    }

    pub(super) fn step_selection(&mut self, reverse: bool) {
        self.selected_idx = step_switcher_index(self.selected_idx, self.windows.len(), reverse);
        self.sync_selection_springs(false);
        self.request_nearby_previews();
        self.last_frame = Instant::now();
        self.dirty = true;
    }

    pub(super) fn close_window_at(&mut self, idx: usize) {
        if !self.morph.is_open_or_opening() {
            return;
        }
        let Some(removed) = remove_switcher_item(&mut self.windows, &mut self.selected_idx, idx)
        else {
            return;
        };
        // Non-blocking WM_CLOSE so apps with "Save changes?" prompts handle dismissal safely.
        unsafe {
            let _ = PostMessageW(
                HWND(removed.hwnd as *mut c_void),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
        }
        self.preview_bitmaps.remove(&removed.hwnd);
        self.icon_bitmaps.remove(&removed.hwnd);
        self.hovered_card = None;
        self.hovered_close_card = None;
        if self.windows.is_empty() {
            self.begin_close();
        } else {
            self.sync_selection_springs(false);
            self.request_nearby_previews();
            self.last_frame = Instant::now();
            self.dirty = true;
        }
    }

    pub(super) fn on_commit(&mut self) {
        if !self.morph.is_open_or_opening() {
            return;
        }
        let target = self.windows.get(self.selected_idx).map(|w| w.hwnd);
        // Activate target window immediately (zero latency) while reverse-morphing back to Center Apps Dock.
        if let Some(h) = target {
            self.core.borrow().activate_window(h);
        }
        self.begin_close();
    }

    pub(super) fn begin_close(&mut self) {
        if !self.morph.is_open_or_opening() {
            return;
        }
        self.hovered_card = None;
        self.hovered_close_card = None;
        self.core.borrow().set_switcher_active(false);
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
        self.core.borrow().set_switcher_active(false);
        self.morph.begin_close(true);
        self.finish_hide_cleanup();
    }

    pub(super) fn finish_hide_cleanup(&mut self) {
        self.hovered_card = None;
        self.hovered_close_card = None;
        self.preview_bitmaps.clear();
        self.icon_bitmaps.clear();
        self.windows.clear();
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.sync_window_region();
    }

    pub(super) fn upload_preview(&mut self, frame: &RawWindowPreviewBgra) {
        if !self.morph.is_open_or_opening() {
            return;
        }
        let Some(surface) = self.surface.as_ref() else {
            return;
        };
        if let Some(bmp) =
            create_bitmap_from_pbgra(&surface.d2d_ctx, frame.width, frame.height, &frame.pbgra)
        {
            self.preview_bitmaps.insert(frame.hwnd, bmp);
            self.dirty = true;
        }
    }

    pub(super) fn is_animating(&self) -> bool {
        self.morph.is_animating()
            || (self.morph.is_visible()
                && (!self.highlight_x.is_settled(0.4, 1.0) || !self.scroll_x.is_settled(0.4, 1.0)))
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
        if !self.highlight_x.is_settled(0.4, 1.0) {
            self.highlight_x.step(dt, false);
            if self.highlight_x.is_settled(0.4, 1.0) {
                self.highlight_x.snap_to(self.highlight_x.target);
            }
            self.dirty = true;
        }
        if !self.scroll_x.is_settled(0.4, 1.0) {
            self.scroll_x.step(dt, false);
            if self.scroll_x.is_settled(0.4, 1.0) {
                self.scroll_x.snap_to(self.scroll_x.target);
            }
            self.dirty = true;
        }
    }
}

pub struct AltTabSwitcherHost {
    hwnd: HWND,
    state: *mut AltTabState,
}

impl AltTabSwitcherHost {
    pub fn create(
        gpu: Rc<RefCell<SharedGraphicsDevice>>,
        core: Rc<RefCell<CoreBridge>>,
        config: &ShellCustomizationConfig,
    ) -> Result<Self, String> {
        let hinstance = unsafe { GetModuleHandleW(None) }
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
        let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }
            .map_err(|e| format!("LoadCursorW failed: {e}"))?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(alttab_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: cursor,
            lpszClassName: ALTTAB_CLASS_NAME,
            ..Default::default()
        };
        if unsafe { RegisterClassExW(&wc) } == 0
            && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS
        {
            return Err(String::from("RegisterClassExW(AltTab) failed"));
        }

        let (_, scale) = resolve_target_monitor_rect_and_scale(&config.target_monitor_id);
        let w_px = (ALTTAB_CANVAS_WIDTH_DIP * scale).round().max(1.0) as u32;
        let h_px = (ALTTAB_CANVAS_HEIGHT_DIP * scale).round().max(1.0) as u32;

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                ALTTAB_CLASS_NAME,
                ALTTAB_WINDOW_TITLE,
                WS_POPUP,
                0,
                0,
                w_px as i32,
                h_px as i32,
                None,
                None,
                hinstance,
                None,
            )
        }
        .map_err(|e| format!("CreateWindowExW(AltTab) failed: {e}"))?;

        let formats = {
            let dev = gpu.borrow();
            AltTabFormats {
                header: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                hint: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    10.5,
                    DWRITE_TEXT_ALIGNMENT_TRAILING,
                )?,
                title: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    11.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                badge: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
            }
        };

        core.borrow().register_alt_tab_hwnd(hwnd);

        let palette = ThemePalette::resolve(
            config.surface_theme,
            config.accent_color,
            config.border_style,
        );
        let state_ptr = Box::into_raw(Box::new(AltTabState {
            hwnd,
            scale,
            palette,
            gpu,
            surface: None,
            formats,
            core,
            windows: Vec::new(),
            selected_idx: 0,
            hovered_card: None,
            hovered_close_card: None,
            highlight_x: SpringValue::new(0.0, 520.0, 38.0, 0.75),
            scroll_x: SpringValue::new(0.0, 420.0, 36.0, 0.80),
            morph: OverlayMorphState::default(),
            anchor_monitor_rect: RECT::default(),
            win_y_px: 0,
            last_win_x_px: None,
            last_win_y_px: None,
            embedded_w: 0.0,
            embedded_h: 0.0,
            embedded_alpha: 0.0,
            capsule_center_x: ALTTAB_CANVAS_WIDTH_DIP * 0.5,
            last_frame: Instant::now(),
            last_region_sig: Vec::new(),
            pending_open_reverse: None,
            preview_bitmaps: HashMap::new(),
            icon_bitmaps: HashMap::new(),
            dirty: false,
        }));
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            let _ = ShowWindow(hwnd, SW_HIDE);
        }

        Ok(Self {
            hwnd,
            state: state_ptr,
        })
    }

    pub fn open_from_dock(&self, anchor: DockCenterAnchorSnapshot, reverse: bool) -> bool {
        unsafe { (*self.state).open_from_dock(anchor, reverse) }
    }

    pub fn force_hide_immediate(&self) {
        unsafe { (*self.state).force_hide_immediate() };
    }

    pub fn take_pending_open_request(&self) -> Option<bool> {
        unsafe { (*self.state).pending_open_reverse.take() }
    }

    pub fn is_animating(&self) -> bool {
        unsafe { (*self.state).is_animating() }
    }

    pub fn sync_embedded_body(&self, body: Option<EmbeddedBodySnapshot>) {
        unsafe { (*self.state).sync_embedded_body(body) };
    }

    pub fn target_body_width_dip(&self) -> f32 {
        unsafe { (*self.state).target_body_width() }
    }

    pub fn is_open_or_opening(&self) -> bool {
        unsafe { (*self.state).morph.is_open_or_opening() }
    }

    pub fn is_visible(&self) -> bool {
        unsafe { (*self.state).morph.is_visible() }
    }

    pub fn on_animation_wakeup(&self) {
        unsafe { (*self.state).on_animation_wakeup() };
    }

    pub fn step_animation(&self) {
        unsafe { (*self.state).step_animation() };
    }

    pub fn render_if_dirty(&self) -> bool {
        unsafe { (*self.state).render_if_dirty() }
    }

    pub fn apply_theme_live(&self, theme: SurfaceThemePreset, config: &ShellCustomizationConfig) {
        unsafe {
            let st = &mut *self.state;
            st.palette = ThemePalette::resolve(theme, config.accent_color, config.border_style);
            if st.morph.is_visible() {
                st.dirty = true;
            }
        }
    }

    pub fn apply_customization_live(&self, config: &ShellCustomizationConfig) {
        self.apply_theme_live(config.surface_theme, config);
    }

    pub fn sync_target_monitor(&self, mon_rect: RECT, scale: f32) {
        unsafe {
            let st = &mut *self.state;
            let next_scale = if scale.is_finite() && scale > 0.25 {
                scale
            } else {
                1.0
            };
            st.anchor_monitor_rect = mon_rect;
            st.scale = next_scale;
            if st.surface.is_some() {
                let w_px = (ALTTAB_CANVAS_WIDTH_DIP * next_scale).round().max(1.0) as u32;
                let h_px = (ALTTAB_CANVAS_HEIGHT_DIP * next_scale).round().max(1.0) as u32;
                let _ = SetWindowPos(
                    st.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    w_px as i32,
                    h_px as i32,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
                );
                if ensure_lazy_window_surface(
                    &mut st.surface,
                    &st.gpu,
                    st.hwnd,
                    true,
                    w_px,
                    h_px,
                    next_scale,
                ) {
                    st.preview_bitmaps.clear();
                    st.icon_bitmaps.clear();
                    if st.morph.is_visible() {
                        st.load_window_icons();
                        st.request_nearby_previews();
                    }
                }
                st.last_region_sig.clear();
                if st.morph.is_visible() {
                    st.sync_window_region();
                    st.dirty = true;
                }
            }
        }
    }
}

impl Drop for AltTabSwitcherHost {
    fn drop(&mut self) {
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            if !self.state.is_null() {
                let _ = Box::from_raw(self.state);
                self.state = null_mut();
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn alttab_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AltTabState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_APP_CORE_EVENT => {
            match wparam.0 {
                CORE_EVENT_ALT_TAB_STEP => {
                    let reverse = lparam.0 != 0;
                    if st.morph.is_open_or_opening() {
                        st.step_selection(reverse);
                    } else {
                        // Defer open to main.rs for Center Apps Dock anchor snapshot + same-VBlank swap.
                        st.pending_open_reverse = Some(reverse);
                    }
                }
                CORE_EVENT_ALT_TAB_COMMIT => {
                    st.on_commit();
                }
                CORE_EVENT_ALT_TAB_CANCEL => {
                    st.begin_close();
                }
                CORE_EVENT_ALT_TAB_CLOSE_SELECTED => {
                    if st.morph.is_open_or_opening() {
                        let idx = st.selected_idx;
                        st.close_window_at(idx);
                    }
                }
                CORE_EVENT_PREVIEW_READY => {
                    let frame = st.core.borrow().take_ready_preview();
                    if let Some(frame) = frame {
                        st.upload_preview(&frame);
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_DELETE.0 && st.morph.is_open_or_opening() {
                let idx = st.selected_idx;
                st.close_window_at(idx);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / st.scale;
            let ly = cy as f32 / st.scale;
            let hit_card = st
                .visible_card_rects()
                .into_iter()
                .find(|(_, r)| r.contains(lx, ly));
            let next_card = hit_card.map(|(i, _)| i);
            let next_close =
                hit_card.and_then(|(i, r)| card_close_button_rect(r).contains(lx, ly).then_some(i));
            if next_card != st.hovered_card || next_close != st.hovered_close_card {
                st.hovered_card = next_card;
                st.hovered_close_card = next_close;
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / st.scale;
            let ly = cy as f32 / st.scale;
            if let Some((abs_i, card_r)) = st
                .visible_card_rects()
                .into_iter()
                .find(|(_, r)| r.contains(lx, ly))
            {
                if card_close_button_rect(card_r).contains(lx, ly) {
                    st.close_window_at(abs_i);
                } else {
                    st.selected_idx = abs_i;
                    st.on_commit();
                }
            }
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / st.scale;
            let ly = cy as f32 / st.scale;
            if let Some((abs_i, _)) = st
                .visible_card_rects()
                .into_iter()
                .find(|(_, r)| r.contains(lx, ly))
            {
                st.close_window_at(abs_i);
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if new_dpi > 0 {
                st.scale = (new_dpi as f32 / 96.0).clamp(0.5, 4.0);
                if st.morph.is_visible() {
                    st.dirty = true;
                }
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            if st.morph.is_visible() {
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
