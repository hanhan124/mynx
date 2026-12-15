import type { Comparison } from "../../lib/contracts/generated/rnaseq/Comparison.js";
import type { DeSummaryRow } from "../../lib/contracts/generated/rnaseq/DeSummaryRow.js";
import type { MatrixFormat } from "../../lib/contracts/generated/rnaseq/MatrixFormat.js";
import type { ResultFileItem } from "../../lib/contracts/generated/rnaseq/ResultFileItem.js";
import type { RnaSeqConfig } from "../../lib/contracts/generated/rnaseq/RnaSeqConfig.js";
import type { LogLine } from "../../lib/contracts/generated/task/LogLine.js";

/**
 * Pure model helpers for the RNA-seq page. Ported from the legacy
 * `features/rnaseq/model/validation.ts` and `lib/rnaseq/defaults.ts`
 * (config cleaning, comparison naming) plus the display-only catalogs
 * the legacy pages kept inline. No side effects — everything here is
 * unit-testable without Tauri.
 */

/** R packages the RNA-seq engine requires (legacy RNA_SEQ_REQUIRED_PACKAGES). */
export const RNA_SEQ_REQUIRED_PACKAGES: string[] = [
  "jsonlite",
  "DESeq2",
  "edgeR",
  "SummarizedExperiment",
  "matrixStats",
  "ComplexHeatmap",
  "circlize",
  "RColorBrewer",
  "viridisLite",
  "ggplot2",
  "ggrepel",
  "ragg",
];

/** Continuous palettes (heatmap Z-scores / correlation). */
export const HEAT_PALETTES: string[] = [
  "RdBu",
  "RdYlBu",
  "YlOrRd",
  "PiYG",
  "PRGn",
  "BrBG",
  "PuOr",
  "RdGy",
  "Spectral",
  "viridis",
  "magma",
  "inferno",
  "plasma",
  "cividis",
  "rocket",
  "mako",
  "turbo",
];

/** Discrete palettes (group / gene-cluster annotation). */
export const DISCRETE_PALETTES: string[] = [
  "Set2",
  "Dark2",
  "Set1",
  "Set3",
  "Paired",
  "Pastel1",
  "npg",
];

/** Sample-chip colors per group index (legacy GROUP_COLORS). */
export const GROUP_COLORS: string[] = [
  "#0a84ff",
  "#af52de",
  "#ff375f",
  "#ff9f0a",
  "#30d158",
  "#64d2ff",
  "#bf5af2",
  "#ffd60a",
];

/** Export formats offered for the RNA-seq figures (PNG / PDF / SVG / TIFF). */
export const EXPORT_FORMATS: string[] = ["png", "pdf", "svg", "tiff"];

/** Journal-ready Volcano color presets (kept in TS so Svelte files pass check-ui-tokens). */
export const VOLCANO_COLOR_PRESETS: Array<{
  id: string;
  label: string;
  up: string;
  down: string;
  ns: string;
}> = [
  { id: "npg", label: "NPG", up: "#E64B35", down: "#3C5488", ns: "#BFBFBF" },
  { id: "classic", label: "Classic", up: "#D62728", down: "#1F77B4", ns: "#B3B3B3" },
  { id: "nature", label: "Nature", up: "#E15759", down: "#4E79A7", ns: "#CCCCCC" },
  { id: "purple_green", label: "Violet/Teal", up: "#7B3294", down: "#008837", ns: "#C7C7C7" },
];

export const VOLCANO_DEFAULT_COLORS = {
  up: "#E64B35",
  down: "#3C5488",
  ns: "#BFBFBF",
} as const;

/** Shared boolean switches on `plots.additional` applicable to all replication regimes. */
export const RECOMMENDED_ADDITIONAL_KEYS = [
  "library_size",
  "expression_distribution",
  "sample_distance",
  "deg_summary",
] as const;

export const ADVANCED_ADDITIONAL_KEYS = [
  "mds",
  "pca_scree",
  "ma",
  "deg_dotplot",
  "deg_matrix",
  "upset",
  "gene_expression",
] as const;

export const ADDITIONAL_BOOLEAN_KEYS = [
  ...RECOMMENDED_ADDITIONAL_KEYS,
  ...ADVANCED_ADDITIONAL_KEYS,
] as const;

export type AdditionalBooleanKey = (typeof ADDITIONAL_BOOLEAN_KEYS)[number];

/** i18n keys for the shared additional-plot checkboxes (same order as the keys). */
export const ADDITIONAL_BOOLEAN_LABEL_KEYS: Record<AdditionalBooleanKey, string> = {
  library_size: "rnaseq.addLibSize",
  expression_distribution: "rnaseq.addExprDist",
  sample_distance: "rnaseq.addSampleDistance",
  mds: "rnaseq.addMds",
  pca_scree: "rnaseq.addPcaScree",
  ma: "rnaseq.addMa",
  deg_summary: "rnaseq.addDegSummary",
  deg_dotplot: "rnaseq.addDegDotplot",
  deg_matrix: "rnaseq.addDegMatrix",
  upset: "rnaseq.addUpset",
  gene_expression: "rnaseq.addGeneExpression",
};

/** Replicate-only statistical diagnostic switches on `plots.additional`. */
export const REPLICATE_ONLY_PLOT_KEYS = [
  "dispersion",
  "pvalue_histogram",
  "inferential_annotations",
] as const;

export type ReplicateOnlyPlotKey = (typeof REPLICATE_ONLY_PLOT_KEYS)[number];

export const REPLICATE_ONLY_PLOT_LABEL_KEYS: Record<ReplicateOnlyPlotKey, string> = {
  dispersion: "rnaseq.addDispersion",
  pvalue_histogram: "rnaseq.addPvalueHist",
  inferential_annotations: "rnaseq.addInferentialAnnot",
};

/** Matrix-format presets (legacy FMT_CARDS). */
export const MATRIX_FORMATS: Array<{
  id: MatrixFormat;
  labelKey: string;
  subKey: string;
}> = [
  {
    id: "counts_matrix",
    labelKey: "rnaseq.fmtMatrix",
    subKey: "rnaseq.fmtMatrixSub",
  },
  {
    id: "featurecounts",
    labelKey: "rnaseq.fmtFeaturecounts",
    subKey: "rnaseq.fmtFeaturecountsSub",
  },
  { id: "htseq", labelKey: "rnaseq.fmtHtseq", subKey: "rnaseq.fmtHtseqSub" },
];

/** Currently runnable comparisons: distinct non-empty configured groups. */
export function validComparisonsOf(config: RnaSeqConfig): Comparison[] {
  return (config.comparisons || []).filter(
    (c) =>
      !!c.case &&
      !!c.control &&
      c.case !== c.control &&
      !!config.groups[c.case]?.length &&
      !!config.groups[c.control]?.length,
  );
}

/** Comparison name → file-safe name (the engine uses it as file stem). */
export function sanitizeComparisonName(name: string): string {
  return name.trim().replace(/\s+/g, "_");
}

/** Auto comparison name from case/control (`case_vs_control`). */
export function autoComparisonName(c: Pick<Comparison, "case" | "control">): string {
  return sanitizeComparisonName(`${c.case}_vs_${c.control}`);
}

/** Windows/POSIX base name of a path. */
export function baseName(path: string): string {
  const norm = path.replace(/[\\/]+$/, "");
  const idx = Math.max(norm.lastIndexOf("\\"), norm.lastIndexOf("/"));
  return idx >= 0 ? norm.slice(idx + 1) : norm;
}

/** Windows/POSIX parent directory of a path ("" when there is none). */
export function parentDir(path: string): string {
  const norm = path.replace(/[\\/]+$/, "");
  const idx = Math.max(norm.lastIndexOf("\\"), norm.lastIndexOf("/"));
  return idx >= 0 ? norm.slice(0, idx) : "";
}

/** Windows/POSIX path join for output-dir + segment composition. */
export function joinPath(base: string, ...parts: string[]): string {
  let out = base;
  for (const part of parts) {
    if (!part) continue;
    if (!out) {
      out = part;
      continue;
    }
    const last = out.charAt(out.length - 1);
    if (last === "/" || last === "\\") out += part;
    else out += (out.includes("\\") ? "\\" : "/") + part;
  }
  return out;
}

/** Clean a gene-name list: trims, strips wrapping quotes, de-duplicates. */
export function cleanGeneList(input: unknown): string[] {
  if (!Array.isArray(input)) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const v of input) {
    if (typeof v !== "string") continue;
    const g = v
      .trim()
      .replace(/^["']*/, "")
      .replace(/["']*$/, "")
      .trim();
    if (!g || seen.has(g)) continue;
    seen.add(g);
    out.push(g);
  }
  return out;
}

/** Parse a textarea value into a gene list (newlines and commas). */
export function parseGeneList(text: string): string[] {
  return cleanGeneList(text.split(/[\n,]/));
}

/** Clean a name → gene-list map; empty names/lists are dropped. */
export function cleanGeneClusters(input: unknown): Record<string, string[]> {
  if (!input || typeof input !== "object" || Array.isArray(input)) return {};
  const out: Record<string, string[]> = {};
  for (const [name, genes] of Object.entries(input as Record<string, unknown>)) {
    const key = name.trim();
    const list = cleanGeneList(genes);
    if (key && list.length) out[key] = list;
  }
  return out;
}

/** Rename a record key while preserving insertion order ("" keeps nothing). */
export function renameMapKey<V>(
  record: Record<string, V>,
  oldName: string,
  nextName: string,
): Record<string, V> {
  const next: Record<string, V> = {};
  for (const [key, value] of Object.entries(record)) {
    next[key === oldName ? nextName : key] = value;
  }
  return next;
}

/** Human-readable fold-change multiplier from |log2FC| (e.g. 1.0 -> "2×", 0.58 -> "1.5×"). */
export function formatFoldChange(log2fc: number): string {
  if (!Number.isFinite(log2fc) || log2fc < 0) return "1×";
  const fc = Math.pow(2, log2fc);
  if (fc >= 10) return `${Math.round(fc)}×`;
  const rounded = Math.round(fc * 10) / 10;
  return `${Number.isInteger(rounded) ? rounded.toFixed(0) : rounded.toFixed(1)}×`;
}

/** Human-readable size for the result gallery meta line. */
export function formatFileSize(size: number): string {
  if (!Number.isFinite(size) || size <= 0) return "0 KB";
  const kb = size / 1024;
  const fmt = (value: number): string => (Number.isInteger(value) ? String(value) : value.toFixed(1));
  if (kb < 1024) return `${fmt(kb)} KB`;
  return `${fmt(kb / 1024)} MB`;
}

/** Human-readable read count (e.g. 24.3M / 850K / 420). */
export function formatReadCount(count: number): string {
  if (!Number.isFinite(count) || count <= 0) return "0";
  if (count >= 1e9) return `${(count / 1e9).toFixed(2)}B`;
  if (count >= 1e6) return `${(count / 1e6).toFixed(1)}M`;
  if (count >= 1e3) return `${(count / 1e3).toFixed(1)}K`;
  return String(Math.round(count));
}

/** Visual swatch stops for continuous & discrete palettes (kept in TS for UI token lint). */
export const PALETTE_SWATCHES: Record<string, string[]> = {
  RdBu: ["#2166ac", "#92c5de", "#f7f7f7", "#f4a582", "#b2182b"],
  RdYlBu: ["#313695", "#74add1", "#ffffbf", "#f46d43", "#a50026"],
  PiYG: ["#276419", "#7fbc41", "#f7f7f7", "#de77ae", "#8e0152"],
  PRGn: ["#1b7837", "#7fbf7b", "#f7f7f7", "#af8dc3", "#762a83"],
  BrBG: ["#01665e", "#5ab4ac", "#f5f5f5", "#d8b365", "#8c510a"],
  PuOr: ["#2d004b", "#8073ac", "#f7f7f7", "#fdb863", "#b35806"],
  RdGy: ["#4d4d4d", "#bababa", "#ffffff", "#f4a582", "#b2182b"],
  Spectral: ["#3288bd", "#99d594", "#ffffbf", "#fc8d59", "#d53e4f"],
  viridis: ["#440154", "#3b528b", "#21918c", "#5ec962", "#fde725"],
  magma: ["#000004", "#51127c", "#b73779", "#fc8961", "#fcfdbf"],
  inferno: ["#000004", "#57106e", "#bc3754", "#f98e09", "#fcffa4"],
  plasma: ["#0d0887", "#7e03a8", "#cc4778", "#f89540", "#f0f921"],
  cividis: ["#00204c", "#414d6b", "#7c7b78", "#bcaf6f", "#ffea46"],
  rocket: ["#03051a", "#611f53", "#cb1b4f", "#f58860", "#faebdd"],
  mako: ["#0b0405", "#35264c", "#3487a6", "#60ceac", "#def5e5"],
  turbo: ["#30123b", "#4686fb", "#1ae4b6", "#faba39", "#7a0403"],
  YlOrRd: ["#ffffcc", "#fed976", "#fd8d3c", "#e31a1c", "#800026"],
  Set2: ["#66c2a5", "#fc8d62", "#8da0cb", "#e78ac3", "#a6d854"],
  Dark2: ["#1b9e77", "#d95f02", "#7570b3", "#e7298a", "#66a61e"],
  Set1: ["#e41a1c", "#377eb8", "#4daf4a", "#984ea3", "#ff7f00"],
  Set3: ["#8dd3c7", "#ffffb3", "#bebada", "#fb8072", "#80b1d3"],
  Paired: ["#a6cee3", "#1f78b4", "#b2df8a", "#33a02c", "#fb9a99"],
  Pastel1: ["#fbb4ae", "#b3cde3", "#ccebc5", "#decbe4", "#fed9a6"],
  npg: ["#e64b35", "#4dbbd5", "#00a087", "#3c5488", "#f39b7f"],
};

/** Neutral SVG chart tokens (kept in TS so Svelte files pass check-ui-tokens). */
export const INTERACTIVE_CHART_COLORS = {
  axis: "#64748b",
  grid: "#e2e8f0",
  paper: "#ffffff",
  ink: "#0f172a",
  muted: "#94a3b8",
} as const;

function parseHexRgb(hex: string): [number, number, number] {
  const clean = hex.replace("#", "");
  const n = parseInt(clean, 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** Linearly interpolates a continuous color from `PALETTE_SWATCHES` for `t` in `[0, 1]`. */
export function interpolatePaletteColor(
  paletteName: string,
  tRaw: number,
  reverse = false,
): string {
  const base = PALETTE_SWATCHES[paletteName] ?? PALETTE_SWATCHES.RdBu;
  const stops = reverse ? [...base].reverse() : base;
  const t = Math.max(0, Math.min(1, Number.isFinite(tRaw) ? tRaw : 0.5));
  if (stops.length === 1) return stops[0];
  const scaled = t * (stops.length - 1);
  const idx = Math.min(stops.length - 2, Math.floor(scaled));
  const frac = scaled - idx;
  const [r1, g1, b1] = parseHexRgb(stops[idx]);
  const [r2, g2, b2] = parseHexRgb(stops[idx + 1]);
  const r = Math.round(r1 + (r2 - r1) * frac);
  const g = Math.round(g1 + (g2 - g1) * frac);
  const b = Math.round(b1 + (b2 - b1) * frac);
  return `rgb(${r}, ${g}, ${b})`;
}

/** Opt-in example markers & gene clusters (never injected silently into real projects). */
export const DEMO_MARKER_GENES: string[] = [
  "RPE65", "MITF", "BEST1", "NANOG", "SOX2", "POU5F1", "PAX6", "PMEL", "RAX",
  "TYR", "OTX2", "TYRP1", "MERTK", "LHX2", "VSX2", "DCT", "RLBP1",
];

export const DEMO_GENE_CLUSTERS: Record<string, string[]> = {
  Transcription: ["MITF", "OTX2", "PAX6", "RAX"],
  Melanogenesis: ["TYR", "TYRP1", "PMEL", "MLANA"],
  Visual_Cycle: ["RPE65", "RDH5", "RLBP1"],
  Phagocytosis: ["MERTK", "ITGAV"],
  Ion_Transport: ["BEST1", "ATP1A1"],
  Tight_Junctions: ["TJP1", "AQP1"],
  Cytoskeleton: ["EZR"],
  Secreted: ["SERPINF1", "VEGFA"],
};

/** Species supported for iDEP-style automatic gene ID conversion (AnnotationDbi org.*.eg.db). */
export const IDEP_SPECIES: Array<{ id: string; label: string; orgPkg: string | null }> = [
  { id: "none", label: "None (keep original IDs)", orgPkg: null },
  { id: "human", label: "Human (Homo sapiens)", orgPkg: "org.Hs.eg.db" },
  { id: "mouse", label: "Mouse (Mus musculus)", orgPkg: "org.Mm.eg.db" },
  { id: "rat", label: "Rat (Rattus norvegicus)", orgPkg: "org.Rn.eg.db" },
  { id: "zebrafish", label: "Zebrafish (Danio rerio)", orgPkg: "org.Dr.eg.db" },
  { id: "fly", label: "Fruit fly (Drosophila melanogaster)", orgPkg: "org.Dm.eg.db" },
  { id: "worm", label: "C. elegans", orgPkg: "org.Ce.eg.db" },
  { id: "yeast", label: "Yeast (S. cerevisiae)", orgPkg: "org.Sc.sgd.db" },
  { id: "chicken", label: "Chicken (Gallus gallus)", orgPkg: "org.Gg.eg.db" },
  { id: "plant", label: "Arabidopsis thaliana", orgPkg: "org.At.tair.db" },
];

/** Required R packages for the current config (dynamically includes shrink / limma / orgDb packages). */
export function requiredPackagesForConfig(cfg: RnaSeqConfig): string[] {
  const pkgs = [...RNA_SEQ_REQUIRED_PACKAGES];
  if (cfg.de.method === "deseq2" && (cfg.de.shrink === "apeglm" || cfg.de.shrink === "ashr")) {
    if (!pkgs.includes(cfg.de.shrink)) pkgs.push(cfg.de.shrink);
  }
  if (cfg.de.method === "limma_voom" && !pkgs.includes("limma")) {
    pkgs.push("limma");
  }
  if (cfg.input.convert_gene_ids && cfg.input.species && cfg.input.species !== "none") {
    const sp = IDEP_SPECIES.find((s) => s.id === cfg.input.species);
    if (sp?.orgPkg && !pkgs.includes(sp.orgPkg)) pkgs.push(sp.orgPkg);
    if (!pkgs.includes("AnnotationDbi")) pkgs.push("AnnotationDbi");
  }
  return pkgs;
}

export interface EffectiveComparisonInfo {
  path: "replicate" | "noreplicate" | "invalid";
  nCase: number;
  nControl: number;
  exploratory: boolean;
  engineLabel: string;
}

export function comparisonHasMultipleBatchLevels(cmp: Comparison, cfg: RnaSeqConfig): boolean {
  const comparisonSamples = new Set([
    ...(cfg.groups[cmp.case] ?? []),
    ...(cfg.groups[cmp.control] ?? []),
  ]);
  let batchLevels = 0;
  for (const samples of Object.values(cfg.batch)) {
    if (samples.some((sample) => comparisonSamples.has(sample))) {
      batchLevels += 1;
      if (batchLevels > 1) return true;
    }
  }
  return false;
}

/** Exact per-comparison statistical engine that rnaseq_engine.R will execute. */
export function effectiveComparisonEngine(
  cmp: Comparison,
  cfg: RnaSeqConfig,
): EffectiveComparisonInfo {
  const nCase = cmp.case ? (cfg.groups[cmp.case]?.length ?? 0) : 0;
  const nControl = cmp.control ? (cfg.groups[cmp.control]?.length ?? 0) : 0;
  if (!cmp.case || !cmp.control || cmp.case === cmp.control || nCase === 0 || nControl === 0) {
    return { path: "invalid", nCase, nControl, exploratory: false, engineLabel: "—" };
  }
  const mode = cmp.mode ?? "auto";
  if (mode === "replicate" && (nCase < 2 || nControl < 2)) {
    return { path: "invalid", nCase, nControl, exploratory: false, engineLabel: "—" };
  }
  const resolved: "replicate" | "noreplicate" =
    mode === "replicate"
      ? "replicate"
      : mode === "noreplicate"
        ? "noreplicate"
        : nCase >= 2 && nControl >= 2
          ? "replicate"
          : "noreplicate";

  if (resolved === "noreplicate") {
    return {
      path: "noreplicate",
      nCase,
      nControl,
      exploratory: true,
      engineLabel: `edgeR exactTest (BCV=${cfg.de.bcv})`,
    };
  }
  const method =
    cfg.de.method === "edger"
      ? "edgeR QLF"
      : cfg.de.method === "limma_voom"
        ? "limma-voom"
        : "DESeq2 Wald";
  return {
    path: "replicate",
    nCase,
    nControl,
    exploratory: false,
    engineLabel: method,
  };
}

export type ReplicationRegime = "none" | "all_replicate" | "all_noreplicate" | "mixed";

export interface ReplicationRegimeInfo {
  regime: ReplicationRegime;
  replicateComparisons: number;
  noreplicateComparisons: number;
  replicateGroups: number;
  singleGroups: number;
  maxGroupN: number;
  canDrawEllipse: boolean;
  showReplicateControls: boolean;
  showNoReplicateControls: boolean;
}

/**
 * Classifies the active experimental design into one of three clear statistical
 * regimes (or `"none"` before >=2 groups exist) so the UI only shows controls
 * relevant to the active path:
 * - `"all_replicate"`: every comparison / group has replicates (n >= 2)
 * - `"all_noreplicate"`: every comparison / group is single-replicate (n = 1)
 * - `"mixed"`: both replicate and single-replicate comparisons / groups coexist
 */
export function replicationRegimeOf(cfg: RnaSeqConfig): ReplicationRegimeInfo {
  const nonEmptySizes = Object.values(cfg.groups)
    .map((list) => list?.length ?? 0)
    .filter((n) => n > 0);
  const replicateGroups = nonEmptySizes.filter((n) => n >= 2).length;
  const singleGroups = nonEmptySizes.filter((n) => n === 1).length;
  const maxGroupN = nonEmptySizes.length > 0 ? Math.max(...nonEmptySizes) : 0;

  const validComps = validComparisonsOf(cfg);
  let replicateComparisons = 0;
  let noreplicateComparisons = 0;
  for (const cmp of validComps) {
    const info = effectiveComparisonEngine(cmp, cfg);
    if (info.path === "replicate") replicateComparisons += 1;
    else if (info.path === "noreplicate") noreplicateComparisons += 1;
  }

  let regime: ReplicationRegime = "none";
  if (replicateComparisons > 0 || noreplicateComparisons > 0) {
    if (replicateComparisons > 0 && noreplicateComparisons === 0) regime = "all_replicate";
    else if (noreplicateComparisons > 0 && replicateComparisons === 0) regime = "all_noreplicate";
    else regime = "mixed";
  } else if (nonEmptySizes.length >= 2) {
    if (replicateGroups > 0 && singleGroups === 0) regime = "all_replicate";
    else if (singleGroups > 0 && replicateGroups === 0) regime = "all_noreplicate";
    else regime = "mixed";
  }

  return {
    regime,
    replicateComparisons,
    noreplicateComparisons,
    replicateGroups,
    singleGroups,
    maxGroupN,
    canDrawEllipse: maxGroupN >= 4,
    showReplicateControls: regime === "all_replicate" || regime === "mixed" || regime === "none",
    showNoReplicateControls: regime === "all_noreplicate" || regime === "mixed",
  };
}

export interface BatchConfoundingReport {
  hasBatch: boolean;
  confounded: boolean;
  noResidualDf: boolean;
  residualDf: number | null;
  groupNames: string[];
  batchNames: string[];
  counts: Record<string, Record<string, number>>;
}

/**
 * Checks rank deficiency and residual degrees of freedom for `~ batch + group`
 * across assigned samples using Gaussian elimination over the model matrix.
 */
export function detectBatchConfounding(cfg: RnaSeqConfig): BatchConfoundingReport {
  const groupNames = Object.keys(cfg.groups).filter((g) => (cfg.groups[g]?.length ?? 0) > 0);
  const batchNames = Object.keys(cfg.batch).filter((b) => (cfg.batch[b]?.length ?? 0) > 0);
  const counts: Record<string, Record<string, number>> = {};
  for (const g of groupNames) {
    counts[g] = {};
    for (const b of batchNames) counts[g][b] = 0;
  }
  if (groupNames.length < 2 || batchNames.length < 2 || !cfg.de.use_batch) {
    return {
      hasBatch: batchNames.length > 0,
      confounded: false,
      noResidualDf: false,
      residualDf: null,
      groupNames,
      batchNames,
      counts,
    };
  }

  const sampleBatch = new Map<string, string>();
  for (const b of batchNames) {
    for (const s of cfg.batch[b] ?? []) sampleBatch.set(s, b);
  }

  const rows: number[][] = [];
  const nCols = 1 + (groupNames.length - 1) + (batchNames.length - 1);
  for (let gi = 0; gi < groupNames.length; gi += 1) {
    const g = groupNames[gi];
    for (const s of cfg.groups[g] ?? []) {
      const b = sampleBatch.get(s);
      if (!b) continue;
      const bi = batchNames.indexOf(b);
      if (bi < 0) continue;
      counts[g][b] = (counts[g][b] ?? 0) + 1;
      const row = new Array<number>(nCols).fill(0);
      row[0] = 1;
      if (gi > 0) row[gi] = 1;
      if (bi > 0) row[groupNames.length - 1 + bi] = 1;
      rows.push(row);
    }
  }

  // Gaussian elimination to compute matrix rank
  const mat = rows.map((r) => [...r]);
  let rank = 0;
  for (let col = 0; col < nCols && rank < mat.length; col += 1) {
    let pivot = rank;
    for (let r = rank + 1; r < mat.length; r += 1) {
      if (Math.abs(mat[r][col]) > Math.abs(mat[pivot][col])) pivot = r;
    }
    if (Math.abs(mat[pivot][col]) < 1e-9) continue;
    [mat[rank], mat[pivot]] = [mat[pivot], mat[rank]];
    const pv = mat[rank][col];
    for (let c = col; c < nCols; c += 1) mat[rank][c] /= pv;
    for (let r = 0; r < mat.length; r += 1) {
      if (r === rank) continue;
      const factor = mat[r][col];
      if (Math.abs(factor) < 1e-12) continue;
      for (let c = col; c < nCols; c += 1) mat[r][c] -= factor * mat[rank][c];
    }
    rank += 1;
  }

  const residualDf = rows.length - rank;
  return {
    hasBatch: true,
    confounded: rank < nCols,
    noResidualDf: rank === nCols && residualDf < 1,
    residualDf,
    groupNames,
    batchNames,
    counts,
  };
}

/**
 * Heuristically infer biological groups from sample names:
 * e.g. `Ctrl_1, Ctrl_2, Treat_1, Treat_2` → `{ Ctrl: [...], Treat: [...] }`,
 * or `WT1, WT2, KO1, KO2` → `{ WT: [...], KO: [...] }`.
 */
export function inferGroupsFromSamples(samples: string[]): Record<string, string[]> {
  const out: Record<string, string[]> = {};
  for (const raw of samples) {
    const s = raw.trim();
    if (!s) continue;
    // Strip trailing replicate indicator: `_rep1`, `_r2`, `-1`, `_01`, or trailing digits
    let prefix = s
      .replace(/[._-\s]*(?:rep|r|sample|s)?\d+$/i, "")
      .replace(/[._-\s]+$/, "")
      .trim();
    if (!prefix) prefix = s;
    if (!out[prefix]) out[prefix] = [];
    out[prefix].push(raw);
  }
  return out;
}

export interface ParsedSampleSheet {
  groups: Record<string, string[]>;
  batch: Record<string, string[]>;
  sampleLabels: Record<string, string>;
  matchedCount: number;
  unmatchedSamples: string[];
  conflicts: string[];
  parseError: string | null;
}

function parseDelimitedRecords(text: string, delimiter: string): string[][] {
  const records: string[][] = [];
  let record: string[] = [];
  let field = "";
  let quoted = false;
  for (let index = 0; index < text.length; index += 1) {
    const char = text[index];
    if (quoted) {
      if (char === '"' && text[index + 1] === '"') {
        field += '"';
        index += 1;
      } else if (char === '"') {
        quoted = false;
      } else {
        field += char;
      }
    } else if (char === '"' && field.length === 0) {
      quoted = true;
    } else if (char === delimiter) {
      record.push(field);
      field = "";
    } else if (char === "\n" || char === "\r") {
      if (char === "\r" && text[index + 1] === "\n") index += 1;
      record.push(field);
      if (record.some((value) => value.length > 0)) records.push(record);
      record = [];
      field = "";
    } else {
      field += char;
    }
  }
  if (quoted) throw new Error("Quoted field was not closed");
  record.push(field);
  if (record.some((value) => value.length > 0)) records.push(record);
  return records;
}

/** Parse a `sample,group[,batch,label]` CSV/TSV into RNA-seq metadata maps. */
export function parseSampleSheetCsv(text: string, validSamples: string[]): ParsedSampleSheet {
  const normalized = text.replace(/^\uFEFF/, "");
  const empty: ParsedSampleSheet = {
    groups: {},
    batch: {},
    sampleLabels: {},
    matchedCount: 0,
    unmatchedSamples: [],
    conflicts: [],
    parseError: null,
  };
  const firstLine = normalized.split(/\r?\n/, 1)[0] ?? "";
  let headerQuoted = false;
  let commaCount = 0;
  let tabCount = 0;
  for (let index = 0; index < firstLine.length; index += 1) {
    if (firstLine[index] === '"' && firstLine[index + 1] === '"' && headerQuoted) index += 1;
    else if (firstLine[index] === '"') headerQuoted = !headerQuoted;
    else if (!headerQuoted && firstLine[index] === ",") commaCount += 1;
    else if (!headerQuoted && firstLine[index] === "\t") tabCount += 1;
  }
  const sep = tabCount > commaCount ? "\t" : ",";
  let records: string[][];
  try {
    records = parseDelimitedRecords(normalized, sep);
  } catch {
    return { ...empty, parseError: "Quoted field was not closed" };
  }
  if (records.length < 2) return empty;
  const headers = records[0].map((h) => h.trim().toLowerCase());
  const iSample = headers.findIndex((h) => /^(sample|sample_id|sample_name|id|样本|样本名)$/.test(h));
  const iGroup = headers.findIndex((h) => /^(group|condition|treatment|分组|组别)$/.test(h));
  const iBatch = headers.findIndex((h) => /^(batch|replicate_batch|批次)$/.test(h));
  const iLabel = headers.findIndex((h) => /^(label|display_name|alias|显示名|别名)$/.test(h));
  const colSample = iSample >= 0 ? iSample : 0;
  const colGroup = iGroup >= 0 ? iGroup : 1;

  const validSet = new Set(validSamples);
  const groups: Record<string, string[]> = {};
  const batch: Record<string, string[]> = {};
  const sampleLabels: Record<string, string> = {};
  const unmatchedSamples: string[] = [];
  const conflicts: string[] = [];
  const groupBySample = new Map<string, string>();
  const batchBySample = new Map<string, string>();
  let matchedCount = 0;

  for (const record of records.slice(1)) {
    const cols = record.map((cell) => cell.trim());
    const s = cols[colSample] ?? "";
    const g = cols[colGroup] ?? "";
    if (!s) continue;
    if (validSamples.length > 0 && !validSet.has(s)) {
      unmatchedSamples.push(s);
      continue;
    }
    matchedCount += 1;
    if (g) {
      const previous = groupBySample.get(s);
      if (previous && previous !== g) conflicts.push(`${s}: ${previous} / ${g}`);
      groupBySample.set(s, g);
      if (!groups[g]) groups[g] = [];
      if (!groups[g].includes(s)) groups[g].push(s);
    }
    if (iBatch >= 0 && cols[iBatch]) {
      const b = cols[iBatch];
      const previous = batchBySample.get(s);
      if (previous && previous !== b) conflicts.push(`${s}: ${previous} / ${b}`);
      batchBySample.set(s, b);
      if (!batch[b]) batch[b] = [];
      if (!batch[b].includes(s)) batch[b].push(s);
    }
    if (iLabel >= 0 && cols[iLabel]) {
      sampleLabels[s] = cols[iLabel];
    }
  }

  return { groups, batch, sampleLabels, matchedCount, unmatchedSamples, conflicts, parseError: null };
}

export interface BatchRenameRule {
  mode: "replace" | "by_group" | "affix";
  find?: string;
  replace?: string;
  useRegex?: boolean;
  separator?: string;
  prefix?: string;
  suffix?: string;
}

export interface BatchRenamePreviewItem {
  sample: string;
  before: string;
  after: string;
  changed: boolean;
}

/**
 * Computes a live preview of batch display-label renames without mutating state.
 * - `replace`: find/replace (literal or regex) on the current label (or raw name)
 * - `by_group`: single-sample groups become `<group>`, multi-sample groups `<group><sep>1..n`
 * - `affix`: adds prefix and/or suffix around the current label
 */
export function previewBatchRename(
  samples: readonly string[],
  currentLabels: Record<string, string>,
  groups: Record<string, string[]>,
  rule: BatchRenameRule,
): BatchRenamePreviewItem[] {
  const sampleGroup = new Map<string, { group: string; index: number; size: number }>();
  for (const [group, list] of Object.entries(groups)) {
    const members = list ?? [];
    for (let i = 0; i < members.length; i += 1) {
      sampleGroup.set(members[i], { group, index: i + 1, size: members.length });
    }
  }

  let regex: RegExp | null = null;
  if (rule.mode === "replace" && rule.find) {
    if (rule.useRegex) {
      try {
        regex = new RegExp(rule.find, "g");
      } catch {
        regex = null;
      }
    }
  }

  return samples.map((sample) => {
    const before = currentLabels[sample]?.trim() || sample;
    let after = before;
    if (rule.mode === "replace") {
      const find = rule.find ?? "";
      const rep = rule.replace ?? "";
      if (find) {
        if (rule.useRegex) {
          after = regex ? before.replace(regex, rep).trim() : before;
        } else {
          after = before.split(find).join(rep).trim();
        }
      }
    } else if (rule.mode === "by_group") {
      const info = sampleGroup.get(sample);
      if (info) {
        const sep = rule.separator ?? "-";
        after = info.size === 1 ? info.group : `${info.group}${sep}${info.index}`;
      }
    } else if (rule.mode === "affix") {
      const pre = rule.prefix ?? "";
      const suf = rule.suffix ?? "";
      if (pre || suf) after = `${pre}${before}${suf}`.trim();
    }
    if (!after) after = sample;
    return { sample, before, after, changed: after !== before };
  });
}

/** Parses clipboard text copied from an Excel/Sheets column into trimmed cell values. */
export function parsePastedColumn(text: string): string[] {
  const normalized = text.replace(/\r\n/g, "\n").replace(/\r/g, "\n");
  const lines = normalized.split("\n");
  // Drop a single trailing blank line added by Excel/Sheets copy
  if (lines.length > 1 && lines[lines.length - 1] === "") lines.pop();
  return lines.map((line) => line.split("\t")[0]?.trim() ?? "");
}

/** Export current sample metadata (`colData`) as UTF-8 CSV. */
export function buildSampleSheetCsv(cfg: RnaSeqConfig, samples: string[]): string {
  const sampleGroup = new Map<string, string>();
  for (const [g, list] of Object.entries(cfg.groups)) {
    for (const s of list) sampleGroup.set(s, g);
  }
  const sampleBatch = new Map<string, string>();
  for (const [b, list] of Object.entries(cfg.batch)) {
    for (const s of list) sampleBatch.set(s, b);
  }
  const esc = (v: string) => (/[",\r\n]/.test(v) ? `"${v.replace(/"/g, '""')}"` : v);
  const lines = ["sample,group,batch,label"];
  for (const s of samples) {
    lines.push(
      [s, sampleGroup.get(s) ?? "", sampleBatch.get(s) ?? "", cfg.sample_labels[s] ?? ""]
        .map(esc)
        .join(","),
    );
  }
  return `${lines.join("\n")}\n`;
}

export type GalleryCategory = "all" | "qc" | "dimred" | "de" | "heatmap" | "expression";

export interface CollapsedFigureItem {
  key: string;
  stem: string;
  subdir: string;
  category: Exclude<GalleryCategory, "all">;
  primary: ResultFileItem;
  variants: ResultFileItem[];
}

export function categorizeResultFile(file: ResultFileItem): Exclude<GalleryCategory, "all"> {
  const sub = file.subdir.toLowerCase();
  const name = file.name.toLowerCase();
  if (sub === "qc" || name.startsWith("qc_") || name.includes("sample_correlation")) return "qc";
  if (sub === "pca" || name.startsWith("pca_") || name.startsWith("mds")) return "dimred";
  if (sub === "heatmap" || name.startsWith("heatmap_")) return "heatmap";
  if (sub === "expression" || sub === "overlap" || name.includes("upset") || name.includes("gene_expression")) {
    return "expression";
  }
  return "de";
}

/** Collapse same-stem files (`volcano_A.png` + `volcano_A.pdf`) into one gallery card. */
export function groupResultFigures(files: ResultFileItem[]): CollapsedFigureItem[] {
  const map = new Map<string, ResultFileItem[]>();
  for (const file of files) {
    const stem = file.name.replace(/\.[^.]+$/, "");
    const key = `${file.subdir}/${stem}`;
    const list = map.get(key) ?? [];
    list.push(file);
    map.set(key, list);
  }
  const out: CollapsedFigureItem[] = [];
  for (const [key, variants] of map.entries()) {
    const primary =
      variants.find((f) => f.name.toLowerCase().endsWith(".png")) ??
      variants.find((f) => f.name.toLowerCase().endsWith(".svg")) ??
      variants[0];
    const stem = primary.name.replace(/\.[^.]+$/, "");
    out.push({
      key,
      stem,
      subdir: primary.subdir,
      category: categorizeResultFile(primary),
      primary,
      variants,
    });
  }
  return out;
}

export type PipelineStage = "idle" | "data" | "de" | "heatmap" | "plots" | "done";

/** Parse recent engine log lines into a human-friendly 4-stage pipeline indicator. */
export function parseRunProgressStage(logs: readonly LogLine[], running: boolean): PipelineStage {
  if (!running && logs.length === 0) return "idle";
  for (let i = logs.length - 1; i >= 0; i -= 1) {
    const m = logs[i].message;
    if (/Done\. Results in/i.test(m)) return "done";
    if (/==\s*(PCA|volcano)|Additional plots|QC_library_size|MA_/i.test(m)) return "plots";
    if (/Overall heatmap|selected heatmap|heatmap_/i.test(m)) return "heatmap";
    if (/->\s*(replicate|noreplicate)\s*path|tested\s+\d+\s+genes/i.test(m)) return "de";
    if (/Read\s+\d+\s+rows|Final matrix|Groups:/i.test(m)) return "data";
  }
  return running ? "data" : "idle";
}

/** Generate a publication-ready Methods section Markdown summary for reproducibility. */
export function buildMethodsMarkdown(
  cfg: RnaSeqConfig,
  summary: DeSummaryRow[],
  sessionInfo?: string | null,
): string {
  const groupSummary = Object.entries(cfg.groups)
    .map(([g, ss]) => `${g} (n=${ss.length})`)
    .join(", ");
  const hasBatch = Object.keys(cfg.batch).length > 0 && cfg.de.use_batch;
  const hasNoRep = summary.some((r) => r.path === "noreplicate");
  const filterDesc =
    cfg.de.filter.method === "filterByExpr"
      ? `edgeR::filterByExpr (min.count=${cfg.de.filter.min_count}, min.total.count=${cfg.de.filter.min_total_count})`
      : cfg.de.filter.method === "min_cpm"
        ? `CPM >= ${cfg.de.filter.min_cpm} in at least ${cfg.de.filter.min_samples} samples (iDEP standard)`
        : cfg.de.filter.method === "min_count"
          ? `raw count >= ${cfg.de.filter.min_count} in at least ${cfg.de.filter.min_samples} samples`
          : "no low-expression pre-filtering";
  const actualMethods = [...new Set(summary.map((row) => row.method).filter(Boolean))];
  const configuredMethod =
    cfg.de.method === "deseq2"
      ? `DESeq2 Wald test${cfg.de.shrink !== "none" ? ` with ${cfg.de.shrink} LFC shrinkage` : ""}`
      : cfg.de.method === "limma_voom"
        ? "limma-voom"
        : "edgeR quasi-likelihood F-test";
  const methodDesc = actualMethods.length > 0 ? actualMethods.join(", ") : configuredMethod;
  const idConvDesc =
    cfg.input.convert_gene_ids && cfg.input.species && cfg.input.species !== "none"
      ? ` Automatic gene ID conversion to \`${cfg.input.target_id_type}\` (${cfg.input.species}) via Bioconductor AnnotationDbi.`
      : "";

  const lines = [
    "## RNA-seq Differential Expression Analysis Methods",
    "",
    `- **Experimental design**: ${Object.keys(cfg.groups).length} groups (${groupSummary || "N/A"}).${hasBatch ? ` Batch covariate included in the design formula (\`~ batch + group\`) across ${Object.keys(cfg.batch).length} batches.` : ""}`,
    `- **Pre-processing**:${idConvDesc} Duplicate gene names handled by \`${cfg.input.duplicate_genes}\`; non-integer counts rounded via \`${cfg.input.rounding}\`; low-expression filtering applied via ${filterDesc}.`,
    `- **Statistical modeling**: The run summary records the methods actually used: ${methodDesc}. Each comparison reports its own adjusted P values and thresholds.`,
  ];
  if (hasNoRep) {
    lines.push(
      `- **Exploratory no-replicate note**: Comparisons with a group routed through the fixed-BCV path used edgeR exactTest (BCV = ${cfg.de.bcv}). These results are exploratory rankings based on an assumed dispersion, not confirmatory inference. The assumed BCV does not replace biological replication.`,
    );
  }
  lines.push(
    `- **Visualization**: Expression values for heatmaps and PCA were transformed using \`${cfg.heatmap.transform}\` (${cfg.heatmap.scale === "row" ? `row Z-score capped at ±${cfg.heatmap.zlim}` : "unscaled"}).`,
  );
  if (summary.length > 0) {
    lines.push("", "### Differential Expression Summary", "", "| Comparison | Method | Thresholds | Genes Tested | Up | Down |", "| --- | --- | --- | ---: | ---: | ---: |");
    for (const r of summary) {
      lines.push(`| ${r.comparison} | ${r.method} | adjusted P < ${r.padjCutoff}; absolute log2FC ≥ ${r.log2fcCutoff} | ${r.genesTested} | ${r.up} | ${r.down} |`);
    }
  }
  if (sessionInfo && sessionInfo.trim()) {
    lines.push("", "### R Environment & Package Versions (`sessionInfo()`)", "", "```text", sessionInfo.trim(), "```");
  }
  return `${lines.join("\n")}\n`;
}

/** Generate a standalone reproducible R script that re-runs the exact Mynx RNA-seq analysis. */
export function buildReproducibleRScript(
  cfg: RnaSeqConfig,
  paramsJsonPath?: string | null,
  sessionInfo?: string | null,
  engineSource?: string | null,
): string {
  const safeJsonLines = JSON.stringify(cfg, null, 2)
    .split(/\r?\n/)
    .map((line) => `  ${JSON.stringify(line)}`);
  void paramsJsonPath;
  const lines = [
    "#!/usr/bin/env Rscript",
    "# =============================================================================",
    "# Mynx RNA-seq Reproducible Analysis Script",
    `# Generated: ${new Date().toISOString()}`,
    `# Engine: ${cfg.de.method} | Filter: ${cfg.de.filter.method} | Transform: ${cfg.heatmap.transform}`,
    "# =============================================================================",
    "",
    "suppressPackageStartupMessages({",
    "  library(jsonlite)",
    "  library(DESeq2)",
    "  library(edgeR)",
    ...(cfg.de.method === "limma_voom" ? ["  library(limma)"] : []),
    "  library(ComplexHeatmap)",
    "  library(ggplot2)",
    "  library(ggrepel)",
    "})",
    "",
    "# 1. Write the recorded analysis parameters without modifying the original run",
    'params_file <- "params_reproducible.json"',
    "params_json <- c(",
    ...safeJsonLines.map((line, index) => `${line}${index < safeJsonLines.length - 1 ? "," : ""}`),
    ")",
    "writeLines(params_json, params_file, useBytes = TRUE)",
    "",
    "# 2. Run the recorded Mynx engine into a separate replay folder",
    ...(engineSource
      ? [
          "engine_code <- c(",
          ...engineSource
            .split(/\r?\n/)
            .map((line, index, lines) => `  ${JSON.stringify(line)}${index < lines.length - 1 ? "," : ""}`),
          ")",
          'engine_file <- tempfile(fileext = ".R")',
          "writeLines(engine_code, engine_file, useBytes = TRUE)",
        ]
      : [
          'engine_file <- Sys.getenv("MYNX_RNASEQ_ENGINE")',
          'if (!nzchar(engine_file) || !file.exists(engine_file)) stop("This older run has no archived engine. Set MYNX_RNASEQ_ENGINE to the matching rnaseq_engine.R path")',
        ]),
    'cfg <- jsonlite::fromJSON(params_file, simplifyVector = FALSE)',
    'cfg$output_dir <- file.path(getwd(), "mynx_rnaseq_replay")',
    'cfg$run_name <- paste0(cfg$run_name, "_replay")',
    "jsonlite::write_json(cfg, params_file, auto_unbox = TRUE, pretty = TRUE, null = \"null\", dataframe = \"rows\", digits = NA)",
    'status <- system2("Rscript", c(shQuote(engine_file), shQuote(params_file)))',
    'if (!identical(status, 0L)) stop("Mynx RNA-seq replay failed with exit status ", status)',
    "",
    "# 3. Print sessionInfo() for full package-version provenance",
    "cfg <- jsonlite::fromJSON(params_file, simplifyVector = FALSE)",
    'message("Loaded config: ", length(cfg$groups), " groups, ", length(cfg$comparisons), " comparisons")',
    "",
    "sessionInfo()",
  ];
  if (sessionInfo && sessionInfo.trim()) {
    lines.push(
      "",
      "# -----------------------------------------------------------------------------",
      "# Captured sessionInfo() from original run:",
      ...sessionInfo
        .trim()
        .split(/\r?\n/)
        .map((l) => `# ${l}`),
    );
  }
  return `${lines.join("\n")}\n`;
}

export interface GroupOrderEntry {
  group: string;
  included: boolean;
}

/**
 * Resolve the ordered list of groups and inclusion flags from a heatmap/PCA
 * `samples` spec (`null` = all configured groups in default order).
 */
export function orderedGroupsForSpec(
  groupNames: string[],
  spec: string[] | null | undefined,
): GroupOrderEntry[] {
  if (!spec || spec.length === 0) {
    return groupNames.map((group) => ({ group, included: true }));
  }
  const groupSet = new Set(groupNames);
  const included: string[] = [];
  const seen = new Set<string>();
  for (const item of spec) {
    if (groupSet.has(item) && !seen.has(item)) {
      seen.add(item);
      included.push(item);
    }
  }
  // If spec contains only individual sample names (legacy manual JSON), show all groups as included
  if (included.length === 0) {
    return groupNames.map((group) => ({ group, included: true }));
  }
  const excluded = groupNames.filter((group) => !seen.has(group));
  return [
    ...included.map((group) => ({ group, included: true })),
    ...excluded.map((group) => ({ group, included: false })),
  ];
}

/**
 * Normalize an edited group order/inclusion list back to the contract `samples`
 * field: returns `null` when all groups are included in their default order, or
 * the exact ordered list of included group names otherwise.
 */
export function normalizeGroupSpec(
  items: GroupOrderEntry[],
  defaultGroups: string[],
): string[] | null {
  const selected = items.filter((item) => item.included).map((item) => item.group);
  if (selected.length === 0) return null;
  if (
    selected.length === defaultGroups.length &&
    selected.every((group, idx) => group === defaultGroups[idx])
  ) {
    return null;
  }
  return selected;
}

/**
 * Map a heatmap `samples` spec (group names and/or sample names) into ordered
 * column indices against the available sample columns in a loaded matrix.
 */
export function resolveHeatmapSampleOrder(
  availableSamples: string[],
  groups: Record<string, string[]>,
  spec: string[] | null | undefined,
): { indices: number[]; missingCount: number } {
  const indexBySample = new Map<string, number>();
  availableSamples.forEach((sample, idx) => indexBySample.set(sample, idx));

  if (!spec || spec.length === 0) {
    return {
      indices: availableSamples.map((_, idx) => idx),
      missingCount: 0,
    };
  }

  const expanded: string[] = [];
  const seen = new Set<string>();
  for (const entry of spec) {
    const members = Object.prototype.hasOwnProperty.call(groups, entry)
      ? groups[entry]
      : [entry];
    for (const sample of members) {
      if (!seen.has(sample)) {
        seen.add(sample);
        expanded.push(sample);
      }
    }
  }

  const indices: number[] = [];
  let missingCount = 0;
  for (const sample of expanded) {
    const idx = indexBySample.get(sample);
    if (idx !== undefined) {
      indices.push(idx);
    } else {
      missingCount += 1;
    }
  }

  if (indices.length === 0) {
    return {
      indices: availableSamples.map((_, idx) => idx),
      missingCount,
    };
  }
  return { indices, missingCount };
}
