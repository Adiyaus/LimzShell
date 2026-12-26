use std::collections::HashMap;
use std::ffi::c_void;
use std::fs;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_CLOAK, DWMWA_CLOAKED,
};
use windows::Win32::Graphics::Gdi::{
    CreateRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromWindow, SetWindowRgn, HRGN,
    MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Threading::{
    GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowExW, GetClassNameW, GetForegroundWindow, GetMessageW,
    GetWindowLongW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
    IsWindow, IsWindowVisible, KillTimer, PeekMessageW, PostThreadMessageW, SetTimer, SetWindowPos,
    ShowWindowAsync, TranslateMessage, CHILDID_SELF, EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY,
    EVENT_OBJECT_HIDE, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_SHOW, GWL_EXSTYLE, MSG,
    OBJID_WINDOW, PM_NOREMOVE, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    SW_HIDE, SW_SHOWNA, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WM_QUIT, WM_TIMER,
    WS_EX_NOACTIVATE, WS_EX_TOPMOST,
};

use super::matcher::{
    classify_flyout_window_with_osd, covers_most_of_monitor, has_nontrivial_osd_size,
    is_candidate_flyout_class, is_excluded_interactive_title, is_offscreen_rect,
    is_osd_host_process_and_class, is_pending_osd_candidate_eligible,
    is_toast_host_process_and_class, is_within_hw_osd_correlation, matches_hardware_osd_geometry,
    should_restore_visibility, FlyoutSuppressionKind, FlyoutWindowCandidate, RectBounds,
    SuppressedWindowState, OFFSCREEN_COORDINATE, OFFSCREEN_THRESHOLD,
};

struct HandleGuard(HANDLE);

impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

fn read_window_title(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len as usize) + 1];
    let read_len = unsafe { GetWindowTextW(hwnd, &mut buf) };
    if read_len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..read_len as usize])
}

fn resolve_process_exe_path(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? };
    let _guard = HandleGuard(handle);
    let mut buf = vec![0u16; 1024];
    let mut size = buf.len() as u32;
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok()
    };
    if !ok || size == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..size as usize]))
}

#[link(name = "user32")]
extern "system" {
    fn GetDpiForWindow(hwnd: HWND) -> u32;
}

const WM_APP_TRIGGER_SWEEP: u32 = WM_APP + 1;
const EVENT_OBJECT_CLOAKED: u32 = 0x8017;
const EVENT_OBJECT_UNCLOAKED: u32 = 0x8018;
const ACTIVE_SWEEP_DURATION_MS: u64 = 750;
const ACTIVE_SWEEP_INTERVAL_MS: u32 = 45;

#[derive(Debug, Clone, Copy)]
struct PendingOsdCandidate {
    hwnd_raw: isize,
    shown_at_ms: u64,
}

static MONOTONIC_EPOCH: OnceLock<Instant> = OnceLock::new();
static CLOAK_STARTED: AtomicBool = AtomicBool::new(false);
static CLOAK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static TOAST_SUPPRESSION_ENABLED: AtomicBool = AtomicBool::new(true);
static HARDWARE_OSD_SUPPRESSION_ENABLED: AtomicBool = AtomicBool::new(true);
static EMERGENCY_RESTORED: AtomicBool = AtomicBool::new(false);
static FULLSCREEN_ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_HW_OSD_EVENT_MS: AtomicU64 = AtomicU64::new(0);
static LAST_TOAST_EVENT_MS: AtomicU64 = AtomicU64::new(0);
static SWEEP_DEADLINE_MS: AtomicU64 = AtomicU64::new(0);
static SWEEP_TIMER_ID: AtomicUsize = AtomicUsize::new(0);
static CLOAKED_COUNT: AtomicUsize = AtomicUsize::new(0);
static HAS_PENDING_OSD: AtomicBool = AtomicBool::new(false);

static SUPPRESSED_HWNDS: OnceLock<Mutex<HashMap<isize, SuppressedWindowState>>> = OnceLock::new();
static PENDING_OSD_CANDIDATE: OnceLock<Mutex<Option<PendingOsdCandidate>>> = OnceLock::new();

fn monotonic_ms() -> u64 {
    let origin = MONOTONIC_EPOCH.get_or_init(Instant::now);
    (origin.elapsed().as_millis() as u64).saturating_add(1)
}

fn suppressed_map() -> &'static Mutex<HashMap<isize, SuppressedWindowState>> {
    SUPPRESSED_HWNDS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn pending_osd_cell() -> &'static Mutex<Option<PendingOsdCandidate>> {
    PENDING_OSD_CANDIDATE.get_or_init(|| Mutex::new(None))
}

fn read_window_class(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn read_process_id_and_name(hwnd: HWND) -> Option<(u32, String)> {
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 || pid == std::process::id() {
        return None;
    }
    let exe_path = resolve_process_exe_path(pid)?;
    let name = Path::new(&exe_path)
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_string)?;
    Some((pid, name))
}

fn read_dwm_cloaked(hwnd: HWND) -> u32 {
    let mut cloaked: u32 = 0;
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        )
    };
    if hr.is_ok() {
        cloaked
    } else {
        0
    }
}

fn read_window_geometry(hwnd: HWND) -> Option<(RectBounds, RectBounds, RectBounds, f64)> {
    let mut win_rect = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut win_rect) }.ok()?;

    let hmon = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if !unsafe { GetMonitorInfoW(hmon, &mut info).as_bool() } {
        return None;
    }

    let dpi = unsafe { GetDpiForWindow(hwnd) };
    let scale = if dpi >= 96 { dpi as f64 / 96.0 } else { 1.0 };
    Some((
        win_rect.into(),
        info.rcMonitor.into(),
        info.rcWork.into(),
        scale,
    ))
}

fn set_dwm_cloak(hwnd: HWND, cloaked: bool) {
    let val: u32 = if cloaked { 1 } else { 0 };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            (&val as *const u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        );
    }
}

fn apply_suppression_ops(hwnd: HWND) {
    // Windows forbids cross-process DWMWA_CLOAK (E_INVALIDARG), so pair best-effort DWM cloak
    // with an empty window region, offscreen SWP_ASYNCWINDOWPOS, and async SW_HIDE.
    unsafe {
        let empty_rgn = CreateRectRgn(0, 0, 0, 0);
        if !empty_rgn.is_invalid() && SetWindowRgn(hwnd, empty_rgn, true) == 0 {
            let _ = DeleteObject(empty_rgn);
        }
        set_dwm_cloak(hwnd, true);
        let _ = SetWindowPos(
            hwnd,
            HWND::default(),
            OFFSCREEN_COORDINATE,
            OFFSCREEN_COORDINATE,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
        let _ = ShowWindowAsync(hwnd, SW_HIDE);
    }
}

pub fn cloaked_flyout_state_path() -> Option<PathBuf> {
    let local_app_data = std::env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(local_app_data)
            .join("LimzShell")
            .join("cloaked-flyouts.state"),
    )
}

fn persist_suppressed_state_snapshot(snapshot: &[(isize, SuppressedWindowState)]) {
    let Some(path) = cloaked_flyout_state_path() else {
        return;
    };
    if snapshot.is_empty() {
        let _ = fs::remove_file(&path);
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut content = String::new();
    for &(hwnd_raw, state) in snapshot {
        let vis = if state.orig_was_visible { 1 } else { 0 };
        let is_toast = if state.kind == FlyoutSuppressionKind::NativeToast {
            1
        } else {
            0
        };
        content.push_str(&format!(
            "{hwnd_raw},{},{},{vis},{is_toast}\n",
            state.orig_left, state.orig_top
        ));
    }
    let tmp_path = path.with_extension("state.tmp");
    if fs::write(&tmp_path, &content).is_ok() && fs::rename(&tmp_path, &path).is_ok() {
        return;
    }
    let _ = fs::remove_file(&tmp_path);
    let _ = fs::write(&path, &content);
}

fn suppress_and_track_hwnd(
    hwnd: HWND,
    kind: FlyoutSuppressionKind,
    win_rect: RectBounds,
    orig_was_visible: bool,
    now_ms: u64,
) {
    let raw = hwnd.0 as isize;
    let snapshot: Option<Vec<(isize, SuppressedWindowState)>> =
        suppressed_map().lock().ok().map(|mut guard| {
            guard.entry(raw).or_insert(SuppressedWindowState {
                kind,
                orig_left: win_rect.left,
                orig_top: win_rect.top,
                orig_was_visible,
                suppressed_at_ms: now_ms,
            });
            if let Some(entry) = guard.get_mut(&raw) {
                entry.kind = kind;
                entry.suppressed_at_ms = now_ms;
            }
            CLOAKED_COUNT.store(guard.len(), Ordering::Release);
            guard.iter().map(|(&k, &v)| (k, v)).collect()
        });
    if let Some(ref entries) = snapshot {
        persist_suppressed_state_snapshot(entries);
    }
    apply_suppression_ops(hwnd);
}

fn restore_hwnd_state(hwnd: HWND, state: SuppressedWindowState, now_ms: u64) {
    if !unsafe { IsWindow(hwnd).as_bool() } {
        return;
    }
    unsafe {
        let _ = SetWindowRgn(hwnd, HRGN::default(), true);
        if state.orig_left > OFFSCREEN_THRESHOLD && state.orig_top > OFFSCREEN_THRESHOLD {
            let _ = SetWindowPos(
                hwnd,
                HWND::default(),
                state.orig_left,
                state.orig_top,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            );
        }
        set_dwm_cloak(hwnd, false);
        let current_cloaked = read_dwm_cloaked(hwnd);
        if should_restore_visibility(&state, now_ms, current_cloaked) {
            let _ = ShowWindowAsync(hwnd, SW_SHOWNA);
        }
    }
}

fn restore_tracked_hwnd(hwnd: HWND) {
    let raw = hwnd.0 as isize;
    let mut snapshot: Option<Vec<(isize, SuppressedWindowState)>> = None;
    let removed = suppressed_map().lock().ok().and_then(|mut guard| {
        let entry = guard.remove(&raw);
        CLOAKED_COUNT.store(guard.len(), Ordering::Release);
        if entry.is_some() {
            snapshot = Some(guard.iter().map(|(&k, &v)| (k, v)).collect());
        }
        entry
    });
    if let Some(ref entries) = snapshot {
        persist_suppressed_state_snapshot(entries);
    }
    if let Some(state) = removed {
        restore_hwnd_state(hwnd, state, monotonic_ms());
    }
}

fn forget_cloaked_hwnd(raw: isize) {
    if CLOAKED_COUNT.load(Ordering::Acquire) > 0 {
        let snapshot: Option<Vec<(isize, SuppressedWindowState)>> =
            suppressed_map().lock().ok().and_then(|mut guard| {
                let removed = guard.remove(&raw);
                CLOAKED_COUNT.store(guard.len(), Ordering::Release);
                removed.map(|_| guard.iter().map(|(&k, &v)| (k, v)).collect())
            });
        if let Some(ref entries) = snapshot {
            persist_suppressed_state_snapshot(entries);
        }
    }
    if HAS_PENDING_OSD.load(Ordering::Acquire) {
        if let Ok(mut guard) = pending_osd_cell().lock() {
            if guard.is_some_and(|p| p.hwnd_raw == raw) {
                *guard = None;
                HAS_PENDING_OSD.store(false, Ordering::Release);
            }
        }
    }
}

fn restore_cloaked_matching(filter: impl Fn(FlyoutSuppressionKind) -> bool) {
    let mut snapshot: Option<Vec<(isize, SuppressedWindowState)>> = None;
    let to_restore: Vec<(isize, SuppressedWindowState)> =
        if let Ok(mut guard) = suppressed_map().lock() {
            let matched: Vec<(isize, SuppressedWindowState)> = guard
                .iter()
                .filter_map(|(&hwnd, &state)| {
                    if filter(state.kind) {
                        Some((hwnd, state))
                    } else {
                        None
                    }
                })
                .collect();
            for (hwnd, _) in &matched {
                guard.remove(hwnd);
            }
            CLOAKED_COUNT.store(guard.len(), Ordering::Release);
            if !matched.is_empty() {
                snapshot = Some(guard.iter().map(|(&k, &v)| (k, v)).collect());
            }
            matched
        } else {
            Vec::new()
        };

    if let Some(ref entries) = snapshot {
        persist_suppressed_state_snapshot(entries);
    }
    let now_ms = monotonic_ms();
    for (raw, state) in to_restore {
        restore_hwnd_state(HWND(raw as *mut c_void), state, now_ms);
    }
}

pub fn restore_all_cloaked_windows() {
    if let Ok(mut pending) = pending_osd_cell().lock() {
        *pending = None;
        HAS_PENDING_OSD.store(false, Ordering::Release);
    }
    restore_cloaked_matching(|_| true);
}

pub fn set_toast_suppression_enabled(enabled: bool) {
    let prev = TOAST_SUPPRESSION_ENABLED.swap(enabled, Ordering::AcqRel);
    if prev && !enabled {
        restore_cloaked_matching(|k| k == FlyoutSuppressionKind::NativeToast);
    } else if !prev && enabled {
        LAST_TOAST_EVENT_MS.store(monotonic_ms(), Ordering::Release);
        post_sweep_trigger();
    }
}

pub fn set_hardware_osd_suppression_enabled(enabled: bool) {
    let prev = HARDWARE_OSD_SUPPRESSION_ENABLED.swap(enabled, Ordering::AcqRel);
    if prev && !enabled {
        if let Ok(mut pending) = pending_osd_cell().lock() {
            *pending = None;
            HAS_PENDING_OSD.store(false, Ordering::Release);
        }
        restore_cloaked_matching(|k| k == FlyoutSuppressionKind::HardwareOsd);
    }
}

pub fn set_emergency_restored(restored: bool) {
    EMERGENCY_RESTORED.store(restored, Ordering::Release);
    if restored {
        restore_all_cloaked_windows();
    }
}

pub fn set_fullscreen_active(active: bool) {
    let prev = FULLSCREEN_ACTIVE.swap(active, Ordering::AcqRel);
    if !prev && active {
        restore_cloaked_matching(|k| k == FlyoutSuppressionKind::HardwareOsd);
    }
}

fn post_sweep_trigger() {
    let tid = CLOAK_THREAD_ID.load(Ordering::Acquire);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_APP_TRIGGER_SWEEP, WPARAM(0), LPARAM(0));
        }
    }
}

/// Lock-free atomic timestamp update for `WH_KEYBOARD_LL` volume key detection.
pub fn record_hardware_osd_trigger_lock_free() {
    LAST_HW_OSD_EVENT_MS.store(monotonic_ms(), Ordering::Release);
}

/// Updates the 700ms OSD correlation timestamp and triggers the active sweep & retroactive check.
pub fn record_hardware_osd_trigger() {
    if !HARDWARE_OSD_SUPPRESSION_ENABLED.load(Ordering::Acquire)
        || EMERGENCY_RESTORED.load(Ordering::Acquire)
    {
        return;
    }
    let now_ms = monotonic_ms();
    LAST_HW_OSD_EVENT_MS.store(now_ms, Ordering::Release);
    SWEEP_DEADLINE_MS.store(
        now_ms.saturating_add(ACTIVE_SWEEP_DURATION_MS),
        Ordering::Release,
    );
    post_sweep_trigger();
}

/// Updates the toast arrival correlation timestamp and triggers the short active sweep.
pub fn record_toast_arrived_trigger() {
    if !TOAST_SUPPRESSION_ENABLED.load(Ordering::Acquire)
        || EMERGENCY_RESTORED.load(Ordering::Acquire)
    {
        return;
    }
    let now_ms = monotonic_ms();
    LAST_TOAST_EVENT_MS.store(now_ms, Ordering::Release);
    SWEEP_DEADLINE_MS.store(
        now_ms.saturating_add(ACTIVE_SWEEP_DURATION_MS),
        Ordering::Release,
    );
    post_sweep_trigger();
}

fn extend_sweep_on_cloak_thread(now_ms: u64) {
    let deadline = now_ms.saturating_add(ACTIVE_SWEEP_DURATION_MS);
    let prev = SWEEP_DEADLINE_MS.load(Ordering::Acquire);
    if deadline > prev {
        SWEEP_DEADLINE_MS.store(deadline, Ordering::Release);
    }
    if SWEEP_TIMER_ID.load(Ordering::Acquire) == 0 {
        let timer_id = unsafe { SetTimer(None, 0, ACTIVE_SWEEP_INTERVAL_MS, None) };
        if timer_id != 0 {
            SWEEP_TIMER_ID.store(timer_id, Ordering::Release);
        }
    }
}

fn stop_sweep_timer_if_expired(now_ms: u64) {
    let deadline = SWEEP_DEADLINE_MS.load(Ordering::Acquire);
    if now_ms < deadline {
        return;
    }
    let timer_id = SWEEP_TIMER_ID.swap(0, Ordering::AcqRel);
    if timer_id != 0 {
        unsafe {
            let _ = KillTimer(None, timer_id);
        }
    }
}

fn evaluate_and_apply_hwnd(hwnd: HWND, event_code: u32, start_sweep_on_suppress: bool) {
    if hwnd.0.is_null() || !unsafe { IsWindow(hwnd).as_bool() } {
        return;
    }

    let class_name = read_window_class(hwnd);
    if !is_candidate_flyout_class(&class_name) {
        return;
    }

    let Some((pid, process_name)) = read_process_id_and_name(hwnd) else {
        return;
    };
    if !is_toast_host_process_and_class(&process_name, &class_name)
        && !is_osd_host_process_and_class(&process_name, &class_name)
    {
        return;
    }

    let now_ms = monotonic_ms();
    let toast_enabled = TOAST_SUPPRESSION_ENABLED.load(Ordering::Acquire);
    let osd_enabled = HARDWARE_OSD_SUPPRESSION_ENABLED.load(Ordering::Acquire);
    let emergency_restored = EMERGENCY_RESTORED.load(Ordering::Acquire);
    let fullscreen_active = FULLSCREEN_ACTIVE.load(Ordering::Acquire);
    let last_hw_ms = LAST_HW_OSD_EVENT_MS.load(Ordering::Acquire);
    let last_toast_ms = LAST_TOAST_EVENT_MS.load(Ordering::Acquire);
    let osd_window_active =
        osd_enabled && !fullscreen_active && is_within_hw_osd_correlation(now_ms, last_hw_ms);

    let fg_hwnd = unsafe { GetForegroundWindow() };
    let mut fg_pid = 0u32;
    if !fg_hwnd.0.is_null() {
        unsafe {
            GetWindowThreadProcessId(fg_hwnd, Some(&mut fg_pid));
        }
    }
    let is_foreground = fg_hwnd == hwnd;
    let shares_foreground_process = fg_pid != 0 && fg_pid == pid;

    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    let is_topmost = (ex_style & WS_EX_TOPMOST.0) != 0;
    let is_no_activate = (ex_style & WS_EX_NOACTIVATE.0) != 0;
    let is_visible = unsafe { IsWindowVisible(hwnd).as_bool() };
    let cloaked_val = read_dwm_cloaked(hwnd);
    let is_cloaked = cloaked_val != 0;
    let title = read_window_title(hwnd);
    let (win_rect, monitor_rect, work_rect, scale_factor) = read_window_geometry(hwnd).unwrap_or((
        RectBounds {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        RectBounds {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        RectBounds {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        1.0,
    ));

    let raw = hwnd.0 as isize;
    let tracked_state = suppressed_map()
        .lock()
        .ok()
        .and_then(|guard| guard.get(&raw).copied());

    if let Some(state) = tracked_state {
        let should_keep_suppressed = match state.kind {
            FlyoutSuppressionKind::NativeToast => {
                !emergency_restored
                    && toast_enabled
                    && !is_foreground
                    && !is_excluded_interactive_title(&title)
            }
            FlyoutSuppressionKind::HardwareOsd => {
                !emergency_restored
                    && osd_enabled
                    && !fullscreen_active
                    && !is_foreground
                    && !shares_foreground_process
                    && !is_excluded_interactive_title(&title)
                    && (osd_window_active || now_ms.saturating_sub(state.suppressed_at_ms) <= 2500)
            }
            FlyoutSuppressionKind::None => false,
        };

        if !should_keep_suppressed {
            restore_tracked_hwnd(hwnd);
            return;
        }

        // Re-enforce immediately if compositor uncloaks, shows, or moves the reused HWND on-screen.
        let needs_reenforce = !is_cloaked
            && (is_visible || !is_offscreen_rect(win_rect) || event_code == EVENT_OBJECT_UNCLOAKED);
        if needs_reenforce {
            if let Ok(mut guard) = suppressed_map().lock() {
                if let Some(entry) = guard.get_mut(&raw) {
                    entry.suppressed_at_ms = now_ms;
                }
            }
            apply_suppression_ops(hwnd);
            if start_sweep_on_suppress {
                extend_sweep_on_cloak_thread(now_ms);
            }
        }
        return;
    }

    if is_offscreen_rect(win_rect)
        || (emergency_restored && CLOAKED_COUNT.load(Ordering::Acquire) == 0)
    {
        return;
    }

    let is_create_event = event_code == EVENT_OBJECT_CREATE;
    let candidate = FlyoutWindowCandidate {
        process_name: &process_name,
        class_name: &class_name,
        title: &title,
        win_rect,
        monitor_rect,
        work_rect,
        scale_factor,
        is_create_event,
        is_visible,
        is_cloaked,
        is_topmost,
        is_no_activate,
        is_foreground,
        shares_foreground_process,
    };

    let decision = classify_flyout_window_with_osd(
        &candidate,
        toast_enabled,
        osd_enabled,
        emergency_restored,
        fullscreen_active,
        now_ms,
        last_hw_ms,
        last_toast_ms,
    );

    match decision {
        FlyoutSuppressionKind::NativeToast | FlyoutSuppressionKind::HardwareOsd => {
            suppress_and_track_hwnd(hwnd, decision, win_rect, is_visible, now_ms);
            if start_sweep_on_suppress {
                extend_sweep_on_cloak_thread(now_ms);
            }
        }
        FlyoutSuppressionKind::None => {
            if osd_enabled
                && !is_create_event
                && !emergency_restored
                && !fullscreen_active
                && !osd_window_active
                && is_visible
                && !is_cloaked
                && !is_foreground
                && !shares_foreground_process
                && !is_excluded_interactive_title(&title)
                && is_osd_host_process_and_class(&process_name, &class_name)
                && has_nontrivial_osd_size(win_rect, scale_factor)
                && !covers_most_of_monitor(win_rect, monitor_rect)
                && ((is_no_activate && is_topmost)
                    || matches_hardware_osd_geometry(win_rect, monitor_rect, scale_factor))
            {
                if let Ok(mut guard) = pending_osd_cell().lock() {
                    *guard = Some(PendingOsdCandidate {
                        hwnd_raw: raw,
                        shown_at_ms: now_ms,
                    });
                    HAS_PENDING_OSD.store(true, Ordering::Release);
                }
            }
        }
    }
}

fn check_and_cloak_pending_osd() {
    let candidate = if let Ok(mut guard) = pending_osd_cell().lock() {
        let taken = guard.take();
        HAS_PENDING_OSD.store(false, Ordering::Release);
        taken
    } else {
        None
    };

    let Some(pending) = candidate else {
        return;
    };
    let now_ms = monotonic_ms();
    if !is_pending_osd_candidate_eligible(pending.shown_at_ms, now_ms)
        || !HARDWARE_OSD_SUPPRESSION_ENABLED.load(Ordering::Acquire)
        || EMERGENCY_RESTORED.load(Ordering::Acquire)
        || FULLSCREEN_ACTIVE.load(Ordering::Acquire)
    {
        return;
    }

    evaluate_and_apply_hwnd(
        HWND(pending.hwnd_raw as *mut c_void),
        EVENT_OBJECT_SHOW,
        true,
    );
}

fn sweep_active_flyouts() {
    if EMERGENCY_RESTORED.load(Ordering::Acquire) {
        return;
    }
    // `EnumWindows` omits elevated-band XAML windows (`CreateWindowInBand`), whereas `FindWindowExW` walks them.
    let classes = [
        w!("XamlExplorerHostIslandWindow"),
        w!("Windows.UI.Core.CoreWindow"),
        w!("Xaml_WindowedPopupClass"),
        w!("TopLevelWindowForOverflowXamlIsland"),
    ];
    for class_wide in classes {
        let mut cur = HWND::default();
        for _ in 0..256 {
            cur = unsafe { FindWindowExW(HWND::default(), cur, class_wide, PCWSTR::null()) }
                .unwrap_or_default();
            if cur.0.is_null() {
                break;
            }
            evaluate_and_apply_hwnd(cur, EVENT_OBJECT_SHOW, false);
        }
    }
}

unsafe extern "system" fn flyout_win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 || hwnd.0.is_null() {
        return;
    }

    if event == EVENT_OBJECT_DESTROY {
        forget_cloaked_hwnd(hwnd.0 as isize);
        return;
    }

    if !matches!(
        event,
        EVENT_OBJECT_CREATE
            | EVENT_OBJECT_SHOW
            | EVENT_OBJECT_HIDE
            | EVENT_OBJECT_LOCATIONCHANGE
            | EVENT_OBJECT_CLOAKED
            | EVENT_OBJECT_UNCLOAKED
    ) {
        return;
    }

    if matches!(event, EVENT_OBJECT_HIDE | EVENT_OBJECT_CLOAKED) {
        return;
    }

    evaluate_and_apply_hwnd(hwnd, event, true);
}

/// Starts the dedicated Win32 `SetWinEventHook` message-pump thread for Toast & Volume/Brightness OSD suppression.
pub fn start_flyout_cloak_watcher() {
    if CLOAK_STARTED.swap(true, Ordering::AcqRel) {
        return;
    }
    let _ = monotonic_ms();

    let spawn_res = std::thread::Builder::new()
        .name(String::from("limzshell-flyout-cloak"))
        .spawn(move || unsafe {
            let mut msg = MSG::default();
            let _ = PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_NOREMOVE);
            let tid = GetCurrentThreadId();
            CLOAK_THREAD_ID.store(tid, Ordering::Release);

            let hook = SetWinEventHook(
                EVENT_OBJECT_CREATE,
                EVENT_OBJECT_UNCLOAKED,
                None,
                Some(flyout_win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );

            loop {
                let ret = GetMessageW(&mut msg, HWND::default(), 0, 0);
                if ret.0 <= 0 {
                    break;
                }
                if msg.message == WM_APP_TRIGGER_SWEEP {
                    let now_ms = monotonic_ms();
                    check_and_cloak_pending_osd();
                    sweep_active_flyouts();
                    extend_sweep_on_cloak_thread(now_ms);
                } else if msg.message == WM_TIMER {
                    sweep_active_flyouts();
                    stop_sweep_timer_if_expired(monotonic_ms());
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let timer_id = SWEEP_TIMER_ID.swap(0, Ordering::AcqRel);
            if timer_id != 0 {
                let _ = KillTimer(None, timer_id);
            }
            if !hook.is_invalid() {
                let _ = UnhookWinEvent(hook);
            }
            restore_all_cloaked_windows();
            CLOAK_THREAD_ID.store(0, Ordering::Release);
            CLOAK_STARTED.store(false, Ordering::Release);
        });

    if spawn_res.is_err() {
        CLOAK_STARTED.store(false, Ordering::Release);
    }
}

/// Restores all suppressed HWNDs and signals the flyout cloak message-pump thread to exit.
pub fn stop_flyout_cloak_watcher() {
    restore_all_cloaked_windows();
    let tid = CLOAK_THREAD_ID.swap(0, Ordering::AcqRel);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
}
