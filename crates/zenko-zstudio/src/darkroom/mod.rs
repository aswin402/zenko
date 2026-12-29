//! LightCraft-inspired 32-bit Scene-Referred Linear Photo Darkroom Engine (100% pure Rust).
//!
//! Modular architecture:
//! - `mod`: 32-bit float linear `LinearImageF32`, exact sRGB/Linear/Oklab/OkLCh color math,
//!   IGN 8-bit dithering, 16-bit PNG export, and native pure-Rust JPEG + EXIF orientation decoding
//! - `tone_color`: Highlights/Shadows/Whites/Blacks + 4-split Parametric Tone Curve, 8-band OkLCh
//!   HSL selective color mixer with skin-tone protection, and 3-way luma-qualified Color Wheels
//! - `optics`: He et al. O(N) Guided Filter Clarity & Texture, Dark-Channel Prior Dehaze,
//!   edge-preserving 2D luma/chroma Denoise, PatchMatch + Poisson Membrane Inpainting, Lanczos3
//!   resampling, arbitrary-angle Straighten, Lens Distortion/CA/Keystone correction, Smart Sharpen,
//!   Highlight-Priority Vignette, and resolution-independent Film Grain
//! - `masking_hdr_scopes`: Composable Linear/Radial/Luminance/Color-Range/Polygon local masks,
//!   Mertens multi-exposure HDR fusion, and RGB Parade / Waveform / Vectorscope analysis + render

pub mod io_formats;
pub mod linear_ops;
pub mod masking_hdr_scopes;
pub mod optics;
pub mod tone_color;

pub use io_formats::{
    decode_hdr_rgbe, decode_image_linear_f32, decode_tiff_linear_f32, encode_hdr_rgbe,
    encode_jpeg_baseline, encode_tiff_linear,
};
pub use linear_ops::{
    COLOR_GRADE_PRESET_TABLE, ColorGradePresetDescriptor, add_border_linear_f32,
    adjust_linear_f32, apply_auto_levels_linear_f32, apply_chroma_key_linear_f32,
    apply_color_grade_linear_f32, apply_curves_linear_f32, apply_duotone_linear_f32,
    apply_film_grain_linear_f32, apply_levels_linear_f32, apply_lut3d_linear_f32,
    apply_rounded_corners_linear_f32, apply_vignette_linear_f32, bake_ops_to_cube_lut,
    build_curve_lut_f32, composite_layer_linear_f32, crop_linear_f32, flip_linear_f32,
    gaussian_blur_linear_f32, is_lut_bakeable_op, resize_linear_f32, resolve_color_grade_preset,
    rgba_overlay_to_linear, rotate_90s_linear_f32, trim_linear_f32, unsharp_mask_linear_f32,
};

pub use masking_hdr_scopes::{
    MaskCombineOp, MaskLayerSpec, MaskShapeSpec, MaskSpec, PhotoScopesReport,
    compute_photo_scopes, evaluate_mask_f32, fuse_exposure_bracket_mertens, render_scopes_rgba,
};
pub use optics::{
    InpaintMode, InpaintRegion, LensCorrectionSpec, apply_clarity_and_texture,
    apply_crystal_grain_f32, apply_dehaze, apply_denoise_2d, apply_highlight_vignette_f32,
    apply_inpaint_regions, apply_lens_correction_f32, apply_smart_sharpen_f32,
    resize_lanczos3_f32, rotate_arbitrary_f32,
};
pub use tone_color::{
    ColorWheelAdjust, ColorWheelsSpec, HslBandAdjust, HslColorMixerSpec, ToneRecoverySpec,
    apply_chroma_key_despill_f32, apply_color_wheels_f32, apply_hsl_mixer_f32,
    apply_tone_recovery_f32,
};

use crate::constants::{MAX_CANVAS_DIM, MAX_CANVAS_PIXELS};
use crate::error::{ZStudioError, ZStudioResult};
use crate::photo_ops::RgbaImage;
use std::io::Cursor;

/// Bounded darkroom safety caps (zero magic numbers scattered across modules).
pub const MAX_GUIDED_RADIUS: usize = 64;
pub const MAX_INPAINT_REGIONS: usize = 32;
pub const MAX_INPAINT_ITERS: usize = 48;
pub const MAX_MASK_LAYERS: usize = 16;
pub const MAX_HDR_BRACKETS: usize = 8;

/// Scene-referred 32-bit floating-point linear-light RGBA working buffer.
/// RGB channels hold linear light (allowing headroom > 1.0 before final output roll-off/dithering);
/// alpha is straight in `[0.0, 1.0]`.
#[derive(Debug, Clone)]
pub struct LinearImageF32 {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[f32; 4]>,
}

impl LinearImageF32 {
    pub fn new_zeroed(width: u32, height: u32) -> ZStudioResult<Self> {
        validate_darkroom_dims(width, height)?;
        Ok(Self {
            width,
            height,
            pixels: vec![[0.0, 0.0, 0.0, 1.0]; (width as usize) * (height as usize)],
        })
    }

    pub fn from_rgba8(img: &RgbaImage) -> Self {
        let mut pixels = Vec::with_capacity((img.width as usize) * (img.height as usize));
        for px in img.pixels.chunks_exact(4) {
            pixels.push([
                srgb_u8_to_linear(px[0]),
                srgb_u8_to_linear(px[1]),
                srgb_u8_to_linear(px[2]),
                f32::from(px[3]) / 255.0,
            ]);
        }
        Self {
            width: img.width,
            height: img.height,
            pixels,
        }
    }

    /// Converts back to straight 8-bit sRGB RGBA with Interleaved Gradient Noise (IGN) dithering
    /// to eliminate dark-shadow gradient banding.
    pub fn to_rgba8(&self) -> RgbaImage {
        let w = self.width as usize;
        let h = self.height as usize;
        let mut out = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let p = self.pixels[row + x];
                let dither = ign_dither(x as u32, y as u32) / 255.0;
                out.push(float01_to_u8(linear_to_srgb(p[0]) + dither));
                out.push(float01_to_u8(linear_to_srgb(p[1]) + dither));
                out.push(float01_to_u8(linear_to_srgb(p[2]) + dither));
                out.push(float01_to_u8(p[3]));
            }
        }
        RgbaImage {
            width: self.width,
            height: self.height,
            pixels: out,
        }
    }

    /// Encodes this 32-bit float buffer as a true 16-bit-per-channel PNG (zero 8-bit quantization).
    pub fn encode_png_16bit(&self) -> ZStudioResult<Vec<u8>> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, self.width, self.height);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Sixteen);
            let mut writer = enc
                .write_header()
                .map_err(|e| ZStudioError::render(format!("16-bit PNG header failed: {e}")))?;
            let mut raw = Vec::with_capacity(self.pixels.len() * 8);
            for p in &self.pixels {
                let vals = [
                    float01_to_u16(linear_to_srgb(p[0])),
                    float01_to_u16(linear_to_srgb(p[1])),
                    float01_to_u16(linear_to_srgb(p[2])),
                    float01_to_u16(p[3]),
                ];
                for v in vals {
                    raw.extend_from_slice(&v.to_be_bytes());
                }
            }
            writer
                .write_image_data(&raw)
                .map_err(|e| ZStudioError::render(format!("16-bit PNG encode failed: {e}")))?;
        }
        Ok(out)
    }

    #[inline]
    pub fn get_clamped(&self, x: i32, y: i32) -> [f32; 4] {
        let cx = x.clamp(0, (self.width as i32) - 1) as usize;
        let cy = y.clamp(0, (self.height as i32) - 1) as usize;
        self.pixels[cy * (self.width as usize) + cx]
    }

    /// Blends `edited` onto `self` per-pixel using a `[0.0, 1.0]` local adjustment mask.
    pub fn blend_with_mask(&mut self, edited: &Self, mask: &[f32]) {
        if self.width != edited.width
            || self.height != edited.height
            || mask.len() != self.pixels.len()
        {
            return;
        }
        for ((dst, src), &m) in self
            .pixels
            .iter_mut()
            .zip(edited.pixels.iter())
            .zip(mask.iter())
        {
            let w = m.clamp(0.0, 1.0);
            if w <= 1e-6 {
                continue;
            }
            let inv = 1.0 - w;
            dst[0] = dst[0] * inv + src[0] * w;
            dst[1] = dst[1] * inv + src[1] * w;
            dst[2] = dst[2] * inv + src[2] * w;
            dst[3] = dst[3] * inv + src[3] * w;
        }
    }
}

pub(crate) fn validate_darkroom_dims(width: u32, height: u32) -> ZStudioResult<()> {
    if width == 0 || height == 0 {
        return Err(ZStudioError::DimensionLimit {
            message: "image dimensions must be >= 1x1".into(),
        });
    }
    if width > MAX_CANVAS_DIM || height > MAX_CANVAS_DIM {
        return Err(ZStudioError::DimensionLimit {
            message: format!(
                "image dimensions {width}x{height} exceed max {MAX_CANVAS_DIM}x{MAX_CANVAS_DIM}"
            ),
        });
    }
    if u64::from(width) * u64::from(height) > MAX_CANVAS_PIXELS {
        return Err(ZStudioError::DimensionLimit {
            message: format!("image pixel area {width}x{height} exceeds max {MAX_CANVAS_PIXELS}"),
        });
    }
    Ok(())
}

// ── Color Space Conversions (Exact sRGB <-> Linear <-> Oklab <-> OkLCh) ─────

#[inline]
pub fn srgb_to_linear(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
pub fn srgb_u8_to_linear(v: u8) -> f32 {
    srgb_to_linear(f32::from(v) / 255.0)
}

#[inline]
pub fn linear_to_srgb(c: f32) -> f32 {
    let x = c.clamp(0.0, 1.0);
    if x <= 0.003_130_8 {
        x * 12.92
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

#[inline]
pub fn linear_luma(rgb: [f32; 3]) -> f32 {
    (0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2]).max(0.0)
}

/// Converts linear Rec.709 RGB to Björn Ottosson Oklab `(L, a, b)`.
#[inline]
pub fn linear_rgb_to_oklab(rgb: [f32; 3]) -> [f32; 3] {
    let r = rgb[0].max(0.0);
    let g = rgb[1].max(0.0);
    let b = rgb[2].max(0.0);
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

/// Converts Oklab `(L, a, b)` back to linear Rec.709 RGB (allowing HDR headroom >= 0.0).
#[inline]
pub fn oklab_to_linear_rgb(lab: [f32; 3]) -> [f32; 3] {
    let l_ = lab[0] + 0.396_337_78 * lab[1] + 0.215_803_76 * lab[2];
    let m_ = lab[0] - 0.105_561_346 * lab[1] - 0.063_854_17 * lab[2];
    let s_ = lab[0] - 0.089_484_18 * lab[1] - 1.291_485_5 * lab[2];
    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;
    [
        (4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s).max(0.0),
        (-1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s).max(0.0),
        (-0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s).max(0.0),
    ]
}

/// Converts Oklab `(L, a, b)` to cylindrical perceptual OkLCh `(L, C, h_deg in [0, 360))`.
#[inline]
pub fn oklab_to_oklch(lab: [f32; 3]) -> [f32; 3] {
    let c = lab[1].hypot(lab[2]);
    let h = lab[2].atan2(lab[1]).to_degrees().rem_euclid(360.0);
    [lab[0], c, h]
}

/// Converts cylindrical OkLCh `(L, C, h_deg)` back to Oklab `(L, a, b)`.
#[inline]
pub fn oklch_to_oklab(lch: [f32; 3]) -> [f32; 3] {
    let rad = lch[2].to_radians();
    let (s, c) = rad.sin_cos();
    [lch[0], lch[1] * c, lch[1] * s]
}

#[inline]
fn ign_dither(x: u32, y: u32) -> f32 {
    let v = (52.982_918_9_f32
        * ((x as f32 * 0.067_110_56_f32 + y as f32 * 0.005_837_15_f32).fract()))
    .fract();
    v - 0.5
}

#[inline]
fn float01_to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[inline]
fn float01_to_u16(v: f32) -> u16 {
    (v.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16
}

/// Smooth angular distance in degrees in `[0, 180]`.
#[inline]
pub fn hue_distance_deg(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    if d > 180.0 { 360.0 - d } else { d }
}

/// Periodic smoothstep for angular hue masks.
#[inline]
pub fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if span.abs() < 1e-7 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / span).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ── Pure-Rust JPEG Decoding (zune-jpeg) + EXIF Orientation Auto-Rotate ──────

/// Parses JPEG APP1 EXIF IFD0 Orientation tag (`0x0112`, values `1..=8`) with zero external crates.
pub fn parse_jpeg_exif_orientation(bytes: &[u8]) -> u16 {
    if bytes.len() < 16 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return 1;
    }
    let mut pos = 2usize;
    while pos + 4 <= bytes.len() {
        if bytes[pos] != 0xFF {
            break;
        }
        let marker = bytes[pos + 1];
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[pos + 2], bytes[pos + 3]]) as usize;
        if seg_len < 2 || pos + 2 + seg_len > bytes.len() {
            break;
        }
        if marker == 0xE1 && seg_len >= 16 {
            let seg = &bytes[pos + 4..pos + 2 + seg_len];
            if seg.starts_with(b"Exif\0\0") && seg.len() >= 14 {
                let tiff = &seg[6..];
                let little = match &tiff[0..2] {
                    b"II" => true,
                    b"MM" => false,
                    _ => return 1,
                };
                let read_u16 = |off: usize| -> Option<u16> {
                    let b = tiff.get(off..off + 2)?;
                    Some(if little {
                        u16::from_le_bytes([b[0], b[1]])
                    } else {
                        u16::from_be_bytes([b[0], b[1]])
                    })
                };
                let read_u32 = |off: usize| -> Option<u32> {
                    let b = tiff.get(off..off + 4)?;
                    Some(if little {
                        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
                    } else {
                        u32::from_be_bytes([b[0], b[1], b[2], b[3]])
                    })
                };
                let Some(ifd_off) = read_u32(4).map(|v| v as usize) else {
                    return 1;
                };
                let Some(entry_count) = read_u16(ifd_off).map(usize::from) else {
                    return 1;
                };
                for i in 0..entry_count.min(64) {
                    let e_off = ifd_off + 2 + i * 12;
                    if read_u16(e_off) == Some(0x0112)
                        && let Some(orient) = read_u16(e_off + 8)
                        && (1..=8).contains(&orient)
                    {
                        return orient;
                    }
                }
            }
        }
        pos += 2 + seg_len;
    }
    1
}

/// Applies EXIF Orientation transform (`1..=8`) cleanly to an `RgbaImage`.
pub fn apply_exif_orientation(img: RgbaImage, orientation: u16) -> RgbaImage {
    if orientation <= 1 || orientation > 8 {
        return img;
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let swap_dims = matches!(orientation, 5..=8);
    let (ow, oh) = if swap_dims { (h, w) } else { (w, h) };
    let mut out = vec![0u8; ow * oh * 4];

    for sy in 0..h {
        for sx in 0..w {
            let (dx, dy) = match orientation {
                2 => (w - 1 - sx, sy),
                3 => (w - 1 - sx, h - 1 - sy),
                4 => (sx, h - 1 - sy),
                5 => (sy, sx),
                6 => (h - 1 - sy, sx),
                7 => (h - 1 - sy, w - 1 - sx),
                8 => (sy, w - 1 - sx),
                _ => (sx, sy),
            };
            let s_off = (sy * w + sx) * 4;
            let d_off = (dy * ow + dx) * 4;
            out[d_off..d_off + 4].copy_from_slice(&img.pixels[s_off..s_off + 4]);
        }
    }

    RgbaImage {
        width: ow as u32,
        height: oh as u32,
        pixels: out,
    }
}

/// Decodes baseline/progressive JPEG directly in 100% pure Rust via `zune-jpeg` with automatic
/// EXIF orientation correction (zero `ffmpeg` dependency).
pub fn decode_jpeg_rgba_pure_rust(bytes: &[u8]) -> ZStudioResult<RgbaImage> {
    let orientation = parse_jpeg_exif_orientation(bytes);
    let mut decoder = zune_jpeg::JpegDecoder::new(Cursor::new(bytes));
    decoder
        .decode_headers()
        .map_err(|e| ZStudioError::render(format!("JPEG header decode failed: {e:?}")))?;
    let Some((width, height)) = decoder.dimensions() else {
        return Err(ZStudioError::render("JPEG missing dimensions"));
    };
    validate_darkroom_dims(width as u32, height as u32)?;
    let raw = decoder
        .decode()
        .map_err(|e| ZStudioError::render(format!("JPEG pixel decode failed: {e:?}")))?;

    let npix = width * height;
    let rgba = if raw.len() == npix * 3 {
        let mut buf = Vec::with_capacity(npix * 4);
        for px in raw.chunks_exact(3) {
            buf.extend_from_slice(&[px[0], px[1], px[2], 255]);
        }
        buf
    } else if raw.len() == npix {
        let mut buf = Vec::with_capacity(npix * 4);
        for &g in &raw {
            buf.extend_from_slice(&[g, g, g, 255]);
        }
        buf
    } else if raw.len() == npix * 4 {
        raw
    } else {
        return Err(ZStudioError::render(format!(
            "unexpected JPEG output byte length {} for {}x{}",
            raw.len(),
            width,
            height
        )));
    };

    let img = RgbaImage::from_raw(width as u32, height as u32, rgba)?;
    Ok(apply_exif_orientation(img, orientation))
}
