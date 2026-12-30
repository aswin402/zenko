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

/// Reusable-scratch O(W*H) separable box mean (zero heap allocations inside loops).
pub(crate) fn box_mean_into(
    src: &[f32],
    tmp: &mut [f32],
    dst: &mut [f32],
    w: usize,
    h: usize,
    radius: usize,
) {
    let n = w * h;
    if n == 0 || src.len() < n || tmp.len() < n || dst.len() < n {
        return;
    }
    if radius == 0 {
        dst[..n].copy_from_slice(&src[..n]);
        return;
    }
    let r = radius.min(MAX_GUIDED_RADIUS);
    let inv_denom = 1.0_f64 / ((2 * r + 1) as f64);

    // Horizontal sliding sum in f64 (parallel per row)
    super::par_for_rows(&mut tmp[..n], w, 128, |y, dst_row| {
        let srow = &src[y * w..(y + 1) * w];
        let mut acc = f64::from(srow[0]) * (r as f64);
        for dx in 0..=r {
            acc += f64::from(srow[dx.min(w - 1)]);
        }
        for x in 0..w {
            dst_row[x] = (acc * inv_denom) as f32;
            let add_x = (x + r + 1).min(w - 1);
            let sub_x = x.saturating_sub(r);
            acc += f64::from(srow[add_x]) - f64::from(srow[sub_x]);
        }
    });

    // Vertical sliding sum: parallel row-band sweep (100% cache-line sequential!)
    let tmp_ref: &[f32] = &tmp[..n];
    super::par_for_row_bands(&mut dst[..n], w, 128, |y_start, band| {
        let band_rows = band.len() / w;
        if band_rows == 0 {
            return;
        }
        let mut col_sum = vec![0.0_f64; w];
        for dy in -(r as isize)..=(r as isize) {
            let cy = (y_start as isize + dy).clamp(0, (h - 1) as isize) as usize;
            let row = &tmp_ref[cy * w..(cy + 1) * w];
            for x in 0..w {
                col_sum[x] += f64::from(row[x]);
            }
        }
        let first_dst = &mut band[0..w];
        for x in 0..w {
            first_dst[x] = (col_sum[x] * inv_denom) as f32;
        }
        for dy in 1..band_rows {
            let y = y_start + dy;
            let add_y = (y + r).min(h - 1);
            let sub_y = y.saturating_sub(r + 1);
            let add_row = &tmp_ref[add_y * w..(add_y + 1) * w];
            let sub_row = &tmp_ref[sub_y * w..(sub_y + 1) * w];
            let dst_row = &mut band[dy * w..(dy + 1) * w];
            for x in 0..w {
                col_sum[x] += f64::from(add_row[x]) - f64::from(sub_row[x]);
                dst_row[x] = (col_sum[x] * inv_denom) as f32;
            }
        }
    });
}

pub(crate) fn box_mean_f32(src: &[f32], w: usize, h: usize, radius: usize) -> Vec<f32> {
    if w == 0 || h == 0 || radius == 0 {
        return src.to_vec();
    }
    let mut tmp = vec![0.0_f32; w * h];
    let mut dst = vec![0.0_f32; w * h];
    box_mean_into(src, &mut tmp, &mut dst, w, h, radius);
    dst
}

/// Exact O(W*H) He et al. Guided Image Filter smoothing `p` while respecting edges in `guide`.
/// Reuses a single scratch buffer across all 4-6 separable box passes + zero-clone self-guided fast path.
fn guided_filter_core(
    guide: &[f32],
    p: &[f32],
    precomputed_ii: Option<&[f32]>,
    tmp: &mut [f32],
    w: usize,
    h: usize,
    radius: usize,
    eps: f32,
) -> Vec<f32> {
    let n = w * h;
    if n == 0 || guide.len() != n || p.len() != n || radius == 0 {
        return p.to_vec();
    }
    let same_guide = std::ptr::eq(guide.as_ptr(), p.as_ptr());
    let mut mean_i = vec![0.0_f32; n];
    box_mean_into(guide, tmp, &mut mean_i, w, h, radius);

    let mean_p_owned = (!same_guide).then(|| {
        let mut mp = vec![0.0_f32; n];
        box_mean_into(p, tmp, &mut mp, w, h, radius);
        mp
    });
    let mean_p: &[f32] = mean_p_owned.as_deref().unwrap_or(&mean_i);

    let mut mean_ii = vec![0.0_f32; n];
    if let Some(ii_ref) = precomputed_ii {
        box_mean_into(ii_ref, tmp, &mut mean_ii, w, h, radius);
    } else {
        let mut ii = vec![0.0_f32; n];
        super::par_for_rows(&mut ii, w, 128, |y, dst_row| {
            let srow = &guide[y * w..(y + 1) * w];
            for (x, slot) in dst_row.iter_mut().enumerate() {
                let g = srow[x];
                *slot = g * g;
            }
        });
        box_mean_into(&ii, tmp, &mut mean_ii, w, h, radius);
    }

    let mean_ip_owned = if same_guide {
        None
    } else {
        let mut ip = vec![0.0_f32; n];
        super::par_for_rows(&mut ip, w, 128, |y, dst_row| {
            let grow = &guide[y * w..(y + 1) * w];
            let prow = &p[y * w..(y + 1) * w];
            for (x, slot) in dst_row.iter_mut().enumerate() {
                *slot = grow[x] * prow[x];
            }
        });
        let mut mip = vec![0.0_f32; n];
        box_mean_into(&ip, tmp, &mut mip, w, h, radius);
        Some(mip)
    };
    let mean_ip: &[f32] = mean_ip_owned.as_deref().unwrap_or(&mean_ii);

    // Compute `a` directly into `a` buffer, then `b` directly into `mean_ii` (reusing allocation!)
    let mut a = vec![0.0_f32; n];
    let e = eps.max(1e-6);
    let mean_i_ref: &[f32] = &mean_i;
    let mean_ii_ref: &[f32] = &mean_ii;
    super::par_for_rows(&mut a, w, 128, |y, a_row| {
        let base = y * w;
        for (x, slot) in a_row.iter_mut().enumerate() {
            let k = base + x;
            let mi = mean_i_ref[k];
            let var_i = (mean_ii_ref[k] - mi * mi).max(0.0);
            let cov_ip = mean_ip[k] - mi * mean_p[k];
            *slot = cov_ip / (var_i + e);
        }
    });
    let mut b = vec![0.0_f32; n];
    let a_ref: &[f32] = &a;
    super::par_for_rows(&mut b, w, 128, |y, b_row| {
        let base = y * w;
        for (x, slot) in b_row.iter_mut().enumerate() {
            let k = base + x;
            *slot = mean_p[k] - a_ref[k] * mean_i_ref[k];
        }
    });
    drop(mean_ip_owned);
    drop(mean_p_owned);

    // Reuse `mean_i` for `mean_a` and `mean_ii` for `mean_b` -> zero extra buffer allocs!
    box_mean_into(&a, tmp, &mut mean_i, w, h, radius);
    box_mean_into(&b, tmp, &mut mean_ii, w, h, radius);
    // Reuse `a` as output buffer (`mean_a * guide + mean_b`)!
    let mean_a_ref: &[f32] = &mean_i;
    let mean_b_ref: &[f32] = &mean_ii;
    super::par_for_rows(&mut a, w, 128, |y, dst_row| {
        let base = y * w;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let k = base + x;
            *slot = mean_a_ref[k] * guide[k] + mean_b_ref[k];
        }
    });
    a
}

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
    let mut tmp = vec![0.0_f32; n];
    guided_filter_core(guide, p, None, &mut tmp, w, h, radius, eps)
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

    // Precompute 513-entry LUT for `exp(delta_log)` on `[-1.8, 1.8]` (zero per-pixel `expf`!)
    const EXP_LUT: usize = 512;
    static EXP_CLARITY_LUT: std::sync::OnceLock<[f32; EXP_LUT + 1]> = std::sync::OnceLock::new();
    let exp_lut = EXP_CLARITY_LUT.get_or_init(|| {
        let mut t = [1.0_f32; EXP_LUT + 1];
        for (i, slot) in t.iter_mut().enumerate() {
            let v = -1.8 + 3.6 * (i as f32) / (EXP_LUT as f32);
            *slot = v.exp();
        }
        t
    });

    let mut log_luma = vec![0.0_f32; n];
    let src_px = &img.pixels;
    super::par_for_rows(&mut log_luma, w, 128, |y, dst_log| {
        let base = y * w;
        for (x, slot) in dst_log.iter_mut().enumerate() {
            let p = src_px[base + x];
            let y_lin = linear_luma([p[0], p[1], p[2]]);
            *slot = (y_lin + 1e-4).ln();
        }
    });

    let r_clarity = (base_radius as usize).clamp(4, MAX_GUIDED_RADIUS);
    let r_texture = (r_clarity / 4).clamp(1, 10);

    // Share `tmp` scratch and `log_luma^2` across both Clarity and Texture self-guided filters!
    let mut tmp = vec![0.0_f32; n];
    let mut ll_sq = vec![0.0_f32; n];
    let ll_src: &[f32] = &log_luma;
    super::par_for_rows(&mut ll_sq, w, 128, |y, dst_row| {
        let srow = &ll_src[y * w..(y + 1) * w];
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let g = srow[x];
            *slot = g * g;
        }
    });

    let base_clarity = if cl.abs() > 1e-4 {
        Some(guided_filter_core(
            &log_luma,
            &log_luma,
            Some(&ll_sq),
            &mut tmp,
            w,
            h,
            r_clarity,
            0.08,
        ))
    } else {
        None
    };
    let base_texture = if tx.abs() > 1e-4 {
        Some(guided_filter_core(
            &log_luma,
            &log_luma,
            Some(&ll_sq),
            &mut tmp,
            w,
            h,
            r_texture,
            0.025,
        ))
    } else {
        None
    };

    let ll_ref: &[f32] = &log_luma;
    let bc_ref = base_clarity.as_deref();
    let bt_ref = base_texture.as_deref();
    let exp_scale = (EXP_LUT as f32) / 3.6;
    super::par_for_rows(&mut img.pixels, w, 128, |y, dst_row| {
        let base = y * w;
        for (x, p) in dst_row.iter_mut().enumerate() {
            let k = base + x;
            let mut delta_log = 0.0_f32;
            if let Some(bc) = bc_ref {
                let y_lin = linear_luma([p[0], p[1], p[2]]);
                let t = linear_to_srgb(y_lin);
                let mid_w = (4.0 * t * (1.0 - t)).clamp(0.08, 1.0);
                delta_log += (ll_ref[k] - bc[k]).clamp(-1.2, 1.2) * cl * 0.95 * mid_w;
            }
            if let Some(bt) = bt_ref {
                delta_log += (ll_ref[k] - bt[k]).clamp(-0.9, 0.9) * tx * 0.85;
            }
            let pos = (delta_log.clamp(-1.8, 1.8) + 1.8) * exp_scale;
            let idx = (pos as usize).min(EXP_LUT - 1);
            let frac = pos - (idx as f32);
            let mult = exp_lut[idx] + (exp_lut[idx + 1] - exp_lut[idx]) * frac;
            p[0] = (p[0] * mult).max(0.0);
            p[1] = (p[1] * mult).max(0.0);
            p[2] = (p[2] * mult).max(0.0);
        }
    });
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

    // Work in perceptual sRGB [0, 1] for stable atmospheric airlight estimation (parallel!)
    let mut srgb = vec![[0.0_f32; 3]; n];
    let mut min_c = vec![0.0_f32; n];
    let mut luma = vec![0.0_f32; n];
    let src_px = &img.pixels;
    super::par_for_rows(&mut srgb, w, 128, |y, dst_row| {
        let base = y * w;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let p = src_px[base + x];
            *slot = [linear_to_srgb(p[0]), linear_to_srgb(p[1]), linear_to_srgb(p[2])];
        }
    });
    let srgb_ref0: &[[f32; 3]] = &srgb;
    super::par_for_rows(&mut min_c, w, 128, |y, dst_row| {
        let srow = &srgb_ref0[y * w..(y + 1) * w];
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let c = srow[x];
            *slot = c[0].min(c[1]).min(c[2]);
        }
    });
    super::par_for_rows(&mut luma, w, 128, |y, dst_row| {
        let srow = &srgb_ref0[y * w..(y + 1) * w];
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let c = srow[x];
            *slot = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        }
    });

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

    // 1. Separable 2D morphological erosion for Dark Channel Prior (parallel row-major)
    let patch_r = ((radius as usize) / 2).clamp(2, 12);
    let mut tmp_min = vec![1.0_f32; n];
    let mut dark = vec![1.0_f32; n];
    let min_c_ref: &[f32] = &min_c;
    super::par_for_rows(&mut tmp_min, w, 128, |y, dst_row| {
        let srow = &min_c_ref[y * w..(y + 1) * w];
        for x in 0..w {
            let x0 = x.saturating_sub(patch_r);
            let x1 = (x + patch_r).min(w - 1);
            let mut m = 1.0_f32;
            for &val in &srow[x0..=x1] {
                if val < m {
                    m = val;
                }
            }
            dst_row[x] = m;
        }
    });
    let tmp_min_ref: &[f32] = &tmp_min;
    super::par_for_rows(&mut dark, w, 128, |y, dst_row| {
        let y0 = y.saturating_sub(patch_r);
        let y1 = (y + patch_r).min(h - 1);
        dst_row.copy_from_slice(&tmp_min_ref[y0 * w..(y0 + 1) * w]);
        for sy in (y0 + 1)..=y1 {
            let srow = &tmp_min_ref[sy * w..(sy + 1) * w];
            for x in 0..w {
                if srow[x] < dst_row[x] {
                    dst_row[x] = srow[x];
                }
            }
        }
    });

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

    // 3. Initial transmission map + guided-filter edge refinement (parallel!)
    let omega = 0.85 * s;
    let inv_air = [1.0 / airlight[0], 1.0 / airlight[1], 1.0 / airlight[2]];
    let mut t_raw = vec![1.0_f32; n];
    let srgb_ref1: &[[f32; 3]] = &srgb;
    super::par_for_rows(&mut t_raw, w, 128, |y, dst_row| {
        let srow = &srgb_ref1[y * w..(y + 1) * w];
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let c = srow[x];
            let norm_d = (c[0] * inv_air[0])
                .min(c[1] * inv_air[1])
                .min(c[2] * inv_air[2]);
            *slot = (1.0 - omega * norm_d).clamp(0.15, 1.0);
        }
    });
    let guide_r = (radius as usize).clamp(6, MAX_GUIDED_RADIUS);
    let t_refined = guided_filter_f32(&luma, &t_raw, w, h, guide_r, 0.004);

    // 4. Recover clear scene radiance with soft black-floor guard (parallelized)
    let t_min = (0.28 - 0.14 * s).clamp(0.14, 0.35);
    let srgb_ref: &[[f32; 3]] = &srgb;
    let tref: &[f32] = &t_refined;
    super::par_for_rows(&mut img.pixels, w, 128, |y, dst_row| {
        let base = y * w;
        for (x, p) in dst_row.iter_mut().enumerate() {
            let k = base + x;
            let inv_tk = 1.0 / tref[k].clamp(t_min, 1.0);
            let sc = srgb_ref[k];
            let jr = ((sc[0] - airlight[0]) * inv_tk + airlight[0]).clamp(0.0, 1.0);
            let jg = ((sc[1] - airlight[1]) * inv_tk + airlight[1]).clamp(0.0, 1.0);
            let jb = ((sc[2] - airlight[2]) * inv_tk + airlight[2]).clamp(0.0, 1.0);
            p[0] = srgb_to_linear(jr);
            p[1] = srgb_to_linear(jg);
            p[2] = srgb_to_linear(jb);
        }
    });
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

    let mut cur = vec![[0.0_f32; 3]; n];
    let src_px = &img.pixels;
    super::par_for_rows(&mut cur, w, 128, |y, dst_row| {
        let base = y * w;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let p = src_px[base + x];
            *slot = linear_rgb_to_oklab([p[0], p[1], p[2]]);
        }
    });
    let mut next = vec![[0.0_f32; 3]; n];

    let sigma_l = (0.015 + ls * 0.12) * (1.15 - detail_preserve.clamp(0.0, 1.0) * 0.75);
    let sigma_c = 0.018 + cs * 0.16;
    let inv_2sl2 = 1.0 / (2.0 * sigma_l * sigma_l).max(1e-7);
    let inv_2sc2 = 1.0 / (2.0 * sigma_c * sigma_c).max(1e-7);
    let do_l = ls > 1e-4;
    let do_c = cs > 1e-4;

    // 3x3 B3-spline kernel weights [1/16, 1/8, 1/16; 1/8, 1/4, 1/8; 1/16, 1/8, 1/16]
    const KERNEL: [f32; 3] = [0.25, 0.5, 0.25];
    let wi = (w - 1) as i32;
    let hi = (h - 1) as i32;
    for &step in &[1i32, 2i32, 4i32] {
        let cur_ref: &[[f32; 3]] = &cur;
        super::par_for_rows(&mut next, w, 128, |y, dst_row| {
            let sy_rows = [
                (y as i32 - step).clamp(0, hi) as usize * w,
                y * w,
                (y as i32 + step).clamp(0, hi) as usize * w,
            ];
            for (x, slot) in dst_row.iter_mut().enumerate() {
                let c = cur_ref[sy_rows[1] + x];
                let sx_cols = [
                    (x as i32 - step).clamp(0, wi) as usize,
                    x,
                    (x as i32 + step).clamp(0, wi) as usize,
                ];
                let mut sum_l = 0.0_f32;
                let mut wt_l = 0.0_f32;
                let mut sum_a = 0.0_f32;
                let mut sum_b = 0.0_f32;
                let mut wt_c = 0.0_f32;

                for (ky_i, &kw_y) in KERNEL.iter().enumerate() {
                    let srow = sy_rows[ky_i];
                    for (kx_i, &kw_x) in KERNEL.iter().enumerate() {
                        let s = cur_ref[srow + sx_cols[kx_i]];
                        let spatial = kw_x * kw_y;
                        let dl = s[0] - c[0];
                        let dl2 = dl * dl;
                        if do_l {
                            let wl = spatial * super::exp_neg_fast(dl2 * inv_2sl2);
                            sum_l += s[0] * wl;
                            wt_l += wl;
                        }
                        if do_c {
                            let da = s[1] - c[1];
                            let db = s[2] - c[2];
                            let dc2 = da * da + db * db + dl2 * 0.35;
                            let wc = spatial * super::exp_neg_fast(dc2 * inv_2sc2);
                            sum_a += s[1] * wc;
                            sum_b += s[2] * wc;
                            wt_c += wc;
                        }
                    }
                }

                let out_l = if do_l && wt_l > 1e-6 {
                    c[0] + (sum_l / wt_l - c[0]) * ls
                } else {
                    c[0]
                };
                let (out_a, out_b) = if do_c && wt_c > 1e-6 {
                    (
                        c[1] + (sum_a / wt_c - c[1]) * cs,
                        c[2] + (sum_b / wt_c - c[2]) * cs,
                    )
                } else {
                    (c[1], c[2])
                };
                *slot = [out_l, out_a, out_b];
            }
        });
        std::mem::swap(&mut cur, &mut next);
    }

    let cur_ref: &[[f32; 3]] = &cur;
    super::par_for_rows(&mut img.pixels, w, 128, |y, dst_row| {
        let base = y * w;
        for (x, dst) in dst_row.iter_mut().enumerate() {
            let rgb = oklab_to_linear_rgb(cur_ref[base + x]);
            dst[0] = rgb[0];
            dst[1] = rgb[1];
            dst[2] = rgb[2];
        }
    });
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

    // Cascadic Multigrid + 3-Sweep Pipelined SOR Poisson Membrane Solve:
    // For PatchMatchFill (`v = ∇guide`): f = guide + h with Δh = 0 in Ω, h = f* - guide on ∂Ω.
    // For PoissonSpotHeal (`v = 0`): Δf = 0 in Ω, f = f* on ∂Ω.
    let _ = (iterations as usize).clamp(8, MAX_INPAINT_ITERS);
    let mut plane = vec![0.0_f32; w * h];
    for ch in 0..3 {
        if matches!(mode, InpaintMode::PatchMatchFill) {
            for i in 0..w * h {
                plane[i] = if hole[i] {
                    0.0
                } else {
                    img.pixels[i][ch] - guide[i][ch]
                };
            }
            crate::photo_algo::solve_poisson_membrane(w, h, &hole, &mut plane);
            for &(x, y) in &hole_pixels {
                let idx = y * w + x;
                img.pixels[idx][ch] = (guide[idx][ch] + plane[idx]).max(0.0);
            }
        } else {
            for i in 0..w * h {
                plane[i] = img.pixels[i][ch];
            }
            crate::photo_algo::solve_poisson_membrane(w, h, &hole, &mut plane);
            for &(x, y) in &hole_pixels {
                let idx = y * w + x;
                img.pixels[idx][ch] = plane[idx].max(0.0);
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

    // Precompute flat contiguous horizontal Lanczos3 weight table (1 allocation, row-major parallel pass!)
    let scale_x = (sw as f32) / (dw as f32);
    let support_x = (3.0 * scale_x.max(1.0)).ceil() as i32;
    let filter_scale_x = 1.0 / scale_x.max(1.0);
    let max_taps_x = (support_x * 2 + 2) as usize;
    let mut x_weights: Vec<(usize, f32)> = Vec::with_capacity(dw * max_taps_x);
    let mut x_spans: Vec<(usize, usize)> = Vec::with_capacity(dw);
    for dx in 0..dw {
        let center = (dx as f32 + 0.5) * scale_x - 0.5;
        let x0 = (center.floor() as i32 - support_x).max(0);
        let x1 = (center.ceil() as i32 + support_x).min((sw - 1) as i32);
        let start = x_weights.len();
        let mut w_sum = 0.0_f32;
        for sx in x0..=x1 {
            let wt = lanczos3_weight((sx as f32 - center) * filter_scale_x);
            if wt.abs() > 1e-6 {
                x_weights.push((sx as usize, wt));
                w_sum += wt;
            }
        }
        let inv_w = if w_sum.abs() > 1e-6 { 1.0 / w_sum } else { 1.0 };
        for slot in &mut x_weights[start..] {
            slot.1 *= inv_w;
        }
        x_spans.push((start, x_weights.len()));
    }

    let mut mid = vec![[0.0_f32; 4]; dw * sh];
    let xw_ref: &[(usize, f32)] = &x_weights;
    let xs_ref: &[(usize, usize)] = &x_spans;
    super::par_for_rows(&mut mid, dw, 128, |y, dst_row| {
        let srow = &src.pixels[y * sw..(y + 1) * sw];
        for (dx, slot) in dst_row.iter_mut().enumerate() {
            let (s0, s1) = xs_ref[dx];
            let mut acc = [0.0_f32; 4];
            for &(sx, nw) in &xw_ref[s0..s1] {
                let p = srow[sx];
                acc[0] += p[0] * nw;
                acc[1] += p[1] * nw;
                acc[2] += p[2] * nw;
                acc[3] += p[3] * nw;
            }
            *slot = [
                acc[0].max(0.0),
                acc[1].max(0.0),
                acc[2].max(0.0),
                acc[3].clamp(0.0, 1.0),
            ];
        }
    });

    // Precompute flat contiguous vertical Lanczos3 weight table (1 allocation, parallel pass!)
    let mut dst = LinearImageF32::new_zeroed(dst_w, dst_h)?;
    let scale_y = (sh as f32) / (dh as f32);
    let support_y = (3.0 * scale_y.max(1.0)).ceil() as i32;
    let filter_scale_y = 1.0 / scale_y.max(1.0);
    let max_taps_y = (support_y * 2 + 2) as usize;
    let mut y_weights: Vec<(usize, f32)> = Vec::with_capacity(dh * max_taps_y);
    let mut y_spans: Vec<(usize, usize)> = Vec::with_capacity(dh);
    for dy in 0..dh {
        let center = (dy as f32 + 0.5) * scale_y - 0.5;
        let y0 = (center.floor() as i32 - support_y).max(0);
        let y1 = (center.ceil() as i32 + support_y).min((sh - 1) as i32);
        let start = y_weights.len();
        let mut w_sum = 0.0_f32;
        for sy in y0..=y1 {
            let wt = lanczos3_weight((sy as f32 - center) * filter_scale_y);
            if wt.abs() > 1e-6 {
                y_weights.push((sy as usize, wt));
                w_sum += wt;
            }
        }
        let inv_w = if w_sum.abs() > 1e-6 { 1.0 / w_sum } else { 1.0 };
        for slot in &mut y_weights[start..] {
            slot.1 *= inv_w;
        }
        y_spans.push((start, y_weights.len()));
    }

    let mid_ref: &[[f32; 4]] = &mid;
    let yw_ref: &[(usize, f32)] = &y_weights;
    let ys_ref: &[(usize, usize)] = &y_spans;
    super::par_for_rows(&mut dst.pixels, dw, 128, |dy, dst_row| {
        let (s0, s1) = ys_ref[dy];
        for slot in dst_row.iter_mut() {
            *slot = [0.0; 4];
        }
        for &(sy, nw) in &yw_ref[s0..s1] {
            let srow = &mid_ref[sy * dw..(sy + 1) * dw];
            for x in 0..dw {
                let p = srow[x];
                let d = &mut dst_row[x];
                d[0] += p[0] * nw;
                d[1] += p[1] * nw;
                d[2] += p[2] * nw;
                d[3] += p[3] * nw;
            }
        }
        for d in dst_row.iter_mut() {
            d[0] = d[0].max(0.0);
            d[1] = d[1].max(0.0);
            d[2] = d[2].max(0.0);
            d[3] = d[3].clamp(0.0, 1.0);
        }
    });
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
    let inv_exp_p = 1.0 / exp_p;
    let is_elliptic = (exp_p - 2.0).abs() < 1e-4;
    let edge0 = (mid - fea * 0.5).max(0.0);
    let edge1 = mid + fea;
    let width_u = img.width as usize;
    let inv_rx = 1.0 / rx;
    let inv_ry = 1.0 / ry;
    const LN2_22: f32 = std::f32::consts::LN_2 * 2.2;

    super::par_for_rows(&mut img.pixels, width_u, 128, |y, row| {
        let ny = ((y as f32 - cy) * inv_ry).abs();
        let ny_p = if is_elliptic { ny * ny } else { ny.powf(exp_p) };
        for (x, p) in row.iter_mut().enumerate() {
            let nx = ((x as f32 - cx) * inv_rx).abs();
            let dist = if is_elliptic {
                (nx * nx + ny_p).sqrt()
            } else {
                (nx.powf(exp_p) + ny_p).powf(inv_exp_p)
            };
            let mask = smoothstep_f32(edge0, edge1, dist);
            if s > 0.0 {
                let mut darken = mask * s;
                if highlight_priority {
                    let y_lin = linear_luma([p[0], p[1], p[2]]);
                    let hi_prot = smoothstep_f32(0.55, 1.0, y_lin);
                    darken *= 1.0 - 0.55 * hi_prot;
                }
                let gain = super::exp_neg_fast(darken * LN2_22);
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
    });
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
