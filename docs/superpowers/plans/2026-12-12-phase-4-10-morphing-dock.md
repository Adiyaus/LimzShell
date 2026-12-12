# LimzShell Phase 4.10 (Sprint 1: Oriel-Style Seamless Morphing Dock Engine & UI Polish) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Refactor `bottom-dock` from floating gap popovers into three continuous, bottom-anchored OLED Matte Black (`#050507`) morphing islands (`Left`, `Center`, `Right`) inside a fixed transparent bounding box with multi-rect click-through, and unify visual craft tokens across `bottom-dock` and `top-pill`.

**Architecture:** Lock the `bottom-dock` native Win32 window to a fixed logical canvas (`1240 x 560`, clamped to monitor work area on smaller screens) while leaving `taskbar.rs` work-area reservation untouched (`64px`). In `window_pos.rs`, run ~18–45ms `GetCursorPos` hit-testing with a `6px` hysteresis margin against the 3 actual island rectangles reported by React, and emit `bottom-dock-outside-click` on fresh mouse clicks in transparent regions while an island is expanded. On the frontend, a shared `MorphingIslandShell` measures intrinsic trigger-bar width and expanded-panel height via `ResizeObserver` and animates numeric `width`, `height`, and `borderRadius` (`26 -> 22`) using Framer Motion spring (`stiffness: 350, damping: 30, mass: 0.85`) with `overflow-hidden` and `origin-bottom` so every panel expands seamlessly from its own dock capsule.

**Tech Stack:** Rust (Tauri v2, `windows` 0.58 Win32 APIs), React 19, TypeScript, Tailwind CSS v4, Framer Motion 12, Zustand, `node:test`, `cargo test`.

**Spec:** Phase 4.10 Sprint 1 specification + `PRD.md` (Module B, Section 4).

## Global Constraints

- Strict boundary: NEVER modify `src-tauri/src/os/hooks.rs`, `src-tauri/src/os/fullscreen.rs`, `src-tauri/src/os/taskbar.rs`, `.device_event_filter(...)` in `src-tauri/src/lib.rs`, `search-overlay`, or `switcher-overlay`.
- Zero `window.set_size(...)` / `SetWindowPos` resizing on `bottom-dock` during island expand/collapse transitions; keep 3-layer Win32 frameless subclassing (`GWL_EXSTYLE` passthrough toggling).
- Reserve Work Area height (`DOCK_RESERVED_BOTTOM_LOGICAL = 64.0`) remains at idle dock height (~64px), never 560px.
- Numeric-to-numeric Framer Motion springs (`type: "spring", stiffness: 350, damping: 30, mass: 0.85`) for `width`, `height`, and `borderRadius` (`26 -> 22`), never animating `height: "auto"`.
- Unified visual craft tokens across `bottom-dock` and `top-pill`: OLED Matte Black `#050507`, elevated sub-cards `#111115`, crisp border `rgba(255,255,255,0.10)`, top inner rim `inset 0 1px 0 rgba(255,255,255,0.08)`, secondary labels `#8E8E93`, `tabular-nums` for metrics.
- Terminal verification after final edit (after `. .\use-env.ps1`): `npx tsc --noEmit`, `npm run build`, `cargo test --manifest-path src-tauri/Cargo.toml`, and `cargo check --bins` in `src-tauri`.

## Review Focus

1. **Slider drag capture vs outside-click dismiss:** Dragging a Brightness/Volume slider past the edge of Right Island must retain cursor capture (`left_button_held && last_ignore == Some(false)`) and never fire `bottom-dock-outside-click` because `mouse_was_down` was already `true`. Covered by `window_pos::tests`.
2. **Icon lift & tooltip clipping inside `overflow-hidden` Center Island:** Idle Center Island (`52px` tall, `borderRadius: 26`) must keep magnified dock icons (`34px` button, `scale: 1.18`, `y: -3.5`) within `52px` height and render unpinned tooltips in a sibling `pointer-events-none` layer above the shell so nothing clips. Covered by layout verification and `dockHelpers.test.ts`.
3. **Rapid cross-morph switching without close-then-open:** Switching `system <-> weather` inside Left Island or `controls <-> sound <-> wifi <-> bluetooth <-> notifications <-> shell` inside Right Island must keep `isExpanded = true`, cross-fade content via `AnimatePresence mode="popLayout"`, and immediately spring to the new panel's measured dimensions.
4. **Hover travel from running dock icon to attached Preview Shelf:** Because the Preview Shelf mounts inside the same `CenterIsland` shell directly above the bottom dock row (`bottom-[52px]`), cursor movement from icon to preview stays inside one continuous hit-test rect and clears `previewCloseTimerRef`.
5. **Sub-pixel ResizeObserver IPC churn & compact viewport safety:** Rect sync coalesces via `requestAnimationFrame` + integer-rounded signature deduplication, and `compute_bottom_centered_bounds` clamps the `1240 x 560` canvas inside smaller work areas. Covered by `window_pos::tests` and `dockHelpers.test.ts`.

---

### Task 1: Unified `1240 x 560` Bounding Box & Multi-Rect Outside-Click Hit-Testing

**Files:**
- Modify: `src-tauri/tauri.conf.json:29-42`
- Modify: `src-tauri/src/os/window_pos.rs`
- Modify: `src/types/ipc.ts:1-19`

**Interfaces:**
- Produces in `os::window_pos`:
  - `pub const BOTTOM_DOCK_CANVAS_WIDTH: f64 = 1240.0;`
  - `pub const BOTTOM_DOCK_CANVAS_HEIGHT: f64 = 560.0;`
  - `DOCK_HOVER_HYSTERESIS_PX = 6.0`
  - `pub fn should_emit_bottom_dock_outside_click(cursor_x: i32, cursor_y: i32, bounds: TopPillPhysicalBounds, scale_factor: f64, rects: &[DockRect], has_active_overlay: bool, prev_mouse_down: bool, mouse_down: bool) -> bool`
- Produces in `src/types/ipc.ts`:
  - `SHELL_EVENTS.BOTTOM_DOCK_OUTSIDE_CLICK: "bottom-dock-outside-click"`

- [ ] **Step 1: Write failing tests in `src-tauri/src/os/window_pos.rs`**
  Test `BOTTOM_DOCK_CANVAS_WIDTH == 1240.0`, `BOTTOM_DOCK_CANVAS_HEIGHT == 560.0`, `6px` hysteresis margin, and `should_emit_bottom_dock_outside_click` (active overlay + fresh press outside rects -> `true`; inside rects -> `false`; active drag `prev_mouse_down == true` -> `false`; no active overlay -> `false`).
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml window_pos::tests` to verify failure**
  Expected: FAIL (`should_emit_bottom_dock_outside_click` undefined and canvas constants mismatch).
- [ ] **Step 3: Implement fixed canvas constants, `6px` hysteresis, and outside-click event emission in `window_pos.rs`; update `tauri.conf.json` and `src/types/ipc.ts`**
  Emit `"bottom-dock-outside-click"` to `"bottom-dock"` via `app_handle.emit_to("bottom-dock", "bottom-dock-outside-click", ())`.
- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml window_pos::tests` to verify pass**
  Expected: PASS (0 failures).

---

### Task 2: Shared Morphing Island Shell, Craft Tokens & Geometry Helpers

**Files:**
- Modify: `src/styles/globals.css`
- Modify: `src/windows/bottom-dock/dockHelpers.ts`
- Modify: `src/windows/bottom-dock/dockHelpers.test.ts`
- Create: `src/windows/bottom-dock/MorphingIslandShell.tsx`

**Interfaces:**
- Produces in `src/windows/bottom-dock/dockHelpers.ts`:
  - `export type CenterIslandMode = "idle" | "preview" | "search" | "switcher";`
  - `export function computeIslandTargetMetrics(params: { isExpanded: boolean; idleWidth: number; idleHeight: number; expandedMinWidth: number; expandedContentHeight: number; idleRadius?: number; expandedRadius?: number }): { width: number; height: number; borderRadius: number }`
- Produces in `src/windows/bottom-dock/MorphingIslandShell.tsx`:
  - `ISLAND_IDLE_HEIGHT = 52`, `ISLAND_IDLE_RADIUS = 26`, `ISLAND_EXPANDED_RADIUS = 22`, `ISLAND_MORPH_SPRING`
  - `MorphingIslandShell`, `PillSwitch`, `OledSlider`

- [ ] **Step 1: Write failing tests in `src/windows/bottom-dock/dockHelpers.test.ts`**
  Test `computeIslandTargetMetrics` for idle (`borderRadius: 26`, `height: 52`, `width: idleWidth`), expanded wider than idle (`width: expandedMinWidth`, `borderRadius: 22`, `height: 52 + content`), and expanded narrower than idle (`width: idleWidth`).
- [ ] **Step 2: Run `node --experimental-strip-types --test src\windows\bottom-dock\dockHelpers.test.ts` to verify failure**
  Expected: FAIL (`computeIslandTargetMetrics` undefined).
- [ ] **Step 3: Update OLED Matte Black & `#8E8E93` CSS tokens in `globals.css`, implement `computeIslandTargetMetrics` + `CenterIslandMode` in `dockHelpers.ts`, and create `MorphingIslandShell.tsx`**
- [ ] **Step 4: Run `node --experimental-strip-types --test src\windows\bottom-dock\dockHelpers.test.ts` to verify pass**
  Expected: PASS.

---

### Task 3: Three Seamless Morphing Islands (`LeftIsland`, `RightIsland`, `CenterIsland`) & `BottomDockApp`

**Files:**
- Modify: `src/windows/bottom-dock/SystemMonitorPill.tsx`
- Modify: `src/windows/bottom-dock/WeatherMiniPill.tsx`
- Create: `src/windows/bottom-dock/LeftIsland.tsx`
- Modify: `src/windows/bottom-dock/QuickControlsPill.tsx`
- Modify: `src/windows/bottom-dock/NotificationCenterPopover.tsx`
- Create: `src/windows/bottom-dock/RightIsland.tsx`
- Modify: `src/windows/bottom-dock/CenterDock.tsx`
- Modify: `src/windows/bottom-dock/DockWindowPreviewCard.tsx`
- Create: `src/windows/bottom-dock/CenterIsland.tsx`
- Modify: `src/windows/bottom-dock/BottomDockApp.tsx`

**Interfaces:**
- Consumes: `MorphingIslandShell`, `PillSwitch`, `OledSlider`, `CenterIslandMode`, `SHELL_EVENTS.BOTTOM_DOCK_OUTSIDE_CLICK`.
- Produces:
  - `LeftIsland` (`mode: "system" | "weather" | null` with fluid in-place cross-morph).
  - `RightIsland` (`mode: "controls" | "wifi" | "bluetooth" | "sound" | "notifications" | "shell" | null` with fluid in-place cross-morph and active trigger pill indicator).
  - `CenterIsland` (`centerMode: CenterIslandMode`, attached sliding preview shelf inside the single OLED container, unclipped idle tooltips, Sprint 2 `'search'` / `'switcher'` mode slots).
  - `BottomDockApp` (`flex items-end justify-center gap-3`, measuring `[leftIslandRef, centerIslandRef, rightIslandRef, contextMenuRef]` into `set_bottom_dock_interactive_rects`).

- [ ] **Step 1: Refactor `SystemMonitorPill.tsx`, `WeatherMiniPill.tsx`, and create `LeftIsland.tsx`**
  Expose inner panel components (`SystemMonitorPanel`, `WeatherPanel`) without outer pop-up chrome and wire `LeftIsland` through `MorphingIslandShell`.
- [ ] **Step 2: Refactor `QuickControlsPill.tsx`, `NotificationCenterPopover.tsx`, and create `RightIsland.tsx`**
  Upgrade toggles to `PillSwitch` and sliders to `OledSlider`; expose `QuickControlsPanel` and `NotificationCenterPanel` inside `RightIsland`'s single morphing shell.
- [ ] **Step 3: Refactor `CenterDock.tsx`, `DockWindowPreviewCard.tsx`, and create `CenterIsland.tsx`**
  Mount the attached sliding preview shelf (`DockWindowPreviewShelf`) inside `CenterIsland`'s expanded bay (`bottom-[52px]`), preserve responsive dock magnification (`h-[34px] w-[34px]`, `scale: 1.18`, `y: -3.5`) within the `52px` idle pill, and render idle tooltips in an unclipped sibling layer.
- [ ] **Step 4: Wire `BottomDockApp.tsx` with 3-island state, `SHELL_EVENTS.BOTTOM_DOCK_OUTSIDE_CLICK` + `Escape` + `blur` dismissal, and rAF-coalesced multi-rect reporting**

---

### Task 4: Visual Craft Alignment on `top-pill` (`TopPillApp` & Views)

**Files:**
- Modify: `src/windows/top-pill/TopPillApp.tsx`
- Modify: `src/windows/top-pill/MediaView.tsx`
- Modify: `src/windows/top-pill/PomodoroView.tsx`
- Modify: `src/windows/top-pill/StashView.tsx`
- Modify: `src/windows/top-pill/BatteryView.tsx`

- [ ] **Step 1: Align `TopPillApp.tsx` and sub-views (`MediaView`, `PomodoroView`, `StashView`, `BatteryView`) to the unified `#050507` / `#111115` / `rgba(255,255,255,0.10)` / `inset 0 1px 0 rgba(255,255,255,0.08)` / `#8E8E93` craft tokens without changing layout, hit-testing, or drag-and-drop behavior.**

---

### Task 5: Full Verification (`verification-before-completion`)

- [ ] **Step 1: Run frontend unit tests**
  `node --experimental-strip-types --test src\windows\bottom-dock\*.test.ts src\windows\top-pill\*.test.ts` -> expect 0 failures.
- [ ] **Step 2: Run TypeScript typecheck**
  `. .\use-env.ps1; npx tsc --noEmit` -> expect exit code 0.
- [ ] **Step 3: Run Vite production bundle**
  `. .\use-env.ps1; npm run build` -> expect exit code 0.
- [ ] **Step 4: Run Rust tests & binary check**
  `. .\use-env.ps1; cargo test --manifest-path src-tauri/Cargo.toml` and `cd src-tauri; cargo check --bins` -> expect exit code 0.
