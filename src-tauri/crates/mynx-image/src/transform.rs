//! Batch image geometry, auto-trim, resizing, and color adjustments.

use image::{imageops::FilterType, DynamicImage, GenericImageView, RgbImage, RgbaImage};
use mynx_contracts::image::ImageTransformOptions;

/// Parses `"#RRGGBB"` / `"#RGB"` / `"black"` / `"white"` into an RGB triple (defaults to white).
pub fn parse_hex_color(raw: Option<&str>, default_rgb: [u8; 3]) -> [u8; 3] {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return default_rgb;
    };
    if s.eq_ignore_ascii_case("white") {
        return [255, 255, 255];
    }
    if s.eq_ignore_ascii_case("black") {
        return [0, 0, 0];
    }
    let hex = s.strip_prefix('#').unwrap_or(s);
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok();
            let g = u8::from_str_radix(&hex[2..4], 16).ok();
            let b = u8::from_str_radix(&hex[4..6], 16).ok();
            if let (Some(r), Some(g), Some(b)) = (r, g, b) {
                return [r, g, b];
            }
        }
        3 => {
            let r = u8::from_str_radix(&hex[0..1], 16).ok().map(|v| v * 17);
            let g = u8::from_str_radix(&hex[1..2], 16).ok().map(|v| v * 17);
            let b = u8::from_str_radix(&hex[2..3], 16).ok().map(|v| v * 17);
            if let (Some(r), Some(g), Some(b)) = (r, g, b) {
                return [r, g, b];
            }
        }
        _ => {}
    }
    default_rgb
}

/// Returns true when `opts` performs at least one non-identity transformation.
pub fn has_active_transform(opts: Option<&ImageTransformOptions>) -> bool {
    let Some(t) = opts else {
        return false;
    };
    let resize_active = !t.resize_mode.is_empty() && t.resize_mode != "none";
    resize_active
        || (t.rotate % 360) != 0
        || t.flip_horizontal
        || t.flip_vertical
        || t.auto_trim
        || t.grayscale
        || t.invert
        || t.flatten_alpha
}

/// Composites an `RgbaImage` onto an opaque `RgbImage` over `bg`.
pub fn flatten_rgba_to_rgb(rgba: &RgbaImage, bg: [u8; 3]) -> RgbImage {
    let (w, h) = (rgba.width(), rgba.height());
    let mut out = RgbImage::new(w, h);
    for (dst, src) in out.pixels_mut().zip(rgba.pixels()) {
        let a = src.0[3] as u32;
        if a == 255 {
            *dst = image::Rgb([src.0[0], src.0[1], src.0[2]]);
        } else if a == 0 {
            *dst = image::Rgb(bg);
        } else {
            let inv = 255 - a;
            let r = ((src.0[0] as u32 * a + bg[0] as u32 * inv + 127) / 255) as u8;
            let g = ((src.0[1] as u32 * a + bg[1] as u32 * inv + 127) / 255) as u8;
            let b = ((src.0[2] as u32 * a + bg[2] as u32 * inv + 127) / 255) as u8;
            *dst = image::Rgb([r, g, b]);
        }
    }
    out
}

/// Applies auto-trim, rotation, flip, resizing, grayscale, inversion, and alpha flattening.
pub fn apply_transform(
    mut img: DynamicImage,
    opts: &ImageTransformOptions,
    bg_rgb: [u8; 3],
) -> DynamicImage {
    if opts.auto_trim {
        img = auto_trim_borders(img, opts.trim_tolerance, opts.trim_padding);
    }

    match opts.rotate % 360 {
        90 => img = img.rotate90(),
        180 => img = img.rotate180(),
        270 => img = img.rotate270(),
        _ => {}
    }

    if opts.flip_horizontal {
        img = img.fliph();
    }
    if opts.flip_vertical {
        img = img.flipv();
    }

    img = apply_resize(img, opts);

    if opts.invert {
        img = invert_preserving_alpha(img);
    }

    if opts.grayscale {
        img = grayscale_preserving_alpha(img);
    }

    if opts.flatten_alpha && img.color().has_alpha() {
        let rgba = img.to_rgba8();
        img = DynamicImage::ImageRgb8(flatten_rgba_to_rgb(&rgba, bg_rgb));
    }

    img
}

fn filter_type(name: &str) -> FilterType {
    match name {
        "nearest" => FilterType::Nearest,
        "bilinear" | "triangle" => FilterType::Triangle,
        "catmull-rom" => FilterType::CatmullRom,
        _ => FilterType::Lanczos3,
    }
}

fn apply_resize(img: DynamicImage, opts: &ImageTransformOptions) -> DynamicImage {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return img;
    }
    let filter = filter_type(&opts.resize_filter);
    let mode = opts.resize_mode.as_str();

    match mode {
        "" | "none" => img,
        "percent" => {
            let pct = opts.resize_percent.unwrap_or(100.0).clamp(1.0, 1000.0);
            if (pct - 100.0).abs() < f64::EPSILON || (opts.no_upscale && pct > 100.0) {
                return img;
            }
            let nw = ((w as f64 * pct / 100.0).round() as u32).clamp(1, 32_768);
            let nh = ((h as f64 * pct / 100.0).round() as u32).clamp(1, 32_768);
            fast_resize(img, nw, nh, filter)
        }
        "longest" => {
            let Some(limit) = opts.resize_width.or(opts.resize_height).filter(|&v| v > 0) else {
                return img;
            };
            let longest = w.max(h);
            if opts.no_upscale && longest <= limit {
                return img;
            }
            let scale = limit as f64 / longest as f64;
            let nw = ((w as f64 * scale).round() as u32).max(1);
            let nh = ((h as f64 * scale).round() as u32).max(1);
            fast_resize(img, nw, nh, filter)
        }
        "width" => {
            let Some(tw) = opts.resize_width.filter(|&v| v > 0) else {
                return img;
            };
            if opts.no_upscale && w <= tw {
                return img;
            }
            let scale = tw as f64 / w as f64;
            let nh = ((h as f64 * scale).round() as u32).max(1);
            fast_resize(img, tw, nh, filter)
        }
        "height" => {
            let Some(th) = opts.resize_height.filter(|&v| v > 0) else {
                return img;
            };
            if opts.no_upscale && h <= th {
                return img;
            }
            let scale = th as f64 / h as f64;
            let nw = ((w as f64 * scale).round() as u32).max(1);
            fast_resize(img, nw, th, filter)
        }
        "fit" => {
            let (Some(tw), Some(th)) = (
                opts.resize_width.filter(|&v| v > 0),
                opts.resize_height.filter(|&v| v > 0),
            ) else {
                return img;
            };
            let scale = (tw as f64 / w as f64).min(th as f64 / h as f64);
            if opts.no_upscale && scale >= 1.0 {
                return img;
            }
            let nw = ((w as f64 * scale).round() as u32).max(1);
            let nh = ((h as f64 * scale).round() as u32).max(1);
            fast_resize(img, nw, nh, filter)
        }
        "fill" => {
            let (Some(tw), Some(th)) = (
                opts.resize_width.filter(|&v| v > 0),
                opts.resize_height.filter(|&v| v > 0),
            ) else {
                return img;
            };
            // Center-crop to target aspect ratio first.
            let target_ratio = tw as f64 / th as f64;
            let src_ratio = w as f64 / h as f64;
            let (cw, ch) = if src_ratio > target_ratio {
                (((h as f64 * target_ratio).round() as u32).clamp(1, w), h)
            } else {
                (w, ((w as f64 / target_ratio).round() as u32).clamp(1, h))
            };
            let cx = (w - cw) / 2;
            let cy = (h - ch) / 2;
            let cropped = img.crop_imm(cx, cy, cw, ch);
            if opts.no_upscale && (cw <= tw || ch <= th) {
                return cropped;
            }
            fast_resize(cropped, tw, th, filter)
        }
        "exact" => {
            let tw = opts.resize_width.filter(|&v| v > 0).unwrap_or(w);
            let th = opts.resize_height.filter(|&v| v > 0).unwrap_or(h);
            let fw = if opts.no_upscale { tw.min(w) } else { tw };
            let fh = if opts.no_upscale { th.min(h) } else { th };
            if fw == w && fh == h {
                return img;
            }
            fast_resize(img, fw, fh, filter)
        }
        _ => img,
    }
}

/// Uses SIMD `fast_image_resize` for standard 8-bit RGB/RGBA buffers and falls
/// back to `DynamicImage::resize_exact` for 16-bit / grayscale buffers so native
/// bit depth is preserved.
fn fast_resize(img: DynamicImage, nw: u32, nh: u32, filter: FilterType) -> DynamicImage {
    use fast_image_resize::{images::Image, FilterType as FirFilter, ResizeAlg, ResizeOptions, Resizer};

    let fir_alg = match filter {
        FilterType::Nearest => ResizeAlg::Nearest,
        FilterType::Triangle => ResizeAlg::Convolution(FirFilter::Bilinear),
        FilterType::CatmullRom => ResizeAlg::Convolution(FirFilter::CatmullRom),
        _ => ResizeAlg::Convolution(FirFilter::Lanczos3),
    };
    let options = ResizeOptions::new().resize_alg(fir_alg);
    let mut resizer = Resizer::new();

    match img {
        DynamicImage::ImageRgba8(src_rgba) => {
            let (sw, sh) = (src_rgba.width(), src_rgba.height());
            if let Ok(src) =
                Image::from_vec_u8(sw, sh, src_rgba.into_raw(), fast_image_resize::PixelType::U8x4)
            {
                let mut dst = Image::new(nw, nh, fast_image_resize::PixelType::U8x4);
                if resizer.resize(&src, &mut dst, &options).is_ok() {
                    if let Some(buf) = RgbaImage::from_raw(nw, nh, dst.into_vec()) {
                        return DynamicImage::ImageRgba8(buf);
                    }
                }
            }
            DynamicImage::ImageRgba8(RgbaImage::new(nw, nh))
        }
        DynamicImage::ImageRgb8(src_rgb) => {
            let (sw, sh) = (src_rgb.width(), src_rgb.height());
            if let Ok(src) =
                Image::from_vec_u8(sw, sh, src_rgb.into_raw(), fast_image_resize::PixelType::U8x3)
            {
                let mut dst = Image::new(nw, nh, fast_image_resize::PixelType::U8x3);
                if resizer.resize(&src, &mut dst, &options).is_ok() {
                    if let Some(buf) = RgbImage::from_raw(nw, nh, dst.into_vec()) {
                        return DynamicImage::ImageRgb8(buf);
                    }
                }
            }
            DynamicImage::ImageRgb8(RgbImage::new(nw, nh))
        }
        other => other.resize_exact(nw, nh, filter),
    }
}

fn auto_trim_borders(img: DynamicImage, tolerance: u8, padding: u32) -> DynamicImage {
    let (w, h) = img.dimensions();
    if w <= 2 || h <= 2 {
        return img;
    }
    let rgba = img.to_rgba8();
    let ref_px = rgba.get_pixel(0, 0).0;
    let tol = tolerance.min(128) as i16;

    let matches_border = |px: [u8; 4]| -> bool {
        if ref_px[3] <= tol as u8 && px[3] <= tol as u8 {
            return true;
        }
        (px[0] as i16 - ref_px[0] as i16).abs() <= tol
            && (px[1] as i16 - ref_px[1] as i16).abs() <= tol
            && (px[2] as i16 - ref_px[2] as i16).abs() <= tol
            && (px[3] as i16 - ref_px[3] as i16).abs() <= tol
    };

    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;

    for y in 0..h {
        for x in 0..w {
            if !matches_border(rgba.get_pixel(x, y).0) {
                if x < min_x {
                    min_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if x > max_x {
                    max_x = x;
                }
                if y > max_y {
                    max_y = y;
                }
            }
        }
    }

    // Entire image matched the background — leave untouched rather than collapsing to 1x1.
    if min_x > max_x || min_y > max_y {
        return img;
    }

    let x0 = min_x.saturating_sub(padding);
    let y0 = min_y.saturating_sub(padding);
    let x1 = (max_x + 1 + padding).min(w);
    let y1 = (max_y + 1 + padding).min(h);
    let cw = (x1 - x0).max(1);
    let ch = (y1 - y0).max(1);

    if cw == w && ch == h {
        return img;
    }
    img.crop_imm(x0, y0, cw, ch)
}

fn invert_preserving_alpha(img: DynamicImage) -> DynamicImage {
    if img.color().has_alpha() {
        let mut rgba = img.to_rgba8();
        for px in rgba.pixels_mut() {
            px.0[0] = 255 - px.0[0];
            px.0[1] = 255 - px.0[1];
            px.0[2] = 255 - px.0[2];
        }
        DynamicImage::ImageRgba8(rgba)
    } else {
        let mut copy = img;
        copy.invert();
        copy
    }
}

fn grayscale_preserving_alpha(img: DynamicImage) -> DynamicImage {
    match img {
        DynamicImage::ImageLuma8(_) | DynamicImage::ImageLuma16(_) | DynamicImage::ImageLumaA8(_) | DynamicImage::ImageLumaA16(_) => img,
        DynamicImage::ImageRgb16(_) => DynamicImage::ImageLuma16(img.to_luma16()),
        other if other.color().has_alpha() => DynamicImage::ImageLumaA8(other.to_luma_alpha8()),
        other => DynamicImage::ImageLuma8(other.to_luma8()),
    }
}
