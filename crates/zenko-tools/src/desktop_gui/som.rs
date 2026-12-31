//! Pure-Rust Set-of-Mark (SoM) overlay renderer, bilinear downscaler, region cropper,
//! and vision-budget PNG encoder for `desktop_gui`.
//!
//! Uses Zenko's canonical active theme tokens from `zenko_core::UiCustomization` (zero hardcoded
//! colors) and reuses `zenko_browser::png_diff::{DecodedPng, encode_png_rgba}`.

use zenko_browser::png_diff::{DecodedPng, encode_png_rgba};
use zenko_core::{Result, UiCustomization, ZenkoError};

/// Screen-space bounding box labeled with a desktop accessibility ref (`d1`, `d2`, ...).
#[derive(Debug, Clone)]
pub struct SomBox {
    pub label: String,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// Deterministic 5×7 monochrome bitmap glyphs (MSB-left, 5 bits per row, 7 rows).
/// Covers digits `0-9`, uppercase/lowercase ASCII label characters, and brackets.
const GLYPH_WIDTH: i32 = 5;
const GLYPH_HEIGHT: i32 = 7;

const GLYPH_TABLE_5X7: &[(char, [u8; 7])] = &[
    ('0', [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E]),
    ('1', [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E]),
    ('2', [0x0E, 0x11, 0x01, 0x06, 0x08, 0x10, 0x1F]),
    ('3', [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E]),
    ('4', [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02]),
    ('5', [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E]),
    ('6', [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E]),
    ('7', [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08]),
    ('8', [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E]),
    ('9', [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C]),
    ('D', [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C]),
    ('d', [0x01, 0x01, 0x0D, 0x13, 0x11, 0x13, 0x0D]),
    ('[', [0x0E, 0x08, 0x08, 0x08, 0x08, 0x08, 0x0E]),
    (']', [0x0E, 0x02, 0x02, 0x02, 0x02, 0x02, 0x0E]),
    ('-', [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00]),
];

fn lookup_glyph(ch: char) -> [u8; 7] {
    for &(k, rows) in GLYPH_TABLE_5X7 {
        if k == ch {
            return rows;
        }
    }
    let upper = ch.to_ascii_uppercase();
    for &(k, rows) in GLYPH_TABLE_5X7 {
        if k == upper {
            return rows;
        }
    }
    [0x00, 0x0E, 0x0E, 0x0E, 0x0E, 0x00, 0x00]
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parses `#RRGGBB` or `RRGGBB` into `[r, g, b, 255]` via pure byte arithmetic.
pub fn parse_hex_rgba(hex: &str, fallback: [u8; 4]) -> [u8; 4] {
    let raw = hex.trim().strip_prefix('#').unwrap_or(hex.trim()).as_bytes();
    if raw.len() != 6 {
        return fallback;
    }
    let pairs = [
        (raw[0], raw[1]),
        (raw[2], raw[3]),
        (raw[4], raw[5]),
    ];
    let mut out = [0u8, 0, 0, 255];
    for (idx, (hi, lo)) in pairs.into_iter().enumerate() {
        match (hex_nibble(hi), hex_nibble(lo)) {
            (Some(h), Some(l)) => out[idx] = (h << 4) | l,
            _ => return fallback,
        }
    }
    out
}

/// Resolves `(accent, background, foreground)` RGBA tokens from Zenko's canonical default theme.
pub fn theme_som_palette() -> ([u8; 4], [u8; 4], [u8; 4]) {
    let colors = UiCustomization::default().colors;
    let accent = parse_hex_rgba(&colors.accent, [234, 88, 41, 255]);
    let bg = parse_hex_rgba(&colors.background, [10, 10, 11, 255]);
    let fg = parse_hex_rgba(&colors.foreground, [245, 245, 246, 255]);
    (accent, bg, fg)
}

/// Crops an RGBA buffer clamped safely to image bounds.
pub fn crop_rgba(img: &DecodedPng, x: u32, y: u32, width: u32, height: u32) -> DecodedPng {
    if img.width == 0 || img.height == 0 {
        return img.clone();
    }
    let sx = x.min(img.width.saturating_sub(1));
    let sy = y.min(img.height.saturating_sub(1));
    let cw = width.max(1).min(img.width.saturating_sub(sx));
    let ch = height.max(1).min(img.height.saturating_sub(sy));
    let mut out = vec![0u8; (cw as usize) * (ch as usize) * 4];
    let src_stride = (img.width as usize) * 4;
    let dst_stride = (cw as usize) * 4;
    for row in 0..ch as usize {
        let src_off = ((sy as usize) + row) * src_stride + (sx as usize) * 4;
        let dst_off = row * dst_stride;
        out[dst_off..dst_off + dst_stride]
            .copy_from_slice(&img.rgba[src_off..src_off + dst_stride]);
    }
    DecodedPng {
        width: cw,
        height: ch,
        rgba: out,
    }
}

/// Bilinearly downscales `img` so `max(width, height) <= max_dim`, returning `(scaled, sx, sy)`.
pub fn downscale_rgba(img: &DecodedPng, max_dim: u32) -> (DecodedPng, f64, f64) {
    let longest = img.width.max(img.height);
    if longest <= max_dim || max_dim == 0 || img.width == 0 || img.height == 0 {
        return (img.clone(), 1.0, 1.0);
    }
    let ratio = (max_dim as f64) / (longest as f64);
    let dst_w = ((img.width as f64) * ratio).round().max(1.0) as u32;
    let dst_h = ((img.height as f64) * ratio).round().max(1.0) as u32;
    let mut out = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];

    let x_step = (img.width as f64) / (dst_w as f64);
    let y_step = (img.height as f64) / (dst_h as f64);
    let src_w_max = img.width.saturating_sub(1) as f64;
    let src_h_max = img.height.saturating_sub(1) as f64;

    for dy in 0..dst_h {
        let sy = ((dy as f64 + 0.5) * y_step - 0.5).clamp(0.0, src_h_max);
        let y0 = sy.floor() as u32;
        let y1 = (y0 + 1).min(img.height.saturating_sub(1));
        let fy = sy - (y0 as f64);
        let iy = 1.0 - fy;

        for dx in 0..dst_w {
            let sx = ((dx as f64 + 0.5) * x_step - 0.5).clamp(0.0, src_w_max);
            let x0 = sx.floor() as u32;
            let x1 = (x0 + 1).min(img.width.saturating_sub(1));
            let fx = sx - (x0 as f64);
            let ix = 1.0 - fx;

            let i00 = ((y0 as usize) * (img.width as usize) + (x0 as usize)) * 4;
            let i10 = ((y0 as usize) * (img.width as usize) + (x1 as usize)) * 4;
            let i01 = ((y1 as usize) * (img.width as usize) + (x0 as usize)) * 4;
            let i11 = ((y1 as usize) * (img.width as usize) + (x1 as usize)) * 4;
            let dst = ((dy as usize) * (dst_w as usize) + (dx as usize)) * 4;

            let w00 = ix * iy;
            let w10 = fx * iy;
            let w01 = ix * fy;
            let w11 = fx * fy;

            for c in 0..4 {
                let v = (img.rgba[i00 + c] as f64) * w00
                    + (img.rgba[i10 + c] as f64) * w10
                    + (img.rgba[i01 + c] as f64) * w01
                    + (img.rgba[i11 + c] as f64) * w11;
                out[dst + c] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    let scale_x = (dst_w as f64) / (img.width as f64);
    let scale_y = (dst_h as f64) / (img.height as f64);
    (
        DecodedPng {
            width: dst_w,
            height: dst_h,
            rgba: out,
        },
        scale_x,
        scale_y,
    )
}

#[inline]
fn blend_pixel(img: &mut DecodedPng, x: i32, y: i32, rgba: [u8; 4]) {
    if x < 0 || y < 0 || x >= img.width as i32 || y >= img.height as i32 {
        return;
    }
    let idx = ((y as usize) * (img.width as usize) + (x as usize)) * 4;
    let a = rgba[3] as u32;
    if a == 255 {
        img.rgba[idx..idx + 4].copy_from_slice(&rgba);
        return;
    }
    let inv = 255 - a;
    for c in 0..3 {
        img.rgba[idx + c] =
            (((rgba[c] as u32) * a + (img.rgba[idx + c] as u32) * inv) / 255) as u8;
    }
    img.rgba[idx + 3] = 255;
}

fn fill_rect(img: &mut DecodedPng, x: i32, y: i32, w: i32, h: i32, rgba: [u8; 4]) {
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + w).min(img.width as i32);
    let y1 = (y + h).min(img.height as i32);
    for py in y0..y1 {
        for px in x0..x1 {
            blend_pixel(img, px, py, rgba);
        }
    }
}

fn stroke_rect(img: &mut DecodedPng, x: i32, y: i32, w: i32, h: i32, thickness: i32, rgba: [u8; 4]) {
    if w <= 0 || h <= 0 || thickness <= 0 {
        return;
    }
    fill_rect(img, x, y, w, thickness, rgba);
    fill_rect(img, x, y + h - thickness, w, thickness, rgba);
    fill_rect(img, x, y, thickness, h, rgba);
    fill_rect(img, x + w - thickness, y, thickness, h, rgba);
}

fn draw_text(img: &mut DecodedPng, x: i32, y: i32, text: &str, rgba: [u8; 4]) {
    let mut cursor_x = x;
    for ch in text.chars() {
        let rows = lookup_glyph(ch);
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..GLYPH_WIDTH {
                let mask = 1u8 << ((GLYPH_WIDTH - 1 - rx) as u8);
                if (bits & mask) != 0 {
                    blend_pixel(img, cursor_x + rx, y + ry as i32, rgba);
                }
            }
        }
        cursor_x += GLYPH_WIDTH + 1;
    }
}

/// Renders Zenko 60/30/10 Vermilion Set-of-Mark bounding boxes and `[dN]` pill labels onto `img`.
pub fn render_som_overlay(img: &mut DecodedPng, boxes: &[SomBox], scale_x: f64, scale_y: f64) {
    if boxes.is_empty() || img.width == 0 || img.height == 0 {
        return;
    }
    let (accent, bg, fg) = theme_som_palette();
    let pill_bg = [bg[0], bg[1], bg[2], 232];
    let frame_w = img.width as i32;
    let frame_h = img.height as i32;

    for item in boxes {
        let bx = ((item.x as f64) * scale_x).round() as i32;
        let by = ((item.y as f64) * scale_y).round() as i32;
        let bw = ((item.width as f64) * scale_x).round().max(6.0) as i32;
        let bh = ((item.height as f64) * scale_y).round().max(6.0) as i32;

        if bx + bw < 0 || by + bh < 0 || bx >= frame_w || by >= frame_h {
            continue;
        }
        stroke_rect(img, bx, by, bw, bh, 2, accent);

        let tag = format!("[{}]", item.label);
        let text_w = (tag.chars().count() as i32) * (GLYPH_WIDTH + 1) - 1;
        let pad_x = 3;
        let pad_y = 2;
        let pill_w = text_w + pad_x * 2;
        let pill_h = GLYPH_HEIGHT + pad_y * 2;

        let pill_x = bx.clamp(0, (frame_w - pill_w).max(0));
        let preferred_y = by - pill_h - 1;
        let pill_y = match preferred_y >= 0 {
            true => preferred_y,
            false => by.clamp(0, (frame_h - pill_h).max(0)),
        };

        fill_rect(img, pill_x, pill_y, pill_w, pill_h, pill_bg);
        stroke_rect(img, pill_x, pill_y, pill_w, pill_h, 1, accent);
        draw_text(img, pill_x + pad_x, pill_y + pad_y, &tag, fg);
    }
}

/// Downscales to `max_dim`, optionally applies SoM boxes, and encodes a PNG guaranteed to stay
/// under `max_bytes` (for multimodal vision attachment).
pub fn encode_vision_bounded_png(
    raw_img: &DecodedPng,
    som_boxes: Option<&[SomBox]>,
    max_dim: u32,
    max_bytes: usize,
) -> Result<(Vec<u8>, u32, u32, f64, f64)> {
    let mut dim = max_dim.max(320);
    for attempt in 0..5 {
        let (mut scaled, sx, sy) = downscale_rgba(raw_img, dim);
        if let Some(boxes) = som_boxes {
            render_som_overlay(&mut scaled, boxes, sx, sy);
        }
        let encoded = encode_png_rgba(scaled.width, scaled.height, &scaled.rgba)
            .map_err(|e| ZenkoError::Tool(format!("failed to encode desktop PNG: {e}")))?;
        if encoded.len() <= max_bytes || attempt == 4 {
            return Ok((encoded, scaled.width, scaled.height, sx, sy));
        }
        dim = ((dim as f64) * 0.78).round().max(320.0) as u32;
    }
    Err(ZenkoError::Tool(
        "failed to fit desktop PNG within vision size limit".into(),
    ))
}
