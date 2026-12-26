# LimzShell v2.0 Phase 3B UI/UX Visual Parity Polish Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans with `ponytail` (`full`) minimalism and `superpowers:test-driven-development`. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Elevate the Direct2D native UI of `BottomDockHost` (`LeftSystem`, `LeftWeather`, `RightControls`, `WifiList`, `BluetoothList`), `WinSearchHost`, `AltTabSwitcherHost`, and `SettingsHost` to full visual, typographic, iconographic, and ergonomic parity with LimzShell v1.7.1 and `DESIGN.md` without breaking Phase 3B functionality or resource budgets.

**Architecture:** Keep the exact single-process 5-window Direct3D 11 / Direct2D 1.1 / DirectWrite / DirectComposition architecture and `SetWindowRgn` click-through regions intact. Centralize harmonious semantic surface/slider tokens in `theme.rs`, lock deterministic zero-dead-space geometry and header collapse/switch hit-targets in `dock_layout.rs` + `dock_state.rs`, wire new header actions in `dock_window.rs`, and upgrade vector iconography, recessed cards, alignment, and controls in `dock_graphics.rs`, `win_search.rs`, `alt_tab.rs`, and `settings_window.rs`.

**Tech Stack:** Rust, Direct2D 1.1, DirectWrite, DirectComposition, Win32 (`windows` crate).

**Spec:** `DESIGN.md`, `AGENTS.md`, `src/styles/globals.css`, and v1.7.1 TSX panels (`src/windows/bottom-dock/`).

## Global Constraints

- Stay on branch `feat/v2-phase3b-full-shell-parity` (no new branch, no auto-commit).
- Zero `.unwrap()` in non-test production code; zero em dash (`U+2014`) anywhere (`R-02`).
- Zero `tauri`/`wry`/`tao`/`webview2`/`ts-rs` dependencies in `limzshell-native`; zero diff on `src/types/ipc.generated.ts`.
- All 5 themes x 5 accents pass WCAG AA (`>= 4.5:1`), including `DaylightGlass`.
- Preserve Idle Private Working Set `< 38 MB` and settled Idle CPU `0.0%`.

## Review Focus

- Clicking `Collapse/Close` in any expanded island (`LeftSystem`, `LeftWeather`, `RightControls`, `WifiList`, `BluetoothList`) cleanly collapses to resting dock without leaving stale hover or focus state.
- Switching directly between `System` and `Weather` from the Left Island header pill smoothly morphs without closing or flickering.
- App Mixer rows with very short (`Dd`) and very long (`Wallpaper64 Engine Ultra Long Title`) app names keep identical `slider_track.x` and `slider_track.width` with clean ellipsis truncation.
- `DaylightGlass` light mode renders all new recessed cards, icons, brightness fill, and toggle knobs at `>= 4.5:1` contrast.
- `TopFloatingSplit` unfolds downward and renders the collapse chevron pointing up (`^`) while bottom modes point down (`v`), with `SetWindowRgn` matching the new exact capsule heights.

---

### Task 1: Centralized Theme Tokens (`theme.rs`) & TDD Layout/Contrast Tests

**Files:**
- Modify: `crates/limzshell-native/src/theme.rs`
- Modify: `crates/limzshell-native/src/dock_state.rs`
- Modify: `crates/limzshell-native/src/dock_layout.rs`

- [x] **Step 1: Write failing unit tests** in `theme.rs` and `dock_layout.rs` covering:
  - `ThemePalette::brightness_fill` and `ThemePalette::load_fill(percent)` WCAG AA compliance across 5 themes x 5 accents.
  - Non-zero `collapse_btn` hit targets in `LeftSystem`, `LeftWeather`, `RightControls`, `WifiList`, and `BluetoothList`.
  - Exact zero-dead-space bottom padding (`bounds.bottom() - last_element.bottom()` within `12..=18 DIP`) for `LeftSystem`, `LeftWeather`, and `RightControls` (1, 2, and 3 mixer rows).
  - Strict column alignment on `App Mixer` (every `mixer_rows[i].slider_track.x` and `.width` identical).
  - `SetWindowRgn` region rect coverage for the updated expanded heights.
- [x] **Step 2: Run `cargo test --manifest-path crates/Cargo.toml -p limzshell-native`** to confirm tests fail (RED).
- [x] **Step 3: Add `brightness_fill`, `card_bg`, `card_border`, and `load_fill(percent)`** to `ThemePalette` in `theme.rs` (harmonious across all 5 themes, WCAG AA compliant).

### Task 2: Dock State, Exact-Height Layout, Header Hit-Targets & Window Wiring

**Files:**
- Modify: `crates/limzshell-native/src/dock_state.rs`
- Modify: `crates/limzshell-native/src/dock_layout.rs`
- Modify: `crates/limzshell-native/src/dock_window.rs`

- [x] **Step 1: Recalculate exact expanded heights** in `dock_state.rs` (`LEFT_SYSTEM_EXPAND_HEIGHT`, `LEFT_WEATHER_EXPAND_HEIGHT`, `RIGHT_CONTROLS_MAIN_BASE_HEIGHT`, `RIGHT_CONTROLS_MIXER_ROW_HEIGHT`, `RIGHT_CONTROLS_SUBVIEW_HEIGHT`) so bottom padding is uniformly `14 DIP` with zero dead space.
- [x] **Step 2: Add header bar rects & hit targets** in `dock_layout.rs`:
  - `DockHitTarget::{PanelCollapseButton, LeftTabSystem, LeftTabWeather}`
  - `LeftSystemPanelLayout`: `header_icon`, `header_title`, `tab_weather_btn`, `collapse_btn`, `cpu_card`, `ram_card`, `proc_header`, `proc_rows`, `mic_chip`, `cam_chip`, `caffeine_btn`.
  - `LeftWeatherPanelLayout`: `header_city`, `tab_system_btn`, `refresh_btn`, `collapse_btn`, `hero_temp`, `hero_cond`, `icon_rect`, `detail_rect`.
  - `RightControlsPanelLayout`: `header_title`, `collapse_btn`, `mic_toggle`, `settings_btn`, spacious 2-tile `wifi_toggle`/`wifi_expand` + `bt_toggle`/`bt_expand`, aligned sliders, strict 4-column `mixer_rows` (fixed `24 DIP` icon, `100 DIP` name, identical `slider_track`, `36 DIP` tabular pct), semantic power row, and subview header with `subview_back`, `subview_title`, `subview_scan`, `collapse_btn`.
- [x] **Step 3: Wire new hit targets** in `dock_window.rs` (`WM_SETCURSOR` hand cursor + `WM_LBUTTONUP` handlers for collapse and left tab switch).
- [x] **Step 4: Run `cargo test --manifest-path crates/Cargo.toml -p limzshell-native`** and verify all new tests pass (GREEN).

### Task 3: Direct2D Visual Overhaul of Left & Right Expanded Islands (`dock_graphics.rs`)

**Files:**
- Modify: `crates/limzshell-native/src/dock_graphics.rs`

- [x] **Step 1: Add crisp shared vector glyphs** in `dock_graphics.rs`:
  - Collapse chevron (`^` / `v`) & `x`, left arrow `<-`, right chevron `>`, refresh circular arrow, CPU chip, RAM module, Mic / Mic-off, Camera, Map pin, Sliders/Control Center, Padlock, Moon, Rotate arrow, Power symbol.
- [x] **Step 2: Overhaul `paint_left_system_panel`** with unified header bar + `Weather` switch pill + Collapse button, 2 recessed CPU/RAM stat cards (`20px` tabular numbers, semantic `load_fill`), `TOP PROCESSES` with aligned `CPU` / `MEM` columns and alternating subtle row wash, and hairline footer with Mic/Cam status chips + Caffeine button with coffee icon.
- [x] **Step 3: Overhaul `paint_left_weather_panel`** with unified header bar (map-pin + city, `System` switch pill, Refresh icon button, Collapse button), hero temperature + condition + recessed vector icon, and clean detail chips.
- [x] **Step 4: Overhaul `paint_right_controls_panel` & `paint_right_controls_subview`** with unified header bar (`Control Center` + Mic Mute icon pill + Settings gear + Collapse), 2-line Quick Setting Tiles (`Wi-Fi` + SSID, `Bluetooth` + status) with icons & vertical hairline, refined `6 DIP` Volume (`p.accent`) & Brightness (`p.brightness_fill`) sliders with aligned icons and bordered hover thumbs, strictly aligned 4-column App Mixer, vector-icon Power Row with semantic hover tints, and crisp subview headers (`<- Back`, `Scan`/`Refresh`, Collapse).

### Task 4: Visual Parity Polish for `WinSearchHost`, `AltTabSwitcherHost`, and `SettingsHost`

**Files:**
- Modify: `crates/limzshell-native/src/win_search.rs`
- Modify: `crates/limzshell-native/src/alt_tab.rs`
- Modify: `crates/limzshell-native/src/settings_window.rs`

- [x] **Step 1: Polish `win_search.rs`**: recessed search bar with vector magnifying glass, accurate caret X, 5-column Frequent Apps with `34 DIP` icons and hover border, clean A-Z section headers + active accent highlight + active letter in A-Z Jump Rail, and vector-icon semantic Power footer.
- [x] **Step 2: Polish `alt_tab.rs`**: top header bar (`Window Switcher` + count + `Esc` keycap), 16:10 rounded-clipped live thumbnails (`CreateRoundedRectangleGeometry` + `PushLayer`), card header with app icon/monogram + ellipsis title, active `p.accent` ring + bottom accent bar.
- [x] **Step 3: Polish `settings_window.rs`**: draggable header with mini `LimzShell` emblem + `Settings` + crisp `x` close button, 3-tab bar with vector icons + bottom active accent indicator, real visual color swatches for 5 Surface Themes and 5 Accents, recessed segmented tracks for Shapes/Borders/Animations/Layouts, capsule toggle switches (track + sliding knob) for Behavior toggles, and aligned scale steppers with zero dead space.

### Task 5: Anti-Slop Audit, Ponytail Review, Full Verification Gate & Release Metrics

- [x] **Step 1: Audit all modified Rust files** for zero `.unwrap()` in non-test code, zero em dashes (`R-02`), zero hardcoded clash colors, and clean comments (`antislop-code`).
- [x] **Step 2: Run full verification gate** after `. .\use-env.ps1`:
  - `npm run check:ipc`
  - `cargo fmt --manifest-path crates/Cargo.toml -- --check`
  - `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings`
  - `cargo test --manifest-path crates/Cargo.toml`
  - `cargo build --release --manifest-path crates/Cargo.toml`
- [x] **Step 3: Measure release metrics** on `crates/target/release/limzshell-native.exe` (Idle Private Working Set `< 38 MB`, settled Idle CPU `0.0%`).
