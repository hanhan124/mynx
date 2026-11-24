<script lang="ts">
  import { untrack } from "svelte";
  import { open, save } from "@tauri-apps/plugin-dialog";
  import { CommandError, tasksCancel } from "../../../app/tauri.js";
  import { t, localizeErrorMessage } from "../../../app/i18n.svelte";
  import { app, pushToast } from "../../../app/state.svelte";
  import type { PlateFormat } from "../../../lib/contracts/generated/qpcr_run/PlateFormat.js";
  import type { RunPlateTemplate } from "../../../lib/contracts/generated/qpcr_run/RunPlateTemplate.js";
  import type { RunDocument } from "../../../lib/contracts/generated/qpcr_run/RunDocument.js";
  import type { TaskType } from "../../../lib/contracts/generated/qpcr_run/TaskType.js";
  import type { WellAssignment } from "../../../lib/contracts/generated/qpcr_run/WellAssignment.js";
  import {
    qpcrApplyPlateTemplate, qpcrApplyQcSuggestions, qpcrResizePlate, qpcrRunQcDiagnostics,
    qpcrSaveNativeRunFile, readFileBytes, writeFileBytes, QPCR_WIRE_VERSION,
  } from "../client.js";
  import { baseName } from "../state.svelte.js";
  import { type RunEditorState, applyAssignment, commitChange, undo, redo, wellLabel } from "./state.svelte.js";
  import PlateGrid from "./PlateGrid.svelte";
  import RunAnalysis from "./RunAnalysis.svelte";
  import WellCurves from "./WellCurves.svelte";

  let { editor, showAnalysis = true }: { editor: RunEditorState; showAnalysis?: boolean } = $props();
  let role = $state<TaskType | "">("");
  let sample = $state("");
  let target = $state("");
  let biologicalGroup = $state("");
  let colorMode = $state<"sample" | "target" | "qc">("qc");
  let reference = $state<boolean | null>(null);
  let calibrator = $state<boolean | null>(null);
  let tmWindow = $state<number | undefined>(1.0);
  let lateCq = $state<number | undefined>(38);
  let qcPhase = $state<"idle" | "running" | "success" | "error">("idle");
  let plateAction = $state(false);
  let plateError = $state("");
  let nativeSavePhase = $state<"idle" | "running" | "success" | "error" | "cancelled">("idle");
  let nativeSaveJob = $state<number | null>(null);
  let nativeSaveError = $state("");
  let nativeFilePath = $state("");
  let savedDocument = $state.raw<RunDocument | null>(null);
  $effect(() => {
    if (savedDocument === null) {
      untrack(() => {
        nativeFilePath = editor.document.metadata.sourceFile;
        savedDocument = editor.document;
      });
    }
  });
  const qcReport = $derived(editor.document.qcReport);
  const nativeFormat = $derived(editor.document.metadata.nativeFormat);
  const nativeExtension = $derived((editor.document.metadata.runIndex === 0 || nativeFormat === "rdml")
    ? nativeFormat === "cfxPcrd" ? "pcrd" :
      nativeFormat === "thermoEdsXml" || nativeFormat === "thermoEdsJson" ? "eds" :
        nativeFormat === "rdml" ? (editor.document.metadata.sourceFile.toLowerCase().endsWith(".rdm") ? "rdm" : "rdml") : null
    : null);
  const isNativeRun = $derived(nativeExtension !== null);
  const hasUnsavedNativeChanges = $derived(savedDocument !== null && editor.document !== savedDocument);
  const pendingExclusions = $derived(qcReport?.findings.filter((finding) =>
    finding.suggestedAction === "exclude" && !finding.userConfirmed) ?? []);
  const selectedWell = $derived(editor.document.wells.find((well) => editor.selectedWells.at(-1) === wellLabel(well.position)) ?? null);
  const canAssign = $derived(editor.selectedWells.length > 0 &&
    (sample.trim() || target.trim() || biologicalGroup.trim() || role || reference !== null || calibrator !== null));

  function assign(): void {
    const patch: Partial<WellAssignment> = {};
    if (sample.trim()) patch.sampleName = sample;
    if (biologicalGroup.trim()) patch.biologicalGroup = biologicalGroup;
    if (target.trim()) {
      patch.targetName = target;
      patch.channelTargets = {};
    }
    if (role) patch.taskType = role;
    if (reference !== null) {
      patch.isReferenceGene = reference;
      patch.referenceChannels = null;
    }
    if (calibrator !== null) patch.isCalibratorSample = calibrator;
    applyAssignment(editor, patch);
  }

  async function runQc(): Promise<void> {
    const analyzed = editor.document;
    if (tmWindow === undefined || tmWindow <= 0 || lateCq === undefined || lateCq <= 0) return;
    qcPhase = "running";
    try {
      const report = await qpcrRunQcDiagnostics(analyzed, {
        tmDeviationC: tmWindow, lowAbundanceCq: lateCq, cqMadMultiple: 2.5, meltMinPeakHeight: 0,
      });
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

  async function applyQc(ids: string[]): Promise<void> {
    const analyzed = editor.document;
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

  function showPlateError(error: unknown): void {
    const message = error instanceof Error ? error.message : String(error);
    plateError = localizeErrorMessage(message, app.language) || message;
  }

  async function changePlate(event: Event & { currentTarget: HTMLSelectElement }): Promise<void> {
    const select = event.currentTarget;
    const plate = select.value as PlateFormat;
    const analyzed = editor.document;
    plateAction = true;
    plateError = "";
    try {
      const resized = await qpcrResizePlate(analyzed, plate);
      if (editor.document === analyzed && resized.plate !== analyzed.plate) commitChange(editor, resized);
    } catch (error) {
      showPlateError(error);
    } finally {
      select.value = editor.document.plate;
      plateAction = false;
    }
  }

  async function useTemplate(): Promise<void> {
    plateAction = true;
    plateError = "";
    try {
      const path = await open({ multiple: false, filters: [{ name: "JSON", extensions: ["json"] }] });
      if (typeof path !== "string") return;
      const source = await readFileBytes(path);
      if (source.byteLength > 1024 * 1024) throw new Error(t("qpcr.templateTooLarge"));
      const analyzed = editor.document;
      const next = await qpcrApplyPlateTemplate(analyzed, new TextDecoder("utf-8", { fatal: true }).decode(source));
      if (editor.document === analyzed) commitChange(editor, next);
    } catch (error) {
      showPlateError(error);
    } finally {
      plateAction = false;
    }
  }

  async function saveTemplate(): Promise<void> {
    const { plate, assignments, metadata } = editor.document;
    const name = baseName(metadata.sourceFile).replace(/\.[^.]+$/, "");
    plateAction = true;
    plateError = "";
    try {
      const path = await save({ defaultPath: `${name}-plate.json`, filters: [{ name: "JSON", extensions: ["json"] }] });
      if (!path) return;
      const wells: typeof assignments.wells = {};
      for (const [label, assignment] of Object.entries(assignments.wells)) {
        if (assignment && (assignment.sampleName || assignment.targetName || assignment.taskType !== "unknown" ||
          assignment.biologicalGroup || assignment.isReferenceGene || assignment.isCalibratorSample || Object.keys(assignment.channelTargets ?? {}).length)) {
          wells[label] = { ...assignment, excluded: false };
        }
      }
      const template: RunPlateTemplate = {
        v: QPCR_WIRE_VERSION, plate, assignments: { wells, templateName: baseName(path) },
      };
      const bytes = new TextEncoder().encode(JSON.stringify(template, null, 2));
      await writeFileBytes(path, bytes.buffer, true);
      pushToast("success", t("qpcr.templateSaved"));
    } catch (error) {
      showPlateError(error);
    } finally {
      plateAction = false;
    }
  }

  async function saveNativeRun(): Promise<void> {
    if (nativeSavePhase === "running") return;
    const sourceDocument = editor.document;
    nativeSavePhase = "running";
    nativeSaveError = "";
    nativeSaveJob = null;
    try {
      const path = await save({
        defaultPath: nativeFilePath,
        filters: [{ name: t("qpcr.saveNativeRun"), extensions: [nativeExtension ?? "pcrd"] }],
      });
      if (!path) {
        nativeSavePhase = "idle";
        return;
      }
      const source = {
        ...sourceDocument,
        metadata: { ...sourceDocument.metadata, sourceFile: nativeFilePath },
      };
      await qpcrSaveNativeRunFile(source, path, (id) => (nativeSaveJob = id));
      nativeFilePath = path;
      const saved = { ...sourceDocument, metadata: { ...sourceDocument.metadata, sourceFile: path } };
      if (editor.document === sourceDocument) editor.document = saved;
      savedDocument = saved;
      nativeSavePhase = "success";
      pushToast("success", t("qpcr.nativeSaved"));
    } catch (error) {
      if (error instanceof CommandError && error.code === "cancelled") {
        nativeSavePhase = "cancelled";
        return;
      }
      nativeSavePhase = "error";
      const message = error instanceof Error ? error.message : String(error);
      nativeSaveError = localizeErrorMessage(message, app.language) || message;
    } finally {
      nativeSaveJob = null;
    }
  }
</script>

<section class="mynx-card flex min-w-0 flex-col gap-3 p-3" aria-label={t("qpcr.runEditor")}>
  <div class="flex flex-wrap items-center gap-2">
    <strong class="text-callout">{t("qpcr.runEditor")}</strong>
    <select class="mynx-input" value={editor.document.plate} onchange={changePlate} disabled={plateAction} aria-label={t("qpcr.runFormat")}>
      <option value="wells96">{t("qpcr.wells96")}</option>
      <option value="wells384">{t("qpcr.wells384")}</option>
    </select>
    <select class="mynx-input" bind:value={colorMode} aria-label={t("qpcr.colorMode")}>
      <option value="qc">{t("qpcr.qc")}</option><option value="sample">{t("qpcr.sample")}</option><option value="target">{t("qpcr.target")}</option>
    </select>
    <button type="button" class="mynx-btn ml-auto" onclick={() => undo(editor)} disabled={!editor.history.length || plateAction}>{t("qpcr.undo")}</button>
    <button type="button" class="mynx-btn" onclick={() => redo(editor)} disabled={!editor.future.length || plateAction}>{t("qpcr.redo")}</button>
  </div>
  <div class="flex flex-wrap gap-2">
    <button type="button" class="mynx-btn" disabled={plateAction} onclick={() => void useTemplate()}>{t("qpcr.importTemplate")}</button>
    <button type="button" class="mynx-btn" disabled={plateAction} onclick={() => void saveTemplate()}>{t("qpcr.exportTemplate")}</button>
    {#if isNativeRun}
      <button type="button" class="mynx-btn" disabled={nativeSavePhase === "running"} onclick={() => void saveNativeRun()}>{t("qpcr.saveNativeRun")}</button>
      {#if nativeSavePhase === "running" && nativeSaveJob !== null}
        <button type="button" class="mynx-btn" onclick={() => void tasksCancel(nativeSaveJob!)}>{t("qpcr.rawImportCancel")}</button>
      {/if}
      <span class="self-center text-footnote text-text-secondary">{hasUnsavedNativeChanges ? t("qpcr.nativeUnsaved") : t("qpcr.nativeSavedState")}</span>
    {/if}
  </div>
  {#if plateError}<p class="text-footnote text-danger" role="alert">{t("qpcr.plateActionError", { detail: plateError })}</p>{/if}
  {#if isNativeRun}<p class="text-footnote text-text-secondary">{t("qpcr.nativeSaveHint")}</p>{/if}
  {#if nativeSavePhase === "error"}<p class="text-footnote text-danger" role="alert">{t("qpcr.nativeSaveFailed", { detail: nativeSaveError })}</p>{/if}
  {#if editor.document.metadata.warnings.length}
    <details class="text-footnote text-text-secondary">
      <summary>{t("qpcr.runWarnings")} ({editor.document.metadata.warnings.length})</summary>
      <ul>{#each editor.document.metadata.warnings as warning, index (index)}<li>{warning}</li>{/each}</ul>
    </details>
  {/if}

  <PlateGrid {editor} {colorMode} />

  <fieldset class="grid gap-2 sm:grid-cols-3" disabled={plateAction || !editor.selectedWells.length}>
    <legend class="text-callout">{t("qpcr.batchAssignment")}</legend>
    <input class="mynx-input" bind:value={sample} placeholder={t("qpcr.sample")} aria-label={t("qpcr.sample")} />
    <input class="mynx-input" bind:value={biologicalGroup} placeholder={t("qpcr.biologicalGroup")} aria-label={t("qpcr.biologicalGroup")} />
    <input class="mynx-input" bind:value={target} placeholder={t("qpcr.target")} aria-label={t("qpcr.target")} />
    <select class="mynx-input" bind:value={role} aria-label={t("qpcr.role")}>
      <option value="">{t("qpcr.role")} · {t("qpcr.batchNoChange")}</option>
      <option value="unknown">{t("qpcr.roleUnknown")}</option><option value="standard">{t("qpcr.roleStandard")}</option><option value="ntc">NTC</option><option value="positive">{t("qpcr.rolePositive")}</option>
    </select>
    <select class="mynx-input" bind:value={reference} aria-label={t("qpcr.referenceGene")}>
      <option value={null}>{t("qpcr.referenceGene")} · {t("qpcr.batchNoChange")}</option>
      <option value={true}>{t("qpcr.qcRefCandidate")}</option>
      <option value={false}>{t("qpcr.qcNotRefCandidate")}</option>
    </select>
    <select class="mynx-input" bind:value={calibrator} aria-label={t("qpcr.controlGroup")}>
      <option value={null}>{t("qpcr.controlGroup")} · {t("qpcr.batchNoChange")}</option>
      <option value={true}>{t("qpcr.qcCalibrator")}</option>
      <option value={false}>{t("qpcr.qcNotCalibrator")}</option>
    </select>
    <button type="button" class="mynx-btn" onclick={assign} disabled={!canAssign}>{t("qpcr.assign")}</button>
    <button type="button" class="mynx-btn mynx-btn-danger" onclick={() => applyAssignment(editor, { excluded: true })}>{t("qpcr.excludeWells")}</button>
    <button type="button" class="mynx-btn" onclick={() => applyAssignment(editor, { excluded: false })}>{t("qpcr.includeWells")}</button>
  </fieldset>

  {#if selectedWell}
    <WellCurves well={selectedWell} assignment={editor.document.assignments.wells[wellLabel(selectedWell.position)]} />
  {/if}

  <section class="flex flex-col gap-2 border-t border-border pt-3" aria-label={t("qpcr.qcDiagnostics")}>
    <div class="flex flex-wrap items-end gap-2">
      <label class="flex flex-col gap-1 text-footnote">
        {t("qpcr.qcTmWindow")}
        <input type="number" class="mynx-input" min="0.1" step="0.1" bind:value={tmWindow} />
      </label>
      <label class="flex flex-col gap-1 text-footnote">
        {t("qpcr.qcNearLimit")}
        <input type="number" class="mynx-input" min="1" step="0.1" bind:value={lateCq} />
      </label>
      <button type="button" class="mynx-btn" onclick={() => void runQc()} disabled={qcPhase === "running" || !tmWindow || tmWindow <= 0 || !lateCq || lateCq <= 0}>{t("qpcr.runQc")}</button>
    </div>
    <p class="text-footnote text-text-secondary">{t("qpcr.qcThresholdHint")}</p>
    {#if qcPhase === "running"}
      <progress class="w-full" aria-label={t("qpcr.runQc")}></progress>
    {:else if qcPhase === "error"}
      <p class="text-footnote text-danger" role="alert">{t("qpcr.qcFailed")}</p>
    {/if}
    {#if qcReport}
      <div class="flex flex-wrap items-center gap-2">
        <strong class="text-callout">{t("qpcr.qcDiagnostics")}</strong>
        <span class="text-footnote text-text-secondary">{qcReport.findings.filter((item) => item.level === "warning").length} {t("qpcr.warnings")} · {qcReport.findings.filter((item) => item.level === "error").length} {t("qpcr.errors")}</span>
        {#if pendingExclusions.length}
          <button type="button" class="mynx-btn mynx-btn-danger ml-auto" disabled={qcPhase === "running"} onclick={() => void applyQc(pendingExclusions.map((item) => item.id))}>{t("qpcr.confirmExclusions")} ({pendingExclusions.length})</button>
        {/if}
      </div>
      {#if qcReport.summary.referenceGeneRecommendation}<p class="text-footnote text-text-secondary">{t("qpcr.referenceSuggestion")} · {qcReport.summary.referenceGeneRecommendation}</p>{/if}
      <ul class="space-y-1 text-footnote">
        {#each qcReport.findings as finding (finding.id)}
          <li class="flex flex-wrap items-center gap-2">
            <button type="button" class="mynx-link text-left" disabled={!finding.wells.length}
              onclick={() => (editor.selectedWells = finding.wells.map(wellLabel))}>{app.language === "en" ? finding.messageEn ?? finding.message : finding.message}</button>
            {#if finding.suggestedAction === "exclude" && !finding.userConfirmed}
              <button type="button" class="mynx-btn mynx-btn-danger" disabled={qcPhase === "running"} onclick={() => void applyQc([finding.id])}>{t("qpcr.confirmExclusions")}</button>
            {/if}
          </li>
        {/each}
      </ul>
    {/if}
  </section>
  {#if showAnalysis}<RunAnalysis document={editor.document} />{/if}
</section>
