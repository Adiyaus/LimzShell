# Product Requirements Document (PRD) — LimzShell

## 1. Product Overview

* **Nama Produk:** LimzShell
* **Platform Target:** Windows 11 (64-bit, Intel/AMD/ARM)
* **Visi & Tujuan:** Membangun *desktop shell overlay* yang ringan, modular, dan modern dengan konsep *split layout* (**Top Floating Pill** + **Bottom Floating Hybrid Dock**) serta antarmuka **Search Launcher** (`Win`) dan **Window Switcher** (`Alt+Tab`) yang dipoles, menggantikan taskbar bawaan Windows 11 dengan estetika **Glassmorphism Dark**.
* **Prinsip Desain:** 100% lokal, *zero telemetry*, tanpa akun/lisensi, minim konsumsi sumber daya, serta aman terhadap jendela *fullscreen* maupun *anti-cheat*.

---

## 2. Tech Stack & Architecture

### Tech Stack

* **Core Framework:** **Tauri v2** (Rust + WebView2)
* **Backend / OS Layer (Rust):**
  * `windows` (`windows-rs`): Akses Win32 API (Window enumeration, `ShowWindow`, `SetWinEventHook`, `WH_KEYBOARD_LL`, `SHQueryUserNotificationState`, `GetSystemPowerStatus`, `SetupAPI`/`CfgMgr32`, `WGC`/`PrintWindow`, Core Audio / Brightness) dan WinRT API (SMTC Media Controls, Bluetooth LE GATT).
  * `sysinfo`: Monitoring CPU, RAM, disk, dan proses ringan.
  * `window-vibrancy`: Efek Acrylic/Mica native Windows 11 pada window transparan.
  * `tauri-plugin-drag`: Dukungan *native outbound drag-and-drop* dari File Stash ke aplikasi Windows lain.
* **Frontend / UI Layer:** **React 19 + TypeScript + Vite** (Multi-Page / Multi-Window Rollup Inputs)
* **Styling & Animasi:** **Tailwind CSS v4** (`@tailwindcss/vite`), **Framer Motion** (*spring physics* `stiffness: 380, damping: 30`), dan **Lucide React**.
* **State Management:** **Zustand** (sinkronisasi state UI lokal & event Tauri lintas window).

### Arsitektur Multi-Window (4 Native Borderless Transparent Windows)

Aplikasi tidak memakai satu kanvas *fullscreen* transparan (untuk menghindari pemborosan GPU dan konflik *click-through*), melainkan **4 Native Borderless Transparent Windows** independen:

1. **`top-pill`** (`windows/top-pill.html`)
   * Melayang di tengah atas layar (`alwaysOnTop`, `skipTaskbar`, transparan, tanpa dekorasi/shadow OS).
   * Menampilkan Jam & Tanggal, Media Player + Kontrol via WinRT SMTC, Pomodoro Timer, File Stash (drag-in & native drag-out), dan Multi-Device Battery Monitor (Laptop + Bluetooth peripherals).
   * Ukuran *bounding box* dinamis mengikuti *state* (idle vs expanded / toast morphing).
2. **`bottom-dock`** (`windows/bottom-dock.html`)
   * Hybrid Dock melayang di tengah bawah layar dalam 3 zona sejajar:
     * **Left Mini-Pills:** System Monitor (CPU/RAM + popover detail) dan Weather / Quick Widget.
     * **Center Dock:** Pinned Apps & Running Apps (indikator titik aktif, highlight fokus, hover lift/scale, context menu).
     * **Right Mini-Pills:** Quick Controls (Wi-Fi, Bluetooth, Volume, Brightness) dan System Tray access.
3. **`search-overlay`** (`windows/search-overlay.html`)
   * Tersembunyi secara default; muncul instan di tengah layar saat tombol `Win` tunggal ditekan.
   * Mempertahankan shortcut sistem Windows (`Win+E`, `Win+D`, `Win+L`, `Win+Shift+S`, dll.) agar tetap diteruskan ke OS.
   * Mendukung pencarian aplikasi terinstal, kalkulator inline, *quick commands* (misal `pomo 25`, `sleep`, `restart`), dan pencarian file dasar.
4. **`switcher-overlay`** (`windows/switcher-overlay.html`)
   * Tersembunyi secara default; muncul di tengah layar saat `Alt+Tab` atau `Alt+Shift+Tab` ditekan.
   * Menampilkan kartu jendela aktif dengan live/fresh window preview (`WGC` / `PrintWindow`), ikon app, judul jendela, serta fitur **type-to-filter** selama `Alt` ditahan atau dalam mode *sticky*.

*(Ditambah 1 binary watchdog terpisah **`limzshell-watchdog.exe`** yang memantau PID proses utama agar taskbar Windows selalu dipulihkan secara otomatis jika proses utama berhenti tidak normal).*

---

## 3. Functional Requirements Detail

### Module A: Top Floating Pill (`top-pill`)

* **Jam & Tanggal:** Format waktu dan tanggal yang dapat dikonfigurasi dengan tipografi `tabular-nums`.
* **Media Player & Controls (WinRT SMTC):**
  * Mendeteksi media dari Spotify, browser (YouTube/web player), dan media player lokal.
  * *Idle state:* Album art mini + indikator visualizer ringkas.
  * *Expanded state:* Cover art besar, judul lagu, nama artis, progress bar, serta tombol Previous, Play/Pause, Next.
* **Pomodoro Timer:**
  * Preset default (25m Focus / 5m Short Break / 15m Long Break) + durasi kustom.
  * Countdown tampil persisten saat timer berjalan beserta indikator progres tipis.
* **File Stash (Drag-and-Drop Shelf):**
  * **Drag-In:** Menyeret file/gambar dari Explorer atau browser ke area atas layar memicu Pill menjadi *drop zone* sementara.
  * **Drag-Out:** Mengeluarkan file dari stash ke aplikasi lain (Explorer, Discord, WhatsApp, Browser, Figma) memakai *native OS drag-and-drop* (`tauri-plugin-drag`), dilengkapi aksi Copy, Open, dan Clear Stash.
* **Multi-Device Battery Monitor:**
  * **Laptop Battery:** Via Win32 `GetSystemPowerStatus` (persentase, status AC/charging, estimasi sisa waktu).
  * **Bluetooth Peripherals:** Via WinRT Bluetooth LE GATT Battery Service (`0x180F`) dan Win32 PnP Device Property (`DEVPKEY_Bluetooth_Battery`) untuk TWS, mouse, keyboard, dan controller Bluetooth.
  * **Live Toast Morphing:** Notifikasi singkat di Pill saat perangkat Bluetooth baru terhubung.
  * *Catatan Batasan:* Perangkat dengan dongle 2.4GHz proprietary non-Bluetooth umumnya tidak mengekspos status baterai ke API Windows standar sehingga cakupan v1 berfokus pada baterai laptop + perangkat Bluetooth.

### Module B: Bottom Floating Hybrid Dock (`bottom-dock`)

* **Left Mini-Pills:** System Monitor CPU/RAM (klik untuk popover top processes/disk) dan widget Cuaca opsional (Open-Meteo tanpa API key).
* **Center Dock:** Enumerasi aplikasi berjalan via Win32 `EnumWindows` (dengan filter jendela valid) digabung dengan daftar *Pinned Apps* persisten. Klik kiri untuk fokus/minimize/launch, klik kanan untuk context menu.
* **Right Mini-Pills:** Ringkasan status Wi-Fi, Bluetooth, Volume, dan Battery + popover Quick Controls (Volume via Core Audio, Brightness via WMI/DDC-CI, toggle koneksi) serta akses System Tray (dengan fallback ke tray overflow Windows bila diperlukan).

### Module C: Polished Search & Alt+Tab (`search-overlay` & `switcher-overlay`)

* **Global Keyboard Hook (`WH_KEYBOARD_LL`):**
  * Menangkap `Win` tunggal -> membuka `search-overlay`. Kombinasi `Win+<key>` tetap tembus ke Windows.
  * Menangkap `Alt+Tab` / `Alt+Shift+Tab` -> membuka `switcher-overlay` dengan navigasi keyboard & filter ketik cepat.

### Module D: OS Integration, Taskbar Management & Failsafe

* **Native Taskbar Hiding:** Menyembunyikan `Shell_TrayWnd` dan `Shell_SecondaryTrayWnd` (multi-monitor) saat LimzShell aktif, disertai `SetWinEventHook` watcher untuk mencegah taskbar muncul kembali secara tidak sengaja.
* **Work Area & Auto-Hide on Maximized:** Opsi di pengaturan untuk memilih dock mengambang, menyisakan margin *work area*, atau otomatis sembunyi saat ada jendela *maximized* (muncul kembali saat kursor menyentuh tepi bawah).
* **Smart Fullscreen Auto-Hide:** Deteksi real-time mode fullscreen (game, video fullscreen) via `SHQueryUserNotificationState` (`QUNS_BUSY` / `QUNS_RUNNING_D3D_FULL_SCREEN`) dan dimensi jendela terhadap `MONITORINFO`. Saat aktif:
  1. `top-pill` dan `bottom-dock` otomatis animasi *slide-out* / sembunyi.
  2. Keyboard hook global di-bypass sementara agar tidak mengganggu kontrol game atau memicu *anti-cheat*.
* **Watchdog & Emergency Recovery:**
  * Binary terpisah `limzshell-watchdog.exe` memantau PID proses utama LimzShell; jika proses mati/di-End Task, watchdog langsung memulihkan `Shell_TrayWnd` & `Shell_SecondaryTrayWnd` serta *work area*.
  * Shortcut darurat `Ctrl + Alt + Shift + R` untuk memulihkan taskbar Windows kapan saja.

---

## 4. UI/UX & Design System (Glassmorphism Dark)

* **Surface Material:** Backdrop blur CSS (`backdrop-filter: blur(20px)`) dikombinasikan dengan Win11 native Acrylic/Mica melalui `window-vibrancy` di atas window berlatar transparan.
* **Borders & Depth:** 1px *inner highlight border* (`rgba(255, 255, 255, 0.14)`) dan *soft ambient shadow* agar tetap terbaca kontras di atas wallpaper gelap maupun terang.
* **Motion Design:** Framer Motion spring physics (`type: "spring", stiffness: 380, damping: 30`) untuk ekspansi Pill, popover widget, dan interaksi hover Dock.
* **DPI Scaling:** Dukungan penuh multi-monitor dengan DPI berbeda (100%, 125%, 150%, dst.) melalui koordinat logical/physical Tauri v2.

---

## 5. Non-Functional Requirements (NFR)

* **Memory Footprint:** Target gabungan Rust + WebView2 di bawah **120 MB** saat *idle*.
* **CPU Usage:** Target **< 1-2%** saat *idle* (event-driven untuk media & window events; polling interval terukur untuk CPU/baterai).
* **Startup Time:** Siap digunakan dalam **< 1.5 detik**.
* **Reliabilitas:** Zero insiden taskbar hilang permanen berkat `limzshell-watchdog.exe` dan *graceful cleanup* saat shutdown.

---

## 6. Phased Implementation Roadmap

| Fase | Fokus Deliverables | Kriteria Selesai (Definition of Done) |
| :--- | :--- | :--- |
| **Phase 0: Scaffolding & Boilerplate** | Struktur folder modular, `PRD.md`, multi-entry Vite (4 windows), Tailwind v4 + Glassmorphism base, `src-tauri` Tauri v2 + models & stub commands/os. | `tsc --noEmit`, `npm run build`, dan `cargo check` lolos 100% tanpa error; `top-pill` dasar siap dijalankan. |
| **Phase 1: Core Shell & Top Pill** | Posisi window dinamis & `window-vibrancy`, Jam & Tanggal, Pomodoro Timer, Media Player (WinRT SMTC), serta Smart Fullscreen Auto-Hide. | `top-pill` melayang mulus, kontrol lagu Spotify/browser bekerja, timer jalan, otomatis bersembunyi saat game/video fullscreen. |
| **Phase 2: Advanced Pill & Hybrid Dock** | File Stash (Drag-in & Native Drag-out via `tauri-plugin-drag`), Multi-Device Battery (Laptop + BT), dan `bottom-dock` (Left/Center/Right zones). | File bisa di-drag masuk/keluar ke aplikasi lain, baterai laptop & Bluetooth tampil, Dock mampu meluncurkan/mengganti app serta kontrol volume/brightness. |
| **Phase 3: Taskbar Replacement & Watchdog** | Hide `Shell_TrayWnd` & `Shell_SecondaryTrayWnd`, `SetWinEventHook` watcher, Work Area / Auto-hide on Maximize, `limzshell-watchdog.exe`, dan `Ctrl+Alt+Shift+R`. | Taskbar asli hilang rapi; saat proses utama di-End Task dari Task Manager, taskbar asli Windows otomatis pulih dalam < 1 detik. |
| **Phase 4: Polished Search & Alt+Tab** | `WH_KEYBOARD_LL` hook (dengan bypass fullscreen/game), `search-overlay` (App launcher + kalkulator + quick commands), dan `switcher-overlay` (Window preview + type-to-filter). | Tekan `Win` membuka Search Launcher (`Win+E`/`Win+D` tetap normal); tekan `Alt+Tab` membuka Switcher baru dengan preview jendela dan filter ketik. |

---

## v1.0.0 Shipped Architecture Notes

> **Status Rilis:** Seluruh fase (**Phase 0 -> Phase 4**) telah **selesai dan dirilis sebagai v1.0.0**. Untuk seluruh pengembangan `v1.1+`, [AGENTS.md](./AGENTS.md) adalah panduan wajib (*source of truth*) yang menggantikan bagian draf di atas apabila ada perbedaan.

Ringkasan penyelarasan arsitektur aktual `v1.0.0` terhadap draf awal PRD:

* **Arsitektur 2-Window Terpadu (Menggantikan 4-Window Overlay):** Tidak ada `search-overlay.html` maupun `switcher-overlay.html` terpisah. LimzShell hanya menjalankan **2 native WebView2 windows** (`top-pill` kanvas tetap `476x276` dan `bottom-dock` kanvas tetap `1380x560`) + `limzshell-watchdog.exe`. Search (`Win`) dan Window Switcher (`Alt+Tab`) menyatu di dalam `CenterIsland` milik `bottom-dock` dengan animasi morphing *zero-resize* dan multi-rect click-through (`SetWindowLongPtrW`).
* **Design System & Drag-Out Native (Tanpa `window-vibrancy` / `tauri-plugin-drag`):** Tampilan menggunakan **OLED Matte Black** (`#050507`, `#111115`, `#16161b` di `src/styles/globals.css`) dengan 3-layer Win32 frameless subclassing (`src-tauri/src/os/window_pos.rs`). Native drag-out File Stash memakai Win32 OLE/Shell `SHDoDragDrop` langsung (`src-tauri/src/commands/stash.rs`).
* **Smart Fullscreen & Global Input Hooks:** `src-tauri/src/os/fullscreen.rs` hanya memakai `QUNS_RUNNING_D3D_FULL_SCREEN` atau jendela borderless unzoomed full-monitor rect — **`QUNS_BUSY` dan jendela `IsZoomed` / ber-`WS_CAPTION` / `WS_THICKFRAME` tidak dianggap fullscreen**. `src-tauri/src/lib.rs` mempertahankan `.device_event_filter(tauri::DeviceEventFilter::Always)` agar `WH_KEYBOARD_LL` tetap menerima input saat jendela LimzShell fokus.
* **Preview, Taskbar & Failsafe:** Live window preview menggunakan `PrintWindow` + encoder JPEG WIC (`src-tauri/src/commands/preview.rs`, cache max `16` entri / TTL `1800ms`) dan state preview UI dibersihkan saat idle. Reservasi *work area* (`SPI_SETWORKAREA`) memakai tinggi idle dock (`64px` logical), release profile mempertahankan `panic = "unwind"`, dan single-instance dijaga dengan Win32 Mutex `Local\LimzShell_SingleInstance_Mutex`.
* **Tambahan Fitur v1.0.0:** Clipboard History di `top-pill`, Notification Center + DND, Sound Output & Per-App Volume Mixer di `bottom-dock`, sinkronisasi pin taskbar Windows, serta opsi *Launch at Windows Startup* (`HKCU\...\Run`).
