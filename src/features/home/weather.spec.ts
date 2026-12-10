import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  conditionKey,
  locateCurrentWeather,
  selectWeatherCity,
  setWeatherEnabled,
  weather,
} from "./weather.svelte.js";

const mocks = vi.hoisted(() => ({
  httpFetch: vi.fn(),
  settingsLoad: vi.fn(),
  settingsSave: vi.fn(),
  weatherFetch: vi.fn(),
  weatherSearchCities: vi.fn(),
}));

vi.mock("../../app/tauri.js", () => ({
  call: vi.fn(),
  httpFetch: mocks.httpFetch,
  setAlwaysOnTop: vi.fn().mockResolvedValue(undefined),
  settingsLoad: mocks.settingsLoad,
  settingsSave: mocks.settingsSave,
  weatherFetch: mocks.weatherFetch,
  weatherSearchCities: mocks.weatherSearchCities,
}));

beforeEach(() => {
  weather.enabled = false;
  weather.pinnedCity = null;
  weather.city = null;
  weather.loading = false;
  weather.current = null;
  weather.error = false;
  for (const fn of Object.values(mocks)) fn.mockReset();
  mocks.settingsLoad.mockResolvedValue({
    theme: "pearl",
    alwaysOnTop: false,
    chartColor: "#3C9FDF",
    language: "zh",
    searchEngine: "",
    homeHeaderHeight: 0,
    panelWidths: {},
    imageConverterOptions: null,
    chartStudioPresets: [],
    weatherEnabled: true,
    weatherConfigured: true,
    weatherCity: null,
  });
  mocks.settingsSave.mockResolvedValue(undefined);
});

describe("weather condition labels", () => {
  it.each([
    [0, "home.weatherClear"],
    [3, "home.weatherCloudy"],
    [45, "home.weatherFog"],
    [61, "home.weatherRain"],
    [73, "home.weatherSnow"],
    [95, "home.weatherStorm"],
  ])("maps WMO code %i to %s", (code, key) => {
    expect(conditionKey(code)).toBe(key);
  });
});

describe("weather auto-location and manual city pinning", () => {
  it("falls back to secondary IP provider when primary ipwho.is fails", async () => {
    weather.enabled = true;
    mocks.httpFetch
      .mockRejectedValueOnce(new Error("ipwho timeout"))
      .mockResolvedValueOnce(
        new Response(
          JSON.stringify({
            city: "Macau",
            country: "Macao",
            latitude: "22.20",
            longitude: "113.54",
            timezone: "Asia/Macau",
          }),
          { status: 200 },
        ),
      )
      .mockResolvedValueOnce(
        new Response(
          JSON.stringify({
            current: {
              temperature_2m: 21.4,
              apparent_temperature: 20.8,
              relative_humidity_2m: 68,
              wind_speed_10m: 12,
              weather_code: 1,
            },
          }),
          { status: 200 },
        ),
      );

    await locateCurrentWeather();
    expect(weather.error).toBe(false);
    expect(weather.city?.name).toBe("Macau");
    expect(weather.current?.temperature).toBe(21.4);
  });

  it("pins a user-selected city and clears loading when disabled", async () => {
    weather.enabled = true;
    mocks.httpFetch.mockResolvedValueOnce(
      new Response(
        JSON.stringify({
          current: {
            temperature_2m: 14,
            apparent_temperature: 12,
            relative_humidity_2m: 45,
            wind_speed_10m: 9,
            weather_code: 0,
          },
        }),
        { status: 200 },
      ),
    );

    await selectWeatherCity({
      name: "北京",
      country: "中国",
      admin1: "北京",
      latitude: 39.9042,
      longitude: 116.4074,
      timezone: "Asia/Shanghai",
    });

    expect(weather.pinnedCity?.name).toBe("北京");
    expect(weather.current?.temperature).toBe(14);

    await setWeatherEnabled(false);
    expect(weather.enabled).toBe(false);
    expect(weather.loading).toBe(false);
    expect(weather.current).toBeNull();
  });
});
