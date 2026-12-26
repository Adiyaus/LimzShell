use std::collections::HashMap;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

#[cfg(test)]
use crate::models::ProcessUsage;
use crate::models::{AppResourceUsage, RunningApp};

pub const PROCESS_TABLE_IDLE_COOLDOWN: Duration = Duration::from_secs(10);

pub fn normalize_app_key(process_or_path: &str) -> String {
    let base = Path::new(process_or_path.trim())
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(process_or_path.trim());
    let lower = base.to_ascii_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
}

/// Decides whether the lazy `sysinfo::System` process table should be dropped after idle cooldown.
pub fn should_release_process_table(
    has_process_table: bool,
    include_processes: bool,
    last_used_at: Option<Instant>,
    now: Instant,
    cooldown: Duration,
) -> bool {
    if !has_process_table || include_processes {
        return false;
    }
    match last_used_at {
        None => true,
        Some(ts) => now.saturating_duration_since(ts) >= cooldown,
    }
}

#[derive(Debug, Clone)]
pub struct ProcessSample {
    pub pid: u32,
    pub name: String,
    pub cpu_percent: f32,
    pub memory_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct SystemMetricsSample {
    pub cpu_usage_percent: f32,
    pub memory_used_mb: u64,
    pub memory_total_mb: u64,
    pub memory_usage_percent: f32,
    pub uptime_secs: u64,
    pub process_samples: Vec<ProcessSample>,
}

pub struct SystemMetricsInner {
    sys: System,
    proc_sys: Option<System>,
    last_proc_query_at: Option<Instant>,
}

impl SystemMetricsInner {
    pub fn new() -> Self {
        let mut sys = System::new();
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        Self {
            sys,
            proc_sys: None,
            last_proc_query_at: None,
        }
    }

    pub fn sample(&mut self, include_processes: bool, now: Instant) -> SystemMetricsSample {
        self.sys.refresh_memory();
        self.sys.refresh_cpu_usage();

        let process_samples = if include_processes {
            let proc_sys = self.proc_sys.get_or_insert_with(System::new);
            proc_sys.refresh_processes_specifics(
                ProcessesToUpdate::All,
                true,
                ProcessRefreshKind::nothing().with_cpu().with_memory(),
            );
            self.last_proc_query_at = Some(now);

            let cpu_count = self.sys.cpus().len().max(1) as f32;
            proc_sys
                .processes()
                .iter()
                .map(|(pid, proc_info)| ProcessSample {
                    pid: pid.as_u32(),
                    name: proc_info.name().to_string_lossy().into_owned(),
                    cpu_percent: (proc_info.cpu_usage() / cpu_count).max(0.0),
                    memory_bytes: proc_info.memory(),
                })
                .collect()
        } else {
            if should_release_process_table(
                self.proc_sys.is_some(),
                false,
                self.last_proc_query_at,
                now,
                PROCESS_TABLE_IDLE_COOLDOWN,
            ) {
                self.proc_sys = None;
                self.last_proc_query_at = None;
            }
            Vec::new()
        };

        let memory_total_mb = self.sys.total_memory() / (1024 * 1024);
        let memory_used_mb = self.sys.used_memory() / (1024 * 1024);
        let memory_usage_percent = if memory_total_mb > 0 {
            (memory_used_mb as f32 / memory_total_mb as f32) * 100.0
        } else {
            0.0
        };

        SystemMetricsSample {
            cpu_usage_percent: self.sys.global_cpu_usage(),
            memory_used_mb,
            memory_total_mb,
            memory_usage_percent,
            uptime_secs: System::uptime(),
            process_samples,
        }
    }
}

impl Default for SystemMetricsInner {
    fn default() -> Self {
        Self::new()
    }
}

pub struct SystemSharedState {
    inner: Mutex<SystemMetricsInner>,
}

impl Default for SystemSharedState {
    fn default() -> Self {
        Self {
            inner: Mutex::new(SystemMetricsInner::new()),
        }
    }
}

impl SystemSharedState {
    pub fn sample_metrics(
        &self,
        include_processes: bool,
        now: Instant,
    ) -> Result<SystemMetricsSample, String> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| String::from("System state lock poisoned"))?;
        Ok(inner.sample(include_processes, now))
    }
}

#[cfg(test)]
pub fn rank_top_processes(mut rows: Vec<ProcessUsage>, limit: usize) -> Vec<ProcessUsage> {
    rows.retain(|p| p.pid != 0 && !p.name.trim().is_empty());
    rows.sort_by(|a, b| {
        b.cpu_percent
            .partial_cmp(&a.cpu_percent)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.memory_mb.cmp(&a.memory_mb))
            .then_with(|| a.name.cmp(&b.name))
    });
    rows.truncate(limit);
    rows
}

pub fn format_clean_app_name(
    app_key: &str,
    exe_path: Option<&str>,
    window_title: Option<&str>,
) -> String {
    let key = app_key.trim().to_ascii_lowercase();
    let known = match key.as_str() {
        "chrome" => Some("Google Chrome"),
        "msedge" => Some("Microsoft Edge"),
        "firefox" => Some("Firefox"),
        "brave" => Some("Brave"),
        "opera" => Some("Opera"),
        "code" => Some("Visual Studio Code"),
        "antigravity" => Some("Antigravity"),
        "cursor" => Some("Cursor"),
        "windsurf" => Some("Windsurf"),
        "explorer" => Some("File Explorer"),
        "windowsterminal" | "wt" => Some("Windows Terminal"),
        "powershell" | "pwsh" => Some("PowerShell"),
        "cmd" => Some("Command Prompt"),
        "notepad" => Some("Notepad"),
        "taskmgr" => Some("Task Manager"),
        "spotify" => Some("Spotify"),
        "discord" => Some("Discord"),
        "slack" => Some("Slack"),
        "telegram" => Some("Telegram"),
        "whatsapp" => Some("WhatsApp"),
        "obsidian" => Some("Obsidian"),
        "figma" => Some("Figma"),
        "steam" => Some("Steam"),
        "vlc" => Some("VLC Media Player"),
        "notion" => Some("Notion"),
        _ => None,
    };
    if let Some(name) = known {
        return name.to_string();
    }

    let key_alnum: String = key.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if let Some(title) = window_title {
        if let Some(tail) = title
            .rsplit(" \u{2014} ")
            .next()
            .filter(|s| *s != title)
            .or_else(|| title.rsplit(" - ").next().filter(|s| *s != title))
        {
            let trimmed = tail.trim();
            let tail_alnum: String = trimmed
                .to_ascii_lowercase()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric())
                .collect();
            if !trimmed.is_empty()
                && trimmed.len() <= 36
                && !key_alnum.is_empty()
                && (tail_alnum == key_alnum || tail_alnum.contains(&key_alnum))
            {
                return trimmed.to_string();
            }
        }
    }

    let stem = exe_path
        .and_then(|p| Path::new(p).file_stem().and_then(|s| s.to_str()))
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(if app_key.trim().is_empty() {
            "Application"
        } else {
            app_key.trim()
        });

    let words: Vec<String> = stem
        .split(['_', '-'])
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                Some(first) => {
                    format!("{}{}", first.to_uppercase(), chars.as_str())
                }
                None => String::new(),
            }
        })
        .collect();
    if words.is_empty() {
        String::from("Application")
    } else {
        words.join(" ")
    }
}

pub fn aggregate_running_app_usage(
    open_apps: &[RunningApp],
    processes: &[ProcessSample],
) -> Vec<AppResourceUsage> {
    struct AppAccumulator<'a> {
        primary: &'a RunningApp,
        memory_bytes: u64,
        cpu_percent: f32,
        process_count: u32,
    }

    let mut grouped: HashMap<String, AppAccumulator<'_>> = HashMap::new();
    for win in open_apps {
        let key = win.app_key.trim().to_ascii_lowercase();
        if key.is_empty() {
            continue;
        }
        grouped
            .entry(key)
            .and_modify(|acc| {
                let replace = (win.is_focused && !acc.primary.is_focused)
                    || (win.is_focused == acc.primary.is_focused
                        && !win.is_minimized
                        && acc.primary.is_minimized)
                    || (acc.primary.icon_base64.is_none() && win.icon_base64.is_some());
                if replace {
                    acc.primary = win;
                }
            })
            .or_insert(AppAccumulator {
                primary: win,
                memory_bytes: 0,
                cpu_percent: 0.0,
                process_count: 0,
            });
    }

    for proc_item in processes {
        if proc_item.pid == 0 {
            continue;
        }
        let key = normalize_app_key(&proc_item.name);
        if let Some(acc) = grouped.get_mut(&key) {
            acc.memory_bytes = acc.memory_bytes.saturating_add(proc_item.memory_bytes);
            acc.cpu_percent += proc_item.cpu_percent.max(0.0);
            acc.process_count = acc.process_count.saturating_add(1);
        }
    }

    let mut rows: Vec<AppResourceUsage> = grouped
        .into_iter()
        .map(|(app_key, acc)| AppResourceUsage {
            app_key: app_key.clone(),
            name: format_clean_app_name(
                &app_key,
                acc.primary.executable_path.as_deref(),
                Some(acc.primary.title.as_str()),
            ),
            icon_base64: acc.primary.icon_base64.clone(),
            memory_mb: acc.memory_bytes / (1024 * 1024),
            cpu_percent: (acc.cpu_percent * 10.0).round() / 10.0,
            process_count: acc.process_count.max(1),
        })
        .collect();

    rows.sort_by(|a, b| {
        b.memory_mb
            .cmp(&a.memory_mb)
            .then_with(|| {
                b.cpu_percent
                    .partial_cmp(&a.cpu_percent)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_top_processes_sorts_by_cpu_then_memory_and_excludes_idle_pid_zero() {
        let rows = vec![
            ProcessUsage {
                pid: 0,
                name: "System Idle Process".into(),
                cpu_percent: 90.0,
                memory_mb: 0,
            },
            ProcessUsage {
                pid: 100,
                name: "chrome.exe".into(),
                cpu_percent: 12.5,
                memory_mb: 600,
            },
            ProcessUsage {
                pid: 200,
                name: "code.exe".into(),
                cpu_percent: 12.5,
                memory_mb: 950,
            },
            ProcessUsage {
                pid: 300,
                name: "rust-analyzer.exe".into(),
                cpu_percent: 28.0,
                memory_mb: 400,
            },
        ];

        let top = rank_top_processes(rows, 2);
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].pid, 300);
        assert_eq!(top[1].pid, 200);
    }

    #[test]
    fn format_clean_app_name_normalizes_known_apps_titles_and_fallbacks() {
        assert_eq!(
            format_clean_app_name(
                "chrome",
                Some("C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe"),
                Some("Docs - Google Chrome")
            ),
            "Google Chrome"
        );
        assert_eq!(
            format_clean_app_name(
                "antigravity",
                Some("C:\\Antigravity.exe"),
                Some("main.rs - LimzShell - Antigravity")
            ),
            "Antigravity"
        );
        assert_eq!(
            format_clean_app_name(
                "obsidian",
                Some("C:\\Obsidian.exe"),
                Some("Notes - Obsidian v1.6")
            ),
            "Obsidian"
        );
        assert_eq!(
            format_clean_app_name("my_custom_editor", Some("C:\\my_custom_editor.exe"), None),
            "My Custom Editor"
        );
    }

    #[test]
    fn aggregate_running_app_usage_groups_child_processes_and_filters_headless() {
        let open_apps = vec![
            RunningApp {
                hwnd: 1,
                title: "GitHub - Google Chrome".into(),
                process_name: "chrome.exe".into(),
                executable_path: Some("C:\\chrome.exe".into()),
                icon_base64: Some("data:image/png;base64,chrome".into()),
                is_minimized: false,
                is_focused: true,
                app_key: "chrome".into(),
            },
            RunningApp {
                hwnd: 2,
                title: "LimzShell - Visual Studio Code".into(),
                process_name: "Code.exe".into(),
                executable_path: Some("C:\\Code.exe".into()),
                icon_base64: None,
                is_minimized: false,
                is_focused: false,
                app_key: "code".into(),
            },
        ];

        let procs = vec![
            ProcessSample {
                pid: 10,
                name: "chrome.exe".into(),
                cpu_percent: 2.0,
                memory_bytes: 600 * 1024 * 1024,
            },
            ProcessSample {
                pid: 11,
                name: "chrome.exe".into(),
                cpu_percent: 1.5,
                memory_bytes: 424 * 1024 * 1024,
            },
            ProcessSample {
                pid: 12,
                name: "chrome.exe".into(),
                cpu_percent: 0.5,
                memory_bytes: 512 * 1024,
            },
            ProcessSample {
                pid: 20,
                name: "Code.exe".into(),
                cpu_percent: 3.1,
                memory_bytes: 1800 * 1024 * 1024,
            },
            ProcessSample {
                pid: 21,
                name: "Code.exe".into(),
                cpu_percent: 0.9,
                memory_bytes: 300 * 1024 * 1024,
            },
            ProcessSample {
                pid: 30,
                name: "svchost.exe".into(),
                cpu_percent: 8.0,
                memory_bytes: 900 * 1024 * 1024,
            },
        ];

        let grouped = aggregate_running_app_usage(&open_apps, &procs);
        assert_eq!(grouped.len(), 2);
        assert_eq!(grouped[0].app_key, "code");
        assert_eq!(grouped[0].name, "Visual Studio Code");
        assert_eq!(grouped[0].memory_mb, 2100);
        assert_eq!(grouped[0].process_count, 2);

        assert_eq!(grouped[1].app_key, "chrome");
        assert_eq!(grouped[1].name, "Google Chrome");
        assert_eq!(grouped[1].memory_mb, 1024);
        assert_eq!(grouped[1].process_count, 3);
        assert_eq!(
            grouped[1].icon_base64.as_deref(),
            Some("data:image/png;base64,chrome")
        );
    }

    #[test]
    fn should_release_process_table_respects_active_flag_and_idle_cooldown() {
        let t0 = Instant::now();
        let cooldown = Duration::from_secs(10);

        assert!(!should_release_process_table(
            false,
            false,
            Some(t0),
            t0 + Duration::from_secs(30),
            cooldown
        ));
        assert!(!should_release_process_table(
            true,
            true,
            Some(t0),
            t0 + Duration::from_secs(30),
            cooldown
        ));
        assert!(!should_release_process_table(
            true,
            false,
            Some(t0),
            t0 + Duration::from_secs(9),
            cooldown
        ));
        assert!(should_release_process_table(
            true,
            false,
            Some(t0),
            t0 + Duration::from_secs(10),
            cooldown
        ));
        assert!(should_release_process_table(
            true, false, None, t0, cooldown
        ));
    }

    #[test]
    fn system_metrics_inner_releases_idle_process_table_without_disturbing_cpu_or_memory() {
        let mut metrics = SystemMetricsInner::new();
        assert!(metrics.proc_sys.is_none());
        assert!(metrics.sys.processes().is_empty());

        let t0 = Instant::now();
        let s1 = metrics.sample(true, t0);
        assert!(metrics.proc_sys.is_some());
        assert!(metrics.sys.processes().is_empty());
        assert!(!s1.process_samples.is_empty());
        assert!(s1.memory_total_mb > 0);
        assert!(s1.memory_used_mb <= s1.memory_total_mb);
        assert!(s1.cpu_usage_percent.is_finite() && s1.cpu_usage_percent >= 0.0);
        assert!(
            s1.memory_usage_percent.is_finite() && (0.0..=100.0).contains(&s1.memory_usage_percent)
        );

        let s2 = metrics.sample(false, t0 + Duration::from_secs(4));
        assert!(s2.process_samples.is_empty());
        assert!(metrics.proc_sys.is_some());

        let s3 = metrics.sample(
            false,
            t0 + PROCESS_TABLE_IDLE_COOLDOWN + Duration::from_secs(1),
        );
        assert!(s3.process_samples.is_empty());
        assert!(metrics.proc_sys.is_none());
        assert!(metrics.sys.processes().is_empty());
        assert_eq!(s3.memory_total_mb, s1.memory_total_mb);
        assert!(s3.memory_used_mb > 0);
        assert!(s3.cpu_usage_percent.is_finite() && s3.cpu_usage_percent >= 0.0);

        let s4 = metrics.sample(
            true,
            t0 + PROCESS_TABLE_IDLE_COOLDOWN + Duration::from_secs(2),
        );
        assert!(metrics.proc_sys.is_some());
        assert!(!s4.process_samples.is_empty());
    }
}
