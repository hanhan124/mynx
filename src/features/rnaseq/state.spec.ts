import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DeSummaryRow } from "../../lib/contracts/generated/rnaseq/DeSummaryRow.js";
import type { ImportData } from "../../lib/contracts/generated/rnaseq/ImportData.js";
import type { ResultFileItem } from "../../lib/contracts/generated/rnaseq/ResultFileItem.js";
import type { RunDirEntry } from "../../lib/contracts/generated/rnaseq/RunDirEntry.js";
import type { RunResult } from "../../lib/contracts/generated/rnaseq/RunResult.js";
import type { RnaSeqConfig } from "../../lib/contracts/generated/rnaseq/RnaSeqConfig.js";
import type { LogLine } from "../../lib/contracts/generated/task/LogLine.js";
import type { TaskRecord } from "../../lib/contracts/generated/task/TaskRecord.js";
import { app } from "../../app/state.svelte";
import {
  clearEnrichmentRunState,
  enrichrState,
  exportPublicationPlotViaR,
  loadEnrichrCatalog,
  lookupGenemap,
  extractClustersFromActiveRun,
  runEnrichmentAnalysis,
  runLocalEnrichment,
  setEnrichrPortal,
  syncEnrichmentForRunDir,
} from "./enrichr-state.svelte";
import {
  addBatch,
  addComparison,
  addGroup,
  applySampleLabels,
  assignSample,
  cancelRun,
  canGoStep,
  clearCurrentDataset,
  clearSampleLabels,
  createGroupWithSamples,
  createIndividualGroups,
  goStep,
  importCounts,
  inspectGeneExpression,
  initRnaseq,
  installMissingPackages,
  loadConfigFromDialog,
  loadHistory,
  loadResultDir,
  exportMethodsMarkdown,
  exportReproducibleRScript,
  missingBatchSamples,
  pickOutputDir,
  poolSamples,
  removeBatch,
  removeComparison,
  removeGroup,
  renameBatch,
  renameGroup,
  reorderGroup,
  reorderSampleInGroup,
  resetOutputDirToInput,
  rnaseq,
  runValidationFailure,
  saveConfigToDialog,
  startRun,
  SupersededImportError,
  toggleBatchSample,
  unassignSample,
  updateComparison,
} from "./state.svelte";

const mocks = vi.hoisted(() => ({
  call: vi.fn(),
  openPath: vi.fn(),
  rCheckDependencies: vi.fn(),
  rInstallPackages: vi.fn(),
  tasksCancel: vi.fn(),
  tasksList: vi.fn(),
  confirmDialog: vi.fn(),
  defaultConfigSavePath: vi.fn(),
  defaultOutputBase: vi.fn(),
  onRInstallLog: vi.fn(),
  pickOpenDir: vi.fn(),
  pickOpenFile: vi.fn(),
  pickSaveFile: vi.fn(),
  readTextFileAt: vi.fn(),
  rnaseqCancel: vi.fn(),
  rnaseqDefaultConfig: vi.fn(),
  rnaseqImportCounts: vi.fn(),
  rnaseqListResultFiles: vi.fn(),
  rnaseqListRuns: vi.fn(),
  rnaseqLoadParams: vi.fn(),
  rnaseqMergeConfig: vi.fn(),
  rnaseqReadDeSummary: vi.fn(),
  rnaseqReadDeTable: vi.fn(),
  rnaseqReadGeneExpression: vi.fn(),
  rnaseqRun: vi.fn(),
  rnaseqEnrichrRun: vi.fn(),
  rnaseqEnrichrExtractDeClusters: vi.fn(),
  rnaseqEnrichrPlotR: vi.fn(),
  rnaseqEnrichrGenemap: vi.fn(),
  rnaseqEnrichrLibraries: vi.fn(),
  rnaseqEnrichrListMatrixFiles: vi.fn(),
  rnaseqEnrichrLoadLatest: vi.fn(),
  rnaseqLocalEnrichRun: vi.fn(),
  writeTextFileAt: vi.fn(),
}));

vi.mock("../../app/tauri.js", () => ({
  call: mocks.call,
  openPath: mocks.openPath,
  setAlwaysOnTop: vi.fn().mockResolvedValue(undefined),
  rCheckDependencies: mocks.rCheckDependencies,
  rInstallPackages: mocks.rInstallPackages,
  settingsLoad: vi.fn(),
  settingsSave: vi.fn(),
  settingsMigrateLegacy: vi.fn(),
  tasksCancel: mocks.tasksCancel,
  tasksList: mocks.tasksList,
}));

vi.mock("./client.js", () => ({
  RNASEQ_WIRE_VERSION: 1,
  confirmDialog: mocks.confirmDialog,
  defaultConfigSavePath: mocks.defaultConfigSavePath,
  defaultOutputBase: mocks.defaultOutputBase,
  onRInstallLog: mocks.onRInstallLog,
  pickOpenDir: mocks.pickOpenDir,
  pickOpenFile: mocks.pickOpenFile,
  pickSaveFile: mocks.pickSaveFile,
  readTextFileAt: mocks.readTextFileAt,
  resultFileUrl: vi.fn(() => "asset://x"),
  rnaseqCancel: mocks.rnaseqCancel,
  rnaseqDefaultConfig: mocks.rnaseqDefaultConfig,
  rnaseqImportCounts: mocks.rnaseqImportCounts,
  rnaseqListResultFiles: mocks.rnaseqListResultFiles,
  rnaseqListRuns: mocks.rnaseqListRuns,
  rnaseqLoadParams: mocks.rnaseqLoadParams,
  rnaseqMergeConfig: mocks.rnaseqMergeConfig,
  rnaseqReadDeSummary: mocks.rnaseqReadDeSummary,
  rnaseqReadDeTable: mocks.rnaseqReadDeTable,
  rnaseqReadGeneExpression: mocks.rnaseqReadGeneExpression,
  rnaseqRun: mocks.rnaseqRun,
  rnaseqEnrichrRun: mocks.rnaseqEnrichrRun,
  rnaseqEnrichrExtractDeClusters: mocks.rnaseqEnrichrExtractDeClusters,
  rnaseqEnrichrPlotR: mocks.rnaseqEnrichrPlotR,
  rnaseqEnrichrGenemap: mocks.rnaseqEnrichrGenemap,
  rnaseqEnrichrLibraries: mocks.rnaseqEnrichrLibraries,
  rnaseqEnrichrListMatrixFiles: mocks.rnaseqEnrichrListMatrixFiles,
  rnaseqEnrichrLoadLatest: mocks.rnaseqEnrichrLoadLatest,
  rnaseqLocalEnrichRun: mocks.rnaseqLocalEnrichRun,
  writeTextFileAt: mocks.writeTextFileAt,
}));

/** Full default-shaped config mirroring the Rust defaults. */
function makeConfig(): RnaSeqConfig {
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
      species: "none",
      convert_gene_ids: false,
      target_id_type: "symbol",
    },
    groups: {},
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

function makeImportData(overrides?: Partial<ImportData>): ImportData {
  return {
    v: 1,
    geneCol: "gene",
    sampleCols: ["s1", "s2"],
    nonzeroCounts: { s1: 5, s2: 3 },
    librarySizes: { s1: 1000, s2: 800 },
    integerRatio: 1,
    idTypeGuess: "symbol",
    allColumns: ["gene", "s1", "s2"],
    totalGenes: 100,
    preview: [{ gene: "MITF", s1: 4, s2: 1 }],
    previewColumns: ["gene", "s1", "s2"],
    sourceFile: "C:\\data\\raw.csv",
    dataFile: "C:\\data\\norm.csv",
    converted: true,
    format: "csv",
    matrixFormat: "counts_matrix",
    matrixFormatApplied: "counts_matrix",
    warnings: [],
    ...overrides,
  };
}

function makeResult(): RunResult {
  return {
    v: 1,
    taskId: 7,
    status: "done",
    exitCode: 0,
    outputDir: "C:\\out\\run1",
    runName: "run1",
  };
}

function makeTask(id: number, status: TaskRecord["status"]): TaskRecord {
  return {
    v: 1,
    id,
    kind: "rnaseqRun",
    label: "RNA-seq run",
    status,
    createdAtMs: 0,
    startedAtMs: null,
    finishedAtMs: null,
    progress: null,
    detail: null,
    error: null,
    outputDir: null,
  };
}

async function flush(times = 4): Promise<void> {
  for (let i = 0; i < times; i += 1) await Promise.resolve();
}

function lastToast(): { level: string; message: string } | undefined {
  return app.toasts[app.toasts.length - 1];
}

/** Populates a ready-to-run state: imported data + two groups + comparison. */
function seedReadyState(): void {
  rnaseq.config = makeConfig();
  rnaseq.importData = makeImportData();
  rnaseq.config.data_file = "C:\\data\\norm.csv";
  rnaseq.config.input.count_file = "C:\\data\\norm.csv";
  rnaseq.config.groups = { G1: ["s1", "s2"], G2: ["s3", "s4"] };
  rnaseq.config.comparisons = [{ name: "G1_vs_G2", case: "G1", control: "G2", mode: "auto" }];
  rnaseq.status = "idle";
  rnaseq.logs = [];
  rnaseq.hasResult = false;
  rnaseq.resultDir = "";
}

beforeEach(() => {
  clearEnrichmentRunState();
  enrichrState.localMode = "gsea";
  enrichrState.localOrganism = "human";
  enrichrState.localDatabases = ["GO_BP"];
  enrichrState.localDirection = "up";
  enrichrState.localPvalueCutoff = 0.05;
  enrichrState.localQvalueCutoff = 0.2;
  enrichrState.localTopN = 15;
  enrichrState.localGeneIdType = "auto";
  enrichrState.localRankMetric = "stat";
  enrichrState.localMinGsSize = 15;
  enrichrState.localMaxGsSize = 500;
  enrichrState.localComparison = "";
  rnaseq.config = makeConfig();
  rnaseq.configReady = false;
  rnaseq.configInitFailed = false;
  rnaseq.importPhase = "idle";
  rnaseq.importMessage = "";
  rnaseq.importData = null;
  rnaseq.countRoundingAcknowledged = false;
  rnaseq.importSourcePath = "";
  rnaseq.matrixFormat = "counts_matrix";
  rnaseq.status = "idle";
  rnaseq.logs = [];
  rnaseq.jobId = null;
  rnaseq.resultDir = "";
  rnaseq.hasResult = false;
  rnaseq.resultConfigSnapshot = null;
  rnaseq.deSummary = [];
  rnaseq.resultFiles = [];
  rnaseq.history = [];
  rnaseq.historyPhase = "idle";
  rnaseq.rDeps = null;
  rnaseq.installPhase = "idle";
  rnaseq.installLogs = [];
  rnaseq.installJobId = null;
  rnaseq.step = "import";
  rnaseq.tutorialOpen = false;
  rnaseq.selectedSample = "";
  rnaseq.dragOver = false;
  rnaseq.outputDirIsCustom = false;
  app.toasts.splice(0, app.toasts.length);
  app.tasks.splice(0, app.tasks.length);
  for (const mock of Object.values(mocks)) mock.mockReset();
  mocks.onRInstallLog.mockResolvedValue(() => undefined);
  mocks.defaultOutputBase.mockResolvedValue("C:\\Users\\u\\Mynx\\rnaseq_runs");
  mocks.defaultConfigSavePath.mockResolvedValue("C:\\Users\\u\\rnaseq_config.json");
  mocks.rnaseqEnrichrListMatrixFiles.mockResolvedValue([]);
  mocks.rnaseqEnrichrLoadLatest.mockResolvedValue(null);
});

describe("initRnaseq", () => {
  it("shows a retryable failure and applies Rust defaults after retry", async () => {
    mocks.rnaseqDefaultConfig.mockRejectedValueOnce(new Error("bridge unavailable"));
    mocks.rnaseqDefaultConfig.mockResolvedValueOnce(makeConfig());
    mocks.rCheckDependencies.mockResolvedValue({
      v: 1,
      rscriptFound: true,
      missing: [],
      error: null,
    });
    await initRnaseq();
    expect(rnaseq.configReady).toBe(false);
    expect(rnaseq.configInitFailed).toBe(true);
    await initRnaseq();
    expect(rnaseq.configReady).toBe(true);
    expect(rnaseq.configInitFailed).toBe(false);
    expect(rnaseq.config.run_name).toBe("auto");
    expect(mocks.rnaseqDefaultConfig).toHaveBeenCalledTimes(2);
  });
});

describe("clear current dataset", () => {
  it("clears loaded data and result state while retaining analysis preferences", () => {
    rnaseq.importData = makeImportData();
    rnaseq.importSourcePath = "C:\\data\\counts.csv";
    rnaseq.config.data_file = "C:\\data\\normalized.csv";
    rnaseq.config.input.count_file = "C:\\data\\normalized.csv";
    rnaseq.config.groups = { Control: ["s1"], Case: ["s2"] };
    rnaseq.config.batch = { Batch1: ["s1", "s2"] };
    rnaseq.config.comparisons = [{ name: "Case_vs_Control", case: "Case", control: "Control", mode: "auto" }];
    rnaseq.config.sample_labels = { s1: "sample one" };
    rnaseq.config.de.bcv = 0.25;
    rnaseq.config.output_dir = "C:\\data\\results";
    rnaseq.config.run_name = "loaded_run";
    rnaseq.resultDir = "C:\\data\\results\\loaded_run";
    rnaseq.hasResult = true;
    rnaseq.deSummary = [{
      v: 1,
      comparison: "Case_vs_Control",
      case: "Case",
      control: "Control",
      nCase: 1,
      nControl: 1,
      path: "replicate",
      method: "DESeq2",
      genesTested: 10,
      padjCutoff: 0.05,
      log2fcCutoff: 1,
      up: 1,
      down: 0,
    }];
    rnaseq.resultFiles = [{ v: 1, name: "PCA.png", subdir: "plots", size: 1, mtimeMs: 1 }];
    rnaseq.resultConfigSnapshot = makeConfig();
    rnaseq.step = "results";

    clearCurrentDataset();

    expect(rnaseq.config.data_file).toBe("");
    expect(rnaseq.config.input.count_file).toBe("");
    expect(rnaseq.config.groups).toEqual({});
    expect(rnaseq.config.batch).toEqual({});
    expect(rnaseq.config.comparisons).toEqual([]);
    expect(rnaseq.config.sample_labels).toEqual({});
    expect(rnaseq.config.run_name).toBe("auto");
    expect(rnaseq.config.de.bcv).toBe(0.25);
    expect(rnaseq.config.output_dir).toBe("C:\\data\\results");
    expect(rnaseq.importData).toBeNull();
    expect(rnaseq.importSourcePath).toBe("");
    expect(rnaseq.hasResult).toBe(false);
    expect(rnaseq.deSummary).toEqual([]);
    expect(rnaseq.resultFiles).toEqual([]);
    expect(rnaseq.resultConfigSnapshot).toBeNull();
    expect(rnaseq.resultDir).toBe("");
    expect(rnaseq.step).toBe("import");
  });
});

describe("import", () => {
  it("defaults output_dir to the imported count file's parent folder and respects manual override", async () => {
    mocks.rnaseqImportCounts.mockResolvedValue(
      makeImportData({ sourceFile: "D:\\proj\\exp1\\counts.csv", dataFile: "C:\\cache\\norm.csv" }),
    );
    await importCounts("D:\\proj\\exp1\\counts.csv");
    expect(rnaseq.config.output_dir).toBe("D:\\proj\\exp1");
    expect(rnaseq.outputDirIsCustom).toBe(false);

    // Importing a second file while auto updates output_dir to the new file's folder
    mocks.rnaseqImportCounts.mockResolvedValue(
      makeImportData({ sourceFile: "D:\\proj\\exp2\\counts.csv", dataFile: "C:\\cache\\norm2.csv" }),
    );
    await importCounts("D:\\proj\\exp2\\counts.csv");
    expect(rnaseq.config.output_dir).toBe("D:\\proj\\exp2");

    // Manual override is preserved across subsequent imports
    mocks.pickOpenDir.mockResolvedValue("E:\\custom_results");
    await pickOutputDir();
    expect(rnaseq.config.output_dir).toBe("E:\\custom_results");
    expect(rnaseq.outputDirIsCustom).toBe(true);

    mocks.rnaseqImportCounts.mockResolvedValue(
      makeImportData({ sourceFile: "D:\\proj\\exp3\\counts.csv", dataFile: "C:\\cache\\norm3.csv" }),
    );
    await importCounts("D:\\proj\\exp3\\counts.csv");
    expect(rnaseq.config.output_dir).toBe("E:\\custom_results");

    // Resetting restores the current input file's parent folder
    resetOutputDirToInput();
    expect(rnaseq.config.output_dir).toBe("D:\\proj\\exp3");
    expect(rnaseq.outputDirIsCustom).toBe(false);
  });

  it("builds the ImportRequest from the input config and updates the state", async () => {
    const data = makeImportData({ matrixFormatApplied: "featurecounts" });
    mocks.rnaseqImportCounts.mockResolvedValue(data);
    const result = await importCounts("C:\\data\\raw.csv", "featurecounts");
    expect(result).toBe(data);
    expect(mocks.rnaseqImportCounts).toHaveBeenCalledWith({
      v: 1,
      path: "C:\\data\\raw.csv",
      matrixFormat: "featurecounts",
      geneCol: 1,
      dropEmptyGene: true,
      duplicateGenes: "sum",
      rounding: "round",
      writeNormalizedCsv: true,
    });
    expect(rnaseq.config.data_file).toBe("C:\\data\\norm.csv");
    expect(rnaseq.config.input.count_file).toBe("C:\\data\\norm.csv");
    expect(rnaseq.importSourcePath).toBe("C:\\data\\raw.csv");
    expect(rnaseq.matrixFormat).toBe("featurecounts");
    expect(rnaseq.importPhase).toBe("success");
  });

  it("lets the most recently requested import own the committed dataset", async () => {
    let finishFirst: ((data: ImportData) => void) | undefined;
    const first = makeImportData({ sourceFile: "C:\\data\\first.csv", dataFile: "C:\\cache\\first.csv" });
    const second = makeImportData({ sourceFile: "C:\\data\\second.csv", dataFile: "C:\\cache\\second.csv" });
    mocks.rnaseqImportCounts
      .mockImplementationOnce(() => new Promise((resolve) => { finishFirst = resolve; }))
      .mockResolvedValueOnce(second);

    const firstRequest = importCounts("C:\\data\\first.csv");
    const secondRequest = importCounts("C:\\data\\second.csv");
    await secondRequest;
    finishFirst?.(first);
    await expect(firstRequest).rejects.toBeInstanceOf(SupersededImportError);

    expect(rnaseq.importData).toBe(second);
    expect(rnaseq.importSourcePath).toBe("C:\\data\\second.csv");
    expect(rnaseq.config.data_file).toBe("C:\\cache\\second.csv");
  });

  it("exposes import warnings (display logic)", async () => {
    const data = makeImportData({ warnings: ["duplicate genes summed"] });
    mocks.rnaseqImportCounts.mockResolvedValue(data);
    await importCounts("C:\\data\\raw.csv");
    const { importWarnings } = await import("./state.svelte");
    expect(importWarnings()).toEqual(["duplicate genes summed"]);
  });

  it("fails with an error phase and keeps the previous import", async () => {
    mocks.rnaseqImportCounts.mockRejectedValue(new Error("bad file"));
    await expect(importCounts("C:\\data\\bad.csv")).rejects.toThrow("bad file");
    expect(rnaseq.importPhase).toBe("error");
    expect(rnaseq.importMessage).toBe("bad file");
    expect(rnaseq.importData).toBeNull();
    expect(rnaseq.config.data_file).toBe("");
  });
});

describe("groups editor transitions", () => {
  it("adds groups with non-colliding names", () => {
    const name = addGroup();
    expect(name).toBe("Group1");
    expect(rnaseq.config.groups.Group1).toEqual([]);
    rnaseq.config.groups = { Group2: ["s1"] };
    expect(addGroup()).toBe("Group3");
  });

  it("renames groups in order and syncs comparisons", () => {
    rnaseq.config.groups = { G1: ["s1"], G2: ["s2"] };
    rnaseq.config.comparisons = [{ name: "c", case: "G1", control: "G2", mode: "auto" }];
    renameGroup("G1", "  KO ");
    expect(Object.keys(rnaseq.config.groups)).toEqual(["KO", "G2"]);
    expect(rnaseq.config.comparisons[0]).toMatchObject({ case: "KO", control: "G2" });
  });

  it("rejects duplicate group names with a toast", () => {
    rnaseq.config.groups = { G1: ["s1"], G2: ["s2"] };
    renameGroup("G1", "G2");
    expect(rnaseq.config.groups.G1).toEqual(["s1"]);
    expect(lastToast()?.level).toBe("error");
  });

  it("removes a group and its comparisons", () => {
    rnaseq.config.groups = { G1: ["s1"], G2: ["s2"] };
    rnaseq.config.comparisons = [
      { name: "a", case: "G1", control: "G2", mode: "auto" },
      { name: "b", case: "G2", control: "G2", mode: "auto" },
    ];
    removeGroup("G1");
    expect(Object.keys(rnaseq.config.groups)).toEqual(["G2"]);
    expect(rnaseq.config.comparisons).toEqual([
      { name: "b", case: "G2", control: "G2", mode: "auto" },
    ]);
  });

  it("moves a sample between groups keeping single membership", () => {
    rnaseq.importData = makeImportData();
    rnaseq.config.groups = { G1: ["s1", "s2"], G2: [] };
    assignSample("s1", "G2");
    expect(rnaseq.config.groups.G1).toEqual(["s2"]);
    expect(rnaseq.config.groups.G2).toEqual(["s1"]);
    unassignSample("s1");
    expect(rnaseq.config.groups.G2).toEqual([]);
    expect(poolSamples()).toEqual(["s1"]);
  });

  it("ignores assignment to unknown groups", () => {
    rnaseq.config.groups = { G1: [] };
    assignSample("s1", "missing");
    expect(rnaseq.config.groups.G1).toEqual([]);
  });
});

describe("comparisons editor", () => {
  it("adds, auto-names and removes comparisons", () => {
    addComparison();
    expect(rnaseq.config.comparisons).toHaveLength(1);
    updateComparison(0, { case: "A" });
    updateComparison(0, { control: "B" });
    expect(rnaseq.config.comparisons[0]).toMatchObject({ name: "A_vs_B", case: "A", control: "B" });
    updateComparison(0, { name: "custom" });
    updateComparison(0, { control: "C" });
    expect(rnaseq.config.comparisons[0].name).toBe("custom");
    removeComparison(0);
    expect(rnaseq.config.comparisons).toHaveLength(0);
  });
});

describe("batch editor", () => {
  it("adds, renames and removes batches", () => {
    addBatch();
    addBatch();
    expect(Object.keys(rnaseq.config.batch)).toEqual(["Batch1", "Batch2"]);
    renameBatch("Batch1", "Day1");
    expect(Object.keys(rnaseq.config.batch)).toEqual(["Day1", "Batch2"]);
    removeBatch("Day1");
    expect(Object.keys(rnaseq.config.batch)).toEqual(["Batch2"]);
  });

  it("toggles exclusive sample membership, allows toggling off, and reports missing samples", () => {
    rnaseq.importData = makeImportData();
    rnaseq.importData.sampleCols = ["s1", "s2", "s3"];
    rnaseq.config.groups = { G1: ["s1", "s2", "s3"] };
    addBatch();
    toggleBatchSample("Batch1", "s1");
    toggleBatchSample("Batch1", "s2");
    expect(rnaseq.config.batch.Batch1).toEqual(["s1", "s2"]);
    addBatch();
    toggleBatchSample("Batch2", "s2");
    expect(rnaseq.config.batch.Batch1).toEqual(["s1"]);
    expect(rnaseq.config.batch.Batch2).toEqual(["s2"]);
    expect(missingBatchSamples()).toEqual(["s3"]);
    // Toggling an already-assigned sample removes it cleanly
    toggleBatchSample("Batch2", "s2");
    expect(rnaseq.config.batch.Batch2).toEqual([]);
    removeBatch("Batch1");
    removeBatch("Batch2");
    expect(missingBatchSamples()).toEqual([]);
  });
});

describe("run validation", () => {
  it("requires data, comparisons and complete batches (legacy order)", async () => {
    const { runValidationFailure } = await import("./state.svelte");
    expect(runValidationFailure(["de"])).toBe("rnaseq.errDataRequired");
    rnaseq.config.data_file = "C:\\data\\norm.csv";
    expect(runValidationFailure(["de"])).toBe("rnaseq.errComparisonsRequired");
    rnaseq.config.groups = { G1: ["s1"], G2: ["s2"] };
    rnaseq.config.comparisons = [{ name: "c", case: "G1", control: "G2", mode: "auto" }];
    expect(runValidationFailure(["de"])).toBeNull();
    rnaseq.config.batch = { B1: ["s1"] };
    expect(runValidationFailure(["de"])).toBe("rnaseq.errBatchIncomplete");
    expect(runValidationFailure(["heatmap"])).toBeNull();
  });

  it("blocks startRun and exposes the validation issue to the workbench", async () => {
    expect(await startRun(["de"])).toBe(false);
    expect(rnaseq.status).toBe("idle");
    expect(mocks.rnaseqRun).not.toHaveBeenCalled();
    expect(rnaseq.runIssueKey).toBe("rnaseq.errDataRequired");
    expect(lastToast()).toBeUndefined();
  });

  it("rejects LFC threshold testing when any comparison uses fixed BCV", async () => {
    const { runValidationFailure } = await import("./state.svelte");
    rnaseq.config.data_file = "C:\\data\\norm.csv";
    rnaseq.config.groups = { Control: ["c1", "c2"], Case: ["t1"] };
    rnaseq.config.comparisons = [
      { name: "Case_vs_Control", case: "Case", control: "Control", mode: "auto" },
    ];
    rnaseq.config.de.lfc_threshold_test = true;

    expect(runValidationFailure(["de"])).toBe("rnaseq.errLfcThresholdFixedBcv");

    rnaseq.config.groups = { Control: ["c1", "c2"], Case: ["t1", "t2"] };
    expect(runValidationFailure(["de"])).toBeNull();
  });
});

describe("run state machine", () => {
  it("reaches done, loads results and updates output naming", async () => {
    seedReadyState();
    rnaseq.config.output_dir = "C:\\out";
    const logs: LogLine[] = [];
    mocks.rnaseqRun.mockImplementation(
      async (_cfg: unknown, _steps: unknown, onLog: (line: LogLine) => void) => {
        onLog({ v: 1, tsMs: 1, level: "info", message: "engine started" });
        logs.push({ v: 1, tsMs: 1, level: "info", message: "engine started" });
        return makeResult();
      },
    );
    const runs: RunDirEntry[] = [
      { v: 1, path: "C:\\out\\run1", name: "run1", mtimeMs: 5, hasDe: true, hasParams: true },
    ];
    mocks.rnaseqListRuns.mockResolvedValue(runs);
    const files: ResultFileItem[] = [
      { v: 1, name: "volcano_G1_vs_G2.png", subdir: "plots", size: 10, mtimeMs: 1 },
    ];
    mocks.rnaseqListResultFiles.mockResolvedValue(files);
    const summary: DeSummaryRow[] = [
      {
        v: 1,
        comparison: "G1_vs_G2",
        case: "G1",
        control: "G2",
        nCase: 2,
        nControl: 2,
        path: "replicate",
        method: "DESeq2",
        genesTested: 100,
        padjCutoff: 0.05,
        log2fcCutoff: 1,
        up: 10,
        down: 5,
      },
    ];
    mocks.rnaseqReadDeSummary.mockResolvedValue(summary);

    await startRun(["de"]);
    await flush();
    expect(rnaseq.status).toBe("done");
    expect(rnaseq.logs).toHaveLength(1);
    expect(rnaseq.logs[0].message).toBe("engine started");
    expect(rnaseq.config.output_dir).toBe("C:\\out");
    // An auto name stays "auto"; the run itself got a timestamped folder.
    expect(rnaseq.config.run_name).toBe("auto");
    const sent = mocks.rnaseqRun.mock.calls.at(-1)?.[0] as { run_name: string };
    expect(sent.run_name).toMatch(/^run_\d{8}_\d{6}$/);
    expect(rnaseq.resultDir).toBe("C:\\out\\run1");
    expect(rnaseq.resultFiles).toEqual(files);
    expect(rnaseq.deSummary).toEqual(summary);
    expect(rnaseq.hasResult).toBe(true);
    expect(lastToast()?.level).toBe("success");
  });

  it("keeps the run locked while a successful result directory is loading", async () => {
    seedReadyState();
    rnaseq.config.output_dir = "C:\\out";
    mocks.rnaseqRun.mockResolvedValue(makeResult());
    mocks.rnaseqReadDeSummary.mockResolvedValue([]);
    let resolveFiles!: (files: ResultFileItem[]) => void;
    mocks.rnaseqListResultFiles.mockImplementation(
      () => new Promise((resolve) => { resolveFiles = resolve; }),
    );

    const firstRun = startRun(["de"]);
    await flush();
    await Promise.resolve();
    expect(rnaseq.status).toBe("running");
    expect(await startRun(["de"])).toBe(false);
    expect(mocks.rnaseqRun).toHaveBeenCalledTimes(1);

    resolveFiles([]);
    await firstRun;
    expect(rnaseq.status).toBe("done");
  });

  it("reuses active run folder for figure-only re-renders when run_name is auto and bumps resultRevision", async () => {
    seedReadyState();
    rnaseq.config.output_dir = "C:\\out";
    rnaseq.config.run_name = "auto";
    rnaseq.resultDir = "C:\\out\\run_20261209_190000";
    const beforeRev = rnaseq.resultRevision;
    mocks.rnaseqRun.mockResolvedValue({
      ...makeResult(),
      outputDir: "C:\\out\\run_20261209_190000",
      runName: "run_20261209_190000",
    });
    mocks.rnaseqListResultFiles.mockResolvedValue([
      { v: 1, name: "volcano_G1_vs_G2.png", subdir: "plots", size: 20, mtimeMs: 2 },
    ]);
    mocks.rnaseqReadDeSummary.mockResolvedValue([]);

    await startRun(["plots"]);
    await flush();
    const sent = mocks.rnaseqRun.mock.calls.at(-1)?.[0] as {
      output_dir: string;
      run_name: string;
    };
    expect(sent.output_dir).toBe("C:\\out");
    expect(sent.run_name).toBe("run_20261209_190000");
    // Config keeps "auto" so the next full DE run still gets a new timestamped folder.
    expect(rnaseq.config.run_name).toBe("auto");
    expect(rnaseq.resultRevision).toBe(beforeRev + 1);
  });

  it("marks failed when the engine errors", async () => {
    seedReadyState();
    mocks.rnaseqRun.mockRejectedValue(new Error("boom"));
    await startRun(["de"]);
    await flush();
    expect(rnaseq.status).toBe("failed");
    expect(rnaseq.logs[rnaseq.logs.length - 1].level).toBe("error");
    expect(lastToast()?.level).toBe("error");
  });

  it("marks cancelled from the terminal result", async () => {
    seedReadyState();
    mocks.rnaseqRun.mockResolvedValue({ ...makeResult(), status: "cancelled" });
    await startRun(["de"]);
    await flush();
    expect(rnaseq.status).toBe("cancelled");
    expect(lastToast()?.level).toBe("info");
  });

  it("cancels only the task id attached to the active RNA-seq run", async () => {
    seedReadyState();
    rnaseq.jobId = 31;
    await cancelRun();
    expect(mocks.rnaseqCancel).toHaveBeenCalledWith(31);
    rnaseq.jobId = null;
    mocks.tasksList.mockResolvedValue([makeTask(32, "queued"), makeTask(30, "running")]);
    await cancelRun();
    expect(mocks.rnaseqCancel).toHaveBeenCalledTimes(1);
    expect(rnaseq.jobId).toBeNull();
  });

  it("honors cancellation requested before the run task id is discovered", async () => {
    seedReadyState();
    let finishRun: ((result: RunResult) => void) | undefined;
    let releaseTasks: ((tasks: TaskRecord[]) => void) | undefined;
    let runLabel = "";
    mocks.rnaseqRun.mockImplementation((config: RnaSeqConfig) => {
      runLabel = `RNA-seq ${config.run_name}`;
      return new Promise((resolve) => { finishRun = resolve; });
    });
    mocks.tasksList.mockImplementationOnce(() => new Promise((resolve) => { releaseTasks = resolve; }));

    const running = startRun(["de"]);
    await flush();
    expect(rnaseq.jobId).toBeNull();
    await cancelRun();
    releaseTasks?.([{ ...makeTask(45, "running"), label: runLabel, createdAtMs: Date.now() }]);
    await flush();
    expect(mocks.rnaseqCancel).toHaveBeenCalledWith(45);
    finishRun?.({ ...makeResult(), status: "cancelled" });
    await running;
  });
});

describe("result directory loading", () => {
  it("unlocks results and plots after loading a historical run, then clears back to import", async () => {
    mocks.rnaseqListResultFiles.mockResolvedValue([
      { v: 1, name: "PCA_selected.png", subdir: "plots", size: 10, mtimeMs: 1 },
    ]);
    mocks.rnaseqReadDeSummary.mockResolvedValue([]);
    mocks.rnaseqLoadParams.mockResolvedValue(makeConfig());
    mocks.rnaseqMergeConfig.mockImplementation(async (patch: Record<string, unknown>) => {
      return { ...makeConfig(), ...patch } as RnaSeqConfig;
    });

    expect(rnaseq.hasResult).toBe(false);
    expect(goStep("results")).toBe(true);
    expect(await loadResultDir("C:\\out\\history_run")).toBe(true);
    expect(rnaseq.hasResult).toBe(true);
    expect(rnaseq.resultDir).toBe("C:\\out\\history_run");
    expect(goStep("results")).toBe(true);
    expect(goStep("plots")).toBe(true);
    expect(rnaseq.resultsTab).toBe("studio");

    clearCurrentDataset();
    expect(rnaseq.resultDir).toBe("");
    expect(rnaseq.hasResult).toBe(false);
    expect(rnaseq.step).toBe("import");
  });

  it("loads results, restores params with output naming forced", async () => {
    const files: ResultFileItem[] = [
      { v: 1, name: "a.png", subdir: "heatmap", size: 1, mtimeMs: 1 },
    ];
    mocks.rnaseqListResultFiles.mockResolvedValue(files);
    mocks.rnaseqReadDeSummary.mockResolvedValue([]);
    const params = { ...makeConfig(), steps: ["de"] };
    mocks.rnaseqLoadParams.mockResolvedValue(params);
    mocks.rnaseqMergeConfig.mockImplementation(async (patch: Record<string, unknown>) => {
      return { ...makeConfig(), ...patch } as RnaSeqConfig;
    });
    rnaseq.config.data_file = "C:\\data\\norm.csv";
    rnaseq.config.input.count_file = "C:\\data\\norm.csv";
    rnaseq.importData = makeImportData({ sampleCols: ["stale-a", "stale-b"] });
    rnaseq.importSourcePath = "C:\\data\\stale.csv";

    const ok = await loadResultDir("C:\\out\\run1\\");
    expect(ok).toBe(true);
    const patch = mocks.rnaseqMergeConfig.mock.calls[0][0] as Record<string, unknown>;
    expect(patch.output_dir).toBe("C:\\out");
    expect(patch.run_name).toBe("run1");
    expect(patch.steps).toBeUndefined();
    expect(rnaseq.config.output_dir).toBe("C:\\out");
    expect(rnaseq.config.run_name).toBe("run1");
    expect(rnaseq.hasResult).toBe(true);
    expect(rnaseq.resultConfigSnapshot?.run_name).toBe("run1");
    expect("steps" in (rnaseq.resultConfigSnapshot ?? {})).toBe(false);
    expect(rnaseq.importData).toBeNull();
    expect(rnaseq.importSourcePath).toBe("");
    expect(lastToast()?.level).toBe("success");
  });

  it("drops stale input design when params.json is missing", async () => {
    mocks.rnaseqListResultFiles.mockResolvedValue([
      { v: 1, name: "a.png", subdir: "heatmap", size: 1, mtimeMs: 1 },
    ]);
    mocks.rnaseqReadDeSummary.mockRejectedValue(new Error("missing"));
    mocks.rnaseqLoadParams.mockRejectedValue({ code: "notFound", message: "params missing" });
    rnaseq.config.run_name = "previous";
    rnaseq.config.data_file = "C:\\data\\old.csv";
    rnaseq.config.input.count_file = "C:\\data\\old.csv";
    rnaseq.config.groups = { OldControl: ["old-1"], OldCase: ["old-2"] };
    rnaseq.importData = makeImportData({ sampleCols: ["old-1", "old-2"] });
    const ok = await loadResultDir("C:\\out\\run1");
    expect(ok).toBe(true);
    expect(rnaseq.config.output_dir).toBe("C:\\out");
    expect(rnaseq.config.run_name).toBe("run1");
    expect(rnaseq.config.data_file).toBe("");
    expect(rnaseq.config.input.count_file).toBe("");
    expect(rnaseq.config.groups).toEqual({});
    expect(rnaseq.importData).toBeNull();
    expect(mocks.rnaseqMergeConfig).not.toHaveBeenCalled();
    expect(lastToast()?.level).toBe("info");
  });

  it("rejects directories without run results", async () => {
    mocks.rnaseqListResultFiles.mockResolvedValue([]);
    mocks.rnaseqReadDeSummary.mockRejectedValue(new Error("missing"));
    const ok = await loadResultDir("C:\\not-a-run");
    expect(ok).toBe(false);
    expect(rnaseq.resultDir).toBe("");
    expect(rnaseq.hasResult).toBe(false);
    expect(lastToast()?.level).toBe("error");
  });

  it("loads a recognized partial run without unlocking DE results", async () => {
    mocks.rnaseqListResultFiles.mockResolvedValue([]);
    mocks.rnaseqReadDeSummary.mockRejectedValue({ code: "notFound", message: "DE summary missing" });
    mocks.rnaseqListRuns.mockResolvedValue([{
      v: 1,
      name: "cancelled_run",
      path: "C:\\out\\cancelled_run",
      mtimeMs: 10,
      hasDe: false,
      hasParams: true,
    } satisfies RunDirEntry]);
    mocks.rnaseqLoadParams.mockRejectedValue({ code: "notFound", message: "params missing" });

    expect(await loadResultDir("C:\\out\\cancelled_run")).toBe(true);
    expect(rnaseq.resultDir).toBe("C:\\out\\cancelled_run");
    expect(rnaseq.hasResult).toBe(true);
    expect(rnaseq.deSummary).toEqual([]);
    expect(rnaseq.resultFiles).toEqual([]);
    expect(rnaseq.resultsTab).toBe("overview");
    expect(lastToast()?.level).toBe("info");
  });

  it("loads figures but reports damaged history params instead of treating them as missing", async () => {
    mocks.rnaseqListResultFiles.mockResolvedValue([
      { v: 1, name: "PCA.png", subdir: "plots", size: 1, mtimeMs: 1 },
    ]);
    mocks.rnaseqReadDeSummary.mockResolvedValue([]);
    mocks.rnaseqLoadParams.mockRejectedValue({
      code: "validation",
      message: "历史 RNA-seq 参数字段无效",
    });

    expect(await loadResultDir("C:\\out\\damaged_params")).toBe(true);
    expect(rnaseq.resultDir).toBe("C:\\out\\damaged_params");
    expect(rnaseq.hasResult).toBe(true);
    expect(rnaseq.resultConfigSnapshot).toBeNull();
    expect(lastToast()?.level).toBe("error");
    await exportMethodsMarkdown();
    expect(mocks.pickSaveFile).not.toHaveBeenCalled();
    expect(lastToast()?.message).toContain("无法安全导出");
    await exportReproducibleRScript();
    expect(mocks.pickSaveFile).not.toHaveBeenCalled();
  });

  it("does not let an older slow result-directory load replace the latest selection", async () => {
    let releaseFirst: ((files: ResultFileItem[]) => void) | undefined;
    mocks.rnaseqListResultFiles.mockImplementation((dir: string) =>
      dir.includes("runA")
        ? new Promise((resolve) => { releaseFirst = resolve; })
        : Promise.resolve([{ v: 1, name: "runB.png", subdir: "plots", size: 2, mtimeMs: 2 }]),
    );
    mocks.rnaseqReadDeSummary.mockResolvedValue([]);
    mocks.rnaseqLoadParams.mockRejectedValue({ code: "notFound", message: "params missing" });

    const firstLoad = loadResultDir("C:\\out\\runA");
    await flush();
    const secondLoaded = await loadResultDir("C:\\out\\runB");
    expect(secondLoaded).toBe(true);
    releaseFirst?.([{ v: 1, name: "runA.png", subdir: "plots", size: 1, mtimeMs: 1 }]);
    await firstLoad;

    expect(rnaseq.resultDir).toBe("C:\\out\\runB");
    expect(rnaseq.resultFiles[0]?.name).toBe("runB.png");
    expect(rnaseq.config.run_name).toBe("runB");
  });

  it.each(["params resolved", "params rejected"] as const)(
    "does not restore a historical run after clearing while %s",
    async (settle) => {
      mocks.rnaseqListResultFiles.mockResolvedValue([
        { v: 1, name: "history.png", subdir: "plots", size: 1, mtimeMs: 1 },
      ]);
      mocks.rnaseqReadDeSummary.mockResolvedValue([]);
      let finishParams: ((value: RnaSeqConfig) => void) | undefined;
      let rejectParams: ((reason: Error) => void) | undefined;
      mocks.rnaseqLoadParams.mockImplementationOnce(
        () => new Promise((resolve, reject) => {
          finishParams = resolve;
          rejectParams = reject;
        }),
      );
      mocks.rnaseqMergeConfig.mockImplementation(async (patch: Record<string, unknown>) => ({
        ...makeConfig(),
        ...patch,
      }) as RnaSeqConfig);

      const loading = loadResultDir("C:\\out\\history_run");
      await flush();
      clearCurrentDataset();
      if (settle === "params resolved") finishParams?.(makeConfig());
      else rejectParams?.(new Error("params unavailable"));

      expect(await loading).toBe(false);
      expect(rnaseq.resultDir).toBe("");
      expect(rnaseq.resultFiles).toEqual([]);
      expect(rnaseq.hasResult).toBe(false);
      expect(rnaseq.config.run_name).toBe("auto");
      expect(rnaseq.config.data_file).toBe("");
    },
  );

  it("preserves a history directory selected while a run is finishing", async () => {
    seedReadyState();
    let finishRun: ((result: RunResult) => void) | undefined;
    mocks.rnaseqRun.mockImplementation(
      () => new Promise((resolve) => { finishRun = resolve; }),
    );
    const running = startRun(["de"]);
    await flush();

    mocks.rnaseqListResultFiles.mockResolvedValue([
      { v: 1, name: "history.png", subdir: "plots", size: 1, mtimeMs: 1 },
    ]);
    mocks.rnaseqReadDeSummary.mockResolvedValue([]);
    mocks.rnaseqLoadParams.mockRejectedValue({ code: "notFound", message: "params missing" });
    expect(await loadResultDir("C:\\out\\history_run")).toBe(true);

    finishRun?.({ ...makeResult(), outputDir: "C:\\out\\new_run", runName: "new_run" });
    await running;
    expect(rnaseq.resultDir).toBe("C:\\out\\history_run");
    expect(rnaseq.config.run_name).toBe("history_run");
    expect(rnaseq.status).toBe("done");
  });

  it("preserves the current results when a picked directory is invalid", async () => {
    rnaseq.resultDir = "C:\\out\\good";
    rnaseq.hasResult = true;
    rnaseq.resultFiles = [{ v: 1, name: "good.png", subdir: "plots", size: 1, mtimeMs: 1 }];
    mocks.rnaseqListResultFiles.mockResolvedValue([]);
    mocks.rnaseqReadDeSummary.mockRejectedValue(new Error("not a run"));

    expect(await loadResultDir("C:\\out\\invalid")).toBe(false);
    expect(rnaseq.resultDir).toBe("C:\\out\\good");
    expect(rnaseq.resultFiles[0]?.name).toBe("good.png");
    expect(rnaseq.hasResult).toBe(true);
  });
});

describe("history request ownership", () => {
  it("records history failures instead of treating them as an empty folder", async () => {
    mocks.rnaseqListRuns.mockRejectedValue(new Error("permission denied"));
    await loadHistory();
    expect(rnaseq.history).toEqual([]);
    expect(rnaseq.historyPhase).toBe("error");
  });

  it("keeps the newest output-directory history and ignores stale errors", async () => {
    let rejectOld: ((error: Error) => void) | undefined;
    rnaseq.config.output_dir = "C:\\out\\A";
    mocks.rnaseqListRuns.mockImplementation((path: string) =>
      path.endsWith("\\A")
        ? new Promise((_, reject) => { rejectOld = reject; })
        : Promise.resolve([{
            v: 1,
            name: "runB",
            path: "C:\\out\\B\\runB",
            mtimeMs: 2,
            hasDe: true,
            hasParams: true,
          } satisfies RunDirEntry]),
    );

    const oldRequest = loadHistory();
    await flush();
    rnaseq.config.output_dir = "C:\\out\\B";
    await loadHistory();
    rejectOld?.(new Error("old directory failed"));
    await oldRequest;

    expect(rnaseq.history.map((entry) => entry.name)).toEqual(["runB"]);
    expect(rnaseq.historyPhase).toBe("success");
  });
});

describe("gene expression request ownership", () => {
  it("ignores a late same-gene response from the previous run", async () => {
    let releaseOld: ((value: { v: number; series: Array<{ gene: string; samples: Array<{ sample: string; group: string; count: number; cpm: number; log2Cpm: number }> }> }) => void) | undefined;
    const oldExpression = new Promise<{ v: number; series: Array<{ gene: string; samples: Array<{ sample: string; group: string; count: number; cpm: number; log2Cpm: number }> }> }>((resolve) => {
      releaseOld = resolve;
    });
    const currentExpression = {
      v: 1,
      series: [{ gene: "TP53", samples: [{ sample: "new_sample", group: "Case", count: 12, cpm: 12, log2Cpm: 3.7 }] }],
    };
    mocks.rnaseqReadGeneExpression.mockReturnValueOnce(oldExpression).mockResolvedValueOnce(currentExpression);

    rnaseq.resultDir = "C:\\out\\old_run";
    const oldRequest = inspectGeneExpression("TP53");
    rnaseq.resultDir = "C:\\out\\new_run";
    const newRequest = inspectGeneExpression("TP53");
    await newRequest;

    releaseOld?.({
      v: 1,
      series: [{ gene: "TP53", samples: [{ sample: "old_sample", group: "Control", count: 2, cpm: 2, log2Cpm: 1 }] }],
    });
    await oldRequest;

    expect(rnaseq.geneExpr).toEqual(currentExpression);
    expect(rnaseq.geneExprPhase).toBe("success");
  });
});

describe("config IO", () => {
  it("saves the config JSON without runtime steps", async () => {
    mocks.pickSaveFile.mockResolvedValue("C:\\cfg\\rnaseq_config.json");
    rnaseq.config = makeConfig();
    rnaseq.config.steps = ["de"];
    await saveConfigToDialog();
    expect(mocks.writeTextFileAt).toHaveBeenCalledTimes(1);
    const [path, text] = mocks.writeTextFileAt.mock.calls[0] as [string, string];
    expect(path).toBe("C:\\cfg\\rnaseq_config.json");
    const parsed = JSON.parse(text) as Record<string, unknown>;
    expect(parsed.steps).toBeUndefined();
    expect(parsed.run_name).toBe("auto");
    expect(lastToast()?.level).toBe("success");
  });

  it("loads a config JSON, merges and re-imports the data file", async () => {
    mocks.pickOpenFile.mockResolvedValue("C:\\cfg\\rnaseq_config.json");
    mocks.readTextFileAt.mockResolvedValue(
      JSON.stringify({ run_name: "loaded", data_file: "C:\\data\\raw.csv" }),
    );
    mocks.rnaseqMergeConfig.mockImplementation(async (patch: Record<string, unknown>) => {
      return { ...makeConfig(), ...patch } as RnaSeqConfig;
    });
    mocks.rnaseqImportCounts.mockResolvedValue(makeImportData());
    await loadConfigFromDialog();
    expect(rnaseq.config.run_name).toBe("loaded");
    expect(rnaseq.config.data_file).toBe("C:\\data\\norm.csv");
    expect(rnaseq.configReady).toBe(false); // config IO never fakes defaults
    expect(lastToast()?.level).toBe("success");
  });

  it("keeps the current dataset and config when the config data file fails to import", async () => {
    mocks.pickOpenFile.mockResolvedValue("C:\\cfg\\rnaseq_config.json");
    mocks.readTextFileAt.mockResolvedValue(JSON.stringify({ data_file: "C:\\data\\gone.csv" }));
    mocks.rnaseqMergeConfig.mockImplementation(async (patch: Record<string, unknown>) => {
      return { ...makeConfig(), ...patch } as RnaSeqConfig;
    });
    mocks.rnaseqImportCounts.mockRejectedValue(new Error("missing file"));
    const previousConfig = makeConfig();
    previousConfig.run_name = "previous";
    rnaseq.config = previousConfig;
    rnaseq.importData = makeImportData({ sampleCols: ["old-a", "old-b"] });
    rnaseq.importSourcePath = "C:\\data\\old.csv";
    rnaseq.config.data_file = "C:\\data\\old-normalized.csv";

    await loadConfigFromDialog();

    expect(rnaseq.config).toBe(previousConfig);
    expect(rnaseq.config.run_name).toBe("previous");
    expect(rnaseq.importData?.sampleCols).toEqual(["old-a", "old-b"]);
    expect(rnaseq.importSourcePath).toBe("C:\\data\\old.csv");
    expect(rnaseq.config.data_file).toBe("C:\\data\\old-normalized.csv");
    expect(rnaseq.importPhase).toBe("error");
    expect(lastToast()?.level).toBe("error");
  });

  it("clears stale samples and results when loading a config without a counts file", async () => {
    mocks.pickOpenFile.mockResolvedValue("C:\\cfg\\design_only.json");
    mocks.readTextFileAt.mockResolvedValue(JSON.stringify({ run_name: "design-only" }));
    mocks.rnaseqMergeConfig.mockImplementation(async () => ({
      ...makeConfig(),
      run_name: "design-only",
      groups: { Control: ["s1"], Case: ["s2"] },
    }));
    rnaseq.importData = makeImportData();
    rnaseq.importSourcePath = "C:\\data\\old.csv";
    rnaseq.config.data_file = "C:\\data\\old-normalized.csv";
    rnaseq.resultDir = "C:\\out\\old-run";
    rnaseq.hasResult = true;
    rnaseq.resultFiles = [{ v: 1, name: "old.png", subdir: "plots", size: 1, mtimeMs: 1 }];

    await loadConfigFromDialog();

    expect(rnaseq.config.run_name).toBe("design-only");
    expect(rnaseq.config.groups).toEqual({});
    expect(rnaseq.importData).toBeNull();
    expect(rnaseq.importSourcePath).toBe("");
    expect(rnaseq.resultDir).toBe("");
    expect(rnaseq.hasResult).toBe(false);
    expect(rnaseq.resultFiles).toEqual([]);
  });

  it("does not let a pending config import overwrite a newer counts import", async () => {
    mocks.pickOpenFile.mockResolvedValue("C:\\cfg\\pending.json");
    mocks.readTextFileAt.mockResolvedValue(JSON.stringify({ data_file: "C:\\data\\configured.csv" }));
    mocks.rnaseqMergeConfig.mockImplementation(async (patch: Record<string, unknown>) => ({
      ...makeConfig(),
      ...patch,
      run_name: "configured",
    }));
    let finishConfigImport: ((data: ImportData) => void) | undefined;
    const configuredData = makeImportData({
      sourceFile: "C:\\data\\configured.csv",
      dataFile: "C:\\cache\\configured.csv",
    });
    const latestData = makeImportData({
      sourceFile: "D:\\data\\latest.csv",
      dataFile: "D:\\cache\\latest.csv",
    });
    mocks.rnaseqImportCounts
      .mockImplementationOnce(() => new Promise((resolve) => { finishConfigImport = resolve; }))
      .mockResolvedValueOnce(latestData);

    const configLoad = loadConfigFromDialog();
    await flush();
    await importCounts("D:\\data\\latest.csv");
    finishConfigImport?.(configuredData);
    await configLoad;

    expect(rnaseq.config.run_name).toBe("auto");
    expect(rnaseq.importData).toBe(latestData);
    expect(rnaseq.config.data_file).toBe("D:\\cache\\latest.csv");
    expect(rnaseq.importSourcePath).toBe("D:\\data\\latest.csv");
  });

  it("does not cancel a counts import when the selected config cannot be read", async () => {
    let finishCountsImport: ((data: ImportData) => void) | undefined;
    const importedData = makeImportData({
      sourceFile: "D:\\data\\current.csv",
      dataFile: "D:\\cache\\current.csv",
    });
    mocks.rnaseqImportCounts.mockImplementation(
      () => new Promise((resolve) => { finishCountsImport = resolve; }),
    );
    const countsImport = importCounts("D:\\data\\current.csv");
    mocks.pickOpenFile.mockResolvedValue("C:\\cfg\\unreadable.json");
    mocks.readTextFileAt.mockRejectedValue(new Error("permission denied"));

    await loadConfigFromDialog();
    finishCountsImport?.(importedData);
    await countsImport;

    expect(rnaseq.importData).toBe(importedData);
    expect(rnaseq.importPhase).toBe("success");
    expect(rnaseq.config.data_file).toBe("D:\\cache\\current.csv");
  });
});

describe("step gating", () => {
  it("keeps results reachable while gating design and plots until data is available", () => {
    expect(goStep("design")).toBe(false);
    expect(goStep("results")).toBe(true);
    expect(rnaseq.step).toBe("results");
    expect(goStep("plots")).toBe(false);
    expect(lastToast()).toBeUndefined();
    rnaseq.config.data_file = "C:\\data\\norm.csv";
    expect(goStep("design")).toBe(true);
    expect(rnaseq.step).toBe("design");
    expect(goStep("results")).toBe(true);
  });

  it("allows pre-configuring plots as soon as a data file is imported", () => {
    rnaseq.config.data_file = "C:\\data\\norm.csv";
    expect(goStep("plots")).toBe(true);
    expect(rnaseq.step).toBe("results");
    expect(rnaseq.resultsTab).toBe("studio");
  });

  it("keeps the figure studio selected when its background refresh finishes", async () => {
    rnaseq.resultDir = "C:\\out\\run1";
    rnaseq.hasResult = true;
    let finishList: ((files: ResultFileItem[]) => void) | undefined;
    mocks.rnaseqListResultFiles.mockImplementationOnce(
      () => new Promise((resolve) => { finishList = resolve; }),
    );
    mocks.rnaseqReadDeSummary.mockResolvedValue([]);

    expect(goStep("plots")).toBe(true);
    expect(rnaseq.resultsTab).toBe("studio");
    finishList?.([]);
    await flush();

    expect(rnaseq.resultsTab).toBe("studio");
  });

  it("keeps design navigation consistent with in-memory imported data", () => {
    rnaseq.importData = makeImportData();
    rnaseq.config.data_file = "";
    expect(goStep("design")).toBe(true);
    expect(rnaseq.step).toBe("design");
  });

  it("requires count-type acknowledgement before designing with fractional counts", () => {
    rnaseq.importData = makeImportData({
      warnings: ["检测到大量非整数值。TPM、FPKM 或 log 转换矩阵不能用于差异分析。"],
    });
    rnaseq.config.data_file = "C:\\data\\counts.csv";

    expect(canGoStep("design")).toBe(false);
    expect(goStep("design")).toBe(false);

    rnaseq.countRoundingAcknowledged = true;
    expect(canGoStep("design")).toBe(true);
    expect(goStep("design")).toBe(true);
  });

  it("rechecks count-type acknowledgement at the differential run boundary", async () => {
    seedReadyState();
    rnaseq.importData = makeImportData({
      warnings: ["检测到大量非整数值。TPM、FPKM 或 log 转换矩阵不能用于差异分析。"],
    });

    expect(runValidationFailure(["de"])).toBe("rnaseq.countRoundingAcknowledgementRequired");
    expect(await startRun(["de"])).toBe(false);
    expect(rnaseq.status).toBe("idle");

    rnaseq.countRoundingAcknowledged = true;
    expect(runValidationFailure(["de"])).toBeNull();
  });

  it("blocks differential analysis and design navigation while a replacement import is pending", async () => {
    seedReadyState();
    rnaseq.importPhase = "running";

    expect(canGoStep("design")).toBe(false);
    expect(goStep("design")).toBe(false);
    expect(runValidationFailure(["de"])).toBe("rnaseq.importInProgress");
    expect(await startRun(["de"])).toBe(false);
    expect(rnaseq.status).toBe("idle");
  });
});

describe("enrichment request isolation", () => {
  it("ignores a local enrichment response after switching runs", async () => {
    rnaseq.resultDir = "C:\\out\\runA";
    enrichrState.localComparison = "A_vs_B";
    let resolveRun!: (value: unknown) => void;
    mocks.rnaseqLocalEnrichRun.mockImplementation(
      () => new Promise((resolve) => { resolveRun = resolve; }),
    );

    const oldRun = runLocalEnrichment();
    rnaseq.resultDir = "C:\\out\\runB";
    await syncEnrichmentForRunDir(rnaseq.resultDir);
    resolveRun({ status: "done", terms: [] });
    await oldRun;

    expect(enrichrState.localResult).toBeNull();
    expect(enrichrState.localStatus).toBe("idle");
  });

  it("ignores an online enrichment response after switching runs", async () => {
    rnaseq.resultDir = "C:\\out\\runA";
    enrichrState.clusters = [{
      id: "cluster-id",
      name: "cluster",
      source: "custom",
      genes: ["TP53"],
      description: null,
      userListId: null,
      shortId: null,
    }];
    let resolveRun!: (value: unknown) => void;
    mocks.rnaseqEnrichrRun.mockImplementation(
      () => new Promise((resolve) => { resolveRun = resolve; }),
    );

    const oldRun = runEnrichmentAnalysis();
    rnaseq.resultDir = "C:\\out\\runB";
    await syncEnrichmentForRunDir(rnaseq.resultDir);
    resolveRun({ status: "done", maxTermsPerLibrary: 10 });
    await oldRun;

    expect(enrichrState.result).toBeNull();
    expect(enrichrState.status).toBe("idle");
  });

  it("ignores an online response after switching Enrichr portals", async () => {
    rnaseq.resultDir = "C:\\out\\runA";
    enrichrState.clusters = [{
      id: "cluster-id", name: "cluster", source: "custom", genes: ["TP53"],
      description: null, userListId: null, shortId: null,
    }];
    let resolveRun!: (value: unknown) => void;
    mocks.rnaseqEnrichrRun.mockImplementation(
      () => new Promise((resolve) => { resolveRun = resolve; }),
    );
    mocks.rnaseqEnrichrLibraries.mockResolvedValue({ libraries: [], categories: [] });

    const oldRun = runEnrichmentAnalysis();
    await setEnrichrPortal("fly_enrichr");
    resolveRun({ status: "done", maxTermsPerLibrary: 10 });
    await oldRun;

    expect(enrichrState.portal).toBe("fly_enrichr");
    expect(enrichrState.result).toBeNull();
    expect(enrichrState.status).toBe("idle");
  });

  it("ignores DE cluster extraction after switching result directories", async () => {
    rnaseq.resultDir = "C:\\out\\runA";
    let resolveExtraction!: (value: unknown) => void;
    mocks.rnaseqEnrichrExtractDeClusters.mockImplementation(
      () => new Promise((resolve) => { resolveExtraction = resolve; }),
    );

    const oldExtraction = extractClustersFromActiveRun();
    rnaseq.resultDir = "C:\\out\\runB";
    await syncEnrichmentForRunDir(rnaseq.resultDir);
    resolveExtraction({ clusters: [{ id: "old", name: "old", genes: [] }], backgroundGenes: [] });
    await oldExtraction;

    expect(enrichrState.clusters).toEqual([]);
  });

  it("ignores an R enrichment plot response after switching result directories", async () => {
    rnaseq.resultDir = "C:\\out\\runA";
    enrichrState.result = { savedDir: "C:\\out\\runA\\enrichment", clusters: [] } as never;
    let resolvePlot!: (value: unknown) => void;
    mocks.rnaseqEnrichrPlotR.mockImplementation(
      () => new Promise((resolve) => { resolvePlot = resolve; }),
    );

    const oldPlot = exportPublicationPlotViaR();
    rnaseq.resultDir = "C:\\out\\runB";
    await syncEnrichmentForRunDir(rnaseq.resultDir);
    resolvePlot({ status: "done", files: ["old.pdf"] });
    await oldPlot;

    expect(enrichrState.rPlotFiles).toEqual([]);
    expect(enrichrState.rPlotPhase).toBe("idle");
  });

  it("keeps the newest gene map response when requests finish out of order", async () => {
    let resolveFirst!: (value: unknown) => void;
    let resolveSecond!: (value: unknown) => void;
    mocks.rnaseqEnrichrGenemap
      .mockImplementationOnce(() => new Promise((resolve) => { resolveFirst = resolve; }))
      .mockImplementationOnce(() => new Promise((resolve) => { resolveSecond = resolve; }));

    const first = lookupGenemap("GENE_A");
    const second = lookupGenemap("GENE_B");
    const latestResult = { gene: "GENE_B" };
    resolveSecond(latestResult);
    await second;
    resolveFirst({ gene: "GENE_A" });
    await first;

    expect(enrichrState.genemapGene).toBe("GENE_B");
    expect(enrichrState.genemapResult).toEqual(latestResult);
  });

  it("does not apply an old library catalog after switching portals", async () => {
    enrichrState.portal = "enrichr";
    let resolveFirst!: (value: unknown) => void;
    let resolveSecond!: (value: unknown) => void;
    mocks.rnaseqEnrichrLibraries
      .mockImplementationOnce(() => new Promise((resolve) => { resolveFirst = resolve; }))
      .mockImplementationOnce(() => new Promise((resolve) => { resolveSecond = resolve; }));

    const first = loadEnrichrCatalog();
    enrichrState.portal = "fly_enrichr";
    const second = loadEnrichrCatalog();
    const latestCatalog = { libraries: [{ libraryName: "latest" }], categories: [] };
    resolveSecond(latestCatalog);
    await second;
    resolveFirst({ libraries: [{ libraryName: "stale" }], categories: [] });
    await first;

    expect(enrichrState.catalog).toEqual(latestCatalog);
  });

  it("does not let an older forced sync overwrite a newer sync for the same run", async () => {
    let resolveFirst!: (value: unknown) => void;
    let resolveSecond!: (value: unknown) => void;
    mocks.rnaseqEnrichrLoadLatest
      .mockImplementationOnce(() => new Promise((resolve) => { resolveFirst = resolve; }))
      .mockImplementationOnce(() => new Promise((resolve) => { resolveSecond = resolve; }));

    const first = syncEnrichmentForRunDir("C:\\out\\runA");
    const second = syncEnrichmentForRunDir("C:\\out\\runA", true);
    const latestResult = { sourceLabel: "latest" };
    resolveSecond(latestResult);
    await second;
    resolveFirst({ sourceLabel: "stale" });
    await first;

    expect(enrichrState.result).toEqual(latestResult);
  });
});

describe("historical provenance config", () => {
  it("loads complete prepared params when old provenance has only effective R config", async () => {
    const fullConfig = makeConfig();
    fullConfig.groups = { Control: ["s1", "s2"], Treatment: ["s3", "s4"] };
    fullConfig.data_file = "C:\\data\\counts.csv";
    fullConfig.run_name = "run1";
    fullConfig.batch = {};
    rnaseq.resultDir = "C:\\out\\run1";
    rnaseq.deSummary = [];
    mocks.readTextFileAt.mockImplementation(async (path: string) => {
      if (path.endsWith("sessionInfo.txt")) throw new Error("missing session info");
      if (path.endsWith("latest.json")) return JSON.stringify({ revision: "analysis_legacy" });
      if (path.endsWith("analysis.json")) {
        return JSON.stringify({ config: { groups: { Control: ["s1", "s2"] }, input: {} } });
      }
      throw new Error("unexpected path");
    });
    mocks.rnaseqLoadParams.mockResolvedValue(fullConfig);
    mocks.rnaseqMergeConfig.mockResolvedValue(fullConfig);
    mocks.pickSaveFile.mockResolvedValue("C:\\out\\methods.md");
    mocks.writeTextFileAt.mockResolvedValue(undefined);

    await expect(exportMethodsMarkdown()).resolves.toBeUndefined();

    expect(mocks.rnaseqLoadParams).toHaveBeenCalledWith("C:\\out\\run1");
    expect(mocks.rnaseqMergeConfig).toHaveBeenCalled();
    expect(mocks.writeTextFileAt).toHaveBeenCalledWith("C:\\out\\methods.md", expect.stringContaining("Control (n=2)"));
  });

  it("merges a partial provenance config even when it has run identity fields", async () => {
    const partialConfig = {
      data_file: "C:\\data\\counts.csv",
      run_name: "run1",
      groups: { Control: ["s1", "s2"], Treatment: ["s3", "s4"] },
      input: {},
    };
    const fullConfig = makeConfig();
    fullConfig.groups = partialConfig.groups;
    fullConfig.data_file = partialConfig.data_file;
    fullConfig.run_name = partialConfig.run_name;
    rnaseq.resultDir = "C:\\out\\run1";
    mocks.readTextFileAt.mockImplementation(async (path: string) => {
      if (path.endsWith("sessionInfo.txt")) throw new Error("missing session info");
      if (path.endsWith("latest.json")) return JSON.stringify({ revision: "analysis_partial" });
      if (path.endsWith("analysis.json")) return JSON.stringify({ config: partialConfig });
      throw new Error("unexpected path");
    });
    mocks.rnaseqMergeConfig.mockResolvedValue(fullConfig);
    mocks.pickSaveFile.mockResolvedValue("C:\\out\\methods.md");
    mocks.writeTextFileAt.mockResolvedValue(undefined);

    await expect(exportMethodsMarkdown()).resolves.toBeUndefined();

    expect(mocks.rnaseqLoadParams).not.toHaveBeenCalled();
    expect(mocks.rnaseqMergeConfig).toHaveBeenCalledWith(partialConfig);
    expect(mocks.writeTextFileAt).toHaveBeenCalledWith(
      "C:\\out\\methods.md",
      expect.stringContaining("Control (n=2)"),
    );
  });

  it("shows a visible error when the Methods save dialog fails", async () => {
    mocks.pickSaveFile.mockRejectedValue(new Error("dialog unavailable"));

    await expect(exportMethodsMarkdown()).resolves.toBeUndefined();

    expect(mocks.writeTextFileAt).not.toHaveBeenCalled();
    expect(lastToast()?.level).toBe("error");
    expect(lastToast()?.message).toContain("dialog unavailable");
  });
});

describe("R package installation", () => {
  it("installs missing packages and re-checks dependencies", async () => {
    mocks.rCheckDependencies
      .mockResolvedValueOnce({ v: 1, rscriptFound: true, missing: [], error: null })
      .mockResolvedValueOnce({ v: 1, rscriptFound: true, missing: [], error: null });
    mocks.rInstallPackages.mockResolvedValue(9);
    await installMissingPackages();
    expect(rnaseq.installPhase).toBe("success");
    expect(rnaseq.installJobId).toBe(9);
    expect(mocks.rInstallPackages).toHaveBeenCalledTimes(1);
  });

  it("surfaces install failures", async () => {
    mocks.rInstallPackages.mockRejectedValue(new Error("offline"));
    await installMissingPackages();
    expect(rnaseq.installPhase).toBe("error");
    expect(lastToast()?.level).toBe("error");
  });
});

describe("sample workbench quick grouping & batch rename actions", () => {
  it("creates a group directly with selected samples and supports individual single-replicate grouping", () => {
    rnaseq.importData = makeImportData({ sampleCols: ["iPSC_01", "CX2_7", "CX2_3"] });
    const created = createGroupWithSamples("hiRPE", ["CX2_7", "CX2_3"]);
    expect(created).toBe("hiRPE");
    expect(rnaseq.config.groups["hiRPE"]).toEqual(["CX2_7", "CX2_3"]);

    applySampleLabels({ iPSC_01: "hiPSC", CX2_7: "hiRPE D28", CX2_3: "CX2_3" });
    expect(rnaseq.config.sample_labels).toEqual({ iPSC_01: "hiPSC", CX2_7: "hiRPE D28" });

    const count = createIndividualGroups(["iPSC_01", "CX2_7"]);
    expect(count).toBe(2);
    expect(rnaseq.config.groups["hiPSC"]).toEqual(["iPSC_01"]);
    expect(rnaseq.config.groups["hiRPE D28"]).toEqual(["CX2_7"]);
    expect(rnaseq.config.groups["hiRPE"]).toEqual(["CX2_3"]);

    clearSampleLabels(["iPSC_01"]);
    expect(rnaseq.config.sample_labels).toEqual({ CX2_7: "hiRPE D28" });
  });

  it("reorders groups and samples via drag-and-drop helpers preserving order", () => {
    rnaseq.config.groups = { A: ["a1", "a2", "a3"], B: ["b1"], C: ["c1"] };
    reorderGroup("C", "A", "before");
    expect(Object.keys(rnaseq.config.groups)).toEqual(["C", "A", "B"]);
    reorderGroup("C", "B", "after");
    expect(Object.keys(rnaseq.config.groups)).toEqual(["A", "B", "C"]);

    reorderSampleInGroup("A", "a3", "a1");
    expect(rnaseq.config.groups["A"]).toEqual(["a3", "a1", "a2"]);
  });
});
