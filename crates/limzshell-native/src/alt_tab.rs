use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::{size_of, ManuallyDrop};
use std::ptr::null_mut;
use std::rc::Rc;
use std::time::Instant;

use limzshell_core::models::{RunningApp, ShellCustomizationConfig, SurfaceThemePreset};
use limzshell_core::services::preview::RawWindowPreviewBgra;
use limzshell_core::services::switcher::step_switcher_index;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_NONE,
    D2D1_BITMAP_PROPERTIES1, D2D1_DRAW_TEXT_OPTIONS_CLIP,
    D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_LAYER_OPTIONS1_NONE, D2D1_LAYER_PARAMETERS1,
    D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, DWRITE_FONT_WEIGHT_MEDIUM, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, LoadCursorW,
    RegisterClassExW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_USERDATA, HWND_TOPMOST,
    IDC_ARROW, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOWNOACTIVATE, WM_DESTROY,
    WM_LBUTTONUP, WM_MOUSEMOVE, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::bridge::{
    CoreBridge, CORE_EVENT_ALT_TAB_CANCEL, CORE_EVENT_ALT_TAB_COMMIT, CORE_EVENT_ALT_TAB_STEP,
    CORE_EVENT_PREVIEW_READY, WM_APP_CORE_EVENT,
};
use crate::dock_graphics::build_attached_island_geometries_with_factory;
use crate::dock_state::ATTACHED_WING_WIDTH;
use crate::dock_window::primary_monitor_rect_and_scale;
use crate::gpu::{is_device_lost, SharedGraphicsDevice, WindowRenderSurface};
use crate::icons::{draw_lucide_centered, LucideIcon};
use crate::layout::RectF;
use crate::spring::{
    compute_dock_overlay_horizontal_pos, compute_dock_overlay_window_pos, DockCenterAnchorSnapshot,
    OverlayMorphPhase, OverlayMorphState, SpringValue,
};
use crate::theme::{Rgba, ThemePalette};
use crate::window::{
    apply_window_region, compute_dock_overlay_region_rects, decode_lparam_coords, RegionRect,
};

const ALTTAB_CLASS_NAME: PCWSTR = w!("LimzShellNativeAltTab");
const ALTTAB_WINDOW_TITLE: PCWSTR = w!("LimzShell AltTab Switcher");
const ALTTAB_EDGE_INSET_DIP: f32 = 2.0;
const ALTTAB_MAX_BODY_WIDTH_DIP: f32 = 952.0;
const ALTTAB_BODY_HEIGHT_DIP: f32 = 212.0;
const ALTTAB_CANVAS_WIDTH_DIP: f32 = ALTTAB_MAX_BODY_WIDTH_DIP + ATTACHED_WING_WIDTH * 2.0;
const ALTTAB_CANVAS_HEIGHT_DIP: f32 = ALTTAB_BODY_HEIGHT_DIP + 8.0;
const MAX_VISIBLE_CARDS: usize = 5;
const CARD_WIDTH_DIP: f32 = 176.0;
const CARD_HEIGHT_DIP: f32 = 148.0;
const CARD_GAP_DIP: f32 = 10.0;
const CARDS_OFFSET_Y: f32 = 48.0;

struct AltTabFormats {
    title: IDWriteTextFormat,
    badge: IDWriteTextFormat,
}

struct AltTabState {
    hwnd: HWND,
    scale: f32,
    palette: ThemePalette,
    gpu: Rc<RefCell<SharedGraphicsDevice>>,
    surface: WindowRenderSurface,
    formats: AltTabFormats,
    core: Rc<RefCell<CoreBridge>>,
    windows: Vec<RunningApp>,
    selected_idx: usize,
    hovered_card: Option<usize>,
    highlight_x: SpringValue,
    morph: OverlayMorphState,
    anchor_monitor_rect: RECT,
    win_y_px: i32,
    last_win_x_px: Option<i32>,
    capsule_center_x: f32,
    last_frame: Instant,
    last_region_sig: Vec<RegionRect>,
    pending_open_reverse: Option<bool>,
    /// Preview bitmaps are strictly dropped on close settle to preserve idle memory budget.
    preview_bitmaps: HashMap<isize, ID2D1Bitmap1>,
    dirty: bool,
}

impl AltTabState {
    fn visible_slice_range(&self) -> (usize, usize) {
        let len = self.windows.len();
        if len <= MAX_VISIBLE_CARDS {
            return (0, len);
        }
        let half = MAX_VISIBLE_CARDS / 2;
        let start = self
            .selected_idx
            .saturating_sub(half)
            .min(len - MAX_VISIBLE_CARDS);
        (start, start + MAX_VISIBLE_CARDS)
    }

    fn target_body_width(&self) -> f32 {
        let (start, end) = self.visible_slice_range();
        let count = end.saturating_sub(start).max(1);
        let cards_w =
            (count as f32) * CARD_WIDTH_DIP + ((count.saturating_sub(1)) as f32) * CARD_GAP_DIP;
        (cards_w + 32.0).clamp(240.0, ALTTAB_MAX_BODY_WIDTH_DIP)
    }

    fn target_body_origin(&self) -> (f32, f32, f32) {
        let w = self.target_body_width();
        let wing_pad = if self.morph.attached_bottom {
            ATTACHED_WING_WIDTH
        } else {
            0.0
        };
        let x = (self.capsule_center_x - w * 0.5).clamp(
            wing_pad,
            (ALTTAB_CANVAS_WIDTH_DIP - w - wing_pad).max(wing_pad),
        );
        let y = if self.morph.unfold_downward {
            ALTTAB_EDGE_INSET_DIP
        } else if self.morph.attached_bottom {
            (ALTTAB_CANVAS_HEIGHT_DIP - ALTTAB_BODY_HEIGHT_DIP).max(0.0)
        } else {
            (ALTTAB_CANVAS_HEIGHT_DIP - ALTTAB_EDGE_INSET_DIP - ALTTAB_BODY_HEIGHT_DIP).max(0.0)
        };
        (x, y, w)
    }

    fn card_rects(&self) -> Vec<(usize, RectF)> {
        let (start, end) = self.visible_slice_range();
        let count = end.saturating_sub(start);
        if count == 0 {
            return Vec::new();
        }
        let (bx, by, bw) = self.target_body_origin();
        let total_w =
            (count as f32) * CARD_WIDTH_DIP + ((count.saturating_sub(1)) as f32) * CARD_GAP_DIP;
        let x0 = bx + (bw - total_w) * 0.5;
        let y0 = by + CARDS_OFFSET_Y;
        (start..end)
            .enumerate()
            .map(|(vis_i, abs_i)| {
                (
                    abs_i,
                    RectF {
                        x: x0 + (vis_i as f32) * (CARD_WIDTH_DIP + CARD_GAP_DIP),
                        y: y0,
                        width: CARD_WIDTH_DIP,
                        height: CARD_HEIGHT_DIP,
                    },
                )
            })
            .collect()
    }

    fn sync_window_region(&mut self) {
        if !self.morph.is_visible() {
            apply_window_region(self.hwnd, &[], &mut self.last_region_sig);
            return;
        }
        let capsule = self.morph.live_capsule_rect(
            ALTTAB_CANVAS_WIDTH_DIP,
            ALTTAB_CANVAS_HEIGHT_DIP,
            ALTTAB_EDGE_INSET_DIP,
            self.capsule_center_x,
        );
        let rects = compute_dock_overlay_region_rects(
            capsule,
            self.morph.radius.position,
            self.morph.attached_bottom,
            self.scale,
        );
        apply_window_region(self.hwnd, &rects, &mut self.last_region_sig);
    }

    fn open_from_dock(&mut self, anchor: DockCenterAnchorSnapshot, reverse: bool) -> bool {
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
        self.preview_bitmaps.clear();

        let (start, end) = self.visible_slice_range();
        {
            let c = self.core.borrow();
            for win in &self.windows[start..end] {
                c.request_alt_tab_preview_async(win.hwnd, self.hwnd);
            }
        }

        let scale = if anchor.scale.is_finite() && anchor.scale > 0.25 {
            anchor.scale
        } else {
            1.0
        };
        let w_px = (ALTTAB_CANVAS_WIDTH_DIP * scale).round().max(1.0) as u32;
        let h_px = (ALTTAB_CANVAS_HEIGHT_DIP * scale).round().max(1.0) as u32;
        if (self.scale - scale).abs() > 0.01
            || self.surface.width_px != w_px
            || self.surface.height_px != h_px
        {
            self.scale = scale;
            let mut dev = self.gpu.borrow_mut();
            let _ = self.surface.resize(&mut dev, w_px, h_px, scale);
        }

        let (win_x, win_y, center_x) = compute_dock_overlay_window_pos(
            anchor,
            ALTTAB_CANVAS_WIDTH_DIP,
            ALTTAB_CANVAS_HEIGHT_DIP,
            ALTTAB_EDGE_INSET_DIP,
        );
        self.anchor_monitor_rect = anchor.monitor_rect;
        self.win_y_px = win_y;
        self.last_win_x_px = Some(win_x);
        self.capsule_center_x = center_x;
        let target_w = self.target_body_width();
        self.morph
            .begin_open(anchor, target_w, ALTTAB_BODY_HEIGHT_DIP, 20.0, false);

        if let Some((_, sel_r)) = self
            .card_rects()
            .into_iter()
            .find(|(idx, _)| *idx == self.selected_idx)
        {
            self.highlight_x.snap_to(sel_r.x);
        }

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

    fn step_selection(&mut self, reverse: bool) {
        self.selected_idx = step_switcher_index(self.selected_idx, self.windows.len(), reverse);
        if let Some((_, sel_r)) = self
            .card_rects()
            .into_iter()
            .find(|(idx, _)| *idx == self.selected_idx)
        {
            self.highlight_x.set_target(sel_r.x);
        }
        let (start, end) = self.visible_slice_range();
        let missing: Vec<isize> = self.windows[start..end]
            .iter()
            .map(|w| w.hwnd)
            .filter(|h| !self.preview_bitmaps.contains_key(h))
            .collect();
        for hwnd in missing {
            self.core
                .borrow()
                .request_alt_tab_preview_async(hwnd, self.hwnd);
        }
        self.last_frame = Instant::now();
        self.dirty = true;
    }

    fn on_commit(&mut self) {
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

    fn begin_close(&mut self) {
        if !self.morph.is_open_or_opening() {
            return;
        }
        self.hovered_card = None;
        self.core.borrow().set_switcher_active(false);
        self.morph.begin_close(false);
        self.last_frame = Instant::now();
        self.dirty = true;
        if self.morph.phase == OverlayMorphPhase::Hidden {
            self.finish_hide_cleanup();
        }
    }

    fn force_hide_immediate(&mut self) {
        if !self.morph.is_visible() {
            return;
        }
        self.core.borrow().set_switcher_active(false);
        self.morph.begin_close(true);
        self.finish_hide_cleanup();
    }

    fn finish_hide_cleanup(&mut self) {
        self.hovered_card = None;
        self.preview_bitmaps.clear();
        self.windows.clear();
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
        self.sync_window_region();
    }

    fn upload_preview(&mut self, frame: &RawWindowPreviewBgra) {
        if !self.morph.is_open_or_opening()
            || frame.width == 0
            || frame.height == 0
            || frame.pbgra.is_empty()
        {
            return;
        }
        let expected = (frame.width as usize)
            .saturating_mul(frame.height as usize)
            .saturating_mul(4);
        if frame.pbgra.len() < expected {
            return;
        }
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: ManuallyDrop::new(None),
        };
        let created = unsafe {
            self.surface.d2d_ctx.CreateBitmap(
                D2D_SIZE_U {
                    width: frame.width,
                    height: frame.height,
                },
                Some(frame.pbgra.as_ptr().cast()),
                frame.width * 4,
                &props,
            )
        };
        let _ = ManuallyDrop::into_inner(props.colorContext);
        if let Ok(bmp) = created {
            self.preview_bitmaps.insert(frame.hwnd, bmp);
            self.dirty = true;
        }
    }

    fn is_animating(&self) -> bool {
        self.morph.is_animating()
            || (self.morph.is_visible() && !self.highlight_x.is_settled(0.4, 1.0))
    }

    fn step_animation(&mut self) {
        if !self.morph.is_visible() {
            return;
        }
        let now = Instant::now();
        let dt = now.saturating_duration_since(self.last_frame).as_secs_f32();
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
    }

    fn sync_anchor_center_x_px(&mut self, center_x_px: i32) {
        if !self.morph.is_visible() {
            return;
        }
        let (win_x, center_x_dip) = compute_dock_overlay_horizontal_pos(
            self.anchor_monitor_rect,
            self.scale,
            center_x_px,
            ALTTAB_CANVAS_WIDTH_DIP,
        );
        if self.last_win_x_px != Some(win_x) {
            self.last_win_x_px = Some(win_x);
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    win_x,
                    self.win_y_px,
                    0,
                    0,
                    SWP_NOACTIVATE | SWP_NOSIZE,
                );
            }
        }
        if (self.capsule_center_x - center_x_dip).abs() > 0.1 {
            let prev_bx = self.target_body_origin().0;
            self.capsule_center_x = center_x_dip;
            let delta = self.target_body_origin().0 - prev_bx;
            self.highlight_x.position += delta;
            self.highlight_x.target += delta;
            self.dirty = true;
            self.sync_window_region();
        }
    }

    fn render_if_dirty(&mut self) -> bool {
        if !self.morph.is_visible() || !self.dirty {
            return false;
        }
        self.dirty = false;
        if self.surface.generation != self.gpu.borrow().generation() {
            let dev = self.gpu.borrow();
            if let Ok(surf) = dev.create_window_surface(
                self.hwnd,
                self.surface.width_px,
                self.surface.height_px,
                self.scale,
            ) {
                self.surface = surf;
            }
        }
        let res = self.draw_frame();
        if let Err(err) = res {
            if is_device_lost(err.code()) {
                let _ = self.gpu.borrow_mut().recreate();
                let dev = self.gpu.borrow();
                if let Ok(surf) = dev.create_window_surface(
                    self.hwnd,
                    self.surface.width_px,
                    self.surface.height_px,
                    self.scale,
                ) {
                    self.surface = surf;
                    let _ = self.draw_frame();
                }
            }
        }
        true
    }

    fn draw_frame(&self) -> windows::core::Result<()> {
        let ctx = &self.surface.d2d_ctx;
        let p = self.palette;
        let capsule = self.morph.live_capsule_rect(
            ALTTAB_CANVAS_WIDTH_DIP,
            ALTTAB_CANVAS_HEIGHT_DIP,
            ALTTAB_EDGE_INSET_DIP,
            self.capsule_center_x,
        );
        let rad = self
            .morph
            .radius
            .position
            .min(capsule.height * 0.5)
            .max(2.0);
        let attached_bottom = self.morph.attached_bottom;
        let content_alpha = self.morph.content_alpha();
        let settle_y = self.morph.content_settle_y();

        unsafe {
            ctx.BeginDraw();
            ctx.SetTransform(&Matrix3x2::identity());
            ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let clip_geom = if attached_bottom {
                let factory = &self.gpu.borrow().d2d_factory;
                let (fill_geom, stroke_geom) =
                    build_attached_island_geometries_with_factory(factory, capsule, rad)?;
                self.surface.solid_brush.SetColor(&p.surface_mid.to_d2d());
                ctx.FillGeometry(&fill_geom, &self.surface.solid_brush, None);
                self.surface.solid_brush.SetColor(&p.border.to_d2d());
                ctx.DrawGeometry(&stroke_geom, &self.surface.solid_brush, 1.0, None);
                fill_geom.into()
            } else {
                let cap_rr = rr(capsule, rad);
                self.surface.solid_brush.SetColor(&p.surface_mid.to_d2d());
                ctx.FillRoundedRectangle(&cap_rr, &self.surface.solid_brush);
                self.surface.solid_brush.SetColor(&p.specular_top.to_d2d());
                ctx.DrawLine(
                    D2D_POINT_2F {
                        x: capsule.x + rad,
                        y: capsule.y + 1.0,
                    },
                    D2D_POINT_2F {
                        x: capsule.right() - rad,
                        y: capsule.y + 1.0,
                    },
                    &self.surface.solid_brush,
                    1.0,
                    None,
                );
                self.surface.solid_brush.SetColor(&p.border.to_d2d());
                ctx.DrawRoundedRectangle(&cap_rr, &self.surface.solid_brush, 1.0, None);
                self.gpu
                    .borrow()
                    .d2d_factory
                    .CreateRoundedRectangleGeometry(&cap_rr)?
                    .into()
            };

            if content_alpha > 0.02 && !self.windows.is_empty() {
                let layer = D2D1_LAYER_PARAMETERS1 {
                    contentBounds: to_d2d_rect(capsule),
                    geometricMask: ManuallyDrop::new(Some(clip_geom)),
                    maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                    maskTransform: Matrix3x2::identity(),
                    opacity: content_alpha,
                    opacityBrush: ManuallyDrop::new(None),
                    layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                };
                ctx.PushLayer(&layer, None);
                ctx.SetTransform(&Matrix3x2::translation(0.0, settle_y));
                self.draw_cards_interior(p);
                ctx.SetTransform(&Matrix3x2::identity());
                ctx.PopLayer();
                let _ = ManuallyDrop::into_inner(layer.geometricMask);
                let _ = ManuallyDrop::into_inner(layer.opacityBrush);
            }

            ctx.EndDraw(None, None)?;
            let hr = self.surface.swap_chain.Present(0, DXGI_PRESENT(0));
            if hr.is_err() {
                return Err(windows::core::Error::from(hr));
            }
        }
        Ok(())
    }

    fn draw_cards_interior(&self, p: ThemePalette) {
        let ctx = &self.surface.d2d_ctx;
        let cards = self.card_rects();
        if cards.is_empty() {
            return;
        }
        let (bx, by, bw) = self.target_body_origin();

        unsafe {
            // Header bar: Lucide AppWindow icon + "Window Switcher" + count + Esc keycap.
            let hdr_y = by + 11.0;
            {
                let gpu = self.gpu.borrow();
                draw_lucide_centered(
                    ctx,
                    &gpu,
                    &self.surface.solid_brush,
                    LucideIcon::AppWindow,
                    bx + 24.0,
                    hdr_y + 11.0,
                    14.0,
                    p.text_secondary,
                );
            }
            let hdr_text = format!("Window Switcher  ({})", self.windows.len());
            self.draw_text(
                &hdr_text,
                &self.formats.title,
                RectF {
                    x: bx + 38.0,
                    y: hdr_y,
                    width: 220.0,
                    height: 22.0,
                },
                p.text_primary,
            );
            let esc_r = RectF {
                x: bx + bw - 48.0,
                y: hdr_y + 1.0,
                width: 32.0,
                height: 20.0,
            };
            self.surface.solid_brush.SetColor(&p.card_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(esc_r, 5.0), &self.surface.solid_brush);
            self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(esc_r, 5.0), &self.surface.solid_brush, 1.0, None);
            self.draw_text("Esc", &self.formats.badge, esc_r, p.text_secondary);

            self.surface.solid_brush.SetColor(&p.divider.to_d2d());
            ctx.DrawLine(
                D2D_POINT_2F {
                    x: bx + 16.0,
                    y: by + CARDS_OFFSET_Y - 8.0,
                },
                D2D_POINT_2F {
                    x: bx + bw - 16.0,
                    y: by + CARDS_OFFSET_Y - 8.0,
                },
                &self.surface.solid_brush,
                1.0,
                None,
            );

            // Spring-animated selection card (calm soft fill + hairline border + crisp bottom bar).
            let sel_r = RectF {
                x: self.highlight_x.position,
                y: by + CARDS_OFFSET_Y,
                width: CARD_WIDTH_DIP,
                height: CARD_HEIGHT_DIP,
            };
            self.surface
                .solid_brush
                .SetColor(&p.tile_active_bg.to_d2d());
            ctx.FillRoundedRectangle(&rr(sel_r, 12.0), &self.surface.solid_brush);
            self.surface
                .solid_brush
                .SetColor(&p.tile_active_border.to_d2d());
            ctx.DrawRoundedRectangle(&rr(sel_r, 12.0), &self.surface.solid_brush, 1.0, None);
            let sel_bar = RectF {
                x: sel_r.x + 28.0,
                y: sel_r.bottom() - 2.0,
                width: sel_r.width - 56.0,
                height: 2.0,
            };
            self.surface.solid_brush.SetColor(&p.accent.to_d2d());
            ctx.FillRoundedRectangle(&rr(sel_bar, 1.0), &self.surface.solid_brush);

            for (abs_i, card) in cards {
                let Some(win) = self.windows.get(abs_i) else {
                    continue;
                };
                if abs_i != self.selected_idx {
                    let bg = if self.hovered_card == Some(abs_i) {
                        p.hover_bg
                    } else {
                        p.card_bg
                    };
                    self.surface.solid_brush.SetColor(&bg.to_d2d());
                    ctx.FillRoundedRectangle(&rr(card, 12.0), &self.surface.solid_brush);
                    self.surface.solid_brush.SetColor(&p.card_border.to_d2d());
                    ctx.DrawRoundedRectangle(&rr(card, 12.0), &self.surface.solid_brush, 1.0, None);
                }

                let badge_r = RectF {
                    x: card.x + 8.0,
                    y: card.y + 8.0,
                    width: 18.0,
                    height: 18.0,
                };
                self.surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                ctx.FillRoundedRectangle(&rr(badge_r, 5.0), &self.surface.solid_brush);
                let init: String = win
                    .process_name
                    .chars()
                    .find(|c| c.is_alphanumeric())
                    .map(|c| c.to_ascii_uppercase().to_string())
                    .unwrap_or_else(|| String::from("W"));
                self.draw_text(
                    &init,
                    &self.formats.badge,
                    badge_r,
                    if abs_i == self.selected_idx {
                        p.text_primary
                    } else {
                        p.text_secondary
                    },
                );

                let title_r = RectF {
                    x: badge_r.right() + 6.0,
                    y: card.y + 7.0,
                    width: card.width - 38.0,
                    height: 20.0,
                };
                self.draw_text(
                    &win.title,
                    &self.formats.title,
                    title_r,
                    if abs_i == self.selected_idx {
                        p.text_primary
                    } else {
                        p.text_body
                    },
                );

                // 16:10 Rounded-clipped Thumbnail frame (`R_inner = 8`).
                let thumb_r = RectF {
                    x: card.x + 8.0,
                    y: card.y + 32.0,
                    width: card.width - 16.0,
                    height: 100.0,
                };
                let thumb_rr = rr(thumb_r, 8.0);
                self.surface.solid_brush.SetColor(&p.well_bg.to_d2d());
                ctx.FillRoundedRectangle(&thumb_rr, &self.surface.solid_brush);

                if let Some(bmp) = self.preview_bitmaps.get(&win.hwnd) {
                    if let Ok(clip) = self
                        .gpu
                        .borrow()
                        .d2d_factory
                        .CreateRoundedRectangleGeometry(&thumb_rr)
                    {
                        let layer = D2D1_LAYER_PARAMETERS1 {
                            contentBounds: to_d2d_rect(thumb_r),
                            geometricMask: ManuallyDrop::new(Some(clip.into())),
                            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                            maskTransform: Matrix3x2::identity(),
                            opacity: 1.0,
                            opacityBrush: ManuallyDrop::new(None),
                            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                        };
                        ctx.PushLayer(&layer, None);
                        ctx.DrawBitmap(
                            bmp,
                            Some(&to_d2d_rect(thumb_r)),
                            1.0,
                            D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC,
                            None,
                            None,
                        );
                        ctx.PopLayer();
                        let _ = ManuallyDrop::into_inner(layer.geometricMask);
                        let _ = ManuallyDrop::into_inner(layer.opacityBrush);
                    }
                } else {
                    let badge = if win.is_minimized {
                        "Minimized"
                    } else {
                        win.process_name.as_str()
                    };
                    self.draw_text(badge, &self.formats.badge, thumb_r, p.text_secondary);
                }
            }
        }
    }

    fn draw_text(&self, text: &str, fmt: &IDWriteTextFormat, rect: RectF, color: Rgba) {
        let wide: Vec<u16> = HSTRING::from(text).as_wide().to_vec();
        unsafe {
            self.surface.solid_brush.SetColor(&color.to_d2d());
            self.surface.d2d_ctx.DrawText(
                &wide,
                fmt,
                &to_d2d_rect(rect),
                &self.surface.solid_brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                windows::Win32::Graphics::DirectWrite::DWRITE_MEASURING_MODE_NATURAL,
            );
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
        if unsafe { RegisterClassExW(&wc) } == 0 {
            return Err(String::from("RegisterClassExW(AltTab) failed"));
        }

        let (_, scale) = primary_monitor_rect_and_scale();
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

        let (surface, formats) = {
            let dev = gpu.borrow();
            let surf = dev.create_window_surface(hwnd, w_px, h_px, scale)?;
            let fmts = AltTabFormats {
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
            };
            (surf, fmts)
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
            surface,
            formats,
            core,
            windows: Vec::new(),
            selected_idx: 0,
            hovered_card: None,
            highlight_x: SpringValue::new(0.0, 520.0, 38.0, 0.75),
            morph: OverlayMorphState::default(),
            anchor_monitor_rect: RECT::default(),
            win_y_px: 0,
            last_win_x_px: None,
            capsule_center_x: ALTTAB_CANVAS_WIDTH_DIP * 0.5,
            last_frame: Instant::now(),
            last_region_sig: Vec::new(),
            pending_open_reverse: None,
            preview_bitmaps: HashMap::new(),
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

    pub fn take_ready_to_restore_dock(&self) -> bool {
        unsafe {
            let st = &mut *self.state;
            let ready = st.morph.ready_to_restore_dock;
            st.morph.ready_to_restore_dock = false;
            ready
        }
    }

    pub fn is_animating(&self) -> bool {
        unsafe { (*self.state).is_animating() }
    }

    pub fn is_visible(&self) -> bool {
        unsafe { (*self.state).morph.is_visible() }
    }

    pub fn step_animation(&self) {
        unsafe { (*self.state).step_animation() };
    }

    pub fn live_width_dip(&self) -> f32 {
        unsafe { (*self.state).morph.width.position }
    }

    pub fn sync_anchor_center_x_px(&self, center_x_px: i32) {
        unsafe { (*self.state).sync_anchor_center_x_px(center_x_px) };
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
        WM_MOUSEMOVE => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / st.scale;
            let ly = cy as f32 / st.scale;
            let hit = st
                .card_rects()
                .into_iter()
                .find(|(_, r)| r.contains(lx, ly))
                .map(|(i, _)| i);
            if hit != st.hovered_card {
                st.hovered_card = hit;
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / st.scale;
            let ly = cy as f32 / st.scale;
            if let Some((abs_i, _)) = st
                .card_rects()
                .into_iter()
                .find(|(_, r)| r.contains(lx, ly))
            {
                st.selected_idx = abs_i;
                st.on_commit();
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn to_d2d_rect(r: RectF) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}

fn rr(r: RectF, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: to_d2d_rect(r),
        radiusX: radius,
        radiusY: radius,
    }
}
