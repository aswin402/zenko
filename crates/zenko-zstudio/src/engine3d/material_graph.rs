//! MaterialCraft + TextureCraft inspired 100% Pure-Rust Procedural Material DAG,
//! CoW Content-Addressed LRU Cook Cache, Seamless Tileable Generators, PBR Map Derivation,
//! Photo-to-PBR Extraction & Declarative Channel-Packing / MaterialX 1.39 Export Engine.
//!
//! Zero external crate dependencies, zero regex, zero `.unwrap()` / `.expect()` in production paths.

use super::math::{Vec3, srgb_u8_to_linear};
use super::pbr_extra::Texture2D;
use crate::darkroom::{LinearImageF32, linear_luma, linear_to_srgb};
use crate::error::{ZStudioError, ZStudioResult};
use crate::photo_algo::{edt_2d_with_voronoi, gaussian_blur_plane_f32};
use crate::photo_ops::{BlendMode, RgbaImage, blend_rgb};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::f32::consts::{PI, TAU};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Centralized material-graph safety bounds (zero scattered magic numbers).
pub const MAX_MATERIAL_GRAPH_NODES: usize = 128;
pub const MIN_MATERIAL_MAP_DIM: u32 = 32;
pub const MAX_MATERIAL_MAP_DIM: u32 = 2048;
pub const DEFAULT_MATERIAL_MAP_DIM: u32 = 512;
pub const DEFAULT_MATERIAL_CACHE_BYTES: usize = 64 * 1024 * 1024;

/// 8×8 Bayer ordered dithering matrix (normalized in `[0..1)`) eliminating 8-bit banding on packed exports.
const BAYER_8X8: [u8; 64] = [
    0, 32, 8, 40, 2, 34, 10, 42, 48, 16, 56, 24, 50, 18, 58, 26, 12, 44, 4, 36, 14, 46, 6, 38, 60,
    28, 52, 20, 62, 30, 54, 22, 3, 35, 11, 43, 1, 33, 9, 41, 51, 19, 59, 27, 49, 17, 57, 25, 15,
    47, 7, 39, 13, 45, 5, 37, 63, 31, 55, 23, 61, 29, 53, 21,
];

/// Declarative list of all built-in procedural PBR material preset slugs.
pub const MATERIAL_PRESET_NAMES: &[&str] = &[
    "brushed_steel",
    "worn_painted_metal",
    "oxidized_copper",
    "brushed_gold",
    "carbon_fiber",
    "anodized_aluminum",
    "oak_wood",
    "brick_mortar",
    "weathered_concrete",
    "mossy_cobblestone",
    "pebbled_leather",
    "woven_fabric",
    "ceramic_tile",
    "hammered_iron",
];

// ============================================================================
// 1. Seamless `Arc`-Backed `PlaneF32` & Content-Addressed LRU Cook Cache
// ============================================================================

#[derive(Debug, Clone)]
pub struct PlaneF32 {
    pub width: usize,
    pub height: usize,
    /// Linear RGBA floats (`[r, g, b, a]`; for grayscale planes `r == g == b`, `a == 1.0`).
    pub pixels: Vec<[f32; 4]>,
    pub is_gray: bool,
}

impl PlaneF32 {
    pub fn new_solid(width: usize, height: usize, color: [f32; 4], is_gray: bool) -> Self {
        Self {
            width,
            height,
            pixels: vec![color; width.saturating_mul(height)],
            is_gray,
        }
    }

    #[inline]
    pub fn byte_size(&self) -> usize {
        self.pixels.len().saturating_mul(16)
    }

    #[inline]
    pub fn at_wrap(&self, x: i32, y: i32) -> [f32; 4] {
        if self.width == 0 || self.height == 0 || self.pixels.is_empty() {
            return [0.0, 0.0, 0.0, 1.0];
        }
        let wx = x.rem_euclid(self.width as i32) as usize;
        let wy = y.rem_euclid(self.height as i32) as usize;
        self.pixels[wy * self.width + wx]
    }

    #[inline]
    pub fn gray_wrap(&self, x: i32, y: i32) -> f32 {
        let p = self.at_wrap(x, y);
        if self.is_gray {
            p[0]
        } else {
            linear_luma([p[0], p[1], p[2]])
        }
    }

    #[inline]
    pub fn sample_bilinear_wrap(&self, u: f32, v: f32) -> [f32; 4] {
        let w = self.width as f32;
        let h = self.height as f32;
        let fx = u.rem_euclid(1.0) * w - 0.5;
        let fy = v.rem_euclid(1.0) * h - 0.5;
        let x0 = fx.floor() as i32;
        let y0 = fy.floor() as i32;
        let tx = fx - fx.floor();
        let ty = fy - fy.floor();
        let c00 = self.at_wrap(x0, y0);
        let c10 = self.at_wrap(x0 + 1, y0);
        let c01 = self.at_wrap(x0, y0 + 1);
        let c11 = self.at_wrap(x0 + 1, y0 + 1);
        let mut out = [0.0_f32; 4];
        for k in 0..4 {
            let top = c00[k] + (c10[k] - c00[k]) * tx;
            let bot = c01[k] + (c11[k] - c01[k]) * tx;
            out[k] = top + (bot - top) * ty;
        }
        out
    }

    pub fn to_texture2d(&self) -> Arc<Texture2D> {
        Arc::new(Texture2D {
            width: self.width,
            height: self.height,
            pixels: self.pixels.clone(),
        })
    }

    pub fn to_linear_image(&self) -> LinearImageF32 {
        LinearImageF32 {
            width: self.width as u32,
            height: self.height as u32,
            pixels: self.pixels.clone(),
        }
    }

    pub fn from_linear_image(img: &LinearImageF32, is_gray: bool) -> Self {
        Self {
            width: img.width as usize,
            height: img.height as usize,
            pixels: img.pixels.clone(),
            is_gray,
        }
    }

    /// Encodes this plane to PNG (8-bit with 8×8 Bayer ordered dithering, or true 16-bit PNG).
    pub fn encode_png(&self, is_srgb: bool, bit_depth_16: bool) -> ZStudioResult<Vec<u8>> {
        if bit_depth_16 {
            if !is_srgb {
                let mut out = Vec::with_capacity(self.width * self.height * 4);
                {
                    let mut enc = png::Encoder::new(&mut out, self.width as u32, self.height as u32);
                    enc.set_color(png::ColorType::Rgba);
                    enc.set_depth(png::BitDepth::Sixteen);
                    let mut writer = enc
                        .write_header()
                        .map_err(|e| ZStudioError::encode(format!("16-bit data PNG header: {e}")))?;
                    let mut raw = Vec::with_capacity(self.pixels.len() * 8);
                    for p in &self.pixels {
                        for &c in p {
                            let u = (c.clamp(0.0, 1.0) * 65535.0 + 0.5) as u16;
                            raw.extend_from_slice(&u.to_be_bytes());
                        }
                    }
                    writer
                        .write_image_data(&raw)
                        .map_err(|e| ZStudioError::encode(format!("16-bit data PNG write: {e}")))?;
                }
                return Ok(out);
            }
            return self.to_linear_image().encode_png_16bit();
        }

        let mut rgba = vec![0u8; self.width * self.height * 4];
        for y in 0..self.height {
            let by = (y & 7) * 8;
            for x in 0..self.width {
                let dither = (f32::from(BAYER_8X8[by + (x & 7)]) / 64.0 - 0.5) / 255.0;
                let idx = y * self.width + x;
                let p = self.pixels[idx];
                let o = idx * 4;
                for k in 0..3 {
                    let v = if is_srgb {
                        linear_to_srgb(p[k].clamp(0.0, 1.0))
                    } else {
                        p[k].clamp(0.0, 1.0)
                    };
                    rgba[o + k] = ((v + dither).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                }
                rgba[o + 3] = (p[3].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
        RgbaImage::from_raw(self.width as u32, self.height as u32, rgba)?.encode_png()
    }
}

/// Content-addressed byte-budgeted LRU cache for deterministic DAG cooking (`Arc`-shared planes).
pub struct MaterialCookCache {
    entries: HashMap<u64, (Arc<PlaneF32>, u64)>,
    order: VecDeque<(u64, u64)>,
    used_bytes: usize,
    max_bytes: usize,
    tick: u64,
    pub hits: u64,
    pub misses: u64,
}

impl Default for MaterialCookCache {
    fn default() -> Self {
        Self::new(DEFAULT_MATERIAL_CACHE_BYTES)
    }
}

impl MaterialCookCache {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            used_bytes: 0,
            max_bytes: max_bytes.max(4 * 1024 * 1024),
            tick: 0,
            hits: 0,
            misses: 0,
        }
    }

    pub fn get(&mut self, key: u64) -> Option<Arc<PlaneF32>> {
        if let Some((plane, stamp)) = self.entries.get_mut(&key) {
            self.tick = self.tick.wrapping_add(1);
            *stamp = self.tick;
            self.order.push_back((self.tick, key));
            self.hits += 1;
            return Some(Arc::clone(plane));
        }
        self.misses += 1;
        None
    }

    pub fn insert(&mut self, key: u64, plane: Arc<PlaneF32>) {
        let bytes = plane.byte_size();
        if bytes > self.max_bytes {
            return;
        }
        if let Some((old, _)) = self.entries.remove(&key) {
            self.used_bytes = self.used_bytes.saturating_sub(old.byte_size());
        }
        while self.used_bytes.saturating_add(bytes) > self.max_bytes {
            let Some((stamp, ev_key)) = self.order.pop_front() else {
                break;
            };
            if let Some((_, cur_stamp)) = self.entries.get(&ev_key)
                && *cur_stamp == stamp
                && let Some((evicted, _)) = self.entries.remove(&ev_key)
            {
                self.used_bytes = self.used_bytes.saturating_sub(evicted.byte_size());
            }
        }
        self.tick = self.tick.wrapping_add(1);
        self.used_bytes = self.used_bytes.saturating_add(bytes);
        self.entries.insert(key, (plane, self.tick));
        self.order.push_back((self.tick, key));
        if self.order.len() > self.entries.len().saturating_mul(2).max(64) {
            self.order
                .retain(|(st, k)| self.entries.get(k).is_some_and(|(_, cur)| cur == st));
        }
    }
}

// ============================================================================
// 2. Declarative Material Graph IR & Atomic Node Descriptors
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PbrChannelUsage {
    BaseColor,
    Normal,
    Roughness,
    Metallic,
    AmbientOcclusion,
    Height,
    Emissive,
    Opacity,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FbmStyle {
    #[default]
    Standard,
    Ridged,
    Billow,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistanceMetric {
    #[default]
    Euclidean,
    Manhattan,
    Chebyshev,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoronoiMode {
    #[default]
    F1,
    F2,
    F2MinusF1,
    CellId,
    EdgeBevel,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TilePatternKind {
    #[default]
    Brick,
    Hex,
    Herringbone,
    BasketWeave,
    Checker,
    Dots,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FxStampShape {
    #[default]
    Disc,
    Square,
    Paraboloid,
    Gaussian,
    Pyramid,
    Thorn,
    Capsule,
    Hemisphere,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FxScatterBlend {
    #[default]
    Max,
    Add,
    Alpha,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlopeBlurMode {
    #[default]
    Blur,
    Min,
    Max,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NormalCombineMode {
    #[default]
    Rnm,
    Udn,
    Whiteout,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FloodFillMode {
    #[default]
    Distance,
    Bevel,
    RandomGray,
    RandomColor,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelSource {
    #[default]
    AR,
    AG,
    AB,
    AA,
    BR,
    BG,
    BB,
    BA,
    Zero,
    One,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ColorRampStop {
    pub pos: f32,
    pub color: [f32; 4],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum MatNodeOp {
    UniformColor {
        color: [f32; 4],
    },
    UniformGray {
        value: f32,
    },
    PerlinNoise {
        #[serde(default = "def_u32_8")]
        scale: u32,
        #[serde(default = "def_u8_4")]
        octaves: u8,
        #[serde(default = "def_f32_half")]
        persistence: f32,
        #[serde(default = "def_f32_2")]
        lacunarity: f32,
        #[serde(default)]
        seed_offset: u32,
    },
    SimplexFbm {
        #[serde(default = "def_u32_6")]
        scale: u32,
        #[serde(default = "def_u8_5")]
        octaves: u8,
        #[serde(default = "def_f32_half")]
        persistence: f32,
        #[serde(default)]
        style: FbmStyle,
        #[serde(default)]
        seed_offset: u32,
    },
    VoronoiCells {
        #[serde(default = "def_u32_8")]
        scale: u32,
        #[serde(default = "def_f32_085")]
        jitter: f32,
        #[serde(default)]
        metric: DistanceMetric,
        #[serde(default)]
        mode: VoronoiMode,
        #[serde(default)]
        seed_offset: u32,
    },
    AnisotropicNoise {
        #[serde(default = "def_u32_4")]
        scale_x: u32,
        #[serde(default = "def_u32_48")]
        scale_y: u32,
        #[serde(default = "def_u8_4")]
        octaves: u8,
        #[serde(default)]
        angle_deg: f32,
        #[serde(default)]
        seed_offset: u32,
    },
    TilePattern {
        #[serde(default)]
        pattern: TilePatternKind,
        #[serde(default = "def_u32_8")]
        rows: u32,
        #[serde(default = "def_u32_4")]
        cols: u32,
        #[serde(default = "def_f32_half")]
        stagger: f32,
        #[serde(default = "def_f32_005")]
        mortar_x: f32,
        #[serde(default = "def_f32_008")]
        mortar_y: f32,
        #[serde(default = "def_f32_006")]
        bevel: f32,
        #[serde(default = "def_f32_02")]
        luma_vary: f32,
        #[serde(default)]
        tilt_vary: f32,
        #[serde(default)]
        seed_offset: u32,
    },
    FxMapScatter {
        #[serde(default = "def_u32_64")]
        count: u32,
        #[serde(default)]
        shape: FxStampShape,
        #[serde(default = "def_f32_006")]
        size_min: f32,
        #[serde(default = "def_f32_018")]
        size_max: f32,
        #[serde(default = "def_f32_1")]
        aspect: f32,
        #[serde(default = "def_f32_360")]
        rotation_jitter_deg: f32,
        #[serde(default = "def_f32_04")]
        opacity_min: f32,
        #[serde(default = "def_f32_1")]
        opacity_max: f32,
        #[serde(default)]
        blend: FxScatterBlend,
        #[serde(default)]
        seed_offset: u32,
    },
    Blend {
        bg: String,
        fg: String,
        #[serde(default)]
        mask: Option<String>,
        #[serde(default)]
        mode: BlendMode,
        #[serde(default = "def_f32_1")]
        opacity: f32,
    },
    HeightBlend {
        bg: String,
        fg: String,
        bg_height: String,
        fg_height: String,
        #[serde(default = "def_f32_075")]
        contrast: f32,
        #[serde(default)]
        offset: f32,
    },
    Blur {
        input: String,
        #[serde(default = "def_f32_4")]
        radius: f32,
    },
    DirectionalBlur {
        input: String,
        #[serde(default = "def_f32_8")]
        radius: f32,
        #[serde(default)]
        angle_deg: f32,
    },
    SlopeBlur {
        input: String,
        slope: String,
        #[serde(default = "def_f32_4")]
        intensity: f32,
        #[serde(default = "def_u8_6")]
        samples: u8,
        #[serde(default)]
        mode: SlopeBlurMode,
    },
    Warp {
        input: String,
        gradient: String,
        #[serde(default = "def_f32_004")]
        intensity: f32,
    },
    DirectionalWarp {
        input: String,
        intensity_map: String,
        #[serde(default = "def_f32_006")]
        intensity: f32,
        #[serde(default)]
        angle_deg: f32,
    },
    Levels {
        input: String,
        #[serde(default)]
        in_low: f32,
        #[serde(default = "def_f32_half")]
        in_mid: f32,
        #[serde(default = "def_f32_1")]
        in_high: f32,
        #[serde(default)]
        out_low: f32,
        #[serde(default = "def_f32_1")]
        out_high: f32,
        #[serde(default)]
        invert: bool,
    },
    HistogramScan {
        input: String,
        #[serde(default = "def_f32_half")]
        position: f32,
        #[serde(default = "def_f32_06")]
        contrast: f32,
        #[serde(default)]
        invert: bool,
    },
    GradientMap {
        input: String,
        stops: Vec<ColorRampStop>,
        #[serde(default = "def_true")]
        smooth: bool,
    },
    HeightToNormal {
        input: String,
        #[serde(default = "def_f32_4")]
        intensity: f32,
        #[serde(default)]
        directx_y: bool,
        #[serde(default = "def_true")]
        scharr: bool,
    },
    NormalCombine {
        base: String,
        detail: String,
        #[serde(default)]
        mode: NormalCombineMode,
        #[serde(default = "def_f32_1")]
        strength: f32,
    },
    HeightToAo {
        input: String,
        #[serde(default = "def_f32_12")]
        radius_px: f32,
        #[serde(default = "def_f32_1")]
        strength: f32,
        #[serde(default = "def_u8_12")]
        directions: u8,
    },
    CurvatureFromNormal {
        input: String,
        #[serde(default = "def_f32_2")]
        intensity: f32,
        #[serde(default)]
        smooth_radius: f32,
    },
    NormalToHeight {
        input: String,
        #[serde(default = "def_f32_1")]
        strength: f32,
    },
    FloodFill {
        input: String,
        #[serde(default = "def_f32_half")]
        threshold: f32,
        #[serde(default)]
        mode: FloodFillMode,
        #[serde(default)]
        seed_offset: u32,
    },
    ChannelsShuffle {
        input_a: String,
        #[serde(default)]
        input_b: Option<String>,
        #[serde(default)]
        r: ChannelSource,
        #[serde(default = "def_ch_ag")]
        g: ChannelSource,
        #[serde(default = "def_ch_ab")]
        b: ChannelSource,
        #[serde(default = "def_ch_one")]
        a: ChannelSource,
    },
}

fn def_u32_4() -> u32 { 4 }
fn def_u32_6() -> u32 { 6 }
fn def_u32_8() -> u32 { 8 }
fn def_u32_48() -> u32 { 48 }
fn def_u32_64() -> u32 { 64 }
fn def_u8_4() -> u8 { 4 }
fn def_u8_5() -> u8 { 5 }
fn def_u8_6() -> u8 { 6 }
fn def_u8_12() -> u8 { 12 }
fn def_f32_half() -> f32 { 0.5 }
fn def_f32_1() -> f32 { 1.0 }
fn def_f32_2() -> f32 { 2.0 }
fn def_f32_4() -> f32 { 4.0 }
fn def_f32_8() -> f32 { 8.0 }
fn def_f32_12() -> f32 { 12.0 }
fn def_f32_360() -> f32 { 360.0 }
fn def_f32_004() -> f32 { 0.04 }
fn def_f32_005() -> f32 { 0.05 }
fn def_f32_006() -> f32 { 0.06 }
fn def_f32_008() -> f32 { 0.08 }
fn def_f32_018() -> f32 { 0.18 }
fn def_f32_02() -> f32 { 0.2 }
fn def_f32_04() -> f32 { 0.4 }
fn def_f32_06() -> f32 { 0.6 }
fn def_f32_075() -> f32 { 0.75 }
fn def_f32_085() -> f32 { 0.85 }
fn def_true() -> bool { true }
fn def_ch_ag() -> ChannelSource { ChannelSource::AG }
fn def_ch_ab() -> ChannelSource { ChannelSource::AB }
fn def_ch_one() -> ChannelSource { ChannelSource::One }

impl MatNodeOp {
    /// Lists all upstream node IDs referenced by this op (for Kahn topological ordering).
    pub fn input_ids(&self) -> Vec<&str> {
        match self {
            Self::UniformColor { .. }
            | Self::UniformGray { .. }
            | Self::PerlinNoise { .. }
            | Self::SimplexFbm { .. }
            | Self::VoronoiCells { .. }
            | Self::AnisotropicNoise { .. }
            | Self::TilePattern { .. }
            | Self::FxMapScatter { .. } => Vec::new(),
            Self::Blend { bg, fg, mask, .. } => {
                let mut v = vec![bg.as_str(), fg.as_str()];
                if let Some(m) = mask {
                    v.push(m.as_str());
                }
                v
            }
            Self::HeightBlend {
                bg,
                fg,
                bg_height,
                fg_height,
                ..
            } => vec![bg.as_str(), fg.as_str(), bg_height.as_str(), fg_height.as_str()],
            Self::SlopeBlur { input, slope, .. } => vec![input.as_str(), slope.as_str()],
            Self::Warp { input, gradient, .. } => vec![input.as_str(), gradient.as_str()],
            Self::DirectionalWarp {
                input,
                intensity_map,
                ..
            } => vec![input.as_str(), intensity_map.as_str()],
            Self::NormalCombine { base, detail, .. } => vec![base.as_str(), detail.as_str()],
            Self::ChannelsShuffle { input_a, input_b, .. } => {
                let mut v = vec![input_a.as_str()];
                if let Some(b) = input_b {
                    v.push(b.as_str());
                }
                v
            }
            Self::Blur { input, .. }
            | Self::DirectionalBlur { input, .. }
            | Self::Levels { input, .. }
            | Self::HistogramScan { input, .. }
            | Self::GradientMap { input, .. }
            | Self::HeightToNormal { input, .. }
            | Self::HeightToAo { input, .. }
            | Self::CurvatureFromNormal { input, .. }
            | Self::NormalToHeight { input, .. }
            | Self::FloodFill { input, .. } => vec![input.as_str()],
        }
    }

    /// True for deterministic filters whose outputs do not depend on `graph.seed` (MaterialCraft optimization).
    pub const fn is_seed_independent(&self) -> bool {
        !matches!(
            self,
            Self::PerlinNoise { .. }
                | Self::SimplexFbm { .. }
                | Self::VoronoiCells { .. }
                | Self::AnisotropicNoise { .. }
                | Self::TilePattern { .. }
                | Self::FxMapScatter { .. }
                | Self::FloodFill { .. }
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatNodeSpec {
    pub id: String,
    #[serde(flatten)]
    pub op: MatNodeOp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MaterialGraphSpec {
    #[serde(default = "default_graph_name")]
    pub name: String,
    #[serde(default = "default_graph_dim")]
    pub size: u32,
    #[serde(default = "default_graph_seed")]
    pub seed: u32,
    pub nodes: Vec<MatNodeSpec>,
    pub outputs: BTreeMap<PbrChannelUsage, String>,
}

fn default_graph_name() -> String {
    "zenko_material".into()
}
fn default_graph_dim() -> u32 {
    DEFAULT_MATERIAL_MAP_DIM
}
fn default_graph_seed() -> u32 {
    42
}

/// Complete cooked PBR material map set produced by either a `MaterialGraphSpec` or `extract_pbr_from_photo`.
#[derive(Debug, Clone)]
pub struct BakedMaterialSet {
    pub name: String,
    pub map_width: usize,
    pub map_height: usize,
    pub base_color: Arc<PlaneF32>,
    pub normal: Arc<PlaneF32>,
    pub roughness: Arc<PlaneF32>,
    pub metallic: Arc<PlaneF32>,
    pub ao: Arc<PlaneF32>,
    pub height: Arc<PlaneF32>,
    pub emissive: Option<Arc<PlaneF32>>,
    pub opacity: Option<Arc<PlaneF32>>,
}

impl BakedMaterialSet {
    /// Builds a glTF 2.0 packed ORM (`R=AO, G=Roughness, B=Metallic, A=1.0`) `Texture2D`.
    pub fn pack_gltf_orm_texture(&self) -> Arc<Texture2D> {
        let n = self.map_width * self.map_height;
        let mut pixels = Vec::with_capacity(n);
        for i in 0..n {
            let ao = self.ao.pixels[i][0].clamp(0.0, 1.0);
            let rough = self.roughness.pixels[i][0].clamp(0.04, 1.0);
            let metal = self.metallic.pixels[i][0].clamp(0.0, 1.0);
            pixels.push([ao, rough, metal, 1.0]);
        }
        Arc::new(Texture2D {
            width: self.map_width,
            height: self.map_height,
            pixels,
        })
    }

    /// Builds a BaseColor + Opacity `Texture2D`.
    pub fn base_color_with_opacity_texture(&self) -> Arc<Texture2D> {
        let n = self.map_width * self.map_height;
        let mut pixels = Vec::with_capacity(n);
        for i in 0..n {
            let c = self.base_color.pixels[i];
            let a = self
                .opacity
                .as_ref()
                .map_or(c[3], |op| op.pixels[i][0])
                .clamp(0.0, 1.0);
            pixels.push([c[0], c[1], c[2], a]);
        }
        Arc::new(Texture2D {
            width: self.map_width,
            height: self.map_height,
            pixels,
        })
    }
}

// ============================================================================
// 3. Pure-Rust Deterministic Hash & Seamless Tileable Generators
// ============================================================================

#[inline]
fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

#[inline]
fn hash2_u32(x: i32, y: i32, seed: u32) -> u32 {
    hash_u32(
        (x as u32).wrapping_mul(374_761_393)
            ^ (y as u32).wrapping_mul(668_265_263)
            ^ seed.wrapping_mul(2_246_822_519),
    )
}

#[inline]
fn hash2_f32(x: i32, y: i32, seed: u32) -> f32 {
    (hash2_u32(x, y, seed) >> 8) as f32 / 16_777_216.0
}

#[inline]
fn fade5(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// 16 unit-circle gradient vectors for zero-trig periodic Perlin noise.
const PERLIN_GRAD16: [(f32, f32); 16] = [
    (1.0, 0.0),
    (0.923_879_5, 0.382_683_43),
    (0.707_106_77, 0.707_106_77),
    (0.382_683_43, 0.923_879_5),
    (0.0, 1.0),
    (-0.382_683_43, 0.923_879_5),
    (-0.707_106_77, 0.707_106_77),
    (-0.923_879_5, 0.382_683_43),
    (-1.0, 0.0),
    (-0.923_879_5, -0.382_683_43),
    (-0.707_106_77, -0.707_106_77),
    (-0.382_683_43, -0.923_879_5),
    (0.0, -1.0),
    (0.382_683_43, -0.923_879_5),
    (0.707_106_77, -0.707_106_77),
    (0.923_879_5, -0.382_683_43),
];

/// Exact periodic 2D gradient Perlin noise tiling cleanly at integer period `(px, py)` (zero trig!).
#[inline]
fn periodic_perlin_2d(u: f32, v: f32, px: i32, py: i32, seed: u32) -> f32 {
    let p_x = px.max(1);
    let p_y = py.max(1);
    let x = u * p_x as f32;
    let y = v * p_y as f32;
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;

    let wx0 = ix.rem_euclid(p_x);
    let wx1 = if wx0 + 1 == p_x { 0 } else { wx0 + 1 };
    let wy0 = iy.rem_euclid(p_y);
    let wy1 = if wy0 + 1 == p_y { 0 } else { wy0 + 1 };

    let grad = |wx: i32, wy: i32, dx: f32, dy: f32| -> f32 {
        let (gx, gy) = PERLIN_GRAD16[(hash2_u32(wx, wy, seed) >> 28) as usize];
        gx * dx + gy * dy
    };

    let n00 = grad(wx0, wy0, fx, fy);
    let n10 = grad(wx1, wy0, fx - 1.0, fy);
    let n01 = grad(wx0, wy1, fx, fy - 1.0);
    let n11 = grad(wx1, wy1, fx - 1.0, fy - 1.0);
    let sx = fade5(fx);
    let sy = fade5(fy);
    let top = n00 + (n10 - n00) * sx;
    let bot = n01 + (n11 - n01) * sx;
    (top + (bot - top) * sy) * 0.7071 + 0.5
}

fn eval_perlin_noise(
    w: usize,
    h: usize,
    scale: u32,
    octaves: u8,
    persistence: f32,
    lacunarity: f32,
    seed: u32,
) -> PlaneF32 {
    let base_p = scale.clamp(1, 256) as f32;
    let octs = octaves.clamp(1, 8) as usize;
    let pers = persistence.clamp(0.1, 0.95);
    let lac = lacunarity.clamp(1.2, 4.0).round().max(2.0);
    let mut oct_params = [(1i32, 1.0_f32, 0u32); 8];
    let mut amp = 1.0_f32;
    let mut freq = base_p;
    let mut norm = 0.0_f32;
    for (o, slot) in oct_params.iter_mut().enumerate().take(octs) {
        *slot = ((freq.round() as i32).max(1), amp, seed.wrapping_add((o as u32) * 97));
        norm += amp;
        amp *= pers;
        freq *= lac;
    }
    let inv_norm = 1.0 / norm.max(1e-6);
    let inv_w = 1.0 / w.max(1) as f32;
    let inv_h = 1.0 / h.max(1) as f32;
    let mut pixels = vec![[0.0, 0.0, 0.0, 1.0]; w * h];

    crate::darkroom::par_for_rows(&mut pixels, w, 64, |y, dst_row| {
        let v = (y as f32 + 0.5) * inv_h;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let u = (x as f32 + 0.5) * inv_w;
            let mut sum = 0.0_f32;
            for &(p, a, s) in &oct_params[..octs] {
                sum += a * periodic_perlin_2d(u, v, p, p, s);
            }
            let val = (sum * inv_norm).clamp(0.0, 1.0);
            *slot = [val, val, val, 1.0];
        }
    });
    PlaneF32 {
        width: w,
        height: h,
        pixels,
        is_gray: true,
    }
}

fn eval_simplex_fbm(
    w: usize,
    h: usize,
    scale: u32,
    octaves: u8,
    persistence: f32,
    style: FbmStyle,
    seed: u32,
) -> PlaneF32 {
    let base_p = scale.clamp(1, 256) as i32;
    let octs = octaves.clamp(1, 8) as usize;
    let pers = persistence.clamp(0.1, 0.95);
    let mut oct_params = [(1i32, 1.0_f32, 0u32); 8];
    let mut amp = 1.0_f32;
    let mut p = base_p;
    let mut norm = 0.0_f32;
    for (o, slot) in oct_params.iter_mut().enumerate().take(octs) {
        *slot = (p, amp, seed.wrapping_add((o as u32) * 131));
        norm += amp;
        amp *= pers;
        p = (p.saturating_mul(2)).min(512);
    }
    let inv_norm = 1.0 / norm.max(1e-6);
    let inv_w = 1.0 / w.max(1) as f32;
    let inv_h = 1.0 / h.max(1) as f32;
    let mut pixels = vec![[0.0, 0.0, 0.0, 1.0]; w * h];

    crate::darkroom::par_for_rows(&mut pixels, w, 64, |y, dst_row| {
        let v = (y as f32 + 0.5) * inv_h;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let u = (x as f32 + 0.5) * inv_w;
            let mut sum = 0.0_f32;
            for &(op, a, s) in &oct_params[..octs] {
                let n_raw = periodic_perlin_2d(u, v, op, op, s);
                let signed = (n_raw * 2.0 - 1.0).clamp(-1.0, 1.0);
                let shaped = match style {
                    FbmStyle::Standard => n_raw,
                    FbmStyle::Ridged => (1.0 - signed.abs()).powi(2),
                    FbmStyle::Billow => signed.abs(),
                };
                sum += a * shaped;
            }
            let val = (sum * inv_norm).clamp(0.0, 1.0);
            *slot = [val, val, val, 1.0];
        }
    });
    PlaneF32 {
        width: w,
        height: h,
        pixels,
        is_gray: true,
    }
}

fn eval_voronoi_cells(
    w: usize,
    h: usize,
    scale: u32,
    jitter: f32,
    metric: DistanceMetric,
    mode: VoronoiMode,
    seed: u32,
) -> PlaneF32 {
    let p = scale.clamp(1, 128) as i32;
    let pu = p as usize;
    let jit = jitter.clamp(0.0, 1.0);
    // Precompute cell jitter points & IDs ONCE for the `p x p` periodic grid (zero per-pixel hashes!).
    let mut cell_pts = vec![(0.5_f32, 0.5_f32, 0.0_f32); pu * pu];
    for cy in 0..pu {
        for cx in 0..pu {
            let jx = 0.5 + (hash2_f32(cx as i32, cy as i32, seed) - 0.5) * jit;
            let jy = 0.5 + (hash2_f32(cx as i32, cy as i32, seed.wrapping_add(7919)) - 0.5) * jit;
            let cid = (hash2_u32(cx as i32, cy as i32, seed.wrapping_add(313)) >> 8) as f32
                / 16_777_216.0;
            cell_pts[cy * pu + cx] = (jx, jy, cid);
        }
    }

    let inv_w = (p as f32) / w.max(1) as f32;
    let inv_h = (p as f32) / h.max(1) as f32;
    let pts_ref: &[(f32, f32, f32)] = &cell_pts;
    let mut pixels = vec![[0.0, 0.0, 0.0, 1.0]; w * h];

    crate::darkroom::par_for_rows(&mut pixels, w, 64, |y, dst_row| {
        let fy_g = (y as f32 + 0.5) * inv_h;
        let iy = fy_g.floor() as i32;
        let cy_wrap = [
            (iy - 1).rem_euclid(p) as usize * pu,
            iy.rem_euclid(p) as usize * pu,
            (iy + 1).rem_euclid(p) as usize * pu,
        ];
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let fx_g = (x as f32 + 0.5) * inv_w;
            let ix = fx_g.floor() as i32;
            let cx_wrap = [
                (ix - 1).rem_euclid(p) as usize,
                ix.rem_euclid(p) as usize,
                (ix + 1).rem_euclid(p) as usize,
            ];
            let mut d1 = 1e9_f32;
            let mut d2 = 1e9_f32;
            let mut best_cid = 0.0_f32;

            for (dy_i, &cy_off) in cy_wrap.iter().enumerate() {
                let ny_base = (iy + dy_i as i32 - 1) as f32 - fy_g;
                for (dx_i, &cx_u) in cx_wrap.iter().enumerate() {
                    let (jx, jy, cid) = pts_ref[cy_off + cx_u];
                    let rx = (ix + dx_i as i32 - 1) as f32 + jx - fx_g;
                    let ry = ny_base + jy;
                    // For Euclidean metric compare squared distance inside 3x3 loop (zero `hypot`!).
                    let dist = match metric {
                        DistanceMetric::Euclidean => rx * rx + ry * ry,
                        DistanceMetric::Manhattan => rx.abs() + ry.abs(),
                        DistanceMetric::Chebyshev => rx.abs().max(ry.abs()),
                    };
                    if dist < d1 {
                        d2 = d1;
                        d1 = dist;
                        best_cid = cid;
                    } else if dist < d2 {
                        d2 = dist;
                    }
                }
            }

            let val = match mode {
                VoronoiMode::CellId => best_cid,
                VoronoiMode::F1 => {
                    let r1 = if matches!(metric, DistanceMetric::Euclidean) {
                        d1.sqrt()
                    } else {
                        d1
                    };
                    r1.clamp(0.0, 1.0)
                }
                VoronoiMode::F2 => {
                    let r2 = if matches!(metric, DistanceMetric::Euclidean) {
                        d2.sqrt()
                    } else {
                        d2
                    };
                    (r2 * 0.7).clamp(0.0, 1.0)
                }
                VoronoiMode::F2MinusF1 => {
                    let (r1, r2) = if matches!(metric, DistanceMetric::Euclidean) {
                        (d1.sqrt(), d2.sqrt())
                    } else {
                        (d1, d2)
                    };
                    (r2 - r1).clamp(0.0, 1.0)
                }
                VoronoiMode::EdgeBevel => {
                    let (r1, r2) = if matches!(metric, DistanceMetric::Euclidean) {
                        (d1.sqrt(), d2.sqrt())
                    } else {
                        (d1, d2)
                    };
                    ((r2 - r1) * 3.5).clamp(0.0, 1.0)
                }
            };
            *slot = [val, val, val, 1.0];
        }
    });
    PlaneF32 {
        width: w,
        height: h,
        pixels,
        is_gray: true,
    }
}

fn eval_anisotropic_noise(
    w: usize,
    h: usize,
    scale_x: u32,
    scale_y: u32,
    octaves: u8,
    angle_deg: f32,
    seed: u32,
) -> PlaneF32 {
    let sx = scale_x.clamp(1, 256) as i32;
    let sy = scale_y.clamp(1, 256) as i32;
    let octs = octaves.clamp(1, 6) as usize;
    let rot90 = ((angle_deg / 90.0).round() as i32).rem_euclid(2) == 1;
    let (mut px, mut py) = if rot90 { (sy, sx) } else { (sx, sy) };
    let mut oct_params = [(1i32, 1i32, 1.0_f32, 0u32); 6];
    let mut amp = 1.0_f32;
    let mut norm = 0.0_f32;
    for (o, slot) in oct_params.iter_mut().enumerate().take(octs) {
        *slot = (px, py, amp, seed.wrapping_add((o as u32) * 53));
        norm += amp;
        amp *= 0.5;
        px = (px.saturating_mul(2)).min(512);
        py = (py.saturating_mul(2)).min(512);
    }
    let inv_norm = 1.0 / norm.max(1e-6);
    let inv_w = 1.0 / w.max(1) as f32;
    let inv_h = 1.0 / h.max(1) as f32;
    let mut pixels = vec![[0.0, 0.0, 0.0, 1.0]; w * h];

    crate::darkroom::par_for_rows(&mut pixels, w, 64, |y, dst_row| {
        let v = (y as f32 + 0.5) * inv_h;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let u = (x as f32 + 0.5) * inv_w;
            let mut sum = 0.0_f32;
            for &(opx, opy, a, s) in &oct_params[..octs] {
                sum += a * periodic_perlin_2d(u, v, opx, opy, s);
            }
            let val = (sum * inv_norm).clamp(0.0, 1.0);
            *slot = [val, val, val, 1.0];
        }
    });
    PlaneF32 {
        width: w,
        height: h,
        pixels,
        is_gray: true,
    }
}

#[allow(clippy::too_many_arguments)]
fn eval_tile_pattern(
    w: usize,
    h: usize,
    pattern: TilePatternKind,
    rows: u32,
    cols: u32,
    stagger: f32,
    mortar_x: f32,
    mortar_y: f32,
    bevel: f32,
    luma_vary: f32,
    tilt_vary: f32,
    seed: u32,
) -> PlaneF32 {
    let r_cnt = rows.clamp(1, 128) as i32;
    let c_cnt = cols.clamp(1, 128) as i32;
    let mx = mortar_x.clamp(0.0, 0.45);
    let my = mortar_y.clamp(0.0, 0.45);
    let inv_bev = 1.0 / bevel.clamp(0.002, 0.45);
    let lv = luma_vary.clamp(0.0, 0.8);
    let tv = tilt_vary.clamp(0.0, 0.5);
    let inv_w = 1.0 / w.max(1) as f32;
    let inv_h = 1.0 / h.max(1) as f32;
    let mut pixels = vec![[0.0, 0.0, 0.0, 1.0]; w * h];

    let smooth01 = |t: f32| {
        let c = t.clamp(0.0, 1.0);
        c * c * (3.0 - 2.0 * c)
    };

    crate::darkroom::par_for_rows(&mut pixels, w, 64, |y, dst_row| {
        let v = (y as f32 + 0.5) * inv_h;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let u = (x as f32 + 0.5) * inv_w;
            let val = match pattern {
                TilePatternKind::Brick => {
                    let yf = v * r_cnt as f32;
                    let yi = (yf.floor() as i32).rem_euclid(r_cnt);
                    let xf = u * c_cnt as f32 + if yi & 1 == 1 { stagger } else { 0.0 };
                    let xi = (xf.floor() as i32).rem_euclid(c_cnt);
                    let lx = xf.rem_euclid(1.0);
                    let ly = yf.rem_euclid(1.0);
                    let ex = lx.min(1.0 - lx);
                    let ey = ly.min(1.0 - ly);
                    let bx = smooth01((ex - mx * 0.5) * inv_bev);
                    let by = smooth01((ey - my * 0.5) * inv_bev);
                    let mask = bx * by;
                    let cell_rnd = hash2_f32(xi, yi, seed);
                    let tilt = ((lx - 0.5) * (hash2_f32(xi, yi, seed + 17) - 0.5)
                        + (ly - 0.5) * (hash2_f32(xi, yi, seed + 41) - 0.5))
                        * tv;
                    (mask * (1.0 - lv * (1.0 - cell_rnd) + tilt)).clamp(0.0, 1.0)
                }
                TilePatternKind::Checker => {
                    let xi = (u * c_cnt as f32).floor() as i32;
                    let yi = (v * r_cnt as f32).floor() as i32;
                    if (xi + yi) & 1 == 0 { 1.0 } else { 0.0 }
                }
                TilePatternKind::Dots => {
                    let fx = (u * c_cnt as f32).rem_euclid(1.0) - 0.5;
                    let fy = (v * r_cnt as f32).rem_euclid(1.0) - 0.5;
                    let rad = (0.5 - mx).clamp(0.05, 0.48);
                    smooth01((rad - (fx * fx + fy * fy).sqrt()) * inv_bev)
                }
                TilePatternKind::BasketWeave => {
                    let xf = u * c_cnt as f32;
                    let yf = v * r_cnt as f32;
                    let xi = xf.floor() as i32;
                    let yi = yf.floor() as i32;
                    let lx = xf.rem_euclid(1.0);
                    let ly = yf.rem_euclid(1.0);
                    let horiz = ((xi + yi) & 1) == 0;
                    let (along, across) = if horiz { (lx, ly) } else { (ly, lx) };
                    let band = (across * 2.0).rem_euclid(1.0);
                    let profile = (along * PI).sin().powf(0.45);
                    let gap = smooth01((band.min(1.0 - band) - my * 0.5) * inv_bev);
                    (profile * gap).clamp(0.0, 1.0)
                }
                TilePatternKind::Herringbone => {
                    let xf = u * c_cnt as f32;
                    let yf = v * r_cnt as f32;
                    let xi = xf.floor() as i32;
                    let yi = yf.floor() as i32;
                    let lx = xf.rem_euclid(1.0);
                    let ly = yf.rem_euclid(1.0);
                    let diag = (xi + yi).rem_euclid(2) == 0;
                    let (tx, ty) = if diag { (lx, ly) } else { (ly, 1.0 - lx) };
                    let ex = tx.min(1.0 - tx);
                    let ey = ty.min(1.0 - ty);
                    let m = smooth01((ex - mx * 0.5) * inv_bev) * smooth01((ey - my * 0.5) * inv_bev);
                    let rnd = hash2_f32(xi.rem_euclid(c_cnt), yi.rem_euclid(r_cnt), seed);
                    (m * (1.0 - lv * (1.0 - rnd))).clamp(0.0, 1.0)
                }
                TilePatternKind::Hex => {
                    let yf = v * r_cnt as f32;
                    let yi = yf.floor() as i32;
                    let xf = u * c_cnt as f32;
                    let xi = xf.floor() as i32;
                    let mut d1 = 1e9_f32;
                    let mut d2 = 1e9_f32;
                    let mut best = (0, 0);
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let ny = yi + dy;
                            let nx = xi + dx;
                            let ox = if ny & 1 == 1 { 0.5 } else { 0.0 };
                            let rx = nx as f32 + 0.5 + ox - xf;
                            let ry = (ny as f32 + 0.5 - yf) * 1.1547;
                            let dist2 = rx * rx + ry * ry;
                            if dist2 < d1 {
                                d2 = d1;
                                d1 = dist2;
                                best = (nx.rem_euclid(c_cnt), ny.rem_euclid(r_cnt));
                            } else if dist2 < d2 {
                                d2 = dist2;
                            }
                        }
                    }
                    let edge = d2.sqrt() - d1.sqrt();
                    let mask = smooth01((edge - mx) * inv_bev);
                    let rnd = hash2_f32(best.0, best.1, seed);
                    (mask * (1.0 - lv * (1.0 - rnd))).clamp(0.0, 1.0)
                }
            };
            *slot = [val, val, val, 1.0];
        }
    });

    PlaneF32 {
        width: w,
        height: h,
        pixels,
        is_gray: true,
    }
}

#[inline]
fn eval_fx_stamp_shape(shape: FxStampShape, lx: f32, ly: f32) -> f32 {
    let r2 = lx * lx + ly * ly;
    let r = r2.sqrt();
    match shape {
        FxStampShape::Disc => (1.0 - ((r - 0.85) / 0.15).clamp(0.0, 1.0)).clamp(0.0, 1.0),
        FxStampShape::Square => {
            if lx.abs() <= 1.0 && ly.abs() <= 1.0 {
                1.0
            } else {
                0.0
            }
        }
        FxStampShape::Paraboloid => (1.0 - r2).max(0.0),
        FxStampShape::Gaussian => (-6.0 * r2).exp() * f32::from(r < 1.0),
        FxStampShape::Pyramid => (1.0 - lx.abs().max(ly.abs())).max(0.0),
        FxStampShape::Thorn => (1.0 - r).max(0.0).powi(3),
        FxStampShape::Capsule => {
            let ax = (lx.abs() - 0.55).max(0.0);
            let d = (ax * ax + ly * ly).sqrt() / 0.45;
            (1.0 - d * d).max(0.0)
        }
        FxStampShape::Hemisphere => (1.0 - r2).max(0.0).sqrt(),
    }
}

#[allow(clippy::too_many_arguments)]
fn eval_fx_map_scatter(
    w: usize,
    h: usize,
    count: u32,
    shape: FxStampShape,
    size_min: f32,
    size_max: f32,
    aspect: f32,
    rot_jitter_deg: f32,
    op_min: f32,
    op_max: f32,
    blend: FxScatterBlend,
    seed: u32,
) -> PlaneF32 {
    let n_stamps = count.clamp(1, 2048);
    let s_lo = size_min.clamp(0.005, 0.5);
    let s_hi = size_max.clamp(s_lo, 0.6);
    let asp = aspect.clamp(0.15, 6.0);
    let mut acc = vec![0.0_f32; w * h];

    for i in 0..n_stamps {
        let base = seed.wrapping_add(i.wrapping_mul(1013));
        let cx = hash2_f32(i as i32, 1, base) * w as f32;
        let cy = hash2_f32(i as i32, 2, base) * h as f32;
        let sz = s_lo + (s_hi - s_lo) * hash2_f32(i as i32, 3, base);
        let ang = (hash2_f32(i as i32, 4, base) - 0.5) * rot_jitter_deg.to_radians();
        let op = op_min.clamp(0.0, 1.0)
            + (op_max.clamp(0.0, 1.0) - op_min.clamp(0.0, 1.0)) * hash2_f32(i as i32, 5, base);

        let rx = (sz * 0.5 * w as f32).max(1.5);
        let ry = (rx / asp).max(1.5);
        let rad = rx.max(ry).ceil() as i32;
        let (sa, ca) = ang.sin_cos();

        for dy in -rad..=rad {
            let py = (cy.round() as i32 + dy).rem_euclid(h as i32) as usize;
            let row = py * w;
            for dx in -rad..=rad {
                let px = (cx.round() as i32 + dx).rem_euclid(w as i32) as usize;
                let rx_l = (dx as f32 * ca + dy as f32 * sa) / rx;
                let ry_l = (-dx as f32 * sa + dy as f32 * ca) / ry;
                if rx_l.abs() > 1.0 || ry_l.abs() > 1.0 {
                    continue;
                }
                let s = eval_fx_stamp_shape(shape, rx_l, ry_l) * op;
                if s <= 1e-4 {
                    continue;
                }
                let dst = &mut acc[row + px];
                match blend {
                    FxScatterBlend::Max => *dst = dst.max(s),
                    FxScatterBlend::Add => *dst = (*dst + s).min(1.0),
                    FxScatterBlend::Alpha => *dst = s + *dst * (1.0 - s),
                }
            }
        }
    }

    let pixels = acc.into_iter().map(|v| [v, v, v, 1.0]).collect();
    PlaneF32 {
        width: w,
        height: h,
        pixels,
        is_gray: true,
    }
}

// ============================================================================
// 4. Seamless Periodic Filters, RNM Normal Ops, HBAO, Curvature, Poisson & FloodFill
// ============================================================================

/// Periodic 3-pass separable sliding box blur (Kovesi almost-Gaussian, parallelized & 100% seamless!).
fn periodic_blur_plane(src: &PlaneF32, radius: f32) -> PlaneF32 {
    let r = (radius.round() as usize).clamp(0, 96);
    if r == 0 || src.width == 0 || src.height == 0 {
        return src.clone();
    }
    let w = src.width;
    let h = src.height;
    let pass_r = ((r as f32 * 0.58).round() as usize).max(1);
    let inv = 1.0_f64 / ((pass_r * 2 + 1) as f64);

    let mut cur = src.pixels.clone();
    let mut tmp = vec![[0.0_f32; 4]; w * h];

    for _ in 0..3 {
        // Horizontal periodic sliding window (parallel rows, f64 running sum)
        let cur_ref: &[[f32; 4]] = &cur;
        crate::darkroom::par_for_rows(&mut tmp, w, 64, |y, dst_row| {
            let srow = &cur_ref[y * w..(y + 1) * w];
            let mut sum = [0.0_f64; 4];
            for k in -(pass_r as isize)..=(pass_r as isize) {
                let x = k.rem_euclid(w as isize) as usize;
                let p = srow[x];
                for c in 0..4 {
                    sum[c] += f64::from(p[c]);
                }
            }
            for x in 0..w {
                dst_row[x] = [
                    (sum[0] * inv) as f32,
                    (sum[1] * inv) as f32,
                    (sum[2] * inv) as f32,
                    (sum[3] * inv) as f32,
                ];
                let old_x = (x as isize - pass_r as isize).rem_euclid(w as isize) as usize;
                let new_x = (x as isize + pass_r as isize + 1).rem_euclid(w as isize) as usize;
                let po = srow[old_x];
                let pn = srow[new_x];
                for c in 0..4 {
                    sum[c] += f64::from(pn[c]) - f64::from(po[c]);
                }
            }
        });
        // Vertical periodic sliding window (parallel row-band sweep, 100% cache sequential!)
        let tmp_ref: &[[f32; 4]] = &tmp;
        crate::darkroom::par_for_row_bands(&mut cur, w, 64, |y_start, band| {
            let band_rows = band.len() / w;
            if band_rows == 0 {
                return;
            }
            let mut col_sum = vec![[0.0_f64; 4]; w];
            for k in -(pass_r as isize)..=(pass_r as isize) {
                let cy = (y_start as isize + k).rem_euclid(h as isize) as usize;
                let srow = &tmp_ref[cy * w..(cy + 1) * w];
                for x in 0..w {
                    for c in 0..4 {
                        col_sum[x][c] += f64::from(srow[x][c]);
                    }
                }
            }
            let first_dst = &mut band[0..w];
            for x in 0..w {
                first_dst[x] = [
                    (col_sum[x][0] * inv) as f32,
                    (col_sum[x][1] * inv) as f32,
                    (col_sum[x][2] * inv) as f32,
                    (col_sum[x][3] * inv) as f32,
                ];
            }
            for dy in 1..band_rows {
                let y = y_start + dy;
                let old_y = (y as isize - 1 - pass_r as isize).rem_euclid(h as isize) as usize;
                let new_y = (y as isize + pass_r as isize).rem_euclid(h as isize) as usize;
                let po_row = &tmp_ref[old_y * w..(old_y + 1) * w];
                let pn_row = &tmp_ref[new_y * w..(new_y + 1) * w];
                let dst_row = &mut band[dy * w..(dy + 1) * w];
                for x in 0..w {
                    let s = &mut col_sum[x];
                    for c in 0..4 {
                        s[c] += f64::from(pn_row[x][c]) - f64::from(po_row[x][c]);
                    }
                    dst_row[x] = [
                        (s[0] * inv) as f32,
                        (s[1] * inv) as f32,
                        (s[2] * inv) as f32,
                        (s[3] * inv) as f32,
                    ];
                }
            }
        });
    }

    PlaneF32 {
        width: w,
        height: h,
        pixels: cur,
        is_gray: src.is_gray,
    }
}

fn eval_directional_blur(src: &PlaneF32, radius: f32, angle_deg: f32) -> PlaneF32 {
    let rad = radius.clamp(0.0, 64.0);
    if rad < 0.25 {
        return src.clone();
    }
    let w = src.width;
    let h = src.height;
    let (sa, ca) = angle_deg.to_radians().sin_cos();
    let steps = (rad.ceil() as i32).clamp(2, 32);
    let mut pixels = vec![[0.0_f32; 4]; w * h];
    let inv_cnt = 1.0 / (steps * 2 + 1) as f32;
    let du = (ca * rad / steps as f32) / w as f32;
    let dv = (sa * rad / steps as f32) / h as f32;
    let inv_w = 1.0 / w.max(1) as f32;
    let inv_h = 1.0 / h.max(1) as f32;

    crate::darkroom::par_for_rows(&mut pixels, w, 64, |y, dst_row| {
        let v = (y as f32 + 0.5) * inv_h;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let u = (x as f32 + 0.5) * inv_w;
            let mut acc = [0.0_f32; 4];
            for s in -steps..=steps {
                let p = src.sample_bilinear_wrap(u + du * s as f32, v + dv * s as f32);
                for c in 0..4 {
                    acc[c] += p[c];
                }
            }
            *slot = [
                acc[0] * inv_cnt,
                acc[1] * inv_cnt,
                acc[2] * inv_cnt,
                acc[3] * inv_cnt,
            ];
        }
    });
    PlaneF32 {
        width: w,
        height: h,
        pixels,
        is_gray: src.is_gray,
    }
}

fn eval_slope_blur(
    src: &PlaneF32,
    slope: &PlaneF32,
    intensity: f32,
    samples: u8,
    mode: SlopeBlurMode,
) -> PlaneF32 {
    let w = src.width;
    let h = src.height;
    let n_steps = samples.clamp(1, 24) as usize;
    let step_scale = (intensity.clamp(0.0, 32.0) / n_steps as f32) / w.min(h).max(1) as f32;
    let step_gain = step_scale * 2.5;
    let inv_w = 1.0 / w.max(1) as f32;
    let inv_h = 1.0 / h.max(1) as f32;
    let sw_f = slope.width as f32;
    let sh_f = slope.height as f32;
    let mut pixels = vec![[0.0_f32; 4]; w * h];

    crate::darkroom::par_for_rows(&mut pixels, w, 64, |y, dst_row| {
        let row = y * w;
        let v0 = (y as f32 + 0.5) * inv_h;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let mut u = (x as f32 + 0.5) * inv_w;
            let mut v = v0;
            let mut acc = src.pixels[row + x];
            let mut count = 1.0_f32;

            for _ in 0..n_steps {
                let sx = (u * sw_f).floor() as i32;
                let sy = (v * sh_f).floor() as i32;
                let gx = slope.gray_wrap(sx + 1, sy) - slope.gray_wrap(sx - 1, sy);
                let gy = slope.gray_wrap(sx, sy + 1) - slope.gray_wrap(sx, sy - 1);
                u += gx * step_gain;
                v += gy * step_gain;
                let smp = src.sample_bilinear_wrap(u, v);
                match mode {
                    SlopeBlurMode::Blur => {
                        for c in 0..4 {
                            acc[c] += smp[c];
                        }
                        count += 1.0;
                    }
                    SlopeBlurMode::Min => {
                        for c in 0..3 {
                            acc[c] = acc[c].min(smp[c]);
                        }
                    }
                    SlopeBlurMode::Max => {
                        for c in 0..3 {
                            acc[c] = acc[c].max(smp[c]);
                        }
                    }
                }
            }
            if matches!(mode, SlopeBlurMode::Blur) {
                let inv = 1.0 / count;
                for c in 0..4 {
                    acc[c] *= inv;
                }
            }
            *slot = acc;
        }
    });
    PlaneF32 {
        width: w,
        height: h,
        pixels,
        is_gray: src.is_gray,
    }
}

/// Exact Barré-Brisebois & Hill Reoriented Normal Mapping (`RNM`), UDN, and Whiteout normal combine.
#[inline]
pub fn combine_tangent_normals(
    base_rgb: [f32; 3],
    detail_rgb: [f32; 3],
    mode: NormalCombineMode,
    strength: f32,
) -> [f32; 3] {
    let st = strength.clamp(0.0, 2.0);
    let a = Vec3::new(base_rgb[0] * 2.0 - 1.0, base_rgb[1] * 2.0 - 1.0, (base_rgb[2] * 2.0 - 1.0).max(0.02)).normalize();
    let b = Vec3::new(
        (detail_rgb[0] * 2.0 - 1.0) * st,
        (detail_rgb[1] * 2.0 - 1.0) * st,
        (detail_rgb[2] * 2.0 - 1.0).max(0.02),
    )
    .normalize();

    let n = match mode {
        NormalCombineMode::Rnm => {
            let t = Vec3::new(a.x, a.y, a.z + 1.0);
            let u = Vec3::new(-b.x, -b.y, b.z);
            t.scale(t.dot(u) / t.z.max(1e-5)).sub(u).normalize()
        }
        NormalCombineMode::Udn => Vec3::new(a.x + b.x, a.y + b.y, a.z).normalize(),
        NormalCombineMode::Whiteout => Vec3::new(a.x + b.x, a.y + b.y, a.z * b.z).normalize(),
    };
    [
        (n.x * 0.5 + 0.5).clamp(0.0, 1.0),
        (n.y * 0.5 + 0.5).clamp(0.0, 1.0),
        (n.z * 0.5 + 0.5).clamp(0.0, 1.0),
    ]
}

fn eval_height_to_normal(src: &PlaneF32, intensity: f32, directx_y: bool, scharr: bool) -> PlaneF32 {
    let w = src.width;
    let h = src.height;
    let scale = intensity.clamp(0.05, 64.0) * (w.min(h) as f32 / 256.0).max(0.5);
    let y_sign = if directx_y { -1.0_f32 } else { 1.0_f32 };
    let mut pixels = vec![[0.5, 0.5, 1.0, 1.0]; w * h];

    crate::darkroom::par_for_rows(&mut pixels, w, 64, |y, dst_row| {
        let yi = y as i32;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let xi = x as i32;
            let tl = src.gray_wrap(xi - 1, yi - 1);
            let tc = src.gray_wrap(xi, yi - 1);
            let tr = src.gray_wrap(xi + 1, yi - 1);
            let ml = src.gray_wrap(xi - 1, yi);
            let mr = src.gray_wrap(xi + 1, yi);
            let bl = src.gray_wrap(xi - 1, yi + 1);
            let bc = src.gray_wrap(xi, yi + 1);
            let br = src.gray_wrap(xi + 1, yi + 1);

            let (dx, dy) = if scharr {
                (
                    (3.0 * tr + 10.0 * mr + 3.0 * br - 3.0 * tl - 10.0 * ml - 3.0 * bl) * (1.0 / 32.0),
                    (3.0 * bl + 10.0 * bc + 3.0 * br - 3.0 * tl - 10.0 * tc - 3.0 * tr) * (1.0 / 32.0),
                )
            } else {
                (
                    (tr + 2.0 * mr + br - tl - 2.0 * ml - bl) * 0.125,
                    (bl + 2.0 * bc + br - tl - 2.0 * tc - tr) * 0.125,
                )
            };
            let n = Vec3::new(-dx * scale, dy * scale * y_sign, 1.0).normalize();
            *slot = [n.x * 0.5 + 0.5, n.y * 0.5 + 0.5, n.z * 0.5 + 0.5, 1.0];
        }
    });
    PlaneF32 {
        width: w,
        height: h,
        pixels,
        is_gray: false,
    }
}

/// 16-direction × 10-step Horizon-Based Ambient Occlusion (HBAO) directly from a seamless heightfield
/// with precomputed integer tap offsets and bounded multi-core row parallelism!
fn eval_height_to_ao(src: &PlaneF32, radius_px: f32, strength: f32, directions: u8) -> PlaneF32 {
    let w = src.width;
    let h = src.height;
    let dirs = directions.clamp(4, 24) as usize;
    const STEPS: usize = 10;
    let rad = radius_px.clamp(2.0, 48.0);
    let str_c = strength.clamp(0.0, 3.0);
    let height_scale = rad * 0.65;
    let inv_dirs = 1.0 / dirs as f32;
    let mut pixels = vec![[1.0, 1.0, 1.0, 1.0]; w * h];

    // Precompute scalar grayscale buffer once + integer tap offsets `(ox, oy, dist_sq)` per direction!
    let gray: Vec<f32> = if src.is_gray {
        src.pixels.iter().map(|p| p[0]).collect()
    } else {
        src.pixels
            .iter()
            .map(|p| linear_luma([p[0], p[1], p[2]]))
            .collect()
    };
    let dir_taps: Vec<[(i32, i32, f32); STEPS]> = (0..dirs)
        .map(|d| {
            let a = (d as f32 / dirs as f32) * TAU;
            let (sa, ca) = a.sin_cos();
            let mut arr = [(0i32, 0i32, 1.0_f32); STEPS];
            for s in 0..STEPS {
                let dist = ((s + 1) as f32 / STEPS as f32) * rad;
                let ox = (ca * dist).round() as i32;
                let oy = (sa * dist).round() as i32;
                arr[s] = (ox, oy, dist * dist);
            }
            arr
        })
        .collect();

    let gray_ref: &[f32] = &gray;
    let taps_ref: &[[(i32, i32, f32); STEPS]] = &dir_taps;
    let wi = w as i32;
    let hi = h as i32;
    crate::darkroom::par_for_rows(&mut pixels, w, 64, |y, dst_row| {
        let yi = y as i32;
        let row = y * w;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let xi = x as i32;
            let h0 = gray_ref[row + x];
            let mut occ_sum = 0.0_f32;
            for dir_arr in taps_ref {
                // Track max `tan^2 = dh^2 / dist^2` inside the 10-step loop -> 1 single `sqrt` per direction!
                let mut max_dh_ratio_sq = 0.0_f32;
                for &(ox, oy, dist_sq) in dir_arr {
                    let sx = (xi + ox).rem_euclid(wi) as usize;
                    let sy = (yi + oy).rem_euclid(hi) as usize;
                    let dh = (gray_ref[sy * w + sx] - h0) * height_scale;
                    if dh > 0.0 {
                        let r2 = (dh * dh) / dist_sq;
                        if r2 > max_dh_ratio_sq {
                            max_dh_ratio_sq = r2;
                        }
                    }
                }
                if max_dh_ratio_sq > 0.0 {
                    // sin(atan(t)) = t / sqrt(1 + t^2) = sqrt(t^2 / (1 + t^2))
                    occ_sum += (max_dh_ratio_sq / (1.0 + max_dh_ratio_sq)).sqrt();
                }
            }
            let ao = (1.0 - (occ_sum * inv_dirs) * str_c).clamp(0.0, 1.0);
            *slot = [ao, ao, ao, 1.0];
        }
    });
    PlaneF32 {
        width: w,
        height: h,
        pixels,
        is_gray: true,
    }
}

/// Curvature from tangent-space normal map via Sobel divergence + soft non-clipping `tanh`.
fn eval_curvature_from_normal(src: &PlaneF32, intensity: f32, smooth_radius: f32) -> PlaneF32 {
    let base = if smooth_radius > 0.4 {
        periodic_blur_plane(src, smooth_radius)
    } else {
        src.clone()
    };
    let w = base.width;
    let h = base.height;
    let gain = intensity.clamp(0.1, 16.0);
    let mut pixels = vec![[0.5, 0.5, 0.5, 1.0]; w * h];

    crate::darkroom::par_for_rows(&mut pixels, w, 64, |y, dst_row| {
        let yi = y as i32;
        for (x, slot) in dst_row.iter_mut().enumerate() {
            let xi = x as i32;
            let nl = base.at_wrap(xi - 1, yi)[0] * 2.0 - 1.0;
            let nr = base.at_wrap(xi + 1, yi)[0] * 2.0 - 1.0;
            let nt = base.at_wrap(xi, yi - 1)[1] * 2.0 - 1.0;
            let nb = base.at_wrap(xi, yi + 1)[1] * 2.0 - 1.0;
            let div = (nr - nl) - (nb - nt);
            let curv = (0.5 + 0.5 * (div * gain).tanh()).clamp(0.0, 1.0);
            *slot = [curv, curv, curv, 1.0];
        }
    });
    PlaneF32 {
        width: w,
        height: h,
        pixels,
        is_gray: true,
    }
}

/// Integrates a tangent-space normal map back into a smooth heightfield using Zenko's Phase 2
/// Cascadic Multigrid Poisson solver (`solve_poisson_membrane`).
fn eval_normal_to_height(src: &PlaneF32, strength: f32) -> PlaneF32 {
    let w = src.width;
    let h = src.height;
    let n = w * h;
    let mut px = vec![0.0_f32; n];
    let mut py = vec![0.0_f32; n];
    let st = strength.clamp(0.05, 8.0);

    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let c = src.pixels[row + x];
            let nx = c[0] * 2.0 - 1.0;
            let ny = c[1] * 2.0 - 1.0;
            let nz = (c[2] * 2.0 - 1.0).max(0.15);
            px[row + x] = (-nx / nz) * st;
            py[row + x] = (ny / nz) * st;
        }
    }

    // Symmetric central-difference divergence `div(p) = 0.5*(px[x+1]-px[x-1] + py[y+1]-py[y-1])`
    let mut rhs = vec![0.0_f32; n];
    for y in 0..h {
        let ym = (y + h - 1) % h;
        let yp = (y + 1) % h;
        let row = y * w;
        for x in 0..w {
            let xm = (x + w - 1) % w;
            let xp = (x + 1) % w;
            let dpx = 0.5 * (px[row + xp] - px[row + xm]);
            let dpy = 0.5 * (py[yp * w + x] - py[ym * w + x]);
            rhs[row + x] = dpx + dpy;
        }
    }

    // Periodic torus cascadic multigrid Poisson solver (4 levels + red-black SOR)
    fn solve_periodic_poisson_mg(rhs: &[f32], w: usize, h: usize) -> Vec<f32> {
        let mut u = if w >= 16 && h >= 16 && w.is_multiple_of(2) && h.is_multiple_of(2) {
            let cw = w / 2;
            let ch = h / 2;
            let mut crhs = vec![0.0_f32; cw * ch];
            for cy in 0..ch {
                let y0 = cy * 2;
                let y1 = y0 + 1;
                for cx in 0..cw {
                    let x0 = cx * 2;
                    let x1 = x0 + 1;
                    // Multiply by 4 for h^2 = (2*h_fine)^2 grid spacing scaling
                    crhs[cy * cw + cx] =
                        rhs[y0 * w + x0] + rhs[y0 * w + x1] + rhs[y1 * w + x0] + rhs[y1 * w + x1];
                }
            }
            let cu = solve_periodic_poisson_mg(&crhs, cw, ch);
            let mut upsampled = vec![0.0_f32; w * h];
            for y in 0..h {
                let fy = (y as f32 + 0.5) * 0.5 - 0.5;
                let cy0 = (fy.floor() as i32).rem_euclid(ch as i32) as usize;
                let cy1 = (cy0 + 1) % ch;
                let ty = fy - fy.floor();
                for x in 0..w {
                    let fx = (x as f32 + 0.5) * 0.5 - 0.5;
                    let cx0 = (fx.floor() as i32).rem_euclid(cw as i32) as usize;
                    let cx1 = (cx0 + 1) % cw;
                    let tx = fx - fx.floor();
                    let top = cu[cy0 * cw + cx0] * (1.0 - tx) + cu[cy0 * cw + cx1] * tx;
                    let bot = cu[cy1 * cw + cx0] * (1.0 - tx) + cu[cy1 * cw + cx1] * tx;
                    upsampled[y * w + x] = top * (1.0 - ty) + bot * ty;
                }
            }
            upsampled
        } else {
            vec![0.0_f32; w * h]
        };

        let iters = if w <= 16 { 48 } else { 18 };
        let omega = 1.62_f32;
        for _ in 0..iters {
            for parity in 0..2 {
                for y in 0..h {
                    let ym = (y + h - 1) % h;
                    let yp = (y + 1) % h;
                    let row = y * w;
                    let x_start = (y + parity) & 1;
                    let mut x = x_start;
                    while x < w {
                        let xm = (x + w - 1) % w;
                        let xp = (x + 1) % w;
                        let target = 0.25
                            * (u[row + xm]
                                + u[row + xp]
                                + u[ym * w + x]
                                + u[yp * w + x]
                                - rhs[row + x]);
                        u[row + x] += omega * (target - u[row + x]);
                        x += 2;
                    }
                }
            }
        }
        // Remove periodic nullspace DC offset
        let mean = u.iter().copied().sum::<f32>() / (u.len().max(1) as f32);
        for v in &mut u {
            *v -= mean;
        }
        u
    }

    let out = solve_periodic_poisson_mg(&rhs, w, h);

    // Normalize recovered height range smoothly to `[0..1]`
    let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for &v in &out {
        if v.is_finite() {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    let span = (hi - lo).max(1e-5);
    let pixels = out
        .into_iter()
        .map(|v| {
            let u = ((v - lo) / span).clamp(0.0, 1.0);
            [u, u, u, 1.0]
        })
        .collect();
    PlaneF32 {
        width: w,
        height: h,
        pixels,
        is_gray: true,
    }
}

/// Exact Flood Fill / Island Bevel / Per-Tile Random Color using BFS connected components +
/// Zenko's Phase 2 exact Felzenszwalb–Huttenlocher 2D EDT (`edt_2d_with_voronoi`).
fn eval_flood_fill(src: &PlaneF32, threshold: f32, mode: FloodFillMode, seed: u32) -> PlaneF32 {
    let w = src.width;
    let h = src.height;
    let n = w * h;
    let th = threshold.clamp(0.01, 0.99);

    match mode {
        FloodFillMode::Distance | FloodFillMode::Bevel => {
            // Distance inside foreground islands to nearest background boundary pixel!
            let bg_seeds: Vec<bool> = (0..n)
                .map(|i| {
                    let p = src.pixels[i];
                    let g = if src.is_gray { p[0] } else { linear_luma([p[0], p[1], p[2]]) };
                    g < th
                })
                .collect();
            let (dist, _) = edt_2d_with_voronoi(&bg_seeds, w, h);
            let max_d = dist.iter().copied().fold(1.0_f32, f32::max).max(1.0);
            let pixels = dist
                .into_iter()
                .map(|d| {
                    let norm = d / max_d;
                    let v = match mode {
                        FloodFillMode::Bevel => (norm * 3.0).clamp(0.0, 1.0),
                        _ => norm.clamp(0.0, 1.0),
                    };
                    [v, v, v, 1.0]
                })
                .collect();
            PlaneF32 {
                width: w,
                height: h,
                pixels,
                is_gray: true,
            }
        }
        FloodFillMode::RandomGray | FloodFillMode::RandomColor => {
            let mut labels = vec![0u32; n];
            let mut queue = VecDeque::new();
            let mut next_id = 1u32;

            for start in 0..n {
                if labels[start] != 0 {
                    continue;
                }
                let p = src.pixels[start];
                let g = if src.is_gray { p[0] } else { linear_luma([p[0], p[1], p[2]]) };
                if g < th {
                    continue;
                }
                labels[start] = next_id;
                queue.push_back(start);
                while let Some(idx) = queue.pop_front() {
                    let x = idx % w;
                    let y = idx / w;
                    for (nx, ny) in [
                        ((x + w - 1) % w, y),
                        ((x + 1) % w, y),
                        (x, (y + h - 1) % h),
                        (x, (y + 1) % h),
                    ] {
                        let ni = ny * w + nx;
                        if labels[ni] == 0 {
                            let np = src.pixels[ni];
                            let ng = if src.is_gray { np[0] } else { linear_luma([np[0], np[1], np[2]]) };
                            if ng >= th {
                                labels[ni] = next_id;
                                queue.push_back(ni);
                            }
                        }
                    }
                }
                next_id = next_id.wrapping_add(1);
            }

            let is_gray = matches!(mode, FloodFillMode::RandomGray);
            let pixels = labels
                .into_iter()
                .map(|id| {
                    if id == 0 {
                        [0.0, 0.0, 0.0, 1.0]
                    } else if is_gray {
                        let v = (hash_u32(id ^ seed) >> 8) as f32 / 16_777_216.0;
                        [v, v, v, 1.0]
                    } else {
                        let r = (hash_u32(id ^ seed) >> 8) as f32 / 16_777_216.0;
                        let g = (hash_u32(id.wrapping_mul(31) ^ seed) >> 8) as f32 / 16_777_216.0;
                        let b = (hash_u32(id.wrapping_mul(97) ^ seed) >> 8) as f32 / 16_777_216.0;
                        [r, g, b, 1.0]
                    }
                })
                .collect();
            PlaneF32 {
                width: w,
                height: h,
                pixels,
                is_gray,
            }
        }
    }
}

// ============================================================================
// 5. Topological Kahn DAG Cooker with Content-Addressed Caching
// ============================================================================

fn hash_node_cook_key(
    node: &MatNodeSpec,
    size: u32,
    seed: u32,
    input_keys: &[u64],
) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    size.hash(&mut h);
    if !node.op.is_seed_independent() {
        seed.hash(&mut h);
    }
    if let Ok(json_bytes) = serde_json::to_vec(&node.op) {
        json_bytes.hash(&mut h);
    }
    input_keys.hash(&mut h);
    h.finish()
}

fn eval_single_node(
    op: &MatNodeOp,
    w: usize,
    h: usize,
    seed: u32,
    planes: &HashMap<&str, Arc<PlaneF32>>,
) -> ZStudioResult<PlaneF32> {
    let get_plane = |id: &str| -> ZStudioResult<&Arc<PlaneF32>> {
        planes.get(id).ok_or_else(|| {
            ZStudioError::invalid_arg(
                format!("material graph references unknown node `{id}`"),
                "Verify every node input references an existing node `id`.",
            )
        })
    };

    match op {
        MatNodeOp::UniformColor { color } => Ok(PlaneF32::new_solid(w, h, *color, false)),
        MatNodeOp::UniformGray { value } => {
            let v = value.clamp(0.0, 1.0);
            Ok(PlaneF32::new_solid(w, h, [v, v, v, 1.0], true))
        }
        MatNodeOp::PerlinNoise {
            scale,
            octaves,
            persistence,
            lacunarity,
            seed_offset,
        } => Ok(eval_perlin_noise(
            w,
            h,
            *scale,
            *octaves,
            *persistence,
            *lacunarity,
            seed.wrapping_add(*seed_offset),
        )),
        MatNodeOp::SimplexFbm {
            scale,
            octaves,
            persistence,
            style,
            seed_offset,
        } => Ok(eval_simplex_fbm(
            w,
            h,
            *scale,
            *octaves,
            *persistence,
            *style,
            seed.wrapping_add(*seed_offset),
        )),
        MatNodeOp::VoronoiCells {
            scale,
            jitter,
            metric,
            mode,
            seed_offset,
        } => Ok(eval_voronoi_cells(
            w,
            h,
            *scale,
            *jitter,
            *metric,
            *mode,
            seed.wrapping_add(*seed_offset),
        )),
        MatNodeOp::AnisotropicNoise {
            scale_x,
            scale_y,
            octaves,
            angle_deg,
            seed_offset,
        } => Ok(eval_anisotropic_noise(
            w,
            h,
            *scale_x,
            *scale_y,
            *octaves,
            *angle_deg,
            seed.wrapping_add(*seed_offset),
        )),
        MatNodeOp::TilePattern {
            pattern,
            rows,
            cols,
            stagger,
            mortar_x,
            mortar_y,
            bevel,
            luma_vary,
            tilt_vary,
            seed_offset,
        } => Ok(eval_tile_pattern(
            w,
            h,
            *pattern,
            *rows,
            *cols,
            *stagger,
            *mortar_x,
            *mortar_y,
            *bevel,
            *luma_vary,
            *tilt_vary,
            seed.wrapping_add(*seed_offset),
        )),
        MatNodeOp::FxMapScatter {
            count,
            shape,
            size_min,
            size_max,
            aspect,
            rotation_jitter_deg,
            opacity_min,
            opacity_max,
            blend,
            seed_offset,
        } => Ok(eval_fx_map_scatter(
            w,
            h,
            *count,
            *shape,
            *size_min,
            *size_max,
            *aspect,
            *rotation_jitter_deg,
            *opacity_min,
            *opacity_max,
            *blend,
            seed.wrapping_add(*seed_offset),
        )),
        MatNodeOp::Blend {
            bg,
            fg,
            mask,
            mode,
            opacity,
        } => {
            let p_bg = get_plane(bg)?;
            let p_fg = get_plane(fg)?;
            let p_mask = match mask {
                Some(m) => Some(get_plane(m)?),
                None => None,
            };
            let op_c = opacity.clamp(0.0, 1.0);
            let bm = *mode;
            let mut pixels = vec![[0.0_f32; 4]; w * h];
            crate::darkroom::par_for_rows(&mut pixels, w, 128, |y, dst_row| {
                let base = y * w;
                for (x, slot) in dst_row.iter_mut().enumerate() {
                    let i = base + x;
                    let b = p_bg.pixels[i];
                    let f = p_fg.pixels[i];
                    let m = p_mask.map_or(1.0, |mp| mp.pixels[i][0].clamp(0.0, 1.0)) * op_c;
                    let (br, bgg, bb) = blend_rgb(bm, (b[0], b[1], b[2]), (f[0], f[1], f[2]));
                    *slot = [
                        (b[0] + (br - b[0]) * m).clamp(0.0, 1.0),
                        (b[1] + (bgg - b[1]) * m).clamp(0.0, 1.0),
                        (b[2] + (bb - b[2]) * m).clamp(0.0, 1.0),
                        (b[3] + (f[3] - b[3]) * m).clamp(0.0, 1.0),
                    ];
                }
            });
            Ok(PlaneF32 {
                width: w,
                height: h,
                pixels,
                is_gray: p_bg.is_gray && p_fg.is_gray,
            })
        }
        MatNodeOp::HeightBlend {
            bg,
            fg,
            bg_height,
            fg_height,
            contrast,
            offset,
        } => {
            let p_bg = get_plane(bg)?;
            let p_fg = get_plane(fg)?;
            let h_bg = get_plane(bg_height)?;
            let h_fg = get_plane(fg_height)?;
            let inv_k = 1.0 / (1.0 - contrast.clamp(0.0, 0.99)).max(0.01);
            let off = offset.clamp(-1.0, 1.0);
            let mut pixels = vec![[0.0_f32; 4]; w * h];
            crate::darkroom::par_for_rows(&mut pixels, w, 128, |y, dst_row| {
                let base = y * w;
                for (x, slot) in dst_row.iter_mut().enumerate() {
                    let i = base + x;
                    let diff = (h_fg.pixels[i][0] + off) - h_bg.pixels[i][0];
                    let t = ((diff * inv_k) * 0.5 + 0.5).clamp(0.0, 1.0);
                    let s = t * t * (3.0 - 2.0 * t);
                    let b = p_bg.pixels[i];
                    let f = p_fg.pixels[i];
                    *slot = [
                        b[0] + (f[0] - b[0]) * s,
                        b[1] + (f[1] - b[1]) * s,
                        b[2] + (f[2] - b[2]) * s,
                        b[3] + (f[3] - b[3]) * s,
                    ];
                }
            });
            Ok(PlaneF32 {
                width: w,
                height: h,
                pixels,
                is_gray: p_bg.is_gray && p_fg.is_gray,
            })
        }
        MatNodeOp::Blur { input, radius } => Ok(periodic_blur_plane(get_plane(input)?, *radius)),
        MatNodeOp::DirectionalBlur {
            input,
            radius,
            angle_deg,
        } => Ok(eval_directional_blur(get_plane(input)?, *radius, *angle_deg)),
        MatNodeOp::SlopeBlur {
            input,
            slope,
            intensity,
            samples,
            mode,
        } => Ok(eval_slope_blur(
            get_plane(input)?,
            get_plane(slope)?,
            *intensity,
            *samples,
            *mode,
        )),
        MatNodeOp::Warp {
            input,
            gradient,
            intensity,
        } => {
            let src = get_plane(input)?;
            let grad = get_plane(gradient)?;
            let st = intensity.clamp(-0.5, 0.5);
            let inv_w = 1.0 / w.max(1) as f32;
            let inv_h = 1.0 / h.max(1) as f32;
            let mut pixels = vec![[0.0_f32; 4]; w * h];
            crate::darkroom::par_for_rows(&mut pixels, w, 64, |y, dst_row| {
                let v = (y as f32 + 0.5) * inv_h;
                let yi = y as i32;
                for (x, slot) in dst_row.iter_mut().enumerate() {
                    let u = (x as f32 + 0.5) * inv_w;
                    let xi = x as i32;
                    let dx = grad.gray_wrap(xi + 1, yi) - grad.gray_wrap(xi - 1, yi);
                    let dy = grad.gray_wrap(xi, yi + 1) - grad.gray_wrap(xi, yi - 1);
                    *slot = src.sample_bilinear_wrap(u + dx * st, v + dy * st);
                }
            });
            Ok(PlaneF32 {
                width: w,
                height: h,
                pixels,
                is_gray: src.is_gray,
            })
        }
        MatNodeOp::DirectionalWarp {
            input,
            intensity_map,
            intensity,
            angle_deg,
        } => {
            let src = get_plane(input)?;
            let imap = get_plane(intensity_map)?;
            let st = intensity.clamp(-0.5, 0.5);
            let (sa, ca) = angle_deg.to_radians().sin_cos();
            let inv_w = 1.0 / w.max(1) as f32;
            let inv_h = 1.0 / h.max(1) as f32;
            let mut pixels = vec![[0.0_f32; 4]; w * h];
            crate::darkroom::par_for_rows(&mut pixels, w, 64, |y, dst_row| {
                let v = (y as f32 + 0.5) * inv_h;
                let yi = y as i32;
                for (x, slot) in dst_row.iter_mut().enumerate() {
                    let u = (x as f32 + 0.5) * inv_w;
                    let m = imap.gray_wrap(x as i32, yi) - 0.5;
                    *slot = src.sample_bilinear_wrap(u + ca * m * st, v + sa * m * st);
                }
            });
            Ok(PlaneF32 {
                width: w,
                height: h,
                pixels,
                is_gray: src.is_gray,
            })
        }
        MatNodeOp::Levels {
            input,
            in_low,
            in_mid,
            in_high,
            out_low,
            out_high,
            invert,
        } => {
            let src = get_plane(input)?;
            let il = in_low.clamp(0.0, 0.99);
            let ih = in_high.clamp(il + 0.005, 1.0);
            let inv_span = 1.0 / (ih - il);
            let m = in_mid.clamp(0.05, 0.95);
            let gamma = if m <= 0.5 {
                1.0 / (9.0 - 16.0 * m).max(0.1)
            } else {
                (16.0 * m - 7.0).max(0.1)
            };
            let ol = out_low.clamp(0.0, 1.0);
            let oh = out_high.clamp(0.0, 1.0);
            // 1025-entry 1D LUT eliminates per-pixel `powf(gamma)`!
            const LVL_LUT: usize = 1024;
            let mut lut = [0.0_f32; LVL_LUT + 1];
            for (i, slot) in lut.iter_mut().enumerate() {
                let x = (i as f32) / (LVL_LUT as f32);
                let mut t = ((x - il) * inv_span).clamp(0.0, 1.0).powf(gamma);
                if *invert {
                    t = 1.0 - t;
                }
                *slot = (ol + (oh - ol) * t).clamp(0.0, 1.0);
            }
            let sample_lvl = |v: f32| -> f32 {
                let s = v.clamp(0.0, 1.0) * (LVL_LUT as f32);
                let idx = (s as usize).min(LVL_LUT - 1);
                let f = s - (idx as f32);
                lut[idx] + (lut[idx + 1] - lut[idx]) * f
            };
            let mut pixels = vec![[0.0_f32; 4]; w * h];
            let is_gray = src.is_gray;
            crate::darkroom::par_for_rows(&mut pixels, w, 128, |y, dst_row| {
                let srow = &src.pixels[y * w..(y + 1) * w];
                for (x, slot) in dst_row.iter_mut().enumerate() {
                    let p = srow[x];
                    if is_gray {
                        let v = sample_lvl(p[0]);
                        *slot = [v, v, v, p[3]];
                    } else {
                        *slot = [sample_lvl(p[0]), sample_lvl(p[1]), sample_lvl(p[2]), p[3]];
                    }
                }
            });
            Ok(PlaneF32 {
                width: w,
                height: h,
                pixels,
                is_gray,
            })
        }
        MatNodeOp::HistogramScan {
            input,
            position,
            contrast,
            invert,
        } => {
            let src = get_plane(input)?;
            let pos = position.clamp(0.0, 1.0);
            let c = contrast.clamp(0.0, 0.995);
            let half = (1.0 - c) * 0.5;
            let lo = (1.0 - pos) - half;
            let hi = (1.0 - pos) + half;
            let inv_span = 1.0 / (hi - lo).max(1e-4);
            let is_gray = src.is_gray;
            let inv_flag = *invert;
            let mut pixels = vec![[0.0_f32; 4]; w * h];
            crate::darkroom::par_for_rows(&mut pixels, w, 128, |y, dst_row| {
                let srow = &src.pixels[y * w..(y + 1) * w];
                for (x, slot) in dst_row.iter_mut().enumerate() {
                    let p = srow[x];
                    let g = if is_gray {
                        p[0]
                    } else {
                        linear_luma([p[0], p[1], p[2]])
                    };
                    let mut v = ((g - lo) * inv_span).clamp(0.0, 1.0);
                    if inv_flag {
                        v = 1.0 - v;
                    }
                    *slot = [v, v, v, 1.0];
                }
            });
            Ok(PlaneF32 {
                width: w,
                height: h,
                pixels,
                is_gray: true,
            })
        }
        MatNodeOp::GradientMap {
            input,
            stops,
            smooth,
        } => {
            let src = get_plane(input)?;
            let mut sorted = stops.clone();
            sorted.sort_by(|a, b| a.pos.total_cmp(&b.pos));
            if sorted.is_empty() {
                sorted.push(ColorRampStop { pos: 0.0, color: [0.0, 0.0, 0.0, 1.0] });
                sorted.push(ColorRampStop { pos: 1.0, color: [1.0, 1.0, 1.0, 1.0] });
            }
            // Precompute 513-entry 1D RGBA gradient LUT once (zero per-pixel binary search!).
            const GRAD_LUT: usize = 512;
            let mut lut = [[0.0_f32; 4]; GRAD_LUT + 1];
            for (i, slot) in lut.iter_mut().enumerate() {
                let t = (i as f32) / (GRAD_LUT as f32);
                *slot = if t <= sorted[0].pos {
                    sorted[0].color
                } else if let Some(last) = sorted.last()
                    && t >= last.pos
                {
                    last.color
                } else {
                    let idx = sorted.partition_point(|s| s.pos <= t).max(1);
                    let a = sorted[idx - 1];
                    let b = sorted[idx];
                    let u = ((t - a.pos) / (b.pos - a.pos).max(1e-6)).clamp(0.0, 1.0);
                    let f = if *smooth { u * u * (3.0 - 2.0 * u) } else { u };
                    [
                        a.color[0] + (b.color[0] - a.color[0]) * f,
                        a.color[1] + (b.color[1] - a.color[1]) * f,
                        a.color[2] + (b.color[2] - a.color[2]) * f,
                        a.color[3] + (b.color[3] - a.color[3]) * f,
                    ]
                };
            }
            let is_gray = src.is_gray;
            let mut pixels = vec![[0.0_f32; 4]; w * h];
            crate::darkroom::par_for_rows(&mut pixels, w, 128, |y, dst_row| {
                let srow = &src.pixels[y * w..(y + 1) * w];
                for (x, slot) in dst_row.iter_mut().enumerate() {
                    let p = srow[x];
                    let t = (if is_gray { p[0] } else { linear_luma([p[0], p[1], p[2]]) })
                        .clamp(0.0, 1.0);
                    let s = t * (GRAD_LUT as f32);
                    let idx = (s as usize).min(GRAD_LUT - 1);
                    let f = s - (idx as f32);
                    let c0 = lut[idx];
                    let c1 = lut[idx + 1];
                    *slot = [
                        c0[0] + (c1[0] - c0[0]) * f,
                        c0[1] + (c1[1] - c0[1]) * f,
                        c0[2] + (c1[2] - c0[2]) * f,
                        c0[3] + (c1[3] - c0[3]) * f,
                    ];
                }
            });
            Ok(PlaneF32 {
                width: w,
                height: h,
                pixels,
                is_gray: false,
            })
        }
        MatNodeOp::HeightToNormal {
            input,
            intensity,
            directx_y,
            scharr,
        } => Ok(eval_height_to_normal(
            get_plane(input)?,
            *intensity,
            *directx_y,
            *scharr,
        )),
        MatNodeOp::NormalCombine {
            base,
            detail,
            mode,
            strength,
        } => {
            let pb = get_plane(base)?;
            let pd = get_plane(detail)?;
            let nm = *mode;
            let st = *strength;
            let mut pixels = vec![[0.5, 0.5, 1.0, 1.0]; w * h];
            crate::darkroom::par_for_rows(&mut pixels, w, 128, |y, dst_row| {
                let row = y * w;
                for (x, slot) in dst_row.iter_mut().enumerate() {
                    let a = pb.pixels[row + x];
                    let b = pd.pixels[row + x];
                    let n = combine_tangent_normals([a[0], a[1], a[2]], [b[0], b[1], b[2]], nm, st);
                    *slot = [n[0], n[1], n[2], 1.0];
                }
            });
            Ok(PlaneF32 {
                width: w,
                height: h,
                pixels,
                is_gray: false,
            })
        }
        MatNodeOp::HeightToAo {
            input,
            radius_px,
            strength,
            directions,
        } => Ok(eval_height_to_ao(
            get_plane(input)?,
            *radius_px,
            *strength,
            *directions,
        )),
        MatNodeOp::CurvatureFromNormal {
            input,
            intensity,
            smooth_radius,
        } => Ok(eval_curvature_from_normal(
            get_plane(input)?,
            *intensity,
            *smooth_radius,
        )),
        MatNodeOp::NormalToHeight { input, strength } => {
            Ok(eval_normal_to_height(get_plane(input)?, *strength))
        }
        MatNodeOp::FloodFill {
            input,
            threshold,
            mode,
            seed_offset,
        } => Ok(eval_flood_fill(
            get_plane(input)?,
            *threshold,
            *mode,
            seed.wrapping_add(*seed_offset),
        )),
        MatNodeOp::ChannelsShuffle {
            input_a,
            input_b,
            r,
            g,
            b,
            a,
        } => {
            let pa = get_plane(input_a)?;
            let pb = match input_b {
                Some(bid) => get_plane(bid)?,
                None => pa,
            };
            let pick = |src: ChannelSource, ca: [f32; 4], cb: [f32; 4]| match src {
                ChannelSource::AR => ca[0],
                ChannelSource::AG => ca[1],
                ChannelSource::AB => ca[2],
                ChannelSource::AA => ca[3],
                ChannelSource::BR => cb[0],
                ChannelSource::BG => cb[1],
                ChannelSource::BB => cb[2],
                ChannelSource::BA => cb[3],
                ChannelSource::Zero => 0.0,
                ChannelSource::One => 1.0,
            };
            let pixels = pa
                .pixels
                .iter()
                .zip(&pb.pixels)
                .map(|(&ca, &cb)| [pick(*r, ca, cb), pick(*g, ca, cb), pick(*b, ca, cb), pick(*a, ca, cb)])
                .collect();
            Ok(PlaneF32 {
                width: w,
                height: h,
                pixels,
                is_gray: false,
            })
        }
    }
}

/// Evaluates a `MaterialGraphSpec` via Kahn topological ordering and an optional content-addressed
/// LRU `MaterialCookCache`, returning a complete `BakedMaterialSet`.
pub fn cook_material_graph(
    spec: &MaterialGraphSpec,
    cache: Option<&mut MaterialCookCache>,
) -> ZStudioResult<BakedMaterialSet> {
    if spec.nodes.is_empty() || spec.nodes.len() > MAX_MATERIAL_GRAPH_NODES {
        return Err(ZStudioError::invalid_arg(
            format!("material graph must have 1..={MAX_MATERIAL_GRAPH_NODES} nodes"),
            "Provide a valid `nodes` array.",
        ));
    }
    let dim = spec.size.clamp(MIN_MATERIAL_MAP_DIM, MAX_MATERIAL_MAP_DIM) as usize;
    let dim_u32 = dim as u32;

    // Build index + Kahn topological order (cycle-safe)
    let mut id_to_idx: HashMap<&str, usize> = HashMap::with_capacity(spec.nodes.len());
    for (i, n) in spec.nodes.iter().enumerate() {
        id_to_idx.insert(n.id.as_str(), i);
    }
    let mut indegree = vec![0usize; spec.nodes.len()];
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); spec.nodes.len()];
    for (i, node) in spec.nodes.iter().enumerate() {
        for dep in node.op.input_ids() {
            let Some(&dep_i) = id_to_idx.get(dep) else {
                return Err(ZStudioError::invalid_arg(
                    format!("node `{}` references missing input `{dep}`", node.id),
                    "Ensure every node input ID matches another node's `id`.",
                ));
            };
            adj[dep_i].push(i);
            indegree[i] += 1;
        }
    }
    let mut ready = VecDeque::new();
    for (i, &deg) in indegree.iter().enumerate() {
        if deg == 0 {
            ready.push_back(i);
        }
    }
    let mut order = Vec::with_capacity(spec.nodes.len());
    while let Some(u) = ready.pop_front() {
        order.push(u);
        for &v in &adj[u] {
            indegree[v] -= 1;
            if indegree[v] == 0 {
                ready.push_back(v);
            }
        }
    }
    if order.len() != spec.nodes.len() {
        return Err(ZStudioError::invalid_arg(
            "material graph contains a dependency cycle",
            "Break cyclic node connections so the graph is a valid DAG.",
        ));
    }

    let mut local_cache = MaterialCookCache::default();
    let active_cache = cache.unwrap_or(&mut local_cache);
    let mut cooked: HashMap<&str, Arc<PlaneF32>> = HashMap::with_capacity(spec.nodes.len());
    let mut keys: HashMap<&str, u64> = HashMap::with_capacity(spec.nodes.len());

    for idx in order {
        let node = &spec.nodes[idx];
        let in_keys: Vec<u64> = node
            .op
            .input_ids()
            .iter()
            .map(|id| keys.get(id).copied().unwrap_or(0))
            .collect();
        let key = hash_node_cook_key(node, dim_u32, spec.seed, &in_keys);
        keys.insert(node.id.as_str(), key);

        let plane = if let Some(hit) = active_cache.get(key) {
            hit
        } else {
            let evaluated = Arc::new(eval_single_node(&node.op, dim, dim, spec.seed, &cooked)?);
            active_cache.insert(key, Arc::clone(&evaluated));
            evaluated
        };
        cooked.insert(node.id.as_str(), plane);
    }

    let resolve_out = |usage: PbrChannelUsage, fallback: [f32; 4], is_gray: bool| -> Arc<PlaneF32> {
        spec.outputs
            .get(&usage)
            .and_then(|id| cooked.get(id.as_str()))
            .cloned()
            .unwrap_or_else(|| Arc::new(PlaneF32::new_solid(dim, dim, fallback, is_gray)))
    };

    let height = resolve_out(PbrChannelUsage::Height, [0.5, 0.5, 0.5, 1.0], true);
    let normal = spec
        .outputs
        .get(&PbrChannelUsage::Normal)
        .and_then(|id| cooked.get(id.as_str()))
        .cloned()
        .unwrap_or_else(|| {
            if spec.outputs.contains_key(&PbrChannelUsage::Height) {
                Arc::new(eval_height_to_normal(&height, 3.0, false, true))
            } else {
                Arc::new(PlaneF32::new_solid(dim, dim, [0.5, 0.5, 1.0, 1.0], false))
            }
        });
    let ao = spec
        .outputs
        .get(&PbrChannelUsage::AmbientOcclusion)
        .and_then(|id| cooked.get(id.as_str()))
        .cloned()
        .unwrap_or_else(|| {
            if spec.outputs.contains_key(&PbrChannelUsage::Height) {
                Arc::new(eval_height_to_ao(&height, 10.0, 0.75, 10))
            } else {
                Arc::new(PlaneF32::new_solid(dim, dim, [1.0, 1.0, 1.0, 1.0], true))
            }
        });

    Ok(BakedMaterialSet {
        name: spec.name.clone(),
        map_width: dim,
        map_height: dim,
        base_color: resolve_out(PbrChannelUsage::BaseColor, [0.55, 0.55, 0.55, 1.0], false),
        normal,
        roughness: resolve_out(PbrChannelUsage::Roughness, [0.5, 0.5, 0.5, 1.0], true),
        metallic: resolve_out(PbrChannelUsage::Metallic, [0.0, 0.0, 0.0, 1.0], true),
        ao,
        height,
        emissive: spec
            .outputs
            .get(&PbrChannelUsage::Emissive)
            .and_then(|id| cooked.get(id.as_str()))
            .cloned(),
        opacity: spec
            .outputs
            .get(&PbrChannelUsage::Opacity)
            .and_then(|id| cooked.get(id.as_str()))
            .cloned(),
    })
}

// ============================================================================
// 6. Photo-to-PBR & Seamless Texture Synthesis (Delight + Make Tileable)
// ============================================================================

/// Removes uneven low-frequency studio/sunlight illumination from a photograph via Gaussian Retinex
/// normalization, preserving local micro-albedo and chroma cleanly.
pub fn delight_albedo_linear(img: &LinearImageF32, strength: f32) -> LinearImageF32 {
    let st = strength.clamp(0.0, 1.0);
    if st <= 1e-4 || img.pixels.is_empty() {
        return img.clone();
    }
    let w = img.width as usize;
    let h = img.height as usize;
    let luma: Vec<f32> = img
        .pixels
        .iter()
        .map(|p| linear_luma([p[0], p[1], p[2]]))
        .collect();
    let mean_luma = (luma.iter().copied().sum::<f32>() / luma.len().max(1) as f32).max(0.05);
    let sigma = (w.min(h) as f32 * 0.09).clamp(6.0, 48.0);
    let low_freq = gaussian_blur_plane_f32(&luma, w, h, sigma);

    let mut out = img.clone();
    for (p, &lf) in out.pixels.iter_mut().zip(&low_freq) {
        let ratio = (mean_luma / lf.max(0.03)).clamp(0.45, 2.2);
        let gain = 1.0 + (ratio - 1.0) * st;
        p[0] = (p[0] * gain).clamp(0.0, 1.5);
        p[1] = (p[1] * gain).clamp(0.0, 1.5);
        p[2] = (p[2] * gain).clamp(0.0, 1.5);
    }
    out
}

/// Converts any photograph into a seamlessly tileable texture via half-period offset blending with
/// a smooth diamond weight mask (zero hard edges at `u = 0/1` or `v = 0/1` boundaries!).
pub fn make_tileable_linear(img: &LinearImageF32, blend_width: f32) -> LinearImageF32 {
    let w = img.width as usize;
    let h = img.height as usize;
    if w < 8 || h < 8 {
        return img.clone();
    }
    let bw = blend_width.clamp(0.05, 0.45);
    let mut pixels = Vec::with_capacity(w * h);

    let wm1 = (w - 1).max(1) as f32;
    let hm1 = (h - 1).max(1) as f32;
    for y in 0..h {
        let v = y as f32 / hm1;
        let dv = (v - 0.5).abs() * 2.0; // 0 at center, exact 1.0 at top/bottom seam border
        let sy = (y + h / 2) % h;
        for x in 0..w {
            let u = x as f32 / wm1;
            let du = (u - 0.5).abs() * 2.0;
            let sx = (x + w / 2) % w;
            let border = du.max(dv);
            let t = ((border - (1.0 - bw * 2.0)) / (bw * 2.0).max(1e-4)).clamp(0.0, 1.0);
            let wt = t * t * (3.0 - 2.0 * t);
            let a = img.pixels[y * w + x];
            let b = img.pixels[sy * w + sx];
            pixels.push([
                a[0] * (1.0 - wt) + b[0] * wt,
                a[1] * (1.0 - wt) + b[1] * wt,
                a[2] * (1.0 - wt) + b[2] * wt,
                a[3] * (1.0 - wt) + b[3] * wt,
            ]);
        }
    }
    LinearImageF32 {
        width: img.width,
        height: img.height,
        pixels,
    }
}

/// 1-Click Photo-to-PBR extraction: delights albedo, optionally makes seamless, derives Height,
/// Tangent Normal (Scharr OpenGL Y+), Roughness (inverse local contrast + micro-variance),
/// and 12-direction Horizon AO cleanly in 32-bit float linear light!
pub fn extract_pbr_from_photo(
    photo: &LinearImageF32,
    name: &str,
    normal_strength: f32,
    delight_strength: f32,
    make_seamless: bool,
) -> ZStudioResult<BakedMaterialSet> {
    let mut base = delight_albedo_linear(photo, delight_strength);
    if make_seamless {
        base = make_tileable_linear(&base, 0.22);
    }
    let w = base.width as usize;
    let h = base.height as usize;

    let base_plane = Arc::new(PlaneF32::from_linear_image(&base, false));
    // Height proxy: high-pass + mid-frequency luminance preserving physical micro-relief
    let luma_plane = PlaneF32 {
        width: w,
        height: h,
        pixels: base
            .pixels
            .iter()
            .map(|p| {
                let l = linear_to_srgb(linear_luma([p[0], p[1], p[2]])).clamp(0.0, 1.0);
                [l, l, l, 1.0]
            })
            .collect(),
        is_gray: true,
    };
    let smooth_h = periodic_blur_plane(&luma_plane, 1.5);
    let height_plane = Arc::new(smooth_h);
    let normal_plane = Arc::new(eval_height_to_normal(
        &height_plane,
        normal_strength.clamp(0.5, 16.0),
        false,
        true,
    ));
    let ao_plane = Arc::new(eval_height_to_ao(&height_plane, 10.0, 0.85, 12));

    // Roughness proxy: bright specular areas -> smoother, dark/high-frequency detail -> rougher
    let rough_blur = periodic_blur_plane(&luma_plane, 4.0);
    let rough_pixels = luma_plane
        .pixels
        .iter()
        .zip(&rough_blur.pixels)
        .map(|(l, b)| {
            let local_var = (l[0] - b[0]).abs() * 2.2;
            let r = (0.72 - l[0] * 0.28 + local_var).clamp(0.12, 0.96);
            [r, r, r, 1.0]
        })
        .collect();
    let roughness_plane = Arc::new(PlaneF32 {
        width: w,
        height: h,
        pixels: rough_pixels,
        is_gray: true,
    });
    let metallic_plane = Arc::new(PlaneF32::new_solid(w, h, [0.0, 0.0, 0.0, 1.0], true));

    Ok(BakedMaterialSet {
        name: name.to_string(),
        map_width: w,
        map_height: h,
        base_color: base_plane,
        normal: normal_plane,
        roughness: roughness_plane,
        metallic: metallic_plane,
        ao: ao_plane,
        height: height_plane,
        emissive: None,
        opacity: None,
    })
}

// ============================================================================
// 7. Declarative Channel-Packing Export Engine & MaterialX 1.39 `.mtlx`
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportPackPreset {
    #[default]
    GltfOrm,
    UnrealOrmDx,
    UnityHdrpMaskMap,
    UnityUrpMetallicSmoothness,
    BlenderPrincipled,
    GodotOrm,
    OpenPbrSeparate,
    MaterialX139,
}

impl ExportPackPreset {
    /// Centralized single source of truth for all engine channel-packing export presets.
    pub const ALL: &'static [(Self, &'static str, &'static str)] = &[
        (Self::GltfOrm, "gltf_orm", "glTF 2.0 ORM"),
        (Self::UnrealOrmDx, "unreal_orm_dx", "Unreal Engine (ORM + DX)"),
        (Self::UnityHdrpMaskMap, "unity_hdrp_mask_map", "Unity HDRP (MaskMap)"),
        (
            Self::UnityUrpMetallicSmoothness,
            "unity_urp_metallic_smoothness",
            "Unity URP (Met/Smooth)",
        ),
        (Self::BlenderPrincipled, "blender_principled", "Blender Principled"),
        (Self::GodotOrm, "godot_orm", "Godot 4 ORM"),
        (Self::OpenPbrSeparate, "open_pbr_separate", "OpenPBR Separate"),
        (Self::MaterialX139, "material_x139", "MaterialX 1.39 (.mtlx)"),
    ];

    pub fn slug(self) -> &'static str {
        Self::ALL
            .iter()
            .find_map(|&(p, slug, _)| (p == self).then_some(slug))
            .unwrap_or("gltf_orm")
    }

    pub fn label(self) -> &'static str {
        Self::ALL
            .iter()
            .find_map(|&(p, _, label)| (p == self).then_some(label))
            .unwrap_or("glTF 2.0 ORM")
    }

    pub fn from_name(raw: &str) -> Self {
        let key = raw.trim().to_ascii_lowercase().replace('-', "_");
        match key.as_str() {
            "unreal" | "unreal_orm_dx" | "ue5" => Self::UnrealOrmDx,
            "unity_hdrp" | "unity_hdrp_mask_map" | "hdrp" => Self::UnityHdrpMaskMap,
            "unity_urp" | "unity_urp_metallic_smoothness" | "urp" => {
                Self::UnityUrpMetallicSmoothness
            }
            "blender" | "blender_principled" => Self::BlenderPrincipled,
            "godot" | "godot_orm" => Self::GodotOrm,
            "openpbr" | "open_pbr_separate" | "separate" => Self::OpenPbrSeparate,
            "materialx" | "material_x139" | "mtlx" => Self::MaterialX139,
            _ => Self::GltfOrm,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ExportedMapFile {
    pub filename: String,
    pub usage: String,
    pub mime_type: &'static str,
    pub bytes: Vec<u8>,
}

fn flip_normal_y(src: &PlaneF32) -> PlaneF32 {
    let pixels = src
        .pixels
        .iter()
        .map(|p| [p[0], 1.0 - p[1], p[2], p[3]])
        .collect();
    PlaneF32 {
        width: src.width,
        height: src.height,
        pixels,
        is_gray: false,
    }
}

fn pack_rgba_planes(
    r: &PlaneF32,
    g: &PlaneF32,
    b: &PlaneF32,
    a: Option<&PlaneF32>,
    invert_a: bool,
) -> PlaneF32 {
    let n = r.width * r.height;
    let mut pixels = Vec::with_capacity(n);
    for i in 0..n {
        let av = a.map_or(1.0, |pa| pa.pixels[i][0]);
        pixels.push([
            r.pixels[i][0].clamp(0.0, 1.0),
            g.pixels[i][0].clamp(0.0, 1.0),
            b.pixels[i][0].clamp(0.0, 1.0),
            (if invert_a { 1.0 - av } else { av }).clamp(0.0, 1.0),
        ]);
    }
    PlaneF32 {
        width: r.width,
        height: r.height,
        pixels,
        is_gray: false,
    }
}

/// Serializes an atomic MaterialX 1.39 OpenPBR Surface `.mtlx` document referencing exported textures.
pub fn export_materialx_mtlx(
    name: &str,
    albedo_file: &str,
    normal_file: &str,
    roughness_file: &str,
    metallic_file: &str,
    height_file: &str,
    displacement_scale: f32,
) -> String {
    let clean = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect::<String>();
    let mat_id = if clean.is_empty() { "ZenkoMaterial".into() } else { clean };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<materialx version="1.39">
  <nodegraph name="NG_{mat_id}">
    <tiledimage name="img_albedo" type="color3">
      <input name="file" type="filename" value="{albedo_file}" colorspace="srgb_texture" />
    </tiledimage>
    <tiledimage name="img_normal" type="vector3">
      <input name="file" type="filename" value="{normal_file}" />
    </tiledimage>
    <normalmap name="nrm_map" type="vector3">
      <input name="in" type="vector3" nodename="img_normal" />
    </normalmap>
    <tiledimage name="img_rough" type="float">
      <input name="file" type="filename" value="{roughness_file}" />
    </tiledimage>
    <tiledimage name="img_metal" type="float">
      <input name="file" type="filename" value="{metallic_file}" />
    </tiledimage>
    <tiledimage name="img_height" type="float">
      <input name="file" type="filename" value="{height_file}" />
    </tiledimage>
    <output name="out_albedo" type="color3" nodename="img_albedo" />
    <output name="out_normal" type="vector3" nodename="nrm_map" />
    <output name="out_rough" type="float" nodename="img_rough" />
    <output name="out_metal" type="float" nodename="img_metal" />
    <output name="out_height" type="float" nodename="img_height" />
  </nodegraph>
  <open_pbr_surface name="SR_{mat_id}" type="surfaceshader">
    <input name="base_color" type="color3" nodegraph="NG_{mat_id}" output="out_albedo" />
    <input name="specular_roughness" type="float" nodegraph="NG_{mat_id}" output="out_rough" />
    <input name="base_metalness" type="float" nodegraph="NG_{mat_id}" output="out_metal" />
    <input name="geometry_normal" type="vector3" nodegraph="NG_{mat_id}" output="out_normal" />
  </open_pbr_surface>
  <displacement name="DISP_{mat_id}" type="displacementshader">
    <input name="displacement" type="float" nodegraph="NG_{mat_id}" output="out_height" />
    <input name="scale" type="float" value="{displacement_scale:.4}" />
  </displacement>
  <surfacematerial name="{mat_id}" type="material">
    <input name="surfaceshader" type="surfaceshader" nodename="SR_{mat_id}" />
    <input name="displacementshader" type="displacementshader" nodename="DISP_{mat_id}" />
  </surfacematerial>
</materialx>
"#
    )
}

/// Packs & encodes a `BakedMaterialSet` according to any engine-standard `ExportPackPreset`.
pub fn pack_material_export_files(
    set: &BakedMaterialSet,
    preset: ExportPackPreset,
    bit_depth_16: bool,
) -> ZStudioResult<Vec<ExportedMapFile>> {
    let stem = set
        .name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') { c } else { '_' })
        .collect::<String>();
    let mut files = Vec::new();
    let push_png = |files: &mut Vec<ExportedMapFile>, suffix: &str, usage: &str, plane: &PlaneF32, is_srgb: bool| -> ZStudioResult<()> {
        let bytes = plane.encode_png(is_srgb, bit_depth_16 && !is_srgb)?;
        files.push(ExportedMapFile {
            filename: format!("{stem}_{suffix}.png"),
            usage: usage.to_string(),
            mime_type: "image/png",
            bytes,
        });
        Ok(())
    };

    push_png(&mut files, "albedo", "base_color", &set.base_color, true)?;

    match preset {
        ExportPackPreset::GltfOrm | ExportPackPreset::GodotOrm => {
            let orm = pack_rgba_planes(&set.ao, &set.roughness, &set.metallic, None, false);
            push_png(&mut files, "orm", "orm_ao_rough_metal", &orm, false)?;
            push_png(&mut files, "normal", "normal_opengl", &set.normal, false)?;
        }
        ExportPackPreset::UnrealOrmDx => {
            let orm = pack_rgba_planes(&set.ao, &set.roughness, &set.metallic, None, false);
            let dx_nrm = flip_normal_y(&set.normal);
            push_png(&mut files, "ORM", "orm_ao_rough_metal", &orm, false)?;
            push_png(&mut files, "NormalDX", "normal_directx", &dx_nrm, false)?;
        }
        ExportPackPreset::UnityHdrpMaskMap => {
            let zeros = PlaneF32::new_solid(set.map_width, set.map_height, [0.0; 4], true);
            let mask_map = pack_rgba_planes(&set.metallic, &set.ao, &zeros, Some(&set.roughness), true);
            push_png(&mut files, "MaskMap", "unity_hdrp_maskmap", &mask_map, false)?;
            push_png(&mut files, "Normal", "normal_opengl", &set.normal, false)?;
        }
        ExportPackPreset::UnityUrpMetallicSmoothness => {
            let ms = pack_rgba_planes(&set.metallic, &set.metallic, &set.metallic, Some(&set.roughness), true);
            push_png(&mut files, "MetallicSmoothness", "unity_urp_ms", &ms, false)?;
            push_png(&mut files, "Normal", "normal_opengl", &set.normal, false)?;
            push_png(&mut files, "AO", "ambient_occlusion", &set.ao, false)?;
        }
        ExportPackPreset::BlenderPrincipled | ExportPackPreset::OpenPbrSeparate => {
            push_png(&mut files, "normal", "normal_opengl", &set.normal, false)?;
            push_png(&mut files, "roughness", "roughness", &set.roughness, false)?;
            push_png(&mut files, "metallic", "metallic", &set.metallic, false)?;
            push_png(&mut files, "ao", "ambient_occlusion", &set.ao, false)?;
            push_png(&mut files, "height", "height", &set.height, false)?;
        }
        ExportPackPreset::MaterialX139 => {
            push_png(&mut files, "normal", "normal_opengl", &set.normal, false)?;
            push_png(&mut files, "roughness", "roughness", &set.roughness, false)?;
            push_png(&mut files, "metallic", "metallic", &set.metallic, false)?;
            push_png(&mut files, "ao", "ambient_occlusion", &set.ao, false)?;
            push_png(&mut files, "height", "height", &set.height, false)?;
            let mtlx = export_materialx_mtlx(
                &stem,
                &format!("{stem}_albedo.png"),
                &format!("{stem}_normal.png"),
                &format!("{stem}_roughness.png"),
                &format!("{stem}_metallic.png"),
                &format!("{stem}_height.png"),
                0.04,
            );
            files.push(ExportedMapFile {
                filename: format!("{stem}.mtlx"),
                usage: "materialx_openpbr".into(),
                mime_type: "application/xml; charset=utf-8",
                bytes: mtlx.into_bytes(),
            });
        }
    }

    if let Some(ref em) = set.emissive {
        push_png(&mut files, "emissive", "emissive", em, true)?;
    }
    Ok(files)
}

// ============================================================================
// 8. 14 Built-In Declarative Procedural PBR Material Graph Presets
// ============================================================================

fn lin_hex(r: u8, g: u8, b: u8) -> [f32; 4] {
    [srgb_u8_to_linear(r), srgb_u8_to_linear(g), srgb_u8_to_linear(b), 1.0]
}

fn node(id: &str, op: MatNodeOp) -> MatNodeSpec {
    MatNodeSpec {
        id: id.to_string(),
        op,
    }
}

/// Compiles any of the 14 built-in procedural PBR material presets into an editable `MaterialGraphSpec`.
pub fn compile_material_preset(preset_id: &str, size: u32, seed: u32) -> Option<MaterialGraphSpec> {
    let key = preset_id.trim().to_ascii_lowercase().replace('-', "_");
    let mut outputs = BTreeMap::new();
    let (name, nodes) = match key.as_str() {
        "brushed_steel" => {
            outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
            outputs.insert(PbrChannelUsage::Roughness, "rough".into());
            outputs.insert(PbrChannelUsage::Metallic, "metal".into());
            outputs.insert(PbrChannelUsage::Height, "streaks".into());
            outputs.insert(PbrChannelUsage::Normal, "nrm".into());
            (
                "brushed_steel",
                vec![
                    node("streaks", MatNodeOp::AnisotropicNoise { scale_x: 3, scale_y: 64, octaves: 4, angle_deg: 0.0, seed_offset: 0 }),
                    node("albedo", MatNodeOp::GradientMap { input: "streaks".into(), smooth: true, stops: vec![
                        ColorRampStop { pos: 0.0, color: lin_hex(162, 168, 174) },
                        ColorRampStop { pos: 1.0, color: lin_hex(214, 219, 224) },
                    ]}),
                    node("rough", MatNodeOp::Levels { input: "streaks".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.18, out_high: 0.38, invert: false }),
                    node("metal", MatNodeOp::UniformGray { value: 0.96 }),
                    node("nrm", MatNodeOp::HeightToNormal { input: "streaks".into(), intensity: 2.2, directx_y: false, scharr: true }),
                ],
            )
        }
        "brushed_gold" => {
            outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
            outputs.insert(PbrChannelUsage::Roughness, "rough".into());
            outputs.insert(PbrChannelUsage::Metallic, "metal".into());
            outputs.insert(PbrChannelUsage::Height, "streaks".into());
            outputs.insert(PbrChannelUsage::Normal, "nrm".into());
            (
                "brushed_gold",
                vec![
                    node("streaks", MatNodeOp::AnisotropicNoise { scale_x: 3, scale_y: 56, octaves: 4, angle_deg: 0.0, seed_offset: 3 }),
                    node("albedo", MatNodeOp::GradientMap { input: "streaks".into(), smooth: true, stops: vec![
                        ColorRampStop { pos: 0.0, color: lin_hex(212, 162, 62) },
                        ColorRampStop { pos: 1.0, color: lin_hex(248, 214, 118) },
                    ]}),
                    node("rough", MatNodeOp::Levels { input: "streaks".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.14, out_high: 0.30, invert: false }),
                    node("metal", MatNodeOp::UniformGray { value: 1.0 }),
                    node("nrm", MatNodeOp::HeightToNormal { input: "streaks".into(), intensity: 1.8, directx_y: false, scharr: true }),
                ],
            )
        }
        "worn_painted_metal" => {
            outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
            outputs.insert(PbrChannelUsage::Roughness, "rough".into());
            outputs.insert(PbrChannelUsage::Metallic, "metal".into());
            outputs.insert(PbrChannelUsage::Height, "paint_mask".into());
            outputs.insert(PbrChannelUsage::Normal, "nrm".into());
            (
                "worn_painted_metal",
                vec![
                    node("grunge", MatNodeOp::SimplexFbm { scale: 6, octaves: 5, persistence: 0.55, style: FbmStyle::Standard, seed_offset: 1 }),
                    node("chips", MatNodeOp::SlopeBlur { input: "grunge".into(), slope: "grunge".into(), intensity: 5.0, samples: 6, mode: SlopeBlurMode::Min }),
                    node("paint_mask", MatNodeOp::HistogramScan { input: "chips".into(), position: 0.62, contrast: 0.85, invert: false }),
                    node("bare_metal", MatNodeOp::UniformColor { color: lin_hex(172, 176, 182) }),
                    node("paint_col", MatNodeOp::UniformColor { color: lin_hex(218, 86, 42) }),
                    node("albedo", MatNodeOp::Blend { bg: "bare_metal".into(), fg: "paint_col".into(), mask: Some("paint_mask".into()), mode: BlendMode::Normal, opacity: 1.0 }),
                    node("metal", MatNodeOp::Levels { input: "paint_mask".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.0, out_high: 0.94, invert: true }),
                    node("rough", MatNodeOp::Levels { input: "paint_mask".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.24, out_high: 0.62, invert: false }),
                    node("nrm", MatNodeOp::HeightToNormal { input: "paint_mask".into(), intensity: 3.2, directx_y: false, scharr: true }),
                ],
            )
        }
        "oxidized_copper" => {
            outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
            outputs.insert(PbrChannelUsage::Roughness, "rough".into());
            outputs.insert(PbrChannelUsage::Metallic, "metal".into());
            outputs.insert(PbrChannelUsage::Height, "patina".into());
            outputs.insert(PbrChannelUsage::Normal, "nrm".into());
            (
                "oxidized_copper",
                vec![
                    node("noise", MatNodeOp::SimplexFbm { scale: 5, octaves: 5, persistence: 0.58, style: FbmStyle::Standard, seed_offset: 5 }),
                    node("patina", MatNodeOp::HistogramScan { input: "noise".into(), position: 0.48, contrast: 0.65, invert: false }),
                    node("copper_c", MatNodeOp::UniformColor { color: lin_hex(210, 122, 82) }),
                    node("verdigris", MatNodeOp::UniformColor { color: lin_hex(78, 152, 134) }),
                    node("albedo", MatNodeOp::Blend { bg: "copper_c".into(), fg: "verdigris".into(), mask: Some("patina".into()), mode: BlendMode::Normal, opacity: 1.0 }),
                    node("metal", MatNodeOp::Levels { input: "patina".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.05, out_high: 0.96, invert: true }),
                    node("rough", MatNodeOp::Levels { input: "patina".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.22, out_high: 0.84, invert: false }),
                    node("nrm", MatNodeOp::HeightToNormal { input: "noise".into(), intensity: 3.0, directx_y: false, scharr: true }),
                ],
            )
        }
        "carbon_fiber" => {
            outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
            outputs.insert(PbrChannelUsage::Roughness, "rough".into());
            outputs.insert(PbrChannelUsage::Metallic, "metal".into());
            outputs.insert(PbrChannelUsage::Height, "weave".into());
            outputs.insert(PbrChannelUsage::Normal, "nrm".into());
            (
                "carbon_fiber",
                vec![
                    node("weave", MatNodeOp::TilePattern { pattern: TilePatternKind::BasketWeave, rows: 16, cols: 16, stagger: 0.5, mortar_x: 0.04, mortar_y: 0.04, bevel: 0.14, luma_vary: 0.0, tilt_vary: 0.0, seed_offset: 0 }),
                    node("albedo", MatNodeOp::GradientMap { input: "weave".into(), smooth: true, stops: vec![
                        ColorRampStop { pos: 0.0, color: lin_hex(16, 17, 20) },
                        ColorRampStop { pos: 1.0, color: lin_hex(54, 58, 64) },
                    ]}),
                    node("rough", MatNodeOp::Levels { input: "weave".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.16, out_high: 0.42, invert: true }),
                    node("metal", MatNodeOp::UniformGray { value: 0.18 }),
                    node("nrm", MatNodeOp::HeightToNormal { input: "weave".into(), intensity: 4.5, directx_y: false, scharr: true }),
                ],
            )
        }
        "anodized_aluminum" => {
            outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
            outputs.insert(PbrChannelUsage::Roughness, "rough".into());
            outputs.insert(PbrChannelUsage::Metallic, "metal".into());
            outputs.insert(PbrChannelUsage::Height, "grain".into());
            outputs.insert(PbrChannelUsage::Normal, "nrm".into());
            (
                "anodized_aluminum",
                vec![
                    node("grain", MatNodeOp::PerlinNoise { scale: 48, octaves: 3, persistence: 0.5, lacunarity: 2.0, seed_offset: 7 }),
                    node("albedo", MatNodeOp::GradientMap { input: "grain".into(), smooth: true, stops: vec![
                        ColorRampStop { pos: 0.0, color: lin_hex(42, 46, 54) },
                        ColorRampStop { pos: 1.0, color: lin_hex(68, 74, 84) },
                    ]}),
                    node("rough", MatNodeOp::Levels { input: "grain".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.28, out_high: 0.42, invert: false }),
                    node("metal", MatNodeOp::UniformGray { value: 0.92 }),
                    node("nrm", MatNodeOp::HeightToNormal { input: "grain".into(), intensity: 1.2, directx_y: false, scharr: true }),
                ],
            )
        }
        "oak_wood" => {
            outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
            outputs.insert(PbrChannelUsage::Roughness, "rough".into());
            outputs.insert(PbrChannelUsage::Metallic, "metal".into());
            outputs.insert(PbrChannelUsage::Height, "grain".into());
            outputs.insert(PbrChannelUsage::Normal, "nrm".into());
            (
                "oak_wood",
                vec![
                    node("fibers", MatNodeOp::AnisotropicNoise { scale_x: 2, scale_y: 28, octaves: 5, angle_deg: 0.0, seed_offset: 11 }),
                    node("warp_src", MatNodeOp::PerlinNoise { scale: 4, octaves: 3, persistence: 0.5, lacunarity: 2.0, seed_offset: 13 }),
                    node("grain", MatNodeOp::DirectionalWarp { input: "fibers".into(), intensity_map: "warp_src".into(), intensity: 0.08, angle_deg: 90.0 }),
                    node("albedo", MatNodeOp::GradientMap { input: "grain".into(), smooth: true, stops: vec![
                        ColorRampStop { pos: 0.0, color: lin_hex(88, 52, 26) },
                        ColorRampStop { pos: 0.55, color: lin_hex(148, 96, 52) },
                        ColorRampStop { pos: 1.0, color: lin_hex(184, 134, 82) },
                    ]}),
                    node("rough", MatNodeOp::Levels { input: "grain".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.36, out_high: 0.68, invert: true }),
                    node("metal", MatNodeOp::UniformGray { value: 0.0 }),
                    node("nrm", MatNodeOp::HeightToNormal { input: "grain".into(), intensity: 3.5, directx_y: false, scharr: true }),
                ],
            )
        }
        "brick_mortar" => {
            outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
            outputs.insert(PbrChannelUsage::Roughness, "rough".into());
            outputs.insert(PbrChannelUsage::Metallic, "metal".into());
            outputs.insert(PbrChannelUsage::Height, "height".into());
            outputs.insert(PbrChannelUsage::Normal, "nrm".into());
            outputs.insert(PbrChannelUsage::AmbientOcclusion, "ao".into());
            (
                "brick_mortar",
                vec![
                    node("bricks", MatNodeOp::TilePattern { pattern: TilePatternKind::Brick, rows: 10, cols: 5, stagger: 0.5, mortar_x: 0.05, mortar_y: 0.09, bevel: 0.07, luma_vary: 0.28, tilt_vary: 0.14, seed_offset: 0 }),
                    node("grit", MatNodeOp::SimplexFbm { scale: 12, octaves: 5, persistence: 0.55, style: FbmStyle::Standard, seed_offset: 9 }),
                    node("chipped", MatNodeOp::SlopeBlur { input: "bricks".into(), slope: "grit".into(), intensity: 3.0, samples: 5, mode: SlopeBlurMode::Min }),
                    node("height", MatNodeOp::Blend { bg: "chipped".into(), fg: "grit".into(), mask: None, mode: BlendMode::Overlay, opacity: 0.25 }),
                    node("albedo", MatNodeOp::GradientMap { input: "height".into(), smooth: true, stops: vec![
                        ColorRampStop { pos: 0.0, color: lin_hex(128, 122, 114) },
                        ColorRampStop { pos: 0.22, color: lin_hex(142, 134, 126) },
                        ColorRampStop { pos: 0.32, color: lin_hex(132, 54, 38) },
                        ColorRampStop { pos: 0.72, color: lin_hex(174, 72, 46) },
                        ColorRampStop { pos: 1.0, color: lin_hex(196, 94, 58) },
                    ]}),
                    node("rough", MatNodeOp::Levels { input: "height".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.62, out_high: 0.94, invert: true }),
                    node("metal", MatNodeOp::UniformGray { value: 0.0 }),
                    node("nrm", MatNodeOp::HeightToNormal { input: "height".into(), intensity: 6.5, directx_y: false, scharr: true }),
                    node("ao", MatNodeOp::HeightToAo { input: "height".into(), radius_px: 12.0, strength: 1.0, directions: 12 }),
                ],
            )
        }
        "weathered_concrete" => {
            outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
            outputs.insert(PbrChannelUsage::Roughness, "rough".into());
            outputs.insert(PbrChannelUsage::Metallic, "metal".into());
            outputs.insert(PbrChannelUsage::Height, "height".into());
            outputs.insert(PbrChannelUsage::Normal, "nrm".into());
            (
                "weathered_concrete",
                vec![
                    node("base_n", MatNodeOp::SimplexFbm { scale: 6, octaves: 6, persistence: 0.6, style: FbmStyle::Standard, seed_offset: 17 }),
                    node("pits", MatNodeOp::FxMapScatter { count: 96, shape: FxStampShape::Paraboloid, size_min: 0.015, size_max: 0.05, aspect: 1.0, rotation_jitter_deg: 360.0, opacity_min: 0.25, opacity_max: 0.7, blend: FxScatterBlend::Max, seed_offset: 19 }),
                    node("height", MatNodeOp::Blend { bg: "base_n".into(), fg: "pits".into(), mask: None, mode: BlendMode::Multiply, opacity: 0.35 }),
                    node("albedo", MatNodeOp::GradientMap { input: "height".into(), smooth: true, stops: vec![
                        ColorRampStop { pos: 0.0, color: lin_hex(96, 94, 90) },
                        ColorRampStop { pos: 0.6, color: lin_hex(142, 140, 134) },
                        ColorRampStop { pos: 1.0, color: lin_hex(174, 172, 166) },
                    ]}),
                    node("rough", MatNodeOp::Levels { input: "height".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.68, out_high: 0.95, invert: true }),
                    node("metal", MatNodeOp::UniformGray { value: 0.0 }),
                    node("nrm", MatNodeOp::HeightToNormal { input: "height".into(), intensity: 4.5, directx_y: false, scharr: true }),
                ],
            )
        }
        "mossy_cobblestone" => {
            outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
            outputs.insert(PbrChannelUsage::Roughness, "rough".into());
            outputs.insert(PbrChannelUsage::Metallic, "metal".into());
            outputs.insert(PbrChannelUsage::Height, "stones".into());
            outputs.insert(PbrChannelUsage::Normal, "nrm".into());
            outputs.insert(PbrChannelUsage::AmbientOcclusion, "ao".into());
            (
                "mossy_cobblestone",
                vec![
                    node("cells", MatNodeOp::VoronoiCells { scale: 6, jitter: 0.85, metric: DistanceMetric::Euclidean, mode: VoronoiMode::EdgeBevel, seed_offset: 23 }),
                    node("detail", MatNodeOp::SimplexFbm { scale: 12, octaves: 5, persistence: 0.55, style: FbmStyle::Ridged, seed_offset: 29 }),
                    node("stones", MatNodeOp::Blend { bg: "cells".into(), fg: "detail".into(), mask: None, mode: BlendMode::Multiply, opacity: 0.3 }),
                    node("moss_h", MatNodeOp::PerlinNoise { scale: 10, octaves: 4, persistence: 0.6, lacunarity: 2.0, seed_offset: 31 }),
                    node("stone_c", MatNodeOp::GradientMap { input: "stones".into(), smooth: true, stops: vec![
                        ColorRampStop { pos: 0.0, color: lin_hex(52, 50, 48) },
                        ColorRampStop { pos: 0.5, color: lin_hex(114, 112, 108) },
                        ColorRampStop { pos: 1.0, color: lin_hex(152, 148, 142) },
                    ]}),
                    node("moss_c", MatNodeOp::GradientMap { input: "moss_h".into(), smooth: true, stops: vec![
                        ColorRampStop { pos: 0.0, color: lin_hex(34, 62, 24) },
                        ColorRampStop { pos: 1.0, color: lin_hex(88, 128, 46) },
                    ]}),
                    node("albedo", MatNodeOp::HeightBlend { bg: "stone_c".into(), fg: "moss_c".into(), bg_height: "stones".into(), fg_height: "moss_h".into(), contrast: 0.82, offset: -0.18 }),
                    node("rough", MatNodeOp::Levels { input: "stones".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.58, out_high: 0.94, invert: true }),
                    node("metal", MatNodeOp::UniformGray { value: 0.0 }),
                    node("nrm", MatNodeOp::HeightToNormal { input: "stones".into(), intensity: 7.0, directx_y: false, scharr: true }),
                    node("ao", MatNodeOp::HeightToAo { input: "stones".into(), radius_px: 14.0, strength: 1.0, directions: 12 }),
                ],
            )
        }
        "pebbled_leather" => {
            outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
            outputs.insert(PbrChannelUsage::Roughness, "rough".into());
            outputs.insert(PbrChannelUsage::Metallic, "metal".into());
            outputs.insert(PbrChannelUsage::Height, "cells".into());
            outputs.insert(PbrChannelUsage::Normal, "nrm".into());
            (
                "pebbled_leather",
                vec![
                    node("cells", MatNodeOp::VoronoiCells { scale: 22, jitter: 0.85, metric: DistanceMetric::Euclidean, mode: VoronoiMode::EdgeBevel, seed_offset: 37 }),
                    node("albedo", MatNodeOp::GradientMap { input: "cells".into(), smooth: true, stops: vec![
                        ColorRampStop { pos: 0.0, color: lin_hex(42, 24, 16) },
                        ColorRampStop { pos: 1.0, color: lin_hex(92, 54, 34) },
                    ]}),
                    node("rough", MatNodeOp::Levels { input: "cells".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.34, out_high: 0.64, invert: true }),
                    node("metal", MatNodeOp::UniformGray { value: 0.0 }),
                    node("nrm", MatNodeOp::HeightToNormal { input: "cells".into(), intensity: 4.0, directx_y: false, scharr: true }),
                ],
            )
        }
        "woven_fabric" => {
            outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
            outputs.insert(PbrChannelUsage::Roughness, "rough".into());
            outputs.insert(PbrChannelUsage::Metallic, "metal".into());
            outputs.insert(PbrChannelUsage::Height, "weave".into());
            outputs.insert(PbrChannelUsage::Normal, "nrm".into());
            (
                "woven_fabric",
                vec![
                    node("weave", MatNodeOp::TilePattern { pattern: TilePatternKind::BasketWeave, rows: 24, cols: 24, stagger: 0.5, mortar_x: 0.06, mortar_y: 0.06, bevel: 0.18, luma_vary: 0.08, tilt_vary: 0.0, seed_offset: 41 }),
                    node("albedo", MatNodeOp::GradientMap { input: "weave".into(), smooth: true, stops: vec![
                        ColorRampStop { pos: 0.0, color: lin_hex(36, 44, 58) },
                        ColorRampStop { pos: 1.0, color: lin_hex(86, 102, 128) },
                    ]}),
                    node("rough", MatNodeOp::Levels { input: "weave".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.72, out_high: 0.96, invert: true }),
                    node("metal", MatNodeOp::UniformGray { value: 0.0 }),
                    node("nrm", MatNodeOp::HeightToNormal { input: "weave".into(), intensity: 4.2, directx_y: false, scharr: true }),
                ],
            )
        }
        "ceramic_tile" => {
            outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
            outputs.insert(PbrChannelUsage::Roughness, "rough".into());
            outputs.insert(PbrChannelUsage::Metallic, "metal".into());
            outputs.insert(PbrChannelUsage::Height, "tiles".into());
            outputs.insert(PbrChannelUsage::Normal, "nrm".into());
            (
                "ceramic_tile",
                vec![
                    node("tiles", MatNodeOp::TilePattern { pattern: TilePatternKind::Hex, rows: 8, cols: 8, stagger: 0.5, mortar_x: 0.06, mortar_y: 0.06, bevel: 0.08, luma_vary: 0.12, tilt_vary: 0.0, seed_offset: 43 }),
                    node("albedo", MatNodeOp::GradientMap { input: "tiles".into(), smooth: true, stops: vec![
                        ColorRampStop { pos: 0.0, color: lin_hex(120, 118, 114) },
                        ColorRampStop { pos: 0.25, color: lin_hex(212, 214, 216) },
                        ColorRampStop { pos: 1.0, color: lin_hex(242, 240, 236) },
                    ]}),
                    node("rough", MatNodeOp::Levels { input: "tiles".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.08, out_high: 0.78, invert: true }),
                    node("metal", MatNodeOp::UniformGray { value: 0.0 }),
                    node("nrm", MatNodeOp::HeightToNormal { input: "tiles".into(), intensity: 5.0, directx_y: false, scharr: true }),
                ],
            )
        }
        "hammered_iron" => {
            outputs.insert(PbrChannelUsage::BaseColor, "albedo".into());
            outputs.insert(PbrChannelUsage::Roughness, "rough".into());
            outputs.insert(PbrChannelUsage::Metallic, "metal".into());
            outputs.insert(PbrChannelUsage::Height, "dimples".into());
            outputs.insert(PbrChannelUsage::Normal, "nrm".into());
            (
                "hammered_iron",
                vec![
                    node("dimples", MatNodeOp::VoronoiCells { scale: 10, jitter: 0.9, metric: DistanceMetric::Euclidean, mode: VoronoiMode::F1, seed_offset: 47 }),
                    node("albedo", MatNodeOp::GradientMap { input: "dimples".into(), smooth: true, stops: vec![
                        ColorRampStop { pos: 0.0, color: lin_hex(52, 54, 58) },
                        ColorRampStop { pos: 1.0, color: lin_hex(112, 116, 122) },
                    ]}),
                    node("rough", MatNodeOp::Levels { input: "dimples".into(), in_low: 0.0, in_mid: 0.5, in_high: 1.0, out_low: 0.26, out_high: 0.56, invert: false }),
                    node("metal", MatNodeOp::UniformGray { value: 0.92 }),
                    node("nrm", MatNodeOp::HeightToNormal { input: "dimples".into(), intensity: 5.5, directx_y: false, scharr: true }),
                ],
            )
        }
        _ => return None,
    };

    Some(MaterialGraphSpec {
        name: name.to_string(),
        size: size.clamp(MIN_MATERIAL_MAP_DIM, MAX_MATERIAL_MAP_DIM),
        seed,
        nodes,
        outputs,
    })
}

/// Evaluates an arbitrary `ResolvedMaterial3D`'s `ProceduralTexture3D` pattern into baked 2D PBR maps
/// (`(base_color, orm, normal)`) so `.glb` export faithfully preserves procedural surface detail!
pub fn bake_procedural_material_to_textures(
    mat: &super::ResolvedMaterial3D,
    dim: usize,
) -> (Arc<Texture2D>, Arc<Texture2D>, Arc<Texture2D>) {
    let d = dim.clamp(64, 512);
    let mut base_px = Vec::with_capacity(d * d);
    let mut orm_px = Vec::with_capacity(d * d);
    let mut h_px = Vec::with_capacity(d * d);
    let mut flat_mat = mat.clone();
    flat_mat.base_color_map = None;
    flat_mat.normal_map = None;
    flat_mat.metallic_roughness_map = None;
    flat_mat.ao_map = None;
    flat_mat.emissive_map = None;
    flat_mat.height_map = None;

    for y in 0..d {
        let v = (y as f32 + 0.5) / d as f32;
        for x in 0..d {
            let u = (x as f32 + 0.5) / d as f32;
            let wp = Vec3::new(u * 2.0 - 1.0, v * 2.0 - 1.0, 0.0);
            let (albedo, metal, rough, alpha, ao, _, _) = super::pbr_extra::sample_material_surface(
                &flat_mat,
                wp,
                Vec3::new(0.0, 0.0, 1.0),
                [1.0, 0.0, 0.0, 1.0],
                super::math::Vec2::new(u, v),
            );
            base_px.push([
                albedo.x.clamp(0.0, 1.0),
                albedo.y.clamp(0.0, 1.0),
                albedo.z.clamp(0.0, 1.0),
                (alpha * mat.opacity).clamp(0.0, 1.0),
            ]);
            orm_px.push([ao.clamp(0.0, 1.0), rough.clamp(0.04, 1.0), metal.clamp(0.0, 1.0), 1.0]);
            let hv = linear_luma([albedo.x, albedo.y, albedo.z]).clamp(0.0, 1.0);
            h_px.push([hv, hv, hv, 1.0]);
        }
    }
    let h_plane = PlaneF32 {
        width: d,
        height: d,
        pixels: h_px,
        is_gray: true,
    };
    let n_plane = eval_height_to_normal(
        &h_plane,
        (mat.bump_strength.max(0.25) * 4.5).clamp(1.0, 10.0),
        false,
        true,
    );
    (
        Arc::new(Texture2D { width: d, height: d, pixels: base_px }),
        Arc::new(Texture2D { width: d, height: d, pixels: orm_px }),
        n_plane.to_texture2d(),
    )
}
