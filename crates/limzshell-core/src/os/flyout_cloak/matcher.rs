use windows::Win32::Foundation::RECT;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RectBounds {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl From<RECT> for RectBounds {
    fn from(rect: RECT) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }
}

pub(super) const OSD_CORRELATION_WINDOW_MS: u64 = 700;
pub(super) const TOAST_CORRELATION_WINDOW_MS: u64 = 1200;
pub(super) const OSD_RETROACTIVE_WINDOW_MS: u64 = 350;
pub(super) const OFFSCREEN_COORDINATE: i32 = -32000;
pub(super) const OFFSCREEN_THRESHOLD: i32 = -10000;

const TOAST_MIN_WIDTH_LOGICAL: f64 = 260.0;
const TOAST_MAX_WIDTH_LOGICAL: f64 = 560.0;
const TOAST_MIN_HEIGHT_LOGICAL: f64 = 50.0;
const TOAST_BANNER_MAX_HEIGHT_LOGICAL: f64 = 360.0;
const TOAST_RIGHT_MARGIN_MAX_LOGICAL: f64 = 80.0;
const TOAST_BOTTOM_OFFSET_MAX_LOGICAL: f64 = 280.0;
const TOAST_EDGE_OVERFLOW_LOGICAL: f64 = 24.0;

const OSD_MIN_WIDTH_LOGICAL: f64 = 120.0;
const OSD_MAX_WIDTH_LOGICAL: f64 = 340.0;
const OSD_MIN_HEIGHT_LOGICAL: f64 = 36.0;
const OSD_MAX_HEIGHT_LOGICAL: f64 = 120.0;
const OSD_NONTRIVIAL_MIN_W_LOGICAL: f64 = 80.0;
const OSD_NONTRIVIAL_MIN_H_LOGICAL: f64 = 28.0;
const OSD_CENTER_TOLERANCE_LOGICAL: f64 = 80.0;
const OSD_BOTTOM_GAP_MAX_LOGICAL: f64 = 180.0;
const OSD_BOTTOM_OVERFLOW_LOGICAL: f64 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlyoutSuppressionKind {
    None,
    NativeToast,
    HardwareOsd,
}

#[derive(Debug, Clone)]
pub struct FlyoutWindowCandidate<'a> {
    pub process_name: &'a str,
    pub class_name: &'a str,
    pub title: &'a str,
    pub win_rect: RectBounds,
    pub monitor_rect: RectBounds,
    pub work_rect: RectBounds,
    pub scale_factor: f64,
    pub is_create_event: bool,
    pub is_visible: bool,
    pub is_cloaked: bool,
    pub is_topmost: bool,
    pub is_no_activate: bool,
    pub is_foreground: bool,
    pub shares_foreground_process: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct SuppressedWindowState {
    pub(super) kind: FlyoutSuppressionKind,
    pub(super) orig_left: i32,
    pub(super) orig_top: i32,
    pub(super) orig_was_visible: bool,
    pub(super) suppressed_at_ms: u64,
}

fn normalize_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

pub fn is_candidate_flyout_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Windows.UI.Core.CoreWindow"
            | "Xaml_WindowedPopupClass"
            | "XamlExplorerHostIslandWindow"
            | "TopLevelWindowForOverflowXamlIsland"
    )
}

pub fn is_toast_host_process_and_class(process_name: &str, class_name: &str) -> bool {
    process_name.eq_ignore_ascii_case("shellexperiencehost.exe")
        && matches!(
            class_name,
            "Windows.UI.Core.CoreWindow" | "Xaml_WindowedPopupClass"
        )
}

pub fn is_osd_host_process_and_class(process_name: &str, class_name: &str) -> bool {
    (process_name.eq_ignore_ascii_case("shellhost.exe")
        || process_name.eq_ignore_ascii_case("shellexperiencehost.exe")
        || process_name.eq_ignore_ascii_case("explorer.exe"))
        && is_candidate_flyout_class(class_name)
}

pub fn is_toast_title(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    lower.contains("new notification")
        || lower.contains("toast")
        || lower.contains("pemberitahuan baru")
        || lower.contains("notifikasi baru")
}

pub fn is_excluded_interactive_title(title: &str) -> bool {
    let lower = title.to_ascii_lowercase();
    lower == "windows shell experience host"
        || lower.contains("notification center")
        || lower.contains("action center")
        || lower.contains("quick settings")
        || lower.contains("control center")
        || lower == "calendar"
        || lower.contains("task switching")
        || lower.contains("desktopwindowxaml")
        || lower == "start"
        || lower == "search"
}

pub fn is_within_hw_osd_correlation(now_ms: u64, last_hw_event_ms: u64) -> bool {
    last_hw_event_ms > 0
        && now_ms >= last_hw_event_ms
        && now_ms.saturating_sub(last_hw_event_ms) <= OSD_CORRELATION_WINDOW_MS
}

pub fn is_within_toast_correlation(now_ms: u64, last_toast_event_ms: u64) -> bool {
    last_toast_event_ms > 0
        && now_ms >= last_toast_event_ms
        && now_ms.saturating_sub(last_toast_event_ms) <= TOAST_CORRELATION_WINDOW_MS
}

pub fn is_pending_osd_candidate_eligible(shown_at_ms: u64, now_ms: u64) -> bool {
    shown_at_ms > 0
        && now_ms >= shown_at_ms
        && now_ms.saturating_sub(shown_at_ms) <= OSD_RETROACTIVE_WINDOW_MS
}

fn has_valid_rect(r: RectBounds) -> bool {
    r.right > r.left && r.bottom > r.top
}

pub(super) fn is_offscreen_rect(r: RectBounds) -> bool {
    r.left <= OFFSCREEN_THRESHOLD || r.top <= OFFSCREEN_THRESHOLD
}

pub(super) fn covers_most_of_monitor(win_rect: RectBounds, monitor_rect: RectBounds) -> bool {
    if !has_valid_rect(win_rect) || !has_valid_rect(monitor_rect) {
        return false;
    }
    let win_w = (win_rect.right - win_rect.left) as f64;
    let win_h = (win_rect.bottom - win_rect.top) as f64;
    let mon_w = (monitor_rect.right - monitor_rect.left) as f64;
    let mon_h = (monitor_rect.bottom - monitor_rect.top) as f64;
    win_w >= mon_w * 0.85 && win_h >= mon_h * 0.85
}

pub fn matches_toast_banner_geometry(
    win_rect: RectBounds,
    monitor_rect: RectBounds,
    work_rect: RectBounds,
    scale_factor: f64,
    allow_tall_xaml_canvas: bool,
) -> bool {
    if !has_valid_rect(win_rect) || !has_valid_rect(monitor_rect) || !has_valid_rect(work_rect) {
        return false;
    }
    if covers_most_of_monitor(win_rect, monitor_rect) {
        return false;
    }
    let scale = normalize_scale(scale_factor);
    let logical_w = (win_rect.right - win_rect.left) as f64 / scale;
    let logical_h = (win_rect.bottom - win_rect.top) as f64 / scale;

    if !(TOAST_MIN_WIDTH_LOGICAL..=TOAST_MAX_WIDTH_LOGICAL).contains(&logical_w)
        || logical_h < TOAST_MIN_HEIGHT_LOGICAL
    {
        return false;
    }

    let right_gap_logical = (work_rect.right - win_rect.right) as f64 / scale;
    let bottom_from_work_logical = (work_rect.bottom - win_rect.bottom) as f64 / scale;
    let bottom_overflow_monitor_logical = (win_rect.bottom - monitor_rect.bottom) as f64 / scale;
    if right_gap_logical < -TOAST_EDGE_OVERFLOW_LOGICAL
        || right_gap_logical > TOAST_RIGHT_MARGIN_MAX_LOGICAL
        || bottom_overflow_monitor_logical > TOAST_EDGE_OVERFLOW_LOGICAL
    {
        return false;
    }

    if allow_tall_xaml_canvas {
        return true;
    }

    let monitor_mid_y = monitor_rect.top + (monitor_rect.bottom - monitor_rect.top) / 2;
    logical_h <= TOAST_BANNER_MAX_HEIGHT_LOGICAL
        && bottom_from_work_logical <= TOAST_BOTTOM_OFFSET_MAX_LOGICAL
        && win_rect.top >= monitor_mid_y
}

pub fn matches_hardware_osd_geometry(
    win_rect: RectBounds,
    monitor_rect: RectBounds,
    scale_factor: f64,
) -> bool {
    if !has_valid_rect(win_rect) || !has_valid_rect(monitor_rect) {
        return false;
    }
    let scale = normalize_scale(scale_factor);
    let logical_w = (win_rect.right - win_rect.left) as f64 / scale;
    let logical_h = (win_rect.bottom - win_rect.top) as f64 / scale;

    if !(OSD_MIN_WIDTH_LOGICAL..=OSD_MAX_WIDTH_LOGICAL).contains(&logical_w)
        || !(OSD_MIN_HEIGHT_LOGICAL..=OSD_MAX_HEIGHT_LOGICAL).contains(&logical_h)
    {
        return false;
    }

    let monitor_center_x = (monitor_rect.left + monitor_rect.right) as f64 / 2.0;
    let popup_center_x = (win_rect.left + win_rect.right) as f64 / 2.0;
    let center_offset_logical = (popup_center_x - monitor_center_x).abs() / scale;
    if center_offset_logical > OSD_CENTER_TOLERANCE_LOGICAL {
        return false;
    }

    let bottom_gap_logical = (monitor_rect.bottom - win_rect.bottom) as f64 / scale;
    let lower_third_top = monitor_rect.top + ((monitor_rect.bottom - monitor_rect.top) * 2) / 3;

    (-OSD_BOTTOM_OVERFLOW_LOGICAL..=OSD_BOTTOM_GAP_MAX_LOGICAL).contains(&bottom_gap_logical)
        && win_rect.top >= lower_third_top
}

pub(super) fn has_nontrivial_osd_size(win_rect: RectBounds, scale_factor: f64) -> bool {
    if !has_valid_rect(win_rect) {
        return false;
    }
    let scale = normalize_scale(scale_factor);
    let logical_w = (win_rect.right - win_rect.left) as f64 / scale;
    let logical_h = (win_rect.bottom - win_rect.top) as f64 / scale;
    logical_w >= OSD_NONTRIVIAL_MIN_W_LOGICAL && logical_h >= OSD_NONTRIVIAL_MIN_H_LOGICAL
}

#[allow(clippy::too_many_arguments)]
pub fn classify_flyout_window(
    candidate: &FlyoutWindowCandidate<'_>,
    suppress_native_toasts: bool,
    emergency_restored: bool,
    fullscreen_active: bool,
    now_ms: u64,
    last_hw_event_ms: u64,
    last_toast_event_ms: u64,
) -> FlyoutSuppressionKind {
    classify_flyout_window_with_osd(
        candidate,
        suppress_native_toasts,
        true,
        emergency_restored,
        fullscreen_active,
        now_ms,
        last_hw_event_ms,
        last_toast_event_ms,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn classify_flyout_window_with_osd(
    candidate: &FlyoutWindowCandidate<'_>,
    suppress_native_toasts: bool,
    suppress_hardware_osd: bool,
    emergency_restored: bool,
    fullscreen_active: bool,
    now_ms: u64,
    last_hw_event_ms: u64,
    last_toast_event_ms: u64,
) -> FlyoutSuppressionKind {
    if emergency_restored
        || candidate.is_foreground
        || is_excluded_interactive_title(candidate.title)
    {
        return FlyoutSuppressionKind::None;
    }

    // Never touch already shell-cloaked (DWM_CLOAKED_SHELL=2) or hidden helper HWNDs at rest.
    if candidate.is_cloaked || !candidate.is_visible {
        return FlyoutSuppressionKind::None;
    }

    if suppress_native_toasts
        && is_toast_host_process_and_class(candidate.process_name, candidate.class_name)
    {
        let title_match = is_toast_title(candidate.title)
            && !covers_most_of_monitor(candidate.win_rect, candidate.monitor_rect);
        let allow_tall_canvas =
            candidate.is_no_activate || is_within_toast_correlation(now_ms, last_toast_event_ms);
        let geom_match = !candidate.is_create_event
            && !candidate.shares_foreground_process
            && matches_toast_banner_geometry(
                candidate.win_rect,
                candidate.monitor_rect,
                candidate.work_rect,
                candidate.scale_factor,
                allow_tall_canvas,
            );
        if title_match || geom_match {
            return FlyoutSuppressionKind::NativeToast;
        }
    }

    if suppress_hardware_osd
        && !fullscreen_active
        && !candidate.is_create_event
        && !candidate.shares_foreground_process
        && is_osd_host_process_and_class(candidate.process_name, candidate.class_name)
        && is_within_hw_osd_correlation(now_ms, last_hw_event_ms)
        && has_nontrivial_osd_size(candidate.win_rect, candidate.scale_factor)
        && !covers_most_of_monitor(candidate.win_rect, candidate.monitor_rect)
    {
        let non_activating_topmost = candidate.is_no_activate && candidate.is_topmost;
        let geom_match = matches_hardware_osd_geometry(
            candidate.win_rect,
            candidate.monitor_rect,
            candidate.scale_factor,
        );
        if non_activating_topmost || geom_match {
            return FlyoutSuppressionKind::HardwareOsd;
        }
    }

    FlyoutSuppressionKind::None
}

pub(super) fn should_restore_visibility(
    state: &SuppressedWindowState,
    now_ms: u64,
    current_cloaked: u32,
) -> bool {
    if !state.orig_was_visible {
        return false;
    }
    // `CoreWindow` ("New notification") keeps WS_VISIBLE=true under DWM_CLOAKED_SHELL=2 at rest.
    state.kind == FlyoutSuppressionKind::NativeToast
        || current_cloaked != 0
        || now_ms.saturating_sub(state.suppressed_at_ms) <= 2200
}

#[cfg(test)]
mod tests {
    use super::*;

    const MON_1080: RectBounds = RectBounds {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    const WORK_1080_TASKBAR_VISIBLE: RectBounds = RectBounds {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1020,
    };
    const WORK_1080_AUTOHIDE: RectBounds = RectBounds {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };

    fn base_candidate<'a>(
        process_name: &'a str,
        class_name: &'a str,
        title: &'a str,
        win_rect: RectBounds,
    ) -> FlyoutWindowCandidate<'a> {
        FlyoutWindowCandidate {
            process_name,
            class_name,
            title,
            win_rect,
            monitor_rect: MON_1080,
            work_rect: WORK_1080_AUTOHIDE,
            scale_factor: 1.0,
            is_create_event: false,
            is_visible: true,
            is_cloaked: false,
            is_topmost: true,
            is_no_activate: false,
            is_foreground: false,
            shares_foreground_process: false,
        }
    }

    #[test]
    fn toast_classifier_catches_win11_reused_core_window_and_tall_xaml_canvas() {
        let win11_toast_tall = FlyoutWindowCandidate {
            scale_factor: 1.25,
            ..base_candidate(
                "ShellExperienceHost.exe",
                "Windows.UI.Core.CoreWindow",
                "New notification",
                RectBounds {
                    left: 1425,
                    top: 0,
                    right: 1920,
                    bottom: 1020,
                },
            )
        };
        assert_eq!(
            classify_flyout_window(&win11_toast_tall, true, false, false, 1000, 0, 0),
            FlyoutSuppressionKind::NativeToast
        );

        let win11_toast_cloaked = FlyoutWindowCandidate {
            is_cloaked: true,
            win_rect: RectBounds {
                left: 1425,
                top: 1020,
                right: 1920,
                bottom: 1020,
            },
            ..win11_toast_tall.clone()
        };
        assert_eq!(
            classify_flyout_window(&win11_toast_cloaked, true, false, false, 1000, 0, 0),
            FlyoutSuppressionKind::None
        );

        let mon_150 = RectBounds {
            left: 0,
            top: 0,
            right: 2880,
            bottom: 1620,
        };
        let work_150 = RectBounds {
            left: 0,
            top: 0,
            right: 2880,
            bottom: 1548,
        };
        let localized_toast = FlyoutWindowCandidate {
            monitor_rect: mon_150,
            work_rect: work_150,
            scale_factor: 1.5,
            ..base_candidate(
                "ShellExperienceHost.exe",
                "Xaml_WindowedPopupClass",
                "Pemberitahuan baru",
                RectBounds {
                    left: 2880 - 24 - 546,
                    top: 1548 - 18 - 174,
                    right: 2880 - 24,
                    bottom: 1548 - 18,
                },
            )
        };
        assert_eq!(
            classify_flyout_window(&localized_toast, true, false, false, 1000, 0, 0),
            FlyoutSuppressionKind::NativeToast
        );

        let localized_tall_correlated = FlyoutWindowCandidate {
            scale_factor: 1.25,
            ..base_candidate(
                "ShellExperienceHost.exe",
                "Windows.UI.Core.CoreWindow",
                "Notifikasi",
                RectBounds {
                    left: 1425,
                    top: 100,
                    right: 1920,
                    bottom: 1020,
                },
            )
        };
        assert_eq!(
            classify_flyout_window(
                &localized_tall_correlated,
                true,
                false,
                false,
                1500,
                0,
                1000
            ),
            FlyoutSuppressionKind::NativeToast
        );
    }

    #[test]
    fn toast_classifier_never_blocks_quick_settings_action_center_calendar_or_start_menu() {
        let quick_settings = FlyoutWindowCandidate {
            work_rect: WORK_1080_TASKBAR_VISIBLE,
            is_foreground: true,
            shares_foreground_process: true,
            ..base_candidate(
                "ShellHost.exe",
                "ControlCenterWindow",
                "Quick settings",
                RectBounds {
                    left: 1440,
                    top: 0,
                    right: 1920,
                    bottom: 1020,
                },
            )
        };
        assert_eq!(
            classify_flyout_window(&quick_settings, true, false, false, 1000, 950, 950),
            FlyoutSuppressionKind::None
        );

        let action_center = FlyoutWindowCandidate {
            work_rect: WORK_1080_TASKBAR_VISIBLE,
            is_foreground: true,
            shares_foreground_process: true,
            ..base_candidate(
                "ShellExperienceHost.exe",
                "Windows.UI.Core.CoreWindow",
                "Windows Shell Experience Host",
                RectBounds {
                    left: 1470,
                    top: 0,
                    right: 1920,
                    bottom: 1080,
                },
            )
        };
        assert_eq!(
            classify_flyout_window(&action_center, true, false, false, 1000, 0, 950),
            FlyoutSuppressionKind::None
        );

        let calendar = FlyoutWindowCandidate {
            work_rect: WORK_1080_TASKBAR_VISIBLE,
            is_foreground: true,
            ..base_candidate(
                "ShellExperienceHost.exe",
                "Windows.UI.Core.CoreWindow",
                "Calendar",
                RectBounds {
                    left: 1920 - 16 - 360,
                    top: 1020 - 16 - 420,
                    right: 1920 - 16,
                    bottom: 1020 - 16,
                },
            )
        };
        assert_eq!(
            classify_flyout_window(&calendar, true, false, false, 1000, 0, 0),
            FlyoutSuppressionKind::None
        );

        let start_menu = FlyoutWindowCandidate {
            is_foreground: true,
            ..base_candidate(
                "StartMenuExperienceHost.exe",
                "Windows.UI.Core.CoreWindow",
                "Start",
                RectBounds {
                    left: 640,
                    top: 280,
                    right: 1280,
                    bottom: 1000,
                },
            )
        };
        assert_eq!(
            classify_flyout_window(&start_menu, true, false, false, 1000, 0, 0),
            FlyoutSuppressionKind::None
        );

        let task_switching = FlyoutWindowCandidate {
            is_no_activate: false,
            ..base_candidate(
                "explorer.exe",
                "XamlExplorerHostIslandWindow",
                "Task Switching",
                MON_1080,
            )
        };
        assert_eq!(
            classify_flyout_window(&task_switching, true, false, false, 1050, 1000, 0),
            FlyoutSuppressionKind::None
        );

        let toast = base_candidate(
            "ShellExperienceHost.exe",
            "Windows.UI.Core.CoreWindow",
            "New notification",
            RectBounds {
                left: 1540,
                top: 900,
                right: 1904,
                bottom: 1016,
            },
        );
        assert_eq!(
            classify_flyout_window(&toast, false, false, false, 1000, 0, 0),
            FlyoutSuppressionKind::None
        );
        assert_eq!(
            classify_flyout_window(&toast, true, true, false, 1000, 0, 0),
            FlyoutSuppressionKind::None
        );
    }

    #[test]
    fn osd_classifier_catches_win11_xaml_explorer_island_within_700ms_and_rejects_noise() {
        let win11_osd = FlyoutWindowCandidate {
            scale_factor: 1.25,
            is_no_activate: true,
            is_topmost: true,
            ..base_candidate(
                "explorer.exe",
                "XamlExplorerHostIslandWindow",
                "",
                RectBounds {
                    left: 814,
                    top: 1003,
                    right: 1106,
                    bottom: 1080,
                },
            )
        };
        assert_eq!(
            classify_flyout_window(&win11_osd, true, false, false, 1700, 1000, 0),
            FlyoutSuppressionKind::HardwareOsd
        );
        assert_eq!(
            classify_flyout_window(&win11_osd, true, false, false, 1701, 1000, 0),
            FlyoutSuppressionKind::None
        );

        let large_canvas_osd = FlyoutWindowCandidate {
            is_no_activate: true,
            is_topmost: true,
            ..base_candidate(
                "ShellHost.exe",
                "Xaml_WindowedPopupClass",
                "",
                RectBounds {
                    left: 750,
                    top: 840,
                    right: 1170,
                    bottom: 1040,
                },
            )
        };
        assert_eq!(
            classify_flyout_window(&large_canvas_osd, false, false, false, 1200, 1000, 0),
            FlyoutSuppressionKind::HardwareOsd
        );

        let osd_125 = FlyoutWindowCandidate {
            scale_factor: 1.25,
            ..base_candidate(
                "explorer.exe",
                "TopLevelWindowForOverflowXamlIsland",
                "",
                RectBounds {
                    left: 960 - 137,
                    top: 1080 - 80 - 70,
                    right: 960 + 138,
                    bottom: 1080 - 80,
                },
            )
        };
        assert_eq!(
            classify_flyout_window(&osd_125, true, false, false, 1100, 1000, 0),
            FlyoutSuppressionKind::HardwareOsd
        );

        let base_non_noact = base_candidate(
            "ShellHost.exe",
            "Xaml_WindowedPopupClass",
            "PopupHost",
            RectBounds {
                left: 1600,
                top: 960,
                right: 1840,
                bottom: 1016,
            },
        );
        assert_eq!(
            classify_flyout_window(&base_non_noact, true, false, false, 1050, 1000, 0),
            FlyoutSuppressionKind::None
        );

        let mid_screen = FlyoutWindowCandidate {
            win_rect: RectBounds {
                left: 860,
                top: 500,
                right: 1060,
                bottom: 552,
            },
            ..base_non_noact.clone()
        };
        assert_eq!(
            classify_flyout_window(&mid_screen, true, false, false, 1050, 1000, 0),
            FlyoutSuppressionKind::None
        );

        let oversized = FlyoutWindowCandidate {
            win_rect: RectBounds {
                left: 770,
                top: 880,
                right: 1150,
                bottom: 1020,
            },
            ..base_non_noact
        };
        assert_eq!(
            classify_flyout_window(&oversized, true, false, false, 1050, 1000, 0),
            FlyoutSuppressionKind::None
        );

        assert_eq!(
            classify_flyout_window(&win11_osd, true, false, true, 1050, 1000, 0),
            FlyoutSuppressionKind::None
        );
        assert_eq!(
            classify_flyout_window(&win11_osd, true, true, false, 1050, 1000, 0),
            FlyoutSuppressionKind::None
        );
        assert_eq!(
            classify_flyout_window_with_osd(&win11_osd, true, false, false, false, 1050, 1000, 0),
            FlyoutSuppressionKind::None
        );
    }

    #[test]
    fn visibility_restore_logic_handles_native_toast_and_expired_osd() {
        let toast_state = SuppressedWindowState {
            kind: FlyoutSuppressionKind::NativeToast,
            orig_left: 1425,
            orig_top: 870,
            orig_was_visible: true,
            suppressed_at_ms: 1000,
        };
        assert!(should_restore_visibility(&toast_state, 600_000, 2));
        assert!(should_restore_visibility(&toast_state, 600_000, 0));

        let osd_state = SuppressedWindowState {
            kind: FlyoutSuppressionKind::HardwareOsd,
            orig_left: 814,
            orig_top: 1003,
            orig_was_visible: true,
            suppressed_at_ms: 1000,
        };
        assert!(should_restore_visibility(&osd_state, 2000, 0));
        assert!(!should_restore_visibility(&osd_state, 10_000, 0));
    }

    #[test]
    fn pending_osd_retroactive_window_expires_after_350ms() {
        assert!(is_pending_osd_candidate_eligible(1000, 1000));
        assert!(is_pending_osd_candidate_eligible(1000, 1350));
        assert!(!is_pending_osd_candidate_eligible(1000, 1351));
        assert!(!is_pending_osd_candidate_eligible(0, 100));
    }
}
