<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { t } from "../../../app/i18n.svelte";
  import { app, pushToast } from "../../../app/state.svelte";
  import CopyableText from "../../../components/CopyableText.svelte";
  import type { RunCalculation } from "../../../lib/contracts/generated/qpcr_run/RunCalculation.js";
  import type { RunDocument } from "../../../lib/contracts/generated/qpcr_run/RunDocument.js";
  import type { QpcrExperimentDocument } from "../../../lib/contracts/generated/qpcr_run/QpcrExperimentDocument.js";
  import { qpcrCalculateExperiment, qpcrCalculateRun, qpcrInjectCharts, workerRenderWorkbook, writeFileBytes } from "../client.js";
  import { qpcrRunAnalysisRecord } from "../analysis-template.js";
  import { setCalculatedPlot } from "../plot-data.svelte.js";
  import { baseName, qpcr } from "../state.svelte";
  import { targetFor, wellLabel } from "./state.svelte.js";

  let { document, experiment }: { document?: RunDocument; experiment?: QpcrExperimentDocument } = $props();
  const id = $props.id();
  let channelChoice = $state("");
  let referenceChannelChoice = $state("");
  let referenceChoice = $state("");
  let controlChoice = $state("");
  let geneChoice = $state("");
  let completed = $state.raw<{ input: typeof input; value: RunCalculation; calculatedAt: string } | null>(null);
  let failed = $state.raw<{ input: typeof input; message: string } | null>(null);
  let saved = $state.raw<{ calculation: RunCalculation; path: string } | null>(null);
  let exporting = $state(false);
  let exportError = $state("");

  const documents = $derived(experiment?.plates.map((plate) => plate.document) ?? (document ? [document] : []));
  const channels = $derived([...new Set(documents.flatMap((item) => item.wells.flatMap((well) => Object.keys(well.cqChannels))))]);
  const channel = $derived(
    channels.length === 1 ? channels[0] : (channels.includes(channelChoice) ? channelChoice : ""),
  );
  const referenceChannel = $derived(
    channels.length > 1 && channels.includes(referenceChannelChoice) ? referenceChannelChoice : channel,
  );
  const assignments = $derived(documents.flatMap((item) => item.wells.flatMap((well) => {
    const assignment = item.assignments.wells[wellLabel(well.position)];
    return assignment?.taskType === "unknown"
      ? Object.keys(well.cqChannels).map((channel) => ({
          channel, sample: assignment.sampleName, target: targetFor(assignment, channel),
          reference: assignment.isReferenceGene && (assignment.referenceChannels?.includes(channel) ?? true),
          calibrator: assignment.isCalibratorSample,
        }))
      : [];
  })));
  const references = $derived([...new Set(assignments.filter((item) => item.channel === referenceChannel)
    .map((item) => item.target).filter((name) => name.trim()))]);
  const controls = $derived([...new Set(assignments.filter((item) => item.channel === channel)
    .map((item) => item.sample).filter((name) => name.trim()))]);
  const markedReferences = $derived([...new Set(assignments
    .filter((item) => item.channel === referenceChannel && item.reference && item.target.trim())
    .map((item) => item.target))]);
  const markedControls = $derived([...new Set(assignments
    .filter((item) => item.channel === channel && item.calibrator && item.sample.trim())
    .map((item) => item.sample))]);
  const referenceGene = $derived(
    references.includes(referenceChoice)
      ? referenceChoice
      : (markedReferences.length === 1 ? markedReferences[0] : ""),
  );
  const controlGroup = $derived(
    controls.includes(controlChoice)
      ? controlChoice
      : (markedControls.length === 1 ? markedControls[0] : ""),
  );
  const input = $derived(
    channels.includes(channel) && references.includes(referenceGene) && controls.includes(controlGroup)
      ? { document, experiment, documents, channel, referenceChannel, referenceGene, controlGroup }
      : null,
  );
  const current = $derived(completed?.input === input ? completed : null);
  const currentError = $derived(failed?.input === input ? failed.message : "");
  const series = $derived(current?.value.result.chartSeries ?? []);
  const visibleSeries = $derived(series.find((item) => item.geneName === geneChoice) ?? series[0]);
  const scale = $derived(Math.max(1, ...(visibleSeries?.points.map((point) => point.avg) ?? [])));
  const fileStem = $derived(Array.from((experiment?.name.trim() || baseName(documents[0]?.metadata.sourceFile ?? "qpcr-experiment").replace(/\.[^.]+$/, ""))
    .replace(/[<>:"/\\|?*]/g, "-"), (character) => character.charCodeAt(0) <= 31 ? "-" : character)
    .join("").slice(0, 80) || "qpcr-experiment");
  const partialChannelCoverage = $derived(experiment !== undefined && documents.filter((item) =>
    item.wells.some((well) => Object.hasOwn(well.cqChannels, channel))).length < documents.length);
  const missingCalibratorPlates = $derived(experiment !== undefined && documents.filter((item) =>
    item.wells.some((well) => Object.keys(well.cqChannels).includes(channel)) &&
    !item.wells.some((well) => item.assignments.wells[wellLabel(well.position)]?.sampleName === controlGroup &&
      item.assignments.wells[wellLabel(well.position)]?.taskType === "unknown" && Object.hasOwn(well.cqChannels, channel))).length);
  const missingReferencePlates = $derived(experiment !== undefined && documents.filter((item) =>
    item.wells.some((well) => Object.hasOwn(well.cqChannels, referenceChannel)) &&
    !item.wells.some((well) => {
      const assignment = item.assignments.wells[wellLabel(well.position)];
      return assignment?.taskType === "unknown" && targetFor(assignment, referenceChannel) === referenceGene &&
        Object.hasOwn(well.cqChannels, referenceChannel);
    })).length);
  const workbookPath = $derived(saved && saved.calculation === current?.value ? saved.path : "");

  $effect(() => {
    const request = input;
    if (!request) return;
    let active = true;
    const timer = setTimeout(async () => {
      try {
        const value = request.experiment
          ? await qpcrCalculateExperiment(request.experiment, request.channel, request.referenceGene, request.controlGroup, request.referenceChannel)
          : request.document
            ? await qpcrCalculateRun(request.document, request.channel, request.referenceGene, request.controlGroup, request.referenceChannel)
            : null;
        if (!value) throw new Error("No qPCR run is available for analysis.");
        if (active) {
          completed = { input: request, value, calculatedAt: new Date().toISOString() };
          void setCalculatedPlot(value.result.patch, request.referenceGene, "control-relative",
            request.documents[0]?.metadata.sourceFile ?? "", false);
        }
      } catch (error) {
        if (active) failed = { input: request, message: error instanceof Error ? error.message : String(error) };
      }
    }, 180);
    return () => {
      active = false;
      clearTimeout(timer);
    };
  });

  async function exportResult(kind: "workbook" | "record"): Promise<void> {
    const calculation = current;
    const request = calculation?.input;
    if (exporting || !calculation || !request) return;
    const currentWorkbookPath = workbookPath;
    exporting = true;
    exportError = "";
    let writtenPath = "";
    try {
      const extension = kind === "workbook" ? "xlsx" : "md";
      const path = await save({
        defaultPath: `${fileStem}-qpcr-analysis.${extension}`,
        filters: [{ name: extension.toUpperCase(), extensions: [extension] }],
      });
      if (!path) return;
      if (kind === "record") {
        const record = qpcrRunAnalysisRecord(app.language, request, calculation.calculatedAt, currentWorkbookPath);
        await writeFileBytes(path, new TextEncoder().encode(record).buffer);
        pushToast("success", t("qpcr.recordExported"));
        return;
      }
      const { result, repeatCount } = calculation.value;
      const { bytes } = await workerRenderWorkbook(result.patch);
      await writeFileBytes(path, bytes);
      writtenPath = path;
      saved = { calculation: calculation.value, path };
      await qpcrInjectCharts({
        v: result.v,
        filePath: path,
        series: result.chartSeries,
        ...(result.summaryChartSeries ? { summarySeries: result.summaryChartSeries } : {}),
        repeatCount,
        colorHex: qpcr.chartColor,
        method: "control-relative",
        controlGroup: request.controlGroup,
      });
      pushToast("success", t("qpcr.runWorkbookSaved"));
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      exportError = writtenPath
        ? t("qpcr.runChartExportFailed", { path: writtenPath, detail })
        : t("qpcr.runExportFailed", { detail });
    } finally {
      exporting = false;
    }
  }

  function formatNumber(value: number): string {
    return Number(value.toPrecision(4)).toString();
  }

  function displayTarget(sheet: string): string {
    const result = current?.value;
    return result?.targetNames?.[result.result.geneSheetNames.indexOf(sheet)] ?? sheet;
  }
</script>

<section class="flex min-w-0 flex-col gap-3 border-t border-border pt-3" aria-labelledby={`${id}-title`}>
  <h3 id={`${id}-title`} class="text-callout font-semibold">ΔΔCt</h3>
  <p class="text-footnote text-text-secondary">{t("qpcr.runPairing")}</p>
  {#if experiment}
    <p class="text-footnote text-text-secondary">{t("qpcr.experimentPairingHint")}</p>
    {#if partialChannelCoverage}<p class="text-footnote text-warning" role="status">{t("qpcr.experimentChannelCoverage")}</p>{/if}
    {#if missingCalibratorPlates}<p class="text-footnote text-warning" role="status">{t("qpcr.experimentCalibratorCoverage", { sample: controlGroup })}</p>{/if}
    {#if missingReferencePlates}<p class="text-footnote text-warning" role="status">{t("qpcr.experimentReferenceCoverage", { target: referenceGene })}</p>{/if}
  {/if}
  <div class="grid gap-2 lg:grid-cols-3">
    <label for={`${id}-channel`} class="flex min-w-0 flex-col gap-1">
      <span>{t("qpcr.runChannel")}</span>
      <select id={`${id}-channel`} class="mynx-input" value={channel} onchange={(event) => (channelChoice = event.currentTarget.value)} disabled={channels.length < 2}>
        <option value="">—</option>
        {#each channels as name (name)}<option value={name}>{name}</option>{/each}
      </select>
    </label>
    <label for={`${id}-reference`} class="flex min-w-0 flex-col gap-1">
      <span>{t("qpcr.referenceGene")}</span>
      <select id={`${id}-reference`} class="mynx-input" value={referenceGene} onchange={(event) => (referenceChoice = event.currentTarget.value)} disabled={references.length === 0}>
        <option value="">—</option>
        {#each references as name (name)}<option value={name}>{name}</option>{/each}
      </select>
    </label>
    <label for={`${id}-control`} class="flex min-w-0 flex-col gap-1">
      <span>{t("qpcr.controlGroup")}</span>
      <select id={`${id}-control`} class="mynx-input" value={controlGroup} onchange={(event) => (controlChoice = event.currentTarget.value)} disabled={controls.length === 0}>
        <option value="">—</option>
        {#each controls as name (name)}<option value={name}>{name}</option>{/each}
      </select>
    </label>
    {#if channels.length > 1}
      <label for={`${id}-reference-channel`} class="flex min-w-0 flex-col gap-1">
        <span>{t("qpcr.referenceChannel")}</span>
        <select id={`${id}-reference-channel`} class="mynx-input" value={referenceChannelChoice}
          onchange={(event) => { referenceChannelChoice = event.currentTarget.value; referenceChoice = ""; }}>
          <option value="">{channel || "—"}</option>
          {#each channels as name (name)}<option value={name}>{name}</option>{/each}
        </select>
      </label>
    {/if}
  </div>
  {#if currentError}
    <p class="text-footnote text-danger" role="alert">{t("qpcr.runAnalysisFailed", { detail: currentError })}</p>
  {:else if current}
    {#if visibleSeries}
      <label for={`${id}-gene`} class="flex min-w-0 flex-col gap-1 self-start">
        <span>{t("qpcr.target")}</span>
        <select id={`${id}-gene`} class="mynx-input" value={visibleSeries.geneName} onchange={(event) => (geneChoice = event.currentTarget.value)}>
          {#each series as item (item.geneName)}<option value={item.geneName}>{displayTarget(item.geneName)}</option>{/each}
        </select>
      </label>
      <ul class="space-y-2" aria-label={t("qpcr.runRelativeExpression")}>
        {#each visibleSeries.points as point (point.name)}
          <li class="grid items-center gap-1 text-footnote sm:grid-cols-3">
            <span class="mynx-truncate" title={point.name}>{point.name}</span>
            <span class="h-2 overflow-hidden rounded-full bg-surface-2" aria-hidden="true">
              <span class="block h-full rounded-full bg-accent" style:width={`${100 * point.avg / scale}%`}></span>
            </span>
            <span>{formatNumber(point.avg)} ± {formatNumber(point.stdev)}</span>
          </li>
        {/each}
      </ul>
    {/if}
    <div class="flex flex-wrap gap-2">
      <button type="button" class="mynx-btn" onclick={() => void exportResult("workbook")} disabled={exporting}>{t("qpcr.runExportWorkbook")}</button>
      <button type="button" class="mynx-btn" onclick={() => void exportResult("record")} disabled={exporting}>{t("qpcr.exportRecord")}</button>
    </div>
    {#if workbookPath}<CopyableText text={workbookPath} />{/if}
  {:else if input}
    <progress class="w-full" aria-label={t("qpcr.calculating")}></progress>
  {/if}
  {#if exportError}<p class="text-footnote text-danger" role="alert">{exportError}</p>{/if}
</section>
