//! Pure-Rust UV-Space G-Buffer, 8-Neighbor BFS Seam Dilation + Pull-Push + 3D Across-Seam Padding,
//! 9-Map SAH-BVH Mesh Baker (High->Low Cage + Low-Poly Self-Bake), and 0.1 mm CSR Spot-Welded
//! Height Displacement Engine (inspired by TextureCraft & MaterialCraft).
//!
//! Zero external crates, zero regex, zero `.unwrap()` / `.expect()` in production paths,
//! bounded RAM & O(N log N) sweep-weld / CSR adjacency algorithms.

use super::bvh::MeshBvh;
use super::constants::RAY_EPSILON;
use super::geometry::{RawMesh, Vertex3D};
use super::material_graph::PlaneF32;
use super::math::{Vec2, Vec3, build_onb, halton, hash_pixel_seed};
use super::pbr_extra::Texture2D;
use super::uv_unwrap::{compute_mikktspace_tangents, unwrap_lscm_in_place};
use crate::darkroom::linear_to_srgb;
use crate::error::{ZStudioError, ZStudioResult};
use crate::photo_ops::RgbaImage;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::sync::Arc;

/// Delegates to shared `crate::darkroom::par_fill_indexed` (zero duplicate thread-scope helper).
fn par_fill_indexed<T: Send + Copy>(len: usize, init: T, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let mut out = vec![init; len];
    crate::darkroom::par_fill_indexed(&mut out, 2048, f);
    out
}

/// Centralized mesh-baker safety bounds (zero scattered magic numbers).
pub const MIN_BAKE_DIM: u32 = 32;
pub const MAX_BAKE_DIM: u32 = 2048;
pub const DEFAULT_BAKE_DIM: u32 = 512;
pub const DEFAULT_BAKE_AO_SAMPLES: u8 = 24;
pub const DEFAULT_BAKE_THICKNESS_SAMPLES: u8 = 16;
pub const DEFAULT_BAKE_PADDING_PX: u32 = 16;
/// 0.1 mm spot-weld tolerance at 1 m unit scale (prevents UV seam cracking during displacement).
pub const DEFAULT_SPOT_WELD_EPS: f32 = 1e-4;
const NO_SOURCE_TEXEL: u32 = u32::MAX;

// ============================================================================
// 1. O(N log N) Sweep-Weld + Flat CSR Vertex Group Table (Zero HashMap)
// ============================================================================

/// Flat Compressed Sparse Row (CSR) grouping of 3D-coincident vertices split across UV seams.
#[derive(Debug, Clone)]
pub struct WeldedVertexGroups {
    pub num_groups: usize,
    /// `vert_to_group[vi]` -> welded 3D vertex group ID.
    pub vert_to_group: Vec<u32>,
    /// CSR offsets of length `num_groups + 1`.
    pub group_offsets: Vec<usize>,
    /// Flattened original vertex indices grouped by welded 3D position.
    pub group_verts: Vec<u32>,
    /// Representative 3D position for each welded group.
    pub group_positions: Vec<Vec3>,
}

impl WeldedVertexGroups {
    /// Welds coincident 3D vertices within `eps` in O(N log N) via X-axis sweep (zero `HashMap`).
    pub fn build(vertices: &[Vertex3D], eps: f32) -> Self {
        let n = vertices.len();
        if n == 0 {
            return Self {
                num_groups: 0,
                vert_to_group: Vec::new(),
                group_offsets: vec![0],
                group_verts: Vec::new(),
                group_positions: Vec::new(),
            };
        }
        let tol = eps.max(1e-6);
        let tol2 = tol * tol;

        let mut order: Vec<(f32, u32)> = vertices
            .iter()
            .enumerate()
            .map(|(i, v)| (v.pos.x, i as u32))
            .collect();
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

        let mut vert_to_group = vec![u32::MAX; n];
        let mut group_positions: Vec<Vec3> = Vec::with_capacity(n);
        let mut group_counts: Vec<usize> = Vec::with_capacity(n);
        let mut win_start = 0usize;

        for pos_idx in 0..order.len() {
            let (xi, vi) = order[pos_idx];
            let pi = vertices[vi as usize].pos;
            while win_start < pos_idx && xi - order[win_start].0 > tol {
                win_start += 1;
            }
            let mut found = None;
            for &(_, vj) in &order[win_start..pos_idx] {
                let gid = vert_to_group[vj as usize];
                if gid == u32::MAX {
                    continue;
                }
                if pi.sub(group_positions[gid as usize]).len_sq() <= tol2 {
                    found = Some(gid);
                    break;
                }
            }
            let gid = match found {
                Some(g) => {
                    group_counts[g as usize] += 1;
                    g
                }
                None => {
                    let nid = group_positions.len() as u32;
                    group_positions.push(pi);
                    group_counts.push(1);
                    nid
                }
            };
            vert_to_group[vi as usize] = gid;
        }

        let num_groups = group_positions.len();
        let mut group_offsets = Vec::with_capacity(num_groups + 1);
        let mut acc = 0usize;
        group_offsets.push(0);
        for &c in &group_counts {
            acc += c;
            group_offsets.push(acc);
        }

        let mut cursor = group_offsets[..num_groups].to_vec();
        let mut group_verts = vec![0u32; n];
        for (vi, &gid) in vert_to_group.iter().enumerate() {
            let slot = cursor[gid as usize];
            group_verts[slot] = vi as u32;
            cursor[gid as usize] = slot + 1;
        }

        Self {
            num_groups,
            vert_to_group,
            group_offsets,
            group_verts,
            group_positions,
        }
    }

    #[inline]
    pub fn group_slice(&self, gid: usize) -> &[u32] {
        &self.group_verts[self.group_offsets[gid]..self.group_offsets[gid + 1]]
    }
}

/// Computes continuous welded per-vertex cage normals (area-weighted across split hard/UV edges)
/// so high-to-low cage raycasts never leave cracks at sharp corners or UV seams.
pub fn compute_welded_cage_normals(mesh: &RawMesh, groups: &WeldedVertexGroups) -> Vec<Vec3> {
    let mut group_n = vec![Vec3::ZERO; groups.num_groups];
    for &[i0, i1, i2] in &mesh.indices {
        let (Some(&v0), Some(&v1), Some(&v2)) = (
            mesh.vertices.get(i0 as usize),
            mesh.vertices.get(i1 as usize),
            mesh.vertices.get(i2 as usize),
        ) else {
            continue;
        };
        let area_n = v1.pos.sub(v0.pos).cross(v2.pos.sub(v0.pos));
        if area_n.len_sq() <= 1e-12 {
            continue;
        }
        for idx in [i0 as usize, i1 as usize, i2 as usize] {
            let g = groups.vert_to_group[idx] as usize;
            group_n[g] = group_n[g].add(area_n);
        }
    }
    for n in &mut group_n {
        *n = if n.len_sq() > 1e-12 { n.normalize() } else { Vec3::UP };
    }
    mesh.vertices
        .iter()
        .enumerate()
        .map(|(vi, v)| {
            let g = groups.vert_to_group[vi] as usize;
            let gn = group_n[g];
            if gn.len_sq() > 1e-6 {
                gn
            } else if v.normal.len_sq() > 1e-6 {
                v.normal.normalize()
            } else {
                Vec3::UP
            }
        })
        .collect()
}

/// Computes discrete differential-geometry per-vertex mean/dihedral curvature in `[-inf, +inf]`
/// (`> 0` convex ridge/edge wear, `< 0` concave cavity/crevice) across welded 3D edges!
pub fn compute_welded_vertex_curvature(mesh: &RawMesh, groups: &WeldedVertexGroups) -> Vec<f32> {
    let ng = groups.num_groups;
    if ng == 0 || mesh.indices.is_empty() {
        return vec![0.0; mesh.vertices.len()];
    }

    // Half-edge records sorted by undirected welded edge `(min_g, max_g)` (zero HashMap!)
    #[derive(Clone, Copy)]
    struct EdgeFace {
        ga: u32,
        gb: u32,
        face_n: Vec3,
        opp_pos: Vec3,
    }

    let mut edges = Vec::with_capacity(mesh.indices.len() * 3);
    let mut group_area = vec![0.0_f32; ng];

    for &[i0, i1, i2] in &mesh.indices {
        let (Some(&v0), Some(&v1), Some(&v2)) = (
            mesh.vertices.get(i0 as usize),
            mesh.vertices.get(i1 as usize),
            mesh.vertices.get(i2 as usize),
        ) else {
            continue;
        };
        let g0 = groups.vert_to_group[i0 as usize];
        let g1 = groups.vert_to_group[i1 as usize];
        let g2 = groups.vert_to_group[i2 as usize];
        if g0 == g1 || g1 == g2 || g2 == g0 {
            continue;
        }
        let cross = v1.pos.sub(v0.pos).cross(v2.pos.sub(v0.pos));
        let area2 = cross.len_sq().sqrt();
        if area2 <= 1e-10 {
            continue;
        }
        let face_n = cross.scale(1.0 / area2);
        let tri_area_share = area2 * (1.0 / 6.0);
        group_area[g0 as usize] += tri_area_share;
        group_area[g1 as usize] += tri_area_share;
        group_area[g2 as usize] += tri_area_share;

        let pairs = [
            (g0, g1, v2.pos),
            (g1, g2, v0.pos),
            (g2, g0, v1.pos),
        ];
        for (a, b, opp) in pairs {
            let (ga, gb) = if a < b { (a, b) } else { (b, a) };
            edges.push(EdgeFace {
                ga,
                gb,
                face_n,
                opp_pos: opp,
            });
        }
    }

    edges.sort_unstable_by_key(|e| (e.ga, e.gb));

    let mut group_curv = vec![0.0_f32; ng];
    let mut group_weight = vec![0.0_f32; ng];

    let mut idx = 0usize;
    while idx + 1 < edges.len() {
        let e0 = edges[idx];
        let e1 = edges[idx + 1];
        if e0.ga == e1.ga && e0.gb == e1.gb {
            let pa = groups.group_positions[e0.ga as usize];
            let pb = groups.group_positions[e0.gb as usize];
            let edge_len = pb.sub(pa).len_sq().sqrt();
            let dot = e0.face_n.dot(e1.face_n).clamp(-1.0, 1.0);
            let angle = dot.acos();
            // Determine convex (+) vs concave (-) via opposite vertex position relative to face 0 plane
            let mid = pa.add(pb).scale(0.5);
            let sign = if e1.opp_pos.sub(mid).dot(e0.face_n) < 0.0 {
                1.0_f32
            } else {
                -1.0_f32
            };
            let signed_dihedral = sign * angle * edge_len;
            group_curv[e0.ga as usize] += signed_dihedral;
            group_curv[e0.gb as usize] += signed_dihedral;
            group_weight[e0.ga as usize] += edge_len;
            group_weight[e0.gb as usize] += edge_len;
            // Skip any extra non-manifold copies of this edge
            idx += 2;
            while idx < edges.len() && edges[idx].ga == e0.ga && edges[idx].gb == e0.gb {
                idx += 1;
            }
        } else {
            idx += 1;
        }
    }

    for g in 0..ng {
        let denom = group_area[g].sqrt().max(group_weight[g] * 0.25).max(1e-5);
        group_curv[g] /= denom;
    }

    mesh.vertices
        .iter()
        .enumerate()
        .map(|(vi, _)| group_curv[groups.vert_to_group[vi] as usize])
        .collect()
}

// ============================================================================
// 2. Compact UV-Space `UvGBuffer` Rasterizer (SoA, Zero Pinholes)
// ============================================================================

/// Compact Structure-of-Arrays UV-space G-Buffer evaluated once per mesh & resolution.
#[derive(Debug, Clone)]
pub struct UvGBuffer {
    pub width: usize,
    pub height: usize,
    pub valid: Vec<bool>,
    pub tri_index: Vec<u32>,
    pub pos: Vec<Vec3>,
    pub normal: Vec<Vec3>,
    pub tangent: Vec<[f32; 4]>,
    pub cage_normal: Vec<Vec3>,
    pub vertex_curvature: Vec<f32>,
    pub aabb_min: Vec3,
    pub aabb_max: Vec3,
    pub covered_texels: usize,
    pub auto_unwrapped: bool,
}

fn mesh_has_usable_uvs(mesh: &RawMesh) -> bool {
    let mut area_sum = 0.0_f32;
    for &[i0, i1, i2] in &mesh.indices {
        let (Some(v0), Some(v1), Some(v2)) = (
            mesh.vertices.get(i0 as usize),
            mesh.vertices.get(i1 as usize),
            mesh.vertices.get(i2 as usize),
        ) else {
            continue;
        };
        let du1 = v1.uv.x - v0.uv.x;
        let dv1 = v1.uv.y - v0.uv.y;
        let du2 = v2.uv.x - v0.uv.x;
        let dv2 = v2.uv.y - v0.uv.y;
        area_sum += (du1 * dv2 - du2 * dv1).abs() * 0.5;
    }
    area_sum > 1e-4
}

impl UvGBuffer {
    /// Rasterizes `mesh` into a UV-space G-Buffer (`width × height`), auto-unwrapping via LSCM
    /// if the source mesh has missing/degenerate UVs. Returns `(gbuffer, effective_mesh)`.
    pub fn rasterize(mesh: &RawMesh, width: usize, height: usize) -> (Self, RawMesh) {
        let w = width.clamp(MIN_BAKE_DIM as usize, MAX_BAKE_DIM as usize);
        let h = height.clamp(MIN_BAKE_DIM as usize, MAX_BAKE_DIM as usize);

        let mut eff = mesh.clone();
        let auto_unwrapped = if !mesh_has_usable_uvs(&eff) && !eff.indices.is_empty() {
            unwrap_lscm_in_place(&mut eff);
            true
        } else {
            false
        };

        let mut aabb_min = Vec3::splat(f32::INFINITY);
        let mut aabb_max = Vec3::splat(f32::NEG_INFINITY);
        for v in &eff.vertices {
            aabb_min = aabb_min.min(v.pos);
            aabb_max = aabb_max.max(v.pos);
        }
        if !aabb_min.x.is_finite() {
            aabb_min = Vec3::ZERO;
            aabb_max = Vec3::ONE;
        }
        let diag = aabb_max.sub(aabb_min).len_sq().sqrt().max(1e-4);
        let groups = WeldedVertexGroups::build(&eff.vertices, (diag * 1e-4).max(1e-5));
        let cage_normals = compute_welded_cage_normals(&eff, &groups);
        let vert_curv = compute_welded_vertex_curvature(&eff, &groups);
        let tangents = compute_mikktspace_tangents(&eff.vertices, &eff.indices);

        let n = w * h;
        let mut valid = vec![false; n];
        let mut tri_index = vec![u32::MAX; n];
        let mut pos = vec![Vec3::ZERO; n];
        let mut normal = vec![Vec3::UP; n];
        let mut tangent = vec![[1.0, 0.0, 0.0, 1.0]; n];
        let mut cage_normal = vec![Vec3::UP; n];
        let mut vertex_curvature = vec![0.0_f32; n];

        let wf = w as f32;
        let hf = h as f32;

        let write_texel = |px: usize,
                           py: usize,
                           ti: u32,
                           b0: f32,
                           b1: f32,
                           b2: f32,
                           v0: Vertex3D,
                           v1: Vertex3D,
                           v2: Vertex3D,
                           cn0: Vec3,
                           cn1: Vec3,
                           cn2: Vec3,
                           t0: [f32; 4],
                           t1: [f32; 4],
                           t2: [f32; 4],
                           k0: f32,
                           k1: f32,
                           k2: f32,
                           valid: &mut [bool],
                           tri_index: &mut [u32],
                           pos: &mut [Vec3],
                           normal: &mut [Vec3],
                           tangent: &mut [[f32; 4]],
                           cage_normal: &mut [Vec3],
                           vertex_curvature: &mut [f32]| {
            let idx = py * w + px;
            valid[idx] = true;
            tri_index[idx] = ti;
            pos[idx] = v0.pos.scale(b0).add(v1.pos.scale(b1)).add(v2.pos.scale(b2));
            let nrm = v0
                .normal
                .scale(b0)
                .add(v1.normal.scale(b1))
                .add(v2.normal.scale(b2))
                .normalize();
            normal[idx] = if nrm.len_sq() > 1e-6 { nrm } else { Vec3::UP };
            let cn = cn0.scale(b0).add(cn1.scale(b1)).add(cn2.scale(b2)).normalize();
            cage_normal[idx] = if cn.len_sq() > 1e-6 { cn } else { normal[idx] };
            let tv = Vec3::new(
                t0[0] * b0 + t1[0] * b1 + t2[0] * b2,
                t0[1] * b0 + t1[1] * b1 + t2[1] * b2,
                t0[2] * b0 + t1[2] * b1 + t2[2] * b2,
            );
            let t_ortho = tv.sub(normal[idx].scale(normal[idx].dot(tv)));
            tangent[idx] = if t_ortho.len_sq() > 1e-6 {
                let tn = t_ortho.normalize();
                [tn.x, tn.y, tn.z, if t0[3] < 0.0 { -1.0 } else { 1.0 }]
            } else {
                let (tf, _) = build_onb(normal[idx]);
                [tf.x, tf.y, tf.z, 1.0]
            };
            vertex_curvature[idx] = k0 * b0 + k1 * b1 + k2 * b2;
        };

        for (ti, &[i0, i1, i2]) in eff.indices.iter().enumerate() {
            let (Some(&v0), Some(&v1), Some(&v2)) = (
                eff.vertices.get(i0 as usize),
                eff.vertices.get(i1 as usize),
                eff.vertices.get(i2 as usize),
            ) else {
                continue;
            };
            let cn0 = cage_normals[i0 as usize];
            let cn1 = cage_normals[i1 as usize];
            let cn2 = cage_normals[i2 as usize];
            let t0 = tangents.get(i0 as usize).copied().unwrap_or([1.0, 0.0, 0.0, 1.0]);
            let t1 = tangents.get(i1 as usize).copied().unwrap_or([1.0, 0.0, 0.0, 1.0]);
            let t2 = tangents.get(i2 as usize).copied().unwrap_or([1.0, 0.0, 0.0, 1.0]);
            let k0 = vert_curv[i0 as usize];
            let k1 = vert_curv[i1 as usize];
            let k2 = vert_curv[i2 as usize];

            let p0 = Vec2::new(v0.uv.x * wf, v0.uv.y * hf);
            let p1 = Vec2::new(v1.uv.x * wf, v1.uv.y * hf);
            let p2 = Vec2::new(v2.uv.x * wf, v2.uv.y * hf);

            let area = (p1.x - p0.x) * (p2.y - p0.y) - (p2.x - p0.x) * (p1.y - p0.y);
            if area.abs() < 1e-6 {
                continue;
            }
            let inv_area = 1.0 / area;

            let min_x = (p0.x.min(p1.x).min(p2.x).floor() as i32 - 1).clamp(0, w as i32 - 1) as usize;
            let max_x = (p0.x.max(p1.x).max(p2.x).ceil() as i32 + 1).clamp(0, w as i32 - 1) as usize;
            let min_y = (p0.y.min(p1.y).min(p2.y).floor() as i32 - 1).clamp(0, h as i32 - 1) as usize;
            let max_y = (p0.y.max(p1.y).max(p2.y).ceil() as i32 + 1).clamp(0, h as i32 - 1) as usize;

            let mut any_written = false;
            let dw0_dx = (p1.y - p2.y) * inv_area;
            let dw0_dy = (p2.x - p1.x) * inv_area;
            let dw1_dx = (p2.y - p0.y) * inv_area;
            let dw1_dy = (p0.x - p2.x) * inv_area;
            let start_cx = min_x as f32 + 0.5;
            let start_cy = min_y as f32 + 0.5;
            let mut row_w0 = ((p1.x - start_cx) * (p2.y - start_cy)
                - (p2.x - start_cx) * (p1.y - start_cy))
                * inv_area;
            let mut row_w1 = ((p2.x - start_cx) * (p0.y - start_cy)
                - (p0.x - start_cx) * (p2.y - start_cy))
                * inv_area;
            for py in min_y..=max_y {
                let mut w0 = row_w0;
                let mut w1 = row_w1;
                for px in min_x..=max_x {
                    let w2 = 1.0 - w0 - w1;
                    // Conservative 1e-4 edge tolerance prevents shared-edge cracks between UV triangles
                    if w0 >= -1e-4 && w1 >= -1e-4 && w2 >= -1e-4 {
                        let b0 = w0.clamp(0.0, 1.0);
                        let b1 = w1.clamp(0.0, 1.0);
                        let b2 = w2.clamp(0.0, 1.0);
                        let inv_s = 1.0 / (b0 + b1 + b2).max(1e-6);
                        write_texel(
                            px,
                            py,
                            ti as u32,
                            b0 * inv_s,
                            b1 * inv_s,
                            b2 * inv_s,
                            v0,
                            v1,
                            v2,
                            cn0,
                            cn1,
                            cn2,
                            t0,
                            t1,
                            t2,
                            k0,
                            k1,
                            k2,
                            &mut valid,
                            &mut tri_index,
                            &mut pos,
                            &mut normal,
                            &mut tangent,
                            &mut cage_normal,
                            &mut vertex_curvature,
                        );
                        any_written = true;
                    }
                    w0 += dw0_dx;
                    w1 += dw1_dx;
                }
                row_w0 += dw0_dy;
                row_w1 += dw1_dy;
            }

            // Sub-texel sliver fallback: ensure every non-degenerate UV triangle claims its centroid texel
            if !any_written {
                let cx = ((p0.x + p1.x + p2.x) / 3.0).floor() as i32;
                let cy = ((p0.y + p1.y + p2.y) / 3.0).floor() as i32;
                if cx >= 0 && cx < w as i32 && cy >= 0 && cy < h as i32 {
                    let idx = cy as usize * w + cx as usize;
                    if !valid[idx] {
                        write_texel(
                            cx as usize,
                            cy as usize,
                            ti as u32,
                            1.0 / 3.0,
                            1.0 / 3.0,
                            1.0 / 3.0,
                            v0,
                            v1,
                            v2,
                            cn0,
                            cn1,
                            cn2,
                            t0,
                            t1,
                            t2,
                            k0,
                            k1,
                            k2,
                            &mut valid,
                            &mut tri_index,
                            &mut pos,
                            &mut normal,
                            &mut tangent,
                            &mut cage_normal,
                            &mut vertex_curvature,
                        );
                    }
                }
            }
        }

        let covered_texels = valid.iter().filter(|&&b| b).count();
        (
            Self {
                width: w,
                height: h,
                valid,
                tri_index,
                pos,
                normal,
                tangent,
                cage_normal,
                vertex_curvature,
                aabb_min,
                aabb_max,
                covered_texels,
                auto_unwrapped,
            },
            eff,
        )
    }

    #[inline]
    pub fn coverage_ratio(&self) -> f32 {
        self.covered_texels as f32 / (self.width * self.height).max(1) as f32
    }
}

// ============================================================================
// 3. 8-Neighbor BFS `DilationMap`, 3D Across-Seam Padding & Pull-Push Diffusion
// ============================================================================

/// Reusable O(N) UV island boundary dilation map (TextureCraft sliding-frontier 8-neighbor BFS).
#[derive(Debug, Clone)]
pub struct DilationMap {
    pub width: usize,
    pub height: usize,
    /// `src[i]` = index of nearest covered texel (self if covered, `u32::MAX` if unreachable).
    pub src: Vec<u32>,
}

impl DilationMap {
    /// Builds an 8-neighbor Chebyshev dilation map up to `max_dist` texels (`None` = fill entire canvas).
    pub fn build(valid: &[bool], width: usize, height: usize, max_dist: Option<u32>) -> Self {
        let n = width.saturating_mul(height);
        let mut src = vec![NO_SOURCE_TEXEL; n];
        if width == 0 || height == 0 || valid.len() < n {
            return Self { width, height, src };
        }
        let limit = max_dist.unwrap_or(u32::MAX);
        if limit == 0 {
            for i in 0..n {
                if valid[i] {
                    src[i] = i as u32;
                }
            }
            return Self { width, height, src };
        }

        // Seed ONLY uncovered-adjacent island border texels via sliding 3-column window!
        let mut frontier = Vec::new();
        for y in 0..height {
            let row = y * width;
            let above = if y == 0 { row } else { row - width };
            let below = if y + 1 == height { row } else { row + width };
            let full_col = |x: usize| valid[row + x] && valid[above + x] && valid[below + x];

            let mut left = true;
            let mut middle = full_col(0);
            for x in 0..width {
                let right = x + 1 == width || full_col(x + 1);
                let idx = row + x;
                if valid[idx] {
                    src[idx] = idx as u32;
                    if !(left && middle && right) {
                        frontier.push(idx as u32);
                    }
                }
                left = middle;
                middle = right;
            }
        }

        const OFFSETS_8: [(i32, i32); 8] = [
            (-1, -1), (0, -1), (1, -1),
            (-1, 0),           (1, 0),
            (-1, 1),  (0, 1),  (1, 1),
        ];
        let mut dist = 0u32;
        while dist < limit && !frontier.is_empty() {
            let mut next = Vec::new();
            for &fi in &frontier {
                let f = fi as usize;
                let from = src[f];
                let fx = (f % width) as i32;
                let fy = (f / width) as i32;
                for (dx, dy) in OFFSETS_8 {
                    let nx = fx + dx;
                    let ny = fy + dy;
                    if nx >= 0 && nx < width as i32 && ny >= 0 && ny < height as i32 {
                        let ni = ny as usize * width + nx as usize;
                        if src[ni] == NO_SOURCE_TEXEL {
                            src[ni] = from;
                            next.push(ni as u32);
                        }
                    }
                }
            }
            frontier = next;
            dist += 1;
        }

        Self { width, height, src }
    }

    /// Applies precomputed dilation to a `PlaneF32` in-place in O(N) with zero allocations.
    pub fn apply_plane(&self, plane: &mut PlaneF32) {
        if plane.width != self.width || plane.height != self.height {
            return;
        }
        for i in 0..self.src.len() {
            let s = self.src[i] as usize;
            if s != i && s < plane.pixels.len() {
                plane.pixels[i] = plane.pixels[s];
            }
        }
    }
}

/// A UV seam edge pair: two triangles sharing a 3D edge whose UV projections are split across islands.
#[derive(Debug, Clone, Copy)]
pub struct UvSeamPair {
    pub a_start: Vec2,
    pub a_end: Vec2,
    pub a_interior: Vec2,
    pub b_start: Vec2,
    pub b_end: Vec2,
    pub b_interior: Vec2,
}

/// Detects all 3D-shared edges that are split into distinct UV chart seams (zero `HashMap`).
pub fn detect_uv_seams(mesh: &RawMesh, groups: &WeldedVertexGroups) -> Vec<UvSeamPair> {
    #[derive(Clone, Copy)]
    struct Side {
        ga: u32,
        gb: u32,
        uv_a: Vec2,
        uv_b: Vec2,
        uv_opp: Vec2,
    }
    let mut sides = Vec::with_capacity(mesh.indices.len() * 3);
    for &[i0, i1, i2] in &mesh.indices {
        let (Some(&v0), Some(&v1), Some(&v2)) = (
            mesh.vertices.get(i0 as usize),
            mesh.vertices.get(i1 as usize),
            mesh.vertices.get(i2 as usize),
        ) else {
            continue;
        };
        let g = [
            groups.vert_to_group[i0 as usize],
            groups.vert_to_group[i1 as usize],
            groups.vert_to_group[i2 as usize],
        ];
        let uv = [v0.uv, v1.uv, v2.uv];
        for e in 0..3 {
            let a = e;
            let b = (e + 1) % 3;
            let c = (e + 2) % 3;
            if g[a] == g[b] {
                continue;
            }
            // Orient canonically so `ga < gb` guarantees both sides run in identical 3D direction!
            if g[a] < g[b] {
                sides.push(Side {
                    ga: g[a],
                    gb: g[b],
                    uv_a: uv[a],
                    uv_b: uv[b],
                    uv_opp: uv[c],
                });
            } else {
                sides.push(Side {
                    ga: g[b],
                    gb: g[a],
                    uv_a: uv[b],
                    uv_b: uv[a],
                    uv_opp: uv[c],
                });
            }
        }
    }
    sides.sort_unstable_by_key(|s| (s.ga, s.gb));

    let mut seams = Vec::new();
    let mut i = 0usize;
    while i + 1 < sides.len() {
        let s0 = sides[i];
        let s1 = sides[i + 1];
        if s0.ga == s1.ga && s0.gb == s1.gb {
            let d_start = (s0.uv_a.x - s1.uv_a.x).hypot(s0.uv_a.y - s1.uv_a.y);
            let d_end = (s0.uv_b.x - s1.uv_b.x).hypot(s0.uv_b.y - s1.uv_b.y);
            if d_start > 1e-4 || d_end > 1e-4 {
                seams.push(UvSeamPair {
                    a_start: s0.uv_a,
                    a_end: s0.uv_b,
                    a_interior: s0.uv_opp,
                    b_start: s1.uv_a,
                    b_end: s1.uv_b,
                    b_interior: s1.uv_opp,
                });
            }
            i += 2;
            while i < sides.len() && sides[i].ga == s0.ga && sides[i].gb == s0.gb {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    seams
}

/// Maps gutter texels hugging a 3D UV seam edge directly to the matching interior texel across the
/// 3D partner chart so bilinear filtering never bleeds background color or wrong-side normals!
pub fn build_across_seam_pairs(
    seams: &[UvSeamPair],
    valid: &[bool],
    width: usize,
    height: usize,
    radius_px: u32,
) -> Vec<(usize, usize)> {
    if seams.is_empty() || radius_px == 0 || width == 0 || height == 0 {
        return Vec::new();
    }
    let wf = width as f32;
    let hf = height as f32;
    let rad = radius_px.clamp(1, 6) as f32;
    let mut best_dist = vec![f32::INFINITY; width * height];
    let mut best_src = vec![NO_SOURCE_TEXEL; width * height];

    let mut process_side = |src_s: Vec2, src_e: Vec2, src_in: Vec2, dst_s: Vec2, dst_e: Vec2, dst_in: Vec2| {
        let p0 = Vec2::new(src_s.x * wf, src_s.y * hf);
        let p1 = Vec2::new(src_e.x * wf, src_e.y * hf);
        let pin = Vec2::new(src_in.x * wf, src_in.y * hf);
        let ex = p1.x - p0.x;
        let ey = p1.y - p0.y;
        let elen = ex.hypot(ey);
        if elen < 1e-4 {
            return;
        }
        // Outward normal in UV space points AWAY from `src_in`
        let mut nx = -ey / elen;
        let mut ny = ex / elen;
        if nx * (pin.x - p0.x) + ny * (pin.y - p0.y) > 0.0 {
            nx = -nx;
            ny = -ny;
        }

        // Inward normal on partner side B points TOWARD `dst_in`
        let q0 = Vec2::new(dst_s.x * wf, dst_s.y * hf);
        let q1 = Vec2::new(dst_e.x * wf, dst_e.y * hf);
        let qin = Vec2::new(dst_in.x * wf, dst_in.y * hf);
        let qex = q1.x - q0.x;
        let qey = q1.y - q0.y;
        let qlen = qex.hypot(qey).max(1e-4);
        let mut qnx = -qey / qlen;
        let mut qny = qex / qlen;
        if qnx * (qin.x - q0.x) + qny * (qin.y - q0.y) < 0.0 {
            qnx = -qnx;
            qny = -qny;
        }

        let steps = (elen.ceil() as usize * 2).max(2);
        let r_max = rad.ceil() as i32;
        for st in 0..=steps {
            let t = st as f32 / steps as f32;
            let bx = p0.x + ex * t;
            let by = p0.y + ey * t;
            let gx = q0.x + qex * t;
            let gy = q0.y + qey * t;
            for step_d in 1..=r_max {
                let d = step_d as f32;
                let tx = (bx + nx * d).floor() as i32;
                let ty = (by + ny * d).floor() as i32;
                if tx < 0 || tx >= width as i32 || ty < 0 || ty >= height as i32 {
                    continue;
                }
                let tidx = ty as usize * width + tx as usize;
                if valid[tidx] || d >= best_dist[tidx] {
                    continue;
                }
                // Step inward on partner island B (clamped inside the partner triangle)
                let sx = (gx + qnx * (d.min(1.5))).floor() as i32;
                let sy = (gy + qny * (d.min(1.5))).floor() as i32;
                if sx >= 0 && sx < width as i32 && sy >= 0 && sy < height as i32 {
                    let sidx = sy as usize * width + sx as usize;
                    if valid[sidx] {
                        best_dist[tidx] = d;
                        best_src[tidx] = sidx as u32;
                    }
                }
            }
        }
    };

    for seam in seams {
        process_side(
            seam.a_start,
            seam.a_end,
            seam.a_interior,
            seam.b_start,
            seam.b_end,
            seam.b_interior,
        );
        process_side(
            seam.b_start,
            seam.b_end,
            seam.b_interior,
            seam.a_start,
            seam.a_end,
            seam.a_interior,
        );
    }

    best_src
        .into_iter()
        .enumerate()
        .filter_map(|(dst, src)| {
            if src != NO_SOURCE_TEXEL {
                Some((dst, src as usize))
            } else {
                None
            }
        })
        .collect()
}

/// Multi-scale Kraus–Ertl MIP Pull-Push diffusion seamlessly filling ALL uncovered gutter texels
/// out to infinity (eliminates distant mipmap black halos completely!).
pub fn pull_push_pad_plane(plane: &mut PlaneF32, valid: &[bool]) {
    let w = plane.width;
    let h = plane.height;
    let n = w * h;
    if w < 2 || h < 2 || valid.len() < n {
        return;
    }

    let mut pyr_rgb: Vec<(usize, usize, Vec<[f32; 4]>, Vec<f32>)> = Vec::new();
    let w0: Vec<f32> = valid.iter().map(|&v| if v { 1.0 } else { 0.0 }).collect();
    pyr_rgb.push((w, h, plane.pixels.clone(), w0));

    // Pull phase: weighted 2×2 downsampling all the way to 1×1
    while let Some(&(cw, ch, _, _)) = pyr_rgb.last() {
        if cw <= 1 && ch <= 1 {
            break;
        }
        let nw = cw.div_ceil(2).max(1);
        let nh = ch.div_ceil(2).max(1);
        let prev = &pyr_rgb[pyr_rgb.len() - 1];
        let mut next_px = vec![[0.0_f32; 4]; nw * nh];
        let mut next_w = vec![0.0_f32; nw * nh];

        for y in 0..nh {
            for x in 0..nw {
                let mut sum = [0.0_f32; 4];
                let mut wsum = 0.0_f32;
                for dy in 0..2 {
                    let sy = (y * 2 + dy).min(ch - 1);
                    for dx in 0..2 {
                        let sx = (x * 2 + dx).min(cw - 1);
                        let si = sy * cw + sx;
                        let wt = prev.3[si];
                        if wt > 1e-6 {
                            let p = prev.2[si];
                            for c in 0..4 {
                                sum[c] += p[c] * wt;
                            }
                            wsum += wt;
                        }
                    }
                }
                let di = y * nw + x;
                if wsum > 1e-6 {
                    let inv = 1.0 / wsum;
                    next_px[di] = [sum[0] * inv, sum[1] * inv, sum[2] * inv, sum[3] * inv];
                    next_w[di] = (wsum * 0.25).clamp(0.0, 1.0);
                }
            }
        }
        pyr_rgb.push((nw, nh, next_px, next_w));
    }

    // Push phase: coarse-to-fine bilinear upsampling blending into uncovered pixels
    for lvl in (0..pyr_rgb.len().saturating_sub(1)).rev() {
        let (cw, ch) = (pyr_rgb[lvl + 1].0, pyr_rgb[lvl + 1].1);
        let (fw, fh) = (pyr_rgb[lvl].0, pyr_rgb[lvl].1);
        let (fine_slice, coarse_slice) = pyr_rgb.split_at_mut(lvl + 1);
        let fine = &mut fine_slice[lvl];
        let coarse = &coarse_slice[0];

        for y in 0..fh {
            let fy = ((y as f32 + 0.5) * 0.5 - 0.5).clamp(0.0, (ch - 1) as f32);
            let cy0 = fy.floor() as usize;
            let cy1 = (cy0 + 1).min(ch - 1);
            let ty = fy - cy0 as f32;
            for x in 0..fw {
                let fi = y * fw + x;
                let alpha = fine.3[fi];
                if alpha >= 0.999 {
                    continue;
                }
                let fx = ((x as f32 + 0.5) * 0.5 - 0.5).clamp(0.0, (cw - 1) as f32);
                let cx0 = fx.floor() as usize;
                let cx1 = (cx0 + 1).min(cw - 1);
                let tx = fx - cx0 as f32;

                let c00 = coarse.2[cy0 * cw + cx0];
                let c10 = coarse.2[cy0 * cw + cx1];
                let c01 = coarse.2[cy1 * cw + cx0];
                let c11 = coarse.2[cy1 * cw + cx1];
                let mut up = [0.0_f32; 4];
                for c in 0..4 {
                    let top = c00[c] + (c10[c] - c00[c]) * tx;
                    let bot = c01[c] + (c11[c] - c01[c]) * tx;
                    up[c] = top + (bot - top) * ty;
                }
                let cur = fine.2[fi];
                for c in 0..4 {
                    fine.2[fi][c] = cur[c] * alpha + up[c] * (1.0 - alpha);
                }
                fine.3[fi] = 1.0;
            }
        }
    }

    if let Some((_, _, px, _)) = pyr_rgb.into_iter().next() {
        plane.pixels = px;
    }
}

/// Applies 3D across-seam copies + 8-neighbor BFS dilation (and optional infinite pull-push padding).
fn pad_baked_plane(
    plane: &mut PlaneF32,
    valid: &[bool],
    seam_pairs: &[(usize, usize)],
    dilation: &DilationMap,
    use_pull_push: bool,
) {
    // 1. Copy exact 3D-matched partner texels right across UV seam borders
    let mut seam_valid = valid.to_vec();
    for &(dst, src) in seam_pairs {
        if dst < plane.pixels.len() && src < plane.pixels.len() && !valid[dst] {
            plane.pixels[dst] = plane.pixels[src];
            seam_valid[dst] = true;
        }
    }
    // 2. Fill remaining nearby gutter texels via O(N) Chebyshev dilation (skipping seam-filled ones!)
    for i in 0..dilation.src.len() {
        if !seam_valid[i] {
            let s = dilation.src[i] as usize;
            if s < plane.pixels.len() {
                plane.pixels[i] = plane.pixels[s];
                seam_valid[i] = true;
            }
        }
    }
    // 3. Optional Kraus–Ertl MIP Pull-Push fills remaining far gutter to infinity
    if use_pull_push && seam_valid.iter().any(|&v| !v) {
        pull_push_pad_plane(plane, &seam_valid);
    }
}

// ============================================================================
// 4. 9-Map SAH-BVH Mesh Baker (High->Low Cage + Low-Poly Self-Bake)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeshBakeMapKind {
    TangentNormal,
    WorldNormal,
    AmbientOcclusion,
    BentNormal,
    Curvature,
    Thickness,
    Position,
    Height,
    MaterialId,
}

impl MeshBakeMapKind {
    pub const ALL: &'static [Self] = &[
        Self::TangentNormal,
        Self::WorldNormal,
        Self::AmbientOcclusion,
        Self::BentNormal,
        Self::Curvature,
        Self::Thickness,
        Self::Position,
        Self::Height,
        Self::MaterialId,
    ];

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
            "tangent_normal" | "normal" | "nrm" => Some(Self::TangentNormal),
            "world_normal" | "ws_normal" => Some(Self::WorldNormal),
            "ambient_occlusion" | "ao" => Some(Self::AmbientOcclusion),
            "bent_normal" | "bent" => Some(Self::BentNormal),
            "curvature" | "curv" => Some(Self::Curvature),
            "thickness" | "sss" => Some(Self::Thickness),
            "position" | "pos" => Some(Self::Position),
            "height" | "displacement" | "disp" => Some(Self::Height),
            "material_id" | "id" | "color_id" => Some(Self::MaterialId),
            _ => None,
        }
    }

    pub const fn slug(self) -> &'static str {
        match self {
            Self::TangentNormal => "normal",
            Self::WorldNormal => "world_normal",
            Self::AmbientOcclusion => "ao",
            Self::BentNormal => "bent_normal",
            Self::Curvature => "curvature",
            Self::Thickness => "thickness",
            Self::Position => "position",
            Self::Height => "height",
            Self::MaterialId => "id",
        }
    }

    pub const fn is_gray(self) -> bool {
        matches!(
            self,
            Self::AmbientOcclusion | Self::Curvature | Self::Thickness | Self::Height
        )
    }

    pub const fn is_srgb(self) -> bool {
        matches!(self, Self::MaterialId)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshBakeConfig {
    #[serde(default = "default_bake_dim")]
    pub width: u32,
    #[serde(default = "default_bake_dim")]
    pub height: u32,
    #[serde(default = "default_bake_maps")]
    pub maps: Vec<MeshBakeMapKind>,
    #[serde(default = "default_ao_samples")]
    pub ao_samples: u8,
    /// AO ray radius (`<= 0.0` auto-computes `0.25 * mesh_diag`).
    #[serde(default)]
    pub ao_radius: f32,
    #[serde(default = "default_thickness_samples")]
    pub thickness_samples: u8,
    /// Thickness normalization distance (`<= 0.0` auto-computes `0.65 * mesh_diag`).
    #[serde(default)]
    pub thickness_max_dist: f32,
    /// Cage extrusion distance for High->Low baking (`<= 0.0` auto-computes `0.03 * mesh_diag`).
    #[serde(default)]
    pub cage_distance: f32,
    #[serde(default = "default_padding_px")]
    pub padding_px: u32,
    #[serde(default = "default_true")]
    pub pull_push: bool,
    #[serde(default)]
    pub directx_y: bool,
    #[serde(default = "default_one")]
    pub curvature_strength: f32,
}

fn default_bake_dim() -> u32 {
    DEFAULT_BAKE_DIM
}
fn default_bake_maps() -> Vec<MeshBakeMapKind> {
    vec![
        MeshBakeMapKind::TangentNormal,
        MeshBakeMapKind::AmbientOcclusion,
        MeshBakeMapKind::Curvature,
        MeshBakeMapKind::Position,
    ]
}
fn default_ao_samples() -> u8 {
    DEFAULT_BAKE_AO_SAMPLES
}
fn default_thickness_samples() -> u8 {
    DEFAULT_BAKE_THICKNESS_SAMPLES
}
fn default_padding_px() -> u32 {
    DEFAULT_BAKE_PADDING_PX
}
fn default_true() -> bool {
    true
}
fn default_one() -> f32 {
    1.0
}

impl Default for MeshBakeConfig {
    fn default() -> Self {
        Self {
            width: DEFAULT_BAKE_DIM,
            height: DEFAULT_BAKE_DIM,
            maps: default_bake_maps(),
            ao_samples: DEFAULT_BAKE_AO_SAMPLES,
            ao_radius: 0.0,
            thickness_samples: DEFAULT_BAKE_THICKNESS_SAMPLES,
            thickness_max_dist: 0.0,
            cage_distance: 0.0,
            padding_px: DEFAULT_BAKE_PADDING_PX,
            pull_push: true,
            directx_y: false,
            curvature_strength: 1.0,
        }
    }
}

/// Complete set of baked mesh texture maps ready for Smart Masks, PBR rendering, or PNG export.
#[derive(Debug, Clone)]
pub struct BakedMeshMaps {
    pub width: usize,
    pub height: usize,
    pub coverage_ratio: f32,
    pub auto_unwrapped: bool,
    pub seam_count: usize,
    pub maps: BTreeMap<MeshBakeMapKind, Arc<PlaneF32>>,
}

impl BakedMeshMaps {
    /// Arranges all baked maps into a clean visual studio contact-sheet PNG for instant inspection.
    pub fn encode_contact_sheet_png(&self, cell_size: usize) -> ZStudioResult<Vec<u8>> {
        if self.maps.is_empty() {
            return Err(ZStudioError::invalid_arg(
                "cannot render contact sheet of empty mesh bake",
                "Request at least one bake map kind.",
            ));
        }
        let cell = cell_size.clamp(64, 512);
        let gap = 8usize;
        let count = self.maps.len();
        let cols = (count as f32).sqrt().ceil() as usize;
        let rows = count.div_ceil(cols);
        let out_w = cols * cell + (cols + 1) * gap;
        let out_h = rows * cell + (rows + 1) * gap;
        // Obsidian neutral background (#0a0a0b) honoring Zenko 60/30/10 visual discipline
        let mut rgba = vec![0u8; out_w * out_h * 4];
        for px in rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[10, 10, 11, 255]);
        }

        for (i, (&kind, plane)) in self.maps.iter().enumerate() {
            let c = i % cols;
            let r = i / cols;
            let ox = gap + c * (cell + gap);
            let oy = gap + r * (cell + gap);
            let is_srgb = kind.is_srgb();
            for y in 0..cell {
                let v = (y as f32 + 0.5) / cell as f32;
                let sy = ((v * plane.height as f32).floor() as usize).min(plane.height - 1);
                for x in 0..cell {
                    let u = (x as f32 + 0.5) / cell as f32;
                    let sx = ((u * plane.width as f32).floor() as usize).min(plane.width - 1);
                    let p = plane.pixels[sy * plane.width + sx];
                    let o = ((oy + y) * out_w + (ox + x)) * 4;
                    for k in 0..3 {
                        let v_lin = p[k].clamp(0.0, 1.0);
                        let enc = if is_srgb { linear_to_srgb(v_lin) } else { v_lin };
                        rgba[o + k] = (enc * 255.0 + 0.5) as u8;
                    }
                    rgba[o + 3] = 255;
                }
            }
        }
        RgbaImage::from_raw(out_w as u32, out_h as u32, rgba)?.encode_png()
    }
}

/// Deterministic golden-ratio RGB ID color per part/group index.
#[inline]
fn id_color_for_group(id: u32) -> [f32; 4] {
    let hue = ((id as f32) * 0.618_033_988_75).fract();
    let s = 0.72_f32;
    let v = 0.88_f32;
    let h6 = hue * 6.0;
    let sector = h6.floor() as i32 % 6;
    let f = h6 - h6.floor();
    let p = v * (1.0 - s);
    let q = v * (1.0 - s * f);
    let t = v * (1.0 - s * (1.0 - f));
    let (r, g, b) = match sector {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    [r, g, b, 1.0]
}

/// Projects a world-space normal into a vertex's MikkTSpace `(T, B, N)` tangent frame.
#[inline]
fn world_to_tangent_normal(
    world_n: Vec3,
    low_n: Vec3,
    tangent4: [f32; 4],
    directx_y: bool,
) -> [f32; 4] {
    let n = low_n.normalize();
    let t_raw = Vec3::new(tangent4[0], tangent4[1], tangent4[2]);
    let t_ortho = t_raw.sub(n.scale(n.dot(t_raw)));
    let (t, b) = if t_ortho.len_sq() > 1e-6 {
        let tn = t_ortho.normalize();
        let hand = if tangent4[3] < 0.0 { -1.0 } else { 1.0 };
        (tn, n.cross(tn).scale(hand))
    } else {
        build_onb(n)
    };
    let wn = world_n.normalize();
    let tx = wn.dot(t);
    let mut ty = wn.dot(b);
    if directx_y {
        ty = -ty;
    }
    let tz = wn.dot(n);
    let tn = Vec3::new(tx, ty, tz).normalize();
    [
        (tn.x * 0.5 + 0.5).clamp(0.0, 1.0),
        (tn.y * 0.5 + 0.5).clamp(0.0, 1.0),
        (tn.z * 0.5 + 0.5).clamp(0.0, 1.0),
        1.0,
    ]
}

/// Precomputes cosine-weighted Halton hemisphere local directions `(x, y, z)` once per bake pass
/// so per-texel AO/Thickness tracing rotates with 4 multiplies instead of calling `halton`/`sin_cos`/`sqrt` per ray.
fn build_hemisphere_halton_table(samples: usize) -> Vec<(f32, f32, f32)> {
    (0..samples)
        .map(|s| {
            let u1 = halton((s as u32) + 1, 2);
            let u2 = halton((s as u32) + 1, 3);
            let r = u1.sqrt();
            let (sp, cp) = (u2 * TAU).sin_cos();
            let z = (1.0 - u1).max(0.0).sqrt();
            (r * cp, r * sp, z)
        })
        .collect()
}

/// Bakes up to 9 production PBR mesh maps (`TangentNormal`, `WorldNormal`, `AmbientOcclusion`,
/// `BentNormal`, `Curvature`, `Thickness`, `Position`, `Height`, `MaterialId`) in parallel via
/// SAH-BVH raytracing + UV-Space `UvGBuffer` + 3D Across-Seam Padding + 8-Neighbor Dilation / Pull-Push!
pub fn bake_mesh_maps(
    low_poly: &RawMesh,
    high_poly: Option<&RawMesh>,
    face_ids: Option<&[u32]>,
    config: &MeshBakeConfig,
) -> ZStudioResult<BakedMeshMaps> {
    if low_poly.vertices.is_empty() || low_poly.indices.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "cannot bake empty 3D mesh",
            "Provide a non-empty triangle mesh.",
        ));
    }

    let w = config.width.clamp(MIN_BAKE_DIM, MAX_BAKE_DIM) as usize;
    let h = config.height.clamp(MIN_BAKE_DIM, MAX_BAKE_DIM) as usize;
    let (gbuf, eff_low) = UvGBuffer::rasterize(low_poly, w, h);
    let diag = gbuf.aabb_max.sub(gbuf.aabb_min).len_sq().sqrt().max(1e-4);
    let groups = WeldedVertexGroups::build(&eff_low.vertices, (diag * 1e-4).max(1e-5));
    let seams = detect_uv_seams(&eff_low, &groups);
    let seam_pairs = build_across_seam_pairs(&seams, &gbuf.valid, w, h, 3);
    let dilation = DilationMap::build(
        &gbuf.valid,
        w,
        h,
        if config.padding_px == 0 {
            None
        } else {
            Some(config.padding_px)
        },
    );

    bake_mesh_maps_precomputed(
        &eff_low,
        &gbuf,
        &seam_pairs,
        seams.len(),
        &dilation,
        high_poly,
        face_ids,
        config,
    )
}

/// Internal mesh-baker entrypoint reusing a caller-owned `UvGBuffer`, seam pairs, and `DilationMap`
/// (eliminates double rasterization, welding, seam detection, and BFS dilation in `compose_texture_stack`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn bake_mesh_maps_precomputed(
    eff_low: &RawMesh,
    gbuf: &UvGBuffer,
    seam_pairs: &[(usize, usize)],
    seam_count: usize,
    dilation: &DilationMap,
    high_poly: Option<&RawMesh>,
    face_ids: Option<&[u32]>,
    config: &MeshBakeConfig,
) -> ZStudioResult<BakedMeshMaps> {
    let w = gbuf.width;
    let h = gbuf.height;
    let n = w * h;
    let diag = gbuf.aabb_max.sub(gbuf.aabb_min).len_sq().sqrt().max(1e-4);

    let source_mesh = high_poly.unwrap_or(eff_low);
    let has_high_poly = high_poly.is_some();
    let requested: Vec<MeshBakeMapKind> = if config.maps.is_empty() {
        default_bake_maps()
    } else {
        config.maps.clone()
    };
    let want = |k: MeshBakeMapKind| requested.contains(&k);
    let need_cage = has_high_poly
        && (want(MeshBakeMapKind::TangentNormal)
            || want(MeshBakeMapKind::WorldNormal)
            || want(MeshBakeMapKind::Height)
            || want(MeshBakeMapKind::Curvature));
    let need_bent = want(MeshBakeMapKind::BentNormal);
    let need_ao_or_bent = want(MeshBakeMapKind::AmbientOcclusion) || need_bent;
    let need_thickness = want(MeshBakeMapKind::Thickness);

    // Only build the SAH-BVH when at least one raytraced map (Cage, AO/BentNormal, Thickness) is requested!
    let bvh_opt = (need_cage || need_ao_or_bent || need_thickness)
        .then(|| MeshBvh::from_raw_mesh(source_mesh));
    let cage_dist = if config.cage_distance > 1e-5 {
        config.cage_distance
    } else {
        (diag * 0.03).max(0.01)
    };
    let ao_radius = if config.ao_radius > 1e-5 {
        config.ao_radius
    } else {
        (diag * 0.28).max(0.05)
    };
    let thick_max = if config.thickness_max_dist > 1e-5 {
        config.thickness_max_dist
    } else {
        (diag * 0.65).max(0.1)
    };
    let ao_samples = config.ao_samples.clamp(4, 64);
    let thick_samples = config.thickness_samples.clamp(4, 48);
    let curv_scale = config.curvature_strength.clamp(0.1, 8.0);
    let directx_y = config.directx_y;
    let span_xyz = gbuf
        .aabb_max
        .sub(gbuf.aabb_min)
        .max(Vec3::splat(1e-5));

    // Precompute High->Low cage hits once in parallel if requested by any map
    let cage_hits: Vec<(Vec3, Vec3, f32)> = if need_cage
        && let Some(ref bvh) = bvh_opt
    {
        par_fill_indexed(n, (Vec3::ZERO, Vec3::UP, 0.0), |idx| {
            if !gbuf.valid[idx] {
                return (Vec3::ZERO, Vec3::UP, 0.0);
            }
            let lp = gbuf.pos[idx];
            let ln = gbuf.normal[idx];
            let cn = gbuf.cage_normal[idx];
            let ray_orig = lp.add(cn.scale(cage_dist));
            let ray_dir = cn.scale(-1.0);
            if let Some(hit) = bvh.intersect_ray_closest(ray_orig, ray_dir, 0.0, cage_dist * 2.5) {
                let signed_h = hit.pos.sub(lp).dot(ln);
                let hn = if hit.normal.dot(ln) < 0.0 {
                    hit.normal.scale(-1.0)
                } else {
                    hit.normal
                };
                (hit.pos, hn, signed_h)
            } else if let Some((_, cp, cn_hp, _)) = bvh.closest_point(lp) {
                let signed_h = cp.sub(lp).dot(ln);
                let hn = if cn_hp.dot(ln) < 0.0 {
                    cn_hp.scale(-1.0)
                } else {
                    cn_hp
                };
                (cp, hn, signed_h)
            } else {
                (lp, ln, 0.0)
            }
        })
    } else {
        Vec::new()
    };

    // Precompute coupled AO + BentNormal (+ fused Thickness when both requested!) in a single
    // parallel pass sharing ONB construction and tangent-basis rotation per valid texel!
    let (ao_bent, thickness_vals): (Vec<(f32, Vec3)>, Vec<f32>) = if (need_ao_or_bent || need_thickness)
        && let Some(ref bvh) = bvh_opt
    {
        if need_ao_or_bent && need_thickness {
            let ao_hemi = build_hemisphere_halton_table(usize::from(ao_samples));
            let th_hemi = build_hemisphere_halton_table(usize::from(thick_samples));
            let ao_ref: &[(f32, f32, f32)] = &ao_hemi;
            let th_ref: &[(f32, f32, f32)] = &th_hemi;
            let inv_ao_samples = 1.0 / f32::from(ao_samples);
            let inv_thick_max = 1.0 / thick_max;
            let inv_thick_samples = 1.0 / f32::from(thick_samples);
            let fused = par_fill_indexed(n, (1.0_f32, Vec3::UP, 1.0_f32), |idx| {
                if !gbuf.valid[idx] {
                    return (1.0, Vec3::UP, 1.0);
                }
                let px = (idx % w) as u32;
                let py = (idx / w) as u32;
                let (origin_p, nrm) = if need_cage {
                    (cage_hits[idx].0, cage_hits[idx].1)
                } else {
                    (gbuf.pos[idx], gbuf.normal[idx])
                };
                let (t_ax, b_ax) = build_onb(nrm);
                let seed = hash_pixel_seed(px, py, 0xB4A0);
                let (sr, cr) = (((seed & 0xFFFF) as f32 * (1.0 / 65536.0)) * TAU).sin_cos();
                let rt_ax = t_ax.scale(cr).add(b_ax.scale(sr));
                let rb_ax = b_ax.scale(cr).sub(t_ax.scale(sr));

                let ao_origin = origin_p.add(nrm.scale(RAY_EPSILON * 16.0));
                let mut open = 0.0_f32;
                let mut bent_acc = Vec3::ZERO;
                for &(lx, ly, lz) in ao_ref {
                    let dir = rt_ax.scale(lx).add(rb_ax.scale(ly)).add(nrm.scale(lz));
                    if !bvh.intersect_any(ao_origin, dir, RAY_EPSILON * 4.0, ao_radius) {
                        open += 1.0;
                        if need_bent {
                            bent_acc = bent_acc.add(dir);
                        }
                    }
                }
                let ao_val = (open * inv_ao_samples).clamp(0.0, 1.0);
                let bent = if need_bent && bent_acc.len_sq() > 1e-6 {
                    bent_acc.normalize()
                } else {
                    nrm
                };

                // Reuse the exact same rotated tangent plane `(rt_ax, rb_ax)` with flipped normal `-nrm`!
                let inv_n = nrm.scale(-1.0);
                let th_origin = origin_p.add(inv_n.scale(RAY_EPSILON * 24.0));
                let mut dist_sum = 0.0_f32;
                for &(lx, ly, lz) in th_ref {
                    let dir = rt_ax.scale(lx).add(rb_ax.scale(ly)).add(inv_n.scale(lz));
                    let d = bvh
                        .intersect_ray_closest_t(th_origin, dir, RAY_EPSILON * 8.0, thick_max)
                        .unwrap_or(thick_max);
                    dist_sum += (d * inv_thick_max).clamp(0.0, 1.0);
                }
                let thick_val = (dist_sum * inv_thick_samples).clamp(0.0, 1.0);
                (ao_val, bent, thick_val)
            });
            let mut ao_out = Vec::with_capacity(n);
            let mut th_out = Vec::with_capacity(n);
            for (ao, bent, th) in fused {
                ao_out.push((ao, bent));
                th_out.push(th);
            }
            (ao_out, th_out)
        } else if need_ao_or_bent {
            let hemi_table = build_hemisphere_halton_table(usize::from(ao_samples));
            let hemi_ref: &[(f32, f32, f32)] = &hemi_table;
            let inv_ao_samples = 1.0 / f32::from(ao_samples);
            let ao_out = par_fill_indexed(n, (1.0, Vec3::UP), |idx| {
                if !gbuf.valid[idx] {
                    return (1.0, Vec3::UP);
                }
                let px = (idx % w) as u32;
                let py = (idx / w) as u32;
                let (origin_p, nrm) = if need_cage {
                    (cage_hits[idx].0, cage_hits[idx].1)
                } else {
                    (gbuf.pos[idx], gbuf.normal[idx])
                };
                let bias_origin = origin_p.add(nrm.scale(RAY_EPSILON * 16.0));
                let (t_ax, b_ax) = build_onb(nrm);
                let seed = hash_pixel_seed(px, py, 0xB4A0);
                let (sr, cr) = (((seed & 0xFFFF) as f32 * (1.0 / 65536.0)) * TAU).sin_cos();
                let rt_ax = t_ax.scale(cr).add(b_ax.scale(sr));
                let rb_ax = b_ax.scale(cr).sub(t_ax.scale(sr));
                let mut open = 0.0_f32;
                let mut bent_acc = Vec3::ZERO;
                for &(lx, ly, lz) in hemi_ref {
                    let dir = rt_ax.scale(lx).add(rb_ax.scale(ly)).add(nrm.scale(lz));
                    if !bvh.intersect_any(bias_origin, dir, RAY_EPSILON * 4.0, ao_radius) {
                        open += 1.0;
                        if need_bent {
                            bent_acc = bent_acc.add(dir);
                        }
                    }
                }
                let ao_val = (open * inv_ao_samples).clamp(0.0, 1.0);
                let bent = if need_bent && bent_acc.len_sq() > 1e-6 {
                    bent_acc.normalize()
                } else {
                    nrm
                };
                (ao_val, bent)
            });
            (ao_out, Vec::new())
        } else {
            let hemi_table = build_hemisphere_halton_table(usize::from(thick_samples));
            let hemi_ref: &[(f32, f32, f32)] = &hemi_table;
            let inv_thick_max = 1.0 / thick_max;
            let inv_thick_samples = 1.0 / f32::from(thick_samples);
            let th_out = par_fill_indexed(n, 1.0, |idx| {
                if !gbuf.valid[idx] {
                    return 1.0;
                }
                let px = (idx % w) as u32;
                let py = (idx / w) as u32;
                let (origin_p, nrm) = if need_cage {
                    (cage_hits[idx].0, cage_hits[idx].1)
                } else {
                    (gbuf.pos[idx], gbuf.normal[idx])
                };
                let inv_n = nrm.scale(-1.0);
                let bias_origin = origin_p.add(inv_n.scale(RAY_EPSILON * 24.0));
                let (t_ax, b_ax) = build_onb(inv_n);
                let seed = hash_pixel_seed(px, py, 0x741C);
                let (sr, cr) = (((seed & 0xFFFF) as f32 * (1.0 / 65536.0)) * TAU).sin_cos();
                let rt_ax = t_ax.scale(cr).add(b_ax.scale(sr));
                let rb_ax = b_ax.scale(cr).sub(t_ax.scale(sr));
                let mut dist_sum = 0.0_f32;
                for &(lx, ly, lz) in hemi_ref {
                    let dir = rt_ax.scale(lx).add(rb_ax.scale(ly)).add(inv_n.scale(lz));
                    let d = bvh
                        .intersect_ray_closest_t(bias_origin, dir, RAY_EPSILON * 8.0, thick_max)
                        .unwrap_or(thick_max);
                    dist_sum += (d * inv_thick_max).clamp(0.0, 1.0);
                }
                (dist_sum * inv_thick_samples).clamp(0.0, 1.0)
            });
            (Vec::new(), th_out)
        }
    } else {
        (Vec::new(), Vec::new())
    };

    let mut unpadded: Vec<(MeshBakeMapKind, PlaneF32)> = Vec::with_capacity(requested.len());

    for &kind in &requested {
        let pixels = match kind {
            MeshBakeMapKind::TangentNormal => {
                par_fill_indexed(n, [0.5, 0.5, 1.0, 1.0], |idx| {
                    if !gbuf.valid[idx] {
                        return [0.5, 0.5, 1.0, 1.0];
                    }
                    let world_n = if need_cage {
                        cage_hits[idx].1
                    } else {
                        gbuf.normal[idx]
                    };
                    world_to_tangent_normal(
                        world_n,
                        gbuf.normal[idx],
                        gbuf.tangent[idx],
                        directx_y,
                    )
                })
            }
            MeshBakeMapKind::WorldNormal => {
                par_fill_indexed(n, [0.5, 1.0, 0.5, 1.0], |idx| {
                    if !gbuf.valid[idx] {
                        return [0.5, 1.0, 0.5, 1.0];
                    }
                    let wn = if need_cage {
                        cage_hits[idx].1
                    } else {
                        gbuf.normal[idx]
                    };
                    [
                        (wn.x * 0.5 + 0.5).clamp(0.0, 1.0),
                        (wn.y * 0.5 + 0.5).clamp(0.0, 1.0),
                        (wn.z * 0.5 + 0.5).clamp(0.0, 1.0),
                        1.0,
                    ]
                })
            }
            MeshBakeMapKind::AmbientOcclusion => {
                ao_bent.iter().map(|&(v, _)| [v, v, v, 1.0]).collect()
            }
            MeshBakeMapKind::BentNormal => ao_bent
                .iter()
                .map(|&(_, bn)| {
                    [
                        (bn.x * 0.5 + 0.5).clamp(0.0, 1.0),
                        (bn.y * 0.5 + 0.5).clamp(0.0, 1.0),
                        (bn.z * 0.5 + 0.5).clamp(0.0, 1.0),
                        1.0,
                    ]
                })
                .collect(),
            MeshBakeMapKind::Curvature => {
                par_fill_indexed(n, [0.5, 0.5, 0.5, 1.0], |idx| {
                    if !gbuf.valid[idx] {
                        return [0.5, 0.5, 0.5, 1.0];
                    }
                    let mut k: f32 = gbuf.vertex_curvature[idx] * 0.55 * curv_scale;
                    if need_cage {
                        let x = idx % w;
                        let y = idx / w;
                        let xm = if x > 0 && gbuf.valid[idx - 1] { idx - 1 } else { idx };
                        let xp = if x + 1 < w && gbuf.valid[idx + 1] { idx + 1 } else { idx };
                        let ym = if y > 0 && gbuf.valid[idx - w] { idx - w } else { idx };
                        let yp = if y + 1 < h && gbuf.valid[idx + w] { idx + w } else { idx };
                        let tn_xm = world_to_tangent_normal(
                            cage_hits[xm].1,
                            gbuf.normal[xm],
                            gbuf.tangent[xm],
                            false,
                        );
                        let tn_xp = world_to_tangent_normal(
                            cage_hits[xp].1,
                            gbuf.normal[xp],
                            gbuf.tangent[xp],
                            false,
                        );
                        let tn_ym = world_to_tangent_normal(
                            cage_hits[ym].1,
                            gbuf.normal[ym],
                            gbuf.tangent[ym],
                            false,
                        );
                        let tn_yp = world_to_tangent_normal(
                            cage_hits[yp].1,
                            gbuf.normal[yp],
                            gbuf.tangent[yp],
                            false,
                        );
                        let dnx = (tn_xp[0] - tn_xm[0]) * 2.0;
                        let dny = (tn_yp[1] - tn_ym[1]) * 2.0;
                        k += (dnx + dny) * 2.0 * curv_scale;
                    }
                    let mapped = (0.5_f32 + 0.5_f32 * k.tanh()).clamp(0.0, 1.0);
                    [mapped, mapped, mapped, 1.0]
                })
            }
            MeshBakeMapKind::Thickness => {
                thickness_vals.iter().map(|&v| [v, v, v, 1.0]).collect()
            }
            MeshBakeMapKind::Position => {
                par_fill_indexed(n, [0.5, 0.5, 0.5, 1.0], |idx| {
                    if !gbuf.valid[idx] {
                        return [0.5, 0.5, 0.5, 1.0];
                    }
                    let rel = gbuf.pos[idx].sub(gbuf.aabb_min);
                    [
                        (rel.x / span_xyz.x).clamp(0.0, 1.0),
                        (rel.y / span_xyz.y).clamp(0.0, 1.0),
                        (rel.z / span_xyz.z).clamp(0.0, 1.0),
                        1.0,
                    ]
                })
            }
            MeshBakeMapKind::Height => {
                par_fill_indexed(n, [0.5, 0.5, 0.5, 1.0], |idx| {
                    if !gbuf.valid[idx] {
                        return [0.5, 0.5, 0.5, 1.0];
                    }
                    let h_norm = if need_cage {
                        (0.5_f32 + cage_hits[idx].2 / (2.0_f32 * cage_dist)).clamp(0.0, 1.0)
                    } else {
                        let y_rel = (gbuf.pos[idx].y - gbuf.aabb_min.y) / span_xyz.y;
                        y_rel.clamp(0.0, 1.0)
                    };
                    [h_norm, h_norm, h_norm, 1.0]
                })
            }
            MeshBakeMapKind::MaterialId => {
                par_fill_indexed(n, [0.0, 0.0, 0.0, 1.0], |idx| {
                    if !gbuf.valid[idx] {
                        return [0.0, 0.0, 0.0, 1.0];
                    }
                    let ti = gbuf.tri_index[idx] as usize;
                    let id = face_ids
                        .and_then(|ids| ids.get(ti).copied())
                        .unwrap_or_else(|| {
                            let nrm = gbuf.normal[idx];
                            if nrm.y > 0.707 {
                                1
                            } else if nrm.y < -0.707 {
                                2
                            } else if nrm.x.abs() > nrm.z.abs() {
                                if nrm.x >= 0.0 { 3 } else { 4 }
                            } else if nrm.z >= 0.0 {
                                5
                            } else {
                                6
                            }
                        });
                    id_color_for_group(id)
                })
            }
        };

        unpadded.push((
            kind,
            PlaneF32 {
                width: w,
                height: h,
                pixels,
                is_gray: kind.is_gray(),
            },
        ));
    }

    // Pad all baked maps in parallel across cores (across-seam + BFS dilation + MIP pull-push)!
    let pull_push = config.pull_push;
    let valid_ref: &[bool] = &gbuf.valid;
    std::thread::scope(|s| {
        for (_, plane) in &mut unpadded {
            s.spawn(move || {
                pad_baked_plane(plane, valid_ref, seam_pairs, dilation, pull_push);
            });
        }
    });

    let mut maps = BTreeMap::new();
    for (kind, plane) in unpadded {
        maps.insert(kind, Arc::new(plane));
    }

    Ok(BakedMeshMaps {
        width: w,
        height: h,
        coverage_ratio: gbuf.coverage_ratio(),
        auto_unwrapped: gbuf.auto_unwrapped,
        seam_count,
        maps,
    })
}

// ============================================================================
// 5. 0.1 mm CSR Spot-Welded Height Displacement (Zero UV Seam Cracking!)
// ============================================================================

/// Displaces a `RawMesh` geometrically along welded outward normals using a `Texture2D` height map,
/// spot-welding coincident 3D vertices within `weld_eps` (`<= 0.0` defaults to `0.1 mm = 1e-4`)
/// via flat CSR groups so split UV seams NEVER crack apart! Recomputes smooth normals afterward.
pub fn displace_mesh_by_height_map(
    mesh: &mut RawMesh,
    height_map: &Texture2D,
    strength: f32,
    midlevel: f32,
    weld_eps: f32,
) {
    if mesh.vertices.is_empty() || mesh.indices.is_empty() || strength.abs() <= 1e-6 {
        return;
    }
    let eps = if weld_eps > 0.0 {
        weld_eps
    } else {
        DEFAULT_SPOT_WELD_EPS
    };
    let groups = WeldedVertexGroups::build(&mesh.vertices, eps);
    let cage_n = compute_welded_cage_normals(mesh, &groups);

    // Average sampled height & welded normal across all UV-split twins in each 3D group!
    for gid in 0..groups.num_groups {
        let slice = groups.group_slice(gid);
        if slice.is_empty() {
            continue;
        }
        let mut h_sum = 0.0_f32;
        let mut n_sum = Vec3::ZERO;
        for &vi in slice {
            let v = mesh.vertices[vi as usize];
            h_sum += height_map.sample_bilinear(v.uv)[0];
            n_sum = n_sum.add(cage_n[vi as usize]);
        }
        let avg_h = h_sum / (slice.len() as f32);
        let avg_n = if n_sum.len_sq() > 1e-6 {
            n_sum.normalize()
        } else {
            Vec3::UP
        };
        let delta = avg_n.scale((avg_h - midlevel) * strength);
        for &vi in slice {
            mesh.vertices[vi as usize].pos = mesh.vertices[vi as usize].pos.add(delta);
        }
    }

    // Recompute smooth area-weighted vertex normals across welded groups (keeps silhouette smooth)
    let mut group_n = vec![Vec3::ZERO; groups.num_groups];
    for &[i0, i1, i2] in &mesh.indices {
        let (Some(&v0), Some(&v1), Some(&v2)) = (
            mesh.vertices.get(i0 as usize),
            mesh.vertices.get(i1 as usize),
            mesh.vertices.get(i2 as usize),
        ) else {
            continue;
        };
        let cross = v1.pos.sub(v0.pos).cross(v2.pos.sub(v0.pos));
        if cross.len_sq() <= 1e-12 {
            continue;
        }
        for idx in [i0 as usize, i1 as usize, i2 as usize] {
            let g = groups.vert_to_group[idx] as usize;
            group_n[g] = group_n[g].add(cross);
        }
    }
    for (vi, v) in mesh.vertices.iter_mut().enumerate() {
        let gn = group_n[groups.vert_to_group[vi] as usize];
        if gn.len_sq() > 1e-10 {
            v.normal = gn.normalize();
        }
    }
}

/// Convenience wrapper displacing a `RawMesh` using a cooked procedural `PlaneF32` height map.
pub fn displace_mesh_by_plane(
    mesh: &mut RawMesh,
    height_plane: &PlaneF32,
    strength: f32,
    midlevel: f32,
    weld_eps: f32,
) {
    let tex = height_plane.to_texture2d();
    displace_mesh_by_height_map(mesh, &tex, strength, midlevel, weld_eps);
}
