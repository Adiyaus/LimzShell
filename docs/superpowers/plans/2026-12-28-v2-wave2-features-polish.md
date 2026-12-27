# LimzShell v2 Wave 2 Features & Visual Polish Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans (inline execution with TDD) to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver Wave 2 Features and Visual Polish (I4 Active Audio Output Switcher, I5 Task Manager Launch Button, I2 Dynamic Content-Adaptive Top Pill, and I6 Direct2D Micro-Polish + Ambient Album Art Tint) in `crates/limzshell-core` and `crates/limzshell-native`.

**Architecture:** Extend `limzshell-core` audio models and WASAPI endpoint inspection with `AudioOutputKind` and clean display formatting, expose non-blocking async snapshot/refresh/switch methods through `CoreBridge`, add compact native Win32/Direct2D controls and `ControlCenterSubView::AudioOutputs` in `bottom-dock`, refactor `TopPillStateMachine` morph targets to adapt dynamically per tab and item count via `ExpandedContentContext`, and add cached per-track ambient album tint plus tactile slider/rim-light polish.

**Tech Stack:** Rust (`edition = "2021"`), `windows` crate (Win32, WASAPI, Direct2D, DirectWrite, DirectComposition, ShellExecuteW), `taffy`, `serde`.

**Spec:** `DESIGN.md` (Stealth Matte Obsidian default, 5 themes, concentric radii, zero `backdrop-filter`, WCAG AA contrast, tabular numerals, 120Hz spring morphing).

## Global Constraints

- Zero non-test `.unwrap()` (`#![cfg_attr(not(test), deny(clippy::unwrap_used))]`).
- Zero warnings under `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings`.
- Zero em dash characters in code comments, docs, or UI copy (`R-02`).
- Zero hardcoded colors outside `ThemePalette` except clamped theme-aware ambient album art tint.
- Preserve all Wave 1 fixes (I1 autostart, I3 brightness, I7 idle auto-hide, I8 SMTC detection).
- Keep all verification commands passing: `cargo fmt -- --check`, `cargo clippy`, `cargo test`, `cargo check --bins`.

## Review Focus

- Empty or non-chromatic album art buffers (0x0, pure black, pure white, grayscale) must return `None` from tint extraction without panic or divide-by-zero.
- `AudioOutputDevice` with missing WASAPI `PKEY_AudioEndpoint_FormFactor` or noisy driver names must fall back cleanly to name heuristics and non-empty labels.
- Launching `taskmgr.exe` from an `asInvoker` process must use Win32 `ShellExecuteW` (never `std::process::Command`), avoiding `ERROR_ELEVATION_REQUIRED`.
- Compact, Default, and Large `ShellSizePreset` values with 0, 1, 2, and 3+ items on every Top Pill tab must stay within `TOP_PILL_CANVAS_WIDTH` x `TOP_PILL_CANVAS_HEIGHT` with zero rect overlap or clipping.
- Switching audio output devices or toggling `AudioOutputs` subview must keep `RightControlsPanelLayout` bounds non-overlapping and hit-testing exact.

---

### Task 1: I4 Core Audio Output Classification & Clean Labels

**Files:**
- Modify: `crates/limzshell-core/src/models/controls.rs`
- Modify: `crates/limzshell-core/src/models/mod.rs`
- Modify: `crates/limzshell-core/src/services/controls/audio.rs`

**Interfaces:**
- Produces: `AudioOutputKind` enum (`Speakers`, `Headphones`, `Headset`, `Bluetooth`, `Display`, `Other`), `AudioOutputDevice.kind: AudioOutputKind` (with `#[serde(default)]`), `classify_audio_output_kind(form_factor: Option<u32>, name: &str) -> AudioOutputKind`, `format_audio_output_label(name: &str) -> String`.

- [ ] **Step 1: Write failing unit tests in `crates/limzshell-core/src/services/controls/audio.rs`**
  Test `classify_audio_output_kind` for WASAPI form factors (Speakers=1, Headphones=3, Headset=5, DigitalAudioDisplayDevice=9), Bluetooth name overrides, fallback heuristics, and `format_audio_output_label` trimming/noise cleanup.
- [ ] **Step 2: Run tests to verify RED**
  Run: `cargo test --manifest-path crates/Cargo.toml -p limzshell-core audio`
  Expected: FAIL (undefined symbols `AudioOutputKind`, `classify_audio_output_kind`, `format_audio_output_label`).
- [ ] **Step 3: Implement `AudioOutputKind`, `AudioOutputDevice.kind`, `classify_audio_output_kind`, `format_audio_output_label`, and `PKEY_AUDIO_ENDPOINT_FORM_FACTOR` lookup**
  Update `controls.rs`, `models/mod.rs` test struct literal, and `audio.rs`.
- [ ] **Step 4: Run tests to verify GREEN**
  Run: `cargo test --manifest-path crates/Cargo.toml -p limzshell-core`
  Expected: PASS.

---

### Task 2: I4 Native Bridge, Icons & Control Center Audio Output Switcher

**Files:**
- Modify: `crates/limzshell-native/src/icons.rs`
- Modify: `crates/limzshell-native/src/bridge.rs`
- Modify: `crates/limzshell-native/src/dock_state.rs`
- Modify: `crates/limzshell-native/src/dock_layout.rs`
- Modify: `crates/limzshell-native/src/dock_graphics.rs`
- Modify: `crates/limzshell-native/src/dock_window.rs`

**Interfaces:**
- Consumes: `AudioOutputDevice`, `AudioOutputKind`, `list_audio_output_devices_core`, `set_default_audio_device_core`, `format_audio_output_label`.
- Produces: `LucideIcon::{Headphones, Speaker, Monitor, ExternalLink}`, `CORE_EVENT_AUDIO_OUTPUTS`, `CoreBridge::{audio_output_devices_snapshot, refresh_audio_outputs_async, set_default_audio_output_async}`, `ControlCenterSubView::AudioOutputs`, `DockHitTarget::CcAudioOutputChip`, `RightControlsPanelLayout.vol_output_chip`.

- [ ] **Step 1: Write failing unit tests in `dock_state.rs` and `dock_layout.rs`**
  Test `right_controls_target_height(ControlCenterSubView::AudioOutputs, 0)`, non-overlapping bounds of `vol_label`, `vol_output_chip`, and `vol_value`, hit-testing `DockHitTarget::CcAudioOutputChip`, and `AudioOutputs` subview row hit-testing.
- [ ] **Step 2: Run tests to verify RED**
  Run: `cargo test --manifest-path crates/Cargo.toml -p limzshell-native audio_output`
  Expected: FAIL (missing `AudioOutputs`, `CcAudioOutputChip`, `vol_output_chip`).
- [ ] **Step 3: Implement icons, bridge async methods, state, layout, graphics rendering, and window event handling**
  Wire `vol_output_chip` on Master Volume row, `ControlCenterSubView::AudioOutputs` list with checkmark on default device, click-to-switch default output, auto-refresh on Control Center open and audio HUD updates.
- [ ] **Step 4: Run tests to verify GREEN**
  Run: `cargo test --manifest-path crates/Cargo.toml -p limzshell-native`
  Expected: PASS.

---

### Task 3: I5 System Monitor Task Manager Button

**Files:**
- Modify: `crates/limzshell-native/src/bridge.rs`
- Modify: `crates/limzshell-native/src/dock_layout.rs`
- Modify: `crates/limzshell-native/src/dock_graphics.rs`
- Modify: `crates/limzshell-native/src/dock_window.rs`

**Interfaces:**
- Consumes: `LucideIcon::ExternalLink`.
- Produces: `launch_task_manager()`, `DockHitTarget::LeftSystemTaskManagerButton`, `LeftSystemPanelLayout.task_manager_btn`.

- [ ] **Step 1: Write failing unit test in `dock_layout.rs`**
  Test `task_manager_btn` sits right-aligned on `proc_header` row opposite "TOP PROCESSES", stays inside `bounds`, does not overlap `proc_header` title or `proc_rows`, keeps bottom dead space invariant intact, and resolves `DockHitTarget::LeftSystemTaskManagerButton`.
- [ ] **Step 2: Run test to verify RED**
  Run: `cargo test --manifest-path crates/Cargo.toml -p limzshell-native task_manager`
  Expected: FAIL.
- [ ] **Step 3: Implement `task_manager_btn` layout, rendering, `ShellExecuteW("open", "taskmgr.exe")`, and click handler**
  On click, invoke `launch_task_manager()` and collapse `LeftSystem` flyout cleanly.
- [ ] **Step 4: Run tests to verify GREEN**
  Run: `cargo test --manifest-path crates/Cargo.toml -p limzshell-native`
  Expected: PASS.

---

### Task 4: I2 Dynamic Content-Adaptive Top Pill

**Files:**
- Modify: `crates/limzshell-native/src/state_machine.rs`
- Modify: `crates/limzshell-native/src/layout.rs`
- Modify: `crates/limzshell-native/src/window.rs`

**Interfaces:**
- Produces: `ExpandedContentContext`, `compute_expanded_dimensions(metrics: TopPillSizeMetrics, ctx: ExpandedContentContext) -> (f32, f32)`, updated `compute_morph_target(...)`.

- [ ] **Step 1: Write failing unit tests in `state_machine.rs` and `layout.rs`**
  Test adaptive dimensions per tab (Media empty vs active, Pomodoro, Stash 0/1/2/3+, Battery 0/1/2/3+, Notifications 0/1/2/3+), empty vs populated height delta, and zero rect overflow across `Compact`, `Default`, and `Large` presets in both `Top` and `Bottom` bar positions.
- [ ] **Step 2: Run tests to verify RED**
  Run: `cargo test --manifest-path crates/Cargo.toml -p limzshell-native adaptive`
  Expected: FAIL.
- [ ] **Step 3: Implement `ExpandedContentContext`, `compute_expanded_dimensions`, adaptive row heights in `layout.rs`, and live wiring in `window.rs`**
  Ensure single-item rows do not stretch to fill 3-row space, and compact Media tab fits without overlap.
- [ ] **Step 4: Run tests to verify GREEN**
  Run: `cargo test --manifest-path crates/Cargo.toml -p limzshell-native`
  Expected: PASS.

---

### Task 5: I6 UI/UX Micro-Polish & Ambient Album Art Tint

**Files:**
- Modify: `crates/limzshell-native/src/theme.rs`
- Modify: `crates/limzshell-native/src/graphics.rs`
- Modify: `crates/limzshell-native/src/dock_graphics.rs`

**Interfaces:**
- Produces: `extract_ambient_album_tint(rgba: &[u8], width: u32, height: u32, is_light: bool) -> Option<Rgba>` cached per track in `CachedAlbumArt`.

- [ ] **Step 1: Write failing unit tests in `graphics.rs`**
  Test `extract_ambient_album_tint` for empty buffer, 0 dimensions, pure black, pure white, saturated red/blue images in Dark and Light themes, verifying alpha and luminance clamping.
- [ ] **Step 2: Run tests to verify RED**
  Run: `cargo test --manifest-path crates/Cargo.toml -p limzshell-native ambient_album_tint`
  Expected: FAIL.
- [ ] **Step 3: Implement ambient tint extraction + per-track caching, subtle Media tab gradient wash + album art border, consistent rim lights in `dock_graphics.rs`, tactile slider thumb halos, and tabular numeric audit**
- [ ] **Step 4: Run tests to verify GREEN**
  Run: `cargo test --manifest-path crates/Cargo.toml`
  Expected: PASS.

---

### Task 6: Final Audit & Full Native Verification

- [ ] **Step 1: Run `/antislop`, `/antislop-code`, `/antislop-ui`, `/anti-slop-design`, and `/ponytail-review` checks on `git diff`**
  Verify zero non-test `.unwrap()`, zero dead code, zero em dashes, zero hardcoded clash colors, and clean `git status`.
- [ ] **Step 2: Run full verification suite**
  - `cargo fmt --manifest-path crates/Cargo.toml -- --check`
  - `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings`
  - `cargo test --manifest-path crates/Cargo.toml`
  - `cargo check --manifest-path crates/Cargo.toml --bins`
  Expected: 100% PASS, 0 warnings.
