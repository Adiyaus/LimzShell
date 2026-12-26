<div align="center">

<img src="https://raw.githubusercontent.com/Adiyaus/LimzShell/main/LimzShell-Icon.png" alt="LimzShell Icon" width="80" />

# LimzShell

**A fast, Stealth Matte Obsidian desktop shell replacement for Windows 11.**  
Built with Tauri v2, Rust (Win32 / WinRT), React 19, and Framer Motion.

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
      <img src="docs/screenshots/top-pill-idle.png" alt="LimzShell Top Pill — Idle State" />
      <br />
      <strong>Top Pill — Idle State</strong>
      <br />
      <sub>Live clock, active media equalizer, and instant AC/battery status in a compact Stealth Matte Obsidian capsule.</sub>
    </td>
    <td width="50%">
      <img src="docs/screenshots/top-pill-media.png" alt="LimzShell Top Pill — Expanded Hub" />
      <br />
      <strong>Top Pill — Expanded 5-Tab Hub</strong>
      <br />
      <sub>Zero-resize spring morphing into Media controls, Pomodoro timer, File/Clipboard Stash, Battery details, and Notification Center.</sub>
    </td>
  </tr>
  <tr>
    <td colspan="2">
      <br />
      <img src="docs/screenshots/bottom-dock.png" alt="LimzShell Bottom Dock — 3-Island Layout" width="100%" />
      <br />
      <strong>Bottom Dock — 3-Island Floating Layout</strong>
      <br />
      <sub><strong>Left:</strong> Real-time CPU, RAM &amp; Weather telemetry &nbsp;&bull;&nbsp; <strong>Center:</strong> Pinned/running apps, Win Search with Power Menu &amp; Alt+Tab Switcher &nbsp;&bull;&nbsp; <strong>Right:</strong> Control Center, Audio Mixer &amp; Settings.</sub>
    </td>
  </tr>
</table>

---

## Overview

LimzShell replaces the native Windows 11 taskbar with a cohesive, ultra-responsive desktop shell. Instead of spawning heavy floating pop-ups or dozens of background overlays, LimzShell runs strictly on **two GPU-accelerated WebView2 windows** whose **Stealth Matte Obsidian** surfaces organically expand and morph in place using synchronized numeric spring animations.

---

## Features

### Top Pill Hub
- **Compact Idle Telemetry:** Live clock, date, animated media equalizer, Keep-Awake Caffeine indicator, passive Mic/Camera privacy dots, and real-time charging/battery status.
- **5-Tab Expandable Surface:** Morphs cleanly into **Media Controls** (with interactive WinRT SMTC Seek Bar), **Pomodoro Timer**, **File Stash & Smart Dropzone / Clipboard History**, **Battery Telemetry**, and **Notification Alerts**.
- **Smart Dropzone (100% Local):** Drop files or folders onto Top Pill to copy paths in one click, compress into a collision-safe `.zip` archive, or convert and proportionally downscale images (`PNG`/`JPG`, `Orig`/`1920`/`1280`/`800`) via native Windows Imaging Component (WIC) with instant **Reveal** and **Copy Path** actions.
- **Per-Monitor Fullscreen & Game Auto-Hide:** Completely hides the Top Pill during exclusive and borderless fullscreen games on the active target monitor (with transition hysteresis), without affecting overlays when fullscreen video plays on another monitor.

### 3-Island Bottom Dock
- **Left Island (System & Weather):** Live CPU/RAM usage and local weather with support for automatic geolocation or privacy-first manual city entry.
- **Center Island (Launcher, Search & Switcher):**
  - Pinned and active running apps with live focus indicators.
  - **WinSearch & Power Menu:** Instant app launcher with an integrated **Lock**, **Sleep**, **Restart**, and **Shutdown** dropdown safely contained inside the Center Island bounds.
  - **Smart App Indexer:** Indexes Start Menu `.lnk` shortcuts, trusted Start Menu `.url` launchers (e.g., Steam games), `shell:AppsFolder`, and Registry `App Paths` with precision noise filtering and automatic background refresh.
  - **Custom `Alt+Tab` Window Switcher:** Fast visual switcher backed by hardened low-level keyboard hooks.
- **Right Island (Control Center & Settings):** Quick toggles, per-app Audio Mixer, Customization controls, General preferences, and one-click Diagnostics export.

### What's New in `v1.7.0`
- **Unified Top Floating Split Mode:** Optionally move all four capsules (System & Weather, embedded Top Pill, App Dock, and Quick Controls) into a single top row while keeping `top-pill` hidden (`SW_HIDE`) and suspended in memory.
- **Native WebView2 Memory Control:** Lowers WebView2 memory target level (`ICoreWebView2_19::SetMemoryUsageTargetLevel`) while resting, restores normal mode when panels open, and suspends hidden or suppressed renderers (`ICoreWebView2_3::TrySuspend` / `Resume`) before waking them ahead of reveal or edge-peek.
- **Leaner Startup & Render Efficiency:** Splits 11 non-idle panels with `React.lazy` plus hover/focus preloading (cutting eager `bottom-dock` JS by 41.9% and eliminating Vite's 500 kB chunk warning), uses Framer Motion `LazyMotion` (`m.*`) with `reducedMotion="user"`, and isolates Zustand subscriptions so media or Pomodoro ticks do not cascade across dock islands.
- **Unified Adaptive Hit-Tester & Event-Driven Clipboard:** Merges overlay click-through hit-testing into one adaptive thread (18ms active/near edges -> 45ms moving -> 100ms stationary -> 120ms hidden) and replaces 400ms clipboard polling with a Win32 `WM_CLIPBOARDUPDATE` listener that skips password manager entries marked `ExcludeClipboardContentFromMonitorProcessing` or `CanIncludeInClipboardHistory = 0`.
- **Modular Codebase & Automated Guardrails:** Breaks large frontend and Rust modules into domain-focused submodules, adds `@biomejs/biome` (`npm run lint`) to CI and Release checks, and enforces manifest/Git-tag version parity and `npm run check:ipc` before tagged builds.

### Highlights from `v1.6.0`
- **5 Multi-Material Surface Themes (Zero Blur, 60fps):** Switch live between **Obsidian** (default Stealth Matte), **Liquid Glass** (optical dark translucency with specular sheen and Fresnel rims), **Daylight** (true light porcelain with WCAG AA deep ink and accent overrides), **Cyber HUD** (accent-reactive neon trace + pure-CSS micro-grid), and **Warm Studio** (analog espresso matte) in **Settings -> Customization -> Surface Theme**.
- **Shape Profiles & Border Styles:** Customize outer and inner concentric geometry with **Pill**, **Squircle**, or **Sharp** shape profiles and **Subtle** or **Crisp** border weights across all 5 themes.
- **Top Pill Notch Mode:** Anchor the Top Pill flush to the top edge of the monitor (`y = 0`) with flat top corners, shape-synced bottom corners, and theme-matched concave SVG bezel wings that morph smoothly across idle, HUD, and expanded states with zero top dead-zone.
- **Bottom Dock Attached Island & Full-Width Bar:** Choose between **Floating** (classic 3-island dock), **Attached** (3 edge-flush islands with click-through gaps), or **Full Bar** (a unified edge-to-edge bottom bar with Left, Center, and Right clusters and cleanly anchored overlays above the bar).

### Highlights from `v1.5.1`
- **Media Player Pill Skip Sync Fix:** Immediately invalidates stale album art and timeline progress when skipping tracks, runs a coalesced generational WinRT SMTC re-sync (`300ms` / `900ms`) for late-arriving cover art and duration updates, and resets optimistic scrub state cleanly on track change.
- **WinSearch Frequently Used Apps & A-Z Jump Rail:** Tracks allowlist-validated app launches locally with atomic persistence and frecency ranking (`Frequently Used` section at the top of WinSearch), plus an interactive vertical `A`-`Z`/`#` Jump Rail in **View All** with active scroll-spy highlighting, click/drag scrubbing, and instant lazy icon loading.
- **Semantic Power Button Affordances:** Applies subtle, high-contrast semantic color cues across static Power actions (**Lock** Emerald, **Sleep** Blue, **Restart** Amber, **Shutdown** Red) that stay consistent across all Accent Color Presets.

### Highlights from `v1.5.0`
- **Top Pill Smart Dropzone:** Instant **Copy Path(s)**, **Zip Files** (anti zip-slip, collision-safe naming, 100-file / 250 MB safety limits), and contextual **Image Convert / Resize** (`PNG`/`JPG` + `Orig`/`1920`/`1280`/`800` via native WIC) with **Reveal in Explorer** and **Copy Path** feedback, running 100% locally in Rust `spawn_blocking`.
- **Hardened Audio Mixer, Global Mic Mute HUD & Privacy Dots:** Per-app WASAPI volume mixer with stable session deduplication, one-click global microphone mute synced across console/communications endpoints with Top Pill Hardware HUD feedback, and 100% passive Win32 registry-based Mic/Camera privacy indicator dots.
- **Interactive Media Seek Bar:** Scrub directly through active WinRT SMTC media playback with live elapsed/remaining timestamps and optimistic seek smoothing.
- **Curated Accent Color Presets:** Personalize active indicators, focus rings, and interactive highlights across both windows via **Settings -> Customization -> Accent Color** (`Indigo`, `Emerald`, `Amber`, `Rose`, `Ice`).
- **Keep-Awake Caffeine Toggle:** Prevent display/system sleep for `30m`, `1h`, `2h`, or `Indefinite` directly from the Control Center, backed by Win32 `SetThreadExecutionState` with clean automatic release on expiry or exit.
- **Type-Safe IPC Pipeline (`ts-rs`):** Deterministic Rust -> TypeScript IPC contract generation (`npm run generate:ipc`) enforced automatically by `npm run check:ipc` and CI.

### Ergonomics & Reliability (`v1.4.0`)
- **Multi-Monitor Target Selection:** Choose the active display for Top Pill, Bottom Dock, work-area reservation, and fullscreen detection directly in **Settings -> Customization -> Target Monitor**, with automatic Primary fallback and full work-area restoration when switching monitors.
- **In-App Auto-Updater (Signed GitHub Releases):** Check, download, verify (Minisign), and install updates directly from **Settings -> General -> Updates**. Runs 100% in Rust with strict CSP/capability isolation and restores Windows Taskbar, monitor work areas, and keyboard hooks before launching the NSIS installer.
- **Independent Idle Auto-Hide:** Toggle **Auto-Hide Top Pill** and **Auto-Hide Bottom Dock** separately in **Settings -> Customization**. While idle, surfaces stay hidden with full click-through and the dock automatically releases reserved work-area space; reveal instantly via edge hover, `Win` Search, or `Alt+Tab`.
- **Zero-Delay Startup:** Uses a per-user, non-admin Windows Scheduled Task (`LimzShellAutoStart` at logon with `PT0S` delay) to bypass Windows `HKCU\Run` startup throttling while keeping standard privilege safety and drag-and-drop compatibility intact.
- **Hardened Keyboard Hooks:** Lock-free `WH_KEYBOARD_LL` with `dwExtraInfo` self-replay tagging, hardware `LLKHF_ALTDOWN` state tracking, native *Task Switching* leak prevention, and automatic hook re-installation after sleep resume or session unlock.

---

## Installation

### Download Installer (Recommended)
1. Download **`LimzShell_1.7.0_x64-setup.exe`** from the [**Latest Release**](https://github.com/Adiyaus/LimzShell/releases/latest).
2. Run the NSIS installer. *(If Windows SmartScreen appears on unsigned community builds, click **More info -> Run anyway**.)*
3. **Upgrading from an earlier version:** Launch LimzShell once after installing so the startup task automatically migrates to the new production binary path.

### Failsafe Recovery
Press **`Ctrl + Alt + Shift + R`** at any time to immediately restore the native Windows 11 taskbar and shut down LimzShell cleanly. A background watchdog (`limzshell-watchdog.exe`) also ensures the native taskbar is restored automatically if the shell ever terminates unexpectedly.

---

## Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Win` *(solo tap)* | Toggle WinSearch launcher & Power Menu |
| `Win + <Key>` | Preserves native Windows combos (`Win+D`, `Win+E`, `Win+L`, `Win+Shift+S`, `Win+Tab`, etc.) |
| `Alt + Tab` / `Alt + Shift + Tab` | Open and cycle LimzShell Window Switcher |
| `Esc` | Dismiss active Power dropdown -> close Search / active overlay |
| `Ctrl + Alt + Shift + R` | **Emergency Failsafe** — restore native Windows taskbar & exit |

---

## Privacy & Security

- **Strict Content Security Policy (CSP):** Enforces tight WebView2 CSP rules while safely permitting local base64 app icons and inline spring styles.
- **Backend Execution Allowlist:** `launch_app` and `open_stash_item` validate targets strictly against indexed apps, pinned entries, and user-stashed paths in Rust.
- **Manual Weather Mode:** Toggle **Settings -> General -> Weather Location** to **Manual** to disable automatic geolocation and reverse-geocoding network requests.
- **Non-Admin Least Privilege:** Runs strictly at standard user privilege (`LeastPrivilege`) so launched apps never inherit Administrator rights and desktop drag-and-drop works normally across Windows UIPI boundaries.
- **Local-Only Diagnostics & Clipboard Privacy:** Rolling `tracing` logs stay strictly on your machine under `%LOCALAPPDATA%\LimzShell\logs` and exclude clipboard contents. The event-driven clipboard watcher also checks Windows privacy formats (`ExcludeClipboardContentFromMonitorProcessing` and `CanIncludeInClipboardHistory = 0`) so password manager copies stay out of clipboard history.

---

## Architecture

| Layer | Design Choice |
| :--- | :--- |
| **Window Model** | Strict 2-window layout: `top-pill` (`476x276`) & `bottom-dock` (`1380x560`) with zero `window.set_size()` calls to eliminate WebView2 jitter. |
| **Rendering** | Stealth Matte Obsidian surfaces with zero `backdrop-filter: blur(...)`, duotone icons, and numeric-to-numeric Framer Motion springs. |
| **OS Integration** | Rust Win32/WinRT backend (`src-tauri/src/os/`) with 3-layer frameless subclassing, direct `SetWindowLongPtrW` click-through hit-testing, and lock-free `WH_KEYBOARD_LL`. |
| **Frontend** | React 19 + TypeScript + Vite (`chrome105` target), modularized into focused hooks and island sub-components. |
| **Diagnostics** | Non-blocking `tracing` file logger + frontend IPC error ring-buffer, exportable via **Settings -> General -> Copy Diagnostics**. |

---

## Development

### Prerequisites
- **Windows 11 (x64)** with WebView2 Runtime
- **Node.js** (LTS) & npm
- **Rust toolchain** (automatically pinned via `rust-toolchain.toml`) + Visual Studio Build Tools (C++ / Windows SDK)

### Run Locally
```powershell
# Optional: load local portable toolchain environment if configured
. .\use-env.ps1

# Install frontend dependencies
npm install

# Start development shell (hot-reload frontend + Rust backend)
npm run tauri dev
```

### Verification & Production Build
```powershell
# Frontend checks
npm run check:ipc
npm run lint
npx tsc --noEmit
npm run build
npm test

# Rust checks
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml --bins

# Build production NSIS installer
npm run tauri build
```

The production installer is generated at `src-tauri\target\release\bundle\nsis\LimzShell_<version>_x64-setup.exe`.

---

## License

Licensed under the [MIT License](LICENSE).
