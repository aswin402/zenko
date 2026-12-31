//! Procedural watertight 3D primitive library:
//! - Standard & CAD shapes: beveled `Box`, `Sphere`, `Icosphere`, `Cylinder`, `Cone`, `Capsule`,
//!   `Torus`, `Plane`, `Extrude2d`, `Lathe`, `Tube`, `Gear`
//! - **NEW `Text3D`:** Extruded beveled 3D typography straight from OpenType glyph outlines
//!   (`rustybuzz::Face` + `ttf_parser::OutlineBuilder`) with Eberly hole-bridging ear-clipping!
//! - **NEW `SdfTree`:** Inigo Quilez organic SDF sculpting via Surface Nets
//! - **NEW `BooleanCsg`:** Exact hard-surface CSG (`Union | Subtract | Intersect`) on any two
//!   primitives using BVH signed distance + Surface Nets!
//! - **NEW `ImportMesh`:** Pure-Rust `.glb` / `.obj` / `.stl` mesh loader!

use super::bvh::MeshBvh;
use super::cad_ops::{
    AnalyticSurface, PolyMesh, apply_mesh_ops_poly, build_iso_thread_mesh, build_loft_mesh,
    build_nurbs_tube_mesh, build_sweep_mesh,
};
use super::csg_exact::{
    boolean_batch_subtract_exact_poly, boolean_csg_exact_poly,
};
use super::io::{decode_base64_bytes, import_glb_bytes, import_obj_str, import_stl_bytes};
use super::math::{Mat4, Vec2, Vec3, rotate_around_axis};
use super::organic::build_parametric_surface_mesh;
use super::scene_extras::{
    build_fat_line2_mesh, build_heightfield_mesh, build_points_cloud_mesh, build_torus_knot_mesh,
};
use super::sdf::{
    BooleanOp3D, SdfNode3D, estimate_sdf_bounds, eval_sdf_node, polygonize_sdf_surface_nets,
};
use super::{Export3DFormat, Primitive3D};
use crate::svg_path::parse_svg_path_d;
use crate::text_shape::{StudioFontSet, StudioFontStyle};
use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder};
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use vello_cpu::kurbo::PathEl;

#[derive(Debug, Clone, Copy)]
pub struct Vertex3D {
    pub pos: Vec3,
    pub normal: Vec3,
    pub uv: Vec2,
}

#[derive(Debug, Clone, Default)]
pub struct RawMesh {
    pub vertices: Vec<Vertex3D>,
    pub indices: Vec<[u32; 3]>,
}

impl RawMesh {
    pub fn push_vert(&mut self, pos: Vec3, normal: Vec3, uv: Vec2) -> u32 {
        let idx = self.vertices.len() as u32;
        self.vertices.push(Vertex3D {
            pos,
            normal: normal.normalize(),
            uv,
        });
        idx
    }

    pub fn push_tri(&mut self, a: u32, b: u32, c: u32) {
        self.indices.push([a, b, c]);
    }

    pub fn push_quad(&mut self, a: u32, b: u32, c: u32, d: u32) {
        self.indices.push([a, b, c]);
        self.indices.push([a, c, d]);
    }

    pub fn bounds(&self) -> (Vec3, Vec3) {
        let mut mn = Vec3::splat(f32::INFINITY);
        let mut mx = Vec3::splat(f32::NEG_INFINITY);
        for v in &self.vertices {
            mn = mn.min(v.pos);
            mx = mx.max(v.pos);
        }
        if mn.x.is_finite() {
            (mn, mx)
        } else {
            (Vec3::splat(-0.5), Vec3::splat(0.5))
        }
    }

    pub fn recompute_smooth_normals(&mut self) {
        let mut accum = vec![Vec3::ZERO; self.vertices.len()];
        for &[i0, i1, i2] in &self.indices {
            let (a, b, c) = (i0 as usize, i1 as usize, i2 as usize);
            if a < self.vertices.len() && b < self.vertices.len() && c < self.vertices.len() {
                let e1 = self.vertices[b].pos.sub(self.vertices[a].pos);
                let e2 = self.vertices[c].pos.sub(self.vertices[a].pos);
                let fnrm = e1.cross(e2);
                accum[a] = accum[a].add(fnrm);
                accum[b] = accum[b].add(fnrm);
                accum[c] = accum[c].add(fnrm);
            }
        }
        for (v, n) in self.vertices.iter_mut().zip(accum.into_iter()) {
            if n.len_sq() > 1e-10 {
                v.normal = n.normalize();
            }
        }
    }
}

/// Centralized declarative studio showcase primitive descriptors (shared across CLI tools and WebUI).
pub const SHOWCASE_PRIMITIVES: &[(&str, &str)] = &[
    ("material_ball", "Material Ball"),
    ("rounded_cube", "Rounded Cube"),
    ("cloth_drape", "Cloth Drape"),
    ("sphere", "Studio Sphere"),
    ("torus", "Studio Torus"),
    ("box", "Beveled Box"),
];

/// Resolves a showcase primitive slug to its canonical slug and watertight bake-ready `Primitive3D`.
pub fn resolve_showcase_primitive(name: Option<&str>) -> (&'static str, Primitive3D) {
    let key = name
        .map(|s| s.trim().to_ascii_lowercase().replace('-', "_"))
        .unwrap_or_default();
    match key.as_str() {
        "rounded_cube" | "round_box" => (
            "rounded_cube",
            Primitive3D::RoundedCube {
                size: [1.5, 1.5, 1.5],
                radius: 0.18,
                segments: 8,
            },
        ),
        "cloth_drape" | "cloth" => (
            "cloth_drape",
            Primitive3D::ClothDrape {
                width: 2.0,
                depth: 2.0,
                subdivisions: 36,
                folds: 9,
            },
        ),
        "sphere" => (
            "sphere",
            Primitive3D::Sphere {
                radius: 0.95,
                segments: 48,
                rings: 32,
            },
        ),
        "torus" => (
            "torus",
            Primitive3D::Torus {
                major_radius: 0.85,
                minor_radius: 0.30,
                radial_segments: 40,
                tubular_segments: 24,
            },
        ),
        "box" | "cube" => (
            "box",
            Primitive3D::Box {
                size: [1.5, 1.5, 1.5],
                bevel: 0.12,
            },
        ),
        _ => (
            "material_ball",
            Primitive3D::MaterialBall {
                radius: 1.0,
                segments: 44,
            },
        ),
    }
}

pub fn build_primitive_mesh(prim: &Primitive3D) -> RawMesh {
    match prim {
        Primitive3D::Box { size, bevel } => build_box_mesh(*size, *bevel),
        Primitive3D::Sphere {
            radius,
            segments,
            rings,
        } => build_sphere_mesh(*radius, *segments, *rings),
        Primitive3D::Icosphere {
            radius,
            subdivisions,
        } => build_icosphere_mesh(*radius, *subdivisions),
        Primitive3D::Cylinder {
            radius_top,
            radius_bottom,
            height,
            segments,
            open_ended,
        } => build_cylinder_mesh(*radius_top, *radius_bottom, *height, *segments, *open_ended),
        Primitive3D::Cone {
            radius,
            height,
            segments,
        } => build_cylinder_mesh(0.0, *radius, *height, *segments, false),
        Primitive3D::Capsule {
            radius,
            length,
            segments,
            rings,
        } => build_capsule_mesh(*radius, *length, *segments, *rings),
        Primitive3D::Torus {
            major_radius,
            minor_radius,
            radial_segments,
            tubular_segments,
        } => build_torus_mesh(
            *major_radius,
            *minor_radius,
            *radial_segments,
            *tubular_segments,
        ),
        Primitive3D::Plane {
            width,
            depth,
            subdivisions,
        } => build_plane_mesh(*width, *depth, *subdivisions),
        Primitive3D::Extrude2d {
            points,
            holes,
            svg_path,
            depth,
            bevel,
        } => build_extrude2d_mesh(points, holes, svg_path.as_deref(), *depth, *bevel),
        Primitive3D::Lathe { profile, segments } => build_lathe_mesh(profile, *segments),
        Primitive3D::Tube {
            path,
            radius,
            tubular_segments,
            radial_segments,
            closed,
        } => build_tube_mesh(path, *radius, *tubular_segments, *radial_segments, *closed),
        Primitive3D::Gear {
            teeth,
            module,
            thickness,
            bore_radius,
        } => build_gear_mesh(*teeth, *module, *thickness, *bore_radius),
        Primitive3D::Text3D {
            text,
            depth,
            bevel,
            bold,
            italic,
            mono,
            letter_spacing,
        } => build_text3d_mesh(text, *depth, *bevel, *bold, *italic, *mono, *letter_spacing),
        Primitive3D::SdfTree {
            node,
            resolution,
            bounds_min,
            bounds_max,
        } => build_sdf_tree_mesh(node, *resolution, *bounds_min, *bounds_max),
        Primitive3D::BooleanCsg {
            op,
            a,
            b,
            a_offset,
            a_rotation_deg,
            a_scale,
            b_offset,
            b_rotation_deg,
            b_scale,
            resolution,
        } => build_boolean_csg_mesh(
            *op,
            a,
            b,
            *a_offset,
            *a_rotation_deg,
            *a_scale,
            *b_offset,
            *b_rotation_deg,
            *b_scale,
            *resolution,
        ),
        Primitive3D::ImportMesh {
            format,
            data_base64,
            text_data,
        } => build_imported_mesh(*format, data_base64.as_deref(), text_data.as_deref()),
        Primitive3D::CustomMesh {
            positions,
            indices,
            normals,
            uvs,
        } => build_custom_mesh(positions, indices, normals.as_deref(), uvs.as_deref()),
        Primitive3D::Loft {
            profiles,
            closed,
            cap_ends,
        } => build_loft_mesh(profiles, *closed, *cap_ends),
        Primitive3D::Sweep {
            profile,
            path,
            scale_end,
            twist_deg,
            closed,
        } => build_sweep_mesh(profile, path, *scale_end, *twist_deg, *closed),
        Primitive3D::NurbsTube {
            control_points,
            degree,
            radius,
            samples,
            radial_segments,
        } => build_nurbs_tube_mesh(
            control_points,
            *degree,
            *radius,
            *samples,
            *radial_segments,
        ),
        Primitive3D::Thread {
            radius_minor,
            radius_major,
            pitch,
            turns,
            segments_per_turn,
        } => build_iso_thread_mesh(
            *radius_minor,
            *radius_major,
            *pitch,
            *turns,
            *segments_per_turn,
        ),
        Primitive3D::MeshOps { base, ops } => {
            let poly = build_primitive_polymesh(base);
            let (edited, unwrap_after) = apply_mesh_ops_poly(poly, ops);
            let mut out = edited.to_raw_mesh(42.0);
            if unwrap_after {
                super::uv_unwrap::unwrap_lscm_in_place(&mut out);
            }
            out
        }
        Primitive3D::TorusKnot {
            radius,
            tube,
            p,
            q,
            tubular_segments,
            radial_segments,
        } => build_torus_knot_mesh(*radius, *tube, *p, *q, *tubular_segments, *radial_segments),
        Primitive3D::Heightfield {
            width,
            depth,
            subdivisions_x,
            subdivisions_z,
            height_scale,
            noise_freq,
            octaves,
            seed,
            heights,
        } => build_heightfield_mesh(
            *width,
            *depth,
            *subdivisions_x,
            *subdivisions_z,
            *height_scale,
            *noise_freq,
            *octaves,
            *seed,
            heights.as_deref(),
        ),
        Primitive3D::Points {
            positions,
            size,
            shape,
        } => build_points_cloud_mesh(positions, *size, *shape),
        Primitive3D::Line2 {
            points,
            width,
            closed,
            smooth_catmull_rom,
            subdivisions,
        } => build_fat_line2_mesh(points, *width, *closed, *smooth_catmull_rom, *subdivisions),
        Primitive3D::MaterialBall { radius, segments } => {
            build_material_ball_mesh(*radius, *segments)
        }
        Primitive3D::RoundedCube {
            size,
            radius,
            segments,
        } => build_rounded_cube_mesh(*size, *radius, *segments),
        Primitive3D::ClothDrape {
            width,
            depth,
            subdivisions,
            folds,
        } => build_cloth_drape_mesh(*width, *depth, *subdivisions, *folds),
        Primitive3D::ParametricSurface {
            x_expr,
            y_expr,
            z_expr,
            u_range,
            v_range,
            u_steps,
            v_steps,
            closed_u,
            closed_v,
            cap_poles,
        } => build_parametric_surface_mesh(
            x_expr, y_expr, z_expr, *u_range, *v_range, *u_steps, *v_steps, *closed_u, *closed_v,
            *cap_poles,
        ),
    }
}

fn build_custom_mesh(
    positions: &[[f32; 3]],
    indices: &[u32],
    normals: Option<&[[f32; 3]]>,
    uvs: Option<&[[f32; 2]]>,
) -> RawMesh {
    let mut out = RawMesh::default();
    let v_count = positions.len();
    if v_count == 0 {
        return out;
    }
    let has_normals = normals.is_some_and(|n| n.len() == v_count);
    for i in 0..v_count {
        let p = Vec3::from_array(positions[i]);
        let n = if has_normals {
            Vec3::from_array(normals.map(|ns| ns[i]).unwrap_or([0.0, 1.0, 0.0])).normalize()
        } else {
            Vec3::UP
        };
        let uv = uvs
            .and_then(|u| u.get(i))
            .map(|a| Vec2::new(a[0], a[1]))
            .unwrap_or(Vec2::new(0.0, 0.0));
        out.vertices.push(Vertex3D { pos: p, normal: n, uv });
    }
    let max_tris = super::constants::MAX_3D_TRIANGLES;
    if !indices.is_empty() {
        for tri in indices.chunks_exact(3) {
            if out.indices.len() >= max_tris {
                break;
            }
            if (tri[0] as usize) < v_count
                && (tri[1] as usize) < v_count
                && (tri[2] as usize) < v_count
            {
                out.indices.push([tri[0], tri[1], tri[2]]);
            }
        }
    } else {
        for k in (0..v_count).step_by(3) {
            if k + 2 < v_count && out.indices.len() < max_tris {
                out.indices.push([k as u32, (k + 1) as u32, (k + 2) as u32]);
            }
        }
    }
    if !has_normals {
        out.recompute_smooth_normals();
    }
    out
}

fn build_imported_mesh(
    format: Export3DFormat,
    data_base64: Option<&str>,
    text_data: Option<&str>,
) -> RawMesh {
    match format {
        Export3DFormat::Glb => data_base64
            .map(decode_base64_bytes)
            .and_then(|b| import_glb_bytes(&b).ok())
            .unwrap_or_default(),
        Export3DFormat::Obj => {
            if let Some(txt) = text_data {
                import_obj_str(txt).unwrap_or_default()
            } else if let Some(b64) = data_base64 {
                let bytes = decode_base64_bytes(b64);
                std::str::from_utf8(&bytes)
                    .ok()
                    .and_then(|s| import_obj_str(s).ok())
                    .unwrap_or_default()
            } else {
                RawMesh::default()
            }
        }
        Export3DFormat::Stl => {
            if let Some(b64) = data_base64 {
                let bytes = decode_base64_bytes(b64);
                import_stl_bytes(&bytes).unwrap_or_default()
            } else if let Some(txt) = text_data {
                import_stl_bytes(txt.as_bytes()).unwrap_or_default()
            } else {
                RawMesh::default()
            }
        }
        Export3DFormat::ThreeMf | Export3DFormat::Step | Export3DFormat::BlueprintSvg => {
            RawMesh::default()
        }
    }
}

fn build_sdf_tree_mesh(
    node: &SdfNode3D,
    resolution: Option<u16>,
    bmin_override: Option<[f32; 3]>,
    bmax_override: Option<[f32; 3]>,
) -> RawMesh {
    let (est_min, est_max) = estimate_sdf_bounds(node);
    let bmin = bmin_override.map(Vec3::from_array).unwrap_or(est_min);
    let bmax = bmax_override.map(Vec3::from_array).unwrap_or(est_max);
    polygonize_sdf_surface_nets(bmin, bmax, resolution, |p| eval_sdf_node(node, p))
}

/// Hard-surface CSG Boolean (`Union | Subtract | Intersect`) on any two `Primitive3D` shapes.
/// Uses exact BVH4-localized polyhedral CSG + zero-error coplanar simplification by default
/// (`resolution == None`), with optional Surface Nets voxel SDF fallback when `resolution` is set.
fn transform_raw_mesh_mat4(mesh: &mut RawMesh, m: Mat4) {
    let det3 = m.m[0][0] * (m.m[1][1] * m.m[2][2] - m.m[1][2] * m.m[2][1])
        - m.m[1][0] * (m.m[0][1] * m.m[2][2] - m.m[0][2] * m.m[2][1])
        + m.m[2][0] * (m.m[0][1] * m.m[1][2] - m.m[0][2] * m.m[1][1]);
    for v in &mut mesh.vertices {
        v.pos = m.transform_point(v.pos);
        v.normal = m.transform_normal(v.normal);
    }
    if det3 < 0.0 {
        for tri in &mut mesh.indices {
            tri.swap(1, 2);
        }
    }
}

/// Evaluates any `Primitive3D` into a double-precision `PolyMesh` preserving exact analytic
/// surfaces (`Cylinder`, `Sphere`, `Plane`), smooth corner normals, UVs, and operand provenance
/// across chained `BooleanCsg` and `MeshOps` (zero `f32` intermediate metadata loss!).
pub fn build_primitive_polymesh(prim: &Primitive3D) -> PolyMesh {
    match prim {
        Primitive3D::BooleanCsg {
            op,
            a,
            b,
            a_offset,
            a_rotation_deg,
            a_scale,
            b_offset,
            b_rotation_deg,
            b_scale,
            resolution: None,
        } => {
            if let Some(poly) = build_boolean_csg_polymesh_exact(
                *op,
                a,
                b,
                *a_offset,
                *a_rotation_deg,
                *a_scale,
                *b_offset,
                *b_rotation_deg,
                *b_scale,
            ) {
                return poly;
            }
            PolyMesh::from_raw_mesh(&build_primitive_mesh(prim))
        }
        Primitive3D::MeshOps { base, ops } => {
            let poly = build_primitive_polymesh(base);
            apply_mesh_ops_poly(poly, ops).0
        }
        Primitive3D::Cylinder {
            radius_top,
            radius_bottom,
            ..
        } if (radius_top - radius_bottom).abs() <= 1e-4 => {
            let mut poly = PolyMesh::from_raw_mesh(&build_primitive_mesh(prim));
            let r = f64::from(radius_top.max(1e-4));
            let pos = &poly.positions;
            for f in &mut poly.faces {
                let pa = pos[f.verts[0] as usize];
                let pb = pos[f.verts[1] as usize];
                let pc = pos[f.verts[2] as usize];
                let fn_y = pb.sub(pa).cross(pc.sub(pa)).normalize().y;
                if fn_y.abs() < 0.5 {
                    f.surface = Some(AnalyticSurface::Cylinder {
                        axis_origin: [0.0, 0.0, 0.0],
                        axis_dir: [0.0, 1.0, 0.0],
                        radius: r,
                    });
                }
            }
            poly
        }
        Primitive3D::Sphere { radius, .. } | Primitive3D::Icosphere { radius, .. } => {
            let mut poly = PolyMesh::from_raw_mesh(&build_primitive_mesh(prim));
            let r = f64::from(radius.max(1e-4));
            for f in &mut poly.faces {
                f.surface = Some(AnalyticSurface::Sphere {
                    center: [0.0, 0.0, 0.0],
                    radius: r,
                });
            }
            poly
        }
        _ => PolyMesh::from_raw_mesh(&build_primitive_mesh(prim)),
    }
}

/// Flattens chained exact `Subtract` CSG trees (`((base - tool1) - tool2) - ...`) directly in
/// `f64` `PolyMesh` so `boolean_batch_subtract_exact_poly` preserves analytic surfaces, smooth
/// normals, and operand provenance across all holes in one pass!
fn flatten_exact_subtract_chain_poly<'a>(
    prim: &'a Primitive3D,
    acc_m: Mat4,
    out_tools: &mut Vec<PolyMesh>,
) -> (&'a Primitive3D, Mat4) {
    if let Primitive3D::BooleanCsg {
        op: BooleanOp3D::Subtract,
        a,
        b,
        a_offset,
        a_rotation_deg,
        a_scale,
        b_offset,
        b_rotation_deg,
        b_scale,
        resolution: None,
    } = prim
    {
        let ma = acc_m.mul(Mat4::from_trs(
            Vec3::from_array(*a_offset),
            Vec3::from_array(*a_rotation_deg),
            Vec3::from_array(*a_scale),
        ));
        let mb = acc_m.mul(Mat4::from_trs(
            Vec3::from_array(*b_offset),
            Vec3::from_array(*b_rotation_deg),
            Vec3::from_array(*b_scale),
        ));
        let mut tool_poly = build_primitive_polymesh(b);
        tool_poly.transform_mat4(mb);
        out_tools.push(tool_poly);
        return flatten_exact_subtract_chain_poly(a, ma, out_tools);
    }
    (prim, acc_m)
}

#[allow(clippy::too_many_arguments)]
fn build_boolean_csg_polymesh_exact(
    op: BooleanOp3D,
    a: &Primitive3D,
    b: &Primitive3D,
    a_offset: [f32; 3],
    a_rotation_deg: [f32; 3],
    a_scale: [f32; 3],
    b_offset: [f32; 3],
    b_rotation_deg: [f32; 3],
    b_scale: [f32; 3],
) -> Option<PolyMesh> {
    let ma = Mat4::from_trs(
        Vec3::from_array(a_offset),
        Vec3::from_array(a_rotation_deg),
        Vec3::from_array(a_scale),
    );
    let mb = Mat4::from_trs(
        Vec3::from_array(b_offset),
        Vec3::from_array(b_rotation_deg),
        Vec3::from_array(b_scale),
    );

    if op == BooleanOp3D::Subtract {
        let mut tools = Vec::new();
        let mut b_poly = build_primitive_polymesh(b);
        b_poly.transform_mat4(mb);
        tools.push(b_poly);
        let (base_prim, base_m) = flatten_exact_subtract_chain_poly(a, ma, &mut tools);
        if tools.len() > 1 {
            tools.reverse();
            let mut base_poly = build_primitive_polymesh(base_prim);
            base_poly.transform_mat4(base_m);
            let exact = boolean_batch_subtract_exact_poly(&base_poly, &tools);
            if !exact.faces.is_empty() {
                return Some(exact);
            }
        }
    }

    let mut poly_a = build_primitive_polymesh(a);
    let mut poly_b = build_primitive_polymesh(b);
    poly_a.transform_mat4(ma);
    poly_b.transform_mat4(mb);
    let exact = boolean_csg_exact_poly(&poly_a, &poly_b, op);
    (!exact.faces.is_empty()).then_some(exact)
}

#[allow(clippy::too_many_arguments)]
fn build_boolean_csg_mesh(
    op: BooleanOp3D,
    a: &Primitive3D,
    b: &Primitive3D,
    a_offset: [f32; 3],
    a_rotation_deg: [f32; 3],
    a_scale: [f32; 3],
    b_offset: [f32; 3],
    b_rotation_deg: [f32; 3],
    b_scale: [f32; 3],
    resolution: Option<u16>,
) -> RawMesh {
    if resolution.is_none()
        && let Some(exact_poly) = build_boolean_csg_polymesh_exact(
            op,
            a,
            b,
            a_offset,
            a_rotation_deg,
            a_scale,
            b_offset,
            b_rotation_deg,
            b_scale,
        )
    {
        return exact_poly.to_raw_mesh(38.0);
    }

    let ma = Mat4::from_trs(
        Vec3::from_array(a_offset),
        Vec3::from_array(a_rotation_deg),
        Vec3::from_array(a_scale),
    );
    let mb = Mat4::from_trs(
        Vec3::from_array(b_offset),
        Vec3::from_array(b_rotation_deg),
        Vec3::from_array(b_scale),
    );
    let mut mesh_a = build_primitive_mesh(a);
    let mut mesh_b = build_primitive_mesh(b);
    transform_raw_mesh_mat4(&mut mesh_a, ma);
    transform_raw_mesh_mat4(&mut mesh_b, mb);
    let (a0, a1) = mesh_a.bounds();
    let (b0, b1) = mesh_b.bounds();
    let (bmin, bmax) = match op {
        BooleanOp3D::Union => (a0.min(b0), a1.max(b1)),
        BooleanOp3D::Subtract => (a0, a1),
        BooleanOp3D::Intersect => (a0.max(b0), a1.min(b1)),
    };
    let bvh_a = MeshBvh::from_raw_mesh(&mesh_a);
    let bvh_b = MeshBvh::from_raw_mesh(&mesh_b);
    polygonize_sdf_surface_nets(bmin, bmax, resolution, |p| {
        let da = bvh_a.signed_distance(p);
        let db = bvh_b.signed_distance(p);
        match op {
            BooleanOp3D::Union => da.min(db),
            BooleanOp3D::Subtract => da.max(-db),
            BooleanOp3D::Intersect => da.max(db),
        }
    })
}

// ============================================================================
// Native OpenType 3D Extruded Typography (`Primitive3D::Text3D`)
// ============================================================================

struct GlyphContourCollector {
    contours: Vec<Vec<[f32; 2]>>,
    current: Vec<[f32; 2]>,
    cur_pt: [f32; 2],
    offset_x: f32,
    scale: f32,
}

impl GlyphContourCollector {
    fn map(&self, x: f32, y: f32) -> [f32; 2] {
        [self.offset_x + x * self.scale, y * self.scale]
    }
}

impl OutlineBuilder for GlyphContourCollector {
    fn move_to(&mut self, x: f32, y: f32) {
        if self.current.len() >= 3 {
            self.contours.push(std::mem::take(&mut self.current));
        } else {
            self.current.clear();
        }
        let p = self.map(x, y);
        self.cur_pt = p;
        self.current.push(p);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.map(x, y);
        self.cur_pt = p;
        self.current.push(p);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let p0 = self.cur_pt;
        let p1 = self.map(x1, y1);
        let p2 = self.map(x, y);
        for s in 1..=5 {
            let t = s as f32 / 5.0;
            let mt = 1.0 - t;
            self.current.push([
                mt * mt * p0[0] + 2.0 * mt * t * p1[0] + t * t * p2[0],
                mt * mt * p0[1] + 2.0 * mt * t * p1[1] + t * t * p2[1],
            ]);
        }
        self.cur_pt = p2;
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let p0 = self.cur_pt;
        let p1 = self.map(x1, y1);
        let p2 = self.map(x2, y2);
        let p3 = self.map(x, y);
        for s in 1..=6 {
            let t = s as f32 / 6.0;
            let mt = 1.0 - t;
            self.current.push([
                mt * mt * mt * p0[0]
                    + 3.0 * mt * mt * t * p1[0]
                    + 3.0 * mt * t * t * p2[0]
                    + t * t * t * p3[0],
                mt * mt * mt * p0[1]
                    + 3.0 * mt * mt * t * p1[1]
                    + 3.0 * mt * t * t * p2[1]
                    + t * t * t * p3[1],
            ]);
        }
        self.cur_pt = p3;
    }

    fn close(&mut self) {
        if self.current.len() >= 3 {
            self.contours.push(std::mem::take(&mut self.current));
        } else {
            self.current.clear();
        }
    }
}

/// Builds watertight beveled 3D extruded typography straight from Zenko's bundled OpenType fonts.
fn build_text3d_mesh(
    text: &str,
    depth: f32,
    bevel: f32,
    bold: bool,
    italic: bool,
    mono: bool,
    letter_spacing: f32,
) -> RawMesh {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return build_box_mesh([1.0, 0.3, depth.max(0.1)], bevel);
    }
    let Ok(fonts) = StudioFontSet::load_cached() else {
        return build_box_mesh([1.0, 0.3, depth.max(0.1)], bevel);
    };
    let style = StudioFontStyle::from_flags(bold, italic, mono);
    let loaded = fonts.loaded(style);
    let Some(face) = rustybuzz::Face::from_slice(&loaded.bytes, 0) else {
        return build_box_mesh([1.0, 0.3, depth.max(0.1)], bevel);
    };

    let upem = (face.units_per_em() as f32).max(1.0);
    let scale = 1.0 / upem; // 1.0 world unit tall per EM
    let mut buf = rustybuzz::UnicodeBuffer::new();
    buf.push_str(trimmed);
    let shaped = rustybuzz::shape(&face, &[], buf);
    let infos = shaped.glyph_infos();
    let positions = shaped.glyph_positions();

    let mut all_loops: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut pen_x = 0.0_f32;

    for (info, pos) in infos.iter().zip(positions.iter()) {
        let mut collector = GlyphContourCollector {
            contours: Vec::new(),
            current: Vec::new(),
            cur_pt: [0.0, 0.0],
            offset_x: pen_x + (pos.x_offset as f32) * scale,
            scale,
        };
        let _ = face.outline_glyph(GlyphId(info.glyph_id as u16), &mut collector);
        if collector.current.len() >= 3 {
            collector.contours.push(collector.current);
        }
        for mut contour in collector.contours {
            clean_contour_2d(&mut contour);
            if contour.len() >= 3 && polygon_signed_area_2d(&contour).abs() > 1e-6 {
                all_loops.push(contour);
            }
        }
        pen_x += (pos.x_advance as f32) * scale + letter_spacing;
    }

    if all_loops.is_empty() {
        return build_box_mesh([1.0, 0.3, depth.max(0.1)], bevel);
    }

    // Center all glyph contours around origin (0, 0)
    let mut mn_x = f32::INFINITY;
    let mut mx_x = f32::NEG_INFINITY;
    let mut mn_y = f32::INFINITY;
    let mut mx_y = f32::NEG_INFINITY;
    for lp in &all_loops {
        for &[x, y] in lp {
            mn_x = mn_x.min(x);
            mx_x = mx_x.max(x);
            mn_y = mn_y.min(y);
            mx_y = mx_y.max(y);
        }
    }
    let cx = 0.5 * (mn_x + mx_x);
    let cy = 0.5 * (mn_y + mx_y);
    for lp in &mut all_loops {
        for p in lp {
            p[0] -= cx;
            p[1] -= cy;
        }
    }

    // Separate outer contours vs inner holes via point-in-polygon nesting depth (even = outer, odd = hole)
    let loop_count = all_loops.len();
    let mut parents: Vec<Option<usize>> = vec![None; loop_count];
    let mut depths: Vec<usize> = vec![0; loop_count];
    let areas: Vec<f32> = all_loops
        .iter()
        .map(|l| polygon_signed_area_2d(l).abs())
        .collect();

    for i in 0..loop_count {
        let probe = all_loops[i][0];
        let mut depth = 0usize;
        let mut best_parent: Option<(usize, f32)> = None;
        for j in 0..loop_count {
            if i == j || areas[j] <= areas[i] {
                continue;
            }
            if point_in_polygon_2d(probe, &all_loops[j]) {
                depth += 1;
                if best_parent.is_none_or(|(_, ba)| areas[j] < ba) {
                    best_parent = Some((j, areas[j]));
                }
            }
        }
        depths[i] = depth;
        parents[i] = best_parent.map(|(j, _)| j);
    }

    let mut mesh = RawMesh::default();
    let half_d = depth.abs().max(0.04) * 0.5;
    let bev = bevel.clamp(0.0, half_d * 0.4);

    for i in 0..loop_count {
        if depths[i] % 2 != 0 {
            continue; // Hole handled under its immediate outer contour
        }
        let mut outer = all_loops[i].clone();
        if polygon_signed_area_2d(&outer) < 0.0 {
            outer.reverse();
        }
        let mut holes: Vec<Vec<[f32; 2]>> = (0..loop_count)
            .filter(|&h| depths[h] == depths[i] + 1 && parents[h] == Some(i))
            .map(|h| {
                let mut hl = all_loops[h].clone();
                if polygon_signed_area_2d(&hl) > 0.0 {
                    hl.reverse(); // Holes CW
                }
                hl
            })
            .collect();

        // Side walls for outer ring (CCW) and every hole ring (CW -> inward normals)
        emit_extruded_wall(&mut mesh, &outer, half_d, bev);
        for hole in &holes {
            emit_extruded_wall(&mut mesh, hole, half_d, 0.0);
        }

        // Bridge all holes into outer polygon (ordered by rightmost X vertex descending)
        let merged = merge_polygon_with_holes(outer, &mut holes);
        let cap_tris = ear_clip_polygon_2d(&merged);

        // Front (+Z) & Back (-Z) caps
        let f_base = mesh.vertices.len() as u32;
        let front_n = Vec3::new(0.0, 0.0, 1.0);
        for p in &merged {
            mesh.push_vert(Vec3::new(p[0], p[1], half_d), front_n, Vec2::new(p[0], p[1]));
        }
        for &[a, b, c] in &cap_tris {
            mesh.push_tri(f_base + a as u32, f_base + b as u32, f_base + c as u32);
        }

        let b_base = mesh.vertices.len() as u32;
        let back_n = Vec3::new(0.0, 0.0, -1.0);
        for p in &merged {
            mesh.push_vert(Vec3::new(p[0], p[1], -half_d), back_n, Vec2::new(p[0], p[1]));
        }
        for &[a, b, c] in &cap_tris {
            mesh.push_tri(b_base + a as u32, b_base + c as u32, b_base + b as u32);
        }
    }

    mesh
}

fn emit_extruded_wall(mesh: &mut RawMesh, ring: &[[f32; 2]], half_d: f32, bev: f32) {
    let n = ring.len();
    if n < 3 {
        return;
    }
    let z_slices: &[f32] = if bev > 1e-4 {
        &[-half_d, -half_d + bev, half_d - bev, half_d]
    } else {
        &[-half_d, half_d]
    };
    for s in 0..(z_slices.len() - 1) {
        let z0 = z_slices[s];
        let z1 = z_slices[s + 1];
        for i in 0..n {
            let j = (i + 1) % n;
            let p00 = Vec3::new(ring[i][0], ring[i][1], z0);
            let p10 = Vec3::new(ring[j][0], ring[j][1], z0);
            let p11 = Vec3::new(ring[j][0], ring[j][1], z1);
            let p01 = Vec3::new(ring[i][0], ring[i][1], z1);
            let fnrm = p10.sub(p00).cross(p01.sub(p00)).normalize();
            let v00 = mesh.push_vert(p00, fnrm, Vec2::new(i as f32 / n as f32, 0.0));
            let v10 = mesh.push_vert(p10, fnrm, Vec2::new((i + 1) as f32 / n as f32, 0.0));
            let v11 = mesh.push_vert(p11, fnrm, Vec2::new((i + 1) as f32 / n as f32, 1.0));
            let v01 = mesh.push_vert(p01, fnrm, Vec2::new(i as f32 / n as f32, 1.0));
            mesh.push_quad(v00, v10, v11, v01);
        }
    }
}

fn clean_contour_2d(pts: &mut Vec<[f32; 2]>) {
    pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5);
    while pts.len() >= 2 {
        let f = pts[0];
        let l = pts[pts.len() - 1];
        if (f[0] - l[0]).abs() < 1e-5 && (f[1] - l[1]).abs() < 1e-5 {
            pts.pop();
        } else {
            break;
        }
    }
}

fn point_in_polygon_2d(p: [f32; 2], poly: &[[f32; 2]]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let cond = (a[1] > p[1]) != (b[1] > p[1]);
        if cond {
            let x_int = a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if p[0] < x_int {
                inside = !inside;
            }
        }
    }
    inside
}

/// Eberly hole-bridging: splices CW holes into a CCW outer polygon along closest valid rightmost vertex.
fn merge_polygon_with_holes(mut outer: Vec<[f32; 2]>, holes: &mut [Vec<[f32; 2]>]) -> Vec<[f32; 2]> {
    if holes.is_empty() {
        return outer;
    }
    // Sort holes by their rightmost X coordinate descending so bridges never cross earlier holes
    holes.sort_by(|h1, h2| {
        let m1 = h1.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
        let m2 = h2.iter().map(|p| p[0]).fold(f32::NEG_INFINITY, f32::max);
        m2.total_cmp(&m1)
    });

    for hole in holes.iter() {
        if hole.len() < 3 || outer.len() < 3 {
            continue;
        }
        let Some((h_idx, &h_pt)) = hole
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a[0].total_cmp(&b[0]))
        else {
            continue;
        };
        // Find closest outer vertex with x >= h_pt[0] (or nearest overall fallback)
        let o_idx = outer
            .iter()
            .enumerate()
            .filter(|(_, p)| p[0] >= h_pt[0] - 1e-4)
            .min_by(|(_, a), (_, b)| {
                let da = (a[0] - h_pt[0]).hypot(a[1] - h_pt[1]);
                let db = (b[0] - h_pt[0]).hypot(b[1] - h_pt[1]);
                da.total_cmp(&db)
            })
            .or_else(|| {
                outer.iter().enumerate().min_by(|(_, a), (_, b)| {
                    let da = (a[0] - h_pt[0]).hypot(a[1] - h_pt[1]);
                    let db = (b[0] - h_pt[0]).hypot(b[1] - h_pt[1]);
                    da.total_cmp(&db)
                })
            })
            .map(|(i, _)| i)
            .unwrap_or(0);

        let mut merged = Vec::with_capacity(outer.len() + hole.len() + 2);
        merged.extend_from_slice(&outer[..=o_idx]);
        for k in 0..=hole.len() {
            merged.push(hole[(h_idx + k) % hole.len()]);
        }
        merged.push(outer[o_idx]);
        if o_idx + 1 < outer.len() {
            merged.extend_from_slice(&outer[o_idx + 1..]);
        }
        outer = merged;
    }
    outer
}

// ============================================================================
// Standard Watertight Primitives (Box, Sphere, Icosphere, Cylinder, Capsule, Torus, Plane, Extrude2d, Lathe, Tube, Gear)
// ============================================================================

pub fn build_box_mesh(size: [f32; 3], bevel: f32) -> RawMesh {
    let hx = (size[0].abs() * 0.5).max(1e-4);
    let hy = (size[1].abs() * 0.5).max(1e-4);
    let hz = (size[2].abs() * 0.5).max(1e-4);
    let b = bevel.clamp(0.0, hx.min(hy).min(hz) * 0.45);
    if b > 1e-4 {
        return build_rounded_box_mesh(hx, hy, hz, b, 4);
    }

    let mut mesh = RawMesh::default();
    let faces: [([Vec3; 4], Vec3); 6] = [
        (
            [
                Vec3::new(-hx, -hy, hz),
                Vec3::new(hx, -hy, hz),
                Vec3::new(hx, hy, hz),
                Vec3::new(-hx, hy, hz),
            ],
            Vec3::new(0.0, 0.0, 1.0),
        ),
        (
            [
                Vec3::new(hx, -hy, -hz),
                Vec3::new(-hx, -hy, -hz),
                Vec3::new(-hx, hy, -hz),
                Vec3::new(hx, hy, -hz),
            ],
            Vec3::new(0.0, 0.0, -1.0),
        ),
        (
            [
                Vec3::new(hx, -hy, hz),
                Vec3::new(hx, -hy, -hz),
                Vec3::new(hx, hy, -hz),
                Vec3::new(hx, hy, hz),
            ],
            Vec3::new(1.0, 0.0, 0.0),
        ),
        (
            [
                Vec3::new(-hx, -hy, -hz),
                Vec3::new(-hx, -hy, hz),
                Vec3::new(-hx, hy, hz),
                Vec3::new(-hx, hy, -hz),
            ],
            Vec3::new(-1.0, 0.0, 0.0),
        ),
        (
            [
                Vec3::new(-hx, hy, hz),
                Vec3::new(hx, hy, hz),
                Vec3::new(hx, hy, -hz),
                Vec3::new(-hx, hy, -hz),
            ],
            Vec3::new(0.0, 1.0, 0.0),
        ),
        (
            [
                Vec3::new(-hx, -hy, -hz),
                Vec3::new(hx, -hy, -hz),
                Vec3::new(hx, -hy, hz),
                Vec3::new(-hx, -hy, hz),
            ],
            Vec3::new(0.0, -1.0, 0.0),
        ),
    ];

    for (corners, n) in faces {
        let i0 = mesh.push_vert(corners[0], n, Vec2::new(0.0, 0.0));
        let i1 = mesh.push_vert(corners[1], n, Vec2::new(1.0, 0.0));
        let i2 = mesh.push_vert(corners[2], n, Vec2::new(1.0, 1.0));
        let i3 = mesh.push_vert(corners[3], n, Vec2::new(0.0, 1.0));
        mesh.push_quad(i0, i1, i2, i3);
    }
    mesh
}

fn build_rounded_box_mesh(hx: f32, hy: f32, hz: f32, r: f32, segs: u16) -> RawMesh {
    let mut mesh = RawMesh::default();
    let ix = (hx - r).max(0.0);
    let iy = (hy - r).max(0.0);
    let iz = (hz - r).max(0.0);
    let steps = usize::from(segs.clamp(2, 10)) * 2;
    let face_axes: [(Vec3, Vec3, Vec3); 6] = [
        (Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)),
        (Vec3::new(0.0, 0.0, -1.0), Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)),
        (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 1.0, 0.0)),
        (Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 1.0, 0.0)),
        (Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -1.0)),
        (Vec3::new(0.0, -1.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
    ];

    for (n_axis, u_axis, v_axis) in face_axes {
        let base = mesh.vertices.len() as u32;
        for row in 0..=steps {
            let fv = row as f32 / steps as f32;
            let tv = fv * 2.0 - 1.0;
            for col in 0..=steps {
                let fu = col as f32 / steps as f32;
                let tu = fu * 2.0 - 1.0;
                let cube_p = n_axis.add(u_axis.scale(tu)).add(v_axis.scale(tv));
                let dir = cube_p.normalize();
                let pos = Vec3::new(
                    (ix * cube_p.x).clamp(-ix, ix) + dir.x * r,
                    (iy * cube_p.y).clamp(-iy, iy) + dir.y * r,
                    (iz * cube_p.z).clamp(-iz, iz) + dir.z * r,
                );
                mesh.push_vert(pos, dir, Vec2::new(fu, fv));
            }
        }
        let stride = (steps + 1) as u32;
        for row in 0..steps as u32 {
            for col in 0..steps as u32 {
                let i0 = base + row * stride + col;
                mesh.push_quad(i0, i0 + 1, i0 + stride + 1, i0 + stride);
            }
        }
    }
    mesh.recompute_smooth_normals();
    mesh
}

fn build_sphere_mesh(radius: f32, segments: u16, rings: u16) -> RawMesh {
    let r = radius.abs().max(1e-4);
    let seg = usize::from(segments.clamp(6, 72));
    let rng = usize::from(rings.clamp(4, 48));
    let mut mesh = RawMesh::default();
    for j in 0..=rng {
        let v = j as f32 / rng as f32;
        let (sin_p, cos_p) = (v * PI).sin_cos();
        for i in 0..=seg {
            let u = i as f32 / seg as f32;
            let (sin_t, cos_t) = (u * TAU).sin_cos();
            let n = Vec3::new(sin_p * cos_t, cos_p, sin_p * sin_t);
            mesh.push_vert(n.scale(r), n, Vec2::new(u, 1.0 - v));
        }
    }
    let stride = (seg + 1) as u32;
    for j in 0..rng as u32 {
        for i in 0..seg as u32 {
            let a = j * stride + i;
            let b = a + 1;
            let c = a + stride + 1;
            let d = a + stride;
            if j > 0 {
                mesh.push_tri(a, b, d);
            }
            if j + 1 < rng as u32 {
                mesh.push_tri(b, c, d);
            }
        }
    }
    mesh
}

fn build_icosphere_mesh(radius: f32, subdivisions: u8) -> RawMesh {
    let r = radius.abs().max(1e-4);
    let sub = subdivisions.min(4);
    let t = (1.0 + 5.0_f32.sqrt()) * 0.5;
    let mut verts: Vec<Vec3> = vec![
        Vec3::new(-1.0, t, 0.0), Vec3::new(1.0, t, 0.0), Vec3::new(-1.0, -t, 0.0), Vec3::new(1.0, -t, 0.0),
        Vec3::new(0.0, -1.0, t), Vec3::new(0.0, 1.0, t), Vec3::new(0.0, -1.0, -t), Vec3::new(0.0, 1.0, -t),
        Vec3::new(t, 0.0, -1.0), Vec3::new(t, 0.0, 1.0), Vec3::new(-t, 0.0, -1.0), Vec3::new(-t, 0.0, 1.0),
    ]
    .into_iter()
    .map(Vec3::normalize)
    .collect();

    let mut tris: Vec<[u32; 3]> = vec![
        [0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11],
        [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8],
        [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9],
        [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1],
    ];

    for _ in 0..sub {
        let mut cache = HashMap::<(u32, u32), u32>::new();
        let mut next_tris = Vec::with_capacity(tris.len() * 4);
        let mut midpoint = |a: u32, b: u32, vs: &mut Vec<Vec3>| -> u32 {
            let key = if a < b { (a, b) } else { (b, a) };
            if let Some(&idx) = cache.get(&key) {
                return idx;
            }
            let mid = vs[a as usize].add(vs[b as usize]).normalize();
            let idx = vs.len() as u32;
            vs.push(mid);
            cache.insert(key, idx);
            idx
        };
        for [a, b, c] in tris {
            let ab = midpoint(a, b, &mut verts);
            let bc = midpoint(b, c, &mut verts);
            let ca = midpoint(c, a, &mut verts);
            next_tris.push([a, ab, ca]);
            next_tris.push([b, bc, ab]);
            next_tris.push([c, ca, bc]);
            next_tris.push([ab, bc, ca]);
        }
        tris = next_tris;
    }

    let mut mesh = RawMesh::default();
    for v in verts {
        let u = 0.5 + v.z.atan2(v.x) / TAU;
        let vv = 0.5 - v.y.clamp(-1.0, 1.0).asin() / PI;
        mesh.push_vert(v.scale(r), v, Vec2::new(u, vv));
    }
    mesh.indices = tris;
    mesh
}

fn build_cylinder_mesh(
    r_top: f32,
    r_bot: f32,
    height: f32,
    segments: u16,
    open_ended: bool,
) -> RawMesh {
    let rt = r_top.max(0.0);
    let rb = r_bot.max(0.0);
    let hh = height.abs().max(1e-4) * 0.5;
    let seg = usize::from(segments.clamp(3, 96));
    let slope = (rb - rt) / (2.0 * hh);
    let mut mesh = RawMesh::default();

    let base = mesh.vertices.len() as u32;
    for i in 0..=seg {
        let u = i as f32 / seg as f32;
        let (s, c) = (u * TAU).sin_cos();
        let n = Vec3::new(c, slope, s).normalize();
        mesh.push_vert(Vec3::new(rb * c, -hh, rb * s), n, Vec2::new(u, 0.0));
        mesh.push_vert(Vec3::new(rt * c, hh, rt * s), n, Vec2::new(u, 1.0));
    }
    for i in 0..seg as u32 {
        let b0 = base + i * 2;
        mesh.push_tri(b0, b0 + 3, b0 + 2);
        mesh.push_tri(b0, b0 + 1, b0 + 3);
    }

    if !open_ended {
        if rt > 1e-5 {
            let center = mesh.push_vert(Vec3::new(0.0, hh, 0.0), Vec3::UP, Vec2::new(0.5, 0.5));
            let ring_start = mesh.vertices.len() as u32;
            for i in 0..=seg {
                let (s, c) = ((i as f32 / seg as f32) * TAU).sin_cos();
                mesh.push_vert(
                    Vec3::new(rt * c, hh, rt * s),
                    Vec3::UP,
                    Vec2::new(0.5 + 0.5 * c, 0.5 + 0.5 * s),
                );
            }
            for i in 0..seg as u32 {
                mesh.push_tri(center, ring_start + i + 1, ring_start + i);
            }
        }
        if rb > 1e-5 {
            let down = Vec3::new(0.0, -1.0, 0.0);
            let center = mesh.push_vert(Vec3::new(0.0, -hh, 0.0), down, Vec2::new(0.5, 0.5));
            let ring_start = mesh.vertices.len() as u32;
            for i in 0..=seg {
                let (s, c) = ((i as f32 / seg as f32) * TAU).sin_cos();
                mesh.push_vert(
                    Vec3::new(rb * c, -hh, rb * s),
                    down,
                    Vec2::new(0.5 + 0.5 * c, 0.5 - 0.5 * s),
                );
            }
            for i in 0..seg as u32 {
                mesh.push_tri(center, ring_start + i, ring_start + i + 1);
            }
        }
    }
    mesh
}

fn build_capsule_mesh(radius: f32, length: f32, segments: u16, rings: u16) -> RawMesh {
    let r = radius.abs().max(1e-4);
    let half_cyl = length.abs() * 0.5;
    let cap_rings = usize::from(rings.clamp(3, 24));
    let mut profile = Vec::with_capacity(cap_rings * 2 + 2);
    for i in 0..=cap_rings {
        let a = -PI * 0.5 + (i as f32 / cap_rings as f32) * (PI * 0.5);
        profile.push([r * a.cos().max(0.0), -half_cyl + r * a.sin()]);
    }
    for i in 0..=cap_rings {
        let a = (i as f32 / cap_rings as f32) * (PI * 0.5);
        profile.push([r * a.cos().max(0.0), half_cyl + r * a.sin()]);
    }
    build_lathe_mesh(&profile, segments)
}

fn build_torus_mesh(major: f32, minor: f32, rad_seg: u16, tub_seg: u16) -> RawMesh {
    let r_maj = major.abs().max(1e-4);
    let r_min = minor.abs().max(1e-4);
    let rs = usize::from(rad_seg.clamp(6, 48));
    let ts = usize::from(tub_seg.clamp(8, 72));
    let mut mesh = RawMesh::default();
    for j in 0..=rs {
        let v = j as f32 / rs as f32;
        let (sin_p, cos_p) = (v * TAU).sin_cos();
        for i in 0..=ts {
            let u = i as f32 / ts as f32;
            let (sin_t, cos_t) = (u * TAU).sin_cos();
            let ring = r_maj + r_min * cos_p;
            let pos = Vec3::new(ring * cos_t, r_min * sin_p, ring * sin_t);
            let center = Vec3::new(r_maj * cos_t, 0.0, r_maj * sin_t);
            mesh.push_vert(pos, pos.sub(center).normalize(), Vec2::new(u, v));
        }
    }
    let stride = (ts + 1) as u32;
    for j in 0..rs as u32 {
        for i in 0..ts as u32 {
            let a = j * stride + i;
            mesh.push_quad(a, a + stride, a + stride + 1, a + 1);
        }
    }
    mesh
}

pub fn build_plane_mesh(width: f32, depth: f32, subdivisions: u16) -> RawMesh {
    let w = width.abs().max(1e-4);
    let d = depth.abs().max(1e-4);
    let sub = usize::from(subdivisions.clamp(1, 32));
    let mut mesh = RawMesh::default();
    for z in 0..=sub {
        let fv = z as f32 / sub as f32;
        let pz = (fv - 0.5) * d;
        for x in 0..=sub {
            let fu = x as f32 / sub as f32;
            let px = (fu - 0.5) * w;
            mesh.push_vert(Vec3::new(px, 0.0, pz), Vec3::UP, Vec2::new(fu, fv));
        }
    }
    let stride = (sub + 1) as u32;
    for z in 0..sub as u32 {
        for x in 0..sub as u32 {
            let a = z * stride + x;
            mesh.push_quad(a, a + stride, a + stride + 1, a + 1);
        }
    }
    mesh
}

fn build_lathe_mesh(profile: &[[f32; 2]], segments: u16) -> RawMesh {
    if profile.len() < 2 {
        return build_cylinder_mesh(0.5, 0.5, 1.0, segments, false);
    }
    let seg = usize::from(segments.clamp(4, 96));
    let mut mesh = RawMesh::default();
    let p_len = profile.len();

    for (pi, &[rad_raw, y]) in profile.iter().enumerate() {
        let rad = rad_raw.max(0.0);
        let v = pi as f32 / (p_len - 1).max(1) as f32;
        let prev = profile[pi.saturating_sub(1)];
        let next = profile[(pi + 1).min(p_len - 1)];
        let dr = next[0] - prev[0];
        let dy = next[1] - prev[1];
        let len = dy.hypot(dr);
        let (nr, ny) = if len > 1e-6 {
            (dy / len, -dr / len)
        } else {
            (1.0, 0.0)
        };
        for si in 0..=seg {
            let u = si as f32 / seg as f32;
            let (s, c) = (u * TAU).sin_cos();
            mesh.push_vert(
                Vec3::new(rad * c, y, rad * s),
                Vec3::new(nr * c, ny, nr * s).normalize(),
                Vec2::new(u, v),
            );
        }
    }
    let stride = (seg + 1) as u32;
    for pi in 0..(p_len - 1) as u32 {
        for si in 0..seg as u32 {
            let a = pi * stride + si;
            mesh.push_quad(a, a + stride, a + stride + 1, a + 1);
        }
    }
    mesh
}

fn build_tube_mesh(
    path: &[[f32; 3]],
    radius: f32,
    tubular_segments: u16,
    radial_segments: u16,
    closed: bool,
) -> RawMesh {
    if path.len() < 2 {
        return build_cylinder_mesh(radius, radius, 1.0, radial_segments, false);
    }
    let pts = resample_polyline_3d(path, usize::from(tubular_segments.clamp(4, 128)), closed);
    if pts.len() < 2 {
        return RawMesh::default();
    }
    let r = radius.abs().max(1e-4);
    let rseg = usize::from(radial_segments.clamp(4, 36));
    let n_pts = pts.len();
    let mut mesh = RawMesh::default();

    let mut tangents = Vec::with_capacity(n_pts);
    for i in 0..n_pts {
        let prev = if i == 0 {
            if closed { pts[n_pts - 1] } else { pts[0] }
        } else {
            pts[i - 1]
        };
        let next = if i + 1 == n_pts {
            if closed { pts[0] } else { pts[n_pts - 1] }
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
        let center = pts[i];
        for j in 0..=rseg {
            let v = j as f32 / rseg as f32;
            let (s, c) = (v * TAU).sin_cos();
            let dir = normal.scale(c).add(binormal.scale(s)).normalize();
            mesh.push_vert(center.add(dir.scale(r)), dir, Vec2::new(u, v));
        }
    }

    let stride = (rseg + 1) as u32;
    let rings_to_connect = if closed { n_pts } else { n_pts - 1 };
    for i in 0..rings_to_connect {
        let next_i = (i + 1) % n_pts;
        let r0 = (i as u32) * stride;
        let r1 = (next_i as u32) * stride;
        for j in 0..rseg as u32 {
            mesh.push_quad(r0 + j, r0 + j + 1, r1 + j + 1, r1 + j);
        }
    }
    mesh
}

fn resample_polyline_3d(raw: &[[f32; 3]], target_segs: usize, closed: bool) -> Vec<Vec3> {
    let mut pts: Vec<Vec3> = raw.iter().copied().map(Vec3::from_array).collect();
    if closed && pts.len() >= 2 {
        pts.push(pts[0]);
    }
    let mut cum = vec![0.0_f32; pts.len()];
    for i in 1..pts.len() {
        cum[i] = cum[i - 1] + pts[i].sub(pts[i - 1]).length();
    }
    let total = *cum.last().unwrap_or(&0.0);
    if total < 1e-5 {
        return pts;
    }
    let count = target_segs.max(pts.len());
    let mut out = Vec::with_capacity(count + 1);
    for k in 0..=count {
        let target_d = (k as f32 / count as f32) * total;
        let mut idx = 0usize;
        while idx + 1 < cum.len() && cum[idx + 1] < target_d {
            idx += 1;
        }
        let next = (idx + 1).min(pts.len() - 1);
        let span = (cum[next] - cum[idx]).max(1e-6);
        let t = ((target_d - cum[idx]) / span).clamp(0.0, 1.0);
        out.push(pts[idx].lerp(pts[next], t));
    }
    if closed && out.len() > 2 {
        out.pop();
    }
    out
}

fn sample_svg_path_points(d: &str) -> Vec<[f32; 2]> {
    let bez = parse_svg_path_d(d);
    let mut pts = Vec::new();
    let mut cur = (0.0_f32, 0.0_f32);
    for el in bez.elements() {
        match *el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => {
                cur = (p.x as f32, -(p.y as f32));
                pts.push([cur.0, cur.1]);
            }
            PathEl::QuadTo(p1, p2) => {
                let (x0, y0) = cur;
                let (x1, y1) = (p1.x as f32, -(p1.y as f32));
                let (x2, y2) = (p2.x as f32, -(p2.y as f32));
                for s in 1..=8 {
                    let t = s as f32 / 8.0;
                    let mt = 1.0 - t;
                    pts.push([
                        mt * mt * x0 + 2.0 * mt * t * x1 + t * t * x2,
                        mt * mt * y0 + 2.0 * mt * t * y1 + t * t * y2,
                    ]);
                }
                cur = (x2, y2);
            }
            PathEl::CurveTo(p1, p2, p3) => {
                let (x0, y0) = cur;
                let (x1, y1) = (p1.x as f32, -(p1.y as f32));
                let (x2, y2) = (p2.x as f32, -(p2.y as f32));
                let (x3, y3) = (p3.x as f32, -(p3.y as f32));
                for s in 1..=10 {
                    let t = s as f32 / 10.0;
                    let mt = 1.0 - t;
                    pts.push([
                        mt * mt * mt * x0
                            + 3.0 * mt * mt * t * x1
                            + 3.0 * mt * t * t * x2
                            + t * t * t * x3,
                        mt * mt * mt * y0
                            + 3.0 * mt * mt * t * y1
                            + 3.0 * mt * t * t * y2
                            + t * t * t * y3,
                    ]);
                }
                cur = (x3, y3);
            }
            PathEl::ClosePath => {}
        }
    }
    if pts.len() >= 3 {
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for &[x, y] in &pts {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        let cx = 0.5 * (min_x + max_x);
        let cy = 0.5 * (min_y + max_y);
        let span = (max_x - min_x).max(max_y - min_y).max(1e-4);
        let inv = if span > 8.0 { 2.0 / span } else { 1.0 };
        for p in &mut pts {
            p[0] = (p[0] - cx) * inv;
            p[1] = (p[1] - cy) * inv;
        }
    }
    pts
}

fn polygon_signed_area_2d(pts: &[[f32; 2]]) -> f32 {
    let mut sum = 0.0_f32;
    let n = pts.len();
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    sum * 0.5
}

fn point_in_tri_2d(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let cross = |u: [f32; 2], v: [f32; 2], w: [f32; 2]| -> f32 {
        (v[0] - u[0]) * (w[1] - u[1]) - (v[1] - u[1]) * (w[0] - u[0])
    };
    cross(a, b, p) >= -1e-6 && cross(b, c, p) >= -1e-6 && cross(c, a, p) >= -1e-6
}

fn ear_clip_polygon_2d(pts: &[[f32; 2]]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    let mut idx_list: Vec<usize> = (0..n).collect();
    let mut tris = Vec::with_capacity(n.saturating_sub(2));
    let mut guard = n * n + 16;

    while idx_list.len() > 3 && guard > 0 {
        guard -= 1;
        let m = idx_list.len();
        let mut clipped = false;
        for i in 0..m {
            let prev = idx_list[(i + m - 1) % m];
            let curr = idx_list[i];
            let next = idx_list[(i + 1) % m];
            let a = pts[prev];
            let b = pts[curr];
            let c = pts[next];
            let area2 = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
            if area2 <= 1e-7 {
                continue;
            }
            let any_inside = idx_list
                .iter()
                .any(|&o| o != prev && o != curr && o != next && point_in_tri_2d(pts[o], a, b, c));
            if !any_inside {
                tris.push([prev, curr, next]);
                idx_list.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            tris.push([idx_list[0], idx_list[1], idx_list[2]]);
            idx_list.remove(1);
        }
    }
    if idx_list.len() == 3 {
        tris.push([idx_list[0], idx_list[1], idx_list[2]]);
    }
    tris
}

fn build_extrude2d_mesh(
    points: &[[f32; 2]],
    holes: &[Vec<[f32; 2]>],
    svg_path: Option<&str>,
    depth: f32,
    bevel: f32,
) -> RawMesh {
    let mut poly: Vec<[f32; 2]> = if !points.is_empty() {
        points.to_vec()
    } else if let Some(d) = svg_path {
        sample_svg_path_points(d)
    } else {
        vec![[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]]
    };

    clean_contour_2d(&mut poly);
    if poly.len() < 3 {
        return build_box_mesh([1.0, 1.0, depth.max(0.1)], bevel);
    }
    if polygon_signed_area_2d(&poly) < 0.0 {
        poly.reverse();
    }

    let half_d = depth.abs().max(0.02) * 0.5;
    let bev = bevel.clamp(0.0, half_d * 0.45);

    // When explicit 2D holes are supplied, bridge them cleanly using Eberly hole-bridging!
    let mut clean_holes: Vec<Vec<[f32; 2]>> = holes
        .iter()
        .filter_map(|h| {
            let mut ring = h.clone();
            clean_contour_2d(&mut ring);
            if ring.len() < 3 || polygon_signed_area_2d(&ring).abs() <= 1e-6 {
                return None;
            }
            if polygon_signed_area_2d(&ring) > 0.0 {
                ring.reverse(); // Holes must be CW for inward walls & Eberly bridging
            }
            Some(ring)
        })
        .collect();

    if !clean_holes.is_empty() {
        let mut mesh = RawMesh::default();
        let (min_x, max_x, min_y, max_y) = poly.iter().fold(
            (
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ),
            |acc, p| {
                (
                    acc.0.min(p[0]),
                    acc.1.max(p[0]),
                    acc.2.min(p[1]),
                    acc.3.max(p[1]),
                )
            },
        );
        let span_x = (max_x - min_x).max(1e-4);
        let span_y = (max_y - min_y).max(1e-4);

        emit_extruded_wall(&mut mesh, &poly, half_d, bev);
        for hole in &clean_holes {
            emit_extruded_wall(&mut mesh, hole, half_d, 0.0);
        }
        let merged = merge_polygon_with_holes(poly, &mut clean_holes);
        let cap_tris = ear_clip_polygon_2d(&merged);

        let f_base = mesh.vertices.len() as u32;
        let front_n = Vec3::new(0.0, 0.0, 1.0);
        for p in &merged {
            mesh.push_vert(
                Vec3::new(p[0], p[1], half_d),
                front_n,
                Vec2::new((p[0] - min_x) / span_x, (p[1] - min_y) / span_y),
            );
        }
        for &[a, b, c] in &cap_tris {
            mesh.push_tri(f_base + a as u32, f_base + b as u32, f_base + c as u32);
        }

        let b_base = mesh.vertices.len() as u32;
        let back_n = Vec3::new(0.0, 0.0, -1.0);
        for p in &merged {
            mesh.push_vert(
                Vec3::new(p[0], p[1], -half_d),
                back_n,
                Vec2::new(1.0 - (p[0] - min_x) / span_x, (p[1] - min_y) / span_y),
            );
        }
        for &[a, b, c] in &cap_tris {
            mesh.push_tri(b_base + a as u32, b_base + c as u32, b_base + b as u32);
        }
        return mesh;
    }

    let cap_tris = ear_clip_polygon_2d(&poly);
    let mut mesh = RawMesh::default();

    let (min_x, max_x, min_y, max_y) = poly.iter().fold(
        (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY),
        |acc, p| (acc.0.min(p[0]), acc.1.max(p[0]), acc.2.min(p[1]), acc.3.max(p[1])),
    );
    let span_x = (max_x - min_x).max(1e-4);
    let span_y = (max_y - min_y).max(1e-4);
    let cx = 0.5 * (min_x + max_x);
    let cy = 0.5 * (min_y + max_y);

    let inset_scale = if bev > 1e-4 {
        (1.0 - (bev / span_x.min(span_y).max(0.1)).clamp(0.0, 0.25)).max(0.5)
    } else {
        1.0
    };
    let cap_poly: Vec<[f32; 2]> = poly
        .iter()
        .map(|p| [cx + (p[0] - cx) * inset_scale, cy + (p[1] - cy) * inset_scale])
        .collect();

    let f_base = mesh.vertices.len() as u32;
    let front_n = Vec3::new(0.0, 0.0, 1.0);
    for p in &cap_poly {
        mesh.push_vert(
            Vec3::new(p[0], p[1], half_d),
            front_n,
            Vec2::new((p[0] - min_x) / span_x, (p[1] - min_y) / span_y),
        );
    }
    for [a, b, c] in &cap_tris {
        mesh.push_tri(f_base + *a as u32, f_base + *b as u32, f_base + *c as u32);
    }

    let b_base = mesh.vertices.len() as u32;
    let back_n = Vec3::new(0.0, 0.0, -1.0);
    for p in &cap_poly {
        mesh.push_vert(
            Vec3::new(p[0], p[1], -half_d),
            back_n,
            Vec2::new(1.0 - (p[0] - min_x) / span_x, (p[1] - min_y) / span_y),
        );
    }
    for [a, b, c] in &cap_tris {
        mesh.push_tri(b_base + *a as u32, b_base + *c as u32, b_base + *b as u32);
    }

    let rings: Vec<(f32, &[[f32; 2]])> = if bev > 1e-4 {
        vec![
            (-half_d, &cap_poly),
            (-half_d + bev, &poly),
            (half_d - bev, &poly),
            (half_d, &cap_poly),
        ]
    } else {
        vec![(-half_d, &poly), (half_d, &poly)]
    };

    let n = poly.len();
    for seg_r in 0..(rings.len() - 1) {
        let (z0, ring0) = rings[seg_r];
        let (z1, ring1) = rings[seg_r + 1];
        for i in 0..n {
            let j = (i + 1) % n;
            let p00 = Vec3::new(ring0[i][0], ring0[i][1], z0);
            let p10 = Vec3::new(ring0[j][0], ring0[j][1], z0);
            let p11 = Vec3::new(ring1[j][0], ring1[j][1], z1);
            let p01 = Vec3::new(ring1[i][0], ring1[i][1], z1);
            let face_n = p10.sub(p00).cross(p01.sub(p00)).normalize();
            let u0 = i as f32 / n as f32;
            let u1 = (i + 1) as f32 / n as f32;
            let v0 = seg_r as f32 / (rings.len() - 1) as f32;
            let v1 = (seg_r + 1) as f32 / (rings.len() - 1) as f32;
            let v00 = mesh.push_vert(p00, face_n, Vec2::new(u0, v0));
            let v10 = mesh.push_vert(p10, face_n, Vec2::new(u1, v0));
            let v11 = mesh.push_vert(p11, face_n, Vec2::new(u1, v1));
            let v01 = mesh.push_vert(p01, face_n, Vec2::new(u0, v1));
            mesh.push_quad(v00, v10, v11, v01);
        }
    }
    mesh
}

fn build_gear_mesh(teeth: u16, module: f32, thickness: f32, bore_radius: f32) -> RawMesh {
    let z = usize::from(teeth.clamp(6, 48));
    let m = module.clamp(0.02, 2.0);
    let pitch_r = 0.5 * m * (z as f32);
    let outer_r = pitch_r + m;
    let root_r = (pitch_r - 1.2 * m).max(m * 0.6);
    let bore_r = bore_radius.clamp(0.0, root_r * 0.72);
    let half_t = thickness.abs().max(0.04) * 0.5;

    let mut outer_pts = Vec::with_capacity(z * 4);
    let pitch_angle = TAU / (z as f32);
    for t in 0..z {
        let base_a = (t as f32) * pitch_angle;
        for &(frac, r) in &[
            (0.0, root_r),
            (0.18, outer_r),
            (0.44, outer_r),
            (0.62, root_r),
        ] {
            let a = base_a + pitch_angle * frac;
            outer_pts.push([r * a.cos(), r * a.sin()]);
        }
    }

    if bore_r <= 1e-4 {
        return build_extrude2d_mesh(&outer_pts, &[], None, thickness, (thickness * 0.08).min(m * 0.2));
    }

    let n = outer_pts.len();
    let inner_pts: Vec<[f32; 2]> = (0..n)
        .map(|i| {
            let a = (i as f32 / n as f32) * TAU;
            [bore_r * a.cos(), bore_r * a.sin()]
        })
        .collect();

    let mut mesh = RawMesh::default();
    let front_n = Vec3::new(0.0, 0.0, 1.0);
    let back_n = Vec3::new(0.0, 0.0, -1.0);
    for i in 0..n {
        let j = (i + 1) % n;
        let (oi, oj, ii, ij) = (outer_pts[i], outer_pts[j], inner_pts[i], inner_pts[j]);

        let f0 = mesh.push_vert(Vec3::new(ii[0], ii[1], half_t), front_n, Vec2::new(0.0, 0.0));
        let f1 = mesh.push_vert(Vec3::new(oi[0], oi[1], half_t), front_n, Vec2::new(1.0, 0.0));
        let f2 = mesh.push_vert(Vec3::new(oj[0], oj[1], half_t), front_n, Vec2::new(1.0, 1.0));
        let f3 = mesh.push_vert(Vec3::new(ij[0], ij[1], half_t), front_n, Vec2::new(0.0, 1.0));
        mesh.push_quad(f0, f1, f2, f3);

        let b0 = mesh.push_vert(Vec3::new(ii[0], ii[1], -half_t), back_n, Vec2::new(0.0, 0.0));
        let b1 = mesh.push_vert(Vec3::new(ij[0], ij[1], -half_t), back_n, Vec2::new(0.0, 1.0));
        let b2 = mesh.push_vert(Vec3::new(oj[0], oj[1], -half_t), back_n, Vec2::new(1.0, 1.0));
        let b3 = mesh.push_vert(Vec3::new(oi[0], oi[1], -half_t), back_n, Vec2::new(1.0, 0.0));
        mesh.push_quad(b0, b1, b2, b3);

        let po0 = Vec3::new(oi[0], oi[1], -half_t);
        let po1 = Vec3::new(oj[0], oj[1], -half_t);
        let po2 = Vec3::new(oj[0], oj[1], half_t);
        let po3 = Vec3::new(oi[0], oi[1], half_t);
        let on = po1.sub(po0).cross(po3.sub(po0)).normalize();
        let o0 = mesh.push_vert(po0, on, Vec2::new(0.0, 0.0));
        let o1 = mesh.push_vert(po1, on, Vec2::new(1.0, 0.0));
        let o2 = mesh.push_vert(po2, on, Vec2::new(1.0, 1.0));
        let o3 = mesh.push_vert(po3, on, Vec2::new(0.0, 1.0));
        mesh.push_quad(o0, o1, o2, o3);

        let pi0 = Vec3::new(ii[0], ii[1], half_t);
        let pi1 = Vec3::new(ij[0], ij[1], half_t);
        let pi2 = Vec3::new(ij[0], ij[1], -half_t);
        let pi3 = Vec3::new(ii[0], ii[1], -half_t);
        let inn = pi1.sub(pi0).cross(pi3.sub(pi0)).normalize();
        let in0 = mesh.push_vert(pi0, inn, Vec2::new(0.0, 0.0));
        let in1 = mesh.push_vert(pi1, inn, Vec2::new(1.0, 0.0));
        let in2 = mesh.push_vert(pi2, inn, Vec2::new(1.0, 1.0));
        let in3 = mesh.push_vert(pi3, inn, Vec2::new(0.0, 1.0));
        mesh.push_quad(in0, in1, in2, in3);
    }
    mesh
}

// ============================================================================
// Studio Material Showcase Primitives: MaterialBall, RoundedCube, ClothDrape
// (All watertight, positive outward winding, non-overlapping bake-ready UVs!)
// ============================================================================

fn smoothstep_f32(from: f32, to: f32, value: f32) -> f32 {
    let t = ((value - from) / (to - from).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Builds a studio Material / Shader Ball: smooth UV sphere seated on a beveled chamfered
/// collar pedestal, packed cleanly into non-overlapping `[0, 1]^2` UV islands!
pub fn build_material_ball_mesh(radius: f32, segments: u16) -> RawMesh {
    let r = radius.clamp(0.1, 20.0);
    let segs = (segments as usize).clamp(16, 96);
    let rings = (segs / 2).clamp(10, 48);
    let mut mesh = RawMesh::default();

    // 1. Upper material sphere centered at y = 1.32 * r, mapped to UV box [0.02..0.98] x [0.02..0.58]
    let ball_cy = 1.32 * r;
    let ball_base = mesh.vertices.len() as u32;
    for i in 0..=rings {
        let v_t = i as f32 / rings as f32;
        let theta = v_t * PI;
        let st = theta.sin();
        let ct = theta.cos();
        for j in 0..=segs {
            let u_t = j as f32 / segs as f32;
            let phi = u_t * TAU;
            let n = Vec3::new(st * phi.cos(), ct, -st * phi.sin()).normalize();
            let p = Vec3::new(n.x * r, ball_cy + n.y * r, n.z * r);
            mesh.push_vert(p, n, Vec2::new(0.02 + u_t * 0.96, 0.02 + v_t * 0.56));
        }
    }
    let stride = (segs + 1) as u32;
    for i in 0..rings as u32 {
        for j in 0..segs as u32 {
            let a = ball_base + i * stride + j;
            let b = a + 1;
            let c = a + stride + 1;
            let d = a + stride;
            // Winding (a, d, c, b) produces outward +N normals for (theta down, phi around +Y)
            mesh.push_quad(a, d, c, b);
        }
    }

    // 2. Beveled pedestal base (revolved profile + top/bottom caps) in UV box [0.02..0.98] x [0.62..0.98]
    let pr = 1.05 * r;
    let top = 0.34 * r;
    let bot = 0.0_f32;
    let bev = 0.07 * r;
    let mut profile: Vec<(f32, f32)> = Vec::with_capacity(24);
    profile.push((0.0, top + 0.06 * r));
    profile.push((0.62 * r, top + 0.06 * r));
    for k in 1..=5 {
        let a = (k as f32 / 5.0) * (PI * 0.5);
        profile.push((0.62 * r + 0.06 * r * a.sin(), top + 0.06 * r * a.cos()));
    }
    profile.push((pr - bev, top));
    for k in 1..=5 {
        let a = (k as f32 / 5.0) * (PI * 0.5);
        profile.push((pr - bev + bev * a.sin(), top - bev + bev * a.cos()));
    }
    profile.push((pr, bot + bev));
    for k in 1..=5 {
        let a = (k as f32 / 5.0) * (PI * 0.5);
        profile.push((pr - bev + bev * a.cos(), bot + bev - bev * a.sin()));
    }
    profile.push((0.0, bot));

    // Arc-length parameterization along pedestal profile
    let mut arc = vec![0.0_f32; profile.len()];
    for k in 1..profile.len() {
        let dr = profile[k].0 - profile[k - 1].0;
        let dy = profile[k].1 - profile[k - 1].1;
        arc[k] = arc[k - 1] + dr.hypot(dy);
    }
    let total_arc = arc.last().copied().unwrap_or(1.0).max(1e-5);

    let ped_base = mesh.vertices.len() as u32;
    for (pi_idx, &(rad, y)) in profile.iter().enumerate() {
        // Compute profile tangent `(dr, dy)` -> outward normal `(dy, -dr)`
        let (r0, y0) = profile[pi_idx.saturating_sub(1)];
        let (r1, y1) = profile[(pi_idx + 1).min(profile.len() - 1)];
        let dr = r1 - r0;
        let dy = y1 - y0;
        let (nr_raw, ny_raw) = if pi_idx == 0 {
            (0.0, 1.0)
        } else if pi_idx + 1 == profile.len() {
            (0.0, -1.0)
        } else {
            (-dy, dr)
        };
        let nlen = nr_raw.hypot(ny_raw).max(1e-6);
        let nr = nr_raw / nlen;
        let ny = ny_raw / nlen;
        let v_uv = 0.62 + (arc[pi_idx] / total_arc) * 0.36;

        for j in 0..=segs {
            let u_t = j as f32 / segs as f32;
            let phi = u_t * TAU;
            let cp = phi.cos();
            let sp = -phi.sin();
            let pos = Vec3::new(rad * cp, y, rad * sp);
            let nrm = Vec3::new(nr * cp, ny, nr * sp).normalize();
            mesh.push_vert(pos, nrm, Vec2::new(0.02 + u_t * 0.96, v_uv));
        }
    }
    for i in 0..(profile.len() - 1) as u32 {
        for j in 0..segs as u32 {
            let a = ped_base + i * stride + j;
            let b = a + 1;
            let c = a + stride + 1;
            let d = a + stride;
            mesh.push_quad(a, d, c, b);
        }
    }

    mesh
}

/// Builds a watertight SDF-projected Rounded Cube with analytical outward normals and a clean
/// non-overlapping 3×2 UV atlas (bake-ready & 3D-paint-ready!).
pub fn build_rounded_cube_mesh(size: [f32; 3], radius: f32, segments: u16) -> RawMesh {
    let half = Vec3::new(
        size[0].abs().max(0.05) * 0.5,
        size[1].abs().max(0.05) * 0.5,
        size[2].abs().max(0.05) * 0.5,
    );
    let min_h = half.x.min(half.y).min(half.z);
    let bevel = radius.clamp(0.0, min_h * 0.92);
    let sub = (segments as usize).clamp(2, 24);
    let inner = Vec3::new(half.x - bevel, half.y - bevel, half.z - bevel);

    // Build 1D sample distribution along `[-half_axis, +half_axis]` concentrating vertices on bevels
    let axis_samples = |h_ax: f32| -> Vec<f32> {
        if bevel <= 1e-5 {
            return vec![-h_ax, h_ax];
        }
        let flat_h = (h_ax - bevel).max(0.0);
        let mut pts = Vec::with_capacity(sub * 2 + 3);
        for k in 0..=sub {
            let t = k as f32 / sub as f32;
            pts.push(-h_ax + t * bevel);
        }
        if flat_h > 1e-4 {
            pts.push(0.0);
        }
        for k in 0..=sub {
            let t = k as f32 / sub as f32;
            let x = flat_h + t * bevel;
            if pts.last().is_none_or(|&prev| (x - prev).abs() > 1e-5) {
                pts.push(x);
            }
        }
        pts
    };

    // 6 cube faces: (outward normal, right +U, up +V) arranged so `right × up = outward normal`!
    let faces = [
        (Vec3::new(0.0, 0.0, 1.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)),
        (Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -1.0), Vec3::new(0.0, 1.0, 0.0)),
        (Vec3::new(0.0, 0.0, -1.0), Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.0, 1.0, 0.0)),
        (Vec3::new(-1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0), Vec3::new(0.0, 1.0, 0.0)),
        (Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -1.0)),
        (Vec3::new(0.0, -1.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 0.0, 1.0)),
    ];

    let mut mesh = RawMesh::default();
    let pad = 0.015_f32;
    let tile_w = (1.0 - 4.0 * pad) / 3.0;
    let tile_h = (1.0 - 3.0 * pad) / 2.0;

    for (fi, (n, u_ax, v_ax)) in faces.iter().enumerate() {
        let col = (fi % 3) as f32;
        let row = (fi / 3) as f32;
        let uv_ox = pad + col * (tile_w + pad);
        let uv_oy = pad + row * (tile_h + pad);

        let hu = (u_ax.x * half.x + u_ax.y * half.y + u_ax.z * half.z).abs();
        let hv = (v_ax.x * half.x + v_ax.y * half.y + v_ax.z * half.z).abs();
        let hd = (n.x * half.x + n.y * half.y + n.z * half.z).abs();
        let us = axis_samples(hu);
        let vs = axis_samples(hv);
        let cols = us.len() - 1;
        let rows = vs.len() - 1;

        let base = mesh.vertices.len() as u32;
        for &ov in &vs {
            let tv = ((ov / hv.max(1e-5)) * 0.5 + 0.5).clamp(0.0, 1.0);
            for &ou in &us {
                let tu = ((ou / hu.max(1e-5)) * 0.5 + 0.5).clamp(0.0, 1.0);
                let pt = n.scale(hd).add(u_ax.scale(ou)).add(v_ax.scale(ov));
                let clamped = Vec3::new(
                    pt.x.clamp(-inner.x, inner.x),
                    pt.y.clamp(-inner.y, inner.y),
                    pt.z.clamp(-inner.z, inner.z),
                );
                let diff = pt.sub(clamped);
                let (pos, nrm) = if bevel > 1e-5 && diff.len_sq() > 1e-10 {
                    let dir = diff.normalize();
                    (clamped.add(dir.scale(bevel)), dir)
                } else {
                    (pt, *n)
                };
                mesh.push_vert(pos, nrm, Vec2::new(uv_ox + tu * tile_w, uv_oy + tv * tile_h));
            }
        }
        let stride = (cols + 1) as u32;
        for r in 0..rows as u32 {
            for c in 0..cols as u32 {
                let a = base + r * stride + c;
                let b = a + 1;
                let c_v = a + stride + 1;
                let d = a + stride;
                // Because `u_ax × v_ax = +n`, (a, b, c_v, d) has exact outward CCW winding!
                mesh.push_quad(a, b, c_v, d);
            }
        }
    }

    mesh
}

/// Builds a watertight sculpted dome-draped Cloth swatch with radial hanging folds, smooth
/// normals, thickened underside shell, and non-overlapping top/bottom bake-ready UVs.
pub fn build_cloth_drape_mesh(width: f32, depth: f32, subdivisions: u16, folds: u8) -> RawMesh {
    let hw = width.abs().max(0.2) * 0.5;
    let hd = depth.abs().max(0.2) * 0.5;
    let sub = (subdivisions as usize).clamp(8, 96);
    let fold_count = f32::from(folds.clamp(3, 18));
    let thickness = (hw.min(hd) * 0.045).clamp(0.01, 0.08);
    let stride = sub + 1;

    // 1. Evaluate draped top sheet positions & analytical smooth normals
    let mut top_pos = Vec::with_capacity(stride * stride);
    for row in 0..=sub {
        let v = row as f32 / sub as f32;
        let z = v * 2.0 - 1.0;
        for col in 0..=sub {
            let u = col as f32 / sub as f32;
            let x = u * 2.0 - 1.0;
            let reach = x.hypot(z);
            let hang = smoothstep_f32(0.25, 1.3, reach);
            let fold = (z.atan2(x) * fold_count).sin() * hang;
            let gather = 1.0 - 0.28 * hang + 0.07 * fold;
            let drop = 0.48 - 0.92 * hang.powf(1.4) + 0.05 * fold * hang;
            top_pos.push(Vec3::new(x * gather * hw, drop * hw.min(hd), z * gather * hd));
        }
    }

    let mut top_nrm = vec![Vec3::UP; stride * stride];
    for r in 0..=sub {
        for c in 0..=sub {
            let c0 = c.saturating_sub(1);
            let c1 = (c + 1).min(sub);
            let r0 = r.saturating_sub(1);
            let r1 = (r + 1).min(sub);
            let dx = top_pos[r * stride + c1].sub(top_pos[r * stride + c0]);
            let dz = top_pos[r1 * stride + c].sub(top_pos[r0 * stride + c]);
            // `dz × dx` points +Y upward for +X right, +Z forward
            let n = dz.cross(dx);
            top_nrm[r * stride + c] = if n.len_sq() > 1e-10 { n.normalize() } else { Vec3::UP };
        }
    }

    let mut mesh = RawMesh::default();
    // Top surface mapped into UV [0.02..0.98] x [0.02..0.48]
    for r in 0..=sub {
        let v = r as f32 / sub as f32;
        for c in 0..=sub {
            let u = c as f32 / sub as f32;
            let i = r * stride + c;
            mesh.push_vert(
                top_pos[i],
                top_nrm[i],
                Vec2::new(0.02 + u * 0.96, 0.02 + v * 0.46),
            );
        }
    }
    let bot_base = mesh.vertices.len() as u32;
    // Bottom surface offset inward by `-normal * thickness`, UV [0.02..0.98] x [0.52..0.98]
    for r in 0..=sub {
        let v = r as f32 / sub as f32;
        for c in 0..=sub {
            let u = c as f32 / sub as f32;
            let i = r * stride + c;
            let p_bot = top_pos[i].sub(top_nrm[i].scale(thickness));
            mesh.push_vert(
                p_bot,
                top_nrm[i].scale(-1.0),
                Vec2::new(0.02 + u * 0.96, 0.52 + v * 0.46),
            );
        }
    }

    let st_u32 = stride as u32;
    for r in 0..sub as u32 {
        for c in 0..sub as u32 {
            let a = r * st_u32 + c;
            let b = a + 1;
            let c_v = a + st_u32 + 1;
            let d = a + st_u32;
            // Top surface (+Y outward): (a, d, c_v, b)
            mesh.push_quad(a, d, c_v, b);
            // Bottom surface (-Y outward): reversed winding
            let ba = bot_base + a;
            let bb = bot_base + b;
            let bc = bot_base + c_v;
            let bd = bot_base + d;
            mesh.push_quad(ba, bb, bc, bd);
        }
    }

    // Stitch all 4 outer hem borders watertightly so the cloth is a valid closed solid!
    let mut stitch_edge = |pairs: &[(u32, u32)]| {
        for &(t0, t1) in pairs {
            let b0 = bot_base + t0;
            let b1 = bot_base + t1;
            mesh.push_quad(t0, t1, b1, b0);
        }
    };
    let s = sub as u32;
    let north: Vec<(u32, u32)> = (0..s).map(|c| (c, c + 1)).collect();
    let east: Vec<(u32, u32)> = (0..s).map(|r| (r * st_u32 + s, (r + 1) * st_u32 + s)).collect();
    let south: Vec<(u32, u32)> = (0..s).rev().map(|c| (s * st_u32 + c + 1, s * st_u32 + c)).collect();
    let west: Vec<(u32, u32)> = (0..s).rev().map(|r| ((r + 1) * st_u32, r * st_u32)).collect();
    stitch_edge(&north);
    stitch_edge(&east);
    stitch_edge(&south);
    stitch_edge(&west);

    mesh
}
