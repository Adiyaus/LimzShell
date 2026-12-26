# LimzShell v2.0 Phase 3A Island Morphing Polish + Phase 3B Full Shell Parity Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans or superpowers:subagent-driven-development to implement this plan milestone-by-milestone. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Polish Left & Right Island into unified in-place spring-morphing capsules (splitting System Monitor vs Weather and showing Volume + Brightness + Wi-Fi/BT status on resting Right Island), extract remaining OS services (`controls`, `search`, `switcher`, `keyboard_hook`) to `limzshell-core` with 100% `ts-rs` IPC parity, and deliver native `Control Center`, `WinSearchHost`, `AltTabSwitcherHost`, and `SettingsHost` sharing one `SharedGraphicsDevice` within `< 38 MB` idle Private Working Set and `0.0%` settled idle CPU.

**Architecture:** All 5 native HWNDs (`TopPillHost`, `BottomDockHost`, `WinSearchHost`, `AltTabSwitcherHost`, `SettingsHost`) share a single `SharedGraphicsDevice` (`ID3D11Device` / `IDXGIDevice1` latency 1 / `ID2D1Device` / `IDWriteFactory` / `IDCompositionDevice`) and a single `CoreBridge` inside one Win32 hybrid `PeekMessageW`/`GetMessageW` loop with 1x `DComp::Commit()` and 1x `DwmFlush()` per active frame. On-demand overlays (`WinSearchHost`, `AltTabSwitcherHost`, `SettingsHost`) stay `SW_HIDE` with zero active timers and zero retained preview bitmaps when closed. `src-tauri` delegates extracted logic to `limzshell-core` as thin Tauri adapters with zero IPC drift.

**Tech Stack:** Rust 2021, Win32 (`windows` 0.58), Direct3D 11, Direct2D 1.1, DirectWrite, DirectComposition, WASAPI (`IAudioSessionManager2`, `IAudioEndpointVolume`), WinRT (`Radio`, `BluetoothDevice`, `NetworkInformation`), WLAN API, `WH_KEYBOARD_LL`, `limzshell-core`, `limzshell-native`.

**Spec:** `AGENTS.md`, `DESIGN.md`, `crates/Phase3A_BottomDock_Report.md`.

## Global Constraints

- Branch: `feat/v2-phase3b-full-shell-parity` branched from clean `feat/v2-phase3a-bottom-dock`. Do not auto-commit.
- Workspace separation: keep `crates/Cargo.toml` and `src-tauri/Cargo.toml` separate; zero `tauri`, `wry`, `tao`, `webview2`, or `ts-rs` in `limzshell-native`.
- IPC contract: never edit `src/types/ipc.generated.ts` manually; `npm run check:ipc` must exit 0 with zero diff.
- Zero `.unwrap()` in non-test production code across `limzshell-core`, `limzshell-native`, and `src-tauri`.
- Single shared GPU device across all 5 native HWNDs; zero `backdrop-filter`; zero idle timers/presents when overlays are hidden; drop temporary preview bitmaps immediately on `SW_HIDE`.
- Fail-safe OS recovery: restore Windows Taskbar, monitor work areas, `flyout_cloak`, and `WH_KEYBOARD_LL` on `Ctrl+Alt+Q`, `WM_ENDSESSION`/`WM_QUERYENDSESSION`, `Drop`, and panic hook.
- Resource budget: release `limzshell-native.exe` `< 38 MB` Idle Private Working Set (target `26-35 MB`) and `0.0%` settled idle CPU.
- Copy & docs: plain `->` arrows and zero em dashes (`R-02`) in all `.md` files, comments, and UI strings.

## Review Focus

- **Keyboard hook safety:** `WH_KEYBOARD_LL` must never deadlock or swallow `Win+D`, `Win+L`, `Win+Shift+S`, `Win+E`, or `Win+Tab`; must bypass on `ExclusiveGame` fullscreen or when disabled; must unhook on exit/panic.
- **In-place morph clamping & click-through:** Expanding Left or Right Island in `Floating`, `AttachedIsland`, `FullWidthBar`, and `TopFloatingSplit` must never clip outside monitor bounds (`8 DIP` margin), never overlap siblings, and keep `SetWindowRgn` exact with zero dead click gaps.
- **WASAPI / WinRT hardware absence:** Desktop PCs without WMI brightness, Wi-Fi adapter, Bluetooth radio, or microphone must degrade cleanly without panics or error loops.
- **Overlay memory hygiene:** Closing `AltTabSwitcherHost` or `WinSearchHost` must drop transient `ID2D1Bitmap1` previews and stop caret/polling timers so memory returns to idle baseline.
- **WCAG AA contrast across all 5 themes:** `DaylightGlass` light theme and all 4 dark themes must maintain `>= 4.5:1` text contrast on Control Center, WinSearch, Alt+Tab, and Settings.

---

### Milestone 1: Phase 3A Island Morphing Polish, Split Left Details & Brightness on Resting Right Island

**Files:**
- Modify: `crates/limzshell-native/src/dock_state.rs`
- Modify: `crates/limzshell-native/src/dock_layout.rs`
- Modify: `crates/limzshell-native/src/dock_graphics.rs`
- Modify: `crates/limzshell-native/src/dock_window.rs`
- Modify: `crates/limzshell-native/src/bridge.rs`

**Interfaces:**
- Produces: `DockExpandMode::{None, LeftSystem, LeftWeather, RightControls}`, `DockHitTarget::{LeftCpuRamHit, LeftWeatherHit, LeftCaffeineHit, RightVolumeHit, RightBrightnessHit, RightStatusHit}`, in-place morphing `LeftIslandMorph` / `RightIslandMorph` springs in `DockAnimator`, `CoreBridge::adjust_brightness_delta_async`.

- [x] **Step 1 (TDD):** Update `dock_state.rs` and `dock_layout.rs` unit tests for `DockExpandMode` mutual exclusion, unified in-place morphing rect geometry (upward anchor in bottom modes, downward anchor in `TopFloatingSplit`, sibling anti-overlap clamping within 8 DIP margin), split Left hit targets (`LeftCpuRamHit`, `LeftWeatherHit`, `LeftCaffeineHit`), and Right resting Volume + Brightness + Wi-Fi/BT hit targets.
- [x] **Step 2:** Replace detached `DockFlyoutMode` / `SystemWeatherFlyoutLayout` / `QuickControlsFlyoutLayout` with unified in-place spring-morphing capsules (`width`, `height`, `corner_radius`, `expand_progress`) for `LeftSystem`, `LeftWeather`, and `RightControls`.
- [x] **Step 3:** Update `dock_graphics.rs` to render unified morphing capsules with rounded clip, `4-5 DIP` vertical cross-fade settle, split `LeftSystem` (CPU/RAM bars, Top 5 processes, Privacy Mic/Cam, Caffeine toggle) vs `LeftWeather` (city, large tabular temp, vector icon + condition, Refresh button), and resting Right Island (Volume + Brightness + compact Wi-Fi/BT status indicators).
- [x] **Step 4:** Update `dock_window.rs` & `bridge.rs` for split Left clicks, Right Volume (`+/-2%`) & Brightness (`+/-5%`) wheel scrolling, Top 5 process polling ONLY when `LeftSystem` is open, and precision `SetWindowRgn` following the morphing capsule.
- [x] **Step 5:** Run `cargo test --manifest-path crates/Cargo.toml` and verify green.

---

### Milestone 2: Extract Remaining Core OS Services to `limzshell-core`

**Files:**
- Modify: `crates/limzshell-core/Cargo.toml` (add WinRT/Win32 features needed for Wi-Fi, Radios, NetworkInformation, Keyboard hook)
- Modify: `crates/limzshell-core/src/events.rs`
- Create: `crates/limzshell-core/src/services/controls/mod.rs`, `audio.rs`, `connectivity.rs`, `power.rs`
- Create: `crates/limzshell-core/src/services/search.rs`
- Create: `crates/limzshell-core/src/services/switcher.rs`
- Create: `crates/limzshell-core/src/os/keyboard_hook.rs`
- Modify: `crates/limzshell-core/src/services/mod.rs`, `crates/limzshell-core/src/os/mod.rs`, `crates/limzshell-core/src/lib.rs`
- Modify: `src-tauri/src/commands/controls/audio.rs`, `connectivity.rs`, `src-tauri/src/commands/search/indexer.rs`, `filtering.rs`, `launch_stats.rs`, `system_commands.rs`, `switcher.rs`, `src-tauri/src/os/hooks/` (delegate to `limzshell-core` as thin adapters preserving 100% IPC parity)

**Interfaces:**
- Produces:
  - `ShellEvent::{WinSearchToggle, AltTabStep { reverse: bool }, AltTabCommit, AltTabCancel, AudioSessionsUpdated(Vec<AudioSessionVolume>), NetworkRadioUpdated(QuickControlsState), SettingsUpdated(ShellCustomizationConfig)}`
  - `limzshell_core::services::controls::{list_audio_sessions_core, set_app_session_volume_core, set_app_session_mute_core, get_microphone_status_core, set_microphone_mute_core, read_network_and_radios_core, list_wifi_networks_core, connect_wifi_network_core, disconnect_wifi_core, set_wifi_radio_core, list_bluetooth_devices_core, set_bluetooth_radio_core, execute_power_action_core, PowerAction}`
  - `limzshell_core::services::search::{index_installed_apps_core, fuzzy_search_apps, group_apps_az, AppLaunchStatsStore, resolve_launch_stats_path_default}`
  - `limzshell_core::services::switcher::{collect_switcher_windows_core}`
  - `limzshell_core::os::keyboard_hook::{install_keyboard_hook_core, uninstall_keyboard_hook_core, set_hook_interception_flags, set_fullscreen_bypass_core, set_overlay_flags_core, request_keyboard_rehook_core}`

- [x] **Step 1 (TDD):** Add unit tests in `limzshell-core` for new `ShellEvent` variants, audio session dedup/sort, Wi-Fi/BT dedup/sort, power command parsing, fuzzy search scoring + A-Z grouping + frecency stats, and keyboard hook state machine (`Win` solo tap vs `Win+D`/`Win+L`, `Alt+Tab` step/commit/cancel, `intercept_win_key`/`intercept_alt_tab` gating, fullscreen bypass).
- [x] **Step 2:** Extract `services/controls/` (`audio.rs`, `connectivity.rs`, `power.rs`) and wire `src-tauri/src/commands/controls/` as thin adapters.
- [x] **Step 3:** Extract `services/search.rs` and `services/switcher.rs` and wire `src-tauri/src/commands/search/` as thin adapters.
- [x] **Step 4:** Extract `os/keyboard_hook.rs` (respecting `intercept_win_key`, `intercept_alt_tab`, `ExclusiveGame` bypass, and clean unhook on drop/panic) and wire `src-tauri/src/os/hooks/` to share state/logic cleanly.
- [x] **Step 5:** Run `npm run check:ipc`, `cargo test --manifest-path crates/Cargo.toml`, and `cargo test --manifest-path src-tauri/Cargo.toml` and verify 100% green.

---

### Milestone 3: Full Right Island Control Center (In-Place Morphing)

**Files:**
- Modify: `crates/limzshell-native/src/dock_state.rs`
- Modify: `crates/limzshell-native/src/dock_layout.rs`
- Modify: `crates/limzshell-native/src/dock_graphics.rs`
- Modify: `crates/limzshell-native/src/dock_window.rs`
- Modify: `crates/limzshell-native/src/bridge.rs`

**Interfaces:**
- Consumes: `limzshell_core::services::controls::*` via `CoreBridge`.
- Produces: Full in-place morphing `RightControls` panel with Quick Toggles (Wi-Fi, Bluetooth, Mic Mute, Settings gear), Master Volume + Brightness sliders, scrollable Per-App WASAPI Mixer (polled ONLY while open), semantic Power Menu (`Lock`, `Sleep`, `Restart`, `Shutdown` with two-step inline confirm), and inline Wi-Fi / Bluetooth expandable sub-views with Back button.

- [x] **Step 1:** Extend `CoreBridge` with async methods for radio status, Wi-Fi list/toggle/connect/disconnect, Bluetooth list/toggle, Mic mute toggle, Per-App audio sessions list/volume/mute, and Power actions.
- [x] **Step 2:** Extend `dock_state.rs` & `dock_layout.rs` with `ControlCenterSubView::{Main, WifiList, BluetoothList}`, `PendingPowerConfirm::{None, Restart, Shutdown}`, per-app mixer scroll offset, and dynamic expanded capsule height.
- [x] **Step 3:** Render full Control Center in `dock_graphics.rs` and wire pointer/wheel/drag handlers in `dock_window.rs` (plus `Settings` trigger callback to `main.rs`).
- [x] **Step 4:** Run `cargo test --manifest-path crates/Cargo.toml` and verify green.

---

### Milestone 4: Native `WinSearchHost` & `AltTabSwitcherHost` Overlays (Shared GPU Device)

**Files:**
- Create: `crates/limzshell-native/src/win_search.rs`
- Create: `crates/limzshell-native/src/alt_tab.rs`
- Modify: `crates/limzshell-native/src/bridge.rs`
- Modify: `crates/limzshell-native/src/main.rs`
- Modify: `crates/limzshell-native/src/window.rs` (add `Ctrl+Alt+S` and `Ctrl+Alt+,` hotkeys)

**Interfaces:**
- Consumes: `SharedGraphicsDevice`, `CoreBridge`, `limzshell_core::services::search::*`, `limzshell_core::services::switcher::*`, `limzshell_core::services::preview::capture_window_preview_pbgra`, `limzshell_core::os::keyboard_hook::*`.
- Produces: `WinSearchHost` and `AltTabSwitcherHost` registered in `main.rs` hybrid event loop.

- [x] **Step 1 (TDD):** Add unit tests in `win_search.rs` (query edit, cursor navigation, Ctrl+Backspace, 5-column frequent apps slice, A-Z grouping + jump rail mapping, power confirm) and `alt_tab.rs` (MRU step forward/reverse wrap, commit target resolution, cancel/drop preview cache).
- [x] **Step 2:** Implement `WinSearchHost`: borderless DComp HWND on `SharedGraphicsDevice`, IME-friendly `WM_CHAR`/`WM_KEYDOWN`, caret blink timer ONLY when visible, 5-column Frequent Apps grid + scrollable All Apps A-Z + interactive A-Z jump rail when empty, real-time fuzzy results when typing, semantic Power footer with inline confirm, `WA_INACTIVE` / `Esc` -> `SW_HIDE` with previous foreground restore.
- [x] **Step 3:** Implement `AltTabSwitcherHost`: horizontal MRU cards with app icon, truncated title, async `ID2D1Bitmap1` live thumbnail preview, spring selection highlight, `Tab`/`Shift+Tab`/Arrows/click commit, `Esc` cancel, and immediate drop of all `ID2D1Bitmap1` previews on `SW_HIDE`.
- [x] **Step 4:** Wire `WinSearchHost`, `AltTabSwitcherHost`, and `WH_KEYBOARD_LL` events into `CoreBridge` and `main.rs`.
- [x] **Step 5:** Run `cargo test --manifest-path crates/Cargo.toml` and verify green.

---

### Milestone 5: Native `SettingsHost` Window (Live Customization & Persistence)

**Files:**
- Create: `crates/limzshell-native/src/settings_window.rs`
- Modify: `crates/limzshell-native/src/window.rs` (live config update helper for `TopPillHost`)
- Modify: `crates/limzshell-native/src/dock_window.rs` (live config update helper for `BottomDockHost`)
- Modify: `crates/limzshell-native/src/bridge.rs` (persist customization & taskbar settings, update hook flags)
- Modify: `crates/limzshell-native/src/main.rs` (broadcast live config changes across all 5 HWNDs + `Ctrl+Alt+,`)

**Interfaces:**
- Consumes: `SharedGraphicsDevice`, `CoreBridge`, `ShellCustomizationConfig`, `TaskbarSettings`.
- Produces: `SettingsHost` with 3 tabs (`Appearance`, `Layout & Scaling`, `Behavior & Shell`), draggable titlebar (`HTCAPTION`), `Esc`/Close -> `SW_HIDE`, atomic save, and live broadcast to all 5 HWNDs.

- [x] **Step 1:** Implement `SettingsHost` with 3 navigation tabs covering all Appearance presets (5 themes, 5 accents, 3 shapes, 2 borders, 3 animations), Layout & Scaling (4 dock modes, 2 top pill modes, 3 size presets, 75%-115% scale steppers), and Behavior & Shell toggles (Hide Taskbar, Fullscreen Auto-Hide, Suppress Native Toasts, Hardware HUD, Idle Battery, Pomodoro Chime + volume, Intercept Win Key, Intercept Alt+Tab).
- [x] **Step 2:** Wire atomic persistence (`save_customization_to_path` / `save_taskbar_settings`) and live broadcast to `TopPillHost`, `BottomDockHost`, `WinSearchHost`, `AltTabSwitcherHost`, work area, flyout cloak, and keyboard hook flags.
- [x] **Step 3:** Run `cargo test --manifest-path crates/Cargo.toml` and verify green.

---

### Milestone 6: Quality Audit, Full 13-Gate Verification, Release Metrics & Phase 3B Report

**Files:**
- Create: `crates/Phase3B_FullShell_Report.md`

- [x] **Step 1:** Audit full `git diff` with `/ponytail-review`, `antislop`, `antislop-code`, `antislop-ui`, `anti-slop-design` (check WCAG AA contrast across all 5 themes including `DaylightGlass`, zero `.unwrap()` in non-test code, zero em dashes, zero HRGN/bitmap/hook leaks, zero `tauri`/`ts-rs` in `limzshell-native`).
- [x] **Step 2:** Run all 13 verification gates across both `src-tauri`/Frontend and `crates/` workspace and confirm every gate exits 0.
- [x] **Step 3:** Measure real release metrics on `crates/target/release/limzshell-native.exe` (binary size, Idle Private Working Set `< 38 MB`, settled Idle CPU `0.0%`, post-open/close memory stability).
- [x] **Step 4:** Write `crates/Phase3B_FullShell_Report.md` (applying `humanizer`) and verify `git status` is clean of scratch/temp files without auto-committing.
