# Phase 3A Structural, Click-Through & Interaction Hotfix Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fix all 5 live-test regressions in `crates/limzshell-native` (and `crates/limzshell-core`) on branch `feat/v2-phase3a-bottom-dock`: true cross-process click-through via `SetWindowRgn` + top work-area reservation, exact `TopFloatingSplit` centering, real `TopPillHost` restoration with 120Hz sibling displacement, expandable System/Weather + Quick Volume/Brightness flyouts + downward Hover Preview, and Weather `--°`.

**Architecture:** Both native HWNDs (`TopPillHost` and `BottomDockHost`) keep `WS_EX_NOREDIRECTIONBITMAP` + DirectComposition while applying cached physical-pixel `SetWindowRgn` (`CreateRoundRectRgn` / `CreateRectRgn` + `CombineRgn(RGN_OR)`) so all transparent canvas areas pass mouse input to other processes with zero polling threads. `TopPillHost` stays visible in `TopFloatingSplit` with synced height/margin and drives 120Hz sibling displacement in `BottomDockHost` via lockstep width/anchor sync in `main.rs`.

**Tech Stack:** Rust, Win32 (`SetWindowRgn`, `SPI_SETWORKAREA`, `WH_MOUSE_LL`), Direct2D 1.1, DirectComposition, DirectWrite, `limzshell-core`.

**Spec:** User Phase 3A Hotfix Specification + `DESIGN.md` + `AGENTS.md`.

## Global Constraints

- Active branch `feat/v2-phase3a-bottom-dock`; DO NOT create a new branch; DO NOT auto-commit.
- `ponytail` mode `full`: smallest complete change, zero Phase 3B features (`WinSearch`, `Alt+Tab`, `Wi-Fi`, `Bluetooth`, `Per-App Mixer`, `Settings UI`).
- Zero `.unwrap()` in production code (`#![cfg_attr(not(test), deny(clippy::unwrap_used))]`), zero em dashes (`R-02`), zero HRGN leaks, zero `tauri`/`ts-rs` leaks in `limzshell-native`.
- WCAG AA (`>= 4.5:1`) across all 5 themes including `DaylightGlass`.
- Release metrics: Idle Private Working Set `< 32 MB`, settled Idle CPU `0.0%`.

## Review Focus

- `SetWindowRgn` ownership: OS owns `HRGN` after successful `SetWindowRgn`; delete only intermediate HRGNs and failed HRGNs so GDI object count stays flat across 120Hz animations.
- Hover Preview bridge: moving cursor from a running app slot across the gap into the preview card must remain inside HRGN so background apps never steal `WM_MOUSELEAVE`.
- Work-area restoration: switching `TopFloatingSplit` <-> bottom modes, `Ctrl+Alt+Q`, `WM_ENDSESSION`, `Drop`, and panic must always restore original monitor work area 100%.
- High-DPI scaling (`100%`, `125%`, `150%`): `TopPillHost` X alignment and `SetWindowRgn` physical rects must stay free of rounding drift.
- Process polling isolation: `sysinfo` process enumeration must run ONLY while the System/Weather flyout is open and release its table after cooldown.

---

### Task 1: True Cross-Process Click-Through (`SetWindowRgn`) & Dynamic Work-Area Reservation

**Files:**
- Modify: `crates/limzshell-native/src/dock_layout.rs`
- Modify: `crates/limzshell-native/src/window.rs`
- Modify: `crates/limzshell-native/src/dock_window.rs`
- Modify: `crates/limzshell-native/src/bridge.rs`
- Modify: `crates/limzshell-core/src/os/taskbar.rs`

**Interfaces:**
- Produces: `RegionRect { left, top, right, bottom, corner_radius }` + `apply_window_region(hwnd, rects, cache)` + `compute_dock_region_rects(...)` + `compute_top_pill_region_rects(...)` + `CoreBridge::sync_work_area_for_layout(...)`.

- [x] **Step 1: Write failing unit tests for `compute_dock_region_rects`, `compute_top_pill_region_rects`, and `TopFloatingSplit` vs bottom work-area math**
- [x] **Step 2: Run `cargo test --manifest-path crates/Cargo.toml` to verify RED**
- [x] **Step 3: Implement `RegionRect`, `apply_window_region`, `compute_dock_region_rects`, `compute_top_pill_region_rects`, and `CoreBridge::sync_work_area_for_layout`**
- [x] **Step 4: Run `cargo test --manifest-path crates/Cargo.toml` to verify GREEN**

---

### Task 2: Exact Centering, Real `TopPillHost` Restoration & 120Hz Sibling Displacement

**Files:**
- Modify: `crates/limzshell-native/src/dock_layout.rs`
- Modify: `crates/limzshell-native/src/dock_graphics.rs`
- Modify: `crates/limzshell-native/src/dock_window.rs`
- Modify: `crates/limzshell-native/src/window.rs`
- Modify: `crates/limzshell-native/src/state_machine.rs`
- Modify: `crates/limzshell-native/src/main.rs`

**Interfaces:**
- Consumes: `RegionRect`, `apply_window_region`.
- Produces: `TopPillHost::set_top_split_mode(...)`, `TopPillHost::current_live_width_dip()`, `TopPillHost::sync_top_split_anchor_x(...)`, `BottomDockHost::sync_top_split_pill_width(...) -> Option<f32>`.

- [x] **Step 1: Write failing unit tests for `TopFloatingSplit` combined-row centering and `180 -> 454 DIP` sibling displacement (no overlap, no clip)**
- [x] **Step 2: Run tests to verify RED**
- [x] **Step 3: Delete fake mini-pill rendering, keep real `TopPillHost` visible with synced height/margin, wire 120Hz lockstep displacement and z-order in `main.rs`**
- [x] **Step 4: Run tests to verify GREEN**

---

### Task 3: Expandable Islands (`SystemWeather`, `QuickControls`) & Hover Preview Fix

**Files:**
- Modify: `crates/limzshell-core/src/services/stats.rs` (export `rank_top_processes` outside `#[cfg(test)]`)
- Modify: `crates/limzshell-native/src/bridge.rs` (on-demand process polling flag, brightness read/set, weather refresh)
- Modify: `crates/limzshell-native/src/dock_state.rs` (`DockFlyoutMode`, `flyout_progress` spring, mutual exclusion, `BOTTOM_DOCK_CANVAS_HEIGHT = 360.0`)
- Modify: `crates/limzshell-native/src/dock_layout.rs` (flyout rects, upward/downward flip, hit targets, hover preview bridge in HRGN)
- Modify: `crates/limzshell-native/src/dock_graphics.rs` (Direct2D rendering for System/Weather flyout and Quick Volume/Brightness flyout)
- Modify: `crates/limzshell-native/src/dock_window.rs` (click toggles, slider `SetCapture` 1:1 drag, on-demand click-outside hook, Escape close)

- [x] **Step 1: Write failing unit tests for flyout mutual exclusion, upward/downward flip, HRGN inclusion of open flyout/preview, and WCAG AA contrast across all 5 themes**
- [x] **Step 2: Run tests to verify RED**
- [x] **Step 3: Implement flyout state, layout, Direct2D paint, slider drag, and hover preview bridge**
- [x] **Step 4: Run tests to verify GREEN**

---

### Task 4: Investigate & Fix Weather `--°` + Manual Refresh

**Files:**
- Modify: `crates/limzshell-core/src/services/weather.rs`
- Modify: `crates/limzshell-native/src/bridge.rs`

- [x] **Step 1: Run live diagnostic against `resolve_accurate_location_blocking` / `fetch_open_meteo_weather` to isolate exact root cause**
- [x] **Step 2: Write failing unit test covering the identified bug + manual refresh trigger**
- [x] **Step 3: Implement minimal root-cause fix + `trigger_weather_refresh()`**
- [x] **Step 4: Run tests and live verification to confirm GREEN**

---

### Task 5: Audit, Full Verification Gate & Release Metrics

- [x] **Step 1: Audit diff with `/ponytail-review`, `antislop-code`, `antislop-ui`, `anti-slop-design`**
- [x] **Step 2: Run full verification gate (`npm run check:ipc`, `cargo fmt/clippy/test` on `src-tauri` and `crates`, `cargo build --release`)**
- [x] **Step 3: Measure `crates/target/release/limzshell-native.exe` Idle Private Working Set (`< 32 MB`) and settled Idle CPU (`0.0%`)**
