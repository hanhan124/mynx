//! Universal batch image conversion & processing service.
//!
//! Built on lightweight, permissive-licensed Rust crates with zero external
//! CLI runtimes required for standard formats:
//! - `image` (image-rs): PNG/JPEG/TIFF/WebP/BMP/GIF/ICO/TGA/PNM/QOI/DDS
//! - `webp`: lossy & lossless WebP
//! - `ravif`: pure-Rust AVIF encoding
//! - `tiff`: multi-page & 16-bit scientific TIFF read/write with LZW/Deflate/DPI
//! - `oxipng` + `color_quant` + `png`: lossless & palette-quantized PNG
//! - `resvg`: crisp SVG rasterization at configurable scale / width
//! - `fast_image_resize`: SIMD-accelerated Lanczos3 / Catmull-Rom resizing
//! - `kamadak-exif`: EXIF orientation auto-correction
//! - `imageproc` + `ab_glyph`: rotated & custom-colored text/logo watermarks
//! - OS-native WIC (Windows) / `sips` (macOS) zero-bloat HEIC/HEIF/AVIF decode

pub mod codecs;
pub mod dpi;
pub mod pdf;
pub mod transform;
pub mod watermark;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::BufReader;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use ab_glyph::FontArc;
use base64::Engine as _;
use image::{
    codecs::png::PngEncoder, DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat,
    ImageReader, RgbaImage,
};
use mynx_contracts::WIRE_VERSION;
use rayon::prelude::*;

pub use mynx_contracts::image::{
    ConvertEvent, ConvertOptions, ImagePreview, ImageTransformOptions, Thumbnail, WatermarkOptions,
};

use crate::codecs::{
    cap_preview_dimensions, decode_os_native_image, encode_single_page, encode_tiff_pages,
    render_encoded_for_preview, PageBuffer, TargetFormat,
};
use crate::pdf::encode_pdf;
use crate::transform::{
    apply_transform, flatten_rgba_to_rgb, has_active_transform, parse_hex_color,
};
use crate::watermark::{
    apply_logo_opacity, apply_watermark, load_watermark_font, load_watermark_logo,
};

/// Supported input formats (by extension). Synchronized with frontend `IMAGE_EXTENSIONS`.
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "jfif", "tif", "tiff", "webp", "bmp", "gif", "ico", "tga", "pnm", "pbm",
    "pgm", "ppm", "pam", "qoi", "dds", "svg", "avif", "heic", "heif",
];

// ---------------------------------------------------------------- data model

#[derive(Clone)]
pub struct ConvertEventEmitter(Arc<dyn Fn(ConvertEvent) + Send + Sync>);

impl ConvertEventEmitter {
    pub fn new(emitter: impl Fn(ConvertEvent) + Send + Sync + 'static) -> Self {
        Self(Arc::new(emitter))
    }

    pub fn emit(&self, event: ConvertEvent) {
        (self.0)(event);
    }
}

// ------------------------------------------------------------- task registry

static NEXT_TASK_ID: AtomicU64 = AtomicU64::new(1);
static CLIP_SEQ: AtomicU64 = AtomicU64::new(1);
static CANCELS: std::sync::OnceLock<Mutex<HashMap<u64, Arc<AtomicBool>>>> =
    std::sync::OnceLock::new();

fn cancels() -> &'static Mutex<HashMap<u64, Arc<AtomicBool>>> {
    CANCELS.get_or_init(|| Mutex::new(HashMap::new()))
}

struct RegistryGuard(u64);

impl Drop for RegistryGuard {
    fn drop(&mut self) {
        if let Ok(mut map) = cancels().lock() {
            map.remove(&self.0);
        }
    }
}

/// Spawns a background conversion job and returns its task id.
pub fn start(
    options: ConvertOptions,
    emitter: impl Fn(ConvertEvent) + Send + Sync + 'static,
) -> u64 {
    let emitter = ConvertEventEmitter::new(emitter);
    let id = NEXT_TASK_ID.fetch_add(1, Ordering::SeqCst);
    let cancelled = Arc::new(AtomicBool::new(false));
    if let Ok(mut map) = cancels().lock() {
        map.insert(id, cancelled.clone());
    }
    std::thread::spawn(move || {
        let _guard = RegistryGuard(id);
        run(&options, &emitter, &cancelled);
    });
    id
}

/// Signals cancellation for a running task. Returns false for unknown ids.
pub fn cancel(task_id: u64) -> bool {
    let flag = match cancels().lock() {
        Ok(map) => map.get(&task_id).cloned(),
        Err(_) => None,
    };
    match flag {
        Some(flag) => {
            flag.store(true, Ordering::SeqCst);
            true
        }
        None => false,
    }
}

// -------------------------------------------------------------------- runner

fn run(options: &ConvertOptions, emitter: &ConvertEventEmitter, cancelled: &AtomicBool) {
    let files = collect_files(&options.files).unwrap_or_default();
    let total = files.len() as u32;
    emitter.emit(ConvertEvent::Started { total });

    if total == 0 {
        emitter.emit(ConvertEvent::Finished {
            status: "completed".into(),
            ok: 0,
            failed: 0,
            total_input: 0,
            total_output: 0,
            watermark_applied: false,
        });
        return;
    }

    // Watermark preparation (lazy + optional).
    let (font, logo, watermark_applied) = prepare_watermark_assets(options.watermark.as_ref());

    let ts = timestamp();
    let date_short = ts.split('_').next().unwrap_or(&ts).to_string();
    let common_root = if options.preserve_tree {
        common_parent_dir(&files)
    } else {
        None
    };

    // Special path: merge all converted images into a single multi-page PDF.
    if options.output_format.eq_ignore_ascii_case("pdf") && options.pdf_merge {
        run_merged_pdf(
            &files,
            options,
            font.as_ref(),
            logo.as_ref(),
            watermark_applied,
            &ts,
            &date_short,
            emitter,
            cancelled,
        );
        return;
    }

    let taken: Arc<Mutex<HashSet<PathBuf>>> = Arc::new(Mutex::new(HashSet::new()));
    let totals: Mutex<(u64, u64, u32, u32)> = Mutex::new((0, 0, 0, 0));
    let svg_options = svg_options();

    let threads = available_parallelism().min(4).min(files.len()).max(1);
    let pool = match rayon::ThreadPoolBuilder::new().num_threads(threads).build() {
        Ok(pool) => pool,
        Err(_) => {
            emitter.emit(ConvertEvent::Finished {
                status: "failed".into(),
                ok: 0,
                failed: total,
                total_input: 0,
                total_output: 0,
                watermark_applied,
            });
            return;
        }
    };

    pool.install(|| {
        files.par_iter().enumerate().for_each(|(index, path)| {
            if cancelled.load(Ordering::SeqCst) {
                return;
            }
            let source = path.clone();
            let input_path = Path::new(path.as_str());
            let original_bytes = std::fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
            let ctx = FileContext {
                index: index + 1,
                total: total as usize,
                ts: &ts,
                date: &date_short,
                common_root: common_root.as_deref(),
            };
            let event = match convert_file(
                input_path,
                options,
                font.as_ref(),
                logo.as_ref(),
                &ctx,
                &taken,
                &svg_options,
            ) {
                Ok(outputs) => {
                    let output_bytes: u64 = outputs.iter().map(|(_, bytes)| bytes).sum();
                    let outputs = outputs
                        .into_iter()
                        .map(|(p, _)| p.to_string_lossy().to_string())
                        .collect();
                    ConvertEvent::Item {
                        index: index as u32,
                        total,
                        source,
                        status: "ok".into(),
                        outputs,
                        error: None,
                        original_bytes,
                        output_bytes,
                    }
                }
                Err(error) => ConvertEvent::Item {
                    index: index as u32,
                    total,
                    source,
                    status: "failed".into(),
                    outputs: vec![],
                    error: Some(error),
                    original_bytes,
                    output_bytes: 0,
                },
            };
            if let ConvertEvent::Item {
                status,
                original_bytes,
                output_bytes,
                ..
            } = &event
            {
                if let Ok(mut totals) = totals.lock() {
                    totals.0 += original_bytes;
                    totals.1 += output_bytes;
                    if status == "ok" {
                        totals.2 += 1;
                    } else {
                        totals.3 += 1;
                    }
                }
            }
            emitter.emit(event);
        });
    });

    let (total_input, total_output, ok, failed) = totals.into_inner().unwrap_or((0, 0, 0, 0));
    emitter.emit(ConvertEvent::Finished {
        status: if cancelled.load(Ordering::SeqCst) {
            "cancelled".into()
        } else {
            "completed".into()
        },
        ok,
        failed,
        total_input,
        total_output,
        watermark_applied,
    });
}

#[allow(clippy::too_many_arguments)]
fn run_merged_pdf(
    files: &[String],
    options: &ConvertOptions,
    font: Option<&FontArc>,
    logo: Option<&RgbaImage>,
    watermark_applied: bool,
    ts: &str,
    date_short: &str,
    emitter: &ConvertEventEmitter,
    cancelled: &AtomicBool,
) {
    let total = files.len() as u32;
    let svg_opts = svg_options();
    let mut all_pages: Vec<RgbaImage> = Vec::new();
    let mut staged_items: Vec<(usize, String, u64, Result<(), String>)> = Vec::with_capacity(files.len());
    let mut total_input = 0u64;

    for (index, path) in files.iter().enumerate() {
        if cancelled.load(Ordering::SeqCst) {
            break;
        }
        let input_path = Path::new(path.as_str());
        let orig_bytes = std::fs::metadata(input_path).map(|m| m.len()).unwrap_or(0);
        total_input += orig_bytes;
        match prepare_pages(input_path, options, font, logo, &svg_opts) {
            Ok(pages) => {
                for p in pages {
                    all_pages.push(p.into_rgba8());
                }
                staged_items.push((index, path.clone(), orig_bytes, Ok(())));
            }
            Err(err) => {
                staged_items.push((index, path.clone(), orig_bytes, Err(err)));
            }
        }
    }

    if cancelled.load(Ordering::SeqCst) {
        emitter.emit(ConvertEvent::Finished {
            status: "cancelled".into(),
            ok: 0,
            failed: 0,
            total_input,
            total_output: 0,
            watermark_applied,
        });
        return;
    }

    let first_path = Path::new(files[0].as_str());
    let bg_rgb = parse_hex_color(options.background_color.as_deref(), [255, 255, 255]);
    let dpi = options.dpi.filter(|&d| d > 0).unwrap_or(150);
    let quality = if options.quality == 0 { 85 } else { options.quality };
    let lossless = options.mode == "lossless";

    let pdf_outcome: Result<(PathBuf, u64), String> = if all_pages.is_empty() {
        Err("没有可合并的有效图像页".into())
    } else {
        (|| {
            let pdf_bytes = encode_pdf(&all_pages, dpi, quality, bg_rgb, lossless)?;
            let dir = output_dir_for(first_path, TargetFormat::Pdf, options, ts, None)?;
            std::fs::create_dir_all(&dir).map_err(|e| format!("创建输出目录失败: {e}"))?;
            let first_stem = first_path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "merged".into());
            let (w, h) = (all_pages[0].width(), all_pages[0].height());
            let stem = match options.naming_template.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(tpl) => format_stem_template(
                    tpl,
                    &first_stem,
                    1,
                    files.len(),
                    w,
                    h,
                    "pdf",
                    date_short,
                ),
                None => format!("{first_stem}_merged_{ts}"),
            };
            let taken = Mutex::new(HashSet::new());
            let out_path = unique_output(dir.join(format!("{stem}.pdf")), first_path, "pdf", &taken);
            let len = pdf_bytes.len() as u64;
            std::fs::write(&out_path, &pdf_bytes)
                .map_err(|e| format!("写入 {} 失败: {e}", out_path.display()))?;
            Ok((out_path, len))
        })()
    };

    let mut ok = 0u32;
    let mut failed = 0u32;
    let mut total_output = 0u64;
    let mut recorded_pdf_bytes = false;

    for (index, source, original_bytes, item_res) in staged_items {
        match (&item_res, &pdf_outcome) {
            (Ok(()), Ok((pdf_path, pdf_len))) => {
                ok += 1;
                let item_out_bytes = if !recorded_pdf_bytes {
                    recorded_pdf_bytes = true;
                    total_output = *pdf_len;
                    *pdf_len
                } else {
                    0
                };
                emitter.emit(ConvertEvent::Item {
                    index: index as u32,
                    total,
                    source,
                    status: "ok".into(),
                    outputs: vec![pdf_path.to_string_lossy().to_string()],
                    error: None,
                    original_bytes,
                    output_bytes: item_out_bytes,
                });
            }
            (Err(err), _) => {
                failed += 1;
                emitter.emit(ConvertEvent::Item {
                    index: index as u32,
                    total,
                    source,
                    status: "failed".into(),
                    outputs: vec![],
                    error: Some(err.clone()),
                    original_bytes,
                    output_bytes: 0,
                });
            }
            (Ok(()), Err(pdf_err)) => {
                failed += 1;
                emitter.emit(ConvertEvent::Item {
                    index: index as u32,
                    total,
                    source,
                    status: "failed".into(),
                    outputs: vec![],
                    error: Some(pdf_err.clone()),
                    original_bytes,
                    output_bytes: 0,
                });
            }
        }
    }

    emitter.emit(ConvertEvent::Finished {
        status: "completed".into(),
        ok,
        failed,
        total_input,
        total_output,
        watermark_applied,
    });
}

fn prepare_watermark_assets(
    watermark: Option<&WatermarkOptions>,
) -> (Option<FontArc>, Option<RgbaImage>, bool) {
    let mut font: Option<FontArc> = None;
    let mut logo: Option<RgbaImage> = None;
    let mut watermark_applied = watermark.is_none();
    if let Some(wm) = watermark {
        if wm.kind == "image" {
            logo = wm
                .image_path
                .as_deref()
                .and_then(load_watermark_logo)
                .map(|img| apply_logo_opacity(img, wm.opacity));
            watermark_applied = logo.is_some();
        } else {
            let name = wm.font.as_deref().unwrap_or("");
            font = load_watermark_font(name);
            watermark_applied = font.is_some();
        }
    }
    (font, logo, watermark_applied)
}

fn available_parallelism() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
}

// ------------------------------------------------------------ file expansion

pub fn collect_files(paths: &[String]) -> Result<Vec<String>, String> {
    let mut found = BTreeSet::new();
    for raw in paths {
        let path = PathBuf::from(raw);
        match std::fs::metadata(&path) {
            Ok(meta) if meta.is_dir() => walk_dir(&path, 0, &mut found),
            Ok(_) => {
                if is_supported(&path) {
                    found.insert(path);
                }
            }
            Err(_) => {}
        }
    }
    Ok(found
        .into_iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect())
}

fn walk_dir(dir: &Path, depth: usize, found: &mut BTreeSet<PathBuf>) {
    if depth > 16 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            walk_dir(&path, depth + 1, found);
        } else if file_type.is_file() && is_supported(&path) {
            found.insert(path);
        }
    }
}

pub(crate) fn is_supported(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| {
            let ext = ext.to_ascii_lowercase();
            SUPPORTED_EXTENSIONS.contains(&ext.as_str())
        })
        .unwrap_or(false)
}

// ------------------------------------------------------------- conversion core

enum Decoded {
    Single(DynamicImage),
    Pages(Vec<RgbaImage>),
}

struct FileContext<'a> {
    index: usize,
    total: usize,
    ts: &'a str,
    date: &'a str,
    common_root: Option<&'a Path>,
}

fn prepare_pages(
    input: &Path,
    options: &ConvertOptions,
    font: Option<&FontArc>,
    logo: Option<&RgbaImage>,
    svg_opts: &SvgOptions,
) -> Result<Vec<PageBuffer>, String> {
    let decoded = decode(input, svg_opts, options.svg_width, options.svg_scale)?;
    Ok(prepare_decoded_pages(input, decoded, options, font, logo))
}

fn prepare_decoded_pages(
    input: &Path,
    decoded: Decoded,
    options: &ConvertOptions,
    font: Option<&FontArc>,
    logo: Option<&RgbaImage>,
) -> Vec<PageBuffer> {
    let watermark = options.watermark.as_ref().filter(|wm| match wm.kind.as_str() {
        "image" => logo.is_some(),
        _ => font.is_some(),
    });
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "image".into());
    let bg_rgb = parse_hex_color(options.background_color.as_deref(), [255, 255, 255]);
    let transform_opts = options.transform.as_ref();
    let transform_active = has_active_transform(transform_opts);
    let target = TargetFormat::resolve(&options.output_format, input);

    match decoded {
        Decoded::Pages(raw_pages) => raw_pages
            .into_iter()
            .map(|page| {
                let mut dyn_img = DynamicImage::ImageRgba8(page);
                if transform_active {
                    if let Some(t) = transform_opts {
                        dyn_img = apply_transform(dyn_img, t, bg_rgb);
                    }
                }
                let mut rgba = dyn_img.into_rgba8();
                if let Some(wm) = watermark {
                    apply_watermark(&mut rgba, wm, &stem, font, logo);
                }
                PageBuffer::Rgba(rgba)
            })
            .collect(),
        Decoded::Single(mut img) => {
            if transform_active {
                if let Some(t) = transform_opts {
                    img = apply_transform(img, t, bg_rgb);
                }
            }
            match (watermark, target, options.mode.as_str()) {
                (Some(wm), _, _) => {
                    let mut rgba = img.to_rgba8();
                    apply_watermark(&mut rgba, wm, &stem, font, logo);
                    vec![PageBuffer::Rgba(rgba)]
                }
                // Lossy PNG quantizes RGBA8; other non-native encoders convert to RGBA8/RGB8 anyway.
                (None, TargetFormat::Png, "lossy") => vec![PageBuffer::Rgba(img.to_rgba8())],
                // Lossless PNG and TIFF without watermark preserve original bit depth (e.g. 16-bit gray/RGB).
                (None, TargetFormat::Png | TargetFormat::Tiff, _) => vec![PageBuffer::Native(img)],
                (None, _, _) => vec![PageBuffer::Rgba(img.into_rgba8())],
            }
        }
    }
}

fn convert_file(
    input: &Path,
    options: &ConvertOptions,
    font: Option<&FontArc>,
    logo: Option<&RgbaImage>,
    ctx: &FileContext<'_>,
    taken: &Mutex<HashSet<PathBuf>>,
    svg_opts: &SvgOptions,
) -> Result<Vec<(PathBuf, u64)>, String> {
    let target = TargetFormat::resolve(&options.output_format, input);
    let ext = target.extension();
    let pages = prepare_pages(input, options, font, logo, svg_opts)?;

    let dir = output_dir_for(input, target, options, ctx.ts, ctx.common_root)?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建输出目录失败: {e}"))?;

    let raw_stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "image".into());

    // Multi-page container targets (TIFF and single-source multi-page PDF) stay in one file!
    if pages.len() > 1 && matches!(target, TargetFormat::Tiff | TargetFormat::Pdf) {
        let (w, h) = pages[0].dimensions();
        let stem = resolve_output_stem(
            options.naming_template.as_deref(),
            &raw_stem,
            ctx.index,
            ctx.total,
            w,
            h,
            ext,
            ctx.date,
        );
        let candidate = dir.join(format!("{stem}.{ext}"));
        let output = unique_output(candidate, input, ext, taken);
        let bytes = match target {
            TargetFormat::Tiff => encode_tiff_pages(&pages, options)?,
            TargetFormat::Pdf => {
                let bg_rgb = parse_hex_color(options.background_color.as_deref(), [255, 255, 255]);
                let dpi = options.dpi.filter(|&d| d > 0).unwrap_or(150);
                let quality = if options.quality == 0 { 85 } else { options.quality };
                let rgba_pages: Vec<RgbaImage> = pages.into_iter().map(PageBuffer::into_rgba8).collect();
                encode_pdf(&rgba_pages, dpi, quality, bg_rgb, options.mode == "lossless")?
            }
            _ => unreachable!(),
        };
        std::fs::write(&output, &bytes)
            .map_err(|e| format!("写入 {} 失败: {e}", output.display()))?;
        return Ok(vec![(output, bytes.len() as u64)]);
    }

    let multi = pages.len() > 1;
    let mut results = Vec::with_capacity(pages.len());
    for (idx, page) in pages.into_iter().enumerate() {
        let (w, h) = page.dimensions();
        let stem = resolve_output_stem(
            options.naming_template.as_deref(),
            &raw_stem,
            ctx.index,
            ctx.total,
            w,
            h,
            ext,
            ctx.date,
        );
        let name = if multi {
            format!("{}_p{}.{ext}", stem, idx + 1)
        } else {
            format!("{stem}.{ext}")
        };
        let candidate = dir.join(name);
        let output = unique_output(candidate, input, ext, taken);

        let encoded = encode_single_page(page, target, options)?;
        std::fs::write(&output, &encoded)
            .map_err(|e| format!("写入 {} 失败: {e}", output.display()))?;
        results.push((output, encoded.len() as u64));
    }
    Ok(results)
}

fn decode(
    path: &Path,
    svg_opts: &SvgOptions,
    svg_width: Option<u32>,
    svg_scale: f64,
) -> Result<Decoded, String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    if ext == "svg" {
        let bytes = std::fs::read(path).map_err(|e| format!("读取文件失败: {e}"))?;
        return Ok(Decoded::Pages(vec![render_svg(
            &bytes,
            svg_opts,
            svg_width,
            svg_scale,
        )?]));
    }

    if matches!(ext.as_str(), "tif" | "tiff") {
        if let Some(pages) = decode_multipage_tiff(path) {
            if pages.len() > 1 {
                return Ok(Decoded::Pages(pages));
            }
        }
    }

    if matches!(ext.as_str(), "heic" | "heif" | "avif") {
        let img = decode_os_native_image(path)?;
        let img = apply_exif_orientation(path, img);
        return Ok(Decoded::Single(img));
    }

    let mut reader = ImageReader::open(path)
        .map_err(|e| format!("读取文件失败: {e}"))?
        .with_guessed_format()
        .map_err(|e| format!("读取文件失败: {e}"))?;
    if reader.format().is_none() {
        if let Ok(format) = ImageFormat::from_path(path) {
            reader.set_format(format);
        }
    }
    match reader.decode() {
        Ok(img) => {
            let img = apply_exif_orientation(path, img);
            Ok(Decoded::Single(img))
        }
        Err(primary_err) => {
            // Fallback to OS-native codec (WIC / sips) for exotic containers or misnamed HEIC/AVIF.
            if let Ok(img) = decode_os_native_image(path) {
                let img = apply_exif_orientation(path, img);
                return Ok(Decoded::Single(img));
            }
            Err(format!("解码失败: {primary_err}"))
        }
    }
}

fn decode_multipage_tiff(path: &Path) -> Option<Vec<RgbaImage>> {
    let file = std::fs::File::open(path).ok()?;
    let mut decoder = tiff::decoder::Decoder::new(BufReader::new(file)).ok()?;
    let mut pages = Vec::new();
    loop {
        let (width, height) = decoder.dimensions().ok()?;
        let color = decoder.colortype().ok()?;
        let result = decoder.read_image().ok()?;
        pages.push(decoding_result_to_rgba(result, color, width, height)?);
        if !decoder.more_images() {
            break;
        }
        decoder.next_image().ok()?;
    }
    Some(pages)
}

fn decoding_result_to_rgba(
    result: tiff::decoder::DecodingResult,
    color: tiff::ColorType,
    width: u32,
    height: u32,
) -> Option<RgbaImage> {
    let to_rgba8 = |pixels: Vec<u8>, channels: usize, is_cmyk: bool| -> Option<RgbaImage> {
        let expected = (width as usize) * (height as usize) * channels;
        if pixels.len() < expected {
            return None;
        }
        let mut img = RgbaImage::new(width, height);
        for (i, dst) in img.pixels_mut().enumerate() {
            let p = &pixels[i * channels..i * channels + channels];
            let (r, g, b, a) = match channels {
                1 => (p[0], p[0], p[0], 255),
                2 => (p[0], p[0], p[0], p[1]),
                3 => (p[0], p[1], p[2], 255),
                4 if is_cmyk => {
                    let inv_k = 255u16 - p[3] as u16;
                    (
                        (((255u16 - p[0] as u16) * inv_k + 127) / 255) as u8,
                        (((255u16 - p[1] as u16) * inv_k + 127) / 255) as u8,
                        (((255u16 - p[2] as u16) * inv_k + 127) / 255) as u8,
                        255,
                    )
                }
                _ => (p[0], p[1], p[2], p[3]),
            };
            *dst = image::Rgba([r, g, b, a]);
        }
        Some(img)
    };
    let to_rgba8_16 = |pixels: Vec<u16>, channels: usize, is_cmyk: bool| -> Option<RgbaImage> {
        let bytes: Vec<u8> = pixels.iter().map(|v| (v >> 8) as u8).collect();
        to_rgba8(bytes, channels, is_cmyk)
    };
    match (result, color) {
        (tiff::decoder::DecodingResult::U8(v), tiff::ColorType::RGBA(8)) => to_rgba8(v, 4, false),
        (tiff::decoder::DecodingResult::U8(v), tiff::ColorType::RGB(8)) => to_rgba8(v, 3, false),
        (tiff::decoder::DecodingResult::U8(v), tiff::ColorType::Gray(8)) => to_rgba8(v, 1, false),
        (tiff::decoder::DecodingResult::U8(v), tiff::ColorType::GrayA(8)) => to_rgba8(v, 2, false),
        (tiff::decoder::DecodingResult::U8(v), tiff::ColorType::CMYK(8)) => to_rgba8(v, 4, true),
        (tiff::decoder::DecodingResult::U16(v), tiff::ColorType::RGBA(16)) => {
            to_rgba8_16(v, 4, false)
        }
        (tiff::decoder::DecodingResult::U16(v), tiff::ColorType::RGB(16)) => {
            to_rgba8_16(v, 3, false)
        }
        (tiff::decoder::DecodingResult::U16(v), tiff::ColorType::Gray(16)) => {
            to_rgba8_16(v, 1, false)
        }
        (tiff::decoder::DecodingResult::U16(v), tiff::ColorType::GrayA(16)) => {
            to_rgba8_16(v, 2, false)
        }
        (tiff::decoder::DecodingResult::U16(v), tiff::ColorType::CMYK(16)) => {
            to_rgba8_16(v, 4, true)
        }
        _ => None,
    }
}

fn apply_exif_orientation(path: &Path, img: DynamicImage) -> DynamicImage {
    let Some(orientation) = exif_orientation(path) else {
        return img;
    };
    match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate90().flipv(),
        8 => img.rotate270(),
        _ => img,
    }
}

fn exif_orientation(path: &Path) -> Option<u32> {
    let mut buffered = BufReader::new(std::fs::File::open(path).ok()?);
    let exif_data = exif::Reader::new()
        .read_from_container(&mut buffered)
        .ok()?;
    let field = exif_data.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?;
    field.value.get_uint(0)
}

// -------------------------------------------------------------------- SVG

type SvgOptions = LazyLock<resvg::usvg::Options<'static>>;

fn svg_options() -> SvgOptions {
    LazyLock::new(|| {
        let mut options = resvg::usvg::Options::default();
        options.fontdb_mut().load_system_fonts();
        options
    })
}

fn render_svg(
    bytes: &[u8],
    options: &resvg::usvg::Options<'_>,
    svg_width: Option<u32>,
    svg_scale: f64,
) -> Result<RgbaImage, String> {
    let tree = resvg::usvg::Tree::from_data(bytes, options)
        .map_err(|e| format!("SVG 解析失败: {e}"))?;

    let size = tree.size();
    let base_w = size.width().max(1.0);
    let base_h = size.height().max(1.0);
    let scale = if let Some(target_w) = svg_width.filter(|&w| w > 0) {
        (target_w as f32 / base_w).clamp(0.05, 32.0)
    } else if svg_scale > 0.0 && svg_scale.is_finite() {
        (svg_scale as f32).clamp(0.1, 16.0)
    } else {
        let base_max = base_w.max(base_h);
        (1024.0 / base_max).clamp(1.0, 8.0)
    };
    let width = ((base_w * scale).ceil() as u32).clamp(1, 8192);
    let height = ((base_h * scale).ceil() as u32).clamp(1, 8192);

    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| "SVG 画布创建失败".to_string())?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    let mut img = RgbaImage::new(width, height);
    for (dst, px) in img.pixels_mut().zip(pixmap.data().chunks_exact(4)) {
        let a = px[3] as u32;
        let (r, g, b) = if a == 0 {
            (0, 0, 0)
        } else {
            (
                ((px[0] as u32 * 255 + a / 2) / a.max(1)) as u8,
                ((px[1] as u32 * 255 + a / 2) / a.max(1)) as u8,
                ((px[2] as u32 * 255 + a / 2) / a.max(1)) as u8,
            )
        };
        *dst = image::Rgba([r, g, b, px[3]]);
    }
    Ok(img)
}

// -------------------------------------------------------------------- output & naming

fn output_dir_for(
    input: &Path,
    target: TargetFormat,
    options: &ConvertOptions,
    ts: &str,
    common_root: Option<&Path>,
) -> Result<PathBuf, String> {
    let parent = input.parent().map(Path::to_path_buf).unwrap_or_default();
    let base_dir = match options.output_mode.as_str() {
        "custom" => options
            .custom_dir
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| parent.clone()),
        "alongside" => parent.clone(),
        _ => {
            let root = common_root.unwrap_or(&parent);
            root.join(format!("{}_output_{ts}", target.folder_prefix()))
        }
    };

    if options.preserve_tree && options.output_mode != "alongside" {
        if let Some(root) = common_root {
            if let Ok(rel) = parent.strip_prefix(root) {
                if !rel.as_os_str().is_empty() {
                    return Ok(base_dir.join(rel));
                }
            }
        }
    }
    Ok(base_dir)
}

fn common_parent_dir(files: &[String]) -> Option<PathBuf> {
    let mut iter = files
        .iter()
        .filter_map(|f| Path::new(f.as_str()).parent().map(Path::to_path_buf));
    let first = iter.next()?;
    let mut prefix: Vec<Component<'_>> = first.components().collect();
    for dir in iter {
        let comps: Vec<Component<'_>> = dir.components().collect();
        let shared = prefix
            .iter()
            .zip(comps.iter())
            .take_while(|(a, b)| a == b)
            .count();
        prefix.truncate(shared);
        if prefix.is_empty() {
            return None;
        }
    }
    let mut out = PathBuf::new();
    for c in prefix {
        out.push(c.as_os_str());
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_output_stem(
    template: Option<&str>,
    raw_stem: &str,
    index: usize,
    total: usize,
    width: u32,
    height: u32,
    ext: &str,
    date: &str,
) -> String {
    let Some(tpl) = template.map(str::trim).filter(|s| !s.is_empty()) else {
        return raw_stem.to_string();
    };
    format_stem_template(tpl, raw_stem, index, total, width, height, ext, date)
}

#[allow(clippy::too_many_arguments)]
fn format_stem_template(
    tpl: &str,
    raw_stem: &str,
    index: usize,
    total: usize,
    width: u32,
    height: u32,
    ext: &str,
    date: &str,
) -> String {
    let pad = total.max(1).ilog10() as usize + 1;
    let index_str = format!("{index:0pad$}", pad = pad.max(2));
    let rendered = tpl
        .replace("{name}", raw_stem)
        .replace("{index}", &index_str)
        .replace("{width}", &width.to_string())
        .replace("{height}", &height.to_string())
        .replace("{format}", ext)
        .replace("{date}", date);
    let sanitized: String = rendered
        .chars()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control()
            {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = sanitized.trim().trim_matches('.');
    if trimmed.is_empty() {
        raw_stem.to_string()
    } else {
        trimmed.to_string()
    }
}

fn unique_output(
    candidate: PathBuf,
    input: &Path,
    ext: &str,
    taken: &Mutex<HashSet<PathBuf>>,
) -> PathBuf {
    let mut taken = match taken.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let base = if paths_collide(&candidate, input) {
        variant_path(&candidate, "-min", ext)
    } else {
        candidate
    };
    let mut candidate = base.clone();
    let mut counter = 0u32;
    loop {
        if !taken.contains(&candidate) && !candidate.exists() && !paths_collide(&candidate, input) {
            taken.insert(candidate.clone());
            return candidate;
        }
        counter += 1;
        candidate = variant_path(&base, &format!("-{counter}"), ext);
    }
}

fn paths_collide(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    #[cfg(any(windows, target_os = "macos"))]
    {
        return a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy());
    }
    #[allow(unreachable_code)]
    false
}

fn variant_path(path: &Path, suffix: &str, ext: &str) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    path.with_file_name(format!("{stem}{suffix}.{ext}"))
}

fn timestamp() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86400) as i64;
    let rem = secs % 86400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}{month:02}{day:02}_{:02}{:02}{:02}",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60
    )
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month: u32 = if mp < 10 { (mp + 3) as u32 } else { (mp - 9) as u32 };
    (if month <= 2 { year + 1 } else { year }, month, day)
}

// --------------------------------------------------------- thumbnails & preview

pub fn thumbnail(path: &str, max_size: u32) -> Result<Thumbnail, String> {
    let path = Path::new(path);
    let file_size = std::fs::metadata(path)
        .map(|m| m.len())
        .map_err(|e| format!("读取文件失败: {e}"))?;
    let decoded = decode(path, &svg_options(), None, 0.0)?;
    let img = match decoded {
        Decoded::Single(img) => img,
        Decoded::Pages(pages) => {
            DynamicImage::ImageRgba8(pages.first().cloned().unwrap_or_default())
        }
    };
    let (orig_w, orig_h) = (img.width(), img.height());
    let thumb = img.thumbnail(max_size.max(16), max_size.max(16));
    let data_url = rgba_to_png_data_url(&thumb.into_rgba8())?;
    Ok(Thumbnail::new(data_url, orig_w, orig_h, file_size))
}

/// Runs the full conversion pipeline for a single file in memory (no disk write)
/// and returns Before/After preview PNG data URLs + exact encoded byte size.
pub fn preview(
    path: &str,
    options: &ConvertOptions,
    max_preview_dim: u32,
) -> Result<ImagePreview, String> {
    let input = Path::new(path);
    let original_bytes = std::fs::metadata(input)
        .map(|m| m.len())
        .map_err(|e| format!("读取文件失败: {e}"))?;

    let svg_opts = svg_options();
    let mut decoded = decode(input, &svg_opts, options.svg_width, options.svg_scale)?;
    let orig_rgba = match &mut decoded {
        Decoded::Single(img) => img.to_rgba8(),
        Decoded::Pages(pages) => {
            // The preview displays only the first page. Preserve the page-buffer
            // encoding path used by conversion while skipping later transforms.
            pages.truncate(1);
            pages
                .first()
                .cloned()
                .ok_or_else(|| "没有可预览的图像页".to_string())?
        }
    };
    let (original_width, original_height) = (orig_rgba.width(), orig_rgba.height());
    let orig_capped = cap_preview_dimensions(orig_rgba, max_preview_dim);
    let original_data_url = rgba_to_png_data_url(&orig_capped)?;

    let (font, logo, _) = prepare_watermark_assets(options.watermark.as_ref());
    let first_page = prepare_decoded_pages(input, decoded, options, font.as_ref(), logo.as_ref())
        .into_iter()
        .next()
        .ok_or_else(|| "没有可预览的图像页".to_string())?;
    let (output_width, output_height) = first_page.dimensions();

    let target = TargetFormat::resolve(&options.output_format, input);
    let bg_rgb = parse_hex_color(options.background_color.as_deref(), [255, 255, 255]);
    let mut fallback_rgba = first_page.to_rgba8();
    if matches!(target, TargetFormat::Jpeg | TargetFormat::Bmp | TargetFormat::Pdf) {
        let rgb = flatten_rgba_to_rgb(&fallback_rgba, bg_rgb);
        fallback_rgba = DynamicImage::ImageRgb8(rgb).into_rgba8();
    }

    let encoded = encode_single_page(first_page, target, options)?;
    let output_bytes = encoded.len() as u64;
    let preview_rgba =
        render_encoded_for_preview(&encoded, target, &fallback_rgba, max_preview_dim)?;
    let preview_data_url = rgba_to_png_data_url(&preview_rgba)?;

    Ok(ImagePreview {
        v: WIRE_VERSION,
        original_data_url,
        preview_data_url,
        original_width,
        original_height,
        output_width,
        output_height,
        original_bytes,
        output_bytes,
        output_format: target.label().to_string(),
    })
}

/// Stages pasted clipboard image bytes into `$TEMP/mynx_clipboard` so `Ctrl+V`
/// works uniformly across conversion, thumbnails, and live preview.
pub fn stage_clipboard_bytes(name: Option<&str>, bytes: &[u8]) -> Result<String, String> {
    if bytes.is_empty() {
        return Err("剪贴板图像为空".into());
    }
    let decoded = image::load_from_memory(bytes)
        .map_err(|e| format!("剪贴板内容不是可识别的图像: {e}"))?;
    let dir = std::env::temp_dir().join("mynx_clipboard");
    std::fs::create_dir_all(&dir).map_err(|e| format!("创建剪贴板暂存目录失败: {e}"))?;

    let seq = CLIP_SEQ.fetch_add(1, Ordering::SeqCst);
    let ts = timestamp();
    let stem = name
        .and_then(|n| Path::new(n).file_stem())
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("clipboard_{ts}_{seq}"));
    let safe_stem: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') { c } else { '_' })
        .collect();
    let path = dir.join(format!("{safe_stem}_{seq}.png"));
    decoded
        .save_with_format(&path, ImageFormat::Png)
        .map_err(|e| format!("保存剪贴板图像失败: {e}"))?;
    Ok(path.to_string_lossy().into_owned())
}

fn rgba_to_png_data_url(rgba: &RgbaImage) -> Result<String, String> {
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(
            rgba.as_raw(),
            rgba.width(),
            rgba.height(),
            ExtendedColorType::Rgba8,
        )
        .map_err(|e| format!("预览图编码失败: {e}"))?;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&png)
    ))
}

// -------------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use super::*;
    use crate::codecs::optimize_png;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mynx_imgconv_{}_{}",
            name,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn gradient_rgba(w: u32, h: u32) -> RgbaImage {
        let mut img = RgbaImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                img.put_pixel(
                    x,
                    y,
                    image::Rgba([(x % 256) as u8, (y % 256) as u8, 128, 255]),
                );
            }
        }
        img
    }

    fn gradient_rgb(w: u32, h: u32) -> image::RgbImage {
        let mut img = image::RgbImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                img.put_pixel(x, y, image::Rgb([(x % 256) as u8, (y % 256) as u8, 128]));
            }
        }
        img
    }

    fn write_fixture(dir: &Path, name: &str, img: &DynamicImage) -> PathBuf {
        let path = dir.join(name);
        img.save(&path).unwrap();
        path
    }

    fn default_options(files: Vec<String>) -> ConvertOptions {
        ConvertOptions {
            files,
            mode: "lossless".into(),
            optimize_level: 2,
            colors: 256,
            dither: true,
            output_mode: "subfolder".into(),
            ..Default::default()
        }
    }

    fn convert_test_file(
        input: &Path,
        options: &ConvertOptions,
        taken: &Mutex<HashSet<PathBuf>>,
    ) -> Result<Vec<(PathBuf, u64)>, String> {
        let ctx = FileContext {
            index: 1,
            total: 1,
            ts: "20250101_000000",
            date: "20250101",
            common_root: None,
        };
        convert_file(input, options, None, None, &ctx, taken, &svg_options())
    }

    #[test]
    fn supported_extensions_match_universal_list() {
        assert_eq!(
            SUPPORTED_EXTENSIONS,
            &[
                "png", "jpg", "jpeg", "jfif", "tif", "tiff", "webp", "bmp", "gif", "ico", "tga",
                "pnm", "pbm", "pgm", "ppm", "pam", "qoi", "dds", "svg", "avif", "heic", "heif",
            ]
        );
    }

    #[test]
    fn converts_png_to_png_lossless() {
        let dir = temp_dir("png_lossless");
        let input = write_fixture(
            &dir,
            "a.png",
            &DynamicImage::ImageRgba8(gradient_rgba(64, 48)),
        );

        let options = default_options(vec![input.to_string_lossy().to_string()]);
        let taken = Mutex::new(HashSet::new());
        let results = convert_test_file(&input, &options, &taken).unwrap();
        assert_eq!(results.len(), 1);
        let (output, bytes) = &results[0];
        assert!(output.extension().unwrap() == "png");
        assert!(*bytes > 0);
        let decoded = image::open(output).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (64, 48));
    }

    #[test]
    fn converts_across_universal_formats() {
        let dir = temp_dir("universal_formats");
        let input = write_fixture(
            &dir,
            "source.png",
            &DynamicImage::ImageRgba8(gradient_rgba(48, 32)),
        );
        let taken = Mutex::new(HashSet::new());

        for (fmt, expected_ext) in [
            ("jpeg", "jpg"),
            ("webp", "webp"),
            ("avif", "avif"),
            ("tiff", "tif"),
            ("ico", "ico"),
            ("bmp", "bmp"),
            ("gif", "gif"),
            ("qoi", "qoi"),
            ("pdf", "pdf"),
        ] {
            let mut opts = default_options(vec![]);
            opts.output_format = fmt.into();
            opts.mode = "lossy".into();
            opts.quality = 82;
            opts.dpi = Some(300);
            let res = convert_test_file(&input, &opts, &taken).unwrap();
            assert_eq!(res.len(), 1, "format {fmt}");
            assert_eq!(
                res[0].0.extension().unwrap().to_string_lossy(),
                expected_ext,
                "extension for {fmt}"
            );
            assert!(res[0].1 > 16, "non-trivial bytes for {fmt}");
            if fmt == "pdf" {
                let bytes = std::fs::read(&res[0].0).unwrap();
                assert!(bytes.starts_with(b"%PDF-1.4"));
            }
        }
    }

    #[test]
    fn merges_multiple_images_into_single_pdf() {
        let dir = temp_dir("pdf_merge");
        let a = write_fixture(&dir, "p1.png", &DynamicImage::ImageRgb8(gradient_rgb(40, 30)));
        let b = write_fixture(&dir, "p2.jpg", &DynamicImage::ImageRgb8(gradient_rgb(50, 40)));
        let out_dir = dir.join("pdf_out");

        let mut opts = default_options(vec![
            a.to_string_lossy().to_string(),
            b.to_string_lossy().to_string(),
        ]);
        opts.output_format = "pdf".into();
        opts.pdf_merge = true;
        opts.output_mode = "custom".into();
        opts.custom_dir = Some(out_dir.to_string_lossy().to_string());

        let (tx, rx) = std::sync::mpsc::channel();
        start(opts, move |event| tx.send(event).unwrap());

        let mut pdf_paths = Vec::new();
        while let Ok(ev) = rx.recv_timeout(std::time::Duration::from_secs(10)) {
            match ev {
                ConvertEvent::Item { outputs, status, .. } => {
                    assert_eq!(status, "ok");
                    pdf_paths.extend(outputs);
                }
                ConvertEvent::Finished { ok, failed, .. } => {
                    assert_eq!((ok, failed), (2, 0));
                    break;
                }
                _ => {}
            }
        }
        assert_eq!(pdf_paths.len(), 2);
        assert_eq!(pdf_paths[0], pdf_paths[1]);
        let pdf_bytes = std::fs::read(&pdf_paths[0]).unwrap();
        let text = String::from_utf8_lossy(&pdf_bytes);
        assert!(text.contains("/Count 2"));
    }

    #[test]
    fn transforms_resize_trim_rotate_and_grayscale() {
        let dir = temp_dir("transforms");
        // 80x60 white canvas with a 20x10 colored box in the middle.
        let mut canvas = RgbaImage::from_pixel(80, 60, image::Rgba([255, 255, 255, 255]));
        for y in 20..30 {
            for x in 30..50 {
                canvas.put_pixel(x, y, image::Rgba([200, 40, 60, 255]));
            }
        }
        let input = write_fixture(&dir, "padded.png", &DynamicImage::ImageRgba8(canvas));

        let mut opts = default_options(vec![]);
        opts.transform = Some(ImageTransformOptions {
            auto_trim: true,
            trim_tolerance: 5,
            trim_padding: 0,
            rotate: 90,
            resize_mode: "percent".into(),
            resize_percent: Some(50.0),
            grayscale: true,
            ..Default::default()
        });

        let taken = Mutex::new(HashSet::new());
        let res = convert_test_file(&input, &opts, &taken).unwrap();
        let out_img = image::open(&res[0].0).unwrap();
        // Trimmed 20x10 -> rotated 90 deg becomes 10x20 -> 50% becomes 5x10!
        assert_eq!((out_img.width(), out_img.height()), (5, 10));
    }

    #[test]
    fn injects_png_and_jpeg_dpi_chunks() {
        let dir = temp_dir("dpi_inject");
        let input = write_fixture(&dir, "fig.png", &DynamicImage::ImageRgb8(gradient_rgb(32, 32)));
        let taken = Mutex::new(HashSet::new());

        let mut png_opts = default_options(vec![]);
        png_opts.dpi = Some(300);
        let png_out = convert_test_file(&input, &png_opts, &taken).unwrap();
        let png_bytes = std::fs::read(&png_out[0].0).unwrap();
        assert!(png_bytes.windows(4).any(|w| w == b"pHYs"));

        let mut jpg_opts = default_options(vec![]);
        jpg_opts.output_format = "jpeg".into();
        jpg_opts.dpi = Some(600);
        let jpg_out = convert_test_file(&input, &jpg_opts, &taken).unwrap();
        let jpg_bytes = std::fs::read(&jpg_out[0].0).unwrap();
        assert_eq!(&jpg_bytes[6..11], b"JFIF\0");
        assert_eq!(jpg_bytes[13], 1);
        assert_eq!(u16::from_be_bytes([jpg_bytes[14], jpg_bytes[15]]), 600);
    }

    #[test]
    fn preview_runs_in_memory_without_writing_files() {
        let dir = temp_dir("preview_mem");
        let input = write_fixture(
            &dir,
            "sample.png",
            &DynamicImage::ImageRgba8(gradient_rgba(120, 80)),
        );
        let mut opts = default_options(vec![]);
        opts.output_format = "webp".into();
        opts.mode = "lossy".into();
        opts.quality = 75;
        opts.transform = Some(ImageTransformOptions {
            resize_mode: "width".into(),
            resize_width: Some(60),
            no_upscale: true,
            ..Default::default()
        });

        let prev = preview(&input.to_string_lossy(), &opts, 512).unwrap();
        assert_eq!((prev.original_width, prev.original_height), (120, 80));
        assert_eq!((prev.output_width, prev.output_height), (60, 40));
        assert_eq!(prev.output_format, "webp");
        assert!(prev.output_bytes > 0);
        assert!(prev.original_data_url.starts_with("data:image/png;base64,"));
        assert!(prev.preview_data_url.starts_with("data:image/png;base64,"));
        // Only the original fixture exists in dir.
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let written = convert_test_file(&input, &opts, &Mutex::new(HashSet::new())).unwrap();
        assert_eq!(prev.output_bytes, written[0].1);
    }

    #[test]
    fn converts_jpeg_and_tiff() {
        let dir = temp_dir("jpeg_tiff");
        let img = DynamicImage::ImageRgb8(gradient_rgb(48, 32));
        let jpg = write_fixture(&dir, "photo.jpg", &img);
        let tif = write_fixture(&dir, "scan.tif", &img);

        let options = default_options(vec![]);
        let taken = Mutex::new(HashSet::new());
        for input in [jpg, tif] {
            let results = convert_test_file(&input, &options, &taken).unwrap();
            assert_eq!(results.len(), 1, "{}", input.display());
            let decoded = image::open(&results[0].0).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (48, 32));
        }
    }

    #[test]
    fn svg_batch_matches_rendering_each_file_with_fresh_options() {
        let dir = temp_dir("svg_batch");
        let fixtures = [
            (
                "形状 sample.svg",
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="32">
                    <rect width="40" height="24" fill="blue" opacity=".5"/>
                </svg>"#,
            ),
            (
                "text.svg",
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="48" height="32">
                    <text x="1" y="18" font-family="Arial, sans-serif" font-size="12">Mynx 样本</text>
                </svg>"#,
            ),
        ];
        for (name, svg) in fixtures {
            std::fs::write(dir.join(name), svg).unwrap();
        }
        std::fs::write(dir.join("malformed.svg"), b"not an SVG").unwrap();

        let output = dir.join("results");
        let mut options = default_options(vec![dir.to_string_lossy().into_owned()]);
        options.output_mode = "custom".into();
        options.custom_dir = Some(output.to_string_lossy().into_owned());
        let (tx, rx) = std::sync::mpsc::channel();
        start(options, move |event| tx.send(event).unwrap());

        let next = || rx.recv_timeout(std::time::Duration::from_secs(15)).unwrap();
        assert!(matches!(next(), ConvertEvent::Started { total: 3 }));
        let mut failures = 0;
        for _ in 0..3 {
            match next() {
                ConvertEvent::Item {
                    total: 3,
                    status,
                    error,
                    ..
                } => {
                    if status == "failed" {
                        failures += 1;
                        assert!(error.unwrap().contains("SVG 解析失败"));
                    } else {
                        assert_eq!(status, "ok");
                    }
                }
                event => panic!("unexpected image event: {event:?}"),
            }
        }
        assert_eq!(failures, 1);
        assert!(matches!(
            next(),
            ConvertEvent::Finished { status, ok: 2, failed: 1, .. } if status == "completed"
        ));

        for (name, svg) in fixtures {
            let expected = render_svg(svg.as_bytes(), &svg_options(), None, 0.0).unwrap();
            let actual = image::open(output.join(Path::new(name).with_extension("png")))
                .unwrap()
                .into_rgba8();
            assert!(actual == expected, "SVG pixels differed for {name}");
        }
    }

    #[test]
    fn multipage_tiff_produces_page_files_for_png_and_single_file_for_tiff() {
        use tiff::encoder::colortype::RGBA8;
        use tiff::encoder::TiffEncoder;

        let dir = temp_dir("multipage");
        let path = dir.join("multi.tif");
        {
            let file = std::fs::File::create(&path).unwrap();
            let mut encoder = TiffEncoder::new(file).unwrap();
            let page1 = gradient_rgba(32, 24);
            let page2 = gradient_rgba(40, 20);
            encoder
                .new_image::<RGBA8>(32, 24)
                .unwrap()
                .write_data(page1.as_raw())
                .unwrap();
            encoder
                .new_image::<RGBA8>(40, 20)
                .unwrap()
                .write_data(page2.as_raw())
                .unwrap();
        }

        let options = default_options(vec![path.to_string_lossy().to_string()]);
        let taken = Mutex::new(HashSet::new());
        let results = convert_test_file(&path, &options, &taken).unwrap();
        assert_eq!(results.len(), 2);
        let names: Vec<String> = results
            .iter()
            .map(|(p, _)| p.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert!(names.contains(&"multi_p1.png".to_string()));
        assert!(names.contains(&"multi_p2.png".to_string()));
        let prev = preview(&path.to_string_lossy(), &options, 512).unwrap();
        assert_eq!((prev.original_width, prev.original_height), (32, 24));
        assert_eq!(prev.output_bytes, results[0].1);

        // Converting multi-page TIFF -> TIFF preserves multi-page container!
        let mut tiff_opts = default_options(vec![]);
        tiff_opts.output_format = "tiff".into();
        let tiff_res = convert_test_file(&path, &tiff_opts, &taken).unwrap();
        assert_eq!(tiff_res.len(), 1);
        let decoded_pages = decode_multipage_tiff(&tiff_res[0].0).unwrap();
        assert_eq!(decoded_pages.len(), 2);
    }

    #[test]
    fn lossy_output_is_indexed_png_within_color_budget() {
        let dir = temp_dir("lossy");
        let input = write_fixture(
            &dir,
            "photo.png",
            &DynamicImage::ImageRgba8(gradient_rgba(96, 96)),
        );

        let mut options = default_options(vec![input.to_string_lossy().to_string()]);
        options.mode = "lossy".into();
        options.colors = 64;
        options.dither = true;

        let taken = Mutex::new(HashSet::new());
        let results = convert_test_file(&input, &options, &taken).unwrap();
        let (output, _) = &results[0];
        let bytes = std::fs::read(output).unwrap();
        let decoder = png::Decoder::new(Cursor::new(&bytes));
        let reader = decoder.read_info().unwrap();
        let (color_type, _depth) = reader.output_color_type();
        assert_eq!(color_type, png::ColorType::Indexed);
        let info = reader.info();
        let palette_len = info.palette.as_deref().unwrap_or(&[]).len() / 3;
        assert!(palette_len <= 64, "palette {palette_len} > 64");

        let optimized = optimize_png(&bytes, 2).unwrap();
        let (color_type, _) = png::Decoder::new(Cursor::new(&optimized))
            .read_info()
            .unwrap()
            .output_color_type();
        assert_eq!(color_type, png::ColorType::Indexed);
    }

    #[test]
    fn output_modes_place_files_correctly() {
        let dir = temp_dir("output_modes");
        let input = write_fixture(
            &dir,
            "shot.png",
            &DynamicImage::ImageRgba8(gradient_rgba(32, 32)),
        );

        let mut options = default_options(vec![]);
        options.output_mode = "alongside".into();
        let taken = Mutex::new(HashSet::new());
        let results = convert_test_file(&input, &options, &taken).unwrap();
        assert_eq!(results[0].0.parent(), Some(dir.as_path()));
        assert!(input.exists(), "source must never be overwritten");

        options.output_mode = "subfolder".into();
        let results = convert_test_file(&input, &options, &taken).unwrap();
        assert!(
            results[0]
                .0
                .parent()
                .unwrap()
                .file_name()
                .unwrap()
                == "PNG_output_20250101_000000"
        );
    }

    #[test]
    fn png_recompression_never_overwrites_source() {
        let dir = temp_dir("recompress");
        let input = write_fixture(
            &dir,
            "same.png",
            &DynamicImage::ImageRgba8(gradient_rgba(32, 32)),
        );
        let original = std::fs::read(&input).unwrap();

        let options = default_options(vec![]);
        let taken = Mutex::new(HashSet::new());
        let results = convert_test_file(&input, &options, &taken).unwrap();
        assert_ne!(results[0].0, input);
        assert_eq!(std::fs::read(&input).unwrap(), original);
    }

    #[test]
    fn collect_files_filters_extensions_recursively() {
        let dir = temp_dir("collect");
        let sub = dir.join("nested");
        std::fs::create_dir_all(&sub).unwrap();
        let img = DynamicImage::ImageRgba8(gradient_rgba(8, 8));
        img.save(dir.join("one.png")).unwrap();
        img.save(sub.join("two.tiff")).unwrap();
        std::fs::write(dir.join("ignored.txt"), b"not an image").unwrap();

        let found = collect_files(&[dir.to_string_lossy().to_string()]).unwrap();
        assert_eq!(found.len(), 2);
        assert!(found.iter().any(|p| p.ends_with("one.png")));
        assert!(found.iter().any(|p| p.ends_with("two.tiff")));
    }

    #[test]
    fn civil_from_days_matches_known_dates() {
        assert_eq!(civil_from_days(0), (1970i64, 1u32, 1u32));
        assert_eq!(civil_from_days(19_723), (2024i64, 1u32, 1u32));
    }

    #[test]
    fn oxipng_reduces_or_keeps_size() {
        let dir = temp_dir("oxipng");
        let input = write_fixture(
            &dir,
            "big.png",
            &DynamicImage::ImageRgba8(gradient_rgba(256, 256)),
        );
        let raw = std::fs::read(&input).unwrap();
        let optimized = optimize_png(&raw, 4).unwrap();
        assert!(optimized.len() <= raw.len());
    }
}
