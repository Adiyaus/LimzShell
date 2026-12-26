# LimzShell v2.0 Phase 2B Motion & Frame-Pacing Overhaul Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use `superpowers:executing-plans` with `ponytail` (`full` mode) and `superpowers:test-driven-development`. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Eliminate frame-pacing stutter, wakeup hitch, GPU trim stall, and Direct2D hot-path allocations in `crates/limzshell-native/`, and add calibrated 120Hz+ spring choreography for morphing, tab switching, hardware HUD, progress bars, smooth scrolling, and hover feedback.

**Architecture:** Keep the existing DirectComposition + Direct2D 1.1 single-window host (`crates/limzshell-native/`). Enforce single-VBlank pacing (`Present(0, 0)` + `DComp::Commit()` + single `DwmFlush()`) with `SetMaximumFrameLatency(1)`, fixed micro-substep spring integration (`MAX_SUBSTEP = 1.0 / 240.0` s), delayed `8000ms` GPU trim cooldown, reusable Direct2D brushes/geometries, dirty-checked Taffy layouts, and unified `is_active()` animation gating so settled idle returns to `0.0%` CPU.

**Tech Stack:** Rust, Win32, Direct2D 1.1, DirectWrite, DirectComposition, DXGI, Taffy (`crates/limzshell-native/` only).

**Spec:** `DESIGN.md` (`ENERGY 1 / RHYTHM 2 / MOTION 2`), `AGENTS.md`, and `crates/Phase2B_TopPill_Report.md`.

## Global Constraints

- Scope strictly limited to `crates/limzshell-native/` (zero edits in `src/`, `src-tauri/`, `crates/limzshell-core/`, `package.json`, or `src/types/ipc.generated.ts`).
- Keep `#![cfg_attr(not(test), deny(clippy::unwrap_used))]` in production code.
- Zero polling threads; all animations gate through `is_active()` and return to blocking `GetMessageW` (`0.0%` settled idle CPU).
- Release binary `crates/target/release/limzshell-native.exe` stays `< 24 MB` Idle Private Working Set.
- Respect `ShellAnimationStyle::Reduced` and Windows `SPI_GETCLIENTAREAANIMATION == false` with deterministic instant snaps.
- Use `->` and zero em dash characters (`R-02`) in docs, comments, and UI copy.

## Root Causes Verified in Phase 0 Audit

1. **Wakeup hitch & un-capped GPU queue:** `IDXGIDevice1::SetMaximumFrameLatency(1)` is unset (default queue depth 3), and wakeup from `GetMessageW` does not seed frame 0 with a monitor-refresh nominal `dt`.
2. **Immediate `IDXGIDevice3::Trim()` stall:** `main.rs` calls `trim_gpu_if_idle()` on the first settled frame, evicting VRAM surfaces so re-opening the pill 1-3 seconds later hits a first-frame reallocation hitch.
3. **Direct2D & Taffy per-frame churn:** `solid_brush()` calls `CreateSolidColorBrush` 40-70+ times per frame; surface/sheen gradients recreate `ID2D1GradientStopCollection` + `ID2D1LinearGradientBrush` every frame; static vector glyphs recreate `ID2D1PathGeometry1` every frame; `recompute_layouts_and_targets` reruns Taffy even when layout inputs did not change.
4. **Discrete UI snaps:** Tab switches snap without a sliding indicator or body transition; Hardware HUD, Pomodoro ring, and Media progress jump discretely; `Notifications` and `Stash` wheel scroll jumps whole rows; hover state is binary.

## Review Focus

- `dt` spikes (`>= 50ms`), `NaN`, or negative `dt` must never produce `NaN`, divergence, or oversized jumps in any spring.
- Rapid repeated hardware volume/brightness presses or fast mouse wheel ticks must keep `is_active() == true` while moving and settle cleanly to `is_active() == false` at exact target values.
- `reduced_motion == true` or `ShellAnimationStyle::Reduced` must snap all springs (morph, tab indicator, tab content, HUD, progress, scroll, hover) in 1 step.
- Delayed `Trim()` timer must cancel whenever interaction resumes before `8000ms` and fire at most once per quiet idle period.
- Smooth scrolled list rows must stay clipped inside `list_rect` and hit-testing must match the visual scrolled row coordinates.

---

### Task 1: Sub-Stepped Spring Engine & Liquid Micro-Interaction Springs (`spring.rs`)

**Files:**
- Modify: `crates/limzshell-native/src/spring.rs`

**Interfaces:**
- Produces: `MAX_SUBSTEP_SECS`, `MAX_DT_SECS`, `SpringValue::step` (sub-stepped), `PillAnimator` extended with `tab_indicator_x`, `tab_indicator_w`, `tab_content_t`, `tab_slide_dir`, `hud_display_level`, `pomodoro_ring_progress`, `media_display_progress`, `notif_scroll_y`, `stash_scroll_y`, `hover_t`, and unified `is_active()`.

- [ ] **Step 1:** Write failing TDD unit tests in `spring.rs` covering 60Hz/120Hz/144Hz sub-step stability, `50ms` spike safety, convergence + `is_active() == false` for all new micro-interaction springs, and instant snap under `reduced_motion == true`.
- [ ] **Step 2:** Run `cargo test --manifest-path crates/Cargo.toml -p limzshell-native spring::tests` and verify RED failure.
- [ ] **Step 3:** Implement fixed micro-substep integration (`MAX_SUBSTEP_SECS = 1.0 / 240.0`, `MAX_DT_SECS = 0.025`), calibrated Smooth/Snappy spring physics (`DESIGN.md` `ENERGY 1 / RHYTHM 2 / MOTION 2`), and the micro-interaction spring fields + settle thresholds in `PillAnimator`.
- [ ] **Step 4:** Re-run `cargo test --manifest-path crates/Cargo.toml -p limzshell-native spring::tests` and verify GREEN pass.

---

### Task 2: Single-VBlank Frame Pacing, Wakeup Hygiene & Delayed GPU Trim (`main.rs`, `window.rs`)

**Files:**
- Modify: `crates/limzshell-native/src/main.rs`
- Modify: `crates/limzshell-native/src/window.rs`

**Interfaces:**
- Consumes: `PillAnimator` from Task 1, `GraphicsEngine` latency cap.
- Produces: `GpuTrimScheduler` (pure testable state/policy helper for `8000ms` delayed `Trim()`), `nominal_frame_dt_secs()` (via `DwmGetCompositionTimingInfo` with `1.0 / 120.0` fallback), `was_animating` wakeup transition in `main.rs`, dirty-checked Taffy layout keys in `TopPillState`.

- [ ] **Step 1:** Write failing TDD unit tests in `window.rs` for `GpuTrimScheduler` (cancels on activity, fires once after cooldown, stays idle without re-arming) and layout dirty-key equality.
- [ ] **Step 2:** Run `cargo test --manifest-path crates/Cargo.toml -p limzshell-native window::tests` and verify RED failure.
- [ ] **Step 3:** Implement `GpuTrimScheduler` + `TIMER_GPU_TRIM_ID` (`8000ms`), refresh-rate-aware wakeup seeding (`on_animation_wakeup()`), single-VBlank pacing in `main.rs` (removing immediate `trim_gpu_if_idle()`), and dirty-key caching around `compute_idle_layout` / `compute_expanded_layout`.
- [ ] **Step 4:** Wire all new micro-interaction targets in `window.rs` (tab switch sliding indicator + directional content reveal, Hardware HUD target level, Pomodoro ring target, Media progress target with 1:1 bypass during `seeking`, continuous `WM_MOUSEWHEEL` pixel scroll targets for `Notifications` and `Stash`, and hover fade ramp).
- [ ] **Step 5:** Re-run `cargo test --manifest-path crates/Cargo.toml -p limzshell-native window::tests` and verify GREEN pass.

---

### Task 3: Direct2D Resource Reuse, Geometry Caching & Liquid Choreography Rendering (`graphics.rs`, `layout.rs`)

**Files:**
- Modify: `crates/limzshell-native/src/graphics.rs`
- Modify: `crates/limzshell-native/src/layout.rs`

**Interfaces:**
- Consumes: `RenderState` with animated `tab_indicator_x`, `tab_indicator_w`, `tab_content_t`, `tab_slide_dir`, `hud_display_level`, `pomodoro_ring_progress`, `media_display_progress`, `notif_scroll_y`, `stash_scroll_y`, `hover_t`.
- Produces: Reusable `ID2D1SolidColorBrush`, cached surface & sheen `ID2D1LinearGradientBrush` per `ThemePalette`, cached static `ID2D1PathGeometry1` glyphs, `IDXGIDevice1::SetMaximumFrameLatency(1)`, clipped smooth-scrolling list rendering + scroll-aware hit-testing.

- [ ] **Step 1:** Add TDD tests in `layout.rs` for continuous pixel scroll hit-testing and max scroll bounds calculation.
- [ ] **Step 2:** Run `cargo test --manifest-path crates/Cargo.toml -p limzshell-native layout::tests` and verify RED failure.
- [ ] **Step 3:** Update `layout.rs` to expose continuous scroll row layout & hit-testing (`scroll_y: f32`) while preserving existing layout invariants.
- [ ] **Step 4:** Update `graphics.rs`:
  - Call `IDXGIDevice1::SetMaximumFrameLatency(1)` on device creation.
  - Reuse a single `ID2D1SolidColorBrush` via `SetColor()`.
  - Cache surface gradient and liquid sheen `ID2D1LinearGradientBrush` keyed by `ThemePalette`, updating `SetStartPoint`/`SetEndPoint` per frame.
  - Cache static normalized `ID2D1PathGeometry1` glyphs once at device creation (rebuilt on device lost).
  - Render clean Idle <-> Expanded/Banner/HUD cross-fade with `5.0 DIP` vertical settle offset, sliding tab indicator + horizontal `6.0 DIP` tab body reveal, smooth HUD/Pomodoro/Media progress fills, clipped smooth-scrolling `Notifications`/`Stash` lists, and interpolated hover highlights.
- [ ] **Step 5:** Re-run `cargo test --manifest-path crates/Cargo.toml` and verify GREEN pass.

---

### Task 4: Audits, Full Verification Gate & Release RAM/CPU Measurement

- [ ] **Step 1:** Run `/ponytail-review`, `antislop-code`, and `antislop-ui` audit across the entire diff in `crates/limzshell-native/`.
- [ ] **Step 2:** Run full verification gate after `. .\use-env.ps1`:
  - `cargo fmt --manifest-path crates/Cargo.toml -- --check`
  - `cargo clippy --manifest-path crates/Cargo.toml --all-targets -- -D warnings`
  - `cargo test --manifest-path crates/Cargo.toml`
  - `cargo build --release --manifest-path crates/Cargo.toml`
- [ ] **Step 3:** Launch `crates/target/release/limzshell-native.exe`, measure Idle Private Working Set (`< 24 MB`) and settled idle CPU (`0.0%`, before and after `8s` delayed `Trim()`), then stop it cleanly.
- [ ] **Step 4:** Verify `git status` shows 0 modified files outside `crates/limzshell-native/` and `docs/superpowers/plans/`. Leave changes uncommitted for user desktop testing.
