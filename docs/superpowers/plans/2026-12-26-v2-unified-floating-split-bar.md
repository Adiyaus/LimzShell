# Unified Floating Split Bar (`Top | Bottom`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Unify `limzshell-native` into a single-row Floating Split Bar (`[Left Island] [Pill] [Center Apps Dock] [Right Island]`) with only `BarPosition::Top` or `BarPosition::Bottom`, bidirectional unfold for all 4 islands + overlays, 120Hz lockstep sibling displacement in both positions, symmetric work-area reservation, and zero IPC drift.

**Architecture:** Introduce `BarPosition { Top, Bottom }` in `dock_state.rs` mapped cleanly to/from `ShellCustomizationConfig` without altering any `ts-rs` exported types in `limzshell-core`. Delete all `Notch`, `AttachedIsland`, `FullWidthBar`, and standalone `TopPillHost` code paths from `limzshell-native`, make `TopPillHost` anchor and unfold bidirectionally (`y = 8 DIP` downward at `Top`; `bottom = canvas_h - 8 DIP` upward at `Bottom`), and unify `BottomDockHost` into one 4-island row across both positions.

**Tech Stack:** Rust, Win32, Direct2D 1.1, DirectWrite, DirectComposition, `taffy`, `limzshell-core`.

**Spec:** User prompt (`Unified Bar Architecture Simplification Pass (Top | Bottom Floating Split Only)`), `AGENTS.md`, `DESIGN.md`.

## Global Constraints

- Zero changes to `src/types/ipc.generated.ts` (`npm run check:ipc` must exit 0 with zero diff).
- No `.unwrap()` in non-test code (`#![cfg_attr(not(test), deny(clippy::unwrap_used))]`).
- No em dash (`—`) in user-facing copy (`R-02`).
- Zero HRGN / D2D bitmap leaks; zero `tauri` / `ts-rs` dependencies in `limzshell-native`.
- Preserve `Ctrl+Alt+P`, `Ctrl+Alt+T`, `Ctrl+Alt+D`, `Ctrl+Alt+S`, `Ctrl+Alt+,`, `Ctrl+Alt+Q`, `Win`, and `Alt+Tab`; remove `Ctrl+Alt+N`.
- Stay on branch `feat/v2-phase3b-full-shell-parity`; do not create a branch or auto-commit.

## Review Focus

1. `TopPillHost` shadow clipping at `BarPosition::Bottom`: outer shadow extends `6 DIP` below `pill.bottom()`, so `pill.bottom()` must lock at `canvas_h - 8.0` (`268.0`) leaving `2 DIP` shadow clearance inside `276.0`.
2. DPI rounding alignment between `TopPillHost` and `BottomDockHost`: both HWNDs flush with `mon_rect.top` (`Top`) or `mon_rect.bottom - h_px` (`Bottom`) and both use `8.0 DIP` inner margin so resting capsules align pixel-for-pixel at 100%/125%/150%/175%.
3. `TopPillHost` hit-testing, scroll clip rects (`Notifications`/`Stash`), click-outside hook rect, and `SetWindowRgn` when `pill.y` rises upward at `BarPosition::Bottom`.
4. Work-area switching `Top <-> Bottom`: switching to `Top` frees `monitor.bottom` and reserves `monitor.top + reserved_px`; switching to `Bottom` restores `original_work.top` and reserves `monitor.bottom - reserved_px`.
5. `SettingsHost` tab height and live `Ctrl+Alt+D` persistence: `Ctrl+Alt+D` must persist updated `ShellCustomizationConfig` to disk and sync `SettingsHost` without leaving dead layout controls or dead vertical space.

---

### Task 1: `BarPosition` Single Source of Truth & Work-Area Symmetry

**Files:**
- Modify: `crates/limzshell-native/src/dock_state.rs`
- Modify: `crates/limzshell-core/src/os/taskbar.rs`

**Interfaces:**
- Produces: `BarPosition { Top, Bottom }` with `from_config`, `from_dock_layout_mode`, `to_dock_layout_mode`, `apply_to_config`, `toggle`, `unfolds_downward`.
- Produces: simplified `dock_resting_height(size, scale_percent)`, `dock_island_gap(size)`, `dock_app_slot_and_icon_size(size, scale_percent)`, `dock_island_radius(height, shape)`.

- [ ] **Step 1:** Write unit tests in `dock_state.rs` for `BarPosition` legacy mapping (`TopFloatingSplit -> Top`, `Floating|AttachedIsland|FullWidthBar -> Bottom`), round-trip persistence, and unified heights (`34/38/42`, `28` floor at 75%) and gaps (`6/8/10`).
- [ ] **Step 2:** Implement `BarPosition`, remove `cycle_dock_layout_mode`, `ATTACHED_WING_WIDTH`, `ATTACHED_WING_HEIGHT`, and update `compute_native_target_work_area` in `taskbar.rs` to reserve symmetric `compute_top_split_reserved_logical_px(config)` for both `Top` and `Bottom`.
- [ ] **Step 3:** Verify `cargo test --manifest-path crates/Cargo.toml -p limzshell-core taskbar`.

### Task 2: Bidirectional `TopPillHost` & Notch Removal (`state_machine.rs`, `layout.rs`, `graphics.rs`, `window.rs`, `theme.rs`)

**Files:**
- Modify: `crates/limzshell-native/src/theme.rs`
- Modify: `crates/limzshell-native/src/state_machine.rs`
- Modify: `crates/limzshell-native/src/layout.rs`
- Modify: `crates/limzshell-native/src/graphics.rs`
- Modify: `crates/limzshell-native/src/window.rs`

**Interfaces:**
- Consumes: `BarPosition` from `dock_state.rs`.
- Produces: `compute_morph_pill_rect(canvas_width, width, height, bar_position)`, `compute_top_pill_window_pos(mon_rect, center_x_dip, scale, bar_position)`, `compute_top_pill_region_rects(pill_rect, bottom_radius_dip, scale)`, `compute_dock_overlay_region_rects(capsule, radius_dip, scale)`.

- [ ] **Step 1:** Write unit tests in `layout.rs` and `window.rs` for `BarPosition::Top` (top locked at `8 DIP`, expands down) vs `BarPosition::Bottom` (bottom locked at `canvas_h - 8 DIP`, expands up, zero clipping, accurate `SetWindowRgn`).
- [ ] **Step 2:** Remove `Notch` constants/geometries/hotkey `Ctrl+Alt+N`/`toggle_notch_live` across `theme.rs`, `state_machine.rs`, `layout.rs`, `graphics.rs`, `window.rs`.
- [ ] **Step 3:** Wire bidirectional `bar_position` into `TopPillHost`, `RenderState` (chevron `ChevronUp` at `Top` / `ChevronDown` at `Bottom`, directional settle `dy`), and `sync_pill_anchor_x`.

### Task 3: Unified 4-Island `BottomDockHost` & Overlays (`dock_layout.rs`, `dock_graphics.rs`, `dock_window.rs`, `spring.rs`, `win_search.rs`, `alt_tab.rs`)

**Files:**
- Modify: `crates/limzshell-native/src/dock_layout.rs`
- Modify: `crates/limzshell-native/src/dock_graphics.rs`
- Modify: `crates/limzshell-native/src/dock_window.rs`
- Modify: `crates/limzshell-native/src/spring.rs`
- Modify: `crates/limzshell-native/src/win_search.rs`
- Modify: `crates/limzshell-native/src/alt_tab.rs`

**Interfaces:**
- Consumes: `BarPosition` from `dock_state.rs`.
- Produces: unified `compute_dock_layout(..., bar_position, ...)` with `[Left][Pill][Apps][Right]` in both `Top` and `Bottom`, `BottomDockHost::bar_position()`, `toggle_bar_position_live()`, `sync_pill_width()`.

- [ ] **Step 1:** Update/add unit tests in `dock_layout.rs` verifying unified 4-island row in BOTH `Top` and `Bottom`: pill expand (`180 -> 420 DIP`) shifts `LeftIsland` left and `Center + Right` right; overlay expand (`300 -> 620 DIP`) shifts `Left + Pill` left and `Right` right.
- [ ] **Step 2:** Remove `AttachedIsland`, `FullWidthBar`, `build_attached_island_geometries_with_factory`, `attached_bottom` across `dock_layout.rs`, `dock_graphics.rs`, `dock_window.rs`, `spring.rs`, `win_search.rs`, `alt_tab.rs`.

### Task 4: 120Hz Lockstep Wiring (`main.rs`) & Simplified `SettingsHost` (`settings_window.rs`)

**Files:**
- Modify: `crates/limzshell-native/src/main.rs`
- Modify: `crates/limzshell-native/src/settings_window.rs`

- [ ] **Step 1:** Simplify `main.rs` so `TopPillHost` and `BottomDockHost` are always lockstep-synced in both `Top` and `Bottom`, and `Ctrl+Alt+D` flips `BarPosition`, persists to disk, updates work area, and syncs `SettingsHost`.
- [ ] **Step 2:** Simplify `SettingsHost` `Layout & Scaling` tab to `Bar Position` (`Top` | `Bottom` with Lucide icons), `Size Preset`, and unified `Manual Scale (75% - 115%)`, with exact per-tab height (`settings_height_for_tab`) and unit tests verifying zero dead space and zero legacy layout buttons.

### Task 5: Audits, Full Verification Gate & Release Metrics

- [ ] **Step 1:** Run `/ponytail-review`, `antislop-code`, `antislop-ui`, `anti-slop-design` self-audits (check dead code, `.unwrap()`, em dashes, HRGN/bitmap leaks).
- [ ] **Step 2:** Run full verification gate after `. .\use-env.ps1`:
  - `npm run check:ipc`
  - `cargo fmt --manifest-path crates/Cargo.toml -- --check`
  - `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings`
  - `cargo test --manifest-path crates/Cargo.toml`
  - `cargo build --release --manifest-path crates/Cargo.toml`
  - `cargo fmt/clippy/test --manifest-path src-tauri/Cargo.toml` (since `limzshell-core/src/os/taskbar.rs` is updated)
- [ ] **Step 3:** Measure `crates/target/release/limzshell-native.exe` size, Idle Private Working Set (`< 38 MB`), and settled Idle CPU (`0.0%`).
