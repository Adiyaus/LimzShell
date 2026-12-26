# 120Hz Lockstep Sibling Displacement for Center Dock Overlay Morph

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans (inline execution on active branch `feat/v2-phase3b-full-shell-parity`, no new branch, no auto-commit).

**Goal:** Synchronize `LeftIsland`, `RightIsland`, and `TopPillHost` (in `TopFloatingSplit`) at 120Hz on the same VBlank when `WinSearchHost` or `AltTabSwitcherHost` morphs out of or back into the Center Apps Dock slot.

**Architecture:** Extend `compute_dock_layout` with `center_overlay_live_width_dip: Option<f32>` so sibling islands displace smoothly with exact gap and safe `8 DIP` monitor-edge clamping. In `main.rs`, step active overlay springs before rendering, feed `live_width_dip()` into `BottomDockHost::sync_center_overlay_live_width`, align `TopPillHost` and the active overlay HWND to the resulting slot coordinates on the same VBlank, then render and execute 1x `DComp::Commit()` + 1x `DwmFlush()`.

**Tech Stack:** Rust, Win32 (`SetWindowPos`, `SetWindowRgn`, `ClientToScreen`), Direct2D 1.1, DirectComposition, `limzshell-native`.

**Spec:** User prompt (Surgical 120Hz Sibling Displacement Pass) + `AGENTS.md` + `DESIGN.md`.

## Global Constraints

- Active branch: `feat/v2-phase3b-full-shell-parity` (no new branch, no auto-commit).
- Zero `.unwrap()` in non-test code (`#![cfg_attr(not(test), deny(clippy::unwrap_used))]`).
- Zero em dash characters (`R-02`) in code, comments, or copy.
- Preserve Notch mode, Lucide icons, `SetWindowRgn` (still excluding suspended Center Apps Dock), `npm run check:ipc`, RAM `< 38 MB`, and `0%` idle CPU.

## Review Focus

- Frame-0 discontinuity when opening an overlay: `center_overlay_live_width_dip = Some(resting_center_w)` must match resting coordinates to prevent a 1-frame sibling jump.
- Narrow screen / high-DPI overflow (`Floating`, `AttachedIsland`, `TopFloatingSplit`): sibling islands clamp at safe monitor margins (`>= 8 DIP`), and overlay HWND stays topmost above `BottomDockHost` and `TopPillHost`.
- Rapid switch (`WinSearch <-> AltTab`) or dock layout cycle (`Ctrl+Alt+D` / Settings): `center_overlay_live_width_dip` clears to `None` before snapshotting or switching so siblings never stick displaced.
- `AltTabSwitcherHost` highlight bar (`highlight_x`) tracks `capsule_center_x` shifts during horizontal lockstep sync.
- Idle CPU stays 0% when settled: `0.1` DIP epsilon guard avoids redundant layout, `SetWindowRgn`, or `SetWindowPos` calls.

---

### Task 1: TDD Dynamic Center Slot Width Override (`dock_layout.rs`)

**Files:**
- Modify: `crates/limzshell-native/src/dock_layout.rs`
- Modify: `crates/limzshell-native/src/window.rs` (update test call site)

**Interfaces:**
- Produces: `compute_dock_layout(..., center_overlay_live_width_dip: Option<f32>) -> DockLayout`

- [ ] **Step 1: Write failing unit tests in `dock_layout.rs`**
  - `center_overlay_live_width_displaces_siblings_in_floating_and_attached_with_edge_clamp`
  - `center_overlay_live_width_displaces_left_top_pill_and_right_in_top_floating_split`
  - `clearing_center_overlay_live_width_restores_exact_resting_coordinates`
- [ ] **Step 2: Run `cargo test --manifest-path crates/Cargo.toml center_overlay_live_width` to verify RED**
- [ ] **Step 3: Implement `center_overlay_live_width_dip: Option<f32>` handling in `compute_dock_layout` for `Floating`, `AttachedIsland`, `FullWidthBar`, and `TopFloatingSplit`, and update call sites (`dock_window.rs`, `window.rs` test)**
- [ ] **Step 4: Run `cargo test --manifest-path crates/Cargo.toml` to verify GREEN**

### Task 2: Single-VBlank 3-HWND Lockstep Synchronization (`spring.rs`, `dock_window.rs`, `win_search.rs`, `alt_tab.rs`, `main.rs`)

**Files:**
- Modify: `crates/limzshell-native/src/spring.rs`
- Modify: `crates/limzshell-native/src/dock_window.rs`
- Modify: `crates/limzshell-native/src/win_search.rs`
- Modify: `crates/limzshell-native/src/alt_tab.rs`
- Modify: `crates/limzshell-native/src/main.rs`

**Interfaces:**
- `spring.rs` produces `compute_dock_overlay_horizontal_pos(monitor_rect: RECT, scale: f32, center_x_px: i32, canvas_w_dip: f32) -> (i32, f32)`
- `dock_window.rs` produces `CenterOverlaySyncResult` and `BottomDockHost::sync_center_overlay_live_width(&self, live_width_dip: Option<f32>) -> CenterOverlaySyncResult`
- `win_search.rs` and `alt_tab.rs` produce `step_animation(&self)`, `live_width_dip(&self) -> f32`, `sync_anchor_center_x_px(&self, center_x_px: i32)`
- `main.rs` orchestrates step -> `sync_center_overlay_live_width` -> `sync_top_split_anchor_x` -> `sync_anchor_center_x_px` -> render -> 1x `commit()` + 1x `DwmFlush()`

- [ ] **Step 1: Add `compute_dock_overlay_horizontal_pos` in `spring.rs` and reuse in `compute_dock_overlay_window_pos`**
- [ ] **Step 2: Add `center_overlay_live_width_dip` state and `sync_center_overlay_live_width` to `BottomDockHost` in `dock_window.rs`, clearing on restore/layout switch**
- [ ] **Step 3: Add `step_animation`, `live_width_dip`, and `sync_anchor_center_x_px` (with topmost z-order and `highlight_x` delta sync) to `WinSearchHost` and `AltTabSwitcherHost`**
- [ ] **Step 4: Wire single-VBlank lockstep order in `main.rs` (animating, idle, rapid switch, layout cycle, and settings broadcast)**

### Task 3: Audit & Full Verification Gate

- [ ] **Step 1: Audit diff with `/ponytail-review`, `antislop-code`, and `antislop-ui` (zero `.unwrap()`, zero em dash, zero HRGN leak, zero dead code)**
- [ ] **Step 2: Run full verification gate after `. .\use-env.ps1`:**
  - `npm run check:ipc`
  - `cargo fmt --manifest-path crates/Cargo.toml -- --check`
  - `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings`
  - `cargo test --manifest-path crates/Cargo.toml`
  - `cargo build --release --manifest-path crates/Cargo.toml`
- [ ] **Step 3: Measure brief release RAM/CPU of `crates/target/release/limzshell-native.exe` (`< 38 MB` Private WS)**
