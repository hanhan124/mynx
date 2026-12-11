import type { Comparison } from "../../lib/contracts/generated/rnaseq/Comparison.js";
import type { DeSummaryRow } from "../../lib/contracts/generated/rnaseq/DeSummaryRow.js";
import type { DeTableData } from "../../lib/contracts/generated/rnaseq/DeTableData.js";
import type { GeneExpressionData } from "../../lib/contracts/generated/rnaseq/GeneExpressionData.js";
import type { ImportData } from "../../lib/contracts/generated/rnaseq/ImportData.js";
import type { ImportRequest } from "../../lib/contracts/generated/rnaseq/ImportRequest.js";
import type { MatrixFormat } from "../../lib/contracts/generated/rnaseq/MatrixFormat.js";
import type { ResultFileItem } from "../../lib/contracts/generated/rnaseq/ResultFileItem.js";
import type { RunDirEntry } from "../../lib/contracts/generated/rnaseq/RunDirEntry.js";
import type { RunResult } from "../../lib/contracts/generated/rnaseq/RunResult.js";
import type { RnaSeqConfig } from "../../lib/contracts/generated/rnaseq/RnaSeqConfig.js";
import type { RDependencyStatus } from "../../lib/contracts/generated/r/RDependencyStatus.js";
import type { LogLine } from "../../lib/contracts/generated/task/LogLine.js";
import type { TaskRecord } from "../../lib/contracts/generated/task/TaskRecord.js";
import { SvelteSet } from "svelte/reactivity";
import { app, pushToast } from "../../app/state.svelte";
import { localizeErrorMessage, t } from "../../app/i18n.svelte";
import { rCheckDependencies, rInstallPackages, tasksList } from "../../app/tauri.js";
import {
  RNASEQ_WIRE_VERSION,
  defaultConfigSavePath,
  defaultOutputBase,
  onRInstallLog,
  pickOpenDir,
  pickOpenFile,
  pickSaveFile,
  readTextFileAt,
  rnaseqCancel,
  rnaseqDefaultConfig,
  rnaseqImportCounts,
  rnaseqListResultFiles,
  rnaseqListRuns,
  rnaseqLoadParams,
  rnaseqMergeConfig,
  rnaseqReadDeSummary,
  rnaseqReadDeTable,
  rnaseqReadGeneExpression,
  rnaseqRun,
  writeTextFileAt,
} from "./client.js";
import {
  DEMO_GENE_CLUSTERS,
  DEMO_MARKER_GENES,
  autoComparisonName,
  baseName,
  buildMethodsMarkdown,
  buildSampleSheetCsv,
  cleanGeneClusters,
  cleanGeneList,
  joinPath,
  parentDir,
  parseSampleSheetCsv,
  requiredPackagesForConfig,
  validComparisonsOf,
} from "./model.js";

/**
 * RNA-seq page state (runes). Ported from the legacy RnaSeqPage/store/
 * ImportStep/DesignStep/PlotsStep behavior: config collection against the
 * params.json contract, counts import, engine runs with channel logs and
 * cancellation, result gallery/history reload and config JSON IO.
 *
 * `config` starts as an inert placeholder and is replaced by the Rust
 * `rnaseq_default_config()` on init (defaults come from Rust); the page
 * gates rendering on `configReady`.
 */

export type PhaseState = "idle" | "running" | "success" | "error" | "cancelled";

export type StepId = "import" | "design" | "plots" | "enrich" | "results" | "history";

/** Run lifecycle mirror of the legacy state machine (RunStatus). */
export type RunPhase = "idle" | "running" | "done" | "failed" | "cancelled";

const LOG_CAP = 2000;

export interface RnaSeqState {
  /** Rust default config has been applied. */
  configReady: boolean;
  config: RnaSeqConfig;
  // Import
  importPhase: PhaseState;
  importMessage: string;
  importData: ImportData | null;
  importSourcePath: string;
  matrixFormat: MatrixFormat;
  // Run
  status: RunPhase;
  runIssueKey: string | null;
  logs: LogLine[];
  jobId: number | null;
  // Results
  resultDir: string;
  hasResult: boolean;
  /** Monotonic revision incremented on each result reload to bust WebView2 image cache. */
  resultRevision: number;
  deSummary: DeSummaryRow[];
  resultFiles: ResultFileItem[];
  // Interactive DEG Explorer
  activeComparison: string;
  deTable: DeTableData | null;
  deTablePhase: PhaseState;
  inspectedGene: string;
  geneExpr: GeneExpressionData | null;
  geneExprPhase: PhaseState;
  // History
  history: RunDirEntry[];
  historyPhase: PhaseState;
  // R packages
  rDeps: RDependencyStatus | null;
  installPhase: PhaseState;
  installLogs: LogLine[];
  installJobId: number | null;
  // UI
  step: StepId;
  tutorialOpen: boolean;
  /** Sample selected for the click-to-assign alternative. */
  selectedSample: string;
  dragOver: boolean;
  /** True once the user explicitly picked or loaded a custom output directory. */
  outputDirIsCustom: boolean;
}

/** Placeholder config before the Rust default arrives (never rendered). */
function placeholderConfig(): RnaSeqConfig {
  return {
    data_file: "",
    output_dir: "",
    run_name: "auto",
    sample_labels: {},
    batch: {},
    overall_genes: [],
    gene_clusters: {},
    input: {
      count_file: "",
      gene_col: 1,
      drop_empty_gene: true,
      duplicate_genes: "sum",
      rounding: "round",
    },
    groups: {},
    de: {
      method: "deseq2",
      padj: 0.05,
      log2fc: 1,
      bcv: 0.4,
      shrink: "none",
      use_batch: true,
      filter: { method: "filterByExpr", min_count: 10, min_total_count: 15, min_samples: 2 },
    },
    comparisons: [],
    heatmap: {
      transform: "vst",
      scale: "row",
      palette: "RdBu",
      reverse_palette: true,
      zlim: 2,
      group_palette: "Set2",
      gene_group_palette: "Dark2",
      cluster_rows: true,
      cluster_columns: false,
      row_distance: "pearson",
      column_distance: "euclidean",
      cluster_method: "ward.D2",
      column_names_rot: 0,
      column_names_side: "top",
      group_bar_height: 1,
      cluster_bar_width: 5,
      cluster_bar_side: "left",
      row_title_rot: 0,
      show_row_names: null,
      show_row_title: true,
      row_names_italic: true,
      show_column_names: true,
      show_annotation_name: false,
      group_legend_title: "",
      show_title: false,
      show_batch: true,
      font_size: 9,
      marker_font_size: 8,
      max_cluster_rows: 5000,
      use_raster: null,
      raster_quality: 1,
      formats: ["png"],
      dpi: 600,
    },
    overall_heatmap: {
      enabled: true,
      name: "overall",
      gene_source: "variable",
      top_n: "all",
      expressed_only: true,
      comparisons: null,
      max_genes: 2000,
      marker_genes: [],
      marker_add_missing: true,
      n_clusters: 3,
      sample_correlation: true,
      correlation_palette: "YlOrRd",
      correlation_show_annotation_name: false,
    },
    selected_heatmaps: [],
    plots: {
      formats: ["png"],
      dpi: 300,
      font_family: "Arial",
      base_size: 7,
      group_palette: "npg",
      plot_pad_mm: 2,
      label_halo: true,
      legend_gap_mm: 0.8,
      pca: [],
      volcano: {
        enabled: true,
        comparisons: null,
        label_top: 10,
        label_genes: null,
        point_size: 0.5,
        width_mm: 78,
        height_mm: 70,
        legend_pos: "right",
        show_subtitle: false,
      },
      additional: {
        enabled: true,
        ma: true,
        sample_distance: true,
        mds: true,
        library_size: true,
        expression_distribution: true,
        deg_summary: true,
        deg_dotplot: true,
        gene_expression: true,
        upset: true,
        deg_matrix: true,
        pca_scree: true,
        dispersion: true,
        pvalue_histogram: true,
        inferential_annotations: false,
        top_n: 15,
        label_top: 10,
        genes: [],
        width_mm: 89,
        height_mm: 70,
      },
    },
    steps: null,
  };
}

export const rnaseq = $state<RnaSeqState>({
  configReady: false,
  config: placeholderConfig(),
  importPhase: "idle",
  importMessage: "",
  importData: null,
  importSourcePath: "",
  matrixFormat: "counts_matrix",
  status: "idle",
  runIssueKey: null,
  logs: [],
  jobId: null,
  resultDir: "",
  hasResult: false,
  resultRevision: 0,
  deSummary: [],
  resultFiles: [],
  activeComparison: "",
  deTable: null,
  deTablePhase: "idle",
  inspectedGene: "",
  geneExpr: null,
  geneExprPhase: "idle",
  history: [],
  historyPhase: "idle",
  rDeps: null,
  installPhase: "idle",
  installLogs: [],
  installJobId: null,
  step: "import",
  tutorialOpen: false,
  selectedSample: "",
  dragOver: false,
  outputDirIsCustom: false,
});

/* ---------------------------------------------------------------------------
 * Derived helpers
 * ------------------------------------------------------------------------- */

function detailOf(err: unknown): string {
  if (err instanceof Error) return err.message;
  return String(err);
}

/** Rust validation messages arrive in zh; localize for the en UI. */
function localizedError(err: unknown): string {
  const message = detailOf(err);
  return localizeErrorMessage(message, app.language) || message;
}

/** Direct config mutation (proxy keeps nested reactivity). */
export function updateConfig(mutator: (draft: RnaSeqConfig) => void): void {
  mutator(rnaseq.config);
}

let initialized = false;

/** Idempotent init: fetch the Rust default config and check R packages. */
export async function initRnaseq(): Promise<void> {
  if (initialized) return;
  initialized = true;
  try {
    const config = await rnaseqDefaultConfig();
    rnaseq.config = config;
    rnaseq.configReady = true;
    void checkRDependencies();
  } catch (err) {
    initialized = false;
    pushToast("error", localizedError(err));
  }
}

/** True when a counts file has been imported successfully. */
export function importReady(): boolean {
  return (
    !!rnaseq.config.data_file &&
    rnaseq.config.data_file === rnaseq.config.input.count_file &&
    rnaseq.importData !== null
  );
}

/** Minimum group size across non-empty groups (Infinity when none). */
export function minGroupN(): number {
  const sizes = Object.values(rnaseq.config.groups)
    .filter((g) => g.length > 0)
    .map((g) => g.length);
  if (sizes.length === 0) return Infinity;
  return Math.min(...sizes);
}

/** Samples known to the page: import columns first, group members fallback. */
export function allSamples(): string[] {
  const cols = rnaseq.importData?.sampleCols;
  if (cols && cols.length > 0) return cols;
  return Object.values(rnaseq.config.groups).flat();
}

/** Samples not yet assigned to any group. */
export function poolSamples(): string[] {
  // SvelteSet keeps the reactivity lint happy; the set is inert bookkeeping.
  const assigned = new SvelteSet(Object.values(rnaseq.config.groups).flat());
  return allSamples().filter((s) => !assigned.has(s));
}

/* ---------------------------------------------------------------------------
 * Import (step 1)
 * ------------------------------------------------------------------------- */

/**
 * Imports a counts file via `rnaseq_import_counts` and points the config at
 * the normalized cache. Throws on failure so call sites decide the toast.
 */
export async function importCounts(path: string, fmt?: MatrixFormat): Promise<ImportData> {
  const useFmt: MatrixFormat = fmt ?? rnaseq.matrixFormat;
  rnaseq.matrixFormat = useFmt;
  rnaseq.importPhase = "running";
  rnaseq.importMessage = t("rnaseq.importing");
  try {
    const input = rnaseq.config.input;
    const request: ImportRequest = {
      v: RNASEQ_WIRE_VERSION,
      path,
      matrixFormat: useFmt,
      geneCol: input.gene_col > 0 ? input.gene_col : 1,
      dropEmptyGene: input.drop_empty_gene,
      duplicateGenes: input.duplicate_genes,
      rounding: input.rounding,
      writeNormalizedCsv: true,
    };
    const data = await rnaseqImportCounts(request);
    rnaseq.importData = data;
    const actual = data.dataFile || path;
    rnaseq.config.data_file = actual;
    rnaseq.config.input.count_file = actual;
    rnaseq.importSourcePath = data.sourceFile || path;
    const inputFolder = parentDir(rnaseq.importSourcePath);
    if (inputFolder && (!rnaseq.config.output_dir.trim() || !rnaseq.outputDirIsCustom)) {
      rnaseq.config.output_dir = inputFolder;
      rnaseq.outputDirIsCustom = false;
    }
    if (data.matrixFormatApplied) rnaseq.matrixFormat = data.matrixFormatApplied;
    rnaseq.importPhase = "success";
    rnaseq.importMessage = "";
    return data;
  } catch (err) {
    rnaseq.importPhase = "error";
    rnaseq.importMessage = detailOf(err);
    throw err;
  }
}

/** Warnings from the latest import (display helper; empty when none). */
export function importWarnings(): string[] {
  return rnaseq.importData?.warnings ?? [];
}

/** Label for the applied matrix format chip. */
export function appliedFormatLabel(): string {
  const applied = rnaseq.importData?.matrixFormatApplied;
  if (applied === "featurecounts") return "featureCounts";
  if (applied === "htseq") return "HTSeq";
  return t("rnaseq.fmtMatrix");
}

/* ---------------------------------------------------------------------------
 * Groups editor (step 2)
 * ------------------------------------------------------------------------- */

/** Appends an empty group named Group<n> and returns its name. */
export function addGroup(): string {
  const groups = rnaseq.config.groups;
  let i = Object.keys(groups).length + 1;
  while (groups[`Group${i}`]) i += 1;
  const name = `Group${i}`;
  groups[name] = [];
  return name;
}

/** Renames a group in place (order preserved) and syncs comparisons. */
export function renameGroup(oldName: string, nextName: string): void {
  const name = nextName.trim();
  const cfg = rnaseq.config;
  if (!name || name === oldName) return;
  if (cfg.groups[name]) {
    pushToast("error", t("rnaseq.errGroupExists"));
    return;
  }
  const next: Record<string, string[]> = {};
  for (const [key, samples] of Object.entries(cfg.groups)) {
    next[key === oldName ? name : key] = samples;
  }
  cfg.groups = next;
  cfg.comparisons = cfg.comparisons.map((c) => ({
    ...c,
    case: c.case === oldName ? name : c.case,
    control: c.control === oldName ? name : c.control,
  }));
}

/** Removes a group plus every comparison referencing it. */
export function removeGroup(name: string): void {
  delete rnaseq.config.groups[name];
  rnaseq.config.comparisons = rnaseq.config.comparisons.filter(
    (c) => c.case !== name && c.control !== name,
  );
}

/** Number of comparisons referencing a group (delete confirmation copy). */
export function comparisonsUsingGroup(name: string): number {
  return rnaseq.config.comparisons.filter((c) => c.case === name || c.control === name)
    .length;
}

/**
 * Moves a sample into a group (removes it from every other group first, so
 * a sample lives in at most one group — the legacy pool UX invariant).
 */
export function assignSample(sample: string, target: string): void {
  const groups = rnaseq.config.groups;
  if (!target || !(target in groups)) return;
  for (const key of Object.keys(groups)) {
    groups[key] = groups[key].filter((s) => s !== sample);
  }
  groups[target] = [...(groups[target] ?? []), sample];
}

/** Removes a sample from every group (back to the pool). */
export function unassignSample(sample: string): void {
  const groups = rnaseq.config.groups;
  for (const key of Object.keys(groups)) {
    groups[key] = groups[key].filter((s) => s !== sample);
  }
}

/** Moves a group left/right in insertion order (controls heatmap & plot order). */
export function moveGroupOrder(name: string, delta: -1 | 1): void {
  const entries = Object.entries(rnaseq.config.groups);
  const idx = entries.findIndex(([k]) => k === name);
  const nextIdx = idx + delta;
  if (idx < 0 || nextIdx < 0 || nextIdx >= entries.length) return;
  const [item] = entries.splice(idx, 1);
  entries.splice(nextIdx, 0, item);
  const reordered: Record<string, string[]> = {};
  for (const [k, v] of entries) reordered[k] = v;
  rnaseq.config.groups = reordered;
}

/** Drag-and-drop reorder of a group relative to another group (`before` or `after`). */
export function reorderGroup(
  fromName: string,
  toName: string,
  position: "before" | "after" = "before",
): void {
  if (!fromName || !toName || fromName === toName) return;
  const entries = Object.entries(rnaseq.config.groups);
  const fromIdx = entries.findIndex(([k]) => k === fromName);
  const toIdx = entries.findIndex(([k]) => k === toName);
  if (fromIdx < 0 || toIdx < 0) return;
  const [moved] = entries.splice(fromIdx, 1);
  const adjustedTarget = entries.findIndex(([k]) => k === toName);
  const insertAt = position === "after" ? adjustedTarget + 1 : adjustedTarget;
  entries.splice(insertAt, 0, moved);
  const reordered: Record<string, string[]> = {};
  for (const [k, v] of entries) reordered[k] = v;
  rnaseq.config.groups = reordered;
}

/** Reorders a sample before another sample inside the same group (or moves it there). */
export function reorderSampleInGroup(
  groupName: string,
  sample: string,
  beforeSample: string,
): void {
  const groups = rnaseq.config.groups;
  if (!(groupName in groups) || !sample || sample === beforeSample) return;
  for (const key of Object.keys(groups)) {
    groups[key] = groups[key].filter((s) => s !== sample);
  }
  const list = [...(groups[groupName] ?? [])];
  const idx = list.indexOf(beforeSample);
  if (idx < 0) list.push(sample);
  else list.splice(idx, 0, sample);
  groups[groupName] = list;
}

/** Bulk-assign multiple samples into a group in one transaction. */
export function batchAssignSamples(samples: readonly string[], target: string): void {
  if (!target || !(target in rnaseq.config.groups)) return;
  for (const sample of samples) assignSample(sample, target);
}

/** Bulk-unassign multiple samples back to the unassigned pool. */
export function batchUnassignSamples(samples: readonly string[]): void {
  for (const sample of samples) unassignSample(sample);
}

/** Creates (or reuses) a group by name and moves all given samples into it in one step. */
export function createGroupWithSamples(rawName: string, samples: readonly string[]): string | null {
  const name = rawName.trim();
  if (!name) return null;
  if (!(name in rnaseq.config.groups)) {
    rnaseq.config.groups[name] = [];
  }
  for (const sample of samples) assignSample(sample, name);
  return name;
}

/**
 * Turns each selected sample into its own single-replicate group (n=1), using
 * its display label if set or raw column name otherwise.
 */
export function createIndividualGroups(samples: readonly string[]): number {
  let count = 0;
  for (const sample of samples) {
    const base = rnaseq.config.sample_labels[sample]?.trim() || sample;
    let name = base;
    let suffix = 2;
    while (
      name in rnaseq.config.groups &&
      !(rnaseq.config.groups[name].length === 1 && rnaseq.config.groups[name][0] === sample)
    ) {
      name = `${base}_${suffix}`;
      suffix += 1;
    }
    if (!(name in rnaseq.config.groups)) {
      rnaseq.config.groups[name] = [];
    }
    assignSample(sample, name);
    count += 1;
  }
  return count;
}

/** Moves every member of a group back to the unassigned pool while keeping the group. */
export function clearGroupSamples(name: string): void {
  if (name in rnaseq.config.groups) {
    rnaseq.config.groups[name] = [];
  }
}

/** Batch-applies display labels (clears entries identical to the raw sample column name). */
export function applySampleLabels(updates: Record<string, string>): void {
  for (const [sample, rawLabel] of Object.entries(updates)) {
    const label = rawLabel.trim();
    if (!label || label === sample) {
      delete rnaseq.config.sample_labels[sample];
    } else {
      rnaseq.config.sample_labels[sample] = label;
    }
  }
}

/** Resets custom display labels for the given samples (or all samples when omitted). */
export function clearSampleLabels(samples?: readonly string[]): void {
  if (!samples) {
    rnaseq.config.sample_labels = {};
    return;
  }
  for (const s of samples) {
    delete rnaseq.config.sample_labels[s];
  }
}

/** Apply heuristically inferred groups (replaces current grouping, syncs comparisons). */
export function applyAutoGroups(inferred: Record<string, string[]>): void {
  const next: Record<string, string[]> = {};
  for (const [name, list] of Object.entries(inferred)) {
    const trimmed = name.trim();
    if (trimmed && list.length > 0) next[trimmed] = [...list];
  }
  rnaseq.config.groups = next;
  const validSet = new SvelteSet(Object.keys(next));
  rnaseq.config.comparisons = rnaseq.config.comparisons.filter(
    (c) => validSet.has(c.case) && validSet.has(c.control),
  );
}

/** Import `sample,group[,batch,label]` CSV/TSV sample metadata sheet. */
export async function importSampleSheetFromDialog(): Promise<boolean> {
  const picked = await pickOpenFile({
    title: t("rnaseq.importSampleSheet"),
    filters: [{ name: "CSV / TSV", extensions: ["csv", "tsv", "txt"] }],
  });
  if (!picked) return false;
  try {
    const text = await readTextFileAt(picked);
    const parsed = parseSampleSheetCsv(text, allSamples());
    if (parsed.matchedCount === 0) {
      pushToast("error", t("rnaseq.sampleSheetNoMatch"));
      return false;
    }
    if (Object.keys(parsed.groups).length > 0) {
      rnaseq.config.groups = parsed.groups;
      const validSet = new SvelteSet(Object.keys(parsed.groups));
      rnaseq.config.comparisons = rnaseq.config.comparisons.filter(
        (c) => validSet.has(c.case) && validSet.has(c.control),
      );
    }
    if (Object.keys(parsed.batch).length > 0) {
      rnaseq.config.batch = parsed.batch;
    }
    for (const [sample, label] of Object.entries(parsed.sampleLabels)) {
      rnaseq.config.sample_labels[sample] = label;
    }
    pushToast(
      "success",
      t("rnaseq.sampleSheetImported", {
        matched: parsed.matchedCount,
        groups: Object.keys(parsed.groups).length,
      }),
    );
    return true;
  } catch (err) {
    pushToast("error", localizedError(err));
    return false;
  }
}

/** Export current sample metadata (`colData.csv`). */
export async function exportSampleSheetToDialog(): Promise<void> {
  const samples = allSamples();
  if (samples.length === 0) return;
  const target = await pickSaveFile({
    defaultPath: "rnaseq_sample_sheet.csv",
    filters: [{ name: "CSV", extensions: ["csv"] }],
  });
  if (!target) return;
  try {
    await writeTextFileAt(target, buildSampleSheetCsv(rnaseq.config, samples));
    pushToast("success", t("rnaseq.sampleSheetExported", { path: target }));
  } catch (err) {
    pushToast("error", localizedError(err));
  }
}

/* ---------------------------------------------------------------------------
 * Batch covariate editor (step 2)
 * ------------------------------------------------------------------------- */

export function addBatch(): void {
  const batch = rnaseq.config.batch;
  let i = Object.keys(batch).length + 1;
  while (batch[`Batch${i}`]) i += 1;
  batch[`Batch${i}`] = [];
}

export function renameBatch(oldName: string, nextName: string): void {
  const name = nextName.trim();
  const batch = rnaseq.config.batch;
  if (!name || name === oldName || batch[name]) return;
  const next: Record<string, string[]> = {};
  for (const [key, value] of Object.entries(batch)) {
    next[key === oldName ? name : key] = value;
  }
  rnaseq.config.batch = next;
}

export function removeBatch(name: string): void {
  const next: Record<string, string[]> = {};
  for (const [key, value] of Object.entries(rnaseq.config.batch)) {
    if (key !== name) next[key] = value;
  }
  rnaseq.config.batch = next;
}

/** Exclusive sample membership: toggling an already-assigned sample removes it; otherwise moves it. */
export function toggleBatchSample(batch: string, sample: string): void {
  const alreadyInTarget = (rnaseq.config.batch[batch] ?? []).includes(sample);
  const next: Record<string, string[]> = {};
  for (const [key, value] of Object.entries(rnaseq.config.batch)) {
    next[key] = value.filter((s) => s !== sample);
  }
  if (!alreadyInTarget) {
    const members = next[batch] ?? [];
    members.push(sample);
    next[batch] = members;
  }
  rnaseq.config.batch = next;
}

/** Explicitly set a sample's batch (empty string clears its batch assignment). */
export function setSampleBatch(sample: string, targetBatch: string): void {
  const next: Record<string, string[]> = {};
  for (const [key, value] of Object.entries(rnaseq.config.batch)) {
    next[key] = value.filter((s) => s !== sample);
  }
  if (targetBatch && targetBatch in next) {
    next[targetBatch].push(sample);
  }
  rnaseq.config.batch = next;
}

/** Bulk-set batch for multiple samples. */
export function batchAssignBatch(samples: readonly string[], targetBatch: string): void {
  for (const sample of samples) setSampleBatch(sample, targetBatch);
}

/** Grouped samples that have no batch yet ("" when batches unset). */
export function missingBatchSamples(): string[] {
  const cfg = rnaseq.config;
  const batch = cfg.batch ?? {};
  if (Object.keys(batch).length === 0) return [];
  const grouped = new SvelteSet(Object.values(cfg.groups).flat());
  const assigned = new SvelteSet(Object.values(batch).flat());
  return [...grouped].filter((s) => !assigned.has(s));
}

/* ---------------------------------------------------------------------------
 * Comparisons editor (step 2)
 * ------------------------------------------------------------------------- */

export function addComparison(): void {
  rnaseq.config.comparisons.push({ name: "", case: "", control: "", mode: "auto" });
}

/** Applies a patch; regenerates the auto name when case/control changed. */
export function updateComparison(index: number, patch: Partial<Comparison>): void {
  const c = rnaseq.config.comparisons[index];
  if (!c) return;
  const prev = { ...c };
  Object.assign(c, patch);
  if (patch.case !== undefined || patch.control !== undefined) {
    if (!c.name || c.name === autoComparisonName(prev)) {
      c.name = autoComparisonName(c);
    }
  }
}

export function removeComparison(index: number): void {
  rnaseq.config.comparisons.splice(index, 1);
}

/** Generate `Every Other Group vs controlGroup` without duplicating existing pairs. */
export function generateAllVsControl(controlGroup: string): number {
  const groups = Object.keys(rnaseq.config.groups).filter((g) => (rnaseq.config.groups[g]?.length ?? 0) > 0);
  if (!controlGroup || !groups.includes(controlGroup)) return 0;
  const existing = new SvelteSet(rnaseq.config.comparisons.map((c) => `${c.case}||${c.control}`));
  let added = 0;
  for (const g of groups) {
    if (g === controlGroup) continue;
    const key = `${g}||${controlGroup}`;
    if (existing.has(key)) continue;
    existing.add(key);
    rnaseq.config.comparisons.push({
      name: autoComparisonName({ case: g, control: controlGroup }),
      case: g,
      control: controlGroup,
      mode: "auto",
    });
    added += 1;
  }
  return added;
}

/** Generate all unique pairwise comparisons (i > j so later groups are case vs earlier control). */
export function generateAllPairwise(): number {
  const groups = Object.keys(rnaseq.config.groups).filter((g) => (rnaseq.config.groups[g]?.length ?? 0) > 0);
  const existing = new SvelteSet(rnaseq.config.comparisons.map((c) => `${c.case}||${c.control}`));
  let added = 0;
  for (let i = 0; i < groups.length; i += 1) {
    for (let j = i + 1; j < groups.length; j += 1) {
      const caseG = groups[j];
      const ctrlG = groups[i];
      const key = `${caseG}||${ctrlG}`;
      if (existing.has(key)) continue;
      existing.add(key);
      rnaseq.config.comparisons.push({
        name: autoComparisonName({ case: caseG, control: ctrlG }),
        case: caseG,
        control: ctrlG,
        mode: "auto",
      });
      added += 1;
    }
  }
  return added;
}

/* ---------------------------------------------------------------------------
 * Run machine
 * ------------------------------------------------------------------------- */

/** Legacy pre-run validation order; returns the i18n key of the first failure. */
export function runValidationFailure(steps: string[]): string | null {
  const cfg = rnaseq.config;
  if (!cfg.data_file) return "rnaseq.errDataRequired";
  if (steps.includes("de")) {
    if (validComparisonsOf(cfg).length === 0) return "rnaseq.errComparisonsRequired";
    if (missingBatchSamples().length > 0) return "rnaseq.errBatchIncomplete";
  }
  return null;
}

function appendLog(line: LogLine): void {
  rnaseq.logs.push(line);
  if (rnaseq.logs.length > LOG_CAP) {
    rnaseq.logs.splice(0, rnaseq.logs.length - LOG_CAP);
  }
}

/** Whether the run name asks for a fresh timestamped folder per run. */
function isAutoRunName(name: string): boolean {
  const trimmed = name.trim();
  return trimmed === "" || trimmed.toLowerCase() === "auto";
}

/** `run_YYYYMMDD_HHMMSS` in local time (one folder per run). */
// A one-off timestamp read, never rendered or mutated: no SvelteDate needed.
// eslint-disable-next-line svelte/prefer-svelte-reactivity
export function autoRunName(now: Date = new Date()): string {
  const pad = (value: number) => String(value).padStart(2, "0");
  return (
    `run_${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}_` +
    `${pad(now.getHours())}${pad(now.getMinutes())}${pad(now.getSeconds())}`
  );
}

/**
 * Loads the folder this run actually wrote (as reported by the runner, never
 * "the newest folder", which could belong to another run). An `auto` name
 * stays `auto` so the next run gets its own folder again.
 */
async function finishSuccessfulRun(result: RunResult, outputBase: string, keepAuto: boolean): Promise<void> {
  rnaseq.config.output_dir = outputBase;
  if (!keepAuto && result.runName) rnaseq.config.run_name = result.runName;
  await readResultData(result.outputDir);
}

/**
 * Runs the engine with the selected steps. The config snapshot carries the
 * `steps` field exactly like the legacy runner did.
 */
export async function startRun(steps: string[]): Promise<boolean> {
  if (rnaseq.status === "running") return false;
  rnaseq.runIssueKey = runValidationFailure(steps);
  if (rnaseq.runIssueKey) return false;
  rnaseq.logs = [];
  rnaseq.status = "running";
  rnaseq.jobId = null;
  const auto = isAutoRunName(rnaseq.config.run_name);
  // Figure-only re-renders (no "de" step) must reuse the active run directory so
  // DE-dependent plots (Volcano, MA, DEG summary/dotplot/UpSet, p-value hist,
  // DEG heatmaps) find existing DE/ tables instead of creating an empty new folder.
  const reuseActiveRunDir = !steps.includes("de") && auto && Boolean(rnaseq.resultDir);
  const runOutputDir = reuseActiveRunDir
    ? parentDir(rnaseq.resultDir) || rnaseq.config.output_dir
    : rnaseq.config.output_dir;
  const runName = reuseActiveRunDir
    ? baseName(rnaseq.resultDir)
    : auto
      ? autoRunName()
      : rnaseq.config.run_name.trim();
  const runCfg: RnaSeqConfig = {
    ...$state.snapshot(rnaseq.config),
    output_dir: runOutputDir,
    run_name: runName,
    steps,
  };
  try {
    const result = await rnaseqRun(runCfg, steps, appendLog);
    rnaseq.status =
      result.status === "done" ? "done" : result.status === "cancelled" ? "cancelled" : "failed";
    if (result.status === "done") {
      const outputBase = runCfg.output_dir.trim() || (await defaultOutputBase());
      await finishSuccessfulRun(result, outputBase, auto);
      if (app.route !== "/rnaseq") pushToast("success", t("rnaseq.runDoneToast"));
      return true;
    } else if (result.status === "cancelled") {
      if (app.route !== "/rnaseq") pushToast("info", t("rnaseq.runCancelledToast"));
    } else {
      const message = t("rnaseq.runFailedToast", { code: result.exitCode });
      appendLog({ v: RNASEQ_WIRE_VERSION, tsMs: Date.now(), level: "error", message });
      if (app.route !== "/rnaseq") pushToast("error", message);
    }
  } catch (err) {
    appendLog({
      v: RNASEQ_WIRE_VERSION,
      tsMs: Date.now(),
      level: "error",
      message: detailOf(err),
    });
    rnaseq.status = "failed";
    if (app.route !== "/rnaseq") pushToast("error", localizedError(err));
  }
  return false;
}

function newestRunningRunJob(tasks: readonly TaskRecord[]): number | null {
  let best: TaskRecord | null = null;
  for (const task of tasks) {
    if (task.kind !== "rnaseqRun") continue;
    if (task.status !== "running" && task.status !== "queued") continue;
    if (!best || task.id > best.id) best = task;
  }
  return best ? best.id : null;
}

/** Resolves the running run job id (task center first, list fallback). */
export async function resolveRunJobId(): Promise<number | null> {
  const reactive = newestRunningRunJob(app.tasks);
  if (reactive !== null) return reactive;
  try {
    return newestRunningRunJob(await tasksList());
  } catch {
    return null;
  }
}

export async function cancelRun(): Promise<void> {
  const jobId = await resolveRunJobId();
  if (jobId === null) return;
  rnaseq.jobId = jobId;
  try {
    await rnaseqCancel(jobId);
  } catch {
    // The run may already be finished; the terminal result decides the UI.
  }
}

/** Toggles the click-to-assign sample selection (keyboard-friendly path). */
export function selectSample(sample: string): void {
  rnaseq.selectedSample = rnaseq.selectedSample === sample ? "" : sample;
}

/**
 * Step gating: import, history, and enrich are always accessible; design and
 * plots require a data file (or an already-loaded result for plots/results).
 * Plots is no longer locked behind running DE first so users can configure
 * heatmap / PCA / volcano settings ahead of time.
 */
export function canGoStep(step: StepId): boolean {
  return !(
    step !== "import" &&
    step !== "history" &&
    step !== "enrich" &&
    step !== "results" &&
    !rnaseq.config.data_file &&
    !(step === "plots" && rnaseq.hasResult)
  );
}

export function goStep(step: StepId): boolean {
  if (!canGoStep(step)) return false;
  rnaseq.step = step;
  rnaseq.selectedSample = "";
  if (step === "history") void loadHistory();
  if (step === "results") void refreshResult();
  return true;
}

/* ---------------------------------------------------------------------------
 * Results
 * ------------------------------------------------------------------------- */

/**
 * Reads DE summary + result files for a run directory. A directory counts
 * as a run result when it yields any image or a DE_summary table.
 */
async function readResultData(dir: string): Promise<boolean> {
  rnaseq.resultDir = dir;
  let files: ResultFileItem[];
  let summary: DeSummaryRow[] | null;
  try {
    files = await rnaseqListResultFiles(dir);
  } catch {
    files = [];
  }
  try {
    summary = await rnaseqReadDeSummary(dir);
  } catch {
    summary = null;
  }
  rnaseq.resultFiles = files;
  rnaseq.deSummary = summary ?? [];
  rnaseq.hasResult = files.length > 0 || summary !== null;
  rnaseq.resultRevision += 1;
  rnaseq.deTable = null;
  rnaseq.deTablePhase = "idle";
  rnaseq.geneExpr = null;
  rnaseq.geneExprPhase = "idle";
  rnaseq.inspectedGene = "";
  rnaseq.activeComparison = rnaseq.deSummary[0]?.comparison ?? "";
  return rnaseq.hasResult;
}

/** Load full DE gene table for one comparison into Results Explorer. */
export async function loadDeTable(comparison: string): Promise<void> {
  const dir = currentRunDirCandidate();
  if (!dir || !comparison) return;
  rnaseq.activeComparison = comparison;
  rnaseq.deTablePhase = "running";
  try {
    const data = await rnaseqReadDeTable(dir, comparison);
    if (rnaseq.activeComparison === comparison) {
      rnaseq.deTable = data;
      rnaseq.deTablePhase = "success";
    }
  } catch (err) {
    rnaseq.deTable = null;
    rnaseq.deTablePhase = "error";
    pushToast("error", localizedError(err));
  }
}

/** Load per-sample expression series for one gene to display in DEG Explorer. */
export async function inspectGeneExpression(gene: string): Promise<void> {
  const dir = currentRunDirCandidate();
  const sym = gene.trim();
  if (!dir || !sym) return;
  rnaseq.inspectedGene = sym;
  rnaseq.geneExprPhase = "running";
  try {
    const data = await rnaseqReadGeneExpression(dir, [sym]);
    if (rnaseq.inspectedGene === sym) {
      rnaseq.geneExpr = data;
      rnaseq.geneExprPhase = "success";
    }
  } catch {
    rnaseq.geneExpr = null;
    rnaseq.geneExprPhase = "error";
  }
}

/** Send selected genes from DEG Explorer into overall heatmap markers or target gene plot. */
export function sendGenesToOverallMarkers(genes: readonly string[]): void {
  const merged = cleanGeneList([...rnaseq.config.overall_heatmap.marker_genes, ...genes]);
  rnaseq.config.overall_heatmap.marker_genes = merged;
  rnaseq.config.plots.additional.genes = cleanGeneList([
    ...rnaseq.config.plots.additional.genes,
    ...genes,
  ]);
  pushToast("success", t("rnaseq.genesSentToHeatmap", { count: genes.length }));
}

/** Opt-in demo gene sets (replaces old hardcoded RPE defaults). */
export function loadDemoGeneSets(): void {
  rnaseq.config.overall_heatmap.marker_genes = [...DEMO_MARKER_GENES];
  rnaseq.config.plots.additional.genes = [...DEMO_MARKER_GENES.slice(0, 8)];
  rnaseq.config.gene_clusters = Object.fromEntries(
    Object.entries(DEMO_GENE_CLUSTERS).map(([k, v]) => [k, [...v]]),
  );
  if (rnaseq.config.selected_heatmaps.length === 0) {
    rnaseq.config.selected_heatmaps.push({
      name: "gene_clusters",
      title: "Demo gene clusters",
      enabled: true,
      samples: null,
      gene_groups: null,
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
    });
  }
  pushToast("success", t("rnaseq.demoGenesLoaded"));
}

/** Export a publication-ready Methods Markdown file for the current analysis. */
export async function exportMethodsMarkdown(): Promise<void> {
  const md = buildMethodsMarkdown(rnaseq.config, rnaseq.deSummary);
  const target = await pickSaveFile({
    defaultPath: "rnaseq_methods.md",
    filters: [{ name: "Markdown", extensions: ["md"] }],
  });
  if (!target) return;
  try {
    await writeTextFileAt(target, md);
    pushToast("success", t("rnaseq.methodsExported", { path: target }));
  } catch (err) {
    pushToast("error", localizedError(err));
  }
}

/** Current run dir: explicit dir first, then output_dir + run_name. */
export function currentRunDirCandidate(): string {
  if (rnaseq.resultDir) return rnaseq.resultDir;
  const cfg = rnaseq.config;
  if (cfg.output_dir && cfg.run_name && cfg.run_name !== "auto") {
    return joinPath(cfg.output_dir, cfg.run_name);
  }
  return "";
}

/** Re-reads the current run directory (no validation toast). */
export async function refreshResult(): Promise<boolean> {
  const dir = currentRunDirCandidate();
  if (!dir) {
    rnaseq.hasResult = false;
    rnaseq.deSummary = [];
    rnaseq.resultFiles = [];
    return false;
  }
  return readResultData(dir);
}

/**
 * Loads an engine run directory: reads the results, forces
 * `output_dir`/`run_name` from the picked path and restores the config from
 * prepared/params.json via the Rust merge (legacy loadResultDir).
 */
export async function loadResultDir(path: string): Promise<boolean> {
  const p = (path || "").trim();
  if (!p) return false;
  const ok = await readResultData(p);
  if (!ok) {
    rnaseq.resultDir = "";
    pushToast("error", t("rnaseq.errNotRunDir"));
    return false;
  }
  const norm = p.replace(/[\\/]+$/, "");
  const runName = baseName(norm);
  const baseDir = parentDir(norm);
  let paramsLoaded = false;
  try {
    const params = await rnaseqLoadParams(p);
    const snapshot = $state.snapshot(params) as RnaSeqConfig & { steps?: string[] | null };
    // Runtime steps are never restored (legacy mergeRunParams).
    const { steps: _steps, ...rest } = snapshot;
    void _steps;
    rnaseq.config = await rnaseqMergeConfig({ ...rest, output_dir: baseDir, run_name: runName });
    cleanLoadedConfig();
    paramsLoaded = true;
  } catch {
    // No params.json: keep the current config (legacy info toast).
  }
  rnaseq.config.output_dir = baseDir;
  rnaseq.config.run_name = runName;
  rnaseq.outputDirIsCustom = Boolean(baseDir);
  pushToast(
    paramsLoaded ? "success" : "info",
    t(paramsLoaded ? "rnaseq.resultLoaded" : "rnaseq.resultLoadedNoParams"),
  );
  return true;
}

/* ---------------------------------------------------------------------------
 * History
 * ------------------------------------------------------------------------- */

/** Lists run directories under the current output base (newest first). */
export async function loadHistory(): Promise<void> {
  if (rnaseq.historyPhase === "running") return;
  rnaseq.historyPhase = "running";
  try {
    const base = rnaseq.config.output_dir.trim() || (await defaultOutputBase());
    rnaseq.history = await rnaseqListRuns(base);
    rnaseq.historyPhase = "success";
  } catch (err) {
    rnaseq.history = [];
    rnaseq.historyPhase = "error";
    pushToast("error", localizedError(err));
  }
}

/** Clean gene lists on loaded configs without injecting domain-specific defaults. */
function cleanLoadedConfig(): void {
  const cfg = rnaseq.config;
  cfg.overall_genes = cleanGeneList(cfg.overall_genes);
  cfg.overall_heatmap.marker_genes = cleanGeneList(cfg.overall_heatmap.marker_genes);
  cfg.gene_clusters = cleanGeneClusters(cfg.gene_clusters);
}

/* ---------------------------------------------------------------------------
 * Config IO (save/load JSON)
 * ------------------------------------------------------------------------- */

/** Saves the config JSON (runtime `steps` stripped, legacy parity). */
export async function saveConfigToDialog(): Promise<void> {
  const target = await pickSaveFile({
    defaultPath: await defaultConfigSavePath(),
    filters: [{ name: t("rnaseq.jsonFilter"), extensions: ["json"] }],
  });
  if (!target) return;
  try {
    const snapshot = $state.snapshot(rnaseq.config) as RnaSeqConfig & {
      steps?: string[] | null;
    };
    const { steps: _steps, ...serializable } = snapshot;
    void _steps;
    await writeTextFileAt(target, JSON.stringify(serializable, null, 2));
    pushToast("success", t("rnaseq.configSaved", { path: target }));
  } catch (err) {
    pushToast("error", detailOf(err));
  }
}

/** Loads a config JSON: merge over defaults, then re-import the data file. */
export async function loadConfigFromDialog(): Promise<void> {
  const picked = await pickOpenFile({
    filters: [{ name: t("rnaseq.jsonFilter"), extensions: ["json"] }],
  });
  if (!picked) return;
  try {
    const text = await readTextFileAt(picked);
    const parsed = JSON.parse(text) as Record<string, unknown>;
    rnaseq.config = await rnaseqMergeConfig(parsed);
    cleanLoadedConfig();
    rnaseq.outputDirIsCustom = Boolean(rnaseq.config.output_dir.trim());
    const input = parsed.input as Record<string, unknown> | undefined;
    const df = typeof parsed.data_file === "string" ? parsed.data_file : "";
    const cf =
      input && typeof input.count_file === "string" ? (input.count_file as string) : "";
    if (df || cf) {
      try {
        await importCounts(df || cf);
      } catch {
        pushToast("info", t("rnaseq.configImportFailed"));
      }
    }
    pushToast("success", t("rnaseq.configLoaded"));
  } catch (err) {
    pushToast("error", detailOf(err));
  }
}

/* ---------------------------------------------------------------------------
 * Output dir picker
 * ------------------------------------------------------------------------- */

export async function pickOutputDir(): Promise<void> {
  const picked = await pickOpenDir({
    defaultPath: rnaseq.config.output_dir || undefined,
  });
  if (picked) {
    rnaseq.config.output_dir = picked;
    rnaseq.outputDirIsCustom = true;
  }
}

/** Resets output_dir back to the imported count file's parent directory. */
export function resetOutputDirToInput(): void {
  const inputFolder = parentDir(rnaseq.importSourcePath);
  if (!inputFolder) return;
  rnaseq.config.output_dir = inputFolder;
  rnaseq.outputDirIsCustom = false;
}

/* ---------------------------------------------------------------------------
 * R dependencies
 * ------------------------------------------------------------------------- */

export async function checkRDependencies(): Promise<void> {
  try {
    rnaseq.rDeps = await rCheckDependencies(requiredPackagesForConfig(rnaseq.config));
  } catch {
    rnaseq.rDeps = null;
  }
}

function appendInstallLog(line: LogLine): void {
  rnaseq.installLogs.push(line);
  if (rnaseq.installLogs.length > LOG_CAP) {
    rnaseq.installLogs.splice(0, rnaseq.installLogs.length - LOG_CAP);
  }
}

/** Installs the missing engine packages; logs stream on mynx://r-install-log. */
export async function installMissingPackages(): Promise<void> {
  if (rnaseq.installPhase === "running") return;
  rnaseq.installPhase = "running";
  rnaseq.installLogs = [];
  rnaseq.installJobId = null;
  const unlisten = await onRInstallLog(appendInstallLog).catch(() => null);
  try {
    const taskId = await rInstallPackages(requiredPackagesForConfig(rnaseq.config));
    rnaseq.installJobId = taskId;
    rnaseq.installPhase = "success";
    pushToast("success", t("rnaseq.rInstallDone"));
  } catch (err) {
    rnaseq.installPhase = "error";
    pushToast("error", t("rnaseq.rInstallFailed", { detail: localizedError(err) }));
  } finally {
    unlisten?.();
    void checkRDependencies();
  }
}
