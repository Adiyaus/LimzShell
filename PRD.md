# Product Requirements Document (PRD) - LimzShell

> **Status & Source of Truth:** LimzShell has shipped and evolved into **v1.2.3**. For architectural invariants, security guardrails, and build checks, see [`AGENTS.md`](./AGENTS.md) and [`DESIGN.md`](./DESIGN.md).

---

## 1. Product Overview

* **Nama Produk:** LimzShell
* **Platform Target:** Windows 11 (64-bit, x64)
* **Visi & Tujuan:** Membangun *desktop shell overlay* yang ringan, modular, dan modern dengan konsep *split layout* (**Top Floating Pill** + **Bottom Floating 3-Island Dock**) serta antarmuka **Search Launcher** (`Win`) dan **Window Switcher** (`Alt+Tab`) yang menyatu di dalam dock, menggantikan taskbar bawaan Windows 11 dengan estetika **Stealth Matte Obsidian**.
* **Prinsip Privasi & Desain:** Inti shell (taskbar replacement, search, switcher, notifications, file stash, clipboard history, CPU/RAM telemetry) berjalan **100% lokal** dengan **zero analytics/telemetry**, tanpa akun/lisensi, minim konsumsi sumber daya, serta aman terhadap jendela *fullscreen* maupun *anti-cheat*. Fitur opsional Weather terhubung ke API eksternal (`Open-Meteo`, serta layanan reverse geocoding/IP saat mode lokasi otomatis aktif) dan dapat dialihkan ke mode **Manual City** di Settings atau dinonaktifkan sepenuhnya.

---

## 2. Tech Stack & Strict 2-Window Architecture

### Tech Stack

* **Core Framework:** **Tauri v2** (Rust + WebView2, strict CSP & least-privilege `capabilities/default.json`)
* **Backend / OS Layer (Rust):**
  * `windows` (`windows-rs`): Akses Win32 API (Window enumeration, `ShowWindow`, `SetWinEventHook`, `WH_KEYBOARD_LL`, `SHQueryUserNotificationState`, `GetSystemPowerStatus`, `SetupAPI`/`CfgMgr32`, `PrintWindow` + WIC, Core Audio / WMI Brightness, OLE/Shell `SHDoDragDrop`) dan WinRT API (SMTC Media Controls, Bluetooth LE GATT, `UserNotificationListener`, `Geolocator`, `HttpClient`).
  * `sysinfo`: Monitoring CPU, RAM, uptime, dan agregasi proses ringan per aplikasi.
* **Frontend / UI Layer:** **React 19 + TypeScript + Vite** (2-window Rollup inputs, target `chrome105`)
* **Styling, Ikon & Animasi:** **Tailwind CSS v4** (`@tailwindcss/vite`), **Framer Motion** (calibrated numeric-only spring physics), dan **Dimensional Duotone SVG Icons** (`src/components/icons/ShellIcons.tsx`).
* **State Management:** **Zustand** (sinkronisasi state UI lokal & event Tauri lintas window).

### Arsitektur 2-Window Terpadu (`top-pill` & `bottom-dock`)

LimzShell hanya menjalankan **2 native borderless transparent WebView2 windows** dengan ukuran kanvas tetap (zero-resize morphing + multi-rect click-through `SetWindowLongPtrW` dan 3-layer Win32 frameless subclassing):

1. **`top-pill`** (`windows/top-pill.html` -> `src/windows/top-pill/TopPillApp.tsx`, kanvas tetap `476x276`)
   * Melayang di tengah atas layar (`alwaysOnTop`, `skipTaskbar`, transparan, tanpa dekorasi/shadow OS).
   * Menampilkan Jam & Tanggal, Media Player + Kontrol via WinRT SMTC, Pomodoro Timer + Web Audio completion chime, File Stash (drag-in & native Win32 OLE `SHDoDragDrop` drag-out) + Live Clipboard History, Multi-Device Battery Monitor (Laptop + Bluetooth), serta Unified Notification Hub (`NotificationsView.tsx`) dengan morphing banner & Hardware Volume/Brightness HUD.
2. **`bottom-dock`** (`windows/bottom-dock.html` -> `src/windows/bottom-dock/BottomDockApp.tsx`, kanvas tetap `1380x560`)
   * Hybrid Dock melayang di tengah bawah layar dalam 3 pulau sejajar:
     * **Left Island (`LeftIsland.tsx`):** System Monitor (CPU/RAM + pemakaian RAM/CPU per aplikasi) dan widget Weather opsional (`Open-Meteo` dengan mode lokasi `Auto` atau `Manual` city).
     * **Center Island (`CenterIsland.tsx`):** App Dock (Pinned Apps + Running Apps dengan custom drag-and-drop & context-menu reordering + hover window thumbnail previews), **Unified Search Launcher** (`Win` solo tap -> `CenterSearchPanel.tsx` dengan Start Menu + `shell:AppsFolder` UWP/MSIX indexing, inline calculator, quick commands, & `"View All"` A-Z), dan **Unified Alt+Tab Switcher** (`Alt+Tab` / `Alt+Shift+Tab` -> `CenterSwitcherPanel.tsx` dengan live window preview & type-to-filter).
     * **Right Island (`RightIsland.tsx`):** Control Center (`QuickControlsPill.tsx`: Wi-Fi, Bluetooth, DND, Display Brightness, Master Volume & Per-App Sound Mixer) dan Shell & Taskbar Settings (`General` + `Customization`).

*(Ditambah 1 binary watchdog terpisah **`limzshell-watchdog.exe`** yang memantau PID proses utama agar taskbar Windows dan work area selalu dipulihkan secara otomatis jika proses utama berhenti tidak normal).*

---

## 3. Functional Requirements Detail

### Module A: Top Floating Pill (`top-pill`)

* **Jam & Tanggal:** Format waktu dan tanggal yang dapat dikonfigurasi dengan tipografi `tabular-nums`.
* **Media Player & Controls (WinRT SMTC):** Mendeteksi media dari Spotify, browser (YouTube/web player), dan media player lokal dengan cover art, progress bar, serta kontrol Previous, Play/Pause, Next.
* **Pomodoro Timer:** Preset default (25m Focus / 5m Short Break / 15m Long Break), durasi kustom, serta Web Audio completion chime.
* **File Stash & Clipboard History:** Drag-in file/folder dari Explorer, native Win32 `SHDoDragDrop` drag-out, Copy/Open tervalidasi, dan riwayat clipboard (teks/gambar/file dengan pin & hapus).
* **Unified Notification Hub & Hardware HUD:** Morphing notification banner, DND, safe native Windows toast suppression, serta HUD Volume/Brightness saat tombol hardware ditekan.
* **Multi-Device Battery Monitor:** Baterai laptop (`GetSystemPowerStatus`) dan periferal Bluetooth (WinRT GATT `0x180F` & PnP properties).

### Module B: Bottom Floating 3-Island Dock (`bottom-dock`)

* **Left Island:** System Monitor CPU/RAM (termasuk agregasi aplikasi terbuka & shortcut Task Manager) dan widget Weather opsional (`Open-Meteo` dengan pilihan mode lokasi `Auto` / `Manual`).
* **Center Island:** Enumerasi jendela aktif via Win32 `EnumWindows` digabung *Pinned Apps* persisten, hover thumbnail preview (`PrintWindow` + WIC JPEG, cache max `16` entri / TTL `1800ms`), Unified Search (`Win` tunggal), dan Unified Alt+Tab Switcher (`Alt+Tab`).
* **Right Island:** Status & kontrol Wi-Fi, Bluetooth, DND, Volume & Per-App Audio Mixer, Brightness, serta Shell & Taskbar Settings (termasuk Weather Location mode, autostart `HKCU\...\Run`, dan Customization presets).

### Module C: Global Keyboard Hook (`WH_KEYBOARD_LL`) & Security

* **Pure-Swallow `Win` + Deferred Replay:** Menangkap `Win` tunggal -> membuka/menutup Search Panel di `CenterIsland` tanpa bocor ke Start Menu; `Win+L` memanggil `LockWorkStation()`, sementara `Win+<key>` lainnya diteruskan via `SendInput`.
* **Strict `Alt+Tab` Swallow + `FailsafePoller`:** Menangkap `Alt+Tab` / `Alt+Shift+Tab` -> membuka Switcher di `CenterIsland`, dengan `FailsafePoller` untuk mencegah stuck key di aplikasi elevated/UIPI.
* **Security Hardening (v1.2.3):** Strict CSP, least-privilege Tauri capabilities (`top-pill` & `bottom-dock` saja), validasi allowlist terpusat pada `launch_app` (Start Menu `.lnk`, `AppsFolder` AUMID, Windows Taskbar pins, validated `pinnedApps`, dan running desktop apps dengan `args: None`), serta validasi ketat state & canonical path pada `open_stash_item`.

### Module D: OS Integration, Taskbar Management & Failsafe

* **Native Taskbar Hiding:** Menyembunyikan `Shell_TrayWnd` dan `Shell_SecondaryTrayWnd` dengan `SetWinEventHook` watcher.
* **Work Area & Auto-Hide on Maximized:** Mendukung mode `Auto-Hide`, `Reserve Space` (`SPI_SETWORKAREA` menyisakan tinggi idle dock `64px` logical), dan `Always Float`.
* **Smart Fullscreen Auto-Hide:** Hanya memakai `QUNS_RUNNING_D3D_FULL_SCREEN` atau jendela borderless unzoomed full-monitor rect (`QUNS_BUSY` dan jendela `IsZoomed` / ber-`WS_CAPTION` / `WS_THICKFRAME` tidak dianggap fullscreen). Saat aktif, shell bersembunyi dan hook di-bypass.
* **Watchdog & Emergency Recovery:** `limzshell-watchdog.exe`, panic unwinding hook, single-instance Win32 Mutex `Local\LimzShell_SingleInstance_Mutex`, serta shortcut darurat `Ctrl + Alt + Shift + R`.

---

## 4. UI/UX & Design System (Stealth Matte Obsidian)

* **Surface Material:** Stealth Matte Obsidian (`#0D0E12 -> #07080B -> #040507`) dengan recessed wells (`#020304`), hairline perimeter border (`rgba(255, 255, 255, 0.075)`), specular top rim, dan **zero `backdrop-filter: blur(...)`** untuk menghindari artefak WebView2 di Windows 11.
* **Accent & Typography:** Cool Periwinkle (`#8B9DFF`) untuk active indicator bars, semantic accents (`#34D399`, `#FBBF24`, `#F87171`), font `Segoe UI Variable`, dan `tabular-nums`.
* **Motion Design:** Framer Motion numeric-only morph springs (`smooth`, `snappy`, `reduced`) + `layoutId` active indicators.
* **DPI Scaling:** Dukungan penuh multi-monitor dengan DPI berbeda melalui koordinat logical/physical Tauri v2.

---

## 5. Non-Functional Requirements (NFR)

* **Memory Footprint:** Target ringan saat *idle* dengan pembersihan state preview ketika `CenterIsland` kembali ke idle.
* **CPU Usage:** Target minimal saat *idle* (event-driven watchers, idle hit-test throttling, dan pause polling saat hidden).
* **Reliabilitas:** Zero insiden taskbar hilang permanen berkat `limzshell-watchdog.exe`, panic hook, dan *graceful cleanup* saat shutdown.

---

## 6. Release History Summary

| Rilis | Ringkasan Pencapaian |
| :--- | :--- |
| **v1.0.0** | Peluncuran arsitektur 2-window (`top-pill` + `bottom-dock`), `WH_KEYBOARD_LL` pure-swallow `Win`/`Alt+Tab`, File Stash + Clipboard History, Notification Hub, Sound Mixer, Taskbar sync, dan `limzshell-watchdog.exe`. |
| **v1.1.0** | UWP/MSIX (`shell:AppsFolder`) indexing, A-Z all-apps view, custom drag-and-drop dock pin ordering, Customization settings tab, dan HTML5 fullscreen Edge Peek. |
| **v1.2.2** | Stealth Matte Obsidian surface craft, ergonomic scale-up (~15%-20%), dimensional duotone SVG icons, dan calibrated spring transitions (`DESIGN.md`). |
| **v1.2.3** | Strict CSP, `launch_app` & `open_stash_item` allowlist enforcement, least-privilege capabilities, legacy command/UI cleanup, manual weather location mode, privacy transparency, dan MIT `LICENSE`. |
