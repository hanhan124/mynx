<script lang="ts">
  import IconAlertTriangle from "@tabler/icons-svelte/icons/alert-triangle";
  import IconArrowLeft from "@tabler/icons-svelte/icons/arrow-left";
  import IconCheck from "@tabler/icons-svelte/icons/check";
  import IconDatabase from "@tabler/icons-svelte/icons/database";
  import IconFlask from "@tabler/icons-svelte/icons/flask";
  import IconFolderOpen from "@tabler/icons-svelte/icons/folder-open";
  import IconGitCompare from "@tabler/icons-svelte/icons/git-compare";
  import IconPlayerPlay from "@tabler/icons-svelte/icons/player-play";
  import IconPlus from "@tabler/icons-svelte/icons/plus";
  import IconSparkles from "@tabler/icons-svelte/icons/sparkles";
  import IconTrash from "@tabler/icons-svelte/icons/trash";
  import IconUsersGroup from "@tabler/icons-svelte/icons/users-group";
  import { t } from "../../app/i18n.svelte";
  import { pushToast } from "../../app/state.svelte";
  import { openPath } from "../../app/tauri.js";
  import InfoTip from "../../components/InfoTip.svelte";
  import Switch from "../../components/Switch.svelte";
  import type { ComparisonMode } from "../../lib/contracts/generated/rnaseq/ComparisonMode.js";
  import { confirmDialog } from "./client.js";
  import {
    detectBatchConfounding,
    comparisonHasMultipleBatchLevels,
    effectiveComparisonEngine,
    formatFoldChange,
    inferGroupsFromSamples,
    replicationRegimeOf,
    validComparisonsOf,
  } from "./model.js";
  import {
    addComparison,
    applyAutoGroups,
    checkRDependencies,
    clearAllComparisons,
    clearAllGroups,
    createIndividualGroups,
    generateAllPairwise,
    generateAllVsControl,
    goStep,
    missingBatchSamples,
    pickOutputDir,
    removeComparison,
    resetOutputDirToInput,
    rnaseq,
    startRun,
    updateComparison,
    updateConfig,
  } from "./state.svelte";

  /**
   * Stage 2 — Differential Expression Design.
   * Left: Comparison matrix builder + real-time Batch x Group confounding check.
   * Right: Contextual statistical model inspector with progressive disclosure.
   */

  const COMPARISON_MODES: ComparisonMode[] = ["auto", "replicate", "noreplicate"];
  const THRESHOLD_PRESETS = [
    { label: "Padj < 0.05 · |FC| ≥ 2×", padj: 0.05, log2fc: 1.0 },
    { label: "Padj < 0.01 · |FC| ≥ 2.8×", padj: 0.01, log2fc: 1.5 },
    { label: "Padj < 0.05 · |FC| ≥ 1.5×", padj: 0.05, log2fc: 0.58 },
  ];
  const BCV_PRESETS = [
    { labelKey: "rnaseq.bcvHuman", value: 0.4 },
    { labelKey: "rnaseq.bcvModel", value: 0.1 },
    { labelKey: "rnaseq.bcvTech", value: 0.01 },
  ];

  const cfg = $derived(rnaseq.config);
  const allSamples = $derived(
    rnaseq.importData?.sampleCols ?? Array.from(new Set(Object.values(cfg.groups).flat())),
  );
  const groupNames = $derived(
    Object.keys(cfg.groups).filter((g) => (cfg.groups[g]?.length ?? 0) > 0),
  );
  const comps = $derived(validComparisonsOf(cfg));
  const dataReady = $derived(Boolean(cfg.data_file || rnaseq.importData));
  const assignedCount = $derived(Object.values(cfg.groups).flat().length);
  const missingBatches = $derived(missingBatchSamples());
  const confounding = $derived(detectBatchConfounding(cfg));

  const compInfos = $derived(
    cfg.comparisons.map((c) => effectiveComparisonEngine(c, cfg)),
  );
  const regimeInfo = $derived(replicationRegimeOf(cfg));
  const running = $derived(rnaseq.status === "running");
  const fixedBcvBatchConflict = $derived(
    cfg.de.use_batch && cfg.comparisons.some(
      (comparison, index) => compInfos[index]?.path === "noreplicate" &&
        comparisonHasMultipleBatchLevels(comparison, cfg),
    ),
  );
  const designReady = $derived(
    dataReady && groupNames.length >= 2 && comps.length >= 1 && missingBatches.length === 0 &&
      compInfos.every((info) => info.path !== "invalid") && !fixedBcvBatchConflict &&
      (compInfos.every((info) => info.path !== "noreplicate") ||
        (Number.isFinite(cfg.de.bcv) && cfg.de.bcv > 0)),
  );

  let controlPicker = $state("");

  $effect(() => {
    if (!controlPicker && groupNames.length > 0) {
      controlPicker = groupNames[0];
    } else if (controlPicker && !groupNames.includes(controlPicker)) {
      controlPicker = groupNames[0] ?? "";
    }
  });

  function num(raw: string, fallback: number, min = 0, max = Number.POSITIVE_INFINITY): number {
    if (raw.trim() === "") return fallback;
    const value = Number(raw);
    if (!Number.isFinite(value)) return fallback;
    return Math.min(max, Math.max(min, value));
  }

  function intNum(raw: string, fallback: number, min = 0, max = 1_000_000): number {
    return Math.round(num(raw, fallback, min, max));
  }

  function handleQuickAutoGroup(): void {
    if (allSamples.length === 0) return;
    const inferred = inferGroupsFromSamples(allSamples);
    applyAutoGroups(inferred);
    pushToast(
      "success",
      t("rnaseq.autoGrouped", {
        groups: Object.keys(inferred).length,
        samples: allSamples.length,
      }),
    );
  }

  function handleQuickNoRepGroups(): void {
    if (allSamples.length === 0) return;
    const count = createIndividualGroups(allSamples);
    pushToast("success", t("rnaseq.eachOwnGroupToast", { count }));
  }

  async function handleClearAllGroups(): Promise<void> {
    if (groupNames.length === 0) return;
    const ok = await confirmDialog({
      title: t("rnaseq.clearGroupsTitle"),
      message: t("rnaseq.clearGroupsConfirm", { count: groupNames.length }),
      kind: "warning",
    });
    if (!ok) return;
    clearAllGroups();
    pushToast("info", t("rnaseq.groupsClearedToast"));
  }

  function handleAllVsControl(): void {
    const added = generateAllVsControl(controlPicker);
    if (added > 0) {
      pushToast("success", t("rnaseq.comparisonsGenerated", { count: added }));
    } else {
      pushToast("info", t("rnaseq.comparisonsAlreadyExist"));
    }
  }

  function handleAllPairwise(): void {
    const added = generateAllPairwise();
    if (added > 0) {
      pushToast("success", t("rnaseq.comparisonsGenerated", { count: added }));
    } else {
      pushToast("info", t("rnaseq.comparisonsAlreadyExist"));
    }
  }

  function setShrink(next: typeof cfg.de.shrink): void {
    cfg.de.shrink = next;
    void checkRDependencies();
  }

  function setMethod(next: "deseq2" | "edger" | "limma_voom"): void {
    cfg.de.method = next;
    void checkRDependencies();
  }

  function setRunName(value: string): void {
    updateConfig((draft) => {
      draft.run_name = value;
    });
  }

  async function runDeAndOpenResults(): Promise<void> {
    if (await startRun(["de"])) {
      rnaseq.step = "results";
      rnaseq.resultsTab = "overview";
    }
  }
</script>

<div class="grid grid-cols-1 gap-3 lg:grid-cols-[minmax(0,1fr)_340px]">
  <!-- ── Left: Design Health + Comparison Builder + Confounding Matrix ── -->
  <div class="flex min-w-0 flex-col gap-3">
    <!-- Design readiness & Current Groups Overview -->
    <section class="mynx-card flex flex-col gap-2.5 px-3 py-2.5">
      <div class="flex flex-wrap items-center gap-2">
        <span
          class="mynx-badge {designReady ? 'mynx-badge-success' : 'mynx-badge-queued'}"
        >
          {#if designReady}
            <IconCheck size={12} stroke={2} aria-hidden="true" />
            {t("rnaseq.designReadyShort")}
          {:else}
            {t("rnaseq.designIncompleteShort")}
          {/if}
        </span>
        <span class="mynx-chip mynx-num">
          {groupNames.length} {t("rnaseq.summaryGroups")}
        </span>
        <span class="mynx-chip mynx-num">
          {assignedCount} {t("rnaseq.summarySamples")}
        </span>
        <span class="mynx-chip mynx-num">
          {comps.length} {t("rnaseq.summaryComparisons")}
        </span>
        <div class="ml-auto flex flex-wrap items-center gap-1.5">
          {#if groupNames.length > 0}
            <button
              type="button"
              class="mynx-btn mynx-btn-danger h-7 px-2 text-footnote"
              onclick={() => void handleClearAllGroups()}
            >
              <IconTrash size={12} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.clearGroupsBtn")}
            </button>
          {/if}
          <button
            type="button"
            class="mynx-btn h-7 px-2 text-footnote"
            onclick={() => goStep("import")}
          >
            {t("rnaseq.editGroupsInStep1")}
          </button>
        </div>
      </div>

      {#if groupNames.length > 0}
        <div class="flex flex-wrap items-center gap-1.5 border-t border-separator pt-2">
          {#each groupNames as g (g)}
            {@const members = cfg.groups[g] ?? []}
            {@const isSingle = members.length === 1}
            <span
              class="inline-flex items-center gap-1.5 rounded-lg border px-2 py-1 text-footnote {isSingle
                ? 'border-warning/40 bg-warning/5'
                : 'border-border bg-surface-2/40'}"
              title={members.map((s) => cfg.sample_labels[s]?.trim() || s).join(", ")}
            >
              <span class="font-medium text-text">{g}</span>
              <span class="mynx-num text-caption2 {isSingle ? 'text-warning' : 'text-text-secondary'}">
                {isSingle ? t("rnaseq.groupSingleRepTag") : `n=${members.length}`}
              </span>
            </span>
          {/each}
        </div>
      {/if}
      {#if groupNames.length < 2}
        <div class="flex flex-wrap items-center gap-2 border-t border-separator pt-2">
          <p class="min-w-0 flex-1 text-footnote text-text-secondary">
            {t("rnaseq.designNoGroupsQuickHint")}
          </p>
          {#if allSamples.length >= 2}
            <button
              type="button"
              class="mynx-btn h-7 px-2 text-footnote"
              title={t("rnaseq.autoGroupHint")}
              onclick={handleQuickAutoGroup}
            >
              <IconSparkles size={12} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.autoGroupBtn")}
            </button>
            <button
              type="button"
              class="mynx-btn h-7 px-2 text-footnote"
              title={t("rnaseq.oneClickNoRepHint")}
              onclick={handleQuickNoRepGroups}
            >
              <IconUsersGroup size={12} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.oneClickNoRepBtn")}
            </button>
          {/if}
        </div>
      {/if}
    </section>

    <!-- Active Replication Path Banner (3-mode routing clarity) -->
    {#if regimeInfo.regime !== "none"}
      <section
        class="mynx-card flex flex-wrap items-start gap-2.5 px-3 py-2.5 {regimeInfo.regime ===
        'all_noreplicate'
          ? 'border-warning/40 bg-warning/5'
          : regimeInfo.regime === 'mixed'
            ? 'border-accent/40 bg-accent/5'
            : 'border-success/40 bg-success/5'}"
      >
        <div class="flex min-w-0 flex-1 flex-col gap-0.5">
          <div class="flex flex-wrap items-center gap-2">
            <span
              class="mynx-badge {regimeInfo.regime === 'all_replicate'
                ? 'mynx-badge-success'
                : regimeInfo.regime === 'all_noreplicate'
                  ? 'mynx-badge-queued'
                  : 'mynx-badge-running'}"
            >
              {regimeInfo.regime === "all_replicate"
                ? t("rnaseq.regimeBannerReplicateTitle")
                : regimeInfo.regime === "all_noreplicate"
                  ? t("rnaseq.regimeBannerNoReplicateTitle")
                  : t("rnaseq.regimeBannerMixedTitle")}
            </span>
            <span class="mynx-mono text-caption2 text-text-secondary">
              {regimeInfo.regime === "all_replicate"
                ? cfg.de.method === "edger"
                  ? "edgeR QLF"
                  : cfg.de.method === "limma_voom"
                    ? "limma-voom"
                    : "DESeq2 Wald"
                : regimeInfo.regime === "all_noreplicate"
                  ? `edgeR exactTest (BCV=${cfg.de.bcv})`
                  : `${cfg.de.method === "edger" ? "edgeR QLF" : cfg.de.method === "limma_voom" ? "limma-voom" : "DESeq2 Wald"} + edgeR exactTest`}
            </span>
          </div>
          <p class="text-footnote text-text-secondary">
            {#if regimeInfo.regime === "all_replicate"}
              {t("rnaseq.regimeBannerReplicateDesc", {
                count: regimeInfo.replicateComparisons || regimeInfo.replicateGroups,
              })}
            {:else if regimeInfo.regime === "all_noreplicate"}
              {t("rnaseq.regimeBannerNoReplicateDesc", {
                count: regimeInfo.noreplicateComparisons || regimeInfo.singleGroups,
                bcv: cfg.de.bcv,
              })}
            {:else}
              {t("rnaseq.regimeBannerMixedDesc", {
                rep: regimeInfo.replicateComparisons || regimeInfo.replicateGroups,
                norep: regimeInfo.noreplicateComparisons || regimeInfo.singleGroups,
              })}
            {/if}
          </p>
        </div>
      </section>
    {/if}

    {#if fixedBcvBatchConflict}
      <div class="flex flex-wrap items-start gap-2 rounded-xl border border-danger/30 bg-danger/5 px-3 py-2.5 text-callout text-danger" role="alert">
        <IconAlertTriangle size={15} stroke={1.75} class="mt-0.5 shrink-0" aria-hidden="true" />
        <span class="min-w-0 flex-1">{t("rnaseq.fixedBcvBatchConflict")}</span>
        <button
          type="button"
          class="mynx-btn mynx-btn-danger"
          onclick={() => (cfg.de.use_batch = false)}
        >
          {t("rnaseq.disableBatchAdjustment")}
        </button>
      </div>
    {/if}

    <!-- Comparison Builder -->
    <section class="mynx-card flex flex-col">
      <div class="flex flex-wrap items-center gap-2 border-b border-separator px-3 py-2">
        <IconGitCompare size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
        <span class="text-callout font-semibold">{t("rnaseq.comparisons")}</span>

        <div class="ml-auto flex flex-wrap items-center gap-1.5">
          {#if groupNames.length >= 2}
            <div class="flex items-center gap-1">
              <select
                class="mynx-input h-7 text-footnote"
                bind:value={controlPicker}
                aria-label={t("rnaseq.compControl")}
              >
                {#each groupNames as g (g)}
                  <option value={g}>{t("rnaseq.controlPrefix")}: {g}</option>
                {/each}
              </select>
              <button
                type="button"
                class="mynx-btn h-7 px-2 text-footnote"
                onclick={handleAllVsControl}
              >
                <IconSparkles size={12} stroke={1.75} aria-hidden="true" />
                {t("rnaseq.genAllVsControl")}
              </button>
            </div>
            <button
              type="button"
              class="mynx-btn h-7 px-2 text-footnote"
              onclick={handleAllPairwise}
            >
              {t("rnaseq.genAllPairwise")}
            </button>
          {/if}
          {#if cfg.comparisons.length > 1}
            <button
              type="button"
              class="mynx-btn mynx-btn-danger h-7 px-2 text-footnote"
              onclick={clearAllComparisons}
            >
              <IconTrash size={12} stroke={1.75} aria-hidden="true" />
              {t("common.clear")}
            </button>
          {/if}
          <button
            type="button"
            class="mynx-btn mynx-btn-primary h-7 px-2.5 text-footnote"
            disabled={groupNames.length < 2}
            onclick={() => addComparison()}
          >
            <IconPlus size={12} stroke={1.75} aria-hidden="true" />
            {t("rnaseq.addComparison")}
          </button>
        </div>
      </div>

      <div class="flex flex-col gap-2 p-3">
        <p class="text-footnote text-text-secondary">{t("rnaseq.comparisonsTip")}</p>

        {#if cfg.comparisons.length === 0}
          <div class="flex flex-col items-center gap-1.5 rounded-lg border border-dashed border-border p-6 text-center">
            <IconGitCompare size={22} stroke={1.5} class="text-text-secondary" aria-hidden="true" />
            <span class="text-callout font-medium">{t("rnaseq.noComparisons")}</span>
            {#if groupNames.length >= 2}
              <button type="button" class="mynx-btn mt-1" onclick={handleAllVsControl}>
                <IconSparkles size={13} stroke={1.75} aria-hidden="true" />
                {t("rnaseq.genAllVsControl")}
              </button>
            {/if}
          </div>
        {:else}
          <div class="flex flex-col gap-2">
            {#each cfg.comparisons as comparison, i (i)}
              {@const info = compInfos[i]}
              {@const invalid = info.path === "invalid"}
              <div
                class="flex flex-col gap-2 rounded-lg border p-2.5 {invalid
                  ? 'border-danger/60 bg-danger/5'
                  : 'border-border bg-surface-2/30'}"
              >
                <div class="grid grid-cols-1 items-center gap-2 sm:grid-cols-[minmax(0,1.2fr)_minmax(0,1fr)_auto_minmax(0,1fr)_auto]">
                  <input
                    type="text"
                    class="mynx-input h-7"
                    value={comparison.name}
                    placeholder={comparison.case && comparison.control
                      ? `${comparison.case}_vs_${comparison.control}`
                      : t("rnaseq.compName")}
                    aria-label={t("rnaseq.compName")}
                    oninput={(e) => updateComparison(i, { name: e.currentTarget.value })}
                  />
                  <select
                    class="mynx-input h-7"
                    value={comparison.case}
                    aria-label={t("rnaseq.compCase")}
                    onchange={(e) => updateComparison(i, { case: e.currentTarget.value })}
                  >
                    <option value="">{t("rnaseq.compCase")}…</option>
                    {#each groupNames as name (name)}
                      <option value={name}>{name}</option>
                    {/each}
                  </select>
                  <span class="text-center text-footnote font-medium text-text-secondary">vs</span>
                  <select
                    class="mynx-input h-7"
                    value={comparison.control}
                    aria-label={t("rnaseq.compControl")}
                    onchange={(e) => updateComparison(i, { control: e.currentTarget.value })}
                  >
                    <option value="">{t("rnaseq.compControl")}…</option>
                    {#each groupNames as name (name)}
                      <option value={name}>{name}</option>
                    {/each}
                  </select>
                  <button
                    type="button"
                    class="mynx-btn mynx-btn-danger h-7 w-7 p-0"
                    aria-label={t("rnaseq.removeComparison")}
                    onclick={() => removeComparison(i)}
                  >
                    <IconTrash size={13} stroke={1.75} aria-hidden="true" />
                  </button>
                </div>

                <!-- Per-comparison effective statistical path transparency -->
                <div class="flex flex-wrap items-center gap-2 text-footnote">
                  {#if !invalid}
                    <span
                      class="mynx-badge {info.exploratory
                        ? 'mynx-badge-queued'
                        : 'mynx-badge-success'}"
                    >
                      {info.engineLabel}
                    </span>
                    <span class="mynx-num text-text-secondary">
                      n={info.nCase} vs n={info.nControl}
                    </span>
                    {#if info.exploratory}
                      <span class="text-warning">{t("rnaseq.exploratoryWarningShort")}</span>
                    {/if}
                  {:else}
                    <span class="text-danger">
                      {comparison.mode === "replicate" && info.nCase > 0 && info.nControl > 0
                        ? t("rnaseq.forcedReplicateNeedsSamples")
                        : t("rnaseq.compInvalidHint")}
                    </span>
                  {/if}
                  <div class="ml-auto flex items-center gap-1.5">
                    {#if info.nCase > 0 && info.nControl > 0}
                      <span class="text-caption2 text-text-secondary">{t("rnaseq.compModeLabel")}:</span>
                      <select
                        class="mynx-input h-6 text-footnote"
                        value={comparison.mode ?? "auto"}
                        aria-label={t("rnaseq.compPathAria")}
                        onchange={(e) =>
                          updateComparison(i, { mode: e.currentTarget.value as ComparisonMode })}
                      >
                        {#each COMPARISON_MODES as mode (mode)}
                          <option value={mode}>
                            {mode === "auto"
                              ? t("rnaseq.compModeAuto")
                              : mode === "replicate"
                                ? t("rnaseq.compModeReplicate")
                                : t("rnaseq.compModeNoreplicate")}
                          </option>
                        {/each}
                      </select>
                    {:else if !invalid}
                      <span class="text-caption2 text-text-secondary">
                        {t("rnaseq.compSingleRepFixed")}
                      </span>
                    {/if}
                  </div>
                </div>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    </section>

    <!-- Batch x Group Confounding Matrix (live statistical guard — replicate/mixed only) -->
    {#if confounding.hasBatch && regimeInfo.showReplicateControls}
      <section class="mynx-card flex flex-col">
        <div class="flex items-center gap-2 border-b border-separator px-3 py-2">
          <IconFlask size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
          <span class="text-callout font-semibold">{t("rnaseq.batchConfoundingTitle")}</span>
          <span
            class="mynx-badge ml-auto {confounding.confounded || confounding.noResidualDf || missingBatches.length > 0
              ? 'mynx-badge-error'
              : !cfg.de.use_batch || confounding.groupNames.length < 2 || confounding.batchNames.length < 2
                ? 'mynx-badge-queued'
                : 'mynx-badge-success'}"
          >
            {missingBatches.length > 0
              ? t("rnaseq.batchIncompleteBadge")
              : confounding.confounded
                ? t("rnaseq.batchConfoundedBadge")
                : confounding.noResidualDf
                  ? t("rnaseq.batchNoResidualDfBadge")
                : !cfg.de.use_batch
                  ? t("rnaseq.batchAdjustmentOffBadge")
                  : confounding.groupNames.length < 2
                    ? t("rnaseq.batchNeedGroupsBadge")
                    : confounding.batchNames.length < 2
                      ? t("rnaseq.batchOneLevelBadge")
                      : t("rnaseq.batchFullRankBadge")}
          </span>
        </div>
        <div class="flex flex-col gap-2.5 p-3">
          {#if missingBatches.length > 0}
            <p class="rounded-lg bg-warning/10 px-3 py-2 text-callout text-warning" role="alert">
              {t("rnaseq.batchMissing", {
                count: missingBatches.length,
                list: missingBatches.join(", "),
              })}
            </p>
          {/if}
          {#if confounding.confounded}
            <div class="flex items-start gap-2 rounded-lg bg-danger/10 px-3 py-2 text-callout text-danger" role="alert">
              <IconAlertTriangle size={15} stroke={1.75} class="mt-0.5 shrink-0" aria-hidden="true" />
              <span>{t("rnaseq.batchConfoundedWarning")}</span>
            </div>
          {/if}
          {#if confounding.noResidualDf}
            <div class="flex items-start gap-2 rounded-lg bg-danger/10 px-3 py-2 text-callout text-danger" role="alert">
              <IconAlertTriangle size={15} stroke={1.75} class="mt-0.5 shrink-0" aria-hidden="true" />
              <span>{t("rnaseq.batchNoResidualDfWarning")}</span>
            </div>
          {/if}
          {#if !confounding.confounded && !confounding.noResidualDf && missingBatches.length === 0}
            {#if !cfg.de.use_batch}
              <p class="rounded-lg bg-surface-2 px-3 py-2 text-footnote text-text-secondary" role="note">
                {t("rnaseq.batchAdjustmentOffHint")}
              </p>
            {:else if confounding.groupNames.length < 2}
              <p class="rounded-lg bg-surface-2 px-3 py-2 text-footnote text-text-secondary" role="note">
                {t("rnaseq.batchNeedGroupsHint")}
              </p>
            {:else if confounding.batchNames.length < 2}
              <p class="rounded-lg bg-surface-2 px-3 py-2 text-footnote text-text-secondary" role="note">
                {t("rnaseq.batchOneLevelHint")}
              </p>
            {/if}
          {/if}
          {#if confounding.groupNames.length > 0 && confounding.batchNames.length > 0}
            <div class="overflow-x-auto">
              <table class="w-full text-left text-footnote">
                <thead>
                  <tr class="border-b border-separator text-text-secondary">
                    <th class="px-2 py-1 font-medium">{t("rnaseq.colGroup")} \ {t("rnaseq.colBatch")}</th>
                    {#each confounding.batchNames as b (b)}
                      <th class="px-2 py-1 text-right font-medium">{b}</th>
                    {/each}
                  </tr>
                </thead>
                <tbody class="divide-y divide-separator">
                  {#each confounding.groupNames as g (g)}
                    <tr>
                      <td class="px-2 py-1 font-medium">{g}</td>
                      {#each confounding.batchNames as b (b)}
                        {@const cnt = confounding.counts[g]?.[b] ?? 0}
                        <td
                          class="mynx-num px-2 py-1 text-right {cnt === 0
                            ? 'text-text-tertiary'
                            : 'font-semibold text-text'}"
                        >
                          {cnt}
                        </td>
                      {/each}
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          {/if}
        </div>
      </section>
    {/if}
  </div>

  <!-- ── Right: Contextual Statistical Model Inspector ────────────────── -->
  <aside class="mynx-card flex flex-col self-start">
    <div class="flex items-center gap-2 border-b border-separator px-3 py-2">
      <IconFlask size={15} stroke={1.75} class="text-accent" aria-hidden="true" />
      <span class="text-callout font-semibold">{t("rnaseq.deParams")}</span>
    </div>

    <div class="flex flex-col divide-y divide-separator px-3">
      <!-- ── Regime-Specific Statistical Model Controls ────────────────── -->
      {#if regimeInfo.regime === "none"}
        <div class="flex flex-col gap-1.5 py-3">
          <span class="text-footnote font-semibold text-text-secondary">
            {t("rnaseq.awaitingGroupsHeading")}
          </span>
          <p class="text-caption2 text-text-secondary">
            {t("rnaseq.awaitingGroupsDesc")}
          </p>
        </div>
      {:else if regimeInfo.regime === "all_noreplicate"}
        <!-- PURE SINGLE-REPLICATE PATH: show ONLY edgeR exactTest + fixed BCV -->
        <div class="flex flex-col gap-2 py-3">
          <div class="flex items-center justify-between gap-2">
            <span class="flex items-center gap-1 text-footnote font-semibold text-warning">
              <span>{t("rnaseq.norepEngineHeading")}</span>
              <InfoTip text={t("rnaseq.tipNoRepEngine")} />
            </span>
            <span class="mynx-badge mynx-badge-queued">edgeR exactTest</span>
          </div>
          <p class="text-caption2 text-text-secondary">{t("rnaseq.norepEngineExplain")}</p>
        </div>

        <div class="flex flex-col gap-2 py-3">
          <span class="flex items-center gap-1 text-footnote font-semibold text-warning">
            <span>{t("rnaseq.deBcv")}</span>
            <InfoTip text={t("rnaseq.tipBcv")} />
          </span>
          <div class="flex flex-wrap gap-1">
            {#each BCV_PRESETS as bp (bp.value)}
              <button
                type="button"
                class="mynx-chip text-caption2 {cfg.de.bcv === bp.value
                  ? 'border-accent bg-accent/10 text-accent'
                  : ''}"
                onclick={() => (cfg.de.bcv = bp.value)}
              >
                {t(bp.labelKey)} ({bp.value})
              </button>
            {/each}
          </div>
          <input
            type="number"
            class="mynx-input mynx-num"
            min="0.001"
            step="0.05"
            value={cfg.de.bcv}
            aria-label={t("rnaseq.deBcv")}
            oninput={(e) => (cfg.de.bcv = num(e.currentTarget.value, cfg.de.bcv))}
          />
          <p class="text-caption2 text-text-secondary">{t("rnaseq.deBcvHint")}</p>
        </div>
      {:else}
        <!-- REPLICATE OR MIXED PATH: replicate engine controls -->
        <div class="flex flex-col gap-2 py-3">
          <div class="flex items-center justify-between gap-2">
            <span class="flex items-center gap-1 text-footnote font-semibold text-text-secondary">
              <span>
                {regimeInfo.regime === "mixed"
                  ? t("rnaseq.mixedReplicateSection", {
                      count: regimeInfo.replicateComparisons || regimeInfo.replicateGroups,
                    })
                  : t("rnaseq.deMethod")}
              </span>
              <InfoTip text={t("rnaseq.tipDeMethod")} />
            </span>
            {#if regimeInfo.regime === "mixed"}
              <span class="mynx-badge mynx-badge-success">n ≥ 2</span>
            {/if}
          </div>
          <div class="grid grid-cols-3 gap-1.5" role="radiogroup" aria-label={t("rnaseq.deMethod")}>
            {#each ["deseq2", "edger", "limma_voom"] as method (method)}
              <button
                type="button"
                role="radio"
                aria-checked={cfg.de.method === method}
                class="flex flex-col items-start rounded-lg border px-2 py-2 text-left transition-colors {cfg.de.method ===
                method
                  ? 'border-accent bg-selected'
                  : 'border-border hover:bg-hover'}"
                onclick={() => setMethod(method as "deseq2" | "edger" | "limma_voom")}
              >
                <span class="text-footnote font-semibold">
                  {method === "deseq2" ? "DESeq2" : method === "edger" ? "edgeR" : "limma-voom"}
                </span>
                <span class="text-caption2 text-text-secondary">
                  {method === "deseq2" ? "Wald" : method === "edger" ? "QLF" : "eBayes"}
                </span>
              </button>
            {/each}
          </div>
          <label class="mt-1 flex flex-col gap-1">
            <span class="flex items-center gap-1 text-caption2 font-medium text-text-secondary">
              <span>{t("rnaseq.deModelingScope")}</span>
              <InfoTip text={t("rnaseq.tipDeModelingScope")} />
            </span>
            <select
              class="mynx-input h-7"
              value={cfg.de.modeling_scope}
              aria-label={t("rnaseq.deModelingScope")}
              onchange={(e) => (cfg.de.modeling_scope = e.currentTarget.value)}
            >
              <option value="global">{t("rnaseq.modelingGlobal")}</option>
              <option value="pairwise">{t("rnaseq.modelingPairwise")}</option>
            </select>
          </label>
          <p class="text-caption2 text-warning">{t("rnaseq.designAssumptionShort")}</p>

          <!-- Conditional: DESeq2 LFC shrinkage -->
          {#if cfg.de.method === "deseq2"}
            <label class="mt-1 flex flex-col gap-1">
              <span class="flex items-center gap-1 text-caption2 font-medium text-text-secondary">
                <span>{t("rnaseq.deShrink")}</span>
                <InfoTip text={t("rnaseq.tipShrink")} />
              </span>
              <select
                class="mynx-input"
                value={cfg.de.shrink}
                aria-label={t("rnaseq.deShrink")}
                onchange={(e) => setShrink(e.currentTarget.value as typeof cfg.de.shrink)}
              >
                <option value="none">{t("rnaseq.shrinkNone")}</option>
                <option value="apeglm">apeglm</option>
                <option value="ashr">ashr</option>
                <option value="normal">normal</option>
              </select>
            </label>
            {#if cfg.de.shrink !== "none" && rnaseq.rDeps?.missing.includes(cfg.de.shrink)}
              <p class="text-caption2 text-warning">
                {t("rnaseq.shrinkPkgMissing", { pkg: cfg.de.shrink })}
              </p>
            {/if}
          {/if}

          <!-- Batch covariate toggle (only when batches exist in replicate/mixed mode) -->
          {#if confounding.hasBatch}
            <div class="mt-1 flex items-center justify-between gap-2 pt-1">
              <span class="flex items-center gap-1 text-callout">
                <span>{t("rnaseq.useBatch")}</span>
                <InfoTip text={t("rnaseq.tipUseBatch")} />
              </span>
              <Switch
                checked={cfg.de.use_batch}
                label={t("rnaseq.useBatch")}
                onchange={(next) => (cfg.de.use_batch = next)}
              />
            </div>
          {/if}
        </div>

        <!-- MIXED PATH ONLY: clearly separated single-replicate BCV section -->
        {#if regimeInfo.showNoReplicateControls}
          <div class="flex flex-col gap-2 py-3">
            <div class="flex items-center justify-between gap-2">
              <span class="flex items-center gap-1 text-footnote font-semibold text-warning">
                <span>
                  {t("rnaseq.mixedNoReplicateSection", {
                    count: regimeInfo.noreplicateComparisons || regimeInfo.singleGroups,
                  })}
                </span>
                <InfoTip text={t("rnaseq.tipBcv")} />
              </span>
              <span class="mynx-badge mynx-badge-queued">edgeR exactTest</span>
            </div>
            <div class="flex flex-wrap gap-1">
              {#each BCV_PRESETS as bp (bp.value)}
                <button
                  type="button"
                  class="mynx-chip text-caption2 {cfg.de.bcv === bp.value
                    ? 'border-accent bg-accent/10 text-accent'
                    : ''}"
                  onclick={() => (cfg.de.bcv = bp.value)}
                >
                  {t(bp.labelKey)} ({bp.value})
                </button>
              {/each}
            </div>
            <input
              type="number"
              class="mynx-input mynx-num"
              min="0.001"
              step="0.05"
              value={cfg.de.bcv}
              aria-label={t("rnaseq.deBcv")}
              oninput={(e) => (cfg.de.bcv = num(e.currentTarget.value, cfg.de.bcv))}
            />
            <p class="text-caption2 text-text-secondary">{t("rnaseq.deBcvHint")}</p>
          </div>
        {/if}
      {/if}

      <!-- Significance thresholds + presets (shared across all 3 paths) -->
      <div class="flex flex-col gap-2 py-3">
        <span class="text-footnote font-semibold text-text-secondary">
          {t("rnaseq.thresholdsLabel")}
        </span>
        <div class="flex flex-wrap gap-1">
          {#each THRESHOLD_PRESETS as preset (preset.label)}
            <button
              type="button"
              class="mynx-chip text-caption2 {cfg.de.padj === preset.padj &&
              cfg.de.log2fc === preset.log2fc
                ? 'border-accent bg-accent/10 text-accent'
                : ''}"
              onclick={() => {
                cfg.de.padj = preset.padj;
                cfg.de.log2fc = preset.log2fc;
              }}
            >
              {preset.label}
            </button>
          {/each}
        </div>
        <div class="grid grid-cols-2 gap-2">
          <label class="flex flex-col gap-1">
            <span class="flex items-center gap-1 text-footnote text-text-secondary">
              <span>{t("rnaseq.dePadj")}</span>
              <InfoTip text={t("rnaseq.tipPadj")} />
            </span>
            <input
              type="number"
              class="mynx-input mynx-num"
              min="0"
              max="1"
              step="0.01"
              value={cfg.de.padj}
              aria-label={t("rnaseq.dePadj")}
              oninput={(e) => (cfg.de.padj = num(e.currentTarget.value, cfg.de.padj, 0.000001, 1))}
            />
          </label>
          <label class="flex flex-col gap-1">
            <span class="flex items-center gap-1 text-footnote text-text-secondary">
              <span>{t("rnaseq.deLog2fc")}</span>
              <span class="mynx-num text-caption2 text-accent">
                ({formatFoldChange(cfg.de.log2fc)})
              </span>
              <InfoTip text={t("rnaseq.tipLog2fc")} />
            </span>
            <input
              type="number"
              class="mynx-input mynx-num"
              min="0"
              step="0.1"
              value={cfg.de.log2fc}
              aria-label={t("rnaseq.deLog2fc")}
              oninput={(e) => (cfg.de.log2fc = num(e.currentTarget.value, cfg.de.log2fc))}
            />
          </label>
        </div>
      </div>

      <!-- Advanced statistical model options (p-adjust, dispersion fitType, edgeR norm, lfcThreshold) -->
      {#if regimeInfo.regime !== "none"}
        <details class="py-3">
          <summary class="flex cursor-pointer items-center gap-1.5 text-footnote font-semibold text-text-secondary hover:text-text">
            <span>{t("rnaseq.deAdvancedStats")}</span>
          </summary>
          <div class="mt-2.5 flex flex-col gap-2.5">
            <label class="flex flex-col gap-1">
              <span class="flex items-center gap-1 text-caption2 text-text-secondary">
                <span>{t("rnaseq.dePAdjust")}</span>
                <InfoTip text={t("rnaseq.tipDePAdjust")} />
              </span>
              <select
                class="mynx-input h-7"
                value={cfg.de.p_adjust_method}
                aria-label={t("rnaseq.dePAdjust")}
                onchange={(e) => (cfg.de.p_adjust_method = e.currentTarget.value)}
              >
                <option value="BH">BH (Benjamini-Hochberg / FDR)</option>
                <option value="BY">BY (Benjamini-Yekutieli)</option>
                <option value="holm">Holm</option>
                <option value="bonferroni">Bonferroni</option>
              </select>
            </label>

            {#if regimeInfo.showReplicateControls && cfg.de.method === "deseq2"}
              <label class="flex flex-col gap-1">
                <span class="flex items-center gap-1 text-caption2 text-text-secondary">
                  <span>{t("rnaseq.deFitType")}</span>
                  <InfoTip text={t("rnaseq.tipDeFitType")} />
                </span>
                <select
                  class="mynx-input h-7"
                  value={cfg.de.fit_type}
                  aria-label={t("rnaseq.deFitType")}
                  onchange={(e) => (cfg.de.fit_type = e.currentTarget.value)}
                >
                  <option value="parametric">parametric (default)</option>
                  <option value="local">local</option>
                  <option value="mean">mean</option>
                </select>
              </label>

              <div class="flex items-center justify-between gap-2">
                <span class="flex min-w-0 items-center gap-1 text-footnote">
                  <span class="mynx-truncate">{t("rnaseq.deIndFilter")}</span>
                  <InfoTip text={t("rnaseq.tipDeIndFilter")} />
                </span>
                <Switch
                  checked={cfg.de.independent_filtering}
                  label={t("rnaseq.deIndFilter")}
                  onchange={(next) => (cfg.de.independent_filtering = next)}
                />
              </div>

              <div class="flex items-center justify-between gap-2">
                <span class="flex min-w-0 items-center gap-1 text-footnote">
                  <span class="mynx-truncate">{t("rnaseq.deCooksCutoff")}</span>
                  <InfoTip text={t("rnaseq.tipDeCooksCutoff")} />
                </span>
                <Switch
                  checked={cfg.de.cooks_cutoff}
                  label={t("rnaseq.deCooksCutoff")}
                  onchange={(next) => (cfg.de.cooks_cutoff = next)}
                />
              </div>
            {/if}

            {#if cfg.de.method === "edger" || cfg.de.method === "limma_voom" || regimeInfo.showNoReplicateControls}
              <label class="flex flex-col gap-1">
                <span class="flex items-center gap-1 text-caption2 text-text-secondary">
                  <span>{t("rnaseq.deNormMethod")}</span>
                  <InfoTip text={t("rnaseq.tipDeNormMethod")} />
                </span>
                <select
                  class="mynx-input h-7"
                  value={cfg.de.norm_method}
                  aria-label={t("rnaseq.deNormMethod")}
                  onchange={(e) => (cfg.de.norm_method = e.currentTarget.value)}
                >
                  <option value="TMM">TMM (default)</option>
                  <option value="TMMwsp">TMMwsp</option>
                  <option value="RLE">RLE</option>
                  <option value="upperquartile">upperquartile</option>
                </select>
              </label>
            {/if}

            {#if regimeInfo.showReplicateControls}
              <div class="flex items-center justify-between gap-2">
                <span class="flex min-w-0 items-center gap-1 text-footnote">
                  <span class="mynx-truncate">{t("rnaseq.deLfcThresholdTest")}</span>
                  <InfoTip text={t("rnaseq.tipDeLfcThresholdTest")} />
                </span>
                <Switch
                  checked={cfg.de.lfc_threshold_test}
                  label={t("rnaseq.deLfcThresholdTest")}
                  onchange={(next) => (cfg.de.lfc_threshold_test = next)}
                />
              </div>
            {/if}
          </div>
        </details>
      {/if}

      <!-- Low-expression filtering (disclosure) -->
      <details class="py-3">
        <summary class="flex cursor-pointer items-center gap-1.5 text-footnote font-semibold text-text-secondary hover:text-text">
          <span>{t("rnaseq.deFilter")} · {cfg.de.filter.method}</span>
          <InfoTip text={t("rnaseq.tipFilterMethod")} />
        </summary>
        <div class="mt-2 flex flex-col gap-2">
          <select
            class="mynx-input"
            value={cfg.de.filter.method}
            aria-label={t("rnaseq.deFilter")}
            onchange={(e) =>
              (cfg.de.filter.method = e.currentTarget.value as typeof cfg.de.filter.method)}
          >
            <option value="filterByExpr">{t("rnaseq.filterFilterByExpr")}</option>
            <option value="min_cpm">{t("rnaseq.filterMinCpm")}</option>
            <option value="min_count">{t("rnaseq.filterMinCount")}</option>
            <option value="none">{t("rnaseq.filterNone")}</option>
          </select>
          {#if cfg.de.filter.method === "min_cpm"}
            <div class="grid grid-cols-2 gap-2">
              <label class="flex flex-col gap-1">
                <span class="text-caption2 text-text-secondary">{t("rnaseq.minCpmLabel")}</span>
                <input
                  type="number"
                  class="mynx-input mynx-num"
                  min="0"
                  step="0.1"
                  value={cfg.de.filter.min_cpm}
                  oninput={(e) =>
                    (cfg.de.filter.min_cpm = num(e.currentTarget.value, cfg.de.filter.min_cpm))}
                />
              </label>
              <label class="flex flex-col gap-1">
                <span class="flex items-center gap-1 text-caption2 text-text-secondary">
                  <span>{t("rnaseq.minSamples")}</span>
                  <InfoTip text={t("rnaseq.tipMinSamples")} />
                </span>
                <input
                  type="number"
                  class="mynx-input mynx-num"
                  min="1"
                  step="1"
                  value={cfg.de.filter.min_samples}
                  oninput={(e) =>
                    (cfg.de.filter.min_samples = intNum(
                      e.currentTarget.value,
                      cfg.de.filter.min_samples,
                      1,
                    ))}
                />
              </label>
            </div>
          {:else if cfg.de.filter.method !== "none"}
            <div class="grid grid-cols-2 gap-2">
              <label class="flex flex-col gap-1">
                <span class="flex items-center gap-1 text-caption2 text-text-secondary">
                  <span>{t("rnaseq.minCount")}</span>
                  <InfoTip text={t("rnaseq.tipMinCount")} />
                </span>
                <input
                  type="number"
                  class="mynx-input mynx-num"
                  min="0"
                  step="1"
                  value={cfg.de.filter.min_count}
                  oninput={(e) =>
                    (cfg.de.filter.min_count = intNum(
                      e.currentTarget.value,
                      cfg.de.filter.min_count,
                      0,
                    ))}
                />
              </label>
              {#if cfg.de.filter.method === "filterByExpr"}
                <label class="flex flex-col gap-1">
                  <span class="flex items-center gap-1 text-caption2 text-text-secondary">
                    <span>{t("rnaseq.minTotalCount")}</span>
                    <InfoTip text={t("rnaseq.tipMinTotalCount")} />
                  </span>
                  <input
                    type="number"
                    class="mynx-input mynx-num"
                    min="0"
                    step="1"
                    value={cfg.de.filter.min_total_count}
                    oninput={(e) =>
                      (cfg.de.filter.min_total_count = intNum(
                        e.currentTarget.value,
                        cfg.de.filter.min_total_count,
                        0,
                      ))}
                  />
                </label>
              {:else}
                <label class="flex flex-col gap-1">
                  <span class="flex items-center gap-1 text-caption2 text-text-secondary">
                    <span>{t("rnaseq.minSamples")}</span>
                    <InfoTip text={t("rnaseq.tipMinSamples")} />
                  </span>
                  <input
                    type="number"
                    class="mynx-input mynx-num"
                    min="1"
                    step="1"
                    value={cfg.de.filter.min_samples}
                    oninput={(e) =>
                      (cfg.de.filter.min_samples = intNum(
                        e.currentTarget.value,
                        cfg.de.filter.min_samples,
                        1,
                      ))}
                  />
                </label>
              {/if}
            </div>
          {/if}
        </div>
      </details>

      <!-- Output Directory & Run Name (defaults to input file's directory, collapsed by default) -->
      <details class="py-3">
        <summary class="flex cursor-pointer items-center gap-1.5 text-footnote font-semibold text-text-secondary hover:text-text">
          <IconDatabase size={13} stroke={1.75} aria-hidden="true" />
          <span>{t("rnaseq.outputSettings")}</span>
          {#if !rnaseq.outputDirIsCustom && cfg.output_dir}
            <span class="mynx-badge mynx-badge-success ml-auto text-caption2">
              {t("rnaseq.outputSameAsInput")}
            </span>
          {/if}
        </summary>
        <div class="mt-2 flex flex-col gap-2">
          <label class="flex flex-col gap-1">
            <span class="flex items-center gap-1 text-caption2 text-text-secondary">
              <span>{t("rnaseq.outputRoot")}</span>
              <InfoTip text={t("rnaseq.tipOutputDir")} />
            </span>
            <div class="flex items-center gap-1.5">
              <input
                type="text"
                class="mynx-input min-w-0 flex-1"
                value={cfg.output_dir}
                readonly
                placeholder={t("rnaseq.outputRootPlaceholder")}
              />
              <button
                type="button"
                class="mynx-btn h-7 w-7 shrink-0 p-0"
                aria-label={t("rnaseq.chooseDir")}
                title={t("rnaseq.chooseDir")}
                onclick={() => void pickOutputDir()}
              >
                <IconFolderOpen size={13} stroke={1.75} aria-hidden="true" />
              </button>
            </div>
          </label>
          <label class="flex flex-col gap-1">
            <span class="flex items-center gap-1 text-caption2 text-text-secondary">
              <span>{t("rnaseq.runName")}</span>
              <InfoTip text={t("rnaseq.tipRunName")} />
            </span>
            <input
              type="text"
              class="mynx-input"
              value={cfg.run_name}
              placeholder="auto"
              oninput={(e) => setRunName(e.currentTarget.value)}
            />
          </label>
          <div class="flex flex-wrap items-center gap-1.5">
            {#if cfg.output_dir}
              <button
                type="button"
                class="mynx-btn"
                onclick={() => void openPath(cfg.output_dir)}
              >
                <IconFolderOpen size={13} stroke={1.75} aria-hidden="true" />
                {t("common.openDir")}
              </button>
            {/if}
            {#if rnaseq.outputDirIsCustom && rnaseq.importSourcePath}
              <button
                type="button"
                class="mynx-btn"
                onclick={resetOutputDirToInput}
              >
                {t("rnaseq.resetOutputToInput")}
              </button>
            {/if}
          </div>
        </div>
      </details>
    </div>
  </aside>

  <!-- ── Bottom Full-Width Next-Step Guidance Bar ─────────────────────── -->
  <section class="mynx-card col-span-full flex flex-wrap items-center justify-between gap-2.5 px-3 py-2.5">
    <div class="flex min-w-0 flex-wrap items-center gap-2 text-footnote">
      <button type="button" class="mynx-btn" onclick={() => goStep("import")}>
        <IconArrowLeft size={13} stroke={1.8} aria-hidden="true" />
        <span>{t("rnaseq.prevBtnImport")}</span>
      </button>
      <span id="rna-design-next-hint" class="text-text-secondary">
        {#if groupNames.length < 2}
          {t("rnaseq.nextHintNeedGroups", { count: groupNames.length })}
        {:else if comps.length === 0}
          {t("rnaseq.nextHintNeedComparisons")}
        {:else if missingBatches.length > 0}
          {t("rnaseq.nextHintFixBatch", { count: missingBatches.length })}
        {:else if !designReady}
          {t("rnaseq.nextHintDesignNeedsReview")}
        {:else}
          {t("rnaseq.nextHintDesignReady", { count: comps.length })}
        {/if}
      </span>
    </div>
    <div class="ml-auto flex flex-wrap items-center gap-1.5">
      <button
        type="button"
        class="mynx-btn {designReady ? 'mynx-btn-primary' : 'text-text-secondary'}"
        disabled={!designReady || running}
        aria-describedby="rna-design-next-hint"
        onclick={() => void runDeAndOpenResults()}
      >
        <IconPlayerPlay size={13} stroke={1.8} aria-hidden="true" />
        <span>{t("rnaseq.runDeStepBtn")}</span>
      </button>
    </div>
  </section>
</div>
