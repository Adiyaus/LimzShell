# LimzShell v2.0 Phase 3B full shell parity report

Phase 3B finishes the native Windows 11 shell parity work on branch `feat/v2-phase3b-full-shell-parity`. All five native windows (`TopPillHost`, `BottomDockHost`, `WinSearchHost`, `AltTabSwitcherHost`, and `SettingsHost`) run inside a single `crates/limzshell-native` process on one shared Direct3D 11, Direct2D 1.1, DirectWrite, and DirectComposition device. `src-tauri` stays intact on v1.7.x with zero IPC schema drift.

## Summary of completed milestones

1. **Milestone 0 (Branch setup, discovery, and plan):** Created `feat/v2-phase3b-full-shell-parity` from clean `feat/v2-phase3a-bottom-dock`, audited `src-tauri`, `src/windows/bottom-dock`, `limzshell-core`, and `limzshell-native`, and wrote the phased plan in `docs/superpowers/plans/2026-12-26-v2-phase3b-full-shell-parity.md`.
2. **Milestone 1 (Phase 3A island morphing polish):** Replaced the detached popup cards on Left and Right Island with unified in-place spring-morphing capsules (`DockExpandMode::{LeftSystem, LeftWeather, RightControls}`). Bottom modes anchor to the dock baseline and grow upward (keeping seamless `AttachedIsland` concave wings); `TopFloatingSplit` anchors to `y = 8 DIP` and grows downward without overlapping siblings. Split Left Island clicks into CPU/RAM -> `LeftSystem` (with Top 5 process polling active only while open), Weather -> `LeftWeather` (city, large tabular temperature, vector icon, condition, and Refresh), and independent Caffeine toggle. Added resting Brightness (`+/- 5%` wheel) and compact Wi-Fi/Bluetooth indicators alongside Volume (`+/- 2%` wheel) on Right Island.
3. **Milestone 2 (Core OS services extraction):** Extracted per-app WASAPI audio mixer and global microphone mute (`services/controls/audio.rs`), WinRT/WLAN Wi-Fi and Bluetooth controls (`services/controls/connectivity.rs`), validated power actions (`services/controls/power.rs`), Start Menu / AppsFolder / Registry app indexing with fuzzy search, A-Z grouping, and shared v1.7.1 frecency stats (`services/search.rs`), MRU switcher helpers (`services/switcher.rs`), and the lock-free `WH_KEYBOARD_LL` keyboard hook (`os/keyboard_hook.rs`) into `crates/limzshell-core`. Converted `src-tauri/src/commands/controls/audio.rs` and `connectivity.rs` into thin Tauri adapters (`-1,387` lines removed from `src-tauri`).
4. **Milestone 3 (Full Right Island Control Center):** Built the complete in-place morphing Control Center inside `RightControls`: Wi-Fi and Bluetooth split radio/list toggles, Global Mic Mute toggle, Settings gear button, Master Volume and Display Brightness sliders (`SetCapture` 1:1 drag), scrollable Per-App WASAPI Mixer (1500ms timer active only while open), semantic Power Menu (`Lock`, `Sleep`, `Restart`, `Shut Down` with two-step inline confirmation for destructive actions), and inline `WifiList` / `BluetoothList` sub-views with `<- Back` navigation.
5. **Milestone 4 (`WinSearchHost` & `AltTabSwitcherHost`):** Added `win_search.rs` (IME-safe `WM_CHAR` / `WM_KEYDOWN` input, caret blink timer active only while visible, 5-column Frequent Apps grid, scrollable All Apps A-Z with interactive right-edge A-Z jump rail, real-time fuzzy search, semantic Power footer, and `WA_INACTIVE` / `Esc` -> `SW_HIDE` with foreground restore) and `alt_tab.rs` (MRU horizontal cards with async `ID2D1Bitmap1` live thumbnails, spring selection highlight, click or Alt-release commit, `Esc` cancel, and immediate drop of all preview bitmaps on `SW_HIDE`).
6. **Milestone 5 (`SettingsHost`):** Added `settings_window.rs` with three tabs (`Appearance`, `Layout & Scaling`, `Behavior & Shell`), draggable titlebar (`HTCAPTION`), `Esc`/close -> `SW_HIDE`, atomic config persistence, and real-time broadcast across all five HWNDs, work-area reservation, flyout cloak, and keyboard hook flags.
7. **Milestone 6 (Audit, 13-gate check, and metrics):** Verified zero `tauri`/`wry`/`tao`/`webview2`/`ts-rs` dependencies in `limzshell-native`, zero `.unwrap()` in production code, zero em dashes, WCAG AA contrast across all five themes including `DaylightGlass`, all 13 verification gates passing, and release memory within budget.

## Hotkeys and shell shortcuts

- `Win` (solo tap, when Win interception is enabled): Toggle `WinSearchHost` without breaking `Win+D`, `Win+L`, `Win+Shift+S`, `Win+E`, or `Win+Tab`
- `Alt+Tab` / `Alt+Shift+Tab` (when Alt+Tab interception is enabled): Step through MRU windows in `AltTabSwitcherHost`, release `Alt` to focus, or press `Esc` to cancel
- `Ctrl+Alt+P`: Toggle Top Pill expanded panel
- `Ctrl+Alt+T`: Cycle all 5 surface themes (`Obsidian` -> `LiquidGlass` -> `DaylightGlass` -> `CyberHud` -> `WarmStudio`) across all 5 native windows
- `Ctrl+Alt+N`: Toggle Top Pill `Floating` <-> `Notch` layout
- `Ctrl+Alt+D`: Cycle all 4 Bottom Dock layout modes (`Floating` -> `AttachedIsland` -> `FullWidthBar` -> `TopFloatingSplit`)
- `Ctrl+Alt+S`: Toggle `WinSearchHost` (fallback shortcut)
- `Ctrl+Alt+,`: Toggle `SettingsHost`
- `Ctrl+Alt+Q`: Quit cleanly, unhooking `WH_KEYBOARD_LL` and restoring the Windows Taskbar, work areas, and cloaked flyouts

## Verification gate results (13 / 13 passed)

All 13 commands ran after `. .\use-env.ps1` following the final edit and exited with code 0:

| Gate | Command | Result |
| :--- | :--- | :--- |
| 1. IPC contract sync | `npm run check:ipc` | Pass (1/1 passed, zero diff on `src/types/ipc.generated.ts`) |
| 2. Frontend lint | `npm run lint` | Pass (exit 0) |
| 3. TypeScript check | `npx tsc --noEmit` | Pass (exit 0) |
| 4. Frontend unit tests | `npm test` | Pass (124/124 passed) |
| 5. Frontend bundle | `npm run build` | Pass (exit 0) |
| 6. Tauri format | `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` | Pass (exit 0) |
| 7. Tauri clippy | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| 8. Tauri unit tests | `cargo test --manifest-path src-tauri/Cargo.toml` | Pass (76 lib + 7 watchdog passed, 1 ignored) |
| 9. Tauri binary check | `cargo check --manifest-path src-tauri/Cargo.toml --bins` | Pass (exit 0) |
| 10. Crates format | `cargo fmt --manifest-path crates/Cargo.toml -- --check` | Pass (exit 0) |
| 11. Crates clippy | `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| 12. Crates unit tests | `cargo test --manifest-path crates/Cargo.toml` | Pass (111 core + 35 native passed) |
| 13. Native release build | `cargo build --release --manifest-path crates/Cargo.toml` | Pass (exit 0) |

## Measured release metrics

Measured on Windows 11 with `crates/target/release/limzshell-native.exe` hosting all five windows on one `SharedGraphicsDevice`:

- Binary size: `2,644,992 bytes` (`2,583.0 KB`, `2.52 MB`)
- Idle Private Working Set (`\Process(limzshell-native)\Working Set - Private`): `29.53 MB` to `29.66 MB` (target `26-35 MB`, budget `< 38 MB`)
- Total `WorkingSet64` (includes shared OS, DirectX, COM, and WinRT DLLs): `101.51 MB` to `101.62 MB`
- Settled idle CPU delta per 2s window (including the 2s `sysinfo` stats tick): `0.0312s` to `0.0469s` (~`0.1%` across cores, `0.0%` between ticks)
- Production `.unwrap()` count in `crates/limzshell-core` and `crates/limzshell-native`: `0`
- Dependency isolation (`cargo tree --manifest-path crates/Cargo.toml -p limzshell-native`): `0` matches for `tauri`, `wry`, `tao`, `webview2`, or `ts-rs`

## Manual Windows 11 desktop test checklist

Run `.\crates\target\release\limzshell-native.exe` on Windows 11 and check each item:

- [ ] Click Left Island CPU/RAM to verify smooth in-place morph into `LeftSystem` (CPU/RAM bars, Top 5 processes, Privacy Mic/Cam, Caffeine toggle), then click Weather to verify in-place morph into `LeftWeather` (city, large tabular temperature, condition, Refresh button).
- [ ] Scroll mouse wheel over resting Right Island Volume (`+/- 2%`) and Brightness (`+/- 5%`) and confirm Top Pill Hardware HUD responds without expanding the island.
- [ ] Click Right Island to morph in-place into full Control Center. Test Wi-Fi/Bluetooth toggle pills, inline Wi-Fi/Bluetooth sub-views (`<- Back` and `Scan`), Global Mic Mute, Master Volume and Brightness sliders, Per-App WASAPI Mixer sliders/mute, and two-step confirm on `Restart` / `Shut Down`.
- [ ] Press `Win` (or `Ctrl+Alt+S`) to open `WinSearchHost`. Check the 5-column Frequent Apps grid, A-Z scroll and right-edge Jump Rail, typing/backspace/IME fuzzy search, launching an app with `Enter`, and closing with `Esc` or clicking outside. Confirm `Win+D`, `Win+E`, and `Win+Shift+S` still work normally.
- [ ] Press `Alt+Tab` and `Alt+Shift+Tab` to open `AltTabSwitcherHost`, verify live thumbnails and spring selection highlight, release `Alt` to switch window, and test `Esc` cancel.
- [ ] Open `SettingsHost` from the Control Center gear button or `Ctrl+Alt+,`. Drag the window by its header, switch across all 3 tabs (`Appearance`, `Layout & Scaling`, `Behavior & Shell`), change themes/layouts/scales/toggles, and confirm live updates across all 5 windows without restarting.
- [ ] Press `Ctrl+Alt+Q` and confirm `limzshell-native.exe` exits cleanly with the native Windows Taskbar and keyboard shortcuts immediately restored.
