<script lang="ts">
  import { t } from "../../../app/i18n.svelte";
  import { tasksCancel, CommandError } from "../../../app/tauri.js";
  import type { RunDocument } from "../../../lib/contracts/generated/qpcr_run/RunDocument.js";
  import type { RunTableColumns } from "../../../lib/contracts/generated/qpcr_run/RunTableColumns.js";
  import type { RunTablePreview } from "../../../lib/contracts/generated/qpcr_run/RunTablePreview.js";
  import type { PlateFormat } from "../../../lib/contracts/generated/qpcr_run/PlateFormat.js";
  import { qpcrImportMappedTable, qpcrPreviewRunTable } from "../client.js";

  let { path, onImport, onClose }: {
    path: string; onImport: (document: RunDocument) => void; onClose: () => void;
  } = $props();

  const blankColumns: RunTableColumns = {
    well: null, sample: null, target: null, cq: null, channel: null, role: null,
    cycle: null, temperature: null, rfu: null,
  };
  const fields = [
    ["well", "mapWell"], ["sample", "sample"], ["target", "target"], ["cq", "mapCq"],
    ["channel", "runChannel"], ["role", "role"], ["cycle", "mapCycle"],
    ["temperature", "mapTemp"], ["rfu", "mapSignal"],
  ] as const;
  let preview = $state.raw<RunTablePreview | null>(null);
  let header = $state(0);
  let columns = $state<RunTableColumns>({ ...blankColumns });
  let plate = $state<PlateFormat | null>(null);
  let phase = $state<"idle" | "running" | "success" | "error" | "cancelled">("idle");
  let error = $state("");
  let jobId = $state<number | null>(null);
  const offset = $derived(Math.max(0, ...((preview?.rows ?? []).map((row) => row.length))));
  const columnOptions = $derived(Array.from({ length: offset }, (_, index) => ({
    index,
    name: preview?.rows[header]?.[index] || t("qpcr.mapColumn", { number: index + 1 }),
  })));
  const sampleRows = $derived(preview?.rows.slice(header + 1, header + 6) ?? []);
  const validMapping = $derived(
    new Set(Object.values(columns).filter((item) => item !== null)).size
      === Object.values(columns).filter((item) => item !== null).length
    && (columns.cq !== null || (columns.rfu !== null && (columns.cycle !== null || columns.temperature !== null))),
  );

  $effect(() => {
    const source = path;
    void openPreview(source, null);
  });

  function onStarted(id: number): void {
    jobId = id;
  }

  function handleError(reason: unknown): void {
    if (reason instanceof CommandError && reason.code === "cancelled") {
      phase = "cancelled";
      return;
    }
    phase = "error";
    error = reason instanceof Error ? reason.message : String(reason);
  }

  async function openPreview(source: string, sheet: string | null): Promise<void> {
    phase = "running";
    jobId = null;
    error = "";
    try {
      const result = await qpcrPreviewRunTable(source, sheet, onStarted);
      preview = result;
      header = result.suggestedMapping?.headerRow ?? 0;
      columns = { ...blankColumns, ...result.suggestedMapping?.columns };
      phase = "success";
    } catch (reason) {
      handleError(reason);
    } finally {
      jobId = null;
    }
  }

  function selectHeader(index: number): void {
    header = index;
    columns = index === preview?.suggestedMapping?.headerRow
      ? { ...preview.suggestedMapping.columns }
      : { ...blankColumns };
  }

  async function importTable(): Promise<void> {
    if (!preview || !validMapping) return;
    phase = "running";
    jobId = null;
    error = "";
    try {
      const result = await qpcrImportMappedTable(path, {
        sheet: preview.sheet, headerRow: header, columns: { ...columns }, plate,
      }, onStarted);
      phase = "success";
      onImport(result);
    } catch (reason) {
      handleError(reason);
    } finally {
      jobId = null;
    }
  }
</script>

<section class="min-w-0 space-y-3 rounded-md border border-border p-3" aria-label={t("qpcr.mapTable")}>
  <div class="flex flex-wrap items-center gap-2">
    <h3 class="text-callout font-semibold">{t("qpcr.mapTable")}</h3>
    {#if phase === "running" && jobId !== null}
      <button type="button" class="mynx-btn ml-auto" onclick={() => void tasksCancel(jobId!)}>{t("qpcr.rawImportCancel")}</button>
    {/if}
    <button type="button" class="mynx-btn ml-auto" disabled={phase === "running"} onclick={onClose}>{t("window.close")}</button>
  </div>
  {#if preview}
    <fieldset class="grid gap-2 sm:grid-cols-2 xl:grid-cols-3" disabled={phase === "running"}>
      {#if preview.sheetNames.length > 1}
        <label class="flex min-w-0 flex-col gap-1">
          {t("qpcr.sheet")}
          <select class="mynx-input" value={preview.sheet} onchange={(event) => void openPreview(path, event.currentTarget.value)}>
            {#each preview.sheetNames as sheet (sheet)}<option value={sheet}>{sheet}</option>{/each}
          </select>
        </label>
      {/if}
      <label class="flex min-w-0 flex-col gap-1">
        {t("qpcr.mapHeader")}
        <select class="mynx-input" value={header} onchange={(event) => selectHeader(Number(event.currentTarget.value))}>
          {#each preview.rows as row, index (index)}
            <option value={index}>{t("qpcr.mapRow", { number: index + 1 })} · {row.slice(0, 4).join(" | ")}</option>
          {/each}
        </select>
      </label>
      <label class="flex min-w-0 flex-col gap-1">
        {t("qpcr.runFormat")}
        <select class="mynx-input" bind:value={plate}>
          <option value={null}>{t("qpcr.mapAuto")}</option>
          <option value="wells96">{t("qpcr.wells96")}</option>
          <option value="wells384">{t("qpcr.wells384")}</option>
        </select>
      </label>
      {#each fields as [field, label] (field)}
        <label class="flex min-w-0 flex-col gap-1">
          {t(`qpcr.${label}`)}
          <select class="mynx-input" bind:value={columns[field]}>
            <option value={null}>{t("qpcr.mapSkip")}</option>
            {#each columnOptions as option (option.index)}
              <option value={option.index}>{option.index + 1} · {option.name}</option>
            {/each}
          </select>
        </label>
      {/each}
    </fieldset>
    <div class="overflow-x-auto">
      <table class="w-full text-left text-footnote">
        <caption class="sr-only">{t("qpcr.previewData")}</caption>
        <thead>
          <tr>
            {#each fields.filter(([field]) => columns[field] !== null) as [field, label] (field)}
              <th scope="col" class="border-b border-border p-2">{t(`qpcr.${label}`)}</th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each sampleRows as row, index (index)}
            <tr>
              {#each fields.filter(([field]) => columns[field] !== null) as [field] (field)}
                <td class="border-b border-border p-2">{row[columns[field] ?? -1] || "—"}</td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    <button type="button" class="mynx-btn" disabled={!validMapping || phase === "running"} onclick={() => void importTable()}>{t("qpcr.mapImport")}</button>
  {/if}
  {#if phase === "running"}
    <progress class="w-full" aria-label={t("qpcr.executing")}></progress>
  {:else if phase === "error"}
    <p class="text-footnote text-danger" role="alert">{t("qpcr.rawImportFailed", { detail: error })}</p>
  {:else if phase === "cancelled"}
    <p role="status" class="text-footnote">{t("status.cancelled")}</p>
    {#if !preview}
      <button type="button" class="mynx-btn" onclick={() => void openPreview(path, null)}>{t("qpcr.open")}</button>
    {/if}
  {/if}
</section>
