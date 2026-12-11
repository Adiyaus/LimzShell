use sysinfo::System;

use crate::models::{SystemStats, WindowInfo};

/// Collects lightweight CPU, memory, and uptime metrics via `sysinfo`.
#[tauri::command]
pub async fn get_system_stats() -> Result<SystemStats, String> {
    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();

    let memory_total_mb = sys.total_memory() / (1024 * 1024);
    let memory_used_mb = sys.used_memory() / (1024 * 1024);
    let memory_usage_percent = if memory_total_mb > 0 {
        (memory_used_mb as f32 / memory_total_mb as f32) * 100.0
    } else {
        0.0
    };

    Ok(SystemStats {
        cpu_usage_percent: sys.global_cpu_usage(),
        memory_used_mb,
        memory_total_mb,
        memory_usage_percent,
        uptime_secs: System::uptime(),
    })
}

/// Enumerates visible top-level desktop windows for the Dock and Switcher (Phase 2/4).
#[tauri::command]
pub async fn list_open_windows() -> Result<Vec<WindowInfo>, String> {
    Ok(Vec::new())
}
