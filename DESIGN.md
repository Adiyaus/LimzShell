# DESIGN.md: LimzShell v1.7.0 Multi-Material Theme & Layout Specification

> Design Read: Windows 11 split-capsule and edge-attached desktop shell (`top-pill` and `bottom-dock`) for precision-focused desktop users, built on a Stealth Matte Obsidian default with 5 pure-CSS material themes, 3 shape profiles, 2 border styles, calibrated presets with 75%-115% manual scaling, Top Pill Notch mode, and Bottom Dock Floating / Attached / Full-Width Bar / Top Split modes, dial `ENERGY 1 / RHYTHM 2 / MOTION 2`.

---

## 1. Evolution Summary (v1.2 -> v1.7.0)

Building on the single-layer flat architecture, v1.7.0 keeps **ZERO `backdrop-filter: blur(...)`** across all surfaces and combines these layout and material systems:

1. **Multi-Material Surface Themes, Shapes & Borders:**
   - **5 Surface Themes (`data-theme`):** `obsidian` (default Stealth Matte Obsidian `#0D0E12 -> #07080B -> #040507`), `liquid-glass` (optical dark translucency with specular sheen and Fresnel inner rims), `daylight-glass` (light porcelain with WCAG AA deep ink and saturated accent overrides), `cyber-hud` (pitch void with accent-reactive trace and pure-CSS micro-grid), and `warm-studio` (analog espresso matte with warm cream typography).
   - **3 Shape Profiles (`data-shape`):** `pill` (default), `squircle`, and `sharp` synchronized across CSS concentric tokens and numeric Framer Motion spring radii.
   - **2 Border Styles (`data-border`):** `subtle` (default) and `crisp` calibrated independently for all 5 themes.
2. **Layout Modes (Top Pill & Bottom Dock):**
   - **Top Pill Layout (`data-pill-layout`):** `floating` (default) or `notch` (edge-flush `y = 0`, flat top corners, shape-synced bottom corners, and 2 theme-matched concave SVG bezel wings with zero double-alpha overlap seam).
   - **Bottom Dock Layout (`data-dock-layout`):** `floating` (default 3-island dock), `attached-island` (edge-flush `bottom: 0`, flat bottom corners, click-through inter-island gaps), `full-width-bar` (edge-to-edge bottom bar with Left / Center / Right clusters and anchored panels above the bar), or `top-floating-split` (Conditional Unified Top Row inside `bottom-dock` where `top-pill` is suppressed without destroying its HWND and all 4 capsules render in one symmetrical top row: System/Weather left of center, `TopPillCore` locked to screen center, and Apps Dock + Quick Controls right of center, all sharing identical `34px / 38px / 42px` resting heights and `6px / 8px / 10px` gaps, unfolding downward).
3. **Calibrated Sizing, Manual Scale & Horizontal WinSearch (v1.7.0):**
   - **Size Calibration & Manual Scale:** Compact, Default, and Large presets use tightened resting heights (`top-pill` idle `28px / 34px / 40px`; `bottom-dock` idle `44px / 50px / 56px`), paired with independent `75%` to `115%` (step `5%`) manual scale sliders.
   - **Horizontal WinSearch:** `CenterSearchPanel` opens in a horizontal Start-style layout (`480px` to `620px`) with pinned/recent grids, alphabetical A-Z view with quick-jump rail, and bilingual search aliases.
   - **Dimensional Duotone Craft:** Layered duotone SVG iconography (`ShellIcons.tsx`) and coordinated `0.16s` ease-out panel reveals (`y: 4 -> 0` upward, `y: -4 -> 0` downward in `top-floating-split`).

---

## 2. Five Mandatory UI Architecture Rules

1. **Stealth Matte Obsidian Chassis (`Surface 0`):**
   - Primary hardware surface: `linear-gradient(180deg, #0D0E12 0%, #07080B 55%, #040507 100%)`, perimeter border `1px solid rgba(255, 255, 255, 0.075)`, specular top rim and float shadow `inset 0 1px 0 0 rgba(255, 255, 255, 0.11), 0 22px 46px -10px rgba(0, 0, 0, 0.85), 0 4px 14px rgba(0, 0, 0, 0.62)`.
   - **Zero `backdrop-filter: blur(...)`:** Prohibited across all windows and components to prevent Windows 11 transparent WebView2 desktop bleed-through artifacts.
2. **Flatten Nested Containers:**
   - **FORBIDDEN** to wrap sections or list containers inside secondary full-bordered cards.
   - Controls, telemetry strips, and list rows sit directly on the Matte Obsidian chassis using measured spacing (`8px` / `12px` / `14px` / `16px`) and `1px` hairline dividers (`rgba(255, 255, 255, 0.065)` for sections; `rgba(255, 255, 255, 0.09)` for vertical idle pill zones).
   - Recessed dark wells (`rgba(2, 3, 5, 0.76)` over `#020304` with `inset 0 1px 2px rgba(0, 0, 0, 0.7), 0 1px 0 rgba(255, 255, 255, 0.045)`) are strictly scoped to recessed search pills, slider/progress tracks, thumbnail frames, and compact segmented tracks.
3. **Glowing Active Indicator & Cool Periwinkle Accent (`#8B9DFF`):**
   - Active items use a thin glowing bar (`3px` vertical bar on list rows, `2px` horizontal bar under segmented tabs or focused dock slots, `box-shadow: 0 0 12px rgba(139, 157, 255, 0.55)`) animated with Framer Motion `layoutId` and paired with `#F8FAFC` foregrounds.
   - Inactive items remain calm monochrome (`#949BA8` readable text, `#646B78` muted dividers/disabled accents) with zero decorative icon boxes.
4. **Progressive Disclosure on Hover:**
   - Secondary row actions (`Pin`, `Unpin`, `Dismiss`, `Copy`, `Delete`, `Close`) remain hidden while idle (`opacity-0`) and reveal smoothly on row hover or keyboard focus (`group-hover:opacity-100 group-focus-within:opacity-100 focus-visible:opacity-100`).
5. **Concentric Radii & Tactile Curves:**
   - Inner radii follow `R_inner = max(0, R_outer - padding)`.
   - `font-variant-numeric: tabular-nums` (`.tabular-nums`) is mandatory on all clocks, dates, timers, percentages, frequencies, and memory metrics.
   - CSS micro-transitions run at `150ms` using `cubic-bezier(0.22, 1, 0.36, 1)` (`--ease-out-expo`), with `whileTap={{ scale: 0.95 }}` / `.tactile-press` feedback on interactive controls.

---

## 3. Architectural Invariants (`AGENTS.md` Lock)

- **Strict 2-Window Canvas Bounds:**
  - `top-pill`: `476x276` fixed transparent HWND (`src/windows/top-pill/`).
  - `bottom-dock`: `1380x560` fixed transparent HWND (`src/windows/bottom-dock/`).
- **Zero-Resize & Numeric-Only Morph Springs:** Never call `window.set_size()` and never animate `width` or `height` with `"auto"` or `"fit-content"`. All Framer Motion morph targets remain strictly numeric (`width`, `height`, `borderRadius`).
- **Hit-Tester Precision:** All interactive bounds reported via `set_top_pill_interactive_rects` and `set_bottom_dock_interactive_rects` remain derived from live DOM `getBoundingClientRect()` and bounded morph metrics.
- **Terminology & Copy Discipline:** Zero forbidden third-party brand or island names, and zero em dash characters (`R-02`) anywhere in docs, tokens, code, comments, or UI copy.

---

## 4. Design Tokens & Concentric Geometry

| Token | Role | Value | Purpose (R-31) |
| :--- | :--- | :--- | :--- |
| `--surface-chassis` | Primary chassis (`top-pill`, 3 `bottom-dock` islands, menus) | `linear-gradient(180deg, #0D0E12 0%, #07080B 55%, #040507 100%)` | Anodized matte-black hardware depth without WebView2 blur bleed-through. |
| `--chassis-border` | Perimeter hairline border | `rgba(255, 255, 255, 0.075)` | Defines crisp obsidian edges over bright and dark wallpapers. |
| `--chassis-shadow` | Specular top rim + deep float shadow | `inset 0 1px 0 0 rgba(255, 255, 255, 0.11), 0 22px 46px -10px rgba(0, 0, 0, 0.85), 0 4px 14px rgba(0, 0, 0, 0.62)` | Anchors hardware elevation with a subtle top rim and deep shadow separation. |
| `--surface-well` | Recessed search pill, slider tracks, thumbnail frames, segmented track | `rgba(2, 3, 5, 0.76)` (`#020304`) + `inset 0 1px 2px rgba(0, 0, 0, 0.7), 0 1px 0 rgba(255, 255, 255, 0.045)` | Sinks input wells and slider tracks visibly below the chassis plane. |
| `--surface-hover` | Pointer hover row wash | `rgba(255, 255, 255, 0.06)` (`#12141B`) | Subtle, low-glare pointer feedback across obsidian rows. |
| `--surface-selected` | Selected row / active control wash | `linear-gradient(90deg, rgba(139, 157, 255, 0.13) 0%, rgba(255, 255, 255, 0.02) 100%)` | Extends focus softly from the glowing active indicator bar across the row. |
| `--hairline-divider` | Section & row separator | `rgba(255, 255, 255, 0.065)` (idle vertical zone hairline `rgba(255, 255, 255, 0.09)`) | Separates telemetry zones and list rows without enclosing boxes. |
| `--accent-periwinkle` | Signature focus accent | `#8B9DFF` (`0 0 12px rgba(139, 157, 255, 0.55)` on active bars) | Dose-capped (R-13) focus accent for active bars, volume fill, and focused dock indicators. |
| `--text-primary` | Crisp active labels & metrics | `#F8FAFC` | High-contrast primary headings, active items, and dominant telemetry readouts. |
| `--text-body` | Body descriptions | `#CBD5E1` | Readable notification descriptions and primary row titles when unselected. |
| `--text-secondary` | Secondary readable text & metadata | `#949BA8` | WCAG AA compliant (`> 6.8:1` on chassis) timestamps, inactive tabs, and helper text. |
| `--text-muted` | Disabled & muted glyphs | `#646B78` | Muted placeholders, disabled controls, and subtle divider icons. |
| `--accent-emerald` | Semantic active/charging | `#34D399` | Charging indicator, connected dot, Pomodoro focus CTA (`#040507` label). |
| `--accent-amber` | Semantic break/warning | `#FBBF24` | Pomodoro break state (`#040507` label), pinned marker, caution notices. |
| `--accent-crimson` | Semantic mute/low/destructive | `#F87171` | Muted audio state, battery `<= 20%`, close/quit hover states. |

### Ergonomic Scale Presets & Concentric Radii (`R_inner = max(0, R_outer - padding)`)

Base presets below apply at `100%` manual scale (`topPillScalePercent` / `bottomDockScalePercent` adjust from `75%` to `115%` in `5%` increments with floor guards `idleHeight >= 24px` for `top-pill` and `>= 36px` for `bottom-dock`).

| Context | Compact | Default | Large | Concentric Inner Radius |
| :--- | :--- | :--- | :--- | :--- |
| Top Pill Idle (`H` / `R`) | `28px` / `14px` | `34px` / `17px` | `40px` / `20px` | `full` inside `3px`-`5px` vertical pad |
| Top Pill Expanded (`W` x `MaxH` / `R`) | `432x256` / `24px` | `454x264` / `28px` | `466x266` / `30px` | `14px` inside `14px` body pad |
| Top Pill HUD (`W` x `H` / `R`) | `276x42` / `21px` | `304x48` / `24px` | `328x52` / `26px` | `8px` progress bar (`full`) |
| Bottom Dock Idle (`H` / `R`) | `44px` / `22px` | `50px` / `25px` | `56px` / `28px` | Side triggers `rounded-full`; app tiles `12px`-`14px` |
| Unified Top Split Row (`H` / `R` / Gap) | `34px` / `17px` / `6px` | `38px` / `19px` / `8px` | `42px` / `21px` / `10px` | Safety floor `28px` at `75%` scale; all 4 capsules share exact `y` and `H` |
| Bottom Dock App Slot / Icon | `32px` / `22px` | `36px` / `25px` | `42px` / `29px` | `12px` slot radius (`28/32/36px` slots and `20/22/25px` icons in Top Split) |
| Bottom Dock Expanded Island (`R`) | `18px` | `20px` | `22px` | `10px` (`p-3.5` `14px` pad) |
| Segmented Well (`12px` R) -> Pill | `12px` outer | `2px` pad | `10px` inner | Exact `12 - 2 = 10px` |
| Switcher / Preview Card -> Frame | `12px` outer | `6px` pad | `6px` inner | Exact `12 - 6 = 6px` |

---

## 5. Dimensional Duotone Iconography & Motion Choreography

- **Dimensional Duotone Recipe (`src/components/icons/ShellIcons.tsx`):**
  - Every shell SVG uses a `24x24` grid with a `fill="currentColor" fillOpacity={0.2}` primary volume body, `strokeWidth={1.95}`-`2.1` crisp exterior contours, and secondary highlight/accent geometry so telemetry, media, audio, and system controls match the tactile depth of the battery glyph.
  - Active/selected controls (`active={true}`) receive a subtle inner tint and restrained `drop-shadow(0 0 6px <accent>)` restricted strictly to active focus states (R-13).
- **Calibrated Spring Presets (`src/stores/shellCustomization.ts`):**
  - `smooth` (default): `type: "spring", stiffness: 360, damping: 30, mass: 0.85`
  - `snappy`: `type: "spring", stiffness: 480, damping: 34, mass: 0.75`
  - `reduced`: Fast `120ms` non-bouncing tween (`duration: 0.12, ease: [0.22, 1, 0.36, 1]`) for morph/content transitions while honoring `prefers-reduced-motion: reduce`.
- **Coordinated Panel Transitions:**
  - Expanding `top-pill` panels and `bottom-dock` island shelves animate internal content via `AnimatePresence` (`initial={{ opacity: 0, scale: 0.96, y: 4 }}`, `animate={{ opacity: 1, scale: 1, y: 0 }}`, `exit={{ opacity: 0, scale: 0.97, y: 2 }}`, `duration: 0.16, ease: [0.22, 1, 0.36, 1]`).
  - Active indicator bars (`top-pill` tabs, Stash subtabs, Left/Right island toggles, Search & Switcher focus, Settings tabs & `SegmentedPills`) share Framer Motion `layoutId` transitions.
  - Interactive buttons apply `whileTap={{ scale: 0.95 }}` (or `.tactile-press`) and Volume/Brightness/CPU/RAM/Battery progress bars interpolate smoothly via GPU-composited `scaleX` springs.

---

## 6. Accessibility & Purpose Gate (R-31 / R-32 / R-39)

- **Keyboard & Focus:** Native `<button>` controls for actions (and `role="button" tabIndex={0}` with Enter/Space handlers where nested row action buttons prevent native `<button>` nesting), visible periwinkle `:focus-visible` ring (`1.5px solid rgba(139, 157, 255, 0.78)`), `cursor: pointer` on interactive controls, `cursor: not-allowed` when disabled, `aria-label` on icon-only controls, and `aria-hidden="true"` on decorative icons/bars.
- **Purpose Log (R-31):**
  - *Stealth Matte Obsidian chassis + restrained top rim:* Separates shell hardware sharply from bright or dark Windows 11 wallpapers without `backdrop-filter` bleed-through.
  - *Pure CSS multi-theme & layout tokens (`data-theme`, `data-shape`, `data-border`, `data-accent`, `data-pill-layout`, `data-dock-layout`):* Supports 5 material themes (`obsidian` default, `liquid-glass`, `daylight-glass`, `cyber-hud`, `warm-studio`), 3 concentric shape profiles (`pill`, `squircle`, `sharp` mirrored in numeric per-corner morph radii), 2 border weights (`subtle`, `crisp`), Top Pill Notch mode with theme-matched concave wings, and Bottom Dock Floating / Attached Island / Full-Width Bar / Top Split modes at 60fps with zero `backdrop-filter: blur(...)`.
  - *Unified Top Split (`top-floating-split`) spatial discipline:* Suppresses the `top-pill` window while keeping its HWND alive, renders all 4 capsules inside a 3-column symmetrical CSS grid (`grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)]`) so `TopPillCore` stays locked to exact screen center and pushes neighbors outward in the same frame, clamps the right-side Apps Dock to `computeTopSplitAppsMaxWidth` with horizontal wheel scroll so `RightIsland` stays inside the viewport, unfolds all shelves downward, and shows a single centered top edge indicator when hidden.
  - *Calibrated sizing + manual scale (`75%`-`115%`):* Keeps resting pills compact on 1080p laptops while allowing fine-grained scaling on high-DPI monitors inside the fixed `476x276` and `1380x560` canvases.
  - *Layered duotone SVG icons:* Eliminates thin 1px wireframe flatness so every icon carries hardware weight equal to the battery glyph.
  - *Coordinated `0.16s` reveals + `layoutId` indicators:* Prevents abrupt interior pop-in during container morphs and gives continuous spatial feedback across active states.
