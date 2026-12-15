import { describe, expect, it } from "vitest";
import type { Comparison } from "../../lib/contracts/generated/rnaseq/Comparison.js";
import type { RnaSeqConfig } from "../../lib/contracts/generated/rnaseq/RnaSeqConfig.js";
import {
  ADDITIONAL_BOOLEAN_KEYS,
  ADDITIONAL_BOOLEAN_LABEL_KEYS,
  REPLICATE_ONLY_PLOT_KEYS,
  REPLICATE_ONLY_PLOT_LABEL_KEYS,
  autoComparisonName,
  baseName,
  buildMethodsMarkdown,
  buildReproducibleRScript,
  buildSampleSheetCsv,
  cleanGeneClusters,
  cleanGeneList,
  detectBatchConfounding,
  comparisonHasMultipleBatchLevels,
  effectiveComparisonEngine,
  formatFileSize,
  groupResultFigures,
  inferGroupsFromSamples,
  joinPath,
  normalizeGroupSpec,
  orderedGroupsForSpec,
  parentDir,
  parseGeneList,
  parsePastedColumn,
  parseSampleSheetCsv,
  previewBatchRename,
  renameMapKey,
  replicationRegimeOf,
  requiredPackagesForConfig,
  resolveHeatmapSampleOrder,
  RNA_SEQ_REQUIRED_PACKAGES,
  sanitizeComparisonName,
  validComparisonsOf,
} from "./model.js";

function configWith(
  groups: Record<string, string[]>,
  comparisons: Comparison[],
): RnaSeqConfig {
  return {
    data_file: "counts.csv",
    output_dir: "",
    run_name: "auto",
    sample_labels: {},
    batch: {},
    overall_genes: [],
    gene_clusters: {},
    input: {
      count_file: "counts.csv",
      gene_col: 1,
      drop_empty_gene: true,
      duplicate_genes: "sum",
      rounding: "round",
      species: "none",
      convert_gene_ids: false,
      target_id_type: "symbol",
    },
    groups,
    de: {
      method: "deseq2",
      modeling_scope: "global",
      padj: 0.05,
      log2fc: 1,
      bcv: 0.4,
      shrink: "none",
      use_batch: true,
      p_adjust_method: "BH",
      fit_type: "parametric",
      independent_filtering: true,
      cooks_cutoff: true,
      norm_method: "TMM",
      lfc_threshold_test: false,
      filter: {
        method: "filterByExpr",
        min_count: 10,
        min_total_count: 15,
        min_cpm: 0.5,
        min_samples: 2,
      },
    },
    comparisons,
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
      show_row_dend: false,
      show_column_dend: false,
      border: false,
      cell_border_color: null,
      show_cell_values: false,
      column_split_by_group: false,
      row_gap_mm: 1,
      column_gap_mm: 1,
      legend_pos: "right",
      legend_title: null,
      row_distance: "pearson",
      column_distance: "euclidean",
      cluster_method: "ward.D2",
      column_names_rot: 0,
      column_names_side: "top",
      row_names_side: "right",
      group_bar_height: 1,
      cluster_bar_width: 5,
      cluster_bar_side: "left",
      row_title_rot: 0,
      show_row_names: null,
      show_row_title: true,
      cluster_label_on_bar: true,
      row_names_italic: true,
      row_names_bold: false,
      row_names_size: null,
      show_column_names: true,
      column_names_bold: false,
      column_names_italic: false,
      column_names_size: null,
      show_annotation_name: false,
      group_legend_title: "",
      show_title: false,
      show_batch: true,
      font_size: 9,
      marker_font_size: 8,
      max_cluster_rows: 5000,
      width: null,
      height: null,
      row_mm: null,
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
      samples: null,
      n_clusters: 3,
      legend_pos: null,
      cluster_bar_side: null,
      sample_correlation: true,
      correlation_method: "pearson",
      correlation_palette: "YlOrRd",
      correlation_show_numbers: false,
      correlation_show_annotation_name: false,
    },
    selected_heatmaps: [],
    plots: {
      formats: ["png"],
      dpi: 300,
      font_family: "Arial",
      base_size: 7,
      plot_theme: "bw",
      show_grid: "major",
      title_size: null,
      title_bold: true,
      title_italic: false,
      axis_title_size: null,
      axis_title_bold: false,
      axis_title_italic: false,
      axis_text_size: null,
      axis_text_bold: false,
      axis_text_italic: false,
      legend_text_size: null,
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
        label_mode: null,
        label_size: null,
        label_italic: true,
        label_boxed: false,
        highlight_custom_genes: false,
        y_metric: "padj",
        point_size: 0.5,
        point_alpha: 0.7,
        up_color: null,
        down_color: null,
        ns_color: null,
        show_threshold_lines: true,
        square_panel: true,
        xlim: null,
        ylim: null,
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
        gene_expr_style: "box_jitter",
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

describe("validComparisonsOf (legacy port)", () => {
  const groups = { A: ["s1", "s2"], B: ["s3"], C: [], D: ["s4", "s5"] };

  it("keeps comparisons with distinct non-empty configured groups", () => {
    const cfg = configWith(groups, [
      { name: "A_vs_B", case: "A", control: "B", mode: "auto" },
      { name: "A_vs_D", case: "A", control: "D", mode: "auto" },
    ]);
    expect(validComparisonsOf(cfg).map((c) => c.name)).toEqual(["A_vs_B", "A_vs_D"]);
  });

  it("drops case == control comparisons", () => {
    const cfg = configWith(groups, [
      { name: "A_vs_A", case: "A", control: "A", mode: "auto" },
      { name: "A_vs_B", case: "A", control: "B", mode: "auto" },
    ]);
    expect(validComparisonsOf(cfg).map((c) => c.name)).toEqual(["A_vs_B"]);
  });

  it("drops comparisons referencing empty or missing groups", () => {
    const cfg = configWith(groups, [
      { name: "A_vs_C", case: "A", control: "C", mode: "auto" },
      { name: "A_vs_Z", case: "A", control: "Z", mode: "auto" },
      { name: "empty_case", case: "", control: "B", mode: "auto" },
    ]);
    expect(validComparisonsOf(cfg)).toEqual([]);
  });

  it("returns an empty list when comparisons are missing entirely", () => {
    const cfg = configWith(groups, []);
    expect(validComparisonsOf(cfg)).toEqual([]);
  });
});

describe("comparison naming", () => {
  it("sanitizes whitespace into underscores", () => {
    expect(sanitizeComparisonName("  KO 24h vs WT  ")).toBe("KO_24h_vs_WT");
  });

  it("builds auto names from case/control", () => {
    expect(autoComparisonName({ case: "KO", control: "WT" })).toBe("KO_vs_WT");
    expect(autoComparisonName({ case: "", control: "WT" })).toBe("_vs_WT");
  });
});

describe("gene list cleaning (legacy defaults helpers)", () => {
  it("trims, strips wrapping quotes and de-duplicates", () => {
    expect(cleanGeneList(['"RPE65"', " MITF ", "RPE65", "", null, 42])).toEqual([
      "RPE65",
      "MITF",
    ]);
  });

  it("parses textarea input on newlines and commas", () => {
    expect(parseGeneList("RPE65, MITF\n\"BEST1\"\n\nTYR,TYR")).toEqual([
      "RPE65",
      "MITF",
      "BEST1",
      "TYR",
    ]);
  });

  it("drops empty clusters but keeps non-empty ones in order", () => {
    expect(
      cleanGeneClusters({
        A: ["MITF", "MITF", ""],
        "  ": ["TYR"],
        B: [],
        C: ['"OTX2"'],
      }),
    ).toEqual({ A: ["MITF"], C: ["OTX2"] });
  });

  it("rejects non-object input", () => {
    expect(cleanGeneClusters(null)).toEqual({});
    expect(cleanGeneClusters([["A"], ["B"]])).toEqual({});
  });
});

describe("record / path helpers", () => {
  it("renames keys preserving insertion order", () => {
    expect(renameMapKey({ a: 1, b: 2, c: 3 }, "b", "B")).toEqual({ a: 1, B: 2, c: 3 });
  });

  it("computes Windows and POSIX base names and parents", () => {
    expect(baseName("C:\\data\\runs\\run1")).toBe("run1");
    expect(baseName("/data/runs/run1/")).toBe("run1");
    expect(parentDir("C:\\data\\runs\\run1")).toBe("C:\\data\\runs");
    expect(parentDir("/data/runs/run1")).toBe("/data/runs");
  });

  it("joins paths with the detected separator", () => {
    expect(joinPath("C:\\data", "Mynx", "rnaseq_runs")).toBe("C:\\data\\Mynx\\rnaseq_runs");
    expect(joinPath("/data", "Mynx")).toBe("/data/Mynx");
    expect(joinPath("", "x")).toBe("x");
    expect(joinPath("C:\\data\\", "x")).toBe("C:\\data\\x");
  });

  it("formats file sizes for the gallery meta line", () => {
    expect(formatFileSize(0)).toBe("0 KB");
    expect(formatFileSize(512)).toBe("0.5 KB");
    expect(formatFileSize(2048)).toBe("2 KB");
    expect(formatFileSize(1024 * 1024 * 3)).toBe("3 MB");
  });
});

describe("catalogs", () => {
  it("keeps the legacy R package list", () => {
    expect(RNA_SEQ_REQUIRED_PACKAGES).toEqual([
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
    ]);
  });

  it("exposes the additional-plot boolean keys with labels", () => {
    expect(ADDITIONAL_BOOLEAN_KEYS).toContain("library_size");
    expect(ADDITIONAL_BOOLEAN_KEYS).toContain("deg_matrix");
    expect(ADDITIONAL_BOOLEAN_KEYS).toContain("pca_scree");
    for (const key of ADDITIONAL_BOOLEAN_KEYS) {
      expect(ADDITIONAL_BOOLEAN_LABEL_KEYS[key]).toMatch(/^rnaseq\./);
    }
    expect(REPLICATE_ONLY_PLOT_KEYS).toEqual([
      "dispersion",
      "pvalue_histogram",
      "inferential_annotations",
    ]);
    for (const key of REPLICATE_ONLY_PLOT_KEYS) {
      expect(REPLICATE_ONLY_PLOT_LABEL_KEYS[key]).toMatch(/^rnaseq\./);
    }
  });
});

describe("scientific design & gallery helpers", () => {
  it("detects batch x group confounding vs balanced designs", () => {
    const confoundedCfg = configWith({ WT: ["w1", "w2"], KO: ["k1", "k2"] }, []);
    confoundedCfg.batch = { B1: ["w1", "w2"], B2: ["k1", "k2"] };
    const confounded = detectBatchConfounding(confoundedCfg);
    expect(confounded.confounded).toBe(true);
    expect(confounded.noResidualDf).toBe(false);

    const balancedCfg = configWith({ WT: ["w1", "w2"], KO: ["k1", "k2"] }, []);
    balancedCfg.batch = { B1: ["w1", "k1"], B2: ["w2", "k2"] };
    const balanced = detectBatchConfounding(balancedCfg);
    expect(balanced.confounded).toBe(false);
    expect(balanced.noResidualDf).toBe(false);
    expect(balanced.residualDf).toBe(1);
  });

  it("distinguishes a saturated full-rank batch model from confounding", () => {
    const cfg = configWith(
      { WT: ["w1", "w2"], KO: ["k1", "k2"] },
      [{ name: "KO_vs_WT", case: "KO", control: "WT", mode: "auto" }],
    );
    cfg.batch = {
      B1: ["w1"],
      B2: ["w2", "k1"],
      B3: ["k2"],
    };

    const report = detectBatchConfounding(cfg);
    expect(report.confounded).toBe(false);
    expect(report.noResidualDf).toBe(true);
    expect(report.residualDf).toBe(0);
  });

  it("resolves per-comparison effective engine accurately for mixed replication", () => {
    const cfg = configWith({ WT: ["w1", "w2"], KO: ["k1", "k2"], Single: ["s1"] }, []);
    const rep = effectiveComparisonEngine({ name: "c1", case: "KO", control: "WT", mode: "auto" }, cfg);
    expect(rep.path).toBe("replicate");
    expect(rep.exploratory).toBe(false);

    const noRep = effectiveComparisonEngine({ name: "c2", case: "Single", control: "WT", mode: "auto" }, cfg);
    expect(noRep.path).toBe("noreplicate");
    expect(noRep.exploratory).toBe(true);

    const forcedReplicate = effectiveComparisonEngine(
      { name: "forced", case: "Single", control: "WT", mode: "replicate" },
      cfg,
    );
    expect(forcedReplicate.path).toBe("invalid");
  });

  it("detects fixed-BCV batch conflicts only for multiple batches in the comparison", () => {
    const cfg = configWith(
      { WT: ["w1", "w2"], KO: ["k1"] },
      [{ name: "KO_vs_WT", case: "KO", control: "WT", mode: "auto" }],
    );
    cfg.batch = { B1: ["w1", "w2", "k1"] };
    expect(comparisonHasMultipleBatchLevels(cfg.comparisons[0], cfg)).toBe(false);

    cfg.batch = { B1: ["w1", "w2"], B2: ["k1"] };
    expect(comparisonHasMultipleBatchLevels(cfg.comparisons[0], cfg)).toBe(true);

    cfg.batch = { B1: ["w1", "w2"], B2: ["k1", "other_unassigned"] };
    expect(comparisonHasMultipleBatchLevels(cfg.comparisons[0], cfg)).toBe(true);
  });

  it("classifies replication regimes cleanly across none, all_replicate, all_noreplicate, and mixed", () => {
    expect(replicationRegimeOf(configWith({}, [])).regime).toBe("none");

    const allRep = replicationRegimeOf(
      configWith(
        { WT: ["w1", "w2", "w3", "w4"], KO: ["k1", "k2", "k3"] },
        [{ name: "KO_vs_WT", case: "KO", control: "WT", mode: "auto" }],
      ),
    );
    expect(allRep.regime).toBe("all_replicate");
    expect(allRep.showReplicateControls).toBe(true);
    expect(allRep.showNoReplicateControls).toBe(false);
    expect(allRep.canDrawEllipse).toBe(true);

    const allNoRep = replicationRegimeOf(
      configWith(
        { A: ["s1"], B: ["s2"], C: ["s3"] },
        [{ name: "B_vs_A", case: "B", control: "A", mode: "auto" }],
      ),
    );
    expect(allNoRep.regime).toBe("all_noreplicate");
    expect(allNoRep.showReplicateControls).toBe(false);
    expect(allNoRep.showNoReplicateControls).toBe(true);
    expect(allNoRep.canDrawEllipse).toBe(false);

    const mixed = replicationRegimeOf(
      configWith(
        { WT: ["w1", "w2"], KO: ["k1", "k2"], Pilot: ["p1"] },
        [
          { name: "KO_vs_WT", case: "KO", control: "WT", mode: "auto" },
          { name: "Pilot_vs_WT", case: "Pilot", control: "WT", mode: "auto" },
        ],
      ),
    );
    expect(mixed.regime).toBe("mixed");
    expect(mixed.replicateComparisons).toBe(1);
    expect(mixed.noreplicateComparisons).toBe(1);
    expect(mixed.showReplicateControls).toBe(true);
    expect(mixed.showNoReplicateControls).toBe(true);
    expect(mixed.canDrawEllipse).toBe(false);
  });

  it("infers groups from sample prefixes and round-trips colData CSV", () => {
    const inferred = inferGroupsFromSamples(["Ctrl_1", "Ctrl_2", "Treat_1", "Treat_2"]);
    expect(inferred).toEqual({ Ctrl: ["Ctrl_1", "Ctrl_2"], Treat: ["Treat_1", "Treat_2"] });

    const cfg = configWith({ Ctrl: ["Ctrl_1"], Treat: ["Treat_1"] }, []);
    cfg.batch = { B1: ["Ctrl_1", "Treat_1"] };
    cfg.sample_labels = { Ctrl_1: "Control A" };
    const csv = buildSampleSheetCsv(cfg, ["Ctrl_1", "Treat_1"]);
    const parsed = parseSampleSheetCsv(csv, ["Ctrl_1", "Treat_1"]);
    expect(parsed.matchedCount).toBe(2);
    expect(parsed.groups).toEqual({ Ctrl: ["Ctrl_1"], Treat: ["Treat_1"] });
    expect(parsed.sampleLabels).toEqual({ Ctrl_1: "Control A" });
  });

  it("round-trips quoted commas, quotes, and newlines in sample metadata", () => {
    const parsed = parseSampleSheetCsv(
      'sample,group,batch,label\r\nS1,"Treatment, high",B1,"Control ""A"""\r\nS2,"Multi\nline",B1,Second\r\n',
      ["S1", "S2"],
    );
    expect(parsed.groups).toEqual({ "Treatment, high": ["S1"], "Multi\nline": ["S2"] });
    expect(parsed.sampleLabels).toEqual({ S1: 'Control "A"', S2: "Second" });
    expect(parsed.parseError).toBeNull();
    expect(parsed.conflicts).toEqual([]);
  });

  it("reports conflicting group and batch assignments and malformed quoting", () => {
    const conflicts = parseSampleSheetCsv(
      "sample,group,batch\nS1,Control,B1\nS1,Treatment,B2\n",
      ["S1"],
    );
    expect(conflicts.conflicts).toEqual(["S1: Control / Treatment", "S1: B1 / B2"]);
    expect(parseSampleSheetCsv('sample,group\nS1,"Control\n', ["S1"]).parseError).toBeTruthy();
  });

  it("reads quoted CSV fields when delimiter text appears in the header", () => {
    const parsed = parseSampleSheetCsv('"sample,name",group\nS1,Control\n', ["S1"]);
    expect(parsed.groups).toEqual({ Control: ["S1"] });
  });

  it("collapses multi-format result files and includes shrink packages dynamically", () => {
    const grouped = groupResultFigures([
      { v: 1, name: "volcano_A.png", subdir: "plots", size: 100, mtimeMs: 1 },
      { v: 1, name: "volcano_A.pdf", subdir: "plots", size: 200, mtimeMs: 1 },
    ]);
    expect(grouped).toHaveLength(1);
    expect(grouped[0].primary.name).toBe("volcano_A.png");
    expect(grouped[0].variants).toHaveLength(2);

    const cfg = configWith({ A: ["a1", "a2"], B: ["b1", "b2"] }, []);
    cfg.de.shrink = "apeglm";
    expect(requiredPackagesForConfig(cfg)).toContain("apeglm");
    expect(buildMethodsMarkdown(cfg, [])).toContain("DESeq2 Wald test with apeglm LFC shrinkage");
  });

  it("reports each comparison's own significance thresholds in Methods export", () => {
    const cfg = configWith({ A: ["a1", "a2"], B: ["b1", "b2"] }, []);
    const summary = [
      { v: 1 as const, comparison: "A_vs_B", case: "A", control: "B", nCase: 2, nControl: 2, path: "replicate", method: "DESeq2", genesTested: 100, padjCutoff: 0.01, log2fcCutoff: 1, up: 3, down: 2 },
      { v: 1 as const, comparison: "B_vs_A", case: "B", control: "A", nCase: 2, nControl: 2, path: "replicate", method: "DESeq2", genesTested: 100, padjCutoff: 0.1, log2fcCutoff: 0.5, up: 4, down: 1 },
    ];
    const markdown = buildMethodsMarkdown(cfg, summary);
    expect(markdown).toContain("adjusted P < 0.01; absolute log2FC ≥ 1");
    expect(markdown).toContain("adjusted P < 0.1; absolute log2FC ≥ 0.5");
  });

  it("embeds the archived R engine in reproducibility exports", () => {
    const cfg = configWith({ A: ["a1", "a2"], B: ["b1", "b2"] }, []);
    const script = buildReproducibleRScript(cfg, null, null, 'message("archived engine")\n');
    expect(script).toContain('engine_code <- c(');
    expect(script).toContain('"message(\\"archived engine\\")"');
    expect(script).not.toContain("MYNX_RNASEQ_ENGINE");
  });

  it("previews batch display renames (replace, by_group, affix) and parses Excel paste columns", () => {
    const samples = ["S1_counts", "S2_counts", "S3_counts"];
    const groups = { hiPSC: ["S1_counts"], hiRPE: ["S2_counts", "S3_counts"] };

    const rep = previewBatchRename(samples, {}, groups, {
      mode: "replace",
      find: "_counts",
      replace: "",
    });
    expect(rep.map((r) => r.after)).toEqual(["S1", "S2", "S3"]);
    expect(rep.every((r) => r.changed)).toBe(true);

    const byGrp = previewBatchRename(samples, {}, groups, {
      mode: "by_group",
      separator: "-",
    });
    expect(byGrp.map((r) => r.after)).toEqual(["hiPSC", "hiRPE-1", "hiRPE-2"]);

    const affixed = previewBatchRename(["A"], {}, {}, { mode: "affix", prefix: "pre_", suffix: "_D7" });
    expect(affixed[0].after).toBe("pre_A_D7");

    expect(parsePastedColumn("hiPSC\thiPSC\r\nhiRPE D28\r\nhiRPE D42\r\n")).toEqual([
      "hiPSC",
      "hiRPE D28",
      "hiRPE D42",
    ]);
  });

  it("handles heatmap group inclusion, custom drag ordering, and interactive sample resolution", () => {
    const groups = {
      Control: ["C1", "C2"],
      CaseA: ["A1", "A2"],
      CaseB: ["B1", "B2"],
    };
    const names = Object.keys(groups);

    // Default null spec includes all groups in original order
    expect(orderedGroupsForSpec(names, null)).toEqual([
      { group: "Control", included: true },
      { group: "CaseA", included: true },
      { group: "CaseB", included: true },
    ]);

    // Custom subset and reordered spec keeps custom order first, excluded groups last
    const custom = orderedGroupsForSpec(names, ["CaseB", "Control"]);
    expect(custom).toEqual([
      { group: "CaseB", included: true },
      { group: "Control", included: true },
      { group: "CaseA", included: false },
    ]);

    // All included in default order normalizes back to null; reordered all stays an explicit array
    expect(normalizeGroupSpec(orderedGroupsForSpec(names, null), names)).toBeNull();
    expect(
      normalizeGroupSpec(
        [
          { group: "CaseB", included: true },
          { group: "Control", included: true },
          { group: "CaseA", included: true },
        ],
        names,
      ),
    ).toEqual(["CaseB", "Control", "CaseA"]);

    // Interactive sample column resolution filters and reorders samples according to group spec
    const available = ["C1", "C2", "A1", "A2", "B1", "B2"];
    const resolved = resolveHeatmapSampleOrder(available, groups, ["CaseB", "Control"]);
    expect(resolved).toEqual({ indices: [4, 5, 0, 1], missingCount: 0 });

    // Missing samples (e.g. re-enabled group not in cached matrix) are reported cleanly
    const partial = resolveHeatmapSampleOrder(["C1", "C2"], groups, ["CaseB", "Control"]);
    expect(partial).toEqual({ indices: [0, 1], missingCount: 2 });
  });
});
