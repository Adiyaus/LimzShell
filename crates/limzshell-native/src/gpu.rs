use std::mem::ManuallyDrop;

use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, FALSE, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext, ID2D1Factory1,
    ID2D1SolidColorBrush, ID2D1StrokeStyle1, D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
    D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_CAP_STYLE_ROUND,
    D2D1_DASH_STYLE_CUSTOM, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_LINE_JOIN_ROUND,
    D2D1_STROKE_STYLE_PROPERTIES1, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1_UNIT_MODE_DIPS,
};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1,
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, IDWriteTypography,
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_UNKNOWN,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIAdapter, IDXGIDevice, IDXGIDevice1, IDXGIDevice3, IDXGIFactory2, IDXGISurface,
    IDXGISwapChain1, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

use crate::icons::IconCache;

/// Single process-wide GPU & typography device shared by all native hosts.
pub struct SharedGraphicsDevice {
    _d3d_device: ID3D11Device,
    dxgi_device: IDXGIDevice,
    dxgi_device3: Option<IDXGIDevice3>,
    dxgi_factory: IDXGIFactory2,
    pub d2d_factory: ID2D1Factory1,
    pub d2d_device: ID2D1Device,
    pub dwrite: IDWriteFactory,
    pub font_family: HSTRING,
    pub tabular: IDWriteTypography,
    pub dcomp_device: IDCompositionDevice,
    pub round_stroke: ID2D1StrokeStyle1,
    pub dashed_stroke: ID2D1StrokeStyle1,
    pub icon_cache: IconCache,
    generation: u64,
}

/// Per-HWND DirectComposition swapchain and Direct2D context bound to `SharedGraphicsDevice`.
pub struct WindowRenderSurface {
    pub hwnd: HWND,
    pub width_px: u32,
    pub height_px: u32,
    pub scale: f32,
    pub swap_chain: IDXGISwapChain1,
    pub d2d_ctx: ID2D1DeviceContext,
    pub target_bitmap: Option<ID2D1Bitmap1>,
    pub _dcomp_target: IDCompositionTarget,
    pub _dcomp_visual: IDCompositionVisual,
    pub solid_brush: ID2D1SolidColorBrush,
    pub generation: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LazySurfaceAction {
    None,
    Create,
    Recreate,
    Resize,
}

#[allow(clippy::too_many_arguments)]
pub fn plan_lazy_surface_action(
    has_surface: bool,
    visible: bool,
    surface_gen: u64,
    device_gen: u64,
    current_size: (u32, u32),
    target_size: (u32, u32),
    current_scale: f32,
    target_scale: f32,
) -> LazySurfaceAction {
    if !visible {
        return LazySurfaceAction::None;
    }
    if !has_surface {
        return LazySurfaceAction::Create;
    }
    if surface_gen != device_gen {
        return LazySurfaceAction::Recreate;
    }
    if current_size != target_size || (current_scale - target_scale).abs() > 0.01 {
        return LazySurfaceAction::Resize;
    }
    LazySurfaceAction::None
}

/// Ensures an on-demand `WindowRenderSurface` exists and matches GPU generation/size/DPI.
/// Returns `true` when created or recreated so callers can drop stale D2D bitmaps.
pub fn ensure_lazy_window_surface(
    surface: &mut Option<WindowRenderSurface>,
    gpu: &std::cell::RefCell<SharedGraphicsDevice>,
    hwnd: HWND,
    visible: bool,
    width_px: u32,
    height_px: u32,
    scale: f32,
) -> bool {
    let device_gen = gpu.borrow().generation();
    let (has_surface, surf_gen, cur_size, cur_scale) = match surface.as_ref() {
        Some(s) => (true, s.generation, (s.width_px, s.height_px), s.scale),
        None => (false, 0, (0, 0), 0.0),
    };
    let action = plan_lazy_surface_action(
        has_surface,
        visible,
        surf_gen,
        device_gen,
        cur_size,
        (width_px.max(1), height_px.max(1)),
        cur_scale,
        scale,
    );
    match action {
        LazySurfaceAction::None => false,
        LazySurfaceAction::Create | LazySurfaceAction::Recreate => {
            *surface = None;
            if let Ok(surf) = gpu
                .borrow()
                .create_window_surface(hwnd, width_px, height_px, scale)
            {
                *surface = Some(surf);
                true
            } else {
                false
            }
        }
        LazySurfaceAction::Resize => {
            if let Some(surf) = surface.as_mut() {
                let mut dev = gpu.borrow_mut();
                let _ = surf.resize(&mut dev, width_px, height_px, scale);
            }
            false
        }
    }
}

impl SharedGraphicsDevice {
    pub fn new() -> Result<Self, String> {
        Self::create_with_generation(1)
    }

    fn create_with_generation(generation: u64) -> Result<Self, String> {
        let d3d_device = create_d3d_device()?;
        let dxgi_device: IDXGIDevice = d3d_device
            .cast()
            .map_err(|e| format!("IDXGIDevice cast failed: {e}"))?;
        if let Ok(dxgi_device1) = d3d_device.cast::<IDXGIDevice1>() {
            unsafe {
                let _ = dxgi_device1.SetMaximumFrameLatency(1);
            }
        }
        let dxgi_device3: Option<IDXGIDevice3> = d3d_device.cast().ok();
        let dxgi_adapter: IDXGIAdapter =
            unsafe { dxgi_device.GetAdapter() }.map_err(|e| format!("GetAdapter failed: {e}"))?;
        let dxgi_factory: IDXGIFactory2 = unsafe { dxgi_adapter.GetParent() }
            .map_err(|e| format!("IDXGIFactory2 GetParent failed: {e}"))?;

        let d2d_factory: ID2D1Factory1 = unsafe {
            D2D1CreateFactory(
                windows::Win32::Graphics::Direct2D::D2D1_FACTORY_TYPE_SINGLE_THREADED,
                None,
            )
        }
        .map_err(|e| format!("D2D1CreateFactory failed: {e}"))?;
        let d2d_device = unsafe { d2d_factory.CreateDevice(&dxgi_device) }
            .map_err(|e| format!("D2D1 CreateDevice failed: {e}"))?;

        let dwrite: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
            .map_err(|e| format!("DWriteCreateFactory failed: {e}"))?;
        let font_family = resolve_ui_font_family(&dwrite);
        let tabular = unsafe { dwrite.CreateTypography() }
            .map_err(|e| format!("CreateTypography failed: {e}"))?;
        unsafe {
            tabular
                .AddFontFeature(DWRITE_FONT_FEATURE {
                    nameTag: DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES,
                    parameter: 1,
                })
                .map_err(|e| format!("AddFontFeature(tnum) failed: {e}"))?;
        }

        let dcomp_device: IDCompositionDevice =
            unsafe { DCompositionCreateDevice(&dxgi_device) }
                .map_err(|e| format!("DCompositionCreateDevice failed: {e}"))?;

        let stroke_props = D2D1_STROKE_STYLE_PROPERTIES1 {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            ..Default::default()
        };
        let round_stroke = unsafe { d2d_factory.CreateStrokeStyle(&stroke_props, None) }
            .map_err(|e| format!("CreateStrokeStyle failed: {e}"))?;

        let dashed_props = D2D1_STROKE_STYLE_PROPERTIES1 {
            startCap: D2D1_CAP_STYLE_ROUND,
            endCap: D2D1_CAP_STYLE_ROUND,
            lineJoin: D2D1_LINE_JOIN_ROUND,
            dashStyle: D2D1_DASH_STYLE_CUSTOM,
            ..Default::default()
        };
        let dashes = [4.0_f32, 4.0_f32];
        let dashed_stroke = unsafe { d2d_factory.CreateStrokeStyle(&dashed_props, Some(&dashes)) }
            .map_err(|e| format!("CreateStrokeStyle(dashed) failed: {e}"))?;
        let icon_cache = IconCache::build(&d2d_factory)?;

        Ok(Self {
            _d3d_device: d3d_device,
            dxgi_device,
            dxgi_device3,
            dxgi_factory,
            d2d_factory,
            d2d_device,
            dwrite,
            font_family,
            tabular,
            dcomp_device,
            round_stroke,
            dashed_stroke,
            icon_cache,
            generation,
        })
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn recreate(&mut self) -> Result<(), String> {
        let next_gen = self.generation.wrapping_add(1).max(1);
        *self = Self::create_with_generation(next_gen)?;
        Ok(())
    }

    pub fn create_window_surface(
        &self,
        hwnd: HWND,
        width_px: u32,
        height_px: u32,
        scale: f32,
    ) -> Result<WindowRenderSurface, String> {
        let w = width_px.max(1);
        let h = height_px.max(1);
        let safe_scale = if scale.is_finite() && scale > 0.25 {
            scale
        } else {
            1.0
        };

        let swap_desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: w,
            Height: h,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Stereo: FALSE,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_STRETCH,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
            AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
            Flags: 0,
        };

        let swap_chain = unsafe {
            self.dxgi_factory
                .CreateSwapChainForComposition(&self.dxgi_device, &swap_desc, None)
        }
        .map_err(|e| format!("CreateSwapChainForComposition failed: {e}"))?;

        let d2d_ctx = unsafe {
            self.d2d_device
                .CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)
        }
        .map_err(|e| format!("D2D1 CreateDeviceContext failed: {e}"))?;

        let target_bitmap = bind_swapchain_target(&d2d_ctx, &swap_chain, safe_scale)?;

        let dcomp_target = unsafe { self.dcomp_device.CreateTargetForHwnd(hwnd, true) }
            .map_err(|e| format!("CreateTargetForHwnd failed: {e}"))?;
        let dcomp_visual = unsafe { self.dcomp_device.CreateVisual() }
            .map_err(|e| format!("CreateVisual failed: {e}"))?;
        unsafe {
            dcomp_visual
                .SetContent(&swap_chain)
                .map_err(|e| format!("Visual SetContent failed: {e}"))?;
            dcomp_target
                .SetRoot(&dcomp_visual)
                .map_err(|e| format!("Target SetRoot failed: {e}"))?;
            self.dcomp_device
                .Commit()
                .map_err(|e| format!("DComp Commit failed: {e}"))?;
        }

        let solid_brush = unsafe {
            d2d_ctx.CreateSolidColorBrush(
                &D2D1_COLOR_F {
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                },
                None,
            )
        }
        .map_err(|e| format!("CreateSolidColorBrush failed: {e}"))?;

        Ok(WindowRenderSurface {
            hwnd,
            width_px: w,
            height_px: h,
            scale: safe_scale,
            swap_chain,
            d2d_ctx,
            target_bitmap: Some(target_bitmap),
            _dcomp_target: dcomp_target,
            _dcomp_visual: dcomp_visual,
            solid_brush,
            generation: self.generation,
        })
    }

    pub fn build_text_format(
        &self,
        weight: DWRITE_FONT_WEIGHT,
        size: f32,
        alignment: DWRITE_TEXT_ALIGNMENT,
    ) -> Result<IDWriteTextFormat, String> {
        let locale = HSTRING::from("en-US");
        let format = unsafe {
            self.dwrite.CreateTextFormat(
                &self.font_family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                &locale,
            )
        }
        .map_err(|e| format!("CreateTextFormat failed: {e}"))?;

        unsafe {
            let _ = format.SetTextAlignment(alignment);
            let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            if let Ok(ellipsis) = self.dwrite.CreateEllipsisTrimmingSign(&format) {
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    delimiter: 0,
                    delimiterCount: 0,
                };
                let _ = format.SetTrimming(&trimming, &ellipsis);
            }
        }
        Ok(format)
    }

    /// Commits all pending DirectComposition visual updates across all HWNDs in one batch.
    pub fn commit(&self) -> Result<(), windows::core::Error> {
        unsafe { self.dcomp_device.Commit() }
    }

    /// Trims transient DXGI staging buffers once all windows are settled idle.
    pub fn trim(&self) {
        if let Some(ref dev3) = self.dxgi_device3 {
            unsafe {
                dev3.Trim();
            }
        }
    }
}

impl WindowRenderSurface {
    pub fn resize(
        &mut self,
        shared: &mut SharedGraphicsDevice,
        width_px: u32,
        height_px: u32,
        scale: f32,
    ) -> Result<(), String> {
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
            && self.target_bitmap.is_some()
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
        self.target_bitmap = None;
        let res = unsafe {
            self.swap_chain
                .ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))
        };
        if let Err(err) = res {
            if is_device_lost(err.code()) {
                shared.recreate()?;
            }
            *self = shared.create_window_surface(self.hwnd, w, h, safe_scale)?;
            return Ok(());
        }

        self.target_bitmap = Some(bind_swapchain_target(
            &self.d2d_ctx,
            &self.swap_chain,
            safe_scale,
        )?);
        let _ = shared.commit();
        Ok(())
    }
}

pub fn is_device_lost(code: windows::core::HRESULT) -> bool {
    code == DXGI_ERROR_DEVICE_REMOVED
        || code == DXGI_ERROR_DEVICE_RESET
        || code == D2DERR_RECREATE_TARGET
}

fn create_d3d_device() -> Result<ID3D11Device, String> {
    let levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
    let mut device: Option<ID3D11Device> = None;

    let hw = unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
    };
    if hw.is_ok() {
        if let Some(dev) = device {
            return Ok(dev);
        }
    }

    let mut warp_dev: Option<ID3D11Device> = None;
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut warp_dev),
            None,
            None,
        )
    }
    .map_err(|e| format!("D3D11CreateDevice(WARP fallback) failed: {e}"))?;

    warp_dev.ok_or_else(|| String::from("D3D11CreateDevice returned null device"))
}

fn bind_swapchain_target(
    d2d_ctx: &ID2D1DeviceContext,
    swap_chain: &IDXGISwapChain1,
    scale: f32,
) -> Result<ID2D1Bitmap1, String> {
    let back_buffer: IDXGISurface = unsafe { swap_chain.GetBuffer(0) }
        .map_err(|e| format!("SwapChain GetBuffer(0) failed: {e}"))?;
    let dpi = 96.0 * scale;
    let props = D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: dpi,
        dpiY: dpi,
        bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
        colorContext: ManuallyDrop::new(None),
    };
    let bitmap = unsafe { d2d_ctx.CreateBitmapFromDxgiSurface(&back_buffer, Some(&props)) }
        .map_err(|e| format!("CreateBitmapFromDxgiSurface failed: {e}"))?;
    let _ = ManuallyDrop::into_inner(props.colorContext);

    unsafe {
        d2d_ctx.SetTarget(&bitmap);
        d2d_ctx.SetDpi(dpi, dpi);
        d2d_ctx.SetUnitMode(D2D1_UNIT_MODE_DIPS);
        d2d_ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    }
    Ok(bitmap)
}

fn resolve_ui_font_family(dwrite: &IDWriteFactory) -> HSTRING {
    const CANDIDATES: &[&str] = &[
        "Plus Jakarta Sans",
        "Inter",
        "Segoe UI Variable Text",
        "Segoe UI Variable",
    ];
    let mut collection = None;
    if unsafe { dwrite.GetSystemFontCollection(&mut collection, false) }.is_ok() {
        if let Some(col) = collection {
            for name in CANDIDATES {
                let candidate = HSTRING::from(*name);
                let mut idx = 0u32;
                let mut exists = FALSE;
                if unsafe { col.FindFamilyName(PCWSTR(candidate.as_ptr()), &mut idx, &mut exists) }
                    .is_ok()
                    && exists.as_bool()
                {
                    return candidate;
                }
            }
        }
    }
    HSTRING::from("Segoe UI")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::size_of;
    use windows::core::w;
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
    use windows::Win32::Graphics::Dxgi::DXGI_PRESENT;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassExW, WNDCLASSEXW,
        WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_POPUP,
    };

    unsafe extern "system" fn test_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }

    #[test]
    fn window_render_surface_resize_preserves_valid_d2d_target_and_presents() {
        let mut gpu = SharedGraphicsDevice::new().expect("SharedGraphicsDevice::new");
        let hinstance = unsafe { GetModuleHandleW(None) }.expect("GetModuleHandleW");
        let class_name = w!("LimzShellGpuResizeTestWnd");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(test_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        unsafe {
            let _ = RegisterClassExW(&wc);
        }
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW,
                class_name,
                w!("GPU Resize Test"),
                WS_POPUP,
                0,
                0,
                320,
                160,
                None,
                None,
                hinstance,
                None,
            )
        }
        .expect("CreateWindowExW");

        let mut surface = gpu
            .create_window_surface(hwnd, 320, 160, 1.0)
            .expect("create_window_surface");

        // Resize to same dimensions (Top <-> Bottom flip) and to new dimensions/DPI.
        surface
            .resize(&mut gpu, 320, 160, 1.0)
            .expect("same-size resize must succeed without DXGI_ERROR_INVALID_CALL");
        surface
            .resize(&mut gpu, 400, 200, 1.25)
            .expect("new-size DPI resize must release backbuffer before ResizeBuffers");

        // Rendering + Present after resize MUST succeed (d2d_ctx target must be valid).
        unsafe {
            surface.d2d_ctx.BeginDraw();
            surface.d2d_ctx.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
            surface
                .d2d_ctx
                .EndDraw(None, None)
                .expect("EndDraw after resize must succeed");
            let hr = surface.swap_chain.Present(0, DXGI_PRESENT(0));
            assert!(hr.is_ok(), "Present after resize failed: {hr:?}");
            let _ = DestroyWindow(hwnd);
        }
    }

    #[test]
    fn lazy_surface_action_stays_noop_while_hidden_and_creates_on_first_show() {
        // Hidden at cold-boot (None) -> never allocate.
        assert_eq!(
            plan_lazy_surface_action(false, false, 0, 1, (0, 0), (600, 500), 1.0, 1.0),
            LazySurfaceAction::None
        );
        // Hidden even if DPI or display changes -> still no-op.
        assert_eq!(
            plan_lazy_surface_action(false, false, 0, 2, (0, 0), (750, 625), 1.0, 1.25),
            LazySurfaceAction::None
        );
        // First open (visible, None) -> allocate on-demand.
        assert_eq!(
            plan_lazy_surface_action(false, true, 0, 1, (0, 0), (600, 500), 1.0, 1.0),
            LazySurfaceAction::Create
        );
        // Visible + matching surface -> no-op.
        assert_eq!(
            plan_lazy_surface_action(true, true, 1, 1, (600, 500), (600, 500), 1.0, 1.0),
            LazySurfaceAction::None
        );
        // Visible + GPU generation changed (device lost / recreate) -> recreate.
        assert_eq!(
            plan_lazy_surface_action(true, true, 1, 2, (600, 500), (600, 500), 1.0, 1.0),
            LazySurfaceAction::Recreate
        );
        // Visible + DPI or canvas size changed -> resize.
        assert_eq!(
            plan_lazy_surface_action(true, true, 1, 1, (600, 500), (750, 625), 1.0, 1.25),
            LazySurfaceAction::Resize
        );
        // Hidden with existing surface -> no-op on display/DPI change until reopened.
        assert_eq!(
            plan_lazy_surface_action(true, false, 1, 2, (600, 500), (750, 625), 1.0, 1.25),
            LazySurfaceAction::None
        );
    }
}
