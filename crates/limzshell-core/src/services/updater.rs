use std::ffi::c_void;
use std::fs::{self, File};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::Value;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::{
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryDataAvailable, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetTimeouts, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_ADDREQ_FLAG_REPLACE, WINHTTP_FLAG_SECURE,
    WINHTTP_QUERY_CONTENT_LENGTH, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
};
use windows::Win32::System::Threading::{CREATE_NO_WINDOW, DETACHED_PROCESS};

pub const GITHUB_LATEST_RELEASE_URL: &str =
    "https://api.github.com/repos/Adiyaus/LimzShell/releases/latest";
const UPDATER_USER_AGENT: &str = concat!("LimzShell/", env!("CARGO_PKG_VERSION"));
const METADATA_TIMEOUT: Duration = Duration::from_secs(10);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(45);
const MAX_METADATA_BYTES: usize = 512 * 1024;
const MAX_CHECKSUM_BYTES: usize = 64 * 1024;
const MAX_INSTALLER_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseAssetInfo {
    pub version: String,
    pub installer_name: String,
    pub installer_url: String,
    pub checksums_url: Option<String>,
    pub release_notes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdaterPhase {
    #[default]
    Idle,
    Checking,
    UpToDate,
    UpdateAvailable {
        latest_version: String,
        installer_name: String,
        installer_url: String,
        checksums_url: Option<String>,
    },
    Downloading {
        latest_version: String,
        percent: u8,
    },
    ReadyToInstall {
        latest_version: String,
        installer_path: PathBuf,
    },
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdaterStatus {
    pub current_version: String,
    pub phase: UpdaterPhase,
}

impl Default for UpdaterStatus {
    fn default() -> Self {
        Self {
            current_version: current_app_version().to_string(),
            phase: UpdaterPhase::Idle,
        }
    }
}

pub fn current_app_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn parse_semver(raw: &str) -> Option<SemVer> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u32>().ok()?;
    let minor = parts.next()?.parse::<u32>().ok()?;
    let patch = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(SemVer {
        major,
        minor,
        patch,
    })
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

pub fn validate_github_download_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| String::from("Updater requires HTTPS URLs."))?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => return Err(String::from("Updater URL is missing a resource path.")),
    };
    if authority.is_empty() || authority.contains('@') {
        return Err(String::from("Invalid updater URL authority."));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => {
            let parsed = p
                .parse::<u16>()
                .map_err(|_| String::from("Invalid port in updater URL."))?;
            (h, parsed)
        }
        None => (authority, 443u16),
    };
    let lower_host = host.to_ascii_lowercase();
    let allowed = matches!(
        lower_host.as_str(),
        "api.github.com"
            | "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
    );
    if !allowed {
        return Err(format!("Blocked untrusted updater host: {host}"));
    }
    if path.contains("..") {
        return Err(String::from("Blocked path traversal in updater URL."));
    }
    Ok((lower_host, port, path.to_string()))
}

pub fn sanitize_installer_filename(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        || trimmed.contains("..")
    {
        return None;
    }
    if !trimmed.to_ascii_lowercase().ends_with(".exe") {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn parse_sha256sums_for_file(content: &str, filename: &str) -> Option<String> {
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let hash = parts.next()?;
        let name = parts.next()?.trim_start_matches('*');
        if name.eq_ignore_ascii_case(filename)
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn resolve_expected_sha256(
    checksums_content: Option<&str>,
    installer_name: &str,
) -> Result<String, String> {
    let content = checksums_content.ok_or_else(|| {
        String::from("Release is missing SHA256SUMS.txt; update download aborted.")
    })?;
    parse_sha256sums_for_file(content, installer_name).ok_or_else(|| {
        format!(
            "SHA256SUMS.txt has no valid SHA-256 entry for {installer_name}; update download aborted."
        )
    })
}

pub fn parse_github_release_json(json: &Value) -> Result<ReleaseAssetInfo, String> {
    let tag_name = json
        .get("tag_name")
        .and_then(Value::as_str)
        .ok_or_else(|| String::from("Release metadata missing tag_name."))?;
    let version = tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    if parse_semver(&version).is_none() {
        return Err(format!("Invalid release SemVer tag: {tag_name}"));
    }

    let assets = json
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| String::from("Release metadata missing assets."))?;

    let mut installer: Option<(String, String)> = None;
    let mut checksums_url: Option<String> = None;

    for asset in assets {
        let Some(name) = asset.get("name").and_then(Value::as_str) else {
            continue;
        };
        let Some(url) = asset.get("browser_download_url").and_then(Value::as_str) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if lower.ends_with("_x64-setup.exe") || lower.ends_with("-x64-setup.exe") {
            let safe_name = sanitize_installer_filename(name)
                .ok_or_else(|| String::from("Unsafe installer filename in release."))?;
            validate_github_download_url(url)?;
            installer = Some((safe_name, url.to_string()));
        } else if lower == "sha256sums.txt" && validate_github_download_url(url).is_ok() {
            checksums_url = Some(url.to_string());
        }
    }

    let (installer_name, installer_url) = installer
        .ok_or_else(|| String::from("No Windows x64 installer found in latest release."))?;
    let release_notes = json
        .get("body")
        .and_then(Value::as_str)
        .map(|s| s.trim().chars().take(600).collect::<String>())
        .filter(|s| !s.is_empty());

    Ok(ReleaseAssetInfo {
        version,
        installer_name,
        installer_url,
        checksums_url,
        release_notes,
    })
}

/// Pure-Rust FIPS 180-4 SHA-256 hasher for zero-dependency integrity verification.
pub struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_bits: u64,
}

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256 {
    pub fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_bits: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_bits = self.total_bits.wrapping_add((data.len() as u64) * 8);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    pub fn finalize_hex(mut self) -> String {
        let total_bits = self.total_bits;
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..64].fill(0);
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&total_bits.to_be_bytes());
        let block = self.buf;
        self.compress(&block);

        let mut hex = String::with_capacity(64);
        for word in self.state {
            use std::fmt::Write as _;
            let _ = write!(hex, "{word:08x}");
        }
        hex
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, slot) in w.iter_mut().enumerate().take(16) {
            let j = i * 4;
            *slot = u32::from_be_bytes([block[j], block[j + 1], block[j + 2], block[j + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

pub fn sha256_hex_bytes(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize_hex()
}

struct WinHttpHandleGuard(*mut c_void);

impl Drop for WinHttpHandleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

fn winhttp_get_bytes(url: &str, timeout: Duration, max_bytes: usize) -> Result<Vec<u8>, String> {
    let (host, port, path) = validate_github_download_url(url)?;
    let timeout_ms = timeout.as_millis().clamp(1000, 60_000) as i32;
    let ua = HSTRING::from(UPDATER_USER_AGENT);
    let host_w = HSTRING::from(&host);
    let path_w = HSTRING::from(&path);

    unsafe {
        let session = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Err(String::from("WinHttpOpen failed."));
        }
        let _s_guard = WinHttpHandleGuard(session);
        let _ = WinHttpSetTimeouts(session, timeout_ms, timeout_ms, timeout_ms, timeout_ms);

        let connect = WinHttpConnect(session, PCWSTR(host_w.as_ptr()), port, 0);
        if connect.is_null() {
            return Err(String::from("Unable to connect to GitHub."));
        }
        let _c_guard = WinHttpHandleGuard(connect);

        let request = WinHttpOpenRequest(
            connect,
            w!("GET"),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            return Err(String::from("WinHttpOpenRequest failed."));
        }
        let _r_guard = WinHttpHandleGuard(request);

        let accept_hdr = w!("Accept: application/vnd.github+json\r\n");
        let _ = WinHttpAddRequestHeaders(
            request,
            accept_hdr.as_wide(),
            WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
        );

        if WinHttpSendRequest(request, None, None, 0, 0, 0).is_err() {
            return Err(String::from("Unable to reach GitHub Releases."));
        }
        if WinHttpReceiveResponse(request, std::ptr::null_mut()).is_err() {
            return Err(String::from("No response from GitHub Releases."));
        }

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status as *mut u32).cast::<c_void>()),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .is_ok()
            && status != 200
        {
            return Err(format!("GitHub returned HTTP {status}."));
        }

        let mut out = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(request, &mut avail).is_err() || avail == 0 {
                break;
            }
            let to_read = (avail as usize).min(16 * 1024);
            if out.len().saturating_add(to_read) > max_bytes {
                return Err(String::from("Response exceeded safety size limit."));
            }
            let start = out.len();
            out.resize(start + to_read, 0);
            let mut read: u32 = 0;
            if WinHttpReadData(
                request,
                out[start..].as_mut_ptr().cast::<c_void>(),
                to_read as u32,
                &mut read,
            )
            .is_err()
                || read == 0
            {
                out.truncate(start);
                break;
            }
            out.truncate(start + read as usize);
        }
        Ok(out)
    }
}

pub fn check_latest_release_blocking() -> Result<Option<ReleaseAssetInfo>, String> {
    let bytes = winhttp_get_bytes(
        GITHUB_LATEST_RELEASE_URL,
        METADATA_TIMEOUT,
        MAX_METADATA_BYTES,
    )?;
    let json: Value = serde_json::from_slice(&bytes)
        .map_err(|_| String::from("Invalid release metadata JSON."))?;
    let info = parse_github_release_json(&json)?;
    if is_newer_version(current_app_version(), &info.version) {
        Ok(Some(info))
    } else {
        Ok(None)
    }
}

pub fn download_and_verify_installer_blocking<F>(
    installer_name: &str,
    installer_url: &str,
    checksums_url: Option<&str>,
    mut on_progress: F,
) -> Result<PathBuf, String>
where
    F: FnMut(u8),
{
    let safe_name = sanitize_installer_filename(installer_name)
        .ok_or_else(|| String::from("Invalid installer filename."))?;
    let (host, port, path) = validate_github_download_url(installer_url)?;

    let checksums_text = match checksums_url.map(str::trim).filter(|s| !s.is_empty()) {
        Some(cs_url) => {
            let cs_bytes = winhttp_get_bytes(cs_url, METADATA_TIMEOUT, MAX_CHECKSUM_BYTES)?;
            Some(String::from_utf8_lossy(&cs_bytes).into_owned())
        }
        None => None,
    };
    let expected_sha256 = resolve_expected_sha256(checksums_text.as_deref(), &safe_name)?;

    let update_dir = std::env::temp_dir().join("LimzShell-Update");
    fs::create_dir_all(&update_dir)
        .map_err(|e| format!("Failed to prepare update directory: {e}"))?;
    let dest_path = update_dir.join(&safe_name);
    let mut file =
        File::create(&dest_path).map_err(|e| format!("Failed to create installer file: {e}"))?;

    let timeout_ms = DOWNLOAD_TIMEOUT.as_millis() as i32;
    let ua = HSTRING::from(UPDATER_USER_AGENT);
    let host_w = HSTRING::from(&host);
    let path_w = HSTRING::from(&path);

    let mut hasher = Sha256::new();
    let download_result: Result<(), String> = unsafe {
        let session = WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        );
        if session.is_null() {
            return Err(String::from("WinHttpOpen failed."));
        }
        let _s_guard = WinHttpHandleGuard(session);
        let _ = WinHttpSetTimeouts(session, timeout_ms, timeout_ms, timeout_ms, timeout_ms);

        let connect = WinHttpConnect(session, PCWSTR(host_w.as_ptr()), port, 0);
        if connect.is_null() {
            return Err(String::from("Unable to connect to GitHub."));
        }
        let _c_guard = WinHttpHandleGuard(connect);

        let request = WinHttpOpenRequest(
            connect,
            w!("GET"),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        );
        if request.is_null() {
            return Err(String::from("WinHttpOpenRequest failed."));
        }
        let _r_guard = WinHttpHandleGuard(request);

        if WinHttpSendRequest(request, None, None, 0, 0, 0).is_err() {
            return Err(String::from("Download request failed."));
        }
        if WinHttpReceiveResponse(request, std::ptr::null_mut()).is_err() {
            return Err(String::from("Download response failed."));
        }

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut status as *mut u32).cast::<c_void>()),
            &mut status_len,
            std::ptr::null_mut(),
        )
        .is_ok()
            && status != 200
        {
            return Err(format!("Installer download returned HTTP {status}."));
        }

        let mut content_len: u32 = 0;
        let mut cl_len = std::mem::size_of::<u32>() as u32;
        let total_bytes = if WinHttpQueryHeaders(
            request,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&mut content_len as *mut u32).cast::<c_void>()),
            &mut cl_len,
            std::ptr::null_mut(),
        )
        .is_ok()
            && content_len > 0
        {
            Some(content_len as u64)
        } else {
            None
        };

        let mut downloaded: u64 = 0;
        let mut last_pct: u8 = 0;
        let mut chunk = vec![0u8; 32 * 1024];

        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(request, &mut avail).is_err() || avail == 0 {
                break;
            }
            let to_read = (avail as usize).min(chunk.len());
            let mut read: u32 = 0;
            if WinHttpReadData(
                request,
                chunk.as_mut_ptr().cast::<c_void>(),
                to_read as u32,
                &mut read,
            )
            .is_err()
                || read == 0
            {
                break;
            }
            let slice = &chunk[..read as usize];
            downloaded = downloaded.saturating_add(read as u64);
            if downloaded > MAX_INSTALLER_BYTES {
                return Err(String::from("Installer exceeded maximum size limit."));
            }
            file.write_all(slice)
                .map_err(|e| format!("Failed writing installer: {e}"))?;
            hasher.update(slice);
            if let Some(total) = total_bytes {
                let pct = ((u128::from(downloaded) * 100) / u128::from(total)).min(100) as u8;
                if pct >= last_pct.saturating_add(2) || pct == 100 {
                    last_pct = pct;
                    on_progress(pct);
                }
            }
        }
        Ok(())
    };

    drop(file);
    if let Err(err) = download_result {
        let _ = fs::remove_file(&dest_path);
        return Err(err);
    }

    let actual = hasher.finalize_hex();
    if actual != expected_sha256 {
        let _ = fs::remove_file(&dest_path);
        return Err(String::from(
            "SHA-256 verification failed. Update download was aborted.",
        ));
    }

    on_progress(100);
    Ok(dest_path)
}

/// Launches a downloaded installer located in `%TEMP%\LimzShell-Update` detached from this process.
pub fn launch_verified_installer(installer_path: &Path) -> Result<(), String> {
    let expected_dir = std::env::temp_dir().join("LimzShell-Update");
    let canonical_dir = fs::canonicalize(&expected_dir)
        .map_err(|_| String::from("Update directory does not exist."))?;
    let canonical_exe = fs::canonicalize(installer_path)
        .map_err(|_| String::from("Downloaded installer does not exist."))?;
    if !canonical_exe.starts_with(&canonical_dir) {
        return Err(String::from(
            "Blocked launch of installer outside update directory.",
        ));
    }
    let ext_ok = canonical_exe
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if !ext_ok {
        return Err(String::from("Installer path is not an executable."));
    }

    Command::new(&canonical_exe)
        .creation_flags(CREATE_NO_WINDOW.0 | DETACHED_PROCESS.0)
        .spawn()
        .map_err(|e| format!("Failed to launch installer: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_and_ordering() {
        assert_eq!(
            parse_semver("v2.0.0"),
            Some(SemVer {
                major: 2,
                minor: 0,
                patch: 0
            })
        );
        assert!(is_newer_version("2.0.0", "v2.0.1"));
        assert!(is_newer_version("1.7.1", "2.0.0"));
        assert!(!is_newer_version("2.0.0", "v2.0.0"));
        assert!(!is_newer_version("2.1.0", "2.0.9"));
        assert!(!is_newer_version("2.0.0", "invalid"));
    }

    #[test]
    fn github_download_url_validator_enforces_https_and_host_allowlist() {
        assert!(validate_github_download_url(
            "https://github.com/Adiyaus/LimzShell/releases/download/v2.0.0/LimzShell_2.0.0_x64-setup.exe"
        )
        .is_ok());
        assert!(validate_github_download_url(
            "https://objects.githubusercontent.com/github-production-release-asset/12345"
        )
        .is_ok());
        assert!(validate_github_download_url(
            "https://release-assets.githubusercontent.com/asset/LimzShell_2.0.0_x64-setup.exe"
        )
        .is_ok());

        // Reject HTTP, untrusted hosts, userinfo, and traversal.
        assert!(validate_github_download_url("http://github.com/Adiyaus/LimzShell").is_err());
        assert!(validate_github_download_url("https://evil.example.com/setup.exe").is_err());
        assert!(validate_github_download_url("https://github.com@evil.com/setup.exe").is_err());
        assert!(validate_github_download_url("https://github.com/a/../b.exe").is_err());
    }

    #[test]
    fn sha256_matches_nist_vectors_and_parses_sha256sums() {
        assert_eq!(
            sha256_hex_bytes(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex_bytes(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );

        let sums = "\
ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  LimzShell_2.0.0_x64-setup.exe\n\
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 *LimzShell_2.0.0_x64_portable.zip\n";
        assert_eq!(
            parse_sha256sums_for_file(sums, "LimzShell_2.0.0_x64-setup.exe").as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert_eq!(parse_sha256sums_for_file(sums, "missing.exe"), None);
    }

    #[test]
    fn parse_github_release_json_selects_installer_and_checksums() {
        let payload = serde_json::json!({
            "tag_name": "v2.0.1",
            "body": "Bug fixes",
            "assets": [
                {
                    "name": "LimzShell_2.0.1_x64_portable.zip",
                    "browser_download_url": "https://github.com/Adiyaus/LimzShell/releases/download/v2.0.1/LimzShell_2.0.1_x64_portable.zip"
                },
                {
                    "name": "LimzShell_2.0.1_x64-setup.exe",
                    "browser_download_url": "https://github.com/Adiyaus/LimzShell/releases/download/v2.0.1/LimzShell_2.0.1_x64-setup.exe"
                },
                {
                    "name": "SHA256SUMS.txt",
                    "browser_download_url": "https://github.com/Adiyaus/LimzShell/releases/download/v2.0.1/SHA256SUMS.txt"
                }
            ]
        });
        let info = parse_github_release_json(&payload).expect("should parse release");
        assert_eq!(info.version, "2.0.1");
        assert_eq!(info.installer_name, "LimzShell_2.0.1_x64-setup.exe");
        assert!(info.checksums_url.is_some());
    }

    #[test]
    fn resolve_expected_sha256_fails_closed_unless_valid_entry_exists() {
        let installer = "LimzShell_2.1.0_x64-setup.exe";
        let valid_hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

        // Missing checksums (no URL / no content).
        assert!(resolve_expected_sha256(None, installer).is_err());

        // Empty checksums file.
        assert!(resolve_expected_sha256(Some(""), installer).is_err());
        assert!(resolve_expected_sha256(Some("   \n# comment only\n"), installer).is_err());

        // Installer name not listed.
        let other_only = format!("{valid_hash}  LimzShell_2.1.0_x64_portable.zip\n");
        assert!(resolve_expected_sha256(Some(&other_only), installer).is_err());

        // Invalid hash for installer (wrong length / non-hex).
        let bad_hash_short = format!("deadbeef  {installer}\n");
        assert!(resolve_expected_sha256(Some(&bad_hash_short), installer).is_err());
        let bad_hash_nonhex = format!(
            "zzzz16bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad  {installer}\n"
        );
        assert!(resolve_expected_sha256(Some(&bad_hash_nonhex), installer).is_err());

        // Valid hash (case-insensitive hex, normalized to lowercase).
        let valid_sums = format!(
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855 *LimzShell_2.1.0_x64_portable.zip\n\
             {}  {installer}\n",
            valid_hash.to_ascii_uppercase()
        );
        assert_eq!(
            resolve_expected_sha256(Some(&valid_sums), installer),
            Ok(valid_hash.to_string())
        );
    }
}
