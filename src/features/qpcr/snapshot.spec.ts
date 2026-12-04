import { describe, expect, it } from "vitest";
import type { CellSnapshot } from "../../lib/contracts/generated/qpcr/CellSnapshot.js";
import type { RowSnapshot } from "../../lib/contracts/generated/qpcr/RowSnapshot.js";
import type { SheetSnapshot } from "../../lib/contracts/generated/qpcr/SheetSnapshot.js";
import {
  TRANSFORMED_SHEET,
  cellAt,
  detectPatchReplicates,
  detectTransformedGenes,
  detectTransformedGroups,
  detectTransformedReplicates,
  renamedGroupNames,
  renameSnapshotGroups,
  replicateBounds,
  summaryRepeatCount,
} from "./snapshot.js";

function cell(col: number, value: CellSnapshot["value"], yellowFill = false): CellSnapshot {
  return { col, value, yellowFill };
}

function row(index: number, cells: CellSnapshot[]): RowSnapshot {
  return { row: index, cells };
}

function makeSnapshot(rows: RowSnapshot[]): SheetSnapshot {
  return {
    name: TRANSFORMED_SHEET,
    columnCount: rows.reduce((max, r) => Math.max(max, r.cells.length), 0),
    rowCount: rows.length,
    rows,
  };
}

describe("detectTransformedGenes", () => {
  it("reads header row 1 from column 3 onward", () => {
    const snapshot = makeSnapshot([
      row(1, [
        cell(1, { t: "text", v: "Sample" }),
        cell(2, { t: "text", v: "Group_Name" }),
        cell(3, { t: "text", v: "Gapdh" }),
        cell(4, { t: "text", v: "c-Myc" }),
      ]),
    ]);
    expect(detectTransformedGenes(snapshot)).toEqual(["Gapdh", "c-Myc"]);
  });

  it("ignores blank headers and covers numeric cells", () => {
    const snapshot = makeSnapshot([
      row(1, [cell(3, { t: "text", v: "  " }), cell(4, { t: "num", v: 7 })]),
    ]);
    expect(detectTransformedGenes(snapshot)).toEqual(["7"]);
  });

  it("returns empty for a snapshot without a header row", () => {
    expect(detectTransformedGenes(makeSnapshot([row(2, [cell(3, { t: "text", v: "A" })])]))).toEqual(
      [],
    );
  });
});

describe("detectTransformedGroups", () => {
  it("collects distinct groups from column B in first-seen order", () => {
    const snapshot = makeSnapshot([
      row(1, [cell(2, { t: "text", v: "Group_Name" })]),
      row(2, [cell(2, { t: "text", v: "Control" })]),
      row(3, [cell(2, { t: "text", v: "  Control " })]),
      row(4, [cell(2, { t: "text", v: "Treatment" })]),
      row(5, [cell(2, { t: "empty" })]),
    ]);
    expect(detectTransformedGroups(snapshot)).toEqual(["Control", "Treatment"]);
  });

  it("returns empty when only the header exists", () => {
    const snapshot = makeSnapshot([row(1, [cell(2, { t: "text", v: "Group_Name" })])]);
    expect(detectTransformedGroups(snapshot)).toEqual([]);
  });
});

describe("cellAt", () => {
  it("reads a 1-based cell and defaults to empty", () => {
    const snapshot = makeSnapshot([row(1, [cell(2, { t: "num", v: 5 })])]);
    expect(cellAt(snapshot, 1, 2)).toEqual({ t: "num", v: 5 });
    expect(cellAt(snapshot, 3, 2)).toEqual({ t: "empty" });
  });
});

describe("group renaming", () => {
  it("keeps blank overrides unchanged and collapses matching labels in order", () => {
    expect(renamedGroupNames(["G1", "G2", "G3"], { G1: "A", G2: "A", G3: " " })).toEqual([
      "A",
      "G3",
    ]);
  });

  it("changes only the Group column in data rows", () => {
    const snapshot = makeSnapshot([
      row(1, [cell(2, { t: "text", v: "Group" })]),
      row(2, [cell(1, { t: "num", v: 1 }), cell(2, { t: "text", v: "G1" })]),
    ]);
    const renamed = renameSnapshotGroups(snapshot, { G1: "Treatment" });
    expect(cellAt(renamed, 2, 2)).toEqual({ t: "text", v: "Treatment" });
    expect(cellAt(snapshot, 2, 2)).toEqual({ t: "text", v: "G1" });
    expect(cellAt(renamed, 1, 2)).toEqual({ t: "text", v: "Group" });
  });
});

describe("mixed replicate detection", () => {
  it("detects unequal contiguous group replicate counts from snapshot and patch", () => {
    const snapshot = makeSnapshot([
      row(1, [cell(1, { t: "text", v: "Num" }), cell(2, { t: "text", v: "Group" })]),
      row(2, [cell(1, { t: "num", v: 1 }), cell(2, { t: "text", v: "Control" })]),
      row(3, [cell(1, { t: "num", v: 2 }), cell(2, { t: "text", v: " Control " })]),
      row(4, [cell(1, { t: "num", v: 3 }), cell(2, { t: "text", v: "TreatA" })]),
      row(5, [cell(1, { t: "num", v: 4 }), cell(2, { t: "text", v: "TreatA" })]),
      row(6, [cell(1, { t: "num", v: 5 }), cell(2, { t: "text", v: "TreatA" })]),
      row(7, [cell(1, { t: "num", v: 6 }), cell(2, { t: "text", v: "TreatA" })]),
    ]);
    const reps = detectTransformedReplicates(snapshot);
    expect(reps).toEqual([
      { group: "Control", count: 2 },
      { group: "TreatA", count: 4 },
    ]);
    expect(replicateBounds(reps)).toEqual({ min: 2, max: 4, uniform: false });

    const patchReps = detectPatchReplicates({
      v: 1,
      removeSheets: [],
      upsertSheets: [
        {
          name: TRANSFORMED_SHEET,
          fontName: "Times New Roman",
          leftAlign: true,
          identityFillCols: [2],
          freezeX: 2,
          freezeY: 1,
          colWidths: [],
          a1Note: null,
          rows: [
            { cells: [{ value: { t: "text", v: "Num" }, bold: true, fill: null, bottomBorder: true }, { value: { t: "text", v: "Group" }, bold: true, fill: null, bottomBorder: true }] },
            { cells: [{ value: { t: "num", v: 1 }, bold: false, fill: null, bottomBorder: false }, { value: { t: "text", v: "A" }, bold: false, fill: null, bottomBorder: false }] },
            { cells: [{ value: { t: "num", v: 2 }, bold: false, fill: null, bottomBorder: false }, { value: { t: "text", v: "B" }, bold: false, fill: null, bottomBorder: false }] },
            { cells: [{ value: { t: "num", v: 3 }, bold: false, fill: null, bottomBorder: false }, { value: { t: "text", v: "B" }, bold: false, fill: null, bottomBorder: false }] },
          ],
        },
      ],
    });
    expect(patchReps).toEqual([
      { group: "A", count: 1 },
      { group: "B", count: 2 },
    ]);
  });

  it("extracts Repeat column count from Summary_All_Genes patch", () => {
    expect(
      summaryRepeatCount({
        v: 1,
        removeSheets: [],
        upsertSheets: [
          {
            name: "Summary_All_Genes",
            fontName: "Times New Roman",
            leftAlign: true,
            identityFillCols: [1, 2],
            freezeX: 2,
            freezeY: 1,
            colWidths: [],
            a1Note: null,
            rows: [
              {
                cells: [
                  { value: { t: "text", v: "Gene" }, bold: true, fill: null, bottomBorder: true },
                  { value: { t: "text", v: "Group_Name" }, bold: true, fill: null, bottomBorder: true },
                  { value: { t: "text", v: "Repeat1" }, bold: true, fill: null, bottomBorder: true },
                  { value: { t: "text", v: "Repeat2" }, bold: true, fill: null, bottomBorder: true },
                  { value: { t: "text", v: "Repeat3" }, bold: true, fill: null, bottomBorder: true },
                  { value: { t: "text", v: "Repeat4" }, bold: true, fill: null, bottomBorder: true },
                  { value: { t: "text", v: "Average" }, bold: true, fill: null, bottomBorder: true },
                ],
              },
            ],
          },
        ],
      }),
    ).toBe(4);
  });
});
