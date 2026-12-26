use std::collections::HashMap;

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;

use crate::os::wic::png_bytes_to_data_uri;

pub const ICON_CACHE_CAPACITY: usize = 128;
const PNG_DATA_URI_PREFIX: &str = "data:image/png;base64,";

#[derive(Debug, Clone)]
struct CachedIconEntry {
    png_bytes: Option<Vec<u8>>,
    last_used: u64,
}

/// Bounded in-memory LRU cache storing raw compressed PNG bytes (~33% smaller than Base64 strings).
#[derive(Debug)]
pub struct BoundedIconCache {
    capacity: usize,
    tick: u64,
    entries: HashMap<String, CachedIconEntry>,
}

impl Default for BoundedIconCache {
    fn default() -> Self {
        Self::with_capacity(ICON_CACHE_CAPACITY)
    }
}

impl BoundedIconCache {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            tick: 0,
            entries: HashMap::new(),
        }
    }

    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.wrapping_add(1);
        self.tick
    }

    /// Returns `None` on cache miss, `Some(&None)` on negative hit, or `Some(&Some(png_bytes))`.
    pub fn get_png_bytes(&mut self, key: &str) -> Option<&Option<Vec<u8>>> {
        let tick = self.next_tick();
        let entry = self.entries.get_mut(key)?;
        entry.last_used = tick;
        Some(&entry.png_bytes)
    }

    /// Inserts raw compressed PNG bytes (or `None` to cache an absent icon) with LRU eviction.
    pub fn insert_png_bytes(&mut self, key: String, png_bytes: Option<Vec<u8>>) {
        let tick = self.next_tick();
        if !self.entries.contains_key(&key) && self.entries.len() >= self.capacity {
            if let Some(lru_key) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone())
            {
                self.entries.remove(&lru_key);
            }
        }
        self.entries.insert(
            key,
            CachedIconEntry {
                png_bytes,
                last_used: tick,
            },
        );
    }

    /// Encodes cached PNG bytes to a `data:image/png;base64,...` URI on demand for Tauri IPC.
    pub fn get_data_uri(&mut self, key: &str) -> Option<Option<String>> {
        self.get_png_bytes(key)
            .map(|entry| entry.as_deref().map(png_bytes_to_data_uri))
    }

    /// Decodes a `data:image/png;base64,...` URI into raw PNG bytes before storing in the cache.
    pub fn insert_data_uri(&mut self, key: String, data_uri: Option<&str>) {
        let bytes = data_uri.and_then(|uri| {
            let b64 = uri.strip_prefix(PNG_DATA_URI_PREFIX)?;
            BASE64_STANDARD.decode(b64).ok()
        });
        self.insert_png_bytes(key, bytes);
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_icon_cache_roundtrips_raw_png_bytes_and_data_uris() {
        let mut cache = BoundedIconCache::with_capacity(4);
        let sample_png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x01, 0x02];

        cache.insert_png_bytes("app-a".into(), Some(sample_png.clone()));
        assert_eq!(
            cache.get_png_bytes("app-a"),
            Some(&Some(sample_png.clone()))
        );

        let expected_uri = png_bytes_to_data_uri(&sample_png);
        assert_eq!(
            cache.get_data_uri("app-a"),
            Some(Some(expected_uri.clone()))
        );

        cache.insert_data_uri("app-b".into(), Some(&expected_uri));
        assert_eq!(cache.get_png_bytes("app-b"), Some(&Some(sample_png)));
        assert_eq!(cache.get_data_uri("app-b"), Some(Some(expected_uri)));

        // Negative cache hit must remain distinct from a cache miss.
        cache.insert_png_bytes("missing".into(), None);
        assert_eq!(cache.get_png_bytes("missing"), Some(&None));
        assert_eq!(cache.get_data_uri("missing"), Some(None));
        assert_eq!(cache.get_png_bytes("never-inserted"), None);
        assert_eq!(cache.get_data_uri("never-inserted"), None);
    }

    #[test]
    fn bounded_icon_cache_evicts_least_recently_used_entry_and_respects_capacity() {
        let mut cache = BoundedIconCache::with_capacity(3);
        cache.insert_png_bytes("a".into(), Some(b"png-a".to_vec()));
        cache.insert_png_bytes("b".into(), Some(b"png-b".to_vec()));
        cache.insert_png_bytes("c".into(), Some(b"png-c".to_vec()));

        assert_eq!(cache.get_png_bytes("a"), Some(&Some(b"png-a".to_vec())));

        cache.insert_png_bytes("d".into(), Some(b"png-d".to_vec()));
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.get_png_bytes("b"), None);
        assert_eq!(cache.get_png_bytes("a"), Some(&Some(b"png-a".to_vec())));
        assert_eq!(cache.get_png_bytes("c"), Some(&Some(b"png-c".to_vec())));
        assert_eq!(cache.get_png_bytes("d"), Some(&Some(b"png-d".to_vec())));

        cache.insert_png_bytes("c".into(), Some(b"png-c-v2".to_vec()));
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.get_png_bytes("c"), Some(&Some(b"png-c-v2".to_vec())));
    }
}
