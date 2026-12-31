use std::sync::Arc;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;
use windows::Storage::Streams::DataReader;

use crate::os::wic;

use super::types::MediaThumbnailRgba;
use super::{MAX_THUMBNAIL_BYTES, MAX_THUMBNAIL_FALLBACK_BYTES, MEDIA_THUMBNAIL_MAX_DIM};

pub fn detect_image_mime<'a>(bytes: &[u8], content_type_hint: Option<&'a str>) -> &'a str {
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        return "image/png";
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return "image/jpeg";
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "image/webp";
    }
    if bytes.starts_with(b"GIF8") {
        return "image/gif";
    }
    if bytes.starts_with(b"BM") {
        return "image/bmp";
    }
    if let Some(hint) = content_type_hint {
        let trimmed = hint.trim();
        if trimmed.starts_with("image/") {
            return trimmed;
        }
    }
    "image/png"
}

/// Downscales raw album art bytes to `<= 160x160` via `downscale`, falling back to raw base64
/// only when `bytes.len() <= MAX_THUMBNAIL_FALLBACK_BYTES` (256 KB).
pub fn encode_thumbnail_bytes_with_downscaler<F>(
    bytes: &[u8],
    content_type_hint: Option<&str>,
    downscale: F,
) -> Option<String>
where
    F: FnOnce(&[u8], u32) -> Option<String>,
{
    if bytes.is_empty() || (bytes.len() as u64) > MAX_THUMBNAIL_BYTES {
        return None;
    }
    if let Some(scaled) = downscale(bytes, MEDIA_THUMBNAIL_MAX_DIM) {
        return Some(scaled);
    }
    if bytes.len() > MAX_THUMBNAIL_FALLBACK_BYTES {
        return None;
    }
    let mime = detect_image_mime(bytes, content_type_hint);
    Some(format!(
        "data:{mime};base64,{}",
        BASE64_STANDARD.encode(bytes)
    ))
}

pub(super) fn read_thumbnail_raw_bytes(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<(Vec<u8>, String)> {
    let thumb_ref = props.Thumbnail().ok()?;
    let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_THUMBNAIL_BYTES {
        let _ = stream.Close();
        return None;
    }

    let content_type = stream
        .ContentType()
        .ok()
        .map(|s| s.to_string())
        .unwrap_or_default();

    let input = stream.GetInputStreamAt(0).ok()?;
    let reader = DataReader::CreateDataReader(&input).ok()?;
    let mut bytes = Vec::with_capacity(size as usize);
    let mut remaining = size as u32;

    while remaining > 0 {
        let Ok(loaded) = reader.LoadAsync(remaining).and_then(|op| op.get()) else {
            break;
        };
        if loaded == 0 {
            break;
        }
        let mut chunk = vec![0u8; loaded as usize];
        if reader.ReadBytes(&mut chunk).is_err() {
            break;
        }
        bytes.extend_from_slice(&chunk);
        remaining = remaining.saturating_sub(loaded);
    }

    let _ = reader.Close();
    let _ = stream.Close();

    if bytes.is_empty() {
        return None;
    }
    Some((bytes, content_type))
}

pub(super) fn read_thumbnail_data_uri(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<String> {
    let (bytes, content_type) = read_thumbnail_raw_bytes(props)?;
    encode_thumbnail_bytes_with_downscaler(
        &bytes,
        Some(&content_type),
        wic::image_bytes_to_thumbnail_data_uri,
    )
}

pub(super) fn read_thumbnail_rgba(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
    track_key: String,
    max_dim: u32,
) -> Option<Arc<MediaThumbnailRgba>> {
    let (bytes, _) = read_thumbnail_raw_bytes(props)?;
    let (width, height, rgba) = wic::image_bytes_to_rgba(&bytes, max_dim)?;
    Some(Arc::new(MediaThumbnailRgba {
        track_key,
        width,
        height,
        bytes: rgba,
    }))
}
