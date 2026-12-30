//! End-to-End 32-Bit Scene-Referred Linear Photo Operations & `.cube` 3D LUT Baker.
//!
//! Eliminates mid-pipeline 8-bit sRGB quantization when chaining darkroom operations with
//! Curves, Levels, Auto-Levels, Adjust, ColorGrade, 3D LUTs, Blur, Sharpen, Vignette, Grain,
//! Duotone, Geometry, and 16-mode W3C Layer Compositing.

use crate::constants::{DEFAULT_CUBE_LUT_SIZE, MAX_CUBE_LUT_SIZE, MIN_CUBE_LUT_SIZE, Rgba8};
use crate::darkroom::{
    LinearImageF32, linear_luma, linear_rgb_to_oklab, linear_to_srgb, oklab_to_linear_rgb,
    srgb_to_linear, validate_darkroom_dims,
};
use crate::error::{ZStudioError, ZStudioResult};
use crate::photo_ops::{
    BlendMode, Lut3D, PHOTO_LUT_PRESETS, PhotoOp, RgbaImage, apply_photo_pipeline_f32, blend_rgb,
};
use crate::scene::ImageFit;
use crate::motion::StudioRng;
use zenko_zcraft::constants::DocumentTheme;

/// Declarative color-grade preset table (zero scattered magic tuples across 8-bit and 32-bit paths).
#[derive(Debug, Clone, Copy)]
pub struct ColorGradePresetDescriptor {
    pub id: &'static str,
    pub lift: [f32; 3],
    pub gamma: [f32; 3],
    pub gain: [f32; 3],
    pub sat_mul: f32,
    pub contrast_mul: f32,
}

pub const COLOR_GRADE_PRESET_TABLE: &[ColorGradePresetDescriptor] = &[
    ColorGradePresetDescriptor {
        id: "obsidian_cinema",
        lift: [-0.03, -0.015, 0.025],
        gamma: [0.0, 0.0, 0.0],
        gain: [0.06, 0.02, -0.03],
        sat_mul: 0.92,
        contrast_mul: 1.12,
    },
    ColorGradePresetDescriptor {
        id: "vermilion_warm",
        lift: [0.01, -0.01, -0.02],
        gamma: [0.03, 0.01, -0.02],
        gain: [0.08, 0.03, -0.05],
        sat_mul: 1.10,
        contrast_mul: 1.06,
    },
    ColorGradePresetDescriptor {
        id: "arctic_cool",
        lift: [-0.02, 0.0, 0.04],
        gamma: [-0.02, 0.01, 0.04],
        gain: [-0.03, 0.02, 0.08],
        sat_mul: 0.90,
        contrast_mul: 1.08,
    },
    ColorGradePresetDescriptor {
        id: "matte_film",
        lift: [0.045, 0.04, 0.038],
        gamma: [0.01, 0.005, 0.0],
        gain: [-0.04, -0.03, -0.02],
        sat_mul: 0.84,
        contrast_mul: 0.92,
    },
    ColorGradePresetDescriptor {
        id: "high_contrast_bw",
        lift: [-0.02, -0.02, -0.02],
        gamma: [0.0, 0.0, 0.0],
        gain: [0.08, 0.08, 0.08],
        sat_mul: 0.0,
        contrast_mul: 1.28,
    },
    ColorGradePresetDescriptor {
        id: "golden_hour",
        lift: [0.02, 0.005, -0.025],
        gamma: [0.04, 0.02, -0.03],
        gain: [0.10, 0.05, -0.06],
        sat_mul: 1.14,
        contrast_mul: 1.04,
    },
];

pub fn resolve_color_grade_preset(name: &str) -> Option<&'static ColorGradePresetDescriptor> {
    let low = name.trim().to_ascii_lowercase();
    COLOR_GRADE_PRESET_TABLE.iter().find(|p| p.id == low)
}

/// Converts linear RGB to sRGB while preserving HDR headroom above `1.0` via ratio scaling.
#[inline]
fn linear_to_srgb_hdr(c: f32) -> f32 {
    if c <= 0.0 {
        0.0
    } else if c <= 1.0 {
        linear_to_srgb(c)
    } else {
        // Smooth linear continuation above SDR white so specular highlights survive curves/LUTs.
        1.0 + (c - 1.0) * 0.439_58
    }
}

/// Inverts `linear_to_srgb_hdr` back into scene-referred linear light.
#[inline]
fn srgb_to_linear_hdr(c: f32) -> f32 {
    if c <= 0.0 {
        0.0
    } else if c <= 1.0 {
        srgb_to_linear(c)
    } else {
        1.0 + (c - 1.0) / 0.439_58
    }
}

// ── 1024-Entry Monotone Cubic Spline Curves (Zero 8-Bit Stepping) ────────────

const CURVE_LUT_LEN: usize = 1024;

pub fn build_curve_lut_f32(points: &[[f32; 2]]) -> Vec<f32> {
    let mut lut = vec![0.0_f32; CURVE_LUT_LEN];
    let mut pts: Vec<[f32; 2]> = points
        .iter()
        .map(|&[x, y]| [x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)])
        .collect();
    pts.sort_by(|a, b| a[0].total_cmp(&b[0]));
    pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-4);

    if pts.is_empty() {
        for (i, slot) in lut.iter_mut().enumerate() {
            *slot = (i as f32) / ((CURVE_LUT_LEN - 1) as f32);
        }
        return lut;
    }
    if pts[0][0] > 0.0 {
        pts.insert(0, [0.0, pts[0][1]]);
    }
    if let Some(&last) = pts.last()
        && last[0] < 1.0
    {
        pts.push([1.0, last[1]]);
    }

    let n = pts.len();
    if n == 1 {
        lut.fill(pts[0][1]);
        return lut;
    }

    let mut d = vec![0.0_f32; n - 1];
    let mut h = vec![0.0_f32; n - 1];
    for i in 0..(n - 1) {
        h[i] = (pts[i + 1][0] - pts[i][0]).max(1e-6);
        d[i] = (pts[i + 1][1] - pts[i][1]) / h[i];
    }
    let mut m = vec![0.0_f32; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..(n - 1) {
        m[i] = if d[i - 1] * d[i] <= 0.0 {
            0.0
        } else {
            0.5 * (d[i - 1] + d[i])
        };
    }
    for i in 0..(n - 1) {
        if d[i].abs() < 1e-6 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
        } else {
            let alpha = m[i] / d[i];
            let beta = m[i + 1] / d[i];
            let norm = alpha.hypot(beta);
            if norm > 3.0 {
                let tau = 3.0 / norm;
                m[i] = tau * alpha * d[i];
                m[i + 1] = tau * beta * d[i];
            }
        }
    }

    let mut seg = 0usize;
    let inv_max = 1.0 / ((CURVE_LUT_LEN - 1) as f32);
    for (i, slot) in lut.iter_mut().enumerate() {
        let x = (i as f32) * inv_max;
        while seg + 1 < n - 1 && x > pts[seg + 1][0] {
            seg += 1;
        }
        let t = ((x - pts[seg][0]) / h[seg]).clamp(0.0, 1.0);
        let t2 = t * t;
        let t3 = t2 * t;
        let y = (2.0 * t3 - 3.0 * t2 + 1.0) * pts[seg][1]
            + (t3 - 2.0 * t2 + t) * h[seg] * m[seg]
            + (-2.0 * t3 + 3.0 * t2) * pts[seg + 1][1]
            + (t3 - t2) * h[seg] * m[seg + 1];
        *slot = y.clamp(0.0, 1.0);
    }
    lut
}

#[inline]
fn sample_curve_lut_f32(lut: &[f32], x: f32) -> f32 {
    if x <= 0.0 {
        return lut.first().copied().unwrap_or(0.0);
    }
    if x >= 1.0 {
        let top = lut.last().copied().unwrap_or(1.0);
        return top + (x - 1.0);
    }
    let pos = x * ((lut.len().saturating_sub(1)) as f32);
    let idx = (pos.floor() as usize).min(lut.len().saturating_sub(2));
    let frac = pos - (idx as f32);
    lut[idx] * (1.0 - frac) + lut[idx + 1] * frac
}

pub fn apply_curves_linear_f32(
    img: &mut LinearImageF32,
    rgb: Option<&[[f32; 2]]>,
    r: Option<&[[f32; 2]]>,
    g: Option<&[[f32; 2]]>,
    b: Option<&[[f32; 2]]>,
) {
    let lut_rgb = rgb.map(build_curve_lut_f32);
    let lut_r = r.map(build_curve_lut_f32);
    let lut_g = g.map(build_curve_lut_f32);
    let lut_b = b.map(build_curve_lut_f32);

    for px in &mut img.pixels {
        let mut sr = linear_to_srgb_hdr(px[0]);
        let mut sg = linear_to_srgb_hdr(px[1]);
        let mut sb = linear_to_srgb_hdr(px[2]);
        if let Some(ref l) = lut_rgb {
            sr = sample_curve_lut_f32(l, sr);
            sg = sample_curve_lut_f32(l, sg);
            sb = sample_curve_lut_f32(l, sb);
        }
        if let Some(ref l) = lut_r {
            sr = sample_curve_lut_f32(l, sr);
        }
        if let Some(ref l) = lut_g {
            sg = sample_curve_lut_f32(l, sg);
        }
        if let Some(ref l) = lut_b {
            sb = sample_curve_lut_f32(l, sb);
        }
        px[0] = srgb_to_linear_hdr(sr);
        px[1] = srgb_to_linear_hdr(sg);
        px[2] = srgb_to_linear_hdr(sb);
    }
}

// ── Levels & 4096-Bin Auto-Levels in Float ───────────────────────────────────

pub fn apply_levels_linear_f32(
    img: &mut LinearImageF32,
    in_black: f32,
    in_white: f32,
    gamma: f32,
    out_black: f32,
    out_white: f32,
) {
    let ib = in_black.clamp(0.0, 0.99);
    let iw = in_white.clamp(ib + 0.01, 1.0);
    let inv_span = 1.0 / (iw - ib);
    let inv_gamma = 1.0 / gamma.clamp(0.1, 10.0);
    let ob = out_black.clamp(0.0, 1.0);
    let ow = out_white.clamp(0.0, 1.0);

    for px in &mut img.pixels {
        for c in px.iter_mut().take(3) {
            let s = linear_to_srgb_hdr(*c);
            let mapped = if s <= 1.0 {
                let norm = ((s - ib) * inv_span).clamp(0.0, 1.0);
                ob + norm.powf(inv_gamma) * (ow - ob)
            } else {
                ow + (s - 1.0) * inv_span
            };
            *c = srgb_to_linear_hdr(mapped);
        }
    }
}

pub fn apply_auto_levels_linear_f32(img: &mut LinearImageF32, clip_percent: f32) {
    const BINS: usize = 4096;
    let frac = (clip_percent.clamp(0.0, 15.0) / 100.0) as f64;
    let mut bins = vec![[0u64; 3]; BINS];
    let mut opaque_total = 0u64;

    for px in &img.pixels {
        if px[3] < 0.06 {
            continue;
        }
        for c in 0..3 {
            let u = linear_to_srgb(px[c]);
            let bi = ((u * ((BINS - 1) as f32)).round() as usize).min(BINS - 1);
            bins[bi][c] += 1;
        }
        opaque_total += 1;
    }
    if opaque_total == 0 {
        return;
    }

    let pct = |ch: usize, f: f64| -> f32 {
        let target = ((opaque_total as f64) * f.clamp(0.0, 1.0)).floor() as u64;
        let mut acc = 0u64;
        for (i, row) in bins.iter().enumerate() {
            acc += row[ch];
            if acc >= target {
                return (i as f32) / ((BINS - 1) as f32);
            }
        }
        1.0
    };

    let lo = [pct(0, frac), pct(1, frac), pct(2, frac)];
    let span = [
        (pct(0, 1.0 - frac) - lo[0]).max(0.02),
        (pct(1, 1.0 - frac) - lo[1]).max(0.02),
        (pct(2, 1.0 - frac) - lo[2]).max(0.02),
    ];

    for px in &mut img.pixels {
        for c in 0..3 {
            let s = linear_to_srgb_hdr(px[c]);
            let mapped = ((s - lo[c]) / span[c]).max(0.0);
            px[c] = srgb_to_linear_hdr(mapped);
        }
    }
}

// ── Fused Linear + Oklab Adjustments, Color Grade & 3D LUTs ──────────────────

#[allow(clippy::too_many_arguments)]
pub fn adjust_linear_f32(
    img: &mut LinearImageF32,
    exposure: f32,
    brightness: f32,
    contrast: f32,
    saturation: f32,
    vibrance: f32,
    temperature: f32,
    tint: f32,
    gamma: f32,
    hue_deg: f32,
) {
    // True optical exposure in scene-referred linear light (preserves specular headroom > 1.0).
    let lin_exp_mul = 2.0_f32.powf(exposure.clamp(-4.0, 4.0));
    let bright = brightness.clamp(-1.0, 1.0);
    let cont = 1.0 + contrast.clamp(-0.95, 2.0);
    let sat = (1.0 + saturation.clamp(-1.0, 2.0)).max(0.0);
    let vib = vibrance.clamp(-1.0, 1.5);
    let temp = temperature.clamp(-1.0, 1.0) * 0.045;
    let tint_shift = tint.clamp(-1.0, 1.0) * 0.045;
    let inv_gamma = 1.0 / gamma.clamp(0.2, 5.0);
    let (sin_h, cos_h) = hue_deg.to_radians().sin_cos();
    let needs_srgb_tone =
        bright.abs() > 1e-4 || (cont - 1.0).abs() > 1e-4 || (inv_gamma - 1.0).abs() > 1e-4;
    let needs_oklab = saturation.abs() > 1e-4
        || vibrance.abs() > 1e-4
        || temperature.abs() > 1e-4
        || tint.abs() > 1e-4
        || hue_deg.abs() > 1e-4;

    for px in &mut img.pixels {
        let mut rgb = [
            (px[0] * lin_exp_mul).max(0.0),
            (px[1] * lin_exp_mul).max(0.0),
            (px[2] * lin_exp_mul).max(0.0),
        ];

        if needs_srgb_tone {
            for c in &mut rgb {
                let mut s = (linear_to_srgb_hdr(*c) + bright - 0.5) * cont + 0.5;
                s = s.max(0.0);
                if (inv_gamma - 1.0).abs() > 1e-4 {
                    s = s.powf(inv_gamma);
                }
                *c = srgb_to_linear_hdr(s);
            }
        }

        if needs_oklab {
            let peak = rgb[0].max(rgb[1]).max(rgb[2]);
            let hdr_scale = if peak > 1.0 { peak } else { 1.0 };
            let scaled = [rgb[0] / hdr_scale, rgb[1] / hdr_scale, rgb[2] / hdr_scale];
            let mut lab = linear_rgb_to_oklab(scaled);
            if hue_deg.abs() > 1e-4 {
                let na = lab[1] * cos_h - lab[2] * sin_h;
                let nb = lab[1] * sin_h + lab[2] * cos_h;
                lab[1] = na;
                lab[2] = nb;
            }
            let chroma = lab[1].hypot(lab[2]);
            let vib_mul = 1.0 + vib * (1.0 - (chroma / 0.25).clamp(0.0, 1.0));
            let c_mul = (sat * vib_mul).max(0.0);
            lab[1] = lab[1] * c_mul + tint_shift;
            lab[2] = lab[2] * c_mul + temp;
            let out = oklab_to_linear_rgb(lab);
            rgb = [
                out[0] * hdr_scale,
                out[1] * hdr_scale,
                out[2] * hdr_scale,
            ];
        }

        px[0] = rgb[0];
        px[1] = rgb[1];
        px[2] = rgb[2];
    }
}

pub fn apply_color_grade_linear_f32(
    img: &mut LinearImageF32,
    lift: [f32; 3],
    gamma: [f32; 3],
    gain: [f32; 3],
    preset: Option<&str>,
    strength: f32,
) -> ZStudioResult<()> {
    let s = strength.clamp(0.0, 1.0);
    if s <= 1e-4 {
        return Ok(());
    }

    let (eff_lift, eff_gamma, eff_gain, sat_mul, contrast_mul) = match preset
        .map(str::trim)
        .filter(|p| !p.is_empty())
    {
        Some(name) => {
            let desc = resolve_color_grade_preset(name).ok_or_else(|| {
                ZStudioError::invalid_arg(
                    format!("unknown color grade preset `{name}`"),
                    format!("Valid presets: {}", PHOTO_LUT_PRESETS.join(", ")),
                )
            })?;
            (
                desc.lift,
                desc.gamma,
                desc.gain,
                desc.sat_mul,
                desc.contrast_mul,
            )
        }
        None => ([0.0; 3], [0.0; 3], [0.0; 3], 1.0, 1.0),
    };

    let l_vec = [
        eff_lift[0] + lift[0],
        eff_lift[1] + lift[1],
        eff_lift[2] + lift[2],
    ];
    let g_vec = [
        (1.0 + eff_gamma[0] + gamma[0]).clamp(0.25, 3.0),
        (1.0 + eff_gamma[1] + gamma[1]).clamp(0.25, 3.0),
        (1.0 + eff_gamma[2] + gamma[2]).clamp(0.25, 3.0),
    ];
    let hi_vec = [
        (1.0 + eff_gain[0] + gain[0]).clamp(0.2, 2.5),
        (1.0 + eff_gain[1] + gain[1]).clamp(0.2, 2.5),
        (1.0 + eff_gain[2] + gain[2]).clamp(0.2, 2.5),
    ];

    for px in &mut img.pixels {
        let orig_lin = [px[0], px[1], px[2]];
        let orig_s = [
            linear_to_srgb_hdr(orig_lin[0]),
            linear_to_srgb_hdr(orig_lin[1]),
            linear_to_srgb_hdr(orig_lin[2]),
        ];
        let mut c_s = [0.0_f32; 3];
        for i in 0..3 {
            let v = if orig_s[i] <= 1.0 {
                (orig_s[i] * hi_vec[i] + l_vec[i] * (1.0 - orig_s[i])).clamp(0.0, 1.0)
            } else {
                orig_s[i] * hi_vec[i]
            };
            let gv = v.max(0.0).powf(1.0 / g_vec[i]);
            c_s[i] = ((gv - 0.5) * contrast_mul + 0.5).max(0.0);
        }
        let mut graded_lin = [
            srgb_to_linear_hdr(c_s[0]),
            srgb_to_linear_hdr(c_s[1]),
            srgb_to_linear_hdr(c_s[2]),
        ];
        if (sat_mul - 1.0).abs() > 1e-4 {
            let peak = graded_lin[0].max(graded_lin[1]).max(graded_lin[2]);
            let hdr_scale = if peak > 1.0 { peak } else { 1.0 };
            let mut lab = linear_rgb_to_oklab([
                graded_lin[0] / hdr_scale,
                graded_lin[1] / hdr_scale,
                graded_lin[2] / hdr_scale,
            ]);
            lab[1] *= sat_mul;
            lab[2] *= sat_mul;
            let out = oklab_to_linear_rgb(lab);
            graded_lin = [
                out[0] * hdr_scale,
                out[1] * hdr_scale,
                out[2] * hdr_scale,
            ];
        }
        let inv = 1.0 - s;
        px[0] = orig_lin[0] * inv + graded_lin[0] * s;
        px[1] = orig_lin[1] * inv + graded_lin[1] * s;
        px[2] = orig_lin[2] * inv + graded_lin[2] * s;
    }
    Ok(())
}

/// Evaluates an Adobe/DaVinci `.cube` 3D LUT in float sRGB space with exact 6-tetrahedra
/// interpolation while preserving linear HDR highlight scale above SDR white.
pub fn apply_lut3d_linear_f32(img: &mut LinearImageF32, lut: &Lut3D, strength: f32) {
    let s = strength.clamp(0.0, 1.0);
    if s <= 1e-4 {
        return;
    }
    let inv = 1.0 - s;
    for px in &mut img.pixels {
        let peak = px[0].max(px[1]).max(px[2]);
        let hdr_scale = if peak > 1.0 { peak } else { 1.0 };
        let srgb_in = [
            linear_to_srgb(px[0] / hdr_scale),
            linear_to_srgb(px[1] / hdr_scale),
            linear_to_srgb(px[2] / hdr_scale),
        ];
        let mapped_srgb = lut.lookup_tetrahedral(srgb_in);
        let mapped_lin = [
            srgb_to_linear(mapped_srgb[0]) * hdr_scale,
            srgb_to_linear(mapped_srgb[1]) * hdr_scale,
            srgb_to_linear(mapped_srgb[2]) * hdr_scale,
        ];
        px[0] = px[0] * inv + mapped_lin[0] * s;
        px[1] = px[1] * inv + mapped_lin[1] * s;
        px[2] = px[2] * inv + mapped_lin[2] * s;
    }
}

// ── O(W*H) Separable 3-Pass Float Box-Gaussian Blur & Unsharp Mask ───────────

fn boxes_for_gauss_f32(sigma: f32) -> [usize; 3] {
    let nf = 3.0_f32;
    let w_ideal = ((12.0 * sigma * sigma / nf) + 1.0).sqrt();
    let mut wl = w_ideal.floor() as usize;
    if wl % 2 == 0 {
        wl = wl.saturating_sub(1);
    }
    wl = wl.max(1);
    let wu = wl + 2;
    let m_ideal =
        (12.0 * sigma * sigma - nf * (wl as f32) * (wl as f32) - 4.0 * nf * (wl as f32) - 3.0 * nf)
            / (-4.0 * (wl as f32) - 4.0);
    let m = m_ideal.round().clamp(0.0, nf) as usize;
    let mut out = [0usize; 3];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = (if i < m { wl } else { wu }) / 2;
    }
    out
}

pub fn gaussian_blur_linear_f32(img: &mut LinearImageF32, radius: f32) {
    let r = radius.clamp(0.0, 96.0);
    if r < 0.4 || img.width < 2 || img.height < 2 {
        return;
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let boxes = boxes_for_gauss_f32(r);
    let mut scratch = vec![[0.0_f32; 4]; img.pixels.len()];

    for b_rad in boxes {
        if b_rad == 0 {
            continue;
        }
        box_blur_h_f32(&img.pixels, &mut scratch, w, h, b_rad);
        box_blur_v_f32(&scratch, &mut img.pixels, w, h, b_rad);
    }
}

fn box_blur_h_f32(src: &[[f32; 4]], dst: &mut [[f32; 4]], w: usize, _h: usize, r: usize) {
    let inv_diam = 1.0 / ((r * 2 + 1) as f64);
    crate::darkroom::par_for_rows(dst, w, 128, |y, dst_row| {
        let srow = &src[y * w..(y + 1) * w];
        let first = srow[0];
        let last = srow[w - 1];
        let mut acc = [
            f64::from(first[0]) * (r as f64 + 1.0),
            f64::from(first[1]) * (r as f64 + 1.0),
            f64::from(first[2]) * (r as f64 + 1.0),
            f64::from(first[3]) * (r as f64 + 1.0),
        ];
        for x in 1..=r {
            let p = srow[x.min(w - 1)];
            for c in 0..4 {
                acc[c] += f64::from(p[c]);
            }
        }
        for (x, slot) in dst_row.iter_mut().enumerate() {
            *slot = [
                (acc[0] * inv_diam) as f32,
                (acc[1] * inv_diam) as f32,
                (acc[2] * inv_diam) as f32,
                (acc[3] * inv_diam) as f32,
            ];
            let add_p = if x + r + 1 < w { srow[x + r + 1] } else { last };
            let sub_p = if x >= r { srow[x - r] } else { first };
            for c in 0..4 {
                acc[c] += f64::from(add_p[c]) - f64::from(sub_p[c]);
            }
        }
    });
}

fn box_blur_v_f32(src: &[[f32; 4]], dst: &mut [[f32; 4]], w: usize, h: usize, r: usize) {
    let inv_diam = 1.0 / ((r * 2 + 1) as f64);
    crate::darkroom::par_for_row_bands(dst, w, 128, |y_start, band| {
        let band_rows = band.len() / w;
        if band_rows == 0 {
            return;
        }
        let mut col_sum = vec![[0.0_f64; 4]; w];
        for dy in -(r as isize)..=(r as isize) {
            let cy = (y_start as isize + dy).clamp(0, (h - 1) as isize) as usize;
            let srow = &src[cy * w..(cy + 1) * w];
            for x in 0..w {
                for c in 0..4 {
                    col_sum[x][c] += f64::from(srow[x][c]);
                }
            }
        }
        let first_dst = &mut band[0..w];
        for x in 0..w {
            first_dst[x] = [
                (col_sum[x][0] * inv_diam) as f32,
                (col_sum[x][1] * inv_diam) as f32,
                (col_sum[x][2] * inv_diam) as f32,
                (col_sum[x][3] * inv_diam) as f32,
            ];
        }
        for dy in 1..band_rows {
            let y = y_start + dy;
            let add_y = (y + r).min(h - 1);
            let sub_y = y.saturating_sub(r + 1);
            let add_row = &src[add_y * w..(add_y + 1) * w];
            let sub_row = &src[sub_y * w..(sub_y + 1) * w];
            let dst_row = &mut band[dy * w..(dy + 1) * w];
            for x in 0..w {
                let s = &mut col_sum[x];
                for c in 0..4 {
                    s[c] += f64::from(add_row[x][c]) - f64::from(sub_row[x][c]);
                }
                dst_row[x] = [
                    (s[0] * inv_diam) as f32,
                    (s[1] * inv_diam) as f32,
                    (s[2] * inv_diam) as f32,
                    (s[3] * inv_diam) as f32,
                ];
            }
        }
    });
}

pub fn unsharp_mask_linear_f32(
    img: &mut LinearImageF32,
    amount: f32,
    radius: f32,
    threshold: f32,
) {
    let amt = amount.clamp(0.0, 4.0);
    if amt <= 1e-4 {
        return;
    }
    let mut blurred = img.clone();
    gaussian_blur_linear_f32(&mut blurred, radius.clamp(0.5, 16.0));
    let thresh = threshold.clamp(0.0, 0.5);

    for (orig, blur) in img.pixels.iter_mut().zip(blurred.pixels.iter()) {
        for c in 0..3 {
            let os = linear_to_srgb_hdr(orig[c]);
            let bs = linear_to_srgb_hdr(blur[c]);
            let diff = os - bs;
            if diff.abs() >= thresh {
                orig[c] = srgb_to_linear_hdr((os + diff * amt).max(0.0));
            }
        }
    }
}

// ── Vignette, Grain, Duotone, Rounded Corners, Border, Chroma Key ───────────

pub fn apply_vignette_linear_f32(img: &mut LinearImageF32, strength: f32, softness: f32) {
    let st = strength.clamp(0.0, 1.0);
    if st <= 1e-4 {
        return;
    }
    let soft = softness.clamp(0.05, 1.0);
    let cx = img.width as f32 * 0.5;
    let cy = img.height as f32 * 0.5;
    let inv_rx = 1.0 / cx.max(1.0);
    let inv_ry = 1.0 / cy.max(1.0);
    let inner = (1.0 - soft).clamp(0.0, 0.95);
    let inv_denom = 1.0 / (1.42 - inner).max(0.05);
    let w = img.width as usize;

    crate::darkroom::par_for_rows(&mut img.pixels, w, 128, |y, row| {
        let ny = (y as f32 + 0.5 - cy) * inv_ry;
        let ny2 = ny * ny;
        for (x, p) in row.iter_mut().enumerate() {
            let nx = (x as f32 + 0.5 - cx) * inv_rx;
            let d = (nx * nx + ny2).sqrt();
            let t = ((d - inner) * inv_denom).clamp(0.0, 1.0);
            let smooth = t * t * (3.0 - 2.0 * t);
            let factor = (1.0 - st * smooth).max(0.0);
            let lin_factor = factor * factor;
            p[0] *= lin_factor;
            p[1] *= lin_factor;
            p[2] *= lin_factor;
        }
    });
}

pub fn apply_film_grain_linear_f32(img: &mut LinearImageF32, amount: f32, seed: u64) {
    let amt = amount.clamp(0.0, 0.6);
    if amt <= 1e-4 {
        return;
    }
    let mut rng = StudioRng::new(seed ^ 0x4752_4149);
    for p in &mut img.pixels {
        if p[3] <= 1e-5 {
            continue;
        }
        let n = (rng.next_f32() + rng.next_f32() - 1.0) * amt;
        let s = [
            linear_to_srgb_hdr(p[0]),
            linear_to_srgb_hdr(p[1]),
            linear_to_srgb_hdr(p[2]),
        ];
        let luma = (0.299 * s[0] + 0.587 * s[1] + 0.114 * s[2]).clamp(0.0, 1.0);
        let delta = n * (1.0 - 0.45 * (2.0 * luma - 1.0).abs());
        p[0] = srgb_to_linear_hdr((s[0] + delta).max(0.0));
        p[1] = srgb_to_linear_hdr((s[1] + delta).max(0.0));
        p[2] = srgb_to_linear_hdr((s[2] + delta).max(0.0));
    }
}

pub fn apply_duotone_linear_f32(
    img: &mut LinearImageF32,
    dark: Rgba8,
    light: Rgba8,
    accent: Option<Rgba8>,
    strength: f32,
) {
    let s = strength.clamp(0.0, 1.0);
    if s <= 1e-4 {
        return;
    }
    let to_lin = |c: Rgba8| -> [f32; 3] {
        [
            srgb_to_linear(f32::from(c.r) / 255.0),
            srgb_to_linear(f32::from(c.g) / 255.0),
            srgb_to_linear(f32::from(c.b) / 255.0),
        ]
    };
    let d_lin = to_lin(dark);
    let l_lin = to_lin(light);
    let m_lin = accent.map(to_lin);
    let lerp3 = |a: [f32; 3], b: [f32; 3], t: f32| -> [f32; 3] {
        let u = t.clamp(0.0, 1.0);
        let inv = 1.0 - u;
        [
            a[0] * inv + b[0] * u,
            a[1] * inv + b[1] * u,
            a[2] * inv + b[2] * u,
        ]
    };
    let inv_s = 1.0 - s;

    for p in &mut img.pixels {
        let luma_srgb = linear_to_srgb(linear_luma([p[0], p[1], p[2]]));
        let target = match m_lin {
            Some(mid) => {
                if luma_srgb < 0.5 {
                    lerp3(d_lin, mid, luma_srgb * 2.0)
                } else {
                    lerp3(mid, l_lin, (luma_srgb - 0.5) * 2.0)
                }
            }
            None => lerp3(d_lin, l_lin, luma_srgb),
        };
        p[0] = p[0] * inv_s + target[0] * s;
        p[1] = p[1] * inv_s + target[1] * s;
        p[2] = p[2] * inv_s + target[2] * s;
    }
}

pub fn apply_rounded_corners_linear_f32(img: &mut LinearImageF32, radius_px: f32) {
    let r = radius_px.clamp(0.0, (img.width.min(img.height) as f32) * 0.5);
    if r < 0.5 {
        return;
    }
    let hw = img.width as f32 * 0.5;
    let hh = img.height as f32 * 0.5;
    let bx = hw - r;
    let by = hh - r;

    for y in 0..img.height {
        let py = (y as f32 + 0.5 - hh).abs() - by;
        let row = (y as usize) * (img.width as usize);
        for x in 0..img.width {
            let px_c = (x as f32 + 0.5 - hw).abs() - bx;
            let sdf = px_c.max(0.0).hypot(py.max(0.0)) + px_c.max(py).min(0.0) - r;
            if sdf > -0.75 {
                let cov = (0.5 - sdf).clamp(0.0, 1.0);
                img.pixels[row + (x as usize)][3] *= cov;
            }
        }
    }
}

pub fn add_border_linear_f32(
    img: &LinearImageF32,
    width_px: u32,
    color: Rgba8,
    radius_px: Option<f32>,
) -> ZStudioResult<LinearImageF32> {
    if width_px == 0 {
        return Ok(img.clone());
    }
    let nw = img.width.saturating_add(width_px.saturating_mul(2));
    let nh = img.height.saturating_add(width_px.saturating_mul(2));
    validate_darkroom_dims(nw, nh)?;
    let fill = [
        srgb_to_linear(f32::from(color.r) / 255.0),
        srgb_to_linear(f32::from(color.g) / 255.0),
        srgb_to_linear(f32::from(color.b) / 255.0),
        f32::from(color.a) / 255.0,
    ];
    let mut out = LinearImageF32 {
        width: nw,
        height: nh,
        pixels: vec![fill; (nw as usize) * (nh as usize)],
    };
    composite_layer_linear_f32(
        &mut out,
        img,
        width_px as i32,
        width_px as i32,
        1.0,
        BlendMode::Normal,
    );
    if let Some(rad) = radius_px {
        apply_rounded_corners_linear_f32(&mut out, rad);
    }
    Ok(out)
}

pub fn apply_chroma_key_linear_f32(
    img: &mut LinearImageF32,
    key: Rgba8,
    tolerance: f32,
    feather: f32,
) {
    let tol = tolerance.clamp(0.01, 0.8);
    let feath = feather.clamp(0.005, 0.5);
    let k_lab = linear_rgb_to_oklab([
        srgb_to_linear(f32::from(key.r) / 255.0),
        srgb_to_linear(f32::from(key.g) / 255.0),
        srgb_to_linear(f32::from(key.b) / 255.0),
    ]);
    for p in &mut img.pixels {
        let p_lab = linear_rgb_to_oklab([p[0], p[1], p[2]]);
        let dist = ((p_lab[0] - k_lab[0]).powi(2)
            + (p_lab[1] - k_lab[1]).powi(2)
            + (p_lab[2] - k_lab[2]).powi(2))
        .sqrt();
        if dist <= tol {
            p[3] = 0.0;
        } else if dist < tol + feath {
            let t = (dist - tol) / feath;
            let smooth = t * t * (3.0 - 2.0 * t);
            p[3] *= smooth;
        }
    }
}

// ── 16-Mode W3C Layer Compositing in 32-Bit Float ────────────────────────────

/// Composites `src` onto `dst` at `(offset_x, offset_y)` in 32-bit float using all 16 W3C/Photoshop
/// blend modes (evaluating perceptual sRGB blend functions cleanly while preserving linear output).
pub fn composite_layer_linear_f32(
    dst: &mut LinearImageF32,
    src: &LinearImageF32,
    offset_x: i32,
    offset_y: i32,
    opacity: f32,
    mode: BlendMode,
) {
    let op = opacity.clamp(0.0, 1.0);
    if op <= 1e-5 {
        return;
    }
    let dw = dst.width as i32;
    let dh = dst.height as i32;
    let sw = src.width as i32;
    let sh = src.height as i32;
    let x0 = offset_x.max(0);
    let y0 = offset_y.max(0);
    let x1 = (offset_x + sw).min(dw);
    let y1 = (offset_y + sh).min(dh);
    if x0 >= x1 || y0 >= y1 {
        return;
    }

    for dy in y0..y1 {
        let sy = (dy - offset_y) as usize;
        let s_row = sy * (src.width as usize);
        let d_row = (dy as usize) * (dst.width as usize);
        for dx in x0..x1 {
            let sx = (dx - offset_x) as usize;
            let sp = src.pixels[s_row + sx];
            let sa = (sp[3] * op).clamp(0.0, 1.0);
            if sa <= 1e-5 {
                continue;
            }
            let dp = &mut dst.pixels[d_row + (dx as usize)];
            let da = dp[3].clamp(0.0, 1.0);
            let out_a = sa + da * (1.0 - sa);
            if out_a <= 1e-6 {
                *dp = [0.0, 0.0, 0.0, 0.0];
                continue;
            }

            if matches!(mode, BlendMode::Normal) {
                let inv_sa = 1.0 - sa;
                dp[0] = (sp[0] * sa + dp[0] * da * inv_sa) / out_a;
                dp[1] = (sp[1] * sa + dp[1] * da * inv_sa) / out_a;
                dp[2] = (sp[2] * sa + dp[2] * da * inv_sa) / out_a;
                dp[3] = out_a;
                continue;
            }

            let sb = (
                linear_to_srgb(sp[0]),
                linear_to_srgb(sp[1]),
                linear_to_srgb(sp[2]),
            );
            let db = (
                linear_to_srgb(dp[0]),
                linear_to_srgb(dp[1]),
                linear_to_srgb(dp[2]),
            );
            let (br, bg, bb) = blend_rgb(mode, db, sb);
            let bm = [srgb_to_linear(br), srgb_to_linear(bg), srgb_to_linear(bb)];

            let w_b = da * (1.0 - sa);
            let w_s = sa * (1.0 - da);
            let w_m = da * sa;
            dp[0] = (w_b * dp[0] + w_s * sp[0] + w_m * bm[0]) / out_a;
            dp[1] = (w_b * dp[1] + w_s * sp[1] + w_m * bm[1]) / out_a;
            dp[2] = (w_b * dp[2] + w_s * sp[2] + w_m * bm[2]) / out_a;
            dp[3] = out_a;
        }
    }
}

// ── Linear-Light Geometry: Resize, Crop, Trim, 90° Rotate, Flip ─────────────

pub fn resize_linear_f32(
    img: &LinearImageF32,
    target_w: u32,
    target_h: u32,
    fit: Option<ImageFit>,
) -> ZStudioResult<LinearImageF32> {
    validate_darkroom_dims(target_w, target_h)?;
    if img.width == target_w && img.height == target_h {
        return Ok(img.clone());
    }
    if let Some(mode) = fit {
        let sw = f64::from(img.width);
        let sh = f64::from(img.height);
        let tw = f64::from(target_w);
        let th = f64::from(target_h);
        match mode {
            ImageFit::Contain => {
                let scale = (tw / sw).min(th / sh);
                let rw = ((sw * scale).round() as u32).clamp(1, target_w);
                let rh = ((sh * scale).round() as u32).clamp(1, target_h);
                let scaled = resize_linear_quality(img, rw, rh)?;
                let mut canvas = LinearImageF32 {
                    width: target_w,
                    height: target_h,
                    pixels: vec![[0.0, 0.0, 0.0, 0.0]; (target_w as usize) * (target_h as usize)],
                };
                let ox = ((target_w - rw) / 2) as i32;
                let oy = ((target_h - rh) / 2) as i32;
                composite_layer_linear_f32(&mut canvas, &scaled, ox, oy, 1.0, BlendMode::Normal);
                return Ok(canvas);
            }
            ImageFit::Cover => {
                let scale = (tw / sw).max(th / sh);
                let rw = ((sw * scale).round() as u32).max(target_w);
                let rh = ((sh * scale).round() as u32).max(target_h);
                let scaled = resize_linear_quality(img, rw, rh)?;
                let cx = (rw - target_w) / 2;
                let cy = (rh - target_h) / 2;
                return crop_linear_f32(&scaled, cx, cy, target_w, target_h);
            }
        }
    }
    resize_linear_quality(img, target_w, target_h)
}

fn resize_linear_quality(
    img: &LinearImageF32,
    dw: u32,
    dh: u32,
) -> ZStudioResult<LinearImageF32> {
    validate_darkroom_dims(dw, dh)?;
    let sw = img.width as usize;
    let sh = img.height as usize;
    let dw_i = dw as usize;
    let dh_i = dh as usize;
    let mut out = vec![[0.0_f32; 4]; dw_i * dh_i];
    let sx_ratio = (sw as f64) / (dw_i as f64);
    let sy_ratio = (sh as f64) / (dh_i as f64);

    if sx_ratio > 1.25 || sy_ratio > 1.25 {
        for dy in 0..dh_i {
            let y0 = ((dy as f64) * sy_ratio).floor() as usize;
            let y1 = ((((dy + 1) as f64) * sy_ratio).ceil() as usize).clamp(y0 + 1, sh);
            for dx in 0..dw_i {
                let x0 = ((dx as f64) * sx_ratio).floor() as usize;
                let x1 = ((((dx + 1) as f64) * sx_ratio).ceil() as usize).clamp(x0 + 1, sw);
                let mut sum = [0.0_f64; 4];
                let mut cnt = 0.0_f64;
                for y in y0..y1 {
                    let row = y * sw;
                    for x in x0..x1 {
                        let p = img.pixels[row + x];
                        for c in 0..4 {
                            sum[c] += f64::from(p[c]);
                        }
                        cnt += 1.0;
                    }
                }
                let inv = 1.0 / cnt.max(1.0);
                out[dy * dw_i + dx] = [
                    (sum[0] * inv) as f32,
                    (sum[1] * inv) as f32,
                    (sum[2] * inv) as f32,
                    (sum[3] * inv) as f32,
                ];
            }
        }
    } else {
        for dy in 0..dh_i {
            let sy = ((dy as f64 + 0.5) * sy_ratio - 0.5).clamp(0.0, (sh.saturating_sub(1)) as f64);
            let y0 = sy.floor() as usize;
            let y1 = (y0 + 1).min(sh - 1);
            let fy = (sy - (y0 as f64)) as f32;
            let iy = 1.0 - fy;
            for dx in 0..dw_i {
                let sx =
                    ((dx as f64 + 0.5) * sx_ratio - 0.5).clamp(0.0, (sw.saturating_sub(1)) as f64);
                let x0 = sx.floor() as usize;
                let x1 = (x0 + 1).min(sw - 1);
                let fx = (sx - (x0 as f64)) as f32;
                let ix = 1.0 - fx;
                let p00 = img.pixels[y0 * sw + x0];
                let p10 = img.pixels[y0 * sw + x1];
                let p01 = img.pixels[y1 * sw + x0];
                let p11 = img.pixels[y1 * sw + x1];
                let mut res = [0.0_f32; 4];
                for c in 0..4 {
                    let top = p00[c] * ix + p10[c] * fx;
                    let bot = p01[c] * ix + p11[c] * fx;
                    res[c] = top * iy + bot * fy;
                }
                out[dy * dw_i + dx] = res;
            }
        }
    }
    Ok(LinearImageF32 {
        width: dw,
        height: dh,
        pixels: out,
    })
}

pub fn crop_linear_f32(
    img: &LinearImageF32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
) -> ZStudioResult<LinearImageF32> {
    if x >= img.width || y >= img.height {
        return Err(ZStudioError::invalid_arg(
            format!(
                "crop origin ({x}, {y}) outside {}x{} image",
                img.width, img.height
            ),
            "Ensure crop x < width and y < height.",
        ));
    }
    let cw = w.min(img.width - x);
    let ch = h.min(img.height - y);
    validate_darkroom_dims(cw, ch)?;
    let mut out = vec![[0.0_f32; 4]; (cw as usize) * (ch as usize)];
    for row in 0..(ch as usize) {
        let src_start = ((y as usize) + row) * (img.width as usize) + (x as usize);
        let dst_start = row * (cw as usize);
        out[dst_start..dst_start + (cw as usize)]
            .copy_from_slice(&img.pixels[src_start..src_start + (cw as usize)]);
    }
    Ok(LinearImageF32 {
        width: cw,
        height: ch,
        pixels: out,
    })
}

pub fn trim_linear_f32(
    img: &LinearImageF32,
    tolerance: u8,
    padding: u32,
) -> ZStudioResult<LinearImageF32> {
    let Some(&bg) = img.pixels.first() else {
        return Ok(img.clone());
    };
    let tol = f32::from(tolerance) / 255.0;
    let bg_s = [
        linear_to_srgb(bg[0]),
        linear_to_srgb(bg[1]),
        linear_to_srgb(bg[2]),
        bg[3],
    ];
    let mut min_x = img.width;
    let mut min_y = img.height;
    let mut max_x = 0u32;
    let mut max_y = 0u32;

    for y in 0..img.height {
        let row = (y as usize) * (img.width as usize);
        for x in 0..img.width {
            let p = img.pixels[row + (x as usize)];
            let matches_bg = if bg_s[3] <= tol {
                p[3] <= tol
            } else {
                (linear_to_srgb(p[0]) - bg_s[0]).abs() <= tol
                    && (linear_to_srgb(p[1]) - bg_s[1]).abs() <= tol
                    && (linear_to_srgb(p[2]) - bg_s[2]).abs() <= tol
                    && (p[3] - bg_s[3]).abs() <= tol
            };
            if !matches_bg {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if min_x > max_x || min_y > max_y {
        return Ok(img.clone());
    }
    let cx = min_x.saturating_sub(padding);
    let cy = min_y.saturating_sub(padding);
    let ex = (max_x + 1 + padding).min(img.width);
    let ey = (max_y + 1 + padding).min(img.height);
    crop_linear_f32(img, cx, cy, ex - cx, ey - cy)
}

pub fn rotate_90s_linear_f32(img: &LinearImageF32, degrees: i32) -> ZStudioResult<LinearImageF32> {
    let turns = degrees.rem_euclid(360) / 90;
    let w = img.width as usize;
    let h = img.height as usize;
    match turns {
        0 => Ok(img.clone()),
        1 => {
            let mut out = vec![[0.0_f32; 4]; w * h];
            for y in 0..h {
                for x in 0..w {
                    out[x * h + (h - 1 - y)] = img.pixels[y * w + x];
                }
            }
            Ok(LinearImageF32 {
                width: img.height,
                height: img.width,
                pixels: out,
            })
        }
        2 => {
            let mut out = vec![[0.0_f32; 4]; w * h];
            for y in 0..h {
                for x in 0..w {
                    out[(h - 1 - y) * w + (w - 1 - x)] = img.pixels[y * w + x];
                }
            }
            Ok(LinearImageF32 {
                width: img.width,
                height: img.height,
                pixels: out,
            })
        }
        _ => {
            let mut out = vec![[0.0_f32; 4]; w * h];
            for y in 0..h {
                for x in 0..w {
                    out[(w - 1 - x) * h + y] = img.pixels[y * w + x];
                }
            }
            Ok(LinearImageF32 {
                width: img.height,
                height: img.width,
                pixels: out,
            })
        }
    }
}

pub fn flip_linear_f32(img: &mut LinearImageF32, horizontal: bool, vertical: bool) {
    let w = img.width as usize;
    let h = img.height as usize;
    if horizontal {
        for y in 0..h {
            let row = y * w;
            for x in 0..(w / 2) {
                img.pixels.swap(row + x, row + (w - 1 - x));
            }
        }
    }
    if vertical {
        for y in 0..(h / 2) {
            let a = y * w;
            let b = (h - 1 - y) * w;
            for x in 0..w {
                img.pixels.swap(a + x, b + x);
            }
        }
    }
}

/// Returns `true` if a `PhotoOp` is purely point-wise color grading (safe to bake into a 3D LUT).
pub fn is_lut_bakeable_op(op: &PhotoOp) -> bool {
    matches!(
        op,
        PhotoOp::ToneRecovery { .. }
            | PhotoOp::HslMixer { .. }
            | PhotoOp::ColorWheels { .. }
            | PhotoOp::Adjust { .. }
            | PhotoOp::Curves { .. }
            | PhotoOp::Levels { .. }
            | PhotoOp::ColorGrade { .. }
            | PhotoOp::LutCube { .. }
            | PhotoOp::Duotone { .. }
    )
}

/// Bakes a color-grading `PhotoOp` pipeline into an industry-standard Adobe/DaVinci `.cube` 3D LUT
/// (`size` in `17..=65`, default `33`) by passing an exact identity RGB lattice through the
/// 32-bit float linear darkroom pipeline.
pub fn bake_ops_to_cube_lut(
    ops: &[PhotoOp],
    theme: &DocumentTheme,
    size: Option<usize>,
    title: &str,
) -> ZStudioResult<String> {
    let n = size
        .unwrap_or(DEFAULT_CUBE_LUT_SIZE)
        .clamp(MIN_CUBE_LUT_SIZE, MAX_CUBE_LUT_SIZE);
    let color_ops: Vec<PhotoOp> = ops.iter().filter(|o| is_lut_bakeable_op(o)).cloned().collect();
    if color_ops.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "no point-wise color grading ops found to bake into `.cube` 3D LUT",
            "Include at least one of: `tone_recovery`, `hsl_mixer`, `color_wheels`, `adjust`, `curves`, `levels`, `color_grade`, `lut_cube`, or `duotone`.",
        ));
    }

    let total = n * n * n;
    let inv = 1.0 / ((n - 1) as f32);
    let mut lattice = Vec::with_capacity(total);
    // Adobe .cube canonical ordering: R varies fastest, then G, then B.
    for b in 0..n {
        let bf = srgb_to_linear((b as f32) * inv);
        for g in 0..n {
            let gf = srgb_to_linear((g as f32) * inv);
            for r in 0..n {
                let rf = srgb_to_linear((r as f32) * inv);
                lattice.push([rf, gf, bf, 1.0]);
            }
        }
    }

    let lin_lattice = LinearImageF32 {
        width: (n * n) as u32,
        height: n as u32,
        pixels: lattice,
    };
    let (graded, _) = apply_photo_pipeline_f32(lin_lattice, &color_ops, theme)?;

    let clean_title: String = title
        .chars()
        .filter(|c| !matches!(c, '"' | '\r' | '\n'))
        .take(96)
        .collect();
    let mut out = String::with_capacity(total * 28 + 128);
    out.push_str("# Generated by Zenko ZStudio 32-bit Linear Darkroom\n");
    out.push_str(&format!("TITLE \"{clean_title}\"\n"));
    out.push_str(&format!("LUT_3D_SIZE {n}\n"));
    out.push_str("DOMAIN_MIN 0.0 0.0 0.0\n");
    out.push_str("DOMAIN_MAX 1.0 1.0 1.0\n");
    for p in &graded.pixels {
        use std::fmt::Write;
        let sr = linear_to_srgb(p[0]).clamp(0.0, 1.0);
        let sg = linear_to_srgb(p[1]).clamp(0.0, 1.0);
        let sb = linear_to_srgb(p[2]).clamp(0.0, 1.0);
        let _ = writeln!(out, "{sr:.6} {sg:.6} {sb:.6}");
    }
    Ok(out)
}

/// Converts an `RgbaImage` directly to `LinearImageF32` (helper for overlays).
pub fn rgba_overlay_to_linear(img: &RgbaImage) -> LinearImageF32 {
    LinearImageF32::from_rgba8(img)
}
