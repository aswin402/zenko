//! BVH4-Localized Exact-Segment Polyhedral CSG, Generalized Winding-Number Classification,
//! Pairwise-Disjoint `boolean_batch`, and Zero-Error Link-Condition Coplanar Simplification.
//!
//! Inspired by Sculta's `boolean.rs` + `bvh4.rs` (pure Rust, zero external crates, zero `.unwrap()`):
//! - Scale-normalizes operands into `[-1, 1]^3` for uniform floating-point conditioning.
//! - Flat 4-way `Bvh4` localizes CSG strictly to triangles overlapping the opponent's AABB.
//! - Exact Möller plane-clipping splits intersecting triangles along exact intersection segments.
//! - Exact Van Oosterom & Strackee (1983) solid-angle winding number classifies inside/outside
//!   without ray-edge grazing failures.
//! - Link-Condition coplanar edge collapse strips redundant planar triangles with 0.0000 volume error.

use super::cad_ops::{DVec3, PolyFace, PolyMesh};
use super::geometry::RawMesh;
use super::sdf::BooleanOp3D;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;

// ============================================================================
// Flat 4-Way BVH (`Bvh4`) for Fast Localized AABB & Triangle Overlap Queries
// ============================================================================

#[derive(Debug, Clone, Copy)]
struct Aabb64 {
    min: DVec3,
    max: DVec3,
}

impl Aabb64 {
    fn empty() -> Self {
        Self {
            min: DVec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY),
            max: DVec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
        }
    }

    fn from_tri(a: DVec3, b: DVec3, c: DVec3) -> Self {
        Self {
            min: DVec3::new(
                a.x.min(b.x).min(c.x),
                a.y.min(b.y).min(c.y),
                a.z.min(b.z).min(c.z),
            ),
            max: DVec3::new(
                a.x.max(b.x).max(c.x),
                a.y.max(b.y).max(c.y),
                a.z.max(b.z).max(c.z),
            ),
        }
    }

    fn union(self, o: Self) -> Self {
        Self {
            min: DVec3::new(
                self.min.x.min(o.min.x),
                self.min.y.min(o.min.y),
                self.min.z.min(o.min.z),
            ),
            max: DVec3::new(
                self.max.x.max(o.max.x),
                self.max.y.max(o.max.y),
                self.max.z.max(o.max.z),
            ),
        }
    }

    fn expand(self, eps: f64) -> Self {
        Self {
            min: DVec3::new(self.min.x - eps, self.min.y - eps, self.min.z - eps),
            max: DVec3::new(self.max.x + eps, self.max.y + eps, self.max.z + eps),
        }
    }

    #[inline]
    fn overlaps(&self, o: &Self) -> bool {
        self.min.x <= o.max.x
            && self.max.x >= o.min.x
            && self.min.y <= o.max.y
            && self.max.y >= o.min.y
            && self.min.z <= o.max.z
            && self.max.z >= o.min.z
    }

    fn centroid(&self) -> DVec3 {
        self.min.lerp(self.max, 0.5)
    }
}

#[derive(Clone, Copy)]
struct Tri64 {
    a: DVec3,
    b: DVec3,
    c: DVec3,
    normal: DVec3,
    aabb: Aabb64,
}

impl Tri64 {
    fn new(a: DVec3, b: DVec3, c: DVec3) -> Option<Self> {
        let cr = b.sub(a).cross(c.sub(a));
        let len = cr.length();
        if len < 1e-12 {
            return None;
        }
        Some(Self {
            a,
            b,
            c,
            normal: cr.scale(1.0 / len),
            aabb: Aabb64::from_tri(a, b, c),
        })
    }

    fn centroid(&self) -> DVec3 {
        self.a.add(self.b).add(self.c).scale(1.0 / 3.0)
    }

    fn flipped(self) -> Self {
        Self {
            a: self.a,
            b: self.c,
            c: self.b,
            normal: self.normal.scale(-1.0),
            aabb: self.aabb,
        }
    }
}

#[derive(Clone)]
struct Bvh4Node {
    child_min: [DVec3; 4],
    child_max: [DVec3; 4],
    /// Positive = leaf (`count > 0`, `first = index into `tris``); `count == 0` = internal child node idx.
    child_ref: [u32; 4],
    child_count: [u32; 4],
    valid_children: u8,
}

struct Bvh4 {
    nodes: Vec<Bvh4Node>,
    tris: Vec<Tri64>,
    root_aabb: Aabb64,
}

impl Bvh4 {
    fn build(mut tris: Vec<Tri64>) -> Self {
        if tris.is_empty() {
            return Self {
                nodes: Vec::new(),
                tris,
                root_aabb: Aabb64::empty(),
            };
        }
        let mut root_aabb = Aabb64::empty();
        for t in &tris {
            root_aabb = root_aabb.union(t.aabb);
        }
        let mut nodes = Vec::with_capacity(tris.len() / 2 + 1);
        let total = tris.len();
        Self::build_node(&mut nodes, &mut tris, 0, total);
        Self {
            nodes,
            tris,
            root_aabb,
        }
    }

    fn build_node(nodes: &mut Vec<Bvh4Node>, tris: &mut [Tri64], start: usize, end: usize) -> u32 {
        let node_idx = nodes.len() as u32;
        nodes.push(Bvh4Node {
            child_min: [DVec3::ZERO; 4],
            child_max: [DVec3::ZERO; 4],
            child_ref: [0; 4],
            child_count: [0; 4],
            valid_children: 0,
        });

        let count = end - start;
        if count <= 8 {
            let mut bb = Aabb64::empty();
            for t in &tris[start..end] {
                bb = bb.union(t.aabb);
            }
            nodes[node_idx as usize].child_min[0] = bb.min;
            nodes[node_idx as usize].child_max[0] = bb.max;
            nodes[node_idx as usize].child_ref[0] = start as u32;
            nodes[node_idx as usize].child_count[0] = count as u32;
            nodes[node_idx as usize].valid_children = 1;
            return node_idx;
        }

        // Split into up to 4 buckets via two recursive longest-axis midpoint partitions
        let mid = Self::partition_longest_axis(tris, start, end);
        let q1 = if mid - start > 8 {
            Self::partition_longest_axis(tris, start, mid)
        } else {
            start
        };
        let q3 = if end - mid > 8 {
            Self::partition_longest_axis(tris, mid, end)
        } else {
            mid
        };

        let mut spans = Vec::with_capacity(4);
        for (s, e) in [(start, q1), (q1, mid), (mid, q3), (q3, end)] {
            if e > s {
                spans.push((s, e));
            }
        }
        if spans.len() == 1 {
            // Degenerate identical centroids -> single leaf
            let mut bb = Aabb64::empty();
            for t in &tris[start..end] {
                bb = bb.union(t.aabb);
            }
            nodes[node_idx as usize].child_min[0] = bb.min;
            nodes[node_idx as usize].child_max[0] = bb.max;
            nodes[node_idx as usize].child_ref[0] = start as u32;
            nodes[node_idx as usize].child_count[0] = count as u32;
            nodes[node_idx as usize].valid_children = 1;
            return node_idx;
        }

        let mut slot = 0usize;
        for (s, e) in spans {
            let mut bb = Aabb64::empty();
            for t in &tris[s..e] {
                bb = bb.union(t.aabb);
            }
            if e - s <= 8 {
                nodes[node_idx as usize].child_min[slot] = bb.min;
                nodes[node_idx as usize].child_max[slot] = bb.max;
                nodes[node_idx as usize].child_ref[slot] = s as u32;
                nodes[node_idx as usize].child_count[slot] = (e - s) as u32;
            } else {
                let child = Self::build_node(nodes, tris, s, e);
                nodes[node_idx as usize].child_min[slot] = bb.min;
                nodes[node_idx as usize].child_max[slot] = bb.max;
                nodes[node_idx as usize].child_ref[slot] = child;
                nodes[node_idx as usize].child_count[slot] = 0;
            }
            slot += 1;
        }
        nodes[node_idx as usize].valid_children = slot as u8;
        node_idx
    }

    fn partition_longest_axis(tris: &mut [Tri64], start: usize, end: usize) -> usize {
        let mut cmin = DVec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut cmax = DVec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for t in &tris[start..end] {
            let c = t.aabb.centroid();
            cmin = DVec3::new(cmin.x.min(c.x), cmin.y.min(c.y), cmin.z.min(c.z));
            cmax = DVec3::new(cmax.x.max(c.x), cmax.y.max(c.y), cmax.z.max(c.z));
        }
        let span = cmax.sub(cmin);
        let axis = if span.x >= span.y && span.x >= span.z {
            0
        } else if span.y >= span.z {
            1
        } else {
            2
        };
        let pivot = match axis {
            0 => 0.5 * (cmin.x + cmax.x),
            1 => 0.5 * (cmin.y + cmax.y),
            _ => 0.5 * (cmin.z + cmax.z),
        };
        let mut i = start;
        let mut j = end;
        while i < j {
            let c = tris[i].aabb.centroid();
            let v = match axis {
                0 => c.x,
                1 => c.y,
                _ => c.z,
            };
            if v < pivot {
                i += 1;
            } else {
                j -= 1;
                tris.swap(i, j);
            }
        }
        if i == start || i == end {
            (start + end) / 2
        } else {
            i
        }
    }

    /// Collects indices of all triangles whose AABBs overlap `query`.
    fn query_overlap(&self, query: &Aabb64, out: &mut Vec<usize>) {
        out.clear();
        if self.nodes.is_empty() || !self.root_aabb.overlaps(query) {
            return;
        }
        let mut stack = [0u32; 128];
        let mut sp = 1usize;
        stack[0] = 0;
        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            for k in 0..usize::from(node.valid_children) {
                let bb = Aabb64 {
                    min: node.child_min[k],
                    max: node.child_max[k],
                };
                if !bb.overlaps(query) {
                    continue;
                }
                let cnt = node.child_count[k];
                if cnt > 0 {
                    let s = node.child_ref[k] as usize;
                    for ti in s..(s + cnt as usize) {
                        if self.tris[ti].aabb.overlaps(query) {
                            out.push(ti);
                        }
                    }
                } else if sp < stack.len() {
                    stack[sp] = node.child_ref[k];
                    sp += 1;
                }
            }
        }
    }

    /// Exact Van Oosterom & Strackee (1983) solid-angle generalized winding number at `p`.
    /// Returns `~1.0` strictly inside a closed outward-wound mesh, `~0.0` outside.
    fn winding_number(&self, p: DVec3) -> f64 {
        let mut omega = 0.0_f64;
        for tri in &self.tris {
            let a = tri.a.sub(p);
            let b = tri.b.sub(p);
            let c = tri.c.sub(p);
            let la = a.length();
            let lb = b.length();
            let lc = c.length();
            if la < 1e-10 || lb < 1e-10 || lc < 1e-10 {
                continue;
            }
            let num = a.dot(b.cross(c));
            let den = la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb;
            omega += 2.0 * num.atan2(den);
        }
        omega / (2.0 * TAU)
    }

    /// Checks whether `p` lies strictly on a coplanar triangle of this mesh (returns its normal).
    fn coplanar_normal_at(&self, p: DVec3, tri_n: DVec3, query_buf: &mut Vec<usize>) -> Option<DVec3> {
        let q = Aabb64 {
            min: DVec3::new(p.x - 1e-4, p.y - 1e-4, p.z - 1e-4),
            max: DVec3::new(p.x + 1e-4, p.y + 1e-4, p.z + 1e-4),
        };
        self.query_overlap(&q, query_buf);
        for &ti in query_buf.iter() {
            let t = &self.tris[ti];
            if t.normal.dot(tri_n).abs() > 0.999 {
                let plane_d = p.sub(t.a).dot(t.normal).abs();
                if plane_d < 1e-4 && point_in_tri_3d(p, t.a, t.b, t.c, t.normal) {
                    return Some(t.normal);
                }
            }
        }
        None
    }
}

fn point_in_tri_3d(p: DVec3, a: DVec3, b: DVec3, c: DVec3, n: DVec3) -> bool {
    let e0 = b.sub(a).cross(p.sub(a)).dot(n);
    let e1 = c.sub(b).cross(p.sub(b)).dot(n);
    let e2 = a.sub(c).cross(p.sub(c)).dot(n);
    e0 >= -1e-6 && e1 >= -1e-6 && e2 >= -1e-6
}

// ============================================================================
// Exact Plane-Splitting Along Intersecting Triangle Pairs (Zero T-Junctions)
// ============================================================================

/// Splits triangle `tri` by the plane `(plane_pt, plane_n)` ONLY when `tri` actually straddles
/// the plane AND its intersection segment overlaps the opponent triangle `cutter`.
fn split_tri_by_cutter(tri: Tri64, cutter: &Tri64, out: &mut Vec<Tri64>) {
    let eps = 1e-7_f64;
    // Check if `tri` straddles `cutter`'s supporting plane
    let da = tri.a.sub(cutter.a).dot(cutter.normal);
    let db = tri.b.sub(cutter.a).dot(cutter.normal);
    let dc = tri.c.sub(cutter.a).dot(cutter.normal);
    let has_pos = da > eps || db > eps || dc > eps;
    let has_neg = da < -eps || db < -eps || dc < -eps;
    if !(has_pos && has_neg) {
        out.push(tri);
        return;
    }
    // Quick converse check: does `cutter` also intersect `tri`'s supporting plane?
    let ca = cutter.a.sub(tri.a).dot(tri.normal);
    let cb = cutter.b.sub(tri.a).dot(tri.normal);
    let cc = cutter.c.sub(tri.a).dot(tri.normal);
    if (ca > eps && cb > eps && cc > eps) || (ca < -eps && cb < -eps && cc < -eps) {
        out.push(tri);
        return;
    }

    // Clip `tri` into positive and negative sub-polygons across `cutter`'s plane
    let verts = [(tri.a, da), (tri.b, db), (tri.c, dc)];
    let mut pos_poly = Vec::<DVec3>::with_capacity(4);
    let mut neg_poly = Vec::<DVec3>::with_capacity(4);
    let mut seg_pts = Vec::<DVec3>::with_capacity(2);

    for i in 0..3 {
        let (p0, d0) = verts[i];
        let (p1, d1) = verts[(i + 1) % 3];
        if d0 >= -eps {
            pos_poly.push(p0);
        }
        if d0 <= eps {
            neg_poly.push(p0);
        }
        if (d0 > eps && d1 < -eps) || (d0 < -eps && d1 > eps) {
            let t = d0 / (d0 - d1);
            let ip = p0.lerp(p1, t);
            pos_poly.push(ip);
            neg_poly.push(ip);
            seg_pts.push(ip);
        } else if d0.abs() <= eps {
            seg_pts.push(p0);
        }
    }

    // Verify intersection segment actually overlaps `cutter`'s padded AABB before splitting
    if seg_pts.len() >= 2 {
        let sbb = Aabb64 {
            min: DVec3::new(
                seg_pts[0].x.min(seg_pts[1].x),
                seg_pts[0].y.min(seg_pts[1].y),
                seg_pts[0].z.min(seg_pts[1].z),
            ),
            max: DVec3::new(
                seg_pts[0].x.max(seg_pts[1].x),
                seg_pts[0].y.max(seg_pts[1].y),
                seg_pts[0].z.max(seg_pts[1].z),
            ),
        }
        .expand(1e-5);
        if !sbb.overlaps(&cutter.aabb) {
            out.push(tri);
            return;
        }
    }

    for poly in [&pos_poly, &neg_poly] {
        if poly.len() >= 3 {
            for k in 1..(poly.len() - 1) {
                if let Some(sub) = Tri64::new(poly[0], poly[k], poly[k + 1]) {
                    out.push(sub);
                }
            }
        }
    }
}

fn split_active_mesh_against_bvh(
    tris: &[Tri64],
    opp_bvh: &Bvh4,
    keep_untouched: bool,
) -> (Vec<Tri64>, Vec<Tri64>) {
    let mut untouched = Vec::new();
    let mut active_split = Vec::new();
    let opp_box = opp_bvh.root_aabb.expand(1e-5);
    let mut query_buf = Vec::with_capacity(32);
    let mut work_a = Vec::with_capacity(16);
    let mut work_b = Vec::with_capacity(16);

    for &tri in tris {
        if !tri.aabb.overlaps(&opp_box) {
            if keep_untouched {
                untouched.push(tri);
            }
            continue;
        }
        opp_bvh.query_overlap(&tri.aabb.expand(1e-5), &mut query_buf);
        if query_buf.is_empty() {
            if keep_untouched {
                untouched.push(tri);
            }
            continue;
        }
        work_a.clear();
        work_a.push(tri);
        for &ci in &query_buf {
            let cutter = &opp_bvh.tris[ci];
            work_b.clear();
            for &frag in &work_a {
                split_tri_by_cutter(frag, cutter, &mut work_b);
            }
            std::mem::swap(&mut work_a, &mut work_b);
            if work_a.len() > 4096 {
                break;
            }
        }
        active_split.extend_from_slice(&work_a);
    }
    (untouched, active_split)
}

/// BVH4-localized exact polyhedral CSG (`Union`, `Subtract`, `Intersect`) followed by
/// zero-error Link-Condition coplanar simplification.
pub fn boolean_csg_exact(a: &RawMesh, b: &RawMesh, op: BooleanOp3D) -> RawMesh {
    if a.indices.is_empty() {
        return match op {
            BooleanOp3D::Union => b.clone(),
            _ => RawMesh::default(),
        };
    }
    if b.indices.is_empty() {
        return match op {
            BooleanOp3D::Intersect => RawMesh::default(),
            _ => a.clone(),
        };
    }

    // 1. Scale-normalize both meshes jointly into [-1, 1]^3 for uniform precision
    let mut lo = DVec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut hi = DVec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    for v in a.vertices.iter().chain(b.vertices.iter()) {
        let p = DVec3::from_f32(v.pos);
        lo = DVec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
        hi = DVec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
    }
    let center = lo.lerp(hi, 0.5);
    let max_span = (hi.x - lo.x).max(hi.y - lo.y).max(hi.z - lo.z).max(1e-6);
    let inv_scale = 2.0 / max_span;
    let to_norm = |p: DVec3| p.sub(center).scale(inv_scale);
    let to_world = |p: DVec3| p.scale(max_span * 0.5).add(center);

    let extract_tris = |raw: &RawMesh| -> Vec<Tri64> {
        let mut out = Vec::with_capacity(raw.indices.len());
        for &[i0, i1, i2] in &raw.indices {
            let p0 = to_norm(DVec3::from_f32(raw.vertices[i0 as usize].pos));
            let p1 = to_norm(DVec3::from_f32(raw.vertices[i1 as usize].pos));
            let p2 = to_norm(DVec3::from_f32(raw.vertices[i2 as usize].pos));
            if let Some(t) = Tri64::new(p0, p1, p2) {
                out.push(t);
            }
        }
        out
    };

    let tris_a = extract_tris(a);
    let tris_b = extract_tris(b);
    let bvh_a = Bvh4::build(tris_a.clone());
    let bvh_b = Bvh4::build(tris_b.clone());

    // Early AABB disjoint fast-path (zero splitting!)
    if !bvh_a.root_aabb.expand(1e-5).overlaps(&bvh_b.root_aabb) {
        return match op {
            BooleanOp3D::Union => {
                let mut merged = a.clone();
                let base_v = merged.vertices.len() as u32;
                merged.vertices.extend_from_slice(&b.vertices);
                for &[i0, i1, i2] in &b.indices {
                    merged.indices.push([base_v + i0, base_v + i1, base_v + i2]);
                }
                merged
            }
            BooleanOp3D::Subtract => a.clone(),
            BooleanOp3D::Intersect => RawMesh::default(),
        };
    }

    // 2. BVH4-localized splitting (untouched regions skip CSG completely!)
    let keep_untouched_a = !matches!(op, BooleanOp3D::Intersect);
    let keep_untouched_b = matches!(op, BooleanOp3D::Union);
    let (mut result_tris, active_a) = split_active_mesh_against_bvh(&tris_a, &bvh_b, keep_untouched_a);
    let (untouched_b, active_b) = split_active_mesh_against_bvh(&tris_b, &bvh_a, keep_untouched_b);
    result_tris.extend(untouched_b);

    // 3. Classify active fragments via exact solid-angle generalized winding number
    let mut query_buf = Vec::with_capacity(16);
    for tri in active_a {
        let c = tri.centroid();
        if let Some(opp_n) = bvh_b.coplanar_normal_at(c, tri.normal, &mut query_buf) {
            let same_dir = opp_n.dot(tri.normal) > 0.0;
            let keep = match op {
                BooleanOp3D::Union | BooleanOp3D::Intersect => same_dir,
                BooleanOp3D::Subtract => !same_dir,
            };
            if keep {
                result_tris.push(tri);
            }
            continue;
        }
        let inside_b = bvh_b.winding_number(c) > 0.5;
        let keep = match op {
            BooleanOp3D::Union | BooleanOp3D::Subtract => !inside_b,
            BooleanOp3D::Intersect => inside_b,
        };
        if keep {
            result_tris.push(tri);
        }
    }

    for tri in active_b {
        let c = tri.centroid();
        if bvh_a.coplanar_normal_at(c, tri.normal, &mut query_buf).is_some() {
            continue; // Coplanar ownership resolved cleanly by mesh A above
        }
        let inside_a = bvh_a.winding_number(c) > 0.5;
        match op {
            BooleanOp3D::Union => {
                if !inside_a {
                    result_tris.push(tri);
                }
            }
            BooleanOp3D::Subtract => {
                if inside_a {
                    result_tris.push(tri.flipped());
                }
            }
            BooleanOp3D::Intersect => {
                if inside_a {
                    result_tris.push(tri);
                }
            }
        }
    }

    // 4. Un-normalize directly into f64 welded `PolyMesh` (no premature f32 truncation!),
    //    seal conforming T-junctions, remove duplicate/opposite faces, and coplanar-simplify.
    let mut poly = build_welded_polymesh_from_tris64(&result_tris, to_world, max_span);
    dedup_and_cancel_faces_poly(&mut poly);
    resolve_t_junctions_poly(&mut poly, max_span);
    dedup_and_cancel_faces_poly(&mut poly);
    let simplified = simplify_coplanar_poly(&poly);
    simplified.to_raw_mesh(38.0)
}

/// Pairwise-disjoint batch subtraction: merges non-overlapping tool meshes into ONE single
/// BVH4-localized CSG pass instead of N sequential rebuilds.
pub fn boolean_batch_subtract_exact(base: &RawMesh, tools: &[RawMesh]) -> RawMesh {
    if tools.is_empty() {
        return base.clone();
    }
    if tools.len() == 1 {
        return boolean_csg_exact(base, &tools[0], BooleanOp3D::Subtract);
    }
    // Partition tools into pairwise-disjoint batches via AABB overlap checks
    let tool_aabbs: Vec<Aabb64> = tools
        .iter()
        .map(|m| {
            let mut bb = Aabb64::empty();
            for v in &m.vertices {
                let p = DVec3::from_f32(v.pos);
                bb = bb.union(Aabb64 { min: p, max: p });
            }
            bb.expand(1e-4)
        })
        .collect();

    let mut used = vec![false; tools.len()];
    let mut cur = base.clone();
    for i in 0..tools.len() {
        if used[i] {
            continue;
        }
        let mut batch_indices = vec![i];
        used[i] = true;
        for j in (i + 1)..tools.len() {
            if !used[j]
                && batch_indices
                    .iter()
                    .all(|&bi| !tool_aabbs[bi].overlaps(&tool_aabbs[j]))
            {
                batch_indices.push(j);
                used[j] = true;
            }
        }
        let mut combined_tool = RawMesh::default();
        for bi in batch_indices {
            let base_v = combined_tool.vertices.len() as u32;
            combined_tool.vertices.extend_from_slice(&tools[bi].vertices);
            for &[a, b, c] in &tools[bi].indices {
                combined_tool
                    .indices
                    .push([base_v + a, base_v + b, base_v + c]);
            }
        }
        cur = boolean_csg_exact(&cur, &combined_tool, BooleanOp3D::Subtract);
    }
    cur
}

// ============================================================================
// Exact f64 Welding, Duplicate-Face Cancellation & Conforming T-Junction Sealing
// ============================================================================

fn build_welded_polymesh_from_tris64<F: Fn(DVec3) -> DVec3>(
    tris: &[Tri64],
    to_world: F,
    _mesh_span: f64,
) -> PolyMesh {
    if tris.is_empty() {
        return PolyMesh::default();
    }
    let eps = super::constants::INVARIANT_WELD_EPS;
    let eps2 = eps * eps;
    let raw_pts: Vec<DVec3> = tris
        .iter()
        .flat_map(|t| [to_world(t.a), to_world(t.b), to_world(t.c)])
        .collect();
    let mut order: Vec<(f64, usize)> = raw_pts
        .iter()
        .enumerate()
        .map(|(i, p)| (p.x, i))
        .collect();
    order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

    let mut weld_map = vec![u32::MAX; raw_pts.len()];
    let mut positions: Vec<DVec3> = Vec::with_capacity(raw_pts.len() / 2);
    let mut uvs: Vec<[f64; 2]> = Vec::with_capacity(raw_pts.len() / 2);
    let mut win_start = 0usize;

    for pos_idx in 0..order.len() {
        let (xi, vi) = order[pos_idx];
        let pi = raw_pts[vi];
        while win_start < pos_idx && xi - order[win_start].0 > eps {
            win_start += 1;
        }
        let mut found = None;
        for &(_, vj) in &order[win_start..pos_idx] {
            let wid = weld_map[vj];
            if wid == u32::MAX {
                continue;
            }
            if pi.sub(positions[wid as usize]).len_sq() <= eps2 {
                found = Some(wid);
                break;
            }
        }
        let id = match found {
            Some(w) => w,
            None => {
                let nid = positions.len() as u32;
                positions.push(pi);
                uvs.push([pi.x, pi.y]);
                nid
            }
        };
        weld_map[vi] = id;
    }

    let mut faces = Vec::with_capacity(tris.len());
    for ti in 0..tris.len() {
        let a = weld_map[ti * 3];
        let b = weld_map[ti * 3 + 1];
        let c = weld_map[ti * 3 + 2];
        if a == b || b == c || c == a {
            continue;
        }
        let pa = positions[a as usize];
        let pb = positions[b as usize];
        let pc = positions[c as usize];
        let cr = pb.sub(pa).cross(pc.sub(pa));
        if cr.len_sq() < 1e-18 {
            continue;
        }
        let n = cr.normalize();
        let tag = if n.y > 0.7 {
            super::cad_ops::FaceTag::Top
        } else if n.y < -0.7 {
            super::cad_ops::FaceTag::Bottom
        } else {
            super::cad_ops::FaceTag::Side
        };
        faces.push(PolyFace {
            verts: [a, b, c],
            tag,
            surface: Some(super::cad_ops::AnalyticSurface::Plane {
                origin: pa.to_array(),
                normal: n.to_array(),
            }),
        });
    }
    PolyMesh {
        positions,
        uvs,
        faces,
    }
}

/// Removes duplicate identical triangles and cancels opposite-winding zero-volume pairs.
fn dedup_and_cancel_faces_poly(poly: &mut PolyMesh) {
    let mut seen: BTreeMap<[u32; 3], Vec<usize>> = BTreeMap::new();
    let mut alive = vec![true; poly.faces.len()];
    for (idx, f) in poly.faces.iter().enumerate() {
        let [a, b, c] = f.verts;
        if a == b || b == c || c == a {
            alive[idx] = false;
            continue;
        }
        let mut sorted = [a, b, c];
        sorted.sort_unstable();
        let entry = seen.entry(sorted).or_default();
        let mut matched_prev = false;
        for &prev_idx in entry.iter() {
            if !alive[prev_idx] {
                continue;
            }
            let [pa, pb, pc] = poly.faces[prev_idx].verts;
            let same_orient = (a == pa && b == pb && c == pc)
                || (a == pb && b == pc && c == pa)
                || (a == pc && b == pa && c == pb);
            if same_orient {
                alive[idx] = false;
                matched_prev = true;
                break;
            } else {
                // Opposite orientation on identical triangle cancels both zero-thickness walls
                alive[prev_idx] = false;
                alive[idx] = false;
                matched_prev = true;
                break;
            }
        }
        if !matched_prev {
            entry.push(idx);
        }
    }
    let mut kept = Vec::with_capacity(poly.faces.len());
    for (idx, f) in poly.faces.iter().enumerate() {
        if alive[idx] {
            kept.push(f.clone());
        }
    }
    poly.faces = kept;
}

/// Splits triangles whose open boundary edges pass collinearly through another vertex
/// (T-junctions introduced by localized plane splitting), restoring watertight manifold topology.
fn resolve_t_junctions_poly(poly: &mut PolyMesh, _mesh_span: f64) {
    if poly.faces.is_empty() || poly.positions.len() < 3 {
        return;
    }
    let eps = super::constants::INVARIANT_WELD_EPS;
    let eps_sq = eps * eps;
    let mut x_order: Vec<(f64, u32)> = poly
        .positions
        .iter()
        .enumerate()
        .map(|(i, p)| (p.x, i as u32))
        .collect();
    x_order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

    for _pass in 0..8 {
        let mut edge_counts: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for f in &poly.faces {
            let [a, b, c] = f.verts;
            for &(u, v) in &[(a, b), (b, c), (c, a)] {
                let key = if u < v { (u, v) } else { (v, u) };
                *edge_counts.entry(key).or_insert(0) += 1;
            }
        }
        let boundary_edges: BTreeSet<(u32, u32)> = edge_counts
            .into_iter()
            .filter_map(|(edge, count)| (count == 1).then_some(edge))
            .collect();
        if boundary_edges.is_empty() {
            break;
        }

        let mut next_faces: Vec<PolyFace> = Vec::with_capacity(poly.faces.len());
        let mut split_count = 0usize;

        for f in &poly.faces {
            let [a, b, c] = f.verts;
            let tri_edges = [(a, b, c), (b, c, a), (c, a, b)];
            let mut did_split = false;

            for &(u, v, opp) in &tri_edges {
                let key = if u < v { (u, v) } else { (v, u) };
                if !boundary_edges.contains(&key) {
                    continue;
                }
                let pu = poly.positions[u as usize];
                let pv = poly.positions[v as usize];
                let popp = poly.positions[opp as usize];
                let d = pv.sub(pu);
                let len_sq = d.len_sq();
                if len_sq < 1e-12 {
                    continue;
                }
                let min_x = pu.x.min(pv.x) - eps;
                let max_x = pu.x.max(pv.x) + eps;
                let min_y = pu.y.min(pv.y) - eps;
                let max_y = pu.y.max(pv.y) + eps;
                let min_z = pu.z.min(pv.z) - eps;
                let max_z = pu.z.max(pv.z) + eps;

                let lo = x_order.partition_point(|&(x, _)| x < min_x);
                let mut splits: Vec<(f64, u32)> = Vec::new();
                for &(wx, w) in &x_order[lo..] {
                    if wx > max_x {
                        break;
                    }
                    if w == u || w == v || w == opp {
                        continue;
                    }
                    let pw = poly.positions[w as usize];
                    if pw.y < min_y || pw.y > max_y || pw.z < min_z || pw.z > max_z {
                        continue;
                    }
                    if pw.sub(popp).len_sq() <= eps_sq
                        || pw.sub(pu).len_sq() <= eps_sq
                        || pw.sub(pv).len_sq() <= eps_sq
                    {
                        continue;
                    }
                    let rel = pw.sub(pu);
                    let t = rel.dot(d) / len_sq;
                    if t <= 1e-5 || t >= 1.0 - 1e-5 {
                        continue;
                    }
                    let proj = d.scale(t);
                    if rel.sub(proj).len_sq() <= eps_sq {
                        splits.push((t, w));
                    }
                }

                if !splits.is_empty() {
                    splits.sort_unstable_by(|x, y| x.0.total_cmp(&y.0));
                    splits.dedup_by(|x, y| x.1 == y.1);
                    let mut prev = u;
                    for &(_, w) in &splits {
                        next_faces.push(PolyFace {
                            verts: [prev, w, opp],
                            tag: f.tag,
                            surface: f.surface,
                        });
                        prev = w;
                    }
                    next_faces.push(PolyFace {
                        verts: [prev, v, opp],
                        tag: f.tag,
                        surface: f.surface,
                    });
                    split_count += 1;
                    did_split = true;
                    break;
                }
            }

            if !did_split {
                next_faces.push(f.clone());
            }
        }

        poly.faces = next_faces;
        let pruned = prune_degenerate_needle_ears_poly(poly, eps);
        dedup_and_cancel_faces_poly(poly);
        if split_count == 0 && pruned == 0 {
            break;
        }
    }
}

/// Removes zero-altitude collinear needle ears `[u, v, opp]` created by vertex welding where
/// `opp` lies on segment `(u, v)`, edge `(u, v)` is a lone boundary edge (`count == 1`), and
/// both split edges `(u, opp)` and `(opp, v)` are over-shared (`count >= 3`).
fn prune_degenerate_needle_ears_poly(poly: &mut PolyMesh, eps: f64) -> usize {
    let eps_sq = eps * eps;
    let mut edge_counts: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for f in &poly.faces {
        let [a, b, c] = f.verts;
        for &(u, v) in &[(a, b), (b, c), (c, a)] {
            let key = if u < v { (u, v) } else { (v, u) };
            *edge_counts.entry(key).or_insert(0) += 1;
        }
    }
    let mut kept = Vec::with_capacity(poly.faces.len());
    let mut removed = 0usize;
    for f in &poly.faces {
        let [a, b, c] = f.verts;
        let mut is_needle_ear = false;
        for &(u, v, opp) in &[(a, b, c), (b, c, a), (c, a, b)] {
            let k_uv = if u < v { (u, v) } else { (v, u) };
            let k_uo = if u < opp { (u, opp) } else { (opp, u) };
            let k_ov = if opp < v { (opp, v) } else { (v, opp) };
            if edge_counts.get(&k_uv).copied().unwrap_or(0) == 1
                && edge_counts.get(&k_uo).copied().unwrap_or(0) >= 3
                && edge_counts.get(&k_ov).copied().unwrap_or(0) >= 3
            {
                let pu = poly.positions[u as usize];
                let pv = poly.positions[v as usize];
                let po = poly.positions[opp as usize];
                let d = pv.sub(pu);
                let len_sq = d.len_sq();
                if len_sq > 1e-12 {
                    let rel = po.sub(pu);
                    let t = rel.dot(d) / len_sq;
                    if t > 0.0 && t < 1.0 && rel.sub(d.scale(t)).len_sq() <= eps_sq * 4.0 {
                        is_needle_ear = true;
                        break;
                    }
                }
            }
        }
        if is_needle_ear {
            for &(u, v) in &[(a, b), (b, c), (c, a)] {
                let key = if u < v { (u, v) } else { (v, u) };
                if let Some(cnt) = edge_counts.get_mut(&key) {
                    *cnt = cnt.saturating_sub(1);
                }
            }
            removed += 1;
        } else {
            kept.push(f.clone());
        }
    }
    if removed > 0 {
        poly.faces = kept;
    }
    removed
}

// ============================================================================
// Zero-Error Link-Condition Coplanar Edge Collapse (`simplify_coplanar_poly`)
// ============================================================================

/// Collapses strictly coplanar interior edges while enforcing the topological Link Condition
/// (`|N(u) ∩ N(v)| == 2`), preserving exact boundaries, crease edges, and 0.0000 volume error.
pub fn simplify_coplanar_poly(mesh: &PolyMesh) -> PolyMesh {
    let n_v = mesh.positions.len();
    if mesh.faces.len() <= 4 || n_v < 4 {
        return mesh.clone();
    }

    let cos_coplanar = 1.0 - 1e-6;
    let mut faces = mesh.faces.clone();
    let mut face_alive = vec![true; faces.len()];
    let mut remap: Vec<u32> = (0..n_v as u32).collect();
    let resolve = |remap: &[u32], mut x: u32| -> u32 {
        while remap[x as usize] != x {
            x = remap[x as usize];
        }
        x
    };

    for _pass in 0..6 {
        let mut edge_faces: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
        let mut v_neighbors: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); n_v];
        let mut v_faces: Vec<Vec<usize>> = vec![Vec::new(); n_v];

        for (fi, f) in faces.iter().enumerate() {
            if !face_alive[fi] {
                continue;
            }
            let a = resolve(&remap, f.verts[0]);
            let b = resolve(&remap, f.verts[1]);
            let c = resolve(&remap, f.verts[2]);
            v_faces[a as usize].push(fi);
            v_faces[b as usize].push(fi);
            v_faces[c as usize].push(fi);
            for &(u, v) in &[(a, b), (b, c), (c, a)] {
                v_neighbors[u as usize].insert(v);
                v_neighbors[v as usize].insert(u);
                let key = if u < v { (u, v) } else { (v, u) };
                edge_faces.entry(key).or_default().push(fi);
            }
        }

        // Pin any vertex touching a non-coplanar crease or open boundary edge
        let mut pinned = vec![false; n_v];
        let mut face_n: Vec<DVec3> = Vec::with_capacity(faces.len());
        for (fi, f) in faces.iter().enumerate() {
            if !face_alive[fi] {
                face_n.push(DVec3::ZERO);
                continue;
            }
            let pa = mesh.positions[resolve(&remap, f.verts[0]) as usize];
            let pb = mesh.positions[resolve(&remap, f.verts[1]) as usize];
            let pc = mesh.positions[resolve(&remap, f.verts[2]) as usize];
            face_n.push(pb.sub(pa).cross(pc.sub(pa)).normalize());
        }

        for (&(u, v), adj) in &edge_faces {
            let is_interior_flat =
                adj.len() == 2 && face_n[adj[0]].dot(face_n[adj[1]]) >= cos_coplanar;
            if !is_interior_flat {
                pinned[u as usize] = true;
                pinned[v as usize] = true;
            }
        }

        let mut locked = vec![false; n_v];
        let mut collapsed = 0usize;

        for (&(u, v), adj) in &edge_faces {
            if adj.len() != 2 || locked[u as usize] || locked[v as usize] {
                continue;
            }
            // Collapse `v -> u` only when `v` is strictly flat-interior (unpinned)
            let (keep, drop) = if !pinned[v as usize] {
                (u, v)
            } else if !pinned[u as usize] {
                (v, u)
            } else {
                continue;
            };
            // Link condition: strictly 2 shared neighbors
            let common = v_neighbors[keep as usize]
                .intersection(&v_neighbors[drop as usize])
                .count();
            if common != 2 {
                continue;
            }
            // Reject collapse if any surviving triangle incident to `drop` flips orientation
            let p_keep = mesh.positions[keep as usize];
            let mut valid = true;
            for &fi in &v_faces[drop as usize] {
                if !face_alive[fi] {
                    continue;
                }
                let a = resolve(&remap, faces[fi].verts[0]);
                let b = resolve(&remap, faces[fi].verts[1]);
                let c = resolve(&remap, faces[fi].verts[2]);
                if a == keep || b == keep || c == keep {
                    continue;
                }
                let pa = if a == drop { p_keep } else { mesh.positions[a as usize] };
                let pb = if b == drop { p_keep } else { mesh.positions[b as usize] };
                let pc = if c == drop { p_keep } else { mesh.positions[c as usize] };
                let new_cr = pb.sub(pa).cross(pc.sub(pa));
                if new_cr.len_sq() < 1e-16 || new_cr.normalize().dot(face_n[fi]) < cos_coplanar {
                    valid = false;
                    break;
                }
            }
            if !valid {
                continue;
            }

            locked[keep as usize] = true;
            locked[drop as usize] = true;
            for &nb in v_neighbors[keep as usize]
                .iter()
                .chain(v_neighbors[drop as usize].iter())
            {
                locked[nb as usize] = true;
            }

            remap[drop as usize] = keep;
            for &fi in &v_faces[drop as usize] {
                if !face_alive[fi] {
                    continue;
                }
                let a = resolve(&remap, faces[fi].verts[0]);
                let b = resolve(&remap, faces[fi].verts[1]);
                let c = resolve(&remap, faces[fi].verts[2]);
                if a == b || b == c || c == a {
                    face_alive[fi] = false;
                } else {
                    faces[fi].verts = [a, b, c];
                }
            }
            collapsed += 1;
        }
        if collapsed == 0 {
            break;
        }
    }

    let mut new_id = vec![u32::MAX; n_v];
    let mut out_pos = Vec::new();
    let mut out_uvs = Vec::new();
    let mut out_faces = Vec::new();
    for (fi, f) in faces.into_iter().enumerate() {
        if !face_alive[fi] {
            continue;
        }
        let mut verts = [0u32; 3];
        for k in 0..3 {
            let rv = resolve(&remap, f.verts[k]) as usize;
            if new_id[rv] == u32::MAX {
                new_id[rv] = out_pos.len() as u32;
                out_pos.push(mesh.positions[rv]);
                out_uvs.push(mesh.uvs.get(rv).copied().unwrap_or([0.0, 0.0]));
            }
            verts[k] = new_id[rv];
        }
        if verts[0] != verts[1] && verts[1] != verts[2] && verts[2] != verts[0] {
            out_faces.push(PolyFace {
                verts,
                tag: f.tag,
                surface: f.surface,
            });
        }
    }

    PolyMesh {
        positions: out_pos,
        uvs: out_uvs,
        faces: out_faces,
    }
}
