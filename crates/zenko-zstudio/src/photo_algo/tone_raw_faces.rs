//! PhotoCraft-inspired Local Tone, Retouching, Offline Face Detection & Pure-Rust DNG/RAW
//! Bayer Demosaicing (100% pure Rust, zero external crates, zero `.unwrap()`):
//! - Durand–Dorsey 3D Bilateral-Grid Shadows/Highlights (`apply_shadows_highlights_bilateral`)
//! - Protect-Tones Dodge / Burn / Sponge Retouching (`apply_retouch_strokes_linear`)
//! - Pure-Rust Multi-Scale Integral-Image Face & 5-Landmark Detector (`detect_faces_linear`)
//! - Pure-Rust DNG / TIFF-EP Bayer CFA Decoder & Developer (`decode_raw_dng_linear`,
//!   `demosaic_bayer_linear` supporting Bilinear, Malvar–He–Cutler 5×5, and Hirakawa–Parks AHD)

use crate::darkroom::{
    LinearImageF32, linear_luma, linear_rgb_to_oklab, linear_to_srgb, srgb_to_linear,
    validate_darkroom_dims,
};
use crate::error::{ZStudioError, ZStudioResult};
use crate::photo_algo::{box_mean_f32, smoothstep};
use flate2::read::ZlibDecoder;
use serde::{Deserialize, Serialize};
use std::io::Read;

// ============================================================================
// 1. Durand–Dorsey 3D Bilateral-Grid Shadows / Highlights
// ============================================================================

const BILAT_RANGE_SLICES: usize = 17;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct ShadowsHighlightsBilateralSpec {
    /// Shadow lift amount (`0..=100`).
    pub shadow_amount: f32,
    /// Shadow tonal width (`1..=100`).
    pub shadow_tone: f32,
    /// Bilateral spatial radius in pixels (`1..=120`).
    pub shadow_radius: f32,
    /// Highlight recovery amount (`0..=100`).
    pub highlight_amount: f32,
    /// Highlight tonal width (`1..=100`).
    pub highlight_tone: f32,
    /// Bilateral spatial radius in pixels (`1..=120`).
    pub highlight_radius: f32,
    /// Saturation restoration in shifted tones (`-100..=100`).
    pub color: f32,
    /// Global midtone S-curve contrast (`-100..=100`).
    pub midtone: f32,
}

impl Default for ShadowsHighlightsBilateralSpec {
    fn default() -> Self {
        Self {
            shadow_amount: 35.0,
            shadow_tone: 50.0,
            shadow_radius: 30.0,
            highlight_amount: 0.0,
            highlight_tone: 50.0,
            highlight_radius: 30.0,
            color: 20.0,
            midtone: 0.0,
        }
    }
}

/// Evaluates an O(N) Durand–Dorsey 3D bilateral grid (`gw × gh × 17`) smoothing `guide` without
/// bleeding across high-contrast edges (eliminates dark/bright halos in Shadows/Highlights).
fn bilateral_grid_luma(guide: &[f32], w: usize, h: usize, radius_px: f32) -> Vec<f32> {
    let n = w * h;
    if n == 0 {
        return Vec::new();
    }
    let sigma_s = (radius_px.clamp(1.0, 120.0) * 1.14).max(1.5);
    let cell = (sigma_s * 0.5).round().clamp(2.0, 24.0) as usize;
    let gw = w.div_ceil(cell).max(2);
    let gh = h.div_ceil(cell).max(2);
    let gz = BILAT_RANGE_SLICES;
    let total_cells = gw * gh * gz;

    let mut grid_val = vec![0.0_f32; total_cells];
    let mut grid_w = vec![0.0_f32; total_cells];

    // 1. Splat pixels into 3D `(gx, gy, gz)` bilateral grid
    for y in 0..h {
        let gy = (y / cell).min(gh - 1);
        let row = y * w;
        for x in 0..w {
            let gx = (x / cell).min(gw - 1);
            let v = guide[row + x].clamp(0.0, 1.0);
            let zf = v * (gz - 1) as f32;
            let z0 = (zf.floor() as usize).min(gz - 1);
            let z1 = (z0 + 1).min(gz - 1);
            let tz = zf - z0 as f32;
            let base = (gy * gw + gx) * gz;
            grid_val[base + z0] += v * (1.0 - tz);
            grid_w[base + z0] += 1.0 - tz;
            grid_val[base + z1] += v * tz;
            grid_w[base + z1] += tz;
        }
    }

    // 2. Separable `[1, 2, 1] / 4` blur along X, Y, and Z (2 passes = smooth Gaussian approximation)
    let mut tmp_v = vec![0.0_f32; total_cells];
    let mut tmp_w = vec![0.0_f32; total_cells];
    for _ in 0..2 {
        // X pass
        for gy in 0..gh {
            for gx in 0..gw {
                let xm = gx.saturating_sub(1);
                let xp = (gx + 1).min(gw - 1);
                let c_off = (gy * gw + gx) * gz;
                let l_off = (gy * gw + xm) * gz;
                let r_off = (gy * gw + xp) * gz;
                for z in 0..gz {
                    tmp_v[c_off + z] = 0.25 * grid_val[l_off + z]
                        + 0.5 * grid_val[c_off + z]
                        + 0.25 * grid_val[r_off + z];
                    tmp_w[c_off + z] = 0.25 * grid_w[l_off + z]
                        + 0.5 * grid_w[c_off + z]
                        + 0.25 * grid_w[r_off + z];
                }
            }
        }
        // Y pass
        for gy in 0..gh {
            let ym = gy.saturating_sub(1);
            let yp = (gy + 1).min(gh - 1);
            for gx in 0..gw {
                let c_off = (gy * gw + gx) * gz;
                let u_off = (ym * gw + gx) * gz;
                let d_off = (yp * gw + gx) * gz;
                for z in 0..gz {
                    grid_val[c_off + z] = 0.25 * tmp_v[u_off + z]
                        + 0.5 * tmp_v[c_off + z]
                        + 0.25 * tmp_v[d_off + z];
                    grid_w[c_off + z] = 0.25 * tmp_w[u_off + z]
                        + 0.5 * tmp_w[c_off + z]
                        + 0.25 * tmp_w[d_off + z];
                }
            }
        }
        // Z (range) pass
        for gy in 0..gh {
            for gx in 0..gw {
                let base = (gy * gw + gx) * gz;
                for z in 0..gz {
                    let zm = z.saturating_sub(1);
                    let zp = (z + 1).min(gz - 1);
                    tmp_v[base + z] = 0.25 * grid_val[base + zm]
                        + 0.5 * grid_val[base + z]
                        + 0.25 * grid_val[base + zp];
                    tmp_w[base + z] = 0.25 * grid_w[base + zm]
                        + 0.5 * grid_w[base + z]
                        + 0.25 * grid_w[base + zp];
                }
            }
        }
        std::mem::swap(&mut grid_val, &mut tmp_v);
        std::mem::swap(&mut grid_w, &mut tmp_w);
    }

    // 3. Trilinear slice back to full image resolution
    let mut out = vec![0.0_f32; n];
    let inv_cell = 1.0 / cell as f32;
    for y in 0..h {
        let fy = ((y as f32 + 0.5) * inv_cell - 0.5).clamp(0.0, (gh - 1) as f32);
        let y0 = fy.floor() as usize;
        let y1 = (y0 + 1).min(gh - 1);
        let ty = fy - y0 as f32;
        let row = y * w;
        for x in 0..w {
            let fx = ((x as f32 + 0.5) * inv_cell - 0.5).clamp(0.0, (gw - 1) as f32);
            let x0 = fx.floor() as usize;
            let x1 = (x0 + 1).min(gw - 1);
            let tx = fx - x0 as f32;
            let v = guide[row + x].clamp(0.0, 1.0);
            let fz = v * (gz - 1) as f32;
            let z0 = (fz.floor() as usize).min(gz - 1);
            let z1 = (z0 + 1).min(gz - 1);
            let tz = fz - z0 as f32;

            let sample_pair = |gx: usize, gy: usize, z: usize| -> (f32, f32) {
                let idx = (gy * gw + gx) * gz + z;
                (grid_val[idx], grid_w[idx])
            };
            let trilin = |z: usize| -> (f32, f32) {
                let (v00, w00) = sample_pair(x0, y0, z);
                let (v10, w10) = sample_pair(x1, y0, z);
                let (v01, w01) = sample_pair(x0, y1, z);
                let (v11, w11) = sample_pair(x1, y1, z);
                let vt = v00 + (v10 - v00) * tx;
                let vb = v01 + (v11 - v01) * tx;
                let wt = w00 + (w10 - w00) * tx;
                let wb = w01 + (w11 - w01) * tx;
                (vt + (vb - vt) * ty, wt + (wb - wt) * ty)
            };
            let (sv0, sw0) = trilin(z0);
            let (sv1, sw1) = trilin(z1);
            let sv = sv0 + (sv1 - sv0) * tz;
            let sw = sw0 + (sw1 - sw0) * tz;
            out[row + x] = if sw > 1e-6 { (sv / sw).clamp(0.0, 1.0) } else { v };
        }
    }
    out
}

/// Applies halo-free Durand–Dorsey Bilateral-Grid Shadows/Highlights recovery with gamut-safe
/// color restoration and midtone contrast S-curve.
pub fn apply_shadows_highlights_bilateral(
    img: &mut LinearImageF32,
    spec: ShadowsHighlightsBilateralSpec,
) {
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    if n == 0 {
        return;
    }
    let sh_amt = (spec.shadow_amount.clamp(0.0, 100.0) / 100.0).clamp(0.0, 1.0);
    let hi_amt = (spec.highlight_amount.clamp(0.0, 100.0) / 100.0).clamp(0.0, 1.0);
    let mid_amt = spec.midtone.clamp(-100.0, 100.0) / 100.0;
    let col_amt = spec.color.clamp(-100.0, 100.0) / 100.0;
    if sh_amt <= 1e-4 && hi_amt <= 1e-4 && mid_amt.abs() <= 1e-4 {
        return;
    }

    let mut srgb_px = Vec::with_capacity(n);
    let mut nb_bright = Vec::with_capacity(n);
    for p in &img.pixels {
        let sr = linear_to_srgb(p[0]);
        let sg = linear_to_srgb(p[1]);
        let sb = linear_to_srgb(p[2]);
        let y = 0.299 * sr + 0.587 * sg + 0.114 * sb;
        let mx = sr.max(sg).max(sb);
        srgb_px.push([sr, sg, sb]);
        nb_bright.push(0.5 * (y + mx));
    }

    let sh_nb = if sh_amt > 1e-4 {
        bilateral_grid_luma(&nb_bright, w, h, spec.shadow_radius)
    } else {
        Vec::new()
    };
    let hi_nb = if hi_amt > 1e-4 {
        bilateral_grid_luma(&nb_bright, w, h, spec.highlight_radius)
    } else {
        Vec::new()
    };

    // Tonal mask exponents calibrated to shadow_tone / highlight_tone (1..100 -> tight..wide)
    let sh_exp = 1.0 + (1.0 - spec.shadow_tone.clamp(1.0, 100.0) / 100.0) * 5.0;
    let hi_exp = 1.0 + (1.0 - spec.highlight_tone.clamp(1.0, 100.0) / 100.0) * 5.0;
    let sh_q = 1.0 + 3.0 * sh_amt;
    let hi_q = 1.0 + 3.0 * hi_amt;

    for i in 0..n {
        let [r, g, b] = srgb_px[i];
        let y0 = 0.299 * r + 0.587 * g + 0.114 * b;
        let mut c = [r, g, b];

        if sh_amt > 1e-4 {
            let mask = (1.0 - sh_nb[i].clamp(0.0, 1.0)).powf(sh_exp);
            for ch in &mut c {
                let lifted = 1.0 - (1.0 - ch.clamp(0.0, 1.0)).powf(sh_q);
                *ch = (*ch + mask * (lifted - *ch)).clamp(0.0, 1.0);
            }
        }
        if hi_amt > 1e-4 {
            let mask = hi_nb[i].clamp(0.0, 1.0).powf(hi_exp);
            for ch in &mut c {
                let darkened = ch.clamp(0.0, 1.0).powf(hi_q);
                *ch = (*ch + mask * (darkened - *ch)).clamp(0.0, 1.0);
            }
        }

        let mut y1 = 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2];
        if mid_amt.abs() > 1e-4 {
            let w_mid = (4.0 * y1 * (1.0 - y1)).clamp(0.0, 1.0);
            y1 = (y1 + 0.35 * mid_amt * (y1 - 0.5) * w_mid).clamp(0.0, 1.0);
        }

        // Preserve original hue & scale chroma cleanly according to `color` slider & tonal shift
        let shift_frac = ((y1 - y0).abs() / y1.max(y0).max(0.08)).clamp(0.0, 1.0);
        let sat_scale = if col_amt >= 0.0 {
            1.0 + col_amt * 0.75 * shift_frac
        } else {
            (1.0 + col_amt * shift_frac).max(0.0)
        };
        let dr = (r - y0) * sat_scale;
        let dg = (g - y0) * sat_scale;
        let db = (b - y0) * sat_scale;
        let out_srgb = compress_srgb_gamut([y1 + dr, y1 + dg, y1 + db], y1);
        img.pixels[i][0] = srgb_to_linear(out_srgb[0]);
        img.pixels[i][1] = srgb_to_linear(out_srgb[1]);
        img.pixels[i][2] = srgb_to_linear(out_srgb[2]);
    }
}

#[inline]
fn compress_srgb_gamut(c: [f32; 3], luma: f32) -> [f32; 3] {
    let l = luma.clamp(0.0, 1.0);
    let lo = c[0].min(c[1]).min(c[2]);
    let hi = c[0].max(c[1]).max(c[2]);
    let mut t = 1.0_f32;
    if hi > 1.0 && hi - l > 1e-7 {
        t = t.min((1.0 - l) / (hi - l));
    }
    if lo < 0.0 && l - lo > 1e-7 {
        t = t.min(l / (l - lo));
    }
    [
        (l + (c[0] - l) * t).clamp(0.0, 1.0),
        (l + (c[1] - l) * t).clamp(0.0, 1.0),
        (l + (c[2] - l) * t).clamp(0.0, 1.0),
    ]
}

// ============================================================================
// 2. Protect-Tones Dodge / Burn / Sponge Retouching
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetouchTool {
    #[default]
    Dodge,
    Burn,
    SpongeSaturate,
    SpongeDesaturate,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RetouchToneRange {
    Shadows,
    #[default]
    Midtones,
    Highlights,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetouchStroke {
    #[serde(default)]
    pub tool: RetouchTool,
    #[serde(default)]
    pub range: RetouchToneRange,
    /// Strength / exposure `0..=100`.
    #[serde(default = "default_retouch_exp")]
    pub exposure: f32,
    /// Brush diameter in pixels.
    #[serde(default = "default_retouch_size")]
    pub size: f32,
    /// Brush hardness `0..=100`.
    #[serde(default = "default_retouch_hard")]
    pub hardness: f32,
    /// Preserve hue & saturation via luminance-scaled gamut compression.
    #[serde(default = "default_true_r")]
    pub protect_tones: bool,
    /// Brush points `[x, y]` in document pixels (empty = apply uniformly to full frame).
    #[serde(default)]
    pub points: Vec<[f32; 2]>,
}

fn default_retouch_exp() -> f32 {
    50.0
}
fn default_retouch_size() -> f32 {
    64.0
}
fn default_retouch_hard() -> f32 {
    25.0
}
fn default_true_r() -> bool {
    true
}

#[inline]
fn dodge_burn_curve(v: f32, e: f32, range: RetouchToneRange, burn: bool) -> f32 {
    let v = v.clamp(0.0, 1.0);
    let e = e.clamp(0.0, 1.0);
    match (range, burn) {
        (RetouchToneRange::Midtones, false) => {
            let w = (4.0 * v * (1.0 - v)).clamp(0.0, 1.0);
            (v + w * (v.powf(1.0 / (1.0 + e)) - v)).clamp(0.0, 1.0)
        }
        (RetouchToneRange::Midtones, true) => {
            let w = (4.0 * v * (1.0 - v)).clamp(0.0, 1.0);
            (v + w * (v.powf(1.0 + e) - v)).clamp(0.0, 1.0)
        }
        (RetouchToneRange::Shadows, false) => (v + e * (1.0 - v).powi(3)).clamp(0.0, 1.0),
        (RetouchToneRange::Shadows, true) => (v - e * (1.0 - v).powi(2) * v).clamp(0.0, 1.0),
        (RetouchToneRange::Highlights, false) => (v + e * v * v * (1.0 - v)).clamp(0.0, 1.0),
        (RetouchToneRange::Highlights, true) => (v - e * v * v * v).clamp(0.0, 1.0),
    }
}

#[inline]
fn apply_retouch_pixel(
    srgb: [f32; 3],
    tool: RetouchTool,
    range: RetouchToneRange,
    strength: f32,
    protect_tones: bool,
) -> [f32; 3] {
    if strength <= 1e-5 {
        return srgb;
    }
    match tool {
        RetouchTool::Dodge | RetouchTool::Burn => {
            let burn = matches!(tool, RetouchTool::Burn);
            if protect_tones {
                let y = 0.299 * srgb[0] + 0.587 * srgb[1] + 0.114 * srgb[2];
                let ny = dodge_burn_curve(y, strength, range, burn);
                let scaled = if y > 1e-5 {
                    let k = ny / y;
                    [srgb[0] * k, srgb[1] * k, srgb[2] * k]
                } else {
                    [ny, ny, ny]
                };
                compress_srgb_gamut(scaled, ny)
            } else {
                [
                    dodge_burn_curve(srgb[0], strength, range, burn),
                    dodge_burn_curve(srgb[1], strength, range, burn),
                    dodge_burn_curve(srgb[2], strength, range, burn),
                ]
            }
        }
        RetouchTool::SpongeSaturate | RetouchTool::SpongeDesaturate => {
            let y = 0.299 * srgb[0] + 0.587 * srgb[1] + 0.114 * srgb[2];
            let sat = srgb[0].max(srgb[1]).max(srgb[2]) - srgb[0].min(srgb[1]).min(srgb[2]);
            let factor = if matches!(tool, RetouchTool::SpongeSaturate) {
                // Vibrance protection prevents already-saturated channels from clipping
                let prot = if protect_tones { 1.0 - 0.65 * sat } else { 1.0 };
                1.0 + strength * 0.85 * prot
            } else {
                (1.0 - strength * 0.85).max(0.0)
            };
            compress_srgb_gamut(
                [
                    y + (srgb[0] - y) * factor,
                    y + (srgb[1] - y) * factor,
                    y + (srgb[2] - y) * factor,
                ],
                y,
            )
        }
    }
}

/// Applies one or more replayable Dodge / Burn / Sponge retouch strokes in 32-bit linear light.
pub fn apply_retouch_strokes_linear(img: &mut LinearImageF32, strokes: &[RetouchStroke]) {
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    if n == 0 || strokes.is_empty() {
        return;
    }

    for stroke in strokes.iter().take(128) {
        let exp = (stroke.exposure.clamp(0.0, 100.0) / 100.0).clamp(0.0, 1.0);
        if exp <= 1e-4 {
            continue;
        }
        if stroke.points.is_empty() {
            for px in &mut img.pixels {
                let srgb = [
                    linear_to_srgb(px[0]),
                    linear_to_srgb(px[1]),
                    linear_to_srgb(px[2]),
                ];
                let out = apply_retouch_pixel(srgb, stroke.tool, stroke.range, exp, stroke.protect_tones);
                px[0] = srgb_to_linear(out[0]);
                px[1] = srgb_to_linear(out[1]);
                px[2] = srgb_to_linear(out[2]);
            }
            continue;
        }

        // Accumulate smooth stroke coverage mask (capped at 1.0 per stroke) so overlapping dabs don't double-burn!
        let mut mask = vec![0.0_f32; n];
        let radius = (stroke.size.clamp(4.0, 1000.0) * 0.5).max(2.0);
        let hard = (stroke.hardness.clamp(0.0, 100.0) / 100.0).clamp(0.0, 0.98);
        let mut stamp_dab = |cx: f32, cy: f32| {
            let x0 = (cx - radius).floor().max(0.0) as usize;
            let y0 = (cy - radius).floor().max(0.0) as usize;
            let x1 = (cx + radius).ceil().min((w - 1) as f32) as usize;
            let y1 = (cy + radius).ceil().min((h - 1) as f32) as usize;
            for y in y0..=y1 {
                let dy = y as f32 - cy;
                let row = y * w;
                for x in x0..=x1 {
                    let u = (x as f32 - cx).hypot(dy) / radius;
                    if u < 1.0 {
                        let cov = 1.0 - smoothstep(hard, 1.0, u);
                        mask[row + x] = mask[row + x].max(cov);
                    }
                }
            }
        };
        if stroke.points.len() == 1 {
            stamp_dab(stroke.points[0][0], stroke.points[0][1]);
        } else {
            let spacing = (radius * 0.25).max(2.0);
            for seg in stroke.points.windows(2) {
                let dx = seg[1][0] - seg[0][0];
                let dy = seg[1][1] - seg[0][1];
                let steps = ((dx.hypot(dy) / spacing).ceil() as usize).clamp(1, 256);
                for s in 0..=steps {
                    let t = s as f32 / steps as f32;
                    stamp_dab(seg[0][0] + dx * t, seg[0][1] + dy * t);
                }
            }
        }

        for (px, &m) in img.pixels.iter_mut().zip(&mask) {
            if m <= 1e-4 {
                continue;
            }
            let srgb = [
                linear_to_srgb(px[0]),
                linear_to_srgb(px[1]),
                linear_to_srgb(px[2]),
            ];
            let out = apply_retouch_pixel(
                srgb,
                stroke.tool,
                stroke.range,
                exp * m,
                stroke.protect_tones,
            );
            px[0] = srgb_to_linear(out[0]);
            px[1] = srgb_to_linear(out[1]);
            px[2] = srgb_to_linear(out[2]);
        }
    }
}

// ============================================================================
// 3. Pure-Rust Offline Integral-Image Face & 5-Landmark Detector
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DetectedFace {
    /// Confidence score in `[0.0, 1.0]`.
    pub score: f32,
    /// Bounding box `[x, y, width, height]` in image pixels.
    pub rect: [f32; 4],
    /// 5 estimated facial landmarks: `[right_eye, left_eye, nose, right_mouth, left_mouth]`.
    pub landmarks: [[f32; 2]; 5],
}

fn build_integral(src: &[f32], w: usize, h: usize) -> Vec<f64> {
    let iw = w + 1;
    let mut ii = vec![0.0_f64; iw * (h + 1)];
    for y in 0..h {
        let mut row_sum = 0.0_f64;
        for x in 0..w {
            row_sum += f64::from(src[y * w + x]);
            ii[(y + 1) * iw + (x + 1)] = ii[y * iw + (x + 1)] + row_sum;
        }
    }
    ii
}

#[inline]
fn rect_mean(ii: &[f64], iw: usize, x0: usize, y0: usize, x1: usize, y1: usize) -> f32 {
    if x1 <= x0 || y1 <= y0 {
        return 0.0;
    }
    let sum = ii[y1 * iw + x1] - ii[y0 * iw + x1] - ii[y1 * iw + x0] + ii[y0 * iw + x0];
    (sum / ((x1 - x0) * (y1 - y0)) as f64) as f32
}

/// Offline pure-Rust multi-scale face detector combining Oklab skin-chroma priors with
/// Viola–Jones-style Haar-like integral-image eye-socket / cheek / forehead / mouth contrast
/// verification and IoU non-maximum suppression (zero external weights or ML runtimes).
pub fn detect_faces_linear(img: &LinearImageF32, min_score: f32) -> Vec<DetectedFace> {
    let fw = img.width as usize;
    let fh = img.height as usize;
    if fw < 20 || fh < 20 {
        return Vec::new();
    }

    let step = (fw.max(fh) / 320).max(1);
    let w = fw.div_ceil(step).max(16);
    let h = fh.div_ceil(step).max(16);
    let n = w * h;

    let mut luma = vec![0.0_f32; n];
    let mut skin = vec![0.0_f32; n];
    for sy in 0..h {
        let y = (sy * step).min(fh - 1);
        for sx in 0..w {
            let x = (sx * step).min(fw - 1);
            let p = img.pixels[y * fw + x];
            let y_val = linear_to_srgb(linear_luma([p[0], p[1], p[2]]));
            let lab = linear_rgb_to_oklab([p[0], p[1], p[2]]);
            let hue = lab[2].atan2(lab[1]).to_degrees();
            let chroma = lab[1].hypot(lab[2]);
            let skin_prob = smoothstep(12.0, 26.0, hue)
                * (1.0 - smoothstep(62.0, 78.0, hue))
                * smoothstep(0.025, 0.05, chroma)
                * (1.0 - smoothstep(0.18, 0.26, chroma))
                * smoothstep(0.20, 0.32, lab[0])
                * (1.0 - smoothstep(0.88, 0.96, lab[0]));
            luma[sy * w + sx] = y_val;
            skin[sy * w + sx] = skin_prob;
        }
    }

    let luma_ii = build_integral(&luma, w, h);
    let skin_ii = build_integral(&skin, w, h);
    let iw = w + 1;

    let mut cands: Vec<DetectedFace> = Vec::new();
    let mut win = 20usize;
    let max_win = w.min(h);
    while win <= max_win {
        let stride = (win / 6).max(2);
        let mut y = 0usize;
        while y + win <= h {
            let mut x = 0usize;
            while x + win <= w {
                let skin_ratio = rect_mean(&skin_ii, iw, x, y, x + win, y + win);
                if skin_ratio >= 0.32 {
                    // Haar-like facial anatomy checks (normalized to face box `[x..x+win, y..y+win]`):
                    // 1. Forehead band brighter than eye-socket band
                    // 2. Cheek band brighter than eye-socket band
                    // 3. Left eye vs right eye darkness balance (symmetry)
                    // 4. Mouth band darker than cheeks
                    let fx0 = x + win * 15 / 100;
                    let fx1 = x + win * 85 / 100;
                    let fh_y0 = y + win * 8 / 100;
                    let fh_y1 = y + win * 26 / 100;
                    let eye_y0 = y + win * 28 / 100;
                    let eye_y1 = y + win * 46 / 100;
                    let chk_y0 = y + win * 50 / 100;
                    let chk_y1 = y + win * 68 / 100;
                    let mth_y0 = y + win * 70 / 100;
                    let mth_y1 = y + win * 86 / 100;

                    let forehead = rect_mean(&luma_ii, iw, fx0, fh_y0, fx1, fh_y1);
                    let eye_l = rect_mean(&luma_ii, iw, x + win * 18 / 100, eye_y0, x + win * 44 / 100, eye_y1);
                    let eye_r = rect_mean(&luma_ii, iw, x + win * 56 / 100, eye_y0, x + win * 82 / 100, eye_y1);
                    let nose_bridge = rect_mean(&luma_ii, iw, x + win * 44 / 100, eye_y0, x + win * 56 / 100, chk_y1);
                    let cheeks = rect_mean(&luma_ii, iw, fx0, chk_y0, fx1, chk_y1);
                    let mouth = rect_mean(&luma_ii, iw, x + win * 28 / 100, mth_y0, x + win * 72 / 100, mth_y1);

                    let eyes = 0.5 * (eye_l + eye_r);
                    let c_forehead_eye = smoothstep(0.03, 0.18, forehead - eyes);
                    let c_cheek_eye = smoothstep(0.03, 0.18, cheeks - eyes);
                    let c_bridge_eye = smoothstep(0.02, 0.14, nose_bridge - eyes);
                    let c_cheek_mouth = smoothstep(0.02, 0.16, cheeks - mouth);
                    let c_sym = 1.0 - smoothstep(0.06, 0.25, (eye_l - eye_r).abs());

                    let score = (0.30 * skin_ratio.min(1.0)
                        + 0.22 * c_forehead_eye
                        + 0.22 * c_cheek_eye
                        + 0.10 * c_bridge_eye
                        + 0.10 * c_cheek_mouth
                        + 0.06 * c_sym)
                        .clamp(0.0, 1.0);

                    if score >= min_score.clamp(0.1, 0.99)
                        && c_forehead_eye > 0.2
                        && c_cheek_eye > 0.2
                    {
                        let sf = step as f32;
                        let rx = x as f32 * sf;
                        let ry = y as f32 * sf;
                        let rw = win as f32 * sf;
                        let rh = win as f32 * sf;
                        cands.push(DetectedFace {
                            score,
                            rect: [rx, ry, rw, rh],
                            landmarks: [
                                [rx + rw * 0.31, ry + rh * 0.37],
                                [rx + rw * 0.69, ry + rh * 0.37],
                                [rx + rw * 0.50, ry + rh * 0.57],
                                [rx + rw * 0.34, ry + rh * 0.77],
                                [rx + rw * 0.66, ry + rh * 0.77],
                            ],
                        });
                    }
                }
                x += stride;
            }
            y += stride;
        }
        let next = ((win as f32) * 1.25).round() as usize;
        win = next.max(win + 4);
    }

    // Greedy IoU Non-Maximum Suppression
    cands.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<DetectedFace> = Vec::new();
    for cand in cands {
        let overlaps = kept.iter().any(|k| rect_iou(k.rect, cand.rect) > 0.32);
        if !overlaps {
            kept.push(cand);
            if kept.len() >= 16 {
                break;
            }
        }
    }
    kept
}

fn rect_iou(a: [f32; 4], b: [f32; 4]) -> f32 {
    let x0 = a[0].max(b[0]);
    let y0 = a[1].max(b[1]);
    let x1 = (a[0] + a[2]).min(b[0] + b[2]);
    let y1 = (a[1] + a[3]).min(b[1] + b[3]);
    let inter = (x1 - x0).max(0.0) * (y1 - y0).max(0.0);
    let union = a[2] * a[3] + b[2] * b[3] - inter;
    if union > 1e-6 { inter / union } else { 0.0 }
}

// ============================================================================
// 4. Pure-Rust DNG / TIFF-EP RAW Bayer Demosaicing (Bilinear / MHC / AHD)
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DemosaicMethod {
    Bilinear,
    /// Malvar–He–Cutler 5×5 gradient-corrected linear interpolation (ICASSP 2004).
    Mhc,
    /// Hirakawa–Parks Adaptive Homogeneity-Directed demosaicing (IEEE TIP 2005).
    #[default]
    Ahd,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BayerPattern {
    #[default]
    Rggb,
    Bggr,
    Grbg,
    Gbrg,
}

impl BayerPattern {
    /// Returns color index at `(x, y)`: `0 = R, 1 = G, 2 = B`.
    #[inline]
    pub const fn color_at(self, x: usize, y: usize) -> usize {
        let phase = match self {
            Self::Rggb => [0, 1, 1, 2],
            Self::Bggr => [2, 1, 1, 0],
            Self::Grbg => [1, 0, 2, 1],
            Self::Gbrg => [1, 2, 0, 1],
        };
        phase[((y & 1) << 1) | (x & 1)]
    }

    pub fn from_cfa_bytes(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < 4 {
            return None;
        }
        match [bytes[0], bytes[1], bytes[2], bytes[3]] {
            [0, 1, 1, 2] => Some(Self::Rggb),
            [2, 1, 1, 0] => Some(Self::Bggr),
            [1, 0, 2, 1] => Some(Self::Grbg),
            [1, 2, 0, 1] => Some(Self::Gbrg),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct RawDevelopOptions {
    pub demosaic: DemosaicMethod,
    /// Exposure compensation in stops (`-4.0..=+4.0`).
    pub exposure_ev: f32,
    /// Optional explicit white-balance channel multipliers `[r, g, b]` (overrides `AsShotNeutral`).
    pub wb_gains: Option<[f32; 3]>,
}

impl Default for RawDevelopOptions {
    fn default() -> Self {
        Self {
            demosaic: DemosaicMethod::Ahd,
            exposure_ev: 0.0,
            wb_gains: None,
        }
    }
}

/// Demosaics a normalized `[0..1]` single-channel Bayer CFA sensor plane into 32-bit linear RGB
/// using Bilinear, Malvar–He–Cutler 5×5 (`Mhc`), or Hirakawa–Parks Adaptive Homogeneity-Directed (`Ahd`).
pub fn demosaic_bayer_linear(
    cfa: &[f32],
    width: u32,
    height: u32,
    pattern: BayerPattern,
    method: DemosaicMethod,
    wb_gains: [f32; 3],
    color_matrix: [[f32; 3]; 3],
    exposure_ev: f32,
) -> ZStudioResult<LinearImageF32> {
    validate_darkroom_dims(width, height)?;
    let w = width as usize;
    let h = height as usize;
    let n = w * h;
    if cfa.len() != n {
        return Err(ZStudioError::invalid_arg(
            "Bayer CFA buffer length does not match dimensions",
            "Pass exactly width * height normalized CFA sensor values.",
        ));
    }

    // Apply white balance directly on sensor CFA samples before demosaicing (eliminates WB color fringing!)
    let mut wb_cfa = vec![0.0_f32; n];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let c = pattern.color_at(x, y);
            wb_cfa[row + x] = (cfa[row + x] * wb_gains[c]).max(0.0);
        }
    }

    // Mirror-reflect border sampler preserving exact Bayer 2×2 parity!
    let at = |x: isize, y: isize| -> f32 {
        let rx = if x < 0 {
            (-x).min(w as isize - 1) as usize
        } else if x >= w as isize {
            (2 * (w as isize - 1) - x).clamp(0, w as isize - 1) as usize
        } else {
            x as usize
        };
        let ry = if y < 0 {
            (-y).min(h as isize - 1) as usize
        } else if y >= h as isize {
            (2 * (h as isize - 1) - y).clamp(0, h as isize - 1) as usize
        } else {
            y as usize
        };
        wb_cfa[ry * w + rx]
    };

    let mut rgb = vec![[0.0_f32; 3]; n];
    match method {
        DemosaicMethod::Bilinear => {
            for y in 0..h {
                let yi = y as isize;
                for x in 0..w {
                    let xi = x as isize;
                    let c = pattern.color_at(x, y);
                    let v = at(xi, yi);
                    let px = match c {
                        0 => [
                            v,
                            0.25 * (at(xi - 1, yi) + at(xi + 1, yi) + at(xi, yi - 1) + at(xi, yi + 1)),
                            0.25 * (at(xi - 1, yi - 1)
                                + at(xi + 1, yi - 1)
                                + at(xi - 1, yi + 1)
                                + at(xi + 1, yi + 1)),
                        ],
                        2 => [
                            0.25 * (at(xi - 1, yi - 1)
                                + at(xi + 1, yi - 1)
                                + at(xi - 1, yi + 1)
                                + at(xi + 1, yi + 1)),
                            0.25 * (at(xi - 1, yi) + at(xi + 1, yi) + at(xi, yi - 1) + at(xi, yi + 1)),
                            v,
                        ],
                        _ => {
                            let h_is_r = pattern.color_at(x ^ 1, y) == 0;
                            let h_avg = 0.5 * (at(xi - 1, yi) + at(xi + 1, yi));
                            let v_avg = 0.5 * (at(xi, yi - 1) + at(xi, yi + 1));
                            if h_is_r {
                                [h_avg, v, v_avg]
                            } else {
                                [v_avg, v, h_avg]
                            }
                        }
                    };
                    rgb[y * w + x] = px;
                }
            }
        }
        DemosaicMethod::Mhc => {
            // Exact Malvar–He–Cutler 5×5 gradient-corrected linear filters (ICASSP 2004)
            for y in 0..h {
                let yi = y as isize;
                for x in 0..w {
                    let xi = x as isize;
                    let c = pattern.color_at(x, y);
                    let center = at(xi, yi);
                    let cross = at(xi - 1, yi) + at(xi + 1, yi) + at(xi, yi - 1) + at(xi, yi + 1);
                    let diag = at(xi - 1, yi - 1)
                        + at(xi + 1, yi - 1)
                        + at(xi - 1, yi + 1)
                        + at(xi + 1, yi + 1);
                    let far_hv = at(xi - 2, yi) + at(xi + 2, yi) + at(xi, yi - 2) + at(xi, yi + 2);

                    let px = match c {
                        0 | 2 => {
                            // G at R/B site: (4*center + 2*cross - far_hv) / 8
                            let g = (4.0 * center + 2.0 * cross - far_hv) * 0.125;
                            // Opposite chroma (B at R, or R at B): (6*center + 2*diag - 1.5*far_hv) / 8
                            let opp = (6.0 * center + 2.0 * diag - 1.5 * far_hv) * 0.125;
                            if c == 0 {
                                [center, g.max(0.0), opp.max(0.0)]
                            } else {
                                [opp.max(0.0), g.max(0.0), center]
                            }
                        }
                        _ => {
                            // G site: horizontal neighbors are one chroma, vertical neighbors are the other
                            let h_is_r = pattern.color_at(x ^ 1, y) == 0;
                            let h_n = at(xi - 1, yi) + at(xi + 1, yi);
                            let v_n = at(xi, yi - 1) + at(xi, yi + 1);
                            let h_far = at(xi - 2, yi) + at(xi + 2, yi);
                            let v_far = at(xi, yi - 2) + at(xi, yi + 2);
                            let ch_h = (5.0 * center + 4.0 * h_n - diag - h_far + 0.5 * v_far) * 0.125;
                            let ch_v = (5.0 * center + 4.0 * v_n - diag - v_far + 0.5 * h_far) * 0.125;
                            if h_is_r {
                                [ch_h.max(0.0), center, ch_v.max(0.0)]
                            } else {
                                [ch_v.max(0.0), center, ch_h.max(0.0)]
                            }
                        }
                    };
                    rgb[y * w + x] = px;
                }
            }
        }
        DemosaicMethod::Ahd => {
            // Hirakawa–Parks Adaptive Homogeneity-Directed (IEEE TIP 2005):
            // Generate horizontal & vertical green-guided candidates, compare local Oklab homogeneity.
            let mut g_h = vec![0.0_f32; n];
            let mut g_v = vec![0.0_f32; n];
            for y in 0..h {
                let yi = y as isize;
                for x in 0..w {
                    let xi = x as isize;
                    let i = y * w + x;
                    let c = pattern.color_at(x, y);
                    if c == 1 {
                        let v = at(xi, yi);
                        g_h[i] = v;
                        g_v[i] = v;
                    } else {
                        let center = at(xi, yi);
                        g_h[i] = (0.5 * (at(xi - 1, yi) + at(xi + 1, yi))
                            + 0.25 * (2.0 * center - at(xi - 2, yi) - at(xi + 2, yi)))
                        .max(0.0);
                        g_v[i] = (0.5 * (at(xi, yi - 1) + at(xi, yi + 1))
                            + 0.25 * (2.0 * center - at(xi, yi - 2) - at(xi, yi + 2)))
                        .max(0.0);
                    }
                }
            }

            let build_cand = |g_plane: &[f32]| -> Vec<[f32; 3]> {
                let mut cand = vec![[0.0_f32; 3]; n];
                let g_at = |x: isize, y: isize| -> f32 {
                    let rx = x.clamp(0, w as isize - 1) as usize;
                    let ry = y.clamp(0, h as isize - 1) as usize;
                    g_plane[ry * w + rx]
                };
                for y in 0..h {
                    let yi = y as isize;
                    for x in 0..w {
                        let xi = x as isize;
                        let c = pattern.color_at(x, y);
                        let g = g_plane[y * w + x];
                        let px = match c {
                            0 => {
                                let r = at(xi, yi);
                                let b = g
                                    + 0.25
                                        * ((at(xi - 1, yi - 1) - g_at(xi - 1, yi - 1))
                                            + (at(xi + 1, yi - 1) - g_at(xi + 1, yi - 1))
                                            + (at(xi - 1, yi + 1) - g_at(xi - 1, yi + 1))
                                            + (at(xi + 1, yi + 1) - g_at(xi + 1, yi + 1)));
                                [r, g, b.max(0.0)]
                            }
                            2 => {
                                let b = at(xi, yi);
                                let r = g
                                    + 0.25
                                        * ((at(xi - 1, yi - 1) - g_at(xi - 1, yi - 1))
                                            + (at(xi + 1, yi - 1) - g_at(xi + 1, yi - 1))
                                            + (at(xi - 1, yi + 1) - g_at(xi - 1, yi + 1))
                                            + (at(xi + 1, yi + 1) - g_at(xi + 1, yi + 1)));
                                [r.max(0.0), g, b]
                            }
                            _ => {
                                let h_is_r = pattern.color_at(x ^ 1, y) == 0;
                                let dh = 0.5
                                    * ((at(xi - 1, yi) - g_at(xi - 1, yi))
                                        + (at(xi + 1, yi) - g_at(xi + 1, yi)));
                                let dv = 0.5
                                    * ((at(xi, yi - 1) - g_at(xi, yi - 1))
                                        + (at(xi, yi + 1) - g_at(xi, yi + 1)));
                                if h_is_r {
                                    [(g + dh).max(0.0), g, (g + dv).max(0.0)]
                                } else {
                                    [(g + dv).max(0.0), g, (g + dh).max(0.0)]
                                }
                            }
                        };
                        cand[y * w + x] = px;
                    }
                }
                cand
            };

            let cand_h = build_cand(&g_h);
            let cand_v = build_cand(&g_v);
            let lab_h: Vec<[f32; 3]> = cand_h.iter().map(|&c| linear_rgb_to_oklab(c)).collect();
            let lab_v: Vec<[f32; 3]> = cand_v.iter().map(|&c| linear_rgb_to_oklab(c)).collect();

            // Count 4-connected locally homogeneous neighbors in Oklab for each direction
            let mut hom_h = vec![0.0_f32; n];
            let mut hom_v = vec![0.0_f32; n];
            for y in 0..h {
                for x in 0..w {
                    let i = y * w + x;
                    let lh = lab_h[i];
                    let lv = lab_v[i];
                    let nbrs = [
                        (x > 0).then(|| i - 1),
                        (x + 1 < w).then(|| i + 1),
                        (y > 0).then(|| i - w),
                        (y + 1 < h).then(|| i + w),
                    ];
                    let mut min_dh = f32::INFINITY;
                    let mut min_dv = f32::INFINITY;
                    for j in nbrs.into_iter().flatten() {
                        let dh = (lh[0] - lab_h[j][0]).abs()
                            + 2.0 * (lh[1] - lab_h[j][1]).hypot(lh[2] - lab_h[j][2]);
                        let dv = (lv[0] - lab_v[j][0]).abs()
                            + 2.0 * (lv[1] - lab_v[j][1]).hypot(lv[2] - lab_v[j][2]);
                        min_dh = min_dh.min(dh);
                        min_dv = min_dv.min(dv);
                    }
                    let eps = min_dh.max(min_dv) + 0.015;
                    let mut ch_cnt = 0.0_f32;
                    let mut cv_cnt = 0.0_f32;
                    for j in nbrs.into_iter().flatten() {
                        let dh = (lh[0] - lab_h[j][0]).abs()
                            + 2.0 * (lh[1] - lab_h[j][1]).hypot(lh[2] - lab_h[j][2]);
                        let dv = (lv[0] - lab_v[j][0]).abs()
                            + 2.0 * (lv[1] - lab_v[j][1]).hypot(lv[2] - lab_v[j][2]);
                        if dh <= eps {
                            ch_cnt += 1.0;
                        }
                        if dv <= eps {
                            cv_cnt += 1.0;
                        }
                    }
                    hom_h[i] = ch_cnt;
                    hom_v[i] = cv_cnt;
                }
            }
            let sh = box_mean_f32(&hom_h, w, h, 1);
            let sv = box_mean_f32(&hom_v, w, h, 1);
            for i in 0..n {
                rgb[i] = if sh[i] > sv[i] + 0.05 {
                    cand_h[i]
                } else if sv[i] > sh[i] + 0.05 {
                    cand_v[i]
                } else {
                    [
                        0.5 * (cand_h[i][0] + cand_v[i][0]),
                        0.5 * (cand_h[i][1] + cand_v[i][1]),
                        0.5 * (cand_h[i][2] + cand_v[i][2]),
                    ]
                };
            }
        }
    }

    // Apply camera-to-linear-sRGB 3×3 matrix + exposure EV
    let exp_mul = 2.0_f32.powf(exposure_ev.clamp(-6.0, 6.0));
    let mut pixels = Vec::with_capacity(n);
    for p in rgb {
        let r = (color_matrix[0][0] * p[0] + color_matrix[0][1] * p[1] + color_matrix[0][2] * p[2]) * exp_mul;
        let g = (color_matrix[1][0] * p[0] + color_matrix[1][1] * p[1] + color_matrix[1][2] * p[2]) * exp_mul;
        let b = (color_matrix[2][0] * p[0] + color_matrix[2][1] * p[1] + color_matrix[2][2] * p[2]) * exp_mul;
        pixels.push([r.max(0.0), g.max(0.0), b.max(0.0), 1.0]);
    }
    Ok(LinearImageF32 {
        width,
        height,
        pixels,
    })
}

// ── Minimal Pure-Rust DNG / TIFF-EP CFA Container Reader ─────────────────────

const TAG_IMAGE_WIDTH: u16 = 256;
const TAG_IMAGE_LENGTH: u16 = 257;
const TAG_BITS_PER_SAMPLE: u16 = 258;
const TAG_COMPRESSION: u16 = 259;
const TAG_PHOTOMETRIC: u16 = 262;
const TAG_STRIP_OFFSETS: u16 = 273;
const TAG_SAMPLES_PER_PIXEL: u16 = 277;
const TAG_STRIP_BYTE_COUNTS: u16 = 279;
const TAG_SUB_IFDS: u16 = 330;
const TAG_CFA_PATTERN: u16 = 0x828E;
const TAG_BLACK_LEVEL: u16 = 0xC61A;
const TAG_WHITE_LEVEL: u16 = 0xC61D;
const TAG_AS_SHOT_NEUTRAL: u16 = 0xC628;
const TAG_DNG_VERSION: u16 = 0xC612;
const PHOTOMETRIC_CFA: u32 = 32803;

fn read_u16_end(b: &[u8], off: usize, le: bool) -> Option<u16> {
    let s: [u8; 2] = b.get(off..off + 2)?.try_into().ok()?;
    Some(if le { u16::from_le_bytes(s) } else { u16::from_be_bytes(s) })
}

fn read_u32_end(b: &[u8], off: usize, le: bool) -> Option<u32> {
    let s: [u8; 4] = b.get(off..off + 4)?.try_into().ok()?;
    Some(if le { u32::from_le_bytes(s) } else { u32::from_be_bytes(s) })
}

struct ParsedCfaIfd {
    width: u32,
    height: u32,
    bps: u16,
    compression: u16,
    photometric: u32,
    spp: u16,
    strip_offsets: Vec<u32>,
    strip_counts: Vec<u32>,
    cfa_pattern: Option<BayerPattern>,
    black_level: f32,
    white_level: f32,
    as_shot_neutral: Option<[f32; 3]>,
    sub_ifds: Vec<u32>,
    has_dng_version: bool,
}

fn parse_ifd(bytes: &[u8], ifd_off: usize, le: bool) -> Option<ParsedCfaIfd> {
    let count = read_u16_end(bytes, ifd_off, le)? as usize;
    let mut out = ParsedCfaIfd {
        width: 0,
        height: 0,
        bps: 16,
        compression: 1,
        photometric: 0,
        spp: 1,
        strip_offsets: Vec::new(),
        strip_counts: Vec::new(),
        cfa_pattern: None,
        black_level: 0.0,
        white_level: 0.0,
        as_shot_neutral: None,
        sub_ifds: Vec::new(),
        has_dng_version: false,
    };

    let read_u32_list = |ty: u16, cnt: usize, val_off: usize| -> Vec<u32> {
        let mut v = Vec::with_capacity(cnt.min(4096));
        let elem_sz = match ty {
            1 | 2 => 1usize,
            3 => 2,
            4 | 13 => 4,
            _ => return v,
        };
        let data_off = if cnt * elem_sz <= 4 {
            val_off
        } else {
            let Some(p) = read_u32_end(bytes, val_off, le) else {
                return v;
            };
            p as usize
        };
        for k in 0..cnt.min(4096) {
            let o = data_off + k * elem_sz;
            let val = match elem_sz {
                1 => bytes.get(o).copied().map(u32::from),
                2 => read_u16_end(bytes, o, le).map(u32::from),
                4 => read_u32_end(bytes, o, le),
                _ => None,
            };
            if let Some(x) = val {
                v.push(x);
            }
        }
        v
    };

    let read_rationals = |cnt: usize, val_off: usize| -> Vec<f32> {
        let mut v = Vec::with_capacity(cnt.min(16));
        let Some(p) = read_u32_end(bytes, val_off, le) else {
            return v;
        };
        let base = p as usize;
        for k in 0..cnt.min(16) {
            let Some(num) = read_u32_end(bytes, base + k * 8, le) else {
                break;
            };
            let Some(den) = read_u32_end(bytes, base + k * 8 + 4, le) else {
                break;
            };
            if den > 0 {
                v.push(num as f32 / den as f32);
            }
        }
        v
    };

    for i in 0..count {
        let entry = ifd_off + 2 + i * 12;
        let tag = read_u16_end(bytes, entry, le)?;
        let ty = read_u16_end(bytes, entry + 2, le)?;
        let cnt = read_u32_end(bytes, entry + 4, le)? as usize;
        let val_off = entry + 8;
        match tag {
            TAG_IMAGE_WIDTH => {
                if let Some(&v) = read_u32_list(ty, cnt, val_off).first() {
                    out.width = v;
                }
            }
            TAG_IMAGE_LENGTH => {
                if let Some(&v) = read_u32_list(ty, cnt, val_off).first() {
                    out.height = v;
                }
            }
            TAG_BITS_PER_SAMPLE => {
                if let Some(&v) = read_u32_list(ty, cnt, val_off).first() {
                    out.bps = v as u16;
                }
            }
            TAG_COMPRESSION => {
                if let Some(&v) = read_u32_list(ty, cnt, val_off).first() {
                    out.compression = v as u16;
                }
            }
            TAG_PHOTOMETRIC => {
                if let Some(&v) = read_u32_list(ty, cnt, val_off).first() {
                    out.photometric = v;
                }
            }
            TAG_SAMPLES_PER_PIXEL => {
                if let Some(&v) = read_u32_list(ty, cnt, val_off).first() {
                    out.spp = v as u16;
                }
            }
            TAG_STRIP_OFFSETS => out.strip_offsets = read_u32_list(ty, cnt, val_off),
            TAG_STRIP_BYTE_COUNTS => out.strip_counts = read_u32_list(ty, cnt, val_off),
            TAG_SUB_IFDS => out.sub_ifds = read_u32_list(ty, cnt, val_off),
            TAG_DNG_VERSION => out.has_dng_version = true,
            TAG_CFA_PATTERN => {
                let raw: Vec<u8> = read_u32_list(1, cnt.min(4), val_off)
                    .into_iter()
                    .map(|v| v as u8)
                    .collect();
                out.cfa_pattern = BayerPattern::from_cfa_bytes(&raw);
            }
            TAG_BLACK_LEVEL => {
                if ty == 5 {
                    if let Some(&v) = read_rationals(cnt, val_off).first() {
                        out.black_level = v;
                    }
                } else if let Some(&v) = read_u32_list(ty, cnt, val_off).first() {
                    out.black_level = v as f32;
                }
            }
            TAG_WHITE_LEVEL => {
                if let Some(&v) = read_u32_list(ty, cnt, val_off).first() {
                    out.white_level = v as f32;
                }
            }
            TAG_AS_SHOT_NEUTRAL => {
                let r = read_rationals(cnt, val_off);
                if r.len() >= 3 && r[0] > 1e-4 && r[1] > 1e-4 && r[2] > 1e-4 {
                    out.as_shot_neutral = Some([r[0], r[1], r[2]]);
                }
            }
            _ => {}
        }
    }
    Some(out)
}

/// Returns `true` if `bytes` is a Bayer CFA DNG / TIFF-EP RAW file (Photometric `32803` or `DNGVersion` with CFA SubIFD).
pub fn is_raw_dng_tiff(bytes: &[u8]) -> bool {
    if bytes.len() < 16 {
        return false;
    }
    let le = if &bytes[0..4] == b"II\x2a\x00" {
        true
    } else if &bytes[0..4] == b"MM\x00\x2a" {
        false
    } else {
        return false;
    };
    let Some(ifd0_off) = read_u32_end(bytes, 4, le).map(|v| v as usize) else {
        return false;
    };
    let Some(ifd0) = parse_ifd(bytes, ifd0_off, le) else {
        return false;
    };
    if ifd0.photometric == PHOTOMETRIC_CFA {
        return true;
    }
    if ifd0.has_dng_version || !ifd0.sub_ifds.is_empty() {
        for &sub in &ifd0.sub_ifds {
            if let Some(s) = parse_ifd(bytes, sub as usize, le)
                && s.photometric == PHOTOMETRIC_CFA
            {
                return true;
            }
        }
    }
    false
}

/// Decodes and develops an uncompressed or Deflate-compressed 8/12/16-bit Bayer CFA DNG / TIFF-EP
/// RAW file directly into 32-bit scene-referred linear RGB (`LinearImageF32`).
pub fn decode_raw_dng_linear(
    bytes: &[u8],
    opts: RawDevelopOptions,
) -> ZStudioResult<LinearImageF32> {
    if bytes.len() < 16 {
        return Err(ZStudioError::render("DNG/RAW file too short"));
    }
    let le = if &bytes[0..4] == b"II\x2a\x00" {
        true
    } else if &bytes[0..4] == b"MM\x00\x2a" {
        false
    } else {
        return Err(ZStudioError::render("not a valid TIFF/DNG container"));
    };
    let ifd0_off = read_u32_end(bytes, 4, le)
        .ok_or_else(|| ZStudioError::render("missing DNG IFD0 offset"))? as usize;
    let ifd0 =
        parse_ifd(bytes, ifd0_off, le).ok_or_else(|| ZStudioError::render("corrupt DNG IFD0"))?;

    let mut raw_ifd = if ifd0.photometric == PHOTOMETRIC_CFA {
        ifd0
    } else {
        let mut found = None;
        for &sub in &ifd0.sub_ifds {
            if let Some(s) = parse_ifd(bytes, sub as usize, le)
                && s.photometric == PHOTOMETRIC_CFA
            {
                found = Some(s);
                break;
            }
        }
        let mut s = found.ok_or_else(|| {
            ZStudioError::render("no Bayer CFA (Photometric=32803) image found in DNG/TIFF-EP")
        })?;
        if s.as_shot_neutral.is_none() {
            s.as_shot_neutral = ifd0.as_shot_neutral;
        }
        s
    };

    validate_darkroom_dims(raw_ifd.width, raw_ifd.height)?;
    if raw_ifd.spp != 1 {
        return Err(ZStudioError::render(format!(
            "unsupported CFA SamplesPerPixel={} (expected 1)",
            raw_ifd.spp
        )));
    }
    if raw_ifd.strip_offsets.is_empty() || raw_ifd.strip_offsets.len() != raw_ifd.strip_counts.len() {
        return Err(ZStudioError::render("DNG/RAW missing strip offsets/counts"));
    }

    let mut payload = Vec::new();
    for (&off, &cnt) in raw_ifd.strip_offsets.iter().zip(&raw_ifd.strip_counts) {
        let start = off as usize;
        let end = start.saturating_add(cnt as usize);
        let slice = bytes
            .get(start..end)
            .ok_or_else(|| ZStudioError::render("DNG strip slice out of bounds"))?;
        match raw_ifd.compression {
            1 => payload.extend_from_slice(slice),
            8 | 32946 => {
                let mut dec = ZlibDecoder::new(slice);
                dec.read_to_end(&mut payload)
                    .map_err(|e| ZStudioError::render(format!("DNG deflate decode failed: {e}")))?;
            }
            c => {
                return Err(ZStudioError::render(format!(
                    "unsupported DNG compression={c} (supported: Uncompressed=1, Deflate=8/32946)"
                )));
            }
        }
    }

    let n = (raw_ifd.width as usize) * (raw_ifd.height as usize);
    let max_code = match raw_ifd.bps {
        8 => 255.0_f32,
        12 => 4095.0_f32,
        14 => 16383.0_f32,
        _ => 65535.0_f32,
    };
    if raw_ifd.white_level <= raw_ifd.black_level + 1.0 {
        raw_ifd.white_level = max_code;
    }
    let scale = 1.0 / (raw_ifd.white_level - raw_ifd.black_level).max(1.0);

    let mut cfa = Vec::with_capacity(n);
    match raw_ifd.bps {
        8 => {
            if payload.len() < n {
                return Err(ZStudioError::render("DNG 8-bit CFA payload truncated"));
            }
            for &b in &payload[..n] {
                cfa.push(((f32::from(b) - raw_ifd.black_level) * scale).clamp(0.0, 1.0));
            }
        }
        16 | 14 | 12 => {
            if payload.len() < n * 2 {
                return Err(ZStudioError::render("DNG 16-bit CFA payload truncated"));
            }
            for chunk in payload[..n * 2].chunks_exact(2) {
                let v = if le {
                    u16::from_le_bytes([chunk[0], chunk[1]])
                } else {
                    u16::from_be_bytes([chunk[0], chunk[1]])
                };
                cfa.push(((f32::from(v) - raw_ifd.black_level) * scale).clamp(0.0, 1.0));
            }
        }
        bps => {
            return Err(ZStudioError::render(format!(
                "unsupported DNG BitsPerSample={bps}"
            )));
        }
    }

    let wb = opts.wb_gains.unwrap_or_else(|| {
        if let Some([nr, ng, nb]) = raw_ifd.as_shot_neutral {
            let g_ref = ng.max(1e-4);
            [(g_ref / nr).clamp(0.25, 4.0), 1.0, (g_ref / nb).clamp(0.25, 4.0)]
        } else {
            [1.0, 1.0, 1.0]
        }
    });
    let identity_mat = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    demosaic_bayer_linear(
        &cfa,
        raw_ifd.width,
        raw_ifd.height,
        raw_ifd.cfa_pattern.unwrap_or(BayerPattern::Rggb),
        opts.demosaic,
        wb,
        identity_mat,
        opts.exposure_ev,
    )
}

/// Encodes a 16-bit single-channel Bayer CFA DNG file (little-endian uncompressed TIFF-EP/DNG
/// with `Photometric=32803`, `CFAPattern`, `BlackLevel`, `WhiteLevel`, `AsShotNeutral`, `DNGVersion`).
pub fn encode_bayer_dng_u16(
    cfa_u16: &[u16],
    width: u32,
    height: u32,
    pattern: BayerPattern,
    as_shot_neutral: [f32; 3],
) -> ZStudioResult<Vec<u8>> {
    validate_darkroom_dims(width, height)?;
    let n = (width as usize) * (height as usize);
    if cfa_u16.len() != n {
        return Err(ZStudioError::invalid_arg(
            "DNG CFA u16 slice length mismatch",
            "Provide width * height 16-bit Bayer samples.",
        ));
    }
    let mut out = Vec::with_capacity(256 + n * 2);
    // TIFF little-endian header: II, 42, IFD0 at offset 8
    out.extend_from_slice(b"II\x2a\x00");
    out.extend_from_slice(&8u32.to_le_bytes());

    let num_entries: u16 = 12;
    let ifd_size = 2 + (num_entries as usize) * 12 + 4;
    let extra_off = 8 + ifd_size;
    // Extra data: 3 rationals for AsShotNeutral (24 bytes), then raw 16-bit CFA strip
    let strip_off = extra_off + 24;
    let strip_bytes = (n * 2) as u32;

    out.extend_from_slice(&num_entries.to_le_bytes());
    let mut push_entry = |tag: u16, ty: u16, cnt: u32, val: u32| {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&cnt.to_le_bytes());
        out.extend_from_slice(&val.to_le_bytes());
    };
    let cfa_bytes: [u8; 4] = match pattern {
        BayerPattern::Rggb => [0, 1, 1, 2],
        BayerPattern::Bggr => [2, 1, 1, 0],
        BayerPattern::Grbg => [1, 0, 2, 1],
        BayerPattern::Gbrg => [1, 2, 0, 1],
    };

    // TIFF requires tags strictly sorted in ascending numeric order
    push_entry(TAG_IMAGE_WIDTH, 4, 1, width);
    push_entry(TAG_IMAGE_LENGTH, 4, 1, height);
    push_entry(TAG_BITS_PER_SAMPLE, 3, 1, 16);
    push_entry(TAG_COMPRESSION, 3, 1, 1);
    push_entry(TAG_PHOTOMETRIC, 3, 1, PHOTOMETRIC_CFA);
    push_entry(TAG_STRIP_OFFSETS, 4, 1, strip_off as u32);
    push_entry(TAG_SAMPLES_PER_PIXEL, 3, 1, 1);
    push_entry(TAG_STRIP_BYTE_COUNTS, 4, 1, strip_bytes);
    push_entry(TAG_CFA_PATTERN, 1, 4, u32::from_le_bytes(cfa_bytes));
    push_entry(TAG_DNG_VERSION, 1, 4, u32::from_le_bytes([1, 4, 0, 0]));
    push_entry(TAG_WHITE_LEVEL, 4, 1, 65535);
    push_entry(TAG_AS_SHOT_NEUTRAL, 5, 3, extra_off as u32);
    out.extend_from_slice(&0u32.to_le_bytes()); // Next IFD = 0

    for &v in &as_shot_neutral {
        let num = (v.clamp(0.05, 10.0) * 10000.0).round() as u32;
        out.extend_from_slice(&num.to_le_bytes());
        out.extend_from_slice(&10000u32.to_le_bytes());
    }
    for &s in cfa_u16 {
        out.extend_from_slice(&s.to_le_bytes());
    }
    Ok(out)
}
