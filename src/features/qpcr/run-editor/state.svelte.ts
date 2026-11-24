import type { RunDocument } from "../../../lib/contracts/generated/qpcr_run/RunDocument.js";
import type { WellAssignment } from "../../../lib/contracts/generated/qpcr_run/WellAssignment.js";
import type { WellPosition } from "../../../lib/contracts/generated/qpcr_run/WellPosition.js";

export function wellLabel({ row, column }: WellPosition): string {
  return `${String.fromCharCode(65 + row)}${String(column + 1).padStart(2, "0")}`;
}

export function targetFor(assignment: WellAssignment, channel: string): string {
  const targets = assignment.channelTargets ?? {};
  return (Object.hasOwn(targets, channel) ? targets[channel] : undefined) ?? assignment.targetName;
}

export class RunEditorState {
  document: RunDocument;
  selectedWells = $state<string[]>([]);
  history = $state.raw<RunDocument[]>([]);
  future = $state.raw<RunDocument[]>([]);

  constructor(initial: RunDocument) {
    this.document = $state.raw(initial);
  }
}

export function createRunEditorState(initial: RunDocument): RunEditorState {
  return new RunEditorState(initial);
}

export function selectWell(editor: RunEditorState, position: string, additive: boolean): void {
  editor.selectedWells = additive
    ? editor.selectedWells.includes(position)
      ? editor.selectedWells.filter((value) => value !== position)
      : [...editor.selectedWells, position]
    : [position];
}

export function applyAssignment(editor: RunEditorState, patch: Partial<WellAssignment>): void {
  if (editor.selectedWells.length === 0) return;
  const wells = { ...editor.document.assignments.wells };
  for (const position of editor.selectedWells) {
    const previous = wells[position];
    if (!previous) continue;
    wells[position] = { ...previous, ...patch };
  }
  const report = editor.document.qcReport;
  const findings = report?.findings.filter(
    (finding) =>
      finding.userConfirmed &&
      finding.wells.some((position) => wells[wellLabel(position)]?.excluded),
  ) ?? [];
  commitChange(editor, {
    ...editor.document,
    assignments: { ...editor.document.assignments, wells },
    qcReport: report && {
      ...report,
      findings,
      summary: {
        ...report.summary,
        excludedWells: Object.values(wells).filter((assignment) => assignment?.excluded).length,
        warnings: findings.filter((finding) => finding.level === "warning").length,
        errors: findings.filter((finding) => finding.level === "error").length,
        referenceGeneRecommendation: null,
      },
    },
  });
}

export function commitChange(editor: RunEditorState, next: RunDocument): void {
  editor.history = [...editor.history, editor.document];
  editor.future = [];
  editor.document = next;
}

export function undo(editor: RunEditorState): void {
  const previous = editor.history.at(-1);
  if (!previous) return;
  editor.future = [editor.document, ...editor.future];
  editor.document = previous;
  editor.history = editor.history.slice(0, -1);
}

export function redo(editor: RunEditorState): void {
  const next = editor.future[0];
  if (!next) return;
  editor.history = [...editor.history, editor.document];
  editor.document = next;
  editor.future = editor.future.slice(1);
}
