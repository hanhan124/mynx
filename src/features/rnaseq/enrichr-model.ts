import type { EnrichrClusterInput } from "../../lib/contracts/generated/rnaseq/EnrichrClusterInput.js";
import type { EnrichrClusterResult } from "../../lib/contracts/generated/rnaseq/EnrichrClusterResult.js";
import type { EnrichrPlotMetric } from "../../lib/contracts/generated/rnaseq/EnrichrPlotMetric.js";
import type { EnrichrPortal } from "../../lib/contracts/generated/rnaseq/EnrichrPortal.js";
import type { EnrichrRunResult } from "../../lib/contracts/generated/rnaseq/EnrichrRunResult.js";
import type { EnrichrTermResult } from "../../lib/contracts/generated/rnaseq/EnrichrTermResult.js";

/**
 * Pure frontend Enrichr helpers: portal metadata, multi-cluster & weighted gene
 * parsing, cluster-comparison matrix construction, continuous color palettes,
 * and client SVG/PNG export utilities.
 */

export interface PortalMeta {
  id: EnrichrPortal;
  label: string;
  speciesKey: string;
  supportsBackground: boolean;
  defaultLibraries: string[];
}

export const ENRICHR_PORTALS: PortalMeta[] = [
  {
    id: "enrichr",
    label: "Enrichr (Human / Mouse)",
    speciesKey: "rnaseq.enrichrSpeciesHumanMouse",
    supportsBackground: true,
    defaultLibraries: [
      "GO_Biological_Process_2025",
      "KEGG_2021_Human",
      "Reactome_Pathways_2024",
    ],
  },
  {
    id: "fly_enrichr",
    label: "FlyEnrichr (Drosophila)",
    speciesKey: "rnaseq.enrichrSpeciesFly",
    supportsBackground: false,
    defaultLibraries: ["GO_Biological_Process_2018", "KEGG_2019"],
  },
  {
    id: "worm_enrichr",
    label: "WormEnrichr (C. elegans)",
    speciesKey: "rnaseq.enrichrSpeciesWorm",
    supportsBackground: false,
    defaultLibraries: ["GO_Biological_Process_2018", "KEGG_2019"],
  },
  {
    id: "yeast_enrichr",
    label: "YeastEnrichr (S. cerevisiae)",
    speciesKey: "rnaseq.enrichrSpeciesYeast",
    supportsBackground: false,
    defaultLibraries: ["GO_Biological_Process_2018", "KEGG_2019"],
  },
  {
    id: "fish_enrichr",
    label: "FishEnrichr (Zebrafish)",
    speciesKey: "rnaseq.enrichrSpeciesFish",
    supportsBackground: false,
    defaultLibraries: ["GO_Biological_Process_2018", "KEGG_2019"],
  },
];

export interface LibraryPreset {
  id: string;
  labelKey: string;
  libraries: string[];
}

export const ENRICHR_PRESETS: LibraryPreset[] = [
  {
    id: "core_go_kegg",
    labelKey: "rnaseq.enrichrPresetCore",
    libraries: [
      "GO_Biological_Process_2025",
      "GO_Molecular_Function_2025",
      "GO_Cellular_Component_2025",
      "KEGG_2021_Human",
      "Reactome_Pathways_2024",
    ],
  },
  {
    id: "mouse_core",
    labelKey: "rnaseq.enrichrPresetMouse",
    libraries: [
      "GO_Biological_Process_2025",
      "GO_Molecular_Function_2025",
      "GO_Cellular_Component_2025",
      "KEGG_2019_Mouse",
      "WikiPathways_2024_Mouse",
      "Reactome_Pathways_2024",
    ],
  },
  {
    id: "pathways_full",
    labelKey: "rnaseq.enrichrPresetPathways",
    libraries: [
      "KEGG_2021_Human",
      "Reactome_Pathways_2024",
      "WikiPathways_2024_Human",
      "BioPlanet_2019",
      "MSigDB_Hallmark_2020",
    ],
  },
  {
    id: "regulators_tf",
    labelKey: "rnaseq.enrichrPresetRegulators",
    libraries: [
      "ChEA_2022",
      "ENCODE_and_ChEA_Consensus_TFs_from_ChIP-X",
      "TRRUST_Transcription_Factors_2019",
      "miRTarBase_2017",
    ],
  },
  {
    id: "celltypes_disease",
    labelKey: "rnaseq.enrichrPresetCellDisease",
    libraries: [
      "Tabula_Sapiens",
      "PanglaoDB_Augmented_2021",
      "DisGeNET",
      "DSigDB",
    ],
  },
];

export const LOCAL_ENRICH_ORGANISMS: Array<{ id: string; label: string }> = [
  { id: "human", label: "Human (Homo sapiens)" },
  { id: "mouse", label: "Mouse (Mus musculus)" },
  { id: "rat", label: "Rat (Rattus norvegicus)" },
  { id: "zebrafish", label: "Zebrafish (Danio rerio)" },
  { id: "fly", label: "Fly (Drosophila)" },
  { id: "worm", label: "Worm (C. elegans)" },
  { id: "yeast", label: "Yeast (S. cerevisiae)" },
];

export const LOCAL_ENRICH_DATABASES = ["GO_BP", "GO_MF", "GO_CC", "KEGG", "Reactome"] as const;

export const ENRICHR_PALETTES = [
  "viridis",
  "plasma",
  "magma",
  "inferno",
  "cividis",
  "YlOrRd",
  "YlGnBu",
  "RdBu",
] as const;

export const ENRICHR_METRICS: Array<{ value: EnrichrPlotMetric; labelKey: string }> = [
  { value: "neg_log10_padj", labelKey: "rnaseq.enrichrMetricNegLog10Padj" },
  { value: "combined_score", labelKey: "rnaseq.enrichrMetricCombined" },
  { value: "gene_ratio", labelKey: "rnaseq.enrichrMetricGeneRatio" },
  { value: "odds_ratio", labelKey: "rnaseq.enrichrMetricOddsRatio" },
  { value: "neg_log10_pval", labelKey: "rnaseq.enrichrMetricNegLog10Pval" },
  { value: "overlap_count", labelKey: "rnaseq.enrichrMetricCount" },
];

export function portalMetaOf(portal: EnrichrPortal): PortalMeta {
  return ENRICHR_PORTALS.find((p) => p.id === portal) ?? ENRICHR_PORTALS[0];
}

/**
 * Parse pasted genes (newline / whitespace / semicolon separated; preserves
 * Enrichr fuzzy `GENE,0.85` lines when a comma is followed by a finite number).
 */
export function parseGeneEntries(raw: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const line of raw.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    // Check `GENE,weight` fuzzy single-entry line
    const weightedMatch = trimmed.match(/^([^\s,;\t]+)\s*[,\t]\s*([+-]?\d*(?:\.\d+)?)$/);
    if (weightedMatch && weightedMatch[2]) {
      const sym = weightedMatch[1].trim();
      const key = sym.toUpperCase();
      if (!seen.has(key)) {
        seen.add(key);
        out.push(`${sym},${weightedMatch[2]}`);
      }
      continue;
    }
    for (const token of trimmed.split(/[\s,;]+/)) {
      const clean = token.trim();
      if (!clean) continue;
      const key = clean.toUpperCase();
      if (!seen.has(key)) {
        seen.add(key);
        out.push(clean);
      }
    }
  }
  return out;
}

/**
 * Parse a two-column (`Cluster\tGene` or `Cluster,Gene`) or header-based table
 * into distinct `EnrichrClusterInput` buckets while preserving cluster order.
 */
export function parseMultiClusterTable(raw: string): EnrichrClusterInput[] {
  const clusters = new Map<string, string[]>();
  const lines = raw.split(/\r?\n/).map((l) => l.trim()).filter(Boolean);
  for (let i = 0; i < lines.length; i += 1) {
    const parts = lines[i].split(/\t+|,/).map((p) => p.trim()).filter(Boolean);
    if (parts.length < 2) continue;
    const [col1, col2, col3] = parts;
    if (
      i === 0 &&
      /^(cluster|group|set|簇|分组)$/i.test(col1) &&
      /^(gene|symbol|id|基因)$/i.test(col2)
    ) {
      continue;
    }
    const list = clusters.get(col1) ?? [];
    const entry = col3 && /^[+-]?\d*(?:\.\d+)?$/.test(col3) ? `${col2},${col3}` : col2;
    list.push(entry);
    clusters.set(col1, list);
  }
  let idx = 0;
  const out: EnrichrClusterInput[] = [];
  for (const [name, genes] of clusters.entries()) {
    idx += 1;
    const deduped = parseGeneEntries(genes.join("\n"));
    if (deduped.length === 0) continue;
    out.push({
      id: `paste_cluster_${Date.now()}_${idx}`,
      name,
      source: "custom",
      genes: deduped,
      description: `Batch cluster: ${name}`,
      userListId: null,
      shortId: null,
    });
  }
  return out;
}

export function extractTermMetric(
  term: EnrichrTermResult,
  metric: EnrichrPlotMetric,
  capOdds = 100,
  capCombined = 100,
): number {
  switch (metric) {
    case "combined_score":
      return term.combinedScoreInfinite ? capCombined : term.combinedScore;
    case "odds_ratio":
      return term.oddsRatioInfinite ? capOdds : term.oddsRatio;
    case "neg_log10_pval":
      return -Math.log10(Math.max(term.pValue, 1e-300));
    case "gene_ratio":
      return term.geneRatio;
    case "overlap_count":
      return term.overlapCount;
    case "neg_log10_padj":
    default:
      return -Math.log10(Math.max(term.adjustedPValue, 1e-300));
  }
}

export interface CompareTermRow {
  key: string;
  library: string;
  termName: string;
  displayLabel: string;
  clustersHit: number;
  minPadj: number;
  maxMetric: number;
  cells: Array<(EnrichrTermResult & { metricVal: number }) | null>;
}

export interface CompareClusterMatrix {
  clusters: EnrichrClusterResult[];
  rows: CompareTermRow[];
  minMetric: number;
  maxMetric: number;
  maxGeneRatio: number;
  maxCount: number;
  usedFallbackCutoff: boolean;
}

export function shortenLibraryName(lib: string): string {
  return lib.replace(/_\d{4}.*$/, "");
}

/**
 * Build an aligned `Term × Cluster` matrix across selected libraries/cutoffs for
 * both the comparison table and interactive SVG figures (CompareDotplot / Heatmap).
 */
export function buildCompareClusterMatrix(
  result: EnrichrRunResult | null,
  options: {
    libraryFilter?: string;
    padjCutoff: number;
    topN: number;
    metric: EnrichrPlotMetric;
    maxTotalRows?: number;
  },
): CompareClusterMatrix {
  const empty: CompareClusterMatrix = {
    clusters: [],
    rows: [],
    minMetric: 0,
    maxMetric: 1,
    maxGeneRatio: 1,
    maxCount: 1,
    usedFallbackCutoff: false,
  };
  if (!result || result.clusters.length === 0) return empty;

  const libFilter = (options.libraryFilter ?? "").trim();
  const topN = Math.max(1, options.topN);

  // Finite caps for Infinity values
  let maxFinOdds = 0;
  let maxFinCombined = 0;
  const libsSeen = new Set<string>();
  for (const cl of result.clusters) {
    for (const tm of cl.terms) {
      if (libFilter && tm.library !== libFilter) continue;
      libsSeen.add(tm.library);
      if (!tm.oddsRatioInfinite && Number.isFinite(tm.oddsRatio)) {
        maxFinOdds = Math.max(maxFinOdds, tm.oddsRatio);
      }
      if (!tm.combinedScoreInfinite && Number.isFinite(tm.combinedScore)) {
        maxFinCombined = Math.max(maxFinCombined, tm.combinedScore);
      }
    }
  }
  const capOdds = maxFinOdds > 0 ? maxFinOdds * 1.15 : 100;
  const capCombined = maxFinCombined > 0 ? maxFinCombined * 1.15 : 100;

  let anySignificant = false;
  for (const cl of result.clusters) {
    for (const tm of cl.terms) {
      if (libFilter && tm.library !== libFilter) continue;
      if (tm.adjustedPValue <= options.padjCutoff) {
        anySignificant = true;
        break;
      }
    }
    if (anySignificant) break;
  }

  const usedFallbackCutoff = !anySignificant;
  const selectedKeys = new Set<string>();

  for (const cl of result.clusters) {
    const filtered = cl.terms.filter(
      (tm) =>
        (!libFilter || tm.library === libFilter) &&
        (usedFallbackCutoff || tm.adjustedPValue <= options.padjCutoff),
    );
    filtered.sort((a, b) => {
      const pCmp = a.adjustedPValue - b.adjustedPValue;
      if (Math.abs(pCmp) > 1e-12) return pCmp;
      return (
        extractTermMetric(b, options.metric, capOdds, capCombined) -
        extractTermMetric(a, options.metric, capOdds, capCombined)
      );
    });
    for (const tm of filtered.slice(0, topN)) {
      selectedKeys.add(`${tm.library}||${tm.termName}`);
    }
  }

  if (selectedKeys.size === 0) return { ...empty, clusters: result.clusters, usedFallbackCutoff };

  const multiLib = libsSeen.size > 1 && !libFilter;
  const rowMap = new Map<string, CompareTermRow>();

  result.clusters.forEach((cl, cIdx) => {
    for (const tm of cl.terms) {
      const key = `${tm.library}||${tm.termName}`;
      if (!selectedKeys.has(key)) continue;
      let row = rowMap.get(key);
      if (!row) {
        row = {
          key,
          library: tm.library,
          termName: tm.termName,
          displayLabel: multiLib ? `[${shortenLibraryName(tm.library)}] ${tm.termName}` : tm.termName,
          clustersHit: 0,
          minPadj: Infinity,
          maxMetric: -Infinity,
          cells: new Array(result.clusters.length).fill(null),
        };
        rowMap.set(key, row);
      }
      const metricVal = extractTermMetric(tm, options.metric, capOdds, capCombined);
      if (!row.cells[cIdx]) {
        row.clustersHit += 1;
        row.cells[cIdx] = { ...tm, metricVal };
        row.minPadj = Math.min(row.minPadj, tm.adjustedPValue);
        row.maxMetric = Math.max(row.maxMetric, metricVal);
      }
    }
  });

  // Order rows cleanly by dominant cluster index so multi-cluster diagonal pops out
  const rows = Array.from(rowMap.values()).sort((a, b) => {
    const domA = a.cells.reduce(
      (best, cell, idx) => (cell && cell.metricVal > best.val ? { idx, val: cell.metricVal } : best),
      { idx: 0, val: -Infinity },
    );
    const domB = b.cells.reduce(
      (best, cell, idx) => (cell && cell.metricVal > best.val ? { idx, val: cell.metricVal } : best),
      { idx: 0, val: -Infinity },
    );
    if (domA.idx !== domB.idx) return domA.idx - domB.idx;
    return domB.val - domA.val;
  });

  const cappedRows =
    options.maxTotalRows && rows.length > options.maxTotalRows
      ? rows.slice(0, options.maxTotalRows)
      : rows;

  let minMetric = Infinity;
  let maxMetric = -Infinity;
  let maxGeneRatio = 0;
  let maxCount = 0;
  for (const row of cappedRows) {
    for (const cell of row.cells) {
      if (!cell) continue;
      minMetric = Math.min(minMetric, cell.metricVal);
      maxMetric = Math.max(maxMetric, cell.metricVal);
      maxGeneRatio = Math.max(maxGeneRatio, cell.geneRatio);
      maxCount = Math.max(maxCount, cell.overlapCount);
    }
  }

  return {
    clusters: result.clusters,
    rows: cappedRows,
    minMetric: Number.isFinite(minMetric) ? minMetric : 0,
    maxMetric: Number.isFinite(maxMetric) ? maxMetric : 1,
    maxGeneRatio: maxGeneRatio > 0 ? maxGeneRatio : 1,
    maxCount: maxCount > 0 ? maxCount : 1,
    usedFallbackCutoff,
  };
}

type RgbStop = [number, number, number];

const PALETTE_STOPS: Record<string, RgbStop[]> = {
  viridis: [
    [68, 1, 84],
    [59, 82, 139],
    [33, 145, 140],
    [94, 201, 98],
    [253, 231, 37],
  ],
  plasma: [
    [13, 8, 135],
    [126, 3, 168],
    [204, 71, 120],
    [248, 149, 64],
    [240, 249, 33],
  ],
  magma: [
    [0, 0, 4],
    [81, 18, 124],
    [183, 55, 121],
    [252, 137, 97],
    [252, 253, 191],
  ],
  inferno: [
    [0, 0, 4],
    [87, 16, 110],
    [188, 55, 84],
    [249, 142, 9],
    [252, 255, 164],
  ],
  cividis: [
    [0, 32, 76],
    [65, 77, 107],
    [124, 123, 120],
    [188, 175, 111],
    [255, 234, 70],
  ],
  YlOrRd: [
    [255, 255, 204],
    [254, 217, 118],
    [253, 141, 60],
    [227, 26, 28],
    [128, 0, 38],
  ],
  YlGnBu: [
    [255, 255, 217],
    [127, 205, 187],
    [29, 145, 192],
    [34, 94, 168],
    [8, 29, 88],
  ],
  RdBu: [
    [33, 102, 172],
    [146, 197, 222],
    [247, 247, 247],
    [244, 165, 130],
    [178, 24, 43],
  ],
};

export function samplePaletteColor(paletteName: string, tRaw: number): string {
  const stops = PALETTE_STOPS[paletteName] ?? PALETTE_STOPS.viridis;
  const t = Math.min(1, Math.max(0, Number.isFinite(tRaw) ? tRaw : 0));
  const scaled = t * (stops.length - 1);
  const idx = Math.min(stops.length - 2, Math.floor(scaled));
  const frac = scaled - idx;
  const a = stops[idx];
  const b = stops[idx + 1];
  const r = Math.round(a[0] + (b[0] - a[0]) * frac);
  const g = Math.round(a[1] + (b[1] - a[1]) * frac);
  const bl = Math.round(a[2] + (b[2] - a[2]) * frac);
  return `rgb(${r}, ${g}, ${bl})`;
}

export const CLUSTER_ACCENTS = [
  "#2563eb",
  "#dc2626",
  "#059669",
  "#d97706",
  "#7c3aed",
  "#0891b2",
  "#db2777",
  "#4f46e5",
];

/** Trigger browser/webview download of an SVG element's serialized markup. */
export function downloadSvgElement(svg: SVGSVGElement, filename: string): void {
  const clone = svg.cloneNode(true) as SVGSVGElement;
  clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  const serialized = new XMLSerializer().serializeToString(clone);
  const blob = new Blob([serialized], { type: "image/svg+xml;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename.endsWith(".svg") ? filename : `${filename}.svg`;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
}

/** Rasterize an SVG element at `scale`× DPI onto an offscreen canvas and download PNG. */
export async function downloadSvgElementAsPng(
  svg: SVGSVGElement,
  filename: string,
  scale = 3,
): Promise<void> {
  const clone = svg.cloneNode(true) as SVGSVGElement;
  clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  const vb = svg.viewBox.baseVal;
  const width = vb && vb.width > 0 ? vb.width : svg.clientWidth || 900;
  const height = vb && vb.height > 0 ? vb.height : svg.clientHeight || 600;
  clone.setAttribute("width", String(width));
  clone.setAttribute("height", String(height));

  const serialized = new XMLSerializer().serializeToString(clone);
  const svgBlob = new Blob([serialized], { type: "image/svg+xml;charset=utf-8" });
  const url = URL.createObjectURL(svgBlob);

  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const image = new Image();
      image.onload = () => resolve(image);
      image.onerror = () => reject(new Error("SVG rasterize failed"));
      image.src = url;
    });
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(width * scale);
    canvas.height = Math.round(height * scale);
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("2D context unavailable");
    ctx.fillStyle = "#ffffff";
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.scale(scale, scale);
    ctx.drawImage(img, 0, 0, width, height);

    const pngUrl = canvas.toDataURL("image/png");
    const a = document.createElement("a");
    a.href = pngUrl;
    a.download = filename.endsWith(".png") ? filename : `${filename}.png`;
    document.body.appendChild(a);
    a.click();
    document.body.removeChild(a);
  } finally {
    URL.revokeObjectURL(url);
  }
}

const ENSEMBL_GENE_ID_RE = /^ENS[A-Z]*G\d{5,}(\.\d+)?$/i;

/**
 * Return true when cluster inputs look predominantly like raw Ensembl IDs
 * (`ENSG...` / `ENSMUSG...`) so the UI can surface a non-blocking tip
 * reminding users that Enrichr matches Gene Symbols (HGNC/MGI).
 */
export function hasEnsemblLikeIds(clusters: EnrichrClusterInput[]): boolean {
  let sampled = 0;
  let ensemblCount = 0;
  for (const cl of clusters) {
    for (const raw of cl.genes) {
      const sym = raw.split(",")[0]?.trim() ?? "";
      if (!sym) continue;
      sampled += 1;
      if (ENSEMBL_GENE_ID_RE.test(sym)) ensemblCount += 1;
      if (sampled >= 120) break;
    }
    if (sampled >= 120) break;
  }
  if (sampled === 0) return false;
  return ensemblCount >= 3 && ensemblCount / sampled >= 0.4;
}

/**
 * Estimate total Enrichr API requests (`clusters × libraries`) and expected
 * wall-clock seconds so large all-230 library runs show a clear expectation.
 */
export function estimateEnrichrBatch(
  clusterCount: number,
  libraryCount: number,
  delayMs: number,
): { totalQueries: number; estimatedSeconds: number } {
  const c = Math.max(0, Math.floor(clusterCount));
  const l = Math.max(0, Math.floor(libraryCount));
  const totalQueries = c * l;
  if (totalQueries === 0) return { totalQueries: 0, estimatedSeconds: 0 };
  // Upload addList (~250ms per cluster) + per-query delay + HTTP RTT (~350ms).
  const perQueryMs = Math.max(0, delayMs) + 350;
  const estimatedSeconds = Math.max(1, Math.round((c * 250 + totalQueries * perQueryMs) / 1000));
  return { totalQueries, estimatedSeconds };
}
