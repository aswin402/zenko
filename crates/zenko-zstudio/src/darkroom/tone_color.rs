//! LightCraft-inspired Tone Recovery, Parametric Tone Curve, 8-Band OkLCh HSL Selective Color
//! Mixer (with skin-tone protection), 3-Way Luma-Qualified Color Grading Wheels, and Chroma-Key
//! Spill Suppression — all operating in scene-referred 32-bit float linear light.

use super::{
    LinearImageF32, hue_distance_deg, linear_rgb_to_oklab, oklab_to_linear_rgb,
    oklab_to_oklch, oklch_to_oklab, smoothstep_f32, srgb_u8_to_linear,
};
use crate::constants::Rgba8;
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

// ============================================================================
// 1. Highlights / Shadows / Whites / Blacks + 4-Split Parametric Tone Curve
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToneRecoverySpec {
    /// Highlight recovery/boost (`-1.0..=1.0`, negative recovers blown highlights).
    #[serde(default)]
    pub highlights: f32,
    /// Shadow lift/deepen (`-1.0..=1.0`, positive lifts crushed shadows cleanly).
    #[serde(default)]
    pub shadows: f32,
    /// White point stretch (`-1.0..=1.0`).
    #[serde(default)]
    pub whites: f32,
    /// Black point anchor (`-1.0..=1.0`).
    #[serde(default)]
    pub blacks: f32,
    /// Parametric region curve offsets (`-1.0..=1.0`) across 4 movable tonal splits.
    #[serde(default)]
    pub parametric_shadows: f32,
    #[serde(default)]
    pub parametric_darks: f32,
    #[serde(default)]
    pub parametric_lights: f32,
    #[serde(default)]
    pub parametric_highlights: f32,
    /// Movable split points in perceptual `[0.0..1.0]` tonal space (default `[0.25, 0.50, 0.75]`).
    #[serde(default = "default_tone_splits")]
    pub splits: [f32; 3],
}

fn default_tone_splits() -> [f32; 3] {
    [0.25, 0.50, 0.75]
}

impl Default for ToneRecoverySpec {
    fn default() -> Self {
        Self {
            highlights: 0.0,
            shadows: 0.0,
            whites: 0.0,
            blacks: 0.0,
            parametric_shadows: 0.0,
            parametric_darks: 0.0,
            parametric_lights: 0.0,
            parametric_highlights: 0.0,
            splits: default_tone_splits(),
        }
    }
}

/// Applies Lightroom/LightCraft-style tonal recovery & 4-region parametric curve while preserving
/// OkLCh perceptual hue and gently protecting saturation in recovered highlights.
/// Uses a 1025-entry sqrt-spaced luminance LUT + bounded row parallelism (zero per-pixel `powf`/`exp`).
pub fn apply_tone_recovery_f32(img: &mut LinearImageF32, spec: &ToneRecoverySpec) {
    let hl = spec.highlights.clamp(-1.0, 1.0);
    let sh = spec.shadows.clamp(-1.0, 1.0);
    let wh = spec.whites.clamp(-1.0, 1.0);
    let bl = spec.blacks.clamp(-1.0, 1.0);

    let ps = spec.parametric_shadows.clamp(-1.0, 1.0);
    let pd = spec.parametric_darks.clamp(-1.0, 1.0);
    let pl = spec.parametric_lights.clamp(-1.0, 1.0);
    let ph = spec.parametric_highlights.clamp(-1.0, 1.0);

    if hl.abs() <= 1e-4
        && sh.abs() <= 1e-4
        && wh.abs() <= 1e-4
        && bl.abs() <= 1e-4
        && ps.abs() <= 1e-4
        && pd.abs() <= 1e-4
        && pl.abs() <= 1e-4
        && ph.abs() <= 1e-4
    {
        return;
    }

    let s0 = spec.splits[0].clamp(0.08, 0.40);
    let s1 = spec.splits[1].clamp(s0 + 0.08, 0.75);
    let s2 = spec.splits[2].clamp(s1 + 0.08, 0.92);

    // Precompute exact 1D gain & black-lift LUT indexed by `u = sqrt(y / 4.0) in [0, 1]`.
    const LUT_STEPS: usize = 1024;
    let mut gain_lut = [1.0_f32; LUT_STEPS + 1];
    let mut lift_lut = [0.0_f32; LUT_STEPS + 1];
    let has_lift = bl > 0.01;
    let has_shoulder = hl < -0.05;

    let bell = |t: f32, center: f32, width: f32| -> f32 {
        let d = (t - center) / width.max(0.06);
        (-0.5 * d * d).exp()
    };
    for i in 0..=LUT_STEPS {
        let u = (i as f32) / (LUT_STEPS as f32);
        let y = 4.0 * u * u;
        let t = y.powf(1.0 / 2.2).clamp(0.0, 1.5);
        let w_shadows = 1.0 - smoothstep_f32(0.05, 0.70, t);
        let w_highlights = smoothstep_f32(0.30, 0.95, t);
        let w_blacks = (1.0 - smoothstep_f32(0.0, 0.28, t)).powi(2);
        let w_whites = smoothstep_f32(0.68, 1.0, t).powi(2);

        let ev_shift = sh * 2.25 * w_shadows
            + hl * 2.15 * w_highlights
            + bl * 1.05 * w_blacks
            + wh * 1.15 * w_whites;
        let para_ev = ps * 0.70 * bell(t, s0 * 0.5, s0 * 0.55)
            + pd * 0.65 * bell(t, 0.5 * (s0 + s1), (s1 - s0) * 0.65)
            + pl * 0.65 * bell(t, 0.5 * (s1 + s2), (s2 - s1) * 0.65)
            + ph * 0.70 * bell(t, 0.5 * (s2 + 1.0), (1.0 - s2) * 0.55);

        gain_lut[i] = 2.0_f32.powf((ev_shift + para_ev).clamp(-3.5, 3.5));
        if has_lift {
            lift_lut[i] = bl * 0.035 * w_blacks;
        }
    }

    let w = img.width as usize;
    let lut_max = LUT_STEPS as f32;
    let shoulder_k = 1.0 - hl;
    super::par_for_rows(&mut img.pixels, w, 128, |_, row| {
        for p in row {
            let r0 = p[0].max(0.0);
            let g0 = p[1].max(0.0);
            let b0 = p[2].max(0.0);
            let y = 0.2126 * r0 + 0.7152 * g0 + 0.0722 * b0;
            let u = (y * 0.25).clamp(0.0, 1.0).sqrt();
            let pos = u * lut_max;
            let idx = (pos as usize).min(LUT_STEPS - 1);
            let frac = pos - (idx as f32);
            let gain = gain_lut[idx] + (gain_lut[idx + 1] - gain_lut[idx]) * frac;

            let mut nr = r0 * gain;
            let mut ng = g0 * gain;
            let mut nb = b0 * gain;

            if has_lift {
                let lift = lift_lut[idx] + (lift_lut[idx + 1] - lift_lut[idx]) * frac;
                nr += lift;
                ng += lift;
                nb += lift;
            }

            if has_shoulder {
                let peak = nr.max(ng).max(nb);
                if peak > 1.0 {
                    let compress = 1.0 + (peak - 1.0) / (1.0 + (peak - 1.0) * shoulder_k);
                    let s = compress / peak;
                    nr *= s;
                    ng *= s;
                    nb *= s;
                }
            }

            p[0] = nr.max(0.0);
            p[1] = ng.max(0.0);
            p[2] = nb.max(0.0);
        }
    });
}

// ============================================================================
// 2. 8-Band OkLCh HSL Selective Color Mixer (with Skin-Tone Protection)
// ============================================================================

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct HslBandAdjust {
    /// Hue rotation in degrees (`-60..=60`).
    #[serde(default)]
    pub hue_deg: f32,
    /// Relative chroma/saturation adjustment (`-1.0..=1.0`).
    #[serde(default)]
    pub saturation: f32,
    /// Relative perceptual lightness adjustment (`-1.0..=1.0`).
    #[serde(default)]
    pub luminance: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HslColorMixerSpec {
    #[serde(default)]
    pub red: HslBandAdjust,
    #[serde(default)]
    pub orange: HslBandAdjust,
    #[serde(default)]
    pub yellow: HslBandAdjust,
    #[serde(default)]
    pub green: HslBandAdjust,
    #[serde(default)]
    pub cyan: HslBandAdjust,
    #[serde(default)]
    pub blue: HslBandAdjust,
    #[serde(default)]
    pub purple: HslBandAdjust,
    #[serde(default)]
    pub magenta: HslBandAdjust,
    /// Optional global vibrance with automatic OkLCh skin-tone band protection (`-1.0..=1.0`).
    #[serde(default)]
    pub skin_safe_vibrance: f32,
}

/// Declarative OkLCh center hues (degrees) and angular half-widths for the 8 perceptual color bands.
const OKLCH_BAND_TABLE: &[(f32, f32)] = &[
    (28.0, 28.0),  // 0: Red
    (58.0, 26.0),  // 1: Orange (skin-tone neighborhood)
    (102.0, 32.0), // 2: Yellow
    (145.0, 38.0), // 3: Green
    (195.0, 36.0), // 4: Cyan
    (255.0, 40.0), // 5: Blue
    (305.0, 34.0), // 6: Purple
    (348.0, 30.0), // 7: Magenta
];

/// Applies 8-band perceptual OkLCh selective hue/saturation/luminance shifts with smooth cosine
/// angular falloff and automatic neutral-gray & skin-tone protection.
pub fn apply_hsl_mixer_f32(img: &mut LinearImageF32, spec: &HslColorMixerSpec) {
    let bands = [
        spec.red,
        spec.orange,
        spec.yellow,
        spec.green,
        spec.cyan,
        spec.blue,
        spec.purple,
        spec.magenta,
    ];
    let vib = spec.skin_safe_vibrance.clamp(-1.0, 1.0);
    let active: Vec<(f32, f32, f32, f32, f32)> = OKLCH_BAND_TABLE
        .iter()
        .enumerate()
        .filter_map(|(idx, &(center, half_w))| {
            let b = bands[idx];
            let dh = b.hue_deg.clamp(-60.0, 60.0);
            let ds = b.saturation.clamp(-1.0, 1.0);
            let dl = b.luminance.clamp(-1.0, 1.0);
            if dh.abs() > 1e-4 || ds.abs() > 1e-4 || dl.abs() > 1e-4 {
                Some((center, half_w, dh, ds, dl))
            } else {
                None
            }
        })
        .collect();
    if active.is_empty() && vib.abs() <= 1e-4 {
        return;
    }

    let w = img.width as usize;
    let active_ref = active.as_slice();
    super::par_for_rows(&mut img.pixels, w, 128, |_, row| {
        for p in row {
            let lab = linear_rgb_to_oklab([p[0], p[1], p[2]]);
            let [mut l, mut c, mut h] = oklab_to_oklch(lab);

            let chroma_gate = smoothstep_f32(0.008, 0.045, c);
            if chroma_gate > 1e-4 && !active_ref.is_empty() {
                let mut dh = 0.0_f32;
                let mut ds = 0.0_f32;
                let mut dl = 0.0_f32;
                let mut w_sum = 0.0_f32;

                for &(center, half_w, b_dh, b_ds, b_dl) in active_ref {
                    let dist = hue_distance_deg(h, center);
                    if dist < half_w {
                        let wt = 0.5 * (1.0 + ((dist / half_w) * PI).cos());
                        dh += b_dh * wt;
                        ds += b_ds * wt;
                        dl += b_dl * wt;
                        w_sum += wt;
                    }
                }

                if w_sum > 1e-5 {
                    let inv_norm = 1.0 / w_sum.max(1.0);
                    h = (h + (dh * inv_norm) * chroma_gate).rem_euclid(360.0);
                    c = (c * (1.0 + (ds * inv_norm) * chroma_gate)).clamp(0.0, 0.42);
                    l = (l + (dl * inv_norm) * 0.22 * chroma_gate * l * (1.0 - l).max(0.15))
                        .clamp(0.0, 1.4);
                }
            }

            if vib.abs() > 1e-4 {
                let skin_dist = hue_distance_deg(h, 56.0);
                let skin_damp = if skin_dist < 24.0 {
                    0.35 + 0.65 * (skin_dist / 24.0)
                } else {
                    1.0
                };
                let sat_room = (1.0 - (c / 0.28).clamp(0.0, 1.0)).max(0.15);
                c = (c * (1.0 + vib * 0.75 * sat_room * skin_damp)).clamp(0.0, 0.42);
            }

            let out_rgb = oklab_to_linear_rgb(oklch_to_oklab([l, c, h]));
            p[0] = out_rgb[0];
            p[1] = out_rgb[1];
            p[2] = out_rgb[2];
        }
    });
}

// ============================================================================
// 3. 3-Way Luma-Qualified Color Grading Wheels (Shadows / Midtones / Highlights / Global)
// ============================================================================

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct ColorWheelAdjust {
    /// Wheel tint hue in OkLCh degrees (`0..360`).
    #[serde(default)]
    pub hue_deg: f32,
    /// Wheel tint intensity (`0.0..=1.0`).
    #[serde(default)]
    pub saturation: f32,
    /// Per-zone luminance offset (`-1.0..=1.0`).
    #[serde(default)]
    pub luminance: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColorWheelsSpec {
    #[serde(default)]
    pub shadows: ColorWheelAdjust,
    #[serde(default)]
    pub midtones: ColorWheelAdjust,
    #[serde(default)]
    pub highlights: ColorWheelAdjust,
    #[serde(default)]
    pub global: ColorWheelAdjust,
    /// Overlap width between shadows/midtones/highlights (`0.0..=1.0`, default `0.5`).
    #[serde(default = "default_half_f32")]
    pub blending: f32,
    /// Shifts the shadow/highlight split pivot (`-1.0..=1.0`, default `0.0`).
    #[serde(default)]
    pub balance: f32,
}

fn default_half_f32() -> f32 {
    0.5
}

impl Default for ColorWheelsSpec {
    fn default() -> Self {
        Self {
            shadows: ColorWheelAdjust::default(),
            midtones: ColorWheelAdjust::default(),
            highlights: ColorWheelAdjust::default(),
            global: ColorWheelAdjust::default(),
            blending: 0.5,
            balance: 0.0,
        }
    }
}

/// Applies LightCraft/Lightroom-style 3-way color grading wheels with luminance qualification,
/// balance pivot, blending smoothness, and perceptual OkLab tint injection.
pub fn apply_color_wheels_f32(img: &mut LinearImageF32, spec: &ColorWheelsSpec) {
    let blend = spec.blending.clamp(0.05, 1.0);
    let pivot = (0.5 + spec.balance.clamp(-1.0, 1.0) * 0.28).clamp(0.18, 0.82);

    let wheel_ab = |w: ColorWheelAdjust| -> (f32, f32, f32) {
        let sat = w.saturation.clamp(0.0, 1.0) * 0.12;
        let rad = w.hue_deg.to_radians();
        let (s, c) = rad.sin_cos();
        (sat * c, sat * s, w.luminance.clamp(-1.0, 1.0) * 0.18)
    };

    let (sa, sb, sl) = wheel_ab(spec.shadows);
    let (ma, mb, ml) = wheel_ab(spec.midtones);
    let (ha, hb, hl) = wheel_ab(spec.highlights);
    let (ga, gb, gl) = wheel_ab(spec.global);

    for p in &mut img.pixels {
        let mut lab = linear_rgb_to_oklab([p[0], p[1], p[2]]);
        let l = lab[0].clamp(0.0, 1.2);

        let spread = 0.16 + 0.34 * blend;
        let w_sh = 1.0 - smoothstep_f32((pivot - spread).max(0.0), (pivot + spread * 0.4).min(1.0), l);
        let w_hi = smoothstep_f32((pivot - spread * 0.4).max(0.0), (pivot + spread).min(1.0), l);
        let w_mid = (1.0 - w_sh - w_hi).max(0.0) + 4.0 * w_sh * w_hi * blend;

        // Protect pure black and pure white anchors from unnatural tinting
        let anchor_guard = smoothstep_f32(0.01, 0.08, l) * (1.0 - smoothstep_f32(0.94, 1.04, l));
        let da = (sa * w_sh + ma * w_mid + ha * w_hi + ga) * anchor_guard;
        let db = (sb * w_sh + mb * w_mid + hb * w_hi + gb) * anchor_guard;
        let dl = sl * w_sh + ml * w_mid + hl * w_hi + gl;

        lab[0] = (lab[0] + dl * (0.25 + 0.75 * l * (1.0 - l).max(0.1))).clamp(0.0, 1.4);
        lab[1] += da;
        lab[2] += db;

        let out = oklab_to_linear_rgb(lab);
        p[0] = out[0];
        p[1] = out[1];
        p[2] = out[2];
    }
}

// ============================================================================
// 4. Perceptual Chroma-Key with Automatic Green/Blue Spill Suppression
// ============================================================================

pub fn apply_chroma_key_despill_f32(
    img: &mut LinearImageF32,
    key: Rgba8,
    tolerance: f32,
    feather: f32,
    despill: f32,
) {
    let key_lin = [
        srgb_u8_to_linear(key.r),
        srgb_u8_to_linear(key.g),
        srgb_u8_to_linear(key.b),
    ];
    let key_lab = linear_rgb_to_oklab(key_lin);
    let tol = tolerance.clamp(0.01, 0.8);
    let fea = feather.clamp(0.005, 0.5);
    let ds = despill.clamp(0.0, 1.0);
    let green_dominant = key.g >= key.r && key.g >= key.b;

    for p in &mut img.pixels {
        let lab = linear_rgb_to_oklab([p[0], p[1], p[2]]);
        let dist = ((lab[0] - key_lab[0]).powi(2) * 0.25
            + (lab[1] - key_lab[1]).powi(2)
            + (lab[2] - key_lab[2]).powi(2))
        .sqrt();
        let alpha_keep = smoothstep_f32(tol, tol + fea, dist);
        p[3] *= alpha_keep;

        // Suppress color spill along semi-transparent edge fringes
        if ds > 1e-4 && alpha_keep > 0.01 {
            if green_dominant {
                let rb_avg = 0.5 * (p[0] + p[2]);
                if p[1] > rb_avg {
                    let excess = (p[1] - rb_avg) * ds;
                    p[1] -= excess;
                    p[0] += excess * 0.18;
                    p[2] += excess * 0.12;
                }
            } else {
                let rg_avg = 0.5 * (p[0] + p[1]);
                if p[2] > rg_avg {
                    let excess = (p[2] - rg_avg) * ds;
                    p[2] -= excess;
                    p[0] += excess * 0.15;
                    p[1] += excess * 0.15;
                }
            }
        }
    }
}
