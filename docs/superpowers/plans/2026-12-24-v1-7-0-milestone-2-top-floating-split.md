# LimzShell v1.7.0 Milestone 2 (`TopFloatingSplit`) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement `TopFloatingSplit` (`"top-floating-split"`) layout mode with a 2-window edge-anchored top split, top-down unfolding islands, dynamic top work-area reservation, and Unified Top Edge Group peek/auto-hide behavior, then align `DESIGN.md` and `AGENTS.md` for v1.7.0.

**Architecture:** Preserve the strict 2-window architecture (`top-pill` + `bottom-dock`) with zero new WebView2 windows. In `TopFloatingSplit`, `bottom-dock` anchors across the top monitor edge aligned with `top-pill` while leaving the center transparent and click-through for `top-pill`, unfolding all islands downward (`unfoldDirection="down"`). Rust coordinates dynamic top work-area reservation, synchronized maximized/idle auto-hide, shared top-edge cursor peek with 96px corner dead-zones, and rising-edge cross-window panel mutual exclusion.

**Tech Stack:** Tauri v2, Rust (Win32 APIs, `ts-rs`), React 19, TypeScript, Framer Motion, Tailwind CSS v4.

**Spec:** User prompt Milestone 2 (I3 `TopFloatingSplit` Layout Mode), `AGENTS.md`, and `DESIGN.md`.

## Global Constraints

- Strict 2-window architecture: ONLY `top-pill` and `bottom-dock` WebView2 windows.
- ZERO `backdrop-filter: blur(...)` across all themes and surfaces.
- Keep click-to-expand behavior (never hover-to-unfold).
- Type-safe IPC via `ts-rs`: edit `src-tauri/src/models/mod.rs` only, run `npm run generate:ipc`, verify with `npm run check:ipc`. Never hand-edit `src/types/ipc.generated.ts`.
- Zero-resize morphing: never call `window.set_size()` during morphs; keep `ExclusiveGame` total-hide and hook bypass intact.
- Least-privilege capabilities: no `core:event:allow-emit` in frontend; cross-window events emit from Rust backend.
- Documentation prose uses `->` (never LaTeX `\rightarrow`) and zero em dashes (`R-02`).

## Review Focus

- Switching `bottomDockLayoutMode` from `TopFloatingSplit` back to `Floating` must restore `monitor.top` work area and re-apply bottom reservation without leaving a dead top gap.
- Maximized window auto-hide in `TopFloatingSplit` must hide BOTH `bottom-dock` and `top-pill`, show only `top-pill`'s single centered edge indicator, and reveal both together on top-edge dwell.
- Incoming notification alert peek (`trigger_top_pill_alert_peek`) in `TopFloatingSplit` must reveal ONLY `top-pill`, leaving `bottom-dock` hidden.
- Top-left browser tabs and top-right window Close `X` (within `96px * scale` of corners) must never trigger top-edge peek.
- Apps Dock on the left in `TopFloatingSplit` must clamp to `maxLeftDockWidth = Math.max(220, Math.floor(viewportWidth / 2) - 236)` with wheel-to-horizontal scrolling so it never overlaps `top-pill`.

---

### Task 1: IPC Enum & Type Generation (`TopFloatingSplit`)

**Files:**
- Modify: `src-tauri/src/models/mod.rs`
- Regenerate: `src/types/ipc.generated.ts` (via `npm run generate:ipc`)

**Interfaces:**
- Produces: `BottomDockLayoutMode::TopFloatingSplit` (`"top-floating-split"` in TypeScript).

- [ ] **Step 1: Add `TopFloatingSplit` variant to `BottomDockLayoutMode` in `src-tauri/src/models/mod.rs`**
- [ ] **Step 2: Run `npm run generate:ipc` and `npm run check:ipc`**
  Expected: `src/types/ipc.generated.ts` includes `"top-floating-split"` and `check:ipc` exits 0.

---

### Task 2: Rust Window Positioning & Synchronized Top Pill Auto-Hide

**Files:**
- Modify: `src-tauri/src/os/window_pos/positioning.rs`
- Modify: `src-tauri/src/commands/system/customization.rs` (expose `current_shell_customization` helper if needed)

**Interfaces:**
- Consumes: `BottomDockLayoutMode::TopFloatingSplit`
- Produces:
  - `compute_bottom_dock_bounds_for_layout(..., BottomDockLayoutMode::TopFloatingSplit)`
  - `set_top_pill_auto_hidden(app: &AppHandle, hidden: bool) -> Result<(), String>`
  - Updated `apply_customization_runtime` refreshing work area & both windows on layout/size/scale changes.

- [ ] **Step 1: Write failing unit tests in `positioning.rs`** for `TopFloatingSplit` bounds at DPI `1.0`, `1.25`, and `1.5` (including negative monitor origin and height clamp).
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml positioning::tests` to verify RED.**
- [ ] **Step 3: Implement `TopFloatingSplit` bounds, `resolve_bottom_dock_bounds` monitor-area branch, `set_top_pill_auto_hidden`, and `apply_customization_runtime` updates.**
- [ ] **Step 4: Re-run `cargo test --manifest-path src-tauri/Cargo.toml positioning::tests` to verify GREEN.**

---

### Task 3: Dynamic Top Work-Area Reservation & Synchronized Maximized Auto-Hide

**Files:**
- Modify: `src-tauri/src/os/taskbar.rs`

**Interfaces:**
- Consumes: `BottomDockLayoutMode::TopFloatingSplit`, `ShellCustomizationConfig`, `window_pos::set_top_pill_auto_hidden`
- Produces:
  - `compute_top_split_reserved_logical_px(config: &ShellCustomizationConfig) -> f64`
  - Updated `compute_target_work_area_with_idle_hide(..., layout_mode: BottomDockLayoutMode, reserved_logical_px: f64) -> RectBounds`

- [ ] **Step 1: Write failing unit tests in `taskbar.rs`** for dynamic top work-area reservation across presets/scales, bottom release in `TopFloatingSplit`, and restore when switching back to `Floating`.
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml taskbar::tests` to verify RED.**
- [ ] **Step 3: Implement `compute_top_split_reserved_logical_px`, update `compute_target_work_area_with_idle_hide`, `sync_work_area_for_settings`, and `set_dock_auto_hidden` (syncing `set_top_pill_auto_hidden` in `TopFloatingSplit`).**
- [ ] **Step 4: Re-run `cargo test --manifest-path src-tauri/Cargo.toml taskbar::tests` to verify GREEN.**

---

### Task 4: Shared Top-Edge Peek, 96px Corner Dead-Zone, Shared Hold & Cross-Window Mutual Exclusion

**Files:**
- Modify: `src-tauri/src/os/window_pos/mod.rs` (event name constants)
- Modify: `src-tauri/src/os/window_pos/hit_test.rs`

**Interfaces:**
- Consumes: `BottomDockLayoutMode::TopFloatingSplit`
- Produces:
  - `is_cursor_in_top_split_peek_zone(cursor_x: i32, cursor_y: i32, monitor: RectBounds, scale_factor: f64) -> bool`
  - `should_hold_top_split_peek(cursor_in_pill: bool, pill_expanded: bool, cursor_in_dock: bool, dock_overlay_open: bool) -> bool`
  - Events `"shell-close-dock-panels"` and `"shell-close-pill-panel"` emitted on rising-edge expand in `TopFloatingSplit`.

- [ ] **Step 1: Write failing unit tests in `hit_test.rs`** for `is_cursor_in_top_split_peek_zone` (96px corner dead-zone at 1.0x and 1.25x DPI) and `should_hold_top_split_peek` (shared hold across pill & dock).
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml hit_test::tests` to verify RED.**
- [ ] **Step 3: Implement shared top-edge peek, shared hold, alert-peek isolation, and rising-edge mutual exclusion emits in `hit_test.rs`.**
- [ ] **Step 4: Re-run `cargo test --manifest-path src-tauri/Cargo.toml hit_test::tests` to verify GREEN.**

---

### Task 5: Frontend Pure Helpers (`shellCustomization.ts`, `dockHelpers.ts`) + TDD

**Files:**
- Modify: `src/stores/shellCustomization.ts`
- Modify: `src/windows/bottom-dock/dockHelpers.ts`
- Modify: `src/types/ipc.ts`
- Test: `src/windows/bottom-dock/dockHelpers.test.ts`, `src/windows/bottom-dock/shellAppearance.test.ts`

**Interfaces:**
- Produces:
  - `BOTTOM_DOCK_LAYOUT_MODES` entry `{ id: "top-floating-split", label: "Top Split" }`
  - `computeMaxLeftDockWidth(viewportWidth: number): number`
  - `computeBottomDockHitTestRects` `extendToTop` support for `"top-floating-split"`
  - `SHELL_EVENTS.CLOSE_DOCK_PANELS` & `SHELL_EVENTS.CLOSE_PILL_PANEL`

- [ ] **Step 1: Write failing unit tests** in `dockHelpers.test.ts` and `shellAppearance.test.ts` for `"top-floating-split"` resolver, `data-dock-layout`, `computeMaxLeftDockWidth`, top-down `computeIslandTargetMetrics`, and `extendToTop` in `computeBottomDockHitTestRects`.
- [ ] **Step 2: Run `npm test` to verify RED.**
- [ ] **Step 3: Implement minimal changes in `shellCustomization.ts`, `dockHelpers.ts`, and `ipc.ts`.**
- [ ] **Step 4: Run `npm test` to verify GREEN.**

---

### Task 6: Frontend Top-Down Unfolding, Edge-Anchored Split Layout & Settings Sync

**Files:**
- Modify: `src/styles/globals.css` (`.no-scrollbar` utility)
- Modify: `src/windows/bottom-dock/MorphingIslandShell.tsx`
- Modify: `src/windows/bottom-dock/CenterDock.tsx`
- Modify: `src/windows/bottom-dock/CenterIsland.tsx`
- Modify: `src/windows/bottom-dock/LeftIsland.tsx`
- Modify: `src/windows/bottom-dock/RightIsland.tsx`
- Modify: `src/windows/bottom-dock/components/DockContextMenu.tsx`
- Modify: `src/windows/bottom-dock/BottomDockApp.tsx`
- Modify: `src/windows/bottom-dock/hooks/useDockHitTestSync.ts`
- Modify: `src/windows/top-pill/TopPillApp.tsx`
- Modify: `src/windows/top-pill/hooks/useTopPillEvents.ts`
- Modify: `src/windows/bottom-dock/components/right-island/SettingsCustomizationTab.tsx`

- [ ] **Step 1: Update `MorphingIslandShell.tsx`** with `unfoldDirection?: "up" | "down"` and `horizontalAlign?: "left" | "center" | "right"`.
- [ ] **Step 2: Update `CenterDock.tsx`, `CenterIsland.tsx`, `LeftIsland.tsx`, `RightIsland.tsx`, and `DockContextMenu.tsx`** for top-down unfolding, downward tooltips/context menu, and horizontal wheel-scroll clamping (`maxWidthPx`).
- [ ] **Step 3: Update `BottomDockApp.tsx`, `useDockHitTestSync.ts`, `TopPillApp.tsx`, and `useTopPillEvents.ts`** for the Edge-Anchored Split grid, top-entry animation, single top edge indicator, synchronized maximized auto-hide visibility in `TopPillApp`, and cross-window mutual exclusion listeners.
- [ ] **Step 4: Update `SettingsCustomizationTab.tsx`** to sync `topPillIdleAutoHide` and `bottomDockIdleAutoHide` in `top-floating-split` mode and show `Synced in Top Split mode`.
- [ ] **Step 5: Run `npx tsc --noEmit`, `npm test`, and `npm run build` to verify GREEN.**

---

### Task 7: Docs Sync (`DESIGN.md` + `AGENTS.md`), Ponytail Diff Review & Final Verification Gate

**Files:**
- Modify: `DESIGN.md`
- Modify: `AGENTS.md`

- [ ] **Step 1: Update `DESIGN.md` and `AGENTS.md`** for LimzShell v1.7.0 (I1 Size Calibration + Manual Scale, I2 Horizontal WinSearch, I3 `TopFloatingSplit` Layout Mode), applying `humanizer`, using `->` arrows only, and zero em dashes.
- [ ] **Step 2: Run `/ponytail-review` audit on `git diff`** and trim any dead code, duplication, or over-abstraction.
- [ ] **Step 3: Run the full sequential verification gate** after `. .\use-env.ps1`:
  - `npm run generate:ipc`
  - `npm run check:ipc`
  - `npx tsc --noEmit`
  - `npm test`
  - `npm run build`
  - `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`
  - `cargo test --manifest-path src-tauri/Cargo.toml`
  - `cargo check --manifest-path src-tauri/Cargo.toml --bins`
- [ ] **Step 4: Confirm clean workspace** (`git status` shows no stray temp files).
