<script lang="ts">
  import { t } from "../../../app/i18n.svelte";
  import { SvelteMap, SvelteSet } from "svelte/reactivity";
  import type { WellPosition } from "../../../lib/contracts/generated/qpcr_run/WellPosition.js";
  import { type RunEditorState, selectWell, wellLabel } from "./state.svelte.js";

  let { editor, colorMode }: { editor: RunEditorState; colorMode: "sample" | "target" | "qc" } = $props();
  const rows = $derived(editor.document.plate === "wells384" ? 16 : 8);
  const columns = $derived(editor.document.plate === "wells384" ? 24 : 12);
  const selection = $derived(new Set(editor.selectedWells));
  let focus = $state("A01");
  let grid = $state<HTMLTableElement>();
  let anchor: WellPosition | undefined;
  let drag: { start: WellPosition; base: string[] } | undefined;
  let moved = false;

  const colors = [
    "bg-accent/20", "bg-success/20", "bg-warning/20", "bg-info/20", "bg-danger/20",
    "bg-accent/35", "bg-success/35", "bg-warning/35", "bg-info/35", "bg-danger/35",
  ];
  const assignments = $derived(editor.document.assignments.wells);
  const groupColors = $derived(new Map([...new Set(Object.values(assignments)
    .map((assignment) => colorMode === "sample" ? assignment?.sampleName : assignment?.targetName)
    .filter(Boolean))].sort().map((name, index) => [name, colors[index % colors.length]])));
  const qcColors = $derived.by(() => {
    const map = new SvelteMap<string, string>();
    for (const finding of editor.document.qcReport?.findings ?? []) {
      for (const well of finding.wells) {
        const name = wellLabel(well);
        if (finding.level === "error") map.set(name, "bg-danger/20");
        else if (finding.level === "warning" && !map.has(name)) map.set(name, "bg-warning/20");
      }
    }
    return map;
  });

  $effect(() => {
    const visible = editor.selectedWells.filter((label) =>
      label.charCodeAt(0) - 65 < rows && Number(label.slice(1)) <= columns);
    if (visible.length !== editor.selectedWells.length) editor.selectedWells = visible;
    if (grid && !grid.querySelector(`[data-cell="${focus}"]`)) focus = "A01";
  });

  function selectRectangle(start: WellPosition, end: WellPosition, base: string[] = []): void {
    const selected = new SvelteSet(base);
    for (let row = Math.min(start.row, end.row); row <= Math.max(start.row, end.row); row += 1) {
      for (let column = Math.min(start.column, end.column); column <= Math.max(start.column, end.column); column += 1) {
        selected.add(wellLabel({ row, column }));
      }
    }
    editor.selectedWells = [...selected];
  }

  function choose(position: WellPosition, event: MouseEvent): void {
    if (event.detail && moved) return;
    const additive = event.ctrlKey || event.metaKey;
    if (event.shiftKey && anchor && anchor.row < rows && anchor.column < columns) {
      selectRectangle(anchor, position, additive ? editor.selectedWells : []);
    } else {
      anchor = position;
      selectWell(editor, wellLabel(position), additive);
    }
  }

  function startDrag(position: WellPosition, event: PointerEvent): void {
    moved = false;
    if (event.pointerType !== "mouse" || event.button !== 0) return;
    drag = {
      start: event.shiftKey && anchor && anchor.row < rows && anchor.column < columns ? anchor : position,
      base: event.ctrlKey || event.metaKey ? [...editor.selectedWells] : [],
    };
  }

  function extendDrag(position: WellPosition, event: PointerEvent): void {
    if (!drag || !(event.buttons & 1)) return;
    moved = true;
    selectRectangle(drag.start, position, drag.base);
  }

  function stopDrag(): void {
    if (drag && moved) anchor = drag.start;
    drag = undefined;
  }

  function chooseLine(row: number | null, column: number | null, event: MouseEvent): void {
    const first = { row: row ?? 0, column: column ?? 0 };
    const last = { row: row ?? rows - 1, column: column ?? columns - 1 };
    anchor = first;
    selectRectangle(first, last, event.ctrlKey || event.metaKey ? editor.selectedWells : []);
  }

  function cellId(row: number, column: number): string {
    return row < 0 ? `column-${column}` : column < 0 ? `row-${row}` : wellLabel({ row, column });
  }

  function navigate(row: number, column: number, event: KeyboardEvent): void {
    if (event.defaultPrevented || event.ctrlKey || event.metaKey || event.altKey) return;
    const nextRow = row + Number(event.key === "ArrowDown") - Number(event.key === "ArrowUp");
    const nextColumn = column + Number(event.key === "ArrowRight") - Number(event.key === "ArrowLeft");
    if (nextRow === row && nextColumn === column) return;
    const next = grid?.querySelector<HTMLButtonElement>(`[data-cell="${cellId(nextRow, nextColumn)}"]`);
    if (nextRow < -1 || nextColumn < -1 || (nextRow === -1 && nextColumn === -1) || !next) return;
    event.preventDefault();
    if (event.shiftKey && nextRow >= 0 && nextColumn >= 0 && row >= 0 && column >= 0) {
      if (!anchor || anchor.row >= rows || anchor.column >= columns) anchor = { row, column };
      selectRectangle(anchor, { row: nextRow, column: nextColumn });
    }
    next.focus({ preventScroll: true });
    next.scrollIntoView({ block: "nearest", inline: "nearest" });
  }

  function styleFor(label: string): string {
    const assignment = assignments[label];
    if (colorMode === "qc") {
      return assignment?.excluded ? "bg-danger/35" : (qcColors.get(label) ?? "bg-surface");
    }
    return groupColors.get(colorMode === "sample" ? assignment?.sampleName : assignment?.targetName) ?? "bg-surface";
  }
</script>

<svelte:window onpointerup={stopDrag} onpointercancel={stopDrag} onblur={stopDrag} />

<div class="min-w-0 overflow-auto">
  <table role="grid" aria-multiselectable="true" aria-label={t("qpcr.runFormat")}
    bind:this={grid} class="w-full select-none border-separate border-spacing-1 text-footnote">
    <thead>
      <tr>
        <td></td>
        {#each Array(columns) as _, column (column)}
          {@const id = cellId(-1, column)}
          <th scope="col">
            <button type="button" data-cell={id} tabindex={focus === id ? 0 : -1} class="mynx-btn min-w-10 px-1"
              aria-label={t("qpcr.selectPlateColumn", { name: column + 1 })}
              onfocus={() => (focus = id)} onkeydown={(event) => navigate(-1, column, event)}
              onclick={(event) => chooseLine(null, column, event)}>{column + 1}</button>
          </th>
        {/each}
      </tr>
    </thead>
    <tbody>
      {#each Array(rows) as _, row (row)}
        {@const heading = String.fromCharCode(65 + row)}
        {@const rowId = cellId(row, -1)}
        <tr>
          <th scope="row">
            <button type="button" data-cell={rowId} tabindex={focus === rowId ? 0 : -1} class="mynx-btn min-w-10 px-1"
              aria-label={t("qpcr.selectPlateRow", { name: heading })}
              onfocus={() => (focus = rowId)} onkeydown={(event) => navigate(row, -1, event)}
              onclick={(event) => chooseLine(row, null, event)}>{heading}</button>
          </th>
          {#each Array(columns) as _, column (column)}
            {@const position = { row, column }}
            {@const label = wellLabel(position)}
            {@const details = [assignments[label]?.sampleName, assignments[label]?.biologicalGroup, assignments[label]?.targetName,
              assignments[label]?.excluded && t("qpcr.excludeWells")].filter(Boolean).join(" · ")}
            <td role="gridcell" aria-selected={selection.has(label)}>
              <button type="button" data-cell={label} tabindex={focus === label ? 0 : -1}
                class={`min-h-9 min-w-10 w-full rounded-md border ${selection.has(label) ? "border-accent ring-1 ring-accent" : "border-border"} ${styleFor(label)}`}
                aria-label={[t("qpcr.selectWell", { position: label }), details].filter(Boolean).join(" · ")}
                title={details || undefined}
                onfocus={() => (focus = label)} onkeydown={(event) => navigate(row, column, event)}
                onpointerdown={(event) => startDrag(position, event)} onpointerenter={(event) => extendDrag(position, event)}
                onclick={(event) => choose(position, event)}>{label}</button>
            </td>
          {/each}
        </tr>
      {/each}
    </tbody>
  </table>
</div>
<p class="text-footnote text-text-secondary" role="status">{t("qpcr.plateSelection", { count: selection.size })}</p>
