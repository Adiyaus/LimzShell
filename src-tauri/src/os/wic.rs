use std::mem::size_of;
use std::slice;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;
use windows::Win32::Foundation::{GENERIC_READ, HGLOBAL};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA,
    IWICBitmapFrameEncode, IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::{CreateStreamOnHGlobal, GetHGlobalFromStream};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::core::{Interface, PCWSTR};

/// Converts a Rust string to a null-terminated UTF-16 buffer for Win32 `PCWSTR` APIs.
pub fn to_wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Computes aspect-preserving thumbnail dimensions clamped inside `max_dim x max_dim`.
pub fn compute_thumbnail_dimensions(src_w: u32, src_h: u32, max_dim: u32) -> (u32, u32) {
    if src_w == 0 || src_h == 0 || max_dim == 0 {
        return (1, 1);
    }
    if src_w <= max_dim && src_h <= max_dim {
        return (src_w, src_h);
    }
    let scale = (max_dim as f64 / src_w as f64).min(max_dim as f64 / src_h as f64);
    let target_w = ((src_w as f64 * scale).round() as u32).max(1);
    let target_h = ((src_h as f64 * scale).round() as u32).max(1);
    (target_w, target_h)
}

fn ensure_com_mta() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn create_wic_factory() -> Option<IWICImagingFactory> {
    ensure_com_mta();
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok() }
}

/// Scales/converts any `IWICBitmapSource` to 32bpp BGRA PNG and returns a `data:image/png;base64,...` URI.
pub fn encode_wic_source_to_png_data_uri(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    max_dim: u32,
) -> Option<String> {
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
        frame.WriteSource(&converted_source, std::ptr::null()).ok()?;
        frame.Commit().ok()?;
        encoder.Commit().ok()?;

        let hglobal = GetHGlobalFromStream(&stream).ok()?;
        let byte_len = GlobalSize(hglobal);
        if byte_len == 0 || byte_len > 4 * 1024 * 1024 {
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
        Some(format!(
            "data:image/png;base64,{}",
            BASE64_STANDARD.encode(&bytes)
        ))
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

/// Converts a Win32 `HICON` into a PNG data URI via WIC. Does not destroy `hicon`.
pub fn hicon_to_png_data_uri(hicon: HICON, max_dim: u32) -> Option<String> {
    if hicon.is_invalid() {
        return None;
    }
    let factory = create_wic_factory()?;
    unsafe {
        let bitmap = factory.CreateBitmapFromHICON(hicon).ok()?;
        let source: IWICBitmapSource = bitmap.cast().ok()?;
        encode_wic_source_to_png_data_uri(&factory, &source, max_dim)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(String::from_utf16_lossy(&wide[..wide.len() - 1]), "C:\\test.png");
    }
}
