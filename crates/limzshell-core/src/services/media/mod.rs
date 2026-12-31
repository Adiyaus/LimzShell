#[cfg(test)]
mod tests;
mod thumbnail;
mod types;
mod watcher;

pub use thumbnail::{detect_image_mime, encode_thumbnail_bytes_with_downscaler};
pub use types::{
    build_media_track_key, clamp_seek_position_ms, compute_seek_target_ticks,
    compute_timeline_secs, format_mm_ss, format_source_app_name,
    format_source_app_name_with_resolver, invalidate_stale_media_on_skip, is_live_smtc_session,
    is_raw_hex_aumid, is_same_media_track, ms_to_windows_ticks, progress_ratio,
    sanitize_media_state, should_refresh_thumbnail, MediaAction, MediaSharedState,
    MediaThumbnailRgba, SmtcPlaybackKind,
};
pub use watcher::{
    invalidate_and_resync_after_skip, perform_seek_position, perform_transport_command,
    read_live_snapshot_from_smtc, select_best_smtc_candidate, start_media_watcher,
    SmtcSessionCandidate,
};

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::core::GUID;
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;

pub const MEDIA_CHANGED_EVENT: &str = "media-changed";
pub const MEDIA_THUMBNAIL_MAX_DIM: u32 = 160;
pub const MAX_THUMBNAIL_FALLBACK_BYTES: usize = 256 * 1024;
pub(super) const MAX_THUMBNAIL_BYTES: u64 = 4 * 1024 * 1024;
pub(super) const TICKS_PER_SECOND: f64 = 10_000_000.0;
pub(super) const TICKS_PER_MILLISECOND: u64 = 10_000;
pub(super) const UNIX_EPOCH_FILETIME_100NS: i64 = 116_444_736_000_000_000;
pub(super) const SMTC_DEBOUNCE_MS: u64 = 45;
pub(super) const SMTC_RESYNC_FIRST_DELAY_MS: u64 = 300;
pub(super) const SMTC_RESYNC_SECOND_DELAY_MS: u64 = 900;
pub(super) const SMTC_RECONCILE_INTERVAL: Duration = Duration::from_secs(3);
pub(super) const SMTC_INIT_BACKOFF_INITIAL_MS: u64 = 400;
pub(super) const SMTC_INIT_BACKOFF_MAX_MS: u64 = 5000;
pub(super) const AUMID_LOOKUP_CACHE_LIMIT: usize = 64;

/// `PKEY_ItemNameDisplay`: `{B725F130-47EF-101A-A5F1-02608C9EEBAC}`, pid 10.
pub(super) const PKEY_ITEM_NAME_DISPLAY: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac),
    pid: 10,
};

pub(super) static AUMID_DISPLAY_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> =
    OnceLock::new();
