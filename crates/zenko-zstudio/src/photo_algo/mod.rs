//! PhotoCraft-inspired Zero-ML Computational Photography & Computer Vision Algorithms (100% pure Rust).
//!
//! Modular architecture:
//! - `mod`: Centralized algorithm bounds, exact `f64` Felzenszwalb–Huttenlocher 2D Euclidean
//!   Distance Transform (`edt_2d` + cache-blocked bands + bounded small-radius EDT), Otsu
//!   thresholding, separable morphological open/close, and 8-connected component labeling.
//! - `pyramid`: 7-level Burt–Adelson Laplacian Multi-Band Pyramid (`blend_multiband_linear`),
//!   multi-focus Laplacian Focus Stacking, 11-mode statistical Image Stack (with triangular
//!   precomputed entropy LUT), Harris+RANSAC Panorama Stitching, and Freeman–Shapira Auto Scan-Crop.
//! - `segment`: Hybrid Boykov–Kolmogorov / FIFO Push-Relabel Max-Flow min-cut, 5-component GMM,
//!   Oklab SLIC superpixels, GrabCut, zero-ML Select Subject / Sky / Focus Area, Color Guided
//!   Filter + Levin Color-Line Alpha Matting + Voronoi Color Decontamination, and Color-to-Alpha.
//! - `heal_seam`: Cascadic Multigrid 3-sweep Pipelined SOR Poisson solver + Seamless/Mixed-Gradient
//!   Cloning, Darabi Image Melding Content-Aware Fill, and Zero-Copy Incremental DP Seam Carving.

pub mod heal_seam;
pub mod layers;
pub mod pyramid;
pub mod segment;
pub mod tone_raw_faces;
pub mod warp_optics;

pub use heal_seam::{
    ColorAdaptationLevel, ContentAwareFillOptions, RotationAdaptationLevel,
    content_aware_fill_melding, poisson_seamless_clone, seam_carve_linear, solve_poisson_membrane,
};
pub use layers::{
    BlendIfChannel, BlendIfRange, BlendIfSpec, LayerStyleEffect, PhotoDocumentSpec, PhotoLayerNode,
    StrokePosition, composite_with_blend_if_linear, render_photo_document,
};
pub use pyramid::{
    FoundPhoto, ImageStackMode, PanoramaLayout, auto_pyramid_levels, auto_scan_crop,
    blend_multiband_linear, detect_scanned_photos, fuse_focus_stack, fuse_image_stack,
    stitch_panorama,
};
pub use segment::{
    MaxFlowGraph, RefineEdgeParams, SmartSelectMode, apply_color_to_alpha_f32,
    apply_smart_cutout_linear, decontaminate_colors_voronoi, grabcut_rect_mask,
    guided_filter_color_f32, guided_filter_gray_f32, refine_alpha_matte, select_focus_mask,
    select_sky_mask, select_subject_mask,
};
pub use tone_raw_faces::{
    BayerPattern, DemosaicMethod, DetectedFace, RawDevelopOptions, RetouchStroke, RetouchToneRange,
    RetouchTool, ShadowsHighlightsBilateralSpec, apply_retouch_strokes_linear,
    apply_shadows_highlights_bilateral, decode_raw_dng_linear, demosaic_bayer_linear,
    detect_faces_linear, encode_bayer_dng_u16, is_raw_dng_tiff,
};
pub use warp_optics::{
    BlurGallerySpec, FieldBlurPin, LiquifyStroke, LiquifyTool, PerspectivePlane, PuppetMode,
    PuppetPin, PuppetWarpSpec, Relight3DSpec, apply_blur_gallery_linear, apply_liquify_linear,
    apply_perspective_warp_linear, apply_puppet_warp_linear, apply_relight_3d_linear,
};

/// Centralized safety & performance bounds (zero magic numbers scattered across modules).
pub const MAX_PYRAMID_LEVELS: usize = 8;
pub const MAX_STACK_IMAGES: usize = 32;
pub const MAX_PANORAMA_IMAGES: usize = 12;
pub const SEGMENT_SUBJECT_WORK_PX: usize = 90_000;
pub const SEGMENT_SKY_WORK_PX: usize = 120_000;
pub const SEGMENT_FOCUS_WORK_PX: usize = 160_000;
pub const EDT_EMPTY_DISTANCE: f32 = 1e10;
const EDT_NO_SEED: u32 = u32::MAX;
const EDT_BAND_ROWS: usize = 32;

/// Hermite smoothstep in `[0.0, 1.0]`.
#[inline]
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let denom = (e1 - e0).abs().max(1e-6);
    let t = if e1 >= e0 {
        ((x - e0) / denom).clamp(0.0, 1.0)
    } else {
        ((e0 - x) / denom).clamp(0.0, 1.0)
    };
    t * t * (3.0 - 2.0 * t)
}

/// O(W*H) exact separable 2D box mean filter using `f64` prefix sums (zero drift on large images).
pub fn box_mean_f32(src: &[f32], w: usize, h: usize, r: usize) -> Vec<f32> {
    if w == 0 || h == 0 || src.len() < w * h {
        return Vec::new();
    }
    if r == 0 {
        return src[..w * h].to_vec();
    }
    let mut tmp = vec![0.0_f32; w * h];
    let mut pre = vec![0.0_f64; w + 1];
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        pre[0] = 0.0;
        for x in 0..w {
            pre[x + 1] = pre[x] + f64::from(row[x]);
        }
        let out_row = &mut tmp[y * w..(y + 1) * w];
        for x in 0..w {
            let lo = x.saturating_sub(r);
            let hi = (x + r + 1).min(w);
            out_row[x] = ((pre[hi] - pre[lo]) / (hi - lo) as f64) as f32;
        }
    }

    let mut out = vec![0.0_f32; w * h];
    let mut col = vec![0.0_f64; (h + 1) * w];
    for y in 0..h {
        let prev = y * w;
        let curr = (y + 1) * w;
        let trow = &tmp[y * w..(y + 1) * w];
        for x in 0..w {
            col[curr + x] = col[prev + x] + f64::from(trow[x]);
        }
    }
    for y in 0..h {
        let lo = y.saturating_sub(r);
        let hi = (y + r + 1).min(h);
        let inv_n = 1.0 / (hi - lo) as f64;
        let out_row = &mut out[y * w..(y + 1) * w];
        let lo_off = lo * w;
        let hi_off = hi * w;
        for x in 0..w {
            out_row[x] = ((col[hi_off + x] - col[lo_off + x]) * inv_n) as f32;
        }
    }
    out
}

/// Separable 1D Gaussian blur on a single-channel `f32` plane.
/// Parallel separable Gaussian blur over a scalar plane: exact kernel for small `sigma < 1.5`,
/// O(1)/px 3-pass Kovesi sliding-window `f64` box-Gaussian for larger `sigma` (bounded multi-core).
pub fn gaussian_blur_plane_f32(src: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    if w == 0 || h == 0 || src.len() < w * h {
        return Vec::new();
    }
    if !sigma.is_finite() || sigma <= 0.15 {
        return src[..w * h].to_vec();
    }
    let n = w * h;
    if sigma >= 1.5 && w >= 4 && h >= 4 {
        // Kovesi 3-pass ideal box width: sqrt(12 * sigma^2 / 3 + 1) = sqrt(4 * sigma^2 + 1)
        let wl = ((4.0 * sigma * sigma + 1.0).sqrt().floor() as usize).max(3);
        let wl = if wl.is_multiple_of(2) { wl - 1 } else { wl };
        let wu = wl + 2;
        let m_ideal =
            (12.0 * sigma * sigma - 3.0 * (wl * wl) as f32 - 12.0 * wl as f32 - 9.0)
                / (-4.0 * wl as f32 - 4.0);
        let m = (m_ideal.round() as i32).clamp(0, 3) as usize;
        let radii = [
            (if 0 < m { wl } else { wu } / 2).clamp(1, 96),
            (if 1 < m { wl } else { wu } / 2).clamp(1, 96),
            (if 2 < m { wl } else { wu } / 2).clamp(1, 96),
        ];
        let mut cur = src[..n].to_vec();
        let mut tmp = vec![0.0_f32; n];
        for r in radii {
            let inv = 1.0_f64 / ((r * 2 + 1) as f64);
            let cur_ref: &[f32] = &cur;
            crate::darkroom::par_for_rows(&mut tmp, w, 128, |y, dst_row| {
                let srow = &cur_ref[y * w..(y + 1) * w];
                let mut sum = 0.0_f64;
                for dx in -(r as isize)..=(r as isize) {
                    sum += f64::from(srow[dx.clamp(0, (w - 1) as isize) as usize]);
                }
                dst_row[0] = (sum * inv) as f32;
                for x in 1..w {
                    let add_x = (x + r).min(w - 1);
                    let sub_x = x.saturating_sub(r + 1);
                    sum += f64::from(srow[add_x]) - f64::from(srow[sub_x]);
                    dst_row[x] = (sum * inv) as f32;
                }
            });
            let tmp_ref: &[f32] = &tmp;
            crate::darkroom::par_for_row_bands(&mut cur, w, 128, |y_start, band| {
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
                    first_dst[x] = (col_sum[x] * inv) as f32;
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
                        dst_row[x] = (col_sum[x] * inv) as f32;
                    }
                }
            });
        }
        return cur;
    }

    let radius = (sigma * 3.0).ceil().clamp(1.0, 96.0) as usize;
    let mut kernel = Vec::with_capacity(radius * 2 + 1);
    let inv_2s2 = 0.5 / (sigma * sigma);
    let mut sum = 0.0_f32;
    for d in -(radius as i32)..=(radius as i32) {
        let v = (-(d * d) as f32 * inv_2s2).exp();
        kernel.push(v);
        sum += v;
    }
    let inv_sum = if sum > 0.0 { 1.0 / sum } else { 1.0 };
    for k in &mut kernel {
        *k *= inv_sum;
    }

    let mut tmp = vec![0.0_f32; n];
    let r_i = radius as i32;
    let w_max = (w as i32) - 1;
    let h_max = (h as i32) - 1;
    let k_ref: &[f32] = &kernel;
    crate::darkroom::par_for_rows(&mut tmp, w, 128, |y, dst| {
        let row = &src[y * w..(y + 1) * w];
        for x in 0..w {
            let xi = x as i32;
            let mut acc = 0.0_f32;
            for (ki, &wt) in k_ref.iter().enumerate() {
                let sx = (xi + ki as i32 - r_i).clamp(0, w_max) as usize;
                acc += row[sx] * wt;
            }
            dst[x] = acc;
        }
    });
    let mut out = vec![0.0_f32; n];
    let tmp_ref: &[f32] = &tmp;
    crate::darkroom::par_for_rows(&mut out, w, 128, |y, dst| {
        let yi = y as i32;
        for (ki, &wt) in k_ref.iter().enumerate() {
            let sy = (yi + ki as i32 - r_i).clamp(0, h_max) as usize;
            let srow = &tmp_ref[sy * w..(sy + 1) * w];
            for x in 0..w {
                dst[x] += srow[x] * wt;
            }
        }
    });
    out
}

/// Otsu's optimal between-class variance threshold on values in `[0.0, 1.0]`.
pub fn otsu_threshold(values: &[f32]) -> f32 {
    const BINS: usize = 256;
    if values.is_empty() {
        return 0.5;
    }
    let mut hist = [0.0_f64; BINS];
    for &v in values {
        let bin = (v.clamp(0.0, 1.0) * (BINS - 1) as f32).round() as usize;
        hist[bin.min(BINS - 1)] += 1.0;
    }
    let total: f64 = hist.iter().sum();
    if total <= 0.0 {
        return 0.5;
    }
    let sum_all: f64 = hist.iter().enumerate().map(|(i, &h)| i as f64 * h).sum();
    let mut wb = 0.0_f64;
    let mut sb = 0.0_f64;
    let mut best_var = -1.0_f64;
    let mut best_thr = 128usize;
    for (i, &h) in hist.iter().enumerate() {
        wb += h;
        if wb <= 0.0 {
            continue;
        }
        let wf = total - wb;
        if wf <= 0.0 {
            break;
        }
        sb += i as f64 * h;
        let mb = sb / wb;
        let mf = (sum_all - sb) / wf;
        let diff = mb - mf;
        let between = wb * wf * diff * diff;
        if between > best_var {
            best_var = between;
            best_thr = i;
        }
    }
    (best_thr as f32 + 0.5) / (BINS - 1) as f32
}

/// Exact `f64` Felzenszwalb–Huttenlocher 2D Euclidean Distance Transform returning both
/// distance to the nearest `true` seed AND the linear index of that nearest seed (Voronoi map!).
///
/// Cache-blocked in 32-row bands so large canvases stay L1/L2 cache-resident.
pub fn edt_2d_with_voronoi(seeds: &[bool], w: usize, h: usize) -> (Vec<f32>, Vec<u32>) {
    let Some(n) = w.checked_mul(h) else {
        return (Vec::new(), Vec::new());
    };
    if n == 0 || seeds.len() != n {
        return (Vec::new(), Vec::new());
    }
    if !seeds.iter().any(|&s| s) {
        return (vec![EDT_EMPTY_DISTANCE; n], vec![EDT_NO_SEED; n]);
    }
    if seeds.iter().all(|&s| s) {
        let idx: Vec<u32> = (0..n).map(|i| i as u32).collect();
        return (vec![0.0_f32; n], idx);
    }

    // Column-major nearest-seed vertical pass: stores `(dy, nearest_y)` per column.
    let mut vert_dy = vec![EDT_NO_SEED; n];
    let mut vert_sy = vec![EDT_NO_SEED; n];
    for x in 0..w {
        let col_off = x * h;
        let mut nearest: Option<usize> = None;
        for y in 0..h {
            if seeds[y * w + x] {
                nearest = Some(y);
            }
            if let Some(sy) = nearest {
                vert_dy[col_off + y] = (y - sy) as u32;
                vert_sy[col_off + y] = sy as u32;
            }
        }
        nearest = None;
        for y in (0..h).rev() {
            if vert_dy[col_off + y] == 0 {
                nearest = Some(y);
            }
            if let Some(sy) = nearest {
                let d = (sy - y) as u32;
                if d < vert_dy[col_off + y] {
                    vert_dy[col_off + y] = d;
                    vert_sy[col_off + y] = sy as u32;
                }
            }
        }
    }

    let mut out_dist = vec![EDT_EMPTY_DISTANCE; n];
    let mut out_voronoi = vec![EDT_NO_SEED; n];
    let mut sites = vec![0usize; w];
    let mut starts = vec![0.0_f64; w];
    let mut band_dy = vec![EDT_NO_SEED; w * EDT_BAND_ROWS];
    let mut band_sy = vec![EDT_NO_SEED; w * EDT_BAND_ROWS];

    let mut y0 = 0usize;
    while y0 < h {
        let rows = (h - y0).min(EDT_BAND_ROWS);
        for x in 0..w {
            let col_off = x * h + y0;
            for r in 0..rows {
                band_dy[r * w + x] = vert_dy[col_off + r];
                band_sy[r * w + x] = vert_sy[col_off + r];
            }
        }
        for r in 0..rows {
            let y = y0 + r;
            let dy_row = &band_dy[r * w..(r + 1) * w];
            let sy_row = &band_sy[r * w..(r + 1) * w];
            let dst_d = &mut out_dist[y * w..(y + 1) * w];
            let dst_v = &mut out_voronoi[y * w..(y + 1) * w];
            edt_row_envelope(dy_row, sy_row, w, dst_d, dst_v, &mut sites, &mut starts);
        }
        y0 += rows;
    }

    (out_dist, out_voronoi)
}

/// Exact `f64` Felzenszwalb–Huttenlocher 2D Euclidean Distance Transform (distances only).
pub fn edt_2d(seeds: &[bool], w: usize, h: usize) -> Vec<f32> {
    edt_2d_with_voronoi(seeds, w, h).0
}

fn edt_row_envelope(
    dy_row: &[u32],
    sy_row: &[u32],
    w: usize,
    out_d: &mut [f32],
    out_v: &mut [u32],
    sites: &mut [usize],
    starts: &mut [f64],
) {
    let mut count = 0usize;
    for (q, &dy_q) in dy_row.iter().enumerate() {
        if dy_q == EDT_NO_SEED {
            continue;
        }
        let fq = f64::from(dy_q) * f64::from(dy_q);
        let mut start = f64::NEG_INFINITY;
        while count > 0 {
            let p = sites[count - 1];
            let dp = f64::from(dy_row[p]);
            // Numerically exact midpoint form: (fq - fp) / (2*(q-p)) + (q + p) / 2
            start = (fq - dp * dp) / (2.0 * (q - p) as f64) + 0.5 * (q as f64 + p as f64);
            if start > starts[count - 1] {
                break;
            }
            count -= 1;
        }
        if count == 0 {
            start = f64::NEG_INFINITY;
        }
        sites[count] = q;
        starts[count] = start;
        count += 1;
    }

    if count == 0 {
        out_d.fill(EDT_EMPTY_DISTANCE);
        out_v.fill(EDT_NO_SEED);
        return;
    }

    let mut k = 0usize;
    for x in 0..w {
        let xf = x as f64;
        while k + 1 < count && starts[k + 1] <= xf {
            k += 1;
        }
        let sx = sites[k];
        let dx = x.abs_diff(sx) as f64;
        let dy = f64::from(dy_row[sx]);
        out_d[x] = (dx * dx + dy * dy).sqrt() as f32;
        out_v[x] = sy_row[sx] * (w as u32) + (sx as u32);
    }
}

/// Fast separable square morphological dilation (`dilate = true`) or erosion (`dilate = false`).
pub fn morph_mask(mask: &[bool], w: usize, h: usize, radius: usize, dilate: bool, border: bool) -> Vec<bool> {
    if w == 0 || h == 0 || mask.len() != w * h || radius == 0 {
        return mask.to_vec();
    }
    let r = radius as i32;
    let mut tmp = vec![false; w * h];
    for y in 0..h {
        let row = &mask[y * w..(y + 1) * w];
        let dst = &mut tmp[y * w..(y + 1) * w];
        for x in 0..w {
            let mut acc = !dilate;
            for d in -r..=r {
                let xx = x as i32 + d;
                let v = if xx < 0 || xx >= w as i32 {
                    border
                } else {
                    row[xx as usize]
                };
                if dilate {
                    acc |= v;
                    if acc {
                        break;
                    }
                } else {
                    acc &= v;
                    if !acc {
                        break;
                    }
                }
            }
            dst[x] = acc;
        }
    }
    let mut out = vec![false; w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = !dilate;
            for d in -r..=r {
                let yy = y as i32 + d;
                let v = if yy < 0 || yy >= h as i32 {
                    border
                } else {
                    tmp[yy as usize * w + x]
                };
                if dilate {
                    acc |= v;
                    if acc {
                        break;
                    }
                } else {
                    acc &= v;
                    if !acc {
                        break;
                    }
                }
            }
            out[y * w + x] = acc;
        }
    }
    out
}

/// 8-connected component labeling; returns `(labels, component_sizes)` where label `0` = background.
pub fn connected_components_8(mask: &[bool], w: usize, h: usize) -> (Vec<u32>, Vec<usize>) {
    let n = w * h;
    let mut labels = vec![0u32; n];
    let mut sizes: Vec<usize> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();

    for start in 0..n {
        if !mask[start] || labels[start] != 0 {
            continue;
        }
        let cid = (sizes.len() + 1) as u32;
        let mut count = 0usize;
        labels[start] = cid;
        stack.push(start);
        while let Some(idx) = stack.pop() {
            count += 1;
            let x = idx % w;
            let y = idx / w;
            let y0 = y.saturating_sub(1);
            let y1 = (y + 1).min(h - 1);
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            for ny in y0..=y1 {
                let row = ny * w;
                for nx in x0..=x1 {
                    let ni = row + nx;
                    if mask[ni] && labels[ni] == 0 {
                        labels[ni] = cid;
                        stack.push(ni);
                    }
                }
            }
        }
        sizes.push(count);
    }
    (labels, sizes)
}
