//! Pure-Rust Multi-Layer 3D PBR Texture Compositor, Smart Mask Engine, Height-to-Normal RNM
//! Auto-Propagation, 7 Projection Modes & Seam-Free 3D Decal / Brush Painting with Symmetry
//! (inspired by TextureCraft & MaterialCraft).
//!
//! Zero external crates, zero regex, zero `.unwrap()` / `.expect()` in production paths,
//! bounded multi-core `std::thread::scope` execution and zero-`HashMap` geometry reuse.

use super::geometry::RawMesh;
use super::material_graph::{
    BakedMaterialSet, MaterialCookCache, MaterialGraphSpec, NormalCombineMode, PlaneF32,
    combine_tangent_normals, compile_material_preset, cook_material_graph,
};
use super::math::{Vec2, Vec3, build_onb, srgb_u8_to_linear};
use super::mesh_baker::{
    BakedMeshMaps, DilationMap, MAX_BAKE_DIM, MIN_BAKE_DIM, MeshBakeConfig, MeshBakeMapKind,
    UvGBuffer, WeldedVertexGroups, build_across_seam_pairs, detect_uv_seams,
    pull_push_pad_plane,
};
use super::pbr_extra::Texture2D;
use super::UvTransform2D;
use crate::error::{ZStudioError, ZStudioResult};
use crate::motion::noise_3d;
use crate::photo_algo::{edt_2d, gaussian_blur_plane_f32};
use crate::photo_ops::{BlendMode, blend_rgb};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// Centralized 3D texture-stack safety bounds (zero scattered magic numbers).
pub const MAX_TEXTURE_STACK_LAYERS: usize = 64;
pub const MAX_TEXTURE_STACK_DEPTH: usize = 8;
pub const MAX_PAINT_STROKES_PER_LAYER: usize = 256;
pub const MAX_SMART_MASK_OPS: usize = 16;

/// 8-level blurred curvature pyramid radii (in 2K reference texels, TextureCraft `CurvatureSizes`).
const CURV_PYRAMID_RADII_2K: [f32; 8] = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0, 128.0];
const CURV_PYRAMID_SIGMAS_2K: [f32; 8] = [1.414, 2.449, 4.472, 8.485, 16.492, 32.496, 64.498, 128.499];

/// Dripping-rust constants (fitted to TextureCraft reference).
const RUST_FLOOR: f32 = 0.315;
const RUST_GAIN: f32 = 3.19;
const RUST_OCCLUSION: f32 = 0.849;
const RUST_POWER: f32 = 2.38;
const DRIP_LENGTH_2K: f32 = 90.86;
const DRIP_FADE: f32 = 0.898;
const DRIP_FADE_POWER: f32 = 0.671;

// ============================================================================
// 1. Declarative 3D Texture Stack IR (7 Projections, 7 Layers, 9 Smart Masks)
// ============================================================================

/// 7 spatial projection modes for sampling 2D materials & procedurals onto 3D surfaces.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum ProjectionMode3D {
    #[default]
    Uv,
    Triplanar {
        #[serde(default = "default_one")]
        scale: f32,
        #[serde(default = "default_tri_sharp")]
        sharpness: f32,
        #[serde(default)]
        offset: [f32; 3],
    },
    Planar {
        #[serde(default)]
        origin: [f32; 3],
        #[serde(default = "default_dir_z")]
        direction: [f32; 3],
        #[serde(default = "default_dir_y")]
        up: [f32; 3],
        #[serde(default = "default_uv_scale")]
        size: [f32; 2],
        #[serde(default = "default_half")]
        backface_fade: f32,
    },
    Cylindrical {
        /// 0 = X, 1 = Y (default), 2 = Z.
        #[serde(default = "default_axis_y")]
        axis: u8,
        #[serde(default = "default_one")]
        scale_u: f32,
        #[serde(default = "default_one")]
        scale_v: f32,
    },
    Spherical {
        #[serde(default = "default_one")]
        scale_u: f32,
        #[serde(default = "default_one")]
        scale_v: f32,
    },
    Box6 {
        #[serde(default = "default_one")]
        scale: f32,
        #[serde(default)]
        offset: [f32; 3],
    },
    Warp {
        #[serde(default = "default_one")]
        scale: f32,
        #[serde(default = "default_warp_amp")]
        warp_strength: f32,
        #[serde(default = "default_warp_freq")]
        warp_freq: f32,
        #[serde(default = "default_seed")]
        seed: u32,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeightBlendMode {
    #[default]
    Add,
    Replace,
    Max,
    Min,
    Lerp,
}

/// Height Combination Mask: masks a layer by comparing its height against the stack height below!
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct HeightMaskSpec {
    #[serde(default)]
    pub offset: f32,
    #[serde(default = "default_height_contrast")]
    pub contrast: f32,
    #[serde(default)]
    pub invert: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskCombineMode {
    #[default]
    Multiply,
    Add,
    Subtract,
    Max,
    Min,
    Replace,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnchorSourceChannel {
    #[default]
    Height,
    Mask,
    Curvature,
    Roughness,
}

/// Smart Mask Generator & Modifier operations (composable in sequence per layer!).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SmartMaskOp {
    /// Multi-scale 8-level blurred curvature edge wear gated by AO openness + triplanar grunge!
    EdgeWear {
        #[serde(default = "default_half")]
        level: f32,
        #[serde(default = "default_half")]
        contrast: f32,
        #[serde(default = "default_wear_smooth")]
        edges_smoothness: f32,
        #[serde(default = "default_half")]
        ao_masking: f32,
        #[serde(default = "default_grunge_amt")]
        grunge_amount: f32,
        #[serde(default = "default_grunge_scale")]
        grunge_scale: f32,
        #[serde(default = "default_seed")]
        seed: u32,
        #[serde(default)]
        combine: MaskCombineMode,
    },
    /// Cavity & crevice dirt from inverse AO + concave curvature + convex edge wiping + grunge!
    CavityDirt {
        #[serde(default = "default_half")]
        level: f32,
        #[serde(default = "default_half")]
        contrast: f32,
        #[serde(default = "default_half")]
        edges_masking: f32,
        #[serde(default = "default_grunge_amt")]
        grunge_amount: f32,
        #[serde(default = "default_grunge_scale")]
        grunge_scale: f32,
        #[serde(default = "default_seed")]
        seed: u32,
        #[serde(default)]
        combine: MaskCombineMode,
    },
    /// World-space directional dust, snow, moss, or bottom ground grime (`direction` default `+Y`).
    TopDown {
        #[serde(default = "default_dir_y")]
        direction: [f32; 3],
        #[serde(default = "default_half")]
        threshold: f32,
        #[serde(default = "default_quarter")]
        softness: f32,
        #[serde(default)]
        height_bias: f32,
        #[serde(default = "default_quarter")]
        noise_breakup: f32,
        #[serde(default = "default_seed")]
        seed: u32,
        #[serde(default)]
        combine: MaskCombineMode,
    },
    /// TextureCraft-inspired AO-seeded Dripping Rust streaking downhill via UV-space uphill DDA!
    DrippingRust {
        #[serde(default = "default_half")]
        spreading: f32,
        #[serde(default = "default_half")]
        contrast: f32,
        #[serde(default = "default_half")]
        drips_intensity: f32,
        #[serde(default = "default_drip_samples")]
        drips_samples: u8,
        /// Gravity axis: 0 = X, 1 = Y (default), 2 = Z.
        #[serde(default = "default_axis_y")]
        axis: u8,
        #[serde(default = "default_seed")]
        seed: u32,
        #[serde(default)]
        combine: MaskCombineMode,
    },
    /// Exact 2D Euclidean Distance Transform inward from UV island boundaries.
    UvBorderDistance {
        #[serde(default = "default_quarter")]
        distance: f32,
        #[serde(default = "default_half")]
        balance: f32,
        #[serde(default = "default_half")]
        contrast: f32,
        #[serde(default)]
        invert: bool,
        #[serde(default)]
        combine: MaskCombineMode,
    },
    /// Selects a specific baked `MaterialId` group (1-indexed) or color ID.
    MaterialIdMask {
        #[serde(default = "default_one_u32")]
        target_id: u32,
        #[serde(default = "default_id_tol")]
        tolerance: f32,
        #[serde(default)]
        combine: MaskCombineMode,
    },
    /// Masks thin or thick areas using the baked inward-hemisphere `Thickness` map.
    ThicknessMask {
        #[serde(default = "default_half")]
        threshold: f32,
        #[serde(default = "default_half")]
        contrast: f32,
        #[serde(default = "default_true")]
        invert: bool,
        #[serde(default)]
        combine: MaskCombineMode,
    },
    /// Reads a named `Anchor` layer's published Height/Mask/Curvature for wear around stamped details!
    AnchorMicroDetail {
        anchor_id: String,
        #[serde(default)]
        source: AnchorSourceChannel,
        #[serde(default = "default_one")]
        contrast: f32,
        #[serde(default)]
        blur_px: f32,
        #[serde(default)]
        invert: bool,
        #[serde(default)]
        combine: MaskCombineMode,
    },
    /// Procedural 3D triplanar grunge noise modulation.
    GrungeNoise {
        #[serde(default = "default_grunge_scale")]
        scale: f32,
        #[serde(default = "default_half")]
        balance: f32,
        #[serde(default = "default_half")]
        contrast: f32,
        #[serde(default = "default_seed")]
        seed: u32,
        #[serde(default)]
        combine: MaskCombineMode,
    },
    /// Remaps the accumulated mask through black/mid/white levels + optional invert.
    Levels {
        #[serde(default)]
        in_low: f32,
        #[serde(default = "default_half")]
        in_mid: f32,
        #[serde(default = "default_one")]
        in_high: f32,
        #[serde(default)]
        invert: bool,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecalStampShape {
    #[default]
    Circle,
    Square,
    Ring,
    Star,
    Cross,
    Bolt,
    Scratch,
}

/// Symmetry replication for seam-free 3D painting and 3D decal stamping.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum SymmetryMode3D {
    #[default]
    None,
    Mirror {
        /// 0 = X, 1 = Y, 2 = Z.
        #[serde(default)]
        axis: u8,
        #[serde(default)]
        plane_offset: f32,
    },
    Radial {
        /// 0 = X, 1 = Y (default), 2 = Z.
        #[serde(default = "default_axis_y")]
        axis: u8,
        #[serde(default = "default_radial_count")]
        count: u8,
        #[serde(default)]
        center: [f32; 3],
    },
}

/// Single 3D brush stroke painted directly in 3D world space across UV seams!
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PaintStroke3D {
    /// Ordered 3D control points along the mesh surface.
    pub points: Vec<[f32; 3]>,
    #[serde(default = "default_brush_radius")]
    pub radius: f32,
    #[serde(default = "default_brush_hardness")]
    pub hardness: f32,
    #[serde(default = "default_one")]
    pub flow: f32,
    #[serde(default)]
    pub spacing: f32,
    #[serde(default)]
    pub shape: DecalStampShape,
    #[serde(default)]
    pub symmetry: SymmetryMode3D,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackProceduralKind {
    #[default]
    Fbm,
    Voronoi,
    Ridged,
    Brushed,
    Checker,
    Dots,
}

/// 7 declarative 3D texture layer types composable into a non-destructive PBR stack.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TextureLayerKind {
    /// Uniform solid PBR material layer.
    Fill {
        #[serde(default = "default_fill_hex")]
        color: String,
        #[serde(default = "default_half")]
        roughness: f32,
        #[serde(default)]
        metallic: f32,
        #[serde(default)]
        height: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        emissive: Option<String>,
        #[serde(default)]
        emissive_strength: f32,
    },
    /// Procedural pattern evaluated in any of the 7 3D projection modes.
    Procedural {
        #[serde(default)]
        pattern: StackProceduralKind,
        #[serde(default = "default_fill_hex")]
        color_a: String,
        #[serde(default = "default_dark_hex")]
        color_b: String,
        #[serde(default = "default_half")]
        roughness_a: f32,
        #[serde(default = "default_rough_b")]
        roughness_b: f32,
        #[serde(default)]
        metallic: f32,
        #[serde(default = "default_proc_scale")]
        scale: f32,
        #[serde(default = "default_height_amp")]
        height_amp: f32,
        #[serde(default = "default_seed")]
        seed: u32,
    },
    /// Embeds any Phase 1 built-in preset (`MATERIAL_PRESET_NAMES`) or custom `MaterialGraphSpec`!
    MaterialGraph {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preset: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        graph: Option<Box<MaterialGraphSpec>>,
        #[serde(default = "default_seed")]
        seed: u32,
        #[serde(default = "default_height_amp")]
        height_scale: f32,
    },
    /// Seam-free 3D projected Decal (analytic shape or external PNG image) with optional symmetry!
    Decal {
        origin: [f32; 3],
        #[serde(default = "default_dir_z")]
        direction: [f32; 3],
        #[serde(default = "default_dir_y")]
        up: [f32; 3],
        #[serde(default = "default_decal_size")]
        size: [f32; 2],
        #[serde(default = "default_decal_depth")]
        depth: f32,
        #[serde(default)]
        shape: DecalStampShape,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        image_path: Option<String>,
        #[serde(default = "default_accent_hex")]
        color: String,
        #[serde(default = "default_rough_decal")]
        roughness: f32,
        #[serde(default)]
        metallic: f32,
        #[serde(default = "default_decal_height")]
        height: f32,
        #[serde(default)]
        symmetry: SymmetryMode3D,
    },
    /// Seam-free 3D world-space brush strokes painted across UV seams with mirror/radial symmetry!
    PaintStrokes {
        strokes: Vec<PaintStroke3D>,
        #[serde(default = "default_accent_hex")]
        color: String,
        #[serde(default = "default_rough_decal")]
        roughness: f32,
        #[serde(default)]
        metallic: f32,
        #[serde(default = "default_decal_height")]
        height: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        emissive: Option<String>,
        #[serde(default)]
        emissive_strength: f32,
    },
    /// Hierarchical layer folder with its own mask, blend mode, and opacity.
    Group {
        children: Vec<TextureLayer3D>,
    },
    /// Publishes accumulated stack state at this point for `SmartMaskOp::AnchorMicroDetail` above!
    Anchor {
        anchor_id: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextureLayer3D {
    #[serde(default = "default_layer_name")]
    pub name: String,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_one")]
    pub opacity: f32,
    #[serde(default)]
    pub blend_mode: BlendMode,
    #[serde(default)]
    pub height_blend: HeightBlendMode,
    #[serde(default)]
    pub projection: ProjectionMode3D,
    #[serde(default)]
    pub uv_transform: UvTransform2D,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_mask: Option<HeightMaskSpec>,
    #[serde(default)]
    pub masks: Vec<SmartMaskOp>,
    #[serde(flatten)]
    pub kind: TextureLayerKind,
}

/// Top-level multi-layer 3D PBR texture stack document.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextureStackSpec {
    #[serde(default = "default_stack_name")]
    pub name: String,
    #[serde(default = "default_stack_dim")]
    pub size: u32,
    /// Height-to-normal RNM auto-propagation strength (`0.0` disables height->normal).
    #[serde(default = "default_normal_from_height")]
    pub height_to_normal_strength: f32,
    #[serde(default = "default_padding_16")]
    pub padding_px: u32,
    #[serde(default = "default_true")]
    pub pull_push: bool,
    #[serde(default)]
    pub directx_y: bool,
    pub layers: Vec<TextureLayer3D>,
}

impl Default for TextureStackSpec {
    fn default() -> Self {
        Self {
            name: default_stack_name(),
            size: default_stack_dim(),
            height_to_normal_strength: default_normal_from_height(),
            padding_px: default_padding_16(),
            pull_push: true,
            directx_y: false,
            layers: Vec::new(),
        }
    }
}

fn default_one() -> f32 { 1.0 }
fn default_half() -> f32 { 0.5 }
fn default_quarter() -> f32 { 0.25 }
fn default_true() -> bool { true }
fn default_seed() -> u32 { 42 }
fn default_one_u32() -> u32 { 1 }
fn default_axis_y() -> u8 { 1 }
fn default_tri_sharp() -> f32 { 4.0 }
fn default_dir_z() -> [f32; 3] { [0.0, 0.0, 1.0] }
fn default_dir_y() -> [f32; 3] { [0.0, 1.0, 0.0] }
fn default_uv_scale() -> [f32; 2] { [1.0, 1.0] }
fn default_warp_amp() -> f32 { 0.12 }
fn default_warp_freq() -> f32 { 3.5 }
fn default_height_contrast() -> f32 { 8.0 }
fn default_wear_smooth() -> f32 { 0.35 }
fn default_grunge_amt() -> f32 { 0.35 }
fn default_grunge_scale() -> f32 { 4.0 }
fn default_drip_samples() -> u8 { 16 }
fn default_id_tol() -> f32 { 0.08 }
fn default_radial_count() -> u8 { 4 }
fn default_brush_radius() -> f32 { 0.12 }
fn default_brush_hardness() -> f32 { 0.7 }
fn default_fill_hex() -> String { "#8c94a3".into() }
fn default_dark_hex() -> String { "#2c2f36".into() }
fn default_accent_hex() -> String { "#ea5829".into() }
fn default_rough_b() -> f32 { 0.78 }
fn default_rough_decal() -> f32 { 0.35 }
fn default_proc_scale() -> f32 { 4.0 }
fn default_height_amp() -> f32 { 0.25 }
fn default_decal_size() -> [f32; 2] { [0.5, 0.5] }
fn default_decal_depth() -> f32 { 0.5 }
fn default_decal_height() -> f32 { 0.18 }
fn default_layer_name() -> String { "layer".into() }
fn default_stack_name() -> String { "zenko_textured_3d".into() }
fn default_stack_dim() -> u32 { 512 }
fn default_normal_from_height() -> f32 { 4.0 }
fn default_padding_16() -> u32 { 16 }

// ============================================================================
// 2. Helper Utilities: Color Parsing, Curvature Pyramid, Projections & Stamps
// ============================================================================

/// Zero-regex deterministic hex `#RRGGBB` / `#RGB` to linear RGB parser.
fn parse_hex_linear(raw: &str, fallback: [f32; 3]) -> [f32; 3] {
    let hex = raw.trim().trim_start_matches('#');
    let bytes = hex.as_bytes();
    let hex_val = |b: u8| -> Option<u8> {
        match b {
            b'0'..=b'9' => Some(b - b'0'),
            b'a'..=b'f' => Some(b - b'a' + 10),
            b'A'..=b'F' => Some(b - b'A' + 10),
            _ => None,
        }
    };
    if bytes.len() == 6 {
        let vals: Option<[u8; 6]> = (0..6)
            .map(|i| hex_val(bytes[i]))
            .collect::<Option<Vec<u8>>>()
            .and_then(|v| v.try_into().ok());
        if let Some(d) = vals {
            return [
                srgb_u8_to_linear((d[0] << 4) | d[1]),
                srgb_u8_to_linear((d[2] << 4) | d[3]),
                srgb_u8_to_linear((d[4] << 4) | d[5]),
            ];
        }
    } else if bytes.len() == 3 {
        if let (Some(r), Some(g), Some(b)) = (hex_val(bytes[0]), hex_val(bytes[1]), hex_val(bytes[2])) {
            return [
                srgb_u8_to_linear((r << 4) | r),
                srgb_u8_to_linear((g << 4) | g),
                srgb_u8_to_linear((b << 4) | b),
            ];
        }
    }
    fallback
}

/// Evaluates analytic normalized 2D stamp alpha in `[-1..1]^2` (`0.0` outside, `1.0` inside).
#[inline]
fn eval_stamp_shape(shape: DecalStampShape, x: f32, y: f32, hardness: f32) -> f32 {
    let soft = (1.0 - hardness.clamp(0.05, 0.995)).max(0.015);
    let r = x.hypot(y);
    let sdf = match shape {
        DecalStampShape::Circle => r - 1.0,
        DecalStampShape::Square => x.abs().max(y.abs()) - 1.0,
        DecalStampShape::Ring => (r - 0.72).abs() - 0.22,
        DecalStampShape::Cross => {
            let h = x.abs().max(y.abs() * 3.2) - 1.0;
            let v = (x.abs() * 3.2).max(y.abs()) - 1.0;
            h.min(v)
        }
        DecalStampShape::Star => {
            let ang = y.atan2(x);
            let wave = 0.68 + 0.30 * (ang * 5.0).cos();
            r - wave
        }
        DecalStampShape::Bolt => {
            // Hexagonal bolt head with recessed central slot
            let ax = x.abs();
            let ay = y.abs();
            let hex = (ax * 0.866_025_4 + ay * 0.5).max(ay) - 0.86;
            let slot = (x.abs() - 0.55).max(y.abs() - 0.14);
            hex.max(-slot)
        }
        DecalStampShape::Scratch => {
            // Elongated tapered metallic scratch line along local X
            let dx = (x.abs() - 0.85).max(0.0);
            let taper = (1.0 - x.abs().clamp(0.0, 1.0)).max(0.15);
            dx.hypot(y / (0.14 * taper)) - 1.0
        }
    };
    (1.0 - (sdf / soft + 0.5)).clamp(0.0, 1.0)
}

/// Evaluates 3-octave 3D fBM noise in `[0..1]`.
#[inline]
fn fbm3(seed: u32, p: Vec3) -> f32 {
    let mut amp = 0.5_f64;
    let mut freq = 1.0_f64;
    let mut sum = 0.0_f64;
    let mut norm = 0.0_f64;
    for oct in 0..3u64 {
        sum += amp
            * noise_3d(
                u64::from(seed) + oct * 31,
                f64::from(p.x) * freq,
                f64::from(p.y) * freq,
                f64::from(p.z) * freq,
            );
        norm += amp;
        amp *= 0.5;
        freq *= 2.07;
    }
    ((sum / norm.max(1e-6)) * 0.5 + 0.5).clamp(0.0, 1.0) as f32
}

#[inline]
fn histogram_scan(val: f32, position: f32, contrast: f32) -> f32 {
    let c = contrast.clamp(0.0, 0.999);
    let range = (1.0 - c).max(1e-4);
    let center = 1.0 - position.clamp(0.0, 1.0);
    ((val - (center - range * 0.5)) / range).clamp(0.0, 1.0)
}

/// Pre-resolved surface projection sample plan so multi-channel `MaterialGraph` layers compute
/// projected coordinates & triplanar blend weights ONCE per texel instead of 5 separate times!
enum ProjectedSampleCoords {
    Single { uv: Vec2, fade: f32 },
    Triplanar { ux: Vec2, uy: Vec2, uz: Vec2, wx: f32, wy: f32, wz: f32 },
}

impl ProjectedSampleCoords {
    #[inline]
    fn compute(
        proj: ProjectionMode3D,
        uv_xf: UvTransform2D,
        uv: Vec2,
        pos: Vec3,
        nrm: Vec3,
        aabb_center: Vec3,
        aabb_extent: Vec3,
    ) -> Self {
        match proj {
            ProjectionMode3D::Uv => Self::Single {
                uv: uv_xf.apply(uv),
                fade: 1.0,
            },
            ProjectionMode3D::Triplanar {
                scale,
                sharpness,
                offset,
            } => {
                let p = pos.sub(Vec3::from_array(offset)).scale(scale.max(0.05) * 0.5);
                let sh = sharpness.clamp(1.0, 16.0);
                let an = nrm.abs();
                let wx = an.x.powf(sh);
                let wy = an.y.powf(sh);
                let wz = an.z.powf(sh);
                let inv = 1.0 / (wx + wy + wz).max(1e-5);
                Self::Triplanar {
                    ux: uv_xf.apply(Vec2::new(p.z, p.y)),
                    uy: uv_xf.apply(Vec2::new(p.x, p.z)),
                    uz: uv_xf.apply(Vec2::new(p.x, p.y)),
                    wx: wx * inv,
                    wy: wy * inv,
                    wz: wz * inv,
                }
            }
            ProjectionMode3D::Planar {
                origin,
                direction,
                up,
                size,
                backface_fade,
            } => {
                let fwd = Vec3::from_array(direction).normalize();
                let up_raw = Vec3::from_array(up);
                let right_raw = fwd.cross(up_raw);
                let (right, up_v) = if right_raw.len_sq() > 1e-6 {
                    let r = right_raw.normalize();
                    (r, r.cross(fwd).normalize())
                } else {
                    build_onb(fwd)
                };
                let rel = pos.sub(Vec3::from_array(origin));
                let u = rel.dot(right) / size[0].abs().max(1e-4) + 0.5;
                let v = rel.dot(up_v) / size[1].abs().max(1e-4) + 0.5;
                let facing = nrm.dot(fwd.scale(-1.0)).max(nrm.dot(fwd));
                let fade = if backface_fade > 1e-4 {
                    ((facing - 0.1) / backface_fade.max(0.05)).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                Self::Single {
                    uv: uv_xf.apply(Vec2::new(u, v)),
                    fade,
                }
            }
            ProjectionMode3D::Cylindrical {
                axis,
                scale_u,
                scale_v,
            } => {
                let rel = pos.sub(aabb_center);
                let (a, b, h, span) = match axis {
                    0 => (rel.y, rel.z, rel.x, aabb_extent.x.max(1e-4)),
                    2 => (rel.x, rel.y, rel.z, aabb_extent.z.max(1e-4)),
                    _ => (rel.x, rel.z, rel.y, aabb_extent.y.max(1e-4)),
                };
                let u = (b.atan2(a) / TAU + 0.5) * scale_u.max(0.05);
                let v = (h / span + 0.5) * scale_v.max(0.05);
                Self::Single {
                    uv: uv_xf.apply(Vec2::new(u, v)),
                    fade: 1.0,
                }
            }
            ProjectionMode3D::Spherical { scale_u, scale_v } => {
                let d = pos.sub(aabb_center).normalize();
                let u = (d.z.atan2(d.x) / TAU + 0.5) * scale_u.max(0.05);
                let v = (d.y.clamp(-1.0, 1.0).acos() / PI) * scale_v.max(0.05);
                Self::Single {
                    uv: uv_xf.apply(Vec2::new(u, v)),
                    fade: 1.0,
                }
            }
            ProjectionMode3D::Box6 { scale, offset } => {
                let p = pos.sub(Vec3::from_array(offset)).scale(scale.max(0.05) * 0.5);
                let an = nrm.abs();
                let proj_uv = if an.x >= an.y && an.x >= an.z {
                    Vec2::new(p.z * nrm.x.signum(), p.y)
                } else if an.y >= an.x && an.y >= an.z {
                    Vec2::new(p.x, p.z * nrm.y.signum())
                } else {
                    Vec2::new(p.x * nrm.z.signum(), p.y)
                };
                Self::Single {
                    uv: uv_xf.apply(proj_uv),
                    fade: 1.0,
                }
            }
            ProjectionMode3D::Warp {
                scale,
                warp_strength,
                warp_freq,
                seed,
            } => {
                let wp = pos.scale(warp_freq.max(0.1));
                let dx = (fbm3(seed, wp) - 0.5) * warp_strength;
                let dy =
                    (fbm3(seed.wrapping_add(97), wp.add(Vec3::splat(7.3))) - 0.5) * warp_strength;
                Self::Single {
                    uv: uv_xf.apply(Vec2::new(uv.x * scale + dx, uv.y * scale + dy)),
                    fade: 1.0,
                }
            }
        }
    }

    #[inline]
    fn fade(&self) -> f32 {
        match *self {
            Self::Single { fade, .. } => fade,
            Self::Triplanar { .. } => 1.0,
        }
    }

    #[inline]
    fn sample(&self, plane: &PlaneF32) -> [f32; 4] {
        match *self {
            Self::Single { uv, .. } => plane.sample_bilinear_wrap(uv.x, uv.y),
            Self::Triplanar {
                ux,
                uy,
                uz,
                wx,
                wy,
                wz,
            } => {
                let cx = plane.sample_bilinear_wrap(ux.x, ux.y);
                let cy = plane.sample_bilinear_wrap(uy.x, uy.y);
                let cz = plane.sample_bilinear_wrap(uz.x, uz.y);
                [
                    cx[0] * wx + cy[0] * wy + cz[0] * wz,
                    cx[1] * wx + cy[1] * wy + cz[1] * wz,
                    cx[2] * wx + cy[2] * wy + cz[2] * wz,
                    cx[3] * wx + cy[3] * wy + cz[3] * wz,
                ]
            }
        }
    }
}

/// Evaluates an 8-level blurred curvature deviation pyramid (`curv[i] - 0.5`) matching TextureCraft's
/// `CurvatureSizes` multi-scale edge wear blur cascade!
struct CurvaturePyramid {
    raw_dev: Vec<f32>,
    levels: Vec<Vec<f32>>,
}

impl CurvaturePyramid {
    fn build(curv_plane: &PlaneF32) -> Self {
        let w = curv_plane.width;
        let h = curv_plane.height;
        let raw_dev: Vec<f32> = curv_plane.pixels.iter().map(|p| p[0] - 0.5).collect();
        let scale_2k = (w.max(h) as f32) / 2048.0;
        let levels = CURV_PYRAMID_RADII_2K
            .iter()
            .map(|&r2k| {
                let sigma = (r2k * scale_2k * 1.35).clamp(0.5, 48.0);
                gaussian_blur_plane_f32(&raw_dev, w, h, sigma)
            })
            .collect();
        Self { raw_dev, levels }
    }

    /// Samples smooth curvature deviation at exact `sigma_2k` via linear interpolation between pyramid levels!
    #[inline]
    fn sample_at_sigma_2k(&self, idx: usize, sigma_2k: f32) -> f32 {
        if sigma_2k <= 1e-4 {
            return self.raw_dev[idx];
        }
        let wider = CURV_PYRAMID_SIGMAS_2K
            .iter()
            .position(|&s| s >= sigma_2k)
            .unwrap_or(CURV_PYRAMID_SIGMAS_2K.len() - 1);
        let (narrow_val, narrow_s) = if wider == 0 {
            (self.raw_dev[idx], 0.0)
        } else {
            (self.levels[wider - 1][idx], CURV_PYRAMID_SIGMAS_2K[wider - 1])
        };
        let wide_val = self.levels[wider][idx];
        let span = (CURV_PYRAMID_SIGMAS_2K[wider] - narrow_s).max(1e-4);
        let wt = ((sigma_2k - narrow_s) / span).clamp(0.0, 1.0);
        narrow_val * (1.0 - wt) + wide_val * wt
    }
}

/// Evaluates UV-space uphill DDA dripping rust streaks along the 3D gravity axis (`axis`: 0/1/2)
/// with precomputed step-fade LUT (zero inner-loop `powf`) and bounded row parallelism!
fn eval_dripping_rust_mask(
    gbuf: &UvGBuffer,
    ao_plane: &PlaneF32,
    spreading: f32,
    contrast: f32,
    drips_intensity: f32,
    drips_samples: u8,
    axis: u8,
    seed: u32,
) -> Vec<f32> {
    let w = gbuf.width;
    let h = gbuf.height;
    let n = w * h;
    let ax = usize::from(axis.min(2));
    let lo_ax = gbuf.aabb_min.axis(ax);
    let inv_span_ax = 1.0 / (gbuf.aabb_max.axis(ax) - lo_ax).max(1e-5);

    // 1. Seed rust inside occluded crevices + 3D grunge breakup (parallel per row)
    let mut field = vec![0.0_f32; n];
    crate::darkroom::par_for_rows(&mut field, w, 64, |y, dst_row| {
        let row = y * w;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let idx = row + x;
            if !gbuf.valid[idx] {
                continue;
            }
            let occ = ao_plane.pixels[idx][0];
            let base = RUST_FLOOR + RUST_GAIN * (RUST_OCCLUSION - occ).max(0.0).powf(RUST_POWER);
            let gr = (fbm3(seed, gbuf.pos[idx].scale(4.5)) - 0.5) * 0.38;
            *slot = (base + gr).clamp(0.0, 1.5);
        }
    });

    let blur_sig = (w.max(h) as f32 / 2048.0 * 14.0).clamp(0.6, 8.0);
    let spread_field = gaussian_blur_plane_f32(&field, w, h, blur_sig);

    // 2. Precompute per-step fade LUT & trace uphill along UV gradient of world `axis` in parallel!
    let samples = drips_samples.clamp(4, 32) as usize;
    let reach = drips_intensity.clamp(0.0, 2.0) * DRIP_LENGTH_2K * (w.max(h) as f32 / 2048.0);
    let mut fade_lut = [0.0_f32; 33];
    for (s, slot) in fade_lut.iter_mut().enumerate().take(samples + 1).skip(1) {
        let frac = s as f32 / samples as f32;
        *slot = (1.0 - DRIP_FADE * frac.powf(DRIP_FADE_POWER)).max(0.0);
    }

    let mut out = vec![0.0_f32; n];
    let spread_ref: &[f32] = &spread_field;
    let inv_samples = reach / samples as f32;
    let wi = w as i32;
    let hi = h as i32;
    crate::darkroom::par_for_rows(&mut out, w, 64, |y, dst_row| {
        let row = y * w;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let idx = row + x;
            if !gbuf.valid[idx] {
                continue;
            }
            let mut best = spread_ref[idx];
            if reach > 0.5 {
                let h_c = (gbuf.pos[idx].axis(ax) - lo_ax) * inv_span_ax;
                let h_l = if x > 0 && gbuf.valid[idx - 1] {
                    (gbuf.pos[idx - 1].axis(ax) - lo_ax) * inv_span_ax
                } else {
                    h_c
                };
                let h_r = if x + 1 < w && gbuf.valid[idx + 1] {
                    (gbuf.pos[idx + 1].axis(ax) - lo_ax) * inv_span_ax
                } else {
                    h_c
                };
                let h_u = if y > 0 && gbuf.valid[idx - w] {
                    (gbuf.pos[idx - w].axis(ax) - lo_ax) * inv_span_ax
                } else {
                    h_c
                };
                let h_d = if y + 1 < h && gbuf.valid[idx + w] {
                    (gbuf.pos[idx + w].axis(ax) - lo_ax) * inv_span_ax
                } else {
                    h_c
                };
                let dx = h_r - h_l;
                let dy = h_d - h_u;
                let glen2 = dx * dx + dy * dy;
                if glen2 > 1e-12 {
                    let inv_g = glen2.sqrt().recip() * inv_samples;
                    let step_x = dx * inv_g;
                    let step_y = dy * inv_g;
                    let xf = x as f32;
                    let yf = y as f32;
                    for s in 1..=samples {
                        let sf = s as f32;
                        let sx = (xf + step_x * sf).round() as i32;
                        let sy = (yf + step_y * sf).round() as i32;
                        if sx < 0 || sx >= wi || sy < 0 || sy >= hi {
                            break;
                        }
                        let sidx = sy as usize * w + sx as usize;
                        if !gbuf.valid[sidx] {
                            break;
                        }
                        let candidate = spread_ref[sidx] * fade_lut[s];
                        if candidate > best {
                            best = candidate;
                        }
                    }
                }
            }
            *slot = histogram_scan(best.clamp(0.0, 1.0), spreading, contrast);
        }
    });
    out
}

/// Computes exact Euclidean distance inward from UV island boundaries (with a 1px virtual border)
/// reusing Zenko's Phase 2 Felzenszwalb–Huttenlocher 2D EDT (`edt_2d`).
fn eval_uv_border_distance_mask(
    gbuf: &UvGBuffer,
    distance: f32,
    balance: f32,
    contrast: f32,
    invert: bool,
) -> Vec<f32> {
    let w = gbuf.width;
    let h = gbuf.height;
    let pw = w + 2;
    let ph = h + 2;
    // Uncovered texels (and outer 1px ring) are EDT seed pixels (`true`)!
    let mut seeds = vec![true; pw * ph];
    for y in 0..h {
        for x in 0..w {
            if gbuf.valid[y * w + x] {
                seeds[(y + 1) * pw + (x + 1)] = false;
            }
        }
    }
    let dist_padded = edt_2d(&seeds, pw, ph);
    let reach = (distance.clamp(0.005, 1.0) * 0.4936 * (w.max(h) as f32)).max(1.0);
    let mut out = vec![0.0_f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if !gbuf.valid[idx] {
                continue;
            }
            let d = dist_padded[(y + 1) * pw + (x + 1)];
            let g = (1.0 - d / reach).clamp(0.0, 1.0);
            let scanned = histogram_scan(g, balance, contrast);
            out[idx] = if invert { 1.0 - scanned } else { scanned };
        }
    }
    out
}

/// Replicates a 3D point / vector across optional Mirror or Radial symmetry!
fn expand_symmetry_points(pt: Vec3, sym: SymmetryMode3D) -> Vec<Vec3> {
    match sym {
        SymmetryMode3D::None => vec![pt],
        SymmetryMode3D::Mirror { axis, plane_offset } => {
            let mut m = pt.to_array();
            let ax = usize::from(axis.min(2));
            m[ax] = 2.0 * plane_offset - m[ax];
            vec![pt, Vec3::from_array(m)]
        }
        SymmetryMode3D::Radial { axis, count, center } => {
            let n = usize::from(count.clamp(2, 16));
            let c = Vec3::from_array(center);
            let rel = pt.sub(c);
            let mut out = Vec::with_capacity(n);
            for k in 0..n {
                let ang = (k as f32 / n as f32) * TAU;
                let (s, co) = ang.sin_cos();
                let rot = match axis {
                    0 => Vec3::new(rel.x, rel.y * co - rel.z * s, rel.y * s + rel.z * co),
                    2 => Vec3::new(rel.x * co - rel.y * s, rel.x * s + rel.y * co, rel.z),
                    _ => Vec3::new(rel.x * co + rel.z * s, rel.y, -rel.x * s + rel.z * co),
                };
                out.push(c.add(rot));
            }
            out
        }
    }
}

/// Expands a 3D direction vector under Mirror/Radial symmetry (linear transform only; zero translation!).
fn expand_symmetry_directions(dir: Vec3, sym: SymmetryMode3D) -> Vec<Vec3> {
    match sym {
        SymmetryMode3D::None => vec![dir],
        SymmetryMode3D::Mirror { axis, .. } => {
            let mut m = dir.to_array();
            let ax = usize::from(axis.min(2));
            m[ax] = -m[ax];
            vec![dir, Vec3::from_array(m)]
        }
        SymmetryMode3D::Radial { axis, count, .. } => {
            let n = usize::from(count.clamp(2, 16));
            let mut out = Vec::with_capacity(n);
            for k in 0..n {
                let ang = (k as f32 / n as f32) * TAU;
                let (s, co) = ang.sin_cos();
                let rot = match axis {
                    0 => Vec3::new(dir.x, dir.y * co - dir.z * s, dir.y * s + dir.z * co),
                    2 => Vec3::new(dir.x * co - dir.y * s, dir.x * s + dir.y * co, dir.z),
                    _ => Vec3::new(dir.x * co + dir.z * s, dir.y, -dir.x * s + dir.z * co),
                };
                out.push(rot);
            }
            out
        }
    }
}

/// Shortest distance from 3D point `p` to line segment `a..b` (used for seam-free 3D strokes!).
#[inline]
fn point_segment_dist_3d(p: Vec3, a: Vec3, b: Vec3) -> (f32, f32, Vec3) {
    let ab = b.sub(a);
    let len_sq = ab.len_sq();
    if len_sq <= 1e-10 {
        let diff = p.sub(a);
        return (diff.len_sq().sqrt(), 0.0, diff);
    }
    let t = (p.sub(a).dot(ab) / len_sq).clamp(0.0, 1.0);
    let closest = a.add(ab.scale(t));
    let diff = p.sub(closest);
    (diff.len_sq().sqrt(), t, diff)
}

// ============================================================================
// 3. Working Stack Buffer & Multi-Layer Compositor (`compose_texture_stack`)
// ============================================================================

#[inline]
fn blend_rgb3(mode: BlendMode, a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let (r, g, bl) = blend_rgb(mode, (a[0], a[1], a[2]), (b[0], b[1], b[2]));
    [r, g, bl]
}

struct StackBuffer {
    w: usize,
    h: usize,
    base_color: Vec<[f32; 3]>,
    roughness: Vec<f32>,
    metallic: Vec<f32>,
    height: Vec<f32>,
    normal: Vec<[f32; 3]>,
    emissive: Vec<[f32; 3]>,
    has_emissive: bool,
    last_mask: Vec<f32>,
}

impl StackBuffer {
    fn new(w: usize, h: usize, base_normal: &PlaneF32) -> Self {
        let n = w * h;
        let normal = base_normal
            .pixels
            .iter()
            .map(|p| [p[0], p[1], p[2]])
            .collect();
        Self {
            w,
            h,
            base_color: vec![[0.5, 0.5, 0.5]; n],
            roughness: vec![0.5; n],
            metallic: vec![0.0; n],
            height: vec![0.5; n],
            normal,
            emissive: vec![[0.0, 0.0, 0.0]; n],
            has_emissive: false,
            last_mask: vec![1.0; n],
        }
    }
}

struct AnchorSnapshot {
    height: Vec<f32>,
    mask: Vec<f32>,
    roughness: Vec<f32>,
}

struct EvalContext<'a> {
    gbuf: &'a UvGBuffer,
    baked: &'a BakedMeshMaps,
    curv_pyr: Option<&'a CurvaturePyramid>,
    aabb_center: Vec3,
    aabb_extent: Vec3,
    mat_cache: MaterialCookCache,
    anchors: BTreeMap<String, AnchorSnapshot>,
    layer_counter: usize,
}

#[derive(Default)]
struct StackBakeRequirements {
    need_curvature: bool,
    need_thickness: bool,
    need_material_id: bool,
}

fn collect_stack_requirements(layers: &[TextureLayer3D], req: &mut StackBakeRequirements, depth: usize) {
    if depth > MAX_TEXTURE_STACK_DEPTH {
        return;
    }
    for layer in layers {
        if !layer.visible || layer.opacity <= 1e-4 {
            continue;
        }
        for m in &layer.masks {
            match m {
                SmartMaskOp::EdgeWear { .. } | SmartMaskOp::CavityDirt { .. } => {
                    req.need_curvature = true;
                }
                SmartMaskOp::ThicknessMask { .. } => req.need_thickness = true,
                SmartMaskOp::MaterialIdMask { .. } => req.need_material_id = true,
                _ => {}
            }
        }
        if let TextureLayerKind::Group { children } = &layer.kind {
            collect_stack_requirements(children, req, depth + 1);
        }
    }
}

fn combine_mask_val(cur: f32, val: f32, mode: MaskCombineMode) -> f32 {
    match mode {
        MaskCombineMode::Multiply => (cur * val).clamp(0.0, 1.0),
        MaskCombineMode::Add => (cur + val).clamp(0.0, 1.0),
        MaskCombineMode::Subtract => (cur - val).clamp(0.0, 1.0),
        MaskCombineMode::Max => cur.max(val).clamp(0.0, 1.0),
        MaskCombineMode::Min => cur.min(val).clamp(0.0, 1.0),
        MaskCombineMode::Replace => val.clamp(0.0, 1.0),
    }
}

fn evaluate_smart_masks(
    masks: &[SmartMaskOp],
    ctx: &EvalContext<'_>,
) -> Vec<f32> {
    let w = ctx.gbuf.width;
    let h = ctx.gbuf.height;
    let n = w * h;
    let mut acc = vec![1.0_f32; n];
    if masks.is_empty() {
        return acc;
    }

    let ao_plane = ctx.baked.maps.get(&MeshBakeMapKind::AmbientOcclusion);
    let thick_plane = ctx.baked.maps.get(&MeshBakeMapKind::Thickness);
    let id_plane = ctx.baked.maps.get(&MeshBakeMapKind::MaterialId);

    for op in masks.iter().take(MAX_SMART_MASK_OPS) {
        match op {
            SmartMaskOp::EdgeWear {
                level,
                contrast,
                edges_smoothness,
                ao_masking,
                grunge_amount,
                grunge_scale,
                seed,
                combine,
            } => {
                let sigma_2k = 4.6 * edges_smoothness.clamp(0.0, 2.0);
                let g_amt = grunge_amount.clamp(0.0, 1.0);
                let g_sc = grunge_scale.clamp(0.25, 32.0);
                let cutoff = -0.35 + 1.25 * ao_masking.clamp(0.0, 1.0);
                let lvl = *level;
                let cont = *contrast;
                let sd = *seed;
                let comb = *combine;
                let gbuf = ctx.gbuf;
                let cpyr = ctx.curv_pyr;
                crate::darkroom::par_for_rows(&mut acc, w, 64, |y, row| {
                    let base = y * w;
                    for (x, slot) in row.iter_mut().enumerate() {
                        let idx = base + x;
                        if !gbuf.valid[idx] {
                            *slot = 0.0;
                            continue;
                        }
                        let (raw_c, blur_c) = cpyr.map_or((0.0, 0.0), |p| {
                            (p.raw_dev[idx], p.sample_at_sigma_2k(idx, sigma_2k))
                        });
                        let edges = (0.5 * raw_c + 0.5 * blur_c).max(0.0) * 3.2;
                        let occ = ao_plane.map_or(1.0, |p| p.pixels[idx][0]);
                        let open = ((occ - cutoff) * (1.0 / 0.55) + 0.5).clamp(0.0, 1.0);
                        let gr = if g_amt > 1e-4 {
                            (fbm3(sd, gbuf.pos[idx].scale(g_sc)) - 0.5) * 2.0
                        } else {
                            0.0
                        };
                        let signal = (edges * open * (1.0 + 0.15 * g_amt) + 0.22 * g_amt * gr)
                            .clamp(0.0, 1.0);
                        let m = histogram_scan(signal, lvl, cont);
                        *slot = combine_mask_val(*slot, m, comb);
                    }
                });
            }
            SmartMaskOp::CavityDirt {
                level,
                contrast,
                edges_masking,
                grunge_amount,
                grunge_scale,
                seed,
                combine,
            } => {
                let g_amt = grunge_amount.clamp(0.0, 1.0);
                let g_sc = grunge_scale.clamp(0.25, 32.0);
                let emask = edges_masking.clamp(0.0, 1.5) * 1.4;
                let lvl = *level;
                let cont = *contrast;
                let sd = *seed;
                let comb = *combine;
                let gbuf = ctx.gbuf;
                let cpyr = ctx.curv_pyr;
                crate::darkroom::par_for_rows(&mut acc, w, 64, |y, row| {
                    let base = y * w;
                    for (x, slot) in row.iter_mut().enumerate() {
                        let idx = base + x;
                        if !gbuf.valid[idx] {
                            *slot = 0.0;
                            continue;
                        }
                        let occ = ao_plane.map_or(1.0, |p| p.pixels[idx][0]);
                        let dev = cpyr.map_or(0.0, |p| p.sample_at_sigma_2k(idx, 1.49));
                        let gr = if g_amt > 1e-4 {
                            (fbm3(sd, gbuf.pos[idx].scale(g_sc)) - 0.5) * 2.0
                        } else {
                            0.0
                        };
                        let signal = (0.68 * (0.92 - occ).max(0.0)
                            - emask * dev.max(0.0)
                            + 0.75 * (-dev).max(0.0)
                            + 0.22 * g_amt
                            + 0.18 * g_amt * gr)
                            .clamp(0.0, 1.0);
                        let m = histogram_scan(signal, lvl, cont);
                        *slot = combine_mask_val(*slot, m, comb);
                    }
                });
            }
            SmartMaskOp::TopDown {
                direction,
                threshold,
                softness,
                height_bias,
                noise_breakup,
                seed,
                combine,
            } => {
                let dir = Vec3::from_array(*direction).normalize();
                let inv_soft = 1.0 / softness.clamp(0.01, 1.0);
                let inv_span_y = 1.0 / ctx.aabb_extent.y.max(1e-4);
                let nb = noise_breakup.clamp(0.0, 1.0);
                let thresh = threshold.clamp(0.0, 1.0);
                let hb = *height_bias;
                let sd = *seed;
                let comb = *combine;
                let gbuf = ctx.gbuf;
                crate::darkroom::par_for_rows(&mut acc, w, 64, |y, row| {
                    let base = y * w;
                    for (x, slot) in row.iter_mut().enumerate() {
                        let idx = base + x;
                        if !gbuf.valid[idx] {
                            *slot = 0.0;
                            continue;
                        }
                        let align = gbuf.normal[idx].dot(dir) * 0.5 + 0.5;
                        let h_rel = (gbuf.pos[idx].y - gbuf.aabb_min.y) * inv_span_y;
                        let n_val = if nb > 1e-4 {
                            (fbm3(sd, gbuf.pos[idx].scale(4.0)) - 0.5) * nb
                        } else {
                            0.0
                        };
                        let signal = align + hb * (h_rel - 0.5) + n_val;
                        let t = ((signal - thresh) * inv_soft + 0.5).clamp(0.0, 1.0);
                        let m = t * t * (3.0 - 2.0 * t);
                        *slot = combine_mask_val(*slot, m, comb);
                    }
                });
            }
            SmartMaskOp::DrippingRust {
                spreading,
                contrast,
                drips_intensity,
                drips_samples,
                axis,
                seed,
                combine,
            } => {
                let default_ao = PlaneF32::new_solid(w, h, [1.0; 4], true);
                let ao_ref = ao_plane.map_or(&default_ao, Arc::as_ref);
                let rust = eval_dripping_rust_mask(
                    ctx.gbuf,
                    ao_ref,
                    *spreading,
                    *contrast,
                    *drips_intensity,
                    *drips_samples,
                    *axis,
                    *seed,
                );
                for idx in 0..n {
                    acc[idx] = combine_mask_val(acc[idx], rust[idx], *combine);
                }
            }
            SmartMaskOp::UvBorderDistance {
                distance,
                balance,
                contrast,
                invert,
                combine,
            } => {
                let bd = eval_uv_border_distance_mask(ctx.gbuf, *distance, *balance, *contrast, *invert);
                for idx in 0..n {
                    acc[idx] = combine_mask_val(acc[idx], bd[idx], *combine);
                }
            }
            SmartMaskOp::MaterialIdMask {
                target_id,
                tolerance,
                combine,
            } => {
                let target_rgb = id_color_match(*target_id);
                let tol = tolerance.clamp(0.01, 0.5);
                for idx in 0..n {
                    let m = if let Some(idp) = id_plane {
                        let c = idp.pixels[idx];
                        let d = ((c[0] - target_rgb[0]).powi(2)
                            + (c[1] - target_rgb[1]).powi(2)
                            + (c[2] - target_rgb[2]).powi(2))
                        .sqrt();
                        if d <= tol { 1.0 } else { 0.0 }
                    } else {
                        1.0
                    };
                    acc[idx] = combine_mask_val(acc[idx], m, *combine);
                }
            }
            SmartMaskOp::ThicknessMask {
                threshold,
                contrast,
                invert,
                combine,
            } => {
                for idx in 0..n {
                    let raw = thick_plane.map_or(0.5, |p| p.pixels[idx][0]);
                    let v = if *invert { 1.0 - raw } else { raw };
                    let m = histogram_scan(v, *threshold, *contrast);
                    acc[idx] = combine_mask_val(acc[idx], m, *combine);
                }
            }
            SmartMaskOp::AnchorMicroDetail {
                anchor_id,
                source,
                contrast,
                blur_px,
                invert,
                combine,
            } => {
                if let Some(snap) = ctx.anchors.get(anchor_id.as_str()) {
                    let base_vals: Vec<f32> = match source {
                        AnchorSourceChannel::Height => snap.height.clone(),
                        AnchorSourceChannel::Mask => snap.mask.clone(),
                        AnchorSourceChannel::Roughness => snap.roughness.clone(),
                        AnchorSourceChannel::Curvature => {
                            // High-pass Laplacian edge detector on anchor height -> wear around stamped details!
                            let blurred = gaussian_blur_plane_f32(&snap.height, w, h, 2.0);
                            snap.height
                                .iter()
                                .zip(&blurred)
                                .map(|(&v, &b)| ((v - b).abs() * 6.0).clamp(0.0, 1.0))
                                .collect()
                        }
                    };
                    let vals = if *blur_px > 0.25 {
                        gaussian_blur_plane_f32(&base_vals, w, h, blur_px.clamp(0.25, 16.0))
                    } else {
                        base_vals
                    };
                    let gain = contrast.clamp(0.1, 8.0);
                    for idx in 0..n {
                        let centered = ((vals[idx] - 0.5) * gain + 0.5).clamp(0.0, 1.0);
                        let m = if *invert { 1.0 - centered } else { centered };
                        acc[idx] = combine_mask_val(acc[idx], m, *combine);
                    }
                }
            }
            SmartMaskOp::GrungeNoise {
                scale,
                balance,
                contrast,
                seed,
                combine,
            } => {
                let sc = scale.clamp(0.2, 64.0);
                let bal = *balance;
                let cont = *contrast;
                let sd = *seed;
                let comb = *combine;
                let gbuf = ctx.gbuf;
                crate::darkroom::par_for_rows(&mut acc, w, 64, |y, row| {
                    let base = y * w;
                    for (x, slot) in row.iter_mut().enumerate() {
                        let idx = base + x;
                        if !gbuf.valid[idx] {
                            *slot = 0.0;
                            continue;
                        }
                        let v = fbm3(sd, gbuf.pos[idx].scale(sc));
                        let m = histogram_scan(v, bal, cont);
                        *slot = combine_mask_val(*slot, m, comb);
                    }
                });
            }
            SmartMaskOp::Levels {
                in_low,
                in_mid,
                in_high,
                invert,
            } => {
                let lo = in_low.clamp(0.0, 0.99);
                let hi = in_high.clamp(lo + 0.01, 1.0);
                let gamma = (0.5_f32.ln() / in_mid.clamp(0.02, 0.98).ln()).clamp(0.1, 8.0);
                for v in &mut acc {
                    let norm = ((*v - lo) / (hi - lo)).clamp(0.0, 1.0).powf(gamma);
                    *v = if *invert { 1.0 - norm } else { norm };
                }
            }
        }
    }
    acc
}

/// Deterministic golden-ratio RGB ID matching `mesh_baker::id_color_for_group`.
#[inline]
fn id_color_match(id: u32) -> [f32; 3] {
    let hue = ((id as f32) * 0.618_033_988_75).fract();
    let s = 0.72_f32;
    let v = 0.88_f32;
    let h6 = hue * 6.0;
    let sector = h6.floor() as i32 % 6;
    let f = h6 - h6.floor();
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    match sector {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

#[inline]
fn blend_height_channel(below: f32, top: f32, mask: f32, mode: HeightBlendMode) -> f32 {
    let out = match mode {
        HeightBlendMode::Add => below + (top - 0.5) * mask,
        HeightBlendMode::Replace => below * (1.0 - mask) + top * mask,
        HeightBlendMode::Max => below.max(below * (1.0 - mask) + top * mask),
        HeightBlendMode::Min => below.min(below * (1.0 - mask) + top * mask),
        HeightBlendMode::Lerp => below * (1.0 - mask) + top * mask,
    };
    out.clamp(0.0, 1.0)
}

#[inline]
fn eval_height_combination_mask(below_h: f32, top_h: f32, spec: HeightMaskSpec) -> f32 {
    let diff = (top_h + spec.offset) - below_h;
    let c = spec.contrast.clamp(0.5, 40.0);
    let m = 1.0 / (1.0 + (-diff * c).exp());
    if spec.invert { 1.0 - m } else { m }
}

/// Evaluates a single layer (or recursive `Group`) into `buf` with full Height-to-Normal RNM!
fn apply_layer_recursive(
    layer: &TextureLayer3D,
    buf: &mut StackBuffer,
    ctx: &mut EvalContext<'_>,
    depth: usize,
) -> ZStudioResult<()> {
    if !layer.visible || layer.opacity <= 1e-4 || depth > MAX_TEXTURE_STACK_DEPTH {
        return Ok(());
    }
    ctx.layer_counter += 1;
    if ctx.layer_counter > MAX_TEXTURE_STACK_LAYERS {
        return Err(ZStudioError::invalid_arg(
            format!("texture stack exceeds max {MAX_TEXTURE_STACK_LAYERS} layers"),
            "Keep 3D texture stacks within 64 layers.",
        ));
    }

    let w = buf.w;
    let h = buf.h;
    let n = w * h;
    let opacity = layer.opacity.clamp(0.0, 1.0);

    // Anchor publishes current accumulated state without altering buffers!
    if let TextureLayerKind::Anchor { ref anchor_id } = layer.kind {
        ctx.anchors.insert(
            anchor_id.clone(),
            AnchorSnapshot {
                height: buf.height.clone(),
                mask: buf.last_mask.clone(),
                roughness: buf.roughness.clone(),
            },
        );
        return Ok(());
    }

    let smart_mask = evaluate_smart_masks(&layer.masks, ctx);

    // Group: composite children into an isolated child StackBuffer, then blend via group mask!
    if let TextureLayerKind::Group { ref children } = layer.kind {
        let base_nrm_plane = PlaneF32 {
            width: w,
            height: h,
            pixels: buf.normal.iter().map(|nrm| [nrm[0], nrm[1], nrm[2], 1.0]).collect(),
            is_gray: false,
        };
        let mut child_buf = StackBuffer::new(w, h, &base_nrm_plane);
        child_buf.base_color = buf.base_color.clone();
        child_buf.roughness = buf.roughness.clone();
        child_buf.metallic = buf.metallic.clone();
        child_buf.height = buf.height.clone();
        child_buf.emissive = buf.emissive.clone();
        child_buf.has_emissive = buf.has_emissive;

        for ch in children {
            apply_layer_recursive(ch, &mut child_buf, ctx, depth + 1)?;
        }

        for idx in 0..n {
            if !ctx.gbuf.valid[idx] {
                continue;
            }
            let mut m = smart_mask[idx] * opacity;
            if let Some(hm) = layer.height_mask {
                m *= eval_height_combination_mask(buf.height[idx], child_buf.height[idx], hm);
            }
            if m <= 1e-4 {
                continue;
            }
            let blended = blend_rgb3(layer.blend_mode, buf.base_color[idx], child_buf.base_color[idx]);
            for k in 0..3 {
                buf.base_color[idx][k] = buf.base_color[idx][k] * (1.0 - m) + blended[k] * m;
                buf.emissive[idx][k] = buf.emissive[idx][k] * (1.0 - m) + child_buf.emissive[idx][k] * m;
            }
            let rnm = combine_tangent_normals(
                buf.normal[idx],
                child_buf.normal[idx],
                NormalCombineMode::Rnm,
                1.0,
            );
            let nx = (buf.normal[idx][0] * (1.0 - m) + rnm[0] * m) * 2.0 - 1.0;
            let ny = (buf.normal[idx][1] * (1.0 - m) + rnm[1] * m) * 2.0 - 1.0;
            let nz = ((buf.normal[idx][2] * (1.0 - m) + rnm[2] * m) * 2.0 - 1.0).max(0.05);
            let inv_l = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6).recip();
            buf.normal[idx] = [nx * inv_l * 0.5 + 0.5, ny * inv_l * 0.5 + 0.5, nz * inv_l * 0.5 + 0.5];
            buf.roughness[idx] = buf.roughness[idx] * (1.0 - m) + child_buf.roughness[idx] * m;
            buf.metallic[idx] = buf.metallic[idx] * (1.0 - m) + child_buf.metallic[idx] * m;
            buf.height[idx] = blend_height_channel(buf.height[idx], child_buf.height[idx], m, layer.height_blend);
            buf.last_mask[idx] = m;
        }
        buf.has_emissive |= child_buf.has_emissive;
        return Ok(());
    }

    // Prepare optional cooked MaterialGraph or Decal image once before per-texel loop!
    let cooked_mat: Option<BakedMaterialSet> = match &layer.kind {
        TextureLayerKind::MaterialGraph {
            preset,
            graph,
            seed,
            ..
        } => {
            let mat_dim = (w.max(h) as u32).clamp(64, 512);
            let spec_opt = graph.as_deref().cloned().or_else(|| {
                let slug = preset.as_deref()?;
                compile_material_preset(slug, mat_dim, *seed)
            });
            match spec_opt {
                Some(s) => Some(cook_material_graph(&s, Some(&mut ctx.mat_cache))?),
                None => {
                    return Err(ZStudioError::invalid_arg(
                        "MaterialGraph layer requires valid `preset` or `graph`",
                        "Provide a built-in material preset slug or MaterialGraphSpec.",
                    ));
                }
            }
        }
        _ => None,
    };

    let decal_tex: Option<Texture2D> = match &layer.kind {
        TextureLayerKind::Decal {
            image_path: Some(p),
            ..
        } => std::fs::read(p)
            .ok()
            .and_then(|bytes| Texture2D::from_image_bytes(&bytes, true)),
        _ => None,
    };

    let wf = w as f32;
    let hf = h as f32;

    match &layer.kind {
        TextureLayerKind::Fill {
            color,
            roughness,
            metallic,
            height,
            emissive,
            emissive_strength,
        } => {
            let rgb = parse_hex_linear(color, [0.55, 0.55, 0.55]);
            let rough = roughness.clamp(0.04, 1.0);
            let metal = metallic.clamp(0.0, 1.0);
            let hv = (0.5 + height * 0.5).clamp(0.0, 1.0);
            let em_rgb = emissive
                .as_deref()
                .map(|c| {
                    let e = parse_hex_linear(c, [0.0; 3]);
                    let s = emissive_strength.max(0.0);
                    [e[0] * s, e[1] * s, e[2] * s]
                })
                .unwrap_or([0.0; 3]);
            let has_em = em_rgb[0] + em_rgb[1] + em_rgb[2] > 1e-5;
            if has_em {
                buf.has_emissive = true;
            }
            for idx in 0..n {
                if !ctx.gbuf.valid[idx] {
                    continue;
                }
                let mut m = smart_mask[idx] * opacity;
                if let Some(hm) = layer.height_mask {
                    m *= eval_height_combination_mask(buf.height[idx], hv, hm);
                }
                if m <= 1e-4 {
                    continue;
                }
                let blended = blend_rgb3(layer.blend_mode, buf.base_color[idx], rgb);
                for k in 0..3 {
                    buf.base_color[idx][k] = buf.base_color[idx][k] * (1.0 - m) + blended[k] * m;
                    if has_em {
                        buf.emissive[idx][k] = buf.emissive[idx][k] * (1.0 - m) + em_rgb[k] * m;
                    }
                }
                buf.roughness[idx] = buf.roughness[idx] * (1.0 - m) + rough * m;
                buf.metallic[idx] = buf.metallic[idx] * (1.0 - m) + metal * m;
                buf.height[idx] = blend_height_channel(buf.height[idx], hv, m, layer.height_blend);
                buf.last_mask[idx] = m;
            }
        }
        TextureLayerKind::Procedural {
            pattern,
            color_a,
            color_b,
            roughness_a,
            roughness_b,
            metallic,
            scale,
            height_amp,
            seed,
        } => {
            let ca = parse_hex_linear(color_a, [0.6, 0.6, 0.6]);
            let cb = parse_hex_linear(color_b, [0.18, 0.18, 0.18]);
            let ra = roughness_a.clamp(0.04, 1.0);
            let rb = roughness_b.clamp(0.04, 1.0);
            let metal = metallic.clamp(0.0, 1.0);
            let sc = scale.clamp(0.1, 64.0);
            let h_amp = height_amp.clamp(-1.0, 1.0);

            for idx in 0..n {
                if !ctx.gbuf.valid[idx] {
                    continue;
                }
                let x = idx % w;
                let y = idx / w;
                let uv = Vec2::new((x as f32 + 0.5) / wf, (y as f32 + 0.5) / hf);
                let wp = ctx.gbuf.pos[idx];
                let t = match pattern {
                    StackProceduralKind::Fbm => fbm3(*seed, wp.scale(sc)),
                    StackProceduralKind::Ridged => {
                        let f = fbm3(*seed, wp.scale(sc));
                        (1.0 - (f * 2.0 - 1.0).abs()).powi(2)
                    }
                    StackProceduralKind::Voronoi => {
                        let (_, edge) = super::pbr_extra::voronoi_3d(wp.scale(sc));
                        (edge * 4.0).clamp(0.0, 1.0)
                    }
                    StackProceduralKind::Brushed => {
                        let p = Vec3::new(wp.x * sc * 5.0, wp.y * sc * 0.6, wp.z * sc * 5.0);
                        fbm3(*seed, p)
                    }
                    StackProceduralKind::Checker => {
                        let xuv = layer.uv_transform.apply(uv);
                        let cx = (xuv.x * sc).floor() as i32;
                        let cy = (xuv.y * sc).floor() as i32;
                        if (cx + cy) & 1 == 0 { 1.0 } else { 0.0 }
                    }
                    StackProceduralKind::Dots => {
                        let xuv = layer.uv_transform.apply(uv);
                        let fx = (xuv.x * sc).rem_euclid(1.0) - 0.5;
                        let fy = (xuv.y * sc).rem_euclid(1.0) - 0.5;
                        (1.0 - fx.hypot(fy) / 0.34).clamp(0.0, 1.0)
                    }
                };
                let rgb = [
                    ca[0] * (1.0 - t) + cb[0] * t,
                    ca[1] * (1.0 - t) + cb[1] * t,
                    ca[2] * (1.0 - t) + cb[2] * t,
                ];
                let rough = ra * (1.0 - t) + rb * t;
                let hv = (0.5 + (t - 0.5) * h_amp).clamp(0.0, 1.0);

                let mut m = smart_mask[idx] * opacity;
                if let Some(hm) = layer.height_mask {
                    m *= eval_height_combination_mask(buf.height[idx], hv, hm);
                }
                if m <= 1e-4 {
                    continue;
                }
                let blended = blend_rgb3(layer.blend_mode, buf.base_color[idx], rgb);
                for k in 0..3 {
                    buf.base_color[idx][k] = buf.base_color[idx][k] * (1.0 - m) + blended[k] * m;
                }
                buf.roughness[idx] = buf.roughness[idx] * (1.0 - m) + rough * m;
                buf.metallic[idx] = buf.metallic[idx] * (1.0 - m) + metal * m;
                buf.height[idx] = blend_height_channel(buf.height[idx], hv, m, layer.height_blend);
                buf.last_mask[idx] = m;
            }
        }
        TextureLayerKind::MaterialGraph { height_scale, .. } => {
            if let Some(ref baked_mat) = cooked_mat {
                let h_sc = height_scale.clamp(0.0, 2.0);
                let inv_w = 1.0 / wf;
                let inv_h = 1.0 / hf;
                for idx in 0..n {
                    if !ctx.gbuf.valid[idx] {
                        continue;
                    }
                    let base_m = smart_mask[idx] * opacity;
                    if base_m <= 1e-4 {
                        continue;
                    }
                    let x = idx % w;
                    let y = idx / w;
                    let uv = Vec2::new((x as f32 + 0.5) * inv_w, (y as f32 + 0.5) * inv_h);
                    let pos = ctx.gbuf.pos[idx];
                    let nrm = ctx.gbuf.normal[idx];

                    // Compute projected UV / triplanar weights ONCE per texel instead of 5x!
                    let coords = ProjectedSampleCoords::compute(
                        layer.projection,
                        layer.uv_transform,
                        uv,
                        pos,
                        nrm,
                        ctx.aabb_center,
                        ctx.aabb_extent,
                    );
                    let bc = coords.sample(&baked_mat.base_color);
                    let hg = coords.sample(&baked_mat.height);
                    let hv = (0.5 + (hg[0] - 0.5) * h_sc).clamp(0.0, 1.0);

                    let mut m = base_m * coords.fade() * bc[3];
                    if let Some(hm) = layer.height_mask {
                        m *= eval_height_combination_mask(buf.height[idx], hv, hm);
                    }
                    if m <= 1e-4 {
                        continue;
                    }
                    let rg = coords.sample(&baked_mat.roughness);
                    let mt = coords.sample(&baked_mat.metallic);
                    let nm = coords.sample(&baked_mat.normal);
                    let blended = blend_rgb3(layer.blend_mode, buf.base_color[idx], [bc[0], bc[1], bc[2]]);
                    for k in 0..3 {
                        buf.base_color[idx][k] = buf.base_color[idx][k] * (1.0 - m) + blended[k] * m;
                    }
                    buf.roughness[idx] = buf.roughness[idx] * (1.0 - m) + rg[0].clamp(0.04, 1.0) * m;
                    buf.metallic[idx] = buf.metallic[idx] * (1.0 - m) + mt[0].clamp(0.0, 1.0) * m;
                    buf.height[idx] = blend_height_channel(buf.height[idx], hv, m, layer.height_blend);
                    // Blend detail normal via RNM cleanly!
                    let rnm = combine_tangent_normals(
                        buf.normal[idx],
                        [nm[0], nm[1], nm[2]],
                        NormalCombineMode::Rnm,
                        m,
                    );
                    buf.normal[idx] = rnm;
                    buf.last_mask[idx] = m;
                }
            }
        }
        TextureLayerKind::Decal {
            origin,
            direction,
            up,
            size,
            depth,
            shape,
            color,
            roughness,
            metallic,
            height,
            symmetry,
            ..
        } => {
            let rgb_tint = parse_hex_linear(color, [0.92, 0.35, 0.16]);
            let rough = roughness.clamp(0.04, 1.0);
            let metal = metallic.clamp(0.0, 1.0);
            let hv = (0.5 + height * 0.5).clamp(0.0, 1.0);
            let hw = size[0].abs().max(0.02) * 0.5;
            let hh = size[1].abs().max(0.02) * 0.5;
            let half_d = depth.abs().max(0.05) * 0.5;

            let orig_list = expand_symmetry_points(Vec3::from_array(*origin), *symmetry);
            let dir_list = expand_symmetry_directions(Vec3::from_array(*direction), *symmetry);
            let up_list = expand_symmetry_directions(Vec3::from_array(*up), *symmetry);
            // Precompute orthonormal projector frames once per symmetry instance (instead of per texel!)
            let frames: Vec<(Vec3, Vec3, Vec3, Vec3)> = (0..orig_list.len())
                .map(|s_i| {
                    let o_v = orig_list[s_i];
                    let fwd = dir_list
                        .get(s_i)
                        .copied()
                        .unwrap_or(Vec3::new(0.0, 0.0, 1.0))
                        .normalize();
                    let up_raw = up_list.get(s_i).copied().unwrap_or(Vec3::UP);
                    let r_raw = fwd.cross(up_raw);
                    let (right, up_v) = if r_raw.len_sq() > 1e-6 {
                        let r = r_raw.normalize();
                        (r, r.cross(fwd).normalize())
                    } else {
                        build_onb(fwd)
                    };
                    (o_v, fwd, right, up_v)
                })
                .collect();

            for idx in 0..n {
                if !ctx.gbuf.valid[idx] {
                    continue;
                }
                let wp = ctx.gbuf.pos[idx];
                let wn = ctx.gbuf.normal[idx];
                let mut best_alpha = 0.0_f32;
                let mut best_rgb = rgb_tint;

                for &(o_v, fwd, right, up_v) in &frames {
                    let rel = wp.sub(o_v);
                    let dz = rel.dot(fwd);
                    if dz.abs() > half_d {
                        continue;
                    }
                    let lx = rel.dot(right) / hw;
                    let ly = rel.dot(up_v) / hh;
                    if lx.abs() > 1.0 || ly.abs() > 1.0 {
                        continue;
                    }
                    // Smooth backface fade so decal never projects onto opposite back faces!
                    let facing = wn.dot(fwd.scale(-1.0)).max(wn.dot(fwd));
                    let face_w = ((facing - 0.15) / 0.35).clamp(0.0, 1.0);
                    if face_w <= 1e-4 {
                        continue;
                    }
                    let (a_samp, c_samp) = if let Some(ref tex) = decal_tex {
                        let smp = tex.sample_bilinear(Vec2::new(lx * 0.5 + 0.5, 1.0 - (ly * 0.5 + 0.5)));
                        (smp[3] * face_w, [smp[0], smp[1], smp[2]])
                    } else {
                        (eval_stamp_shape(*shape, lx, ly, 0.85) * face_w, rgb_tint)
                    };
                    if a_samp > best_alpha {
                        best_alpha = a_samp;
                        best_rgb = c_samp;
                    }
                }

                let mut m = best_alpha * smart_mask[idx] * opacity;
                if let Some(hm) = layer.height_mask {
                    m *= eval_height_combination_mask(buf.height[idx], hv, hm);
                }
                if m <= 1e-4 {
                    continue;
                }
                let blended = blend_rgb3(layer.blend_mode, buf.base_color[idx], best_rgb);
                for k in 0..3 {
                    buf.base_color[idx][k] = buf.base_color[idx][k] * (1.0 - m) + blended[k] * m;
                }
                buf.roughness[idx] = buf.roughness[idx] * (1.0 - m) + rough * m;
                buf.metallic[idx] = buf.metallic[idx] * (1.0 - m) + metal * m;
                buf.height[idx] = blend_height_channel(buf.height[idx], hv, m, layer.height_blend);
                buf.last_mask[idx] = m;
            }
        }
        TextureLayerKind::PaintStrokes {
            strokes,
            color,
            roughness,
            metallic,
            height,
            emissive,
            emissive_strength,
        } => {
            let rgb = parse_hex_linear(color, [0.92, 0.35, 0.16]);
            let rough = roughness.clamp(0.04, 1.0);
            let metal = metallic.clamp(0.0, 1.0);
            let hv = (0.5 + height * 0.5).clamp(0.0, 1.0);
            let em_rgb = emissive
                .as_deref()
                .map(|c| {
                    let e = parse_hex_linear(c, [0.0; 3]);
                    let s = emissive_strength.max(0.0);
                    [e[0] * s, e[1] * s, e[2] * s]
                })
                .unwrap_or([0.0; 3]);
            let has_em = em_rgb[0] + em_rgb[1] + em_rgb[2] > 1e-5;
            if has_em {
                buf.has_emissive = true;
            }

            // Expand every 3D stroke through Mirror / Radial symmetry once!
            struct ExpandedSeg {
                a: Vec3,
                b: Vec3,
                radius: f32,
                hardness: f32,
                flow: f32,
                shape: DecalStampShape,
            }
            let mut segs = Vec::new();
            for st in strokes.iter().take(MAX_PAINT_STROKES_PER_LAYER) {
                if st.points.is_empty() {
                    continue;
                }
                let rad = st.radius.clamp(0.005, 5.0);
                let hard = st.hardness.clamp(0.05, 0.99);
                let flow = st.flow.clamp(0.01, 1.0);
                if st.points.len() == 1 {
                    for p in expand_symmetry_points(Vec3::from_array(st.points[0]), st.symmetry) {
                        segs.push(ExpandedSeg {
                            a: p,
                            b: p,
                            radius: rad,
                            hardness: hard,
                            flow,
                            shape: st.shape,
                        });
                    }
                } else {
                    for win in st.points.windows(2) {
                        let pa_list = expand_symmetry_points(Vec3::from_array(win[0]), st.symmetry);
                        let pb_list = expand_symmetry_points(Vec3::from_array(win[1]), st.symmetry);
                        for (a, b) in pa_list.into_iter().zip(pb_list) {
                            segs.push(ExpandedSeg {
                                a,
                                b,
                                radius: rad,
                                hardness: hard,
                                flow,
                                shape: st.shape,
                            });
                        }
                    }
                }
            }

            if segs.is_empty() {
                return Ok(());
            }

            for idx in 0..n {
                if !ctx.gbuf.valid[idx] {
                    continue;
                }
                let wp = ctx.gbuf.pos[idx];
                let wn = ctx.gbuf.normal[idx];
                let mut stroke_alpha = 0.0_f32;

                for seg in &segs {
                    // Fast bounding-sphere early reject
                    let mid = seg.a.add(seg.b).scale(0.5);
                    let half_len = seg.b.sub(seg.a).len_sq().sqrt() * 0.5;
                    let max_r = half_len + seg.radius;
                    if wp.sub(mid).len_sq() > max_r * max_r {
                        continue;
                    }
                    let (dist, _, diff) = point_segment_dist_3d(wp, seg.a, seg.b);
                    if dist >= seg.radius {
                        continue;
                    }
                    let local_a = if matches!(seg.shape, DecalStampShape::Circle) {
                        let norm_r = dist / seg.radius;
                        let soft = (1.0 - seg.hardness).max(0.02);
                        (1.0 - ((norm_r - (1.0 - soft)) / soft)).clamp(0.0, 1.0)
                    } else {
                        let (t_ax, b_ax) = build_onb(wn);
                        let lx = diff.dot(t_ax) / seg.radius;
                        let ly = diff.dot(b_ax) / seg.radius;
                        eval_stamp_shape(seg.shape, lx, ly, seg.hardness)
                    };
                    stroke_alpha = stroke_alpha.max(local_a * seg.flow);
                }

                let mut m = stroke_alpha * smart_mask[idx] * opacity;
                if let Some(hm) = layer.height_mask {
                    m *= eval_height_combination_mask(buf.height[idx], hv, hm);
                }
                if m <= 1e-4 {
                    continue;
                }
                let blended = blend_rgb3(layer.blend_mode, buf.base_color[idx], rgb);
                for k in 0..3 {
                    buf.base_color[idx][k] = buf.base_color[idx][k] * (1.0 - m) + blended[k] * m;
                    if has_em {
                        buf.emissive[idx][k] = buf.emissive[idx][k] * (1.0 - m) + em_rgb[k] * m;
                    }
                }
                buf.roughness[idx] = buf.roughness[idx] * (1.0 - m) + rough * m;
                buf.metallic[idx] = buf.metallic[idx] * (1.0 - m) + metal * m;
                buf.height[idx] = blend_height_channel(buf.height[idx], hv, m, layer.height_blend);
                buf.last_mask[idx] = m;
            }
        }
        TextureLayerKind::Group { .. } | TextureLayerKind::Anchor { .. } => {}
    }

    Ok(())
}

/// Evaluates a complete multi-layer `TextureStackSpec` onto `mesh`, auto-baking any missing
/// mesh maps (`TangentNormal`, `AmbientOcclusion`, `Curvature`, `Position`, `Thickness`, `MaterialId`),
/// auto-propagating accumulated stack `Height` into `TangentNormal` via Scharr + RNM, and applying
/// 3D across-seam padding + 8-neighbor dilation / MIP pull-push!
pub fn compose_texture_stack(
    mesh: &RawMesh,
    pre_baked: Option<&BakedMeshMaps>,
    face_ids: Option<&[u32]>,
    spec: &TextureStackSpec,
) -> ZStudioResult<(BakedMaterialSet, RawMesh)> {
    if mesh.vertices.is_empty() || mesh.indices.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "cannot texture empty 3D mesh",
            "Provide a non-empty triangle mesh.",
        ));
    }

    let dim = spec.size.clamp(MIN_BAKE_DIM, MAX_BAKE_DIM) as usize;
    let (gbuf, eff_mesh) = UvGBuffer::rasterize(mesh, dim, dim);

    // Build reusable 3D across-seam padding + 8-neighbor dilation ONCE and share with mesh baker!
    let aabb_center = gbuf.aabb_min.add(gbuf.aabb_max).scale(0.5);
    let aabb_extent = gbuf.aabb_max.sub(gbuf.aabb_min).max(Vec3::splat(1e-4));
    let diag = aabb_extent.len_sq().sqrt().max(1e-4);
    let groups = WeldedVertexGroups::build(&eff_mesh.vertices, (diag * 1e-4).max(1e-5));
    let seams = detect_uv_seams(&eff_mesh, &groups);
    let seam_pairs = build_across_seam_pairs(&seams, &gbuf.valid, dim, dim, 3);
    let dilation = DilationMap::build(
        &gbuf.valid,
        dim,
        dim,
        if spec.padding_px == 0 {
            None
        } else {
            Some(spec.padding_px)
        },
    );

    // Inspect active layers once so we only bake maps & curvature pyramids actually required!
    let mut req = StackBakeRequirements::default();
    collect_stack_requirements(&spec.layers, &mut req, 0);

    let owned_bake: Option<BakedMeshMaps> = match pre_baked {
        Some(b) if b.width == dim && b.height == dim => None,
        _ => {
            let mut needed_maps = vec![
                MeshBakeMapKind::TangentNormal,
                MeshBakeMapKind::AmbientOcclusion,
            ];
            if req.need_curvature {
                needed_maps.push(MeshBakeMapKind::Curvature);
            }
            if req.need_thickness {
                needed_maps.push(MeshBakeMapKind::Thickness);
            }
            if req.need_material_id {
                needed_maps.push(MeshBakeMapKind::MaterialId);
            }
            let bake_cfg = MeshBakeConfig {
                width: dim as u32,
                height: dim as u32,
                maps: needed_maps,
                ao_samples: 16,
                thickness_samples: 12,
                padding_px: spec.padding_px,
                pull_push: spec.pull_push,
                directx_y: false,
                ..Default::default()
            };
            Some(super::mesh_baker::bake_mesh_maps_precomputed(
                &eff_mesh,
                &gbuf,
                &seam_pairs,
                seams.len(),
                &dilation,
                None,
                face_ids,
                &bake_cfg,
            )?)
        }
    };
    let baked = match pre_baked {
        Some(b) if b.width == dim && b.height == dim => b,
        _ => owned_bake.as_ref().ok_or_else(|| {
            ZStudioError::render("internal error: missing baked mesh maps")
        })?,
    };

    let default_nrm = PlaneF32::new_solid(dim, dim, [0.5, 0.5, 1.0, 1.0], false);
    let default_curv = PlaneF32::new_solid(dim, dim, [0.5, 0.5, 0.5, 1.0], true);
    let default_ao = PlaneF32::new_solid(dim, dim, [1.0, 1.0, 1.0, 1.0], true);

    let base_nrm_ref = baked
        .maps
        .get(&MeshBakeMapKind::TangentNormal)
        .map_or(&default_nrm, Arc::as_ref);
    let curv_ref = baked
        .maps
        .get(&MeshBakeMapKind::Curvature)
        .map_or(&default_curv, Arc::as_ref);
    let ao_ref = baked
        .maps
        .get(&MeshBakeMapKind::AmbientOcclusion)
        .map_or(&default_ao, Arc::as_ref);

    let curv_pyr_owned = req.need_curvature.then(|| CurvaturePyramid::build(curv_ref));

    let mut ctx = EvalContext {
        gbuf: &gbuf,
        baked,
        curv_pyr: curv_pyr_owned.as_ref(),
        aabb_center,
        aabb_extent,
        mat_cache: MaterialCookCache::default(),
        anchors: BTreeMap::new(),
        layer_counter: 0,
    };

    let mut buf = StackBuffer::new(dim, dim, base_nrm_ref);
    for layer in &spec.layers {
        apply_layer_recursive(layer, &mut buf, &mut ctx, 0)?;
    }

    // Height-to-Normal RNM Auto-Propagation across all covered texels (parallel per row)!
    let h2n_strength = spec.height_to_normal_strength.clamp(0.0, 20.0);
    if h2n_strength > 1e-3 {
        let height_ref: &[f32] = &buf.height;
        let gbuf_ref = &gbuf;
        let dx_y = spec.directx_y;
        crate::darkroom::par_for_rows(&mut buf.normal, dim, 64, |y, dst_row| {
            let ym = y.saturating_sub(1);
            let yp = (y + 1).min(dim - 1);
            let row = y * dim;
            for (x, nrm_slot) in dst_row.iter_mut().enumerate() {
                let idx = row + x;
                if !gbuf_ref.valid[idx] {
                    continue;
                }
                let xm = x.saturating_sub(1);
                let xp = (x + 1).min(dim - 1);
                let h0 = height_ref[idx];
                let h_at = |tx: usize, ty: usize| -> f32 {
                    let i = ty * dim + tx;
                    if gbuf_ref.valid[i] { height_ref[i] } else { h0 }
                };
                let tl = h_at(xm, ym);
                let tc = h_at(x, ym);
                let tr = h_at(xp, ym);
                let ml = h_at(xm, y);
                let mr = h_at(xp, y);
                let bl = h_at(xm, yp);
                let bc = h_at(x, yp);
                let br = h_at(xp, yp);
                let dx =
                    (3.0 * tr + 10.0 * mr + 3.0 * br - 3.0 * tl - 10.0 * ml - 3.0 * bl) * (1.0 / 32.0);
                let dy =
                    (3.0 * bl + 10.0 * bc + 3.0 * br - 3.0 * tl - 10.0 * tc - 3.0 * tr) * (1.0 / 32.0);
                let n = Vec3::new(-dx * h2n_strength, dy * h2n_strength, 1.0).normalize();
                let h_norm = [n.x * 0.5 + 0.5, n.y * 0.5 + 0.5, n.z * 0.5 + 0.5];
                let combined =
                    combine_tangent_normals(*nrm_slot, h_norm, NormalCombineMode::Rnm, 1.0);
                *nrm_slot = if dx_y {
                    [combined[0], 1.0 - combined[1], combined[2]]
                } else {
                    combined
                };
            }
        });
    } else if spec.directx_y {
        for nrm in &mut buf.normal {
            nrm[1] = 1.0 - nrm[1];
        }
    }

    let pad_plane = |plane: &mut PlaneF32| {
        let mut filled = gbuf.valid.clone();
        for &(dst, src) in &seam_pairs {
            if dst < plane.pixels.len() && src < plane.pixels.len() && !gbuf.valid[dst] {
                plane.pixels[dst] = plane.pixels[src];
                filled[dst] = true;
            }
        }
        for i in 0..dilation.src.len() {
            if !filled[i] {
                let s = dilation.src[i] as usize;
                if s < plane.pixels.len() {
                    plane.pixels[i] = plane.pixels[s];
                    filled[i] = true;
                }
            }
        }
        if spec.pull_push && filled.iter().any(|&v| !v) {
            pull_push_pad_plane(plane, &filled);
        }
    };

    let mut base_color = PlaneF32 {
        width: dim,
        height: dim,
        pixels: buf.base_color.into_iter().map(|c| [c[0], c[1], c[2], 1.0]).collect(),
        is_gray: false,
    };
    let mut normal = PlaneF32 {
        width: dim,
        height: dim,
        pixels: buf.normal.into_iter().map(|nrm| [nrm[0], nrm[1], nrm[2], 1.0]).collect(),
        is_gray: false,
    };
    let mut roughness = PlaneF32 {
        width: dim,
        height: dim,
        pixels: buf.roughness.into_iter().map(|r| [r, r, r, 1.0]).collect(),
        is_gray: true,
    };
    let mut metallic = PlaneF32 {
        width: dim,
        height: dim,
        pixels: buf.metallic.into_iter().map(|m| [m, m, m, 1.0]).collect(),
        is_gray: true,
    };
    let mut height = PlaneF32 {
        width: dim,
        height: dim,
        pixels: buf.height.into_iter().map(|hv| [hv, hv, hv, 1.0]).collect(),
        is_gray: true,
    };
    let mut ao = ao_ref.clone();
    let emissive = if buf.has_emissive {
        let mut em = PlaneF32 {
            width: dim,
            height: dim,
            pixels: buf.emissive.into_iter().map(|c| [c[0], c[1], c[2], 1.0]).collect(),
            is_gray: false,
        };
        pad_plane(&mut em);
        Some(Arc::new(em))
    } else {
        None
    };

    pad_plane(&mut base_color);
    pad_plane(&mut normal);
    pad_plane(&mut roughness);
    pad_plane(&mut metallic);
    pad_plane(&mut height);
    pad_plane(&mut ao);

    Ok((
        BakedMaterialSet {
            name: spec.name.clone(),
            map_width: dim,
            map_height: dim,
            base_color: Arc::new(base_color),
            normal: Arc::new(normal),
            roughness: Arc::new(roughness),
            metallic: Arc::new(metallic),
            ao: Arc::new(ao),
            height: Arc::new(height),
            emissive,
            opacity: None,
        },
        eff_mesh,
    ))
}
