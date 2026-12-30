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
use std::sync::OnceLock;

/// Bounded multi-core parallelism cap for pure-Rust image/texture/baking kernels (zero external crates).
pub const MAX_STUDIO_WORKERS: usize = 8;

/// Bounded row-parallel helper using `std::thread::scope` (automatically stays single-threaded on small buffers).
pub fn par_for_rows<T: Send, F>(buf: &mut [T], row_stride: usize, min_rows_for_par: usize, f: F)
where
    F: Fn(usize, &mut [T]) + Sync,
{
    if row_stride == 0 || buf.is_empty() {
        return;
    }
    let rows = buf.len() / row_stride;
    if rows < min_rows_for_par {
        for (y, row) in buf.chunks_exact_mut(row_stride).enumerate() {
            f(y, row);
        }
        return;
    }
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, MAX_STUDIO_WORKERS)
        .min(rows);
    if threads <= 1 {
        for (y, row) in buf.chunks_exact_mut(row_stride).enumerate() {
            f(y, row);
        }
        return;
    }
    let rows_per_chunk = rows.div_ceil(threads);
    let chunk_elems = rows_per_chunk * row_stride;
    let f_ref = &f;
    std::thread::scope(|s| {
        for (ci, chunk) in buf.chunks_mut(chunk_elems).enumerate() {
            let y_base = ci * rows_per_chunk;
            s.spawn(move || {
                for (dy, row) in chunk.chunks_exact_mut(row_stride).enumerate() {
                    f_ref(y_base + dy, row);
                }
            });
        }
    });
}

/// Bounded row-band parallel helper for separable vertical passes (passes `(y_start, band_slice)`
/// so each thread initializes its vertical halo once and sweeps its own contiguous row band
/// sequentially in L1/L2 cache with zero `unsafe`).
pub fn par_for_row_bands<T: Send, F>(buf: &mut [T], row_stride: usize, min_rows_for_par: usize, f: F)
where
    F: Fn(usize, &mut [T]) + Sync,
{
    if row_stride == 0 || buf.is_empty() {
        return;
    }
    let rows = buf.len() / row_stride;
    if rows < min_rows_for_par {
        f(0, buf);
        return;
    }
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, MAX_STUDIO_WORKERS)
        .min(rows);
    if threads <= 1 {
        f(0, buf);
        return;
    }
    let rows_per_chunk = rows.div_ceil(threads);
    let chunk_elems = rows_per_chunk * row_stride;
    let f_ref = &f;
    std::thread::scope(|s| {
        for (ci, chunk) in buf.chunks_mut(chunk_elems).enumerate() {
            let y_base = ci * rows_per_chunk;
            s.spawn(move || f_ref(y_base, chunk));
        }
    });
}

/// Bounded element-parallel indexed fill using `std::thread::scope` (zero external crates).
pub fn par_fill_indexed<T: Send, F>(dst: &mut [T], min_elems_for_par: usize, f: F)
where
    F: Fn(usize) -> T + Sync,
{
    let n = dst.len();
    if n == 0 {
        return;
    }
    let threads = if n < min_elems_for_par {
        1
    } else {
        std::thread::available_parallelism()
            .map(|k| k.get())
            .unwrap_or(1)
            .clamp(1, MAX_STUDIO_WORKERS)
    };
    if threads <= 1 {
        for (i, slot) in dst.iter_mut().enumerate() {
            *slot = f(i);
        }
        return;
    }
    let chunk = n.div_ceil(threads);
    let f_ref = &f;
    std::thread::scope(|s| {
        for (ci, slice) in dst.chunks_mut(chunk).enumerate() {
            let base = ci * chunk;
            s.spawn(move || {
                for (off, slot) in slice.iter_mut().enumerate() {
                    *slot = f_ref(base + off);
                }
            });
        }
    });
}

/// Panic-proof float clamp guarding against `NaN` values and inverted `lo > hi` bounds.
#[inline]
pub fn safe_clamp_f32(v: f32, lo: f32, hi: f32) -> f32 {
    let a = if lo.is_finite() { lo } else { 0.0 };
    let b = if hi.is_finite() { hi.max(a) } else { a };
    if !v.is_finite() {
        return a;
    }
    v.clamp(a, b)
}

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
        let lut = srgb_u8_to_linear_lut();
        let w = img.width as usize;
        let h = img.height as usize;
        let mut pixels = vec![[0.0_f32; 4]; w * h];
        let src = &img.pixels;
        par_for_rows(&mut pixels, w, 192, |y, dst_row| {
            let row_off = y * w * 4;
            for (x, slot) in dst_row.iter_mut().enumerate() {
                let o = row_off + x * 4;
                if o + 3 < src.len() {
                    *slot = [
                        lut[usize::from(src[o])],
                        lut[usize::from(src[o + 1])],
                        lut[usize::from(src[o + 2])],
                        f32::from(src[o + 3]) * (1.0 / 255.0),
                    ];
                }
            }
        });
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
        let mut out = vec![0u8; w * h * 4];
        let src = &self.pixels;
        par_for_rows(&mut out, w * 4, 192, |y, dst_row| {
            let row = y * w;
            let yu = y as u32;
            for x in 0..w {
                let p = src[row + x];
                let dither = ign_dither(x as u32, yu) * (1.0 / 255.0);
                let o = x * 4;
                dst_row[o] = float01_to_u8(linear_to_srgb(p[0]) + dither);
                dst_row[o + 1] = float01_to_u8(linear_to_srgb(p[1]) + dither);
                dst_row[o + 2] = float01_to_u8(linear_to_srgb(p[2]) + dither);
                dst_row[o + 3] = float01_to_u8(p[3]);
            }
        });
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
        if self.width == 0 || self.height == 0 || self.pixels.is_empty() {
            return [0.0, 0.0, 0.0, 0.0];
        }
        let cx = x.clamp(0, (self.width as i32) - 1) as usize;
        let cy = y.clamp(0, (self.height as i32) - 1) as usize;
        self.pixels
            .get(cy * (self.width as usize) + cx)
            .copied()
            .unwrap_or([0.0, 0.0, 0.0, 0.0])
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

// ── Color Space Conversions (Exact IEC 61966-2-1 LUT-Accelerated sRGB <-> Linear <-> Oklab) ──

#[inline]
fn srgb_u8_to_linear_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0.0_f32; 256];
        for (i, slot) in table.iter_mut().enumerate() {
            let x = (i as f32) / 255.0;
            *slot = if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            };
        }
        table
    })
}

const LINEAR_SRGB_LUT_STEPS: usize = 4096;

#[inline]
fn linear_to_srgb_lut() -> &'static [f32; LINEAR_SRGB_LUT_STEPS + 1] {
    static LUT: OnceLock<[f32; LINEAR_SRGB_LUT_STEPS + 1]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0.0_f32; LINEAR_SRGB_LUT_STEPS + 1];
        for (i, slot) in table.iter_mut().enumerate() {
            let x = (i as f32) / (LINEAR_SRGB_LUT_STEPS as f32);
            *slot = if x <= 0.003_130_8 {
                x * 12.92
            } else {
                1.055 * x.powf(1.0 / 2.4) - 0.055
            };
        }
        table
    })
}

const SRGB_TO_LINEAR_LUT_STEPS: usize = 1024;

#[inline]
fn srgb_to_linear_lut() -> &'static [f32; SRGB_TO_LINEAR_LUT_STEPS + 1] {
    static LUT: OnceLock<[f32; SRGB_TO_LINEAR_LUT_STEPS + 1]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0.0_f32; SRGB_TO_LINEAR_LUT_STEPS + 1];
        for (i, slot) in table.iter_mut().enumerate() {
            let x = (i as f32) / (SRGB_TO_LINEAR_LUT_STEPS as f32);
            *slot = if x <= 0.04045 {
                x * (1.0 / 12.92)
            } else {
                ((x + 0.055) * (1.0 / 1.055)).powf(2.4)
            };
        }
        table
    })
}

const EXP_NEG_LUT_STEPS: usize = 1024;
const EXP_NEG_LUT_MAX: f32 = 12.0;

#[inline]
fn exp_neg_lut() -> &'static [f32; EXP_NEG_LUT_STEPS + 1] {
    static LUT: OnceLock<[f32; EXP_NEG_LUT_STEPS + 1]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0.0_f32; EXP_NEG_LUT_STEPS + 1];
        let step = EXP_NEG_LUT_MAX / (EXP_NEG_LUT_STEPS as f32);
        for (i, slot) in table.iter_mut().enumerate() {
            *slot = (-(i as f32) * step).exp();
        }
        table
    })
}

/// Fast LUT-interpolated `exp(-x)` for non-negative `x` (max error `< 3e-5`, zero libm `expf` calls).
#[inline]
pub fn exp_neg_fast(x: f32) -> f32 {
    if !x.is_finite() || x <= 0.0 {
        return 1.0;
    }
    if x >= EXP_NEG_LUT_MAX {
        return 0.0;
    }
    let lut = exp_neg_lut();
    let scaled = x * ((EXP_NEG_LUT_STEPS as f32) / EXP_NEG_LUT_MAX);
    let idx = (scaled as usize).min(EXP_NEG_LUT_STEPS - 1);
    let frac = scaled - (idx as f32);
    lut[idx] + (lut[idx + 1] - lut[idx]) * frac
}

const POW22_LUT_STEPS: usize = 1024;

#[inline]
fn pow22_lut() -> &'static [f32; POW22_LUT_STEPS + 1] {
    static LUT: OnceLock<[f32; POW22_LUT_STEPS + 1]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut table = [0.0_f32; POW22_LUT_STEPS + 1];
        for (i, slot) in table.iter_mut().enumerate() {
            *slot = ((i as f32) / (POW22_LUT_STEPS as f32)).powf(2.2);
        }
        table
    })
}

/// Fast LUT-interpolated `x.powf(2.2)` on `[0.0, 1.0]` (zero libm `powf` calls).
#[inline]
pub fn pow22_fast(x: f32) -> f32 {
    if !x.is_finite() || x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let lut = pow22_lut();
    let scaled = x * (POW22_LUT_STEPS as f32);
    let idx = (scaled as usize).min(POW22_LUT_STEPS - 1);
    let frac = scaled - (idx as f32);
    lut[idx] + (lut[idx + 1] - lut[idx]) * frac
}

/// Exact-precision fast cube root for `x >= 0.0` (IEEE-754 initial guess + 2 Halley iterations;
/// relative error `< 2e-7`, ~5x faster than libm `cbrtf`).
#[inline]
fn fast_cbrt_pos(x: f32) -> f32 {
    if x <= 1e-30 || !x.is_finite() {
        return 0.0;
    }
    let mut y = f32::from_bits(x.to_bits() / 3 + 0x2a51_7d47);
    let y3 = y * y * y;
    y *= (y3 + 2.0 * x) / (2.0 * y3 + x);
    let y3 = y * y * y;
    y *= (y3 + 2.0 * x) / (2.0 * y3 + x);
    y
}

#[inline]
pub fn srgb_to_linear(c: f32) -> f32 {
    if !c.is_finite() || c <= 0.0 {
        return 0.0;
    }
    if c >= 1.0 {
        return 1.0;
    }
    if c <= 0.04045 {
        return c * (1.0 / 12.92);
    }
    let lut = srgb_to_linear_lut();
    let scaled = c * (SRGB_TO_LINEAR_LUT_STEPS as f32);
    let idx = (scaled as usize).min(SRGB_TO_LINEAR_LUT_STEPS - 1);
    let frac = scaled - (idx as f32);
    lut[idx] + (lut[idx + 1] - lut[idx]) * frac
}

#[inline]
pub fn srgb_u8_to_linear(v: u8) -> f32 {
    srgb_u8_to_linear_lut()[usize::from(v)]
}

#[inline]
pub fn linear_to_srgb(c: f32) -> f32 {
    if !c.is_finite() || c <= 0.0 {
        return 0.0;
    }
    if c >= 1.0 {
        return 1.0;
    }
    if c <= 0.003_130_8 {
        return c * 12.92;
    }
    let lut = linear_to_srgb_lut();
    let scaled = c * (LINEAR_SRGB_LUT_STEPS as f32);
    let idx = (scaled as usize).min(LINEAR_SRGB_LUT_STEPS - 1);
    let frac = scaled - (idx as f32);
    lut[idx] + (lut[idx + 1] - lut[idx]) * frac
}

#[inline]
pub fn linear_to_srgb_u8(c: f32) -> u8 {
    (linear_to_srgb(c) * 255.0 + 0.5).clamp(0.0, 255.0) as u8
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
    let l = fast_cbrt_pos(0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b);
    let m = fast_cbrt_pos(0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b);
    let s = fast_cbrt_pos(0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b);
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
    while pos + 2 <= bytes.len() {
        if bytes[pos] != 0xFF {
            break;
        }
        // Skip ITU-T T.81 0xFF marker fill bytes
        while pos + 1 < bytes.len() && bytes[pos + 1] == 0xFF {
            pos += 1;
        }
        if pos + 1 >= bytes.len() {
            break;
        }
        let marker = bytes[pos + 1];
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        // Standalone lengthless markers (RST0..RST7, TEM, SOI)
        if matches!(marker, 0x01 | 0xD0..=0xD8) {
            pos += 2;
            continue;
        }
        if pos + 4 > bytes.len() {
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
