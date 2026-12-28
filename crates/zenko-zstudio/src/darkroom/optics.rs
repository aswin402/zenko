//! LightCraft-inspired Local Contrast, Optical Restoration, Resampling, and Retouching Kernels:
//! - He et al. O(N) Guided Image Filter -> Halo-Free Clarity & Texture + Dark-Channel Prior Dehaze
//! - Multi-scale Edge-Preserving À-trous Luma/Chroma 2D Denoise (in Oklab)
//! - Deterministic PatchMatch + SOR Poisson Membrane Content-Aware Heal / Inpaint
//! - Separable Lanczos3 Resampling, Arbitrary-Angle Straighten (with inscribed auto-crop),
//!   Brown–Conrady Lens Distortion + Lateral Chromatic Aberration + Perspective Keystone Warp
//! - Halo-Damped Smart Sharpen, Highlight-Priority Vignette, and Resolution-Independent Film Grain

use super::{
    LinearImageF32, MAX_GUIDED_RADIUS, MAX_INPAINT_ITERS, MAX_INPAINT_REGIONS, linear_luma,
    linear_rgb_to_oklab, linear_to_srgb, oklab_to_linear_rgb, smoothstep_f32, srgb_to_linear,
    validate_darkroom_dims,
};
use crate::error::ZStudioResult;
use crate::motion::StudioRng;
use crate::scene::ImageFit;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

// ============================================================================
// 1. O(N) Separable Box Mean & He et al. Guided Filter
// ============================================================================

pub(crate) fn box_mean_f32(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    if w == 0 || h == 0 || radius == 0 {
        return src.to_vec();
    }
    let r = radius.min(MAX_GUIDED_RADIUS);
    let mut tmp = vec![0.0_f32; w * h];
    let mut dst = vec![0.0_f32; w * h];

    // Horizontal sliding sum in f64 to avoid precision drift
    for y in 0..h {
        let row = y * w;
        let mut acc = 0.0_f64;
        for dx in 0..=r {
            let sx = dx.min(w - 1);
            acc += f64::from(src[row + sx]);
        }
        acc += f64::from(src[row]) * (r as f64);
        let denom = (2 * r + 1) as f64;
        for x in 0..w {
            tmp[row + x] = (acc / denom) as f32;
            let add_x = (x + r + 1).min(w - 1);
            let sub_x = x.saturating_sub(r);
            acc += f64::from(src[row + add_x]) - f64::from(src[row + sub_x]);
        }
    }

    // Vertical sliding sum
    let denom = (2 * r + 1) as f64;
    for x in 0..w {
        let mut acc = 0.0_f64;
        for dy in 0..=r {
            let sy = dy.min(h - 1);
            acc += f64::from(tmp[sy * w + x]);
        }
        acc += f64::from(tmp[x]) * (r as f64);
        for y in 0..h {
            dst[y * w + x] = (acc / denom) as f32;
            let add_y = (y + r + 1).min(h - 1);
            let sub_y = y.saturating_sub(r);
            acc += f64::from(tmp[add_y * w + x]) - f64::from(tmp[sub_y * w + x]);
        }
    }
    dst
}

/// Exact O(W*H) He et al. Guided Image Filter smoothing `p` while respecting edges in `guide`.
pub(crate) fn guided_filter_f32(
    guide: &[f32],
    p: &[f32],
    w: usize,
    h: usize,
    radius: usize,
    eps: f32,
) -> Vec<f32> {
    let n = w * h;
    if n == 0 || guide.len() != n || p.len() != n || radius == 0 {
        return p.to_vec();
    }
    let mean_i = box_mean_f32(guide, w, h, radius);
    let mean_p = box_mean_f32(p, w, h, radius);

    let mut ii = vec![0.0_f32; n];
    let mut ip = vec![0.0_f32; n];
    for k in 0..n {
        ii[k] = guide[k] * guide[k];
        ip[k] = guide[k] * p[k];
    }
    let mean_ii = box_mean_f32(&ii, w, h, radius);
    let mean_ip = box_mean_f32(&ip, w, h, radius);

    let mut a = vec![0.0_f32; n];
    let mut b = vec![0.0_f32; n];
    let e = eps.max(1e-6);
    for k in 0..n {
        let var_i = (mean_ii[k] - mean_i[k] * mean_i[k]).max(0.0);
        let cov_ip = mean_ip[k] - mean_i[k] * mean_p[k];
        let ak = cov_ip / (var_i + e);
        a[k] = ak;
        b[k] = mean_p[k] - ak * mean_i[k];
    }

    let mean_a = box_mean_f32(&a, w, h, radius);
    let mean_b = box_mean_f32(&b, w, h, radius);
    let mut out = vec![0.0_f32; n];
    for k in 0..n {
        out[k] = mean_a[k] * guide[k] + mean_b[k];
    }
    out
}

// ============================================================================
// 2. Halo-Free Guided Clarity & Texture + Dark-Channel Prior Dehaze
// ============================================================================

/// Applies LightCraft-style edge-aware multi-scale Clarity (midtone punch) and Texture (fine detail)
/// on log-luminance using He et al. Guided Filter decomposition (zero halos).
pub fn apply_clarity_and_texture(
    img: &mut LinearImageF32,
    clarity: f32,
    texture: f32,
    base_radius: u32,
) {
    let cl = clarity.clamp(-1.0, 1.0);
    let tx = texture.clamp(-1.0, 1.0);
    if cl.abs() <= 1e-4 && tx.abs() <= 1e-4 {
        return;
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    if n == 0 {
        return;
    }

    let mut log_luma = vec![0.0_f32; n];
    let mut perc_luma = vec![0.0_f32; n];
    for (k, p) in img.pixels.iter().enumerate() {
        let y = linear_luma([p[0], p[1], p[2]]);
        log_luma[k] = (y + 1e-4).ln();
        perc_luma[k] = y.clamp(0.0, 1.0).powf(1.0 / 2.2);
    }

    let r_clarity = (base_radius as usize).clamp(4, MAX_GUIDED_RADIUS);
    let r_texture = (r_clarity / 4).clamp(1, 10);

    let base_clarity = if cl.abs() > 1e-4 {
        Some(guided_filter_f32(&log_luma, &log_luma, w, h, r_clarity, 0.08))
    } else {
        None
    };
    let base_texture = if tx.abs() > 1e-4 {
        Some(guided_filter_f32(&log_luma, &log_luma, w, h, r_texture, 0.025))
    } else {
        None
    };

    for (k, p) in img.pixels.iter_mut().enumerate() {
        let t = perc_luma[k];
        // Bell weight centers Clarity strictly on midtones so blacks aren't crushed & whites aren't blown
        let mid_w = (4.0 * t * (1.0 - t)).clamp(0.08, 1.0);
        let mut delta_log = 0.0_f32;
        if let Some(ref bc) = base_clarity {
            delta_log += (log_luma[k] - bc[k]).clamp(-1.2, 1.2) * cl * 0.95 * mid_w;
        }
        if let Some(ref bt) = base_texture {
            delta_log += (log_luma[k] - bt[k]).clamp(-0.9, 0.9) * tx * 0.85;
        }
        let mult = delta_log.clamp(-1.8, 1.8).exp();
        p[0] = (p[0] * mult).max(0.0);
        p[1] = (p[1] * mult).max(0.0);
        p[2] = (p[2] * mult).max(0.0);
    }
}

/// Applies He et al. Dark-Channel Prior Dehaze with guided-filter transmission map refinement.
/// Positive `strength` removes haze/fog crisply; negative `strength` adds dreamy atmospheric glow.
pub fn apply_dehaze(img: &mut LinearImageF32, strength: f32, radius: u32) {
    let s = strength.clamp(-1.0, 1.0);
    if s.abs() <= 1e-4 {
        return;
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    if n == 0 {
        return;
    }

    // Work in perceptual sRGB [0, 1] for stable atmospheric airlight estimation
    let mut srgb = vec![[0.0_f32; 3]; n];
    let mut min_c = vec![0.0_f32; n];
    let mut luma = vec![0.0_f32; n];
    for (k, p) in img.pixels.iter().enumerate() {
        let sr = linear_to_srgb(p[0]);
        let sg = linear_to_srgb(p[1]);
        let sb = linear_to_srgb(p[2]);
        srgb[k] = [sr, sg, sb];
        min_c[k] = sr.min(sg).min(sb);
        luma[k] = 0.2126 * sr + 0.7152 * sg + 0.0722 * sb;
    }

    // Negative dehaze: soft atmospheric veil / halation glow
    if s < 0.0 {
        let glow_r = (radius as usize).clamp(4, MAX_GUIDED_RADIUS);
        let haze_luma = box_mean_f32(&luma, w, h, glow_r);
        let veil = (-s) * 0.45;
        for (k, p) in img.pixels.iter_mut().enumerate() {
            let a = (0.72 + 0.25 * haze_luma[k]).clamp(0.0, 1.0);
            let nr = srgb[k][0] * (1.0 - veil) + a * veil;
            let ng = srgb[k][1] * (1.0 - veil) + a * veil;
            let nb = srgb[k][2] * (1.0 - veil) + a * veil;
            p[0] = srgb_to_linear(nr);
            p[1] = srgb_to_linear(ng);
            p[2] = srgb_to_linear(nb);
        }
        return;
    }

    // 1. Separable 2D morphological erosion for Dark Channel Prior
    let patch_r = ((radius as usize) / 2).clamp(2, 12);
    let mut tmp_min = vec![1.0_f32; n];
    let mut dark = vec![1.0_f32; n];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let x0 = x.saturating_sub(patch_r);
            let x1 = (x + patch_r).min(w - 1);
            let mut m = 1.0_f32;
            for sx in x0..=x1 {
                m = m.min(min_c[row + sx]);
            }
            tmp_min[row + x] = m;
        }
    }
    for x in 0..w {
        for y in 0..h {
            let y0 = y.saturating_sub(patch_r);
            let y1 = (y + patch_r).min(h - 1);
            let mut m = 1.0_f32;
            for sy in y0..=y1 {
                m = m.min(tmp_min[sy * w + x]);
            }
            dark[y * w + x] = m;
        }
    }

    // 2. Estimate atmospheric light A from top-0.5% brightest dark-channel pixels (deterministic)
    let mut hist = [0usize; 256];
    for &d in &dark {
        hist[(d.clamp(0.0, 1.0) * 255.0) as usize] += 1;
    }
    let target_top = (n / 200).max(1);
    let mut accum = 0usize;
    let mut thresh_bin = 255usize;
    for b in (0..256).rev() {
        accum += hist[b];
        thresh_bin = b;
        if accum >= target_top {
            break;
        }
    }
    let thresh = (thresh_bin as f32) / 255.0;
    let mut air = [0.0_f64; 3];
    let mut air_cnt = 0usize;
    for k in 0..n {
        if dark[k] >= thresh {
            air[0] += f64::from(srgb[k][0]);
            air[1] += f64::from(srgb[k][1]);
            air[2] += f64::from(srgb[k][2]);
            air_cnt += 1;
        }
    }
    let airlight = if air_cnt > 0 {
        [
            ((air[0] / air_cnt as f64) as f32).clamp(0.45, 0.98),
            ((air[1] / air_cnt as f64) as f32).clamp(0.45, 0.98),
            ((air[2] / air_cnt as f64) as f32).clamp(0.45, 0.98),
        ]
    } else {
        [0.85, 0.88, 0.92]
    };

    // 3. Initial transmission map + guided-filter edge refinement
    let omega = 0.85 * s;
    let mut t_raw = vec![1.0_f32; n];
    for k in 0..n {
        let norm_d = (srgb[k][0] / airlight[0])
            .min(srgb[k][1] / airlight[1])
            .min(srgb[k][2] / airlight[2]);
        t_raw[k] = (1.0 - omega * norm_d).clamp(0.15, 1.0);
    }
    let guide_r = (radius as usize).clamp(6, MAX_GUIDED_RADIUS);
    let t_refined = guided_filter_f32(&luma, &t_raw, w, h, guide_r, 0.004);

    // 4. Recover clear scene radiance with soft black-floor guard (avoiding LightCraft #1237 crush)
    let t_min = (0.28 - 0.14 * s).clamp(0.14, 0.35);
    for (k, p) in img.pixels.iter_mut().enumerate() {
        let tk = t_refined[k].clamp(t_min, 1.0);
        let jr = ((srgb[k][0] - airlight[0]) / tk + airlight[0]).clamp(0.0, 1.0);
        let jg = ((srgb[k][1] - airlight[1]) / tk + airlight[1]).clamp(0.0, 1.0);
        let jb = ((srgb[k][2] - airlight[2]) / tk + airlight[2]).clamp(0.0, 1.0);
        p[0] = srgb_to_linear(jr);
        p[1] = srgb_to_linear(jg);
        p[2] = srgb_to_linear(jb);
    }
}

// ============================================================================
// 3. Multi-Scale Edge-Preserving 2D Luma/Chroma Denoise (Oklab À-trous)
// ============================================================================

/// Separates luminance and perceptual Oklab chroma `(a, b)` and runs 3-scale edge-preserving
/// À-trous wavelet denoising so chroma noise disappears without smearing crisp luminance edges.
pub fn apply_denoise_2d(
    img: &mut LinearImageF32,
    luma_strength: f32,
    chroma_strength: f32,
    detail_preserve: f32,
) {
    let ls = luma_strength.clamp(0.0, 1.0);
    let cs = chroma_strength.clamp(0.0, 1.0);
    if ls <= 1e-4 && cs <= 1e-4 {
        return;
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    if n < 4 {
        return;
    }

    let mut cur: Vec<[f32; 3]> = img
        .pixels
        .iter()
        .map(|p| linear_rgb_to_oklab([p[0], p[1], p[2]]))
        .collect();
    let mut next = vec![[0.0_f32; 3]; n];

    let sigma_l = (0.015 + ls * 0.12) * (1.15 - detail_preserve.clamp(0.0, 1.0) * 0.75);
    let sigma_c = 0.018 + cs * 0.16;
    let inv_2sl2 = 1.0 / (2.0 * sigma_l * sigma_l).max(1e-7);
    let inv_2sc2 = 1.0 / (2.0 * sigma_c * sigma_c).max(1e-7);

    // 3x3 B3-spline kernel weights [1/16, 1/8, 1/16; 1/8, 1/4, 1/8; 1/16, 1/8, 1/16]
    const KERNEL: [f32; 3] = [0.25, 0.5, 0.25];
    for &step in &[1i32, 2i32, 4i32] {
        for y in 0..h {
            for x in 0..w {
                let c = cur[y * w + x];
                let mut sum_l = 0.0_f32;
                let mut wt_l = 0.0_f32;
                let mut sum_a = 0.0_f32;
                let mut sum_b = 0.0_f32;
                let mut wt_c = 0.0_f32;

                for (ky_i, &kw_y) in KERNEL.iter().enumerate() {
                    let sy = (y as i32 + (ky_i as i32 - 1) * step).clamp(0, (h - 1) as i32) as usize;
                    let srow = sy * w;
                    for (kx_i, &kw_x) in KERNEL.iter().enumerate() {
                        let sx = (x as i32 + (kx_i as i32 - 1) * step).clamp(0, (w - 1) as i32) as usize;
                        let s = cur[srow + sx];
                        let spatial = kw_x * kw_y;
                        let dl = s[0] - c[0];
                        let da = s[1] - c[1];
                        let db = s[2] - c[2];

                        if ls > 1e-4 {
                            let wl = spatial * (-(dl * dl) * inv_2sl2).exp();
                            sum_l += s[0] * wl;
                            wt_l += wl;
                        }
                        if cs > 1e-4 {
                            // Chroma weight also respects strong luminance edges to prevent color bleed!
                            let dc2 = da * da + db * db + dl * dl * 0.35;
                            let wc = spatial * (-dc2 * inv_2sc2).exp();
                            sum_a += s[1] * wc;
                            sum_b += s[2] * wc;
                            wt_c += wc;
                        }
                    }
                }

                let out_l = if ls > 1e-4 && wt_l > 1e-6 {
                    c[0] + (sum_l / wt_l - c[0]) * ls
                } else {
                    c[0]
                };
                let (out_a, out_b) = if cs > 1e-4 && wt_c > 1e-6 {
                    (
                        c[1] + (sum_a / wt_c - c[1]) * cs,
                        c[2] + (sum_b / wt_c - c[2]) * cs,
                    )
                } else {
                    (c[1], c[2])
                };
                next[y * w + x] = [out_l, out_a, out_b];
            }
        }
        std::mem::swap(&mut cur, &mut next);
    }

    for (dst, lab) in img.pixels.iter_mut().zip(cur.into_iter()) {
        let rgb = oklab_to_linear_rgb(lab);
        dst[0] = rgb[0];
        dst[1] = rgb[1];
        dst[2] = rgb[2];
    }
}

// ============================================================================
// 4. Content-Aware Spot Heal & PatchMatch + Poisson Membrane Inpainting
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InpaintMode {
    /// Synthesizes missing texture via PatchMatch + seamless Poisson membrane gradient solve.
    #[default]
    PatchMatchFill,
    /// Pure Poisson harmonic/membrane seamless spot healing (ideal for dust/blemish removal).
    Heal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum InpaintRegion {
    Circle {
        cx: f32,
        cy: f32,
        radius: f32,
    },
    Rect {
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    },
}

/// Content-aware object/blemish removal inspired by LightCraft's `crates/inpaint`:
/// runs deterministic PatchMatch nearest-neighbor synthesis followed by SOR Poisson membrane blending.
pub fn apply_inpaint_regions(
    img: &mut LinearImageF32,
    regions: &[InpaintRegion],
    mode: InpaintMode,
    patch_radius: u32,
    iterations: u32,
    seed: u64,
) {
    if regions.is_empty() {
        return;
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    if w < 4 || h < 4 {
        return;
    }

    let mut hole = vec![false; n];
    let mut hole_pixels = Vec::<(usize, usize)>::new();
    for reg in regions.iter().take(MAX_INPAINT_REGIONS) {
        match *reg {
            InpaintRegion::Circle { cx, cy, radius } => {
                let r = radius.abs().max(1.0);
                let r2 = r * r;
                let x0 = ((cx - r).floor().max(0.0) as usize).min(w - 1);
                let x1 = ((cx + r).ceil().max(0.0) as usize).min(w - 1);
                let y0 = ((cy - r).floor().max(0.0) as usize).min(h - 1);
                let y1 = ((cy + r).ceil().max(0.0) as usize).min(h - 1);
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let dx = x as f32 - cx;
                        let dy = y as f32 - cy;
                        if dx * dx + dy * dy <= r2 && !hole[y * w + x] {
                            hole[y * w + x] = true;
                            hole_pixels.push((x, y));
                        }
                    }
                }
            }
            InpaintRegion::Rect {
                x,
                y,
                width,
                height,
            } => {
                let x0 = (x as usize).min(w - 1);
                let y0 = (y as usize).min(h - 1);
                let x1 = x0.saturating_add(width as usize).min(w);
                let y1 = y0.saturating_add(height as usize).min(h);
                for py in y0..y1 {
                    for px in x0..x1 {
                        if !hole[py * w + px] {
                            hole[py * w + px] = true;
                            hole_pixels.push((px, py));
                        }
                    }
                }
            }
        }
    }
    if hole_pixels.is_empty() {
        return;
    }

    // Collect valid source anchor ring around hole bounding box
    let mut valid_samples = Vec::<(usize, usize)>::new();
    let stride = ((w * h) / 4096).max(1);
    for y in (0..h).step_by(stride.min(8).max(1)) {
        for x in (0..w).step_by(stride.min(8).max(1)) {
            if !hole[y * w + x] {
                valid_samples.push((x, y));
            }
        }
    }
    if valid_samples.is_empty() {
        return;
    }

    let mut guide = img.pixels.clone();
    let pr = (patch_radius as i32).clamp(1, 4);

    if matches!(mode, InpaintMode::PatchMatchFill) {
        // Initialize nearest-neighbor field (NNF) with deterministic random valid source pixels
        let mut rng = StudioRng::new(seed ^ 0x51A7_C413);
        let mut nnf_x = vec![0usize; n];
        let mut nnf_y = vec![0usize; n];
        let mut nnf_cost = vec![f32::INFINITY; n];

        for &(hx, hy) in &hole_pixels {
            let pick = (rng.next_u64() as usize) % valid_samples.len();
            let (sx, sy) = valid_samples[pick];
            nnf_x[hy * w + hx] = sx;
            nnf_y[hy * w + hx] = sy;
            guide[hy * w + hx] = img.pixels[sy * w + sx];
        }

        let patch_cost = |tx: usize, ty: usize, sx: usize, sy: usize, buf: &[[f32; 4]]| -> f32 {
            let mut sum = 0.0_f32;
            let mut cnt = 0.0_f32;
            for dy in -pr..=pr {
                let ny_t = (ty as i32 + dy).clamp(0, (h - 1) as i32) as usize;
                let ny_s = (sy as i32 + dy).clamp(0, (h - 1) as i32) as usize;
                for dx in -pr..=pr {
                    let nx_t = (tx as i32 + dx).clamp(0, (w - 1) as i32) as usize;
                    let nx_s = (sx as i32 + dx).clamp(0, (w - 1) as i32) as usize;
                    if hole[ny_s * w + nx_s] {
                        return 1e6;
                    }
                    let a = buf[ny_t * w + nx_t];
                    let b = img.pixels[ny_s * w + nx_s];
                    let weight = if hole[ny_t * w + nx_t] { 0.35 } else { 2.5 };
                    let d = (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2);
                    sum += d * weight;
                    cnt += weight;
                }
            }
            sum / cnt.max(1e-4)
        };

        for &(hx, hy) in &hole_pixels {
            let idx = hy * w + hx;
            nnf_cost[idx] = patch_cost(hx, hy, nnf_x[idx], nnf_y[idx], &guide);
        }

        // 4 PatchMatch propagation + exponential random search passes
        for pass in 0..4 {
            let forward = pass % 2 == 0;
            let order: Box<dyn Iterator<Item = &(usize, usize)>> = if forward {
                Box::new(hole_pixels.iter())
            } else {
                Box::new(hole_pixels.iter().rev())
            };
            for &(hx, hy) in order {
                let idx = hy * w + hx;
                let mut best_x = nnf_x[idx];
                let mut best_y = nnf_y[idx];
                let mut best_c = nnf_cost[idx];

                // Neighbor propagation
                let neighbors: [(i32, i32); 2] = if forward {
                    [(-1, 0), (0, -1)]
                } else {
                    [(1, 0), (0, 1)]
                };
                for (ndx, ndy) in neighbors {
                    let nx = hx as i32 + ndx;
                    let ny = hy as i32 + ndy;
                    if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                        let nidx = ny as usize * w + nx as usize;
                        if hole[nidx] {
                            let cx = (nnf_x[nidx] as i32 - ndx).clamp(0, (w - 1) as i32) as usize;
                            let cy = (nnf_y[nidx] as i32 - ndy).clamp(0, (h - 1) as i32) as usize;
                            if !hole[cy * w + cx] {
                                let c = patch_cost(hx, hy, cx, cy, &guide);
                                if c < best_c {
                                    best_c = c;
                                    best_x = cx;
                                    best_y = cy;
                                }
                            }
                        }
                    }
                }

                // Exponential random search
                let mut rad = (w.max(h) / 2).max(4) as i32;
                while rad >= 1 {
                    let rx = (best_x as i32 + ((rng.next_f32() * 2.0 - 1.0) * rad as f32) as i32)
                        .clamp(0, (w - 1) as i32) as usize;
                    let ry = (best_y as i32 + ((rng.next_f32() * 2.0 - 1.0) * rad as f32) as i32)
                        .clamp(0, (h - 1) as i32) as usize;
                    if !hole[ry * w + rx] {
                        let c = patch_cost(hx, hy, rx, ry, &guide);
                        if c < best_c {
                            best_c = c;
                            best_x = rx;
                            best_y = ry;
                        }
                    }
                    rad /= 2;
                }

                nnf_x[idx] = best_x;
                nnf_y[idx] = best_y;
                nnf_cost[idx] = best_c;
                guide[idx] = img.pixels[best_y * w + best_x];
            }
        }
    }

    // Poisson Membrane Gradient-Domain Solve (SOR Gauss-Seidel) for seamless lighting & seam blend
    let mut div = vec![[0.0_f32; 3]; hole_pixels.len()];
    if matches!(mode, InpaintMode::PatchMatchFill) {
        for (i, &(x, y)) in hole_pixels.iter().enumerate() {
            let c = guide[y * w + x];
            let l = guide[y * w + x.saturating_sub(1)];
            let r = guide[y * w + (x + 1).min(w - 1)];
            let u = guide[y.saturating_sub(1) * w + x];
            let d = guide[(y + 1).min(h - 1) * w + x];
            for ch in 0..3 {
                div[i][ch] = 4.0 * c[ch] - l[ch] - r[ch] - u[ch] - d[ch];
            }
        }
    }

    // Seed initial interior from guide
    for &(x, y) in &hole_pixels {
        img.pixels[y * w + x] = guide[y * w + x];
    }

    let iters = (iterations as usize).clamp(8, MAX_INPAINT_ITERS);
    let omega = 1.6_f32;
    for _ in 0..iters {
        for (i, &(x, y)) in hole_pixels.iter().enumerate() {
            let idx = y * w + x;
            let l = img.pixels[y * w + x.saturating_sub(1)];
            let r = img.pixels[y * w + (x + 1).min(w - 1)];
            let u = img.pixels[y.saturating_sub(1) * w + x];
            let d = img.pixels[(y + 1).min(h - 1) * w + x];
            for ch in 0..3 {
                let target = 0.25 * (l[ch] + r[ch] + u[ch] + d[ch] + div[i][ch]);
                let cur = img.pixels[idx][ch];
                img.pixels[idx][ch] = (cur + omega * (target - cur)).max(0.0);
            }
        }
    }
}

// ============================================================================
// 5. Lanczos3 Resampling, Arbitrary-Angle Straighten & Lens Optics Correction
// ============================================================================

#[inline]
fn lanczos3_weight(x: f32) -> f32 {
    let ax = x.abs();
    if ax < 1e-5 {
        1.0
    } else if ax >= 3.0 {
        0.0
    } else {
        let px = PI * ax;
        let px3 = px / 3.0;
        (px.sin() / px) * (px3.sin() / px3)
    }
}

/// High-precision separable Lanczos3 resampling in linear 32-bit float light (zero ringing halos on sRGB).
pub fn resize_lanczos3_f32(
    src: &LinearImageF32,
    req_w: u32,
    req_h: u32,
    fit: Option<ImageFit>,
) -> ZStudioResult<LinearImageF32> {
    validate_darkroom_dims(req_w, req_h)?;
    let (dst_w, dst_h) = match fit {
        Some(ImageFit::Contain) => {
            let sx = (req_w as f32) / (src.width.max(1) as f32);
            let sy = (req_h as f32) / (src.height.max(1) as f32);
            let s = sx.min(sy);
            (
                ((src.width as f32) * s).round().max(1.0) as u32,
                ((src.height as f32) * s).round().max(1.0) as u32,
            )
        }
        _ => (req_w, req_h),
    };
    validate_darkroom_dims(dst_w, dst_h)?;
    let sw = src.width as usize;
    let sh = src.height as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;

    // Horizontal pass: sw x sh -> dw x sh
    let mut mid = vec![[0.0_f32; 4]; dw * sh];
    let scale_x = (sw as f32) / (dw as f32);
    let support_x = (3.0 * scale_x.max(1.0)).ceil() as i32;
    let filter_scale_x = 1.0 / scale_x.max(1.0);

    for dx in 0..dw {
        let center = (dx as f32 + 0.5) * scale_x - 0.5;
        let x0 = (center.floor() as i32 - support_x).max(0);
        let x1 = (center.ceil() as i32 + support_x).min((sw - 1) as i32);
        let mut weights = Vec::with_capacity((x1 - x0 + 1) as usize);
        let mut w_sum = 0.0_f32;
        for sx in x0..=x1 {
            let w = lanczos3_weight((sx as f32 - center) * filter_scale_x);
            weights.push((sx as usize, w));
            w_sum += w;
        }
        let inv_w = if w_sum.abs() > 1e-6 { 1.0 / w_sum } else { 1.0 };
        for y in 0..sh {
            let mut acc = [0.0_f32; 4];
            let srow = y * sw;
            for &(sx, w) in &weights {
                let p = src.pixels[srow + sx];
                let nw = w * inv_w;
                acc[0] += p[0] * nw;
                acc[1] += p[1] * nw;
                acc[2] += p[2] * nw;
                acc[3] += p[3] * nw;
            }
            mid[y * dw + dx] = [acc[0].max(0.0), acc[1].max(0.0), acc[2].max(0.0), acc[3].clamp(0.0, 1.0)];
        }
    }

    // Vertical pass: dw x sh -> dw x dh
    let mut dst = LinearImageF32::new_zeroed(dst_w, dst_h)?;
    let scale_y = (sh as f32) / (dh as f32);
    let support_y = (3.0 * scale_y.max(1.0)).ceil() as i32;
    let filter_scale_y = 1.0 / scale_y.max(1.0);

    for dy in 0..dh {
        let center = (dy as f32 + 0.5) * scale_y - 0.5;
        let y0 = (center.floor() as i32 - support_y).max(0);
        let y1 = (center.ceil() as i32 + support_y).min((sh - 1) as i32);
        let mut weights = Vec::with_capacity((y1 - y0 + 1) as usize);
        let mut w_sum = 0.0_f32;
        for sy in y0..=y1 {
            let w = lanczos3_weight((sy as f32 - center) * filter_scale_y);
            weights.push((sy as usize, w));
            w_sum += w;
        }
        let inv_w = if w_sum.abs() > 1e-6 { 1.0 / w_sum } else { 1.0 };
        let drow = dy * dw;
        for x in 0..dw {
            let mut acc = [0.0_f32; 4];
            for &(sy, w) in &weights {
                let p = mid[sy * dw + x];
                let nw = w * inv_w;
                acc[0] += p[0] * nw;
                acc[1] += p[1] * nw;
                acc[2] += p[2] * nw;
                acc[3] += p[3] * nw;
            }
            dst.pixels[drow + x] = [acc[0].max(0.0), acc[1].max(0.0), acc[2].max(0.0), acc[3].clamp(0.0, 1.0)];
        }
    }
    Ok(dst)
}

#[inline]
fn catmull_rom_w(t: f32) -> [f32; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [
        -0.5 * t3 + t2 - 0.5 * t,
        1.5 * t3 - 2.5 * t2 + 1.0,
        -1.5 * t3 + 2.0 * t2 + 0.5 * t,
        0.5 * t3 - 0.5 * t2,
    ]
}

fn sample_bicubic_f32(img: &LinearImageF32, x: f32, y: f32) -> [f32; 4] {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let wx = catmull_rom_w(x - ix as f32);
    let wy = catmull_rom_w(y - iy as f32);
    let mut acc = [0.0_f32; 4];
    for (jy, &w_y) in wy.iter().enumerate() {
        let sy = iy + jy as i32 - 1;
        for (jx, &w_x) in wx.iter().enumerate() {
            let sx = ix + jx as i32 - 1;
            let p = img.get_clamped(sx, sy);
            let w = w_x * w_y;
            acc[0] += p[0] * w;
            acc[1] += p[1] * w;
            acc[2] += p[2] * w;
            acc[3] += p[3] * w;
        }
    }
    [acc[0].max(0.0), acc[1].max(0.0), acc[2].max(0.0), acc[3].clamp(0.0, 1.0)]
}

/// Arbitrary-angle straighten / rotation with Catmull-Rom bicubic sampling and optional
/// largest-inscribed-rectangle `auto_crop` (eliminating empty corners cleanly).
pub fn rotate_arbitrary_f32(
    src: &LinearImageF32,
    angle_deg: f32,
    auto_crop: bool,
) -> ZStudioResult<LinearImageF32> {
    if angle_deg.abs() < 1e-4 {
        return Ok(src.clone());
    }
    let rad = angle_deg.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let w = src.width as f32;
    let h = src.height as f32;
    let cx = 0.5 * (w - 1.0);
    let cy = 0.5 * (h - 1.0);

    // Zoom scale to keep the inscribed rotated rectangle completely filled when `auto_crop` is true
    let zoom = if auto_crop {
        let sa = sin_a.abs();
        let ca = cos_a.abs();
        let scale_w = ca + sa * (h / w.max(1.0));
        let scale_h = ca + sa * (w / h.max(1.0));
        scale_w.max(scale_h).clamp(1.0, 3.0)
    } else {
        1.0
    };
    let inv_zoom = 1.0 / zoom;

    let mut dst = LinearImageF32::new_zeroed(src.width, src.height)?;
    for y in 0..src.height {
        let dy = (y as f32 - cy) * inv_zoom;
        let row = (y as usize) * (src.width as usize);
        for x in 0..src.width {
            let dx = (x as f32 - cx) * inv_zoom;
            let sx = cx + dx * cos_a + dy * sin_a;
            let sy = cy - dx * sin_a + dy * cos_a;
            if sx >= 0.0 && sx <= w - 1.0 && sy >= 0.0 && sy <= h - 1.0 {
                dst.pixels[row + x as usize] = sample_bicubic_f32(src, sx, sy);
            } else {
                dst.pixels[row + x as usize] = [0.0, 0.0, 0.0, 0.0];
            }
        }
    }
    Ok(dst)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LensCorrectionSpec {
    /// Brown–Conrady radial barrel/pincushion distortion `k1` (`-0.5..=0.5`).
    #[serde(default)]
    pub distortion_k1: f32,
    /// Secondary radial distortion `k2` (`-0.25..=0.25`).
    #[serde(default)]
    pub distortion_k2: f32,
    /// Lateral Chromatic Aberration red-channel radial scale delta (`-0.02..=0.02`).
    #[serde(default)]
    pub ca_red: f32,
    /// Lateral Chromatic Aberration blue-channel radial scale delta (`-0.02..=0.02`).
    #[serde(default)]
    pub ca_blue: f32,
    /// Vertical perspective keystone tilt correction (`-0.4..=0.4`).
    #[serde(default)]
    pub vertical_tilt: f32,
    /// Horizontal perspective keystone tilt correction (`-0.4..=0.4`).
    #[serde(default)]
    pub horizontal_tilt: f32,
    #[serde(default = "default_true_lens")]
    pub auto_crop: bool,
}

fn default_true_lens() -> bool {
    true
}

/// Applies radial lens distortion correction, lateral chromatic aberration defringing, and
/// vertical/horizontal perspective keystone correction in linear 32-bit float space.
pub fn apply_lens_correction_f32(
    src: &LinearImageF32,
    spec: &LensCorrectionSpec,
) -> ZStudioResult<LinearImageF32> {
    let k1 = spec.distortion_k1.clamp(-0.5, 0.5);
    let k2 = spec.distortion_k2.clamp(-0.25, 0.25);
    let ca_r = spec.ca_red.clamp(-0.03, 0.03);
    let ca_b = spec.ca_blue.clamp(-0.03, 0.03);
    let vt = spec.vertical_tilt.clamp(-0.45, 0.45);
    let ht = spec.horizontal_tilt.clamp(-0.45, 0.45);

    let w = src.width as f32;
    let h = src.height as f32;
    let cx = 0.5 * (w - 1.0);
    let cy = 0.5 * (h - 1.0);
    let half_w = cx.max(1.0);
    let half_h = cy.max(1.0);

    // Optional edge-safe zoom to hide curved edges after pincushion/keystone correction
    let crop_scale = if spec.auto_crop {
        let edge_factor = 1.0 + k1.min(0.0).abs() * 0.85 + k2.min(0.0).abs() * 0.6 + vt.abs() * 0.6 + ht.abs() * 0.6;
        1.0 / edge_factor.clamp(1.0, 2.2)
    } else {
        1.0
    };

    let map_uv = |nx: f32, ny: f32, extra_scale: f32| -> (f32, f32) {
        let px = nx * crop_scale;
        let py = ny * crop_scale;
        // Perspective keystone homography
        let denom = (1.0 + vt * py + ht * px).max(0.25);
        let kx = px / denom;
        let ky = py / denom;
        // Brown–Conrady radial distortion
        let r2 = kx * kx + ky * ky;
        let radial = (1.0 + k1 * r2 + k2 * r2 * r2) * extra_scale;
        (cx + kx * radial * half_w, cy + ky * radial * half_h)
    };

    let mut dst = LinearImageF32::new_zeroed(src.width, src.height)?;
    for y in 0..src.height {
        let ny = (y as f32 - cy) / half_h;
        let row = (y as usize) * (src.width as usize);
        for x in 0..src.width {
            let nx = (x as f32 - cx) / half_w;
            let (gx, gy) = map_uv(nx, ny, 1.0);
            let center = sample_bicubic_f32(src, gx, gy);

            let r_val = if ca_r.abs() > 1e-5 {
                let (rx, ry) = map_uv(nx, ny, 1.0 + ca_r);
                sample_bicubic_f32(src, rx, ry)[0]
            } else {
                center[0]
            };
            let b_val = if ca_b.abs() > 1e-5 {
                let (bx, by) = map_uv(nx, ny, 1.0 + ca_b);
                sample_bicubic_f32(src, bx, by)[2]
            } else {
                center[2]
            };
            dst.pixels[row + x as usize] = [r_val, center[1], b_val, center[3]];
        }
    }
    Ok(dst)
}

// ============================================================================
// 6. Smart Sharpen, Highlight-Priority Vignette & Resolution-Independent Grain
// ============================================================================

/// Pixel-scale halo-damped Smart Sharpen with edge-masking (`masking` protects smooth skies/skin).
pub fn apply_smart_sharpen_f32(
    img: &mut LinearImageF32,
    amount: f32,
    radius: f32,
    detail: f32,
    masking: f32,
) {
    let amt = amount.clamp(0.0, 3.5);
    if amt <= 1e-4 {
        return;
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    if n == 0 {
        return;
    }
    let r = (radius.round() as usize).clamp(1, 12);
    let mask_thresh = masking.clamp(0.0, 1.0) * 0.14;
    let halo_cap = 0.08 + (1.0 - detail.clamp(0.0, 1.0)) * 0.25;

    let mut luma = vec![0.0_f32; n];
    for (k, p) in img.pixels.iter().enumerate() {
        luma[k] = linear_to_srgb(linear_luma([p[0], p[1], p[2]]));
    }
    let blurred = box_mean_f32(&luma, w, h, r);

    for (k, p) in img.pixels.iter_mut().enumerate() {
        let diff = luma[k] - blurred[k];
        let abs_d = diff.abs();
        if abs_d <= mask_thresh {
            continue;
        }
        let edge_w = smoothstep_f32(mask_thresh, mask_thresh + 0.04, abs_d);
        // Soft hyperbolic tangent halo damping prevents harsh white/black ringing halos
        let damped = halo_cap * ((diff * amt) / halo_cap).tanh() * edge_w;
        let new_luma = (luma[k] + damped).clamp(0.0, 1.0);
        let orig_lin = srgb_to_linear(luma[k]).max(1e-5);
        let new_lin = srgb_to_linear(new_luma);
        let ratio = (new_lin / orig_lin).clamp(0.2, 4.0);
        p[0] *= ratio;
        p[1] *= ratio;
        p[2] *= ratio;
    }
}

/// LightCraft-style Post-Crop Vignette with `midpoint`, `roundness`, `feather`, and `highlight_priority`.
pub fn apply_highlight_vignette_f32(
    img: &mut LinearImageF32,
    strength: f32,
    midpoint: f32,
    roundness: f32,
    feather: f32,
    highlight_priority: bool,
) {
    let s = strength.clamp(-1.0, 1.0);
    if s.abs() <= 1e-4 {
        return;
    }
    let w = img.width as f32;
    let h = img.height as f32;
    let cx = 0.5 * (w - 1.0);
    let cy = 0.5 * (h - 1.0);
    let rx = cx.max(1.0);
    let ry = cy.max(1.0);
    let mid = midpoint.clamp(0.1, 0.95);
    let fea = feather.clamp(0.08, 1.0) * 0.65;
    let exp_p = 2.0 + roundness.clamp(-1.0, 1.0) * 1.2;

    for y in 0..img.height {
        let ny = ((y as f32 - cy) / ry).abs();
        let row = (y as usize) * (img.width as usize);
        for x in 0..img.width {
            let nx = ((x as f32 - cx) / rx).abs();
            let dist = (nx.powf(exp_p) + ny.powf(exp_p)).powf(1.0 / exp_p);
            let mask = smoothstep_f32((mid - fea * 0.5).max(0.0), mid + fea, dist);
            let p = &mut img.pixels[row + x as usize];
            if s > 0.0 {
                let mut darken = mask * s;
                if highlight_priority {
                    let y_lin = linear_luma([p[0], p[1], p[2]]);
                    let hi_prot = smoothstep_f32(0.55, 1.0, y_lin);
                    darken *= 1.0 - 0.55 * hi_prot;
                }
                let gain = 2.0_f32.powf(-darken * 2.2);
                p[0] *= gain;
                p[1] *= gain;
                p[2] *= gain;
            } else {
                let lift = mask * (-s) * 0.55;
                p[0] += lift;
                p[1] += lift;
                p[2] += lift;
            }
        }
    }
}

/// Resolution-independent multi-scale organic Film Grain (Aurélien Pierre crystal-clumping model).
pub fn apply_crystal_grain_f32(
    img: &mut LinearImageF32,
    amount: f32,
    size: f32,
    roughness: f32,
    seed: u64,
) {
    let amt = amount.clamp(0.0, 0.5);
    if amt <= 1e-4 {
        return;
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    if n == 0 {
        return;
    }
    let mut rng = StudioRng::new(seed ^ 0xC275_A1E9);
    let mut fine = vec![0.0_f32; n];
    for v in &mut fine {
        // Triangular zero-mean noise in [-1, 1]
        *v = rng.next_f32() - rng.next_f32();
    }
    let clump_r = (size.clamp(0.5, 4.0).round() as usize).clamp(1, 4);
    let clumped = box_mean_f32(&fine, w, h, clump_r);
    let rough_mix = roughness.clamp(0.0, 1.0);

    for (k, p) in img.pixels.iter_mut().enumerate() {
        let y_perc = linear_to_srgb(linear_luma([p[0], p[1], p[2]]));
        // Film silver-halide grain peaks cleanly in midtones and fades in pure black & specular white
        let mid_env = (4.0 * y_perc * (1.0 - y_perc)).clamp(0.05, 1.0);
        let sample = fine[k] * (0.45 + 0.55 * rough_mix) + clumped[k] * (1.35 - 0.5 * rough_mix);
        let delta = sample * amt * mid_env;
        let factor = (1.0 + delta * 1.8).clamp(0.25, 2.2);
        p[0] = (p[0] * factor).max(0.0);
        p[1] = (p[1] * factor).max(0.0);
        p[2] = (p[2] * factor).max(0.0);
    }
}
