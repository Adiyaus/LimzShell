use std::cell::RefCell;
use std::mem::size_of;
use std::ptr::null_mut;
use std::rc::Rc;
use std::time::Instant;

use limzshell_core::models::{MonitorInfo, ShellCustomizationConfig};
use limzshell_core::services::updater::{UpdaterPhase, UpdaterStatus};
use windows::Win32::Foundation::{GetLastError, ERROR_CLASS_ALREADY_EXISTS, HWND, RECT};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, KillTimer, LoadCursorW, PostQuitMessage, RegisterClassExW,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_USERDATA,
    HWND_TOPMOST, IDC_ARROW, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOW, WNDCLASSEXW, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

use crate::bridge::CoreBridge;
use crate::dock_window::{
    enumerate_monitors, resolve_target_monitor_rect_and_scale, EmbeddedBodySnapshot,
};
use crate::gpu::{ensure_lazy_window_surface, SharedGraphicsDevice, WindowRenderSurface};
use crate::layout::RectF;
use crate::theme::ThemePalette;
use crate::window::{apply_window_region, compute_dock_overlay_region_rects, RegionRect};

use super::layout::{build_settings_layout, hit_test_layout_at, resolve_target_monitor_action_id};
use super::render::SettingsFormats;
use super::types::{
    QuitConfirmOutcome, QuitConfirmState, SettingsAction, SettingsLayout, SettingsTab,
};
use super::wnd_proc::{open_limzshell_logs_folder, settings_wnd_proc};
use super::{
    QUIT_CONFIRM_TIMEOUT_MS, SETTINGS_CLASS_NAME, SETTINGS_H, SETTINGS_W, SETTINGS_WINDOW_TITLE,
    TIMER_QUIT_CONFIRM_ID, TIMER_RESET_CONFIRM_ID,
};

pub(super) struct SettingsState {
    pub(super) hwnd: HWND,
    pub(super) scale: f32,
    pub(super) visible: bool,
    pub(super) tab: SettingsTab,
    pub(super) scroll_y: f32,
    pub(super) config: ShellCustomizationConfig,
    pub(super) monitors: Vec<MonitorInfo>,
    pub(super) hide_taskbar: bool,
    pub(super) autostart_enabled: bool,
    pub(super) autostart_subtitle: &'static str,
    pub(super) intercept_win: bool,
    pub(super) intercept_alt_tab: bool,
    pub(super) quit_confirm: QuitConfirmState,
    pub(super) reset_confirm: QuitConfirmState,
    pub(super) updater_status: UpdaterStatus,
    pub(super) palette: ThemePalette,
    pub(super) gpu: Rc<RefCell<SharedGraphicsDevice>>,
    pub(super) surface: Option<WindowRenderSurface>,
    pub(super) formats: SettingsFormats,
    pub(super) core: Rc<RefCell<CoreBridge>>,
    pub(super) layout: SettingsLayout,
    pub(super) hovered_idx: Option<usize>,
    pub(super) pending_broadcast: Option<ShellCustomizationConfig>,
    pub(super) embedded_mode: bool,
    pub(super) embedded_w: f32,
    pub(super) embedded_h: f32,
    pub(super) embedded_alpha: f32,
    pub(super) embedded_radius: f32,
    pub(super) last_win_x_px: Option<i32>,
    pub(super) last_win_y_px: Option<i32>,
    pub(super) last_region_sig: Vec<RegionRect>,
    pub(super) pending_close_notify: bool,
    pub(super) dirty: bool,
}

impl SettingsState {
    pub(super) fn max_scroll(&self) -> f32 {
        (self.layout.content_height_dip - SETTINGS_H).max(0.0)
    }

    pub(super) fn rebuild_controls(&mut self) {
        let now = Instant::now();
        let armed = match self.tab {
            SettingsTab::Appearance => self.reset_confirm.is_armed(now),
            _ => self.quit_confirm.is_armed(now),
        };
        self.layout = build_settings_layout(
            self.tab,
            &self.config,
            &self.monitors,
            self.hide_taskbar,
            self.autostart_enabled,
            self.autostart_subtitle,
            self.intercept_win,
            self.intercept_alt_tab,
            armed,
            &self.updater_status.phase,
        );
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll());
        self.dirty = true;
    }

    pub(super) fn reset_quit_confirm(&mut self) {
        let mut changed = false;
        if self.quit_confirm.reset() {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_QUIT_CONFIRM_ID);
            }
            changed = true;
        }
        if self.reset_confirm.reset() {
            unsafe {
                let _ = KillTimer(self.hwnd, TIMER_RESET_CONFIRM_ID);
            }
            changed = true;
        }
        if changed {
            self.rebuild_controls();
        }
    }

    pub(super) fn hit_test_control(&self, lx: f32, ly: f32) -> Option<usize> {
        hit_test_layout_at(&self.layout, self.scroll_y, lx, ly)
    }

    pub(super) fn apply_action(&mut self, action: SettingsAction, click_x: f32) {
        match action {
            SettingsAction::Close => {
                self.hide();
                return;
            }
            SettingsAction::Tab(t) => {
                if self.tab != t {
                    self.tab = t;
                    self.scroll_y = 0.0;
                    self.hovered_idx = None;
                    if self.quit_confirm.reset() {
                        unsafe {
                            let _ = KillTimer(self.hwnd, TIMER_QUIT_CONFIRM_ID);
                        }
                    }
                    if self.reset_confirm.reset() {
                        unsafe {
                            let _ = KillTimer(self.hwnd, TIMER_RESET_CONFIRM_ID);
                        }
                    }
                    self.rebuild_controls();
                }
                return;
            }
            SettingsAction::Theme(v) => self.config.surface_theme = v,
            SettingsAction::Accent(v) => self.config.accent_color = v,
            SettingsAction::Shape(v) => self.config.shape_profile = v,
            SettingsAction::Border(v) => self.config.border_style = v,
            SettingsAction::Anim(v) => self.config.animation_style = v,
            SettingsAction::BarPos(pos) => pos.apply_to_config(&mut self.config),
            SettingsAction::TargetMonitor(choice_idx) => {
                self.config.target_monitor_id =
                    resolve_target_monitor_action_id(&self.monitors, choice_idx);
            }
            SettingsAction::SizePreset(v) => {
                self.config.top_pill_size = v;
                self.config.bottom_dock_size = v;
            }
            SettingsAction::ScaleDelta(d) => {
                let next = (self.config.bottom_dock_scale_percent as i16 + d).clamp(75, 115) as u16;
                self.config.top_pill_scale_percent = next;
                self.config.bottom_dock_scale_percent = next;
            }
            SettingsAction::ScaleBar => {
                if let Some(ctrl) = self
                    .layout
                    .controls
                    .iter()
                    .find(|c| c.action == SettingsAction::ScaleBar)
                {
                    let ratio =
                        ((click_x - ctrl.rect.x) / ctrl.rect.width.max(1.0)).clamp(0.0, 1.0);
                    let raw = 75.0 + ratio * 40.0;
                    let snapped = ((raw / 5.0).round() as u16 * 5).clamp(75, 115);
                    self.config.top_pill_scale_percent = snapped;
                    self.config.bottom_dock_scale_percent = snapped;
                }
            }
            SettingsAction::ToggleHideTaskbar => self.hide_taskbar = !self.hide_taskbar,
            SettingsAction::ToggleFullscreenAutoHide => {
                self.config.auto_hide_pill_in_fullscreen =
                    !self.config.auto_hide_pill_in_fullscreen;
            }
            SettingsAction::ToggleIdleAutoHide => {
                let next = !self.config.bottom_dock_idle_auto_hide;
                self.config.bottom_dock_idle_auto_hide = next;
                self.config.top_pill_idle_auto_hide = next;
            }
            SettingsAction::ToggleSuppressToasts => {
                self.config.suppress_native_toasts = !self.config.suppress_native_toasts;
            }
            SettingsAction::ToggleHardwareHud => {
                self.config.hardware_hud_enabled = !self.config.hardware_hud_enabled;
            }
            SettingsAction::ToggleIdleBattery => {
                self.config.show_idle_battery = !self.config.show_idle_battery;
            }
            SettingsAction::TogglePomodoroChime => {
                self.config.pomodoro_chime_enabled = !self.config.pomodoro_chime_enabled;
            }
            SettingsAction::ChimeVolume(v) => self.config.pomodoro_chime_volume = v,
            SettingsAction::ToggleWinKeyHook => {
                self.intercept_win = !self.intercept_win;
                self.core
                    .borrow_mut()
                    .set_hook_flags(self.intercept_win, self.intercept_alt_tab);
                self.rebuild_controls();
                return;
            }
            SettingsAction::ToggleAltTabHook => {
                self.intercept_alt_tab = !self.intercept_alt_tab;
                self.core
                    .borrow_mut()
                    .set_hook_flags(self.intercept_win, self.intercept_alt_tab);
                self.rebuild_controls();
                return;
            }
            SettingsAction::ToggleAutostart => {
                let target = !self.autostart_enabled;
                let core = self.core.borrow();
                self.autostart_enabled = core.set_autostart_enabled(target);
                self.autostart_subtitle = core.autostart_status_note();
                drop(core);
                self.rebuild_controls();
                return;
            }
            SettingsAction::ResetAppearanceDefaults => {
                match self.reset_confirm.on_click(Instant::now()) {
                    QuitConfirmOutcome::Armed => {
                        unsafe {
                            let _ = SetTimer(
                                self.hwnd,
                                TIMER_RESET_CONFIRM_ID,
                                QUIT_CONFIRM_TIMEOUT_MS as u32,
                                None,
                            );
                        }
                        self.rebuild_controls();
                        return;
                    }
                    QuitConfirmOutcome::Confirmed => {
                        unsafe {
                            let _ = KillTimer(self.hwnd, TIMER_RESET_CONFIRM_ID);
                        }
                        self.config = ShellCustomizationConfig::default();
                    }
                }
            }
            SettingsAction::OpenLogsFolder => {
                open_limzshell_logs_folder();
                return;
            }
            SettingsAction::QuitApp => {
                match self.quit_confirm.on_click(Instant::now()) {
                    QuitConfirmOutcome::Armed => {
                        unsafe {
                            let _ = SetTimer(
                                self.hwnd,
                                TIMER_QUIT_CONFIRM_ID,
                                QUIT_CONFIRM_TIMEOUT_MS as u32,
                                None,
                            );
                        }
                        self.rebuild_controls();
                    }
                    QuitConfirmOutcome::Confirmed => unsafe {
                        let _ = KillTimer(self.hwnd, TIMER_QUIT_CONFIRM_ID);
                        PostQuitMessage(0);
                    },
                }
                return;
            }
            SettingsAction::UpdaterPrimaryAction => {
                match self.updater_status.phase {
                    UpdaterPhase::Idle | UpdaterPhase::UpToDate | UpdaterPhase::Error(_) => {
                        self.core.borrow().check_for_updates_async();
                    }
                    UpdaterPhase::UpdateAvailable { .. } => {
                        self.core.borrow().download_update_async();
                    }
                    UpdaterPhase::ReadyToInstall { .. } => {
                        if self.core.borrow().install_downloaded_update().is_ok() {
                            unsafe {
                                PostQuitMessage(0);
                            }
                        }
                    }
                    UpdaterPhase::Checking | UpdaterPhase::Downloading { .. } => {}
                }
                return;
            }
        }

        self.palette = ThemePalette::resolve(
            self.config.surface_theme,
            self.config.accent_color,
            self.config.border_style,
        );
        let (mon_rect, scale) =
            resolve_target_monitor_rect_and_scale(&self.config.target_monitor_id);
        self.core.borrow_mut().save_and_apply_customization(
            &self.config,
            self.hide_taskbar,
            mon_rect.into(),
            scale,
        );
        self.pending_broadcast = Some(self.config.clone());
        self.rebuild_controls();
    }

    pub(super) fn sync_window_region(&mut self) {
        if !self.visible {
            apply_window_region(self.hwnd, &[], &mut self.last_region_sig);
            return;
        }
        let (w, h, r) = if self.embedded_mode {
            if self.embedded_w <= 2.0 || self.embedded_h <= 2.0 {
                apply_window_region(self.hwnd, &[], &mut self.last_region_sig);
                return;
            }
            (
                self.embedded_w.clamp(1.0, SETTINGS_W),
                self.embedded_h.clamp(1.0, SETTINGS_H),
                self.embedded_radius.max(4.0),
            )
        } else {
            (SETTINGS_W, SETTINGS_H, 16.0)
        };
        let rect = RectF {
            x: 0.0,
            y: 0.0,
            width: w,
            height: h,
        };
        let rects = compute_dock_overlay_region_rects(rect, r, self.scale);
        apply_window_region(self.hwnd, &rects, &mut self.last_region_sig);
    }

    pub(super) fn refresh_live_state_before_open(&mut self) {
        self.monitors = enumerate_monitors();
        let (_, scale) = resolve_target_monitor_rect_and_scale(&self.config.target_monitor_id);
        self.scale = scale;
        let (iw, ia) = self.core.borrow().hook_flags();
        self.intercept_win = iw;
        self.intercept_alt_tab = ia;
        self.hide_taskbar = self.core.borrow().taskbar_settings().hide_taskbar;
        self.autostart_enabled = self.core.borrow().is_autostart_enabled();
        self.autostart_subtitle = self.core.borrow().autostart_status_note();
        self.updater_status = self.core.borrow().updater_status_snapshot();
        self.rebuild_controls();

        let w_px = (SETTINGS_W * scale).round() as u32;
        let h_px = (SETTINGS_H * scale).round() as u32;
        ensure_lazy_window_surface(
            &mut self.surface,
            &self.gpu,
            self.hwnd,
            true,
            w_px,
            h_px,
            scale,
        );
    }

    pub(super) fn open_embedded(&mut self, body: Option<EmbeddedBodySnapshot>) {
        self.refresh_live_state_before_open();
        self.embedded_mode = true;
        self.pending_close_notify = false;
        self.visible = true;
        self.last_win_x_px = None;
        self.last_win_y_px = None;

        let w_px = (SETTINGS_W * self.scale).round() as i32;
        let h_px = (SETTINGS_H * self.scale).round() as i32;
        let (x, y) = if let Some(b) = body {
            self.embedded_w = b.width_dip.clamp(1.0, SETTINGS_W);
            self.embedded_h = b.height_dip.clamp(1.0, SETTINGS_H);
            self.embedded_radius = b.radius_dip.max(4.0);
            self.embedded_alpha = ((b.expand_progress - 0.15) / 0.85).clamp(0.0, 1.0);
            (b.screen_x_px, b.screen_y_px)
        } else {
            let (mon_rect, _) =
                resolve_target_monitor_rect_and_scale(&self.config.target_monitor_id);
            self.embedded_w = SETTINGS_W;
            self.embedded_h = SETTINGS_H;
            self.embedded_radius = 16.0;
            self.embedded_alpha = 1.0;
            (
                mon_rect.left + ((mon_rect.right - mon_rect.left) - w_px) / 2,
                mon_rect.top + ((mon_rect.bottom - mon_rect.top) - h_px) / 2,
            )
        };
        self.last_win_x_px = Some(x);
        self.last_win_y_px = Some(y);
        self.dirty = true;
        self.sync_window_region();
        let _ = self.render_if_dirty();
        let _ = self.gpu.borrow().commit();
        unsafe {
            let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, x, y, w_px, h_px, SWP_SHOWWINDOW);
            let _ = ShowWindow(self.hwnd, SW_SHOW);
            let _ = SetForegroundWindow(self.hwnd);
        }
    }

    pub(super) fn sync_embedded_body(&mut self, body: Option<EmbeddedBodySnapshot>) {
        if !self.visible || !self.embedded_mode {
            return;
        }
        let Some(body) = body else {
            self.hide_internal(false);
            return;
        };
        if self.last_win_x_px != Some(body.screen_x_px)
            || self.last_win_y_px != Some(body.screen_y_px)
        {
            self.last_win_x_px = Some(body.screen_x_px);
            self.last_win_y_px = Some(body.screen_y_px);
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
        let next_w = body.width_dip.clamp(1.0, SETTINGS_W);
        let next_h = body.height_dip.clamp(1.0, SETTINGS_H);
        let next_r = body.radius_dip.max(4.0);
        let next_alpha = ((body.expand_progress - 0.15) / 0.85).clamp(0.0, 1.0);
        if (self.embedded_w - next_w).abs() > 0.25
            || (self.embedded_h - next_h).abs() > 0.25
            || (self.embedded_radius - next_r).abs() > 0.25
            || (self.embedded_alpha - next_alpha).abs() > 0.01
        {
            self.embedded_w = next_w;
            self.embedded_h = next_h;
            self.embedded_radius = next_r;
            self.embedded_alpha = next_alpha;
            self.dirty = true;
            self.sync_window_region();
        }
    }

    pub(super) fn hide_internal(&mut self, notify_dock: bool) {
        if !self.visible {
            return;
        }
        self.reset_quit_confirm();
        self.visible = false;
        if notify_dock && self.embedded_mode {
            self.pending_close_notify = true;
        }
        self.sync_window_region();
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }

    pub(super) fn hide(&mut self) {
        self.hide_internal(true);
    }
}

pub struct SettingsHost {
    hwnd: HWND,
    state: *mut SettingsState,
}

impl SettingsHost {
    pub fn create(
        gpu: Rc<RefCell<SharedGraphicsDevice>>,
        core: Rc<RefCell<CoreBridge>>,
        config: ShellCustomizationConfig,
    ) -> Result<Self, String> {
        let hinstance = unsafe { GetModuleHandleW(None) }
            .map_err(|e| format!("GetModuleHandleW failed: {e}"))?;
        let cursor = unsafe { LoadCursorW(None, IDC_ARROW) }
            .map_err(|e| format!("LoadCursorW failed: {e}"))?;
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(settings_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: cursor,
            lpszClassName: SETTINGS_CLASS_NAME,
            ..Default::default()
        };
        if unsafe { RegisterClassExW(&wc) } == 0
            && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS
        {
            return Err(String::from("RegisterClassExW(Settings) failed"));
        }

        let hide_taskbar = core.borrow().taskbar_settings().hide_taskbar;
        // Avoid synchronous schtasks.exe query on cold-boot; refreshed in refresh_live_state_before_open().
        let autostart_enabled = false;
        let autostart_subtitle = "Launch LimzShell automatically at sign-in";
        let updater_status = core.borrow().updater_status_snapshot();
        let (intercept_win, intercept_alt_tab) = core.borrow().hook_flags();
        let initial_layout = build_settings_layout(
            SettingsTab::Appearance,
            &config,
            &[],
            hide_taskbar,
            autostart_enabled,
            autostart_subtitle,
            intercept_win,
            intercept_alt_tab,
            false,
            &updater_status.phase,
        );

        let (_, scale) = resolve_target_monitor_rect_and_scale(&config.target_monitor_id);
        let w_px = (SETTINGS_W * scale).round().max(1.0) as u32;
        let h_px = (SETTINGS_H * scale).round().max(1.0) as u32;

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                SETTINGS_CLASS_NAME,
                SETTINGS_WINDOW_TITLE,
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
        .map_err(|e| format!("CreateWindowExW(Settings) failed: {e}"))?;

        let formats = {
            let dev = gpu.borrow();
            SettingsFormats {
                brand_title: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    13.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                header_title: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    15.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                eyebrow: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_SEMI_BOLD,
                    10.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                row_label: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    12.5,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                row_subtitle: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
                badge: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    11.0,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                pill: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    11.5,
                    DWRITE_TEXT_ALIGNMENT_CENTER,
                )?,
                nav: dev.build_text_format(
                    DWRITE_FONT_WEIGHT_MEDIUM,
                    12.0,
                    DWRITE_TEXT_ALIGNMENT_LEADING,
                )?,
            }
        };

        let palette = ThemePalette::resolve(
            config.surface_theme,
            config.accent_color,
            config.border_style,
        );

        let boxed = Box::new(SettingsState {
            hwnd,
            scale,
            visible: false,
            tab: SettingsTab::Appearance,
            scroll_y: 0.0,
            config,
            monitors: Vec::new(),
            hide_taskbar,
            autostart_enabled,
            autostart_subtitle,
            intercept_win,
            intercept_alt_tab,
            quit_confirm: QuitConfirmState::default(),
            reset_confirm: QuitConfirmState::default(),
            updater_status,
            palette,
            gpu,
            surface: None,
            formats,
            core,
            layout: initial_layout,
            hovered_idx: None,
            pending_broadcast: None,
            embedded_mode: true,
            embedded_w: SETTINGS_W,
            embedded_h: SETTINGS_H,
            embedded_alpha: 0.0,
            embedded_radius: 16.0,
            last_win_x_px: None,
            last_win_y_px: None,
            last_region_sig: Vec::new(),
            pending_close_notify: false,
            dirty: false,
        });
        boxed.core.borrow().register_settings_hwnd(hwnd);

        let state_ptr = Box::into_raw(boxed);
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
            let _ = ShowWindow(hwnd, SW_HIDE);
        }

        Ok(Self {
            hwnd,
            state: state_ptr,
        })
    }

    pub fn open_embedded(&self, body: Option<EmbeddedBodySnapshot>) {
        unsafe {
            (*self.state).open_embedded(body);
        }
    }

    pub fn open_embedded_and_check_updates(&self, body: Option<EmbeddedBodySnapshot>) {
        unsafe {
            let st = &mut *self.state;
            st.tab = SettingsTab::Updates;
            st.scroll_y = 0.0;
            st.hovered_idx = None;
            st.open_embedded(body);
            st.core.borrow().check_for_updates_async();
        }
    }

    pub fn sync_embedded_body(&self, body: Option<EmbeddedBodySnapshot>) {
        unsafe {
            (*self.state).sync_embedded_body(body);
        }
    }

    pub fn close_embedded(&self) {
        unsafe {
            (*self.state).hide_internal(false);
        }
    }

    pub fn take_pending_close_notify(&self) -> bool {
        unsafe {
            let st = &mut *self.state;
            let val = st.pending_close_notify;
            st.pending_close_notify = false;
            val
        }
    }

    pub fn is_visible(&self) -> bool {
        unsafe { (*self.state).visible }
    }

    pub fn sync_external_config(&self, config: &ShellCustomizationConfig) {
        unsafe {
            let st = &mut *self.state;
            st.config = config.clone();
            st.palette = ThemePalette::resolve(
                st.config.surface_theme,
                st.config.accent_color,
                st.config.border_style,
            );
            st.rebuild_controls();
        }
    }

    pub fn take_pending_broadcast(&self) -> Option<ShellCustomizationConfig> {
        unsafe { (*self.state).pending_broadcast.take() }
    }

    pub fn render_if_dirty(&self) -> bool {
        unsafe { (*self.state).render_if_dirty() }
    }

    pub fn refresh_monitors(&self) {
        unsafe {
            let st = &mut *self.state;
            st.monitors = enumerate_monitors();
            if st.visible {
                st.rebuild_controls();
            }
        }
    }

    pub fn sync_target_monitor(
        &self,
        mon_rect: RECT,
        scale: f32,
        body: Option<EmbeddedBodySnapshot>,
    ) {
        unsafe {
            let st = &mut *self.state;
            let next_scale = if scale.is_finite() && scale > 0.25 {
                scale
            } else {
                1.0
            };
            st.scale = next_scale;
            if st.surface.is_some() || st.visible {
                let w_px = (SETTINGS_W * next_scale).round().max(1.0) as u32;
                let h_px = (SETTINGS_H * next_scale).round().max(1.0) as u32;
                ensure_lazy_window_surface(
                    &mut st.surface,
                    &st.gpu,
                    st.hwnd,
                    true,
                    w_px,
                    h_px,
                    next_scale,
                );
                if st.visible {
                    let (x, y) = if let Some(b) = body {
                        (b.screen_x_px, b.screen_y_px)
                    } else {
                        (
                            mon_rect.left + ((mon_rect.right - mon_rect.left) - w_px as i32) / 2,
                            mon_rect.top + ((mon_rect.bottom - mon_rect.top) - h_px as i32) / 2,
                        )
                    };
                    st.last_win_x_px = Some(x);
                    st.last_win_y_px = Some(y);
                    st.last_region_sig.clear();
                    let _ = SetWindowPos(
                        st.hwnd,
                        HWND_TOPMOST,
                        x,
                        y,
                        w_px as i32,
                        h_px as i32,
                        SWP_NOACTIVATE,
                    );
                    if let Some(b) = body {
                        st.sync_embedded_body(Some(b));
                    }
                    st.sync_window_region();
                    st.dirty = true;
                } else {
                    let _ = SetWindowPos(
                        st.hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        w_px as i32,
                        h_px as i32,
                        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
                    );
                }
            }
        }
    }
}

impl Drop for SettingsHost {
    fn drop(&mut self) {
        unsafe {
            let _ = KillTimer(self.hwnd, TIMER_QUIT_CONFIRM_ID);
            let _ = KillTimer(self.hwnd, TIMER_RESET_CONFIRM_ID);
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            if !self.state.is_null() {
                let _ = Box::from_raw(self.state);
                self.state = null_mut();
            }
            let _ = DestroyWindow(self.hwnd);
        }
    }
}
