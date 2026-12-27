# LimzShell v2.0.0 Phase 4 Production Cutover & Release Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:executing-plans` and `ponytail` (mode `full`) to implement this plan milestone-by-milestone. Steps use checkbox (`- [ ]`) syntax for tracking. Do NOT auto-commit at the end so the user can review and live-test.

**Goal:** Complete LimzShell v2.0.0 Native production readiness: standalone `limzshell-watchdog` with zero-CPU kernel wait and clean-exit sentinel, single-instance guard, Win32 System Tray icon, production binary icon/version/DPI manifest polish, reliable zero-UAC Windows Autostart, native WinHTTP GitHub Releases Auto-Updater, NSIS per-user installer + portable ZIP packaging + GitHub Actions release workflow, and final release documentation and verification.

**Architecture:** All new production code lives in the `crates/` Rust workspace (`limzshell-core`, `limzshell-native`, and new member `limzshell-watchdog`), using pure Win32 / WinHTTP APIs with zero Tauri/WebView2/reqwest/`ts-rs` leaks. Legacy `src-tauri/` remains untouched and fully buildable with zero diff on `src/types/ipc.generated.ts`.

**Tech Stack:** Rust 1.100+, `windows` 0.58 (Win32, Direct2D, DirectComposition, WinHTTP, Shell_NotifyIconW, OpenProcess/WaitForSingleObject, CreateEventW/CreateMutexW, Registry, Task Scheduler), NSIS MUI2, PowerShell 5.1, GitHub Actions (`windows-latest`).

**Spec:** User Phase 4 prompt, `AGENTS.md`, `DESIGN.md`, `PRD.md`, `crates/Phase3B_FullShell_Report.md`.

## Global Constraints

1. Branch: `feat/v2-phase4-cutover-release` created from clean `feat/v2-phase3b-full-shell-parity`. Do not delete `src-tauri/`.
2. Zero `tauri`, `wry`, `tao`, `webview2`, `reqwest`, or `ts-rs` leak in `limzshell-native` and `limzshell-watchdog`.
3. `npm run check:ipc` must exit 0 with zero diff on `src/types/ipc.generated.ts`.
4. `#![cfg_attr(not(test), deny(clippy::unwrap_used))]` enforced across all crates in `crates/`.
5. Combined Idle Private Working Set (`limzshell-native.exe` + `limzshell-watchdog.exe`) `< 38 MB` (target `28-33 MB`); settled Idle CPU `0.0%`.
6. Zero em dashes (`R-02`) and clean `->` arrows across all `.md`, code comments, and UI copy.
7. Do NOT auto-commit at the end of Phase 4.

## Review Focus

1. Watchdog false-positive restore on clean exit vs missed restore on hard-kill: test both sentinel-signaled clean exit (watchdog skips restore and exits) and un-signaled crash/kill (watchdog restores taskbar, work areas, and cloaked flyouts within 2s).
2. Second instance race condition: launching `limzshell-native.exe` while an instance already runs must immediately signal the existing instance and exit cleanly without touching taskbar, work area, hooks, or spawning a duplicate watchdog.
3. Explorer.exe restart: System Tray icon must re-register when `RegisterWindowMessageW("TaskbarCreated")` fires.
4. Updater host & integrity validation: reject non-HTTPS URLs, non-GitHub hosts, path traversal in asset filenames, and mismatched SHA-256 digests before launching any downloaded installer.
5. Autostart upgrade & quoting: quoted paths with spaces, verbatim `\\?\` prefix stripping, zero-UAC operation, and auto-repair when upgrading from v1.7.x to v2.0.0.

---

## Milestone 0: Branch Setup, Discovery & Master Plan

- [x] Dot-source `. .\use-env.ps1` and verify clean git status on `feat/v2-phase3b-full-shell-parity`.
- [x] Create and checkout `feat/v2-phase4-cutover-release`.
- [x] Inspect `src-tauri/` watchdog, autostart, updater, icons, `windows/`, and `.github/workflows/release.yml`.
- [x] Write this phased plan to `docs/superpowers/plans/2026-12-27-v2-phase4-cutover-release.md`.

---

## Milestone 1: Production Binary Hardening, Single-Instance, System Tray & Standalone Watchdog

**Files:**
- Modify: `crates/Cargo.toml` (add `limzshell-watchdog` workspace member)
- Create: `crates/limzshell-watchdog/Cargo.toml`
- Create: `crates/limzshell-watchdog/src/main.rs`
- Create: `crates/limzshell-native/src/watchdog.rs`
- Create: `crates/limzshell-native/src/single_instance.rs`
- Create: `crates/limzshell-native/src/tray.rs`
- Create: `crates/limzshell-native/build.rs`
- Create: `crates/limzshell-native/limzshell-native.manifest`
- Modify: `crates/limzshell-native/Cargo.toml` (lightweight build-dep for `.rc` / icon + version + manifest embedding)
- Modify: `crates/limzshell-native/src/main.rs` (single-instance guard, optional `--debug-log`, watchdog spawn + clean-exit sentinel, tray host integration)
- Modify: `crates/limzshell-native/src/window.rs` (handle `WM_APP_ACTIVATE_INSTANCE` if needed, clean quit via `WM_ENDSESSION`)

**Steps:**
- [ ] **Step 1.1:** Write unit tests for `limzshell-watchdog` argument parsing (`--pid`, `--clean-exit-event`, `--work-area`, `--work-area-state`, `--flyout-state`) and sentinel event naming (`Local\LimzShell_v2_CleanExit_<pid>`), verify RED, then implement `crates/limzshell-watchdog` using `limzshell-core::os::taskbar` + `limzshell-core::os::flyout_cloak` + kernel `WaitForSingleObject(process_handle, INFINITE)` with clean-exit event check (`WaitForSingleObject(event, 0) == WAIT_OBJECT_0`).
- [ ] **Step 1.2:** Implement `crates/limzshell-native/src/watchdog.rs` (creates named clean-exit event `Local\LimzShell_v2_CleanExit_<pid>`, spawns sibling `limzshell-watchdog.exe` with `CREATE_NO_WINDOW | DETACHED_PROCESS | CREATE_BREAKAWAY_FROM_JOB`, signals clean-exit event on clean shutdown). Add unit tests for path resolution and event name formatting.
- [ ] **Step 1.3:** Implement `crates/limzshell-native/src/single_instance.rs` using `CreateMutexW(None, false, "Local\\LimzShell_v2_SingleInstance")`. When `ERROR_ALREADY_EXISTS`, find existing `LimzShellNativeSettings` or `LimzShellNativeTopPill` window and `PostMessageW` a registered activation message so the running instance opens Settings, then exit cleanly.
- [ ] **Step 1.4:** Implement `crates/limzshell-native/src/tray.rs` (`Shell_NotifyIconW` with embedded icon resource, tooltip `"LimzShell 2.0.0"`, `TaskbarCreated` re-registration, left-click toggle Settings, right-click `TrackPopupMenu`: `Open Settings`, `Toggle Bar Position (Top / Bottom)`, `Check for Updates`, separator, `Restore Taskbar & Quit`).
- [ ] **Step 1.5:** Add `crates/limzshell-native/build.rs` and `crates/limzshell-native/limzshell-native.manifest` (`dpiAwareness = PerMonitorV2`, `icon.ico` resource ID 1, FileVersion/ProductVersion `2.0.0.0`, ProductName `"LimzShell"`). Keep `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` and optional `--debug-log` file logging.
- [ ] **Step 1.6:** Wire single-instance, watchdog, and tray into `crates/limzshell-native/src/main.rs`. Run `cargo test --manifest-path crates/Cargo.toml` and `cargo build --release --manifest-path crates/Cargo.toml` and verify both `limzshell-native.exe` and `limzshell-watchdog.exe` build cleanly.

---

## Milestone 2: Reliable Windows Autostart & Native WinHTTP Auto-Updater

**Files:**
- Create: `crates/limzshell-core/src/os/autostart.rs`
- Modify: `crates/limzshell-core/src/os/mod.rs`
- Create: `crates/limzshell-core/src/services/updater.rs`
- Modify: `crates/limzshell-core/src/services/mod.rs`
- Modify: `crates/limzshell-core/src/events.rs` (add `UpdateStatusUpdated(UpdaterStatus)` event)
- Modify: `crates/limzshell-core/Cargo.toml` (add `sha2` or Win32 BCrypt SHA-256 -> prefer native Win32 `Win32_Security_Cryptography` BCrypt for zero new crate bloat!)
- Modify: `crates/limzshell-native/src/bridge.rs` (autostart helpers, async update check/download/install, `CORE_EVENT_UPDATER`, startup `sync_autostart_path_if_enabled()`)
- Modify: `crates/limzshell-native/src/settings_window.rs` (`Start with Windows` toggle in `Behavior & Shell`, compact `Updates & About` section with version `v2.0.0`, status, `Check for Updates` / `Download & Install` button, and clean-quit handoff)
- Modify: `crates/limzshell-native/src/main.rs` & `crates/limzshell-native/src/window.rs` (wire tray `Check for Updates`, non-intrusive `SystemToast` when an update is found, and clean shutdown when installer launches)

**Steps:**
- [ ] **Step 2.1:** Write TDD unit tests for `crates/limzshell-core/src/os/autostart.rs` (quoted path formatting, verbatim prefix stripping, StartupApproved byte parsing, Task Scheduler XML escaping) -> verify RED -> implement `is_autostart_enabled()`, `set_autostart_enabled(bool)`, and `sync_autostart_path_if_enabled()` using per-user `HKCU\Run` + `LeastPrivilege` Task Scheduler migration/fallback (zero UAC).
- [ ] **Step 2.2:** Write TDD unit tests for `crates/limzshell-core/src/services/updater.rs` (SemVer comparison including `v` prefix and pre-release handling, strict HTTPS GitHub host allowlist `github.com` / `objects.githubusercontent.com` / `release-assets.githubusercontent.com`, asset selection for `*_x64-setup.exe` + `SHA256SUMS.txt` parsing, Win32 BCrypt SHA-256 digest verification) -> verify RED -> implement native WinHTTP updater with RAII handle guard, `WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY`, bounded buffers, timeouts, and `%TEMP%\LimzShell-Update\<filename>` download.
- [ ] **Step 2.3:** Wire autostart and updater into `CoreBridge`, `SettingsHost` (`Start with Windows` toggle + `Updates & About` section passing anti-slop UI & WCAG AA across all 5 themes), `TopPillHost` (`SystemToast` on new release), and `TrayHost` (`Check for Updates`).
- [ ] **Step 2.4:** Run `cargo test --manifest-path crates/Cargo.toml` and `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings`.

---

## Milestone 3: Version Alignment (`v2.0.0`), NSIS Installer & Portable Release Packaging

**Files:**
- Modify: `crates/limzshell-core/Cargo.toml` (`version = "2.0.0"`)
- Modify: `crates/limzshell-native/Cargo.toml` (`version = "2.0.0"`)
- Modify: `crates/limzshell-watchdog/Cargo.toml` (`version = "2.0.0"`)
- Create: `windows/installer/limzshell-v2.nsi`
- Create: `scripts/build-v2-release.ps1`
- Create: `.github/workflows/release-v2.yml`
- Modify: `.gitignore` (add `dist-v2/`)

**Steps:**
- [ ] **Step 3.1:** Bump workspace crate versions to `2.0.0` across `limzshell-core`, `limzshell-native`, and `limzshell-watchdog`.
- [ ] **Step 3.2:** Create per-user MUI2 NSIS installer `windows/installer/limzshell-v2.nsi` (`$LOCALAPPDATA\LimzShell`, `RequestExecutionLevel user`, graceful shutdown of running `limzshell-native.exe`/`limzshell-watchdog.exe`/`limzshell.exe`, Start Menu + optional Desktop shortcuts, `HKCU` Uninstall entry with version `2.0.0` and accurate size, uninstaller restoring taskbar visibility and removing autostart with optional config preservation, Finish page with `"Launch LimzShell"` checked by default).
- [ ] **Step 3.3:** Create `scripts/build-v2-release.ps1` (dot-sources `. .\use-env.ps1`, builds release binaries, creates `dist-v2/LimzShell_2.0.0_x64_portable.zip` with `README-portable.txt`, compiles `dist-v2/LimzShell_2.0.0_x64-setup.exe` when `makensis` is available, and writes `dist-v2/SHA256SUMS.txt`). Add `dist-v2/` to `.gitignore`.
- [ ] **Step 3.4:** Create `.github/workflows/release-v2.yml` triggered on `v2.*` tags and `workflow_dispatch` on `windows-latest` (fmt, clippy, test, release build, NSIS compile, portable ZIP, `SHA256SUMS.txt`, GitHub Release upload).
- [ ] **Step 3.5:** Run `.\scripts\build-v2-release.ps1` and verify `dist-v2/` outputs and checksums.

---

## Milestone 4: Release Documentation (`docs/releases/v2.0.0.md` & `crates/Phase4_Release_Report.md`)

**Files:**
- Create: `docs/releases/v2.0.0.md`
- Create: `crates/Phase4_Release_Report.md`

**Steps:**
- [ ] **Step 4.1:** Draft and humanize `docs/releases/v2.0.0.md` (clear, grounded English GitHub Release Notes covering v1.7.x -> v2.0.0 architectural shift, measured RAM/CPU/binary size, unified bar, Lucide icon engine, 120Hz lockstep morphing, watchdog, tray, autostart, and updater; zero hype, zero em dashes).
- [ ] **Step 4.2:** Write and humanize `crates/Phase4_Release_Report.md` with actual measured verification gate results, live watchdog hard-kill recovery evidence, RAM/CPU/binary metrics, and pre-tag `v2.0.0` manual checklist.

---

## Milestone 5: Full Audit, Verification Gates, Live Watchdog Hard-Kill Test & Final Metrics

**Steps:**
- [ ] **Step 5.1:** Audit full diff with `/ponytail-review`, `antislop`, `antislop-code`, `antislop-ui`, `anti-slop-design` (zero non-test `.unwrap()`, zero em dashes `R-02`, zero `tauri`/`ts-rs`/`reqwest` in `crates/`, strict HTTPS updater validation).
- [ ] **Step 5.2:** Run all verification gates after `. .\use-env.ps1`:
  - `npm run check:ipc`
  - `cargo fmt --manifest-path crates/Cargo.toml -- --check`
  - `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings`
  - `cargo test --manifest-path crates/Cargo.toml`
  - `cargo build --release --manifest-path crates/Cargo.toml`
  - `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings`
  - `cargo test --manifest-path src-tauri/Cargo.toml`
- [ ] **Step 5.3:** Run automated Live Watchdog Hard-Kill & Recovery Test on `crates/target/release/limzshell-native.exe`:
  - Verify `limzshell-watchdog.exe` spawns automatically.
  - Verify second `limzshell-native.exe` instance exits immediately without duplicating processes.
  - Measure combined Idle Private Working Set (`< 38 MB`) and settled Idle CPU (`0.0%`).
  - Run `Stop-Process -Id <native_pid> -Force` and verify within `<= 2s` that `Shell_TrayWnd` is visible (`IsWindowVisible == true`) and `limzshell-watchdog.exe` exits cleanly.
- [ ] **Step 5.4:** Update `crates/Phase4_Release_Report.md` and `docs/releases/v2.0.0.md` with exact final measured numbers. Verify `git status` is clean of scratch/temp files (`dist-v2/` ignored) and DO NOT auto-commit.
