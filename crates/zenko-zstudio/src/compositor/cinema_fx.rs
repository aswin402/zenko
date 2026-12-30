//! Unified 32-bit Linear-Light Cinema VFX, Adjustment Layers, Auto Color Match,
//! Track Mattes, 2.5D Perspective Card Homography Warps, and Echo Trails.
//!
//! Zero external dependencies, zero regex, zero `.unwrap()`/`.expect()` in production paths.

use crate::compositor::{
    COLOR_MATCH_MAX_SKIN_HUE_DEG, COLOR_MATCH_SAMPLE_MAX_DIM, MAX_ECHO_COUNT,
    MAX_PERSPECTIVE_TILT_DEG, MAX_VFX_STACK_OPS,
};
use crate::constants::Rgba8;
use crate::darkroom::{
    LinearImageF32, hue_distance_deg, linear_luma, linear_rgb_to_oklab, linear_to_srgb,
    oklab_to_linear_rgb, oklab_to_oklch, smoothstep_f32, srgb_to_linear,
};
use crate::error::{ZStudioError, ZStudioResult};
use crate::motion::{StudioRng, fbm_2d};
use crate::photo_ops::{BlendMode, PhotoOp, apply_photo_pipeline_f32, blend_rgb};
use serde::{Deserialize, Serialize};
use vello_cpu::kurbo::{Affine, BezPath};
use vello_cpu::{Level, Pixmap, RenderContext, RenderSettings, Resources};
use zenko_zcraft::constants::DocumentTheme;

/// Track Matte modulation modes (EffectCraft parity — works with any sibling matte layer).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackMatteKind {
    #[default]
    Alpha,
    AlphaInverted,
    Luma,
    LumaInverted,
}

/// Echo trail compositing operator (EffectCraft `Echo` parity).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EchoOperator {
    #[default]
    Add,
    Screen,
    Max,
    CompositeFront,
    CompositeBack,
}

/// Temporal Echo trail parameters for motion-graphics scenes & video.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EchoSpec {
    /// Number of trailing echoes (`1..=16`).
    #[serde(default = "default_echo_count")]
    pub count: u8,
    /// Time offset between echoes in seconds (negative trails behind, positive leads ahead).
    #[serde(default = "default_echo_delay")]
    pub delay_sec: f32,
    /// Initial intensity of the first echo (`0.0..=2.0`, default `0.75`).
    #[serde(default = "default_echo_intensity")]
    pub starting_intensity: f32,
    /// Geometric decay factor per echo (`0.05..=0.98`, default `0.62`).
    #[serde(default = "default_echo_decay")]
    pub decay: f32,
    #[serde(default)]
    pub operator: EchoOperator,
}

impl Default for EchoSpec {
    fn default() -> Self {
        Self {
            count: default_echo_count(),
            delay_sec: default_echo_delay(),
            starting_intensity: default_echo_intensity(),
            decay: default_echo_decay(),
            operator: EchoOperator::Add,
        }
    }
}

/// 2.5D Planar Perspective Card transform parameters (tilts any 2D group/card cleanly in 3D space).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Perspective25DSpec {
    /// Pitch tilt around X axis in degrees (`-78..=78`).
    #[serde(default)]
    pub rotate_x_deg: f32,
    /// Yaw tilt around Y axis in degrees (`-78..=78`).
    #[serde(default)]
    pub rotate_y_deg: f32,
    /// In-plane roll around Z axis in degrees.
    #[serde(default)]
    pub rotate_z_deg: f32,
    /// Vertical field of view in degrees (`15..=110`, default `42`).
    #[serde(default = "default_fov_deg")]
    pub fov_deg: f32,
    /// Depth push along Z in pixels (`> 0` pushes farther away, `< 0` brings closer).
    #[serde(default)]
    pub translate_z_px: f32,
    /// Subtle directional specular sheen across tilted cards (`0.0..=1.0`).
    #[serde(default)]
    pub lighting_sheen: f32,
}

impl Default for Perspective25DSpec {
    fn default() -> Self {
        Self {
            rotate_x_deg: 0.0,
            rotate_y_deg: 0.0,
            rotate_z_deg: 0.0,
            fov_deg: default_fov_deg(),
            translate_z_px: 0.0,
            lighting_sheen: 0.0,
        }
    }
}

impl Perspective25DSpec {
    pub fn is_identity(&self) -> bool {
        self.rotate_x_deg.abs() < 1e-3
            && self.rotate_y_deg.abs() < 1e-3
            && self.rotate_z_deg.abs() < 1e-3
            && self.translate_z_px.abs() < 1e-2
    }
}

/// Compact Oklab 3-band color signature extracted from a reference frame for `AutoColorMatch`
/// (FilmCraft `color_match.rs` inspired).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ColorMatchStats {
    pub shadow_lab: [f32; 3],
    pub mid_lab: [f32; 3],
    pub high_lab: [f32; 3],
    pub mean_chroma: f32,
    pub skin_hue_deg: Option<f32>,
    pub skin_weight: f32,
}

impl Default for ColorMatchStats {
    fn default() -> Self {
        Self {
            shadow_lab: [0.20, 0.0, 0.0],
            mid_lab: [0.52, 0.0, 0.0],
            high_lab: [0.85, 0.0, 0.0],
            mean_chroma: 0.06,
            skin_hue_deg: None,
            skin_weight: 0.0,
        }
    }
}

/// Declarative linear-light Cinema VFX & Color Grading operation usable in motion timelines,
/// `SceneNode::AdjustmentLayer`, and `PhotoOp::CinemaFx`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum CinemaFxOp {
    /// Linear-light bloom + warm crimson-orange photographic film halation scatter.
    GlowHalation {
        #[serde(default = "default_glow_threshold")]
        threshold: f32,
        #[serde(default = "default_glow_radius")]
        radius: f32,
        #[serde(default = "default_glow_intensity")]
        intensity: f32,
        #[serde(default = "default_halation_strength")]
        halation_strength: f32,
        #[serde(default)]
        halation_tint: Option<String>,
    },
    /// Radial or directional RGB channel separation in linear light.
    ChromaticAberration {
        #[serde(default = "default_ca_amount")]
        amount_px: f32,
        #[serde(default)]
        angle_deg: f32,
        #[serde(default = "default_true_fx")]
        radial: bool,
    },
    /// Deterministic seeded digital glitch (horizontal block tears, RGB split, scanline jitter).
    DigitalGlitch {
        #[serde(default = "default_glitch_amount")]
        amount: f32,
        #[serde(default = "default_glitch_block")]
        block_size: u32,
        #[serde(default = "default_glitch_split")]
        rgb_split_px: f32,
        #[serde(default = "default_glitch_scanline")]
        scanline_jitter: f32,
        #[serde(default = "default_fx_seed")]
        seed: u64,
    },
    /// Multi-octave Simplex fBm turbulent UV displacement warp (EffectCraft parity).
    TurbulentDisplace {
        #[serde(default = "default_disp_amount")]
        amount_px: f32,
        #[serde(default = "default_disp_scale")]
        scale: f32,
        #[serde(default)]
        evolution: f32,
        #[serde(default = "default_disp_octaves")]
        octaves: u8,
        #[serde(default = "default_fx_seed")]
        seed: u64,
    },
    /// Directional linear-light motion blur with two-pass factorization for large radii.
    DirectionalBlur {
        #[serde(default = "default_dir_blur_len")]
        length_px: f32,
        #[serde(default)]
        angle_deg: f32,
        #[serde(default = "default_blur_samples")]
        samples: u8,
    },
    /// Radial zoom and/or rotational spin blur centered at normalized `(cx, cy)`.
    RadialZoomBlur {
        #[serde(default = "default_half_fx")]
        cx: f32,
        #[serde(default = "default_half_fx")]
        cy: f32,
        #[serde(default = "default_zoom_blur_strength")]
        strength: f32,
        #[serde(default)]
        spin_deg: f32,
        #[serde(default = "default_blur_samples")]
        samples: u8,
    },
    /// FilmCraft Ultra Key: Y'CbCr chroma projection + matte choke/soften + spill suppression.
    UltraKey {
        #[serde(default = "default_key_color")]
        color: String,
        #[serde(default = "default_key_tol")]
        tolerance: f32,
        #[serde(default = "default_key_soft")]
        softness: f32,
        #[serde(default)]
        choke_px: f32,
        #[serde(default = "default_key_despill")]
        despill: f32,
        #[serde(default = "default_true_fx")]
        bg_luma_preserve: bool,
    },
    /// FilmCraft Logo Cutout: gamut-edge unmultiplication extracting crisp alpha from solid backgrounds.
    LogoCutout {
        #[serde(default = "default_white_bg")]
        bg_color: String,
        #[serde(default = "default_cutout_tol")]
        tolerance: f32,
        #[serde(default = "default_cutout_soft")]
        softness: f32,
    },
    /// FilmCraft Auto Color Match: 10-parameter Oklab Levenberg-Marquardt shot match with skin protection.
    AutoColorMatch {
        reference: ColorMatchStats,
        #[serde(default = "default_one_fx")]
        strength: f32,
        #[serde(default = "default_true_fx")]
        skin_protect: bool,
    },
    /// Direct 32-bit bridge to any LightCraft `darkroom/` or `photo_ops` operation (ColorWheels,
    /// ToneRecovery, HslMixer, LutCube, ColorGrade, ClarityDehaze, Denoise, ProVignette, CrystalGrain, etc.).
    Darkroom {
        #[serde(alias = "effect")]
        photo_op: Box<PhotoOp>,
    },
    /// FilmCraft / DaVinci HSL Secondary Qualifier with denoised matte & targeted color grading.
    HslSecondary {
        hue_center_deg: f32,
        #[serde(default = "default_hsl_hue_width")]
        hue_width_deg: f32,
        #[serde(default)]
        sat_min: f32,
        #[serde(default = "default_one_fx")]
        sat_max: f32,
        #[serde(default)]
        luma_min: f32,
        #[serde(default = "default_one_fx")]
        luma_max: f32,
        #[serde(default = "default_hsl_feather")]
        feather: f32,
        #[serde(default = "default_hsl_denoise")]
        denoise_radius: u32,
        #[serde(default)]
        hue_shift_deg: f32,
        #[serde(default = "default_one_fx")]
        sat_scale: f32,
        #[serde(default = "default_one_fx")]
        luma_gain: f32,
        #[serde(default)]
        temperature: f32,
        #[serde(default)]
        invert: bool,
    },
    /// FilmCraft Alpha Edge Light Wrap bleeding bright background glow over keyed foreground edges.
    LightWrap {
        #[serde(default = "default_lightwrap_rad")]
        radius_px: f32,
        #[serde(default = "default_lightwrap_int")]
        intensity: f32,
        #[serde(default = "default_white_bg")]
        bg_color: String,
        #[serde(default)]
        desaturate: f32,
    },
    /// ITU-R BT.2390 EETF HDR -> SDR Cinema Tone Mapper (ST.2084 PQ Hermite knee + gamut compression).
    Bt2390HdrToneMap {
        #[serde(default = "default_hdr_src_peak")]
        src_peak_nits: f32,
        #[serde(default = "default_hdr_dst_peak")]
        dst_peak_nits: f32,
        #[serde(default = "default_true_fx")]
        gamut_compress: bool,
    },
}

fn default_hsl_hue_width() -> f32 {
    35.0
}
fn default_hsl_feather() -> f32 {
    0.15
}
fn default_hsl_denoise() -> u32 {
    2
}
fn default_lightwrap_rad() -> f32 {
    12.0
}
fn default_lightwrap_int() -> f32 {
    0.45
}
fn default_hdr_src_peak() -> f32 {
    1000.0
}
fn default_hdr_dst_peak() -> f32 {
    203.0
}

// ── Pixmap <-> LinearImageF32 Conversion & Linear Motion Blur ────────────────

/// Converts a premultiplied sRGB RGBA8 `vello_cpu::Pixmap` into a straight scene-referred
/// 32-bit linear-light `LinearImageF32`.
pub fn pixmap_to_linear_f32(pm: &Pixmap) -> LinearImageF32 {
    let w = u32::from(pm.width());
    let h = u32::from(pm.height());
    let src = pm.data_as_u8_slice();
    let mut pixels = Vec::with_capacity((w as usize) * (h as usize));
    for px in src.as_chunks::<4>().0 {
        let a = f32::from(px[3]) / 255.0;
        if a <= 1e-6 {
            pixels.push([0.0, 0.0, 0.0, 0.0]);
        } else {
            let inv_a = 1.0 / a;
            let sr = (f32::from(px[0]) / 255.0 * inv_a).clamp(0.0, 1.0);
            let sg = (f32::from(px[1]) / 255.0 * inv_a).clamp(0.0, 1.0);
            let sb = (f32::from(px[2]) / 255.0 * inv_a).clamp(0.0, 1.0);
            pixels.push([
                srgb_to_linear(sr),
                srgb_to_linear(sg),
                srgb_to_linear(sb),
                a,
            ]);
        }
    }
    LinearImageF32 {
        width: w,
        height: h,
        pixels,
    }
}

/// Converts a 32-bit linear-light `LinearImageF32` back into a premultiplied sRGB `Pixmap`
/// using IGN dithering to eliminate dark-shadow banding.
pub fn linear_f32_to_pixmap(img: &LinearImageF32) -> ZStudioResult<Pixmap> {
    let w16 = u16::try_from(img.width).map_err(|_| ZStudioError::DimensionLimit {
        message: format!("width {} exceeds u16 Pixmap limit", img.width),
    })?;
    let h16 = u16::try_from(img.height).map_err(|_| ZStudioError::DimensionLimit {
        message: format!("height {} exceeds u16 Pixmap limit", img.height),
    })?;
    let straight = img.to_rgba8();
    let mut pm = Pixmap::new(w16, h16);
    let dst = pm.data_as_u8_slice_mut();
    for (d, s) in dst.as_chunks_mut::<4>().0.iter_mut().zip(straight.pixels.as_chunks::<4>().0) {
        let a = u16::from(s[3]);
        d[0] = ((u16::from(s[0]) * a + 127) / 255) as u8;
        d[1] = ((u16::from(s[1]) * a + 127) / 255) as u8;
        d[2] = ((u16::from(s[2]) * a + 127) / 255) as u8;
        d[3] = s[3];
    }
    Ok(pm)
}

/// Blends sub-frame `Pixmap`s in **32-bit linear light** with optional per-sample shutter weights,
/// avoiding sRGB darkening halos during fast motion blur.
pub fn blend_pixmaps_linear_weighted(frames: &[Pixmap], weights: &[f32]) -> ZStudioResult<Pixmap> {
    let Some(first) = frames.first() else {
        return Err(ZStudioError::render("cannot blend 0 pixmaps"));
    };
    if frames.len() == 1 {
        return Ok(first.clone());
    }
    let w = u32::from(first.width());
    let h = u32::from(first.height());
    let n_px = (w as usize) * (h as usize);
    let mut acc = vec![[0.0_f32; 4]; n_px];
    let mut total_w = 0.0_f32;

    for (idx, pm) in frames.iter().enumerate() {
        if u32::from(pm.width()) != w || u32::from(pm.height()) != h {
            continue;
        }
        let wt = weights.get(idx).copied().unwrap_or(1.0).max(0.0);
        if wt <= 1e-6 {
            continue;
        }
        total_w += wt;
        let lin = pixmap_to_linear_f32(pm);
        for (dst, src) in acc.iter_mut().zip(lin.pixels.iter()) {
            let a = src[3].clamp(0.0, 1.0);
            dst[0] += src[0] * a * wt;
            dst[1] += src[1] * a * wt;
            dst[2] += src[2] * a * wt;
            dst[3] += a * wt;
        }
    }

    let inv_w = 1.0 / total_w.max(1e-6);
    for p in &mut acc {
        let a = (p[3] * inv_w).clamp(0.0, 1.0);
        if a <= 1e-6 {
            *p = [0.0, 0.0, 0.0, 0.0];
        } else {
            let inv_a = inv_w / a;
            p[0] = (p[0] * inv_a).max(0.0);
            p[1] = (p[1] * inv_a).max(0.0);
            p[2] = (p[2] * inv_a).max(0.0);
            p[3] = a;
        }
    }
    linear_f32_to_pixmap(&LinearImageF32 {
        width: w,
        height: h,
        pixels: acc,
    })
}

/// Composites an ordered list of echo sub-frames (`frames[0]` = base frame, `frames[1..]` = echoes)
/// in 32-bit linear light using `spec.starting_intensity * spec.decay^(i-1)` and `spec.operator`.
pub fn composite_echo_stack_linear(frames: &[Pixmap], spec: &EchoSpec) -> ZStudioResult<Pixmap> {
    let Some(base_pm) = frames.first() else {
        return Err(ZStudioError::render("cannot composite 0 echo frames"));
    };
    if frames.len() <= 1 || spec.count == 0 {
        return Ok(base_pm.clone());
    }
    let mut base = pixmap_to_linear_f32(base_pm);
    let decay = spec.decay.clamp(0.05, 0.98);
    let start_int = spec.starting_intensity.clamp(0.0, 2.0);

    for (idx, echo_pm) in frames.iter().enumerate().skip(1).take(usize::from(MAX_ECHO_COUNT)) {
        if u32::from(echo_pm.width()) != base.width || u32::from(echo_pm.height()) != base.height {
            continue;
        }
        let weight = start_int * decay.powi((idx - 1) as i32);
        if weight <= 1e-4 {
            continue;
        }
        let echo = pixmap_to_linear_f32(echo_pm);
        for (dst, src) in base.pixels.iter_mut().zip(echo.pixels.iter()) {
            let sa = (src[3] * weight).clamp(0.0, 1.0);
            if sa <= 1e-5 {
                continue;
            }
            match spec.operator {
                EchoOperator::Add => {
                    let eff_w = weight * sa;
                    dst[0] = (dst[0] + src[0] * eff_w).min(4.0);
                    dst[1] = (dst[1] + src[1] * eff_w).min(4.0);
                    dst[2] = (dst[2] + src[2] * eff_w).min(4.0);
                    dst[3] = (dst[3] + sa * (1.0 - dst[3])).clamp(0.0, 1.0);
                }
                EchoOperator::Screen => {
                    let eff_w = weight * sa;
                    for c in 0..3 {
                        let a = dst[c].clamp(0.0, 1.0);
                        let b = (src[c] * eff_w).clamp(0.0, 1.0);
                        dst[c] = 1.0 - (1.0 - a) * (1.0 - b);
                    }
                    dst[3] = (dst[3] + sa * (1.0 - dst[3])).clamp(0.0, 1.0);
                }
                EchoOperator::Max => {
                    let eff_w = weight * sa;
                    for c in 0..3 {
                        dst[c] = dst[c].max(src[c] * eff_w);
                    }
                    dst[3] = dst[3].max(sa);
                }
                EchoOperator::CompositeFront => {
                    let out_a = sa + dst[3] * (1.0 - sa);
                    if out_a > 1e-6 {
                        for c in 0..3 {
                            dst[c] = (src[c] * sa + dst[c] * dst[3] * (1.0 - sa)) / out_a;
                        }
                    }
                    dst[3] = out_a.clamp(0.0, 1.0);
                }
                EchoOperator::CompositeBack => {
                    let out_a = dst[3] + sa * (1.0 - dst[3]);
                    if out_a > 1e-6 {
                        for c in 0..3 {
                            dst[c] = (dst[c] * dst[3] + src[c] * sa * (1.0 - dst[3])) / out_a;
                        }
                    }
                    dst[3] = out_a.clamp(0.0, 1.0);
                }
            }
        }
    }

    linear_f32_to_pixmap(&base)
}

// ── Track Mattes & 2.5D Perspective Card Warps ───────────────────────────────

/// Modulates premultiplied `content` by any rendered sibling `matte` layer according to `kind`
/// (`Alpha`, `AlphaInverted`, `Luma`, `LumaInverted`).
pub fn apply_track_matte_pixmaps(
    content: &Pixmap,
    matte: &Pixmap,
    kind: TrackMatteKind,
) -> Pixmap {
    let w = content.width();
    let h = content.height();
    let mut out = Pixmap::new(w, h);
    let c_src = content.data_as_u8_slice();
    let m_src = matte.data_as_u8_slice();
    let dst = out.data_as_u8_slice_mut();
    if c_src.len() != m_src.len() {
        dst.copy_from_slice(c_src);
        return out;
    }

    for ((d, c), m) in dst
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(c_src.as_chunks::<4>().0)
        .zip(m_src.as_chunks::<4>().0)
    {
        let ma = f32::from(m[3]) / 255.0;
        let factor = match kind {
            TrackMatteKind::Alpha => ma,
            TrackMatteKind::AlphaInverted => 1.0 - ma,
            TrackMatteKind::Luma | TrackMatteKind::LumaInverted => {
                let luma = if ma <= 1e-6 {
                    0.0
                } else {
                    let inv = 1.0 / ma;
                    let r = srgb_to_linear((f32::from(m[0]) / 255.0 * inv).clamp(0.0, 1.0));
                    let g = srgb_to_linear((f32::from(m[1]) / 255.0 * inv).clamp(0.0, 1.0));
                    let b = srgb_to_linear((f32::from(m[2]) / 255.0 * inv).clamp(0.0, 1.0));
                    linear_to_srgb(linear_luma([r, g, b])) * ma
                };
                match kind {
                    TrackMatteKind::Luma => luma,
                    TrackMatteKind::LumaInverted => 1.0 - luma,
                    _ => luma,
                }
            }
        }
        .clamp(0.0, 1.0);

        d[0] = (f32::from(c[0]) * factor + 0.5).clamp(0.0, 255.0) as u8;
        d[1] = (f32::from(c[1]) * factor + 0.5).clamp(0.0, 255.0) as u8;
        d[2] = (f32::from(c[2]) * factor + 0.5).clamp(0.0, 255.0) as u8;
        d[3] = (f32::from(c[3]) * factor + 0.5).clamp(0.0, 255.0) as u8;
    }
    out
}

/// Applies an exact 3×3 planar perspective homography warp to `card` around `bounds (x, y, w, h)`
/// with bilinear linear-light resampling and optional subtle specular sheen on tilted planes.
pub fn warp_pixmap_perspective_25d(
    card: &Pixmap,
    bounds: (f32, f32, f32, f32),
    spec: &Perspective25DSpec,
) -> Pixmap {
    if spec.is_identity() {
        return card.clone();
    }
    let (bx, by, bw, bh) = bounds;
    let cw = u32::from(card.width());
    let ch = u32::from(card.height());
    if bw < 1.0 || bh < 1.0 || cw == 0 || ch == 0 {
        return card.clone();
    }

    let rx = f64::from(spec.rotate_x_deg.clamp(-MAX_PERSPECTIVE_TILT_DEG, MAX_PERSPECTIVE_TILT_DEG))
        .to_radians();
    let ry = f64::from(spec.rotate_y_deg.clamp(-MAX_PERSPECTIVE_TILT_DEG, MAX_PERSPECTIVE_TILT_DEG))
        .to_radians();
    let rz = f64::from(spec.rotate_z_deg).to_radians();
    let fov = f64::from(spec.fov_deg.clamp(15.0, 110.0)).to_radians();
    let focal = f64::from(bw.max(bh)) / (2.0 * (fov * 0.5).tan()).max(0.1);
    let tz = f64::from(spec.translate_z_px);

    let (sx, cx_r) = rx.sin_cos();
    let (sy, cy_r) = ry.sin_cos();
    let (sz, cz_r) = rz.sin_cos();

    // Rotation R = Rz * Ry * Rx
    let r00 = cz_r * cy_r;
    let r01 = cz_r * sy * sx - sz * cx_r;
    let r10 = sz * cy_r;
    let r11 = sz * sy * sx + cz_r * cx_r;
    let r20 = -sy;
    let r21 = cy_r * sx;

    let pcx = f64::from(bx) + f64::from(bw) * 0.5;
    let pcy = f64::from(by) + f64::from(bh) * 0.5;

    // Forward planar projection: local (u, v) = (x - pcx, y - pcy) -> screen (X, Y)
    // X = pcx + focal * (r00*u + r01*v) / (focal + tz + r20*u + r21*v)
    // Y = pcy + focal * (r10*u + r11*v) / (focal + tz + r20*u + r21*v)
    let d0 = (focal + tz).max(focal * 0.2);
    let h_fwd = [
        [focal * r00, focal * r01, 0.0],
        [focal * r10, focal * r11, 0.0],
        [r20, r21, d0],
    ];
    let Some(h_inv) = invert_mat3(h_fwd) else {
        return card.clone();
    };

    // Compute screen-space bounding box of the 4 projected card corners
    let half_w = f64::from(bw) * 0.5;
    let half_h = f64::from(bh) * 0.5;
    let corners = [
        (-half_w, -half_h),
        (half_w, -half_h),
        (half_w, half_h),
        (-half_w, half_h),
    ];
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for (u, v) in corners {
        let denom = (h_fwd[2][0] * u + h_fwd[2][1] * v + h_fwd[2][2]).max(1.0);
        let px = pcx + (h_fwd[0][0] * u + h_fwd[0][1] * v) / denom;
        let py = pcy + (h_fwd[1][0] * u + h_fwd[1][1] * v) / denom;
        min_x = min_x.min(px);
        max_x = max_x.max(px);
        min_y = min_y.min(py);
        max_y = max_y.max(py);
    }

    let x0 = ((min_x.floor() as i32) - 2).clamp(0, cw as i32) as u32;
    let x1 = ((max_x.ceil() as i32) + 2).clamp(0, cw as i32) as u32;
    let y0 = ((min_y.floor() as i32) - 2).clamp(0, ch as i32) as u32;
    let y1 = ((max_y.ceil() as i32) + 2).clamp(0, ch as i32) as u32;

    let src_lin = pixmap_to_linear_f32(card);
    let mut out_lin = LinearImageF32 {
        width: cw,
        height: ch,
        pixels: vec![[0.0, 0.0, 0.0, 0.0]; (cw as usize) * (ch as usize)],
    };

    let sheen = spec.lighting_sheen.clamp(0.0, 1.0);
    let tilt_mag = ((spec.rotate_x_deg.hypot(spec.rotate_y_deg)) / 45.0).clamp(0.0, 1.0);
    let sheen_dir_x = spec.rotate_y_deg.to_radians().sin();
    let sheen_dir_y = -spec.rotate_x_deg.to_radians().sin();

    for py in y0..y1 {
        let dy = f64::from(py) + 0.5 - pcy;
        let row = (py as usize) * (cw as usize);
        for px in x0..x1 {
            let dx = f64::from(px) + 0.5 - pcx;
            let w_den = h_inv[2][0] * dx + h_inv[2][1] * dy + h_inv[2][2];
            if w_den.abs() < 1e-7 {
                continue;
            }
            let u = (h_inv[0][0] * dx + h_inv[0][1] * dy + h_inv[0][2]) / w_den;
            let v = (h_inv[1][0] * dx + h_inv[1][1] * dy + h_inv[1][2]) / w_den;
            let sx_f = (pcx + u) as f32;
            let sy_f = (pcy + v) as f32;
            if sx_f < -1.0 || sy_f < -1.0 || sx_f > cw as f32 || sy_f > ch as f32 {
                continue;
            }
            // Soft 1px edge antialiasing at card bounds
            let ex = ((sx_f - bx).min((bx + bw) - sx_f)).clamp(0.0, 1.0);
            let ey = ((sy_f - by).min((by + bh) - sy_f)).clamp(0.0, 1.0);
            let edge_aa = (ex * ey).clamp(0.0, 1.0);
            if edge_aa <= 1e-4 {
                continue;
            }
            let mut sampled = sample_linear_bilinear(&src_lin, sx_f - 0.5, sy_f - 0.5);
            if sheen > 1e-4 && tilt_mag > 1e-3 && sampled[3] > 1e-4 {
                let nu = (u / half_w.max(1.0)) as f32;
                let nv = (v / half_h.max(1.0)) as f32;
                let band = (1.0 - (nu * sheen_dir_x + nv * sheen_dir_y + 0.25).abs() * 1.4).max(0.0);
                let gloss = band * band * sheen * tilt_mag * 0.22;
                sampled[0] += gloss;
                sampled[1] += gloss;
                sampled[2] += gloss;
            }
            sampled[3] = (sampled[3] * edge_aa).clamp(0.0, 1.0);
            out_lin.pixels[row + (px as usize)] = sampled;
        }
    }

    linear_f32_to_pixmap(&out_lin).unwrap_or_else(|_| card.clone())
}

// ── Cinema VFX Stack & Adjustment Layer Execution ────────────────────────────

/// Applies an ordered stack of `CinemaFxOp`s in 32-bit linear light (capped at `MAX_VFX_STACK_OPS`).
pub fn apply_cinema_fx_stack_linear(
    mut img: LinearImageF32,
    ops: &[CinemaFxOp],
    theme: &DocumentTheme,
    time_sec: f64,
) -> ZStudioResult<LinearImageF32> {
    for op in ops.iter().take(MAX_VFX_STACK_OPS) {
        img = apply_cinema_fx_op_linear(img, op, theme, time_sec)?;
    }
    Ok(img)
}

/// Convenience wrapper applying a `CinemaFxOp` stack directly to a `vello_cpu::Pixmap`.
pub fn apply_cinema_fx_stack_pixmap(
    pm: &Pixmap,
    ops: &[CinemaFxOp],
    theme: &DocumentTheme,
    time_sec: f64,
) -> ZStudioResult<Pixmap> {
    if ops.is_empty() {
        return Ok(pm.clone());
    }
    let lin = pixmap_to_linear_f32(pm);
    let processed = apply_cinema_fx_stack_linear(lin, ops, theme, time_sec)?;
    linear_f32_to_pixmap(&processed)
}

/// Applies an EffectCraft-style `AdjustmentLayer` onto `dst` in-place: captures `dst` in 32-bit
/// linear light, runs `ops`, masks by optional `mask_path`, and blends with `blend_mode` & `opacity`.
pub fn apply_adjustment_layer_to_pixmap(
    dst: &mut Pixmap,
    ops: &[CinemaFxOp],
    mask_path: Option<&BezPath>,
    blend_mode: BlendMode,
    opacity: f32,
    theme: &DocumentTheme,
    time_sec: f64,
) -> ZStudioResult<()> {
    let op = opacity.clamp(0.0, 1.0);
    if op <= 1e-4 {
        return Ok(());
    }
    let base_lin = pixmap_to_linear_f32(dst);
    let edited_lin = if ops.is_empty() {
        base_lin.clone()
    } else {
        apply_cinema_fx_stack_linear(base_lin.clone(), ops, theme, time_sec)?
    };
    let mask_alpha: Option<Vec<f32>> = mask_path.map(|mp| {
        rasterize_bez_alpha_mask(dst.width(), dst.height(), mp)
    });

    let mut out = base_lin;
    for (idx, (d, s)) in out
        .pixels
        .iter_mut()
        .zip(edited_lin.pixels.iter())
        .enumerate()
    {
        let m = mask_alpha
            .as_ref()
            .and_then(|v| v.get(idx).copied())
            .unwrap_or(1.0);
        let w = (op * m).clamp(0.0, 1.0);
        if w <= 1e-5 {
            continue;
        }
        if blend_mode == BlendMode::Normal {
            let inv = 1.0 - w;
            d[0] = d[0] * inv + s[0] * w;
            d[1] = d[1] * inv + s[1] * w;
            d[2] = d[2] * inv + s[2] * w;
            d[3] = d[3] * inv + s[3] * w;
        } else {
            let bg_srgb = (
                linear_to_srgb(d[0]),
                linear_to_srgb(d[1]),
                linear_to_srgb(d[2]),
            );
            let fg_srgb = (
                linear_to_srgb(s[0]),
                linear_to_srgb(s[1]),
                linear_to_srgb(s[2]),
            );
            let blended = blend_rgb(blend_mode, bg_srgb, fg_srgb);
            let inv = 1.0 - w;
            d[0] = d[0] * inv + srgb_to_linear(blended.0) * w;
            d[1] = d[1] * inv + srgb_to_linear(blended.1) * w;
            d[2] = d[2] * inv + srgb_to_linear(blended.2) * w;
        }
    }
    *dst = linear_f32_to_pixmap(&out)?;
    Ok(())
}

/// Applies a single `CinemaFxOp` to a `LinearImageF32`.
pub fn apply_cinema_fx_op_linear(
    mut img: LinearImageF32,
    op: &CinemaFxOp,
    theme: &DocumentTheme,
    time_sec: f64,
) -> ZStudioResult<LinearImageF32> {
    match op {
        CinemaFxOp::GlowHalation {
            threshold,
            radius,
            intensity,
            halation_strength,
            halation_tint,
        } => {
            apply_glow_halation_f32(
                &mut img,
                *threshold,
                *radius,
                *intensity,
                *halation_strength,
                halation_tint.as_deref(),
                theme,
            );
            Ok(img)
        }
        CinemaFxOp::ChromaticAberration {
            amount_px,
            angle_deg,
            radial,
        } => Ok(apply_chromatic_aberration_f32(
            &img,
            *amount_px,
            *angle_deg,
            *radial,
        )),
        CinemaFxOp::DigitalGlitch {
            amount,
            block_size,
            rgb_split_px,
            scanline_jitter,
            seed,
        } => Ok(apply_digital_glitch_f32(
            &img,
            *amount,
            *block_size,
            *rgb_split_px,
            *scanline_jitter,
            *seed,
            time_sec,
        )),
        CinemaFxOp::TurbulentDisplace {
            amount_px,
            scale,
            evolution,
            octaves,
            seed,
        } => Ok(apply_turbulent_displace_f32(
            &img,
            *amount_px,
            *scale,
            *evolution + time_sec as f32,
            *octaves,
            *seed,
        )),
        CinemaFxOp::DirectionalBlur {
            length_px,
            angle_deg,
            samples,
        } => Ok(apply_directional_blur_f32(
            &img,
            *length_px,
            *angle_deg,
            *samples,
        )),
        CinemaFxOp::RadialZoomBlur {
            cx,
            cy,
            strength,
            spin_deg,
            samples,
        } => Ok(apply_radial_zoom_blur_f32(
            &img,
            *cx,
            *cy,
            *strength,
            *spin_deg,
            *samples,
        )),
        CinemaFxOp::UltraKey {
            color,
            tolerance,
            softness,
            choke_px,
            despill,
            bg_luma_preserve,
        } => {
            apply_ultra_key_f32(
                &mut img,
                color,
                *tolerance,
                *softness,
                *choke_px,
                *despill,
                *bg_luma_preserve,
                theme,
            );
            Ok(img)
        }
        CinemaFxOp::LogoCutout {
            bg_color,
            tolerance,
            softness,
        } => {
            apply_logo_cutout_f32(&mut img, bg_color, *tolerance, *softness, theme);
            Ok(img)
        }
        CinemaFxOp::AutoColorMatch {
            reference,
            strength,
            skin_protect,
        } => {
            solve_and_apply_color_match(&mut img, reference, *strength, *skin_protect);
            Ok(img)
        }
        CinemaFxOp::Darkroom { photo_op } => {
            let (out, _) =
                apply_photo_pipeline_f32(img, std::slice::from_ref(photo_op.as_ref()), theme)?;
            Ok(out)
        }
        CinemaFxOp::HslSecondary {
            hue_center_deg,
            hue_width_deg,
            sat_min,
            sat_max,
            luma_min,
            luma_max,
            feather,
            denoise_radius,
            hue_shift_deg,
            sat_scale,
            luma_gain,
            temperature,
            invert,
        } => {
            apply_hsl_secondary_f32(
                &mut img,
                *hue_center_deg,
                *hue_width_deg,
                *sat_min,
                *sat_max,
                *luma_min,
                *luma_max,
                *feather,
                *denoise_radius,
                *hue_shift_deg,
                *sat_scale,
                *luma_gain,
                *temperature,
                *invert,
            );
            Ok(img)
        }
        CinemaFxOp::LightWrap {
            radius_px,
            intensity,
            bg_color,
            desaturate,
        } => {
            apply_light_wrap_f32(&mut img, *radius_px, *intensity, bg_color, *desaturate, theme);
            Ok(img)
        }
        CinemaFxOp::Bt2390HdrToneMap {
            src_peak_nits,
            dst_peak_nits,
            gamut_compress,
        } => {
            apply_bt2390_hdr_tonemap_f32(&mut img, *src_peak_nits, *dst_peak_nits, *gamut_compress);
            Ok(img)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_hsl_secondary_f32(
    img: &mut LinearImageF32,
    hue_center_deg: f32,
    hue_width_deg: f32,
    sat_min: f32,
    sat_max: f32,
    luma_min: f32,
    luma_max: f32,
    feather: f32,
    denoise_radius: u32,
    hue_shift_deg: f32,
    sat_scale: f32,
    luma_gain: f32,
    temperature: f32,
    invert: bool,
) {
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    if n == 0 {
        return;
    }
    let hw = crate::darkroom::safe_clamp_f32(hue_width_deg, 2.0, 180.0);
    let fea = crate::darkroom::safe_clamp_f32(feather, 0.01, 0.5);
    let h_fea = (fea * 90.0).max(2.0);
    let s_lo = crate::darkroom::safe_clamp_f32(sat_min, 0.0, 1.0);
    let s_hi = crate::darkroom::safe_clamp_f32(sat_max, s_lo, 1.0);
    let l_lo = crate::darkroom::safe_clamp_f32(luma_min, 0.0, 1.0);
    let l_hi = crate::darkroom::safe_clamp_f32(luma_max, l_lo, 1.0);

    let mut matte = vec![0.0_f32; n];
    for (i, p) in img.pixels.iter().enumerate() {
        let r = linear_to_srgb(p[0]);
        let g = linear_to_srgb(p[1]);
        let b = linear_to_srgb(p[2]);
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let delta = mx - mn;
        let sat = if mx > 1e-5 { delta / mx } else { 0.0 };
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let hue = if delta < 1e-5 {
            0.0
        } else if (mx - r).abs() < 1e-6 {
            60.0 * (((g - b) / delta).rem_euclid(6.0))
        } else if (mx - g).abs() < 1e-6 {
            60.0 * (((b - r) / delta) + 2.0)
        } else {
            60.0 * (((r - g) / delta) + 4.0)
        };
        let dh = ((hue - hue_center_deg + 540.0).rem_euclid(360.0) - 180.0).abs();
        let hm = 1.0 - crate::photo_algo::smoothstep(hw * 0.5, hw * 0.5 + h_fea, dh);
        let sm = crate::photo_algo::smoothstep((s_lo - fea).max(0.0), s_lo, sat)
            * (1.0 - crate::photo_algo::smoothstep(s_hi, (s_hi + fea).min(1.0), sat));
        let lm = crate::photo_algo::smoothstep((l_lo - fea).max(0.0), l_lo, luma)
            * (1.0 - crate::photo_algo::smoothstep(l_hi, (l_hi + fea).min(1.0), luma));
        let m = (hm * sm * lm).clamp(0.0, 1.0);
        matte[i] = if invert { 1.0 - m } else { m };
    }
    if denoise_radius > 0 {
        matte = crate::photo_algo::box_mean_f32(&matte, w, h, (denoise_radius as usize).min(12));
    }

    let (sh_sin, sh_cos) = hue_shift_deg.to_radians().sin_cos();
    let sc = sat_scale.clamp(0.0, 3.0);
    let lg = luma_gain.clamp(0.1, 4.0);
    let tmp = temperature.clamp(-1.0, 1.0);

    for (p, &m) in img.pixels.iter_mut().zip(&matte) {
        if m <= 1e-4 {
            continue;
        }
        let lab = linear_rgb_to_oklab([p[0], p[1], p[2]]);
        let na = (lab[1] * sh_cos - lab[2] * sh_sin) * sc;
        let nb = (lab[1] * sh_sin + lab[2] * sh_cos) * sc;
        let mut grad_lin = oklab_to_linear_rgb([lab[0], na, nb]);
        grad_lin[0] = (grad_lin[0] * lg * (1.0 + 0.16 * tmp)).max(0.0);
        grad_lin[1] = (grad_lin[1] * lg).max(0.0);
        grad_lin[2] = (grad_lin[2] * lg * (1.0 - 0.16 * tmp)).max(0.0);
        p[0] = p[0] * (1.0 - m) + grad_lin[0] * m;
        p[1] = p[1] * (1.0 - m) + grad_lin[1] * m;
        p[2] = p[2] * (1.0 - m) + grad_lin[2] * m;
    }
}

fn apply_light_wrap_f32(
    img: &mut LinearImageF32,
    radius_px: f32,
    intensity: f32,
    bg_color: &str,
    desaturate: f32,
    theme: &DocumentTheme,
) {
    let w = img.width as usize;
    let h = img.height as usize;
    let n = w * h;
    let amt = intensity.clamp(0.0, 2.0);
    if n == 0 || amt <= 1e-4 {
        return;
    }
    let bg_u8 = Rgba8::resolve(bg_color, theme).unwrap_or(Rgba8::new(255, 255, 255, 255));
    let mut bg = [
        crate::darkroom::srgb_u8_to_linear(bg_u8.r),
        crate::darkroom::srgb_u8_to_linear(bg_u8.g),
        crate::darkroom::srgb_u8_to_linear(bg_u8.b),
    ];
    let des = desaturate.clamp(0.0, 1.0);
    if des > 1e-4 {
        let y = linear_luma(bg);
        for c in &mut bg {
            *c = *c * (1.0 - des) + y * des;
        }
    }

    // Build exterior glow mask (`1 - alpha`) blurred across `radius_px` so bright wrap bleeds inward
    let inv_alpha: Vec<[f32; 3]> = img
        .pixels
        .iter()
        .map(|p| {
            let ext = (1.0 - p[3]).clamp(0.0, 1.0);
            [bg[0] * ext, bg[1] * ext, bg[2] * ext]
        })
        .collect();
    let blurred = box_gaussian_rgb_f32(&inv_alpha, w, h, radius_px.clamp(1.0, 64.0));
    for (p, wrap) in img.pixels.iter_mut().zip(&blurred) {
        let fg_a = p[3].clamp(0.0, 1.0);
        if fg_a <= 1e-4 {
            continue;
        }
        let k = amt * fg_a;
        p[0] = (p[0] + wrap[0] * k).max(0.0);
        p[1] = (p[1] + wrap[1] * k).max(0.0);
        p[2] = (p[2] + wrap[2] * k).max(0.0);
    }
}

/// Exact ST.2084 PQ inverse EOTF (linear nits in `[0..10000]` -> PQ code `[0..1]`).
#[inline]
fn pq_encode_nits(nits: f64) -> f64 {
    const M1: f64 = 0.159_301_757_812_5;
    const M2: f64 = 78.843_75;
    const C1: f64 = 0.835_937_5;
    const C2: f64 = 18.851_562_5;
    const C3: f64 = 18.687_5;
    let y = (nits / 10_000.0).clamp(0.0, 1.0);
    let ym = y.powf(M1);
    ((C1 + C2 * ym) / (1.0 + C3 * ym)).powf(M2)
}

/// Exact ST.2084 PQ EOTF (PQ code `[0..1]` -> linear nits `[0..10000]`).
#[inline]
fn pq_decode_nits(pq: f64) -> f64 {
    const M1: f64 = 0.159_301_757_812_5;
    const M2: f64 = 78.843_75;
    const C1: f64 = 0.835_937_5;
    const C2: f64 = 18.851_562_5;
    const C3: f64 = 18.687_5;
    let p = pq.clamp(0.0, 1.0).powf(1.0 / M2);
    let num = (p - C1).max(0.0);
    let den = (C2 - C3 * p).max(1e-12);
    10_000.0 * (num / den).powf(1.0 / M1)
}

/// ITU-R BT.2390 EETF Hermite spline knee mapping `nits` from `src_peak` to `dst_peak` in PQ space.
pub fn bt2390_eetf_nits(nits: f64, src_peak: f64, dst_peak: f64) -> f64 {
    if !nits.is_finite() || !src_peak.is_finite() || !dst_peak.is_finite() {
        return 0.0;
    }
    if nits <= 0.0 || dst_peak >= src_peak {
        return nits.max(0.0);
    }
    let e_src = pq_encode_nits(nits);
    let max_src = pq_encode_nits(src_peak).max(1e-6);
    let max_dst = pq_encode_nits(dst_peak);
    let e1 = (e_src / max_src).clamp(0.0, 1.0);
    let max_lum = (max_dst / max_src).clamp(0.0, 1.0);
    let ks = (1.5 * max_lum - 0.5).clamp(0.0, max_lum);
    let e2 = if e1 <= ks {
        e1
    } else {
        let t = ((e1 - ks) / (1.0 - ks).max(1e-6)).clamp(0.0, 1.0);
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        h00 * ks + h10 * (1.0 - ks) + h01 * max_lum
    };
    pq_decode_nits(e2 * max_src)
}

/// Applies ITU-R BT.2390 HDR -> SDR EETF tone mapping on scene-referred linear light (`1.0 = 203 nits`
/// BT.2408 HDR reference white) with optional ACES Reference Gamut Compression.
/// Uses a sqrt-spaced 1024-entry EETF LUT + bounded multi-core row parallelism (zero per-pixel PQ `powf`!).
pub fn apply_bt2390_hdr_tonemap_f32(
    img: &mut LinearImageF32,
    src_peak_nits: f32,
    dst_peak_nits: f32,
    gamut_compress: bool,
) {
    const REF_WHITE_NITS: f64 = 203.0;
    const LUT_N: usize = 1024;
    let sp = f64::from(crate::darkroom::safe_clamp_f32(src_peak_nits, 100.0, 10_000.0));
    let dp = f64::from(crate::darkroom::safe_clamp_f32(dst_peak_nits, 80.0, 10_000.0));
    let out_norm = 1.0 / dp.max(1.0);
    let inv_sp = 1.0 / sp;

    // Precompute exact BT.2390 EETF curve once on a sqrt-spaced grid for high shadow precision
    let mut eetf_lut = [0.0_f32; LUT_N + 1];
    for (i, slot) in eetf_lut.iter_mut().enumerate() {
        let u = (i as f64) / (LUT_N as f64);
        let src_nits = (u * u) * sp;
        *slot = (bt2390_eetf_nits(src_nits, sp, dp) * out_norm) as f32;
    }

    let w = img.width as usize;
    let lut_ref = &eetf_lut;
    crate::darkroom::par_for_rows(&mut img.pixels, w, 128, |_y, row| {
        for p in row.iter_mut() {
            let mut r = f64::from(p[0]);
            let mut g = f64::from(p[1]);
            let mut b = f64::from(p[2]);
            if gamut_compress {
                let ach = r.max(g).max(b).max(1e-6);
                let thresh = ach * 0.2; // d > 0.8 <=> ch < 0.2 * ach
                if r < thresh || g < thresh || b < thresh {
                    for ch in [&mut r, &mut g, &mut b] {
                        let d = (ach - *ch) / ach;
                        if d > 0.8 {
                            let excess = (d - 0.8) / 0.45;
                            let comp =
                                0.8 + 0.45 * (excess / (1.0 + excess.powf(1.2)).powf(1.0 / 1.2));
                            *ch = ach * (1.0 - comp);
                        }
                    }
                }
            }
            let peak = r.max(g).max(b).max(0.0);
            if peak > 1e-7 {
                let src_nits = peak * REF_WHITE_NITS;
                let mapped_norm = if src_nits <= sp {
                    let u = (src_nits * inv_sp).clamp(0.0, 1.0).sqrt() * (LUT_N as f64);
                    let idx = (u as usize).min(LUT_N - 1);
                    let frac = (u - idx as f64) as f32;
                    f64::from(lut_ref[idx] + (lut_ref[idx + 1] - lut_ref[idx]) * frac)
                } else {
                    bt2390_eetf_nits(src_nits, sp, dp) * out_norm
                };
                let scale = mapped_norm / peak;
                p[0] = (r * scale).max(0.0) as f32;
                p[1] = (g * scale).max(0.0) as f32;
                p[2] = (b * scale).max(0.0) as f32;
            }
        }
    });
}

// ── Individual Linear-Light Cinema VFX Algorithms ────────────────────────────

/// Kovesi/Wells 3-pass separable O(1)/px cache-coherent sliding-window box Gaussian blur on linear RGB
/// with `f64` running sums (zero HDR cancellation streaks) and bounded multi-core row parallelism.
fn box_gaussian_rgb_f32(src: &[[f32; 3]], width: usize, height: usize, radius: f32) -> Vec<[f32; 3]> {
    let r = (radius.round() as usize).clamp(1, 96);
    if width == 0 || height == 0 || src.len() != width * height {
        return src.to_vec();
    }
    let pass_r = (((r as f32) * 0.58).round() as usize).max(1);
    let mut cur = src.to_vec();
    let mut tmp = vec![[0.0_f32; 3]; width * height];
    let inv = 1.0_f64 / ((pass_r * 2 + 1) as f64);

    for _ in 0..3 {
        // Horizontal sliding window (parallel per row, f64 accumulator)
        let cur_ref: &[[f32; 3]] = &cur;
        crate::darkroom::par_for_rows(&mut tmp, width, 128, |y, dst_row| {
            let src_row = &cur_ref[y * width..(y + 1) * width];
            let mut sum = [0.0_f64; 3];
            for dx in -(pass_r as isize)..=(pass_r as isize) {
                let cx = dx.clamp(0, (width - 1) as isize) as usize;
                let p = src_row[cx];
                sum[0] += f64::from(p[0]);
                sum[1] += f64::from(p[1]);
                sum[2] += f64::from(p[2]);
            }
            dst_row[0] = [(sum[0] * inv) as f32, (sum[1] * inv) as f32, (sum[2] * inv) as f32];
            for x in 1..width {
                let add_x = (x + pass_r).min(width - 1);
                let sub_x = x.saturating_sub(pass_r + 1);
                let p_add = src_row[add_x];
                let p_sub = src_row[sub_x];
                sum[0] += f64::from(p_add[0]) - f64::from(p_sub[0]);
                sum[1] += f64::from(p_add[1]) - f64::from(p_sub[1]);
                sum[2] += f64::from(p_add[2]) - f64::from(p_sub[2]);
                dst_row[x] = [
                    (sum[0].max(0.0) * inv) as f32,
                    (sum[1].max(0.0) * inv) as f32,
                    (sum[2].max(0.0) * inv) as f32,
                ];
            }
        });

        // Vertical sliding window: parallel cache-line sequential row-band sweep (zero stride thrash!)
        let tmp_ref: &[[f32; 3]] = &tmp;
        crate::darkroom::par_for_row_bands(&mut cur, width, 128, |y_start, band| {
            let band_rows = band.len() / width;
            if band_rows == 0 {
                return;
            }
            let mut col_sum = vec![[0.0_f64; 3]; width];
            for dy in -(pass_r as isize)..=(pass_r as isize) {
                let cy = (y_start as isize + dy).clamp(0, (height - 1) as isize) as usize;
                let row = &tmp_ref[cy * width..(cy + 1) * width];
                for x in 0..width {
                    col_sum[x][0] += f64::from(row[x][0]);
                    col_sum[x][1] += f64::from(row[x][1]);
                    col_sum[x][2] += f64::from(row[x][2]);
                }
            }
            let first_dst = &mut band[0..width];
            for x in 0..width {
                first_dst[x] = [
                    (col_sum[x][0].max(0.0) * inv) as f32,
                    (col_sum[x][1].max(0.0) * inv) as f32,
                    (col_sum[x][2].max(0.0) * inv) as f32,
                ];
            }
            for dy in 1..band_rows {
                let y = y_start + dy;
                let add_y = (y + pass_r).min(height - 1);
                let sub_y = y.saturating_sub(pass_r + 1);
                let add_row = &tmp_ref[add_y * width..(add_y + 1) * width];
                let sub_row = &tmp_ref[sub_y * width..(sub_y + 1) * width];
                let dst_row = &mut band[dy * width..(dy + 1) * width];
                for x in 0..width {
                    let s = &mut col_sum[x];
                    s[0] += f64::from(add_row[x][0]) - f64::from(sub_row[x][0]);
                    s[1] += f64::from(add_row[x][1]) - f64::from(sub_row[x][1]);
                    s[2] += f64::from(add_row[x][2]) - f64::from(sub_row[x][2]);
                    dst_row[x] = [
                        (s[0].max(0.0) * inv) as f32,
                        (s[1].max(0.0) * inv) as f32,
                        (s[2].max(0.0) * inv) as f32,
                    ];
                }
            }
        });
    }
    cur
}

fn box_gaussian_scalar_f32(src: &[f32], width: usize, height: usize, radius: f32) -> Vec<f32> {
    let pass_r = ((radius * 0.58).round() as usize).clamp(1, 64);
    if width == 0 || height == 0 || src.len() != width * height {
        return src.to_vec();
    }
    let mut cur = src.to_vec();
    let mut tmp = vec![0.0_f32; width * height];
    let inv = 1.0_f64 / ((pass_r * 2 + 1) as f64);

    for _ in 0..3 {
        let cur_ref: &[f32] = &cur;
        crate::darkroom::par_for_rows(&mut tmp, width, 128, |y, dst_row| {
            let src_row = &cur_ref[y * width..(y + 1) * width];
            let mut sum = 0.0_f64;
            for dx in -(pass_r as isize)..=(pass_r as isize) {
                sum += f64::from(src_row[dx.clamp(0, (width - 1) as isize) as usize]);
            }
            dst_row[0] = (sum * inv) as f32;
            for x in 1..width {
                let add_x = (x + pass_r).min(width - 1);
                let sub_x = x.saturating_sub(pass_r + 1);
                sum += f64::from(src_row[add_x]) - f64::from(src_row[sub_x]);
                dst_row[x] = (sum.max(0.0) * inv) as f32;
            }
        });
        let tmp_ref: &[f32] = &tmp;
        crate::darkroom::par_for_row_bands(&mut cur, width, 128, |y_start, band| {
            let band_rows = band.len() / width;
            if band_rows == 0 {
                return;
            }
            let mut col_sum = vec![0.0_f64; width];
            for dy in -(pass_r as isize)..=(pass_r as isize) {
                let cy = (y_start as isize + dy).clamp(0, (height - 1) as isize) as usize;
                let row = &tmp_ref[cy * width..(cy + 1) * width];
                for x in 0..width {
                    col_sum[x] += f64::from(row[x]);
                }
            }
            let first_dst = &mut band[0..width];
            for x in 0..width {
                first_dst[x] = (col_sum[x].max(0.0) * inv) as f32;
            }
            for dy in 1..band_rows {
                let y = y_start + dy;
                let add_y = (y + pass_r).min(height - 1);
                let sub_y = y.saturating_sub(pass_r + 1);
                let add_row = &tmp_ref[add_y * width..(add_y + 1) * width];
                let sub_row = &tmp_ref[sub_y * width..(sub_y + 1) * width];
                let dst_row = &mut band[dy * width..(dy + 1) * width];
                for x in 0..width {
                    col_sum[x] += f64::from(add_row[x]) - f64::from(sub_row[x]);
                    dst_row[x] = (col_sum[x].max(0.0) * inv) as f32;
                }
            }
        });
    }
    cur
}

fn apply_glow_halation_f32(
    img: &mut LinearImageF32,
    threshold: f32,
    radius: f32,
    intensity: f32,
    halation_strength: f32,
    halation_tint: Option<&str>,
    theme: &DocumentTheme,
) {
    let inten = intensity.clamp(0.0, 4.0);
    let hal = halation_strength.clamp(0.0, 3.0);
    if inten <= 1e-4 && hal <= 1e-4 {
        return;
    }
    let thresh = threshold.clamp(0.0, 2.0);
    let knee = 0.25_f32;
    let w = img.width as usize;
    let h = img.height as usize;

    let mut bright = vec![[0.0_f32; 3]; w * h];
    let src_px = &img.pixels;
    crate::darkroom::par_for_rows(&mut bright, w, 128, |y, dst_row| {
        let srow = &src_px[y * w..(y + 1) * w];
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let p = srow[x];
            let luma = linear_luma([p[0], p[1], p[2]]);
            let soft = smoothstep_f32((thresh - knee).max(0.0), thresh + knee, luma);
            let excess = ((luma - thresh * 0.7).max(0.0) / luma.max(1e-5)).min(1.5) * soft * p[3];
            *slot = [p[0] * excess, p[1] * excess, p[2] * excess];
        }
    });

    let glow_blur = if inten > 1e-4 {
        Some(box_gaussian_rgb_f32(&bright, w, h, radius.clamp(1.0, 96.0)))
    } else {
        None
    };

    let hal_tint = halation_tint
        .and_then(|tok| Rgba8::resolve(tok, theme))
        .map(|c| {
            [
                crate::darkroom::srgb_u8_to_linear(c.r),
                crate::darkroom::srgb_u8_to_linear(c.g),
                crate::darkroom::srgb_u8_to_linear(c.b),
            ]
        })
        .unwrap_or([1.0, 0.24, 0.06]);

    let hal_blur = if hal > 1e-4 {
        Some(box_gaussian_rgb_f32(
            &bright,
            w,
            h,
            (radius * 1.85).clamp(2.0, 96.0),
        ))
    } else {
        None
    };

    let g_ref = glow_blur.as_deref();
    let h_ref = hal_blur.as_deref();
    crate::darkroom::par_for_rows(&mut img.pixels, w, 128, |y, dst_row| {
        let base = y * w;
        for (x, dst) in dst_row.iter_mut().enumerate() {
            let idx = base + x;
            let mut add = [0.0_f32; 3];
            if let Some(g) = g_ref {
                add[0] += g[idx][0] * inten;
                add[1] += g[idx][1] * inten;
                add[2] += g[idx][2] * inten;
            }
            if let Some(hb) = h_ref {
                let hl = linear_luma(hb[idx]);
                add[0] += hl * hal_tint[0] * hal;
                add[1] += hl * hal_tint[1] * hal;
                add[2] += hl * hal_tint[2] * hal;
            }
            dst[0] += add[0];
            dst[1] += add[1];
            dst[2] += add[2];
            // Preserve outer bloom/halation halos on transparent layers so premultiply doesn't clip them!
            let halo_a = add[0].max(add[1]).max(add[2]).clamp(0.0, 1.0);
            if halo_a > 1e-5 {
                dst[3] = (dst[3] + halo_a * (1.0 - dst[3])).clamp(0.0, 1.0);
            }
        }
    });
}

fn apply_chromatic_aberration_f32(
    src: &LinearImageF32,
    amount_px: f32,
    angle_deg: f32,
    radial: bool,
) -> LinearImageF32 {
    let amt = amount_px.clamp(-48.0, 48.0);
    if amt.abs() < 1e-3 {
        return src.clone();
    }
    let w = src.width as usize;
    let h = src.height as usize;
    let cx = (w as f32) * 0.5;
    let cy = (h as f32) * 0.5;
    let inv_r = 1.0 / cx.hypot(cy).max(1.0);
    let rad = angle_deg.to_radians();
    let dir_x = rad.cos() * amt;
    let dir_y = rad.sin() * amt;

    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        let yf = y as f32;
        for x in 0..w {
            let xf = x as f32;
            let (dx, dy) = if radial {
                let vx = xf - cx;
                let vy = yf - cy;
                let d_norm = (vx.hypot(vy) * inv_r).clamp(0.0, 1.5);
                let scale = d_norm * d_norm * amt * inv_r;
                (vx * scale, vy * scale)
            } else {
                (dir_x, dir_y)
            };
            let pr = sample_linear_bilinear(src, xf + dx, yf + dy);
            let pg = src.pixels[y * w + x];
            let pb = sample_linear_bilinear(src, xf - dx, yf - dy);
            pixels.push([pr[0], pg[1], pb[2], pg[3].max(pr[3].max(pb[3]) * 0.5)]);
        }
    }
    LinearImageF32 {
        width: src.width,
        height: src.height,
        pixels,
    }
}

fn apply_digital_glitch_f32(
    src: &LinearImageF32,
    amount: f32,
    block_size: u32,
    rgb_split_px: f32,
    scanline_jitter: f32,
    seed: u64,
    time_sec: f64,
) -> LinearImageF32 {
    let amt = amount.clamp(0.0, 1.0);
    if amt <= 1e-4 {
        return src.clone();
    }
    let w = src.width as usize;
    let h = src.height as usize;
    let blk = (block_size as usize).clamp(4, 128);
    let frame_bucket = (time_sec * 18.0).floor() as u64;
    let mut rng = StudioRng::new(seed ^ frame_bucket.wrapping_mul(0x9E37_79B9_7F4A_7C15));

    let n_bands = h.div_ceil(blk);
    let mut band_shift = vec![0.0_f32; n_bands];
    let mut band_split = vec![0.0_f32; n_bands];
    for i in 0..n_bands {
        if rng.next_f32() < amt * 0.62 {
            let signed = rng.next_f32() * 2.0 - 1.0;
            band_shift[i] = signed * (w as f32) * 0.08 * amt;
            band_split[i] = (rng.next_f32() * 2.0 - 1.0) * rgb_split_px * amt;
        }
    }

    let scan = scanline_jitter.clamp(0.0, 1.0) * amt;
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        let band = (y / blk).min(n_bands.saturating_sub(1));
        let shift = band_shift[band];
        let split = band_split[band];
        let row_mul = if scan > 1e-3 && y % 2 == 1 {
            1.0 - scan * 0.28
        } else {
            1.0
        };
        let yf = y as f32;
        for x in 0..w {
            let xf = (x as f32) + shift;
            let pr = sample_linear_bilinear(src, xf + split, yf);
            let pg = sample_linear_bilinear(src, xf, yf);
            let pb = sample_linear_bilinear(src, xf - split, yf);
            pixels.push([
                pr[0] * row_mul,
                pg[1] * row_mul,
                pb[2] * row_mul,
                pg[3],
            ]);
        }
    }
    LinearImageF32 {
        width: src.width,
        height: src.height,
        pixels,
    }
}

fn apply_turbulent_displace_f32(
    src: &LinearImageF32,
    amount_px: f32,
    scale: f32,
    evolution: f32,
    octaves: u8,
    seed: u64,
) -> LinearImageF32 {
    let amt = amount_px.clamp(0.0, 160.0);
    if amt <= 1e-3 {
        return src.clone();
    }
    let w = src.width as usize;
    let h = src.height as usize;
    let inv_scale = 1.0 / f64::from(scale.clamp(4.0, 512.0));
    let evo = f64::from(evolution);
    let oct = octaves.clamp(1, 5);
    let seed_y = seed ^ 0xD15B_ACE5_0001;

    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        let ny = f64::from(y as u32) * inv_scale + evo;
        for x in 0..w {
            let nx = f64::from(x as u32) * inv_scale;
            let dx = fbm_2d(seed, nx, ny, oct) as f32 * amt;
            let dy = fbm_2d(seed_y, nx + 13.7, ny + 7.3, oct) as f32 * amt;
            pixels.push(sample_linear_bilinear(src, (x as f32) + dx, (y as f32) + dy));
        }
    }
    LinearImageF32 {
        width: src.width,
        height: src.height,
        pixels,
    }
}

fn apply_directional_blur_f32(
    src: &LinearImageF32,
    length_px: f32,
    angle_deg: f32,
    samples: u8,
) -> LinearImageF32 {
    let len = length_px.clamp(0.0, 200.0);
    if len < 0.5 {
        return src.clone();
    }
    let rad = angle_deg.to_radians();
    let dx = rad.cos();
    let dy = rad.sin();
    let taps = usize::from(samples.clamp(3, 31));

    // FilmCraft two-pass factorization for large blur lengths: dense inner pass + sparse outer pass.
    if len > 24.0 {
        let coarse = directional_blur_pass(src, dx, dy, len * 0.25, 7);
        return directional_blur_pass(&coarse, dx, dy, len * 0.75, taps.min(13));
    }
    directional_blur_pass(src, dx, dy, len, taps)
}

fn directional_blur_pass(
    src: &LinearImageF32,
    dx: f32,
    dy: f32,
    length: f32,
    taps: usize,
) -> LinearImageF32 {
    let w = src.width as usize;
    let h = src.height as usize;
    let inv = 1.0 / (taps as f32);
    let half = (taps.saturating_sub(1)) as f32 * 0.5;
    let step = length / (taps.saturating_sub(1).max(1) as f32);
    let mut pixels = Vec::with_capacity(w * h);

    for y in 0..h {
        let yf = y as f32;
        for x in 0..w {
            let xf = x as f32;
            let mut acc = [0.0_f32; 4];
            for k in 0..taps {
                let off = ((k as f32) - half) * step;
                let s = sample_linear_bilinear(src, xf + dx * off, yf + dy * off);
                acc[0] += s[0] * s[3];
                acc[1] += s[1] * s[3];
                acc[2] += s[2] * s[3];
                acc[3] += s[3];
            }
            let a = (acc[3] * inv).clamp(0.0, 1.0);
            if a <= 1e-6 {
                pixels.push([0.0, 0.0, 0.0, 0.0]);
            } else {
                let inv_a = inv / a;
                pixels.push([acc[0] * inv_a, acc[1] * inv_a, acc[2] * inv_a, a]);
            }
        }
    }
    LinearImageF32 {
        width: src.width,
        height: src.height,
        pixels,
    }
}

fn apply_radial_zoom_blur_f32(
    src: &LinearImageF32,
    cx_norm: f32,
    cy_norm: f32,
    strength: f32,
    spin_deg: f32,
    samples: u8,
) -> LinearImageF32 {
    let str_c = strength.clamp(0.0, 0.65);
    let spin = spin_deg.clamp(-45.0, 45.0).to_radians();
    if str_c <= 1e-4 && spin.abs() <= 1e-4 {
        return src.clone();
    }
    let w = src.width as usize;
    let h = src.height as usize;
    let cx = (w as f32) * cx_norm.clamp(0.0, 1.0);
    let cy = (h as f32) * cy_norm.clamp(0.0, 1.0);
    let taps = usize::from(samples.clamp(4, 24));
    let inv = 1.0 / (taps as f32);
    let mut pixels = Vec::with_capacity(w * h);

    for y in 0..h {
        let vy = (y as f32) - cy;
        for x in 0..w {
            let vx = (x as f32) - cx;
            let mut acc = [0.0_f32; 4];
            for k in 0..taps {
                let f = (k as f32) / ((taps - 1).max(1) as f32) - 0.5;
                let zoom = 1.0 - f * str_c;
                let ang = f * spin;
                let (sa, ca) = ang.sin_cos();
                let sx = cx + (vx * ca - vy * sa) * zoom;
                let sy = cy + (vx * sa + vy * ca) * zoom;
                let s = sample_linear_bilinear(src, sx, sy);
                acc[0] += s[0] * s[3];
                acc[1] += s[1] * s[3];
                acc[2] += s[2] * s[3];
                acc[3] += s[3];
            }
            let a = (acc[3] * inv).clamp(0.0, 1.0);
            if a <= 1e-6 {
                pixels.push([0.0, 0.0, 0.0, 0.0]);
            } else {
                let inv_a = inv / a;
                pixels.push([acc[0] * inv_a, acc[1] * inv_a, acc[2] * inv_a, a]);
            }
        }
    }
    LinearImageF32 {
        width: src.width,
        height: src.height,
        pixels,
    }
}

/// FilmCraft Ultra Key: Y'CbCr chroma projection + optional Gaussian matte choke/soften + spill suppression.
#[allow(clippy::too_many_arguments)]
fn apply_ultra_key_f32(
    img: &mut LinearImageF32,
    color_tok: &str,
    tolerance: f32,
    softness: f32,
    choke_px: f32,
    despill: f32,
    bg_luma_preserve: bool,
    theme: &DocumentTheme,
) {
    let key_rgba = Rgba8::resolve(color_tok, theme).unwrap_or(Rgba8::new(0, 177, 64, 255));
    let kr = f32::from(key_rgba.r) / 255.0;
    let kg = f32::from(key_rgba.g) / 255.0;
    let kb = f32::from(key_rgba.b) / 255.0;
    let (_, kcb, kcr) = rgb_to_ycbcr_709(kr, kg, kb);
    let k_mag = kcb.hypot(kcr).max(1e-4);
    let ux = kcb / k_mag;
    let uy = kcr / k_mag;

    let tol = tolerance.clamp(0.01, 0.95);
    let soft = softness.clamp(0.01, 0.8);
    let w = img.width as usize;
    let h = img.height as usize;

    let mut matte = Vec::with_capacity(w * h);
    for p in &img.pixels {
        let sr = linear_to_srgb(p[0]);
        let sg = linear_to_srgb(p[1]);
        let sb = linear_to_srgb(p[2]);
        let (_, cb, cr) = rgb_to_ycbcr_709(sr, sg, sb);
        let proj = cb * ux + cr * uy;
        let perp = (-cb * uy + cr * ux).abs();
        // Key strength increases when chroma aligns with key hue (proj > 0) and has small perp deviation
        let dist = ((proj - k_mag).abs() * 0.45 + perp * 1.15)
            .max(if proj < 0.0 { 1.0 } else { 0.0 });
        let alpha = smoothstep_f32(tol * 0.55, tol * 0.55 + soft, dist);
        matte.push(alpha);
    }

    if choke_px.abs() > 0.25 {
        let blur_r = choke_px.abs().clamp(0.5, 16.0);
        let blurred = box_gaussian_scalar_f32(&matte, w, h, blur_r);
        let bias: f32 = if choke_px > 0.0 { 0.35 } else { -0.35 };
        for (m, b) in matte.iter_mut().zip(blurred.iter()) {
            *m = smoothstep_f32(
                (0.2_f32 + bias).clamp(0.0, 0.95),
                (0.8_f32 + bias).clamp(0.05, 1.0),
                *b,
            );
        }
    }

    let desp = despill.clamp(0.0, 1.0);
    let key_is_green = kg >= kr && kg >= kb;
    let key_is_blue = kb > kr && kb > kg;

    for (p, &a) in img.pixels.iter_mut().zip(matte.iter()) {
        p[3] = (p[3] * a).clamp(0.0, 1.0);
        if desp > 1e-3 && p[3] > 1e-4 {
            let luma_before = linear_luma([p[0], p[1], p[2]]);
            if key_is_green {
                let cap = p[0].max(p[2]);
                let excess = (p[1] - cap).max(0.0) * desp;
                p[1] = (p[1] - excess).max(0.0);
            } else if key_is_blue {
                let cap = p[0].max(p[1]);
                let excess = (p[2] - cap).max(0.0) * desp;
                p[2] = (p[2] - excess).max(0.0);
            } else {
                let cap = p[1].max(p[2]);
                let excess = (p[0] - cap).max(0.0) * desp;
                p[0] = (p[0] - excess).max(0.0);
            }
            if bg_luma_preserve {
                let luma_after = linear_luma([p[0], p[1], p[2]]);
                if luma_after > 1e-5 {
                    let gain = (luma_before / luma_after).clamp(0.75, 1.35);
                    p[0] *= gain;
                    p[1] *= gain;
                    p[2] *= gain;
                }
            }
        }
    }
}

/// FilmCraft Logo Cutout: recovers clean straight foreground RGB and minimal gamut-edge alpha
/// for logos/artwork rendered over a uniform flat background color `bg_color`.
fn apply_logo_cutout_f32(
    img: &mut LinearImageF32,
    bg_color: &str,
    tolerance: f32,
    softness: f32,
    theme: &DocumentTheme,
) {
    let bg_u8 = Rgba8::resolve(bg_color, theme).unwrap_or(Rgba8::new(255, 255, 255, 255));
    let bg = [
        srgb_to_linear(f32::from(bg_u8.r) / 255.0),
        srgb_to_linear(f32::from(bg_u8.g) / 255.0),
        srgb_to_linear(f32::from(bg_u8.b) / 255.0),
    ];
    let tol = tolerance.clamp(0.005, 0.5);
    let soft = softness.clamp(0.005, 0.5);

    for p in &mut img.pixels {
        // Minimal alpha `a` so that F = (C - (1-a)*B)/a lies inside [0, 1]^3 for all channels
        let mut a_min = 0.0_f32;
        for c in 0..3 {
            let diff = p[c] - bg[c];
            let req = if diff > 1e-6 {
                diff / (1.0 - bg[c]).max(1e-4)
            } else if diff < -1e-6 {
                (-diff) / bg[c].max(1e-4)
            } else {
                0.0
            };
            a_min = a_min.max(req);
        }
        let alpha = smoothstep_f32(tol, tol + soft, a_min).clamp(0.0, 1.0);
        if alpha <= 1e-4 {
            *p = [0.0, 0.0, 0.0, 0.0];
        } else {
            let inv_a = 1.0 / alpha;
            for c in 0..3 {
                p[c] = ((p[c] - (1.0 - alpha) * bg[c]) * inv_a).clamp(0.0, 1.5);
            }
            p[3] = (p[3] * alpha).clamp(0.0, 1.0);
        }
    }
}

// ── FilmCraft Auto Color Match (Oklab 3-Band + Skin-Protected Levenberg-Marquardt) ──

/// Extracts a compact 3-band Oklab + skin-tone signature from any linear frame (downsampled <= 96px).
pub fn extract_color_match_stats(img: &LinearImageF32) -> ColorMatchStats {
    let w = img.width.max(1);
    let h = img.height.max(1);
    let step = (w.max(h) / COLOR_MATCH_SAMPLE_MAX_DIM).max(1) as usize;

    let mut s_sum = [0.0_f64; 3];
    let mut m_sum = [0.0_f64; 3];
    let mut h_sum = [0.0_f64; 3];
    let mut s_w = 0.0_f64;
    let mut m_w = 0.0_f64;
    let mut h_w = 0.0_f64;
    let mut c_sum = 0.0_f64;
    let mut px_cnt = 0.0_f64;
    let mut skin_cos = 0.0_f64;
    let mut skin_sin = 0.0_f64;
    let mut skin_w = 0.0_f64;

    for y in (0..h as usize).step_by(step) {
        let row = y * (w as usize);
        for x in (0..w as usize).step_by(step) {
            let p = img.pixels[row + x];
            if p[3] < 0.25 {
                continue;
            }
            let lab = linear_rgb_to_oklab([p[0], p[1], p[2]]);
            let lch = oklab_to_oklch(lab);
            let (ws, wm, wh) = tonal_band_weights(lab[0]);
            for c in 0..3 {
                s_sum[c] += f64::from(lab[c]) * f64::from(ws);
                m_sum[c] += f64::from(lab[c]) * f64::from(wm);
                h_sum[c] += f64::from(lab[c]) * f64::from(wh);
            }
            s_w += f64::from(ws);
            m_w += f64::from(wm);
            h_w += f64::from(wh);
            c_sum += f64::from(lch[1]);
            px_cnt += 1.0;

            // Oklab skin-tone sector: hue 20°..75°, moderate chroma & lightness
            if lch[2] >= 20.0 && lch[2] <= 75.0 && lch[1] >= 0.03 && lch[1] <= 0.18 && lch[0] >= 0.25 && lch[0] <= 0.88 {
                let rad = f64::from(lch[2]).to_radians();
                let wt = f64::from(lch[1]);
                skin_cos += rad.cos() * wt;
                skin_sin += rad.sin() * wt;
                skin_w += wt;
            }
        }
    }

    let div3 = |sum: [f64; 3], wt: f64, fallback: [f32; 3]| -> [f32; 3] {
        if wt <= 1e-6 {
            fallback
        } else {
            [(sum[0] / wt) as f32, (sum[1] / wt) as f32, (sum[2] / wt) as f32]
        }
    };

    let skin_hue_deg = if skin_w > 1e-4 {
        Some(skin_sin.atan2(skin_cos).to_degrees().rem_euclid(360.0) as f32)
    } else {
        None
    };

    ColorMatchStats {
        shadow_lab: div3(s_sum, s_w, [0.2, 0.0, 0.0]),
        mid_lab: div3(m_sum, m_w, [0.5, 0.0, 0.0]),
        high_lab: div3(h_sum, h_w, [0.85, 0.0, 0.0]),
        mean_chroma: if px_cnt > 0.0 { (c_sum / px_cnt) as f32 } else { 0.05 },
        skin_hue_deg,
        skin_weight: if px_cnt > 0.0 { (skin_w / px_cnt) as f32 } else { 0.0 },
    }
}

/// Solves 10 Oklab grading parameters via damped Levenberg-Marquardt (12 iters, 10×10 Gaussian
/// elimination with partial pivoting) and applies the shot-matched grade with skin-hue guard (<= 8°).
pub fn solve_and_apply_color_match(
    img: &mut LinearImageF32,
    reference: &ColorMatchStats,
    strength: f32,
    skin_protect: bool,
) {
    let str_c = strength.clamp(0.0, 1.0);
    if str_c <= 1e-4 {
        return;
    }
    let src_stats = extract_color_match_stats(img);
    // Downsample Oklab samples for fast 12-iteration Levenberg-Marquardt solve
    let w = img.width.max(1);
    let h = img.height.max(1);
    let step = (w.max(h) / COLOR_MATCH_SAMPLE_MAX_DIM).max(1) as usize;
    let mut samples: Vec<[f32; 3]> = Vec::new();
    for y in (0..h as usize).step_by(step) {
        let row = y * (w as usize);
        for x in (0..w as usize).step_by(step) {
            let p = img.pixels[row + x];
            if p[3] >= 0.25 {
                samples.push(linear_rgb_to_oklab([p[0], p[1], p[2]]));
            }
        }
    }
    if samples.is_empty() {
        return;
    }

    // Parameters p[0..10]: [sL, sa, sb, mL, ma, mb, hL, ha, hb, chroma_delta]
    let mut params = [0.0_f64; 10];
    let mut lambda = 0.05_f64;

    let eval_residuals = |p: &[f64; 10]| -> [f64; 10] {
        let mut s_sum = [0.0_f64; 3];
        let mut m_sum = [0.0_f64; 3];
        let mut h_sum = [0.0_f64; 3];
        let mut s_w = 0.0_f64;
        let mut m_w = 0.0_f64;
        let mut h_w = 0.0_f64;
        let mut c_sum = 0.0_f64;
        for &lab in &samples {
            let graded = apply_match_params_oklab(lab, p);
            let (ws, wm, wh) = tonal_band_weights(graded[0]);
            for k in 0..3 {
                s_sum[k] += f64::from(graded[k]) * f64::from(ws);
                m_sum[k] += f64::from(graded[k]) * f64::from(wm);
                h_sum[k] += f64::from(graded[k]) * f64::from(wh);
            }
            s_w += f64::from(ws);
            m_w += f64::from(wm);
            h_w += f64::from(wh);
            c_sum += f64::from(graded[1].hypot(graded[2]));
        }
        let inv_s = 1.0 / s_w.max(1e-6);
        let inv_m = 1.0 / m_w.max(1e-6);
        let inv_h = 1.0 / h_w.max(1e-6);
        let inv_n = 1.0 / (samples.len() as f64);
        [
            s_sum[0] * inv_s - f64::from(reference.shadow_lab[0]),
            s_sum[1] * inv_s - f64::from(reference.shadow_lab[1]),
            s_sum[2] * inv_s - f64::from(reference.shadow_lab[2]),
            m_sum[0] * inv_m - f64::from(reference.mid_lab[0]),
            m_sum[1] * inv_m - f64::from(reference.mid_lab[1]),
            m_sum[2] * inv_m - f64::from(reference.mid_lab[2]),
            h_sum[0] * inv_h - f64::from(reference.high_lab[0]),
            h_sum[1] * inv_h - f64::from(reference.high_lab[1]),
            h_sum[2] * inv_h - f64::from(reference.high_lab[2]),
            c_sum * inv_n - f64::from(reference.mean_chroma),
        ]
    };

    let mut r = eval_residuals(&params);
    let mut cost: f64 = r.iter().map(|v| v * v).sum();
    let eps = 1e-3_f64;

    for _ in 0..12 {
        let mut jac = [[0.0_f64; 10]; 10];
        for col in 0..10 {
            let mut p_eps = params;
            p_eps[col] += eps;
            let r_eps = eval_residuals(&p_eps);
            for row in 0..10 {
                jac[row][col] = (r_eps[row] - r[row]) / eps;
            }
        }
        let mut a = [[0.0_f64; 10]; 10];
        let mut b = [0.0_f64; 10];
        for i in 0..10 {
            for j in 0..10 {
                let mut sum = 0.0;
                for row_j in &jac {
                    sum += row_j[i] * row_j[j];
                }
                a[i][j] = sum;
            }
            a[i][i] += lambda * (a[i][i].max(1e-4) + 1.0);
            let mut g = 0.0;
            for (row_j, &rk) in jac.iter().zip(r.iter()) {
                g += row_j[i] * rk;
            }
            b[i] = -g;
        }
        let Some(delta) = solve_linear_10x10(a, b) else {
            break;
        };
        let mut cand = params;
        for i in 0..10 {
            cand[i] = (cand[i] + delta[i]).clamp(-0.45, 0.45);
        }
        cand[9] = cand[9].clamp(-0.6, 0.8);
        let r_cand = eval_residuals(&cand);
        let cost_cand: f64 = r_cand.iter().map(|v| v * v).sum();
        if cost_cand < cost {
            params = cand;
            r = r_cand;
            cost = cost_cand;
            lambda = (lambda * 0.4).max(1e-5);
            if cost < 1e-6 {
                break;
            }
        } else {
            lambda = (lambda * 4.0).min(1e3);
        }
    }

    // Clamp skin-tone hue drift <= 8° when skin protection is enabled
    if skin_protect && let Some(src_skin_h) = src_stats.skin_hue_deg {
        let test_skin = [
            0.62_f32,
            0.09 * src_skin_h.to_radians().cos(),
            0.09 * src_skin_h.to_radians().sin(),
        ];
        let graded_skin = apply_match_params_oklab(test_skin, &params);
        let new_h = oklab_to_oklch(graded_skin)[2];
        let drift = hue_distance_deg(src_skin_h, new_h);
        if drift > COLOR_MATCH_MAX_SKIN_HUE_DEG {
            let damp = f64::from(COLOR_MATCH_MAX_SKIN_HUE_DEG / drift.max(1e-3));
            for idx in [1, 2, 4, 5, 7, 8] {
                params[idx] *= damp;
            }
        }
    }

    // Scale solved parameters by `strength` and apply cleanly to full linear frame
    for v in &mut params {
        *v *= f64::from(str_c);
    }
    for px in &mut img.pixels {
        if px[3] <= 1e-5 {
            continue;
        }
        let lab = linear_rgb_to_oklab([px[0], px[1], px[2]]);
        let graded = apply_match_params_oklab(lab, &params);
        let rgb = oklab_to_linear_rgb(graded);
        px[0] = rgb[0];
        px[1] = rgb[1];
        px[2] = rgb[2];
    }
}

#[inline]
fn tonal_band_weights(l: f32) -> (f32, f32, f32) {
    let ws = 1.0 - smoothstep_f32(0.18, 0.52, l);
    let wh = smoothstep_f32(0.48, 0.84, l);
    let wm = (1.0 - ws - wh).max(0.0);
    (ws, wm, wh)
}

#[inline]
fn apply_match_params_oklab(lab: [f32; 3], p: &[f64; 10]) -> [f32; 3] {
    let (ws, wm, wh) = tonal_band_weights(lab[0]);
    let dl = ws * (p[0] as f32) + wm * (p[3] as f32) + wh * (p[6] as f32);
    let da = ws * (p[1] as f32) + wm * (p[4] as f32) + wh * (p[7] as f32);
    let db = ws * (p[2] as f32) + wm * (p[5] as f32) + wh * (p[8] as f32);
    let c_mul = (1.0 + p[9] as f32).clamp(0.35, 1.85);
    [
        (lab[0] + dl).clamp(0.0, 1.2),
        (lab[1] * c_mul + da).clamp(-0.45, 0.45),
        (lab[2] * c_mul + db).clamp(-0.45, 0.45),
    ]
}

fn solve_linear_10x10(mut a: [[f64; 10]; 10], mut b: [f64; 10]) -> Option<[f64; 10]> {
    for col in 0..10 {
        let mut pivot = col;
        let mut max_abs = a[col][col].abs();
        for (row, a_row) in a.iter().enumerate().skip(col + 1) {
            let v = a_row[col].abs();
            if v > max_abs {
                max_abs = v;
                pivot = row;
            }
        }
        if max_abs < 1e-12 {
            return None;
        }
        if pivot != col {
            a.swap(col, pivot);
            b.swap(col, pivot);
        }
        let diag = a[col][col];
        let pivot_row = a[col];
        for row in (col + 1)..10 {
            let factor = a[row][col] / diag;
            a[row][col] = 0.0;
            for (dst_cell, &piv_cell) in a[row][(col + 1)..10]
                .iter_mut()
                .zip(pivot_row[(col + 1)..10].iter())
            {
                *dst_cell -= factor * piv_cell;
            }
            b[row] -= factor * b[col];
        }
    }
    let mut x = [0.0_f64; 10];
    for row in (0..10).rev() {
        let mut sum = b[row];
        for k in (row + 1)..10 {
            sum -= a[row][k] * x[k];
        }
        x[row] = sum / a[row][row];
    }
    Some(x)
}

// ── Math & Sampling Helpers ──────────────────────────────────────────────────

#[inline]
fn sample_linear_bilinear(img: &LinearImageF32, x: f32, y: f32) -> [f32; 4] {
    let x0 = x.floor() as i32;
    let y0 = y.floor() as i32;
    let fx = x - (x0 as f32);
    let fy = y - (y0 as f32);
    let ix = 1.0 - fx;
    let iy = 1.0 - fy;
    let p00 = img.get_clamped(x0, y0);
    let p10 = img.get_clamped(x0 + 1, y0);
    let p01 = img.get_clamped(x0, y0 + 1);
    let p11 = img.get_clamped(x0 + 1, y0 + 1);
    let mut out = [0.0_f32; 4];
    for c in 0..4 {
        let top = p00[c] * ix + p10[c] * fx;
        let bot = p01[c] * ix + p11[c] * fx;
        out[c] = top * iy + bot * fy;
    }
    out
}

#[inline]
fn rgb_to_ycbcr_709(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let cb = -0.1146 * r - 0.3854 * g + 0.5 * b;
    let cr = 0.5 * r - 0.4542 * g - 0.0458 * b;
    (y, cb, cr)
}

fn invert_mat3(m: [[f64; 3]; 3]) -> Option<[[f64; 3]; 3]> {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = -(m[1][0] * m[2][2] - m[1][2] * m[2][0]);
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = 1.0 / det;
    Some([
        [
            c00 * inv,
            -(m[0][1] * m[2][2] - m[0][2] * m[2][1]) * inv,
            (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv,
        ],
        [
            c01 * inv,
            (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv,
            -(m[0][0] * m[1][2] - m[0][2] * m[1][0]) * inv,
        ],
        [
            c02 * inv,
            -(m[0][0] * m[2][1] - m[0][1] * m[2][0]) * inv,
            (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv,
        ],
    ])
}

fn rasterize_bez_alpha_mask(width: u16, height: u16, path: &BezPath) -> Vec<f32> {
    let mut ctx = RenderContext::new_with(
        width,
        height,
        RenderSettings {
            level: Level::new(),
            num_threads: 0,
        },
    );
    let mut res = Resources::new();
    ctx.set_transform(Affine::IDENTITY);
    ctx.set_paint(Rgba8::new(255, 255, 255, 255).to_vello_color());
    ctx.fill_path(path);
    ctx.flush();
    let mut pm = Pixmap::new(width, height);
    ctx.render(&mut pm, &mut res);
    pm.data_as_u8_slice()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|px| f32::from(px[3]) / 255.0)
        .collect()
}

fn default_echo_count() -> u8 {
    4
}
fn default_echo_delay() -> f32 {
    -0.04
}
fn default_echo_intensity() -> f32 {
    0.72
}
fn default_echo_decay() -> f32 {
    0.62
}
fn default_fov_deg() -> f32 {
    42.0
}
fn default_glow_threshold() -> f32 {
    0.65
}
fn default_glow_radius() -> f32 {
    16.0
}
fn default_glow_intensity() -> f32 {
    0.55
}
fn default_halation_strength() -> f32 {
    0.25
}
fn default_ca_amount() -> f32 {
    3.5
}
fn default_true_fx() -> bool {
    true
}
fn default_glitch_amount() -> f32 {
    0.35
}
fn default_glitch_block() -> u32 {
    18
}
fn default_glitch_split() -> f32 {
    8.0
}
fn default_glitch_scanline() -> f32 {
    0.4
}
fn default_fx_seed() -> u64 {
    0x5A45_4E4B_4F56_4658
}
fn default_disp_amount() -> f32 {
    14.0
}
fn default_disp_scale() -> f32 {
    64.0
}
fn default_disp_octaves() -> u8 {
    3
}
fn default_dir_blur_len() -> f32 {
    16.0
}
fn default_blur_samples() -> u8 {
    11
}
fn default_half_fx() -> f32 {
    0.5
}
fn default_zoom_blur_strength() -> f32 {
    0.16
}
fn default_key_color() -> String {
    "#00b140".into()
}
fn default_key_tol() -> f32 {
    0.24
}
fn default_key_soft() -> f32 {
    0.12
}
fn default_key_despill() -> f32 {
    0.75
}
fn default_white_bg() -> String {
    "#ffffff".into()
}
fn default_cutout_tol() -> f32 {
    0.04
}
fn default_cutout_soft() -> f32 {
    0.08
}
fn default_one_fx() -> f32 {
    1.0
}
