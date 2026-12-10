import type { WeatherCity } from "../../lib/contracts/generated/settings/WeatherCity.js";
import type { WeatherSnapshot } from "../../lib/contracts/generated/settings/WeatherSnapshot.js";
import * as client from "../../app/tauri.js";
import { app, patchSettings } from "../../app/state.svelte";

export interface CurrentWeather {
  temperature: number;
  feelsLike: number;
  humidity: number;
  windSpeed: number;
  code: number;
}

interface WeatherState {
  enabled: boolean;
  /** User-pinned city stored in SettingsDoc.weatherCity; null means auto-locate by IP. */
  pinnedCity: WeatherCity | null;
  /** Currently displayed city (pinned or auto-located). */
  city: WeatherCity | null;
  loading: boolean;
  current: CurrentWeather | null;
  error: boolean;
}

export const weather = $state<WeatherState>({
  enabled: false,
  pinnedCity: null,
  city: null,
  loading: false,
  current: null,
  error: false,
});

const AUTO_CITY_CACHE_KEY = "mynx-weather-auto-city";

let settingsLoaded = false;
let preferencesTouched = false;
let cityTouched = false;
let requestVersion = 0;
let lastRequestedLanguage: typeof app.language | null = null;
let onlineListenerRegistered = false;

function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function readCachedAutoCity(): WeatherCity | null {
  if (typeof localStorage === "undefined") return null;
  try {
    const raw = localStorage.getItem(AUTO_CITY_CACHE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<WeatherCity>;
    if (
      typeof parsed.name === "string" &&
      parsed.name.trim() &&
      Number.isFinite(parsed.latitude) &&
      Number.isFinite(parsed.longitude)
    ) {
      return {
        name: parsed.name.trim(),
        country: typeof parsed.country === "string" ? parsed.country : "",
        admin1: typeof parsed.admin1 === "string" ? parsed.admin1 : null,
        latitude: parsed.latitude!,
        longitude: parsed.longitude!,
        timezone: typeof parsed.timezone === "string" ? parsed.timezone : null,
      };
    }
  } catch {
    // Ignore malformed cache.
  }
  return null;
}

function writeCachedAutoCity(city: WeatherCity): void {
  if (typeof localStorage === "undefined") return;
  try {
    localStorage.setItem(AUTO_CITY_CACHE_KEY, JSON.stringify(city));
  } catch {
    // Storage quota/unavailable is non-fatal.
  }
}

function ensureOnlineRecovery(): void {
  if (onlineListenerRegistered || typeof window === "undefined") return;
  onlineListenerRegistered = true;
  window.addEventListener("online", () => {
    if (weather.enabled && !weather.current && !weather.loading) {
      void locateCurrentWeather();
    }
  });
}

export async function loadWeatherSettings(): Promise<void> {
  ensureOnlineRecovery();
  if (settingsLoaded) {
    if (
      weather.enabled &&
      (!weather.current || lastRequestedLanguage !== app.language) &&
      !weather.loading
    ) {
      await locateCurrentWeather();
    }
    return;
  }
  try {
    const settings = await client.settingsLoad();
    settingsLoaded = true;
    if (!preferencesTouched) {
      weather.enabled = settings.weatherConfigured ? settings.weatherEnabled : true;
    }
    if (!cityTouched) {
      weather.pinnedCity = settings.weatherCity ?? null;
    }
    if (!settings.weatherConfigured && !preferencesTouched) {
      void patchSettings({ weatherEnabled: true, weatherConfigured: true });
    }
    if (weather.enabled) {
      await locateCurrentWeather();
    }
  } catch {
    // Plain browser preview without Tauri: keep disabled unless explicitly enabled.
  }
}

export async function setWeatherEnabled(enabled: boolean): Promise<void> {
  preferencesTouched = true;
  weather.enabled = enabled;
  requestVersion += 1;
  if (!enabled) {
    weather.loading = false;
    weather.city = null;
    weather.current = null;
    weather.error = false;
  }
  await patchSettings({ weatherEnabled: enabled, weatherConfigured: true });
  if (enabled) await locateCurrentWeather();
}

/** Pin a specific city, or pass `null` to return to automatic IP location. */
export async function selectWeatherCity(city: WeatherCity | null): Promise<void> {
  cityTouched = true;
  weather.pinnedCity = city;
  if (city) {
    weather.city = city;
  }
  await patchSettings({ weatherCity: city });
  if (weather.enabled) {
    await locateCurrentWeather();
  }
}

export async function refreshWeather(): Promise<void> {
  await locateCurrentWeather();
}

function applySnapshot(snapshot: WeatherSnapshot): void {
  weather.city = snapshot.city;
  weather.current = {
    temperature: snapshot.temperature,
    feelsLike: snapshot.feelsLike,
    humidity: snapshot.humidity,
    windSpeed: snapshot.windSpeed,
    code: snapshot.code,
  };
  weather.error = false;
}

export async function locateCurrentWeather(): Promise<void> {
  if (!weather.enabled) return;
  const version = ++requestVersion;
  const language = app.language;
  const targetCity = weather.pinnedCity;
  lastRequestedLanguage = language;
  weather.loading = true;
  weather.error = false;

  // Show cached auto city label while refreshing if nothing is displayed yet.
  if (!weather.city) {
    weather.city = targetCity ?? readCachedAutoCity();
  }

  try {
    const snapshot = isTauriRuntime()
      ? await fetchViaRustWithCacheFallback(targetCity, language)
      : await fetchViaBrowserFallback(targetCity, language);
    if (version !== requestVersion || !weather.enabled) return;
    if (!targetCity) {
      writeCachedAutoCity(snapshot.city);
    }
    applySnapshot(snapshot);
  } catch {
    if (version === requestVersion) {
      if (!weather.current) {
        weather.city = targetCity;
      }
      weather.error = true;
    }
  } finally {
    if (version === requestVersion) {
      weather.loading = false;
    }
  }
}

async function fetchViaRustWithCacheFallback(
  pinnedCity: WeatherCity | null,
  language: string,
): Promise<WeatherSnapshot> {
  try {
    return await client.weatherFetch(pinnedCity, language);
  } catch (err) {
    // If IP geolocation failed transiently, try the last cached auto-located city.
    if (!pinnedCity) {
      const cached = readCachedAutoCity();
      if (cached) {
        return await client.weatherFetch(cached, language);
      }
    }
    throw err;
  }
}

export async function searchWeatherCities(query: string): Promise<WeatherCity[]> {
  const q = query.trim();
  if (!q) return [];
  const language = app.language;
  if (isTauriRuntime()) {
    return client.weatherSearchCities(q, language);
  }
  const lang = language === "zh" ? "zh" : "en";
  const url = `https://geocoding-api.open-meteo.com/v1/search?name=${encodeURIComponent(q)}&count=8&language=${lang}&format=json`;
  const payload = await browserRequestJson<{
    results?: Array<{
      name?: string;
      country?: string;
      admin1?: string;
      latitude?: number;
      longitude?: number;
      timezone?: string;
    }>;
  }>(url);
  return (payload.results ?? [])
    .filter((item) => Boolean(item.name) && Number.isFinite(item.latitude) && Number.isFinite(item.longitude))
    .map((item) => ({
      name: item.name!.trim(),
      country: item.country?.trim() || "",
      admin1: item.admin1?.trim() || null,
      latitude: item.latitude!,
      longitude: item.longitude!,
      timezone: item.timezone?.trim() || null,
    }));
}

async function fetchViaBrowserFallback(
  pinnedCity: WeatherCity | null,
  language: string,
): Promise<WeatherSnapshot> {
  const city = pinnedCity ?? (await locateByIpBrowser(language));
  const currentFields =
    "temperature_2m,relative_humidity_2m,apparent_temperature,weather_code,wind_speed_10m";
  const timezone = encodeURIComponent(city.timezone || "auto");
  const url = `https://api.open-meteo.com/v1/forecast?latitude=${city.latitude}&longitude=${city.longitude}&current=${currentFields}&timezone=${timezone}`;
  const payload = await browserRequestJson<{
    current?: {
      temperature_2m?: number;
      relative_humidity_2m?: number;
      apparent_temperature?: number;
      weather_code?: number;
      wind_speed_10m?: number;
    };
  }>(url);
  const cur = payload.current;
  if (!cur || !Number.isFinite(cur.temperature_2m) || !Number.isFinite(cur.weather_code)) {
    throw new Error("Weather response missing current conditions");
  }
  return {
    city,
    temperature: cur.temperature_2m!,
    feelsLike: Number.isFinite(cur.apparent_temperature) ? cur.apparent_temperature! : cur.temperature_2m!,
    humidity: Number.isFinite(cur.relative_humidity_2m) ? cur.relative_humidity_2m! : 0,
    windSpeed: Number.isFinite(cur.wind_speed_10m) ? cur.wind_speed_10m! : 0,
    code: cur.weather_code!,
  };
}

async function locateByIpBrowser(language: string): Promise<WeatherCity> {
  const locale = language === "zh" ? "zh-CN" : "en";
  try {
    const loc = await browserRequestJson<{
      success?: boolean;
      city?: string;
      region?: string;
      country?: string;
      latitude?: number;
      longitude?: number;
      timezone?: { id?: string };
    }>(`https://ipwho.is/?lang=${locale}`);
    if (loc.success === true && Number.isFinite(loc.latitude) && Number.isFinite(loc.longitude)) {
      const name = loc.city?.trim() || loc.region?.trim() || loc.country?.trim();
      if (name) {
        return {
          name,
          country: loc.country?.trim() || "",
          admin1: loc.city?.trim() ? loc.region?.trim() || null : null,
          latitude: loc.latitude!,
          longitude: loc.longitude!,
          timezone: loc.timezone?.id || null,
        };
      }
    }
  } catch {
    // Fall through to secondary provider.
  }

  const geo = await browserRequestJson<{
    city?: string;
    region?: string;
    country?: string;
    latitude?: string;
    longitude?: string;
    timezone?: string;
  }>("https://get.geojs.io/v1/ip/geo.json");
  const lat = Number(geo.latitude);
  const lon = Number(geo.longitude);
  const name = geo.city?.trim() || geo.region?.trim() || geo.country?.trim();
  if (!name || !Number.isFinite(lat) || !Number.isFinite(lon)) {
    throw new Error("Browser IP geolocation failed");
  }
  return {
    name,
    country: geo.country?.trim() || "",
    admin1: geo.city?.trim() ? geo.region?.trim() || null : null,
    latitude: lat,
    longitude: lon,
    timezone: geo.timezone?.trim() || null,
  };
}

async function browserRequestJson<T>(url: string): Promise<T> {
  const controller = new AbortController();
  const timeout = setTimeout(() => controller.abort(), 8_000);
  try {
    const response = await client.httpFetch(url, { signal: controller.signal });
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    return (await response.json()) as T;
  } finally {
    clearTimeout(timeout);
  }
}

export function conditionKey(code: number): string {
  if (code === 0) return "home.weatherClear";
  if (code <= 3) return "home.weatherCloudy";
  if (code === 45 || code === 48) return "home.weatherFog";
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) return "home.weatherSnow";
  if (code >= 95) return "home.weatherStorm";
  if ((code >= 51 && code <= 67) || (code >= 80 && code <= 82)) return "home.weatherRain";
  return "home.weatherCloudy";
}
