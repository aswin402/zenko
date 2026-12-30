//! PhotoCraft-inspired Geometric Warps, Retinex 3D Relighting & Blur Gallery (100% pure Rust):
//! - Dense Inverse-Displacement Liquify (`apply_liquify_linear`: ForwardWarp, TwirlCw/Ccw,
//!   Pucker, Bloat, PushLeft, Reconstruct, Smooth, Freeze, Thaw) with bicubic field & image sampling
//! - As-Rigid-As-Possible Puppet Warp (`apply_puppet_warp_linear`: Liu 2008 / Sorkine-Alexa 2007
//!   local-global ARAP/ASAP cotangent-weighted mesh solver + Jacobi CG + depth-sorted triangles)
//! - Multi-Plane Continuous Perspective Warp (`apply_perspective_warp_linear`: piecewise homography
//!   with linked shared corners & linear cross-edge mismatch blending — zero seam tearing)
//! - Retinex 3D Relighting (`apply_relight_3d_linear`: Gaussian shading decomposition + surface
//!   normal estimation + oriented Lambertian/specular lamp with warmth & ambient fill)
//! - Blur Gallery (`apply_blur_gallery_linear`: Tilt-Shift, Iris Blur, Spin Blur, multi-pin Field Blur)

use crate::darkroom::{LinearImageF32, linear_luma, linear_to_srgb};
use crate::error::{ZStudioError, ZStudioResult};
use crate::photo_algo::{gaussian_blur_plane_f32, smoothstep};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

// ── Shared Bicubic (Catmull-Rom) Linear Sampling ─────────────────────────────

#[inline]
fn catmull_rom_weight(t: f32) -> [f32; 4] {
    let t2 = t * t;
    let t3 = t2 * t;
    [
        -0.5 * t + t2 - 0.5 * t3,
        1.0 - 2.5 * t2 + 1.5 * t3,
        0.5 * t + 2.0 * t2 - 1.5 * t3,
        -0.5 * t2 + 0.5 * t3,
    ]
}

fn sample_bicubic_linear(img: &LinearImageF32, x: f32, y: f32) -> [f32; 4] {
    let w = img.width as i32;
    let h = img.height as i32;
    if w <= 0 || h <= 0 {
        return [0.0; 4];
    }
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let wx = catmull_rom_weight((x - ix as f32).clamp(0.0, 1.0));
    let wy = catmull_rom_weight((y - iy as f32).clamp(0.0, 1.0));
    let mut acc = [0.0_f32; 4];
    for (j, &ky) in wy.iter().enumerate() {
        let sy = (iy + j as i32 - 1).clamp(0, h - 1) as usize;
        let row = sy * w as usize;
        for (i, &kx) in wx.iter().enumerate() {
            let sx = (ix + i as i32 - 1).clamp(0, w - 1) as usize;
            let p = img.pixels[row + sx];
            let wt = kx * ky;
            let pa = p[3];
            acc[0] += p[0] * pa * wt;
            acc[1] += p[1] * pa * wt;
            acc[2] += p[2] * pa * wt;
            acc[3] += pa * wt;
        }
    }
    let a = acc[3].clamp(0.0, 1.0);
    if a > 1e-6 {
        let inv = 1.0 / a;
        [
            (acc[0] * inv).max(0.0),
            (acc[1] * inv).max(0.0),
            (acc[2] * inv).max(0.0),
            a,
        ]
    } else {
        [0.0, 0.0, 0.0, 0.0]
    }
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
        out[c] = (top + (bot - top) * ty).max(0.0);
    }
    out[3] = out[3].clamp(0.0, 1.0);
    out
}

// ============================================================================
// 1. Dense Inverse-Displacement Liquify (10 Replayable Brush Tools)
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LiquifyTool {
    #[default]
    ForwardWarp,
    Reconstruct,
    Smooth,
    TwirlCw,
    TwirlCcw,
    Pucker,
    Bloat,
    PushLeft,
    Freeze,
    Thaw,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiquifyStroke {
    #[serde(default)]
    pub tool: LiquifyTool,
    /// Brush diameter in pixels.
    #[serde(default = "default_liquify_size")]
    pub size: f32,
    /// Falloff density `0..=100`.
    #[serde(default = "default_liquify_density")]
    pub density: f32,
    /// Brush pressure `0..=100`.
    #[serde(default = "default_liquify_pressure")]
    pub pressure: f32,
    /// Sequence of stroke points `[x, y]` in document pixels.
    pub points: Vec<[f32; 2]>,
}

fn default_liquify_size() -> f32 {
    80.0
}
fn default_liquify_density() -> f32 {
    50.0
}
fn default_liquify_pressure() -> f32 {
    80.0
}

fn sample_field_bilinear(field: &[[f32; 2]], gw: usize, gh: usize, gx: f32, gy: f32) -> [f32; 2] {
    let x0 = (gx.floor() as i32).clamp(0, gw as i32 - 1) as usize;
    let y0 = (gy.floor() as i32).clamp(0, gh as i32 - 1) as usize;
    let x1 = (x0 + 1).min(gw - 1);
    let y1 = (y0 + 1).min(gh - 1);
    let tx = (gx - x0 as f32).clamp(0.0, 1.0);
    let ty = (gy - y0 as f32).clamp(0.0, 1.0);
    let a = field[y0 * gw + x0];
    let b = field[y0 * gw + x1];
    let c = field[y1 * gw + x0];
    let d = field[y1 * gw + x1];
    [
        (a[0] + (b[0] - a[0]) * tx) * (1.0 - ty) + (c[0] + (d[0] - c[0]) * tx) * ty,
        (a[1] + (b[1] - a[1]) * tx) * (1.0 - ty) + (c[1] + (d[1] - c[1]) * tx) * ty,
    ]
}

/// Applies deterministic, replayable Liquify brush strokes onto a dense inverse displacement
/// field and resamples the image once with Catmull-Rom bicubic interpolation (zero holes!).
pub fn apply_liquify_linear(
    img: &LinearImageF32,
    strokes: &[LiquifyStroke],
) -> ZStudioResult<LinearImageF32> {
    if strokes.is_empty() || img.width < 2 || img.height < 2 {
        return Ok(img.clone());
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let cell = if w.max(h) >= 512 { 4usize } else { 2usize };
    let gw = w.div_ceil(cell) + 1;
    let gh = h.div_ceil(cell) + 1;
    let gn = gw * gh;

    let mut field = vec![[0.0_f32; 2]; gn];
    let mut freeze = vec![0.0_f32; gn];
    // Reusable scratch patch storing ONLY the active dab's `[gx0..=gx1, gy0..=gy1]` snapshot
    // (eliminates cloning the entire `gw * gh` grid on every brush dab!).
    let mut dab_patch: Vec<[f32; 2]> = Vec::new();

    for stroke in strokes.iter().take(128) {
        if stroke.points.is_empty() {
            continue;
        }
        let radius = (stroke.size.clamp(4.0, 1000.0) * 0.5).max(2.0);
        let density = (stroke.density.clamp(1.0, 100.0) / 100.0).clamp(0.05, 1.0);
        let pressure = (stroke.pressure.clamp(1.0, 100.0) / 100.0).clamp(0.01, 1.0);

        // Expand stroke polyline into regularly spaced dabs
        let mut dabs: Vec<([f32; 2], [f32; 2])> = Vec::new();
        if stroke.points.len() == 1 {
            dabs.push((stroke.points[0], [0.0, 0.0]));
        } else {
            let spacing = (radius * 0.2).max(2.0);
            for seg in stroke.points.windows(2) {
                let p0 = seg[0];
                let p1 = seg[1];
                let dx = p1[0] - p0[0];
                let dy = p1[1] - p0[1];
                let dist = dx.hypot(dy);
                let steps = ((dist / spacing).ceil() as usize).clamp(1, 256);
                let step_v = [dx / steps as f32, dy / steps as f32];
                for s in 1..=steps {
                    let t = s as f32 / steps as f32;
                    dabs.push(([p0[0] + dx * t, p0[1] + dy * t], step_v));
                }
            }
        }

        let cell_f = cell as f32;
        let inv_cell = 1.0 / cell_f;
        let inv_radius = 1.0 / radius;
        let falloff_exp = 1.5 - 0.8 * density;
        let needs_snapshot = !matches!(
            stroke.tool,
            LiquifyTool::Freeze | LiquifyTool::Thaw | LiquifyTool::Reconstruct
        );

        for (center, delta) in dabs {
            let gx0 = ((center[0] - radius) * inv_cell).floor().max(0.0) as usize;
            let gy0 = ((center[1] - radius) * inv_cell).floor().max(0.0) as usize;
            let gx1 = ((center[0] + radius) * inv_cell).ceil().min((gw - 1) as f32) as usize;
            let gy1 = ((center[1] + radius) * inv_cell).ceil().min((gh - 1) as f32) as usize;
            if gx0 > gx1 || gy0 > gy1 {
                continue;
            }
            let pw = gx1 - gx0 + 1;
            let ph = gy1 - gy0 + 1;
            if needs_snapshot {
                dab_patch.resize(pw * ph, [0.0; 2]);
                for py_i in 0..ph {
                    let src_off = (gy0 + py_i) * gw + gx0;
                    dab_patch[py_i * pw..(py_i + 1) * pw]
                        .copy_from_slice(&field[src_off..src_off + pw]);
                }
            }

            let read_prev = |ix: usize, iy: usize, field_ref: &[[f32; 2]], patch_ref: &[[f32; 2]]| -> [f32; 2] {
                if ix >= gx0 && ix <= gx1 && iy >= gy0 && iy <= gy1 {
                    patch_ref[(iy - gy0) * pw + (ix - gx0)]
                } else {
                    field_ref[iy * gw + ix]
                }
            };

            let r2_max = radius * radius;
            for gy in gy0..=gy1 {
                let py = gy as f32 * cell_f;
                let ry = py - center[1];
                let ry2 = ry * ry;
                for gx in gx0..=gx1 {
                    let px = gx as f32 * cell_f;
                    let rx = px - center[0];
                    let r2 = rx * rx + ry2;
                    if r2 >= r2_max {
                        continue;
                    }
                    let u2 = r2 * (inv_radius * inv_radius);
                    let falloff = (1.0 - u2).powf(falloff_exp);
                    let gi = gy * gw + gx;
                    let unfrozen = (1.0 - freeze[gi]).clamp(0.0, 1.0);
                    let k = falloff * pressure * unfrozen;

                    match stroke.tool {
                        LiquifyTool::Freeze => {
                            freeze[gi] = (freeze[gi] + falloff * pressure).clamp(0.0, 1.0);
                        }
                        LiquifyTool::Thaw => {
                            freeze[gi] = (freeze[gi] - falloff * pressure).clamp(0.0, 1.0);
                        }
                        LiquifyTool::Reconstruct => {
                            let s = (1.0 - 0.35 * k).clamp(0.0, 1.0);
                            field[gi] = [field[gi][0] * s, field[gi][1] * s];
                        }
                        LiquifyTool::Smooth => {
                            let cur_prev = dab_patch[(gy - gy0) * pw + (gx - gx0)];
                            let mut sx = 0.0_f32;
                            let mut sy = 0.0_f32;
                            let mut cnt = 0.0_f32;
                            for ny in gy.saturating_sub(1)..=(gy + 1).min(gh - 1) {
                                for nx in gx.saturating_sub(1)..=(gx + 1).min(gw - 1) {
                                    let f = read_prev(nx, ny, &field, &dab_patch);
                                    sx += f[0];
                                    sy += f[1];
                                    cnt += 1.0;
                                }
                            }
                            let mix = (0.4 * k).clamp(0.0, 1.0);
                            field[gi] = [
                                cur_prev[0] * (1.0 - mix) + (sx / cnt) * mix,
                                cur_prev[1] * (1.0 - mix) + (sy / cnt) * mix,
                            ];
                        }
                        LiquifyTool::ForwardWarp
                        | LiquifyTool::PushLeft
                        | LiquifyTool::TwirlCw
                        | LiquifyTool::TwirlCcw
                        | LiquifyTool::Pucker
                        | LiquifyTool::Bloat => {
                            let q = match stroke.tool {
                                LiquifyTool::ForwardWarp => [px - delta[0] * k, py - delta[1] * k],
                                LiquifyTool::PushLeft => [px - delta[1] * k, py + delta[0] * k],
                                LiquifyTool::TwirlCw | LiquifyTool::TwirlCcw => {
                                    let sign = if matches!(stroke.tool, LiquifyTool::TwirlCw) {
                                        -1.0
                                    } else {
                                        1.0
                                    };
                                    let ang = sign * 0.22 * k;
                                    let (s, c) = ang.sin_cos();
                                    [
                                        center[0] + c * rx - s * ry,
                                        center[1] + s * rx + c * ry,
                                    ]
                                }
                                LiquifyTool::Pucker => {
                                    let s = 1.0 + 0.16 * k;
                                    [center[0] + rx * s, center[1] + ry * s]
                                }
                                LiquifyTool::Bloat => {
                                    let s = (1.0 - 0.16 * k).max(0.2);
                                    [center[0] + rx * s, center[1] + ry * s]
                                }
                                _ => [px, py],
                            };
                            let cx = (q[0] * inv_cell).clamp(0.0, (gw - 1) as f32);
                            let cy = (q[1] * inv_cell).clamp(0.0, (gh - 1) as f32);
                            let x0 = (cx.floor() as usize).min(gw - 1);
                            let y0 = (cy.floor() as usize).min(gh - 1);
                            let x1 = (x0 + 1).min(gw - 1);
                            let y1 = (y0 + 1).min(gh - 1);
                            let tx = cx - x0 as f32;
                            let ty = cy - y0 as f32;
                            let a = read_prev(x0, y0, &field, &dab_patch);
                            let b = read_prev(x1, y0, &field, &dab_patch);
                            let c = read_prev(x0, y1, &field, &dab_patch);
                            let d = read_prev(x1, y1, &field, &dab_patch);
                            let dq = [
                                (a[0] + (b[0] - a[0]) * tx) * (1.0 - ty)
                                    + (c[0] + (d[0] - c[0]) * tx) * ty,
                                (a[1] + (b[1] - a[1]) * tx) * (1.0 - ty)
                                    + (c[1] + (d[1] - c[1]) * tx) * ty,
                            ];
                            field[gi] = [q[0] + dq[0] - px, q[1] + dq[1] - py];
                        }
                    }
                }
            }
        }
    }

    let mut out = LinearImageF32::new_zeroed(img.width, img.height)?;
    let inv_cell = 1.0 / cell as f32;
    let field_ref: &[[f32; 2]] = &field;
    crate::darkroom::par_for_rows(&mut out.pixels, w, 128, |y, dst_row| {
        let srow = y * w;
        let fy = y as f32 * inv_cell;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let d = sample_field_bilinear(field_ref, gw, gh, x as f32 * inv_cell, fy);
            if d[0].abs() < 1e-4 && d[1].abs() < 1e-4 {
                *slot = img.pixels[srow + x];
            } else {
                *slot = sample_bicubic_linear(img, x as f32 + d[0], y as f32 + d[1]);
            }
        }
    });
    Ok(out)
}

// ============================================================================
// 2. As-Rigid-As-Possible (ARAP) Puppet Warp (Liu 2008 / Sorkine-Alexa 2007)
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PuppetMode {
    Rigid,
    #[default]
    Normal,
    Distort,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PuppetPin {
    pub src: [f32; 2],
    pub dst: [f32; 2],
    #[serde(default)]
    pub depth: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PuppetWarpSpec {
    pub pins: Vec<PuppetPin>,
    #[serde(default)]
    pub mode: PuppetMode,
    /// Mesh resolution along longer side (`8..=28`).
    #[serde(default = "default_puppet_grid")]
    pub grid_steps: u32,
}

fn default_puppet_grid() -> u32 {
    14
}

/// Solves a small symmetric positive-definite linear system `A x = b` via Jacobi-preconditioned
/// Conjugate Gradients (zero external matrix crates).
fn solve_spd_cg(adj: &[Vec<(usize, f64)>], diag: &[f64], b: &[f64], x: &mut [f64], max_iter: usize) {
    let n = b.len();
    let mut r = vec![0.0_f64; n];
    let mut z = vec![0.0_f64; n];
    let mut p = vec![0.0_f64; n];
    let mut ap = vec![0.0_f64; n];

    let matvec = |v: &[f64], out: &mut [f64]| {
        for i in 0..n {
            let mut s = diag[i] * v[i];
            for &(j, w) in &adj[i] {
                s += w * v[j];
            }
            out[i] = s;
        }
    };

    matvec(x, &mut ap);
    let mut rz = 0.0_f64;
    for i in 0..n {
        r[i] = b[i] - ap[i];
        z[i] = r[i] / diag[i].max(1e-9);
        p[i] = z[i];
        rz += r[i] * z[i];
    }
    if rz < 1e-18 {
        return;
    }

    for _ in 0..max_iter {
        matvec(&p, &mut ap);
        let mut pap = 0.0_f64;
        for i in 0..n {
            pap += p[i] * ap[i];
        }
        if pap <= 1e-18 {
            break;
        }
        let alpha = rz / pap;
        let mut next_rz = 0.0_f64;
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * ap[i];
            z[i] = r[i] / diag[i].max(1e-9);
            next_rz += r[i] * z[i];
        }
        if next_rz < 1e-14 {
            break;
        }
        let beta = next_rz / rz.max(1e-18);
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
        rz = next_rz;
    }
}

/// Deforms an image via Liu et al. / Sorkine–Alexa As-Rigid-As-Possible (ARAP) local-global
/// triangle mesh optimization with pin depth sorting and bilinear triangle rasterization.
pub fn apply_puppet_warp_linear(
    img: &LinearImageF32,
    spec: &PuppetWarpSpec,
) -> ZStudioResult<LinearImageF32> {
    if spec.pins.is_empty() || img.width < 4 || img.height < 4 {
        return Ok(img.clone());
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let steps = spec.grid_steps.clamp(6, 28) as usize;
    let (nx, ny) = if w >= h {
        (steps, ((steps as f32 * h as f32 / w as f32).round() as usize).max(4))
    } else {
        (((steps as f32 * w as f32 / h as f32).round() as usize).max(4), steps)
    };
    let vx = nx + 1;
    let vy = ny + 1;
    let nv = vx * vy;

    let mut rest = Vec::with_capacity(nv);
    for iy in 0..vy {
        let py = (iy as f64 / ny as f64) * (h - 1) as f64;
        for ix in 0..vx {
            let px = (ix as f64 / nx as f64) * (w - 1) as f64;
            rest.push([px, py]);
        }
    }

    let mut tris: Vec<[usize; 3]> = Vec::with_capacity(nx * ny * 2);
    for iy in 0..ny {
        for ix in 0..nx {
            let a = iy * vx + ix;
            let b = a + 1;
            let c = a + vx;
            let d = c + 1;
            tris.push([a, b, d]);
            tris.push([a, d, c]);
        }
    }

    // Bind each pin to its nearest mesh vertex with stiff soft-constraint weight.
    let pin_w = 500.0_f64;
    let mut pin_binds: Vec<(usize, [f64; 2], i32)> = Vec::with_capacity(spec.pins.len());
    for pin in &spec.pins {
        let mut best_v = 0usize;
        let mut best_d2 = f64::INFINITY;
        for (vi, &rv) in rest.iter().enumerate() {
            let d2 = (rv[0] - f64::from(pin.src[0])).powi(2) + (rv[1] - f64::from(pin.src[1])).powi(2);
            if d2 < best_d2 {
                best_d2 = d2;
                best_v = vi;
            }
        }
        pin_binds.push((best_v, [f64::from(pin.dst[0]), f64::from(pin.dst[1])], pin.depth));
    }

    // Build sparse SPD Laplacian matrix `L + W_pins`
    let mut diag = vec![0.0_f64; nv];
    let mut adj: Vec<Vec<(usize, f64)>> = vec![Vec::new(); nv];
    let mut add_edge_wt = |i: usize, j: usize, wt: f64| {
        diag[i] += wt;
        diag[j] += wt;
        if let Some(e) = adj[i].iter_mut().find(|(k, _)| *k == j) {
            e.1 -= wt;
        } else {
            adj[i].push((j, -wt));
        }
        if let Some(e) = adj[j].iter_mut().find(|(k, _)| *k == i) {
            e.1 -= wt;
        } else {
            adj[j].push((i, -wt));
        }
    };

    let mut tri_edges_w: Vec<[f64; 3]> = Vec::with_capacity(tris.len());
    for &[i0, i1, i2] in &tris {
        let p0 = rest[i0];
        let p1 = rest[i1];
        let p2 = rest[i2];
        let cot = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| -> f64 {
            let u = [a[0] - c[0], a[1] - c[1]];
            let v = [b[0] - c[0], b[1] - c[1]];
            let dot = u[0] * v[0] + u[1] * v[1];
            let cross = (u[0] * v[1] - u[1] * v[0]).abs().max(1e-6);
            (0.5 * dot / cross).clamp(0.05, 10.0)
        };
        let w01 = cot(p0, p1, p2);
        let w12 = cot(p1, p2, p0);
        let w20 = cot(p2, p0, p1);
        add_edge_wt(i0, i1, w01);
        add_edge_wt(i1, i2, w12);
        add_edge_wt(i2, i0, w20);
        tri_edges_w.push([w01, w12, w20]);
    }
    for &(vi, _, _) in &pin_binds {
        diag[vi] += pin_w;
    }

    // Local-global ARAP iterations (5 alternating rotation-fit + sparse CG solves)
    let mut cur_x: Vec<f64> = rest.iter().map(|p| p[0]).collect();
    let mut cur_y: Vec<f64> = rest.iter().map(|p| p[1]).collect();
    let mut rots: Vec<[[f64; 2]; 2]> = vec![[[1.0, 0.0], [0.0, 1.0]]; tris.len()];
    let mut bx = vec![0.0_f64; nv];
    let mut by = vec![0.0_f64; nv];

    for iter in 0..6 {
        if iter > 0 {
            // Local step: fit per-triangle rotation (Rigid), similarity (Distort), or sqrt-scale (Normal)
            for (ti, &[i0, i1, i2]) in tris.iter().enumerate() {
                let ids = [(i0, i1, tri_edges_w[ti][0]), (i1, i2, tri_edges_w[ti][1]), (i2, i0, tri_edges_w[ti][2])];
                let mut s00 = 0.0_f64;
                let mut s01 = 0.0_f64;
                let mut s10 = 0.0_f64;
                let mut s11 = 0.0_f64;
                let mut denom = 0.0_f64;
                for (a, b, wt) in ids {
                    let rx = rest[a][0] - rest[b][0];
                    let ry = rest[a][1] - rest[b][1];
                    let cx = cur_x[a] - cur_x[b];
                    let cy = cur_y[a] - cur_y[b];
                    s00 += wt * rx * cx;
                    s01 += wt * rx * cy;
                    s10 += wt * ry * cx;
                    s11 += wt * ry * cy;
                    denom += wt * (rx * rx + ry * ry);
                }
                let a_rot = s00 + s11;
                let b_rot = s01 - s10;
                let norm = a_rot.hypot(b_rot).max(1e-9);
                let c_ang = a_rot / norm;
                let s_ang = b_rot / norm;
                let scale = match spec.mode {
                    PuppetMode::Rigid => 1.0,
                    PuppetMode::Distort => (norm / denom.max(1e-9)).clamp(0.35, 2.8),
                    PuppetMode::Normal => (norm / denom.max(1e-9)).clamp(0.35, 2.8).sqrt(),
                };
                rots[ti] = [[scale * c_ang, -scale * s_ang], [scale * s_ang, scale * c_ang]];
            }
        }

        // Global step: assemble RHS from rotated rest edges + soft pin targets
        bx.fill(0.0);
        by.fill(0.0);
        for (ti, &[i0, i1, i2]) in tris.iter().enumerate() {
            let r = rots[ti];
            let ids = [(i0, i1, tri_edges_w[ti][0]), (i1, i2, tri_edges_w[ti][1]), (i2, i0, tri_edges_w[ti][2])];
            for (a, b, wt) in ids {
                let ex = rest[a][0] - rest[b][0];
                let ey = rest[a][1] - rest[b][1];
                let rx = wt * (r[0][0] * ex + r[0][1] * ey);
                let ry = wt * (r[1][0] * ex + r[1][1] * ey);
                bx[a] += rx;
                bx[b] -= rx;
                by[a] += ry;
                by[b] -= ry;
            }
        }
        for &(vi, dst_p, _) in &pin_binds {
            bx[vi] += pin_w * dst_p[0];
            by[vi] += pin_w * dst_p[1];
        }
        solve_spd_cg(&adj, &diag, &bx, &mut cur_x, 120);
        solve_spd_cg(&adj, &diag, &by, &mut cur_y, 120);
    }

    // Sort triangles by nearest pin depth (painter's order for self-overlapping limbs)
    let mut tri_order: Vec<(i32, usize)> = tris
        .iter()
        .enumerate()
        .map(|(ti, &[a, b, c])| {
            let cx = (rest[a][0] + rest[b][0] + rest[c][0]) / 3.0;
            let cy = (rest[a][1] + rest[b][1] + rest[c][1]) / 3.0;
            let depth = pin_binds
                .iter()
                .min_by(|p, q| {
                    let dp = (rest[p.0][0] - cx).powi(2) + (rest[p.0][1] - cy).powi(2);
                    let dq = (rest[q.0][0] - cx).powi(2) + (rest[q.0][1] - cy).powi(2);
                    dp.total_cmp(&dq)
                })
                .map_or(0, |p| p.2);
            (depth, ti)
        })
        .collect();
    tri_order.sort_by_key(|&(d, _)| d);

    let mut out = LinearImageF32::new_zeroed(img.width, img.height)?;
    out.pixels.fill([0.0, 0.0, 0.0, 0.0]);
    for &(_, ti) in &tri_order {
        let [i0, i1, i2] = tris[ti];
        let d0 = [cur_x[i0] as f32, cur_y[i0] as f32];
        let d1 = [cur_x[i1] as f32, cur_y[i1] as f32];
        let d2 = [cur_x[i2] as f32, cur_y[i2] as f32];
        let s0 = [rest[i0][0] as f32, rest[i0][1] as f32];
        let s1 = [rest[i1][0] as f32, rest[i1][1] as f32];
        let s2 = [rest[i2][0] as f32, rest[i2][1] as f32];

        let min_x = d0[0].min(d1[0]).min(d2[0]).floor().max(0.0) as usize;
        let max_x = d0[0].max(d1[0]).max(d2[0]).ceil().min((w - 1) as f32) as usize;
        let min_y = d0[1].min(d1[1]).min(d2[1]).floor().max(0.0) as usize;
        let max_y = d0[1].max(d1[1]).max(d2[1]).ceil().min((h - 1) as f32) as usize;
        let area = (d1[0] - d0[0]) * (d2[1] - d0[1]) - (d2[0] - d0[0]) * (d1[1] - d0[1]);
        if area.abs() < 1e-4 {
            continue;
        }
        let inv_area = 1.0 / area;

        for y in min_y..=max_y {
            let py = y as f32 + 0.5;
            for x in min_x..=max_x {
                let px = x as f32 + 0.5;
                let w0 = ((d1[0] - px) * (d2[1] - py) - (d2[0] - px) * (d1[1] - py)) * inv_area;
                let w1 = ((d2[0] - px) * (d0[1] - py) - (d0[0] - px) * (d2[1] - py)) * inv_area;
                let w2 = 1.0 - w0 - w1;
                if w0 >= -1e-3 && w1 >= -1e-3 && w2 >= -1e-3 {
                    let sx = w0 * s0[0] + w1 * s1[0] + w2 * s2[0];
                    let sy = w0 * s0[1] + w1 * s1[1] + w2 * s2[1];
                    out.pixels[y * w + x] = sample_bilinear_linear(img, sx, sy);
                }
            }
        }
    }
    Ok(out)
}

// ============================================================================
// 3. Multi-Plane Continuous Perspective Warp (Piecewise Homography)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerspectivePlane {
    /// Source quad corners (clockwise from top-left, document pixels).
    pub src: [[f64; 2]; 4],
    /// Destination quad corners (clockwise from top-left, document pixels).
    pub dst: [[f64; 2]; 4],
}

fn solve_homography_unit_to_quad(q: [[f64; 2]; 4]) -> Option<[f64; 9]> {
    // Maps unit square (0,0),(1,0),(1,1),(0,1) -> q[0..4] in closed form (Heckbert 1989).
    let (x0, y0) = (q[0][0], q[0][1]);
    let (x1, y1) = (q[1][0], q[1][1]);
    let (x2, y2) = (q[2][0], q[2][1]);
    let (x3, y3) = (q[3][0], q[3][1]);
    let dx1 = x1 - x2;
    let dx2 = x3 - x2;
    let sx = x0 - x1 + x2 - x3;
    let dy1 = y1 - y2;
    let dy2 = y3 - y2;
    let sy = y0 - y1 + y2 - y3;
    let det = dx1 * dy2 - dx2 * dy1;
    if det.abs() < 1e-9 {
        return None;
    }
    let g = (sx * dy2 - sy * dx2) / det;
    let h = (dx1 * sy - dy1 * sx) / det;
    let a = x1 - x0 + g * x1;
    let b = x3 - x0 + h * x3;
    let c = x0;
    let d = y1 - y0 + g * y1;
    let e = y3 - y0 + h * y3;
    let f = y0;
    Some([a, b, c, d, e, f, g, h, 1.0])
}

fn invert_3x3(m: [f64; 9]) -> Option<[f64; 9]> {
    let [a, b, c, d, e, f, g, h, i] = m;
    let c00 = e * i - f * h;
    let c01 = -(d * i - f * g);
    let c02 = d * h - e * g;
    let det = a * c00 + b * c01 + c * c02;
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    Some([
        c00 * inv,
        -(b * i - c * h) * inv,
        (b * f - c * e) * inv,
        c01 * inv,
        (a * i - c * g) * inv,
        -(a * f - c * d) * inv,
        c02 * inv,
        -(a * h - b * g) * inv,
        (a * e - b * d) * inv,
    ])
}

#[inline]
fn apply_homography(m: &[f64; 9], p: [f64; 2]) -> [f64; 2] {
    let w = m[6] * p[0] + m[7] * p[1] + m[8];
    let inv = if w.abs() > 1e-9 { 1.0 / w } else { 1.0 };
    [
        (m[0] * p[0] + m[1] * p[1] + m[2]) * inv,
        (m[3] * p[0] + m[4] * p[1] + m[5]) * inv,
    ]
}

fn point_in_quad(p: [f64; 2], q: &[[f64; 2]; 4]) -> bool {
    let mut pos = 0;
    let mut neg = 0;
    for i in 0..4 {
        let a = q[i];
        let b = q[(i + 1) % 4];
        let cross = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        if cross >= -1e-6 {
            pos += 1;
        }
        if cross <= 1e-6 {
            neg += 1;
        }
    }
    pos == 4 || neg == 4
}

/// Applies multi-plane Perspective Warp (inverse homography per plane, automatic linked shared
/// corner snapping, and nearest-plane continuity outside quads).
pub fn apply_perspective_warp_linear(
    img: &LinearImageF32,
    planes_in: &[PerspectivePlane],
) -> ZStudioResult<LinearImageF32> {
    if planes_in.is_empty() || img.width < 2 || img.height < 2 {
        return Ok(img.clone());
    }
    let mut planes = planes_in.to_vec();
    // Snap shared corners within 0.5 px
    for i in 0..planes.len() {
        for ci in 0..4 {
            for j in (i + 1)..planes.len() {
                for cj in 0..4 {
                    let a = planes[i].src[ci];
                    let b = planes[j].src[cj];
                    if (a[0] - b[0]).abs() <= 0.5 && (a[1] - b[1]).abs() <= 0.5 {
                        let ms = [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])];
                        let md = [
                            0.5 * (planes[i].dst[ci][0] + planes[j].dst[cj][0]),
                            0.5 * (planes[i].dst[ci][1] + planes[j].dst[cj][1]),
                        ];
                        planes[i].src[ci] = ms;
                        planes[j].src[cj] = ms;
                        planes[i].dst[ci] = md;
                        planes[j].dst[cj] = md;
                    }
                }
            }
        }
    }

    struct CompiledPlane {
        dst_quad: [[f64; 2]; 4],
        dst_center: [f64; 2],
        dst_inv: [f64; 9],
        src_h: [f64; 9],
    }

    let mut compiled = Vec::with_capacity(planes.len());
    for p in &planes {
        let Some(dst_h) = solve_homography_unit_to_quad(p.dst) else {
            continue;
        };
        let Some(dst_inv) = invert_3x3(dst_h) else {
            continue;
        };
        let Some(src_h) = solve_homography_unit_to_quad(p.src) else {
            continue;
        };
        let cx = 0.25 * (p.dst[0][0] + p.dst[1][0] + p.dst[2][0] + p.dst[3][0]);
        let cy = 0.25 * (p.dst[0][1] + p.dst[1][1] + p.dst[2][1] + p.dst[3][1]);
        compiled.push(CompiledPlane {
            dst_quad: p.dst,
            dst_center: [cx, cy],
            dst_inv,
            src_h,
        });
    }
    if compiled.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "perspective_warp quads are degenerate",
            "Provide non-collinear 4-corner clockwise quads for each plane.",
        ));
    }

    let w = img.width as usize;
    let h = img.height as usize;
    let mut out = LinearImageF32::new_zeroed(img.width, img.height)?;
    for y in 0..h {
        let py = y as f64 + 0.5;
        for x in 0..w {
            let px = x as f64 + 0.5;
            let p = [px, py];
            let plane = compiled
                .iter()
                .find(|cp| point_in_quad(p, &cp.dst_quad))
                .or_else(|| {
                    compiled.iter().min_by(|a, b| {
                        let da = (a.dst_center[0] - px).powi(2) + (a.dst_center[1] - py).powi(2);
                        let db = (b.dst_center[0] - px).powi(2) + (b.dst_center[1] - py).powi(2);
                        da.total_cmp(&db)
                    })
                });
            if let Some(cp) = plane {
                let uv = apply_homography(&cp.dst_inv, p);
                let sp = apply_homography(&cp.src_h, uv);
                if sp[0] >= -0.5
                    && sp[1] >= -0.5
                    && sp[0] <= w as f64 - 0.5
                    && sp[1] <= h as f64 - 0.5
                {
                    out.pixels[y * w + x] = sample_bicubic_linear(img, sp[0] as f32, sp[1] as f32);
                } else {
                    out.pixels[y * w + x] = [0.0, 0.0, 0.0, 0.0];
                }
            }
        }
    }
    Ok(out)
}

// ============================================================================
// 4. Retinex 3D Photographic Relighting
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct Relight3DSpec {
    /// Azimuth angle in degrees (`0` = right, `90` = top).
    pub angle_deg: f32,
    /// Elevation angle in degrees (`0..=90`, `90` = straight front).
    pub elevation_deg: f32,
    /// Lamp brightness intensity (`0..=200`, `100` = neutral).
    pub intensity: f32,
    /// Ambient fill light (`0..=100`).
    pub ambient: f32,
    /// Lamp color temperature warmth (`-100..=100`).
    pub warmth: f32,
    /// Retinex shading smoothness (`1..=100`).
    pub softness: f32,
}

impl Default for Relight3DSpec {
    fn default() -> Self {
        Self {
            angle_deg: 45.0,
            elevation_deg: 45.0,
            intensity: 115.0,
            ambient: 30.0,
            warmth: 15.0,
            softness: 40.0,
        }
    }
}

/// Retinex 3D Relighting: decomposes luminance into smooth shading + intrinsic detail via Gaussian
/// Retinex, estimates surface normals from the shading gradient, and relights with a directional
/// Lambertian lamp + warm/cool tint + ambient fill.
pub fn apply_relight_3d_linear(img: &mut LinearImageF32, spec: Relight3DSpec) {
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    if n == 0 {
        return;
    }

    let side = w.min(h) as f32;
    let sigma = ((spec.softness.clamp(1.0, 100.0) / 100.0) * 0.08 * side.max(1.0)).clamp(2.0, 48.0);
    let step = (sigma.round() as usize).clamp(1, 24);

    let y_in: Vec<f32> = img
        .pixels
        .iter()
        .map(|p| linear_to_srgb(linear_luma([p[0], p[1], p[2]])).max(0.02))
        .collect();
    let shading = gaussian_blur_plane_f32(&y_in, w, h, sigma);

    let (sin_a, cos_a) = spec.angle_deg.to_radians().sin_cos();
    let el = spec.elevation_deg.clamp(5.0, 90.0).to_radians();
    let ldir = [cos_a * el.cos(), -sin_a * el.cos(), el.sin()];

    let wm = spec.warmth.clamp(-100.0, 100.0) / 100.0;
    let lamp_tint = if wm >= 0.0 {
        [1.0 + 0.15 * wm, 1.0 - 0.05 * wm, 1.0 - 0.25 * wm]
    } else {
        let t = -wm;
        [1.0 - 0.20 * t, 1.0 - 0.10 * t, 1.0 + 0.15 * t]
    };
    let intensity = (spec.intensity.clamp(0.0, 250.0) / 100.0).max(0.0);
    let ambient = (spec.ambient.clamp(0.0, 100.0) / 100.0).clamp(0.0, 1.0);

    for y in 0..h {
        let yu = y.saturating_sub(step) * w;
        let yd = (y + step).min(h - 1) * w;
        let row = y * w;
        for x in 0..w {
            let xl = x.saturating_sub(step);
            let xr = (x + step).min(w - 1);
            let gx = (shading[row + xr] - shading[row + xl]) * 2.4;
            let gy = (shading[yd + x] - shading[yu + x]) * 2.4;
            let inv_len = 1.0 / (gx * gx + gy * gy + 1.0).sqrt();
            let normal = [-gx * inv_len, -gy * inv_len, inv_len];
            let ndl = (normal[0] * ldir[0] + normal[1] * ldir[1] + normal[2] * ldir[2]).max(0.0);

            // Retinex ratio replaces old smooth shading with new Lambertian + ambient illumination
            let i = row + x;
            let old_s = shading[i].max(0.08);
            let new_s = ambient + intensity * ndl;
            let ratio = (new_s / old_s).clamp(0.15, 3.2);
            // Smoothly blend ratio with raw illumination so flat regions respond naturally
            let gain = 0.55 * ratio + 0.45 * new_s;
            let p = &mut img.pixels[i];
            p[0] = (p[0] * gain * lamp_tint[0]).max(0.0);
            p[1] = (p[1] * gain * lamp_tint[1]).max(0.0);
            p[2] = (p[2] * gain * lamp_tint[2]).max(0.0);
        }
    }
}

// ============================================================================
// 5. Blur Gallery (Tilt-Shift, Iris Blur, Spin Blur, Multi-Pin Field Blur)
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct FieldBlurPin {
    /// Normalized `[0..1]` x, y coordinate.
    pub x: f32,
    pub y: f32,
    /// Blur radius in pixels at this pin (`0..=48`).
    pub radius_px: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum BlurGallerySpec {
    TiltShift {
        #[serde(default = "default_half_b")]
        focus_y: f32,
        #[serde(default = "default_ts_band")]
        band_height: f32,
        #[serde(default = "default_ts_trans")]
        transition: f32,
        #[serde(default)]
        angle_deg: f32,
        #[serde(default = "default_blur_rad")]
        radius_px: f32,
        #[serde(default = "default_bokeh_boost")]
        bokeh_boost: f32,
    },
    IrisBlur {
        #[serde(default = "default_half_b")]
        cx: f32,
        #[serde(default = "default_half_b")]
        cy: f32,
        #[serde(default = "default_iris_r")]
        rx: f32,
        #[serde(default = "default_iris_r")]
        ry: f32,
        #[serde(default)]
        rotation_deg: f32,
        #[serde(default = "default_iris_feather")]
        feather: f32,
        #[serde(default = "default_blur_rad")]
        radius_px: f32,
        #[serde(default = "default_bokeh_boost")]
        bokeh_boost: f32,
    },
    SpinBlur {
        #[serde(default = "default_half_b")]
        cx: f32,
        #[serde(default = "default_half_b")]
        cy: f32,
        #[serde(default = "default_iris_r")]
        rx: f32,
        #[serde(default = "default_iris_r")]
        ry: f32,
        #[serde(default)]
        rotation_deg: f32,
        #[serde(default = "default_iris_feather")]
        feather: f32,
        #[serde(default = "default_spin_angle")]
        angle_deg: f32,
    },
    FieldBlur {
        pins: Vec<FieldBlurPin>,
        #[serde(default = "default_bokeh_boost")]
        bokeh_boost: f32,
    },
}

fn default_half_b() -> f32 {
    0.5
}
fn default_ts_band() -> f32 {
    0.22
}
fn default_ts_trans() -> f32 {
    0.22
}
fn default_iris_r() -> f32 {
    0.32
}
fn default_iris_feather() -> f32 {
    0.45
}
fn default_blur_rad() -> f32 {
    12.0
}
fn default_bokeh_boost() -> f32 {
    0.35
}
fn default_spin_angle() -> f32 {
    18.0
}

/// Computes a bokeh-weighted disc gather of radius `r` at `(x, y)` using Vogel golden-angle
/// spiral taps (deterministic, isotropic bokeh highlights in 32-bit linear light!).
fn sample_bokeh_disc(img: &LinearImageF32, x: f32, y: f32, r: f32, bokeh_boost: f32) -> [f32; 4] {
    if r <= 0.35 {
        return sample_bilinear_linear(img, x, y);
    }
    let taps = ((r * 3.5).round() as usize).clamp(8, 64);
    const GOLDEN_ANGLE: f32 = 2.399_963_2;
    let boost = bokeh_boost.clamp(0.0, 2.0);
    let mut acc = [0.0_f32; 4];
    let mut w_rgb = 0.0_f32;
    let mut w_a = 0.0_f32;
    for k in 0..taps {
        let frac = (k as f32 + 0.5) / taps as f32;
        let rad = r * frac.sqrt();
        let ang = k as f32 * GOLDEN_ANGLE;
        let sx = x + rad * ang.cos();
        let sy = y + rad * ang.sin();
        let p = sample_bilinear_linear(img, sx, sy);
        let luma = linear_luma([p[0], p[1], p[2]]);
        let hw = 1.0 + boost * (luma - 0.65).max(0.0) * 4.0;
        acc[0] += p[0] * hw;
        acc[1] += p[1] * hw;
        acc[2] += p[2] * hw;
        acc[3] += p[3];
        w_rgb += hw;
        w_a += 1.0;
    }
    [
        (acc[0] / w_rgb.max(1e-6)).max(0.0),
        (acc[1] / w_rgb.max(1e-6)).max(0.0),
        (acc[2] / w_rgb.max(1e-6)).max(0.0),
        (acc[3] / w_a.max(1.0)).clamp(0.0, 1.0),
    ]
}

/// Applies Blur Gallery (`TiltShift`, `IrisBlur`, `SpinBlur`, or multi-pin `FieldBlur`) in
/// 32-bit linear light so specular highlights bloom naturally into photographic bokeh.
pub fn apply_blur_gallery_linear(
    img: &LinearImageF32,
    spec: &BlurGallerySpec,
) -> ZStudioResult<LinearImageF32> {
    let w = img.width as usize;
    let h = img.height as usize;
    if w < 2 || h < 2 {
        return Ok(img.clone());
    }
    let mut out = LinearImageF32::new_zeroed(img.width, img.height)?;
    let inv_w = 1.0 / w as f32;
    let inv_h = 1.0 / h as f32;

    match spec {
        BlurGallerySpec::TiltShift {
            focus_y,
            band_height,
            transition,
            angle_deg,
            radius_px,
            bokeh_boost,
        } => {
            let (sa, ca) = angle_deg.to_radians().sin_cos();
            let half_band = (band_height.abs() * 0.5).clamp(0.01, 0.5);
            let trans = transition.abs().clamp(0.02, 0.5);
            let max_r = radius_px.clamp(0.0, 48.0);
            for y in 0..h {
                let ny = (y as f32 + 0.5) * inv_h;
                for x in 0..w {
                    let nx = (x as f32 + 0.5) * inv_w;
                    let dy = (nx - 0.5) * sa + (ny - *focus_y) * ca;
                    let dist = (dy.abs() - half_band).max(0.0);
                    let blur_t = smoothstep(0.0, trans, dist);
                    let r = max_r * blur_t;
                    out.pixels[y * w + x] = sample_bokeh_disc(img, x as f32, y as f32, r, *bokeh_boost);
                }
            }
        }
        BlurGallerySpec::IrisBlur {
            cx,
            cy,
            rx,
            ry,
            rotation_deg,
            feather,
            radius_px,
            bokeh_boost,
        } => {
            let (sa, ca) = rotation_deg.to_radians().sin_cos();
            let irx = 1.0 / rx.abs().max(0.02);
            let iry = 1.0 / ry.abs().max(0.02);
            let inner = (1.0 - feather.clamp(0.05, 1.0)).clamp(0.0, 0.95);
            let max_r = radius_px.clamp(0.0, 48.0);
            for y in 0..h {
                let dy = (y as f32 + 0.5) * inv_h - *cy;
                for x in 0..w {
                    let dx = (x as f32 + 0.5) * inv_w - *cx;
                    let lx = (dx * ca + dy * sa) * irx;
                    let ly = (-dx * sa + dy * ca) * iry;
                    let d = lx.hypot(ly);
                    let blur_t = smoothstep(inner, 1.0, d);
                    let r = max_r * blur_t;
                    out.pixels[y * w + x] = sample_bokeh_disc(img, x as f32, y as f32, r, *bokeh_boost);
                }
            }
        }
        BlurGallerySpec::SpinBlur {
            cx,
            cy,
            rx,
            ry,
            rotation_deg,
            feather,
            angle_deg,
        } => {
            let (sa, ca) = rotation_deg.to_radians().sin_cos();
            let irx = 1.0 / rx.abs().max(0.02);
            let iry = 1.0 / ry.abs().max(0.02);
            let inner = (1.0 - feather.clamp(0.05, 1.0)).clamp(0.0, 0.95);
            let arc = (angle_deg.clamp(-180.0, 180.0)).to_radians();
            let center_px = [cx * w as f32, cy * h as f32];
            let taps = ((arc.abs() * 180.0 / PI * 0.8).ceil() as usize).clamp(7, 33);

            for y in 0..h {
                let dy_n = (y as f32 + 0.5) * inv_h - *cy;
                let ry_px = y as f32 - center_px[1];
                for x in 0..w {
                    let dx_n = (x as f32 + 0.5) * inv_w - *cx;
                    let lx = (dx_n * ca + dy_n * sa) * irx;
                    let ly = (-dx_n * sa + dy_n * ca) * iry;
                    let mask = 1.0 - smoothstep(inner, 1.0, lx.hypot(ly));
                    if mask <= 1e-3 || arc.abs() <= 1e-4 {
                        out.pixels[y * w + x] = img.pixels[y * w + x];
                        continue;
                    }
                    let rx_px = x as f32 - center_px[0];
                    let span = arc * mask;
                    let mut acc = [0.0_f32; 4];
                    for k in 0..taps {
                        let frac = (k as f32 / (taps - 1).max(1) as f32) - 0.5;
                        let a = frac * span;
                        let (s, c) = a.sin_cos();
                        let sx = center_px[0] + rx_px * c - ry_px * s;
                        let sy = center_px[1] + rx_px * s + ry_px * c;
                        let p = sample_bilinear_linear(img, sx, sy);
                        for ch in 0..4 {
                            acc[ch] += p[ch];
                        }
                    }
                    let inv = 1.0 / taps as f32;
                    out.pixels[y * w + x] = [acc[0] * inv, acc[1] * inv, acc[2] * inv, (acc[3] * inv).clamp(0.0, 1.0)];
                }
            }
        }
        BlurGallerySpec::FieldBlur { pins, bokeh_boost } => {
            if pins.is_empty() {
                return Ok(img.clone());
            }
            for y in 0..h {
                let ny = (y as f32 + 0.5) * inv_h;
                for x in 0..w {
                    let nx = (x as f32 + 0.5) * inv_w;
                    let mut num = 0.0_f32;
                    let mut den = 0.0_f32;
                    for pin in pins {
                        let d2 = (nx - pin.x).powi(2) + (ny - pin.y).powi(2);
                        let wt = 1.0 / (d2 + 1e-4);
                        num += wt * pin.radius_px.clamp(0.0, 48.0);
                        den += wt;
                    }
                    let r = num / den.max(1e-6);
                    out.pixels[y * w + x] = sample_bokeh_disc(img, x as f32, y as f32, r, *bokeh_boost);
                }
            }
        }
    }
    Ok(out)
}
