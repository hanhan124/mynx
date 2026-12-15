<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import Switch from "../../components/Switch.svelte";
  import CopyableText from "../../components/CopyableText.svelte";
  import IconArrowDown from "@tabler/icons-svelte/icons/arrow-down";
  import IconArrowLeft from "@tabler/icons-svelte/icons/arrow-left";
  import IconArrowUp from "@tabler/icons-svelte/icons/arrow-up";
  import IconChevronDown from "@tabler/icons-svelte/icons/chevron-down";
  import IconChevronUp from "@tabler/icons-svelte/icons/chevron-up";
  import IconCloud from "@tabler/icons-svelte/icons/cloud";
  import IconCopy from "@tabler/icons-svelte/icons/copy";
  import IconCpu from "@tabler/icons-svelte/icons/cpu";
  import IconDatabase from "@tabler/icons-svelte/icons/database";
  import IconDna2 from "@tabler/icons-svelte/icons/dna-2";
  import IconDownload from "@tabler/icons-svelte/icons/download";
  import IconExternalLink from "@tabler/icons-svelte/icons/external-link";
  import IconFileImport from "@tabler/icons-svelte/icons/file-import";
  import IconFileSpreadsheet from "@tabler/icons-svelte/icons/file-spreadsheet";
  import IconFolderOpen from "@tabler/icons-svelte/icons/folder-open";
  import IconListSearch from "@tabler/icons-svelte/icons/list-search";
  import IconPlayerPlay from "@tabler/icons-svelte/icons/player-play";
  import IconPlayerStop from "@tabler/icons-svelte/icons/player-stop";
  import IconPlus from "@tabler/icons-svelte/icons/plus";
  import IconRefresh from "@tabler/icons-svelte/icons/refresh";
  import IconTableExport from "@tabler/icons-svelte/icons/table-export";
  import IconTerminal from "@tabler/icons-svelte/icons/terminal-2";
  import IconTrash from "@tabler/icons-svelte/icons/trash";
  import { onMount } from "svelte";
  import { t } from "../../app/i18n.svelte";
  import { app, pushToast } from "../../app/state.svelte";
  import { openExternal, openPath } from "../../app/tauri.js";
  import type { EnrichrPortal } from "../../lib/contracts/generated/rnaseq/EnrichrPortal.js";
  import EnrichPlotPreview from "./EnrichPlotPreview.svelte";
  import {
    ENRICHR_PORTALS,
    ENRICHR_PRESETS,
    LOCAL_ENRICH_DATABASES,
    LOCAL_ENRICH_ORGANISMS,
    buildCompareClusterMatrix,
    estimateEnrichrBatch,
    hasEnsemblLikeIds,
    parseGeneEntries,
    portalMetaOf,
  } from "./enrichr-model.js";
  import {
    addCustomCluster,
    applyLibraryPreset,
    cancelEnrichmentAnalysis,
    clearClusters,
    downloadOfficialTsvForCluster,
    enrichrState,
    exportEnrichrCsv,
    exportEnrichrXlsxReport,
    extractClustersFromActiveRun,
    importConfigGeneClusters,
    importExistingUserListId,
    importMatrixCsvPath,
    importMultiClusterText,
    loadEnrichrCatalog,
    lookupGenemap,
    moveCluster,
    pickAndImportMatrixCsv,
    removeCluster,
    runEnrichmentAnalysis,
    runLocalEnrichment,
    selectCatalogLibraries,
    setEnrichrPortal,
    toggleEnrichrLibrary,
    toggleExtractComparison,
    toggleLocalDatabase,
  } from "./enrichr-state.svelte";
  import { replicationRegimeOf } from "./model.js";
  import { canGoStep, currentRunDirCandidate, goStep, rnaseq } from "./state.svelte";

  /**
   * Step 4 — Full Enrichr / modEnrichr / Speedrichr functional enrichment &
   * multi-cluster comparison workbench.
   */

  let activeClusterId = $state("");
  let batchOpen = $state(false);
  let batchText = $state("");
  let importListIdInput = $state("");
  let importListNameInput = $state("");
  let bgEditorOpen = $state(false);
  let bgText = $state("");
  let tableSortBy = $state<"padj" | "combined" | "odds" | "ratio">("padj");
  let setupCollapsed = $state(false);
  let catalogLimit = $state(150);
  let localSearch = $state("");

  $effect(() => {
    const sp = rnaseq.config.input.species;
    if (sp && sp !== "none" && LOCAL_ENRICH_ORGANISMS.some((o) => o.id === sp)) {
      enrichrState.localOrganism = sp;
    }
  });

  $effect(() => {
    if (rnaseq.deSummary.length === 0) return;
    const valid = rnaseq.deSummary.some((r) => r.comparison === enrichrState.localComparison);
    if (!valid) {
      enrichrState.localComparison = rnaseq.deSummary[0].comparison;
    }
  });

  const filteredLocalTerms = $derived.by(() => {
    const terms = enrichrState.localResult?.terms ?? [];
    const q = localSearch.trim().toLowerCase();
    if (!q) return terms;
    return terms.filter(
      (tm) =>
        tm.description.toLowerCase().includes(q) ||
        tm.database.toLowerCase().includes(q) ||
        tm.id.toLowerCase().includes(q) ||
        tm.genes.some((g) => g.toLowerCase().includes(q)),
    );
  });

  onMount(() => {
    if (!enrichrState.catalog && enrichrState.catalogPhase !== "running") {
      void loadEnrichrCatalog(false);
    }
    if (!activeClusterId && enrichrState.clusters.length > 0) {
      activeClusterId = enrichrState.clusters[0].id;
    }
  });

  $effect(() => {
    if (
      enrichrState.clusters.length > 0 &&
      !enrichrState.clusters.some((c) => c.id === activeClusterId)
    ) {
      activeClusterId = enrichrState.clusters[0].id;
    }
  });

  const activePortalMeta = $derived(portalMetaOf(enrichrState.portal));
  const running = $derived(enrichrState.status === "running");
  const activeRunDir = $derived(currentRunDirCandidate());
  const regimeInfo = $derived(replicationRegimeOf(rnaseq.config));
  const configClusterCount = $derived(Object.keys(rnaseq.config.gene_clusters).length);
  const exploratoryLocalComparison = $derived(
    rnaseq.deSummary.find((row) => row.comparison === enrichrState.localComparison && row.path === "noreplicate"),
  );
  const exploratoryExtractComparisons = $derived(
    rnaseq.deSummary.filter(
      (row) => row.path === "noreplicate" &&
        (enrichrState.extractComparisons.length === 0 || enrichrState.extractComparisons.includes(row.comparison)),
    ),
  );
  const runProgress = $derived.by(() => {
    const active = app.tasks.find(
      (tk) => tk.kind === "rnaseqEnrich" && tk.status === "running",
    );
    return active?.progress ?? null;
  });
  let selectedMatrixPath = $state("");
  let logsOpen = $state(false);
  let enrichLogEl: HTMLDivElement | null = $state(null);

  const nonEmptyClusters = $derived(
    enrichrState.clusters.filter((c) => c.genes.length > 0 || c.userListId != null),
  );
  const ensemblWarning = $derived(hasEnsemblLikeIds(enrichrState.clusters));
  const batchEstimate = $derived(
    estimateEnrichrBatch(
      nonEmptyClusters.length,
      enrichrState.selectedLibraries.length,
      enrichrState.selectedLibraries.length >= 40 ? 250 : 150,
    ),
  );

  $effect(() => {
    void enrichrState.logs.length;
    if (!logsOpen || !enrichLogEl) return;
    requestAnimationFrame(() => enrichLogEl?.scrollTo({ top: enrichLogEl.scrollHeight }));
  });

  async function copyEnrichLogs(): Promise<void> {
    try {
      await navigator.clipboard.writeText(enrichrState.logs.map((x) => x.message).join("\n"));
      pushToast("success", t("rnaseq.logCopied"));
    } catch {
      pushToast("error", t("copy.failed"));
    }
  }

  function formatEta(seconds: number): string {
    if (seconds < 60) return `~${seconds}s`;
    const mins = Math.ceil(seconds / 60);
    return `~${mins}m`;
  }

  const selectedCluster = $derived(
    enrichrState.clusters.find((c) => c.id === activeClusterId) ?? null,
  );

  const filteredCatalogLibs = $derived.by(() => {
    const cat = enrichrState.catalog;
    if (!cat) return [];
    const q = enrichrState.catalogSearch.trim().toLowerCase();
    const catId = enrichrState.catalogCategoryId;
    return cat.libraries.filter((lib) => {
      if (catId !== null && lib.categoryId !== catId) return false;
      if (q && !lib.libraryName.toLowerCase().includes(q)) return false;
      return true;
    });
  });

  const compareMatrix = $derived(
    buildCompareClusterMatrix(enrichrState.result, {
      libraryFilter: enrichrState.plotLibraryFilter,
      padjCutoff: enrichrState.plotPadjCutoff,
      topN: Math.max(enrichrState.plotTopN, 20),
      metric: enrichrState.plotMetric,
      maxTotalRows: 120,
    }),
  );

  const detailedRows = $derived.by(() => {
    const res = enrichrState.result;
    if (!res) return [];
    const clFilter = enrichrState.selectedClusterFilter;
    const libFilter = enrichrState.plotLibraryFilter;
    const q = enrichrState.resultSearch.trim().toLowerCase();
    const out: Array<{
      clusterName: string;
      userListId: number | null;
      shareUrl: string | null;
      library: string;
      rank: number;
      termName: string;
      pValue: number;
      adjustedPValue: number;
      oddsRatio: number;
      oddsRatioInfinite: boolean;
      combinedScore: number;
      combinedScoreInfinite: boolean;
      overlapCount: number;
      geneRatio: number;
      overlapGenes: string[];
    }> = [];

    for (const cl of res.clusters) {
      if (clFilter && cl.clusterName !== clFilter) continue;
      for (const tm of cl.terms) {
        if (libFilter && tm.library !== libFilter) continue;
        if (
          q &&
          !tm.termName.toLowerCase().includes(q) &&
          !tm.library.toLowerCase().includes(q) &&
          !tm.overlapGenes.some((g) => g.toLowerCase().includes(q))
        ) {
          continue;
        }
        out.push({
          clusterName: cl.clusterName,
          userListId: cl.userListId ?? null,
          shareUrl: cl.shareUrl ?? null,
          library: tm.library,
          rank: tm.rank,
          termName: tm.termName,
          pValue: tm.pValue,
          adjustedPValue: tm.adjustedPValue,
          oddsRatio: tm.oddsRatio,
          oddsRatioInfinite: tm.oddsRatioInfinite,
          combinedScore: tm.combinedScore,
          combinedScoreInfinite: tm.combinedScoreInfinite,
          overlapCount: tm.overlapCount,
          geneRatio: tm.geneRatio,
          overlapGenes: tm.overlapGenes,
        });
      }
    }

    out.sort((a, b) => {
      if (tableSortBy === "combined") {
        const av = a.combinedScoreInfinite ? 1e30 : a.combinedScore;
        const bv = b.combinedScoreInfinite ? 1e30 : b.combinedScore;
        return bv - av;
      }
      if (tableSortBy === "odds") {
        const av = a.oddsRatioInfinite ? 1e30 : a.oddsRatio;
        const bv = b.oddsRatioInfinite ? 1e30 : b.oddsRatio;
        return bv - av;
      }
      if (tableSortBy === "ratio") {
        return b.geneRatio - a.geneRatio;
      }
      return a.adjustedPValue - b.adjustedPValue;
    });

    return out.slice(0, 400);
  });

  const filteredGenemapLibs = $derived.by(() => {
    const gm = enrichrState.genemapResult;
    if (!gm) return [];
    const q = enrichrState.genemapSearch.trim().toLowerCase();
    return Object.entries(gm.libraries)
      .map(([lib, rawTerms]) => {
        const terms = rawTerms ?? [];
        const matched = q
          ? terms.filter(
              (tm) => tm.toLowerCase().includes(q) || lib.toLowerCase().includes(q),
            )
          : terms;
        return [lib, matched] as [string, string[]];
      })
      .filter(([, terms]) => terms.length > 0)
      .sort((a, b) => b[1].length - a[1].length);
  });

  function updateClusterGenes(clusterId: string, text: string): void {
    const found = enrichrState.clusters.find((c) => c.id === clusterId);
    if (!found) return;
    found.genes = parseGeneEntries(text);
    found.userListId = null;
    found.shortId = null;
  }

  function applyBatchImport(replace: boolean): void {
    const count = importMultiClusterText(batchText, replace);
    if (count > 0) {
      batchText = "";
      batchOpen = false;
    }
  }

  function applyCustomBg(): void {
    enrichrState.backgroundGenes = parseGeneEntries(bgText);
    enrichrState.backgroundSourceLabel =
      enrichrState.backgroundGenes.length > 0
        ? t("rnaseq.enrichrBgCustom", { count: enrichrState.backgroundGenes.length })
        : "";
    bgEditorOpen = false;
  }

  function formatSci(val: number, isInf = false): string {
    if (isInf || !Number.isFinite(val)) return "∞";
    if (val === 0) return "0";
    if (val < 1e-3 || val >= 1e4) return val.toExponential(2);
    return val.toFixed(4);
  }

  function categoryName(catId: number): string {
    const found = enrichrState.catalog?.categories.find((c) => c.categoryId === catId);
    return found ? found.name : String(catId);
  }
</script>

<div class="flex min-w-0 flex-col gap-3 pb-2">
  <!-- ── Engine Mode Switcher (Online Enrichr vs Local Offline ORA / GSEA) ── -->
  <div class="mynx-card flex flex-wrap items-center gap-2 px-3 py-2">
    {#if regimeInfo.regime === "all_noreplicate"}
      <span class="mynx-badge mynx-badge-queued">
        {t("rnaseq.enrichNoRepNote")}
      </span>
    {/if}
    <div
      role="tablist"
      aria-label={t("rnaseq.enrich")}
      class="inline-flex rounded-lg border border-border bg-surface-2 p-0.5"
    >
      <button
        type="button"
        role="tab"
        aria-selected={enrichrState.engineTab === "enrichr"}
        class="inline-flex items-center gap-1.5 rounded-md px-3 py-1 text-callout transition-colors {enrichrState.engineTab ===
        'enrichr'
          ? 'bg-accent font-medium text-on-accent'
          : 'text-text-secondary hover:text-text'}"
        onclick={() => (enrichrState.engineTab = "enrichr")}
      >
        <IconCloud size={13} stroke={1.75} aria-hidden="true" />
        {t("rnaseq.enrichModeOnline")}
      </button>
      <button
        type="button"
        role="tab"
        aria-selected={enrichrState.engineTab === "local"}
        class="inline-flex items-center gap-1.5 rounded-md px-3 py-1 text-callout transition-colors {enrichrState.engineTab ===
        'local'
          ? 'bg-accent font-medium text-on-accent'
          : 'text-text-secondary hover:text-text'}"
        onclick={() => (enrichrState.engineTab = "local")}
      >
        <IconCpu size={13} stroke={1.75} aria-hidden="true" />
        {t("rnaseq.enrichModeLocal")}
      </button>
    </div>

    {#if enrichrState.engineTab === "enrichr" && enrichrState.result}
      <button
        type="button"
        class="mynx-btn ml-auto"
        onclick={() => (setupCollapsed = !setupCollapsed)}
      >
        {#if setupCollapsed}
          <IconChevronDown size={13} stroke={1.75} aria-hidden="true" />
          {t("rnaseq.enrichrExpandSetup")}
        {:else}
          <IconChevronUp size={13} stroke={1.75} aria-hidden="true" />
          {t("rnaseq.enrichrCollapseSetup")}
        {/if}
      </button>
    {/if}
  </div>

  {#if enrichrState.engineTab === "local"}
    <!-- ── Local Offline clusterProfiler ORA & GSEA Workbench ───────────── -->
    <section class="mynx-card flex flex-col gap-3 p-3">
      <div class="flex flex-wrap items-center gap-2 border-b border-separator pb-2">
        <IconCpu size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
        <span class="text-callout font-semibold">{t("rnaseq.localEnrichTitle")}</span>
        <div class="ml-auto inline-flex rounded-lg border border-border bg-surface-2 p-0.5">
          <button
            type="button"
            class="rounded-md px-2.5 py-0.5 text-footnote {enrichrState.localMode === 'gsea'
              ? 'bg-accent font-medium text-on-accent'
              : 'text-text-secondary'}"
            onclick={() => (enrichrState.localMode = "gsea")}
          >
            GSEA
          </button>
          <button
            type="button"
            class="rounded-md px-2.5 py-0.5 text-footnote {enrichrState.localMode === 'ora'
              ? 'bg-accent font-medium text-on-accent'
              : 'text-text-secondary'}"
            onclick={() => (enrichrState.localMode = "ora")}
          >
            ORA
          </button>
        </div>
      </div>

      <p class="text-footnote text-text-secondary">
        {enrichrState.localMode === "gsea"
          ? t("rnaseq.localGseaHint")
          : t("rnaseq.localOraHint")}
      </p>

      <div class="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-4">
        <label class="flex flex-col gap-1">
          <span class="text-footnote text-text-secondary">{t("rnaseq.deSummaryComparison")}</span>
          <select class="mynx-input" bind:value={enrichrState.localComparison}>
            {#if rnaseq.deSummary.length === 0}
              <option value="">{t("rnaseq.localEnrichNeedComparison")}</option>
            {:else}
              {#each rnaseq.deSummary as row (row.comparison)}
                <option value={row.comparison}>{row.comparison}</option>
              {/each}
            {/if}
          </select>
        </label>

        {#if exploratoryLocalComparison}
          <aside class="sm:col-span-2 lg:col-span-4 flex items-start gap-2 rounded-xl border border-warning/35 bg-warning/8 px-3 py-2.5 text-footnote text-text-secondary" role="note">
            <IconCpu size={15} stroke={1.8} class="mt-0.5 shrink-0 text-warning" aria-hidden="true" />
            <p>{t("rnaseq.exploratoryEnrichmentNotice", { comparison: exploratoryLocalComparison.comparison })}</p>
          </aside>
        {/if}

        <label class="flex flex-col gap-1">
          <span class="text-footnote text-text-secondary">{t("rnaseq.localOrganism")}</span>
          <select class="mynx-input" bind:value={enrichrState.localOrganism}>
            {#each LOCAL_ENRICH_ORGANISMS as org (org.id)}
              <option value={org.id}>{org.label}</option>
            {/each}
          </select>
        </label>

        <label class="flex flex-col gap-1">
          <span class="text-footnote text-text-secondary">{t("rnaseq.localGeneIdType")}</span>
          <select class="mynx-input" bind:value={enrichrState.localGeneIdType}>
            <option value="auto">Auto (Symbol / Ensembl / Entrez)</option>
            <option value="symbol">Gene Symbol</option>
            <option value="ensembl">Ensembl ID</option>
            <option value="entrez">Entrez ID</option>
          </select>
        </label>

        {#if enrichrState.localMode === "ora"}
          <label class="flex flex-col gap-1">
            <span class="text-footnote text-text-secondary">{t("rnaseq.localDirection")}</span>
            <select class="mynx-input" bind:value={enrichrState.localDirection}>
              <option value="up">Up-regulated</option>
              <option value="down">Down-regulated</option>
              <option value="both">Up + Down</option>
            </select>
          </label>
        {:else}
          <label class="flex flex-col gap-1">
            <span class="text-footnote text-text-secondary">{t("rnaseq.localGseaRankMetric")}</span>
            <select class="mynx-input" bind:value={enrichrState.localRankMetric}>
              <option value="stat">{t("rnaseq.gseaRankStat")}</option>
              <option value="log2fc">{t("rnaseq.gseaRankLfc")}</option>
              <option value="signed_p">{t("rnaseq.gseaRankSignedP")}</option>
            </select>
          </label>
        {/if}
      </div>

      <!-- iDEP Gene Set Size Bounds & Significance Cutoffs -->
      <div class="grid grid-cols-2 gap-3 sm:grid-cols-4">
        <label class="flex flex-col gap-1">
          <span class="text-caption2 text-text-secondary">{t("rnaseq.localMinGsSize")}</span>
          <input
            type="number"
            class="mynx-input mynx-num h-7"
            min="3"
            max="200"
            bind:value={enrichrState.localMinGsSize}
          />
        </label>
        <label class="flex flex-col gap-1">
          <span class="text-caption2 text-text-secondary">{t("rnaseq.localMaxGsSize")}</span>
          <input
            type="number"
            class="mynx-input mynx-num h-7"
            min="50"
            max="5000"
            step="50"
            bind:value={enrichrState.localMaxGsSize}
          />
        </label>
        <label class="flex flex-col gap-1">
          <span class="text-caption2 text-text-secondary">Top N</span>
          <input
            type="number"
            class="mynx-input mynx-num h-7"
            min="5"
            max="50"
            bind:value={enrichrState.localTopN}
          />
        </label>
        {#if enrichrState.localMode === "ora"}
          <label class="flex flex-col gap-1">
            <span class="text-caption2 text-text-secondary">FDR (q ≤)</span>
            <input
              type="number"
              class="mynx-input mynx-num h-7"
              min="0.001"
              max="1"
              step="0.05"
              bind:value={enrichrState.localQvalueCutoff}
            />
          </label>
        {:else}
          <label class="flex flex-col gap-1">
            <span class="text-caption2 text-text-secondary">P ≤</span>
            <input
              type="number"
              class="mynx-input mynx-num h-7"
              min="0.001"
              max="1"
              step="0.01"
              bind:value={enrichrState.localPvalueCutoff}
            />
          </label>
        {/if}
      </div>

      <div class="flex flex-wrap items-center gap-2">
        <span class="text-footnote text-text-secondary">{t("rnaseq.localDatabases")}:</span>
        {#each LOCAL_ENRICH_DATABASES as db (db)}
          {@const active = enrichrState.localDatabases.includes(db)}
          <button
            type="button"
            aria-pressed={active}
            class="mynx-chip {active ? 'border-accent bg-accent/10 font-medium text-accent' : ''}"
            onclick={() => toggleLocalDatabase(db)}
          >
            {db}
          </button>
        {/each}

        {#if enrichrState.localMode === "ora"}
          <label class="ml-auto flex items-center gap-1.5 text-footnote text-text-secondary">
            <span>P ≤</span>
            <input
              type="number"
              step="0.01"
              min="0.001"
              max="1"
              class="mynx-input mynx-num h-7 w-16"
              bind:value={enrichrState.localPvalueCutoff}
            />
          </label>
        {/if}

        <div class={enrichrState.localMode === "gsea" ? "ml-auto" : ""}>
          {#if enrichrState.localStatus === "running"}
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
              disabled={rnaseq.deSummary.length === 0}
              onclick={() => void runLocalEnrichment()}
            >
              <IconPlayerPlay size={13} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.localRunBtn", { mode: enrichrState.localMode.toUpperCase() })}
            </button>
          {/if}
        </div>
      </div>

      {#if enrichrState.localLogs.length > 0}
        <details open={enrichrState.localStatus === "running" || enrichrState.localStatus === "failed"}>
          <summary class="cursor-pointer text-footnote text-text-secondary">
            {t("rnaseq.logTitle", { count: enrichrState.localLogs.length })}
          </summary>
          <div class="mynx-mono mt-1.5 max-h-[160px] overflow-y-auto rounded-lg border border-separator bg-surface-2 p-2 text-footnote">
            {#each enrichrState.localLogs as line, idx (idx)}
              <div
                class="whitespace-pre-wrap {line.level === 'error'
                  ? 'text-danger'
                  : line.level === 'warning'
                    ? 'text-warning'
                    : 'text-text-secondary'}"
              >
                {line.message}
              </div>
            {/each}
          </div>
        </details>
      {/if}
    </section>

    {#if enrichrState.localResult}
      <section class="mynx-card flex flex-col gap-3 p-3">
        <div class="flex flex-wrap items-center gap-2 border-b border-separator pb-2">
          <span class="text-callout font-semibold">
            {enrichrState.localResult.mode.toUpperCase()} · {enrichrState.localResult.comparison}
          </span>
          <span class="mynx-badge mynx-badge-success mynx-num">
            {enrichrState.localResult.terms.length} terms
          </span>
          {#if enrichrState.localResult.savedDir}
            <button
              type="button"
              class="mynx-btn ml-auto"
              onclick={() =>
                enrichrState.localResult?.savedDir &&
                void openPath(enrichrState.localResult.savedDir)}
            >
              <IconFolderOpen size={13} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.openResults")}
            </button>
          {/if}
        </div>

        {#if enrichrState.localResult.plotFiles.length > 0}
          <div class="grid grid-cols-1 gap-3 md:grid-cols-2">
            {#each enrichrState.localResult.plotFiles as pf (pf)}
              {#if pf.toLowerCase().endsWith(".png") || pf.toLowerCase().endsWith(".svg")}
                <figure class="flex flex-col overflow-hidden rounded-lg border border-separator bg-surface-2/40 p-2">
                  <img
                    src={`${convertFileSrc(pf)}?v=${enrichrState.localResultRevision}`}
                    alt={pf}
                    class="max-h-[360px] w-full object-contain"
                  />
                </figure>
              {/if}
            {/each}
          </div>
        {/if}

        <input
          type="search"
          class="mynx-input h-8 max-w-sm"
          placeholder={t("rnaseq.enrichrSearchTerms")}
          bind:value={localSearch}
        />

        <div class="max-h-[380px] overflow-auto">
          <table class="w-full text-left text-footnote">
            <thead class="sticky top-0 border-b border-separator bg-elevated/95 text-text-secondary">
              <tr>
                <th class="px-2 py-1.5 font-medium">DB</th>
                <th class="px-2 py-1.5 font-medium">Term</th>
                {#if enrichrState.localResult.mode === "gsea"}
                  <th class="px-2 py-1.5 text-right font-medium">NES</th>
                {/if}
                <th class="px-2 py-1.5 text-right font-medium">Adj. P</th>
                <th class="px-2 py-1.5 text-right font-medium">Count</th>
                <th class="px-2 py-1.5 font-medium">Genes</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-separator">
              {#each filteredLocalTerms.slice(0, 200) as term, ti (`${term.database}-${term.id}-${ti}`)}
                <tr class="hover:bg-hover">
                  <td class="px-2 py-1.5 text-text-secondary">{term.database}</td>
                  <td class="px-2 py-1.5 font-medium">{term.description}</td>
                  {#if enrichrState.localResult.mode === "gsea"}
                    <td
                      class="mynx-num px-2 py-1.5 text-right font-semibold {(term.nes ?? 0) >= 0
                        ? 'text-danger'
                        : 'text-accent'}"
                    >
                      {term.nes != null && Number.isFinite(term.nes) ? term.nes.toFixed(2) : "—"}
                    </td>
                  {/if}
                  <td class="mynx-num px-2 py-1.5 text-right">{formatSci(term.padj)}</td>
                  <td class="mynx-num px-2 py-1.5 text-right">{term.count}</td>
                  <td class="px-2 py-1.5 text-caption2 text-text-secondary">
                    {term.genes.slice(0, 8).join(", ")}{term.genes.length > 8
                      ? ` +${term.genes.length - 8}`
                      : ""}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </section>
    {/if}
  {:else}
  <!-- ── Online Enrichr / Speedrichr Setup (collapsible once results exist) ── -->
  {#if !setupCollapsed || !enrichrState.result}
  <!-- ── 1. Portal + Source Extraction Card ───────────────────────────────── -->
  <section
    class="mynx-card flex flex-col gap-3 p-3 transition-colors {rnaseq.dragOver
      ? 'border-accent bg-accent/10'
      : ''}"
  >
    <div class="flex flex-wrap items-center gap-2 border-b border-border pb-2">
      <IconDna2 size={16} stroke={1.75} class="text-accent" aria-hidden="true" />
      <h2 class="text-callout font-semibold">{t("rnaseq.enrichrHeader")}</h2>

      <div class="ml-auto flex flex-wrap items-center gap-2">
        <label for="enrichr-portal" class="text-footnote text-text-secondary">
          {t("rnaseq.enrichrPortalLabel")}
        </label>
        <select
          id="enrichr-portal"
          class="mynx-input h-8"
          value={enrichrState.portal}
          onchange={(e) =>
            void setEnrichrPortal((e.currentTarget as HTMLSelectElement).value as EnrichrPortal)}
        >
          {#each ENRICHR_PORTALS as p (p.id)}
            <option value={p.id}>{p.label}</option>
          {/each}
        </select>
      </div>
    </div>

    <!-- DE / Run Cluster Extraction Bar (flat hairline section, no nested box) -->
    <div class="flex flex-col gap-2 border-t border-border pt-2.5">
      <div class="flex flex-wrap items-center gap-2">
        <span class="text-callout font-medium">{t("rnaseq.enrichrFromRnaseq")}</span>
        {#if activeRunDir}
          <CopyableText text={activeRunDir} label={activeRunDir} />
        {:else}
          <span class="text-callout text-text-secondary">{t("rnaseq.enrichrNoActiveRun")}</span>
        {/if}
        <div class="ml-auto flex flex-wrap items-center gap-2">
          {#if enrichrState.matrixFiles.length > 0}
            <select
              class="mynx-input h-8 max-w-[220px]"
              bind:value={selectedMatrixPath}
              onchange={() => {
                if (selectedMatrixPath) {
                  void importMatrixCsvPath(selectedMatrixPath, true);
                }
              }}
            >
              <option value="">{t("rnaseq.enrichrSelectRunMatrix")}</option>
              {#each enrichrState.matrixFiles as mf (mf.path)}
                <option value={mf.path}>{mf.name}</option>
              {/each}
            </select>
          {/if}
          <button
            type="button"
            class="mynx-btn shrink-0"
            onclick={() => void pickAndImportMatrixCsv()}
          >
            <IconFileImport size={13} stroke={1.75} aria-hidden="true" />
            {t("rnaseq.enrichrImportMatrixBtn")}
          </button>
          {#if configClusterCount > 0}
            <button
              type="button"
              class="mynx-btn shrink-0"
              onclick={() => importConfigGeneClusters()}
            >
              {t("rnaseq.enrichrImportConfigClusters", { count: configClusterCount })}
            </button>
          {/if}
          <button
            type="button"
            class="mynx-btn mynx-btn-primary shrink-0"
            disabled={!activeRunDir}
            onclick={() => void extractClustersFromActiveRun(false)}
          >
            <IconPlus size={13} stroke={1.75} aria-hidden="true" />
            {t("rnaseq.enrichrExtractDeBtn")}
          </button>
        </div>
      </div>

      <div class="flex flex-wrap items-center gap-4 text-footnote">
        <div class="flex items-center gap-1.5">
          <Switch
            checked={enrichrState.extractIncludeUp}
            onchange={(v) => (enrichrState.extractIncludeUp = v)}
            label="DE Up"
          />
          <span>Up</span>
        </div>
        <div class="flex items-center gap-1.5">
          <Switch
            checked={enrichrState.extractIncludeDown}
            onchange={(v) => (enrichrState.extractIncludeDown = v)}
            label="DE Down"
          />
          <span>Down</span>
        </div>
        <div class="flex items-center gap-1.5">
          <Switch
            checked={enrichrState.extractIncludeCombined}
            onchange={(v) => (enrichrState.extractIncludeCombined = v)}
            label="DE Up+Down"
          />
          <span>Up+Down</span>
        </div>
        <div class="flex items-center gap-1.5">
          <Switch
            checked={enrichrState.extractIncludeGeneClusters}
            onchange={(v) => (enrichrState.extractIncludeGeneClusters = v)}
            label="Gene clusters"
          />
          <span>{t("rnaseq.enrichrIncludeClusters")}</span>
        </div>
        <div class="flex items-center gap-1.5">
          <Switch
            checked={enrichrState.extractIncludeBackground}
            onchange={(v) => (enrichrState.extractIncludeBackground = v)}
            label="Background"
          />
          <span>{t("rnaseq.enrichrIncludeBg")}</span>
        </div>

        <label class="flex items-center gap-1 text-text-secondary">
          <span>Adj.P ≤</span>
          <input
            type="text"
            placeholder="auto"
            class="mynx-input h-7 w-16"
            bind:value={enrichrState.extractPadj}
          />
        </label>
        <label class="flex items-center gap-1 text-text-secondary">
          <span>|log2FC| ≥</span>
          <input
            type="text"
            placeholder="auto"
            class="mynx-input h-7 w-16"
            bind:value={enrichrState.extractLog2fc}
          />
        </label>
        <label class="flex items-center gap-1 text-text-secondary">
          <span>Top N</span>
          <input
            type="text"
            placeholder="all"
            class="mynx-input h-7 w-16"
            bind:value={enrichrState.extractTopN}
          />
        </label>
      </div>

      {#if rnaseq.deSummary.length > 1}
        <div class="flex flex-wrap items-center gap-1.5 text-footnote">
          <span class="text-text-secondary">{t("rnaseq.enrichrComparisonFilter")}:</span>
          {#each rnaseq.deSummary as row (row.comparison)}
            {@const chosen = enrichrState.extractComparisons.includes(row.comparison)}
            <button
              type="button"
              class="rounded-full border px-2.5 py-0.5 transition-colors {chosen
                ? 'border-accent bg-accent/15 font-medium text-accent'
                : 'border-border bg-surface-2 text-text-secondary hover:text-text-primary'}"
              onclick={() => toggleExtractComparison(row.comparison)}
            >
              {row.comparison}
            </button>
          {/each}
          {#if enrichrState.extractComparisons.length > 0}
            <button
              type="button"
              class="text-footnote text-text-secondary underline hover:text-text-primary"
              onclick={() => (enrichrState.extractComparisons = [])}
            >
              {t("rnaseq.enrichrAllComparisons")}
            </button>
          {/if}
        </div>
      {/if}

      {#if exploratoryExtractComparisons.length > 0}
        <aside class="flex items-start gap-2 rounded-xl border border-warning/35 bg-warning/8 px-3 py-2.5 text-footnote text-text-secondary" role="note">
          <IconCpu size={15} stroke={1.8} class="mt-0.5 shrink-0 text-warning" aria-hidden="true" />
          <p>
            {t("rnaseq.exploratoryEnrichmentNotice", {
              comparison: exploratoryExtractComparisons.map((row) => row.comparison).join(", "),
            })}
          </p>
        </aside>
      {/if}

      <p class="text-caption1 text-text-secondary">
        {t("rnaseq.enrichrMatrixDropHint")}
      </p>
      {#if ensemblWarning}
        <p class="text-footnote text-warning" role="status">
          {t("rnaseq.enrichrEnsemblWarning")}
        </p>
      {/if}
    </div>

    <!-- Speedrichr Custom Background Bar -->
    <div class="flex flex-wrap items-center gap-2 border-t border-border pt-2 text-footnote">
      <span class="font-medium">{t("rnaseq.enrichrBgTitle")}:</span>
      {#if !activePortalMeta.supportsBackground}
        <span class="text-text-secondary">{t("rnaseq.enrichrBgUnsupportedPortal")}</span>
      {:else if enrichrState.backgroundGenes.length > 0}
        <span class="mynx-badge mynx-badge-success">
          {enrichrState.backgroundSourceLabel ||
            t("rnaseq.enrichrBgCustom", { count: enrichrState.backgroundGenes.length })}
        </span>
        <button
          type="button"
          class="mynx-btn"
          onclick={() => {
            enrichrState.backgroundGenes = [];
            enrichrState.backgroundSourceLabel = "";
          }}
        >
          {t("common.clear")}
        </button>
      {:else}
        <span class="text-text-secondary">{t("rnaseq.enrichrBgDefaultGenome")}</span>
      {/if}
      {#if activePortalMeta.supportsBackground}
        <button
          type="button"
          class="mynx-btn ml-auto shrink-0"
          onclick={() => {
            bgText = enrichrState.backgroundGenes.join("\n");
            bgEditorOpen = !bgEditorOpen;
          }}
        >
          {t("rnaseq.enrichrEditBg")}
        </button>
      {/if}
    </div>

    {#if bgEditorOpen && activePortalMeta.supportsBackground}
      <div class="flex flex-col gap-2 border-t border-border pt-2.5">
        <textarea
          rows="4"
          class="mynx-input w-full mynx-mono text-footnote"
          placeholder={t("rnaseq.enrichrBgPlaceholder")}
          bind:value={bgText}
        ></textarea>
        <div class="flex justify-end gap-2">
          <button type="button" class="mynx-btn" onclick={() => (bgEditorOpen = false)}>
            {t("common.cancel")}
          </button>
          <button type="button" class="mynx-btn mynx-btn-primary" onclick={applyCustomBg}>
            {t("rnaseq.enrichrApplyBg")}
          </button>
        </div>
      </div>
    {/if}
  </section>

  <!-- ── 2. Clusters & Library Selection Grid ─────────────────────────────── -->
  <div class="grid grid-cols-1 gap-3 lg:grid-cols-12">
    <!-- Multi-cluster builder (5 cols) -->
    <section class="mynx-card flex min-w-0 flex-col gap-2.5 p-3 lg:col-span-5">
      <div class="flex flex-wrap items-center gap-2 border-b border-border pb-2">
        <h3 class="text-callout font-semibold">{t("rnaseq.enrichrClustersTitle")}</h3>
        <span class="mynx-badge mynx-badge-queued mynx-count">{enrichrState.clusters.length}</span>
        <div class="ml-auto flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            class="mynx-btn shrink-0"
            onclick={() => {
              addCustomCluster();
              activeClusterId = enrichrState.clusters[enrichrState.clusters.length - 1]?.id ?? "";
            }}
          >
            <IconPlus size={13} stroke={1.75} aria-hidden="true" />
            {t("rnaseq.enrichrAddCluster")}
          </button>
          <button
            type="button"
            class="mynx-btn shrink-0"
            onclick={() => (batchOpen = !batchOpen)}
          >
            {t("rnaseq.enrichrBatchPaste")}
          </button>
          {#if enrichrState.clusters.length > 0}
            <button
              type="button"
              class="mynx-btn mynx-btn-compact"
              aria-label={t("common.clear")}
              title={t("common.clear")}
              onclick={() => clearClusters()}
            >
              <IconTrash size={13} stroke={1.75} aria-hidden="true" />
            </button>
          {/if}
        </div>
      </div>

      {#if batchOpen}
        <div class="flex flex-col gap-2 border-b border-border pb-2.5">
          <span class="text-footnote text-text-secondary">{t("rnaseq.enrichrBatchPasteHint")}</span>
          <textarea
            rows="4"
            class="mynx-input w-full mynx-mono text-footnote"
            placeholder="Cluster1&#9;TP53&#10;Cluster1&#9;MYC&#10;Cluster2&#9;BRCA1"
            bind:value={batchText}
          ></textarea>
          <div class="flex justify-end gap-1.5">
            <button type="button" class="mynx-btn" onclick={() => applyBatchImport(false)}>
              {t("rnaseq.enrichrAppend")}
            </button>
            <button type="button" class="mynx-btn mynx-btn-primary" onclick={() => applyBatchImport(true)}>
              {t("rnaseq.enrichrReplace")}
            </button>
          </div>
        </div>
      {/if}

      <!-- Existing userListId lookup -->
      <div class="flex flex-wrap items-center gap-2">
        <input
          type="text"
          class="mynx-input h-8 w-24 shrink-0"
          placeholder="userListId"
          bind:value={importListIdInput}
        />
        <input
          type="text"
          class="mynx-input h-8 min-w-0 flex-1"
          placeholder={t("rnaseq.enrichrClusterNamePlaceholder")}
          bind:value={importListNameInput}
        />
        <button
          type="button"
          class="mynx-btn shrink-0"
          disabled={!importListIdInput.trim()}
          onclick={() => {
            void importExistingUserListId(importListIdInput, importListNameInput).then((ok) => {
              if (ok) {
                importListIdInput = "";
                importListNameInput = "";
              }
            });
          }}
        >
          {t("rnaseq.enrichrImportListId")}
        </button>
      </div>

      <!-- Cluster list + selected editor -->
      {#if enrichrState.clusters.length === 0}
        <div class="rounded-lg border border-dashed border-border p-4 text-center text-footnote text-text-secondary">
          {t("rnaseq.enrichrClustersEmpty")}
        </div>
      {:else}
        <div class="flex max-h-44 flex-col gap-1 overflow-y-auto pr-1">
          {#each enrichrState.clusters as cl, idx (cl.id)}
            <div
              class="flex items-center gap-1.5 rounded-md border px-2 py-1 {cl.id === activeClusterId
                ? 'border-accent bg-accent/10'
                : 'border-border bg-surface-2'}"
            >
              <button
                type="button"
                class="min-w-0 flex-1 truncate text-left text-callout font-medium"
                onclick={() => (activeClusterId = cl.id)}
              >
                {cl.name}
              </button>
              <span class="mynx-badge mynx-badge-queued mynx-count">{cl.genes.length}</span>
              <button
                type="button"
                class="mynx-btn mynx-btn-compact mynx-btn-compact-sm"
                aria-label="Move up"
                disabled={idx === 0}
                onclick={() => moveCluster(cl.id, -1)}
              >
                <IconArrowUp size={11} stroke={1.75} aria-hidden="true" />
              </button>
              <button
                type="button"
                class="mynx-btn mynx-btn-compact mynx-btn-compact-sm"
                aria-label="Move down"
                disabled={idx === enrichrState.clusters.length - 1}
                onclick={() => moveCluster(cl.id, 1)}
              >
                <IconArrowDown size={11} stroke={1.75} aria-hidden="true" />
              </button>
              <button
                type="button"
                class="mynx-btn mynx-btn-compact mynx-btn-compact-sm"
                aria-label={t("common.remove")}
                onclick={() => removeCluster(cl.id)}
              >
                <IconTrash size={11} stroke={1.75} aria-hidden="true" />
              </button>
            </div>
          {/each}
        </div>

        {#if selectedCluster}
          <div class="flex flex-col gap-1.5 border-t border-border pt-2">
            <div class="flex items-center gap-2">
              <input
                type="text"
                class="mynx-input h-7 flex-1 font-medium"
                bind:value={selectedCluster.name}
              />
              <span class="text-footnote text-text-secondary">
                {t("rnaseq.enrichrGeneCount", { count: selectedCluster.genes.length })}
              </span>
            </div>
            <textarea
              rows="5"
              class="mynx-input w-full mynx-mono text-footnote"
              placeholder={t("rnaseq.enrichrGenesPlaceholder")}
              value={selectedCluster.genes.join("\n")}
              onchange={(e) =>
                updateClusterGenes(selectedCluster.id, (e.currentTarget as HTMLTextAreaElement).value)}
            ></textarea>
          </div>
        {/if}
      {/if}
    </section>

    <!-- Full library browser (7 cols) -->
    <section class="mynx-card flex min-w-0 flex-col gap-2.5 p-3 lg:col-span-7">
      <div class="flex flex-wrap items-center gap-2 border-b border-border pb-2">
        <IconDatabase size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
        <h3 class="text-callout font-semibold">{t("rnaseq.enrichrLibrariesTitle")}</h3>
        <span class="mynx-badge mynx-badge-queued">
          {t("rnaseq.enrichrSelectedCount", { count: enrichrState.selectedLibraries.length })}
        </span>
        {#if enrichrState.catalog}
          <span class="text-footnote text-text-secondary">
            ({enrichrState.catalog.libraries.length} total)
          </span>
        {/if}
        <button
          type="button"
          class="mynx-btn ml-auto shrink-0"
          disabled={enrichrState.catalogPhase === "running"}
          onclick={() => void loadEnrichrCatalog(true)}
        >
          <IconRefresh size={13} stroke={1.75} aria-hidden="true" />
          {t("common.refresh")}
        </button>
      </div>

      <!-- Presets & Select-All controls -->
      <div class="flex flex-wrap items-center gap-1.5">
        <span class="text-footnote text-text-secondary">{t("rnaseq.enrichrPresets")}:</span>
        {#each ENRICHR_PRESETS as preset (preset.id)}
          <button
            type="button"
            class="mynx-btn"
            onclick={() => applyLibraryPreset(preset.libraries)}
          >
            {t(preset.labelKey)}
          </button>
        {/each}
        {#if enrichrState.catalog}
          <button
            type="button"
            class="mynx-btn mynx-btn-primary"
            onclick={() => selectCatalogLibraries(null)}
          >
            {t("rnaseq.enrichrSelectAllLibs", {
              count: enrichrState.catalog.libraries.length,
            })}
          </button>
          {#if enrichrState.catalogCategoryId !== null}
            <button
              type="button"
              class="mynx-btn"
              onclick={() => selectCatalogLibraries(enrichrState.catalogCategoryId)}
            >
              {t("rnaseq.enrichrSelectCategoryLibs")}
            </button>
          {/if}
        {/if}
        {#if enrichrState.selectedLibraries.length > 0}
          <button
            type="button"
            class="mynx-btn ml-auto shrink-0"
            onclick={() => (enrichrState.selectedLibraries = [])}
          >
            {t("common.clear")}
          </button>
        {/if}
      </div>

      <!-- Selected chips (cap expanded list at 12 so all-230 mode stays clean) -->
      {#if enrichrState.selectedLibraries.length > 0}
        <div class="flex flex-wrap items-center gap-1.5">
          {#each enrichrState.selectedLibraries.slice(0, 12) as lib (lib)}
            <button
              type="button"
              class="inline-flex items-center gap-1 rounded-full border border-accent/35 bg-accent/10 px-2.5 py-0.5 text-footnote font-medium text-accent transition-colors hover:bg-accent/20"
              title="Click to remove"
              onclick={() => toggleEnrichrLibrary(lib)}
            >
              <span>{lib}</span>
              <span aria-hidden="true">×</span>
            </button>
          {/each}
          {#if enrichrState.selectedLibraries.length > 12}
            <span class="text-footnote text-text-secondary">
              {t("rnaseq.enrichrMoreLibsSelected", {
                count: enrichrState.selectedLibraries.length - 12,
              })}
            </span>
          {/if}
        </div>
      {/if}

      <!-- Category + Search filter -->
      <div class="flex flex-wrap items-center gap-2">
        <input
          type="search"
          class="mynx-input h-8 flex-1 min-w-[180px]"
          placeholder={t("rnaseq.enrichrSearchLibraries")}
          bind:value={enrichrState.catalogSearch}
        />
        <select
          class="mynx-input h-8 min-w-[160px]"
          value={enrichrState.catalogCategoryId === null ? "" : String(enrichrState.catalogCategoryId)}
          onchange={(e) => {
            const raw = (e.currentTarget as HTMLSelectElement).value;
            enrichrState.catalogCategoryId = raw === "" ? null : Number(raw);
          }}
        >
          <option value="">{t("rnaseq.enrichrAllCategories")}</option>
          {#if enrichrState.catalog}
            {#each enrichrState.catalog.categories as cat (cat.categoryId)}
              <option value={String(cat.categoryId)}>{cat.name}</option>
            {/each}
          {/if}
        </select>
      </div>

      <!-- Scrollable catalog rows -->
      <div class="flex max-h-56 flex-col divide-y divide-border overflow-y-auto rounded-lg border border-border">
        {#if enrichrState.catalogPhase === "running" && !enrichrState.catalog}
          <div class="p-4 text-center text-footnote text-text-secondary">
            {t("rnaseq.enrichrLoadingCatalog")}
          </div>
        {:else if filteredCatalogLibs.length === 0}
          <div class="p-4 text-center text-footnote text-text-secondary">
            {t("rnaseq.enrichrNoLibsMatch")}
          </div>
        {:else}
          {#each filteredCatalogLibs.slice(0, catalogLimit) as lib (lib.libraryName)}
            {@const checked = enrichrState.selectedLibraries.includes(lib.libraryName)}
            <button
              type="button"
              class="flex items-center gap-3 px-2.5 py-1.5 text-left transition-colors hover:bg-surface-2 {checked
                ? 'bg-accent/10'
                : ''}"
              onclick={() => toggleEnrichrLibrary(lib.libraryName)}
            >
              <span class="min-w-0 flex-1 truncate text-callout {checked ? 'font-semibold text-accent' : ''}">
                {lib.libraryName}
              </span>
              <span class="mynx-num shrink-0 text-footnote text-text-secondary">
                {categoryName(lib.categoryId)} · {lib.numTerms} terms · {lib.geneCoverage} genes
              </span>
            </button>
          {/each}
          {#if filteredCatalogLibs.length > catalogLimit}
            <button
              type="button"
              class="px-3 py-2 text-center text-footnote font-medium text-accent hover:bg-hover"
              onclick={() => (catalogLimit += 150)}
            >
              {t("rnaseq.loadMoreRows", {
                shown: catalogLimit,
                total: filteredCatalogLibs.length,
              })}
            </button>
          {/if}
        {/if}
      </div>
    </section>
  </div>

  <!-- ── 3. Run Control & Streaming Logs ──────────────────────────────────── -->
  <section class="mynx-card flex flex-col gap-2.5 p-3">
    <div class="flex flex-wrap items-center gap-3">
      {#if running}
        <button
          type="button"
          class="mynx-btn mynx-btn-danger"
          onclick={() => void cancelEnrichmentAnalysis()}
        >
          <IconPlayerStop size={14} stroke={1.75} aria-hidden="true" />
          {t("common.cancel")}
        </button>
      {:else}
        <button
          type="button"
          class="mynx-btn mynx-btn-primary"
          disabled={enrichrState.clusters.length === 0 || enrichrState.selectedLibraries.length === 0}
          onclick={() =>
            void runEnrichmentAnalysis().then(() => {
              if (enrichrState.status === "done" && enrichrState.result) setupCollapsed = true;
            })}
        >
          <IconPlayerPlay size={14} stroke={1.75} aria-hidden="true" />
          {t("rnaseq.enrichrRunBtn")}
        </button>
      {/if}

      <label class="flex items-center gap-1.5 text-footnote text-text-secondary">
        <span>{t("rnaseq.enrichrPerLibLimit")}:</span>
        <select
          class="mynx-input h-8"
          bind:value={enrichrState.maxTermsPerLibrary}
        >
          <option value={0}>{t("rnaseq.enrichrLimitAll")}</option>
          <option value={3}>Top 3</option>
          <option value={5}>Top 5</option>
          <option value={10}>Top 10</option>
          <option value={15}>Top 15</option>
          <option value={20}>Top 20</option>
          <option value={30}>Top 30</option>
          <option value={50}>Top 50</option>
          <option value={100}>Top 100</option>
        </select>
      </label>

      <div class="flex items-center gap-1.5 text-footnote">
        <Switch
          checked={enrichrState.useCache}
          onchange={(v) => (enrichrState.useCache = v)}
          label={t("rnaseq.enrichrUseCache")}
        />
        <span>{t("rnaseq.enrichrUseCache")}</span>
      </div>

      {#if batchEstimate.totalQueries > 0}
        <span class="mynx-badge mynx-badge-queued">
          {t("rnaseq.enrichrBatchEstimate", {
            queries: batchEstimate.totalQueries,
            eta: formatEta(batchEstimate.estimatedSeconds),
          })}
        </span>
      {/if}

      {#if enrichrState.logs.length > 0}
        <span class="mynx-truncate min-w-0 flex-1 text-footnote text-text-secondary">
          {enrichrState.logs[enrichrState.logs.length - 1]?.message}
        </span>
        <button
          type="button"
          class="mynx-btn shrink-0"
          onclick={() => (logsOpen = !logsOpen)}
        >
          <IconTerminal size={13} stroke={1.75} aria-hidden="true" />
          {logsOpen ? t("rnaseq.enrichrHideLogs") : t("rnaseq.enrichrShowLogs", { count: enrichrState.logs.length })}
        </button>
      {/if}
    </div>

    {#if logsOpen && enrichrState.logs.length > 0}
      <div class="flex flex-col gap-1.5 border-t border-border pt-2">
        <div class="flex items-center gap-2">
          <span class="text-footnote font-medium text-text-secondary">
            {t("rnaseq.logTitle", { count: enrichrState.logs.length })}
          </span>
          <button
            type="button"
            class="mynx-btn mynx-btn-compact mynx-btn-compact-sm ml-auto"
            aria-label={t("rnaseq.copyLog")}
            title={t("rnaseq.copyLog")}
            onclick={() => void copyEnrichLogs()}
          >
            <IconCopy size={12} stroke={1.75} aria-hidden="true" />
          </button>
        </div>
        <div
          bind:this={enrichLogEl}
          class="mynx-mono flex max-h-[180px] flex-col overflow-y-auto rounded-md border border-border bg-surface-2 p-2 text-footnote"
          role="log"
        >
          {#each enrichrState.logs as line, idx (idx)}
            <div
              class="whitespace-pre-wrap {line.level === 'error'
                ? 'text-danger'
                : line.level === 'warning'
                  ? 'text-warning'
                  : line.level === 'success'
                    ? 'text-success'
                    : 'text-text-secondary'}"
            >
              {line.message}
            </div>
          {/each}
        </div>
      </div>
    {/if}

    {#if running && runProgress !== null}
      <div class="flex items-center gap-2">
        <div class="h-2 flex-1 overflow-hidden rounded-full bg-surface-2">
          <div
            class="h-full bg-accent transition-all duration-200"
            style="width: {Math.round(runProgress * 100)}%"
          ></div>
        </div>
        <span class="mynx-mono text-footnote text-text-secondary">
          {Math.round(runProgress * 100)}%
        </span>
      </div>
    {/if}

    {#if enrichrState.result}
      <div class="flex flex-wrap items-center gap-2 border-t border-border pt-2.5">
        {#if enrichrState.result.usedBackground}
          <span class="mynx-badge mynx-badge-success">
            Speedrichr BG ({enrichrState.result.backgroundGeneCount})
          </span>
        {/if}
        {#if enrichrState.result.cacheHits > 0}
          <span class="text-footnote text-text-secondary">
            {t("rnaseq.enrichrCacheHitsInfo", { count: enrichrState.result.cacheHits })}
          </span>
        {/if}

        <div class="ml-auto flex flex-wrap items-center gap-2">
          <div class="flex items-center gap-1.5">
            <select
              aria-label={t("rnaseq.enrichrXlsxScope")}
              class="mynx-input h-8"
              bind:value={enrichrState.xlsxTopN}
            >
              <option value={0}>{t("rnaseq.enrichrLimitAll")}</option>
              <option value={3}>Top 3</option>
              <option value={5}>Top 5</option>
              <option value={10}>Top 10</option>
              <option value={15}>Top 15</option>
              <option value={20}>Top 20</option>
              <option value={30}>Top 30</option>
              <option value={50}>Top 50</option>
            </select>
            <button
              type="button"
              class="mynx-btn mynx-btn-primary"
              onclick={() => void exportEnrichrXlsxReport()}
            >
              <IconFileSpreadsheet size={13} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.enrichrExportXlsx")}
            </button>
          </div>

          {#if enrichrState.result.savedDir}
            <button
              type="button"
              class="mynx-btn"
              onclick={() => enrichrState.result?.savedDir && void openPath(enrichrState.result.savedDir)}
            >
              <IconFolderOpen size={13} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.openResults")}
            </button>
          {/if}
          <button
            type="button"
            class="mynx-btn"
            onclick={() => void exportEnrichrCsv(true)}
          >
            <IconTableExport size={13} stroke={1.75} aria-hidden="true" />
            {t("rnaseq.enrichrExportCompareCsv")}
          </button>
          <button
            type="button"
            class="mynx-btn"
            onclick={() => void exportEnrichrCsv(false)}
          >
            <IconTableExport size={13} stroke={1.75} aria-hidden="true" />
            {t("rnaseq.enrichrExportLongCsv")}
          </button>
        </div>
      </div>
    {/if}
  </section>

  <!-- ── 4. Results Workspace ─────────────────────────────────────────────── -->
  {/if}
  {#if enrichrState.result}
    <section class="mynx-card flex flex-col gap-3 p-3">
      <!-- View Tabs + Official Enrichr Share Links -->
      <div class="flex flex-wrap items-center gap-2 border-b border-border pb-2.5">
        <div
          role="tablist"
          aria-label="Enrichr results view"
          class="inline-flex flex-wrap rounded-lg border border-border bg-surface-2 p-0.5"
        >
          {#each [
            { id: "plot", label: t("rnaseq.enrichrTabPlot") },
            { id: "compare", label: t("rnaseq.enrichrTabCompare") },
            { id: "table", label: t("rnaseq.enrichrTabTable") },
            { id: "genemap", label: t("rnaseq.enrichrTabGenemap") },
          ] as tab (tab.id)}
            <button
              type="button"
              role="tab"
              aria-selected={enrichrState.resultTab === tab.id}
              class="rounded-md px-3 py-1 text-callout transition-colors {enrichrState.resultTab ===
              tab.id
                ? 'bg-accent font-medium text-on-accent'
                : 'text-text-secondary hover:text-text-primary'}"
              onclick={() =>
                (enrichrState.resultTab = tab.id as "plot" | "compare" | "table" | "genemap")}
            >
              {tab.label}
            </button>
          {/each}
        </div>

        <div class="ml-auto flex flex-wrap gap-1.5">
          {#each enrichrState.result.clusters as cl (cl.clusterId)}
            {#if cl.shareUrl}
              <button
                type="button"
                class="mynx-btn"
                title={cl.shareUrl}
                onclick={() => cl.shareUrl && void openExternal(cl.shareUrl)}
              >
                <IconExternalLink size={12} stroke={1.75} aria-hidden="true" />
                {cl.clusterName}
              </button>
            {/if}
          {/each}
        </div>
      </div>

      {#if enrichrState.resultTab === "plot"}
        <EnrichPlotPreview />
      {:else if enrichrState.resultTab === "compare"}
        <!-- Multi-cluster comparison matrix -->
        <div class="overflow-x-auto">
          <table class="w-full text-left text-callout">
            <thead>
              <tr class="border-b border-border text-text-secondary">
                <th class="px-2 py-1.5 font-medium">{t("rnaseq.enrichrLibrary")}</th>
                <th class="px-2 py-1.5 font-medium">{t("rnaseq.enrichrTerm")}</th>
                <th class="px-2 py-1.5 font-medium">{t("rnaseq.enrichrHits")}</th>
                {#each compareMatrix.clusters as cl (cl.clusterId)}
                  <th class="px-2 py-1.5 font-medium">{cl.clusterName}</th>
                {/each}
              </tr>
            </thead>
            <tbody>
              {#each compareMatrix.rows as row (row.key)}
                <tr class="border-b border-border/60 last:border-0 hover:bg-surface-2">
                  <td class="px-2 py-1.5 text-footnote text-text-secondary">{row.library}</td>
                  <td class="px-2 py-1.5 font-medium">{row.termName}</td>
                  <td class="px-2 py-1.5">
                    <span class="mynx-badge mynx-badge-queued">
                      {row.clustersHit}/{compareMatrix.clusters.length}
                    </span>
                  </td>
                  {#each row.cells as cell, cIdx (cIdx)}
                    <td class="px-2 py-1.5 mynx-mono text-footnote">
                      {#if cell}
                        <span
                          class={cell.adjustedPValue <= enrichrState.plotPadjCutoff
                            ? "font-semibold text-accent"
                            : "text-text-secondary"}
                        >
                          {formatSci(cell.adjustedPValue)} ({cell.overlapCount})
                        </span>
                      {:else}
                        <span class="text-text-secondary">—</span>
                      {/if}
                    </td>
                  {/each}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {:else if enrichrState.resultTab === "table"}
        <!-- Filterable detailed table -->
        <div class="flex flex-wrap items-center gap-2">
          <input
            type="search"
            class="mynx-input h-8 flex-1 min-w-[180px]"
            placeholder={t("rnaseq.enrichrSearchTerms")}
            bind:value={enrichrState.resultSearch}
          />
          <select class="mynx-input h-8" bind:value={enrichrState.selectedClusterFilter}>
            <option value="">{t("rnaseq.enrichrAllClusters")}</option>
            {#each enrichrState.result.clusters as cl (cl.clusterId)}
              <option value={cl.clusterName}>{cl.clusterName}</option>
            {/each}
          </select>
          <select class="mynx-input h-8" bind:value={enrichrState.plotLibraryFilter}>
            <option value="">{t("rnaseq.enrichrAllLibraries")}</option>
            {#each enrichrState.result.libraries as lib (lib)}
              <option value={lib}>{lib}</option>
            {/each}
          </select>
          <select class="mynx-input h-8" bind:value={tableSortBy}>
            <option value="padj">Sort: Adj. P</option>
            <option value="combined">Sort: Combined Score</option>
            <option value="odds">Sort: Odds Ratio</option>
            <option value="ratio">Sort: Gene Ratio</option>
          </select>
        </div>

        <div class="overflow-x-auto">
          <table class="w-full text-left text-callout">
            <thead>
              <tr class="border-b border-border text-text-secondary">
                <th class="px-2 py-1.5 font-medium">{t("rnaseq.enrichrCluster")}</th>
                <th class="px-2 py-1.5 font-medium">{t("rnaseq.enrichrLibrary")}</th>
                <th class="px-2 py-1.5 font-medium">{t("rnaseq.enrichrTerm")}</th>
                <th class="px-2 py-1.5 font-medium">Adj. P</th>
                <th class="px-2 py-1.5 font-medium">Combined</th>
                <th class="px-2 py-1.5 font-medium">Genes</th>
                <th class="px-2 py-1.5 font-medium">TSV</th>
              </tr>
            </thead>
            <tbody>
              {#each detailedRows as row, idx (`${row.clusterName}-${row.library}-${row.termName}-${idx}`)}
                <tr class="border-b border-border/60 last:border-0 hover:bg-surface-2">
                  <td class="px-2 py-1.5 font-medium">{row.clusterName}</td>
                  <td class="px-2 py-1.5 text-footnote text-text-secondary">{row.library}</td>
                  <td class="px-2 py-1.5">{row.termName}</td>
                  <td class="px-2 py-1.5 mynx-mono text-footnote">
                    {formatSci(row.adjustedPValue)}
                  </td>
                  <td class="px-2 py-1.5 mynx-mono text-footnote">
                    {formatSci(row.combinedScore, row.combinedScoreInfinite)}
                  </td>
                  <td class="px-2 py-1.5">
                    <div class="flex flex-wrap gap-1">
                      {#each row.overlapGenes.slice(0, 10) as gene (gene)}
                        <button
                          type="button"
                          class="rounded-md border border-border bg-surface-2 px-2 py-0.5 text-footnote hover:border-accent hover:text-accent"
                          onclick={() => void lookupGenemap(gene)}
                        >
                          {gene}
                        </button>
                      {/each}
                      {#if row.overlapGenes.length > 10}
                        <span class="text-footnote text-text-secondary">
                          +{row.overlapGenes.length - 10}
                        </span>
                      {/if}
                    </div>
                  </td>
                  <td class="px-2 py-1.5">
                    {#if row.userListId && !enrichrState.result.usedBackground}
                      <button
                        type="button"
                        class="mynx-btn mynx-btn-compact mynx-btn-compact-sm"
                        aria-label="Download official TSV"
                        onclick={() =>
                          row.userListId &&
                          void downloadOfficialTsvForCluster(
                            row.userListId,
                            row.library,
                            row.clusterName,
                          )}
                      >
                        <IconDownload size={12} stroke={1.75} aria-hidden="true" />
                      </button>
                    {/if}
                  </td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {:else}
        <!-- GeneMap Reverse Lookup -->
        <div class="flex min-w-0 flex-col gap-3 pb-2">
          <div class="flex flex-wrap items-center gap-2">
            <input
              type="text"
              class="mynx-input h-8 w-44"
              placeholder="TP53"
              bind:value={enrichrState.genemapGene}
              onkeydown={(e) => {
                if (e.key === "Enter") void lookupGenemap(enrichrState.genemapGene);
              }}
            />
            <button
              type="button"
              class="mynx-btn mynx-btn-primary"
              disabled={enrichrState.genemapPhase === "running" || !enrichrState.genemapGene.trim()}
              onclick={() => void lookupGenemap(enrichrState.genemapGene)}
            >
              <IconListSearch size={13} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.enrichrGenemapBtn")}
            </button>
            {#if enrichrState.genemapResult}
              <input
                type="search"
                class="mynx-input h-8 flex-1 min-w-[180px]"
                placeholder={t("rnaseq.enrichrSearchTerms")}
                bind:value={enrichrState.genemapSearch}
              />
            {/if}
          </div>

          {#if enrichrState.genemapPhase === "running"}
            <div class="p-4 text-center text-footnote text-text-secondary">
              {t("status.running")}
            </div>
          {:else if enrichrState.genemapResult}
            <div class="flex max-h-96 flex-col gap-2 overflow-y-auto pr-1">
              {#each filteredGenemapLibs as [lib, terms] (lib)}
                <div class="rounded-lg border border-border bg-surface-2 p-2.5">
                  <div class="mb-1 flex items-center gap-2">
                    <span class="text-callout font-semibold">{lib}</span>
                    <span class="mynx-badge mynx-badge-queued mynx-count">{terms.length}</span>
                  </div>
                  <div class="flex flex-wrap gap-1">
                    {#each terms.slice(0, 40) as term (term)}
                      <span class="mynx-badge mynx-badge-queued">{term}</span>
                    {/each}
                    {#if terms.length > 40}
                      <span class="text-footnote text-text-secondary">+{terms.length - 40}</span>
                    {/if}
                  </div>
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </section>
  {/if}
  {/if}

  <!-- Bottom Navigation Bar -->
  <section class="mynx-card flex flex-wrap items-center justify-between gap-2.5 px-3 py-2.5">
    <div class="flex min-w-0 flex-wrap items-center gap-2 text-footnote">
      <button
        type="button"
        class="mynx-btn"
        onclick={() => goStep(canGoStep("plots") ? "plots" : "import")}
      >
        <IconArrowLeft size={13} stroke={1.8} aria-hidden="true" />
        <span>{t("rnaseq.prevBtnPlots")}</span>
      </button>
      <span class="text-text-secondary">{t("rnaseq.nextHintEnrichDone")}</span>
    </div>
    <div class="ml-auto flex flex-wrap items-center gap-1.5">
      {#if rnaseq.hasResult}
        <button type="button" class="mynx-btn" onclick={() => goStep("results")}>
          <span>{t("rnaseq.prevBtnResults")}</span>
        </button>
      {/if}
      {#if activeRunDir}
        <button type="button" class="mynx-btn mynx-btn-primary" onclick={() => void openPath(activeRunDir)}>
          <IconFolderOpen size={13} stroke={1.8} aria-hidden="true" />
          <span>{t("rnaseq.openResults")}</span>
        </button>
      {/if}
    </div>
  </section>
</div>
