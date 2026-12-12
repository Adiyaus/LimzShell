# LimzShell Phase 4.9 Sprint B (Bottom Floating Hybrid Dock macOS Polish) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver Phase 4.9 Sprint B (`P1` through `P6`) for `bottom-dock`: eliminate hover/popover resize jitter via a fixed transparent HWND canvas with hysteresis-stabilized click-through and macOS Dock spring physics (`P1`), upgrade System Monitor to grouped running-app memory + Task Manager launcher (`P2`), upgrade Weather to automatic IP geolocation + 6-hour Open-Meteo forecast (`P3`), add a leftmost Windows Search Launcher button to Center Dock (`P4`), reorder Quick Controls and build a Core Audio Output Device + Per-App Volume Mixer panel (`P5`), and replace direct `Win+N` triggering with a custom OLED Matte Black Notification Center + DND (`P6`).

**Architecture:** Lock `bottom-dock` to a fixed logical bounding box (`1200 x 500`, clamped inside monitor work area on small viewports) with 3-layer Win32 frameless subclassing, replacing dynamic `SetWindowPos` resizing with a lightweight `set_bottom_dock_interactive_rects` hit-test updater using a 7px hysteresis margin when leaving active capsules. Backend modules extend `commands/system.rs` (process grouping by windowed `app_key` + `open_task_manager`), `commands/search.rs` (`toggle_search_overlay` reusing `hooks` public API without modifying `hooks.rs`), `commands/controls.rs` (`IMMDeviceEnumerator` + `IPolicyConfig` output switching + `IAudioSessionManager2`/`ISimpleAudioVolume` mixer), and a new `commands/notifications.rs` combining internal LimzShell events, DND state, WinRT `UserNotificationListener` (when allowed), and temp-copied read-only `wpndatabase.db` queries via `winsqlite3.dll`. On the frontend, `CenterDock` uses Framer Motion `useMotionValue`/`useTransform`/`useSpring` magnification physics, `WeatherMiniPill` uses resilient IP geolocation + Open-Meteo hourly strips, and `QuickControlsPopover` + `NotificationCenterPopover` render in OLED Matte Black (`#000000` / `#09090B`) with bottom-anchored spring transitions.

**Tech Stack:** Rust (Tauri v2, `windows` 0.58 Win32/WinRT Core Audio/Notifications APIs, `winsqlite3.dll` FFI, `sysinfo` 0.33, `tokio`), React 19, TypeScript, Tailwind CSS v4, Framer Motion 12, Zustand, `node:test`, `cargo test`.

**Spec:** User Sprint B specification (`P1`–`P6`) + `PRD.md` (Module B, Section 4, Section 5).

## Global Constraints

- Strict boundary: NEVER modify `hooks.rs`, `fullscreen.rs`, `taskbar.rs`, or `limzshell-watchdog.rs`, and preserve `top-pill` layout/click-through/drag stability.
- Maintain OLED Matte Black aesthetic (`#000000` / `#09090B`, `1px` `rgba(255,255,255,0.10–0.14)` borders) and 3-layer Win32 frameless subclassing (`GWL_EXSTYLE` passthrough toggling).
- Zero `SetWindowPos` width/height resizing on `bottom-dock` during hover, preview, context menu, or popover open/close transitions (`P1`).
- Zero `.unwrap()` calls in Core Audio COM (`IMMDeviceEnumerator`, `IAudioSessionManager2`, `IPolicyConfig`) and notification DB/WinRT readers; release all COM `PWSTR`/`PROPVARIANT`/SQLite handles via RAII `Drop` guards.
- Terminal verification required after final edit (after `. .\use-env.ps1`): `npx tsc --noEmit`, `npm run build`, and `cargo check --bins` in `src-tauri`.

## Review Focus

1. **Bottom-dock hover/popover edge flapping & slider drag loss:** Leaving a lifted dock icon or dragging Volume/Brightness sliders near capsule edges must not flap `WS_EX_TRANSPARENT`; `compute_bottom_dock_should_ignore` enforces a 7px hysteresis margin when `last_ignore == Some(false)` and retains capture while `left_button_held`. Covered by `window_pos::tests`.
2. **Multi-process app memory aggregation & zero-window filtering:** Browser/Electron helper processes (`chrome.exe`, `Code.exe`, `Antigravity.exe`) must sum bytes before MB conversion into a single entry per open windowed app, excluding background daemons with no window. Covered by `system::tests`.
3. **Audio COM string/variant memory safety & `IPolicyConfig` fallback:** `GetId`, `GetSessionIdentifier`, and `PKEY_Device_FriendlyName` allocations must free via RAII `CoTaskMemFree` / `PropVariantClear`; invalid volume inputs clamp to `0..=100`; unavailable `IPolicyConfig` returns a clean `Err` without panicking. Covered by `controls::tests`.
4. **Notification DB non-locking read & XML payload safety:** `wpndatabase.db` reads must copy DB + WAL/SHM to a temporary directory, filter `Type = 'toast'`, unescape XML entities across `<text>` nodes, convert Windows FILETIME ticks cleanly, and delete temp copies via `Drop` even on SQL errors. Covered by `notifications::tests`.
5. **Weather IP geolocation timeout & late-night hourly rollover:** `ipwho.is` DNS/network failures must fall back cleanly to `get.geojs.io` and cached `localStorage` coordinates; Open-Meteo `forecast_days=2` parsing must emit 6 upcoming hourly slots even at 22:00–23:00 local time. Covered by `dockHelpers.test.ts`.

---

### Task 1: Fixed Bottom-Dock Canvas & Hysteresis Click-Through (`P1`)

**Files:**
- Modify: `src-tauri/tauri.conf.json:29-42`
- Modify: `src-tauri/src/os/window_pos.rs`
- Modify: `src-tauri/src/lib.rs:36`

**Interfaces:**
- Produces in `os::window_pos`:
  - `pub const BOTTOM_DOCK_CANVAS_WIDTH: f64 = 1200.0;`
  - `pub const BOTTOM_DOCK_CANVAS_HEIGHT: f64 = 500.0;`
  - `pub fn compute_bottom_dock_should_ignore(cursor_x: i32, cursor_y: i32, bounds: TopPillPhysicalBounds, scale_factor: f64, rects: &[DockRect], left_button_held: bool, last_ignore: Option<bool>) -> bool`
  - `#[tauri::command] pub fn set_bottom_dock_interactive_rects(app: AppHandle, interactive_rects: Vec<DockRect>, has_active_overlay: Option<bool>) -> Result<(), String>`

- [ ] **Step 1: Write failing unit tests in `src-tauri/src/os/window_pos.rs`**
  Test `compute_bottom_dock_should_ignore`: empty rects -> `true`; inside rect -> `false`; within 7px hysteresis margin when `last_ignore == Some(false)` -> `false`; outside 7px margin when `last_ignore == Some(false)` and `!left_button_held` -> `true`; outside margin while `left_button_held && last_ignore == Some(false)` -> `false`; within 7px outside margin when `last_ignore == Some(true)` -> `true` (prevents widening hover trigger). Also test `compute_bottom_centered_bounds` clamping when viewport is smaller than `1200 x 500`.
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml window_pos::tests` to verify failure**
  Expected: FAIL (`compute_bottom_dock_should_ignore` and constants undefined).
- [ ] **Step 3: Implement fixed canvas constants, `compute_bottom_dock_should_ignore`, and `set_bottom_dock_interactive_rects` in `window_pos.rs`; update `tauri.conf.json` & `lib.rs`**
  Keep `BottomDockLayoutState` initialized to `BOTTOM_DOCK_CANVAS_WIDTH x BOTTOM_DOCK_CANVAS_HEIGHT` and remove dynamic `SetWindowPos` resizing from dock layout updates.
- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml window_pos::tests` to verify pass**
  Expected: PASS (0 failures).

---

### Task 2: Grouped Running Apps Memory & Task Manager Launcher (`P2`)

**Files:**
- Modify: `src-tauri/src/models/mod.rs`
- Modify: `src-tauri/src/commands/system.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Produces in `models`:
  - `pub struct AppResourceUsage { pub app_key: String, pub name: String, pub icon_base64: Option<String>, pub memory_mb: u64, pub cpu_percent: f32, pub process_count: u32 }`
  - `SystemStats.running_apps: Vec<AppResourceUsage>`
- Produces in `commands::system`:
  - `pub fn format_clean_app_name(app_key: &str, exe_path: Option<&str>, window_title: Option<&str>) -> String`
  - `pub fn aggregate_running_app_usage(open_apps: &[RunningApp], processes: &[ProcessUsageSample]) -> Vec<AppResourceUsage>`
  - `pub(crate) fn resolve_process_exe_path(pid: u32) -> Option<String>`
  - `#[tauri::command] pub async fn open_task_manager() -> Result<(), String>`

- [ ] **Step 1: Write failing unit tests in `models/mod.rs` and `commands/system.rs`**
  Test `AppResourceUsage` camelCase JSON serialization; test `format_clean_app_name` (known apps + title extraction + fallback Title Case); test `aggregate_running_app_usage` summing multi-process `chrome.exe` + `Code.exe` memory bytes/CPU while ignoring headless processes without open windows and sorting descending by `memory_mb`.
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml system::tests` to verify failure**
  Expected: FAIL.
- [ ] **Step 3: Implement `AppResourceUsage`, grouped aggregation in `get_system_stats`, and `open_task_manager` (`ShellExecuteW` + `cmd /C start taskmgr` fallback)**
- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml` for `models` and `system` to verify pass**
  Expected: PASS.

---

### Task 3: Center Launcher Command & Core Audio Output/Per-App Mixer (`P4`, `P5`)

**Files:**
- Modify: `src-tauri/src/models/mod.rs`
- Modify: `src-tauri/src/commands/search.rs`
- Modify: `src-tauri/src/commands/controls.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Produces in `models`:
  - `pub struct AudioOutputDevice { pub id: String, pub name: String, pub is_default: bool }`
  - `pub struct AudioSessionVolume { pub session_id: String, pub pid: u32, pub app_key: String, pub name: String, pub icon_base64: Option<String>, pub volume_percent: u8, pub is_muted: bool, pub is_system_sounds: bool }`
- Produces in `commands::search`:
  - `#[tauri::command] pub fn toggle_search_overlay(app: AppHandle) -> Result<bool, String>`
- Produces in `commands::controls`:
  - `#[tauri::command] pub async fn list_audio_output_devices() -> Result<Vec<AudioOutputDevice>, String>`
  - `#[tauri::command] pub async fn set_default_audio_device(device_id: String) -> Result<(), String>`
  - `#[tauri::command] pub async fn list_audio_sessions(app: AppHandle) -> Result<Vec<AudioSessionVolume>, String>`
  - `#[tauri::command] pub async fn set_app_session_volume(session_id: String, percent: u8) -> Result<u8, String>`
  - `#[tauri::command] pub async fn set_app_session_mute(session_id: String, muted: bool) -> Result<bool, String>`

- [ ] **Step 1: Write failing unit tests in `models/mod.rs` and `commands/controls.rs`**
  Test `AudioOutputDevice` & `AudioSessionVolume` serialization, scalar-to-percent conversion (`scalar_to_percent` / `percent_to_scalar`), and `deduplicate_and_sort_audio_sessions` (system sounds last, active sessions prioritized, clean names).
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml controls::tests` to verify failure**
  Expected: FAIL.
- [ ] **Step 3: Implement `toggle_search_overlay` in `search.rs` (reusing `hooks` public helpers without editing `hooks.rs`) and Core Audio enumerators, `IPolicyConfig` COM switching, and per-app `IAudioSessionManager2` / `ISimpleAudioVolume` commands in `controls.rs` with RAII `CoTaskMemGuard` + `PropVariantGuard`**
- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml` for `models` and `controls` to verify pass**
  Expected: PASS.

---

### Task 4: Hybrid Notification Center & DND Backend (`P6`)

**Files:**
- Modify: `src-tauri/Cargo.toml`
- Modify: `src-tauri/src/models/mod.rs`
- Create: `src-tauri/src/commands/notifications.rs`
- Modify: `src-tauri/src/commands/mod.rs`
- Modify: `src-tauri/src/os/mod.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Produces in `models`:
  - `pub enum NotificationSource { Internal, Windows }` (`camelCase`)
  - `pub struct ShellNotification { pub id: String, pub app_name: String, pub title: String, pub body: String, pub timestamp_ms: u64, pub source: NotificationSource, pub is_read: bool }`
  - `pub struct NotificationsState { pub items: Vec<ShellNotification>, pub unread_count: u32, pub dnd_enabled: bool }`
- Produces in `commands::notifications`:
  - `pub const NOTIFICATIONS_UPDATED_EVENT: &str = "notifications-updated";`
  - `pub struct NotificationsSharedState`
  - `pub fn start_notification_watcher(app: &AppHandle)`
  - `pub fn parse_toast_xml_texts(xml: &str) -> (String, String)`
  - `pub fn filetime_to_unix_ms(filetime: i64) -> u64`
  - `pub fn clean_notification_app_name(raw_id: &str) -> String`
  - `#[tauri::command] pub async fn get_notifications_state(app: AppHandle) -> Result<NotificationsState, String>`
  - `#[tauri::command] pub async fn push_shell_notification(app: AppHandle, id: Option<String>, app_name: String, title: String, body: String) -> Result<NotificationsState, String>`
  - `#[tauri::command] pub async fn dismiss_notification(app: AppHandle, id: String) -> Result<NotificationsState, String>`
  - `#[tauri::command] pub async fn clear_all_notifications(app: AppHandle) -> Result<NotificationsState, String>`
  - `#[tauri::command] pub async fn mark_notifications_read(app: AppHandle) -> Result<NotificationsState, String>`
  - `#[tauri::command] pub async fn set_dnd_enabled(app: AppHandle, enabled: bool) -> Result<NotificationsState, String>`

- [ ] **Step 1: Write failing unit tests in `commands/notifications.rs` and `models/mod.rs`**
  Test `filetime_to_unix_ms` (epoch conversion + pre-1970 clamp), `parse_toast_xml_texts` (`<text>` extraction + entity unescaping + empty payload), `clean_notification_app_name` (AUMID & reverse-DNS cleanup), and `merge_notifications_snapshot` (dismissed ID filtering, `cleared_before_ms` watermark, unread counter, internal dedup).
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml notifications::tests` to verify failure**
  Expected: FAIL.
- [ ] **Step 3: Implement `notifications.rs` with WinRT `UserNotificationListener` probe + safe temp-copy `winsqlite3.dll` read-only `wpndatabase.db` reader (`Type = 'toast'`), RAII temp-dir/SQLite/module guards, and `start_notification_watcher`; register state & commands in `lib.rs` and `os/mod.rs`**
- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml notifications::tests` to verify pass**
  Expected: PASS.

---

### Task 5: Frontend Types, Helpers & Tests (`P1`–`P6`)

**Files:**
- Modify: `src/types/ipc.ts`
- Modify: `src/windows/bottom-dock/dockHelpers.ts`
- Modify: `src/windows/bottom-dock/dockHelpers.test.ts`

**Interfaces:**
- Produces in `src/types/ipc.ts`:
  - `AppResourceUsage`, `AudioOutputDevice`, `AudioSessionVolume`, `ShellNotification`, `NotificationsState`, `SHELL_EVENTS.NOTIFICATIONS_UPDATED`
- Produces in `dockHelpers.ts`:
  - `formatMemoryMb(memoryMb: number): string`
  - `computeMemoryBarRatio(memoryMb: number, maxAppMemoryMb: number, totalRamMb: number): number`
  - `parseIpWhoLocation(raw: unknown): WeatherLocation | null`
  - `parseGeoJsLocation(raw: unknown): WeatherLocation | null`
  - `extractUpcomingHourlyWeather(hourly: unknown, nowMs: number, count?: number): HourlyForecastSlot[]`
  - `formatNotificationRelativeTime(timestampMs: number, nowMs: number): string`

- [ ] **Step 1: Write failing tests in `src/windows/bottom-dock/dockHelpers.test.ts`**
  Cover `formatMemoryMb`, `computeMemoryBarRatio`, `parseIpWhoLocation` / `parseGeoJsLocation`, `extractUpcomingHourlyWeather` (including 23:00 rollover across midnight), and `formatNotificationRelativeTime`.
- [ ] **Step 2: Run `node --experimental-strip-types --test src\windows\bottom-dock\dockHelpers.test.ts` to verify failure**
  Expected: FAIL.
- [ ] **Step 3: Implement IPC types and pure helpers in `src/types/ipc.ts` and `dockHelpers.ts`**
- [ ] **Step 4: Run `node --experimental-strip-types --test src\windows\bottom-dock\dockHelpers.test.ts` to verify pass**
  Expected: PASS.

---

### Task 6: Bottom-Dock UI, Motion Physics, Sound & Notification Popovers (`P1`–`P6`)

**Files:**
- Modify: `src/windows/bottom-dock/SystemMonitorPill.tsx`
- Modify: `src/windows/bottom-dock/WeatherMiniPill.tsx`
- Modify: `src/windows/bottom-dock/CenterDock.tsx`
- Modify: `src/windows/bottom-dock/QuickControlsPill.tsx`
- Create: `src/windows/bottom-dock/NotificationCenterPopover.tsx`
- Modify: `src/windows/bottom-dock/BottomDockApp.tsx`
- Modify: `src/windows/top-pill/TopPillApp.tsx` (Pomodoro complete -> `push_shell_notification` + respect DND for chime/toast)

- [ ] **Step 1: Update `SystemMonitorPill.tsx` (`P2`)**
  Replace Top 5 raw processes with grouped `Running Applications` list (icon, clean name, `MB`/`GB` `tabular-nums`, mini usage bar) + **"Open Task Manager"** button calling `open_task_manager`.
- [ ] **Step 2: Update `WeatherMiniPill.tsx` (`P3`)**
  Remove city search form & preset buttons; add IP geolocation auto-detect (`ipwho.is` 3.5s timeout -> `get.geojs.io` fallback -> `localStorage` cache) + Refresh button + 6-hour Open-Meteo `hourly` forecast grid (`21:00`, icon, `°C`, rain `%` droplet).
- [ ] **Step 3: Update `CenterDock.tsx` (`P1`, `P4`)**
  Add leftmost **Windows / Launcher** button with vertical divider (`1px rgba(255,255,255,0.12)`) calling `toggle_search_overlay`, and upgrade dock buttons to Framer Motion `useMotionValue` + `useTransform` + `useSpring` macOS wave magnification & lift.
- [ ] **Step 4: Update `QuickControlsPill.tsx` & create `NotificationCenterPopover.tsx` (`P5`, `P6`)**
  Reorder `QuickControlsPopover` (Wi-Fi/Bluetooth grid top, thick macOS Brightness/Volume cards bottom), route Sound Settings button to inline `"sound"` view (Output Devices + `set_default_audio_device` + Per-App Volume Mixer + `ms-settings:sound` link) separate from Gear -> `"shell"`, and convert Bell button to open `NotificationCenterPopover` (unread badge, DND Moon indicator, dismiss/clear-all, optional *"Windows Panel"* footer button).
- [ ] **Step 5: Wire fixed-canvas `BottomDockApp.tsx` (`P1`, `P5`, `P6`) and Pomodoro DND/notification hook in `TopPillApp.tsx`**
  Remove dynamic `set_bottom_dock_layout` resizing; push fixed-canvas `interactiveRects` to `set_bottom_dock_interactive_rects`; set `transformOrigin: "bottom center"` spring transitions on popovers; bridge battery/emergency events to `push_shell_notification`.
- [ ] **Step 6: Run full verification suite**
  1. `node --experimental-strip-types --test src\windows\bottom-dock\dockHelpers.test.ts`
  2. `cargo test --manifest-path src-tauri\Cargo.toml`
  3. `npx tsc --noEmit`
  4. `npm run build`
  5. `cargo check --bins` (in `src-tauri`)
