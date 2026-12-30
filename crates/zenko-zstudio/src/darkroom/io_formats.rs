//! Full-Precision Pure-Rust Photo I/O:
//! - True 16-bit PNG decode (no `STRIP_16` truncation!)
//! - Pure-Rust Radiance `.hdr` (RGBE) decode & encode (preserves scene-referred HDR > 1.0)
//! - Pure-Rust Baseline/Deflate TIFF decode (8/16/32f) & encode (16-bit sRGB / 32-bit float linear)
//! - Pure-Rust ITU-T T.81 Baseline YCbCr JPEG encoder (zero external crates, zero `unsafe`)

use crate::constants::DEFAULT_JPEG_QUALITY;
use crate::darkroom::{
    LinearImageF32, linear_to_srgb, srgb_to_linear, srgb_u8_to_linear, validate_darkroom_dims,
};
use crate::error::{ZStudioError, ZStudioResult};
use crate::photo_ops::{RgbaImage, decode_image_rgba};
use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use std::io::{Cursor, Read, Write};

// ── Full-Precision Unified Linear Decoder ────────────────────────────────────

/// Decodes PNG (true 16-bit without quantization + 8-bit), TIFF (8/16/32f, uncompressed or
/// Deflate), Radiance `.hdr` (RGBE), JPEG (+EXIF), WebP, or GIF directly into `LinearImageF32`.
pub fn decode_image_linear_f32(bytes: &[u8]) -> ZStudioResult<LinearImageF32> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return decode_png_linear_f32(bytes);
    }
    if crate::photo_algo::is_raw_dng_tiff(bytes) {
        return crate::photo_algo::decode_raw_dng_linear(
            bytes,
            crate::photo_algo::RawDevelopOptions::default(),
        );
    }
    if is_tiff_header(bytes) {
        return decode_tiff_linear_f32(bytes);
    }
    if is_radiance_hdr(bytes) {
        return decode_hdr_rgbe(bytes);
    }
    let u8_img = decode_image_rgba(bytes)?;
    Ok(LinearImageF32::from_rgba8(&u8_img))
}

fn decode_png_linear_f32(bytes: &[u8]) -> ZStudioResult<LinearImageF32> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    // Keep true 16-bit precision (`EXPAND` only — NEVER `STRIP_16`).
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder
        .read_info()
        .map_err(|e| ZStudioError::render(format!("PNG decode error: {e}")))?;
    let header_info = reader.info();
    validate_darkroom_dims(header_info.width, header_info.height)?;
    let Some(buf_size) = reader.output_buffer_size() else {
        return Err(ZStudioError::render("PNG output buffer size overflow"));
    };
    let mut buf = vec![0u8; buf_size];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| ZStudioError::render(format!("PNG frame read failed: {e}")))?;
    validate_darkroom_dims(info.width, info.height)?;
    let raw = &buf[..info.buffer_size()];
    let npix = (info.width as usize) * (info.height as usize);
    let mut pixels = Vec::with_capacity(npix);

    match info.bit_depth {
        png::BitDepth::Sixteen => {
            let u16_lin = |hi: u8, lo: u8| -> f32 {
                let v = u16::from_be_bytes([hi, lo]);
                srgb_to_linear(f32::from(v) / 65535.0)
            };
            let u16_a = |hi: u8, lo: u8| -> f32 { f32::from(u16::from_be_bytes([hi, lo])) / 65535.0 };
            match info.color_type {
                png::ColorType::Rgba => {
                    for px in raw.chunks_exact(8) {
                        pixels.push([
                            u16_lin(px[0], px[1]),
                            u16_lin(px[2], px[3]),
                            u16_lin(px[4], px[5]),
                            u16_a(px[6], px[7]),
                        ]);
                    }
                }
                png::ColorType::Rgb => {
                    for px in raw.chunks_exact(6) {
                        pixels.push([
                            u16_lin(px[0], px[1]),
                            u16_lin(px[2], px[3]),
                            u16_lin(px[4], px[5]),
                            1.0,
                        ]);
                    }
                }
                png::ColorType::GrayscaleAlpha => {
                    for px in raw.chunks_exact(4) {
                        let g = u16_lin(px[0], px[1]);
                        pixels.push([g, g, g, u16_a(px[2], px[3])]);
                    }
                }
                png::ColorType::Grayscale => {
                    for px in raw.chunks_exact(2) {
                        let g = u16_lin(px[0], px[1]);
                        pixels.push([g, g, g, 1.0]);
                    }
                }
                png::ColorType::Indexed => {
                    return Err(ZStudioError::render("unexpected indexed 16-bit PNG"));
                }
            }
        }
        _ => match info.color_type {
            png::ColorType::Rgba => {
                for px in raw.chunks_exact(4) {
                    pixels.push([
                        srgb_u8_to_linear(px[0]),
                        srgb_u8_to_linear(px[1]),
                        srgb_u8_to_linear(px[2]),
                        f32::from(px[3]) / 255.0,
                    ]);
                }
            }
            png::ColorType::Rgb => {
                for px in raw.chunks_exact(3) {
                    pixels.push([
                        srgb_u8_to_linear(px[0]),
                        srgb_u8_to_linear(px[1]),
                        srgb_u8_to_linear(px[2]),
                        1.0,
                    ]);
                }
            }
            png::ColorType::GrayscaleAlpha => {
                for px in raw.chunks_exact(2) {
                    let g = srgb_u8_to_linear(px[0]);
                    pixels.push([g, g, g, f32::from(px[1]) / 255.0]);
                }
            }
            png::ColorType::Grayscale => {
                for &g_u8 in raw {
                    let g = srgb_u8_to_linear(g_u8);
                    pixels.push([g, g, g, 1.0]);
                }
            }
            png::ColorType::Indexed => {
                return Err(ZStudioError::render("unexpected indexed PNG after EXPAND"));
            }
        },
    }

    if pixels.len() != npix {
        return Err(ZStudioError::render("PNG pixel buffer length mismatch"));
    }
    Ok(LinearImageF32 {
        width: info.width,
        height: info.height,
        pixels,
    })
}

// ── Radiance `.hdr` (RGBE) Pure-Rust Codec ───────────────────────────────────

fn is_radiance_hdr(bytes: &[u8]) -> bool {
    bytes.starts_with(b"#?RADIANCE") || bytes.starts_with(b"#?RGBE")
}

#[inline]
fn rgbe_to_linear(r: u8, g: u8, b: u8, e: u8) -> [f32; 4] {
    if e == 0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let scale = 2.0_f32.powi(i32::from(e) - 136);
    [
        (f32::from(r) + 0.5) * scale,
        (f32::from(g) + 0.5) * scale,
        (f32::from(b) + 0.5) * scale,
        1.0,
    ]
}

#[inline]
fn linear_to_rgbe(rgb: [f32; 3]) -> [u8; 4] {
    let r = rgb[0].max(0.0);
    let g = rgb[1].max(0.0);
    let b = rgb[2].max(0.0);
    let max_v = r.max(g).max(b);
    if max_v < 1e-32 || !max_v.is_finite() {
        return [0, 0, 0, 0];
    }
    // Extract base-2 exponent so mantissa lies in [0.5, 1.0)
    let exp_unbiased = max_v.log2().floor() as i32 + 1;
    let exp_byte = (exp_unbiased + 128).clamp(1, 255) as u8;
    let scale = 256.0 * 2.0_f32.powi(-(i32::from(exp_byte) - 128));
    [
        (r * scale).floor().clamp(0.0, 255.0) as u8,
        (g * scale).floor().clamp(0.0, 255.0) as u8,
        (b * scale).floor().clamp(0.0, 255.0) as u8,
        exp_byte,
    ]
}

/// Decodes a Radiance RGBE `.hdr` image directly into scene-referred linear `LinearImageF32`.
pub fn decode_hdr_rgbe(bytes: &[u8]) -> ZStudioResult<LinearImageF32> {
    let mut pos = 0usize;
    // Skip header lines until blank line
    while pos < bytes.len() {
        let line_start = pos;
        while pos < bytes.len() && bytes[pos] != b'\n' {
            pos += 1;
        }
        let line = &bytes[line_start..pos];
        if pos < bytes.len() {
            pos += 1;
        }
        let trimmed = line.strip_suffix(b"\r").unwrap_or(line);
        if trimmed.is_empty() {
            break;
        }
    }
    // Read resolution line: `-Y <H> +X <W>`
    let res_start = pos;
    while pos < bytes.len() && bytes[pos] != b'\n' {
        pos += 1;
    }
    let res_line = std::str::from_utf8(
        bytes[res_start..pos]
            .strip_suffix(b"\r")
            .unwrap_or(&bytes[res_start..pos]),
    )
    .map_err(|_| ZStudioError::render("invalid UTF-8 in Radiance HDR resolution line"))?;
    if pos < bytes.len() {
        pos += 1;
    }
    let tokens: Vec<&str> = res_line.split_whitespace().collect();
    if tokens.len() != 4 {
        return Err(ZStudioError::render(format!(
            "unsupported Radiance HDR resolution string `{res_line}`"
        )));
    }
    let height = tokens[1]
        .parse::<u32>()
        .map_err(|_| ZStudioError::render("invalid HDR height"))?;
    let width = tokens[3]
        .parse::<u32>()
        .map_err(|_| ZStudioError::render("invalid HDR width"))?;
    validate_darkroom_dims(width, height)?;

    let w = width as usize;
    let h = height as usize;
    let mut pixels = vec![[0.0_f32; 4]; w * h];
    let mut scanline = vec![0u8; w * 4];

    for y in 0..h {
        let is_new_rle = w >= 8
            && w <= 0x7fff
            && pos + 4 <= bytes.len()
            && bytes[pos] == 2
            && bytes[pos + 1] == 2
            && ((usize::from(bytes[pos + 2]) << 8) | usize::from(bytes[pos + 3])) == w;

        if is_new_rle {
            pos += 4;
            for ch in 0..4 {
                let mut x = 0usize;
                while x < w {
                    let count = *bytes
                        .get(pos)
                        .ok_or_else(|| ZStudioError::render("truncated Radiance HDR RLE scanline"))?;
                    pos += 1;
                    if count > 128 {
                        let run = usize::from(count - 128);
                        let val = *bytes
                            .get(pos)
                            .ok_or_else(|| ZStudioError::render("truncated HDR RLE value"))?;
                        pos += 1;
                        if x + run > w {
                            return Err(ZStudioError::render("HDR RLE run exceeds scanline width"));
                        }
                        for k in 0..run {
                            scanline[(x + k) * 4 + ch] = val;
                        }
                        x += run;
                    } else {
                        let run = usize::from(count);
                        if run == 0 || x + run > w || pos + run > bytes.len() {
                            return Err(ZStudioError::render("invalid HDR literal run"));
                        }
                        for k in 0..run {
                            scanline[(x + k) * 4 + ch] = bytes[pos + k];
                        }
                        pos += run;
                        x += run;
                    }
                }
            }
        } else {
            let need = w * 4;
            if pos + need > bytes.len() {
                return Err(ZStudioError::render("truncated uncompressed HDR scanline"));
            }
            scanline.copy_from_slice(&bytes[pos..pos + need]);
            pos += need;
        }

        let row = y * w;
        for x in 0..w {
            let o = x * 4;
            pixels[row + x] =
                rgbe_to_linear(scanline[o], scanline[o + 1], scanline[o + 2], scanline[o + 3]);
        }
    }

    Ok(LinearImageF32 {
        width,
        height,
        pixels,
    })
}

/// Encodes `LinearImageF32` as a Radiance `.hdr` (32-bit RGBE) file preserving HDR values > 1.0.
pub fn encode_hdr_rgbe(img: &LinearImageF32) -> ZStudioResult<Vec<u8>> {
    validate_darkroom_dims(img.width, img.height)?;
    let w = img.width as usize;
    let h = img.height as usize;
    let mut out = Vec::with_capacity(w * h * 4 + 128);
    out.extend_from_slice(b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n");
    out.extend_from_slice(format!("-Y {h} +X {w}\n").as_bytes());

    let use_rle = (8..=0x7fff).contains(&w);
    let mut rgbe_row = vec![[0u8; 4]; w];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let p = img.pixels[row + x];
            rgbe_row[x] = linear_to_rgbe([p[0], p[1], p[2]]);
        }
        if !use_rle {
            for px in &rgbe_row {
                out.extend_from_slice(px);
            }
            continue;
        }
        out.extend_from_slice(&[2, 2, ((w >> 8) & 0xff) as u8, (w & 0xff) as u8]);
        for ch in 0..4 {
            let mut x = 0usize;
            while x < w {
                let v = rgbe_row[x][ch];
                let mut run = 1usize;
                while x + run < w && run < 127 && rgbe_row[x + run][ch] == v {
                    run += 1;
                }
                if run >= 4 {
                    out.push((128 + run) as u8);
                    out.push(v);
                    x += run;
                } else {
                    let lit_start = x;
                    let mut lit_len = 0usize;
                    while x < w && lit_len < 128 {
                        let cur = rgbe_row[x][ch];
                        let mut ahead = 1usize;
                        while x + ahead < w && ahead < 4 && rgbe_row[x + ahead][ch] == cur {
                            ahead += 1;
                        }
                        if ahead >= 4 && lit_len > 0 {
                            break;
                        }
                        x += 1;
                        lit_len += 1;
                    }
                    out.push(lit_len as u8);
                    for k in 0..lit_len {
                        out.push(rgbe_row[lit_start + k][ch]);
                    }
                }
            }
        }
    }
    Ok(out)
}

// ── Pure-Rust Baseline / Deflate TIFF Codec (16-bit sRGB & 32-bit Float) ─────

fn is_tiff_header(bytes: &[u8]) -> bool {
    bytes.len() >= 8
        && ((bytes[0..2] == *b"II" && u16::from_le_bytes([bytes[2], bytes[3]]) == 42)
            || (bytes[0..2] == *b"MM" && u16::from_be_bytes([bytes[2], bytes[3]]) == 42))
}

/// Encodes `LinearImageF32` as a lossless Deflate-compressed TIFF:
/// - `bit_depth == 32`: 32-bit IEEE float scene-referred linear RGBA (`SampleFormat = 3`)
/// - otherwise: 16-bit unsigned sRGB RGBA (`SampleFormat = 1`)
pub fn encode_tiff_linear(img: &LinearImageF32, bit_depth_32f: bool) -> ZStudioResult<Vec<u8>> {
    validate_darkroom_dims(img.width, img.height)?;
    let bps: u16 = if bit_depth_32f { 32 } else { 16 };
    let sample_fmt: u16 = if bit_depth_32f { 3 } else { 1 };
    let raw_bytes = if bit_depth_32f {
        let mut buf = Vec::with_capacity(img.pixels.len() * 16);
        for p in &img.pixels {
            for &ch in p {
                buf.extend_from_slice(&ch.to_le_bytes());
            }
        }
        buf
    } else {
        let mut buf = Vec::with_capacity(img.pixels.len() * 8);
        for p in &img.pixels {
            let vals = [
                (linear_to_srgb(p[0]).clamp(0.0, 1.0) * 65535.0 + 0.5) as u16,
                (linear_to_srgb(p[1]).clamp(0.0, 1.0) * 65535.0 + 0.5) as u16,
                (linear_to_srgb(p[2]).clamp(0.0, 1.0) * 65535.0 + 0.5) as u16,
                (p[3].clamp(0.0, 1.0) * 65535.0 + 0.5) as u16,
            ];
            for v in vals {
                buf.extend_from_slice(&v.to_le_bytes());
            }
        }
        buf
    };

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(&raw_bytes)
        .map_err(|e| ZStudioError::encode(format!("TIFF deflate write failed: {e}")))?;
    let compressed = enc
        .finish()
        .map_err(|e| ZStudioError::encode(format!("TIFF deflate finish failed: {e}")))?;

    // Layout: Header(8) | IFD(2 + 12*12 + 4 = 150) | BPS(8) | SampleFormat(8) | StripData
    let num_entries: u16 = 12;
    let ifd_offset: u32 = 8;
    let bps_offset: u32 = ifd_offset + 2 + u32::from(num_entries) * 12 + 4;
    let sf_offset: u32 = bps_offset + 8;
    let data_offset: u32 = sf_offset + 8;

    let mut out = Vec::with_capacity((data_offset as usize) + compressed.len());
    // Little-endian classic TIFF header
    out.extend_from_slice(b"II");
    out.extend_from_slice(&42u16.to_le_bytes());
    out.extend_from_slice(&ifd_offset.to_le_bytes());

    let push_entry = |dst: &mut Vec<u8>, tag: u16, ty: u16, count: u32, val: u32| {
        dst.extend_from_slice(&tag.to_le_bytes());
        dst.extend_from_slice(&ty.to_le_bytes());
        dst.extend_from_slice(&count.to_le_bytes());
        dst.extend_from_slice(&val.to_le_bytes());
    };
    const SHORT: u16 = 3;
    const LONG: u16 = 4;

    out.extend_from_slice(&num_entries.to_le_bytes());
    // Tags MUST be in strictly ascending numerical order per TIFF 6.0 spec.
    push_entry(&mut out, 256, LONG, 1, img.width); // ImageWidth
    push_entry(&mut out, 257, LONG, 1, img.height); // ImageLength
    push_entry(&mut out, 258, SHORT, 4, bps_offset); // BitsPerSample
    push_entry(&mut out, 259, SHORT, 1, 8); // Compression = Adobe Deflate
    push_entry(&mut out, 262, SHORT, 1, 2); // PhotometricInterpretation = RGB
    push_entry(&mut out, 273, LONG, 1, data_offset); // StripOffsets
    push_entry(&mut out, 277, SHORT, 1, 4); // SamplesPerPixel = 4
    push_entry(&mut out, 278, LONG, 1, img.height); // RowsPerStrip
    push_entry(&mut out, 279, LONG, 1, compressed.len() as u32); // StripByteCounts
    push_entry(&mut out, 284, SHORT, 1, 1); // PlanarConfiguration = Chunky
    push_entry(&mut out, 338, SHORT, 1, 2); // ExtraSamples = Unassociated Alpha
    push_entry(&mut out, 339, SHORT, 4, sf_offset); // SampleFormat
    out.extend_from_slice(&0u32.to_le_bytes()); // Next IFD = 0

    for _ in 0..4 {
        out.extend_from_slice(&bps.to_le_bytes());
    }
    for _ in 0..4 {
        out.extend_from_slice(&sample_fmt.to_le_bytes());
    }
    out.extend_from_slice(&compressed);
    Ok(out)
}

/// Pure-Rust decoder for uncompressed or Deflate baseline TIFF (8/16-bit uint or 32-bit float).
pub fn decode_tiff_linear_f32(bytes: &[u8]) -> ZStudioResult<LinearImageF32> {
    if !is_tiff_header(bytes) {
        return Err(ZStudioError::render("invalid TIFF header"));
    }
    let le = &bytes[0..2] == b"II";
    let read_u16 = |off: usize| -> ZStudioResult<u16> {
        let s = bytes
            .get(off..off + 2)
            .ok_or_else(|| ZStudioError::render("truncated TIFF u16"))?;
        Ok(if le {
            u16::from_le_bytes([s[0], s[1]])
        } else {
            u16::from_be_bytes([s[0], s[1]])
        })
    };
    let read_u32 = |off: usize| -> ZStudioResult<u32> {
        let s = bytes
            .get(off..off + 4)
            .ok_or_else(|| ZStudioError::render("truncated TIFF u32"))?;
        Ok(if le {
            u32::from_le_bytes([s[0], s[1], s[2], s[3]])
        } else {
            u32::from_be_bytes([s[0], s[1], s[2], s[3]])
        })
    };
    let read_values = |ty: u16, count: usize, val_off: usize| -> ZStudioResult<Vec<u32>> {
        let elem_sz: usize = match ty {
            1 => 1,
            3 => 2,
            4 => 4,
            _ => return Ok(Vec::new()),
        };
        let total_sz = elem_sz.saturating_mul(count);
        let base = if total_sz <= 4 {
            val_off
        } else {
            read_u32(val_off)? as usize
        };
        let mut out = Vec::with_capacity(count);
        for i in 0..count {
            let o = base + i * elem_sz;
            let v = match ty {
                1 => u32::from(*bytes.get(o).ok_or_else(|| ZStudioError::render("TIFF OOB"))?),
                3 => u32::from(read_u16(o)?),
                4 => read_u32(o)?,
                _ => 0,
            };
            out.push(v);
        }
        Ok(out)
    };

    let ifd = read_u32(4)? as usize;
    let count = usize::from(read_u16(ifd)?);
    let mut width = 0u32;
    let mut height = 0u32;
    let mut bps = 8u32;
    let mut compression = 1u32;
    let mut spp = 3usize;
    let mut sample_fmt = 1u32;
    let mut strip_offsets = Vec::new();
    let mut strip_counts = Vec::new();

    for i in 0..count.min(256) {
        let e = ifd + 2 + i * 12;
        let tag = read_u16(e)?;
        let ty = read_u16(e + 2)?;
        let cnt = read_u32(e + 4)? as usize;
        let vals = read_values(ty, cnt.min(65536), e + 8)?;
        let first = vals.first().copied().unwrap_or(0);
        match tag {
            256 => width = first,
            257 => height = first,
            258 => bps = first,
            259 => compression = first,
            273 => strip_offsets = vals,
            277 => spp = first as usize,
            279 => strip_counts = vals,
            339 => sample_fmt = first,
            _ => {}
        }
    }

    validate_darkroom_dims(width, height)?;
    if !matches!(spp, 1 | 3 | 4) || !matches!(bps, 8 | 16 | 32) {
        return Err(ZStudioError::render(format!(
            "unsupported TIFF pixel format ({spp}ch x {bps}bit)"
        )));
    }
    if strip_offsets.is_empty() || strip_offsets.len() != strip_counts.len() {
        return Err(ZStudioError::render("TIFF missing valid strip offsets/counts"));
    }

    let mut raw = Vec::new();
    let max_raw_bytes = (width as u64)
        .saturating_mul(height as u64)
        .saturating_mul(spp as u64)
        .saturating_mul(((bps / 8) as u64).max(1))
        .saturating_add(4096);
    for (&off, &len) in strip_offsets.iter().zip(strip_counts.iter()) {
        let start = off as usize;
        let end = start.saturating_add(len as usize);
        let slice = bytes
            .get(start..end)
            .ok_or_else(|| ZStudioError::render("TIFF strip out of bounds"))?;
        match compression {
            1 => {
                if (raw.len() as u64).saturating_add(slice.len() as u64) > max_raw_bytes {
                    return Err(ZStudioError::render("TIFF uncompressed payload exceeds image bounds"));
                }
                raw.extend_from_slice(slice);
            }
            8 | 32946 => {
                let remaining = max_raw_bytes.saturating_sub(raw.len() as u64);
                let mut dec = ZlibDecoder::new(slice).take(remaining.saturating_add(1));
                dec.read_to_end(&mut raw)
                    .map_err(|e| ZStudioError::render(format!("TIFF deflate decode error: {e}")))?;
                if (raw.len() as u64) > max_raw_bytes {
                    return Err(ZStudioError::render("TIFF deflate payload exceeded image bounds"));
                }
            }
            other => {
                return Err(ZStudioError::render(format!(
                    "unsupported TIFF compression {other} (native decoder supports uncompressed & Deflate)"
                )));
            }
        }
    }

    let npix = (width as usize) * (height as usize);
    let bpc = (bps / 8) as usize;
    let stride = spp * bpc;
    if raw.len() < npix * stride {
        return Err(ZStudioError::render("TIFF decoded pixel payload truncated"));
    }

    let read_ch = |px: &[u8], ch: usize, is_alpha: bool| -> f32 {
        let o = ch * bpc;
        match (bps, sample_fmt) {
            (8, _) => {
                let v = px[o];
                if is_alpha {
                    f32::from(v) / 255.0
                } else {
                    srgb_u8_to_linear(v)
                }
            }
            (16, _) => {
                let v = if le {
                    u16::from_le_bytes([px[o], px[o + 1]])
                } else {
                    u16::from_be_bytes([px[o], px[o + 1]])
                };
                if is_alpha {
                    f32::from(v) / 65535.0
                } else {
                    srgb_to_linear(f32::from(v) / 65535.0)
                }
            }
            (32, 3) => {
                let v = if le {
                    f32::from_le_bytes([px[o], px[o + 1], px[o + 2], px[o + 3]])
                } else {
                    f32::from_be_bytes([px[o], px[o + 1], px[o + 2], px[o + 3]])
                };
                if v.is_finite() { v.max(0.0) } else { 0.0 }
            }
            (32, _) => {
                let v = if le {
                    u32::from_le_bytes([px[o], px[o + 1], px[o + 2], px[o + 3]])
                } else {
                    u32::from_be_bytes([px[o], px[o + 1], px[o + 2], px[o + 3]])
                };
                let f = (v as f64 / f64::from(u32::MAX)) as f32;
                if is_alpha { f } else { srgb_to_linear(f) }
            }
            _ => 0.0,
        }
    };

    let mut pixels = Vec::with_capacity(npix);
    for px in raw[..npix * stride].chunks_exact(stride) {
        let p = match spp {
            1 => {
                let g = read_ch(px, 0, false);
                [g, g, g, 1.0]
            }
            3 => [
                read_ch(px, 0, false),
                read_ch(px, 1, false),
                read_ch(px, 2, false),
                1.0,
            ],
            _ => [
                read_ch(px, 0, false),
                read_ch(px, 1, false),
                read_ch(px, 2, false),
                read_ch(px, 3, true),
            ],
        };
        pixels.push(p);
    }

    Ok(LinearImageF32 {
        width,
        height,
        pixels,
    })
}

// ── Pure-Rust ITU-T T.81 Baseline YCbCr JPEG Encoder (Zero External Crates) ──

#[rustfmt::skip]
const JPEG_ZIGZAG: [usize; 64] = [
     0,  1,  8, 16,  9,  2,  3, 10,
    17, 24, 32, 25, 18, 11,  4,  5,
    12, 19, 26, 33, 40, 48, 41, 34,
    27, 20, 13,  6,  7, 14, 21, 28,
    35, 42, 49, 56, 57, 50, 43, 36,
    29, 22, 15, 23, 30, 37, 44, 51,
    58, 59, 52, 45, 38, 31, 39, 46,
    53, 60, 61, 54, 47, 55, 62, 63,
];

#[rustfmt::skip]
const STD_LUM_QUANT: [u8; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61,
    12, 12, 14, 19, 26, 58, 60, 55,
    14, 13, 16, 24, 40, 57, 69, 56,
    14, 17, 22, 29, 51, 87, 80, 62,
    18, 22, 37, 56, 68,109,103, 77,
    24, 35, 55, 64, 81,104,113, 92,
    49, 64, 78, 87,103,121,120,101,
    72, 92, 95, 98,112,100,103, 99,
];

#[rustfmt::skip]
const STD_CHR_QUANT: [u8; 64] = [
    17, 18, 24, 47, 99, 99, 99, 99,
    18, 21, 26, 66, 99, 99, 99, 99,
    24, 26, 56, 99, 99, 99, 99, 99,
    47, 66, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
    99, 99, 99, 99, 99, 99, 99, 99,
];

// ITU-T T.81 Annex K standard Huffman tables
const DC_LUM_BITS: [u8; 16] = [0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0];
const DC_LUM_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const DC_CHR_BITS: [u8; 16] = [0, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0];
const DC_CHR_VALS: [u8; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
const AC_LUM_BITS: [u8; 16] = [0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125];
#[rustfmt::skip]
const AC_LUM_VALS: [u8; 162] = [
    0x01,0x02,0x03,0x00,0x04,0x11,0x05,0x12,0x21,0x31,0x41,0x06,0x13,0x51,0x61,0x07,
    0x22,0x71,0x14,0x32,0x81,0x91,0xa1,0x08,0x23,0x42,0xb1,0xc1,0x15,0x52,0xd1,0xf0,
    0x24,0x33,0x62,0x72,0x82,0x09,0x0a,0x16,0x17,0x18,0x19,0x1a,0x25,0x26,0x27,0x28,
    0x29,0x2a,0x34,0x35,0x36,0x37,0x38,0x39,0x3a,0x43,0x44,0x45,0x46,0x47,0x48,0x49,
    0x4a,0x53,0x54,0x55,0x56,0x57,0x58,0x59,0x5a,0x63,0x64,0x65,0x66,0x67,0x68,0x69,
    0x6a,0x73,0x74,0x75,0x76,0x77,0x78,0x79,0x7a,0x83,0x84,0x85,0x86,0x87,0x88,0x89,
    0x8a,0x92,0x93,0x94,0x95,0x96,0x97,0x98,0x99,0x9a,0xa2,0xa3,0xa4,0xa5,0xa6,0xa7,
    0xa8,0xa9,0xaa,0xb2,0xb3,0xb4,0xb5,0xb6,0xb7,0xb8,0xb9,0xba,0xc2,0xc3,0xc4,0xc5,
    0xc6,0xc7,0xc8,0xc9,0xca,0xd2,0xd3,0xd4,0xd5,0xd6,0xd7,0xd8,0xd9,0xda,0xe1,0xe2,
    0xe3,0xe4,0xe5,0xe6,0xe7,0xe8,0xe9,0xea,0xf1,0xf2,0xf3,0xf4,0xf5,0xf6,0xf7,0xf8,
    0xf9,0xfa,
];
const AC_CHR_BITS: [u8; 16] = [0, 2, 1, 2, 4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119];
#[rustfmt::skip]
const AC_CHR_VALS: [u8; 162] = [
    0x00,0x01,0x02,0x03,0x11,0x04,0x05,0x21,0x31,0x06,0x12,0x41,0x51,0x07,0x61,0x71,
    0x13,0x22,0x32,0x81,0x08,0x14,0x42,0x91,0xa1,0xb1,0xc1,0x09,0x23,0x33,0x52,0xf0,
    0x15,0x62,0x72,0xd1,0x0a,0x16,0x24,0x34,0xe1,0x25,0xf1,0x17,0x18,0x19,0x1a,0x26,
    0x27,0x28,0x29,0x2a,0x35,0x36,0x37,0x38,0x39,0x3a,0x43,0x44,0x45,0x46,0x47,0x48,
    0x49,0x4a,0x53,0x54,0x55,0x56,0x57,0x58,0x59,0x5a,0x63,0x64,0x65,0x66,0x67,0x68,
    0x69,0x6a,0x73,0x74,0x75,0x76,0x77,0x78,0x79,0x7a,0x82,0x83,0x84,0x85,0x86,0x87,
    0x88,0x89,0x8a,0x92,0x93,0x94,0x95,0x96,0x97,0x98,0x99,0x9a,0xa2,0xa3,0xa4,0xa5,
    0xa6,0xa7,0xa8,0xa9,0xaa,0xb2,0xb3,0xb4,0xb5,0xb6,0xb7,0xb8,0xb9,0xba,0xc2,0xc3,
    0xc4,0xc5,0xc6,0xc7,0xc8,0xc9,0xca,0xd2,0xd3,0xd4,0xd5,0xd6,0xd7,0xd8,0xd9,0xda,
    0xe2,0xe3,0xe4,0xe5,0xe6,0xe7,0xe8,0xe9,0xea,0xf2,0xf3,0xf4,0xf5,0xf6,0xf7,0xf8,
    0xf9,0xfa,
];

struct HuffLut {
    codes: [u16; 256],
    lens: [u8; 256],
}

impl HuffLut {
    fn from_spec(bits: &[u8; 16], vals: &[u8]) -> Self {
        let mut codes = [0u16; 256];
        let mut lens = [0u8; 256];
        let mut code = 0u16;
        let mut idx = 0usize;
        for (i, &count) in bits.iter().enumerate() {
            let len = (i + 1) as u8;
            for _ in 0..count {
                if let Some(&sym) = vals.get(idx) {
                    codes[usize::from(sym)] = code;
                    lens[usize::from(sym)] = len;
                }
                code = code.wrapping_add(1);
                idx += 1;
            }
            code <<= 1;
        }
        Self { codes, lens }
    }
}

struct JpegBitWriter<'a> {
    out: &'a mut Vec<u8>,
    buf: u32,
    bits: u8,
}

impl<'a> JpegBitWriter<'a> {
    fn new(out: &'a mut Vec<u8>) -> Self {
        Self {
            out,
            buf: 0,
            bits: 0,
        }
    }

    #[inline]
    fn put_bits(&mut self, val: u16, len: u8) {
        if len == 0 {
            return;
        }
        self.buf = (self.buf << len) | u32::from(val & ((1u32 << len) - 1) as u16);
        self.bits += len;
        while self.bits >= 8 {
            self.bits -= 8;
            let byte = ((self.buf >> self.bits) & 0xFF) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0x00);
            }
        }
    }

    fn flush(&mut self) {
        if self.bits > 0 {
            let pad = 8 - self.bits;
            self.put_bits((1u16 << pad) - 1, pad);
        }
    }
}

#[inline]
fn bit_category_and_val(v: i32) -> (u8, u16) {
    let abs = v.unsigned_abs();
    if abs == 0 {
        return (0, 0);
    }
    let cat = (32 - abs.leading_zeros()) as u8;
    let bits = if v > 0 {
        v as u16
    } else {
        (v + ((1i32 << cat) - 1)) as u16
    };
    (cat, bits)
}

fn build_dct_cos_table() -> [[f32; 8]; 8] {
    let mut t = [[0.0_f32; 8]; 8];
    for (u, row) in t.iter_mut().enumerate() {
        let cu = if u == 0 {
            std::f32::consts::FRAC_1_SQRT_2
        } else {
            1.0
        };
        for (x, slot) in row.iter_mut().enumerate() {
            let angle = ((2 * x + 1) as f32 * (u as f32) * std::f32::consts::PI) / 16.0;
            *slot = 0.5 * cu * angle.cos();
        }
    }
    t
}

fn fdct_8x8(block: &[f32; 64], cos_t: &[[f32; 8]; 8]) -> [f32; 64] {
    let mut tmp = [0.0_f32; 64];
    for y in 0..8 {
        let row = y * 8;
        for u in 0..8 {
            let mut s = 0.0_f32;
            for x in 0..8 {
                s += block[row + x] * cos_t[u][x];
            }
            tmp[row + u] = s;
        }
    }
    let mut out = [0.0_f32; 64];
    for u in 0..8 {
        for v in 0..8 {
            let mut s = 0.0_f32;
            for y in 0..8 {
                s += tmp[y * 8 + u] * cos_t[v][y];
            }
            out[v * 8 + u] = s;
        }
    }
    out
}

fn scale_quant_table(base: &[u8; 64], quality: u8) -> [u8; 64] {
    let q = i32::from(quality.clamp(1, 100));
    let scale = if q < 50 { 5000 / q } else { 200 - q * 2 };
    let mut out = [0u8; 64];
    for i in 0..64 {
        let v = (i32::from(base[i]) * scale + 50) / 100;
        out[i] = v.clamp(1, 255) as u8;
    }
    out
}

fn write_dqt(out: &mut Vec<u8>, id: u8, table: &[u8; 64]) {
    out.extend_from_slice(&[0xFF, 0xDB, 0x00, 67, id]);
    for &zz in &JPEG_ZIGZAG {
        out.push(table[zz]);
    }
}

fn write_dht(out: &mut Vec<u8>, class_id: u8, bits: &[u8; 16], vals: &[u8]) {
    let len = (2 + 1 + 16 + vals.len()) as u16;
    out.extend_from_slice(&[0xFF, 0xC4]);
    out.extend_from_slice(&len.to_be_bytes());
    out.push(class_id);
    out.extend_from_slice(bits);
    out.extend_from_slice(vals);
}

#[allow(clippy::too_many_arguments)]
fn encode_du(
    bw: &mut JpegBitWriter<'_>,
    block: &[f32; 64],
    cos_t: &[[f32; 8]; 8],
    quant: &[u8; 64],
    dc_lut: &HuffLut,
    ac_lut: &HuffLut,
    prev_dc: &mut i32,
) {
    let dct = fdct_8x8(block, cos_t);
    let mut q_zz = [0i32; 64];
    for i in 0..64 {
        let pos = JPEG_ZIGZAG[i];
        q_zz[i] = (dct[pos] / f32::from(quant[pos])).round() as i32;
    }

    let dc_diff = q_zz[0] - *prev_dc;
    *prev_dc = q_zz[0];
    let (dc_cat, dc_bits) = bit_category_and_val(dc_diff);
    bw.put_bits(dc_lut.codes[usize::from(dc_cat)], dc_lut.lens[usize::from(dc_cat)]);
    if dc_cat > 0 {
        bw.put_bits(dc_bits, dc_cat);
    }

    let mut last_nz = 63usize;
    while last_nz > 0 && q_zz[last_nz] == 0 {
        last_nz -= 1;
    }
    let mut run = 0u8;
    for &coef in &q_zz[1..=last_nz] {
        if coef == 0 {
            run += 1;
            if run == 16 {
                bw.put_bits(ac_lut.codes[0xF0], ac_lut.lens[0xF0]);
                run = 0;
            }
        } else {
            let (cat, bits) = bit_category_and_val(coef);
            let sym = (run << 4) | cat;
            bw.put_bits(ac_lut.codes[usize::from(sym)], ac_lut.lens[usize::from(sym)]);
            bw.put_bits(bits, cat);
            run = 0;
        }
    }
    if last_nz < 63 {
        bw.put_bits(ac_lut.codes[0x00], ac_lut.lens[0x00]);
    }
}

/// Encodes `RgbaImage` as a spec-compliant ITU-T T.81 Baseline YCbCr 4:4:4 JPEG in 100% pure Rust.
pub fn encode_jpeg_baseline(img: &RgbaImage, quality: Option<u8>) -> ZStudioResult<Vec<u8>> {
    validate_darkroom_dims(img.width, img.height)?;
    if img.width > u32::from(u16::MAX) || img.height > u32::from(u16::MAX) {
        return Err(ZStudioError::DimensionLimit {
            message: "JPEG dimensions exceed 65535x65535".into(),
        });
    }
    let q = quality.unwrap_or(DEFAULT_JPEG_QUALITY).clamp(1, 100);
    let q_lum = scale_quant_table(&STD_LUM_QUANT, q);
    let q_chr = scale_quant_table(&STD_CHR_QUANT, q);
    let cos_t = build_dct_cos_table();
    let dc_lum = HuffLut::from_spec(&DC_LUM_BITS, &DC_LUM_VALS);
    let dc_chr = HuffLut::from_spec(&DC_CHR_BITS, &DC_CHR_VALS);
    let ac_lum = HuffLut::from_spec(&AC_LUM_BITS, &AC_LUM_VALS);
    let ac_chr = HuffLut::from_spec(&AC_CHR_BITS, &AC_CHR_VALS);

    let mut out = Vec::with_capacity((img.width as usize) * (img.height as usize) / 2 + 1024);
    // SOI + JFIF APP0
    out.extend_from_slice(&[0xFF, 0xD8]);
    out.extend_from_slice(&[
        0xFF, 0xE0, 0x00, 16, b'J', b'F', b'I', b'F', 0x00, 0x01, 0x01, 0x00, 0x00, 0x01, 0x00,
        0x01, 0x00, 0x00,
    ]);
    write_dqt(&mut out, 0, &q_lum);
    write_dqt(&mut out, 1, &q_chr);

    // SOF0 (Baseline DCT, 8-bit, 3 components Y/Cb/Cr 4:4:4)
    out.extend_from_slice(&[0xFF, 0xC0, 0x00, 17, 8]);
    out.extend_from_slice(&(img.height as u16).to_be_bytes());
    out.extend_from_slice(&(img.width as u16).to_be_bytes());
    out.extend_from_slice(&[3, 1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1]);

    write_dht(&mut out, 0x00, &DC_LUM_BITS, &DC_LUM_VALS);
    write_dht(&mut out, 0x10, &AC_LUM_BITS, &AC_LUM_VALS);
    write_dht(&mut out, 0x01, &DC_CHR_BITS, &DC_CHR_VALS);
    write_dht(&mut out, 0x11, &AC_CHR_BITS, &AC_CHR_VALS);

    // SOS
    out.extend_from_slice(&[0xFF, 0xDA, 0x00, 12, 3, 1, 0x00, 2, 0x11, 3, 0x11, 0, 63, 0]);

    let w = img.width as usize;
    let h = img.height as usize;
    let mut bw = JpegBitWriter::new(&mut out);
    let mut prev_y = 0i32;
    let mut prev_cb = 0i32;
    let mut prev_cr = 0i32;
    let mut by = [0.0_f32; 64];
    let mut bcb = [0.0_f32; 64];
    let mut bcr = [0.0_f32; 64];

    for mcu_y in (0..h).step_by(8) {
        for mcu_x in (0..w).step_by(8) {
            for dy in 0..8 {
                let sy = (mcu_y + dy).min(h - 1);
                for dx in 0..8 {
                    let sx = (mcu_x + dx).min(w - 1);
                    let off = (sy * w + sx) * 4;
                    let r = f32::from(img.pixels[off]);
                    let g = f32::from(img.pixels[off + 1]);
                    let b = f32::from(img.pixels[off + 2]);
                    let i = dy * 8 + dx;
                    by[i] = (0.299 * r + 0.587 * g + 0.114 * b) - 128.0;
                    bcb[i] = -0.168_736 * r - 0.331_264 * g + 0.5 * b;
                    bcr[i] = 0.5 * r - 0.418_688 * g - 0.081_312 * b;
                }
            }
            encode_du(&mut bw, &by, &cos_t, &q_lum, &dc_lum, &ac_lum, &mut prev_y);
            encode_du(&mut bw, &bcb, &cos_t, &q_chr, &dc_chr, &ac_chr, &mut prev_cb);
            encode_du(&mut bw, &bcr, &cos_t, &q_chr, &dc_chr, &ac_chr, &mut prev_cr);
        }
    }
    bw.flush();
    out.extend_from_slice(&[0xFF, 0xD9]);
    Ok(out)
}
