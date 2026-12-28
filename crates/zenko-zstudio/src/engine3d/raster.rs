//! 32x32 Multi-Core Tile-Based PBR Rasterizer (Intel Larrabee architecture) + Hybrid SAH-BVH
//! Secondary Rays + Full `MeshPhysicalMaterial` PBR Shader + Optional 2-Bounce `PathTrace` GI.
//!
//! Architecture highlights:
//! - Triangles are projected, near-plane clipped, and binned once into 32x32 screen tiles.
//! - Each tile runs in parallel (`std::thread::scope`) inside a ~24 KB L1/L2-cache-hot block.
//! - Incremental affine edge stepping (`b0 += db0_dx`, `b1 += db1_dx`) + Early-Z rejection
//!   BEFORE fragment shading eliminates wasted shader work on occluded geometry.

use super::bvh::SceneBvh;
use super::constants::{
    MAX_RASTER_THREADS, MAX_SSAA_PIXEL_BUDGET, RAY_EPSILON, SHADOW_BIAS_BASE, TILE_PIXELS,
    TILE_SIZE,
};
use super::environment::PmremCubemap;
use super::geometry::Vertex3D;
use super::math::{
    Mat4, Vec2, Vec3, build_onb, edge_fn_2d, halton, hash_pixel_seed, resolve_linear_rgb,
};
use super::postfx::{
    apply_atmospheric_fog, apply_atrous_denoise, apply_depth_of_field, apply_hdr_bloom,
    apply_silhouette_outline, apply_ssao_lite, tonemap_and_downsample_rgba8,
};
use super::{
    FlattenedScene3D, ProceduralTexture3D, ResolvedCamera, ResolvedLight, ResolvedMaterial3D,
    Scene3DSpec, ShadingMode3D, ViewPreset3D, resolve_camera,
};
use crate::motion::noise_3d;
use std::f32::consts::{PI, TAU};
use zenko_zcraft::constants::DocumentTheme;

// ============================================================================
// Shadow Map (Fast Fallback When Raytraced Shadows Are Off)
// ============================================================================

pub struct ShadowMap {
    size: usize,
    depth: Vec<f32>,
    light_vp: Mat4,
    light_dir: Vec3,
}

impl ShadowMap {
    pub fn build(scene: &FlattenedScene3D, light_dir_to_light: Vec3, size: u16) -> Self {
        let s = usize::from(size.clamp(128, 1024));
        let center = scene.bounds_min.add(scene.bounds_max).scale(0.5);
        let radius = scene.bounds_max.sub(scene.bounds_min).length().max(1.0) * 0.65;
        let eye = center.add(light_dir_to_light.scale(radius * 2.4));
        let view = Mat4::look_at_rh(eye, center, Vec3::UP);
        let proj = Mat4::orthographic_rh(-radius, radius, -radius, radius, 0.1, radius * 5.2);
        let light_vp = proj.mul(view);
        let mut depth = vec![1.0_f32; s * s];

        for mesh in &scene.meshes {
            if mesh.material.opacity < 0.25 || mesh.material.transmission > 0.75 {
                continue;
            }
            for &[i0, i1, i2] in &mesh.indices {
                let p0 = light_vp.project_point(mesh.vertices[i0 as usize].pos);
                let p1 = light_vp.project_point(mesh.vertices[i1 as usize].pos);
                let p2 = light_vp.project_point(mesh.vertices[i2 as usize].pos);
                let to_sm = |p: [f32; 4]| -> Vec3 {
                    let iw = if p[3].abs() > 1e-6 { 1.0 / p[3] } else { 1.0 };
                    Vec3::new(
                        (p[0] * iw * 0.5 + 0.5) * (s as f32),
                        (0.5 - p[1] * iw * 0.5) * (s as f32),
                        p[2] * iw * 0.5 + 0.5,
                    )
                };
                rasterize_depth_tri(to_sm(p0), to_sm(p1), to_sm(p2), s, &mut depth);
            }
        }

        Self {
            size: s,
            depth,
            light_vp,
            light_dir: light_dir_to_light,
        }
    }

    pub fn sample_pcf(&self, world_pos: Vec3, normal: Vec3) -> f32 {
        let p = self.light_vp.project_point(world_pos);
        let iw = if p[3].abs() > 1e-6 { 1.0 / p[3] } else { 1.0 };
        let u = p[0] * iw * 0.5 + 0.5;
        let v = 0.5 - p[1] * iw * 0.5;
        let z = p[2] * iw * 0.5 + 0.5;
        if !(0.005..=0.995).contains(&u)
            || !(0.005..=0.995).contains(&v)
            || !(0.0..=1.0).contains(&z)
        {
            return 1.0;
        }
        let ndotl = normal.dot(self.light_dir).max(0.0);
        let bias = SHADOW_BIAS_BASE + (1.0 - ndotl) * 0.0065;
        let ix = (u * (self.size as f32) - 0.5).round() as i32;
        let iy = (v * (self.size as f32) - 0.5).round() as i32;
        let max_i = (self.size as i32) - 1;
        let mut lit = 0.0_f32;
        for dy in -1..=1 {
            let sy = (iy + dy).clamp(0, max_i) as usize;
            let row = sy * self.size;
            for dx in -1..=1 {
                let sx = (ix + dx).clamp(0, max_i) as usize;
                if z - bias <= self.depth[row + sx] {
                    lit += 1.0;
                }
            }
        }
        lit / 9.0
    }
}

fn rasterize_depth_tri(v0: Vec3, v1: Vec3, v2: Vec3, size: usize, depth: &mut [f32]) {
    let area = edge_fn_2d(v0.x, v0.y, v1.x, v1.y, v2.x, v2.y);
    if area.abs() < 1e-4 {
        return;
    }
    let inv_area = 1.0 / area;
    let min_x = v0.x.min(v1.x).min(v2.x).floor().max(0.0) as usize;
    let max_x = v0.x.max(v1.x).max(v2.x).ceil().min((size - 1) as f32) as usize;
    let min_y = v0.y.min(v1.y).min(v2.y).floor().max(0.0) as usize;
    let max_y = v0.y.max(v1.y).max(v2.y).ceil().min((size - 1) as f32) as usize;
    if min_x > max_x || min_y > max_y {
        return;
    }
    for y in min_y..=max_y {
        let py = y as f32 + 0.5;
        let row = y * size;
        for x in min_x..=max_x {
            let px = x as f32 + 0.5;
            let w0 = edge_fn_2d(v1.x, v1.y, v2.x, v2.y, px, py) * inv_area;
            let w1 = edge_fn_2d(v2.x, v2.y, v0.x, v0.y, px, py) * inv_area;
            let w2 = 1.0 - w0 - w1;
            if w0 >= 0.0 && w1 >= 0.0 && w2 >= 0.0 {
                let z = w0 * v0.z + w1 * v1.z + w2 * v2.z;
                if z >= 0.0 && z < depth[row + x] {
                    depth[row + x] = z;
                }
            }
        }
    }
}

// ============================================================================
// Clipped Screen-Space Triangle Representation (Precomputed Incremental Edge Deltas)
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct ClipVert {
    clip: [f32; 4],
    world_pos: Vec3,
    world_normal: Vec3,
    uv: Vec2,
}

impl ClipVert {
    fn lerp(self, o: Self, t: f32) -> Self {
        Self {
            clip: [
                self.clip[0] + (o.clip[0] - self.clip[0]) * t,
                self.clip[1] + (o.clip[1] - self.clip[1]) * t,
                self.clip[2] + (o.clip[2] - self.clip[2]) * t,
                self.clip[3] + (o.clip[3] - self.clip[3]) * t,
            ],
            world_pos: self.world_pos.lerp(o.world_pos, t),
            world_normal: self.world_normal.lerp(o.world_normal, t),
            uv: self.uv.lerp(o.uv, t),
        }
    }
}

fn clip_tri_near_plane(v0: ClipVert, v1: ClipVert, v2: ClipVert) -> ([ClipVert; 4], usize) {
    let input = [v0, v1, v2];
    let mut out = [v0; 4];
    let mut count = 0usize;
    let eval_d = |v: ClipVert| -> f32 { v.clip[2] + v.clip[3] - 1e-4 };

    for i in 0..3 {
        let curr = input[i];
        let next = input[(i + 1) % 3];
        let dc = eval_d(curr);
        let dn = eval_d(next);
        let c_in = dc >= 0.0 && curr.clip[3] > 1e-4;
        let n_in = dn >= 0.0 && next.clip[3] > 1e-4;
        if c_in && count < 4 {
            out[count] = curr;
            count += 1;
        }
        if c_in != n_in && (dc - dn).abs() > 1e-6 && count < 4 {
            let t = (dc / (dc - dn)).clamp(0.0, 1.0);
            out[count] = curr.lerp(next, t);
            count += 1;
        }
    }
    (out, count)
}

#[derive(Clone, Copy)]
struct ScreenTri {
    mesh_idx: usize,
    sx: [f32; 3],
    sy: [f32; 3],
    sz: [f32; 3],
    inv_w: [f32; 3],
    wp: [Vec3; 3],
    wn: [Vec3; 3],
    uv: [Vec2; 3],
    n_sign: f32,
    is_translucent: bool,
    inv_area: f32,
    /// Incremental barycentric edge deltas per +1 pixel in X and Y.
    db0_dx: f32,
    db0_dy: f32,
    db1_dx: f32,
    db1_dy: f32,
    /// Per-edge top-left tie-breaking thresholds (`0.0` on top-left edges, `1e-6` otherwise)
    /// preventing both hairline cracks and double-shaded shared seams.
    edge_eps: [f32; 3],
    min_x: usize,
    max_x: usize,
    min_y: usize,
    max_y: usize,
}

// ============================================================================
// Full MeshPhysicalMaterial PBR + Procedural Bump + Triplanar + Hybrid Raytracing
// ============================================================================

fn sample_procedural_albedo_and_bump(
    mat: &ResolvedMaterial3D,
    wp: Vec3,
    normal: Vec3,
    uv: Vec2,
) -> (Vec3, f32, Vec3) {
    let sc = mat.texture_scale;
    // Triplanar world-space UV projection when `triplanar` is enabled (zero UV seam stretch!)
    let eff_uv = if mat.triplanar {
        let an = normal.abs();
        if an.x >= an.y && an.x >= an.z {
            Vec2::new(wp.z, wp.y)
        } else if an.y >= an.x && an.y >= an.z {
            Vec2::new(wp.x, wp.z)
        } else {
            Vec2::new(wp.x, wp.y)
        }
    } else {
        uv
    };

    let (albedo, rough) = match mat.texture {
        ProceduralTexture3D::None => (mat.base_color, mat.roughness),
        ProceduralTexture3D::Checker => {
            let cx = (eff_uv.x * sc).floor() as i32;
            let cy = (eff_uv.y * sc).floor() as i32;
            (
                if (cx + cy) & 1 == 0 {
                    mat.base_color
                } else {
                    mat.secondary_color
                },
                mat.roughness,
            )
        }
        ProceduralTexture3D::Grid => {
            let gx = (wp.x * sc * 0.5).fract().abs();
            let gz = (wp.z * sc * 0.5).fract().abs();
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
            let n = noise_3d(31, f64::from(wp.x * sc), f64::from(wp.y * sc), f64::from(wp.z * sc))
                as f32;
            let vein = ((wp.x * sc * 2.5 + n * 4.5).sin() * 0.5 + 0.5).powf(2.4);
            (mat.base_color.lerp(mat.secondary_color, vein), mat.roughness)
        }
        ProceduralTexture3D::Wood => {
            let r = (wp.x * wp.x + wp.z * wp.z).sqrt() * sc * 2.0;
            let n = noise_3d(
                53,
                f64::from(wp.x * sc),
                f64::from(wp.y * sc * 0.4),
                f64::from(wp.z * sc),
            ) as f32;
            let ring = ((r + n * 1.4).sin() * 0.5 + 0.5).powf(1.5);
            (
                mat.base_color.lerp(mat.secondary_color, ring),
                (mat.roughness + ring * 0.1).clamp(0.1, 0.95),
            )
        }
        ProceduralTexture3D::Carbon => {
            let wx = (eff_uv.x * sc * 4.0).floor() as i32;
            let wy = (eff_uv.y * sc * 4.0).floor() as i32;
            let weave = ((wx + wy * 2) & 3) < 2;
            (
                if weave {
                    mat.base_color
                } else {
                    mat.secondary_color
                },
                if weave {
                    (mat.roughness * 0.7).max(0.12)
                } else {
                    (mat.roughness * 1.2).min(0.85)
                },
            )
        }
        ProceduralTexture3D::Dots => {
            let fx = (eff_uv.x * sc).fract() - 0.5;
            let fy = (eff_uv.y * sc).fract() - 0.5;
            let dot = fx * fx + fy * fy < 0.085;
            (
                if dot {
                    mat.secondary_color
                } else {
                    mat.base_color
                },
                mat.roughness,
            )
        }
    };

    // Procedural finite-difference bump mapping on surface normal when `bump_strength > 0`
    let bumped_n = if mat.bump_strength > 1e-3 {
        let freq = f64::from(sc * 3.5);
        let eps = 0.015_f64;
        let px = f64::from(wp.x) * freq;
        let py = f64::from(wp.y) * freq;
        let pz = f64::from(wp.z) * freq;
        let h0 = noise_3d(79, px, py, pz) as f32;
        let hx = noise_3d(79, px + eps, py, pz) as f32;
        let hy = noise_3d(79, px, py + eps, pz) as f32;
        let hz = noise_3d(79, px, py, pz + eps) as f32;
        let grad = Vec3::new(hx - h0, hy - h0, hz - h0).scale(mat.bump_strength * 14.0);
        // Project gradient onto tangent plane so perturbation preserves outward orientation
        let tangent_grad = grad.sub(normal.scale(grad.dot(normal)));
        normal.sub(tangent_grad).normalize()
    } else {
        normal
    };

    (albedo, rough, bumped_n)
}

#[inline]
fn distribution_ggx(ndoth: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let d = ndoth * ndoth * (a2 - 1.0) + 1.0;
    a2 / (PI * d * d).max(1e-6)
}

#[inline]
fn geometry_schlick_ggx(ndotv: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) * 0.125;
    ndotv / (ndotv * (1.0 - k) + k).max(1e-6)
}

#[inline]
fn fresnel_schlick(cos_theta: f32, f0: Vec3) -> Vec3 {
    let f = (1.0 - cos_theta.clamp(0.0, 1.0)).powi(5);
    Vec3::new(
        f0.x + (1.0 - f0.x) * f,
        f0.y + (1.0 - f0.y) * f,
        f0.z + (1.0 - f0.z) * f,
    )
}

/// Charlie inverted-Gaussian sheen NDF (Estevez & Kulla / Three.js `MeshPhysicalMaterial` velvet/fur).
#[inline]
fn distribution_charlie(ndoth: f32, roughness: f32) -> f32 {
    let inv_r = 1.0 / (roughness * roughness).max(0.04);
    let sin2h = (1.0 - ndoth * ndoth).max(0.001);
    (2.0 + inv_r) * sin2h.powf(inv_r * 0.5) / TAU
}

/// Analytical thin-film interference spectral tint (Belcour / Three.js `KHR_materials_iridescence`).
#[inline]
fn eval_iridescence_rgb(cos_theta: f32, film_ior: f32, thickness_nm: f32) -> Vec3 {
    let sin2_t = ((1.0 - cos_theta * cos_theta) / (film_ior * film_ior).max(1.0)).clamp(0.0, 0.99);
    let cos_t = (1.0 - sin2_t).sqrt();
    let opd = 2.0 * film_ior * thickness_nm * cos_t;
    // Phase shift at RGB center wavelengths (650nm, 532nm, 460nm)
    let ch = |lambda: f32| -> f32 { 0.5 + 0.5 * (TAU * opd / lambda).cos() };
    Vec3::new(ch(650.0), ch(532.0), ch(460.0))
}

struct ShadeContext<'a> {
    shading: ShadingMode3D,
    meshes: &'a [super::WorldMesh],
    lights: &'a [ResolvedLight],
    env: &'a PmremCubemap,
    shadow_map: Option<&'a ShadowMap>,
    bvh: Option<&'a SceneBvh>,
    raytraced_shadows: bool,
    shadow_samples: u8,
    raytraced_reflections: bool,
    raytraced_ao: bool,
    rtao_samples: u8,
    scene_radius: f32,
}

#[allow(clippy::too_many_arguments)]
fn shade_fragment_full(
    sctx: &ShadeContext<'_>,
    mat: &ResolvedMaterial3D,
    wp: Vec3,
    raw_normal: Vec3,
    uv: Vec2,
    view_dir: Vec3,
    px: u32,
    py: u32,
    allow_secondary_rays: bool,
) -> Vec3 {
    let base_n = raw_normal.normalize();
    let v = view_dir.normalize();

    match sctx.shading {
        ShadingMode3D::Normal => Vec3::new(base_n.x * 0.5 + 0.5, base_n.y * 0.5 + 0.5, base_n.z * 0.5 + 0.5),
        ShadingMode3D::Wireframe => mat.base_color,
        ShadingMode3D::Clay => {
            let clay_albedo = Vec3::new(0.62, 0.60, 0.58);
            let ndotv = base_n.dot(v).max(0.001);
            let ao = if allow_secondary_rays && sctx.raytraced_ao {
                sctx.bvh
                    .map(|b| b.trace_rtao(wp, base_n, sctx.scene_radius * 0.35, sctx.rtao_samples, px, py))
                    .unwrap_or(1.0)
            } else {
                1.0
            };
            let mut accum = sctx.env.sample_diffuse(base_n).mul(clay_albedo).scale(0.32 * ao);
            for light in sctx.lights {
                if let ResolvedLight::Directional {
                    dir_to_light,
                    color,
                    cast_shadow,
                } = light
                {
                    let ndotl = base_n.dot(*dir_to_light).max(0.0);
                    let vis = eval_shadow_vis(sctx, *cast_shadow, wp, base_n, *dir_to_light, 1e4, 0.04, px, py);
                    accum = accum.add(clay_albedo.mul(*color).scale(ndotl * vis * 0.34));
                }
            }
            let rim = (1.0 - ndotv).powf(3.0) * 0.16;
            accum.add(Vec3::splat(rim))
        }
        ShadingMode3D::CelToon => {
            let (albedo, _, n) = sample_procedural_albedo_and_bump(mat, wp, base_n, uv);
            let ndotv = n.dot(v).max(0.001);
            let mut accum = albedo.scale(0.24);
            for light in sctx.lights {
                match light {
                    ResolvedLight::Directional {
                        dir_to_light,
                        color,
                        cast_shadow,
                    } => {
                        let ndotl = n.dot(*dir_to_light);
                        let vis = eval_shadow_vis(sctx, *cast_shadow, wp, n, *dir_to_light, 1e4, 0.03, px, py);
                        let lit = ndotl * vis;
                        let band = if lit > 0.58 {
                            1.05
                        } else if lit > 0.16 {
                            0.62
                        } else {
                            0.18
                        };
                        accum = accum.add(albedo.mul(*color).scale(band * 0.36));
                        let h = v.add(*dir_to_light).normalize();
                        if n.dot(h) > 0.94 && vis > 0.5 {
                            accum = accum.add(color.scale(0.25 * (1.0 - mat.roughness)));
                        }
                    }
                    ResolvedLight::Point {
                        pos,
                        color,
                        distance,
                    } => {
                        let lv = pos.sub(wp);
                        let d = lv.length().max(0.05);
                        let atten = (1.0 - (d / *distance).clamp(0.0, 1.0)).powi(2);
                        let band = if n.dot(lv.scale(1.0 / d)) > 0.25 { 0.8 } else { 0.15 };
                        accum = accum.add(albedo.mul(*color).scale(band * atten * 0.35));
                    }
                    _ => {}
                }
            }
            let rim = if (1.0 - ndotv) > 0.62 {
                mat.rim_strength * 0.38
            } else {
                0.0
            };
            accum.add(Vec3::splat(rim)).add(mat.emissive)
        }
        ShadingMode3D::Pbr | ShadingMode3D::PathTrace => {
            let (albedo, rough, n) = sample_procedural_albedo_and_bump(mat, wp, base_n, uv);
            let ndotv = n.dot(v).max(0.001);

            // Dielectric F0 derived accurately from IOR: ((ior - 1)/(ior + 1))^2
            let f0_dielectric = ((mat.ior - 1.0) / (mat.ior + 1.0)).powi(2).clamp(0.01, 0.25);
            let mut f0 = Vec3::splat(f0_dielectric).lerp(albedo, mat.metallic);
            if mat.iridescence > 0.01 {
                let irid = eval_iridescence_rgb(ndotv, mat.iridescence_ior, mat.iridescence_thickness_nm);
                f0 = f0.lerp(irid, mat.iridescence * 0.72);
            }

            let rtao = if allow_secondary_rays && sctx.raytraced_ao {
                sctx.bvh
                    .map(|b| b.trace_rtao(wp, n, sctx.scene_radius * 0.35, sctx.rtao_samples, px, py))
                    .unwrap_or(1.0)
            } else {
                1.0
            };

            // 1. PMREM Studio/Sky Image-Based Lighting (diffuse irradiance + prefiltered roughness specular)
            let refl_dir = v.scale(-1.0).reflect(n).normalize();
            let ks_ibl = fresnel_schlick(ndotv, f0);
            let kd_ibl = Vec3::ONE
                .sub(ks_ibl)
                .scale((1.0 - mat.metallic) * (1.0 - mat.transmission));
            let env_diff = sctx.env.sample_diffuse(n);
            let mut env_spec = sctx.env.sample_specular(refl_dir, rough);

            // Hybrid BVH mirror/glossy reflection bounce on metallic/clearcoat/smooth surfaces
            if allow_secondary_rays
                && sctx.raytraced_reflections
                && (mat.metallic > 0.25 || mat.clearcoat > 0.25 || rough < 0.35)
                && let Some(bvh) = sctx.bvh
            {
                let bounce_origin = wp.add(n.scale(RAY_EPSILON * 10.0));
                if let Some(hit) = bvh.intersect_closest(bounce_origin, refl_dir, RAY_EPSILON, 1e4) {
                    let hit_mat = &sctx.meshes[hit.mesh_idx].material;
                    let bounce_col = shade_fragment_full(
                        sctx,
                        hit_mat,
                        hit.world_pos,
                        hit.world_normal,
                        hit.uv,
                        refl_dir.scale(-1.0),
                        px,
                        py,
                        false,
                    );
                    let sharpness = (1.0 - rough).clamp(0.15, 1.0);
                    env_spec = env_spec.lerp(bounce_col, sharpness);
                }
            }

            let mut ambient = kd_ibl
                .mul(albedo)
                .mul(env_diff)
                .scale(0.55 * rtao)
                .add(ks_ibl.mul(env_spec).scale((1.0 - rough * 0.45) * (0.35 + 0.65 * rtao)));

            // Clearcoat PMREM IBL highlight
            if mat.clearcoat > 0.01 {
                let cc_f = 0.04 + 0.96 * (1.0 - ndotv).powi(5);
                let cc_env = sctx.env.sample_specular(refl_dir, 0.06);
                ambient = ambient.add(cc_env.scale(mat.clearcoat * cc_f * 0.85));
            }

            // Physical Glass Transmission + Snell Refraction + Beer-Lambert Volume Absorption
            if mat.transmission > 0.01 {
                let eta = 1.0 / mat.ior.max(1.01);
                let incident = v.scale(-1.0);
                let refr_dir = refract_vec(incident, n, eta).unwrap_or(refl_dir);
                let mut transmitted = sctx.env.sample_specular(refr_dir, rough * 0.35);
                let mut path_len = mat.thickness.max(0.15);

                if allow_secondary_rays
                    && sctx.raytraced_reflections
                    && let Some(bvh) = sctx.bvh
                {
                    let refr_orig = wp.sub(n.scale(RAY_EPSILON * 12.0));
                    if let Some(hit) = bvh.intersect_closest(refr_orig, refr_dir, RAY_EPSILON, 1e4) {
                        path_len = hit.t.min(mat.thickness.max(0.5) * 4.0);
                        if !hit.front_facing {
                            // Exiting the transmissive solid: refract back into air and trace past the exit surface.
                            let exit_dir = refract_vec(refr_dir, hit.world_normal, mat.ior.max(1.01))
                                .unwrap_or(refr_dir);
                            let exit_orig = hit.world_pos.sub(hit.world_normal.scale(RAY_EPSILON * 12.0));
                            if let Some(bg_hit) = bvh.intersect_closest(exit_orig, exit_dir, RAY_EPSILON, 1e4) {
                                let bg_mat = &sctx.meshes[bg_hit.mesh_idx].material;
                                transmitted = shade_fragment_full(
                                    sctx,
                                    bg_mat,
                                    bg_hit.world_pos,
                                    bg_hit.world_normal,
                                    bg_hit.uv,
                                    exit_dir.scale(-1.0),
                                    px,
                                    py,
                                    false,
                                );
                            } else {
                                transmitted = sctx.env.sample_specular(exit_dir, rough * 0.35);
                            }
                        } else {
                            let hit_mat = &sctx.meshes[hit.mesh_idx].material;
                            transmitted = shade_fragment_full(
                                sctx,
                                hit_mat,
                                hit.world_pos,
                                hit.world_normal,
                                hit.uv,
                                refr_dir.scale(-1.0),
                                px,
                                py,
                                false,
                            );
                        }
                    }
                }

                // Beer-Lambert exponential volume attenuation tinted by `attenuation_color`
                let att_dist = mat.attenuation_distance.max(0.05);
                let sigma = Vec3::new(
                    -(mat.attenuation_color.x.clamp(0.02, 1.0).ln()) / att_dist,
                    -(mat.attenuation_color.y.clamp(0.02, 1.0).ln()) / att_dist,
                    -(mat.attenuation_color.z.clamp(0.02, 1.0).ln()) / att_dist,
                );
                let absorb = sigma.scale(-path_len).exp();
                let trans_weight = mat.transmission * (1.0 - ks_ibl.luminance().clamp(0.0, 0.92));
                ambient = ambient.add(transmitted.mul(absorb).mul(albedo.lerp(Vec3::ONE, 0.5)).scale(trans_weight));
            }

            // 2. Direct Analytic Lights (Cook-Torrance GGX + Clearcoat + Charlie Sheen + Subsurface)
            let mut lo = Vec3::ZERO;
            for light in sctx.lights {
                match light {
                    ResolvedLight::Hemisphere { sky, ground } => {
                        let up_f = n.y * 0.5 + 0.5;
                        let env_h = ground.lerp(*sky, up_f);
                        ambient = ambient.add(kd_ibl.mul(albedo).mul(env_h).scale(0.32 * rtao));
                    }
                    ResolvedLight::Directional {
                        dir_to_light,
                        color,
                        cast_shadow,
                    } => {
                        let l = *dir_to_light;
                        let raw_ndotl = n.dot(l);
                        let vis = if raw_ndotl > -0.25 {
                            eval_shadow_vis(sctx, *cast_shadow, wp, n, l, 1e4, 0.04, px, py)
                        } else {
                            0.0
                        };
                        if raw_ndotl > 0.0 {
                            lo = lo.add(eval_physical_brdf(
                                n,
                                v,
                                l,
                                ndotv,
                                raw_ndotl,
                                albedo,
                                f0,
                                mat,
                                rough,
                                color.scale(vis),
                            ));
                        }
                        if mat.subsurface > 0.01 {
                            lo = lo.add(eval_subsurface_wrap(n, v, l, mat, color.scale(0.4 + 0.6 * vis)));
                        }
                    }
                    ResolvedLight::Point {
                        pos,
                        color,
                        distance,
                    } => {
                        let to_l = pos.sub(wp);
                        let d = to_l.length().max(0.05);
                        let l = to_l.scale(1.0 / d);
                        let raw_ndotl = n.dot(l);
                        if raw_ndotl <= -0.25 {
                            continue;
                        }
                        let falloff = (1.0 - (d / *distance).clamp(0.0, 1.0)).powi(2);
                        let atten = falloff / (1.0 + 0.14 * d * d);
                        let vis = eval_shadow_vis(sctx, true, wp, n, l, d - 0.02, 0.05, px, py);
                        if raw_ndotl > 0.0 {
                            lo = lo.add(eval_physical_brdf(
                                n,
                                v,
                                l,
                                ndotv,
                                raw_ndotl,
                                albedo,
                                f0,
                                mat,
                                rough,
                                color.scale(atten * vis),
                            ));
                        }
                        if mat.subsurface > 0.01 {
                            lo = lo.add(eval_subsurface_wrap(n, v, l, mat, color.scale(atten)));
                        }
                    }
                    ResolvedLight::Spot {
                        pos,
                        dir_from_light,
                        color,
                        cos_outer,
                        cos_inner,
                    } => {
                        let to_l = pos.sub(wp);
                        let d = to_l.length().max(0.05);
                        let l = to_l.scale(1.0 / d);
                        let raw_ndotl = n.dot(l);
                        if raw_ndotl <= 0.0 {
                            continue;
                        }
                        let theta = l.scale(-1.0).dot(*dir_from_light);
                        let spot = ((theta - *cos_outer) / (*cos_inner - *cos_outer).max(1e-4))
                            .clamp(0.0, 1.0);
                        if spot <= 0.0 {
                            continue;
                        }
                        let atten = spot / (1.0 + 0.1 * d * d);
                        let vis = eval_shadow_vis(sctx, true, wp, n, l, d - 0.02, 0.04, px, py);
                        lo = lo.add(eval_physical_brdf(
                            n,
                            v,
                            l,
                            ndotv,
                            raw_ndotl,
                            albedo,
                            f0,
                            mat,
                            rough,
                            color.scale(atten * vis),
                        ));
                    }
                }
            }

            let rim = (1.0 - ndotv).powf(3.2) * mat.rim_strength * 0.22;
            ambient.add(lo).add(Vec3::splat(rim)).add(mat.emissive)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn eval_shadow_vis(
    sctx: &ShadeContext<'_>,
    cast_shadow: bool,
    wp: Vec3,
    n: Vec3,
    dir_to_light: Vec3,
    max_dist: f32,
    angular_radius: f32,
    px: u32,
    py: u32,
) -> f32 {
    if !cast_shadow {
        return 1.0;
    }
    if sctx.raytraced_shadows
        && let Some(bvh) = sctx.bvh
    {
        return bvh.trace_soft_shadow(
            wp,
            n,
            dir_to_light,
            max_dist,
            angular_radius,
            sctx.shadow_samples,
            px,
            py,
        );
    }
    if max_dist > 1e3 {
        sctx.shadow_map.map(|sm| sm.sample_pcf(wp, n)).unwrap_or(1.0)
    } else {
        1.0
    }
}

#[allow(clippy::too_many_arguments)]
fn eval_physical_brdf(
    n: Vec3,
    v: Vec3,
    l: Vec3,
    ndotv: f32,
    ndotl: f32,
    albedo: Vec3,
    f0: Vec3,
    mat: &ResolvedMaterial3D,
    roughness: f32,
    radiance: Vec3,
) -> Vec3 {
    let h = v.add(l).normalize();
    let ndoth = n.dot(h).max(0.0);
    let hdotv = h.dot(v).max(0.0);

    let ndf = distribution_ggx(ndoth, roughness);
    let g = geometry_schlick_ggx(ndotv, roughness) * geometry_schlick_ggx(ndotl, roughness);
    let f = fresnel_schlick(hdotv, f0);

    let spec = f.scale((ndf * g) / (4.0 * ndotv * ndotl).max(1e-4));
    let kd = Vec3::ONE
        .sub(f)
        .scale((1.0 - mat.metallic) * (1.0 - mat.transmission));
    let diff = kd.mul(albedo).scale(1.0 / PI);

    let mut total = diff.add(spec);
    if mat.clearcoat > 0.01 {
        let cc_d = distribution_ggx(ndoth, 0.08);
        let cc_f = 0.04 + 0.96 * (1.0 - hdotv).powi(5);
        total = total.add(Vec3::splat(mat.clearcoat * cc_d * cc_f * 0.25));
    }
    if mat.sheen > 0.01 {
        let sheen_d = distribution_charlie(ndoth, mat.sheen_roughness);
        let sheen_vis = 1.0 / (4.0 * (ndotl + ndotv - ndotl * ndotv)).max(0.25);
        total = total.add(mat.sheen_color.scale(mat.sheen * sheen_d * sheen_vis * 0.45));
    }
    total.mul(radiance).scale(ndotl)
}

/// Wrap + view-dependent backlit subsurface scattering (skin, wax, translucent ears/leaves).
#[inline]
fn eval_subsurface_wrap(
    n: Vec3,
    v: Vec3,
    l: Vec3,
    mat: &ResolvedMaterial3D,
    radiance: Vec3,
) -> Vec3 {
    let wrap = ((n.dot(l) + 0.5) / 1.5).clamp(0.0, 1.0);
    let back_dir = l.add(n.scale(0.45)).normalize();
    let backlit = v.dot(back_dir.scale(-1.0)).max(0.0).powi(3);
    mat.subsurface_color
        .mul(radiance)
        .scale(mat.subsurface * (wrap * 0.22 + backlit * 0.55))
}

#[inline]
fn refract_vec(i: Vec3, n: Vec3, eta: f32) -> Option<Vec3> {
    let cosi = (-n.dot(i)).clamp(-1.0, 1.0);
    let k = 1.0 - eta * eta * (1.0 - cosi * cosi);
    if k < 0.0 {
        None
    } else {
        Some(i.scale(eta).add(n.scale(eta * cosi - k.sqrt())).normalize())
    }
}

// ============================================================================
// Main View Renderer: 32x32 Parallel Tiled Rasterizer + Optional PathTrace GI
// ============================================================================

#[allow(clippy::too_many_arguments)]
pub fn render_single_view(
    scene: &FlattenedScene3D,
    spec: &Scene3DSpec,
    preset: ViewPreset3D,
    lights: &[ResolvedLight],
    env: &PmremCubemap,
    shadow_map: Option<&ShadowMap>,
    bvh: Option<&SceneBvh>,
    width: usize,
    height: usize,
    time_sec: f64,
    theme: &DocumentTheme,
) -> Vec<u8> {
    let ssaa = usize::from(spec.post.ssaa.clamp(1, 2));
    let eff_ssaa = if matches!(spec.shading, ShadingMode3D::PathTrace)
        || width * height * ssaa * ssaa > MAX_SSAA_PIXEL_BUDGET
    {
        1
    } else {
        ssaa
    };
    let rw = width * eff_ssaa;
    let rh = height * eff_ssaa;
    let npix = rw * rh;

    let bg_top = spec
        .background_top
        .as_deref()
        .map(|s| resolve_linear_rgb(s, theme, Vec3::new(0.025, 0.026, 0.032)))
        .unwrap_or_else(|| resolve_linear_rgb("surface", theme, Vec3::new(0.025, 0.026, 0.032)));
    let bg_bot = spec
        .background_bottom
        .as_deref()
        .map(|s| resolve_linear_rgb(s, theme, Vec3::new(0.008, 0.008, 0.010)))
        .unwrap_or_else(|| resolve_linear_rgb("bg", theme, Vec3::new(0.008, 0.008, 0.010)));

    let aspect = (rw as f32) / (rh.max(1) as f32);
    let cam = resolve_camera(
        &spec.camera,
        preset,
        scene.bounds_min,
        scene.bounds_max,
        aspect,
        time_sec,
    );
    let scene_radius = scene.bounds_max.sub(scene.bounds_min).length().max(1.0) * 0.5;

    let sctx = ShadeContext {
        shading: spec.shading,
        meshes: &scene.meshes,
        lights,
        env,
        shadow_map,
        bvh,
        raytraced_shadows: spec.post.raytraced_shadows && bvh.is_some(),
        shadow_samples: spec.post.shadow_samples.clamp(1, 8),
        raytraced_reflections: spec.post.raytraced_reflections && bvh.is_some(),
        raytraced_ao: spec.post.raytraced_ao && bvh.is_some(),
        rtao_samples: spec.post.rtao_samples.clamp(1, 16),
        scene_radius,
    };

    let mut hdr = vec![Vec3::ZERO; npix];
    let mut alpha = vec![if spec.transparent_bg { 0.0_f32 } else { 1.0_f32 }; npix];
    let mut depth = vec![1.0_f32; npix];
    let mut nbuf = vec![Vec3::ZERO; npix];

    if matches!(spec.shading, ShadingMode3D::PathTrace)
        && let Some(scene_bvh) = bvh
    {
        render_pathtrace_tiled(
            scene_bvh,
            &sctx,
            spec,
            &cam,
            bg_top,
            bg_bot,
            rw,
            rh,
            &mut hdr,
            &mut alpha,
            &mut depth,
            &mut nbuf,
        );
    } else if matches!(spec.shading, ShadingMode3D::Wireframe) {
        fill_backdrop(spec, env, &cam, bg_top, bg_bot, rw, rh, &mut hdr);
        render_wireframe_all(scene, &cam, rw, rh, &mut hdr, &mut alpha, &mut depth);
    } else {
        // 32x32 Multi-Core Tile-Based Parallel Rasterization (Intel Larrabee style)
        render_tiled_raster(
            scene,
            &sctx,
            spec,
            &cam,
            bg_top,
            bg_bot,
            rw,
            rh,
            &mut hdr,
            &mut alpha,
            &mut depth,
            &mut nbuf,
        );
    }

    // Edge-preserving À-trous Wavelet Denoiser (automatic on PathTrace or Raytraced AO/Shadows!)
    if spec.post.denoise
        || matches!(spec.shading, ShadingMode3D::PathTrace)
        || (sctx.raytraced_ao && sctx.rtao_samples <= 6)
    {
        apply_atrous_denoise(&mut hdr, &depth, &nbuf, rw, rh);
    }

    // Screen-space SSAO-lite fallback when BVH RTAO is not active
    if spec.post.ssao
        && !sctx.raytraced_ao
        && spec.post.ssao_strength > 0.01
        && !matches!(
            spec.shading,
            ShadingMode3D::Wireframe | ShadingMode3D::Normal | ShadingMode3D::PathTrace
        )
    {
        apply_ssao_lite(&mut hdr, &depth, rw, rh, spec.post.ssao_strength.clamp(0.0, 1.0));
    }

    // Atmospheric distance + height fog
    if let Some(ref fog) = spec.fog {
        let fog_rgb = fog
            .color
            .as_deref()
            .map(|c| resolve_linear_rgb(c, theme, bg_bot))
            .unwrap_or_else(|| env.sample_background(Vec3::new(0.0, 0.04, 1.0)));
        apply_atmospheric_fog(&mut hdr, &depth, rw, rh, &cam, fog, fog_rgb);
    }

    // Silhouette ink outlines (explicit or automatic on CelToon)
    let outline_px = if spec.post.outline_width > 0.01 {
        spec.post.outline_width
    } else if matches!(spec.shading, ShadingMode3D::CelToon) {
        1.1
    } else {
        0.0
    };
    if outline_px > 0.01 {
        let ink = spec
            .post
            .outline_color
            .as_deref()
            .map(|s| resolve_linear_rgb(s, theme, Vec3::new(0.015, 0.015, 0.02)))
            .unwrap_or(Vec3::new(0.015, 0.015, 0.02));
        apply_silhouette_outline(&mut hdr, &mut alpha, &depth, &nbuf, rw, rh, ink, outline_px);
    }

    // Physical Depth-of-Field Bokeh
    if let Some(ref dof) = spec.post.dof
        && dof.aperture > 1e-4
    {
        apply_depth_of_field(&mut hdr, &depth, rw, rh, &cam, dof);
    }

    // HDR Bloom
    if spec.post.bloom_strength > 0.01 {
        apply_hdr_bloom(
            &mut hdr,
            rw,
            rh,
            spec.post.bloom_threshold.max(0.2),
            spec.post.bloom_strength.clamp(0.0, 2.0),
        );
    }

    tonemap_and_downsample_rgba8(
        &hdr,
        &alpha,
        width,
        height,
        eff_ssaa,
        spec.post.exposure.clamp(0.1, 8.0),
        spec.post.vignette.clamp(0.0, 0.85),
        spec.post.tone_mapping,
        spec.transparent_bg,
    )
}

fn fill_backdrop(
    spec: &Scene3DSpec,
    env: &PmremCubemap,
    cam: &ResolvedCamera,
    bg_top: Vec3,
    bg_bot: Vec3,
    rw: usize,
    rh: usize,
    hdr: &mut [Vec3],
) {
    if spec.transparent_bg {
        return;
    }
    for y in 0..rh {
        let fy = (y as f32 + 0.5) / (rh.max(1) as f32);
        let row = y * rw;
        if spec.environment.visible_background {
            for x in 0..rw {
                let fx = (x as f32 + 0.5) / (rw.max(1) as f32);
                let ray_dir = cam.pixel_ray_dir(fx, fy);
                hdr[row + x] = env.sample_background(ray_dir);
            }
        } else {
            let row_c = bg_top.lerp(bg_bot, fy);
            for x in 0..rw {
                hdr[row + x] = row_c;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_tiled_raster(
    scene: &FlattenedScene3D,
    sctx: &ShadeContext<'_>,
    spec: &Scene3DSpec,
    cam: &ResolvedCamera,
    bg_top: Vec3,
    bg_bot: Vec3,
    rw: usize,
    rh: usize,
    hdr: &mut [Vec3],
    alpha: &mut [f32],
    depth: &mut [f32],
    nbuf: &mut [Vec3],
) {
    let tiles_x = rw.div_ceil(TILE_SIZE);
    let tiles_y = rh.div_ceil(TILE_SIZE);
    let tile_count = tiles_x * tiles_y;

    // 1. Project, clip, and collect opaque then translucent screen-space triangles
    let mut mesh_order: Vec<usize> = (0..scene.meshes.len()).collect();
    mesh_order.sort_by_key(|&i| {
        let m = &scene.meshes[i].material;
        m.opacity < 0.99 || m.transmission > 0.01
    });

    let mut screen_tris = Vec::<ScreenTri>::with_capacity(scene.total_triangles);
    let mut tile_bins: Vec<Vec<u32>> = (0..tile_count).map(|_| Vec::new()).collect();

    for mesh_idx in mesh_order {
        let mesh = &scene.meshes[mesh_idx];
        if mesh.material.opacity <= 0.005 {
            continue;
        }
        let is_translucent = mesh.material.opacity < 0.99;

        for &[i0, i1, i2] in &mesh.indices {
            let v0 = mesh.vertices[i0 as usize];
            let v1 = mesh.vertices[i1 as usize];
            let v2 = mesh.vertices[i2 as usize];
            let face_n = v1.pos.sub(v0.pos).cross(v2.pos.sub(v0.pos)).normalize();
            let cv = |v: Vertex3D| -> ClipVert {
                ClipVert {
                    clip: cam.view_proj.project_point(v.pos),
                    world_pos: v.pos,
                    world_normal: if mesh.material.flat_shading {
                        face_n
                    } else {
                        v.normal
                    },
                    uv: v.uv,
                }
            };
            let (clipped, count) = clip_tri_near_plane(cv(v0), cv(v1), cv(v2));
            if count < 3 {
                continue;
            }
            for k in 1..(count - 1) {
                let tri = [clipped[0], clipped[k], clipped[k + 1]];
                if let Some(st) = setup_screen_tri(tri, mesh_idx, mesh.material.double_sided, is_translucent, rw, rh) {
                    let tri_id = screen_tris.len() as u32;
                    let tx0 = st.min_x / TILE_SIZE;
                    let tx1 = (st.max_x / TILE_SIZE).min(tiles_x - 1);
                    let ty0 = st.min_y / TILE_SIZE;
                    let ty1 = (st.max_y / TILE_SIZE).min(tiles_y - 1);
                    screen_tris.push(st);
                    for ty in ty0..=ty1 {
                        let trow = ty * tiles_x;
                        for tx in tx0..=tx1 {
                            tile_bins[trow + tx].push(tri_id);
                        }
                    }
                }
            }
        }
    }

    // 2. Render tile-rows in parallel across CPU cores (`std::thread::scope`, zero unsafe!)
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, MAX_RASTER_THREADS)
        .min(tiles_y.max(1));

    let rows_per_worker = tiles_y.div_ceil(workers);
    let band_px_h = rows_per_worker * TILE_SIZE;

    std::thread::scope(|scope| {
        let mut hdr_rem = hdr;
        let mut alpha_rem = alpha;
        let mut depth_rem = depth;
        let mut nbuf_rem = nbuf;
        let mut y_start = 0usize;
        let mut ty_start = 0usize;

        while y_start < rh && ty_start < tiles_y {
            let y_end = (y_start + band_px_h).min(rh);
            let ty_end = (ty_start + rows_per_worker).min(tiles_y);
            let slice_len = (y_end - y_start) * rw;

            let (hdr_band, hdr_next) = hdr_rem.split_at_mut(slice_len);
            let (alpha_band, alpha_next) = alpha_rem.split_at_mut(slice_len);
            let (depth_band, depth_next) = depth_rem.split_at_mut(slice_len);
            let (nbuf_band, nbuf_next) = nbuf_rem.split_at_mut(slice_len);
            hdr_rem = hdr_next;
            alpha_rem = alpha_next;
            depth_rem = depth_next;
            nbuf_rem = nbuf_next;

            let tris_ref = &screen_tris;
            let bins_ref = &tile_bins;
            let band_y0 = y_start;

            scope.spawn(move || {
                // L1/L2 cache-resident scratch tile buffers (reused across all tiles on this thread)
                let mut t_hdr = [Vec3::ZERO; TILE_PIXELS];
                let mut t_alpha = [1.0_f32; TILE_PIXELS];
                let mut t_depth = [1.0_f32; TILE_PIXELS];
                let mut t_nbuf = [Vec3::ZERO; TILE_PIXELS];

                for ty in ty_start..ty_end {
                    let y0 = ty * TILE_SIZE;
                    let y1 = (y0 + TILE_SIZE).min(rh);
                    let th = y1 - y0;

                    for tx in 0..tiles_x {
                        let x0 = tx * TILE_SIZE;
                        let x1 = (x0 + TILE_SIZE).min(rw);
                        let tw = x1 - x0;

                        // Initialize tile backdrop in L1 cache
                        for ly in 0..th {
                            let gy = y0 + ly;
                            let fy = (gy as f32 + 0.5) / (rh.max(1) as f32);
                            let row_c = bg_top.lerp(bg_bot, fy);
                            let trow = ly * TILE_SIZE;
                            for lx in 0..tw {
                                let idx = trow + lx;
                                t_depth[idx] = 1.0;
                                t_nbuf[idx] = Vec3::ZERO;
                                if spec.transparent_bg {
                                    t_hdr[idx] = Vec3::ZERO;
                                    t_alpha[idx] = 0.0;
                                } else if spec.environment.visible_background {
                                    let fx = ((x0 + lx) as f32 + 0.5) / (rw.max(1) as f32);
                                    t_hdr[idx] = sctx.env.sample_background(cam.pixel_ray_dir(fx, fy));
                                    t_alpha[idx] = 1.0;
                                } else {
                                    t_hdr[idx] = row_c;
                                    t_alpha[idx] = 1.0;
                                }
                            }
                        }

                        // Rasterize binned triangles overlapping this tile with incremental edge stepping + Early-Z
                        for &tri_id in &bins_ref[ty * tiles_x + tx] {
                            let st = &tris_ref[tri_id as usize];
                            let mat = &sctx.meshes[st.mesh_idx].material;
                            let bx0 = st.min_x.max(x0);
                            let bx1 = st.max_x.min(x1 - 1);
                            let by0 = st.min_y.max(y0);
                            let by1 = st.max_y.min(y1 - 1);
                            if bx0 > bx1 || by0 > by1 {
                                continue;
                            }

                            let start_px = bx0 as f32 + 0.5;
                            let start_py = by0 as f32 + 0.5;
                            let mut row_b0 =
                                edge_fn_2d(st.sx[1], st.sy[1], st.sx[2], st.sy[2], start_px, start_py)
                                    * st.inv_area;
                            let mut row_b1 =
                                edge_fn_2d(st.sx[2], st.sy[2], st.sx[0], st.sy[0], start_px, start_py)
                                    * st.inv_area;

                            for gy in by0..=by1 {
                                let ly = gy - y0;
                                let trow = ly * TILE_SIZE;
                                let mut b0 = row_b0;
                                let mut b1 = row_b1;
                                for gx in bx0..=bx1 {
                                    let b2 = 1.0 - b0 - b1;
                                    if b0 >= st.edge_eps[0]
                                        && b1 >= st.edge_eps[1]
                                        && b2 >= st.edge_eps[2]
                                    {
                                        let z = b0 * st.sz[0] + b1 * st.sz[1] + b2 * st.sz[2];
                                        let tidx = trow + (gx - x0);
                                        // Early-Z rejection BEFORE perspective attribute interpolation & PBR shading!
                                        if z >= 0.0 && z <= 1.0 && z < t_depth[tidx] {
                                            let pw0 = b0 * st.inv_w[0];
                                            let pw1 = b1 * st.inv_w[1];
                                            let pw2 = b2 * st.inv_w[2];
                                            let inv_sum = 1.0 / (pw0 + pw1 + pw2).max(1e-8);
                                            let k0 = pw0 * inv_sum;
                                            let k1 = pw1 * inv_sum;
                                            let k2 = pw2 * inv_sum;

                                            let wp = st.wp[0]
                                                .scale(k0)
                                                .add(st.wp[1].scale(k1))
                                                .add(st.wp[2].scale(k2));
                                            let wn = st.wn[0]
                                                .scale(k0)
                                                .add(st.wn[1].scale(k1))
                                                .add(st.wn[2].scale(k2))
                                                .scale(st.n_sign)
                                                .normalize();
                                            let uv = Vec2::new(
                                                st.uv[0].x * k0 + st.uv[1].x * k1 + st.uv[2].x * k2,
                                                st.uv[0].y * k0 + st.uv[1].y * k1 + st.uv[2].y * k2,
                                            );
                                            let view_dir = cam.eye.sub(wp).normalize();
                                            let shaded = shade_fragment_full(
                                                sctx,
                                                mat,
                                                wp,
                                                wn,
                                                uv,
                                                view_dir,
                                                gx as u32,
                                                gy as u32,
                                                true,
                                            );

                                            if st.is_translucent {
                                                let op = mat.opacity;
                                                t_hdr[tidx] =
                                                    t_hdr[tidx].scale(1.0 - op).add(shaded.scale(op));
                                                t_alpha[tidx] =
                                                    (t_alpha[tidx] + op * (1.0 - t_alpha[tidx])).clamp(0.0, 1.0);
                                            } else {
                                                t_depth[tidx] = z;
                                                t_hdr[tidx] = shaded;
                                                t_alpha[tidx] = 1.0;
                                                t_nbuf[tidx] = wn;
                                            }
                                        }
                                    }
                                    b0 += st.db0_dx;
                                    b1 += st.db1_dx;
                                }
                                row_b0 += st.db0_dy;
                                row_b1 += st.db1_dy;
                            }
                        }

                        // Flush finished tile cleanly into disjoint band slices
                        for ly in 0..th {
                            let dst = (y0 + ly - band_y0) * rw + x0;
                            let src = ly * TILE_SIZE;
                            hdr_band[dst..dst + tw].copy_from_slice(&t_hdr[src..src + tw]);
                            alpha_band[dst..dst + tw].copy_from_slice(&t_alpha[src..src + tw]);
                            depth_band[dst..dst + tw].copy_from_slice(&t_depth[src..src + tw]);
                            nbuf_band[dst..dst + tw].copy_from_slice(&t_nbuf[src..src + tw]);
                        }
                    }
                }
            });

            y_start = y_end;
            ty_start = ty_end;
        }
    });
}

fn setup_screen_tri(
    tri: [ClipVert; 3],
    mesh_idx: usize,
    double_sided: bool,
    is_translucent: bool,
    rw: usize,
    rh: usize,
) -> Option<ScreenTri> {
    let mut sx = [0.0_f32; 3];
    let mut sy = [0.0_f32; 3];
    let mut sz = [0.0_f32; 3];
    let mut inv_w = [0.0_f32; 3];

    for i in 0..3 {
        let w = tri[i].clip[3];
        if w <= 1e-6 {
            return None;
        }
        let iw = 1.0 / w;
        inv_w[i] = iw;
        sx[i] = (tri[i].clip[0] * iw * 0.5 + 0.5) * (rw as f32);
        sy[i] = (0.5 - tri[i].clip[1] * iw * 0.5) * (rh as f32);
        sz[i] = tri[i].clip[2] * iw * 0.5 + 0.5;
    }

    let area = edge_fn_2d(sx[0], sy[0], sx[1], sy[1], sx[2], sy[2]);
    if area.abs() < 1e-4 {
        return None;
    }
    // Right-handed CCW triangles project with POSITIVE signed area in Y-down screen space
    // (`sy` increases downward while `sx` increases rightward).
    let front_facing = area > 0.0;
    if !front_facing && !double_sided {
        return None;
    }

    let min_x_f = sx[0].min(sx[1]).min(sx[2]).floor();
    let max_x_f = sx[0].max(sx[1]).max(sx[2]).ceil();
    let min_y_f = sy[0].min(sy[1]).min(sy[2]).floor();
    let max_y_f = sy[0].max(sy[1]).max(sy[2]).ceil();
    if max_x_f < 0.0 || max_y_f < 0.0 || min_x_f >= rw as f32 || min_y_f >= rh as f32 {
        return None;
    }
    let min_x = min_x_f.max(0.0) as usize;
    let max_x = max_x_f.min((rw - 1) as f32) as usize;
    let min_y = min_y_f.max(0.0) as usize;
    let max_y = max_y_f.min((rh - 1) as f32) as usize;
    if min_x > max_x || min_y > max_y {
        return None;
    }

    let inv_area = 1.0 / area;
    let db0_dx = (sy[2] - sy[1]) * inv_area;
    let db0_dy = -(sx[2] - sx[1]) * inv_area;
    let db1_dx = (sy[0] - sy[2]) * inv_area;
    let db1_dy = -(sx[0] - sx[2]) * inv_area;

    // Exact Direct3D/OpenGL top-left fill tie-breaker per edge (eliminates shared-edge seams).
    let is_top_left = |a: usize, b: usize| -> bool {
        let (ax, ay, bx, by) = if front_facing {
            (sx[a], sy[a], sx[b], sy[b])
        } else {
            (sx[b], sy[b], sx[a], sy[a])
        };
        (by > ay) || ((by - ay).abs() <= 1e-6 && bx < ax)
    };
    let edge_eps = [
        if is_top_left(1, 2) { -1e-6 } else { 1e-7 },
        if is_top_left(2, 0) { -1e-6 } else { 1e-7 },
        if is_top_left(0, 1) { -1e-6 } else { 1e-7 },
    ];

    Some(ScreenTri {
        mesh_idx,
        sx,
        sy,
        sz,
        inv_w,
        wp: [tri[0].world_pos, tri[1].world_pos, tri[2].world_pos],
        wn: [tri[0].world_normal, tri[1].world_normal, tri[2].world_normal],
        uv: [tri[0].uv, tri[1].uv, tri[2].uv],
        n_sign: if front_facing { 1.0 } else { -1.0 },
        is_translucent,
        inv_area,
        db0_dx,
        db0_dy,
        db1_dx,
        db1_dy,
        edge_eps,
        min_x,
        max_x,
        min_y,
        max_y,
    })
}

// ============================================================================
// Monte Carlo 2-Bounce Path Tracer (`ShadingMode3D::PathTrace`, Parallel Tiled)
// ============================================================================

#[allow(clippy::too_many_arguments)]
fn render_pathtrace_tiled(
    bvh: &SceneBvh,
    sctx: &ShadeContext<'_>,
    spec: &Scene3DSpec,
    cam: &ResolvedCamera,
    bg_top: Vec3,
    bg_bot: Vec3,
    rw: usize,
    rh: usize,
    hdr: &mut [Vec3],
    alpha: &mut [f32],
    depth: &mut [f32],
    nbuf: &mut [Vec3],
) {
    let spp = spec.post.path_trace_spp.clamp(1, 32);
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, MAX_RASTER_THREADS)
        .min(rh.max(1));
    let rows_per = rh.div_ceil(workers);

    std::thread::scope(|scope| {
        let mut hdr_rem = hdr;
        let mut alpha_rem = alpha;
        let mut depth_rem = depth;
        let mut nbuf_rem = nbuf;
        let mut y0 = 0usize;

        while y0 < rh {
            let y1 = (y0 + rows_per).min(rh);
            let len = (y1 - y0) * rw;
            let (hb, hn) = hdr_rem.split_at_mut(len);
            let (ab, an) = alpha_rem.split_at_mut(len);
            let (db, dn) = depth_rem.split_at_mut(len);
            let (nb, nn) = nbuf_rem.split_at_mut(len);
            hdr_rem = hn;
            alpha_rem = an;
            depth_rem = dn;
            nbuf_rem = nn;

            scope.spawn(move || {
                for y in y0..y1 {
                    let row = (y - y0) * rw;
                    let fy_base = (y as f32 + 0.5) / (rh.max(1) as f32);
                    for x in 0..rw {
                        let mut rad_sum = Vec3::ZERO;
                        let mut hit_any = false;
                        let mut best_d = 1.0_f32;
                        let mut first_n = Vec3::ZERO;

                        for s in 0..spp {
                            let seed = hash_pixel_seed(x as u32, y as u32, u32::from(s) + 1);
                            let jx = if spp > 1 { halton(u32::from(s) + 1, 2) - 0.5 } else { 0.0 };
                            let jy = if spp > 1 { halton(u32::from(s) + 1, 3) - 0.5 } else { 0.0 };
                            let fx = (x as f32 + 0.5 + jx) / (rw.max(1) as f32);
                            let fy = (y as f32 + 0.5 + jy) / (rh.max(1) as f32);
                            let ray_dir = cam.pixel_ray_dir(fx, fy);

                            if let Some(hit) = bvh.intersect_closest(cam.eye, ray_dir, cam.near, cam.far) {
                                hit_any = true;
                                let ndc = cam.view_proj.project_point(hit.world_pos);
                                let z = if ndc[3].abs() > 1e-6 {
                                    (ndc[2] / ndc[3] * 0.5 + 0.5).clamp(0.0, 1.0)
                                } else {
                                    0.5
                                };
                                if z < best_d {
                                    best_d = z;
                                    first_n = hit.world_normal;
                                }
                                let mat = &sctx.meshes[hit.mesh_idx].material;
                                // Direct + analytical IBL base
                                let direct = shade_fragment_full(
                                    sctx,
                                    mat,
                                    hit.world_pos,
                                    hit.world_normal,
                                    hit.uv,
                                    ray_dir.scale(-1.0),
                                    x as u32,
                                    y as u32,
                                    false,
                                );

                                // One stochastic GI bounce (cosine hemisphere for diffuse, lobe for metallic)
                                let (albedo, rough, n) =
                                    sample_procedural_albedo_and_bump(mat, hit.world_pos, hit.world_normal, hit.uv);
                                let (t_ax, b_ax) = build_onb(n);
                                let u1 = ((seed & 0xFFFF) as f32 + 0.5) / 65536.0;
                                let u2 = (((seed >> 16) & 0xFFFF) as f32 + 0.5) / 65536.0;
                                let r = u1.sqrt();
                                let phi = u2 * TAU;
                                let (sp, cp) = phi.sin_cos();
                                let z_h = (1.0 - u1).max(0.0).sqrt();
                                let bounce_dir = t_ax
                                    .scale(r * cp)
                                    .add(b_ax.scale(r * sp))
                                    .add(n.scale(z_h))
                                    .normalize();
                                let bounce_orig = hit.world_pos.add(n.scale(RAY_EPSILON * 10.0));
                                let indirect = if let Some(b_hit) =
                                    bvh.intersect_closest(bounce_orig, bounce_dir, RAY_EPSILON, 1e4)
                                {
                                    let b_mat = &sctx.meshes[b_hit.mesh_idx].material;
                                    let b_col = shade_fragment_full(
                                        sctx,
                                        b_mat,
                                        b_hit.world_pos,
                                        b_hit.world_normal,
                                        b_hit.uv,
                                        bounce_dir.scale(-1.0),
                                        x as u32,
                                        y as u32,
                                        false,
                                    );
                                    b_col.mul(albedo).scale(0.52 * (1.0 - mat.metallic * 0.5))
                                } else {
                                    sctx.env.sample_specular(bounce_dir, rough).mul(albedo).scale(0.18)
                                };
                                rad_sum = rad_sum.add(direct.add(indirect));
                            } else if !spec.transparent_bg {
                                let bg = if spec.environment.visible_background {
                                    sctx.env.sample_background(ray_dir)
                                } else {
                                    bg_top.lerp(bg_bot, fy_base)
                                };
                                rad_sum = rad_sum.add(bg);
                            }
                        }

                        let idx = row + x;
                        hb[idx] = rad_sum.scale(1.0 / f32::from(spp));
                        ab[idx] = if hit_any || !spec.transparent_bg { 1.0 } else { 0.0 };
                        db[idx] = best_d;
                        nb[idx] = first_n;
                    }
                }
            });

            y0 = y1;
        }
    });
}

fn render_wireframe_all(
    scene: &FlattenedScene3D,
    cam: &ResolvedCamera,
    rw: usize,
    rh: usize,
    hdr: &mut [Vec3],
    alpha: &mut [f32],
    depth: &mut [f32],
) {
    for mesh in &scene.meshes {
        let col = mesh.material.base_color.add(mesh.material.emissive);
        for &[i0, i1, i2] in &mesh.indices {
            let cv = |v: Vertex3D| -> ClipVert {
                ClipVert {
                    clip: cam.view_proj.project_point(v.pos),
                    world_pos: v.pos,
                    world_normal: v.normal,
                    uv: v.uv,
                }
            };
            let (clipped, count) = clip_tri_near_plane(
                cv(mesh.vertices[i0 as usize]),
                cv(mesh.vertices[i1 as usize]),
                cv(mesh.vertices[i2 as usize]),
            );
            if count < 3 {
                continue;
            }
            for k in 1..(count - 1) {
                let tri = [clipped[0], clipped[k], clipped[k + 1]];
                let mut pts = [Vec3::ZERO; 3];
                let mut ok = true;
                for i in 0..3 {
                    let w = tri[i].clip[3];
                    if w <= 1e-6 {
                        ok = false;
                        break;
                    }
                    let iw = 1.0 / w;
                    pts[i] = Vec3::new(
                        (tri[i].clip[0] * iw * 0.5 + 0.5) * (rw as f32),
                        (0.5 - tri[i].clip[1] * iw * 0.5) * (rh as f32),
                        tri[i].clip[2] * iw * 0.5 + 0.5,
                    );
                }
                if !ok {
                    continue;
                }
                for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                    let (p0, p1) = (pts[a], pts[b]);
                    let steps = (p1.x - p0.x)
                        .abs()
                        .max((p1.y - p0.y).abs())
                        .ceil()
                        .clamp(1.0, 4096.0) as usize;
                    for s in 0..=steps {
                        let t = s as f32 / steps as f32;
                        let x = (p0.x + (p1.x - p0.x) * t).round() as i32;
                        let y = (p0.y + (p1.y - p0.y) * t).round() as i32;
                        let z = p0.z + (p1.z - p0.z) * t;
                        if x >= 0 && x < rw as i32 && y >= 0 && y < rh as i32 && (0.0..=1.0).contains(&z)
                        {
                            let idx = (y as usize) * rw + (x as usize);
                            if z <= depth[idx] + 0.002 {
                                depth[idx] = z;
                                hdr[idx] = col;
                                alpha[idx] = 1.0;
                            }
                        }
                    }
                }
            }
        }
    }
}
