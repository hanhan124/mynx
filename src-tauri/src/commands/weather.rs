//! Home-page weather commands: multi-provider IP geolocation fallback,
//! Open-Meteo / wttr.in current conditions, and Open-Meteo city geocoding.
//! Running through Rust `reqwest` (with system proxy + SOCKS + native roots)
//! avoids WebView CORS and single-provider rate limits.

use std::time::Duration;

use mynx_contracts::settings::{WeatherCity, WeatherSnapshot};
use serde::Deserialize;

use crate::error::CommandError;

fn http_client(timeout_secs: u64) -> Result<reqwest::Client, CommandError> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(timeout_secs))
        .connect_timeout(Duration::from_secs(4))
        .user_agent("Mynx/3.0")
        .build()
        .map_err(|e| CommandError::io(format!("HTTP client init failed: {e}")))
}

fn clean_opt(raw: Option<String>) -> Option<String> {
    raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn build_city(
    city: Option<String>,
    region: Option<String>,
    country: Option<String>,
    latitude: f64,
    longitude: f64,
    timezone: Option<String>,
) -> Option<WeatherCity> {
    if !latitude.is_finite() || !longitude.is_finite() {
        return None;
    }
    let city_clean = clean_opt(city);
    let region_clean = clean_opt(region);
    let country_clean = clean_opt(country);
    let name = city_clean
        .clone()
        .or_else(|| region_clean.clone())
        .or_else(|| country_clean.clone())?;
    Some(WeatherCity {
        name,
        country: country_clean.unwrap_or_default(),
        admin1: if city_clean.is_some() { region_clean } else { None },
        latitude,
        longitude,
        timezone: clean_opt(timezone),
    })
}

async fn locate_via_ipwhois(client: &reqwest::Client, locale: &str) -> Option<WeatherCity> {
    #[derive(Deserialize)]
    struct Tz {
        id: Option<String>,
    }
    #[derive(Deserialize)]
    struct Resp {
        success: Option<bool>,
        city: Option<String>,
        region: Option<String>,
        country: Option<String>,
        latitude: Option<f64>,
        longitude: Option<f64>,
        timezone: Option<Tz>,
    }
    let url = format!("https://ipwho.is/?lang={locale}");
    let resp: Resp = client.get(url).send().await.ok()?.json().await.ok()?;
    if resp.success != Some(true) {
        return None;
    }
    build_city(
        resp.city,
        resp.region,
        resp.country,
        resp.latitude?,
        resp.longitude?,
        resp.timezone.and_then(|t| t.id),
    )
}

async fn locate_via_ip_api(client: &reqwest::Client, locale: &str) -> Option<WeatherCity> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Resp {
        status: Option<String>,
        city: Option<String>,
        region_name: Option<String>,
        country: Option<String>,
        lat: Option<f64>,
        lon: Option<f64>,
        timezone: Option<String>,
    }
    let url = format!(
        "http://ip-api.com/json/?fields=status,country,regionName,city,lat,lon,timezone&lang={locale}"
    );
    let resp: Resp = client.get(url).send().await.ok()?.json().await.ok()?;
    if resp.status.as_deref() != Some("success") {
        return None;
    }
    build_city(
        resp.city,
        resp.region_name,
        resp.country,
        resp.lat?,
        resp.lon?,
        resp.timezone,
    )
}

async fn locate_via_ipapi_co(client: &reqwest::Client) -> Option<WeatherCity> {
    #[derive(Deserialize)]
    struct Resp {
        city: Option<String>,
        region: Option<String>,
        country_name: Option<String>,
        latitude: Option<f64>,
        longitude: Option<f64>,
        timezone: Option<String>,
    }
    let resp: Resp = client
        .get("https://ipapi.co/json/")
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    build_city(
        resp.city,
        resp.region,
        resp.country_name,
        resp.latitude?,
        resp.longitude?,
        resp.timezone,
    )
}

async fn locate_via_geojs(client: &reqwest::Client) -> Option<WeatherCity> {
    #[derive(Deserialize)]
    struct Resp {
        city: Option<String>,
        region: Option<String>,
        country: Option<String>,
        latitude: Option<String>,
        longitude: Option<String>,
        timezone: Option<String>,
    }
    let resp: Resp = client
        .get("https://get.geojs.io/v1/ip/geo.json")
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    let lat: f64 = resp.latitude?.trim().parse().ok()?;
    let lon: f64 = resp.longitude?.trim().parse().ok()?;
    build_city(resp.city, resp.region, resp.country, lat, lon, resp.timezone)
}

async fn locate_by_ip(lang: &str) -> Result<WeatherCity, CommandError> {
    let client = http_client(5)?;
    let locale = if lang == "zh" { "zh-CN" } else { "en" };

    if let Some(city) = locate_via_ipwhois(&client, locale).await {
        return Ok(city);
    }
    if let Some(city) = locate_via_ip_api(&client, locale).await {
        return Ok(city);
    }
    if let Some(city) = locate_via_ipapi_co(&client).await {
        return Ok(city);
    }
    if let Some(city) = locate_via_geojs(&client).await {
        return Ok(city);
    }
    Err(CommandError::io(
        "All IP geolocation providers failed or timed out".to_string(),
    ))
}

fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

async fn fetch_open_meteo(
    client: &reqwest::Client,
    city: &WeatherCity,
) -> Option<WeatherSnapshot> {
    #[derive(Deserialize)]
    struct Current {
        temperature_2m: Option<f64>,
        relative_humidity_2m: Option<f64>,
        apparent_temperature: Option<f64>,
        weather_code: Option<i32>,
        wind_speed_10m: Option<f64>,
    }
    #[derive(Deserialize)]
    struct Resp {
        current: Option<Current>,
    }
    let tz = percent_encode(city.timezone.as_deref().unwrap_or("auto"));
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={}&longitude={}&current=temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m&timezone={tz}",
        city.latitude, city.longitude
    );
    let resp: Resp = client.get(url).send().await.ok()?.json().await.ok()?;
    let cur = resp.current?;
    let temp = cur.temperature_2m.filter(|v| v.is_finite())?;
    let code = cur.weather_code?;
    Some(WeatherSnapshot {
        city: city.clone(),
        temperature: temp,
        feels_like: cur.apparent_temperature.filter(|v| v.is_finite()).unwrap_or(temp),
        humidity: cur.relative_humidity_2m.filter(|v| v.is_finite()).unwrap_or(0.0),
        wind_speed: cur.wind_speed_10m.filter(|v| v.is_finite()).unwrap_or(0.0),
        code,
    })
}

fn map_wwo_to_wmo(wwo: i32) -> i32 {
    match wwo {
        113 => 0,
        116 | 119 | 122 => 2,
        143 | 248 | 260 => 45,
        179 | 182 | 185 | 227 | 230 | 320..=338 | 368..=377 | 392..=395 => 73,
        200 | 386 | 389 => 95,
        176 | 263..=317 | 350..=365 => 61,
        _ => 2,
    }
}

async fn fetch_wttr_fallback(
    client: &reqwest::Client,
    city: &WeatherCity,
) -> Option<WeatherSnapshot> {
    #[derive(Deserialize)]
    struct Cond {
        #[serde(rename = "temp_C")]
        temp_c: Option<String>,
        #[serde(rename = "FeelsLikeC")]
        feels_like_c: Option<String>,
        humidity: Option<String>,
        #[serde(rename = "windspeedKmph")]
        wind_kmph: Option<String>,
        #[serde(rename = "weatherCode")]
        weather_code: Option<String>,
    }
    #[derive(Deserialize)]
    struct Resp {
        current_condition: Option<Vec<Cond>>,
    }
    let url = format!("https://wttr.in/{:.4},{:.4}?format=j1", city.latitude, city.longitude);
    let resp: Resp = client.get(url).send().await.ok()?.json().await.ok()?;
    let cur = resp.current_condition?.into_iter().next()?;
    let temp: f64 = cur.temp_c?.parse().ok()?;
    let feels: f64 = cur.feels_like_c.and_then(|s| s.parse().ok()).unwrap_or(temp);
    let humidity: f64 = cur.humidity.and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let wind: f64 = cur.wind_kmph.and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let wwo: i32 = cur.weather_code.and_then(|s| s.parse().ok()).unwrap_or(116);
    Some(WeatherSnapshot {
        city: city.clone(),
        temperature: temp,
        feels_like: feels,
        humidity,
        wind_speed: wind,
        code: map_wwo_to_wmo(wwo),
    })
}

/// Locate (when `city` is `None`) and fetch current weather conditions.
#[tauri::command]
pub async fn weather_fetch(
    city: Option<WeatherCity>,
    lang: String,
) -> Result<WeatherSnapshot, CommandError> {
    let resolved_city = match city {
        Some(c) => c,
        None => locate_by_ip(&lang).await?,
    };
    let client = http_client(8)?;
    if let Some(snapshot) = fetch_open_meteo(&client, &resolved_city).await {
        return Ok(snapshot);
    }
    if let Some(snapshot) = fetch_wttr_fallback(&client, &resolved_city).await {
        return Ok(snapshot);
    }
    Err(CommandError::io(
        "Weather forecast providers failed or timed out".to_string(),
    ))
}

/// Search cities worldwide via Open-Meteo Geocoding API (no API key required).
#[tauri::command]
pub async fn weather_search_cities(
    query: String,
    lang: String,
) -> Result<Vec<WeatherCity>, CommandError> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    #[derive(Deserialize)]
    struct Item {
        name: Option<String>,
        country: Option<String>,
        admin1: Option<String>,
        latitude: Option<f64>,
        longitude: Option<f64>,
        timezone: Option<String>,
    }
    #[derive(Deserialize)]
    struct Resp {
        results: Option<Vec<Item>>,
    }
    let client = http_client(6)?;
    let language = if lang == "zh" { "zh" } else { "en" };
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=8&language={language}&format=json",
        percent_encode(q)
    );
    let resp: Resp = client
        .get(url)
        .send()
        .await
        .map_err(|e| CommandError::io(format!("City search failed: {e}")))?
        .json()
        .await
        .map_err(|e| CommandError::io(format!("City search parse failed: {e}")))?;
    let cities = resp
        .results
        .unwrap_or_default()
        .into_iter()
        .filter_map(|item| {
            build_city(
                item.name,
                item.admin1,
                item.country,
                item.latitude?,
                item.longitude?,
                item.timezone,
            )
        })
        .collect();
    Ok(cities)
}
