//! Universal batch image conversion & processing contracts.
//!
//! All new fields carry `#[serde(default)]` so historical `ConvertOptions` /
//! `imageConverterOptions` payloads and `ConvertEvent` streams remain 100%
//! backward-compatible (omitting `outputFormat` defaults to `"png"`).

use crate::WIRE_VERSION;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "image/")]
#[serde(rename_all = "camelCase")]
pub struct WatermarkOptions {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(default)]
    pub font_size: u32,
    #[serde(default)]
    pub bold: bool,
    /// `"white"`, `"black"`, or `"#RRGGBB"` hex color.
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub opacity: f64,
    #[serde(default)]
    pub position: String,
    #[serde(default)]
    pub background: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_path: Option<String>,
    #[serde(default)]
    pub scale: f64,
    /// Rotation angle in degrees (clockwise; e.g. `-30.0` for diagonal watermarks).
    #[serde(default)]
    pub angle: f64,
    /// Extra pixel spacing added between repeated stamps in `"tile"` mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tile_gap: Option<u32>,
}

/// Geometry, cropping, and color pipeline applied before encoding.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "image/")]
#[serde(rename_all = "camelCase")]
pub struct ImageTransformOptions {
    /// `"none"` | `"longest"` | `"width"` | `"height"` | `"fit"` | `"fill"` | `"exact"` | `"percent"`
    #[serde(default)]
    pub resize_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resize_width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resize_height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resize_percent: Option<f64>,
    /// When true, images smaller than target dimensions are never enlarged.
    #[serde(default)]
    pub no_upscale: bool,
    /// `"lanczos3"` (default) | `"catmull-rom"` | `"bilinear"` | `"nearest"`
    #[serde(default)]
    pub resize_filter: String,
    /// Clockwise rotation in degrees: `0`, `90`, `180`, or `270`.
    #[serde(default)]
    pub rotate: u16,
    #[serde(default)]
    pub flip_horizontal: bool,
    #[serde(default)]
    pub flip_vertical: bool,
    /// Auto-crop uniform solid/transparent outer margins (e.g. figure whitespace).
    #[serde(default)]
    pub auto_trim: bool,
    /// Per-channel tolerance (`0..=64`) when matching border pixels in `auto_trim`.
    #[serde(default)]
    pub trim_tolerance: u8,
    /// Extra pixel margin retained around trimmed content.
    #[serde(default)]
    pub trim_padding: u32,
    #[serde(default)]
    pub grayscale: bool,
    #[serde(default)]
    pub invert: bool,
    /// Composite alpha onto `backgroundColor` even for alpha-capable formats.
    #[serde(default)]
    pub flatten_alpha: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "image/")]
#[serde(rename_all = "camelCase")]
pub struct ConvertOptions {
    #[serde(default)]
    pub files: Vec<String>,
    /// Target format: `""`/`"png"` (default), `"jpeg"`, `"webp"`, `"avif"`, `"tiff"`,
    /// `"ico"`, `"bmp"`, `"gif"`, `"qoi"`, `"pdf"`, or `"original"`.
    #[serde(default)]
    pub output_format: String,
    /// `"lossless"` or `"lossy"` (used by PNG, WebP).
    #[serde(default)]
    pub mode: String,
    /// `1..=3` lossless PNG optimization level.
    #[serde(default)]
    pub optimize_level: u8,
    /// Palette size `8..=256` for lossy indexed PNG.
    #[serde(default)]
    pub colors: u32,
    #[serde(default)]
    pub dither: bool,
    /// Lossy quality `1..=100` for JPEG, WebP (lossy), and AVIF (0 falls back to 85).
    #[serde(default)]
    pub quality: u8,
    /// AVIF encoder speed `1..=10` (1 slowest/smallest, 10 fastest; 0 falls back to 6).
    #[serde(default)]
    pub avif_speed: u8,
    /// TIFF compression: `"lzw"` (default), `"deflate"`, or `"none"`.
    #[serde(default)]
    pub tiff_compression: String,
    /// Merge all converted images into a single multi-page PDF when `outputFormat == "pdf"`.
    #[serde(default)]
    pub pdf_merge: bool,
    /// Target icon sizes when `outputFormat == "ico"` (empty defaults to `[16, 32, 48, 256]`).
    #[serde(default)]
    pub ico_sizes: Vec<u32>,
    /// Matte color (`"#RRGGBB"`) used when flattening alpha (JPEG/BMP/PDF or `flattenAlpha`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background_color: Option<String>,
    /// Optional SVG rasterization width override in pixels (0/None uses auto/scale).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub svg_width: Option<u32>,
    /// Optional SVG scale multiplier (`0.0` = auto upscale to >=1024px).
    #[serde(default)]
    pub svg_scale: f64,
    /// Physical resolution in DPI (e.g. `72`, `150`, `300`, `600`) written into PNG/JPEG/TIFF/PDF.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dpi: Option<u32>,
    /// Strip non-essential EXIF/metadata (orientation is applied before stripping).
    #[serde(default)]
    pub strip_metadata: bool,
    #[serde(default)]
    pub output_mode: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_dir: Option<String>,
    /// Preserve relative nested directory structure when converting folder trees.
    #[serde(default)]
    pub preserve_tree: bool,
    /// Optional filename stem template supporting `{name}`, `{index}`, `{width}`, `{height}`, `{format}`, `{date}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub naming_template: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transform: Option<ImageTransformOptions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watermark: Option<WatermarkOptions>,
}

/// Per-file / batch lifecycle events streamed over a Tauri `Channel`.
/// Discriminated by the `kind` tag; `rename_all_fields` keeps every member
/// camelCase (a serde field rename here silently drops fields on the JS side).
#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "image/")]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ConvertEvent {
    Started {
        total: u32,
    },
    Item {
        index: u32,
        total: u32,
        source: String,
        status: String,
        outputs: Vec<String>,
        error: Option<String>,
        #[ts(type = "number")]
        original_bytes: u64,
        #[ts(type = "number")]
        output_bytes: u64,
    },
    Finished {
        status: String,
        ok: u32,
        failed: u32,
        #[ts(type = "number")]
        total_input: u64,
        #[ts(type = "number")]
        total_output: u64,
        watermark_applied: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "image/")]
#[serde(rename_all = "camelCase")]
pub struct Thumbnail {
    pub v: u32,
    pub data_url: String,
    pub width: u32,
    pub height: u32,
    #[ts(type = "number")]
    pub file_size: u64,
}

impl Thumbnail {
    pub fn new(data_url: String, width: u32, height: u32, file_size: u64) -> Self {
        Self {
            v: WIRE_VERSION,
            data_url,
            width,
            height,
            file_size,
        }
    }
}

/// In-memory Before/After single-image preview payload (never writes to disk).
#[derive(Debug, Clone, Serialize, Deserialize, TS, JsonSchema)]
#[ts(export, export_to = "image/")]
#[serde(rename_all = "camelCase")]
pub struct ImagePreview {
    pub v: u32,
    pub original_data_url: String,
    pub preview_data_url: String,
    pub original_width: u32,
    pub original_height: u32,
    pub output_width: u32,
    pub output_height: u32,
    #[ts(type = "number")]
    pub original_bytes: u64,
    #[ts(type = "number")]
    pub output_bytes: u64,
    pub output_format: String,
}
