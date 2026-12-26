use std::collections::HashMap;

pub const ICON_CACHE_CAPACITY: usize = 128;

#[derive(Debug, Clone)]
struct CachedIconEntry {
    value: Option<String>,
    last_used: u64,
}

/// Bounded in-memory LRU cache for PNG data URI app icons.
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

    pub fn get(&mut self, key: &str) -> Option<&Option<String>> {
        let tick = self.next_tick();
        let entry = self.entries.get_mut(key)?;
        entry.last_used = tick;
        Some(&entry.value)
    }

    pub fn insert(&mut self, key: String, value: Option<String>) {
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
                value,
                last_used: tick,
            },
        );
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
    fn bounded_icon_cache_evicts_least_recently_used_entry_and_respects_capacity() {
        let mut cache = BoundedIconCache::with_capacity(3);
        cache.insert("a".into(), Some("icon-a".into()));
        cache.insert("b".into(), Some("icon-b".into()));
        cache.insert("c".into(), Some("icon-c".into()));

        assert_eq!(cache.get("a"), Some(&Some("icon-a".to_string())));

        cache.insert("d".into(), Some("icon-d".into()));
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.get("b"), None);
        assert_eq!(cache.get("a"), Some(&Some("icon-a".to_string())));
        assert_eq!(cache.get("c"), Some(&Some("icon-c".to_string())));
        assert_eq!(cache.get("d"), Some(&Some("icon-d".to_string())));

        cache.insert("c".into(), Some("icon-c-v2".into()));
        assert_eq!(cache.len(), 3);
        assert_eq!(cache.get("c"), Some(&Some("icon-c-v2".to_string())));
    }
}
