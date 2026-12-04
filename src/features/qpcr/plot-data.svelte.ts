import { app } from "../../app/state.svelte.js";
import { localizeErrorMessage, t } from "../../app/i18n.svelte.js";
import { qpcrPlotFromSummary, qpcrPlotImport } from "../../app/tauri.js";
import type { CalcMethod } from "../../lib/contracts/generated/qpcr/CalcMethod.js";
import type { PlotExpressionData } from "../../lib/contracts/generated/qpcr/PlotExpressionData.js";
import type { SheetPatch } from "../../lib/contracts/generated/qpcr/SheetPatch.js";
import type { PatchValue } from "../../lib/contracts/generated/qpcr/PatchValue.js";
import type { WorkbookPatch } from "../../lib/contracts/generated/qpcr/WorkbookPatch.js";
import { workerRenderWorkbook } from "./client.js";

type Source = {
  data: PlotExpressionData;
  path: string;
  kind: "file" | "calculation";
  reference?: string;
  normalization?: CalcMethod;
  independent?: boolean;
};

export const plotData = $state({
  calculation: null as Source | null,
  alternate: null as Source | null,
  active: "calculation" as "calculation" | "alternate",
  loading: false,
  calculationLoading: false,
  error: "",
});

let importId = 0;
let calculationId = 0;

export function activePlotSource(): Source | null {
  return plotData.active === "alternate" ? plotData.alternate : plotData.calculation;
}

export function resetCalculatedPlot(): void {
  calculationId++;
  plotData.calculation = null;
  plotData.calculationLoading = false;
  if (plotData.alternate) plotData.active = "alternate";
}

export async function setCalculatedPlot(patch: WorkbookPatch, reference: string, normalization: CalcMethod, path: string, independent?: boolean): Promise<void> {
  const sheet = patch.upsertSheets.find((sheet) => sheet.name === "Summary_All_Genes");
  if (!sheet) return;
  const id = ++calculationId;
  const previousImport = importId;
  plotData.calculationLoading = true;
  try {
    const data = await qpcrPlotFromSummary(sheet);
    if (id !== calculationId) return;
    plotData.calculation = {
      data, path, kind: "calculation", reference, normalization,
      ...(independent === undefined ? {} : { independent }),
    };
    if (previousImport === importId) {
      plotData.active = "calculation";
      plotData.error = "";
    }
  } catch (error) {
    if (id === calculationId) plotData.error = localizeErrorMessage(errorMessage(error), app.language);
  } finally {
    if (id === calculationId) plotData.calculationLoading = false;
  }
}

export function confirmPlotSamplesIndependent(confirmed: boolean): void {
  const source = activePlotSource();
  if (!source || source.independent === false) return;
  if (confirmed) source.independent = true;
  else delete source.independent;
}

function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

async function loadSource(load: () => Promise<PlotExpressionData>, path: string, kind: Source["kind"]): Promise<boolean> {
  const id = ++importId;
  plotData.loading = true;
  plotData.error = "";
  try {
    const data = await load();
    if (id !== importId) return false;
    plotData.alternate = { data, path, kind };
    plotData.active = "alternate";
    return true;
  } catch (error) {
    if (id === importId) plotData.error = localizeErrorMessage(errorMessage(error), app.language);
    return false;
  } finally {
    if (id === importId) plotData.loading = false;
  }
}

export function loadPlotFile(path: string, sheet?: string): Promise<boolean> {
  return loadSource(() => qpcrPlotImport(path, sheet), path, "file");
}

export const plotTemplatePreviewRows: (string | number | null)[][] = [
  ["Gene", "Group_Name", "Average", "Stdev", "Repeat1", "Repeat2", "Repeat3", "Repeat4"],
  ["GENE_A", "Control", null, null, 0.91, 0.97, 1.04, 1.08],
  ["GENE_A", "Treatment A", null, null, 1.33, 1.4, 1.55, 1.61],
  ["GENE_A", "Treatment A+B", null, null, 2.15, 2.28, 2.34, 2.46],
  ["GENE_B", "Control", null, null, 0.93, 0.99, 1.04, 1.06],
  ["GENE_B", "Treatment A", null, null, 0.91, 1.00, 1.05, 1.1],
  ["GENE_B", "Treatment A+B", null, null, 0.71, 0.75, 0.78, 0.82],
];

function expressionSheet(name: string, rows: readonly (readonly (string | number | null)[])[]): SheetPatch {
  return {
    name, fontName: "Calibri", leftAlign: false, identityFillCols: [1, 2],
    freezeX: 2, freezeY: 1, colWidths: rows[0].map(() => 18), a1Note: null,
    rows: rows.map((cells, row) => ({
      cells: cells.map((item) => {
        const value: PatchValue = item === null ? { t: "empty" }
          : typeof item === "string" ? { t: "text", v: item } : { t: "num", v: item };
        return { value, bold: row === 0, bottomBorder: row === 0, fill: null };
      }),
    })),
  };
}

export async function plotTemplate(): Promise<ArrayBuffer> {
  const { bytes } = await workerRenderWorkbook({
    v: 1, removeSheets: [],
    upsertSheets: [
      expressionSheet("Expression", plotTemplatePreviewRows),
      { ...expressionSheet("Instructions", [
        ["中文", "English"],
        [t("qpcr.studioTemplateZh"), t("qpcr.studioTemplateEn")],
      ]), colWidths: [110, 120] },
    ],
  });
  return bytes;
}
