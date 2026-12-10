//! Multi-format encoders and OS-native HEIC/HEIF/AVIF decoders.

use std::io::{BufWriter, Cursor};
use std::path::Path;

use image::{
    codecs::{
        ico::{IcoEncoder, IcoFrame},
        jpeg::JpegEncoder,
        webp::WebPEncoder,
    },
    imageops::FilterType,
    DynamicImage, ExtendedColorType, ImageFormat, RgbaImage,
};
use mynx_contracts::image::ConvertOptions;
use rgb::FromSlice as _;

use crate::dpi::{inject_jpeg_dpi, inject_png_dpi};
use crate::pdf::encode_pdf;
use crate::transform::{flatten_rgba_to_rgb, parse_hex_color};

const OXIPNG_MAX_PRESET: u8 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetFormat {
    Png,
    Jpeg,
    Webp,
    Avif,
    Tiff,
    Ico,
    Bmp,
    Gif,
    Qoi,
    Pdf,
}

impl TargetFormat {
    pub fn resolve(requested: &str, input_path: &Path) -> Self {
        match requested.trim().to_ascii_lowercase().as_str() {
            "" | "png" => Self::Png,
            "jpg" | "jpeg" => Self::Jpeg,
            "webp" => Self::Webp,
            "avif" => Self::Avif,
            "tif" | "tiff" => Self::Tiff,
            "ico" => Self::Ico,
            "bmp" => Self::Bmp,
            "gif" => Self::Gif,
            "qoi" => Self::Qoi,
            "pdf" => Self::Pdf,
            "original" => {
                let ext = input_path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_ascii_lowercase())
                    .unwrap_or_default();
                match ext.as_str() {
                    "jpg" | "jpeg" | "jfif" => Self::Jpeg,
                    "webp" => Self::Webp,
                    "avif" => Self::Avif,
                    "tif" | "tiff" => Self::Tiff,
                    "ico" => Self::Ico,
                    "bmp" => Self::Bmp,
                    "gif" => Self::Gif,
                    "qoi" => Self::Qoi,
                    _ => Self::Png,
                }
            }
            _ => Self::Png,
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Avif => "avif",
            Self::Tiff => "tif",
            Self::Ico => "ico",
            Self::Bmp => "bmp",
            Self::Gif => "gif",
            Self::Qoi => "qoi",
            Self::Pdf => "pdf",
        }
    }

    pub fn folder_prefix(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPG",
            Self::Webp => "WEBP",
            Self::Avif => "AVIF",
            Self::Tiff => "TIFF",
            Self::Ico => "ICO",
            Self::Bmp => "BMP",
            Self::Gif => "GIF",
            Self::Qoi => "QOI",
            Self::Pdf => "PDF",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Webp => "webp",
            Self::Avif => "avif",
            Self::Tiff => "tiff",
            Self::Ico => "ico",
            Self::Bmp => "bmp",
            Self::Gif => "gif",
            Self::Qoi => "qoi",
            Self::Pdf => "pdf",
        }
    }
}

pub enum PageBuffer {
    Rgba(RgbaImage),
    Native(DynamicImage),
}

impl PageBuffer {
    pub fn dimensions(&self) -> (u32, u32) {
        match self {
            Self::Rgba(img) => (img.width(), img.height()),
            Self::Native(img) => (img.width(), img.height()),
        }
    }

    pub fn into_rgba8(self) -> RgbaImage {
        match self {
            Self::Rgba(img) => img,
            Self::Native(img) => img.into_rgba8(),
        }
    }

    pub fn to_rgba8(&self) -> RgbaImage {
        match self {
            Self::Rgba(img) => img.clone(),
            Self::Native(img) => img.to_rgba8(),
        }
    }
}

pub fn encode_single_page(
    page: PageBuffer,
    format: TargetFormat,
    options: &ConvertOptions,
) -> Result<Vec<u8>, String> {
    let bg_rgb = parse_hex_color(options.background_color.as_deref(), [255, 255, 255]);
    let quality = if options.quality == 0 {
        85
    } else {
        options.quality.clamp(1, 100)
    };
    let dpi = options.dpi.filter(|&d| d > 0);

    match format {
        TargetFormat::Png => {
            let raw = match page {
                PageBuffer::Native(img) => encode_png_lossless_native(&img)?,
                PageBuffer::Rgba(rgba) => {
                    if options.mode == "lossy" {
                        encode_png_lossy_indexed(rgba, options.colors, options.dither)?
                    } else {
                        encode_png_rgba(rgba)?
                    }
                }
            };
            let optimized = optimize_png(&raw, oxipng_preset(options))?;
            Ok(match dpi {
                Some(d) => inject_png_dpi(&optimized, d),
                None => optimized,
            })
        }
        TargetFormat::Jpeg => {
            let rgba = page.into_rgba8();
            let rgb = flatten_rgba_to_rgb(&rgba, bg_rgb);
            let mut out = Vec::new();
            let mut enc = JpegEncoder::new_with_quality(&mut out, quality);
            enc.encode(rgb.as_raw(), rgb.width(), rgb.height(), ExtendedColorType::Rgb8)
                .map_err(|e| format!("JPEG 编码失败: {e}"))?;
            Ok(match dpi {
                Some(d) => inject_jpeg_dpi(&out, d),
                None => out,
            })
        }
        TargetFormat::Webp => {
            let rgba = page.into_rgba8();
            let (w, h) = (rgba.width(), rgba.height());
            if options.mode == "lossless" {
                let mut out = Vec::new();
                WebPEncoder::new_lossless(&mut out)
                    .encode(rgba.as_raw(), w, h, ExtendedColorType::Rgba8)
                    .map_err(|e| format!("WebP 无损编码失败: {e}"))?;
                Ok(out)
            } else {
                let mem = webp::Encoder::from_rgba(rgba.as_raw(), w, h).encode(quality as f32);
                Ok(mem.to_vec())
            }
        }
        TargetFormat::Avif => {
            let rgba = page.into_rgba8();
            let (w, h) = (rgba.width() as usize, rgba.height() as usize);
            let speed = if options.avif_speed == 0 {
                6
            } else {
                options.avif_speed.clamp(1, 10)
            };
            let pixels = rgba.as_raw().as_rgba();
            let encoded = ravif::Encoder::new()
                .with_quality(quality as f32)
                .with_alpha_quality(quality as f32)
                .with_speed(speed)
                .encode_rgba(ravif::Img::new(pixels, w, h))
                .map_err(|e| format!("AVIF 编码失败: {e}"))?;
            Ok(encoded.avif_file)
        }
        TargetFormat::Tiff => encode_tiff_pages(&[page], options),
        TargetFormat::Ico => encode_ico(page.into_rgba8(), &options.ico_sizes),
        TargetFormat::Bmp => {
            let rgba = page.into_rgba8();
            let rgb = flatten_rgba_to_rgb(&rgba, bg_rgb);
            let mut out = Vec::new();
            DynamicImage::ImageRgb8(rgb)
                .write_to(&mut Cursor::new(&mut out), ImageFormat::Bmp)
                .map_err(|e| format!("BMP 编码失败: {e}"))?;
            Ok(out)
        }
        TargetFormat::Gif => {
            let rgba = page.into_rgba8();
            let mut out = Vec::new();
            DynamicImage::ImageRgba8(rgba)
                .write_to(&mut Cursor::new(&mut out), ImageFormat::Gif)
                .map_err(|e| format!("GIF 编码失败: {e}"))?;
            Ok(out)
        }
        TargetFormat::Qoi => {
            let rgba = page.into_rgba8();
            let mut out = Vec::new();
            DynamicImage::ImageRgba8(rgba)
                .write_to(&mut Cursor::new(&mut out), ImageFormat::Qoi)
                .map_err(|e| format!("QOI 编码失败: {e}"))?;
            Ok(out)
        }
        TargetFormat::Pdf => {
            let rgba = page.into_rgba8();
            let lossless = options.mode == "lossless";
            encode_pdf(&[rgba], dpi.unwrap_or(150), quality, bg_rgb, lossless)
        }
    }
}

/// Encodes one or more pages into a single or multi-page TIFF container,
/// preserving 16-bit scientific buffers when available and writing DPI tags.
pub fn encode_tiff_pages(pages: &[PageBuffer], options: &ConvertOptions) -> Result<Vec<u8>, String> {
    use tiff::{
        encoder::{
            colortype::{Gray16, Gray8, RGB16, RGB8, RGBA16, RGBA8},
            Compression, DeflateLevel, Rational, TiffEncoder,
        },
        tags::ResolutionUnit,
    };

    let compression = match options.tiff_compression.trim().to_ascii_lowercase().as_str() {
        "none" | "uncompressed" => Compression::Uncompressed,
        "deflate" | "zip" => Compression::Deflate(DeflateLevel::Balanced),
        _ => Compression::Lzw,
    };
    let mut out = Vec::new();
    let mut encoder = TiffEncoder::new(Cursor::new(&mut out))
        .map_err(|e| format!("TIFF 编码器初始化失败: {e}"))?
        .with_compression(compression);
    let dpi = options.dpi.filter(|&d| d > 0);

    macro_rules! write_page {
        ($col:ty, $w:expr, $h:expr, $data:expr) => {{
            let mut img = encoder
                .new_image::<$col>($w, $h)
                .map_err(|e| format!("TIFF 页面创建失败: {e}"))?;
            if let Some(d) = dpi {
                img.resolution(ResolutionUnit::Inch, Rational { n: d, d: 1 });
            }
            img.write_data($data)
                .map_err(|e| format!("TIFF 写入失败: {e}"))?;
        }};
    }

    for page in pages {
        match page {
            PageBuffer::Native(DynamicImage::ImageLuma8(buf)) => {
                write_page!(Gray8, buf.width(), buf.height(), buf.as_raw());
            }
            PageBuffer::Native(DynamicImage::ImageLuma16(buf)) => {
                write_page!(Gray16, buf.width(), buf.height(), buf.as_raw());
            }
            PageBuffer::Native(DynamicImage::ImageRgb8(buf)) => {
                write_page!(RGB8, buf.width(), buf.height(), buf.as_raw());
            }
            PageBuffer::Native(DynamicImage::ImageRgb16(buf)) => {
                write_page!(RGB16, buf.width(), buf.height(), buf.as_raw());
            }
            PageBuffer::Native(DynamicImage::ImageRgba16(buf)) => {
                write_page!(RGBA16, buf.width(), buf.height(), buf.as_raw());
            }
            other => {
                let rgba = other.to_rgba8();
                write_page!(RGBA8, rgba.width(), rgba.height(), rgba.as_raw());
            }
        }
    }

    Ok(out)
}

fn encode_ico(rgba: RgbaImage, requested_sizes: &[u32]) -> Result<Vec<u8>, String> {
    let default_sizes = [16u32, 32, 48, 256];
    let mut sizes: Vec<u32> = if requested_sizes.is_empty() {
        default_sizes.to_vec()
    } else {
        requested_sizes
            .iter()
            .copied()
            .filter(|&s| (1..=256).contains(&s))
            .collect()
    };
    if sizes.is_empty() {
        sizes.push(256);
    }
    sizes.sort_unstable();
    sizes.dedup();

    let src = DynamicImage::ImageRgba8(rgba);
    let mut frames = Vec::with_capacity(sizes.len());
    for size in sizes {
        let resized = src.resize_exact(size, size, FilterType::Lanczos3).into_rgba8();
        let frame = IcoFrame::as_png(resized.as_raw(), size, size, ExtendedColorType::Rgba8)
            .map_err(|e| format!("ICO 帧编码失败: {e}"))?;
        frames.push(frame);
    }

    let mut out = Vec::new();
    IcoEncoder::new(&mut out)
        .encode_images(&frames)
        .map_err(|e| format!("ICO 容器编码失败: {e}"))?;
    Ok(out)
}

fn encode_png_rgba(rgba: RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let writer = BufWriter::new(Cursor::new(&mut out));
    DynamicImage::ImageRgba8(rgba)
        .write_to(writer, ImageFormat::Png)
        .map_err(|e| format!("PNG 编码失败: {e}"))?;
    Ok(out)
}

fn encode_png_lossless_native(img: &DynamicImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let writer = BufWriter::new(Cursor::new(&mut out));
    img.clone()
        .write_to(writer, ImageFormat::Png)
        .map_err(|e| format!("PNG 编码失败: {e}"))?;
    Ok(out)
}

fn encode_png_lossy_indexed(rgba: RgbaImage, colors: u32, dither: bool) -> Result<Vec<u8>, String> {
    let colors = colors.clamp(8, 256) as usize;
    let (width, height) = (rgba.width(), rgba.height());
    let pixels = (width * height) as usize;
    let sample = if pixels > 2_000_000 { 10 } else { 1 };
    let nq = color_quant::NeuQuant::new(sample, colors, rgba.as_raw());

    let work: RgbaImage = if dither {
        let mut work = rgba.clone();
        image::imageops::dither(&mut work, &nq);
        work
    } else {
        rgba
    };

    let mut indices = Vec::with_capacity(pixels);
    for px in work.pixels() {
        indices.push(nq.index_of(&px.0) as u8);
    }

    let cmap = nq.color_map_rgba();
    let mut palette = Vec::with_capacity(colors * 3);
    let mut trns = Vec::with_capacity(colors);
    let mut any_alpha = false;
    for entry in cmap.chunks_exact(4) {
        palette.extend_from_slice(&entry[0..3]);
        trns.push(entry[3]);
        if entry[3] != 255 {
            any_alpha = true;
        }
    }

    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_palette(palette);
    if any_alpha {
        encoder.set_trns(trns);
    }
    encoder.set_compression(png::Compression::Balanced);
    let mut writer = encoder
        .write_header()
        .map_err(|e| format!("PNG 编码失败: {e}"))?;
    writer
        .write_image_data(&indices)
        .map_err(|e| format!("PNG 编码失败: {e}"))?;
    writer.finish().map_err(|e| format!("PNG 编码失败: {e}"))?;
    Ok(out)
}

pub fn oxipng_preset(options: &ConvertOptions) -> u8 {
    let level = options.optimize_level.clamp(1, 3);
    if options.mode == "lossy" {
        match level {
            1 => 1,
            2 => 2,
            _ => 4,
        }
    } else {
        match level {
            1 => 2,
            2 => 4,
            _ => OXIPNG_MAX_PRESET,
        }
    }
}

pub fn optimize_png(bytes: &[u8], preset: u8) -> Result<Vec<u8>, String> {
    let options = oxipng::Options::from_preset(preset);
    match oxipng::optimize_from_memory(bytes, &options) {
        Ok(optimized) => Ok(optimized),
        Err(_) => Ok(bytes.to_vec()),
    }
}

// ------------------------------------------------ OS-native HEIC / HEIF / AVIF decode

/// Decodes HEIC / HEIF / AVIF using OS-native imaging codecs (WIC on Windows,
/// `sips` on macOS, CLI tools on Linux) so zero bulky C++ decoder libraries
/// need to be bundled in the installer.
pub fn decode_os_native_image(path: &Path) -> Result<DynamicImage, String> {
    #[cfg(target_os = "windows")]
    {
        return decode_via_windows_wic(path);
    }
    #[cfg(target_os = "macos")]
    {
        return decode_via_macos_sips(path);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        return decode_via_linux_cli(path);
    }
    #[allow(unreachable_code)]
    Err("当前平台暂不支持解码该图像格式".into())
}

#[cfg(target_os = "windows")]
fn decode_via_windows_wic(path: &Path) -> Result<DynamicImage, String> {
    use std::os::windows::ffi::OsStrExt as _;
    use windows::{
        core::PCWSTR,
        Win32::{
            Foundation::GENERIC_READ,
            Graphics::Imaging::{
                CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICImagingFactory,
                WICConvertBitmapSource, WICDecodeMetadataCacheOnDemand,
            },
            System::Com::{
                CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
            },
        },
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("Windows WIC 初始化失败: {e}"))?;

        let wide: Vec<u16> = path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let decoder = factory
            .CreateDecoderFromFilename(
                PCWSTR(wide.as_ptr()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .map_err(|e| {
                format!(
                    "系统缺少对应解码扩展（请在 Microsoft Store 安装 HEIF / AV1 图像扩展）: {e}"
                )
            })?;

        let frame = decoder
            .GetFrame(0)
            .map_err(|e| format!("读取图像帧失败: {e}"))?;
        let rgba_source = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &frame)
            .map_err(|e| format!("像素格式转换失败: {e}"))?;

        let mut width = 0u32;
        let mut height = 0u32;
        rgba_source
            .GetSize(&mut width, &mut height)
            .map_err(|e| format!("读取图像尺寸失败: {e}"))?;
        if width == 0 || height == 0 {
            return Err("图像尺寸无效".into());
        }

        let stride = width
            .checked_mul(4)
            .ok_or_else(|| "图像宽度溢出".to_string())?;
        let buf_len = (stride as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| "图像缓冲区溢出".to_string())?;
        let mut pixels = vec![0u8; buf_len];
        rgba_source
            .CopyPixels(std::ptr::null(), stride, &mut pixels)
            .map_err(|e| format!("读取像素数据失败: {e}"))?;

        let img = RgbaImage::from_raw(width, height, pixels)
            .ok_or_else(|| "构造 RGBA 图像失败".to_string())?;
        Ok(DynamicImage::ImageRgba8(img))
    }
}

#[cfg(target_os = "macos")]
fn decode_via_macos_sips(path: &Path) -> Result<DynamicImage, String> {
    let tmp = std::env::temp_dir().join(format!(
        "mynx_sips_{}_{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let status = std::process::Command::new("/usr/bin/sips")
        .args(["-s", "format", "png"])
        .arg(path)
        .arg("--out")
        .arg(&tmp)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|e| format!("调用 sips 解码失败: {e}"))?;
    if !status.success() {
        let _ = std::fs::remove_file(&tmp);
        return Err("macOS sips 无法解码该图像文件".into());
    }
    let decoded = image::open(&tmp).map_err(|e| format!("读取转换图像失败: {e}"));
    let _ = std::fs::remove_file(&tmp);
    decoded
}

#[cfg(all(unix, not(target_os = "macos")))]
fn decode_via_linux_cli(path: &Path) -> Result<DynamicImage, String> {
    let tmp = std::env::temp_dir().join(format!(
        "mynx_decode_{}_{}.png",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    let tools: &[(&str, &[&str])] = &[
        ("heif-convert", &[]),
        ("avifdec", &[]),
    ];
    for (bin, _) in tools {
        if let Ok(status) = std::process::Command::new(bin)
            .arg(path)
            .arg(&tmp)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
        {
            if status.success() && tmp.exists() {
                let decoded = image::open(&tmp).map_err(|e| format!("读取图像失败: {e}"));
                let _ = std::fs::remove_file(&tmp);
                return decoded;
            }
        }
    }
    let _ = std::fs::remove_file(&tmp);
    Err("系统未安装 heif-convert / avifdec 解码工具".into())
}

/// Decodes an in-memory encoded output back into a PNG data URL for the live
/// Before/After split preview in the UI.
pub fn render_encoded_for_preview(
    encoded: &[u8],
    format: TargetFormat,
    fallback_rgba: &RgbaImage,
    max_preview_dim: u32,
) -> Result<RgbaImage, String> {
    let decoded_rgba: RgbaImage = match format {
        TargetFormat::Png
        | TargetFormat::Jpeg
        | TargetFormat::Bmp
        | TargetFormat::Gif
        | TargetFormat::Qoi
        | TargetFormat::Ico
        | TargetFormat::Tiff => image::load_from_memory(encoded)
            .map(|img| img.into_rgba8())
            .unwrap_or_else(|_| fallback_rgba.clone()),
        TargetFormat::Webp => webp::Decoder::new(encoded)
            .decode()
            .map(|w| w.to_image().into_rgba8())
            .or_else(|| image::load_from_memory(encoded).ok().map(|i| i.into_rgba8()))
            .unwrap_or_else(|| fallback_rgba.clone()),
        // AVIF and PDF show the exact post-transform/post-watermark raster frame
        // (flattened onto background for PDF) while reporting the real encoded byte count!
        TargetFormat::Avif | TargetFormat::Pdf => fallback_rgba.clone(),
    };

    Ok(cap_preview_dimensions(decoded_rgba, max_preview_dim))
}

pub fn cap_preview_dimensions(rgba: RgbaImage, max_dim: u32) -> RgbaImage {
    let max_dim = max_dim.max(128);
    let (w, h) = (rgba.width(), rgba.height());
    if w <= max_dim && h <= max_dim {
        return rgba;
    }
    DynamicImage::ImageRgba8(rgba)
        .thumbnail(max_dim, max_dim)
        .into_rgba8()
}
