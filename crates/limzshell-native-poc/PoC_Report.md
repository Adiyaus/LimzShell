# LimzShell v2.0 Phase 0 Native Top Pill PoC Report

This report summarizes the standalone Phase 0 proof of concept built in `crates/limzshell-native-poc/` on branch `feat/v2-native-poc`. The binary runs without WebView2, Tauri, or Chromium, and leaves all v1.7.1 source files in `src/`, `src-tauri/`, `package.json`, and `.github/` untouched.

## Architecture and dependencies

The crate compiles to a single native Windows executable (`windows_subsystem = "windows"` in release builds) using three direct crates:

- `windows = "0.58"` (Win32 windowing, HiDPI, D3D11, DXGI, Direct2D 1.1, DirectWrite, DirectComposition, DWM, and WinRT SMTC features only)
- `windows-core = "0.58"`
- `taffy = "0.7"` (resolved to `0.7.7`, Flexbox layout for idle and expanded pill states)

All modules stay scoped to the Top Pill PoC:

- `src/theme.rs`: Stealth Matte Obsidian color tokens (`#0D0E12 -> #07080B -> #040507`), `rgba(255, 255, 255, 0.14)` rim border, `#8B9DFF` Indigo accent, capsule dimensions (`34px` idle height / `17px` radius, `420x148px` expanded / `26px` radius), and `D2D1_COLOR_F` conversion.
- `src/spring.rs`: Two-substep semi-implicit Euler damped harmonic oscillator (`stiffness = 360`, `damping = 30`, `mass = 0.85`), `dt` clamped to `0.033s`, reduced-motion snap, and `PillAnimator::is_active()` settling detection.
- `src/layout.rs`: Taffy Flexbox trees for Idle (`186px..360px x 34px`) and Expanded (`420px x 148px`) layouts plus pure `hit_test_point` returning `Outside`, `PillBody`, `Prev`, `PlayPause`, `Next`, or `Close`.
- `src/graphics.rs`: D3D11 (hardware with WARP fallback) -> DXGI `CreateSwapChainForComposition` (`B8G8R8A8_UNORM`, `DXGI_ALPHA_MODE_PREMULTIPLIED`, `FLIP_SEQUENTIAL`) -> Direct2D 1.1 `ID2D1DeviceContext` (`D2D1_UNIT_MODE_DIPS`, Grayscale text antialiasing) -> DirectWrite cached formats with ellipsis trimming and tabular numerals -> DirectComposition visual commit. Vector glyphs (`Prev`, `Play`, `Pause`, `Next`, collapse chevron) render via `ID2D1PathGeometry1`. Device loss (`DXGI_ERROR_DEVICE_REMOVED`, `DXGI_ERROR_DEVICE_RESET`, `D2DERR_RECREATE_TARGET`) triggers automatic resource rebuild.
- `src/smtc.rs`: Event-driven WinRT `GlobalSystemMediaTransportControlsSessionManager` worker thread (COM MTA) subscribing to session, property, playback, and timeline events. Updates coalesce over `45ms` and notify the UI window via `PostMessageW(..., WM_APP_MEDIA_UPDATED, ...)`. Transport commands run on the worker thread so the UI thread never blocks on COM/WinRT.
- `src/window.rs`: Per-Monitor V2 DPI-aware frameless host (`WS_POPUP`, `WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`) anchored top-center at `4px` logical margin. Native click-through runs directly in `WM_NCHITTEST` (`HTTRANSPARENT` outside the morphing capsule, `HTCLIENT` inside) with no cursor polling thread. `WM_MOUSEACTIVATE` returns `MA_NOACTIVATE` so clicks do not steal focus. Clock timers align to the next minute boundary while idle and switch to `1000ms` only while expanded with active playback.
- `src/main.rs`: Hybrid message loop. When `animator.is_active()` is false, the thread renders any dirty frame and sleeps inside blocking `GetMessageW`. When morphing is active, the loop drains messages with `PeekMessageW`, steps the spring physics, renders, presents, commits DirectComposition, and syncs to monitor refresh via `DwmFlush`.

Production code enforces `#![cfg_attr(not(test), deny(clippy::unwrap_used))]` so Win32, COM, and layout errors are handled explicitly without panicking.

## Verification gate and measured metrics

All verification commands ran from the repository root after dot-sourcing `. .\use-env.ps1`:

| Check | Command | Result |
| :--- | :--- | :--- |
| Format | `cargo fmt --manifest-path crates/limzshell-native-poc/Cargo.toml -- --check` | Pass (exit 0) |
| Lint | `cargo clippy --manifest-path crates/limzshell-native-poc/Cargo.toml --all-targets -- -D warnings` | Pass (0 warnings) |
| Unit tests | `cargo test --manifest-path crates/limzshell-native-poc/Cargo.toml` | Pass (14/14 passed) |
| Release build | `cargo build --release --manifest-path crates/limzshell-native-poc/Cargo.toml` | Pass (exit 0) |
| Isolation | `git status -uall --short` | Only `crates/limzshell-native-poc/` and plan doc |

Release binary and local Windows 11 smoke-test measurements:

- Binary path: `crates/limzshell-native-poc/target/release/limzshell-native-poc.exe`
- Binary size: `493,568 bytes` (`482 KB`, `0.47 MB`)
- Idle Private Working Set (`\Process(limzshell-native-poc)\Working Set - Private`): `13.27 MB` (target `< 18 MB`)
- Idle CPU delta across consecutive 2-second idle windows: `0.0000s` (`0.0%` CPU)

Note on memory: `WorkingSet64` (`~50 MB`) includes shared OS and GPU driver DLL pages (`nvwgf2umx.dll`, `nvgpucomp64.dll`, `d2d1.dll`, `dwrite.dll`). Task Manager reports Private Working Set (`13.27 MB`). If future multi-window v2 work needs lower GPU driver residency, calling `IDXGIDevice3::Trim()` after idle transitions is available without changing the rendering architecture.

## How to run the PoC

Run the release executable directly from PowerShell or Explorer:

```powershell
.\crates\limzshell-native-poc\target\release\limzshell-native-poc.exe
```

Controls during testing:

- Left-click the capsule body: morph between Idle (`34px`) and Expanded (`420x148px`).
- Left-click `Prev`, `Play/Pause`, `Next` (when expanded with active media): send live SMTC transport commands without stealing focus.
- Left-click the top-right chevron button (or press `Esc` if focused): collapse back to Idle.
- Press `Ctrl+Alt+P`: toggle Idle <-> Expanded via global hotkey.
- Right-click anywhere on the capsule, or press `Ctrl+Alt+Q`: exit cleanly and release COM/Win32 resources.

## Manual Go/No-Go checklist (Windows 11 desktop)

Run these checks visually on your desktop with a media player (Spotify, Chrome/Edge YouTube, or VLC) open behind the pill:

- [ ] **Memory budget (`< 18 MB`):** Open Task Manager -> Details -> Memory (active private working set) for `limzshell-native-poc.exe` while idle and after several expand/collapse cycles. Confirm it stays below `18 MB`.
- [ ] **Zero idle CPU (`0.0%`):** Leave the pill idle for 15 seconds with no mouse movement. Confirm CPU reads `0%` in Task Manager.
- [ ] **Spring morph smoothness:** Click the pill repeatedly to morph Idle <-> Expanded and confirm smooth 120 FPS (or monitor refresh rate) expansion with clean cross-fade and zero clipped corners.
- [ ] **Native click-through (`WM_NCHITTEST`):** Click immediately outside the curved pill edges (within the `460x190` logical canvas, such as to the left/right of the `34px` idle pill). Confirm clicks pass directly to the desktop or window underneath.
- [ ] **Non-focus-stealing media controls:** Focus Notepad, VS Code, or a browser window, then click the pill and click `Play/Pause`, `Next`, and `Prev`. Confirm the underlying window stays focused and playback responds immediately.
- [ ] **Visual fidelity and DPI sharpness:** Inspect the Stealth Matte Obsidian vertical gradient, `1px` inset rim border (no dark alpha fringe halo), tabular clock alignment, ellipsis truncation on long track titles, and crisp vector glyphs at 100%, 125%, or 150% Windows DPI scaling.
