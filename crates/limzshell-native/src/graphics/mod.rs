mod banner;
mod glyphs;
mod idle;
mod primitives;
mod tabs;
mod tabs_lists;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::mem::ManuallyDrop;
use std::rc::Rc;

use limzshell_core::events::HardwareHudEvent;
use limzshell_core::models::{
    BatteryDevice, ClipboardItem, NotificationsState, ShellNotification, ShellShapeProfile,
    StashItem,
};
use limzshell_core::services::media::MediaThumbnailRgba;
use limzshell_core::services::notifications::NotificationAccessStatus;
use windows::Foundation::Numerics::Matrix3x2;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1Bitmap1, ID2D1DeviceContext, ID2D1Factory1, ID2D1LinearGradientBrush,
    ID2D1SolidColorBrush, ID2D1StrokeStyle1, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
    D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1, D2D1_LAYER_OPTIONS1_NONE,
    D2D1_LAYER_PARAMETERS1,
};
use windows::Win32::Graphics::DirectComposition::{IDCompositionTarget, IDCompositionVisual};
use windows::Win32::Graphics::DirectWrite::{IDWriteFactory, IDWriteTextFormat, IDWriteTypography};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN};
use windows::Win32::Graphics::Dxgi::{IDXGISwapChain1, DXGI_PRESENT, DXGI_SWAP_CHAIN_FLAG};

use crate::dock_state::BarPosition;
use crate::gpu::{is_device_lost, SharedGraphicsDevice};
use crate::layout::{
    AlertLayout, DragOverLayout, ExpandedLayout, HardwareHudLayout, HitTarget, IdleLayout,
    IncomingNotifLayout, RectF, TabScrollEdgeZone, ToastLayout,
};
use crate::pomodoro::PomodoroEngine;
use crate::state_machine::{
    ActiveTab, PillToastPayload, PomodoroAlertPayload, StashFilter, TopPillMode,
};
use crate::theme::{Rgba, ThemePalette};

use primitives::{
    bind_swapchain_target, create_text_formats, extract_ambient_album_tint, to_d2d_rect,
    to_rounded_rect,
};

#[derive(Debug, Clone, Copy)]
pub enum StashListEntry<'a> {
    File(&'a StashItem),
    Clipboard(&'a ClipboardItem),
}

pub struct RenderState<'a> {
    pub palette: ThemePalette,
    pub shape: ShellShapeProfile,
    pub bar_position: BarPosition,
    pub mode: TopPillMode,
    pub active_tab: ActiveTab,
    pub stash_filter: StashFilter,
    pub pill_rect: RectF,
    pub bottom_radius: f32,
    pub expand_progress: f32,
    pub tab_indicator_x: f32,
    pub tab_indicator_w: f32,
    pub tab_content_t: f32,
    pub tab_slide_dir: f32,
    pub hud_display_level: f32,
    pub pomodoro_ring_progress: f32,
    pub hover_t: f32,
    pub clock_text: &'a str,
    pub date_time_text: &'a str,
    pub now_ms: u64,
    pub idle_battery: Option<(u8, bool)>,
    pub media_title: &'a str,
    pub media_artist: &'a str,
    pub source_app: &'a str,
    pub has_session: bool,
    pub is_playing: bool,
    pub can_seek: bool,
    pub is_seeking: bool,
    pub progress_ratio: f32,
    pub time_pos_text: &'a str,
    pub time_dur_text: &'a str,
    pub pomodoro: PomodoroEngine,
    pub batteries: &'a [BatteryDevice],
    pub notifications: &'a NotificationsState,
    pub notification_access: NotificationAccessStatus,
    pub notif_scroll_y: f32,
    pub stash_entries: &'a [StashListEntry<'a>],
    pub stash_scroll_y: f32,
    pub pomodoro_alert: Option<PomodoroAlertPayload>,
    pub incoming_notification: Option<&'a ShellNotification>,
    pub hardware_hud: Option<HardwareHudEvent>,
    pub system_toast: Option<&'a PillToastPayload>,
    pub hovered: HitTarget,
    pub hovered_tab_edge: Option<TabScrollEdgeZone>,
    pub pressed: HitTarget,
    pub idle_layout: &'a IdleLayout,
    pub expanded_layout: &'a ExpandedLayout,
    pub alert_layout: &'a AlertLayout,
    pub incoming_layout: &'a IncomingNotifLayout,
    pub hud_layout: &'a HardwareHudLayout,
    pub drag_over_layout: &'a DragOverLayout,
    pub toast_layout: &'a ToastLayout,
}

struct CachedAlbumArt {
    track_key: String,
    bitmap: ID2D1Bitmap1,
    dark_tint: Option<Rgba>,
    light_tint: Option<Rgba>,
}

struct CachedSurfaceGradient {
    top: Rgba,
    mid: Rgba,
    bottom: Rgba,
    brush: ID2D1LinearGradientBrush,
}

struct TextFormats {
    clock: IDWriteTextFormat,
    idle_label: IDWriteTextFormat,
    idle_battery: IDWriteTextFormat,
    header_time: IDWriteTextFormat,
    tab_label: IDWriteTextFormat,
    source_badge: IDWriteTextFormat,
    title: IDWriteTextFormat,
    artist: IDWriteTextFormat,
    time_leading: IDWriteTextFormat,
    time_trailing: IDWriteTextFormat,
    pomo_countdown: IDWriteTextFormat,
    btn_center: IDWriteTextFormat,
    small_center: IDWriteTextFormat,
    row_title: IDWriteTextFormat,
    row_sub: IDWriteTextFormat,
    row_pct: IDWriteTextFormat,
    tabular: IDWriteTypography,
}

pub struct GraphicsEngine {
    gpu: Rc<RefCell<SharedGraphicsDevice>>,
    generation: u64,
    hwnd: HWND,
    width_px: u32,
    height_px: u32,
    scale: f32,
    swap_chain: IDXGISwapChain1,
    d2d_factory: ID2D1Factory1,
    d2d_ctx: ID2D1DeviceContext,
    _target_bitmap: Option<ID2D1Bitmap1>,
    dwrite: IDWriteFactory,
    formats: TextFormats,
    _dcomp_target: IDCompositionTarget,
    _dcomp_visual: IDCompositionVisual,
    round_stroke: ID2D1StrokeStyle1,
    dashed_stroke: ID2D1StrokeStyle1,
    solid_brush: ID2D1SolidColorBrush,
    surface_gradient: Option<CachedSurfaceGradient>,
    sheen_gradient: Option<(bool, ID2D1LinearGradientBrush)>,
    album_art: Option<CachedAlbumArt>,
}

impl GraphicsEngine {
    pub fn new(
        gpu: Rc<RefCell<SharedGraphicsDevice>>,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        scale: f32,
    ) -> Result<Self, String> {
        let (surface, d2d_factory, dwrite, font_family, round_stroke, dashed_stroke, generation) = {
            let dev = gpu.borrow();
            let surface = dev.create_window_surface(hwnd, width_px, height_px, scale)?;
            (
                surface,
                dev.d2d_factory.clone(),
                dev.dwrite.clone(),
                dev.font_family.clone(),
                dev.round_stroke.clone(),
                dev.dashed_stroke.clone(),
                dev.generation(),
            )
        };
        let formats = create_text_formats(&dwrite, &font_family)?;

        Ok(Self {
            gpu,
            generation,
            hwnd,
            width_px: surface.width_px,
            height_px: surface.height_px,
            scale: surface.scale,
            swap_chain: surface.swap_chain,
            d2d_factory,
            d2d_ctx: surface.d2d_ctx,
            _target_bitmap: surface.target_bitmap,
            dwrite,
            formats,
            _dcomp_target: surface._dcomp_target,
            _dcomp_visual: surface._dcomp_visual,
            round_stroke,
            dashed_stroke,
            solid_brush: surface.solid_brush,
            surface_gradient: None,
            sheen_gradient: None,
            album_art: None,
        })
    }

    pub(super) fn rebuild_for_current_device(&mut self) -> Result<(), String> {
        let gpu = Rc::clone(&self.gpu);
        *self = Self::new(gpu, self.hwnd, self.width_px, self.height_px, self.scale)?;
        Ok(())
    }

    /// Syncs cached `ID2D1Bitmap1` album art by track key and drops it when no media session exists.
    pub fn sync_album_art(&mut self, thumb: Option<&MediaThumbnailRgba>) {
        let Some(t) = thumb else {
            self.album_art = None;
            return;
        };
        if self
            .album_art
            .as_ref()
            .is_some_and(|cached| cached.track_key == t.track_key)
        {
            return;
        }
        let expected_len = (t.width as usize)
            .saturating_mul(t.height as usize)
            .saturating_mul(4);
        if t.width == 0 || t.height == 0 || t.bytes.len() < expected_len {
            self.album_art = None;
            return;
        }
        let mut pbgra = vec![0u8; expected_len];
        for (src, dst) in t.bytes[..expected_len]
            .as_chunks::<4>()
            .0
            .iter()
            .zip(pbgra.as_chunks_mut::<4>().0.iter_mut())
        {
            let a = src[3] as u16;
            dst[0] = ((src[2] as u16 * a + 127) / 255) as u8;
            dst[1] = ((src[1] as u16 * a + 127) / 255) as u8;
            dst[2] = ((src[0] as u16 * a + 127) / 255) as u8;
            dst[3] = src[3];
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
            self.d2d_ctx.CreateBitmap(
                D2D_SIZE_U {
                    width: t.width,
                    height: t.height,
                },
                Some(pbgra.as_ptr().cast()),
                t.width * 4,
                &props,
            )
        };
        let _ = ManuallyDrop::into_inner(props.colorContext);
        match created {
            Ok(bitmap) => {
                let dark_tint = extract_ambient_album_tint(&t.bytes, t.width, t.height, false);
                let light_tint = extract_ambient_album_tint(&t.bytes, t.width, t.height, true);
                self.album_art = Some(CachedAlbumArt {
                    track_key: t.track_key.clone(),
                    bitmap,
                    dark_tint,
                    light_tint,
                });
            }
            Err(_) => {
                self.album_art = None;
            }
        }
    }

    pub fn resize(&mut self, width_px: u32, height_px: u32, scale: f32) -> Result<(), String> {
        let w = width_px.max(1);
        let h = height_px.max(1);
        let safe_scale = if scale.is_finite() && scale > 0.25 {
            scale
        } else {
            self.scale
        };
        if self.width_px == w
            && self.height_px == h
            && (self.scale - safe_scale).abs() < 1e-4
            && self._target_bitmap.is_some()
        {
            return Ok(());
        }
        self.width_px = w;
        self.height_px = h;
        self.scale = safe_scale;

        // Release both D2D target binding and owned bitmap COM ref before DXGI ResizeBuffers.
        unsafe {
            self.d2d_ctx.SetTarget(None);
        }
        self._target_bitmap = None;
        let res = unsafe {
            self.swap_chain
                .ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))
        };
        if let Err(err) = res {
            if is_device_lost(err.code()) {
                self.gpu.borrow_mut().recreate()?;
            }
            self.rebuild_for_current_device()?;
            return Ok(());
        }

        self._target_bitmap = Some(bind_swapchain_target(
            &self.d2d_ctx,
            &self.swap_chain,
            safe_scale,
        )?);
        let _ = self.gpu.borrow().commit();
        Ok(())
    }

    pub fn render(
        &mut self,
        state: &RenderState<'_>,
        thumb: Option<&MediaThumbnailRgba>,
    ) -> Result<(), String> {
        if self.generation != self.gpu.borrow().generation() {
            self.rebuild_for_current_device()?;
        }
        self.sync_album_art(thumb);
        match self.draw_frame(state) {
            Ok(()) => Ok(()),
            Err(err) if is_device_lost(err.code()) => {
                self.gpu.borrow_mut().recreate()?;
                self.rebuild_for_current_device()?;
                self.sync_album_art(thumb);
                self.draw_frame(state)
                    .map_err(|e| format!("render retry after device recovery failed: {e:?}"))
            }
            Err(err_code) => Err(format!("render failed: {err_code:?}")),
        }
    }

    pub(super) fn draw_frame(&mut self, state: &RenderState<'_>) -> windows::core::Result<()> {
        unsafe {
            self.d2d_ctx.BeginDraw();
            self.d2d_ctx.SetTransform(&Matrix3x2::identity());
            self.d2d_ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            let draw_res = self.paint_capsule(state);
            self.d2d_ctx.SetTransform(&Matrix3x2::identity());
            let end_res = self.d2d_ctx.EndDraw(None, None);
            draw_res?;
            end_res?;

            let present_hr = self.swap_chain.Present(0, DXGI_PRESENT(0));
            if present_hr.is_err() {
                return Err(windows::core::Error::from(present_hr));
            }
        }
        Ok(())
    }

    pub(super) fn paint_capsule(&mut self, state: &RenderState<'_>) -> windows::core::Result<()> {
        let pill = state.pill_rect;
        let palette = state.palette;
        let bg_brush = self.cached_surface_gradient(pill, palette)?;

        let radius = state.bottom_radius.min(pill.height * 0.5).max(1.0);
        self.fill_rounded(
            RectF {
                x: pill.x - 1.0,
                y: pill.y + 4.0,
                width: pill.width + 2.0,
                height: pill.height + 2.0,
            },
            radius + 1.0,
            palette.shadow_outer,
        )?;
        self.fill_rounded(
            RectF {
                x: pill.x,
                y: pill.y + 2.0,
                width: pill.width,
                height: pill.height,
            },
            radius,
            palette.shadow_inner,
        )?;

        let pill_rr = to_rounded_rect(pill, radius);
        unsafe {
            self.d2d_ctx.FillRoundedRectangle(&pill_rr, &bg_brush);
        }

        let clip_geom = unsafe { self.d2d_factory.CreateRoundedRectangleGeometry(&pill_rr)? };
        let layer_params = D2D1_LAYER_PARAMETERS1 {
            contentBounds: to_d2d_rect(pill),
            geometricMask: ManuallyDrop::new(Some(clip_geom.into())),
            maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
            maskTransform: Matrix3x2::identity(),
            opacity: 1.0,
            opacityBrush: ManuallyDrop::new(None),
            layerOptions: D2D1_LAYER_OPTIONS1_NONE,
        };
        unsafe {
            self.d2d_ctx.PushLayer(&layer_params, None);
        }

        let decor_res = self.paint_material_overlays(pill, palette);
        let spec_res = self.paint_floating_rim_highlights(pill, radius, palette);
        let content_res = self.paint_interior(state);
        unsafe {
            self.d2d_ctx.PopLayer();
            let _ = ManuallyDrop::into_inner(layer_params.geometricMask);
            let _ = ManuallyDrop::into_inner(layer_params.opacityBrush);
        }
        decor_res?;
        spec_res?;
        content_res?;

        let rim_rect = RectF {
            x: pill.x + 0.5,
            y: pill.y + 0.5,
            width: (pill.width - 1.0).max(1.0),
            height: (pill.height - 1.0).max(1.0),
        };
        let rim_rr = to_rounded_rect(rim_rect, (radius - 0.5).max(0.5));
        let rim_brush = self.solid_brush(palette.border);
        unsafe {
            self.d2d_ctx
                .DrawRoundedRectangle(&rim_rr, rim_brush, 1.0, None);
        }
        Ok(())
    }

    pub(super) fn paint_material_overlays(
        &mut self,
        pill: RectF,
        palette: ThemePalette,
    ) -> windows::core::Result<()> {
        if palette.has_liquid_sheen {
            let brush = self.cached_sheen_gradient(pill, palette.is_light)?;
            unsafe {
                self.d2d_ctx.FillRectangle(&to_d2d_rect(pill), &brush);
            }
        }

        if palette.has_cyber_grid {
            let grid_brush = self.solid_brush(Rgba::from_hex(0x94A3B8, 0.055));
            let step = 16.0;
            let mut gx = (pill.x / step).ceil() * step;
            while gx < pill.right() {
                unsafe {
                    self.d2d_ctx.DrawLine(
                        D2D_POINT_2F { x: gx, y: pill.y },
                        D2D_POINT_2F {
                            x: gx,
                            y: pill.bottom(),
                        },
                        grid_brush,
                        1.0,
                        None,
                    );
                }
                gx += step;
            }
            let mut gy = (pill.y / step).ceil() * step;
            while gy < pill.bottom() {
                unsafe {
                    self.d2d_ctx.DrawLine(
                        D2D_POINT_2F { x: pill.x, y: gy },
                        D2D_POINT_2F {
                            x: pill.right(),
                            y: gy,
                        },
                        grid_brush,
                        1.0,
                        None,
                    );
                }
                gy += step;
            }
            let accent_wash = self.solid_brush(palette.accent_soft.with_alpha(0.35));
            let strip = RectF {
                x: pill.x,
                y: pill.y,
                width: pill.width,
                height: (pill.height * 0.22).min(24.0),
            };
            unsafe {
                self.d2d_ctx.FillRectangle(&to_d2d_rect(strip), accent_wash);
            }
        }
        Ok(())
    }

    pub(super) fn paint_floating_rim_highlights(
        &self,
        pill: RectF,
        radius: f32,
        palette: ThemePalette,
    ) -> windows::core::Result<()> {
        let inset_x = (radius * 0.65).min(pill.width * 0.3);
        let spec_brush = self.solid_brush(palette.specular_top);
        unsafe {
            self.d2d_ctx.DrawLine(
                D2D_POINT_2F {
                    x: pill.x + inset_x,
                    y: pill.y + 1.0,
                },
                D2D_POINT_2F {
                    x: pill.right() - inset_x,
                    y: pill.y + 1.0,
                },
                spec_brush,
                1.0,
                None,
            );
        }
        if palette.inner_bottom_rim.a > 0.001 {
            let bot_brush = self.solid_brush(palette.inner_bottom_rim);
            unsafe {
                self.d2d_ctx.DrawLine(
                    D2D_POINT_2F {
                        x: pill.x + inset_x,
                        y: pill.bottom() - 1.0,
                    },
                    D2D_POINT_2F {
                        x: pill.right() - inset_x,
                        y: pill.bottom() - 1.0,
                    },
                    bot_brush,
                    1.0,
                    None,
                );
            }
        }
        Ok(())
    }

    pub(super) fn paint_interior(&self, state: &RenderState<'_>) -> windows::core::Result<()> {
        let p = state.expand_progress.clamp(0.0, 1.0);
        let settle_dir = if state.bar_position.unfolds_downward() {
            -1.0
        } else {
            1.0
        };
        if p < 0.36 {
            let alpha = (1.0 - p / 0.36).clamp(0.0, 1.0);
            let dy = 2.5 * settle_dir * (1.0 - alpha);
            self.with_translation(0.0, dy, || self.paint_idle_content(state, alpha))?;
        }
        if p > 0.30 {
            let alpha = ((p - 0.30) / 0.70).clamp(0.0, 1.0);
            let dy = 5.0 * settle_dir * (1.0 - alpha);
            self.with_translation(0.0, dy, || match state.mode {
                TopPillMode::DragOverActive => self.paint_drag_over(state, alpha),
                TopPillMode::ManualExpanded { .. } => self.paint_expanded_content(state, alpha),
                TopPillMode::PomodoroAlert => self.paint_pomodoro_alert(state, alpha),
                TopPillMode::IncomingNotification => self.paint_incoming_notification(state, alpha),
                TopPillMode::HardwareHud => self.paint_hardware_hud(state, alpha),
                TopPillMode::SystemToast => self.paint_system_toast(state, alpha),
                TopPillMode::Idle => Ok(()),
            })?;
        }
        Ok(())
    }
}
