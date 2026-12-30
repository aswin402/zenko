//! LightCraft-inspired Local Adjustment Masking, Mertens Multi-Exposure HDR Fusion,
//! and Professional Photo Scopes (RGB Histogram, RGB Parade, Luma Waveform, CbCr Vectorscope).

use super::optics::box_mean_f32;
use super::{
    LinearImageF32, MAX_HDR_BRACKETS, MAX_MASK_LAYERS, linear_luma, linear_rgb_to_oklab,
    linear_to_srgb, smoothstep_f32, srgb_u8_to_linear,
};
use crate::constants::Rgba8;
use crate::error::{ZStudioError, ZStudioResult};
use crate::photo_ops::RgbaImage;
use serde::{Deserialize, Serialize};
use zenko_zcraft::constants::DocumentTheme;

// ============================================================================
// 1. Composable Local Adjustment Masks (Linear, Radial, Luminance, Color, Rect, Polygon)
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskCombineOp {
    #[default]
    Add,
    Subtract,
    Intersect,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MaskShapeSpec {
    /// Normalized `[0..1]` linear gradient (weight = 1.0 at `(x0,y0)`, smoothly falling to 0.0 at `(x1,y1)`).
    LinearGradient { x0: f32, y0: f32, x1: f32, y1: f32 },
    /// Normalized `[0..1]` elliptical radial gradient with rotation and feather.
    RadialGradient {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        #[serde(default)]
        rotation_deg: f32,
        #[serde(default = "default_mask_feather")]
        feather: f32,
    },
    /// Selects pixels whose perceptual luminance falls in `[min_luma, max_luma]` with soft feather.
    LuminanceRange {
        min_luma: f32,
        max_luma: f32,
        #[serde(default = "default_range_feather")]
        feather: f32,
    },
    /// Selects pixels within perceptual Oklab distance `tolerance` of `color`.
    ColorRange {
        color: String,
        #[serde(default = "default_color_tol")]
        tolerance: f32,
        #[serde(default = "default_range_feather")]
        feather: f32,
    },
    /// Normalized `[0..1]` rectangular selection.
    Rect { x: f32, y: f32, width: f32, height: f32 },
    /// Normalized `[0..1]` polygon selection (even-odd ray parity).
    Polygon { points: Vec<[f32; 2]> },
    /// Zero-ML classical Select Subject mask (SLIC + Zhu/Achanta saliency + dual-pass GrabCut + Guided Filter).
    Subject,
    /// Zero-ML classical Select Sky mask (colour prior × smoothness + region growing + GMM gap fill).
    Sky {
        #[serde(default = "default_sky_threshold")]
        threshold: f32,
        #[serde(default = "default_sky_softness")]
        softness: f32,
    },
    /// Zero-ML Focus Area mask (Nayar–Nakagawa Sum-of-Modified-Laplacian sharpness + Color Guided Filter).
    FocusArea {
        #[serde(default = "default_focus_range")]
        range: f32,
        #[serde(default)]
        noise: f32,
    },
    /// Interactive GrabCut foreground mask initialized from a normalized `[0..1]` bounding box.
    GrabCut {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        #[serde(default = "default_grabcut_iters")]
        iterations: u32,
    },
    /// Offline pure-Rust detected face regions (soft elliptical feather per detected face).
    Faces {
        #[serde(default = "default_face_min_score")]
        min_score: f32,
        #[serde(default = "default_face_expand")]
        expand_ratio: f32,
    },
}

fn default_face_min_score() -> f32 {
    0.55
}
fn default_face_expand() -> f32 {
    1.15
}

fn default_sky_threshold() -> f32 {
    50.0
}
fn default_sky_softness() -> f32 {
    50.0
}
fn default_focus_range() -> f32 {
    0.55
}
fn default_grabcut_iters() -> u32 {
    5
}

fn default_mask_feather() -> f32 {
    0.35
}
fn default_range_feather() -> f32 {
    0.08
}
fn default_color_tol() -> f32 {
    0.16
}
fn default_one_mask() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaskLayerSpec {
    #[serde(flatten)]
    pub shape: MaskShapeSpec,
    #[serde(default)]
    pub combine: MaskCombineOp,
    #[serde(default)]
    pub invert: bool,
    #[serde(default = "default_one_mask")]
    pub opacity: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaskSpec {
    #[serde(default)]
    pub layers: Vec<MaskLayerSpec>,
    #[serde(default)]
    pub invert: bool,
    /// Optional Gaussian-like mask feather blur radius in pixels.
    #[serde(default)]
    pub feather_px: u32,
    #[serde(default = "default_one_mask")]
    pub opacity: f32,
}

impl Default for MaskSpec {
    fn default() -> Self {
        Self {
            layers: Vec::new(),
            invert: false,
            feather_px: 0,
            opacity: 1.0,
        }
    }
}

fn point_in_poly_evenodd(px: f32, py: f32, pts: &[[f32; 2]]) -> bool {
    let n = pts.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (pts[i][0], pts[i][1]);
        let (xj, yj) = (pts[j][0], pts[j][1]);
        if ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Evaluates a composable `MaskSpec` into a per-pixel `[0.0, 1.0]` weight field matching `img`.
pub fn evaluate_mask_f32(
    img: &LinearImageF32,
    spec: &MaskSpec,
    theme: &DocumentTheme,
) -> Vec<f32> {
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    if n == 0 || spec.layers.is_empty() {
        return vec![1.0_f32; n];
    }

    let mut mask = vec![0.0_f32; n];
    let inv_w = 1.0 / (w.max(1) as f32);
    let inv_h = 1.0 / (h.max(1) as f32);

    for (l_idx, layer) in spec.layers.iter().take(MAX_MASK_LAYERS).enumerate() {
        let layer_op = layer.opacity.clamp(0.0, 1.0);
        let mut layer_buf = vec![0.0_f32; n];

        match &layer.shape {
            MaskShapeSpec::LinearGradient { x0, y0, x1, y1 } => {
                let dx = x1 - x0;
                let dy = y1 - y0;
                let len_sq = (dx * dx + dy * dy).max(1e-6);
                for y in 0..h {
                    let ny = (y as f32 + 0.5) * inv_h;
                    let row = y * w;
                    for x in 0..w {
                        let nx = (x as f32 + 0.5) * inv_w;
                        let t = ((nx - x0) * dx + (ny - y0) * dy) / len_sq;
                        // 1.0 at start point (x0,y0) tapering smoothly to 0.0 at (x1,y1)
                        layer_buf[row + x] = 1.0 - smoothstep_f32(0.0, 1.0, t);
                    }
                }
            }
            MaskShapeSpec::RadialGradient {
                cx,
                cy,
                rx,
                ry,
                rotation_deg,
                feather,
            } => {
                let (sr, cr) = rotation_deg.to_radians().sin_cos();
                let irx = 1.0 / rx.abs().max(1e-4);
                let iry = 1.0 / ry.abs().max(1e-4);
                let inner = (1.0 - feather.clamp(0.02, 1.0)).clamp(0.0, 0.98);
                for y in 0..h {
                    let dy = (y as f32 + 0.5) * inv_h - cy;
                    let row = y * w;
                    for x in 0..w {
                        let dx = (x as f32 + 0.5) * inv_w - cx;
                        let lx = (dx * cr + dy * sr) * irx;
                        let ly = (-dx * sr + dy * cr) * iry;
                        let dist = lx.hypot(ly);
                        layer_buf[row + x] = 1.0 - smoothstep_f32(inner, 1.0, dist);
                    }
                }
            }
            MaskShapeSpec::LuminanceRange {
                min_luma,
                max_luma,
                feather,
            } => {
                let lo = min_luma.clamp(0.0, 1.0);
                let hi = max_luma.clamp(lo, 1.0);
                let fea = feather.clamp(0.005, 0.5);
                for (k, p) in img.pixels.iter().enumerate() {
                    let y_perc = linear_to_srgb(linear_luma([p[0], p[1], p[2]]));
                    let up = smoothstep_f32((lo - fea).max(0.0), lo, y_perc);
                    let dn = 1.0 - smoothstep_f32(hi, (hi + fea).min(1.0), y_perc);
                    layer_buf[k] = (up * dn).clamp(0.0, 1.0);
                }
            }
            MaskShapeSpec::ColorRange {
                color,
                tolerance,
                feather,
            } => {
                let target = Rgba8::resolve(color, theme).unwrap_or(Rgba8::new(234, 88, 41, 255));
                let target_lab = linear_rgb_to_oklab([
                    srgb_u8_to_linear(target.r),
                    srgb_u8_to_linear(target.g),
                    srgb_u8_to_linear(target.b),
                ]);
                let tol = tolerance.clamp(0.01, 0.8);
                let fea = feather.clamp(0.005, 0.5);
                for (k, p) in img.pixels.iter().enumerate() {
                    let lab = linear_rgb_to_oklab([p[0], p[1], p[2]]);
                    let dist = ((lab[0] - target_lab[0]).powi(2) * 0.35
                        + (lab[1] - target_lab[1]).powi(2)
                        + (lab[2] - target_lab[2]).powi(2))
                    .sqrt();
                    layer_buf[k] = 1.0 - smoothstep_f32(tol, tol + fea, dist);
                }
            }
            MaskShapeSpec::Rect {
                x,
                y,
                width,
                height,
            } => {
                let x1 = x + width;
                let y1 = y + height;
                for py in 0..h {
                    let ny = (py as f32 + 0.5) * inv_h;
                    let row = py * w;
                    for px in 0..w {
                        let nx = (px as f32 + 0.5) * inv_w;
                        if nx >= *x && nx <= x1 && ny >= *y && ny <= y1 {
                            layer_buf[row + px] = 1.0;
                        }
                    }
                }
            }
            MaskShapeSpec::Polygon { points } => {
                for py in 0..h {
                    let ny = (py as f32 + 0.5) * inv_h;
                    let row = py * w;
                    for px in 0..w {
                        let nx = (px as f32 + 0.5) * inv_w;
                        if point_in_poly_evenodd(nx, ny, points) {
                            layer_buf[row + px] = 1.0;
                        }
                    }
                }
            }
            MaskShapeSpec::Subject => {
                layer_buf = crate::photo_algo::select_subject_mask(img);
            }
            MaskShapeSpec::Sky {
                threshold,
                softness,
            } => {
                layer_buf = crate::photo_algo::select_sky_mask(img, *threshold, *softness);
            }
            MaskShapeSpec::FocusArea { range, noise } => {
                layer_buf = crate::photo_algo::select_focus_mask(img, *range, *noise);
            }
            MaskShapeSpec::GrabCut {
                x,
                y,
                width,
                height,
                iterations,
            } => {
                layer_buf =
                    crate::photo_algo::grabcut_rect_mask(img, [*x, *y, *width, *height], *iterations);
            }
            MaskShapeSpec::Faces {
                min_score,
                expand_ratio,
            } => {
                let faces = crate::photo_algo::detect_faces_linear(img, *min_score);
                let exp = expand_ratio.clamp(0.5, 2.0);
                for f in faces {
                    let cx = f.rect[0] + f.rect[2] * 0.5;
                    let cy = f.rect[1] + f.rect[3] * 0.5;
                    let rx = (f.rect[2] * 0.5 * exp).max(2.0);
                    let ry = (f.rect[3] * 0.5 * exp).max(2.0);
                    for py in 0..h {
                        let dy = (py as f32 + 0.5 - cy) / ry;
                        let row = py * w;
                        for px in 0..w {
                            let dx = (px as f32 + 0.5 - cx) / rx;
                            let d = dx.hypot(dy);
                            let v = 1.0 - smoothstep_f32(0.75, 1.0, d);
                            layer_buf[row + px] = layer_buf[row + px].max(v);
                        }
                    }
                }
            }
        }

        for k in 0..n {
            let mut v = layer_buf[k];
            if layer.invert {
                v = 1.0 - v;
            }
            v *= layer_op;
            if l_idx == 0 {
                mask[k] = v;
            } else {
                mask[k] = match layer.combine {
                    MaskCombineOp::Add => (mask[k] + v).clamp(0.0, 1.0),
                    MaskCombineOp::Subtract => (mask[k] - v).clamp(0.0, 1.0),
                    MaskCombineOp::Intersect => (mask[k] * v).clamp(0.0, 1.0),
                };
            }
        }
    }

    if spec.feather_px > 0 {
        let r = (spec.feather_px as usize).min(48);
        mask = box_mean_f32(&mask, w, h, r);
        mask = box_mean_f32(&mask, w, h, (r / 2).max(1));
    }

    let global_op = spec.opacity.clamp(0.0, 1.0);
    for m in &mut mask {
        let v = if spec.invert { 1.0 - *m } else { *m };
        *m = (v * global_op).clamp(0.0, 1.0);
    }
    mask
}

// ============================================================================
// 2. Mertens Multi-Exposure HDR Fusion (Contrast + Saturation + Well-Exposedness)
// ============================================================================

/// Fuses 2..=8 exposure-bracketed images of identical dimensions using Mertens–Kautz–Van Reeth
/// multi-scale exposure fusion (contrast, saturation, and well-exposedness weights with smoothed
/// weight maps for zero seams or halos).
pub fn fuse_exposure_bracket_mertens(brackets: &[LinearImageF32]) -> ZStudioResult<LinearImageF32> {
    if brackets.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "HDR exposure fusion requires at least 1 image",
            "Pass 2 or more exposure-bracketed images of matching dimensions.",
        ));
    }
    let capped = &brackets[..brackets.len().min(MAX_HDR_BRACKETS)];
    if capped.len() == 1 {
        return Ok(capped[0].clone());
    }
    let w = capped[0].width as usize;
    let h = capped[0].height as usize;
    let n = w * h;
    for (idx, b) in capped.iter().enumerate().skip(1) {
        if b.width as usize != w || b.height as usize != h {
            return Err(ZStudioError::invalid_arg(
                format!(
                    "HDR bracket[{idx}] dimensions {}x{} do not match base {}x{}",
                    b.width, b.height, w, h
                ),
                "All exposure brackets must share the same pixel dimensions.",
            ));
        }
    }

    let mut weights: Vec<Vec<f32>> = Vec::with_capacity(capped.len());
    for img in capped {
        let mut srgb = vec![[0.0_f32; 3]; n];
        let mut gray = vec![0.0_f32; n];
        for (k, p) in img.pixels.iter().enumerate() {
            let sr = linear_to_srgb(p[0]);
            let sg = linear_to_srgb(p[1]);
            let sb = linear_to_srgb(p[2]);
            srgb[k] = [sr, sg, sb];
            gray[k] = 0.2126 * sr + 0.7152 * sg + 0.0722 * sb;
        }

        let mut wt = vec![0.0_f32; n];
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let k = row + x;
                let g = gray[k];
                // 1. Contrast via 4-neighbor Laplacian magnitude
                let gl = gray[row + x.saturating_sub(1)];
                let gr = gray[row + (x + 1).min(w - 1)];
                let gu = gray[y.saturating_sub(1) * w + x];
                let gd = gray[(y + 1).min(h - 1) * w + x];
                let contrast = (4.0 * g - gl - gr - gu - gd).abs();

                // 2. Saturation via RGB standard deviation
                let [r, grn, b] = srgb[k];
                let mean = (r + grn + b) / 3.0;
                let sat = (((r - mean).powi(2) + (grn - mean).powi(2) + (b - mean).powi(2)) / 3.0).sqrt();

                // 3. Well-exposedness Gaussian centered at 0.5 (sigma = 0.22)
                let well = |c: f32| -> f32 {
                    let d = (c - 0.5) / 0.22;
                    (-0.5 * d * d).exp()
                };
                let exposed = well(r) * well(grn) * well(b);

                wt[k] = (contrast + 0.02) * (sat + 0.05) * (exposed + 1e-4);
            }
        }
        weights.push(wt);
    }

    // Normalize per-pixel weights before true Burt–Adelson multi-band Laplacian pyramid fusion
    // (eliminates single-scale box-filter exposure halos around bright windows / silhouettes!).
    for k in 0..n {
        let mut w_sum = 0.0_f32;
        for wt in &weights {
            w_sum += wt[k];
        }
        if w_sum > 1e-7 {
            let inv = 1.0 / w_sum;
            for wt in &mut weights {
                wt[k] *= inv;
            }
        } else {
            let eq = 1.0 / capped.len() as f32;
            for wt in &mut weights {
                wt[k] = eq;
            }
        }
    }

    crate::photo_algo::blend_multiband_linear(capped, &weights, None)
}

// ============================================================================
// 3. Professional Photo Scopes (Histogram, RGB Parade, Waveform, Vectorscope)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhotoScopesReport {
    pub width: u32,
    pub height: u32,
    pub clipped_blacks_pct: f32,
    pub clipped_whites_pct: f32,
    pub dynamic_range_stops: f32,
    pub mean_chroma: f32,
    pub dominant_hue_deg: f32,
    pub r_mean: f32,
    pub g_mean: f32,
    pub b_mean: f32,
}

/// Computes BOTH `PhotoScopesReport` and `ImageHistogram` in a single parallel pass over a 32-bit
/// float linear image (zero temporary `RgbaImage` allocation, zero duplicate sRGB conversion!).
pub fn compute_photo_scopes_and_histogram(
    img: &LinearImageF32,
) -> (PhotoScopesReport, crate::photo_ops::ImageHistogram) {
    let n = img.pixels.len().max(1);
    let total_u64 = (img.width as u64).saturating_mul(img.height as u64).max(1);
    let threads = if img.pixels.len() < 32_768 {
        1
    } else {
        std::thread::available_parallelism()
            .map(|k| k.get())
            .unwrap_or(1)
            .clamp(1, super::MAX_STUDIO_WORKERS)
    };

    struct LocalScope {
        black_clip: usize,
        white_clip: usize,
        transparent: u64,
        sum_r: f64,
        sum_g: f64,
        sum_b: f64,
        sum_y: f64,
        sum_c: f64,
        hue_bins: [f64; 36],
        luma_hist: [u64; 256],
    }

    let accum_slice = |slice: &[[f32; 4]]| -> LocalScope {
        let mut s = LocalScope {
            black_clip: 0,
            white_clip: 0,
            transparent: 0,
            sum_r: 0.0,
            sum_g: 0.0,
            sum_b: 0.0,
            sum_y: 0.0,
            sum_c: 0.0,
            hue_bins: [0.0; 36],
            luma_hist: [0; 256],
        };
        for p in slice {
            if p[3] < (16.0 / 255.0) {
                s.transparent += 1;
            }
            let sr = linear_to_srgb(p[0]);
            let sg = linear_to_srgb(p[1]);
            let sb = linear_to_srgb(p[2]);
            s.sum_r += f64::from(sr);
            s.sum_g += f64::from(sg);
            s.sum_b += f64::from(sb);

            if sr <= 0.008 && sg <= 0.008 && sb <= 0.008 {
                s.black_clip += 1;
            }
            if sr >= 0.992 || sg >= 0.992 || sb >= 0.992 {
                s.white_clip += 1;
            }

            let y = (0.2126 * sr + 0.7152 * sg + 0.0722 * sb).clamp(0.0, 1.0);
            s.sum_y += f64::from(y);
            s.luma_hist[((y * 255.0 + 0.5) as usize).min(255)] += 1;

            let lab = linear_rgb_to_oklab([p[0], p[1], p[2]]);
            let c = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
            s.sum_c += f64::from(c);
            if c > 0.025 {
                let h = lab[2].atan2(lab[1]).to_degrees().rem_euclid(360.0);
                let hbin = ((h / 10.0) as usize).min(35);
                s.hue_bins[hbin] += f64::from(c);
            }
        }
        s
    };

    let merged = if threads <= 1 {
        accum_slice(&img.pixels)
    } else {
        let chunk = img.pixels.len().div_ceil(threads);
        let parts: Vec<LocalScope> = std::thread::scope(|sc| {
            let handles: Vec<_> = img
                .pixels
                .chunks(chunk)
                .map(|sl| sc.spawn(move || accum_slice(sl)))
                .collect();
            handles.into_iter().filter_map(|h| h.join().ok()).collect()
        });
        let mut total = LocalScope {
            black_clip: 0,
            white_clip: 0,
            transparent: 0,
            sum_r: 0.0,
            sum_g: 0.0,
            sum_b: 0.0,
            sum_y: 0.0,
            sum_c: 0.0,
            hue_bins: [0.0; 36],
            luma_hist: [0; 256],
        };
        for p in parts {
            total.black_clip += p.black_clip;
            total.white_clip += p.white_clip;
            total.transparent += p.transparent;
            total.sum_r += p.sum_r;
            total.sum_g += p.sum_g;
            total.sum_b += p.sum_b;
            total.sum_y += p.sum_y;
            total.sum_c += p.sum_c;
            for i in 0..36 {
                total.hue_bins[i] += p.hue_bins[i];
            }
            for i in 0..256 {
                total.luma_hist[i] += p.luma_hist[i];
            }
        }
        total
    };

    let pct_bin_u8 = |frac: f64| -> u8 {
        let target = ((n as f64) * frac).ceil() as u64;
        let mut acc = 0u64;
        for (i, &c) in merged.luma_hist.iter().enumerate() {
            acc += c;
            if acc >= target {
                return i as u8;
            }
        }
        255
    };
    let p02 = super::srgb_to_linear(f32::from(pct_bin_u8(0.02)) / 255.0).max(1e-4);
    let p98 = super::srgb_to_linear(f32::from(pct_bin_u8(0.98)) / 255.0).max(p02);
    let dr_stops = (p98 / p02).log2().clamp(0.0, 16.0);

    let dom_bin = merged
        .hue_bins
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .map(|(i, _)| i)
        .unwrap_or(0);

    let nf = n as f64;
    let tf = total_u64 as f64;
    let scopes = PhotoScopesReport {
        width: img.width,
        height: img.height,
        clipped_blacks_pct: ((merged.black_clip as f64 / nf) * 10000.0).round() as f32 / 100.0,
        clipped_whites_pct: ((merged.white_clip as f64 / nf) * 10000.0).round() as f32 / 100.0,
        dynamic_range_stops: (dr_stops * 100.0).round() as f32 / 100.0,
        mean_chroma: ((merged.sum_c / nf) * 1000.0).round() as f32 / 1000.0,
        dominant_hue_deg: (dom_bin as f32) * 10.0 + 5.0,
        r_mean: ((merged.sum_r / nf) * 1000.0).round() as f32 / 1000.0,
        g_mean: ((merged.sum_g / nf) * 1000.0).round() as f32 / 1000.0,
        b_mean: ((merged.sum_b / nf) * 1000.0).round() as f32 / 1000.0,
    };
    let hist = crate::photo_ops::ImageHistogram {
        width: img.width,
        height: img.height,
        mean_luma: ((merged.sum_y / tf) * 1000.0).round() as f32 / 1000.0,
        p01_luma: pct_bin_u8(0.01),
        p50_luma: pct_bin_u8(0.50),
        p99_luma: pct_bin_u8(0.99),
        transparent_ratio: (((merged.transparent as f64) / tf) * 1000.0).round() as f32 / 1000.0,
    };
    (scopes, hist)
}

/// Computes perceptual & technical scope diagnostics from a 32-bit float linear image
/// in parallel across bounded worker threads (zero lock contention).
pub fn compute_photo_scopes(img: &LinearImageF32) -> PhotoScopesReport {
    compute_photo_scopes_and_histogram(img).0
}

/// Renders a 3-panel 60/30/10 Zenko-themed visual scopes sheet (**RGB Parade** | **Luma Waveform** | **CbCr Vectorscope**).
pub fn render_scopes_rgba(
    img: &LinearImageF32,
    out_w: u32,
    out_h: u32,
    theme: &DocumentTheme,
) -> RgbaImage {
    let w = out_w.clamp(360, 1920) as usize;
    let h = out_h.clamp(160, 720) as usize;
    // Additive phosphor scopes (Parade, Waveform, Vectorscope) require a dark monitor surface.
    // When invoked under a light paper DocumentTheme, pull Zenko's dark Obsidian theme from the
    // canonical theme registry (zero hardcoded RGBs) so traces never saturate white-on-white.
    let surf_luma = 0.2126 * f32::from(theme.surface.r)
        + 0.7152 * f32::from(theme.surface.g)
        + 0.0722 * f32::from(theme.surface.b);
    let eff_theme = if surf_luma > 96.0 {
        zenko_zcraft::constants::resolve_theme(Some("obsidian_vermilion"))
    } else {
        theme
    };
    let bg = eff_theme.page_bg;
    let surf = eff_theme.surface;
    let border = eff_theme.border;
    let fg = eff_theme.ink_primary;
    let accent = eff_theme.accent;

    let mut pixels = vec![0u8; w * h * 4];
    for px in pixels.chunks_exact_mut(4) {
        px.copy_from_slice(&[bg.r, bg.g, bg.b, 255]);
    }

    let pad = 12usize;
    let panel_w = (w.saturating_sub(pad * 4)) / 3;
    let panel_h = h.saturating_sub(pad * 2);
    if panel_w < 32 || panel_h < 32 {
        return RgbaImage {
            width: w as u32,
            height: h as u32,
            pixels,
        };
    }

    // Draw 3 crisp dark surface panels + graticule guides
    for p_idx in 0..3 {
        let px0 = pad + p_idx * (panel_w + pad);
        let py0 = pad;
        for y in py0..(py0 + panel_h) {
            for x in px0..(px0 + panel_w) {
                let is_border =
                    x == px0 || x + 1 == px0 + panel_w || y == py0 || y + 1 == py0 + panel_h;
                let is_grid = p_idx < 2 && ((y - py0) == panel_h / 4 || (y - py0) == panel_h / 2 || (y - py0) == (panel_h * 3) / 4);
                let col = if is_border {
                    [border.r, border.g, border.b]
                } else if is_grid {
                    [
                        ((u16::from(surf.r) + u16::from(border.r)) / 2) as u8,
                        ((u16::from(surf.g) + u16::from(border.g)) / 2) as u8,
                        ((u16::from(surf.b) + u16::from(border.b)) / 2) as u8,
                    ]
                } else {
                    [surf.r, surf.g, surf.b]
                };
                let o = (y * w + x) * 4;
                pixels[o..o + 4].copy_from_slice(&[col[0], col[1], col[2], 255]);
            }
        }
    }

    // Draw Vectorscope circle + Rec.709 skin-tone I-line in panel 2
    let vx0 = pad + 2 * (panel_w + pad);
    let vcx = vx0 + panel_w / 2;
    let vcy = pad + panel_h / 2;
    let vrad = (panel_w.min(panel_h) as f32 * 0.44).max(16.0);
    for deg in 0..360 {
        let (s, c) = (deg as f32).to_radians().sin_cos();
        let rx = (vcx as f32 + c * vrad) as usize;
        let ry = (vcy as f32 - s * vrad) as usize;
        if rx < w && ry < h {
            let o = (ry * w + rx) * 4;
            pixels[o..o + 4].copy_from_slice(&[border.r, border.g, border.b, 255]);
        }
    }
    // Skin-tone I-line (approx 123 deg in CbCr)
    for step in 0..(vrad as usize) {
        let f = step as f32;
        let rx = (vcx as f32 - 0.54 * f) as usize;
        let ry = (vcy as f32 - 0.84 * f) as usize;
        if rx < w && ry < h {
            let o = (ry * w + rx) * 4;
            pixels[o..o + 4].copy_from_slice(&[accent.r, accent.g, accent.b, 255]);
        }
    }

    let mut plot_add = |x: usize, y: usize, rgb: [u8; 3], gain: f32| {
        if x >= w || y >= h {
            return;
        }
        let o = (y * w + x) * 4;
        for ch in 0..3 {
            let cur = f32::from(pixels[o + ch]);
            let add = f32::from(rgb[ch]) * gain;
            pixels[o + ch] = (cur + add).clamp(0.0, 255.0) as u8;
        }
    };

    // Sample pixels deterministically (stride keeps 4K scope rendering < 3ms)
    let sw = img.width as usize;
    let sh = img.height as usize;
    let step = ((sw * sh) / 65_536).max(1);
    let trace_gain = (0.16 * (step as f32).sqrt()).clamp(0.06, 0.45);
    let parade_third = (panel_w / 3).max(1);

    for idx in (0..(sw * sh)).step_by(step) {
        let sx = idx % sw;
        let p = img.pixels[idx];
        let sr = linear_to_srgb(p[0]);
        let sg = linear_to_srgb(p[1]);
        let sb = linear_to_srgb(p[2]);
        let luma = (0.2126 * sr + 0.7152 * sg + 0.0722 * sb).clamp(0.0, 1.0);

        let x_frac = (sx as f32) / (sw.max(1) as f32);

        // Panel 0: RGB Parade (R | G | B sub-columns)
        let rx = pad + ((x_frac * (parade_third - 1) as f32) as usize);
        let ry = pad + panel_h - 1 - ((sr * (panel_h - 1) as f32) as usize);
        plot_add(rx, ry, [235, 85, 70], trace_gain);

        let gx = pad + parade_third + ((x_frac * (parade_third - 1) as f32) as usize);
        let gy = pad + panel_h - 1 - ((sg * (panel_h - 1) as f32) as usize);
        plot_add(gx, gy, [90, 220, 120], trace_gain);

        let bx = pad + parade_third * 2 + ((x_frac * (parade_third - 1) as f32) as usize);
        let by = pad + panel_h - 1 - ((sb * (panel_h - 1) as f32) as usize);
        plot_add(bx, by, [95, 165, 245], trace_gain);

        // Panel 1: Luma Waveform
        let wx = pad + panel_w + pad + ((x_frac * (panel_w - 1) as f32) as usize);
        let wy = pad + panel_h - 1 - ((luma * (panel_h - 1) as f32) as usize);
        plot_add(wx, wy, [fg.r, fg.g, fg.b], trace_gain * 0.9);

        // Panel 2: Rec.709 CbCr Vectorscope
        let cb = -0.1146 * sr - 0.3854 * sg + 0.5 * sb;
        let cr = 0.5 * sr - 0.4542 * sg - 0.0458 * sb;
        let px = (vcx as f32 + cb * 2.0 * vrad) as usize;
        let py = (vcy as f32 - cr * 2.0 * vrad) as usize;
        plot_add(
            px,
            py,
            [
                (sr * 255.0) as u8,
                (sg * 255.0) as u8,
                (sb * 255.0) as u8,
            ],
            trace_gain * 1.15,
        );
    }

    RgbaImage {
        width: w as u32,
        height: h as u32,
        pixels,
    }
}
