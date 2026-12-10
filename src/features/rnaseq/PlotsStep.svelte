<script lang="ts">
  import IconArrowLeft from "@tabler/icons-svelte/icons/arrow-left";
  import IconArrowRight from "@tabler/icons-svelte/icons/arrow-right";
  import IconChartDots from "@tabler/icons-svelte/icons/chart-dots";
  import IconChartHistogram from "@tabler/icons-svelte/icons/chart-histogram";
  import IconFlame from "@tabler/icons-svelte/icons/flame";
  import IconFolderOpen from "@tabler/icons-svelte/icons/folder-open";
  import IconLayersIntersect from "@tabler/icons-svelte/icons/layers-intersect";
  import IconPalette from "@tabler/icons-svelte/icons/palette";
  import IconPhoto from "@tabler/icons-svelte/icons/photo";
  import IconPlayerPlay from "@tabler/icons-svelte/icons/player-play";
  import IconPlus from "@tabler/icons-svelte/icons/plus";
  import IconSparkles from "@tabler/icons-svelte/icons/sparkles";
  import IconTrash from "@tabler/icons-svelte/icons/trash";
  import { t } from "../../app/i18n.svelte";
  import { pushToast } from "../../app/state.svelte";
  import { openPath } from "../../app/tauri.js";
  import InfoTip from "../../components/InfoTip.svelte";
  import Switch from "../../components/Switch.svelte";
  import type { LegendPos } from "../../lib/contracts/generated/rnaseq/LegendPos.js";
  import type { PcaJob } from "../../lib/contracts/generated/rnaseq/PcaJob.js";
  import type { SelectedHeatmapJob } from "../../lib/contracts/generated/rnaseq/SelectedHeatmapJob.js";
  import { resultFileUrl } from "./client.js";
  import {
    ADDITIONAL_BOOLEAN_KEYS,
    ADDITIONAL_BOOLEAN_LABEL_KEYS,
    DISCRETE_PALETTES,
    EXPORT_FORMATS,
    HEAT_PALETTES,
    PALETTE_SWATCHES,
    REPLICATE_ONLY_PLOT_KEYS,
    REPLICATE_ONLY_PLOT_LABEL_KEYS,
    parseGeneList,
    replicationRegimeOf,
  } from "./model.js";
  import {
    goStep,
    loadDemoGeneSets,
    rnaseq,
    startRun,
    updateConfig,
  } from "./state.svelte";

  /**
   * Stage 4 — Publication Figure Studio (3-Column Workbench).
   * Left: Figure queue + global export specs.
   * Center: Live preview canvas of rendered outputs for the selected figure.
   * Right: Contextual parameter inspector (only active figure + disclosure).
   */

  type FigureKind = "overall" | "selected" | "pca" | "volcano" | "qc" | "style";

  const LEGEND_POSITIONS: LegendPos[] = ["right", "bottom", "top", "left", "none"];
  const CLUSTER_METHODS = ["ward.D2", "ward.D", "complete", "average", "single"];
  const ROW_DISTANCES = ["pearson", "spearman", "euclidean", "maximum", "manhattan"];
  const COLUMN_DISTANCES = ["euclidean", "pearson", "spearman", "maximum", "manhattan"];

  const cfg = $derived(rnaseq.config);
  const running = $derived(rnaseq.status === "running");
  const overallEnabled = $derived(cfg.overall_heatmap.enabled);
  const selectedHmEnabled = $derived(
    cfg.selected_heatmaps.some((job) => job.enabled !== false),
  );
  const pcaEnabled = $derived(cfg.plots.pca.some((job) => job.enabled !== false));
  const volcanoEnabled = $derived(cfg.plots.volcano.enabled);
  const qcEnabled = $derived(cfg.plots.additional.enabled);
  const figureCount = $derived(
    Number(overallEnabled) +
      Number(selectedHmEnabled) +
      Number(pcaEnabled) +
      Number(volcanoEnabled) +
      Number(qcEnabled),
  );
  const anyHeatmapEnabled = $derived(overallEnabled || selectedHmEnabled);
  const groupNames = $derived(Object.keys(cfg.groups));
  const comparisonNames = $derived(cfg.comparisons.map((c) => c.name).filter(Boolean));
  const clusterCount = $derived(Object.keys(cfg.gene_clusters).length);
  const clusterGeneCount = $derived(Object.values(cfg.gene_clusters).flat().length);
  const regimeInfo = $derived(replicationRegimeOf(cfg));
  const hasBatch = $derived(Object.keys(cfg.batch).length > 0);

  let activeFigure = $state<FigureKind>("overall");
  let previewFileIdx = $state(0);

  // Matching rendered images from current run for the selected figure tab
  const matchingImages = $derived.by(() => {
    const imgs = rnaseq.resultFiles.filter((f) => {
      const low = f.name.toLowerCase();
      return low.endsWith(".png") || low.endsWith(".svg");
    });
    return imgs.filter((f) => {
      const sub = f.subdir.toLowerCase();
      const name = f.name.toLowerCase();
      if (activeFigure === "overall") {
        return sub === "heatmap" && (name.includes("overall") || name.includes("correlation"));
      }
      if (activeFigure === "selected") {
        return sub === "heatmap" && !name.includes("overall") && !name.includes("correlation");
      }
      if (activeFigure === "style") {
        return sub === "heatmap";
      }
      if (activeFigure === "pca") {
        return (sub === "plots" && name.startsWith("pca")) || sub === "pca";
      }
      if (activeFigure === "volcano") {
        return sub === "plots" && name.startsWith("volcano");
      }
      return sub === "qc" || sub === "ma" || sub === "deg" || sub === "expression" || sub === "overlap" || sub === "pca";
    });
  });

  $effect(() => {
    void activeFigure;
    previewFileIdx = 0;
  });

  const currentPreview = $derived(
    matchingImages[previewFileIdx] ?? matchingImages[0] ?? null,
  );

  function num(raw: string, fallback: number): number {
    const value = Number(raw);
    return Number.isFinite(value) ? value : fallback;
  }

  function makeSelectedJob(index: number): SelectedHeatmapJob {
    return {
      name: index === 1 ? "gene_clusters" : `gene_set_${index}`,
      title: index === 1 ? t("rnaseq.selectedJobDefaultTitle") : `Gene set ${index}`,
      enabled: true,
      gene_groups: null,
      samples: null,
      n_clusters: null,
      options: {
        cluster_rows: false,
        cluster_columns: false,
        show_row_dend: true,
        show_column_dend: true,
        border: false,
        show_row_title: false,
        width: 4.5,
      },
    };
  }

  function makePcaJob(index: number): PcaJob {
    return {
      name: index === 1 ? "PCA_selected" : `PCA_${index}`,
      title: null,
      enabled: true,
      samples: null,
      ntop: 500,
      pcs: [1, 2],
      label_samples: true,
      ellipse: false,
      legend_pos: "right",
      square_panel: true,
      width_mm: 76,
      height_mm: 62,
    };
  }

  function toggleSelectedHeatmaps(next: boolean): void {
    updateConfig((draft) => {
      if (next && draft.selected_heatmaps.length === 0) {
        draft.selected_heatmaps.push(makeSelectedJob(1));
      }
      for (const job of draft.selected_heatmaps) job.enabled = next;
    });
  }

  function togglePca(next: boolean): void {
    updateConfig((draft) => {
      if (next && draft.plots.pca.length === 0) {
        draft.plots.pca.push(makePcaJob(1));
      }
      for (const job of draft.plots.pca) job.enabled = next;
    });
  }

  function toggleFormat(format: string): void {
    updateConfig((draft) => {
      const current = draft.plots.formats ?? ["png"];
      const next = current.includes(format)
        ? current.filter((item) => item !== format)
        : [...current, format];
      draft.plots.formats = next.length > 0 ? next : ["png"];
      draft.heatmap.formats = [...draft.plots.formats];
    });
  }

  function setTopN(raw: string): void {
    updateConfig((draft) => {
      const text = raw.trim();
      draft.overall_heatmap.top_n =
        !text || text.toLowerCase() === "all" ? "all" : Math.max(1, Number(text) || 1);
    });
  }

  function setNClusters(raw: string): void {
    updateConfig((draft) => {
      const value = Math.round(num(raw, 0));
      draft.overall_heatmap.n_clusters = value < 2 ? null : value;
    });
  }

  function toggleComparisonFilter(name: string): void {
    updateConfig((draft) => {
      const current = draft.overall_heatmap.comparisons ?? [];
      const next = current.includes(name)
        ? current.filter((item) => item !== name)
        : [...current, name];
      draft.overall_heatmap.comparisons = next.length > 0 ? next : null;
    });
  }

  function addCluster(): void {
    updateConfig((draft) => {
      let i = Object.keys(draft.gene_clusters).length + 1;
      while (draft.gene_clusters[`Cluster${i}`]) i += 1;
      draft.gene_clusters[`Cluster${i}`] = [];
    });
  }

  function deleteCluster(name: string): void {
    updateConfig((draft) => {
      delete draft.gene_clusters[name];
    });
  }

  function renameCluster(name: string, raw: string): void {
    const next = raw.trim();
    if (!next || next === name || cfg.gene_clusters[next]) return;
    updateConfig((draft) => {
      const reordered: Record<string, string[]> = {};
      for (const [key, genes] of Object.entries(draft.gene_clusters)) {
        reordered[key === name ? next : key] = genes;
      }
      draft.gene_clusters = reordered;
    });
  }

  function setClusterGenes(name: string, raw: string): void {
    updateConfig((draft) => {
      draft.gene_clusters[name] = parseGeneList(raw);
    });
  }

  function toggleJobSample(jobIndex: number, group: string): void {
    updateConfig((draft) => {
      const job = draft.selected_heatmaps[jobIndex];
      if (!job) return;
      const current = job.samples ?? [];
      const next = current.includes(group)
        ? current.filter((item) => item !== group)
        : [...current, group];
      job.samples = next.length > 0 ? next : null;
    });
  }

  async function runActiveGroup(): Promise<void> {
    if (!rnaseq.hasResult && !cfg.data_file) {
      goStep("design");
      return;
    }
    if (activeFigure === "overall" || activeFigure === "selected" || activeFigure === "style") {
      await startRun(["heatmap"]);
    } else {
      if (!rnaseq.hasResult && volcanoEnabled) {
        pushToast("info", t("rnaseq.volcanoNoResult"));
      }
      await startRun(["plots"]);
    }
  }

  async function runAllFigures(): Promise<void> {
    const steps: string[] = [];
    if (anyHeatmapEnabled) steps.push("heatmap");
    if (pcaEnabled || volcanoEnabled || qcEnabled) steps.push("plots");
    if (steps.length === 0) {
      pushToast("info", t("rnaseq.selectFigureFirst"));
      return;
    }
    await startRun(steps);
  }
</script>

{#snippet toggleRow(checked: boolean, set: (next: boolean) => void, label: string, tip?: string)}
  <div class="flex items-center justify-between gap-2">
    <span class="flex min-w-0 items-center gap-1">
      <span class="mynx-truncate text-callout">{label}</span>
      {#if tip}
        <InfoTip text={tip} />
      {/if}
    </span>
    <Switch {checked} {label} onchange={set} />
  </div>
{/snippet}

{#snippet paletteSwatch(name: string)}
  {@const stops = PALETTE_SWATCHES[name] ?? []}
  {#if stops.length > 0}
    <div class="mt-1 flex h-2 w-full overflow-hidden rounded-full border border-separator" aria-hidden="true">
      {#each stops as hex, idx (idx)}
        <span class="flex-1" style={`background-color: ${hex}`}></span>
      {/each}
    </div>
  {/if}
{/snippet}

<div class="grid min-h-[520px] grid-cols-1 gap-3 xl:grid-cols-[230px_minmax(0,1fr)_330px]">
  <!-- ── Left: Figure Queue + Global Export Specs ─────────────────────── -->
  <aside class="mynx-card flex flex-col self-start">
    <div class="flex items-center gap-2 border-b border-separator px-3 py-2">
      <IconPalette size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
      <span class="text-callout font-semibold">{t("rnaseq.chooseFigures")}</span>
      <span class="mynx-badge mynx-badge-queued mynx-num ml-auto">{figureCount}/5</span>
    </div>

    <div class="flex flex-col gap-1 p-2">
      {#each [
        { id: "overall", label: t("rnaseq.figOverall"), enabled: overallEnabled, toggle: (v: boolean) => (cfg.overall_heatmap.enabled = v) },
        { id: "selected", label: t("rnaseq.figSelected"), enabled: selectedHmEnabled, toggle: toggleSelectedHeatmaps },
        { id: "pca", label: t("rnaseq.figPca"), enabled: pcaEnabled, toggle: togglePca },
        { id: "volcano", label: t("rnaseq.figVolcano"), enabled: volcanoEnabled, toggle: (v: boolean) => (cfg.plots.volcano.enabled = v) },
        { id: "qc", label: t("rnaseq.figQc"), enabled: qcEnabled, toggle: (v: boolean) => (cfg.plots.additional.enabled = v) },
      ] as item (item.id)}
        <div
          class="flex items-center gap-2 rounded-lg px-2 py-1.5 transition-colors {activeFigure ===
          item.id
            ? 'bg-selected font-medium text-accent'
            : 'hover:bg-hover'}"
        >
          <button
            type="button"
            class="min-w-0 flex-1 truncate text-left text-callout"
            onclick={() => (activeFigure = item.id as FigureKind)}
          >
            {item.label}
          </button>
          <Switch checked={item.enabled} label={item.label} onchange={item.toggle} />
        </div>
      {/each}

      {#if anyHeatmapEnabled}
        <button
          type="button"
          class="mt-1 flex items-center gap-2 rounded-lg px-2 py-1.5 text-left text-callout transition-colors {activeFigure ===
          'style'
            ? 'bg-selected font-medium text-accent'
            : 'text-text-secondary hover:bg-hover hover:text-text'}"
          onclick={() => (activeFigure = "style")}
        >
          <IconPalette size={14} stroke={1.75} aria-hidden="true" />
          <span>{t("rnaseq.heatmapStyle")}</span>
        </button>
      {/if}
    </div>

    <!-- Global Export Specs -->
    <div class="flex flex-col gap-2.5 border-t border-separator p-3">
      <span class="flex items-center gap-1 text-footnote font-semibold text-text-secondary">
        <span>{t("rnaseq.exportFormats")}</span>
        <InfoTip text={t("rnaseq.tipExportFormats")} />
      </span>
      <div class="flex flex-wrap gap-1">
        {#each EXPORT_FORMATS as format (format)}
          <button
            type="button"
            aria-pressed={cfg.plots.formats.includes(format)}
            class="mynx-chip {cfg.plots.formats.includes(format)
              ? 'border-accent bg-accent/10 text-accent'
              : ''}"
            onclick={() => toggleFormat(format)}
          >
            {format.toUpperCase()}
          </button>
        {/each}
      </div>
      <div class="grid grid-cols-2 gap-2">
        <label class="flex flex-col gap-1">
          <span class="flex items-center gap-1 text-caption2 text-text-secondary">
            <span>{t("rnaseq.dpi")}</span>
            <InfoTip text={t("rnaseq.tipDpi")} />
          </span>
          <input
            type="number"
            class="mynx-input mynx-num h-7"
            min="150"
            max="1200"
            step="50"
            value={cfg.plots.dpi}
            oninput={(e) => (cfg.plots.dpi = Math.round(num(e.currentTarget.value, cfg.plots.dpi)))}
          />
        </label>
        <label class="flex flex-col gap-1">
          <span class="flex items-center gap-1 text-caption2 text-text-secondary">
            <span>{t("rnaseq.baseSize")}</span>
            <InfoTip text={t("rnaseq.tipBaseSize")} />
          </span>
          <input
            type="number"
            class="mynx-input mynx-num h-7"
            min="5"
            max="18"
            step="0.5"
            value={cfg.plots.base_size}
            oninput={(e) => (cfg.plots.base_size = num(e.currentTarget.value, cfg.plots.base_size))}
          />
        </label>
      </div>
      <label class="flex flex-col gap-1">
        <span class="flex items-center gap-1 text-caption2 text-text-secondary">
          <span>{t("rnaseq.fontFamily")}</span>
          <InfoTip text={t("rnaseq.tipFontFamily")} />
        </span>
        <input
          type="text"
          class="mynx-input h-7"
          value={cfg.plots.font_family}
          placeholder="Arial"
          oninput={(e) => (cfg.plots.font_family = e.currentTarget.value || "Arial")}
        />
      </label>
      <label class="flex flex-col gap-1">
        <span class="flex items-center gap-1 text-caption2 text-text-secondary">
          <span>{t("rnaseq.plotsGroupPalette")}</span>
          <InfoTip text={t("rnaseq.tipGroupPalette")} />
        </span>
        <select
          class="mynx-input h-7"
          value={cfg.plots.group_palette}
          onchange={(e) => (cfg.plots.group_palette = e.currentTarget.value)}
        >
          {#each DISCRETE_PALETTES as palette (palette)}
            <option value={palette}>{palette}</option>
          {/each}
        </select>
        {@render paletteSwatch(cfg.plots.group_palette)}
      </label>
    </div>
  </aside>

  <!-- ── Center: Live Figure Preview Canvas ───────────────────────────── -->
  <section class="mynx-card flex min-w-0 flex-col">
    <div class="flex flex-wrap items-center gap-2 border-b border-separator px-3 py-2">
      <IconPhoto size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
      <span class="text-callout font-semibold">
        {currentPreview ? currentPreview.name : t("rnaseq.figureCanvasTitle")}
      </span>
      {#if matchingImages.length > 1}
        <select
          class="mynx-input h-7 max-w-[200px] text-footnote"
          value={String(previewFileIdx)}
          aria-label="Preview file"
          onchange={(e) => (previewFileIdx = Number(e.currentTarget.value) || 0)}
        >
          {#each matchingImages as img, idx (img.name)}
            <option value={String(idx)}>{img.name}</option>
          {/each}
        </select>
      {/if}
      <div class="ml-auto flex flex-wrap items-center gap-1.5">
        <button
          type="button"
          class="mynx-btn"
          disabled={running}
          onclick={() => void runActiveGroup()}
        >
          <IconPlayerPlay size={12} stroke={1.75} aria-hidden="true" />
          {activeFigure === "overall" || activeFigure === "selected" || activeFigure === "style"
            ? t("rnaseq.runHeatmapsOnly")
            : t("rnaseq.runPlotsOnly")}
        </button>
        <button
          type="button"
          class="mynx-btn mynx-btn-primary"
          disabled={running || figureCount === 0}
          onclick={() => void runAllFigures()}
        >
          {t("rnaseq.runSelected", { count: figureCount })}
        </button>
        {#if rnaseq.resultDir}
          <button
            type="button"
            class="mynx-btn h-7 w-7 p-0"
            aria-label={t("rnaseq.openResults")}
            title={t("rnaseq.openResults")}
            onclick={() => void openPath(rnaseq.resultDir)}
          >
            <IconFolderOpen size={13} stroke={1.75} aria-hidden="true" />
          </button>
        {/if}
      </div>
    </div>

    <div class="flex flex-1 flex-col items-center justify-center gap-3 p-4">
      {#if !rnaseq.hasResult}
        <div class="flex max-w-md flex-col items-center gap-2 text-center">
          <IconFlame size={28} stroke={1.4} class="text-text-secondary" aria-hidden="true" />
          <p class="text-callout font-medium">{t("rnaseq.preConfigPlotsTitle")}</p>
          <p class="text-footnote text-text-secondary">{t("rnaseq.preConfigPlotsHint")}</p>
        </div>
      {:else if currentPreview}
        <div class="flex max-h-[540px] w-full items-center justify-center overflow-auto rounded-lg border border-separator bg-surface-2/40 p-2">
          <img
            src={resultFileUrl(
              rnaseq.resultDir,
              currentPreview.subdir,
              currentPreview.name,
              rnaseq.resultRevision,
            )}
            alt={currentPreview.name}
            class="max-h-[510px] max-w-full object-contain"
          />
        </div>
      {:else}
        <div class="flex max-w-md flex-col items-center gap-2 text-center">
          <IconChartDots size={26} stroke={1.4} class="text-text-secondary" aria-hidden="true" />
          <p class="text-callout text-text-secondary">{t("rnaseq.noRenderedFigureForKind")}</p>
          <button
            type="button"
            class="mynx-btn mynx-btn-primary"
            disabled={running}
            onclick={() => void runActiveGroup()}
          >
            <IconPlayerPlay size={13} stroke={1.75} aria-hidden="true" />
            {t("rnaseq.renderThisFigure")}
          </button>
        </div>
      {/if}
    </div>
  </section>

  <!-- ── Right: Contextual Inspector for Active Figure Only ───────────── -->
  <aside class="mynx-card flex flex-col self-start">
    {#if activeFigure === "overall"}
      <div class="flex items-center gap-2 border-b border-separator px-3 py-2">
        <IconPhoto size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
        <span class="text-callout font-semibold">{t("rnaseq.overallTitle")}</span>
      </div>
      <div class="flex flex-col gap-3 p-3">
        <label class="flex flex-col gap-1">
          <span class="flex items-center gap-1 text-footnote text-text-secondary">
            <span>{t("rnaseq.geneSource")}</span>
            <InfoTip text={t("rnaseq.tipGeneSource")} />
          </span>
          <select
            class="mynx-input"
            value={cfg.overall_heatmap.gene_source}
            onchange={(e) =>
              (cfg.overall_heatmap.gene_source = e.currentTarget
                .value as typeof cfg.overall_heatmap.gene_source)}
          >
            <option value="variable">{t("rnaseq.geneSourceVariable")}</option>
            <option value="deg">{t("rnaseq.geneSourceDeg")}</option>
          </select>
        </label>

        {#if cfg.overall_heatmap.gene_source === "variable"}
          <label class="flex flex-col gap-1">
            <span class="flex items-center gap-1 text-footnote text-text-secondary">
              <span>{t("rnaseq.topN")}</span>
              <InfoTip text={t("rnaseq.tipTopN")} />
            </span>
            <input
              type="text"
              class="mynx-input mynx-num"
              value={String(cfg.overall_heatmap.top_n)}
              placeholder="all"
              oninput={(e) => setTopN(e.currentTarget.value)}
            />
          </label>
          {@render toggleRow(
            cfg.overall_heatmap.expressed_only,
            (next) => (cfg.overall_heatmap.expressed_only = next),
            t("rnaseq.expressedOnly"),
            t("rnaseq.tipExpressedOnly"),
          )}
        {:else}
          <label class="flex flex-col gap-1">
            <span class="flex items-center gap-1 text-footnote text-text-secondary">
              <span>{t("rnaseq.maxGenes")}</span>
              <InfoTip text={t("rnaseq.tipMaxGenes")} />
            </span>
            <input
              type="number"
              class="mynx-input mynx-num"
              min="1"
              step="100"
              value={cfg.overall_heatmap.max_genes}
              oninput={(e) =>
                (cfg.overall_heatmap.max_genes = num(
                  e.currentTarget.value,
                  cfg.overall_heatmap.max_genes,
                ))}
            />
          </label>
          {#if comparisonNames.length > 0}
            <div class="flex flex-col gap-1">
              <span class="text-footnote text-text-secondary">{t("rnaseq.includeComparisons")}</span>
              <div class="flex flex-wrap gap-1">
                {#each comparisonNames as name (name)}
                  <button
                    type="button"
                    aria-pressed={(cfg.overall_heatmap.comparisons ?? []).includes(name)}
                    class="mynx-chip {(cfg.overall_heatmap.comparisons ?? []).includes(name)
                      ? 'border-accent bg-accent/10 text-accent'
                      : ''}"
                    onclick={() => toggleComparisonFilter(name)}
                  >
                    {name}
                  </button>
                {/each}
              </div>
            </div>
          {/if}
        {/if}

        <label class="flex flex-col gap-1">
          <span class="flex items-center gap-1 text-footnote text-text-secondary">
            <span>{t("rnaseq.nClusters")}</span>
            <InfoTip text={t("rnaseq.tipNClusters")} />
          </span>
          <input
            type="number"
            class="mynx-input mynx-num"
            min="0"
            step="1"
            value={cfg.overall_heatmap.n_clusters ?? 0}
            oninput={(e) => setNClusters(e.currentTarget.value)}
          />
        </label>

        {@render toggleRow(
          cfg.overall_heatmap.sample_correlation,
          (next) => (cfg.overall_heatmap.sample_correlation = next),
          t("rnaseq.sampleCorrelation"),
          t("rnaseq.tipSampleCorr"),
        )}

        {#if cfg.overall_heatmap.sample_correlation}
          <label class="flex flex-col gap-1">
            <span class="text-footnote text-text-secondary">{t("rnaseq.corrPalette")}</span>
            <select
              class="mynx-input"
              value={cfg.overall_heatmap.correlation_palette}
              onchange={(e) => (cfg.overall_heatmap.correlation_palette = e.currentTarget.value)}
            >
              {#each HEAT_PALETTES as palette (palette)}
                <option value={palette}>{palette}</option>
              {/each}
            </select>
            {@render paletteSwatch(cfg.overall_heatmap.correlation_palette)}
          </label>
        {/if}

        <div class="flex flex-col gap-1.5 border-t border-separator pt-2.5">
          <div class="flex items-center justify-between">
            <span class="flex items-center gap-1 text-footnote font-medium text-text-secondary">
              <span>{t("rnaseq.markerGenes")} ({cfg.overall_heatmap.marker_genes.length})</span>
              <InfoTip text={t("rnaseq.tipMarkerGenes")} />
            </span>
            <button
              type="button"
              class="mynx-btn h-6 px-2 text-caption2"
              onclick={loadDemoGeneSets}
            >
              <IconSparkles size={11} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.loadDemoGenesBtn")}
            </button>
          </div>
          <textarea
            class="mynx-input mynx-mono min-h-[90px] text-footnote"
            rows={4}
            placeholder="TP53, MYC, EGFR…"
            value={cfg.overall_heatmap.marker_genes.join("\n")}
            oninput={(e) => (cfg.overall_heatmap.marker_genes = parseGeneList(e.currentTarget.value))}
          ></textarea>
          <span class="text-caption2 text-text-secondary">{t("rnaseq.markerGenesHint")}</span>
        </div>
      </div>
    {:else if activeFigure === "selected"}
      <div class="flex items-center gap-2 border-b border-separator px-3 py-2">
        <IconLayersIntersect size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
        <span class="text-callout font-semibold">{t("rnaseq.selectedTitle")}</span>
        <span class="mynx-badge mynx-badge-queued mynx-num ml-auto">
          {clusterCount} · {clusterGeneCount}
        </span>
      </div>
      <div class="flex max-h-[540px] flex-col gap-3 overflow-y-auto p-3">
        <!-- Gene clusters -->
        <div class="flex flex-col gap-2">
          <div class="flex items-center justify-between">
            <span class="text-footnote font-semibold text-text-secondary">
              {t("rnaseq.geneClusters")}
            </span>
            <div class="flex items-center gap-1">
              <button type="button" class="mynx-btn h-6 px-2 text-caption2" onclick={loadDemoGeneSets}>
                <IconSparkles size={11} stroke={1.75} aria-hidden="true" />
                {t("rnaseq.loadDemoGenesBtn")}
              </button>
              <button type="button" class="mynx-btn h-6 px-2 text-caption2" onclick={addCluster}>
                <IconPlus size={11} stroke={1.75} aria-hidden="true" />
                {t("rnaseq.addCluster")}
              </button>
            </div>
          </div>

          {#if clusterCount === 0}
            <p class="rounded-lg border border-dashed border-border p-3 text-center text-footnote text-text-secondary">
              {t("rnaseq.noGeneClustersYet")}
            </p>
          {:else}
            {#each Object.entries(cfg.gene_clusters) as [name, genes] (name)}
              <div class="flex flex-col gap-1.5 rounded-lg border border-separator bg-surface-2/40 p-2">
                <div class="flex items-center gap-1.5">
                  <input
                    type="text"
                    class="mynx-input h-6 min-w-0 flex-1 text-footnote font-medium"
                    value={name}
                    onchange={(e) => renameCluster(name, e.currentTarget.value)}
                  />
                  <span class="mynx-badge mynx-badge-queued mynx-num">{genes.length}</span>
                  <button
                    type="button"
                    class="mynx-btn mynx-btn-danger h-6 w-6 p-0"
                    aria-label={t("rnaseq.deleteCluster", { name })}
                    onclick={() => deleteCluster(name)}
                  >
                    <IconTrash size={11} stroke={1.75} aria-hidden="true" />
                  </button>
                </div>
                <textarea
                  class="mynx-input mynx-mono min-h-[42px] text-footnote"
                  rows={2}
                  placeholder="TP53, BRCA1, MYC…"
                  value={genes.join(", ")}
                  oninput={(e) => setClusterGenes(name, e.currentTarget.value)}
                ></textarea>
              </div>
            {/each}
          {/if}
        </div>

        <!-- Selected heatmap jobs -->
        <div class="flex flex-col gap-2 border-t border-separator pt-2.5">
          <div class="flex items-center justify-between">
            <span class="text-footnote font-semibold text-text-secondary">
              {t("rnaseq.figureJobs")}
            </span>
            <button
              type="button"
              class="mynx-btn h-6 px-2 text-caption2"
              onclick={() =>
                updateConfig((d) => d.selected_heatmaps.push(makeSelectedJob(d.selected_heatmaps.length + 1)))}
            >
              <IconPlus size={11} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.addFigure")}
            </button>
          </div>
          {#each cfg.selected_heatmaps as job, ji (ji)}
            <details class="rounded-lg border border-separator p-2" open={ji === 0}>
              <summary class="flex cursor-pointer items-center gap-2 text-callout font-medium">
                <span class="mynx-truncate flex-1">{job.name}</span>
                {#if cfg.selected_heatmaps.length > 1}
                  <button
                    type="button"
                    class="mynx-btn mynx-btn-danger h-6 w-6 p-0"
                    aria-label={t("rnaseq.removeFigure")}
                    onclick={() => updateConfig((d) => d.selected_heatmaps.splice(ji, 1))}
                  >
                    <IconTrash size={11} stroke={1.75} aria-hidden="true" />
                  </button>
                {/if}
              </summary>
              <div class="mt-2 flex flex-col gap-2">
                <div class="grid grid-cols-2 gap-2">
                  <label class="flex flex-col gap-1">
                    <span class="text-caption2 text-text-secondary">{t("rnaseq.outputName")}</span>
                    <input
                      type="text"
                      class="mynx-input h-7"
                      value={job.name}
                      oninput={(e) =>
                        (cfg.selected_heatmaps[ji].name =
                          e.currentTarget.value.replace(/[^A-Za-z0-9_.-]+/g, "_") ||
                          `gene_set_${ji + 1}`)}
                    />
                  </label>
                  <label class="flex flex-col gap-1">
                    <span class="text-caption2 text-text-secondary">{t("rnaseq.widthIn")}</span>
                    <input
                      type="number"
                      class="mynx-input mynx-num h-7"
                      min="2"
                      step="0.5"
                      value={job.options.width ?? 4.5}
                      oninput={(e) =>
                        (cfg.selected_heatmaps[ji].options.width = num(
                          e.currentTarget.value,
                          job.options.width ?? 4.5,
                        ))}
                    />
                  </label>
                </div>
                {@render toggleRow(
                  job.options.cluster_rows ?? false,
                  (next) => (cfg.selected_heatmaps[ji].options.cluster_rows = next),
                  t("rnaseq.clusterRows"),
                )}
                {@render toggleRow(
                  job.options.cluster_columns ?? false,
                  (next) => (cfg.selected_heatmaps[ji].options.cluster_columns = next),
                  t("rnaseq.clusterColumns"),
                )}
                {@render toggleRow(
                  job.options.show_row_title ?? true,
                  (next) => (cfg.selected_heatmaps[ji].options.show_row_title = next),
                  t("rnaseq.showClusterNames"),
                )}
                {#if groupNames.length > 0}
                  <div class="flex flex-wrap gap-1">
                    {#each groupNames as group (group)}
                      <button
                        type="button"
                        class="mynx-chip {(job.samples ?? []).includes(group)
                          ? 'border-accent bg-accent/10 text-accent'
                          : ''}"
                        onclick={() => toggleJobSample(ji, group)}
                      >
                        {group}
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            </details>
          {/each}
        </div>
      </div>
    {:else if activeFigure === "style"}
      <div class="flex items-center gap-2 border-b border-separator px-3 py-2">
        <IconPalette size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
        <span class="text-callout font-semibold">{t("rnaseq.heatmapStyle")}</span>
      </div>
      <div class="flex max-h-[540px] flex-col gap-3 overflow-y-auto p-3">
        <div class="grid grid-cols-2 gap-2">
          <label class="flex flex-col gap-1">
            <span class="flex items-center gap-1 text-footnote text-text-secondary">
              <span>{t("rnaseq.transform")}</span>
              <InfoTip text={t("rnaseq.tipTransform")} />
            </span>
            <select
              class="mynx-input"
              value={cfg.heatmap.transform}
              onchange={(e) =>
                (cfg.heatmap.transform = e.currentTarget.value as typeof cfg.heatmap.transform)}
            >
              <option value="vst">VST</option>
              <option value="logcpm">log-CPM</option>
            </select>
          </label>
          <label class="flex flex-col gap-1">
            <span class="flex items-center gap-1 text-footnote text-text-secondary">
              <span>{t("rnaseq.scale")}</span>
              <InfoTip text={t("rnaseq.tipScale")} />
            </span>
            <select
              class="mynx-input"
              value={cfg.heatmap.scale}
              onchange={(e) => (cfg.heatmap.scale = e.currentTarget.value as typeof cfg.heatmap.scale)}
            >
              <option value="row">{t("rnaseq.scaleRow")}</option>
              <option value="none">{t("rnaseq.scaleNone")}</option>
            </select>
          </label>
        </div>

        <label class="flex flex-col gap-1">
          <span class="flex items-center gap-1 text-footnote text-text-secondary">
            <span>{t("rnaseq.palette")}</span>
            <InfoTip text={t("rnaseq.tipHeatPalette")} />
          </span>
          <select
            class="mynx-input"
            value={cfg.heatmap.palette}
            onchange={(e) => (cfg.heatmap.palette = e.currentTarget.value)}
          >
            {#each HEAT_PALETTES as palette (palette)}
              <option value={palette}>{palette}</option>
            {/each}
          </select>
          {@render paletteSwatch(cfg.heatmap.palette)}
        </label>

        <div class="grid grid-cols-2 gap-2">
          <label class="flex flex-col gap-1">
            <span class="flex items-center gap-1 text-footnote text-text-secondary">
              <span>{t("rnaseq.zlim")}</span>
              <InfoTip text={t("rnaseq.tipZlim")} />
            </span>
            <input
              type="number"
              class="mynx-input mynx-num"
              min="0.5"
              step="0.5"
              value={cfg.heatmap.zlim}
              oninput={(e) => (cfg.heatmap.zlim = num(e.currentTarget.value, cfg.heatmap.zlim))}
            />
          </label>
          <label class="flex flex-col gap-1">
            <span class="flex items-center gap-1 text-footnote text-text-secondary">
              <span>{t("rnaseq.heatmapDpi")}</span>
              <InfoTip text={t("rnaseq.tipHeatmapDpi")} />
            </span>
            <input
              type="number"
              class="mynx-input mynx-num"
              min="72"
              step="50"
              value={cfg.heatmap.dpi}
              oninput={(e) => (cfg.heatmap.dpi = num(e.currentTarget.value, cfg.heatmap.dpi))}
            />
          </label>
        </div>

        {@render toggleRow(
          cfg.heatmap.reverse_palette,
          (next) => (cfg.heatmap.reverse_palette = next),
          t("rnaseq.reversePalette"),
          t("rnaseq.tipReversePalette"),
        )}
        {@render toggleRow(
          cfg.heatmap.cluster_rows,
          (next) => (cfg.heatmap.cluster_rows = next),
          t("rnaseq.clusterGeneRows"),
          t("rnaseq.tipClusterRows"),
        )}
        {@render toggleRow(
          cfg.heatmap.cluster_columns,
          (next) => (cfg.heatmap.cluster_columns = next),
          t("rnaseq.clusterSampleCols"),
          t("rnaseq.tipClusterCols"),
        )}

        <details class="border-t border-separator pt-2">
          <summary class="cursor-pointer text-footnote font-semibold text-text-secondary">
            {t("rnaseq.advancedHeatmapStyle")}
          </summary>
          <div class="mt-2.5 flex flex-col gap-2.5">
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.groupPalette")}</span>
              <select
                class="mynx-input"
                value={cfg.heatmap.group_palette}
                onchange={(e) => (cfg.heatmap.group_palette = e.currentTarget.value)}
              >
                {#each DISCRETE_PALETTES as palette (palette)}
                  <option value={palette}>{palette}</option>
                {/each}
              </select>
              {@render paletteSwatch(cfg.heatmap.group_palette)}
            </label>
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.clusterPalette")}</span>
              <select
                class="mynx-input"
                value={cfg.heatmap.gene_group_palette}
                onchange={(e) => (cfg.heatmap.gene_group_palette = e.currentTarget.value)}
              >
                {#each DISCRETE_PALETTES as palette (palette)}
                  <option value={palette}>{palette}</option>
                {/each}
              </select>
              {@render paletteSwatch(cfg.heatmap.gene_group_palette)}
            </label>
            <div class="grid grid-cols-2 gap-2">
              <label class="flex flex-col gap-1">
                <span class="flex items-center gap-1 text-caption2 text-text-secondary">
                  <span>{t("rnaseq.clusterMethod")}</span>
                  <InfoTip text={t("rnaseq.tipClusterMethod")} />
                </span>
                <select
                  class="mynx-input"
                  value={cfg.heatmap.cluster_method}
                  onchange={(e) => (cfg.heatmap.cluster_method = e.currentTarget.value)}
                >
                  {#each CLUSTER_METHODS as method (method)}
                    <option value={method}>{method}</option>
                  {/each}
                </select>
              </label>
              <label class="flex flex-col gap-1">
                <span class="flex items-center gap-1 text-caption2 text-text-secondary">
                  <span>{t("rnaseq.rowDistance")}</span>
                  <InfoTip text={t("rnaseq.tipRowDistance")} />
                </span>
                <select
                  class="mynx-input"
                  value={cfg.heatmap.row_distance}
                  onchange={(e) => (cfg.heatmap.row_distance = e.currentTarget.value)}
                >
                  {#each ROW_DISTANCES as d (d)}
                    <option value={d}>{d}</option>
                  {/each}
                </select>
              </label>
              <label class="flex flex-col gap-1">
                <span class="flex items-center gap-1 text-caption2 text-text-secondary">
                  <span>{t("rnaseq.columnDistance")}</span>
                  <InfoTip text={t("rnaseq.tipColDistance")} />
                </span>
                <select
                  class="mynx-input"
                  value={cfg.heatmap.column_distance}
                  onchange={(e) => (cfg.heatmap.column_distance = e.currentTarget.value)}
                >
                  {#each COLUMN_DISTANCES as d (d)}
                    <option value={d}>{d}</option>
                  {/each}
                </select>
              </label>
              <label class="flex flex-col gap-1">
                <span class="text-caption2 text-text-secondary">{t("rnaseq.fontSize")}</span>
                <input
                  type="number"
                  class="mynx-input mynx-num"
                  min="4"
                  step="1"
                  value={cfg.heatmap.font_size}
                  oninput={(e) =>
                    (cfg.heatmap.font_size = num(e.currentTarget.value, cfg.heatmap.font_size))}
                />
              </label>
              <label class="flex flex-col gap-1">
                <span class="text-caption2 text-text-secondary">{t("rnaseq.columnNamesRot")}</span>
                <input
                  type="number"
                  class="mynx-input mynx-num"
                  min="0"
                  max="90"
                  step="45"
                  value={cfg.heatmap.column_names_rot}
                  oninput={(e) =>
                    (cfg.heatmap.column_names_rot = num(
                      e.currentTarget.value,
                      cfg.heatmap.column_names_rot,
                    ))}
                />
              </label>
              <label class="flex flex-col gap-1">
                <span class="text-caption2 text-text-secondary">{t("rnaseq.columnNamesSide")}</span>
                <select
                  class="mynx-input"
                  value={cfg.heatmap.column_names_side}
                  onchange={(e) =>
                    (cfg.heatmap.column_names_side = e.currentTarget
                      .value as typeof cfg.heatmap.column_names_side)}
                >
                  <option value="top">{t("rnaseq.sideTop")}</option>
                  <option value="bottom">{t("rnaseq.sideBottom")}</option>
                </select>
              </label>
            </div>
            {@render toggleRow(
              cfg.heatmap.row_names_italic,
              (next) => (cfg.heatmap.row_names_italic = next),
              t("rnaseq.italicGenes"),
              t("rnaseq.tipItalicGenes"),
            )}
            {@render toggleRow(
              cfg.heatmap.show_row_names !== false,
              (next) => (cfg.heatmap.show_row_names = next),
              t("rnaseq.showGeneNames"),
            )}
            {@render toggleRow(
              cfg.heatmap.show_column_names,
              (next) => (cfg.heatmap.show_column_names = next),
              t("rnaseq.showSampleNames"),
            )}
            {#if regimeInfo.showReplicateControls && hasBatch}
              {@render toggleRow(
                cfg.heatmap.show_batch,
                (next) => (cfg.heatmap.show_batch = next),
                t("rnaseq.showBatchAnnotation"),
                t("rnaseq.tipShowBatch"),
              )}
            {/if}
          </div>
        </details>
      </div>
    {:else if activeFigure === "pca"}
      <div class="flex items-center gap-2 border-b border-separator px-3 py-2">
        <IconChartDots size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
        <span class="text-callout font-semibold">{t("rnaseq.pcaTitle")}</span>
        <button
          type="button"
          class="mynx-btn ml-auto h-6 px-2 text-caption2"
          onclick={() => updateConfig((d) => d.plots.pca.push(makePcaJob(d.plots.pca.length + 1)))}
        >
          <IconPlus size={11} stroke={1.75} aria-hidden="true" />
          {t("rnaseq.addFigure")}
        </button>
      </div>
      <div class="flex max-h-[540px] flex-col gap-2.5 overflow-y-auto p-3">
        {#each cfg.plots.pca as job, pi (pi)}
          <details class="rounded-lg border border-separator p-2.5" open={pi === 0}>
            <summary class="flex cursor-pointer items-center gap-2 text-callout font-medium">
              <span class="mynx-truncate flex-1">{job.name}</span>
              {#if cfg.plots.pca.length > 1}
                <button
                  type="button"
                  class="mynx-btn mynx-btn-danger h-6 w-6 p-0"
                  aria-label={t("rnaseq.removeFigure")}
                  onclick={() => updateConfig((d) => d.plots.pca.splice(pi, 1))}
                >
                  <IconTrash size={11} stroke={1.75} aria-hidden="true" />
                </button>
              {/if}
            </summary>
            <div class="mt-2.5 flex flex-col gap-2">
              <div class="grid grid-cols-2 gap-2">
                <label class="flex flex-col gap-1">
                  <span class="text-caption2 text-text-secondary">{t("rnaseq.outputName")}</span>
                  <input
                    type="text"
                    class="mynx-input h-7"
                    value={job.name}
                    oninput={(e) =>
                      (cfg.plots.pca[pi].name =
                        e.currentTarget.value.replace(/[^A-Za-z0-9_.-]+/g, "_") || `PCA_${pi + 1}`)}
                  />
                </label>
                <label class="flex flex-col gap-1">
                  <span class="flex items-center gap-1 text-caption2 text-text-secondary">
                    <span>{t("rnaseq.pcaNtop")}</span>
                    <InfoTip text={t("rnaseq.tipPcaNtop")} />
                  </span>
                  <input
                    type="number"
                    class="mynx-input mynx-num h-7"
                    min="10"
                    step="50"
                    value={job.ntop}
                    oninput={(e) =>
                      (cfg.plots.pca[pi].ntop = Math.round(num(e.currentTarget.value, job.ntop)))}
                  />
                </label>
                <label class="flex flex-col gap-1">
                  <span class="flex items-center gap-1 text-caption2 text-text-secondary">
                    <span>{t("rnaseq.pcaX")}</span>
                    <InfoTip text={t("rnaseq.tipPcaAxes")} />
                  </span>
                  <input
                    type="number"
                    class="mynx-input mynx-num h-7"
                    min="1"
                    step="1"
                    value={job.pcs[0]}
                    oninput={(e) =>
                      (cfg.plots.pca[pi].pcs = [
                        Math.round(num(e.currentTarget.value, job.pcs[0])),
                        job.pcs[1],
                      ])}
                  />
                </label>
                <label class="flex flex-col gap-1">
                  <span class="text-caption2 text-text-secondary">{t("rnaseq.pcaY")}</span>
                  <input
                    type="number"
                    class="mynx-input mynx-num h-7"
                    min="1"
                    step="1"
                    value={job.pcs[1]}
                    oninput={(e) =>
                      (cfg.plots.pca[pi].pcs = [
                        job.pcs[0],
                        Math.round(num(e.currentTarget.value, job.pcs[1])),
                      ])}
                  />
                </label>
                <label class="flex flex-col gap-1">
                  <span class="text-caption2 text-text-secondary">{t("rnaseq.widthMm")}</span>
                  <input
                    type="number"
                    class="mynx-input mynx-num h-7"
                    min="40"
                    step="5"
                    value={job.width_mm}
                    oninput={(e) =>
                      (cfg.plots.pca[pi].width_mm = num(e.currentTarget.value, job.width_mm))}
                  />
                </label>
                <label class="flex flex-col gap-1">
                  <span class="text-caption2 text-text-secondary">{t("rnaseq.heightMm")}</span>
                  <input
                    type="number"
                    class="mynx-input mynx-num h-7"
                    min="40"
                    step="5"
                    value={job.height_mm}
                    oninput={(e) =>
                      (cfg.plots.pca[pi].height_mm = num(e.currentTarget.value, job.height_mm))}
                  />
                </label>
              </div>
              <label class="flex flex-col gap-1">
                <span class="text-caption2 text-text-secondary">{t("rnaseq.legendPos")}</span>
                <select
                  class="mynx-input h-7"
                  value={job.legend_pos}
                  onchange={(e) => (cfg.plots.pca[pi].legend_pos = e.currentTarget.value as LegendPos)}
                >
                  {#each LEGEND_POSITIONS as pos (pos)}
                    <option value={pos}>
                      {t(`rnaseq.legend${pos.charAt(0).toUpperCase()}${pos.slice(1)}`)}
                    </option>
                  {/each}
                </select>
              </label>
              {@render toggleRow(
                job.label_samples,
                (next) => (cfg.plots.pca[pi].label_samples = next),
                t("rnaseq.labelSamples"),
                t("rnaseq.tipLabelSamples"),
              )}
              {#if regimeInfo.canDrawEllipse}
                {@render toggleRow(
                  job.ellipse,
                  (next) => (cfg.plots.pca[pi].ellipse = next),
                  t("rnaseq.ellipse"),
                  t("rnaseq.tipEllipse"),
                )}
              {/if}
              {@render toggleRow(
                job.square_panel,
                (next) => (cfg.plots.pca[pi].square_panel = next),
                t("rnaseq.pcaSquare"),
                t("rnaseq.tipSquarePanel"),
              )}
            </div>
          </details>
        {/each}
      </div>
    {:else if activeFigure === "volcano"}
      <div class="flex items-center gap-2 border-b border-separator px-3 py-2">
        <IconChartHistogram size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
        <span class="text-callout font-semibold">{t("rnaseq.volcanoTitle")}</span>
      </div>
      <div class="flex flex-col gap-3 p-3">
        <div class="grid grid-cols-2 gap-2">
          <label class="flex flex-col gap-1">
            <span class="flex items-center gap-1 text-footnote text-text-secondary">
              <span>{t("rnaseq.volcanoLabelTop")}</span>
              <InfoTip text={t("rnaseq.tipVolcanoLabelTop")} />
            </span>
            <input
              type="number"
              class="mynx-input mynx-num"
              min="0"
              step="1"
              value={cfg.plots.volcano.label_top}
              oninput={(e) =>
                (cfg.plots.volcano.label_top = Math.round(
                  num(e.currentTarget.value, cfg.plots.volcano.label_top),
                ))}
            />
          </label>
          <label class="flex flex-col gap-1">
            <span class="flex items-center gap-1 text-footnote text-text-secondary">
              <span>{t("rnaseq.pointSize")}</span>
              <InfoTip text={t("rnaseq.tipVolcanoPointSize")} />
            </span>
            <input
              type="number"
              class="mynx-input mynx-num"
              min="0.1"
              step="0.1"
              value={cfg.plots.volcano.point_size}
              oninput={(e) =>
                (cfg.plots.volcano.point_size = num(
                  e.currentTarget.value,
                  cfg.plots.volcano.point_size,
                ))}
            />
          </label>
          <label class="flex flex-col gap-1">
            <span class="text-footnote text-text-secondary">{t("rnaseq.widthMm")}</span>
            <input
              type="number"
              class="mynx-input mynx-num"
              min="40"
              step="5"
              value={cfg.plots.volcano.width_mm}
              oninput={(e) =>
                (cfg.plots.volcano.width_mm = num(
                  e.currentTarget.value,
                  cfg.plots.volcano.width_mm,
                ))}
            />
          </label>
          <label class="flex flex-col gap-1">
            <span class="text-footnote text-text-secondary">{t("rnaseq.heightMm")}</span>
            <input
              type="number"
              class="mynx-input mynx-num"
              min="40"
              step="5"
              value={cfg.plots.volcano.height_mm}
              oninput={(e) =>
                (cfg.plots.volcano.height_mm = num(
                  e.currentTarget.value,
                  cfg.plots.volcano.height_mm,
                ))}
            />
          </label>
        </div>
        <label class="flex flex-col gap-1">
          <span class="text-footnote text-text-secondary">{t("rnaseq.legendPos")}</span>
          <select
            class="mynx-input"
            value={cfg.plots.volcano.legend_pos}
            onchange={(e) =>
              (cfg.plots.volcano.legend_pos = e.currentTarget.value as LegendPos)}
          >
            {#each LEGEND_POSITIONS as pos (pos)}
              <option value={pos}>
                {t(`rnaseq.legend${pos.charAt(0).toUpperCase()}${pos.slice(1)}`)}
              </option>
            {/each}
          </select>
        </label>
        {@render toggleRow(
          cfg.plots.volcano.show_subtitle,
          (next) => (cfg.plots.volcano.show_subtitle = next),
          t("rnaseq.showSubtitle"),
          t("rnaseq.tipShowSubtitle"),
        )}
        <p class="text-caption2 text-text-secondary">{t("rnaseq.volcanoColorsHint")}</p>
      </div>
    {:else}
      <div class="flex items-center gap-2 border-b border-separator px-3 py-2">
        <IconChartHistogram size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
        <span class="text-callout font-semibold">{t("rnaseq.figQc")}</span>
        {#if regimeInfo.regime !== "none"}
          <span
            class="mynx-badge ml-auto {regimeInfo.regime === 'all_replicate'
              ? 'mynx-badge-success'
              : regimeInfo.regime === 'all_noreplicate'
                ? 'mynx-badge-queued'
                : 'mynx-badge-running'}"
          >
            {regimeInfo.regime === "all_replicate"
              ? t("rnaseq.regimeAllReplicateShort")
              : regimeInfo.regime === "all_noreplicate"
                ? t("rnaseq.regimeAllNoReplicateShort")
                : t("rnaseq.regimeMixedShort")}
          </span>
        {/if}
      </div>
      <div class="flex max-h-[540px] flex-col gap-2.5 overflow-y-auto p-3">
        <span class="text-caption2 font-semibold text-text-secondary">
          {t("rnaseq.plotsSharedSection")}
        </span>
        {#each ADDITIONAL_BOOLEAN_KEYS as key (key)}
          {@render toggleRow(
            Boolean(cfg.plots.additional[key]),
            (next) => (cfg.plots.additional[key] = next),
            t(ADDITIONAL_BOOLEAN_LABEL_KEYS[key]),
            t(`rnaseq.tipAdd_${key}`),
          )}
        {/each}

        {#if regimeInfo.showReplicateControls}
          <div class="flex flex-col gap-2 border-t border-separator pt-2.5">
            <div class="flex items-center justify-between gap-2">
              <span class="text-caption2 font-semibold text-accent">
                {t("rnaseq.plotsReplicateOnlySection")}
              </span>
              <span class="mynx-badge mynx-badge-success">n ≥ 2</span>
            </div>
            {#each REPLICATE_ONLY_PLOT_KEYS as rkey (rkey)}
              {@render toggleRow(
                Boolean(cfg.plots.additional[rkey]),
                (next) => (cfg.plots.additional[rkey] = next),
                t(REPLICATE_ONLY_PLOT_LABEL_KEYS[rkey]),
                t(`rnaseq.tipAdd_${rkey}`),
              )}
            {/each}
          </div>
        {:else}
          <p class="rounded-lg bg-warning/10 px-2.5 py-2 text-caption2 text-warning">
            {t("rnaseq.plotsNoRepHiddenHint")}
          </p>
        {/if}
        <div class="grid grid-cols-3 gap-2 border-t border-separator pt-2.5">
          <label class="flex flex-col gap-1">
            <span class="flex items-center gap-1 text-caption2 text-text-secondary">
              <span>{t("rnaseq.addTopN")}</span>
              <InfoTip text={t("rnaseq.tipAddTopN")} />
            </span>
            <input
              type="number"
              class="mynx-input mynx-num h-7"
              min="1"
              step="1"
              value={cfg.plots.additional.top_n}
              oninput={(e) =>
                (cfg.plots.additional.top_n = Math.round(
                  num(e.currentTarget.value, cfg.plots.additional.top_n),
                ))}
            />
          </label>
          <label class="flex flex-col gap-1">
            <span class="text-caption2 text-text-secondary">{t("rnaseq.qcWidth")}</span>
            <input
              type="number"
              class="mynx-input mynx-num h-7"
              min="50"
              step="5"
              value={cfg.plots.additional.width_mm}
              oninput={(e) =>
                (cfg.plots.additional.width_mm = num(
                  e.currentTarget.value,
                  cfg.plots.additional.width_mm,
                ))}
            />
          </label>
          <label class="flex flex-col gap-1">
            <span class="text-caption2 text-text-secondary">{t("rnaseq.qcHeight")}</span>
            <input
              type="number"
              class="mynx-input mynx-num h-7"
              min="40"
              step="5"
              value={cfg.plots.additional.height_mm}
              oninput={(e) =>
                (cfg.plots.additional.height_mm = num(
                  e.currentTarget.value,
                  cfg.plots.additional.height_mm,
                ))}
            />
          </label>
        </div>
        <label class="flex flex-col gap-1">
          <span class="flex items-center gap-1 text-footnote text-text-secondary">
            <span>{t("rnaseq.targetGenes")} ({cfg.plots.additional.genes.length})</span>
            <InfoTip text={t("rnaseq.tipTargetGenes")} />
          </span>
          <textarea
            class="mynx-input mynx-mono min-h-[70px] text-footnote"
            rows={3}
            placeholder="TP53, ACTB…"
            value={cfg.plots.additional.genes.join("\n")}
            oninput={(e) => (cfg.plots.additional.genes = parseGeneList(e.currentTarget.value))}
          ></textarea>
        </label>
      </div>
    {/if}
  </aside>

  <!-- ── Bottom Full-Width Next-Step Guidance Bar ─────────────────────── -->
  <section class="mynx-card col-span-full flex flex-wrap items-center justify-between gap-2.5 px-3 py-2.5">
    <div class="flex min-w-0 flex-wrap items-center gap-2 text-footnote">
      <button type="button" class="mynx-btn" onclick={() => goStep(rnaseq.hasResult ? "results" : "design")}>
        <IconArrowLeft size={13} stroke={1.8} aria-hidden="true" />
        <span>{rnaseq.hasResult ? t("rnaseq.prevBtnResults") : t("rnaseq.prevBtnDesign")}</span>
      </button>
      <span class="text-text-secondary">
        {rnaseq.hasResult ? t("rnaseq.nextHintPlotsDone") : t("rnaseq.nextHintPlotsPreconfig")}
      </span>
    </div>
    <div class="ml-auto flex flex-wrap items-center gap-1.5">
      {#if !rnaseq.hasResult}
        <button type="button" class="mynx-btn mynx-btn-primary" onclick={() => goStep("design")}>
          <span>{t("rnaseq.nextBtnBackToRun")}</span>
          <IconArrowRight size={13} stroke={1.8} aria-hidden="true" />
        </button>
      {:else}
        <button type="button" class="mynx-btn" onclick={() => goStep("results")}>
          <span>{t("rnaseq.viewInResults")}</span>
        </button>
        <button type="button" class="mynx-btn mynx-btn-primary" onclick={() => goStep("enrich")}>
          <span>{t("rnaseq.nextBtnEnrich")}</span>
          <IconArrowRight size={13} stroke={1.8} aria-hidden="true" />
        </button>
      {/if}
    </div>
  </section>
</div>
