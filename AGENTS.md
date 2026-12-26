# LimzShell - Architecture Invariants & Guardrails (v1.7.0)

Mandatory engineering guide for LimzShell (`v1.7.0+`). Follow every invariant below unless an explicit architectural migration is approved.

---

## 1. Environment & Verification Commands

Run commands from the repository root (`.`) in Windows PowerShell after dot-sourcing the local toolchain script:

```powershell
. .\use-env.ps1
```

`use-env.ps1` prepends `.toolchain/node` and `.toolchain/cargo/bin`, sets `RUSTUP_HOME` / `CARGO_HOME`, and configures `CARGO_HTTP_CAINFO`.

Standard verification & build commands:

```powershell
npm run check:ipc
npm run lint
npx tsc --noEmit
npm run build
npm test
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
cargo check --manifest-path src-tauri/Cargo.toml --bins
npm run tauri build
```

* **Type-Safe IPC Bindings (`ts-rs`):** Rust IPC models in `src-tauri/src/models/` (`mod.rs` + domain submodules) are the source of truth -> `src/types/ipc.generated.ts` is generated deterministically via `npm run generate:ipc` and re-exported by `src/types/ipc.ts`. **DO NOT** edit `src/types/ipc.generated.ts` manually; run `npm run generate:ipc` after changing Rust IPC structs/enums and verify sync with `npm run check:ipc` (enforced in CI, Release, and `cargo test` read-only).
* **Frontend Lint & Format (`Biome`):** `biome.json` configures `@biomejs/biome` (ignoring `src/types/ipc.generated.ts`, `dist/`, and `src-tauri/`). Run `npm run lint` (`biome check src`) locally and keep it passing in CI and Release workflows.
* `npm run tauri build` runs `beforeBuildCommand` (`npm run build:watchdog:release && npm run build`) and bundles the NSIS installer to `src-tauri/target/release/bundle/nsis/LimzShell_<version>_x64-setup.exe`.

---

## 2. Strict 2-Window Architecture

`src-tauri/tauri.conf.json` and `vite.config.ts` register **exactly two** native WebView2 windows:

1. **`top-pill`** (`windows/top-pill.html` -> `src/windows/top-pill/TopPillApp.tsx`, fixed canvas `476x276`)
   * Clock & Date, Pomodoro Timer, WinRT SMTC Media Player, File Stash + Clipboard History, Multi-Device Battery Monitor, Unified Notification Hub (`components/NotificationsView.tsx`), and live morphing toasts/HUDs.
2. **`bottom-dock`** (`windows/bottom-dock.html` -> `src/windows/bottom-dock/BottomDockApp.tsx`, fixed canvas `1380x560` in `floating`/`attached-island`, or full active monitor width x `560` in `full-width-bar`/`top-floating-split`)
   * **Left Island** (`LeftIsland.tsx`): System Monitor (`SystemMonitorPill.tsx`) + Open-Meteo Weather (`WeatherMiniPill.tsx`, `Auto` WinRT/IP or `Manual` city geocoding).
   * **Center Island** (`CenterIsland.tsx`): App Dock (`CenterDock.tsx`), Hover Window Previews (`DockWindowPreviewCard.tsx`), Horizontal WinSearch Launcher (`CenterSearchPanel.tsx`, triggered by solo `Win`), and Unified Alt+Tab Switcher (`CenterSwitcherPanel.tsx`, triggered by `Alt+Tab` / `Alt+Shift+Tab`).
   * **Right Island** (`RightIsland.tsx`): Control Center (`QuickControlsPill.tsx` -> `components/right-island/`) and Shell & Taskbar Settings (`SettingsGeneralTab.tsx` + `SettingsCustomizationTab.tsx`).
   * In `top-floating-split` mode (Conditional Unified Top Row), `top-pill` is suppressed (`SW_HIDE`, HWND kept alive for `WM_POWERBROADCAST`) and `TopPillApp` returns `null` so hooks never double-mount. `bottom-dock` anchors to the top monitor edge and renders all 4 capsules in one symmetrical 3-column grid (`LeftIsland` left of center, embedded `TopPillCore` locked to center, and `CenterIsland` + `RightIsland` right of center) at unified `34px / 38px / 42px` resting heights (`28px` floor at `75%` scale) and `6px / 8px / 10px` gaps, with `CenterDock` clamped via `computeTopSplitAppsMaxWidth` and wheel-to-horizontal scroll, all unfolding downward (`unfoldDirection="down"`). Rust routes incoming notifications, Pomodoro commands, Stash OLE drag-out, and `alert_peek_only` events to `active_pill_window_label(&app)` (`"bottom-dock"` in `TopFloatingSplit`, `"top-pill"` otherwise).

**INVARIANT:** Search and Window Switcher are permanently unified inside `bottom-dock`'s `CenterIsland`. **DO NOT** recreate separate overlay windows (`search-overlay`, `switcher-overlay`, or additional WebView2 windows).

### Directory & File Map

* **Frontend (`src/`):**
  * `src/lib/` -> `diagnostics.ts`
  * `src/shared/` -> `api/ipc.ts` (typed logged IPC invoke/listen helpers), `motion/ShellMotionProvider.tsx` (`MotionConfig` + `LazyMotion` `domMax` strict provider)
  * `src/stores/` -> `useShellStore.ts`, `shellCustomization.ts`
  * `src/components/` -> `glass/GlassSurface.tsx`
    * `src/components/icons/` -> `ShellIcons.tsx` (barrel), `IconSvg.tsx`, `mediaIcons.tsx`, `connectivityIcons.tsx`, `weatherIcons.tsx`, `fileIcons.tsx`, `systemIcons.tsx`, `navigationIcons.tsx`
  * `src/types/ipc.ts` (entry point re-exporting `src/types/ipc.generated.ts`) & `src/styles/globals.css`
  * `src/windows/top-pill/`:
    * `TopPillApp.tsx` (mode guard), `TopPillCore.tsx` (standalone & embedded pill core), `main.tsx`, `topPillActions.ts`
    * `pomodoro.ts`, `mediaSeekHelpers.ts`, `dropzoneHelpers.ts`, `topPillHelpers.ts`, `topPillStateMachine.ts` (+ `*.test.ts`)
    * `hooks/` -> `useTopPillEvents.ts`, `useTopPillLayout.ts`, `usePomodoroTimer.ts`
    * `components/` -> `TopPillIdleView.tsx`, `TopPillHudBanner.tsx`, `TopPillExpandedPanel.tsx`, `MediaView.tsx`, `PomodoroView.tsx`, `StashView.tsx`, `StashClipboardTab.tsx`, `BatteryView.tsx`, `NotificationsView.tsx`
  * `src/windows/bottom-dock/`:
    * `BottomDockApp.tsx` (orchestrator), `main.tsx`, `MorphingIslandShell.tsx`, `LeftIsland.tsx`, `CenterIsland.tsx`, `CenterDock.tsx`, `DockWindowPreviewCard.tsx`, `CenterSearchPanel.tsx`, `CenterSwitcherPanel.tsx`, `RightIsland.tsx`, `QuickControlsPill.tsx`, `SystemMonitorPill.tsx`, `WeatherMiniPill.tsx`
    * `dockHelpers.ts` (barrel re-exporting `dockLayoutMath.ts`, `dockPinsStorage.ts`, `dockWindowGrouping.ts`), `audioPrivacyHelpers.ts`, `caffeineHelpers.ts`, `iconCache.ts`, `searchHelpers.ts`, `switcherHelpers.ts`, `updaterHelpers.ts`, `diagnostics.test.ts` (+ `*.test.ts`)
    * `hooks/` -> `useSystemStatsPolling.ts`, `useDockHitTestSync.ts`, `useHoverPreview.ts`, `useCenterOverlay.ts`, `useSwitcherOverlay.ts`, `useSearchIconPrefetch.ts`, `useSearchKeyboardNav.ts`
    * `components/` -> `DockContextMenu.tsx`, `SearchPowerMenu.tsx`
    * `components/search/` -> `SearchCommandGlyph.tsx`, `SearchInputBar.tsx`, `FrequentAppsRow.tsx`, `SearchResultsList.tsx`
    * `components/right-island/` -> `ControlCenterPanel.tsx`, `AudioMixerPanel.tsx`, `WifiPanel.tsx`, `BluetoothPanel.tsx`, `ShellSettingsPanel.tsx`, `SettingsGeneralTab.tsx`, `SettingsCustomizationTab.tsx`, `CustomizationAppearanceSection.tsx`, `CustomizationLayoutSection.tsx`, `CustomizationScalingSection.tsx`, `CustomizationBehaviorSection.tsx`, `SegmentedPills.tsx`
* **Rust Backend (`src-tauri/src/`):**
  * `main.rs`, `lib.rs` (Tauri builder, single-instance mutex, IPC handler registry)
  * `bin/limzshell-watchdog.rs` (detached taskbar/workarea failsafe daemon)
  * `models/` -> `mod.rs` (barrel + `ts-rs` IPC contract tests), `appearance.rs`, `controls.rs`, `dock.rs`, `media.rs`, `search.rs`, `stash.rs`, `system.rs`
  * `commands/` -> `battery.rs`, `dropzone.rs`, `media.rs`, `notifications.rs`, `preview.rs`, `stash.rs`, `updater.rs`, `weather.rs`
    * `commands/controls/` -> `mod.rs`, `audio.rs`, `brightness.rs`, `connectivity.rs`
    * `commands/search/` -> `mod.rs`, `indexer.rs`, `filtering.rs`, `launch_stats.rs`, `system_commands.rs`, `switcher.rs`
    * `commands/system/` -> `mod.rs`, `apps.rs`, `allowlist.rs`, `icon_cache.rs`, `win32_icons.rs`, `autostart.rs`, `autostart_task.rs`, `customization.rs`, `stats.rs`
  * `os/` -> `mod.rs`, `caffeine.rs`, `diagnostics.rs`, `fullscreen.rs`, `privacy.rs`, `webview_memory.rs`, `wic.rs`
    * `os/flyout_cloak/` -> `mod.rs`, `matcher.rs`, `hook.rs`
    * `os/hooks/` -> `mod.rs`, `state.rs`, `keyboard.rs`, `worker.rs`
    * `os/taskbar/` -> `mod.rs`, `workarea.rs`, `autohide.rs`, `restore.rs`, `settings.rs`
    * `os/window_pos/` -> `mod.rs`, `bounds_math.rs`, `hit_test.rs`, `monitor.rs`, `positioning.rs`, `subclass.rs`, `visibility.rs`
* **Toolchain & CI/CD (root & `.github/`):**
  * `rust-toolchain.toml` (pins `stable` channel with `rustfmt` and `clippy`), `biome.json` (Biome linter & formatter config)
  * `.github/workflows/` -> `ci.yml` (Windows CI verification), `release.yml` (tagged `v*` version-parity + NSIS installer release)

---

## 3. Security Hardening & Least-Privilege Guardrails (v1.2.3+)

* **Strict CSP (`src-tauri/tauri.conf.json`):** Maintain a restrictive `csp` (and `devCsp` for Vite HMR) permitting only `'self'`, Tauri IPC (`ipc:`, `http://ipc.localhost`, `https://ipc.localhost`), data/blob/asset images, inline styles for Tailwind/Framer Motion, and Open-Meteo APIs (`api.open-meteo.com`, `geocoding-api.open-meteo.com`). **NEVER** revert `"csp"` to `null`.
* **Least-Privilege Capabilities (`src-tauri/capabilities/default.json`):** Register ONLY `"top-pill"` and `"bottom-dock"` with minimal required permissions (`core:event:allow-listen`, `core:event:allow-unlisten`).
* **Allowlist Enforcement (`launch_app`, `get_app_icons_batch`, `open_stash_item`):**
  * `launch_app` (`commands/system/apps.rs`) MUST validate normalized paths/AUMIDs, exact argument pairs, and safe launcher URIs (`steam://`, `com.epicgames.launcher://` with `args: None` parsed from trusted Start Menu `.url` files) against `LaunchAllowlist` (Start Menu `.lnk`/`.url`, `AppsFolder`, Registry App Paths, Windows Taskbar pins, validated `pinnedApps`, and running desktop window executables with `args: None`). Reject unindexed paths, scripts, UNC shares, and injected arguments.
  * `get_app_icons_batch` (`commands/search/indexer.rs`) MUST clamp batch requests to `MAX_ICON_BATCH_SIZE = 32` and validate every path/AUMID against `LaunchAllowlist::authorize_icon_path` so unindexed paths, UNC shares, and traversal inputs are silently ignored without touching disk. `record_app_launch` (`commands/search/launch_stats.rs`) likewise validates against `LaunchAllowlist::authorize_icon_path` and persists atomically (`MAX_LAUNCH_STATS_ENTRIES = 120`).
  * `open_stash_item` (`commands/stash.rs`) MUST verify the target exists in `StashSharedState`, reject non-`http(s)` URI schemes, reject UNC/traversal paths, and block direct shell execution of dangerous executable/script extensions.
  * **Event-Driven Clipboard & Password Manager Privacy Guard (`commands/stash.rs`):** Clipboard monitoring runs via a hidden `HWND_MESSAGE` window + `AddClipboardFormatListener` (`WM_CLIPBOARDUPDATE`, zero idle polling, cleaned up with `RemoveClipboardFormatListener` via `stop_clipboard_watcher()` in `os::taskbar::shutdown_and_restore`). Before reading clipboard text/files, check `ExcludeClipboardContentFromMonitorProcessing` and `CanIncludeInClipboardHistory` (DWORD == `0`) so password managers and OTP generators are never recorded in clipboard history.
  * `commands/dropzone.rs` (`dropzone_zip_files`, `dropzone_process_images`, `dropzone_reveal_path`) and `os::wic::convert_and_resize_image_file` MUST run all filesystem, zip compression, WIC image resize/encode (with RAII COM MTA guard), and `SHOpenFolderAndSelectItems` reveal work inside `tokio::task::spawn_blocking`, reject UNC/device-namespace/traversal paths, sanitize zip entry names against zip-slip, enforce `MAX_DROPZONE_ZIP_FILES = 100`, `MAX_DROPZONE_ZIP_BYTES = 250 MB`, and `MAX_DROPZONE_IMAGE_BYTES = 50 MB`, and write strictly via collision-safe non-overwriting output paths (`OpenOptions::create_new(true)`).
* **Passive Privacy Monitor & Global Mic Mute (`os/privacy.rs`, `commands/controls/audio.rs`):**
  * Webcam and microphone activity detection MUST remain 100% passive via `HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{microphone,webcam}` (including `NonPackaged`, active iff `LastUsedTimeStart > 0 && LastUsedTimeStop == 0`). **NEVER** open physical camera devices (`DirectShow` / `MediaFoundation`).
  * `limzshell-privacy` runs on a single cancellable worker thread (`1500ms` `recv_timeout`, diff-only `privacy-status-changed` emit, `get_privacy_status` command) and stops cleanly via `os::privacy::shutdown_privacy_monitor()` inside `os::taskbar::shutdown_and_restore`.
  * Global microphone mute (`get_microphone_status`, `set_microphone_mute`, `toggle_microphone_mute`) uses RAII `ComMtaGuard` inside `spawn_blocking`, syncs `eCapture` `eConsole` and distinct `eCommunications` endpoints, emits `mic-status-changed`, and triggers the Top Pill Hardware HUD.
* **Privacy-Respecting Weather Location (`commands/weather.rs`):** When `weatherLocationMode` is `"manual"`, `get_accurate_location` and `WeatherMiniPill.tsx` MUST query only Open-Meteo city geocoding and skip WinRT geolocation, reverse-geocoding (`bigdatacloud` / `nominatim`), and IP fallback endpoints.
* **Rust-First In-App Auto-Updater (`commands/updater.rs`):** Network update checks, downloads, Minisign signature verification, and NSIS installer handoff run strictly in Rust via `tauri-plugin-updater` (`get_app_version`, `check_for_app_update`, `install_app_update`). **NEVER** install `@tauri-apps/plugin-updater` in the frontend, **NEVER** grant `updater:default` or `process:default` in `capabilities/default.json`, and **NEVER** relax CSP `connect-src` for GitHub Releases. `install_app_update` MUST separate `download(...)` from `install(&bytes)` and call `os::taskbar::shutdown_and_restore(Some(&app))` (restoring Windows Taskbar, all monitor work areas, cloaked flyouts, keyboard hooks, and stopping the watchdog) immediately before `install(&bytes)`.

---

## 4. Keyboard Hook & Raw Input Guardrails (CRITICAL)

* **Raw Input Filter (`src-tauri/src/lib.rs`):**
  * **MUST** keep `.device_event_filter(tauri::DeviceEventFilter::Always)` on `tauri::Builder::default()`. This disables `tao` Raw Input registration so Windows continues delivering `WH_KEYBOARD_LL` events when `top-pill` or `bottom-dock` holds focus.
* **Lock-Free Hook Callback (`src-tauri/src/os/hooks/`):**
  * `low_level_keyboard_proc` MUST stay strictly lock-free: read/write only `HookAtomics` (`AtomicBool`/`AtomicU16`/`AtomicU64`) and dispatch side effects via non-blocking `HOOK_ACTION_TX.try_send()` to `limzshell-hook-worker`. **NEVER** perform blocking work, IPC, file/registry I/O, sleep, or `Mutex::lock()` inside `low_level_keyboard_proc`.
  * **Pure-Swallow `Win` + Dummy Mask & `dwExtraInfo` Tagging:** Solo `Win` tap strictly swallows both down and up (`HookKeyDecision::Swallow`) and emits a reserved dummy key (`0xFF`) tagged with `LIMZSHELL_INJECTED_EXTRA_INFO` (`0x4C5A_4B42`) on the worker thread so Windows never leaks Start Menu. All LimzShell `SendInput` calls carry `LIMZSHELL_INJECTED_EXTRA_INFO`, and `low_level_keyboard_proc` ignores only that tag (never blanket-skipping `LLKHF_INJECTED`), preserving remapper compatibility. `Win+L` invokes `LockWorkStation()` directly; other `Win+<key>` combos replay atomically via `HookAction::ReplayWinCombo`.
  * **Strict `Alt+Tab` Swallow, Self-Heal & Resume Recovery:** Strictly swallow `Tab` (down/repeat/up), `Arrow` keys while `Alt`+switcher is active, and `Esc` cancel; honor `LLKHF_ALTDOWN` on `Alt Up` so releasing one Alt while the other stays held never commits early; emit `MASK_VK_BENIGN` (`0xE8`) on commit/sticky release. Bypass custom hooks only when disabled or in `ExclusiveGame` (`QUNS_RUNNING_D3D_FULL_SCREEN`), never in `BorderlessOrVideo`. Dismiss leaked native `"Task Switching"` overlays (`MultitaskingViewFrame` / titled `XamlExplorerHostIslandWindow`) on the worker thread, keep `FailsafePoller` (`40ms`/`15ms`), and re-install `WH_KEYBOARD_LL` + reset modifiers on `WM_POWERBROADCAST` resume (`PBT_APMRESUMEAUTOMATIC` / `PBT_APMRESUMESUSPEND`) and `WTS_SESSION_UNLOCK`.

---

## 5. Fullscreen Detection Guardrail

In `src-tauri/src/os/fullscreen.rs` (`detect_fullscreen_detail()` / `classify_fullscreen_mode_for_monitor()`):

* Evaluate ONLY windows on the **active target monitor** (`targetMonitorId`, falling back to `MONITORINFOF_PRIMARY` when `"primary"` or disconnected). Fullscreen games/videos on non-target monitors never hide `top-pill` or `bottom-dock`.
* Only `QUNS_RUNNING_D3D_FULL_SCREEN` on the active target monitor triggers `ExclusiveGame` hook bypass. **NEVER** treat `QUNS_BUSY` as fullscreen.
* Framed windows (`WS_CAPTION`, `WS_DLGFRAME`, `WS_THICKFRAME`) and DWM maximized overhang (`win_rect` overhanging `rcMonitor` by > 1px on all 4 edges) always classify as `None`. Borderless `WS_POPUP` (including `WS_POPUP | WS_MAXIMIZE`) covering `rcMonitor` on the active target monitor classifies as `BorderlessOrVideo`.
* Track the last target-monitor fullscreen HWND while `limzshell.exe` temporarily holds focus, and apply `FullscreenHysteresis` (`300ms` exit delay) to eliminate single-poll flicker.
* When `autoHidePillInFullscreen` is active and the active target monitor is fullscreen (`BorderlessOrVideo` or `ExclusiveGame`), `top-pill` hides completely (`OverlayHwndMode::ExclusiveHidden`, zero edge indicator, zero `HWND_TOPMOST` re-assert, non-critical toasts/HUD suppressed) and reveals only via Cursor Edge Peek (`BorderlessOrVideo`) or after exiting fullscreen.
* Keep filtering self PID (`std::process::id()`) and shell classes (`Progman`, `WorkerW`, `Shell_TrayWnd`, `Shell_SecondaryTrayWnd`).

---

## 6. Zero-Resize Morphing, Frameless & Work Area Guardrails

* **Zero-Resize Bounding Box + Precision Click-Through (`src-tauri/src/os/window_pos/`):**
  * **NEVER** call `window.set_size()` during expand/collapse transitions. Keep fixed native HWND canvas bounds (`476x276` for `top-pill`, `1380x560` for `bottom-dock` in `floating`/`attached-island`, or full active monitor/work-area width x `560` in `full-width-bar`/`top-floating-split`) positioned via Win32 `SetWindowPos` and push DOM interactive bounds via `set_top_pill_interactive_rects` / `set_bottom_dock_interactive_rects`.
  * A single unified adaptive hit-tester thread (`limzshell-overlay-hittest` in `os/window_pos/hit_test.rs`) drives click-through for both `top-pill` and `bottom-dock` via direct `SetWindowLongPtrW` (`WS_EX_TRANSPARENT | WS_EX_LAYERED`) with adaptive backoff (`18ms` near window/edge/peeking, `45ms` moving elsewhere, `100ms` stationary >500ms, `120ms` when all overlays are hidden); **DO NOT** use `tao`'s `set_ignore_cursor_events`, which resets `GWL_STYLE` back to `WS_CAPTION`.
  * In `TopFloatingSplit` mode, `top-pill` is suppressed (`SW_HIDE` + `TrySuspend`, HWND kept alive for `WM_POWERBROADCAST`), and `limzshell-overlay-hittest` handles all 4 capsules inside `bottom-dock` in a single hit-test pass. Top-edge peek spans `monitor.left + safe_corner_px .. monitor.right - safe_corner_px` (`safe_corner_px = round(96 * scale)`) to avoid browser tabs and window Close buttons, holds open while the cursor or any expanded panel is active (`400ms` grace), supports `alert_peek_only` on incoming notifications (showing only the center `TopPillCore` while keeping side capsules hidden and click-through), and uses 0ms local React mutual exclusion between `TopPillCore` and the dock islands.
* **Numeric-Only Morph Springs:**
  * Framer Motion morph animations (`TopPillCore.tsx`, `MorphingIslandShell.tsx`) MUST animate **numeric-to-numeric** `width`, `height`, and per-corner `borderRadius` values computed from `ResizeObserver` / `computeTopPillMorphMetrics` / `computeIslandTargetMetrics` (supporting `unfoldDirection` `"up"` / `"down"` and `horizontalAlign`). **NEVER** animate between numeric pixels and `"auto"`.
* **Work Area Reservation (`src-tauri/src/os/taskbar/workarea.rs`):**
  * `SPI_SETWORKAREA` in `MaximizedDockBehavior::WorkArea` ("Reserve Space") **MUST** reserve only the idle bar height (`DOCK_RESERVED_BOTTOM_LOGICAL = 64.0` at the bottom in bottom dock modes, or dynamic `compute_top_split_reserved_logical_px = max(28.0, round((34/38/42) * bottom_dock_scale)) + 8.0` at the top in `TopFloatingSplit` while freeing `monitor.bottom`); **NEVER** reserve the `560px` transparent canvas height.
  * Track original work areas per modified monitor (`WorkAreaRegistry` + watchdog `--work-area-state`): switching `targetMonitorId` from Monitor A -> Monitor B restores Monitor A's original work area before reserving Monitor B, and switching out of `TopFloatingSplit` restores `original_work.top` before re-applying bottom reservation. Falling back to Primary when the target monitor is unplugged preserves the user's saved `targetMonitorId` while restoring all modified monitors on shutdown, panic, emergency restore, or hard crash.
  * When `bottomDockIdleAutoHide` is enabled (`ShellCustomizationConfig`, default `false`), the dock hides while idle, releases `Reserve Space` -> `0` so maximized windows fill to the monitor edge, reveals on edge hover or Search/Switcher open, and restores `maximizedBehavior` work-area reservation when turned off. `topPillIdleAutoHide` (default `false`) independently hides Top Pill while idle with hover-to-reveal and incoming notification peeks outside fullscreen. In `TopFloatingSplit`, maximized and idle auto-hide control the unified `bottom-dock` row directly while `top-pill` stays suppressed.
* **3-Layer Win32 Frameless Defense (`apply_frameless_win32_style` in `os/window_pos/positioning.rs` & `frameless_subclass_proc` in `os/window_pos/subclass.rs`):**
  1. Force `WS_POPUP` and strip `WS_CAPTION` / `WS_THICKFRAME` / frame bits; enforce `WS_EX_TOOLWINDOW`.
  2. Disable DWM non-client artifacts via `DwmSetWindowAttribute` (`DWMNCRP_DISABLED`, `DWMWCP_DONOTROUND`, `DWMWA_COLOR_NONE`).
  3. Keep `SetWindowSubclass` (`frameless_subclass_proc`) swallowing `WM_NCCALCSIZE`, `WM_NCPAINT`, `WM_NCACTIVATE`, `WM_MENUCHAR`, and filtering `WM_STYLECHANGING` so Windows can never redraw a ghost title bar.
* **Design Language (`DESIGN.md` & `src/styles/globals.css`):**
  * Pure CSS Custom Properties multi-theme & layout architecture controlled atomically on `document.documentElement` via `data-theme` (`obsidian` default, `liquid-glass`, `daylight-glass`, `cyber-hud`, `warm-studio`), `data-shape` (`pill` default, `squircle`, `sharp` synced with numeric Framer Motion morph radii), `data-border` (`subtle` default, `crisp`), `data-accent` (`indigo`, `emerald`, `amber`, `rose`, `ice` with WCAG AA light-mode overrides in `daylight-glass`), `data-pill-layout` (`floating` default, `notch` with edge-flush `y = 0` positioning and concave SVG wings), and `data-dock-layout` (`floating` default, `attached-island`, `full-width-bar`, `top-floating-split`). Size presets (`compact`, `default`, `large`) pair with independent manual scale (`topPillScalePercent` / `bottomDockScalePercent`, `75%` to `115%` step `5%`). Default preserves **Stealth Matte Obsidian** (`#0D0E12 -> #07080B -> #040507`, `Segoe UI Variable`, `tabular-nums`). **ZERO `backdrop-filter: blur(...)`** across all themes and transparent bounding canvases.

---

## 7. Production Failsafe, Logging & Performance Guardrails

* **Structured Diagnostics Logging (`src-tauri/src/os/diagnostics.rs` & `src/lib/diagnostics.ts`):**
  * Daily rolling non-blocking `tracing` file logs write to `%LOCALAPPDATA%\LimzShell\logs` (max 5 files); keep the `WorkerGuard` alive for the full `app.run(...)` lifetime.
  * `get_diagnostics_report` redacts `%USERPROFILE%`, omits clipboard contents, and combines with the frontend in-memory error ring buffer (max 50 entries) via Settings -> General -> `Copy Diagnostics`.

* **Release Panic Unwinding (`src-tauri/Cargo.toml`):** Keep `panic = "unwind"` in `[profile.release]` so `install_panic_restore_hook()` (`std::panic::set_hook` in `os/taskbar/restore.rs`) runs on panic and restores `Shell_TrayWnd`, `Shell_SecondaryTrayWnd`, and `SPI_SETWORKAREA`.
* **Watchdog, Single-Instance, Emergency & Autostart:**
  * Keep `limzshell-watchdog.exe` (`src-tauri/src/bin/limzshell-watchdog.rs`) compiled into `src-tauri/bundle-bin/` and bundled via `tauri.conf.json` `bundle.resources`, spawned detached (`CREATE_BREAKAWAY_FROM_JOB | CREATE_NO_WINDOW | DETACHED_PROCESS` with non-breakaway fallback).
  * Keep Single-Instance Win32 Named Mutex (`Local\LimzShell_SingleInstance_Mutex` in `lib.rs`), global emergency restore hotkey `Ctrl+Alt+Shift+R`, and instant per-user Task Scheduler startup (`LimzShellAutoStart`, `LeastPrivilege`, `<Delay>PT0S</Delay>`, `CREATE_NO_WINDOW` in `commands/system/autostart.rs` + `autostart_task.rs`) with automatic one-time migration and cleanup of legacy `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (falling back safely to `HKCU\Run` if Group Policy blocks Task Scheduler).
* **Lean WebView2, Native Memory Control & Idle Discipline:**
  * Keep lean `additionalBrowserArgs` in `tauri.conf.json`. **DO NOT** add flags disabling GPU hardware acceleration (`--disable-gpu`) and **DO NOT** call Win32 `EmptyWorkingSet`.
  * Preserve native WebView2 memory lifecycle control (`src-tauri/src/os/webview_memory.rs`): `ICoreWebView2_19::SetMemoryUsageTargetLevel` switches between `LOW` (idle/resting) and `NORMAL` (active overlay/search/settings/expanded pill), and `ICoreWebView2_3::TrySuspend` / `Resume` suspends hidden/suppressed renderers (`ExclusiveHidden`, idle `AutoHidden` without edge-peek, and suppressed `top-pill` in `TopFloatingSplit`) while calling `Resume()` deterministically with a generation guard before reveal/peek and degrading gracefully if older WebView2 runtimes lack those COM interfaces.
  * Preserve frontend render & bundle discipline: granular `useShellStore` selectors (`useShallow` / targeted selectors + `.getState()` for non-reactive actions), root `<ShellMotionProvider>` (`MotionConfig reducedMotion="user"` + `<LazyMotion features={domMax} strict>` with `m.*` components), and `React.lazy` splitting with hover/focus preload for non-idle panels (`CenterSearchPanel`, `CenterSwitcherPanel`, `SettingsCustomizationTab`, `SettingsGeneralTab`, `AudioMixerPanel`, `WifiPanel`, `BluetoothPanel`, `StashView`, `PomodoroView`, `BatteryView`, `NotificationsView`).
  * Preserve lazy Search app icons (`get_installed_apps` returns lightweight metadata with `iconBase64: None`; `get_app_icons_batch` resolves visible/viewport icons on demand via a 128-entry Rust `BoundedIconCache` LRU and a 64-entry frontend `BoundedIconLruCache`), WIC album-art downscaling (`<= 160x160`, 256 KB fallback cap, cleared when `!hasSession`), and idle `sysinfo` process-table release (separate lazy `proc_sys` dropped after 10s idle cooldown while preserving continuous primary CPU deltas).
  * Preserve preview memory cleanup when idle (`setSwitcherPreviewsByHwnd({})` and `closeHoverPreviewImmediately()` on `centerMode === "idle"` in `BottomDockApp.tsx` + `resetSwitcherUiState()` on `!isSwitcherActive`) and immediate `WindowPreviewCache::clear_and_shrink()` on switcher hide/commit/cancel/blur alongside bounded Rust `WindowPreviewCache` (`PREVIEW_CACHE_LIMIT = 16`, `PREVIEW_CACHE_TTL = 1800ms` in `commands/preview.rs`).
  * Preserve idle/hidden pausing (`paused = isDockHidden` in `useSystemStatsPolling` & `useQuickControlsState`, `isFullscreenHidden` guards in `TopPillApp.tsx` / `useTopPillLayout.ts`, `120ms` sleep when hidden in `limzshell-overlay-hittest`, static bars in `AudioVisualizerBars` inside `TopPillIdleView.tsx` when paused).

---

## 8. Version Update & Release Workflow

1. Bump the version consistently in `src-tauri/tauri.conf.json` (`version` controls the NSIS installer), `package.json`, and `src-tauri/Cargo.toml`.
2. Close all running `limzshell.exe` and `limzshell-watchdog.exe` instances (via Dock Settings -> Quit, `Ctrl+Alt+Shift+R`, or Task Manager) before starting `npm run tauri dev` or installing an updated build.
3. Run `. .\use-env.ps1`, pass all checks in Section 1, then run `npm run tauri build` to produce the updated NSIS installer.
