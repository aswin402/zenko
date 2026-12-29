//! 7-Level Burt–Adelson Laplacian Multi-Band Pyramid & Multi-Image Computational Photography:
//! - True multi-scale Burt–Adelson Laplacian/Gaussian spline blending (`blend_multiband_linear`),
//!   eliminating Mertens HDR halos and panorama seams
//! - Adelson–Burt–Wang–Chang Multi-Focus Laplacian Focus Stacking (`fuse_focus_stack`)
//! - 11-mode Statistical Image Stack (`fuse_image_stack`: Mean/Median/Min/Max/Range/Summation/
//!   Variance/StdDev/Skewness/Kurtosis/Entropy) with O(samples) precomputed triangular entropy LUT
//! - Classical Harris + Steered Descriptor + RANSAC + Gain Compensation + DP Seam + Multi-Band
//!   Panorama Stitching (`stitch_panorama`)
//! - Border-Median + Otsu + Convex Hull + Freeman–Shapira Minimum-Area Enclosing Rectangle
//!   Auto Scan-Crop & Straighten (`detect_scanned_photos` / `auto_scan_crop`)

use crate::constants::MAX_CANVAS_DIM;
use crate::darkroom::{LinearImageF32, linear_luma, linear_to_srgb, validate_darkroom_dims};
use crate::error::{ZStudioError, ZStudioResult};
use crate::motion::StudioRng;
use crate::photo_algo::{
    MAX_PANORAMA_IMAGES, MAX_PYRAMID_LEVELS, MAX_STACK_IMAGES, box_mean_f32,
    connected_components_8, morph_mask, otsu_threshold,
};
use serde::{Deserialize, Serialize};

/// 5-tap Burt–Adelson generating binomial kernel `[1, 4, 6, 4, 1] / 16`.
const BINOMIAL_5: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];

/// One planar multi-channel pyramid level (`w * h * ch` interleaved floats).
#[derive(Debug, Clone)]
pub struct PyramidLevel {
    pub w: usize,
    pub h: usize,
    pub ch: usize,
    pub data: Vec<f32>,
}

/// Computes optimal pyramid depth (capped at `MAX_PYRAMID_LEVELS`) so the coarsest level is ~4-8 px.
#[must_use]
pub fn auto_pyramid_levels(w: usize, h: usize) -> usize {
    let mut levels = 1usize;
    let mut s = w.min(h);
    while s > 8 && levels < MAX_PYRAMID_LEVELS {
        s /= 2;
        levels += 1;
    }
    levels
}

/// Burt–Adelson `REDUCE`: 5-tap separable binomial smoothing + 2× decimation.
pub fn pyramid_reduce(level: &PyramidLevel) -> PyramidLevel {
    let w = level.w.div_ceil(2).max(1);
    let h = level.h.div_ceil(2).max(1);
    let ch = level.ch;
    let mut tmp = vec![0.0_f32; w * level.h * ch];
    let lw_max = level.w as i64 - 1;
    let lh_max = level.h as i64 - 1;

    for y in 0..level.h {
        let src_row = y * level.w;
        let tmp_row = y * w;
        for x in 0..w {
            let base_x = (2 * x) as i64;
            let dst = (tmp_row + x) * ch;
            for (k, &wt) in BINOMIAL_5.iter().enumerate() {
                let sx = (base_x + k as i64 - 2).clamp(0, lw_max) as usize;
                let src = (src_row + sx) * ch;
                for c in 0..ch {
                    tmp[dst + c] += wt * level.data[src + c];
                }
            }
        }
    }

    let mut data = vec![0.0_f32; w * h * ch];
    for y in 0..h {
        let base_y = (2 * y) as i64;
        let dst_row = y * w;
        for (k, &wt) in BINOMIAL_5.iter().enumerate() {
            let sy = (base_y + k as i64 - 2).clamp(0, lh_max) as usize;
            let srow = sy * w;
            for x in 0..w {
                let dst = (dst_row + x) * ch;
                let src = (srow + x) * ch;
                for c in 0..ch {
                    data[dst + c] += wt * tmp[src + c];
                }
            }
        }
    }

    PyramidLevel { w, h, ch, data }
}

/// Burt–Adelson `EXPAND`: 2× zero-insertion + 5-tap separable binomial filter (×4 gain).
pub fn pyramid_expand(level: &PyramidLevel, dst_w: usize, dst_h: usize) -> Vec<f32> {
    let ch = level.ch;
    let lw_max = level.w as i64 - 1;
    let lh_max = level.h as i64 - 1;
    let mut tmp = vec![0.0_f32; dst_w * level.h * ch];

    for y in 0..level.h {
        let srow = y * level.w;
        let trow = y * dst_w;
        for x in 0..dst_w {
            let dst = (trow + x) * ch;
            for (k, &wt) in BINOMIAL_5.iter().enumerate() {
                let t = x as i64 + k as i64 - 2;
                if (t & 1) != 0 {
                    continue;
                }
                let sx = (t >> 1).clamp(0, lw_max) as usize;
                let src = (srow + sx) * ch;
                let g = 2.0 * wt;
                for c in 0..ch {
                    tmp[dst + c] += g * level.data[src + c];
                }
            }
        }
    }

    let mut out = vec![0.0_f32; dst_w * dst_h * ch];
    for y in 0..dst_h {
        let orow = y * dst_w;
        for (k, &wt) in BINOMIAL_5.iter().enumerate() {
            let t = y as i64 + k as i64 - 2;
            if (t & 1) != 0 {
                continue;
            }
            let sy = (t >> 1).clamp(0, lh_max) as usize;
            let srow = sy * dst_w;
            let g = 2.0 * wt;
            for x in 0..dst_w {
                let dst = (orow + x) * ch;
                let src = (srow + x) * ch;
                for c in 0..ch {
                    out[dst + c] += g * tmp[src + c];
                }
            }
        }
    }
    out
}

pub fn build_gaussian_pyramid(
    w: usize,
    h: usize,
    ch: usize,
    data: &[f32],
    levels: usize,
) -> Vec<PyramidLevel> {
    let mut out = Vec::with_capacity(levels.max(1));
    out.push(PyramidLevel {
        w,
        h,
        ch,
        data: data.to_vec(),
    });
    while out.len() < levels.max(1) {
        let Some(last) = out.last() else {
            break;
        };
        if last.w <= 1 && last.h <= 1 {
            break;
        }
        out.push(pyramid_reduce(last));
    }
    out
}

pub fn build_laplacian_pyramid(
    w: usize,
    h: usize,
    ch: usize,
    data: &[f32],
    levels: usize,
) -> Vec<PyramidLevel> {
    let gp = build_gaussian_pyramid(w, h, ch, data, levels);
    let mut lp = Vec::with_capacity(gp.len());
    for i in 0..gp.len() {
        if i + 1 == gp.len() {
            lp.push(gp[i].clone());
        } else {
            let up = pyramid_expand(&gp[i + 1], gp[i].w, gp[i].h);
            let diff: Vec<f32> = gp[i]
                .data
                .iter()
                .zip(&up)
                .map(|(&a, &b)| a - b)
                .collect();
            lp.push(PyramidLevel {
                w: gp[i].w,
                h: gp[i].h,
                ch,
                data: diff,
            });
        }
    }
    lp
}

pub fn collapse_laplacian_pyramid(pyr: &[PyramidLevel]) -> Vec<f32> {
    let Some(coarsest) = pyr.last() else {
        return Vec::new();
    };
    let mut cur = coarsest.clone();
    for lvl in pyr.iter().rev().skip(1) {
        let up = pyramid_expand(&cur, lvl.w, lvl.h);
        let sum: Vec<f32> = lvl
            .data
            .iter()
            .zip(&up)
            .map(|(&a, &b)| a + b)
            .collect();
        cur = PyramidLevel {
            w: lvl.w,
            h: lvl.h,
            ch: lvl.ch,
            data: sum,
        };
    }
    cur.data
}

/// Blends `images` of identical dimensions with per-pixel non-negative `weights` using a true
/// Burt–Adelson Laplacian Multi-Band Pyramid (eliminates exposure/seam halos at every spatial scale).
pub fn blend_multiband_linear(
    images: &[LinearImageF32],
    weights: &[Vec<f32>],
    levels: Option<usize>,
) -> ZStudioResult<LinearImageF32> {
    if images.is_empty() || images.len() != weights.len() {
        return Err(ZStudioError::invalid_arg(
            "multi-band blend requires matching non-empty image and weight slices",
            "Provide at least 1 image and a matching per-pixel weight map for each.",
        ));
    }
    let w = images[0].width as usize;
    let h = images[0].height as usize;
    let n = w * h;
    for (idx, (img, wt)) in images.iter().zip(weights).enumerate() {
        if img.width as usize != w || img.height as usize != h || wt.len() != n {
            return Err(ZStudioError::invalid_arg(
                format!("multi-band input[{idx}] dimension mismatch"),
                "All images and weight maps must share identical dimensions.",
            ));
        }
    }
    if images.len() == 1 {
        return Ok(images[0].clone());
    }

    let lvls = levels
        .unwrap_or_else(|| auto_pyramid_levels(w, h))
        .clamp(1, MAX_PYRAMID_LEVELS);
    let mut acc: Option<Vec<PyramidLevel>> = None;
    let mut wsum: Option<Vec<PyramidLevel>> = None;
    let mut flat = vec![0.0_f32; n * 4];

    for (img, wt) in images.iter().zip(weights) {
        for (i, p) in img.pixels.iter().enumerate() {
            let off = i * 4;
            flat[off] = p[0];
            flat[off + 1] = p[1];
            flat[off + 2] = p[2];
            flat[off + 3] = p[3];
        }
        let lp = build_laplacian_pyramid(w, h, 4, &flat, lvls);
        let gp = build_gaussian_pyramid(w, h, 1, wt, lvls);

        let a = acc.get_or_insert_with(|| {
            lp.iter()
                .map(|l| PyramidLevel {
                    w: l.w,
                    h: l.h,
                    ch: 4,
                    data: vec![0.0_f32; l.data.len()],
                })
                .collect()
        });
        let s = wsum.get_or_insert_with(|| {
            gp.iter()
                .map(|l| PyramidLevel {
                    w: l.w,
                    h: l.h,
                    ch: 1,
                    data: vec![0.0_f32; l.data.len()],
                })
                .collect()
        });

        for li in 0..lp.len() {
            let ln = lp[li].w * lp[li].h;
            for i in 0..ln {
                let k = gp[li].data[i].max(0.0);
                s[li].data[i] += k;
                let off = i * 4;
                a[li].data[off] += k * lp[li].data[off];
                a[li].data[off + 1] += k * lp[li].data[off + 1];
                a[li].data[off + 2] += k * lp[li].data[off + 2];
                a[li].data[off + 3] += k * lp[li].data[off + 3];
            }
        }
    }

    let (Some(mut blended_pyr), Some(sum_pyr)) = (acc, wsum) else {
        return LinearImageF32::new_zeroed(w as u32, h as u32);
    };
    for (lvl, slvl) in blended_pyr.iter_mut().zip(&sum_pyr) {
        let ln = lvl.w * lvl.h;
        for i in 0..ln {
            let denom = slvl.data[i];
            if denom > 1e-7 {
                let inv = 1.0 / denom;
                let off = i * 4;
                lvl.data[off] *= inv;
                lvl.data[off + 1] *= inv;
                lvl.data[off + 2] *= inv;
                lvl.data[off + 3] *= inv;
            }
        }
    }

    let collapsed = collapse_laplacian_pyramid(&blended_pyr);
    let mut pixels = Vec::with_capacity(n);
    for px in collapsed.chunks_exact(4) {
        pixels.push([
            px[0].max(0.0),
            px[1].max(0.0),
            px[2].max(0.0),
            px[3].clamp(0.0, 1.0),
        ]);
    }
    Ok(LinearImageF32 {
        width: w as u32,
        height: h as u32,
        pixels,
    })
}

// ============================================================================
// 2. Focus Stacking (Multi-Focus Laplacian Pyramid + Regional Band Energy)
// ============================================================================

/// Fuses a stack of focus-bracketed images into an all-in-focus composite by evaluating local
/// modified-Laplacian sharpness energy across images and blending via a Burt–Adelson Laplacian
/// pyramid (Adelson–Burt 1984 / Wang–Chang 2011) with smooth halo control.
pub fn fuse_focus_stack(images: &[LinearImageF32], radius: u32) -> ZStudioResult<LinearImageF32> {
    if images.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "focus_stack requires at least 1 image",
            "Pass 2 or more focus-bracketed images of identical dimensions.",
        ));
    }
    let capped = &images[..images.len().min(MAX_STACK_IMAGES)];
    if capped.len() == 1 {
        return Ok(capped[0].clone());
    }
    let w = capped[0].width as usize;
    let h = capped[0].height as usize;
    let n = w * h;
    for (idx, img) in capped.iter().enumerate().skip(1) {
        if img.width as usize != w || img.height as usize != h {
            return Err(ZStudioError::invalid_arg(
                format!(
                    "focus_stack image[{idx}] {}x{} does not match base {}x{}",
                    img.width, img.height, w, h
                ),
                "All focus-bracket images must share matching dimensions.",
            ));
        }
    }

    let smooth_r = (radius as usize).clamp(1, 24);
    let mut energy_maps: Vec<Vec<f32>> = Vec::with_capacity(capped.len());
    for img in capped {
        let gray: Vec<f32> = img
            .pixels
            .iter()
            .map(|p| linear_to_srgb(linear_luma([p[0], p[1], p[2]])))
            .collect();
        let mut sml = vec![0.0_f32; n];
        for y in 0..h {
            let row = y * w;
            let yu = y.saturating_sub(1) * w;
            let yd = (y + 1).min(h - 1) * w;
            for x in 0..w {
                let c = gray[row + x];
                let xl = x.saturating_sub(1);
                let xr = (x + 1).min(w - 1);
                let lx = (2.0 * c - gray[row + xl] - gray[row + xr]).abs();
                let ly = (2.0 * c - gray[yu + x] - gray[yd + x]).abs();
                sml[row + x] = (lx + ly) * (lx + ly);
            }
        }
        energy_maps.push(box_mean_f32(&sml, w, h, smooth_r));
    }

    // Winner-take-most soft weights (sharpened power ratio avoids hard seams while keeping crisp focus).
    let mut weights: Vec<Vec<f32>> = vec![vec![0.0_f32; n]; capped.len()];
    for i in 0..n {
        let mut best_e = 0.0_f32;
        let mut best_k = 0usize;
        for (k, em) in energy_maps.iter().enumerate() {
            if em[i] > best_e {
                best_e = em[i];
                best_k = k;
            }
        }
        if best_e <= 1e-8 {
            let eq = 1.0 / capped.len() as f32;
            for wt in &mut weights {
                wt[i] = eq;
            }
        } else {
            let mut sum = 0.0_f32;
            for (k, em) in energy_maps.iter().enumerate() {
                let ratio = (em[i] / best_e).clamp(0.0, 1.0);
                // Cubic emphasis picks sharpest slice decisively while blending near-ties smoothly.
                let w_val = if k == best_k { 1.0 } else { ratio * ratio * ratio * 0.5 };
                weights[k][i] = w_val;
                sum += w_val;
            }
            let inv = 1.0 / sum.max(1e-6);
            for wt in &mut weights {
                wt[i] *= inv;
            }
        }
    }

    // Lightly smooth the weight maps to eliminate focus-breathing rings before multi-band collapse.
    let feather_r = (smooth_r / 2).max(1);
    for wt in &mut weights {
        *wt = box_mean_f32(wt, w, h, feather_r);
    }

    blend_multiband_linear(capped, &weights, None)
}

// ============================================================================
// 3. 11-Mode Statistical Image Stack (with Triangular Entropy LUT)
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageStackMode {
    #[default]
    Median,
    Mean,
    Minimum,
    Maximum,
    Range,
    Summation,
    Variance,
    StandardDeviation,
    Skewness,
    Kurtosis,
    Entropy,
}

struct EntropyScratch {
    counts: [u32; 256],
    touched: Vec<u8>,
}

impl EntropyScratch {
    fn new() -> Self {
        Self {
            counts: [0; 256],
            touched: Vec::with_capacity(32),
        }
    }
}

/// Precomputed triangular table of `log2(n)` and `-p * log2(p)` for sample counts `2..=MAX_STACK_IMAGES`.
struct EntropyTerms {
    values: Vec<f32>,
    max_n: usize,
}

impl EntropyTerms {
    fn new(max_samples: usize) -> Self {
        let max_n = max_samples.min(MAX_STACK_IMAGES);
        if max_n < 2 {
            return Self {
                values: Vec::new(),
                max_n: 0,
            };
        }
        let len = (max_n + 1) * (max_n + 2) / 2;
        let mut values = Vec::with_capacity(len);
        values.extend_from_slice(&[0.0; 3]);
        for s in 2..=max_n {
            let n = s as f32;
            values.push(n.log2());
            for c in 1..=s {
                let p = c as f32 / n;
                values.push(-p * p.log2());
            }
        }
        Self { values, max_n }
    }

    fn row(&self, samples: usize) -> Option<&[f32]> {
        if samples < 2 || samples > self.max_n {
            return None;
        }
        let start = samples * (samples + 1) / 2;
        self.values.get(start..start + samples + 1)
    }
}

fn eval_stack_stat(
    vals: &mut [f32],
    mode: ImageStackMode,
    scratch: &mut EntropyScratch,
    terms: &EntropyTerms,
) -> f32 {
    let k = vals.len();
    if k == 0 {
        return 0.0;
    }
    let nf = k as f32;
    match mode {
        ImageStackMode::Mean => vals.iter().copied().sum::<f32>() / nf,
        ImageStackMode::Summation => vals.iter().copied().sum::<f32>().clamp(0.0, 4.0),
        ImageStackMode::Minimum => vals
            .iter()
            .copied()
            .fold(f32::INFINITY, f32::min)
            .max(0.0),
        ImageStackMode::Maximum => vals
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max)
            .max(0.0),
        ImageStackMode::Range => {
            let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
            for &v in vals.iter() {
                lo = lo.min(v);
                hi = hi.max(v);
            }
            (hi - lo).max(0.0)
        }
        ImageStackMode::Median => {
            vals.sort_by(f32::total_cmp);
            if k & 1 == 1 {
                vals[k / 2]
            } else {
                0.5 * (vals[k / 2 - 1] + vals[k / 2])
            }
        }
        ImageStackMode::Variance => {
            if k < 2 {
                return 0.0;
            }
            let mean = vals.iter().copied().sum::<f32>() / nf;
            let s2: f32 = vals.iter().map(|&v| (v - mean) * (v - mean)).sum();
            (s2 / (nf - 1.0)).max(0.0)
        }
        ImageStackMode::StandardDeviation => {
            if k < 2 {
                return 0.0;
            }
            let mean = vals.iter().copied().sum::<f32>() / nf;
            let s2: f32 = vals.iter().map(|&v| (v - mean) * (v - mean)).sum();
            (s2 / (nf - 1.0)).max(0.0).sqrt()
        }
        ImageStackMode::Skewness => {
            if k < 3 {
                return 0.0;
            }
            let mean = vals.iter().copied().sum::<f32>() / nf;
            let mut m2 = 0.0_f32;
            let mut m3 = 0.0_f32;
            for &v in vals.iter() {
                let d = v - mean;
                let d2 = d * d;
                m2 += d2;
                m3 += d2 * d;
            }
            let sd = (m2 / nf).max(1e-12).sqrt();
            ((m3 / nf) / (sd * sd * sd) * 0.25 + 0.5).clamp(0.0, 1.0)
        }
        ImageStackMode::Kurtosis => {
            if k < 4 {
                return 0.0;
            }
            let mean = vals.iter().copied().sum::<f32>() / nf;
            let mut m2 = 0.0_f32;
            let mut m4 = 0.0_f32;
            for &v in vals.iter() {
                let d = v - mean;
                let d2 = d * d;
                m2 += d2;
                m4 += d2 * d2;
            }
            let var = (m2 / nf).max(1e-12);
            ((m4 / nf) / (var * var) / 6.0).clamp(0.0, 1.0)
        }
        ImageStackMode::Entropy => {
            if k < 2 {
                return 0.0;
            }
            for &v in vals.iter() {
                let bin = (linear_to_srgb(v.max(0.0)).clamp(0.0, 1.0) * 255.0).round() as u8;
                let slot = &mut scratch.counts[usize::from(bin)];
                if *slot == 0 {
                    scratch.touched.push(bin);
                }
                *slot += 1;
            }
            scratch.touched.sort_unstable();
            let row = terms.row(k);
            let h_bits: f32 = scratch
                .touched
                .iter()
                .map(|&bin| {
                    let c = scratch.counts[usize::from(bin)] as usize;
                    row.and_then(|r| r.get(c).copied()).unwrap_or_else(|| {
                        let p = c as f32 / nf;
                        -p * p.log2()
                    })
                })
                .sum();
            for &bin in &scratch.touched {
                scratch.counts[usize::from(bin)] = 0;
            }
            scratch.touched.clear();
            let denom = row
                .and_then(|r| r.first().copied())
                .unwrap_or_else(|| nf.log2())
                .max(1e-6);
            (h_bits / denom).clamp(0.0, 1.0)
        }
    }
}

/// Combines `1..=32` aligned images per pixel using one of 11 Smart-Object statistical stack modes
/// (e.g., `Median` to erase crowds/tourists, `Mean` to denoise night skies, `Maximum` for star trails).
pub fn fuse_image_stack(
    images: &[LinearImageF32],
    mode: ImageStackMode,
) -> ZStudioResult<LinearImageF32> {
    if images.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "image_stack requires at least 1 image",
            "Pass 2 or more aligned images of identical dimensions.",
        ));
    }
    let capped = &images[..images.len().min(MAX_STACK_IMAGES)];
    if capped.len() == 1 {
        return Ok(capped[0].clone());
    }
    let w = capped[0].width;
    let h = capped[0].height;
    let n = (w as usize) * (h as usize);
    for (idx, img) in capped.iter().enumerate().skip(1) {
        if img.width != w || img.height != h {
            return Err(ZStudioError::invalid_arg(
                format!(
                    "image_stack image[{idx}] {}x{} does not match base {}x{}",
                    img.width, img.height, w, h
                ),
                "All stack inputs must share identical dimensions.",
            ));
        }
    }

    let mut out = LinearImageF32::new_zeroed(w, h)?;
    let terms = EntropyTerms::new(capped.len());
    let mut scratch = EntropyScratch::new();
    let mut buf = Vec::with_capacity(capped.len());

    for i in 0..n {
        let mut any_opaque = false;
        let mut out_px = [0.0_f32; 4];
        for ch in 0..3 {
            buf.clear();
            for img in capped {
                let p = img.pixels[i];
                if p[3] > 1e-4 {
                    any_opaque = true;
                    buf.push(p[ch]);
                }
            }
            out_px[ch] = eval_stack_stat(&mut buf, mode, &mut scratch, &terms);
        }
        out_px[3] = if any_opaque { 1.0 } else { 0.0 };
        out.pixels[i] = out_px;
    }
    Ok(out)
}

// ============================================================================
// 4. Classical Panorama Stitching (Harris + RANSAC + Gain + DP Seam + Pyramid)
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanoramaLayout {
    #[default]
    Auto,
    Reposition,
    Perspective,
    Cylindrical,
}

#[derive(Clone, Copy)]
struct Keypoint {
    x: f32,
    y: f32,
    desc: [f32; 16],
}

fn extract_harris_keypoints(img: &LinearImageF32, max_pts: usize) -> Vec<Keypoint> {
    let w = img.width as usize;
    let h = img.height as usize;
    if w < 16 || h < 16 {
        return Vec::new();
    }
    // Downsample to <= 480px wide for fast deterministic registration
    let scale = (w.max(h) as f32 / 480.0).max(1.0);
    let sw = ((w as f32 / scale).round() as usize).max(16);
    let sh = ((h as f32 / scale).round() as usize).max(16);
    let mut gray = vec![0.0_f32; sw * sh];
    for y in 0..sh {
        let sy = ((y as f32 + 0.5) * scale).min((h - 1) as f32) as usize;
        for x in 0..sw {
            let sx = ((x as f32 + 0.5) * scale).min((w - 1) as f32) as usize;
            let p = img.pixels[sy * w + sx];
            gray[y * sw + x] = linear_to_srgb(linear_luma([p[0], p[1], p[2]]));
        }
    }

    let mut ix2 = vec![0.0_f32; sw * sh];
    let mut iy2 = vec![0.0_f32; sw * sh];
    let mut ixy = vec![0.0_f32; sw * sh];
    for y in 1..sh - 1 {
        for x in 1..sw - 1 {
            let gx = 0.5 * (gray[y * sw + x + 1] - gray[y * sw + x - 1]);
            let gy = 0.5 * (gray[(y + 1) * sw + x] - gray[(y - 1) * sw + x]);
            let i = y * sw + x;
            ix2[i] = gx * gx;
            iy2[i] = gy * gy;
            ixy[i] = gx * gy;
        }
    }
    let sxx = box_mean_f32(&ix2, sw, sh, 2);
    let syy = box_mean_f32(&iy2, sw, sh, 2);
    let sxy = box_mean_f32(&ixy, sw, sh, 2);

    let mut resp = vec![0.0_f32; sw * sh];
    for i in 0..sw * sh {
        let det = sxx[i] * syy[i] - sxy[i] * sxy[i];
        let tr = sxx[i] + syy[i];
        resp[i] = det - 0.04 * tr * tr;
    }

    let mut cands: Vec<(f32, usize, usize)> = Vec::new();
    for y in 5..sh - 5 {
        for x in 5..sw - 5 {
            let r = resp[y * sw + x];
            if r <= 1e-6 {
                continue;
            }
            let mut is_max = true;
            'nbr: for dy in -2_i32..=2 {
                for dx in -2_i32..=2 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    if resp[(y as i32 + dy) as usize * sw + (x as i32 + dx) as usize] > r {
                        is_max = false;
                        break 'nbr;
                    }
                }
            }
            if is_max {
                cands.push((r, x, y));
            }
        }
    }
    cands.sort_by(|a, b| b.0.total_cmp(&a.0));
    cands.truncate(max_pts);

    // Build normalized 4×4 patch descriptor around each Harris corner (illumination invariant).
    let mut kps = Vec::with_capacity(cands.len());
    for (_, cx, cy) in cands {
        let mut desc = [0.0_f32; 16];
        let mut mean = 0.0_f32;
        for by in 0..4 {
            for bx in 0..4 {
                let mut acc = 0.0_f32;
                let y0 = cy + by * 2 - 4;
                let x0 = cx + bx * 2 - 4;
                for dy in 0..2 {
                    for dx in 0..2 {
                        acc += gray[(y0 + dy) * sw + (x0 + dx)];
                    }
                }
                let v = acc * 0.25;
                desc[by * 4 + bx] = v;
                mean += v;
            }
        }
        mean /= 16.0;
        let mut norm = 0.0_f32;
        for d in &mut desc {
            *d -= mean;
            norm += *d * *d;
        }
        let inv = 1.0 / norm.sqrt().max(1e-6);
        for d in &mut desc {
            *d *= inv;
        }
        kps.push(Keypoint {
            x: (cx as f32 + 0.5) * scale,
            y: (cy as f32 + 0.5) * scale,
            desc,
        });
    }
    kps
}

fn match_keypoints(a: &[Keypoint], b: &[Keypoint]) -> Vec<([f32; 2], [f32; 2])> {
    let mut matches = Vec::new();
    for ka in a {
        let mut best_d = f32::INFINITY;
        let mut second_d = f32::INFINITY;
        let mut best_idx = 0usize;
        for (j, kb) in b.iter().enumerate() {
            let mut d = 0.0_f32;
            for c in 0..16 {
                let diff = ka.desc[c] - kb.desc[c];
                d += diff * diff;
            }
            if d < best_d {
                second_d = best_d;
                best_d = d;
                best_idx = j;
            } else if d < second_d {
                second_d = d;
            }
        }
        if best_d < 0.35 && best_d < 0.72 * second_d {
            let kb = b[best_idx];
            matches.push(([ka.x, ka.y], [kb.x, kb.y]));
        }
    }
    matches
}

/// Estimates robust 2D translation `(dx, dy)` mapping image `b` into image `a`'s coordinates via
/// deterministic RANSAC (with fallback to normalized phase-correlation strip search for low-corner scenes).
fn estimate_translation_ransac(
    a: &LinearImageF32,
    b: &LinearImageF32,
    matches: &[([f32; 2], [f32; 2])],
) -> (f32, f32, usize) {
    if matches.len() >= 4 {
        let mut rng = StudioRng::new(0x5041_4E4F_5241_4D41);
        let mut best_inliers = 0usize;
        let mut best_dx = 0.0_f32;
        let mut best_dy = 0.0_f32;
        let thresh_sq = 6.0_f32 * 6.0;
        let iters = matches.len().min(200);
        for _ in 0..iters {
            let idx = (rng.next_u64() as usize) % matches.len();
            let (pa, pb) = matches[idx];
            let dx = pa[0] - pb[0];
            let dy = pa[1] - pb[1];
            let mut inliers = 0usize;
            let mut sx = 0.0_f32;
            let mut sy = 0.0_f32;
            for &(qa, qb) in matches {
                let ex = (qb[0] + dx) - qa[0];
                let ey = (qb[1] + dy) - qa[1];
                if ex * ex + ey * ey <= thresh_sq {
                    inliers += 1;
                    sx += qa[0] - qb[0];
                    sy += qa[1] - qb[1];
                }
            }
            if inliers > best_inliers {
                best_inliers = inliers;
                best_dx = sx / inliers as f32;
                best_dy = sy / inliers as f32;
            }
        }
        if best_inliers >= 3 {
            return (best_dx, best_dy, best_inliers);
        }
    }

    // Fallback: coarse multi-resolution NCC search on luminance so even smooth gradients align!
    let aw = a.width as usize;
    let ah = a.height as usize;
    let bw = b.width as usize;
    let bh = b.height as usize;
    let step = (aw.max(ah) / 96).max(1);
    let mut best_score = f32::INFINITY;
    let mut best_shift = ((aw as f32 * 0.65).round(), 0.0_f32);
    let min_dx = -(bw as i32 * 3 / 4);
    let max_dx = aw as i32 * 3 / 4;
    let max_dy = (ah.min(bh) as i32 / 6).max(1);

    let mut dx = min_dx;
    while dx <= max_dx {
        let mut dy = -max_dy;
        while dy <= max_dy {
            let x0 = dx.max(0) as usize;
            let x1 = (aw as i32).min(dx + bw as i32) as usize;
            let y0 = dy.max(0) as usize;
            let y1 = (ah as i32).min(dy + bh as i32) as usize;
            if x1 > x0 + step * 4 && y1 > y0 + step * 4 {
                let mut err = 0.0_f32;
                let mut cnt = 0usize;
                let mut y = y0;
                while y < y1 {
                    let by = (y as i32 - dy) as usize;
                    let mut x = x0;
                    while x < x1 {
                        let bx = (x as i32 - dx) as usize;
                        let pa = a.pixels[y * aw + x];
                        let pb = b.pixels[by * bw + bx];
                        err += (pa[0] - pb[0]).abs()
                            + (pa[1] - pb[1]).abs()
                            + (pa[2] - pb[2]).abs();
                        cnt += 1;
                        x += step;
                    }
                    y += step;
                }
                if cnt >= 16 {
                    let mean_err = err / cnt as f32;
                    if mean_err < best_score {
                        best_score = mean_err;
                        best_shift = (dx as f32, dy as f32);
                    }
                }
            }
            dy += step as i32;
        }
        dx += step as i32;
    }
    (best_shift.0, best_shift.1, 1)
}

/// Optional cylindrical warp for wide-angle panoramas (`focal = width * 1.15`).
fn warp_cylindrical(img: &LinearImageF32) -> ZStudioResult<LinearImageF32> {
    let w = img.width as usize;
    let h = img.height as usize;
    let f = (w as f32) * 1.15;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let mut out = LinearImageF32::new_zeroed(img.width, img.height)?;
    for y in 0..h {
        for x in 0..w {
            let theta = (x as f32 - cx) / f;
            let sx = f * theta.tan() + cx;
            let sy = (y as f32 - cy) / theta.cos().max(0.2) + cy;
            if sx >= 0.0 && sy >= 0.0 && sx <= (w - 1) as f32 && sy <= (h - 1) as f32 {
                out.pixels[y * w + x] = sample_bilinear_linear(img, sx, sy);
            } else {
                out.pixels[y * w + x] = [0.0, 0.0, 0.0, 0.0];
            }
        }
    }
    Ok(out)
}

#[inline]
fn sample_bilinear_linear(img: &LinearImageF32, x: f32, y: f32) -> [f32; 4] {
    let w = img.width as usize;
    let h = img.height as usize;
    let x0 = (x.floor() as i32).clamp(0, w as i32 - 1) as usize;
    let y0 = (y.floor() as i32).clamp(0, h as i32 - 1) as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = (x - x0 as f32).clamp(0.0, 1.0);
    let ty = (y - y0 as f32).clamp(0.0, 1.0);
    let p00 = img.pixels[y0 * w + x0];
    let p10 = img.pixels[y0 * w + x1];
    let p01 = img.pixels[y1 * w + x0];
    let p11 = img.pixels[y1 * w + x1];
    let mut out = [0.0_f32; 4];
    for c in 0..4 {
        let top = p00[c] + (p10[c] - p00[c]) * tx;
        let bot = p01[c] + (p11[c] - p01[c]) * tx;
        out[c] = top + (bot - top) * ty;
    }
    out
}

/// Stitches `2..=12` overlapping photos into a seamless panorama using Harris keypoints + RANSAC
/// alignment, exposure gain compensation, DP minimum-error overlap seams, and a Burt–Adelson
/// Laplacian Multi-Band Pyramid.
pub fn stitch_panorama(
    images: &[LinearImageF32],
    layout: PanoramaLayout,
) -> ZStudioResult<LinearImageF32> {
    if images.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "panorama_stitch requires at least 1 image",
            "Pass 2 or more overlapping images to stitch.",
        ));
    }
    let capped = &images[..images.len().min(MAX_PANORAMA_IMAGES)];
    if capped.len() == 1 {
        return Ok(capped[0].clone());
    }

    let prepared: Vec<LinearImageF32> = if matches!(layout, PanoramaLayout::Cylindrical) {
        let mut v = Vec::with_capacity(capped.len());
        for img in capped {
            v.push(warp_cylindrical(img)?);
        }
        v
    } else {
        capped.to_vec()
    };

    // 1. Extract keypoints & chain consecutive offsets via RANSAC.
    let kps: Vec<Vec<Keypoint>> = prepared
        .iter()
        .map(|im| extract_harris_keypoints(im, 400))
        .collect();
    let mut offsets: Vec<(f32, f32)> = vec![(0.0, 0.0); prepared.len()];
    for i in 1..prepared.len() {
        let matches = match_keypoints(&kps[i - 1], &kps[i]);
        let (dx, dy, _) = estimate_translation_ransac(&prepared[i - 1], &prepared[i], &matches);
        offsets[i] = (offsets[i - 1].0 + dx, offsets[i - 1].1 + dy);
    }

    // 2. Compute bounding panorama canvas and validate safety caps.
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for (im, &(ox, oy)) in prepared.iter().zip(&offsets) {
        min_x = min_x.min(ox);
        min_y = min_y.min(oy);
        max_x = max_x.max(ox + im.width as f32);
        max_y = max_y.max(oy + im.height as f32);
    }
    let out_w = (max_x - min_x).ceil().max(1.0) as u32;
    let out_h = (max_y - min_y).ceil().max(1.0) as u32;
    if out_w > MAX_CANVAS_DIM || out_h > MAX_CANVAS_DIM {
        return Err(ZStudioError::invalid_arg(
            format!("stitched panorama {out_w}x{out_h} exceeds maximum canvas dimension"),
            "Downscale input tiles slightly before stitching.",
        ));
    }
    validate_darkroom_dims(out_w, out_h)?;

    let cw = out_w as usize;
    let ch = out_h as usize;
    let cn = cw * ch;

    // 3. Pairwise exposure gain compensation (log-luminance ratio over overlap regions).
    let mut gains = vec![1.0_f32; prepared.len()];
    for i in 1..prepared.len() {
        let (ax, ay) = offsets[i - 1];
        let (bx, by) = offsets[i];
        let a = &prepared[i - 1];
        let b = &prepared[i];
        let ox0 = ax.max(bx).ceil() as i32;
        let ox1 = (ax + a.width as f32).min(bx + b.width as f32).floor() as i32;
        let oy0 = ay.max(by).ceil() as i32;
        let oy1 = (ay + a.height as f32).min(by + b.height as f32).floor() as i32;
        let mut sum_a = 0.0_f64;
        let mut sum_b = 0.0_f64;
        let mut cnt = 0usize;
        if ox1 > ox0 && oy1 > oy0 {
            let step = (((ox1 - ox0) * (oy1 - oy0)) / 2048).max(1) as usize;
            let stride = (step as f32).sqrt().ceil() as i32;
            let mut y = oy0;
            while y < oy1 {
                let mut x = ox0;
                while x < ox1 {
                    let pa = a.get_clamped(x - ax.round() as i32, y - ay.round() as i32);
                    let pb = b.get_clamped(x - bx.round() as i32, y - by.round() as i32);
                    if pa[3] > 0.5 && pb[3] > 0.5 {
                        sum_a += f64::from(linear_luma([pa[0], pa[1], pa[2]])) * f64::from(gains[i - 1]);
                        sum_b += f64::from(linear_luma([pb[0], pb[1], pb[2]]));
                        cnt += 1;
                    }
                    x += stride.max(1);
                }
                y += stride.max(1);
            }
        }
        if cnt >= 16 && sum_b > 1e-4 {
            let ratio = (sum_a / sum_b).clamp(0.65, 1.55) as f32;
            gains[i] = ratio;
        }
    }

    // 4. Place each tile on canvas + compute distance-to-center / DP seam weights + push-pull edge pad.
    let mut canvas_layers: Vec<LinearImageF32> = Vec::with_capacity(prepared.len());
    let mut layer_masks: Vec<Vec<bool>> = Vec::with_capacity(prepared.len());
    let mut layer_centers: Vec<(f32, f32)> = Vec::with_capacity(prepared.len());

    for (idx, (im, &(ox, oy))) in prepared.iter().zip(&offsets).enumerate() {
        let mut canvas = LinearImageF32::new_zeroed(out_w, out_h)?;
        for px in &mut canvas.pixels {
            *px = [0.0, 0.0, 0.0, 0.0];
        }
        let mut valid = vec![false; cn];
        let gx = ox - min_x;
        let gy = oy - min_y;
        let gain = gains[idx];
        let x0 = gx.floor().max(0.0) as usize;
        let y0 = gy.floor().max(0.0) as usize;
        let x1 = (gx + im.width as f32).ceil().min(cw as f32) as usize;
        let y1 = (gy + im.height as f32).ceil().min(ch as f32) as usize;
        for y in y0..y1 {
            let sy = y as f32 - gy;
            if sy < 0.0 || sy > (im.height - 1) as f32 {
                continue;
            }
            for x in x0..x1 {
                let sx = x as f32 - gx;
                if sx < 0.0 || sx > (im.width - 1) as f32 {
                    continue;
                }
                let p = sample_bilinear_linear(im, sx, sy);
                if p[3] > 0.01 {
                    canvas.pixels[y * cw + x] = [p[0] * gain, p[1] * gain, p[2] * gain, p[3]];
                    valid[y * cw + x] = true;
                }
            }
        }
        // Nearest-edge color bleed into invalid pixels so Burt–Adelson pyramid never darkens edges.
        let (_, voronoi) = crate::photo_algo::edt_2d_with_voronoi(&valid, cw, ch);
        for i in 0..cn {
            if !valid[i] {
                let src_idx = voronoi[i] as usize;
                if src_idx < cn {
                    let s = canvas.pixels[src_idx];
                    canvas.pixels[i] = [s[0], s[1], s[2], 0.0];
                }
            }
        }
        canvas_layers.push(canvas);
        layer_masks.push(valid);
        layer_centers.push((gx + im.width as f32 * 0.5, gy + im.height as f32 * 0.5));
    }

    // 5. Assign minimum-distance Voronoi seam labels refined by color-agreement cost in overlaps.
    let mut weights: Vec<Vec<f32>> = vec![vec![0.0_f32; cn]; prepared.len()];
    for y in 0..ch {
        let row = y * cw;
        for x in 0..cw {
            let i = row + x;
            let mut best_k: Option<usize> = None;
            let mut best_d2 = f32::INFINITY;
            for k in 0..prepared.len() {
                if !layer_masks[k][i] {
                    continue;
                }
                let (cx, cy) = layer_centers[k];
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let d2 = dx * dx + dy * dy;
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_k = Some(k);
                }
            }
            if let Some(k) = best_k {
                weights[k][i] = 1.0;
            }
        }
    }

    // Refine overlap boundaries with DP minimum-color-difference vertical cut between consecutive tiles!
    for k in 1..prepared.len() {
        let (left_w, right_w) = weights.split_at_mut(k);
        refine_overlap_dp_seam(
            &canvas_layers[k - 1],
            &canvas_layers[k],
            &layer_masks[k - 1],
            &layer_masks[k],
            &mut left_w[k - 1],
            &mut right_w[0],
            cw,
            ch,
        );
    }

    let mut blended = blend_multiband_linear(&canvas_layers, &weights, None)?;
    // Preserve exact combined alpha coverage
    for i in 0..cn {
        let covered = layer_masks.iter().any(|m| m[i]);
        blended.pixels[i][3] = if covered { 1.0 } else { 0.0 };
    }
    Ok(blended)
}

#[allow(clippy::too_many_arguments)]
fn refine_overlap_dp_seam(
    a: &LinearImageF32,
    b: &LinearImageF32,
    mask_a: &[bool],
    mask_b: &[bool],
    wt_a: &mut [f32],
    wt_b: &mut [f32],
    cw: usize,
    ch: usize,
) {
    let mut x_min = cw;
    let mut x_max = 0usize;
    let mut y_min = ch;
    let mut y_max = 0usize;
    for y in 0..ch {
        for x in 0..cw {
            let i = y * cw + x;
            if mask_a[i] && mask_b[i] {
                x_min = x_min.min(x);
                x_max = x_max.max(x);
                y_min = y_min.min(y);
                y_max = y_max.max(y);
            }
        }
    }
    if x_max <= x_min + 3 || y_max <= y_min + 3 {
        return;
    }
    let ow = x_max - x_min + 1;
    let oh = y_max - y_min + 1;
    let mut dp = vec![0.0_f32; ow * oh];
    let mut back = vec![0u8; ow * oh];

    for r in 0..oh {
        let y = y_min + r;
        for c in 0..ow {
            let x = x_min + c;
            let idx = y * cw + x;
            let pa = a.pixels[idx];
            let pb = b.pixels[idx];
            let cost = if mask_a[idx] && mask_b[idx] {
                (pa[0] - pb[0]).abs() + (pa[1] - pb[1]).abs() + (pa[2] - pb[2]).abs()
            } else {
                100.0
            };
            if r == 0 {
                dp[c] = cost;
            } else {
                let prev_row = (r - 1) * ow;
                let mut best = dp[prev_row + c];
                let mut dir = 1u8;
                if c > 0 && dp[prev_row + c - 1] < best {
                    best = dp[prev_row + c - 1];
                    dir = 0;
                }
                if c + 1 < ow && dp[prev_row + c + 1] < best {
                    best = dp[prev_row + c + 1];
                    dir = 2;
                }
                dp[r * ow + c] = best + cost;
                back[r * ow + c] = dir;
            }
        }
    }

    let last_row = (oh - 1) * ow;
    let mut seam_c = 0usize;
    let mut best_end = f32::INFINITY;
    for c in 0..ow {
        if dp[last_row + c] < best_end {
            best_end = dp[last_row + c];
            seam_c = c;
        }
    }

    let mut seam_x = vec![0usize; oh];
    let mut cur_c = seam_c;
    for r in (0..oh).rev() {
        seam_x[r] = x_min + cur_c;
        if r > 0 {
            cur_c = match back[r * ow + cur_c] {
                0 => cur_c.saturating_sub(1),
                2 => (cur_c + 1).min(ow - 1),
                _ => cur_c,
            };
        }
    }

    for r in 0..oh {
        let y = y_min + r;
        let sx = seam_x[r];
        for x in x_min..=x_max {
            let i = y * cw + x;
            if mask_a[i] && mask_b[i] {
                if x < sx {
                    wt_a[i] = 1.0;
                    wt_b[i] = 0.0;
                } else {
                    wt_a[i] = 0.0;
                    wt_b[i] = 1.0;
                }
            }
        }
    }
}

// ============================================================================
// 5. Auto Scan-Crop & Straighten (Otsu + Convex Hull + Freeman–Shapira MinRect)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FoundPhoto {
    pub center: [f64; 2],
    pub width: f64,
    pub height: f64,
    /// Clockwise rotation in degrees (`-45..=45`) making the photo upright.
    pub angle_deg: f64,
    pub area_fraction: f64,
}

fn convex_hull_2d(mut pts: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    pts.dedup();
    if pts.len() < 3 {
        return pts;
    }
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut lower: Vec<[f64; 2]> = Vec::new();
    for p in &pts {
        while lower.len() >= 2 && cross(lower[lower.len() - 2], lower[lower.len() - 1], *p) <= 0.0 {
            lower.pop();
        }
        lower.push(*p);
    }
    let mut upper: Vec<[f64; 2]> = Vec::new();
    for p in pts.iter().rev() {
        while upper.len() >= 2 && cross(upper[upper.len() - 2], upper[upper.len() - 1], *p) <= 0.0 {
            upper.pop();
        }
        upper.push(*p);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

/// Freeman–Shapira minimum-area enclosing rectangle of a convex hull.
fn min_area_rect(hull: &[[f64; 2]]) -> Option<([f64; 2], f64, f64, f64)> {
    let n = hull.len();
    if n < 3 {
        return None;
    }
    let mut best_area = f64::INFINITY;
    let mut best = ([0.0, 0.0], 0.0, 0.0, 0.0);
    for i in 0..n {
        let a = hull[i];
        let b = hull[(i + 1) % n];
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let len = dx.hypot(dy);
        if len < 1e-9 {
            continue;
        }
        let ux = dx / len;
        let uy = dy / len;
        let vx = -uy;
        let vy = ux;
        let (mut u0, mut u1) = (f64::INFINITY, f64::NEG_INFINITY);
        let (mut v0, mut v1) = (f64::INFINITY, f64::NEG_INFINITY);
        for p in hull {
            let pu = p[0] * ux + p[1] * uy;
            let pv = p[0] * vx + p[1] * vy;
            u0 = u0.min(pu);
            u1 = u1.max(pu);
            v0 = v0.min(pv);
            v1 = v1.max(pv);
        }
        let rw = u1 - u0;
        let rh = v1 - v0;
        let area = rw * rh;
        if area < best_area {
            best_area = area;
            let cu = 0.5 * (u0 + u1);
            let cv = 0.5 * (v0 + v1);
            let cx = cu * ux + cv * vx;
            let cy = cu * uy + cv * vy;
            let mut angle = uy.atan2(ux).to_degrees();
            let mut w_out = rw;
            let mut h_out = rh;
            while angle <= -45.0 {
                angle += 90.0;
                std::mem::swap(&mut w_out, &mut h_out);
            }
            while angle > 45.0 {
                angle -= 90.0;
                std::mem::swap(&mut w_out, &mut h_out);
            }
            best = ([cx, cy], w_out, h_out, angle);
        }
    }
    best_area.is_finite().then_some(best)
}

/// Detects rotated photos on a uniform flatbed scanner background (sorted largest first).
pub fn detect_scanned_photos(img: &LinearImageF32) -> Vec<FoundPhoto> {
    let w = img.width as usize;
    let h = img.height as usize;
    if w < 16 || h < 16 {
        return Vec::new();
    }

    // 1. Border median background color in sRGB
    let mut br = Vec::with_capacity(2 * (w + h));
    let mut bg = Vec::with_capacity(2 * (w + h));
    let mut bb = Vec::with_capacity(2 * (w + h));
    let mut push_px = |x: usize, y: usize| {
        let p = img.pixels[y * w + x];
        br.push(linear_to_srgb(p[0]));
        bg.push(linear_to_srgb(p[1]));
        bb.push(linear_to_srgb(p[2]));
    };
    for x in 0..w {
        push_px(x, 0);
        push_px(x, h - 1);
    }
    for y in 1..h - 1 {
        push_px(0, y);
        push_px(w - 1, y);
    }
    let median = |v: &mut Vec<f32>| -> f32 {
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    };
    let bg_rgb = [median(&mut br), median(&mut bg), median(&mut bb)];

    // 2. Work on downsampled grid (~256px max side) for Otsu + morphology + CC labeling.
    let step = (w.max(h) / 256).max(1);
    let sw = w.div_ceil(step);
    let sh = h.div_ceil(step);
    let mut dist = vec![0.0_f32; sw * sh];
    for sy in 0..sh {
        let y = (sy * step).min(h - 1);
        for sx in 0..sw {
            let x = (sx * step).min(w - 1);
            let p = img.pixels[y * w + x];
            let dr = linear_to_srgb(p[0]) - bg_rgb[0];
            let dg = linear_to_srgb(p[1]) - bg_rgb[1];
            let db = linear_to_srgb(p[2]) - bg_rgb[2];
            dist[sy * sw + sx] = ((dr * dr + dg * dg + db * db) / 3.0).sqrt().clamp(0.0, 1.0);
        }
    }
    let thr = otsu_threshold(&dist).clamp(0.04, 0.45);
    let raw_fg: Vec<bool> = dist.iter().map(|&d| d > thr).collect();
    // Morphological close (fill speckles) then open (drop dust).
    let closed = morph_mask(&morph_mask(&raw_fg, sw, sh, 2, true, false), sw, sh, 2, false, false);
    let cleaned = morph_mask(&morph_mask(&closed, sw, sh, 1, false, false), sw, sh, 1, true, false);
    let (labels, sizes) = connected_components_8(&cleaned, sw, sh);

    let min_area = ((sw * sh) / 50).max(16);
    let total_px = (w as f64) * (h as f64);
    let mut found = Vec::new();
    for (ci, &sz) in sizes.iter().enumerate() {
        if sz < min_area {
            continue;
        }
        let cid = (ci + 1) as u32;
        let mut pts: Vec<[f64; 2]> = Vec::new();
        for sy in 0..sh {
            for sx in 0..sw {
                let idx = sy * sw + sx;
                if labels[idx] != cid {
                    continue;
                }
                // Keep only boundary pixels for fast convex hull
                let is_boundary = sx == 0
                    || sy == 0
                    || sx + 1 == sw
                    || sy + 1 == sh
                    || labels[idx - 1] != cid
                    || labels[idx + 1] != cid
                    || labels[idx - sw] != cid
                    || labels[idx + sw] != cid;
                if is_boundary {
                    pts.push([
                        (sx * step) as f64 + 0.5 * step as f64,
                        (sy * step) as f64 + 0.5 * step as f64,
                    ]);
                }
            }
        }
        let hull = convex_hull_2d(pts);
        if let Some((center, rw, rh, angle_deg)) = min_area_rect(&hull) {
            if rw >= 8.0 && rh >= 8.0 {
                found.push(FoundPhoto {
                    center,
                    width: rw,
                    height: rh,
                    angle_deg,
                    area_fraction: (rw * rh / total_px).clamp(0.0, 1.0),
                });
            }
        }
    }
    found.sort_by(|a, b| b.area_fraction.total_cmp(&a.area_fraction));
    found
}

/// Detects the primary rotated photo on a scan and extracts it upright via linear bilinear sampling.
pub fn auto_scan_crop(img: &LinearImageF32) -> ZStudioResult<(LinearImageF32, Option<FoundPhoto>)> {
    let photos = detect_scanned_photos(img);
    let Some(photo) = photos.first().copied() else {
        return Ok((img.clone(), None));
    };
    let out_w = (photo.width.round() as u32).clamp(4, img.width.max(4));
    let out_h = (photo.height.round() as u32).clamp(4, img.height.max(4));
    validate_darkroom_dims(out_w, out_h)?;

    let (sin_a, cos_a) = photo.angle_deg.to_radians().sin_cos();
    let hw = out_w as f64 * 0.5;
    let hh = out_h as f64 * 0.5;
    let mut out = LinearImageF32::new_zeroed(out_w, out_h)?;

    for y in 0..out_h as usize {
        let ly = (y as f64 + 0.5) - hh;
        for x in 0..out_w as usize {
            let lx = (x as f64 + 0.5) - hw;
            let sx = (photo.center[0] + cos_a * lx - sin_a * ly) as f32;
            let sy = (photo.center[1] + sin_a * lx + cos_a * ly) as f32;
            out.pixels[y * out_w as usize + x] = sample_bilinear_linear(
                img,
                sx.clamp(0.0, (img.width - 1) as f32),
                sy.clamp(0.0, (img.height - 1) as f32),
            );
        }
    }
    Ok((out, Some(photo)))
}
