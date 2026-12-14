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
  import type { HeatmapMatrixData } from "../../lib/contracts/generated/rnaseq/HeatmapMatrixData.js";
  import type { LegendPos } from "../../lib/contracts/generated/rnaseq/LegendPos.js";
  import type { PcaJob } from "../../lib/contracts/generated/rnaseq/PcaJob.js";
  import type { PcaPlotData } from "../../lib/contracts/generated/rnaseq/PcaPlotData.js";
  import type { SelectedHeatmapJob } from "../../lib/contracts/generated/rnaseq/SelectedHeatmapJob.js";
  import type { Side } from "../../lib/contracts/generated/rnaseq/Side.js";
  import type { VolcanoLabelMode } from "../../lib/contracts/generated/rnaseq/VolcanoLabelMode.js";
  import InteractiveFigureCanvas from "./InteractiveFigureCanvas.svelte";
  import { resultFileUrl, rnaseqReadHeatmapData, rnaseqReadPcaData } from "./client.js";
  import {
    ADDITIONAL_BOOLEAN_LABEL_KEYS,
    ADVANCED_ADDITIONAL_KEYS,
    DISCRETE_PALETTES,
    EXPORT_FORMATS,
    HEAT_PALETTES,
    PALETTE_SWATCHES,
    RECOMMENDED_ADDITIONAL_KEYS,
    REPLICATE_ONLY_PLOT_KEYS,
    REPLICATE_ONLY_PLOT_LABEL_KEYS,
    VOLCANO_COLOR_PRESETS,
    VOLCANO_DEFAULT_COLORS,
    parseGeneList,
    replicationRegimeOf,
  } from "./model.js";
  import {
    applyAdditionalPlotPreset,
    goStep,
    loadDemoGeneSets,
    rnaseq,
    startRun,
    updateConfig,
    type StudioFigureKind,
  } from "./state.svelte";

  let { embedded = false }: { embedded?: boolean } = $props();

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

  const activeFigure = $derived(rnaseq.studioFigure);
  const hasDeResult = $derived(rnaseq.hasResult && rnaseq.deSummary.length > 0);
  const supportsInteractive = $derived(
    activeFigure === "pca" || activeFigure === "selected" || activeFigure === "overall",
  );
  let previewMode = $state<"interactive" | "image">("interactive");
  let inspectorTab = $state<"figure" | "global">("figure");
  let previewFileIdx = $state(0);
  let interactiveLoading = $state(false);
  let interactiveLoadFailed = $state(false);
  let interactiveReloadKey = $state(0);
  let pcaInteractive = $state<PcaPlotData | null>(null);
  let heatmapInteractive = $state<HeatmapMatrixData | null>(null);

  function setActiveFigure(next: StudioFigureKind): void {
    rnaseq.studioFigure = next;
    inspectorTab = "figure";
  }

  $effect(() => {
    const dir = rnaseq.resultDir;
    const rev = rnaseq.resultRevision;
    const fig = activeFigure;
    const mode = previewMode;
    const reloadKey = interactiveReloadKey;
    void rev;
    void reloadKey;
    if (!dir || !hasDeResult || mode !== "interactive") {
      pcaInteractive = null;
      heatmapInteractive = null;
      interactiveLoading = false;
      interactiveLoadFailed = false;
      return;
    }
    if (fig === "pca") {
      const jobName = cfg.plots.pca.find((j) => j.enabled !== false)?.name || "PCA_selected";
      let cancelled = false;
      interactiveLoading = true;
      interactiveLoadFailed = false;
      void rnaseqReadPcaData(dir, jobName)
        .then((d) => {
          if (!cancelled) pcaInteractive = d;
        })
        .catch(() => {
          if (!cancelled) {
            pcaInteractive = null;
            interactiveLoadFailed = true;
          }
        })
        .finally(() => {
          if (!cancelled) interactiveLoading = false;
        });
      return () => {
        cancelled = true;
      };
    }
    if (fig === "selected" || fig === "overall") {
      const stem =
        fig === "overall"
          ? `heatmap_${cfg.overall_heatmap.name || "overall"}`
          : `heatmap_${cfg.selected_heatmaps.find((j) => j.enabled !== false)?.name || "gene_clusters"}`;
      const maxRows = fig === "overall" ? 60 : 120;
      let cancelled = false;
      heatmapInteractive = null;
      interactiveLoading = true;
      interactiveLoadFailed = false;
      void rnaseqReadHeatmapData(dir, stem, maxRows)
        .then((d) => {
          if (!cancelled) heatmapInteractive = d;
        })
        .catch(() => {
          if (!cancelled) {
            heatmapInteractive = null;
            interactiveLoadFailed = true;
          }
        })
        .finally(() => {
          if (!cancelled) interactiveLoading = false;
        });
      return () => {
        cancelled = true;
      };
    }
  });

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

  function optNum(raw: string): number | null {
    const trimmed = raw.trim();
    if (!trimmed) return null;
    const value = Number(trimmed);
    return Number.isFinite(value) && value > 0 ? value : null;
  }

  function num(raw: string, fallback: number, min = 0, max = Number.POSITIVE_INFINITY): number {
    if (raw.trim() === "") return fallback;
    const value = Number(raw);
    if (!Number.isFinite(value)) return fallback;
    return Math.min(max, Math.max(min, value));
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
        cell_border_color: null,
        show_cell_values: null,
        show_row_title: false,
        width: 4.5,
        height: null,
        legend_pos: null,
        cluster_bar_side: null,
      },
    };
  }

  function makePcaJob(index: number): PcaJob {
    return {
      name: index === 1 ? "PCA_selected" : `PCA_${index}`,
      title: null,
      enabled: true,
      samples: null,
      palette: null,
      ntop: 500,
      pcs: [1, 2],
      scale_pca: false,
      point_size: 2.2,
      point_alpha: 0.95,
      shape_by: "none",
      label_samples: true,
      label_size: null,
      ellipse: false,
      ellipse_level: 0.95,
      ellipse_fill: false,
      show_zero_lines: true,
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
      if (!text || text.toLowerCase() === "all") {
        draft.overall_heatmap.top_n = "all";
      } else {
        const parsed = Math.round(Number(text));
        draft.overall_heatmap.top_n = Number.isFinite(parsed) && parsed >= 1 ? parsed : 1;
      }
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

  function toggleOverallSample(group: string): void {
    updateConfig((draft) => {
      const current = draft.overall_heatmap.samples ?? [];
      const next = current.includes(group)
        ? current.filter((item) => item !== group)
        : [...current, group];
      draft.overall_heatmap.samples = next.length > 0 ? next : null;
    });
  }

  function togglePcaSample(jobIndex: number, group: string): void {
    updateConfig((draft) => {
      const job = draft.plots.pca[jobIndex];
      if (!job) return;
      const current = job.samples ?? [];
      const next = current.includes(group)
        ? current.filter((item) => item !== group)
        : [...current, group];
      job.samples = next.length > 0 ? next : null;
    });
  }

  function toggleVolcanoComparison(name: string): void {
    updateConfig((draft) => {
      const current = draft.plots.volcano.comparisons ?? [];
      const next = current.includes(name)
        ? current.filter((item) => item !== name)
        : [...current, name];
      draft.plots.volcano.comparisons = next.length > 0 ? next : null;
    });
  }

  function effectiveVolcanoLabelMode(): VolcanoLabelMode {
    return cfg.plots.volcano.label_mode ?? "both";
  }

  function setVolcanoLabelGenes(raw: string): void {
    updateConfig((draft) => {
      const list = parseGeneList(raw);
      draft.plots.volcano.label_genes = list.length > 0 ? list : null;
      if (list.length > 0 && (!draft.plots.volcano.label_mode || draft.plots.volcano.label_mode === "auto")) {
        draft.plots.volcano.label_mode = "both";
      }
    });
  }

  function activeSingleRunLabel(): string {
    switch (activeFigure) {
      case "overall":
        return t("rnaseq.runOnlyOverall");
      case "selected":
        return t("rnaseq.runOnlySelectedHm");
      case "pca":
        return t("rnaseq.runOnlyPca");
      case "volcano":
        return t("rnaseq.runOnlyVolcano");
      default:
        return t("rnaseq.runOnlyQc");
    }
  }

  async function runActiveGroup(): Promise<void> {
    if (!hasDeResult) {
      pushToast("info", t("rnaseq.needDeBeforePlotsTitle"));
      goStep("design");
      return;
    }
    const target = activeFigure;
    if (target === "overall") {
      await startRun(["heatmap"], (draft) => {
        draft.overall_heatmap.enabled = true;
        for (const job of draft.selected_heatmaps) job.enabled = false;
      });
    } else if (target === "selected") {
      await startRun(["heatmap"], (draft) => {
        draft.overall_heatmap.enabled = false;
        if (draft.selected_heatmaps.length === 0) {
          draft.selected_heatmaps.push(makeSelectedJob(1));
        }
        for (const job of draft.selected_heatmaps) job.enabled = true;
      });
    } else if (target === "pca") {
      await startRun(["plots"], (draft) => {
        if (draft.plots.pca.length === 0) {
          draft.plots.pca.push(makePcaJob(1));
        }
        for (const job of draft.plots.pca) job.enabled = true;
        draft.plots.volcano.enabled = false;
        draft.plots.additional.enabled = false;
      });
    } else if (target === "volcano") {
      await startRun(["plots"], (draft) => {
        for (const job of draft.plots.pca) job.enabled = false;
        draft.plots.volcano.enabled = true;
        draft.plots.additional.enabled = false;
      });
    } else {
      await startRun(["plots"], (draft) => {
        for (const job of draft.plots.pca) job.enabled = false;
        draft.plots.volcano.enabled = false;
        draft.plots.additional.enabled = true;
      });
    }
  }

  async function runAllFigures(): Promise<void> {
    if (!hasDeResult) {
      pushToast("info", t("rnaseq.needDeBeforePlotsTitle"));
      goStep("design");
      return;
    }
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

{#snippet heatmapStyleDetails()}
  <details class="border-t border-separator pt-2.5">
    <summary class="cursor-pointer text-footnote font-semibold text-text-secondary hover:text-text">
      {t("rnaseq.heatmapStyle")}
    </summary>
    <div class="mt-2.5 flex flex-col gap-2.5">
      <div class="grid grid-cols-2 gap-2">
        <label class="flex flex-col gap-1">
          <span class="flex items-center gap-1 text-caption2 text-text-secondary">
            <span>{t("rnaseq.transform")}</span>
            <InfoTip text={t("rnaseq.tipTransform")} />
          </span>
          <select
            class="mynx-input h-7"
            value={cfg.heatmap.transform}
            onchange={(e) =>
              (cfg.heatmap.transform = e.currentTarget.value as typeof cfg.heatmap.transform)}
          >
            <option value="vst">VST</option>
            <option value="rlog">rlog</option>
            <option value="logcpm">log-CPM</option>
          </select>
        </label>
        <label class="flex flex-col gap-1">
          <span class="flex items-center gap-1 text-caption2 text-text-secondary">
            <span>{t("rnaseq.scale")}</span>
            <InfoTip text={t("rnaseq.tipScale")} />
          </span>
          <select
            class="mynx-input h-7"
            value={cfg.heatmap.scale}
            onchange={(e) => (cfg.heatmap.scale = e.currentTarget.value as typeof cfg.heatmap.scale)}
          >
            <option value="row">{t("rnaseq.scaleRow")}</option>
            <option value="none">{t("rnaseq.scaleNone")}</option>
          </select>
        </label>
      </div>

      <label class="flex flex-col gap-1">
        <span class="flex items-center gap-1 text-caption2 text-text-secondary">
          <span>{t("rnaseq.palette")}</span>
          <InfoTip text={t("rnaseq.tipHeatPalette")} />
        </span>
        <select
          class="mynx-input h-7"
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
          <span class="flex items-center gap-1 text-caption2 text-text-secondary">
            <span>{t("rnaseq.zlim")}</span>
            <InfoTip text={t("rnaseq.tipZlim")} />
          </span>
          <input
            type="number"
            class="mynx-input mynx-num h-7"
            min="0.5"
            step="0.5"
            value={cfg.heatmap.zlim}
            oninput={(e) => (cfg.heatmap.zlim = num(e.currentTarget.value, cfg.heatmap.zlim))}
          />
        </label>
        <label class="flex flex-col gap-1">
          <span class="flex items-center gap-1 text-caption2 text-text-secondary">
            <span>{t("rnaseq.heatmapDpi")}</span>
            <InfoTip text={t("rnaseq.tipHeatmapDpi")} />
          </span>
          <input
            type="number"
            class="mynx-input mynx-num h-7"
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
      {@render toggleRow(
        cfg.heatmap.column_split_by_group,
        (next) => (cfg.heatmap.column_split_by_group = next),
        t("rnaseq.columnSplitByGroup"),
        t("rnaseq.tipColumnSplitByGroup"),
      )}
      {@render toggleRow(
        cfg.heatmap.cluster_label_on_bar,
        (next) => (cfg.heatmap.cluster_label_on_bar = next),
        t("rnaseq.clusterLabelOnBar"),
        t("rnaseq.tipClusterLabelOnBar"),
      )}

      <!-- Column label rotation (0° / 45° / 90° + custom) -->
      <div class="flex flex-col gap-1">
        <span class="text-caption2 text-text-secondary">{t("rnaseq.columnNamesRot")}</span>
        <div class="flex items-center gap-1">
          {#each [0, 45, 90] as deg (deg)}
            <button
              type="button"
              class="mynx-chip text-caption2 {cfg.heatmap.column_names_rot === deg
                ? 'border-accent bg-accent/10 text-accent'
                : ''}"
              onclick={() => (cfg.heatmap.column_names_rot = deg)}
            >
              {deg}°
            </button>
          {/each}
          <input
            type="number"
            class="mynx-input mynx-num ml-auto h-7 w-16"
            min="0"
            max="360"
            step="15"
            aria-label={t("rnaseq.columnNamesRot")}
            value={cfg.heatmap.column_names_rot}
            oninput={(e) =>
              (cfg.heatmap.column_names_rot = num(
                e.currentTarget.value,
                cfg.heatmap.column_names_rot,
              ))}
          />
        </div>
      </div>

      <!-- Heatmap Row/Column Typography (size + Bold + Italic) -->
      <div class="flex flex-col gap-1.5 border-t border-separator pt-2">
        <span class="text-caption2 font-semibold text-text-secondary">
          {t("rnaseq.heatmapTypography")}
        </span>
        <div class="flex items-center gap-1.5">
          <span class="w-16 shrink-0 text-caption2 text-text-secondary">{t("rnaseq.rowLabelsShort")}</span>
          <input
            type="number"
            class="mynx-input mynx-num h-7 min-w-0 flex-1"
            min="4"
            max="24"
            step="0.5"
            placeholder={String(cfg.heatmap.font_size)}
            aria-label={t("rnaseq.rowLabelsShort")}
            value={cfg.heatmap.row_names_size ?? ""}
            oninput={(e) => (cfg.heatmap.row_names_size = optNum(e.currentTarget.value))}
          />
          <button
            type="button"
            aria-pressed={cfg.heatmap.row_names_bold}
            aria-label={`${t("rnaseq.rowLabelsShort")} ${t("rnaseq.fontBold")}`}
            title={t("rnaseq.fontBold")}
            class="mynx-btn h-7 w-7 p-0 text-footnote font-bold {cfg.heatmap.row_names_bold
              ? 'mynx-btn-primary'
              : ''}"
            onclick={() => (cfg.heatmap.row_names_bold = !cfg.heatmap.row_names_bold)}
          >
            B
          </button>
          <button
            type="button"
            aria-pressed={cfg.heatmap.row_names_italic}
            aria-label={`${t("rnaseq.rowLabelsShort")} ${t("rnaseq.fontItalic")}`}
            title={t("rnaseq.fontItalic")}
            class="mynx-btn h-7 w-7 p-0 text-footnote italic {cfg.heatmap.row_names_italic
              ? 'mynx-btn-primary'
              : ''}"
            onclick={() => (cfg.heatmap.row_names_italic = !cfg.heatmap.row_names_italic)}
          >
            I
          </button>
        </div>
        <div class="flex items-center gap-1.5">
          <span class="w-16 shrink-0 text-caption2 text-text-secondary">{t("rnaseq.colLabelsShort")}</span>
          <input
            type="number"
            class="mynx-input mynx-num h-7 min-w-0 flex-1"
            min="4"
            max="24"
            step="0.5"
            placeholder={String(cfg.heatmap.font_size)}
            aria-label={t("rnaseq.colLabelsShort")}
            value={cfg.heatmap.column_names_size ?? ""}
            oninput={(e) => (cfg.heatmap.column_names_size = optNum(e.currentTarget.value))}
          />
          <button
            type="button"
            aria-pressed={cfg.heatmap.column_names_bold}
            aria-label={`${t("rnaseq.colLabelsShort")} ${t("rnaseq.fontBold")}`}
            title={t("rnaseq.fontBold")}
            class="mynx-btn h-7 w-7 p-0 text-footnote font-bold {cfg.heatmap.column_names_bold
              ? 'mynx-btn-primary'
              : ''}"
            onclick={() => (cfg.heatmap.column_names_bold = !cfg.heatmap.column_names_bold)}
          >
            B
          </button>
          <button
            type="button"
            aria-pressed={cfg.heatmap.column_names_italic}
            aria-label={`${t("rnaseq.colLabelsShort")} ${t("rnaseq.fontItalic")}`}
            title={t("rnaseq.fontItalic")}
            class="mynx-btn h-7 w-7 p-0 text-footnote italic {cfg.heatmap.column_names_italic
              ? 'mynx-btn-primary'
              : ''}"
            onclick={() => (cfg.heatmap.column_names_italic = !cfg.heatmap.column_names_italic)}
          >
            I
          </button>
        </div>
      </div>

      <details class="border-t border-separator pt-2">
        <summary class="cursor-pointer text-caption2 font-semibold text-text-secondary">
          {t("rnaseq.advancedHeatmapStyle")}
        </summary>
        <div class="mt-2 flex flex-col gap-2">
          <label class="flex flex-col gap-1">
            <span class="text-caption2 text-text-secondary">{t("rnaseq.groupPalette")}</span>
            <select
              class="mynx-input h-7"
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
              class="mynx-input h-7"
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
                class="mynx-input h-7"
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
                class="mynx-input h-7"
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
                class="mynx-input h-7"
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
                class="mynx-input mynx-num h-7"
                min="4"
                step="1"
                value={cfg.heatmap.font_size}
                oninput={(e) =>
                  (cfg.heatmap.font_size = num(e.currentTarget.value, cfg.heatmap.font_size))}
              />
            </label>
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.markerFontSize")}</span>
              <input
                type="number"
                class="mynx-input mynx-num h-7"
                min="4"
                max="20"
                step="0.5"
                value={cfg.heatmap.marker_font_size}
                oninput={(e) =>
                  (cfg.heatmap.marker_font_size = num(
                    e.currentTarget.value,
                    cfg.heatmap.marker_font_size,
                  ))}
              />
            </label>
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.columnNamesSide")}</span>
              <select
                class="mynx-input h-7"
                value={cfg.heatmap.column_names_side}
                onchange={(e) =>
                  (cfg.heatmap.column_names_side = e.currentTarget
                    .value as typeof cfg.heatmap.column_names_side)}
              >
                <option value="top">{t("rnaseq.sideTop")}</option>
                <option value="bottom">{t("rnaseq.sideBottom")}</option>
              </select>
            </label>
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.rowNamesSide")}</span>
              <select
                class="mynx-input h-7"
                value={cfg.heatmap.row_names_side}
                onchange={(e) =>
                  (cfg.heatmap.row_names_side = e.currentTarget
                    .value as typeof cfg.heatmap.row_names_side)}
              >
                <option value="right">{t("rnaseq.legendRight")}</option>
                <option value="left">{t("rnaseq.legendLeft")}</option>
              </select>
            </label>
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.cellBorderColor")}</span>
              <select
                class="mynx-input h-7"
                value={cfg.heatmap.cell_border_color ?? ""}
                onchange={(e) =>
                  (cfg.heatmap.cell_border_color = e.currentTarget.value || null)}
              >
                <option value="">{t("rnaseq.cellBorderNone")}</option>
                <option value="white">{t("rnaseq.cellBorderWhite")}</option>
                <option value="grey85">{t("rnaseq.cellBorderLight")}</option>
                <option value="grey40">{t("rnaseq.cellBorderDark")}</option>
              </select>
            </label>
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.rowTitleRot")}</span>
              <select
                class="mynx-input h-7"
                value={String(cfg.heatmap.row_title_rot)}
                onchange={(e) =>
                  (cfg.heatmap.row_title_rot = num(e.currentTarget.value, cfg.heatmap.row_title_rot))}
              >
                <option value="0">0°</option>
                <option value="90">90°</option>
              </select>
            </label>
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.rowGapMm")}</span>
              <input
                type="number"
                class="mynx-input mynx-num h-7"
                min="0"
                max="10"
                step="0.5"
                value={cfg.heatmap.row_gap_mm}
                oninput={(e) =>
                  (cfg.heatmap.row_gap_mm = num(e.currentTarget.value, cfg.heatmap.row_gap_mm))}
              />
            </label>
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.colGapMm")}</span>
              <input
                type="number"
                class="mynx-input mynx-num h-7"
                min="0"
                max="10"
                step="0.5"
                value={cfg.heatmap.column_gap_mm}
                oninput={(e) =>
                  (cfg.heatmap.column_gap_mm = num(
                    e.currentTarget.value,
                    cfg.heatmap.column_gap_mm,
                  ))}
              />
            </label>
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.groupBarHeight")}</span>
              <input
                type="number"
                class="mynx-input mynx-num h-7"
                min="0.5"
                max="15"
                step="0.5"
                value={cfg.heatmap.group_bar_height}
                oninput={(e) =>
                  (cfg.heatmap.group_bar_height = num(
                    e.currentTarget.value,
                    cfg.heatmap.group_bar_height,
                  ))}
              />
            </label>
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.clusterBarWidth")}</span>
              <input
                type="number"
                class="mynx-input mynx-num h-7"
                min="1"
                max="20"
                step="0.5"
                value={cfg.heatmap.cluster_bar_width}
                oninput={(e) =>
                  (cfg.heatmap.cluster_bar_width = num(
                    e.currentTarget.value,
                    cfg.heatmap.cluster_bar_width,
                  ))}
              />
            </label>
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.heatmapWidthIn")}</span>
              <input
                type="number"
                class="mynx-input mynx-num h-7"
                min="2"
                max="30"
                step="0.5"
                placeholder="auto"
                value={cfg.heatmap.width ?? ""}
                oninput={(e) => (cfg.heatmap.width = optNum(e.currentTarget.value))}
              />
            </label>
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.heatmapHeightIn")}</span>
              <input
                type="number"
                class="mynx-input mynx-num h-7"
                min="2"
                max="40"
                step="0.5"
                placeholder="auto"
                value={cfg.heatmap.height ?? ""}
                oninput={(e) => (cfg.heatmap.height = optNum(e.currentTarget.value))}
              />
            </label>
            <label class="flex flex-col gap-1">
              <span class="flex items-center gap-1 text-caption2 text-text-secondary">
                <span>{t("rnaseq.heatmapRowMm")}</span>
                <InfoTip text={t("rnaseq.tipHeatmapRowMm")} />
              </span>
              <input
                type="number"
                class="mynx-input mynx-num h-7"
                min="0.01"
                max="10"
                step="0.05"
                placeholder="auto"
                value={cfg.heatmap.row_mm ?? ""}
                oninput={(e) => (cfg.heatmap.row_mm = optNum(e.currentTarget.value))}
              />
            </label>
            <label class="flex flex-col gap-1">
              <span class="flex items-center gap-1 text-caption2 text-text-secondary">
                <span>{t("rnaseq.rasterQuality")}</span>
                <InfoTip text={t("rnaseq.tipRasterQuality")} />
              </span>
              <input
                type="number"
                class="mynx-input mynx-num h-7"
                min="1"
                max="5"
                step="1"
                value={cfg.heatmap.raster_quality}
                oninput={(e) =>
                  (cfg.heatmap.raster_quality = Math.max(
                    1,
                    Math.min(5, Math.round(num(e.currentTarget.value, cfg.heatmap.raster_quality))),
                  ))}
              />
            </label>
          </div>
          <label class="flex flex-col gap-1">
            <span class="text-caption2 text-text-secondary">{t("rnaseq.legendTitle")}</span>
            <input
              type="text"
              class="mynx-input h-7"
              placeholder={t("rnaseq.legendTitlePlaceholder")}
              value={cfg.heatmap.legend_title ?? ""}
              oninput={(e) => (cfg.heatmap.legend_title = e.currentTarget.value.trim() || null)}
            />
          </label>
          {@render toggleRow(
            cfg.heatmap.show_row_dend,
            (next) => (cfg.heatmap.show_row_dend = next),
            t("rnaseq.showRowDend"),
          )}
          {@render toggleRow(
            cfg.heatmap.show_column_dend,
            (next) => (cfg.heatmap.show_column_dend = next),
            t("rnaseq.showColDend"),
          )}
          {@render toggleRow(
            cfg.heatmap.border,
            (next) => (cfg.heatmap.border = next),
            t("rnaseq.showClusterBorder"),
          )}
          {@render toggleRow(
            cfg.heatmap.show_cell_values,
            (next) => (cfg.heatmap.show_cell_values = next),
            t("rnaseq.showCellValues"),
            t("rnaseq.tipShowCellValues"),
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
          {@render toggleRow(
            cfg.heatmap.show_title,
            (next) => (cfg.heatmap.show_title = next),
            t("rnaseq.showHeatmapTitle"),
          )}
          {@render toggleRow(
            cfg.heatmap.show_annotation_name,
            (next) => (cfg.heatmap.show_annotation_name = next),
            t("rnaseq.showAnnotationName"),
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
  </details>
{/snippet}

{#snippet globalExportSpecs()}
  <div class="flex max-h-[620px] flex-col gap-3 overflow-y-auto p-3">
    <!-- Batch figure enable queue -->
    <div class="flex flex-col gap-1">
      <div class="mb-1 flex items-center justify-between">
        <span class="text-footnote font-semibold text-text-secondary">
          {t("rnaseq.chooseFigures")}
        </span>
        <span class="mynx-badge mynx-badge-queued mynx-num">{figureCount}/5</span>
      </div>
      {#each [
        { id: "overall", label: t("rnaseq.figOverall"), enabled: overallEnabled, toggle: (v: boolean) => (cfg.overall_heatmap.enabled = v) },
        { id: "selected", label: t("rnaseq.figSelected"), enabled: selectedHmEnabled, toggle: toggleSelectedHeatmaps },
        { id: "pca", label: t("rnaseq.figPca"), enabled: pcaEnabled, toggle: togglePca },
        { id: "volcano", label: t("rnaseq.figVolcano"), enabled: volcanoEnabled, toggle: (v: boolean) => (cfg.plots.volcano.enabled = v) },
        { id: "qc", label: t("rnaseq.figQc"), enabled: qcEnabled, toggle: (v: boolean) => (cfg.plots.additional.enabled = v) },
      ] as item (item.id)}
        <div
          class="flex items-center gap-2 rounded-lg px-2 py-1 transition-colors {activeFigure ===
          item.id
            ? 'bg-selected font-medium text-accent'
            : 'hover:bg-hover'}"
        >
          <button
            type="button"
            class="min-w-0 flex-1 truncate text-left text-footnote"
            onclick={() => setActiveFigure(item.id as StudioFigureKind)}
          >
            {item.label}
          </button>
          <Switch checked={item.enabled} label={item.label} onchange={item.toggle} />
        </div>
      {/each}
    </div>

    <!-- Global Export Specs -->
    <div class="flex flex-col gap-2.5 border-t border-separator pt-3">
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

      <div class="grid grid-cols-2 gap-2">
        <label class="flex flex-col gap-1">
          <span class="flex items-center gap-1 text-caption2 text-text-secondary">
            <span>{t("rnaseq.plotTheme")}</span>
            <InfoTip text={t("rnaseq.tipPlotTheme")} />
          </span>
          <select
            class="mynx-input h-7"
            value={cfg.plots.plot_theme}
            onchange={(e) => (cfg.plots.plot_theme = e.currentTarget.value)}
          >
            <option value="bw">{t("rnaseq.themeBw")}</option>
            <option value="classic">{t("rnaseq.themeClassic")}</option>
            <option value="minimal">{t("rnaseq.themeMinimal")}</option>
            <option value="light">{t("rnaseq.themeLight")}</option>
            <option value="linedraw">{t("rnaseq.themeLinedraw")}</option>
          </select>
        </label>
        <label class="flex flex-col gap-1">
          <span class="text-caption2 text-text-secondary">{t("rnaseq.showGrid")}</span>
          <select
            class="mynx-input h-7"
            value={cfg.plots.show_grid}
            onchange={(e) => (cfg.plots.show_grid = e.currentTarget.value)}
          >
            <option value="major">{t("rnaseq.gridMajor")}</option>
            <option value="both">{t("rnaseq.gridBoth")}</option>
            <option value="none">{t("rnaseq.gridNone")}</option>
          </select>
        </label>
      </div>

      <!-- Global Plot Typography (X/Y Axis Title, Axis Text, Plot Title, Legend) -->
      <details class="border-t border-separator pt-2">
        <summary class="cursor-pointer text-caption2 font-semibold text-text-secondary hover:text-text">
          {t("rnaseq.plotTypographyTitle")}
        </summary>
        <div class="mt-2 flex flex-col gap-1.5">
          <!-- Title -->
          <div class="flex items-center gap-1">
            <span class="w-14 shrink-0 text-caption2 text-text-secondary">{t("rnaseq.typoTitle")}</span>
            <input
              type="number"
              class="mynx-input mynx-num h-6 min-w-0 flex-1 text-footnote"
              min="4"
              max="24"
              step="0.5"
              placeholder="auto"
              aria-label={t("rnaseq.typoTitle")}
              value={cfg.plots.title_size ?? ""}
              oninput={(e) => (cfg.plots.title_size = optNum(e.currentTarget.value))}
            />
            <button
              type="button"
              aria-pressed={cfg.plots.title_bold}
              aria-label={`${t("rnaseq.typoTitle")} ${t("rnaseq.fontBold")}`}
              title={t("rnaseq.fontBold")}
              class="mynx-btn h-6 w-6 p-0 text-caption2 font-bold {cfg.plots.title_bold
                ? 'mynx-btn-primary'
                : ''}"
              onclick={() => (cfg.plots.title_bold = !cfg.plots.title_bold)}
            >
              B
            </button>
            <button
              type="button"
              aria-pressed={cfg.plots.title_italic}
              aria-label={`${t("rnaseq.typoTitle")} ${t("rnaseq.fontItalic")}`}
              title={t("rnaseq.fontItalic")}
              class="mynx-btn h-6 w-6 p-0 text-caption2 italic {cfg.plots.title_italic
                ? 'mynx-btn-primary'
                : ''}"
              onclick={() => (cfg.plots.title_italic = !cfg.plots.title_italic)}
            >
              I
            </button>
          </div>
          <!-- X/Y Axis Title -->
          <div class="flex items-center gap-1">
            <span class="w-14 shrink-0 text-caption2 text-text-secondary">{t("rnaseq.typoAxisTitle")}</span>
            <input
              type="number"
              class="mynx-input mynx-num h-6 min-w-0 flex-1 text-footnote"
              min="4"
              max="24"
              step="0.5"
              placeholder="auto"
              aria-label={t("rnaseq.typoAxisTitle")}
              value={cfg.plots.axis_title_size ?? ""}
              oninput={(e) => (cfg.plots.axis_title_size = optNum(e.currentTarget.value))}
            />
            <button
              type="button"
              aria-pressed={cfg.plots.axis_title_bold}
              aria-label={`${t("rnaseq.typoAxisTitle")} ${t("rnaseq.fontBold")}`}
              title={t("rnaseq.fontBold")}
              class="mynx-btn h-6 w-6 p-0 text-caption2 font-bold {cfg.plots.axis_title_bold
                ? 'mynx-btn-primary'
                : ''}"
              onclick={() => (cfg.plots.axis_title_bold = !cfg.plots.axis_title_bold)}
            >
              B
            </button>
            <button
              type="button"
              aria-pressed={cfg.plots.axis_title_italic}
              aria-label={`${t("rnaseq.typoAxisTitle")} ${t("rnaseq.fontItalic")}`}
              title={t("rnaseq.fontItalic")}
              class="mynx-btn h-6 w-6 p-0 text-caption2 italic {cfg.plots.axis_title_italic
                ? 'mynx-btn-primary'
                : ''}"
              onclick={() => (cfg.plots.axis_title_italic = !cfg.plots.axis_title_italic)}
            >
              I
            </button>
          </div>
          <!-- X/Y Axis Tick Text -->
          <div class="flex items-center gap-1">
            <span class="w-14 shrink-0 text-caption2 text-text-secondary">{t("rnaseq.typoAxisText")}</span>
            <input
              type="number"
              class="mynx-input mynx-num h-6 min-w-0 flex-1 text-footnote"
              min="4"
              max="24"
              step="0.5"
              placeholder="auto"
              aria-label={t("rnaseq.typoAxisText")}
              value={cfg.plots.axis_text_size ?? ""}
              oninput={(e) => (cfg.plots.axis_text_size = optNum(e.currentTarget.value))}
            />
            <button
              type="button"
              aria-pressed={cfg.plots.axis_text_bold}
              aria-label={`${t("rnaseq.typoAxisText")} ${t("rnaseq.fontBold")}`}
              title={t("rnaseq.fontBold")}
              class="mynx-btn h-6 w-6 p-0 text-caption2 font-bold {cfg.plots.axis_text_bold
                ? 'mynx-btn-primary'
                : ''}"
              onclick={() => (cfg.plots.axis_text_bold = !cfg.plots.axis_text_bold)}
            >
              B
            </button>
            <button
              type="button"
              aria-pressed={cfg.plots.axis_text_italic}
              aria-label={`${t("rnaseq.typoAxisText")} ${t("rnaseq.fontItalic")}`}
              title={t("rnaseq.fontItalic")}
              class="mynx-btn h-6 w-6 p-0 text-caption2 italic {cfg.plots.axis_text_italic
                ? 'mynx-btn-primary'
                : ''}"
              onclick={() => (cfg.plots.axis_text_italic = !cfg.plots.axis_text_italic)}
            >
              I
            </button>
          </div>
          <!-- Legend Text Size -->
          <div class="flex items-center gap-1">
            <span class="w-14 shrink-0 text-caption2 text-text-secondary">{t("rnaseq.typoLegend")}</span>
            <input
              type="number"
              class="mynx-input mynx-num h-6 min-w-0 flex-1 text-footnote"
              min="4"
              max="24"
              step="0.5"
              placeholder="auto"
              aria-label={t("rnaseq.typoLegend")}
              value={cfg.plots.legend_text_size ?? ""}
              oninput={(e) => (cfg.plots.legend_text_size = optNum(e.currentTarget.value))}
            />
          </div>
        </div>
      </details>

      <!-- Canvas padding, legend gap & label halo -->
      <details class="border-t border-separator pt-2">
        <summary class="cursor-pointer text-caption2 font-semibold text-text-secondary hover:text-text">
          {t("rnaseq.plotLayoutTitle")}
        </summary>
        <div class="mt-2 flex flex-col gap-2">
          <div class="grid grid-cols-2 gap-2">
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.plotPadMm")}</span>
              <input
                type="number"
                class="mynx-input mynx-num h-7"
                min="0"
                max="15"
                step="0.5"
                value={cfg.plots.plot_pad_mm}
                oninput={(e) =>
                  (cfg.plots.plot_pad_mm = num(e.currentTarget.value, cfg.plots.plot_pad_mm))}
              />
            </label>
            <label class="flex flex-col gap-1">
              <span class="text-caption2 text-text-secondary">{t("rnaseq.legendGapMm")}</span>
              <input
                type="number"
                class="mynx-input mynx-num h-7"
                min="0"
                max="6"
                step="0.2"
                value={cfg.plots.legend_gap_mm}
                oninput={(e) =>
                  (cfg.plots.legend_gap_mm = num(e.currentTarget.value, cfg.plots.legend_gap_mm))}
              />
            </label>
          </div>
          {@render toggleRow(
            cfg.plots.label_halo,
            (next) => (cfg.plots.label_halo = next),
            t("rnaseq.labelHalo"),
            t("rnaseq.tipLabelHalo"),
          )}
        </div>
      </details>
    </div>
  </div>
{/snippet}

<div class="grid min-h-[560px] grid-cols-1 gap-3 lg:grid-cols-[minmax(0,1fr)_380px]">
  <!-- ── Left: Figure Selector Bar + Live Preview Canvas ──────────────── -->
  <section class="mynx-card flex min-w-0 flex-col">
    <!-- Figure Switcher Tabs -->
    <div class="flex flex-wrap items-center gap-1 border-b border-separator px-2.5 py-2">
      {#each [
        { id: "overall", label: t("rnaseq.figOverall"), enabled: overallEnabled },
        { id: "selected", label: t("rnaseq.figSelected"), enabled: selectedHmEnabled },
        { id: "pca", label: t("rnaseq.figPca"), enabled: pcaEnabled },
        { id: "volcano", label: t("rnaseq.figVolcano"), enabled: volcanoEnabled },
        { id: "qc", label: t("rnaseq.figQc"), enabled: qcEnabled },
      ] as item (item.id)}
        <button
          type="button"
          class="flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-callout transition-colors {activeFigure ===
          item.id
            ? 'bg-selected font-semibold text-accent'
            : 'text-text-secondary hover:bg-hover hover:text-text'}"
          onclick={() => setActiveFigure(item.id as StudioFigureKind)}
        >
          <span
            class="h-1.5 w-1.5 rounded-full {item.enabled ? 'bg-success' : 'bg-text-tertiary/40'}"
            aria-hidden="true"
          ></span>
          <span>{item.label}</span>
        </button>
      {/each}
    </div>

    <!-- Preview Toolbar -->
    <div class="flex flex-wrap items-center gap-2 border-b border-separator px-3 py-2">
      <IconPhoto size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
      <span class="text-callout font-semibold">
        {currentPreview ? currentPreview.name : t("rnaseq.figureCanvasTitle")}
      </span>
      {#if supportsInteractive && hasDeResult}
        <div class="inline-flex rounded-lg border border-border bg-surface-2 p-0.5 text-footnote">
          <button
            type="button"
            class="rounded-md px-2 py-0.5 transition-colors {previewMode === 'interactive'
              ? 'bg-accent font-medium text-on-accent'
              : 'text-text-secondary hover:text-text'}"
            onclick={() => (previewMode = "interactive")}
          >
            {t("rnaseq.viewInteractive")}
          </button>
          <button
            type="button"
            class="rounded-md px-2 py-0.5 transition-colors {previewMode === 'image'
              ? 'bg-accent font-medium text-on-accent'
              : 'text-text-secondary hover:text-text'}"
            onclick={() => (previewMode = "image")}
          >
            {t("rnaseq.viewRenderedImage")}
          </button>
        </div>
      {/if}
      {#if (!supportsInteractive || previewMode === "image") && matchingImages.length > 1}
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
          {activeSingleRunLabel()}
        </button>
        <button
          type="button"
          class="mynx-btn mynx-btn-primary"
          disabled={running || (hasDeResult && figureCount === 0)}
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
      {#if !hasDeResult && !currentPreview}
        <div class="flex max-w-md flex-col items-center gap-2 text-center">
          <IconFlame size={28} stroke={1.4} class="text-text-secondary" aria-hidden="true" />
          <p class="text-callout font-medium">{t("rnaseq.needDeBeforePlotsTitle")}</p>
          <p class="text-footnote text-text-secondary">{t("rnaseq.needDeBeforePlotsHint")}</p>
          <button type="button" class="mynx-btn mynx-btn-primary mt-1" onclick={() => goStep("design")}>
            {t("rnaseq.goRunDeStepBtn")}
          </button>
        </div>
      {:else if hasDeResult && supportsInteractive && previewMode === "interactive"}
        <InteractiveFigureCanvas
          kind={activeFigure as "pca" | "selected" | "overall"}
          pcaData={pcaInteractive}
          heatmapData={heatmapInteractive}
          loading={interactiveLoading}
          loadError={interactiveLoadFailed}
          onRetryLoad={() => (interactiveReloadKey += 1)}
          onRenderRequest={() => void runActiveGroup()}
        />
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

  <!-- ── Right: Unified Parameter Panel (Current Figure | Global Specs) ── -->
  <aside class="mynx-card flex flex-col self-start">
    <div class="grid grid-cols-2 gap-1 border-b border-separator p-1.5" role="tablist">
      <button
        type="button"
        role="tab"
        aria-selected={inspectorTab === "figure"}
        class="rounded-lg px-2.5 py-1.5 text-center text-footnote font-medium transition-colors {inspectorTab ===
        'figure'
          ? 'bg-selected font-semibold text-accent'
          : 'text-text-secondary hover:bg-hover hover:text-text'}"
        onclick={() => (inspectorTab = "figure")}
      >
        {t("rnaseq.studioTabFigureParams")}
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={inspectorTab === "global"}
        class="flex items-center justify-center gap-1.5 rounded-lg px-2.5 py-1.5 text-center text-footnote font-medium transition-colors {inspectorTab ===
        'global'
          ? 'bg-selected font-semibold text-accent'
          : 'text-text-secondary hover:bg-hover hover:text-text'}"
        onclick={() => (inspectorTab = "global")}
      >
        <IconPalette size={13} stroke={1.75} aria-hidden="true" />
        <span>{t("rnaseq.studioTabGlobalSpecs")}</span>
        <span class="mynx-badge mynx-badge-queued mynx-num">{figureCount}/5</span>
      </button>
    </div>

    {#if inspectorTab === "global"}
      {@render globalExportSpecs()}
    {:else if activeFigure === "overall"}
      <div class="flex items-center gap-2 border-b border-separator px-3 py-2">
        <IconPhoto size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
        <span class="text-callout font-semibold">{t("rnaseq.overallTitle")}</span>
        <div class="ml-auto">
          <Switch
            checked={overallEnabled}
            label={t("rnaseq.figOverall")}
            onchange={(v) => (cfg.overall_heatmap.enabled = v)}
          />
        </div>
      </div>
      <div class="flex max-h-[600px] flex-col gap-3 overflow-y-auto p-3">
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

        <div class="grid grid-cols-2 gap-2">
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
          <label class="flex flex-col gap-1">
            <span class="text-footnote text-text-secondary">{t("rnaseq.legendPos")}</span>
            <select
              class="mynx-input"
              value={cfg.overall_heatmap.legend_pos ?? cfg.heatmap.legend_pos ?? "right"}
              onchange={(e) => {
                const pos = e.currentTarget.value as LegendPos;
                cfg.overall_heatmap.legend_pos = pos;
              }}
            >
              {#each LEGEND_POSITIONS as pos (pos)}
                <option value={pos}>
                  {t(`rnaseq.legend${pos.charAt(0).toUpperCase()}${pos.slice(1)}`)}
                </option>
              {/each}
            </select>
          </label>
        </div>

        <label class="flex flex-col gap-1">
          <span class="text-footnote text-text-secondary">{t("rnaseq.clusterBarSide")}</span>
          <select
            class="mynx-input"
            value={cfg.overall_heatmap.cluster_bar_side ?? cfg.heatmap.cluster_bar_side ?? "left"}
            onchange={(e) =>
              (cfg.overall_heatmap.cluster_bar_side = e.currentTarget.value as Side)}
          >
            <option value="left">{t("rnaseq.legendLeft")}</option>
            <option value="right">{t("rnaseq.legendRight")}</option>
          </select>
        </label>

        {#if groupNames.length > 0}
          <div class="flex flex-col gap-1">
            <span class="text-footnote text-text-secondary">{t("rnaseq.includeGroupsOptional")}</span>
            <div class="flex flex-wrap gap-1">
              {#each groupNames as group (group)}
                <button
                  type="button"
                  aria-pressed={(cfg.overall_heatmap.samples ?? []).includes(group)}
                  class="mynx-chip {(cfg.overall_heatmap.samples ?? []).includes(group)
                    ? 'border-accent bg-accent/10 text-accent'
                    : ''}"
                  onclick={() => toggleOverallSample(group)}
                >
                  {group}
                </button>
              {/each}
            </div>
          </div>
        {/if}

        {@render toggleRow(
          cfg.overall_heatmap.sample_correlation,
          (next) => (cfg.overall_heatmap.sample_correlation = next),
          t("rnaseq.sampleCorrelation"),
          t("rnaseq.tipSampleCorr"),
        )}

        {#if cfg.overall_heatmap.sample_correlation}
          <div class="grid grid-cols-2 gap-2">
            <label class="flex flex-col gap-1">
              <span class="text-footnote text-text-secondary">{t("rnaseq.corrMethod")}</span>
              <select
                class="mynx-input h-7"
                value={cfg.overall_heatmap.correlation_method}
                onchange={(e) => (cfg.overall_heatmap.correlation_method = e.currentTarget.value)}
              >
                <option value="pearson">Pearson r</option>
                <option value="spearman">Spearman ρ</option>
              </select>
            </label>
            <label class="flex flex-col gap-1">
              <span class="text-footnote text-text-secondary">{t("rnaseq.corrPalette")}</span>
              <select
                class="mynx-input h-7"
                value={cfg.overall_heatmap.correlation_palette}
                onchange={(e) => (cfg.overall_heatmap.correlation_palette = e.currentTarget.value)}
              >
                {#each HEAT_PALETTES as palette (palette)}
                  <option value={palette}>{palette}</option>
                {/each}
              </select>
            </label>
          </div>
          {@render paletteSwatch(cfg.overall_heatmap.correlation_palette)}
          {@render toggleRow(
            cfg.overall_heatmap.correlation_show_numbers,
            (next) => (cfg.overall_heatmap.correlation_show_numbers = next),
            t("rnaseq.corrShowNumbers"),
          )}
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
            onchange={(e) => (cfg.overall_heatmap.marker_genes = parseGeneList(e.currentTarget.value))}
          ></textarea>
          <span class="text-caption2 text-text-secondary">{t("rnaseq.markerGenesHint")}</span>
          {@render toggleRow(
            cfg.overall_heatmap.marker_add_missing,
            (next) => (cfg.overall_heatmap.marker_add_missing = next),
            t("rnaseq.markerAddMissing"),
            t("rnaseq.tipMarkerAddMissing"),
          )}
        </div>

        {@render heatmapStyleDetails()}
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
                  onchange={(e) => setClusterGenes(name, e.currentTarget.value)}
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
                <div class="grid grid-cols-3 gap-2">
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
                  <label class="flex flex-col gap-1">
                    <span class="text-caption2 text-text-secondary">{t("rnaseq.heightIn")}</span>
                    <input
                      type="number"
                      class="mynx-input mynx-num h-7"
                      min="2"
                      step="0.5"
                      placeholder="auto"
                      value={job.options.height ?? ""}
                      oninput={(e) =>
                        (cfg.selected_heatmaps[ji].options.height = optNum(e.currentTarget.value))}
                    />
                  </label>
                </div>
                <div class="grid grid-cols-2 gap-2">
                  <label class="flex flex-col gap-1">
                    <span class="text-caption2 text-text-secondary">{t("rnaseq.legendPos")}</span>
                    <select
                      class="mynx-input h-7"
                      value={job.options.legend_pos ?? cfg.heatmap.legend_pos ?? "right"}
                      onchange={(e) =>
                        (cfg.selected_heatmaps[ji].options.legend_pos = e.currentTarget
                          .value as LegendPos)}
                    >
                      {#each LEGEND_POSITIONS as pos (pos)}
                        <option value={pos}>
                          {t(`rnaseq.legend${pos.charAt(0).toUpperCase()}${pos.slice(1)}`)}
                        </option>
                      {/each}
                    </select>
                  </label>
                  <label class="flex flex-col gap-1">
                    <span class="text-caption2 text-text-secondary">{t("rnaseq.clusterBarSide")}</span>
                    <select
                      class="mynx-input h-7"
                      value={job.options.cluster_bar_side ?? cfg.heatmap.cluster_bar_side ?? "left"}
                      onchange={(e) =>
                        (cfg.selected_heatmaps[ji].options.cluster_bar_side = e.currentTarget
                          .value as Side)}
                    >
                      <option value="left">{t("rnaseq.legendLeft")}</option>
                      <option value="right">{t("rnaseq.legendRight")}</option>
                    </select>
                  </label>
                </div>
                <label class="flex flex-col gap-1">
                  <span class="text-caption2 text-text-secondary">{t("rnaseq.cellBorderColor")}</span>
                  <select
                    class="mynx-input h-7"
                    value={job.options.cell_border_color ?? ""}
                    onchange={(e) =>
                      (cfg.selected_heatmaps[ji].options.cell_border_color =
                        e.currentTarget.value || null)}
                  >
                    <option value="">{t("rnaseq.cellBorderNone")}</option>
                    <option value="white">{t("rnaseq.cellBorderWhite")}</option>
                    <option value="grey85">{t("rnaseq.cellBorderLight")}</option>
                    <option value="grey40">{t("rnaseq.cellBorderDark")}</option>
                  </select>
                </label>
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
                  job.options.show_row_dend ?? true,
                  (next) => (cfg.selected_heatmaps[ji].options.show_row_dend = next),
                  t("rnaseq.showRowDend"),
                )}
                {@render toggleRow(
                  job.options.show_column_dend ?? true,
                  (next) => (cfg.selected_heatmaps[ji].options.show_column_dend = next),
                  t("rnaseq.showColDend"),
                )}
                {@render toggleRow(
                  job.options.border ?? false,
                  (next) => (cfg.selected_heatmaps[ji].options.border = next),
                  t("rnaseq.showClusterBorder"),
                )}
                {@render toggleRow(
                  job.options.show_cell_values ?? cfg.heatmap.show_cell_values,
                  (next) => (cfg.selected_heatmaps[ji].options.show_cell_values = next),
                  t("rnaseq.showCellValues"),
                  t("rnaseq.tipShowCellValues"),
                )}
                {@render toggleRow(
                  job.options.show_row_title ?? true,
                  (next) => (cfg.selected_heatmaps[ji].options.show_row_title = next),
                  t("rnaseq.showClusterNames"),
                )}
                {#if groupNames.length > 0}
                  <div class="flex flex-col gap-1">
                    <span class="text-caption2 text-text-secondary">{t("rnaseq.includeGroupsOptional")}</span>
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
                  </div>
                {/if}
              </div>
            </details>
          {/each}
        </div>

        {@render heatmapStyleDetails()}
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
                {#if job.ellipse}
                  <div class="grid grid-cols-2 gap-2 pl-2">
                    <label class="flex flex-col gap-1">
                      <span class="text-caption2 text-text-secondary">{t("rnaseq.pcaEllipseLevel")}</span>
                      <select
                        class="mynx-input h-7"
                        value={String(job.ellipse_level)}
                        onchange={(e) =>
                          (cfg.plots.pca[pi].ellipse_level = num(e.currentTarget.value, 0.95))}
                      >
                        <option value="0.95">95%</option>
                        <option value="0.9">90%</option>
                        <option value="0.8">80%</option>
                        <option value="0.68">68%</option>
                      </select>
                    </label>
                    <div class="flex items-end pb-1">
                      {@render toggleRow(
                        job.ellipse_fill,
                        (next) => (cfg.plots.pca[pi].ellipse_fill = next),
                        t("rnaseq.pcaEllipseFill"),
                      )}
                    </div>
                  </div>
                {/if}
              {:else}
                <p class="text-caption2 text-text-tertiary">{t("rnaseq.ellipseNeed4Hint")}</p>
              {/if}
              {@render toggleRow(
                job.square_panel,
                (next) => (cfg.plots.pca[pi].square_panel = next),
                t("rnaseq.pcaSquare"),
                t("rnaseq.tipSquarePanel"),
              )}
              <details class="border-t border-separator pt-2">
                <summary class="cursor-pointer text-caption2 font-semibold text-text-secondary hover:text-text">
                  {t("rnaseq.pcaAdvancedStyle")}
                </summary>
                <div class="mt-2 flex flex-col gap-2">
                  <label class="flex flex-col gap-1">
                    <span class="text-caption2 text-text-secondary">{t("rnaseq.pcaPlotTitle")}</span>
                    <input
                      type="text"
                      class="mynx-input h-7"
                      placeholder="auto"
                      value={job.title ?? ""}
                      oninput={(e) => (cfg.plots.pca[pi].title = e.currentTarget.value.trim() || null)}
                    />
                  </label>
                  <label class="flex flex-col gap-1">
                    <span class="text-caption2 text-text-secondary">{t("rnaseq.pcaPalette")}</span>
                    <select
                      class="mynx-input h-7"
                      value={job.palette ?? ""}
                      onchange={(e) => (cfg.plots.pca[pi].palette = e.currentTarget.value || null)}
                    >
                      <option value="">{t("rnaseq.pcaPaletteDefault")}</option>
                      {#each DISCRETE_PALETTES as palette (palette)}
                        <option value={palette}>{palette}</option>
                      {/each}
                    </select>
                  </label>
                  <div class="grid grid-cols-2 gap-2">
                    <label class="flex flex-col gap-1">
                      <span class="text-caption2 text-text-secondary">{t("rnaseq.pcaPointSize")}</span>
                      <input
                        type="number"
                        class="mynx-input mynx-num h-7"
                        min="0.5"
                        max="8"
                        step="0.2"
                        value={job.point_size}
                        oninput={(e) =>
                          (cfg.plots.pca[pi].point_size = num(e.currentTarget.value, job.point_size))}
                      />
                    </label>
                    <label class="flex flex-col gap-1">
                      <span class="text-caption2 text-text-secondary">{t("rnaseq.pcaPointAlpha")}</span>
                      <input
                        type="number"
                        class="mynx-input mynx-num h-7"
                        min="0.1"
                        max="1"
                        step="0.05"
                        value={job.point_alpha}
                        oninput={(e) =>
                          (cfg.plots.pca[pi].point_alpha = num(e.currentTarget.value, job.point_alpha))}
                      />
                    </label>
                    <label class="flex flex-col gap-1">
                      <span class="text-caption2 text-text-secondary">{t("rnaseq.pcaShapeBy")}</span>
                      <select
                        class="mynx-input h-7"
                        value={job.shape_by}
                        onchange={(e) => (cfg.plots.pca[pi].shape_by = e.currentTarget.value)}
                      >
                        <option value="none">{t("rnaseq.shapeNone")}</option>
                        <option value="group">{t("rnaseq.shapeGroup")}</option>
                        {#if hasBatch}
                          <option value="batch">{t("rnaseq.shapeBatch")}</option>
                        {/if}
                      </select>
                    </label>
                    <label class="flex flex-col gap-1">
                      <span class="text-caption2 text-text-secondary">{t("rnaseq.pcaLabelSize")}</span>
                      <input
                        type="number"
                        class="mynx-input mynx-num h-7"
                        min="4"
                        max="18"
                        step="0.5"
                        placeholder="auto"
                        value={job.label_size ?? ""}
                        oninput={(e) => (cfg.plots.pca[pi].label_size = optNum(e.currentTarget.value))}
                      />
                    </label>
                  </div>
                  {@render toggleRow(
                    job.scale_pca,
                    (next) => (cfg.plots.pca[pi].scale_pca = next),
                    t("rnaseq.pcaScale"),
                    t("rnaseq.tipPcaScale"),
                  )}
                  {@render toggleRow(
                    job.show_zero_lines,
                    (next) => (cfg.plots.pca[pi].show_zero_lines = next),
                    t("rnaseq.pcaShowZeroLines"),
                  )}
                </div>
              </details>
              {#if groupNames.length > 0}
                <div class="flex flex-col gap-1 border-t border-separator pt-2">
                  <span class="text-caption2 text-text-secondary">{t("rnaseq.includeGroupsOptional")}</span>
                  <div class="flex flex-wrap gap-1">
                    {#each groupNames as group (group)}
                      <button
                        type="button"
                        aria-pressed={(job.samples ?? []).includes(group)}
                        class="mynx-chip {(job.samples ?? []).includes(group)
                          ? 'border-accent bg-accent/10 text-accent'
                          : ''}"
                        onclick={() => togglePcaSample(pi, group)}
                      >
                        {group}
                      </button>
                    {/each}
                  </div>
                </div>
              {/if}
            </div>
          </details>
        {/each}
      </div>
    {:else if activeFigure === "volcano"}
      <div class="flex items-center gap-2 border-b border-separator px-3 py-2">
        <IconChartHistogram size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
        <span class="text-callout font-semibold">{t("rnaseq.volcanoTitle")}</span>
      </div>
      <div class="flex max-h-[540px] flex-col gap-3 overflow-y-auto p-3">
        <!-- Volcano Gene Labeling Mode -->
        <label class="flex flex-col gap-1">
          <span class="flex items-center gap-1 text-footnote font-medium text-text-secondary">
            <span>{t("rnaseq.volcanoLabelMode")}</span>
            <InfoTip text={t("rnaseq.tipVolcanoLabelMode")} />
          </span>
          <select
            class="mynx-input"
            value={effectiveVolcanoLabelMode()}
            onchange={(e) =>
              (cfg.plots.volcano.label_mode = e.currentTarget.value as VolcanoLabelMode)}
          >
            <option value="both">{t("rnaseq.volcanoModeBoth")}</option>
            <option value="auto">{t("rnaseq.volcanoModeAuto")}</option>
            <option value="custom">{t("rnaseq.volcanoModeCustom")}</option>
          </select>
        </label>

        {#if effectiveVolcanoLabelMode() !== "auto"}
          <div class="flex flex-col gap-1.5">
            <div class="flex items-center justify-between">
              <span class="text-footnote text-text-secondary">
                {t("rnaseq.volcanoCustomGenes")} ({cfg.plots.volcano.label_genes?.length ?? 0})
              </span>
              {#if (cfg.plots.volcano.label_genes?.length ?? 0) > 0}
                <button
                  type="button"
                  class="mynx-btn h-6 px-2 text-caption2"
                  onclick={() => (cfg.plots.volcano.label_genes = null)}
                >
                  {t("common.clear")}
                </button>
              {/if}
            </div>
            <textarea
              class="mynx-input mynx-mono min-h-[72px] text-footnote"
              rows={3}
              placeholder="TP53, MYC, EGFR…"
              value={(cfg.plots.volcano.label_genes ?? []).join("\n")}
              onchange={(e) => setVolcanoLabelGenes(e.currentTarget.value)}
            ></textarea>
            <span class="text-caption2 text-text-secondary">{t("rnaseq.volcanoCustomGenesHint")}</span>
          </div>
        {/if}

        {#if comparisonNames.length > 0}
          <div class="flex flex-col gap-1">
            <span class="text-footnote text-text-secondary">{t("rnaseq.includeComparisons")}</span>
            <div class="flex flex-wrap gap-1">
              {#each comparisonNames as name (name)}
                <button
                  type="button"
                  aria-pressed={(cfg.plots.volcano.comparisons ?? []).includes(name)}
                  class="mynx-chip {(cfg.plots.volcano.comparisons ?? []).includes(name)
                    ? 'border-accent bg-accent/10 text-accent'
                    : ''}"
                  onclick={() => toggleVolcanoComparison(name)}
                >
                  {name}
                </button>
              {/each}
            </div>
          </div>
        {/if}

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
              disabled={effectiveVolcanoLabelMode() === "custom"}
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
        <div class="grid grid-cols-2 gap-2">
          <label class="flex flex-col gap-1">
            <span class="text-footnote text-text-secondary">{t("rnaseq.volcanoYMetric")}</span>
            <select
              class="mynx-input"
              value={cfg.plots.volcano.y_metric}
              onchange={(e) => (cfg.plots.volcano.y_metric = e.currentTarget.value)}
            >
              <option value="padj">{t("rnaseq.volcanoYPadj")}</option>
              <option value="pvalue">{t("rnaseq.volcanoYPval")}</option>
            </select>
          </label>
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
        </div>
        {@render toggleRow(
          cfg.plots.volcano.show_subtitle,
          (next) => (cfg.plots.volcano.show_subtitle = next),
          t("rnaseq.showSubtitle"),
          t("rnaseq.tipShowSubtitle"),
        )}
        {@render toggleRow(
          cfg.plots.volcano.show_threshold_lines,
          (next) => (cfg.plots.volcano.show_threshold_lines = next),
          t("rnaseq.volcanoShowThresholds"),
        )}
        {@render toggleRow(
          cfg.plots.volcano.square_panel,
          (next) => (cfg.plots.volcano.square_panel = next),
          t("rnaseq.volcanoSquarePanel"),
        )}

        <details class="border-t border-separator pt-2">
          <summary class="cursor-pointer text-caption2 font-semibold text-text-secondary hover:text-text">
            {t("rnaseq.volcanoAdvancedStyle")}
          </summary>
          <div class="mt-2 flex flex-col gap-2.5">
            <div class="grid grid-cols-2 gap-2">
              <label class="flex flex-col gap-1">
                <span class="text-caption2 text-text-secondary">{t("rnaseq.volcanoPointAlpha")}</span>
                <input
                  type="number"
                  class="mynx-input mynx-num h-7"
                  min="0.1"
                  max="1"
                  step="0.05"
                  value={cfg.plots.volcano.point_alpha}
                  oninput={(e) =>
                    (cfg.plots.volcano.point_alpha = num(
                      e.currentTarget.value,
                      cfg.plots.volcano.point_alpha,
                    ))}
                />
              </label>
              <label class="flex flex-col gap-1">
                <span class="text-caption2 text-text-secondary">{t("rnaseq.volcanoLabelSize")}</span>
                <input
                  type="number"
                  class="mynx-input mynx-num h-7"
                  min="4"
                  max="18"
                  step="0.5"
                  placeholder="auto"
                  value={cfg.plots.volcano.label_size ?? ""}
                  oninput={(e) => (cfg.plots.volcano.label_size = optNum(e.currentTarget.value))}
                />
              </label>
              <label class="flex flex-col gap-1">
                <span class="text-caption2 text-text-secondary">{t("rnaseq.volcanoXlim")}</span>
                <input
                  type="number"
                  class="mynx-input mynx-num h-7"
                  min="0.5"
                  step="0.5"
                  placeholder="auto"
                  value={cfg.plots.volcano.xlim ?? ""}
                  oninput={(e) => (cfg.plots.volcano.xlim = optNum(e.currentTarget.value))}
                />
              </label>
              <label class="flex flex-col gap-1">
                <span class="text-caption2 text-text-secondary">{t("rnaseq.volcanoYlim")}</span>
                <input
                  type="number"
                  class="mynx-input mynx-num h-7"
                  min="1"
                  step="1"
                  placeholder="auto"
                  value={cfg.plots.volcano.ylim ?? ""}
                  oninput={(e) => (cfg.plots.volcano.ylim = optNum(e.currentTarget.value))}
                />
              </label>
            </div>
            {@render toggleRow(
              cfg.plots.volcano.label_italic,
              (next) => (cfg.plots.volcano.label_italic = next),
              t("rnaseq.volcanoLabelItalic"),
            )}
            {@render toggleRow(
              cfg.plots.volcano.label_boxed,
              (next) => (cfg.plots.volcano.label_boxed = next),
              t("rnaseq.volcanoLabelBoxed"),
            )}
            {@render toggleRow(
              cfg.plots.volcano.highlight_custom_genes,
              (next) => (cfg.plots.volcano.highlight_custom_genes = next),
              t("rnaseq.volcanoHighlightCustom"),
              t("rnaseq.tipVolcanoHighlightCustom"),
            )}
            <!-- Volcano Up / Down / NS colors + quick presets -->
            <div class="flex flex-col gap-1.5 border-t border-separator pt-2">
              <div class="flex items-center justify-between">
                <span class="text-caption2 font-medium text-text-secondary">
                  {t("rnaseq.volcanoColorsTitle")}
                </span>
                {#if cfg.plots.volcano.up_color || cfg.plots.volcano.down_color || cfg.plots.volcano.ns_color}
                  <button
                    type="button"
                    class="mynx-btn h-5 px-1.5 text-caption2"
                    onclick={() => {
                      cfg.plots.volcano.up_color = null;
                      cfg.plots.volcano.down_color = null;
                      cfg.plots.volcano.ns_color = null;
                    }}
                  >
                    {t("common.reset")}
                  </button>
                {/if}
              </div>
              <div class="flex flex-wrap gap-1">
                {#each VOLCANO_COLOR_PRESETS as preset (preset.id)}
                  <button
                    type="button"
                    class="mynx-chip flex items-center gap-1 text-caption2"
                    onclick={() => {
                      cfg.plots.volcano.up_color = preset.up;
                      cfg.plots.volcano.down_color = preset.down;
                      cfg.plots.volcano.ns_color = preset.ns;
                    }}
                  >
                    <span class="h-2.5 w-2.5 rounded-full" style={`background-color: ${preset.up}`}></span>
                    <span class="h-2.5 w-2.5 rounded-full" style={`background-color: ${preset.down}`}></span>
                    <span>{preset.label}</span>
                  </button>
                {/each}
              </div>
              <div class="grid grid-cols-3 gap-2">
                <label class="flex items-center gap-1.5 text-caption2 text-text-secondary">
                  <input
                    type="color"
                    class="h-6 w-6 cursor-pointer rounded border border-border bg-transparent p-0"
                    value={cfg.plots.volcano.up_color ?? VOLCANO_DEFAULT_COLORS.up}
                    oninput={(e) => (cfg.plots.volcano.up_color = e.currentTarget.value)}
                  />
                  <span>{t("rnaseq.volcanoColorUp")}</span>
                </label>
                <label class="flex items-center gap-1.5 text-caption2 text-text-secondary">
                  <input
                    type="color"
                    class="h-6 w-6 cursor-pointer rounded border border-border bg-transparent p-0"
                    value={cfg.plots.volcano.down_color ?? VOLCANO_DEFAULT_COLORS.down}
                    oninput={(e) => (cfg.plots.volcano.down_color = e.currentTarget.value)}
                  />
                  <span>{t("rnaseq.volcanoColorDown")}</span>
                </label>
                <label class="flex items-center gap-1.5 text-caption2 text-text-secondary">
                  <input
                    type="color"
                    class="h-6 w-6 cursor-pointer rounded border border-border bg-transparent p-0"
                    value={cfg.plots.volcano.ns_color ?? VOLCANO_DEFAULT_COLORS.ns}
                    oninput={(e) => (cfg.plots.volcano.ns_color = e.currentTarget.value)}
                  />
                  <span>{t("rnaseq.volcanoColorNs")}</span>
                </label>
              </div>
            </div>
          </div>
        </details>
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
        <!-- Quick QC Presets -->
        <div class="flex flex-wrap items-center gap-1">
          <button
            type="button"
            class="mynx-chip text-caption2"
            onclick={() => applyAdditionalPlotPreset("recommended")}
          >
            {t("rnaseq.qcPresetRecommended")}
          </button>
          <button
            type="button"
            class="mynx-chip text-caption2"
            onclick={() => applyAdditionalPlotPreset("all")}
          >
            {t("rnaseq.qcPresetAll")}
          </button>
          <button
            type="button"
            class="mynx-chip text-caption2"
            onclick={() => applyAdditionalPlotPreset("none")}
          >
            {t("rnaseq.qcPresetNone")}
          </button>
        </div>

        <span class="text-caption2 font-semibold text-text-secondary">
          {t("rnaseq.plotsRecommendedSection")}
        </span>
        {#each RECOMMENDED_ADDITIONAL_KEYS as key (key)}
          {@render toggleRow(
            Boolean(cfg.plots.additional[key]),
            (next) => (cfg.plots.additional[key] = next),
            t(ADDITIONAL_BOOLEAN_LABEL_KEYS[key]),
            t(`rnaseq.tipAdd_${key}`),
          )}
        {/each}

        <details class="border-t border-separator pt-2">
          <summary class="cursor-pointer text-caption2 font-semibold text-text-secondary hover:text-text">
            {t("rnaseq.plotsAdvancedSection")}
          </summary>
          <div class="mt-2 flex flex-col gap-2">
            {#each ADVANCED_ADDITIONAL_KEYS as key (key)}
              {@render toggleRow(
                Boolean(cfg.plots.additional[key]),
                (next) => (cfg.plots.additional[key] = next),
                t(ADDITIONAL_BOOLEAN_LABEL_KEYS[key]),
                t(`rnaseq.tipAdd_${key}`),
              )}
            {/each}

            {#if regimeInfo.showReplicateControls}
              <div class="flex flex-col gap-2 border-t border-separator pt-2">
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
          </div>
        </details>
        <div class="grid grid-cols-2 gap-2 border-t border-separator pt-2.5">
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
            <span class="text-caption2 text-text-secondary">{t("rnaseq.qcLabelTop")}</span>
            <input
              type="number"
              class="mynx-input mynx-num h-7"
              min="0"
              step="1"
              value={cfg.plots.additional.label_top}
              oninput={(e) =>
                (cfg.plots.additional.label_top = Math.round(
                  num(e.currentTarget.value, cfg.plots.additional.label_top),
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
          <span class="text-caption2 text-text-secondary">{t("rnaseq.geneExprStyle")}</span>
          <select
            class="mynx-input h-7"
            value={cfg.plots.additional.gene_expr_style}
            onchange={(e) => (cfg.plots.additional.gene_expr_style = e.currentTarget.value)}
          >
            <option value="box_jitter">{t("rnaseq.geneExprBox")}</option>
            <option value="violin_box">{t("rnaseq.geneExprViolin")}</option>
            <option value="bar_sd">{t("rnaseq.geneExprBar")}</option>
          </select>
        </label>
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
            onchange={(e) => (cfg.plots.additional.genes = parseGeneList(e.currentTarget.value))}
          ></textarea>
        </label>
      </div>
    {/if}
  </aside>

  <!-- ── Bottom Full-Width Next-Step Guidance Bar (standalone only) ──── -->
  {#if !embedded}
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
  {/if}
</div>
