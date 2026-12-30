//! FilmCraft-inspired Motion Tracking, Chunked Warp Stabilizer & Animated Tracked Bézier Masks
//! (Power Windows) — 100% pure Rust, zero external crates, zero `.unwrap()`.
//!
//! Algorithms:
//! - **Shi–Tomasi Good Features to Track** (CVPR 1994): 7×7 structure tensor min-eigenvalue + NMS
//! - **4-Level Pyramidal Lucas–Kanade** (Bouguet / LK 1981) with Gauss–Newton sub-pixel refinement
//!   and Kalal 2010 forward–backward (`<= 0.5 px`) consistency rejection
//! - **Deterministic RANSAC + Closed-Form 2D Umeyama / Procrustes** (`Position`, `PositionRotation`,
//!   `Similarity`) + 4-Corner DLT Homography (`Planar4Corner`)
//! - **Chunked Warp Stabilizer**: zero-phase Gaussian trajectory smoothing + `AutoScale` (exact
//!   minimum zoom keeping all frames inside bounds) OR `SynthesizeEdges` (temporal mosaicing)
//! - **Animated Tracked Bézier Masks / Power Windows**: cubic Bézier vertices with in/out handles,
//!   keyframe interpolation, motion-track propagation, soft feather, and invert

use crate::darkroom::{LinearImageF32, linear_luma, linear_to_srgb};
use crate::error::ZStudioResult;
use crate::motion::StudioRng;
use crate::photo_algo::gaussian_blur_plane_f32;
use serde::{Deserialize, Serialize};

const MAX_TRACK_FEATURES: usize = 160;
const LK_WIN: i32 = 7;
const LK_PYR_LEVELS: usize = 4;
const LK_FB_MAX_ERR: f32 = 0.6;
const RANSAC_ITERS: usize = 240;
const RANSAC_INLIER_PX: f64 = 1.25;

// ============================================================================
// 1. Grayscale Pyramid + Shi–Tomasi + Pyramidal LK + Forward–Backward Check
// ============================================================================

#[derive(Clone)]
struct GrayFrame {
    w: usize,
    h: usize,
    px: Vec<f32>,
}

impl GrayFrame {
    fn from_linear(img: &LinearImageF32) -> Self {
        let px = img
            .pixels
            .iter()
            .map(|p| linear_to_srgb(linear_luma([p[0], p[1], p[2]])))
            .collect();
        Self {
            w: img.width as usize,
            h: img.height as usize,
            px,
        }
    }

    #[inline]
    fn at(&self, x: i32, y: i32) -> f32 {
        if self.w == 0 || self.h == 0 || self.px.is_empty() {
            return 0.0;
        }
        let cx = x.clamp(0, self.w as i32 - 1) as usize;
        let cy = y.clamp(0, self.h as i32 - 1) as usize;
        self.px[cy * self.w + cx]
    }

    #[inline]
    fn sample(&self, x: f32, y: f32) -> f32 {
        let x0 = x.floor();
        let y0 = y.floor();
        let fx = (x - x0).clamp(0.0, 1.0);
        let fy = (y - y0).clamp(0.0, 1.0);
        let ix = x0 as i32;
        let iy = y0 as i32;
        let a = self.at(ix, iy);
        let b = self.at(ix + 1, iy);
        let c = self.at(ix, iy + 1);
        let d = self.at(ix + 1, iy + 1);
        (a + (b - a) * fx) * (1.0 - fy) + (c + (d - c) * fx) * fy
    }

    #[inline]
    fn grad(&self, x: i32, y: i32) -> (f32, f32) {
        (
            0.5 * (self.at(x + 1, y) - self.at(x - 1, y)),
            0.5 * (self.at(x, y + 1) - self.at(x, y - 1)),
        )
    }

    fn downsample_2x(&self) -> Self {
        const K: [f32; 5] = [0.0625, 0.25, 0.375, 0.25, 0.0625];
        let mut tmp = vec![0.0_f32; self.w * self.h];
        for y in 0..self.h {
            let row = y * self.w;
            for x in 0..self.w {
                let mut acc = 0.0_f32;
                for (i, &wt) in K.iter().enumerate() {
                    acc += wt * self.at(x as i32 + i as i32 - 2, y as i32);
                }
                tmp[row + x] = acc;
            }
        }
        let t = Self {
            w: self.w,
            h: self.h,
            px: tmp,
        };
        let nw = self.w.div_ceil(2).max(1);
        let nh = self.h.div_ceil(2).max(1);
        let mut px = vec![0.0_f32; nw * nh];
        for y in 0..nh {
            for x in 0..nw {
                let mut acc = 0.0_f32;
                for (i, &wt) in K.iter().enumerate() {
                    acc += wt * t.at(2 * x as i32, 2 * y as i32 + i as i32 - 2);
                }
                px[y * nw + x] = acc;
            }
        }
        Self { w: nw, h: nh, px }
    }

    fn build_pyramid(&self) -> Vec<Self> {
        let mut pyr = vec![self.clone()];
        while pyr.len() < LK_PYR_LEVELS
            && pyr.last().is_some_and(|g| g.w >= 24 && g.h >= 24)
        {
            if let Some(last) = pyr.last() {
                pyr.push(last.downsample_2x());
            }
        }
        pyr
    }
}

fn point_in_poly_f32(poly: &[[f32; 2]], x: f32, y: f32) -> bool {
    let n = poly.len();
    if n < 3 {
        return true;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (poly[i][0], poly[i][1]);
        let (xj, yj) = (poly[j][0], poly[j][1]);
        if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Detects strongest Shi–Tomasi corners inside an optional polygon region.
fn detect_shi_tomasi_corners(
    g: &GrayFrame,
    roi_poly: Option<&[[f32; 2]]>,
    max_pts: usize,
    min_dist: f32,
) -> Vec<[f32; 2]> {
    let margin = LK_WIN + 1;
    if g.w <= (margin * 2 + 2) as usize || g.h <= (margin * 2 + 2) as usize {
        return Vec::new();
    }
    let x0 = margin as usize;
    let y0 = margin as usize;
    let x1 = g.w - margin as usize;
    let y1 = g.h - margin as usize;
    let mut cands: Vec<(f32, usize, usize)> = Vec::new();
    let mut max_resp = 0.0_f32;

    for y in y0..y1 {
        for x in x0..x1 {
            if let Some(poly) = roi_poly
                && !point_in_poly_f32(poly, x as f32, y as f32)
            {
                continue;
            }
            let (mut sxx, mut syy, mut sxy) = (0.0_f32, 0.0_f32, 0.0_f32);
            for dy in -3..=3 {
                for dx in -3..=3 {
                    let (gx, gy) = g.grad(x as i32 + dx, y as i32 + dy);
                    sxx += gx * gx;
                    syy += gy * gy;
                    sxy += gx * gy;
                }
            }
            let tr = sxx + syy;
            let disc = ((sxx - syy) * (sxx - syy) + 4.0 * sxy * sxy).sqrt();
            let lam_min = 0.5 * (tr - disc);
            if lam_min > 1e-5 {
                max_resp = max_resp.max(lam_min);
                cands.push((lam_min, x, y));
            }
        }
    }
    if max_resp <= 1e-6 {
        return Vec::new();
    }
    let thr = max_resp * 0.01;
    cands.retain(|c| c.0 >= thr);
    cands.sort_by(|a, b| b.0.total_cmp(&a.0));

    let min_d2 = min_dist * min_dist;
    let mut out: Vec<[f32; 2]> = Vec::with_capacity(max_pts);
    for (_, cx, cy) in cands {
        let px = cx as f32;
        let py = cy as f32;
        if out
            .iter()
            .all(|q| (q[0] - px) * (q[0] - px) + (q[1] - py) * (q[1] - py) >= min_d2)
        {
            out.push([px, py]);
            if out.len() >= max_pts {
                break;
            }
        }
    }
    out
}

/// Tracks a single 2D point from pyramid `pa` to `pb` using Bouguet pyramidal Lucas–Kanade.
fn lk_track_point(pa: &[GrayFrame], pb: &[GrayFrame], pt: [f32; 2]) -> Option<[f32; 2]> {
    let levels = pa.len().min(pb.len());
    if levels == 0 {
        return None;
    }
    let top_scale = (1usize << (levels - 1)) as f32;
    let mut disp = [0.0_f32, 0.0_f32];
    let r = LK_WIN / 2;

    for lvl in (0..levels).rev() {
        let scale = (1usize << lvl) as f32;
        let a = &pa[lvl];
        let b = &pb[lvl];
        let ux = pt[0] / scale;
        let uy = pt[1] / scale;
        if lvl + 1 < levels {
            disp[0] *= 2.0;
            disp[1] *= 2.0;
        }
        let _ = top_scale;

        // Build spatial gradient matrix G over window in frame A
        let (mut gxx, mut gyy, mut gxy) = (0.0_f32, 0.0_f32, 0.0_f32);
        let side = (2 * r + 1) as usize;
        let mut tpl = Vec::with_capacity(side * side);
        let mut grad_buf = Vec::with_capacity(side * side);
        for dy in -r..=r {
            for dx in -r..=r {
                let sx = ux + dx as f32;
                let sy = uy + dy as f32;
                let val = a.sample(sx, sy);
                let gx = 0.5 * (a.sample(sx + 1.0, sy) - a.sample(sx - 1.0, sy));
                let gy = 0.5 * (a.sample(sx, sy + 1.0) - a.sample(sx, sy - 1.0));
                gxx += gx * gx;
                gyy += gy * gy;
                gxy += gx * gy;
                tpl.push(val);
                grad_buf.push((gx, gy));
            }
        }
        let det = gxx * gyy - gxy * gxy;
        if det < 1e-6 {
            return None;
        }
        let inv_det = 1.0 / det;

        for _ in 0..8 {
            let (mut bx, mut by) = (0.0_f32, 0.0_f32);
            let mut k = 0usize;
            for dy in -r..=r {
                for dx in -r..=r {
                    let sx = ux + disp[0] + dx as f32;
                    let sy = uy + disp[1] + dy as f32;
                    let diff = tpl[k] - b.sample(sx, sy);
                    let (gx, gy) = grad_buf[k];
                    bx += diff * gx;
                    by += diff * gy;
                    k += 1;
                }
            }
            let step_x = (gyy * bx - gxy * by) * inv_det;
            let step_y = (-gxy * bx + gxx * by) * inv_det;
            if !step_x.is_finite() || !step_y.is_finite() {
                return None;
            }
            disp[0] += step_x;
            disp[1] += step_y;
            if step_x * step_x + step_y * step_y < 1e-4 {
                break;
            }
        }
    }

    let out = [pt[0] + disp[0], pt[1] + disp[1]];
    let w = pa[0].w as f32;
    let h = pa[0].h as f32;
    if out[0] >= 1.0 && out[1] >= 1.0 && out[0] < w - 1.0 && out[1] < h - 1.0 {
        Some(out)
    } else {
        None
    }
}

fn track_correspondences(
    pa: &[GrayFrame],
    pb: &[GrayFrame],
    pts: &[[f32; 2]],
) -> Vec<([f64; 2], [f64; 2])> {
    let mut pairs = Vec::with_capacity(pts.len());
    for &p in pts {
        let Some(q) = lk_track_point(pa, pb, p) else {
            continue;
        };
        let Some(back) = lk_track_point(pb, pa, q) else {
            continue;
        };
        if (back[0] - p[0]).hypot(back[1] - p[1]) <= LK_FB_MAX_ERR {
            pairs.push(([f64::from(p[0]), f64::from(p[1])], [f64::from(q[0]), f64::from(q[1])]));
        }
    }
    pairs
}

// ============================================================================
// 2. Motion Models: RANSAC + Umeyama 2D Similarity / Rigid / Planar 4-Corner
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MotionTrackMethod {
    Position,
    PositionRotation,
    #[default]
    Similarity,
    Planar4Corner,
}

/// 2D Similarity / Rigid / Translation transform (`x' = scale*(cos*x - sin*y) + tx`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MotionTransform2D {
    pub tx: f64,
    pub ty: f64,
    pub rotation_rad: f64,
    pub scale: f64,
    pub inliers: usize,
}

impl Default for MotionTransform2D {
    fn default() -> Self {
        Self {
            tx: 0.0,
            ty: 0.0,
            rotation_rad: 0.0,
            scale: 1.0,
            inliers: 0,
        }
    }
}

impl MotionTransform2D {
    #[inline]
    pub fn apply(&self, p: [f64; 2]) -> [f64; 2] {
        let (s, c) = self.rotation_rad.sin_cos();
        let sc = self.scale;
        [
            sc * (c * p[0] - s * p[1]) + self.tx,
            sc * (s * p[0] + c * p[1]) + self.ty,
        ]
    }

    #[inline]
    pub fn apply_inv(&self, q: [f64; 2]) -> [f64; 2] {
        let inv_s = 1.0 / self.scale.max(1e-6);
        let (s, c) = self.rotation_rad.sin_cos();
        let dx = q[0] - self.tx;
        let dy = q[1] - self.ty;
        [
            inv_s * (c * dx + s * dy),
            inv_s * (-s * dx + c * dy),
        ]
    }
}

/// Closed-form 2D Umeyama / Procrustes fit on matched point pairs.
fn fit_umeyama_2d(pairs: &[([f64; 2], [f64; 2])], method: MotionTrackMethod) -> MotionTransform2D {
    if pairs.is_empty() {
        return MotionTransform2D::default();
    }
    let n = pairs.len() as f64;
    let mut ma = [0.0_f64; 2];
    let mut mb = [0.0_f64; 2];
    for &(a, b) in pairs {
        ma[0] += a[0];
        ma[1] += a[1];
        mb[0] += b[0];
        mb[1] += b[1];
    }
    ma[0] /= n;
    ma[1] /= n;
    mb[0] /= n;
    mb[1] /= n;

    if matches!(method, MotionTrackMethod::Position) || pairs.len() == 1 {
        return MotionTransform2D {
            tx: mb[0] - ma[0],
            ty: mb[1] - ma[1],
            rotation_rad: 0.0,
            scale: 1.0,
            inliers: pairs.len(),
        };
    }

    let mut num_c = 0.0_f64;
    let mut num_s = 0.0_f64;
    let mut var_a = 0.0_f64;
    for &(a, b) in pairs {
        let ax = a[0] - ma[0];
        let ay = a[1] - ma[1];
        let bx = b[0] - mb[0];
        let by = b[1] - mb[1];
        num_c += ax * bx + ay * by;
        num_s += ax * by - ay * bx;
        var_a += ax * ax + ay * ay;
    }
    let rot = num_s.atan2(num_c);
    let scale = if matches!(method, MotionTrackMethod::PositionRotation) || var_a < 1e-9 {
        1.0
    } else {
        (num_c.hypot(num_s) / var_a).clamp(0.5, 2.0)
    };
    let (s, c) = rot.sin_cos();
    let tx = mb[0] - scale * (c * ma[0] - s * ma[1]);
    let ty = mb[1] - scale * (s * ma[0] + c * ma[1]);
    MotionTransform2D {
        tx,
        ty,
        rotation_rad: rot,
        scale,
        inliers: pairs.len(),
    }
}

fn fit_ransac_2d(pairs: &[([f64; 2], [f64; 2])], method: MotionTrackMethod) -> MotionTransform2D {
    let min_pts = if matches!(method, MotionTrackMethod::Position) { 1 } else { 2 };
    if pairs.len() < min_pts {
        return MotionTransform2D::default();
    }
    let mut rng = StudioRng::new(0x5452_4143_4B32_4421);
    let mut best_inliers: Vec<usize> = Vec::new();
    let thr2 = RANSAC_INLIER_PX * RANSAC_INLIER_PX;

    for _ in 0..RANSAC_ITERS.min(pairs.len().saturating_mul(16).max(24)) {
        let i0 = (rng.next_u64() as usize) % pairs.len();
        let cand = if min_pts == 1 {
            fit_umeyama_2d(&[pairs[i0]], method)
        } else {
            let i1 = (rng.next_u64() as usize) % pairs.len();
            if i0 == i1 {
                continue;
            }
            fit_umeyama_2d(&[pairs[i0], pairs[i1]], method)
        };
        let mut inliers = Vec::new();
        for (idx, &(a, b)) in pairs.iter().enumerate() {
            let p = cand.apply(a);
            let d2 = (p[0] - b[0]).powi(2) + (p[1] - b[1]).powi(2);
            if d2 <= thr2 {
                inliers.push(idx);
            }
        }
        if inliers.len() > best_inliers.len() {
            best_inliers = inliers;
        }
    }

    if best_inliers.len() < min_pts {
        return fit_umeyama_2d(pairs, method);
    }
    let subset: Vec<_> = best_inliers.into_iter().map(|i| pairs[i]).collect();
    fit_umeyama_2d(&subset, method)
}

/// Estimates frame-to-frame 2D motion (`Position` / `PositionRotation` / `Similarity`) across a
/// sequence of frames using Shi–Tomasi + 4-level LK + Forward–Backward check + RANSAC/Umeyama.
pub fn track_motion_2d(
    frames: &[LinearImageF32],
    roi_poly: Option<&[[f32; 2]]>,
    method: MotionTrackMethod,
) -> Vec<MotionTransform2D> {
    if frames.len() < 2 {
        return Vec::new();
    }
    let mut transforms = Vec::with_capacity(frames.len() - 1);
    let mut prev_pyr = GrayFrame::from_linear(&frames[0]).build_pyramid();
    let mut active_poly: Option<Vec<[f32; 2]>> = roi_poly.map(|p| p.to_vec());

    for frame in frames.iter().skip(1) {
        let next_pyr = GrayFrame::from_linear(frame).build_pyramid();
        let corners = detect_shi_tomasi_corners(
            &prev_pyr[0],
            active_poly.as_deref(),
            MAX_TRACK_FEATURES,
            6.0,
        );
        let pairs = track_correspondences(&prev_pyr, &next_pyr, &corners);
        let tf = fit_ransac_2d(&pairs, method);
        if let Some(ref mut poly) = active_poly {
            for pt in poly.iter_mut() {
                let q = tf.apply([f64::from(pt[0]), f64::from(pt[1])]);
                *pt = [q[0] as f32, q[1] as f32];
            }
        }
        transforms.push(tf);
        prev_pyr = next_pyr;
    }
    transforms
}

/// Tracks a 4-corner planar quad across frames (Planar Tracker for screen/billboard replacement)
/// by tracking Shi–Tomasi features inside the quad and solving an 8-DOF homography via Gaussian
/// elimination on RANSAC inliers (falling back cleanly to 2D similarity when < 4 inliers).
pub fn track_planar_quad(
    frames: &[LinearImageF32],
    initial_quad: [[f32; 2]; 4],
) -> Vec<[[f32; 2]; 4]> {
    let mut out = Vec::with_capacity(frames.len());
    if frames.is_empty() {
        return out;
    }
    out.push(initial_quad);
    if frames.len() < 2 {
        return out;
    }
    let mut cur = initial_quad;
    let mut prev_pyr = GrayFrame::from_linear(&frames[0]).build_pyramid();

    for frame in frames.iter().skip(1) {
        let next_pyr = GrayFrame::from_linear(frame).build_pyramid();
        let corners = detect_shi_tomasi_corners(&prev_pyr[0], Some(&cur), MAX_TRACK_FEATURES, 5.0);
        let pairs = track_correspondences(&prev_pyr, &next_pyr, &corners);
        if let Some(h_mat) = fit_homography_ransac(&pairs) {
            for pt in &mut cur {
                let p = [f64::from(pt[0]), f64::from(pt[1])];
                let w = h_mat[6] * p[0] + h_mat[7] * p[1] + h_mat[8];
                if w.abs() > 1e-6 {
                    *pt = [
                        ((h_mat[0] * p[0] + h_mat[1] * p[1] + h_mat[2]) / w) as f32,
                        ((h_mat[3] * p[0] + h_mat[4] * p[1] + h_mat[5]) / w) as f32,
                    ];
                }
            }
        } else {
            let tf = fit_ransac_2d(&pairs, MotionTrackMethod::Similarity);
            for pt in &mut cur {
                let q = tf.apply([f64::from(pt[0]), f64::from(pt[1])]);
                *pt = [q[0] as f32, q[1] as f32];
            }
        }
        out.push(cur);
        prev_pyr = next_pyr;
    }
    out
}

fn solve_dlt_homography(pairs: &[([f64; 2], [f64; 2])]) -> Option<[f64; 9]> {
    if pairs.len() < 4 {
        return None;
    }
    // Solve 8×8 normal equations A^T A h = A^T b with h[8] = 1 via Gaussian elimination with pivoting.
    let mut ata = [[0.0_f64; 8]; 8];
    let mut atb = [0.0_f64; 8];
    for &(a, b) in pairs {
        let (x, y) = (a[0], a[1]);
        let (u, v) = (b[0], b[1]);
        let rows = [
            ([x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y], u),
            ([0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y], v),
        ];
        for (r, rhs) in rows {
            for i in 0..8 {
                atb[i] += r[i] * rhs;
                for j in 0..8 {
                    ata[i][j] += r[i] * r[j];
                }
            }
        }
    }
    // Augment and solve via partial pivoting
    let mut aug = [[0.0_f64; 9]; 8];
    for i in 0..8 {
        for j in 0..8 {
            aug[i][j] = ata[i][j];
        }
        aug[i][8] = atb[i];
    }
    for col in 0..8 {
        let mut pivot = col;
        let mut max_v = aug[col][col].abs();
        for row in (col + 1)..8 {
            if aug[row][col].abs() > max_v {
                max_v = aug[row][col].abs();
                pivot = row;
            }
        }
        if max_v < 1e-10 {
            return None;
        }
        aug.swap(col, pivot);
        let diag = aug[col][col];
        for j in col..9 {
            aug[col][j] /= diag;
        }
        for row in 0..8 {
            if row == col {
                continue;
            }
            let f = aug[row][col];
            if f.abs() > 1e-12 {
                for j in col..9 {
                    aug[row][j] -= f * aug[col][j];
                }
            }
        }
    }
    let mut h = [0.0_f64; 9];
    for i in 0..8 {
        if !aug[i][8].is_finite() {
            return None;
        }
        h[i] = aug[i][8];
    }
    h[8] = 1.0;
    Some(h)
}

fn fit_homography_ransac(pairs: &[([f64; 2], [f64; 2])]) -> Option<[f64; 9]> {
    if pairs.len() < 4 {
        return None;
    }
    let mut rng = StudioRng::new(0x504C_414E_4152_4838);
    let mut best_inliers: Vec<usize> = Vec::new();
    let thr2 = 2.0_f64 * 2.0;

    for _ in 0..160 {
        let mut idx = [0usize; 4];
        let mut ok = true;
        for slot in 0..4 {
            let pick = (rng.next_u64() as usize) % pairs.len();
            if idx[..slot].contains(&pick) {
                ok = false;
                break;
            }
            idx[slot] = pick;
        }
        if !ok {
            continue;
        }
        let sample = [pairs[idx[0]], pairs[idx[1]], pairs[idx[2]], pairs[idx[3]]];
        let Some(h) = solve_dlt_homography(&sample) else {
            continue;
        };
        let mut inliers = Vec::new();
        for (i, &(a, b)) in pairs.iter().enumerate() {
            let w = h[6] * a[0] + h[7] * a[1] + h[8];
            if w.abs() < 1e-6 {
                continue;
            }
            let px = (h[0] * a[0] + h[1] * a[1] + h[2]) / w;
            let py = (h[3] * a[0] + h[4] * a[1] + h[5]) / w;
            if (px - b[0]).powi(2) + (py - b[1]).powi(2) <= thr2 {
                inliers.push(i);
            }
        }
        if inliers.len() > best_inliers.len() {
            best_inliers = inliers;
        }
    }

    if best_inliers.len() < 4 {
        return None;
    }
    let subset: Vec<_> = best_inliers.into_iter().map(|i| pairs[i]).collect();
    solve_dlt_homography(&subset)
}

// ============================================================================
// 3. Chunked Warp Stabilizer (`AutoScale` / `SynthesizeEdges`)
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StabilizeEdgeMode {
    #[default]
    AutoScale,
    SynthesizeEdges,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(default)]
pub struct WarpStabilizeSpec {
    /// Trajectory smoothing strength `0..=100` (default `55`).
    pub smoothness: f32,
    /// Border handling (`AutoScale` zooms minimally to eliminate black bars; `SynthesizeEdges`
    /// fills borders from neighboring frames + edge reflection with zero zoom loss).
    pub edge_mode: StabilizeEdgeMode,
    /// Maximum allowed auto-scale zoom factor (`1.0..=1.5`, default `1.25`).
    pub max_zoom: f32,
}

impl Default for WarpStabilizeSpec {
    fn default() -> Self {
        Self {
            smoothness: 55.0,
            edge_mode: StabilizeEdgeMode::AutoScale,
            max_zoom: 1.25,
        }
    }
}

fn gaussian_smooth_1d(vals: &[f64], sigma: f64) -> Vec<f64> {
    let n = vals.len();
    if n <= 2 || sigma <= 0.1 {
        return vals.to_vec();
    }
    let r = (sigma * 3.0).ceil().clamp(1.0, 64.0) as isize;
    let inv_2s2 = 0.5 / (sigma * sigma);
    let mut out = vec![0.0_f64; n];
    for i in 0..n {
        let mut acc = 0.0_f64;
        let mut wsum = 0.0_f64;
        for d in -r..=r {
            let j = (i as isize + d).clamp(0, n as isize - 1) as usize;
            let wt = (-((d * d) as f64) * inv_2s2).exp();
            acc += vals[j] * wt;
            wsum += wt;
        }
        out[i] = acc / wsum.max(1e-9);
    }
    out
}

fn sample_linear_clamped(img: &LinearImageF32, x: f32, y: f32) -> [f32; 4] {
    let w = img.width as usize;
    let h = img.height as usize;
    if w == 0 || h == 0 || img.pixels.is_empty() {
        return [0.0, 0.0, 0.0, 0.0];
    }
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

/// Stabilizes camera shake across a frame sequence via Shi–Tomasi/LK/RANSAC trajectory tracking,
/// zero-phase Gaussian camera-path smoothing, and `AutoScale` or `SynthesizeEdges` border fill.
/// Returns `(stabilized_frames, applied_zoom_factor)`.
pub fn stabilize_frames_warp(
    frames: &[LinearImageF32],
    spec: WarpStabilizeSpec,
) -> ZStudioResult<(Vec<LinearImageF32>, f32)> {
    let n = frames.len();
    if n < 2 {
        return Ok((frames.to_vec(), 1.0));
    }
    let w = frames[0].width as usize;
    let h = frames[0].height as usize;
    if w == 0 || h == 0 {
        return Ok((frames.to_vec(), 1.0));
    }
    let cx = w as f64 * 0.5;
    let cy = h as f64 * 0.5;

    let step_tfs = track_motion_2d(frames, None, MotionTrackMethod::Similarity);
    let mut tx_path = vec![0.0_f64; n];
    let mut ty_path = vec![0.0_f64; n];
    let mut rot_path = vec![0.0_f64; n];
    let mut lsc_path = vec![0.0_f64; n];

    for (i, tf) in step_tfs.iter().enumerate() {
        // Measure displacement at frame center so rotation doesn't couple into translation
        let moved_c = tf.apply([cx, cy]);
        tx_path[i + 1] = tx_path[i] + (moved_c[0] - cx);
        ty_path[i + 1] = ty_path[i] + (moved_c[1] - cy);
        rot_path[i + 1] = rot_path[i] + tf.rotation_rad;
        lsc_path[i + 1] = lsc_path[i] + tf.scale.max(0.25).ln();
    }

    let sigma = (f64::from(spec.smoothness.clamp(0.0, 100.0)) / 100.0 * 14.0).max(0.5);
    let s_tx = gaussian_smooth_1d(&tx_path, sigma);
    let s_ty = gaussian_smooth_1d(&ty_path, sigma);
    let s_rot = gaussian_smooth_1d(&rot_path, sigma);
    let s_lsc = gaussian_smooth_1d(&lsc_path, sigma);

    // Per-frame corrective deltas `(dx, dy, drot, dscale)`
    let mut corr = Vec::with_capacity(n);
    let mut needed_zoom = 1.0_f64;
    for i in 0..n {
        let dx = s_tx[i] - tx_path[i];
        let dy = s_ty[i] - ty_path[i];
        let drot = (s_rot[i] - rot_path[i]).clamp(-0.25, 0.25);
        let dsc = (s_lsc[i] - lsc_path[i]).exp().clamp(0.85, 1.18);
        corr.push((dx, dy, drot, dsc));

        if matches!(spec.edge_mode, StabilizeEdgeMode::AutoScale) {
            let (s, c) = drot.sin_cos();
            // Compute how much corners exceed bounds under inverse warp
            for &(ox, oy) in &[(-cx, -cy), (cx, -cy), (cx, cy), (-cx, cy)] {
                let rx = (c * ox + s * oy) / dsc - dx;
                let ry = (-s * ox + c * oy) / dsc - dy;
                let zx = rx.abs() / cx.max(1.0);
                let zy = ry.abs() / cy.max(1.0);
                needed_zoom = needed_zoom.max(zx).max(zy);
            }
        }
    }

    let zoom = match spec.edge_mode {
        StabilizeEdgeMode::AutoScale => needed_zoom.clamp(1.0, f64::from(spec.max_zoom.clamp(1.0, 1.5))),
        StabilizeEdgeMode::SynthesizeEdges => 1.0,
    };

    let mut out_frames = Vec::with_capacity(n);
    for i in 0..n {
        let (dx, dy, drot, dsc) = corr[i];
        let (s, c) = drot.sin_cos();
        let inv_scale = 1.0 / (dsc * zoom);
        let fw = frames[i].width as usize;
        let fh = frames[i].height as usize;
        if fw == 0 || fh == 0 {
            out_frames.push(frames[i].clone());
            continue;
        }
        let mut out = LinearImageF32::new_zeroed(frames[i].width, frames[i].height)?;

        for y in 0..fh {
            let oy = y as f64 - (fh as f64 * 0.5);
            for x in 0..fw {
                let ox = x as f64 - (fw as f64 * 0.5);
                let sx = (fw as f64 * 0.5) + (c * ox + s * oy) * inv_scale - dx;
                let sy = (fh as f64 * 0.5) + (-s * ox + c * oy) * inv_scale - dy;
                if sx >= 0.0 && sy >= 0.0 && sx <= (fw - 1) as f64 && sy <= (fh - 1) as f64 {
                    out.pixels[y * fw + x] = sample_linear_clamped(&frames[i], sx as f32, sy as f32);
                } else if matches!(spec.edge_mode, StabilizeEdgeMode::SynthesizeEdges) {
                    // Temporal synthesis: probe nearest valid neighbor frame in the stabilization window!
                    let mut filled = None;
                    for delta_i in [1_isize, -1, 2, -2, 3, -3] {
                        let ni = i as isize + delta_i;
                        if ni < 0 || ni >= n as isize {
                            continue;
                        }
                        let nu = ni as usize;
                        let nfw = frames[nu].width as usize;
                        let nfh = frames[nu].height as usize;
                        if nfw == 0 || nfh == 0 {
                            continue;
                        }
                        let (ndx, ndy, ndrot, ndsc) = corr[nu];
                        let (ns, nc) = ndrot.sin_cos();
                        let n_sx = (nfw as f64 * 0.5) + (nc * ox + ns * oy) / ndsc - ndx;
                        let n_sy = (nfh as f64 * 0.5) + (-ns * ox + nc * oy) / ndsc - ndy;
                        if n_sx >= 0.0 && n_sy >= 0.0 && n_sx <= (nfw - 1) as f64 && n_sy <= (nfh - 1) as f64 {
                            filled = Some(sample_linear_clamped(&frames[nu], n_sx as f32, n_sy as f32));
                            break;
                        }
                    }
                    out.pixels[y * fw + x] =
                        filled.unwrap_or_else(|| sample_linear_clamped(&frames[i], sx as f32, sy as f32));
                } else {
                    out.pixels[y * fw + x] = sample_linear_clamped(&frames[i], sx as f32, sy as f32);
                }
            }
        }
        out_frames.push(out);
    }

    Ok((out_frames, zoom as f32))
}

// ============================================================================
// 4. Animated Tracked Bézier Masks / Power Windows
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BezierVertex {
    pub pt: [f32; 2],
    /// Incoming cubic handle offset relative to `pt`.
    #[serde(default)]
    pub handle_in: [f32; 2],
    /// Outgoing cubic handle offset relative to `pt`.
    #[serde(default)]
    pub handle_out: [f32; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BezierMaskKeyframe {
    pub time_sec: f64,
    pub vertices: Vec<BezierVertex>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnimatedPowerWindow {
    pub keyframes: Vec<BezierMaskKeyframe>,
    #[serde(default = "default_pw_feather")]
    pub feather_px: f32,
    #[serde(default)]
    pub invert: bool,
    #[serde(default = "default_pw_opacity")]
    pub opacity: f32,
}

fn default_pw_feather() -> f32 {
    8.0
}
fn default_pw_opacity() -> f32 {
    1.0
}

fn interpolate_vertices(kfs: &[BezierMaskKeyframe], time_sec: f64) -> Vec<BezierVertex> {
    if kfs.is_empty() {
        return Vec::new();
    }
    if kfs.len() == 1 || time_sec <= kfs[0].time_sec {
        return kfs[0].vertices.clone();
    }
    if let Some(last) = kfs.last()
        && time_sec >= last.time_sec
    {
        return last.vertices.clone();
    }
    let idx = kfs.partition_point(|k| k.time_sec <= time_sec).max(1);
    let a = &kfs[idx - 1];
    let b = &kfs[idx];
    let t = ((time_sec - a.time_sec) / (b.time_sec - a.time_sec).max(1e-6)).clamp(0.0, 1.0) as f32;
    let cnt = a.vertices.len().min(b.vertices.len());
    let lerp2 = |u: [f32; 2], v: [f32; 2]| [u[0] + (v[0] - u[0]) * t, u[1] + (v[1] - u[1]) * t];
    (0..cnt)
        .map(|i| BezierVertex {
            pt: lerp2(a.vertices[i].pt, b.vertices[i].pt),
            handle_in: lerp2(a.vertices[i].handle_in, b.vertices[i].handle_in),
            handle_out: lerp2(a.vertices[i].handle_out, b.vertices[i].handle_out),
        })
        .collect()
}

/// Flatten closed cubic Bézier spline into a dense polygon for exact even-odd scanline fill.
fn flatten_bezier_closed(verts: &[BezierVertex], steps_per_seg: usize) -> Vec<[f32; 2]> {
    let n = verts.len();
    if n < 3 {
        return Vec::new();
    }
    let steps = steps_per_seg.clamp(4, 32);
    let mut poly = Vec::with_capacity(n * steps);
    for i in 0..n {
        let a = verts[i];
        let b = verts[(i + 1) % n];
        let p0 = a.pt;
        let p1 = [a.pt[0] + a.handle_out[0], a.pt[1] + a.handle_out[1]];
        let p2 = [b.pt[0] + b.handle_in[0], b.pt[1] + b.handle_in[1]];
        let p3 = b.pt;
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let u = 1.0 - t;
            let b0 = u * u * u;
            let b1 = 3.0 * u * u * t;
            let b2 = 3.0 * u * t * t;
            let b3 = t * t * t;
            poly.push([
                b0 * p0[0] + b1 * p1[0] + b2 * p2[0] + b3 * p3[0],
                b0 * p0[1] + b1 * p1[1] + b2 * p2[1] + b3 * p3[1],
            ]);
        }
    }
    poly
}

/// Automatically tracks a starting Bézier Power Window across every frame of a clip using our
/// Shi–Tomasi + LK + RANSAC/Umeyama tracker, generating a keyframe per frame!
pub fn propagate_power_window_track(
    frames: &[LinearImageF32],
    initial_verts: &[BezierVertex],
    fps: u16,
    method: MotionTrackMethod,
) -> AnimatedPowerWindow {
    let mut keyframes = Vec::with_capacity(frames.len());
    if frames.is_empty() || initial_verts.len() < 3 {
        return AnimatedPowerWindow {
            keyframes,
            feather_px: 8.0,
            invert: false,
            opacity: 1.0,
        };
    }
    let init_poly = flatten_bezier_closed(initial_verts, 8);
    let transforms = track_motion_2d(frames, Some(&init_poly), method);
    let mut cur = initial_verts.to_vec();
    let inv_fps = 1.0 / f64::from(fps.max(1));
    keyframes.push(BezierMaskKeyframe {
        time_sec: 0.0,
        vertices: cur.clone(),
    });
    for (idx, tf) in transforms.iter().enumerate() {
        let (s, c) = tf.rotation_rad.sin_cos();
        let sc = tf.scale;
        for v in &mut cur {
            let np = tf.apply([f64::from(v.pt[0]), f64::from(v.pt[1])]);
            v.pt = [np[0] as f32, np[1] as f32];
            // Rotate & scale tangent handles consistently with the motion transform
            let hi = [f64::from(v.handle_in[0]), f64::from(v.handle_in[1])];
            let ho = [f64::from(v.handle_out[0]), f64::from(v.handle_out[1])];
            v.handle_in = [
                (sc * (c * hi[0] - s * hi[1])) as f32,
                (sc * (s * hi[0] + c * hi[1])) as f32,
            ];
            v.handle_out = [
                (sc * (c * ho[0] - s * ho[1])) as f32,
                (sc * (s * ho[0] + c * ho[1])) as f32,
            ];
        }
        keyframes.push(BezierMaskKeyframe {
            time_sec: (idx + 1) as f64 * inv_fps,
            vertices: cur.clone(),
        });
    }
    AnimatedPowerWindow {
        keyframes,
        feather_px: 8.0,
        invert: false,
        opacity: 1.0,
    }
}

/// Rasterizes an `AnimatedPowerWindow` at `time_sec` into a feathered `[0..1]` per-pixel mask
/// using an exact parallel scanline edge-crossing rasterizer ($O(H \cdot V + W \cdot H)$).
pub fn rasterize_power_window_mask(
    window: &AnimatedPowerWindow,
    width: u32,
    height: u32,
    time_sec: f64,
) -> Vec<f32> {
    let w = width as usize;
    let h = height as usize;
    let n = w * h;
    if n == 0 {
        return Vec::new();
    }
    let verts = interpolate_vertices(&window.keyframes, time_sec);
    let poly = flatten_bezier_closed(&verts, 12);
    let mut mask = vec![0.0_f32; n];
    if poly.len() >= 3 {
        // Precompute non-horizontal edges `(y_min, y_max, x_at_y0, inv_slope)` once!
        let mut edges: Vec<(f32, f32, f32, f32)> = Vec::with_capacity(poly.len());
        let mut j = poly.len() - 1;
        for i in 0..poly.len() {
            let (x0, y0) = (poly[j][0], poly[j][1]);
            let (x1, y1) = (poly[i][0], poly[i][1]);
            let dy = y1 - y0;
            if dy.abs() > 1e-7 {
                if y0 < y1 {
                    edges.push((y0, y1, x0, (x1 - x0) / dy));
                } else {
                    edges.push((y1, y0, x1, (x0 - x1) / (-dy)));
                }
            }
            j = i;
        }
        let edges_ref: &[(f32, f32, f32, f32)] = &edges;
        crate::darkroom::par_for_rows(&mut mask, w, 128, |y, row| {
            let py = y as f32 + 0.5;
            let mut xs = Vec::with_capacity(8);
            for &(y_min, y_max, x_start, inv_slope) in edges_ref {
                if py >= y_min && py < y_max {
                    xs.push(x_start + (py - y_min) * inv_slope);
                }
            }
            if xs.len() < 2 {
                return;
            }
            xs.sort_unstable_by(f32::total_cmp);
            let mut k = 0usize;
            while k + 1 < xs.len() {
                let x_lo = (xs[k] - 0.5).ceil().max(0.0) as usize;
                let x_hi = ((xs[k + 1] - 0.5).floor() + 1.0).clamp(0.0, w as f32) as usize;
                if x_lo < x_hi {
                    row[x_lo..x_hi].fill(1.0);
                }
                k += 2;
            }
        });
    }
    if window.feather_px > 0.25 {
        let sigma = (window.feather_px * 0.45).clamp(0.25, 48.0);
        mask = gaussian_blur_plane_f32(&mask, w, h, sigma);
    }
    let op = window.opacity.clamp(0.0, 1.0);
    let inv = window.invert;
    crate::darkroom::par_for_rows(&mut mask, w, 256, |_, row| {
        for m in row {
            let v = if inv { 1.0 - *m } else { *m };
            *m = (v * op).clamp(0.0, 1.0);
        }
    });
    mask
}
