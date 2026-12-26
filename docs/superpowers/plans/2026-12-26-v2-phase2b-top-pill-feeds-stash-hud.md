# LimzShell v2.0 Phase 2B: Top Pill Feeds, Stash, Dropzone & Hardware HUD Plan

> **For agentic workers:** Execute task-by-task with `ponytail` (`full`), `test-driven-development`, `executing-plans`, `systematic-debugging`, `antislop` + `antislop-ui` + `antislop-code` + `anti-slop-design`, `ponytail-review`, `verification-before-completion`, and `humanizer`. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Deliver 100% Top Pill feature parity in `crates/limzshell-native` (`Notifications`, `Stash & Clipboard`, `Smart Dropzone` with native OLE `IDropTarget`, and `Hardware HUD` with `flyout_cloak`) while keeping `src-tauri` 100% behavior/IPC identical and staying under `24 MB` idle Private Working Set with `0.0%` settled idle CPU.

**Architecture:** Extract `flyout_cloak`, `notifications`, `stash` (including event-driven `WM_CLIPBOARDUPDATE` + password manager privacy guard), `dropzone`, and event-driven WASAPI volume + WMI brightness HUD watchers into `crates/limzshell-core` over `Arc<dyn ShellEventSink>`, turning `src-tauri` modules into thin Tauri IPC adapters. Wire `limzshell-native` via `CoreBridge`, expand `TopPillStateMachine` to all 5 tabs plus `IncomingNotification`, `HardwareHud`, and `DragOverActive`, register a Win32 OLE `IDropTarget`, and render all 5 tabs and morph capsules in Direct2D 1.1 across all 5 themes and 3 size presets.

**Tech Stack:** Rust 2021, `windows` 0.58 (`Win32`, `WinRT`, `OLE`, `WASAPI`, `WMI`, `Direct2D 1.1`, `DirectWrite`, `DirectComposition`), `taffy` 0.7, `zip` 2 (deflate).

**Spec:** User Phase 2B prompt, `AGENTS.md`, `DESIGN.md`, and `crates/Phase2A_TopPill_Report.md`.

## Global Constraints

- Branch: `feat/v2-phase2b-top-pill-feeds` created from clean `feat/v2-phase2a-top-pill`. Do not auto-commit.
- Zero `tauri`, `wry`, `tao`, `webview2`, or `ts-rs` dependencies in `limzshell-native`; zero `tauri` in `limzshell-core`.
- `npm run check:ipc` must exit 0 with zero diff on `src/types/ipc.generated.ts`.
- Zero `.unwrap()` in non-test production code across `limzshell-core`, `limzshell-native`, and `src-tauri`.
- 100% event-driven watchers: `AddClipboardFormatListener` + `WM_CLIPBOARDUPDATE` for clipboard, WASAPI `IAudioEndpointVolumeCallback` for volume, WMI `WmiMonitorBrightnessEvent` for brightness, Win32 OLE `RegisterDragDrop` + `IDropTarget` for file drag-and-drop.
- Native release binary stays `< 24 MB` Private Working Set at idle (target `15-22 MB`) and `0.0%` settled idle CPU.
- Use `->` arrows and zero em dash characters (`R-02`) across docs, comments, and UI copy.

## Review Focus

1. **OLE `IDropTarget` + `DragOver` with `WS_EX_NOACTIVATE`:** Dragging files from Explorer over the pill must accept `CF_HDROP`, trigger `DragOverActive` morph without stealing focus, and clean up with `RevokeDragDrop` + `OleUninitialize` on destroy.
2. **Clipboard privacy guard & memory bounds:** `ExcludeClipboardContentFromMonitorProcessing` and `CanIncludeInClipboardHistory == 0` must block capture; image DIB cache stays bounded and evicted on delete/cap/clear.
3. **Priority stack preemption:** `ManualExpanded` > `PomodoroAlert` > `IncomingNotification` > `HardwareHud` > `SystemToast` > `Idle`, with `DragOverActive` morphing over idle/toast/HUD, DND suppressing `IncomingNotification`, and repeated volume/brightness events resetting the `1800ms` HUD timer.
4. **5-tab header & 5-theme WCAG AA legibility:** All 5 tabs (`Media`, `Pomodoro`, `Stash`, `Battery`, `Notifications`) must fit cleanly without clipping at `compact`/`default`/`large` and pass WCAG AA (`>= 4.5:1`) in all 5 themes including `DaylightGlass`.
5. **Scroll ergonomics:** `WM_MOUSEWHEEL` over the `Notifications` or `Stash` scrollable list scrolls the list without switching tabs; wheel over the header bar switches tabs.

---

### Task 1: Core Events & `os/flyout_cloak` Extraction (`limzshell-core`)

**Files:**
- Modify: `crates/limzshell-core/Cargo.toml`
- Modify: `crates/limzshell-core/src/events.rs`
- Create: `crates/limzshell-core/src/os/flyout_cloak/mod.rs`, `matcher.rs`, `hook.rs`
- Modify: `crates/limzshell-core/src/os/mod.rs`
- Modify: `src-tauri/src/os/flyout_cloak/mod.rs` (thin re-export from `limzshell_core::os::flyout_cloak`), `src-tauri/src/os/fullscreen.rs` (reuse `RectBounds`)

**Interfaces:**
- Produces: `ShellEvent::{NotificationsUpdated(NotificationsState), IncomingNotification(ShellNotification), StashUpdated(Vec<StashItem>), ClipboardUpdated(Vec<ClipboardItem>), HardwareHudUpdated(HardwareHudEvent)}`, `HardwareHudEvent { kind: HardwareHudKind, level: u8, muted: bool }`, and `limzshell_core::os::flyout_cloak::{RectBounds, start_flyout_cloak_watcher, stop_flyout_cloak_watcher, set_toast_suppression_enabled, set_hardware_osd_suppression_enabled, set_emergency_restored, set_fullscreen_active, record_hardware_osd_trigger, record_hardware_osd_trigger_lock_free, record_toast_arrived_trigger, restore_all_cloaked_windows, cloaked_flyout_state_path}`.

- [x] **Step 1:** Add `zip` and required `windows` features (`implement`, `UI_Notifications`, `UI_Notifications_Management`, `Win32_Devices_Display`, `Win32_Graphics_Dwm`, `Win32_Media_Audio`, `Win32_Media_Audio_Endpoints`, `Win32_Storage_FileSystem`, `Win32_System_DataExchange`, `Win32_System_LibraryLoader`, `Win32_System_Ole`, `Win32_System_Threading`, `Win32_System_Wmi`, `Win32_UI_Accessibility`, `Win32_UI_Shell_Common`) to `crates/limzshell-core/Cargo.toml`.
- [x] **Step 2:** Extend `ShellEvent` and add unit tests in `crates/limzshell-core/src/events.rs`.
- [x] **Step 3:** Move `flyout_cloak` (`matcher.rs` + `hook.rs` + `RectBounds`) to `crates/limzshell-core/src/os/flyout_cloak/` and re-export from `src-tauri/src/os/flyout_cloak/mod.rs`.
- [x] **Step 4:** Verify with `cargo test --manifest-path crates/Cargo.toml` and `cargo check --manifest-path src-tauri/Cargo.toml`.

---

### Task 2: Extract `notifications`, `stash`, `dropzone`, and `hud` Services to `limzshell-core`

**Files:**
- Create: `crates/limzshell-core/src/services/notifications.rs`
- Create: `crates/limzshell-core/src/services/stash.rs`
- Create: `crates/limzshell-core/src/services/dropzone.rs`
- Create: `crates/limzshell-core/src/services/hud.rs`
- Modify: `crates/limzshell-core/src/services/mod.rs`
- Modify: `src-tauri/src/os/mod.rs`, `src-tauri/src/commands/notifications.rs`, `src-tauri/src/commands/stash.rs`, `src-tauri/src/commands/dropzone.rs`, `src-tauri/src/commands/controls/mod.rs`, `src-tauri/src/commands/controls/audio.rs`, `src-tauri/src/commands/controls/brightness.rs`

**Interfaces:**
- Produces:
  - `services::notifications`: `NotificationsSharedState`, `NotificationPermissionStatus`, `query_notification_permission()`, `start_notification_watcher(Arc<NotificationsSharedState>, Arc<dyn ShellEventSink>)`, `stop_notification_watcher()`, `refresh_notifications()`, `push_shell_notification()`, `dismiss_notification()`, `clear_all_notifications()`, `mark_notifications_read()`, `set_dnd_enabled()`.
  - `services::stash`: `StashSharedState`, `ClipboardSharedState`, `start_clipboard_watcher(Arc<ClipboardSharedState>, Arc<dyn ShellEventSink>)`, `stop_clipboard_watcher()`, stash & clipboard CRUD/pin/copy-back helpers, privacy guard (`should_exclude_clipboard_for_privacy`, `decode_clipboard_privacy_dword`).
  - `services::dropzone`: `zip_files_blocking`, `process_images_blocking`, `reveal_path_blocking`, `validate_local_dropzone_path`, `sanitize_zip_entry_name`, `collision_safe_output_path`.
  - `services::hud`: `read_volume_and_mute`, `read_brightness`, `set_wmi_brightness`, `set_dxva2_brightness`, `start_hud_watchers(Arc<dyn ShellEventSink>)`, `stop_hud_watchers()`, `format_hud_label`.

- [x] **Step 1:** Implement `services/notifications.rs` in `limzshell-core` with unit tests for XML parsing, dedup, filtering, DND, and permission status.
- [x] **Step 2:** Implement `services/stash.rs` in `limzshell-core` with event-driven `WM_CLIPBOARDUPDATE`, privacy guard, bounded LRU + pin retention, copy-back, and unit tests.
- [x] **Step 3:** Implement `services/dropzone.rs` in `limzshell-core` with safe path validation, zip-slip protection, WIC image conversion, Explorer reveal, and unit tests.
- [x] **Step 4:** Implement `services/hud.rs` in `limzshell-core` with event-driven WASAPI `IAudioEndpointVolumeCallback` + `IMMNotificationClient` and WMI `WmiMonitorBrightnessEvent`, plus unit tests.
- [x] **Step 5:** Convert `src-tauri` modules (`notifications.rs`, `stash.rs`, `dropzone.rs`, `controls/audio.rs`, `controls/brightness.rs`, `os/mod.rs`) to thin adapters calling `limzshell-core` with 100% identical Tauri IPC events and signatures.
- [x] **Step 6:** Verify both `cargo test --manifest-path crates/Cargo.toml` and `cargo test --manifest-path src-tauri/Cargo.toml`.

---

### Task 3: Wire Native Bridge, Full 5-Tab State Machine & OLE `IDropTarget` (`limzshell-native`)

**Files:**
- Modify: `crates/limzshell-native/Cargo.toml` (add `implement`, `Win32_System_Ole`, `Win32_UI_Shell`)
- Create: `crates/limzshell-native/src/drop_target.rs`
- Modify: `crates/limzshell-native/src/bridge.rs`
- Modify: `crates/limzshell-native/src/state_machine.rs`
- Modify: `crates/limzshell-native/src/main.rs`

**Interfaces:**
- Produces:
  - `drop_target::register_drop_target(hwnd, tx_or_hwnd)` and `unregister_drop_target(hwnd)` using `OleInitialize` + `RegisterDragDrop` / `RevokeDragDrop` + `OleUninitialize`, extracting `CF_HDROP` paths on `Drop` and posting `WM_APP_DROP_EVENT`.
  - `state_machine::ActiveTab::{Media, Pomodoro, Stash, Battery, Notifications}`, `TopPillMode::{DragOverActive, ManualExpanded, PomodoroAlert, IncomingNotification, HardwareHud, SystemToast, Idle}`, `HardwareHudPayload`, `StashFilter::{All, Clipboard, Files}`, and full preemption unit tests.
  - `bridge::CoreBridge` wired to `notifications`, `stash`, `clipboard`, `dropzone`, `hud`, and `flyout_cloak` with clean teardown on `shutdown()`.

- [x] **Step 1:** Write failing TDD unit tests in `crates/limzshell-native/src/state_machine.rs` covering 5-tab cycling, `PomodoroAlert` preempting `HardwareHud`, `HardwareHud` preempting `SystemToast`, `HardwareHud` timer reset, `DND` suppressing `IncomingNotification`, and `DragOverActive` enter/drop/leave transitions.
- [x] **Step 2:** Implement `state_machine.rs` updates to pass all tests.
- [x] **Step 3:** Implement `crates/limzshell-native/src/drop_target.rs` (`#[implement(IDropTarget)]`) with `CF_HDROP` extraction and `WM_APP` notifications.
- [x] **Step 4:** Wire `bridge.rs` to `notifications`, `stash`/`clipboard`, `dropzone` async actions, `hud` watchers, and `flyout_cloak` (honoring `suppress_native_toasts` and `hardware_hud_enabled`), plus clean shutdown.
- [x] **Step 5:** Run `cargo test --manifest-path crates/Cargo.toml`.

---

### Task 4: Direct2D Rendering, 5-Tab Header, Notifications, Stash/Dropzone & HUD (`limzshell-native`)

**Files:**
- Modify: `crates/limzshell-native/src/layout.rs`
- Modify: `crates/limzshell-native/src/graphics.rs`
- Modify: `crates/limzshell-native/src/window.rs`

**Interfaces:**
- Produces:
  - 5-tab header (`Media`, `Pomodoro`, `Stash`, `Battery`, `Notifications`) with crisp `ID2D1PathGeometry1` vector icons, active tab label pill, subtle unread badge dot on `Notifications`, click + header-wheel + arrow-key switching.
  - Idle pill subtle unread dot (when unread > 0 and not DND) or mini DND moon icon without adding media text.
  - `Notifications` tab: unread count, `DND` toggle, `Clear All`, scrollable list (`WM_MOUSEWHEEL`) with thin scrollbar, app name, relative timestamp, title, 2-line body, per-item dismiss, and honest empty / permission-needed state.
  - `Stash` tab: `All` / `Clipboard` / `Files` segmented filter, `Clear Unpinned`, scrollable list with type icon (Text/Image/File), preview/filename + size, `Pin`/`Unpin`, click row to copy back to clipboard, and Smart Dropzone quick actions (`Zip`, `PNG`, `Reveal`) on file rows.
  - `DragOverActive` dashed accent dropzone overlay ("Drop files to Stash").
  - `HardwareHud` compact capsule (icon + smooth progress bar + tabular percentage) and `IncomingNotification` compact banner (app badge + title + 1-line body + quick dismiss `x`, click to open `Notifications`).
  - Scroll isolation in `window.rs`: wheel over scrollable list scrolls list; wheel over header bar switches tabs.

- [x] **Step 1:** Update `layout.rs` with 5-tab header geometry, `Notifications` and `Stash` scrollable layouts, `HardwareHud`, `IncomingNotification`, and `DragOverActive` layouts + hit targets + unit tests.
- [x] **Step 2:** Update `graphics.rs` to draw all 5 tab icons, unread/DND idle indicators, `Notifications` tab, `Stash` tab with Dropzone actions, `DragOverActive` overlay, `HardwareHud` capsule, and `IncomingNotification` banner across all 5 themes (`DaylightGlass` WCAG AA verified).
- [x] **Step 3:** Update `window.rs` to handle `OleInitialize` / `RegisterDragDrop`, all new `WM_APP_CORE_EVENT` / `WM_APP_DROP_EVENT` messages, HUD & notification banner timers, `Notifications` & `Stash` click/scroll actions, and clean `RevokeDragDrop` + `CoreBridge::shutdown()` on exit.
- [x] **Step 4:** Verify `cargo test --manifest-path crates/Cargo.toml` and `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings`.

---

### Task 5: Audit, Full 13-Gate Verification, Release Metrics & Phase 2B Report

**Files:**
- Create: `crates/Phase2B_TopPill_Report.md`

- [x] **Step 1:** Run `ponytail-review`, `antislop`, `antislop-code`, `antislop-ui`, and `anti-slop-design` audit over the full `git diff`. Verify zero `.unwrap()` in non-test code, zero em dashes, zero polling threads, WCAG AA across all 5 themes, and clean COM/D2D/GDI lifetimes.
- [x] **Step 2:** Run all 13 verification commands (`npm run check:ipc`, `npm run lint`, `npx tsc --noEmit`, `npm test`, `npm run build`, `src-tauri` fmt/clippy/test/check, `crates` fmt/clippy/test/release build).
- [x] **Step 3:** Measure real release metrics on `crates/target/release/limzshell-native.exe` (binary size, Idle Private Working Set `< 24 MB`, settled Idle CPU `0.0%`).
- [x] **Step 4:** Write `crates/Phase2B_TopPill_Report.md` using `humanizer` and verify `git status` has zero leftover scratch files.
