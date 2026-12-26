# LimzShell v2.0 Phase 0 Native Top Pill PoC Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a standalone Pure Rust + Win32 + Direct2D 1.1 + DirectWrite + DirectComposition + Taffy Top Pill Proof of Concept in `crates/limzshell-native-poc/` that validates `< 18 MB` RAM, `0.0%` idle CPU, 120 FPS spring morphing, native `WM_NCHITTEST` click-through, non-focus-stealing clicks, and live WinRT SMTC media control.

**Architecture:** A single isolated Rust binary crate (`crates/limzshell-native-poc`) owns a frameless `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` Win32 window positioned top-center on the primary monitor. Pure-logic modules (`theme.rs`, `spring.rs`, `layout.rs`) compute Stealth Matte Obsidian tokens, damped harmonic oscillator morph states, Taffy flexbox geometry, and hit-test targets without Win32 coupling; `graphics.rs` renders DIP-scaled premultiplied-alpha frames via D3D11/DXGI/Direct2D/DirectWrite/DirectComposition; `smtc.rs` runs an event-driven WinRT SMTC worker that posts `WM_APP_MEDIA_UPDATED` to the UI HWND; `window.rs` and `main.rs` coordinate native hit-testing and a hybrid `GetMessageW` / `PeekMessageW + DwmFlush` loop.

**Tech Stack:** Rust (edition 2021, `rustc 1.100.1`), `windows = "0.58"`, `windows-core = "0.58"`, `taffy` (flexbox layout), Win32 + D3D11 + DXGI + Direct2D 1.1 + DirectWrite + DirectComposition + WinRT SMTC.

**Spec:** `DESIGN.md` (Stealth Matte Obsidian tokens, radii, spring presets), `AGENTS.md` (architecture guardrails), `src-tauri/src/commands/media.rs` (read-only SMTC reference), `src-tauri/src/os/window_pos/positioning.rs` (read-only DPI/centering reference).

## Global Constraints

- Git branch must be `feat/v2-native-poc`; zero files may be modified inside `src/`, `src-tauri/`, `package.json`, or `.github/`.
- Zero WebView2, zero Tauri, zero Chromium, zero heavy UI frameworks (`tauri`, `wry`, `tao`, `winit`, `wgpu`, `skia`, `gpui`, `slint`, `iced`).
- Allowed crates: `windows = "0.58"` (minimal features), `windows-core = "0.58"`, and `taffy`.
- Release profile in `crates/limzshell-native-poc/Cargo.toml` must use `opt-level = "s"`, `lto = "thin"`, `codegen-units = 1`, `strip = true`.
- Zero `.unwrap()` in production code outside `#[cfg(test)]`; all Win32/COM/Taffy errors handled explicitly.
- Zero background cursor polling thread; native click-through exclusively via `WM_NCHITTEST` (`HTTRANSPARENT` outside active capsule, `HTCLIENT` inside).
- Visual tokens must match `DESIGN.md`: Stealth Matte Obsidian (`#0D0E12 -> #07080B -> #040507`), rim border `rgba(255, 255, 255, 0.14)`, Indigo accent `#8B9DFF`, `Segoe UI Variable` / `Segoe UI`, idle height `34px` / radius `17px` (adaptive width `186px..360px`), expanded `420x148px` / radius `26px`, zero premultiplied-alpha edge fringe.
- Use `->` instead of LaTeX arrows and zero em dash characters (`R-02`) across docs, comments, and UI copy.

## Review Focus

- Multi-monitor negative coordinates in `WM_NCHITTEST`: `lparam` low/high words must be decoded as signed `i16` before casting to `i32`, otherwise secondary monitors left/above primary misclassify clicks.
- Frame drops or negative/NaN `dt` in spring physics: `dt` must be sanitized (`0.0` for non-finite/negative, clamped to `<= 0.033s`) so the oscillator never explodes or outputs NaN.
- Device lost (`DXGI_ERROR_DEVICE_REMOVED` / `DXGI_ERROR_DEVICE_RESET` / `D2DERR_RECREATE_TARGET`) during RDP, sleep/resume, or GPU driver reset: `GraphicsEngine` must release and rebuild D3D11/DXGI/D2D/DComp resources without panicking.
- Empty or missing SMTC session and very long Unicode track titles: layout and text trimming must clamp widths cleanly and show the honest `"No Media Playing"` fallback with zero overflow or empty control glitches.
- Premultiplied-alpha compositing and text AA on transparent DComp surfaces: backbuffer must clear to `(0, 0, 0, 0)`, stroke 1px rim inset by `0.5 DIP`, and use Direct2D `GRAYSCALE` text antialiasing to avoid dark fringe halos.

---

### Task 1: Crate Scaffold, Theme Tokens & Pure Logic Modules (TDD)

**Files:**
- Create: `crates/limzshell-native-poc/.gitignore`
- Create: `crates/limzshell-native-poc/Cargo.toml`
- Create: `crates/limzshell-native-poc/src/theme.rs`
- Create: `crates/limzshell-native-poc/src/spring.rs`
- Create: `crates/limzshell-native-poc/src/layout.rs`
- Create: `crates/limzshell-native-poc/src/main.rs` (minimal test harness stub until Task 4)

**Interfaces:**
- Produces in `theme.rs`:
  - `pub struct Rgba { pub r: f32, pub g: f32, pub b: f32, pub a: f32 }`
  - `impl Rgba { pub const fn from_hex(hex: u32, alpha: f32) -> Self; pub const fn to_d2d(self) -> D2D1_COLOR_F; }`
  - Obsidian palette & dimension constants (`CANVAS_WIDTH`, `CANVAS_HEIGHT`, `TOP_MARGIN`, `PILL_TOP_INSET`, `IDLE_HEIGHT`, `IDLE_RADIUS`, `IDLE_MIN_WIDTH`, `IDLE_MAX_WIDTH`, `EXPANDED_WIDTH`, `EXPANDED_HEIGHT`, `EXPANDED_RADIUS`).
- Produces in `spring.rs`:
  - `pub struct SpringValue { pub position: f32, pub velocity: f32, pub target: f32, pub stiffness: f32, pub damping: f32, pub mass: f32 }`
  - `impl SpringValue { pub const fn new(initial: f32, stiffness: f32, damping: f32, mass: f32) -> Self; pub fn set_target(&mut self, target: f32); pub fn snap_to(&mut self, value: f32); pub fn step(&mut self, dt_secs: f32, reduced_motion: bool); pub fn is_settled(&self, pos_eps: f32, vel_eps: f32) -> bool; }`
  - `pub struct PillAnimator` combining `width`, `height`, `radius`, `expand_progress` with `set_targets(...)`, `step(dt, reduced_motion)`, `is_active() -> bool`.
- Produces in `layout.rs`:
  - `pub struct RectF { pub x: f32, pub y: f32, pub width: f32, pub height: f32 }`
  - `pub enum HitTarget { Outside, PillBody, Prev, PlayPause, Next, Close }`
  - `pub struct IdleLayout { pub pill: RectF, pub clock: RectF, pub separator: RectF, pub media_dot: RectF, pub media_label: RectF }`
  - `pub struct ExpandedLayout { pub pill: RectF, pub header_time: RectF, pub source_badge: RectF, pub close_btn: RectF, pub divider: RectF, pub title: RectF, pub artist: RectF, pub progress_track: RectF, pub time_label: RectF, pub prev_btn: RectF, pub play_pause_btn: RectF, pub next_btn: RectF }`
  - `pub fn compute_idle_width(media_label: Option<&str>) -> f32`
  - `pub fn compute_idle_layout(canvas_width: f32, pill_width: f32) -> Result<IdleLayout, String>`
  - `pub fn compute_expanded_layout(canvas_width: f32) -> Result<ExpandedLayout, String>`
  - `pub fn compute_morph_pill_rect(canvas_width: f32, width: f32, height: f32) -> RectF`
  - `pub fn hit_test_point(x: f32, y: f32, pill_rect: RectF, expanded: bool, expanded_layout: Option<&ExpandedLayout>) -> HitTarget`

- [x] **Step 1: Scaffold `crates/limzshell-native-poc/Cargo.toml` and `.gitignore`**
- [x] **Step 2: Write failing TDD unit tests in `theme.rs`, `spring.rs`, and `layout.rs` (including Review Focus edge cases: NaN/huge `dt`, negative coordinates, long labels)**
- [x] **Step 3: Run `cargo test --manifest-path crates/limzshell-native-poc/Cargo.toml` and verify RED failure**
- [x] **Step 4: Implement minimal `theme.rs`, `spring.rs`, and `layout.rs` to satisfy all tests with zero `.unwrap()` in non-test code**
- [x] **Step 5: Run `cargo test --manifest-path crates/limzshell-native-poc/Cargo.toml` and verify GREEN pass**

---

### Task 2: Direct2D 1.1 + DirectWrite + DirectComposition Renderer (`src/graphics.rs`)

**Files:**
- Create: `crates/limzshell-native-poc/src/graphics.rs`

**Interfaces:**
- Consumes: `theme::*`, `layout::{IdleLayout, ExpandedLayout, RectF, HitTarget}`, `smtc::MediaSnapshot` (or lightweight `RenderState` struct).
- Produces:
  - `pub struct RenderState<'a>` (morph rect, radius, `expand_progress`, `clock_text`, `date_time_text`, `media_title`, `media_artist`, `source_app`, `has_session`, `is_playing`, `progress_ratio`, `time_text`, `hovered: HitTarget`, `pressed: HitTarget`, `idle_layout: &'a IdleLayout`, `expanded_layout: &'a ExpandedLayout`)
  - `pub struct GraphicsEngine`
  - `impl GraphicsEngine { pub fn new(hwnd: HWND, width_px: u32, height_px: u32, scale: f32) -> Result<Self, String>; pub fn resize(&mut self, width_px: u32, height_px: u32, scale: f32) -> Result<(), String>; pub fn render(&mut self, state: &RenderState<'_>) -> Result<(), String>; }`

- [x] **Step 1: Implement D3D11 (HW + WARP fallback) -> DXGI `CreateSwapChainForComposition` (`B8G8R8A8_UNORM`, `PREMULTIPLIED`, `FLIP_SEQUENTIAL`) -> D2D1 1.1 DeviceContext (`D2D1_UNIT_MODE_DIPS`, Grayscale text AA) -> DirectWrite cached formats with ellipsis trimming & tabular numerals -> DirectComposition visual commit**
- [x] **Step 2: Implement Obsidian linear gradient chassis, inset 1px rim border (`0.5 DIP` inset), vector `ID2D1PathGeometry` glyphs (`Prev`, `Play`, `Pause`, `Next`, `Close`), idle/expanded cross-fade clipping, hover/pressed button states, and `DXGI_ERROR_DEVICE_REMOVED`/`RESET` recovery**
- [x] **Step 3: Run `cargo check --manifest-path crates/limzshell-native-poc/Cargo.toml` and verify zero errors/warnings**

---

### Task 3: Event-Driven WinRT SMTC Media Bridge (`src/smtc.rs`)

**Files:**
- Create: `crates/limzshell-native-poc/src/smtc.rs`

**Interfaces:**
- Produces:
  - `pub const WM_APP_MEDIA_UPDATED: u32 = WM_APP + 1;`
  - `pub struct MediaSnapshot` (`has_session`, `is_playing`, `title`, `artist`, `source_app`, `position_secs`, `duration_secs`, `start_100ns`, `end_100ns`, `pos_100ns`, `last_updated_100ns`)
  - `pub enum MediaAction { PlayPause, Next, Previous }`
  - `pub struct SmtcBridge` with `start(hwnd: HWND) -> Self`, `snapshot(&self) -> MediaSnapshot`, `send_action(&self, action: MediaAction)`, `shutdown(&mut self)`
  - Pure tested helpers: `format_source_app_name(&str) -> Option<String>`, `compute_timeline_secs(...) -> (f64, f64)`, `format_mm_ss(f64) -> String`, `progress_ratio(f64, f64) -> f32`.

- [x] **Step 1: Write failing unit tests in `smtc.rs` for `format_source_app_name`, `compute_timeline_secs`, `format_mm_ss`, and `progress_ratio`**
- [x] **Step 2: Run `cargo test` and verify RED failure**
- [x] **Step 3: Implement pure helpers and lightweight event-driven MTA worker thread subscribing to SMTC manager/session events and posting `WM_APP_MEDIA_UPDATED` via `PostMessageW`**
- [x] **Step 4: Run `cargo test` and verify GREEN pass**

---

### Task 4: Win32 Frameless Overlay Host (`src/window.rs`) & Hybrid Event Loop (`src/main.rs`)

**Files:**
- Create: `crates/limzshell-native-poc/src/window.rs`
- Modify: `crates/limzshell-native-poc/src/main.rs`

**Interfaces:**
- Consumes: `theme`, `spring::PillAnimator`, `layout::*`, `graphics::{GraphicsEngine, RenderState}`, `smtc::{SmtcBridge, MediaAction, WM_APP_MEDIA_UPDATED}`.
- Produces:
  - `pub fn compute_top_center_bounds(mon_left: i32, mon_top: i32, mon_width: i32, scale: f32) -> (i32, i32, u32, u32)` (unit-tested for 1.0x/1.25x/1.5x and negative monitor origins)
  - `pub fn decode_lparam_coords(lparam: LPARAM) -> (i32, i32)` (unit-tested for negative signed `i16` screen coordinates)
  - `pub struct TopPillHost` managing HWND, `GraphicsEngine`, `SmtcBridge`, `PillAnimator`, hover/press state, adaptive `WM_TIMER` clock/timeline cadence, `WM_NCHITTEST` native click-through, `WM_MOUSEACTIVATE -> MA_NOACTIVATE`, `WM_DPICHANGED`, `WM_POWERBROADCAST`, `WM_HOTKEY` (`Ctrl+Alt+Q` quit), `WM_RBUTTONUP` clean exit.
  - Hybrid `main()` loop: blocking `GetMessageW` when settled (`0.0%` CPU), `PeekMessageW` + spring step + render + `DwmFlush` when animating.

- [x] **Step 1: Write failing unit tests in `window.rs` for `decode_lparam_coords` (including negative multi-monitor screen coords) and `compute_top_center_bounds`**
- [x] **Step 2: Run `cargo test` and verify RED failure**
- [x] **Step 3: Implement `window.rs` and `main.rs`**
- [x] **Step 4: Run `cargo test` and `cargo build` to verify compilation and tests pass**

---

### Task 5: Audit, Verification Gate & Humanized PoC Report

**Files:**
- Create: `crates/limzshell-native-poc/PoC_Report.md`

- [x] **Step 1: Run `/ponytail-review`, `antislop`, `antislop-code`, `antislop-ui`, and `anti-slop-design` audit over all files in `crates/limzshell-native-poc/` and apply any cleanups**
- [x] **Step 2: Run full Verification Gate after `. .\use-env.ps1`:**
  - `cargo fmt --manifest-path crates/limzshell-native-poc/Cargo.toml -- --check`
  - `cargo clippy --manifest-path crates/limzshell-native-poc/Cargo.toml --all-targets -- -D warnings`
  - `cargo test --manifest-path crates/limzshell-native-poc/Cargo.toml`
  - `cargo build --release --manifest-path crates/limzshell-native-poc/Cargo.toml`
- [x] **Step 3: Verify `git status` shows zero modified files in `src/`, `src-tauri/`, `package.json`, or `.github/`**
- [x] **Step 4: Measure exact release `.exe` binary size and write humanized `crates/limzshell-native-poc/PoC_Report.md` with architecture summary, dependencies, build metrics, run instructions, and Go/No-Go desktop verification checklist**
