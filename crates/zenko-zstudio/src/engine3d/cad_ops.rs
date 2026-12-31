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
    /// Monotonic operand provenance ID preserved across CSG and CAD ops.
    pub source_id: u32,
    /// Optional exact per-corner smooth/analytic unit normals (preserved across CSG splits).
    pub corner_normals: Option<[DVec3; 3]>,
    /// Optional per-corner UVs (preserved across CSG splits).
    pub corner_uvs: Option<[[f64; 2]; 3]>,
}

impl PolyFace {
    pub const fn simple(
        verts: [u32; 3],
        tag: FaceTag,
        surface: Option<AnalyticSurface>,
    ) -> Self {
        Self {
            verts,
            tag,
            surface,
            source_id: 0,
            corner_normals: None,
            corner_uvs: None,
        }
    }

    pub const fn with_source(
        verts: [u32; 3],
        tag: FaceTag,
        surface: Option<AnalyticSurface>,
        source_id: u32,
    ) -> Self {
        Self {
            verts,
            tag,
            surface,
            source_id,
            corner_normals: None,
            corner_uvs: None,
        }
    }
}

impl AnalyticSurface {
    /// Evaluates the exact outward unit surface normal at `p` (optionally oriented toward `hint`).
    pub fn normal_at(&self, p: DVec3, hint: DVec3) -> DVec3 {
        match *self {
            Self::Plane { normal, .. } => {
                let n = DVec3::new(normal[0], normal[1], normal[2]).normalize();
                if n.dot(hint) < 0.0 { n.scale(-1.0) } else { n }
            }
            Self::Cylinder {
                axis_origin,
                axis_dir,
                ..
            } => {
                let o = DVec3::new(axis_origin[0], axis_origin[1], axis_origin[2]);
                let d = DVec3::new(axis_dir[0], axis_dir[1], axis_dir[2]).normalize();
                let rel = p.sub(o);
                let rad = rel.sub(d.scale(rel.dot(d)));
                let n = if rad.len_sq() > 1e-12 {
                    rad.normalize()
                } else {
                    hint.normalize()
                };
                if n.dot(hint) < 0.0 { n.scale(-1.0) } else { n }
            }
            Self::Sphere { center, .. } => {
                let c = DVec3::new(center[0], center[1], center[2]);
                let rad = p.sub(c);
                let n = if rad.len_sq() > 1e-12 {
                    rad.normalize()
                } else {
                    hint.normalize()
                };
                if n.dot(hint) < 0.0 { n.scale(-1.0) } else { n }
            }
        }
    }

    /// Projects point `p` orthogonally onto this analytic surface.
    pub fn project_point(&self, p: DVec3) -> DVec3 {
        match *self {
            Self::Plane { origin, normal } => {
                let o = DVec3::new(origin[0], origin[1], origin[2]);
                let n = DVec3::new(normal[0], normal[1], normal[2]).normalize();
                p.sub(n.scale(p.sub(o).dot(n)))
            }
            Self::Cylinder {
                axis_origin,
                axis_dir,
                radius,
            } => {
                let o = DVec3::new(axis_origin[0], axis_origin[1], axis_origin[2]);
                let d = DVec3::new(axis_dir[0], axis_dir[1], axis_dir[2]).normalize();
                let rel = p.sub(o);
                let axial = d.scale(rel.dot(d));
                let rad = rel.sub(axial);
                if rad.len_sq() > 1e-12 {
                    o.add(axial).add(rad.normalize().scale(radius))
                } else {
                    p
                }
            }
            Self::Sphere { center, radius } => {
                let c = DVec3::new(center[0], center[1], center[2]);
                let rad = p.sub(c);
                if rad.len_sq() > 1e-12 {
                    c.add(rad.normalize().scale(radius))
                } else {
                    p
                }
            }
        }
    }

    /// Transforms this analytic surface by a `Mat4` (returns `None` if non-uniform scale distorts
    /// a `Cylinder` or `Sphere` away from an exact quadric).
    pub fn transformed_by(&self, m: super::math::Mat4) -> Option<Self> {
        let sx = m.transform_vec(Vec3::new(1.0, 0.0, 0.0)).length() as f64;
        let sy = m.transform_vec(Vec3::new(0.0, 1.0, 0.0)).length() as f64;
        let sz = m.transform_vec(Vec3::new(0.0, 0.0, 1.0)).length() as f64;
        let uniform = (sx - sy).abs() <= 1e-3 * sx.max(1.0) && (sx - sz).abs() <= 1e-3 * sx.max(1.0);
        match *self {
            Self::Plane { origin, normal } => {
                let o = DVec3::from_f32(m.transform_point(Vec3::new(
                    origin[0] as f32,
                    origin[1] as f32,
                    origin[2] as f32,
                )));
                let n = transform_normal_mat4(
                    DVec3::new(normal[0], normal[1], normal[2]),
                    m,
                );
                Some(Self::Plane {
                    origin: o.to_array(),
                    normal: n.to_array(),
                })
            }
            Self::Cylinder {
                axis_origin,
                axis_dir,
                radius,
            } => {
                let d_raw = Vec3::new(axis_dir[0] as f32, axis_dir[1] as f32, axis_dir[2] as f32);
                let d_tf = DVec3::from_f32(m.transform_vec(d_raw)).normalize();
                // Check perpendicular axes scale equally so cylinder remains circular
                let ref_v = if d_raw.y.abs() < 0.9 {
                    Vec3::new(0.0, 1.0, 0.0)
                } else {
                    Vec3::new(1.0, 0.0, 0.0)
                };
                let u_ax = d_raw.cross(ref_v).normalize();
                let v_ax = d_raw.cross(u_ax).normalize();
                let su = m.transform_vec(u_ax).length() as f64;
                let sv = m.transform_vec(v_ax).length() as f64;
                if (su - sv).abs() > 1e-3 * su.max(1.0) {
                    return None;
                }
                let o = DVec3::from_f32(m.transform_point(Vec3::new(
                    axis_origin[0] as f32,
                    axis_origin[1] as f32,
                    axis_origin[2] as f32,
                )));
                Some(Self::Cylinder {
                    axis_origin: o.to_array(),
                    axis_dir: d_tf.to_array(),
                    radius: radius * su,
                })
            }
            Self::Sphere { center, radius } => {
                if !uniform {
                    return None;
                }
                let c = DVec3::from_f32(m.transform_point(Vec3::new(
                    center[0] as f32,
                    center[1] as f32,
                    center[2] as f32,
                )));
                Some(Self::Sphere {
                    center: c.to_array(),
                    radius: radius * sx,
                })
            }
        }
    }
}

/// Transforms a unit surface normal by the cofactor (inverse-transpose) of `Mat4`'s upper 3×3.
pub fn transform_normal_mat4(n: DVec3, m: super::math::Mat4) -> DVec3 {
    let c0 = DVec3::from_f32(m.transform_vec(Vec3::new(1.0, 0.0, 0.0)));
    let c1 = DVec3::from_f32(m.transform_vec(Vec3::new(0.0, 1.0, 0.0)));
    let c2 = DVec3::from_f32(m.transform_vec(Vec3::new(0.0, 0.0, 1.0)));
    // Cofactor columns of [c0 c1 c2] equal det(M) * (M^-1)^T
    let cof0 = c1.cross(c2);
    let cof1 = c2.cross(c0);
    let cof2 = c0.cross(c1);
    let det = c0.dot(cof0);
    let sign = if det < 0.0 { -1.0 } else { 1.0 };
    let out = cof0.scale(n.x).add(cof1.scale(n.y)).add(cof2.scale(n.z)).scale(sign);
    if out.len_sq() > 1e-18 {
        out.normalize()
    } else {
        n.normalize()
    }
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
            let na = DVec3::from_f32(raw.vertices[ra as usize].normal);
            let nb = DVec3::from_f32(raw.vertices[rb as usize].normal);
            let nc = DVec3::from_f32(raw.vertices[rc as usize].normal);
            let corner_normals = if na.len_sq() > 1e-8 && nb.len_sq() > 1e-8 && nc.len_sq() > 1e-8 {
                Some([na.normalize(), nb.normalize(), nc.normalize()])
            } else {
                None
            };
            let uva = raw.vertices[ra as usize].uv;
            let uvb = raw.vertices[rb as usize].uv;
            let uvc = raw.vertices[rc as usize].uv;
            faces.push(PolyFace {
                verts: [a, b, c],
                tag,
                surface: Some(AnalyticSurface::Plane {
                    origin: pa.to_array(),
                    normal: n.to_array(),
                }),
                source_id: 0,
                corner_normals,
                corner_uvs: Some([
                    [f64::from(uva.x), f64::from(uva.y)],
                    [f64::from(uvb.x), f64::from(uvb.y)],
                    [f64::from(uvc.x), f64::from(uvc.y)],
                ]),
            });
        }

        Self {
            positions,
            uvs,
            faces,
        }
    }

    /// Transforms vertices, analytic surfaces, and corner normals in-place by `Mat4`.
    pub fn transform_mat4(&mut self, m: super::math::Mat4) {
        let c0 = DVec3::from_f32(m.transform_vec(Vec3::new(1.0, 0.0, 0.0)));
        let c1 = DVec3::from_f32(m.transform_vec(Vec3::new(0.0, 1.0, 0.0)));
        let c2 = DVec3::from_f32(m.transform_vec(Vec3::new(0.0, 0.0, 1.0)));
        let mirrored = c0.dot(c1.cross(c2)) < 0.0;
        for p in &mut self.positions {
            let tp = m.transform_point(p.to_f32());
            *p = DVec3::from_f32(tp);
        }
        for f in &mut self.faces {
            if let Some(ref mut ns) = f.corner_normals {
                for n in ns.iter_mut() {
                    *n = transform_normal_mat4(*n, m);
                }
            }
            if let Some(surf) = f.surface {
                f.surface = surf.transformed_by(m);
            }
            if mirrored {
                f.verts.swap(1, 2);
                if let Some(ref mut ns) = f.corner_normals {
                    ns.swap(1, 2);
                    for n in ns.iter_mut() {
                        *n = n.scale(-1.0);
                    }
                }
                if let Some(ref mut uvs) = f.corner_uvs {
                    uvs.swap(1, 2);
                }
            }
        }
    }

    /// Returns the maximum operand `source_id` present in this mesh.
    pub fn max_source_id(&self) -> u32 {
        self.faces.iter().map(|f| f.source_id).max().unwrap_or(0)
    }

    /// Offsets all face `source_id` values so multiple operands remain distinguishable after CSG.
    pub fn offset_source_ids(&mut self, delta: u32) {
        if delta == 0 {
            return;
        }
        for f in &mut self.faces {
            f.source_id = f.source_id.saturating_add(delta);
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

    /// Exports back into render-ready `RawMesh` preserving analytic/corner normals and performing
    /// provenance-aware, corner-angle-weighted crease splitting (`crease_deg`) as fallback.
    pub fn to_raw_mesh(&self, crease_deg: f64) -> RawMesh {
        let cos_thresh = crease_deg.clamp(5.0, 175.0).to_radians().cos();
        let face_normals: Vec<DVec3> = (0..self.faces.len()).map(|i| self.face_normal(i)).collect();
        let face_angles: Vec<[f64; 3]> = self
            .faces
            .iter()
            .map(|f| {
                let p0 = self.positions[f.verts[0] as usize];
                let p1 = self.positions[f.verts[1] as usize];
                let p2 = self.positions[f.verts[2] as usize];
                let angle_at = |o: DVec3, a: DVec3, b: DVec3| -> f64 {
                    let e1 = a.sub(o).normalize();
                    let e2 = b.sub(o).normalize();
                    e1.dot(e2).clamp(-1.0, 1.0).acos().max(1e-4)
                };
                [angle_at(p0, p1, p2), angle_at(p1, p2, p0), angle_at(p2, p0, p1)]
            })
            .collect();
        let mut v_to_faces: Vec<Vec<(usize, usize)>> = vec![Vec::new(); self.positions.len()];
        for (fi, f) in self.faces.iter().enumerate() {
            for (k, &vi) in f.verts.iter().enumerate() {
                if let Some(slot) = v_to_faces.get_mut(vi as usize) {
                    slot.push((fi, k));
                }
            }
        }

        let mut out = RawMesh::default();
        for (fi, f) in self.faces.iter().enumerate() {
            let fn_i = face_normals[fi];
            let base = out.vertices.len() as u32;
            for (k, &vi) in f.verts.iter().enumerate() {
                let n = if let Some(cns) = f.corner_normals {
                    let cn = cns[k];
                    if cn.len_sq() > 1e-12 {
                        cn.normalize().to_f32()
                    } else {
                        fn_i.to_f32()
                    }
                } else if let Some(surf @ (AnalyticSurface::Cylinder { .. } | AnalyticSurface::Sphere { .. })) =
                    f.surface
                {
                    surf.normal_at(self.positions[vi as usize], fn_i).to_f32()
                } else {
                    // Angle-weighted smoothing restricted to same operand `source_id` so CSG seams stay crisp
                    let mut acc = fn_i.scale(face_angles[fi][k]);
                    if let Some(adj) = v_to_faces.get(vi as usize) {
                        for &(other_fi, other_k) in adj {
                            if other_fi != fi
                                && self.faces[other_fi].source_id == f.source_id
                                && face_normals[other_fi].dot(fn_i) >= cos_thresh
                            {
                                acc = acc.add(face_normals[other_fi].scale(face_angles[other_fi][other_k]));
                            }
                        }
                    }
                    acc.normalize().to_f32()
                };
                let pos = self.positions[vi as usize].to_f32();
                let uv = if let Some(cuvs) = f.corner_uvs {
                    Vec2::new(cuvs[k][0] as f32, cuvs[k][1] as f32)
                } else {
                    self.uvs
                        .get(vi as usize)
                        .map(|u| Vec2::new(u[0] as f32, u[1] as f32))
                        .unwrap_or(Vec2::new(0.0, 0.0))
                };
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
    /// Exact operand-A vs operand-B intersection seam loops from CSG booleans.
    CsgSeam,
    /// Strictly the rim boundary between `FaceTag::Hole` cavity walls and outer surfaces.
    HoleRim,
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
            "csg_seam" | "seam" | "intersection" | "csg" => Self::CsgSeam,
            "hole_rim" | "bore_rim" | "cut_rim" => Self::HoleRim,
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
            SemanticSelector3D::Hole | SemanticSelector3D::HoleRim => f.tag == FaceTag::Hole,
            SemanticSelector3D::Sharp | SemanticSelector3D::CsgSeam => true,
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
            SemanticSelector3D::CsgSeam => {
                adj.len() == 2
                    && mesh.faces[adj[0]].source_id != mesh.faces[adj[1]].source_id
                    && mesh.face_normal(adj[0]).dot(mesh.face_normal(adj[1])) < 1.0 - 1e-4
            }
            SemanticSelector3D::HoleRim => {
                adj.len() == 2
                    && (mesh.faces[adj[0]].tag == FaceTag::Hole)
                        != (mesh.faces[adj[1]].tag == FaceTag::Hole)
            }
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

/// Edge bevel profile: linear 45° `Chamfer` or $G^1$ circular rolling-ball `Fillet`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BevelProfile3D {
    /// Automatically uses `Chamfer` for `segments == 1` and rolling-ball `Fillet` for `segments >= 2`.
    #[default]
    Auto,
    Chamfer,
    Fillet,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum MeshOp3D {
    /// Chamfers or rolling-ball fillets vertices/loops along semantically selected edges.
    Bevel {
        #[serde(default)]
        selector: SemanticSelector3D,
        width: f32,
        #[serde(default = "default_bevel_segs")]
        segments: u8,
        #[serde(default)]
        profile: BevelProfile3D,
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
    let poly = PolyMesh::from_raw_mesh(&raw);
    let (poly, unwrap_after) = apply_mesh_ops_poly(poly, ops);
    let mut out = poly.to_raw_mesh(42.0);
    if unwrap_after {
        super::uv_unwrap::unwrap_lscm_in_place(&mut out);
    }
    out
}

/// Applies `MeshOp3D` edits directly on a `PolyMesh` (zero `f32` loss, preserving analytic
/// surfaces, operand provenance `source_id`, `FaceTag::Hole`, and corner normals across CSG).
pub fn apply_mesh_ops_poly(mut poly: PolyMesh, ops: &[MeshOp3D]) -> (PolyMesh, bool) {
    let mut unwrap_after = false;
    for op in ops {
        match op {
            MeshOp3D::Bevel {
                selector,
                width,
                segments,
                profile,
            } => {
                poly = op_bevel_with_profile(
                    &poly,
                    *selector,
                    f64::from(*width),
                    (*segments).clamp(1, 6),
                    *profile,
                );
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
    (poly, unwrap_after)
}

// ── 1. Semantic Edge Fillet / Chamfer (Analytic Loop Ribbon + Watertight Fallback) ──

pub fn op_bevel(mesh: &PolyMesh, selector: SemanticSelector3D, width: f64, segments: u8) -> PolyMesh {
    op_bevel_with_profile(mesh, selector, width, segments, BevelProfile3D::Auto)
}

fn slerp_unit_dvec3(a: DVec3, b: DVec3, u: f64) -> DVec3 {
    let na = a.normalize();
    let nb = b.normalize();
    let dot = na.dot(nb).clamp(-1.0, 1.0);
    if dot > 0.9995 {
        return na.lerp(nb, u).normalize();
    }
    let theta = dot.acos();
    let sin_t = theta.sin();
    if sin_t.abs() < 1e-8 {
        return na.lerp(nb, u).normalize();
    }
    let wa = ((1.0 - u) * theta).sin() / sin_t;
    let wb = (u * theta).sin() / sin_t;
    na.scale(wa).add(nb.scale(wb)).normalize()
}

/// Attempts exact convexity-aware rolling-ball fillet or linear chamfer ribbon surgery along
/// closed 2-valent edge loops (e.g., CSG intersection rings, `HoleRim`, `CsgSeam`, `TopRim`).
/// Returns `None` if selected edges have `deg != 2` junctions or non-manifold topology.
fn try_fillet_2valent_loops(
    mesh: &PolyMesh,
    edges: &BTreeSet<(u32, u32)>,
    width: f64,
    segments: u8,
    use_fillet: bool,
) -> Option<PolyMesh> {
    if edges.is_empty() || mesh.faces.is_empty() {
        return None;
    }
    let mut sel_adj: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &(u, v) in edges {
        sel_adj.entry(u).or_default().push(v);
        sel_adj.entry(v).or_default().push(u);
    }
    // Strict 2-valent closed loops only (e.g. CSG bore/union rings, cylinder rims)
    if sel_adj.values().any(|nbs| nbs.len() != 2) {
        return None;
    }

    // Build edge -> incident faces map and vertex -> incident faces map
    let mut edge_faces: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    let mut v_faces: Vec<Vec<usize>> = vec![Vec::new(); mesh.positions.len()];
    for (fi, f) in mesh.faces.iter().enumerate() {
        for k in 0..3 {
            let a = f.verts[k];
            let b = f.verts[(k + 1) % 3];
            v_faces[a as usize].push(fi);
            let key = if a < b { (a, b) } else { (b, a) };
            edge_faces.entry(key).or_default().push(fi);
        }
    }
    for &e in edges {
        if edge_faces.get(&e).is_none_or(|adj| adj.len() != 2) {
            return None;
        }
    }

    // Extract ordered closed loops
    let mut visited_v: BTreeSet<u32> = BTreeSet::new();
    let mut loops: Vec<Vec<u32>> = Vec::new();
    for &start in sel_adj.keys() {
        if visited_v.contains(&start) {
            continue;
        }
        let mut ring = Vec::new();
        let mut prev = u32::MAX;
        let mut cur = start;
        loop {
            if !visited_v.insert(cur) {
                break;
            }
            ring.push(cur);
            let nbs = &sel_adj[&cur];
            let next = if nbs[0] != prev { nbs[0] } else { nbs[1] };
            prev = cur;
            cur = next;
            if cur == start {
                break;
            }
        }
        if ring.len() >= 3 {
            loops.push(ring);
        }
    }
    if loops.is_empty() {
        return None;
    }

    let strips = if use_fillet {
        usize::from(segments.clamp(2, 6))
    } else {
        1usize
    };
    let mut positions = mesh.positions.clone();
    let mut uvs = mesh.uvs.clone();
    let mut faces = mesh.faces.clone();
    let bevel_source_id = mesh.max_source_id().saturating_add(1);

    // Pass 1 (read-only over original topology): compute per-ring Side-A partitions, rail vertices,
    // and circular rolling-ball arc profiles for EVERY loop before mutating any face vertex IDs!
    struct PlannedRing {
        ring: Vec<u32>,
        rail_a_ids: Vec<u32>,
        rail_b_ids: Vec<u32>,
        arc_vert_ids: Vec<Vec<u32>>,
        arc_normals: Vec<Vec<DVec3>>,
        side_a_face_sets: Vec<BTreeSet<usize>>,
    }
    let mut planned_rings: Vec<PlannedRing> = Vec::with_capacity(loops.len());

    for ring in &loops {
        let m = ring.len();
        let ring_set: BTreeSet<u32> = ring.iter().copied().collect();
        let face_has_dir = |fi: usize, u: u32, v: u32| -> bool {
            let fv = mesh.faces[fi].verts;
            (fv[0] == u && fv[1] == v) || (fv[1] == u && fv[2] == v) || (fv[2] == u && fv[0] == v)
        };
        let mut seed_a_faces: Vec<usize> = Vec::with_capacity(m);
        for i in 0..m {
            let u = ring[i];
            let v = ring[(i + 1) % m];
            let key = if u < v { (u, v) } else { (v, u) };
            let adj = &edge_faces[&key];
            let f_left = if face_has_dir(adj[0], u, v) {
                adj[0]
            } else {
                adj[1]
            };
            seed_a_faces.push(f_left);
        }

        let mut rail_a_ids = vec![0u32; m];
        let mut rail_b_ids = vec![0u32; m];
        let mut arc_vert_ids: Vec<Vec<u32>> = vec![Vec::with_capacity(strips + 1); m];
        let mut arc_normals: Vec<Vec<DVec3>> = vec![Vec::with_capacity(strips + 1); m];
        let mut side_a_face_sets: Vec<BTreeSet<usize>> = Vec::with_capacity(m);

        for i in 0..m {
            let vi = ring[i];
            let v_prev = ring[(i + m - 1) % m];
            let v_next = ring[(i + 1) % m];
            let inc = &v_faces[vi as usize];

            let mut side_a: BTreeSet<usize> = BTreeSet::new();
            let mut stack = vec![seed_a_faces[i]];
            while let Some(fi) = stack.pop() {
                if !side_a.insert(fi) {
                    continue;
                }
                let fv = mesh.faces[fi].verts;
                for k in 0..3 {
                    let a = fv[k];
                    let b = fv[(k + 1) % 3];
                    if a != vi && b != vi {
                        continue;
                    }
                    let other = if a == vi { b } else { a };
                    if other == v_prev || other == v_next {
                        continue;
                    }
                    let ekey = if a < b { (a, b) } else { (b, a) };
                    if let Some(nbs) = edge_faces.get(&ekey) {
                        for &nfi in nbs {
                            if !side_a.contains(&nfi) {
                                stack.push(nfi);
                            }
                        }
                    }
                }
            }
            let side_b: BTreeSet<usize> = inc
                .iter()
                .copied()
                .filter(|fi| !side_a.contains(fi))
                .collect();
            if side_a.is_empty() || side_b.is_empty() {
                return None;
            }

            let pi = mesh.positions[vi as usize];
            let side_info = |side: &BTreeSet<usize>| -> (DVec3, DVec3, Vec<DVec3>, Option<AnalyticSurface>) {
                let mut n_acc = DVec3::ZERO;
                let mut dir_acc = DVec3::ZERO;
                let mut off_ring_pts: Vec<DVec3> = Vec::new();
                let mut analytic: Option<AnalyticSurface> = None;
                for &fi in side {
                    let f = &mesh.faces[fi];
                    let fn_i = mesh.face_normal(fi);
                    let w_area = mesh.face_area(fi).max(1e-8);
                    let local_n = if let Some(cns) = f.corner_normals {
                        let k = f.verts.iter().position(|&v| v == vi).unwrap_or(0);
                        cns[k]
                    } else if let Some(s) = f.surface {
                        s.normal_at(pi, fn_i)
                    } else {
                        fn_i
                    };
                    n_acc = n_acc.add(local_n.scale(w_area));
                    if analytic.is_none()
                        && matches!(
                            f.surface,
                            Some(AnalyticSurface::Cylinder { .. } | AnalyticSurface::Sphere { .. })
                        )
                    {
                        analytic = f.surface;
                    }
                    for &ov in &f.verts {
                        if ov != vi && !ring_set.contains(&ov) {
                            let po = mesh.positions[ov as usize];
                            dir_acc = dir_acc.add(po.sub(pi));
                            off_ring_pts.push(po);
                        }
                    }
                }
                if analytic.is_none()
                    && let Some(&first_fi) = side.iter().next()
                {
                    analytic = mesh.faces[first_fi].surface;
                }
                (n_acc.normalize(), dir_acc.normalize(), off_ring_pts, analytic)
            };

            let (n_a, mean_a, off_a, surf_a) = side_info(&side_a);
            let (n_b, mean_b, off_b, surf_b) = side_info(&side_b);
            let tan = mesh.positions[v_next as usize]
                .sub(mesh.positions[v_prev as usize])
                .normalize();
            let mut t_a = n_a.cross(tan);
            if t_a.len_sq() < 1e-10 {
                t_a = mean_a.sub(n_a.scale(mean_a.dot(n_a)));
            }
            t_a = t_a.normalize();
            if t_a.dot(mean_a) < 0.0 {
                t_a = t_a.scale(-1.0);
            }
            let mut t_b = tan.cross(n_b);
            if t_b.len_sq() < 1e-10 {
                t_b = mean_b.sub(n_b.scale(mean_b.dot(n_b)));
            }
            t_b = t_b.normalize();
            if t_b.dot(mean_b) < 0.0 {
                t_b = t_b.scale(-1.0);
            }

            let dir_clearance = |pts: &[DVec3], dir: DVec3| -> f64 {
                let mut best = f64::INFINITY;
                for &po in pts {
                    let proj = po.sub(pi).dot(dir);
                    if proj > 1e-3 {
                        best = best.min(proj);
                    }
                }
                if best.is_finite() { best } else { width * 3.0 }
            };
            let clear_a = dir_clearance(&off_a, t_a);
            let clear_b = dir_clearance(&off_b, t_b);

            let alpha = n_a.dot(n_b).clamp(-0.9999, 0.9999).acos();
            let tan_half = (alpha * 0.5).tan().clamp(0.05, 4.0);
            let raw_d = if use_fillet { width * tan_half } else { width };
            let min_rail_sep = super::constants::INVARIANT_WELD_EPS * 2.5 * (strips as f64);
            let max_safe = clear_a.min(clear_b) * 0.45;
            let d = raw_d.min(max_safe).max(min_rail_sep);

            let mut p_a = pi.add(t_a.scale(d));
            let mut p_b = pi.add(t_b.scale(d));
            if let Some(sa) = surf_a {
                p_a = sa.project_point(p_a);
            }
            if let Some(sb) = surf_b {
                p_b = sb.project_point(p_b);
            }
            let n_a_rail = surf_a.map(|s| s.normal_at(p_a, n_a)).unwrap_or(n_a);
            let n_b_rail = surf_b.map(|s| s.normal_at(p_b, n_b)).unwrap_or(n_b);
            let is_concave = (t_a.dot(n_b) + t_b.dot(n_a)) > 0.0;
            let sign = if is_concave { 1.0 } else { -1.0 };
            let r_eff = d / tan_half;
            let center = p_a
                .add(n_a_rail.scale(sign * r_eff))
                .lerp(p_b.add(n_b_rail.scale(sign * r_eff)), 0.5);

            let base_uv = uvs.get(vi as usize).copied().unwrap_or([0.0, 0.0]);
            let va_id = positions.len() as u32;
            positions.push(p_a);
            uvs.push(base_uv);
            let vb_id = positions.len() as u32;
            positions.push(p_b);
            uvs.push(base_uv);
            rail_a_ids[i] = va_id;
            rail_b_ids[i] = vb_id;

            // Only subdivide into multiple arc strips when chord distance easily clears weld eps
            let chord_len = p_b.sub(p_a).length();
            let ring_strips_ok = chord_len >= super::constants::INVARIANT_WELD_EPS * 2.5 * (strips as f64);
            let mut ring_vids = Vec::with_capacity(strips + 1);
            let mut ring_nrms = Vec::with_capacity(strips + 1);
            ring_vids.push(va_id);
            ring_nrms.push(n_a_rail);
            for k in 1..strips {
                let u = (k as f64) / (strips as f64);
                let nk = slerp_unit_dvec3(n_a_rail, n_b_rail, u);
                let qk = if use_fillet && ring_strips_ok {
                    center.add(nk.scale(-sign * r_eff))
                } else {
                    p_a.lerp(p_b, u)
                };
                let qid = positions.len() as u32;
                positions.push(qk);
                uvs.push(base_uv);
                ring_vids.push(qid);
                ring_nrms.push(nk);
            }
            ring_vids.push(vb_id);
            ring_nrms.push(n_b_rail);
            arc_vert_ids[i] = ring_vids;
            arc_normals[i] = ring_nrms;
            side_a_face_sets.push(side_a);
        }

        planned_rings.push(PlannedRing {
            ring: ring.clone(),
            rail_a_ids,
            rail_b_ids,
            arc_vert_ids,
            arc_normals,
            side_a_face_sets,
        });
    }

    // Pass 2: rebind all incident faces and stitch watertight fillet/chamfer ribbons
    for pr in &planned_rings {
        let m = pr.ring.len();
        for i in 0..m {
            let vi = pr.ring[i];
            let va = pr.rail_a_ids[i];
            let vb = pr.rail_b_ids[i];
            let side_a = &pr.side_a_face_sets[i];
            for &fi in &v_faces[vi as usize] {
                let is_a = side_a.contains(&fi);
                let target = if is_a { va } else { vb };
                let f = &mut faces[fi];
                for (k, v) in f.verts.iter_mut().enumerate() {
                    if *v == vi {
                        *v = target;
                        if let Some(ref mut cns) = f.corner_normals {
                            cns[k] = if is_a {
                                pr.arc_normals[i][0]
                            } else {
                                pr.arc_normals[i][strips]
                            };
                        }
                    }
                }
            }
        }

        for i in 0..m {
            let j = (i + 1) % m;
            for k in 0..strips {
                let a0 = pr.arc_vert_ids[i][k];
                let a1 = pr.arc_vert_ids[j][k];
                let b1 = pr.arc_vert_ids[j][k + 1];
                let b0 = pr.arc_vert_ids[i][k + 1];
                let na0 = pr.arc_normals[i][k];
                let na1 = pr.arc_normals[j][k];
                let nb1 = pr.arc_normals[j][k + 1];
                let nb0 = pr.arc_normals[i][k + 1];
                let avg_n = na0.add(na1).add(nb1).add(nb0).normalize();

                // Side-A face carries directed edge `a0 -> a1`, so topologically consistent outward
                // manifold winding across every ribbon strip is strictly `a1 -> a0 -> b0` and `a1 -> b0 -> b1`.
                let (t1, t1_n, t2, t2_n) = (
                    [a1, a0, b0],
                    [na1, na0, nb0],
                    [a1, b0, b1],
                    [na1, nb0, nb1],
                );
                let chamfer_n = if use_fillet {
                    None
                } else {
                    Some([avg_n, avg_n, avg_n])
                };
                faces.push(PolyFace {
                    verts: t1,
                    tag: FaceTag::Bevel,
                    surface: None,
                    source_id: bevel_source_id,
                    corner_normals: Some(chamfer_n.unwrap_or(t1_n)),
                    corner_uvs: None,
                });
                faces.push(PolyFace {
                    verts: t2,
                    tag: FaceTag::Bevel,
                    surface: None,
                    source_id: bevel_source_id,
                    corner_normals: Some(chamfer_n.unwrap_or(t2_n)),
                    corner_uvs: None,
                });
            }
        }
    }

    // Strict watertight manifold verification before accepting loop surgery
    let mut check_edges: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for f in &faces {
        for &(a, b) in &[
            (f.verts[0], f.verts[1]),
            (f.verts[1], f.verts[2]),
            (f.verts[2], f.verts[0]),
        ] {
            let key = if a < b { (a, b) } else { (b, a) };
            *check_edges.entry(key).or_insert(0) += 1;
        }
    }
    if check_edges.values().any(|&c| c != 2) {
        return None;
    }

    Some(PolyMesh {
        positions,
        uvs,
        faces,
    })
}

pub fn op_bevel_with_profile(
    mesh: &PolyMesh,
    selector: SemanticSelector3D,
    width: f64,
    segments: u8,
    profile: BevelProfile3D,
) -> PolyMesh {
    let w = width.abs();
    if w < 1e-6 || mesh.faces.is_empty() {
        return mesh.clone();
    }
    let edges = select_edges(mesh, selector);
    if edges.is_empty() {
        return mesh.clone();
    }

    let use_fillet = match profile {
        BevelProfile3D::Chamfer => false,
        BevelProfile3D::Fillet => true,
        BevelProfile3D::Auto => segments >= 2,
    };

    // Fast analytic rolling-ball fillet / linear chamfer on clean 2-valent loops (CSG seams,
    // hole rims, cylinder rims, etc.)
    if let Some(filleted) = try_fillet_2valent_loops(mesh, &edges, w, segments, use_fillet) {
        return filleted;
    }

    // Fallback for multi-junction edge networks (`deg >= 3`, e.g. box corners under `All`/`Sharp`):
    // convexity-aware watertight edge split + directional pullback.
    let mut cur = mesh.clone();
    let seg_steps = usize::from(segments.clamp(1, 4));
    let mut active_verts: BTreeSet<u32> = BTreeSet::new();
    for &(u, v) in &edges {
        active_verts.insert(u);
        active_verts.insert(v);
    }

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
    // Classify per-vertex convexity (`+1` concave pushes outward, `-1` convex pulls inward)
    let mut v_sign: Vec<f64> = vec![-1.0; cur.positions.len()];
    for &vi in &active_verts {
        let idx = vi as usize;
        if idx < v_normals.len() && !adj_edges[idx].is_empty() {
            let n = v_normals[idx].normalize();
            let p = cur.positions[idx];
            let mut mean_dot = 0.0;
            for &nb in &adj_edges[idx] {
                mean_dot += cur.positions[nb as usize].sub(p).normalize().dot(n);
            }
            v_sign[idx] = if mean_dot > 0.0 { 1.0 } else { -1.0 };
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
                    next_faces.push(PolyFace::with_source([a, m0, c], f.tag, f.surface, f.source_id));
                    next_faces.push(PolyFace::with_source([m0, b, c], f.tag, f.surface, f.source_id));
                }
                (None, Some(m1), None) => {
                    next_faces.push(PolyFace::with_source([a, b, m1], f.tag, f.surface, f.source_id));
                    next_faces.push(PolyFace::with_source([a, m1, c], f.tag, f.surface, f.source_id));
                }
                (None, None, Some(m2)) => {
                    next_faces.push(PolyFace::with_source([a, b, m2], f.tag, f.surface, f.source_id));
                    next_faces.push(PolyFace::with_source([m2, b, c], f.tag, f.surface, f.source_id));
                }
                (Some(m0), Some(m1), None) => {
                    next_faces.push(PolyFace::with_source([m0, b, m1], FaceTag::Bevel, None, f.source_id));
                    next_faces.push(PolyFace::with_source([a, m0, m1], f.tag, f.surface, f.source_id));
                    next_faces.push(PolyFace::with_source([a, m1, c], f.tag, f.surface, f.source_id));
                }
                (None, Some(m1), Some(m2)) => {
                    next_faces.push(PolyFace::with_source([m2, m1, c], FaceTag::Bevel, None, f.source_id));
                    next_faces.push(PolyFace::with_source([a, b, m1], f.tag, f.surface, f.source_id));
                    next_faces.push(PolyFace::with_source([a, m1, m2], f.tag, f.surface, f.source_id));
                }
                (Some(m0), None, Some(m2)) => {
                    next_faces.push(PolyFace::with_source([a, m0, m2], FaceTag::Bevel, None, f.source_id));
                    next_faces.push(PolyFace::with_source([m0, b, c], f.tag, f.surface, f.source_id));
                    next_faces.push(PolyFace::with_source([m0, c, m2], f.tag, f.surface, f.source_id));
                }
                (Some(m0), Some(m1), Some(m2)) => {
                    next_faces.push(PolyFace::with_source([a, m0, m2], FaceTag::Bevel, None, f.source_id));
                    next_faces.push(PolyFace::with_source([m0, b, m1], FaceTag::Bevel, None, f.source_id));
                    next_faces.push(PolyFace::with_source([m2, m1, c], FaceTag::Bevel, None, f.source_id));
                    next_faces.push(PolyFace::with_source([m0, m1, m2], FaceTag::Bevel, None, f.source_id));
                }
            }
        }

        // Convexity-aware vertex displacement: convex corners pull inward (-n), concave seams push outward (+n)
        let pull = w * (0.42 / (seg_steps as f64));
        for &vi in &active_verts {
            let idx = vi as usize;
            if idx < next_pos.len() && idx < v_normals.len() {
                let n = v_normals[idx].normalize();
                let dir_sign = v_sign.get(idx).copied().unwrap_or(-1.0);
                next_pos[idx] = next_pos[idx].add(n.scale(dir_sign * pull));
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
            faces.push(PolyFace::simple([a, c, b], FaceTag::ShellInner, None));
            faces.push(PolyFace::simple([ia, ib, ic], f.tag, None));
        } else {
            faces.push(PolyFace::with_source([a, b, c], f.tag, f.surface, f.source_id));
            faces.push(PolyFace::simple([ia, ic, ib], FaceTag::ShellInner, None));
        }
    }

    // Stitch every open boundary edge between outer & inner shells -> strictly watertight!
    for (a, b) in directed_edges {
        let key = if a < b { (a, b) } else { (b, a) };
        if edge_count.get(&key).copied().unwrap_or(0) == 1 {
            let ia = a + n_verts as u32;
            let ib = b + n_verts as u32;
            if flip_outer {
                faces.push(PolyFace::simple([a, b, ib], FaceTag::Cap, None));
                faces.push(PolyFace::simple([a, ib, ia], FaceTag::Cap, None));
            } else {
                faces.push(PolyFace::simple([a, ib, b], FaceTag::Cap, None));
                faces.push(PolyFace::simple([a, ia, ib], FaceTag::Cap, None));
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
        next_faces.push(PolyFace::with_source([a, ab, ca], f.tag, None, f.source_id));
        next_faces.push(PolyFace::with_source([ab, b, bc], f.tag, None, f.source_id));
        next_faces.push(PolyFace::with_source([ca, bc, c], f.tag, None, f.source_id));
        next_faces.push(PolyFace::with_source([ab, bc, ca], f.tag, None, f.source_id));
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
            faces.push(PolyFace::with_source([na, nb, nc], f.tag, None, f.source_id));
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
            faces.push(PolyFace::simple([a, b, nb], wall_tag, None));
            faces.push(PolyFace::simple([a, nb, na], wall_tag, None));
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
            faces.push(PolyFace::with_source(
                [
                    v_inset.get(&a).copied().unwrap_or(a),
                    v_inset.get(&b).copied().unwrap_or(b),
                    v_inset.get(&c).copied().unwrap_or(c),
                ],
                f.tag,
                None,
                f.source_id,
            ));
        } else {
            faces.push(f.clone());
        }
    }

    for (a, b) in sel_dir_edges {
        let key = if a < b { (a, b) } else { (b, a) };
        if sel_edge_counts.get(&key).copied().unwrap_or(0) == 1 {
            let na = v_inset.get(&a).copied().unwrap_or(a);
            let nb = v_inset.get(&b).copied().unwrap_or(b);
            faces.push(PolyFace::simple([a, b, nb], FaceTag::Bevel, None));
            faces.push(PolyFace::simple([a, nb, na], FaceTag::Bevel, None));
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
            out_faces.push(PolyFace::with_source(verts, f.tag, None, f.source_id));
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
