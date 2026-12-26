use std::fs::OpenOptions;
use std::io::Write as _;
use std::mem::size_of;
use std::path::Path;
use std::slice;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;
use windows::core::{Interface, PCWSTR, PWSTR, VARIANT};
use windows::Win32::Foundation::{GENERIC_READ, HGLOBAL, HWND, S_FALSE, S_OK};
use windows::Win32::Graphics::Gdi::{
    GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng,
    GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGR, GUID_WICPixelFormat32bppBGRA,
    GUID_WICPixelFormat32bppPBGRA, GUID_WICPixelFormat32bppRGBA, IWICBitmapFrameEncode,
    IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
    WICRect,
};
use windows::Win32::System::Com::StructuredStorage::{
    CreateStreamOnHGlobal, GetHGlobalFromStream, IPropertyBag2, PROPBAG2,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, IStream, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED, STREAM_SEEK_SET,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::UI::WindowsAndMessaging::HICON;

use crate::models::DropzoneImageFormat;

/// Converts a Rust string to a null-terminated UTF-16 buffer for Win32 `PCWSTR` APIs.
pub fn to_wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Encodes raw PNG bytes into a `data:image/png;base64,...` URI on demand.
pub fn png_bytes_to_data_uri(bytes: &[u8]) -> String {
    format!("data:image/png;base64,{}", BASE64_STANDARD.encode(bytes))
}

/// Computes aspect-preserving preview dimensions clamped inside `max_w x max_h`.
pub fn compute_preview_dimensions(
    src_w: u32,
    src_h: u32,
    max_w: u32,
    max_h: u32,
) -> Option<(u32, u32)> {
    if src_w == 0 || src_h == 0 || max_w == 0 || max_h == 0 {
        return None;
    }
    if src_w <= max_w && src_h <= max_h {
        return Some((src_w, src_h));
    }
    let scale = (max_w as f64 / src_w as f64).min(max_h as f64 / src_h as f64);
    let target_w = ((src_w as f64 * scale).round() as u32).max(1);
    let target_h = ((src_h as f64 * scale).round() as u32).max(1);
    Some((target_w, target_h))
}

/// Computes aspect-preserving thumbnail dimensions clamped inside `max_dim x max_dim`.
pub fn compute_thumbnail_dimensions(src_w: u32, src_h: u32, max_dim: u32) -> (u32, u32) {
    compute_preview_dimensions(src_w, src_h, max_dim, max_dim).unwrap_or((1, 1))
}

/// Computes aspect-preserving downscale dimensions when `max_edge` is set; never upscales smaller images.
pub fn compute_downscale_dimensions(
    src_w: u32,
    src_h: u32,
    max_edge: Option<u32>,
) -> Option<(u32, u32)> {
    if src_w == 0 || src_h == 0 {
        return None;
    }
    match max_edge {
        Some(limit) if limit > 0 => compute_preview_dimensions(src_w, src_h, limit, limit),
        Some(_) => None,
        None => Some((src_w, src_h)),
    }
}

struct WicComGuard(bool);

impl Drop for WicComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

fn enter_wic_com_mta() -> WicComGuard {
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    WicComGuard(hr == S_OK || hr == S_FALSE)
}

unsafe fn read_stream_bytes_with_limit(stream: &IStream, max_bytes: usize) -> Option<Vec<u8>> {
    let hglobal = GetHGlobalFromStream(stream).ok()?;
    let byte_len = GlobalSize(hglobal);
    if byte_len == 0 || byte_len > max_bytes {
        return None;
    }
    let ptr = GlobalLock(hglobal) as *const u8;
    if ptr.is_null() {
        return None;
    }
    let bytes = slice::from_raw_parts(ptr, byte_len).to_vec();
    let _ = GlobalUnlock(hglobal);
    if bytes.len() < size_of::<u64>() {
        return None;
    }
    Some(bytes)
}

unsafe fn read_stream_bytes(stream: &IStream) -> Option<Vec<u8>> {
    read_stream_bytes_with_limit(stream, 4 * 1024 * 1024)
}

fn ensure_com_mta() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

pub fn create_wic_factory() -> Option<IWICImagingFactory> {
    ensure_com_mta();
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok() }
}

unsafe fn decode_bytes_to_wic_source(
    factory: &IWICImagingFactory,
    image_bytes: &[u8],
) -> Option<IWICBitmapSource> {
    if image_bytes.is_empty() {
        return None;
    }
    let byte_len = u32::try_from(image_bytes.len()).ok()?;
    let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true).ok()?;
    let mut written = 0u32;
    stream
        .Write(
            image_bytes.as_ptr() as *const _,
            byte_len,
            Some(&mut written),
        )
        .ok()
        .ok()?;
    if written as usize != image_bytes.len() {
        return None;
    }
    stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
    let decoder = factory
        .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)
        .ok()?;
    let frame = decoder.GetFrame(0).ok()?;
    frame.cast().ok()
}

/// Scales and converts any `IWICBitmapSource` to 32bpp BGRA compressed PNG bytes (`Vec<u8>`).
pub fn encode_wic_source_to_png_bytes(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    max_dim: u32,
) -> Option<Vec<u8>> {
    if max_dim == 0 {
        return None;
    }
    unsafe {
        let mut src_w = 0u32;
        let mut src_h = 0u32;
        source.GetSize(&mut src_w, &mut src_h).ok()?;
        let (target_w, target_h) = compute_thumbnail_dimensions(src_w, src_h, max_dim);

        let scaled_source: IWICBitmapSource = if target_w != src_w || target_h != src_h {
            let scaler = factory.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(source, target_w, target_h, WICBitmapInterpolationModeFant)
                .ok()?;
            scaler.cast().ok()?
        } else {
            source.clone()
        };

        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &scaled_source,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;

        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true).ok()?;
        let encoder = factory
            .CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())
            .ok()?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache).ok()?;

        let mut frame_opt: Option<IWICBitmapFrameEncode> = None;
        encoder
            .CreateNewFrame(&mut frame_opt, std::ptr::null_mut())
            .ok()?;
        let frame = frame_opt?;
        frame.Initialize(None).ok()?;
        frame.SetSize(target_w, target_h).ok()?;

        let converted_source: IWICBitmapSource = converter.cast().ok()?;
        frame
            .WriteSource(&converted_source, std::ptr::null())
            .ok()?;
        frame.Commit().ok()?;
        encoder.Commit().ok()?;

        read_stream_bytes(&stream)
    }
}

/// Scales/converts any `IWICBitmapSource` to 32bpp BGRA PNG and returns a `data:image/png;base64,...` URI.
pub fn encode_wic_source_to_png_data_uri(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    max_dim: u32,
) -> Option<String> {
    let bytes = encode_wic_source_to_png_bytes(factory, source, max_dim)?;
    Some(png_bytes_to_data_uri(&bytes))
}

/// Crops, downscales, and encodes a top-down 32bpp BGR/BGRA pixel buffer into a compact JPEG data URI.
#[allow(clippy::too_many_arguments)]
pub fn encode_bgra_slice_to_jpeg_data_uri(
    bgra: &[u8],
    src_w: u32,
    src_h: u32,
    src_stride: u32,
    crop: (u32, u32, u32, u32),
    max_w: u32,
    max_h: u32,
    quality: f32,
) -> Option<String> {
    let (crop_x, crop_y, crop_w, crop_h) = crop;
    if src_w == 0 || src_h == 0 || crop_w == 0 || crop_h == 0 {
        return None;
    }
    if crop_x.saturating_add(crop_w) > src_w || crop_y.saturating_add(crop_h) > src_h {
        return None;
    }
    let min_bytes = (src_stride as usize).checked_mul(src_h as usize)?;
    if bgra.len() < min_bytes {
        return None;
    }
    let (target_w, target_h) = compute_preview_dimensions(crop_w, crop_h, max_w, max_h)?;
    let factory = create_wic_factory()?;

    unsafe {
        let bitmap = factory
            .CreateBitmapFromMemory(src_w, src_h, &GUID_WICPixelFormat32bppBGR, src_stride, bgra)
            .ok()?;

        let cropped_source: IWICBitmapSource =
            if crop_x != 0 || crop_y != 0 || crop_w != src_w || crop_h != src_h {
                let clipper = factory.CreateBitmapClipper().ok()?;
                let wic_rect = WICRect {
                    X: crop_x as i32,
                    Y: crop_y as i32,
                    Width: crop_w as i32,
                    Height: crop_h as i32,
                };
                clipper.Initialize(&bitmap, &wic_rect).ok()?;
                clipper.cast().ok()?
            } else {
                bitmap.cast().ok()?
            };

        let scaled_source: IWICBitmapSource = if target_w != crop_w || target_h != crop_h {
            let scaler = factory.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(
                    &cropped_source,
                    target_w,
                    target_h,
                    WICBitmapInterpolationModeFant,
                )
                .ok()?;
            scaler.cast().ok()?
        } else {
            cropped_source
        };

        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &scaled_source,
                &GUID_WICPixelFormat24bppBGR,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;

        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true).ok()?;
        let encoder = factory
            .CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())
            .ok()?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache).ok()?;

        let mut frame_opt: Option<IWICBitmapFrameEncode> = None;
        let mut prop_bag_opt: Option<IPropertyBag2> = None;
        encoder
            .CreateNewFrame(&mut frame_opt, &mut prop_bag_opt)
            .ok()?;
        let frame = frame_opt?;

        if let Some(ref bag) = prop_bag_opt {
            let mut prop_name = to_wide_null("ImageQuality");
            let prop_bag = PROPBAG2 {
                pstrName: PWSTR(prop_name.as_mut_ptr()),
                ..Default::default()
            };
            let prop_val = VARIANT::from(quality.clamp(0.1, 1.0));
            let _ = bag.Write(1, &prop_bag, &prop_val);
        }

        frame.Initialize(prop_bag_opt.as_ref()).ok()?;
        frame.SetSize(target_w, target_h).ok()?;
        let mut pixel_fmt = GUID_WICPixelFormat24bppBGR;
        let _ = frame.SetPixelFormat(&mut pixel_fmt);

        let converted_source: IWICBitmapSource = converter.cast().ok()?;
        frame
            .WriteSource(&converted_source, std::ptr::null())
            .ok()?;
        frame.Commit().ok()?;
        encoder.Commit().ok()?;

        let bytes = read_stream_bytes(&stream)?;
        Some(format!(
            "data:image/jpeg;base64,{}",
            BASE64_STANDARD.encode(&bytes)
        ))
    }
}

/// Crops and downscales a top-down 32bpp BGR/BGRA pixel buffer into 32bpp PBGRA bytes for Direct2D.
#[allow(clippy::too_many_arguments)]
pub fn downscale_bgra_slice_to_pbgra(
    bgra: &[u8],
    src_w: u32,
    src_h: u32,
    src_stride: u32,
    crop: (u32, u32, u32, u32),
    max_w: u32,
    max_h: u32,
) -> Option<(u32, u32, Vec<u8>)> {
    let (crop_x, crop_y, crop_w, crop_h) = crop;
    if src_w == 0 || src_h == 0 || crop_w == 0 || crop_h == 0 {
        return None;
    }
    if crop_x.saturating_add(crop_w) > src_w || crop_y.saturating_add(crop_h) > src_h {
        return None;
    }
    let min_bytes = (src_stride as usize).checked_mul(src_h as usize)?;
    if bgra.len() < min_bytes {
        return None;
    }
    let (target_w, target_h) = compute_preview_dimensions(crop_w, crop_h, max_w, max_h)?;
    let factory = create_wic_factory()?;

    unsafe {
        let bitmap = factory
            .CreateBitmapFromMemory(src_w, src_h, &GUID_WICPixelFormat32bppBGR, src_stride, bgra)
            .ok()?;

        let cropped_source: IWICBitmapSource =
            if crop_x != 0 || crop_y != 0 || crop_w != src_w || crop_h != src_h {
                let clipper = factory.CreateBitmapClipper().ok()?;
                let wic_rect = WICRect {
                    X: crop_x as i32,
                    Y: crop_y as i32,
                    Width: crop_w as i32,
                    Height: crop_h as i32,
                };
                clipper.Initialize(&bitmap, &wic_rect).ok()?;
                clipper.cast().ok()?
            } else {
                bitmap.cast().ok()?
            };

        let scaled_source: IWICBitmapSource = if target_w != crop_w || target_h != crop_h {
            let scaler = factory.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(
                    &cropped_source,
                    target_w,
                    target_h,
                    WICBitmapInterpolationModeFant,
                )
                .ok()?;
            scaler.cast().ok()?
        } else {
            cropped_source
        };

        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &scaled_source,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;

        let dst_stride = target_w.checked_mul(4)?;
        let dst_len = (dst_stride as usize).checked_mul(target_h as usize)?;
        if dst_len == 0 || dst_len > 8 * 1024 * 1024 {
            return None;
        }
        let mut pbgra = vec![0u8; dst_len];
        converter
            .CopyPixels(std::ptr::null(), dst_stride, &mut pbgra)
            .ok()?;
        Some((target_w, target_h, pbgra))
    }
}

/// Decodes a local image file and produces a compact PNG thumbnail data URI (`<= max_dim`).
pub fn image_file_thumbnail_base64(path: &str, max_dim: u32) -> Option<String> {
    let factory = create_wic_factory()?;
    let wide = to_wide_null(path);
    unsafe {
        let decoder = factory
            .CreateDecoderFromFilename(
                PCWSTR(wide.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let source: IWICBitmapSource = frame.cast().ok()?;
        encode_wic_source_to_png_data_uri(&factory, &source, max_dim)
    }
}

/// Wraps a Win32 `CF_DIB` payload with a 14-byte `BITMAPFILEHEADER` so WIC can decode it as BMP.
pub fn build_bmp_from_dib(dib_bytes: &[u8]) -> Option<Vec<u8>> {
    if dib_bytes.len() < 40 {
        return None;
    }
    let bi_size = u32::from_le_bytes(dib_bytes.get(0..4)?.try_into().ok()?);
    if bi_size < 40 || bi_size as usize > dib_bytes.len() {
        return None;
    }
    let bi_bit_count = u16::from_le_bytes(dib_bytes.get(14..16)?.try_into().ok()?);
    let bi_compression = u32::from_le_bytes(dib_bytes.get(16..20)?.try_into().ok()?);
    let bi_clr_used = u32::from_le_bytes(dib_bytes.get(32..36)?.try_into().ok()?);

    let color_table_bytes = if bi_size == 40 && bi_compression == 3 {
        12u32
    } else if bi_size == 40 && bi_compression == 6 {
        16u32
    } else if bi_bit_count <= 8 {
        let entries = if bi_clr_used > 0 {
            bi_clr_used.min(256)
        } else {
            1u32.checked_shl(bi_bit_count as u32)?
        };
        entries.checked_mul(4)?
    } else if bi_clr_used > 0 {
        bi_clr_used.min(256).checked_mul(4)?
    } else {
        0
    };

    let bf_off_bits = 14u32.checked_add(bi_size)?.checked_add(color_table_bytes)?;
    let total_size = 14u32.checked_add(u32::try_from(dib_bytes.len()).ok()?)?;
    if bf_off_bits > total_size {
        return None;
    }

    let mut bmp = Vec::with_capacity(total_size as usize);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&total_size.to_le_bytes());
    bmp.extend_from_slice(&0u16.to_le_bytes());
    bmp.extend_from_slice(&0u16.to_le_bytes());
    bmp.extend_from_slice(&bf_off_bits.to_le_bytes());
    bmp.extend_from_slice(dib_bytes);
    Some(bmp)
}

/// Decodes an encoded image buffer via WIC and returns compact compressed PNG bytes (`<= max_dim`).
pub fn image_bytes_to_png_bytes(image_bytes: &[u8], max_dim: u32) -> Option<Vec<u8>> {
    if image_bytes.is_empty() || max_dim == 0 {
        return None;
    }
    let factory = create_wic_factory()?;
    unsafe {
        let source = decode_bytes_to_wic_source(&factory, image_bytes)?;
        encode_wic_source_to_png_bytes(&factory, &source, max_dim)
    }
}

/// Decodes an encoded image buffer via WIC into `(width, height, rgba_bytes)` clamped inside `max_dim`.
pub fn image_bytes_to_rgba(image_bytes: &[u8], max_dim: u32) -> Option<(u32, u32, Vec<u8>)> {
    if image_bytes.is_empty() || max_dim == 0 {
        return None;
    }
    let factory = create_wic_factory()?;
    unsafe {
        let source = decode_bytes_to_wic_source(&factory, image_bytes)?;
        let mut src_w = 0u32;
        let mut src_h = 0u32;
        source.GetSize(&mut src_w, &mut src_h).ok()?;
        let (target_w, target_h) = compute_thumbnail_dimensions(src_w, src_h, max_dim);

        let scaled_source: IWICBitmapSource = if target_w != src_w || target_h != src_h {
            let scaler = factory.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(&source, target_w, target_h, WICBitmapInterpolationModeFant)
                .ok()?;
            scaler.cast().ok()?
        } else {
            source
        };

        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &scaled_source,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;

        let stride = target_w.checked_mul(4)?;
        let byte_len = (stride as usize).checked_mul(target_h as usize)?;
        if byte_len == 0 || byte_len > 16 * 1024 * 1024 {
            return None;
        }
        let mut rgba = vec![0u8; byte_len];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut rgba)
            .ok()?;
        Some((target_w, target_h, rgba))
    }
}

/// Decodes an encoded image byte buffer via WIC and returns a compact PNG thumbnail data URI (`<= max_dim`).
pub fn image_bytes_to_thumbnail_data_uri(image_bytes: &[u8], max_dim: u32) -> Option<String> {
    let bytes = image_bytes_to_png_bytes(image_bytes, max_dim)?;
    Some(png_bytes_to_data_uri(&bytes))
}

/// Decodes a `CF_DIB` buffer via WIC and produces a compact PNG thumbnail data URI (`<= max_dim`).
pub fn dib_bytes_to_thumbnail_data_uri(dib_bytes: &[u8], max_dim: u32) -> Option<String> {
    let bmp = build_bmp_from_dib(dib_bytes)?;
    image_bytes_to_thumbnail_data_uri(&bmp, max_dim)
}

/// Converts a Win32 `HICON` into raw compressed PNG bytes via WIC. Does not destroy `hicon`.
pub fn hicon_to_png_bytes(hicon: HICON, max_dim: u32) -> Option<Vec<u8>> {
    if hicon.is_invalid() {
        return None;
    }
    let factory = create_wic_factory()?;
    unsafe {
        let bitmap = factory.CreateBitmapFromHICON(hicon).ok()?;
        let source: IWICBitmapSource = bitmap.cast().ok()?;
        encode_wic_source_to_png_bytes(&factory, &source, max_dim)
    }
}

/// Converts a Win32 `HICON` into a PNG data URI via WIC. Does not destroy `hicon`.
pub fn hicon_to_png_data_uri(hicon: HICON, max_dim: u32) -> Option<String> {
    let bytes = hicon_to_png_bytes(hicon, max_dim)?;
    Some(png_bytes_to_data_uri(&bytes))
}

struct ScreenDcGuard(HDC);

impl Drop for ScreenDcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = ReleaseDC(HWND::default(), self.0);
            }
        }
    }
}

pub fn detect_bgra_pixel_format(bgra: &[u8]) -> windows::core::GUID {
    let mut any_alpha = false;
    let mut straight_alpha = false;
    for px in bgra.as_chunks::<4>().0 {
        let a = px[3];
        if a != 0 {
            any_alpha = true;
            if a < 255 && (px[0] > a || px[1] > a || px[2] > a) {
                straight_alpha = true;
                break;
            }
        }
    }
    if !any_alpha {
        GUID_WICPixelFormat32bppBGR
    } else if straight_alpha {
        GUID_WICPixelFormat32bppBGRA
    } else {
        GUID_WICPixelFormat32bppPBGRA
    }
}

/// Converts a Win32 `HBITMAP` into raw compressed PNG bytes. Reuses `factory` when provided; does not delete `hbitmap`.
pub fn hbitmap_to_png_bytes_with_factory(
    factory: Option<&IWICImagingFactory>,
    hbitmap: HBITMAP,
    max_dim: u32,
) -> Option<Vec<u8>> {
    if hbitmap.is_invalid() {
        return None;
    }

    let mut bm = BITMAP::default();
    let got_obj = unsafe {
        GetObjectW(
            HGDIOBJ(hbitmap.0),
            size_of::<BITMAP>() as i32,
            Some(&mut bm as *mut BITMAP as *mut _),
        )
    };
    if got_obj == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
        return None;
    }

    let width = bm.bmWidth as u32;
    let height = bm.bmHeight as u32;
    let stride = width.checked_mul(4)?;
    let byte_len = (stride as usize).checked_mul(height as usize)?;
    if byte_len == 0 || byte_len > 16 * 1024 * 1024 {
        return None;
    }

    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32), // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bgra = vec![0u8; byte_len];
    let hdc = unsafe { GetDC(HWND::default()) };
    if hdc.is_invalid() {
        return None;
    }
    let _dc_guard = ScreenDcGuard(hdc);

    let scan_lines = unsafe {
        GetDIBits(
            hdc,
            hbitmap,
            0,
            height,
            Some(bgra.as_mut_ptr().cast()),
            &mut bmi,
            DIB_RGB_COLORS,
        )
    };
    if scan_lines <= 0 {
        return None;
    }

    let pixel_format = detect_bgra_pixel_format(&bgra);
    let owned_factory;
    let wic_factory = match factory {
        Some(f) => f,
        None => {
            owned_factory = create_wic_factory()?;
            &owned_factory
        }
    };
    unsafe {
        let bitmap = wic_factory
            .CreateBitmapFromMemory(width, height, &pixel_format, stride, &bgra)
            .ok()?;
        let source: IWICBitmapSource = bitmap.cast().ok()?;
        encode_wic_source_to_png_bytes(wic_factory, &source, max_dim)
    }
}

/// Converts a Win32 `HBITMAP` into a PNG data URI. Reuses `factory` when provided; does not delete `hbitmap`.
pub fn hbitmap_to_png_data_uri_with_factory(
    factory: Option<&IWICImagingFactory>,
    hbitmap: HBITMAP,
    max_dim: u32,
) -> Option<String> {
    let bytes = hbitmap_to_png_bytes_with_factory(factory, hbitmap, max_dim)?;
    Some(png_bytes_to_data_uri(&bytes))
}

/// Converts a Win32 `HBITMAP` into a PNG data URI. Does not delete `hbitmap`.
pub fn hbitmap_to_png_data_uri(hbitmap: HBITMAP, max_dim: u32) -> Option<String> {
    hbitmap_to_png_data_uri_with_factory(None, hbitmap, max_dim)
}

const MAX_ENCODED_IMAGE_OUTPUT_BYTES: usize = 100 * 1024 * 1024;

/// Decodes a local image via WIC, optionally downscales proportionally, encodes to PNG or JPEG,
/// and writes atomically to `dst_path` using `create_new(true)` (never overwrites existing files).
pub fn convert_and_resize_image_file(
    src_path: &Path,
    dst_path: &Path,
    format: DropzoneImageFormat,
    max_edge: Option<u32>,
    jpeg_quality: f32,
) -> Result<u64, String> {
    let src_str = src_path
        .to_str()
        .ok_or_else(|| String::from("Source image path is not valid UTF-8"))?;
    let _com_guard = enter_wic_com_mta();
    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| format!("Failed to initialize WIC imaging factory: {e}"))?;

    let wide_src = to_wide_null(src_str);
    let encoded_bytes = unsafe {
        let decoder = factory
            .CreateDecoderFromFilename(
                PCWSTR(wide_src.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .map_err(|e| format!("Failed to decode image '{}': {e}", src_path.display()))?;
        let src_frame = decoder
            .GetFrame(0)
            .map_err(|e| format!("Failed to read image frame: {e}"))?;
        let source: IWICBitmapSource = src_frame
            .cast()
            .map_err(|e| format!("Failed to cast WIC source: {e}"))?;

        let mut src_w = 0u32;
        let mut src_h = 0u32;
        source
            .GetSize(&mut src_w, &mut src_h)
            .map_err(|e| format!("Failed to query image dimensions: {e}"))?;
        let (target_w, target_h) = compute_downscale_dimensions(src_w, src_h, max_edge)
            .ok_or_else(|| String::from("Image has invalid dimensions"))?;

        let scaled_source: IWICBitmapSource = if target_w != src_w || target_h != src_h {
            let scaler = factory
                .CreateBitmapScaler()
                .map_err(|e| format!("Failed to create WIC scaler: {e}"))?;
            scaler
                .Initialize(&source, target_w, target_h, WICBitmapInterpolationModeFant)
                .map_err(|e| format!("Failed to initialize WIC scaler: {e}"))?;
            scaler
                .cast()
                .map_err(|e| format!("Failed to cast scaled source: {e}"))?
        } else {
            source
        };

        let (container_guid, target_pixel_fmt) = match format {
            DropzoneImageFormat::Png => (GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA),
            DropzoneImageFormat::Jpeg => (GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR),
        };

        let converter = factory
            .CreateFormatConverter()
            .map_err(|e| format!("Failed to create WIC format converter: {e}"))?;
        converter
            .Initialize(
                &scaled_source,
                &target_pixel_fmt,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .map_err(|e| format!("Failed to convert image pixel format: {e}"))?;

        let stream = CreateStreamOnHGlobal(HGLOBAL::default(), true)
            .map_err(|e| format!("Failed to allocate WIC output stream: {e}"))?;
        let encoder = factory
            .CreateEncoder(&container_guid, std::ptr::null())
            .map_err(|e| format!("Failed to create WIC encoder: {e}"))?;
        encoder
            .Initialize(&stream, WICBitmapEncoderNoCache)
            .map_err(|e| format!("Failed to initialize WIC encoder: {e}"))?;

        let mut frame_opt: Option<IWICBitmapFrameEncode> = None;
        let mut prop_bag_opt: Option<IPropertyBag2> = None;
        encoder
            .CreateNewFrame(&mut frame_opt, &mut prop_bag_opt)
            .map_err(|e| format!("Failed to create WIC encoder frame: {e}"))?;
        let frame = frame_opt.ok_or_else(|| String::from("WIC encoder returned empty frame"))?;

        if format == DropzoneImageFormat::Jpeg {
            if let Some(ref bag) = prop_bag_opt {
                let mut prop_name = to_wide_null("ImageQuality");
                let prop_bag = PROPBAG2 {
                    pstrName: PWSTR(prop_name.as_mut_ptr()),
                    ..Default::default()
                };
                let prop_val = VARIANT::from(jpeg_quality.clamp(0.1, 1.0));
                let _ = bag.Write(1, &prop_bag, &prop_val);
            }
        }

        frame
            .Initialize(prop_bag_opt.as_ref())
            .map_err(|e| format!("Failed to initialize WIC output frame: {e}"))?;
        frame
            .SetSize(target_w, target_h)
            .map_err(|e| format!("Failed to set WIC output size: {e}"))?;
        let mut fmt_mut = target_pixel_fmt;
        let _ = frame.SetPixelFormat(&mut fmt_mut);

        let converted_source: IWICBitmapSource = converter
            .cast()
            .map_err(|e| format!("Failed to cast converted WIC source: {e}"))?;
        frame
            .WriteSource(&converted_source, std::ptr::null())
            .map_err(|e| format!("Failed to write pixels to WIC encoder: {e}"))?;
        frame
            .Commit()
            .map_err(|e| format!("Failed to commit WIC frame: {e}"))?;
        encoder
            .Commit()
            .map_err(|e| format!("Failed to commit WIC encoder: {e}"))?;

        read_stream_bytes_with_limit(&stream, MAX_ENCODED_IMAGE_OUTPUT_BYTES).ok_or_else(|| {
            String::from("Encoded image exceeded size limit or produced empty output")
        })?
    };

    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dst_path)
        .map_err(|e| format!("Failed to create output file '{}': {e}", dst_path.display()))?;
    if let Err(err) = file.write_all(&encoded_bytes) {
        drop(file);
        let _ = std::fs::remove_file(dst_path);
        return Err(format!("Failed to write output image: {err}"));
    }
    Ok(encoded_bytes.len() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_bmp_320x240() -> Vec<u8> {
        let width = 320i32;
        let height = 240i32;
        let row_bytes = (width as usize) * 3;
        let mut dib = vec![0u8; 40 + row_bytes * (height as usize)];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&width.to_le_bytes());
        dib[8..12].copy_from_slice(&height.to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&24u16.to_le_bytes());
        dib[16..20].copy_from_slice(&0u32.to_le_bytes());
        build_bmp_from_dib(&dib).expect("valid 320x240 BMP")
    }

    #[test]
    fn compute_thumbnail_dimensions_preserves_aspect_and_clamps() {
        assert_eq!(compute_thumbnail_dimensions(64, 64, 96), (64, 64));
        assert_eq!(compute_thumbnail_dimensions(1920, 1080, 96), (96, 54));
        assert_eq!(compute_thumbnail_dimensions(400, 800, 96), (48, 96));
        assert_eq!(compute_thumbnail_dimensions(0, 100, 96), (1, 1));
    }

    #[test]
    fn to_wide_null_appends_single_null_terminator() {
        let wide = to_wide_null("C:\\test.png");
        assert_eq!(wide.last(), Some(&0));
        assert_eq!(
            String::from_utf16_lossy(&wide[..wide.len() - 1]),
            "C:\\test.png"
        );
    }

    #[test]
    fn compute_preview_dimensions_clamps_width_and_height_preserving_aspect() {
        assert_eq!(
            compute_preview_dimensions(1920, 1080, 280, 220),
            Some((280, 158))
        );
        assert_eq!(
            compute_preview_dimensions(1080, 1920, 280, 220),
            Some((124, 220))
        );
        assert_eq!(
            compute_preview_dimensions(200, 150, 280, 220),
            Some((200, 150))
        );
        assert_eq!(compute_preview_dimensions(0, 100, 280, 220), None);
    }

    #[test]
    fn encode_bgra_slice_to_jpeg_data_uri_crops_scales_and_encodes_valid_jpeg() {
        let width = 32u32;
        let height = 24u32;
        let stride = width * 4;
        let mut bgra = vec![0u8; (stride * height) as usize];
        for y in 0..height {
            for x in 0..width {
                let idx = (y * stride + x * 4) as usize;
                bgra[idx] = (x * 7) as u8;
                bgra[idx + 1] = (y * 9) as u8;
                bgra[idx + 2] = 180;
                bgra[idx + 3] = 0;
            }
        }
        let uri = encode_bgra_slice_to_jpeg_data_uri(
            &bgra,
            width,
            height,
            stride,
            (4, 2, 24, 20),
            16,
            16,
            0.78,
        )
        .expect("WIC JPEG encoding should succeed");
        assert!(uri.starts_with("data:image/jpeg;base64,"));
        let b64 = uri.trim_start_matches("data:image/jpeg;base64,");
        let decoded = BASE64_STANDARD.decode(b64).expect("valid base64");
        assert!(decoded.starts_with(&[0xFF, 0xD8, 0xFF]));
    }

    #[test]
    fn build_bmp_from_dib_prepends_valid_file_header_and_handles_bitfields() {
        assert!(build_bmp_from_dib(&[0u8; 20]).is_none());

        let mut dib24 = vec![0u8; 40 + 16];
        dib24[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib24[4..8].copy_from_slice(&2i32.to_le_bytes());
        dib24[8..12].copy_from_slice(&2i32.to_le_bytes());
        dib24[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib24[14..16].copy_from_slice(&24u16.to_le_bytes());
        dib24[16..20].copy_from_slice(&0u32.to_le_bytes());

        let bmp24 = build_bmp_from_dib(&dib24).expect("24bpp DIB should wrap cleanly");
        assert_eq!(&bmp24[0..2], b"BM");
        assert_eq!(
            u32::from_le_bytes(bmp24[2..6].try_into().unwrap()),
            (14 + dib24.len()) as u32
        );
        assert_eq!(u32::from_le_bytes(bmp24[10..14].try_into().unwrap()), 54);

        let data_uri =
            dib_bytes_to_thumbnail_data_uri(&dib24, 64).expect("WIC should decode wrapped DIB");
        assert!(data_uri.starts_with("data:image/png;base64,"));

        let mut dib_bf = vec![0u8; 40 + 12 + 16];
        dib_bf[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib_bf[4..8].copy_from_slice(&2i32.to_le_bytes());
        dib_bf[8..12].copy_from_slice(&2i32.to_le_bytes());
        dib_bf[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib_bf[14..16].copy_from_slice(&32u16.to_le_bytes());
        dib_bf[16..20].copy_from_slice(&3u32.to_le_bytes());
        let bmp_bf = build_bmp_from_dib(&dib_bf).expect("BI_BITFIELDS DIB should wrap");
        assert_eq!(u32::from_le_bytes(bmp_bf[10..14].try_into().unwrap()), 66);
    }

    #[test]
    fn detect_bgra_pixel_format_distinguishes_opaque_straight_and_premultiplied() {
        assert_eq!(
            detect_bgra_pixel_format(&[10, 20, 30, 0, 40, 50, 60, 0]),
            GUID_WICPixelFormat32bppBGR
        );
        assert_eq!(
            detect_bgra_pixel_format(&[64, 32, 16, 128, 255, 255, 255, 255]),
            GUID_WICPixelFormat32bppPBGRA
        );
        assert_eq!(
            detect_bgra_pixel_format(&[200, 100, 50, 128]),
            GUID_WICPixelFormat32bppBGRA
        );
    }

    #[test]
    fn compute_downscale_dimensions_never_upscales_and_preserves_aspect() {
        assert_eq!(
            compute_downscale_dimensions(800, 600, None),
            Some((800, 600))
        );
        assert_eq!(
            compute_downscale_dimensions(800, 600, Some(1280)),
            Some((800, 600))
        );
        assert_eq!(
            compute_downscale_dimensions(1920, 1080, Some(1280)),
            Some((1280, 720))
        );
        assert_eq!(
            compute_downscale_dimensions(1080, 1920, Some(800)),
            Some((450, 800))
        );
        assert_eq!(compute_downscale_dimensions(0, 100, Some(800)), None);
    }

    #[test]
    fn convert_and_resize_image_file_roundtrips_png_jpeg_and_blocks_overwrite() {
        let dir = std::env::temp_dir().join(format!(
            "limzshell_core_wic_dropzone_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let bmp = sample_bmp_320x240();
        let src_path = dir.join("sample.bmp");
        std::fs::write(&src_path, &bmp).unwrap();

        let png_dst = dir.join("sample_160.png");
        let png_bytes = convert_and_resize_image_file(
            &src_path,
            &png_dst,
            DropzoneImageFormat::Png,
            Some(160),
            0.90,
        )
        .expect("PNG convert+resize should succeed");
        assert!(png_bytes > 0);
        let raw_png = std::fs::read(&png_dst).unwrap();
        assert!(raw_png.starts_with(&[0x89, 0x50, 0x4E, 0x47]));
        let out_w = u32::from_be_bytes(raw_png[16..20].try_into().unwrap());
        let out_h = u32::from_be_bytes(raw_png[20..24].try_into().unwrap());
        assert_eq!((out_w, out_h), (160, 120));

        assert!(convert_and_resize_image_file(
            &src_path,
            &png_dst,
            DropzoneImageFormat::Png,
            Some(160),
            0.90,
        )
        .is_err());

        let jpg_dst = dir.join("sample_160.jpg");
        let jpg_bytes = convert_and_resize_image_file(
            &src_path,
            &jpg_dst,
            DropzoneImageFormat::Jpeg,
            Some(160),
            0.90,
        )
        .expect("JPEG convert+resize should succeed");
        assert!(jpg_bytes > 0);
        let raw_jpg = std::fs::read(&jpg_dst).unwrap();
        assert!(raw_jpg.starts_with(&[0xFF, 0xD8, 0xFF]));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn image_bytes_to_png_bytes_and_rgba_decode_without_base64_overhead() {
        assert!(image_bytes_to_png_bytes(&[], 160).is_none());
        assert!(image_bytes_to_png_bytes(b"not-an-image", 160).is_none());
        assert!(image_bytes_to_rgba(&[], 160).is_none());
        assert!(image_bytes_to_rgba(b"not-an-image", 160).is_none());

        let bmp = sample_bmp_320x240();

        let png = image_bytes_to_png_bytes(&bmp, 160).expect("raw PNG bytes should decode");
        assert!(png.starts_with(&[0x89, 0x50, 0x4E, 0x47]));
        let out_w = u32::from_be_bytes(png[16..20].try_into().unwrap());
        let out_h = u32::from_be_bytes(png[20..24].try_into().unwrap());
        assert_eq!((out_w, out_h), (160, 120));

        let (rgba_w, rgba_h, rgba) =
            image_bytes_to_rgba(&bmp, 80).expect("RGBA pixels should decode");
        assert_eq!((rgba_w, rgba_h), (80, 60));
        assert_eq!(rgba.len(), (rgba_w * rgba_h * 4) as usize);

        let uri = image_bytes_to_thumbnail_data_uri(&bmp, 160)
            .expect("WIC should decode and downscale 320x240 BMP");
        assert_eq!(uri, png_bytes_to_data_uri(&png));
    }
}
