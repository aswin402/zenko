//! Non-Destructive Multi-Layer Document Compositor with Groups, Blend-If Split Sliders,
//! 2D EDT Layer Styles (Bevel/Emboss, Stroke, Outer/Inner Glow, Drop/Inner Shadow),
//! Per-Layer Masks & Smart Filters (100% pure Rust, 32-bit linear light).

use crate::constants::Rgba8;
use crate::darkroom::{
    LinearImageF32, MaskSpec, composite_layer_linear_f32, evaluate_mask_f32, linear_luma,
    linear_to_srgb, srgb_u8_to_linear, validate_darkroom_dims,
};
use crate::error::{ZStudioError, ZStudioResult};
use crate::photo_algo::{edt_2d, gaussian_blur_plane_f32, smoothstep};
use crate::photo_ops::{
    BlendMode, PhotoOp, RgbaImage, apply_photo_pipeline_f32, blend_rgb,
};
use serde::{Deserialize, Serialize};
use zenko_zcraft::constants::DocumentTheme;

pub const MAX_DOCUMENT_LAYERS: usize = 64;
pub const MAX_LAYER_GROUP_DEPTH: usize = 8;

/// Channel evaluated by Photoshop-style Blend-If split ranges.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlendIfChannel {
    #[default]
    Gray,
    Red,
    Green,
    Blue,
}

/// Split-slider Blend-If range (`[0..1]`): pixels below `black_min` or above `white_max` become
/// transparent (`0.0`), pixels in `[black_max..white_min]` stay opaque (`1.0`), and split spans
/// `[black_min..black_max]` / `[white_min..white_max]` feather linearly!
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BlendIfRange {
    pub black_min: f32,
    pub black_max: f32,
    pub white_min: f32,
    pub white_max: f32,
}

impl Default for BlendIfRange {
    fn default() -> Self {
        Self {
            black_min: 0.0,
            black_max: 0.0,
            white_min: 1.0,
            white_max: 1.0,
        }
    }
}

impl BlendIfRange {
    #[inline]
    pub fn is_identity(&self) -> bool {
        self.black_min <= 0.0
            && self.black_max <= 0.0
            && self.white_min >= 1.0
            && self.white_max >= 1.0
    }

    #[inline]
    pub fn eval(&self, v: f32) -> f32 {
        let v = v.clamp(0.0, 1.0);
        let lo = if self.black_max <= self.black_min {
            if v < self.black_min { 0.0 } else { 1.0 }
        } else {
            ((v - self.black_min) / (self.black_max - self.black_min)).clamp(0.0, 1.0)
        };
        let hi = if self.white_max <= self.white_min {
            if v > self.white_max { 0.0 } else { 1.0 }
        } else {
            ((self.white_max - v) / (self.white_max - self.white_min)).clamp(0.0, 1.0)
        };
        lo.min(hi)
    }
}

/// Dual Blend-If specification (evaluates both `this_layer` and `underlying_layer`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BlendIfSpec {
    pub channel: BlendIfChannel,
    pub this_layer: BlendIfRange,
    pub underlying_layer: BlendIfRange,
}

impl BlendIfSpec {
    #[inline]
    pub fn is_identity(&self) -> bool {
        self.this_layer.is_identity() && self.underlying_layer.is_identity()
    }

    #[inline]
    fn sample_channel(px: [f32; 4], ch: BlendIfChannel) -> f32 {
        match ch {
            BlendIfChannel::Gray => linear_to_srgb(linear_luma([px[0], px[1], px[2]])),
            BlendIfChannel::Red => linear_to_srgb(px[0]),
            BlendIfChannel::Green => linear_to_srgb(px[1]),
            BlendIfChannel::Blue => linear_to_srgb(px[2]),
        }
    }

    #[inline]
    pub fn factor(&self, src_px: [f32; 4], dst_px: [f32; 4]) -> f32 {
        let s = self.this_layer.eval(Self::sample_channel(src_px, self.channel));
        let d = self
            .underlying_layer
            .eval(Self::sample_channel(dst_px, self.channel));
        (s * d).clamp(0.0, 1.0)
    }
}

/// Position of an exact 2D EDT Stroke layer style.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrokePosition {
    #[default]
    Outside,
    Inside,
    Center,
}

/// Declarative 2D-EDT Layer Styles (rendered cleanly at 32-bit float precision).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "style", rename_all = "snake_case")]
pub enum LayerStyleEffect {
    DropShadow {
        #[serde(default = "default_shadow_color")]
        color: String,
        #[serde(default = "default_style_shadow_op")]
        opacity: f32,
        #[serde(default = "default_shadow_angle")]
        angle_deg: f32,
        #[serde(default = "default_shadow_dist")]
        distance_px: f32,
        #[serde(default)]
        spread_px: f32,
        #[serde(default = "default_shadow_size")]
        size_px: f32,
        #[serde(default = "default_multiply_mode")]
        blend_mode: BlendMode,
    },
    InnerShadow {
        #[serde(default = "default_shadow_color")]
        color: String,
        #[serde(default = "default_style_shadow_op")]
        opacity: f32,
        #[serde(default = "default_shadow_angle")]
        angle_deg: f32,
        #[serde(default = "default_inner_dist")]
        distance_px: f32,
        #[serde(default)]
        choke_px: f32,
        #[serde(default = "default_inner_size")]
        size_px: f32,
        #[serde(default = "default_multiply_mode")]
        blend_mode: BlendMode,
    },
    OuterGlow {
        #[serde(default = "default_glow_color")]
        color: String,
        #[serde(default = "default_style_glow_op")]
        opacity: f32,
        #[serde(default)]
        spread_px: f32,
        #[serde(default = "default_shadow_size")]
        size_px: f32,
        #[serde(default = "default_screen_mode")]
        blend_mode: BlendMode,
    },
    InnerGlow {
        #[serde(default = "default_glow_color")]
        color: String,
        #[serde(default = "default_style_glow_op")]
        opacity: f32,
        #[serde(default)]
        choke_px: f32,
        #[serde(default = "default_inner_size")]
        size_px: f32,
        #[serde(default = "default_screen_mode")]
        blend_mode: BlendMode,
    },
    Stroke {
        #[serde(default = "default_glow_color")]
        color: String,
        #[serde(default = "default_one_l")]
        opacity: f32,
        #[serde(default = "default_stroke_size")]
        size_px: f32,
        #[serde(default)]
        position: StrokePosition,
        #[serde(default)]
        blend_mode: BlendMode,
    },
    BevelEmboss {
        #[serde(default = "default_bevel_depth")]
        depth: f32,
        #[serde(default = "default_bevel_size")]
        size_px: f32,
        #[serde(default = "default_shadow_angle")]
        angle_deg: f32,
        #[serde(default = "default_bevel_alt")]
        altitude_deg: f32,
        #[serde(default = "default_white_color")]
        highlight_color: String,
        #[serde(default = "default_shadow_color")]
        shadow_color: String,
        #[serde(default = "default_style_glow_op")]
        highlight_opacity: f32,
        #[serde(default = "default_style_shadow_op")]
        shadow_opacity: f32,
    },
}

fn default_shadow_color() -> String {
    "#000000".into()
}
fn default_white_color() -> String {
    "#ffffff".into()
}
fn default_glow_color() -> String {
    "#ea5829".into()
}
fn default_style_shadow_op() -> f32 {
    0.55
}
fn default_style_glow_op() -> f32 {
    0.70
}
fn default_shadow_angle() -> f32 {
    120.0
}
fn default_shadow_dist() -> f32 {
    8.0
}
fn default_inner_dist() -> f32 {
    4.0
}
fn default_shadow_size() -> f32 {
    12.0
}
fn default_inner_size() -> f32 {
    8.0
}
fn default_stroke_size() -> f32 {
    4.0
}
fn default_bevel_depth() -> f32 {
    1.0
}
fn default_bevel_size() -> f32 {
    6.0
}
fn default_bevel_alt() -> f32 {
    35.0
}
fn default_one_l() -> f32 {
    1.0
}
fn default_true_l() -> bool {
    true
}
fn default_multiply_mode() -> BlendMode {
    BlendMode::Multiply
}
fn default_screen_mode() -> BlendMode {
    BlendMode::Screen
}

/// Non-destructive recursive layer node (Raster, SolidFill, Adjustment, or Group).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PhotoLayerNode {
    /// Raster layer populated from a jailed `image_path` (or embedded `inline_rgba` in tests).
    Raster {
        #[serde(default)]
        id: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        image_path: Option<String>,
        #[serde(skip)]
        inline_rgba: Option<RgbaImage>,
        #[serde(default)]
        x: i32,
        #[serde(default)]
        y: i32,
        #[serde(default = "default_one_l")]
        opacity: f32,
        #[serde(default = "default_one_l")]
        fill_opacity: f32,
        #[serde(default)]
        blend_mode: BlendMode,
        #[serde(default = "default_true_l")]
        visible: bool,
        #[serde(default)]
        mask: Option<MaskSpec>,
        #[serde(default)]
        blend_if: BlendIfSpec,
        #[serde(default)]
        styles: Vec<LayerStyleEffect>,
        #[serde(default)]
        smart_filters: Vec<PhotoOp>,
    },
    /// Procedural solid-color fill layer (respects mask, Blend-If, and 2D EDT Layer Styles).
    SolidFill {
        #[serde(default)]
        id: String,
        #[serde(default)]
        name: String,
        color: String,
        #[serde(default = "default_one_l")]
        opacity: f32,
        #[serde(default = "default_one_l")]
        fill_opacity: f32,
        #[serde(default)]
        blend_mode: BlendMode,
        #[serde(default = "default_true_l")]
        visible: bool,
        #[serde(default)]
        mask: Option<MaskSpec>,
        #[serde(default)]
        blend_if: BlendIfSpec,
        #[serde(default)]
        styles: Vec<LayerStyleEffect>,
    },
    /// Non-destructive Adjustment Layer applying `ops` to the composite stack below it, gated by
    /// `mask`, `blend_if`, `blend_mode`, and `opacity`.
    Adjustment {
        #[serde(default)]
        id: String,
        #[serde(default)]
        name: String,
        ops: Vec<PhotoOp>,
        #[serde(default = "default_one_l")]
        opacity: f32,
        #[serde(default)]
        blend_mode: BlendMode,
        #[serde(default = "default_true_l")]
        visible: bool,
        #[serde(default)]
        mask: Option<MaskSpec>,
        #[serde(default)]
        blend_if: BlendIfSpec,
    },
    /// Layer Group supporting both `pass_through: true` (children adjust backdrop directly) and
    /// `pass_through: false` (isolated offscreen composite + group mask + group Layer Styles).
    Group {
        #[serde(default)]
        id: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        pass_through: bool,
        #[serde(default = "default_one_l")]
        opacity: f32,
        #[serde(default)]
        blend_mode: BlendMode,
        #[serde(default = "default_true_l")]
        visible: bool,
        #[serde(default)]
        mask: Option<MaskSpec>,
        #[serde(default)]
        blend_if: BlendIfSpec,
        #[serde(default)]
        styles: Vec<LayerStyleEffect>,
        #[serde(default)]
        children: Vec<PhotoLayerNode>,
    },
}

/// Complete non-destructive layered photo document specification.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PhotoDocumentSpec {
    pub width: u32,
    pub height: u32,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default)]
    pub layers: Vec<PhotoLayerNode>,
}

/// Composites `src` onto `dst` with per-pixel Blend-If split modulation & 16 W3C blend modes.
pub fn composite_with_blend_if_linear(
    dst: &mut LinearImageF32,
    src: &LinearImageF32,
    opacity: f32,
    mode: BlendMode,
    blend_if: BlendIfSpec,
) {
    let op = opacity.clamp(0.0, 1.0);
    if op <= 1e-5 || dst.width != src.width || dst.height != src.height {
        return;
    }
    if blend_if.is_identity() {
        composite_layer_linear_f32(dst, src, 0, 0, op, mode);
        return;
    }
    for (d, &s) in dst.pixels.iter_mut().zip(&src.pixels) {
        let bf = blend_if.factor(s, *d);
        let sa = (s[3] * op * bf).clamp(0.0, 1.0);
        if sa <= 1e-6 {
            continue;
        }
        let da = d[3].clamp(0.0, 1.0);
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-6 {
            *d = [0.0, 0.0, 0.0, 0.0];
            continue;
        }
        let s_rgb = [
            linear_to_srgb(s[0]),
            linear_to_srgb(s[1]),
            linear_to_srgb(s[2]),
        ];
        let d_rgb = [
            linear_to_srgb(d[0]),
            linear_to_srgb(d[1]),
            linear_to_srgb(d[2]),
        ];
        let (br, bg, bb) = blend_rgb(
            mode,
            (d_rgb[0], d_rgb[1], d_rgb[2]),
            (s_rgb[0], s_rgb[1], s_rgb[2]),
        );
        let b_lin = [
            crate::darkroom::srgb_to_linear(br),
            crate::darkroom::srgb_to_linear(bg),
            crate::darkroom::srgb_to_linear(bb),
        ];
        let inv = 1.0 / out_a;
        for c in 0..3 {
            let num = (1.0 - sa) * da * d[c] + (1.0 - da) * sa * s[c] + sa * da * b_lin[c];
            d[c] = (num * inv).max(0.0);
        }
        d[3] = out_a.clamp(0.0, 1.0);
    }
}

fn color_to_linear(token: &str, theme: &DocumentTheme, fallback: Rgba8) -> [f32; 3] {
    let c = Rgba8::resolve(token, theme).unwrap_or(fallback);
    [
        srgb_u8_to_linear(c.r),
        srgb_u8_to_linear(c.g),
        srgb_u8_to_linear(c.b),
    ]
}

/// Applies all 2D-EDT Layer Styles (`DropShadow`, `OuterGlow`, `Stroke`, `InnerShadow`,
/// `InnerGlow`, `BevelEmboss`) around a layer's alpha silhouette and composites the layer + styles
/// cleanly onto `dst`.
fn composite_styled_layer(
    dst: &mut LinearImageF32,
    layer: &LinearImageF32,
    opacity: f32,
    fill_opacity: f32,
    mode: BlendMode,
    blend_if: BlendIfSpec,
    styles: &[LayerStyleEffect],
    theme: &DocumentTheme,
) -> ZStudioResult<()> {
    let w = layer.width as usize;
    let h = layer.height as usize;
    let n = w * h;
    if styles.is_empty() {
        composite_with_blend_if_linear(dst, layer, opacity * fill_opacity, mode, blend_if);
        return Ok(());
    }

    let alpha: Vec<f32> = layer.pixels.iter().map(|p| p[3].clamp(0.0, 1.0)).collect();
    let solid: Vec<bool> = alpha.iter().map(|&a| a >= 0.5).collect();
    let inv_solid: Vec<bool> = solid.iter().map(|&s| !s).collect();
    let d_out = edt_2d(&solid, w, h); // distance outside shape (0 inside)
    let d_in = edt_2d(&inv_solid, w, h); // distance inside shape (0 outside)

    // 1. Behind-layer effects: DropShadow & OuterGlow
    for st in styles {
        match st {
            LayerStyleEffect::DropShadow {
                color,
                opacity: sop,
                angle_deg,
                distance_px,
                spread_px,
                size_px,
                blend_mode,
            } => {
                let rad = angle_deg.to_radians();
                let ox = (distance_px * rad.cos()).round() as i32;
                let oy = (distance_px * rad.sin()).round() as i32;
                let col = color_to_linear(color, theme, Rgba8::new(0, 0, 0, 255));
                let mut shifted = vec![0.0_f32; n];
                let sp = spread_px.max(0.0);
                for y in 0..h {
                    for x in 0..w {
                        let sx = x as i32 - ox;
                        let sy = y as i32 - oy;
                        if sx >= 0 && sy >= 0 && sx < w as i32 && sy < h as i32 {
                            let si = sy as usize * w + sx as usize;
                            shifted[y * w + x] = if sp > 0.5 {
                                (1.0 - smoothstep(sp, sp + 1.0, d_out[si])).max(alpha[si])
                            } else {
                                alpha[si]
                            };
                        }
                    }
                }
                let blurred = if *size_px > 0.4 {
                    gaussian_blur_plane_f32(&shifted, w, h, (*size_px * 0.45).clamp(0.3, 48.0))
                } else {
                    shifted
                };
                let mut fx = LinearImageF32::new_zeroed(layer.width, layer.height)?;
                let eff_op = (opacity * sop.clamp(0.0, 1.0)).clamp(0.0, 1.0);
                for i in 0..n {
                    fx.pixels[i] = [col[0], col[1], col[2], blurred[i] * eff_op];
                }
                composite_layer_linear_f32(dst, &fx, 0, 0, 1.0, *blend_mode);
            }
            LayerStyleEffect::OuterGlow {
                color,
                opacity: gop,
                spread_px,
                size_px,
                blend_mode,
            } => {
                let col = color_to_linear(color, theme, Rgba8::new(234, 88, 41, 255));
                let sp = spread_px.max(0.0);
                let sz = size_px.max(1.0);
                let mut fx = LinearImageF32::new_zeroed(layer.width, layer.height)?;
                let eff_op = (opacity * gop.clamp(0.0, 1.0)).clamp(0.0, 1.0);
                for i in 0..n {
                    let g = (1.0 - smoothstep(sp, sp + sz, d_out[i])) * (1.0 - alpha[i]);
                    fx.pixels[i] = [col[0], col[1], col[2], (g * eff_op).clamp(0.0, 1.0)];
                }
                composite_layer_linear_f32(dst, &fx, 0, 0, 1.0, *blend_mode);
            }
            _ => {}
        }
    }

    // 2. Main layer body (modulated by `opacity * fill_opacity` + Blend-If)
    let body_op = (opacity * fill_opacity).clamp(0.0, 1.0);
    if body_op > 1e-5 {
        composite_with_blend_if_linear(dst, layer, body_op, mode, blend_if);
    }

    // 3. In-shape & border effects: InnerShadow, InnerGlow, BevelEmboss, Stroke
    for st in styles {
        match st {
            LayerStyleEffect::InnerShadow {
                color,
                opacity: sop,
                angle_deg,
                distance_px,
                choke_px,
                size_px,
                blend_mode,
            } => {
                let rad = angle_deg.to_radians();
                let ox = (distance_px * rad.cos()).round() as i32;
                let oy = (distance_px * rad.sin()).round() as i32;
                let col = color_to_linear(color, theme, Rgba8::new(0, 0, 0, 255));
                let mut inv_shifted = vec![1.0_f32; n];
                let ch = choke_px.max(0.0);
                for y in 0..h {
                    for x in 0..w {
                        let sx = x as i32 - ox;
                        let sy = y as i32 - oy;
                        if sx >= 0 && sy >= 0 && sx < w as i32 && sy < h as i32 {
                            let si = sy as usize * w + sx as usize;
                            let inside = if ch > 0.5 {
                                smoothstep(ch, ch + 1.0, d_in[si])
                            } else {
                                alpha[si]
                            };
                            inv_shifted[y * w + x] = (1.0 - inside).clamp(0.0, 1.0);
                        }
                    }
                }
                let blurred = if *size_px > 0.4 {
                    gaussian_blur_plane_f32(&inv_shifted, w, h, (*size_px * 0.45).clamp(0.3, 48.0))
                } else {
                    inv_shifted
                };
                let mut fx = LinearImageF32::new_zeroed(layer.width, layer.height)?;
                let eff_op = (opacity * sop.clamp(0.0, 1.0)).clamp(0.0, 1.0);
                for i in 0..n {
                    fx.pixels[i] = [col[0], col[1], col[2], (blurred[i] * alpha[i] * eff_op).clamp(0.0, 1.0)];
                }
                composite_layer_linear_f32(dst, &fx, 0, 0, 1.0, *blend_mode);
            }
            LayerStyleEffect::InnerGlow {
                color,
                opacity: gop,
                choke_px,
                size_px,
                blend_mode,
            } => {
                let col = color_to_linear(color, theme, Rgba8::new(234, 88, 41, 255));
                let ch = choke_px.max(0.0);
                let sz = size_px.max(1.0);
                let mut fx = LinearImageF32::new_zeroed(layer.width, layer.height)?;
                let eff_op = (opacity * gop.clamp(0.0, 1.0)).clamp(0.0, 1.0);
                for i in 0..n {
                    let g = (1.0 - smoothstep(ch, ch + sz, d_in[i])) * alpha[i];
                    fx.pixels[i] = [col[0], col[1], col[2], (g * eff_op).clamp(0.0, 1.0)];
                }
                composite_layer_linear_f32(dst, &fx, 0, 0, 1.0, *blend_mode);
            }
            LayerStyleEffect::BevelEmboss {
                depth,
                size_px,
                angle_deg,
                altitude_deg,
                highlight_color,
                shadow_color,
                highlight_opacity,
                shadow_opacity,
            } => {
                let sz = size_px.clamp(1.0, 64.0);
                let dep = depth.clamp(0.1, 5.0);
                let mut height = vec![0.0_f32; n];
                for i in 0..n {
                    height[i] = (d_in[i] / sz).clamp(0.0, 1.0) * alpha[i];
                }
                let az = angle_deg.to_radians();
                let el = altitude_deg.clamp(5.0, 85.0).to_radians();
                let lx = az.cos() * el.cos();
                let ly = -az.sin() * el.cos();
                let lz = el.sin();
                let hi_col = color_to_linear(highlight_color, theme, Rgba8::new(255, 255, 255, 255));
                let sh_col = color_to_linear(shadow_color, theme, Rgba8::new(0, 0, 0, 255));
                let mut hi_fx = LinearImageF32::new_zeroed(layer.width, layer.height)?;
                let mut sh_fx = LinearImageF32::new_zeroed(layer.width, layer.height)?;
                let hi_op = (opacity * highlight_opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0);
                let sh_op = (opacity * shadow_opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0);

                for y in 0..h {
                    let yu = y.saturating_sub(1) * w;
                    let yd = (y + 1).min(h - 1) * w;
                    let row = y * w;
                    for x in 0..w {
                        let i = row + x;
                        if alpha[i] <= 1e-3 || d_in[i] > sz + 1.5 {
                            hi_fx.pixels[i] = [0.0, 0.0, 0.0, 0.0];
                            sh_fx.pixels[i] = [0.0, 0.0, 0.0, 0.0];
                            continue;
                        }
                        let xl = x.saturating_sub(1);
                        let xr = (x + 1).min(w - 1);
                        let gx = (height[row + xr] - height[row + xl]) * 0.5 * sz * dep;
                        let gy = (height[yd + x] - height[yu + x]) * 0.5 * sz * dep;
                        let inv_n = 1.0 / (gx * gx + gy * gy + 1.0).sqrt();
                        let nx = -gx * inv_n;
                        let ny = -gy * inv_n;
                        let nz = inv_n;
                        let ndl = nx * lx + ny * ly + nz * lz;
                        let diff = ndl - lz;
                        if diff > 0.0 {
                            let w_hi = (diff * 2.2).clamp(0.0, 1.0) * alpha[i] * hi_op;
                            hi_fx.pixels[i] = [hi_col[0], hi_col[1], hi_col[2], w_hi];
                            sh_fx.pixels[i] = [0.0, 0.0, 0.0, 0.0];
                        } else {
                            let w_sh = (-diff * 2.2).clamp(0.0, 1.0) * alpha[i] * sh_op;
                            sh_fx.pixels[i] = [sh_col[0], sh_col[1], sh_col[2], w_sh];
                            hi_fx.pixels[i] = [0.0, 0.0, 0.0, 0.0];
                        }
                    }
                }
                composite_layer_linear_f32(dst, &hi_fx, 0, 0, 1.0, BlendMode::Screen);
                composite_layer_linear_f32(dst, &sh_fx, 0, 0, 1.0, BlendMode::Multiply);
            }
            LayerStyleEffect::Stroke {
                color,
                opacity: sop,
                size_px,
                position,
                blend_mode,
            } => {
                let col = color_to_linear(color, theme, Rgba8::new(234, 88, 41, 255));
                let sz = size_px.clamp(0.5, 128.0);
                let eff_op = (opacity * sop.clamp(0.0, 1.0)).clamp(0.0, 1.0);
                let mut fx = LinearImageF32::new_zeroed(layer.width, layer.height)?;
                for i in 0..n {
                    let cov = match position {
                        StrokePosition::Outside => {
                            let outer = 1.0 - smoothstep(sz - 0.5, sz + 0.5, d_out[i]);
                            outer * (1.0 - alpha[i])
                        }
                        StrokePosition::Inside => {
                            let inner = 1.0 - smoothstep(sz - 0.5, sz + 0.5, d_in[i]);
                            inner * alpha[i]
                        }
                        StrokePosition::Center => {
                            let half = sz * 0.5;
                            let d = d_out[i].max(d_in[i]);
                            let edge_d = if alpha[i] >= 0.5 { d_in[i] } else { d_out[i] };
                            let _ = d;
                            1.0 - smoothstep(half - 0.5, half + 0.5, edge_d)
                        }
                    };
                    fx.pixels[i] = [col[0], col[1], col[2], (cov * eff_op).clamp(0.0, 1.0)];
                }
                composite_layer_linear_f32(dst, &fx, 0, 0, 1.0, *blend_mode);
            }
            _ => {}
        }
    }
    Ok(())
}

fn render_layer_list(
    canvas: &mut LinearImageF32,
    layers: &[PhotoLayerNode],
    theme: &DocumentTheme,
    depth: usize,
) -> ZStudioResult<()> {
    if depth > MAX_LAYER_GROUP_DEPTH {
        return Err(ZStudioError::invalid_arg(
            "layer group nesting exceeds maximum depth",
            "Keep layer groups nested at most 8 levels deep.",
        ));
    }
    let w = canvas.width;
    let h = canvas.height;

    for node in layers.iter().take(MAX_DOCUMENT_LAYERS) {
        match node {
            PhotoLayerNode::Raster {
                image_path,
                inline_rgba,
                x,
                y,
                opacity,
                fill_opacity,
                blend_mode,
                visible,
                mask,
                blend_if,
                styles,
                smart_filters,
                ..
            } => {
                if !*visible {
                    continue;
                }
                let mut src_lin = if let Some(rgba) = inline_rgba {
                    LinearImageF32::from_rgba8(rgba)
                } else if let Some(p) = image_path {
                    let bytes = std::fs::read(p)?;
                    crate::darkroom::decode_image_linear_f32(&bytes)?
                } else {
                    continue;
                };
                if !smart_filters.is_empty() {
                    src_lin = apply_photo_pipeline_f32(src_lin, smart_filters, theme)?.0;
                }
                let mut placed = LinearImageF32::new_zeroed(w, h)?;
                for px in &mut placed.pixels {
                    *px = [0.0, 0.0, 0.0, 0.0];
                }
                composite_layer_linear_f32(&mut placed, &src_lin, *x, *y, 1.0, BlendMode::Normal);
                if let Some(m) = mask {
                    let mw = evaluate_mask_f32(&placed, m, theme);
                    for (px, &w_m) in placed.pixels.iter_mut().zip(&mw) {
                        px[3] = (px[3] * w_m).clamp(0.0, 1.0);
                    }
                }
                composite_styled_layer(
                    canvas,
                    &placed,
                    *opacity,
                    *fill_opacity,
                    *blend_mode,
                    *blend_if,
                    styles,
                    theme,
                )?;
            }
            PhotoLayerNode::SolidFill {
                color,
                opacity,
                fill_opacity,
                blend_mode,
                visible,
                mask,
                blend_if,
                styles,
                ..
            } => {
                if !*visible {
                    continue;
                }
                let col_u8 = Rgba8::resolve(color, theme).unwrap_or(Rgba8::new(20, 20, 23, 255));
                let col_lin = [
                    srgb_u8_to_linear(col_u8.r),
                    srgb_u8_to_linear(col_u8.g),
                    srgb_u8_to_linear(col_u8.b),
                    f32::from(col_u8.a) / 255.0,
                ];
                let mut fill = LinearImageF32::new_zeroed(w, h)?;
                fill.pixels.fill(col_lin);
                if let Some(m) = mask {
                    let mw = evaluate_mask_f32(canvas, m, theme);
                    for (px, &w_m) in fill.pixels.iter_mut().zip(&mw) {
                        px[3] = (px[3] * w_m).clamp(0.0, 1.0);
                    }
                }
                composite_styled_layer(
                    canvas,
                    &fill,
                    *opacity,
                    *fill_opacity,
                    *blend_mode,
                    *blend_if,
                    styles,
                    theme,
                )?;
            }
            PhotoLayerNode::Adjustment {
                ops,
                opacity,
                blend_mode,
                visible,
                mask,
                blend_if,
                ..
            } => {
                if !*visible || ops.is_empty() {
                    continue;
                }
                let mut adjusted = apply_photo_pipeline_f32(canvas.clone(), ops, theme)?.0;
                if let Some(m) = mask {
                    let mw = evaluate_mask_f32(canvas, m, theme);
                    for (px, &w_m) in adjusted.pixels.iter_mut().zip(&mw) {
                        px[3] = (px[3] * w_m).clamp(0.0, 1.0);
                    }
                }
                composite_with_blend_if_linear(canvas, &adjusted, *opacity, *blend_mode, *blend_if);
            }
            PhotoLayerNode::Group {
                pass_through,
                opacity,
                blend_mode,
                visible,
                mask,
                blend_if,
                styles,
                children,
                ..
            } => {
                if !*visible || children.is_empty() {
                    continue;
                }
                if *pass_through {
                    let before = canvas.clone();
                    render_layer_list(canvas, children, theme, depth + 1)?;
                    if let Some(m) = mask {
                        let mw = evaluate_mask_f32(&before, m, theme);
                        let mut out = before;
                        out.blend_with_mask(canvas, &mw);
                        *canvas = out;
                    }
                } else {
                    let mut group_buf = LinearImageF32::new_zeroed(w, h)?;
                    for px in &mut group_buf.pixels {
                        *px = [0.0, 0.0, 0.0, 0.0];
                    }
                    render_layer_list(&mut group_buf, children, theme, depth + 1)?;
                    if let Some(m) = mask {
                        let mw = evaluate_mask_f32(&group_buf, m, theme);
                        for (px, &w_m) in group_buf.pixels.iter_mut().zip(&mw) {
                            px[3] = (px[3] * w_m).clamp(0.0, 1.0);
                        }
                    }
                    composite_styled_layer(
                        canvas,
                        &group_buf,
                        *opacity,
                        1.0,
                        *blend_mode,
                        *blend_if,
                        styles,
                        theme,
                    )?;
                }
            }
        }
    }
    Ok(())
}

/// Renders a complete non-destructive `PhotoDocumentSpec` (Groups, Adjustment Layers, Masks,
/// Blend-If split ranges, 2D EDT Layer Styles, and Smart Filters) into a 32-bit `LinearImageF32`.
pub fn render_photo_document(
    doc: &PhotoDocumentSpec,
    theme: &DocumentTheme,
) -> ZStudioResult<LinearImageF32> {
    validate_darkroom_dims(doc.width, doc.height)?;
    let mut canvas = LinearImageF32::new_zeroed(doc.width, doc.height)?;
    if let Some(ref bg) = doc.background {
        let c = Rgba8::resolve(bg, theme).unwrap_or(Rgba8::new(10, 10, 11, 255));
        canvas.pixels.fill([
            srgb_u8_to_linear(c.r),
            srgb_u8_to_linear(c.g),
            srgb_u8_to_linear(c.b),
            f32::from(c.a) / 255.0,
        ]);
    } else {
        canvas.pixels.fill([0.0, 0.0, 0.0, 0.0]);
    }
    render_layer_list(&mut canvas, &doc.layers, theme, 0)?;
    Ok(canvas)
}
