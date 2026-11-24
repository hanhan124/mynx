<script lang="ts">
  import type { TaskType } from "../../../lib/contracts/generated/qpcr_run/TaskType.js";
  import { qpcrApplyQcSuggestions, qpcrRunQcDiagnostics } from "../client.js";
  import { t } from "../../../app/i18n.svelte.js";
  import { type RunEditorState, selectWell, applyAssignment, commitChange, undo, redo, wellLabel } from "./state.svelte.js";
  import RunAnalysis from "./RunAnalysis.svelte";

  let { editor }: { editor: RunEditorState } = $props();
  let role = $state<TaskType>("unknown");
  let sample = $state("");
  let target = $state("");
  let colorMode = $state<"sample" | "target" | "qc">("qc");
  let qcPhase = $state<"idle" | "running" | "success" | "error">("idle");
  const qcReport = $derived(editor.document.qcReport);
  const pendingExclusions = $derived(qcReport?.findings.filter((finding) =>
    finding.suggestedAction === "exclude" && !finding.userConfirmed) ?? []);
  const rows = $derived(editor.document.plate === "wells384" ? 16 : 8);
  const columns = $derived(editor.document.plate === "wells384" ? 24 : 12);
  const selectedWell = $derived(editor.document.wells.find((well) => editor.selectedWells.includes(wellLabel(well.position))) ?? null);

  function assign(): void {
    applyAssignment(editor, { sampleName: sample, targetName: target, taskType: role });
  }

  function curvePolyline(values: Array<{ x: number; y: number }>): string {
    if (values.length === 0) return "";
    const xs = values.map((value) => value.x);
    const ys = values.map((value) => value.y);
    const minX = Math.min(...xs);
    const maxX = Math.max(...xs, minX + 1);
    const minY = Math.min(...ys);
    const maxY = Math.max(...ys, minY + 1);
    return values.map((value) => `${((value.x - minX) / (maxX - minX)) * 100},${100 - ((value.y - minY) / (maxY - minY)) * 100}`).join(" ");
  }

  async function runQc(): Promise<void> {
    const analyzed = editor.document;
    qcPhase = "running";
    try {
      const report = await qpcrRunQcDiagnostics(analyzed);
      if (editor.document === analyzed) {
        const confirmed = analyzed.qcReport?.findings.filter((finding) => finding.userConfirmed) ?? [];
        editor.document = { ...analyzed, qcReport: {
          ...report,
          findings: [...confirmed, ...report.findings.filter((finding) =>
            !confirmed.some((previous) => previous.id === finding.id))],
        } };
      }
      qcPhase = "success";
    } catch {
      qcPhase = "error";
    }
  }

  async function applyQc(): Promise<void> {
    const analyzed = editor.document;
    const ids = pendingExclusions.map((finding) => finding.id);
    if (ids.length === 0) return;
    qcPhase = "running";
    try {
      const next = await qpcrApplyQcSuggestions(analyzed, ids);
      if (editor.document === analyzed) commitChange(editor, next);
      qcPhase = "success";
    } catch {
      qcPhase = "error";
    }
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

<section class="mynx-card flex flex-col gap-3 p-3" aria-label={t("qpcr.runEditor")}>
  <div class="flex flex-wrap items-center gap-2">
    <strong class="text-callout">{t("qpcr.runEditor")}</strong>
    <span class="text-footnote text-text-secondary">{editor.document.plate === "wells384" ? t("qpcr.wells384") : t("qpcr.wells96")}</span>
    <button type="button" class="mynx-btn ml-auto" onclick={() => undo(editor)} disabled={editor.history.length === 0} aria-label={t("qpcr.undo")}>{t("qpcr.undo")}</button>
    <button type="button" class="mynx-btn" onclick={() => redo(editor)} disabled={editor.future.length === 0} aria-label={t("qpcr.redo")}>{t("qpcr.redo")}</button>
    <select class="mynx-input" bind:value={colorMode} aria-label={t("qpcr.colorMode")}>
      <option value="qc">{t("qpcr.qc")}</option><option value="sample">{t("qpcr.sample")}</option><option value="target">{t("qpcr.target")}</option>
    </select>
    <button type="button" class="mynx-btn" onclick={() => void runQc()} disabled={qcPhase === "running"}>{t("qpcr.runQc")}</button>
  </div>
  {#if selectedWell}
    <aside class="grid gap-3 rounded-md border border-border bg-surface-2 p-3 lg:grid-cols-2" aria-label={t("qpcr.selectedWell")}>
      <div>
        <strong class="text-callout">{t("qpcr.selectedWell")}</strong>
        <p class="text-footnote text-text-secondary">{selectedWell.position.row + 1}:{selectedWell.position.column + 1} · Cq {selectedWell.cqChannels[Object.keys(selectedWell.cqChannels)[0] ?? ""] ?? t("qpcr.undetermined")}</p>
      </div>
      <div class="grid gap-2 sm:grid-cols-2">
        <div>
          <span class="text-footnote text-text-secondary">{t("qpcr.amplification")}</span>
          <svg viewBox="0 0 100 100" class="h-20 w-full rounded border border-border bg-surface" role="img" aria-label={t("qpcr.amplification")}><polyline points={curvePolyline(selectedWell.amplification.map((point) => ({ x: point.cycle, y: point.rfu })))} fill="none" stroke="currentColor" class="text-accent" stroke-width="2" vector-effect="non-scaling-stroke" /></svg>
        </div>
        <div>
          <span class="text-footnote text-text-secondary">{t("qpcr.melt")}</span>
          <svg viewBox="0 0 100 100" class="h-20 w-full rounded border border-border bg-surface" role="img" aria-label={t("qpcr.melt")}><polyline points={curvePolyline(selectedWell.meltCurve.map((point) => ({ x: point.tempC, y: point.derivative ?? point.rfu })))} fill="none" stroke="currentColor" class="text-info" stroke-width="2" vector-effect="non-scaling-stroke" /></svg>
        </div>
      </div>
    </aside>
  {/if}
  {#if qcReport}
    <section class="rounded-md border border-warning/50 bg-warning/10 p-3" aria-label={t("qpcr.qcDiagnostics")}>
      <div class="flex flex-wrap items-center gap-2"><strong class="text-callout">{t("qpcr.qcDiagnostics")}</strong><span class="text-footnote text-text-secondary">{qcReport.summary.warnings} {t("qpcr.warnings")} · {qcReport.summary.errors} {t("qpcr.errors")}</span>
        {#if pendingExclusions.length}
          <button type="button" class="mynx-btn ml-auto" disabled={qcPhase === "running"} onclick={() => void applyQc()}>{t("qpcr.confirmExclusions")} ({pendingExclusions.length})</button>
        {/if}
      </div>
      {#if qcReport.summary.referenceGeneRecommendation}<p class="mt-1 text-footnote text-text-secondary">{t("qpcr.referenceSuggestion")}: {qcReport.summary.referenceGeneRecommendation}</p>{/if}
      <ul class="mt-2 space-y-1 text-footnote">{#each qcReport.findings as finding (finding.id)}<li>{finding.message}</li>{/each}</ul>
    </section>
  {/if}
  {#if qcPhase === "error"}
    <p class="text-footnote text-danger" role="alert">{t("qpcr.qcFailed")}</p>
  {/if}
  <div class="grid gap-1 overflow-auto" style={`grid-template-columns: repeat(${columns}, minmax(2.5rem, 1fr));`}>
    {#each Array(rows) as _, row (row)}
      {#each Array(columns) as _, column (column)}
        {@const position = wellLabel({ row, column })}
        <button type="button" class={`min-h-9 rounded-md border text-footnote ${wellClass(position)}`} onclick={(event) => selectWell(editor, position, event.ctrlKey || event.metaKey)} aria-label={t("qpcr.selectWell", { position })} aria-pressed={editor.selectedWells.includes(position)}>{position}</button>
      {/each}
    {/each}
  </div>
  <div class="grid gap-2 sm:grid-cols-4" role="group" aria-label={t("qpcr.batchAssignment")}>
    <input class="mynx-input" bind:value={sample} placeholder={t("qpcr.sample")} aria-label={t("qpcr.sample")} />
    <input class="mynx-input" bind:value={target} placeholder={t("qpcr.target")} aria-label={t("qpcr.target")} />
    <select class="mynx-input" bind:value={role} aria-label={t("qpcr.role")}>
      <option value="unknown">{t("qpcr.roleUnknown")}</option><option value="standard">{t("qpcr.roleStandard")}</option><option value="ntc">NTC</option><option value="positive">{t("qpcr.rolePositive")}</option>
    </select>
    <button type="button" class="mynx-btn" onclick={assign} disabled={editor.selectedWells.length === 0}>{t("qpcr.assign")} {editor.selectedWells.length || ""}</button>
  </div>
  <div class="flex flex-wrap gap-2">
    <button type="button" class="mynx-btn mynx-btn-danger" disabled={!editor.selectedWells.length} onclick={() => applyAssignment(editor, { excluded: true })}>{t("qpcr.excludeWells")}</button>
    <button type="button" class="mynx-btn" disabled={!editor.selectedWells.length} onclick={() => applyAssignment(editor, { excluded: false })}>{t("qpcr.includeWells")}</button>
  </div>
  <RunAnalysis document={editor.document} />
</section>
