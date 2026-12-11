use tauri::AppHandle;

pub mod fullscreen;
pub mod hooks;
pub mod taskbar;
pub mod window_pos;

/// Initializes native Windows OS integration subsystems across Phases 1-4.
pub fn init_os_subsystems(_app: &AppHandle) {
    // Phase 1: Position `top-pill` on the primary monitor and start fullscreen watcher.
    // Phase 2: Position `bottom-dock` and attach monitor DPI scaling handlers.
    // Phase 3: Hide Windows taskbar (`Shell_TrayWnd`) and spawn `limzshell-watchdog.exe`.
    // Phase 4: Install `WH_KEYBOARD_LL` hook for `Win` and `Alt+Tab` overlays.
}
