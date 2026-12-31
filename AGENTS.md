# LimzShell v2 Native - Architecture Invariants & Guardrails

Mandatory engineering guide for LimzShell v2 Native (`crates/`). Follow every invariant below unless an explicit architectural migration is approved.

---

## 1. Environment & Verification Commands

Run commands from the repository root (`.`) in Windows PowerShell after dot-sourcing the local toolchain activator:

```powershell
. .\use-env.ps1
```

`use-env.ps1` prepends `.toolchain/cargo/bin`, sets `RUSTUP_HOME` / `CARGO_HOME`, and configures `CARGO_HTTP_CAINFO`.

Standard verification and build commands:

```powershell
cargo fmt --manifest-path crates/Cargo.toml -- --check
cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path crates/Cargo.toml
cargo check --manifest-path crates/Cargo.toml --bins
cargo build --release --manifest-path crates/Cargo.toml -p limzshell-native -p limzshell-watchdog
```

Release packaging (portable ZIP, NSIS installer when `makensis` is available, and `SHA256SUMS.txt` under `dist-v2/`):

```powershell
.\scripts\build-v2-release.ps1
```

---

## 2. Workspace & Native Window Architecture

The repository is a pure Rust workspace (`crates/Cargo.toml`) with three crates and zero WebView2, Node.js, or Tauri dependencies:

1. **`crates/limzshell-core`**: Shared Win32/WinRT OS integration, domain models, event bus (`ShellEvent` / `ShellEventSink`), and background services.
2. **`crates/limzshell-native`**: Native Windows desktop shell rendered via Direct2D, DirectComposition, DirectWrite, and Taffy layout.
3. **`crates/limzshell-watchdog`**: Detached, zero-bloat failsafe daemon that restores the Windows Taskbar and monitor work areas if `limzshell-native.exe` exits unexpectedly.

### 5 Native Direct2D / DirectComposition HWNDs

`limzshell-native` owns five frameless Win32 windows sharing one `SharedGraphicsDevice` (`gpu.rs`) and driven by a single `DwmFlush()` pacing loop (`main.rs`):

1. **`TopPillHost`** (`window/`, `graphics/`, `layout/`, `state_machine.rs`): Clock/date, SMTC media controls, Pomodoro timer, File Stash + Dropzone + Clipboard history, multi-device Battery monitor, Notification hub, passive privacy dots, and Hardware HUD banners.
2. **`BottomDockHost`** (`dock_window/`, `dock_graphics/`, `dock_layout/`, `dock_state.rs`): 3-island dock (System Monitor + Open-Meteo Weather, App Dock + hover previews, Control Center + Audio Mixer + Wi-Fi/Bluetooth), supporting Floating, Attached Island, Full-Width Bar, and Top Floating Split layouts.
3. **`WinSearchHost`** (`win_search/`): Solo `Win` app launcher, frequent apps, system commands, and Power menu.
4. **`AltTabSwitcherHost`** (`alt_tab/`): `Alt+Tab` / `Alt+Shift+Tab` window switcher with live thumbnails.
5. **`SettingsHost`** (`settings_window/`): General and Customization settings UI (`Ctrl+Alt+,` or System Tray).

**GPU Surface Invariant:** `WinSearchHost`, `AltTabSwitcherHost`, and `SettingsHost` allocate their DirectComposition/Direct2D swapchain surfaces lazily on first reveal and keep idle GPU memory minimal when hidden.

### Directory & File Map

- **`crates/limzshell-core/src/`**
  - `lib.rs`, `events.rs`
  - `models/` -> `mod.rs`, `appearance.rs`, `controls.rs`, `dock.rs`, `media.rs`, `search.rs`, `stash.rs`, `system.rs`
  - `os/` -> `mod.rs`, `autostart.rs`, `autostart_task.rs`, `caffeine.rs`, `diagnostics.rs`, `fullscreen.rs`, `keyboard_hook.rs`, `privacy.rs`, `taskbar.rs`, `wic.rs`, `flyout_cloak/{mod.rs,matcher.rs,hook.rs}`
  - `services/` -> `mod.rs`, `apps.rs`, `battery.rs`, `customization.rs`, `dropzone.rs`, `hud.rs`, `icon_cache.rs`, `media/{mod.rs,types.rs,thumbnail.rs,watcher.rs,tests.rs}`, `notifications.rs`, `preview.rs`, `search.rs`, `stash.rs`, `stats.rs`, `switcher.rs`, `updater.rs`, `weather.rs`, `controls/{mod.rs,audio.rs,connectivity.rs,power.rs}`
- **`crates/limzshell-native/`**
  - `assets/icon.ico` (canonical v2 app & installer icon), `build.rs`, `limzshell-native.rc`, `limzshell-native.manifest`
  - `src/` -> `main.rs`, `gpu.rs`, `theme.rs`, `icons.rs`, `spring.rs`, `state_machine.rs`, `pomodoro.rs`, `drop_target.rs`, `dock_state.rs`, `tray.rs`, `single_instance.rs`, `watchdog.rs`
  - `src/bridge/` -> `mod.rs`, `sink.rs`, `workers.rs`, `audio.rs`, `network.rs`, `apps.rs`, `updater.rs`, `tests.rs`
  - `src/settings_window/` -> `mod.rs`, `types.rs`, `layout.rs`, `render.rs`, `render_controls.rs`, `host.rs`, `wnd_proc.rs`, `tests.rs`
  - `src/dock_layout/` -> `mod.rs`, `types.rs`, `metrics.rs`, `panels.rs`, `hit_test.rs`, `tests.rs`
  - `src/dock_graphics/` -> `mod.rs`, `primitives.rs`, `resting.rs`, `left_panels.rs`, `right_panels.rs`, `right_subview.rs`
  - `src/dock_window/` -> `mod.rs`, `monitor.rs`, `state.rs`, `sync.rs`, `host.rs`, `wnd_proc.rs`, `tests.rs`
  - `src/layout/` -> `mod.rs`, `types.rs`, `idle.rs`, `tabs.rs`, `banners.rs`, `tests.rs`
  - `src/graphics/` -> `mod.rs`, `primitives.rs`, `glyphs.rs`, `idle.rs`, `tabs.rs`, `tabs_lists.rs`, `banner.rs`, `tests.rs`
  - `src/window/` -> `mod.rs`, `region.rs`, `state.rs`, `sync.rs`, `host.rs`, `wnd_proc.rs`, `actions.rs`, `tests.rs`
  - `src/win_search/` -> `mod.rs`, `calc.rs`, `list.rs`, `state.rs`, `render.rs`, `host.rs`, `tests.rs`
  - `src/alt_tab/` -> `mod.rs`, `layout.rs`, `render.rs`, `host.rs`, `tests.rs`
- **`crates/limzshell-watchdog/src/`**
  - `main.rs`
- **Packaging, Scripts & CI/CD**
  - `windows/installer/limzshell-v2.nsi` (per-user NSIS MUI2 installer, zero UAC)
  - `scripts/build-v2-release.ps1` (local release packager + `SHA256SUMS.txt`)
  - `.github/workflows/ci.yml` (pure Rust CI) and `.github/workflows/release-v2.yml` (tagged `v2.*` release)
  - `rust-toolchain.toml` (pins `stable` with `rustfmt` and `clippy`)

---

## 3. Reliability, Security & OS Guardrails

### Code Safety & Panic Recovery
- **No Production Unwraps:** Keep `#![cfg_attr(not(test), deny(clippy::unwrap_used))]` enabled across all production crates (`limzshell-core`, `limzshell-native`, `limzshell-watchdog`).
- **Panic Unwinding & Taskbar Restore:** Keep `panic = "unwind"` in `[profile.release]` (`crates/Cargo.toml`) so the panic hook in `os/taskbar.rs` always runs on panic and restores `Shell_TrayWnd`, `Shell_SecondaryTrayWnd`, and `SPI_SETWORKAREA`.
- **Detached Watchdog & Failsafe Hotkeys:** Spawn `limzshell-watchdog.exe` detached (`CREATE_BREAKAWAY_FROM_JOB | CREATE_NO_WINDOW | DETACHED_PROCESS` with non-breakaway fallback). Preserve the Single-Instance Win32 Named Mutex (`single_instance.rs`), emergency restore hotkey (`Ctrl+Alt+Shift+R`), and clean exit (`Ctrl+Alt+Q` / Tray -> Restore Taskbar & Quit).

### Startup, Threading & COM Discipline
- **Hybrid Instant Autostart (`os/autostart.rs`, `os/autostart_task.rs`):** Primary startup uses a per-user `LeastPrivilege` Windows Scheduled Task (`LimzShellAutoStart`, `<Delay>PT0S</Delay>`) to bypass `HKCU\Run` logon throttling, falling back to `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` if Group Policy blocks Task Scheduler. Preserve CLI flags `--register-autostart` and `--unregister-autostart` used by `limzshell-v2.nsi`.
- **Paint-First Async Hydration:** Never run blocking WinRT, Registry, WMI, network, or disk I/O on the Win32 UI thread before the first frame paints. Dispatch background work onto bounded coalescing workers and post results back to the UI thread via `ShellEventSink` (`WM_APP_CORE_EVENT`).
- **COM Apartment Hygiene:** Match COM initialization (`COINIT_APARTMENTTHREADED` on UI/OLE threads vs. RAII `COINIT_MULTITHREADED` guards on audio/WIC/WinRT worker threads) and always uninitialize symmetrically.

### Input, Fullscreen & Surface Discipline
- **Lock-Free Keyboard Hook (`os/keyboard_hook.rs`):** `low_level_keyboard_proc` reads/writes only atomics and sends actions through a non-blocking channel. Tag LimzShell `SendInput` replays with `LIMZSHELL_INJECTED_EXTRA_INFO`, honor `LLKHF_ALTDOWN`, bypass hooks only in `ExclusiveGame` (`QUNS_RUNNING_D3D_FULL_SCREEN`), and recover hooks on sleep resume and session unlock.
- **Per-Monitor Fullscreen Detection (`os/fullscreen.rs`):** Evaluate only the active target monitor (`targetMonitorId`, primary fallback), driven live by `CoreBridge.active_target_monitor`. Never treat `QUNS_BUSY` or framed maximized windows as fullscreen.
- **Multi-Monitor Resolution & Hot-Plug (`dock_window/monitor.rs`, `main.rs`):** Enumerate physical monitors deterministically via `EnumDisplayMonitors` + `MONITORINFOEXW` + `GetDpiForMonitor(MDT_EFFECTIVE_DPI)` using stable IDs (`<device>@<left>,<top>:<width>x<height>`) with `TARGET_MONITOR_PRIMARY` fallback when an external display disconnects. On Settings target switch or `WM_DISPLAYCHANGE`, atomically reposition all 5 HWNDs with per-monitor DPI scaling (preserving lazy GPU surfaces when hidden), update `CoreBridge.active_target_monitor`, and switch work-area reservations via `WorkAreaRegistry`.
- **Work Area Reservation (`os/taskbar.rs`):** Reserve only the resting bar height (bottom or top in `TopFloatingSplit`), track original work areas per monitor, and restore all modified monitors on monitor switch, shutdown, panic, or watchdog trigger.
- **Visual Direction (`DESIGN.md` & `theme.rs`):** Preserve Stealth Matte Obsidian as default alongside the 5 surface themes (`obsidian`, `liquid-glass`, `daylight-glass`, `cyber-hud`, `warm-studio`), 3 shape profiles (`pill`, `squircle`, `sharp`), and `Segoe UI Variable` with tabular numerals.

### Privacy, Allowlist & Updater Security
- **Execution Allowlists (`services/apps.rs`, `services/stash.rs`, `services/dropzone.rs`):** Validate app launches against indexed/pinned allowlists, reject UNC/traversal paths, block direct shell execution of unsafe script/executable extensions from stash, and enforce Dropzone file count/byte caps with collision-safe `create_new(true)` writes.
- **Event-Driven Clipboard Privacy (`services/stash.rs`):** Use a hidden `HWND_MESSAGE` window with `AddClipboardFormatListener` (`WM_CLIPBOARDUPDATE`) and skip entries flagged with `ExcludeClipboardContentFromMonitorProcessing` or `CanIncludeInClipboardHistory == 0`.
- **Passive Privacy Monitor (`os/privacy.rs`):** Detect mic/camera usage solely via `HKCU\...\CapabilityAccessManager\ConsentStore`. Never open physical camera devices.
- **SHA-256 Verified GitHub Updater (`services/updater.rs`):** Verify downloaded installers against `SHA256SUMS.txt` from GitHub Releases and call full taskbar/work-area/hook shutdown and restore before launching the NSIS installer.
- **Local Diagnostics (`os/diagnostics.rs`):** Write daily rolling `tracing` logs to `%LOCALAPPDATA%\LimzShell\logs` (max 5 files), redact `%USERPROFILE%`, and exclude clipboard contents.

---

## 4. Release & Version Parity Checklist

Before tagging `v2.<minor>.<patch>` and running `.github/workflows/release-v2.yml`, keep the version string synchronized across every file below:

1. `crates/limzshell-core/Cargo.toml` (`[package].version`)
2. `crates/limzshell-native/Cargo.toml` (`[package].version`)
3. `crates/limzshell-watchdog/Cargo.toml` (`[package].version`)
4. `crates/limzshell-native/limzshell-native.rc` (`FILEVERSION`, `PRODUCTVERSION`, `FileVersion`, `ProductVersion`)
5. `crates/limzshell-native/limzshell-native.manifest` (`assemblyIdentity version`)
6. `windows/installer/limzshell-v2.nsi` (`!define APP_VERSION`)
7. `scripts/build-v2-release.ps1` (`$version`)
8. `docs/releases/v<ver>.md` (release notes picked up automatically by `release-v2.yml`)

Before testing a new build or running the installer, exit any running `limzshell-native.exe` and `limzshell-watchdog.exe` instances via Tray -> Restore Taskbar & Quit or `Ctrl+Alt+Q`.
