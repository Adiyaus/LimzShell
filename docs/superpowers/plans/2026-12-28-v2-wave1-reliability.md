# LimzShell v2 Wave 1 Reliability & Core Bugfixes Plan (I1, I3, I7, I8)

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans with strict TDD (`test-driven-development`), `ponytail` (`full`), and `verification-before-completion`. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Fix four core v2 native shell reliability bugs (I1 Windows Autostart, I3 Control Center Brightness, I7 Auto-Hide When Idle, I8 Pill Media SMTC Detection) with minimal, zero-warning Rust changes and TDD unit coverage.

**Architecture:** All fixes stay strictly inside `crates/limzshell-core`, `crates/limzshell-native`, and `windows/installer/limzshell-v2.nsi`. Pure decision/scoring/parsing helpers are extracted and unit-tested first (RED -> GREEN) before wiring Win32/WMI/WinRT adapters.

**Tech Stack:** Rust (stable, `#![cfg_attr(not(test), deny(clippy::unwrap_used))]`), `windows` crate (Win32/WMI/DXVA2/WinRT SMTC), NSIS MUI2.

## Global Constraints

- Zero non-test `.unwrap()` calls; zero Clippy warnings (`cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings`).
- Scope strictly limited to Wave 1 (I1, I3, I7, I8). Do not touch Wave 2 features (I2, I4, I5, I6).
- Copywriting: zero em dash (`—`) in UI strings or comments; keep comments concise (1 line, why not what).
- Clean workspace: no stray temporary scripts or log files left behind.

## Review Focus

- Early Windows logon race: `--autostart` launched before `Shell_TrayWnd` or DWM/DXGI is ready -> bounded readiness retry up to ~12s + bounded `%LOCALAPPDATA%\LimzShell\startup.log` on fatal error.
- WMI `VT_UI1` + `WBEM_E_TYPE_MISMATCH` and multi-monitor DDC/CI: `variant_to_u8` handles `u8` first, `set_wmi_brightness` uses COM-safe `VT_I4` timeout and iterates all WMI instances, DDC/CI enumerates all display monitors, and slider drag coalesces without thread spam or silent error swallowing.
- Missed `WM_MOUSELEAVE` on fast cursor exit / focus loss: real-time `GetCursorPos` checks in `dock_window.rs` and `window.rs` plus a 120ms reconciliation timer active only when idle auto-hide is enabled and not fullscreen-hidden, with ~75ms edge-reveal dwell.
- Secondary playing SMTC session shadowed by paused/empty `CurrentSession` + startup HWND `GWLP_USERDATA` race: deterministic multi-session scoring, listeners attached to all active sessions, 3s safety-net reconciliation, capped backoff on SMTC manager init, and `register_top_pill_hwnd` after `GWLP_USERDATA` + immediate `sync_media_from_bridge()`.

---

## Task 1 (I1): Windows Autostart Reliability & Diagnostics

**Files:**
- Modify: `crates/limzshell-core/src/os/autostart.rs`
- Modify: `crates/limzshell-native/src/main.rs`
- Modify: `crates/limzshell-native/src/bridge.rs`
- Modify: `crates/limzshell-native/src/settings_window.rs`
- Modify: `windows/installer/limzshell-v2.nsi`

- [ ] **Step 1 (RED):** Add unit tests in `crates/limzshell-core/src/os/autostart.rs` for `AutostartState` evaluation (`Enabled`, `Disabled`, `DisabledByWindows`, `StalePath`) and `autostart_status_note_for_state()` copy (no em dash). Run `cargo test --manifest-path crates/Cargo.toml autostart` and verify failure.
- [ ] **Step 2 (GREEN):** Implement `AutostartState`, `evaluate_autostart_state()`, `autostart_status_note()`, and strengthen `is_autostart_enabled()`, `set_autostart_enabled()`, and `sync_autostart_path_if_enabled()` in `autostart.rs`.
- [ ] **Step 3:** Expose `autostart_status_note(&self) -> &'static str` in `crates/limzshell-native/src/bridge.rs` and display it as the "Start with Windows" subtitle in `crates/limzshell-native/src/settings_window.rs`.
- [ ] **Step 4:** In `crates/limzshell-native/src/main.rs`, detect `--autostart`, add bounded logon readiness wait (`FindWindowW(w!("Shell_TrayWnd"), None)` + retry backoff up to ~12s for `SharedGraphicsDevice::new()` and native host creation), and write bounded overwrite error log to `%LOCALAPPDATA%\LimzShell\startup.log` when `run()` fails.
- [ ] **Step 5:** In `windows/installer/limzshell-v2.nsi` (`SecCore`), if `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\LimzShell` already exists, update its value to `"$INSTDIR\${APP_EXE}" --autostart`.
- [ ] **Step 6:** Run `cargo test --manifest-path crates/Cargo.toml autostart` and verify PASS.

---

## Task 2 (I3): Control Center Brightness (WMI + Multi-Monitor DDC/CI + Coalescing Worker)

**Files:**
- Modify: `crates/limzshell-core/src/services/hud.rs`
- Modify: `crates/limzshell-native/src/bridge.rs`
- Modify: `crates/limzshell-native/src/dock_window.rs`

- [ ] **Step 1 (RED):** Add unit tests in `crates/limzshell-core/src/services/hud.rs` for `variant_to_u8` with `VARIANT::from(u8)` (`VT_UI1`), `u16`, `u32`, `i32`, clamping >100, negative `i32`, and `BrightnessCoalescer` (or latest-value coalescing helper). Run `cargo test --manifest-path crates/Cargo.toml hud` and verify failure.
- [ ] **Step 2 (GREEN):** Fix `variant_to_u8()` to try `u8::try_from(val)` first; fix `set_wmi_brightness()` to use `VARIANT::from(0i32)` for `Timeout` (with fallback) and iterate all `WmiMonitorBrightnessMethods` instances; replace `with_primary_physical_monitors()` with `EnumDisplayMonitors` multi-monitor DDC/CI enumeration; update `set_brightness_blocking()` to succeed iff at least one backend succeeds.
- [ ] **Step 3:** Replace per-drag thread spawning in `CoreBridge::set_brightness_async()` (`bridge.rs`) with a single coalescing worker thread (`limzshell-bright-worker`, latest-value wins, ~30ms throttle) that resyncs `latest_brightness` from hardware and emits/posts `CORE_EVENT_HARDWARE_HUD` to `bottom_dock_hwnd` on error, and exits cleanly on `CoreBridge::shutdown()`.
- [ ] **Step 4:** Verify `dock_window.rs` updates slider UI cleanly on `CORE_EVENT_HARDWARE_HUD` resync.
- [ ] **Step 5:** Run `cargo test --manifest-path crates/Cargo.toml hud` and verify PASS.

---

## Task 3 (I7): Auto-Hide When Idle Reliability

**Files:**
- Modify: `crates/limzshell-native/src/dock_state.rs`
- Modify: `crates/limzshell-native/src/dock_window.rs`
- Modify: `crates/limzshell-native/src/window.rs`

- [ ] **Step 1 (RED):** Update and add unit tests in `crates/limzshell-native/src/dock_state.rs` asserting `IDLE_AUTO_HIDE_DELAY_MS == 1200` and testing idle edge-reveal dwell timing helper (`IdleRevealDwell` or state method: requires >= 75ms continuous hover in reveal strip, resets immediately when cursor leaves strip). Run `cargo test --manifest-path crates/Cargo.toml dock_state` and verify failure.
- [ ] **Step 2 (GREEN):** Update `IDLE_AUTO_HIDE_DELAY_MS` to `1200` and implement the reveal dwell logic in `dock_state.rs`.
- [ ] **Step 3:** In `crates/limzshell-native/src/dock_window.rs`, remove `self.tracking_mouse` from `should_keep_visible_for_idle_hide()` (relying on real-time `GetCursorPos`), add `TIMER_IDLE_POLL_ID` (120ms, active only when `idle_hide.enabled && !fullscreen_hidden`, killed on disable/fullscreen/Drop) to reconcile cursor presence while visible and dwell-reveal while idle-hidden.
- [ ] **Step 4:** In `crates/limzshell-native/src/window.rs`, change `TopPillHost::is_cursor_inside()` to query `GetCursorPos` in real time against `current_pill_rect()` and sync `cursor_inside_pill`.
- [ ] **Step 5:** Run `cargo test --manifest-path crates/Cargo.toml dock_state` and verify PASS.

---

## Task 4 (I8): Pill Media Player SMTC Detection

**Files:**
- Modify: `crates/limzshell-core/src/services/media.rs`
- Modify: `crates/limzshell-native/src/window.rs`

- [ ] **Step 1 (RED):** Add unit tests in `crates/limzshell-core/src/services/media.rs` for `select_best_smtc_candidate()` covering: paused/empty current session vs playing secondary session, changing vs paused, two playing sessions preferring current session or richer metadata, and closed/stopped/empty-paused ignored. Run `cargo test --manifest-path crates/Cargo.toml media` and verify failure.
- [ ] **Step 2 (GREEN):** Implement `SmtcCandidateScore` / `select_best_smtc_candidate()` and refactor `resolve_active_session()` to always scan all `manager.GetSessions()` and rank deterministically.
- [ ] **Step 3:** Refactor `start_media_watcher()` in `media.rs` to:
  - Track `Vec<TrackedSession>` attached to all sessions in `GetSessions()` and resync listeners whenever sessions change or on reconciliation.
  - Use `recv_timeout(Duration::from_secs(3))` safety-net reconciliation (clamped by pending delayed resync deadline).
  - Replace the 4-attempt startup failure exit with capped exponential backoff retry loop respecting `SmtcSignal::Shutdown`.
- [ ] **Step 4:** In `crates/limzshell-native/src/window.rs` (`TopPillHost::create`), move `core.borrow().register_top_pill_hwnd(hwnd)` AFTER `SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize)` and immediately call `sync_media_from_bridge()` so already-playing media renders on frame 1.
- [ ] **Step 5:** Run `cargo test --manifest-path crates/Cargo.toml media` and verify PASS.

---

## Task 5: Audit & Full Verification

- [ ] Run `/ponytail-review`, `/antislop`, and `/antislop-code` over the complete `git diff`.
- [ ] Run full verification suite (zero warnings, 100% pass):
  - `cargo fmt --manifest-path crates/Cargo.toml -- --check`
  - `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings`
  - `cargo test --manifest-path crates/Cargo.toml`
  - `cargo check --manifest-path crates/Cargo.toml --bins`
- [ ] Verify `git status` contains only clean Wave 1 source changes and this plan file.
