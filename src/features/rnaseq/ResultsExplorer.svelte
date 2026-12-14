<script lang="ts">
  import IconArrowLeft from "@tabler/icons-svelte/icons/arrow-left";
  import IconArrowRight from "@tabler/icons-svelte/icons/arrow-right";
  import IconChartDots from "@tabler/icons-svelte/icons/chart-dots";
  import IconCode from "@tabler/icons-svelte/icons/code";
  import IconCopy from "@tabler/icons-svelte/icons/copy";
  import IconDna2 from "@tabler/icons-svelte/icons/dna-2";
  import IconDownload from "@tabler/icons-svelte/icons/download";
  import IconFileSpreadsheet from "@tabler/icons-svelte/icons/file-spreadsheet";
  import IconFileText from "@tabler/icons-svelte/icons/file-text";
  import IconFlame from "@tabler/icons-svelte/icons/flame";
  import IconFolderOpen from "@tabler/icons-svelte/icons/folder-open";
  import IconPalette from "@tabler/icons-svelte/icons/palette";
  import IconPhoto from "@tabler/icons-svelte/icons/photo";
  import IconTable from "@tabler/icons-svelte/icons/table";
  import { SvelteSet } from "svelte/reactivity";
  import { t } from "../../app/i18n.svelte";
  import { pushToast } from "../../app/state.svelte";
  import { openPath } from "../../app/tauri.js";
  import CopyableText from "../../components/CopyableText.svelte";
  import EmptyState from "../../components/EmptyState.svelte";
  import PlotsStep from "./PlotsStep.svelte";
  import type { DeGeneRow } from "../../lib/contracts/generated/rnaseq/DeGeneRow.js";
import { pickSaveFile, resultFileUrl, writeTextFileAt } from "./client.js";
  import {
    addCustomCluster,
    enrichrState,
    exportEnrichrXlsxReport,
    extractClustersFromActiveRun,
    importMatrixCsvPath,
  } from "./enrichr-state.svelte";
  import {
    GROUP_COLORS,
    baseName,
    formatFileSize,
    groupResultFigures,
    type GalleryCategory,
  } from "./model.js";
  import {
    exportMethodsMarkdown,
    exportReproducibleRScript,
    goStep,
    inspectGeneExpression,
    loadDeTable,
    openStudioFigure,
    rnaseq,
    sendGenesToOverallMarkers,
    sendGenesToSelectedCluster,
    sendGenesToVolcanoLabels,
    type ResultsSubTab,
  } from "./state.svelte";

  /**
   * Stage 3 — Results Explorer.
   * Four sub-views: Overview, Interactive DEG Explorer, Figure Studio, and
   * Figure Gallery with inline previews.
   */

  const COLOR_UP = "#d9485f";
  const COLOR_DOWN = "#2b7de9";
  const COLOR_NS = "#94a3b8";
  const COLOR_AXIS = "#64748b";
  const COLOR_GRID = "#e2e8f0";
  const COLOR_PAPER = "#ffffff";
  const COLOR_INK = "#0f172a";

  const activeTab = $derived(rnaseq.resultsTab);
  const hasCountsInput = $derived(Boolean(rnaseq.config.data_file || rnaseq.importData));
  const activeComparisonSummary = $derived(
    rnaseq.deSummary.find((row) => row.comparison === rnaseq.activeComparison),
  );
  function setTab(next: ResultsSubTab): void {
    rnaseq.resultsTab = next;
  }

  function handleResultsTabKeydown(event: KeyboardEvent): void {
    if (event.key !== "ArrowLeft" && event.key !== "ArrowRight" && event.key !== "Home" && event.key !== "End") {
      return;
    }
    const tabList = event.currentTarget as HTMLElement | null;
    if (!tabList) return;
    const tabs = Array.from(tabList.querySelectorAll<HTMLButtonElement>('[role="tab"]'));
    if (tabs.length === 0) return;
    const currentIndex = Math.max(0, tabs.indexOf(document.activeElement as HTMLButtonElement));
    const direction = getComputedStyle(tabList).direction === "rtl" ? -1 : 1;
    const nextIndex =
      event.key === "Home"
        ? 0
        : event.key === "End"
          ? tabs.length - 1
          : (currentIndex + (event.key === "ArrowRight" ? direction : -direction) + tabs.length) % tabs.length;
    event.preventDefault();
    tabs[nextIndex].focus();
    tabs[nextIndex].click();
  }

  let galleryCategory = $state<GalleryCategory>("all");

  // DEG Explorer interactive controls
  let plotKind = $state<"volcano" | "ma">("volcano");
  let livePadj = $state(0.05);
  let liveLfc = $state(1.0);
  let geneQuery = $state("");
  let regFilter = $state<"all" | "Up" | "Down" | "NS" | "NA">("all");
  let sortBy = $state<"padj" | "abs_lfc" | "lfc_desc" | "lfc_asc" | "expr">("padj");
  let rowLimit = $state(200);
  let pickedGenes = $state<string[]>([]);
  let hoveredPoint = $state<{
    gene: string;
    log2Fc: number;
    padj: number | null;
    aveExpr: number;
    reg: string;
  } | null>(null);

  const pickedSet = $derived(new SvelteSet(pickedGenes));

  // Sync default thresholds when a new DE table arrives
  $effect(() => {
    const tbl = rnaseq.deTable;
    hoveredPoint = null;
    if (tbl) {
      livePadj = tbl.padjCutoff > 0 ? tbl.padjCutoff : 0.05;
      liveLfc = tbl.log2fcCutoff >= 0 ? tbl.log2fcCutoff : 1.0;
      rowLimit = 200;
      pickedGenes = [];
    }
  });

  // Auto-load first comparison when entering DEG tab (idle only, never loop on error)
  $effect(() => {
    if (
      activeTab === "deg" &&
      rnaseq.deSummary.length > 0 &&
      !rnaseq.deTable &&
      rnaseq.deTablePhase === "idle"
    ) {
      const target = rnaseq.activeComparison || rnaseq.deSummary[0].comparison;
      void loadDeTable(target);
    }
  });

  // Gate: Step 3 (Results & Figure Studio) requires DE outputs from Step 2
  const hasDeResult = $derived(rnaseq.hasResult && rnaseq.deSummary.length > 0);
  const partialRunOnly = $derived(rnaseq.hasResult && !hasDeResult && rnaseq.resultFiles.length === 0);

  // Overview KPIs
  const totalUp = $derived(rnaseq.deSummary.reduce((acc, r) => acc + r.up, 0));
  const totalDown = $derived(rnaseq.deSummary.reduce((acc, r) => acc + r.down, 0));
  const maxTested = $derived(
    rnaseq.deSummary.reduce((acc, r) => Math.max(acc, r.genesTested), 0),
  );

  // Live reclassified rows for DEG Explorer
  type ClassifiedRow = DeGeneRow & { liveReg: "Up" | "Down" | "NS" | "NA"; negLog10Padj: number };

  const classifiedRows = $derived.by((): ClassifiedRow[] => {
    const tbl = rnaseq.deTable;
    if (!tbl) return [];
    let minPos = 1;
    for (const r of tbl.rows) {
      if (r.padj !== null && r.padj > 0 && r.padj < minPos) minPos = r.padj;
    }
    const zeroFloor = minPos / 10;
    return tbl.rows.map((r) => {
      const sig = r.padj !== null && r.padj < livePadj;
      let liveReg: "Up" | "Down" | "NS" | "NA" = r.padj === null ? "NA" : "NS";
      if (sig && r.log2Fc >= liveLfc) liveReg = "Up";
      else if (sig && r.log2Fc <= -liveLfc) liveReg = "Down";
      const pVal = r.padj === null ? 1 : r.padj <= 0 ? zeroFloor : r.padj;
      return {
        ...r,
        liveReg,
        negLog10Padj: r.padj === null ? 0 : -Math.log10(Math.max(pVal, 1e-300)),
      };
    });
  });

  const liveCounts = $derived.by(() => {
    let up = 0;
    let down = 0;
    let ns = 0;
    let notEvaluated = 0;
    for (const r of classifiedRows) {
      if (r.liveReg === "Up") up += 1;
      else if (r.liveReg === "Down") down += 1;
      else if (r.liveReg === "NS") ns += 1;
      else notEvaluated += 1;
    }
    return { up, down, ns, notEvaluated };
  });

  const filteredRows = $derived.by(() => {
    const q = geneQuery.trim().toLowerCase();
    const list = classifiedRows.filter((r) => {
      if (regFilter !== "all" && r.liveReg !== regFilter) return false;
      if (q && !r.gene.toLowerCase().includes(q)) return false;
      return true;
    });
    const sorted = [...list];
    sorted.sort((a, b) => {
      if (sortBy === "abs_lfc") return Math.abs(b.log2Fc) - Math.abs(a.log2Fc);
      if (sortBy === "lfc_desc") return b.log2Fc - a.log2Fc;
      if (sortBy === "lfc_asc") return a.log2Fc - b.log2Fc;
      if (sortBy === "expr") return b.aveExpr - a.aveExpr;
      const pa = a.padj ?? 2;
      const pb = b.padj ?? 2;
      return pa - pb || Math.abs(b.log2Fc) - Math.abs(a.log2Fc);
    });
    return sorted;
  });

  const visibleRows = $derived(filteredRows.slice(0, rowLimit));

  // Interactive SVG Volcano / MA projection (fast: all sig points + sampled NS background)
  const plotGeometry = $derived.by(() => {
    const W = 520;
    const H = 380;
    const padL = 52;
    const padR = 18;
    const padT = 22;
    const padB = 42;
    const pw = W - padL - padR;
    const ph = H - padT - padB;

    const valid = classifiedRows.filter((r) => r.padj !== null && r.liveReg !== "NA" && Number.isFinite(r.log2Fc));
    if (valid.length === 0) {
      return {
        W,
        H,
        padL,
        padR,
        padT,
        padB,
        pw,
        ph,
        points: [] as Array<{
          gene: string;
          cx: number;
          cy: number;
          reg: "Up" | "Down" | "NS";
          log2Fc: number;
          padj: number | null;
          aveExpr: number;
        }>,
        topLabels: [] as Array<{ gene: string; cx: number; cy: number; reg: "Up" | "Down" | "NS" }>,
        xMin: -4,
        xMax: 4,
        yMin: 0,
        yMax: 10,
        cutY: null as number | null,
        cutXNeg: null as number | null,
        cutXPos: null as number | null,
      };
    }

    const sig = valid.filter((r) => r.liveReg !== "NS");
    const ns = valid.filter((r) => r.liveReg === "NS");
    const maxNs = 1800;
    const step = ns.length > maxNs ? Math.ceil(ns.length / maxNs) : 1;
    const sampledNs = step === 1 ? ns : ns.filter((_, i) => i % step === 0);
    const drawn = [...sampledNs, ...sig];

    let xMin = 0;
    let xMax = 1;
    let yMin = 0;
    let yMax = 1;

    if (plotKind === "volcano") {
      let maxAbs = Math.max(liveLfc, 1);
      let maxY = Math.max(-Math.log10(Math.max(livePadj, 1e-10)), 2);
      for (const r of valid) {
        if (Math.abs(r.log2Fc) > maxAbs) maxAbs = Math.abs(r.log2Fc);
        if (r.negLog10Padj > maxY) maxY = r.negLog10Padj;
      }
      xMin = -maxAbs * 1.06;
      xMax = maxAbs * 1.06;
      yMin = 0;
      yMax = maxY * 1.08;
    } else {
      let maxX = 1;
      let maxAbsY = Math.max(liveLfc, 1);
      for (const r of valid) {
        const lx = Math.log10(Math.max(r.aveExpr, 0) + 1);
        if (lx > maxX) maxX = lx;
        if (Math.abs(r.log2Fc) > maxAbsY) maxAbsY = Math.abs(r.log2Fc);
      }
      xMin = 0;
      xMax = maxX * 1.05;
      yMin = -maxAbsY * 1.08;
      yMax = maxAbsY * 1.08;
    }

    const mapX = (v: number) => padL + ((v - xMin) / Math.max(xMax - xMin, 1e-6)) * pw;
    const mapY = (v: number) => padT + ph - ((v - yMin) / Math.max(yMax - yMin, 1e-6)) * ph;

    const points = drawn.map((r) => {
      const xv = plotKind === "volcano" ? r.log2Fc : Math.log10(Math.max(r.aveExpr, 0) + 1);
      const yv = plotKind === "volcano" ? r.negLog10Padj : r.log2Fc;
      return {
        gene: r.gene,
        cx: mapX(xv),
        cy: mapY(yv),
        reg: r.liveReg,
        log2Fc: r.log2Fc,
        padj: r.padj,
        aveExpr: r.aveExpr,
      };
    });

    const topLabels = [...sig]
      .sort((a, b) => (a.padj ?? 1) - (b.padj ?? 1) || Math.abs(b.log2Fc) - Math.abs(a.log2Fc))
      .slice(0, 10)
      .map((r) => {
        const xv = plotKind === "volcano" ? r.log2Fc : Math.log10(Math.max(r.aveExpr, 0) + 1);
        const yv = plotKind === "volcano" ? r.negLog10Padj : r.log2Fc;
        return { gene: r.gene, cx: mapX(xv), cy: mapY(yv), reg: r.liveReg };
      });

    return {
      W,
      H,
      padL,
      padR,
      padT,
      padB,
      pw,
      ph,
      points,
      topLabels,
      xMin,
      xMax,
      yMin,
      yMax,
      cutY: plotKind === "volcano" ? mapY(-Math.log10(Math.max(livePadj, 1e-300))) : mapY(0),
      cutXNeg: plotKind === "volcano" ? mapX(-liveLfc) : null,
      cutXPos: plotKind === "volcano" ? mapX(liveLfc) : null,
    };
  });

  // Per-sample mini expression chart geometry for inspectedGene
  const exprChart = $derived.by(() => {
    const ser = rnaseq.geneExpr?.series?.[0];
    if (!ser || ser.samples.length === 0) return null;
    const groups = Array.from(new Set(ser.samples.map((s) => s.group || "All")));
    const maxVal = Math.max(1, ...ser.samples.map((s) => s.log2Cpm));
    return { gene: ser.gene, groups, samples: ser.samples, maxVal };
  });

  // Gallery figures collapsed by stem (PNG + PDF -> 1 card)
  const allFigures = $derived(groupResultFigures(rnaseq.resultFiles));
  const filteredFigures = $derived(
    galleryCategory === "all"
      ? allFigures
      : allFigures.filter((f) => f.category === galleryCategory),
  );

  const GALLERY_CATS: Array<{ id: GalleryCategory; labelKey: string }> = [
    { id: "all", labelKey: "rnaseq.catAll" },
    { id: "qc", labelKey: "rnaseq.catQc" },
    { id: "dimred", labelKey: "rnaseq.catDimred" },
    { id: "de", labelKey: "rnaseq.catDe" },
    { id: "heatmap", labelKey: "rnaseq.catHeatmap" },
    { id: "expression", labelKey: "rnaseq.catExpression" },
  ];

  function openComparisonExplorer(cmp: string): void {
    setTab("deg");
    void loadDeTable(cmp);
  }

  function togglePickGene(gene: string): void {
    if (pickedSet.has(gene)) {
      pickedGenes = pickedGenes.filter((g) => g !== gene);
    } else {
      pickedGenes = [...pickedGenes, gene];
    }
  }

  function sendPickedToEnrichr(): void {
    if (pickedGenes.length === 0) return;
    addCustomCluster(`${rnaseq.activeComparison || "DE"}_selected`, [...pickedGenes]);
    enrichrState.engineTab = "enrichr";
    goStep("enrich");
    pushToast("success", t("rnaseq.genesSentToEnrichr", { count: pickedGenes.length }));
  }

  async function copyPickedGenes(): Promise<void> {
    if (pickedGenes.length === 0) return;
    try {
      await navigator.clipboard.writeText(pickedGenes.join("\n"));
      pushToast("success", t("rnaseq.genesCopied", { count: pickedGenes.length }));
    } catch {
      pushToast("error", t("copy.failed"));
    }
  }

  async function exportFilteredCsv(): Promise<void> {
    if (filteredRows.length === 0) return;
    const target = await pickSaveFile({
      defaultPath: `DE_${rnaseq.activeComparison || "filtered"}_padj${livePadj}_lfc${liveLfc}.csv`,
      filters: [{ name: "CSV", extensions: ["csv"] }],
    });
    if (!target) return;
    const csvCell = (val: string | number): string => {
      const s = String(val);
      return /[",\r\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
    };
    const lines = ["gene,ave_expr,log2FC,pvalue,padj,regulation"];
    for (const r of filteredRows) {
      lines.push(
        [
          csvCell(r.gene),
          r.aveExpr,
          r.log2Fc,
          r.pvalue ?? "NA",
          r.padj ?? "NA",
          csvCell(r.liveReg),
        ].join(","),
      );
    }
    try {
      await writeTextFileAt(target, `${lines.join("\n")}\n`);
      pushToast("success", t("rnaseq.filteredCsvExported", { count: filteredRows.length }));
    } catch (err) {
      pushToast("error", String(err));
    }
  }

  function formatSci(val: number | null): string {
    if (val === null || !Number.isFinite(val)) return "NA";
    if (val === 0) return "0";
    if (val < 1e-3 || val >= 1e4) return val.toExponential(2);
    return val.toFixed(4);
  }

  function fileUrl(subdir: string, name: string): string {
    return rnaseq.resultDir
      ? resultFileUrl(rnaseq.resultDir, subdir, name, rnaseq.resultRevision)
      : "";
  }

  function fullPathOf(subdir: string, name: string): string {
    if (!rnaseq.resultDir) return "";
    const sep = rnaseq.resultDir.includes("\\") ? "\\" : "/";
    return `${rnaseq.resultDir.replace(/[\\/]+$/, "")}${sep}${subdir}${sep}${name}`;
  }

  function isImageName(name: string): boolean {
    const low = name.toLowerCase();
    return low.endsWith(".png") || low.endsWith(".svg");
  }

</script>

<div class="flex flex-col gap-3">
  <!-- Top Results & Figure Studio Sub-nav & Run Path -->
  <div class="mynx-card flex flex-wrap items-center gap-2 px-3 py-2">
    <div
      role="tablist"
      aria-label={t("rnaseq.stageResultsAndPlots")}
      tabindex="-1"
      class="inline-flex flex-wrap rounded-lg border border-border bg-surface-2 p-0.5"
      onkeydown={handleResultsTabKeydown}
    >
      <button
        type="button"
        role="tab"
        aria-selected={activeTab === "overview"}
        tabindex={activeTab === "overview" ? 0 : -1}
        class="inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-callout transition-colors {activeTab ===
        'overview'
          ? 'bg-accent font-medium text-on-accent'
          : 'text-text-secondary hover:text-text'}"
        onclick={() => setTab("overview")}
      >
        <IconFlame size={13} stroke={1.75} aria-hidden="true" />
        {t("rnaseq.tabOverview")}
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={activeTab === "deg"}
        tabindex={activeTab === "deg" ? 0 : -1}
        class="inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-callout transition-colors {activeTab ===
        'deg'
          ? 'bg-accent font-medium text-on-accent'
          : 'text-text-secondary hover:text-text'}"
        onclick={() => setTab("deg")}
      >
        <IconTable size={13} stroke={1.75} aria-hidden="true" />
        {t("rnaseq.tabDegExplorer")}
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={activeTab === "studio"}
        tabindex={activeTab === "studio" ? 0 : -1}
        class="inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-callout transition-colors {activeTab ===
        'studio'
          ? 'bg-accent font-medium text-on-accent'
          : 'text-text-secondary hover:text-text'}"
        onclick={() => setTab("studio")}
      >
        <IconPalette size={13} stroke={1.75} aria-hidden="true" />
        {t("rnaseq.tabFigureStudio")}
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={activeTab === "gallery"}
        tabindex={activeTab === "gallery" ? 0 : -1}
        class="inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-callout transition-colors {activeTab ===
        'gallery'
          ? 'bg-accent font-medium text-on-accent'
          : 'text-text-secondary hover:text-text'}"
        onclick={() => setTab("gallery")}
      >
        <IconPhoto size={13} stroke={1.75} aria-hidden="true" />
        {t("rnaseq.tabGallery")}
        <span class="mynx-num text-caption2 opacity-80">({allFigures.length})</span>
      </button>
    </div>

    <div class="ml-auto flex flex-wrap items-center gap-1.5">
      {#if rnaseq.resultDir}
        <CopyableText text={rnaseq.resultDir} label={baseName(rnaseq.resultDir)} />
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
      {#if hasDeResult}
        <button
          type="button"
          class="mynx-btn"
          onclick={() => void exportReproducibleRScript()}
        >
          <IconCode size={13} stroke={1.75} aria-hidden="true" />
          {t("rnaseq.exportRScriptBtn")}
        </button>
        <button
          type="button"
          class="mynx-btn"
          onclick={() => void exportMethodsMarkdown()}
        >
          <IconFileText size={13} stroke={1.75} aria-hidden="true" />
          {t("rnaseq.exportMethodsBtn")}
        </button>
      {/if}
    </div>
  </div>

  {#if !hasDeResult && activeTab !== "gallery" && activeTab !== "studio"}
    <div class="mynx-card flex flex-col items-center gap-3 p-6">
      <EmptyState
        title={t(
          partialRunOnly
            ? "rnaseq.partialRunTitle"
            : activeTab === "overview"
              ? hasCountsInput
                ? "rnaseq.overviewNeedsDeTitle"
                : "rnaseq.overviewEmptyTitle"
              : hasCountsInput
                ? "rnaseq.degNeedsDeTitle"
                : "rnaseq.degEmptyTitle",
        )}
        hint={t(
          partialRunOnly
            ? "rnaseq.partialRunHint"
            : activeTab === "overview"
              ? hasCountsInput
                ? "rnaseq.overviewNeedsDeHint"
                : "rnaseq.overviewEmptyHint"
              : hasCountsInput
                ? "rnaseq.degNeedsDeHint"
                : "rnaseq.degEmptyHint",
        )}
      />
      <button
        type="button"
        class="mynx-btn mynx-btn-primary"
        onclick={() => goStep(hasCountsInput ? "design" : "import")}
      >
        <IconArrowLeft size={13} stroke={1.75} aria-hidden="true" />
        {t(hasCountsInput ? "rnaseq.goRunDeStepBtn" : "rnaseq.goImportFirst")}
      </button>
    </div>
  {:else if activeTab === "studio"}
    <PlotsStep embedded={true} />
  {:else if activeTab === "overview"}
      <!-- KPI strip -->
      <div class="grid grid-cols-2 gap-3 lg:grid-cols-4">
        <div class="mynx-card flex flex-col gap-0.5 p-3">
          <span class="text-footnote text-text-secondary">{t("rnaseq.kpiComparisons")}</span>
          <span class="mynx-num text-title3 font-bold">{rnaseq.deSummary.length}</span>
        </div>
        <div class="mynx-card flex flex-col gap-0.5 p-3">
          <span class="text-footnote text-text-secondary">{t("rnaseq.kpiTestedGenes")}</span>
          <span class="mynx-num text-title3 font-bold">{maxTested.toLocaleString()}</span>
        </div>
        <div class="mynx-card flex flex-col gap-0.5 p-3">
          <span class="text-footnote text-danger">{t("rnaseq.kpiTotalUp")}</span>
          <span class="mynx-num text-title3 font-bold text-danger">{totalUp.toLocaleString()}</span>
        </div>
        <div class="mynx-card flex flex-col gap-0.5 p-3">
          <span class="text-footnote text-accent">{t("rnaseq.kpiTotalDown")}</span>
          <span class="mynx-num text-title3 font-bold text-accent">{totalDown.toLocaleString()}</span>
        </div>
      </div>

      <!-- Quick Next-Step Handoff Bar -->
      <div class="mynx-card flex flex-wrap items-center gap-2 px-3 py-2.5">
        <IconDna2 size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
        <span class="text-callout font-medium">{t("rnaseq.nextStepsLabel")}</span>
        <div class="ml-auto flex flex-wrap items-center gap-1.5">
          <button type="button" class="mynx-btn" onclick={() => setTab("studio")}>
            <IconPalette size={13} stroke={1.75} aria-hidden="true" />
            {t("rnaseq.tabFigureStudio")}
          </button>
          {#if enrichrState.matrixFiles.length > 0}
            <select
              aria-label={t("rnaseq.enrichrSelectRunMatrix")}
              class="mynx-input h-7 max-w-[190px] text-footnote"
              onchange={(ev) => {
                const val = ev.currentTarget.value;
                if (val) {
                  enrichrState.engineTab = "enrichr";
                  void importMatrixCsvPath(val, true).then(() => goStep("enrich"));
                  ev.currentTarget.value = "";
                }
              }}
            >
              <option value="">{t("rnaseq.enrichrSelectRunMatrix")}</option>
              {#each enrichrState.matrixFiles as mf (mf.path)}
                <option value={mf.path}>{mf.name}</option>
              {/each}
            </select>
          {/if}
          {#if enrichrState.result}
            <button
              type="button"
              class="mynx-btn"
              onclick={() => void exportEnrichrXlsxReport()}
            >
              <IconFileSpreadsheet size={13} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.enrichrExportXlsx")}
            </button>
          {/if}
          {#if rnaseq.deSummary.length > 0}
            <button
              type="button"
              class="mynx-btn mynx-btn-primary"
              onclick={() => {
                enrichrState.engineTab = "enrichr";
                void extractClustersFromActiveRun(true);
                goStep("enrich");
              }}
            >
              <IconDna2 size={13} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.enrichrQuickLaunchFromDe")}
            </button>
          {/if}
        </div>
      </div>

      <!-- Clickable DE summary table with Up/Down proportional bars -->
      {#if rnaseq.deSummary.length > 0}
        <section class="mynx-card flex flex-col">
          <div class="flex items-center gap-2 border-b border-separator px-3 py-2">
            <IconChartDots size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
            <span class="text-callout font-semibold">{t("rnaseq.deSummaryTitle")}</span>
            <span class="ml-auto text-footnote text-text-secondary">
              {t("rnaseq.clickRowInspectDeg")}
            </span>
          </div>
          <p class="mynx-table-hint px-3 py-1 text-footnote text-text-secondary">{t("layout.tableScrollHint")}</p>
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <div class="mynx-scroll-region overflow-x-auto"
            role="region" aria-label={t("rnaseq.deSummaryComparison")} tabindex="0">
            <table class="w-full min-w-max text-left text-callout">
              <thead>
                <tr class="border-b border-separator text-footnote text-text-secondary">
                  <th class="px-3 py-2 font-medium">{t("rnaseq.deSummaryComparison")}</th>
                  <th class="px-2 py-2 font-medium">{t("rnaseq.deSummaryPath")}</th>
                  <th class="px-2 py-2 font-medium">{t("rnaseq.deSummaryMethod")}</th>
                  <th class="px-2 py-2 text-right font-medium">{t("rnaseq.deSummaryTested")}</th>
                  <th class="px-2 py-2 text-right font-medium text-danger">{t("rnaseq.deSummaryUp")}</th>
                  <th class="px-2 py-2 text-right font-medium text-accent">{t("rnaseq.deSummaryDown")}</th>
                  <th class="w-36 px-3 py-2 font-medium">{t("rnaseq.deSummaryRatio")}</th>
                </tr>
              </thead>
              <tbody class="divide-y divide-separator">
                {#each rnaseq.deSummary as row (row.comparison)}
                  {@const tot = Math.max(1, row.up + row.down)}
                  {@const upPct = Math.round((row.up / tot) * 100)}
                  <tr
                    class="cursor-pointer transition-colors hover:bg-hover"
                    onclick={() => openComparisonExplorer(row.comparison)}
                  >
                    <td class="px-3 py-2 font-medium text-accent">{row.comparison}</td>
                    <td class="px-2 py-2">
                      <span
                        class="mynx-badge {row.path === 'noreplicate'
                          ? 'mynx-badge-queued'
                          : 'mynx-badge-success'}"
                      >
                        {row.path === "noreplicate"
                          ? t("rnaseq.pathNoReplicateShort")
                          : t("rnaseq.pathReplicateShort")}
                      </span>
                    </td>
                    <td class="px-2 py-2 text-footnote text-text-secondary">{row.method}</td>
                    <td class="mynx-num px-2 py-2 text-right">{row.genesTested.toLocaleString()}</td>
                    <td class="mynx-num px-2 py-2 text-right font-semibold text-danger">{row.up}</td>
                    <td class="mynx-num px-2 py-2 text-right font-semibold text-accent">{row.down}</td>
                    <td class="px-3 py-2">
                      <div class="flex h-2 w-full overflow-hidden rounded-full bg-surface-2">
                        {#if row.up + row.down > 0}
                          <div class="h-full bg-danger" style={`width: ${upPct}%`}></div>
                          <div class="h-full bg-accent" style={`width: ${100 - upPct}%`}></div>
                        {/if}
                      </div>
                    </td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        </section>
      {/if}
    {:else if activeTab === "deg"}
      <!-- ── Interactive DEG Explorer ─────────────────────────────────── -->
      <section class="mynx-card flex flex-wrap items-center gap-2.5 px-3 py-2.5">
        <select
          class="mynx-input h-8 font-medium"
          value={rnaseq.activeComparison}
          aria-label={t("rnaseq.deSummaryComparison")}
          onchange={(e) => void loadDeTable(e.currentTarget.value)}
        >
          {#each rnaseq.deSummary as row (row.comparison)}
            <option value={row.comparison}>{row.comparison}</option>
          {/each}
        </select>

        <div class="inline-flex rounded-lg border border-border bg-surface-2 p-0.5">
          <button
            type="button"
            class="rounded-md px-2 py-0.5 text-footnote {plotKind === 'volcano'
              ? 'bg-accent font-medium text-on-accent'
              : 'text-text-secondary'}"
            onclick={() => (plotKind = "volcano")}
          >
            Volcano
          </button>
          <button
            type="button"
            class="rounded-md px-2 py-0.5 text-footnote {plotKind === 'ma'
              ? 'bg-accent font-medium text-on-accent'
              : 'text-text-secondary'}"
            onclick={() => (plotKind = "ma")}
          >
            MA
          </button>
        </div>

        <div class="flex flex-wrap items-center gap-2">
          <label class="flex items-center gap-1.5 text-footnote text-text-secondary">
            <span>Adj.P &lt;</span>
            <input
              type="range"
              class="w-20 accent-accent"
              min="0.001"
              max="0.2"
              step="0.001"
              aria-label="Adjusted P threshold slider"
              bind:value={livePadj}
            />
            <input
              type="number"
              class="mynx-input mynx-num h-7 w-16"
              min="0.0001"
              max="1"
              step="0.01"
              bind:value={livePadj}
            />
          </label>
          <label class="flex items-center gap-1.5 text-footnote text-text-secondary">
            <span>|log2FC| ≥</span>
            <input
              type="range"
              class="w-20 accent-accent"
              min="0"
              max="4"
              step="0.1"
              aria-label="log2FC threshold slider"
              bind:value={liveLfc}
            />
            <input
              type="number"
              class="mynx-input mynx-num h-7 w-16"
              min="0"
              max="10"
              step="0.25"
              bind:value={liveLfc}
            />
          </label>
          <div class="flex flex-wrap items-center gap-1">
            {#each [
              { label: "0.05 / 1", p: 0.05, l: 1.0 },
              { label: "0.01 / 1.5", p: 0.01, l: 1.5 },
              { label: "0.05 / 0.58", p: 0.05, l: 0.58 },
            ] as pr (pr.label)}
              <button
                type="button"
                class="mynx-chip text-caption2 {livePadj === pr.p && liveLfc === pr.l
                  ? 'border-accent bg-accent/10 text-accent'
                  : ''}"
                onclick={() => {
                  livePadj = pr.p;
                  liveLfc = pr.l;
                }}
              >
                {pr.label}
              </button>
            {/each}
            {#if livePadj !== rnaseq.config.de.padj || liveLfc !== rnaseq.config.de.log2fc}
              <button
                type="button"
                class="mynx-btn h-6 px-2 text-caption2"
                onclick={() => {
                  const safePadj = Number.isFinite(livePadj) ? Math.min(1, Math.max(0.000001, livePadj)) : 0.05;
                  const safeLfc = Number.isFinite(liveLfc) ? Math.max(0, liveLfc) : 1.0;
                  livePadj = safePadj;
                  liveLfc = safeLfc;
                  rnaseq.config.de.padj = safePadj;
                  rnaseq.config.de.log2fc = safeLfc;
                  pushToast("success", t("rnaseq.liveThresholdsApplied", { padj: safePadj, lfc: safeLfc }));
                }}
              >
                {t("rnaseq.applyLiveThresholds")}
              </button>
            {/if}
          </div>
        </div>

        <span class="mynx-badge mynx-badge-queued mynx-num text-danger">Up {liveCounts.up}</span>
        <span class="mynx-badge mynx-badge-queued mynx-num text-accent">Down {liveCounts.down}</span>
        <span class="mynx-badge mynx-badge-queued mynx-num" title={t("rnaseq.notEvaluatedHint")}>{t("rnaseq.notEvaluated")}: {liveCounts.notEvaluated}</span>

        <button
          type="button"
          class="mynx-btn ml-auto"
          disabled={filteredRows.length === 0}
          onclick={() => void exportFilteredCsv()}
        >
          <IconDownload size={13} stroke={1.75} aria-hidden="true" />
          {t("rnaseq.exportFilteredCsv")}
        </button>
      </section>

      {#if activeComparisonSummary?.path === "noreplicate"}
        <aside class="flex items-start gap-2 rounded-xl border border-warning/35 bg-warning/8 px-3 py-2.5 text-footnote text-text-secondary" role="note">
          <IconFlame size={15} stroke={1.8} class="mt-0.5 shrink-0 text-warning" aria-hidden="true" />
          <p>{t("rnaseq.exploratoryResultNotice")}</p>
        </aside>
      {/if}

      {#if rnaseq.deTablePhase === "running"}
        <div class="mynx-card p-6 text-center text-callout text-text-secondary">
          {t("common.loading")}
        </div>
      {:else if rnaseq.deTable}
        <div class="grid grid-cols-1 gap-3 xl:grid-cols-[minmax(0,1fr)_minmax(0,1.25fr)]">
          <!-- Left: Interactive Volcano / MA SVG + Single-Gene Expression -->
          <div class="flex min-w-0 flex-col gap-3">
            <div class="mynx-card flex flex-col gap-2 p-3">
              <div class="relative overflow-hidden rounded-lg border border-separator bg-chart-canvas">
                <svg
                  viewBox="0 0 {plotGeometry.W} {plotGeometry.H}"
                  class="block w-full"
                  role="img"
                  aria-label="{plotKind === 'volcano' ? 'Volcano' : 'MA'} plot"
                >
                  <rect x="0" y="0" width={plotGeometry.W} height={plotGeometry.H} fill={COLOR_PAPER} />
                  <rect
                    x={plotGeometry.padL}
                    y={plotGeometry.padT}
                    width={plotGeometry.pw}
                    height={plotGeometry.ph}
                    fill="none"
                    stroke={COLOR_GRID}
                    stroke-width="1"
                  />
                  {#if plotGeometry.cutY !== null}
                    <line
                      x1={plotGeometry.padL}
                      y1={plotGeometry.cutY}
                      x2={plotGeometry.padL + plotGeometry.pw}
                      y2={plotGeometry.cutY}
                      stroke={COLOR_AXIS}
                      stroke-dasharray="4 3"
                      stroke-width="0.8"
                    />
                  {/if}
                  {#if plotGeometry.cutXNeg !== null && plotGeometry.cutXPos !== null}
                    <line
                      x1={plotGeometry.cutXNeg}
                      y1={plotGeometry.padT}
                      x2={plotGeometry.cutXNeg}
                      y2={plotGeometry.padT + plotGeometry.ph}
                      stroke={COLOR_AXIS}
                      stroke-dasharray="4 3"
                      stroke-width="0.8"
                    />
                    <line
                      x1={plotGeometry.cutXPos}
                      y1={plotGeometry.padT}
                      x2={plotGeometry.cutXPos}
                      y2={plotGeometry.padT + plotGeometry.ph}
                      stroke={COLOR_AXIS}
                      stroke-dasharray="4 3"
                      stroke-width="0.8"
                    />
                  {/if}

                  {#each plotGeometry.points as pt, pi (pi)}
                    <circle
                      cx={pt.cx}
                      cy={pt.cy}
                      r={rnaseq.inspectedGene === pt.gene ? 4.5 : pt.reg === "NS" ? 1.8 : 2.5}
                      fill={pt.reg === "Up" ? COLOR_UP : pt.reg === "Down" ? COLOR_DOWN : COLOR_NS}
                      fill-opacity={pt.reg === "NS" ? 0.35 : 0.85}
                      stroke={rnaseq.inspectedGene === pt.gene ? COLOR_INK : "none"}
                      stroke-width="1.2"
                      class="cursor-pointer"
                      role="button"
                      tabindex="0"
                      onmouseenter={() => (hoveredPoint = pt)}
                      onmouseleave={() => {
                        if (hoveredPoint?.gene === pt.gene) hoveredPoint = null;
                      }}
                      onclick={() => void inspectGeneExpression(pt.gene)}
                      onkeydown={(e) => {
                        if (e.key === "Enter" || e.key === " ") void inspectGeneExpression(pt.gene);
                      }}
                    />
                  {/each}

                  {#each plotGeometry.topLabels as lb (lb.gene)}
                    <text
                      x={lb.cx + 4}
                      y={lb.cy - 4}
                      font-size="9.5"
                      font-style="italic"
                      font-weight="600"
                      fill={COLOR_INK}
                    >
                      {lb.gene}
                    </text>
                  {/each}

                  <!-- Axis titles -->
                  <text
                    x={plotGeometry.padL + plotGeometry.pw / 2}
                    y={plotGeometry.H - 10}
                    text-anchor="middle"
                    font-size="11"
                    fill={COLOR_AXIS}
                  >
                    {plotKind === "volcano" ? "log2 Fold Change" : "log10(Mean Expression + 1)"}
                  </text>
                  <text
                    x="15"
                    y={plotGeometry.padT + plotGeometry.ph / 2}
                    text-anchor="middle"
                    font-size="11"
                    fill={COLOR_AXIS}
                    transform="rotate(-90, 15, {plotGeometry.padT + plotGeometry.ph / 2})"
                  >
                    {plotKind === "volcano" ? "-log10(adj. P)" : "log2 Fold Change"}
                  </text>
                </svg>
              </div>

              <!-- Hover inspector strip -->
              <div class="flex min-h-6 flex-wrap items-center gap-2 text-footnote text-text-secondary">
                {#if hoveredPoint}
                  <span class="font-semibold italic text-text">{hoveredPoint.gene}</span>
                  <span class="mynx-num">log2FC: {hoveredPoint.log2Fc.toFixed(2)}</span>
                  <span class="mynx-num">Adj.P: {formatSci(hoveredPoint.padj)}</span>
                  <span class="mynx-num">Mean: {hoveredPoint.aveExpr.toFixed(1)}</span>
                {:else}
                  <span>{t("rnaseq.volcanoHoverHint")}</span>
                {/if}
              </div>
            </div>

            <!-- Per-sample expression mini-chart for clicked gene -->
            {#if rnaseq.inspectedGene}
              <div class="mynx-card flex flex-col gap-2 p-3">
                <div class="flex flex-wrap items-center gap-2">
                  <span class="text-callout font-semibold italic">{rnaseq.inspectedGene}</span>
                  <span class="text-footnote text-text-secondary">log2(CPM + 1)</span>
                  <div class="ml-auto flex items-center gap-1">
                    <button
                      type="button"
                      class="mynx-btn h-6 px-2 text-footnote"
                      onclick={() => sendGenesToVolcanoLabels([rnaseq.inspectedGene])}
                    >
                      {t("rnaseq.sendToVolcano")}
                    </button>
                    <button
                      type="button"
                      class="mynx-btn h-6 px-2 text-footnote"
                      onclick={() => {
                        sendGenesToOverallMarkers([rnaseq.inspectedGene]);
                        openStudioFigure("overall");
                      }}
                    >
                      {t("rnaseq.addMarkerGene")}
                    </button>
                  </div>
                </div>
                {#if rnaseq.geneExprPhase === "running"}
                  <span class="text-footnote text-text-secondary">{t("common.loading")}</span>
                {:else if exprChart}
                  <div class="flex flex-col gap-1.5">
                    {#each exprChart.groups as grp, gIdx (grp)}
                      {@const gSamples = exprChart.samples.filter((s) => (s.group || "All") === grp)}
                      <div class="flex items-center gap-2 text-footnote">
                        <span class="mynx-truncate w-24 shrink-0 font-medium" title={grp}>{grp}</span>
                        <div class="relative h-5 flex-1 rounded bg-surface-2">
                          {#each gSamples as sp (sp.sample)}
                            {@const pct = Math.min(96, Math.max(2, (sp.log2Cpm / exprChart.maxVal) * 94))}
                            <span
                              class="absolute top-1/2 h-2.5 w-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full"
                              style={`left: ${pct}%; background-color: ${GROUP_COLORS[gIdx % GROUP_COLORS.length]}`}
                              title={`${sp.sample}: log2(CPM+1)=${sp.log2Cpm.toFixed(2)}, CPM=${sp.cpm.toFixed(1)}, raw=${sp.count}`}
                            ></span>
                          {/each}
                        </div>
                        <span class="mynx-num w-14 shrink-0 text-right text-caption2 text-text-secondary">
                          {(gSamples.reduce((a, b) => a + b.log2Cpm, 0) / Math.max(1, gSamples.length)).toFixed(2)}
                        </span>
                      </div>
                    {/each}
                  </div>
                {:else}
                  <span class="text-footnote text-text-secondary">{t("rnaseq.geneExprUnavailable")}</span>
                {/if}
              </div>
            {/if}
          </div>

          <!-- Right: Searchable DEG Table -->
          <div class="mynx-card flex min-w-0 flex-col">
            <div class="flex flex-wrap items-center gap-2 border-b border-separator p-2.5">
              <input
                type="search"
                class="mynx-input h-7 min-w-[140px] flex-1"
                placeholder={t("rnaseq.searchGenePlaceholder")}
                bind:value={geneQuery}
              />
              <div class="inline-flex rounded-lg border border-border bg-surface-2 p-0.5 text-footnote">
                {#each ["all", "Up", "Down", "NS", "NA"] as rf (rf)}
                  <button
                    type="button"
                    class="rounded-md px-2 py-0.5 {regFilter === rf
                      ? 'bg-accent font-medium text-on-accent'
                      : 'text-text-secondary'}"
                    onclick={() => (regFilter = rf as typeof regFilter)}
                  >
                    {rf === "all"
                      ? t("rnaseq.catAll")
                      : rf === "NA"
                        ? t("rnaseq.notEvaluated")
                        : rf}
                  </button>
                {/each}
              </div>
              <select class="mynx-input h-7 text-footnote" bind:value={sortBy} aria-label="Sort">
                <option value="padj">Adj. P ↑</option>
                <option value="abs_lfc">|log2FC| ↓</option>
                <option value="lfc_desc">log2FC ↓</option>
                <option value="lfc_asc">log2FC ↑</option>
                <option value="expr">Mean Expr ↓</option>
              </select>
            </div>

            {#if pickedGenes.length > 0}
              <div class="flex flex-wrap items-center gap-1.5 border-b border-separator bg-selected px-2.5 py-1.5 text-footnote">
                <span class="mynx-num font-medium text-accent">
                  {t("rnaseq.bulkSelectedCount", { count: pickedGenes.length })}
                </span>
                <button
                  type="button"
                  class="mynx-btn h-6 px-2 text-footnote"
                  onclick={() => sendGenesToVolcanoLabels(pickedGenes)}
                >
                  {t("rnaseq.sendToVolcano")}
                </button>
                <button
                  type="button"
                  class="mynx-btn h-6 px-2 text-footnote"
                  onclick={() => {
                    sendGenesToOverallMarkers(pickedGenes);
                    openStudioFigure("overall");
                  }}
                >
                  {t("rnaseq.sendToHeatmap")}
                </button>
                <button
                  type="button"
                  class="mynx-btn h-6 px-2 text-footnote"
                  onclick={() =>
                    sendGenesToSelectedCluster(
                      rnaseq.activeComparison || "Selected",
                      pickedGenes,
                    )}
                >
                  {t("rnaseq.sendToSelectedHeatmap")}
                </button>
                <button
                  type="button"
                  class="mynx-btn h-6 px-2 text-footnote"
                  onclick={sendPickedToEnrichr}
                >
                  {t("rnaseq.sendToEnrichr")}
                </button>
                <button
                  type="button"
                  class="mynx-btn h-6 px-2 text-footnote"
                  onclick={() => void copyPickedGenes()}
                >
                  <IconCopy size={11} stroke={1.75} aria-hidden="true" />
                  {t("common.copy")}
                </button>
                <button
                  type="button"
                  class="mynx-btn ml-auto h-6 px-2 text-footnote"
                  onclick={() => (pickedGenes = [])}
                >
                  {t("common.clear")}
                </button>
              </div>
            {/if}

            <p class="mynx-table-hint px-3 py-1 text-footnote text-text-secondary">{t("layout.tableScrollHint")}</p>
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <div class="mynx-scroll-region max-h-[460px] overflow-auto"
            role="region" aria-label={t("rnaseq.results")} tabindex="0">
              <table class="w-full min-w-max text-left text-footnote">
                <thead class="sticky top-0 z-10 border-b border-separator bg-elevated/95 text-text-secondary backdrop-blur">
                  <tr>
                    <th class="w-7 px-2 py-1.5"></th>
                    <th class="px-2 py-1.5 font-medium">Gene</th>
                    <th class="px-2 py-1.5 text-right font-medium">log2FC</th>
                    <th class="px-2 py-1.5 text-right font-medium">Adj. P</th>
                    <th class="px-2 py-1.5 text-right font-medium">Mean</th>
                    <th class="px-2 py-1.5 text-right font-medium">Reg</th>
                  </tr>
                </thead>
                <tbody class="divide-y divide-separator">
                  {#each visibleRows as row (row.gene)}
                    <tr
                      class="cursor-pointer transition-colors {rnaseq.inspectedGene === row.gene
                        ? 'bg-selected'
                        : 'hover:bg-hover'}"
                      onclick={() => void inspectGeneExpression(row.gene)}
                    >
                      <td class="px-2 py-1" onclick={(e) => e.stopPropagation()}>
                        <input
                          type="checkbox"
                          checked={pickedSet.has(row.gene)}
                          aria-label={row.gene}
                          onchange={() => togglePickGene(row.gene)}
                        />
                      </td>
                      <td class="px-2 py-1 font-medium italic">{row.gene}</td>
                      <td
                        class="mynx-num px-2 py-1 text-right font-medium {row.log2Fc >= liveLfc
                          ? 'text-danger'
                          : row.log2Fc <= -liveLfc
                            ? 'text-accent'
                            : 'text-text-secondary'}"
                      >
                        {row.log2Fc.toFixed(2)}
                      </td>
                      <td class="mynx-num px-2 py-1 text-right text-text-secondary">
                        {formatSci(row.padj)}
                      </td>
                      <td class="mynx-num px-2 py-1 text-right text-text-secondary">
                        {row.aveExpr.toFixed(1)}
                      </td>
                      <td class="px-2 py-1 text-right">
                        <span
                          class="mynx-badge {row.liveReg === 'Up'
                            ? 'mynx-badge-error'
                            : row.liveReg === 'Down'
                              ? 'mynx-badge-running'
                              : 'mynx-badge-queued'}"
                          title={row.liveReg === "NA" ? t("rnaseq.notEvaluatedHint") : undefined}
                        >
                          {row.liveReg === "NA" ? t("rnaseq.notEvaluated") : row.liveReg}
                        </span>
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
              {#if filteredRows.length > rowLimit}
                <div class="flex justify-center border-t border-separator p-2">
                  <button
                    type="button"
                    class="mynx-btn text-footnote"
                    onclick={() => (rowLimit += 250)}
                  >
                    {t("rnaseq.loadMoreRows", {
                      shown: visibleRows.length,
                      total: filteredRows.length,
                    })}
                  </button>
                </div>
              {/if}
            </div>
          </div>
        </div>
      {/if}
    {:else}
      <!-- ── Semantic Figure Gallery ──────────────────────────────────── -->
      <div class="mynx-card flex flex-col gap-3 p-3">
        <div class="flex flex-wrap items-center gap-1.5">
          {#each GALLERY_CATS as cat (cat.id)}
            {@const cnt =
              cat.id === "all"
                ? allFigures.length
                : allFigures.filter((f) => f.category === cat.id).length}
            <button
              type="button"
              class="mynx-chip {galleryCategory === cat.id
                ? 'border-accent bg-accent/10 font-medium text-accent'
                : ''}"
              onclick={() => (galleryCategory = cat.id)}
            >
              {t(cat.labelKey)}
              <span class="mynx-num text-caption2 opacity-75">({cnt})</span>
            </button>
          {/each}
        </div>

        {#if filteredFigures.length === 0}
          <p class="py-8 text-center text-callout text-text-secondary">
            {t(allFigures.length === 0 ? "rnaseq.galleryEmpty" : "rnaseq.galleryCategoryEmpty")}
          </p>
        {:else}
          <div class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3 xl:grid-cols-4">
            {#each filteredFigures as fig (fig.key)}
              <figure class="flex min-w-0 flex-col overflow-hidden rounded-lg border border-border bg-surface">
                <div class="relative flex aspect-[16/10] items-center justify-center overflow-hidden bg-surface-2/60 p-2">
                  {#if isImageName(fig.primary.name)}
                    <img
                      src={fileUrl(fig.primary.subdir, fig.primary.name)}
                      alt={fig.stem}
                      loading="lazy"
                      class="max-h-full max-w-full object-contain"
                    />
                  {:else}
                    <span class="text-callout font-semibold text-text-secondary">
                      {fig.primary.name.split(".").pop()?.toUpperCase()}
                    </span>
                  {/if}
                </div>
                <figcaption class="flex items-center gap-1.5 border-t border-separator px-2.5 py-2">
                  <div class="min-w-0 flex-1">
                    <div class="mynx-truncate text-footnote font-medium" title={fig.stem}>
                      {fig.stem}
                    </div>
                    <div class="mynx-num text-caption2 text-text-secondary">
                      {formatFileSize(fig.primary.size)}
                    </div>
                  </div>
                  <div class="flex shrink-0 items-center gap-1">
                    {#each fig.variants as v (v.name)}
                      <button
                        type="button"
                        class="mynx-badge mynx-badge-queued hover:text-accent"
                        title={v.name}
                        onclick={() => void openPath(fullPathOf(v.subdir, v.name))}
                      >
                        {v.name.split(".").pop()?.toUpperCase()}
                      </button>
                    {/each}
                  </div>
                </figcaption>
              </figure>
            {/each}
          </div>
        {/if}
      </div>
    {/if}

    {#if hasDeResult}
      <section class="mynx-card flex flex-wrap items-center justify-between gap-2.5 px-3 py-2.5">
        <div class="flex min-w-0 flex-wrap items-center gap-2 text-footnote">
          <button type="button" class="mynx-btn" onclick={() => goStep("design")}>
            <IconArrowLeft size={13} stroke={1.8} aria-hidden="true" />
            <span>{t("rnaseq.prevBtnDesign")}</span>
          </button>
          <span class="text-text-secondary">{t("rnaseq.nextHintResults")}</span>
        </div>
        <div class="ml-auto flex flex-wrap items-center gap-1.5">
          <button type="button" class="mynx-btn mynx-btn-primary" onclick={() => goStep("enrich")}>
            <span>{t("rnaseq.nextBtnEnrich")}</span>
            <IconArrowRight size={13} stroke={1.8} aria-hidden="true" />
          </button>
        </div>
      </section>
    {/if}
  </div>
