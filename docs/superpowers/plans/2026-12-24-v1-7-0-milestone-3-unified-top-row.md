# LimzShell v1.7.0 Milestone 3 (Unified Top Row) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Upgrade `TopFloatingSplit` to a single-DOM Unified Top Row inside `bottom-dock` (Oriel-order 4-capsule symmetry, identical `34px/38px/42px` resting heights, tight `6px/8px/10px` gaps, zero cross-window jitter, centered Top Pill) while preserving the 2-window architecture for all bottom dock modes (`Floating`, `AttachedIsland`, `FullWidthBar`).

**Architecture:** When `BottomDockLayoutMode::TopFloatingSplit` is active, the native `top-pill` HWND is suppressed (`SW_HIDE` without destroying the window so `WM_POWERBROADCAST` stays alive), `TopPillApp` renders `null` (zero double-mount), and `BottomDockApp` renders `TopPillCore` in the center column of a 3-column symmetrical CSS Grid flanked by `LeftIsland` (left) and `CenterIsland` + `RightIsland` (right). Rust routes notifications, Pomodoro triggers, Stash OLE drag-out, and `alert_peek_only` events to `active_pill_window_label(&app)` (`"bottom-dock"` in `TopFloatingSplit`, `"top-pill"` otherwise).

**Tech Stack:** Tauri v2 (Rust Win32/WinRT, `ts-rs`), React 19, TypeScript, Framer Motion, Tailwind CSS v4, Node test runner, Cargo test.

**Spec:** User Milestone 3 specification, `DESIGN.md`, `AGENTS.md`.

## Global Constraints

- Strict 2-window registration in `src-tauri/tauri.conf.json` (`top-pill`, `bottom-dock` only).
- `top-pill` HWND must never be destroyed when suppressed (keeps `WM_POWERBROADCAST` alive).
- Zero double-mount: `TopPillApp` renders `null` in `top-floating-split` before mounting `TopPillCore` or any event/timer/drag-drop hooks.
- Zero `backdrop-filter: blur(...)` anywhere.
- Keep click-to-expand on dock islands; do not switch to hover-to-unfold.
- Preserve OLE `SHDoDragDrop`, safety floors (`>= 28px`), `96px` top-edge corner dead-zone, `ExclusiveGame` total-hide/hook-bypass, and watchdog work-area restore.
- Any `src-tauri/src/models/mod.rs` change requires `npm run generate:ipc` and `npm run check:ipc`.

## Review Focus

- Switching `bottomDockLayoutMode` live between `Floating` and `TopFloatingSplit` must immediately suppress/restore `top-pill` HWND and mount/unmount `TopPillCore` without duplicate listeners or stale hit-test rects.
- In `TopFloatingSplit` when auto-hidden, an incoming notification must trigger `alert_peek_only` so ONLY `TopPillCore` appears in the center column while `LeftIsland`, `CenterIsland`, and `RightIsland` remain hidden and non-interactive.
- `bottom-dock` has `dragDropEnabled: true` for Stash drag-in in `TopFloatingSplit`; pointer-based pinned-app reorder in `CenterDock` and outbound `SHDoDragDrop` from `TopPillCore` must not conflict or trap click-through.
- Many pinned/running apps in `CenterDock` on the right of `TopPillCore` must clamp to `computeTopSplitAppsMaxWidth` with smooth horizontal scroll so `RightIsland` never overflows off the right monitor edge.
- Work area reservation (`MaximizedDockBehavior::WorkArea`) in `TopFloatingSplit` must reserve `round(base * scale)` (base `34/38/42`, floor `28px`) + `8px` top margin, freeing `monitor.bottom`.

---

### Task 1: Rust Routing, Window Suppression, Alert-Peek-Only & Work-Area

**Files:**
- Modify: `src-tauri/tauri.conf.json`
- Modify: `src-tauri/src/models/mod.rs`
- Modify: `src-tauri/src/os/window_pos/mod.rs`
- Modify: `src-tauri/src/os/window_pos/positioning.rs`
- Modify: `src-tauri/src/os/window_pos/hit_test.rs`
- Modify: `src-tauri/src/os/taskbar.rs`
- Modify: `src-tauri/src/commands/notifications.rs`
- Modify: `src-tauri/src/commands/search/system_commands.rs`
- Modify: `src-tauri/src/commands/stash.rs`

**Interfaces:**
- Produces:
  - `EdgePeekEvent { pub peeking: bool, #[serde(default)] pub alert_peek_only: bool }`
  - `pub fn active_pill_window_label_for_layout(mode: BottomDockLayoutMode) -> &'static str`
  - `pub fn active_pill_window_label(app: &AppHandle) -> &'static str`
  - `pub fn set_overlay_dragging_out(app: &AppHandle, label: &str, dragging: bool)`
  - `pub fn compute_top_split_reserved_logical_px(config: &ShellCustomizationConfig) -> f64` (`34/38/42 * scale`, floor `28.0`, `+ 8.0`)

- [ ] **Step 1: Write failing Rust unit tests** in `positioning.rs` (`active_pill_window_label_for_layout`, suppressed `OverlayWindowCore` hides and disables peek), `taskbar.rs` (`compute_top_split_reserved_logical_px` uses `34/38/42 * scale` with `28.0` floor + `8.0`), and `hit_test.rs` (`compute_bottom_dock_should_ignore` respects `is_dragging_out` and `96px` top-split corner dead-zone).
- [ ] **Step 2: Run `cargo test` to verify RED** on the new assertions.
- [ ] **Step 3: Implement Rust backend changes**:
  - Enable `"dragDropEnabled": true` on `bottom-dock` in `src-tauri/tauri.conf.json`.
  - Add `alert_peek_only: bool` (`#[serde(default)]`) to `EdgePeekEvent` in `src-tauri/src/models/mod.rs` and regenerate `src/types/ipc.generated.ts` via `npm run generate:ipc`.
  - Add `suppressed: AtomicBool` on `OverlayWindowCore` (`mod.rs`), `alert_peek_until: Mutex<Option<Instant>>` and `is_dragging_out: AtomicBool` on `BottomDockLayoutState` (`mod.rs`). Remove unused `SHELL_CLOSE_DOCK_PANELS_EVENT` / `SHELL_CLOSE_PILL_PANEL_EVENT`.
  - Add `active_pill_window_label_for_layout` & `active_pill_window_label` in `positioning.rs`. In `apply_customization_runtime`, set `top-pill`'s `suppressed` flag to `is_top_split`, hide `top-pill` when suppressed, and reposition + restore it when leaving `TopFloatingSplit`. Route `trigger_top_pill_alert_peek` and `clear_top_pill_alert_peek` to `bottom-dock` with `alert_peek_only: true` when `TopFloatingSplit` is active.
  - Simplify `hit_test.rs`: sleep `120ms` in `start_top_pill_hit_tester` when `suppressed`; remove dead cross-window peer hover/mutual-exclusion code (`check_peer_overlay_hover_and_open`, `should_hold_top_split_peek`, `SHELL_CLOSE_*`); add `alert_peek_only` tracking and `is_dragging_out` pass-through in `start_bottom_dock_hit_tester`; emit `DOCK_CONTROLS_OPEN_CHANGED_EVENT` to `active_pill_window_label(&app)`.
  - Update `notifications.rs`, `system_commands.rs`, and `stash.rs` to route events/HWND/dragging-out via `active_pill_window_label(&app)` and `set_overlay_dragging_out`.
  - Update `compute_top_split_reserved_logical_px` in `taskbar.rs` to `((base * scale).round().max(28.0)) + 8.0` for `Compact(34)/Default(38)/Large(42)`.
- [ ] **Step 4: Run `cargo test` and `npm run check:ipc` to verify GREEN**.

---

### Task 2: Extract `TopPillCore` & Guard `TopPillApp` (Zero Double-Mount)

**Files:**
- Create: `src/windows/top-pill/TopPillCore.tsx`
- Modify: `src/windows/top-pill/TopPillApp.tsx`
- Modify: `src/windows/top-pill/topPillStateMachine.ts`
- Modify: `src/windows/top-pill/topPillHelpers.ts`
- Modify: `src/windows/top-pill/hooks/useTopPillLayout.ts`
- Modify: `src/windows/top-pill/hooks/useTopPillEvents.ts`
- Modify: `src/windows/top-pill/components/TopPillIdleView.tsx`
- Modify: `src/types/ipc.ts`

**Interfaces:**
- Produces:
  - `TopPillCore` props: `hostMode: "standalone" | "embedded-top-split"`, `forcedIdleHeightPx?: number`, `externalPillRef?: RefObject<HTMLDivElement | null>`, `collapseSignal?: number`, `onManualExpandChange?: (expanded: boolean) => void`, `onBoundsChange?: () => void`, `onSettled?: () => void`, `embeddedVisible?: boolean`
  - `computeTopPillMorphMetrics` accepts optional `forcedIdleHeightPx?: number` (overrides `idleHeight` and `idleRadius = Math.round(h / 2)`, disables notch when embedded).

- [ ] **Step 1: Write failing frontend unit tests** in `src/windows/top-pill/topPillHelpers.test.ts` verifying `computeTopPillMorphMetrics` locks idle height/radius to `forcedIdleHeightPx` (34/38/42) and ignores notch wings when embedded.
- [ ] **Step 2: Run `npm test` to verify RED**.
- [ ] **Step 3: Extract `TopPillCore.tsx` and update hooks/helpers**:
  - Support `forcedIdleHeightPx` in `computeTopPillMorphMetrics`, `TopPillIdleView`, and `useTopPillLayout`.
  - In `useTopPillLayout`: when `hostMode === "embedded-top-split"`, skip `set_top_pill_interactive_rects` IPC and call `onBoundsChange` / `onSettled` instead; sync `externalPillRef`.
  - In `useTopPillEvents`: accept `hostMode` (in `embedded-top-split`, skip redundant `top-pill-peek-changed` and fullscreen/dock-visibility store mutations already owned by `BottomDockApp`, and remove dead `SHELL_CLOSE_PILL_PANEL` listener).
  - In `TopPillCore.tsx`: support `collapseSignal`, `onManualExpandChange`, disable notch wings when embedded, and omit outer fullscreen/edge-indicator wrapper when embedded.
  - In `TopPillApp.tsx`: subscribe lightly to `customization` (`get_shell_customization` + `SHELL_CUSTOMIZATION_UPDATED`), apply document appearance, and return `null` whenever `customization.bottomDockLayoutMode === "top-floating-split"` before mounting `TopPillCore`.
  - Remove dead `SHELL_CLOSE_DOCK_PANELS` and `SHELL_CLOSE_PILL_PANEL` from `src/types/ipc.ts`.
- [ ] **Step 4: Run `npm test` and `npx tsc --noEmit` to verify GREEN**.

---

### Task 3: Unified Top Row UI (Oriel Order, Symmetrical Grid, Overflow Budget & Settings Polish)

**Files:**
- Modify: `src/windows/bottom-dock/dockHelpers.ts`
- Modify: `src/windows/bottom-dock/dockHelpers.test.ts`
- Modify: `src/windows/bottom-dock/BottomDockApp.tsx`
- Modify: `src/windows/bottom-dock/LeftIsland.tsx`
- Modify: `src/windows/bottom-dock/CenterIsland.tsx`
- Modify: `src/windows/bottom-dock/CenterDock.tsx`
- Modify: `src/windows/bottom-dock/RightIsland.tsx`
- Modify: `src/windows/bottom-dock/MorphingIslandShell.tsx`
- Modify: `src/windows/bottom-dock/hooks/useDockHitTestSync.ts`
- Modify: `src/windows/bottom-dock/components/right-island/SettingsCustomizationTab.tsx`

**Interfaces:**
- Produces:
  - `getBottomDockSizeMetrics(preset, scalePercent, layoutMode?)` returning unified `34/38/42` presets (floor `28px`) and `6/8/10` row gaps when `layoutMode === "top-floating-split"`.
  - `computeTopSplitAppsMaxWidth({ viewportWidth, pillWidth, rightIslandWidth, rowGapPx, edgePadPx }) -> number`.
  - `computeBottomDockVisibility` supporting `alertPeekOnly` so only `TopPillCore` renders during alert peek in `TopFloatingSplit`.

- [ ] **Step 1: Write failing frontend unit tests** in `src/windows/bottom-dock/dockHelpers.test.ts` covering:
  - `getBottomDockSizeMetrics` in `top-floating-split` mode (`compact: 34`, `default: 38`, `large: 42`, gaps `6/8/10`, safety floors at `75%` scale: `islandIdleHeight >= 28`, `dockButtonSizePx >= 24`, `dockIconSizePx >= 16`, `sidePillHeightPx >= 22`, `sideTextPx >= 10`).
  - `computeTopSplitAppsMaxWidth` clamping right-side Apps Dock so `RightIsland` stays inside the viewport.
  - `computeIslandTargetMetrics` honoring `idleHeight >= 28` for `top-floating-split`.
- [ ] **Step 2: Run `npm test` to verify RED**.
- [ ] **Step 3: Implement Unified Top Row UI**:
  - Update `dockHelpers.ts` (`getBottomDockSizeMetrics`, `computeTopSplitAppsMaxWidth`, `computeIslandTargetMetrics` floor `28`). Remove obsolete `computeMaxLeftDockWidth`.
  - Thread `layoutMode` into `getBottomDockSizeMetrics` across `BottomDockApp.tsx`, `LeftIsland.tsx`, `CenterIsland.tsx`, `CenterDock.tsx`, `RightIsland.tsx`, `MorphingIslandShell.tsx`, `useDockHitTestSync.ts`.
  - In `BottomDockApp.tsx`: render the Oriel-order 3-column symmetrical grid (`grid w-full grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-start`) with `columnGap: dockSizeMetrics.islandRowGapPx`:
    - Left (`justify-self-end`): `LeftIsland` (`unfoldDirection="down"`, `horizontalAlign="right"`).
    - Center (`justify-self-center`): `TopPillCore` (`hostMode="embedded-top-split"`, `forcedIdleHeightPx={dockSizeMetrics.islandIdleHeight}`, `externalPillRef={embeddedPillRef}`, `collapseSignal`, `onManualExpandChange`, `onBoundsChange`, `onSettled`).
    - Right (`justify-self-start flex items-start min-w-0`, gap `islandRowGapPx`): `CenterIsland` (`unfoldDirection="down"`, `horizontalAlign="left"`, `maxDockWidthPx={topSplitAppsMaxWidth}`) + `RightIsland` (`unfoldDirection="down"`, `horizontalAlign="right"`).
  - Handle `alertPeekOnly` visibility (show only center `TopPillCore`, hide left/right capsules with `pointer-events-none`) and render 1 centered top `showEdgeIndicator` when hidden in `TopFloatingSplit`.
  - Wire local 0ms mutual exclusion between `TopPillCore` and `leftMode` / `centerMode` / `rightMode` / `contextMenu`, and pass `embeddedPillRef` + `embeddedPillExpanded` into `useDockHitTestSync`.
  - Update `SettingsCustomizationTab.tsx` with clear unified Top Split note on size/scale/auto-hide and concise helper under `Show Battery in Idle Pill`.
- [ ] **Step 4: Run `npm test` and `npx tsc --noEmit` to verify GREEN**.

---

### Task 4: Docs Sync, Ponytail Diff Review & Full Verification Gate

**Files:**
- Modify: `DESIGN.md`
- Modify: `AGENTS.md`

- [ ] **Step 1: Update `DESIGN.md` and `AGENTS.md`** with natural, human-written documentation (`humanizer`) of the Conditional Unified Top Row architecture, using plain `->` arrows (no LaTeX).
- [ ] **Step 2: Run `/ponytail-review`** across the full `git diff` to verify zero dead code, zero duplication, and all callers covered.
- [ ] **Step 3: Run full Verification Gate** in Windows PowerShell after `. .\use-env.ps1`:
  - `npm run generate:ipc`
  - `npm run check:ipc`
  - `npx tsc --noEmit`
  - `npm test`
  - `npm run build`
  - `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`
  - `cargo test --manifest-path src-tauri/Cargo.toml`
  - `cargo check --manifest-path src-tauri/Cargo.toml --bins`
