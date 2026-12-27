//! Native Pure-Rust 3D Asset Exporters & Importers:
//! - glTF 2.0 Binary (`.glb`) export (with `KHR_materials_clearcoat`, `KHR_materials_transmission`,
//!   `KHR_materials_ior`, `KHR_materials_sheen`, `KHR_materials_iridescence`) AND `.glb` import
//! - Wavefront `.obj` export AND zero-regex `.obj` import
//! - Binary `.stl` export AND binary/ASCII `.stl` import

use super::constants::MAX_3D_TRIANGLES;
use super::geometry::{RawMesh, Vertex3D};
use super::math::{Vec2, Vec3};
use super::{FlattenedScene3D, Scene3DStats};
use crate::error::{ZStudioError, ZStudioResult};
use serde_json::{Value, json};
use std::fmt::Write as _;

// ============================================================================
// Exporters (.glb, .obj, .stl)
// ============================================================================

/// Exports a flattened 3D scene to valid glTF 2.0 Binary (`.glb`) with PBR physical extensions.
pub fn write_scene_to_glb(flattened: &FlattenedScene3D) -> ZStudioResult<(Vec<u8>, Scene3DStats)> {
    let mut bin = Vec::<u8>::new();
    let mut buffer_views = Vec::<Value>::new();
    let mut accessors = Vec::<Value>::new();
    let mut materials = Vec::<Value>::new();
    let mut meshes = Vec::<Value>::new();
    let mut nodes = Vec::<Value>::new();
    let mut scene_nodes = Vec::<usize>::new();
    let mut used_extensions = Vec::<&'static str>::new();
    let mut register_ext = |ext: &'static str| {
        if !used_extensions.contains(&ext) {
            used_extensions.push(ext);
        }
    };

    for (mi, mesh) in flattened.meshes.iter().enumerate() {
        if mesh.vertices.is_empty() || mesh.indices.is_empty() {
            continue;
        }
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let pos_off = bin.len();
        let mut pmin = [f32::INFINITY; 3];
        let mut pmax = [f32::NEG_INFINITY; 3];
        for v in &mesh.vertices {
            let p = v.pos.to_array();
            for k in 0..3 {
                pmin[k] = pmin[k].min(p[k]);
                pmax[k] = pmax[k].max(p[k]);
                bin.extend_from_slice(&p[k].to_le_bytes());
            }
        }
        let pos_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": pos_off,
            "byteLength": bin.len() - pos_off,
            "target": 34962
        }));
        let pos_acc = accessors.len();
        accessors.push(json!({
            "bufferView": pos_bv,
            "componentType": 5126,
            "count": mesh.vertices.len(),
            "type": "VEC3",
            "min": pmin,
            "max": pmax
        }));

        let norm_off = bin.len();
        for v in &mesh.vertices {
            for k in v.normal.to_array() {
                bin.extend_from_slice(&k.to_le_bytes());
            }
        }
        let norm_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": norm_off,
            "byteLength": bin.len() - norm_off,
            "target": 34962
        }));
        let norm_acc = accessors.len();
        accessors.push(json!({
            "bufferView": norm_bv,
            "componentType": 5126,
            "count": mesh.vertices.len(),
            "type": "VEC3"
        }));

        let uv_off = bin.len();
        for v in &mesh.vertices {
            bin.extend_from_slice(&v.uv.x.to_le_bytes());
            bin.extend_from_slice(&v.uv.y.to_le_bytes());
        }
        let uv_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": uv_off,
            "byteLength": bin.len() - uv_off,
            "target": 34962
        }));
        let uv_acc = accessors.len();
        accessors.push(json!({
            "bufferView": uv_bv,
            "componentType": 5126,
            "count": mesh.vertices.len(),
            "type": "VEC2"
        }));

        let idx_off = bin.len();
        for &[a, b, c] in &mesh.indices {
            bin.extend_from_slice(&a.to_le_bytes());
            bin.extend_from_slice(&b.to_le_bytes());
            bin.extend_from_slice(&c.to_le_bytes());
        }
        let idx_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": idx_off,
            "byteLength": bin.len() - idx_off,
            "target": 34963
        }));
        let idx_acc = accessors.len();
        accessors.push(json!({
            "bufferView": idx_bv,
            "componentType": 5125,
            "count": mesh.indices.len() * 3,
            "type": "SCALAR"
        }));

        let mat_idx = materials.len();
        let m = &mesh.material;
        let bc = m.base_color.clamp01();
        let em = m.emissive.clamp01();
        let mut mat_json = json!({
            "name": format!("mat_{mi}"),
            "pbrMetallicRoughness": {
                "baseColorFactor": [bc.x, bc.y, bc.z, m.opacity],
                "metallicFactor": m.metallic,
                "roughnessFactor": m.roughness
            },
            "doubleSided": m.double_sided
        });
        if m.opacity < 0.99 {
            mat_json["alphaMode"] = json!("BLEND");
        }
        if em.len_sq() > 1e-6 {
            mat_json["emissiveFactor"] = json!([em.x, em.y, em.z]);
        }

        // Standard glTF 2.0 Physical Material Extensions (Blender / Three.js / Filament interoperable)
        let mut mat_exts = serde_json::Map::new();
        if m.clearcoat > 0.01 {
            register_ext("KHR_materials_clearcoat");
            mat_exts.insert(
                "KHR_materials_clearcoat".into(),
                json!({ "clearcoatFactor": m.clearcoat, "clearcoatRoughnessFactor": 0.08 }),
            );
        }
        if m.transmission > 0.01 {
            register_ext("KHR_materials_transmission");
            register_ext("KHR_materials_ior");
            mat_exts.insert(
                "KHR_materials_transmission".into(),
                json!({ "transmissionFactor": m.transmission }),
            );
            mat_exts.insert("KHR_materials_ior".into(), json!({ "ior": m.ior }));
        }
        if m.sheen > 0.01 {
            register_ext("KHR_materials_sheen");
            let sc = m.sheen_color.clamp01();
            mat_exts.insert(
                "KHR_materials_sheen".into(),
                json!({
                    "sheenColorFactor": [sc.x * m.sheen, sc.y * m.sheen, sc.z * m.sheen],
                    "sheenRoughnessFactor": m.sheen_roughness
                }),
            );
        }
        if m.iridescence > 0.01 {
            register_ext("KHR_materials_iridescence");
            mat_exts.insert(
                "KHR_materials_iridescence".into(),
                json!({
                    "iridescenceFactor": m.iridescence,
                    "iridescenceIor": m.iridescence_ior,
                    "iridescenceThicknessMaximum": m.iridescence_thickness_nm
                }),
            );
        }
        if !mat_exts.is_empty() {
            mat_json["extensions"] = Value::Object(mat_exts);
        }
        materials.push(mat_json);

        let mesh_idx = meshes.len();
        meshes.push(json!({
            "name": mesh.name,
            "primitives": [{
                "attributes": {
                    "POSITION": pos_acc,
                    "NORMAL": norm_acc,
                    "TEXCOORD_0": uv_acc
                },
                "indices": idx_acc,
                "material": mat_idx
            }]
        }));
        let node_idx = nodes.len();
        nodes.push(json!({ "name": mesh.name, "mesh": mesh_idx }));
        scene_nodes.push(node_idx);
    }

    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }

    let mut gltf_json = json!({
        "asset": {
            "version": "2.0",
            "generator": "Zenko ZStudio 3D Engine"
        },
        "scene": 0,
        "scenes": [{ "nodes": scene_nodes }],
        "nodes": nodes,
        "meshes": meshes,
        "materials": materials,
        "accessors": accessors,
        "bufferViews": buffer_views,
        "buffers": [{ "byteLength": bin.len() }]
    });
    if !used_extensions.is_empty() {
        gltf_json["extensionsUsed"] = json!(used_extensions);
    }

    let mut json_bytes = serde_json::to_vec(&gltf_json)
        .map_err(|e| ZStudioError::encode(format!("glTF JSON serialization failed: {e}")))?;
    while !json_bytes.len().is_multiple_of(4) {
        json_bytes.push(b' ');
    }

    let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(&0x4654_6C67_u32.to_le_bytes()); // "glTF"
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x4E4F_534A_u32.to_le_bytes()); // "JSON"
    glb.extend_from_slice(&json_bytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(&0x004E_4942_u32.to_le_bytes()); // "BIN\0"
    glb.extend_from_slice(&bin);

    Ok((glb, flattened.stats()))
}

pub fn write_scene_to_obj(flattened: &FlattenedScene3D) -> (String, Scene3DStats) {
    let mut out = String::from("# Zenko ZStudio 3D Engine (.obj)\n");
    let mut v_offset = 1u32;

    for mesh in &flattened.meshes {
        let _ = writeln!(out, "o {}", mesh.name);
        for v in &mesh.vertices {
            let _ = writeln!(out, "v {:.6} {:.6} {:.6}", v.pos.x, v.pos.y, v.pos.z);
        }
        for v in &mesh.vertices {
            let _ = writeln!(out, "vt {:.6} {:.6}", v.uv.x, v.uv.y);
        }
        for v in &mesh.vertices {
            let _ = writeln!(out, "vn {:.6} {:.6} {:.6}", v.normal.x, v.normal.y, v.normal.z);
        }
        for &[a, b, c] in &mesh.indices {
            let ia = v_offset + a;
            let ib = v_offset + b;
            let ic = v_offset + c;
            let _ = writeln!(out, "f {ia}/{ia}/{ia} {ib}/{ib}/{ib} {ic}/{ic}/{ic}");
        }
        v_offset += mesh.vertices.len() as u32;
    }

    (out, flattened.stats())
}

pub fn write_scene_to_stl(flattened: &FlattenedScene3D) -> (Vec<u8>, Scene3DStats) {
    let mut out = Vec::with_capacity(84 + flattened.total_triangles * 50);
    let mut header = [0u8; 80];
    let banner = b"Zenko ZStudio 3D Binary STL";
    header[..banner.len()].copy_from_slice(banner);
    out.extend_from_slice(&header);
    out.extend_from_slice(&(flattened.total_triangles as u32).to_le_bytes());

    for mesh in &flattened.meshes {
        for &[i0, i1, i2] in &mesh.indices {
            let a = mesh.vertices[i0 as usize].pos;
            let b = mesh.vertices[i1 as usize].pos;
            let c = mesh.vertices[i2 as usize].pos;
            let n = b.sub(a).cross(c.sub(a)).normalize();
            for vec in [n, a, b, c] {
                for comp in vec.to_array() {
                    out.extend_from_slice(&comp.to_le_bytes());
                }
            }
            out.extend_from_slice(&0u16.to_le_bytes());
        }
    }

    (out, flattened.stats())
}

// ============================================================================
// Native Pure-Rust Importers (.glb, .obj, .stl)
// ============================================================================

fn read_u32_le(bytes: &[u8], off: usize) -> Option<u32> {
    let sl: [u8; 4] = bytes.get(off..off + 4)?.try_into().ok()?;
    Some(u32::from_le_bytes(sl))
}

fn read_u16_le(bytes: &[u8], off: usize) -> Option<u16> {
    let sl: [u8; 2] = bytes.get(off..off + 2)?.try_into().ok()?;
    Some(u16::from_le_bytes(sl))
}

fn read_f32_le(bytes: &[u8], off: usize) -> Option<f32> {
    let sl: [u8; 4] = bytes.get(off..off + 4)?.try_into().ok()?;
    Some(f32::from_le_bytes(sl))
}

/// Imports a glTF 2.0 binary (`.glb`) buffer into a unified `RawMesh` (zero external crates).
pub fn import_glb_bytes(bytes: &[u8]) -> ZStudioResult<RawMesh> {
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return Err(ZStudioError::invalid_arg(
            "invalid GLB header (expected `glTF` magic)",
            "Pass a valid glTF 2.0 `.glb` binary buffer.",
        ));
    }
    let mut cursor = 12usize;
    let mut json_slice: Option<&[u8]> = None;
    let mut bin_slice: Option<&[u8]> = None;

    while cursor + 8 <= bytes.len() {
        let chunk_len = read_u32_le(bytes, cursor).unwrap_or(0) as usize;
        let chunk_type = read_u32_le(bytes, cursor + 4).unwrap_or(0);
        let start = cursor + 8;
        let end = start.saturating_add(chunk_len).min(bytes.len());
        match chunk_type {
            0x4E4F_534A => json_slice = Some(&bytes[start..end]),
            0x004E_4942 => bin_slice = Some(&bytes[start..end]),
            _ => {}
        }
        cursor = end;
    }

    let j_bytes = json_slice.ok_or_else(|| {
        ZStudioError::invalid_arg("GLB missing JSON chunk", "Ensure the `.glb` is complete.")
    })?;
    let bin = bin_slice.unwrap_or(&[]);
    let root: Value = serde_json::from_slice(j_bytes).map_err(|e| {
        ZStudioError::invalid_arg(format!("GLB JSON parse failed: {e}"), "Check GLB file integrity.")
    })?;

    let accessors = root["accessors"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let buffer_views = root["bufferViews"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let meshes = root["meshes"].as_array().map(Vec::as_slice).unwrap_or(&[]);

    let read_accessor_span = |acc_idx: usize| -> Option<(usize, usize, usize, u32)> {
        let acc = accessors.get(acc_idx)?;
        let bv_idx = acc["bufferView"].as_u64()? as usize;
        let bv = buffer_views.get(bv_idx)?;
        let bv_off = bv["byteOffset"].as_u64().unwrap_or(0) as usize;
        let acc_off = acc["byteOffset"].as_u64().unwrap_or(0) as usize;
        let stride = bv["byteStride"].as_u64().unwrap_or(0) as usize;
        let count = acc["count"].as_u64()? as usize;
        let comp = acc["componentType"].as_u64()? as u32;
        Some((bv_off + acc_off, stride, count, comp))
    };

    let mut out = RawMesh::default();
    let mut any_normals = false;

    for m in meshes {
        let prims = m["primitives"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        for prim in prims {
            let Some(pos_idx) = prim["attributes"]["POSITION"].as_u64().map(|v| v as usize) else {
                continue;
            };
            let Some((pos_off, pos_stride_raw, v_count, _)) = read_accessor_span(pos_idx) else {
                continue;
            };
            let pos_stride = if pos_stride_raw > 0 { pos_stride_raw } else { 12 };

            let norm_info = prim["attributes"]["NORMAL"]
                .as_u64()
                .and_then(|i| read_accessor_span(i as usize));
            let uv_info = prim["attributes"]["TEXCOORD_0"]
                .as_u64()
                .and_then(|i| read_accessor_span(i as usize));

            let base_v = out.vertices.len() as u32;
            for vi in 0..v_count {
                let p_off = pos_off + vi * pos_stride;
                let (Some(px), Some(py), Some(pz)) = (
                    read_f32_le(bin, p_off),
                    read_f32_le(bin, p_off + 4),
                    read_f32_le(bin, p_off + 8),
                ) else {
                    break;
                };
                let nrm = if let Some((n_off, n_sr, _, _)) = norm_info {
                    any_normals = true;
                    let ns = if n_sr > 0 { n_sr } else { 12 };
                    let o = n_off + vi * ns;
                    Vec3::new(
                        read_f32_le(bin, o).unwrap_or(0.0),
                        read_f32_le(bin, o + 4).unwrap_or(1.0),
                        read_f32_le(bin, o + 8).unwrap_or(0.0),
                    )
                    .normalize()
                } else {
                    Vec3::UP
                };
                let uv = if let Some((u_off, u_sr, _, _)) = uv_info {
                    let us = if u_sr > 0 { u_sr } else { 8 };
                    let o = u_off + vi * us;
                    Vec2::new(
                        read_f32_le(bin, o).unwrap_or(0.0),
                        read_f32_le(bin, o + 4).unwrap_or(0.0),
                    )
                } else {
                    Vec2::new(0.0, 0.0)
                };
                out.vertices.push(Vertex3D {
                    pos: Vec3::new(px, py, pz),
                    normal: nrm,
                    uv,
                });
            }

            if let Some(idx_acc) = prim["indices"].as_u64().map(|v| v as usize)
                && let Some((i_off, _, i_count, comp)) = read_accessor_span(idx_acc)
            {
                let mut raw_idx = Vec::with_capacity(i_count);
                for k in 0..i_count {
                    let val = match comp {
                        5121 => bin.get(i_off + k).map(|&b| u32::from(b)),
                        5123 => read_u16_le(bin, i_off + k * 2).map(u32::from),
                        5125 => read_u32_le(bin, i_off + k * 4),
                        _ => None,
                    };
                    if let Some(iv) = val {
                        raw_idx.push(base_v + iv);
                    }
                }
                for tri in raw_idx.chunks_exact(3) {
                    if out.indices.len() >= MAX_3D_TRIANGLES {
                        break;
                    }
                    out.indices.push([tri[0], tri[1], tri[2]]);
                }
            } else {
                for k in (0..v_count).step_by(3) {
                    if k + 2 < v_count && out.indices.len() < MAX_3D_TRIANGLES {
                        out.indices
                            .push([base_v + k as u32, base_v + (k + 1) as u32, base_v + (k + 2) as u32]);
                    }
                }
            }
        }
    }

    if !any_normals {
        out.recompute_smooth_normals();
    }
    Ok(out)
}

/// Imports a Wavefront `.obj` ASCII string (zero regex, supports polygon fan triangulation).
pub fn import_obj_str(obj_text: &str) -> ZStudioResult<RawMesh> {
    let mut positions = Vec::<Vec3>::new();
    let mut normals = Vec::<Vec3>::new();
    let mut uvs = Vec::<Vec2>::new();
    let mut out = RawMesh::default();
    let mut any_normals = false;

    for raw_line in obj_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(tag) = parts.next() else {
            continue;
        };
        match tag {
            "v" => {
                let x = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let y = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let z = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                positions.push(Vec3::new(x, y, z));
            }
            "vn" => {
                let x = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let y = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(1.0);
                let z = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                normals.push(Vec3::new(x, y, z).normalize());
            }
            "vt" => {
                let u = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let v = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                uvs.push(Vec2::new(u, v));
            }
            "f" => {
                let mut face_verts = Vec::<u32>::new();
                for tok in parts {
                    let mut segs = tok.split('/');
                    let vi_raw = segs.next().and_then(|s| s.parse::<isize>().ok());
                    let ti_raw = segs.next().and_then(|s| s.parse::<isize>().ok());
                    let ni_raw = segs.next().and_then(|s| s.parse::<isize>().ok());
                    let Some(vi) = resolve_obj_index(vi_raw, positions.len()) else {
                        continue;
                    };
                    let uv = resolve_obj_index(ti_raw, uvs.len())
                        .map(|i| uvs[i])
                        .unwrap_or(Vec2::new(0.0, 0.0));
                    let nrm = if let Some(ni) = resolve_obj_index(ni_raw, normals.len()) {
                        any_normals = true;
                        normals[ni]
                    } else {
                        Vec3::UP
                    };
                    let idx = out.push_vert(positions[vi], nrm, uv);
                    face_verts.push(idx);
                }
                for k in 1..face_verts.len().saturating_sub(1) {
                    if out.indices.len() >= MAX_3D_TRIANGLES {
                        break;
                    }
                    out.push_tri(face_verts[0], face_verts[k], face_verts[k + 1]);
                }
            }
            _ => {}
        }
    }

    if !any_normals {
        out.recompute_smooth_normals();
    }
    Ok(out)
}

fn resolve_obj_index(raw: Option<isize>, len: usize) -> Option<usize> {
    let idx = raw?;
    if idx > 0 {
        let u = (idx - 1) as usize;
        (u < len).then_some(u)
    } else if idx < 0 {
        let back = (-idx) as usize;
        (back <= len).then(|| len - back)
    } else {
        None
    }
}

/// Imports a binary or ASCII `.stl` buffer into a `RawMesh`.
pub fn import_stl_bytes(bytes: &[u8]) -> ZStudioResult<RawMesh> {
    // Check binary STL exact byte count (`84 + 50 * tri_count`)
    if bytes.len() >= 84 {
        let tri_count = read_u32_le(bytes, 80).unwrap_or(0) as usize;
        let expected = 84usize.saturating_add(tri_count.saturating_mul(50));
        if tri_count > 0 && expected == bytes.len() {
            let capped = tri_count.min(MAX_3D_TRIANGLES);
            let mut mesh = RawMesh::default();
            for t in 0..capped {
                let base = 84 + t * 50;
                let read_v = |o: usize| -> Vec3 {
                    Vec3::new(
                        read_f32_le(bytes, o).unwrap_or(0.0),
                        read_f32_le(bytes, o + 4).unwrap_or(0.0),
                        read_f32_le(bytes, o + 8).unwrap_or(0.0),
                    )
                };
                let n = read_v(base);
                let a = read_v(base + 12);
                let b = read_v(base + 24);
                let c = read_v(base + 36);
                let fnrm = if n.len_sq() > 1e-6 {
                    n.normalize()
                } else {
                    b.sub(a).cross(c.sub(a)).normalize()
                };
                let i0 = mesh.push_vert(a, fnrm, Vec2::new(0.0, 0.0));
                let i1 = mesh.push_vert(b, fnrm, Vec2::new(1.0, 0.0));
                let i2 = mesh.push_vert(c, fnrm, Vec2::new(0.5, 1.0));
                mesh.push_tri(i0, i1, i2);
            }
            return Ok(mesh);
        }
    }

    // ASCII STL fallback
    let text = std::str::from_utf8(bytes).map_err(|_| {
        ZStudioError::invalid_arg("invalid STL payload", "Expected valid binary or ASCII `.stl`.")
    })?;
    let mut mesh = RawMesh::default();
    let mut cur = Vec::<Vec3>::with_capacity(3);
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("vertex ") {
            let mut p = rest.split_whitespace();
            let v = Vec3::new(
                p.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0),
                p.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0),
                p.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0),
            );
            cur.push(v);
            if cur.len() == 3 {
                let n = cur[1].sub(cur[0]).cross(cur[2].sub(cur[0])).normalize();
                let i0 = mesh.push_vert(cur[0], n, Vec2::new(0.0, 0.0));
                let i1 = mesh.push_vert(cur[1], n, Vec2::new(1.0, 0.0));
                let i2 = mesh.push_vert(cur[2], n, Vec2::new(0.5, 1.0));
                mesh.push_tri(i0, i1, i2);
                cur.clear();
                if mesh.indices.len() >= MAX_3D_TRIANGLES {
                    break;
                }
            }
        }
    }
    Ok(mesh)
}

/// Minimal zero-crate base64 decoder for embedded `Primitive3D::ImportMesh` payloads.
pub fn decode_base64_bytes(input: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in input.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    out
}
