# LimzShell v2 Phase 3B Anti-Slop, Lucide Engine & Dynamic Island Morph Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:executing-plans` + `ponytail` (mode `full`) + `test-driven-development` to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** Eliminate all AI-slop visuals and ad-hoc hand-drawn Direct2D primitives across all 5 native windows, upgrade aesthetics to Stealth Matte Obsidian x Oriel restraint, fix all real layout defects, and unify `WinSearchHost` and `AltTabSwitcherHost` to morph seamlessly out of and back into `TopPillHost`.

**Architecture:** Introduce a single cached `24x24` SVG path/primitive engine (`crates/limzshell-native/src/icons.rs`) backed by `SharedGraphicsDevice` (`gpu.rs`) using LimzShell v1.7.1 (`src/components/icons/`) and canonical Lucide `24x24` coordinates. Refine `ThemePalette` (`theme.rs`) to remove neon borders and loud sliders while preserving WCAG AA across all 5 themes x 5 accents. Add a shared `OverlayMorphState` (`spring.rs`) + `PillAnchorSnapshot` (`window.rs`) so `WinSearchHost` and `AltTabSwitcherHost` anchor to `TopPillHost`, perform same-VBlank swap + `1/240s` forward/reverse spring morphs with dynamic `SetWindowRgn`, support Notch wings and `TopFloatingSplit` sibling lockstep, and immediately restore `TopPillHost` on settle.

**Tech Stack:** Rust, `windows` crate (Direct2D 1.1, DirectWrite, DirectComposition, DXGI, Win32 GDI/HRGN), `limzshell-core`.

**Spec:** User 6-Pillar Flagship Craft Overhaul brief + `DESIGN.md` (`ENERGY 1 / RHYTHM 2 / MOTION 2`) + `AGENTS.md`.

## Global Constraints
- Active branch: `feat/v2-phase3b-full-shell-parity` (do NOT create a new branch, do NOT auto-commit).
- Zero `.unwrap()` in non-test code (`#![cfg_attr(not(test), deny(clippy::unwrap_used))]`).
- Zero em dash characters (`R-02`) in code, comments, docs, or UI copy.
- Zero `tauri` / `ts-rs` leak into `crates/`; `src/types/ipc.generated.ts` must have zero diff (`npm run check:ipc`).
- Preserve all Phase 3B functionality, Idle Private Working Set `< 38 MB`, and settled Idle CPU `0.0%`.

## Review Focus
1. **SVG Elliptical Arc (`A/a`) Conversion:** Degenerate zero-radius or out-of-range radii in SVG arcs must clamp cleanly without NaN/Inf in Direct2D `D2D1_ARC_SEGMENT`.
2. **WinSearch / AltTab Same-VBlank Swap & Rapid Re-Trigger:** Opening `WinSearch` while `AltTab` is reverse-morphing (or vice versa) must never leave `TopPillHost` permanently hidden or show two capsules simultaneously.
3. **Focus Discipline on Launch/Commit:** Pressing `Enter` in `WinSearch` or releasing `Alt` in `AltTab` must launch/activate the target window immediately without stealing focus back during the reverse morph.
4. **Power Button & A-Z Rail Geometry:** All 4 power buttons (`Lock`, `Sleep`, `Restart`, `Shut down`) must fit icon + label with zero ellipsis truncation, and all 27 A-Z rail slots must have `slot_height >= 13.5 DIP` with zero vertical overlap.
5. **App Mixer Muted State:** Muted app rows must render the full track at identical `x`/`width` with dimmed fill/thumb at the actual volume ratio.

---

### Task 1: Authentic Lucide `24x24` Vector Icon Engine & Typography (`icons.rs`, `gpu.rs`)
**Files:**
- Create: `crates/limzshell-native/src/icons.rs`
- Modify: `crates/limzshell-native/src/gpu.rs`, `crates/limzshell-native/src/main.rs`

**Interfaces:**
- Produces: `LucideIcon` (52 variants), `parse_svg_path_commands(&str)`, `IconCache` stored in `SharedGraphicsDevice`, `draw_lucide_icon(ctx, gpu, brush, icon, rect, color, stroke_width)`.
- Produces: `SharedGraphicsDevice::font_family` resolving `Plus Jakarta Sans` -> `Inter` -> `Segoe UI Variable Text` -> `Segoe UI Variable` -> `Segoe UI`.

- [x] **Step 1:** Write unit tests in `icons.rs` asserting all 52 `LucideIcon::ALL` variants parse into non-empty vector primitives with all coordinates within `0.0..=24.0` and finite arc parameters.
- [x] **Step 2:** Implement `icons.rs` with SVG path parser (`M/m`, `L/l`, `H/h`, `V/v`, `C/c`, `S/s`, `Q/q`, `A/a`, `Z/z`), primitives (`Path`, `Circle`, `Line`, `Rect`, `Polyline`), `ID2D1PathGeometry1` cache, and `draw_lucide_icon(...)`.
- [x] **Step 3:** Wire `IconCache` + upgraded `resolve_ui_font_family` into `SharedGraphicsDevice` in `gpu.rs` (rebuilt on device lost).
- [x] **Step 4:** Run `cargo test --manifest-path crates/Cargo.toml icons` and confirm PASS.

---

### Task 2: Stealth Matte x Oriel Theme & Bottom Dock / Control Center Overhaul (`theme.rs`, `dock_state.rs`, `dock_layout.rs`, `dock_graphics.rs`)
**Files:**
- Modify: `crates/limzshell-native/src/theme.rs`
- Modify: `crates/limzshell-native/src/dock_state.rs`
- Modify: `crates/limzshell-native/src/dock_layout.rs`
- Modify: `crates/limzshell-native/src/dock_graphics.rs`

**Interfaces:**
- Consumes: `draw_lucide_icon`, `LucideIcon` from Task 1.
- Produces: Restrained Oriel palette tokens (`tile_active_bg`, `tile_active_border`, `slider_track_bg`, `slider_fill`, `brightness_fill`), non-truncating Power button layout, and fixed muted App Mixer rendering.

- [x] **Step 1:** Write/update unit tests in `theme.rs` (5 themes x 5 accents WCAG AA `>= 4.5:1`) and `dock_layout.rs` (all 4 Control Center power buttons fit icon + label without truncation; App Mixer slider tracks align identically).
- [x] **Step 2:** Refine `ThemePalette` in `theme.rs` (matte `#0B0C0F` Obsidian, `0.075` border, `0.04` top highlight, calm monochrome/tinted tiles, sleek slider tokens).
- [x] **Step 3:** Update `dock_state.rs` & `dock_layout.rs` (`RIGHT_CONTROLS_EXPAND_WIDTH = 368.0`, proportional Power button widths for `Lock`, `Sleep`, `Restart`, `Shut down`, `5.0 DIP` slider track height).
- [x] **Step 4:** Replace all ad-hoc icons in `dock_graphics.rs` with `draw_lucide_icon`, remove neon tile borders/laser stripes, fix muted App Mixer slider track/thumb rendering, and unify resting Right Island icons to calm monochrome.
- [x] **Step 5:** Run `cargo test --manifest-path crates/Cargo.toml` and confirm PASS.

---

### Task 3: Top Pill & Settings Lucide Icon + Hairline Polish (`graphics.rs`, `settings_window.rs`)
**Files:**
- Modify: `crates/limzshell-native/src/graphics.rs`
- Modify: `crates/limzshell-native/src/settings_window.rs`

**Interfaces:**
- Consumes: `draw_lucide_icon`, `LucideIcon`, `SharedGraphicsDevice::font_family`.

- [x] **Step 1:** Replace ad-hoc glyphs in `graphics.rs` (bell, moon, speaker, timer, coffee, media transport, chevron, battery bolt, close/actions) with `draw_lucide_icon` and share `SharedGraphicsDevice::font_family`.
- [x] **Step 2:** Replace ad-hoc icons in `settings_window.rs` with `draw_lucide_icon` (`Settings`, `X`) and refine hairline borders & capsule switches.
- [x] **Step 3:** Run `cargo test --manifest-path crates/Cargo.toml` and confirm PASS.

---

### Task 4: Dynamic Island Seamless Morph Handoff + WinSearch & AltTab Polish (`spring.rs`, `window.rs`, `win_search.rs`, `alt_tab.rs`, `main.rs`)
**Files:**
- Modify: `crates/limzshell-native/src/spring.rs`
- Modify: `crates/limzshell-native/src/window.rs`
- Modify: `crates/limzshell-native/src/win_search.rs`
- Modify: `crates/limzshell-native/src/alt_tab.rs`
- Modify: `crates/limzshell-native/src/main.rs`

**Interfaces:**
- Produces: `PillAnchorSnapshot`, `OverlayMorphState` (forward/reverse `1/240s` sub-stepped spring, `ready_to_restore_pill`, `Reduced` instant snap).
- Produces: `TopPillHost::{live_anchor_snapshot, suspend_for_overlay, restore_from_overlay}`, `WinSearchHost::{open_from_pill, step_and_render, is_animating, live_width_dip, take_ready_to_restore_pill}`, `AltTabSwitcherHost::{seed_from_pill, live_width_dip, take_ready_to_restore_pill}`.

- [x] **Step 1:** Write failing unit tests in `spring.rs`, `win_search.rs`, and `alt_tab.rs` for:
  - Dynamic Island morph handoff (forward converge to target, reverse converge to idle pill + `ready_to_restore_pill`, instant snap in `Reduced` mode).
  - WinSearch A-Z Jump Rail zero overlap (`slot_height >= 13.5 DIP`, `active_pill_height <= slot_height`).
  - WinSearch 4 Power buttons zero truncation (`Lock`, `Sleep`, `Restart`, `Shut down`).
- [x] **Step 2:** Implement `PillAnchorSnapshot` and `OverlayMorphState` in `spring.rs`, and `TopPillHost` suspend/restore/snapshot hooks in `window.rs`.
- [x] **Step 3:** Upgrade `win_search.rs` with Dynamic Island anchor + forward/reverse morph + Notch concave wings + dynamic `SetWindowRgn` + recessed borderless search input + soft Frequent cards + non-overlapping A-Z rail + non-truncating Power buttons + `draw_lucide_icon`.
- [x] **Step 4:** Upgrade `alt_tab.rs` with Dynamic Island anchor + forward/reverse morph + Notch concave wings + dynamic `SetWindowRgn` + Oriel card polish + `draw_lucide_icon`.
- [x] **Step 5:** Coordinate same-VBlank TopPill swap, reverse-morph restore, and `TopFloatingSplit` sibling lockstep in `main.rs`.
- [x] **Step 6:** Run `cargo test --manifest-path crates/Cargo.toml` and confirm PASS.

---

### Task 5: Anti-Slop Audit, Ponytail Review, Full Verification Gate & Release Metrics
- [x] **Step 1:** Audit all modified files against `antislop`, `antislop-ui`, `anti-slop-design`, `antislop-code`, and `ponytail-review` (zero `.unwrap()`, zero em dashes, zero HRGN/bitmap/focus leaks).
- [x] **Step 2:** Run full verification gate after `. .\use-env.ps1`:
  - `npm run check:ipc`
  - `cargo fmt --manifest-path crates/Cargo.toml -- --check`
  - `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings`
  - `cargo test --manifest-path crates/Cargo.toml`
  - `cargo build --release --manifest-path crates/Cargo.toml`
- [x] **Step 3:** Measure live release `crates/target/release/limzshell-native.exe` Idle Private Working Set (`< 38 MB`) and settled Idle CPU (`0.0%`).
