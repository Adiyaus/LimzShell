# LimzShell v2.0 Phase 2A Top Pill Engine, Core Tabs & Visual Parity Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Achieve full visual and interaction parity for the native Win32/Direct2D Top Pill core tabs (`Media` with real album art + interactive seek, `Pomodoro` with chime + alert morph, `Battery` with device list + idle indicator + BT/low-battery toast), hover-to-expand + priority state machine, and all `DESIGN.md` material themes/accents/shapes/borders/scales/Notch concave wings while staying `< 22 MB` idle Private Working Set and `0.0%` idle CPU with zero regressions on `src-tauri`.

**Architecture:** Extract `ShellCustomizationConfig` disk persistence and normalization into `limzshell-core::services::customization` (reused by both `src-tauri` and `limzshell-native`), add raw WIC RGBA album art + async seek support to `limzshell-core::services::media`, and wire `services::battery` into `limzshell-native::bridge`. Inside `crates/limzshell-native`, separate pure logic (`state_machine.rs`, `pomodoro.rs`, `theme.rs`) from Taffy layout (`layout.rs`), Direct2D/DirectComposition rendering (`graphics.rs`), and Win32 event/timer/hook orchestration (`window.rs`).

**Tech Stack:** Rust 2021, Cargo Workspace (`crates/Cargo.toml`), `windows = "0.58"` (Direct2D 1.1, DirectWrite, DirectComposition, DXGI, WIC, WinRT SMTC/Bluetooth, WinMM `PlaySoundW`), `taffy = "0.7"`, `serde` + `serde_json`.

**Spec:** `AGENTS.md`, `DESIGN.md`, `src/windows/top-pill/topPillStateMachine.ts`, `src/windows/top-pill/topPillHelpers.ts`, `src/windows/top-pill/pomodoro.ts`, `src/stores/shellCustomization.ts`, `src/components/edgeConcaveWingGeometry.ts`, and `src-tauri/src/commands/system/customization.rs`.

## Global Constraints

- Active branch is `feat/v2-phase2a-top-pill` branched from clean `main`; keep `crates/Cargo.toml` and `src-tauri/target/` separated.
- ZERO `tauri`, `wry`, `tao`, or `webview2` dependencies in `limzshell-core` or `limzshell-native`.
- `src/types/ipc.generated.ts` is NEVER edited manually; `npm run check:ipc` must exit 0 with zero diff.
- `#![cfg_attr(not(test), deny(clippy::unwrap_used))]` stays enforced on `limzshell-core` and `limzshell-native`; zero `.unwrap()` in `src-tauri` production code.
- Zero background cursor polling thread for hit-test or hover: use Win32 `WM_NCHITTEST`, `WM_MOUSEMOVE`, `TrackMouseEvent` -> `WM_MOUSELEAVE`, `WM_TIMER` grace delays, and an on-demand lock-free `WH_MOUSE_LL` active only while pinned expanded for click-outside collapse.
- Scope strict to Phase 2A (`Media`, `Pomodoro`, `Battery` tabs only): ZERO empty placeholder tabs or fake buttons for Phase 2B (`Notifications`, `Stash`, `Dropzone`, `Hardware HUD`).
- `crates/target/release/limzshell-native.exe` must remain `< 22 MB` idle Private Working Set (target `14-20 MB`) and `0.0%` settled idle CPU, with `IDXGIDevice3::Trim()` on quiet idle and album art `ID2D1Bitmap1` cached per track key and released when no media session exists.
- Use plain ASCII arrows (`->`) and zero em dash characters (`R-02`) across all Markdown files, code comments, and UI copy.

## Review Focus

- `shell-customization.json` path parity: `limzshell-native` must read the exact `%APPDATA%\com.limzshell.app\shell-customization.json` file Tauri v1.7.1 writes (with legacy `%APPDATA%\LimzShell\shell-customization.json` fallback) and survive corrupt or partial JSON without panicking.
- `DaylightGlass` light theme WCAG AA contrast: every text token (`text_primary`, `text_body`, `text_secondary`) and all 5 light-mode accent presets must hold `>= 4.5:1` contrast over the porcelain surface.
- Notch mode concave shoulder wings in semi-transparent themes (`LiquidGlass`, `DaylightGlass`): rendering wings + capsule as one unified `ID2D1PathGeometry1` prevents double-alpha overlap seams, while `WM_NCHITTEST` keeps outer wing corners `HTTRANSPARENT`.
- Async `PlaySoundW(SND_MEMORY | SND_ASYNC | SND_NODEFAULT)` lifetime safety: the synthesized WAV buffer must remain pinned in static storage and `PlaySoundW(None, None, SND_PURGE)` must run before replacing or dropping the buffer to prevent use-after-free.
- Album art `ID2D1Bitmap1` lifecycle and device-lost recovery: bitmap must be cached by track signature, dropped immediately when `has_session == false`, and safely recreated after `DXGI_ERROR_DEVICE_REMOVED` / `D2DERR_RECREATE_TARGET`.

---

### Task 1: Extract `customization` Service & Upgrade Core Bridges (`limzshell-core` + `src-tauri` + `bridge.rs`)

**Files:**
- Modify: `crates/limzshell-core/Cargo.toml` (move `serde_json` to `[dependencies]`)
- Create: `crates/limzshell-core/src/services/customization.rs`
- Modify: `crates/limzshell-core/src/services/mod.rs`
- Modify: `crates/limzshell-core/src/services/media.rs`
- Modify: `src-tauri/src/commands/system/customization.rs`
- Modify: `crates/limzshell-native/Cargo.toml` (add `Win32_Media_Audio`)
- Modify: `crates/limzshell-native/src/bridge.rs`

**Interfaces:**
- Produces:
  - `limzshell_core::services::customization::{SHELL_CUSTOMIZATION_UPDATED_EVENT, resolve_default_customization_path, load_customization_from_path, load_customization_or_default, save_customization_to_path, build_deterministic_monitor_id, format_monitor_display_name}`
  - `limzshell_core::services::media::{MediaThumbnailRgba, MediaSharedState::new_native_rgba, MediaSharedState::current_thumbnail_rgba, MediaSharedState::send_seek}`
  - `CoreBridge::{start, media_snapshot, media_thumbnail_rgba, battery_snapshot, refresh_batteries_async, live_timeline_secs, send_media_action, send_media_seek, notify_power_status_changed, shutdown}`

- [x] **Step 1: Write failing unit tests in `crates/limzshell-core/src/services/customization.rs` for round-trip load/save, corrupt/missing fallback to defaults, `scalePercent` clamping (`75..=115`, step `5`), and deterministic monitor ID/name formatting**
- [x] **Step 2: Run `cargo test --manifest-path crates/Cargo.toml customization` and verify RED**
  Expected: Fails until `services::customization` is implemented and exported.
- [x] **Step 3: Implement `crates/limzshell-core/src/services/customization.rs`, export in `services/mod.rs`, and refactor `src-tauri/src/commands/system/customization.rs` into a thin Tauri adapter**
- [x] **Step 4: Add `MediaThumbnailRgba`, `ThumbnailMode::RawRgba(u32)`, `MediaSharedState::new_native_rgba`, `current_thumbnail_rgba`, and `SmtcSignal::Seek` / `send_seek` in `crates/limzshell-core/src/services/media.rs` with unit tests verifying track key + skip invalidation clears raw RGBA buffer**
- [x] **Step 5: Wire `start_battery_watcher`, `MediaSharedState::new_native_rgba(112)`, `refresh_batteries_async`, and `send_media_seek` into `crates/limzshell-native/src/bridge.rs` with unit tests for `NativeEventSink` handling both `MediaUpdated` and `BatteryUpdated`**
- [x] **Step 6: Run `cargo test --manifest-path crates/Cargo.toml` and `cargo test --manifest-path src-tauri/Cargo.toml` and `npm run check:ipc`**
  Expected: All core, native, and Tauri tests pass and `npm run check:ipc` exits 0.

---

### Task 2: Pure-Logic State Machine, Pomodoro Engine & In-Memory WAV Chime (TDD)

**Files:**
- Create: `crates/limzshell-native/src/state_machine.rs`
- Create: `crates/limzshell-native/src/pomodoro.rs`
- Modify: `crates/limzshell-native/src/main.rs` (declare new modules)

**Interfaces:**
- Consumes: `limzshell_core::models::{BatteryDevice, BatterySourceKind, PomodoroChimeVolume, PomodoroPhase, ShellCustomizationConfig, ShellShapeProfile, ShellSizePreset, TopPillLayoutMode}`
- Produces:
  - `state_machine::{ActiveTab, TopPillMode, PillToastKind, PillToastPayload, PomodoroAlertPayload, HoverTimerCommand, TopPillStateMachine, TopPillSizeMetrics, TopPillMorphTarget, get_top_pill_size_metrics, compute_morph_target, resolve_idle_open_tab, detect_battery_toast_event, format_eta_minutes, TOP_PILL_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT, TOP_PILL_NOTCH_WING_WIDTH, TOP_PILL_NOTCH_WING_HEIGHT, HOVER_EXPAND_DELAY_MS, HOVER_COLLAPSE_DELAY_MS, SYSTEM_TOAST_DURATION_MS}`
  - `pomodoro::{PomodoroEngine, PomodoroCompletion, format_duration_secs, build_chime_wav_bytes, play_completion_chime, stop_completion_chime}`

- [x] **Step 1: Write failing unit tests in `crates/limzshell-native/src/state_machine.rs` covering priority stack (`ManualExpanded` > `PomodoroAlert` > `IncomingNotification` > `HardwareHud` > `SystemToast` > `Idle`), hover-to-expand (`200ms`) -> click pin upgrade -> auto-collapse (`360ms`) cancel on re-enter, click-outside collapse, `resolve_idle_open_tab`, cyclic tab step across 3 Phase 2A tabs, `detect_battery_toast_event` (BT connected + low battery `<= 20%` discharging transition), `format_eta_minutes`, size presets + scale `75..=115`, and `Notch` morph metrics**
- [x] **Step 2: Write failing unit tests in `crates/limzshell-native/src/pomodoro.rs` covering 25m/5m/15m presets, start/pause/reset/skip, 1-second tick completion (short break after sessions 1-3, long break after session 4), alert next-phase launch, and `build_chime_wav_bytes` WAV RIFF header + monotonic amplitude across `Low < Medium < High`**
- [x] **Step 3: Run `cargo test --manifest-path crates/Cargo.toml -p limzshell-native` and verify RED**
- [x] **Step 4: Implement `state_machine.rs` and `pomodoro.rs` (including WinMM `PlaySoundW(SND_MEMORY | SND_ASYNC | SND_NODEFAULT)` with safe static WAV storage and `SND_PURGE` before drop)**
- [x] **Step 5: Run `cargo test --manifest-path crates/Cargo.toml -p limzshell-native` and verify GREEN**
  Expected: All state machine and Pomodoro tests pass with 0 warnings.

---

### Task 3: Multi-Material Theme System, Notch Geometry, Album Art, 3 Core Tabs & Win32 Orchestration

**Files:**
- Modify: `crates/limzshell-native/src/theme.rs`
- Modify: `crates/limzshell-native/src/spring.rs`
- Modify: `crates/limzshell-native/src/layout.rs`
- Modify: `crates/limzshell-native/src/graphics.rs`
- Modify: `crates/limzshell-native/src/window.rs`

**Interfaces:**
- Consumes: `state_machine::*`, `pomodoro::*`, `bridge::CoreBridge`, `limzshell_core::services::customization::load_customization_or_default`
- Produces: Complete native Top Pill rendering and Win32 interaction host supporting all 5 themes, 5 accents, 3 shapes, 2 borders, scale/size presets, Floating & Notch modes with concave wings, cached `ID2D1Bitmap1` album art, interactive seek, 3 core tabs (`Media`, `Pomodoro`, `Battery`), `PomodoroAlert` & `SystemToast` morphs, hover-to-expand + click-outside collapse, and dev hotkeys (`Ctrl+Alt+P`, `Ctrl+Alt+T`, `Ctrl+Alt+N`, `Ctrl+Alt+Q`).

- [x] **Step 1: Upgrade `theme.rs` with full `ThemePalette` for all 5 surface themes (`Obsidian`, `LiquidGlass`, `DaylightGlass`, `CyberHud`, `WarmStudio`), 5 accent presets (with WCAG AA overrides on `DaylightGlass`), 2 border styles (`Subtle`, `Crisp`), 3 shape profiles (`Pill`, `Squircle`, `Sharp`), theme/layout cycling helpers, and automated WCAG AA contrast unit tests (`>= 4.5:1`)**
- [x] **Step 2: Upgrade `spring.rs` so `PillAnimator` animates numeric `(width, height, top_radius, bottom_radius, expand_progress)` with `ShellAnimationStyle` (`Smooth`, `Snappy`, `Reduced`)**
- [x] **Step 3: Upgrade `layout.rs` using Taffy for `IdleLayout` (clock, optional mini-art/dot, media title or exclusive Pomodoro badge, optional laptop battery), `ExpandedLayout` (header date/time + 3 tab buttons + close chevron, plus tab-specific bodies for `Media`, `Pomodoro`, `Battery`), `PomodoroAlertLayout`, `SystemToastLayout`, expanded `HitTarget` enum, and interactive seek coordinate math + unit tests**
- [x] **Step 4: Upgrade `graphics.rs` with unified Notch + concave shoulder wing `ID2D1PathGeometry1` (zero seam/double-alpha), `LiquidGlass` specular sheen, `CyberHud` micro-grid, `ID2D1Bitmap1` album art cache + rounded layer clip, interactive seek scrubber visual, circular Pomodoro progress ring, Battery device rows, and Priority 2 / Priority 5 morph banners**
- [x] **Step 5: Upgrade `window.rs` with `ShellCustomizationConfig` startup load, `WM_TIMER` grace timers (`hover_expand = 200ms`, `hover_collapse = 360ms`, `toast_expire = 3500ms`, `pomodoro_tick = 1000ms`), interactive seek pointer capture (`SetCapture`/`ReleaseCapture`), mouse wheel + arrow key tab cycling, `WM_POWERBROADCAST` instant battery wakeup, lock-free on-demand `WH_MOUSE_LL` click-outside collapse while pinned expanded, and hotkeys `Ctrl+Alt+P`, `Ctrl+Alt+T`, `Ctrl+Alt+N`, `Ctrl+Alt+Q`**
- [x] **Step 6: Run `cargo test --manifest-path crates/Cargo.toml` and `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings`**
  Expected: All unit tests pass with 0 clippy warnings.

---

### Task 4: Quality Audits, Full 13-Gate Verification, Release Metrics & Phase 2A Report

**Files:**
- Create: `crates/Phase2A_TopPill_Report.md`

- [x] **Step 1: Run `/ponytail-review`, `antislop`, `antislop-code`, `antislop-ui`, and `anti-slop-design` audits on full `git diff` (check WCAG AA on `DaylightGlass`, zero placeholder tabs, zero Notch alpha seam, zero `.unwrap()` in non-test code, clean comments, zero em dashes)**
- [x] **Step 2: Execute all 13 verification commands after `. .\use-env.ps1` across Frontend, `src-tauri`, and `crates/`**
- [x] **Step 3: Measure `crates/target/release/limzshell-native.exe` binary size, Idle Private Working Set (`< 22 MB`), and settled Idle CPU (`0.0%`)**
- [x] **Step 4: Write `crates/Phase2A_TopPill_Report.md` using `humanizer` with architecture summary, 13-gate results, RAM/CPU/size measurements, dev hotkey guide, and Windows 11 manual visual checklist; confirm clean `git status` with zero leftover temporary files (leave uncommitted for user manual visual review)**
