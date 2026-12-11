# LimzShell

Modern Windows 11 (64-bit) desktop shell overlay dengan konsep *split layout* (**Top Floating Pill** + **Bottom Floating Hybrid Dock**), **Polished Search Launcher** (`Win`), dan **Alt+Tab Switcher** berbasis Tauri v2, Rust (Win32/WinRT), React 19, TypeScript, Tailwind CSS v4, dan Framer Motion.

> Dokumentasi spesifikasi lengkap tersedia pada [PRD.md](./PRD.md).

## Struktur Proyek

```text
LimzShell/
├── PRD.md                        # Product Requirements Document & Roadmap
├── README.md                     # Dokumentasi ringkas & perintah kerja
├── .gitignore
├── package.json                  # Konfigurasi & dependencies frontend (React 19 + Vite + Tailwind v4)
├── tsconfig.json                 # TypeScript strict config + path alias (@/* -> src/*)
├── vite.config.ts                # Vite multi-entry Rollup inputs untuk 4 window Tauri
├── windows/                      # HTML entry points transparan untuk masing-masing window
│   ├── top-pill.html
│   ├── bottom-dock.html
│   ├── search-overlay.html
│   └── switcher-overlay.html
├── src/
│   ├── styles/globals.css        # Tailwind v4 + glassmorphism utilities
│   ├── types/ipc.ts              # Shared TypeScript IPC types (1:1 dengan Rust models)
│   ├── stores/useShellStore.ts   # Zustand global shell UI state
│   ├── components/glass/
│   │   └── GlassSurface.tsx      # Komponen dasar Glassmorphism + Framer Motion spring
│   └── windows/
│       ├── top-pill/             # Entry & shell UI Top Floating Pill
│       ├── bottom-dock/          # Stub Bottom Floating Hybrid Dock
│       ├── search-overlay/       # Stub Search Launcher (Win key)
│       └── switcher-overlay/     # Stub Alt+Tab Window Switcher
└── src-tauri/
    ├── Cargo.toml                # Rust crate config (Tauri v2, windows-rs, sysinfo, tokio)
    ├── build.rs                  # Tauri build script
    ├── tauri.conf.json           # Konfigurasi aplikasi & window transparan
    ├── capabilities/default.json # Tauri v2 ACL permissions
    ├── icons/                    # App icons
    └── src/
        ├── main.rs               # Binary entry point
        ├── lib.rs                # Tauri builder & command registration
        ├── models/mod.rs         # Shared IPC Rust structs
        ├── commands/             # Typed Tauri command stubs (media, battery, system, stash)
        └── os/                   # OS integration stubs (window_pos, fullscreen, taskbar, hooks)
```

## Prasyarat

* **OS:** Windows 11 (64-bit)
* **Node.js:** v20+ & npm
* **Rust Toolchain:** `rustup` + `cargo` (MSVC target `x86_64-pc-windows-msvc`) + Visual Studio Build Tools C++ & Windows 11 SDK
* **WebView2 Runtime:** Terpasang secara bawaan di Windows 11

## Perintah Pengembangan & Build

```bash
# 1. Install dependencies frontend
npm install

# 2. Jalankan mode development desktop (Vite + Tauri)
npm run tauri dev

# 3. Build bundle produksi (frontend + executable Windows)
npm run tauri build
```

## Verifikasi Kode

```bash
# Cek tipe TypeScript
npx tsc --noEmit

# Build multi-entry frontend
npm run build

# Cek kompilasi backend Rust
cargo check --manifest-path src-tauri/Cargo.toml
```
