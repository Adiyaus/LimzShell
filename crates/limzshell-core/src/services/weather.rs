use std::ffi::c_void;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;
use windows::core::{w, RuntimeType, HSTRING, PCWSTR};
use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator, PositionAccuracy};
use windows::Foundation::{AsyncOperationCompletedHandler, AsyncStatus, IAsyncOperation, TimeSpan};
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

use crate::events::{ShellEvent, ShellEventSink, WeatherIconKind, WeatherSnapshot};
use crate::models::{sanitize_weather_manual_city, AccurateLocation, WeatherLocationMode};

const WINRT_LOCATION_TIMEOUT_MS: u64 = 2500;
const WINRT_LOCATION_MAX_AGE_SECS: i64 = 300;
const HTTP_TIMEOUT_MS: u64 = 6000;
const MAX_HTTP_RESPONSE_BYTES: usize = 512 * 1024;
const TICKS_PER_SECOND: i64 = 10_000_000;
const LOCATION_USER_AGENT: &str = "LimzShell/2.0";
pub const WEATHER_CACHE_TTL: Duration = Duration::from_secs(15 * 60);
const WEATHER_OFFLINE_RETRY: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WeatherWatcherCommand {
    Refresh,
    Stop,
}

static WEATHER_CMD_TX: OnceLock<Mutex<Option<mpsc::Sender<WeatherWatcherCommand>>>> =
    OnceLock::new();

fn cmd_cell() -> &'static Mutex<Option<mpsc::Sender<WeatherWatcherCommand>>> {
    WEATHER_CMD_TX.get_or_init(|| Mutex::new(None))
}

fn is_valid_coords(lat: f64, lon: f64) -> bool {
    lat.is_finite()
        && lon.is_finite()
        && (-90.0..=90.0).contains(&lat)
        && (-180.0..=180.0).contains(&lon)
}

fn await_async_op<T: RuntimeType + 'static>(
    op: IAsyncOperation<T>,
    timeout: Duration,
) -> Result<T, String> {
    if timeout.is_zero() {
        let _ = op.Cancel();
        return Err(String::from("WinRT operation timed out"));
    }

    let (tx, rx) = mpsc::sync_channel::<()>(1);
    let handler = AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = tx.try_send(());
        Ok(())
    });

    if op.SetCompleted(&handler).is_ok()
        && op.Status().is_ok_and(|s| s == AsyncStatus::Started)
        && rx.recv_timeout(timeout).is_err()
    {
        let _ = op.Cancel();
        return Err(String::from("WinRT operation timed out"));
    }

    op.GetResults()
        .map_err(|e| format!("WinRT GetResults failed: {e}"))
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

pub fn parse_https_url(url: &str) -> Option<(bool, String, u16, String)> {
    let (is_https, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else {
        (false, url.strip_prefix("http://")?)
    };
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, p.parse::<u16>().ok()?),
        None => (authority, if is_https { 443 } else { 80 }),
    };
    if host.is_empty() {
        return None;
    }
    Some((is_https, host.to_string(), port, path.to_string()))
}

fn try_windows_geolocation() -> Option<(f64, f64)> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let deadline = Instant::now() + Duration::from_millis(WINRT_LOCATION_TIMEOUT_MS);

    let access_op = Geolocator::RequestAccessAsync().ok()?;
    let access_status = await_async_op(
        access_op,
        deadline.saturating_duration_since(Instant::now()),
    )
    .ok()?;
    if access_status == GeolocationAccessStatus::Denied {
        return None;
    }

    let locator = Geolocator::new().ok()?;
    let _ = locator.SetDesiredAccuracy(PositionAccuracy::Default);

    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return None;
    }

    let max_age = TimeSpan {
        Duration: WINRT_LOCATION_MAX_AGE_SECS * TICKS_PER_SECOND,
    };
    let winrt_timeout = TimeSpan {
        Duration: (remaining.as_millis() as i64).saturating_mul(10_000),
    };
    let pos_op = locator
        .GetGeopositionAsyncWithAgeAndTimeout(max_age, winrt_timeout)
        .ok()?;
    let geoposition = await_async_op(pos_op, remaining).ok()?;
    let basic = geoposition
        .Coordinate()
        .ok()?
        .Point()
        .ok()?
        .Position()
        .ok()?;

    if is_valid_coords(basic.Latitude, basic.Longitude) {
        Some((basic.Latitude, basic.Longitude))
    } else {
        None
    }
}

/// Performs an HTTPS GET request via WinHTTP (native Schannel TLS, zero WinINet 0x80072F8F quirk).
fn http_get_json(url: &str, timeout: Duration) -> Option<Value> {
    let (is_https, host, port, path) = parse_https_url(url)?;
    let timeout_ms = timeout.as_millis().clamp(500, 30_000) as i32;
    let ua = HSTRING::from(LOCATION_USER_AGENT);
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
            return None;
        }
        let _session_guard = WinHttpHandleGuard(session);
        let _ = WinHttpSetTimeouts(session, timeout_ms, timeout_ms, timeout_ms, timeout_ms);

        let connect = WinHttpConnect(session, PCWSTR(host_w.as_ptr()), port, 0);
        if connect.is_null() {
            return None;
        }
        let _connect_guard = WinHttpHandleGuard(connect);

        let flags = if is_https {
            WINHTTP_FLAG_SECURE
        } else {
            windows::Win32::Networking::WinHttp::WINHTTP_OPEN_REQUEST_FLAGS(0)
        };
        let request = WinHttpOpenRequest(
            connect,
            w!("GET"),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        );
        if request.is_null() {
            return None;
        }
        let _request_guard = WinHttpHandleGuard(request);

        WinHttpSendRequest(request, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(request, std::ptr::null_mut()).ok()?;

        let mut body = Vec::new();
        loop {
            let mut avail = 0u32;
            WinHttpQueryDataAvailable(request, &mut avail).ok()?;
            if avail == 0 {
                break;
            }
            let remaining = MAX_HTTP_RESPONSE_BYTES.saturating_sub(body.len());
            if remaining == 0 {
                break;
            }
            let to_read = (avail as usize).min(remaining);
            let start = body.len();
            body.resize(start + to_read, 0);
            let mut read_bytes = 0u32;
            WinHttpReadData(
                request,
                body[start..].as_mut_ptr().cast::<c_void>(),
                to_read as u32,
                &mut read_bytes,
            )
            .ok()?;
            body.truncate(start + read_bytes as usize);
            if read_bytes == 0 {
                break;
            }
        }

        serde_json::from_slice::<Value>(&body).ok()
    }
}

fn non_empty_str<'a>(val: &'a Value, key: &str) -> Option<&'a str> {
    val.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn json_f64(val: &Value, key: &str) -> Option<f64> {
    let field = val.get(key)?;
    if let Some(num) = field.as_f64() {
        return Some(num);
    }
    field.as_str()?.trim().parse::<f64>().ok()
}

pub fn parse_bigdatacloud_city(val: &Value) -> Option<String> {
    non_empty_str(val, "city")
        .or_else(|| non_empty_str(val, "locality"))
        .or_else(|| non_empty_str(val, "principalSubdivision"))
        .map(str::to_string)
}

pub fn parse_nominatim_city(val: &Value) -> Option<String> {
    if let Some(addr) = val.get("address") {
        let city = non_empty_str(addr, "city")
            .or_else(|| non_empty_str(addr, "town"))
            .or_else(|| non_empty_str(addr, "village"))
            .or_else(|| non_empty_str(addr, "municipality"))
            .or_else(|| non_empty_str(addr, "county"))
            .or_else(|| non_empty_str(addr, "state"));
        if let Some(found) = city {
            return Some(found.to_string());
        }
    }
    non_empty_str(val, "name").map(str::to_string)
}

pub fn parse_ipwho_location(val: &Value) -> Option<AccurateLocation> {
    if val.get("success").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    let lat = json_f64(val, "latitude")?;
    let lon = json_f64(val, "longitude")?;
    if !is_valid_coords(lat, lon) {
        return None;
    }
    let city = non_empty_str(val, "city")
        .or_else(|| non_empty_str(val, "region"))?
        .to_string();
    Some(AccurateLocation {
        city,
        latitude: lat,
        longitude: lon,
        source: String::from("ip"),
    })
}

pub fn parse_geojs_location(val: &Value) -> Option<AccurateLocation> {
    let lat = json_f64(val, "latitude")?;
    let lon = json_f64(val, "longitude")?;
    if !is_valid_coords(lat, lon) {
        return None;
    }
    let city = non_empty_str(val, "city")
        .or_else(|| non_empty_str(val, "region"))?
        .to_string();
    Some(AccurateLocation {
        city,
        latitude: lat,
        longitude: lon,
        source: String::from("ip"),
    })
}

fn reverse_geocode_city(lat: f64, lon: f64) -> String {
    let timeout = Duration::from_millis(HTTP_TIMEOUT_MS);
    let bdc_url = format!(
        "https://api.bigdatacloud.net/data/reverse-geocode-client?latitude={lat:.6}&longitude={lon:.6}&localityLanguage=id"
    );
    if let Some(json) = http_get_json(&bdc_url, timeout) {
        if let Some(city) = parse_bigdatacloud_city(&json) {
            return city;
        }
    }

    let nom_url = format!(
        "https://nominatim.openstreetmap.org/reverse?format=jsonv2&lat={lat:.6}&lon={lon:.6}"
    );
    if let Some(json) = http_get_json(&nom_url, timeout) {
        if let Some(city) = parse_nominatim_city(&json) {
            return city;
        }
    }

    format!("{lat:.2}, {lon:.2}")
}

fn detect_ip_location() -> Option<AccurateLocation> {
    let timeout = Duration::from_millis(HTTP_TIMEOUT_MS);
    if let Some(json) = http_get_json("https://ipwho.is/", timeout) {
        if let Some(loc) = parse_ipwho_location(&json) {
            return Some(loc);
        }
    }

    if let Some(json) = http_get_json("https://get.geojs.io/v1/ip/geo.json", timeout) {
        if let Some(loc) = parse_geojs_location(&json) {
            return Some(loc);
        }
    }

    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WeatherLocationPlan {
    Auto,
    ManualCity(String),
    ManualMissingCity,
}

pub fn resolve_weather_location_plan(
    mode: WeatherLocationMode,
    manual_city: &str,
) -> WeatherLocationPlan {
    match mode {
        WeatherLocationMode::Auto => WeatherLocationPlan::Auto,
        WeatherLocationMode::Manual => {
            let cleaned = sanitize_weather_manual_city(manual_city);
            if cleaned.is_empty() {
                WeatherLocationPlan::ManualMissingCity
            } else {
                WeatherLocationPlan::ManualCity(cleaned)
            }
        }
    }
}

pub fn url_encode_component(raw: &str) -> String {
    let mut encoded = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        let ch = *byte as char;
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~') {
            encoded.push(ch);
        } else {
            encoded.push('%');
            encoded.push_str(&format!("{byte:02X}"));
        }
    }
    encoded
}

pub fn parse_open_meteo_geocoding_location(val: &Value) -> Option<AccurateLocation> {
    let first = val.get("results")?.as_array()?.first()?;
    let lat = json_f64(first, "latitude")?;
    let lon = json_f64(first, "longitude")?;
    if !is_valid_coords(lat, lon) {
        return None;
    }
    let city = non_empty_str(first, "name")
        .or_else(|| non_empty_str(first, "admin1"))?
        .to_string();
    Some(AccurateLocation {
        city,
        latitude: lat,
        longitude: lon,
        source: String::from("manual"),
    })
}

fn geocode_open_meteo_city(city: &str) -> Result<AccurateLocation, String> {
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=en&format=json",
        url_encode_component(city)
    );
    let json = http_get_json(&url, Duration::from_millis(HTTP_TIMEOUT_MS))
        .ok_or_else(|| format!("Failed to reach Open-Meteo geocoding for '{city}'"))?;
    parse_open_meteo_geocoding_location(&json)
        .ok_or_else(|| format!("City '{city}' not found via Open-Meteo geocoding"))
}

pub fn resolve_accurate_location_blocking(
    mode: WeatherLocationMode,
    manual_city: &str,
) -> Result<AccurateLocation, String> {
    match resolve_weather_location_plan(mode, manual_city) {
        WeatherLocationPlan::ManualMissingCity => Err(String::from(
            "Manual weather mode is active without a city name. Set a city in Shell Settings or switch to Auto.",
        )),
        WeatherLocationPlan::ManualCity(city) => geocode_open_meteo_city(&city),
        WeatherLocationPlan::Auto => {
            if let Some((lat, lon)) = try_windows_geolocation() {
                let city = reverse_geocode_city(lat, lon);
                return Ok(AccurateLocation {
                    city,
                    latitude: lat,
                    longitude: lon,
                    source: String::from("windows_location"),
                });
            }
            if let Some(ip_loc) = detect_ip_location() {
                return Ok(ip_loc);
            }
            Err(String::from("Unable to determine accurate location"))
        }
    }
}

pub fn map_weather_code(code: i32, is_day: bool) -> (&'static str, WeatherIconKind) {
    match code {
        0 => (
            "Clear",
            if is_day {
                WeatherIconKind::Sun
            } else {
                WeatherIconKind::Moon
            },
        ),
        1..=3 => ("Cloudy", WeatherIconKind::Cloud),
        45 | 48 => ("Fog", WeatherIconKind::Cloud),
        51..=67 | 80..=82 => ("Rain", WeatherIconKind::Rain),
        71..=77 | 85 | 86 => ("Snow", WeatherIconKind::Snow),
        95..=99 => ("Storm", WeatherIconKind::Storm),
        _ => (
            "Fair",
            if is_day {
                WeatherIconKind::Sun
            } else {
                WeatherIconKind::Moon
            },
        ),
    }
}

pub fn parse_open_meteo_current_weather(val: &Value, city: &str) -> Option<WeatherSnapshot> {
    let current = val.get("current")?;
    let temp = json_f64(current, "temperature_2m")?;
    let code = current.get("weather_code")?.as_i64()? as i32;
    let is_day = current
        .get("is_day")
        .and_then(Value::as_i64)
        .map(|v| v != 0)
        .unwrap_or(true);
    let (label, icon_kind) = map_weather_code(code, is_day);
    Some(WeatherSnapshot {
        city: city.to_string(),
        temperature_c: Some(temp.round() as i32),
        weather_code: Some(code),
        is_day,
        condition_label: label.to_string(),
        icon_kind,
        is_offline: false,
    })
}

pub fn fetch_open_meteo_weather(loc: &AccurateLocation) -> Option<WeatherSnapshot> {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m,weather_code,is_day&timezone=auto",
        loc.latitude, loc.longitude
    );
    let json = http_get_json(&url, Duration::from_millis(HTTP_TIMEOUT_MS))?;
    parse_open_meteo_current_weather(&json, &loc.city)
}

#[derive(Debug, Clone)]
pub struct WeatherCache {
    snapshot: Option<WeatherSnapshot>,
    fetched_at: Option<Instant>,
    ttl: Duration,
}

impl WeatherCache {
    pub fn new(ttl: Duration) -> Self {
        Self {
            snapshot: None,
            fetched_at: None,
            ttl,
        }
    }

    pub fn is_fresh(&self, now: Instant) -> bool {
        match (&self.snapshot, self.fetched_at) {
            (Some(snap), Some(ts)) if !snap.is_offline => {
                now.saturating_duration_since(ts) < self.ttl
            }
            _ => false,
        }
    }

    pub fn store(&mut self, snapshot: WeatherSnapshot, now: Instant) {
        self.snapshot = Some(snapshot);
        self.fetched_at = Some(now);
    }

    pub fn invalidate(&mut self) {
        self.fetched_at = None;
    }

    pub fn offline_fallback(&self) -> WeatherSnapshot {
        if let Some(mut cached) = self.snapshot.clone() {
            cached.is_offline = true;
            return cached;
        }
        WeatherSnapshot {
            city: String::new(),
            temperature_c: None,
            weather_code: None,
            is_day: true,
            condition_label: String::from("Offline"),
            icon_kind: WeatherIconKind::Cloud,
            is_offline: true,
        }
    }
}

/// Starts a low-overhead weather watcher with 15-minute TTL caching, manual refresh, and offline fallback.
pub fn start_weather_watcher(
    mode: WeatherLocationMode,
    manual_city: String,
    sink: Arc<dyn ShellEventSink>,
) {
    stop_weather_watcher();
    let (tx, rx) = mpsc::channel::<WeatherWatcherCommand>();
    if let Ok(mut guard) = cmd_cell().lock() {
        *guard = Some(tx);
    }

    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-weather-watch"))
        .spawn(move || {
            let mut cache = WeatherCache::new(WEATHER_CACHE_TTL);
            let mut cached_loc: Option<AccurateLocation> = None;

            loop {
                let now = Instant::now();
                let wait = if !cache.is_fresh(now) {
                    let loc = match cached_loc.clone() {
                        Some(existing) => Some(existing),
                        None => resolve_accurate_location_blocking(mode, &manual_city).ok(),
                    };
                    if let Some(ref resolved) = loc {
                        cached_loc = Some(resolved.clone());
                        if let Some(snap) = fetch_open_meteo_weather(resolved) {
                            cache.store(snap.clone(), Instant::now());
                            sink.emit(ShellEvent::WeatherUpdated(snap));
                            WEATHER_CACHE_TTL
                        } else {
                            sink.emit(ShellEvent::WeatherUpdated(cache.offline_fallback()));
                            WEATHER_OFFLINE_RETRY
                        }
                    } else {
                        sink.emit(ShellEvent::WeatherUpdated(cache.offline_fallback()));
                        WEATHER_OFFLINE_RETRY
                    }
                } else {
                    WEATHER_CACHE_TTL
                };

                match rx.recv_timeout(wait) {
                    Ok(WeatherWatcherCommand::Stop) => break,
                    Ok(WeatherWatcherCommand::Refresh) => {
                        cache.invalidate();
                        cached_loc = None;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
            }
        });
}

/// Triggers an immediate asynchronous weather refresh on the running watcher thread.
pub fn trigger_weather_refresh() {
    if let Ok(guard) = cmd_cell().lock() {
        if let Some(ref tx) = *guard {
            let _ = tx.send(WeatherWatcherCommand::Refresh);
        }
    }
}

pub fn stop_weather_watcher() {
    if let Ok(mut guard) = cmd_cell().lock() {
        if let Some(tx) = guard.take() {
            let _ = tx.send(WeatherWatcherCommand::Stop);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn map_weather_code_maps_day_night_and_precipitation() {
        assert_eq!(map_weather_code(0, true), ("Clear", WeatherIconKind::Sun));
        assert_eq!(map_weather_code(0, false), ("Clear", WeatherIconKind::Moon));
        assert_eq!(
            map_weather_code(2, true),
            ("Cloudy", WeatherIconKind::Cloud)
        );
        assert_eq!(map_weather_code(61, true), ("Rain", WeatherIconKind::Rain));
        assert_eq!(map_weather_code(73, true), ("Snow", WeatherIconKind::Snow));
        assert_eq!(
            map_weather_code(95, true),
            ("Storm", WeatherIconKind::Storm)
        );
    }

    #[test]
    fn parse_open_meteo_current_weather_extracts_temp_and_condition() {
        let snap = parse_open_meteo_current_weather(
            &json!({
                "current": {
                    "temperature_2m": 28.6,
                    "weather_code": 61,
                    "is_day": 1
                }
            }),
            "Bandung",
        )
        .expect("valid weather");
        assert_eq!(snap.city, "Bandung");
        assert_eq!(snap.temperature_c, Some(29));
        assert_eq!(snap.icon_kind, WeatherIconKind::Rain);
        assert!(!snap.is_offline);
    }

    #[test]
    fn weather_cache_ttl_and_offline_fallback_behave_honestly() {
        let mut cache = WeatherCache::new(Duration::from_secs(60));
        let t0 = Instant::now();
        assert!(!cache.is_fresh(t0));
        let initial_offline = cache.offline_fallback();
        assert!(initial_offline.is_offline);
        assert_eq!(initial_offline.temperature_c, None);

        let live = WeatherSnapshot {
            city: String::from("Jakarta"),
            temperature_c: Some(31),
            weather_code: Some(0),
            is_day: true,
            condition_label: String::from("Clear"),
            icon_kind: WeatherIconKind::Sun,
            is_offline: false,
        };
        cache.store(live, t0);
        assert!(cache.is_fresh(t0 + Duration::from_secs(30)));
        assert!(!cache.is_fresh(t0 + Duration::from_secs(65)));

        let stale_offline = cache.offline_fallback();
        assert!(stale_offline.is_offline);
        assert_eq!(stale_offline.temperature_c, Some(31));
    }

    #[test]
    fn resolve_weather_location_plan_routes_auto_vs_manual_modes_safely() {
        assert_eq!(
            resolve_weather_location_plan(WeatherLocationMode::Auto, ""),
            WeatherLocationPlan::Auto
        );
        assert_eq!(
            resolve_weather_location_plan(WeatherLocationMode::Manual, "  "),
            WeatherLocationPlan::ManualMissingCity
        );
        assert_eq!(
            resolve_weather_location_plan(WeatherLocationMode::Manual, " Bandung "),
            WeatherLocationPlan::ManualCity(String::from("Bandung"))
        );
    }

    #[test]
    fn parse_https_url_handles_standard_ports_and_queries() {
        assert_eq!(
            parse_https_url("https://api.open-meteo.com/v1/forecast?latitude=-3.4&longitude=114.4"),
            Some((
                true,
                String::from("api.open-meteo.com"),
                443,
                String::from("/v1/forecast?latitude=-3.4&longitude=114.4"),
            ))
        );
        assert_eq!(
            parse_https_url("https://ipwho.is/"),
            Some((true, String::from("ipwho.is"), 443, String::from("/")))
        );
        assert_eq!(parse_https_url("ftp://example.com/file"), None);
    }
}
