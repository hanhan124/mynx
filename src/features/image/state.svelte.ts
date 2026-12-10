import { SvelteSet } from "svelte/reactivity";
import type { JsonValue } from "../../lib/contracts/generated/serde_json/JsonValue.js";
import type { ConvertEvent } from "../../lib/contracts/generated/image/ConvertEvent.js";
import type { ConvertOptions } from "../../lib/contracts/generated/image/ConvertOptions.js";
import type { ImagePreview } from "../../lib/contracts/generated/image/ImagePreview.js";
import type { ImageTransformOptions } from "../../lib/contracts/generated/image/ImageTransformOptions.js";
import { settingsLoad, settingsSave } from "../../app/tauri.js";
import { pushToast } from "../../app/state.svelte";
import { t } from "../../app/i18n.svelte";
import {
  cancelImageConvert,
  collectImageFiles,
  fetchImagePreview,
  fetchImageThumbnail,
  stageClipboardImage,
  startImageConvert,
} from "./client.js";

/* ---------------------------------------------------------------------------
 * Settings shape (backward-compatible extension of legacy ConverterSettings).
 * ------------------------------------------------------------------------- */

export type OutputFormat =
  | "png"
  | "jpeg"
  | "webp"
  | "avif"
  | "tiff"
  | "ico"
  | "bmp"
  | "gif"
  | "qoi"
  | "pdf"
  | "original";

export type CompressionMode = "lossless" | "lossy";
export type OutputMode = "subfolder" | "alongside" | "custom";
export type TiffCompression = "lzw" | "deflate" | "none";
export type ResizeMode =
  | "none"
  | "longest"
  | "width"
  | "height"
  | "fit"
  | "fill"
  | "exact"
  | "percent";
export type ResizeFilter = "lanczos3" | "catmull-rom" | "bilinear" | "nearest";
export type RotateAngle = 0 | 90 | 180 | 270;

export type WatermarkPosition =
  | "top-left"
  | "top-center"
  | "top-right"
  | "center-left"
  | "center"
  | "center-right"
  | "bottom-left"
  | "bottom-center"
  | "bottom-right"
  | "tile";

export interface WatermarkSettings {
  kind: "text" | "image";
  content: string;
  font: string;
  fontSize: number;
  bold: boolean;
  /** `"white"`, `"black"`, or `"#RRGGBB"` hex string. */
  color: string;
  /** 0..1 */
  opacity: number;
  position: WatermarkPosition;
  background: "none" | "opaque" | "semi" | "light";
  imagePath: string;
  /** Logo width as a fraction of the image's smaller side. */
  scale: number;
  /** Rotation angle in degrees (-180..180). */
  angle: number;
  /** Extra tile gap in pixels. */
  tileGap: number;
}

export interface TransformSettings {
  resizeMode: ResizeMode;
  resizeWidth: number;
  resizeHeight: number;
  resizePercent: number;
  noUpscale: boolean;
  resizeFilter: ResizeFilter;
  rotate: RotateAngle;
  flipHorizontal: boolean;
  flipVertical: boolean;
  autoTrim: boolean;
  trimTolerance: number;
  trimPadding: number;
  grayscale: boolean;
  invert: boolean;
  flattenAlpha: boolean;
}

export interface CustomImagePreset {
  id: string;
  name: string;
  settings: Partial<ConverterSettings>;
}

export interface ConverterSettings {
  outputFormat: OutputFormat;
  mode: CompressionMode;
  /** 1 fast / 2 balanced / 3 max (maps onto oxipng presets). */
  optimizeLevel: number;
  colors: number;
  dither: boolean;
  quality: number;
  avifSpeed: number;
  tiffCompression: TiffCompression;
  pdfMerge: boolean;
  icoSizes: number[];
  backgroundColor: string;
  svgScale: number;
  svgWidth: number | null;
  dpi: number | null;
  stripMetadata: boolean;
  outputMode: OutputMode;
  customDir: string;
  preserveTree: boolean;
  namingTemplate: string;
  transform: TransformSettings;
  watermarkOn: boolean;
  watermark: WatermarkSettings;
  customPresets: CustomImagePreset[];
}

export const DEFAULT_TRANSFORM: TransformSettings = {
  resizeMode: "none",
  resizeWidth: 1920,
  resizeHeight: 1080,
  resizePercent: 50,
  noUpscale: true,
  resizeFilter: "lanczos3",
  rotate: 0,
  flipHorizontal: false,
  flipVertical: false,
  autoTrim: false,
  trimTolerance: 8,
  trimPadding: 0,
  grayscale: false,
  invert: false,
  flattenAlpha: false,
};

export const DEFAULT_WATERMARK: WatermarkSettings = {
  kind: "text",
  content: "",
  font: "微软雅黑",
  fontSize: 72,
  bold: true,
  color: "white",
  opacity: 0.85,
  position: "bottom-right",
  background: "none",
  imagePath: "",
  scale: 0.25,
  angle: 0,
  tileGap: 0,
};

export const DEFAULT_SETTINGS: ConverterSettings = {
  outputFormat: "png",
  mode: "lossless",
  optimizeLevel: 2,
  colors: 256,
  dither: true,
  quality: 85,
  avifSpeed: 6,
  tiffCompression: "lzw",
  pdfMerge: false,
  icoSizes: [16, 32, 48, 256],
  backgroundColor: "#FFFFFF",
  svgScale: 0,
  svgWidth: null,
  dpi: null,
  stripMetadata: true,
  outputMode: "subfolder",
  customDir: "",
  preserveTree: false,
  namingTemplate: "",
  transform: { ...DEFAULT_TRANSFORM },
  watermarkOn: false,
  watermark: { ...DEFAULT_WATERMARK },
  customPresets: [],
};

export interface BuiltInPreset {
  id: string;
  labelKey: string;
  descKey: string;
  patch: Partial<ConverterSettings>;
}

export const BUILT_IN_PRESETS: BuiltInPreset[] = [
  {
    id: "web-webp",
    labelKey: "imgconv.presetWebp",
    descKey: "imgconv.presetWebpDesc",
    patch: { outputFormat: "webp", mode: "lossy", quality: 82, dpi: null, stripMetadata: true },
  },
  {
    id: "pub-tiff-300",
    labelKey: "imgconv.presetTiff300",
    descKey: "imgconv.presetTiff300Desc",
    patch: { outputFormat: "tiff", mode: "lossless", tiffCompression: "lzw", dpi: 300 },
  },
  {
    id: "png-lossless",
    labelKey: "imgconv.presetPngLossless",
    descKey: "imgconv.presetPngLosslessDesc",
    patch: { outputFormat: "png", mode: "lossless", optimizeLevel: 2 },
  },
  {
    id: "png-compact",
    labelKey: "imgconv.presetPngCompact",
    descKey: "imgconv.presetPngCompactDesc",
    patch: { outputFormat: "png", mode: "lossy", colors: 256, dither: true },
  },
  {
    id: "share-jpg",
    labelKey: "imgconv.presetShareJpg",
    descKey: "imgconv.presetShareJpgDesc",
    patch: { outputFormat: "jpeg", mode: "lossy", quality: 82, backgroundColor: "#FFFFFF" },
  },
  {
    id: "keep-compress",
    labelKey: "imgconv.presetOriginal",
    descKey: "imgconv.presetOriginalDesc",
    patch: { outputFormat: "original", mode: "lossy", quality: 82, optimizeLevel: 2 },
  },
  {
    id: "merge-pdf",
    labelKey: "imgconv.presetMergePdf",
    descKey: "imgconv.presetMergePdfDesc",
    patch: { outputFormat: "pdf", mode: "lossy", pdfMerge: true, dpi: 150, quality: 88 },
  },
];

export function cloneDefaultSettings(): ConverterSettings {
  return {
    ...DEFAULT_SETTINGS,
    icoSizes: [...DEFAULT_SETTINGS.icoSizes],
    transform: { ...DEFAULT_TRANSFORM },
    watermark: { ...DEFAULT_WATERMARK },
    customPresets: [],
  };
}

/** Deep-merges the persisted blob over the defaults (legacy parity). */
export function mergeSettings(saved: unknown): ConverterSettings {
  const base = cloneDefaultSettings();
  if (saved === null || typeof saved !== "object" || Array.isArray(saved)) {
    return base;
  }
  const savedRecord = saved as Record<string, unknown>;
  const watermark = savedRecord.watermark;
  const transform = savedRecord.transform;
  const icoSizes = Array.isArray(savedRecord.icoSizes)
    ? savedRecord.icoSizes.filter((n): n is number => typeof n === "number" && Number.isFinite(n))
    : base.icoSizes;
  const customPresets = Array.isArray(savedRecord.customPresets)
    ? (savedRecord.customPresets as CustomImagePreset[])
    : [];
  return {
    ...base,
    ...savedRecord,
    icoSizes: icoSizes.length > 0 ? icoSizes : base.icoSizes,
    customPresets,
    transform: {
      ...DEFAULT_TRANSFORM,
      ...(typeof transform === "object" && transform !== null && !Array.isArray(transform)
        ? (transform as Partial<TransformSettings>)
        : {}),
    },
    watermark: {
      ...DEFAULT_WATERMARK,
      ...(typeof watermark === "object" && watermark !== null && !Array.isArray(watermark)
        ? (watermark as Partial<WatermarkSettings>)
        : {}),
    },
  } as ConverterSettings;
}

/* ---------------------------------------------------------------------------
 * Command payload assembly.
 * ------------------------------------------------------------------------- */

function hasActiveTransform(t: TransformSettings): boolean {
  return (
    t.resizeMode !== "none" ||
    t.rotate !== 0 ||
    t.flipHorizontal ||
    t.flipVertical ||
    t.autoTrim ||
    t.grayscale ||
    t.invert ||
    t.flattenAlpha
  );
}

function buildTransformPayload(t: TransformSettings): ImageTransformOptions | null {
  if (!hasActiveTransform(t)) return null;
  return {
    resizeMode: t.resizeMode,
    resizeWidth: t.resizeWidth > 0 ? t.resizeWidth : null,
    resizeHeight: t.resizeHeight > 0 ? t.resizeHeight : null,
    resizePercent: t.resizePercent > 0 ? t.resizePercent : null,
    noUpscale: t.noUpscale,
    resizeFilter: t.resizeFilter,
    rotate: t.rotate,
    flipHorizontal: t.flipHorizontal,
    flipVertical: t.flipVertical,
    autoTrim: t.autoTrim,
    trimTolerance: t.trimTolerance,
    trimPadding: t.trimPadding,
    grayscale: t.grayscale,
    invert: t.invert,
    flattenAlpha: t.flattenAlpha,
  };
}

/** Maps page settings onto the Rust `ConvertOptions` contract. */
export function buildConvertOptions(settings: ConverterSettings, files: string[]): ConvertOptions {
  const wm = settings.watermark;
  return {
    files,
    outputFormat: settings.outputFormat || "png",
    mode: settings.mode,
    optimizeLevel: settings.optimizeLevel,
    colors: settings.colors,
    dither: settings.dither,
    quality: settings.quality,
    avifSpeed: settings.avifSpeed,
    tiffCompression: settings.tiffCompression,
    pdfMerge: settings.pdfMerge,
    icoSizes: [...settings.icoSizes],
    backgroundColor: settings.backgroundColor || null,
    svgWidth: settings.svgWidth && settings.svgWidth > 0 ? settings.svgWidth : null,
    svgScale: settings.svgScale,
    dpi: settings.dpi && settings.dpi > 0 ? settings.dpi : null,
    stripMetadata: settings.stripMetadata,
    outputMode: settings.outputMode,
    customDir: settings.customDir || null,
    preserveTree: settings.preserveTree,
    namingTemplate: settings.namingTemplate.trim() || null,
    transform: buildTransformPayload(settings.transform),
    watermark: settings.watermarkOn
      ? {
          kind: wm.kind,
          content: wm.content || null,
          font: wm.font || null,
          fontSize: wm.fontSize,
          bold: wm.bold,
          color: wm.color,
          opacity: wm.opacity,
          position: wm.position,
          background: wm.background,
          imagePath: wm.imagePath || null,
          scale: wm.scale,
          angle: wm.angle,
          tileGap: wm.tileGap > 0 ? wm.tileGap : null,
        }
      : null,
  };
}

/* ---------------------------------------------------------------------------
 * File intake helpers.
 * ------------------------------------------------------------------------- */

export interface ImageFileItem {
  path: string;
  name: string;
  size: number | null;
  thumb: string | null;
  dims: string | null;
}

/** Extensions accepted by the Rust backend (`SUPPORTED_EXTENSIONS` sync). */
export const IMAGE_EXTENSIONS = [
  "png",
  "jpg",
  "jpeg",
  "jfif",
  "tif",
  "tiff",
  "webp",
  "bmp",
  "gif",
  "ico",
  "tga",
  "pnm",
  "pbm",
  "pgm",
  "ppm",
  "pam",
  "qoi",
  "dds",
  "svg",
  "avif",
  "heic",
  "heif",
] as const;

let intakeGeneration = 0;
let activeIntakes = 0;

const IMAGE_EXTENSION_SET = new Set<string>(IMAGE_EXTENSIONS);

export function baseName(path: string): string {
  const parts = path.replace(/\\/g, "/").split("/");
  return parts[parts.length - 1] || path;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  const index = Math.min(units.length - 1, Math.floor(Math.log(bytes) / Math.log(1024)));
  const value = bytes / 1024 ** index;
  return `${value >= 100 || index === 0 ? Math.round(value) : value.toFixed(1)} ${units[index]}`;
}

export function isImagePath(path: string): boolean {
  const name = baseName(path);
  const dot = name.lastIndexOf(".");
  if (dot <= 0) return false;
  return IMAGE_EXTENSION_SET.has(name.slice(dot + 1).toLowerCase());
}

export function filterImageDropPaths(paths: string[]): string[] {
  return paths.filter((path) => {
    return baseName(path).lastIndexOf(".") < 0 || isImagePath(path);
  });
}

/* ---------------------------------------------------------------------------
 * Results (event contracts).
 * ------------------------------------------------------------------------- */

export type ItemResult = Extract<ConvertEvent, { kind: "item" }>;
export type FinishedSummary = Extract<ConvertEvent, { kind: "finished" }>;

/* ---------------------------------------------------------------------------
 * Reactive page state.
 * ------------------------------------------------------------------------- */

export interface ImageState {
  files: ImageFileItem[];
  selectedPath: string | null;
  previewOpen: boolean;
  preview: ImagePreview | null;
  previewLoading: boolean;
  previewError: string | null;
  settings: ConverterSettings;
  results: ItemResult[];
  summary: FinishedSummary | null;
  collectingFiles: boolean;
  running: boolean;
  cancelling: boolean;
  cancelRequested: boolean;
  progress: number | null;
  progressText: string;
  jobId: number | null;
}

export const imageState = $state<ImageState>({
  files: [],
  selectedPath: null,
  previewOpen: true,
  preview: null,
  previewLoading: false,
  previewError: null,
  settings: cloneDefaultSettings(),
  results: [],
  summary: null,
  collectingFiles: false,
  running: false,
  cancelling: false,
  cancelRequested: false,
  progress: null,
  progressText: "",
  jobId: null,
});

function detailOf(err: unknown): string {
  if (err instanceof Error) return err.message;
  return String(err);
}

/* ---------------------------------------------------------------------------
 * Settings persistence (`imageConverterOptions` blob).
 * ------------------------------------------------------------------------- */

const SAVE_DEBOUNCE_MS = 600;
let saveTimer: ReturnType<typeof setTimeout> | null = null;
let settingsLoadStarted = false;

function toBlob(settings: ConverterSettings): JsonValue {
  return JSON.parse(JSON.stringify(settings)) as JsonValue;
}

export function loadImageSettings(): void {
  if (settingsLoadStarted) return;
  settingsLoadStarted = true;
  void (async () => {
    try {
      const doc = await settingsLoad();
      imageState.settings = mergeSettings(doc.imageConverterOptions);
    } catch {
      // Settings unavailable: keep the defaults.
    }
  })();
}

function scheduleSettingsSave(): void {
  if (saveTimer !== null) clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    saveTimer = null;
    void saveImageSettingsNow();
  }, SAVE_DEBOUNCE_MS);
}

export async function saveImageSettingsNow(): Promise<void> {
  if (saveTimer !== null) {
    clearTimeout(saveTimer);
    saveTimer = null;
  }
  try {
    const doc = await settingsLoad();
    doc.imageConverterOptions = toBlob(imageState.settings);
    await settingsSave(doc);
  } catch {
    // Best-effort persistence.
  }
}

export function updateSettings(patch: Partial<ConverterSettings>): void {
  imageState.settings = { ...imageState.settings, ...patch };
  scheduleSettingsSave();
  schedulePreview();
}

export function updateTransform(patch: Partial<TransformSettings>): void {
  updateSettings({
    transform: { ...imageState.settings.transform, ...patch },
  });
}

export function resetTransform(): void {
  updateSettings({
    transform: { ...DEFAULT_TRANSFORM },
  });
}

export function updateWatermark(patch: Partial<WatermarkSettings>): void {
  updateSettings({
    watermark: { ...imageState.settings.watermark, ...patch },
  });
}

export function applyPreset(patch: Partial<ConverterSettings>): void {
  const nextTransform = patch.transform
    ? { ...imageState.settings.transform, ...patch.transform }
    : imageState.settings.transform;
  const nextWatermark = patch.watermark
    ? { ...imageState.settings.watermark, ...patch.watermark }
    : imageState.settings.watermark;
  updateSettings({
    ...patch,
    transform: nextTransform,
    watermark: nextWatermark,
  });
}

export function saveCustomPreset(name: string): boolean {
  const trimmed = name.trim();
  if (!trimmed) return false;
  const snapshot: Partial<ConverterSettings> = {
    outputFormat: imageState.settings.outputFormat,
    mode: imageState.settings.mode,
    optimizeLevel: imageState.settings.optimizeLevel,
    colors: imageState.settings.colors,
    dither: imageState.settings.dither,
    quality: imageState.settings.quality,
    avifSpeed: imageState.settings.avifSpeed,
    tiffCompression: imageState.settings.tiffCompression,
    pdfMerge: imageState.settings.pdfMerge,
    icoSizes: [...imageState.settings.icoSizes],
    backgroundColor: imageState.settings.backgroundColor,
    svgScale: imageState.settings.svgScale,
    svgWidth: imageState.settings.svgWidth,
    dpi: imageState.settings.dpi,
    stripMetadata: imageState.settings.stripMetadata,
    preserveTree: imageState.settings.preserveTree,
    namingTemplate: imageState.settings.namingTemplate,
    transform: { ...imageState.settings.transform },
    watermarkOn: imageState.settings.watermarkOn,
    watermark: { ...imageState.settings.watermark },
  };
  const next: CustomImagePreset = {
    id: `custom_${Date.now()}`,
    name: trimmed,
    settings: snapshot,
  };
  updateSettings({
    customPresets: [...imageState.settings.customPresets, next],
  });
  return true;
}

export function deleteCustomPreset(id: string): void {
  updateSettings({
    customPresets: imageState.settings.customPresets.filter((p) => p.id !== id),
  });
}

/* ---------------------------------------------------------------------------
 * Live Before / After preview (debounced, in-memory).
 * ------------------------------------------------------------------------- */

const PREVIEW_DEBOUNCE_MS = 260;
let previewTimer: ReturnType<typeof setTimeout> | null = null;
let previewGeneration = 0;

export function selectPreviewFile(path: string | null): void {
  if (imageState.selectedPath === path) return;
  imageState.selectedPath = path;
  schedulePreview(true);
}

export function setPreviewOpen(open: boolean): void {
  imageState.previewOpen = open;
  if (open) schedulePreview(true);
}

export function schedulePreview(immediate = false): void {
  if (previewTimer !== null) {
    clearTimeout(previewTimer);
    previewTimer = null;
  }
  const targetPath = imageState.selectedPath;
  if (!imageState.previewOpen || !targetPath) {
    if (!targetPath) {
      imageState.preview = null;
      imageState.previewError = null;
      imageState.previewLoading = false;
    }
    return;
  }
  const gen = ++previewGeneration;
  const run = async () => {
    imageState.previewLoading = true;
    imageState.previewError = null;
    const opts = buildConvertOptions(imageState.settings, [targetPath]);
    try {
      const result = await fetchImagePreview(targetPath, opts, 960);
      if (gen !== previewGeneration) return;
      imageState.preview = result;
      imageState.previewError = null;
    } catch (err) {
      if (gen !== previewGeneration) return;
      imageState.preview = null;
      imageState.previewError = detailOf(err);
    } finally {
      if (gen === previewGeneration) {
        imageState.previewLoading = false;
      }
    }
  };
  if (immediate) {
    void run();
  } else {
    previewTimer = setTimeout(() => {
      previewTimer = null;
      void run();
    }, PREVIEW_DEBOUNCE_MS);
  }
}

/* ---------------------------------------------------------------------------
 * File intake & clipboard paste.
 * ------------------------------------------------------------------------- */

export function appendFiles(paths: string[]): void {
  if (imageState.running) return;
  const seen = new SvelteSet(imageState.files.map((item) => item.path));
  const additions: ImageFileItem[] = [];
  for (const path of paths) {
    if (seen.has(path)) continue;
    seen.add(path);
    additions.push({
      path,
      name: baseName(path),
      size: null,
      thumb: null,
      dims: null,
    });
  }
  if (additions.length > 0) {
    imageState.files.push(...additions);
    if (!imageState.selectedPath) {
      imageState.selectedPath = additions[0].path;
      schedulePreview(true);
    }
  }
}

export async function addPaths(paths: string[]): Promise<void> {
  if (!paths.length) return;
  if (imageState.running) {
    pushToast("info", t("imgconv.filesLockedDuringRun"));
    return;
  }
  const generation = intakeGeneration;
  activeIntakes += 1;
  imageState.collectingFiles = true;
  try {
    let expanded: string[];
    try {
      expanded = await collectImageFiles(paths);
    } catch (error) {
      if (generation === intakeGeneration) {
        pushToast("error", `${t("imgconv.collectFailed")}: ${detailOf(error)}`);
      }
      return;
    }
    if (generation !== intakeGeneration) return;
    if (imageState.running) {
      pushToast("info", t("imgconv.filesLockedDuringRun"));
      return;
    }
    if (!expanded.length) {
      pushToast("info", t("imgconv.noFiles"));
      return;
    }
    appendFiles(expanded);
  } finally {
    activeIntakes = Math.max(0, activeIntakes - 1);
    imageState.collectingFiles = activeIntakes > 0;
  }
}

export async function addPastedImageBlobs(blobs: Array<{ bytes: Uint8Array; name?: string }>): Promise<void> {
  if (!blobs.length) return;
  if (imageState.running) {
    pushToast("info", t("imgconv.filesLockedDuringRun"));
    return;
  }
  const staged: string[] = [];
  for (const blob of blobs) {
    try {
      const path = await stageClipboardImage(blob.bytes, blob.name);
      staged.push(path);
    } catch (err) {
      pushToast("error", `${t("imgconv.pasteFailed")}: ${detailOf(err)}`);
    }
  }
  if (staged.length > 0) {
    appendFiles(staged);
    imageState.selectedPath = staged[staged.length - 1];
    schedulePreview(true);
    pushToast("success", t("imgconv.pasteAdded", { count: staged.length }));
  }
}

export function removeItem(path: string): void {
  const index = imageState.files.findIndex((item) => item.path === path);
  if (index >= 0) imageState.files.splice(index, 1);
  pendingThumbs.delete(path);
  if (imageState.selectedPath === path) {
    const fallback = imageState.files[Math.min(index, imageState.files.length - 1)]?.path ?? null;
    imageState.selectedPath = fallback;
    schedulePreview(true);
  }
}

export function clearAll(): void {
  if (imageState.running) return;
  intakeGeneration += 1;
  previewGeneration += 1;
  imageState.files.splice(0, imageState.files.length);
  imageState.selectedPath = null;
  imageState.preview = null;
  imageState.previewError = null;
  imageState.previewLoading = false;
  pendingThumbs.clear();
}

/* ---------------------------------------------------------------------------
 * Thumbnails: sequential batches of 4, capped at 300 files.
 * ------------------------------------------------------------------------- */

const THUMBNAIL_LIMIT = 300;
const THUMBNAIL_BATCH = 4;
const THUMBNAIL_MAX_SIZE = 96;
const pendingThumbs = new SvelteSet<string>();
let thumbPumpActive = false;

export function scheduleThumbnails(): void {
  if (thumbPumpActive) return;
  thumbPumpActive = true;
  void pumpThumbnails();
}

async function pumpThumbnails(): Promise<void> {
  try {
    for (;;) {
      const missing = imageState.files
        .slice(0, THUMBNAIL_LIMIT)
        .filter((item) => item.thumb === null && !pendingThumbs.has(item.path));
      if (missing.length === 0) break;
      const batch = missing.slice(0, THUMBNAIL_BATCH);
      await Promise.all(
        batch.map(async (item) => {
          pendingThumbs.add(item.path);
          try {
            const thumb = await fetchImageThumbnail(item.path, THUMBNAIL_MAX_SIZE);
            applyThumbnail(
              item.path,
              thumb.dataUrl,
              thumb.fileSize,
              `${thumb.width}×${thumb.height}`,
            );
          } catch {
            // Keep placeholder icon on thumbnail failure.
          }
        }),
      );
    }
  } finally {
    thumbPumpActive = false;
  }
}

function applyThumbnail(
  path: string,
  dataUrl: string | null,
  fileSize: number | null,
  dims: string | null,
): void {
  const index = imageState.files.findIndex((item) => item.path === path);
  if (index < 0) return;
  const entry = imageState.files[index];
  imageState.files[index] = {
    ...entry,
    thumb: dataUrl,
    size: entry.size ?? fileSize,
    dims: dims ?? entry.dims,
  };
}

/* ---------------------------------------------------------------------------
 * Conversion run + event stream.
 * ------------------------------------------------------------------------- */

const totals = { total: 0, done: 0 };

export function handleConvertEvent(event: ConvertEvent): void {
  if (event.kind === "started") {
    imageState.results = [];
    totals.total = event.total;
    totals.done = 0;
    return;
  }
  if (event.kind === "item") {
    totals.done += 1;
    const at = imageState.results.findIndex((item) => item.index > event.index);
    if (at < 0) imageState.results.push(event);
    else imageState.results.splice(at, 0, event);
    const { total, done } = totals;
    imageState.progress = total > 0 ? Math.round((done / total) * 100) : 0;
    imageState.progressText = `${t("imgconv.converting")} (${done}/${total})…`;
    return;
  }
  imageState.summary = event;
  imageState.running = false;
  imageState.cancelling = false;
  imageState.cancelRequested = false;
  imageState.progress = null;
  imageState.jobId = null;
  if (event.status === "cancelled") {
    pushToast("info", t("imgconv.cancelled"));
  } else if (event.ok === 0 && event.failed === 0) {
    pushToast("info", t("imgconv.noFiles"));
  } else if (event.failed > 0) {
    pushToast("info", t("imgconv.summary", { ok: event.ok, failed: event.failed }));
  } else {
    pushToast("success", t("imgconv.complete", { count: event.ok }));
  }
  if (!event.watermarkApplied && imageState.settings.watermarkOn) {
    pushToast("info", t("imgconv.watermarkSkipped"));
  }
}

export async function runConversion(explicitFiles?: string[]): Promise<void> {
  const files = explicitFiles ?? imageState.files.map((item) => item.path);
  if (imageState.running || imageState.collectingFiles || files.length === 0) return;
  void saveImageSettingsNow();
  imageState.results = [];
  imageState.summary = null;
  imageState.running = true;
  imageState.cancelling = false;
  imageState.cancelRequested = false;
  imageState.progress = 0;
  imageState.progressText = `${t("imgconv.converting")} (0/${files.length})…`;
  const options = buildConvertOptions(imageState.settings, files);
  try {
    const jobId = await startImageConvert(options, handleConvertEvent);
    if (!imageState.running) return;
    imageState.jobId = jobId;
    if (imageState.cancelRequested) sendCancelRequest(jobId);
  } catch (error) {
    if (!imageState.running) return;
    imageState.running = false;
    imageState.jobId = null;
    imageState.cancelling = false;
    imageState.cancelRequested = false;
    imageState.progress = null;
    pushToast("error", `${t("imgconv.failed")}: ${detailOf(error)}`);
  }
}

export async function retryFailedConversion(): Promise<void> {
  const failedSources = imageState.results
    .filter((item) => item.status === "failed")
    .map((item) => item.source);
  if (failedSources.length === 0) return;
  await runConversion(failedSources);
}

function sendCancelRequest(jobId: number): void {
  void cancelImageConvert(jobId)
    .then((accepted) => {
      if (!accepted && imageState.running && imageState.jobId === jobId) {
        imageState.cancelling = false;
        imageState.cancelRequested = false;
        pushToast("info", t("imgconv.cancelFailed"));
      }
    })
    .catch((error) => {
      if (!imageState.running || imageState.jobId !== jobId) return;
      imageState.cancelling = false;
      imageState.cancelRequested = false;
      pushToast("error", `${t("imgconv.cancelFailed")}: ${detailOf(error)}`);
    });
}

export function cancelConversion(): void {
  if (!imageState.running || imageState.cancelling) return;
  imageState.cancelling = true;
  imageState.cancelRequested = true;
  const jobId = imageState.jobId;
  if (jobId !== null) sendCancelRequest(jobId);
}
