# LimzShell v2.0 Phase 3A (Bottom Dock Core & OS Shell Integration) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Run `TopPillHost` and `BottomDockHost` concurrently inside `crates/limzshell-native` on a single shared Direct3D 11 / Direct2D 1.1 / DirectComposition GPU device with `< 32 MB` Idle Private Working Set, `0.0%` settled idle CPU, 4 dock layout modes, fullscreen auto-hide, fail-safe taskbar hide/restore, and zero regressions in `src-tauri` (v1.7.x).

**Architecture:** Extract `taskbar`, `fullscreen`, `apps` (with raw PNG icons, WinEvent watcher, and pinned app persistence), `weather`, and `preview` (with raw RGBA output) into `crates/limzshell-core`, turning `src-tauri` modules into thin Tauri adapters. Split device-level DirectX/DWrite/DComp resources into `SharedGraphicsDevice` in `crates/limzshell-native/src/gpu.rs`, orchestrate both native HWNDs in one hybrid `PeekMessageW` / `GetMessageW` loop with `WM_NCHITTEST` click-through, and render Left Island, Center Apps Dock + Hover Preview, and Right Island (real controls only) across all 5 themes and 4 layout modes.

**Tech Stack:** Rust 2021, Win32 (`windows` 0.58), Direct3D 11, Direct2D 1.1, DirectWrite, DirectComposition, WIC, DWM, Taffy, Tauri v2 (unchanged IPC in `src-tauri`).

**Spec:** `DESIGN.md`, `AGENTS.md`, `crates/Phase2B_TopPill_Report.md`, and user Phase 3A specification.

## Global Constraints

- Branch: `feat/v2-phase3a-bottom-dock` branched from clean `main`; `crates/Cargo.toml` and `src-tauri/target/` remain separate.
- Zero `tauri`, `wry`, `tao`, `webview2`, or `ts-rs` dependencies in `limzshell-native`; zero `tauri` in `limzshell-core`.
- `npm run check:ipc` MUST exit 0 with zero diff on `src/types/ipc.generated.ts`.
- `#![cfg_attr(not(test), deny(clippy::unwrap_used))]` in `limzshell-core` and `limzshell-native`; zero `.unwrap()` in production code.
- Single shared `ID3D11Device` / `IDXGIDevice1` (`SetMaximumFrameLatency(1)`) / `ID2D1Device` / `IDWriteFactory` / `IDCompositionDevice` across Top Pill and Bottom Dock; zero cursor polling threads (`WM_NCHITTEST` only); single `DComp::Commit()` + single `DwmFlush()` per active frame; delayed `8000ms` `IDXGIDevice3::Trim()` only when both windows are quiet idle.
- Fail-safe taskbar restore on normal exit (`Ctrl+Alt+Q`), `WM_ENDSESSION` / `WM_QUERYENDSESSION`, `Drop`, and `std::panic::set_hook`.
- Release `limzshell-native.exe` MUST stay `< 32 MB` Idle Private Working Set (target `20-28 MB`) and `0.0%` settled idle CPU, using raw PNG bytes from `BoundedIconCache` (zero Base64 on the native path).
- Zero fake/placebo controls for Phase 3B features (`WinSearch`, `Wi-Fi`, `Bluetooth`, `Settings`).
- Plain arrows (`->`) and zero em dashes (`R-02`) in all `.md` files, comments, and UI copy.

## Review Focus

- Process crash or `WM_ENDSESSION` while native taskbar is hidden: taskbar windows (`Shell_TrayWnd`, `Shell_SecondaryTrayWnd`) and all modified monitor work areas must restore automatically without leaving the user stranded.
- Switching between `TopFloatingSplit` and bottom dock modes (`Floating`, `AttachedIsland`, `FullWidthBar`): `TopPillHost` must hide without destroying its HWND in `TopFloatingSplit`, restore cleanly when leaving `TopFloatingSplit`, and preview cards must flip direction (downward vs upward) without clipping outside the canvas.
- Click-through in inter-island gaps (`Floating` and `AttachedIsland`): `WM_NCHITTEST` must return `HTTRANSPARENT` between islands and outside the active preview card, and `HTCLIENT` inside islands, concave wings, and preview cards.
- Missing/failing app icons or offline weather: dock icons must fall back to clean vector monograms and weather must show an honest offline/unavailable indicator without panicking or allocating unbounded cache entries.
- Fullscreen window on a secondary (non-target) monitor vs active target monitor: only fullscreen on the active target monitor triggers `FullscreenChanged(true)` auto-hide.

---

### Task 1: Core Events & `os/taskbar.rs` Extraction (`limzshell-core` + `src-tauri` Adapter)

**Files:**
- Modify: `crates/limzshell-core/Cargo.toml`
- Modify: `crates/limzshell-core/src/events.rs`
- Create: `crates/limzshell-core/src/os/taskbar.rs`
- Modify: `crates/limzshell-core/src/os/mod.rs`
- Modify: `src-tauri/src/os/taskbar/workarea.rs`, `src-tauri/src/os/taskbar/restore.rs`, `src-tauri/src/os/taskbar/settings.rs`

**Interfaces:**
- Produces: `ShellEvent::{DockAppsUpdated, WeatherUpdated, StatsUpdated, FullscreenChanged}`, `WeatherIconKind`, `WeatherSnapshot`, `limzshell_core::os::taskbar::{WorkAreaRegistry, DOCK_RESERVED_BOTTOM_LOGICAL, compute_target_work_area, compute_target_work_area_with_idle_hide, compute_top_split_reserved_logical_px, hide_visible_taskbar_windows, show_all_taskbar_windows, is_hide_taskbar_active, set_hide_taskbar_active, restore_windows_taskbar_core, install_core_panic_restore_hook, resolve_default_taskbar_settings_path, load_taskbar_settings_from_disk, save_taskbar_settings_to_disk, resolve_effective_taskbar_settings, apply_ui_taskbar_settings_update, capture_original_work_area_once, read_primary_original_work_area, restore_all_registered_work_areas, work_area_state_path, persist_work_area_state_file, clear_work_area_state_file, apply_work_area_rect, get_current_work_area, read_window_class_name, is_shell_tray_ready}`.

- [x] **Step 1:** Add `Devices_Geolocation`, `Web_Http`, `Win32_Storage_Xps`, `Win32_System_Environment` to `crates/limzshell-core/Cargo.toml`.
- [x] **Step 2:** Extend `crates/limzshell-core/src/events.rs` with `WeatherIconKind`, `WeatherSnapshot`, and `ShellEvent::{DockAppsUpdated, WeatherUpdated, StatsUpdated, FullscreenChanged}` plus unit test.
- [x] **Step 3:** Create `crates/limzshell-core/src/os/taskbar.rs` with taskbar hide/show/restore, `WorkAreaRegistry`, work-area persistence, settings persistence, and panic hook + unit tests.
- [x] **Step 4:** Refactor `src-tauri/src/os/taskbar/{workarea.rs, restore.rs, settings.rs}` to delegate to `limzshell_core::os::taskbar`.
- [x] **Step 5:** Run `cargo test --manifest-path crates/Cargo.toml` and `cargo test --manifest-path src-tauri/Cargo.toml` and verify green.

---

### Task 2: `os/fullscreen.rs` Extraction (`limzshell-core` + `src-tauri` Adapter)

**Files:**
- Create: `crates/limzshell-core/src/os/fullscreen.rs`
- Modify: `crates/limzshell-core/src/os/mod.rs`
- Modify: `src-tauri/src/os/fullscreen.rs`

**Interfaces:**
- Produces: `limzshell_core::os::fullscreen::{FullscreenDetection, FullscreenHysteresis, is_ignored_shell_class, is_normal_or_maximized_window_style, has_maximized_frame_overhang, classify_fullscreen_mode, matches_target_monitor, classify_fullscreen_mode_for_monitor, is_window_fullscreen_rect, detect_fullscreen_detail, detect_fullscreen_state, start_fullscreen_watcher, stop_fullscreen_watcher}`.

- [x] **Step 1:** Create `crates/limzshell-core/src/os/fullscreen.rs` with all classification logic, hysteresis, monitor matching, event-driven `SetWinEventHook` foreground watcher + cancellable stop emitting `ShellEvent::FullscreenChanged`, and unit tests (primary vs secondary monitor, popup maximize, overhang, hysteresis).
- [x] **Step 2:** Update `src-tauri/src/os/fullscreen.rs` to re-export/delegate to `limzshell_core::os::fullscreen`.
- [x] **Step 3:** Run `cargo test --manifest-path crates/Cargo.toml` and `cargo test --manifest-path src-tauri/Cargo.toml` and verify green.

---

### Task 3: `services/apps.rs` Extraction (Dock Apps, Raw PNG Icons, Pinned Persistence & WinEvent Watcher)

**Files:**
- Create: `crates/limzshell-core/src/services/apps.rs`
- Modify: `crates/limzshell-core/src/services/mod.rs`
- Modify: `src-tauri/src/commands/system/{mod.rs, apps.rs, stats.rs, win32_icons.rs, allowlist.rs}`

**Interfaces:**
- Produces: `limzshell_core::services::apps::{should_include_window_flags, read_window_title, resolve_process_exe_path, collect_running_apps_core, order_windows_mru, activate_window_hwnd_core, focus_or_toggle_window_core, minimize_window_hwnd_core, close_window_hwnd_core, clean_shortcut_display_name, resolve_pin_target_and_key, deduplicate_windows_pins_preserving_order, collect_windows_taskbar_pins_core, shell_execute_open, activate_uwp_application, launch_app_target_blocking, resolve_pinned_apps_path, load_pinned_apps_from_disk, save_pinned_apps_to_disk, default_pinned_apps, pin_app_to_list, unpin_app_from_list, extract_shell_icon_png_bytes, extract_hwnd_borrowed_icon_png_bytes, extract_icon_from_location_png_bytes, extract_shell_item_image_png_bytes, get_or_extract_icon_png_bytes, get_or_extract_icon_data_uri, parse_taskbar_lnk_pin_ex, ParsedLnkMetadata, wide_buf_to_string, expand_windows_env_vars, strip_windows_verbatim_prefix, resolve_executable_on_path, strip_apps_folder_prefix, start_running_apps_watcher, stop_running_apps_watcher, notify_running_apps_changed}`.

- [x] **Step 1:** Create `crates/limzshell-core/src/services/apps.rs` with TDD unit tests for pinned app persistence/ordering, pin/unpin toggling, shortcut cleanup, window filtering, and MRU ordering.
- [x] **Step 2:** Implement Win32 icon extraction (raw PNG bytes into `BoundedIconCache`, on-demand data URI for Tauri), window enumeration, window focus/minimize/close, app launching, and debounced `SetWinEventHook` watcher (`EVENT_OBJECT_CREATE`/`DESTROY`/`NAMECHANGE` + `EVENT_SYSTEM_FOREGROUND`).
- [x] **Step 3:** Convert `src-tauri/src/commands/system/{apps.rs, stats.rs, win32_icons.rs}` into thin Tauri adapters delegating to `limzshell_core::services::apps`.
- [x] **Step 4:** Run `cargo test --manifest-path crates/Cargo.toml` and `cargo test --manifest-path src-tauri/Cargo.toml` and verify green.

---

### Task 4: `services/weather.rs` & `services/preview.rs` Extraction (`limzshell-core` + `src-tauri` Adapters)

**Files:**
- Modify: `crates/limzshell-core/src/os/wic.rs` (add `downscale_bgra_slice_to_bgra`)
- Create: `crates/limzshell-core/src/services/weather.rs`
- Create: `crates/limzshell-core/src/services/preview.rs`
- Modify: `crates/limzshell-core/src/services/mod.rs`
- Modify: `src-tauri/src/commands/weather.rs`
- Modify: `src-tauri/src/commands/preview.rs`

**Interfaces:**
- Produces: `limzshell_core::services::weather::{WeatherLocationPlan, resolve_weather_location_plan, parse_bigdatacloud_city, parse_nominatim_city, parse_ipwho_location, parse_geojs_location, parse_open_meteo_geocoding_location, url_encode_component, resolve_accurate_location_blocking, map_weather_code, parse_open_meteo_current_weather, WeatherCache, start_weather_watcher, stop_weather_watcher}`, `limzshell_core::services::preview::{WindowPreviewCache, RawWindowPreviewBgra, compute_extended_crop_rect, sample_buffer_has_content, capture_window_preview, capture_window_preview_bgra}`.

- [x] **Step 1:** Add `downscale_bgra_slice_to_bgra` in `crates/limzshell-core/src/os/wic.rs` for zero-Base64 native D2D preview bitmaps.
- [x] **Step 2:** Create `crates/limzshell-core/src/services/weather.rs` with geolocation, Open-Meteo current weather fetcher, condition code mapping, TTL cache + offline fallback, cancellable watcher, and TDD unit tests.
- [x] **Step 3:** Create `crates/limzshell-core/src/services/preview.rs` with `WindowPreviewCache`, JPEG data URI capture (Tauri), raw BGRA capture (native), and TDD unit tests.
- [x] **Step 4:** Update `src-tauri/src/commands/weather.rs` and `src-tauri/src/commands/preview.rs` into thin adapters.
- [x] **Step 5:** Run `cargo test --manifest-path crates/Cargo.toml` and `cargo test --manifest-path src-tauri/Cargo.toml` and verify green.

---

### Task 5: Shared GPU Device (`gpu.rs`), Extended `CoreBridge` & Unified Multi-HWND Loop (`limzshell-native`)

**Files:**
- Create: `crates/limzshell-native/src/gpu.rs`
- Modify: `crates/limzshell-native/src/graphics.rs`
- Modify: `crates/limzshell-native/src/bridge.rs`
- Modify: `crates/limzshell-native/src/window.rs`
- Modify: `crates/limzshell-native/src/main.rs`

**Interfaces:**
- Produces: `SharedGraphicsDevice`, `WindowRenderSurface`, multi-HWND `CoreBridge` (dispatching to `top_pill_hwnd` and `bottom_dock_hwnd`, wiring `apps`, `stats`, `weather`, `privacy`, `caffeine`, `fullscreen`, `preview`, `hud` volume controls, and fail-safe `taskbar` hide/restore), and unified `main.rs` event loop with single `DComp::Commit()` + single `DwmFlush()` and unified `8000ms` delayed `IDXGIDevice3::Trim()`.

- [x] **Step 1:** Create `crates/limzshell-native/src/gpu.rs` with `SharedGraphicsDevice` and `WindowRenderSurface` (`SetMaximumFrameLatency(1)`).
- [x] **Step 2:** Refactor `crates/limzshell-native/src/graphics.rs` and `window.rs` (`TopPillHost`) to consume `Rc<RefCell<SharedGraphicsDevice>>`, add `set_suppressed_for_top_split(bool)` and `set_fullscreen_hidden(bool)`, and support coordinated theme/device-lost updates.
- [x] **Step 3:** Extend `crates/limzshell-native/src/bridge.rs` to share one `Rc<RefCell<CoreBridge>>` across both HWNDs, start `apps`, `stats`, `weather`, `privacy`, `fullscreen`, and fail-safe `taskbar` hide/restore (with panic hook + `Drop`).
- [x] **Step 4:** Verify `cargo check --manifest-path crates/Cargo.toml` compiles cleanly.

---

### Task 6: Bottom Dock State Machine, Layout, Direct2D Renderer & Win32 Host (`limzshell-native`)

**Files:**
- Create: `crates/limzshell-native/src/dock_state.rs`
- Create: `crates/limzshell-native/src/dock_layout.rs`
- Create: `crates/limzshell-native/src/dock_graphics.rs`
- Create: `crates/limzshell-native/src/dock_window.rs`
- Modify: `crates/limzshell-native/src/main.rs`

**Interfaces:**
- Produces: `BottomDockState`, `DockItem`, `DockHoverPreviewState`, `cycle_dock_layout_mode`, `DockLayout`, `DockHitTarget`, `DockGraphicsEngine`, `BottomDockHost` integrated into `main.rs` with `Ctrl+Alt+D` layout cycling and synchronized `Ctrl+Alt+T` / `Ctrl+Alt+Q`.

- [x] **Step 1:** Create `crates/limzshell-native/src/dock_state.rs` with TDD unit tests for 4 layout modes, `DESIGN.md` resting heights/scaling, pinned + running app grouping/separator, hover preview state transitions (`180ms` open / `240ms` close / instant switch), and fullscreen hide spring target.
- [x] **Step 2:** Create `crates/limzshell-native/src/dock_layout.rs` computing exact DIP rects for Left Island (CPU%, RAM%, Weather, Privacy dot, Caffeine toggle), Center Apps Dock, Right Island (Volume mute/wheel `%` + Battery/Clock summary in `FullWidthBar`; zero Phase 3B stubs), TopPill mini capsule in `TopFloatingSplit`, Hover Preview Card (upward vs downward), and `WM_NCHITTEST` hit-testing.
- [x] **Step 3:** Create `crates/limzshell-native/src/dock_graphics.rs` rendering all 4 layout modes, seamless `AttachedIsland` concave shoulder wings, 5 Material Themes, raw-PNG `ID2D1Bitmap1` icon cache with bounded eviction + vector monogram fallback, and rounded preview card bitmaps.
- [x] **Step 4:** Create `crates/limzshell-native/src/dock_window.rs` (`BottomDockHost`) and wire into `main.rs` with `WM_NCHITTEST`, `WM_MOUSEWHEEL` volume control, app click/middle-click/right-click pin toggle, hover preview async capture, `WM_ENDSESSION`/`WM_QUERYENDSESSION` taskbar restore, and `Ctrl+Alt+D` hotkey.
- [x] **Step 5:** Run `cargo test --manifest-path crates/Cargo.toml` and verify green.

---

### Task 7: Quality Audit, Full 13-Gate Verification, Release Metrics & Phase 3A Report

**Files:**
- Create: `crates/Phase3A_BottomDock_Report.md`

- [x] **Step 1:** Audit full `git diff` with `/ponytail-review`, `antislop`, `antislop-code`, `antislop-ui`, and `anti-slop-design` (zero fake controls, zero alpha seams, WCAG AA across 5 themes, fail-safe taskbar restore, zero `.unwrap()`, zero em dashes).
- [x] **Step 2:** Run all 13 Verification Gates after `. .\use-env.ps1` and confirm exit 0 on every gate.
- [x] **Step 3:** Measure release binary size, Idle Private Working Set (`< 32 MB`), settled Idle CPU (`0.0%`), and dependency tree isolation on `crates/target/release/limzshell-native.exe`.
- [x] **Step 4:** Write `crates/Phase3A_BottomDock_Report.md` applying `humanizer`, verify `git status` has zero temp/scratch files, and present final summary without auto-committing.
