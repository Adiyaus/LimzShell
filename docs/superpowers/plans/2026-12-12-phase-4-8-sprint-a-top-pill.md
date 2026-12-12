# LimzShell Phase 4.8 Sprint A (Top Floating Pill Overhaul) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Deliver Phase 4.8 Sprint A (`P7`, `P8`, `P9`) for `top-pill`: eliminate Win32 HWND resize jitter via a fixed transparent canvas with `GetCursorPos` hit-tested click-through and Apple spring physics (`P7`), redesign the Expanded Pill around an OLED Matte Black Dynamic Island carousel with a high-craft Pomodoro view (`P8`), and upgrade Stash into a unified Files + Live Clipboard History shelf (`P9`).

**Architecture:** Lock the `top-pill` native window to a fixed logical bounding box (`476 x 276`) centered at the top of the primary monitor with existing 3-layer Win32 frameless subclassing, while a lightweight Rust cursor hit-tester (`20ms` near / `40ms` idle) toggles `WS_EX_TRANSPARENT | WS_EX_LAYERED` via `GWL_EXSTYLE` against the visual capsule rectangle reported by React. A lightweight background clipboard watcher in `commands/stash.rs` polls `GetClipboardSequenceNumber()` every `400ms`, safely reads `CF_HDROP`, `CF_UNICODETEXT`, and `CF_DIB` (encoding thumbnails via `os::wic` and caching `.dib` payloads on disk) behind RAII `CloseClipboard`/`GlobalUnlock` guards, and pushes `clipboard-updated` snapshots to `top-pill`. On the frontend, `TopPillApp` morphs smoothly inside the fixed canvas using Framer Motion spring (`stiffness: 360, damping: 28, mass: 0.85`), hosting a persistent header, `<` / `>` / wheel / pagination-dot carousel (`Media`, `Pomodoro`, `Stash`, `Battery`), the redesigned 2-column Pomodoro view, and a segmented `Files | Clipboard` Stash view.

**Tech Stack:** Rust (Tauri v2, `windows` 0.58 Win32/WIC APIs, `tokio`), React 19, TypeScript, Tailwind CSS v4, Framer Motion 12, Zustand, `node:test`, `cargo test`.

**Spec:** User Sprint A specification (`P7`, `P8`, `P9`) + `PRD.md` (Module A, Section 4, Section 5).

## Global Constraints

- Strict boundary: modify ONLY `top-pill` files (`src/windows/top-pill/`, `src-tauri/src/commands/stash.rs`, `src-tauri/src/os/wic.rs`, `src-tauri/src/os/window_pos.rs` `top-pill` code, `src-tauri/src/os/mod.rs`, `src-tauri/src/models/mod.rs`, `src-tauri/src/lib.rs`, `src-tauri/tauri.conf.json`, `src/types/ipc.ts`, `src/stores/useShellStore.ts`, `src/styles/globals.css`). Never touch `bottom-dock`, `hooks.rs`, `taskbar.rs`, or `limzshell-watchdog.rs`.
- Zero `window.set_size` / `SetWindowPos` size changes on `top-pill` during idle/expanded/tab/toast/drag transitions; preserve 3-layer Win32 frameless subclassing (`GWL_EXSTYLE` passthrough toggling, never `tao`'s `set_ignore_cursor_events`).
- Zero `.unwrap()` calls on Win32 Clipboard APIs; every `OpenClipboard` / `GlobalLock` path must guarantee `CloseClipboard()` / `GlobalUnlock()` via RAII `Drop` guards across both success and error branches.
- Apple spring physics for pill morph: `type: "spring", stiffness: 360, damping: 28, mass: 0.85` with `will-change: transform, width, height`.
- OLED Matte Black expanded shell (`#000000`, `rounded-[28px]`, border `rgba(255,255,255,0.10)`), coral-red (`#FF4D5A`) primary Pomodoro ring/action (emerald `#22C55E` on breaks).
- Terminal checks required after final edit (after `. .\use-env.ps1`): `npx tsc --noEmit`, `npm run build`, and `cargo check --bins` in `src-tauri`.

## Review Focus

1. **Click-through blocking browser tabs or collapsing mid-hover morph:** Outside the active visual capsule (idle or expanded), `top-pill` must remain click-through; during `false -> true` expand morphing, the frontend reports the target expanded bounding rect immediately so cursor travel toward `<` / `>` / buttons never prematurely triggers `WS_EX_TRANSPARENT` + `WM_MOUSELEAVE` flicker. Covered by Rust hit-test unit tests and frontend rect calculation unit tests.
2. **OLE drag-in vs drag-out conflict on `top-pill`:** Explorer drag-in enters the idle pill rect and clears `WS_EX_TRANSPARENT` so `onDragDropEvent` activates the `Files` drop zone; during `start_stash_drag` (`SHDoDragDrop`), `is_dragging_out` disables left-button sticky capture so moving off the pill restores `WS_EX_TRANSPARENT` immediately and drops land on windows behind the transparent canvas margin. Covered by hit-test decision unit test in `window_pos.rs`.
3. **Win32 Clipboard handle/lock leaks & `OpenClipboard` contention:** Reading `CF_HDROP` / `CF_UNICODETEXT` / `CF_DIB` must enforce `GlobalSize` bounds, release `GlobalUnlock` + `CloseClipboard` via RAII guards on every branch, and silently skip locked-clipboard polls without advancing `last_seen_seq`. Covered by pure DIB/BMP header and UTF-16 bounded parsing unit tests.
4. **Clipboard self-duplication loop & image memory bloat:** `copy_clipboard_item(id)` must record `GetClipboardSequenceNumber()` under the clipboard I/O mutex before releasing it so the 400ms watcher ignores its own write, and raw `CF_DIB` images must persist to `%TEMP%\limzshell-clipboard\<id>.dib` (deleted on delete/clear/eviction/startup) while keeping only compact WIC thumbnails in memory. Covered by history dedup/pin/eviction unit tests.
5. **Pinned item retention & carousel wheel/input safety:** `clear_clipboard_history` must preserve `pinned: true` items, unpinned eviction at cap (30) must never evict pinned items, carousel wheel navigation must skip vertical scroll inside overflowing lists, and focused custom duration controls must prevent hover collapse. Covered by frontend helper unit tests (`topPillHelpers.test.ts`).

---

### Task 1: Fixed Top-Pill Canvas & Precision Click-Through (`P7`)

**Files:**
- Modify: `src-tauri/tauri.conf.json:15-28`
- Modify: `src-tauri/src/os/window_pos.rs`
- Modify: `src-tauri/src/os/mod.rs:38-77`
- Modify: `src-tauri/src/lib.rs:27-36`

**Interfaces:**
- Produces in `os::window_pos`:
  - `pub const TOP_PILL_CANVAS_WIDTH: f64 = 476.0;`
  - `pub const TOP_PILL_CANVAS_HEIGHT: f64 = 276.0;`
  - `pub fn compute_top_pill_should_ignore(cursor_x: i32, cursor_y: i32, bounds: TopPillPhysicalBounds, scale_factor: f64, rects: &[DockRect], left_button_held: bool, last_ignore: Option<bool>, is_dragging_out: bool) -> bool`
  - `#[tauri::command] pub fn set_top_pill_interactive_rects(app: AppHandle, rects: Vec<DockRect>) -> Result<(), String>`
  - `pub fn set_top_pill_dragging_out(app: &AppHandle, dragging: bool)`
  - `pub fn start_top_pill_hit_tester(app: &AppHandle)`

- [ ] **Step 1: Write failing unit tests in `src-tauri/src/os/window_pos.rs` for `compute_top_pill_should_ignore` and fixed canvas bounds**
  Assert: empty rects -> ignore `true`; inside rect -> `false`; outside rect while `is_dragging_out == false` and `left_button_held && last_ignore == Some(false)` -> `false`; outside rect while `is_dragging_out == true` and `left_button_held` -> `true`; `TOP_PILL_CANVAS_WIDTH == 476.0` and `TOP_PILL_CANVAS_HEIGHT == 276.0`.

- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml window_pos::tests` to verify failure**
  Expected: FAIL (missing `compute_top_pill_should_ignore` and constants).

- [ ] **Step 3: Implement fixed canvas sizing + `start_top_pill_hit_tester` in `window_pos.rs`, update `tauri.conf.json`, `os/mod.rs`, and `lib.rs`**
  - Update `tauri.conf.json` `top-pill` to `"width": 476, "height": 276`.
  - Lock `TopPillLayoutState` to `TOP_PILL_CANVAS_WIDTH x TOP_PILL_CANVAS_HEIGHT`, add `interactive_rects: Mutex<Vec<DockRect>>` and `is_dragging_out: AtomicBool`.
  - Extract shared internal `set_overlay_click_through(app: &AppHandle, label: &str, window: &WebviewWindow, ignore: bool) -> bool` without altering `bottom-dock` behavior.
  - Replace `set_top_pill_bounds` with `set_top_pill_interactive_rects`, add `set_top_pill_dragging_out`, and implement `start_top_pill_hit_tester` (`20ms` near / `40ms` idle).
  - Register `window_pos::start_top_pill_hit_tester(app)` in `os/mod.rs` and swap command in `lib.rs`.

- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml window_pos::tests` to verify pass**
  Expected: PASS (0 failures).

---

### Task 2: WIC DIB Decoding & Win32 Clipboard History Backend (`P9`)

**Files:**
- Modify: `src-tauri/src/models/mod.rs`
- Modify: `src-tauri/src/os/wic.rs`
- Modify: `src-tauri/src/commands/stash.rs`
- Modify: `src-tauri/src/os/mod.rs:67-77`
- Modify: `src-tauri/src/lib.rs:11-26,75-83`

**Interfaces:**
- Produces in `models`:
  - `pub enum ClipboardItemKind { Text, Image, Files }` (`camelCase`)
  - `pub struct ClipboardItem { pub id: String, pub kind: ClipboardItemKind, pub preview_text: String, pub thumbnail_base64: Option<String>, pub timestamp: u64, pub pinned: bool }`
- Produces in `os::wic`:
  - `pub fn build_bmp_from_dib(dib_bytes: &[u8]) -> Option<Vec<u8>>`
  - `pub fn dib_bytes_to_thumbnail_data_uri(dib_bytes: &[u8], max_dim: u32) -> Option<String>`
- Produces in `commands::stash`:
  - `pub const CLIPBOARD_UPDATED_EVENT: &str = "clipboard-updated";`
  - `pub struct ClipboardSharedState`
  - `pub fn start_clipboard_watcher(app: &AppHandle)`
  - `#[tauri::command] pub async fn get_clipboard_history(app: AppHandle) -> Result<Vec<ClipboardItem>, String>`
  - `#[tauri::command] pub async fn copy_clipboard_item(app: AppHandle, id: String) -> Result<(), String>`
  - `#[tauri::command] pub async fn toggle_pin_clipboard_item(app: AppHandle, id: String) -> Result<bool, String>`
  - `#[tauri::command] pub async fn delete_clipboard_item(app: AppHandle, id: String) -> Result<bool, String>`
  - `#[tauri::command] pub async fn clear_clipboard_history(app: AppHandle) -> Result<(), String>`

- [ ] **Step 1: Write failing unit tests in `models/mod.rs`, `os/wic.rs`, and `commands/stash.rs`**
  - `models/mod.rs`: assert `ClipboardItem` serializes `previewText`, `thumbnailBase64`, `timestamp`, `pinned`, and `kind: "text" | "image" | "files"`.
  - `os/wic.rs`: test `build_bmp_from_dib` with 40-byte `BI_RGB` 24bpp DIB and `BI_BITFIELDS` 32bpp DIB (`bfOffBits` calculation, `"BM"` signature, invalid `<40` bytes returns `None`), plus roundtrip `dib_bytes_to_thumbnail_data_uri` producing `data:image/png;base64,`.
  - `commands/stash.rs`: test `decode_utf16_clipboard_slice`, `upsert_clipboard_entry` (dedup matching latest hash, pin ordering, max 30 cap never evicting pinned items), `clear_unpinned_entries` (retains `pinned: true` items), and `format_files_preview`.

- [ ] **Step 2: Run `cargo test --manifest-path src-tauri/Cargo.toml` on `models::tests`, `wic::tests`, `stash::tests` to verify failure**
  Expected: FAIL (missing new structs/functions).

- [ ] **Step 3: Implement `ClipboardItem`, `build_bmp_from_dib` / `dib_bytes_to_thumbnail_data_uri`, and full clipboard watcher + 5 Tauri commands**
  - Use RAII `ClipboardGuard` (`CloseClipboard`) and `GlobalLockGuard` (`GlobalUnlock`) with zero `.unwrap()`.
  - Store `.dib` raw payloads in `%TEMP%\limzshell-clipboard\<id>.dib` and clean up stale/evicted/deleted/cleared cache files.
  - Lock `clipboard_io_lock` around `copy_clipboard_item` and record `GetClipboardSequenceNumber()` before releasing so self-writes never duplicate.
  - Wrap `start_stash_drag` with `window_pos::set_top_pill_dragging_out(&app, true/false)`.
  - Manage `ClipboardSharedState`, register all 5 commands in `lib.rs`, and spawn `stash::start_clipboard_watcher(app)` in `os/mod.rs`.

- [ ] **Step 4: Run `cargo test --manifest-path src-tauri/Cargo.toml` for `models`, `wic`, and `stash` to verify pass**
  Expected: PASS (0 failures).

---

### Task 3: Frontend IPC Types, Store, Carousel & Pomodoro Helpers (`P7`, `P8`, `P9`)

**Files:**
- Modify: `src/types/ipc.ts`
- Modify: `src/stores/useShellStore.ts`
- Modify: `src/windows/top-pill/topPillHelpers.ts`
- Modify: `src/windows/top-pill/topPillHelpers.test.ts`
- Modify: `src/styles/globals.css`

**Interfaces:**
- Produces in `src/types/ipc.ts`:
  - `SHELL_EVENTS.CLIPBOARD_UPDATED = "clipboard-updated"`
  - `ClipboardItemKind = "text" | "image" | "files"`
  - `ClipboardItem` interface
- Produces in `src/stores/useShellStore.ts`:
  - `clipboardItems: ClipboardItem[]` + `setClipboardItems`
- Produces in `src/windows/top-pill/topPillHelpers.ts`:
  - `PILL_TABS` (`["media", "pomodoro", "stash", "battery"]`), `PILL_TAB_TITLES`, `stepPillTab`, `computeCarouselDirection`
  - `formatExpandedHeaderDate(date: Date): string` (`"Sat 12 Dec 2026"`), `formatHeaderTime(date: Date): string` (`"19:33"`)
  - `computeActivePillInteractiveRect(...)` (merges measured rect + expansion target guard)
  - `formatRelativeClipboardTime(timestampMs: number, nowMs: number): string`

- [ ] **Step 1: Write failing tests in `src/windows/top-pill/topPillHelpers.test.ts`**
  Test `stepPillTab` wrapping left/right, `computeCarouselDirection` (including wrap-around), `formatExpandedHeaderDate` (`"Sat 12 Dec 2026"`), `formatHeaderTime` (`"19:33"`), and `computeActivePillInteractiveRect` (expanded morph guard vs idle compact rect).

- [ ] **Step 2: Run `node --experimental-strip-types --test src\windows\top-pill\topPillHelpers.test.ts` to verify failure**
  Expected: FAIL (missing helper exports).

- [ ] **Step 3: Implement IPC types, store state, helper functions, and sleek dark scrollbar utility in `globals.css`**

- [ ] **Step 4: Run `node --experimental-strip-types --test src\windows\top-pill\*.test.ts` to verify pass**
  Expected: PASS (all tests green).

---

### Task 4: Dynamic Island Shell, Persistent Header, Carousel & High-Craft Views (`P7`, `P8`, `P9`)

**Files:**
- Modify: `src/windows/top-pill/TopPillApp.tsx`
- Modify: `src/windows/top-pill/PomodoroView.tsx`
- Modify: `src/windows/top-pill/MediaView.tsx`
- Modify: `src/windows/top-pill/StashView.tsx`
- Modify: `src/windows/top-pill/BatteryView.tsx`

**Interfaces:**
- Consumes: `set_top_pill_interactive_rects`, `get_clipboard_history`, `copy_clipboard_item`, `toggle_pin_clipboard_item`, `delete_clipboard_item`, `clear_clipboard_history`, `SHELL_EVENTS.CLIPBOARD_UPDATED`, `topPillHelpers` carousel/rect/date helpers.

- [ ] **Step 1: Redesign `PomodoroView.tsx`**
  - Balanced 2-column layout inside `<` `>` carousel:
    - Left: `84px` circular SVG progress ring with `#FF4D5A` coral-red stroke (emerald `#22C55E` on breaks), soft outer `drop-shadow`, centered crisp white `Timer` icon.
    - Right: `34px` bold `tabular-nums` countdown + circular Reset (`RotateCcw`) button; calm clickable phase subtitle (`Focus time` / `Short break` / `Long break`) with compact `-` / `+` duration steppers; 3 capsule buttons (`Short Break` `#1A1A1E`, primary Play/Pause `#FF4D5A`, `Focus Time` `#1A1A1E`) with `whileHover={{ scale: 1.04 }}` / `whileTap={{ scale: 0.94 }}`.

- [ ] **Step 2: Upgrade `StashView.tsx` to Unified `Files | Clipboard`**
  - Segmented pill switch (`Files` | `Clipboard`) with Framer Motion `layoutId` indicator; support controlled `activeSubTab` so file drag-over/drop auto-switches to `Files`.
  - `Clipboard` sub-tab: compact cards (`text` 1-2 line preview, `image` mini thumbnail, `files` icon + summary), click card to copy (`copy_clipboard_item`) with brief green `"Copied!"` micro-badge, mini Pin + Delete buttons, and `Clear` button (preserving pinned items).

- [ ] **Step 3: Align `MediaView.tsx` and `BatteryView.tsx` with OLED Matte Black Dynamic Island craft & micro-interactions**

- [ ] **Step 4: Overhaul `TopPillApp.tsx` with Zero-Resize Morphing, Persistent Header, Carousel, and Precision Hit-Rect Sync**
  - Remove `set_top_pill_bounds` resize calls completely; report `interactiveRects` to `set_top_pill_interactive_rects` via `ResizeObserver` + state-change sync.
  - Idle Pill centered at top of fixed `476 x 276` transparent container (`flex justify-center items-start pt-0.5 pointer-events-none`), smoothly morphing (`stiffness: 360, damping: 28, mass: 0.85`, `willChange: "transform, width, height"`) to OLED `#000000`, `rounded-[28px]`, `border-white/10`.
  - Unified Header (Page Title left | Mini green battery ring + status + Date/Time `Sat 12 Dec 2026` `19:33` center | Audio Visualizer bars right).
  - Carousel `<` / `>` circular buttons, wheel navigation (respecting inner scroll containers), horizontal slide `AnimatePresence mode="popLayout" custom={direction}`, and clickable `• ━━ • •` pagination dots with `layoutId`.

---

### Task 5: Full Verification (`verification-before-completion`)

- [ ] **Step 1: Run frontend unit tests**
  `node --experimental-strip-types --test src\windows\top-pill\*.test.ts` -> expect 0 failures.
- [ ] **Step 2: Run TypeScript typecheck**
  `npx tsc --noEmit` -> expect exit code 0.
- [ ] **Step 3: Run Vite production bundle**
  `npm run build` -> expect exit code 0.
- [ ] **Step 4: Run Rust tests & binary compilation check**
  `cargo test --manifest-path src-tauri/Cargo.toml` (all targeted tests) and `cargo check --bins` inside `src-tauri` -> expect exit code 0.
