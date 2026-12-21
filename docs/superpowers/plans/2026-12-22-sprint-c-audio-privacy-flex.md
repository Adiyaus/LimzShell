# Sprint C: Audio & Privacy Flex Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans and superpowers:test-driven-development.

**Goal:** Deliver v1.5.0 Sprint C (Audio & Privacy Flex) with strengthened Per-App Volume Mixer, Global Mic Mute with Top Pill HUD, and passive Registry-based Mic/Camera Privacy Dot, synced via `ts-rs`.

**Architecture:** Extend existing `commands/controls/audio.rs` with RAII COM MTA guard and capture-endpoint mute commands (`eConsole` + `eCommunications`), add a dedicated passive Registry worker in `os/privacy.rs` (`limzshell-privacy`, 1500ms `recv_timeout`, diff-only IPC, clean shutdown in `os/taskbar.rs`), and wire lean Stealth Matte Obsidian UI controls in `AudioMixerPanel`, `ControlCenterPanel`, `TopPillIdleView`, and `TopPillHudBanner`.

**Tech Stack:** Rust (`windows` 0.58 WASAPI + Win32 Registry, Tauri 2, `ts-rs`), React 19, TypeScript, Framer Motion, Zustand, Node built-in test runner.

**Spec:** User Sprint C prompt + `AGENTS.md` + `DESIGN.md`.

## Global Constraints

- Keep version at `1.4.1` (do not bump to `1.5.0` in Sprint C).
- Strict 2-window architecture (`top-pill` 476x276, `bottom-dock` 1380x560), zero `window.set_size()`, zero `backdrop-filter: blur(...)`, numeric-only morph springs.
- Passive webcam/mic detection ONLY via `HKCU\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\{webcam,microphone}` (including `NonPackaged`); never open physical camera devices.
- COM RAII guard (`CoInitializeEx(COINIT_MULTITHREADED)` handling `RPC_E_CHANGED_MODE`, `CoUninitialize` only on `S_OK`/`S_FALSE`); never hold raw COM pointers across `.await`.
- Zero new `.unwrap()`/`.expect()` in production Rust code; zero `any`, `@ts-ignore`, `@ts-expect-error` in TypeScript.
- All new IPC models derive `TS`, register in `ts_export.rs`, regenerate via `npm run generate:ipc`.

## Review Focus

- `list_audio_sessions` when no default output device exists (`E_NOTFOUND`): returns `Ok(vec![])`, not hard error.
- `get_microphone_status` when no capture device is attached: returns `MicrophoneStatus { available: false, muted: false, device_name: None }`.
- `AudioMixerPanel` slider drag during 2.5s poll: optimistic local override prevents jitter against in-flight poll responses.
- `os/privacy.rs` `NonPackaged` `#`-encoded paths and packaged AUMIDs: clean display names, deduplicated, capped at 4, active iff `LastUsedTimeStart > 0 && LastUsedTimeStop == 0`.
- `TopPillIdleView` + `useTopPillLayout`: zero extra width when privacy inactive; recalculates width when camera/mic dot appears alongside Caffeine/Media without clipping clock or battery.

---

### Task 1: IPC Models & `ts-rs` Registration
- Modify `src-tauri/src/models/mod.rs` to add `MicrophoneStatus` and `PrivacyIndicatorState` with `#[derive(TS)]` and unit tests for camelCase serialization.
- Modify `src-tauri/src/models/ts_export.rs` to export both types.
- Run `npm run generate:ipc` and update `src/types/ipc.ts` to re-export `MicrophoneStatus`, `PrivacyIndicatorState`, and add `SHELL_EVENTS.MIC_STATUS_CHANGED` and `SHELL_EVENTS.PRIVACY_STATUS_CHANGED`.

### Task 2: COM RAII Guard, Mixer Hardening & Global Mic Mute
- Modify `src-tauri/src/commands/controls/mod.rs` to add `ComMtaGuard` (`enter_com_mta()`) + `MIC_STATUS_CHANGED_EVENT`.
- Modify `src-tauri/src/commands/controls/audio.rs`:
  - Switch audio functions to `let _com = enter_com_mta();`.
  - Return `Ok(Vec::new())` in `list_audio_sessions` when default render endpoint is unavailable.
  - Add `read_microphone_status()`, `get_microphone_status`, `set_microphone_mute`, `toggle_microphone_mute` (syncing `eConsole` and distinct `eCommunications` capture endpoints, emitting `MIC_STATUS_CHANGED_EVENT`, and waking privacy monitor).
- Register new commands in `src-tauri/src/lib.rs`.
- TDD unit tests in `audio.rs` for `ComMtaGuard` HRESULT classification and capture role deduplication.

### Task 3: Passive Privacy Monitor (`src-tauri/src/os/privacy.rs`)
- Create `src-tauri/src/os/privacy.rs`:
  - Pure tested helpers: `is_consent_entry_active`, `clean_non_packaged_app_name`, `clean_packaged_app_name`, `normalize_active_app_names`, `has_privacy_state_changed`.
  - Passive `HKCU\...\ConsentStore\{microphone,webcam}` (+ `NonPackaged`) reader using `RegOpenKeyExW` / `RegEnumKeyExW` / `RegQueryValueExW`.
  - Dedicated `limzshell-privacy` worker thread (`recv_timeout(1500ms)`, diff-only emit `privacy-status-changed`), `init_privacy_subsystem`, `notify_privacy_refresh`, `shutdown_privacy_monitor`, and `get_privacy_status` command.
- Wire into `src-tauri/src/os/mod.rs`, `src-tauri/src/os/taskbar.rs` (`shutdown_and_restore`), and `src-tauri/src/lib.rs`.

### Task 4: Frontend Pure Helpers (TDD), Store, Icons & UI
- Create `src/windows/bottom-dock/audioPrivacyHelpers.ts` + `src/windows/bottom-dock/audioPrivacyHelpers.test.ts` (TDD: optimistic session merge, privacy tooltip formatting, mic HUD label).
- Update `src/stores/useShellStore.ts` (`micStatus`, `privacyStatus`).
- Add `IconMic` and `IconMicOff` to `src/components/icons/mediaIcons.tsx`.
- Update `src/windows/top-pill/topPillStateMachine.ts` (+ test) to support `"mic"` hardware HUD (including while `dockControlsOpen` is true).
- Update `src/windows/top-pill/components/TopPillHudBanner.tsx`, `TopPillIdleView.tsx`, `TopPillApp.tsx`, `useTopPillLayout.ts`, `useTopPillEvents.ts`.
- Update `src/windows/bottom-dock/hooks/useDockHitTestSync.ts`, `AudioMixerPanel.tsx` (2.5s open-only polling, optimistic drag merge, Mic Mute button), and `ControlCenterPanel.tsx` (1-click Mic Mute button + active privacy app indicator).

### Task 5: Docs, Full Verification & `/ponytail-review`
- Update `AGENTS.md` concisely with Sprint C modules/commands/events.
- Run all verification commands (`check:ipc`, `tsc --noEmit`, `npm run build`, `npm test`, `cargo fmt --check`, `cargo clippy`, `cargo test`, `cargo check --bins`).
- Perform `/ponytail-review` on final diff and verify all guardrails.
