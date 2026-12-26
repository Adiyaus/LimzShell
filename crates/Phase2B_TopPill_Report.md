# LimzShell v2.0 Phase 2B Top Pill report

Phase 2B completes Top Pill feature parity on branch `feat/v2-phase2b-top-pill-feeds` in `crates/limzshell-native`. All five tabs (`Media`, `Pomodoro`, `Stash`, `Battery`, `Notifications`), incoming notification banners, volume and brightness hardware HUDs, native Windows OSD and toast cloaking, event-driven clipboard history with password manager privacy guards, and OLE file drag-and-drop with Smart Dropzone actions now run natively in Win32 and Direct2D 1.1. `src-tauri` delegates those services to `limzshell-core` with unchanged Tauri IPC contracts.

## Extracted core modules and native wiring

Shared OS watchers and file actions moved into `crates/limzshell-core`, while `crates/limzshell-native` stays free of `tauri`, `wry`, `tao`, `webview2`, and `ts-rs`:

| Module | Responsibility |
| :--- | :--- |
| `crates/limzshell-core/src/events.rs` | Extended `ShellEvent` with `NotificationsUpdated`, `IncomingNotification`, `StashUpdated`, `ClipboardUpdated`, and `HardwareHudUpdated` (`HardwareHudKind`, `HardwareHudEvent`). |
| `crates/limzshell-core/src/os/flyout_cloak/` | Moved native Windows toast and hardware OSD suppression (`SetWinEventHook` + `RectBounds` classifier + restore state) to `limzshell-core`. `src-tauri/src/os/flyout_cloak/mod.rs` re-exports this module directly. |
| `crates/limzshell-core/src/services/notifications.rs` | Moved WinRT `UserNotificationListener` + `wpndatabase.db` reader (`FindFirstChangeNotificationW`), dedup/filtering, DND, and `NotificationAccessStatus` probing into `limzshell-core`. `src-tauri/src/commands/notifications.rs` is now a thin Tauri adapter. |
| `crates/limzshell-core/src/services/stash.rs` | Moved event-driven `HWND_MESSAGE` + `AddClipboardFormatListener` (`WM_CLIPBOARDUPDATE`) watcher, password manager privacy guard (`ExcludeClipboardContentFromMonitorProcessing` and `CanIncludeInClipboardHistory == 0`), bounded LRU with pin retention, and stash validation into `limzshell-core`. Native disables Base64 thumbnail generation to keep memory low. |
| `crates/limzshell-core/src/services/dropzone.rs` | Moved safe local path validation, zip-slip protection, collision-safe zip archiving, WIC image conversion, and Explorer reveal (`SHOpenFolderAndSelectItems`) into `limzshell-core`. `src-tauri/src/commands/dropzone.rs` delegates via `spawn_blocking`. |
| `crates/limzshell-core/src/services/hud.rs` | Extracted master volume/mute control, event-driven WASAPI `IAudioEndpointVolumeCallback` + `IMMNotificationClient`, and WMI `WmiMonitorBrightnessEvent` / DXVA2 brightness support into `limzshell-core`. Per-app mixer, Wi-Fi, Bluetooth, and mic commands stay in `src-tauri` for Phase 3B. |
| `crates/limzshell-native/src/drop_target.rs` | Implements Win32 OLE `IDropTarget` (`OleInitialize` + `RegisterDragDrop`, cleaned up via `RevokeDragDrop` + `OleUninitialize`), accepting `CF_HDROP` drags without stealing focus and posting `WM_APP_DROP_EVENT` on enter, leave, and drop. |
| `crates/limzshell-native/src/bridge.rs` | Wires `notifications`, `stash`, `clipboard`, `dropzone`, `hud`, and `flyout_cloak` to `NativeEventSink` (`PostMessageW` -> `WM_APP_CORE_EVENT`), honoring `suppress_native_toasts` and `hardware_hud_enabled`, with clean shutdown teardown. |
| `crates/limzshell-native/src/state_machine.rs` | Activates all 5 tabs (`Media`, `Pomodoro`, `Stash`, `Battery`, `Notifications`), `StashFilter` (`All`, `Clipboard`, `Files`), `DragOverActive`, Priority 3 `IncomingNotification` (DND-aware), and Priority 4 `HardwareHud` (`1800ms` resettable timer). |
| `crates/limzshell-native/src/layout.rs`, `graphics.rs`, `window.rs` | Renders the 5-tab icon-first header with active label pill and unread dot, idle unread/DND mini indicator, scrollable `Notifications` and `Stash` tabs with thin scrollbars and Dropzone quick actions (`Zip`, `PNG`, `Show`), `DragOverActive` dashed overlay, `IncomingNotification` banner, and `HardwareHud` capsule across all 5 themes and 3 size presets. Wheel scrolling over lists scrolls items without switching tabs. |

## Verification gate results

All 13 gates ran after `. .\use-env.ps1` following the final edit and exited with code 0:

| Gate | Command | Result |
| :--- | :--- | :--- |
| 1. IPC contract sync | `npm run check:ipc` | Pass (1/1 passed, zero diff on `src/types/ipc.generated.ts`) |
| 2. Frontend lint | `npm run lint` | Pass (exit 0) |
| 3. TypeScript check | `npx tsc --noEmit` | Pass (exit 0) |
| 4. Frontend unit tests | `npm test` | Pass (exit 0) |
| 5. Frontend bundle | `npm run build` | Pass (exit 0) |
| 6. Tauri format | `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check` | Pass (exit 0) |
| 7. Tauri clippy | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| 8. Tauri unit tests | `cargo test --manifest-path src-tauri/Cargo.toml` | Pass (105 lib + 7 watchdog passed, 1 ignored) |
| 9. Tauri binary check | `cargo check --manifest-path src-tauri/Cargo.toml --bins` | Pass (exit 0) |
| 10. Crates format | `cargo fmt --manifest-path crates/Cargo.toml -- --check` | Pass (exit 0) |
| 11. Crates clippy | `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| 12. Crates unit tests | `cargo test --manifest-path crates/Cargo.toml` | Pass (87 core + 20 native passed) |
| 13. Native release build | `cargo build --release --manifest-path crates/Cargo.toml` | Pass (exit 0) |

## Measured release metrics

Measured on Windows 11 with `crates/target/release/limzshell-native.exe`:

- Binary size: `1,435,648 bytes` (`1,402.0 KB`, `1.37 MB`)
- Idle Private Working Set (`\Process(limzshell-native)\Working Set - Private`): `18.72 MB` to `18.94 MB` (budget `< 24 MB`, optimal target `15-22 MB`)
- Total `WorkingSet64` (includes shared OS, DirectX, COM, and WinRT DLLs): `71.86 MB` to `72.07 MB`
- Settled idle CPU: `0.0000s` (`0.0%` CPU) across quiet 2-second intervals (`0.0156s` during a periodic notification watcher wake)
- Dependency isolation: `cargo tree --manifest-path crates/Cargo.toml -p limzshell-native` returned `0` matches for `tauri`, `wry`, `tao`, `webview2`, or `ts-rs`

## Manual Windows 11 desktop checklist

Run `.\crates\target\release\limzshell-native.exe` on the desktop and check each item:

- [ ] Press hardware volume up, volume down, mute, and brightness keys. Confirm the Top Pill morphs into the `HardwareHud` capsule (`~1800ms`, timer resets on repeated presses) with vector icon, smooth bar, and tabular percentage, while native Windows OSD stays suppressed.
- [ ] Trigger a Windows toast notification. Confirm the pill morphs into the `IncomingNotification` banner, clicking `x` dismisses it, clicking the banner opens the `Notifications` tab, and enabling `DND` suppresses incoming banners while showing the amber moon indicator in the idle pill.
- [ ] In the `Notifications` tab, verify mouse wheel scrolling over the list scrolls items without switching tabs, wheel over the header bar switches tabs, and `Clear All` clears the feed.
- [ ] Copy plain text and an image to the clipboard, then open the `Stash` tab. Confirm items appear immediately via `WM_CLIPBOARDUPDATE`, test `Pin`/`Unpin`, click a row to copy it back, and test `All` / `Clipboard` / `Files` filters and `Clear`.
- [ ] Copy a password from a password manager (Bitwarden, 1Password, KeePass, or Windows Credential Manager) that sets `ExcludeClipboardContentFromMonitorProcessing` or `CanIncludeInClipboardHistory = 0`, and confirm it is not recorded in clipboard history.
- [ ] Drag a file or PNG/JPEG image from Windows Explorer over the Top Pill. Confirm it morphs into the dashed `DragOverActive` dropzone without stealing focus, dropping opens the `Stash` tab with the file staged, and test `Zip`, `PNG` (on images), and `Show` (Reveal in Explorer).
- [ ] Press `Ctrl+Alt+T` across all 5 themes (`Obsidian`, `LiquidGlass`, `DaylightGlass`, `CyberHud`, `WarmStudio`) and `Ctrl+Alt+N` (`Floating` <-> `Notch`) to verify 5-tab header alignment, unread badge dot, and WCAG AA legibility.
- [ ] Press `Ctrl+Alt+Q` (or right-click the pill) and confirm `limzshell-native.exe` exits cleanly and restores any cloaked Windows flyouts.
