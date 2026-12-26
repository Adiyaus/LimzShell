# LimzShell v2.0 Phase 1 Core Workspace Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Establish the `crates/` Cargo workspace, extract clean Phase 1 backend foundation modules into `limzshell-core` with RAM diet optimizations, keep `src-tauri` (v1.7.x) 100% compatible with identical `ts-rs` IPC bindings, and promote/wire `limzshell-native` to share `limzshell-core` under the `< 18 MB` idle Private Working Set and `0.0%` idle CPU budget.

**Architecture:** `crates/Cargo.toml` hosts `limzshell-core` and `limzshell-native` without touching `src-tauri/target/`. `limzshell-core` exposes `events` (`ShellEvent`, `ShellEventSink`), `runtime` (`build_lean_tokio_runtime`), `models` (conditional `ts-export` feature), `os` (`wic`, `diagnostics`, `caffeine`, `privacy`), and `services` (`media`, `battery`, `stats`, `icon_cache`). `src-tauri` consumes `limzshell-core` with `features = ["ts-export"]` through thin Tauri command adapters, while `crates/limzshell-native` consumes `limzshell-core` without `ts-rs` via a Win32 `PostMessageW` `NativeEventSink`.

**Tech Stack:** Rust 2021, Cargo Workspace (resolver 2), `windows = "0.58"`, `windows-core = "0.58"`, `serde`, `serde_json`, `tokio`, `sysinfo`, `base64`, `tracing`, `tracing-subscriber`, `tracing-appender`, `taffy = "0.7"`, optional `ts-rs = "12"`.

**Spec:** `AGENTS.md`, `DESIGN.md`, `crates/limzshell-native-poc/PoC_Report.md`, and user Phase 1 execution specification.

## Global Constraints

- Workspace lives at `crates/Cargo.toml` (`members = ["limzshell-core", "limzshell-native"]`, `resolver = "2"`), never root `Cargo.toml`.
- `src-tauri/Cargo.toml` depends on `limzshell-core = { path = "../crates/limzshell-core", features = ["ts-export"] }`; `src-tauri/target/` and all CI/build scripts remain untouched.
- `crates/limzshell-core/Cargo.toml` has ZERO `tauri`, `wry`, `tao`, or `webview2` dependencies; `ts-rs` is strictly behind optional `ts-export = ["dep:ts-rs"]`.
- `src/types/ipc.generated.ts` is NEVER manually edited and `npm run check:ipc` must pass with zero diff.
- `#![cfg_attr(not(test), deny(clippy::unwrap_used))]` is enforced on `limzshell-core` and `limzshell-native`; zero `.unwrap()` in `src-tauri` production code.
- `crates/target/release/limzshell-native.exe` must stay `< 18 MB` idle Private Working Set and `0.0%` idle CPU.
- Use plain ASCII arrows (`->`) and zero em dash characters in all Markdown documents, code comments, and UI copy.

## Review Focus

- Hex/hash browser AUMIDs (such as `F0DC299D809B9C88`) when Shell lookup fails or returns a hex string must fall back cleanly to `"Web Browser"` and never leak raw hex to UI.
- `BoundedIconCache` negative caching (`Some(None)`) must remain distinguishable from cache misses (`None`) after migrating storage from Base64 `String` to raw PNG `Vec<u8>`.
- `limzshell-core` `os::privacy` must remain 100% passive (Registry only) while preserving live `mic_muted` status in `src-tauri` via callback injection.
- `limzshell-core` `services::media` delayed resync (300ms + 900ms) and shutdown must operate cleanly without a Tauri runtime so both Tauri and Native hosts share identical SMTC behavior.
- `IDXGIDevice3::Trim()` in `limzshell-native` must only trigger after the spring animator settles into quiet idle so 120Hz morphing frames are never stalled.

---

### Task 1: Workspace Scaffold, Event Bus, Lean Runtime, and Shared Models

**Files:**
- Create: `crates/Cargo.toml`, `crates/.gitignore`
- Create: `crates/limzshell-core/Cargo.toml`, `crates/limzshell-core/src/lib.rs`, `crates/limzshell-core/src/events.rs`, `crates/limzshell-core/src/runtime.rs`
- Create: `crates/limzshell-core/src/models/{mod,appearance,controls,dock,media,search,stash,system}.rs`
- Modify: `src-tauri/Cargo.toml`, `src-tauri/src/models/mod.rs` (delete moved domain files under `src-tauri/src/models/`)

**Interfaces:**
- Produces: `limzshell_core::events::{ShellEvent, ShellEventSink}`, `limzshell_core::runtime::{build_lean_tokio_runtime, LEAN_WORKER_THREADS, LEAN_MAX_BLOCKING_THREADS}`, `limzshell_core::models::*`.

- [x] **Step 1: Create `crates/Cargo.toml`, `crates/.gitignore`, and `crates/limzshell-core/Cargo.toml`**
- [x] **Step 2: Write `events.rs` and `runtime.rs` with unit tests verifying event emission and lean runtime thread config (`worker_threads = 2`, `max_blocking_threads = 4`)**
- [x] **Step 3: Move domain models from `src-tauri/src/models/` to `crates/limzshell-core/src/models/` with `#[cfg_attr(feature = "ts-export", ...)]` and re-export in `src-tauri/src/models/mod.rs`**
- [x] **Step 4: Run `cargo test --manifest-path crates/limzshell-core/Cargo.toml` and `npm run check:ipc`**
  Expected: All model/runtime/event tests pass and `npm run check:ipc` exits 0 with zero diff on `src/types/ipc.generated.ts`.

---

### Task 2: Extract Core OS Modules (`wic`, `diagnostics`, `caffeine`, `privacy`)

**Files:**
- Create: `crates/limzshell-core/src/os/{mod,wic,diagnostics,caffeine,privacy}.rs`
- Modify: `src-tauri/src/os/{wic,diagnostics,caffeine,privacy}.rs`, `src-tauri/src/os/mod.rs`

**Interfaces:**
- Consumes: `limzshell_core::events::{ShellEvent, ShellEventSink}`, `limzshell_core::models::{CaffeinePreset, CaffeineStatus, DropzoneImageFormat, PrivacyIndicatorState}`.
- Produces:
  - `os::wic`: raw PNG/RGBA helpers (`encode_wic_source_to_png_bytes`, `image_bytes_to_png_bytes`, `image_bytes_to_rgba`, `hicon_to_png_bytes`, `hbitmap_to_png_bytes_with_factory`, `png_bytes_to_data_uri`) plus existing data URI and dropzone helpers.
  - `os::diagnostics`: `init_logging`, `log_boot_step`, `resolve_log_dir`, `read_windows_os_summary`, `redact_user_paths`, `tail_lines`, `read_recent_log_tail`, `DiagnosticsReportInput`, `format_diagnostics_report_text`.
  - `os::caffeine`: `init_caffeine_subsystem(Arc<dyn ShellEventSink>)`, `shutdown_caffeine()`, `get_caffeine_status(...)`, `set_caffeine_preset(...)`.
  - `os::privacy`: `init_privacy_subsystem(Arc<dyn ShellEventSink>, Arc<dyn Fn() -> bool + Send + Sync>)`, `notify_privacy_refresh()`, `shutdown_privacy_monitor()`, `get_privacy_status(...)`.

- [x] **Step 1: Write TDD tests in `crates/limzshell-core/src/os/wic.rs` for `image_bytes_to_png_bytes` and `image_bytes_to_rgba` alongside moved WIC tests**
- [x] **Step 2: Implement `os/wic.rs`, `os/diagnostics.rs`, `os/caffeine.rs`, and `os/privacy.rs` in `limzshell-core`**
- [x] **Step 3: Replace `src-tauri/src/os/{wic,diagnostics,caffeine,privacy}.rs` with thin Tauri adapters and shared `TauriEventSink`**
- [x] **Step 4: Run `cargo test --manifest-path crates/limzshell-core/Cargo.toml` and `cargo test --manifest-path src-tauri/Cargo.toml`**
  Expected: All core and Tauri tests pass with zero warnings.

---

### Task 3: Extract Core Services (`media`, `battery`, `stats`, `icon_cache`) and Core RAM Diet

**Files:**
- Create: `crates/limzshell-core/src/services/{mod,media,battery,stats,icon_cache}.rs`
- Modify: `src-tauri/src/commands/media.rs`, `src-tauri/src/commands/battery.rs`, `src-tauri/src/commands/system/{stats,icon_cache,win32_icons,mod}.rs`, `src-tauri/src/commands/search/indexer.rs`

**Interfaces:**
- Consumes: `limzshell_core::events::{ShellEvent, ShellEventSink}`, `limzshell_core::os::wic`, `limzshell_core::models::*`.
- Produces:
  - `services::media`: `MediaAction`, `MediaSharedState`, `start_media_watcher`, `format_source_app_name`, `format_source_app_name_with_resolver`, `format_mm_ss`, `progress_ratio`, `perform_transport_command`, `perform_seek_position`, `invalidate_and_resync_after_skip`, timeline helpers.
  - `services::battery`: `BatterySharedState`, `start_battery_watcher`, `notify_power_status_changed`, `collect_all_batteries`, `bt_battery_lookup_by_name`, pure merge/parse helpers.
  - `services::stats`: `SystemSharedState`, `SystemMetricsInner`, `ProcessSample`, `PROCESS_TABLE_IDLE_COOLDOWN`, `should_release_process_table`, `format_clean_app_name`, `aggregate_running_app_usage`, `normalize_app_key`.
  - `services::icon_cache`: `BoundedIconCache` storing `Option<Vec<u8>>` PNG bytes with `get_png_bytes`, `insert_png_bytes`, `get_data_uri`, `insert_data_uri`.

- [x] **Step 1: Write TDD tests in `services/media.rs` for raw hex AUMID resolution (e.g. `F0DC299D809B9C88`), popular AUMID mappings (Spotify, Chrome, Edge, Firefox, Brave, Opera, Vivaldi, Zephium, VLC, Media Player), and executable basenames**
- [x] **Step 2: Write TDD tests in `services/icon_cache.rs` for raw PNG bytes <-> data URI round-trip, negative cache hits, and LRU eviction**
- [x] **Step 3: Implement `services/{media,battery,stats,icon_cache}.rs` in `limzshell-core`**
- [x] **Step 4: Wire `src-tauri` media, battery, stats, icon_cache, win32_icons, and search indexer to `limzshell-core` (storing raw PNG bytes in `BoundedIconCache`)**
- [x] **Step 5: Run `cargo test --manifest-path crates/limzshell-core/Cargo.toml` and `cargo test --manifest-path src-tauri/Cargo.toml`**
  Expected: All unit tests pass, zero duplicate core logic remains in `src-tauri`.

---

### Task 4: Promote `limzshell-native-poc` -> `crates/limzshell-native`, Wire to `limzshell-core`, and Add `IDXGIDevice3::Trim()`

**Files:**
- Create: `crates/limzshell-native/{Cargo.toml,src/{main,window,graphics,layout,spring,theme,bridge}.rs}`
- Delete: `crates/limzshell-native-poc/`

**Interfaces:**
- Consumes: `limzshell_core::events::{ShellEvent, ShellEventSink}`, `limzshell_core::models::MediaState`, `limzshell_core::services::media::{MediaAction, MediaSharedState, format_mm_ss, progress_ratio, start_media_watcher}`.
- Produces: Native release executable `crates/target/release/limzshell-native.exe` wired directly to `limzshell-core` with `NativeEventSink` (`WM_APP_CORE_EVENT`) and idle `IDXGIDevice3::Trim()`.

- [x] **Step 1: Migrate `crates/limzshell-native-poc/` to `crates/limzshell-native/`, drop local `smtc.rs`, and remove `crates/limzshell-native-poc/`**
- [x] **Step 2: Implement `bridge.rs` (`NativeEventSink` + `CoreBridge`) connecting `limzshell_core::services::media` to `PostMessageW(hwnd, WM_APP_CORE_EVENT, ...)`**
- [x] **Step 3: Wire `window.rs` to `CoreBridge` and call `graphics.trim_gpu_memory()` (`IDXGIDevice3::Trim()`) once after animation settles into quiet idle**
- [x] **Step 4: Build release binary (`cargo build --release --manifest-path crates/Cargo.toml`) and measure `.exe` size, Idle Private Working Set (`< 18 MB`), and Idle CPU (`0.0%`)**

---

### Task 5: Audit Diff, Full Verification Gate, and Phase 1 Report

**Files:**
- Create: `crates/Phase1_Core_Report.md`

- [x] **Step 1: Run `/ponytail-review` and `antislop-code` audit on full `git diff` (check zero dead code, zero duplication, zero `tauri` leak in `limzshell-core`, clean comments, zero em dashes)**
- [x] **Step 2: Run all 13 verification commands across Frontend, `src-tauri`, and `crates/` workspace**
  Expected: All commands exit 0 with zero warnings and zero IPC drift.
- [x] **Step 3: Write `crates/Phase1_Core_Report.md` (humanized prose, no em dashes, measured metrics, extracted vs deferred module inventory, and manual verification checklist)**
- [x] **Step 4: Verify clean `git status` with zero leftover temporary files**
