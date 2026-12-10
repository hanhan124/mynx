<script lang="ts">
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import IconChartDots from "@tabler/icons-svelte/icons/chart-dots";
  import IconChevronDown from "@tabler/icons-svelte/icons/chevron-down";
  import IconChevronUp from "@tabler/icons-svelte/icons/chevron-up";
  import IconCopy from "@tabler/icons-svelte/icons/copy";
  import IconDeviceFloppy from "@tabler/icons-svelte/icons/device-floppy";
  import IconDna2 from "@tabler/icons-svelte/icons/dna-2";
  import IconFileImport from "@tabler/icons-svelte/icons/file-import";
  import IconFlask from "@tabler/icons-svelte/icons/flask";
  import IconFolderOpen from "@tabler/icons-svelte/icons/folder-open";
  import IconHistory from "@tabler/icons-svelte/icons/history";
  import IconPackage from "@tabler/icons-svelte/icons/package";
  import IconPalette from "@tabler/icons-svelte/icons/palette";
  import IconPhoto from "@tabler/icons-svelte/icons/photo";
  import IconPlayerPlay from "@tabler/icons-svelte/icons/player-play";
  import IconPlayerStop from "@tabler/icons-svelte/icons/player-stop";
  import IconRefresh from "@tabler/icons-svelte/icons/refresh";
  import IconSettings from "@tabler/icons-svelte/icons/settings";
  import IconTerminal from "@tabler/icons-svelte/icons/terminal-2";
  import { t } from "../../app/i18n.svelte";
  import { pushToast } from "../../app/state.svelte";
  import CopyableText from "../../components/CopyableText.svelte";
  import Modal from "../../components/Modal.svelte";
  import DesignStep from "./DesignStep.svelte";
  import EnrichStep from "./EnrichStep.svelte";
  import ImportStep from "./ImportStep.svelte";
  import PlotsStep from "./PlotsStep.svelte";
  import ResultsExplorer from "./ResultsExplorer.svelte";
  import { pickOpenDir } from "./client.js";
  import {
    enrichrState,
    importMatrixCsvPath,
    syncEnrichmentForRunDir,
  } from "./enrichr-state.svelte";
  import {
    baseName,
    parseRunProgressStage,
    validComparisonsOf,
    type PipelineStage,
  } from "./model.js";
  import {
    cancelRun,
    checkRDependencies,
    goStep,
    importCounts,
    initRnaseq,
    installMissingPackages,
    loadConfigFromDialog,
    loadHistory,
    loadResultDir,
    rnaseq,
    saveConfigToDialog,
    startRun,
    type RunPhase,
    type StepId,
  } from "./state.svelte";

  const STAGES: Array<{ id: Exclude<StepId, "history">; labelKey: string }> = [
    { id: "import", labelKey: "rnaseq.stageData" },
    { id: "design", labelKey: "rnaseq.stageDesign" },
    { id: "results", labelKey: "rnaseq.stageResults" },
    { id: "plots", labelKey: "rnaseq.stagePlots" },
    { id: "enrich", labelKey: "rnaseq.stageEnrich" },
  ];

  const PIPELINE_STEPS: Array<{ id: Exclude<PipelineStage, "idle" | "done">; labelKey: string }> = [
    { id: "data", labelKey: "rnaseq.pipeData" },
    { id: "de", labelKey: "rnaseq.pipeDe" },
    { id: "heatmap", labelKey: "rnaseq.pipeHeatmap" },
    { id: "plots", labelKey: "rnaseq.pipePlots" },
  ];

  const RUN_BADGE: Record<RunPhase, string> = {
    idle: "mynx-badge-queued",
    running: "mynx-badge-running",
    done: "mynx-badge-success",
    failed: "mynx-badge-error",
    cancelled: "mynx-badge-cancelled",
  };

  const cfg = $derived(rnaseq.config);
  const running = $derived(rnaseq.status === "running");
  const deReady = $derived(
    Object.keys(cfg.groups).length >= 2 && validComparisonsOf(cfg).length >= 1,
  );
  const pipeStage = $derived(parseRunProgressStage(rnaseq.logs, running));
  const rMissingCount = $derived(rnaseq.rDeps?.missing.length ?? 0);

  let elapsedSec = $state(0);
  let mainEl: HTMLElement | null = $state(null);
  let logEl: HTMLDivElement | null = $state(null);
  let logDrawerOpen = $state(false);
  let runMenuOpen = $state(false);
  let configMenuOpen = $state(false);
  let historyModalOpen = $state(false);
  let rDepsModalOpen = $state(false);

  $effect(() => {
    void initRnaseq();
  });

  /* Reset stage scroll position to top whenever the user switches workflow steps. */
  $effect(() => {
    void rnaseq.step;
    if (mainEl) mainEl.scrollTop = 0;
  });

  /* Auto-restore and refresh Enrichr results / matrix CSVs when switching or finishing runs. */
  $effect(() => {
    const dir = rnaseq.resultDir;
    const finished = rnaseq.status === "done";
    if (dir) {
      void syncEnrichmentForRunDir(dir, finished);
    }
  });

  /* Elapsed timer while a run is active. */
  $effect(() => {
    if (rnaseq.status !== "running") return;
    const started = Date.now();
    elapsedSec = 0;
    const timer = setInterval(() => {
      elapsedSec = Math.floor((Date.now() - started) / 1000);
    }, 1000);
    return () => clearInterval(timer);
  });

  /* Keep the log console pinned to the newest line when open. */
  $effect(() => {
    void rnaseq.logs.length;
    if (!logDrawerOpen || !logEl) return;
    requestAnimationFrame(() => logEl?.scrollTo({ top: logEl.scrollHeight }));
  });

  /* Window drag-drop imports counts on Import step or heatmap cluster CSVs on Enrich step. */
  $effect(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload;
        if (payload.type === "enter" || payload.type === "over") {
          rnaseq.dragOver = rnaseq.step === "import" || rnaseq.step === "enrich";
        } else if (payload.type === "drop") {
          rnaseq.dragOver = false;
          if (rnaseq.step === "import") {
            const path = payload.paths.find((item) => /\.(csv|tsv|txt|xlsx)$/i.test(item));
            if (path) {
              void importCounts(path).catch((err: unknown) => {
                pushToast("error", t("rnaseq.importFailed", { detail: detailOf(err) }));
              });
            }
          } else if (rnaseq.step === "enrich") {
            const path = payload.paths.find((item) => /\.(csv|tsv|txt)$/i.test(item));
            if (path) {
              void importMatrixCsvPath(path, true);
            }
          }
        } else {
          rnaseq.dragOver = false;
        }
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {
        // Drag-drop events unavailable outside Tauri webview.
      });
    return () => {
      disposed = true;
      if (unlisten) unlisten();
    };
  });

  function detailOf(err: unknown): string {
    return err instanceof Error ? err.message : String(err);
  }

  function runLabel(phase: RunPhase): string {
    switch (phase) {
      case "done":
        return t("rnaseq.runDone");
      case "failed":
        return t("status.failed");
      case "cancelled":
        return t("status.cancelled");
      case "running":
        return t("status.running");
      default:
        return t("rnaseq.runIdle");
    }
  }

  function stageReady(step: Exclude<StepId, "history">): boolean {
    if (step === "import") return !!cfg.data_file;
    if (step === "design") return deReady;
    if (step === "results") return rnaseq.hasResult;
    if (step === "plots") return rnaseq.hasResult || !!cfg.data_file;
    return enrichrState.clusters.length > 0 || enrichrState.result !== null || enrichrState.localResult !== null;
  }

  async function runAll(): Promise<void> {
    runMenuOpen = false;
    await startRun(["de", "heatmap", "plots"]);
    if (rnaseq.status === "done") rnaseq.step = "results";
  }

  async function runDe(): Promise<void> {
    runMenuOpen = false;
    await startRun(["de"]);
    if (rnaseq.status === "done") rnaseq.step = "results";
  }

  async function runPlotsOnly(): Promise<void> {
    runMenuOpen = false;
    await startRun(["heatmap", "plots"]);
  }

  async function copyLog(): Promise<void> {
    try {
      await navigator.clipboard.writeText(rnaseq.logs.map((x) => x.message).join("\n"));
      pushToast("success", t("rnaseq.logCopied"));
    } catch {
      pushToast("error", t("copy.failed"));
    }
  }

  async function browseResult(): Promise<void> {
    configMenuOpen = false;
    const dir = await pickOpenDir({ title: t("rnaseq.loadResult") });
    if (!dir) return;
    const ok = await loadResultDir(dir);
    if (ok) rnaseq.step = "results";
  }

  function openHistoryModal(): void {
    historyModalOpen = true;
    void loadHistory();
  }

  async function loadHistoryRun(path: string): Promise<void> {
    const ok = await loadResultDir(path);
    if (ok) {
      historyModalOpen = false;
      rnaseq.step = "results";
    }
  }

  function historyDate(ms: number): string {
    try {
      return new Date(ms).toLocaleString();
    } catch {
      return "";
    }
  }

  function closeMenus(): void {
    runMenuOpen = false;
    configMenuOpen = false;
  }
</script>

<svelte:window onclick={closeMenus} />

{#snippet stageIcon(id: Exclude<StepId, "history">)}
  {#if id === "import"}
    <IconFileImport size={14} stroke={1.75} aria-hidden="true" />
  {:else if id === "design"}
    <IconFlask size={14} stroke={1.75} aria-hidden="true" />
  {:else if id === "results"}
    <IconPhoto size={14} stroke={1.75} aria-hidden="true" />
  {:else if id === "plots"}
    <IconPalette size={14} stroke={1.75} aria-hidden="true" />
  {:else}
    <IconDna2 size={14} stroke={1.75} aria-hidden="true" />
  {/if}
{/snippet}

<section class="rna-workbench flex h-full min-h-0 flex-col gap-3 p-3 sm:p-4">
  <h1 class="mynx-page-title">{t("rnaseq.title")}</h1>

  {#if !rnaseq.configReady}
    <div class="mynx-card flex items-center gap-2 p-4 text-callout text-text-secondary">
      <IconRefresh size={14} stroke={1.75} aria-hidden="true" />
      {t("common.loading")}
    </div>
  {:else}
    <header class="mynx-card shrink-0">
      <nav
        aria-label={t("rnaseq.title")}
        class="rna-stages grid gap-1 p-2"
      >
        {#each STAGES as stage, idx (stage.id)}
          {@const active = rnaseq.step === stage.id}
          {@const ready = stageReady(stage.id)}
          <button
            type="button"
            class="rna-stage flex min-h-9 min-w-0 items-center gap-1.5 rounded-(--mynx-radius-control) px-2 py-1 text-left text-callout transition-colors {active
              ? 'bg-selected font-semibold text-accent'
              : 'text-text-secondary hover:bg-hover hover:text-text'}"
            aria-current={active ? "step" : undefined}
            onclick={() => goStep(stage.id)}
          >
            <span class="mynx-num text-caption2" aria-hidden="true">{idx + 1}</span>
            {@render stageIcon(stage.id)}
            <span class="min-w-0">{t(stage.labelKey)}</span>
            {#if stage.id === "results" && rnaseq.resultFiles.length > 0}
              <span class="mynx-badge mynx-badge-success mynx-count mynx-num">
                {rnaseq.resultFiles.length}
              </span>
            {:else if ready}
              <span class="h-1.5 w-1.5 rounded-full bg-success" aria-hidden="true"></span>
            {/if}
          </button>
        {/each}
      </nav>

      <div class="flex flex-wrap items-center gap-1.5 border-t border-separator px-2 py-1.5">
        <!-- R Environment Status Pill -->
        <button
          type="button"
          class="mynx-btn h-8 gap-1.5 px-2.5 text-footnote"
          onclick={() => (rDepsModalOpen = true)}
          title={t("rnaseq.rPackages")}
        >
          <span
            class="h-2 w-2 rounded-full {rnaseq.rDeps === null
              ? 'bg-text-tertiary'
              : rMissingCount === 0
                ? 'bg-success'
                : 'bg-warning'}"
            aria-hidden="true"
          ></span>
          <span>
            {rnaseq.rDeps === null
              ? "R"
              : rMissingCount === 0
                ? t("rnaseq.rReadyShort")
                : t("rnaseq.rMissingShort", { count: rMissingCount })}
          </span>
        </button>

        <!-- History Modal Trigger -->
        <button
          type="button"
          class="mynx-btn h-8 gap-1.5 px-2.5 text-footnote"
          onclick={openHistoryModal}
          aria-label={t("rnaseq.history")}
          title={t("rnaseq.history")}
        >
          <IconHistory size={14} stroke={1.75} aria-hidden="true" />
          <span class="hidden sm:inline">{t("rnaseq.history")}</span>
        </button>

        <!-- Config / Load Result Dropdown -->
        <div class="relative" onclick={(e) => e.stopPropagation()} role="none">
          <button
            type="button"
            class="mynx-btn h-8 gap-1 px-2.5 text-footnote"
            aria-haspopup="menu"
            aria-expanded={configMenuOpen}
            aria-label={t("rnaseq.configMenu")}
            title={t("rnaseq.configMenu")}
            onclick={() => {
              configMenuOpen = !configMenuOpen;
              runMenuOpen = false;
            }}
          >
            <IconSettings size={14} stroke={1.75} aria-hidden="true" />
            <span class="hidden sm:inline">{t("rnaseq.configMenu")}</span>
            <IconChevronDown size={12} stroke={1.75} aria-hidden="true" />
          </button>
          {#if configMenuOpen}
            <div
              role="menu"
              class="absolute right-0 z-30 mt-1 flex w-48 flex-col rounded-xl border border-border bg-elevated p-1 shadow-lg"
            >
              <button
                type="button"
                role="menuitem"
                class="flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-callout hover:bg-hover"
                onclick={() => void browseResult()}
              >
                <IconFolderOpen size={14} stroke={1.75} aria-hidden="true" />
                {t("rnaseq.loadResult")}
              </button>
              <button
                type="button"
                role="menuitem"
                class="flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-callout hover:bg-hover"
                onclick={() => {
                  configMenuOpen = false;
                  void loadConfigFromDialog();
                }}
              >
                <IconFileImport size={14} stroke={1.75} aria-hidden="true" />
                {t("rnaseq.loadConfig")}
              </button>
              <button
                type="button"
                role="menuitem"
                class="flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-callout hover:bg-hover"
                onclick={() => {
                  configMenuOpen = false;
                  void saveConfigToDialog();
                }}
              >
                <IconDeviceFloppy size={14} stroke={1.75} aria-hidden="true" />
                {t("rnaseq.saveConfig")}
              </button>
            </div>
          {/if}
        </div>

        <!-- Unified Run Split Button / Cancel -->
        {#if running}
          <button
            type="button"
            class="mynx-btn mynx-btn-danger ms-auto h-8 gap-1.5 px-3"
            onclick={() => void cancelRun()}
          >
            <IconPlayerStop size={14} stroke={1.75} aria-hidden="true" />
            <span>{t("common.cancel")}</span>
            <span class="mynx-mono mynx-num text-footnote opacity-85">{elapsedSec}s</span>
          </button>
        {:else}
          <div class="relative ms-auto inline-flex items-center" onclick={(e) => e.stopPropagation()} role="none">
            <button
              type="button"
              class="mynx-btn mynx-btn-primary h-8 gap-1.5 rounded-r-none px-3"
              disabled={!cfg.data_file || !deReady}
              title={!cfg.data_file
                ? t("rnaseq.nextHintNeedImport")
                : !deReady
                  ? t("rnaseq.nextHintNeedComparisons")
                  : t("rnaseq.runAll")}
              onclick={() => void runAll()}
            >
              <IconPlayerPlay size={14} stroke={1.75} aria-hidden="true" />
              <span>{t("rnaseq.runAll")}</span>
            </button>
            <button
              type="button"
              class="mynx-btn mynx-btn-primary h-8 rounded-l-none border-l border-on-accent/25 px-1.5"
              disabled={!cfg.data_file || !deReady}
              aria-label={t("rnaseq.runOptions")}
              aria-haspopup="menu"
              aria-expanded={runMenuOpen}
              onclick={() => {
                runMenuOpen = !runMenuOpen;
                configMenuOpen = false;
              }}
            >
              <IconChevronDown size={13} stroke={2} aria-hidden="true" />
            </button>
            {#if runMenuOpen}
              <div
                role="menu"
                class="absolute top-full right-0 z-30 mt-1 flex w-48 flex-col rounded-xl border border-border bg-elevated p-1 shadow-lg"
              >
                <button
                  type="button"
                  role="menuitem"
                  class="flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-callout hover:bg-hover"
                  onclick={() => void runAll()}
                >
                  <IconPlayerPlay size={13} stroke={1.75} aria-hidden="true" />
                  {t("rnaseq.runAll")}
                </button>
                <button
                  type="button"
                  role="menuitem"
                  class="flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-callout hover:bg-hover"
                  onclick={() => void runDe()}
                >
                  <IconFlask size={13} stroke={1.75} aria-hidden="true" />
                  {t("rnaseq.runDeOnly")}
                </button>
                <button
                  type="button"
                  role="menuitem"
                  class="flex items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-callout hover:bg-hover"
                  onclick={() => void runPlotsOnly()}
                >
                  <IconPalette size={13} stroke={1.75} aria-hidden="true" />
                  {t("rnaseq.runFiguresOnly")}
                </button>
              </div>
            {/if}
          </div>
        {/if}
      </div>
    </header>

    <!-- ── Full-Width Stage Workspace ───────────────────────────────────── -->
    <main
      bind:this={mainEl}
      class="flex min-h-0 min-w-0 flex-1 flex-col overflow-y-auto pr-0.5 pb-1"
    >
      {#if rnaseq.step === "import"}
        <ImportStep />
      {:else if rnaseq.step === "design"}
        <DesignStep />
      {:else if rnaseq.step === "results"}
        <ResultsExplorer />
      {:else if rnaseq.step === "plots"}
        <PlotsStep />
      {:else}
        <EnrichStep />
      {/if}
    </main>

    <!-- ── Slim Collapsible Bottom Run Progress & Log Drawer ────────────── -->
    {#if rnaseq.logs.length > 0 || running}
      <footer class="mynx-card flex flex-col">
        <div class="flex flex-wrap items-center gap-2 px-3 py-1.5">
          <span class="mynx-badge {RUN_BADGE[rnaseq.status]}">{runLabel(rnaseq.status)}</span>
          {#if running}
            <span class="mynx-mono mynx-num text-footnote text-text-secondary">{elapsedSec}s</span>
          {/if}

          <!-- Structured 4-stage pipeline indicator -->
          <div class="hidden items-center gap-1.5 text-footnote md:flex">
            {#each PIPELINE_STEPS as ps, idx (ps.id)}
              {@const curIdx =
                pipeStage === "done"
                  ? 99
                  : PIPELINE_STEPS.findIndex((x) => x.id === pipeStage)}
              <span
                class={idx < curIdx
                  ? "font-medium text-success"
                  : idx === curIdx && running
                    ? "font-semibold text-accent"
                    : "text-text-tertiary"}
              >
                {t(ps.labelKey)}
              </span>
              {#if idx < PIPELINE_STEPS.length - 1}
                <span class="text-text-tertiary" aria-hidden="true">→</span>
              {/if}
            {/each}
          </div>

          {#if rnaseq.logs.length > 0}
            <span class="mynx-truncate min-w-0 flex-1 text-footnote text-text-secondary">
              {rnaseq.logs[rnaseq.logs.length - 1]?.message}
            </span>
          {/if}

          <div class="ml-auto flex items-center gap-1.5">
            <button
              type="button"
              class="mynx-btn h-6 w-6 p-0"
              aria-label={t("rnaseq.copyLog")}
              title={t("rnaseq.copyLog")}
              onclick={() => void copyLog()}
            >
              <IconCopy size={12} stroke={1.75} aria-hidden="true" />
            </button>
            <button
              type="button"
              class="mynx-btn h-6 gap-1 px-2 text-footnote"
              onclick={() => (logDrawerOpen = !logDrawerOpen)}
              aria-label={t("rnaseq.logTitle", { count: rnaseq.logs.length })}
              aria-expanded={logDrawerOpen}
            >
              <IconTerminal size={12} stroke={1.75} aria-hidden="true" />
              <span class="mynx-num">{rnaseq.logs.length}</span>
              {#if logDrawerOpen}
                <IconChevronDown size={12} stroke={1.75} aria-hidden="true" />
              {:else}
                <IconChevronUp size={12} stroke={1.75} aria-hidden="true" />
              {/if}
            </button>
          </div>
        </div>

        {#if logDrawerOpen}
          <div class="border-t border-separator p-2.5">
            <div
              bind:this={logEl}
              class="mynx-mono flex max-h-[190px] flex-col overflow-y-auto rounded-lg border border-separator bg-surface-2 p-2 text-footnote"
              role="log"
            >
              {#each rnaseq.logs as line, index (index)}
                <div
                  class="whitespace-pre-wrap {line.level === 'error'
                    ? 'text-danger'
                    : line.level === 'warning'
                      ? 'text-warning'
                      : line.level === 'success'
                        ? 'text-success'
                        : 'text-text-secondary'}"
                >
                  {line.message}
                </div>
              {/each}
            </div>
          </div>
        {/if}
      </footer>
    {/if}
  {/if}
</section>

<!-- ── History Modal ──────────────────────────────────────────────────── -->
<Modal bind:open={historyModalOpen} title={t("rnaseq.history")} width={720}>
  <div class="flex flex-col gap-3">
    <div class="flex items-center gap-2">
      <p class="text-footnote text-text-secondary">{t("rnaseq.historyHint")}</p>
      <button
        type="button"
        class="mynx-btn ml-auto"
        disabled={rnaseq.historyPhase === "running"}
        onclick={() => void loadHistory()}
      >
        <IconRefresh size={13} stroke={1.75} aria-hidden="true" />
        {t("common.refresh")}
      </button>
    </div>

    {#if rnaseq.history.length === 0}
      <p class="py-6 text-center text-callout text-text-secondary">{t("rnaseq.historyEmpty")}</p>
    {:else}
      <div class="flex max-h-[55vh] flex-col gap-1.5 overflow-y-auto pr-1">
        {#each rnaseq.history as entry (entry.path)}
          <div class="flex flex-wrap items-center gap-2 rounded-lg border border-border bg-surface-2/40 px-3 py-2">
            <span class="mynx-truncate min-w-0 flex-1 text-callout font-medium" title={entry.path}>
              {entry.name}
            </span>
            {#if entry.hasDe}
              <span class="mynx-badge mynx-badge-success">{t("rnaseq.hasDe")}</span>
            {:else}
              <span class="mynx-badge mynx-badge-queued">{t("rnaseq.noDe")}</span>
            {/if}
            <span class="mynx-num text-footnote text-text-secondary">
              {historyDate(entry.mtimeMs)}
            </span>
            <CopyableText text={entry.path} label={baseName(entry.path)} />
            <button
              type="button"
              class="mynx-btn mynx-btn-primary"
              onclick={() => void loadHistoryRun(entry.path)}
            >
              <IconChartDots size={13} stroke={1.75} aria-hidden="true" />
              {t("rnaseq.historyLoad")}
            </button>
          </div>
        {/each}
      </div>
    {/if}
  </div>
</Modal>

<style>
  .rna-workbench {
    container: rna-workbench / inline-size;
  }

  .rna-stages {
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 8rem), 1fr));
  }

  .rna-stage > :global(svg) {
    flex: none;
  }

  @container rna-workbench (inline-size >= 38rem) {
    .rna-stages {
      grid-template-columns: repeat(5, minmax(0, 1fr));
    }
  }
</style>

<!-- ── R Packages & Live Install Logs Modal ───────────────────────────── -->
<Modal bind:open={rDepsModalOpen} title={t("rnaseq.rPackages")} width={640}>
  <div class="flex flex-col gap-3">
    <div class="flex flex-wrap items-center gap-2">
      <IconPackage size={16} stroke={1.75} class="text-accent" aria-hidden="true" />
      {#if rnaseq.rDeps === null}
        <span class="text-callout text-text-secondary">{t("rnaseq.rCheckUnavailable")}</span>
      {:else if rMissingCount === 0}
        <span class="mynx-badge mynx-badge-success">{t("rnaseq.rAllInstalled")}</span>
      {:else}
        <span class="text-callout font-medium text-warning">
          {t("rnaseq.rMissing", { list: rnaseq.rDeps.missing.join(", ") })}
        </span>
      {/if}
      <div class="ml-auto flex items-center gap-1.5">
        <button
          type="button"
          class="mynx-btn"
          disabled={rnaseq.installPhase === "running"}
          onclick={() => void checkRDependencies()}
        >
          <IconRefresh size={13} stroke={1.75} aria-hidden="true" />
          {t("common.refresh")}
        </button>
        {#if rMissingCount > 0}
          <button
            type="button"
            class="mynx-btn mynx-btn-primary"
            disabled={rnaseq.installPhase === "running"}
            onclick={() => void installMissingPackages()}
          >
            {rnaseq.installPhase === "running" ? t("status.running") : t("rnaseq.rInstall")}
          </button>
        {/if}
      </div>
    </div>

    {#if rnaseq.installLogs.length > 0 || rnaseq.installPhase === "running"}
      <div
        class="mynx-mono flex max-h-[260px] flex-col overflow-y-auto rounded-lg border border-separator bg-surface-2 p-2.5 text-footnote"
        role="log"
      >
        {#if rnaseq.installLogs.length === 0}
          <span class="text-text-secondary">{t("status.running")}…</span>
        {:else}
          {#each rnaseq.installLogs as line, idx (idx)}
            <div
              class="whitespace-pre-wrap {line.level === 'error'
                ? 'text-danger'
                : line.level === 'warning'
                  ? 'text-warning'
                  : 'text-text-secondary'}"
            >
              {line.message}
            </div>
          {/each}
        {/if}
      </div>
    {/if}
  </div>
</Modal>
