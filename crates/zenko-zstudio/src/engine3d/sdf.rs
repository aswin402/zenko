//! Inigo Quilez Signed Distance Field (SDF) Organic Sculpting & CSG Kernel + Surface Nets
//! watertight polygonizer — zero external crates, zero regex, zero `.unwrap()`.
//!
//! Enables smooth clay-like organic characters/sculpts (`smooth_union`, `smooth_subtract`,
//! `twist`, `bend`, `shell`, `mirror`) AND hard-surface CAD CSG (`union`, `subtract`, `intersect`),
//! extracted straight to smooth watertight triangle meshes ready for PBR rendering & `.glb`/`.stl`/`.obj` export.

use super::constants::{DEFAULT_SDF_RESOLUTION, MAX_SDF_RESOLUTION, MIN_SDF_RESOLUTION};
use super::geometry::RawMesh;
use super::math::{Mat4, Vec2, Vec3};
use super::Axis3D;
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BooleanOp3D {
    #[default]
    Union,
    Subtract,
    Intersect,
}

/// Recursive declarative Signed Distance Field (SDF) tree (Inigo Quilez formulas).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SdfNode3D {
    Sphere {
        #[serde(default = "default_one")]
        radius: f32,
        #[serde(default)]
        center: [f32; 3],
    },
    Box {
        #[serde(default = "default_box_size")]
        size: [f32; 3],
        #[serde(default)]
        round: f32,
        #[serde(default)]
        center: [f32; 3],
    },
    Capsule {
        a: [f32; 3],
        b: [f32; 3],
        #[serde(default = "default_cap_r")]
        radius: f32,
    },
    Torus {
        #[serde(default = "default_one")]
        major_radius: f32,
        #[serde(default = "default_torus_r")]
        minor_radius: f32,
        #[serde(default)]
        center: [f32; 3],
    },
    Cylinder {
        #[serde(default = "default_half")]
        radius: f32,
        #[serde(default = "default_one")]
        height: f32,
        #[serde(default)]
        center: [f32; 3],
    },
    Cone {
        #[serde(default = "default_half")]
        radius: f32,
        #[serde(default = "default_one")]
        height: f32,
        #[serde(default)]
        center: [f32; 3],
    },
    Ellipsoid {
        radii: [f32; 3],
        #[serde(default)]
        center: [f32; 3],
    },
    Union {
        children: Vec<SdfNode3D>,
    },
    Subtract {
        a: Box<SdfNode3D>,
        b: Box<SdfNode3D>,
    },
    Intersect {
        a: Box<SdfNode3D>,
        b: Box<SdfNode3D>,
    },
    /// Organic polynomial smooth union (clay/character blending).
    SmoothUnion {
        #[serde(default = "default_smooth_k")]
        k: f32,
        children: Vec<SdfNode3D>,
    },
    SmoothSubtract {
        #[serde(default = "default_smooth_k")]
        k: f32,
        a: Box<SdfNode3D>,
        b: Box<SdfNode3D>,
    },
    SmoothIntersect {
        #[serde(default = "default_smooth_k")]
        k: f32,
        a: Box<SdfNode3D>,
        b: Box<SdfNode3D>,
    },
    Transform {
        #[serde(default)]
        position: [f32; 3],
        #[serde(default)]
        rotation_deg: [f32; 3],
        #[serde(default = "default_one")]
        scale: f32,
        child: Box<SdfNode3D>,
    },
    /// Twists geometry helically around the +Y axis (`rate` radians per unit Y).
    Twist {
        rate: f32,
        child: Box<SdfNode3D>,
    },
    /// Bends geometry smoothly in the X-Y plane (`rate` radians per unit X).
    Bend {
        rate: f32,
        child: Box<SdfNode3D>,
    },
    /// Hollows a solid into a thin shell of wall `thickness` (onion modifier).
    Shell {
        thickness: f32,
        child: Box<SdfNode3D>,
    },
    /// Mirrors geometry symmetrically across an axis (`x`, `y`, or `z`).
    Mirror {
        #[serde(default)]
        axis: Axis3D,
        child: Box<SdfNode3D>,
    },
}

fn default_one() -> f32 {
    1.0
}
fn default_half() -> f32 {
    0.5
}
fn default_box_size() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}
fn default_cap_r() -> f32 {
    0.25
}
fn default_torus_r() -> f32 {
    0.25
}
fn default_smooth_k() -> f32 {
    0.22
}

#[inline]
pub fn smin_poly(a: f32, b: f32, k: f32) -> f32 {
    let kk = k.max(1e-5);
    let h = (0.5 + 0.5 * (b - a) / kk).clamp(0.0, 1.0);
    b + (a - b) * h - kk * h * (1.0 - h)
}

#[inline]
pub fn smax_poly(a: f32, b: f32, k: f32) -> f32 {
    -smin_poly(-a, -b, k)
}

/// Evaluates an `SdfNode3D` tree at world point `p`.
pub fn eval_sdf_node(node: &SdfNode3D, p: Vec3) -> f32 {
    match node {
        SdfNode3D::Sphere { radius, center } => {
            p.sub(Vec3::from_array(*center)).length() - radius.abs().max(1e-4)
        }
        SdfNode3D::Box {
            size,
            round,
            center,
        } => {
            let r = round.max(0.0);
            let b = Vec3::new(
                (size[0].abs() * 0.5 - r).max(1e-4),
                (size[1].abs() * 0.5 - r).max(1e-4),
                (size[2].abs() * 0.5 - r).max(1e-4),
            );
            let q = p.sub(Vec3::from_array(*center)).abs().sub(b);
            let out = q.max(Vec3::ZERO).length();
            let inside = q.x.max(q.y.max(q.z)).min(0.0);
            out + inside - r
        }
        SdfNode3D::Capsule { a, b, radius } => {
            let va = Vec3::from_array(*a);
            let vb = Vec3::from_array(*b);
            let pa = p.sub(va);
            let ba = vb.sub(va);
            let h = (pa.dot(ba) / ba.len_sq().max(1e-6)).clamp(0.0, 1.0);
            pa.sub(ba.scale(h)).length() - radius.abs().max(1e-4)
        }
        SdfNode3D::Torus {
            major_radius,
            minor_radius,
            center,
        } => {
            let q = p.sub(Vec3::from_array(*center));
            let xz = (q.x * q.x + q.z * q.z).sqrt() - major_radius.abs().max(1e-4);
            (xz * xz + q.y * q.y).sqrt() - minor_radius.abs().max(1e-4)
        }
        SdfNode3D::Cylinder {
            radius,
            height,
            center,
        } => {
            let q = p.sub(Vec3::from_array(*center));
            let dx = (q.x * q.x + q.z * q.z).sqrt() - radius.abs().max(1e-4);
            let dy = q.y.abs() - height.abs().max(1e-4) * 0.5;
            dx.max(dy).min(0.0) + (dx.max(0.0).hypot(dy.max(0.0)))
        }
        SdfNode3D::Cone {
            radius,
            height,
            center,
        } => {
            let r = radius.abs().max(1e-4);
            let hh = height.abs().max(1e-4) * 0.5;
            let q = p.sub(Vec3::from_array(*center));
            let qx = (q.x * q.x + q.z * q.z).sqrt();
            // Shift apex to y = +hh, base at y = -hh
            let h = 2.0 * hh;
            let k1x = 0.0_f32;
            let k1y = hh;
            let k2x = -r;
            let k2y = h;
            let ca_x = qx - qx.min(if q.y < 0.0 { r } else { 0.0 });
            let ca_y = q.y.abs() - hh;
            let denom = (k2x * k2x + k2y * k2y).max(1e-6);
            let t = (((k1x - qx) * k2x + (k1y - q.y) * k2y) / denom).clamp(0.0, 1.0);
            let cb_x = qx - k1x + k2x * t;
            let cb_y = q.y - k1y + k2y * t;
            let s = if cb_x < 0.0 && ca_y < 0.0 { -1.0 } else { 1.0 };
            s * (ca_x * ca_x + ca_y * ca_y)
                .min(cb_x * cb_x + cb_y * cb_y)
                .sqrt()
        }
        SdfNode3D::Ellipsoid { radii, center } => {
            let r = Vec3::new(
                radii[0].abs().max(1e-4),
                radii[1].abs().max(1e-4),
                radii[2].abs().max(1e-4),
            );
            let q = p.sub(Vec3::from_array(*center));
            let k0 = Vec3::new(q.x / r.x, q.y / r.y, q.z / r.z).length();
            let k1 = Vec3::new(q.x / (r.x * r.x), q.y / (r.y * r.y), q.z / (r.z * r.z))
                .length()
                .max(1e-6);
            k0 * (k0 - 1.0) / k1
        }
        SdfNode3D::Union { children } => children
            .iter()
            .map(|c| eval_sdf_node(c, p))
            .fold(f32::INFINITY, f32::min),
        SdfNode3D::Subtract { a, b } => eval_sdf_node(a, p).max(-eval_sdf_node(b, p)),
        SdfNode3D::Intersect { a, b } => eval_sdf_node(a, p).max(eval_sdf_node(b, p)),
        SdfNode3D::SmoothUnion { k, children } => {
            let mut iter = children.iter();
            let Some(first) = iter.next() else {
                return f32::INFINITY;
            };
            let mut d = eval_sdf_node(first, p);
            for child in iter {
                d = smin_poly(d, eval_sdf_node(child, p), *k);
            }
            d
        }
        SdfNode3D::SmoothSubtract { k, a, b } => {
            smax_poly(eval_sdf_node(a, p), -eval_sdf_node(b, p), *k)
        }
        SdfNode3D::SmoothIntersect { k, a, b } => {
            smax_poly(eval_sdf_node(a, p), eval_sdf_node(b, p), *k)
        }
        SdfNode3D::Transform {
            position,
            rotation_deg,
            scale,
            child,
        } => {
            let sc = scale.abs().max(1e-4);
            let inv_rot = Mat4::from_rot_x(-rotation_deg[0].to_radians())
                .mul(Mat4::from_rot_y(-rotation_deg[1].to_radians()))
                .mul(Mat4::from_rot_z(-rotation_deg[2].to_radians()));
            let q = inv_rot
                .transform_vec(p.sub(Vec3::from_array(*position)))
                .scale(1.0 / sc);
            eval_sdf_node(child, q) * sc
        }
        SdfNode3D::Twist { rate, child } => {
            let (s, c) = (rate * p.y).sin_cos();
            let q = Vec3::new(c * p.x - s * p.z, p.y, s * p.x + c * p.z);
            eval_sdf_node(child, q) * 0.85
        }
        SdfNode3D::Bend { rate, child } => {
            let (s, c) = (rate * p.x).sin_cos();
            let q = Vec3::new(c * p.x - s * p.y, s * p.x + c * p.y, p.z);
            eval_sdf_node(child, q) * 0.85
        }
        SdfNode3D::Shell { thickness, child } => {
            eval_sdf_node(child, p).abs() - thickness.abs().max(1e-4) * 0.5
        }
        SdfNode3D::Mirror { axis, child } => {
            let q = match axis {
                Axis3D::X => Vec3::new(p.x.abs(), p.y, p.z),
                Axis3D::Y => Vec3::new(p.x, p.y.abs(), p.z),
                Axis3D::Z => Vec3::new(p.x, p.y, p.z.abs()),
            };
            eval_sdf_node(child, q)
        }
    }
}

/// Conservative AABB estimation for any `SdfNode3D` tree so Surface Nets packs tight voxel resolution.
pub fn estimate_sdf_bounds(node: &SdfNode3D) -> (Vec3, Vec3) {
    match node {
        SdfNode3D::Sphere { radius, center } => {
            let c = Vec3::from_array(*center);
            let r = Vec3::splat(radius.abs().max(0.05));
            (c.sub(r), c.add(r))
        }
        SdfNode3D::Box { size, center, .. } => {
            let c = Vec3::from_array(*center);
            let h = Vec3::new(size[0].abs() * 0.5, size[1].abs() * 0.5, size[2].abs() * 0.5);
            (c.sub(h), c.add(h))
        }
        SdfNode3D::Capsule { a, b, radius } => {
            let va = Vec3::from_array(*a);
            let vb = Vec3::from_array(*b);
            let r = Vec3::splat(radius.abs().max(0.05));
            (va.min(vb).sub(r), va.max(vb).add(r))
        }
        SdfNode3D::Torus {
            major_radius,
            minor_radius,
            center,
        } => {
            let c = Vec3::from_array(*center);
            let r_xz = major_radius.abs() + minor_radius.abs();
            let r_y = minor_radius.abs().max(0.05);
            (
                c.sub(Vec3::new(r_xz, r_y, r_xz)),
                c.add(Vec3::new(r_xz, r_y, r_xz)),
            )
        }
        SdfNode3D::Cylinder {
            radius,
            height,
            center,
        }
        | SdfNode3D::Cone {
            radius,
            height,
            center,
        } => {
            let c = Vec3::from_array(*center);
            let r = radius.abs().max(0.05);
            let hh = height.abs() * 0.5;
            (
                c.sub(Vec3::new(r, hh, r)),
                c.add(Vec3::new(r, hh, r)),
            )
        }
        SdfNode3D::Ellipsoid { radii, center } => {
            let c = Vec3::from_array(*center);
            let r = Vec3::new(radii[0].abs(), radii[1].abs(), radii[2].abs());
            (c.sub(r), c.add(r))
        }
        SdfNode3D::Union { children } | SdfNode3D::SmoothUnion { children, .. } => {
            let pad = match node {
                SdfNode3D::SmoothUnion { k, .. } => k.abs() * 0.5,
                _ => 0.0,
            };
            let mut bmin = Vec3::splat(f32::INFINITY);
            let mut bmax = Vec3::splat(f32::NEG_INFINITY);
            for ch in children {
                let (mn, mx) = estimate_sdf_bounds(ch);
                bmin = bmin.min(mn);
                bmax = bmax.max(mx);
            }
            if !bmin.x.is_finite() {
                (Vec3::splat(-1.0), Vec3::splat(1.0))
            } else {
                (bmin.sub(Vec3::splat(pad)), bmax.add(Vec3::splat(pad)))
            }
        }
        SdfNode3D::Subtract { a, .. } | SdfNode3D::SmoothSubtract { a, .. } => {
            estimate_sdf_bounds(a)
        }
        SdfNode3D::Intersect { a, b } | SdfNode3D::SmoothIntersect { a, b, .. } => {
            let (a0, a1) = estimate_sdf_bounds(a);
            let (b0, b1) = estimate_sdf_bounds(b);
            (a0.max(b0), a1.min(b1))
        }
        SdfNode3D::Transform {
            position,
            scale,
            child,
            ..
        } => {
            let (mn, mx) = estimate_sdf_bounds(child);
            let r = mn.abs().max(mx.abs()).length() * scale.abs().max(0.05);
            let pos = Vec3::from_array(*position);
            (pos.sub(Vec3::splat(r)), pos.add(Vec3::splat(r)))
        }
        SdfNode3D::Twist { child, .. } | SdfNode3D::Bend { child, .. } => {
            let (mn, mx) = estimate_sdf_bounds(child);
            let r = mn.abs().max(mx.abs()).length() * 1.25;
            (Vec3::splat(-r), Vec3::splat(r))
        }
        SdfNode3D::Shell { thickness, child } => {
            let (mn, mx) = estimate_sdf_bounds(child);
            let p = Vec3::splat(thickness.abs());
            (mn.sub(p), mx.add(p))
        }
        SdfNode3D::Mirror { axis, child } => {
            let (mn, mx) = estimate_sdf_bounds(child);
            match axis {
                Axis3D::X => {
                    let m = mn.x.abs().max(mx.x.abs());
                    (Vec3::new(-m, mn.y, mn.z), Vec3::new(m, mx.y, mx.z))
                }
                Axis3D::Y => {
                    let m = mn.y.abs().max(mx.y.abs());
                    (Vec3::new(mn.x, -m, mn.z), Vec3::new(mx.x, m, mx.z))
                }
                Axis3D::Z => {
                    let m = mn.z.abs().max(mx.z.abs());
                    (Vec3::new(mn.x, mn.y, -m), Vec3::new(mx.x, mx.y, m))
                }
            }
        }
    }
}

/// Extracts a smooth watertight triangle mesh from any scalar SDF `eval_fn` via **Surface Nets**
/// with 4-tap tetrahedron analytical gradient normals.
pub fn polygonize_sdf_surface_nets<F>(
    bmin_raw: Vec3,
    bmax_raw: Vec3,
    resolution: Option<u16>,
    eval_fn: F,
) -> RawMesh
where
    F: Fn(Vec3) -> f32 + Sync,
{
    let res = resolution
        .map(usize::from)
        .unwrap_or(DEFAULT_SDF_RESOLUTION)
        .clamp(MIN_SDF_RESOLUTION, MAX_SDF_RESOLUTION);
    let span = bmax_raw.sub(bmin_raw);
    let pad = span.x.max(span.y).max(span.z).max(0.25) * 0.14;
    let bmin = bmin_raw.sub(Vec3::splat(pad));
    let bmax = bmax_raw.add(Vec3::splat(pad));
    let ext = bmax.sub(bmin);
    let step = Vec3::new(
        ext.x / (res as f32),
        ext.y / (res as f32),
        ext.z / (res as f32),
    );
    let g = res + 1;
    let g2 = g * g;

    // 1. Sample scalar field across (res+1)^3 corners
    let mut vals = vec![0.0_f32; g * g * g];
    for z in 0..g {
        let pz = bmin.z + (z as f32) * step.z;
        for y in 0..g {
            let py = bmin.y + (y as f32) * step.y;
            let row = z * g2 + y * g;
            for x in 0..g {
                let px = bmin.x + (x as f32) * step.x;
                vals[row + x] = eval_fn(Vec3::new(px, py, pz));
            }
        }
    }

    let idx3 = |x: usize, y: usize, z: usize| -> usize { z * g2 + y * g + x };
    let grad_eps = step.x.min(step.y).min(step.z).max(1e-4) * 0.45;
    let sdf_normal = |p: Vec3| -> Vec3 {
        // 4-tap tetrahedron gradient (Inigo Quilez — exact & 33% fewer evals than 6-tap central diff)
        let e0 = Vec3::new(1.0, -1.0, -1.0);
        let e1 = Vec3::new(-1.0, -1.0, 1.0);
        let e2 = Vec3::new(-1.0, 1.0, -1.0);
        let e3 = Vec3::new(1.0, 1.0, 1.0);
        e0.scale(eval_fn(p.add(e0.scale(grad_eps))))
            .add(e1.scale(eval_fn(p.add(e1.scale(grad_eps)))))
            .add(e2.scale(eval_fn(p.add(e2.scale(grad_eps)))))
            .add(e3.scale(eval_fn(p.add(e3.scale(grad_eps)))))
            .normalize()
    };

    const CELL_EDGES: [(usize, usize); 12] = [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    const CORNER_OFF: [[usize; 3]; 8] = [
        [0, 0, 0],
        [1, 0, 0],
        [0, 1, 0],
        [1, 1, 0],
        [0, 0, 1],
        [1, 0, 1],
        [0, 1, 1],
        [1, 1, 1],
    ];

    // 2. Place one Surface Nets vertex per sign-changing cell at average edge zero-crossing
    let mut cell_vert = vec![u32::MAX; res * res * res];
    let cell_idx = |x: usize, y: usize, z: usize| -> usize { (z * res + y) * res + x };
    let mut mesh = RawMesh::default();
    let center_ref = bmin.add(bmax).scale(0.5);

    for z in 0..res {
        for y in 0..res {
            for x in 0..res {
                let mut cv = [0.0_f32; 8];
                let mut mask = 0u8;
                for (ci, off) in CORNER_OFF.iter().enumerate() {
                    let d = vals[idx3(x + off[0], y + off[1], z + off[2])];
                    cv[ci] = d;
                    if d <= 0.0 {
                        mask |= 1u8 << ci;
                    }
                }
                if mask == 0 || mask == 255 {
                    continue;
                }
                let mut sum = Vec3::ZERO;
                let mut count = 0.0_f32;
                for &(e0, e1) in &CELL_EDGES {
                    let d0 = cv[e0];
                    let d1 = cv[e1];
                    if (d0 <= 0.0) != (d1 <= 0.0) {
                        let t = (d0 / (d0 - d1)).clamp(0.0, 1.0);
                        let o0 = CORNER_OFF[e0];
                        let o1 = CORNER_OFF[e1];
                        let px = (x + o0[0]) as f32 + ((o1[0] as f32) - (o0[0] as f32)) * t;
                        let py = (y + o0[1]) as f32 + ((o1[1] as f32) - (o0[1] as f32)) * t;
                        let pz = (z + o0[2]) as f32 + ((o1[2] as f32) - (o0[2] as f32)) * t;
                        sum = sum.add(Vec3::new(
                            bmin.x + px * step.x,
                            bmin.y + py * step.y,
                            bmin.z + pz * step.z,
                        ));
                        count += 1.0;
                    }
                }
                if count > 0.0 {
                    let pos = sum.scale(1.0 / count);
                    let nrm = sdf_normal(pos);
                    let rel = pos.sub(center_ref).normalize();
                    let uv = Vec2::new(
                        0.5 + rel.z.atan2(rel.x) / TAU,
                        0.5 - rel.y.clamp(-1.0, 1.0).asin() / PI,
                    );
                    let vid = mesh.push_vert(pos, nrm, uv);
                    cell_vert[cell_idx(x, y, z)] = vid;
                }
            }
        }
    }

    // 3. Emit dual quads for every interior sign-changing grid edge along X, Y, Z
    let emit_dual_quad = |mesh: &mut RawMesh, v0: u32, v1: u32, v2: u32, v3: u32, flip: bool| {
        if v0 == u32::MAX || v1 == u32::MAX || v2 == u32::MAX || v3 == u32::MAX {
            return;
        }
        if flip {
            mesh.push_quad(v0, v3, v2, v1);
        } else {
            mesh.push_quad(v0, v1, v2, v3);
        }
    };

    for z in 1..res {
        for y in 1..res {
            for x in 1..res {
                let d0 = vals[idx3(x, y, z)];
                let inside0 = d0 <= 0.0;

                // Edge along +X: (x,y,z) -> (x+1,y,z), shared by 4 cells in (y-1..y, z-1..z)
                if x < res {
                    let inside1 = vals[idx3(x + 1, y, z)] <= 0.0;
                    if inside0 != inside1 {
                        let c0 = cell_vert[cell_idx(x, y - 1, z - 1)];
                        let c1 = cell_vert[cell_idx(x, y, z - 1)];
                        let c2 = cell_vert[cell_idx(x, y, z)];
                        let c3 = cell_vert[cell_idx(x, y - 1, z)];
                        emit_dual_quad(&mut mesh, c0, c1, c2, c3, !inside0);
                    }
                }
                // Edge along +Y: (x,y,z) -> (x,y+1,z), shared by 4 cells in (x-1..x, z-1..z)
                if y < res {
                    let inside1 = vals[idx3(x, y + 1, z)] <= 0.0;
                    if inside0 != inside1 {
                        let c0 = cell_vert[cell_idx(x - 1, y, z - 1)];
                        let c1 = cell_vert[cell_idx(x - 1, y, z)];
                        let c2 = cell_vert[cell_idx(x, y, z)];
                        let c3 = cell_vert[cell_idx(x, y, z - 1)];
                        emit_dual_quad(&mut mesh, c0, c1, c2, c3, !inside0);
                    }
                }
                // Edge along +Z: (x,y,z) -> (x,y,z+1), shared by 4 cells in (x-1..x, y-1..y)
                if z < res {
                    let inside1 = vals[idx3(x, y, z + 1)] <= 0.0;
                    if inside0 != inside1 {
                        let c0 = cell_vert[cell_idx(x - 1, y - 1, z)];
                        let c1 = cell_vert[cell_idx(x, y - 1, z)];
                        let c2 = cell_vert[cell_idx(x, y, z)];
                        let c3 = cell_vert[cell_idx(x - 1, y, z)];
                        emit_dual_quad(&mut mesh, c0, c1, c2, c3, !inside0);
                    }
                }
            }
        }
    }

    mesh
}
