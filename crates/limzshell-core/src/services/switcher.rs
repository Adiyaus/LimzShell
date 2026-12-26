use std::sync::Mutex;

use crate::models::RunningApp;
use crate::services::apps::{collect_running_apps_core, order_windows_mru};
use crate::services::icon_cache::BoundedIconCache;

/// Enumerates top-level desktop windows in MRU order for the Alt+Tab window switcher.
pub fn collect_switcher_windows_core(
    icon_cache: Option<&Mutex<BoundedIconCache>>,
    encode_base64: bool,
) -> Vec<RunningApp> {
    let windows = collect_running_apps_core(icon_cache, encode_base64);
    order_windows_mru(windows, None)
}

/// Steps the selected index in the switcher window list with wrap-around.
pub fn step_switcher_index(current: usize, len: usize, reverse: bool) -> usize {
    if len == 0 {
        return 0;
    }
    let idx = current % len;
    if reverse {
        (idx + len - 1) % len
    } else {
        (idx + 1) % len
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_switcher_index_wraps_forward_and_reverse() {
        assert_eq!(step_switcher_index(0, 4, false), 1);
        assert_eq!(step_switcher_index(3, 4, false), 0);
        assert_eq!(step_switcher_index(0, 4, true), 3);
        assert_eq!(step_switcher_index(2, 4, true), 1);
        assert_eq!(step_switcher_index(0, 0, false), 0);
    }
}
