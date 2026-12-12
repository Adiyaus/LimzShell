# LimzShell Phase 4 (Search Launcher & Alt+Tab Switcher) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Implement Phase 4 of LimzShell: a non-blocking Win32 `WH_KEYBOARD_LL` hook with fullscreen/settings bypass, a native Start Menu app indexer + command backend, and OLED Matte Black `search-overlay` (`Win`) and `switcher-overlay` (`Alt+Tab`) React UIs plus a live hook toggle in `bottom-dock`.

**Architecture:** A dedicated Win32 thread runs `SetWindowsHookExW(WH_KEYBOARD_LL)` and communicates purely via atomics and a bounded `SyncSender` channel (`try_send`) to a Tauri async worker that computes bounds/window lists, emits overlay events, and acquires foreground focus via `AllowSetForegroundWindow` + `AttachThreadInput` + `SetWindowPos` + `set_focus()`. Existing Phase 2 helpers (`.lnk` `IShellLinkW` parser, `AppsSharedState::icon_cache`, `WindowPreviewCache` + `PrintWindow`, Win32 clipboard, and 3-layer frameless subclassing) are reused directly rather than duplicated.

**Tech Stack:** Rust (Tauri v2, `windows` 0.58 Win32 APIs, `tokio`), React 19, TypeScript, Tailwind CSS v4, Framer Motion, Zustand, `node:test` + `cargo test`.

**Spec:** `PRD.md` (Section 2, Module C & D, Section 4, Section 6 Phase 4) + Phase 4 deliverables.

## Global Constraints

- Preserve all Phase 1–3 features (`top-pill`, `bottom-dock`, `limzshell-watchdog.exe`, `Ctrl+Alt+Shift+R`, 3-layer frameless subclassing).
- Zero `.unwrap()` / panic paths inside the `WH_KEYBOARD_LL` callback or hook thread; callback must execute in < 1ms with zero I/O or heavy locks.
- `UnhookWindowsHookEx` must execute cleanly on app exit (`quit_limzshell` / `RunEvent::Exit`).
- Fullscreen (`is_fullscreen == true`) or `enable_custom_hooks == false` must immediately pass through `CallNextHookEx`.
- No `eval()` or `Function()` in TypeScript calculator; use a safe recursive-descent parser.
- OLED Matte Black visual consistency (`#050507`, `#09090B`, `#141418`, `rgba(255,255,255,0.12)` border, Framer Motion spring).

## Review Focus

1. **Stuck `Win` / `Alt` modifier keys:** Swallowing standalone `Win` release without resetting kernel modifier state leaves `Win` stuck; injecting `[0xFF down, 0xFF up, vk up]` via `SendInput` and swallowing only the raw `Win` key-up while never swallowing `Alt` key-up prevents stuck modifiers. Tested via pure hook-decision state machine unit tests.
2. **Hidden overlay shown prematurely at startup:** Calling `apply_frameless_win32_style(..., ensure_visible = true)` on `search-overlay` / `switcher-overlay` at startup would reveal hidden windows; visibility must be driven by actual intended visibility state.
3. **Focus race / blur auto-close:** Transient blur events during `AttachThreadInput` focus handoff can immediately close an overlay; frontend `blur` listeners ignore blur for ~180ms after opening.
4. **Windows `Alt+<letter>` mnemonic beep in Switcher:** Typing letters while `Alt` is held triggers `WM_MENUCHAR` system menu/beep; handle `WM_MENUCHAR` with `MNC_CLOSE` in `frameless_subclass_proc` and `e.preventDefault()` on `keydown` in React.
5. **Fullscreen / Emergency Restore while overlay is open:** Entering fullscreen, toggling hooks off, or pressing `Ctrl+Alt+Shift+R` while an overlay is open must hide both overlays and reset hook atomic flags.

---

### Task 1: Multi-Window Config, 3-Layer Subclassing & Focus Helpers

**Files:**
- Modify: `src-tauri/tauri.conf.json:13-43`
- Modify: `src-tauri/src/os/window_pos.rs`
- Modify: `src-tauri/src/os/mod.rs`

**Interfaces:**
- Produces in `os::window_pos`:
  - `pub fn compute_center_bounds(monitor_x: i32, monitor_y: i32, monitor_width: u32, monitor_height: u32, scale_factor: f64, logical_width: f64, logical_height: f64) -> TopPillPhysicalBounds`
  - `pub fn enforce_hidden_overlay_frameless_sync(app: &AppHandle, label: &str)`
  - `pub fn show_and_focus_overlay(app: &AppHandle, label: &str) -> Result<(), String>`
  - `pub fn hide_overlay_window(app: &AppHandle, label: &str) -> Result<(), String>`

- [ ] **Step 1: Write unit tests for `compute_center_bounds` in `src-tauri/src/os/window_pos.rs`**
  Verify DPI scaling (1.0x, 1.5x), negative monitor origins, and clamping to monitor dimensions when logical size exceeds small scaled monitors.
- [ ] **Step 2: Configure `search-overlay` (640x440) and `switcher-overlay` (920x380) in `src-tauri/tauri.conf.json`**
  Both with `visible: false`, `transparent: true`, `decorations: false`, `shadow: false`, `alwaysOnTop: true`, `skipTaskbar: true`, `resizable: false`, `focus: false`.
- [ ] **Step 3: Implement overlay centering, `WM_MENUCHAR` suppression in `frameless_subclass_proc`, `enforce_hidden_overlay_frameless_sync`, `show_and_focus_overlay`, and `hide_overlay_window`**
  Use `AllowSetForegroundWindow(ASFW_ANY)` + `AttachThreadInput` + `SetWindowPos(HWND_TOPMOST, ...)` + `SetForegroundWindow` + `BringWindowToTop` + `window.set_focus()` on the main thread.
- [ ] **Step 4: Register startup frameless enforcement and `ScaleFactorChanged` / `Focused(true)` listeners in `src-tauri/src/os/mod.rs`**

---

### Task 2: Models, Settings Persistence & `WH_KEYBOARD_LL` Hook Engine

**Files:**
- Modify: `src-tauri/src/models/mod.rs`
- Modify: `src-tauri/src/os/taskbar.rs`
- Modify: `src-tauri/src/os/fullscreen.rs`
- Implement: `src-tauri/src/os/hooks.rs`

**Interfaces:**
- Produces in `models`:
  - `TaskbarSettings { hide_taskbar: bool, maximized_behavior: MaximizedDockBehavior, enable_custom_hooks: bool }` (with `#[serde(default = "default_enable_custom_hooks")]`)
  - `InstalledApp { id: String, name: String, launch_path: String, args: Option<String>, icon_base64: Option<String>, source: String }`
  - `SystemCommandResult { kind: String, message: String }`
  - `StartPomodoroEvent { minutes: u32, auto_start: bool }`
  - `SwitcherOpenEvent { windows: Vec<RunningApp>, initial_index: usize, reverse: bool }`
  - `SwitcherStepEvent { reverse: bool }`
- Produces in `os::hooks`:
  - `pub fn install_keyboard_hook(app: &AppHandle) -> Result<(), String>`
  - `pub fn uninstall_keyboard_hook() -> Result<(), String>`
  - `pub fn set_hooks_enabled(app: Option<&AppHandle>, enabled: bool)`
  - `pub fn set_fullscreen_bypass(app: Option<&AppHandle>, active: bool)`
  - `pub fn set_search_overlay_open(open: bool)`
  - `pub fn set_switcher_overlay_state(open: bool, sticky: bool)`

- [ ] **Step 1: Add Phase 4 models and `enable_custom_hooks` serde backward-compatibility test in `models/mod.rs`**
- [ ] **Step 2: Write pure state-machine unit tests in `src-tauri/src/os/hooks.rs`**
  Test `evaluate_key_event(...)` covering: fullscreen bypass, disabled bypass, `Win` standalone tap (toggle search + dummy inject), `Win+E` / `Win+Shift+S` passthrough, `Alt+Tab` / `Alt+Shift+Tab` swallow + step, `Alt` release commit vs sticky mode hold, and `Esc` cancel while switcher is active.
- [ ] **Step 3: Implement `WH_KEYBOARD_LL` dedicated Win32 message-loop thread + bounded channel worker in `src-tauri/src/os/hooks.rs`**
  Worker handles `ToggleSearchOverlay`, `SwitcherOpen`, `SwitcherStep`, `SwitcherCommit`, `SwitcherCancel`, driving `window_pos` and emitting `"search-open"`, `"switcher-open"`, `"switcher-step"`, `"switcher-commit"`, `"switcher-cancel"`.
- [ ] **Step 4: Wire `hooks` lifecycle into `os::mod.rs`, `taskbar.rs` (including `emergency_restore` hiding overlays & `shutdown_and_restore` calling `uninstall_keyboard_hook`), and `fullscreen.rs`**

---

### Task 3: Search Indexer, System Commands & Switcher Window Helpers

**Files:**
- Modify: `src-tauri/src/commands/system.rs`
- Modify: `src-tauri/src/commands/stash.rs`
- Create: `src-tauri/src/commands/search.rs`
- Modify: `src-tauri/src/commands/mod.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Produces in `commands::system`:
  - `pub(crate) fn parse_lnk_shortcut_entry(...) -> Option<ParsedShortcut>` (shared with `get_windows_taskbar_pins`)
  - `pub(crate) fn collect_running_apps_ordered(app: Option<&AppHandle>, preferred_fg: Option<isize>) -> Vec<RunningApp>`
  - `pub(crate) fn activate_window_hwnd(app: &AppHandle, hwnd: isize) -> Result<(), String>`
- Produces in `commands::stash`:
  - `pub(crate) fn copy_unicode_text_to_clipboard(text: &str) -> Result<(), String>`
- Produces in `commands::search` (Tauri commands):
  - `get_installed_apps`, `launch_search_app`, `execute_system_command`, `copy_search_result`, `hide_search_overlay`, `hide_switcher_overlay`, `set_switcher_sticky_mode`, `commit_switcher_window`

- [ ] **Step 1: Write unit tests in `commands/search.rs` & `commands/system.rs`**
  Test `should_ignore_shortcut_entry`, deduplication, `parse_pomo_command`, and `order_windows_mru` (placing active external HWND at index 0 so index 1 is previous window).
- [ ] **Step 2: Refactor shared `.lnk` parser and add `collect_running_apps_ordered` / `activate_window_hwnd` in `system.rs`, plus `copy_unicode_text_to_clipboard` in `stash.rs`**
- [ ] **Step 3: Implement Start Menu indexer (`%PROGRAMDATA%` + `%APPDATA%`) + startup pre-warm + all Phase 4 commands in `commands/search.rs`**
- [ ] **Step 4: Register `SearchAppsState` and all new commands in `src-tauri/src/lib.rs` + spawn background index warmup in `os::init_os_subsystems`**

---

### Task 4: Frontend Types, Top Pill Pomodoro Event & Bottom Dock Hook Toggle

**Files:**
- Modify: `src/types/ipc.ts`
- Modify: `src/stores/useShellStore.ts`
- Modify: `src/windows/top-pill/TopPillApp.tsx`
- Modify: `src/windows/bottom-dock/BottomDockApp.tsx`
- Modify: `src/windows/bottom-dock/QuickControlsPill.tsx`

**Interfaces:**
- `SHELL_EVENTS` gains `SEARCH_OPEN`, `SWITCHER_OPEN`, `SWITCHER_STEP`, `SWITCHER_COMMIT`, `SWITCHER_CANCEL`, `START_POMODORO`.
- `TaskbarSettings` gains `enableCustomHooks: boolean`.

- [ ] **Step 1: Update `src/types/ipc.ts` and `src/stores/useShellStore.ts`**
- [ ] **Step 2: Listen for `SHELL_EVENTS.START_POMODORO` in `TopPillApp.tsx` to start focus timer immediately with live toast**
- [ ] **Step 3: Add `"Custom Win Search & Alt+Tab"` toggle in `QuickControlsPill.tsx` Shell & Taskbar panel and pass `enableCustomHooks` through `BottomDockApp.tsx`**

---

### Task 5: Polished Search Launcher UI (`search-overlay`)

**Files:**
- Create: `src/windows/search-overlay/searchHelpers.ts`
- Create: `src/windows/search-overlay/searchHelpers.test.ts`
- Modify: `src/windows/search-overlay/SearchOverlayApp.tsx`

- [ ] **Step 1: Write unit tests in `src/windows/search-overlay/searchHelpers.test.ts`**
  Cover safe math parser (`18% of 240`, `240 * 18%`, `(15000 + 2500) * 12`, `100 - 15%`, division by zero -> null, non-math `"7zip"` -> null), quick command parsing (`pomo 25`, `timer 10`, `lock`, `sleep`, `restart`, `shutdown`), and app ranking.
- [ ] **Step 2: Run `node --experimental-strip-types --test src/windows/search-overlay/searchHelpers.test.ts` to verify failure before implementation**
- [ ] **Step 3: Implement `searchHelpers.ts` (safe recursive-descent evaluator + quick command parser + fuzzy matcher)**
- [ ] **Step 4: Run `searchHelpers.test.ts` to confirm pass**
- [ ] **Step 5: Implement OLED Matte Black `SearchOverlayApp.tsx`**
  Auto-focus & reset on `"search-open"` / `focus`, `ArrowUp`/`ArrowDown`/`Enter`/`Esc`, blur dismiss with open-grace window, inline calculator copy card, 1-step confirm for `restart`/`shutdown`, app list with refresh action.

---

### Task 6: Polished Alt+Tab Switcher UI (`switcher-overlay`) & Final Verification

**Files:**
- Create: `src/windows/switcher-overlay/switcherHelpers.ts`
- Create: `src/windows/switcher-overlay/switcherHelpers.test.ts`
- Modify: `src/windows/switcher-overlay/SwitcherOverlayApp.tsx`

- [ ] **Step 1: Write unit tests in `src/windows/switcher-overlay/switcherHelpers.test.ts`**
  Cover `filterSwitcherWindows` and `stepSelectionIndex` (forward, backward wrap, empty list).
- [ ] **Step 2: Implement `switcherHelpers.ts` and verify tests pass**
- [ ] **Step 3: Implement OLED Matte Black `SwitcherOverlayApp.tsx`**
  Subscribes to `"switcher-open"`, `"switcher-step"`, `"switcher-commit"`, `"switcher-cancel"`; renders horizontal responsive card grid with app icon, title, `X` close button, live/cached `get_app_window_previews` thumbnail, sharp highlight ring, mini filter pill on typing (`Alt` held or sticky toggle), `Backspace`/`Enter`/`Esc`/click/blur handling.
- [ ] **Step 4: Run full verification suite (after `. .\use-env.ps1`)**
  - `npx tsc --noEmit`
  - `npm run build`
  - `cargo test --manifest-path src-tauri/Cargo.toml`
  - `cargo check --bins --manifest-path src-tauri/Cargo.toml`
  - `node --experimental-strip-types --test` on all `*.test.ts` files
- [ ] **Step 5: Clean any temporary files and verify `git status` / clean workspace**
