//! Three.js Scene Graph Extras & Advanced Geometry Builders:
//! - True zero-duplication `InstancedMesh` transforms & Poisson/Halton procedural scatter
//! - Global & local `ClippingPlane3D` cutaway planes (shared by rasterizer + BVH raytracer)
//! - Projected `Decal3D` (`DecalGeometry` via exact Sutherland–Hodgman OBB polygon clipping)
//! - 3D `Points` / particle cloud builder & Fat `Line2` Catmull-Rom curve builder
//! - Distance-driven `LodLevel3D` selector (using Garland–Heckbert QEM `decimate`)
//! - `TorusKnot` Frenet generator & `Heightfield` procedural/grid terrain generator

use super::cad_ops::{MeshOp3D, apply_mesh_ops};
use super::constants::{MAX_3D_CLIPPING_PLANES, MAX_3D_INSTANCES, MAX_3D_POINTS};
use super::geometry::{RawMesh, Vertex3D};
use super::math::{Mat4, Vec2, Vec3, eval_catmull_rom_3d, halton, rotate_around_axis};
use super::pbr_extra::fbm_3d;
use super::{Material3D, ResolvedMaterial3D, WorldMesh};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

// ============================================================================
// Clipping Planes (Architectural / CAD Cutaways for Rasterizer & BVH)
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ClippingPlane3D {
    /// Outward normal of the kept half-space (`dot(p, normal) + constant >= 0` is kept).
    pub normal: [f32; 3],
    pub constant: f32,
    #[serde(default = "default_true_cp")]
    pub enabled: bool,
}

fn default_true_cp() -> bool {
    true
}

impl ClippingPlane3D {
    #[inline]
    pub fn signed_distance(&self, p: Vec3) -> f32 {
        let n = Vec3::from_array(self.normal).normalize();
        n.dot(p) + self.constant
    }

    #[inline]
    pub fn clips_point(&self, p: Vec3) -> bool {
        self.enabled && self.signed_distance(p) < 0.0
    }
}

/// Returns `true` if `p` is discarded by any active clipping plane.
#[inline]
pub fn point_clipped_by_planes(p: Vec3, planes: &[ClippingPlane3D]) -> bool {
    let cap = planes.len().min(MAX_3D_CLIPPING_PLANES);
    planes[..cap].iter().any(|pl| pl.clips_point(p))
}

// ============================================================================
// True Instancing & Deterministic Procedural Scatter (`InstancedMesh`)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceTransform3D {
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub rotation_deg: [f32; 3],
    #[serde(default = "default_scale_one")]
    pub scale: [f32; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_tint: Option<[f32; 3]>,
}

fn default_scale_one() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn default_scale_range() -> [f32; 2] {
    [0.85, 1.15]
}

fn default_scatter_seed() -> u32 {
    42
}

/// Deterministic Halton quasi-random / Poisson-spaced scatter generator (trees, bolts, stars, rocks).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScatterConfig3D {
    pub count: u32,
    #[serde(default = "default_scatter_min")]
    pub bounds_min: [f32; 3],
    #[serde(default = "default_scatter_max")]
    pub bounds_max: [f32; 3],
    #[serde(default)]
    pub min_spacing: f32,
    #[serde(default = "default_scale_range")]
    pub scale_range: [f32; 2],
    #[serde(default = "default_true_cp")]
    pub random_yaw: bool,
    #[serde(default = "default_scatter_seed")]
    pub seed: u32,
}

fn default_scatter_min() -> [f32; 3] {
    [-3.0, 0.0, -3.0]
}

fn default_scatter_max() -> [f32; 3] {
    [3.0, 0.0, 3.0]
}

/// Generates deterministic well-spaced instance transforms from a `ScatterConfig3D`.
pub fn generate_scatter_instances(cfg: &ScatterConfig3D) -> Vec<InstanceTransform3D> {
    let target = (cfg.count as usize).min(MAX_3D_INSTANCES);
    if target == 0 {
        return Vec::new();
    }
    let min_v = Vec3::from_array(cfg.bounds_min);
    let max_v = Vec3::from_array(cfg.bounds_max);
    let span = max_v.sub(min_v);
    let min_dist_sq = cfg.min_spacing.max(0.0).powi(2);
    let s_lo = cfg.scale_range[0].max(0.05);
    let s_hi = cfg.scale_range[1].max(s_lo);

    let mut placed_pos: Vec<Vec3> = Vec::with_capacity(target);
    let mut out = Vec::with_capacity(target);
    let max_attempts = target.saturating_mul(6).min(MAX_3D_INSTANCES * 4);
    let seed_off = cfg.seed.wrapping_mul(17) as u32;

    for attempt in 0..max_attempts {
        if out.len() >= target {
            break;
        }
        let idx = seed_off.wrapping_add(attempt as u32).wrapping_add(1);
        let hx = halton(idx, 2);
        let hy = halton(idx, 3);
        let hz = halton(idx, 5);
        let hs = halton(idx, 7);
        let hr = halton(idx, 11);

        let pos = Vec3::new(
            min_v.x + span.x * hx,
            min_v.y + span.y * hy,
            min_v.z + span.z * hz,
        );

        if min_dist_sq > 1e-8
            && placed_pos.iter().any(|p| p.sub(pos).len_sq() < min_dist_sq)
        {
            continue;
        }
        placed_pos.push(pos);
        let sc = s_lo + (s_hi - s_lo) * hs;
        let yaw = if cfg.random_yaw { hr * 360.0 } else { 0.0 };
        out.push(InstanceTransform3D {
            position: pos.to_array(),
            rotation_deg: [0.0, yaw, 0.0],
            scale: [sc, sc, sc],
            color_tint: None,
        });
    }
    out
}

// ============================================================================
// Distance-Driven Level of Detail (`LodLevel3D`)
// ============================================================================

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct LodLevel3D {
    /// Camera distance threshold beyond which this decimation ratio activates.
    pub min_distance: f32,
    /// Target triangle ratio in `(0.05..=1.0]` applied via Garland–Heckbert QEM decimation.
    pub target_ratio: f32,
}

/// Evaluates `lod_levels` for camera-to-object distance and returns an appropriately simplified mesh.
pub fn apply_lod_if_needed(raw: RawMesh, distance: f32, lod_levels: &[LodLevel3D]) -> RawMesh {
    if lod_levels.is_empty() || raw.indices.len() < 16 {
        return raw;
    }
    let mut best_ratio: Option<f32> = None;
    let mut best_dist = -1.0_f32;
    for lvl in lod_levels {
        if distance >= lvl.min_distance && lvl.min_distance >= best_dist {
            best_dist = lvl.min_distance;
            best_ratio = Some(lvl.target_ratio.clamp(0.05, 1.0));
        }
    }
    match best_ratio {
        Some(ratio) if ratio < 0.99 => apply_mesh_ops(
            raw,
            &[MeshOp3D::Decimate {
                target_ratio: ratio,
            }],
        ),
        _ => raw,
    }
}

// ============================================================================
// Projected Decals (`Decal3D` via Sutherland–Hodgman OBB Polygon Clipping)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Decal3D {
    #[serde(default)]
    pub name: String,
    /// Target object ID to project onto (empty = project onto all meshes intersecting the decal box).
    #[serde(default)]
    pub target_object: String,
    pub position: [f32; 3],
    #[serde(default)]
    pub rotation_deg: [f32; 3],
    #[serde(default = "default_decal_size")]
    pub size: [f32; 3],
    #[serde(default)]
    pub material: Material3D,
    #[serde(default = "default_decal_bias")]
    pub depth_bias: f32,
}

fn default_decal_size() -> [f32; 3] {
    [0.6, 0.6, 0.6]
}

fn default_decal_bias() -> f32 {
    0.0025
}

#[derive(Clone, Copy)]
struct DecalVert {
    pos: Vec3,
    normal: Vec3,
}

fn clip_poly_against_axis_plane(
    poly: &[DecalVert],
    axis: usize,
    sign: f32, // +1 checks `coord <= 0.5`, -1 checks `coord >= -0.5`
) -> Vec<DecalVert> {
    if poly.is_empty() {
        return Vec::new();
    }
    let eval = |v: &DecalVert| -> f32 { 0.5 - sign * v.pos.axis(axis) };
    let mut out = Vec::with_capacity(poly.len() + 2);
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        let da = eval(&a);
        let db = eval(&b);
        let in_a = da >= 0.0;
        let in_b = db >= 0.0;
        if in_a {
            out.push(a);
        }
        if in_a != in_b {
            let denom = da - db;
            let t = if denom.abs() > 1e-7 {
                (da / denom).clamp(0.0, 1.0)
            } else {
                0.5
            };
            out.push(DecalVert {
                pos: a.pos.lerp(b.pos, t),
                normal: a.normal.lerp(b.normal, t).normalize(),
            });
        }
    }
    out
}

/// Projects a `Decal3D` onto matching `WorldMesh` targets using exact 6-plane OBB Sutherland–Hodgman clipping.
pub fn build_projected_decal_mesh(
    decal: &Decal3D,
    targets: &[WorldMesh],
    material: ResolvedMaterial3D,
) -> Option<WorldMesh> {
    let size = Vec3::new(
        decal.size[0].abs().max(0.02),
        decal.size[1].abs().max(0.02),
        decal.size[2].abs().max(0.02),
    );
    let decal_world = Mat4::from_trs(
        Vec3::from_array(decal.position),
        Vec3::from_array(decal.rotation_deg),
        size,
    );
    let decal_inv = decal_world.inverse()?;
    let bias = decal.depth_bias.clamp(0.0, 0.05);

    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let target_filter = decal.target_object.trim();

    for mesh in targets {
        if !target_filter.is_empty() && !mesh.name.eq_ignore_ascii_case(target_filter) {
            continue;
        }
        for &[i0, i1, i2] in &mesh.indices {
            let v0 = mesh.vertices[i0 as usize];
            let v1 = mesh.vertices[i1 as usize];
            let v2 = mesh.vertices[i2 as usize];

            let mut poly = vec![
                DecalVert {
                    pos: decal_inv.transform_point(v0.pos),
                    normal: v0.normal,
                },
                DecalVert {
                    pos: decal_inv.transform_point(v1.pos),
                    normal: v1.normal,
                },
                DecalVert {
                    pos: decal_inv.transform_point(v2.pos),
                    normal: v2.normal,
                },
            ];

            // Fast AABB reject in decal local [-0.5, 0.5]^3 box
            let mut mn = Vec3::splat(f32::INFINITY);
            let mut mx = Vec3::splat(f32::NEG_INFINITY);
            for dv in &poly {
                mn = mn.min(dv.pos);
                mx = mx.max(dv.pos);
            }
            if mx.x < -0.5 || mn.x > 0.5 || mx.y < -0.5 || mn.y > 0.5 || mx.z < -0.5 || mn.z > 0.5 {
                continue;
            }

            // Clip polygon against all 6 unit cube planes
            for axis in 0..3 {
                poly = clip_poly_against_axis_plane(&poly, axis, 1.0);
                poly = clip_poly_against_axis_plane(&poly, axis, -1.0);
                if poly.len() < 3 {
                    break;
                }
            }
            if poly.len() < 3 {
                continue;
            }

            let base_idx = vertices.len() as u32;
            for dv in &poly {
                let wp = decal_world.transform_point(dv.pos).add(dv.normal.scale(bias));
                let uv = Vec2::new((dv.pos.x + 0.5).clamp(0.0, 1.0), (0.5 - dv.pos.y).clamp(0.0, 1.0));
                vertices.push(Vertex3D {
                    pos: wp,
                    normal: dv.normal,
                    uv,
                });
            }
            for k in 1..(poly.len() - 1) {
                indices.push([base_idx, base_idx + k as u32, base_idx + (k + 1) as u32]);
            }
        }
    }

    if indices.is_empty() {
        return None;
    }

    Some(WorldMesh {
        name: if decal.name.trim().is_empty() {
            "decal".to_string()
        } else {
            decal.name.clone()
        },
        source_object_id: None,
        vertices,
        indices,
        material,
    })
}

// ============================================================================
// 3D Points / Particles & Fat `Line2` Curve Builders
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointShape3D {
    #[default]
    Octahedron,
    Cube,
    CrossQuad,
}

/// Builds a batched 3D point cloud / particle system mesh (Three.js `Points` equivalent).
pub fn build_points_cloud_mesh(
    positions: &[[f32; 3]],
    size: f32,
    shape: PointShape3D,
) -> RawMesh {
    let mut mesh = RawMesh::default();
    let r = size.abs().max(0.005) * 0.5;
    let count = positions.len().min(MAX_3D_POINTS);

    for &[px, py, pz] in &positions[..count] {
        let c = Vec3::new(px, py, pz);
        match shape {
            PointShape3D::Octahedron => {
                let top = c.add(Vec3::new(0.0, r, 0.0));
                let bot = c.add(Vec3::new(0.0, -r, 0.0));
                let ring = [
                    c.add(Vec3::new(r, 0.0, 0.0)),
                    c.add(Vec3::new(0.0, 0.0, r)),
                    c.add(Vec3::new(-r, 0.0, 0.0)),
                    c.add(Vec3::new(0.0, 0.0, -r)),
                ];
                for i in 0..4 {
                    let a = ring[i];
                    let b = ring[(i + 1) % 4];
                    let nt = b.sub(top).cross(a.sub(top)).normalize();
                    let v0 = mesh.push_vert(top, nt, Vec2::new(0.5, 1.0));
                    let v1 = mesh.push_vert(b, nt, Vec2::new(1.0, 0.5));
                    let v2 = mesh.push_vert(a, nt, Vec2::new(0.0, 0.5));
                    mesh.push_tri(v0, v1, v2);

                    let nb = a.sub(bot).cross(b.sub(bot)).normalize();
                    let u0 = mesh.push_vert(bot, nb, Vec2::new(0.5, 0.0));
                    let u1 = mesh.push_vert(a, nb, Vec2::new(0.0, 0.5));
                    let u2 = mesh.push_vert(b, nb, Vec2::new(1.0, 0.5));
                    mesh.push_tri(u0, u1, u2);
                }
            }
            PointShape3D::Cube => {
                let faces: [([Vec3; 4], Vec3); 6] = [
                    (
                        [
                            Vec3::new(-r, -r, r),
                            Vec3::new(r, -r, r),
                            Vec3::new(r, r, r),
                            Vec3::new(-r, r, r),
                        ],
                        Vec3::new(0.0, 0.0, 1.0),
                    ),
                    (
                        [
                            Vec3::new(r, -r, -r),
                            Vec3::new(-r, -r, -r),
                            Vec3::new(-r, r, -r),
                            Vec3::new(r, r, -r),
                        ],
                        Vec3::new(0.0, 0.0, -1.0),
                    ),
                    (
                        [
                            Vec3::new(r, -r, r),
                            Vec3::new(r, -r, -r),
                            Vec3::new(r, r, -r),
                            Vec3::new(r, r, r),
                        ],
                        Vec3::new(1.0, 0.0, 0.0),
                    ),
                    (
                        [
                            Vec3::new(-r, -r, -r),
                            Vec3::new(-r, -r, r),
                            Vec3::new(-r, r, r),
                            Vec3::new(-r, r, -r),
                        ],
                        Vec3::new(-1.0, 0.0, 0.0),
                    ),
                    (
                        [
                            Vec3::new(-r, r, r),
                            Vec3::new(r, r, r),
                            Vec3::new(r, r, -r),
                            Vec3::new(-r, r, -r),
                        ],
                        Vec3::new(0.0, 1.0, 0.0),
                    ),
                    (
                        [
                            Vec3::new(-r, -r, -r),
                            Vec3::new(r, -r, -r),
                            Vec3::new(r, -r, r),
                            Vec3::new(-r, -r, r),
                        ],
                        Vec3::new(0.0, -1.0, 0.0),
                    ),
                ];
                for (corners, n) in faces {
                    let i0 = mesh.push_vert(c.add(corners[0]), n, Vec2::new(0.0, 0.0));
                    let i1 = mesh.push_vert(c.add(corners[1]), n, Vec2::new(1.0, 0.0));
                    let i2 = mesh.push_vert(c.add(corners[2]), n, Vec2::new(1.0, 1.0));
                    let i3 = mesh.push_vert(c.add(corners[3]), n, Vec2::new(0.0, 1.0));
                    mesh.push_quad(i0, i1, i2, i3);
                }
            }
            PointShape3D::CrossQuad => {
                // Two orthogonal double-sided cards visible from every azimuth
                let cards: [([Vec3; 4], Vec3); 2] = [
                    (
                        [
                            Vec3::new(-r, -r, 0.0),
                            Vec3::new(r, -r, 0.0),
                            Vec3::new(r, r, 0.0),
                            Vec3::new(-r, r, 0.0),
                        ],
                        Vec3::new(0.0, 0.0, 1.0),
                    ),
                    (
                        [
                            Vec3::new(0.0, -r, -r),
                            Vec3::new(0.0, -r, r),
                            Vec3::new(0.0, r, r),
                            Vec3::new(0.0, r, -r),
                        ],
                        Vec3::new(1.0, 0.0, 0.0),
                    ),
                ];
                for (corners, n) in cards {
                    let i0 = mesh.push_vert(c.add(corners[0]), n, Vec2::new(0.0, 0.0));
                    let i1 = mesh.push_vert(c.add(corners[1]), n, Vec2::new(1.0, 0.0));
                    let i2 = mesh.push_vert(c.add(corners[2]), n, Vec2::new(1.0, 1.0));
                    let i3 = mesh.push_vert(c.add(corners[3]), n, Vec2::new(0.0, 1.0));
                    mesh.push_quad(i0, i1, i2, i3);
                    let j0 = mesh.push_vert(c.add(corners[0]), n.scale(-1.0), Vec2::new(0.0, 0.0));
                    let j1 = mesh.push_vert(c.add(corners[3]), n.scale(-1.0), Vec2::new(0.0, 1.0));
                    let j2 = mesh.push_vert(c.add(corners[2]), n.scale(-1.0), Vec2::new(1.0, 1.0));
                    let j3 = mesh.push_vert(c.add(corners[1]), n.scale(-1.0), Vec2::new(1.0, 0.0));
                    mesh.push_quad(j0, j1, j2, j3);
                }
            }
        }
    }
    mesh
}

/// Builds a Three.js `Line2` / Fat 3D Curve mesh with optional Catmull-Rom smoothing,
/// parallel-transport miter framing, and crisp end caps.
pub fn build_fat_line2_mesh(
    points: &[[f32; 3]],
    width: f32,
    closed: bool,
    smooth_catmull_rom: bool,
    subdivisions: u16,
) -> RawMesh {
    if points.len() < 2 {
        return RawMesh::default();
    }
    let samples = if smooth_catmull_rom && points.len() >= 3 {
        let count = usize::from(subdivisions.clamp(8, 256));
        (0..=count)
            .map(|i| {
                let u = i as f32 / count as f32;
                eval_catmull_rom_3d(points, u, closed)
            })
            .collect::<Vec<_>>()
    } else {
        let mut pts: Vec<Vec3> = points.iter().copied().map(Vec3::from_array).collect();
        if closed && pts.len() >= 3 {
            pts.push(pts[0]);
        }
        pts
    };

    let n_pts = samples.len();
    if n_pts < 2 {
        return RawMesh::default();
    }

    let r = (width.abs().max(0.004)) * 0.5;
    let sides = 6usize; // Hexagonal fat-line cross-section: crisp from every camera angle, ultra-low poly
    let mut mesh = RawMesh::default();

    let mut tangents = Vec::with_capacity(n_pts);
    for i in 0..n_pts {
        let prev = if i == 0 {
            if closed { samples[n_pts - 2] } else { samples[0] }
        } else {
            samples[i - 1]
        };
        let next = if i + 1 == n_pts {
            if closed { samples[1] } else { samples[n_pts - 1] }
        } else {
            samples[i + 1]
        };
        tangents.push(next.sub(prev).normalize());
    }

    let t0 = tangents[0];
    let ref_up = if t0.y.abs() < 0.9 {
        Vec3::UP
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let mut normal = t0.cross(ref_up).normalize();
    let mut binormal = t0.cross(normal).normalize();

    for i in 0..n_pts {
        if i > 0 {
            let t_prev = tangents[i - 1];
            let t_curr = tangents[i];
            let axis = t_prev.cross(t_curr);
            let axis_len = axis.length();
            if axis_len > 1e-5 {
                let k = axis.scale(1.0 / axis_len);
                let angle = t_prev.dot(t_curr).clamp(-1.0, 1.0).acos();
                normal = rotate_around_axis(normal, k, angle).normalize();
                binormal = t_curr.cross(normal).normalize();
            }
        }
        let u = i as f32 / (n_pts - 1).max(1) as f32;
        let center = samples[i];
        for j in 0..=sides {
            let v = j as f32 / sides as f32;
            let (s, c) = (v * TAU).sin_cos();
            let rad_dir = normal.scale(c).add(binormal.scale(s)).normalize();
            mesh.push_vert(center.add(rad_dir.scale(r)), rad_dir, Vec2::new(u, v));
        }
    }

    let stride = (sides + 1) as u32;
    for i in 0..(n_pts - 1) as u32 {
        for j in 0..sides as u32 {
            let a = i * stride + j;
            mesh.push_quad(a, a + 1, a + stride + 1, a + stride);
        }
    }

    if !closed {
        // Start cap
        let sc = mesh.push_vert(samples[0], tangents[0].scale(-1.0), Vec2::new(0.5, 0.5));
        for j in 0..sides as u32 {
            mesh.push_tri(sc, j + 1, j);
        }
        // End cap
        let last_ring = (n_pts - 1) as u32 * stride;
        let ec = mesh.push_vert(samples[n_pts - 1], tangents[n_pts - 1], Vec2::new(0.5, 0.5));
        for j in 0..sides as u32 {
            mesh.push_tri(ec, last_ring + j, last_ring + j + 1);
        }
    }

    mesh
}

// ============================================================================
// Three.js Geometry Parity: `TorusKnot` & `Heightfield` Terrain
// ============================================================================

/// Exact Three.js `TorusKnotGeometry` Frenet-frame procedural torus knot `(p, q)`.
pub fn build_torus_knot_mesh(
    radius: f32,
    tube: f32,
    p: u16,
    q: u16,
    tubular_segments: u16,
    radial_segments: u16,
) -> RawMesh {
    let rad = radius.abs().max(0.05);
    let tube_r = tube.abs().max(0.01);
    let pf = f32::from(p.clamp(1, 12));
    let qf = f32::from(q.clamp(1, 12));
    let t_seg = usize::from(tubular_segments.clamp(16, 256));
    let r_seg = usize::from(radial_segments.clamp(6, 48));

    let eval_curve = |u: f32| -> Vec3 {
        let qu_over_p = (qf / pf) * u;
        let cs = qu_over_p.cos();
        let rr = rad * (2.0 + cs) * 0.5;
        Vec3::new(rr * u.cos(), rad * qu_over_p.sin() * 0.5, rr * u.sin())
    };

    let mut mesh = RawMesh::default();
    for i in 0..=t_seg {
        let u_frac = i as f32 / t_seg as f32;
        let u = u_frac * TAU * pf;
        let p0 = eval_curve(u);
        let p1 = eval_curve(u + 0.01);
        let tangent = p1.sub(p0).normalize();
        let mut nrm = p0.add(p1).normalize();
        let binorm = tangent.cross(nrm).normalize();
        nrm = binorm.cross(tangent).normalize();

        for j in 0..=r_seg {
            let v_frac = j as f32 / r_seg as f32;
            let (sv, cv) = (v_frac * TAU).sin_cos();
            let dir = nrm.scale(cv).add(binorm.scale(sv)).normalize();
            let pos = p0.add(dir.scale(tube_r));
            mesh.push_vert(pos, dir, Vec2::new(u_frac * pf * 2.0, v_frac));
        }
    }

    let stride = (r_seg + 1) as u32;
    for i in 0..t_seg as u32 {
        for j in 0..r_seg as u32 {
            let a = i * stride + j;
            mesh.push_quad(a, a + stride, a + stride + 1, a + 1);
        }
    }
    mesh
}

/// Builds a Three.js terrain `Heightfield` mesh from explicit `heights` or multi-octave FBM noise.
#[allow(clippy::too_many_arguments)]
pub fn build_heightfield_mesh(
    width: f32,
    depth: f32,
    subdivisions_x: u16,
    subdivisions_z: u16,
    height_scale: f32,
    noise_freq: f32,
    octaves: u8,
    seed: u32,
    heights: Option<&[f32]>,
) -> RawMesh {
    let w = width.abs().max(0.1);
    let d = depth.abs().max(0.1);
    let sx = usize::from(subdivisions_x.clamp(2, 128));
    let sz = usize::from(subdivisions_z.clamp(2, 128));
    let freq = noise_freq.abs().max(0.05);
    let oct = octaves.clamp(1, 6);
    let seed_u64 = u64::from(seed);

    let mut mesh = RawMesh::default();
    let expected = (sx + 1) * (sz + 1);
    let use_explicit = heights.is_some_and(|h| h.len() >= expected);

    for z in 0..=sz {
        let fv = z as f32 / sz as f32;
        let pz = (fv - 0.5) * d;
        for x in 0..=sx {
            let fu = x as f32 / sx as f32;
            let px = (fu - 0.5) * w;
            let py = if use_explicit {
                heights.map(|h| h[z * (sx + 1) + x]).unwrap_or(0.0) * height_scale
            } else {
                let mut acc = 0.0_f32;
                let mut amp = 0.5_f32;
                let mut f_mul = f64::from(freq);
                let mut amp_sum = 0.0_f32;
                for o in 0..oct {
                    acc += fbm_3d(
                        seed_u64.wrapping_add(u64::from(o) * 31),
                        f64::from(px) * f_mul,
                        f64::from(pz) * f_mul,
                        0.0,
                    ) * amp;
                    amp_sum += amp;
                    amp *= 0.5;
                    f_mul *= 2.02;
                }
                let n = if amp_sum > 1e-6 { acc / amp_sum } else { 0.5 };
                (n - 0.5) * 2.0 * height_scale
            };
            mesh.push_vert(Vec3::new(px, py, pz), Vec3::UP, Vec2::new(fu, fv));
        }
    }

    let stride = (sx + 1) as u32;
    for z in 0..sz as u32 {
        for x in 0..sx as u32 {
            let a = z * stride + x;
            mesh.push_quad(a, a + stride, a + stride + 1, a + 1);
        }
    }
    mesh.recompute_smooth_normals();
    mesh
}
