//! Text and logo watermarking with 9-grid + tiled placement, custom hex colors,
//! and arbitrary rotation angle.

use std::path::{Path, PathBuf};

use ab_glyph::FontArc;
use image::{ImageReader, RgbaImage};
use mynx_contracts::image::WatermarkOptions;

use crate::transform::parse_hex_color;

pub fn apply_watermark(
    img: &mut RgbaImage,
    wm: &WatermarkOptions,
    stem: &str,
    font: Option<&FontArc>,
    logo: Option<&RgbaImage>,
) {
    if wm.kind == "image" {
        if let Some(logo) = logo {
            apply_logo_watermark(img, logo, wm);
        }
        return;
    }
    let Some(font) = font else { return };
    let text = match wm.content.as_deref() {
        Some(content) if !content.trim().is_empty() && content != "{filename}" => {
            content.to_string()
        }
        _ => stem.to_string(),
    };
    apply_text_watermark(img, &text, wm, font);
}

fn apply_text_watermark(img: &mut RgbaImage, text: &str, wm: &WatermarkOptions, font: &FontArc) {
    let (width, height) = (img.width(), img.height());
    if width == 0 || height == 0 {
        return;
    }
    let font_size = wm.font_size.max(8);
    let scale = ab_glyph::PxScale::from(font_size as f32);
    let (tw, th) = imageproc::drawing::text_size(scale, font, text);
    if tw == 0 || th == 0 {
        return;
    }
    let alpha = ((wm.opacity.clamp(0.05, 1.0)) * 255.0).round() as u8;
    let [r, g, b] = parse_hex_color(Some(&wm.color), [255, 255, 255]);
    let color = image::Rgba([r, g, b, alpha]);

    let bold_offset = if wm.bold {
        ((font_size as f32 * 0.03).round() as u32).clamp(1, 3)
    } else {
        0
    };
    let (bg_alpha, bg_rgb): (u8, [u8; 3]) = match wm.background.as_str() {
        "opaque" => (235, [30, 30, 30]),
        "semi" => (160, [40, 40, 40]),
        "light" => (90, [50, 50, 50]),
        _ => (0, [0, 0, 0]),
    };

    let pad_x = if bg_alpha > 0 { (font_size / 5).max(8) } else { 2 };
    let pad_y = if bg_alpha > 0 { (font_size / 8).max(6) } else { 2 };
    let stamp_w = (tw + bold_offset + pad_x * 2).max(1);
    let stamp_h = (th + bold_offset + pad_y * 2).max(1);

    let mut stamp = RgbaImage::new(stamp_w, stamp_h);
    if bg_alpha > 0 {
        for px in stamp.pixels_mut() {
            *px = image::Rgba([bg_rgb[0], bg_rgb[1], bg_rgb[2], bg_alpha]);
        }
    }
    for dx in 0..=bold_offset {
        for dy in 0..=bold_offset {
            imageproc::drawing::draw_text_mut(
                &mut stamp,
                color,
                (pad_x + dx) as i32,
                (pad_y + dy) as i32,
                scale,
                font,
                text,
            );
        }
    }

    let rotated = if wm.angle.abs() >= 0.5 {
        rotate_rgba(&stamp, wm.angle)
    } else {
        stamp
    };

    place_stamp(img, &rotated, wm);
}

fn apply_logo_watermark(img: &mut RgbaImage, logo: &RgbaImage, wm: &WatermarkOptions) {
    let (width, height) = (img.width(), img.height());
    if width == 0 || height == 0 {
        return;
    }
    let fraction = wm.scale.clamp(0.02, 1.0);
    let target_w = ((width.min(height) as f64 * fraction) as u32).max(8);
    let aspect = logo.height().max(1) as f64 / logo.width().max(1) as f64;
    let target_h = ((target_w as f64 * aspect) as u32).max(8);
    let scaled = image::imageops::resize(
        logo,
        target_w,
        target_h,
        image::imageops::FilterType::Triangle,
    );
    let rotated = if wm.angle.abs() >= 0.5 {
        rotate_rgba(&scaled, wm.angle)
    } else {
        scaled
    };
    place_stamp(img, &rotated, wm);
}

fn place_stamp(img: &mut RgbaImage, stamp: &RgbaImage, wm: &WatermarkOptions) {
    let (width, height) = (img.width(), img.height());
    let (sw, sh) = (stamp.width() as i32, stamp.height() as i32);
    let margin = ((width.min(height) as f32 * 0.05).round() as i32).clamp(12, 160);
    let extra_gap = wm.tile_gap.unwrap_or(0).min(2000) as i32;

    if wm.position == "tile" {
        let step_x = (sw + margin * 2 + extra_gap).max(16);
        let step_y = (sh + margin * 2 + extra_gap).max(16);
        let mut y = margin;
        let mut drew_any = false;
        while y < height as i32 {
            let mut x = margin;
            while x < width as i32 {
                blend_stamp(img, stamp, x, y);
                drew_any = true;
                x += step_x;
            }
            y += step_y;
        }
        if !drew_any {
            blend_stamp(img, stamp, margin, margin);
        }
    } else {
        let (x, y) = anchor_for(&wm.position, width, height, sw, sh, margin);
        blend_stamp(img, stamp, x, y);
    }
}

fn blend_stamp(dst_img: &mut RgbaImage, stamp: &RgbaImage, ox: i32, oy: i32) {
    let (width, height) = (dst_img.width() as i32, dst_img.height() as i32);
    let (sw, sh) = (stamp.width(), stamp.height());
    for row in 0..sh {
        let py = oy + row as i32;
        if py < 0 {
            continue;
        }
        if py >= height {
            break;
        }
        for col in 0..sw {
            let px = ox + col as i32;
            if px < 0 {
                continue;
            }
            if px >= width {
                break;
            }
            let src = stamp.get_pixel(col, row).0;
            if src[3] == 0 {
                continue;
            }
            let dst = dst_img.get_pixel_mut(px as u32, py as u32);
            let a = src[3] as f64 / 255.0;
            for (c, s) in src.iter().take(3).enumerate() {
                dst.0[c] = ((*s as f64) * a + (dst.0[c] as f64) * (1.0 - a)).round() as u8;
            }
            dst.0[3] = ((src[3] as f64) + (dst.0[3] as f64) * (1.0 - a))
                .round()
                .clamp(0.0, 255.0) as u8;
        }
    }
}

/// Bilinear rotation around center onto an expanded bounding-box RGBA canvas.
fn rotate_rgba(src: &RgbaImage, degrees: f64) -> RgbaImage {
    let (sw, sh) = (src.width(), src.height());
    if sw == 0 || sh == 0 {
        return src.clone();
    }
    let rad = degrees.to_radians();
    let cos_t = rad.cos();
    let sin_t = rad.sin();
    let new_w = ((sw as f64 * cos_t.abs()) + (sh as f64 * sin_t.abs()))
        .ceil()
        .max(1.0) as u32;
    let new_h = ((sw as f64 * sin_t.abs()) + (sh as f64 * cos_t.abs()))
        .ceil()
        .max(1.0) as u32;

    let scx = (sw as f64 - 1.0) * 0.5;
    let scy = (sh as f64 - 1.0) * 0.5;
    let dcx = (new_w as f64 - 1.0) * 0.5;
    let dcy = (new_h as f64 - 1.0) * 0.5;

    let mut out = RgbaImage::new(new_w, new_h);
    for dy in 0..new_h {
        let ry = dy as f64 - dcy;
        for dx in 0..new_w {
            let rx = dx as f64 - dcx;
            // Inverse rotation from destination back to source coordinates.
            let sx = rx * cos_t + ry * sin_t + scx;
            let sy = -rx * sin_t + ry * cos_t + scy;
            if sx < -0.5 || sy < -0.5 || sx > sw as f64 - 0.5 || sy > sh as f64 - 0.5 {
                continue;
            }
            let x0 = sx.floor() as i32;
            let y0 = sy.floor() as i32;
            let fx = sx - x0 as f64;
            let fy = sy - y0 as f64;

            let sample = |x: i32, y: i32| -> [f64; 4] {
                if x < 0 || y < 0 || x >= sw as i32 || y >= sh as i32 {
                    [0.0, 0.0, 0.0, 0.0]
                } else {
                    let p = src.get_pixel(x as u32, y as u32).0;
                    // Premultiply alpha before bilinear interpolation to avoid dark fringes.
                    let a = p[3] as f64 / 255.0;
                    [p[0] as f64 * a, p[1] as f64 * a, p[2] as f64 * a, p[3] as f64]
                }
            };

            let p00 = sample(x0, y0);
            let p10 = sample(x0 + 1, y0);
            let p01 = sample(x0, y0 + 1);
            let p11 = sample(x0 + 1, y0 + 1);

            let mut acc = [0.0f64; 4];
            for c in 0..4 {
                let top = p00[c] * (1.0 - fx) + p10[c] * fx;
                let bot = p01[c] * (1.0 - fx) + p11[c] * fx;
                acc[c] = top * (1.0 - fy) + bot * fy;
            }
            let alpha = acc[3].round().clamp(0.0, 255.0);
            if alpha <= 0.0 {
                continue;
            }
            let inv_a = 255.0 / acc[3].max(1e-6);
            out.put_pixel(
                dx,
                dy,
                image::Rgba([
                    (acc[0] * inv_a).round().clamp(0.0, 255.0) as u8,
                    (acc[1] * inv_a).round().clamp(0.0, 255.0) as u8,
                    (acc[2] * inv_a).round().clamp(0.0, 255.0) as u8,
                    alpha as u8,
                ]),
            );
        }
    }
    out
}

fn anchor_for(position: &str, width: u32, height: u32, tw: i32, th: i32, margin: i32) -> (i32, i32) {
    let w = width as i32;
    let h = height as i32;
    match position {
        "top-left" => (margin, margin),
        "top-center" => ((w - tw) / 2, margin),
        "top-right" => (w - tw - margin, margin),
        "center-left" => (margin, (h - th) / 2),
        "center" => ((w - tw) / 2, (h - th) / 2),
        "center-right" => (w - tw - margin, (h - th) / 2),
        "bottom-left" => (margin, h - th - margin),
        "bottom-center" => ((w - tw) / 2, h - th - margin),
        _ => (w - tw - margin, h - th - margin),
    }
}

pub fn load_watermark_logo(path: &str) -> Option<RgbaImage> {
    let path = Path::new(path);
    let reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let img = reader.decode().ok()?;
    Some(img.to_rgba8())
}

pub fn apply_logo_opacity(mut logo: RgbaImage, opacity: f64) -> RgbaImage {
    let factor = opacity.clamp(0.05, 1.0);
    for px in logo.pixels_mut() {
        px.0[3] = ((px.0[3] as f64) * factor).round() as u8;
    }
    logo
}

pub fn load_watermark_font(name: &str) -> Option<FontArc> {
    font_file_candidates(name)
        .iter()
        .find_map(|candidate| read_font(candidate).ok())
}

fn read_font(path: &Path) -> Result<FontArc, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    FontArc::try_from_vec(bytes).map_err(|e| e.to_string())
}

fn font_file_candidates(name: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let cjk_default = matches!(name, "" | "default");

    #[cfg(windows)]
    if let Ok(windir) = std::env::var("WINDIR") {
        let fonts = PathBuf::from(windir).join("Fonts");
        match name {
            "微软雅黑" | "Microsoft YaHei" => {
                out.extend(["msyh.ttc", "msyh.ttf", "simhei.ttf"].map(|f| fonts.join(f)));
            }
            "黑体" | "SimHei" => out.push(fonts.join("simhei.ttf")),
            "宋体" | "SimSun" => out.push(fonts.join("simsun.ttc")),
            "Arial" => out.extend(["arial.ttf", "arialbd.ttf"].map(|f| fonts.join(f))),
            "Calibri" => out.extend(["calibri.ttf", "calibrib.ttf"].map(|f| fonts.join(f))),
            "Times New Roman" => out.extend(["times.ttf", "timesbd.ttf"].map(|f| fonts.join(f))),
            _ if cjk_default => {
                out.extend(["msyh.ttc", "msyh.ttf", "simhei.ttf"].map(|f| fonts.join(f)));
            }
            _ => {}
        }
    }

    #[cfg(target_os = "macos")]
    {
        let dirs = [
            "/System/Library/Fonts",
            "/System/Library/Fonts/Supplemental",
            "/Library/Fonts",
        ];
        for dir in dirs {
            let dir = PathBuf::from(dir);
            match name {
                "Arial" => out.push(dir.join("Arial.ttf")),
                "Calibri" => out.push(dir.join("Calibri.ttf")),
                "Times New Roman" => out.push(dir.join("Times New Roman.ttf")),
                _ if name.contains("宋") => out.push(dir.join("Songti.ttc")),
                _ if cjk_default || name.contains("雅黑") || name.contains("黑") => {
                    out.push(dir.join("PingFang.ttc"));
                }
                _ => {}
            }
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dirs = [
            "/usr/share/fonts",
            "/usr/local/share/fonts",
            "/opt/homebrew/share/fonts",
        ];
        for dir in dirs {
            let dir = PathBuf::from(dir);
            if name.contains("宋") {
                out.push(dir.join("opentype/noto/NotoSerifCJK-Regular.ttc"));
            }
            if cjk_default || name.contains("雅黑") || name.contains("黑") {
                out.push(dir.join("opentype/noto/NotoSansCJK-Regular.ttc"));
                out.push(dir.join("truetype/wqy/wqy-microhei.ttc"));
            }
            if matches!(name, "Arial" | "Calibri" | "Times New Roman") || out.is_empty() {
                out.push(dir.join("truetype/dejavu/DejaVuSans.ttf"));
            }
        }
    }

    out
}
