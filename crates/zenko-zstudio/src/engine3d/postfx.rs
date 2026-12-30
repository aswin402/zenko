//! Cinematic Screen-Space Post-Processing Pipeline for ZStudio 3D (Three.js r180+ Parity):
//! - À-trous Edge-Preserving Wavelet Denoiser (normal + depth + luminance guided)
//! - Horizon-Based GTAO (Ground Truth Ambient Occlusion) + Depth/Normal Bilateral Blur
//! - Exponential Distance & Height Atmospheric Fog (`Fog3DSpec`)
//! - Physical Depth-of-Field Bokeh (`Dof3DSpec` via 12-tap Vogel disk + CoC)
//! - 5-Mip Dual-Kawase / `UnrealBloomPass` Progressive HDR Bloom with Soft Threshold Knee
//! - Radial Lens Chromatic Aberration, Silhouette Ink Outlines, Fast Luma FXAA
//! - Exact Khronos PBR Neutral & Troy Sobotka AgX Tone Mapping, IGN 8-bit Triangular Dithering,
//!   Luminance-Weighted Film Grain, Vignette, 3D LUT Color Grading (`photo_ops`), and 2x2 SSAA.

use super::constants::{
    AGX_INSET_MATRIX, AGX_MAX_EV, AGX_MIN_EV, AGX_OUTSET_MATRIX, ATROUS_KERNEL_3X3,
    ATROUS_STEP_SIZES, DOF_DISK_TAPS, GTAO_DIRECTIONS,
};
use super::math::{Vec3, linear_to_srgb_u8};
use super::{Dof3DSpec, Fog3DSpec, ResolvedCamera, ToneMapping3D};
use crate::photo_ops::{PhotoOp, RgbaImage, apply_photo_pipeline};
use std::f32::consts::TAU;

/// Interleaved Gradient Noise (Jimenez 2014) in `[0, 1)` — blue-noise-like zero-pattern dither.
#[inline]
pub fn interleaved_gradient_noise(x: usize, y: usize) -> f32 {
    let fx = x as f32;
    let fy = y as f32;
    (52.982_918 * ((0.067_110_56 * fx + 0.005_837_15 * fy).fract())).fract()
}

/// 3-pass À-trous edge-preserving wavelet denoiser (step sizes 1, 2, 4) keeping geometry edges crisp
/// with LUT-accelerated range weights, bounded multi-core row parallelism, and zero-copy buffer ping-pong.
pub fn apply_atrous_denoise(
    hdr: &mut [Vec3],
    depth: &[f32],
    nbuf: &[Vec3],
    w: usize,
    h: usize,
) {
    if w < 8 || h < 8 {
        return;
    }
    let wi = w as i32;
    let hi = h as i32;
    let mut scratch = vec![Vec3::ZERO; w * h];

    let run_pass = |src: &[Vec3], dst: &mut [Vec3], step: i32| {
        crate::darkroom::par_for_rows(dst, w, 64, |y, dst_row| {
            let row = y * w;
            let sy_rows = [
                (y as i32 - step).clamp(0, hi - 1) as usize * w,
                row,
                (y as i32 + step).clamp(0, hi - 1) as usize * w,
            ];
            for (x, slot) in dst_row.iter_mut().enumerate() {
                let idx = row + x;
                let d0 = depth[idx];
                let c0 = src[idx];
                if d0 >= 0.9999 {
                    *slot = c0;
                    continue;
                }
                let n0 = nbuf[idx];
                let l0 = c0.luminance();
                let sx_cols = [
                    (x as i32 - step).clamp(0, wi - 1) as usize,
                    x,
                    (x as i32 + step).clamp(0, wi - 1) as usize,
                ];
                let mut sum_c = Vec3::ZERO;
                let mut sum_w = 0.0_f32;

                for ky in 0..3 {
                    let srow = sy_rows[ky];
                    let wy = ATROUS_KERNEL_3X3[ky];
                    for kx in 0..3 {
                        let sidx = srow + sx_cols[kx];
                        let ds = depth[sidx];
                        if ds >= 0.9999 {
                            continue;
                        }
                        let w_spatial = wy * ATROUS_KERNEL_3X3[kx];
                        let w_depth = crate::darkroom::exp_neg_fast((d0 - ds).abs() * 140.0);
                        let nd = n0.dot(nbuf[sidx]).max(0.0);
                        let nd2 = nd * nd;
                        let nd4 = nd2 * nd2;
                        let w_norm = nd4 * nd4;
                        let w_lum = crate::darkroom::exp_neg_fast(
                            (l0 - src[sidx].luminance()).abs() * 1.4,
                        );
                        let weight = w_spatial * w_depth * w_norm * w_lum;
                        sum_c = sum_c.add(src[sidx].scale(weight));
                        sum_w += weight;
                    }
                }
                *slot = if sum_w > 1e-5 {
                    sum_c.scale(1.0 / sum_w)
                } else {
                    c0
                };
            }
        });
    };

    // Ping-pong between `hdr` and `scratch` to eliminate 2/3 of full-frame memory copies!
    let mut in_scratch = false;
    for &step in &ATROUS_STEP_SIZES {
        if !in_scratch {
            run_pass(hdr, &mut scratch, step);
        } else {
            run_pass(&scratch, hdr, step);
        }
        in_scratch = !in_scratch;
    }
    if in_scratch {
        hdr.copy_from_slice(&scratch);
    }
}

/// Linearizes depth buffer value `[0, 1]` to world-space distance along camera view ray.
#[inline]
fn linearize_depth(z_buf: f32, near: f32, far: f32) -> f32 {
    let ndc_z = z_buf * 2.0 - 1.0;
    (2.0 * near * far) / (far + near - ndc_z * (far - near)).max(1e-4)
}

/// Horizon-Based Ground Truth Ambient Occlusion (GTAO, Jimenez 2016) + 3x3 Bilateral Edge Blur.
/// Normal-oriented view-space depth marching parallelized across rows via `par_for_rows`.
#[allow(clippy::too_many_arguments)]
pub fn apply_gtao(
    hdr: &mut [Vec3],
    depth: &[f32],
    nbuf: &[Vec3],
    w: usize,
    h: usize,
    cam: &ResolvedCamera,
    strength: f32,
) {
    if w < 8 || h < 8 || strength <= 1e-3 {
        return;
    }
    let wi = w as i32;
    let hi = h as i32;
    let mut lin_z = vec![0.0_f32; w * h];
    crate::darkroom::par_for_rows(&mut lin_z, w, 128, |y, dst_row| {
        let base = y * w;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let d = depth[base + x];
            *slot = if d >= 0.9999 {
                cam.far
            } else {
                linearize_depth(d, cam.near, cam.far)
            };
        }
    });

    let world_radius = (cam.target_distance * 0.14).clamp(0.08, 2.5);
    let max_dist2 = world_radius * world_radius * 2.25;
    let inv_rad_15 = 1.0 / (world_radius * 1.5);
    let focal_px = (h as f32) / (2.0 * cam.tan_half_fov.max(0.1));
    let inv_w = 1.0 / (w as f32);
    let inv_h = 1.0 / (h as f32);
    let inv_dirs = 1.0 / (GTAO_DIRECTIONS.len() as f32);

    // Precompute 1D view-space projection factors so every tap reconstructs camera-space XYZ
    // in 2 multiplies with ZERO `pixel_ray_dir()` / `normalize()` calls!
    let tan_y = cam.tan_half_fov;
    let tan_x = tan_y * cam.aspect;
    let x_fac: Vec<f32> = (0..w)
        .map(|x| (((x as f32 + 0.5) * inv_w) * 2.0 - 1.0) * tan_x)
        .collect();
    let y_fac: Vec<f32> = (0..h)
        .map(|y| (1.0 - ((y as f32 + 0.5) * inv_h) * 2.0) * tan_y)
        .collect();
    static ROT_LUT64: std::sync::OnceLock<[(f32, f32); 64]> = std::sync::OnceLock::new();
    let rot_lut = ROT_LUT64.get_or_init(|| {
        std::array::from_fn(|i| {
            let a = (i as f32) * (TAU / 64.0);
            a.sin_cos()
        })
    });

    let mut raw_ao = vec![1.0_f32; w * h];
    let lin_z_ref: &[f32] = &lin_z;
    let xf_ref: &[f32] = &x_fac;
    let yf_ref: &[f32] = &y_fac;

    crate::darkroom::par_for_rows(&mut raw_ao, w, 64, |y, dst_row| {
        let row = y * w;
        let fy_tan = yf_ref[y];
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let idx = row + x;
            if depth[idx] >= 0.9999 {
                continue;
            }
            let z0 = lin_z_ref[idx];
            let n0 = nbuf[idx];
            // Transform normal once into orthonormal camera basis `(right, up_cam, forward)`
            let nv_x = n0.dot(cam.right);
            let nv_y = n0.dot(cam.up_cam);
            let nv_z = n0.dot(cam.forward);
            let p0_x = xf_ref[x] * z0;
            let p0_y = fy_tan * z0;

            let rad_px = ((world_radius * focal_px) / z0.max(0.1)).clamp(3.0, 20.0);
            let (sr, cr) = rot_lut[((interleaved_gradient_noise(x, y) * 64.0) as usize) & 63];

            let mut occ_sum = 0.0_f32;
            for &(dx, dy) in &GTAO_DIRECTIONS {
                let rdx = dx * cr - dy * sr;
                let rdy = dx * sr + dy * cr;
                let mut max_sin = 0.0_f32;
                for step in 1..=2 {
                    let frac = (step as f32) * 0.5;
                    let sx = (x as f32 + rdx * rad_px * frac).round() as i32;
                    let sy = (y as f32 + rdy * rad_px * frac).round() as i32;
                    let cx = sx.clamp(0, wi - 1) as usize;
                    let cy = sy.clamp(0, hi - 1) as usize;
                    let sidx = cy * w + cx;
                    if depth[sidx] >= 0.9999 {
                        continue;
                    }
                    let zs = lin_z_ref[sidx];
                    let vx = xf_ref[cx] * zs - p0_x;
                    let vy = yf_ref[cy] * zs - p0_y;
                    let vz = zs - z0;
                    let dist2 = vx * vx + vy * vy + vz * vz;
                    if dist2 > 1e-6 && dist2 < max_dist2 {
                        let dist = dist2.sqrt();
                        let ndotv = (nv_x * vx + nv_y * vy + nv_z * vz) / dist;
                        let f = 1.0 - (dist * inv_rad_15).clamp(0.0, 1.0);
                        let horizon = (ndotv - 0.12).max(0.0) * (f * f);
                        if horizon > max_sin {
                            max_sin = horizon;
                        }
                    }
                }
                occ_sum += max_sin;
            }
            let avg_occ = (occ_sum * inv_dirs).clamp(0.0, 1.0);
            *slot = (1.0 - avg_occ * strength * 1.15).clamp(0.28, 1.0);
        }
    });

    // 3x3 depth + normal guided bilateral blur (parallel per row, LUT exp)
    let raw_ao_ref: &[f32] = &raw_ao;
    crate::darkroom::par_for_rows(hdr, w, 64, |y, dst_row| {
        let row = y * w;
        let sy_rows = [
            (y as i32 - 1).clamp(0, hi - 1) as usize * w,
            row,
            (y as i32 + 1).clamp(0, hi - 1) as usize * w,
        ];
        for (x, pix) in dst_row.iter_mut().enumerate() {
            let idx = row + x;
            let d0 = depth[idx];
            if d0 >= 0.9999 {
                continue;
            }
            let n0 = nbuf[idx];
            let sx_cols = [
                (x as i32 - 1).clamp(0, wi - 1) as usize,
                x,
                (x as i32 + 1).clamp(0, wi - 1) as usize,
            ];
            let mut sum = 0.0_f32;
            let mut wsum = 0.0_f32;
            for ky in 0..3 {
                let srow = sy_rows[ky];
                let wy = ATROUS_KERNEL_3X3[ky];
                for kx in 0..3 {
                    let sidx = srow + sx_cols[kx];
                    if depth[sidx] >= 0.9999 {
                        continue;
                    }
                    let wd = crate::darkroom::exp_neg_fast((d0 - depth[sidx]).abs() * 120.0);
                    let nd = n0.dot(nbuf[sidx]).max(0.0);
                    let nd2 = nd * nd;
                    let wt = wy * ATROUS_KERNEL_3X3[kx] * wd * (nd2 * nd2);
                    sum += raw_ao_ref[sidx] * wt;
                    wsum += wt;
                }
            }
            let ao = if wsum > 1e-5 { sum / wsum } else { raw_ao_ref[idx] };
            *pix = pix.scale(ao);
        }
    });
}

/// Exponential distance + altitude atmospheric fog.
pub fn apply_atmospheric_fog(
    hdr: &mut [Vec3],
    depth: &[f32],
    w: usize,
    h: usize,
    cam: &ResolvedCamera,
    fog: &Fog3DSpec,
    fog_color: Vec3,
) {
    let density = fog.density.clamp(0.0, 2.0);
    if density <= 1e-5 {
        return;
    }
    let start_d = fog.start.max(0.0);
    let height_falloff = fog.height_falloff.max(0.0);
    for y in 0..h {
        let fy = (y as f32 + 0.5) / (h.max(1) as f32);
        let row = y * w;
        for x in 0..w {
            let idx = row + x;
            let z = depth[idx];
            if z >= 0.9999 {
                continue;
            }
            let dist = linearize_depth(z, cam.near, cam.far);
            let eff_d = (dist - start_d).max(0.0);
            let mut factor = 1.0 - (-(eff_d * density).powi(2)).exp();
            if height_falloff > 1e-4 {
                let fx = (x as f32 + 0.5) / (w.max(1) as f32);
                let ray_dir = cam.pixel_ray_dir(fx, fy);
                let world_y = cam.eye.y + ray_dir.y * dist;
                let h_atten = (-((world_y - fog.base_height).max(0.0) * height_falloff)).exp();
                factor *= h_atten;
            }
            let f = factor.clamp(0.0, 0.96);
            hdr[idx] = hdr[idx].lerp(fog_color, f);
        }
    }
}

/// Physical Depth-of-Field Bokeh via 12-tap Vogel disk + Circle-of-Confusion.
pub fn apply_depth_of_field(
    hdr: &mut [Vec3],
    depth: &[f32],
    w: usize,
    h: usize,
    cam: &ResolvedCamera,
    dof: &Dof3DSpec,
) {
    if w < 16 || h < 16 {
        return;
    }
    let focus_d = dof.focus_distance.unwrap_or(cam.target_distance).max(0.1);
    let aperture = dof.aperture.clamp(0.0, 1.5);
    let max_r = dof.max_blur_px.clamp(1.0, 14.0);
    let wi = w as i32;
    let hi = h as i32;

    let mut coc = vec![0.0_f32; w * h];
    for i in 0..(w * h) {
        let z = depth[i];
        let d = if z >= 0.9999 {
            cam.far * 0.65
        } else {
            linearize_depth(z, cam.near, cam.far)
        };
        let blur = (((d - focus_d).abs() / d.max(0.25)) * aperture * 16.0).min(max_r);
        coc[i] = blur;
    }

    let src = hdr.to_vec();
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let idx = row + x;
            let r = coc[idx];
            if r < 0.6 {
                continue;
            }
            let d0 = depth[idx];
            let mut acc = src[idx];
            let mut wsum = 1.0_f32;
            for &(tx, ty) in &DOF_DISK_TAPS {
                let sx = (x as f32 + tx * r).round() as i32;
                let sy = (y as f32 + ty * r).round() as i32;
                let cx = sx.clamp(0, wi - 1) as usize;
                let cy = sy.clamp(0, hi - 1) as usize;
                let sidx = cy * w + cx;
                let sample_r = coc[sidx];
                let weight = if depth[sidx] < d0 - 0.004 && sample_r < r * 0.5 {
                    0.12
                } else {
                    1.0
                };
                acc = acc.add(src[sidx].scale(weight));
                wsum += weight;
            }
            hdr[idx] = acc.scale(1.0 / wsum);
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn apply_silhouette_outline(
    hdr: &mut [Vec3],
    alpha: &mut [f32],
    depth: &[f32],
    nbuf: &[Vec3],
    w: usize,
    h: usize,
    ink: Vec3,
    width_px: f32,
) {
    let r = (width_px.round() as i32).clamp(1, 3);
    let wi = w as i32;
    let hi = h as i32;
    let mut edge_mask = vec![0.0_f32; w * h];

    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let idx = row + x;
            let d0 = depth[idx];
            if d0 >= 0.9999 {
                continue;
            }
            let n0 = nbuf[idx];
            let mut max_edge = 0.0_f32;
            for &(dx, dy) in &[(-r, 0), (r, 0), (0, -r), (0, r)] {
                let sx = (x as i32 + dx).clamp(0, wi - 1) as usize;
                let sy = (y as i32 + dy).clamp(0, hi - 1) as usize;
                let sidx = sy * w + sx;
                let ds = depth[sidx];
                if ds >= 0.9999 || (ds - d0).abs() > 0.018 {
                    max_edge = 1.0;
                    break;
                }
                let ndiff = 1.0 - n0.dot(nbuf[sidx]).clamp(-1.0, 1.0);
                if ndiff > 0.42 {
                    max_edge = max_edge.max(((ndiff - 0.42) * 2.5).clamp(0.0, 0.85));
                }
            }
            edge_mask[idx] = max_edge;
        }
    }

    for i in 0..(w * h) {
        let e = edge_mask[i];
        if e > 0.05 {
            hdr[i] = hdr[i].lerp(ink, e);
            alpha[i] = alpha[i].max(e);
        }
    }
}

// ============================================================================
// Multi-Mip Dual-Kawase / `UnrealBloomPass` Progressive HDR Bloom
// ============================================================================

#[inline]
fn sample_hdr_bilinear(buf: &[Vec3], bw: usize, bh: usize, fx: f32, fy: f32) -> Vec3 {
    let u = fx.clamp(0.0, (bw.saturating_sub(1)) as f32);
    let v = fy.clamp(0.0, (bh.saturating_sub(1)) as f32);
    let x0 = u.floor() as usize;
    let y0 = v.floor() as usize;
    let x1 = (x0 + 1).min(bw - 1);
    let y1 = (y0 + 1).min(bh - 1);
    let tx = u - (x0 as f32);
    let ty = v - (y0 as f32);
    let c00 = buf[y0 * bw + x0];
    let c10 = buf[y0 * bw + x1];
    let c01 = buf[y1 * bw + x0];
    let c11 = buf[y1 * bw + x1];
    c00.lerp(c10, tx).lerp(c01.lerp(c11, tx), ty)
}

fn kawase_downsample(src: &[Vec3], sw: usize, sh: usize) -> (Vec<Vec3>, usize, usize) {
    let dw = (sw / 2).max(2);
    let dh = (sh / 2).max(2);
    let mut dst = vec![Vec3::ZERO; dw * dh];
    for y in 0..dh {
        let cy = (y as f32 + 0.5) * (sh as f32) / (dh as f32) - 0.5;
        let row = y * dw;
        for x in 0..dw {
            let cx = (x as f32 + 0.5) * (sw as f32) / (dw as f32) - 0.5;
            let c = sample_hdr_bilinear(src, sw, sh, cx, cy).scale(0.5);
            let tl = sample_hdr_bilinear(src, sw, sh, cx - 1.0, cy - 1.0);
            let tr = sample_hdr_bilinear(src, sw, sh, cx + 1.0, cy - 1.0);
            let bl = sample_hdr_bilinear(src, sw, sh, cx - 1.0, cy + 1.0);
            let br = sample_hdr_bilinear(src, sw, sh, cx + 1.0, cy + 1.0);
            dst[row + x] = c.add(tl.add(tr).add(bl).add(br).scale(0.125));
        }
    }
    (dst, dw, dh)
}

fn kawase_upsample_add(dst: &mut [Vec3], dw: usize, dh: usize, src: &[Vec3], sw: usize, sh: usize, weight: f32) {
    for y in 0..dh {
        let cy = (y as f32 + 0.5) * (sh as f32) / (dh as f32) - 0.5;
        let row = y * dw;
        for x in 0..dw {
            let cx = (x as f32 + 0.5) * (sw as f32) / (dw as f32) - 0.5;
            // 9-tap tent filter (Call of Duty: Advanced Warfare / Unreal Engine bloom)
            let c = sample_hdr_bilinear(src, sw, sh, cx, cy).scale(4.0);
            let card = sample_hdr_bilinear(src, sw, sh, cx - 1.0, cy)
                .add(sample_hdr_bilinear(src, sw, sh, cx + 1.0, cy))
                .add(sample_hdr_bilinear(src, sw, sh, cx, cy - 1.0))
                .add(sample_hdr_bilinear(src, sw, sh, cx, cy + 1.0))
                .scale(2.0);
            let diag = sample_hdr_bilinear(src, sw, sh, cx - 1.0, cy - 1.0)
                .add(sample_hdr_bilinear(src, sw, sh, cx + 1.0, cy - 1.0))
                .add(sample_hdr_bilinear(src, sw, sh, cx - 1.0, cy + 1.0))
                .add(sample_hdr_bilinear(src, sw, sh, cx + 1.0, cy + 1.0));
            let blur = c.add(card).add(diag).scale(1.0 / 16.0);
            dst[row + x] = dst[row + x].add(blur.scale(weight));
        }
    }
}

/// 4-level progressive Dual-Kawase / `UnrealBloomPass` HDR bloom with smooth quadratic threshold knee.
pub fn apply_dual_kawase_bloom(hdr: &mut [Vec3], w: usize, h: usize, threshold: f32, strength: f32) {
    if w < 16 || h < 16 || strength <= 1e-3 {
        return;
    }
    let knee = (threshold * 0.5).max(0.05);
    let m0w = (w / 2).max(4);
    let m0h = (h / 2).max(4);
    let mut mip0 = vec![Vec3::ZERO; m0w * m0h];

    let hdr_ref: &[Vec3] = hdr;
    crate::darkroom::par_for_rows(&mut mip0, m0w, 64, |y, dst_row| {
        let sy0 = (y * 2).min(h - 1);
        let sy1 = (sy0 + 1).min(h - 1);
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let sx0 = (x * 2).min(w - 1);
            let sx1 = (sx0 + 1).min(w - 1);
            let avg = hdr_ref[sy0 * w + sx0]
                .add(hdr_ref[sy0 * w + sx1])
                .add(hdr_ref[sy1 * w + sx0])
                .add(hdr_ref[sy1 * w + sx1])
                .scale(0.25);
            let br = avg.x.max(avg.y).max(avg.z);
            let soft = (br - threshold + knee).clamp(0.0, 2.0 * knee);
            let soft_contrib = (soft * soft) / (4.0 * knee + 1e-5);
            let contrib = (br - threshold).max(soft_contrib);
            if contrib > 1e-5 && br > 1e-5 {
                *slot = avg.scale(contrib / br);
            }
        }
    });

    let mut pyramid: Vec<(Vec<Vec3>, usize, usize)> = Vec::with_capacity(4);
    pyramid.push((mip0, m0w, m0h));
    for _ in 0..3 {
        let (prev, pw, ph) = &pyramid[pyramid.len() - 1];
        if *pw <= 4 || *ph <= 4 {
            break;
        }
        let next = kawase_downsample(prev, *pw, *ph);
        pyramid.push(next);
    }

    for lvl in (1..pyramid.len()).rev() {
        let (lower, upper) = pyramid.split_at_mut(lvl);
        let (src_buf, sw, sh) = &upper[0];
        let (dst_buf, dw, dh) = &mut lower[lvl - 1];
        kawase_upsample_add(dst_buf, *dw, *dh, src_buf, *sw, *sh, 0.82);
    }

    let (top_buf, tw, th) = &pyramid[0];
    let top_ref: &[Vec3] = top_buf;
    let tw_u = *tw;
    let th_u = *th;
    let scale = strength * 0.45;
    let sx_ratio = (tw_u as f32) / (w as f32);
    let sy_ratio = (th_u as f32) / (h as f32);
    crate::darkroom::par_for_rows(hdr, w, 64, |y, dst_row| {
        let fy = (y as f32 + 0.5) * sy_ratio - 0.5;
        for (x, pix) in dst_row.iter_mut().enumerate() {
            let fx = (x as f32 + 0.5) * sx_ratio - 0.5;
            let glow = sample_hdr_bilinear(top_ref, tw_u, th_u, fx, fy);
            *pix = pix.add(glow.scale(scale));
        }
    });
}

/// Radial RGB lens chromatic aberration (`amount_px` edge shift in pixels).
pub fn apply_chromatic_aberration(hdr: &mut [Vec3], w: usize, h: usize, amount_px: f32) {
    let amt = amount_px.clamp(0.0, 6.0);
    if w < 16 || h < 16 || amt <= 1e-3 {
        return;
    }
    let src = hdr.to_vec();
    let cx = (w as f32) * 0.5;
    let cy = (h as f32) * 0.5;
    let inv_cx = 1.0 / cx.max(1.0);
    let inv_cy = 1.0 / cy.max(1.0);
    for y in 0..h {
        let ny = (y as f32 - cy) * inv_cy;
        let row = y * w;
        for x in 0..w {
            let nx = (x as f32 - cx) * inv_cx;
            let r2 = nx * nx + ny * ny;
            let dx = nx * r2 * amt;
            let dy = ny * r2 * amt;
            let r = sample_hdr_bilinear(&src, w, h, x as f32 + dx, y as f32 + dy).x;
            let g = src[row + x].y;
            let b = sample_hdr_bilinear(&src, w, h, x as f32 - dx, y as f32 - dy).z;
            hdr[row + x] = Vec3::new(r, g, b);
        }
    }
}

// ============================================================================
// Exact Tone Mappers: Khronos PBR Neutral, Troy Sobotka AgX, ACES, Reinhard, Linear
// ============================================================================

#[inline]
fn mul_mat3_vec3(m: &[[f32; 3]; 3], v: Vec3) -> Vec3 {
    Vec3::new(
        m[0][0] * v.x + m[0][1] * v.y + m[0][2] * v.z,
        m[1][0] * v.x + m[1][1] * v.y + m[1][2] * v.z,
        m[2][0] * v.x + m[2][1] * v.y + m[2][2] * v.z,
    )
}

#[inline]
fn agx_contrast_poly(x: f32) -> f32 {
    let x2 = x * x;
    let x4 = x2 * x2;
    (15.5 * x4 * x2 - 40.14 * x4 * x + 31.96 * x4 - 6.868 * x2 * x + 0.4298 * x2 + 0.1191 * x
        - 0.00232)
        .clamp(0.0, 1.0)
}

#[inline]
pub fn apply_tone_mapping(c: Vec3, mode: ToneMapping3D) -> Vec3 {
    match mode {
        ToneMapping3D::Linear => c.clamp01(),
        ToneMapping3D::Reinhard => {
            let r = c.max(Vec3::ZERO);
            Vec3::new(r.x / (1.0 + r.x), r.y / (1.0 + r.y), r.z / (1.0 + r.z))
        }
        ToneMapping3D::AcesFilmic => {
            let aces = |x: f32| -> f32 {
                let x = x.max(0.0);
                ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
            };
            Vec3::new(aces(c.x), aces(c.y), aces(c.z))
        }
        ToneMapping3D::PbrNeutral => {
            // Exact Khronos PBR Neutral Tone Mapping specification (Three.js `NeutralToneMapping`)
            const START_COMPRESSION: f32 = 0.8 - 0.04;
            const DESATURATION: f32 = 0.15;
            let mut col = c.max(Vec3::ZERO);
            let x = col.x.min(col.y).min(col.z);
            let offset = if x < 0.08 {
                x - 6.25 * x * x
            } else {
                0.04
            };
            col = col.sub(Vec3::splat(offset)).max(Vec3::ZERO);
            let peak = col.x.max(col.y).max(col.z);
            if peak < START_COMPRESSION {
                return col.clamp01();
            }
            let d = 1.0 - START_COMPRESSION;
            let new_peak = 1.0 - (d * d) / (peak + d - START_COMPRESSION);
            col = col.scale(new_peak / peak.max(1e-6));
            let g = 1.0 - 1.0 / (DESATURATION * (peak - new_peak) + 1.0);
            col.lerp(Vec3::splat(new_peak), g).clamp01()
        }
        ToneMapping3D::Agx => {
            // Exact Troy Sobotka AgX (Blender 4.0+ & Three.js `AgXToneMapping`)
            let inset = mul_mat3_vec3(&AGX_INSET_MATRIX, c.max(Vec3::ZERO));
            let span = AGX_MAX_EV - AGX_MIN_EV;
            let encode = |v: f32| -> f32 {
                let lv = (v.max(1e-10).log2() - AGX_MIN_EV) / span;
                agx_contrast_poly(lv.clamp(0.0, 1.0))
            };
            let curved = Vec3::new(encode(inset.x), encode(inset.y), encode(inset.z));
            let outset = mul_mat3_vec3(&AGX_OUTSET_MATRIX, curved).clamp01();
            // LUT-accelerated display-encoded AgX -> linear (zero per-subpixel `powf(2.2)` calls!)
            Vec3::new(
                crate::darkroom::pow22_fast(outset.x),
                crate::darkroom::pow22_fast(outset.y),
                crate::darkroom::pow22_fast(outset.z),
            )
        }
    }
}

/// Fast luma-contrast FXAA post anti-aliasing on RGBA8 sRGB buffers when `eff_ssaa == 1`.
pub fn apply_fxaa_rgba8(rgba: &mut [u8], w: usize, h: usize) {
    if w < 8 || h < 8 {
        return;
    }
    let src = rgba.to_vec();
    let luma = |x: usize, y: usize| -> f32 {
        let o = (y * w + x) * 4;
        0.299 * f32::from(src[o]) + 0.587 * f32::from(src[o + 1]) + 0.114 * f32::from(src[o + 2])
    };
    for y in 1..(h - 1) {
        for x in 1..(w - 1) {
            let l_m = luma(x, y);
            let l_n = luma(x, y - 1);
            let l_s = luma(x, y + 1);
            let l_w = luma(x - 1, y);
            let l_e = luma(x + 1, y);
            let l_min = l_m.min(l_n).min(l_s).min(l_w).min(l_e);
            let l_max = l_m.max(l_n).max(l_s).max(l_w).max(l_e);
            let range = l_max - l_min;
            if range < (l_max * 0.125).max(12.0) {
                continue;
            }
            let l_nw = luma(x - 1, y - 1);
            let l_ne = luma(x + 1, y - 1);
            let l_sw = luma(x - 1, y + 1);
            let l_se = luma(x + 1, y + 1);
            let horiz = ((l_nw + l_ne) - 2.0 * l_n).abs()
                + 2.0 * ((l_w + l_e) - 2.0 * l_m).abs()
                + ((l_sw + l_se) - 2.0 * l_s).abs();
            let vert = ((l_nw + l_sw) - 2.0 * l_w).abs()
                + 2.0 * ((l_n + l_s) - 2.0 * l_m).abs()
                + ((l_ne + l_se) - 2.0 * l_e).abs();
            let (nx, ny) = if horiz >= vert {
                if (l_n - l_m).abs() > (l_s - l_m).abs() {
                    (x, y - 1)
                } else {
                    (x, y + 1)
                }
            } else if (l_w - l_m).abs() > (l_e - l_m).abs() {
                (x - 1, y)
            } else {
                (x + 1, y)
            };
            let blend = ((range / 255.0) * 0.75).clamp(0.15, 0.55);
            let o0 = (y * w + x) * 4;
            let o1 = (ny * w + nx) * 4;
            for c in 0..3 {
                let v = f32::from(src[o0 + c]) * (1.0 - blend) + f32::from(src[o1 + c]) * blend;
                rgba[o0 + c] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn tonemap_and_downsample_rgba8(
    hdr: &[Vec3],
    alpha: &[f32],
    width: usize,
    height: usize,
    eff_ssaa: usize,
    exposure: f32,
    vignette: f32,
    film_grain: f32,
    tone_mapping: ToneMapping3D,
    transparent_bg: bool,
    color_grade: Option<&str>,
    apply_fxaa: bool,
) -> Vec<u8> {
    let rw = width * eff_ssaa;
    let inv = 1.0 / ((eff_ssaa * eff_ssaa) as f32);
    let mut out = vec![0u8; width * height * 4];
    let grain = film_grain.clamp(0.0, 0.25);
    let inv_w = 1.0 / width.max(1) as f32;
    let inv_h = 1.0 / height.max(1) as f32;

    crate::darkroom::par_for_rows(&mut out, width * 4, 64, |y, dst_row| {
        let ny = (y as f32 * inv_h) * 2.0 - 1.0;
        let ny2 = ny * ny;
        for x in 0..width {
            let mut sum_rgb = Vec3::ZERO;
            let mut sum_a = 0.0_f32;
            for sy in 0..eff_ssaa {
                let row = (y * eff_ssaa + sy) * rw;
                for sx in 0..eff_ssaa {
                    let idx = row + x * eff_ssaa + sx;
                    let c = apply_tone_mapping(hdr[idx].scale(exposure), tone_mapping);
                    sum_rgb = sum_rgb.add(c);
                    sum_a += alpha[idx];
                }
            }
            let mut rgb = sum_rgb.scale(inv);
            let a = (sum_a * inv).clamp(0.0, 1.0);
            if vignette > 1e-4 && !transparent_bg {
                let nx = (x as f32 * inv_w) * 2.0 - 1.0;
                let dist2 = (nx * nx + ny2) * 0.5;
                rgb = rgb.scale((1.0 - vignette * dist2).clamp(0.35, 1.0));
            }
            let ign = interleaved_gradient_noise(x, y);
            let dither = (ign - 0.5) / 255.0;
            if grain > 1e-4 {
                let luma_w = 1.0 - (rgb.luminance() - 0.5).abs() * 1.4;
                let g_off = (ign * 2.0 - 1.0) * grain * 0.22 * luma_w.clamp(0.2, 1.0);
                rgb = rgb.add(Vec3::splat(g_off));
            }
            let o = x * 4;
            dst_row[o] = linear_to_srgb_u8((rgb.x + dither).clamp(0.0, 1.0));
            dst_row[o + 1] = linear_to_srgb_u8((rgb.y + dither).clamp(0.0, 1.0));
            dst_row[o + 2] = linear_to_srgb_u8((rgb.z + dither).clamp(0.0, 1.0));
            dst_row[o + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    });

    if apply_fxaa && eff_ssaa == 1 {
        apply_fxaa_rgba8(&mut out, width, height);
    }

    if let Some(preset_name) = color_grade.map(str::trim).filter(|s| !s.is_empty())
        && let Ok(img) = RgbaImage::from_raw(width as u32, height as u32, out.clone())
    {
        let op = PhotoOp::ColorGrade {
            lift: [0.0; 3],
            gamma: [0.0; 3],
            gain: [0.0; 3],
            preset: Some(preset_name.to_string()),
            strength: 0.85,
        };
        let theme = zenko_zcraft::constants::resolve_theme(None);
        if let Ok((graded, _)) = apply_photo_pipeline(img, &[op], theme) {
            out = graded.pixels;
        }
    }

    out
}
