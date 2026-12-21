use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::mem::size_of;
use std::slice;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS, PW_CLIENTONLY};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowRect, IsIconic, IsWindow, PW_RENDERFULLCONTENT,
};

use crate::commands::system::read_window_title;
use crate::models::WindowPreview;
use crate::os::fullscreen::RectBounds;
use crate::os::wic::encode_bgra_slice_to_jpeg_data_uri;

const PREVIEW_MAX_WIDTH: u32 = 280;
const PREVIEW_MAX_HEIGHT: u32 = 220;
const PREVIEW_JPEG_QUALITY: f32 = 0.78;
const PREVIEW_CACHE_LIMIT: usize = 16;
const PREVIEW_CACHE_TTL: Duration = Duration::from_millis(1800);
const PREVIEW_BATCH_LIMIT: usize = 8;
const MAX_CAPTURE_DIM: i32 = 16384;

#[derive(Debug, Clone)]
struct CachedPreviewEntry {
    preview: WindowPreview,
    captured_at: Instant,
}

pub struct WindowPreviewCache {
    entries: Mutex<HashMap<isize, CachedPreviewEntry>>,
    ttl: Duration,
}

impl Default for WindowPreviewCache {
    fn default() -> Self {
        Self::with_ttl(PREVIEW_CACHE_TTL)
    }
}

impl WindowPreviewCache {
    pub fn with_ttl(ttl: Duration) -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            ttl,
        }
    }

    pub fn get_fresh(&self, hwnd: isize) -> Option<WindowPreview> {
        let guard = self.entries.lock().ok()?;
        let entry = guard.get(&hwnd)?;
        if !entry.preview.is_minimized
            && entry.preview.thumbnail_base64.is_some()
            && entry.captured_at.elapsed() < self.ttl
        {
            Some(entry.preview.clone())
        } else {
            None
        }
    }

    pub fn get(&self, hwnd: isize) -> Option<String> {
        self.entries.lock().ok().and_then(|guard| {
            guard
                .get(&hwnd)
                .and_then(|entry| entry.preview.thumbnail_base64.clone())
        })
    }

    pub fn insert_preview(&self, preview: WindowPreview) {
        if let Ok(mut guard) = self.entries.lock() {
            let hwnd = preview.hwnd;
            if guard.len() >= PREVIEW_CACHE_LIMIT && !guard.contains_key(&hwnd) {
                // Evict the oldest frame so minimized fallback previews for other windows survive.
                if let Some(oldest_hwnd) = guard
                    .iter()
                    .min_by_key(|(_, entry)| entry.captured_at)
                    .map(|(k, _)| *k)
                {
                    guard.remove(&oldest_hwnd);
                }
            }
            guard.insert(
                hwnd,
                CachedPreviewEntry {
                    preview,
                    captured_at: Instant::now(),
                },
            );
        }
    }

    pub fn remove(&self, hwnd: isize) {
        if let Ok(mut guard) = self.entries.lock() {
            guard.remove(&hwnd);
        }
    }

    pub fn clear_and_shrink(&self) {
        if let Ok(mut guard) = self.entries.lock() {
            guard.clear();
            guard.shrink_to_fit();
        }
    }
}

pub(crate) fn purge_window_preview_cache(app: &AppHandle) {
    if let Some(cache) = app.try_state::<WindowPreviewCache>() {
        cache.clear_and_shrink();
    }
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

struct MemDcGuard(HDC);

impl Drop for MemDcGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }
}

struct BitmapGuard(HBITMAP);

impl Drop for BitmapGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DeleteObject(HGDIOBJ(self.0 .0));
            }
        }
    }
}

struct SelectObjectGuard {
    hdc: HDC,
    prev: HGDIOBJ,
}

impl Drop for SelectObjectGuard {
    fn drop(&mut self) {
        if !self.hdc.is_invalid() && !self.prev.is_invalid() {
            unsafe {
                let _ = SelectObject(self.hdc, self.prev);
            }
        }
    }
}

pub fn compute_extended_crop_rect(
    win_rect: RectBounds,
    ext_rect: Option<RectBounds>,
) -> Option<(u32, u32, u32, u32)> {
    let win_w = win_rect.right - win_rect.left;
    let win_h = win_rect.bottom - win_rect.top;
    if win_w <= 0 || win_h <= 0 || win_w > MAX_CAPTURE_DIM || win_h > MAX_CAPTURE_DIM {
        return None;
    }

    if let Some(ext) = ext_rect {
        let ext_w = ext.right - ext.left;
        let ext_h = ext.bottom - ext.top;
        if ext_w > 0
            && ext_h > 0
            && ext.left >= win_rect.left
            && ext.top >= win_rect.top
            && ext.right <= win_rect.right
            && ext.bottom <= win_rect.bottom
        {
            return Some((
                (ext.left - win_rect.left) as u32,
                (ext.top - win_rect.top) as u32,
                ext_w as u32,
                ext_h as u32,
            ));
        }
    }

    Some((0, 0, win_w as u32, win_h as u32))
}

pub fn sample_buffer_has_content(bgra: &[u8]) -> bool {
    let total_pixels = bgra.len() / 4;
    if total_pixels == 0 {
        return false;
    }
    let step = (total_pixels / 256).max(1);
    for idx in (0..total_pixels).step_by(step) {
        let off = idx * 4;
        if bgra[off] != 0 || bgra[off + 1] != 0 || bgra[off + 2] != 0 || bgra[off + 3] != 0 {
            return true;
        }
    }
    false
}

fn query_extended_bounds(hwnd: HWND) -> Option<RectBounds> {
    let mut rect = RECT::default();
    let res = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut _,
            size_of::<RECT>() as u32,
        )
    };
    if res.is_ok() {
        Some(rect.into())
    } else {
        None
    }
}

fn query_window_bounds(hwnd: HWND) -> Option<RectBounds> {
    let mut rect = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rect).is_ok() } {
        Some(rect.into())
    } else {
        None
    }
}

fn capture_live_window_thumbnail(hwnd: HWND) -> Option<String> {
    let ext_rect = query_extended_bounds(hwnd);
    let win_rect = query_window_bounds(hwnd).or(ext_rect)?;
    let (crop_x, crop_y, crop_w, crop_h) = compute_extended_crop_rect(win_rect, ext_rect)?;
    let cap_w = (win_rect.right - win_rect.left) as u32;
    let cap_h = (win_rect.bottom - win_rect.top) as u32;
    let stride = cap_w.checked_mul(4)?;
    let byte_len = (stride as usize).checked_mul(cap_h as usize)?;

    unsafe {
        let screen_dc = ScreenDcGuard(GetDC(HWND::default()));
        if screen_dc.0.is_invalid() {
            return None;
        }
        let mem_dc = MemDcGuard(CreateCompatibleDC(screen_dc.0));
        if mem_dc.0.is_invalid() {
            return None;
        }

        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: cap_w as i32,
                biHeight: -(cap_h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut pv_bits: *mut c_void = std::ptr::null_mut();
        let bitmap = BitmapGuard(
            CreateDIBSection(mem_dc.0, &bmi, DIB_RGB_COLORS, &mut pv_bits, None, 0).ok()?,
        );
        if bitmap.0.is_invalid() || pv_bits.is_null() {
            return None;
        }

        let prev_obj = SelectObject(mem_dc.0, HGDIOBJ(bitmap.0 .0));
        if prev_obj.is_invalid() {
            return None;
        }
        let _select_guard = SelectObjectGuard {
            hdc: mem_dc.0,
            prev: prev_obj,
        };

        let full_printed =
            PrintWindow(hwnd, mem_dc.0, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT)).as_bool();
        let _ = GdiFlush();
        let buf = slice::from_raw_parts(pv_bits as *const u8, byte_len);

        if full_printed && sample_buffer_has_content(buf) {
            return encode_bgra_slice_to_jpeg_data_uri(
                buf,
                cap_w,
                cap_h,
                stride,
                (crop_x, crop_y, crop_w, crop_h),
                PREVIEW_MAX_WIDTH,
                PREVIEW_MAX_HEIGHT,
                PREVIEW_JPEG_QUALITY,
            );
        }

        let fallback_printed = PrintWindow(
            hwnd,
            mem_dc.0,
            PRINT_WINDOW_FLAGS(PW_CLIENTONLY.0 | PW_RENDERFULLCONTENT),
        )
        .as_bool()
            || PrintWindow(hwnd, mem_dc.0, PRINT_WINDOW_FLAGS(0)).as_bool();
        let _ = GdiFlush();

        if !fallback_printed || !sample_buffer_has_content(buf) {
            return None;
        }

        encode_bgra_slice_to_jpeg_data_uri(
            buf,
            cap_w,
            cap_h,
            stride,
            (0, 0, cap_w, cap_h),
            PREVIEW_MAX_WIDTH,
            PREVIEW_MAX_HEIGHT,
            PREVIEW_JPEG_QUALITY,
        )
    }
}

fn try_cached_live_preview(
    hwnd_raw: isize,
    cache: Option<&WindowPreviewCache>,
) -> Result<Option<WindowPreview>, String> {
    if hwnd_raw == 0 {
        return Err(String::from("Invalid window handle"));
    }
    let hwnd = HWND(hwnd_raw as *mut _);
    if !unsafe { IsWindow(hwnd).as_bool() } {
        if let Some(c) = cache {
            c.remove(hwnd_raw);
        }
        return Err(String::from("Window no longer exists"));
    }
    if unsafe { IsIconic(hwnd).as_bool() } {
        return Ok(None);
    }

    if let Some(mut cached) = cache.and_then(|c| c.get_fresh(hwnd_raw)) {
        let live_title = read_window_title(hwnd);
        if !live_title.is_empty() {
            cached.title = live_title;
        }
        return Ok(Some(cached));
    }

    Ok(None)
}

/// Captures a reusable window thumbnail preview (`PrintWindow` + WIC JPEG) with TTL cache and minimized fallback.
pub fn capture_window_preview(
    hwnd_raw: isize,
    cache: Option<&WindowPreviewCache>,
) -> Result<WindowPreview, String> {
    if let Some(cached) = try_cached_live_preview(hwnd_raw, cache)? {
        return Ok(cached);
    }

    let hwnd = HWND(hwnd_raw as *mut _);
    let title = read_window_title(hwnd);
    let is_minimized = unsafe { IsIconic(hwnd).as_bool() };

    if is_minimized {
        let cached = cache.and_then(|c| c.get(hwnd_raw));
        return Ok(WindowPreview {
            hwnd: hwnd_raw,
            title,
            is_minimized: true,
            thumbnail_base64: cached,
        });
    }

    let thumbnail = capture_live_window_thumbnail(hwnd);
    if let Some(ref uri) = thumbnail {
        let preview = WindowPreview {
            hwnd: hwnd_raw,
            title,
            is_minimized: false,
            thumbnail_base64: Some(uri.clone()),
        };
        if let Some(c) = cache {
            c.insert_preview(preview.clone());
        }
        return Ok(preview);
    }

    Ok(WindowPreview {
        hwnd: hwnd_raw,
        title,
        is_minimized: false,
        thumbnail_base64: cache.and_then(|c| c.get(hwnd_raw)),
    })
}

/// Captures a single window thumbnail preview for the dock hover card or Alt+Tab switcher.
#[tauri::command]
pub async fn get_window_preview(app: AppHandle, hwnd: isize) -> Result<WindowPreview, String> {
    if let Some(cache) = app.try_state::<WindowPreviewCache>() {
        if let Some(cached) = try_cached_live_preview(hwnd, Some(cache.inner()))? {
            return Ok(cached);
        }
    }

    tokio::task::spawn_blocking(move || {
        let cache = app.try_state::<WindowPreviewCache>();
        capture_window_preview(hwnd, cache.as_deref())
    })
    .await
    .map_err(|e| format!("Window preview task failed: {e}"))?
}

/// Captures thumbnail previews for one or more windows belonging to a running dock app.
#[tauri::command]
pub async fn get_app_window_previews(
    app: AppHandle,
    hwnds: Vec<isize>,
) -> Result<Vec<WindowPreview>, String> {
    let mut unique_hwnds = Vec::new();
    let mut seen = HashSet::new();
    for hwnd in hwnds {
        if seen.insert(hwnd) {
            unique_hwnds.push(hwnd);
            if unique_hwnds.len() >= PREVIEW_BATCH_LIMIT {
                break;
            }
        }
    }

    if unique_hwnds.is_empty() {
        return Ok(Vec::new());
    }

    if let Some(cache) = app.try_state::<WindowPreviewCache>() {
        let mut cached_all = Vec::with_capacity(unique_hwnds.len());
        let mut all_resolved = true;
        for &hwnd in &unique_hwnds {
            match try_cached_live_preview(hwnd, Some(cache.inner())) {
                Ok(Some(preview)) => cached_all.push(preview),
                Ok(None) => {
                    all_resolved = false;
                    break;
                }
                Err(_) => {}
            }
        }
        if all_resolved {
            return Ok(cached_all);
        }
    }

    tokio::task::spawn_blocking(move || {
        let cache = app.try_state::<WindowPreviewCache>();
        let mut results = Vec::with_capacity(unique_hwnds.len());
        for hwnd in unique_hwnds {
            if let Ok(preview) = capture_window_preview(hwnd, cache.as_deref()) {
                results.push(preview);
            }
        }
        Ok(results)
    })
    .await
    .map_err(|e| format!("App window previews task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::fullscreen::RectBounds;

    #[test]
    fn compute_extended_crop_rect_strips_dwm_shadow_margins_when_contained() {
        let win_rect = RectBounds {
            left: 93,
            top: 100,
            right: 1107,
            bottom: 807,
        };
        let ext_rect = RectBounds {
            left: 100,
            top: 100,
            right: 1100,
            bottom: 800,
        };
        assert_eq!(
            compute_extended_crop_rect(win_rect, Some(ext_rect)),
            Some((7, 0, 1000, 700))
        );
        assert_eq!(
            compute_extended_crop_rect(win_rect, None),
            Some((0, 0, 1014, 707))
        );
    }

    #[test]
    fn preview_cache_stores_evicts_and_removes_entries() {
        let cache = WindowPreviewCache::with_ttl(Duration::from_millis(40));
        assert_eq!(cache.get(42), None);
        assert_eq!(cache.get_fresh(42), None);

        let sample = WindowPreview {
            hwnd: 42,
            title: String::from("Editor"),
            is_minimized: false,
            thumbnail_base64: Some(String::from("data:image/jpeg;base64,frame1")),
        };
        cache.insert_preview(sample.clone());
        assert_eq!(cache.get_fresh(42), Some(sample));
        assert_eq!(
            cache.get(42),
            Some(String::from("data:image/jpeg;base64,frame1"))
        );

        std::thread::sleep(Duration::from_millis(55));
        assert_eq!(cache.get_fresh(42), None);
        // Minimized fallback thumbnail must still remain accessible after live TTL expires.
        assert_eq!(
            cache.get(42),
            Some(String::from("data:image/jpeg;base64,frame1"))
        );

        cache.remove(42);
        assert_eq!(cache.get(42), None);
    }

    #[test]
    fn preview_cache_evicts_oldest_without_wiping_other_entries() {
        let cache = WindowPreviewCache::with_ttl(Duration::from_secs(2));
        for idx in 1..=(PREVIEW_CACHE_LIMIT as isize) {
            cache.insert_preview(WindowPreview {
                hwnd: idx,
                title: format!("Win {idx}"),
                is_minimized: false,
                thumbnail_base64: Some(format!("data:image/jpeg;base64,f{idx}")),
            });
        }
        cache.insert_preview(WindowPreview {
            hwnd: 999,
            title: String::from("Win 999"),
            is_minimized: false,
            thumbnail_base64: Some(String::from("data:image/jpeg;base64,f999")),
        });
        let surviving_prior = (1..=(PREVIEW_CACHE_LIMIT as isize))
            .filter(|&k| cache.get(k).is_some())
            .count();
        assert_eq!(surviving_prior, PREVIEW_CACHE_LIMIT - 1);
        assert!(cache.get(999).is_some());
    }

    #[test]
    fn sample_buffer_has_content_detects_blank_vs_rendered_frames() {
        let blank = vec![0u8; 4096];
        assert!(!sample_buffer_has_content(&blank));

        let mut rendered = vec![0u8; 4096];
        rendered[2048] = 0x12;
        assert!(sample_buffer_has_content(&rendered));
    }

    #[test]
    fn preview_cache_clear_and_shrink_drops_all_entries_and_releases_capacity() {
        let cache = WindowPreviewCache::with_ttl(Duration::from_millis(40));
        for idx in 1..=10isize {
            cache.insert_preview(WindowPreview {
                hwnd: idx,
                title: format!("Window {idx}"),
                is_minimized: false,
                thumbnail_base64: Some(format!("data:image/jpeg;base64,thumb-{idx}")),
            });
        }
        assert!(cache.get_fresh(1).is_some());
        assert!(cache.get(10).is_some());

        cache.clear_and_shrink();

        {
            let guard = cache.entries.lock().unwrap();
            assert!(guard.is_empty());
            assert_eq!(guard.capacity(), 0);
        }
        assert_eq!(cache.get(1), None);
        assert_eq!(cache.get_fresh(10), None);

        // Cache remains reusable with TTL eviction intact after purge.
        cache.insert_preview(WindowPreview {
            hwnd: 77,
            title: String::from("Reopened"),
            is_minimized: false,
            thumbnail_base64: Some(String::from("data:image/jpeg;base64,fresh")),
        });
        assert!(cache.get_fresh(77).is_some());
        std::thread::sleep(Duration::from_millis(55));
        assert_eq!(cache.get_fresh(77), None);
    }
}
