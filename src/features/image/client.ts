import { Channel } from "@tauri-apps/api/core";
import { call } from "../../app/tauri.js";
import type { ConvertEvent } from "../../lib/contracts/generated/image/ConvertEvent.js";
import type { ConvertOptions } from "../../lib/contracts/generated/image/ConvertOptions.js";
import type { ImagePreview } from "../../lib/contracts/generated/image/ImagePreview.js";
import type { Thumbnail } from "../../lib/contracts/generated/image/Thumbnail.js";

/**
 * Universal batch image conversion & processing commands.
 * Rust side: `commands/image.rs` → `mynx-image` crate.
 */

/** Expands files/folders into the backend's flat list of supported images. */
export function collectImageFiles(paths: string[]): Promise<string[]> {
  return call("image_collect_files", { paths });
}

/**
 * Starts a background conversion job and resolves to the job id once the
 * pipeline is registered. `onEvent` is attached synchronously before invoke.
 */
export async function startImageConvert(
  options: ConvertOptions,
  onEvent: (event: ConvertEvent) => void,
): Promise<number> {
  const channel = new Channel<ConvertEvent>();
  channel.onmessage = onEvent;
  return call<number>("image_convert_start", { options, onProgress: channel });
}

/** Requests cancellation of a running conversion (job id). */
export function cancelImageConvert(taskId: number): Promise<boolean> {
  return call("image_convert_cancel", { taskId });
}

/** Renders a small base64 PNG thumbnail for the file list. */
export function fetchImageThumbnail(path: string, maxSize = 96): Promise<Thumbnail> {
  return call("image_thumbnail", { path, maxSize });
}

/** Runs an in-memory Before/After single-image preview without writing to disk. */
export function fetchImagePreview(
  path: string,
  options: ConvertOptions,
  maxPreviewSize = 960,
): Promise<ImagePreview> {
  return call("image_preview", { path, options, maxPreviewSize });
}

/** Stages pasted clipboard image bytes into `$TEMP/mynx_clipboard` and returns its path. */
export function stageClipboardImage(bytes: Uint8Array, name?: string): Promise<string> {
  return call("image_stage_clipboard", {
    name: name ?? null,
    bytes: Array.from(bytes),
  });
}
