# LimzShell v2.0 Phase 3A Bottom Dock report

Phase 3A brings Top Pill and Bottom Dock together inside one native Win32 and Direct2D 1.1 process on branch `feat/v2-phase3a-bottom-dock`. Both windows share a single Direct3D 11, Direct2D 1.1, DirectWrite, and DirectComposition device while `src-tauri` keeps its v1.7.x IPC contract and delegates the extracted OS services to `limzshell-core`.

## Extracted core modules and native architecture

Five OS shell and dock subsystems moved into `crates/limzshell-core`, and the matching `src-tauri` modules now act as thin Tauri adapters:

| Module | Responsibility |
| :--- | :--- |
| `crates/limzshell-core/src/events.rs` | Added `WeatherIconKind`, `WeatherSnapshot`, and `ShellEvent` variants `DockAppsUpdated`, `WeatherUpdated`, `StatsUpdated`, and `FullscreenChanged`. |
| `crates/limzshell-core/src/os/taskbar.rs` | Extracted Windows Taskbar hide/show/restore (`Shell_TrayWnd` and `Shell_SecondaryTrayWnd`), `WorkAreaRegistry`, multi-monitor work area math, `taskbar-settings.json` persistence, `EVENT_OBJECT_SHOW` re-hide guard, and panic hook restore. |
| `crates/limzshell-core/src/os/fullscreen.rs` | Extracted target-monitor fullscreen classification (`QUNS_RUNNING_D3D_FULL_SCREEN` and borderless monitor-rect matching with DWM overhang rejection), 300ms exit hysteresis, and an event-driven `SetWinEventHook` foreground watcher. |
| `crates/limzshell-core/src/services/apps.rs` | Extracted top-level window enumeration (`EnumWindows` with `DWMWA_CLOAKED` filtering), MRU ordering, focus/minimize/close/launch actions, pinned app JSON persistence (`dock-pinned-apps.json`) with Windows Taskbar `.lnk` fallback, raw PNG icon extraction into `BoundedIconCache` (no Base64 on the native path), and a 120ms-debounced WinEvent watcher (`CREATE`, `DESTROY`, `NAMECHANGE`, `FOREGROUND`). |
| `crates/limzshell-core/src/services/weather.rs` | Extracted WinRT `Geolocator`, Open-Meteo geocoding and current-weather fetching, WMO weather code mapping, a 15-minute TTL cache with offline fallback, and a cancellable background watcher. |
| `crates/limzshell-core/src/services/preview.rs` | Extracted `PrintWindow` + WIC downscaling (`WindowPreviewCache` JPEG data URIs for Tauri and raw premultiplied BGRA frames via `capture_window_preview_pbgra` for native Direct2D). |

Inside `crates/limzshell-native`, device and window responsibilities are split cleanly:

| Module | Responsibility |
| :--- | :--- |
| `crates/limzshell-native/src/gpu.rs` | Holds the single shared `ID3D11Device`, `IDXGIDevice1` (`SetMaximumFrameLatency(1)`), `IDXGIDevice3`, `ID2D1Device`, `IDWriteFactory`, `IDWriteTypography` (tabular figures), `IDCompositionDevice`, and shared stroke styles. Each window creates only its own `WindowRenderSurface` (`IDXGISwapChain1`, `ID2D1DeviceContext`, `IDCompositionTarget`, `IDCompositionVisual`, and reusable `ID2D1SolidColorBrush`). Device-lost recovery increments a generation counter so both windows rebuild surfaces in sync. |
| `crates/limzshell-native/src/bridge.rs` | Shares one `CoreBridge` across both HWNDs, routing `ShellEvent` notifications via `PostMessageW`, pausing system stats polling while fullscreen-hidden, and restoring the Windows Taskbar on `Ctrl+Alt+Q`, `WM_ENDSESSION`, `WM_QUERYENDSESSION`, `Drop`, and process panic. |
| `crates/limzshell-native/src/dock_state.rs`, `dock_layout.rs`, `dock_graphics.rs`, `dock_window.rs` | Implements the Bottom Dock state machine, `WM_NCHITTEST` precision click-through (`HTTRANSPARENT` in all inter-island gaps, zero cursor polling thread), Left Island (CPU%, RAM%, Weather with offline fallback, Privacy active dot, Caffeine toggle), Center Apps Dock (pinned + running apps with raw PNG `ID2D1Bitmap1` cache, bounded eviction, vector monogram fallback, and hover preview cards), Right Island (real master volume mute/wheel control and Full-Width Bar battery/clock summary, with no Phase 3B placeholders), fullscreen slide-hide, and all 4 dock layout modes (`Floating`, `AttachedIsland` with seamless concave wings, `FullWidthBar`, and `TopFloatingSplit`). |
| `crates/limzshell-native/src/main.rs` | Runs both HWNDs in one hybrid `PeekMessageW` / `GetMessageW` loop with a single `DComp::Commit()` and single `DwmFlush()` per active frame, delayed 8000ms `IDXGIDevice3::Trim()` when both windows are idle, and synchronized hotkeys. |

## Verification gate results

All 13 verification gates ran after `. .\use-env.ps1` following the final edit and exited with code 0:

| Gate | Command | Result |
| :--- | :--- | :--- |
| 1. IPC contract sync | `npm run check:ipc` | Pass (1/1 passed, zero diff on `src/types/ipc.generated.ts`) |
| 2. Frontend lint | `npm run lint` | Pass (exit 0) |
| 3. TypeScript check | `npx tsc --noEmit` | Pass (exit 0) |
| 4. Frontend unit tests | `npm test` | Pass (124/124 passed) |
| 5. Frontend bundle | `npm run build` | Pass (exit 0) |
| 6. Tauri format | `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` | Pass (exit 0) |
| 7. Tauri clippy | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| 8. Tauri unit tests | `cargo test --manifest-path src-tauri/Cargo.toml` | Pass (82 lib + 7 watchdog passed, 1 ignored) |
| 9. Tauri binary check | `cargo check --manifest-path src-tauri/Cargo.toml --bins` | Pass (exit 0) |
| 10. Crates format | `cargo fmt --manifest-path crates/Cargo.toml -- --check` | Pass (exit 0) |
| 11. Crates clippy | `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| 12. Crates unit tests | `cargo test --manifest-path crates/Cargo.toml` | Pass (102 core + 30 native passed) |
| 13. Native release build | `cargo build --release --manifest-path crates/Cargo.toml` | Pass (exit 0) |

## Measured release metrics

Measured on Windows 11 with `crates/target/release/limzshell-native.exe` running Top Pill and Bottom Dock together:

- Binary size: `2,011,648 bytes` (`1,964.5 KB`, `1.92 MB`)
- Idle Private Working Set (`\Process(limzshell-native)\Working Set - Private`): `28.40 MB` to `28.97 MB` (within `< 32 MB` budget)
- Total `WorkingSet64` (includes shared OS, DirectX, COM, and WinRT DLLs): `98.68 MB` to `99.25 MB`
- Settled idle CPU: `0.0000s` (`0.0%` CPU) on quiet 2-second intervals (`0.0156s` during a 2s stats tick)
- Production `.unwrap()` count in `crates/limzshell-core` and `crates/limzshell-native`: `0`
- Dependency isolation: `cargo tree --manifest-path crates/Cargo.toml -p limzshell-native` returned `0` matches for `tauri`, `wry`, `tao`, `webview2`, or `ts-rs`

## Dev hotkeys

- `Ctrl+Alt+P`: Toggle Top Pill expanded panel
- `Ctrl+Alt+T`: Cycle all 5 surface themes (`Obsidian` -> `LiquidGlass` -> `DaylightGlass` -> `CyberHud` -> `WarmStudio`) across both Top Pill and Bottom Dock simultaneously
- `Ctrl+Alt+N`: Toggle Top Pill `Floating` <-> `Notch` layout
- `Ctrl+Alt+D`: Cycle all 4 Bottom Dock layout modes (`Floating` -> `AttachedIsland` -> `FullWidthBar` -> `TopFloatingSplit`)
- `Ctrl+Alt+Q`: Quit cleanly, restoring the Windows Taskbar, work areas, and cloaked flyouts

## Manual Windows 11 desktop checklist

Run `.\crates\target\release\limzshell-native.exe` on Windows 11 and check each item:

- [ ] Verify both Top Pill and Bottom Dock appear simultaneously with click-through in all gaps between the Left, Center, and Right islands.
- [ ] Press `Ctrl+Alt+D` through all 4 dock modes (`Floating`, `AttachedIsland`, `FullWidthBar`, `TopFloatingSplit`). Check that `AttachedIsland` wings meet the bottom edge with no alpha seam, and that `TopFloatingSplit` hides the standalone Top Pill while keeping the centered mini capsule clickable to expand Top Pill.
- [ ] Press `Ctrl+Alt+T` across all 5 themes (including `DaylightGlass`) and confirm both windows switch in sync with readable contrast.
- [ ] Test Left Island: confirm CPU% and RAM% update cleanly, Weather displays temperature and condition icon (or `--` when offline), Privacy dot appears when mic/cam is active, and clicking the Caffeine cup toggles Keep-Awake.
- [ ] Test Center Apps Dock: left-click pinned and running apps to launch/focus/minimize, hover running apps to verify the 180ms preview card (and instant horizontal slide when moving between running icons), middle-click a running app to close it, and right-click an icon to toggle pin/unpin.
- [ ] Test Right Island: left-click Volume to toggle mute and scroll the mouse wheel over it to step volume by 2% while triggering the Top Pill Hardware HUD. Confirm no placeholder buttons appear for WinSearch, Wi-Fi, Bluetooth, or Settings.
- [ ] Enter a fullscreen video or borderless game on the primary monitor and confirm both windows hide smoothly, then exit fullscreen and confirm both return.
- [ ] Press `Ctrl+Alt+Q` and confirm the process exits cleanly and the native Windows Taskbar is immediately restored.
