use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use crate::commands::system::{is_safe_launcher_uri, strip_apps_folder_prefix};
use crate::models::InstalledApp;

const BILINGUAL_ALIAS_GROUPS: &[&[&str]] = &[
    &["kamera", "camera"],
    &["kalkulator", "calculator"],
    &["pengaturan", "settings"],
    &["foto", "photos", "photo"],
    &["catatan", "notepad"],
    &["jam", "clock"],
    &["kalender", "calendar"],
    &["cuaca", "weather"],
    &["toko", "store"],
    &[
        "rekam suara",
        "perekam suara",
        "sound recorder",
        "voice recorder",
    ],
    &["berkas", "penjelajah berkas", "file explorer"],
];

#[derive(Debug, Clone)]
pub struct AppIndexCandidate {
    pub name: String,
    pub launch_path: String,
    pub args: Option<String>,
    pub icon_base64: Option<String>,
    pub source: &'static str,
    pub dedup_target_hint: Option<String>,
}

/// Deduplicates requested icon paths case-insensitively and clamps to `max_batch`.
pub fn prepare_icon_batch_requests(paths: &[String], max_batch: usize) -> Vec<String> {
    let mut out = Vec::with_capacity(paths.len().min(max_batch));
    let mut seen = HashSet::new();
    for raw in paths {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_ascii_lowercase()) {
            out.push(trimmed.to_string());
            if out.len() >= max_batch {
                break;
            }
        }
    }
    out
}

pub fn is_app_index_stale(last_indexed_at: Option<Instant>, now: Instant, ttl: Duration) -> bool {
    match last_indexed_at {
        None => true,
        Some(ts) => now.saturating_duration_since(ts) >= ttl,
    }
}

/// Filters out uninstaller entries, documentation/help links, and LimzShell itself
/// without blocking legitimate apps like Revo Uninstaller or Dell SupportAssist.
pub fn is_noise_shortcut_name(name: &str) -> bool {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() || lower.contains("limzshell") {
        return true;
    }

    const EXACT_NOISE: &[&str] = &[
        "uninstall",
        "remove",
        "hapus",
        "repair",
        "readme",
        "read me",
        "help",
        "manual",
        "manuals",
        "documentation",
        "website",
        "changelog",
        "release notes",
        "license",
    ];
    if EXACT_NOISE.contains(&lower.as_str()) {
        return true;
    }

    const PREFIX_NOISE: &[&str] = &[
        "uninstall ",
        "remove ",
        "hapus ",
        "repair ",
        "visit ",
        "help ",
    ];
    if PREFIX_NOISE.iter().any(|prefix| lower.starts_with(prefix)) {
        return true;
    }

    const PHRASE_NOISE: &[&str] = &["release notes", "read me", "changelog"];
    if PHRASE_NOISE.iter().any(|p| lower.contains(p)) {
        return true;
    }

    lower
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| {
            matches!(
                word,
                "readme" | "documentation" | "website" | "help" | "manuals" | "license"
            )
        })
}

/// Filters real uninstaller stub executables while allowing apps like `RevoUnin.exe` or `SupportAssist.exe`.
pub fn is_noise_executable_target(launch_path: &str, args: Option<&str>) -> bool {
    let lower = launch_path.trim().to_ascii_lowercase();
    let basename = Path::new(&lower)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&lower);

    if matches!(basename, "uninst.exe" | "uninstall.exe") {
        return true;
    }
    if let Some(mid) = basename
        .strip_prefix("unins")
        .and_then(|s| s.strip_suffix(".exe"))
    {
        if !mid.is_empty() && mid.bytes().all(|b| b.is_ascii_digit()) {
            return true;
        }
    }
    if basename == "msiexec.exe" {
        if let Some(arg_str) = args {
            let arg_lower = arg_str.to_ascii_lowercase();
            return arg_lower
                .split_whitespace()
                .any(|tok| tok == "/x" || tok.starts_with("/x{") || tok == "-x");
        }
        return true;
    }
    false
}

/// Rejects document, script, and installer targets while allowing `.exe`/`.msc`, `shell:AppsFolder\`, and safe launcher URIs.
pub fn is_valid_launch_target(launch_path: &str) -> bool {
    let trimmed = launch_path.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    if lower.starts_with("shell:appsfolder\\") || is_safe_launcher_uri(trimmed) {
        return true;
    }
    if lower.contains("://") || lower.starts_with("javascript:") || lower.starts_with("file:") {
        return false;
    }
    if lower.ends_with("msiexec.exe") || lower.contains("\\msiexec.exe") {
        return false;
    }
    const DOC_EXTS: &[&str] = &[
        ".txt", ".md", ".pdf", ".chm", ".hlp", ".html", ".htm", ".url", ".rtf", ".doc", ".docx",
        ".bat", ".cmd", ".ps1", ".psm1", ".psd1", ".vbs", ".vbe", ".js", ".jse", ".wsf", ".wsh",
        ".hta", ".scr", ".pif", ".reg", ".com", ".cpl", ".msp", ".lnk",
    ];
    !DOC_EXTS.iter().any(|ext| lower.ends_with(ext))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrlShortcut {
    pub url: String,
    pub icon_file: Option<String>,
    pub icon_index: i32,
}

/// Parses a trusted Start Menu `.url` shortcut (`[InternetShortcut]`) and accepts only safe launcher URIs.
pub fn parse_start_menu_url_shortcut(contents: &str) -> Option<ParsedUrlShortcut> {
    let mut in_section = false;
    let mut url: Option<String> = None;
    let mut icon_file: Option<String> = None;
    let mut icon_index = 0i32;

    for raw_line in contents.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_section = line.eq_ignore_ascii_case("[InternetShortcut]");
            continue;
        }
        if !in_section {
            continue;
        }
        let Some((key, val)) = line.split_once('=') else {
            continue;
        };
        let key_trimmed = key.trim();
        let val_trimmed = val.trim();
        if key_trimmed.eq_ignore_ascii_case("URL") {
            url = Some(val_trimmed.to_string());
        } else if key_trimmed.eq_ignore_ascii_case("IconFile") && !val_trimmed.is_empty() {
            icon_file = Some(val_trimmed.to_string());
        } else if key_trimmed.eq_ignore_ascii_case("IconIndex") {
            icon_index = val_trimmed.parse::<i32>().unwrap_or(0);
        }
    }

    let candidate_url = url?;
    if !is_safe_launcher_uri(&candidate_url) {
        return None;
    }
    Some(ParsedUrlShortcut {
        url: candidate_url,
        icon_file,
        icon_index,
    })
}

pub fn should_skip_app_path_exe(exe_path: &str) -> bool {
    let lower = exe_path.trim().to_ascii_lowercase();
    let basename = Path::new(&lower)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(&lower);
    matches!(
        basename,
        "cmd.exe"
            | "cscript.exe"
            | "wscript.exe"
            | "mshta.exe"
            | "msiexec.exe"
            | "rundll32.exe"
            | "regsvr32.exe"
            | "dllhost.exe"
            | "conhost.exe"
            | "iediagcmd.exe"
            | "ieinstal.exe"
            | "setup.exe"
            | "install.exe"
            | "limzshell.exe"
            | "limzshell-watchdog.exe"
    )
}

/// Merges and deduplicates `.lnk` and `AppsFolder` app candidates by normalized name, target+args, AUMID, and exe path.
pub fn merge_and_deduplicate_apps(candidates: Vec<AppIndexCandidate>) -> Vec<InstalledApp> {
    let mut seen_names: HashMap<String, usize> = HashMap::new();
    let mut seen_targets: HashMap<String, usize> = HashMap::new();
    let mut seen_aumids: HashMap<String, usize> = HashMap::new();
    let mut seen_exes_no_args: HashMap<String, usize> = HashMap::new();
    let mut results: Vec<InstalledApp> = Vec::new();

    for cand in candidates {
        let trimmed_name = cand.name.trim();
        let trimmed_launch = cand.launch_path.trim();
        if trimmed_name.is_empty()
            || is_noise_shortcut_name(trimmed_name)
            || !is_valid_launch_target(trimmed_launch)
        {
            continue;
        }

        let name_key = trimmed_name.to_ascii_lowercase();
        let args_norm = cand
            .args
            .as_deref()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let target_key = format!("{}::{}", trimmed_launch.to_ascii_lowercase(), args_norm);
        let aumid_key = strip_apps_folder_prefix(trimmed_launch).map(|s| s.to_ascii_lowercase());
        let exe_no_args_key = if args_norm.is_empty() {
            cand.dedup_target_hint
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    if strip_apps_folder_prefix(trimmed_launch).is_none() {
                        Some(trimmed_launch)
                    } else {
                        None
                    }
                })
                .map(|s| s.to_ascii_lowercase())
        } else {
            None
        };

        let existing_idx = seen_names
            .get(&name_key)
            .copied()
            .or_else(|| seen_targets.get(&target_key).copied())
            .or_else(|| aumid_key.as_ref().and_then(|k| seen_aumids.get(k).copied()))
            .or_else(|| {
                exe_no_args_key
                    .as_ref()
                    .and_then(|k| seen_exes_no_args.get(k).copied())
            });

        if let Some(idx) = existing_idx {
            if results[idx].icon_base64.is_none() && cand.icon_base64.is_some() {
                results[idx].icon_base64 = cand.icon_base64;
            }
            continue;
        }

        let idx = results.len();
        seen_names.insert(name_key, idx);
        seen_targets.insert(target_key, idx);
        if let Some(aumid) = aumid_key {
            seen_aumids.insert(aumid, idx);
        }
        if let Some(exe) = exe_no_args_key {
            seen_exes_no_args.insert(exe, idx);
        }

        results.push(InstalledApp {
            id: String::new(),
            name: trimmed_name.to_string(),
            launch_path: trimmed_launch.to_string(),
            args: cand.args,
            icon_base64: cand.icon_base64,
            source: cand.source.to_string(),
        });
    }

    results.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
    });
    for (i, app) in results.iter_mut().enumerate() {
        app.id = format!("app-{i}");
    }
    results
}

/// Expands a search query with bidirectional Indonesian <-> English Windows app aliases.
pub fn expand_bilingual_query_terms(raw_query: &str) -> Vec<String> {
    let q = raw_query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }

    let mut terms = vec![q.clone()];
    for group in BILINGUAL_ALIAS_GROUPS {
        let matched = group.iter().any(|alias| {
            *alias == q
                || (q.len() >= 3 && alias.starts_with(&q))
                || (alias.len() >= 3 && q.contains(alias))
        });
        if matched {
            for alias in *group {
                let s = (*alias).to_string();
                if !terms.contains(&s) {
                    terms.push(s);
                }
            }
        }
    }
    terms
}

/// Scores an indexed application against `query` using direct matching plus bilingual ID <-> EN aliases.
pub fn score_app_query(query: &str, app_name: &str, launch_path: &str) -> u32 {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return 1;
    }

    let name_lower = app_name.trim().to_ascii_lowercase();
    let path_tail = Path::new(launch_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let score_term = |term: &str, is_alias: bool| -> u32 {
        let base = if name_lower == term {
            100
        } else if name_lower.starts_with(term) {
            88
        } else if name_lower
            .split(|c: char| c.is_whitespace() || c == '-' || c == '_' || c == '.')
            .any(|w| w.starts_with(term))
        {
            76
        } else if name_lower.contains(term) {
            64
        } else if !path_tail.is_empty() && path_tail.starts_with(term) {
            52
        } else if !path_tail.is_empty() && path_tail.contains(term) {
            42
        } else {
            0
        };
        if is_alias && base > 0 {
            (base * 9) / 10
        } else {
            base
        }
    };

    let mut best = 0u32;
    for (idx, term) in expand_bilingual_query_terms(&q).into_iter().enumerate() {
        best = best.max(score_term(&term, idx > 0));
    }
    best
}

pub fn filter_installed_apps_by_query<'a>(
    apps: &'a [InstalledApp],
    query: &str,
) -> Vec<&'a InstalledApp> {
    let mut scored: Vec<(u32, &'a InstalledApp)> = apps
        .iter()
        .filter_map(|app| {
            let s = score_app_query(query, &app.name, &app.launch_path);
            (s > 0).then_some((s, app))
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.cmp(&a.0).then_with(|| {
            a.1.name
                .to_ascii_lowercase()
                .cmp(&b.1.name.to_ascii_lowercase())
        })
    });
    scored.into_iter().map(|(_, app)| app).collect()
}
