# LimzShell Phase 4.11 (Sprint 2: Oriel-Style Unified Center Island) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Unify `Win` Search Launcher and `Alt+Tab` Window Switcher directly inside `bottom-dock`'s Center Island (`idle | preview | search | switcher`), reroute backend `WH_KEYBOARD_LL` hooks and safe focus management to `"bottom-dock"`, and retire the standalone `search-overlay` and `switcher-overlay` windows.

**Architecture:** Re-route all Rust hook actions, IPC commands, and `WindowEvent::Focused(false)` blur guards from `search-overlay` / `switcher-overlay` to `"bottom-dock"` without ever calling `hide_overlay_window(app, "bottom-dock")`, adding a temporary `overlay_autohide_override` in `taskbar.rs` and `focus_bottom_dock` (using `AllowSetForegroundWindow` + `AttachThreadInput` + `SetForegroundWindow` + `SetFocus`, zero `VK_MENU` injection) in `window_pos.rs`. On the frontend, `CenterIsland` morphs its single OLED Matte Black `#050507` shell smoothly upward into `'search'` or `'switcher'` via `MorphingIslandShell`, with mutual exclusion against Left/Right islands and automatic `ResizeObserver` hit-rect reporting. Finally, remove `search-overlay` and `switcher-overlay` from `tauri.conf.json`, `vite.config.ts`, `os/mod.rs`, and the filesystem so only 2 native WebView2 windows run.

**Tech Stack:** Rust (Tauri v2, `windows` 0.58 Win32 APIs), React 19, TypeScript, Tailwind CSS v4, Framer Motion 12, Zustand, `node:test`, `cargo test`.

**Spec:** Phase 4.11 Sprint 2 prompt specification + `PRD.md`.

## Global Constraints

- Preserve `.device_event_filter(tauri::DeviceEventFilter::Always)` in `src-tauri/src/lib.rs`.
- Preserve `win_held` / `win_replayed` / combo replay / `LockWorkStation` and strict `Alt+Tab` swallow + `FailsafePoller` state machine in `src-tauri/src/os/hooks.rs`.
- Preserve `top-pill`, Left Island, Right Island, `fullscreen.rs` (highest priority fullscreen bypass), `taskbar.rs` Work Area (`DOCK_RESERVED_BOTTOM_LOGICAL = 64.0`), and `limzshell-watchdog.exe`.
- NEVER call `hide_overlay_window(app, "bottom-dock")` on Search/Switcher close, commit, cancel, or blur.
- Zero `VK_MENU` / fake `Alt` injection when focusing `"bottom-dock"`.
- Runtime must register only 2 WebView2 windows (`top-pill`, `bottom-dock`) with zero remaining hardcoded `"search-overlay"` or `"switcher-overlay"` window references.

## Review Focus

1. **Autohide wake-up & restore around Search/Switcher:** Opening Search/Switcher while a maximized app hides `bottom-dock` must immediately clear `auto_hidden` (unless `FULLSCREEN_ACTIVE == true`) before emitting `search-open`/`switcher-open`, and restore auto-hide only after Search/Switcher closes/commits. Covered by `taskbar::tests`.
2. **Launcher button + `Win` key state parity:** Opening Search via Center Dock's Windows Launcher button must set `HOOK_STATE.search_open = true` and `search_opened_at_ms` so the next `Win` tap closes Search cleanly without double-opening. Covered by `commands::search` + `hooks::tests`.
3. **Blur guard without killing `Alt+Tab` or initial focus:** `WindowEvent::Focused(false)` on `"bottom-dock"` and JS `window.blur` must ignore transient blurs within the 200ms (Search) / 250ms (Switcher) grace period or while physical `Alt` is held, and leave hook flags untouched during idle/Left/Right island blurs. Covered by `hooks::tests`.
4. **Type-to-Filter sticky promotion & `Alt+Tab` commitment:** Typing in Switcher auto-enables `switcher_sticky = true` in Rust and keeps `selected_hwnd` synced so releasing `Alt` does not prematurely commit while filtering, and `AltTabCommit` emits `switcher-cancel` -> activates target HWND -> releases autohide override. Covered by `switcherHelpers.test.ts` and `hooks::tests`.
5. **Expanded Center Island click-through & bounds clamping:** Expanding Center Island up to ~584px (Search) or ~880–980px (Switcher) must stay inside `bottom-dock` bounds without clipping Left/Right islands, and update `interactive_rects` immediately so there are no mouse dead zones. Covered by `window_pos::tests` and `dockHelpers.test.ts`.

---

### Task 1: Reroute Backend Hooks, Autohide Override, Focus & Blur Guard to `"bottom-dock"`

**Files:**
- Modify: `src-tauri/src/os/taskbar.rs`
- Modify: `src-tauri/src/os/window_pos.rs`
- Modify: `src-tauri/src/os/hooks.rs`
- Modify: `src-tauri/src/os/mod.rs`
- Modify: `src-tauri/src/commands/search.rs`
- Modify: `src-tauri/tauri.conf.json`

**Interfaces:**
- Produces in `os::hooks`:
  - `pub const SEARCH_CLOSE_EVENT: &str = "search-close";`
  - `pub fn is_center_overlay_active() -> bool`
  - `pub fn handle_bottom_dock_blur(app: &AppHandle)`
- Produces in `os::taskbar`:
  - `pub fn sync_overlay_autohide_override(app: &AppHandle)`
  - `pub fn should_hold_autohide_for_overlay(is_fullscreen: bool, overlay_active: bool) -> bool`
- Produces in `os::window_pos`:
  - `pub const BOTTOM_DOCK_CANVAS_WIDTH: f64 = 1380.0;`
  - `pub fn focus_bottom_dock(app: &AppHandle) -> Result<(), String>`

- [ ] **Step 1: Add unit tests for overlay autohide override (`taskbar.rs`), `BOTTOM_DOCK_CANVAS_WIDTH` (`window_pos.rs`), and center overlay state/blur guard (`hooks.rs`).**
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml` to confirm new tests fail before implementation.**
- [ ] **Step 3: Implement `sync_overlay_autohide_override` in `taskbar.rs`, `focus_bottom_dock` + `1380.0` canvas width in `window_pos.rs`, `"bottom-dock"` rerouting + `handle_bottom_dock_blur` in `hooks.rs`, `WindowEvent::Focused(false)` wiring in `os/mod.rs`, and command updates in `commands/search.rs`.**
- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml` and `cargo check --bins` (in `src-tauri`) to verify all Rust tests pass.**

---

### Task 2: Integrate Search Launcher & Alt+Tab Switcher into `CenterIsland` (`bottom-dock`)

**Files:**
- Modify: `src/types/ipc.ts`
- Move & Update: `src/windows/search-overlay/searchHelpers.ts` -> `src/windows/bottom-dock/searchHelpers.ts`
- Move & Update: `src/windows/search-overlay/searchHelpers.test.ts` -> `src/windows/bottom-dock/searchHelpers.test.ts`
- Move & Update: `src/windows/switcher-overlay/switcherHelpers.ts` -> `src/windows/bottom-dock/switcherHelpers.ts`
- Move & Update: `src/windows/switcher-overlay/switcherHelpers.test.ts` -> `src/windows/bottom-dock/switcherHelpers.test.ts`
- Modify: `src/windows/bottom-dock/MorphingIslandShell.tsx`
- Modify: `src/windows/bottom-dock/CenterDock.tsx`
- Create: `src/windows/bottom-dock/CenterSearchPanel.tsx`
- Create: `src/windows/bottom-dock/CenterSwitcherPanel.tsx`
- Modify: `src/windows/bottom-dock/CenterIsland.tsx`
- Modify: `src/windows/bottom-dock/BottomDockApp.tsx`

**Interfaces:**
- Consumes in `src/types/ipc.ts`: `SHELL_EVENTS.SEARCH_CLOSE: "search-close"`.
- Produces in `switcherHelpers.ts`: `computeSwitcherDeckWidth(cardCount: number, maxAvailableWidth: number, minIdleWidth?: number): number`.
- Produces in `MorphingIslandShell.tsx`: optional `morphTransition?: Transition` prop for Search (`360/30/0.85`) and Switcher (`400/32/0.8`) spring physics.
- Produces in `CenterIsland.tsx`: full `"idle" | "preview" | "search" | "switcher"` morphing states above `CenterDock` separated by `border-b border-white/[0.06]`.

- [ ] **Step 1: Move `searchHelpers.*` and `switcherHelpers.*` into `src/windows/bottom-dock/` and add failing test for `computeSwitcherDeckWidth`.**
- [ ] **Step 2: Run `node --experimental-strip-types --test src\windows\bottom-dock\*.test.ts` to verify failure.**
- [ ] **Step 3: Implement `SEARCH_CLOSE`, `computeSwitcherDeckWidth`, `morphTransition` prop on `MorphingIslandShell`, active Launcher indicator in `CenterDock`, `CenterSearchPanel`, `CenterSwitcherPanel`, `CenterIsland`, and `BottomDockApp` mutual-exclusion + focus/blur/hit-rect orchestration.**
- [ ] **Step 4: Run `node --experimental-strip-types --test src\windows\bottom-dock\*.test.ts src\windows\top-pill\*.test.ts` to verify pass.**

---

### Task 3: Retire Standalone `search-overlay` & `switcher-overlay` Windows

**Files:**
- Modify: `src-tauri/tauri.conf.json` (remove `search-overlay` and `switcher-overlay` window entries; set `bottom-dock` width to `1380`)
- Modify: `vite.config.ts` (keep only `top-pill` and `bottom-dock` inputs)
- Modify: `src-tauri/src/os/mod.rs` & `src-tauri/src/os/window_pos.rs` (remove unused `search-overlay` / `switcher-overlay` setup & helper functions)
- Delete: `windows/search-overlay.html`, `windows/switcher-overlay.html`, `src/windows/search-overlay/`, `src/windows/switcher-overlay/`

- [ ] **Step 1: Remove retired window definitions, HTML entrypoints, Vite inputs, and dead directories.**
- [ ] **Step 2: Grep entire `src/` and `src-tauri/src/` for `"search-overlay"` and `"switcher-overlay"` to verify zero remaining references.**

---

### Task 4: Verification (`verification-before-completion`)

- [ ] **Step 1: Run `. .\use-env.ps1; npx tsc --noEmit` -> expect 0 errors.**
- [ ] **Step 2: Run `. .\use-env.ps1; npm run build` -> expect clean Vite output for `top-pill.html` and `bottom-dock.html` only.**
- [ ] **Step 3: Run `. .\use-env.ps1; cargo test --manifest-path src-tauri/Cargo.toml` -> expect all tests pass.**
- [ ] **Step 4: Run `. .\use-env.ps1; cd src-tauri; cargo check --bins` -> expect both `limzshell` and `limzshell-watchdog` pass with 0 errors.**
