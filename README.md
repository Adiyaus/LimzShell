<div align="center">

<img src="[https://raw.githubusercontent.com/Adiyaus/LimzShell/main/LimzShell-Icon.png](https://raw.githubusercontent.com/Adiyaus/LimzShell/main/LimzShell-Icon.png)" alt="LimzShell Icon" width="84" />

# LimzShell

**A native Stealth Matte Obsidian desktop shell replacement for Windows 11.**  
Built in pure Rust with Win32, WinRT, Direct2D, DirectComposition, and Taffy — zero WebView2, zero Electron.

[![Latest Release](https://img.shields.io/github/v/release/Adiyaus/LimzShell?style=flat-square&color=10b981&label=Release)](https://github.com/Adiyaus/LimzShell/releases/latest)
[![CI Status](https://github.com/Adiyaus/LimzShell/actions/workflows/ci.yml/badge.svg)](https://github.com/Adiyaus/LimzShell/actions/workflows/ci.yml)
[![MIT License](https://img.shields.io/badge/License-MIT-6366f1?style=flat-square)](LICENSE)
![Windows 11 x64](https://img.shields.io/badge/Platform-Windows%2011%20x64-0ea5e9?style=flat-square)
![Pure Rust](https://img.shields.io/badge/Stack-Pure%20Rust-f97316?style=flat-square)

[Preview](#preview) &bull; [What's New in v2.1.0](#whats-new-in-v210) &bull; [Features](#features) &bull; [Installation](#installation) &bull; [Shortcuts](#shortcuts) &bull; [Privacy & Security](#privacy--security) &bull; [Architecture](#architecture) &bull; [Development](#development)

</div>

---

## Preview

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/top-pill-idle.png" alt="LimzShell Top Pill Idle State" />
      <br />
      <strong>Top Pill: Idle State</strong>
      <br />
      <sub>Live clock, active media equalizer, circular battery ring, and privacy dots in a compact Stealth Matte Obsidian capsule.</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/top-pill-media.png" alt="LimzShell Top Pill Expanded 5-Tab Hub" />
      <br />
      <strong>Top Pill: Expanded 5-Tab Hub</strong>
      <br />
      <sub>120Hz spring-animated morphing into Media controls, Pomodoro timer, File/Clipboard Stash, Battery details, and Notification Center.</sub>
    </td>
  </tr>
  <tr>
    <td colspan="2">
      <br />
      <img src="docs/screenshots/bottom-dock.png" alt="LimzShell Modular Bar Layout" width="100%" />
      <br />
      <strong>Modular Floating Bar (Top or Bottom)</strong>
      <br />
      <sub><strong>Left:</strong> System Monitor &amp; Weather/Calendar &nbsp;&bull;&nbsp; <strong>Center:</strong> Pinned/running apps, WinSearch with Quick Calc &amp; Power Menu, and Alt+Tab Switcher &nbsp;&bull;&nbsp; <strong>Right:</strong> Control Center, Audio Mixer &amp; In-Place Settings.</sub>
    </td>
  </tr>
</table>

---

## Overview

LimzShell replaces the native Windows 11 taskbar with a cohesive, ultra-responsive native shell engineered in **pure Rust**. Five native Direct2D / DirectComposition windows share a **single Direct3D 11 GPU device** driven by a unified VBlank-synchronized (`DwmFlush`) 120Hz spring loop, delivering crisp vector visuals, instant cold-boot startup, and minimal footprint (`~3.57 MB` shell binary + `156 KB` zero-CPU failsafe watchdog).

---

## What's New in `v2.1.0`

- **Instant Cold-Boot & Hybrid Autostart:** Uses a per-user, non-admin Windows Scheduled Task (`LimzShellAutoStart` with `PT0S` logon delay) as primary startup to bypass `HKCU\Run` Explorer startup throttling, with automatic `HKCU\Run` fallback and anti double-launch cleanup. Includes `--register-autostart` / `--unregister-autostart` CLI flags shared with the NSIS installer.
- **Paint-First, Async-Hydrate Startup Pipeline:** Removes the legacy 1500ms logon sleep, moves WMI brightness, CoreAudio, microphone, WinRT notification access, and autostart path sync off the UI thread onto a dedicated MTA hydration worker, adds `elapsed_ms` profiling to `%LOCALAPPDATA%\LimzShell\startup.log`, and lazily allocates DXGI swapchains for hidden overlays (`WinSearch`, `Alt+Tab`, `Settings`) only on first open.
- **Full Multi-Monitor Support:** Choose **Primary Display** or any connected physical monitor live in **Settings -> Layout & Dock -> Target Monitor**. Deterministically enumerates displays (`EnumDisplayMonitors` + per-monitor DPI), atomically repositions all 5 native windows, updates live fullscreen targeting and multi-monitor `WorkAreaRegistry` reservations, and automatically recovers on display hot-plug/unplug (`WM_DISPLAYCHANGE`).
- **Lean Runtime & Pure Rust v2 Workspace:** Consolidates ad-hoc background threads into bounded coalescing MTA workers (`limzshell-audio-worker`, `limzshell-io-worker`), hardens COM STA/MTA hygiene, removes unused `tokio` and `ts-rs` dependencies, shrinks `limzshell-watchdog.exe` to **156.5 KB**, archives legacy Tauri v1 under tag `legacy-v1`, and modularizes 11 large source files into focused submodules.

---

## Features

### Top Pill Hub
- **Compact Idle Telemetry:** Tabular-width clock and date, animated media equalizer, circular battery progress ring, Keep-Awake Caffeine indicator, and passive Mic/Camera privacy dots.
- **5-Tab Content-Adaptive Surface:** Morphs smoothly into **Media Controls** (WinRT SMTC multi-session ranking, seek bar, ambient album-art tinting), **Pomodoro Timer** (with completion chime), **File Stash & Clipboard History**, **Multi-Device Battery Monitor**, and **Notification Alerts**.
- **Smart Dropzone (100% Local):** Drop files or folders onto the Top Pill to copy paths, create collision-safe `.zip` archives, or convert and downscale images (`PNG`/`JPG`, `Orig`/`1920`/`1280`/`800`) via native Windows Imaging Component (WIC) with instant **Reveal** and **Copy Path** actions.
- **Hardware HUD Suppression:** Displays native-free volume, brightness, and mic mute banners in the Top Pill while suppressing duplicates whenever you adjust sliders directly inside the Control Center.

### Modular 6-Slot Bar (Top or Bottom)
Switch cleanly between **Top** and **Bottom** bar positioning from Settings or the System Tray (`Ctrl + Alt + D`), with 120Hz sibling displacement as islands expand and resting hover tooltips across capsules.
- **System Monitor Island:** Live CPU/RAM telemetry, top-5 process sampling (active only while the panel is open), passive privacy dots, and a one-click **Task Manager** shortcut.
- **Weather & Calendar Island:** Compact temperature + short date readout expanding into local weather (Auto geolocation or privacy-first Manual city) and an interactive monthly calendar.
- **Center App Dock, WinSearch & Alt+Tab:**
  - Drag-and-drop pin reordering persisted in `dock-pinned-apps.json`, live running window indicators, hover previews, and right-click context menus.
  - **WinSearch (`Win`):** Click-or-hotkey launcher featuring **Frequently Used** apps, fuzzy search, an inline **Quick Calculator**, **A-Z Jump Rail**, and a semantic **Power Menu** (`Lock`, `Sleep`, `Restart`, `Shutdown`).
  - **Unified `Alt + Tab` Switcher:** Spring-animated horizontal card deck with 16:10 live window previews and direct window closing via middle-click, hover `x`, or `Delete`.
- **Control Center Island:** Wi-Fi and Bluetooth radio toggles with inline lists, WMI + DDC/CI brightness slider, active WASAPI audio output quick-switcher, per-app Audio Mixer, global microphone mute, and Keep-Awake Caffeine (`30m`, `1h`, `2h`, `Indefinite`).
- **In-Place Settings:** Expands directly from the Settings capsule with a live 6-capsule mini-bar preview, **Target Monitor** selector, 5 surface themes (**Obsidian**, **Liquid Glass**, **Daylight Glass**, **Cyber HUD**, **Warm Studio**), accent presets, shape/border profiles, keyboard cheatsheet, two-step **Reset** / **Quit**, and built-in SHA-256 verified **GitHub Auto-Updater**.

### Auto-Hide, Fullscreen & Failsafe Reliability
- **Unified Idle Auto-Hide:** Synchronizes hiding across all bar capsules when idle, releases reserved monitor work area, and reveals via a subtle edge indicator strip.
- **Per-Monitor Fullscreen Auto-Hide:** Completely hides the shell (with zero edge indicator) during exclusive or borderless fullscreen apps strictly on the active target monitor, while keeping overlays crisp when triggered over fullscreen video.
- **Detached Watchdog & Panic Hook:** `limzshell-watchdog.exe` waits on the parent process handle at `0.00%` CPU (`WaitForSingleObject(..., INFINITE)`) and automatically restores the Windows taskbar, cloaked flyouts, and all modified monitor work areas if the shell ever terminates unexpectedly.

---

## Installation

### Installer (Recommended, Zero UAC)
1. Download **`LimzShell_2.1.0_x64-setup.exe`** from the [**Latest Release**](https://github.com/Adiyaus/LimzShell/releases/latest).
2. Run the per-user NSIS installer (installs into `%LOCALAPPDATA%\LimzShell` without Administrator privileges).
   *(If Windows SmartScreen appears on unsigned community builds, click **More info -> Run anyway**.)*
3. Upgrading from an earlier version automatically closes running instances, replaces binaries, and refreshes the instant Windows logon startup task.

### Portable ZIP
1. Download and extract **`LimzShell_2.1.0_x64_portable.zip`** (keep `limzshell-native.exe` and `limzshell-watchdog.exe` in the same folder).
2. Verify checksums against `SHA256SUMS.txt` if desired, then run `limzshell-native.exe`.

### Failsafe Recovery
Press **`Ctrl + Alt + Q`** or use **System Tray -> Restore Taskbar & Quit** at any time to immediately restore the native Windows 11 taskbar, monitor work areas, and exit cleanly.

---

## Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Win` *(solo tap)* | Toggle WinSearch launcher, Quick Calculator & Power Menu |
| `Win + <Key>` | Preserves native Windows combos (`Win+D`, `Win+E`, `Win+L`, `Win+Shift+S`, `Win+Tab`, etc.) |
| `Alt + Tab` / `Alt + Shift + Tab` | Open and cycle LimzShell horizontal Window Switcher (`Esc` cancels, `Delete` closes selected window) |
| `Ctrl + Alt + P` | Toggle Top Pill panel |
| `Ctrl + Alt + T` | Cycle all 5 surface themes |
| `Ctrl + Alt + D` | Toggle bar position (`Top` / `Bottom`) |
| `Ctrl + Alt + S` | Toggle WinSearch launcher (fallback) |
| `Ctrl + Alt + ,` | Toggle embedded Settings |
| `Ctrl + Alt + Q` | **Clean Exit / Failsafe** -> restore Windows taskbar & quit |

---

## Privacy & Security

- **Non-Admin Least Privilege:** Runs strictly as a standard user (`asInvoker` / `LeastPrivilege`) so launched apps never inherit Administrator rights and desktop drag-and-drop works normally across Windows UIPI boundaries.
- **SHA-256 Verified Updater:** Checks GitHub Releases over WinHTTP HTTPS with a strict GitHub host allowlist and verifies downloaded installers against `SHA256SUMS.txt` before execution.
- **Execution Allowlist:** App launches and stash opens validate targets strictly against indexed apps, pinned entries, and user-stashed paths in Rust.
- **Manual Weather Mode:** Switch **Weather Location** to **Manual** to disable automatic geolocation requests.
- **Local-Only Diagnostics & Clipboard Privacy:** Optional `--debug-log` rolling `tracing` logs stay strictly on disk under `%LOCALAPPDATA%\LimzShell\logs` (plus bounded cold-boot timings in `startup.log`). The `WM_CLIPBOARDUPDATE` listener skips password manager formats marked `ExcludeClipboardContentFromMonitorProcessing` or `CanIncludeInClipboardHistory = 0`.

---

## Architecture

LimzShell v2 is organized as a 3-crate pure Rust workspace under `crates/`:

| Crate / Layer | Responsibility |
| :--- | :--- |
| `crates/limzshell-core` | Shared Win32/WinRT services (SMTC media, WASAPI audio, Wi-Fi/BT connectivity, notifications, battery, weather, app indexer, stash/dropzone, SHA-256 updater) and OS primitives (hybrid `PT0S` autostart, multi-monitor `WorkAreaRegistry`, fullscreen detection, flyout cloaking, lock-free `WH_KEYBOARD_LL`). |
| `crates/limzshell-native` | Native Win32/Direct2D/DirectComposition shell hosting 5 windows (`TopPillHost`, `BottomDockHost`, `WinSearchHost`, `AltTabSwitcherHost`, `SettingsHost`) on one `SharedGraphicsDevice`, Taffy layout engine, 52 custom vector Lucide icons, lazy overlay GPU surfaces, and bounded coalescing MTA workers (`CoreBridge`). |
| `crates/limzshell-watchdog` | Standalone minimal Win32 failsafe process (`~156 KB`, zero `limzshell-core` dependency) that restores hidden taskbars, cloaked flyouts, and multi-monitor work areas on unexpected exit. |

> **Looking for the legacy Tauri v1.7.x codebase?** It is preserved intact on git tag [`legacy-v1`](https://github.com/Adiyaus/LimzShell/tree/legacy-v1).

---

## Development

### Prerequisites
- **Windows 11 (x64)**
- **Rust toolchain** (pinned via `rust-toolchain.toml`) + Visual Studio Build Tools (C++ / Windows SDK)
- *(Optional)* **NSIS** (`makensis`) for building local Windows installers

### Build & Run Locally
```powershell
# Optional: activate project-local Rust toolchain if configured
. .\use-env.ps1

# Run in debug mode (or pass --debug-log for file tracing)
cargo run --manifest-path crates/Cargo.toml -p limzshell-native
```

### Verification & Release Packaging
```powershell
# Quality gates (enforced in GitHub Actions CI)
cargo fmt --manifest-path crates/Cargo.toml -- --check
cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path crates/Cargo.toml
cargo check --manifest-path crates/Cargo.toml --bins

# Build release binaries + Portable ZIP + NSIS Installer + SHA256SUMS.txt
.\scripts\build-v2-release.ps1
```

Release artifacts are generated in `dist-v2/`.

---

## License

Licensed under the [MIT License](LICENSE).
