<div align="center">
  <img src="src-tauri/icons/icon.png" alt="LimzShell Logo" width="128" height="128" />

  <h1>LimzShell</h1>

  <p>
    <strong>A lightweight, Stealth Matte Obsidian custom desktop shell for Windows 11</strong><br />
Featuring a morphing Top Pill and a seamless 3-island Bottom Dock with native Win &amp; Alt+Tab integration.
  </p>

  <p>
    <img src="https://img.shields.io/badge/Platform-Windows%2011%20(x64)-0078D6?style=for-the-badge&logo=windows11&logoColor=white" alt="Windows 11" />
    <img src="https://img.shields.io/badge/Tauri-v2-FFC131?style=for-the-badge&logo=tauri&logoColor=black" alt="Tauri v2" />
    <img src="https://img.shields.io/badge/Rust-Win32%20%2F%20WinRT-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust" />
    <img src="https://img.shields.io/badge/React-19-61DAFB?style=for-the-badge&logo=react&logoColor=black" alt="React 19" />
    <img src="https://img.shields.io/badge/Release-v1.2.3-10B981?style=for-the-badge" alt="Version 1.2.3" />
    <a href="https://github.com/Adiyaus/LimzShell/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/Adiyaus/LimzShell/ci.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=CI" alt="CI Status" /></a>
  </p>

  <p>
    <a href="#features">Features</a> •
    <a href="#installation">Installation</a> •
    <a href="#keyboard-shortcuts">Shortcuts</a> •
    <a href="#privacy--network-transparency">Privacy</a> •
    <a href="#architecture">Architecture</a> •
    <a href="#development">Development</a>
  </p>
</div>

---

## Preview

<table>
  <tr>
    <td align="center" width="50%">
      <img src="docs/screenshots/top-pill-idle.png" alt="LimzShell Top Pill — Idle State" />
      <br />
      <strong>Top Pill — Idle State</strong>
      <br />
      <sub>Live clock, active media equalizer, and instant AC/battery status in a compact Stealth Matte Obsidian capsule.</sub>
    </td>
    <td align="center" width="50%">
      <img src="docs/screenshots/top-pill-media.png" alt="LimzShell Top Pill — Expanded Hub" />
      <br />
      <strong>Top Pill — Expanded 5-Tab Hub</strong>
      <br />
      <sub>Zero-resize spring morphing into Media controls, Pomodoro timer, File/Clipboard Stash, Battery details, and Notification Center.</sub>
    </td>
  </tr>
  <tr>
    <td align="center" colspan="2">
      <br />
      <img src="docs/screenshots/bottom-dock.png" alt="LimzShell Bottom Dock — 3-Island Layout" width="100%" />
      <br />
      <strong>Bottom Dock — 3-Island Floating Layout</strong>
      <br />
      <sub><strong>Left:</strong> Real-time CPU, RAM & Weather telemetry &nbsp;•&nbsp; <strong>Center:</strong> Pinned/running apps, Win Search & Alt+Tab Switcher &nbsp;•&nbsp; <strong>Right:</strong> Control Center, Audio Mixer & Settings.</sub>
    </td>
  </tr>
</table>

## Overview

**LimzShell** replaces the native Windows 11 taskbar with a cohesive, ultra-responsive desktop shell built on **Tauri v2**, **Rust (Win32/WinRT)**, **React 19**, and **Framer Motion**. Instead of spawning heavy floating pop-ups or multiple background overlays, LimzShell runs strictly on **two GPU-accelerated WebView2 windows** whose Stealth Matte Obsidian surfaces organically expand and morph in place.

---

## Features

### Morphing Top Pill
- **Clock & Date** with clean `tabular-nums` typography.
- **Idle Battery Icon & Percentage** in the compact pill with instant AC plug/unplug detection.
- **Pomodoro Timer** with integrated idle/focus modes, completion chime, and an expanded alert card.
- **Unified Notification Hub** featuring morphing incoming notification banners, DND mode, and safe native Windows toast suppression.
- **Volume & Brightness Keyboard HUD** that automatically morphs when audio or brightness keys are pressed.
- **WinRT SMTC Media Player** with live playback controls and track artwork.
- **File Stash & Clipboard History** unified into one drop-ready shelf.
- **Multi-Device Battery Monitor** & live morphing toast notifications.

### 3 Seamless Morphing Islands Bottom Dock
- **Left Island:** Real-time **System Monitor** (CPU/RAM + grouped running apps) seamlessly cross-morphing with **Open-Meteo Weather** (Auto WinRT/IP location or privacy-first Manual City mode + hourly forecast).
- **Center Island:** App Dock with spring hover animations, **custom drag-and-drop & context-menu reordering** for Pinned Apps, live window thumbnail previews, unified **Search Launcher** (`Win` solo tap) with **UWP/MSIX (`shell:AppsFolder`)** indexing and a **"View All" (A-Z)** all-apps view, plus unified **Alt+Tab Window Switcher** (`Alt+Tab` with type-to-filter) expanding directly out of the dock.
- **Right Island:** **Control Center** (Wi-Fi, Bluetooth, DND, Display Brightness, Master Volume & Per-App Sound Mixer) and **Shell & Taskbar Settings** including **Weather Location Mode** (`Auto` / `Manual` city) and a **Customization** tab (Top Pill & Bottom Dock size presets, Edge Indicator style, Cursor Edge Peek dwell delay, notification banner duration, Pomodoro chime volume, and spring animation presets).

### Native Windows 11 Integration & Crash Safety
- **Pure-Swallow Keyboard Hooks (`WH_KEYBOARD_LL`):** Intercepts solo `Win` tap (with reserved `0xFF` dummy mask) and `Alt+Tab` without Start Menu or native `"Task Switching"` leaks, tagging only LimzShell inputs via `dwExtraInfo` so third-party remappers keep working, self-healing leaked native switchers, and auto-rehooking after sleep/resume or session unlock while preserving `Win+E`, `Win+D`, `Win+Shift+S`, and `Win+L`.
- **Smart Fullscreen Total Hide & Multi-Monitor Isolation:** Evaluates only the primary monitor so fullscreen apps on secondary displays never hide primary overlays. Hides `top-pill` completely (zero edge indicator, zero `HWND_TOPMOST` loop, non-critical toasts suppressed) during `BorderlessOrVideo` and `ExclusiveGame`, while keeping `Alt+Tab` and `Win` responsive in borderless games.
- **Idle Auto-Hide & Flexible Dock Modes:** Supports Float, Reserve Work Area (`SPI_SETWORKAREA` reserving only the idle bar height), Auto-Hide on Maximize, plus independent **Idle Auto-Hide** toggles for Top Pill and Bottom Dock (hover-to-reveal, releasing bottom `Reserve Space` -> `0` when enabled).
- **Dual-Layer Taskbar Failsafe:** Combines Rust panic unwinding (`std::panic::set_hook`) with a detached bundled **`limzshell-watchdog.exe`** that restores the native Windows taskbar automatically if the shell exits unexpectedly.
- **Daily-Driver Ready:** Single-instance Win32 Named Mutex guard and optional **Launch at Windows Startup** via per-user non-admin Task Scheduler (`LimzShellAutoStart`, `LeastPrivilege`, `PT0S` zero delay) with automatic legacy `HKCU\Run` migration and fallback.

---

## Installation

### Requirements
- **OS:** Windows 11 (64-bit / x64)
- **Runtime:** Microsoft Edge WebView2 Runtime *(pre-installed on Windows 11)*

### Download Installer
1. Head to the [Releases](https://github.com/Adiyaus/LimzShell/releases/latest) page.
2. Download **`LimzShell_1.2.3_x64-setup.exe`**.
3. Run the installer and launch **LimzShell** from the Start Menu.
4. *(Optional)* Open **Right Island -> Shell & Taskbar Settings** and enable **Launch at Windows Startup**.

> **SmartScreen Note:** Because this indie build is not code-signed with an EV certificate, Windows SmartScreen may prompt *"Windows protected your PC"* on first run. Click **More info -> Run anyway** to proceed.

---

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Win` *(solo tap)* | Toggle Unified Search Launcher inside Center Dock |
| `Alt + Tab` / `Alt + Shift + Tab` | Open & cycle Unified Window Switcher inside Center Dock *(type to filter)* |
| `Esc` | Collapse active Search, Switcher, or expanded Dock island |
| `Ctrl + Alt + Shift + R` | **Emergency Restore** - immediately restores the native Windows taskbar and quits LimzShell |

---

## Privacy & Network Transparency

- **100% Local Core Shell (Zero Analytics / Zero Telemetry):** Taskbar replacement, app indexing, Search Launcher, Alt+Tab Window Switcher, File Stash, Clipboard History, Notification Hub, and CPU/RAM telemetry run entirely locally on your PC with no user accounts, analytics, or tracking telemetry.
- **Optional Weather API Connections:** When the Weather widget is enabled, LimzShell fetches weather forecasts from `Open-Meteo` (`api.open-meteo.com`).
  - **Auto Location Mode (default):** Uses Windows native WinRT `Geolocator` paired with reverse geocoding (`api.bigdatacloud.net` / `nominatim.openstreetmap.org`) or IP geolocation fallback (`ipwho.is` / `get.geojs.io`) when WinRT location is unavailable.
  - **Manual City Mode:** Open **Right Island -> Shell Settings -> General -> Weather Location** (or click the city name in the Weather panel) to switch to **Manual** mode and enter a city name. Manual mode queries only `geocoding-api.open-meteo.com` and `api.open-meteo.com`, and **never** calls automatic location detection or reverse geocoding endpoints. You can also toggle the Weather widget off completely from the Weather panel.

---

## Architecture

LimzShell is engineered for low idle overhead and smooth GPU-accelerated animations:

- **Strict 2-Window Runtime:** Only `top-pill` (`476x276`) and `bottom-dock` (`1380x560`) exist as native WebView2 windows. Search and Switcher live directly inside `bottom-dock`'s Center Island.
- **Zero-Resize Morphing & Precision Click-Through:** Native HWND dimensions stay fixed while Framer Motion animates numeric-to-numeric spring dimensions. Dedicated Win32 hit-tester threads dynamically toggle `WS_EX_TRANSPARENT` around active DOM rects so transparent areas remain 100% click-through.
- **3-Layer Win32 Frameless Subclassing:** Forces `WS_POPUP`, disables DWM non-client borders, and intercepts `WM_NCCALCSIZE` / `WM_NCPAINT` / `WM_STYLECHANGING` to eliminate ghost title bars.
- **Raw Input Conflict Prevention:** Configures Tauri v2 with `.device_event_filter(tauri::DeviceEventFilter::Always)` so `WH_KEYBOARD_LL` continues receiving events even when LimzShell windows hold focus.

For detailed invariants and guardrails before contributing or building `v1.2+`, read [`AGENTS.md`](./AGENTS.md).

---

## Tech Stack

| Layer | Technologies |
| :--- | :--- |
| **Desktop Core** | Tauri v2, Rust, `windows-rs` (Win32 & WinRT APIs) |
| **Frontend UI** | React 19, TypeScript, Tailwind CSS v4 |
| **Motion & State** | Framer Motion, Zustand, Dimensional Duotone SVG Icons |
| **Bundling** | Vite 6, Cargo Release Profile (`opt-level = "s"`, thin LTO, `panic = "unwind"`), NSIS |

---

## Development

### Prerequisites
- **Node.js `>= 22.0.0`** & **npm `>= 10.0.0`** (required for `node --experimental-strip-types`, Vite 6, and Tauri v2)
- **Rust `stable`** (`x86_64-pc-windows-msvc`, automatically selected via [`rust-toolchain.toml`](./rust-toolchain.toml) with `rustfmt` and `clippy`)
- **Visual Studio C++ Build Tools** with **Windows 10/11 SDK** and **Microsoft Edge WebView2 Runtime**

### Local Setup & Run

> Make sure any installed production instance of `LimzShell` is closed first (`Ctrl + Alt + Shift + R` or via Dock Settings -> Quit).

```powershell
# Optional: activate a bundled portable toolchain if present in .toolchain\
. .\use-env.ps1

# Install frontend dependencies
npm install

# Run in development mode (auto-builds limzshell-watchdog + Vite dev server)
npm run tauri dev
```

### Verification & Production Build

```powershell
# TypeScript & Vite bundle check
npx tsc --noEmit
npm run build

# Frontend & Rust checks
node --experimental-strip-types --test src/windows/top-pill/*.test.ts src/windows/bottom-dock/*.test.ts
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets
cargo test --manifest-path src-tauri/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml --bins

# Build production NSIS installer (bundles release watchdog automatically)
npm run tauri build
```

The final installer will be generated at:
`src-tauri/target/release/bundle/nsis/LimzShell_<version>_x64-setup.exe`

---

## License

This project is licensed under the MIT License - see the [`LICENSE`](./LICENSE) file for details.
