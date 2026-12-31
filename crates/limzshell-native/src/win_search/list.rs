use limzshell_core::models::{AppLaunchStat, InstalledApp};
use limzshell_core::services::search::{
    compute_frecency_score, group_apps_az, normalize_stat_app_key,
};

use crate::layout::RectF;

use super::{AZ_ACTIVE_PILL_HEIGHT, AZ_LETTERS, AZ_RAIL_HEIGHT};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlatAzEntry {
    Header(char),
    App(usize),
}

pub fn build_flat_az_list(apps: &[InstalledApp]) -> Vec<FlatAzEntry> {
    let groups = group_apps_az(apps);
    let mut out = Vec::with_capacity(apps.len() + groups.len());
    for (ch, indices) in groups {
        out.push(FlatAzEntry::Header(ch));
        for idx in indices {
            out.push(FlatAzEntry::App(idx));
        }
    }
    out
}

pub fn select_frequent_app_indices(
    apps: &[InstalledApp],
    stats: &[AppLaunchStat],
    max_cols: usize,
) -> Vec<usize> {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let mut scored: Vec<(usize, f64)> = apps
        .iter()
        .enumerate()
        .filter_map(|(idx, app)| {
            let key = normalize_stat_app_key(&app.launch_path)?;
            let stat = stats.iter().find(|s| s.app_key == key)?;
            Some((
                idx,
                compute_frecency_score(stat.launch_count, stat.last_launched_ms, now_ms),
            ))
        })
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut out: Vec<usize> = scored.into_iter().take(max_cols).map(|(i, _)| i).collect();
    if out.len() < max_cols {
        for idx in 0..apps.len() {
            if !out.contains(&idx) {
                out.push(idx);
                if out.len() >= max_cols {
                    break;
                }
            }
        }
    }
    out
}

/// Computes the 4 proportional Power button rects in the WinSearch footer (zero truncation).
pub fn search_power_button_rects(body_x: f32, body_w: f32, foot_y: f32) -> [RectF; 4] {
    let widths = [66.0_f32, 70.0, 80.0, 94.0];
    let gap = 6.0;
    let total_w: f32 = widths.iter().sum::<f32>() + gap * 3.0;
    let mut px = body_x + body_w - 16.0 - total_w;
    let mut out = [RectF::default(); 4];
    for (i, w) in widths.into_iter().enumerate() {
        out[i] = RectF {
            x: px,
            y: foot_y,
            width: w,
            height: 26.0,
        };
        px += w + gap;
    }
    out
}

/// Returns `(slot_height, active_pill_height)` for the 27-slot A-Z jump rail.
pub fn az_jump_rail_metrics() -> (f32, f32) {
    let slot_h = AZ_RAIL_HEIGHT / (AZ_LETTERS.len() as f32);
    (slot_h, AZ_ACTIVE_PILL_HEIGHT)
}

/// Pure query editor helper (IME/Unicode safe via char indices).
pub fn apply_query_backspace(query: &mut String, cursor: &mut usize, ctrl_held: bool) {
    let chars: Vec<char> = query.chars().collect();
    let cur = (*cursor).min(chars.len());
    if cur == 0 {
        return;
    }
    let start = if ctrl_held {
        let mut i = cur;
        while i > 0 && chars[i - 1].is_whitespace() {
            i -= 1;
        }
        while i > 0 && !chars[i - 1].is_whitespace() {
            i -= 1;
        }
        i
    } else {
        cur - 1
    };
    let mut next = String::with_capacity(query.len());
    for (idx, ch) in chars.into_iter().enumerate() {
        if idx < start || idx >= cur {
            next.push(ch);
        }
    }
    *query = next;
    *cursor = start;
}

pub fn apply_query_insert_char(query: &mut String, cursor: &mut usize, ch: char) {
    let mut chars: Vec<char> = query.chars().collect();
    let cur = (*cursor).min(chars.len());
    chars.insert(cur, ch);
    *query = chars.into_iter().collect();
    *cursor = cur + 1;
}
