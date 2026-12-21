use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};

use windows::core::PCWSTR;
use windows::Win32::Foundation::{S_FALSE, S_OK};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::models::{DropzoneActionResult, DropzoneImageFormat, DropzoneResizePreset};
use crate::os::wic::{convert_and_resize_image_file, to_wide_null};

pub const MAX_DROPZONE_ZIP_FILES: usize = 100;
pub const MAX_DROPZONE_ZIP_BYTES: u64 = 250 * 1024 * 1024;
pub const MAX_DROPZONE_IMAGE_BYTES: u64 = 50 * 1024 * 1024;
const MAX_DROPZONE_DIR_DEPTH: usize = 8;
const MAX_COLLISION_ATTEMPTS: usize = 9999;
const DROPZONE_JPEG_QUALITY: f32 = 0.90;

struct ComStaGuard(bool);

impl Drop for ComStaGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

struct PidlGuard(*mut ITEMIDLIST);

impl Drop for PidlGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                ILFree(Some(self.0));
            }
        }
    }
}

/// Validates that a user-supplied path is an existing local filesystem path (no UNC, device namespace, or traversal).
pub fn validate_local_dropzone_path(raw: &str) -> Result<PathBuf, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(String::from("Path is empty or contains invalid characters"));
    }
    if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
        return Err(format!(
            "Network UNC and device namespace paths are not allowed: {trimmed}"
        ));
    }

    let candidate = Path::new(trimmed);
    if trimmed.contains("..")
        || candidate
            .components()
            .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(format!("Path traversal is not allowed: {trimmed}"));
    }
    if !candidate.exists() {
        return Err(format!("Target path no longer exists: {trimmed}"));
    }

    let canon = fs::canonicalize(candidate)
        .map_err(|e| format!("Failed to resolve canonical path for '{trimmed}': {e}"))?;
    let canon_str = canon.to_string_lossy();
    if canon_str.starts_with(r"\\?\UNC\") {
        return Err(format!("Network UNC paths are not allowed: {trimmed}"));
    }
    let clean = canon_str.strip_prefix(r"\\?\").unwrap_or(&canon_str);
    if clean.starts_with(r"\\") || clean.starts_with("//") {
        return Err(format!("Network UNC paths are not allowed: {trimmed}"));
    }
    Ok(PathBuf::from(clean))
}

pub fn is_supported_dropzone_image_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .is_some_and(|ext| {
            matches!(
                ext.as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "tif" | "tiff"
            )
        })
}

/// Sanitizes a relative archive entry name to prevent zip-slip/path traversal.
pub fn sanitize_zip_entry_name(rel_path: &str) -> Result<String, String> {
    let trimmed = rel_path.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.starts_with('\\')
        || trimmed.chars().any(char::is_control)
    {
        return Err(format!("Invalid archive entry path: '{rel_path}'"));
    }

    let mut clean_parts = Vec::new();
    for part in trimmed.split(['/', '\\']) {
        if part.is_empty() {
            continue;
        }
        if part == "." || part == ".." || part.contains(':') {
            return Err(format!("Unsafe archive entry segment in '{rel_path}'"));
        }
        clean_parts.push(part);
    }
    if clean_parts.is_empty() {
        return Err(format!("Archive entry path is empty: '{rel_path}'"));
    }
    Ok(clean_parts.join("/"))
}

fn sanitize_output_stem(raw_stem: &str) -> String {
    let cleaned: String = raw_stem
        .trim()
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .collect();
    let trimmed = cleaned.trim().trim_matches('.');
    if trimmed.is_empty() {
        String::from("LimzShell_Output")
    } else {
        trimmed.chars().take(120).collect()
    }
}

/// Generates a non-overwriting output path in `dir`, e.g. `Archive.zip` -> `Archive (2).zip`.
pub fn collision_safe_output_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let safe_stem = sanitize_output_stem(stem);
    let safe_ext = ext.trim().trim_start_matches('.');
    let first = dir.join(format!("{safe_stem}.{safe_ext}"));
    if !first.exists() {
        return first;
    }
    for idx in 2..=MAX_COLLISION_ATTEMPTS {
        let candidate = dir.join(format!("{safe_stem} ({idx}).{safe_ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    dir.join(format!("{safe_stem}_{ts}.{safe_ext}"))
}

pub fn resize_preset_max_edge(preset: DropzoneResizePreset) -> Option<u32> {
    match preset {
        DropzoneResizePreset::Original => None,
        DropzoneResizePreset::Max1920 => Some(1920),
        DropzoneResizePreset::Max1280 => Some(1280),
        DropzoneResizePreset::Max800 => Some(800),
    }
}

pub fn resize_preset_suffix(preset: DropzoneResizePreset) -> &'static str {
    match preset {
        DropzoneResizePreset::Original => "converted",
        DropzoneResizePreset::Max1920 => "1920",
        DropzoneResizePreset::Max1280 => "1280",
        DropzoneResizePreset::Max800 => "800",
    }
}

struct ZipInputEntry {
    disk_path: PathBuf,
    archive_name: String,
    expected_bytes: u64,
}

fn allocate_unique_archive_name(base: &str, used: &mut HashSet<String>) -> String {
    let lower = base.to_ascii_lowercase();
    if used.insert(lower) {
        return base.to_string();
    }
    let (prefix, file_part) = match base.rsplit_once('/') {
        Some((p, f)) => (Some(p), f),
        None => (None, base),
    };
    let (stem, ext) = match file_part.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, Some(e)),
        _ => (file_part, None),
    };
    for idx in 2..=MAX_COLLISION_ATTEMPTS {
        let numbered = match ext {
            Some(e) => format!("{stem} ({idx}).{e}"),
            None => format!("{stem} ({idx})"),
        };
        let candidate = match prefix {
            Some(p) => format!("{p}/{numbered}"),
            None => numbered,
        };
        if used.insert(candidate.to_ascii_lowercase()) {
            return candidate;
        }
    }
    base.to_string()
}

fn collect_zip_dir_recursive(
    dir_path: &Path,
    rel_prefix: &str,
    depth: usize,
    visited_dirs: &mut HashSet<PathBuf>,
    used_names: &mut HashSet<String>,
    entries: &mut Vec<ZipInputEntry>,
    total_input_bytes: &mut u64,
) -> Result<(), String> {
    if depth > MAX_DROPZONE_DIR_DEPTH {
        return Err(format!(
            "Folder nesting exceeds maximum depth of {MAX_DROPZONE_DIR_DEPTH}"
        ));
    }
    let canon_dir = fs::canonicalize(dir_path)
        .map_err(|e| format!("Failed to inspect folder '{}': {e}", dir_path.display()))?;
    if !visited_dirs.insert(canon_dir) {
        return Ok(());
    }

    let read_dir = fs::read_dir(dir_path)
        .map_err(|e| format!("Failed to read folder '{}': {e}", dir_path.display()))?;
    for entry_res in read_dir {
        let entry = entry_res
            .map_err(|e| format!("Failed to read entry in '{}': {e}", dir_path.display()))?;
        let path = entry.path();
        let sym_meta = fs::symlink_metadata(&path)
            .map_err(|e| format!("Failed to inspect '{}': {e}", path.display()))?;
        if sym_meta.file_type().is_symlink() {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().to_string();
        let rel = if rel_prefix.is_empty() {
            file_name
        } else {
            format!("{rel_prefix}/{file_name}")
        };
        if sym_meta.is_dir() {
            collect_zip_dir_recursive(
                &path,
                &rel,
                depth + 1,
                visited_dirs,
                used_names,
                entries,
                total_input_bytes,
            )?;
        } else if sym_meta.is_file() {
            if entries.len() >= MAX_DROPZONE_ZIP_FILES {
                return Err(format!(
                    "Zip batch limit exceeded (maximum {MAX_DROPZONE_ZIP_FILES} files)"
                ));
            }
            let size = sym_meta.len();
            *total_input_bytes = total_input_bytes.saturating_add(size);
            if *total_input_bytes > MAX_DROPZONE_ZIP_BYTES {
                return Err(String::from("Total input size exceeds 250 MB zip limit"));
            }
            let safe_name = sanitize_zip_entry_name(&rel)?;
            let unique_name = allocate_unique_archive_name(&safe_name, used_names);
            entries.push(ZipInputEntry {
                disk_path: path,
                archive_name: unique_name,
                expected_bytes: size,
            });
        }
    }
    Ok(())
}

fn open_unique_zip_file(dir: &Path, stem: &str) -> Result<(PathBuf, File), String> {
    for _ in 0..8 {
        let candidate = collision_safe_output_path(dir, stem, "zip");
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => return Ok((candidate, file)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => {
                return Err(format!(
                    "Failed to create archive '{}': {err}",
                    candidate.display()
                ))
            }
        }
    }
    Err(String::from(
        "Could not allocate unique zip output filename",
    ))
}

fn zip_files_blocking(paths: Vec<String>) -> Result<DropzoneActionResult, String> {
    if paths.is_empty() {
        return Err(String::from("No files provided to zip"));
    }

    let mut validated = Vec::with_capacity(paths.len());
    for raw in &paths {
        validated.push(validate_local_dropzone_path(raw)?);
    }

    let first_path = validated
        .first()
        .ok_or_else(|| String::from("No files provided to zip"))?;
    let output_dir = first_path
        .parent()
        .ok_or_else(|| String::from("Cannot determine output folder for zip archive"))?;

    let archive_stem = if validated.len() == 1 {
        let only = &validated[0];
        if only.is_dir() {
            only.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("LimzShell_Archive")
                .to_string()
        } else {
            only.file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("LimzShell_Archive")
                .to_string()
        }
    } else {
        String::from("LimzShell_Archive")
    };

    let mut entries = Vec::new();
    let mut visited_dirs = HashSet::new();
    let mut used_names = HashSet::new();
    let mut total_input_bytes = 0u64;

    for path in &validated {
        let sym_meta = fs::symlink_metadata(path)
            .map_err(|e| format!("Cannot inspect '{}': {e}", path.display()))?;
        if sym_meta.file_type().is_symlink() {
            return Err(format!("Symlinks cannot be archived: '{}'", path.display()));
        }
        let base_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("Invalid filename: '{}'", path.display()))?;
        if sym_meta.is_dir() {
            collect_zip_dir_recursive(
                path,
                base_name,
                0,
                &mut visited_dirs,
                &mut used_names,
                &mut entries,
                &mut total_input_bytes,
            )?;
        } else if sym_meta.is_file() {
            if entries.len() >= MAX_DROPZONE_ZIP_FILES {
                return Err(format!(
                    "Zip batch limit exceeded (maximum {MAX_DROPZONE_ZIP_FILES} files)"
                ));
            }
            let size = sym_meta.len();
            total_input_bytes = total_input_bytes.saturating_add(size);
            if total_input_bytes > MAX_DROPZONE_ZIP_BYTES {
                return Err(String::from("Total input size exceeds 250 MB zip limit"));
            }
            let safe_name = sanitize_zip_entry_name(base_name)?;
            let unique_name = allocate_unique_archive_name(&safe_name, &mut used_names);
            entries.push(ZipInputEntry {
                disk_path: path.clone(),
                archive_name: unique_name,
                expected_bytes: size,
            });
        }
    }

    if entries.is_empty() {
        return Err(String::from("No archivable files found in selection"));
    }

    let (zip_path, zip_file) = open_unique_zip_file(output_dir, &archive_stem)?;
    let write_outcome = (|| -> Result<(), String> {
        let mut writer = ZipWriter::new(zip_file);
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for item in &entries {
            writer
                .start_file(&item.archive_name, options)
                .map_err(|e| format!("Failed to add '{}' to zip: {e}", item.archive_name))?;
            let src = File::open(&item.disk_path)
                .map_err(|e| format!("Failed to read '{}': {e}", item.disk_path.display()))?;
            let mut limited = src.take(item.expected_bytes.saturating_add(1));
            let copied = io::copy(&mut limited, &mut writer)
                .map_err(|e| format!("Failed to compress '{}': {e}", item.archive_name))?;
            if copied > item.expected_bytes {
                return Err(format!(
                    "File '{}' grew while archiving; aborted for safety",
                    item.archive_name
                ));
            }
        }
        writer
            .finish()
            .map_err(|e| format!("Failed to finalize zip archive: {e}"))?;
        Ok(())
    })();

    if let Err(err) = write_outcome {
        let _ = fs::remove_file(&zip_path);
        return Err(err);
    }

    let zip_bytes = fs::metadata(&zip_path).map(|m| m.len()).unwrap_or(0);
    let zip_name = zip_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Archive.zip");
    let file_word = if entries.len() == 1 { "file" } else { "files" };
    let summary = format!("Zipped {} {file_word} into {zip_name}", entries.len());

    Ok(DropzoneActionResult {
        action: String::from("zip"),
        output_paths: vec![zip_path.to_string_lossy().to_string()],
        summary,
        total_bytes: zip_bytes,
    })
}

fn process_images_blocking(
    paths: Vec<String>,
    format: DropzoneImageFormat,
    resize: DropzoneResizePreset,
) -> Result<DropzoneActionResult, String> {
    if paths.is_empty() {
        return Err(String::from("No images provided to convert"));
    }
    if paths.len() > MAX_DROPZONE_ZIP_FILES {
        return Err(format!(
            "Image batch limit exceeded (maximum {MAX_DROPZONE_ZIP_FILES} files)"
        ));
    }

    let mut validated = Vec::with_capacity(paths.len());
    for raw in &paths {
        let local = validate_local_dropzone_path(raw)?;
        let meta = fs::metadata(&local)
            .map_err(|e| format!("Cannot inspect '{}': {e}", local.display()))?;
        if !meta.is_file() {
            return Err(format!(
                "Expected image file, found folder: '{}'",
                local.display()
            ));
        }
        if !is_supported_dropzone_image_ext(&local) {
            return Err(format!("Unsupported image format: '{}'", local.display()));
        }
        if meta.len() > MAX_DROPZONE_IMAGE_BYTES {
            return Err(format!(
                "Image '{}' exceeds 50 MB safety limit",
                local.file_name().and_then(|n| n.to_str()).unwrap_or("file")
            ));
        }
        validated.push(local);
    }

    let max_edge = resize_preset_max_edge(resize);
    let suffix = resize_preset_suffix(resize);
    let out_ext = match format {
        DropzoneImageFormat::Png => "png",
        DropzoneImageFormat::Jpeg => "jpg",
    };

    let mut output_paths = Vec::with_capacity(validated.len());
    let mut total_bytes = 0u64;

    for src in &validated {
        let parent = src
            .parent()
            .ok_or_else(|| format!("Cannot resolve folder for '{}'", src.display()))?;
        let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("image");
        let output_stem = format!("{stem}_{suffix}");
        let dst = collision_safe_output_path(parent, &output_stem, out_ext);
        let written =
            convert_and_resize_image_file(src, &dst, format, max_edge, DROPZONE_JPEG_QUALITY)?;
        total_bytes = total_bytes.saturating_add(written);
        output_paths.push(dst.to_string_lossy().to_string());
    }

    let fmt_label = match format {
        DropzoneImageFormat::Png => "PNG",
        DropzoneImageFormat::Jpeg => "JPG",
    };
    let summary = if output_paths.len() == 1 {
        let name = Path::new(&output_paths[0])
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("image");
        format!("Saved {name}")
    } else {
        format!("Converted {} images to {fmt_label}", output_paths.len())
    };

    Ok(DropzoneActionResult {
        action: String::from("image"),
        output_paths,
        summary,
        total_bytes,
    })
}

fn reveal_path_blocking(raw_path: String) -> Result<(), String> {
    let valid_path = validate_local_dropzone_path(&raw_path)?;
    let path_str = valid_path
        .to_str()
        .ok_or_else(|| String::from("Target path is not valid UTF-8"))?;
    let wide = to_wide_null(path_str);

    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let _com_guard = ComStaGuard(hr == S_OK || hr == S_FALSE);

        let pidl = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
        if pidl.is_null() {
            return Err(format!("Failed to resolve Shell item for '{path_str}'"));
        }
        let _pidl_guard = PidlGuard(pidl);

        SHOpenFolderAndSelectItems(pidl, None, 0)
            .map_err(|e| format!("Failed to reveal item in Windows Explorer: {e}"))?;
    }
    Ok(())
}

/// Archives one or more local files/folders into a collision-safe `.zip` next to the first item.
#[tauri::command]
pub async fn dropzone_zip_files(paths: Vec<String>) -> Result<DropzoneActionResult, String> {
    tokio::task::spawn_blocking(move || zip_files_blocking(paths))
        .await
        .map_err(|e| format!("Dropzone zip task failed: {e}"))?
}

/// Converts and/or proportionally downscales local image files via WIC without overwriting originals.
#[tauri::command]
pub async fn dropzone_process_images(
    paths: Vec<String>,
    format: DropzoneImageFormat,
    resize: DropzoneResizePreset,
) -> Result<DropzoneActionResult, String> {
    tokio::task::spawn_blocking(move || process_images_blocking(paths, format, resize))
        .await
        .map_err(|e| format!("Dropzone image task failed: {e}"))?
}

/// Reveals a validated local file or folder in Windows Explorer with the item selected.
#[tauri::command]
pub async fn dropzone_reveal_path(path: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || reveal_path_blocking(path))
        .await
        .map_err(|e| format!("Dropzone reveal task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn validate_local_dropzone_path_rejects_unc_device_traversal_and_missing() {
        assert!(validate_local_dropzone_path("").is_err());
        assert!(validate_local_dropzone_path(r"\\server\share\file.txt").is_err());
        assert!(validate_local_dropzone_path("//server/share/file.txt").is_err());
        assert!(validate_local_dropzone_path(r"\\.\PhysicalDrive0").is_err());
        assert!(validate_local_dropzone_path(r"\\?\C:\Windows\win.ini").is_err());
        assert!(validate_local_dropzone_path(r"C:\Temp\..\Windows\win.ini").is_err());
        assert!(validate_local_dropzone_path("C:\\nonexistent_limzshell_999999.txt").is_err());

        let dir =
            std::env::temp_dir().join(format!("limzshell_dz_val_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("hello.txt");
        fs::write(&file, b"ok").unwrap();

        let validated = validate_local_dropzone_path(file.to_str().unwrap())
            .expect("existing local file should pass");
        assert!(!validated.to_string_lossy().starts_with(r"\\?\"));
        assert!(validated.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sanitize_zip_entry_name_blocks_zip_slip_and_normalizes_separators() {
        assert_eq!(
            sanitize_zip_entry_name(r"folder\sub\photo.png").unwrap(),
            "folder/sub/photo.png"
        );
        assert!(sanitize_zip_entry_name("../evil.txt").is_err());
        assert!(sanitize_zip_entry_name(r"a\..\..\evil.txt").is_err());
        assert!(sanitize_zip_entry_name("/etc/passwd").is_err());
        assert!(sanitize_zip_entry_name(r"C:\Windows\win.ini").is_err());
        assert!(sanitize_zip_entry_name("").is_err());
    }

    #[test]
    fn collision_safe_output_path_increments_without_overwriting() {
        let dir = std::env::temp_dir().join(format!(
            "limzshell_dz_collision_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let first = collision_safe_output_path(&dir, "Archive", "zip");
        assert_eq!(first, dir.join("Archive.zip"));
        fs::write(&first, b"1").unwrap();

        let second = collision_safe_output_path(&dir, "Archive", "zip");
        assert_eq!(second, dir.join("Archive (2).zip"));
        fs::write(&second, b"2").unwrap();

        let third = collision_safe_output_path(&dir, "Archive", "zip");
        assert_eq!(third, dir.join("Archive (3).zip"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn is_supported_dropzone_image_ext_matches_expected_formats_case_insensitively() {
        for valid in [
            "a.png", "b.JPG", "c.jpeg", "d.webp", "e.bmp", "f.gif", "g.tif", "h.TIFF",
        ] {
            assert!(
                is_supported_dropzone_image_ext(Path::new(valid)),
                "expected {valid} to be supported"
            );
        }
        for invalid in ["a.txt", "b.pdf", "c.svg", "d.exe", "README"] {
            assert!(
                !is_supported_dropzone_image_ext(Path::new(invalid)),
                "expected {invalid} to be rejected"
            );
        }
    }

    #[test]
    fn resize_preset_helpers_return_expected_edges_and_suffixes() {
        assert_eq!(resize_preset_max_edge(DropzoneResizePreset::Original), None);
        assert_eq!(
            resize_preset_suffix(DropzoneResizePreset::Original),
            "converted"
        );
        assert_eq!(
            resize_preset_max_edge(DropzoneResizePreset::Max1920),
            Some(1920)
        );
        assert_eq!(resize_preset_suffix(DropzoneResizePreset::Max1920), "1920");
        assert_eq!(
            resize_preset_max_edge(DropzoneResizePreset::Max1280),
            Some(1280)
        );
        assert_eq!(resize_preset_suffix(DropzoneResizePreset::Max1280), "1280");
        assert_eq!(
            resize_preset_max_edge(DropzoneResizePreset::Max800),
            Some(800)
        );
        assert_eq!(resize_preset_suffix(DropzoneResizePreset::Max800), "800");
    }

    #[test]
    fn zip_files_blocking_creates_real_zip_and_avoids_overwriting() {
        let dir =
            std::env::temp_dir().join(format!("limzshell_dz_zip_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();

        let f1 = dir.join("alpha.txt");
        let f2 = dir.join("sub").join("beta.txt");
        fs::write(&f1, b"hello alpha").unwrap();
        fs::write(&f2, b"hello beta").unwrap();

        let res1 = zip_files_blocking(vec![
            f1.to_string_lossy().to_string(),
            dir.join("sub").to_string_lossy().to_string(),
        ])
        .expect("first zip should succeed");

        assert_eq!(res1.action, "zip");
        assert_eq!(res1.output_paths.len(), 1);
        assert!(res1.total_bytes > 0);
        let zip_path_1 = PathBuf::from(&res1.output_paths[0]);
        assert!(zip_path_1.exists());
        assert_eq!(
            zip_path_1.file_name().and_then(|n| n.to_str()),
            Some("LimzShell_Archive.zip")
        );

        let file = fs::File::open(&zip_path_1).unwrap();
        let mut archive = zip::ZipArchive::new(file).unwrap();
        assert_eq!(archive.len(), 2);
        let mut names = Vec::new();
        for i in 0..archive.len() {
            let mut entry = archive.by_index(i).unwrap();
            names.push(entry.name().to_string());
            let mut buf = String::new();
            entry.read_to_string(&mut buf).unwrap();
            assert!(!buf.is_empty());
        }
        assert!(names.contains(&String::from("alpha.txt")));
        assert!(names.contains(&String::from("sub/beta.txt")));

        let res2 = zip_files_blocking(vec![
            f1.to_string_lossy().to_string(),
            dir.join("sub").to_string_lossy().to_string(),
        ])
        .expect("second zip should succeed with unique name");
        assert_ne!(res1.output_paths[0], res2.output_paths[0]);
        assert!(PathBuf::from(&res2.output_paths[0]).exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn process_images_blocking_converts_resizes_and_avoids_overwrite() {
        let dir =
            std::env::temp_dir().join(format!("limzshell_dz_img_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let width = 320i32;
        let height = 240i32;
        let row_bytes = (width as usize) * 3;
        let mut dib = vec![0u8; 40 + row_bytes * (height as usize)];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&width.to_le_bytes());
        dib[8..12].copy_from_slice(&height.to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&24u16.to_le_bytes());
        dib[16..20].copy_from_slice(&0u32.to_le_bytes());
        let bmp = crate::os::wic::build_bmp_from_dib(&dib).expect("valid BMP");
        let src = dir.join("photo.bmp");
        fs::write(&src, &bmp).unwrap();

        let res1 = process_images_blocking(
            vec![src.to_string_lossy().to_string()],
            DropzoneImageFormat::Png,
            DropzoneResizePreset::Max800,
        )
        .expect("first image process should succeed");
        assert_eq!(res1.action, "image");
        assert_eq!(res1.output_paths.len(), 1);
        assert!(res1.total_bytes > 0);
        let out1 = PathBuf::from(&res1.output_paths[0]);
        assert_eq!(
            out1.file_name().and_then(|n| n.to_str()),
            Some("photo_800.png")
        );

        let res2 = process_images_blocking(
            vec![src.to_string_lossy().to_string()],
            DropzoneImageFormat::Png,
            DropzoneResizePreset::Max800,
        )
        .expect("second image process should use collision-safe name");
        let out2 = PathBuf::from(&res2.output_paths[0]);
        assert_eq!(
            out2.file_name().and_then(|n| n.to_str()),
            Some("photo_800 (2).png")
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
