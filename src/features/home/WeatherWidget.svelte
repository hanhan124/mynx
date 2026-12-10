<script lang="ts">
  import { onMount } from "svelte";
  import { Popover } from "bits-ui";
  import type { IconComponent } from "../../lib/icons.js";
  import type { WeatherCity } from "../../lib/contracts/generated/settings/WeatherCity.js";
  import IconCheck from "@tabler/icons-svelte/icons/check";
  import IconChevronDown from "@tabler/icons-svelte/icons/chevron-down";
  import IconCloud from "@tabler/icons-svelte/icons/cloud";
  import IconCloudFog from "@tabler/icons-svelte/icons/cloud-fog";
  import IconCloudRain from "@tabler/icons-svelte/icons/cloud-rain";
  import IconCurrentLocation from "@tabler/icons-svelte/icons/current-location";
  import IconMapPin from "@tabler/icons-svelte/icons/map-pin";
  import IconRefresh from "@tabler/icons-svelte/icons/refresh";
  import IconSearch from "@tabler/icons-svelte/icons/search";
  import IconSnowflake from "@tabler/icons-svelte/icons/snowflake";
  import IconSun from "@tabler/icons-svelte/icons/sun";
  import { t } from "../../app/i18n.svelte";
  import { app } from "../../app/state.svelte";
  import {
    conditionKey,
    loadWeatherSettings,
    refreshWeather,
    searchWeatherCities,
    selectWeatherCity,
    setWeatherEnabled,
    weather,
  } from "./weather.svelte.js";

  let observedLanguage = app.language;
  let cityPopoverOpen = $state(false);
  let cityQuery = $state("");
  let searchingCities = $state(false);
  let cityResults = $state<WeatherCity[]>([]);
  let searchTimer: ReturnType<typeof setTimeout> | null = null;
  let searchSeq = 0;

  onMount(() => {
    void loadWeatherSettings();
    return () => {
      if (searchTimer) clearTimeout(searchTimer);
    };
  });

  $effect(() => {
    const language = app.language;
    if (language === observedLanguage) return;
    observedLanguage = language;
    if (weather.enabled && !weather.pinnedCity) void refreshWeather();
  });

  function cityLabel(city: { name: string; admin1?: string | null; country: string }): string {
    return [...new Set([city.name, city.admin1, city.country].filter(Boolean))].join(" · ");
  }

  function weatherIcon(code: number): IconComponent {
    if (code === 0) return IconSun;
    if (code === 45 || code === 48) return IconCloudFog;
    if ((code >= 71 && code <= 77) || code === 85 || code === 86) return IconSnowflake;
    if (code >= 51) return IconCloudRain;
    return IconCloud;
  }

  function handleCitySearchInput(value: string): void {
    cityQuery = value;
    if (searchTimer) clearTimeout(searchTimer);
    const trimmed = value.trim();
    if (!trimmed) {
      cityResults = [];
      searchingCities = false;
      return;
    }
    searchingCities = true;
    const seq = ++searchSeq;
    searchTimer = setTimeout(() => {
      void searchWeatherCities(trimmed)
        .then((results) => {
          if (seq === searchSeq) cityResults = results;
        })
        .catch(() => {
          if (seq === searchSeq) cityResults = [];
        })
        .finally(() => {
          if (seq === searchSeq) searchingCities = false;
        });
    }, 260);
  }

  function pickCity(city: WeatherCity | null): void {
    cityPopoverOpen = false;
    cityQuery = "";
    cityResults = [];
    void selectWeatherCity(city);
  }
</script>

{#snippet cityPickerPopover(triggerText: string, triggerTitle: string)}
  <Popover.Root bind:open={cityPopoverOpen}>
    <Popover.Trigger
      class="inline-flex max-w-full items-center gap-1 rounded-full px-1.5 py-0.5 text-callout text-text-secondary transition-colors hover:bg-hover hover:text-text"
      title={triggerTitle}
      aria-label={t("home.weatherChooseCity")}
    >
      {#if weather.pinnedCity}
        <IconMapPin size={13} stroke={1.8} class="shrink-0 text-accent" aria-hidden="true" />
      {:else}
        <IconCurrentLocation size={13} stroke={1.8} class="shrink-0" aria-hidden="true" />
      {/if}
      <span class="mynx-truncate">{triggerText}</span>
      <IconChevronDown size={12} stroke={1.8} class="shrink-0 opacity-75" aria-hidden="true" />
    </Popover.Trigger>
    <Popover.Portal>
      <Popover.Content
        class="mynx-card mynx-popover z-50 flex w-[min(300px,88vw)] flex-col gap-1.5 p-2 shadow-(--mynx-shadow-pop)"
        sideOffset={8}
        align="center"
      >
        <button
          type="button"
          class="flex w-full items-center gap-2 rounded-(--mynx-radius-control) px-2.5 py-1.5 text-left text-callout {weather.pinnedCity === null
            ? 'bg-selected text-text'
            : 'text-text-secondary hover:bg-hover hover:text-text'}"
          onclick={() => pickCity(null)}
        >
          <IconCurrentLocation size={15} stroke={1.8} class="shrink-0 text-accent" aria-hidden="true" />
          <span class="min-w-0 flex-1">
            <span class="block font-medium">{t("home.weatherAutoMode")}</span>
            <span class="block text-caption2 text-text-secondary">{t("home.weatherAutoModeDesc")}</span>
          </span>
          {#if weather.pinnedCity === null}
            <IconCheck size={14} stroke={2} class="shrink-0 text-accent" aria-hidden="true" />
          {/if}
        </button>

        {#if weather.pinnedCity}
          <div class="flex items-center gap-2 rounded-(--mynx-radius-control) bg-selected px-2.5 py-1.5 text-callout text-text">
            <IconMapPin size={15} stroke={1.8} class="shrink-0 text-accent" aria-hidden="true" />
            <span class="mynx-truncate min-w-0 flex-1">{cityLabel(weather.pinnedCity)}</span>
            <span class="mynx-chip shrink-0 text-caption2">{t("home.weatherPinned")}</span>
          </div>
        {/if}

        <div class="mt-0.5 flex items-center gap-1.5 rounded-(--mynx-radius-control) border border-border bg-surface px-2.5 py-1">
          <IconSearch size={14} stroke={1.75} class="shrink-0 text-text-secondary" aria-hidden="true" />
          <input
            type="search"
            class="min-w-0 flex-1 bg-transparent text-callout outline-none"
            placeholder={t("home.weatherSearchPlaceholder")}
            value={cityQuery}
            oninput={(event) => handleCitySearchInput(event.currentTarget.value)}
            aria-label={t("home.weatherChooseCity")}
          />
        </div>

        {#if cityQuery.trim()}
          <div class="max-h-48 overflow-y-auto">
            {#if searchingCities}
              <p class="px-2.5 py-2 text-footnote text-text-secondary">{t("home.weatherSearching")}</p>
            {:else if cityResults.length === 0}
              <p class="px-2.5 py-2 text-footnote text-text-secondary">{t("home.weatherNoCityMatch")}</p>
            {:else}
              <ul class="flex flex-col gap-0.5">
                {#each cityResults as candidate (`${candidate.latitude},${candidate.longitude},${candidate.name}`)}
                  <li>
                    <button
                      type="button"
                      class="flex w-full items-center gap-2 rounded-(--mynx-radius-control) px-2.5 py-1.5 text-left text-callout text-text hover:bg-hover"
                      onclick={() => pickCity(candidate)}
                    >
                      <IconMapPin size={14} stroke={1.7} class="shrink-0 text-text-secondary" aria-hidden="true" />
                      <span class="mynx-truncate min-w-0 flex-1">{cityLabel(candidate)}</span>
                    </button>
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        {/if}

        <div class="border-t border-border pt-1">
          <button
            type="button"
            class="w-full rounded-(--mynx-radius-control) px-2.5 py-1 text-left text-footnote text-text-secondary hover:bg-hover hover:text-text"
            onclick={() => {
              cityPopoverOpen = false;
              void setWeatherEnabled(false);
            }}
          >
            {t("home.weatherDisable")}
          </button>
        </div>
      </Popover.Content>
    </Popover.Portal>
  </Popover.Root>
{/snippet}

<section class="mynx-weather flex min-w-0 items-center justify-center gap-2 text-text-secondary" aria-label={t("home.weatherTitle")}>
  {#if !weather.enabled}
    <IconCloud size={16} stroke={1.7} class="shrink-0" aria-hidden="true" />
    <div class="flex min-w-0 flex-wrap items-baseline gap-x-2">
      <p class="text-callout font-medium">{t("home.weatherTitle")}</p>
      <p class="text-footnote">{t("home.weatherOffHint")}</p>
    </div>
    <button
      type="button"
      class="mynx-btn mynx-btn-ghost h-7 min-h-7 shrink-0 px-2.5 text-footnote"
      onclick={() => void setWeatherEnabled(true)}
    >
      {t("home.weatherEnable")}
    </button>
  {:else}
    {#if weather.current}
      {@const WeatherIcon = weatherIcon(weather.current.code)}
      <span aria-hidden="true">
        <WeatherIcon size={16} stroke={1.7} class="shrink-0" />
      </span>
      <div class="flex min-w-0 flex-wrap items-center justify-center gap-x-2 gap-y-0.5 leading-tight">
        {@render cityPickerPopover(
          weather.city ? weather.city.name : t("home.weatherTitle"),
          weather.city ? cityLabel(weather.city) : t("home.weatherChooseCity"),
        )}
        <span class="text-headline font-semibold leading-none tabular-nums text-text">
          {Math.round(weather.current.temperature)}°C
        </span>
        <span class="text-footnote">{t(conditionKey(weather.current.code))}</span>
        <span class="text-footnote">
          {t("home.weatherDetails", {
            feelsLike: Math.round(weather.current.feelsLike),
            humidity: Math.round(weather.current.humidity),
            wind: Math.round(weather.current.windSpeed),
          })}
        </span>
      </div>
    {:else}
      <div class="flex min-w-0 flex-wrap items-center justify-center gap-x-2 gap-y-1">
        {@render cityPickerPopover(
          weather.city ? weather.city.name : t("home.weatherChooseCity"),
          weather.city ? cityLabel(weather.city) : t("home.weatherChooseCity"),
        )}
        <p class="text-footnote">
          {#if weather.loading}
            {t("home.weatherLoading")}
          {:else if weather.error}
            <span class="text-warning">{t("home.weatherFailed")}</span>
          {:else}
            {t("home.weatherAutoHint")}
          {/if}
        </p>
        {#if weather.error && !weather.loading}
          <button
            type="button"
            class="mynx-btn mynx-btn-ghost h-6 min-h-6 px-2 text-footnote"
            onclick={() => void refreshWeather()}
          >
            {t("home.weatherRetry")}
          </button>
        {/if}
      </div>
    {/if}

    <button
      type="button"
      class="mynx-btn mynx-btn-ghost h-6 w-6 min-h-6 shrink-0 justify-center rounded-full p-0 text-text-secondary"
      aria-label={t("home.weatherRefresh")}
      title={t("home.weatherRefresh")}
      disabled={weather.loading}
      onclick={() => void refreshWeather()}
    >
      <IconRefresh size={13} stroke={1.7} class={weather.loading ? "animate-spin" : ""} aria-hidden="true" />
    </button>
  {/if}
</section>
