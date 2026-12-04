import type { CellValue } from "../../lib/contracts/generated/qpcr/CellValue.js";
import type { SheetSnapshot } from "../../lib/contracts/generated/qpcr/SheetSnapshot.js";
import type { WorkbookPatch } from "../../lib/contracts/generated/qpcr/WorkbookPatch.js";

/**
 * Pure readers over worker-produced sheet snapshots. Ports of the legacy
 * `detectTransformedGenes` / `detectTransformedGroups` (qpcr-transform.ts),
 * operating on the JSON snapshot instead of a live ExcelJS workbook so the
 * main thread never parses xlsx.
 */

export const TRANSFORMED_SHEET = "Transformed Data";

/** Flattens a snapshot cell to its display string (legacy `String(v ?? "")`). */
export function cellText(value: CellValue): string {
  if (value.t === "text") return value.v;
  if (value.t === "num") return String(value.v);
  return "";
}

/** Reads one 1-based cell from a snapshot (""). */
export function cellAt(snapshot: SheetSnapshot, row: number, col: number): CellValue {
  const rowSnapshot = snapshot.rows.find((entry) => entry.row === row);
  const cell = rowSnapshot?.cells.find((entry) => entry.col === col);
  return cell?.value ?? { t: "empty" };
}

/**
 * Detects gene names from an existing "Transformed Data" snapshot:
 * header row 1, columns 3..columnCount (legacy parity).
 */
export function detectTransformedGenes(snapshot: SheetSnapshot): string[] {
  const header = snapshot.rows.find((entry) => entry.row === 1);
  if (!header) return [];
  const genes: string[] = [];
  for (const cell of header.cells) {
    if (cell.col < 3) continue;
    const name = cellText(cell.value).trim();
    if (name) genes.push(name);
  }
  return genes;
}

/**
 * Detects distinct group names from column B (col 2), preserving first-seen
 * row order (legacy parity).
 */
export function detectTransformedGroups(snapshot: SheetSnapshot): string[] {
  const seen = new Set<string>();
  const groups: string[] = [];
  for (const row of snapshot.rows) {
    if (row.row < 2) continue;
    const name = cellAt(snapshot, row.row, 2);
    const text =
      name.t === "text" ? name.v : name.t === "num" ? String(name.v) : "";
    const trimmed = text.trim();
    if (trimmed && !seen.has(trimmed)) {
      seen.add(trimmed);
      groups.push(trimmed);
    }
  }
  return groups;
}

/** Returns first-seen group labels after applying non-empty user overrides. */
export function renamedGroupNames(groups: string[], renames: Record<string, string>): string[] {
  return [...new Set(groups.map((group) => renames[group]?.trim() || group))];
}

/** Clones the transformed snapshot with the labels that calculation will use. */
export function renameSnapshotGroups(
  snapshot: SheetSnapshot,
  renames: Record<string, string>,
): SheetSnapshot {
  return {
    ...snapshot,
    rows: snapshot.rows.map((row) => ({
      ...row,
      cells: row.cells.map((cell) => {
        if (row.row < 2 || cell.col !== 2 || cell.value.t === "empty") return cell;
        const original = (cell.value.t === "text" ? cell.value.v : String(cell.value.v)).trim();
        const renamed = renames[original]?.trim();
        return renamed ? { ...cell, value: { t: "text" as const, v: renamed } } : cell;
      }),
    })),
  };
}

export interface GroupReplicateSummary {
  group: string;
  count: number;
}

function collectContiguousGroups(names: Iterable<string>): GroupReplicateSummary[] {
  const result: GroupReplicateSummary[] = [];
  for (const raw of names) {
    const group = raw.trim();
    if (!group) continue;
    const prev = result[result.length - 1];
    if (prev && prev.group === group) prev.count += 1;
    else result.push({ group, count: 1 });
  }
  return result;
}

/** Detects contiguous group replicate counts from a Transformed Data snapshot. */
export function detectTransformedReplicates(snapshot: SheetSnapshot): GroupReplicateSummary[] {
  const rows = [...snapshot.rows]
    .filter((row) => row.row >= 2)
    .sort((a, b) => a.row - b.row);
  return collectContiguousGroups(
    rows.map((row) => {
      const cell = row.cells.find((entry) => entry.col === 2);
      return cell ? cellText(cell.value) : "";
    }),
  );
}

/** Detects contiguous group replicate counts from a Transform WorkbookPatch. */
export function detectPatchReplicates(patch: WorkbookPatch): GroupReplicateSummary[] {
  const sheet = patch.upsertSheets.find((item) => item.name === TRANSFORMED_SHEET);
  if (!sheet) return [];
  return collectContiguousGroups(
    sheet.rows.slice(1).map((row) => {
      const cell = row.cells[1];
      if (!cell) return "";
      if (cell.value.t === "text") return cell.value.v;
      if (cell.value.t === "num") return String(cell.value.v);
      return "";
    }),
  );
}

/** Returns min/max replicate counts and whether all blocks share the same count. */
export function replicateBounds(
  replicates: readonly GroupReplicateSummary[],
): { min: number; max: number; uniform: boolean } {
  if (replicates.length === 0) return { min: 0, max: 0, uniform: true };
  let min = replicates[0].count;
  let max = replicates[0].count;
  for (const item of replicates) {
    if (item.count < min) min = item.count;
    if (item.count > max) max = item.count;
  }
  return { min, max, uniform: min === max };
}

/** Reads the Repeat column count from Summary_All_Genes in a calculation patch. */
export function summaryRepeatCount(patch: WorkbookPatch): number | null {
  const summary = patch.upsertSheets.find((item) => item.name === "Summary_All_Genes");
  const header = summary?.rows[0];
  if (!header) return null;
  let count = 0;
  for (const cell of header.cells) {
    if (cell.value.t === "text" && /^Repeat\d+$/i.test(cell.value.v.trim())) {
      count += 1;
    }
  }
  return count > 0 ? count : null;
}
