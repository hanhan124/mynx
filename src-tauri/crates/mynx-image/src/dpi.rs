//! Physical resolution (DPI) injectors for PNG (`pHYs`) and JPEG (JFIF `APP0`).
//! TIFF and PDF encoders embed DPI directly during stream construction.

/// Injects or replaces a PNG `pHYs` chunk before the first `IDAT` chunk.
pub fn inject_png_dpi(png: &[u8], dpi: u32) -> Vec<u8> {
    const PNG_SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if dpi == 0 || png.len() < 33 || &png[..8] != PNG_SIG {
        return png.to_vec();
    }

    let ppm = ((dpi as f64) * 39.370_078_74).round().clamp(1.0, u32::MAX as f64) as u32;
    let mut phys_body = [0u8; 9];
    phys_body[0..4].copy_from_slice(&ppm.to_be_bytes());
    phys_body[4..8].copy_from_slice(&ppm.to_be_bytes());
    phys_body[8] = 1; // unit = meter

    let mut phys_chunk = Vec::with_capacity(21);
    phys_chunk.extend_from_slice(&9u32.to_be_bytes());
    phys_chunk.extend_from_slice(b"pHYs");
    phys_chunk.extend_from_slice(&phys_body);
    let crc = crc32(&phys_chunk[4..17]);
    phys_chunk.extend_from_slice(&crc.to_be_bytes());

    let mut out = Vec::with_capacity(png.len() + 21);
    out.extend_from_slice(PNG_SIG);

    let mut pos = 8usize;
    let mut inserted = false;
    while pos + 12 <= png.len() {
        let len = u32::from_be_bytes([png[pos], png[pos + 1], png[pos + 2], png[pos + 3]]) as usize;
        let chunk_end = match pos.checked_add(12 + len) {
            Some(end) if end <= png.len() => end,
            _ => return png.to_vec(),
        };
        let kind = &png[pos + 4..pos + 8];
        if kind == b"pHYs" {
            // Skip any pre-existing pHYs chunk so we don't emit duplicates.
            pos = chunk_end;
            continue;
        }
        if !inserted && kind == b"IDAT" {
            out.extend_from_slice(&phys_chunk);
            inserted = true;
        }
        out.extend_from_slice(&png[pos..chunk_end]);
        pos = chunk_end;
    }

    if !inserted {
        return png.to_vec();
    }
    out
}

/// Patches or inserts a JFIF `APP0` segment carrying inch-based X/Y DPI density.
pub fn inject_jpeg_dpi(jpeg: &[u8], dpi: u32) -> Vec<u8> {
    if dpi == 0 || jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return jpeg.to_vec();
    }
    let density = dpi.min(u16::MAX as u32) as u16;
    let hi = (density >> 8) as u8;
    let lo = (density & 0xFF) as u8;

    // If an APP0 JFIF header already follows SOI, patch its units + density in place.
    if jpeg.len() >= 20
        && jpeg[2] == 0xFF
        && jpeg[3] == 0xE0
        && &jpeg[6..11] == b"JFIF\0"
    {
        let mut out = jpeg.to_vec();
        out[13] = 1; // 1 = dots per inch
        out[14] = hi;
        out[15] = lo;
        out[16] = hi;
        out[17] = lo;
        return out;
    }

    // Otherwise insert a minimal 18-byte JFIF APP0 segment right after SOI.
    let app0: [u8; 18] = [
        0xFF, 0xE0, // APP0 marker
        0x00, 0x10, // length = 16
        b'J', b'F', b'I', b'F', 0x00, // identifier
        0x01, 0x01, // version 1.1
        0x01, // units = DPI
        hi, lo, // Xdensity
        hi, lo, // Ydensity
        0x00, 0x00, // no thumbnail
    ];
    let mut out = Vec::with_capacity(jpeg.len() + app0.len());
    out.extend_from_slice(&jpeg[..2]);
    out.extend_from_slice(&app0);
    out.extend_from_slice(&jpeg[2..]);
    out
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= b as u32;
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}
