<script lang="ts">
  import IconChartDots from "@tabler/icons-svelte/icons/chart-dots";
  import IconPlayerPlay from "@tabler/icons-svelte/icons/player-play";
  import { t } from "../../app/i18n.svelte";
  import type { HeatmapMatrixData } from "../../lib/contracts/generated/rnaseq/HeatmapMatrixData.js";
  import type { PcaPlotData } from "../../lib/contracts/generated/rnaseq/PcaPlotData.js";
  import {
    GROUP_COLORS,
    INTERACTIVE_CHART_COLORS,
    PALETTE_SWATCHES,
    interpolatePaletteColor,
    resolveHeatmapSampleOrder,
  } from "./model.js";
  import {
    inspectGeneExpression,
    rnaseq,
    sendGenesToVolcanoLabels,
  } from "./state.svelte";

  let {
    kind,
    pcaData = null,
    heatmapData = null,
    loading = false,
    loadError = false,
    onRetryLoad,
    onRenderRequest,
  }: {
    kind: "pca" | "selected" | "overall";
    pcaData?: PcaPlotData | null;
    heatmapData?: HeatmapMatrixData | null;
    loading?: boolean;
    loadError?: boolean;
    onRetryLoad?: () => void;
    onRenderRequest?: () => void;
  } = $props();

  const cfg = $derived(rnaseq.config);
  const correlationMethodLabel = $derived(
    heatmapData?.correlationMethod === "spearman" ? "Spearman ρ" : "Pearson r",
  );

  function sampleDisplay(sample: string): string {
    return cfg.sample_labels[sample]?.trim() || sample;
  }

  // ── Interactive PCA state & geometry ─────────────────────────────────────
  let pcXIdx = $state(0);
  let pcYIdx = $state(1);
  let showPcaLabels = $state(true);
  let highlightGroup = $state<string | null>(null);
  let hoveredPca = $state<{
    sample: string;
    display: string;
    group: string;
    x: number;
    y: number;
  } | null>(null);

  $effect(() => {
    const count = pcaData?.pcs.length ?? 0;
    if (count > 0) {
      if (pcXIdx >= count) pcXIdx = 0;
      if (pcYIdx >= count) pcYIdx = Math.min(1, count - 1);
    }
    highlightGroup = null;
    hoveredPca = null;
  });

  const pcaGeometry = $derived.by(() => {
    if (!pcaData || pcaData.points.length === 0 || pcaData.pcs.length === 0) return null;
    const W = 540;
    const H = 380;
    const padL = 56;
    const padR = 20;
    const padT = 22;
    const padB = 44;
    const pw = W - padL - padR;
    const ph = H - padT - padB;

    const ix = Math.min(pcXIdx, pcaData.pcs.length - 1);
    const iy = Math.min(pcYIdx, pcaData.pcs.length - 1);
    const groups = Array.from(new Set(pcaData.points.map((p) => p.group || "All")));
    const palette = PALETTE_SWATCHES[cfg.plots.group_palette] ?? GROUP_COLORS;

    let maxAbsX = 1;
    let maxAbsY = 1;
    for (const p of pcaData.points) {
      const vx = p.coords[ix] ?? 0;
      const vy = p.coords[iy] ?? 0;
      if (Number.isFinite(vx) && Math.abs(vx) > maxAbsX) maxAbsX = Math.abs(vx);
      if (Number.isFinite(vy) && Math.abs(vy) > maxAbsY) maxAbsY = Math.abs(vy);
    }
    const xLim = maxAbsX * 1.18;
    const yLim = maxAbsY * 1.18;
    const mapX = (v: number) => padL + ((v + xLim) / (2 * xLim)) * pw;
    const mapY = (v: number) => padT + ph - ((v + yLim) / (2 * yLim)) * ph;

    const points = pcaData.points.map((p) => {
      const x = p.coords[ix] ?? 0;
      const y = p.coords[iy] ?? 0;
      const gi = Math.max(0, groups.indexOf(p.group || "All"));
      return {
        sample: p.sample,
        display: sampleDisplay(p.sample),
        group: p.group || "All",
        x,
        y,
        cx: mapX(x),
        cy: mapY(y),
        color: palette[gi % palette.length],
      };
    });

    const varX = pcaData.variance[ix] ?? 0;
    const varY = pcaData.variance[iy] ?? 0;
    const xTitle = varX > 0 ? `${pcaData.pcs[ix]} (${varX.toFixed(1)}%)` : pcaData.pcs[ix];
    const yTitle = varY > 0 ? `${pcaData.pcs[iy]} (${varY.toFixed(1)}%)` : pcaData.pcs[iy];

    return {
      W,
      H,
      padL,
      padT,
      pw,
      ph,
      zeroX: mapX(0),
      zeroY: mapY(0),
      groups: groups.map((g, i) => ({ name: g, color: palette[i % palette.length] })),
      points,
      xTitle,
      yTitle,
    };
  });

  // ── Interactive Selected Gene Heatmap state & geometry ───────────────────
  let hoveredCell = $state<{
    gene: string;
    group: string | null;
    sample: string;
    display: string;
    value: number;
  } | null>(null);

  $effect(() => {
    void heatmapData;
    hoveredCell = null;
    hoveredCorr = null;
  });

  const activeHeatmapSpec = $derived(
    kind === "overall"
      ? (cfg.overall_heatmap?.samples ?? null)
      : kind === "selected"
        ? (cfg.selected_heatmaps?.find((j) => j.enabled !== false)?.samples ?? null)
        : null,
  );

  const sampleGroupLookup = $derived.by(() => {
    const map: Record<string, string> = {};
    for (const [group, list] of Object.entries(cfg.groups ?? {})) {
      for (const sample of list ?? []) map[sample] = group;
    }
    return map;
  });

  const heatmapSampleResolution = $derived.by(() => {
    if (!heatmapData || heatmapData.samples.length === 0) {
      return { indices: [] as number[], missingCount: 0 };
    }
    return resolveHeatmapSampleOrder(heatmapData.samples, cfg.groups, activeHeatmapSpec);
  });

  const selectedHeatmapGeo = $derived.by(() => {
    if (!heatmapData || heatmapData.rows.length === 0 || heatmapData.samples.length === 0) {
      return null;
    }
    const colIndices = heatmapSampleResolution.indices;
    if (colIndices.length === 0) return null;
    const nRows = heatmapData.rows.length;
    const nCols = colIndices.length;
    const cellW = Math.max(22, Math.min(48, Math.floor(380 / Math.max(nCols, 1))));
    const cellH = Math.max(14, Math.min(22, Math.floor(420 / Math.max(nRows, 1))));
    const padL = 112;
    const padT = 76;
    const padR = 16;
    const padB = 18;
    const W = padL + nCols * cellW + padR;
    const H = padT + nRows * cellH + padB;

    const zlim = Math.max(0.5, cfg.heatmap.zlim || 2);
    const rowGroups = Array.from(
      new Set(heatmapData.rows.map((r) => r.group).filter((g): g is string => Boolean(g))),
    );
    const clusterPalette = PALETTE_SWATCHES[cfg.heatmap.gene_group_palette] ?? GROUP_COLORS;
    const sampleGroupPalette = PALETTE_SWATCHES[cfg.heatmap.group_palette] ?? GROUP_COLORS;
    const allGroupNames = Object.keys(cfg.groups);
    const sampleGroupColorOf = (g: string | null) => {
      if (!g) return null;
      const idx = allGroupNames.indexOf(g);
      return idx >= 0 ? sampleGroupPalette[idx % sampleGroupPalette.length] : null;
    };

    const orderedRows = heatmapData.rows.map((r) => ({
      gene: r.gene,
      group: r.group,
      values: colIndices.map((ci) => r.values[ci] ?? 0),
    }));

    let minVal = -zlim;
    let maxVal = zlim;
    if (cfg.heatmap.scale === "none") {
      minVal = Infinity;
      maxVal = -Infinity;
      for (const r of orderedRows) {
        for (const v of r.values) {
          if (!Number.isFinite(v)) continue;
          if (v < minVal) minVal = v;
          if (v > maxVal) maxVal = v;
        }
      }
      if (!Number.isFinite(minVal) || !Number.isFinite(maxVal) || minVal === maxVal) {
        minVal = 0;
        maxVal = 1;
      }
    }

    const colorOf = (v: number) => {
      const tVal = (v - minVal) / Math.max(maxVal - minVal, 1e-6);
      return interpolatePaletteColor(cfg.heatmap.palette, tVal, cfg.heatmap.reverse_palette);
    };

    const groupColorOf = (g: string | null) => {
      if (!g) return null;
      const idx = rowGroups.indexOf(g);
      return idx >= 0 ? clusterPalette[idx % clusterPalette.length] : null;
    };

    return {
      W,
      H,
      padL,
      padT,
      cellW,
      cellH,
      samples: colIndices.map((ci) => {
        const raw = heatmapData.samples[ci];
        const grp = sampleGroupLookup[raw] ?? null;
        return {
          raw,
          display: sampleDisplay(raw),
          group: grp,
          groupColor: sampleGroupColorOf(grp),
        };
      }),
      rows: orderedRows,
      colorOf,
      groupColorOf,
      minVal,
      maxVal,
    };
  });

  // ── Interactive Sample Correlation Heatmap (Overall tab) ─────────────────
  let hoveredCorr = $state<{
    rowSample: string;
    colSample: string;
    r: number;
  } | null>(null);

  const corrHeatmapGeo = $derived.by(() => {
    if (!heatmapData || heatmapData.samples.length === 0 || !heatmapData.correlation?.length) {
      return null;
    }
    const colIndices = heatmapSampleResolution.indices;
    const n = colIndices.length;
    if (n === 0) return null;
    const cell = Math.max(26, Math.min(54, Math.floor(360 / Math.max(n, 1))));
    const padL = 96;
    const padT = 82;
    const padR = 16;
    const padB = 16;
    const W = padL + n * cell + padR;
    const H = padT + n * cell + padB;

    const matrix: number[][] = colIndices.map((ri) =>
      colIndices.map((ci) => heatmapData.correlation?.[ri]?.[ci] ?? Number.NaN),
    );

    let minR = 1;
    for (let i = 0; i < n; i += 1) {
      const corrRow = matrix[i];
      if (!corrRow) continue;
      for (let j = 0; j < n; j += 1) {
        const val = corrRow[j];
        if (i !== j && Number.isFinite(val) && val < minR) {
          minR = val;
        }
      }
    }
    if (minR >= 0.999) minR = 0.8;

    const colorOf = (r: number) => {
      const tVal = (r - minR) / Math.max(1 - minR, 1e-6);
      return interpolatePaletteColor(cfg.overall_heatmap.correlation_palette || "YlOrRd", tVal, false);
    };

    return {
      W,
      H,
      padL,
      padT,
      cell,
      minR,
      samples: colIndices.map((ci) => {
        const raw = heatmapData.samples[ci];
        return { raw, display: sampleDisplay(raw) };
      }),
      matrix,
      colorOf,
    };
  });

  // Mini expression series for a gene clicked in interactive selected heatmap
  const exprChart = $derived.by(() => {
    const ser = rnaseq.geneExpr?.series?.[0];
    if (!ser || ser.samples.length === 0) return null;
    const groups = Array.from(new Set(ser.samples.map((s) => s.group || "All")));
    const maxVal = Math.max(1, ...ser.samples.map((s) => s.log2Cpm));
    return { gene: ser.gene, groups, samples: ser.samples, maxVal };
  });
</script>

{#if loading}
  <div class="flex min-h-[300px] items-center justify-center text-callout text-text-secondary">
    {t("common.loading")}
  </div>
{:else if loadError}
  <div class="flex min-h-[300px] flex-col items-center justify-center gap-2 text-center">
    <p class="text-callout text-danger">{t("rnaseq.interactiveDataLoadFailed")}</p>
    {#if onRetryLoad}
      <button type="button" class="mynx-btn mynx-btn-primary" onclick={onRetryLoad}>
        {t("common.retry")}
      </button>
    {/if}
    {#if onRenderRequest}
      <button type="button" class="mynx-btn" onclick={onRenderRequest}>
        <IconPlayerPlay size={13} stroke={1.75} aria-hidden="true" />
        {t("rnaseq.renderThisFigure")}
      </button>
    {/if}
  </div>
{:else if kind === "pca"}
  {#if pcaGeometry && pcaData}
    <div class="flex w-full flex-col gap-2">
      <div class="flex flex-wrap items-center gap-2 text-footnote">
        {#if pcaData.pcs.length >= 2}
          <label class="inline-flex items-center gap-1">
            <span class="text-text-secondary">X:</span>
            <select
              class="mynx-input h-6 text-footnote"
              value={String(pcXIdx)}
              onchange={(e) => (pcXIdx = Number(e.currentTarget.value) || 0)}
            >
              {#each pcaData.pcs as pc, idx (pc)}
                <option value={String(idx)}>{pc}</option>
              {/each}
            </select>
          </label>
          <label class="inline-flex items-center gap-1">
            <span class="text-text-secondary">Y:</span>
            <select
              class="mynx-input h-6 text-footnote"
              value={String(pcYIdx)}
              onchange={(e) => (pcYIdx = Number(e.currentTarget.value) || 0)}
            >
              {#each pcaData.pcs as pc, idx (pc)}
                <option value={String(idx)}>{pc}</option>
              {/each}
            </select>
          </label>
        {/if}
        <button
          type="button"
          class="mynx-chip text-caption2 {showPcaLabels ? 'border-accent bg-accent/10 text-accent' : ''}"
          onclick={() => (showPcaLabels = !showPcaLabels)}
        >
          {t("rnaseq.labelSamples")}
        </button>
        <div class="ml-auto flex flex-wrap items-center gap-1">
          {#each pcaGeometry.groups as grp (grp.name)}
            <button
              type="button"
              class="mynx-chip inline-flex items-center gap-1 text-caption2 {highlightGroup === grp.name
                ? 'border-accent bg-accent/10 text-accent'
                : ''}"
              onclick={() => (highlightGroup = highlightGroup === grp.name ? null : grp.name)}
            >
              <span class="h-2 w-2 rounded-full" style={`background-color: ${grp.color}`}></span>
              <span>{grp.name}</span>
            </button>
          {/each}
        </div>
      </div>

      <div class="overflow-hidden rounded-lg border border-separator bg-surface">
        <svg
          viewBox={`0 0 ${pcaGeometry.W} ${pcaGeometry.H}`}
          class="h-auto w-full select-none"
          role="img"
          aria-label={t("rnaseq.figPca")}
        >
          <rect width={pcaGeometry.W} height={pcaGeometry.H} fill={INTERACTIVE_CHART_COLORS.paper} />
          <rect
            x={pcaGeometry.padL}
            y={pcaGeometry.padT}
            width={pcaGeometry.pw}
            height={pcaGeometry.ph}
            fill="none"
            stroke={INTERACTIVE_CHART_COLORS.grid}
            stroke-width="1"
          />
          <line
            x1={pcaGeometry.zeroX}
            y1={pcaGeometry.padT}
            x2={pcaGeometry.zeroX}
            y2={pcaGeometry.padT + pcaGeometry.ph}
            stroke={INTERACTIVE_CHART_COLORS.axis}
            stroke-dasharray="4 3"
            stroke-width="0.8"
          />
          <line
            x1={pcaGeometry.padL}
            y1={pcaGeometry.zeroY}
            x2={pcaGeometry.padL + pcaGeometry.pw}
            y2={pcaGeometry.zeroY}
            stroke={INTERACTIVE_CHART_COLORS.axis}
            stroke-dasharray="4 3"
            stroke-width="0.8"
          />

          {#each pcaGeometry.points as pt (pt.sample)}
            {@const dimmed = highlightGroup !== null && highlightGroup !== pt.group}
            {@const hovered = hoveredPca?.sample === pt.sample}
            <circle
              cx={pt.cx}
              cy={pt.cy}
              r={hovered ? 6.5 : 5}
              fill={pt.color}
              fill-opacity={dimmed ? 0.2 : 0.9}
              stroke={hovered ? INTERACTIVE_CHART_COLORS.ink : INTERACTIVE_CHART_COLORS.paper}
              stroke-width={hovered ? 1.6 : 1}
              class="cursor-pointer"
              role="button"
              tabindex="0"
              onmouseenter={() => (hoveredPca = pt)}
              onmouseleave={() => (hoveredPca = null)}
              onclick={() => (highlightGroup = highlightGroup === pt.group ? null : pt.group)}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  highlightGroup = highlightGroup === pt.group ? null : pt.group;
                }
              }}
            />
            {#if showPcaLabels && !dimmed}
              <text
                x={pt.cx + 7}
                y={pt.cy - 5}
                font-size="10"
                font-weight={hovered ? "700" : "500"}
                fill={INTERACTIVE_CHART_COLORS.ink}
              >
                {pt.display}
              </text>
            {/if}
          {/each}

          <text
            x={pcaGeometry.padL + pcaGeometry.pw / 2}
            y={pcaGeometry.H - 12}
            text-anchor="middle"
            font-size="11"
            fill={INTERACTIVE_CHART_COLORS.axis}
          >
            {pcaGeometry.xTitle}
          </text>
          <text
            x="16"
            y={pcaGeometry.padT + pcaGeometry.ph / 2}
            text-anchor="middle"
            font-size="11"
            fill={INTERACTIVE_CHART_COLORS.axis}
            transform={`rotate(-90, 16, ${pcaGeometry.padT + pcaGeometry.ph / 2})`}
          >
            {pcaGeometry.yTitle}
          </text>
        </svg>
      </div>

      <div class="flex min-h-6 flex-wrap items-center gap-2 text-footnote text-text-secondary">
        {#if hoveredPca}
          <span class="font-semibold text-text">{hoveredPca.display}</span>
          {#if hoveredPca.display !== hoveredPca.sample}
            <span class="mynx-mono text-caption2">({hoveredPca.sample})</span>
          {/if}
          <span class="mynx-badge mynx-badge-queued">{hoveredPca.group}</span>
          <span class="mynx-num">{pcaData.pcs[pcXIdx]}: {hoveredPca.x.toFixed(2)}</span>
          <span class="mynx-num">{pcaData.pcs[pcYIdx]}: {hoveredPca.y.toFixed(2)}</span>
        {:else}
          <span>{t("rnaseq.interactivePcaHoverHint")}</span>
        {/if}
      </div>
    </div>
  {:else}
    <div class="flex max-w-md flex-col items-center gap-2 text-center">
      <IconChartDots size={26} stroke={1.4} class="text-text-secondary" aria-hidden="true" />
      <p class="text-callout text-text-secondary">{t("rnaseq.interactiveNeedRenderHint")}</p>
      {#if onRenderRequest}
        <button type="button" class="mynx-btn mynx-btn-primary" onclick={onRenderRequest}>
          <IconPlayerPlay size={13} stroke={1.75} aria-hidden="true" />
          {t("rnaseq.renderThisFigure")}
        </button>
      {/if}
    </div>
  {/if}
{:else if kind === "selected"}
  {#if selectedHeatmapGeo && heatmapData}
    <div class="flex w-full flex-col gap-2">
      <div class="max-h-[430px] overflow-auto rounded-lg border border-separator bg-surface p-2">
        <svg
          width={selectedHeatmapGeo.W}
          height={selectedHeatmapGeo.H}
          class="mx-auto block select-none"
          role="img"
          aria-label={t("rnaseq.figSelected")}
        >
          <rect
            width={selectedHeatmapGeo.W}
            height={selectedHeatmapGeo.H}
            fill={INTERACTIVE_CHART_COLORS.paper}
          />
          {#each selectedHeatmapGeo.samples as sp, ci (sp.raw)}
            <text
              x={selectedHeatmapGeo.padL + ci * selectedHeatmapGeo.cellW + selectedHeatmapGeo.cellW / 2}
              y={selectedHeatmapGeo.padT - 14}
              font-size="10"
              text-anchor="start"
              fill={INTERACTIVE_CHART_COLORS.ink}
              transform={`rotate(-35, ${selectedHeatmapGeo.padL + ci * selectedHeatmapGeo.cellW + selectedHeatmapGeo.cellW / 2}, ${selectedHeatmapGeo.padT - 14})`}
            >
              {sp.display}
            </text>
            {#if sp.groupColor}
              <rect
                x={selectedHeatmapGeo.padL + ci * selectedHeatmapGeo.cellW}
                y={selectedHeatmapGeo.padT - 8}
                width={selectedHeatmapGeo.cellW - 0.5}
                height="6"
                fill={sp.groupColor}
              >
                <title>{sp.group}</title>
              </rect>
            {/if}
          {/each}

          {#each selectedHeatmapGeo.rows as row, ri (row.gene + ri)}
            {@const y = selectedHeatmapGeo.padT + ri * selectedHeatmapGeo.cellH}
            {@const gCol = selectedHeatmapGeo.groupColorOf(row.group)}
            {#if gCol}
              <rect
                x={selectedHeatmapGeo.padL - 8}
                y={y + 0.5}
                width="5"
                height={selectedHeatmapGeo.cellH - 1}
                fill={gCol}
              />
            {/if}
            <text
              x={selectedHeatmapGeo.padL - 12}
              y={y + selectedHeatmapGeo.cellH * 0.72}
              font-size="10"
              font-style={cfg.heatmap.row_names_italic ? "italic" : "normal"}
              font-weight={rnaseq.inspectedGene === row.gene ? "700" : "400"}
              text-anchor="end"
              fill={INTERACTIVE_CHART_COLORS.ink}
              class="cursor-pointer"
              role="button"
              tabindex="0"
              onclick={() => void inspectGeneExpression(row.gene)}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ") void inspectGeneExpression(row.gene);
              }}
            >
              {row.gene}
            </text>
            {#each row.values.slice(0, selectedHeatmapGeo.samples.length) as val, ci (ci)}
              {@const sp = selectedHeatmapGeo.samples[ci]}
              {@const isHov = Boolean(sp) && hoveredCell?.gene === row.gene && hoveredCell?.sample === sp.raw}
              <rect
                x={selectedHeatmapGeo.padL + ci * selectedHeatmapGeo.cellW}
                y={y}
                width={selectedHeatmapGeo.cellW - 0.5}
                height={selectedHeatmapGeo.cellH - 0.5}
                fill={selectedHeatmapGeo.colorOf(val)}
                stroke={isHov ? INTERACTIVE_CHART_COLORS.ink : "none"}
                stroke-width={isHov ? 1.2 : 0}
                class="cursor-pointer"
                role="button"
                tabindex="0"
                onmouseenter={() =>
                  (hoveredCell = {
                    gene: row.gene,
                    group: row.group,
                    sample: sp.raw,
                    display: sp.display,
                    value: val,
                  })}
                onmouseleave={() => (hoveredCell = null)}
                onclick={() => void inspectGeneExpression(row.gene)}
                onkeydown={(e) => {
                  if (e.key === "Enter" || e.key === " ") void inspectGeneExpression(row.gene);
                }}
              />
            {/each}
          {/each}
        </svg>
      </div>

      {#if heatmapSampleResolution.missingCount > 0}
        <div class="flex flex-wrap items-center justify-between gap-2 rounded-md border border-warning/30 bg-warning/10 px-2.5 py-1.5 text-caption2 text-text">
          <span>{t("rnaseq.interactiveSamplesOutdated", { count: heatmapSampleResolution.missingCount })}</span>
          {#if onRenderRequest}
            <button type="button" class="mynx-btn h-6 px-2 text-caption2" onclick={onRenderRequest}>
              <IconPlayerPlay size={11} stroke={1.8} aria-hidden="true" />
              {t("rnaseq.renderNow")}
            </button>
          {/if}
        </div>
      {/if}

      <div class="flex min-h-6 flex-wrap items-center gap-2 text-footnote text-text-secondary">
        {#if hoveredCell}
          <span class="font-semibold italic text-text">{hoveredCell.gene}</span>
          {#if hoveredCell.group}
            <span class="mynx-badge mynx-badge-queued">{hoveredCell.group}</span>
          {/if}
          <span>{hoveredCell.display}</span>
          <span class="mynx-num font-medium text-text">
            {cfg.heatmap.scale === "row" ? "Z-score" : cfg.heatmap.transform}: {hoveredCell.value.toFixed(2)}
          </span>
        {:else}
          <span>{t("rnaseq.interactiveHeatmapHoverHint")}</span>
        {/if}
        {#if heatmapData.totalRows > heatmapData.rows.length}
          <span class="ml-auto text-caption2 text-text-tertiary">
            {t("rnaseq.interactiveHeatmapTruncated", {
              shown: heatmapData.rows.length,
              total: heatmapData.totalRows,
            })}
          </span>
        {/if}
      </div>

      {#if rnaseq.inspectedGene && exprChart}
        <div class="rounded-lg border border-separator bg-surface-2/40 p-2.5">
          <div class="mb-1.5 flex flex-wrap items-center gap-2">
            <span class="text-callout font-semibold italic">{exprChart.gene}</span>
            <span class="text-caption2 text-text-secondary">log2(CPM + 1)</span>
            <button
              type="button"
              class="mynx-btn ml-auto h-6 px-2 text-caption2"
              onclick={() => sendGenesToVolcanoLabels([exprChart.gene])}
            >
              {t("rnaseq.sendToVolcano")}
            </button>
          </div>
          <div class="flex flex-col gap-1">
            {#each exprChart.groups as grp, gIdx (grp)}
              {@const gSamples = exprChart.samples.filter((s) => (s.group || "All") === grp)}
              <div class="flex items-center gap-2 text-caption2">
                <span class="mynx-truncate w-20 shrink-0 font-medium" title={grp}>{grp}</span>
                <div class="relative h-4 flex-1 rounded bg-surface-2">
                  {#each gSamples as sp (sp.sample)}
                    {@const pct = Math.min(96, Math.max(2, (sp.log2Cpm / exprChart.maxVal) * 94))}
                    <span
                      class="absolute top-1/2 h-2 w-2 -translate-x-1/2 -translate-y-1/2 rounded-full"
                      style={`left: ${pct}%; background-color: ${GROUP_COLORS[gIdx % GROUP_COLORS.length]}`}
                      title={`${sp.sample}: log2(CPM+1)=${sp.log2Cpm.toFixed(2)}`}
                    ></span>
                  {/each}
                </div>
                <span class="mynx-num w-10 shrink-0 text-right text-text-secondary">
                  {(gSamples.reduce((a, b) => a + b.log2Cpm, 0) / Math.max(1, gSamples.length)).toFixed(2)}
                </span>
              </div>
            {/each}
          </div>
        </div>
      {/if}
    </div>
  {:else}
    <div class="flex max-w-md flex-col items-center gap-2 text-center">
      <IconChartDots size={26} stroke={1.4} class="text-text-secondary" aria-hidden="true" />
      <p class="text-callout text-text-secondary">{t("rnaseq.interactiveNeedRenderHint")}</p>
      {#if onRenderRequest}
        <button type="button" class="mynx-btn mynx-btn-primary" onclick={onRenderRequest}>
          <IconPlayerPlay size={13} stroke={1.75} aria-hidden="true" />
          {t("rnaseq.renderThisFigure")}
        </button>
      {/if}
    </div>
  {/if}
{:else}
  <!-- Overall tab: interactive Sample Pearson Correlation Heatmap -->
  {#if corrHeatmapGeo && heatmapData}
    <div class="flex w-full flex-col gap-2">
      <div class="flex items-center justify-between text-footnote text-text-secondary">
        <span class="font-medium text-text">{t("rnaseq.interactiveCorrTitle")}</span>
        <span class="text-caption2">{t("rnaseq.interactiveOverallRasterTip")}</span>
      </div>
      <div class="max-h-[430px] overflow-auto rounded-lg border border-separator bg-surface p-2">
        <svg
          width={corrHeatmapGeo.W}
          height={corrHeatmapGeo.H}
          class="mx-auto block select-none"
          role="img"
          aria-label={t("rnaseq.sampleCorrelation")}
        >
          <rect
            width={corrHeatmapGeo.W}
            height={corrHeatmapGeo.H}
            fill={INTERACTIVE_CHART_COLORS.paper}
          />
          {#each corrHeatmapGeo.samples as sp, ci (sp.raw)}
            <text
              x={corrHeatmapGeo.padL + ci * corrHeatmapGeo.cell + corrHeatmapGeo.cell / 2}
              y={corrHeatmapGeo.padT - 8}
              font-size="10"
              text-anchor="start"
              fill={INTERACTIVE_CHART_COLORS.ink}
              transform={`rotate(-35, ${corrHeatmapGeo.padL + ci * corrHeatmapGeo.cell + corrHeatmapGeo.cell / 2}, ${corrHeatmapGeo.padT - 8})`}
            >
              {sp.display}
            </text>
          {/each}
          {#each corrHeatmapGeo.samples as rowSp, ri (rowSp.raw)}
            {@const y = corrHeatmapGeo.padT + ri * corrHeatmapGeo.cell}
            <text
              x={corrHeatmapGeo.padL - 8}
              y={y + corrHeatmapGeo.cell * 0.62}
              font-size="10"
              text-anchor="end"
              fill={INTERACTIVE_CHART_COLORS.ink}
            >
              {rowSp.display}
            </text>
            {#each corrHeatmapGeo.samples as colSp, ci (colSp.raw)}
              {@const rawR = corrHeatmapGeo.matrix[ri]?.[ci]}
              {@const hasR = typeof rawR === "number" && Number.isFinite(rawR)}
              {@const rVal = hasR ? rawR : 0}
              {@const isHov =
                hoveredCorr?.rowSample === rowSp.display && hoveredCorr?.colSample === colSp.display}
              <rect
                x={corrHeatmapGeo.padL + ci * corrHeatmapGeo.cell}
                y={y}
                width={corrHeatmapGeo.cell - 1}
                height={corrHeatmapGeo.cell - 1}
                fill={corrHeatmapGeo.colorOf(rVal)}
                stroke={isHov ? INTERACTIVE_CHART_COLORS.ink : INTERACTIVE_CHART_COLORS.paper}
                stroke-width={isHov ? 1.5 : 0.6}
                class="cursor-pointer"
                role="presentation"
                onmouseenter={() =>
                  (hoveredCorr = { rowSample: rowSp.display, colSample: colSp.display, r: rVal })}
                onmouseleave={() => (hoveredCorr = null)}
              />
              {#if corrHeatmapGeo.cell >= 30}
                <text
                  x={corrHeatmapGeo.padL + ci * corrHeatmapGeo.cell + corrHeatmapGeo.cell / 2}
                  y={y + corrHeatmapGeo.cell * 0.62}
                  font-size="9"
                  text-anchor="middle"
                  fill={INTERACTIVE_CHART_COLORS.ink}
                  pointer-events="none"
                >
                  {hasR ? rVal.toFixed(2) : "—"}
                </text>
              {/if}
            {/each}
          {/each}
        </svg>
      </div>
      {#if heatmapSampleResolution.missingCount > 0}
        <div class="flex flex-wrap items-center justify-between gap-2 rounded-md border border-warning/30 bg-warning/10 px-2.5 py-1.5 text-caption2 text-text">
          <span>{t("rnaseq.interactiveSamplesOutdated", { count: heatmapSampleResolution.missingCount })}</span>
          {#if onRenderRequest}
            <button type="button" class="mynx-btn h-6 px-2 text-caption2" onclick={onRenderRequest}>
              <IconPlayerPlay size={11} stroke={1.8} aria-hidden="true" />
              {t("rnaseq.renderNow")}
            </button>
          {/if}
        </div>
      {/if}

      <div class="flex min-h-6 flex-wrap items-center gap-2 text-footnote text-text-secondary">
        {#if hoveredCorr}
          <span class="font-semibold text-text">
            {hoveredCorr.rowSample} × {hoveredCorr.colSample}
          </span>
          <span class="mynx-num font-medium text-accent">
            {correlationMethodLabel} = {hoveredCorr.r.toFixed(4)}
          </span>
        {:else}
          <span>{t("rnaseq.interactiveCorrHoverHint")}</span>
        {/if}
      </div>
    </div>
  {:else}
    <div class="flex max-w-md flex-col items-center gap-2 text-center">
      <IconChartDots size={26} stroke={1.4} class="text-text-secondary" aria-hidden="true" />
      <p class="text-callout text-text-secondary">
        {heatmapData && !heatmapData.correlation
          ? t("rnaseq.interactiveCorrelationUnavailable")
          : t("rnaseq.interactiveNeedRenderHint")}
      </p>
      {#if onRenderRequest}
        <button type="button" class="mynx-btn mynx-btn-primary" onclick={onRenderRequest}>
          <IconPlayerPlay size={13} stroke={1.75} aria-hidden="true" />
          {t("rnaseq.renderThisFigure")}
        </button>
      {/if}
    </div>
  {/if}
{/if}
