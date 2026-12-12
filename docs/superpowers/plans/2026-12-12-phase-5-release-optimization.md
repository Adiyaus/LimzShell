# Phase 5: Production Release Readiness & RAM/Idle-CPU Optimization Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Prepare LimzShell v1.0.0 for Windows NSIS production release with leaner WebView2/preview/idle-CPU footprints, a rapid `Alt+Tab` race guard, a Win32 single-instance mutex guard, bundled watchdog execution, and an `HKCU` Windows auto-start toggle.

**Architecture:** Apply targeted, minimal optimizations across `tauri.conf.json`, `Cargo.toml`, `lib.rs`, `hooks.rs`, `taskbar.rs`, `preview.rs`, `system.rs`, `TopPillApp.tsx`, and `bottom-dock` components without altering `.device_event_filter(DeviceEventFilter::Always)`, pure-swallow `Win`/`Alt+Tab` state machines, `fullscreen.rs`, Win32 frameless subclassing, or Oriel/macOS animations.

**Tech Stack:** Rust, Tauri v2 (`tauri-build`, NSIS bundler), `windows` crate v0.58 (`Win32_System_Registry`, `Win32_System_Threading`), React 19, TypeScript, Vite, Node test runner.

**Spec:** Phase 5 prompt specification & [PRD.md](../../../PRD.md)

## Global Constraints

- Preserve `.device_event_filter(tauri::DeviceEventFilter::Always)` in `src-tauri/src/lib.rs`.
- Do NOT alter pure-swallow `Win` / `Alt+Tab` logic in `hooks.rs`, `fullscreen.rs`, Win32 frameless subclassing, or Oriel visual/animation design.
- Keep WebView2 GPU hardware acceleration enabled; NEVER use `EmptyWorkingSet`.
- Keep `panic = "unwind"` in `[profile.release]` so `std::panic::set_hook` and `limzshell-watchdog.exe` both remain effective.
- Dot-source `. .\use-env.ps1` before running `npm`/`cargo`/`npx` commands; do NOT run full `npm run tauri build` in this session.

## Review Focus

- Identical `additionalBrowserArgs` on both `top-pill` and `bottom-dock` so WebView2 shares one data directory and avoids second-window init failure.
- Single-instance mutex (`Local\LimzShell_SingleInstance_Mutex`) runs before panic hook, taskbar hiding, or hooks, and keeps its handle alive until process exit.
- Clean checkout `cargo test` / `cargo check --bins` must pass even before `build:watchdog:release` has populated `bundle-bin/`, while `npm run tauri build` bundles `limzshell-watchdog.exe` beside `limzshell.exe`.
- Rapid `Alt+Tab` worker commit must not clobber `alt_down` when physical `Alt` is already pressed again for the next session.
- Clearing JS thumbnail preview maps on `centerMode === "idle"` must also invalidate in-flight preview fetches so resolved promises cannot re-populate stale frames.

---

### Task 1: Cargo Profiles, Registry Feature, Tauri Config & Watchdog Bundling

**Files:**
- Modify: `src-tauri/Cargo.toml`
- Modify: `src-tauri/tauri.conf.json`
- Modify: `src-tauri/build.rs`
- Modify: `package.json`
- Modify: `.gitignore`
- Modify: `src-tauri/src/os/taskbar.rs`

**Interfaces:**
- Produces in `taskbar.rs`: `resolve_watchdog_path_from_exe(current_exe: &Path) -> Result<PathBuf, String>`

- [ ] **Step 1: Write failing unit test in `src-tauri/src/os/taskbar.rs` for `resolve_watchdog_path_from_exe` (dev `target/debug` and installed `<install_dir>` layouts)**
- [ ] **Step 2: Run targeted Rust test to verify failure (`cargo test --manifest-path src-tauri/Cargo.toml resolve_watchdog_path`)**
- [ ] **Step 3: Implement `resolve_watchdog_path_from_exe` in `taskbar.rs`, update `ensure_watchdog_running` to use it, and update `src-tauri/Cargo.toml` (version `1.0.0`, `Win32_System_Registry`, dev/release profiles with `panic = "unwind"`), `src-tauri/tauri.conf.json` (`additionalBrowserArgs`, `version: "1.0.0"`, `targets: ["nsis"]`, `resources: { "bundle-bin/": "" }`, `nsis.installMode: "currentUser"`), `src-tauri/build.rs` (`create_dir_all("bundle-bin")`), `package.json` (`build:watchdog` / `build:watchdog:release`), and `.gitignore`**
- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml resolve_watchdog_path` and verify PASS**

---

### Task 2: Single-Instance Guard & Rapid `Alt+Tab` Race-Condition Safeguard

**Files:**
- Modify: `src-tauri/src/lib.rs`
- Modify: `src-tauri/src/os/hooks.rs`

**Interfaces:**
- Produces in `lib.rs`: `SingleInstanceGuard` + `acquire_single_instance_guard() -> Option<SingleInstanceGuard>`
- Produces in `hooks.rs`: `reset_switcher_atomics_for_commit(state: &HookAtomics, alt_physically_down: bool) -> bool`

- [ ] **Step 1: Write failing unit test in `src-tauri/src/os/hooks.rs` verifying `reset_switcher_atomics_for_commit` preserves `alt_down` when `alt_physically_down == true` and clears it when `false`**
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml reset_switcher_atomics_for_commit` to verify failure**
- [ ] **Step 3: Implement `reset_switcher_atomics_for_commit` in `hooks.rs`, wire `commit_and_close_switcher` with `is_any_alt_physically_down()`, and implement `SingleInstanceGuard` (`Local\LimzShell_SingleInstance_Mutex`, `GetLastError() == ERROR_ALREADY_EXISTS`) at the top of `limzshell_lib::run()` in `src-tauri/src/lib.rs`**
- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml hooks::tests` to verify PASS**

---

### Task 3: Native Windows Auto-Start Commands & Settings UI Toggle

**Files:**
- Modify: `src-tauri/src/commands/system.rs`
- Modify: `src-tauri/src/lib.rs`
- Modify: `src/windows/bottom-dock/QuickControlsPill.tsx`
- Modify: `src/windows/bottom-dock/RightIsland.tsx`

**Interfaces:**
- Produces in `system.rs`: `format_autostart_command(exe_path: &Path) -> String`, `get_autostart_enabled() -> Result<bool, String>`, `set_autostart_enabled(enabled: bool) -> Result<bool, String>`

- [ ] **Step 1: Write failing unit test in `src-tauri/src/commands/system.rs` for `format_autostart_command` and UTF-16 null-terminated encoding**
- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml format_autostart_command` to verify failure**
- [ ] **Step 3: Implement `get_autostart_enabled` and `set_autostart_enabled` (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, value `LimzShell`) in `system.rs`, register both in `lib.rs`, add `"Launch at Windows Startup"` `PillSwitch` to `QuickControlsPanel` (`subView === "shell"`), and adjust `RightIsland` shell fallback height**
- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml system::tests` to verify PASS**

---

### Task 4: Thumbnail Memory Hygiene & Idle CPU < 1% Tuning + `README.md`

**Files:**
- Modify: `src-tauri/src/commands/preview.rs`
- Modify: `src-tauri/src/commands/battery.rs`
- Modify: `src-tauri/src/commands/system.rs`
- Modify: `src-tauri/src/os/window_pos.rs`
- Modify: `src/windows/top-pill/topPillHelpers.ts`
- Modify: `src/windows/top-pill/topPillHelpers.test.ts`
- Modify: `src/windows/top-pill/TopPillApp.tsx`
- Modify: `src/windows/bottom-dock/BottomDockApp.tsx`
- Modify: `src/windows/bottom-dock/SystemMonitorPill.tsx`
- Modify: `src/windows/bottom-dock/QuickControlsPill.tsx`
- Modify: `README.md`

**Interfaces:**
- Produces in `topPillHelpers.ts`: `shouldUpdateClockSnapshot(prev: Date, next: Date, includeSubMinute: boolean): boolean`
- Updates `SystemMonitorPill.tsx`: `useSystemStatsPolling(includeProcesses: boolean, paused?: boolean)`
- Updates `QuickControlsPill.tsx`: `useQuickControlsState(isOpen: boolean, paused?: boolean)`

- [ ] **Step 1: Write failing test in `src/windows/top-pill/topPillHelpers.test.ts` for `shouldUpdateClockSnapshot`**
- [ ] **Step 2: Run `node --experimental-strip-types --test src/windows/top-pill/topPillHelpers.test.ts` to verify failure**
- [ ] **Step 3: Tighten `PREVIEW_CACHE_LIMIT` to `16` in `preview.rs`, tune idle backend polling intervals (`battery.rs` 15s, `system.rs` 1500ms, `window_pos.rs` 120ms when hidden), implement `shouldUpdateClockSnapshot` + idle/fullscreen clock & visualizer gating in `TopPillApp.tsx`, clear preview caches on `centerMode === "idle"` in `BottomDockApp.tsx`, slow/pause idle polling in `SystemMonitorPill.tsx` and `QuickControlsPill.tsx`, and update `README.md` for v1.0**
- [ ] **Step 4: Run full frontend tests and all 5 required verification commands (`tsc --noEmit`, `npm run build`, `cargo test`, `cargo check --bins`, `cargo build --release --bin limzshell-watchdog`)**
