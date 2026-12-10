//! Lightweight pure-Rust PDF 1.4 encoder for single or multi-page image export.
//!
//! Uses JPEG (`/DCTDecode`) in lossy mode and zlib-compressed RGB (`/FlateDecode`
//! via `png`/standard deflate) in lossless mode, sizing each page according to
//! the requested physical DPI (`points = pixels * 72 / dpi`).

use std::io::Write as _;

use image::{codecs::jpeg::JpegEncoder, RgbaImage};

use crate::transform::flatten_rgba_to_rgb;

pub fn encode_pdf(
    pages: &[RgbaImage],
    dpi: u32,
    quality: u8,
    bg_rgb: [u8; 3],
    lossless: bool,
) -> Result<Vec<u8>, String> {
    if pages.is_empty() {
        return Err("没有可写入 PDF 的图像页".into());
    }
    let effective_dpi = dpi.max(36) as f64;
    let quality = if quality == 0 { 85 } else { quality.clamp(1, 100) };

    // PDF object layout:
    // 1: Catalog
    // 2: Pages
    // For each page i (0..n):
    //   3 + i*3: Page
    //   4 + i*3: Content stream
    //   5 + i*3: Image XObject
    let mut out: Vec<u8> = Vec::with_capacity(64 * 1024);
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let total_objs = 2 + pages.len() * 3;
    let mut offsets = vec![0usize; total_objs + 1];

    // Object 1: Catalog
    offsets[1] = out.len();
    out.extend_from_slice(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

    // Reserve Object 2 (Pages) — written after collecting kids, or write directly now!
    offsets[2] = out.len();
    write!(out, "2 0 obj\n<< /Type /Pages /Count {} /Kids [", pages.len())
        .map_err(|e| e.to_string())?;
    for i in 0..pages.len() {
        let page_obj = 3 + i * 3;
        write!(out, " {page_obj} 0 R").map_err(|e| e.to_string())?;
    }
    out.extend_from_slice(b" ] >>\nendobj\n");

    for (i, rgba) in pages.iter().enumerate() {
        let w = rgba.width().max(1);
        let h = rgba.height().max(1);
        let pt_w = (w as f64) * 72.0 / effective_dpi;
        let pt_h = (h as f64) * 72.0 / effective_dpi;

        let rgb = flatten_rgba_to_rgb(rgba, bg_rgb);
        let (filter, stream_bytes) = if lossless {
            let compressed = zlib_compress(rgb.as_raw());
            ("/FlateDecode", compressed)
        } else {
            let mut jpg = Vec::new();
            let mut enc = JpegEncoder::new_with_quality(&mut jpg, quality);
            enc.encode(rgb.as_raw(), w, h, image::ExtendedColorType::Rgb8)
                .map_err(|e| format!("PDF JPEG 流编码失败: {e}"))?;
            ("/DCTDecode", jpg)
        };

        let page_obj = 3 + i * 3;
        let content_obj = 4 + i * 3;
        let img_obj = 5 + i * 3;

        // Page object
        offsets[page_obj] = out.len();
        write!(
            out,
            "{page_obj} 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pt_w:.3} {pt_h:.3}] /Resources << /XObject << /Im0 {img_obj} 0 R >> >> /Contents {content_obj} 0 R >>\nendobj\n"
        )
        .map_err(|e| e.to_string())?;

        // Content stream
        let content = format!("q\n{pt_w:.3} 0 0 {pt_h:.3} 0 0 cm\n/Im0 Do\nQ\n");
        offsets[content_obj] = out.len();
        write!(
            out,
            "{content_obj} 0 obj\n<< /Length {} >>\nstream\n",
            content.len()
        )
        .map_err(|e| e.to_string())?;
        out.extend_from_slice(content.as_bytes());
        out.extend_from_slice(b"\nendstream\nendobj\n");

        // Image XObject
        offsets[img_obj] = out.len();
        write!(
            out,
            "{img_obj} 0 obj\n<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter {filter} /Length {} >>\nstream\n",
            stream_bytes.len()
        )
        .map_err(|e| e.to_string())?;
        out.extend_from_slice(&stream_bytes);
        out.extend_from_slice(b"\nendstream\nendobj\n");
    }

    let xref_offset = out.len();
    write!(out, "xref\n0 {}\n0000000000 65535 f \n", total_objs + 1)
        .map_err(|e| e.to_string())?;
    for offset in offsets.iter().skip(1) {
        write!(out, "{offset:010} 00000 n \n").map_err(|e| e.to_string())?;
    }
    write!(
        out,
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
        total_objs + 1
    )
    .map_err(|e| e.to_string())?;

    Ok(out)
}

/// Minimal RFC 1950 zlib wrapper around uncompressed/deflate blocks via `flate2`/`miniz_oxide`
/// (we use `flate2` or `miniz_oxide` — see Cargo.toml).
fn zlib_compress(data: &[u8]) -> Vec<u8> {
    miniz_oxide::deflate::compress_to_vec_zlib(data, 6)
}
