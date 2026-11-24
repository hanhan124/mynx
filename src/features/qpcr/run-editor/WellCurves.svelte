<script lang="ts">
  import { t } from "../../../app/i18n.svelte";
  import type { WellData } from "../../../lib/contracts/generated/qpcr_run/WellData.js";
  import type { WellAssignment } from "../../../lib/contracts/generated/qpcr_run/WellAssignment.js";
  import { targetFor, wellLabel } from "./state.svelte.js";

  let { well, assignment }: { well: WellData; assignment?: WellAssignment } = $props();
  let selectedChannel = $state("");
  const channels = $derived([...new Set([...Object.keys(well.cqChannels), ...Object.keys(well.traces ?? {})])]);
  const channel = $derived(channels.includes(selectedChannel) ? selectedChannel : (channels[0] ?? ""));
  const trace = $derived(well.traces && Object.hasOwn(well.traces, channel) ? well.traces[channel] : undefined);
  const target = $derived(assignment ? targetFor(assignment, channel) : "");
  const amp = $derived(trace?.amplification ?? well.amplification);
  const melt = $derived(trace?.meltCurve ?? well.meltCurve);
  const peaks = $derived(trace?.meltPeaks ?? well.meltPeaks);
  const vendorTm = $derived(trace?.reportedTm ?? []);
  const derivative = $derived(trace?.meltDerivative.length ? trace.meltDerivative
    : melt.flatMap((point) => point.derivative === null ? [] : [{ tempC: point.tempC, derivative: point.derivative }]));
  const tm = $derived(peaks.find((peak) => peak.isPrimary)?.tempC ?? vendorTm[0]);

  function points(values: Array<{ x: number; y: number }>): string {
    let lowX = Infinity, highX = -Infinity, lowY = Infinity, highY = -Infinity;
    for (const { x, y } of values) {
      lowX = Math.min(lowX, x); highX = Math.max(highX, x);
      lowY = Math.min(lowY, y); highY = Math.max(highY, y);
    }
    return values.map(({ x, y }) => `${3 + 94 * (x - lowX) / (highX - lowX || 1)},${97 - 94 * (y - lowY) / (highY - lowY || 1)}`).join(" ");
  }
</script>

{#snippet graph(label: string, series: Array<{ x: number; y: number }>)}
  <div class="min-w-0">
    <span class="text-footnote text-text-secondary">{label}</span>
    {#if series.length}
      <svg viewBox="0 0 100 100" preserveAspectRatio="none" class="h-20 w-full rounded border border-border bg-surface" role="img" aria-label={label}>
        <polyline points={points(series)} fill="none" stroke="currentColor" class="text-accent" stroke-width="2" vector-effect="non-scaling-stroke" />
      </svg>
    {:else}
      <p class="text-footnote text-text-secondary">{t("qpcr.noCurve")}</p>
    {/if}
  </div>
{/snippet}

<aside class="grid gap-3 rounded-md border border-border bg-surface-2 p-3" aria-label={t("qpcr.selectedWell")}>
  <div class="flex flex-wrap items-center gap-2">
    <strong class="text-callout">{wellLabel(well.position)}</strong>
    {#if assignment?.sampleName}<span class="mynx-truncate text-footnote" title={assignment.sampleName}>{assignment.sampleName}</span>{/if}
    {#if assignment?.biologicalGroup}<span class="mynx-truncate text-footnote text-text-secondary" title={assignment.biologicalGroup}>{assignment.biologicalGroup}</span>{/if}
    {#if channels.length}
      <label class="flex items-center gap-2 text-footnote">
        {t("qpcr.runChannel")}
        <select class="mynx-input" value={channel} onchange={(event) => (selectedChannel = event.currentTarget.value)}>
          {#each channels as item (item)}<option value={item}>{item} · Cq {well.cqChannels[item] ?? t("qpcr.undetermined")}</option>{/each}
        </select>
      </label>
    {/if}
    {#if target}
      <span class="mynx-truncate text-footnote" title={target}>{target}</span>
    {/if}
    {#if tm !== undefined}<span class="text-footnote">Tm {tm.toFixed(2)} °C</span>{/if}
  </div>
  {#if trace?.vendorExclusion}
    <p class="text-footnote text-text-secondary">{t("qpcr.qcVendorFlag")} · {trace.vendorExclusion}</p>
  {/if}
  <div class="grid gap-2 md:grid-cols-3">
    {@render graph(t("qpcr.amplification"), amp.map((point) => ({ x: point.cycle, y: point.rfu })))}
    {@render graph(t("qpcr.melt"), melt.map((point) => ({ x: point.tempC, y: point.rfu })))}
    {@render graph(t("qpcr.meltDerivative"), derivative.map((point) => ({ x: point.tempC, y: point.derivative })))}
  </div>
</aside>
