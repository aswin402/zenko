//! Pure-Rust RFC 2083 PNG decoder, visual pixel-diff engine, and Vermilion diff PNG encoder.
//! Zero external image crates — uses workspace `flate2` (pure-Rust `rust_backend`) for zlib.

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use zenko_core::{Result, ZBROWSER_PNG_MAX_BYTES, ZenkoError};

const PNG_SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
/// Zenko Obsidian Vermilion highlight color (`#ea5829`) for changed pixels in diff PNGs.
const DIFF_HIGHLIGHT_RGBA: [u8; 4] = [0xea, 0x58, 0x29, 0xff];

#[derive(Debug, Clone)]
pub struct DecodedPng {
    pub width: u32,
    pub height: u32,
    /// Tightly packed row-major RGBA pixels (`width * height * 4` bytes).
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualDiffBBox {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VisualDiffReport {
    pub dimensions_match: bool,
    pub before_width: u32,
    pub before_height: u32,
    pub after_width: u32,
    pub after_height: u32,
    pub total_pixels: u64,
    pub changed_pixels: u64,
    pub changed_pct: f64,
    pub max_channel_delta: u8,
    pub tolerance: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff_bbox: Option<VisualDiffBBox>,
}

/// Decodes a non-interlaced 8-bit PNG (Grayscale, RGB, Indexed Palette, Gray+Alpha, or RGBA)
/// into a flat RGBA buffer without external image dependencies.
pub fn decode_png_rgba(bytes: &[u8]) -> Result<DecodedPng> {
    if bytes.len() < 33 || bytes[..8] != PNG_SIG {
        return Err(ZenkoError::Tool("invalid PNG signature".into()));
    }
    if bytes.len() > ZBROWSER_PNG_MAX_BYTES {
        return Err(ZenkoError::Tool("PNG exceeds max size budget".into()));
    }

    let mut pos = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut color_type = 0u8;
    let mut ihdr_seen = false;
    let mut palette: Vec<[u8; 3]> = Vec::new();
    let mut idat: Vec<u8> = Vec::new();

    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([
            bytes[pos],
            bytes[pos + 1],
            bytes[pos + 2],
            bytes[pos + 3],
        ]) as usize;
        let ctype = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let Some(data_end) = data_start.checked_add(len) else {
            return Err(ZenkoError::Tool("PNG chunk length overflow".into()));
        };
        if data_end + 4 > bytes.len() {
            return Err(ZenkoError::Tool("truncated PNG chunk".into()));
        }
        let data = &bytes[data_start..data_end];
        match ctype {
            b"IHDR" => {
                if data.len() < 13 {
                    return Err(ZenkoError::Tool("invalid PNG IHDR chunk".into()));
                }
                width = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
                height = u32::from_be_bytes([data[4], data[5], data[6], data[7]]);
                let bit_depth = data[8];
                color_type = data[9];
                let compression = data[10];
                let filter = data[11];
                let interlace = data[12];
                if width == 0 || height == 0 || width > 8_192 || height > 16_384 {
                    return Err(ZenkoError::Tool(format!(
                        "unsupported PNG dimensions {width}x{height}"
                    )));
                }
                if bit_depth != 8 || compression != 0 || filter != 0 || interlace != 0 {
                    return Err(ZenkoError::Tool(format!(
                        "unsupported PNG encoding (depth={bit_depth}, interlace={interlace})"
                    )));
                }
                ihdr_seen = true;
            }
            b"PLTE" => {
                for rgb in data.chunks_exact(3) {
                    palette.push([rgb[0], rgb[1], rgb[2]]);
                }
            }
            b"IDAT" => {
                if idat.len().saturating_add(data.len()) > ZBROWSER_PNG_MAX_BYTES {
                    return Err(ZenkoError::Tool("PNG IDAT exceeds safety budget".into()));
                }
                idat.extend_from_slice(data);
            }
            b"IEND" => break,
            _ => {}
        }
        pos = data_end + 4;
    }

    if !ihdr_seen || idat.is_empty() {
        return Err(ZenkoError::Tool("PNG missing IHDR or IDAT".into()));
    }

    let bpp: usize = match color_type {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        other => {
            return Err(ZenkoError::Tool(format!(
                "unsupported PNG color_type {other}"
            )));
        }
    };
    let stride = (width as usize)
        .checked_mul(bpp)
        .ok_or_else(|| ZenkoError::Tool("PNG stride overflow".into()))?;
    let expected_raw = (height as usize)
        .checked_mul(stride + 1)
        .ok_or_else(|| ZenkoError::Tool("PNG buffer overflow".into()))?;
    if expected_raw > ZBROWSER_PNG_MAX_BYTES * 4 {
        return Err(ZenkoError::Tool("PNG uncompressed buffer exceeds limit".into()));
    }

    let mut raw = Vec::with_capacity(expected_raw);
    let mut decoder = ZlibDecoder::new(idat.as_slice()).take((expected_raw + 1) as u64);
    decoder
        .read_to_end(&mut raw)
        .map_err(|e| ZenkoError::Tool(format!("PNG zlib inflate failed: {e}")))?;
    if raw.len() < expected_raw {
        return Err(ZenkoError::Tool("PNG scanline data truncated".into()));
    }

    let mut prev_row = vec![0u8; stride];
    let mut cur_row = vec![0u8; stride];
    let mut rgba = Vec::with_capacity((width as usize) * (height as usize) * 4);

    for row_idx in 0..(height as usize) {
        let base = row_idx * (stride + 1);
        let filter_ty = raw[base];
        let src = &raw[base + 1..base + 1 + stride];
        unfilter_scanline(filter_ty, src, &prev_row, &mut cur_row, bpp)?;
        expand_row_to_rgba(color_type, &cur_row, &palette, &mut rgba);
        std::mem::swap(&mut prev_row, &mut cur_row);
    }

    Ok(DecodedPng {
        width,
        height,
        rgba,
    })
}

fn unfilter_scanline(
    filter_ty: u8,
    src: &[u8],
    prev: &[u8],
    dst: &mut [u8],
    bpp: usize,
) -> Result<()> {
    match filter_ty {
        0 => dst.copy_from_slice(src),
        1 => {
            for i in 0..src.len() {
                let a = match i >= bpp {
                    true => dst[i - bpp],
                    false => 0,
                };
                dst[i] = src[i].wrapping_add(a);
            }
        }
        2 => {
            for i in 0..src.len() {
                dst[i] = src[i].wrapping_add(prev[i]);
            }
        }
        3 => {
            for i in 0..src.len() {
                let a = match i >= bpp {
                    true => dst[i - bpp] as u16,
                    false => 0,
                };
                let b = prev[i] as u16;
                dst[i] = src[i].wrapping_add(((a + b) >> 1) as u8);
            }
        }
        4 => {
            for i in 0..src.len() {
                let a = match i >= bpp {
                    true => dst[i - bpp],
                    false => 0,
                };
                let b = prev[i];
                let c = match i >= bpp {
                    true => prev[i - bpp],
                    false => 0,
                };
                dst[i] = src[i].wrapping_add(paeth_predictor(a, b, c));
            }
        }
        other => {
            return Err(ZenkoError::Tool(format!("invalid PNG scanline filter {other}")));
        }
    }
    Ok(())
}

fn paeth_predictor(a: u8, b: u8, c: u8) -> u8 {
    let ai = a as i32;
    let bi = b as i32;
    let ci = c as i32;
    let p = ai + bi - ci;
    let pa = (p - ai).abs();
    let pb = (p - bi).abs();
    let pc = (p - ci).abs();
    match (pa <= pb && pa <= pc, pb <= pc) {
        (true, _) => a,
        (false, true) => b,
        (false, false) => c,
    }
}

fn expand_row_to_rgba(color_type: u8, row: &[u8], palette: &[[u8; 3]], out: &mut Vec<u8>) {
    match color_type {
        0 => {
            for &g in row {
                out.extend_from_slice(&[g, g, g, 255]);
            }
        }
        2 => {
            for px in row.chunks_exact(3) {
                out.extend_from_slice(&[px[0], px[1], px[2], 255]);
            }
        }
        3 => {
            for &idx in row {
                let rgb = palette.get(idx as usize).copied().unwrap_or([0, 0, 0]);
                out.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
            }
        }
        4 => {
            for px in row.chunks_exact(2) {
                out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
            }
        }
        6 => out.extend_from_slice(row),
        _ => {}
    }
}

/// Encodes an RGBA image into a compact standard PNG byte vector (zero external image crates).
pub fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>> {
    let row_bytes = (width as usize) * 4;
    if rgba.len() != row_bytes * (height as usize) {
        return Err(ZenkoError::Tool("RGBA buffer size mismatch for PNG encode".into()));
    }
    let mut raw_scanlines = Vec::with_capacity((row_bytes + 1) * (height as usize));
    for row in rgba.chunks_exact(row_bytes) {
        raw_scanlines.push(0u8);
        raw_scanlines.extend_from_slice(row);
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder
        .write_all(&raw_scanlines)
        .map_err(|e| ZenkoError::Tool(format!("PNG zlib deflate failed: {e}")))?;
    let idat = encoder
        .finish()
        .map_err(|e| ZenkoError::Tool(format!("PNG zlib finish failed: {e}")))?;

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // 8-bit depth
    ihdr[9] = 6; // RGBA

    let mut out = Vec::with_capacity(64 + idat.len());
    out.extend_from_slice(&PNG_SIG);
    write_png_chunk(&mut out, b"IHDR", &ihdr);
    write_png_chunk(&mut out, b"IDAT", &idat);
    write_png_chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

fn write_png_chunk(out: &mut Vec<u8>, ctype: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(ctype);
    out.extend_from_slice(data);
    let crc = crc32_png(ctype, data);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32_png(ctype: &[u8; 4], data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in ctype.iter().chain(data.iter()) {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320u32 & mask);
        }
    }
    !crc
}

/// Compares two PNG screenshots pixel-by-pixel with per-channel `tolerance`, returning a structured
/// `VisualDiffReport` plus an encoded diff PNG highlighting changed regions in Zenko Vermilion.
pub fn diff_png_bytes(
    before_png: &[u8],
    after_png: &[u8],
    tolerance: u8,
) -> Result<(VisualDiffReport, Vec<u8>)> {
    let a = decode_png_rgba(before_png)?;
    let b = decode_png_rgba(after_png)?;
    let out_w = a.width.max(b.width);
    let out_h = a.height.max(b.height);
    let total_pixels = (out_w as u64) * (out_h as u64);

    let mut diff_rgba = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
    let mut changed_pixels = 0u64;
    let mut max_delta = 0u8;
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;

    for y in 0..out_h {
        for x in 0..out_w {
            let dst_idx = ((y as usize) * (out_w as usize) + (x as usize)) * 4;
            let in_a = x < a.width && y < a.height;
            let in_b = x < b.width && y < b.height;
            let (changed, delta, bg_px) = match (in_a, in_b) {
                (true, true) => {
                    let ai = ((y as usize) * (a.width as usize) + (x as usize)) * 4;
                    let bi = ((y as usize) * (b.width as usize) + (x as usize)) * 4;
                    let dr = a.rgba[ai].abs_diff(b.rgba[bi]);
                    let dg = a.rgba[ai + 1].abs_diff(b.rgba[bi + 1]);
                    let db = a.rgba[ai + 2].abs_diff(b.rgba[bi + 2]);
                    let da = a.rgba[ai + 3].abs_diff(b.rgba[bi + 3]);
                    let d = dr.max(dg).max(db).max(da);
                    (
                        d > tolerance,
                        d,
                        [b.rgba[bi], b.rgba[bi + 1], b.rgba[bi + 2], b.rgba[bi + 3]],
                    )
                }
                _ => (true, 255u8, [0x14, 0x14, 0x17, 0xff]),
            };
            max_delta = max_delta.max(delta);
            if changed {
                changed_pixels += 1;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
                diff_rgba[dst_idx..dst_idx + 4].copy_from_slice(&DIFF_HIGHLIGHT_RGBA);
            } else {
                let luma = ((bg_px[0] as u16 * 30 + bg_px[1] as u16 * 59 + bg_px[2] as u16 * 11)
                    / 100) as u8;
                let dim = (luma / 3).saturating_add(10);
                diff_rgba[dst_idx..dst_idx + 4].copy_from_slice(&[dim, dim, dim, 255]);
            }
        }
    }

    let changed_pct = match total_pixels > 0 {
        true => ((changed_pixels as f64) * 100.0 / (total_pixels as f64) * 100.0).round() / 100.0,
        false => 0.0,
    };
    let diff_bbox = match changed_pixels > 0 {
        true => Some(VisualDiffBBox {
            x: min_x,
            y: min_y,
            width: max_x - min_x + 1,
            height: max_y - min_y + 1,
        }),
        false => None,
    };
    let diff_png = encode_png_rgba(out_w, out_h, &diff_rgba)?;

    Ok((
        VisualDiffReport {
            dimensions_match: a.width == b.width && a.height == b.height,
            before_width: a.width,
            before_height: a.height,
            after_width: b.width,
            after_height: b.height,
            total_pixels,
            changed_pixels,
            changed_pct,
            max_channel_delta: max_delta,
            tolerance,
            diff_bbox,
        },
        diff_png,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_pixel_diff_detects_exact_changed_region() {
        let mut a = vec![0x10u8; 8 * 8 * 4];
        for px in a.chunks_exact_mut(4) {
            px[3] = 255;
        }
        let mut b = a.clone();
        // Paint a 2x2 block at (3, 4)..=(4, 5) bright white.
        for y in 4..=5 {
            for x in 3..=4 {
                let i = (y * 8 + x) * 4;
                b[i..i + 4].copy_from_slice(&[240, 240, 240, 255]);
            }
        }
        let png_a = encode_png_rgba(8, 8, &a).expect("encode a");
        let png_b = encode_png_rgba(8, 8, &b).expect("encode b");

        let (same, _) = diff_png_bytes(&png_a, &png_a, 8).expect("same diff");
        assert_eq!(same.changed_pixels, 0);
        assert!(same.diff_bbox.is_none());

        let (report, diff_img) = diff_png_bytes(&png_a, &png_b, 8).expect("diff");
        assert!(report.dimensions_match);
        assert_eq!(report.changed_pixels, 4);
        let bbox = report.diff_bbox.expect("bbox");
        assert_eq!((bbox.x, bbox.y, bbox.width, bbox.height), (3, 4, 2, 2));

        let decoded_diff = decode_png_rgba(&diff_img).expect("decode diff png");
        assert_eq!((decoded_diff.width, decoded_diff.height), (8, 8));
        let hi_idx = (4 * 8 + 3) * 4;
        assert_eq!(&decoded_diff.rgba[hi_idx..hi_idx + 4], &DIFF_HIGHLIGHT_RGBA);
    }
}
