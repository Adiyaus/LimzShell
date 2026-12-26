# LimzShell v2.0 Phase 2A Top Pill report

Phase 2A brings the native Win32/Direct2D Top Pill on branch `feat/v2-phase2a-top-pill` up to feature and visual parity for the three core tabs (`Media`, `Pomodoro`, `Battery`), hover-to-expand and priority morphing, and all appearance presets in `DESIGN.md`. `src-tauri` and the React frontend remain intact with zero IPC drift. Phase 2B items (`Notifications`, `Stash/Clipboard`, `Dropzone`, `Hardware HUD`) are excluded, and no placeholder tabs or stub buttons appear in the UI.

## Architecture summary

Shared configuration and media decoding moved into `crates/limzshell-core`, while `crates/limzshell-native` stays free of `tauri`, `wry`, `tao`, `webview2`, and `ts-rs`:

| Module | Responsibility |
| :--- | :--- |
| `crates/limzshell-core/src/services/customization.rs` | Shared `shell-customization.json` path resolution (`%APPDATA%\com.limzshell.app` with `%APPDATA%\LimzShell` fallback), atomic save, corrupt/missing fallback to defaults, `75..=115` (step `5`) scale clamping, and deterministic monitor ID formatting. `src-tauri/src/commands/system/customization.rs` delegates to this module with unchanged Tauri IPC commands. |
| `crates/limzshell-core/src/services/media.rs` | Added `MediaThumbnailRgba`, `MediaSharedState::new_native_rgba(112)`, `current_thumbnail_rgba()`, and async `send_seek()` over the existing `limzshell-smtc` COM MTA worker. Native avoids Base64 encoding and decoding, while Tauri continues to receive `thumbnail_base64`. |
| `crates/limzshell-native/src/bridge.rs` | Wires `start_media_watcher` (raw RGBA art), `start_battery_watcher`, startup `ShellCustomizationConfig` loading, async seek dispatch, `WM_POWERBROADCAST` wakeup, and on-demand battery scanning through `NativeEventSink` (`PostMessageW` + `WM_APP_CORE_EVENT`). |
| `crates/limzshell-native/src/state_machine.rs` | Pure-logic priority stack (`ManualExpanded` > `PomodoroAlert` > `IncomingNotification` > `HardwareHud` > `SystemToast` > `Idle`), hover-to-expand (`200ms`) / auto-collapse (`360ms`) / click-to-pin upgrade, 3-tab cyclic switching, `resolve_idle_open_tab`, Bluetooth connected and low-battery (`<= 20%` discharging) toast detection, and size/scale/shape/Notch morph targets. |
| `crates/limzshell-native/src/pomodoro.rs` | `PomodoroEngine` (`Focus` 25m, `ShortBreak` 5m, `LongBreak` 15m every 4th focus session, Start/Pause/Reset/Skip, 1-second tick) plus an in-memory 16-bit mono PCM WAV chord synthesizer played asynchronously via WinMM `PlaySoundW(SND_MEMORY | SND_ASYNC | SND_NODEFAULT)` with `SND_PURGE` before replacing or dropping the pinned buffer. |
| `crates/limzshell-native/src/theme.rs` | Resolves `ThemePalette` across all 5 surface themes (`Obsidian`, `LiquidGlass`, `DaylightGlass`, `CyberHud`, `WarmStudio`), 5 accents (with saturated light-mode overrides in `DaylightGlass`), 3 shape profiles (`Pill`, `Squircle`, `Sharp`), and 2 border weights (`Subtle`, `Crisp`). Unit tests verify WCAG AA (`>= 4.5:1`) contrast across all 25 theme and accent pairs. |
| `crates/limzshell-native/src/layout.rs` | Taffy flexbox layouts and hit-testing for `Idle` (clock, mini album art or status dot, media title or exclusive Pomodoro badge, optional laptop battery), `Expanded` (date/time header + 3 tabs + collapse chevron + Media, Pomodoro, Battery bodies), `PomodoroAlert`, `SystemToast`, and seek-bar coordinate math. |
| `crates/limzshell-native/src/graphics.rs` | Direct2D 1.1 + DirectWrite + DirectComposition renderer. Draws Notch mode and both `20x16` cubic Bezier concave shoulder wings as one unified `ID2D1PathGeometry1` so translucent themes (`LiquidGlass`, `DaylightGlass`) have zero overlap seam. Caches album art `ID2D1Bitmap1` by track key with rounded layer clipping and drops it when no media session is active. |
| `crates/limzshell-native/src/window.rs` | Zero cursor-polling threads. Uses `WM_NCHITTEST` (keeping wing exteriors `HTTRANSPARENT`), `WM_MOUSEMOVE`, `TrackMouseEvent` -> `WM_MOUSELEAVE`, Win32 `WM_TIMER` grace delays, pointer-captured seek scrubbing, mouse wheel and arrow-key tab cycling, and an on-demand lock-free `WH_MOUSE_LL` hook active only while pinned expanded for click-outside collapse. |

## Verification gate results

All 13 commands ran after `. .\use-env.ps1` following the final edit and exited with code 0:

| Gate | Command | Result |
| :--- | :--- | :--- |
| 1. IPC contract sync | `npm run check:ipc` | Pass (1/1 passed, zero diff on `src/types/ipc.generated.ts`) |
| 2. Frontend lint | `npm run lint` | Pass (exit 0, 105 files checked) |
| 3. TypeScript check | `npx tsc --noEmit` | Pass (exit 0) |
| 4. Frontend unit tests | `npm test` | Pass (124/124 passed) |
| 5. Frontend bundle | `npm run build` | Pass (exit 0) |
| 6. Tauri format | `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` | Pass (exit 0) |
| 7. Tauri clippy | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| 8. Tauri unit tests | `cargo test --manifest-path src-tauri/Cargo.toml` | Pass (133 lib + 7 watchdog passed, 1 ignored) |
| 9. Tauri binary check | `cargo check --manifest-path src-tauri/Cargo.toml --bins` | Pass (exit 0) |
| 10. Crates format | `cargo fmt --manifest-path crates/Cargo.toml -- --check` | Pass (exit 0) |
| 11. Crates clippy | `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| 12. Crates unit tests | `cargo test --manifest-path crates/Cargo.toml` | Pass (58 core + 19 native passed) |
| 13. Native release build | `cargo build --release --manifest-path crates/Cargo.toml` | Pass (exit 0) |

## Measured release metrics

Measured on Windows 11 with `crates/target/release/limzshell-native.exe`:

- Binary size: `843,264 bytes` (`823.5 KB`, `0.80 MB`)
- Idle Private Working Set (`\Process(limzshell-native)\Working Set - Private`): `7.11 MB` to `11.86 MB` after initial startup and `IDXGIDevice3::Trim()` (budget `< 22 MB`, target `14-20 MB`)
- Total `WorkingSet64` (includes shared OS, DirectX, and WinRT DLLs): `68.24 MB` to `69.24 MB`
- Settled idle CPU: `0.0000s` (`0.0%` CPU) across steady idle intervals between the 15-second `limzshell-battery` Bluetooth poll (`~0.23s` CPU burst every 15s during WinRT/PnP device enumeration)
- Dependency isolation: `cargo tree --manifest-path crates/Cargo.toml -p limzshell-native` shows zero matches for `tauri`, `wry`, `tao`, `webview2`, or `ts-rs`

## Visual testing hotkeys

The native Top Pill binary loads your saved `shell-customization.json` on startup and registers four shortcuts for live desktop verification (`Ctrl+Alt+T` and `Ctrl+Alt+N` stay in memory and do not overwrite your saved config):

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+Alt+P` | Toggle expanded / collapsed (pinned manual state) |
| `Ctrl+Alt+T` | Cycle surface themes live (`Obsidian` -> `LiquidGlass` -> `DaylightGlass` -> `CyberHud` -> `WarmStudio`) |
| `Ctrl+Alt+N` | Toggle `Floating` <-> `Notch` mode live (moves window flush to `y = 0` with concave shoulder wings) |
| `Ctrl+Alt+Q` | Quit `limzshell-native.exe` cleanly (right-clicking the pill also exits) |

## Manual Windows 11 desktop checklist

Run `.\crates\target\release\limzshell-native.exe` on the desktop and check each item:

- [ ] Hover over the idle pill for `200ms` and confirm it expands smoothly without stealing window focus; move the cursor away and confirm it auto-collapses after `360ms`.
- [ ] Hover to expand, click the pill header or a tab to pin it open, move the cursor away and confirm it stays open, then click on the desktop or another window and confirm it collapses cleanly.
- [ ] Play a track with album art in Spotify or a browser. Confirm rounded album art appears in both the idle mini-badge and the expanded Media tab, drag the seek bar to scrub position, and test `Prev`, `Play/Pause`, and `Next`.
- [ ] Switch to the `Pomodoro` tab (via click, mouse wheel on the panel, or Left/Right arrow keys). Test `Focus 25m`, `Short 5m`, `Long 15m`, `Start/Pause`, `Reset`, and `Skip`. Confirm the idle pill shows the exclusive Pomodoro countdown badge when no media is playing, and verify the completion chime and `PomodoroAlert` morph view (`Start Break` / `Dismiss`).
- [ ] Switch to the `Battery` tab and verify laptop percentage/charging/ETA plus connected Bluetooth devices, click `Scan`, and confirm a newly connected Bluetooth audio/peripheral device triggers the 3.5-second `SystemToast`.
- [ ] Press `Ctrl+Alt+T` to inspect all 5 surface themes, checking dark readability on `Obsidian`/`LiquidGlass`/`CyberHud`/`WarmStudio` and light WCAG AA legibility on `DaylightGlass`.
- [ ] Press `Ctrl+Alt+N` to toggle `Notch` mode across both opaque (`Obsidian`) and translucent (`LiquidGlass`, `DaylightGlass`) themes; confirm the pill sits flush at `y = 0`, the concave wings join the capsule with no visible seam, and clicks outside the wings pass through to apps behind it.
- [ ] Verify Task Manager -> Details -> Memory (active private working set) stays well below `22 MB` and idle CPU drops to `0%`.
