<div align="center">

<img src="https://raw.githubusercontent.com/Adiyaus/LimzShell/main/LimzShell-Icon.png" alt="LimzShell Icon" width="80" />

# LimzShell

**A native Stealth Matte Obsidian desktop shell replacement for Windows 11.**  
Built in pure Rust with Win32, WinRT, Direct2D, DirectComposition, and Taffy.

[![Latest Release](https://img.shields.io/github/v/release/Adiyaus/LimzShell?style=flat-square&color=10b981&label=Release)](https://github.com/Adiyaus/LimzShell/releases/latest)
[![CI Status](https://github.com/Adiyaus/LimzShell/actions/workflows/ci.yml/badge.svg)](https://github.com/Adiyaus/LimzShell/actions/workflows/ci.yml)
[![MIT License](https://img.shields.io/badge/License-MIT-6366f1?style=flat-square)](LICENSE)
![Windows 11 x64](https://img.shields.io/badge/Platform-Windows%2011%20x64-0ea5e9?style=flat-square)

[Preview](#preview) &bull; [Features](#features) &bull; [Installation](#installation) &bull; [Shortcuts](#shortcuts) &bull; [Privacy & Security](#privacy--security) &bull; [Architecture](#architecture) &bull; [Development](#development)

</div>


## Preview

<table>
  <tr>
    <td width="50%">
      <img src="docs/screenshots/top-pill-idle.png" alt="LimzShell Top Pill: Idle State" />
      <br />
      <strong>Top Pill: Idle State</strong>
      <br />
      <sub>Live clock, active media equalizer, and AC/battery status in a compact Stealth Matte Obsidian capsule.</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/top-pill-media.png" alt="LimzShell Top Pill: Expanded Hub" />
      <br />
      <strong>Top Pill: Expanded 5-Tab Hub</strong>
      <br />
      <sub>Spring-animated morphing into Media controls, Pomodoro timer, File/Clipboard Stash, Battery details, and Notification Center.</sub>
    </td>
  </tr>
  <tr>
    <td colspan="2">
      <br />
      <img src="docs/screenshots/bottom-dock.png" alt="LimzShell Bottom Dock: 3-Island Layout" width="100%" />
      <br />
      <strong>Bottom Dock: 3-Island Floating Layout</strong>
      <br />
      <sub><strong>Left:</strong> Real-time CPU, RAM &amp; Weather telemetry &nbsp;&bull;&nbsp; <strong>Center:</strong> Pinned/running apps, Win Search with Power Menu &amp; Alt+Tab Switcher &nbsp;&bull;&nbsp; <strong>Right:</strong> Control Center, Audio Mixer &amp; Settings.</sub>
    </td>
  </tr>
</table>

---

## Overview

LimzShell v2 Native replaces the Windows 11 taskbar with a pure Rust desktop shell rendered directly on the GPU via Direct2D and DirectComposition (zero WebView2, zero Node.js runtime). Five native frameless HWNDs share a single graphics device and a single `DwmFlush()` pacing loop, while hidden overlays allocate their GPU surfaces lazily on first open.

---

## Features

### Top Pill Hub
- **Compact Idle Telemetry:** Live clock, date, animated media equalizer, Keep-Awake Caffeine indicator, passive Mic/Camera privacy dots, and charging/battery status.
- **5-Tab Expandable Surface:** Morphs into **Media Controls** (with WinRT SMTC Seek Bar), **Pomodoro Timer**, **File Stash & Smart Dropzone / Clipboard History**, **Battery Telemetry**, and **Notification Alerts**.
- **Smart Dropzone (100% Local):** Drop files or folders onto Top Pill to copy paths, compress into a collision-safe `.zip` archive, or convert and downscale images (`PNG`/`JPG`, `Orig`/`1920`/`1280`/`800`) via native Windows Imaging Component (WIC) with **Reveal** and **Copy Path** actions.
- **Per-Monitor Fullscreen Auto-Hide:** Hides Top Pill during exclusive and borderless fullscreen games on the active target monitor without affecting overlays when fullscreen video plays on another display.

### 3-Island Bottom Dock & Overlays
- **Left Island (System & Weather):** Live CPU/RAM usage and local weather with automatic geolocation or manual city entry.
- **Center Island (App Dock & Hover Previews):** Pinned and running apps with live focus indicators and hover window previews.
- **WinSearch Launcher (`Win`):** Fast app launcher indexing Start Menu `.lnk`/`.url` entries, `shell:AppsFolder`, and Registry `App Paths`, paired with frequent-app ranking and an integrated **Lock**, **Sleep**, **Restart**, and **Shutdown** menu.
- **Custom `Alt+Tab` Window Switcher:** Visual window switcher backed by a lock-free `WH_KEYBOARD_LL` keyboard hook.
- **Right Island (Control Center & Settings):** Quick toggles, per-app WASAPI Audio Mixer, Wi-Fi/Bluetooth panels, Appearance & Layout customization, General settings, and Diagnostics export.

### Multi-Theme & Layout Customization
- **5 Surface Themes:** Switch live between **Obsidian** (default Stealth Matte), **Liquid Glass**, **Daylight Glass**, **Cyber HUD**, and **Warm Studio**, paired with **Indigo**, **Emerald**, **Amber**, **Rose**, or **Ice** accents.
- **Shape Profiles & Layout Modes:** Choose **Pill**, **Squircle**, or **Sharp** geometry, **Subtle** or **Crisp** borders, **Floating** or **Notch** Top Pill, and **Floating**, **Attached Island**, **Full-Width Bar**, or **Top Floating Split** dock layouts.
- **Multi-Monitor & Idle Auto-Hide:** Target any connected display with automatic primary fallback, per-monitor work-area reservation, and independent idle auto-hide controls.

### Native v2 Reliability & Startup
- **Paint-First Cold Boot:** Surfaces paint immediately while background services hydrate asynchronously on bounded coalescing workers.
- **Hybrid Instant Autostart:** Registers a per-user `LeastPrivilege` Windows Scheduled Task (`LimzShellAutoStart` with `PT0S` delay) to bypass `HKCU\Run` logon throttling, with automatic `HKCU\Run` fallback when Group Policy blocks Task Scheduler.
- **SHA-256 Verified Updater:** Checks GitHub Releases, verifies installer hashes against `SHA256SUMS.txt`, and restores the Windows Taskbar, work areas, and keyboard hooks before launching the installer.
- **Detached Watchdog & Panic Restore:** `limzshell-watchdog.exe` and the release `panic = "unwind"` hook ensure `Shell_TrayWnd`, `Shell_SecondaryTrayWnd`, and monitor work areas are restored if the shell ever exits unexpectedly.

---

## Installation

### Download Installer or Portable ZIP (Recommended)
1. Download **`LimzShell_2.0.5_x64-setup.exe`** (per-user NSIS installer, zero UAC) or **`LimzShell_2.0.5_x64_portable.zip`** from the [**Latest Release**](https://github.com/Adiyaus/LimzShell/releases/latest).
2. Run the installer (or extract both `limzshell-native.exe` and `limzshell-watchdog.exe` from the portable ZIP into the same folder). *(If Windows SmartScreen appears on unsigned community builds, click **More info -> Run anyway**.)*

### Failsafe Recovery
Press **`Ctrl + Alt + Shift + R`** at any time to immediately restore the native Windows 11 taskbar and shut down LimzShell cleanly. Use **`Ctrl + Alt + Q`** or **System Tray -> Restore Taskbar & Quit** for normal shutdown.

---

## Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Win` *(solo tap)* | Toggle WinSearch launcher & Power Menu |
| `Win + <Key>` | Preserves native Windows combos (`Win+D`, `Win+E`, `Win+L`, `Win+Shift+S`, `Win+Tab`, etc.) |
| `Alt + Tab` / `Alt + Shift + Tab` | Open and cycle LimzShell Window Switcher |
| `Ctrl + Alt + ,` | Open Shell Settings |
| `Esc` | Dismiss active Power menu -> close Search / active overlay |
| `Ctrl + Alt + Q` | Restore native Windows taskbar & quit cleanly |
| `Ctrl + Alt + Shift + R` | **Emergency Failsafe:** restore native Windows taskbar & exit immediately |

---

## Privacy & Security

- **Execution Allowlist:** App launches and stash opens validate targets against indexed apps, pinned entries, and user-stashed paths in `limzshell-core`, rejecting UNC/traversal paths and unsafe script extensions.
- **Manual Weather Mode:** Switch **Settings -> General -> Weather Location** to **Manual** to disable automatic geolocation and reverse-geocoding requests.
- **Non-Admin Least Privilege:** Runs strictly at standard user privilege (`LeastPrivilege`) so launched apps never inherit Administrator rights and desktop drag-and-drop works normally across Windows UIPI boundaries.
- **Local-Only Diagnostics & Clipboard Privacy:** Rolling `tracing` logs stay on your machine under `%LOCALAPPDATA%\LimzShell\logs`, redact `%USERPROFILE%`, and exclude clipboard contents. The `WM_CLIPBOARDUPDATE` watcher checks `ExcludeClipboardContentFromMonitorProcessing` and `CanIncludeInClipboardHistory == 0` so password manager copies stay out of clipboard history.
- **Passive Privacy Monitor:** Mic and camera activity dots read `HKCU\...\CapabilityAccessManager\ConsentStore` passively without opening physical camera devices.

---

## Architecture

| Layer | Design Choice |
| :--- | :--- |
| **Workspace** | Pure Rust workspace (`crates/Cargo.toml`): `limzshell-core`, `limzshell-native`, and `limzshell-watchdog`. |
| **Window Model** | 5 native Direct2D/DirectComposition HWNDs (`TopPillHost`, `BottomDockHost`, `WinSearchHost`, `AltTabSwitcherHost`, `SettingsHost`) sharing one `SharedGraphicsDevice` and single `DwmFlush()` loop, with lazy GPU surfaces for hidden overlays. |
| **OS Integration** | Win32/WinRT core (`crates/limzshell-core/src/os/`) with lock-free `WH_KEYBOARD_LL`, per-monitor fullscreen detection, work-area reservation, and `WM_CLIPBOARDUPDATE` listener. |
| **Packaging** | Per-user NSIS MUI2 installer (`windows/installer/limzshell-v2.nsi`) and portable ZIP with `SHA256SUMS.txt` generated by `scripts/build-v2-release.ps1` and `.github/workflows/release-v2.yml`. |
| **Diagnostics** | Non-blocking daily rolling `tracing` logs in `%LOCALAPPDATA%\LimzShell\logs`, exportable via **Settings -> General -> Copy Diagnostics**. |

---

## Development

### Prerequisites
- **Windows 11 (x64)**
- **Rust toolchain** (pinned via `rust-toolchain.toml`) + Visual Studio Build Tools (C++ / Windows SDK)
- **NSIS (`makensis`)** *(optional, required only when building the `.exe` installer locally)*

### Run Locally
```powershell
# Optional: load project-local Rust toolchain if configured
. .\use-env.ps1

# Run the native shell in debug mode
cargo run --manifest-path crates/Cargo.toml -p limzshell-native
```

### Verification & Production Build
```powershell
# Format, lint, test, and binary check
cargo fmt --manifest-path crates/Cargo.toml -- --check
cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path crates/Cargo.toml
cargo check --manifest-path crates/Cargo.toml --bins

# Build release binaries
cargo build --release --manifest-path crates/Cargo.toml -p limzshell-native -p limzshell-watchdog

# Package portable ZIP, NSIS installer (if makensis is installed), and SHA256SUMS.txt
.\scripts\build-v2-release.ps1
```

Release artifacts are written to `dist-v2\` (`LimzShell_<version>_x64-setup.exe`, `LimzShell_<version>_x64_portable.zip`, and `SHA256SUMS.txt`).

---

## License

Licensed under the [MIT License](LICENSE).
