import { confirmPlotSamplesIndependent, plotData } from "./plot-data.svelte.js";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { CalcResult } from "../../lib/contracts/generated/qpcr/CalcResult.js";
import type { SheetSnapshot } from "../../lib/contracts/generated/qpcr/SheetSnapshot.js";
import type { TaskRecord } from "../../lib/contracts/generated/task/TaskRecord.js";
import type { LogLine } from "../../lib/contracts/generated/task/LogLine.js";
import { app, setLanguage } from "../../app/state.svelte";
import {
  DEFAULT_PLOT_CONFIG,
  GENE_CLUSTER_PRESET,
  buildPlotConfig,
  makeBarDraft,
  makeHeatmapDraft,
  parentFolder,
  safeNumber,
} from "./plot-config.js";
import {
  baseName,
  applyGroupRenamesToWorkbook,
  cancelPlot,
  clearWorkbook,
  joinPath,
  loadWorkbook,
  methodLabelKey,
  plotConfigForSource,
  qpcr,
  runCalculate,
  runPlot,
  runTransform,
  validateCalcForm,
} from "./state.svelte";

const mocks = vi.hoisted(() => ({
  settingsLoad: vi.fn(),
  settingsSave: vi.fn(),
  tasksCancel: vi.fn(),
  tasksList: vi.fn(),
  listDir: vi.fn(),
  qpcrCalculate: vi.fn(),
  qpcrInjectCharts: vi.fn(),
  qpcrPlotRun: vi.fn(),
  qpcrTransform: vi.fn(),
  readFileBytes: vi.fn(),
  workerApplyPatch: vi.fn(),
  workerExtractSheet: vi.fn(),
  workerOpenWorkbook: vi.fn(),
  workerReloadWorkbook: vi.fn(),
  workerCommitWorkbook: vi.fn(),
  workerCloseWorkbook: vi.fn(),
  workerRenameGroups: vi.fn(),
  replaceFileBytes: vi.fn(),
}));

vi.mock("../../app/tauri.js", () => ({
  call: vi.fn(),
  openPath: vi.fn(),
  setAlwaysOnTop: vi.fn().mockResolvedValue(undefined),
  settingsLoad: mocks.settingsLoad,
  settingsSave: mocks.settingsSave,
  tasksCancel: mocks.tasksCancel,
  tasksList: mocks.tasksList,
  settingsMigrateLegacy: vi.fn(),
}));

vi.mock("./client.js", () => ({
  QPCR_WIRE_VERSION: 1,
  listDir: mocks.listDir,
  qpcrCalculate: mocks.qpcrCalculate,
  qpcrInjectCharts: mocks.qpcrInjectCharts,
  qpcrPlotRun: mocks.qpcrPlotRun,
  qpcrTransform: mocks.qpcrTransform,
  readFileBytes: mocks.readFileBytes,
  workerApplyPatch: mocks.workerApplyPatch,
  workerExtractSheet: mocks.workerExtractSheet,
  workerOpenWorkbook: mocks.workerOpenWorkbook,
  workerReloadWorkbook: mocks.workerReloadWorkbook,
  workerCommitWorkbook: mocks.workerCommitWorkbook,
  workerCloseWorkbook: mocks.workerCloseWorkbook,
  workerRenameGroups: mocks.workerRenameGroups,
  replaceFileBytes: mocks.replaceFileBytes,
}));

function resetState(): void {
  plotData.calculation = null;
  plotData.alternate = null;
  plotData.active = "calculation";
  plotData.loading = false;
  plotData.calculationLoading = false;
  plotData.error = "";
  qpcr.loadPhase = "idle";
  qpcr.loadMessage = "";
  qpcr.filePath = "";
  qpcr.fileName = "";
  qpcr.workbookHandle = null;
  qpcr.sheetNames = [];
  qpcr.selectedSheet = "";
  qpcr.transformPhase = "idle";
  qpcr.transformMessage = "";
  qpcr.geneNames = [];
  qpcr.groups = [];
  qpcr.groupReplicates = [];
  qpcr.groupRenames = {};
  qpcr.groupRenamePhase = "idle";
  qpcr.groupRenameMessage = "";
  qpcr.repeatMode = "fixed";
  qpcr.repeatCount = 2;
  qpcr.refGene = "";
  qpcr.calcMethod = "ref-normalized";
  qpcr.controlGroup = "";
  qpcr.selectNum = 0;
  qpcr.outlierSd = 0;
  qpcr.calcPhase = "idle";
  qpcr.calcMessage = "";
  qpcr.geneSheetNames = [];
  qpcr.chartSeries = [];
  qpcr.chartInjectPhase = "idle";
  qpcr.chartInjectMessage = "";
  qpcr.chartColor = "#3C9FDF";
  qpcr.plotKind = "bar";
  qpcr.plotBarDraft = makeBarDraft();
  qpcr.plotHeatDraft = makeHeatmapDraft();
  qpcr.plotOutputDir = "";
  qpcr.plotSheetName = "";
  qpcr.installMissing = true;
  qpcr.plotPhase = "idle";
  qpcr.plotMessage = "";
  qpcr.plotLogs = [];
  qpcr.plotResult = null;
  qpcr.jobId = null;
  app.toasts.splice(0, app.toasts.length);
  for (const mock of Object.values(mocks)) mock.mockReset();
}

async function flush(times = 3): Promise<void> {
  for (let i = 0; i < times; i += 1) await Promise.resolve();
}

function lastToast(): { level: string; message: string } | undefined {
  return app.toasts[app.toasts.length - 1];
}

beforeEach(() => {
  resetState();
});

describe("validateCalcForm (legacy parity)", () => {
  const valid = {
    repeatCount: 3,
    refGene: "Gapdh",
    method: "ref-normalized",
    controlGroup: "",
    selectNum: 0,
    outlierSd: 0,
  } as const;

  it("accepts a valid form", () => {
    expect(validateCalcForm({ ...valid })).toBeNull();
  });

  it("rejects replicate counts below 1", () => {
    expect(validateCalcForm({ ...valid, repeatCount: 0 })?.key).toBe(
      "qpcr.errRepeatCount",
    );
    expect(validateCalcForm({ ...valid, repeatCount: 2.5 })?.key).toBe(
      "qpcr.errRepeatCount",
    );
  });

  it("requires a reference gene", () => {
    expect(validateCalcForm({ ...valid, refGene: " " })?.key).toBe("qpcr.errRefGene");
  });

  it("requires a control group for control-relative", () => {
    expect(
      validateCalcForm({ ...valid, method: "control-relative", controlGroup: "" })?.key,
    ).toBe("qpcr.errControlRequired");
    expect(
      validateCalcForm({
        ...valid,
        method: "control-relative",
        controlGroup: "Control",
      }),
    ).toBeNull();
  });

  it("enforces the best-replicate range (0 = off, ≥ 2)", () => {
    expect(validateCalcForm({ ...valid, selectNum: 1 })?.key).toBe(
      "qpcr.errSelectNumRange",
    );
    expect(validateCalcForm({ ...valid, selectNum: 2 })).toBeNull();
    expect(validateCalcForm({ ...valid, selectNum: 4 })?.key).toBe(
      "qpcr.errSelectNumTooLarge",
    );
    const tooLarge = validateCalcForm({ ...valid, selectNum: 4 });
    expect(tooLarge?.values).toEqual({ selectNum: 4, repeatCount: 3 });
  });

  it("enforces the outlier threshold range (0 = off, > 0)", () => {
    expect(validateCalcForm({ ...valid, outlierSd: -1 })?.key).toBe("qpcr.errOutlierSd");
    expect(validateCalcForm({ ...valid, outlierSd: 1.5 })).toBeNull();
  });

  it("blocks best-replicates and outlier removal together (mutual exclusion)", () => {
    const failure = validateCalcForm({ ...valid, selectNum: 2, outlierSd: 2 });
    expect(failure?.key).toBe("qpcr.errMutualExclusion");
  });

  it("allows mixed replicate mode without fixed repeatCount and validates selectNum against maxRepeatCount", () => {
    expect(
      validateCalcForm({
        ...valid,
        repeatMode: "mixed",
        repeatCount: 0,
        maxRepeatCount: 4,
      }),
    ).toBeNull();
    expect(
      validateCalcForm({
        ...valid,
        repeatMode: "mixed",
        repeatCount: 1,
        maxRepeatCount: 4,
        selectNum: 5,
      }),
    ).toEqual({
      key: "qpcr.errSelectNumTooLarge",
      values: { selectNum: 5, repeatCount: 4 },
    });
  });
});

describe("plot config defaults (Rust QpcrPlotRunConfig Default mirror)", () => {
  it("mirrors the Rust Default field-for-field", () => {
    expect(DEFAULT_PLOT_CONFIG).toEqual({
      filePath: "",
      sheetName: "",
      outputDir: "",
      outputPrefix: "qpcr-barplot",
      kind: "bar",
      format: "png",
      width: 5,
      height: 4,
      dpi: 300,
      gene: "ALL",
      barFill: "#0000ff",
      barBorder: "black",
      barBorderWidth: 0.3,
      barWidth: 0,
      errorWidth: 0.5,
      errorCap: 0.15,
      errorColor: "#111827",
      showRawPoints: false,
      showXTick: false,
      xAngle: 45,
      xHjust: 1,
      xVjust: 1,
      tickLength: 3,
      axisWidth: 0.5,
      titleSize: 26,
      yLabelSize: 15,
      yTickSize: 13,
      xTickSize: 9,
      titleVjust: 1,
      baseSize: 11,
      xLabel: "",
      yLabel: "Relative expression",
      wrapPlus: false,
      scientificNotation: true,
      autoSize: false,
      batchMode: false,
      enableStats: true,
      showStats: true,
      sigMode: "vs_first",
      controlGroup: "",
      statTest: "auto",
      pAdjustMethod: "holm",
      labelStyle: "p.signif",
      showNs: true,
      sigFile: "statistical_analysis_summary.csv",
      bracketWidth: 0.35,
      bracketTextSize: 6,
      bracketLabelGap: 0.18,
      bracketStep: 0.12,
      customPairs: [],
      heatmapScale: "row",
      heatmapPalette: "blue-white-red",
      exportPng: true,
      exportPdf: false,
      pngDpi: 300,
      pdfWidth: 7,
      pdfHeight: 6,
      pngWidth: 4,
      pngHeight: 2,
      heatmapClusterRows: false,
      heatmapClusterCols: false,
      showCellValues: false,
      cellTextSize: 3.2,
      cellTextBold: true,
      zlim: 2,
      heatmapTitle: "",
      legendTitle: "Z-score",
      legendPosition: "right",
      showRowNames: true,
      showColNames: true,
      rowLabelItalic: true,
      axisTitleSize: 11,
      tileBorder: "#FFFFFF",
      tileBorderWidth: 0.25,
      useGeneClusters: false,
      geneClusters: {},
      installMissing: true,
    });
  });

  it("bar draft uses the standard journal dimensions and a hex border", () => {
    const draft = makeBarDraft();
    expect(draft.barBorder).toBe("#000000");
    expect(draft.barFill).toBe("#0000FF");
    expect(draft.errorColor).toBe("#000000");
    expect(draft.outputPrefix).toBe("qpcr-barplot");
    expect(draft.kind).toBe("bar");
    expect(draft.width * 25.4).toBeCloseTo(76);
    expect(draft.height * 25.4).toBeCloseTo(102);
    expect(draft.enableStats).toBe(false);
    expect(draft.showStats).toBe(false);
    expect(draft.barOptions?.referenceItalic).toBe(true);
    expect(draft.barOptions?.bracketGap).toBe(0.05);
    expect(draft.bracketLabelGap).toBe(0.18);
    expect(draft.barOptions?.xLabelGap).toBe(6);
  });

  it("uses the calculation reference in the default Y-axis title", () => {
    const source = {
      data: { sheet: "Summary_All_Genes", sheets: ["Summary_All_Genes"], rows: [] },
      path: "D:/data/run.xlsx",
      kind: "calculation" as const,
      reference: "Gapdh",
      normalization: "ref-normalized" as const,
    };
    const config = plotConfigForSource(makeBarDraft(), source);
    expect(config.yLabel).toBe("Normalized to Gapdh");
    expect(config.referenceGene).toBe("Gapdh");
    expect(config.barOptions?.referenceItalic).toBe(true);
  });

  it("does not assume a reference gene for an uploaded summary table", () => {
    const source = {
      data: { sheet: "Expression", sheets: ["Expression"], rows: [] },
      path: "D:/data/expression.xlsx",
      kind: "file" as const,
    };
    const config = plotConfigForSource({ ...makeBarDraft(), yLabel: "Normalized to TBP" }, source);
    expect(config.yLabel).toBe("Relative expression");
  });

  it("keeps group inference off until Repeat independence is confirmed", () => {
    const source = {
      data: { sheet: "Expression", sheets: ["Expression"], rows: [] },
      path: "D:/data/summary.csv",
      kind: "file" as const,
    };
    plotData.alternate = source;
    plotData.active = "alternate";
    expect(plotConfigForSource(makeBarDraft(), source).enableStats).toBe(false);
    confirmPlotSamplesIndependent(true);
    expect(plotConfigForSource(makeBarDraft(), source).enableStats).toBe(true);
    confirmPlotSamplesIndependent(false);
    expect(plotConfigForSource(makeBarDraft(), source).enableStats).toBe(false);
  });

  it("heatmap draft overrides the tab-specific values", () => {
    const draft = makeHeatmapDraft();
    expect(draft.kind).toBe("heatmap");
    expect(draft.outputPrefix).toBe("qpcr-heatmap");
    expect(draft.width).toBe(7);
    expect(draft.height).toBe(6);
    expect(draft.baseSize).toBe(10);
    expect(draft.heatmapScale).toBe("row");
    expect(draft.zlim).toBe(2);
    expect(draft.pngWidth).toBe(4);
    expect(draft.pngHeight).toBe(2);
  });

  it("buildPlotConfig injects plumbing without touching the draft", () => {
    const draft = makeBarDraft();
    const config = buildPlotConfig({
      draft,
      filePath: "D:/data/run.xlsx",
      sheetName: "Summary_All_Genes",
      outputDir: "D:/data/out",
      installMissing: false,
      fallbackControlGroup: "Control",
    });
    expect(config.filePath).toBe("D:/data/run.xlsx");
    expect(config.sheetName).toBe("Summary_All_Genes");
    expect(config.outputDir).toBe("D:/data/out");
    expect(config.installMissing).toBe(false);
    expect(config.controlGroup).toBe("Control");
    expect(config.geneClusters).toEqual(GENE_CLUSTER_PRESET);
    // The draft itself is untouched.
    expect(draft.filePath).toBe("");
    expect(draft.geneClusters).toEqual({});
  });

  it("keeps a draft-provided control group", () => {
    const draft = { ...makeBarDraft(), controlGroup: "Treatment" };
    const config = buildPlotConfig({
      draft,
      filePath: "f.xlsx",
      sheetName: "s",
      outputDir: "o",
      installMissing: true,
      fallbackControlGroup: "Control",
    });
    expect(config.controlGroup).toBe("Treatment");
  });
});

describe("path helpers", () => {
  it("parentFolder mirrors the legacy behavior", () => {
    expect(parentFolder("D:/a/b/run.xlsx")).toBe("D:/a/b");
    expect(parentFolder("D:\\a\\b\\run.xlsx")).toBe("D:\\a\\b");
    expect(parentFolder("C:/run.xlsx")).toBe("C:/");
    expect(parentFolder("run.xlsx")).toBe("");
  });

  it("joinPath keeps the platform separator", () => {
    expect(joinPath("D:/a/b", "run.xlsx")).toBe("D:/a/b/run.xlsx");
    expect(joinPath("D:\\a\\b", "run.xlsx")).toBe("D:\\a\\b\\run.xlsx");
    expect(joinPath("D:/a/b/", "run.xlsx")).toBe("D:/a/b/run.xlsx");
  });

  it("safeNumber falls back on junk", () => {
    expect(safeNumber("4.5", 1)).toBe(4.5);
    expect(safeNumber("junk", 1)).toBe(1);
    expect(safeNumber(NaN, 2)).toBe(2);
  });

  it("baseName strips directories", () => {
    expect(baseName("D:/a/b/run file.xlsx")).toBe("run file.xlsx");
    expect(baseName("D:\\a\\b\\run.xlsx")).toBe("run.xlsx");
  });
});

describe("loadWorkbook", () => {
  it("reads bytes, lists sheets and pre-detects Transformed Data", async () => {
    mocks.workerOpenWorkbook.mockResolvedValue({
      handle: 5,
      sheetNames: ["Sheet1", "Transformed Data"],
    });
    const snapshot: SheetSnapshot = {
      name: "Transformed Data",
      columnCount: 3,
      rowCount: 2,
      rows: [
        {
          row: 1,
          cells: [
            { col: 1, value: { t: "text", v: "Sample" }, yellowFill: false },
            { col: 2, value: { t: "text", v: "Group_Name" }, yellowFill: false },
            { col: 3, value: { t: "text", v: "Gapdh" }, yellowFill: false },
          ],
        },
        {
          row: 2,
          cells: [
            { col: 1, value: { t: "text", v: "S1" }, yellowFill: false },
            { col: 2, value: { t: "text", v: "Control" }, yellowFill: false },
            { col: 3, value: { t: "num", v: 1 }, yellowFill: false },
          ],
        },
      ],
    };
    mocks.workerExtractSheet.mockResolvedValue({ snapshot });

    await loadWorkbook("D:/data/run file.xlsx");
    await flush();

    expect(qpcr.loadPhase).toBe("success");
    expect(qpcr.filePath).toBe("D:/data/run file.xlsx");
    expect(qpcr.fileName).toBe("run file.xlsx");
    expect(mocks.workerOpenWorkbook).toHaveBeenCalledWith("D:/data/run file.xlsx");
    expect(mocks.workerExtractSheet).toHaveBeenCalledWith(5, "Transformed Data");
    expect(qpcr.workbookHandle).toBe(5);
    expect(qpcr.selectedSheet).toBe("Sheet1");
    expect(qpcr.geneNames).toEqual(["Gapdh"]);
    expect(qpcr.groups).toEqual(["Control"]);
    expect(qpcr.plotOutputDir).toBe("D:/data");
    // No Summary_All_Genes yet: falls back to the first sheet.
    expect(qpcr.plotSheetName).toBe("Sheet1");
  });

  it("clearWorkbook resets the page state", () => {
    qpcr.filePath = "f.xlsx";
    qpcr.workbookHandle = 3;
    qpcr.sheetNames = ["Sheet1"];
    clearWorkbook();
    expect(mocks.workerCloseWorkbook).toHaveBeenCalledWith(3);
    expect(qpcr.workbookHandle).toBeNull();
    expect(qpcr.sheetNames).toEqual([]);
    expect(qpcr.loadPhase).toBe("idle");
  });
});

describe("runTransform", () => {
  it("extracts → transforms → renders the patch → saves → commits", async () => {
    qpcr.filePath = "D:/data/run.xlsx";
    const patched = new ArrayBuffer(16);
    qpcr.workbookHandle = 1;
    qpcr.selectedSheet = "Sheet1";
    qpcr.sheetNames = ["Sheet1"];
    mocks.workerExtractSheet.mockResolvedValue({ snapshot: { name: "Sheet1" } });
    mocks.qpcrTransform.mockResolvedValue({
      v: 1,
      patch: { v: 1, removeSheets: [], upsertSheets: [] },
      geneNames: ["Gapdh"],
      groups: ["Control"],
    });
    mocks.workerApplyPatch.mockResolvedValue({
      bytes: patched,
      sheetNames: ["Sheet1", "Transformed Data"],
    });
    const revision = qpcr.workbookRevision;

    await runTransform();
    await flush();

    expect(mocks.workerExtractSheet).toHaveBeenCalledWith(1, "Sheet1");
    expect(mocks.workerApplyPatch).toHaveBeenCalledWith(1, { v: 1, removeSheets: [], upsertSheets: [] });
    expect(mocks.replaceFileBytes).toHaveBeenCalledWith("D:/data/run.xlsx", patched);
    expect(mocks.workerCommitWorkbook).toHaveBeenCalledWith(1, patched);
    expect(qpcr.workbookRevision).toBe(revision + 1);
    expect(qpcr.sheetNames).toEqual(["Sheet1", "Transformed Data"]);
    expect(qpcr.geneNames).toEqual(["Gapdh"]);
    expect(qpcr.groups).toEqual(["Control"]);
    expect(qpcr.transformPhase).toBe("success");
    expect(qpcr.plotSheetName).toBe("Sheet1");
  });

  it("keeps the committed workbook when saving fails (file open in Excel)", async () => {
    qpcr.filePath = "D:/data/run.xlsx";
    qpcr.workbookHandle = 1;
    qpcr.selectedSheet = "Sheet1";
    qpcr.sheetNames = ["Sheet1"];
    mocks.workerExtractSheet.mockResolvedValue({ snapshot: { name: "Sheet1" } });
    mocks.qpcrTransform.mockResolvedValue({
      v: 1,
      patch: { v: 1, removeSheets: [], upsertSheets: [] },
      geneNames: ["Gapdh"],
      groups: ["Control"],
    });
    mocks.workerApplyPatch.mockResolvedValue({ bytes: new ArrayBuffer(4), sheetNames: ["Sheet1", "Transformed Data"] });
    mocks.replaceFileBytes.mockRejectedValue(new Error("locked"));
    const revision = qpcr.workbookRevision;

    await runTransform();
    await flush();

    expect(mocks.workerCommitWorkbook).not.toHaveBeenCalled();
    expect(qpcr.workbookRevision).toBe(revision);
    expect(qpcr.sheetNames).toEqual(["Sheet1"]);
    expect(qpcr.transformPhase).toBe("error");
    mocks.replaceFileBytes.mockReset();
  });

  it("reports Rust validation errors in the step banner", async () => {
    setLanguage("en");
    qpcr.filePath = "f.xlsx";
    qpcr.workbookHandle = 1;
    qpcr.selectedSheet = "Sheet1";
    mocks.workerExtractSheet.mockResolvedValue({ snapshot: {} });
    mocks.qpcrTransform.mockRejectedValue(
      new Error("未找到 Cq/Ct 列"),
    );

    await runTransform();
    await flush();

    expect(qpcr.transformPhase).toBe("error");
    expect(qpcr.transformMessage).toBe("Cq/Ct column was not found");
    expect(lastToast()?.level).toBe("error");
    setLanguage("zh");
  });
});

describe("runCalculate", () => {
  function makeCalcResult(): CalcResult {
    return {
      v: 1,
      patch: { v: 1, removeSheets: ["__NON_PROTECTED__"], upsertSheets: [] },
      geneSheetNames: ["Summary_All_Genes", "Gapdh"],
      methodNote: "Reference-normalized",
      chartSeries: [
        {
          geneName: "Gapdh",
          refGene: "Gapdh",
          points: [
            { name: "Control", avg: 1, stdev: 0.1 },
            { name: "Treatment", avg: 2, stdev: 0.2 },
          ],
          groupCol: 1,
          dataStartRow: 2,
          dataRowCount: 2,
        },
      ],
    };
  }

  function primeTransformed(): void {
    qpcr.filePath = "D:/data/run.xlsx";
    qpcr.workbookHandle = 1;
    qpcr.sheetNames = ["Sheet1", "Transformed Data"];
    qpcr.geneNames = ["Gapdh"];
    qpcr.groups = ["Control", "Treatment"];
    qpcr.refGene = "Gapdh";
  }

  it("blocks the run with the mutual-exclusion message", async () => {
    primeTransformed();
    qpcr.selectNum = 2;
    qpcr.outlierSd = 2;

    await runCalculate();
    await flush();

    expect(qpcr.calcPhase).toBe("error");
    expect(qpcr.calcMessage).toBe(
      "择优重复数与离群值剔除不能同时启用，请只选一种",
    );
    expect(mocks.qpcrCalculate).not.toHaveBeenCalled();
  });

  it("requires a control group for control-relative", async () => {
    primeTransformed();
    qpcr.calcMethod = "control-relative";
    qpcr.controlGroup = "";

    await runCalculate();
    await flush();

    expect(qpcr.calcPhase).toBe("error");
    expect(mocks.qpcrCalculate).not.toHaveBeenCalled();
  });

  it("runs → applies → saves → injects charts with the settings color", async () => {
    primeTransformed();
    const patched = new ArrayBuffer(16);
    mocks.workerExtractSheet.mockResolvedValue({
      snapshot: { name: "Transformed Data", columnCount: 0, rowCount: 0, rows: [] },
    });
    mocks.qpcrCalculate.mockResolvedValue(makeCalcResult());
    mocks.workerApplyPatch.mockResolvedValue({
      bytes: patched,
      sheetNames: ["Transformed Data", "Summary_All_Genes", "Gapdh"],
    });
    mocks.qpcrInjectCharts.mockResolvedValue(true);
    mocks.workerReloadWorkbook.mockResolvedValue({ sheetNames: [] });
    qpcr.chartColor = "#2F6FED";

    await runCalculate();
    await flush();

    expect(mocks.qpcrCalculate).toHaveBeenCalledWith(
      expect.objectContaining({
        v: 1,
        repeatCount: 2,
        refGene: "Gapdh",
        options: {
          method: "ref-normalized",
          controlGroup: "",
          selectNum: 0,
          outlierSd: 0,
          repeatMode: "fixed",
        },
        withChartsSheet: true,
      }),
    );
    expect(mocks.replaceFileBytes).toHaveBeenCalledWith("D:/data/run.xlsx", patched);
    expect(mocks.workerCommitWorkbook).toHaveBeenCalledWith(1, patched);
    // The chart injection rewrote the file in Rust: the worker re-reads it.
    expect(mocks.workerReloadWorkbook).toHaveBeenCalledWith(1);
    expect(qpcr.calcPhase).toBe("success");
    expect(qpcr.geneSheetNames).toEqual(["Summary_All_Genes", "Gapdh"]);
    expect(qpcr.chartInjectPhase).toBe("success");
    expect(mocks.qpcrInjectCharts).toHaveBeenCalledWith(
      expect.objectContaining({
        v: 1,
        filePath: "D:/data/run.xlsx",
        repeatCount: 2,
        colorHex: "#2F6FED",
        method: "ref-normalized",
      }),
    );
    // Prefer the summary sheet for plotting.
    expect(qpcr.plotSheetName).toBe("Summary_All_Genes");
  });

  it("passes selectNum / outlierSd / control group through", async () => {
    primeTransformed();
    qpcr.calcMethod = "control-relative";
    qpcr.controlGroup = "Treatment";
    qpcr.selectNum = 2;
    qpcr.outlierSd = 0;
    const result = makeCalcResult();
    result.chartSeries = [];
    mocks.workerExtractSheet.mockResolvedValue({
      snapshot: { name: "Transformed Data", columnCount: 0, rowCount: 0, rows: [] },
    });
    mocks.qpcrCalculate.mockResolvedValue(result);
    mocks.workerApplyPatch.mockResolvedValue({
      bytes: new ArrayBuffer(4),
      sheetNames: qpcr.sheetNames,
    });

    await runCalculate();
    await flush();

    expect(mocks.qpcrCalculate).toHaveBeenCalledWith(
      expect.objectContaining({
        options: {
          method: "control-relative",
          controlGroup: "Treatment",
          selectNum: 2,
          outlierSd: 0,
          repeatMode: "fixed",
        },
      }),
    );
    // No series → no chart injection.
    expect(mocks.qpcrInjectCharts).not.toHaveBeenCalled();
    expect(qpcr.chartInjectPhase).toBe("idle");
  });

  it("writes drafted group renames to Excel only when applied, then calculates with saved labels", async () => {
    primeTransformed();
    qpcr.filePath = "D:/data/run.xlsx";
    qpcr.groups = ["G1", "G2"];
    qpcr.groupRenames = { G1: "Condition A", G2: "Condition A" };
    const renamedWorkbook = new ArrayBuffer(9);
    const snapshot: SheetSnapshot = {
      name: "Transformed Data",
      columnCount: 3,
      rowCount: 3,
      rows: [
        { row: 1, cells: [] },
        { row: 2, cells: [{ col: 2, value: { t: "text", v: "G1" }, yellowFill: false }] },
        { row: 3, cells: [{ col: 2, value: { t: "text", v: "G2" }, yellowFill: false }] },
      ],
    };
    mocks.workerRenameGroups.mockResolvedValue({
      bytes: renamedWorkbook,
      sheetNames: ["Transformed Data"],
    });
    mocks.replaceFileBytes.mockResolvedValue(undefined);

    await applyGroupRenamesToWorkbook();

    expect(mocks.workerRenameGroups).toHaveBeenCalledWith(
      1, "Transformed Data", { G1: "Condition A", G2: "Condition A" },
    );
    expect(mocks.replaceFileBytes).toHaveBeenCalledWith("D:/data/run.xlsx", renamedWorkbook);
    expect(mocks.workerCommitWorkbook).toHaveBeenCalledWith(1, renamedWorkbook);
    expect(qpcr.groups).toEqual(["Condition A"]);
    expect(qpcr.groupRenames).toEqual({});
    expect(qpcr.groupRenamePhase).toBe("success");

    const savedSnapshot: SheetSnapshot = {
      ...snapshot,
      rows: snapshot.rows.map((row) => ({
        ...row,
        cells: row.cells.map((cell) =>
          cell.col === 2 && cell.value.t === "text"
            ? { ...cell, value: { t: "text", v: "Condition A" } }
            : cell,
        ),
      })),
    };
    mocks.workerExtractSheet.mockResolvedValue({ snapshot: savedSnapshot });
    const result = makeCalcResult();
    result.chartSeries = [];
    mocks.qpcrCalculate.mockResolvedValue(result);
    mocks.workerApplyPatch.mockResolvedValue({
      bytes: new ArrayBuffer(11),
      sheetNames: ["Transformed Data", "Summary_All_Genes"],
    });

    await runCalculate();

    expect(mocks.qpcrCalculate).toHaveBeenCalledWith(
      expect.objectContaining({
        source: expect.objectContaining({
          rows: expect.arrayContaining([
            expect.objectContaining({ cells: expect.arrayContaining([
              expect.objectContaining({ col: 2, value: { t: "text", v: "Condition A" } }),
            ]) }),
          ]),
        }),
      }),
    );
  });

  it("blocks calculation while group label edits are still drafts", async () => {
    primeTransformed();
    qpcr.groups = ["G1", "G2"];
    qpcr.groupRenames = { G1: "Condition A" };

    await runCalculate();

    expect(qpcr.calcPhase).toBe("error");
    expect(qpcr.calcMessage).toBe("有尚未应用的组名修改。先在转换步骤点击“应用到 Excel”，再开始计算。");
    expect(mocks.qpcrCalculate).not.toHaveBeenCalled();
  });

  it("reports a missing Transformed Data sheet", async () => {
    qpcr.filePath = "f.xlsx";
    qpcr.workbookHandle = 1;
    qpcr.sheetNames = ["Sheet1"];
    qpcr.geneNames = ["Gapdh"];
    qpcr.refGene = "Gapdh";

    await runCalculate();
    await flush();

    expect(qpcr.calcPhase).toBe("error");
    expect(qpcr.calcMessage).toBe("请先转换数据");
  });

  it("passes repeatMode=mixed and detected max repeatCount to calculate and chart injection", async () => {
    primeTransformed();
    qpcr.repeatMode = "mixed";
    qpcr.repeatCount = 1;
    const mixedSnapshot: SheetSnapshot = {
      name: "Transformed Data",
      columnCount: 4,
      rowCount: 7,
      rows: [
        { row: 1, cells: [{ col: 1, value: { t: "text", v: "Num" }, yellowFill: false }, { col: 2, value: { t: "text", v: "Group" }, yellowFill: false }] },
        { row: 2, cells: [{ col: 1, value: { t: "num", v: 1 }, yellowFill: false }, { col: 2, value: { t: "text", v: "Control" }, yellowFill: false }] },
        { row: 3, cells: [{ col: 1, value: { t: "num", v: 2 }, yellowFill: false }, { col: 2, value: { t: "text", v: "Control" }, yellowFill: false }] },
        { row: 4, cells: [{ col: 1, value: { t: "num", v: 3 }, yellowFill: false }, { col: 2, value: { t: "text", v: "Treatment" }, yellowFill: false }] },
        { row: 5, cells: [{ col: 1, value: { t: "num", v: 4 }, yellowFill: false }, { col: 2, value: { t: "text", v: "Treatment" }, yellowFill: false }] },
        { row: 6, cells: [{ col: 1, value: { t: "num", v: 5 }, yellowFill: false }, { col: 2, value: { t: "text", v: "Treatment" }, yellowFill: false }] },
        { row: 7, cells: [{ col: 1, value: { t: "num", v: 6 }, yellowFill: false }, { col: 2, value: { t: "text", v: "Treatment" }, yellowFill: false }] },
      ],
    };
    mocks.workerExtractSheet.mockResolvedValue({ snapshot: mixedSnapshot });
    mocks.qpcrCalculate.mockResolvedValue(makeCalcResult());
    mocks.workerApplyPatch.mockResolvedValue({
      bytes: new ArrayBuffer(8),
      sheetNames: ["Transformed Data", "Summary_All_Genes", "Gapdh"],
    });
    mocks.qpcrInjectCharts.mockResolvedValue(true);
    mocks.workerReloadWorkbook.mockResolvedValue({ sheetNames: [] });

    await runCalculate();
    await flush();

    expect(mocks.qpcrCalculate).toHaveBeenCalledWith(
      expect.objectContaining({
        repeatCount: 4,
        options: expect.objectContaining({
          repeatMode: "mixed",
        }),
      }),
    );
    expect(mocks.qpcrInjectCharts).toHaveBeenCalledWith(
      expect.objectContaining({
        repeatCount: 4,
      }),
    );
    expect(qpcr.groupReplicates).toEqual([
      { group: "Control", count: 2 },
      { group: "Treatment", count: 4 },
    ]);
  });

  it("forwards summaryChartSeries as summarySeries to chart injection when present", async () => {
    primeTransformed();
    qpcr.selectNum = 2;
    const result = makeCalcResult();
    result.summaryChartSeries = [
      {
        geneName: "Gapdh",
        refGene: "Gapdh",
        points: [
          { name: "Control", avg: 1, stdev: 0.02 },
          { name: "Treatment", avg: 2, stdev: 0.04 },
        ],
        groupCol: 2,
        dataStartRow: 2,
        dataRowCount: 2,
        sourceSheet: "Summary_Best_Replicates",
        avgCol: 5,
        stdevCol: 6,
      },
    ];
    mocks.workerExtractSheet.mockResolvedValue({
      snapshot: { name: "Transformed Data", columnCount: 0, rowCount: 0, rows: [] },
    });
    mocks.qpcrCalculate.mockResolvedValue(result);
    mocks.workerApplyPatch.mockResolvedValue({
      bytes: new ArrayBuffer(8),
      sheetNames: ["Transformed Data", "Summary_All_Genes", "Charts_All_Genes", "Gapdh", "Summary_Best_Replicates"],
    });
    mocks.qpcrInjectCharts.mockResolvedValue(true);
    mocks.workerReloadWorkbook.mockResolvedValue({ sheetNames: [] });

    await runCalculate();
    await flush();

    expect(mocks.qpcrInjectCharts).toHaveBeenCalledWith(
      expect.objectContaining({
        series: result.chartSeries,
        summarySeries: result.summaryChartSeries,
      }),
    );
  });
});

describe("runPlot + cancelPlot", () => {
  function primeFile(): void {
    qpcr.filePath = "D:/data/run.xlsx";
    qpcr.fileName = "run.xlsx";
    qpcr.workbookHandle = 1;
    qpcr.sheetNames = ["Summary_All_Genes"];
    qpcr.plotSheetName = "Summary_All_Genes";
    qpcr.plotOutputDir = "D:/data";
  }

  it("runs the plot with the active draft and reports success", async () => {
    primeFile();
    mocks.qpcrPlotRun.mockImplementation(
      (_config: unknown, onLog: (line: LogLine) => void) => {
        onLog({ v: 1, tsMs: 1, level: "info", message: "plotting" });
        return Promise.resolve({
          v: 1,
          ok: true,
          outputDir: "D:/data",
          files: ["out.png"],
          statisticsFile: "D:/data/statistical_analysis_summary.csv",
          error: null,
          cancelled: false,
        });
      },
    );

    await runPlot();
    await flush();

    expect(qpcr.plotPhase).toBe("success");
    expect(qpcr.plotLogs.length).toBe(2); // preparing + R log line
    expect(qpcr.plotResult?.statisticsFile).toBe(
      "D:/data/statistical_analysis_summary.csv",
    );
    const config = mocks.qpcrPlotRun.mock.calls[0][0];
    expect(config).toEqual(
      expect.objectContaining({
        filePath: "D:/data/run.xlsx",
        sheetName: "Summary_All_Genes",
        outputDir: "D:/data",
        kind: "bar",
        installMissing: true,
        outputPrefix: "qpcr-barplot",
      }),
    );
  });

  it("exports the selected gene directly from an expression file", async () => {
    const rows = [{ gene: "GENE_A", group: "Control", average: 1, stdev: 0.1, repeats: [] }];
    plotData.alternate = { data: { sheet: "", sheets: [], rows }, path: "D:/data/summary.csv", kind: "file" };
    plotData.active = "alternate";
    qpcr.plotOutputDir = "D:/data";
    mocks.qpcrPlotRun.mockResolvedValue({
      v: 1, ok: true, outputDir: "D:/data/qpcr-plots-qa", files: [],
      statisticsFile: "D:/data/qpcr-plots-qa/statistical_report.xlsx", error: null, cancelled: false,
    });
    try {
      await runPlot("GENE_A");
      expect(mocks.qpcrPlotRun).toHaveBeenCalledWith(expect.objectContaining({
        filePath: "D:/data/summary.csv",
        expression: expect.objectContaining({ rows }),
        singleGene: "GENE_A",
      }), expect.any(Function));
      expect(qpcr.plotPhase).toBe("success");
    } finally {
      plotData.alternate = null;
      plotData.active = "calculation";
    }
  });

  it("marks cancelled when the runner reports QPCR_PLOT_CANCELLED", async () => {
    primeFile();
    mocks.qpcrPlotRun.mockResolvedValue({
      v: 1,
      ok: false,
      outputDir: null,
      files: [],
      statisticsFile: null,
      error: "QPCR_PLOT_CANCELLED",
      cancelled: true,
    });

    await runPlot();
    await flush();

    expect(qpcr.plotPhase).toBe("cancelled");
    expect(qpcr.plotMessage).toBe("已取消");
  });

  it("expands batch subfolders (legacy behavior)", async () => {
    primeFile();
    qpcr.plotBarDraft = { ...makeBarDraft(), batchMode: true };
    mocks.listDir.mockImplementation((path: string) => {
      if (path === "D:/data") {
        return Promise.resolve([
          { name: "batch-1", isDir: true },
          { name: "loose.xlsx", isDir: false },
        ]);
      }
      if (path === "D:/data/batch-1") {
        return Promise.resolve([{ name: "run.xlsx", isDir: false }]);
      }
      return Promise.resolve([]);
    });
    mocks.qpcrPlotRun.mockResolvedValue({
      v: 1,
      ok: true,
      outputDir: "D:/data/batch-1",
      files: [],
      statisticsFile: null,
      error: null,
      cancelled: false,
    });

    await runPlot();
    await flush();

    expect(mocks.qpcrPlotRun).toHaveBeenCalledTimes(1);
    const config = mocks.qpcrPlotRun.mock.calls[0][0];
    expect(config.filePath).toBe("D:/data/batch-1/run.xlsx");
    expect(config.outputDir).toBe("D:/data/batch-1");
    expect(qpcr.plotPhase).toBe("success");
  });

  it("errors when batch mode finds no same-named files", async () => {
    primeFile();
    qpcr.plotBarDraft = { ...makeBarDraft(), batchMode: true };
    mocks.listDir.mockResolvedValue([{ name: "empty", isDir: true }]);

    await runPlot();
    await flush();

    expect(qpcr.plotPhase).toBe("error");
    expect(mocks.qpcrPlotRun).not.toHaveBeenCalled();
    expect(lastToast()?.level).toBe("error");
  });

  it("cancels through the task center job id", async () => {
    primeFile();
    const task: TaskRecord = {
      v: 1,
      id: 42,
      kind: "qpcrPlot",
      label: "qPCR 绘图",
      status: "running",
      createdAtMs: 1,
      startedAtMs: null,
      finishedAtMs: null,
      progress: null,
      detail: null,
      error: null,
      outputDir: null,
    };
    mocks.tasksList.mockResolvedValue([task]);
    mocks.tasksCancel.mockResolvedValue(true);

    await cancelPlot();
    await flush();

    expect(mocks.tasksCancel).toHaveBeenCalledWith(42);
    expect(qpcr.jobId).toBe(42);
  });
});

describe("methodLabelKey", () => {
  it("maps both methods", () => {
    expect(methodLabelKey("ref-normalized")).toBe("qpcr.methodRefNormalized");
    expect(methodLabelKey("control-relative")).toBe("qpcr.methodControlRelative");
  });
});
