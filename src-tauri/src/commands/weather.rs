use tauri::AppHandle;

pub use limzshell_core::services::weather::{
    parse_bigdatacloud_city, parse_geojs_location, parse_ipwho_location, parse_nominatim_city,
    parse_open_meteo_geocoding_location, resolve_accurate_location_blocking,
    resolve_weather_location_plan, url_encode_component, WeatherLocationPlan,
};

use crate::commands::system::current_weather_location_settings;
use crate::models::{AccurateLocation, WeatherLocationMode};

/// Resolves location using either Open-Meteo city geocoding (`manual` mode, skipping WinRT/IP/reverse-geocoding)
/// or Windows native WinRT `Geolocator` with reverse-geocoding & IP fallback (`auto` mode).
#[tauri::command]
pub async fn get_accurate_location(
    app: AppHandle,
    mode: Option<WeatherLocationMode>,
    manual_city: Option<String>,
) -> Result<AccurateLocation, String> {
    let (stored_mode, stored_city) = current_weather_location_settings(&app);
    let effective_mode = mode.unwrap_or(stored_mode);
    let effective_city = manual_city.unwrap_or(stored_city);

    tokio::task::spawn_blocking(move || {
        resolve_accurate_location_blocking(effective_mode, &effective_city)
    })
    .await
    .map_err(|e| format!("Location lookup task failed: {e}"))?
}
