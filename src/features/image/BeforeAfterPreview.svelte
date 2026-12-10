<script lang="ts">
  import IconArrowsHorizontal from "@tabler/icons-svelte/icons/arrows-horizontal";
  import IconRefresh from "@tabler/icons-svelte/icons/refresh";
  import { t } from "../../app/i18n.svelte";
  import { baseName, formatBytes, imageState, requestPreview } from "./state.svelte";

  type ViewMode = "split" | "before" | "after";

  const VIEW_MODES: Array<{ id: ViewMode; labelKey: string }> = [
    { id: "split", labelKey: "imgconv.viewSplit" },
    { id: "before", labelKey: "imgconv.viewOriginal" },
    { id: "after", labelKey: "imgconv.viewOutput" },
  ];

  let viewMode = $state<ViewMode>("split");
  let splitPercent = $state(50);
  let stageEl: HTMLDivElement | null = $state(null);
  let activePointerId: number | null = null;

  const preview = $derived(imageState.preview);
  const selectedName = $derived(
    imageState.selectedPath ? baseName(imageState.selectedPath) : null,
  );
  const selectedThumbnail = $derived(
    imageState.files.find((item) => item.path === imageState.selectedPath)?.thumb,
  );

  const deltaLabel = $derived.by(() => {
    if (!preview || preview.originalBytes <= 0 || preview.outputBytes <= 0) return null;
    const saved = Math.round((1 - preview.outputBytes / preview.originalBytes) * 100);
    if (saved > 0) return { text: `-${saved}%`, tone: "text-success" };
    if (saved === 0) return { text: "0%", tone: "text-text-secondary" };
    return { text: `+${-saved}%`, tone: "text-warning" };
  });

  function updateFromClientX(clientX: number): void {
    if (!stageEl) return;
    const rect = stageEl.getBoundingClientRect();
    if (rect.width <= 0) return;
    const pct = ((clientX - rect.left) / rect.width) * 100;
    splitPercent = Math.max(2, Math.min(98, Math.round(pct * 10) / 10));
  }

  function onPointerDown(event: PointerEvent): void {
    if (viewMode !== "split" || !event.isPrimary || event.button !== 0) return;
    const target = event.currentTarget;
    if (!(target instanceof HTMLElement)) return;
    event.preventDefault();
    activePointerId = event.pointerId;
    target.setPointerCapture(event.pointerId);
    updateFromClientX(event.clientX);
  }

  function onPointerMove(event: PointerEvent): void {
    if (activePointerId !== event.pointerId) return;
    updateFromClientX(event.clientX);
  }

  function onPointerUp(event: PointerEvent): void {
    if (activePointerId !== event.pointerId) return;
    activePointerId = null;
  }

  function onSliderKeydown(event: KeyboardEvent): void {
    if (viewMode !== "split") return;
    if (event.key === "ArrowLeft") {
      event.preventDefault();
      splitPercent = Math.max(0, splitPercent - 5);
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      splitPercent = Math.min(100, splitPercent + 5);
    } else if (event.key === "Home") {
      event.preventDefault();
      splitPercent = 0;
    } else if (event.key === "End") {
      event.preventDefault();
      splitPercent = 100;
    }
  }
</script>

<div class="flex min-h-0 flex-1 flex-col">
  <div class="flex flex-wrap items-center gap-2 border-b border-border px-3 py-1.5">
    <div
      class="inline-flex items-center gap-0.5 rounded-lg bg-surface-2/70 p-0.5"
      role="tablist"
      aria-label={t("imgconv.previewTitle")}
    >
      {#each VIEW_MODES as mode (mode.id)}
        {@const active = (preview ? viewMode : "before") === mode.id}
        <button
          type="button"
          role="tab"
          aria-selected={active}
          disabled={!preview && mode.id !== "before"}
          class="rounded-md px-2.5 py-1 text-footnote transition-colors {active
            ? 'bg-surface font-semibold text-accent shadow-xs'
            : 'text-text-secondary hover:text-text'}"
          onclick={() => (viewMode = mode.id)}
        >
          {t(mode.labelKey)}
        </button>
      {/each}
    </div>

    {#if selectedName}
      <span
        class="mynx-truncate max-w-[160px] text-footnote text-text-secondary"
        title={imageState.selectedPath ?? ""}
      >
        {selectedName}
      </span>
    {/if}

    <div class="ml-auto flex flex-wrap items-center gap-1.5">
      {#if preview}
        <span class="mynx-chip mynx-num text-text-secondary">
          {preview.originalWidth}×{preview.originalHeight} · {formatBytes(preview.originalBytes)}
        </span>
        <span class="text-footnote text-text-secondary" aria-hidden="true">→</span>
        <span class="mynx-chip mynx-num font-medium text-text">
          {preview.outputFormat.toUpperCase()} · {preview.outputWidth}×{preview.outputHeight} · {formatBytes(preview.outputBytes)}
        </span>
        {#if deltaLabel}
          <strong class="mynx-num text-footnote font-semibold {deltaLabel.tone}">
            {deltaLabel.text}
          </strong>
        {/if}
      {/if}

      {#if imageState.selectedPath}
        <button
          type="button"
          class="mynx-btn h-7 min-h-7 gap-1.5 px-2.5 text-footnote"
          onclick={() => {
            if (!preview) viewMode = "split";
            requestPreview();
          }}
          disabled={imageState.previewLoading || imageState.running}
        >
          <IconRefresh
            size={14}
            stroke={1.75}
            class={imageState.previewLoading ? "motion-safe:animate-spin" : ""}
            aria-hidden="true"
          />
          {t(preview ? "imgconv.previewRefresh" : "imgconv.previewGenerate")}
        </button>
      {/if}
    </div>
  </div>

  {#if !imageState.selectedPath}
    <div class="flex min-h-0 flex-1 items-center justify-center p-6 text-center text-callout text-text-secondary">
      {t("imgconv.previewEmpty")}
    </div>
  {:else if preview}
    {#if viewMode === "split"}
      <div
        bind:this={stageEl}
        class="mynx-checker mynx-split-cursor relative flex min-h-[200px] flex-1 select-none items-center justify-center overflow-hidden"
        role="slider"
        tabindex="0"
        aria-label={t("imgconv.previewSplitAria")}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={Math.round(splitPercent)}
        onpointerdown={onPointerDown}
        onpointermove={onPointerMove}
        onpointerup={onPointerUp}
        onpointercancel={onPointerUp}
        onkeydown={onSliderKeydown}
      >
        <img
          src={preview.previewDataUrl}
          alt={t("imgconv.previewAfter")}
          draggable="false"
          class="pointer-events-none h-full w-full object-contain p-3"
        />

        <div
          class="pointer-events-none absolute inset-0 flex items-center justify-center"
          style={`clip-path: inset(0 ${100 - splitPercent}% 0 0);`}
        >
          <img
            src={preview.originalDataUrl}
            alt={t("imgconv.previewBefore")}
            draggable="false"
            class="h-full w-full object-contain p-3"
          />
        </div>

        <div
          class="mynx-split-line pointer-events-none absolute inset-y-0 bg-accent"
          style={`left: ${splitPercent}%;`}
        >
          <span
            class="absolute left-1/2 top-1/2 flex h-7 w-7 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full border border-accent bg-elevated/90 text-accent shadow-sm backdrop-blur"
          >
            <IconArrowsHorizontal size={14} stroke={2} aria-hidden="true" />
          </span>
        </div>

        <span
          class="pointer-events-none absolute bottom-2.5 left-2.5 rounded-full border border-border bg-elevated/85 px-2.5 py-0.5 text-caption2 font-medium text-text backdrop-blur"
        >
          {t("imgconv.previewBefore")}
        </span>
        <span
          class="pointer-events-none absolute bottom-2.5 right-2.5 rounded-full border border-border bg-elevated/85 px-2.5 py-0.5 text-caption2 font-medium text-text backdrop-blur"
        >
          {t("imgconv.previewAfter")} · {preview.outputFormat.toUpperCase()}
        </span>

        {#if imageState.previewLoading}
          <span
            class="pointer-events-none absolute right-2.5 top-2.5 rounded-full border border-border bg-elevated/85 px-2.5 py-0.5 text-caption2 text-text-secondary backdrop-blur"
            role="status"
          >
            {t("imgconv.previewPreparing")}
          </span>
        {/if}
      </div>
    {:else}
      <div class="mynx-checker relative flex min-h-[200px] flex-1 select-none items-center justify-center overflow-hidden">
        <img
          src={viewMode === "before" ? preview.originalDataUrl : preview.previewDataUrl}
          alt={viewMode === "before" ? t("imgconv.previewBefore") : t("imgconv.previewAfter")}
          draggable="false"
          class="pointer-events-none h-full w-full object-contain p-3"
        />

        <span
          class="pointer-events-none absolute bottom-2.5 left-2.5 rounded-full border border-border bg-elevated/85 px-2.5 py-0.5 text-caption2 font-medium text-text backdrop-blur"
        >
          {viewMode === "before"
            ? t("imgconv.previewBefore")
            : `${t("imgconv.previewAfter")} · ${preview.outputFormat.toUpperCase()}`}
        </span>

        {#if imageState.previewLoading}
          <span
            class="pointer-events-none absolute right-2.5 top-2.5 rounded-full border border-border bg-elevated/85 px-2.5 py-0.5 text-caption2 text-text-secondary backdrop-blur"
            role="status"
          >
            {t("imgconv.previewPreparing")}
          </span>
        {/if}
      </div>
    {/if}
  {:else if selectedThumbnail}
    <div class="mynx-checker relative flex min-h-0 flex-1 items-center justify-center overflow-hidden">
      <img
        src={selectedThumbnail}
        alt={t("imgconv.previewThumbnail")}
        class="h-full w-full max-h-64 max-w-64 object-contain p-3"
        draggable="false"
      />
      <span
        class="absolute inset-x-2.5 bottom-2.5 mx-auto w-fit rounded-(--mynx-radius-control) border border-border bg-elevated px-2.5 py-1 text-center text-footnote text-text-secondary"
        role="status"
      >
        {imageState.previewError ?? t(imageState.previewLoading ? "imgconv.previewPreparing" : "imgconv.previewThumbnail")}
      </span>
    </div>
  {:else}
    <div class="flex min-h-0 flex-1 items-center justify-center p-6 text-center text-callout text-text-secondary" role="status">
      {imageState.previewError ?? t(imageState.previewLoading ? "imgconv.previewPreparing" : "imgconv.beforeThumbnailLoading")}
    </div>
  {/if}
</div>

<style>
  .mynx-checker {
    background-color: var(--color-surface-2);
    background-image:
      linear-gradient(45deg, color-mix(in srgb, var(--color-border) 35%, transparent) 25%, transparent 25%),
      linear-gradient(-45deg, color-mix(in srgb, var(--color-border) 35%, transparent) 25%, transparent 25%),
      linear-gradient(45deg, transparent 75%, color-mix(in srgb, var(--color-border) 35%, transparent) 75%),
      linear-gradient(-45deg, transparent 75%, color-mix(in srgb, var(--color-border) 35%, transparent) 75%);
    background-size: 16px 16px;
    background-position:
      0 0,
      0 8px,
      8px -8px,
      -8px 0;
  }

  .mynx-split-cursor {
    cursor: ew-resize;
  }

  .mynx-split-line {
    width: 1.5px;
  }
</style>
