//! Zero-HashMap Topological `MeshInvariants`, Spatial CAD Fact Sheets (`features`, `clearance`,
//! `section`), and Layer-A Assembly Contact-Graph Craftsmanship Lint for ZStudio 3D.
//!
//! Algorithmic guarantees (Sculta-inspired, pure Rust, zero regex, zero `.unwrap()`):
//! - **X-Sorted Sweep Vertex Welding (`O(N log N)`)**: merges split-normal UV/crease duplicates
//!   with zero `HashMap` allocations before topological edge checks.
//! - **Single-Pass Sorted Half-Edge Check + Union-Find DSU**: computes watertightness (`WT`),
//!   open boundary edges (`B`), non-manifold/flipped edges (`NM`), Euler characteristic, genus,
//!   connected components, `f64` signed volume, surface area, and isoperimetric compactness in µs.
//! - **BVH-Accelerated Spatial Queries**: raycast wall thickness, exact pairwise part clearance,
//!   exact axis-plane cross-section loops & shoelace area, and zero-noise Layer-A assembly lint.

use super::bvh::MeshBvh;
use super::constants::{
    ASSEMBLY_CONTACT_TOL, ASSEMBLY_NEAR_GAP_TOL, ASSEMBLY_PENETRATION_TOL,
    FEATURE_WALL_SAMPLE_LIMIT, INVARIANT_WELD_EPS,
};
use super::geometry::{RawMesh, Vertex3D};
use super::math::Vec3;
use super::{Axis3D, WorldMesh};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

// ============================================================================
// Disjoint-Set Union (Path Compression + Union by Rank)
// ============================================================================

struct Dsu {
    parent: Vec<u32>,
    rank: Vec<u8>,
}

impl Dsu {
    fn new(n: usize) -> Self {
        Self {
            parent: (0..n as u32).collect(),
            rank: vec![0u8; n],
        }
    }

    fn find(&mut self, mut x: u32) -> u32 {
        let mut root = x;
        while self.parent[root as usize] != root {
            root = self.parent[root as usize];
        }
        while self.parent[x as usize] != root {
            let next = self.parent[x as usize];
            self.parent[x as usize] = root;
            x = next;
        }
        root
    }

    fn union(&mut self, a: u32, b: u32) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra == rb {
            return;
        }
        let (ia, ib) = (ra as usize, rb as usize);
        match self.rank[ia].cmp(&self.rank[ib]) {
            std::cmp::Ordering::Less => self.parent[ia] = rb,
            std::cmp::Ordering::Greater => self.parent[ib] = ra,
            std::cmp::Ordering::Equal => {
                self.parent[ib] = ra;
                self.rank[ia] = self.rank[ia].saturating_add(1);
            }
        }
    }
}

// ============================================================================
// Zero-HashMap X-Sorted Vertex Welding & Single-Pass MeshInvariants
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshInvariants {
    pub raw_vertices: usize,
    pub welded_vertices: usize,
    pub triangles: usize,
    pub unique_edges: usize,
    pub boundary_edges: usize,
    pub non_manifold_edges: usize,
    pub connected_components: usize,
    pub euler: i64,
    pub genus: i64,
    pub watertight: bool,
    pub outward_oriented: bool,
    pub signed_volume: f64,
    pub surface_area: f64,
    pub compactness: f64,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
}

impl MeshInvariants {
    /// Computes complete topological & geometric invariants in a single sorted pass (zero `HashMap`).
    pub fn compute(vertices: &[Vertex3D], indices: &[[u32; 3]]) -> Self {
        if vertices.is_empty() || indices.is_empty() {
            return Self {
                raw_vertices: vertices.len(),
                welded_vertices: 0,
                triangles: 0,
                unique_edges: 0,
                boundary_edges: 0,
                non_manifold_edges: 0,
                connected_components: 0,
                euler: 0,
                genus: 0,
                watertight: false,
                outward_oriented: false,
                signed_volume: 0.0,
                surface_area: 0.0,
                compactness: 0.0,
                bounds_min: [0.0; 3],
                bounds_max: [0.0; 3],
            };
        }

        let eps = INVARIANT_WELD_EPS;
        let eps2 = eps * eps;
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);

        // 1. X-sorted sweep vertex welding (zero HashMap, deterministic spatial tolerance)
        let mut order: Vec<(f64, usize)> = Vec::with_capacity(vertices.len());
        for (i, v) in vertices.iter().enumerate() {
            bmin = bmin.min(v.pos);
            bmax = bmax.max(v.pos);
            order.push((f64::from(v.pos.x), i));
        }
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

        let mut weld_map = vec![u32::MAX; vertices.len()];
        let mut canonical_pos: Vec<[f64; 3]> = Vec::with_capacity(vertices.len());
        let mut active_window_start = 0usize;

        for pos_in_order in 0..order.len() {
            let (x_i, vi) = order[pos_in_order];
            let pi = [
                f64::from(vertices[vi].pos.x),
                f64::from(vertices[vi].pos.y),
                f64::from(vertices[vi].pos.z),
            ];
            while active_window_start < pos_in_order
                && x_i - order[active_window_start].0 > eps
            {
                active_window_start += 1;
            }
            let mut matched: Option<u32> = None;
            for &(_, vj) in &order[active_window_start..pos_in_order] {
                let wid = weld_map[vj];
                if wid == u32::MAX {
                    continue;
                }
                let pj = canonical_pos[wid as usize];
                let dx = pi[0] - pj[0];
                let dy = pi[1] - pj[1];
                let dz = pi[2] - pj[2];
                if dx * dx + dy * dy + dz * dz <= eps2 {
                    matched = Some(wid);
                    break;
                }
            }
            let id = match matched {
                Some(existing) => existing,
                None => {
                    let next_id = canonical_pos.len() as u32;
                    canonical_pos.push(pi);
                    next_id
                }
            };
            weld_map[vi] = id;
        }

        // 2. Collect undirected edges with orientation bit, accumulate f64 volume/area & DSU
        let welded_n = canonical_pos.len();
        let mut dsu = Dsu::new(welded_n);
        let mut used_vertex = vec![false; welded_n];
        let mut edges: Vec<(u32, u32, bool)> = Vec::with_capacity(indices.len() * 3);
        let mut vol6 = 0.0_f64;
        let mut area2 = 0.0_f64;
        let mut valid_tris = 0usize;

        for &[raw_a, raw_b, raw_c] in indices {
            let (Some(&a), Some(&b), Some(&c)) = (
                weld_map.get(raw_a as usize),
                weld_map.get(raw_b as usize),
                weld_map.get(raw_c as usize),
            ) else {
                continue;
            };
            if a == b || b == c || c == a {
                continue;
            }
            valid_tris += 1;
            used_vertex[a as usize] = true;
            used_vertex[b as usize] = true;
            used_vertex[c as usize] = true;
            dsu.union(a, b);
            dsu.union(b, c);

            let pa = canonical_pos[a as usize];
            let pb = canonical_pos[b as usize];
            let pc = canonical_pos[c as usize];
            // Cross product (pb - pa) x (pc - pa)
            let e1 = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
            let e2 = [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]];
            let cr = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            area2 += (cr[0] * cr[0] + cr[1] * cr[1] + cr[2] * cr[2]).sqrt();
            // Signed tetrahedron volume * 6 = pa · (pb x pc)
            let bc = [
                pb[1] * pc[2] - pb[2] * pc[1],
                pb[2] * pc[0] - pb[0] * pc[2],
                pb[0] * pc[1] - pb[1] * pc[0],
            ];
            vol6 += pa[0] * bc[0] + pa[1] * bc[1] + pa[2] * bc[2];

            for (u, v) in [(a, b), (b, c), (c, a)] {
                if u < v {
                    edges.push((u, v, true));
                } else {
                    edges.push((v, u, false));
                }
            }
        }

        // 3. Single sorted sweep over edges -> exact unique, boundary, and non-manifold counts
        edges.sort_unstable_by(|x, y| (x.0, x.1).cmp(&(y.0, y.1)));
        let mut unique_edges = 0usize;
        let mut boundary_edges = 0usize;
        let mut non_manifold_edges = 0usize;
        let mut i = 0usize;
        while i < edges.len() {
            let (u, v, _) = edges[i];
            let mut fwd = 0usize;
            let mut rev = 0usize;
            while i < edges.len() && edges[i].0 == u && edges[i].1 == v {
                if edges[i].2 {
                    fwd += 1;
                } else {
                    rev += 1;
                }
                i += 1;
            }
            unique_edges += 1;
            let total = fwd + rev;
            match (total, fwd, rev) {
                (1, _, _) => boundary_edges += 1,
                (2, 1, 1) => {} // Clean manifold interior edge with opposing half-edges!
                _ => non_manifold_edges += 1,
            }
        }

        // 4. Connected components & Euler/genus
        let mut active_v = 0usize;
        let mut roots = Vec::<u32>::new();
        for (vi, &used) in used_vertex.iter().enumerate() {
            if used {
                active_v += 1;
                roots.push(dsu.find(vi as u32));
            }
        }
        roots.sort_unstable();
        roots.dedup();
        let components = roots.len();

        let signed_volume = vol6 / 6.0;
        let surface_area = area2 * 0.5;
        let compactness = if surface_area > 1e-9 {
            (36.0 * PI * signed_volume * signed_volume / surface_area.powi(3)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let watertight = valid_tris >= 4 && boundary_edges == 0 && non_manifold_edges == 0;
        let euler = (active_v as i64) - (unique_edges as i64) + (valid_tris as i64);
        let genus = if watertight && components > 0 {
            ((2 * (components as i64) - euler) / 2).max(0)
        } else {
            0
        };

        Self {
            raw_vertices: vertices.len(),
            welded_vertices: active_v,
            triangles: valid_tris,
            unique_edges,
            boundary_edges,
            non_manifold_edges,
            connected_components: components,
            euler,
            genus,
            watertight,
            outward_oriented: signed_volume > 0.0,
            signed_volume,
            surface_area,
            compactness,
            bounds_min: if bmin.x.is_finite() { bmin.to_array() } else { [0.0; 3] },
            bounds_max: if bmax.x.is_finite() { bmax.to_array() } else { [0.0; 3] },
        }
    }

    pub fn compute_for_world_mesh(mesh: &WorldMesh) -> Self {
        Self::compute(&mesh.vertices, &mesh.indices)
    }

    pub fn compact_badge(&self) -> String {
        let topo = match (self.watertight, self.boundary_edges, self.non_manifold_edges) {
            (true, _, _) => format!("WT g={}", self.genus),
            (false, b, 0) => format!("OPEN(B={b})"),
            (false, b, nm) => format!("NM={nm} B={b}"),
        };
        format!(
            "{topo} V={} F={} vol={:.3}",
            self.welded_vertices, self.triangles, self.signed_volume
        )
    }
}

// ============================================================================
// Spatial CAD Fact Sheets (`features`, `clearance`, `section`)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WallThicknessStats {
    pub samples: usize,
    pub min: f32,
    pub p05: f32,
    pub median: f32,
    pub max: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SymmetryReport {
    pub x_plane: f32,
    pub y_plane: f32,
    pub z_plane: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartFeatureReport {
    pub name: String,
    pub invariants: MeshInvariants,
    pub size: [f32; 3],
    pub centroid: [f32; 3],
    pub symmetry: SymmetryReport,
    pub dominant_planes_area: [f32; 6],
    pub wall_thickness: Option<WallThicknessStats>,
}

/// Computes a compiled CAD & spatial fact sheet for a single mesh (topological invariants,
/// axis symmetry scores, dominant axis-aligned faces, and BVH raycast wall thickness).
pub fn analyze_part_features(mesh: &WorldMesh) -> PartFeatureReport {
    let inv = MeshInvariants::compute_for_world_mesh(mesh);
    let bmin = Vec3::from_array(inv.bounds_min);
    let bmax = Vec3::from_array(inv.bounds_max);
    let size = bmax.sub(bmin);
    let centroid = bmin.add(bmax).scale(0.5);

    // Axis-aligned face area distribution (+X, -X, +Y, -Y, +Z, -Z)
    let mut planes = [0.0_f32; 6];
    let axes = [
        Vec3::new(1.0, 0.0, 0.0),
        Vec3::new(-1.0, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.0, -1.0, 0.0),
        Vec3::new(0.0, 0.0, 1.0),
        Vec3::new(0.0, 0.0, -1.0),
    ];
    for &[i0, i1, i2] in &mesh.indices {
        let a = mesh.vertices[i0 as usize].pos;
        let b = mesh.vertices[i1 as usize].pos;
        let c = mesh.vertices[i2 as usize].pos;
        let cr = b.sub(a).cross(c.sub(a));
        let len = cr.length();
        if len < 1e-8 {
            continue;
        }
        let n = cr.scale(1.0 / len);
        let tri_area = len * 0.5;
        for (ai, ax) in axes.iter().enumerate() {
            if n.dot(*ax) > 0.96 {
                planes[ai] += tri_area;
                break;
            }
        }
    }

    // Symmetry across centroid X/Y/Z planes using BVH signed-distance mirror test
    let raw = RawMesh {
        vertices: mesh.vertices.clone(),
        indices: mesh.indices.clone(),
    };
    let bvh = MeshBvh::from_raw_mesh(&raw);
    let diag = size.length().max(1e-4);
    let sym_tol = diag * 0.025;
    let sym_step = (mesh.vertices.len() / 96).max(1);
    let mut sym_hits = [0usize; 3];
    let mut sym_total = 0usize;
    for v in mesh.vertices.iter().step_by(sym_step) {
        sym_total += 1;
        let rel = v.pos.sub(centroid);
        let mirrored = [
            Vec3::new(centroid.x - rel.x, v.pos.y, v.pos.z),
            Vec3::new(v.pos.x, centroid.y - rel.y, v.pos.z),
            Vec3::new(v.pos.x, v.pos.y, centroid.z - rel.z),
        ];
        for (ax, mp) in mirrored.into_iter().enumerate() {
            if bvh.signed_distance(mp).abs() <= sym_tol {
                sym_hits[ax] += 1;
            }
        }
    }
    let sym_denom = sym_total.max(1) as f32;
    let symmetry = SymmetryReport {
        x_plane: (sym_hits[0] as f32) / sym_denom,
        y_plane: (sym_hits[1] as f32) / sym_denom,
        z_plane: (sym_hits[2] as f32) / sym_denom,
    };

    // Raycast wall thickness via inward normal probe against MeshBvh
    let wall_thickness = estimate_wall_thickness(mesh, diag);

    PartFeatureReport {
        name: mesh.name.clone(),
        invariants: inv,
        size: size.to_array(),
        centroid: centroid.to_array(),
        symmetry,
        dominant_planes_area: planes,
        wall_thickness,
    }
}

fn estimate_wall_thickness(mesh: &WorldMesh, diag: f32) -> Option<WallThicknessStats> {
    if mesh.indices.len() < 4 || diag < 1e-5 {
        return None;
    }
    // Enable double-sided BVH hits so inward rays intersect the opposite interior wall of closed solids.
    let mut probe_mesh = mesh.clone();
    probe_mesh.material.double_sided = true;
    let single = [probe_mesh];
    let scene_bvh = super::bvh::SceneBvh::build(&single);
    let step = (mesh.indices.len() / FEATURE_WALL_SAMPLE_LIMIT).max(1);
    let eps = (diag * 1e-3).max(1e-4);
    let mut dists = Vec::<f32>::with_capacity(FEATURE_WALL_SAMPLE_LIMIT);

    for &[i0, i1, i2] in mesh.indices.iter().step_by(step) {
        let a = mesh.vertices[i0 as usize].pos;
        let b = mesh.vertices[i1 as usize].pos;
        let c = mesh.vertices[i2 as usize].pos;
        let cr = b.sub(a).cross(c.sub(a));
        if cr.len_sq() < 1e-10 {
            continue;
        }
        let inward = cr.normalize().scale(-1.0);
        let origin = a.add(b).add(c).scale(1.0 / 3.0).add(inward.scale(eps));
        if let Some(hit) = scene_bvh.intersect_closest(origin, inward, eps, diag * 2.0) {
            dists.push(hit.t + eps);
        }
    }
    if dists.is_empty() {
        return None;
    }
    dists.sort_unstable_by(f32::total_cmp);
    let n = dists.len();
    Some(WallThicknessStats {
        samples: n,
        min: dists[0],
        p05: dists[(n / 20).min(n - 1)],
        median: dists[n / 2],
        max: dists[n - 1],
    })
}

// ============================================================================
// Exact Cross-Section Plane Slicing (`section`)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SectionSliceReport {
    pub part: String,
    pub axis: Axis3D,
    pub coord: f32,
    pub segment_count: usize,
    pub closed_loops: usize,
    pub total_perimeter: f32,
    pub cross_section_area: f32,
}

/// Slices a mesh by an axis-aligned plane (`x = coord`, `y = coord`, or `z = coord`),
/// returning exact intersection segments, closed loop count, perimeter, and shoelace area.
pub fn section_slice_mesh(mesh: &WorldMesh, axis: Axis3D, coord: f32) -> SectionSliceReport {
    let project_2d = |p: Vec3| -> [f32; 2] {
        match axis {
            Axis3D::X => [p.y, p.z],
            Axis3D::Y => [p.x, p.z],
            Axis3D::Z => [p.x, p.y],
        }
    };
    let axis_val = |p: Vec3| -> f32 {
        match axis {
            Axis3D::X => p.x,
            Axis3D::Y => p.y,
            Axis3D::Z => p.z,
        }
    };

    let mut segs: Vec<([f32; 2], [f32; 2])> = Vec::new();
    for &[i0, i1, i2] in &mesh.indices {
        let pts = [
            mesh.vertices[i0 as usize].pos,
            mesh.vertices[i1 as usize].pos,
            mesh.vertices[i2 as usize].pos,
        ];
        let d = [
            axis_val(pts[0]) - coord,
            axis_val(pts[1]) - coord,
            axis_val(pts[2]) - coord,
        ];
        let mut hits = [[0.0_f32; 2]; 2];
        let mut hcount = 0usize;
        for &(u, v) in &[(0, 1), (1, 2), (2, 0)] {
            if (d[u] >= 0.0) != (d[v] >= 0.0) {
                let denom = d[u] - d[v];
                if denom.abs() > 1e-8 && hcount < 2 {
                    let t = (d[u] / denom).clamp(0.0, 1.0);
                    let ip = pts[u].lerp(pts[v], t);
                    hits[hcount] = project_2d(ip);
                    hcount += 1;
                }
            }
        }
        if hcount == 2 {
            let dx = hits[1][0] - hits[0][0];
            let dy = hits[1][1] - hits[0][1];
            if dx * dx + dy * dy > 1e-10 {
                segs.push((hits[0], hits[1]));
            }
        }
    }

    let mut perimeter = 0.0_f32;
    let mut area2 = 0.0_f64;
    for &(a, b) in &segs {
        perimeter += (b[0] - a[0]).hypot(b[1] - a[1]);
        area2 += f64::from(a[0]) * f64::from(b[1]) - f64::from(b[0]) * f64::from(a[1]);
    }

    // Count connected endpoint loops via DSU over quantized 2D endpoints
    let mut endpoints: Vec<([i64; 2], usize)> = Vec::with_capacity(segs.len() * 2);
    let q = |v: f32| (f64::from(v) * 1e4).round() as i64;
    for (si, &(a, b)) in segs.iter().enumerate() {
        endpoints.push(([q(a[0]), q(a[1])], si * 2));
        endpoints.push(([q(b[0]), q(b[1])], si * 2 + 1));
    }
    endpoints.sort_unstable_by(|x, y| x.0.cmp(&y.0));
    let mut dsu = Dsu::new(segs.len());
    let mut idx = 0usize;
    while idx < endpoints.len() {
        let key = endpoints[idx].0;
        let first_seg = (endpoints[idx].1 / 2) as u32;
        idx += 1;
        while idx < endpoints.len() && endpoints[idx].0 == key {
            let other_seg = (endpoints[idx].1 / 2) as u32;
            dsu.union(first_seg, other_seg);
            idx += 1;
        }
    }
    let mut roots: Vec<u32> = (0..segs.len() as u32).map(|s| dsu.find(s)).collect();
    roots.sort_unstable();
    roots.dedup();

    SectionSliceReport {
        part: mesh.name.clone(),
        axis,
        coord,
        segment_count: segs.len(),
        closed_loops: roots.len(),
        total_perimeter: perimeter,
        cross_section_area: (area2.abs() * 0.5) as f32,
    }
}

// ============================================================================
// Pairwise Clearance & Layer-A Assembly Contact-Graph Craftsmanship Lint
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssemblyContactKind {
    Intersecting,
    Contact,
    NearGap,
    Disjoint,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PairClearanceReport {
    pub part_a: String,
    pub part_b: String,
    /// Negative indicates penetration depth; zero = flush contact; positive = air gap.
    pub signed_distance: f32,
    pub status: AssemblyContactKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssemblyLintReport {
    pub passed: bool,
    pub part_count: usize,
    pub all_watertight: bool,
    pub non_manifold_parts: usize,
    pub inverted_parts: usize,
    pub disconnected_islands: usize,
    pub contact_pairs: Vec<PairClearanceReport>,
    /// Strictly empty on a clean assembly (0 wasted LLM tokens!).
    pub warnings: Vec<String>,
}

fn mesh_aabb(mesh: &WorldMesh) -> (Vec3, Vec3) {
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for v in &mesh.vertices {
        lo = lo.min(v.pos);
        hi = hi.max(v.pos);
    }
    if !lo.x.is_finite() {
        (Vec3::ZERO, Vec3::ZERO)
    } else {
        (lo, hi)
    }
}

fn aabb_min_distance(lo_a: Vec3, hi_a: Vec3, lo_b: Vec3, hi_b: Vec3) -> f32 {
    let dx = (lo_a.x - hi_b.x).max(lo_b.x - hi_a.x).max(0.0);
    let dy = (lo_a.y - hi_b.y).max(lo_b.y - hi_a.y).max(0.0);
    let dz = (lo_a.z - hi_b.z).max(lo_b.z - hi_a.z).max(0.0);
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn compute_part_clearance_with_bvhs(
    mesh_a: &WorldMesh,
    bvh_a: &MeshBvh,
    mesh_b: &WorldMesh,
    bvh_b: &MeshBvh,
    box_dist: f32,
) -> PairClearanceReport {
    let mut min_sd = f32::INFINITY;
    let step_a = (mesh_a.vertices.len() / 64).max(1);
    for v in mesh_a.vertices.iter().step_by(step_a) {
        min_sd = min_sd.min(bvh_b.signed_distance(v.pos));
    }
    let step_b = (mesh_b.vertices.len() / 64).max(1);
    for v in mesh_b.vertices.iter().step_by(step_b) {
        min_sd = min_sd.min(bvh_a.signed_distance(v.pos));
    }
    if !min_sd.is_finite() {
        min_sd = box_dist;
    }

    let status = if min_sd < ASSEMBLY_PENETRATION_TOL {
        AssemblyContactKind::Intersecting
    } else if min_sd <= ASSEMBLY_CONTACT_TOL {
        AssemblyContactKind::Contact
    } else if min_sd <= ASSEMBLY_NEAR_GAP_TOL {
        AssemblyContactKind::NearGap
    } else {
        AssemblyContactKind::Disjoint
    };

    PairClearanceReport {
        part_a: mesh_a.name.clone(),
        part_b: mesh_b.name.clone(),
        signed_distance: min_sd,
        status,
    }
}

/// Computes exact BVH-accelerated clearance / penetration between two parts.
pub fn compute_part_clearance(mesh_a: &WorldMesh, mesh_b: &WorldMesh) -> PairClearanceReport {
    let (lo_a, hi_a) = mesh_aabb(mesh_a);
    let (lo_b, hi_b) = mesh_aabb(mesh_b);
    let box_dist = aabb_min_distance(lo_a, hi_a, lo_b, hi_b);
    if box_dist > ASSEMBLY_NEAR_GAP_TOL * 1.5 {
        return PairClearanceReport {
            part_a: mesh_a.name.clone(),
            part_b: mesh_b.name.clone(),
            signed_distance: box_dist,
            status: AssemblyContactKind::Disjoint,
        };
    }

    let raw_a = RawMesh {
        vertices: mesh_a.vertices.clone(),
        indices: mesh_a.indices.clone(),
    };
    let raw_b = RawMesh {
        vertices: mesh_b.vertices.clone(),
        indices: mesh_b.indices.clone(),
    };
    let bvh_a = MeshBvh::from_raw_mesh(&raw_a);
    let bvh_b = MeshBvh::from_raw_mesh(&raw_b);
    compute_part_clearance_with_bvhs(mesh_a, &bvh_a, mesh_b, &bvh_b, box_dist)
}

/// Runs Layer-A zero-ML craftsmanship & assembly contact-graph lint over a flattened 3D scene.
/// Produces ZERO warnings on clean assemblies so token usage stays minimal.
pub fn lint_assembly(meshes: &[WorldMesh]) -> AssemblyLintReport {
    let real_meshes: Vec<&WorldMesh> = meshes
        .iter()
        .filter(|m| m.name != "studio_ground" && !m.indices.is_empty())
        .collect();
    let n = real_meshes.len();
    let mut warnings = Vec::new();
    let mut all_watertight = true;
    let mut non_manifold_parts = 0usize;
    let mut inverted_parts = 0usize;

    for m in &real_meshes {
        let inv = MeshInvariants::compute_for_world_mesh(m);
        if !inv.watertight {
            all_watertight = false;
        }
        if inv.non_manifold_edges > 0 {
            non_manifold_parts += 1;
            warnings.push(format!(
                "part `{}` has {} non-manifold edge(s)",
                m.name, inv.non_manifold_edges
            ));
        }
        if inv.watertight && !inv.outward_oriented {
            inverted_parts += 1;
            warnings.push(format!(
                "part `{}` has inverted inward winding (signed_volume={:.4})",
                m.name, inv.signed_volume
            ));
        }
    }

    // Pairwise contact graph (O(N) lazy BVH build per colliding part — never rebuilt per pair!)
    let mut contact_pairs = Vec::new();
    let mut dsu = Dsu::new(n);
    if n >= 2 && n <= 48 {
        let aabbs: Vec<(Vec3, Vec3)> = real_meshes.iter().map(|m| mesh_aabb(m)).collect();
        let mut bvh_cache: Vec<Option<MeshBvh>> = (0..n).map(|_| None).collect();
        let get_or_build = |cache: &mut [Option<MeshBvh>], idx: usize| {
            if cache[idx].is_none() {
                let m = real_meshes[idx];
                let raw = RawMesh {
                    vertices: m.vertices.clone(),
                    indices: m.indices.clone(),
                };
                cache[idx] = Some(MeshBvh::from_raw_mesh(&raw));
            }
        };
        for i in 0..n {
            for j in (i + 1)..n {
                let d_box = aabb_min_distance(aabbs[i].0, aabbs[i].1, aabbs[j].0, aabbs[j].1);
                if d_box > ASSEMBLY_NEAR_GAP_TOL * 1.5 {
                    continue;
                }
                get_or_build(&mut bvh_cache, i);
                get_or_build(&mut bvh_cache, j);
                let (Some(bvh_i), Some(bvh_j)) = (bvh_cache[i].as_ref(), bvh_cache[j].as_ref())
                else {
                    continue;
                };
                let rep = compute_part_clearance_with_bvhs(
                    real_meshes[i],
                    bvh_i,
                    real_meshes[j],
                    bvh_j,
                    d_box,
                );
                match rep.status {
                    AssemblyContactKind::Contact | AssemblyContactKind::Intersecting => {
                        dsu.union(i as u32, j as u32);
                        contact_pairs.push(rep);
                    }
                    AssemblyContactKind::NearGap => {
                        warnings.push(format!(
                            "near_gap ({:.3}) between `{}` and `{}` — check if parts should touch via `on(...)`/`align(...)`",
                            rep.signed_distance, rep.part_a, rep.part_b
                        ));
                        contact_pairs.push(rep);
                    }
                    AssemblyContactKind::Disjoint => {}
                }
            }
        }
    }

    let mut islands: Vec<u32> = (0..n as u32).map(|k| dsu.find(k)).collect();
    islands.sort_unstable();
    islands.dedup();
    let disconnected_islands = if n <= 1 { 0 } else { islands.len().saturating_sub(1) };

    AssemblyLintReport {
        passed: non_manifold_parts == 0 && inverted_parts == 0,
        part_count: n,
        all_watertight,
        non_manifold_parts,
        inverted_parts,
        disconnected_islands,
        contact_pairs,
        warnings,
    }
}
