use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};

use tauri::{AppHandle, Manager};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_19, ICoreWebView2_3, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
};
use webview2_com::TrySuspendCompletedHandler;
use windows_core_wv2::Interface;

use crate::os::window_pos::OverlayHwndMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum WebViewMemoryTarget {
    Low = 1,
    Normal = 2,
}

struct WindowMemoryState {
    last_target: AtomicU8,
    controller_hidden: AtomicBool,
    suspend_requested: AtomicBool,
    lifecycle_gen: AtomicU64,
}

impl WindowMemoryState {
    const fn new() -> Self {
        Self {
            last_target: AtomicU8::new(0),
            controller_hidden: AtomicBool::new(false),
            suspend_requested: AtomicBool::new(false),
            lifecycle_gen: AtomicU64::new(0),
        }
    }
}

static TOP_PILL_MEM: WindowMemoryState = WindowMemoryState::new();
static BOTTOM_DOCK_MEM: WindowMemoryState = WindowMemoryState::new();

fn state_for_label(label: &str) -> Option<&'static WindowMemoryState> {
    match label {
        "top-pill" => Some(&TOP_PILL_MEM),
        "bottom-dock" => Some(&BOTTOM_DOCK_MEM),
        _ => None,
    }
}

/// Resolves whether a WebView2 window should request `Normal` or `Low` memory target.
pub fn resolve_webview_memory_target(
    is_interactive_visible: bool,
    is_active_overlay: bool,
) -> WebViewMemoryTarget {
    if is_interactive_visible && is_active_overlay {
        WebViewMemoryTarget::Normal
    } else {
        WebViewMemoryTarget::Low
    }
}

/// Determines whether a WebView2 renderer can be safely suspended via `ICoreWebView2_3::TrySuspend`.
/// Only hidden HWNDs (`ExclusiveHidden` or `suppressed`) suspend; `EdgeIndicatorClickThrough`
/// keeps its controller visible to render the 4px edge indicator and uses `WebViewMemoryTarget::Low`.
pub fn should_suspend_webview(hwnd_mode: OverlayHwndMode, is_suppressed: bool) -> bool {
    is_suppressed || hwnd_mode == OverlayHwndMode::ExclusiveHidden
}

/// Updates `ICoreWebView2_19::SetMemoryUsageTargetLevel` when the requested level changes.
/// Gracefully no-ops if the installed WebView2 Runtime does not expose `ICoreWebView2_19`.
pub fn set_memory_usage_target(app: &AppHandle, label: &str, target: WebViewMemoryTarget) {
    let Some(mem_state) = state_for_label(label) else {
        return;
    };
    if mem_state.last_target.swap(target as u8, Ordering::AcqRel) == target as u8 {
        return;
    }
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let com_level = match target {
        WebViewMemoryTarget::Low => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        WebViewMemoryTarget::Normal => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    let win_label = label.to_string();
    let _ = window.with_webview(move |wv| unsafe {
        let Ok(core) = wv.controller().CoreWebView2() else {
            return;
        };
        let Ok(wv19) = core.cast::<ICoreWebView2_19>() else {
            return;
        };
        if let Err(err) = wv19.SetMemoryUsageTargetLevel(com_level) {
            tracing::debug!(
                target: "limzshell::webview_memory",
                "SetMemoryUsageTargetLevel failed for {win_label}: {err}"
            );
        }
    });
}

/// Resumes a suspended/hidden WebView2 deterministically on the UI thread before showing or peeking.
pub fn resume_webview(app: &AppHandle, label: &str) {
    let Some(mem_state) = state_for_label(label) else {
        return;
    };
    mem_state.lifecycle_gen.fetch_add(1, Ordering::SeqCst);
    let was_suspended = mem_state.suspend_requested.swap(false, Ordering::AcqRel);
    let was_hidden = mem_state.controller_hidden.swap(false, Ordering::AcqRel);
    if !was_suspended && !was_hidden {
        return;
    }
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let win_label = label.to_string();
    let _ = window.with_webview(move |wv| unsafe {
        let controller = wv.controller();
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                if let Err(err) = wv3.Resume() {
                    tracing::debug!(
                        target: "limzshell::webview_memory",
                        "Resume failed for {win_label}: {err}"
                    );
                }
            }
        }
        if let Err(err) = controller.SetIsVisible(true) {
            tracing::debug!(
                target: "limzshell::webview_memory",
                "SetIsVisible(true) failed for {win_label}: {err}"
            );
        }
    });
}

/// Suspends a hidden or suppressed WebView2 via `SetIsVisible(false)` + `ICoreWebView2_3::TrySuspend`
/// while keeping its native HWND alive for `WM_POWERBROADCAST` / display notifications.
pub fn try_suspend_webview(app: &AppHandle, label: &str) {
    let Some(mem_state) = state_for_label(label) else {
        return;
    };
    if mem_state.suspend_requested.swap(true, Ordering::AcqRel) {
        return;
    }
    mem_state.controller_hidden.store(true, Ordering::Release);
    let expected_gen = mem_state.lifecycle_gen.load(Ordering::SeqCst);
    set_memory_usage_target(app, label, WebViewMemoryTarget::Low);

    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let win_label = label.to_string();
    let _ = window.with_webview(move |wv| unsafe {
        if mem_state.lifecycle_gen.load(Ordering::SeqCst) != expected_gen
            || !mem_state.suspend_requested.load(Ordering::Acquire)
        {
            return;
        }
        let controller = wv.controller();
        // WebView2 requires IsVisible = FALSE before TrySuspend, otherwise it fails with ERROR_INVALID_STATE.
        if let Err(err) = controller.SetIsVisible(false) {
            mem_state.controller_hidden.store(false, Ordering::Release);
            mem_state.suspend_requested.store(false, Ordering::Release);
            tracing::debug!(
                target: "limzshell::webview_memory",
                "SetIsVisible(false) failed for {win_label}: {err}"
            );
            return;
        }
        let Ok(core) = controller.CoreWebView2() else {
            return;
        };
        let Ok(wv3) = core.cast::<ICoreWebView2_3>() else {
            return;
        };
        let wv3_for_cb = wv3.clone();
        let controller_for_cb = controller.clone();
        let cb_label = win_label.clone();
        let handler = TrySuspendCompletedHandler::create(Box::new(move |hr, succeeded| {
            // If Resume() raced while TrySuspend was in flight, immediately restore visibility and resume.
            if mem_state.lifecycle_gen.load(Ordering::SeqCst) != expected_gen
                || !mem_state.suspend_requested.load(Ordering::Acquire)
            {
                let _ = wv3_for_cb.Resume();
                let _ = controller_for_cb.SetIsVisible(true);
                return Ok(());
            }
            if hr.is_err() || !succeeded {
                mem_state.suspend_requested.store(false, Ordering::Release);
                tracing::debug!(
                    target: "limzshell::webview_memory",
                    "TrySuspend declined for {cb_label}: hr={hr:?} succeeded={succeeded}"
                );
            }
            Ok(())
        }));
        if let Err(err) = wv3.TrySuspend(&handler) {
            mem_state.suspend_requested.store(false, Ordering::Release);
            tracing::debug!(
                target: "limzshell::webview_memory",
                "TrySuspend call failed for {win_label}: {err}"
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_webview_memory_target_uses_normal_only_when_visible_and_active() {
        assert_eq!(
            resolve_webview_memory_target(true, true),
            WebViewMemoryTarget::Normal
        );
        assert_eq!(
            resolve_webview_memory_target(true, false),
            WebViewMemoryTarget::Low
        );
        assert_eq!(
            resolve_webview_memory_target(false, true),
            WebViewMemoryTarget::Low
        );
        assert_eq!(
            resolve_webview_memory_target(false, false),
            WebViewMemoryTarget::Low
        );
    }

    #[test]
    fn should_suspend_webview_covers_suppressed_and_exclusive_hidden_only() {
        // Top Pill suppressed in top-floating-split must suspend while keeping HWND alive.
        assert!(should_suspend_webview(
            OverlayHwndMode::ExclusiveHidden,
            true
        ));
        // Exclusive fullscreen or hidden Top Pill suspends.
        assert!(should_suspend_webview(
            OverlayHwndMode::ExclusiveHidden,
            false
        ));
        // EdgeIndicatorClickThrough stays visible to paint the 4px indicator (uses Low memory target instead).
        assert!(!should_suspend_webview(
            OverlayHwndMode::EdgeIndicatorClickThrough,
            false
        ));
        // Resting or peeking visible window stays awake (uses Low/Normal memory target instead of suspend).
        assert!(!should_suspend_webview(
            OverlayHwndMode::InteractiveVisible,
            false
        ));
    }
}
