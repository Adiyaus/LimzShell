use std::mem::size_of;
use std::slice;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;
use windows::Win32::Foundation::{GENERIC_READ, HGLOBAL};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng,
    GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGR, GUID_WICPixelFormat32bppBGRA,
    IWICBitmapFrameEncode, IWICBitmapSource, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeMedianCut,
    WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::StructuredStorage::{
    CreateStreamOnHGlobal, GetHGlobalFromStream, IPropertyBag2, PROPBAG2,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, IStream, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::core::{Interface, PCWSTR, PWSTR, VARIANT};

/// Converts a Rust string to a null-terminated UTF-16 buffer for Win32 `PCWSTR` APIs.
pub fn to_wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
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

unsafe fn read_stream_bytes(stream: &IStream) -> Option<Vec<u8>> {
    let hglobal = GetHGlobalFromStream(stream).ok()?;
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
    Some(bytes)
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

        let bytes = read_stream_bytes(&stream)?;
        Some(format!(
            "data:image/png;base64,{}",
            BASE64_STANDARD.encode(&bytes)
        ))
    }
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
            .CreateBitmapFromMemory(
                src_w,
                src_h,
                &GUID_WICPixelFormat32bppBGR,
                src_stride,
                bgra,
            )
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
        frame.WriteSource(&converted_source, std::ptr::null()).ok()?;
        frame.Commit().ok()?;
        encoder.Commit().ok()?;

        let bytes = read_stream_bytes(&stream)?;
        Some(format!(
            "data:image/jpeg;base64,{}",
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

    #[test]
    fn compute_preview_dimensions_clamps_width_and_height_preserving_aspect() {
        assert_eq!(compute_preview_dimensions(1920, 1080, 280, 220), Some((280, 158)));
        assert_eq!(compute_preview_dimensions(1080, 1920, 280, 220), Some((124, 220)));
        assert_eq!(compute_preview_dimensions(200, 150, 280, 220), Some((200, 150)));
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
}
