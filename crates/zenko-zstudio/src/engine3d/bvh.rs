//! Compact Flat SAH-BVH (Surface Area Heuristic Bounding Volume Hierarchy) Acceleration
//! Structure & Pure-Rust Raytracing Kernel (zero external crates, zero per-ray heap allocs).
//!
//! Powers:
//! - Exact signed-distance queries (`MeshBvh::signed_distance`) for hard-surface `BooleanCsg`
//! - Raytraced soft area shadows for ALL lights (Directional, Point, Spot)
//! - Raytraced Ambient Occlusion (RTAO) via Frisvad ONB + Halton cosine hemisphere
//! - True mirror/glossy reflections & Snell glass refraction with Beer-Lambert absorption
//! - Optional 2-bounce Monte Carlo `PathTrace` GI mode

use super::constants::{BVH_LEAF_MAX_TRIS, BVH_SAH_BINS, RAY_EPSILON};
use super::geometry::RawMesh;
use super::math::{Vec2, Vec3, build_onb, halton, hash_pixel_seed};
use super::scene_extras::{ClippingPlane3D, point_clipped_by_planes};
use super::uv_unwrap::compute_mikktspace_tangents;
use super::WorldMesh;
use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy)]
struct BvhNode {
    aabb_min: Vec3,
    aabb_max: Vec3,
    /// If `tri_count > 0`, index into `tris`; else index of left child (`right = left + 1`).
    left_or_first: u32,
    tri_count: u32,
}

const BVH_FLAG_DOUBLE_SIDED: u32 = 1;
const BVH_FLAG_OPAQUE_SHADOW: u32 = 2;

/// Compact 40-byte hot geometry triangle for L1/L2-cache-optimal SAH-BVH traversal
/// (4.1× smaller than interleaved shading attributes; cold shading data lives in `shade` SoA array).
#[derive(Debug, Clone, Copy)]
struct BvhGeomTri {
    v0: Vec3,
    e1: Vec3,
    e2: Vec3,
    flags: u32,
}

/// Cold shading attributes for `SceneBvh` (only read once per winning ray hit).
#[derive(Debug, Clone, Copy)]
struct BvhShadeTri {
    n0: Vec3,
    n1: Vec3,
    n2: Vec3,
    t0: [f32; 4],
    t1: [f32; 4],
    t2: [f32; 4],
    uv0: Vec2,
    uv1: Vec2,
    uv2: Vec2,
    mesh_idx: u32,
    shadow_tint: Vec3,
}

/// Cold shading attributes for `MeshBvh` (only read once per winning closest hit / closest point).
#[derive(Debug, Clone, Copy)]
struct MeshShadeTri {
    n0: Vec3,
    n1: Vec3,
    n2: Vec3,
    uv0: Vec2,
    uv1: Vec2,
    uv2: Vec2,
    tri_idx: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct RayHit {
    pub t: f32,
    pub mesh_idx: usize,
    pub world_pos: Vec3,
    pub world_normal: Vec3,
    pub tangent: [f32; 4],
    pub uv: Vec2,
    pub front_facing: bool,
}

#[derive(Clone, Copy)]
struct TriBounds {
    bmin: Vec3,
    bmax: Vec3,
    centroid: Vec3,
}

impl BvhGeomTri {
    fn bounds(&self) -> TriBounds {
        let v1 = self.v0.add(self.e1);
        let v2 = self.v0.add(self.e2);
        let bmin = self.v0.min(v1).min(v2);
        let bmax = self.v0.max(v1).max(v2);
        TriBounds {
            bmin,
            bmax,
            centroid: self.v0.add(v1).add(v2).scale(1.0 / 3.0),
        }
    }
}

#[inline]
fn aabb_surface_area(bmin: Vec3, bmax: Vec3) -> f32 {
    let e = bmax.sub(bmin).max(Vec3::ZERO);
    2.0 * (e.x * e.y + e.y * e.z + e.z * e.x)
}

#[inline(always)]
fn fmin_fast(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}

#[inline(always)]
fn fmax_fast(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

#[inline(always)]
fn ray_aabb_hit(origin: Vec3, inv_dir: Vec3, bmin: Vec3, bmax: Vec3, t_min: f32, t_max: f32) -> f32 {
    let tx1 = (bmin.x - origin.x) * inv_dir.x;
    let tx2 = (bmax.x - origin.x) * inv_dir.x;
    let mut tmin = fmax_fast(fmin_fast(tx1, tx2), t_min);
    let mut tmax = fmin_fast(fmax_fast(tx1, tx2), t_max);

    let ty1 = (bmin.y - origin.y) * inv_dir.y;
    let ty2 = (bmax.y - origin.y) * inv_dir.y;
    tmin = fmax_fast(tmin, fmin_fast(ty1, ty2));
    tmax = fmin_fast(tmax, fmax_fast(ty1, ty2));

    let tz1 = (bmin.z - origin.z) * inv_dir.z;
    let tz2 = (bmax.z - origin.z) * inv_dir.z;
    tmin = fmax_fast(tmin, fmin_fast(tz1, tz2));
    tmax = fmin_fast(tmax, fmax_fast(tz1, tz2));

    if tmax >= tmin { tmin } else { f32::INFINITY }
}

/// Möller–Trumbore ray-triangle intersection over 40-byte `BvhGeomTri` returning `(t, u, v, front_facing)`.
#[inline(always)]
fn ray_tri_hit<const FORCE_DOUBLE_SIDED: bool>(
    tri: &BvhGeomTri,
    origin: Vec3,
    dir: Vec3,
    t_min: f32,
    t_max: f32,
) -> Option<(f32, f32, f32, bool)> {
    let h = dir.cross(tri.e2);
    let det = tri.e1.dot(h);
    if det.abs() < 1e-7 {
        return None;
    }
    let front_facing = det > 0.0;
    if !FORCE_DOUBLE_SIDED && !front_facing && (tri.flags & BVH_FLAG_DOUBLE_SIDED) == 0 {
        return None;
    }
    let inv_det = 1.0 / det;
    let s = origin.sub(tri.v0);
    let u = inv_det * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = s.cross(tri.e1);
    let v = inv_det * dir.dot(q);
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let t = inv_det * tri.e2.dot(q);
    if t >= t_min && t <= t_max {
        Some((t, u, v, front_facing))
    } else {
        None
    }
}

fn build_flat_sah_bvh_soa<S>(
    mut geom: Vec<BvhGeomTri>,
    mut shade: Vec<S>,
) -> (Vec<BvhNode>, Vec<BvhGeomTri>, Vec<S>) {
    if geom.is_empty() {
        return (Vec::new(), geom, shade);
    }
    let mut bounds: Vec<TriBounds> = geom.iter().map(BvhGeomTri::bounds).collect();
    let mut nodes = Vec::with_capacity(geom.len() * 2);
    nodes.push(BvhNode {
        aabb_min: Vec3::ZERO,
        aabb_max: Vec3::ZERO,
        left_or_first: 0,
        tri_count: geom.len() as u32,
    });
    subdivide_node_soa(0, &mut nodes, &mut geom, &mut shade, &mut bounds);
    (nodes, geom, shade)
}

fn subdivide_node_soa<S>(
    node_idx: usize,
    nodes: &mut Vec<BvhNode>,
    geom: &mut [BvhGeomTri],
    shade: &mut [S],
    bounds: &mut [TriBounds],
) {
    let first = nodes[node_idx].left_or_first as usize;
    let count = nodes[node_idx].tri_count as usize;
    let end = first + count;

    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    let mut cmin = Vec3::splat(f32::INFINITY);
    let mut cmax = Vec3::splat(f32::NEG_INFINITY);
    for b in &bounds[first..end] {
        bmin = bmin.min(b.bmin);
        bmax = bmax.max(b.bmax);
        cmin = cmin.min(b.centroid);
        cmax = cmax.max(b.centroid);
    }
    nodes[node_idx].aabb_min = bmin;
    nodes[node_idx].aabb_max = bmax;

    if count <= BVH_LEAF_MAX_TRIS {
        return;
    }

    // Choose split via 8-bin Surface Area Heuristic across all 3 axes
    let parent_area = aabb_surface_area(bmin, bmax).max(1e-6);
    let leaf_cost = count as f32;
    let mut best_cost = f32::INFINITY;
    let mut best_axis = 0usize;
    let mut best_split = 0.0_f32;

    for axis in 0..3 {
        let lo = cmin.axis(axis);
        let hi = cmax.axis(axis);
        let span = hi - lo;
        if span < 1e-5 {
            continue;
        }
        let mut bin_min = [Vec3::splat(f32::INFINITY); BVH_SAH_BINS];
        let mut bin_max = [Vec3::splat(f32::NEG_INFINITY); BVH_SAH_BINS];
        let mut bin_cnt = [0u32; BVH_SAH_BINS];
        let scale = (BVH_SAH_BINS as f32) / span;

        for b in &bounds[first..end] {
            let bi = (((b.centroid.axis(axis) - lo) * scale) as usize).min(BVH_SAH_BINS - 1);
            bin_cnt[bi] += 1;
            bin_min[bi] = bin_min[bi].min(b.bmin);
            bin_max[bi] = bin_max[bi].max(b.bmax);
        }

        // Prefix/suffix sweeps for O(BVH_SAH_BINS) SAH evaluation
        let mut left_area = [0.0_f32; BVH_SAH_BINS - 1];
        let mut left_cnt = [0u32; BVH_SAH_BINS - 1];
        let mut cur_min = Vec3::splat(f32::INFINITY);
        let mut cur_max = Vec3::splat(f32::NEG_INFINITY);
        let mut cur_c = 0u32;
        for i in 0..(BVH_SAH_BINS - 1) {
            cur_c += bin_cnt[i];
            if bin_cnt[i] > 0 {
                cur_min = cur_min.min(bin_min[i]);
                cur_max = cur_max.max(bin_max[i]);
            }
            left_cnt[i] = cur_c;
            left_area[i] = if cur_c > 0 {
                aabb_surface_area(cur_min, cur_max)
            } else {
                0.0
            };
        }

        cur_min = Vec3::splat(f32::INFINITY);
        cur_max = Vec3::splat(f32::NEG_INFINITY);
        cur_c = 0;
        for i in (1..BVH_SAH_BINS).rev() {
            cur_c += bin_cnt[i];
            if bin_cnt[i] > 0 {
                cur_min = cur_min.min(bin_min[i]);
                cur_max = cur_max.max(bin_max[i]);
            }
            let lc = left_cnt[i - 1];
            if lc == 0 || cur_c == 0 {
                continue;
            }
            let ra = aabb_surface_area(cur_min, cur_max);
            let cost = 0.5 + (left_area[i - 1] * (lc as f32) + ra * (cur_c as f32)) / parent_area;
            if cost < best_cost {
                best_cost = cost;
                best_axis = axis;
                best_split = lo + (i as f32) * (span / (BVH_SAH_BINS as f32));
            }
        }
    }

    if best_cost >= leaf_cost {
        return;
    }

    // In-place partition of `geom[first..end]`, `shade[first..end]`, & `bounds[first..end]`
    let mut i = first;
    let mut j = end;
    while i < j {
        if bounds[i].centroid.axis(best_axis) < best_split {
            i += 1;
        } else {
            j -= 1;
            geom.swap(i, j);
            shade.swap(i, j);
            bounds.swap(i, j);
        }
    }
    let left_count = i - first;
    if left_count == 0 || left_count == count {
        return;
    }

    let left_idx = nodes.len();
    let right_idx = left_idx + 1;
    nodes.push(BvhNode {
        aabb_min: Vec3::ZERO,
        aabb_max: Vec3::ZERO,
        left_or_first: first as u32,
        tri_count: left_count as u32,
    });
    nodes.push(BvhNode {
        aabb_min: Vec3::ZERO,
        aabb_max: Vec3::ZERO,
        left_or_first: i as u32,
        tri_count: (count - left_count) as u32,
    });
    nodes[node_idx].left_or_first = left_idx as u32;
    nodes[node_idx].tri_count = 0;

    subdivide_node_soa(left_idx, nodes, geom, shade, bounds);
    subdivide_node_soa(right_idx, nodes, geom, shade, bounds);
}

// ============================================================================
// SceneBvh (Multi-Mesh World Raytracing Acceleration Structure)
// ============================================================================

pub struct SceneBvh {
    nodes: Vec<BvhNode>,
    geom: Vec<BvhGeomTri>,
    shade: Vec<BvhShadeTri>,
    clipping_planes: Vec<ClippingPlane3D>,
}

impl SceneBvh {
    pub fn build(meshes: &[WorldMesh]) -> Self {
        Self::build_with_clipping(meshes, &[])
    }

    pub fn build_with_clipping(meshes: &[WorldMesh], clipping_planes: &[ClippingPlane3D]) -> Self {
        let total: usize = meshes.iter().map(|m| m.indices.len()).sum();
        let mut geom = Vec::with_capacity(total);
        let mut shade = Vec::with_capacity(total);
        for (mi, mesh) in meshes.iter().enumerate() {
            // Shadow catchers never cast shadows or participate in reflection bounce rays
            if mesh.material.shadow_catcher {
                continue;
            }
            let casts_shadow = mesh.material.opacity > 0.08;
            let flags = (if mesh.material.double_sided {
                BVH_FLAG_DOUBLE_SIDED
            } else {
                0
            }) | (if casts_shadow {
                BVH_FLAG_OPAQUE_SHADOW
            } else {
                0
            });
            let shadow_tint = if mesh.material.transmission > 0.05 {
                let tint = mesh
                    .material
                    .attenuation_color
                    .lerp(mesh.material.base_color, 0.35);
                tint.scale((mesh.material.transmission * 0.85).clamp(0.0, 0.92))
            } else if mesh.material.opacity < 0.95 {
                Vec3::splat((1.0 - mesh.material.opacity).clamp(0.0, 0.95))
            } else {
                Vec3::ZERO
            };
            let tangents = compute_mikktspace_tangents(&mesh.vertices, &mesh.indices);
            for &[i0, i1, i2] in &mesh.indices {
                let v0 = mesh.vertices[i0 as usize];
                let v1 = mesh.vertices[i1 as usize];
                let v2 = mesh.vertices[i2 as usize];
                let t0 = tangents.get(i0 as usize).copied().unwrap_or([1.0, 0.0, 0.0, 1.0]);
                let t1 = tangents.get(i1 as usize).copied().unwrap_or([1.0, 0.0, 0.0, 1.0]);
                let t2 = tangents.get(i2 as usize).copied().unwrap_or([1.0, 0.0, 0.0, 1.0]);
                let e1 = v1.pos.sub(v0.pos);
                let e2 = v2.pos.sub(v0.pos);
                let face_n = e1.cross(e2).normalize();
                geom.push(BvhGeomTri {
                    v0: v0.pos,
                    e1,
                    e2,
                    flags,
                });
                shade.push(BvhShadeTri {
                    n0: if mesh.material.flat_shading { face_n } else { v0.normal },
                    n1: if mesh.material.flat_shading { face_n } else { v1.normal },
                    n2: if mesh.material.flat_shading { face_n } else { v2.normal },
                    t0,
                    t1,
                    t2,
                    uv0: v0.uv,
                    uv1: v1.uv,
                    uv2: v2.uv,
                    mesh_idx: mi as u32,
                    shadow_tint,
                });
            }
        }
        let (nodes, geom, shade) = build_flat_sah_bvh_soa(geom, shade);
        Self {
            nodes,
            geom,
            shade,
            clipping_planes: clipping_planes.to_vec(),
        }
    }

    /// Returns `true` as soon as ANY shadow-casting triangle blocks `(origin, dir)` in `[t_min, t_max]`.
    pub fn intersect_any_shadow(&self, origin: Vec3, dir: Vec3, t_min: f32, t_max: f32) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv_dir = safe_inv_dir(dir);
        let root = &self.nodes[0];
        if ray_aabb_hit(origin, inv_dir, root.aabb_min, root.aabb_max, t_min, t_max).is_infinite() {
            return false;
        }
        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = 0;
        sp += 1;

        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            if node.tri_count > 0 {
                let first = node.left_or_first as usize;
                let end = first + node.tri_count as usize;
                for tri in &self.geom[first..end] {
                    if (tri.flags & BVH_FLAG_OPAQUE_SHADOW) == 0 {
                        continue;
                    }
                    // Shadow rays test double-sided so closed thin geometry never leaks light
                    if let Some((t, _, _, _)) = ray_tri_hit::<true>(tri, origin, dir, t_min, t_max)
                        && (self.clipping_planes.is_empty()
                            || !point_clipped_by_planes(
                                origin.add(dir.scale(t)),
                                &self.clipping_planes,
                            ))
                    {
                        return true;
                    }
                }
            } else {
                let l_idx = node.left_or_first as usize;
                let r_idx = l_idx + 1;
                let dl = ray_aabb_hit(
                    origin,
                    inv_dir,
                    self.nodes[l_idx].aabb_min,
                    self.nodes[l_idx].aabb_max,
                    t_min,
                    t_max,
                );
                let dr = ray_aabb_hit(
                    origin,
                    inv_dir,
                    self.nodes[r_idx].aabb_min,
                    self.nodes[r_idx].aabb_max,
                    t_min,
                    t_max,
                );
                let hl = dl <= t_max;
                let hr = dr <= t_max;
                if hl && hr {
                    if sp + 2 <= stack.len() {
                        if dl <= dr {
                            stack[sp] = r_idx as u32;
                            stack[sp + 1] = l_idx as u32;
                        } else {
                            stack[sp] = l_idx as u32;
                            stack[sp + 1] = r_idx as u32;
                        }
                        sp += 2;
                    }
                } else if hl {
                    if sp < stack.len() {
                        stack[sp] = l_idx as u32;
                        sp += 1;
                    }
                } else if hr && sp < stack.len() {
                    stack[sp] = r_idx as u32;
                    sp += 1;
                }
            }
        }
        false
    }

    /// Traces closest intersection along `(origin, dir)` in `[t_min, t_max]` with front-to-back ordering.
    pub fn intersect_closest(&self, origin: Vec3, dir: Vec3, t_min: f32, t_max: f32) -> Option<RayHit> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv_dir = safe_inv_dir(dir);
        let root = &self.nodes[0];
        if ray_aabb_hit(origin, inv_dir, root.aabb_min, root.aabb_max, t_min, t_max) >= t_max {
            return None;
        }
        let mut best_t = t_max;
        let mut best: Option<(usize, f32, f32, bool)> = None;
        let mut stack = [(0u32, 0.0_f32); 64];
        let mut sp = 0usize;
        stack[sp] = (0, t_min);
        sp += 1;

        while sp > 0 {
            sp -= 1;
            let (node_idx, node_t) = stack[sp];
            if node_t >= best_t {
                continue;
            }
            let node = &self.nodes[node_idx as usize];
            if node.tri_count > 0 {
                let first = node.left_or_first as usize;
                let end = first + node.tri_count as usize;
                for (offset, tri) in self.geom[first..end].iter().enumerate() {
                    if let Some((t, u, v, front)) = ray_tri_hit::<false>(tri, origin, dir, t_min, best_t)
                        && (self.clipping_planes.is_empty()
                            || !point_clipped_by_planes(
                                origin.add(dir.scale(t)),
                                &self.clipping_planes,
                            ))
                    {
                        best_t = t;
                        best = Some((first + offset, u, v, front));
                    }
                }
            } else {
                let l_idx = node.left_or_first as usize;
                let r_idx = l_idx + 1;
                let dl = ray_aabb_hit(
                    origin,
                    inv_dir,
                    self.nodes[l_idx].aabb_min,
                    self.nodes[l_idx].aabb_max,
                    t_min,
                    best_t,
                );
                let dr = ray_aabb_hit(
                    origin,
                    inv_dir,
                    self.nodes[r_idx].aabb_min,
                    self.nodes[r_idx].aabb_max,
                    t_min,
                    best_t,
                );
                // Push farther child first so nearer child pops first
                if dl <= dr {
                    if dr < best_t && sp < stack.len() {
                        stack[sp] = (r_idx as u32, dr);
                        sp += 1;
                    }
                    if dl < best_t && sp < stack.len() {
                        stack[sp] = (l_idx as u32, dl);
                        sp += 1;
                    }
                } else {
                    if dl < best_t && sp < stack.len() {
                        stack[sp] = (l_idx as u32, dl);
                        sp += 1;
                    }
                    if dr < best_t && sp < stack.len() {
                        stack[sp] = (r_idx as u32, dr);
                        sp += 1;
                    }
                }
            }
        }

        let (tri_idx, u, v, front_facing) = best?;
        let tri = &self.shade[tri_idx];
        let w = 1.0 - u - v;
        let world_pos = origin.add(dir.scale(best_t));
        let mut world_normal = tri
            .n0
            .scale(w)
            .add(tri.n1.scale(u))
            .add(tri.n2.scale(v))
            .normalize();
        if !front_facing {
            world_normal = world_normal.scale(-1.0);
        }
        let uv = Vec2::new(
            tri.uv0.x * w + tri.uv1.x * u + tri.uv2.x * v,
            tri.uv0.y * w + tri.uv1.y * u + tri.uv2.y * v,
        );
        let tan_v = Vec3::new(
            tri.t0[0] * w + tri.t1[0] * u + tri.t2[0] * v,
            tri.t0[1] * w + tri.t1[1] * u + tri.t2[1] * v,
            tri.t0[2] * w + tri.t1[2] * u + tri.t2[2] * v,
        );
        let tan_ortho = tan_v.sub(world_normal.scale(world_normal.dot(tan_v)));
        let tangent = if tan_ortho.len_sq() > 1e-6 {
            let tn = tan_ortho.normalize();
            [tn.x, tn.y, tn.z, if tri.t0[3] < 0.0 { -1.0 } else { 1.0 }]
        } else {
            let (t_fb, _) = build_onb(world_normal);
            [t_fb.x, t_fb.y, t_fb.z, 1.0]
        };
        Some(RayHit {
            t: best_t,
            mesh_idx: tri.mesh_idx as usize,
            world_pos,
            world_normal,
            tangent,
            uv,
            front_facing,
        })
    }

    /// Evaluates RGB shadow transmittance (`Vec3::ONE` = unoccluded, `Vec3::ZERO` = opaque shadow,
    /// tinted RGB = light filtered through transmissive glass/crystal!).
    pub fn trace_shadow_transmittance(
        &self,
        origin: Vec3,
        dir: Vec3,
        t_min: f32,
        t_max: f32,
    ) -> Vec3 {
        if self.nodes.is_empty() {
            return Vec3::ONE;
        }
        let inv_dir = safe_inv_dir(dir);
        let root = &self.nodes[0];
        if ray_aabb_hit(origin, inv_dir, root.aabb_min, root.aabb_max, t_min, t_max).is_infinite() {
            return Vec3::ONE;
        }
        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = 0;
        sp += 1;
        let mut trans = Vec3::ONE;

        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            if node.tri_count > 0 {
                let first = node.left_or_first as usize;
                let end = first + node.tri_count as usize;
                for (offset, tri) in self.geom[first..end].iter().enumerate() {
                    if (tri.flags & BVH_FLAG_OPAQUE_SHADOW) == 0 {
                        continue;
                    }
                    if let Some((t, _, _, _)) = ray_tri_hit::<true>(tri, origin, dir, t_min, t_max)
                        && (self.clipping_planes.is_empty()
                            || !point_clipped_by_planes(
                                origin.add(dir.scale(t)),
                                &self.clipping_planes,
                            ))
                    {
                        let shadow_tint = self.shade[first + offset].shadow_tint;
                        if shadow_tint.len_sq() < 1e-6 {
                            return Vec3::ZERO;
                        }
                        trans = trans.mul(shadow_tint);
                        if trans.len_sq() < 1e-4 {
                            return Vec3::ZERO;
                        }
                    }
                }
            } else {
                let l_idx = node.left_or_first as usize;
                let r_idx = l_idx + 1;
                let dl = ray_aabb_hit(
                    origin,
                    inv_dir,
                    self.nodes[l_idx].aabb_min,
                    self.nodes[l_idx].aabb_max,
                    t_min,
                    t_max,
                );
                let dr = ray_aabb_hit(
                    origin,
                    inv_dir,
                    self.nodes[r_idx].aabb_min,
                    self.nodes[r_idx].aabb_max,
                    t_min,
                    t_max,
                );
                let hl = dl <= t_max;
                let hr = dr <= t_max;
                if hl && hr {
                    if sp + 2 <= stack.len() {
                        if dl <= dr {
                            stack[sp] = r_idx as u32;
                            stack[sp + 1] = l_idx as u32;
                        } else {
                            stack[sp] = l_idx as u32;
                            stack[sp + 1] = r_idx as u32;
                        }
                        sp += 2;
                    }
                } else if hl {
                    if sp < stack.len() {
                        stack[sp] = l_idx as u32;
                        sp += 1;
                    }
                } else if hr && sp < stack.len() {
                    stack[sp] = r_idx as u32;
                    sp += 1;
                }
            }
        }
        trans
    }

    /// Evaluates colored soft area shadow transmittance (`Vec3` in `[0, 1]^3`) for Directional, Point, or Spot lights.
    #[allow(clippy::too_many_arguments)]
    pub fn trace_soft_shadow_rgb(
        &self,
        origin: Vec3,
        normal: Vec3,
        dir_to_light: Vec3,
        max_dist: f32,
        light_angular_radius: f32,
        samples: u8,
        px: u32,
        py: u32,
    ) -> Vec3 {
        let count = samples.clamp(1, 8);
        let bias_origin = origin.add(normal.scale(RAY_EPSILON * 8.0));
        if count == 1 || light_angular_radius <= 1e-4 {
            return self.trace_shadow_transmittance(bias_origin, dir_to_light, RAY_EPSILON, max_dist);
        }

        let (t_ax, b_ax) = build_onb(dir_to_light);
        let seed = hash_pixel_seed(px, py, 0x5A17);
        let rot = ((seed & 0xFFFF) as f32 / 65536.0) * TAU;
        let mut lit = Vec3::ZERO;
        for s in 0..count {
            let r = halton(u32::from(s) + 1, 2).sqrt() * light_angular_radius;
            let theta = halton(u32::from(s) + 1, 3) * TAU + rot;
            let (st, ct) = theta.sin_cos();
            let jittered = dir_to_light
                .add(t_ax.scale(r * ct))
                .add(b_ax.scale(r * st))
                .normalize();
            lit = lit.add(self.trace_shadow_transmittance(
                bias_origin,
                jittered,
                RAY_EPSILON,
                max_dist,
            ));
        }
        lit.scale(1.0 / f32::from(count))
    }

    /// Evaluates cosine-weighted Raytraced Ambient Occlusion (`1.0` = open, `0.0` = occluded).
    pub fn trace_rtao(
        &self,
        origin: Vec3,
        normal: Vec3,
        radius: f32,
        samples: u8,
        px: u32,
        py: u32,
    ) -> f32 {
        let count = samples.clamp(1, 16);
        let bias_origin = origin.add(normal.scale(RAY_EPSILON * 8.0));
        let (t_ax, b_ax) = build_onb(normal);
        let seed = hash_pixel_seed(px, py, 0xA0B1);
        let rot = ((seed & 0xFFFF) as f32 / 65536.0) * TAU;
        let mut open = 0.0_f32;
        for s in 0..count {
            let u1 = halton(u32::from(s) + 1, 2);
            let u2 = halton(u32::from(s) + 1, 3);
            let r = u1.sqrt();
            let phi = u2 * TAU + rot;
            let (sp, cp) = phi.sin_cos();
            let z = (1.0 - u1).max(0.0).sqrt();
            let dir = t_ax
                .scale(r * cp)
                .add(b_ax.scale(r * sp))
                .add(normal.scale(z))
                .normalize();
            if !self.intersect_any_shadow(bias_origin, dir, RAY_EPSILON, radius) {
                open += 1.0;
            }
        }
        open / f32::from(count)
    }
}

// ============================================================================
// MeshBvh (Single-Mesh Exact Signed Distance, Raycasting & Closest-Point Queries)
// ============================================================================

/// Closest ray-triangle intersection returned by `MeshBvh::intersect_ray_closest`.
#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
pub struct MeshRayHit {
    pub t: f32,
    pub tri_idx: usize,
    pub pos: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
    pub front_facing: bool,
}

pub struct MeshBvh {
    nodes: Vec<BvhNode>,
    geom: Vec<BvhGeomTri>,
    shade: Vec<MeshShadeTri>,
}

impl MeshBvh {
    pub fn from_raw_mesh(mesh: &RawMesh) -> Self {
        let mut geom = Vec::with_capacity(mesh.indices.len());
        let mut shade = Vec::with_capacity(mesh.indices.len());
        for (ti, &[i0, i1, i2]) in mesh.indices.iter().enumerate() {
            let (Some(&v0), Some(&v1), Some(&v2)) = (
                mesh.vertices.get(i0 as usize),
                mesh.vertices.get(i1 as usize),
                mesh.vertices.get(i2 as usize),
            ) else {
                continue;
            };
            let e1 = v1.pos.sub(v0.pos);
            let e2 = v2.pos.sub(v0.pos);
            let fnrm = e1.cross(e2).normalize();
            let n0 = if v0.normal.len_sq() > 1e-6 { v0.normal.normalize() } else { fnrm };
            let n1 = if v1.normal.len_sq() > 1e-6 { v1.normal.normalize() } else { fnrm };
            let n2 = if v2.normal.len_sq() > 1e-6 { v2.normal.normalize() } else { fnrm };
            geom.push(BvhGeomTri {
                v0: v0.pos,
                e1,
                e2,
                flags: BVH_FLAG_DOUBLE_SIDED | BVH_FLAG_OPAQUE_SHADOW,
            });
            shade.push(MeshShadeTri {
                n0,
                n1,
                n2,
                uv0: v0.uv,
                uv1: v1.uv,
                uv2: v2.uv,
                tri_idx: ti as u32,
            });
        }
        let (nodes, geom, shade) = build_flat_sah_bvh_soa(geom, shade);
        Self { nodes, geom, shade }
    }

    /// Fast front-to-back child-culled early-exit ray occlusion test for AO / shadow baking (zero heap allocs).
    pub fn intersect_any(&self, origin: Vec3, dir: Vec3, t_min: f32, t_max: f32) -> bool {
        if self.nodes.is_empty() {
            return false;
        }
        let inv_dir = safe_inv_dir(dir);
        let root = &self.nodes[0];
        if ray_aabb_hit(origin, inv_dir, root.aabb_min, root.aabb_max, t_min, t_max).is_infinite() {
            return false;
        }
        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = 0;
        sp += 1;
        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            if node.tri_count > 0 {
                let first = node.left_or_first as usize;
                let end = first + node.tri_count as usize;
                for tri in &self.geom[first..end] {
                    if ray_tri_hit::<true>(tri, origin, dir, t_min, t_max).is_some() {
                        return true;
                    }
                }
            } else {
                let l_idx = node.left_or_first as usize;
                let r_idx = l_idx + 1;
                let nl = &self.nodes[l_idx];
                let nr = &self.nodes[r_idx];
                let dl = ray_aabb_hit(origin, inv_dir, nl.aabb_min, nl.aabb_max, t_min, t_max);
                let dr = ray_aabb_hit(origin, inv_dir, nr.aabb_min, nr.aabb_max, t_min, t_max);
                let hit_l = dl <= t_max;
                let hit_r = dr <= t_max;
                if hit_l && hit_r {
                    // Push farther child first so nearer child is popped & tested first!
                    if sp + 2 <= stack.len() {
                        if dl <= dr {
                            stack[sp] = r_idx as u32;
                            stack[sp + 1] = l_idx as u32;
                        } else {
                            stack[sp] = l_idx as u32;
                            stack[sp + 1] = r_idx as u32;
                        }
                        sp += 2;
                    }
                } else if hit_l {
                    if sp < stack.len() {
                        stack[sp] = l_idx as u32;
                        sp += 1;
                    }
                } else if hit_r && sp < stack.len() {
                    stack[sp] = r_idx as u32;
                    sp += 1;
                }
            }
        }
        false
    }

    /// Distance-only front-to-back SAH-BVH closest hit (skips normal/UV interpolation for Thickness baking).
    pub fn intersect_ray_closest_t(
        &self,
        origin: Vec3,
        dir: Vec3,
        t_min: f32,
        t_max: f32,
    ) -> Option<f32> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv_dir = safe_inv_dir(dir);
        let root = &self.nodes[0];
        if ray_aabb_hit(origin, inv_dir, root.aabb_min, root.aabb_max, t_min, t_max) >= t_max {
            return None;
        }
        let mut best_t = t_max;
        let mut hit_any = false;
        let mut stack = [(0u32, 0.0_f32); 64];
        let mut sp = 0usize;
        stack[sp] = (0, t_min);
        sp += 1;

        while sp > 0 {
            sp -= 1;
            let (node_idx, node_t) = stack[sp];
            if node_t >= best_t {
                continue;
            }
            let node = &self.nodes[node_idx as usize];
            if node.tri_count > 0 {
                let first = node.left_or_first as usize;
                let end = first + node.tri_count as usize;
                for tri in &self.geom[first..end] {
                    if let Some((t, _, _, _)) = ray_tri_hit::<true>(tri, origin, dir, t_min, best_t) {
                        best_t = t;
                        hit_any = true;
                    }
                }
            } else {
                let l_idx = node.left_or_first as usize;
                let r_idx = l_idx + 1;
                let dl = ray_aabb_hit(
                    origin,
                    inv_dir,
                    self.nodes[l_idx].aabb_min,
                    self.nodes[l_idx].aabb_max,
                    t_min,
                    best_t,
                );
                let dr = ray_aabb_hit(
                    origin,
                    inv_dir,
                    self.nodes[r_idx].aabb_min,
                    self.nodes[r_idx].aabb_max,
                    t_min,
                    best_t,
                );
                if dl <= dr {
                    if dr < best_t && sp < stack.len() {
                        stack[sp] = (r_idx as u32, dr);
                        sp += 1;
                    }
                    if dl < best_t && sp < stack.len() {
                        stack[sp] = (l_idx as u32, dl);
                        sp += 1;
                    }
                } else {
                    if dl < best_t && sp < stack.len() {
                        stack[sp] = (l_idx as u32, dl);
                        sp += 1;
                    }
                    if dr < best_t && sp < stack.len() {
                        stack[sp] = (r_idx as u32, dr);
                        sp += 1;
                    }
                }
            }
        }
        hit_any.then_some(best_t)
    }

    /// Front-to-back SAH-BVH closest ray hit with interpolated smooth normal and UV.
    pub fn intersect_ray_closest(
        &self,
        origin: Vec3,
        dir: Vec3,
        t_min: f32,
        t_max: f32,
    ) -> Option<MeshRayHit> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv_dir = safe_inv_dir(dir);
        let root = &self.nodes[0];
        if ray_aabb_hit(origin, inv_dir, root.aabb_min, root.aabb_max, t_min, t_max) >= t_max {
            return None;
        }
        let mut best_t = t_max;
        let mut best: Option<(usize, f32, f32, bool)> = None;
        let mut stack = [(0u32, 0.0_f32); 64];
        let mut sp = 0usize;
        stack[sp] = (0, t_min);
        sp += 1;

        while sp > 0 {
            sp -= 1;
            let (node_idx, node_t) = stack[sp];
            if node_t >= best_t {
                continue;
            }
            let node = &self.nodes[node_idx as usize];
            if node.tri_count > 0 {
                let first = node.left_or_first as usize;
                let end = first + node.tri_count as usize;
                for (offset, tri) in self.geom[first..end].iter().enumerate() {
                    if let Some((t, u, v, front)) = ray_tri_hit::<true>(tri, origin, dir, t_min, best_t) {
                        best_t = t;
                        best = Some((first + offset, u, v, front));
                    }
                }
            } else {
                let l_idx = node.left_or_first as usize;
                let r_idx = l_idx + 1;
                let dl = ray_aabb_hit(
                    origin,
                    inv_dir,
                    self.nodes[l_idx].aabb_min,
                    self.nodes[l_idx].aabb_max,
                    t_min,
                    best_t,
                );
                let dr = ray_aabb_hit(
                    origin,
                    inv_dir,
                    self.nodes[r_idx].aabb_min,
                    self.nodes[r_idx].aabb_max,
                    t_min,
                    best_t,
                );
                if dl <= dr {
                    if dr < best_t && sp < stack.len() {
                        stack[sp] = (r_idx as u32, dr);
                        sp += 1;
                    }
                    if dl < best_t && sp < stack.len() {
                        stack[sp] = (l_idx as u32, dl);
                        sp += 1;
                    }
                } else {
                    if dl < best_t && sp < stack.len() {
                        stack[sp] = (l_idx as u32, dl);
                        sp += 1;
                    }
                    if dr < best_t && sp < stack.len() {
                        stack[sp] = (r_idx as u32, dr);
                        sp += 1;
                    }
                }
            }
        }

        let (tri_pos_idx, u, v, front_facing) = best?;
        let tri = &self.shade[tri_pos_idx];
        let w = 1.0 - u - v;
        let normal = tri
            .n0
            .scale(w)
            .add(tri.n1.scale(u))
            .add(tri.n2.scale(v))
            .normalize();
        let uv = Vec2::new(
            tri.uv0.x * w + tri.uv1.x * u + tri.uv2.x * v,
            tri.uv0.y * w + tri.uv1.y * u + tri.uv2.y * v,
        );
        Some(MeshRayHit {
            t: best_t,
            tri_idx: tri.tri_idx as usize,
            pos: origin.add(dir.scale(best_t)),
            normal,
            uv,
            front_facing,
        })
    }

    /// Exact closest surface point, interpolated smooth normal, and original triangle index.
    pub fn closest_point(&self, p: Vec3) -> Option<(f32, Vec3, Vec3, usize)> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut best_sq = f32::INFINITY;
        let mut best: Option<(usize, Vec3, f32, f32)> = None;
        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = 0;
        sp += 1;

        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            if point_aabb_dist_sq(p, node.aabb_min, node.aabb_max) >= best_sq {
                continue;
            }
            if node.tri_count > 0 {
                let first = node.left_or_first as usize;
                let end = first + node.tri_count as usize;
                for (offset, tri) in self.geom[first..end].iter().enumerate() {
                    let v0 = tri.v0;
                    let v1 = v0.add(tri.e1);
                    let v2 = v0.add(tri.e2);
                    let (d2, cp, u, v) = point_triangle_closest(p, v0, v1, v2);
                    if d2 < best_sq {
                        best_sq = d2;
                        best = Some((first + offset, cp, u, v));
                    }
                }
            } else {
                let l = node.left_or_first as usize;
                let r = l + 1;
                let dl = point_aabb_dist_sq(p, self.nodes[l].aabb_min, self.nodes[l].aabb_max);
                let dr = point_aabb_dist_sq(p, self.nodes[r].aabb_min, self.nodes[r].aabb_max);
                if dl <= dr {
                    if dr < best_sq && sp < stack.len() {
                        stack[sp] = r as u32;
                        sp += 1;
                    }
                    if dl < best_sq && sp < stack.len() {
                        stack[sp] = l as u32;
                        sp += 1;
                    }
                } else {
                    if dl < best_sq && sp < stack.len() {
                        stack[sp] = l as u32;
                        sp += 1;
                    }
                    if dr < best_sq && sp < stack.len() {
                        stack[sp] = r as u32;
                        sp += 1;
                    }
                }
            }
        }
        let (tri_pos, cp, u, v) = best?;
        let sh = &self.shade[tri_pos];
        let w = (1.0 - u - v).clamp(0.0, 1.0);
        let n = sh
            .n0
            .scale(w)
            .add(sh.n1.scale(u))
            .add(sh.n2.scale(v))
            .normalize();
        Some((best_sq.sqrt(), cp, n, sh.tri_idx as usize))
    }

    /// Computes exact unsigned closest distance to the mesh surface + odd/even ray parity sign.
    pub fn signed_distance(&self, p: Vec3) -> f32 {
        if self.nodes.is_empty() {
            return f32::INFINITY;
        }
        let mut best_sq = f32::INFINITY;
        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = 0;
        sp += 1;

        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            if point_aabb_dist_sq(p, node.aabb_min, node.aabb_max) >= best_sq {
                continue;
            }
            if node.tri_count > 0 {
                let first = node.left_or_first as usize;
                let end = first + node.tri_count as usize;
                for tri in &self.geom[first..end] {
                    let d2 = point_triangle_dist_sq(p, tri.v0, tri.v0.add(tri.e1), tri.v0.add(tri.e2));
                    if d2 < best_sq {
                        best_sq = d2;
                    }
                }
            } else {
                let l = node.left_or_first as usize;
                let r = l + 1;
                let dl = point_aabb_dist_sq(p, self.nodes[l].aabb_min, self.nodes[l].aabb_max);
                let dr = point_aabb_dist_sq(p, self.nodes[r].aabb_min, self.nodes[r].aabb_max);
                if dl <= dr {
                    if dr < best_sq && sp < stack.len() {
                        stack[sp] = r as u32;
                        sp += 1;
                    }
                    if dl < best_sq && sp < stack.len() {
                        stack[sp] = l as u32;
                        sp += 1;
                    }
                } else {
                    if dl < best_sq && sp < stack.len() {
                        stack[sp] = l as u32;
                        sp += 1;
                    }
                    if dr < best_sq && sp < stack.len() {
                        stack[sp] = r as u32;
                        sp += 1;
                    }
                }
            }
        }

        let dist = best_sq.sqrt();
        // Odd/even parity along skewed non-axis ray avoids vertex/edge grazing degeneracies
        let inside = self.count_intersections(p, Vec3::new(0.819_23, 0.422_62, 0.387_41)) % 2 == 1;
        if inside { -dist } else { dist }
    }

    fn count_intersections(&self, origin: Vec3, dir: Vec3) -> usize {
        let inv_dir = safe_inv_dir(dir);
        let mut hits = 0usize;
        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = 0;
        sp += 1;
        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            if ray_aabb_hit(origin, inv_dir, node.aabb_min, node.aabb_max, RAY_EPSILON, 1e6).is_infinite() {
                continue;
            }
            if node.tri_count > 0 {
                let first = node.left_or_first as usize;
                let end = first + node.tri_count as usize;
                for tri in &self.geom[first..end] {
                    if ray_tri_hit::<true>(tri, origin, dir, RAY_EPSILON, 1e6).is_some() {
                        hits += 1;
                    }
                }
            } else {
                let l = node.left_or_first;
                if sp + 2 <= stack.len() {
                    stack[sp] = l;
                    stack[sp + 1] = l + 1;
                    sp += 2;
                }
            }
        }
        hits
    }
}

#[inline]
fn safe_inv_dir(d: Vec3) -> Vec3 {
    let inv = |v: f32| if v.abs() > 1e-8 { 1.0 / v } else { 1e8_f32.copysign(v) };
    Vec3::new(inv(d.x), inv(d.y), inv(d.z))
}

#[inline]
fn point_aabb_dist_sq(p: Vec3, bmin: Vec3, bmax: Vec3) -> f32 {
    let clamped = Vec3::new(
        p.x.clamp(bmin.x, bmax.x),
        p.y.clamp(bmin.y, bmax.y),
        p.z.clamp(bmin.z, bmax.z),
    );
    p.sub(clamped).len_sq()
}

/// Exact Ericson closest-point-on-triangle returning `(dist_sq, closest_point, bary_u, bary_v)`
/// where `closest_point = (1 - u - v) * a + u * b + v * c`.
fn point_triangle_closest(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> (f32, Vec3, f32, f32) {
    let ab = b.sub(a);
    let ac = c.sub(a);
    let ap = p.sub(a);
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return (ap.len_sq(), a, 0.0, 0.0);
    }
    let bp = p.sub(b);
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return (bp.len_sq(), b, 1.0, 0.0);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let u = d1 / (d1 - d3).max(1e-12);
        let cp = a.add(ab.scale(u));
        return (p.sub(cp).len_sq(), cp, u, 0.0);
    }
    let cp_v = p.sub(c);
    let d5 = ab.dot(cp_v);
    let d6 = ac.dot(cp_v);
    if d6 >= 0.0 && d5 <= d6 {
        return (cp_v.len_sq(), c, 0.0, 1.0);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let v = d2 / (d2 - d6).max(1e-12);
        let cp = a.add(ac.scale(v));
        return (p.sub(cp).len_sq(), cp, 0.0, v);
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-12);
        let cp = b.add(c.sub(b).scale(w));
        return (p.sub(cp).len_sq(), cp, 1.0 - w, w);
    }
    let denom = 1.0 / (va + vb + vc).max(1e-12);
    let u = vb * denom;
    let v = vc * denom;
    let cp = a.add(ab.scale(u)).add(ac.scale(v));
    (p.sub(cp).len_sq(), cp, u, v)
}

/// Exact Ericson closest-point-on-triangle squared distance.
fn point_triangle_dist_sq(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f32 {
    let ab = b.sub(a);
    let ac = c.sub(a);
    let ap = p.sub(a);
    let d1 = ab.dot(ap);
    let d2 = ac.dot(ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return ap.len_sq();
    }
    let bp = p.sub(b);
    let d3 = ab.dot(bp);
    let d4 = ac.dot(bp);
    if d3 >= 0.0 && d4 <= d3 {
        return bp.len_sq();
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3).max(1e-8);
        return p.sub(a.add(ab.scale(v))).len_sq();
    }
    let cp = p.sub(c);
    let d5 = ab.dot(cp);
    let d6 = ac.dot(cp);
    if d6 >= 0.0 && d5 <= d6 {
        return cp.len_sq();
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6).max(1e-8);
        return p.sub(a.add(ac.scale(w))).len_sq();
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-8);
        return p.sub(b.add(c.sub(b).scale(w))).len_sq();
    }
    let denom = (va + vb + vc).max(1e-8);
    let v = vb / denom;
    let w = vc / denom;
    p.sub(a.add(ab.scale(v)).add(ac.scale(w))).len_sq()
}
