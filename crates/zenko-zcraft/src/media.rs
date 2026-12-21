//! Pure-Rust raster image header inspection, aspect-ratio fitting, and OOXML/Krilla media
//! loading (PNG, JPEG, GIF, WebP) — zero extra crates, zero regex, zero `.unwrap()`.

use crate::constants::{MAX_EMBED_IMAGE_BYTES, lookup_image_mime};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RasterImageFormat {
    Png,
    Jpeg,
    Gif,
    Webp,
}

impl RasterImageFormat {
    pub const fn ext(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Gif => "gif",
            Self::Webp => "webp",
        }
    }

    pub fn content_type(self) -> &'static str {
        lookup_image_mime(self.ext()).unwrap_or("application/octet-stream")
    }

    /// Detects PNG, JPEG, GIF, or WebP from canonical magic bytes.
    pub fn detect(bytes: &[u8]) -> Option<Self> {
        if bytes.len() >= 8 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Self::Png)
        } else if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
            Some(Self::Jpeg)
        } else if bytes.len() >= 6 && (bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
            Some(Self::Gif)
        } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            Some(Self::Webp)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone)]
pub struct EmbeddedRasterImage {
    pub format: RasterImageFormat,
    pub bytes: Vec<u8>,
    pub width_px: u32,
    pub height_px: u32,
}

/// Parses format and exact pixel `(width, height)` directly from raw PNG/JPEG/GIF/WebP headers
/// without needing any heavy image-decoding crate.
pub fn parse_raster_image_bytes(bytes: &[u8]) -> Option<EmbeddedRasterImage> {
    if bytes.is_empty() || bytes.len() > MAX_EMBED_IMAGE_BYTES {
        return None;
    }
    let format = RasterImageFormat::detect(bytes)?;
    let (width_px, height_px) = match format {
        RasterImageFormat::Png => parse_png_dims(bytes)?,
        RasterImageFormat::Jpeg => parse_jpeg_dims(bytes)?,
        RasterImageFormat::Gif => parse_gif_dims(bytes)?,
        RasterImageFormat::Webp => parse_webp_dims(bytes)?,
    };
    if width_px == 0 || height_px == 0 {
        return None;
    }
    Some(EmbeddedRasterImage {
        format,
        bytes: bytes.to_vec(),
        width_px,
        height_px,
    })
}

/// Loads a bounded raster image file from disk for embedding into DOCX/PPTX/PDF.
pub fn load_embeddable_image(path: &str) -> Option<EmbeddedRasterImage> {
    let trimmed = path.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
    {
        return None;
    }
    let meta = std::fs::metadata(trimmed).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_EMBED_IMAGE_BYTES as u64 {
        return None;
    }
    let bytes = std::fs::read(trimmed).ok()?;
    parse_raster_image_bytes(&bytes)
}

/// Fits a raster image (96 DPI: `1 px = 0.75 pt`) inside `(max_w_pt, max_h_pt)` preserving
/// aspect ratio without upscaling tiny assets beyond their natural 96-DPI dimensions.
pub fn fit_image_no_upscale_pt(
    width_px: u32,
    height_px: u32,
    max_w_pt: f32,
    max_h_pt: f32,
) -> (f32, f32) {
    let nat_w = (width_px as f32 * 0.75).max(1.0);
    let nat_h = (height_px as f32 * 0.75).max(1.0);
    let scale = (max_w_pt / nat_w).min(max_h_pt / nat_h).min(1.0);
    ((nat_w * scale).max(12.0), (nat_h * scale).max(12.0))
}

/// Fits a raster image to fill `(box_w_pt, box_h_pt)` cleanly while preserving exact aspect ratio
/// (used for PowerPoint slide picture frames).
pub fn fit_image_contain_pt(
    width_px: u32,
    height_px: u32,
    box_w_pt: f32,
    box_h_pt: f32,
) -> (f32, f32) {
    let w = (width_px as f32).max(1.0);
    let h = (height_px as f32).max(1.0);
    let scale = (box_w_pt / w).min(box_h_pt / h);
    ((w * scale).max(12.0), (h * scale).max(12.0))
}

/// Converts raw PNG/JPEG/GIF/WebP bytes into a `krilla::image::Image` for vector PDF rendering.
pub fn decode_krilla_image(bytes: Vec<u8>) -> Option<krilla::image::Image> {
    let format = RasterImageFormat::detect(&bytes)?;
    let data: krilla::Data = Arc::new(bytes).into();
    match format {
        RasterImageFormat::Png => krilla::image::Image::from_png(data, true).ok(),
        RasterImageFormat::Jpeg => krilla::image::Image::from_jpeg(data, true).ok(),
        RasterImageFormat::Gif => krilla::image::Image::from_gif(data, true).ok(),
        RasterImageFormat::Webp => krilla::image::Image::from_webp(data, true).ok(),
    }
}

fn parse_png_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    Some((w, h))
}

fn parse_gif_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 10 {
        return None;
    }
    let w = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
    let h = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
    Some((w, h))
}

fn parse_jpeg_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2usize;
    while i + 4 < bytes.len() {
        while i < bytes.len() && bytes[i] != 0xFF {
            i += 1;
        }
        while i < bytes.len() && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let marker = bytes[i];
        i += 1;
        match marker {
            0xD8 | 0x01 | 0xD0..=0xD7 => continue,
            0xD9 | 0xDA => break,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => {
                if i + 7 <= bytes.len() {
                    let h = u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]) as u32;
                    let w = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                    return Some((w, h));
                }
                break;
            }
            _ => {
                if i + 2 > bytes.len() {
                    break;
                }
                let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
                if seg_len < 2 {
                    break;
                }
                i = i.saturating_add(seg_len);
            }
        }
    }
    None
}

fn parse_webp_dims(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 25 {
        return None;
    }
    match &bytes[12..16] {
        b"VP8X" if bytes.len() >= 30 => {
            let w = (u32::from_le_bytes([bytes[24], bytes[25], bytes[26], 0])) + 1;
            let h = (u32::from_le_bytes([bytes[27], bytes[28], bytes[29], 0])) + 1;
            Some((w, h))
        }
        b"VP8 " if bytes.len() >= 30 && bytes[23..26] == [0x9D, 0x01, 0x2A] => {
            let w = (u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3FFF) as u32;
            let h = (u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3FFF) as u32;
            Some((w, h))
        }
        b"VP8L" if bytes.len() >= 25 && bytes[20] == 0x2F => {
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            let w = (bits & 0x3FFF) + 1;
            let h = ((bits >> 14) & 0x3FFF) + 1;
            Some((w, h))
        }
        _ => None,
    }
}
