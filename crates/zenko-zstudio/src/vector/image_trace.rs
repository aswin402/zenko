//! Pure-Rust Bitmap -> Clean Multi-Layer Vector SVG Image Tracer (zero external crates).
//!
//! Pipeline inspired by VectorCraft / VTracer / Potrace:
//! 1. Deterministic Perceptual Oklab K-Means++ Color Quantization (or Otsu Monochrome Binarization)
//! 2. Connected-Component Speckle Suppression (absorbs noisy micro-islands into neighbor colors)
//! 3. Exact Grid-Crack Contour Extraction (watertight closed loops with zero inter-region gaps)
//! 4. Corner Detection + Chaikin Pre-Smoothing + Philip J. Schneider Cubic Bézier Refitting
//! 5. Compact SVGO-style standalone `<svg>` emission

use super::curves::fit_cubic_bezier_chain;
use super::svg_optimize::bez_path_to_compact_svg_d;
use super::{MAX_TRACE_COLORS, MAX_TRACE_PATHS};
use crate::constants::Rgba8;
use crate::darkroom::{
    linear_rgb_to_oklab, linear_to_srgb, oklab_to_linear_rgb, srgb_u8_to_linear,
};
use crate::error::{ZStudioError, ZStudioResult};
use crate::motion::StudioRng;
use crate::photo_ops::RgbaImage;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Write as _;
use vello_cpu::kurbo::{BezPath, PathEl};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageTraceOptions {
    /// Target palette size (`2..=32`, default `6`). Ignored when `monochrome` is true.
    #[serde(default = "default_trace_colors")]
    pub colors: usize,
    /// Trace as crisp 2-tone monochrome silhouette using Otsu optimal thresholding.
    #[serde(default)]
    pub monochrome: bool,
    /// Minimum connected pixel area to keep as a distinct shape (default `8`).
    #[serde(default = "default_speckle_area")]
    pub speckle_area: usize,
    /// Corner detection angle threshold in degrees (`20..=140`, default `52.0`).
    #[serde(default = "default_corner_deg")]
    pub corner_threshold_deg: f64,
    /// Cubic Bézier fitting tolerance in pixels (`0.2..=6.0`, default `1.1`).
    #[serde(default = "default_curve_tol")]
    pub curve_tolerance_px: f64,
    /// SVG numeric decimal precision (`0..=3`, default `1`).
    #[serde(default = "default_trace_prec")]
    pub precision: usize,
    /// Optional transparent alpha threshold (`0..=255`, default `24`).
    #[serde(default = "default_alpha_cutoff")]
    pub alpha_cutoff: u8,
    /// Deterministic PRNG seed for K-Means++ initialization.
    #[serde(default = "default_trace_seed")]
    pub seed: u64,
}

fn default_trace_colors() -> usize {
    6
}
fn default_speckle_area() -> usize {
    8
}
fn default_corner_deg() -> f64 {
    52.0
}
fn default_curve_tol() -> f64 {
    1.1
}
fn default_trace_prec() -> usize {
    1
}
fn default_alpha_cutoff() -> u8 {
    24
}
fn default_trace_seed() -> u64 {
    42
}

impl Default for ImageTraceOptions {
    fn default() -> Self {
        Self {
            colors: default_trace_colors(),
            monochrome: false,
            speckle_area: default_speckle_area(),
            corner_threshold_deg: default_corner_deg(),
            curve_tolerance_px: default_curve_tol(),
            precision: default_trace_prec(),
            alpha_cutoff: default_alpha_cutoff(),
            seed: default_trace_seed(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TracedVectorLayer {
    pub color: String,
    pub pixel_count: usize,
    pub path_d: String,
    pub subpath_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageTraceResult {
    pub svg: String,
    pub width: u32,
    pub height: u32,
    pub palette: Vec<String>,
    pub layers: Vec<TracedVectorLayer>,
    pub total_paths: usize,
    pub cubic_segments: usize,
}

/// Traces a raster `RgbaImage` directly into clean, smooth multi-layer vector SVG curves.
pub fn trace_image_to_svg(
    img: &RgbaImage,
    opts: &ImageTraceOptions,
) -> ZStudioResult<ImageTraceResult> {
    let w = img.width as usize;
    let h = img.height as usize;
    if w == 0 || h == 0 {
        return Err(ZStudioError::DimensionLimit {
            message: "cannot trace 0x0 image".into(),
        });
    }

    // 1. Quantize opaque pixels into label map (`u16::MAX` = transparent/skipped)
    let (mut labels, palette_rgba) = if opts.monochrome {
        quantize_monochrome_otsu(img, opts.alpha_cutoff)
    } else {
        quantize_oklab_kmeans(
            img,
            opts.colors.clamp(2, MAX_TRACE_COLORS),
            opts.alpha_cutoff,
            opts.seed,
        )
    };

    // 2. Suppress micro-speckle islands smaller than `speckle_area`
    if opts.speckle_area > 1 {
        suppress_speckles(&mut labels, w, h, opts.speckle_area);
    }

    // 3. Count areas per palette index and sort largest-first (back-to-front painter order)
    let mut area_counts = vec![0usize; palette_rgba.len()];
    for &lbl in &labels {
        if (lbl as usize) < area_counts.len() {
            area_counts[lbl as usize] += 1;
        }
    }
    let mut order: Vec<usize> = (0..palette_rgba.len())
        .filter(|&i| area_counts[i] > 0)
        .collect();
    order.sort_by(|&a, &b| area_counts[b].cmp(&area_counts[a]));

    let mut svg = String::with_capacity(4096);
    let _ = writeln!(
        svg,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="0 0 {w} {h}">"#
    );

    let mut layers = Vec::with_capacity(order.len());
    let mut palette_hex = Vec::with_capacity(order.len());
    let mut total_paths = 0usize;
    let mut cubic_segments = 0usize;
    let mut remaining_budget = MAX_TRACE_PATHS;

    for idx in order {
        if remaining_budget == 0 {
            break;
        }
        let target = idx as u16;
        let loops = extract_label_crack_loops(&labels, w, h, target);
        if loops.is_empty() {
            continue;
        }

        let mut layer_bp = BezPath::new();
        let mut subpaths_used = 0usize;
        for raw_loop in loops {
            if remaining_budget == 0 {
                break;
            }
            let simplified = collapse_collinear_grid_loop(&raw_loop);
            if simplified.len() < 3 {
                continue;
            }
            let smoothed = chaikin_subdivide_closed(&simplified, 1);
            let fitted = fit_cubic_bezier_chain(
                &smoothed,
                true,
                opts.curve_tolerance_px.clamp(0.2, 6.0),
                opts.corner_threshold_deg.clamp(20.0, 140.0),
            );
            if fitted.elements().is_empty() {
                continue;
            }
            for el in fitted.elements() {
                if matches!(el, PathEl::CurveTo(..)) {
                    cubic_segments += 1;
                }
                layer_bp.push(*el);
            }
            subpaths_used += 1;
            total_paths += 1;
            remaining_budget = remaining_budget.saturating_sub(1);
        }

        if subpaths_used == 0 {
            continue;
        }
        let path_d = bez_path_to_compact_svg_d(&layer_bp, opts.precision.min(3));
        if path_d.is_empty() {
            continue;
        }
        let col = palette_rgba[idx];
        let hex = format!("#{:02x}{:02x}{:02x}", col.r, col.g, col.b);
        let _ = writeln!(
            svg,
            r#"  <path d="{path_d}" fill="{hex}" fill-rule="evenodd"/>"#
        );
        palette_hex.push(hex.clone());
        layers.push(TracedVectorLayer {
            color: hex,
            pixel_count: area_counts[idx],
            path_d,
            subpath_count: subpaths_used,
        });
    }

    svg.push_str("</svg>\n");

    Ok(ImageTraceResult {
        svg,
        width: img.width,
        height: img.height,
        palette: palette_hex,
        layers,
        total_paths,
        cubic_segments,
    })
}

// ============================================================================
// 1. Otsu Monochrome Thresholding & Oklab K-Means++ Quantization
// ============================================================================

fn quantize_monochrome_otsu(img: &RgbaImage, alpha_cutoff: u8) -> (Vec<u16>, Vec<Rgba8>) {
    let n = (img.width as usize) * (img.height as usize);
    let mut hist = [0u64; 256];
    let mut total = 0u64;
    let mut lumas = vec![0u8; n];
    let mut opaque = vec![false; n];

    for (i, px) in img.pixels.chunks_exact(4).enumerate() {
        if px[3] < alpha_cutoff {
            continue;
        }
        opaque[i] = true;
        let l = (0.2126 * f32::from(px[0])
            + 0.7152 * f32::from(px[1])
            + 0.0722 * f32::from(px[2]))
        .round()
        .clamp(0.0, 255.0) as u8;
        lumas[i] = l;
        hist[usize::from(l)] += 1;
        total += 1;
    }

    // Exact Otsu between-class variance maximization
    let total_f = total.max(1) as f64;
    let mut sum_all = 0.0_f64;
    for (i, &c) in hist.iter().enumerate() {
        sum_all += (i as f64) * (c as f64);
    }
    let mut w_b = 0.0_f64;
    let mut sum_b = 0.0_f64;
    let mut best_var = -1.0_f64;
    let mut thresh = 128u8;
    for (t, &c) in hist.iter().enumerate() {
        w_b += c as f64;
        if w_b <= 0.0 {
            continue;
        }
        let w_f = total_f - w_b;
        if w_f <= 0.0 {
            break;
        }
        sum_b += (t as f64) * (c as f64);
        let m_b = sum_b / w_b;
        let m_f = (sum_all - sum_b) / w_f;
        let var = w_b * w_f * (m_b - m_f).powi(2);
        if var > best_var {
            best_var = var;
            thresh = t as u8;
        }
    }

    // Label 0 = dark foreground ink (traced), transparent = light background
    let mut labels = vec![u16::MAX; n];
    let mut dark_sum = [0u64; 3];
    let mut dark_cnt = 0u64;
    for i in 0..n {
        if opaque[i] && lumas[i] <= thresh {
            labels[i] = 0;
            let o = i * 4;
            dark_sum[0] += u64::from(img.pixels[o]);
            dark_sum[1] += u64::from(img.pixels[o + 1]);
            dark_sum[2] += u64::from(img.pixels[o + 2]);
            dark_cnt += 1;
        }
    }
    let ink = if dark_cnt > 0 {
        Rgba8::new(
            (dark_sum[0] / dark_cnt) as u8,
            (dark_sum[1] / dark_cnt) as u8,
            (dark_sum[2] / dark_cnt) as u8,
            255,
        )
    } else {
        Rgba8::new(10, 10, 11, 255)
    };
    (labels, vec![ink])
}

fn quantize_oklab_kmeans(
    img: &RgbaImage,
    k: usize,
    alpha_cutoff: u8,
    seed: u64,
) -> (Vec<u16>, Vec<Rgba8>) {
    let n = (img.width as usize) * (img.height as usize);
    let mut labs = vec![[0.0_f32; 3]; n];
    let mut opaque_indices = Vec::with_capacity(n);

    for (i, px) in img.pixels.chunks_exact(4).enumerate() {
        if px[3] < alpha_cutoff {
            continue;
        }
        let lin = [
            srgb_u8_to_linear(px[0]),
            srgb_u8_to_linear(px[1]),
            srgb_u8_to_linear(px[2]),
        ];
        labs[i] = linear_rgb_to_oklab(lin);
        opaque_indices.push(i);
    }

    if opaque_indices.is_empty() {
        return (vec![u16::MAX; n], Vec::new());
    }

    // Subsample up to 4096 pixels for blazing-fast K-Means++ centroid convergence
    let stride = (opaque_indices.len() / 4096).max(1);
    let samples: Vec<[f32; 3]> = opaque_indices
        .iter()
        .step_by(stride)
        .map(|&idx| labs[idx])
        .collect();
    let k_eff = k.min(samples.len()).max(1);

    let mut rng = StudioRng::new(seed ^ 0x72AC_E517);
    let mut centroids: Vec<[f32; 3]> = Vec::with_capacity(k_eff);
    centroids.push(samples[(rng.next_u64() as usize) % samples.len()]);

    let mut min_d2 = vec![f32::INFINITY; samples.len()];
    while centroids.len() < k_eff {
        let last_c = centroids[centroids.len() - 1];
        let mut total_w = 0.0_f64;
        for (si, &s) in samples.iter().enumerate() {
            let d2 = lab_dist2(s, last_c);
            if d2 < min_d2[si] {
                min_d2[si] = d2;
            }
            total_w += f64::from(min_d2[si]);
        }
        if total_w <= 1e-9 {
            break;
        }
        let target = f64::from(rng.next_f32()) * total_w;
        let mut acc = 0.0_f64;
        let mut chosen = samples.len() - 1;
        for (si, &d2) in min_d2.iter().enumerate() {
            acc += f64::from(d2);
            if acc >= target {
                chosen = si;
                break;
            }
        }
        centroids.push(samples[chosen]);
    }

    // 10 Lloyd refinement iterations on samples
    let mut sums = vec![[0.0_f64; 3]; centroids.len()];
    let mut cnts = vec![0usize; centroids.len()];
    for _ in 0..10 {
        for s in &mut sums {
            *s = [0.0; 3];
        }
        cnts.fill(0);
        for &s in &samples {
            let best = nearest_centroid(s, &centroids);
            sums[best][0] += f64::from(s[0]);
            sums[best][1] += f64::from(s[1]);
            sums[best][2] += f64::from(s[2]);
            cnts[best] += 1;
        }
        for (ci, c) in centroids.iter_mut().enumerate() {
            if cnts[ci] > 0 {
                let inv = 1.0 / (cnts[ci] as f64);
                *c = [
                    (sums[ci][0] * inv) as f32,
                    (sums[ci][1] * inv) as f32,
                    (sums[ci][2] * inv) as f32,
                ];
            }
        }
    }

    // Assign every opaque pixel to nearest perceptual Oklab centroid
    let mut labels = vec![u16::MAX; n];
    for &idx in &opaque_indices {
        labels[idx] = nearest_centroid(labs[idx], &centroids) as u16;
    }

    let palette_rgba = centroids
        .into_iter()
        .map(|lab| {
            let rgb = oklab_to_linear_rgb(lab);
            Rgba8::new(
                (linear_to_srgb(rgb[0]).clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                (linear_to_srgb(rgb[1]).clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                (linear_to_srgb(rgb[2]).clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                255,
            )
        })
        .collect();

    (labels, palette_rgba)
}

#[inline]
fn lab_dist2(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    dl * dl + da * da + db * db
}

#[inline]
fn nearest_centroid(p: [f32; 3], centroids: &[[f32; 3]]) -> usize {
    let mut best = 0usize;
    let mut best_d = f32::INFINITY;
    for (i, &c) in centroids.iter().enumerate() {
        let d = lab_dist2(p, c);
        if d < best_d {
            best_d = d;
            best = i;
        }
    }
    best
}

// ============================================================================
// 2. Speckle Suppression & Exact Grid-Crack Contour Extraction
// ============================================================================

fn suppress_speckles(labels: &mut [u16], w: usize, h: usize, min_area: usize) {
    let n = w * h;
    let mut visited = vec![false; n];
    let mut queue = Vec::with_capacity(min_area * 2);
    let mut comp = Vec::with_capacity(min_area * 2);

    for start in 0..n {
        if visited[start] || labels[start] == u16::MAX {
            continue;
        }
        let target = labels[start];
        queue.clear();
        comp.clear();
        queue.push(start);
        visited[start] = true;
        let mut neighbor_label: Option<u16> = None;

        let mut head = 0usize;
        while head < queue.len() {
            let cur = queue[head];
            head += 1;
            comp.push(cur);
            let x = cur % w;
            let y = cur / w;

            let nbrs = [
                (x > 0).then(|| cur - 1),
                (x + 1 < w).then(|| cur + 1),
                (y > 0).then(|| cur - w),
                (y + 1 < h).then(|| cur + w),
            ];
            for nb in nbrs.into_iter().flatten() {
                if labels[nb] == target {
                    if !visited[nb] {
                        visited[nb] = true;
                        queue.push(nb);
                    }
                } else if labels[nb] != u16::MAX && neighbor_label.is_none() {
                    neighbor_label = Some(labels[nb]);
                }
            }
        }

        if comp.len() < min_area
            && let Some(repl) = neighbor_label
        {
            for &px in &comp {
                labels[px] = repl;
            }
        }
    }
}

/// Extracts exact watertight closed grid-crack contours around all pixels matching `target`.
fn extract_label_crack_loops(
    labels: &[u16],
    w: usize,
    h: usize,
    target: u16,
) -> Vec<Vec<[f64; 2]>> {
    let is_in = |x: isize, y: isize| -> bool {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            return false;
        }
        labels[(y as usize) * w + (x as usize)] == target
    };

    // Emit directed crack edges oriented clockwise around interior in Y-down coordinates
    let mut adj: HashMap<(u32, u32), Vec<(u32, u32)>> = HashMap::new();
    let mut edge_count = 0usize;

    for y in 0..h {
        let yi = y as isize;
        let yu = y as u32;
        for x in 0..w {
            let xi = x as isize;
            if labels[y * w + x] != target {
                continue;
            }
            let xu = x as u32;
            // Top boundary: (x, y) -> (x+1, y)
            if !is_in(xi, yi - 1) {
                adj.entry((xu, yu)).or_default().push((xu + 1, yu));
                edge_count += 1;
            }
            // Right boundary: (x+1, y) -> (x+1, y+1)
            if !is_in(xi + 1, yi) {
                adj.entry((xu + 1, yu)).or_default().push((xu + 1, yu + 1));
                edge_count += 1;
            }
            // Bottom boundary: (x+1, y+1) -> (x, y+1)
            if !is_in(xi, yi + 1) {
                adj.entry((xu + 1, yu + 1)).or_default().push((xu, yu + 1));
                edge_count += 1;
            }
            // Left boundary: (x, y+1) -> (x, y)
            if !is_in(xi - 1, yi) {
                adj.entry((xu, yu + 1)).or_default().push((xu, yu));
                edge_count += 1;
            }
        }
    }

    let mut loops = Vec::new();
    let mut keys: Vec<(u32, u32)> = adj.keys().copied().collect();
    keys.sort_unstable();

    for start in keys {
        while let Some(next_first) = adj.get_mut(&start).and_then(Vec::pop) {
            let mut ring = Vec::with_capacity(32);
            ring.push([f64::from(start.0), f64::from(start.1)]);
            let mut prev = start;
            let mut cur = next_first;

            for _ in 0..=edge_count {
                if cur == start {
                    break;
                }
                ring.push([f64::from(cur.0), f64::from(cur.1)]);
                let dx = cur.0 as i32 - prev.0 as i32;
                let dy = cur.1 as i32 - prev.1 as i32;

                let Some(cands) = adj.get_mut(&cur) else {
                    break;
                };
                if cands.is_empty() {
                    break;
                }
                // At 4-way saddle corners, prefer right-turn to keep contours non-self-crossing
                let pick_idx = if cands.len() == 1 {
                    0
                } else {
                    let right_dir = (-dy, dx);
                    cands
                        .iter()
                        .position(|&(nx, ny)| {
                            (nx as i32 - cur.0 as i32, ny as i32 - cur.1 as i32) == right_dir
                        })
                        .unwrap_or(0)
                };
                let nxt = cands.swap_remove(pick_idx);
                prev = cur;
                cur = nxt;
            }
            if ring.len() >= 4 {
                loops.push(ring);
            }
        }
    }
    loops
}

fn collapse_collinear_grid_loop(pts: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let prev = pts[(i + n - 1) % n];
        let cur = pts[i];
        let next = pts[(i + 1) % n];
        let cross = (cur[0] - prev[0]) * (next[1] - cur[1]) - (cur[1] - prev[1]) * (next[0] - cur[0]);
        if cross.abs() > 1e-6 {
            out.push(cur);
        }
    }
    out
}

/// Gentle corner-preserving Chaikin corner-cut smoothing (smooths 1px staircase diagonals
/// while keeping long axis-aligned straight edges razor sharp).
fn chaikin_subdivide_closed(pts: &[[f64; 2]], passes: usize) -> Vec<[f64; 2]> {
    let mut cur = pts.to_vec();
    for _ in 0..passes {
        let n = cur.len();
        if n < 3 {
            break;
        }
        let mut next = Vec::with_capacity(n * 2);
        for i in 0..n {
            let a = cur[i];
            let b = cur[(i + 1) % n];
            let seg_len = (b[0] - a[0]).hypot(b[1] - a[1]);
            // Preserve crisp long straight edges (> 4px); only soften short pixel staircases
            if seg_len > 4.5 {
                next.push(a);
                next.push([a[0] + (b[0] - a[0]) * 0.25, a[1] + (b[1] - a[1]) * 0.25]);
                next.push([a[0] + (b[0] - a[0]) * 0.75, a[1] + (b[1] - a[1]) * 0.75]);
            } else {
                next.push([a[0] * 0.75 + b[0] * 0.25, a[1] * 0.75 + b[1] * 0.25]);
                next.push([a[0] * 0.25 + b[0] * 0.75, a[1] * 0.25 + b[1] * 0.75]);
            }
        }
        cur = next;
    }
    cur
}
