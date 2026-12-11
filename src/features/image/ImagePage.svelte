<script lang="ts">
  import { tick, untrack } from "svelte";
  import { Popover } from "bits-ui";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { createVirtualizer, defaultRangeExtractor } from "@tanstack/svelte-virtual";
  import IconAdjustments from "@tabler/icons-svelte/icons/adjustments";
  import IconCheck from "@tabler/icons-svelte/icons/check";
  import IconChevronDown from "@tabler/icons-svelte/icons/chevron-down";
  import IconClipboard from "@tabler/icons-svelte/icons/clipboard";
  import IconDeviceFloppy from "@tabler/icons-svelte/icons/device-floppy";
  import IconFlipHorizontal from "@tabler/icons-svelte/icons/flip-horizontal";
  import IconFlipVertical from "@tabler/icons-svelte/icons/flip-vertical";
  import IconFolderOpen from "@tabler/icons-svelte/icons/folder-open";
  import IconFolderPlus from "@tabler/icons-svelte/icons/folder-plus";
  import IconPhoto from "@tabler/icons-svelte/icons/photo";
  import IconPhotoPlus from "@tabler/icons-svelte/icons/photo-plus";
  import IconPlayerStop from "@tabler/icons-svelte/icons/player-stop";
  import IconPlus from "@tabler/icons-svelte/icons/plus";
  import IconRefresh from "@tabler/icons-svelte/icons/refresh";
  import IconRotateClockwise from "@tabler/icons-svelte/icons/rotate-clockwise";
  import IconSparkles from "@tabler/icons-svelte/icons/sparkles";
  import IconTrash from "@tabler/icons-svelte/icons/trash";
  import IconX from "@tabler/icons-svelte/icons/x";
  import { t } from "../../app/i18n.svelte";
  import { pushToast } from "../../app/state.svelte";
  import { openPath } from "../../app/tauri.js";
  import CopyableText from "../../components/CopyableText.svelte";
  import InfoTip from "../../components/InfoTip.svelte";
  import Modal from "../../components/Modal.svelte";
  import Switch from "../../components/Switch.svelte";
  import BeforeAfterPreview from "./BeforeAfterPreview.svelte";
  import {
    BUILT_IN_PRESETS,
    IMAGE_EXTENSIONS,
    addPastedImageBlobs,
    addPaths,
    applyPreset,
    baseName,
    cancelConversion,
    clearAll,
    deleteCustomPreset,
    formatBytes,
    imageState,
    loadImageSettings,
    removeItem,
    resetTransform,
    retryFailedConversion,
    runConversion,
    saveCustomPreset,
    scheduleThumbnails,
    selectPreviewFile,
    updateSettings,
    updateTransform,
    updateWatermark,
    type ItemResult,
    type OutputFormat,
    type ResizeFilter,
    type ResizeMode,
    type RotateAngle,
    type TiffCompression,
  } from "./state.svelte";

  const FORMAT_OPTIONS: Array<{
    id: OutputFormat;
    raw?: string;
    labelKey?: string;
    span2?: boolean;
  }> = [
    { id: "png", raw: "PNG" },
    { id: "jpeg", raw: "JPG" },
    { id: "webp", raw: "WebP" },
    { id: "avif", raw: "AVIF" },
    { id: "tiff", raw: "TIFF" },
    { id: "pdf", raw: "PDF" },
    { id: "ico", raw: "ICO" },
    { id: "bmp", raw: "BMP" },
    { id: "gif", raw: "GIF" },
    { id: "qoi", raw: "QOI" },
    { id: "original", labelKey: "imgconv.fmtShortOriginal", span2: true },
  ];

  const HERO_FORMAT_CHIPS = ["PNG", "JPG", "WebP", "AVIF", "TIFF", "PDF", "SVG", "HEIC"] as const;

  const MODE_OPTIONS = [
    { id: "lossless", key: "imgconv.modeLossless" },
    { id: "lossy", key: "imgconv.modeLossy" },
  ] as const;

  const LEVEL_OPTIONS = [
    { id: 1, key: "imgconv.levelFast" },
    { id: 2, key: "imgconv.levelBalanced" },
    { id: 3, key: "imgconv.levelMax" },
  ] as const;

  const TIFF_COMPRESSIONS: Array<{ id: TiffCompression; raw?: string; key?: string }> = [
    { id: "lzw", raw: "LZW" },
    { id: "deflate", raw: "Deflate" },
    { id: "none", key: "imgconv.tiffNone" },
  ];

  const ICO_SIZE_CHOICES = [16, 32, 48, 64, 128, 256] as const;
  const COLOR_COUNTS = [256, 128, 64, 32];
  const DPI_PILLS: Array<{ value: number | null; labelKey?: string; raw?: string }> = [
    { value: null, labelKey: "imgconv.dpiShortAuto" },
    { value: 150, raw: "150" },
    { value: 300, raw: "300" },
    { value: 600, raw: "600" },
  ];
  const SVG_SCALES: Array<{ value: number; labelKey?: string; raw?: string }> = [
    { value: 0, labelKey: "imgconv.autoPlaceholder" },
    { value: 1, raw: "1×" },
    { value: 2, raw: "2×" },
    { value: 4, raw: "4×" },
  ];

  const RESIZE_MODES: Array<{ id: ResizeMode; key: string }> = [
    { id: "none", key: "imgconv.resizeNone" },
    { id: "longest", key: "imgconv.resizeLongest" },
    { id: "width", key: "imgconv.resizeWidth" },
    { id: "height", key: "imgconv.resizeHeight" },
    { id: "fit", key: "imgconv.resizeFit" },
    { id: "fill", key: "imgconv.resizeFill" },
    { id: "exact", key: "imgconv.resizeExact" },
    { id: "percent", key: "imgconv.resizePercent" },
  ];

  const RESIZE_FILTERS: Array<{ id: ResizeFilter; key: string }> = [
    { id: "lanczos3", key: "imgconv.filterLanczos" },
    { id: "catmull-rom", key: "imgconv.filterCatmull" },
    { id: "bilinear", key: "imgconv.filterBilinear" },
    { id: "nearest", key: "imgconv.filterNearest" },
  ];

  const ROTATE_STEPS: RotateAngle[] = [0, 90, 180, 270];
  const FONTS = ["微软雅黑", "黑体", "宋体", "Arial", "Calibri", "Times New Roman"];
  const FONT_SIZES = [24, 36, 48, 60, 72, 96, 120];
  const WM_KIND_OPTIONS = [
    { id: "text", key: "imgconv.wmText" },
    { id: "image", key: "imgconv.wmImage" },
  ] as const;
  const POSITION_GRID = [
    { id: "top-left", key: "imgconv.posTL" },
    { id: "top-center", key: "imgconv.posTC" },
    { id: "top-right", key: "imgconv.posTR" },
    { id: "center-left", key: "imgconv.posML" },
    { id: "center", key: "imgconv.posC" },
    { id: "center-right", key: "imgconv.posMR" },
    { id: "bottom-left", key: "imgconv.posBL" },
    { id: "bottom-center", key: "imgconv.posBC" },
    { id: "bottom-right", key: "imgconv.posBR" },
  ] as const;
  const TILE_OPTION = { id: "tile", key: "imgconv.posTile" } as const;
  const BACKGROUND_OPTIONS = [
    { id: "none", key: "imgconv.bgNone" },
    { id: "opaque", key: "imgconv.bgOpaque" },
    { id: "semi", key: "imgconv.bgSemi" },
    { id: "light", key: "imgconv.bgLight" },
  ] as const;
  const SCALE_STEPS = ["0.1", "0.15", "0.25", "0.4", "0.6"];
  const OUTPUT_MODES = [
    { id: "subfolder", key: "imgconv.outSubfolderShort" },
    { id: "alongside", key: "imgconv.outAlongsideShort" },
    { id: "custom", key: "imgconv.outCustomShort" },
  ] as const;
  const NAMING_TOKENS = ["{name}", "{index}", "{width}x{height}", "{format}", "{date}"] as const;

  const DEFAULT_BG_HEX = "#FFFFFF";
  const WHITE_HEX = "#FFFFFF";
  const BLACK_HEX = "#000000";

  const FILE_ROW_HEIGHT = 56;
  const FILE_LIST_VIRTUALIZE_THRESHOLD = 200;
  const FILE_LIST_OVERSCAN = 8;
  const FILMSTRIP_CAP = 120;
  const id = $props.id();

  let dragOver = $state(false);
  let stageEl: HTMLDivElement | null = $state(null);
  let fileListEl: HTMLDivElement | null = $state(null);
  let focusedFileIndex = $state<number | null>(null);
  let stageTab = $state<"preview" | "queue" | "results">("preview");

  let presetPopoverOpen = $state(false);
  let presetModalOpen = $state(false);
  let clearFilesOpen = $state(false);
  let newPresetName = $state("");
  let showOnlyFailed = $state(false);
  let hadSummary = false;

  const fileListVirtualizer = createVirtualizer<HTMLDivElement, HTMLLIElement>({
    count: 0,
    getScrollElement: () => fileListEl,
    estimateSize: () => FILE_ROW_HEIGHT,
    overscan: FILE_LIST_OVERSCAN,
    rangeExtractor: (range) => {
      const indexes = defaultRangeExtractor(range);
      if (focusedFileIndex !== null && !indexes.includes(focusedFileIndex)) {
        indexes.push(focusedFileIndex);
        indexes.sort((a, b) => a - b);
      }
      return indexes;
    },
  });

  const files = $derived(imageState.files);
  const filmstripFiles = $derived(files.slice(0, FILMSTRIP_CAP));
  const running = $derived(imageState.running);
  const settings = $derived(imageState.settings);
  const tf = $derived(imageState.settings.transform);
  const wm = $derived(imageState.settings.watermark);
  const summary = $derived(imageState.summary);
  const totalSize = $derived(files.reduce((sum, item) => sum + (item.size ?? 0), 0));
  const firstOutput = $derived(
    imageState.results.find((result) => result.status === "ok")?.outputs[0] ?? null,
  );
  const totalSaved = $derived(
    summary && summary.totalInput > 0 && summary.totalOutput > 0
      ? Math.round((1 - summary.totalOutput / summary.totalInput) * 100)
      : 0,
  );
  const visibleResults = $derived(
    showOnlyFailed
      ? imageState.results.filter((item) => item.status === "failed")
      : imageState.results,
  );
  const transformActive = $derived(
    tf.resizeMode !== "none" ||
      tf.rotate !== 0 ||
      tf.flipHorizontal ||
      tf.flipVertical ||
      tf.autoTrim ||
      tf.grayscale ||
      tf.invert ||
      tf.flattenAlpha,
  );
  const shortFormatLabel = $derived(
    settings.outputFormat === "original"
      ? t("imgconv.fmtShortOriginal")
      : settings.outputFormat === "jpeg"
        ? "JPG"
        : settings.outputFormat.toUpperCase(),
  );

  function wmColorPickerValue(color: string): string {
    if (color === "black") return BLACK_HEX;
    if (color === "white" || !color.startsWith("#")) return WHITE_HEX;
    return color;
  }

  function toggleIcoSize(size: number): void {
    const has = settings.icoSizes.includes(size);
    const next = has
      ? settings.icoSizes.filter((s) => s !== size)
      : [...settings.icoSizes, size].sort((a, b) => a - b);
    if (next.length > 0) updateSettings({ icoSizes: next });
  }

  function appendNamingToken(token: string): void {
    const base = settings.namingTemplate;
    const sep = base && !base.endsWith("_") && !base.endsWith("-") ? "_" : "";
    updateSettings({ namingTemplate: `${base}${sep}${token}` });
  }

  function confirmSavePreset(): void {
    if (saveCustomPreset(newPresetName)) {
      newPresetName = "";
      presetModalOpen = false;
      pushToast("success", t("imgconv.presetSaved"));
    }
  }

  function ratioLabel(item: ItemResult): string {
    if (item.status !== "ok" || item.originalBytes <= 0 || item.outputBytes <= 0) {
      return "—";
    }
    const saved = Math.round((1 - item.outputBytes / item.originalBytes) * 100);
    if (saved > 0) return `-${saved}%`;
    if (saved === 0) return "0%";
    return `+${-saved}%`;
  }

  function fileRemoveButton(index: number): HTMLButtonElement | null {
    return (
      fileListEl?.querySelector<HTMLButtonElement>(`[data-image-remove-index="${index}"]`) ?? null
    );
  }

  async function handleFileRemoveKeydown(event: KeyboardEvent, index: number): Promise<void> {
    if (event.key !== "Tab" || files.length <= FILE_LIST_VIRTUALIZE_THRESHOLD) return;
    const targetIndex = index + (event.shiftKey ? -1 : 1);
    if (targetIndex < 0 || targetIndex >= files.length || fileRemoveButton(targetIndex)) return;
    event.preventDefault();
    $fileListVirtualizer.scrollToIndex(targetIndex, { align: event.shiftKey ? "end" : "auto" });
    await tick();
    fileRemoveButton(targetIndex)?.focus({ preventScroll: true });
  }

  async function handleFileToolbarKeydown(event: KeyboardEvent): Promise<void> {
    if (
      stageTab !== "queue" ||
      event.key !== "Tab" ||
      !event.shiftKey ||
      files.length <= FILE_LIST_VIRTUALIZE_THRESHOLD
    ) {
      return;
    }
    const lastIndex = files.length - 1;
    if (fileRemoveButton(lastIndex)) return;
    event.preventDefault();
    $fileListVirtualizer.scrollToIndex(lastIndex, { align: "end" });
    await tick();
    fileRemoveButton(lastIndex)?.focus({ preventScroll: true });
  }

  async function removeFileAt(index: number, path: string): Promise<void> {
    removeItem(path);
    const nextIndex = Math.min(index, imageState.files.length - 1);
    focusedFileIndex = nextIndex >= 0 ? nextIndex : null;
    await tick();
    if (nextIndex < 0) {
      stageEl?.querySelector<HTMLButtonElement>("[data-image-add-files]")?.focus({
        preventScroll: true,
      });
      return;
    }
    if (stageTab === "queue") {
      if (files.length > FILE_LIST_VIRTUALIZE_THRESHOLD) {
        $fileListVirtualizer.scrollToIndex(nextIndex, { align: "auto" });
        await tick();
      }
      fileRemoveButton(nextIndex)?.focus({ preventScroll: true });
    }
  }

  async function clearFilesAndFocus(): Promise<void> {
    clearAll();
    imageState.results = [];
    imageState.summary = null;
    imageState.conversionError = "";
    stageTab = "preview";
    focusedFileIndex = null;
    await tick();
    stageEl?.querySelector<HTMLButtonElement>("[data-image-add-files]")?.focus({
      preventScroll: true,
    });
  }

  async function pasteFromClipboardApi(): Promise<void> {
    if (!navigator.clipboard?.read) {
      pushToast("info", t("imgconv.pasteUseShortcut"));
      return;
    }
    try {
      const items = await navigator.clipboard.read();
      const blobs: Array<{ bytes: Uint8Array; name?: string }> = [];
      for (const item of items) {
        const imgType = item.types.find((mime) => mime.startsWith("image/"));
        if (!imgType) continue;
        const blob = await item.getType(imgType);
        const buf = await blob.arrayBuffer();
        blobs.push({ bytes: new Uint8Array(buf), name: "clipboard.png" });
      }
      if (blobs.length === 0) {
        pushToast("info", t("imgconv.pasteEmpty"));
        return;
      }
      await addPastedImageBlobs(blobs);
      stageTab = "preview";
    } catch {
      pushToast("info", t("imgconv.pasteUseShortcut"));
    }
  }

  $effect(() => {
    loadImageSettings();
  });

  /* Auto-switch center stage to Results when a conversion batch finishes. */
  $effect(() => {
    const hasNow = summary !== null;
    if (!hadSummary && hasNow) {
      stageTab = "results";
    } else if (!hasNow && stageTab === "results") {
      stageTab = "preview";
    }
    hadSummary = hasNow;
  });

  $effect(() => {
    const count = files.length;
    const scrollElement = fileListEl;
    const overscan = count <= FILE_LIST_VIRTUALIZE_THRESHOLD ? count : FILE_LIST_OVERSCAN;
    void focusedFileIndex;
    untrack(() => {
      $fileListVirtualizer.setOptions({
        count,
        getScrollElement: () => scrollElement,
        overscan,
      });
    });
  });

  $effect(() => {
    void files.length;
    void imageState.selectedPath;
    if (!running) untrack(scheduleThumbnails);
  });

  /* Window-level drag-drop + Ctrl+V clipboard image paste scoped to this page. */
  $effect(() => {
    let unlisten: (() => void) | null = null;
    let disposed = false;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload;
        if (payload.type === "enter" || payload.type === "over") {
          dragOver = true;
        } else if (payload.type === "drop") {
          dragOver = false;
          void addPaths(payload.paths);
          stageTab = "preview";
        } else {
          dragOver = false;
        }
      })
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch(() => {});

    const onPaste = async (event: ClipboardEvent) => {
      const target = event.target;
      if (
        target instanceof HTMLInputElement ||
        target instanceof HTMLTextAreaElement ||
        (target instanceof HTMLElement && target.isContentEditable)
      ) {
        return;
      }
      const items = event.clipboardData?.items;
      if (!items) return;
      const blobs: Array<{ bytes: Uint8Array; name?: string }> = [];
      for (const item of Array.from(items)) {
        if (!item.type.startsWith("image/")) continue;
        const file = item.getAsFile();
        if (!file) continue;
        const buf = await file.arrayBuffer();
        blobs.push({ bytes: new Uint8Array(buf), name: file.name || "clipboard.png" });
      }
      if (blobs.length > 0) {
        event.preventDefault();
        await addPastedImageBlobs(blobs);
        stageTab = "preview";
      }
    };

    window.addEventListener("paste", onPaste);
    return () => {
      disposed = true;
      if (unlisten) unlisten();
      window.removeEventListener("paste", onPaste);
    };
  });

  async function pickFiles(): Promise<void> {
    const selected = await openDialog({
      multiple: true,
      filters: [{ name: t("imgconv.filterImages"), extensions: [...IMAGE_EXTENSIONS] }],
    });
    if (Array.isArray(selected)) await addPaths(selected);
    else if (typeof selected === "string") await addPaths([selected]);
  }

  async function pickFolder(): Promise<void> {
    const selected = await openDialog({ directory: true });
    if (typeof selected === "string") await addPaths([selected]);
  }

  async function chooseLogo(): Promise<void> {
    const selected = await openDialog({
      multiple: false,
      filters: [{ name: t("imgconv.filterImages"), extensions: [...IMAGE_EXTENSIONS] }],
    });
    if (typeof selected === "string") updateWatermark({ imagePath: selected });
  }

  async function chooseOutputDir(): Promise<void> {
    const selected = await openDialog({ directory: true });
    if (typeof selected === "string") updateSettings({ customDir: selected });
  }

  async function openOutputDir(): Promise<void> {
    if (!firstOutput) return;
    const dir = firstOutput.replace(/[\\/][^\\/]+$/, "");
    try {
      await openPath(dir);
    } catch {
      /* best-effort */
    }
  }
</script>

{#snippet toggleSwitch(checked: boolean, set: (next: boolean) => void, label: string)}
  <Switch {checked} {label} onchange={set} />
{/snippet}

<section
  class="mynx-img-studio flex h-full min-h-0 flex-col gap-3 p-3 sm:p-4 {dragOver
    ? 'ring-2 ring-accent ring-inset'
    : ''}"
>
  <h1 class="mynx-page-title sr-only">{t("imgconv.title")}</h1>

  <div class="mynx-img-grid min-h-0 flex-1">
    <!-- ── Main Column: Unified Hero Dropzone / Live Preview + Filmstrip / Files / Results ── -->
    <div
      bind:this={stageEl}
      class="mynx-card mynx-content-surface mynx-img-stage flex min-h-0 flex-col overflow-hidden"
    >
      {#if files.length === 0 && !summary}
        <div class="flex min-h-0 flex-1 flex-col items-center justify-center p-3 text-center sm:p-4">
          <div
            class="mynx-hero-dropzone flex w-full max-w-80 flex-col items-center gap-3 rounded-xl border border-dashed border-border px-3 py-6"
          >
            <span
              class="mynx-hero-emblem flex items-center justify-center rounded-full bg-selected text-accent"
              aria-hidden="true"
            >
              <IconPhoto size={26} stroke={1.65} />
            </span>

            <div class="flex flex-col gap-1">
              <h2 class="text-headline font-semibold text-text">{t("imgconv.heroTitle")}</h2>
              <p class="text-callout text-text-secondary">{t("imgconv.heroPaste")}</p>
            </div>

            <div class="flex flex-wrap items-center justify-center gap-2 pt-1">
              <button
                type="button"
                class="mynx-btn mynx-btn-primary"
                data-image-add-files
                onclick={() => void pickFiles()}
              >
                <IconPhotoPlus size={15} stroke={1.75} aria-hidden="true" />
                {t("imgconv.addFiles")}
              </button>
              <button type="button" class="mynx-btn" onclick={() => void pickFolder()}>
                <IconFolderPlus size={15} stroke={1.75} aria-hidden="true" />
                {t("imgconv.addFolder")}
              </button>
              <button
                type="button"
                class="mynx-btn mynx-btn-ghost"
                onclick={() => void pasteFromClipboardApi()}
              >
                <IconClipboard size={15} stroke={1.75} aria-hidden="true" />
                {t("imgconv.paste")}
              </button>
            </div>

            <div class="flex flex-wrap items-center justify-center gap-1.5 pt-2">
              {#each HERO_FORMAT_CHIPS as fmt (fmt)}
                <span class="mynx-chip text-caption2 text-text-secondary">{fmt}</span>
              {/each}
            </div>
          </div>
        </div>
      {:else}
        <!-- Unified 40px Stage Header -->
        <div class="flex flex-wrap items-center gap-2 border-b border-border px-3 py-1.5">
          <div
            class="inline-flex items-center gap-0.5 rounded-lg bg-surface-2/70 p-0.5"
            role="tablist"
            aria-label={t("imgconv.title")}
          >
            <button
              type="button"
              role="tab"
              aria-selected={stageTab === "preview"}
              class="rounded-md px-2.5 py-1 text-footnote transition-colors {stageTab === 'preview'
                ? 'bg-surface font-semibold text-accent shadow-xs'
                : 'text-text-secondary hover:text-text'}"
              onclick={() => (stageTab = "preview")}
            >
              {t("imgconv.tabPreview")}
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={stageTab === "queue"}
              class="inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-footnote transition-colors {stageTab ===
              'queue'
                ? 'bg-surface font-semibold text-accent shadow-xs'
                : 'text-text-secondary hover:text-text'}"
              onclick={() => (stageTab = "queue")}
            >
              <span>{t("imgconv.tabQueue")}</span>
              <span class="mynx-chip mynx-num">{files.length}</span>
            </button>
            {#if summary}
              <button
                type="button"
                role="tab"
                aria-selected={stageTab === "results"}
                class="inline-flex items-center gap-1.5 rounded-md px-2.5 py-1 text-footnote transition-colors {stageTab ===
                'results'
                  ? 'bg-surface font-semibold text-accent shadow-xs'
                  : 'text-text-secondary hover:text-text'}"
                onclick={() => (stageTab = "results")}
              >
                <span>{t("imgconv.tabResults")}</span>
                <span class="mynx-chip mynx-num">
                  {summary.ok}/{summary.ok + summary.failed}
                </span>
              </button>
            {/if}
          </div>

          <div class="ml-auto flex flex-wrap items-center gap-1.5">
            {#if stageTab === "results" && summary}
              {#if summary.failed > 0}
                <button
                  type="button"
                  class="mynx-btn h-7 min-h-7 px-2 text-footnote {showOnlyFailed
                    ? 'border-accent bg-selected text-accent'
                    : ''}"
                  onclick={() => (showOnlyFailed = !showOnlyFailed)}
                >
                  {t("imgconv.onlyFailed")} ({summary.failed})
                </button>
                <button
                  type="button"
                  class="mynx-btn h-7 min-h-7 px-2 text-footnote"
                  onclick={() => void retryFailedConversion()}
                  disabled={running}
                >
                  <IconRefresh size={12} stroke={1.75} aria-hidden="true" />
                  {t("imgconv.retryFailed")}
                </button>
              {/if}
              {#if firstOutput}
                <button type="button" class="mynx-link" onclick={() => void openOutputDir()}>
                  <IconFolderOpen size={14} stroke={1.75} aria-hidden="true" />
                  {t("imgconv.openFolder")}
                </button>
              {/if}
            {:else}
              <button
                type="button"
                class="mynx-btn h-7 min-h-7 px-2.5 text-footnote"
                data-image-add-files
                onkeydown={(event) => void handleFileToolbarKeydown(event)}
                onclick={() => void pickFiles()}
                disabled={running}
              >
                <IconPhotoPlus size={13} stroke={1.75} aria-hidden="true" />
                <span>{t("imgconv.addFiles")}</span>
              </button>
              <button
                type="button"
                class="mynx-btn h-7 min-h-7 px-2.5 text-footnote"
                onclick={() => void pickFolder()}
                disabled={running}
              >
                <IconFolderPlus size={13} stroke={1.75} aria-hidden="true" />
                <span>{t("imgconv.addFolder")}</span>
              </button>
              <button
                type="button"
                class="mynx-btn mynx-btn-ghost h-7 w-7 min-h-7 justify-center rounded-full p-0"
                onclick={() => void pasteFromClipboardApi()}
                disabled={running}
                aria-label={t("imgconv.paste")}
                title={t("imgconv.pasteHint")}
              >
                <IconClipboard size={14} stroke={1.75} aria-hidden="true" />
              </button>
              {#if files.length > 0}
                <button
                  type="button"
                  class="mynx-btn mynx-btn-ghost h-7 w-7 min-h-7 justify-center rounded-full p-0 text-danger"
                  onclick={() => (clearFilesOpen = true)}
                  disabled={running}
                  aria-label={t("imgconv.clear")}
                  title={t("imgconv.clear")}
                >
                  <IconTrash size={14} stroke={1.75} aria-hidden="true" />
                </button>
              {/if}
            {/if}
          </div>
        </div>

        {#if stageTab === "preview"}
          <BeforeAfterPreview />

          {#if files.length > 0}
            <div
              class="flex shrink-0 items-center gap-2 border-t border-border bg-surface-2/40 px-2.5 py-1"
            >
              <div
                class="flex min-w-0 flex-1 items-center gap-2 overflow-x-auto px-1 pt-1 pb-1.5 scroll-px-1"
                role="listbox"
                aria-label={t("imgconv.files")}
              >
                {#each filmstripFiles as item, index (item.path)}
                  {@const active = imageState.selectedPath === item.path}
                  <div
                    class="mynx-film-tile relative shrink-0 rounded-lg p-1 transition-colors {active
                      ? 'bg-selected inset-ring-2 inset-ring-accent'
                      : 'hover:bg-hover'}"
                  >
                    <button
                      type="button"
                      class="flex w-full flex-col items-center gap-1 text-center"
                      role="option"
                      aria-selected={active}
                      onclick={() => selectPreviewFile(item.path)}
                      title={item.path}
                    >
                      <span
                        class="mynx-film-thumb flex items-center justify-center overflow-hidden rounded-md border border-border bg-surface"
                      >
                        {#if item.thumb}
                          <img
                            src={item.thumb}
                            alt=""
                            aria-hidden="true"
                            class="h-full w-full object-cover"
                          />
                        {:else}
                          <IconPhoto
                            size={16}
                            stroke={1.6}
                            class="text-text-secondary"
                            aria-hidden="true"
                          />
                        {/if}
                      </span>
                      <span class="mynx-truncate block w-full text-caption2 text-text">
                        {item.name}
                      </span>
                    </button>
                    <button
                      type="button"
                      class="mynx-film-remove absolute right-0.5 top-0.5 flex items-center justify-center rounded-full border border-border bg-elevated/95 text-text-secondary shadow-xs backdrop-blur hover:text-danger"
                      disabled={running}
                      aria-label={`${t("imgconv.removeFile")}: ${item.name}`}
                      title={t("imgconv.removeFile")}
                      onclick={() => void removeFileAt(index, item.path)}
                    >
                      <IconX size={10} stroke={2} aria-hidden="true" />
                    </button>
                  </div>
                {/each}

                {#if files.length > FILMSTRIP_CAP}
                  <button
                    type="button"
                    class="mynx-btn mynx-num h-8 shrink-0 px-2.5 text-footnote"
                    onclick={() => (stageTab = "queue")}
                  >
                    +{files.length - FILMSTRIP_CAP}
                  </button>
                {/if}

                <button
                  type="button"
                  class="mynx-film-add flex shrink-0 items-center justify-center rounded-md border border-dashed border-border text-text-secondary transition-colors hover:border-accent hover:text-accent"
                  disabled={running}
                  aria-label={t("imgconv.addMore")}
                  title={t("imgconv.addMore")}
                  onclick={() => void pickFiles()}
                >
                  <IconPlus size={16} stroke={1.8} aria-hidden="true" />
                </button>
              </div>

              {#if totalSize > 0}
                <span class="mynx-num hidden shrink-0 px-1 text-caption2 text-text-secondary sm:inline">
                  {t("imgconv.fileCount", { count: files.length })} · {formatBytes(totalSize)}
                </span>
              {/if}
            </div>
          {/if}
        {:else if stageTab === "queue"}
          <div bind:this={fileListEl} class="min-h-0 flex-1 overflow-y-auto p-2.5">
            {#if files.length === 0}
              <div
                class="flex h-full min-h-[160px] items-center justify-center p-4 text-center text-callout text-text-secondary"
              >
                {t("imgconv.dropHint")}
              </div>
            {:else}
              <ul
                class="relative w-full"
                aria-label={t("imgconv.files")}
                style:height={`${$fileListVirtualizer.getTotalSize()}px`}
              >
                {#each $fileListVirtualizer.getVirtualItems() as virtualRow (files[virtualRow.index]?.path)}
                  {@const item = files[virtualRow.index]}
                  {#if item}
                    {@const isSelected = imageState.selectedPath === item.path}
                    <li
                      class="mynx-queue-row absolute left-0 top-0 flex w-full items-center gap-3 rounded-lg px-2 py-1 transition-colors {isSelected
                        ? 'bg-selected'
                        : 'hover:bg-hover'}"
                      data-index={virtualRow.index}
                      aria-posinset={virtualRow.index + 1}
                      aria-setsize={files.length}
                      style:transform={`translateY(${virtualRow.start}px)`}
                    >
                      <button
                        type="button"
                        class="flex min-w-0 flex-1 items-center gap-3 text-left"
                        onclick={() => {
                          selectPreviewFile(item.path);
                          stageTab = "preview";
                        }}
                        aria-label={`${t("imgconv.previewSelect")}: ${item.name}`}
                      >
                        <span
                          class="mynx-queue-thumb flex shrink-0 items-center justify-center overflow-hidden rounded-md border border-border bg-surface-2"
                        >
                          {#if item.thumb}
                            <img
                              src={item.thumb}
                              alt=""
                              aria-hidden="true"
                              class="h-full w-full object-cover"
                            />
                          {:else}
                            <IconPhoto
                              size={16}
                              stroke={1.6}
                              class="text-text-secondary"
                              aria-hidden="true"
                            />
                          {/if}
                        </span>
                        <span class="min-w-0 flex-1">
                          <span
                            class="mynx-truncate block text-callout {isSelected
                              ? 'font-semibold text-text'
                              : 'font-medium text-text'}"
                            title={item.path}
                          >
                            {item.name}
                          </span>
                          <span class="mynx-truncate block text-footnote text-text-secondary">
                            {item.path}
                          </span>
                        </span>
                        <span class="mynx-num hidden shrink-0 text-footnote text-text-secondary sm:inline">
                          {[item.dims, item.size !== null ? formatBytes(item.size) : null]
                            .filter(Boolean)
                            .join(" · ")}
                        </span>
                      </button>
                      <button
                        type="button"
                        class="mynx-btn mynx-btn-ghost h-7 w-7 min-h-7 shrink-0 justify-center rounded-full p-0 text-text-secondary hover:text-danger"
                        data-image-remove-index={virtualRow.index}
                        disabled={running}
                        onfocus={() => (focusedFileIndex = virtualRow.index)}
                        onblur={(event) => {
                          if (
                            !(event.relatedTarget instanceof Node) ||
                            !fileListEl?.contains(event.relatedTarget)
                          ) {
                            focusedFileIndex = null;
                          }
                        }}
                        onkeydown={(event) => void handleFileRemoveKeydown(event, virtualRow.index)}
                        onclick={() => void removeFileAt(virtualRow.index, item.path)}
                        aria-label={`${t("imgconv.removeFile")}: ${item.name}`}
                        title={t("imgconv.removeFile")}
                      >
                        <IconX size={13} stroke={1.75} aria-hidden="true" />
                      </button>
                    </li>
                  {/if}
                {/each}
              </ul>
            {/if}
          </div>

          <div
            class="flex items-center justify-between gap-2 border-t border-border px-3 py-2 text-footnote text-text-secondary"
          >
            <span class="mynx-num">
              {t("imgconv.fileCount", { count: files.length })}{totalSize > 0
                ? ` · ${formatBytes(totalSize)}`
                : ""}
            </span>
          </div>
        {:else if summary}
          <div class="mynx-workspace flex min-h-0 flex-1 flex-col">
            <div class="min-h-0 flex-1 overflow-auto">
              <table class="w-full border-collapse text-callout">
                <thead>
                  <tr class="sticky top-0 text-left text-text-secondary">
                    <th class="px-3 py-2">#</th>
                    <th class="px-3 py-2">{t("imgconv.colFile")}</th>
                    <th class="px-3 py-2">{t("imgconv.colOriginal")}</th>
                    <th class="px-3 py-2">{t("imgconv.colOutput")}</th>
                    <th class="px-3 py-2">{t("imgconv.colRatio")}</th>
                    <th class="px-3 py-2">{t("imgconv.colStatus")}</th>
                    <th class="px-3 py-2">{t("imgconv.colError")}</th>
                    <th class="px-3 py-2">{t("imgconv.colOutputs")}</th>
                  </tr>
                </thead>
                <tbody>
                  {#each visibleResults as item (item.index)}
                    <tr class="border-t {item.status === 'failed' ? 'bg-danger/5' : ''}">
                      <td class="mynx-num px-3 py-2 text-text-secondary">{item.index + 1}</td>
                      <td class="max-w-[220px] px-3 py-2">
                        <CopyableText text={item.source} label={baseName(item.source)} />
                        {#if item.outputs.length > 1}
                          <span class="mynx-chip ml-1">
                            {t("imgconv.pages", { count: item.outputs.length })}
                          </span>
                        {/if}
                      </td>
                      <td class="mynx-num whitespace-nowrap px-3 py-2">
                        {formatBytes(item.originalBytes)}
                      </td>
                      <td class="mynx-num whitespace-nowrap px-3 py-2">
                        {item.status === "ok" ? formatBytes(item.outputBytes) : "—"}
                      </td>
                      <td class="mynx-num whitespace-nowrap px-3 py-2">{ratioLabel(item)}</td>
                      <td class="px-3 py-2">
                        {#if item.status === "ok"}
                          <span class="mynx-badge mynx-badge-success">{t("imgconv.ok")}</span>
                        {:else}
                          <span class="mynx-badge mynx-badge-error">{t("imgconv.failed")}</span>
                        {/if}
                      </td>
                      <td class="max-w-[200px] px-3 py-2">
                        {#if item.error}
                          <span
                            class="mynx-truncate block text-footnote text-danger"
                            title={item.error}
                          >
                            {item.error}
                          </span>
                        {:else}
                          <span class="text-text-secondary">—</span>
                        {/if}
                      </td>
                      <td class="max-w-[220px] px-3 py-2">
                        {#if item.outputs.length > 0}
                          <CopyableText text={item.outputs[0]} label={baseName(item.outputs[0])} />
                          {#if item.outputs.length > 1}
                            <span class="text-footnote text-text-secondary">
                              +{item.outputs.length - 1}
                            </span>
                          {/if}
                        {:else}
                          <span class="text-text-secondary">—</span>
                        {/if}
                      </td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>

            <div
              class="flex items-center justify-between gap-2 border-t border-border px-3 py-2 text-callout"
            >
              <span class="mynx-truncate mynx-num text-text-secondary">
                {t("imgconv.summary", { ok: summary.ok, failed: summary.failed })}
                {#if summary.status === "cancelled"}
                  · {t("imgconv.cancelled")}
                {/if}
              </span>
              {#if totalSaved > 0}
                <strong class="mynx-num shrink-0 text-success">
                  {t("imgconv.saved", { percent: totalSaved })}
                </strong>
              {/if}
            </div>
          </div>
        {/if}
      {/if}
    </div>

    <!-- ── Right Column: macOS 27 Export Inspector ────────────────────────── -->
    <aside class="mynx-card mynx-content-surface mynx-img-inspector flex min-h-0 min-w-0 flex-col overflow-hidden">
      <div class="flex items-center gap-2 border-b border-border px-3 py-2">
        <IconAdjustments
          size={15}
          stroke={1.75}
          class="shrink-0 text-text-secondary"
          aria-hidden="true"
        />
        <span class="text-callout font-semibold">{t("imgconv.inspectorTitle")}</span>

        <Popover.Root bind:open={presetPopoverOpen}>
          <Popover.Trigger
            class="mynx-btn ml-auto h-7 min-h-7 px-2.5 text-footnote"
            aria-label={t("imgconv.presets")}
          >
            <IconSparkles size={13} stroke={1.8} class="text-accent" aria-hidden="true" />
            <span>{t("imgconv.presetMenu")}</span>
            <IconChevronDown size={12} stroke={1.8} aria-hidden="true" />
          </Popover.Trigger>
          <Popover.Portal>
            <Popover.Content
              class="mynx-card mynx-popover z-50 flex w-[min(300px,88vw)] flex-col gap-1 p-1.5 shadow-(--mynx-shadow-pop)"
              sideOffset={6}
              align="end"
            >
              <p class="px-2.5 pt-1 text-caption2 font-semibold text-text-secondary">
                {t("imgconv.presetBuiltIn")}
              </p>
              <div class="flex flex-col">
                {#each BUILT_IN_PRESETS as preset (preset.id)}
                  <button
                    type="button"
                    class="flex flex-col rounded-(--mynx-radius-control) px-2.5 py-1.5 text-left transition-colors hover:bg-hover"
                    onclick={() => {
                      applyPreset(preset.patch);
                      presetPopoverOpen = false;
                    }}
                  >
                    <span class="text-callout font-medium text-text">{t(preset.labelKey)}</span>
                    <span class="text-caption2 text-text-secondary">{t(preset.descKey)}</span>
                  </button>
                {/each}
              </div>

              {#if settings.customPresets.length > 0}
                <p
                  class="mt-1 border-t border-border px-2.5 pt-2 text-caption2 font-semibold text-text-secondary"
                >
                  {t("imgconv.presetCustom")}
                </p>
                <div class="flex max-h-40 flex-col overflow-y-auto">
                  {#each settings.customPresets as custom (custom.id)}
                    <div
                      class="flex items-center gap-1 rounded-(--mynx-radius-control) px-2 py-1 hover:bg-hover"
                    >
                      <button
                        type="button"
                        class="mynx-truncate min-w-0 flex-1 text-left text-callout font-medium text-text"
                        onclick={() => {
                          applyPreset(custom.settings);
                          presetPopoverOpen = false;
                        }}
                      >
                        {custom.name}
                      </button>
                      <button
                        type="button"
                        class="rounded-full p-1 text-text-secondary hover:text-danger"
                        aria-label={`${t("common.delete")}: ${custom.name}`}
                        onclick={() => deleteCustomPreset(custom.id)}
                      >
                        <IconX size={12} stroke={1.8} aria-hidden="true" />
                      </button>
                    </div>
                  {/each}
                </div>
              {/if}

              <div class="border-t border-border pt-1.5">
                <button
                  type="button"
                  class="flex w-full items-center gap-1.5 rounded-(--mynx-radius-control) px-2.5 py-1.5 text-left text-callout font-medium text-accent hover:bg-hover"
                  onclick={() => {
                    presetPopoverOpen = false;
                    presetModalOpen = true;
                  }}
                >
                  <IconPlus size={14} stroke={1.8} aria-hidden="true" />
                  <span>{t("imgconv.savePreset")}</span>
                </button>
              </div>
            </Popover.Content>
          </Popover.Portal>
        </Popover.Root>
      </div>

      <!-- Scrollable Hairline-Divided Inspector Body -->
      <div class="mynx-img-settings min-h-0 flex-1 px-3 py-2.5">
        <div class="flex flex-col gap-3 border-b border-border pb-3">
          <div class="flex flex-col gap-1.5">
            <span class="flex items-center gap-1.5 text-callout font-medium">
              {t("imgconv.targetFormat")}
              <InfoTip text={t("imgconv.targetFormatTip")} />
            </span>
            <div
              class="mynx-img-formats grid grid-cols-4 gap-1 rounded-lg bg-surface-2/70 p-1"
              role="radiogroup"
              aria-label={t("imgconv.targetFormat")}
            >
              {#each FORMAT_OPTIONS as opt (opt.id)}
                {@const active = settings.outputFormat === opt.id}
                <button
                  type="button"
                  role="radio"
                  aria-checked={active}
                  class="rounded-md px-1.5 py-1.5 text-center text-footnote transition-colors {opt.span2
                    ? 'col-span-2'
                    : ''} {active
                    ? 'bg-surface font-semibold text-accent shadow-xs'
                    : 'text-text-secondary hover:bg-hover hover:text-text'}"
                  onclick={() => updateSettings({ outputFormat: opt.id })}
                >
                  {opt.labelKey ? t(opt.labelKey) : opt.raw}
                </button>
              {/each}
            </div>
          </div>

          {#if settings.outputFormat === "png" || settings.outputFormat === "webp" || settings.outputFormat === "pdf" || settings.outputFormat === "original"}
            <div class="flex flex-col gap-1.5">
              <span class="flex items-center gap-1.5 text-footnote font-medium text-text-secondary">
                {t("imgconv.compression")}
                <InfoTip text={t("imgconv.compressionHint")} />
              </span>
              <div
                class="grid grid-cols-2 gap-1 rounded-lg bg-surface-2/70 p-0.5"
                role="radiogroup"
                aria-label={t("imgconv.compression")}
              >
                {#each MODE_OPTIONS as option (option.id)}
                  {@const active = settings.mode === option.id}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={active}
                    class="mynx-truncate rounded-md px-2 py-1 text-footnote transition-colors {active
                      ? 'bg-surface font-semibold text-accent shadow-xs'
                      : 'text-text-secondary hover:text-text'}"
                    onclick={() => updateSettings({ mode: option.id })}
                  >
                    {t(option.key)}
                  </button>
                {/each}
              </div>
            </div>
          {/if}

          {#if (settings.outputFormat === "png" || settings.outputFormat === "original") && settings.mode === "lossless"}
            <div class="flex flex-col gap-1">
              <span class="text-footnote font-medium text-text-secondary">
                {t("imgconv.optimizeLevel")}
              </span>
              <div
                class="grid grid-cols-3 gap-1 rounded-lg bg-surface-2/70 p-0.5"
                role="radiogroup"
                aria-label={t("imgconv.optimizeLevel")}
              >
                {#each LEVEL_OPTIONS as option (option.id)}
                  {@const active = settings.optimizeLevel === option.id}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={active}
                    class="rounded-md px-2 py-1 text-footnote transition-colors {active
                      ? 'bg-surface font-semibold text-accent shadow-xs'
                      : 'text-text-secondary hover:text-text'}"
                    onclick={() => updateSettings({ optimizeLevel: option.id })}
                  >
                    {t(option.key)}
                  </button>
                {/each}
              </div>
            </div>
          {/if}

          {#if settings.outputFormat === "png" && settings.mode === "lossy"}
            <div class="grid grid-cols-2 items-center gap-3">
              <label class="flex flex-col gap-1">
                <span class="text-footnote font-medium text-text-secondary">
                  {t("imgconv.colors")}
                </span>
                <select
                  class="mynx-input"
                  value={String(settings.colors)}
                  onchange={(e) => updateSettings({ colors: Number(e.currentTarget.value) })}
                >
                  {#each COLOR_COUNTS as count (count)}
                    <option value={String(count)}>{count}</option>
                  {/each}
                </select>
              </label>
              <div class="flex items-center justify-between gap-2 pt-4">
                <span class="text-footnote font-medium text-text-secondary">
                  {t("imgconv.dither")}
                </span>
                {@render toggleSwitch(
                  settings.dither,
                  (next) => updateSettings({ dither: next }),
                  t("imgconv.dither"),
                )}
              </div>
            </div>
          {/if}

          {#if settings.outputFormat === "jpeg" || settings.outputFormat === "avif" || ((settings.outputFormat === "webp" || settings.outputFormat === "pdf" || settings.outputFormat === "original") && settings.mode === "lossy")}
            <label class="flex flex-col gap-1">
              <span class="flex items-center justify-between text-footnote font-medium text-text-secondary">
                <span class="flex items-center gap-1.5">
                  {t("imgconv.quality")}
                  <InfoTip text={t("imgconv.qualityTip")} />
                </span>
                <span class="mynx-num font-semibold text-text">{settings.quality}</span>
              </span>
              <input
                type="range"
                min="10"
                max="100"
                step="1"
                value={settings.quality}
                oninput={(e) => updateSettings({ quality: Number(e.currentTarget.value) })}
                aria-label={t("imgconv.quality")}
              />
            </label>
          {/if}

          {#if settings.outputFormat === "avif"}
            <label class="flex flex-col gap-1">
              <span class="flex items-center justify-between text-footnote font-medium text-text-secondary">
                <span class="flex items-center gap-1.5">
                  {t("imgconv.avifSpeed")}
                  <InfoTip text={t("imgconv.avifSpeedTip")} />
                </span>
                <span class="mynx-num font-semibold text-text">{settings.avifSpeed} / 10</span>
              </span>
              <input
                type="range"
                min="1"
                max="10"
                step="1"
                value={settings.avifSpeed}
                oninput={(e) => updateSettings({ avifSpeed: Number(e.currentTarget.value) })}
                aria-label={t("imgconv.avifSpeed")}
              />
            </label>
          {/if}

          {#if settings.outputFormat === "tiff"}
            <div class="flex flex-col gap-1">
              <span class="flex items-center gap-1.5 text-footnote font-medium text-text-secondary">
                {t("imgconv.tiffCompression")}
                <InfoTip text={t("imgconv.tiffCompressionTip")} />
              </span>
              <div
                class="grid grid-cols-3 gap-1 rounded-lg bg-surface-2/70 p-0.5"
                role="radiogroup"
                aria-label={t("imgconv.tiffCompression")}
              >
                {#each TIFF_COMPRESSIONS as opt (opt.id)}
                  {@const active = settings.tiffCompression === opt.id}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={active}
                    class="rounded-md px-2 py-1 text-footnote transition-colors {active
                      ? 'bg-surface font-semibold text-accent shadow-xs'
                      : 'text-text-secondary hover:text-text'}"
                    onclick={() => updateSettings({ tiffCompression: opt.id })}
                  >
                    {opt.key ? t(opt.key) : opt.raw}
                  </button>
                {/each}
              </div>
            </div>
          {/if}

          {#if settings.outputFormat === "pdf"}
            <div class="flex items-center justify-between gap-2">
              <span class="flex items-center gap-1.5 text-callout font-medium">
                {t("imgconv.pdfMerge")}
                <InfoTip text={t("imgconv.pdfMergeTip")} />
              </span>
              {@render toggleSwitch(
                settings.pdfMerge,
                (next) => updateSettings({ pdfMerge: next }),
                t("imgconv.pdfMerge"),
              )}
            </div>
          {/if}

          {#if settings.outputFormat === "ico"}
            <div class="flex flex-col gap-1.5">
              <span class="text-footnote font-medium text-text-secondary">
                {t("imgconv.icoSizes")}
              </span>
              <div class="flex flex-wrap gap-1">
                {#each ICO_SIZE_CHOICES as sz (sz)}
                  {@const active = settings.icoSizes.includes(sz)}
                  <button
                    type="button"
                    class="mynx-num rounded-md border px-2 py-1 text-caption2 transition-colors {active
                      ? 'border-accent bg-selected font-semibold text-accent'
                      : 'border-border bg-surface text-text-secondary hover:text-text'}"
                    aria-pressed={active}
                    onclick={() => toggleIcoSize(sz)}
                  >
                    {sz}
                  </button>
                {/each}
              </div>
            </div>
          {/if}

          {#if settings.outputFormat === "jpeg" || settings.outputFormat === "bmp" || settings.outputFormat === "pdf" || tf.flattenAlpha}
            <div class="flex items-center justify-between gap-2">
              <span class="flex items-center gap-1.5 text-footnote font-medium text-text-secondary">
                {t("imgconv.matteColor")}
                <InfoTip text={t("imgconv.matteColorTip")} />
              </span>
              <input
                type="color"
                class="mynx-input h-7 w-11 cursor-pointer p-0.5"
                value={settings.backgroundColor || DEFAULT_BG_HEX}
                onchange={(e) => updateSettings({ backgroundColor: e.currentTarget.value })}
                aria-label={t("imgconv.matteColor")}
              />
            </div>
          {/if}
        </div>

        <section class="mynx-img-setting-group" aria-labelledby="{id}-transform">
          <h2 id="{id}-transform">
            <span class="min-w-0 flex-1">{t("imgconv.secTransform")}</span>
            {#if transformActive}
              <span class="mynx-chip text-accent">{t("imgconv.activeBadge")}</span>
            {/if}
          </h2>
          <div class="flex flex-col gap-2.5">
            <select
              class="mynx-input"
              value={tf.resizeMode}
              onchange={(e) => updateTransform({ resizeMode: e.currentTarget.value as ResizeMode })}
              aria-label={t("imgconv.resizeMode")}
            >
              {#each RESIZE_MODES as opt (opt.id)}
                <option value={opt.id}>{t(opt.key)}</option>
              {/each}
            </select>

            {#if tf.resizeMode === "percent"}
              <label class="flex flex-col gap-1">
                <span class="flex items-center justify-between text-footnote text-text-secondary">
                  <span>{t("imgconv.scalePercent")}</span>
                  <span class="mynx-num font-semibold text-text">{tf.resizePercent}%</span>
                </span>
                <input
                  type="range"
                  min="5"
                  max="200"
                  step="5"
                  value={tf.resizePercent}
                  oninput={(e) =>
                    updateTransform({ resizePercent: Number(e.currentTarget.value) })}
                />
              </label>
            {:else if tf.resizeMode !== "none"}
              <div class="grid grid-cols-2 gap-2">
                {#if tf.resizeMode !== "height"}
                  <label class="flex flex-col gap-1">
                    <span class="text-caption2 text-text-secondary">
                      {tf.resizeMode === "longest" ? t("imgconv.maxEdgePx") : t("imgconv.widthPx")}
                    </span>
                    <input
                      type="number"
                      min="1"
                      max="32768"
                      class="mynx-input mynx-num"
                      value={tf.resizeWidth}
                      onchange={(e) =>
                        updateTransform({
                          resizeWidth: Math.max(1, Math.round(Number(e.currentTarget.value) || 1)),
                        })}
                    />
                  </label>
                {/if}
                {#if tf.resizeMode === "height" || tf.resizeMode === "fit" || tf.resizeMode === "fill" || tf.resizeMode === "exact"}
                  <label class="flex flex-col gap-1">
                    <span class="text-caption2 text-text-secondary">{t("imgconv.heightPx")}</span>
                    <input
                      type="number"
                      min="1"
                      max="32768"
                      class="mynx-input mynx-num"
                      value={tf.resizeHeight}
                      onchange={(e) =>
                        updateTransform({
                          resizeHeight: Math.max(1, Math.round(Number(e.currentTarget.value) || 1)),
                        })}
                    />
                  </label>
                {/if}
              </div>
            {/if}

            {#if tf.resizeMode !== "none"}
              <div class="grid grid-cols-2 items-center gap-2">
                <select
                  class="mynx-input"
                  value={tf.resizeFilter}
                  aria-label={t("imgconv.resizeFilter")}
                  onchange={(e) =>
                    updateTransform({ resizeFilter: e.currentTarget.value as ResizeFilter })}
                >
                  {#each RESIZE_FILTERS as f (f.id)}
                    <option value={f.id}>{t(f.key)}</option>
                  {/each}
                </select>
                <div class="flex items-center justify-between gap-2">
                  <span class="mynx-truncate text-footnote text-text-secondary">
                    {t("imgconv.noUpscale")}
                  </span>
                  {@render toggleSwitch(
                    tf.noUpscale,
                    (next) => updateTransform({ noUpscale: next }),
                    t("imgconv.noUpscale"),
                  )}
                </div>
              </div>
            {/if}

            <div class="flex items-center gap-1.5">
              <IconRotateClockwise
                size={13}
                stroke={1.75}
                class="shrink-0 text-text-secondary"
                aria-hidden="true"
              />
              <div class="inline-flex flex-1 items-center gap-0.5 rounded-lg bg-surface-2/70 p-0.5">
                {#each ROTATE_STEPS as deg (deg)}
                  {@const active = tf.rotate === deg}
                  <button
                    type="button"
                    class="mynx-num flex-1 rounded-md py-1 text-caption2 transition-colors {active
                      ? 'bg-surface font-semibold text-accent shadow-xs'
                      : 'text-text-secondary hover:text-text'}"
                    aria-pressed={active}
                    onclick={() => updateTransform({ rotate: deg })}
                  >
                    {deg}°
                  </button>
                {/each}
              </div>
              <button
                type="button"
                class="mynx-btn h-7 w-7 min-h-7 justify-center p-0 {tf.flipHorizontal
                  ? 'border-accent bg-selected text-accent'
                  : ''}"
                aria-pressed={tf.flipHorizontal}
                aria-label={t("imgconv.flipH")}
                title={t("imgconv.flipH")}
                onclick={() => updateTransform({ flipHorizontal: !tf.flipHorizontal })}
              >
                <IconFlipHorizontal size={13} stroke={1.75} aria-hidden="true" />
              </button>
              <button
                type="button"
                class="mynx-btn h-7 w-7 min-h-7 justify-center p-0 {tf.flipVertical
                  ? 'border-accent bg-selected text-accent'
                  : ''}"
                aria-pressed={tf.flipVertical}
                aria-label={t("imgconv.flipV")}
                title={t("imgconv.flipV")}
                onclick={() => updateTransform({ flipVertical: !tf.flipVertical })}
              >
                <IconFlipVertical size={13} stroke={1.75} aria-hidden="true" />
              </button>
            </div>

            <div class="mynx-form-rows flex flex-col">
              <div class="flex flex-col gap-2">
                <div class="flex items-center justify-between gap-2">
                  <span class="flex items-center gap-1.5 text-footnote font-medium">
                    {t("imgconv.autoTrim")}
                    <InfoTip text={t("imgconv.autoTrimTip")} />
                  </span>
                  {@render toggleSwitch(
                    tf.autoTrim,
                    (next) => updateTransform({ autoTrim: next }),
                    t("imgconv.autoTrim"),
                  )}
                </div>
                {#if tf.autoTrim}
                  <div class="grid grid-cols-2 gap-2">
                    <label class="flex flex-col gap-0.5">
                      <span class="text-caption2 text-text-secondary">
                        {t("imgconv.trimTolerance")} ({tf.trimTolerance})
                      </span>
                      <input
                        type="range"
                        min="0"
                        max="48"
                        step="1"
                        value={tf.trimTolerance}
                        oninput={(e) =>
                          updateTransform({ trimTolerance: Number(e.currentTarget.value) })}
                      />
                    </label>
                    <label class="flex flex-col gap-0.5">
                      <span class="text-caption2 text-text-secondary">
                        {t("imgconv.trimPadding")}
                      </span>
                      <input
                        type="number"
                        min="0"
                        max="500"
                        class="mynx-input mynx-num"
                        value={tf.trimPadding}
                        onchange={(e) =>
                          updateTransform({
                            trimPadding: Math.max(0, Math.round(Number(e.currentTarget.value) || 0)),
                          })}
                      />
                    </label>
                  </div>
                {/if}
              </div>

              <div class="flex items-center justify-between gap-2">
                <span class="text-footnote font-medium">{t("imgconv.grayscale")}</span>
                {@render toggleSwitch(
                  tf.grayscale,
                  (next) => updateTransform({ grayscale: next }),
                  t("imgconv.grayscale"),
                )}
              </div>

              <div class="flex items-center justify-between gap-2">
                <span class="text-footnote font-medium">{t("imgconv.invert")}</span>
                {@render toggleSwitch(
                  tf.invert,
                  (next) => updateTransform({ invert: next }),
                  t("imgconv.invert"),
                )}
              </div>

              <div class="flex items-center justify-between gap-2">
                <span class="text-footnote font-medium">{t("imgconv.flattenAlpha")}</span>
                {@render toggleSwitch(
                  tf.flattenAlpha,
                  (next) => updateTransform({ flattenAlpha: next }),
                  t("imgconv.flattenAlpha"),
                )}
              </div>
            </div>

            {#if transformActive}
              <button
                type="button"
                class="mynx-link self-start text-footnote"
                onclick={resetTransform}
              >
                {t("imgconv.resetTransform")}
              </button>
            {/if}
          </div>
        </section>

        <section class="mynx-img-setting-group" aria-labelledby="{id}-watermark">
          <h2 id="{id}-watermark">
            <span class="min-w-0 flex-1">{t("imgconv.watermark")}</span>
            {#if settings.watermarkOn}
              <span class="mynx-chip text-accent">{t("imgconv.activeBadge")}</span>
            {/if}
          </h2>
          <div class="flex flex-col gap-2.5">
            <div class="flex items-center justify-between gap-2">
              <span class="text-callout font-medium">{t("imgconv.watermarkOn")}</span>
              {@render toggleSwitch(
                settings.watermarkOn,
                (next) => updateSettings({ watermarkOn: next }),
                t("imgconv.watermark"),
              )}
            </div>

            {#if settings.watermarkOn}
              <div
                class="grid grid-cols-2 gap-1 rounded-lg bg-surface-2/70 p-0.5"
                role="radiogroup"
                aria-label={t("imgconv.wmKind")}
              >
                {#each WM_KIND_OPTIONS as option (option.id)}
                  {@const active = wm.kind === option.id}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={active}
                    class="rounded-md px-2 py-1 text-footnote transition-colors {active
                      ? 'bg-surface font-semibold text-accent shadow-xs'
                      : 'text-text-secondary hover:text-text'}"
                    onclick={() => updateWatermark({ kind: option.id })}
                  >
                    {t(option.key)}
                  </button>
                {/each}
              </div>

              {#if wm.kind === "text"}
                <input
                  type="text"
                  class="mynx-input"
                  value={wm.content}
                  placeholder={t("imgconv.wmContentHint")}
                  aria-label={t("imgconv.wmContent")}
                  oninput={(e) => updateWatermark({ content: e.currentTarget.value })}
                />
                <div class="grid grid-cols-2 gap-2">
                  <select
                    class="mynx-input"
                    value={wm.font}
                    aria-label={t("imgconv.font")}
                    onchange={(e) => updateWatermark({ font: e.currentTarget.value })}
                  >
                    {#each FONTS as font (font)}
                      <option value={font}>{font}</option>
                    {/each}
                  </select>
                  <select
                    class="mynx-input mynx-num"
                    value={String(wm.fontSize)}
                    aria-label={t("imgconv.fontSize")}
                    onchange={(e) =>
                      updateWatermark({ fontSize: Number(e.currentTarget.value) })}
                  >
                    {#each FONT_SIZES as size (size)}
                      <option value={String(size)}>{size}</option>
                    {/each}
                  </select>
                </div>

                <div class="flex items-center justify-between gap-2">
                  <div class="flex items-center gap-2">
                    <span class="text-footnote text-text-secondary">{t("imgconv.bold")}</span>
                    {@render toggleSwitch(
                      wm.bold,
                      (next) => updateWatermark({ bold: next }),
                      t("imgconv.bold"),
                    )}
                  </div>
                  <div class="flex items-center gap-1">
                    <button
                      type="button"
                      class="mynx-btn h-7 w-7 min-h-7 justify-center p-0 {wm.color === 'white'
                        ? 'border-accent bg-selected'
                        : ''}"
                      aria-label={t("imgconv.white")}
                      title={t("imgconv.white")}
                      onclick={() => updateWatermark({ color: "white" })}
                    >
                      <span
                        class="mynx-swatch-white h-3 w-3 rounded-full border border-border"
                        aria-hidden="true"
                      ></span>
                    </button>
                    <button
                      type="button"
                      class="mynx-btn h-7 w-7 min-h-7 justify-center p-0 {wm.color === 'black'
                        ? 'border-accent bg-selected'
                        : ''}"
                      aria-label={t("imgconv.black")}
                      title={t("imgconv.black")}
                      onclick={() => updateWatermark({ color: "black" })}
                    >
                      <span
                        class="mynx-swatch-black h-3 w-3 rounded-full border border-border"
                        aria-hidden="true"
                      ></span>
                    </button>
                    <input
                      type="color"
                      class="mynx-input h-7 w-9 cursor-pointer p-0.5"
                      value={wmColorPickerValue(wm.color)}
                      onchange={(e) => updateWatermark({ color: e.currentTarget.value })}
                      aria-label={t("imgconv.color")}
                    />
                  </div>
                </div>
              {:else}
                <button type="button" class="mynx-btn w-full" onclick={() => void chooseLogo()}>
                  <IconPhoto size={14} stroke={1.75} aria-hidden="true" />
                  <span class="mynx-truncate">
                    {wm.imagePath ? baseName(wm.imagePath) : t("imgconv.chooseLogo")}
                  </span>
                </button>
              {/if}

              <div class="grid grid-cols-2 gap-2.5">
                <label class="flex flex-col gap-0.5">
                  <span class="flex items-center justify-between text-caption2 text-text-secondary">
                    <span>{t("imgconv.opacity")}</span>
                    <span class="mynx-num font-medium text-text">
                      {Math.round(wm.opacity * 100)}%
                    </span>
                  </span>
                  <input
                    type="range"
                    min="0.05"
                    max="1"
                    step="0.05"
                    value={wm.opacity}
                    oninput={(e) => updateWatermark({ opacity: Number(e.currentTarget.value) })}
                  />
                </label>
                <label class="flex flex-col gap-0.5">
                  <span class="flex items-center justify-between text-caption2 text-text-secondary">
                    <span>{t("imgconv.wmAngle")}</span>
                    <span class="mynx-num font-medium text-text">{wm.angle}°</span>
                  </span>
                  <input
                    type="range"
                    min="-90"
                    max="90"
                    step="5"
                    value={wm.angle}
                    oninput={(e) => updateWatermark({ angle: Number(e.currentTarget.value) })}
                  />
                </label>
              </div>

              <div class="flex items-start justify-between gap-3">
                <div class="grid grid-cols-3 gap-1">
                  {#each POSITION_GRID as option (option.id)}
                    <button
                      type="button"
                      class="flex h-7 w-7 items-center justify-center rounded-md border {wm.position ===
                      option.id
                        ? 'border-accent bg-selected'
                        : 'border-border bg-surface hover:border-accent'}"
                      aria-label={t(option.key)}
                      aria-pressed={wm.position === option.id}
                      title={t(option.key)}
                      onclick={() => updateWatermark({ position: option.id })}
                    >
                      <span
                        class="h-1.5 w-1.5 rounded-full {wm.position === option.id
                          ? 'bg-accent'
                          : 'bg-border'}"
                        aria-hidden="true"
                      ></span>
                    </button>
                  {/each}
                </div>

                <div class="flex flex-1 flex-col items-end gap-1.5">
                  <button
                    type="button"
                    class="mynx-btn h-7 min-h-7 px-2.5 text-footnote {wm.position ===
                    TILE_OPTION.id
                      ? 'border-accent bg-selected text-accent'
                      : ''}"
                    aria-pressed={wm.position === TILE_OPTION.id}
                    onclick={() =>
                      updateWatermark({
                        position: TILE_OPTION.id,
                        angle: wm.angle === 0 ? -30 : wm.angle,
                      })}
                  >
                    {t(TILE_OPTION.key)}
                  </button>
                  {#if wm.position === TILE_OPTION.id}
                    <label class="flex w-full flex-col gap-0.5">
                      <span class="text-right text-caption2 text-text-secondary">
                        {t("imgconv.tileGap")} ({wm.tileGap}px)
                      </span>
                      <input
                        type="range"
                        min="0"
                        max="300"
                        step="10"
                        value={wm.tileGap}
                        oninput={(e) => updateWatermark({ tileGap: Number(e.currentTarget.value) })}
                      />
                    </label>
                  {/if}
                </div>
              </div>

              {#if wm.kind === "image"}
                <label class="flex flex-col gap-1">
                  <span class="text-caption2 text-text-secondary">{t("imgconv.logoScale")}</span>
                  <select
                    class="mynx-input"
                    value={String(wm.scale)}
                    onchange={(e) => updateWatermark({ scale: Number(e.currentTarget.value) })}
                  >
                    {#each SCALE_STEPS as step (step)}
                      <option value={step}>{step}</option>
                    {/each}
                  </select>
                </label>
              {:else}
                <label class="flex flex-col gap-1">
                  <span class="text-caption2 text-text-secondary">{t("imgconv.background")}</span>
                  <select
                    class="mynx-input"
                    value={wm.background}
                    onchange={(e) => {
                      const found = BACKGROUND_OPTIONS.find(
                        (option) => option.id === e.currentTarget.value,
                      );
                      if (found) updateWatermark({ background: found.id });
                    }}
                  >
                    {#each BACKGROUND_OPTIONS as option (option.id)}
                      <option value={option.id}>{t(option.key)}</option>
                    {/each}
                  </select>
                </label>
              {/if}
            {/if}
          </div>
        </section>

        <section class="mynx-img-setting-group" aria-labelledby="{id}-output">
          <h2 id="{id}-output">
            <span class="min-w-0 flex-1">{t("imgconv.secDpiOutput")}</span>
            {#if settings.dpi}
              <span class="mynx-chip mynx-num text-accent">{settings.dpi} DPI</span>
            {/if}
          </h2>
          <div class="flex flex-col gap-2.5">
            <div class="flex flex-col gap-1">
              <span class="flex items-center gap-1.5 text-footnote font-medium text-text-secondary">
                {t("imgconv.dpiLabel")}
                <InfoTip text={t("imgconv.dpiTip")} />
              </span>
              <div
                class="grid grid-cols-4 gap-1 rounded-lg bg-surface-2/70 p-0.5"
                role="radiogroup"
                aria-label={t("imgconv.dpiLabel")}
              >
                {#each DPI_PILLS as pill (String(pill.value))}
                  {@const active = settings.dpi === pill.value}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={active}
                    class="mynx-num rounded-md px-1.5 py-1 text-caption2 transition-colors {active
                      ? 'bg-surface font-semibold text-accent shadow-xs'
                      : 'text-text-secondary hover:text-text'}"
                    onclick={() => updateSettings({ dpi: pill.value })}
                  >
                    {pill.labelKey ? t(pill.labelKey) : pill.raw}
                  </button>
                {/each}
              </div>
            </div>

            <div class="flex items-center justify-between gap-2">
              <span class="flex items-center gap-1.5 text-footnote font-medium">
                {t("imgconv.stripMetadata")}
                <InfoTip text={t("imgconv.stripMetadataTip")} />
              </span>
              {@render toggleSwitch(
                settings.stripMetadata,
                (next) => updateSettings({ stripMetadata: next }),
                t("imgconv.stripMetadata"),
              )}
            </div>

            <div class="flex flex-col gap-1 border-t border-border pt-2">
              <span class="text-caption2 font-medium text-text-secondary">
                {t("imgconv.svgScale")}
              </span>
              <div class="grid grid-cols-4 gap-1 rounded-lg bg-surface-2/70 p-0.5">
                {#each SVG_SCALES as s (s.value)}
                  {@const active = settings.svgScale === s.value && !settings.svgWidth}
                  <button
                    type="button"
                    class="mynx-num rounded-md px-1.5 py-1 text-caption2 transition-colors {active
                      ? 'bg-surface font-semibold text-accent shadow-xs'
                      : 'text-text-secondary hover:text-text'}"
                    onclick={() => updateSettings({ svgScale: s.value, svgWidth: null })}
                  >
                    {s.labelKey ? t(s.labelKey) : s.raw}
                  </button>
                {/each}
              </div>
              <label class="mt-1 flex items-center justify-between gap-2">
                <span class="text-caption2 text-text-secondary">{t("imgconv.svgWidth")}</span>
                <input
                  type="number"
                  min="0"
                  max="8192"
                  placeholder={t("imgconv.autoPlaceholder")}
                  class="mynx-input mynx-num w-24"
                  value={settings.svgWidth ?? ""}
                  onchange={(e) => {
                    const n = Number(e.currentTarget.value);
                    updateSettings({
                      svgWidth: Number.isFinite(n) && n > 0 ? Math.round(n) : null,
                    });
                  }}
                />
              </label>
            </div>

            <div class="flex flex-col gap-1.5 border-t border-border pt-2">
              <span class="text-footnote font-medium text-text-secondary">
                {t("imgconv.output")}
              </span>
              <div
                class="grid grid-cols-3 gap-1 rounded-lg bg-surface-2/70 p-0.5"
                role="radiogroup"
                aria-label={t("imgconv.output")}
              >
                {#each OUTPUT_MODES as option (option.id)}
                  {@const active = settings.outputMode === option.id}
                  <button
                    type="button"
                    role="radio"
                    aria-checked={active}
                    class="mynx-truncate rounded-md px-1.5 py-1 text-caption2 transition-colors {active
                      ? 'bg-surface font-semibold text-accent shadow-xs'
                      : 'text-text-secondary hover:text-text'}"
                    onclick={() => updateSettings({ outputMode: option.id })}
                  >
                    {t(option.key)}
                  </button>
                {/each}
              </div>
              {#if settings.outputMode === "custom"}
                <button type="button" class="mynx-btn w-full" onclick={() => void chooseOutputDir()}>
                  <IconFolderOpen size={14} stroke={1.75} aria-hidden="true" />
                  <span class="mynx-truncate">
                    {settings.customDir ? baseName(settings.customDir) : t("imgconv.chooseDir")}
                  </span>
                </button>
              {/if}
              {#if settings.outputMode !== "alongside"}
                <div class="flex items-center justify-between gap-2">
                  <span class="text-footnote text-text-secondary">
                    {t("imgconv.preserveTree")}
                  </span>
                  {@render toggleSwitch(
                    settings.preserveTree,
                    (next) => updateSettings({ preserveTree: next }),
                    t("imgconv.preserveTree"),
                  )}
                </div>
              {/if}
            </div>

            <div class="flex flex-col gap-1 border-t border-border pt-2">
              <span class="flex items-center gap-1.5 text-footnote font-medium text-text-secondary">
                {t("imgconv.namingTemplate")}
                <InfoTip text={t("imgconv.namingTemplateTip")} />
              </span>
              <input
                type="text"
                class="mynx-input"
                value={settings.namingTemplate}
                placeholder="{'{name}'}"
                aria-label={t("imgconv.namingTemplate")}
                oninput={(e) => updateSettings({ namingTemplate: e.currentTarget.value })}
              />
              <div class="flex flex-wrap gap-1">
                {#each NAMING_TOKENS as token (token)}
                  <button
                    type="button"
                    class="rounded-md border border-border bg-surface px-1.5 py-0.5 font-mono text-caption2 text-text-secondary hover:text-text"
                    onclick={() => appendNamingToken(token)}
                  >
                    +{token}
                  </button>
                {/each}
              </div>
              <p class="text-caption2 text-text-secondary">{t("imgconv.outputHint")}</p>
            </div>
          </div>
        </section>
      </div>

    </aside>
  </div>
  <footer class="mynx-card flex shrink-0 flex-wrap items-center justify-between gap-2 px-3 py-2">
    {#if imageState.collectingFiles}
      <p class="text-footnote text-text-secondary" role="status">
        {t("imgconv.collectingFiles")}
      </p>
    {/if}
    {#if running}
      <div class="min-w-0 flex-1 basis-40">
        <div class="flex flex-wrap items-center justify-between gap-x-2 text-footnote text-text-secondary">
          <span>{t("imgconv.converting")}</span>
          {#if imageState.progressTotal > 0}
            <span class="mynx-num">{t("imgconv.processed", {
              done: imageState.results.length,
              total: imageState.progressTotal,
            })}</span>
          {/if}
        </div>
        <progress
          class="mynx-progress"
          value={imageState.progressTotal > 0 ? imageState.results.length : undefined}
          max={imageState.progressTotal || 1}
          aria-label={t("imgconv.progress")}
        ></progress>
      </div>
    {:else if imageState.conversionError}
      <p class="min-w-0 flex-1 basis-40 break-words text-footnote text-danger" role="alert">
        {t("imgconv.conversionError", { detail: imageState.conversionError })}
      </p>
    {:else if summary}
      <div class="min-w-0 flex-1 basis-40 text-footnote text-text-secondary" role="status">
        <p>
          {#if summary.status === "cancelled"}
            {t("imgconv.cancelled")} · {t("imgconv.summary", { ok: summary.ok, failed: summary.failed })}
          {:else if summary.ok === 0 && summary.failed === 0}
            {t("imgconv.noFiles")}
          {:else}
            {t("imgconv.summary", { ok: summary.ok, failed: summary.failed })}
          {/if}
        </p>
        {#if imageState.watermarkSkipped}
          <p>{t("imgconv.watermarkSkipped")}</p>
        {/if}
      </div>
    {/if}
    <div class="image-export-actions ms-auto flex min-w-0 items-center gap-2">
      <button
        type="button"
        class="mynx-btn mynx-btn-primary w-full min-w-0 flex-1"
        onclick={() => void runConversion()}
        disabled={running || imageState.collectingFiles || files.length === 0}
      >
        <IconCheck
          size={14}
          stroke={2}
          class={files.length === 0 ? "hidden" : ""}
          aria-hidden="true"
        />
        <span class="mynx-truncate">
          {#if running}
            {t("imgconv.converting")}
          {:else if imageState.collectingFiles}
            {t("imgconv.collectingFiles")}
          {:else if files.length > 0 && settings.outputFormat === "pdf" && settings.pdfMerge}
            {t("imgconv.mergeShort", { count: files.length })}
          {:else if files.length > 0}
            {t("imgconv.exportShort", {
              count: files.length,
              format: shortFormatLabel,
            })}
          {:else}
            {t("imgconv.chooseFirst")}
          {/if}
        </span>
      </button>
      {#if running}
        <button
          type="button"
          class="mynx-btn mynx-btn-danger shrink-0"
          onclick={cancelConversion}
          disabled={imageState.cancelling}
        >
          <IconPlayerStop size={14} stroke={1.75} aria-hidden="true" />
          {imageState.cancelling ? t("imgconv.cancelling") : t("common.cancel")}
        </button>
      {/if}
    </div>
  </footer>
</section>

<Modal bind:open={clearFilesOpen} title={t("imgconv.clear")} description={t("imgconv.clearConfirm")} width={420}>
  <div class="flex flex-wrap justify-end gap-2">
    <button type="button" class="mynx-btn" onclick={() => (clearFilesOpen = false)}>
      {t("common.cancel")}
    </button>
    <button type="button" class="mynx-btn mynx-btn-danger" onclick={() => {
      clearFilesOpen = false;
      if (!imageState.running) void clearFilesAndFocus();
    }}>
      {t("imgconv.clear")}
    </button>
  </div>
</Modal>

<Modal bind:open={presetModalOpen} title={t("imgconv.savePreset")} width={380}>
  <form
    class="flex flex-col gap-3"
    onsubmit={(e) => {
      e.preventDefault();
      confirmSavePreset();
    }}
  >
    <label class="flex flex-col gap-1">
      <span class="text-callout font-medium">{t("imgconv.presetName")}</span>
      <input
        type="text"
        class="mynx-input"
        bind:value={newPresetName}
        placeholder={t("imgconv.presetNamePlaceholder")}
      />
    </label>
    <div class="flex justify-end gap-2">
      <button type="button" class="mynx-btn" onclick={() => (presetModalOpen = false)}>
        {t("common.cancel")}
      </button>
      <button
        type="submit"
        class="mynx-btn mynx-btn-primary"
        disabled={!newPresetName.trim()}
      >
        <IconDeviceFloppy size={14} stroke={1.75} aria-hidden="true" />
        {t("common.save")}
      </button>
    </div>
  </form>
</Modal>

<style>
  .mynx-img-studio {
    container: image-workspace / inline-size;
  }

  .mynx-img-grid {
    display: grid;
    align-content: start;
    overflow-y: auto;
    grid-template-columns: minmax(0, 1fr);
    gap: 12px;
  }

  .mynx-img-stage {
    min-block-size: 20rem;
    max-block-size: 36rem;
  }

  .image-export-actions {
    inline-size: 100%;
  }

  @container image-workspace (inline-size >= 40rem) {
    .image-export-actions {
      inline-size: auto;
      min-inline-size: 15rem;
    }
  }

  .mynx-img-inspector {
    container: image-inspector / inline-size;
  }

  .mynx-img-setting-group {
    display: grid;
    gap: 0.625rem;
    padding-block: 0.75rem;
    border-block-end: 1px solid var(--color-separator);
  }

  .mynx-img-setting-group:last-child {
    border-block-end: 0;
  }

  .mynx-img-setting-group > h2 {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    font-size: var(--text-callout);
    font-weight: 600;
  }

  .mynx-hero-emblem {
    width: 56px;
    height: 56px;
  }

  .mynx-hero-dropzone {
    border-width: 1.5px;
    background: color-mix(in srgb, var(--color-fill) 35%, transparent);
  }

  .mynx-film-tile {
    width: 68px;
  }

  .mynx-film-thumb {
    width: 52px;
    height: 52px;
  }

  .mynx-film-remove {
    width: 16px;
    height: 16px;
  }

  .mynx-film-add {
    width: 52px;
    height: 52px;
  }

  .mynx-queue-row {
    height: 56px;
  }

  .mynx-queue-thumb {
    width: 40px;
    height: 40px;
  }

  @container image-workspace (inline-size >= 40rem) {
    .mynx-img-grid {
      align-content: stretch;
      overflow-y: visible;
      grid-template-columns: minmax(0, 4fr) minmax(0, 5fr);
      grid-template-rows: minmax(0, 1fr);
    }

    .mynx-img-stage {
      min-block-size: 0;
      max-block-size: none;
    }

    .mynx-img-settings {
      overflow-y: auto;
      padding-inline: 1rem;
    }
  }

  @container image-inspector (inline-size >= 30rem) {
    .mynx-img-formats {
      grid-template-columns: repeat(6, minmax(0, 1fr));
    }
  }
</style>
