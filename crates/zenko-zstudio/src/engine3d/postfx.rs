//! Cinematic Screen-Space Post-Processing Pipeline for ZStudio 3D:
//! - À-trous Edge-Preserving Wavelet Denoiser (normal + depth + luminance guided)
//! - Exponential Distance & Height Atmospheric Fog (`Fog3DSpec`)
//! - Physical Depth-of-Field Bokeh (`Dof3DSpec` via 12-tap Vogel disk + CoC)
//! - SSAO-lite contact shading, Silhouette Ink Outlines, HDR Bloom, ACES/AgX/Reinhard/Linear
//!   tone mapping, Vignette, and 2x2 SSAA downsample.

use super::constants::{ATROUS_KERNEL_3X3, ATROUS_STEP_SIZES, DOF_DISK_TAPS, SSAO_SPIRAL_TAPS};
use super::math::{Vec3, linear_to_srgb_u8};
use super::{Dof3DSpec, Fog3DSpec, ResolvedCamera, ToneMapping3D};

/// 3-pass À-trous edge-preserving wavelet denoiser (step sizes 1, 2, 4) keeping geometry edges crisp.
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

    for &step in &ATROUS_STEP_SIZES {
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let idx = row + x;
                let d0 = depth[idx];
                let c0 = hdr[idx];
                if d0 >= 0.9999 {
                    scratch[idx] = c0;
                    continue;
                }
                let n0 = nbuf[idx];
                let l0 = c0.luminance();
                let mut sum_c = Vec3::ZERO;
                let mut sum_w = 0.0_f32;

                for ky in -1..=1 {
                    let sy = (y as i32 + ky * step).clamp(0, hi - 1) as usize;
                    let srow = sy * w;
                    let wy = ATROUS_KERNEL_3X3[(ky + 1) as usize];
                    for kx in -1..=1 {
                        let sx = (x as i32 + kx * step).clamp(0, wi - 1) as usize;
                        let sidx = srow + sx;
                        let ds = depth[sidx];
                        if ds >= 0.9999 {
                            continue;
                        }
                        let w_spatial = wy * ATROUS_KERNEL_3X3[(kx + 1) as usize];
                        let w_depth = (-((d0 - ds).abs() * 140.0)).exp();
                        let w_norm = n0.dot(nbuf[sidx]).max(0.0).powi(8);
                        let w_lum = (-((l0 - hdr[sidx].luminance()).abs() * 1.4)).exp();
                        let weight = w_spatial * w_depth * w_norm * w_lum;
                        sum_c = sum_c.add(hdr[sidx].scale(weight));
                        sum_w += weight;
                    }
                }
                scratch[idx] = if sum_w > 1e-5 {
                    sum_c.scale(1.0 / sum_w)
                } else {
                    c0
                };
            }
        }
        hdr.copy_from_slice(&scratch);
    }
}

/// Linearizes depth buffer value `[0, 1]` to world-space distance along camera view ray.
#[inline]
fn linearize_depth(z_buf: f32, near: f32, far: f32) -> f32 {
    let ndc_z = z_buf * 2.0 - 1.0;
    (2.0 * near * far) / (far + near - ndc_z * (far - near)).max(1e-4)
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
                // Prevent sharp foreground edges from leaking onto distant bokeh background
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

pub fn apply_ssao_lite(hdr: &mut [Vec3], depth: &[f32], w: usize, h: usize, strength: f32) {
    let wi = w as i32;
    let hi = h as i32;
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let d0 = depth[row + x];
            if d0 >= 0.9999 {
                continue;
            }
            let mut occ = 0.0_f32;
            for &(ox, oy) in &SSAO_SPIRAL_TAPS {
                let sx = (x as i32 + ox).clamp(0, wi - 1) as usize;
                let sy = (y as i32 + oy).clamp(0, hi - 1) as usize;
                let diff = d0 - depth[sy * w + sx];
                if diff > 0.0005 && diff < 0.035 {
                    occ += 1.0;
                }
            }
            let factor = 1.0 - (occ / (SSAO_SPIRAL_TAPS.len() as f32)) * strength * 0.58;
            hdr[row + x] = hdr[row + x].scale(factor.clamp(0.45, 1.0));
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

pub fn apply_hdr_bloom(hdr: &mut [Vec3], w: usize, h: usize, threshold: f32, strength: f32) {
    if w < 8 || h < 8 {
        return;
    }
    let bw = (w / 4).max(2);
    let bh = (h / 4).max(2);
    let mut bright = vec![Vec3::ZERO; bw * bh];
    for by in 0..bh {
        for bx in 0..bw {
            let mut acc = Vec3::ZERO;
            for dy in 0..4 {
                let sy = (by * 4 + dy).min(h - 1);
                for dx in 0..4 {
                    let sx = (bx * 4 + dx).min(w - 1);
                    let c = hdr[sy * w + sx];
                    let lum = c.luminance();
                    if lum > threshold {
                        acc = acc.add(c.scale((lum - threshold) / lum.max(1e-4)));
                    }
                }
            }
            bright[by * bw + bx] = acc.scale(1.0 / 16.0);
        }
    }

    let mut tmp = vec![Vec3::ZERO; bw * bh];
    for _ in 0..2 {
        for y in 0..bh {
            let row = y * bw;
            for x in 0..bw {
                let mut acc = Vec3::ZERO;
                for k in -2_i32..=2 {
                    let sx = (x as i32 + k).clamp(0, bw as i32 - 1) as usize;
                    acc = acc.add(bright[row + sx]);
                }
                tmp[row + x] = acc.scale(0.2);
            }
        }
        for y in 0..bh {
            for x in 0..bw {
                let mut acc = Vec3::ZERO;
                for k in -2_i32..=2 {
                    let sy = (y as i32 + k).clamp(0, bh as i32 - 1) as usize;
                    acc = acc.add(tmp[sy * bw + x]);
                }
                bright[y * bw + x] = acc.scale(0.2);
            }
        }
    }

    for y in 0..h {
        let fy = (y as f32 + 0.5) * (bh as f32) / (h as f32) - 0.5;
        let y0 = (fy.floor() as i32).clamp(0, bh as i32 - 1) as usize;
        let y1 = (y0 + 1).min(bh - 1);
        let ty = (fy - fy.floor()).clamp(0.0, 1.0);
        let row = y * w;
        for x in 0..w {
            let fx = (x as f32 + 0.5) * (bw as f32) / (w as f32) - 0.5;
            let x0 = (fx.floor() as i32).clamp(0, bw as i32 - 1) as usize;
            let x1 = (x0 + 1).min(bw - 1);
            let tx = (fx - fx.floor()).clamp(0.0, 1.0);
            let top = bright[y0 * bw + x0].lerp(bright[y0 * bw + x1], tx);
            let bot = bright[y1 * bw + x0].lerp(bright[y1 * bw + x1], tx);
            hdr[row + x] = hdr[row + x].add(top.lerp(bot, ty).scale(strength));
        }
    }
}

#[inline]
pub fn apply_tone_mapping(c: Vec3, mode: ToneMapping3D) -> Vec3 {
    match mode {
        ToneMapping3D::Linear => c.clamp01(),
        ToneMapping3D::Reinhard => Vec3::new(c.x / (1.0 + c.x), c.y / (1.0 + c.y), c.z / (1.0 + c.z)),
        ToneMapping3D::AcesFilmic => {
            let aces = |x: f32| -> f32 {
                let x = x.max(0.0);
                ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
            };
            Vec3::new(aces(c.x), aces(c.y), aces(c.z))
        }
        ToneMapping3D::Agx => {
            let agx_ch = |x: f32| -> f32 {
                let v = (x.max(0.0) + 1e-6).ln() * 0.14 + 0.62;
                let t = v.clamp(0.0, 1.0);
                (t * t * (3.0 - 2.0 * t)).clamp(0.0, 1.0)
            };
            let m = Vec3::new(
                0.8425 * c.x + 0.0784 * c.y + 0.0792 * c.z,
                0.0423 * c.x + 0.8785 * c.y + 0.0792 * c.z,
                0.0424 * c.x + 0.0784 * c.y + 0.8791 * c.z,
            );
            Vec3::new(agx_ch(m.x), agx_ch(m.y), agx_ch(m.z))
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
    tone_mapping: ToneMapping3D,
    transparent_bg: bool,
) -> Vec<u8> {
    let rw = width * eff_ssaa;
    let inv = 1.0 / ((eff_ssaa * eff_ssaa) as f32);
    let mut out = vec![0u8; width * height * 4];

    for y in 0..height {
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
                let nx = (x as f32 / width.max(1) as f32) * 2.0 - 1.0;
                let ny = (y as f32 / height.max(1) as f32) * 2.0 - 1.0;
                let dist2 = (nx * nx + ny * ny) * 0.5;
                rgb = rgb.scale((1.0 - vignette * dist2).clamp(0.35, 1.0));
            }
            let o = (y * width + x) * 4;
            out[o] = linear_to_srgb_u8(rgb.x);
            out[o + 1] = linear_to_srgb_u8(rgb.y);
            out[o + 2] = linear_to_srgb_u8(rgb.z);
            out[o + 3] = (a * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    out
}
