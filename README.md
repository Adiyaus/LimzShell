# LimzShell v1.0.0

Modern Windows 11 (64-bit) desktop shell overlay dengan **Top Dynamic Island Pill** dan **3-Zone Seamless Morphing Bottom Dock**, terintegrasi dengan Unified Search Launcher, Window Switcher, dan penggantian taskbar Windows secara native.

> Spesifikasi lengkap tersedia di [PRD.md](./PRD.md).

## Fitur Utama v1.0

- **Top Dynamic Island Pill (`top-pill`):**
  - Jam & tanggal adaptif, Pomodoro Timer presisi dengan alarm chime, Media Player & controls (WinRT SMTC), File Stash (drag-in & native drag-out) + Clipboard History, serta Multi-Device Battery Monitor (Laptop + Bluetooth LE/Classic) dengan live toast morphing.
- **3 Seamless Morphing Islands Bottom Dock (`bottom-dock`):**
  - **Left Island:** System Monitor (CPU/RAM live + detail RAM per-aplikasi saat dibuka) & Weather Widget (WinRT Geolocator + Open-Meteo).
  - **Center Island:** Dock aplikasi pinned & berjalan dengan hover magnification, window thumbnail preview (`PrintWindow` + WIC JPEG cache), context menu, serta Unified **Search Launcher** (`Win`) dan **Window Switcher** (`Alt+Tab`).
  - **Right Island:** Control Center (Wi-Fi, Bluetooth, Display Brightness, Master Volume, Sound Output & App Volume Mixer), Notification Center (Windows + internal alerts + DND), serta **Shell & Taskbar Settings** (Hide Windows Taskbar, Custom Win/Alt+Tab Hooks, Maximized Behavior, Launch at Windows Startup via `HKCU`).
- **Reliabilitas & Keamanan OS:**
  - Single-instance Win32 mutex guard (`Local\LimzShell_SingleInstance_Mutex`), Smart Fullscreen Auto-Hide (bypass hooks untuk game/fullscreen), serta double-layer taskbar failsafe (`std::panic::set_hook` + `limzshell-watchdog.exe`).

## Pintasan Keyboard

| Pintasan | Aksi |
| :--- | :--- |
| `Win` (single tap) | Buka/tutup Unified Search Launcher (`Win+<key>` tetap diteruskan ke Windows) |
| `Alt + Tab` / `Alt + Shift + Tab` | Buka/navigasi Window Switcher dengan live preview & type-to-filter |
| `Ctrl + Alt + Shift + R` | Emergency restore Windows Taskbar kapan saja |

## Prasyarat

- **OS:** Windows 11 (64-bit, `x86_64-pc-windows-msvc`)
- **Node.js:** v20+ & npm
- **Rust Toolchain:** `rustup` + `cargo` + Visual Studio C++ Build Tools & Windows 11 SDK
- **WebView2 Runtime:** Bawaan Windows 11 (atau diunduh otomatis oleh installer NSIS)

## Menjalankan Mode Development

```powershell
# 1. Aktivasi toolchain lokal (jika menggunakan .toolchain/)
. .\use-env.ps1

# 2. Install dependencies frontend
npm install

# 3. Jalankan LimzShell (Vite + Tauri + limzshell-watchdog.exe debug)
npm run tauri dev
```

## Build Installer Production (NSIS)

```powershell
. .\use-env.ps1
npm run tauri build
```

Perintah di atas otomatis mengompilasi `limzshell-watchdog.exe` (`--release`), mem-build bundle Vite (`top-pill` & `bottom-dock`), dan menghasilkan installer Windows NSIS di:

```text
src-tauri/target/release/bundle/nsis/LimzShell_1.0.0_x64-setup.exe
```

## Verifikasi Kode & Unit Test

```powershell
. .\use-env.ps1
npx tsc --noEmit
npm run build
node --experimental-strip-types --test src/windows/top-pill/*.test.ts src/windows/bottom-dock/*.test.ts
cargo test --manifest-path src-tauri/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml --bins
cargo build --release --manifest-path src-tauri/Cargo.toml --bin limzshell-watchdog
```
