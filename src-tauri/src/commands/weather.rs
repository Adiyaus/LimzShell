use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::Value;
use windows::core::{RuntimeType, HSTRING};
use windows::Devices::Geolocation::{GeolocationAccessStatus, Geolocator, PositionAccuracy};
use windows::Foundation::{
    AsyncOperationCompletedHandler, AsyncOperationWithProgressCompletedHandler, AsyncStatus,
    IAsyncOperation, IAsyncOperationWithProgress, TimeSpan, Uri,
};
use windows::Web::Http::HttpClient;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

use crate::models::AccurateLocation;

const WINRT_LOCATION_TIMEOUT_MS: u64 = 4500;
const WINRT_LOCATION_MAX_AGE_SECS: i64 = 300;
const HTTP_TIMEOUT_MS: u64 = 3500;
const TICKS_PER_SECOND: i64 = 10_000_000;
const LOCATION_USER_AGENT: &str = "LimzShell/1.0";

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

fn await_async_op_progress<T: RuntimeType + 'static, P: RuntimeType + 'static>(
    op: IAsyncOperationWithProgress<T, P>,
    timeout: Duration,
) -> Result<T, String> {
    if timeout.is_zero() {
        let _ = op.Cancel();
        return Err(String::from("WinRT HTTP operation timed out"));
    }

    let (tx, rx) = mpsc::sync_channel::<()>(1);
    let handler = AsyncOperationWithProgressCompletedHandler::new(move |_, _| {
        let _ = tx.try_send(());
        Ok(())
    });

    if op.SetCompleted(&handler).is_ok()
        && op.Status().is_ok_and(|s| s == AsyncStatus::Started)
        && rx.recv_timeout(timeout).is_err()
    {
        let _ = op.Cancel();
        return Err(String::from("WinRT HTTP operation timed out"));
    }

    op.GetResults()
        .map_err(|e| format!("WinRT HTTP GetResults failed: {e}"))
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
    let basic = geoposition.Coordinate().ok()?.Point().ok()?.Position().ok()?;

    if is_valid_coords(basic.Latitude, basic.Longitude) {
        Some((basic.Latitude, basic.Longitude))
    } else {
        None
    }
}

fn http_get_json(url: &str, timeout: Duration) -> Option<Value> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let client = HttpClient::new().ok()?;
    if let Ok(headers) = client.DefaultRequestHeaders() {
        if let Ok(ua) = headers.UserAgent() {
            let _ = ua.TryParseAdd(&HSTRING::from(LOCATION_USER_AGENT));
        }
    }

    let uri = Uri::CreateUri(&HSTRING::from(url)).ok()?;
    let op = client.GetStringAsync(&uri).ok()?;
    let raw = await_async_op_progress(op, timeout).ok()?;
    serde_json::from_str::<Value>(&raw.to_string()).ok()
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

/// Detects location using Windows native WinRT `Geolocator` (Wi-Fi triangulation) with IP fallback.
#[tauri::command]
pub async fn get_accurate_location() -> Result<AccurateLocation, String> {
    tokio::task::spawn_blocking(|| {
        if let Some((lat, lon)) = try_windows_geolocation() {
            let city = reverse_geocode_city(lat, lon);
            #[cfg(debug_assertions)]
            eprintln!("[WEATHER] Accurate location via WinRT Geolocator -> {city} ({lat:.4}, {lon:.4})");
            return Ok(AccurateLocation {
                city,
                latitude: lat,
                longitude: lon,
                source: String::from("windows_location"),
            });
        }

        if let Some(ip_loc) = detect_ip_location() {
            #[cfg(debug_assertions)]
            eprintln!(
                "[WEATHER] Accurate location via IP fallback -> {} ({:.4}, {:.4})",
                ip_loc.city, ip_loc.latitude, ip_loc.longitude
            );
            return Ok(ip_loc);
        }

        Err(String::from("Unable to determine accurate location"))
    })
    .await
    .map_err(|e| format!("Location lookup task failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_reverse_geocode_extracts_city_or_locality_fallbacks() {
        assert_eq!(
            parse_bigdatacloud_city(&json!({
                "city": "Bandung",
                "locality": "Coblong",
                "principalSubdivision": "West Java"
            })),
            Some(String::from("Bandung"))
        );
        assert_eq!(
            parse_bigdatacloud_city(&json!({
                "city": "",
                "locality": "Depok",
                "principalSubdivision": "West Java"
            })),
            Some(String::from("Depok"))
        );
        assert_eq!(
            parse_nominatim_city(&json!({
                "address": { "town": "Cibinong", "state": "West Java" }
            })),
            Some(String::from("Cibinong"))
        );
    }

    #[test]
    fn parse_ip_location_handles_numeric_and_string_coords_with_ip_source() {
        let ipwho = parse_ipwho_location(&json!({
            "success": true,
            "city": "Surabaya",
            "region": "East Java",
            "latitude": -7.2575,
            "longitude": 112.7521
        }))
        .unwrap();
        assert_eq!(ipwho.city, "Surabaya");
        assert_eq!(ipwho.source, "ip");

        assert_eq!(
            parse_ipwho_location(&json!({ "success": false, "city": "X", "latitude": 0.0, "longitude": 0.0 })),
            None
        );

        let geojs = parse_geojs_location(&json!({
            "city": "Yogyakarta",
            "region": "DIY",
            "latitude": "-7.7956",
            "longitude": "110.3695"
        }))
        .unwrap();
        assert_eq!(geojs.city, "Yogyakarta");
        assert_eq!(geojs.source, "ip");
        assert!((geojs.latitude + 7.7956).abs() < 1e-6);
    }
}
