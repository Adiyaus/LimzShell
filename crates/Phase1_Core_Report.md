# LimzShell v2.0 Phase 1 core workspace report

This report summarizes the Phase 1 workspace foundation on branch `feat/v2-phase1-core`. `crates/Cargo.toml` defines a standalone Cargo workspace (`limzshell-core` and `limzshell-native`) while `src-tauri/Cargo.toml` pulls `limzshell-core` via path dependency with `features = ["ts-export"]`. `src-tauri/target/`, `package.json`, `.github/` workflows, and `src/types/ipc.generated.ts` remain unchanged.

## Workspace layout and dependency isolation

`crates/Cargo.toml` uses Cargo resolver 2 and shares pinned versions for `windows` (`0.58`), `windows-core` (`0.58`), `serde`, `serde_json`, `tokio`, `tracing`, and `taffy` (`0.7`).

- `crates/limzshell-core` contains zero `tauri`, `wry`, `tao`, or `webview2` dependencies. `ts-rs` sits behind the optional `ts-export` feature, which only `src-tauri` enables.
- `crates/limzshell-native` replaces `crates/limzshell-native-poc` (deleted to avoid duplicate code) and links `limzshell-core` with default features. `cargo tree -p limzshell-native` confirms neither `ts-rs` nor any Tauri crate enters the native dependency graph.
- Both `limzshell-core` and `limzshell-native` enforce `#![cfg_attr(not(test), deny(clippy::unwrap_used))]`.

## Extracted vs deferred modules

Only clean foundation modules moved in Phase 1. Shell-specific windowing, hooks, and Tauri-coupled commands stay in `src-tauri` for Phase 2 and Phase 3.

| Domain | Status in Phase 1 | Location and notes |
| :--- | :--- | :--- |
| IPC models (`appearance`, `controls`, `dock`, `media`, `search`, `stash`, `system`) | Extracted | `crates/limzshell-core/src/models/`, re-exported in `src-tauri/src/models/mod.rs` with 100% identical `ts-rs` output |
| Event bus (`ShellEvent`, `ShellEventSink`) | Extracted | `crates/limzshell-core/src/events.rs`; consumed by `TauriEventSink` in `src-tauri` and `NativeEventSink` (`WM_APP_CORE_EVENT`) in `limzshell-native` |
| Lean Tokio runtime (`build_lean_tokio_runtime`) | Extracted | `crates/limzshell-core/src/runtime.rs` (`2` worker threads, `4` max blocking threads) |
| WIC imaging (`os/wic.rs`) | Extracted | Added raw PNG bytes (`image_bytes_to_png_bytes`, `hicon_to_png_bytes`, `hbitmap_to_png_bytes_with_factory`) and RGBA decode (`image_bytes_to_rgba`) alongside Base64 helpers |
| Logging and diagnostics (`os/diagnostics.rs`) | Extracted | Rolling file logging, boot timing, OS version lookup, and redaction in core; `get_diagnostics_report` Tauri command remains thin in `src-tauri` |
| Keep-awake (`os/caffeine.rs`) | Extracted | Dedicated single-thread Win32 `SetThreadExecutionState` worker emitting `ShellEvent::CaffeineUpdated` |
| Passive privacy monitor (`os/privacy.rs`) | Extracted | Registry-only `CapabilityAccessManager` monitor emitting `ShellEvent::PrivacyUpdated`, with `mic_muted` callback injected from `src-tauri` |
| WinRT SMTC media (`services/media.rs`) | Extracted | Shared single-thread COM MTA SMTC watcher, 2-shot delayed resync, transport controls, and fixed AUMID resolver (`PKEY_ItemNameDisplay` Shell lookup + `"Web Browser"` fallback for raw hex hashes such as `F0DC299D809B9C88`) |
| Multi-device battery (`services/battery.rs`) | Extracted | Laptop `GetSystemPowerStatus`, PnP SetupDi, WinRT Bluetooth status, and BLE GATT polling with `ShellEvent::BatteryUpdated` |
| System metrics (`services/stats.rs`) | Extracted | Lazy `sysinfo` CPU/RAM sampler with 10s idle `proc_sys` release cooldown and app usage aggregation; Win32 window enumeration stays in `src-tauri` |
| Icon LRU cache (`services/icon_cache.rs`) | Extracted | `BoundedIconCache` now stores raw compressed PNG bytes (`Option<Vec<u8>>`) and encodes Base64 data URIs on demand for Tauri IPC |
| Taskbar, WindowPos, Hooks, Fullscreen, FlyoutCloak | Deferred (Phase 2) | Remaining in `src-tauri/src/os/` |
| Search indexer, Stash, Dropzone, Preview, Controls, Notifications, Weather, Updater | Deferred (Phase 2/3) | Remaining in `src-tauri/src/commands/` |

## Core RAM diet and measured release metrics

Three memory reductions landed in Phase 1:

1. `build_lean_tokio_runtime()` caps async pools at `2` workers and `4` blocking threads instead of scaling worker count to logical CPU cores.
2. `BoundedIconCache` stores compressed PNG `Vec<u8>` bytes instead of Base64 strings, cutting per-entry icon cache memory by roughly 33% in `src-tauri` while removing Base64 overhead for future native icon rendering. `win32_icons.rs` and `indexer.rs` extract raw PNG bytes directly into the cache.
3. `limzshell-native` calls `IDXGIDevice3::Trim()` once after spring animations settle into idle before blocking on `GetMessageW`, keeping GPU driver staging residency low without stalling active morph frames.

Measured on Windows 11 using `crates/target/release/limzshell-native.exe` after wiring `limzshell-core`:

- Binary path: `crates/target/release/limzshell-native.exe`
- Binary size: `550,400 bytes` (`537.5 KB`, `0.52 MB`), up `56.8 KB` from the standalone Phase 0 PoC (`493,568 bytes`)
- Idle Private Working Set (`\Process(limzshell-native)\Working Set - Private`): `13.34 MB` (budget `< 18 MB`, compared with `13.27 MB` in Phase 0)
- Total `WorkingSet64` (includes shared OS and GPU driver DLLs): `52.94 MB`
- Idle CPU delta across a settled 2-second idle window: `0.0000s` (`0.0%` CPU)

Note on `src-tauri`: `sysinfo`, `base64`, `tracing-subscriber`, and `tracing-appender` were removed as direct dependencies from `src-tauri/Cargo.toml` because they now compile once inside `limzshell-core`. Live runtime RAM of the Tauri build was not measured in this run; the ~33% icon cache reduction applies directly to cached dock and launcher icons at runtime.

## Verification gate results

All 13 commands ran after `. .\use-env.ps1` following the final edit and exited with code 0:

| Check | Command | Result |
| :--- | :--- | :--- |
| IPC contract sync | `npm run check:ipc` | Pass (1/1 passed, zero diff on `ipc.generated.ts`) |
| Frontend lint | `npm run lint` | Pass (exit 0, 105 files checked) |
| TypeScript check | `npx tsc --noEmit` | Pass (exit 0) |
| Frontend unit tests | `npm test` | Pass (124/124 passed) |
| Frontend bundle | `npm run build` | Pass (exit 0) |
| Tauri format | `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` | Pass (exit 0) |
| Tauri clippy | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| Tauri unit tests | `cargo test --manifest-path src-tauri/Cargo.toml` | Pass (133 lib + 7 watchdog passed, 1 ignored) |
| Tauri binary check | `cargo check --manifest-path src-tauri/Cargo.toml --bins` | Pass (exit 0) |
| Crates format | `cargo fmt --manifest-path crates/Cargo.toml -- --check` | Pass (exit 0) |
| Crates clippy | `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| Crates unit tests | `cargo test --manifest-path crates/Cargo.toml` | Pass (52 core + 12 native passed) |
| Native release build | `cargo build --release --manifest-path crates/Cargo.toml` | Pass (exit 0) |

## Manual test checklist

Run these checks on your Windows 11 desktop to confirm visual and runtime behavior end to end:

- [ ] Launch `.\crates\target\release\limzshell-native.exe` and play media in a browser with a hash AUMID (such as Zen, Firefox, or Brave) or Spotify. Expand the pill and confirm the source badge displays the friendly app name (or `Web Browser`), never a raw hex string like `F0DC299D809B...`.
- [ ] Click `Prev`, `Play/Pause`, and `Next` while another window holds focus. Confirm playback responds without stealing window focus.
- [ ] Expand and collapse the pill several times, wait 5 seconds idle, and confirm Task Manager -> Details -> Memory (active private working set) stays under `18 MB` and CPU drops to `0%`.
- [ ] Launch the Tauri v1.7.1 dev or release build and confirm Media, Battery, Caffeine, Privacy indicators, System Monitor, and Dock/Search icons work with no regressions.
