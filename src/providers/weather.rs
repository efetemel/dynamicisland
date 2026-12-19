use crate::config::TempUnit;
use serde::Deserialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherCondition {
    Clear,
    PartlyCloudy,
    Cloudy,
    Fog,
    Drizzle,
    Rain,
    Snow,
    Storm,
}

impl WeatherCondition {
    pub fn from_wmo(code: u32) -> Self {
        match code {
            0 => Self::Clear,
            1 | 2 => Self::PartlyCloudy,
            3 => Self::Cloudy,
            45 | 48 => Self::Fog,
            51 | 53 | 55 | 56 | 57 => Self::Drizzle,
            61 | 63 | 65 | 66 | 67 | 80 | 81 | 82 => Self::Rain,
            71 | 73 | 75 | 77 | 85 | 86 => Self::Snow,
            95 | 96 | 99 => Self::Storm,
            _ => Self::PartlyCloudy,
        }
    }

    pub fn i18n_key(&self) -> &'static str {
        match self {
            Self::Clear => "weather_clear",
            Self::PartlyCloudy => "weather_partly_cloudy",
            Self::Cloudy => "weather_cloudy",
            Self::Fog => "weather_fog",
            Self::Drizzle => "weather_drizzle",
            Self::Rain => "weather_rain",
            Self::Snow => "weather_snow",
            Self::Storm => "weather_storm",
        }
    }
}

#[derive(Debug, Clone)]
pub struct HourlyPoint {
    pub hour_label: String,
    pub temp_c: f32,
    pub condition: WeatherCondition,
}

#[derive(Debug, Clone)]
pub struct WeatherSnapshot {
    pub loaded: bool,
    pub failed: bool,
    pub city: String,
    pub temp_c: f32,
    pub feels_like_c: f32,
    pub min_c: f32,
    pub max_c: f32,
    pub wind_kmh: f32,
    pub humidity: u32,
    pub condition: WeatherCondition,
    pub hourly: Vec<HourlyPoint>,
}

impl Default for WeatherSnapshot {
    fn default() -> Self {
        Self {
            loaded: false,
            failed: false,
            city: "Istanbul".to_string(),
            temp_c: 0.0,
            feels_like_c: 0.0,
            min_c: 0.0,
            max_c: 0.0,
            wind_kmh: 0.0,
            humidity: 0,
            condition: WeatherCondition::Clear,
            hourly: Vec::new(),
        }
    }
}

impl WeatherSnapshot {
    pub fn format_temp(&self, temp_c: f32, unit: TempUnit) -> String {
        match unit {
            TempUnit::Celsius => format!("{:.0}°", temp_c.round()),
            TempUnit::Fahrenheit => format!("{:.0}°", (temp_c * 9.0 / 5.0 + 32.0).round()),
        }
    }
}

#[derive(Deserialize)]
struct OpenMeteoResp {
    current: OpenMeteoCurrent,
    daily: Option<OpenMeteoDaily>,
    hourly: Option<OpenMeteoHourly>,
}

#[derive(Deserialize)]
struct OpenMeteoCurrent {
    temperature_2m: f32,
    apparent_temperature: f32,
    relative_humidity_2m: u32,
    wind_speed_10m: f32,
    weather_code: u32,
}

#[derive(Deserialize)]
struct OpenMeteoDaily {
    temperature_2m_max: Vec<f32>,
    temperature_2m_min: Vec<f32>,
}

#[derive(Deserialize)]
struct OpenMeteoHourly {
    time: Vec<String>,
    temperature_2m: Vec<f32>,
    weather_code: Vec<u32>,
}

#[derive(Deserialize)]
struct GeoResp {
    results: Option<Vec<GeoItem>>,
}

#[derive(Deserialize)]
struct GeoItem {
    name: String,
    latitude: f64,
    longitude: f64,
}

pub fn geocode_city(city: &str) -> Option<(String, f64, f64)> {
    let encoded: String = city
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            b' ' => "%20".to_string(),
            _ => format!("%{:02X}", b),
        })
        .collect();
    let url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={encoded}&count=1&format=json"
    );
    let resp: GeoResp = ureq::get(&url)
        .timeout(Duration::from_secs(6))
        .call()
        .ok()?
        .into_json()
        .ok()?;
    let item = resp.results?.into_iter().next()?;
    Some((item.name, item.latitude, item.longitude))
}

pub fn fetch_weather(city: &str, lat: f64, lon: f64) -> Option<WeatherSnapshot> {
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m&hourly=temperature_2m,weather_code&daily=temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=2"
    );
    let resp: OpenMeteoResp = ureq::get(&url)
        .timeout(Duration::from_secs(8))
        .call()
        .ok()?
        .into_json()
        .ok()?;

    let min_c = resp
        .daily
        .as_ref()
        .and_then(|d| d.temperature_2m_min.first().copied())
        .unwrap_or(resp.current.temperature_2m);
    let max_c = resp
        .daily
        .as_ref()
        .and_then(|d| d.temperature_2m_max.first().copied())
        .unwrap_or(resp.current.temperature_2m);

    let now_hour = chrono::Local::now().format("%Y-%m-%dT%H").to_string();
    let mut hourly = Vec::new();
    if let Some(h) = resp.hourly {
        let start_idx = h
            .time
            .iter()
            .position(|t| t.starts_with(&now_hour))
            .unwrap_or(0);
        for i in (start_idx + 1)..(start_idx + 6).min(h.time.len()) {
            let label = h.time[i]
                .split('T')
                .nth(1)
                .unwrap_or("00:00")
                .to_string();
            hourly.push(HourlyPoint {
                hour_label: label,
                temp_c: *h.temperature_2m.get(i).unwrap_or(&resp.current.temperature_2m),
                condition: WeatherCondition::from_wmo(*h.weather_code.get(i).unwrap_or(&0)),
            });
        }
    }

    Some(WeatherSnapshot {
        loaded: true,
        failed: false,
        city: city.to_string(),
        temp_c: resp.current.temperature_2m,
        feels_like_c: resp.current.apparent_temperature,
        min_c,
        max_c,
        wind_kmh: resp.current.wind_speed_10m,
        humidity: resp.current.relative_humidity_2m,
        condition: WeatherCondition::from_wmo(resp.current.weather_code),
        hourly,
    })
}

pub struct WeatherTarget {
    pub city: String,
    pub lat: f64,
    pub lon: f64,
    pub dirty: bool,
}

pub fn spawn_weather_worker(
    target: Arc<Mutex<WeatherTarget>>,
    state: Arc<Mutex<WeatherSnapshot>>,
    notify_redraw: Arc<dyn Fn() + Send + Sync>,
) {
    std::thread::Builder::new()
        .name("weather-worker".into())
        .spawn(move || {
            let mut next_fetch_at: Option<Instant> = None;
            loop {
                let (city, lat, lon, dirty) = {
                    let mut t = target.lock().unwrap_or_else(|e| e.into_inner());
                    let d = t.dirty;
                    t.dirty = false;
                    (t.city.clone(), t.lat, t.lon, d)
                };

                let should_fetch = dirty
                    || next_fetch_at
                        .map(|deadline| Instant::now() >= deadline)
                        .unwrap_or(true);

                if should_fetch {
                    let (final_city, final_lat, final_lon) = if dirty {
                        let resolved = geocode_city(&city).unwrap_or((city.clone(), lat, lon));
                        // Persist resolved coordinates so 15-minute refreshes do not revert!
                        let mut t = target.lock().unwrap_or_else(|e| e.into_inner());
                        if !t.dirty && t.city == city {
                            t.city = resolved.0.clone();
                            t.lat = resolved.1;
                            t.lon = resolved.2;
                        }
                        resolved
                    } else {
                        (city.clone(), lat, lon)
                    };

                    if let Some(snap) = fetch_weather(&final_city, final_lat, final_lon) {
                        *state.lock().unwrap_or_else(|e| e.into_inner()) = snap;
                        next_fetch_at = Some(Instant::now() + Duration::from_secs(15 * 60));
                    } else {
                        let mut s = state.lock().unwrap_or_else(|e| e.into_inner());
                        if !s.loaded {
                            s.failed = true;
                        }
                        // Retry in 2 minutes without risking Instant::now() underflow on early boot
                        next_fetch_at = Some(Instant::now() + Duration::from_secs(2 * 60));
                    }
                    notify_redraw();
                }

                std::thread::sleep(Duration::from_secs(2));
            }
        })
        .ok();
}
