import type { RunDocument } from "../../../lib/contracts/generated/qpcr_run/RunDocument.js";
import type { WellAssignment } from "../../../lib/contracts/generated/qpcr_run/WellAssignment.js";

export class RunEditorState {
  document = $state<RunDocument>(undefined!);
  selectedWells = $state<string[]>([]);
  history = $state<RunDocument[]>([]);
  future = $state<RunDocument[]>([]);

  constructor(initial: RunDocument) {
    this.document = structuredClone(initial);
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
  editor.history = [...editor.history, structuredClone(editor.document)];
  editor.future = [];
  for (const position of editor.selectedWells) {
    const previous = editor.document.assignments.wells[position];
    if (!previous) continue;
    editor.document.assignments.wells[position] = { ...previous, ...patch };
  }
}

export function undo(editor: RunEditorState): void {
  const previous = editor.history.at(-1);
  if (!previous) return;
  editor.future = [structuredClone(editor.document), ...editor.future];
  editor.document = structuredClone(previous);
  editor.history = editor.history.slice(0, -1);
}

export function redo(editor: RunEditorState): void {
  const next = editor.future[0];
  if (!next) return;
  editor.history = [...editor.history, structuredClone(editor.document)];
  editor.document = structuredClone(next);
  editor.future = editor.future.slice(1);
}
