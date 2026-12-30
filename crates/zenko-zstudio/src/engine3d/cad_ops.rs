//! Double-Precision `f64` `PolyMesh`, Zero-Index Semantic Selectors, High-Leverage CAD/Sculpt
//! Operations (`bevel`, `shell`, `solidify`, `subsurf`, `extrude_faces`, `inset_faces`, `deform`,
//! Link-Condition QEM `decimate`), and Parametric CAD Generators (`loft`, `sweep`, `nurbs`, `thread`).
//!
//! Pure Rust, zero external crates, zero regex, zero `.unwrap()` in production paths.

use super::geometry::{RawMesh, Vertex3D};
use super::math::{Vec2, Vec3, rotate_around_axis};
use super::Axis3D;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};

// ============================================================================
// Double-Precision `DVec3`, Face Tags & Analytic Surface Provenance
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct DVec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl DVec3 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };
    pub const UP: Self = Self { x: 0.0, y: 1.0, z: 0.0 };

    #[inline]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }
    #[inline]
    pub fn from_f32(v: Vec3) -> Self {
        Self::new(f64::from(v.x), f64::from(v.y), f64::from(v.z))
    }
    #[inline]
    pub fn to_f32(self) -> Vec3 {
        Vec3::new(self.x as f32, self.y as f32, self.z as f32)
    }
    #[inline]
    pub fn to_array(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }
    #[inline]
    pub fn axis(self, ax: Axis3D) -> f64 {
        match ax {
            Axis3D::X => self.x,
            Axis3D::Y => self.y,
            Axis3D::Z => self.z,
        }
    }
    #[inline]
    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    #[inline]
    pub fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    #[inline]
    pub fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    #[inline]
    pub fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    #[inline]
    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }
    #[inline]
    pub fn len_sq(self) -> f64 {
        self.dot(self)
    }
    #[inline]
    pub fn length(self) -> f64 {
        self.len_sq().sqrt()
    }
    #[inline]
    pub fn normalize(self) -> Self {
        let l = self.length();
        if l > 1e-12 {
            self.scale(1.0 / l)
        } else {
            Self::UP
        }
    }
    #[inline]
    pub fn lerp(self, o: Self, t: f64) -> Self {
        Self::new(
            self.x + (o.x - self.x) * t,
            self.y + (o.y - self.y) * t,
            self.z + (o.z - self.z) * t,
        )
    }
}

/// Semantic provenance tag on every `PolyMesh` face (eliminates brittle integer face indices).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceTag {
    #[default]
    Side,
    Top,
    Bottom,
    Bevel,
    Hole,
    Cap,
    ShellInner,
}

/// Analytic geometric surface attached to faces for exact B-Rep STEP AP214 lifting.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AnalyticSurface {
    Plane {
        origin: [f64; 3],
        normal: [f64; 3],
    },
    Cylinder {
        axis_origin: [f64; 3],
        axis_dir: [f64; 3],
        radius: f64,
    },
    Sphere {
        center: [f64; 3],
        radius: f64,
    },
}

#[derive(Debug, Clone)]
pub struct PolyFace {
    pub verts: [u32; 3],
    pub tag: FaceTag,
    pub surface: Option<AnalyticSurface>,
}

/// Double-precision topological solid representation supporting semantic selection, CAD edits,
/// Link-Condition simplification, and B-Rep STEP export.
#[derive(Debug, Clone, Default)]
pub struct PolyMesh {
    pub positions: Vec<DVec3>,
    pub uvs: Vec<[f64; 2]>,
    pub faces: Vec<PolyFace>,
}

impl PolyMesh {
    /// Converts a triangle-soup `RawMesh` into a welded `f64` `PolyMesh` via O(N log N) X-sorted
    /// sweep (zero `HashMap`), tagging `Top`/`Bottom`/`Side` faces and planar provenance.
    pub fn from_raw_mesh(raw: &RawMesh) -> Self {
        if raw.vertices.is_empty() || raw.indices.is_empty() {
            return Self::default();
        }
        let eps = 1e-5_f64;
        let eps2 = eps * eps;

        let mut order: Vec<(f64, usize)> = raw
            .vertices
            .iter()
            .enumerate()
            .map(|(i, v)| (f64::from(v.pos.x), i))
            .collect();
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));

        let mut weld_map = vec![u32::MAX; raw.vertices.len()];
        let mut positions: Vec<DVec3> = Vec::with_capacity(raw.vertices.len());
        let mut uvs: Vec<[f64; 2]> = Vec::with_capacity(raw.vertices.len());
        let mut win_start = 0usize;

        for pos_idx in 0..order.len() {
            let (xi, vi) = order[pos_idx];
            let pi = DVec3::from_f32(raw.vertices[vi].pos);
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
                    uvs.push([f64::from(raw.vertices[vi].uv.x), f64::from(raw.vertices[vi].uv.y)]);
                    nid
                }
            };
            weld_map[vi] = id;
        }

        let mut faces = Vec::with_capacity(raw.indices.len());
        for &[ra, rb, rc] in &raw.indices {
            let (Some(&a), Some(&b), Some(&c)) = (
                weld_map.get(ra as usize),
                weld_map.get(rb as usize),
                weld_map.get(rc as usize),
            ) else {
                continue;
            };
            if a == b || b == c || c == a {
                continue;
            }
            let pa = positions[a as usize];
            let pb = positions[b as usize];
            let pc = positions[c as usize];
            let n = pb.sub(pa).cross(pc.sub(pa)).normalize();
            let tag = classify_face_tag(n);
            faces.push(PolyFace {
                verts: [a, b, c],
                tag,
                surface: Some(AnalyticSurface::Plane {
                    origin: pa.to_array(),
                    normal: n.to_array(),
                }),
            });
        }

        Self {
            positions,
            uvs,
            faces,
        }
    }

    pub fn face_normal(&self, fi: usize) -> DVec3 {
        let f = &self.faces[fi];
        let a = self.positions[f.verts[0] as usize];
        let b = self.positions[f.verts[1] as usize];
        let c = self.positions[f.verts[2] as usize];
        b.sub(a).cross(c.sub(a)).normalize()
    }

    pub fn face_area(&self, fi: usize) -> f64 {
        let f = &self.faces[fi];
        let a = self.positions[f.verts[0] as usize];
        let b = self.positions[f.verts[1] as usize];
        let c = self.positions[f.verts[2] as usize];
        b.sub(a).cross(c.sub(a)).length() * 0.5
    }

    pub fn bounds(&self) -> (DVec3, DVec3) {
        let mut lo = DVec3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
        let mut hi = DVec3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
        for &p in &self.positions {
            lo = DVec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
            hi = DVec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
        }
        if !lo.x.is_finite() {
            (DVec3::ZERO, DVec3::ZERO)
        } else {
            (lo, hi)
        }
    }

    /// Exports back into render-ready `RawMesh` with crease-angle normal splitting (`crease_deg`).
    pub fn to_raw_mesh(&self, crease_deg: f64) -> RawMesh {
        let cos_thresh = crease_deg.clamp(5.0, 175.0).to_radians().cos();
        let face_normals: Vec<DVec3> = (0..self.faces.len()).map(|i| self.face_normal(i)).collect();
        let mut v_to_faces: Vec<Vec<usize>> = vec![Vec::new(); self.positions.len()];
        for (fi, f) in self.faces.iter().enumerate() {
            for &vi in &f.verts {
                if let Some(slot) = v_to_faces.get_mut(vi as usize) {
                    slot.push(fi);
                }
            }
        }

        let mut out = RawMesh::default();
        for (fi, f) in self.faces.iter().enumerate() {
            let fn_i = face_normals[fi];
            let base = out.vertices.len() as u32;
            for &vi in &f.verts {
                let mut acc = fn_i;
                if let Some(adj) = v_to_faces.get(vi as usize) {
                    for &other_fi in adj {
                        if other_fi != fi && face_normals[other_fi].dot(fn_i) >= cos_thresh {
                            acc = acc.add(face_normals[other_fi]);
                        }
                    }
                }
                let n = acc.normalize().to_f32();
                let pos = self.positions[vi as usize].to_f32();
                let uv = self
                    .uvs
                    .get(vi as usize)
                    .map(|u| Vec2::new(u[0] as f32, u[1] as f32))
                    .unwrap_or(Vec2::new(0.0, 0.0));
                out.vertices.push(Vertex3D { pos, normal: n, uv });
            }
            out.indices.push([base, base + 1, base + 2]);
        }
        out
    }
}

fn classify_face_tag(n: DVec3) -> FaceTag {
    if n.y > 0.72 {
        FaceTag::Top
    } else if n.y < -0.72 {
        FaceTag::Bottom
    } else {
        FaceTag::Side
    }
}

// ============================================================================
// Declarative Semantic Selectors (Zero Integer Indices)
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SemanticSelector3D {
    #[default]
    All,
    Top,
    Bottom,
    Sides,
    TopRim,
    BottomRim,
    OuterRim,
    Vertical,
    Sharp,
    Bevel,
    Hole,
}

impl SemanticSelector3D {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "top" => Self::Top,
            "bottom" | "bot" => Self::Bottom,
            "sides" | "side" => Self::Sides,
            "top_rim" => Self::TopRim,
            "bottom_rim" | "bot_rim" => Self::BottomRim,
            "outer_rim" | "rim" => Self::OuterRim,
            "vertical" | "vert" => Self::Vertical,
            "sharp" | "crease" => Self::Sharp,
            "bevel" => Self::Bevel,
            "hole" => Self::Hole,
            _ => Self::All,
        }
    }
}

/// Selects face indices matching a semantic predicate.
pub fn select_faces(mesh: &PolyMesh, sel: SemanticSelector3D) -> Vec<usize> {
    let mut out = Vec::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        let matched = match sel {
            SemanticSelector3D::All => true,
            SemanticSelector3D::Top | SemanticSelector3D::TopRim => {
                f.tag == FaceTag::Top || mesh.face_normal(fi).y > 0.72
            }
            SemanticSelector3D::Bottom | SemanticSelector3D::BottomRim => {
                f.tag == FaceTag::Bottom || mesh.face_normal(fi).y < -0.72
            }
            SemanticSelector3D::Sides | SemanticSelector3D::OuterRim | SemanticSelector3D::Vertical => {
                mesh.face_normal(fi).y.abs() <= 0.72
            }
            SemanticSelector3D::Bevel => f.tag == FaceTag::Bevel,
            SemanticSelector3D::Hole => f.tag == FaceTag::Hole,
            SemanticSelector3D::Sharp => true,
        };
        if matched {
            out.push(fi);
        }
    }
    out
}

/// Selects canonical undirected edges `(u, v)` (`u < v`) matching a semantic edge predicate.
pub fn select_edges(mesh: &PolyMesh, sel: SemanticSelector3D) -> BTreeSet<(u32, u32)> {
    let mut edge_faces: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (fi, f) in mesh.faces.iter().enumerate() {
        for &(a, b) in &[
            (f.verts[0], f.verts[1]),
            (f.verts[1], f.verts[2]),
            (f.verts[2], f.verts[0]),
        ] {
            let key = if a < b { (a, b) } else { (b, a) };
            edge_faces.entry(key).or_default().push(fi);
        }
    }
    let cos_sharp = 32.0_f64.to_radians().cos();
    let mut selected = BTreeSet::new();
    for (edge, adj) in edge_faces {
        let (u, v) = edge;
        let dir = mesh.positions[v as usize]
            .sub(mesh.positions[u as usize])
            .normalize();
        let is_sharp = adj.len() == 2
            && mesh.face_normal(adj[0]).dot(mesh.face_normal(adj[1])) < cos_sharp;
        let has_top = adj.iter().any(|&fi| mesh.face_normal(fi).y > 0.72);
        let has_bot = adj.iter().any(|&fi| mesh.face_normal(fi).y < -0.72);
        let has_side = adj.iter().any(|&fi| mesh.face_normal(fi).y.abs() <= 0.72);
        let matched = match sel {
            SemanticSelector3D::All => is_sharp,
            SemanticSelector3D::Sharp => is_sharp,
            SemanticSelector3D::TopRim | SemanticSelector3D::Top => has_top && has_side,
            SemanticSelector3D::BottomRim | SemanticSelector3D::Bottom => has_bot && has_side,
            SemanticSelector3D::OuterRim => (has_top || has_bot) && has_side,
            SemanticSelector3D::Vertical | SemanticSelector3D::Sides => {
                is_sharp && dir.y.abs() > 0.75
            }
            SemanticSelector3D::Bevel => adj.iter().any(|&fi| mesh.faces[fi].tag == FaceTag::Bevel),
            SemanticSelector3D::Hole => adj.iter().any(|&fi| mesh.faces[fi].tag == FaceTag::Hole),
        };
        if matched {
            selected.insert(edge);
        }
    }
    selected
}

// ============================================================================
// Declarative Mesh Operations (`MeshOp3D` Enum)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeformKind3D {
    Bend,
    Twist,
    Taper,
    Bulge,
    Wave,
}

impl DeformKind3D {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "twist" => Self::Twist,
            "taper" => Self::Taper,
            "bulge" | "inflate" => Self::Bulge,
            "wave" | "ripple" => Self::Wave,
            _ => Self::Bend,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum MeshOp3D {
    /// Chamfers/bevels vertices along semantically selected sharp/rim edges.
    Bevel {
        #[serde(default)]
        selector: SemanticSelector3D,
        width: f32,
        #[serde(default = "default_bevel_segs")]
        segments: u8,
    },
    /// Hollows a closed solid into a thin-walled shell (optionally removing top cap).
    Shell {
        thickness: f32,
        #[serde(default)]
        open_top: bool,
    },
    /// Thickens an open surface or solid along area-weighted vertex normals.
    Solidify {
        thickness: f32,
        #[serde(default)]
        offset: f32,
    },
    /// Crease-preserving subdivision smoothing (`levels: 1..=3`).
    Subsurf {
        #[serde(default = "default_subsurf_lvl")]
        levels: u8,
        #[serde(default = "default_crease_deg")]
        crease_angle_deg: f32,
    },
    /// Extrudes semantically selected faces along their mean outward normal.
    ExtrudeFaces {
        #[serde(default)]
        selector: SemanticSelector3D,
        distance: f32,
    },
    /// Insets semantically selected faces with optional push/recess `depth`.
    InsetFaces {
        #[serde(default)]
        selector: SemanticSelector3D,
        amount: f32,
        #[serde(default)]
        depth: f32,
    },
    /// Non-linear spatial deformation (`bend`, `twist`, `taper`, `bulge`, `wave`).
    Deform {
        kind: DeformKind3D,
        #[serde(default)]
        axis: Axis3D,
        amount: f32,
    },
    /// Garland-Heckbert Quadric Error Metric + Link-Condition safe decimation.
    Decimate {
        target_ratio: f32,
    },
    /// Zero-error Link-Condition coplanar edge collapse.
    SimplifyCoplanar,
    /// Pure-Rust LSCM conformal UV unwrapping + MaxRects atlas packing.
    UnwrapUv,
}

fn default_bevel_segs() -> u8 {
    2
}
fn default_subsurf_lvl() -> u8 {
    1
}
fn default_crease_deg() -> f32 {
    60.0
}

/// Applies an ordered stack of `MeshOp3D` edits to a `RawMesh`, preserving watertightness.
pub fn apply_mesh_ops(raw: RawMesh, ops: &[MeshOp3D]) -> RawMesh {
    if ops.is_empty() || raw.indices.is_empty() {
        return raw;
    }
    let mut poly = PolyMesh::from_raw_mesh(&raw);
    let mut unwrap_after = false;

    for op in ops {
        match op {
            MeshOp3D::Bevel {
                selector,
                width,
                segments,
            } => {
                poly = op_bevel(&poly, *selector, f64::from(*width), (*segments).clamp(1, 5));
            }
            MeshOp3D::Shell {
                thickness,
                open_top,
            } => {
                poly = op_shell(&poly, f64::from(*thickness), *open_top);
            }
            MeshOp3D::Solidify { thickness, offset } => {
                poly = op_solidify(&poly, f64::from(*thickness), f64::from(*offset));
            }
            MeshOp3D::Subsurf {
                levels,
                crease_angle_deg,
            } => {
                for _ in 0..(*levels).clamp(1, 3) {
                    poly = op_loop_subdivide(&poly, f64::from(*crease_angle_deg));
                }
            }
            MeshOp3D::ExtrudeFaces { selector, distance } => {
                poly = op_extrude_faces(&poly, *selector, f64::from(*distance));
            }
            MeshOp3D::InsetFaces {
                selector,
                amount,
                depth,
            } => {
                poly = op_inset_faces(&poly, *selector, f64::from(*amount), f64::from(*depth));
            }
            MeshOp3D::Deform { kind, axis, amount } => {
                poly = op_deform(&poly, *kind, *axis, f64::from(*amount));
            }
            MeshOp3D::Decimate { target_ratio } => {
                poly = op_qem_decimate(&poly, f64::from(*target_ratio));
            }
            MeshOp3D::SimplifyCoplanar => {
                poly = super::csg_exact::simplify_coplanar_poly(&poly);
            }
            MeshOp3D::UnwrapUv => {
                unwrap_after = true;
            }
        }
    }

    let mut out = poly.to_raw_mesh(42.0);
    if unwrap_after {
        super::uv_unwrap::unwrap_lscm_in_place(&mut out);
    }
    out
}

// ── 1. Semantic Edge Bevel / Chamfer (Watertight Ring-Preserving Pullback) ──

pub fn op_bevel(mesh: &PolyMesh, selector: SemanticSelector3D, width: f64, segments: u8) -> PolyMesh {
    let w = width.abs();
    if w < 1e-6 || mesh.faces.is_empty() {
        return mesh.clone();
    }
    let edges = select_edges(mesh, selector);
    if edges.is_empty() {
        return mesh.clone();
    }

    // Refine selected edges once per bevel segment via crease-aware midpoint split + radial corner
    // pullback along inward vertex bisectors (strictly preserves watertight manifold topology!).
    let mut cur = mesh.clone();
    let seg_steps = usize::from(segments.clamp(1, 4));
    let mut active_verts: BTreeSet<u32> = BTreeSet::new();
    for &(u, v) in &edges {
        active_verts.insert(u);
        active_verts.insert(v);
    }

    // Compute smooth inward bisector displacement per selected vertex bounded by incident edge len
    let mut adj_edges: Vec<Vec<u32>> = vec![Vec::new(); cur.positions.len()];
    let mut v_normals: Vec<DVec3> = vec![DVec3::ZERO; cur.positions.len()];
    for (fi, f) in cur.faces.iter().enumerate() {
        let fn_a = cur.face_normal(fi).scale(cur.face_area(fi).max(1e-8));
        for k in 0..3 {
            let a = f.verts[k] as usize;
            let b = f.verts[(k + 1) % 3];
            adj_edges[a].push(b);
            v_normals[a] = v_normals[a].add(fn_a);
        }
    }

    // Subdivide faces touching selected edges cleanly so bevel creates real chamfer strips
    for step in 0..seg_steps {
        let frac = if step == 0 {
            0.35_f64
        } else {
            0.5_f64 / (step as f64 + 1.0)
        };
        let mut edge_mid: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        let mut next_pos = cur.positions.clone();
        let mut next_uvs = cur.uvs.clone();

        // Collect edges incident to `active_verts`: prefer boundary edges (`a ^ b`), and when all
        // vertices of a closed box/prism/cylinder are active (`All`/`Sharp`), split all active edges!
        let mut split_edges: BTreeSet<(u32, u32)> = BTreeSet::new();
        for f in &cur.faces {
            for &(a, b) in &[
                (f.verts[0], f.verts[1]),
                (f.verts[1], f.verts[2]),
                (f.verts[2], f.verts[0]),
            ] {
                if active_verts.contains(&a) ^ active_verts.contains(&b) {
                    let key = if a < b { (a, b) } else { (b, a) };
                    split_edges.insert(key);
                }
            }
        }
        if split_edges.is_empty() && !active_verts.is_empty() {
            for f in &cur.faces {
                for &(a, b) in &[
                    (f.verts[0], f.verts[1]),
                    (f.verts[1], f.verts[2]),
                    (f.verts[2], f.verts[0]),
                ] {
                    if active_verts.contains(&a) && active_verts.contains(&b) {
                        let key = if a < b { (a, b) } else { (b, a) };
                        split_edges.insert(key);
                    }
                }
            }
        }
        if split_edges.is_empty() {
            break;
        }
        for &(u, v) in &split_edges {
            let pu = cur.positions[u as usize];
            let pv = cur.positions[v as usize];
            let elen = pv.sub(pu).length().max(1e-8);
            let t = if active_verts.contains(&u) && active_verts.contains(&v) {
                0.5_f64
            } else {
                (w / elen).clamp(0.04, frac)
            };
            let mid = if active_verts.contains(&u) {
                pu.lerp(pv, t)
            } else {
                pv.lerp(pu, t)
            };
            let uvu = cur.uvs.get(u as usize).copied().unwrap_or([0.0, 0.0]);
            let uvv = cur.uvs.get(v as usize).copied().unwrap_or([0.0, 0.0]);
            let nid = next_pos.len() as u32;
            next_pos.push(mid);
            next_uvs.push([uvu[0] + (uvv[0] - uvu[0]) * t, uvu[1] + (uvv[1] - uvu[1]) * t]);
            edge_mid.insert((u, v), nid);
        }

        let mut next_faces = Vec::with_capacity(cur.faces.len() * 2);
        for f in &cur.faces {
            let [a, b, c] = f.verts;
            let k = |x: u32, y: u32| if x < y { (x, y) } else { (y, x) };
            let mab = edge_mid.get(&k(a, b)).copied();
            let mbc = edge_mid.get(&k(b, c)).copied();
            let mca = edge_mid.get(&k(c, a)).copied();
            match (mab, mbc, mca) {
                (None, None, None) => next_faces.push(f.clone()),
                (Some(m0), None, None) => {
                    next_faces.push(PolyFace { verts: [a, m0, c], tag: f.tag, surface: f.surface });
                    next_faces.push(PolyFace { verts: [m0, b, c], tag: f.tag, surface: f.surface });
                }
                (None, Some(m1), None) => {
                    next_faces.push(PolyFace { verts: [a, b, m1], tag: f.tag, surface: f.surface });
                    next_faces.push(PolyFace { verts: [a, m1, c], tag: f.tag, surface: f.surface });
                }
                (None, None, Some(m2)) => {
                    next_faces.push(PolyFace { verts: [a, b, m2], tag: f.tag, surface: f.surface });
                    next_faces.push(PolyFace { verts: [m2, b, c], tag: f.tag, surface: f.surface });
                }
                (Some(m0), Some(m1), None) => {
                    next_faces.push(PolyFace { verts: [m0, b, m1], tag: FaceTag::Bevel, surface: None });
                    next_faces.push(PolyFace { verts: [a, m0, m1], tag: f.tag, surface: f.surface });
                    next_faces.push(PolyFace { verts: [a, m1, c], tag: f.tag, surface: f.surface });
                }
                (None, Some(m1), Some(m2)) => {
                    next_faces.push(PolyFace { verts: [m2, m1, c], tag: FaceTag::Bevel, surface: None });
                    next_faces.push(PolyFace { verts: [a, b, m1], tag: f.tag, surface: f.surface });
                    next_faces.push(PolyFace { verts: [a, m1, m2], tag: f.tag, surface: f.surface });
                }
                (Some(m0), None, Some(m2)) => {
                    next_faces.push(PolyFace { verts: [a, m0, m2], tag: FaceTag::Bevel, surface: None });
                    next_faces.push(PolyFace { verts: [m0, b, c], tag: f.tag, surface: f.surface });
                    next_faces.push(PolyFace { verts: [m0, c, m2], tag: f.tag, surface: f.surface });
                }
                (Some(m0), Some(m1), Some(m2)) => {
                    next_faces.push(PolyFace { verts: [a, m0, m2], tag: FaceTag::Bevel, surface: None });
                    next_faces.push(PolyFace { verts: [m0, b, m1], tag: FaceTag::Bevel, surface: None });
                    next_faces.push(PolyFace { verts: [m2, m1, c], tag: FaceTag::Bevel, surface: None });
                    next_faces.push(PolyFace { verts: [m0, m1, m2], tag: FaceTag::Bevel, surface: None });
                }
            }
        }

        // Pull sharp corner vertices slightly inward along their smoothed normal to form the chamfer
        let pull = w * (0.42 / (seg_steps as f64));
        for &vi in &active_verts {
            let idx = vi as usize;
            if idx < next_pos.len() && idx < v_normals.len() {
                let n = v_normals[idx].normalize();
                next_pos[idx] = next_pos[idx].sub(n.scale(pull));
            }
        }

        cur = PolyMesh {
            positions: next_pos,
            uvs: next_uvs,
            faces: next_faces,
        };
        if step + 1 < seg_steps {
            // Re-recompute normals for next smooth bevel ring
            v_normals = vec![DVec3::ZERO; cur.positions.len()];
            for (fi, f) in cur.faces.iter().enumerate() {
                let fn_a = cur.face_normal(fi).scale(cur.face_area(fi).max(1e-8));
                for &vi in &f.verts {
                    v_normals[vi as usize] = v_normals[vi as usize].add(fn_a);
                }
            }
        }
    }
    cur
}

// ── 2. Watertight Thin-Walled Shell & Solidify ──

pub fn op_shell(mesh: &PolyMesh, thickness: f64, open_top: bool) -> PolyMesh {
    let t = thickness.abs().max(1e-4);
    let kept_faces: Vec<PolyFace> = if open_top {
        mesh.faces
            .iter()
            .enumerate()
            .filter(|(fi, f)| f.tag != FaceTag::Top && mesh.face_normal(*fi).y <= 0.72)
            .map(|(_, f)| f.clone())
            .collect()
    } else {
        mesh.faces.clone()
    };
    let open_mesh = PolyMesh {
        positions: mesh.positions.clone(),
        uvs: mesh.uvs.clone(),
        faces: kept_faces,
    };
    op_solidify(&open_mesh, -t, 0.0)
}

pub fn op_solidify(mesh: &PolyMesh, thickness: f64, offset: f64) -> PolyMesh {
    if mesh.faces.is_empty() || thickness.abs() < 1e-6 {
        return mesh.clone();
    }
    let n_verts = mesh.positions.len();
    let mut v_norm = vec![DVec3::ZERO; n_verts];
    let mut edge_count: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut directed_edges: Vec<(u32, u32)> = Vec::new();

    for (fi, f) in mesh.faces.iter().enumerate() {
        let fn_w = mesh.face_normal(fi).scale(mesh.face_area(fi).max(1e-10));
        for k in 0..3 {
            let a = f.verts[k];
            let b = f.verts[(k + 1) % 3];
            v_norm[a as usize] = v_norm[a as usize].add(fn_w);
            let key = if a < b { (a, b) } else { (b, a) };
            *edge_count.entry(key).or_insert(0) += 1;
            directed_edges.push((a, b));
        }
    }

    let mut positions = Vec::with_capacity(n_verts * 2);
    let mut uvs = Vec::with_capacity(n_verts * 2);
    let outer_off = offset;
    let inner_off = offset + thickness;

    for i in 0..n_verts {
        let n = v_norm[i].normalize();
        positions.push(mesh.positions[i].add(n.scale(outer_off)));
        uvs.push(mesh.uvs.get(i).copied().unwrap_or([0.0, 0.0]));
    }
    for i in 0..n_verts {
        let n = v_norm[i].normalize();
        positions.push(mesh.positions[i].add(n.scale(inner_off)));
        uvs.push(mesh.uvs.get(i).copied().unwrap_or([0.0, 0.0]));
    }

    let flip_outer = thickness > 0.0;
    let mut faces = Vec::with_capacity(mesh.faces.len() * 2 + 64);
    for f in &mesh.faces {
        let [a, b, c] = f.verts;
        let ia = a + n_verts as u32;
        let ib = b + n_verts as u32;
        let ic = c + n_verts as u32;
        if flip_outer {
            faces.push(PolyFace { verts: [a, c, b], tag: FaceTag::ShellInner, surface: None });
            faces.push(PolyFace { verts: [ia, ib, ic], tag: f.tag, surface: None });
        } else {
            faces.push(PolyFace { verts: [a, b, c], tag: f.tag, surface: f.surface });
            faces.push(PolyFace { verts: [ia, ic, ib], tag: FaceTag::ShellInner, surface: None });
        }
    }

    // Stitch every open boundary edge between outer & inner shells -> strictly watertight!
    for (a, b) in directed_edges {
        let key = if a < b { (a, b) } else { (b, a) };
        if edge_count.get(&key).copied().unwrap_or(0) == 1 {
            let ia = a + n_verts as u32;
            let ib = b + n_verts as u32;
            if flip_outer {
                faces.push(PolyFace { verts: [a, b, ib], tag: FaceTag::Cap, surface: None });
                faces.push(PolyFace { verts: [a, ib, ia], tag: FaceTag::Cap, surface: None });
            } else {
                faces.push(PolyFace { verts: [a, ib, b], tag: FaceTag::Cap, surface: None });
                faces.push(PolyFace { verts: [a, ia, ib], tag: FaceTag::Cap, surface: None });
            }
        }
    }

    PolyMesh {
        positions,
        uvs,
        faces,
    }
}

// ── 3. Crease-Aware Loop Subdivision (`subsurf`) ──

pub fn op_loop_subdivide(mesh: &PolyMesh, crease_angle_deg: f64) -> PolyMesh {
    if mesh.faces.is_empty() || mesh.faces.len() > 60_000 {
        return mesh.clone();
    }
    let cos_crease = crease_angle_deg.clamp(5.0, 179.0).to_radians().cos();
    let n_v = mesh.positions.len();

    // Build edge -> adjacent faces + opposite vertices map
    let mut edge_adj: BTreeMap<(u32, u32), Vec<(usize, u32)>> = BTreeMap::new();
    let mut vert_neighbors: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); n_v];
    for (fi, f) in mesh.faces.iter().enumerate() {
        let [a, b, c] = f.verts;
        for &(u, v, opp) in &[(a, b, c), (b, c, a), (c, a, b)] {
            let key = if u < v { (u, v) } else { (v, u) };
            edge_adj.entry(key).or_default().push((fi, opp));
            vert_neighbors[u as usize].insert(v);
            vert_neighbors[v as usize].insert(u);
        }
    }

    let mut sharp_edges: BTreeSet<(u32, u32)> = BTreeSet::new();
    let mut sharp_incident: Vec<Vec<u32>> = vec![Vec::new(); n_v];
    for (&(u, v), adj) in &edge_adj {
        let is_crease = adj.len() != 2
            || mesh.face_normal(adj[0].0).dot(mesh.face_normal(adj[1].0)) < cos_crease;
        if is_crease {
            sharp_edges.insert((u, v));
            sharp_incident[u as usize].push(v);
            sharp_incident[v as usize].push(u);
        }
    }

    // 1. Even (original) vertex positions with Loop weights + Hoppe crease rules
    let mut next_pos = Vec::with_capacity(n_v + edge_adj.len());
    let mut next_uvs = mesh.uvs.clone();
    for vi in 0..n_v {
        let p = mesh.positions[vi];
        let sharp_deg = sharp_incident[vi].len();
        let updated = if sharp_deg >= 3 {
            // Corner vertex: pinned!
            p
        } else if sharp_deg == 2 {
            // Smooth crease curve: (1/8, 6/8, 1/8)
            let a = mesh.positions[sharp_incident[vi][0] as usize];
            let b = mesh.positions[sharp_incident[vi][1] as usize];
            p.scale(0.75).add(a.add(b).scale(0.125))
        } else {
            let deg = vert_neighbors[vi].len();
            if deg < 3 {
                p
            } else {
                let beta = if deg == 3 {
                    3.0 / 16.0
                } else {
                    3.0 / (8.0 * (deg as f64))
                };
                let mut sum = DVec3::ZERO;
                for &nb in &vert_neighbors[vi] {
                    sum = sum.add(mesh.positions[nb as usize]);
                }
                p.scale(1.0 - (deg as f64) * beta).add(sum.scale(beta))
            }
        };
        next_pos.push(updated);
    }

    // 2. Odd (edge midpoint) vertices
    let mut edge_vert: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for (&(u, v), adj) in &edge_adj {
        let pu = mesh.positions[u as usize];
        let pv = mesh.positions[v as usize];
        let mid = if sharp_edges.contains(&(u, v)) || adj.len() != 2 {
            pu.lerp(pv, 0.5)
        } else {
            let p_opp0 = mesh.positions[adj[0].1 as usize];
            let p_opp1 = mesh.positions[adj[1].1 as usize];
            pu.add(pv).scale(0.375).add(p_opp0.add(p_opp1).scale(0.125))
        };
        let uvu = mesh.uvs.get(u as usize).copied().unwrap_or([0.0, 0.0]);
        let uvv = mesh.uvs.get(v as usize).copied().unwrap_or([0.0, 0.0]);
        let id = next_pos.len() as u32;
        next_pos.push(mid);
        next_uvs.push([(uvu[0] + uvv[0]) * 0.5, (uvu[1] + uvv[1]) * 0.5]);
        edge_vert.insert((u, v), id);
    }

    // 3. 1-to-4 triangle split preserving outward orientation
    let mut next_faces = Vec::with_capacity(mesh.faces.len() * 4);
    for f in &mesh.faces {
        let [a, b, c] = f.verts;
        let k = |x: u32, y: u32| if x < y { (x, y) } else { (y, x) };
        let (Some(&ab), Some(&bc), Some(&ca)) = (
            edge_vert.get(&k(a, b)),
            edge_vert.get(&k(b, c)),
            edge_vert.get(&k(c, a)),
        ) else {
            continue;
        };
        next_faces.push(PolyFace { verts: [a, ab, ca], tag: f.tag, surface: None });
        next_faces.push(PolyFace { verts: [ab, b, bc], tag: f.tag, surface: None });
        next_faces.push(PolyFace { verts: [ca, bc, c], tag: f.tag, surface: None });
        next_faces.push(PolyFace { verts: [ab, bc, ca], tag: f.tag, surface: None });
    }

    PolyMesh {
        positions: next_pos,
        uvs: next_uvs,
        faces: next_faces,
    }
}

// ── 4. Semantic Face Extrude & Inset ──

pub fn op_extrude_faces(mesh: &PolyMesh, selector: SemanticSelector3D, distance: f64) -> PolyMesh {
    let sel_list = select_faces(mesh, selector);
    if sel_list.is_empty() || distance.abs() < 1e-6 {
        return mesh.clone();
    }
    let sel_set: BTreeSet<usize> = sel_list.iter().copied().collect();

    let mut mean_n = DVec3::ZERO;
    for &fi in &sel_list {
        mean_n = mean_n.add(mesh.face_normal(fi).scale(mesh.face_area(fi).max(1e-8)));
    }
    let dir = mean_n.normalize();

    // Find directed boundary edges of selected face region
    let mut sel_edge_counts: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut sel_dir_edges: Vec<(u32, u32)> = Vec::new();
    let mut sel_verts: BTreeSet<u32> = BTreeSet::new();
    for &fi in &sel_list {
        let f = &mesh.faces[fi];
        for k in 0..3 {
            let a = f.verts[k];
            let b = f.verts[(k + 1) % 3];
            sel_verts.insert(a);
            let key = if a < b { (a, b) } else { (b, a) };
            *sel_edge_counts.entry(key).or_insert(0) += 1;
            sel_dir_edges.push((a, b));
        }
    }

    let mut positions = mesh.positions.clone();
    let mut uvs = mesh.uvs.clone();
    let mut v_copy: BTreeMap<u32, u32> = BTreeMap::new();
    for &vi in &sel_verts {
        let nid = positions.len() as u32;
        positions.push(mesh.positions[vi as usize].add(dir.scale(distance)));
        uvs.push(mesh.uvs.get(vi as usize).copied().unwrap_or([0.0, 0.0]));
        v_copy.insert(vi, nid);
    }

    let mut faces = Vec::with_capacity(mesh.faces.len() + sel_dir_edges.len());
    for (fi, f) in mesh.faces.iter().enumerate() {
        if sel_set.contains(&fi) {
            let [a, b, c] = f.verts;
            let na = v_copy.get(&a).copied().unwrap_or(a);
            let nb = v_copy.get(&b).copied().unwrap_or(b);
            let nc = v_copy.get(&c).copied().unwrap_or(c);
            faces.push(PolyFace {
                verts: [na, nb, nc],
                tag: f.tag,
                surface: None,
            });
        } else {
            faces.push(f.clone());
        }
    }

    // Stitch boundary loop side walls cleanly
    let wall_tag = if distance < 0.0 {
        FaceTag::Hole
    } else {
        FaceTag::Side
    };
    for (a, b) in sel_dir_edges {
        let key = if a < b { (a, b) } else { (b, a) };
        if sel_edge_counts.get(&key).copied().unwrap_or(0) == 1 {
            let na = v_copy.get(&a).copied().unwrap_or(a);
            let nb = v_copy.get(&b).copied().unwrap_or(b);
            faces.push(PolyFace { verts: [a, b, nb], tag: wall_tag, surface: None });
            faces.push(PolyFace { verts: [a, nb, na], tag: wall_tag, surface: None });
        }
    }

    PolyMesh {
        positions,
        uvs,
        faces,
    }
}

pub fn op_inset_faces(
    mesh: &PolyMesh,
    selector: SemanticSelector3D,
    amount: f64,
    depth: f64,
) -> PolyMesh {
    let sel_list = select_faces(mesh, selector);
    let amt = amount.clamp(0.02, 0.92);
    if sel_list.is_empty() {
        return mesh.clone();
    }
    let sel_set: BTreeSet<usize> = sel_list.iter().copied().collect();

    let mut center = DVec3::ZERO;
    let mut mean_n = DVec3::ZERO;
    let mut sel_verts: BTreeSet<u32> = BTreeSet::new();
    let mut sel_edge_counts: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    let mut sel_dir_edges: Vec<(u32, u32)> = Vec::new();
    for &fi in &sel_list {
        let f = &mesh.faces[fi];
        mean_n = mean_n.add(mesh.face_normal(fi).scale(mesh.face_area(fi).max(1e-8)));
        for k in 0..3 {
            let a = f.verts[k];
            let b = f.verts[(k + 1) % 3];
            if sel_verts.insert(a) {
                center = center.add(mesh.positions[a as usize]);
            }
            let key = if a < b { (a, b) } else { (b, a) };
            *sel_edge_counts.entry(key).or_insert(0) += 1;
            sel_dir_edges.push((a, b));
        }
    }
    if sel_verts.is_empty() {
        return mesh.clone();
    }
    center = center.scale(1.0 / (sel_verts.len() as f64));
    let dir = mean_n.normalize();

    let mut positions = mesh.positions.clone();
    let mut uvs = mesh.uvs.clone();
    let mut v_inset: BTreeMap<u32, u32> = BTreeMap::new();
    for &vi in &sel_verts {
        let nid = positions.len() as u32;
        let p = mesh.positions[vi as usize]
            .lerp(center, amt)
            .add(dir.scale(depth));
        positions.push(p);
        uvs.push(mesh.uvs.get(vi as usize).copied().unwrap_or([0.0, 0.0]));
        v_inset.insert(vi, nid);
    }

    let mut faces = Vec::with_capacity(mesh.faces.len() + sel_dir_edges.len());
    for (fi, f) in mesh.faces.iter().enumerate() {
        if sel_set.contains(&fi) {
            let [a, b, c] = f.verts;
            faces.push(PolyFace {
                verts: [
                    v_inset.get(&a).copied().unwrap_or(a),
                    v_inset.get(&b).copied().unwrap_or(b),
                    v_inset.get(&c).copied().unwrap_or(c),
                ],
                tag: f.tag,
                surface: None,
            });
        } else {
            faces.push(f.clone());
        }
    }

    for (a, b) in sel_dir_edges {
        let key = if a < b { (a, b) } else { (b, a) };
        if sel_edge_counts.get(&key).copied().unwrap_or(0) == 1 {
            let na = v_inset.get(&a).copied().unwrap_or(a);
            let nb = v_inset.get(&b).copied().unwrap_or(b);
            faces.push(PolyFace { verts: [a, b, nb], tag: FaceTag::Bevel, surface: None });
            faces.push(PolyFace { verts: [a, nb, na], tag: FaceTag::Bevel, surface: None });
        }
    }

    PolyMesh {
        positions,
        uvs,
        faces,
    }
}

// ── 5. Non-Linear Spatial Deformations (`bend`, `twist`, `taper`, `bulge`, `wave`) ──

pub fn op_deform(mesh: &PolyMesh, kind: DeformKind3D, axis: Axis3D, amount: f64) -> PolyMesh {
    if mesh.positions.is_empty() || amount.abs() < 1e-6 {
        return mesh.clone();
    }
    // Auto-tessellate sparse low-poly meshes once so bending/twisting curves smoothly
    let mut out = if mesh.faces.len() < 128 {
        op_loop_subdivide(mesh, 179.0)
    } else {
        mesh.clone()
    };
    let (lo, hi) = out.bounds();
    let mid = lo.lerp(hi, 0.5);
    let span = (hi.axis(axis) - lo.axis(axis)).max(1e-5);

    for p in &mut out.positions {
        let q = p.sub(mid);
        let (a, b, c) = match axis {
            Axis3D::X => (q.x, q.y, q.z),
            Axis3D::Y => (q.y, q.x, q.z),
            Axis3D::Z => (q.z, q.x, q.y),
        };
        let u = (a / span) + 0.5; // 0..1 along deformation axis
        let (na, nb, nc) = match kind {
            DeformKind3D::Twist => {
                let ang = amount.to_radians() * (u - 0.5);
                let (s, cs) = ang.sin_cos();
                (a, b * cs - c * s, b * s + c * cs)
            }
            DeformKind3D::Taper => {
                let s = (1.0 + amount * (u - 0.5)).max(0.05);
                (a, b * s, c * s)
            }
            DeformKind3D::Bulge => {
                let s = (1.0 + amount * (u * PI).sin()).max(0.05);
                (a, b * s, c * s)
            }
            DeformKind3D::Wave => {
                let shift = amount * (u * TAU * 2.0).sin();
                (a, b + shift, c)
            }
            DeformKind3D::Bend => {
                let theta = amount.to_radians();
                if theta.abs() < 1e-5 {
                    (a, b, c)
                } else {
                    let r = span / theta;
                    let ang = a / r;
                    let (s, cs) = ang.sin_cos();
                    let rb = r - b;
                    (rb * s, r - rb * cs, c)
                }
            }
        };
        let nq = match axis {
            Axis3D::X => DVec3::new(na, nb, nc),
            Axis3D::Y => DVec3::new(nb, na, nc),
            Axis3D::Z => DVec3::new(nb, nc, na),
        };
        *p = mid.add(nq);
    }
    for f in &mut out.faces {
        f.surface = None;
    }
    out
}

// ── 6. Garland-Heckbert QEM + Link-Condition Safe Decimation ──

#[derive(Clone, Copy, Default)]
struct Quadric4 {
    /// Symmetric 4x4 upper-triangle entries: `[a00, a01, a02, a03, a11, a12, a13, a22, a23, a33]`.
    q: [f64; 10],
}

impl Quadric4 {
    fn from_plane(a: f64, b: f64, c: f64, d: f64) -> Self {
        Self {
            q: [
                a * a, a * b, a * c, a * d,
                b * b, b * c, b * d,
                c * c, c * d,
                d * d,
            ],
        }
    }

    fn add(self, o: Self) -> Self {
        let mut q = [0.0_f64; 10];
        for i in 0..10 {
            q[i] = self.q[i] + o.q[i];
        }
        Self { q }
    }

    fn eval(&self, p: DVec3) -> f64 {
        let q = &self.q;
        let (x, y, z) = (p.x, p.y, p.z);
        (q[0] * x * x
            + 2.0 * q[1] * x * y
            + 2.0 * q[2] * x * z
            + 2.0 * q[3] * x
            + q[4] * y * y
            + 2.0 * q[5] * y * z
            + 2.0 * q[6] * y
            + q[7] * z * z
            + 2.0 * q[8] * z
            + q[9])
            .max(0.0)
    }
}

/// Garland-Heckbert Quadric Error Metric decimation enforcing the topological Link Condition
/// (`|N(u) ∩ N(v)| == 2` for manifold edges) so decimation never produces non-manifold pinches.
pub fn op_qem_decimate(mesh: &PolyMesh, target_ratio: f64) -> PolyMesh {
    let ratio = target_ratio.clamp(0.05, 0.99);
    let target_faces = ((mesh.faces.len() as f64) * ratio).round().max(4.0) as usize;
    if mesh.faces.len() <= target_faces {
        return mesh.clone();
    }

    let n_v = mesh.positions.len();
    let mut pos = mesh.positions.clone();
    let mut uvs = mesh.uvs.clone();
    let mut faces = mesh.faces.clone();
    let mut face_alive = vec![true; faces.len()];
    let mut quadrics = vec![Quadric4::default(); n_v];

    // Accumulate initial plane quadrics per vertex
    for (fi, f) in faces.iter().enumerate() {
        let n = mesh.face_normal(fi);
        let p0 = pos[f.verts[0] as usize];
        let d = -n.dot(p0);
        let q = Quadric4::from_plane(n.x, n.y, n.z, d);
        for &vi in &f.verts {
            quadrics[vi as usize] = quadrics[vi as usize].add(q);
        }
    }

    // Track boundary vertices (pinned so open shells stay intact)
    let mut edge_counts: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for f in &faces {
        for &(a, b) in &[
            (f.verts[0], f.verts[1]),
            (f.verts[1], f.verts[2]),
            (f.verts[2], f.verts[0]),
        ] {
            let key = if a < b { (a, b) } else { (b, a) };
            *edge_counts.entry(key).or_insert(0) += 1;
        }
    }
    let mut boundary_v = vec![false; n_v];
    for (&(u, v), &cnt) in &edge_counts {
        if cnt != 2 {
            boundary_v[u as usize] = true;
            boundary_v[v as usize] = true;
        }
    }

    let mut alive_count = faces.len();
    let mut remap: Vec<u32> = (0..n_v as u32).collect();
    let resolve = |remap: &[u32], mut x: u32| -> u32 {
        while remap[x as usize] != x {
            x = remap[x as usize];
        }
        x
    };

    // Multi-round QEM batch contraction (clean deterministic O(F log F) without mutable heap drift)
    for _round in 0..16 {
        if alive_count <= target_faces {
            break;
        }
        let mut v_neighbors: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); n_v];
        let mut v_faces: Vec<Vec<usize>> = vec![Vec::new(); n_v];
        let mut candidates: Vec<(f64, u32, u32, DVec3)> = Vec::new();
        let mut seen_edges: BTreeSet<(u32, u32)> = BTreeSet::new();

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
                if seen_edges.insert(key) && !boundary_v[u as usize] && !boundary_v[v as usize] {
                    let qsum = quadrics[u as usize].add(quadrics[v as usize]);
                    let pu = pos[u as usize];
                    let pv = pos[v as usize];
                    let pm = pu.lerp(pv, 0.5);
                    let opts = [pu, pv, pm];
                    let (best_p, best_cost) = opts
                        .into_iter()
                        .map(|p| (p, qsum.eval(p)))
                        .min_by(|x, y| x.1.total_cmp(&y.1))
                        .unwrap_or((pm, qsum.eval(pm)));
                    candidates.push((best_cost, key.0, key.1, best_p));
                }
            }
        }

        if candidates.is_empty() {
            break;
        }
        candidates.sort_unstable_by(|x, y| x.0.total_cmp(&y.0));

        let mut locked = vec![false; n_v];
        let mut collapsed_this_round = 0usize;

        for (_, u, v, target_p) in candidates {
            if alive_count <= target_faces {
                break;
            }
            if locked[u as usize] || locked[v as usize] {
                continue;
            }
            // Topological Link Condition: interior edge (u, v) must share EXACTLY 2 common neighbors!
            let common = v_neighbors[u as usize]
                .intersection(&v_neighbors[v as usize])
                .count();
            if common != 2 {
                continue;
            }
            // Reject collapse if any surviving incident triangle would flip normal
            let mut flips = false;
            for &fi in v_faces[u as usize].iter().chain(v_faces[v as usize].iter()) {
                if !face_alive[fi] {
                    continue;
                }
                let f = &faces[fi];
                let a = resolve(&remap, f.verts[0]);
                let b = resolve(&remap, f.verts[1]);
                let c = resolve(&remap, f.verts[2]);
                let has_u = a == u || b == u || c == u;
                let has_v = a == v || b == v || c == v;
                if has_u && has_v {
                    continue; // degenerates cleanly on collapse
                }
                let old_n = pos[b as usize]
                    .sub(pos[a as usize])
                    .cross(pos[c as usize].sub(pos[a as usize]));
                let pa = if a == u || a == v { target_p } else { pos[a as usize] };
                let pb = if b == u || b == v { target_p } else { pos[b as usize] };
                let pc = if c == u || c == v { target_p } else { pos[c as usize] };
                let new_n = pb.sub(pa).cross(pc.sub(pa));
                if old_n.dot(new_n) <= 0.0 || new_n.len_sq() < 1e-16 {
                    flips = true;
                    break;
                }
            }
            if flips {
                continue;
            }

            // Lock 1-ring neighborhood for independent batch contraction
            locked[u as usize] = true;
            locked[v as usize] = true;
            for &nb in v_neighbors[u as usize].iter().chain(v_neighbors[v as usize].iter()) {
                locked[nb as usize] = true;
            }

            // Contract v -> u
            remap[v as usize] = u;
            pos[u as usize] = target_p;
            quadrics[u as usize] = quadrics[u as usize].add(quadrics[v as usize]);
            for &fi in v_faces[u as usize].iter().chain(v_faces[v as usize].iter()) {
                if !face_alive[fi] {
                    continue;
                }
                let a = resolve(&remap, faces[fi].verts[0]);
                let b = resolve(&remap, faces[fi].verts[1]);
                let c = resolve(&remap, faces[fi].verts[2]);
                if a == b || b == c || c == a {
                    face_alive[fi] = false;
                    alive_count = alive_count.saturating_sub(1);
                } else {
                    faces[fi].verts = [a, b, c];
                }
            }
            collapsed_this_round += 1;
        }
        if collapsed_this_round == 0 {
            break;
        }
    }

    // Compact surviving vertices & faces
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
                out_pos.push(pos[rv]);
                out_uvs.push(uvs.get(rv).copied().unwrap_or([0.0, 0.0]));
            }
            verts[k] = new_id[rv];
        }
        if verts[0] != verts[1] && verts[1] != verts[2] && verts[2] != verts[0] {
            out_faces.push(PolyFace {
                verts,
                tag: f.tag,
                surface: None,
            });
        }
    }

    let _ = &mut uvs;
    PolyMesh {
        positions: out_pos,
        uvs: out_uvs,
        faces: out_faces,
    }
}

// ============================================================================
// Parametric CAD Primitive Builders (`Loft`, `Sweep`, `Nurbs`, `Thread`)
// ============================================================================

/// Resamples a closed 3D ring to exactly `target_n` evenly-spaced points by arc length.
fn resample_ring_3d(pts: &[Vec3], target_n: usize) -> Vec<Vec3> {
    let n = pts.len();
    if n == 0 || target_n < 3 {
        return Vec::new();
    }
    let mut cum = vec![0.0_f32; n + 1];
    for i in 0..n {
        cum[i + 1] = cum[i] + pts[(i + 1) % n].sub(pts[i]).length();
    }
    let total = cum[n].max(1e-6);
    let mut out = Vec::with_capacity(target_n);
    for k in 0..target_n {
        let d = (k as f32 / target_n as f32) * total;
        let mut idx = 0usize;
        while idx + 1 < n && cum[idx + 1] < d {
            idx += 1;
        }
        let span = (cum[idx + 1] - cum[idx]).max(1e-6);
        let t = ((d - cum[idx]) / span).clamp(0.0, 1.0);
        out.push(pts[idx].lerp(pts[(idx + 1) % n], t));
    }
    out
}

/// Multi-profile 3D loft skinning with automatic arc-length resampling & outward end-cap closure.
pub fn build_loft_mesh(profiles: &[Vec<[f32; 3]>], closed: bool, cap_ends: bool) -> RawMesh {
    if profiles.len() < 2 {
        return RawMesh::default();
    }
    let ring_n = profiles
        .iter()
        .map(Vec::len)
        .max()
        .unwrap_or(8)
        .clamp(3, 96);
    let rings: Vec<Vec<Vec3>> = profiles
        .iter()
        .filter(|p| p.len() >= 3)
        .map(|p| {
            let v: Vec<Vec3> = p.iter().copied().map(Vec3::from_array).collect();
            resample_ring_3d(&v, ring_n)
        })
        .collect();
    if rings.len() < 2 {
        return RawMesh::default();
    }

    let mut mesh = RawMesh::default();
    let m = rings.len();
    for (ri, ring) in rings.iter().enumerate() {
        let v = ri as f32 / (m - 1).max(1) as f32;
        for (si, &pt) in ring.iter().enumerate() {
            let u = si as f32 / ring_n as f32;
            mesh.push_vert(pt, Vec3::UP, Vec2::new(u, v));
        }
    }

    let pairs = if closed { m } else { m - 1 };
    for ri in 0..pairs {
        let r0 = (ri * ring_n) as u32;
        let r1 = (((ri + 1) % m) * ring_n) as u32;
        for si in 0..ring_n as u32 {
            let sn = (si + 1) % (ring_n as u32);
            mesh.push_quad(r0 + si, r0 + sn, r1 + sn, r1 + si);
        }
    }

    if cap_ends && !closed {
        // Start cap (reversed winding to face outward)
        let c0 = rings[0]
            .iter()
            .fold(Vec3::ZERO, |acc, &p| acc.add(p))
            .scale(1.0 / ring_n as f32);
        let ci0 = mesh.push_vert(c0, Vec3::new(0.0, -1.0, 0.0), Vec2::new(0.5, 0.5));
        for si in 0..ring_n as u32 {
            let sn = (si + 1) % (ring_n as u32);
            mesh.push_tri(ci0, sn, si);
        }
        // End cap
        let last_off = ((m - 1) * ring_n) as u32;
        let c1 = rings[m - 1]
            .iter()
            .fold(Vec3::ZERO, |acc, &p| acc.add(p))
            .scale(1.0 / ring_n as f32);
        let ci1 = mesh.push_vert(c1, Vec3::UP, Vec2::new(0.5, 0.5));
        for si in 0..ring_n as u32 {
            let sn = (si + 1) % (ring_n as u32);
            mesh.push_tri(ci1, last_off + si, last_off + sn);
        }
    }

    ensure_positive_signed_volume(&mut mesh);
    mesh.recompute_smooth_normals();
    mesh
}

/// Sweeps any 2D closed profile along a 3D spine using a rotation-minimizing parallel-transport
/// frame with optional progressive `scale_end` taper and helical `twist_deg`.
pub fn build_sweep_mesh(
    profile_2d: &[[f32; 2]],
    path_3d: &[[f32; 3]],
    scale_end: f32,
    twist_deg: f32,
    closed: bool,
) -> RawMesh {
    if profile_2d.len() < 3 || path_3d.len() < 2 {
        return RawMesh::default();
    }
    let pts: Vec<Vec3> = path_3d.iter().copied().map(Vec3::from_array).collect();
    let n = pts.len();
    let mut tangents = Vec::with_capacity(n);
    for i in 0..n {
        let prev = if i == 0 {
            if closed { pts[n - 1] } else { pts[0] }
        } else {
            pts[i - 1]
        };
        let next = if i + 1 == n {
            if closed { pts[0] } else { pts[n - 1] }
        } else {
            pts[i + 1]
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

    let mut profiles: Vec<Vec<[f32; 3]>> = Vec::with_capacity(n);
    for i in 0..n {
        if i > 0 {
            let tp = tangents[i - 1];
            let tc = tangents[i];
            let ax = tp.cross(tc);
            let ax_l = ax.length();
            if ax_l > 1e-5 {
                let ang = tp.dot(tc).clamp(-1.0, 1.0).acos();
                normal = rotate_around_axis(normal, ax.scale(1.0 / ax_l), ang).normalize();
                binormal = tc.cross(normal).normalize();
            }
        }
        let u = i as f32 / (n - 1).max(1) as f32;
        let sc = 1.0 + (scale_end.clamp(0.05, 8.0) - 1.0) * u;
        let (st, ct) = (twist_deg.to_radians() * u).sin_cos();
        let rn = normal.scale(ct).add(binormal.scale(st));
        let rb = binormal.scale(ct).sub(normal.scale(st));

        let ring: Vec<[f32; 3]> = profile_2d
            .iter()
            .map(|&[px, py]| {
                pts[i]
                    .add(rn.scale(px * sc))
                    .add(rb.scale(py * sc))
                    .to_array()
            })
            .collect();
        profiles.push(ring);
    }

    build_loft_mesh(&profiles, closed, !closed)
}

/// Evaluates a clamped Cox-de Boor uniform B-Spline curve and sweeps a circular tube along it.
pub fn build_nurbs_tube_mesh(
    control_points: &[[f32; 3]],
    degree: u8,
    radius: f32,
    samples: u16,
    radial_segments: u16,
) -> RawMesh {
    let n = control_points.len();
    if n < 2 {
        return RawMesh::default();
    }
    let p = usize::from(degree.clamp(1, 5)).min(n - 1);
    let m = n + p + 1;
    let mut knots = vec![0.0_f64; m];
    for i in 0..m {
        knots[i] = if i <= p {
            0.0
        } else if i >= n {
            1.0
        } else {
            (i - p) as f64 / (n - p) as f64
        };
    }

    let eval_basis = |u: f64| -> Vec<f64> {
        let mut b = vec![0.0_f64; n];
        for i in 0..n {
            b[i] = if (knots[i] <= u && u < knots[i + 1]) || (u >= 1.0 && i == n - 1) {
                1.0
            } else {
                0.0
            };
        }
        for d in 1..=p {
            let mut next = vec![0.0_f64; n];
            for i in 0..n {
                let d1 = knots[i + d] - knots[i];
                let t1 = if d1.abs() > 1e-12 {
                    ((u - knots[i]) / d1) * b[i]
                } else {
                    0.0
                };
                let d2 = knots[i + d + 1] - knots[i + 1];
                let t2 = if i + 1 < n && d2.abs() > 1e-12 {
                    ((knots[i + d + 1] - u) / d2) * b[i + 1]
                } else {
                    0.0
                };
                next[i] = t1 + t2;
            }
            b = next;
        }
        b
    };

    let sample_cnt = usize::from(samples.clamp(8, 128));
    let mut spine = Vec::with_capacity(sample_cnt + 1);
    for s in 0..=sample_cnt {
        let u = (s as f64) / (sample_cnt as f64);
        let weights = eval_basis(u);
        let mut pt = DVec3::ZERO;
        for (i, &w) in weights.iter().enumerate() {
            let cp = control_points[i];
            pt = pt.add(DVec3::new(f64::from(cp[0]), f64::from(cp[1]), f64::from(cp[2])).scale(w));
        }
        spine.push(pt.to_f32().to_array());
    }

    let rseg = usize::from(radial_segments.clamp(6, 36));
    let r = radius.abs().max(1e-4);
    let profile: Vec<[f32; 2]> = (0..rseg)
        .map(|i| {
            let a = (i as f32 / rseg as f32) * std::f32::consts::TAU;
            [r * a.cos(), r * a.sin()]
        })
        .collect();
    build_sweep_mesh(&profile, &spine, 1.0, 0.0, false)
}

/// Generates a watertight ISO 60° trapezoidal helical screw thread solid with chamfered lead-in/out.
pub fn build_iso_thread_mesh(
    radius_minor: f32,
    radius_major: f32,
    pitch: f32,
    turns: f32,
    segments_per_turn: u16,
) -> RawMesh {
    let r_min = radius_minor.abs().max(0.05);
    let r_maj = radius_major.abs().max(r_min + 0.02);
    let p = pitch.abs().max(0.04);
    let n_turns = turns.abs().clamp(0.5, 24.0);
    let segs = usize::from(segments_per_turn.clamp(12, 48));
    let slices_per_pitch = 6usize;
    let total_rings = ((n_turns * (slices_per_pitch as f32)).round() as usize).max(6);
    let total_h = n_turns * p;

    let mut mesh = RawMesh::default();
    let stride = (segs + 1) as u32;

    for ri in 0..=total_rings {
        let fy = (ri as f32) / (total_rings as f32);
        let y = (fy - 0.5) * total_h;
        // Smooth lead-in / lead-out taper over the first & last 8% of height
        let taper = (fy / 0.08).min((1.0 - fy) / 0.08).clamp(0.0, 1.0);
        for si in 0..=segs {
            let fu = (si as f32) / (segs as f32);
            let ang = fu * std::f32::consts::TAU;
            // Helical phase in [0, 1) advancing 1 pitch per full 2*PI revolution
            let phase = (y / p - fu).rem_euclid(1.0);
            // ISO trapezoidal profile: flat root (0..0.15), ramp up (0.15..0.42), flat crest (0.42..0.58), ramp down (0.58..0.85)
            let profile_h = if phase < 0.15 || phase >= 0.85 {
                0.0
            } else if phase < 0.42 {
                (phase - 0.15) / 0.27
            } else if phase < 0.58 {
                1.0
            } else {
                (0.85 - phase) / 0.27
            };
            let r = r_min + (r_maj - r_min) * profile_h * taper;
            let (s, c) = ang.sin_cos();
            mesh.push_vert(Vec3::new(r * c, y, r * s), Vec3::new(c, 0.0, s), Vec2::new(fu, fy));
        }
    }

    // Outward CCW side wall (matching fixed `build_lathe_mesh` winding!)
    for ri in 0..total_rings as u32 {
        for si in 0..segs as u32 {
            let a = ri * stride + si;
            mesh.push_quad(a, a + stride, a + stride + 1, a + 1);
        }
    }

    // Watertight bottom & top caps
    let bot_y = -0.5 * total_h;
    let bot_c = mesh.push_vert(Vec3::new(0.0, bot_y, 0.0), Vec3::new(0.0, -1.0, 0.0), Vec2::new(0.5, 0.5));
    for si in 0..segs as u32 {
        mesh.push_tri(bot_c, si, si + 1);
    }
    let top_y = 0.5 * total_h;
    let top_base = (total_rings as u32) * stride;
    let top_c = mesh.push_vert(Vec3::new(0.0, top_y, 0.0), Vec3::UP, Vec2::new(0.5, 0.5));
    for si in 0..segs as u32 {
        mesh.push_tri(top_c, top_base + si + 1, top_base + si);
    }

    ensure_positive_signed_volume(&mut mesh);
    mesh.recompute_smooth_normals();
    mesh
}

fn ensure_positive_signed_volume(mesh: &mut RawMesh) {
    let mut vol6 = 0.0_f64;
    for &[i0, i1, i2] in &mesh.indices {
        let a = DVec3::from_f32(mesh.vertices[i0 as usize].pos);
        let b = DVec3::from_f32(mesh.vertices[i1 as usize].pos);
        let c = DVec3::from_f32(mesh.vertices[i2 as usize].pos);
        vol6 += a.dot(b.cross(c));
    }
    if vol6 < 0.0 {
        for tri in &mut mesh.indices {
            tri.swap(1, 2);
        }
    }
}
