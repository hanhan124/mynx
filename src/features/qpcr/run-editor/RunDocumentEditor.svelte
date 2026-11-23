<script lang="ts">
  import type { RunDocument } from "../../../lib/contracts/generated/qpcr_run/RunDocument.js";
  import type { TaskType } from "../../../lib/contracts/generated/qpcr_run/TaskType.js";
  import { createRunEditorState, selectWell, applyAssignment, undo, redo } from "./state.svelte.js";

  type Props = { runDocument: RunDocument; onChange?: (document: RunDocument) => void };
  let { runDocument, onChange }: Props = $props();
  function initialDocument(): RunDocument {
    return structuredClone(runDocument);
  }
  const editor = createRunEditorState(initialDocument());
  let role = $state<TaskType>("unknown");
  let sample = $state("");
  let target = $state("");
  let colorMode = $state<"sample" | "target" | "qc">("qc");
  const rows = $derived(editor.document.plate === "wells384" ? 16 : 8);
  const columns = $derived(editor.document.plate === "wells384" ? 24 : 12);

  function assign(): void {
    applyAssignment(editor, { sampleName: sample, targetName: target, taskType: role });
    onChange?.(structuredClone(editor.document));
  }

  function wellClass(position: string): string {
    const assignment = editor.document.assignments.wells[position];
    if (editor.selectedWells.includes(position)) return "border-accent bg-accent/20";
    if (colorMode === "qc" && assignment?.excluded) return "border-danger bg-danger/15";
    if (colorMode === "sample" && assignment?.sampleName) return "border-accent/60 bg-accent/10";
    if (colorMode === "target" && assignment?.targetName) return "border-info/60 bg-info/10";
    return "border-border bg-surface";
  }
</script>

<section class="mynx-card flex flex-col gap-3 p-3" aria-label="Run document editor">
  <div class="flex flex-wrap items-center gap-2">
    <strong class="text-callout">RunDocument</strong>
    <span class="text-footnote text-text-secondary">{editor.document.plate === "wells384" ? "384 wells" : "96 wells"}</span>
    <button type="button" class="mynx-btn ml-auto" onclick={() => undo(editor)} disabled={editor.history.length === 0} aria-label="Undo">Undo</button>
    <button type="button" class="mynx-btn" onclick={() => redo(editor)} disabled={editor.future.length === 0} aria-label="Redo">Redo</button>
    <select class="mynx-input" bind:value={colorMode} aria-label="Well color mode">
      <option value="qc">QC</option><option value="sample">Sample</option><option value="target">Target</option>
    </select>
  </div>
  <div class="grid gap-1 overflow-auto" style={`grid-template-columns: repeat(${columns}, minmax(2.5rem, 1fr));`}>
    {#each Array(rows) as _, row (row)}
      {#each Array(columns) as _, column (column)}
        {@const position = `${String.fromCharCode(65 + row)}${String(column + 1).padStart(2, "0")}`}
        <button type="button" class={`min-h-9 rounded-md border text-footnote ${wellClass(position)}`} onclick={(event) => selectWell(editor, position, event.ctrlKey || event.metaKey)} aria-label={`Select well ${position}`} aria-pressed={editor.selectedWells.includes(position)}>{position}</button>
      {/each}
    {/each}
  </div>
  <div class="grid gap-2 sm:grid-cols-4" role="group" aria-label="Batch assignment">
    <input class="mynx-input" bind:value={sample} placeholder="Sample" aria-label="Sample" />
    <input class="mynx-input" bind:value={target} placeholder="Target" aria-label="Target" />
    <select class="mynx-input" bind:value={role} aria-label="Role">
      <option value="unknown">Unknown</option><option value="standard">Standard</option><option value="ntc">NTC</option><option value="positive">Positive</option>
    </select>
    <button type="button" class="mynx-btn" onclick={assign} disabled={editor.selectedWells.length === 0}>Assign {editor.selectedWells.length || ""}</button>
  </div>
</section>
