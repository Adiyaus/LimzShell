# LimzShell v2.0.0 Phase 4 production cutover and release report

Phase 4 completes the production infrastructure for LimzShell v2.0.0 Native on branch `feat/v2-phase4-cutover-release` (branched from `feat/v2-phase3b-full-shell-parity`). Legacy `src-tauri/` remains intact and passes all format, clippy, test, and `ts-rs` IPC sync checks as a rollback safety net until v2.0.0 installation is verified.

## Migration summary (Phase 0 -> Phase 4)

- **Phase 0 & 1 (Core extraction):** Separated shared Win32/WinRT OS services and domain models into `crates/limzshell-core` while preserving 100% IPC contract parity (`src/types/ipc.generated.ts`).
- **Phase 2 (Top Pill native):** Built `TopPillHost` on Direct3D 11, Direct2D 1.1, DirectWrite, and DirectComposition with 120Hz spring physics, media controls, Pomodoro timer, File Stash, clipboard history, battery monitor, notifications, and hardware HUD.
- **Phase 3A & 3B (Full shell parity):** Added `BottomDockHost` (in-place morphing Left/Right islands and Center dock), `WinSearchHost`, `AltTabSwitcherHost`, `SettingsHost`, lock-free `WH_KEYBOARD_LL` hooks, and the 52-icon vector Lucide engine on a single shared GPU device.
- **Phase 4 (Production cutover and release):** Added the detached `limzshell-watchdog` crate, single-instance mutex guard, Win32 System Tray icon, embedded icon/version/PerMonitorV2 manifest resources, zero-UAC Windows autostart, native WinHTTP GitHub Releases auto-updater with SHA-256 verification, per-user NSIS MUI2 installer script, local packaging script, and GitHub Actions `release-v2.yml` workflow.

## Phase 4 deliverables

1. **Standalone Watchdog (`crates/limzshell-watchdog/src/main.rs` & `crates/limzshell-native/src/watchdog.rs`):**
   - Shares `limzshell-core::os::taskbar` with zero Tauri dependency (`#![windows_subsystem = "windows"]`).
   - Holds a handle to the named manual-reset clean-exit event (`Local\LimzShell_v2_CleanExit_<pid>`) before calling `WaitForSingleObject(parent_handle, INFINITE)` so the event state survives parent termination without race conditions.
   - Skips recovery on clean exit (`Ctrl+Alt+Q`, Tray Quit, `WM_ENDSESSION`, or updater handoff) and immediately restores `Shell_TrayWnd`, `Shell_SecondaryTrayWnd`, multi-monitor work areas, and cloaked flyouts on crash or force-kill.
2. **Single-Instance Guard (`crates/limzshell-native/src/single_instance.rs`):**
   - Acquires `Local\LimzShell_v2_SingleInstance` before touching GPU, taskbar, work area, or hooks.
   - When already held (`ERROR_ALREADY_EXISTS`), posts `RegisterWindowMessageW("LimzShell_v2_Activate")` to `LimzShellNativeTray` to open Settings on the running instance and exits immediately.
3. **Windows System Tray (`crates/limzshell-native/src/tray.rs`):**
   - Registers embedded icon resource ID 1 with tooltip `"LimzShell 2.0.0"`, re-registers on `TaskbarCreated` if `explorer.exe` restarts, toggles Settings on left click, and shows a native `TrackPopupMenu` on right click (`Open Settings`, `Toggle Bar Position (Top / Bottom)`, `Check for Updates`, `Restore Taskbar & Quit`).
4. **Production Binary Polish (`crates/limzshell-native/build.rs`, `limzshell-native.rc`, `limzshell-native.manifest`):**
   - Embeds `src-tauri/icons/icon.ico`, `VS_VERSION_INFO` (`2.0.0.0`, ProductName `"LimzShell"`), and `dpiAwareness = PerMonitorV2` manifest.
   - Keeps `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` for zero console window, with optional `--debug-log` rolling file logging.
5. **Autostart and Native WinHTTP Updater (`crates/limzshell-core/src/os/autostart.rs`, `crates/limzshell-core/src/services/updater.rs`, `SettingsHost`):**
   - Zero-UAC `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` autostart with quoted executable path, verbatim `\\?\` stripping, legacy v1.7.x scheduled task cleanup, and `sync_autostart_path_if_enabled()` auto-repair on launch.
   - Pure WinHTTP GitHub Releases updater enforcing HTTPS and a strict host allowlist (`api.github.com`, `github.com`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com`), pure-Rust FIPS 180-4 SHA-256 verification against `SHA256SUMS.txt`, `%TEMP%\LimzShell-Update` staging, non-intrusive Top Pill toast notification, and clean shutdown before installer handoff.
6. **Packaging and CI/CD (`windows/installer/limzshell-v2.nsi`, `scripts/build-v2-release.ps1`, `.github/workflows/release-v2.yml`):**
   - Per-user MUI2 NSIS installer (`$LOCALAPPDATA\LimzShell`, zero UAC, pre-install process stop, Start Menu and optional Desktop shortcuts, `HKCU` Uninstall entry, taskbar-safe uninstaller).
   - Local `scripts/build-v2-release.ps1` produces `dist-v2/LimzShell_2.0.0_x64_portable.zip`, compiles `dist-v2/LimzShell_2.0.0_x64-setup.exe` when `makensis` is installed, and writes `dist-v2/SHA256SUMS.txt`.

## Verification gate matrix

All gates ran after `. .\use-env.ps1` following the final code edit:

| Gate | Command | Result |
| :--- | :--- | :--- |
| 1. IPC contract parity | `npm run check:ipc` | Pass (1/1 passed, zero diff on `src/types/ipc.generated.ts`) |
| 2. Crates format | `cargo fmt --manifest-path crates/Cargo.toml -- --check` | Pass (exit 0) |
| 3. Crates clippy | `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| 4. Crates unit tests | `cargo test --manifest-path crates/Cargo.toml` | Pass (118 core + 52 native + 3 watchdog = 173 passed) |
| 5. Crates release build | `cargo build --release --manifest-path crates/Cargo.toml` | Pass (exit 0) |
| 6. Legacy Tauri format | `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` | Pass (exit 0) |
| 7. Legacy Tauri clippy | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| 8. Legacy Tauri tests | `cargo test --manifest-path src-tauri/Cargo.toml` | Pass (76 lib + 7 watchdog = 83 passed, 1 ignored) |
| 9. Dependency isolation | `cargo tree -p limzshell-native` & `-p limzshell-watchdog` | Pass (0 matches for `tauri`, `wry`, `tao`, `webview2`, `reqwest`, `ts-rs`) |
| 10. Local packaging | `.\scripts\build-v2-release.ps1` | Pass (`LimzShell_2.0.0_x64_portable.zip` + `SHA256SUMS.txt`; `makensis` not installed locally) |

## Live Windows 11 benchmark and hard-kill recovery test

Executed directly against `crates/target/release/limzshell-native.exe` on Windows 11:

- `limzshell-native.exe` size: `3,526,144 bytes` (`3.36 MB`)
- `limzshell-watchdog.exe` size: `161,792 bytes` (`158.00 KB`)
- `LimzShell_2.0.0_x64_portable.zip` size: `1,545,448 bytes` (`1.47 MB`)
- Watchdog auto-spawn: verified (`native=1`, `watchdog=1`)
- Single-instance guard: second launch exited immediately (`nativeCount=1`, `watchdogCount=1`)
- Idle Private Working Set:
  - `limzshell-native.exe`: `30.18 MB`
  - `limzshell-watchdog.exe`: `0.67 MB`
  - Combined: `30.85 MB` (target `28-33 MB`, budget `< 38 MB`)
- Settled Idle CPU (2s sample window):
  - `limzshell-native.exe`: `0.0156s`
  - `limzshell-watchdog.exe`: `0.0000s` (kernel `WaitForSingleObject`)
- Hard-kill recovery (`Stop-Process -Id <native_pid> -Force`):
  - `Shell_TrayWnd` restored visible and `limzshell-watchdog.exe` exited cleanly in `134 ms` (threshold `<= 2000 ms`)

## Pre-tag `v2.0.0` manual checklist

- [ ] Launch `crates/target/release/limzshell-native.exe` from Explorer and confirm zero console window and crisp taskbar/tray icon.
- [ ] Left-click the System Tray icon to toggle Settings; right-click to test `Open Settings`, `Toggle Bar Position (Top / Bottom)`, `Check for Updates`, and `Restore Taskbar & Quit`.
- [ ] Toggle `Start with Windows` on in `Settings -> Behavior & Shell`, verify `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\LimzShell` is written with quotes, then toggle it off and verify removal.
- [ ] Click `Check for Updates` in `Settings -> Behavior & Shell` and confirm GitHub Releases connectivity and status rendering across all 5 themes (including `DaylightGlass`).
- [ ] Verify `dist-v2/LimzShell_2.0.0_x64_portable.zip` extracts and runs cleanly from a separate directory.
- [ ] After committing and pushing, push tag `v2.0.0` (or trigger `Release v2 Native` via `workflow_dispatch`) to verify `windows-latest` compiles `LimzShell_2.0.0_x64-setup.exe` with `makensis` and publishes all 3 release assets.
