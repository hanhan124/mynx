<script lang="ts">
  import IconDownload from "@tabler/icons-svelte/icons/download";
  import IconFileExport from "@tabler/icons-svelte/icons/file-export";
  import IconPlayerStop from "@tabler/icons-svelte/icons/player-stop";
  import { SvelteMap } from "svelte/reactivity";
  import { t } from "../../app/i18n.svelte";
  import { pushToast } from "../../app/state.svelte";
  import type { EnrichrPlotKind } from "../../lib/contracts/generated/rnaseq/EnrichrPlotKind.js";
  import {
    CLUSTER_ACCENTS,
    ENRICHR_METRICS,
    ENRICHR_PALETTES,
    buildCompareClusterMatrix,
    downloadSvgElement,
    downloadSvgElementAsPng,
    extractTermMetric,
    samplePaletteColor,
    shortenLibraryName,
  } from "./enrichr-model.js";
  import {
    cancelEnrichmentAnalysis,
    enrichrState,
    exportPublicationPlotViaR,
    lookupGenemap,
  } from "./enrichr-state.svelte";

  /**
   * Instant interactive SVG preview for all 5 enrichment figure modes
   * (CompareDotplot, Barplot, Dotplot, Heatmap, Bipartite Network), plus
   * client-side SVG / high-DPI PNG download and publication R PDF/SVG export.
   */

  const PAPER_BG = "#ffffff";
  const INK_PRIMARY = "#0f172a";
  const INK_MUTED = "#475569";
  const GRID_LINE = "#e2e8f0";
  const NODE_GENE_FILL = "#f1f5f9";
  const SVG_FONT = "Arial, Helvetica, sans-serif";

  const PLOT_KINDS: Array<{ id: EnrichrPlotKind; labelKey: string }> = [
    { id: "compare_dotplot", labelKey: "rnaseq.enrichrPlotCompareDot" },
    { id: "heatmap", labelKey: "rnaseq.enrichrPlotHeatmap" },
    { id: "barplot", labelKey: "rnaseq.enrichrPlotBarplot" },
    { id: "dotplot", labelKey: "rnaseq.enrichrPlotDotplot" },
    { id: "network", labelKey: "rnaseq.enrichrPlotNetwork" },
  ];

  let svgRef = $state<SVGSVGElement | null>(null);
  let hoveredCell = $state<{
    cluster: string;
    library: string;
    term: string;
    padj: number;
    pval: number;
    combined: number;
    odds: number;
    overlapCount: number;
    geneRatio: number;
    genes: string[];
  } | null>(null);

  const result = $derived(enrichrState.result);

  $effect(() => {
    void result;
    hoveredCell = null;
  });
  const libraries = $derived(result?.libraries ?? []);

  const matrix = $derived(
    buildCompareClusterMatrix(result, {
      libraryFilter: enrichrState.plotLibraryFilter,
      padjCutoff: enrichrState.plotPadjCutoff,
      topN: enrichrState.plotTopN,
      metric: enrichrState.plotMetric,
      maxTotalRows: 36,
    }),
  );

  // Flattened top-N per cluster for faceted Barplot / Dotplot / Network
  const perClusterPanels = $derived.by(() => {
    if (!result) return [];
    const libFilter = enrichrState.plotLibraryFilter.trim();
    const multiLib = result.libraries.length > 1 && !libFilter;
    const panels: Array<{
      clusterName: string;
      items: Array<{
        term: string;
        displayTerm: string;
        library: string;
        metricVal: number;
        negLog10Padj: number;
        padj: number;
        pval: number;
        combined: number;
        odds: number;
        overlapCount: number;
        geneRatio: number;
        genes: string[];
      }>;
    }> = [];

    for (const cl of result.clusters) {
      const pool = cl.terms.filter(
        (tm) =>
          (!libFilter || tm.library === libFilter) &&
          (matrix.usedFallbackCutoff || tm.adjustedPValue <= enrichrState.plotPadjCutoff),
      );
      pool.sort((a, b) => a.adjustedPValue - b.adjustedPValue);
      const picked = pool.slice(0, enrichrState.plotTopN);
      panels.push({
        clusterName: cl.clusterName,
        items: picked.map((tm) => ({
          term: tm.termName,
          displayTerm: multiLib
            ? `[${shortenLibraryName(tm.library)}] ${tm.termName}`
            : tm.termName,
          library: tm.library,
          metricVal: extractTermMetric(tm, enrichrState.plotMetric),
          negLog10Padj: -Math.log10(Math.max(tm.adjustedPValue, 1e-300)),
          padj: tm.adjustedPValue,
          pval: tm.pValue,
          combined: tm.combinedScore,
          odds: tm.oddsRatio,
          overlapCount: tm.overlapCount,
          geneRatio: tm.geneRatio,
          genes: tm.overlapGenes,
        })),
      });
    }
    return panels.filter((p) => p.items.length > 0);
  });

  // Bipartite network layout data (Terms <-> Genes, strictly disjoint rings)
  const networkData = $derived.by(() => {
    const W = 940;
    const H = 680;
    const cx = W / 2 - 45;
    const cy = H / 2 + 12;
    const termR = 96;
    const geneR = 216;

    const termMap = new SvelteMap<
      string,
      {
        term: string;
        displayTerm: string;
        cluster: string;
        clusterIdx: number;
        padj: number;
        genes: string[];
      }
    >();

    perClusterPanels.forEach((panel, cIdx) => {
      for (const item of panel.items.slice(0, 4)) {
        const existing = termMap.get(item.term);
        if (!existing || item.padj < existing.padj) {
          termMap.set(item.term, {
            term: item.term,
            displayTerm: item.displayTerm,
            cluster: panel.clusterName,
            clusterIdx: cIdx,
            padj: item.padj,
            genes: item.genes,
          });
        }
      }
    });

    const termEntries = Array.from(termMap.values()).slice(0, 10);
    const geneDegree = new SvelteMap<string, number>();
    for (const te of termEntries) {
      for (const g of te.genes) {
        geneDegree.set(g, (geneDegree.get(g) ?? 0) + 1);
      }
    }
    const topGenes = Array.from(geneDegree.entries())
      .sort((a, b) => b[1] - a[1])
      .slice(0, Math.min(32, enrichrState.maxGenesNetwork))
      .map(([g]) => g);
    const topGeneSet = new Set(topGenes);

    const tNodes = termEntries.map((te, i) => {
      const ang = (2 * Math.PI * i) / Math.max(termEntries.length, 1) - Math.PI / 2;
      return {
        ...te,
        x: cx + termR * Math.cos(ang),
        y: cy + termR * Math.sin(ang),
        labelDy: Math.sin(ang) >= 0 ? 15 : -11,
        degree: te.genes.filter((g) => topGeneSet.has(g)).length,
        color: CLUSTER_ACCENTS[te.clusterIdx % CLUSTER_ACCENTS.length],
      };
    });

    const gNodes = topGenes.map((g, i) => {
      const ang =
        (2 * Math.PI * i) / Math.max(topGenes.length, 1) -
        Math.PI / 2 +
        Math.PI / Math.max(topGenes.length, 1);
      const degRaw = ((ang * 180) / Math.PI + 360) % 360;
      const flip = degRaw > 90 && degRaw < 270;
      const x = cx + geneR * Math.cos(ang);
      const y = cy + geneR * Math.sin(ang);
      return {
        gene: g,
        x,
        y,
        lx: cx + (geneR + 12) * Math.cos(ang),
        ly: cy + (geneR + 12) * Math.sin(ang),
        rot: flip ? degRaw - 180 : degRaw,
        anchor: flip ? "end" : "start",
        degree: geneDegree.get(g) ?? 1,
      };
    });

    const gPos = new Map(gNodes.map((n) => [n.gene, n]));
    const edges: Array<{
      x1: number;
      y1: number;
      x2: number;
      y2: number;
      color: string;
    }> = [];
    for (const tn of tNodes) {
      for (const g of tn.genes) {
        const gn = gPos.get(g);
        if (!gn) continue;
        edges.push({ x1: tn.x, y1: tn.y, x2: gn.x, y2: gn.y, color: tn.color });
      }
    }

    return { width: W, height: H, tNodes, gNodes, edges };
  });

  function trunc(text: string, maxLen: number): string {
    return text.length > maxLen ? `${text.slice(0, maxLen - 1)}…` : text;
  }

  function normT(val: number, min: number, max: number): number {
    if (max <= min) return 0.6;
    return (val - min) / (max - min);
  }

  function formatSci(val: number): string {
    if (!Number.isFinite(val)) return "Infinity";
    if (val === 0) return "0";
    if (val < 1e-3 || val >= 1e4) return val.toExponential(2);
    return val.toFixed(3);
  }

  function metricLabel(): string {
    const found = ENRICHR_METRICS.find((m) => m.value === enrichrState.plotMetric);
    return found ? t(found.labelKey) : enrichrState.plotMetric;
  }

  function toggleRFormat(fmt: string): void {
    const idx = enrichrState.plotFormats.indexOf(fmt);
    if (idx >= 0) {
      if (enrichrState.plotFormats.length > 1) {
        enrichrState.plotFormats.splice(idx, 1);
      }
    } else {
      enrichrState.plotFormats.push(fmt);
    }
  }

  function exportInstantSvg(): void {
    if (!svgRef) return;
    downloadSvgElement(svgRef, `${enrichrState.plotKind}_${enrichrState.plotMetric}`);
    pushToast("success", t("rnaseq.enrichrSvgSaved"));
  }

  async function exportInstantPng(): Promise<void> {
    if (!svgRef) return;
    try {
      await downloadSvgElementAsPng(
        svgRef,
        `${enrichrState.plotKind}_${enrichrState.plotMetric}`,
        3,
      );
      pushToast("success", t("rnaseq.enrichrPngSaved"));
    } catch (err) {
      pushToast("error", String(err));
    }
  }

  const matrixDims = $derived.by(() => {
    const leftPad = 315;
    const rightPad = 145;
    const topPad = 68;
    const bottomPad = 96;
    const nCols = Math.max(1, matrix.clusters.length);
    const nRows = Math.max(1, matrix.rows.length);
    const colW = Math.max(54, Math.min(96, 480 / nCols));
    const rowH = 24;
    const plotW = nCols * colW;
    const plotH = nRows * rowH;
    return {
      leftPad,
      rightPad,
      topPad,
      bottomPad,
      colW,
      rowH,
      plotW,
      plotH,
      legendX: leftPad + plotW + 22,
      totalW: Math.max(720, leftPad + plotW + rightPad),
      totalH: Math.max(300, topPad + plotH + bottomPad),
    };
  });

  const facetDims = $derived.by(() => {
    const nPanels = Math.max(1, perClusterPanels.length);
    const nCols = nPanels === 1 ? 1 : 2;
    const nRows = Math.ceil(nPanels / nCols);
    const panelW = nCols === 1 ? 820 : 440;
    const maxItems = Math.max(
      4,
      ...perClusterPanels.map((p) => p.items.length),
    );
    const panelH = Math.max(160, maxItems * 22 + 54);
    const gap = 22;
    const topPad = 56;
    const totalW = nCols * panelW + (nCols + 1) * gap;
    const totalH = topPad + nRows * panelH + nRows * gap + 16;
    const maxMetricVal = Math.max(
      1e-6,
      ...perClusterPanels.flatMap((p) => p.items.map((i) => i.metricVal)),
    );
    const maxLogP = Math.max(
      1,
      ...perClusterPanels.flatMap((p) => p.items.map((i) => i.negLog10Padj)),
    );
    const maxCount = Math.max(
      1,
      ...perClusterPanels.flatMap((p) => p.items.map((i) => i.overlapCount)),
    );
    return {
      nCols,
      panelW,
      panelH,
      gap,
      topPad,
      totalW,
      totalH,
      maxMetricVal,
      maxLogP,
      maxCount,
    };
  });

  const legendStops = [0, 0.25, 0.5, 0.75, 1];
</script>

<div class="flex flex-col gap-3">
  <!-- Plot control bar -->
  <div class="flex flex-wrap items-end gap-3 border-b border-border pb-3">
    <div class="flex flex-col gap-1">
      <span class="text-footnote text-text-secondary">{t("rnaseq.enrichrPlotType")}</span>
      <div
        role="tablist"
        aria-label={t("rnaseq.enrichrPlotType")}
        class="inline-flex flex-wrap rounded-lg border border-border bg-surface-2 p-0.5"
      >
        {#each PLOT_KINDS as kind (kind.id)}
          <button
            type="button"
            role="tab"
            aria-selected={enrichrState.plotKind === kind.id}
            class="rounded-md px-2.5 py-1 text-callout transition-colors {enrichrState.plotKind ===
            kind.id
              ? 'bg-accent font-medium text-on-accent'
              : 'text-text-secondary hover:text-text-primary'}"
            onclick={() => (enrichrState.plotKind = kind.id)}
          >
            {t(kind.labelKey)}
          </button>
        {/each}
      </div>
    </div>

    <div class="flex flex-col gap-1">
      <label for="enr-lib-filter" class="text-footnote text-text-secondary">
        {t("rnaseq.enrichrLibrary")}
      </label>
      <select
        id="enr-lib-filter"
        class="mynx-input h-8 min-w-[160px]"
        bind:value={enrichrState.plotLibraryFilter}
      >
        <option value="">{t("rnaseq.enrichrAllLibraries")}</option>
        {#each libraries as lib (lib)}
          <option value={lib}>{lib}</option>
        {/each}
      </select>
    </div>

    <div class="flex flex-col gap-1">
      <label for="enr-metric" class="text-footnote text-text-secondary">
        {t("rnaseq.enrichrMetric")}
      </label>
      <select
        id="enr-metric"
        class="mynx-input h-8"
        bind:value={enrichrState.plotMetric}
      >
        {#each ENRICHR_METRICS as m (m.value)}
          <option value={m.value}>{t(m.labelKey)}</option>
        {/each}
      </select>
    </div>

    <div class="flex flex-col gap-1">
      <label for="enr-palette" class="text-footnote text-text-secondary">
        {t("rnaseq.enrichrPalette")}
      </label>
      <select
        id="enr-palette"
        class="mynx-input h-8"
        bind:value={enrichrState.plotPalette}
      >
        {#each ENRICHR_PALETTES as pal (pal)}
          <option value={pal}>{pal}</option>
        {/each}
      </select>
    </div>

    <div class="flex flex-col gap-1">
      <label for="enr-topn" class="text-footnote text-text-secondary">Top N</label>
      <input
        id="enr-topn"
        type="number"
        min="2"
        max="30"
        class="mynx-input h-8 w-16"
        bind:value={enrichrState.plotTopN}
      />
    </div>

    <div class="flex flex-col gap-1">
      <label for="enr-padj" class="text-footnote text-text-secondary">Adj. P</label>
      <input
        id="enr-padj"
        type="number"
        step="0.01"
        min="0.0001"
        max="1"
        class="mynx-input h-8 w-20"
        bind:value={enrichrState.plotPadjCutoff}
      />
    </div>

    <div class="ml-auto flex flex-wrap items-center gap-1.5">
      <button
        type="button"
        class="mynx-btn"
        disabled={matrix.rows.length === 0}
        onclick={exportInstantSvg}
      >
        <IconDownload size={13} stroke={1.75} aria-hidden="true" />
        SVG
      </button>
      <button
        type="button"
        class="mynx-btn"
        disabled={matrix.rows.length === 0}
        onclick={() => void exportInstantPng()}
      >
        <IconDownload size={13} stroke={1.75} aria-hidden="true" />
        PNG (3x)
      </button>
      {#if enrichrState.rPlotPhase === "running"}
        <button
          type="button"
          class="mynx-btn mynx-btn-danger"
          onclick={() => void cancelEnrichmentAnalysis()}
        >
          <IconPlayerStop size={13} stroke={1.75} aria-hidden="true" />
          {t("common.cancel")}
        </button>
      {:else}
        <button
          type="button"
          class="mynx-btn mynx-btn-primary"
          disabled={!result || result.clusters.length === 0}
          onclick={() => void exportPublicationPlotViaR()}
        >
          <IconFileExport size={13} stroke={1.75} aria-hidden="true" />
          {t("rnaseq.enrichrExportR")}
        </button>
      {/if}
    </div>
  </div>

  <!-- Publication R options strip -->
  <div class="flex flex-wrap items-center gap-3 px-1 text-footnote text-text-secondary">
    <label class="flex items-center gap-1.5">
      <span>{t("rnaseq.enrichrPlotTitleLabel")}:</span>
      <input
        type="text"
        class="mynx-input h-7 w-56"
        bind:value={enrichrState.plotTitle}
      />
    </label>
    <label class="flex items-center gap-1">
      <span>W(in):</span>
      <input
        type="number"
        step="0.5"
        min="4"
        max="20"
        class="mynx-input h-7 w-14"
        bind:value={enrichrState.plotWidthIn}
      />
    </label>
    <label class="flex items-center gap-1">
      <span>H(in):</span>
      <input
        type="number"
        step="0.5"
        min="3"
        max="20"
        class="mynx-input h-7 w-14"
        bind:value={enrichrState.plotHeightIn}
      />
    </label>
    <label class="flex items-center gap-1">
      <span>DPI:</span>
      <input
        type="number"
        step="50"
        min="72"
        max="600"
        class="mynx-input h-7 w-16"
        bind:value={enrichrState.plotDpi}
      />
    </label>
    <div class="flex items-center gap-1.5">
      <span>{t("rnaseq.enrichrRFormats")}:</span>
      <div class="inline-flex rounded-lg border border-border bg-surface-2 p-0.5">
        {#each ["pdf", "svg", "png"] as fmt (fmt)}
          <button
            type="button"
            class="rounded-md px-2 py-0.5 text-footnote transition-colors {enrichrState.plotFormats.includes(
              fmt,
            )
              ? 'bg-accent font-medium text-on-accent'
              : 'text-text-secondary hover:text-text-primary'}"
            onclick={() => toggleRFormat(fmt)}
          >
            {fmt.toUpperCase()}
          </button>
        {/each}
      </div>
    </div>
    {#if enrichrState.rPlotFiles.length > 0}
      <span class="mynx-badge mynx-badge-success">
        {t("rnaseq.enrichrRPlotFilesCount", { count: enrichrState.rPlotFiles.length })}
      </span>
    {/if}
  </div>

  {#if matrix.usedFallbackCutoff && matrix.rows.length > 0}
    <div class="mynx-badge mynx-badge-queued self-start">
      {t("rnaseq.enrichrFallbackCutoffNotice", { cutoff: enrichrState.plotPadjCutoff })}
    </div>
  {/if}

  <!-- SVG Viewport -->
  {#if matrix.rows.length === 0 && perClusterPanels.length === 0}
    <div class="flex h-48 items-center justify-center rounded-lg border border-border bg-surface-2 text-callout text-text-secondary">
      {t("rnaseq.enrichrNoPlotTerms")}
    </div>
  {:else}
    <div class="relative overflow-auto rounded-lg border border-border bg-surface-2 p-2">
      {#if enrichrState.plotKind === "compare_dotplot" || enrichrState.plotKind === "heatmap"}
        <svg
          bind:this={svgRef}
          viewBox="0 0 {matrixDims.totalW} {matrixDims.totalH}"
          class="mx-auto block max-w-full"
          style="font-family: {SVG_FONT}; min-width: {Math.min(matrixDims.totalW, 700)}px;"
        >
          <defs>
            <linearGradient id="enr-grad" x1="0%" y1="100%" x2="0%" y2="0%">
              {#each legendStops as stop (stop)}
                <stop
                  offset="{Math.round(stop * 100)}%"
                  stop-color={samplePaletteColor(enrichrState.plotPalette, stop)}
                />
              {/each}
            </linearGradient>
          </defs>
          <rect x="0" y="0" width={matrixDims.totalW} height={matrixDims.totalH} fill={PAPER_BG} />
          <text
            x={matrixDims.leftPad}
            y="26"
            font-size="14"
            font-weight="700"
            fill={INK_PRIMARY}
          >
            {enrichrState.plotTitle}
          </text>
          <text x={matrixDims.leftPad} y="44" font-size="10.5" fill={INK_MUTED}>
            {metricLabel()} • Top {enrichrState.plotTopN}/cluster
          </text>

          <!-- Plot frame + grid -->
          <rect
            x={matrixDims.leftPad}
            y={matrixDims.topPad}
            width={matrixDims.plotW}
            height={matrixDims.plotH}
            fill="none"
            stroke={GRID_LINE}
            stroke-width="1"
          />

          {#each matrix.rows as row, rIdx (row.key)}
            {@const cy = matrixDims.topPad + rIdx * matrixDims.rowH + matrixDims.rowH / 2}
            <line
              x1={matrixDims.leftPad}
              y1={cy}
              x2={matrixDims.leftPad + matrixDims.plotW}
              y2={cy}
              stroke={GRID_LINE}
              stroke-width="0.6"
            />
            <text
              x={matrixDims.leftPad - 8}
              y={cy + 3.5}
              text-anchor="end"
              font-size="10.5"
              fill={INK_PRIMARY}
            >
              <title>{row.displayLabel}</title>
              {trunc(row.displayLabel, 42)}
            </text>
          {/each}

          {#each matrix.clusters as cl, cIdx (cl.clusterId)}
            {@const cx = matrixDims.leftPad + cIdx * matrixDims.colW + matrixDims.colW / 2}
            {@const labelY = matrixDims.topPad + matrixDims.plotH + 14}
            <line
              x1={cx}
              y1={matrixDims.topPad}
              x2={cx}
              y2={matrixDims.topPad + matrixDims.plotH}
              stroke={GRID_LINE}
              stroke-width="0.6"
            />
            <text
              x={cx}
              y={labelY}
              transform="rotate(-28, {cx}, {labelY})"
              text-anchor="end"
              font-size="10.5"
              font-weight="600"
              fill={INK_PRIMARY}
            >
              {trunc(cl.clusterName, 20)}
            </text>
          {/each}

          <!-- Cells -->
          {#each matrix.rows as row, rIdx (row.key)}
            {#each row.cells as cell, cIdx (cIdx)}
              {#if cell}
                {@const clName = matrix.clusters[cIdx]?.clusterName ?? ""}
                {@const tNorm = normT(cell.metricVal, matrix.minMetric, matrix.maxMetric)}
                {@const col = samplePaletteColor(enrichrState.plotPalette, tNorm)}
                {@const cx = matrixDims.leftPad + cIdx * matrixDims.colW + matrixDims.colW / 2}
                {@const cy = matrixDims.topPad + rIdx * matrixDims.rowH + matrixDims.rowH / 2}
                {#if enrichrState.plotKind === "heatmap"}
                  <g
                    role="button"
                    tabindex="0"
                    onmouseenter={() =>
                      (hoveredCell = {
                        cluster: clName,
                        library: cell.library,
                        term: cell.termName,
                        padj: cell.adjustedPValue,
                        pval: cell.pValue,
                        combined: cell.combinedScore,
                        odds: cell.oddsRatio,
                        overlapCount: cell.overlapCount,
                        geneRatio: cell.geneRatio,
                        genes: cell.overlapGenes,
                      })}
                    onclick={() =>
                      (hoveredCell = {
                        cluster: clName,
                        library: cell.library,
                        term: cell.termName,
                        padj: cell.adjustedPValue,
                        pval: cell.pValue,
                        combined: cell.combinedScore,
                        odds: cell.oddsRatio,
                        overlapCount: cell.overlapCount,
                        geneRatio: cell.geneRatio,
                        genes: cell.overlapGenes,
                      })}
                    onkeydown={(e) => {
                      if (e.key === "Enter" || e.key === " ") {
                        hoveredCell = {
                          cluster: clName,
                          library: cell.library,
                          term: cell.termName,
                          padj: cell.adjustedPValue,
                          pval: cell.pValue,
                          combined: cell.combinedScore,
                          odds: cell.oddsRatio,
                          overlapCount: cell.overlapCount,
                          geneRatio: cell.geneRatio,
                          genes: cell.overlapGenes,
                        };
                      }
                    }}
                  >
                    <rect
                      x={matrixDims.leftPad + cIdx * matrixDims.colW + 1}
                      y={matrixDims.topPad + rIdx * matrixDims.rowH + 1}
                      width={matrixDims.colW - 2}
                      height={matrixDims.rowH - 2}
                      fill={col}
                      rx="2"
                    />
                    <text
                      x={cx}
                      y={cy + 3.5}
                      text-anchor="middle"
                      font-size="9.5"
                      font-weight="600"
                      fill={tNorm > 0.55 ? INK_PRIMARY : PAPER_BG}
                    >
                      {cell.overlapCount}{cell.adjustedPValue <= 0.001
                        ? "***"
                        : cell.adjustedPValue <= 0.01
                          ? "**"
                          : cell.adjustedPValue <= 0.05
                            ? "*"
                            : ""}
                    </text>
                  </g>
                {:else}
                  {@const rad =
                    3.2 +
                    Math.sqrt(Math.max(0.02, cell.geneRatio / matrix.maxGeneRatio)) * 6.8}
                  <circle
                    cx={cx}
                    cy={cy}
                    r={rad}
                    fill={col}
                    fill-opacity="0.92"
                    stroke={cell.adjustedPValue <= enrichrState.plotPadjCutoff
                      ? INK_PRIMARY
                      : "none"}
                    stroke-width="1"
                    role="button"
                    tabindex="0"
                    onmouseenter={() =>
                      (hoveredCell = {
                        cluster: clName,
                        library: cell.library,
                        term: cell.termName,
                        padj: cell.adjustedPValue,
                        pval: cell.pValue,
                        combined: cell.combinedScore,
                        odds: cell.oddsRatio,
                        overlapCount: cell.overlapCount,
                        geneRatio: cell.geneRatio,
                        genes: cell.overlapGenes,
                      })}
                    onclick={() =>
                      (hoveredCell = {
                        cluster: clName,
                        library: cell.library,
                        term: cell.termName,
                        padj: cell.adjustedPValue,
                        pval: cell.pValue,
                        combined: cell.combinedScore,
                        odds: cell.oddsRatio,
                        overlapCount: cell.overlapCount,
                        geneRatio: cell.geneRatio,
                        genes: cell.overlapGenes,
                      })}
                    onkeydown={(e) => {
                      if (e.key === "Enter" || e.key === " ") {
                        hoveredCell = {
                          cluster: clName,
                          library: cell.library,
                          term: cell.termName,
                          padj: cell.adjustedPValue,
                          pval: cell.pValue,
                          combined: cell.combinedScore,
                          odds: cell.oddsRatio,
                          overlapCount: cell.overlapCount,
                          geneRatio: cell.geneRatio,
                          genes: cell.overlapGenes,
                        };
                      }
                    }}
                  />
                {/if}
              {/if}
            {/each}
          {/each}

          <!-- Colorbar & Size Legend -->
          <text
            x={matrixDims.legendX}
            y={matrixDims.topPad + 6}
            font-size="10"
            font-weight="700"
            fill={INK_PRIMARY}
          >
            {trunc(metricLabel(), 18)}
          </text>
          <rect
            x={matrixDims.legendX}
            y={matrixDims.topPad + 14}
            width="14"
            height="100"
            fill="url(#enr-grad)"
            stroke={GRID_LINE}
          />
          <text x={matrixDims.legendX + 20} y={matrixDims.topPad + 22} font-size="9.5" fill={INK_MUTED}>
            {formatSci(matrix.maxMetric)}
          </text>
          <text x={matrixDims.legendX + 20} y={matrixDims.topPad + 114} font-size="9.5" fill={INK_MUTED}>
            {formatSci(matrix.minMetric)}
          </text>
          {#if enrichrState.plotKind === "compare_dotplot"}
            <text
              x={matrixDims.legendX}
              y={matrixDims.topPad + 140}
              font-size="10"
              font-weight="700"
              fill={INK_PRIMARY}
            >
              GeneRatio
            </text>
            {#each [0.25, 0.6, 1.0] as frac, idx (frac)}
              {@const sy = matrixDims.topPad + 158 + idx * 22}
              <circle
                cx={matrixDims.legendX + 10}
                cy={sy}
                r={3.2 + Math.sqrt(frac) * 6.8}
                fill={INK_MUTED}
                fill-opacity="0.7"
              />
              <text x={matrixDims.legendX + 26} y={sy + 3.5} font-size="9.5" fill={INK_MUTED}>
                {(matrix.maxGeneRatio * frac).toFixed(2)}
              </text>
            {/each}
          {/if}
        </svg>
      {:else if enrichrState.plotKind === "barplot" || enrichrState.plotKind === "dotplot"}
        <svg
          bind:this={svgRef}
          viewBox="0 0 {facetDims.totalW} {facetDims.totalH}"
          class="mx-auto block max-w-full"
          style="font-family: {SVG_FONT}; min-width: 680px;"
        >
          <rect x="0" y="0" width={facetDims.totalW} height={facetDims.totalH} fill={PAPER_BG} />
          <text x="22" y="28" font-size="14" font-weight="700" fill={INK_PRIMARY}>
            {enrichrState.plotTitle}
          </text>
          <text x="22" y="44" font-size="10.5" fill={INK_MUTED}>
            {metricLabel()} • Top {enrichrState.plotTopN}/cluster
          </text>

          {#each perClusterPanels as panel, pIdx (panel.clusterName)}
            {@const colIdx = pIdx % facetDims.nCols}
            {@const rowIdx = Math.floor(pIdx / facetDims.nCols)}
            {@const px = facetDims.gap + colIdx * (facetDims.panelW + facetDims.gap)}
            {@const py = facetDims.topPad + rowIdx * (facetDims.panelH + facetDims.gap)}
            {@const labelW = facetDims.nCols === 1 ? 300 : 195}
            {@const chartW = facetDims.panelW - labelW - 44}
            {@const rowH = 22}
            <rect
              x={px}
              y={py}
              width={facetDims.panelW}
              height={facetDims.panelH}
              fill="none"
              stroke={GRID_LINE}
              rx="4"
            />
            <rect x={px} y={py} width={facetDims.panelW} height="24" fill={NODE_GENE_FILL} rx="4" />
            <text
              x={px + 10}
              y={py + 16}
              font-size="11"
              font-weight="700"
              fill={INK_PRIMARY}
            >
              {trunc(panel.clusterName, 44)}
            </text>

            {#each panel.items as item, iIdx (item.term + iIdx)}
              {@const ry = py + 34 + iIdx * rowH}
              {@const fracX = item.metricVal / facetDims.maxMetricVal}
              {@const barW = Math.max(4, fracX * chartW)}
              {@const col = samplePaletteColor(
                enrichrState.plotPalette,
                item.negLog10Padj / facetDims.maxLogP,
              )}
              <text
                x={px + labelW - 6}
                y={ry + 12}
                text-anchor="end"
                font-size="9.5"
                fill={INK_PRIMARY}
              >
                <title>{item.displayTerm}</title>
                {trunc(item.displayTerm, facetDims.nCols === 1 ? 42 : 27)}
              </text>
              {#if enrichrState.plotKind === "barplot"}
                <rect
                  x={px + labelW}
                  y={ry + 2}
                  width={barW}
                  height="14"
                  fill={col}
                  rx="2"
                  role="button"
                  tabindex="0"
                  onclick={() =>
                    (hoveredCell = {
                      cluster: panel.clusterName,
                      library: item.library,
                      term: item.term,
                      padj: item.padj,
                      pval: item.pval,
                      combined: item.combined,
                      odds: item.odds,
                      overlapCount: item.overlapCount,
                      geneRatio: item.geneRatio,
                      genes: item.genes,
                    })}
                  onkeydown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      hoveredCell = {
                        cluster: panel.clusterName,
                        library: item.library,
                        term: item.term,
                        padj: item.padj,
                        pval: item.pval,
                        combined: item.combined,
                        odds: item.odds,
                        overlapCount: item.overlapCount,
                        geneRatio: item.geneRatio,
                        genes: item.genes,
                      };
                    }
                  }}
                />
                <text x={px + labelW + barW + 4} y={ry + 12.5} font-size="9" fill={INK_MUTED}>
                  {item.overlapCount}
                </text>
              {:else}
                {@const dotR =
                  3.5 + Math.sqrt(item.overlapCount / facetDims.maxCount) * 5.2}
                <line
                  x1={px + labelW}
                  y1={ry + 9}
                  x2={px + labelW + barW}
                  y2={ry + 9}
                  stroke={GRID_LINE}
                  stroke-width="1.5"
                />
                <circle
                  cx={px + labelW + barW}
                  cy={ry + 9}
                  r={dotR}
                  fill={col}
                  stroke={INK_PRIMARY}
                  stroke-width="0.6"
                  role="button"
                  tabindex="0"
                  onclick={() =>
                    (hoveredCell = {
                      cluster: panel.clusterName,
                      library: item.library,
                      term: item.term,
                      padj: item.padj,
                      pval: item.pval,
                      combined: item.combined,
                      odds: item.odds,
                      overlapCount: item.overlapCount,
                      geneRatio: item.geneRatio,
                      genes: item.genes,
                    })}
                  onkeydown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      hoveredCell = {
                        cluster: panel.clusterName,
                        library: item.library,
                        term: item.term,
                        padj: item.padj,
                        pval: item.pval,
                        combined: item.combined,
                        odds: item.odds,
                        overlapCount: item.overlapCount,
                        geneRatio: item.geneRatio,
                        genes: item.genes,
                      };
                    }
                  }}
                />
              {/if}
            {/each}
          {/each}
        </svg>
      {:else}
        <!-- Bipartite Gene-Term Network -->
        <svg
          bind:this={svgRef}
          viewBox="0 0 {networkData.width} {networkData.height}"
          class="mx-auto block max-w-full"
          style="font-family: {SVG_FONT}; min-width: 720px;"
        >
          <rect
            x="0"
            y="0"
            width={networkData.width}
            height={networkData.height}
            fill={PAPER_BG}
          />
          <text x="20" y="28" font-size="14" font-weight="700" fill={INK_PRIMARY}>
            {enrichrState.plotTitle}
          </text>
          <text x="20" y="45" font-size="10.5" fill={INK_MUTED}>
            Gene-Term Network • Inner: Terms • Outer: Overlapping Genes (click gene to inspect)
          </text>

          {#each networkData.edges as edge, idx (idx)}
            <line
              x1={edge.x1}
              y1={edge.y1}
              x2={edge.x2}
              y2={edge.y2}
              stroke={edge.color}
              stroke-opacity="0.35"
              stroke-width="1.2"
            />
          {/each}

          {#each networkData.gNodes as gn (gn.gene)}
            <g
              class="cursor-pointer"
              role="button"
              tabindex="0"
              onclick={() => void lookupGenemap(gn.gene)}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ") void lookupGenemap(gn.gene);
              }}
            >
              <circle
                cx={gn.x}
                cy={gn.y}
                r={3.8 + Math.min(5, gn.degree * 0.9)}
                fill={NODE_GENE_FILL}
                stroke={INK_MUTED}
                stroke-width="1.1"
              />
              <text
                x={gn.lx}
                y={gn.ly}
                dy="0.32em"
                text-anchor={gn.anchor}
                transform="rotate({gn.rot}, {gn.lx}, {gn.ly})"
                font-size="9.5"
                fill={INK_PRIMARY}
              >
                {gn.gene}
              </text>
            </g>
          {/each}

          {#each networkData.tNodes as tn (tn.term)}
            <g
              role="button"
              tabindex="0"
              onmouseenter={() =>
                (hoveredCell = {
                  cluster: tn.cluster,
                  library: enrichrState.plotLibraryFilter || "",
                  term: tn.term,
                  padj: tn.padj,
                  pval: tn.padj,
                  combined: 0,
                  odds: 0,
                  overlapCount: tn.genes.length,
                  geneRatio: 0,
                  genes: tn.genes,
                })}
              onclick={() =>
                (hoveredCell = {
                  cluster: tn.cluster,
                  library: enrichrState.plotLibraryFilter || "",
                  term: tn.term,
                  padj: tn.padj,
                  pval: tn.padj,
                  combined: 0,
                  odds: 0,
                  overlapCount: tn.genes.length,
                  geneRatio: 0,
                  genes: tn.genes,
                })}
              onkeydown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  hoveredCell = {
                    cluster: tn.cluster,
                    library: enrichrState.plotLibraryFilter || "",
                    term: tn.term,
                    padj: tn.padj,
                    pval: tn.padj,
                    combined: 0,
                    odds: 0,
                    overlapCount: tn.genes.length,
                    geneRatio: 0,
                    genes: tn.genes,
                  };
                }
              }}
            >
              <circle
                cx={tn.x}
                cy={tn.y}
                r={6.5 + Math.min(8, tn.degree * 0.8)}
                fill={tn.color}
                stroke={INK_PRIMARY}
                stroke-width="1.2"
              />
              <text
                x={tn.x}
                y={tn.y + tn.labelDy}
                text-anchor="middle"
                font-size="9.5"
                font-weight="700"
                fill={INK_PRIMARY}
              >
                <title>{tn.displayTerm}</title>
                {trunc(tn.displayTerm, 22)}
              </text>
            </g>
          {/each}

          <!-- Cluster Legend -->
          {#each perClusterPanels as panel, idx (panel.clusterName)}
            {@const lx = networkData.width - 155}
            {@const ly = 72 + idx * 20}
            <circle
              cx={lx}
              cy={ly}
              r="5.5"
              fill={CLUSTER_ACCENTS[idx % CLUSTER_ACCENTS.length]}
              stroke={INK_PRIMARY}
              stroke-width="0.8"
            />
            <text x={lx + 11} y={ly + 3.5} font-size="10" fill={INK_PRIMARY}>
              {trunc(panel.clusterName, 18)}
            </text>
          {/each}
        </svg>
      {/if}
    </div>
  {/if}

  <!-- Interactive Inspector Bar for hovered/clicked point -->
  {#if hoveredCell}
    <div class="flex flex-col gap-1.5 rounded-lg border border-border bg-surface-2 p-2.5 text-callout">
      <div class="flex flex-wrap items-center gap-2">
        <span class="font-semibold">{hoveredCell.term}</span>
        <span class="mynx-badge mynx-badge-queued">{hoveredCell.cluster}</span>
        {#if hoveredCell.library}
          <span class="text-footnote text-text-secondary">{hoveredCell.library}</span>
        {/if}
        <span class="ml-auto mynx-mono text-footnote text-text-secondary">
          Adj.P={formatSci(hoveredCell.padj)} · P={formatSci(hoveredCell.pval)} · Score={formatSci(hoveredCell.combined)} · Count={hoveredCell.overlapCount}
        </span>
      </div>
      {#if hoveredCell.genes.length > 0}
        <div class="flex flex-wrap items-center gap-1">
          <span class="text-footnote text-text-secondary">{t("rnaseq.enrichrClickGeneHint")}:</span>
          {#each hoveredCell.genes as gene (gene)}
            <button
              type="button"
              class="rounded-md border border-border bg-surface px-2 py-0.5 text-footnote hover:border-accent hover:text-accent"
              onclick={() => void lookupGenemap(gene)}
            >
              {gene}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</div>
