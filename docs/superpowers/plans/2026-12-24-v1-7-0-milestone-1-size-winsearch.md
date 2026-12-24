# LimzShell v1.7.0 Milestone 1 (I1 Size Calibration & Scale + I2 WinSearch Strip) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Calibrate Top Pill and Bottom Dock size presets with manual `75%-115%` (`5%` step) scale sliders (I1), and upgrade WinSearch empty-query `Frequently Used` to a 5-column horizontal tile strip with 2D keyboard navigation (I2).

**Architecture:** Rust `ShellCustomizationConfig` remains the single source of truth for persisted scale fields (`top_pill_scale_percent`, `bottom_dock_scale_percent`) exported via `ts-rs`. Frontend pure helpers (`getTopPillSizeMetrics`, `getBottomDockSizeMetrics`, `resolveSearchNextIndex`) drive numeric-only Framer Motion morphs, hit-test synchronization, proportional inner chrome, and unified 2D keyboard focus across both WinSearch zones.

**Tech Stack:** Rust (Tauri v2, serde, ts-rs), React 19, TypeScript, Tailwind CSS v4, Framer Motion, Node built-in test runner.

**Spec:** User Milestone 1 brief + `AGENTS.md` + `DESIGN.md`.

## Global Constraints

- Zero `backdrop-filter: blur(...)` anywhere in CSS or components.
- Keep click-to-expand interaction unchanged; do not add `TopFloatingSplit` placeholders or dead code.
- Edit only `src-tauri/src/models/mod.rs` for IPC schema changes; regenerate `src/types/ipc.generated.ts` via `npm run generate:ipc` and verify with `npm run check:ipc`.
- New `ShellCustomizationConfig` fields must use `#[serde(default = "default_shell_scale_percent")]` and sanitize in `ShellCustomizationConfig::sanitized()` for v1.6.0 backward compatibility.
- Reuse `OledSlider`, `getTopPillSizeMetrics`, `getBottomDockSizeMetrics`, and `buildDefaultSearchView` without speculative wrappers.

## Review Focus

- Legacy v1.6.0 `shell-customization.json` missing `topPillScalePercent` / `bottomDockScalePercent` must deserialize to `100` cleanly.
- Out-of-range or off-step scale values (`0`, `77`, `78`, `102`, `103`, `999`, `NaN`) must clamp to `75..=115` and snap to nearest multiple of `5`.
- Extreme combinations (`compact` at `75%` and `large` at `115%`) must honor safety floors (`idleHeight >= 24`, `islandIdleHeight >= 36`, `dockIconSizePx >= 18`, `sideTextPx >= 10`), never clip dock hover magnification, and stay inside fixed `476x276` / `1380x560` canvases.
- `computeIslandTargetMetrics` and `computeBottomDockHitTestRects` must not override `36px` scaled dock heights back up to `40px`.
- WinSearch 2D navigation must wrap horizontally inside `0..frequentCount`, return `null` for `ArrowLeft`/`ArrowRight` in the vertical list or active query so input cursor editing remains natural, and handle `frequentCount === totalCount` (no `Apps` section) without out-of-bounds indices.

---

### Task 1: Rust Schema, Scale Sanitization & `ts-rs` IPC Generation

**Files:**
- Modify: `src-tauri/src/models/mod.rs`
- Generated: `src/types/ipc.generated.ts` (via `npm run generate:ipc`)

**Interfaces:**
- Produces: `ShellCustomizationConfig.top_pill_scale_percent: u16`, `ShellCustomizationConfig.bottom_dock_scale_percent: u16`, `sanitize_shell_scale_percent(value: u16) -> u16`.

- [ ] **Step 1: Write failing Rust unit tests in `src-tauri/src/models/mod.rs`**
  Add tests for `sanitize_shell_scale_percent` (clamping `0 -> 75`, `200 -> 115`, snapping `77 -> 75`, `78 -> 80`, `102 -> 100`, `103 -> 105`) and v1.6.0 JSON backward compatibility (omitted scale fields default to `100`).
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml --lib models::tests`**
  Expected: FAIL (missing `sanitize_shell_scale_percent` and scale fields).
- [ ] **Step 3: Implement `default_shell_scale_percent`, `sanitize_shell_scale_percent`, and config fields in `src-tauri/src/models/mod.rs`**
  Clamp to `75..=115` and snap via `((clamped + 2) / 5) * 5`; invoke in `ShellCustomizationConfig::sanitized()`.
- [ ] **Step 4: Run `npm run generate:ipc` and `cargo test --manifest-path src-tauri/Cargo.toml --lib models::tests`**
  Expected: PASS and `src/types/ipc.generated.ts` updated with `topPillScalePercent` and `bottomDockScalePercent`.

---

### Task 2: Frontend Store Normalization + Calibrated Scaled Metrics (TDD)

**Files:**
- Modify: `src/stores/shellCustomization.ts`
- Modify: `src/windows/top-pill/topPillStateMachine.ts`
- Modify: `src/windows/top-pill/topPillHelpers.ts`
- Modify: `src/windows/bottom-dock/dockHelpers.ts`
- Test: `src/windows/bottom-dock/shellAppearance.test.ts`, `src/windows/bottom-dock/dockHelpers.test.ts`, `src/windows/top-pill/topPillHelpers.test.ts`, `src/windows/top-pill/topPillStateMachine.test.ts`

**Interfaces:**
- Consumes: `ShellCustomizationConfig.topPillScalePercent`, `ShellCustomizationConfig.bottomDockScalePercent`.
- Produces: `sanitizeShellScalePercent(raw: unknown): number`, `getTopPillSizeMetrics(preset, scalePercent = 100)`, `computeIdlePillWidth(..., scalePercent = 100)`, `computeTopPillMorphMetrics({ ..., scalePercent })`, `getBottomDockSizeMetrics(preset, scalePercent = 100)`.

- [ ] **Step 1: Write failing frontend tests for scale sanitization, calibrated base presets, scaled metrics + safety floors, and 75%-115% canvas/clipping bounds**
- [ ] **Step 2: Run `npm test`**
  Expected: FAIL on new preset values and missing scale support.
- [ ] **Step 3: Implement `sanitizeShellScalePercent` + defaults in `src/stores/shellCustomization.ts`, calibrate `dockMagnify` headroom for compact `44px` capsules, update `getTopPillSizeMetrics` / `computeTopPillMorphMetrics` / `computeIdlePillWidth`, and update `getBottomDockSizeMetrics` / `computeIslandTargetMetrics` (`>= 36`) / `computeBottomDockHitTestRects` (`>= 36`)**
- [ ] **Step 4: Run `npm test`**
  Expected: PASS across all Top Pill and Bottom Dock helper tests.

---

### Task 3: Wire Scale Props, Audit Inner Chrome & Add Settings Manual Scale Sliders

**Files:**
- Modify: `src/windows/top-pill/TopPillApp.tsx`
- Modify: `src/windows/top-pill/components/TopPillIdleView.tsx`
- Modify: `src/windows/top-pill/hooks/useTopPillLayout.ts`
- Modify: `src/windows/bottom-dock/BottomDockApp.tsx`
- Modify: `src/windows/bottom-dock/LeftIsland.tsx`
- Modify: `src/windows/bottom-dock/CenterIsland.tsx`
- Modify: `src/windows/bottom-dock/CenterDock.tsx`
- Modify: `src/windows/bottom-dock/RightIsland.tsx`
- Modify: `src/windows/bottom-dock/MorphingIslandShell.tsx`
- Modify: `src/windows/bottom-dock/hooks/useDockHitTestSync.ts`
- Modify: `src/windows/bottom-dock/components/right-island/SettingsCustomizationTab.tsx`

**Interfaces:**
- Consumes: `customization.topPillScalePercent`, `customization.bottomDockScalePercent`, `OledSlider` (`min`, `max`, `step`).
- Produces: Proportional inner padding/icon sizing across Top Pill & Bottom Dock and `Manual Scale` sliders (`75%-115%`, step `5%`, conditional `100%` reset button).

- [ ] **Step 1: Extend `OledSlider` in `MorphingIslandShell.tsx` with optional `min = 0`, `max = 100`, `step = 1` props**
- [ ] **Step 2: Thread `topPillScalePercent` through `useTopPillLayout`, `TopPillApp`, and `TopPillIdleView`, scaling idle chrome, typography, and icons proportionally**
- [ ] **Step 3: Thread `bottomDockScalePercent` through `BottomDockApp`, `useDockHitTestSync`, `MorphingIslandShell`, `LeftIsland`, `CenterIsland`, `CenterDock`, and `RightIsland`, replacing hardcoded `px-3` and static `17px`/`18px` side icons with metric-derived sizing**
- [ ] **Step 4: Add `Manual Scale` slider rows below `Top Pill Size` and `Bottom Dock Size` in `SettingsCustomizationTab.tsx` with `tabular-nums` percentage readout and conditional `100%` reset button**
- [ ] **Step 5: Run `npx tsc --noEmit`**
  Expected: Exit code `0`.

---

### Task 4: WinSearch Frequently Used Horizontal Strip & 2D Keyboard Navigation (TDD)

**Files:**
- Modify: `src/windows/bottom-dock/searchHelpers.ts`
- Modify: `src/windows/bottom-dock/CenterSearchPanel.tsx`
- Test: `src/windows/bottom-dock/searchHelpers.test.ts`

**Interfaces:**
- Produces: `resolveSearchNextIndex(params: { currentIndex: number; key: "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight"; totalCount: number; frequentCount: number; isHorizontalFrequentActive: boolean }): number | null`.

- [ ] **Step 1: Write failing tests in `src/windows/bottom-dock/searchHelpers.test.ts` covering horizontal wrap, vertical jumps between zones, `ArrowLeft`/`ArrowRight` returning `null` in vertical list or query mode, and `frequentCount === totalCount`**
- [ ] **Step 2: Run `npm test`**
  Expected: FAIL (`resolveSearchNextIndex` not exported).
- [ ] **Step 3: Implement `resolveSearchNextIndex` in `src/windows/bottom-dock/searchHelpers.ts`**
- [ ] **Step 4: Update `CenterSearchPanel.tsx` to use `resolveSearchNextIndex` in `handleKeyDown` and render the 5-column `Frequently Used` horizontal tile strip (`28x28px` icon, single-line truncated `11px` label, `surface-selected` + accent indicator, click -> `executeItem`, context menu -> `openAppRowContextMenu`) while keeping unified `itemRefs` and `scrollIntoView`**
- [ ] **Step 5: Run `npm test` and `npx tsc --noEmit`**
  Expected: PASS with exit code `0`.

---

### Task 5: Ponytail Diff Review & Full Verification Gate

- [ ] **Step 1: Run `git diff --stat` and audit every changed file against `/ponytail-review` and `antislop` checklists (no dead code, no `backdrop-filter: blur`, no over-engineering)**
- [ ] **Step 2: Run full Verification Gate in Windows PowerShell after `. .\use-env.ps1`:**
  - `npm run generate:ipc`
  - `npm run check:ipc`
  - `npx tsc --noEmit`
  - `npm test`
  - `npm run build`
  - `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`
  - `cargo test --manifest-path src-tauri/Cargo.toml`
  - `cargo check --manifest-path src-tauri/Cargo.toml --bins`
- [ ] **Step 3: Confirm `git status` has no temporary/scratch files left in the workspace**
