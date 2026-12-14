import type { EnrichrClusterInput } from "../../lib/contracts/generated/rnaseq/EnrichrClusterInput.js";
import type { EnrichrGenemapResult } from "../../lib/contracts/generated/rnaseq/EnrichrGenemapResult.js";
import type { EnrichrLibraryCatalog } from "../../lib/contracts/generated/rnaseq/EnrichrLibraryCatalog.js";
import type { EnrichrMatrixFileInfo } from "../../lib/contracts/generated/rnaseq/EnrichrMatrixFileInfo.js";
import type { EnrichrPlotExportRequest } from "../../lib/contracts/generated/rnaseq/EnrichrPlotExportRequest.js";
import type { EnrichrPlotKind } from "../../lib/contracts/generated/rnaseq/EnrichrPlotKind.js";
import type { EnrichrPlotMetric } from "../../lib/contracts/generated/rnaseq/EnrichrPlotMetric.js";
import type { EnrichrPortal } from "../../lib/contracts/generated/rnaseq/EnrichrPortal.js";
import type { EnrichrRunResult } from "../../lib/contracts/generated/rnaseq/EnrichrRunResult.js";
import type { LocalEnrichMode } from "../../lib/contracts/generated/rnaseq/LocalEnrichMode.js";
import type { LocalEnrichResult } from "../../lib/contracts/generated/rnaseq/LocalEnrichResult.js";
import type { LogLine } from "../../lib/contracts/generated/task/LogLine.js";
import { SvelteSet } from "svelte/reactivity";
import { app, pushToast } from "../../app/state.svelte";
import { localizeErrorMessage, t } from "../../app/i18n.svelte";
import { openPath, tasksCancel, tasksList } from "../../app/tauri.js";
import {
  RNASEQ_WIRE_VERSION,
  defaultOutputBase,
  pickOpenDir,
  pickOpenFile,
  pickSaveFile,
  rnaseqEnrichrExportOfficialTsv,
  rnaseqEnrichrExportTable,
  rnaseqEnrichrExportXlsx,
  rnaseqEnrichrExtractDeClusters,
  rnaseqEnrichrGenemap,
  rnaseqEnrichrImportMatrixCsv,
  rnaseqEnrichrInspectList,
  rnaseqEnrichrLibraries,
  rnaseqEnrichrListMatrixFiles,
  rnaseqEnrichrLoadLatest,
  rnaseqEnrichrPlotR,
  rnaseqEnrichrRun,
  rnaseqLocalEnrichRun,
} from "./client.js";
import {
  parseGeneEntries,
  parseMultiClusterTable,
  portalMetaOf,
} from "./enrichr-model.js";
import { cleanGeneClusters, joinPath } from "./model.js";
import { currentRunDirCandidate, rnaseq, type PhaseState, type RunPhase } from "./state.svelte";

/**
 * Enrichr & cluster-comparison state (runes), separated into its own module
 * so `state.svelte.ts` stays concise and focused on core RNA-seq workflow.
 */

export interface EnrichrState {
  portal: EnrichrPortal;
  catalog: EnrichrLibraryCatalog | null;
  catalogPhase: PhaseState;
  catalogSearch: string;
  catalogCategoryId: number | null;
  selectedLibraries: string[];
  clusters: EnrichrClusterInput[];
  backgroundGenes: string[];
  backgroundSourceLabel: string;
  // DE extraction options
  extractComparisons: string[];
  extractIncludeUp: boolean;
  extractIncludeDown: boolean;
  extractIncludeCombined: boolean;
  extractIncludeGeneClusters: boolean;
  extractIncludeBackground: boolean;
  extractPadj: string;
  extractLog2fc: string;
  extractTopN: string;
  // Run lifecycle
  status: RunPhase;
  logs: LogLine[];
  padjCutoff: number;
  maxTermsPerLibrary: number; // 0 = All terms, > 0 = Top N per library
  useCache: boolean;
  sourceLabel: string;
  matrixFiles: EnrichrMatrixFileInfo[];
  xlsxTopN: number; // 0 = All terms, > 0 = Top N per library
  xlsxIncludeAllGenes: boolean;
  // Result workspace
  result: EnrichrRunResult | null;
  loadedRunDir: string;
  resultTab: "plot" | "compare" | "table" | "genemap";
  selectedClusterFilter: string;
  resultSearch: string;
  // Plot controls
  plotKind: EnrichrPlotKind;
  plotMetric: EnrichrPlotMetric;
  plotPalette: string;
  plotTopN: number;
  plotLibraryFilter: string;
  plotPadjCutoff: number;
  plotTitle: string;
  plotWidthIn: number;
  plotHeightIn: number;
  plotDpi: number;
  plotFormats: string[];
  maxGenesNetwork: number;
  // R export lifecycle
  rPlotPhase: PhaseState;
  rPlotFiles: string[];
  rPlotLogs: LogLine[];
  // Genemap reverse lookup
  genemapGene: string;
  genemapPhase: PhaseState;
  genemapResult: EnrichrGenemapResult | null;
  genemapSearch: string;
  // Local offline clusterProfiler ORA / GSEA
  engineTab: "enrichr" | "local";
  localMode: LocalEnrichMode;
  localComparison: string;
  localOrganism: string;
  localDatabases: string[];
  localDirection: "up" | "down" | "both";
  localPvalueCutoff: number;
  localQvalueCutoff: number;
  localTopN: number;
  localGeneIdType: "auto" | "symbol" | "ensembl" | "entrez";
  localRankMetric: "stat" | "log2fc" | "signed_p";
  localMinGsSize: number;
  localMaxGsSize: number;
  localStatus: RunPhase;
  localLogs: LogLine[];
  localResult: LocalEnrichResult | null;
  localResultRevision: number;
}

export const enrichrState = $state<EnrichrState>({
  portal: "enrichr",
  catalog: null,
  catalogPhase: "idle",
  catalogSearch: "",
  catalogCategoryId: null,
  selectedLibraries: [
    "GO_Biological_Process_2025",
    "KEGG_2021_Human",
    "Reactome_Pathways_2024",
  ],
  clusters: [],
  backgroundGenes: [],
  backgroundSourceLabel: "",
  extractComparisons: [],
  extractIncludeUp: true,
  extractIncludeDown: true,
  extractIncludeCombined: false,
  extractIncludeGeneClusters: true,
  extractIncludeBackground: true,
  extractPadj: "",
  extractLog2fc: "",
  extractTopN: "",
  status: "idle",
  logs: [],
  padjCutoff: 0.05,
  maxTermsPerLibrary: 10,
  useCache: true,
  sourceLabel: "",
  matrixFiles: [],
  xlsxTopN: 10,
  xlsxIncludeAllGenes: false,
  result: null,
  loadedRunDir: "",
  resultTab: "plot",
  selectedClusterFilter: "",
  resultSearch: "",
  plotKind: "compare_dotplot",
  plotMetric: "neg_log10_padj",
  plotPalette: "viridis",
  plotTopN: 10,
  plotLibraryFilter: "",
  plotPadjCutoff: 0.05,
  plotTitle: "Enrichr Cluster Comparison",
  plotWidthIn: 9.0,
  plotHeightIn: 6.4,
  plotDpi: 300,
  plotFormats: ["pdf", "svg", "png"],
  maxGenesNetwork: 40,
  rPlotPhase: "idle",
  rPlotFiles: [],
  rPlotLogs: [],
  genemapGene: "",
  genemapPhase: "idle",
  genemapResult: null,
  genemapSearch: "",
  engineTab: "local",
  localMode: "gsea",
  localComparison: "",
  localOrganism: "human",
  localDatabases: ["GO_BP", "KEGG"],
  localDirection: "up",
  localPvalueCutoff: 0.05,
  localQvalueCutoff: 0.2,
  localTopN: 15,
  localGeneIdType: "auto",
  localRankMetric: "stat",
  localMinGsSize: 15,
  localMaxGsSize: 500,
  localStatus: "idle",
  localLogs: [],
  localResult: null,
  localResultRevision: 0,
});

function safeFloat(val: unknown, fallback: number, min: number, max: number): number {
  const n = typeof val === "number" ? val : Number(val);
  if (!Number.isFinite(n)) return fallback;
  return Math.min(max, Math.max(min, n));
}

function safeInt(val: unknown, fallback: number, min: number, max: number): number {
  const n = typeof val === "number" ? val : Number(val);
  if (!Number.isFinite(n)) return fallback;
  return Math.min(max, Math.max(min, Math.round(n)));
}

let catalogRequestId = 0;
let matrixImportRequestId = 0;
let deExtractRequestId = 0;
let userListRequestId = 0;
let enrichmentRequestId = 0;
let localEnrichmentRequestId = 0;
let genemapRequestId = 0;
let runDirSyncRequestId = 0;
let rPlotRequestId = 0;

export function clearEnrichmentRunState(): void {
  deExtractRequestId += 1;
  userListRequestId += 1;
  enrichmentRequestId += 1;
  localEnrichmentRequestId += 1;
  genemapRequestId += 1;
  runDirSyncRequestId += 1;
  rPlotRequestId += 1;
  catalogRequestId += 1;
  matrixImportRequestId += 1;
  enrichrState.clusters = [];
  enrichrState.backgroundGenes = [];
  enrichrState.backgroundSourceLabel = "";
  enrichrState.status = "idle";
  enrichrState.logs = [];
  enrichrState.sourceLabel = "";
  enrichrState.matrixFiles = [];
  enrichrState.result = null;
  enrichrState.loadedRunDir = "";
  enrichrState.selectedClusterFilter = "";
  enrichrState.resultSearch = "";
  enrichrState.plotLibraryFilter = "";
  enrichrState.rPlotPhase = "idle";
  enrichrState.rPlotFiles = [];
  enrichrState.rPlotLogs = [];
  enrichrState.localResult = null;
  enrichrState.localStatus = "idle";
  enrichrState.localLogs = [];
  enrichrState.localComparison = "";
  enrichrState.extractComparisons = [];
}

function errMsg(err: unknown): string {
  const raw = err instanceof Error ? err.message : String(err);
  return localizeErrorMessage(raw, app.language) || raw;
}

/** Switch portal and apply sensible default libraries for that organism. */
export async function setEnrichrPortal(portal: EnrichrPortal): Promise<void> {
  if (enrichrState.portal === portal) return;
  enrichrState.portal = portal;
  catalogRequestId += 1;
  userListRequestId += 1;
  genemapRequestId += 1;
  enrichmentRequestId += 1;
  rPlotRequestId += 1;
  enrichrState.status = "idle";
  enrichrState.logs = [];
  enrichrState.result = null;
  enrichrState.rPlotPhase = "idle";
  enrichrState.rPlotFiles = [];
  enrichrState.rPlotLogs = [];
  enrichrState.genemapResult = null;
  enrichrState.genemapPhase = "idle";
  enrichrState.catalog = null;
  enrichrState.catalogCategoryId = null;
  enrichrState.selectedLibraries = [...portalMetaOf(portal).defaultLibraries];
  await loadEnrichrCatalog(false);
}

/** Load complete library catalog (`/datasetStatistics`) for active portal. */
export async function loadEnrichrCatalog(forceRefresh = false): Promise<void> {
  const requestId = ++catalogRequestId;
  const portal = enrichrState.portal;
  enrichrState.catalogPhase = "running";
  try {
    const catalog = await rnaseqEnrichrLibraries(portal, forceRefresh);
    if (requestId !== catalogRequestId || portal !== enrichrState.portal) return;
    enrichrState.catalog = catalog;
    enrichrState.catalogPhase = "success";
  } catch (err) {
    if (requestId !== catalogRequestId || portal !== enrichrState.portal) return;
    enrichrState.catalogPhase = "error";
    pushToast("error", errMsg(err));
  }
}

export function toggleEnrichrLibrary(libName: string): void {
  const idx = enrichrState.selectedLibraries.indexOf(libName);
  if (idx >= 0) {
    enrichrState.selectedLibraries.splice(idx, 1);
  } else {
    enrichrState.selectedLibraries.push(libName);
  }
}

export function applyLibraryPreset(libraries: string[]): void {
  const known = enrichrState.catalog
    ? new SvelteSet(enrichrState.catalog.libraries.map((l) => l.libraryName))
    : null;
  const next = known ? libraries.filter((l) => known.has(l)) : libraries;
  if (next.length === 0) {
    pushToast("info", t("rnaseq.enrichrPresetNoMatch"));
    return;
  }
  const merged = new SvelteSet([...enrichrState.selectedLibraries, ...next]);
  enrichrState.selectedLibraries = Array.from(merged);
}

/** Add one empty or prefilled cluster to the cluster list. */
export function addCustomCluster(name = "", genes: string[] = []): void {
  let idx = enrichrState.clusters.length + 1;
  while (enrichrState.clusters.some((c) => c.name === `Cluster_${idx}`)) idx += 1;
  const finalName = name.trim() || `Cluster_${idx}`;
  enrichrState.clusters.push({
    id: `custom_${Date.now()}_${idx}`,
    name: finalName,
    source: "custom",
    genes,
    description: finalName,
    userListId: null,
    shortId: null,
  });
}

export function removeCluster(id: string): void {
  enrichrState.clusters = enrichrState.clusters.filter((c) => c.id !== id);
}

export function moveCluster(id: string, delta: -1 | 1): void {
  const idx = enrichrState.clusters.findIndex((c) => c.id === id);
  const next = idx + delta;
  if (idx < 0 || next < 0 || next >= enrichrState.clusters.length) return;
  const arr = [...enrichrState.clusters];
  const [item] = arr.splice(idx, 1);
  arr.splice(next, 0, item);
  enrichrState.clusters = arr;
}

export function clearClusters(): void {
  enrichrState.clusters = [];
}

/** Batch import multi-cluster `Cluster\tGene` text. */
export function importMultiClusterText(raw: string, replaceExisting = false): number {
  const parsed = parseMultiClusterTable(raw);
  if (parsed.length === 0) {
    pushToast("info", t("rnaseq.enrichrErrNoBatchClusters"));
    return 0;
  }
  if (replaceExisting) {
    enrichrState.clusters = parsed;
  } else {
    for (const item of parsed) {
      const existing = enrichrState.clusters.find((c) => c.name === item.name);
      if (existing) {
        existing.genes = parseGeneEntries([...existing.genes, ...item.genes].join("\n"));
      } else {
        enrichrState.clusters.push(item);
      }
    }
  }
  pushToast("success", t("rnaseq.enrichrBatchAdded", { count: parsed.length }));
  return parsed.length;
}

/** Import clusters configured in `rnaseq.config.gene_clusters` (Step 3 heatmaps). */
export function importConfigGeneClusters(): void {
  const cleaned = cleanGeneClusters(rnaseq.config.gene_clusters);
  let added = 0;
  for (const [name, genes] of Object.entries(cleaned)) {
    if (genes.length === 0) continue;
    const existing = enrichrState.clusters.find((c) => c.name === name);
    if (existing) {
      existing.genes = [...genes];
      existing.source = "gene_cluster";
    } else {
      enrichrState.clusters.push({
        id: `cfg_cluster_${name}`,
        name,
        source: "gene_cluster",
        genes: [...genes],
        description: `Gene cluster: ${name}`,
        userListId: null,
        shortId: null,
      });
    }
    added += 1;
  }
  if (added === 0) {
    pushToast("info", t("rnaseq.enrichrNoConfigClusters"));
  } else {
    pushToast("success", t("rnaseq.enrichrImportedClustersCount", { count: added }));
  }
}

/** Auto-extract DE Up/Down/Combined + Gene Clusters + Background from active run_dir. */
export async function extractClustersFromActiveRun(replaceExisting = false): Promise<void> {
  const runDir = currentRunDirCandidate();
  if (!runDir) {
    pushToast("info", t("rnaseq.enrichrNeedRunDir"));
    return;
  }
  const padjVal = Number(enrichrState.extractPadj.trim());
  const lfcVal = Number(enrichrState.extractLog2fc.trim());
  const topVal = Number(enrichrState.extractTopN.trim());
  const requestId = ++deExtractRequestId;
  try {
    const res = await rnaseqEnrichrExtractDeClusters({
      v: RNASEQ_WIRE_VERSION,
      runDir,
      comparisons: [...enrichrState.extractComparisons],
      padjCutoff: enrichrState.extractPadj.trim() && Number.isFinite(padjVal) ? padjVal : null,
      log2fcCutoff: enrichrState.extractLog2fc.trim() && Number.isFinite(lfcVal) ? lfcVal : null,
      topN: enrichrState.extractTopN.trim() && Number.isFinite(topVal) && topVal > 0 ? Math.round(topVal) : null,
      includeUp: enrichrState.extractIncludeUp,
      includeDown: enrichrState.extractIncludeDown,
      includeCombined: enrichrState.extractIncludeCombined,
      includeBackground: enrichrState.extractIncludeBackground,
      includeGeneClusters: enrichrState.extractIncludeGeneClusters,
    });
    if (requestId !== deExtractRequestId || runDir !== currentRunDirCandidate()) return;
    if (replaceExisting) {
      enrichrState.clusters = res.clusters;
    } else {
      for (const item of res.clusters) {
        const existing = enrichrState.clusters.find((c) => c.id === item.id || c.name === item.name);
        if (existing) {
          existing.genes = item.genes;
          existing.source = item.source;
        } else {
          enrichrState.clusters.push(item);
        }
      }
    }
    if (enrichrState.extractIncludeBackground && res.backgroundGenes.length > 0) {
      enrichrState.backgroundGenes = res.backgroundGenes;
      enrichrState.backgroundSourceLabel = t("rnaseq.enrichrBgFromDe", {
        count: res.backgroundGenes.length,
      });
    }
    if (res.clusters.length === 0) {
      pushToast("info", t("rnaseq.enrichrNoDeExtracted"));
    } else {
      pushToast(
        "success",
        t("rnaseq.enrichrImportedClustersCount", { count: res.clusters.length }),
      );
    }
  } catch (err) {
    if (requestId !== deExtractRequestId || runDir !== currentRunDirCandidate()) return;
    pushToast("error", errMsg(err));
  }
}

/** Import an existing `userListId` from Enrichr `/view`. */
export async function importExistingUserListId(rawId: string, customName?: string): Promise<boolean> {
  const parsed = Number(rawId.trim());
  if (!Number.isInteger(parsed) || parsed <= 0) {
    pushToast("error", t("rnaseq.enrichrInvalidListId"));
    return false;
  }
  const portal = enrichrState.portal;
  const requestId = ++userListRequestId;
  try {
    const info = await rnaseqEnrichrInspectList(portal, parsed);
    if (requestId !== userListRequestId || portal !== enrichrState.portal) return false;
    const name =
      customName?.trim() ||
      info.description.trim() ||
      `Enrichr_${info.userListId}`;
    enrichrState.clusters.push({
      id: `uid_${info.userListId}`,
      name,
      source: "user_list_id",
      genes: info.genes,
      description: info.description || name,
      userListId: info.userListId,
      shortId: null,
    });
    pushToast("success", t("rnaseq.enrichrListImported", { name, count: info.genes.length }));
    return true;
  } catch (err) {
    if (requestId !== userListRequestId || portal !== enrichrState.portal) return false;
    pushToast("error", errMsg(err));
    return false;
  }
}

/** Run multi-cluster Enrichr/Speedrichr analysis. */
export async function runEnrichmentAnalysis(): Promise<void> {
  if (enrichrState.status === "running") return;
  const activeClusters = enrichrState.clusters.filter(
    (c) => c.genes.length > 0 || c.userListId != null,
  );
  if (activeClusters.length === 0) {
    pushToast("error", t("rnaseq.enrichrNeedClusters"));
    return;
  }
  if (enrichrState.selectedLibraries.length === 0) {
    pushToast("error", t("rnaseq.enrichrNeedLibraries"));
    return;
  }

  enrichrState.status = "running";
  enrichrState.logs = [];
  const runDir = currentRunDirCandidate();
  const portal = enrichrState.portal;
  const requestId = ++enrichmentRequestId;

  try {
    const res = await rnaseqEnrichrRun(
      {
        v: RNASEQ_WIRE_VERSION,
        portal: enrichrState.portal,
        clusters: $state.snapshot(activeClusters),
        libraries: [...enrichrState.selectedLibraries],
        backgroundGenes: [...enrichrState.backgroundGenes],
        backgroundName: enrichrState.backgroundSourceLabel || null,
        runDir: runDir || null,
        padjCutoff: safeFloat(enrichrState.padjCutoff, 0.05, 0.000001, 1),
        topTermsPerCluster: safeInt(enrichrState.plotTopN, 10, 1, 100),
        maxTermsPerLibrary: safeInt(enrichrState.maxTermsPerLibrary, 10, 1, 500),
        useCache: enrichrState.useCache,
        requestDelayMs: enrichrState.selectedLibraries.length >= 40 ? 250 : 150,
        sourceLabel: enrichrState.sourceLabel || null,
      },
      (line) => {
        if (requestId !== enrichmentRequestId || runDir !== currentRunDirCandidate()) return;
        enrichrState.logs.push(line);
        if (enrichrState.logs.length > 500) enrichrState.logs.shift();
      },
    );
    if (requestId !== enrichmentRequestId) return;
    if (runDir !== currentRunDirCandidate() || portal !== enrichrState.portal) {
      enrichrState.status = "idle";
      return;
    }
    enrichrState.status =
      res.status === "done" ? "done" : res.status === "cancelled" ? "cancelled" : "failed";
    if (res.status === "done") {
      enrichrState.result = res;
      enrichrState.selectedClusterFilter = "";
      enrichrState.plotLibraryFilter = "";
      enrichrState.xlsxTopN = res.maxTermsPerLibrary;
      pushToast("success", t("rnaseq.enrichrRunDone"));
    } else if (res.status === "cancelled") {
      pushToast("info", t("rnaseq.enrichrCancelled"));
    } else {
      pushToast("error", res.error || t("rnaseq.enrichrRunFailed"));
    }
  } catch (err) {
    if (requestId !== enrichmentRequestId) return;
    if (runDir !== currentRunDirCandidate() || portal !== enrichrState.portal) {
      enrichrState.status = "idle";
      return;
    }
    enrichrState.status = "failed";
    pushToast("error", errMsg(err));
  }
}

/** Select all libraries (entire portal catalog or filtered category). */
export function selectCatalogLibraries(categoryId: number | null): void {
  const cat = enrichrState.catalog;
  if (!cat) return;
  const targets = cat.libraries
    .filter((l) => categoryId === null || l.categoryId === categoryId)
    .map((l) => l.libraryName);
  const merged = new SvelteSet([...enrichrState.selectedLibraries, ...targets]);
  enrichrState.selectedLibraries = Array.from(merged);
  pushToast("success", t("rnaseq.enrichrSelectedCount", { count: enrichrState.selectedLibraries.length }));
}

/** Toggle a comparison filter for DE cluster extraction (empty = extract all). */
export function toggleExtractComparison(comparison: string): void {
  const idx = enrichrState.extractComparisons.indexOf(comparison);
  if (idx >= 0) {
    enrichrState.extractComparisons.splice(idx, 1);
  } else {
    enrichrState.extractComparisons.push(comparison);
  }
}

/**
 * Scan `<run_dir>/heatmap/` for `heatmap_*_matrix.csv` files and restore saved enrichment.
 * Switching to a different run directory resets prior run-bound results first so stale
 * results from an earlier run never bleed across runs.
 */
export async function syncEnrichmentForRunDir(dir: string, force = false): Promise<void> {
  if (!dir) return;
  const switchedRun = enrichrState.loadedRunDir !== dir;
  if (!switchedRun && !force) return;

  enrichrState.loadedRunDir = dir;
  const requestId = ++runDirSyncRequestId;
  if (switchedRun) {
    deExtractRequestId += 1;
    enrichmentRequestId += 1;
    localEnrichmentRequestId += 1;
    genemapRequestId += 1;
    matrixImportRequestId += 1;
    rPlotRequestId += 1;
    enrichrState.clusters = [];
    enrichrState.backgroundGenes = [];
    enrichrState.backgroundSourceLabel = "";
    enrichrState.sourceLabel = "";
    enrichrState.status = "idle";
    enrichrState.logs = [];
    enrichrState.result = null;
    enrichrState.rPlotFiles = [];
    enrichrState.rPlotLogs = [];
    enrichrState.rPlotPhase = "idle";
    enrichrState.selectedClusterFilter = "";
    enrichrState.plotLibraryFilter = "";
    enrichrState.extractComparisons = [];
    enrichrState.matrixFiles = [];
    enrichrState.localResult = null;
    enrichrState.localStatus = "idle";
    enrichrState.localLogs = [];
    enrichrState.localComparison = "";
    enrichrState.genemapResult = null;
    enrichrState.genemapPhase = "idle";
  }

  void rnaseqEnrichrListMatrixFiles(dir)
    .then((files) => {
      if (requestId === runDirSyncRequestId && enrichrState.loadedRunDir === dir) {
        enrichrState.matrixFiles = files;
      }
    })
    .catch(() => {
      if (requestId === runDirSyncRequestId && enrichrState.loadedRunDir === dir) {
        enrichrState.matrixFiles = [];
      }
    });
  try {
    const loaded = await rnaseqEnrichrLoadLatest(dir);
    if (requestId !== runDirSyncRequestId || enrichrState.loadedRunDir !== dir) return;
    if (loaded) {
      const prevPortal = enrichrState.portal;
      enrichrState.result = loaded;
      enrichrState.portal = loaded.portal;
      enrichrState.xlsxTopN = loaded.maxTermsPerLibrary;
      if (loaded.portal !== prevPortal) {
        void loadEnrichrCatalog(false);
      }
    }
  } catch {
    // Missing latest.json is normal for runs before enrichment was executed
  }
}

/** Import clusters directly from a heatmap cluster matrix CSV file (`gene_cluster` + `gene`). */
export async function importMatrixCsvPath(path: string, replace = true): Promise<void> {
  const cleaned = path.trim();
  if (!cleaned) return;
  const requestId = ++matrixImportRequestId;
  try {
    const imported = await rnaseqEnrichrImportMatrixCsv(cleaned);
    if (requestId !== matrixImportRequestId) return;
    if (replace) {
      enrichrState.clusters = imported.clusters;
    } else {
      for (const item of imported.clusters) {
        const existing = enrichrState.clusters.find((c) => c.name === item.name);
        if (existing) existing.genes = item.genes;
        else enrichrState.clusters.push(item);
      }
    }
    enrichrState.sourceLabel = imported.sourceName;
    pushToast(
      "success",
      t("rnaseq.enrichrMatrixImported", {
        name: imported.sourceName,
        clusters: imported.clusters.length,
        genes: imported.totalGenes,
      }),
    );
  } catch (err) {
    if (requestId !== matrixImportRequestId) return;
    pushToast("error", errMsg(err));
  }
}

export async function pickAndImportMatrixCsv(): Promise<void> {
  const picked = await pickOpenFile({
    title: t("rnaseq.enrichrPickMatrixCsv"),
    filters: [{ name: "CSV / TSV", extensions: ["csv", "tsv", "txt"] }],
  });
  if (picked) {
    await importMatrixCsvPath(picked, true);
  }
}

/** Export styled multi-sheet Excel report (`README`, `库索引 Index`, `<Cluster> TopN/All`, `基因列表 Genes`). */
export async function exportEnrichrXlsxReport(): Promise<void> {
  const res = enrichrState.result;
  if (!res) return;
  const runDir = currentRunDirCandidate();
  const baseDir = runDir ? joinPath(runDir, "enrichment") : await defaultOutputBase();
  const baseName = res.sourceLabel
    ? res.sourceLabel.replace(/\.[^.]+$/, "")
    : "enrichr";
  const tag = enrichrState.xlsxTopN === 0 ? "all" : `top${enrichrState.xlsxTopN}`;
  const target = await pickSaveFile({
    defaultPath: joinPath(baseDir, `${baseName}_enrichr_${tag}.xlsx`),
    filters: [{ name: "Excel Workbook", extensions: ["xlsx"] }],
  });
  if (!target) return;

  const categories: Record<string, string> = {};
  if (enrichrState.catalog) {
    const catNameById: Record<number, string> = {};
    for (const c of enrichrState.catalog.categories) {
      catNameById[c.categoryId] = c.name;
    }
    for (const lib of enrichrState.catalog.libraries) {
      categories[lib.libraryName] = catNameById[lib.categoryId] ?? "Other";
    }
  }

  try {
    await rnaseqEnrichrExportXlsx({
      v: RNASEQ_WIRE_VERSION,
      targetPath: target,
      topN: enrichrState.xlsxTopN,
      includeAllOverlapGenes: enrichrState.xlsxIncludeAllGenes,
      result: $state.snapshot(res),
      categories,
    });
    pushToast("success", t("rnaseq.enrichrXlsxExported", { path: target }));
  } catch (err) {
    pushToast("error", errMsg(err));
  }
}

export async function cancelEnrichmentAnalysis(): Promise<void> {
  const findNewest = (tasks: typeof app.tasks) =>
    tasks
      .filter(
        (tk) =>
          (tk.kind === "rnaseqEnrich" || tk.kind === "rnaseqEnrichPlot") &&
          (tk.status === "running" || tk.status === "queued"),
      )
      .sort((a, b) => b.id - a.id)[0]?.id ?? null;

  let jobId: number | null = findNewest(app.tasks);
  if (jobId === null) {
    try {
      jobId = findNewest(await tasksList());
    } catch {
      jobId = null;
    }
  }
  if (jobId !== null) {
    await tasksCancel(jobId).catch(() => false);
  }
}

/** Query Enrichr `/genemap` for one gene symbol. */
export async function lookupGenemap(gene: string): Promise<void> {
  const sym = gene.trim();
  if (!sym) return;
  const requestId = ++genemapRequestId;
  const portal = enrichrState.portal;
  enrichrState.genemapGene = sym;
  enrichrState.genemapPhase = "running";
  enrichrState.resultTab = "genemap";
  try {
    const result = await rnaseqEnrichrGenemap(portal, sym);
    if (requestId !== genemapRequestId || sym !== enrichrState.genemapGene || portal !== enrichrState.portal) return;
    enrichrState.genemapResult = result;
    enrichrState.genemapPhase = "success";
  } catch (err) {
    if (requestId !== genemapRequestId) return;
    enrichrState.genemapPhase = "error";
    pushToast("error", errMsg(err));
  }
}

export async function exportEnrichrCsv(comparisonMode: boolean): Promise<void> {
  const res = enrichrState.result;
  if (!res) return;
  const runDir = currentRunDirCandidate();
  const baseDir = runDir ? joinPath(runDir, "enrichment") : await defaultOutputBase();
  const defaultName = comparisonMode
    ? "enrichr_cluster_comparison.csv"
    : "enrichr_results.csv";
  const target = await pickSaveFile({
    defaultPath: joinPath(baseDir, defaultName),
    filters: [
      { name: "CSV", extensions: ["csv"] },
      { name: "TSV", extensions: ["tsv"] },
    ],
  });
  if (!target) return;
  try {
    await rnaseqEnrichrExportTable($state.snapshot(res), target, comparisonMode);
    pushToast("success", t("rnaseq.enrichrTableExported", { path: target }));
  } catch (err) {
    pushToast("error", errMsg(err));
  }
}

export async function downloadOfficialTsvForCluster(
  userListId: number,
  library: string,
  clusterName: string,
): Promise<void> {
  const res = enrichrState.result;
  if (!res) return;
  const cleanStem = `${clusterName}_${library}`.replace(/[^\w.-]+/g, "_");
  const target = await pickSaveFile({
    defaultPath: `${cleanStem}.txt`,
    filters: [{ name: "TSV / Text", extensions: ["txt", "tsv"] }],
  });
  if (!target) return;
  try {
    await rnaseqEnrichrExportOfficialTsv(res.portal, userListId, library, cleanStem, target);
    pushToast("success", t("rnaseq.enrichrTableExported", { path: target }));
  } catch (err) {
    pushToast("error", errMsg(err));
  }
}

/** Export publication-grade PDF / SVG / PNG plot via R (`rnaseq_enrichment_plot.R`). */
export async function exportPublicationPlotViaR(): Promise<void> {
  const res = enrichrState.result;
  if (!res || enrichrState.rPlotPhase === "running") return;

  let outputDir = res.savedDir || "";
  if (!outputDir) {
    const runDir = currentRunDirCandidate();
    outputDir = runDir ? joinPath(runDir, "enrichment", "plots") : "";
  } else {
    outputDir = joinPath(outputDir, "plots");
  }
  if (!outputDir) {
    const picked = await pickOpenDir({ title: t("rnaseq.enrichrPickPlotOutDir") });
    if (!picked) return;
    outputDir = picked;
  }

  enrichrState.rPlotPhase = "running";
  enrichrState.rPlotLogs = [];
  enrichrState.rPlotFiles = [];

  const stem = `${enrichrState.plotKind}_${enrichrState.plotMetric}_${Date.now()}`;
  const req: EnrichrPlotExportRequest = {
    v: RNASEQ_WIRE_VERSION,
    outputDir,
    fileStem: stem,
    plotKind: enrichrState.plotKind,
    metric: enrichrState.plotMetric,
    title: enrichrState.plotTitle.trim() || "Enrichr Functional Enrichment",
    subtitle: null,
    palette: enrichrState.plotPalette,
    topN: safeInt(enrichrState.plotTopN, 10, 1, 100),
    widthIn: safeFloat(enrichrState.plotWidthIn, 8, 2, 30),
    heightIn: safeFloat(enrichrState.plotHeightIn, 6, 2, 30),
    dpi: safeInt(enrichrState.plotDpi, 300, 72, 1200),
    fontFamily: "Arial",
    baseSize: 9,
    formats: [...enrichrState.plotFormats],
    clusters: $state.snapshot(res.clusters),
    libraryFilter: enrichrState.plotLibraryFilter || null,
    padjCutoff: safeFloat(enrichrState.plotPadjCutoff, 0.05, 0.000001, 1),
    maxGenesNetwork: safeInt(enrichrState.maxGenesNetwork, 40, 5, 200),
  };

  const requestId = ++rPlotRequestId;
  try {
    const out = await rnaseqEnrichrPlotR(req, (line) => {
      if (requestId !== rPlotRequestId) return;
      enrichrState.rPlotLogs.push(line);
      if (enrichrState.rPlotLogs.length > 200) enrichrState.rPlotLogs.shift();
    });
    if (requestId !== rPlotRequestId) return;
    if (out.status === "done") {
      enrichrState.rPlotPhase = "success";
      enrichrState.rPlotFiles = out.files;
      pushToast(
        "success",
        t("rnaseq.enrichrRPlotDone", { count: out.files.length }),
      );
      if (outputDir) void openPath(outputDir);
    } else if (out.status === "cancelled") {
      enrichrState.rPlotPhase = "cancelled";
      pushToast("info", t("rnaseq.enrichrCancelled"));
    } else {
      enrichrState.rPlotPhase = "error";
      pushToast("error", out.error || t("rnaseq.enrichrRPlotFailed"));
    }
  } catch (err) {
    if (requestId !== rPlotRequestId) return;
    enrichrState.rPlotPhase = "error";
    pushToast("error", errMsg(err));
  }
}

/** Toggle a database in the local clusterProfiler ORA / GSEA workbench. */
export function toggleLocalDatabase(db: string): void {
  const idx = enrichrState.localDatabases.indexOf(db);
  if (idx >= 0) {
    if (enrichrState.localDatabases.length > 1) {
      enrichrState.localDatabases.splice(idx, 1);
    }
  } else {
    enrichrState.localDatabases.push(db);
  }
}

/** Run local offline clusterProfiler ORA or GSEA on a completed comparison. */
export async function runLocalEnrichment(): Promise<void> {
  if (enrichrState.localStatus === "running") return;
  const runDir = currentRunDirCandidate();
  if (!runDir) {
    pushToast("info", t("rnaseq.enrichrNeedRunDir"));
    return;
  }
  const comparison = enrichrState.localComparison || rnaseq.deSummary[0]?.comparison || "";
  if (!comparison) {
    pushToast("info", t("rnaseq.localEnrichNeedComparison"));
    return;
  }
  enrichrState.localComparison = comparison;
  enrichrState.localStatus = "running";
  enrichrState.localLogs = [];
  const requestId = ++localEnrichmentRequestId;

  try {
    const res = await rnaseqLocalEnrichRun(
      {
        v: RNASEQ_WIRE_VERSION,
        runDir,
        mode: enrichrState.localMode,
        comparison,
        organism: enrichrState.localOrganism,
        databases: [...enrichrState.localDatabases],
        direction: enrichrState.localDirection,
        pvalueCutoff: safeFloat(enrichrState.localPvalueCutoff, 0.05, 0.000001, 1),
        qvalueCutoff: safeFloat(enrichrState.localQvalueCutoff, 0.2, 0.000001, 1),
        topN: safeInt(enrichrState.localTopN, 15, 1, 200),
        geneIdType: enrichrState.localGeneIdType,
        rankMetric: enrichrState.localRankMetric,
        minGsSize: safeInt(enrichrState.localMinGsSize, 15, 3, 5000),
        maxGsSize: Math.max(
          safeInt(enrichrState.localMinGsSize, 15, 3, 5000) + 1,
          safeInt(enrichrState.localMaxGsSize, 500, 4, 10000),
        ),
      },
      (line) => {
        if (requestId !== localEnrichmentRequestId || runDir !== currentRunDirCandidate()) return;
        enrichrState.localLogs.push(line);
        if (enrichrState.localLogs.length > 500) enrichrState.localLogs.shift();
      },
    );
    if (requestId !== localEnrichmentRequestId) return;
    if (runDir !== currentRunDirCandidate()) {
      enrichrState.localStatus = "idle";
      return;
    }
    enrichrState.localStatus =
      res.status === "done" ? "done" : res.status === "cancelled" ? "cancelled" : "failed";
    if (res.status === "done") {
      enrichrState.localResult = res;
      enrichrState.localResultRevision += 1;
      pushToast("success", t("rnaseq.localEnrichDone", { count: res.terms.length }));
    } else if (res.status === "cancelled") {
      pushToast("info", t("rnaseq.enrichrCancelled"));
    } else {
      pushToast("error", res.error || t("rnaseq.enrichrRunFailed"));
    }
  } catch (err) {
    if (requestId !== localEnrichmentRequestId) return;
    if (runDir !== currentRunDirCandidate()) {
      enrichrState.localStatus = "idle";
      return;
    }
    enrichrState.localStatus = "failed";
    pushToast("error", errMsg(err));
  }
}
