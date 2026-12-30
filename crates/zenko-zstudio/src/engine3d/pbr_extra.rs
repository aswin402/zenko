//! Extended Three.js r180+ / Filament Physical Shading, 2D Image Texture Sampling,
//! Smooth Triplanar & Procedural fBM/Voronoi/Brick/Fabric Patterns, Anisotropic GGX
//! (`KHR_materials_anisotropy`), Chromatic Glass Dispersion (`KHR_materials_dispersion`),
//! and Analytical Horizon-Clipped LTC `RectAreaLight` (Heitz et al. 2016).
//!
//! Pure Rust, zero external crates, zero regex, zero `.unwrap()` in production.

use super::constants::MAX_TEXTURE2D_DIM;
use super::environment::DfgLut;
use super::material_graph::{NormalCombineMode, combine_tangent_normals};
use super::math::{Vec2, Vec3, build_onb, srgb_u8_to_linear};
use super::{ProceduralTexture3D, ResolvedMaterial3D, UvTransform2D};
use crate::darkroom::linear_to_srgb;
use crate::error::ZStudioResult;
use crate::motion::noise_3d;
use crate::photo_ops::{RgbaImage, decode_image_rgba};
use serde::{Deserialize, Serialize};
use std::f32::consts::PI;

/// 2D texture coordinate wrapping mode (glTF 2.0 `sampler.wrapS` / `wrapT`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextureWrapMode {
    #[default]
    Repeat,
    ClampToEdge,
    MirroredRepeat,
}

#[inline]
fn apply_wrap_coord(c: f32, mode: TextureWrapMode) -> f32 {
    match mode {
        TextureWrapMode::Repeat => c.rem_euclid(1.0),
        TextureWrapMode::ClampToEdge => c.clamp(0.0, 1.0),
        TextureWrapMode::MirroredRepeat => {
            let m = c.rem_euclid(2.0);
            if m <= 1.0 { m } else { 2.0 - m }
        }
    }
}

// ============================================================================
// Decoded 2D Texture Map (`Texture2D`) for Embedded `.glb` PBR Maps
// ============================================================================

#[derive(Debug, Clone)]
pub struct Texture2D {
    pub width: usize,
    pub height: usize,
    /// Linear RGBA texels (`[r, g, b, a]` in `0..=1`).
    pub pixels: Vec<[f32; 4]>,
}

impl Texture2D {
    /// Decodes embedded PNG/JPEG/WebP/GIF bytes into a bounded linear/raw `Texture2D`.
    pub fn from_image_bytes(bytes: &[u8], is_srgb: bool) -> Option<Self> {
        let img = decode_image_rgba(bytes).ok()?;
        let src_w = img.width as usize;
        let src_h = img.height as usize;
        if src_w == 0 || src_h == 0 {
            return None;
        }
        // Downsample cleanly if larger than `MAX_TEXTURE2D_DIM` to keep RAM bounded
        let stride = (src_w.max(src_h).div_ceil(MAX_TEXTURE2D_DIM)).max(1);
        let w = (src_w / stride).max(1);
        let h = (src_h / stride).max(1);
        let mut pixels = Vec::with_capacity(w * h);
        for y in 0..h {
            let sy = (y * stride).min(src_h - 1);
            for x in 0..w {
                let sx = (x * stride).min(src_w - 1);
                let o = (sy * src_w + sx) * 4;
                let r = img.pixels[o];
                let g = img.pixels[o + 1];
                let b = img.pixels[o + 2];
                let a = f32::from(img.pixels[o + 3]) / 255.0;
                let rgb = if is_srgb {
                    [srgb_u8_to_linear(r), srgb_u8_to_linear(g), srgb_u8_to_linear(b)]
                } else {
                    [f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0]
                };
                pixels.push([rgb[0], rgb[1], rgb[2], a]);
            }
        }
        Some(Self {
            width: w,
            height: h,
            pixels,
        })
    }

    /// Bilinear repeat-wrapping sample at UV `(u, v)`.
    #[inline]
    pub fn sample_bilinear(&self, uv: Vec2) -> [f32; 4] {
        self.sample_bilinear_wrapped(uv, TextureWrapMode::Repeat, TextureWrapMode::Repeat)
    }

    /// Bilinear sample with configurable glTF 2.0 wrap modes (`Repeat` / `ClampToEdge` / `MirroredRepeat`).
    #[inline]
    pub fn sample_bilinear_wrapped(
        &self,
        uv: Vec2,
        wrap_u: TextureWrapMode,
        wrap_v: TextureWrapMode,
    ) -> [f32; 4] {
        let u = apply_wrap_coord(uv.x, wrap_u);
        let v = apply_wrap_coord(uv.y, wrap_v);
        let fx = u * (self.width as f32) - 0.5;
        let fy = v * (self.height as f32) - 0.5;
        let (x0, x1) = match wrap_u {
            TextureWrapMode::ClampToEdge | TextureWrapMode::MirroredRepeat => {
                let i0 = (fx.floor() as i32).clamp(0, self.width as i32 - 1) as usize;
                let i1 = (i0 + 1).min(self.width - 1);
                (i0, i1)
            }
            TextureWrapMode::Repeat => {
                let i0 = (fx.floor() as i32).rem_euclid(self.width as i32) as usize;
                (i0, (i0 + 1) % self.width)
            }
        };
        let (y0, y1) = match wrap_v {
            TextureWrapMode::ClampToEdge | TextureWrapMode::MirroredRepeat => {
                let i0 = (fy.floor() as i32).clamp(0, self.height as i32 - 1) as usize;
                let i1 = (i0 + 1).min(self.height - 1);
                (i0, i1)
            }
            TextureWrapMode::Repeat => {
                let i0 = (fy.floor() as i32).rem_euclid(self.height as i32) as usize;
                (i0, (i0 + 1) % self.height)
            }
        };
        let tx = fx - fx.floor();
        let ty = fy - fy.floor();
        let c00 = self.pixels[y0 * self.width + x0];
        let c10 = self.pixels[y0 * self.width + x1];
        let c01 = self.pixels[y1 * self.width + x0];
        let c11 = self.pixels[y1 * self.width + x1];
        let mut out = [0.0_f32; 4];
        for k in 0..4 {
            let top = c00[k] + (c10[k] - c00[k]) * tx;
            let bot = c01[k] + (c11[k] - c01[k]) * tx;
            out[k] = top + (bot - top) * ty;
        }
        out
    }

    /// Smooth power-4 triplanar projection sampling for arbitrary 2D PBR maps (zero UV seams!).
    #[inline]
    pub fn sample_triplanar_bilinear(
        &self,
        wp: Vec3,
        normal: Vec3,
        scale: f32,
        uv_xf: UvTransform2D,
    ) -> [f32; 4] {
        let an = normal.abs();
        let wx = an.x.powi(4);
        let wy = an.y.powi(4);
        let wz = an.z.powi(4);
        let inv = 1.0 / (wx + wy + wz).max(1e-5);
        let s = scale.max(0.05) * 0.5;
        let sx = self.sample_bilinear(uv_xf.apply(Vec2::new(wp.z * s, wp.y * s)));
        let sy = self.sample_bilinear(uv_xf.apply(Vec2::new(wp.x * s, wp.z * s)));
        let sz = self.sample_bilinear(uv_xf.apply(Vec2::new(wp.x * s, wp.y * s)));
        let mut out = [0.0_f32; 4];
        for k in 0..4 {
            out[k] = (sx[k] * wx + sy[k] * wy + sz[k] * wz) * inv;
        }
        out
    }

    /// Encodes this `Texture2D` to compact PNG bytes (sRGB for color/emissive, linear for data maps).
    pub fn encode_png_bytes(&self, is_srgb: bool) -> ZStudioResult<Vec<u8>> {
        let mut rgba = vec![0u8; self.width * self.height * 4];
        for (i, p) in self.pixels.iter().enumerate() {
            let o = i * 4;
            for k in 0..3 {
                let c = p[k].clamp(0.0, 1.0);
                let v = if is_srgb { linear_to_srgb(c) } else { c };
                rgba[o + k] = (v * 255.0 + 0.5) as u8;
            }
            rgba[o + 3] = (p[3].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
        RgbaImage::from_raw(self.width as u32, self.height as u32, rgba)?.encode_png()
    }
}

/// Applies a tangent-space RGB normal map (`[0..1] -> [-1..1]`) to the interpolated vertex normal.
#[inline]
pub fn apply_tangent_normal_map(
    raw_normal: Vec3,
    tangent4: [f32; 4],
    map_rgb: [f32; 4],
    normal_scale: f32,
) -> Vec3 {
    let n = raw_normal.normalize();
    let t_raw = Vec3::new(tangent4[0], tangent4[1], tangent4[2]);
    let t_ortho = t_raw.sub(n.scale(n.dot(t_raw)));
    let (t, b) = if t_ortho.len_sq() > 1e-6 {
        let tn = t_ortho.normalize();
        let hand = if tangent4[3] < 0.0 { -1.0 } else { 1.0 };
        (tn, n.cross(tn).scale(hand))
    } else {
        build_onb(n)
    };
    let nx = (map_rgb[0] * 2.0 - 1.0) * normal_scale;
    let ny = (map_rgb[1] * 2.0 - 1.0) * normal_scale;
    let nz = (map_rgb[2] * 2.0 - 1.0).max(0.05);
    t.scale(nx).add(b.scale(ny)).add(n.scale(nz)).normalize()
}

// ============================================================================
// Smooth Triplanar + Rich Procedural Material Evaluator (fBM, Voronoi, Brick, Fabric)
// ============================================================================

/// Evaluates 4-octave fractal Brownian motion (fBM) in 3D.
#[inline]
pub fn fbm_3d(seed: u64, x: f64, y: f64, z: f64) -> f32 {
    let mut amp = 0.5_f64;
    let mut freq = 1.0_f64;
    let mut sum = 0.0_f64;
    let mut norm = 0.0_f64;
    for oct in 0..4u64 {
        sum += amp * noise_3d(seed + oct * 19, x * freq, y * freq, z * freq);
        norm += amp;
        amp *= 0.5;
        freq *= 2.04;
    }
    ((sum / norm.max(1e-6)) * 0.5 + 0.5).clamp(0.0, 1.0) as f32
}

/// 3D Worley / Voronoi cellular distance (`(f1_dist, f2_minus_f1_edge)` in `[0, 1]`).
#[inline]
pub fn voronoi_3d(p: Vec3) -> (f32, f32) {
    let ix = p.x.floor() as i32;
    let iy = p.y.floor() as i32;
    let iz = p.z.floor() as i32;
    let fx = p.x - (ix as f32);
    let fy = p.y - (iy as f32);
    let fz = p.z - (iz as f32);

    let mut d1 = 8.0_f32;
    let mut d2 = 8.0_f32;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let cx = ix + dx;
                let cy = iy + dy;
                let cz = iz + dz;
                let h = cell_hash_3i(cx, cy, cz);
                let jx = (dx as f32) + h.x - fx;
                let jy = (dy as f32) + h.y - fy;
                let jz = (dz as f32) + h.z - fz;
                let dist2 = jx * jx + jy * jy + jz * jz;
                if dist2 < d1 {
                    d2 = d1;
                    d1 = dist2;
                } else if dist2 < d2 {
                    d2 = dist2;
                }
            }
        }
    }
    let f1 = d1.sqrt().clamp(0.0, 1.0);
    let edge = (d2.sqrt() - d1.sqrt()).clamp(0.0, 1.0);
    (f1, edge)
}

#[inline]
fn cell_hash_3i(x: i32, y: i32, z: i32) -> Vec3 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        ^ (y as u32).wrapping_mul(668_265_263)
        ^ (z as u32).wrapping_mul(2_147_483_647);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    let rx = ((h & 0x3FF) as f32) / 1023.0;
    let ry = (((h >> 10) & 0x3FF) as f32) / 1023.0;
    let rz = (((h >> 20) & 0x3FF) as f32) / 1023.0;
    Vec3::new(rx, ry, rz)
}

#[inline]
fn eval_2d_pattern(
    tex: ProceduralTexture3D,
    uv: Vec2,
    sc: f32,
    c0: Vec3,
    c1: Vec3,
    rough: f32,
) -> (Vec3, f32) {
    match tex {
        ProceduralTexture3D::Checker => {
            let cx = (uv.x * sc).floor() as i32;
            let cy = (uv.y * sc).floor() as i32;
            (if (cx + cy) & 1 == 0 { c0 } else { c1 }, rough)
        }
        ProceduralTexture3D::Carbon => {
            let wx = (uv.x * sc * 4.0).floor() as i32;
            let wy = (uv.y * sc * 4.0).floor() as i32;
            let weave = ((wx + wy * 2) & 3) < 2;
            (
                if weave { c0 } else { c1 },
                if weave {
                    (rough * 0.7).max(0.12)
                } else {
                    (rough * 1.2).min(0.85)
                },
            )
        }
        ProceduralTexture3D::Dots => {
            let fx = (uv.x * sc).fract().abs() - 0.5;
            let fy = (uv.y * sc).fract().abs() - 0.5;
            (if fx * fx + fy * fy < 0.085 { c1 } else { c0 }, rough)
        }
        ProceduralTexture3D::Brick => {
            let row_f = uv.y * sc * 2.0;
            let row_i = row_f.floor() as i32;
            let stagger = if row_i & 1 == 0 { 0.0 } else { 0.5 };
            let col_f = uv.x * sc + stagger;
            let fx = col_f.rem_euclid(1.0);
            let fy = row_f.rem_euclid(1.0);
            let is_mortar = fx < 0.06 || fx > 0.94 || fy < 0.11 || fy > 0.89;
            if is_mortar {
                (c1, (rough + 0.28).clamp(0.1, 0.98))
            } else {
                let jitter = (cell_hash_3i(col_f.floor() as i32, row_i, 7).x - 0.5) * 0.14;
                (c0.scale((1.0 + jitter).clamp(0.75, 1.25)), rough)
            }
        }
        ProceduralTexture3D::Fabric => {
            let u = uv.x * sc * 10.0;
            let v = uv.y * sc * 10.0;
            let warp = (u * PI).sin().abs();
            let weft = (v * PI).sin().abs();
            let over = (((u.floor() as i32) + (v.floor() as i32)) & 1) == 0;
            let thread = if over {
                warp * 0.75 + weft * 0.25
            } else {
                weft * 0.75 + warp * 0.25
            };
            (
                c1.lerp(c0, thread.clamp(0.0, 1.0)),
                (rough + (1.0 - thread) * 0.14).clamp(0.25, 0.98),
            )
        }
        _ => (c0, rough),
    }
}

#[inline]
fn eval_2d_pattern_height(tex: ProceduralTexture3D, uv: Vec2, sc: f32) -> f32 {
    match tex {
        ProceduralTexture3D::Brick => {
            let row_f = uv.y * sc * 2.0;
            let row_i = row_f.floor() as i32;
            let stagger = if row_i & 1 == 0 { 0.0 } else { 0.5 };
            let fx = (uv.x * sc + stagger).rem_euclid(1.0);
            let fy = row_f.rem_euclid(1.0);
            let dx = fx.min(1.0 - fx);
            let dy = fy.min(1.0 - fy);
            let bx = ((dx - 0.05) / 0.035).clamp(0.0, 1.0);
            let by = ((dy - 0.09) / 0.05).clamp(0.0, 1.0);
            bx.min(by)
        }
        ProceduralTexture3D::Checker => {
            let fx = (uv.x * sc).rem_euclid(1.0);
            let fy = (uv.y * sc).rem_euclid(1.0);
            let edge = fx.min(1.0 - fx).min(fy.min(1.0 - fy));
            let cx = (uv.x * sc).floor() as i32;
            let cy = (uv.y * sc).floor() as i32;
            let base = if (cx + cy) & 1 == 0 { 0.75 } else { 0.25 };
            base * (0.7 + 0.3 * (edge / 0.06).clamp(0.0, 1.0))
        }
        ProceduralTexture3D::Carbon => {
            let wx = (uv.x * sc * 4.0).floor() as i32;
            let wy = (uv.y * sc * 4.0).floor() as i32;
            let fx = (uv.x * sc * 4.0).rem_euclid(1.0);
            let fy = (uv.y * sc * 4.0).rem_euclid(1.0);
            let weave = ((wx + wy * 2) & 3) < 2;
            let dome = if weave {
                (fx * PI).sin() * 0.7 + (fy * PI).sin() * 0.3
            } else {
                (fy * PI).sin() * 0.7 + (fx * PI).sin() * 0.3
            };
            0.25 + 0.75 * dome.clamp(0.0, 1.0)
        }
        ProceduralTexture3D::Dots => {
            let fx = (uv.x * sc).rem_euclid(1.0) - 0.5;
            let fy = (uv.y * sc).rem_euclid(1.0) - 0.5;
            let r = (fx * fx + fy * fy).sqrt();
            (1.0 - (r / 0.30)).clamp(0.0, 1.0)
        }
        ProceduralTexture3D::Fabric => {
            let u = uv.x * sc * 10.0;
            let v = uv.y * sc * 10.0;
            let warp = (u * PI).sin().abs();
            let weft = (v * PI).sin().abs();
            let over = (((u.floor() as i32) + (v.floor() as i32)) & 1) == 0;
            if over {
                warp * 0.75 + weft * 0.25
            } else {
                weft * 0.75 + warp * 0.25
            }
        }
        _ => 0.5,
    }
}

#[inline]
fn eval_procedural_height(
    mat: &ResolvedMaterial3D,
    wp: Vec3,
    normal: Vec3,
    uv: Vec2,
) -> f32 {
    let sc = mat.texture_scale;
    match mat.texture {
        ProceduralTexture3D::Checker
        | ProceduralTexture3D::Carbon
        | ProceduralTexture3D::Dots
        | ProceduralTexture3D::Brick
        | ProceduralTexture3D::Fabric => {
            if mat.triplanar {
                let an = normal.abs();
                let wx = an.x.powi(4);
                let wy = an.y.powi(4);
                let wz = an.z.powi(4);
                let inv = 1.0 / (wx + wy + wz).max(1e-5);
                let hx = eval_2d_pattern_height(mat.texture, Vec2::new(wp.z, wp.y), sc);
                let hy = eval_2d_pattern_height(mat.texture, Vec2::new(wp.x, wp.z), sc);
                let hz = eval_2d_pattern_height(mat.texture, Vec2::new(wp.x, wp.y), sc);
                (hx * wx + hy * wy + hz * wz) * inv
            } else {
                eval_2d_pattern_height(mat.texture, uv, sc)
            }
        }
        ProceduralTexture3D::Grid => {
            let gx = (wp.x * sc * 0.5).rem_euclid(1.0);
            let gz = (wp.z * sc * 0.5).rem_euclid(1.0);
            let edge = gx.min(1.0 - gx).min(gz.min(1.0 - gz));
            (edge / 0.045).clamp(0.0, 1.0)
        }
        ProceduralTexture3D::BrushedMetal => {
            0.5 + 0.5
                * noise_3d(
                    17,
                    f64::from(wp.x * sc * 6.0),
                    f64::from(wp.y * sc * 0.8),
                    f64::from(wp.z * sc * 6.0),
                ) as f32
        }
        ProceduralTexture3D::Marble => {
            let n = fbm_3d(31, f64::from(wp.x * sc), f64::from(wp.y * sc), f64::from(wp.z * sc));
            ((wp.x * sc * 2.5 + n * 5.0).sin() * 0.5 + 0.5).powf(2.4)
        }
        ProceduralTexture3D::Wood => {
            let r = (wp.x * wp.x + wp.z * wp.z).sqrt() * sc * 2.0;
            let n = fbm_3d(
                53,
                f64::from(wp.x * sc),
                f64::from(wp.y * sc * 0.4),
                f64::from(wp.z * sc),
            );
            ((r + n * 1.8).sin() * 0.5 + 0.5).powf(1.5)
        }
        ProceduralTexture3D::FbmNoise => {
            fbm_3d(97, f64::from(wp.x * sc), f64::from(wp.y * sc), f64::from(wp.z * sc))
        }
        ProceduralTexture3D::Voronoi => {
            let (_, edge) = voronoi_3d(wp.scale(sc));
            (edge * 4.5).clamp(0.0, 1.0)
        }
        ProceduralTexture3D::None => {
            let freq = f64::from(sc * 3.5);
            0.5 + 0.5
                * noise_3d(
                    79,
                    f64::from(wp.x) * freq,
                    f64::from(wp.y) * freq,
                    f64::from(wp.z) * freq,
                ) as f32
        }
    }
}

/// Samples procedural textures (with smooth pow-4 triplanar blending when `mat.triplanar` is true)
/// AND optional decoded `.glb`/external/cooked 2D PBR maps (`base_color`, `metallic_roughness`,
/// `normal`, `ao`, `emissive`, `height`) honoring `KHR_texture_transform`.
/// Returns `(albedo, metallic, roughness, alpha_tex, ao_tex, emissive_tex, shaded_normal)`.
#[allow(clippy::type_complexity)]
pub fn sample_material_surface(
    mat: &ResolvedMaterial3D,
    wp: Vec3,
    normal: Vec3,
    tangent4: [f32; 4],
    uv: Vec2,
) -> (Vec3, f32, f32, f32, f32, Vec3, Vec3) {
    let sc = mat.texture_scale;
    let xuv = mat.uv_transform.apply(uv);
    let is_2d_pattern = matches!(
        mat.texture,
        ProceduralTexture3D::Checker
            | ProceduralTexture3D::Carbon
            | ProceduralTexture3D::Dots
            | ProceduralTexture3D::Brick
            | ProceduralTexture3D::Fabric
    );

    let (mut albedo, mut rough) = if is_2d_pattern && mat.triplanar {
        // Smooth power-4 triplanar weight blending across X/Y/Z projection planes (zero seam pops!)
        let an = normal.abs();
        let wx = an.x.powi(4);
        let wy = an.y.powi(4);
        let wz = an.z.powi(4);
        let inv_w = 1.0 / (wx + wy + wz).max(1e-5);
        let (ax, rx) = eval_2d_pattern(
            mat.texture,
            Vec2::new(wp.z, wp.y),
            sc,
            mat.base_color,
            mat.secondary_color,
            mat.roughness,
        );
        let (ay, ry) = eval_2d_pattern(
            mat.texture,
            Vec2::new(wp.x, wp.z),
            sc,
            mat.base_color,
            mat.secondary_color,
            mat.roughness,
        );
        let (az, rz) = eval_2d_pattern(
            mat.texture,
            Vec2::new(wp.x, wp.y),
            sc,
            mat.base_color,
            mat.secondary_color,
            mat.roughness,
        );
        (
            ax.scale(wx * inv_w)
                .add(ay.scale(wy * inv_w))
                .add(az.scale(wz * inv_w)),
            rx * (wx * inv_w) + ry * (wy * inv_w) + rz * (wz * inv_w),
        )
    } else if is_2d_pattern {
        eval_2d_pattern(
            mat.texture,
            xuv,
            sc,
            mat.base_color,
            mat.secondary_color,
            mat.roughness,
        )
    } else {
        match mat.texture {
            ProceduralTexture3D::None => (mat.base_color, mat.roughness),
            ProceduralTexture3D::Grid => {
                let gx = (wp.x * sc * 0.5).rem_euclid(1.0);
                let gz = (wp.z * sc * 0.5).rem_euclid(1.0);
                let line = gx < 0.035 || gx > 0.965 || gz < 0.035 || gz > 0.965;
                (
                    if line {
                        mat.secondary_color
                    } else {
                        mat.base_color
                    },
                    mat.roughness,
                )
            }
            ProceduralTexture3D::BrushedMetal => {
                let n = noise_3d(
                    17,
                    f64::from(wp.x * sc * 6.0),
                    f64::from(wp.y * sc * 0.8),
                    f64::from(wp.z * sc * 6.0),
                ) as f32;
                let streak = 0.5 + 0.5 * n;
                (
                    mat.base_color.lerp(mat.secondary_color, streak * 0.22),
                    (mat.roughness + (streak - 0.5) * 0.12).clamp(0.06, 0.95),
                )
            }
            ProceduralTexture3D::Marble => {
                let n = fbm_3d(31, f64::from(wp.x * sc), f64::from(wp.y * sc), f64::from(wp.z * sc));
                let vein = ((wp.x * sc * 2.5 + n * 5.0).sin() * 0.5 + 0.5).powf(2.4);
                (mat.base_color.lerp(mat.secondary_color, vein), mat.roughness)
            }
            ProceduralTexture3D::Wood => {
                let r = (wp.x * wp.x + wp.z * wp.z).sqrt() * sc * 2.0;
                let n = fbm_3d(
                    53,
                    f64::from(wp.x * sc),
                    f64::from(wp.y * sc * 0.4),
                    f64::from(wp.z * sc),
                );
                let ring = ((r + n * 1.8).sin() * 0.5 + 0.5).powf(1.5);
                (
                    mat.base_color.lerp(mat.secondary_color, ring),
                    (mat.roughness + ring * 0.1).clamp(0.1, 0.95),
                )
            }
            ProceduralTexture3D::FbmNoise => {
                let f = fbm_3d(
                    97,
                    f64::from(wp.x * sc),
                    f64::from(wp.y * sc),
                    f64::from(wp.z * sc),
                );
                (
                    mat.base_color.lerp(mat.secondary_color, f),
                    (mat.roughness + (f - 0.5) * 0.22).clamp(0.05, 0.98),
                )
            }
            ProceduralTexture3D::Voronoi => {
                let (f1, edge) = voronoi_3d(wp.scale(sc));
                let seam = (1.0 - (edge * 5.5).clamp(0.0, 1.0)).powi(2);
                let col = mat
                    .base_color
                    .scale(0.85 + 0.25 * (1.0 - f1))
                    .lerp(mat.secondary_color, seam);
                (col, (mat.roughness + seam * 0.25).clamp(0.05, 0.98))
            }
            _ => (mat.base_color, mat.roughness),
        }
    };

    let mut metallic = mat.metallic;
    let mut alpha_tex = 1.0_f32;
    let mut ao_tex = 1.0_f32;
    let mut emissive = mat.emissive;

    let sample_2d = |tex: &Texture2D| -> [f32; 4] {
        if mat.triplanar {
            tex.sample_triplanar_bilinear(wp, normal, sc, mat.uv_transform)
        } else {
            tex.sample_bilinear(xuv)
        }
    };

    // Sample optional 2D image textures (UV or seamless triplanar)
    if let Some(ref map) = mat.base_color_map {
        let t = sample_2d(map);
        albedo = albedo.mul(Vec3::new(t[0], t[1], t[2]));
        alpha_tex = t[3];
    }
    if let Some(ref mr_map) = mat.metallic_roughness_map {
        let t = sample_2d(mr_map);
        // glTF 2.0 convention: G = roughness, B = metallic
        rough = (rough * t[1]).clamp(0.04, 1.0);
        metallic = (metallic * t[2]).clamp(0.0, 1.0);
    }
    if let Some(ref ao_map) = mat.ao_map {
        ao_tex = sample_2d(ao_map)[0].clamp(0.0, 1.0);
    }
    if let Some(ref em_map) = mat.emissive_map {
        let t = sample_2d(em_map);
        let e_mul = if emissive.len_sq() > 1e-6 {
            emissive
        } else {
            Vec3::ONE
        };
        emissive = e_mul.mul(Vec3::new(t[0], t[1], t[2]));
    }

    // Apply tangent-space normal map + optional RNM-blended height-map micro-relief
    let height_tangent_rgb = mat.height_map.as_ref().and_then(|hmap| {
        if mat.height_scale <= 1e-4 {
            return None;
        }
        let du = 1.0 / (hmap.width.max(2) as f32);
        let dv = 1.0 / (hmap.height.max(2) as f32);
        let (hx0, hx1, hy0, hy1) = if mat.triplanar {
            let eps = (1.0 / (sc.max(0.1) * 64.0)).clamp(0.002, 0.04);
            let h_c = hmap.sample_triplanar_bilinear(wp, normal, sc, mat.uv_transform)[0];
            let h_x = hmap.sample_triplanar_bilinear(
                wp.add(Vec3::new(eps, 0.0, 0.0)),
                normal,
                sc,
                mat.uv_transform,
            )[0];
            let h_y = hmap.sample_triplanar_bilinear(
                wp.add(Vec3::new(0.0, eps, 0.0)),
                normal,
                sc,
                mat.uv_transform,
            )[0];
            (h_c, h_x, h_c, h_y)
        } else {
            (
                hmap.sample_bilinear(Vec2::new(xuv.x - du, xuv.y))[0],
                hmap.sample_bilinear(Vec2::new(xuv.x + du, xuv.y))[0],
                hmap.sample_bilinear(Vec2::new(xuv.x, xuv.y - dv))[0],
                hmap.sample_bilinear(Vec2::new(xuv.x, xuv.y + dv))[0],
            )
        };
        let gain = (mat.height_scale * 18.0).clamp(0.0, 12.0);
        let dx = (hx0 - hx1) * gain;
        let dy = (hy0 - hy1) * gain;
        let n = Vec3::new(dx, dy, 1.0).normalize();
        Some([n.x * 0.5 + 0.5, n.y * 0.5 + 0.5, n.z * 0.5 + 0.5])
    });

    let mut shaded_n = match (&mat.normal_map, height_tangent_rgb) {
        (Some(nmap), Some(h_rgb)) => {
            let n_rgb = sample_2d(nmap);
            let merged = combine_tangent_normals(
                [n_rgb[0], n_rgb[1], n_rgb[2]],
                h_rgb,
                NormalCombineMode::Rnm,
                1.0,
            );
            apply_tangent_normal_map(
                normal,
                tangent4,
                [merged[0], merged[1], merged[2], 1.0],
                mat.normal_scale,
            )
        }
        (Some(nmap), None) => {
            let n_rgb = sample_2d(nmap);
            apply_tangent_normal_map(normal, tangent4, n_rgb, mat.normal_scale)
        }
        (None, Some(h_rgb)) => apply_tangent_normal_map(
            normal,
            tangent4,
            [h_rgb[0], h_rgb[1], h_rgb[2], 1.0],
            mat.normal_scale,
        ),
        (None, None) => normal,
    };

    // Pattern-connected analytical bump gradient (responds directly to Brick mortar, Carbon weave, Wood rings, etc.!)
    if mat.bump_strength > 1e-3 {
        if is_2d_pattern && !mat.triplanar {
            let eps = (0.004 / sc.max(0.25)).clamp(1e-4, 0.01);
            let h_xm = eval_procedural_height(mat, wp, normal, Vec2::new(xuv.x - eps, xuv.y));
            let h_xp = eval_procedural_height(mat, wp, normal, Vec2::new(xuv.x + eps, xuv.y));
            let h_ym = eval_procedural_height(mat, wp, normal, Vec2::new(xuv.x, xuv.y - eps));
            let h_yp = eval_procedural_height(mat, wp, normal, Vec2::new(xuv.x, xuv.y + eps));
            let gain = mat.bump_strength * 2.2;
            let n_bump = Vec3::new((h_xm - h_xp) * gain, (h_ym - h_yp) * gain, 1.0).normalize();
            shaded_n = apply_tangent_normal_map(
                shaded_n,
                tangent4,
                [n_bump.x * 0.5 + 0.5, n_bump.y * 0.5 + 0.5, n_bump.z * 0.5 + 0.5, 1.0],
                1.0,
            );
        } else {
            let eps = (0.012 / sc.max(0.25)).clamp(0.001, 0.025);
            let h0 = eval_procedural_height(mat, wp, normal, xuv);
            let hx = eval_procedural_height(mat, wp.add(Vec3::new(eps, 0.0, 0.0)), normal, xuv);
            let hy = eval_procedural_height(mat, wp.add(Vec3::new(0.0, eps, 0.0)), normal, xuv);
            let hz = eval_procedural_height(mat, wp.add(Vec3::new(0.0, 0.0, eps)), normal, xuv);
            let grad = Vec3::new(hx - h0, hy - h0, hz - h0).scale(mat.bump_strength * 14.0);
            let tangent_grad = grad.sub(shaded_n.scale(grad.dot(shaded_n)));
            shaded_n = shaded_n.sub(tangent_grad).normalize();
        }
    }

    (albedo, metallic, rough, alpha_tex, ao_tex, emissive, shaded_n)
}

// ============================================================================
// Anisotropic GGX Microfacet NDF & Smith Visibility (`KHR_materials_anisotropy`)
// ============================================================================

/// Builds rotated anisotropic tangent/bitangent basis `(T_aniso, B_aniso)`.
#[inline]
pub fn build_anisotropic_frame(n: Vec3, tangent4: [f32; 4], rot_rad: f32) -> (Vec3, Vec3) {
    let t_raw = Vec3::new(tangent4[0], tangent4[1], tangent4[2]);
    let t_ortho = t_raw.sub(n.scale(n.dot(t_raw)));
    let (t0, b0) = if t_ortho.len_sq() > 1e-6 {
        let tn = t_ortho.normalize();
        let hand = if tangent4[3] < 0.0 { -1.0 } else { 1.0 };
        (tn, n.cross(tn).scale(hand))
    } else {
        build_onb(n)
    };
    let (s, c) = rot_rad.sin_cos();
    let t = t0.scale(c).add(b0.scale(s)).normalize();
    let b = n.cross(t).normalize();
    (t, b)
}

/// Burley / glTF `KHR_materials_anisotropy` Anisotropic GGX NDF × Height-Correlated Smith Visibility.
#[inline]
pub fn eval_anisotropic_ggx_dv(
    n: Vec3,
    t: Vec3,
    b: Vec3,
    v: Vec3,
    l: Vec3,
    h: Vec3,
    roughness: f32,
    anisotropy: f32,
) -> f32 {
    let alpha = (roughness * roughness).max(0.002);
    let at = (alpha * (1.0 + anisotropy)).clamp(0.002, 1.0);
    let ab = (alpha * (1.0 - anisotropy)).clamp(0.002, 1.0);

    let ndoth = n.dot(h).max(0.0);
    let tdoth = t.dot(h);
    let bdoth = b.dot(h);
    let a2 = at * ab;
    let vx = tdoth * ab;
    let vy = bdoth * at;
    let vz = ndoth * a2;
    let d_denom = vx * vx + vy * vy + vz * vz;
    let ndf = (a2 * a2 * a2) / (PI * d_denom * d_denom).max(1e-6);

    let ndotv = n.dot(v).max(1e-4);
    let ndotl = n.dot(l).max(1e-4);
    let tdotv = t.dot(v);
    let bdotv = b.dot(v);
    let tdotl = t.dot(l);
    let bdotl = b.dot(l);
    let lambda_v = ndotl * (at * at * tdotv * tdotv + ab * ab * bdotv * bdotv + ndotv * ndotv).sqrt();
    let lambda_l = ndotv * (at * at * tdotl * tdotl + ab * ab * bdotl * bdotl + ndotl * ndotl).sqrt();
    let vis = 0.5 / (lambda_v + lambda_l).max(1e-5);
    ndf * vis
}

/// Computes the bent normal for anisotropic PMREM IBL reflection (Filament / Three.js formula).
#[inline]
pub fn anisotropic_bent_normal(
    n: Vec3,
    t: Vec3,
    b: Vec3,
    v: Vec3,
    roughness: f32,
    anisotropy: f32,
) -> Vec3 {
    let aniso_dir = if anisotropy >= 0.0 { b } else { t };
    let aniso_tan = aniso_dir.cross(v);
    let aniso_nrm = aniso_tan.cross(aniso_dir);
    if aniso_nrm.len_sq() < 1e-6 {
        return n;
    }
    let bend = anisotropy.abs() * (1.0 - roughness * roughness).clamp(0.0, 1.0) * 0.65;
    n.lerp(aniso_nrm.normalize(), bend).normalize()
}

// ============================================================================
// Chromatic Glass Dispersion (`KHR_materials_dispersion`)
// ============================================================================

/// Returns `[ior_red, ior_green, ior_blue]` following the glTF 2.0 `KHR_materials_dispersion` spec.
#[inline]
pub fn dispersion_channel_iors(ior: f32, dispersion: f32) -> [f32; 3] {
    let half_spread = (ior - 1.0).max(0.01) * 0.052_359_88 * dispersion.clamp(0.0, 5.0);
    [
        (ior - half_spread).max(1.005),
        ior.max(1.005),
        (ior + half_spread).max(1.005),
    ]
}

// ============================================================================
// Analytical Horizon-Clipped LTC `RectAreaLight` (Heitz et al. 2016)
// ============================================================================

/// Evaluates analytical horizon-clipped polygonal area irradiance (Heitz et al. 2016) for a
/// rectangular emitter defined by 4 world-space corners `corners`, emitting `radiance`.
/// Computes both exact Lambertian diffuse AND GGX specular via analytical LTC transform!
#[allow(clippy::too_many_arguments)]
pub fn eval_rect_area_light(
    wp: Vec3,
    n: Vec3,
    v: Vec3,
    corners: [Vec3; 4],
    radiance: Vec3,
    albedo: Vec3,
    f0: Vec3,
    metallic: f32,
    transmission: f32,
    roughness: f32,
) -> Vec3 {
    // Construct surface-local orthonormal basis aligned with view vector projected onto tangent plane
    let ndotv = n.dot(v).clamp(0.001, 1.0);
    let t1_raw = v.sub(n.scale(ndotv));
    let (t1, t2) = if t1_raw.len_sq() > 1e-6 {
        let u = t1_raw.normalize();
        (u, n.cross(u).normalize())
    } else {
        build_onb(n)
    };

    // Transform 4 quad vertices into surface tangent frame
    let to_local = |p: Vec3| -> Vec3 {
        let d = p.sub(wp);
        Vec3::new(d.dot(t1), d.dot(t2), d.dot(n))
    };
    let local_quad = [
        to_local(corners[0]),
        to_local(corners[1]),
        to_local(corners[2]),
        to_local(corners[3]),
    ];

    // 1. Exact horizon-clipped Lambertian diffuse form-factor (M = Identity)
    let diff_ff = integrate_clipped_quad_form_factor(&local_quad);
    if diff_ff <= 1e-5 {
        return Vec3::ZERO;
    }

    // 2. Analytical GGX LTC inverse transform (compact fit of Heitz 2016 M^-1 matrix):
    //    Stretches the cosine hemisphere into the tilted GGX reflection lobe aligned with `v`.
    let alpha = (roughness * roughness).clamp(0.03, 1.0);
    let theta = ndotv.acos();
    let tilt = (1.0 - alpha) * theta.sin() * (0.85 - 0.35 * alpha);
    let inv_scale = 1.0 / alpha.max(0.045);

    let transform_ltc = |p: Vec3| -> Vec3 {
        // Apply inverse GGX shear + reciprocal roughness scaling in the view-aligned (t1, t2, n) frame
        let sx = (p.x - tilt * p.z) * inv_scale;
        let sy = p.y * inv_scale;
        let sz = p.z;
        Vec3::new(sx, sy, sz)
    };
    let spec_quad = [
        transform_ltc(local_quad[0]),
        transform_ltc(local_quad[1]),
        transform_ltc(local_quad[2]),
        transform_ltc(local_quad[3]),
    ];
    let spec_ff = integrate_clipped_quad_form_factor(&spec_quad);

    // Combine with split-sum DFG energy conservation (Fdez-Agüera multi-scattering).
    // Heitz/Hill's `a/b` edge integral already returns normalized irradiance `E / π ∈ [0, 1]`.
    let (spec_weight, kd_weight) = DfgLut::global().eval_multiscatter_ibl(ndotv, roughness, f0);
    let kd = kd_weight.scale((1.0 - metallic) * (1.0 - transmission));
    let diff_term = kd.mul(albedo).scale(diff_ff);
    let spec_term = spec_weight.scale(spec_ff);
    diff_term.add(spec_term).mul(radiance)
}

/// Sutherland-Hodgman clips a 4-vertex polygon in local frame to upper hemisphere (`z >= 0`)
/// and integrates exact analytical cosine-weighted solid angle (`integrate_edge_vec`).
fn integrate_clipped_quad_form_factor(quad: &[Vec3; 4]) -> f32 {
    let mut poly = [Vec3::ZERO; 5];
    let mut n_verts = 0usize;

    for i in 0..4 {
        let a = quad[i];
        let b = quad[(i + 1) % 4];
        let a_in = a.z >= 0.0;
        let b_in = b.z >= 0.0;
        if a_in && n_verts < 5 {
            poly[n_verts] = a;
            n_verts += 1;
        }
        if a_in != b_in && (a.z - b.z).abs() > 1e-6 && n_verts < 5 {
            let t = a.z / (a.z - b.z);
            poly[n_verts] = a.lerp(b, t);
            n_verts += 1;
        }
    }
    if n_verts < 3 {
        return 0.0;
    }

    for v in &mut poly[..n_verts] {
        *v = v.normalize();
    }

    let mut vsum = Vec3::ZERO;
    for i in 0..n_verts {
        let v1 = poly[i];
        let v2 = poly[(i + 1) % n_verts];
        let x = v1.dot(v2).clamp(-1.0, 1.0);
        // Fast cubic approximation of `acos(x) / sin(acos(x))` (Heitz / Hill 2016)
        let y = x.abs();
        let a = 0.854_398_5 + (0.496_515_5 + 0.014_520_6 * y) * y;
        let b = 3.417_594 + (4.161_672_4 + y) * y;
        let v_fac = a / b;
        let theta_sintheta = if x > 0.0 {
            v_fac
        } else {
            0.5 * (1.0 - x * x).max(1e-6).sqrt().recip() - v_fac
        };
        vsum = vsum.add(v1.cross(v2).scale(theta_sintheta));
    }

    // Double-sided normalized irradiance magnitude (`E / π ∈ [0, 1]`)
    vsum.z.abs().clamp(0.0, 1.0)
}
