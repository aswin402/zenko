//! Native Pure-Rust 3D Asset Exporters & Importers:
//! - glTF 2.0 Binary (`.glb`) export (with `KHR_materials_clearcoat`, `KHR_materials_transmission`,
//!   `KHR_materials_ior`, `KHR_materials_sheen`, `KHR_materials_iridescence`) AND `.glb` import
//! - Wavefront `.obj` export AND zero-regex `.obj` import
//! - Binary `.stl` export AND binary/ASCII `.stl` import

use super::constants::{
    DEFAULT_CLEARCOAT_ROUGHNESS, DEFAULT_IOR, DEFAULT_IRIDESCENCE_IOR,
    DEFAULT_IRIDESCENCE_THICKNESS_NM, DEFAULT_RIM_STRENGTH, DEFAULT_ROUGHNESS,
    DEFAULT_SPECULAR_INTENSITY, DEFAULT_TEX_SCALE, MAX_3D_ANIMATION_CLIPS, MAX_3D_BONES,
    MAX_3D_MORPH_TARGETS, MAX_3D_TRIANGLES,
};
use super::geometry::{RawMesh, Vertex3D};
use super::material_graph::bake_procedural_material_to_textures;
use super::math::{Mat4, Vec2, Vec3};
use super::pbr_extra::Texture2D;
use super::rigging::{
    AnimationClip3D, AnimationTargetProperty3D, AnimationTrack3D, Bone3D, KeyframeInterpolation3D,
    MorphTarget3D, Skeleton3D, SkinVertexInfluence, TrackKeyframe3D, compute_skeleton_bind_matrices,
};
use super::uv_unwrap::compute_mikktspace_tangents;
use super::{
    Easing3D, FlattenedScene3D, LoopMode3D, ProceduralTexture3D, ResolvedMaterial3D, Scene3DStats,
    UvTransform2D,
};
use crate::error::{ZStudioError, ZStudioResult};
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::sync::Arc;

// ============================================================================
// Exporters (.glb, .obj, .stl)
// ============================================================================

/// Typed glTF 2.0 animation channel target resolved safely inside `write_full_scene_to_glb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GlbTrackTarget {
    Mesh(usize),
    RigGroup(usize),
    SkeletonJoint {
        skeleton_index: usize,
        bone_index: usize,
    },
}

/// Per-node TRS & optional morph-weight animation track exported into glTF 2.0 `animations[]`.
#[derive(Debug, Clone)]
pub(crate) struct GlbNodeTrack {
    pub target: GlbTrackTarget,
    pub translations: Vec<[f32; 3]>,
    pub rotations: Vec<[f32; 4]>,
    pub scales: Vec<[f32; 3]>,
    pub emit_scale: bool,
    pub morph_weights: Vec<Vec<f32>>,
}

/// Hierarchical glTF 2.0 Empty pivot node emitted for `PartGroup3D` parent-child rigging.
#[derive(Debug, Clone)]
pub(crate) struct GlbExportRigGroup {
    pub name: String,
    pub parent_group: Option<usize>,
    pub member_mesh_indices: Vec<usize>,
    pub rest_trs: GlbNodeRestTrs,
}

/// Optional per-mesh morph targets and skinning attributes exported into glTF 2.0.
#[derive(Debug, Clone, Default)]
pub(crate) struct GlbMeshExtras {
    pub morph_targets: Vec<MorphTarget3D>,
    pub morph_weights: Vec<f32>,
    pub skin_influences: Vec<SkinVertexInfluence>,
    pub skin_index: Option<usize>,
}

/// Named animation clip exported into glTF 2.0 `animations[]`.
#[derive(Debug, Clone)]
pub(crate) struct GlbExportClip {
    pub name: String,
    pub sample_times: Vec<f32>,
    pub tracks: Vec<GlbNodeTrack>,
}

/// Optional initial node TRS override for animated glTF nodes whose mesh vertices are stored in
/// pivot-local space.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GlbNodeRestTrs {
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
}

/// Exports a complete glTF 2.0 Binary (`.glb`) with physical PBR extensions, skeletal `skins[]`
/// (`JOINTS_0`/`WEIGHTS_0` + `inverseBindMatrices`), morph `targets[]` + `weights`, and multiple
/// named `animations[]` clips.
pub(crate) fn write_full_scene_to_glb(
    flattened: &FlattenedScene3D,
    rest_trs: &[Option<GlbNodeRestTrs>],
    mesh_extras: &[GlbMeshExtras],
    rig_groups: &[GlbExportRigGroup],
    skeletons: &[Skeleton3D],
    clips: &[GlbExportClip],
) -> ZStudioResult<(Vec<u8>, Scene3DStats)> {
    let mut bin = Vec::<u8>::new();
    let mut buffer_views = Vec::<Value>::new();
    let mut accessors = Vec::<Value>::new();
    let mut materials = Vec::<Value>::new();
    let mut meshes = Vec::<Value>::new();
    let mut nodes = Vec::<Value>::new();
    let mut scene_nodes = Vec::<usize>::new();
    let mut images = Vec::<Value>::new();
    let mut gltf_textures = Vec::<Value>::new();
    let mut gltf_samplers = Vec::<Value>::new();
    let mut tex_dedup = std::collections::BTreeMap::<(usize, bool), usize>::new();
    let mut used_extensions = Vec::<&'static str>::new();
    let mut register_ext = |ext: &'static str| {
        if !used_extensions.contains(&ext) {
            used_extensions.push(ext);
        }
    };

    let embed_tex = |tex: &Arc<Texture2D>,
                     is_srgb: bool,
                     bin: &mut Vec<u8>,
                     buffer_views: &mut Vec<Value>,
                     images: &mut Vec<Value>,
                     gltf_textures: &mut Vec<Value>,
                     gltf_samplers: &mut Vec<Value>,
                     tex_dedup: &mut std::collections::BTreeMap<(usize, bool), usize>|
     -> Option<usize> {
        let key = (Arc::as_ptr(tex) as usize, is_srgb);
        if let Some(&idx) = tex_dedup.get(&key) {
            return Some(idx);
        }
        let png_bytes = tex.encode_png_bytes(is_srgb).ok()?;
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let off = bin.len();
        bin.extend_from_slice(&png_bytes);
        let bv_idx = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": off,
            "byteLength": png_bytes.len()
        }));
        let img_idx = images.len();
        images.push(json!({
            "bufferView": bv_idx,
            "mimeType": "image/png"
        }));
        if gltf_samplers.is_empty() {
            gltf_samplers.push(json!({
                "magFilter": 9729,
                "minFilter": 9987,
                "wrapS": 10497,
                "wrapT": 10497
            }));
        }
        let tex_idx = gltf_textures.len();
        gltf_textures.push(json!({
            "sampler": 0,
            "source": img_idx
        }));
        tex_dedup.insert(key, tex_idx);
        Some(tex_idx)
    };

    let mut grouped_mesh_flags = vec![false; flattened.meshes.len()];
    for grp in rig_groups {
        for &mi in &grp.member_mesh_indices {
            if let Some(flag) = grouped_mesh_flags.get_mut(mi) {
                *flag = true;
            }
        }
    }
    let mut mesh_node_ids: Vec<Option<usize>> = vec![None; flattened.meshes.len()];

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

        // Orthonormal MikkTSpace-style `TANGENT` (`VEC4` `[tx, ty, tz, w]`) for glTF 2.0 PBR
        let tangents = compute_mikktspace_tangents(&mesh.vertices, &mesh.indices);
        let tan_off = bin.len();
        for t in &tangents {
            for c in t {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let tan_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": tan_off,
            "byteLength": bin.len() - tan_off,
            "target": 34962
        }));
        let tan_acc = accessors.len();
        accessors.push(json!({
            "bufferView": tan_bv,
            "componentType": 5126,
            "count": tangents.len(),
            "type": "VEC4"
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
        let auto_baked = m.base_color_map.is_none()
            && m.normal_map.is_none()
            && m.metallic_roughness_map.is_none()
            && m.texture != ProceduralTexture3D::None;
        let (eff_base_map, eff_mr_map, eff_ao_map, eff_nrm_map) = if auto_baked {
            let (b_base, b_orm, b_nrm) = bake_procedural_material_to_textures(m, 256);
            (
                Some(b_base),
                Some(Arc::clone(&b_orm)),
                Some(b_orm),
                Some(b_nrm),
            )
        } else {
            (
                m.base_color_map.clone(),
                m.metallic_roughness_map.clone(),
                m.ao_map.clone(),
                m.normal_map.clone(),
            )
        };
        let eff_em_map = m.emissive_map.clone();

        let (bc_factor, met_factor, rough_factor) = if auto_baked {
            ([1.0_f32, 1.0, 1.0, 1.0], 1.0_f32, 1.0_f32)
        } else {
            let bc = m.base_color.clamp01();
            ([bc.x, bc.y, bc.z, m.opacity], m.metallic, m.roughness)
        };
        let em = m.emissive.clamp01();
        let mut pbr_mr = json!({
            "baseColorFactor": bc_factor,
            "metallicFactor": met_factor,
            "roughnessFactor": rough_factor
        });
        let uv_xf = m.uv_transform;
        let has_uv_xf = !uv_xf.is_identity();
        let make_tex_info = |tex_idx: usize, register_ext: &mut dyn FnMut(&'static str)| -> Value {
            let mut obj = json!({ "index": tex_idx });
            if has_uv_xf {
                register_ext("KHR_texture_transform");
                obj["extensions"] = json!({
                    "KHR_texture_transform": {
                        "offset": uv_xf.offset,
                        "scale": uv_xf.scale,
                        "rotation": uv_xf.rotation_deg.to_radians()
                    }
                });
            }
            obj
        };
        if let Some(ref tex) = eff_base_map
            && let Some(ti) = embed_tex(
                tex,
                true,
                &mut bin,
                &mut buffer_views,
                &mut images,
                &mut gltf_textures,
                &mut gltf_samplers,
                &mut tex_dedup,
            )
        {
            pbr_mr["baseColorTexture"] = make_tex_info(ti, &mut register_ext);
        }
        if let Some(ref tex) = eff_mr_map
            && let Some(ti) = embed_tex(
                tex,
                false,
                &mut bin,
                &mut buffer_views,
                &mut images,
                &mut gltf_textures,
                &mut gltf_samplers,
                &mut tex_dedup,
            )
        {
            pbr_mr["metallicRoughnessTexture"] = make_tex_info(ti, &mut register_ext);
        }

        let mut mat_json = json!({
            "name": format!("mat_{mi}"),
            "pbrMetallicRoughness": pbr_mr,
            "doubleSided": m.double_sided
        });
        if let Some(ref tex) = eff_nrm_map
            && let Some(ti) = embed_tex(
                tex,
                false,
                &mut bin,
                &mut buffer_views,
                &mut images,
                &mut gltf_textures,
                &mut gltf_samplers,
                &mut tex_dedup,
            )
        {
            let mut info = make_tex_info(ti, &mut register_ext);
            if (m.normal_scale - 1.0).abs() > 1e-3 {
                info["scale"] = json!(m.normal_scale);
            }
            mat_json["normalTexture"] = info;
        }
        if let Some(ref tex) = eff_ao_map
            && let Some(ti) = embed_tex(
                tex,
                false,
                &mut bin,
                &mut buffer_views,
                &mut images,
                &mut gltf_textures,
                &mut gltf_samplers,
                &mut tex_dedup,
            )
        {
            mat_json["occlusionTexture"] = make_tex_info(ti, &mut register_ext);
        }
        if let Some(ref tex) = eff_em_map
            && let Some(ti) = embed_tex(
                tex,
                true,
                &mut bin,
                &mut buffer_views,
                &mut images,
                &mut gltf_textures,
                &mut gltf_samplers,
                &mut tex_dedup,
            )
        {
            mat_json["emissiveTexture"] = make_tex_info(ti, &mut register_ext);
            if em.len_sq() <= 1e-6 {
                mat_json["emissiveFactor"] = json!([1.0, 1.0, 1.0]);
            }
        }
        if let Some(cutoff) = m.alpha_cutoff {
            mat_json["alphaMode"] = json!("MASK");
            mat_json["alphaCutoff"] = json!(cutoff);
        } else if m.opacity < 0.99 {
            mat_json["alphaMode"] = json!("BLEND");
        }
        if em.len_sq() > 1e-6 {
            mat_json["emissiveFactor"] = json!([em.x, em.y, em.z]);
        }

        // Standard glTF 2.0 Physical Material Extensions (Three.js / Blender / Filament interoperable)
        let mut mat_exts = serde_json::Map::new();
        if m.unlit {
            register_ext("KHR_materials_unlit");
            mat_exts.insert("KHR_materials_unlit".into(), json!({}));
        }
        if m.clearcoat > 0.01 {
            register_ext("KHR_materials_clearcoat");
            mat_exts.insert(
                "KHR_materials_clearcoat".into(),
                json!({
                    "clearcoatFactor": m.clearcoat,
                    "clearcoatRoughnessFactor": m.clearcoat_roughness
                }),
            );
        }
        if m.transmission > 0.01 {
            register_ext("KHR_materials_transmission");
            register_ext("KHR_materials_ior");
            register_ext("KHR_materials_volume");
            mat_exts.insert(
                "KHR_materials_transmission".into(),
                json!({ "transmissionFactor": m.transmission }),
            );
            mat_exts.insert("KHR_materials_ior".into(), json!({ "ior": m.ior }));
            let ac = m.attenuation_color.clamp01();
            mat_exts.insert(
                "KHR_materials_volume".into(),
                json!({
                    "thicknessFactor": m.thickness,
                    "attenuationDistance": m.attenuation_distance,
                    "attenuationColor": [ac.x, ac.y, ac.z]
                }),
            );
            if m.dispersion > 0.01 {
                register_ext("KHR_materials_dispersion");
                mat_exts.insert(
                    "KHR_materials_dispersion".into(),
                    json!({ "dispersion": m.dispersion }),
                );
            }
        } else if (m.ior - DEFAULT_IOR).abs() > 0.01 {
            register_ext("KHR_materials_ior");
            mat_exts.insert("KHR_materials_ior".into(), json!({ "ior": m.ior }));
        }
        if m.anisotropy.abs() > 0.01 {
            register_ext("KHR_materials_anisotropy");
            mat_exts.insert(
                "KHR_materials_anisotropy".into(),
                json!({
                    "anisotropyStrength": m.anisotropy.abs(),
                    "anisotropyRotation": m.anisotropy_rotation_rad
                }),
            );
        }
        if (m.specular_intensity - DEFAULT_SPECULAR_INTENSITY).abs() > 0.01
            || m.specular_color.sub(Vec3::ONE).len_sq() > 1e-4
        {
            register_ext("KHR_materials_specular");
            let sc = m.specular_color.clamp01();
            mat_exts.insert(
                "KHR_materials_specular".into(),
                json!({
                    "specularFactor": m.specular_intensity,
                    "specularColorFactor": [sc.x, sc.y, sc.z]
                }),
            );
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

        let mut attributes = serde_json::Map::new();
        attributes.insert("POSITION".into(), json!(pos_acc));
        attributes.insert("NORMAL".into(), json!(norm_acc));
        attributes.insert("TEXCOORD_0".into(), json!(uv_acc));
        attributes.insert("TANGENT".into(), json!(tan_acc));

        let extra = mesh_extras.get(mi);
        // Optional glTF 2.0 `JOINTS_0` (UNSIGNED_SHORT VEC4) + `WEIGHTS_0` (FLOAT VEC4)
        if let Some(ex) = extra
            && ex.skin_influences.len() == mesh.vertices.len()
            && !ex.skin_influences.is_empty()
        {
            while !bin.len().is_multiple_of(4) {
                bin.push(0);
            }
            let j_off = bin.len();
            for inf in &ex.skin_influences {
                for j in inf.joints {
                    bin.extend_from_slice(&j.to_le_bytes());
                }
            }
            let j_bv = buffer_views.len();
            buffer_views.push(json!({
                "buffer": 0,
                "byteOffset": j_off,
                "byteLength": bin.len() - j_off,
                "target": 34962
            }));
            let j_acc = accessors.len();
            accessors.push(json!({
                "bufferView": j_bv,
                "componentType": 5123,
                "count": ex.skin_influences.len(),
                "type": "VEC4"
            }));
            attributes.insert("JOINTS_0".into(), json!(j_acc));

            while !bin.len().is_multiple_of(4) {
                bin.push(0);
            }
            let w_off = bin.len();
            for inf in &ex.skin_influences {
                for w in inf.weights {
                    bin.extend_from_slice(&w.to_le_bytes());
                }
            }
            let w_bv = buffer_views.len();
            buffer_views.push(json!({
                "buffer": 0,
                "byteOffset": w_off,
                "byteLength": bin.len() - w_off,
                "target": 34962
            }));
            let w_acc = accessors.len();
            accessors.push(json!({
                "bufferView": w_bv,
                "componentType": 5126,
                "count": ex.skin_influences.len(),
                "type": "VEC4"
            }));
            attributes.insert("WEIGHTS_0".into(), json!(w_acc));
        }

        // Optional glTF 2.0 morph `targets[]` (`POSITION` + optional `NORMAL` delta accessors)
        let mut prim_targets = Vec::<Value>::new();
        let mut default_weights = Vec::<f32>::new();
        let mut target_names = Vec::<String>::new();
        if let Some(ex) = extra
            && !ex.morph_targets.is_empty()
        {
            for (ti, mt) in ex.morph_targets.iter().take(MAX_3D_MORPH_TARGETS).enumerate() {
                let mut target_map = serde_json::Map::new();
                let mut dmin = Vec3::splat(f32::INFINITY);
                let mut dmax = Vec3::splat(f32::NEG_INFINITY);
                while !bin.len().is_multiple_of(4) {
                    bin.push(0);
                }
                let dp_off = bin.len();
                for vi in 0..mesh.vertices.len() {
                    let dp = mt.position_deltas.get(vi).copied().unwrap_or_else(|| {
                        if let Some(sd) = mt.uniform_scale_delta {
                            let p = mesh.vertices[vi].pos;
                            [p.x * sd[0], p.y * sd[1], p.z * sd[2]]
                        } else {
                            [0.0, 0.0, 0.0]
                        }
                    });
                    let dv = Vec3::from_array(dp);
                    dmin = dmin.min(dv);
                    dmax = dmax.max(dv);
                    for c in dp {
                        bin.extend_from_slice(&c.to_le_bytes());
                    }
                }
                let dp_bv = buffer_views.len();
                buffer_views.push(json!({
                    "buffer": 0,
                    "byteOffset": dp_off,
                    "byteLength": bin.len() - dp_off,
                    "target": 34962
                }));
                let dp_acc = accessors.len();
                accessors.push(json!({
                    "bufferView": dp_bv,
                    "componentType": 5126,
                    "count": mesh.vertices.len(),
                    "type": "VEC3",
                    "min": [dmin.x, dmin.y, dmin.z],
                    "max": [dmax.x, dmax.y, dmax.z]
                }));
                target_map.insert("POSITION".into(), json!(dp_acc));

                if let Some(ref nds) = mt.normal_deltas
                    && nds.len() == mesh.vertices.len()
                {
                    let dn_off = bin.len();
                    for dn in nds {
                        for c in dn {
                            bin.extend_from_slice(&c.to_le_bytes());
                        }
                    }
                    let dn_bv = buffer_views.len();
                    buffer_views.push(json!({
                        "buffer": 0,
                        "byteOffset": dn_off,
                        "byteLength": bin.len() - dn_off,
                        "target": 34962
                    }));
                    let dn_acc = accessors.len();
                    accessors.push(json!({
                        "bufferView": dn_bv,
                        "componentType": 5126,
                        "count": mesh.vertices.len(),
                        "type": "VEC3"
                    }));
                    target_map.insert("NORMAL".into(), json!(dn_acc));
                }

                prim_targets.push(Value::Object(target_map));
                default_weights.push(
                    ex.morph_weights
                        .get(ti)
                        .copied()
                        .unwrap_or(mt.weight),
                );
                let clean_name = if mt.name.trim().is_empty() {
                    format!("Target {ti}")
                } else {
                    mt.name.clone()
                };
                target_names.push(clean_name);
            }
        }

        let mut prim_obj = json!({
            "attributes": Value::Object(attributes),
            "indices": idx_acc,
            "material": mat_idx
        });
        if !prim_targets.is_empty() {
            prim_obj["targets"] = json!(prim_targets);
        }
        let mut mesh_obj = json!({
            "name": mesh.name,
            "primitives": [prim_obj]
        });
        if !default_weights.is_empty() {
            mesh_obj["weights"] = json!(default_weights);
            mesh_obj["extras"] = json!({ "targetNames": target_names });
        }

        let mesh_idx = meshes.len();
        meshes.push(mesh_obj);
        let node_idx = nodes.len();
        let mut node_obj = json!({ "name": mesh.name, "mesh": mesh_idx });
        if let Some(sk_idx) = extra.and_then(|e| e.skin_index)
            && sk_idx < skeletons.len()
        {
            node_obj["skin"] = json!(sk_idx);
        }
        if let Some(Some(trs)) = rest_trs.get(mi) {
            node_obj["translation"] = json!(trs.translation);
            node_obj["rotation"] = json!(trs.rotation);
            if (trs.scale[0] - 1.0).abs() > 1e-4
                || (trs.scale[1] - 1.0).abs() > 1e-4
                || (trs.scale[2] - 1.0).abs() > 1e-4
            {
                node_obj["scale"] = json!(trs.scale);
            }
        }
        nodes.push(node_obj);
        mesh_node_ids[mi] = Some(node_idx);
        if !grouped_mesh_flags.get(mi).copied().unwrap_or(false) {
            scene_nodes.push(node_idx);
        }
    }

    // Optional hierarchical `PartGroup3D` glTF 2.0 Empty pivot nodes (`children` -> child groups & member meshes)
    let rig_group_base = nodes.len();
    let mut rig_group_node_ids = Vec::with_capacity(rig_groups.len());
    for (gi, grp) in rig_groups.iter().enumerate() {
        let mut children = Vec::<usize>::new();
        for (cj, child_grp) in rig_groups.iter().enumerate() {
            if child_grp.parent_group == Some(gi) {
                children.push(rig_group_base + cj);
            }
        }
        for &mi in &grp.member_mesh_indices {
            if let Some(Some(m_node)) = mesh_node_ids.get(mi) {
                children.push(*m_node);
            }
        }
        let mut g_node = json!({
            "name": grp.name,
            "translation": grp.rest_trs.translation,
            "rotation": grp.rest_trs.rotation
        });
        if (grp.rest_trs.scale[0] - 1.0).abs() > 1e-4
            || (grp.rest_trs.scale[1] - 1.0).abs() > 1e-4
            || (grp.rest_trs.scale[2] - 1.0).abs() > 1e-4
        {
            g_node["scale"] = json!(grp.rest_trs.scale);
        }
        if !children.is_empty() {
            g_node["children"] = json!(children);
        }
        let g_node_idx = nodes.len();
        nodes.push(g_node);
        rig_group_node_ids.push(g_node_idx);
        if grp.parent_group.is_none() {
            scene_nodes.push(g_node_idx);
        }
    }

    // Optional glTF 2.0 `skins[]` + hierarchical joint `nodes[]`
    let mut skins = Vec::<Value>::new();
    let mut skel_joint_node_ids: Vec<Vec<usize>> = Vec::with_capacity(skeletons.len());
    for skel in skeletons {
        let count = skel.bones.len().min(MAX_3D_BONES);
        if count == 0 {
            skel_joint_node_ids.push(Vec::new());
            continue;
        }
        let base_joint_node = nodes.len();
        let mut joint_indices = Vec::with_capacity(count);
        for bi in 0..count {
            let b = &skel.bones[bi];
            let mut j_node = json!({
                "name": b.name,
                "translation": b.rest_position,
                "rotation": Mat4::euler_deg_to_quat(Vec3::from_array(b.rest_rotation_deg)),
                "scale": b.rest_scale
            });
            let children: Vec<usize> = (0..count)
                .filter(|&ci| skel.bones[ci].parent == Some(bi))
                .map(|ci| base_joint_node + ci)
                .collect();
            if !children.is_empty() {
                j_node["children"] = json!(children);
            }
            nodes.push(j_node);
            joint_indices.push(base_joint_node + bi);
            if b.parent.is_none() {
                scene_nodes.push(base_joint_node + bi);
            }
        }
        skel_joint_node_ids.push(joint_indices.clone());

        let (_, inv_binds) = compute_skeleton_bind_matrices(skel);
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let ibm_off = bin.len();
        for m in &inv_binds {
            for c in m.to_cols_array() {
                bin.extend_from_slice(&c.to_le_bytes());
            }
        }
        let ibm_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": ibm_off,
            "byteLength": bin.len() - ibm_off
        }));
        let ibm_acc = accessors.len();
        accessors.push(json!({
            "bufferView": ibm_bv,
            "componentType": 5126,
            "count": inv_binds.len(),
            "type": "MAT4"
        }));

        skins.push(json!({
            "name": skel.name,
            "inverseBindMatrices": ibm_acc,
            "joints": joint_indices
        }));
    }

    // Optional multi-clip glTF 2.0 `animations[]` channels + samplers (TRS + morph weights)
    let mut animations = Vec::<Value>::new();
    for clip in clips.iter().take(MAX_3D_ANIMATION_CLIPS) {
        let sample_times = &clip.sample_times;
        if sample_times.len() < 2 || clip.tracks.is_empty() {
            continue;
        }
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let time_off = bin.len();
        let t_min = sample_times.first().copied().unwrap_or(0.0);
        let t_max = sample_times.last().copied().unwrap_or(t_min);
        for &t in sample_times {
            bin.extend_from_slice(&t.to_le_bytes());
        }
        let time_bv = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": time_off,
            "byteLength": bin.len() - time_off
        }));
        let time_acc = accessors.len();
        accessors.push(json!({
            "bufferView": time_bv,
            "componentType": 5126,
            "count": sample_times.len(),
            "type": "SCALAR",
            "min": [t_min],
            "max": [t_max]
        }));

        let mut channels = Vec::<Value>::new();
        let mut samplers = Vec::<Value>::new();

        for tr in &clip.tracks {
            let target_node_idx = match tr.target {
                GlbTrackTarget::Mesh(mi) => mesh_node_ids.get(mi).copied().flatten(),
                GlbTrackTarget::RigGroup(gi) => rig_group_node_ids.get(gi).copied(),
                GlbTrackTarget::SkeletonJoint {
                    skeleton_index,
                    bone_index,
                } => skel_joint_node_ids
                    .get(skeleton_index)
                    .and_then(|js| js.get(bone_index))
                    .copied(),
            };
            let Some(node_idx) = target_node_idx else {
                continue;
            };
            if node_idx >= nodes.len() {
                continue;
            }
            if tr.translations.len() == sample_times.len() {
                let trans_off = bin.len();
                for p in &tr.translations {
                    for c in p {
                        bin.extend_from_slice(&c.to_le_bytes());
                    }
                }
                let trans_bv = buffer_views.len();
                buffer_views.push(json!({
                    "buffer": 0,
                    "byteOffset": trans_off,
                    "byteLength": bin.len() - trans_off
                }));
                let trans_acc = accessors.len();
                accessors.push(json!({
                    "bufferView": trans_bv,
                    "componentType": 5126,
                    "count": tr.translations.len(),
                    "type": "VEC3"
                }));
                let trans_sampler = samplers.len();
                samplers.push(json!({
                    "input": time_acc,
                    "interpolation": "LINEAR",
                    "output": trans_acc
                }));
                channels.push(json!({
                    "sampler": trans_sampler,
                    "target": { "node": node_idx, "path": "translation" }
                }));
            }

            if tr.rotations.len() == sample_times.len() {
                let rot_off = bin.len();
                for q in &tr.rotations {
                    for c in q {
                        bin.extend_from_slice(&c.to_le_bytes());
                    }
                }
                let rot_bv = buffer_views.len();
                buffer_views.push(json!({
                    "buffer": 0,
                    "byteOffset": rot_off,
                    "byteLength": bin.len() - rot_off
                }));
                let rot_acc = accessors.len();
                accessors.push(json!({
                    "bufferView": rot_bv,
                    "componentType": 5126,
                    "count": tr.rotations.len(),
                    "type": "VEC4"
                }));
                let rot_sampler = samplers.len();
                samplers.push(json!({
                    "input": time_acc,
                    "interpolation": "LINEAR",
                    "output": rot_acc
                }));
                channels.push(json!({
                    "sampler": rot_sampler,
                    "target": { "node": node_idx, "path": "rotation" }
                }));
            }

            if tr.emit_scale && tr.scales.len() == sample_times.len() {
                let sc_off = bin.len();
                for s in &tr.scales {
                    for c in s {
                        bin.extend_from_slice(&c.to_le_bytes());
                    }
                }
                let sc_bv = buffer_views.len();
                buffer_views.push(json!({
                    "buffer": 0,
                    "byteOffset": sc_off,
                    "byteLength": bin.len() - sc_off
                }));
                let sc_acc = accessors.len();
                accessors.push(json!({
                    "bufferView": sc_bv,
                    "componentType": 5126,
                    "count": tr.scales.len(),
                    "type": "VEC3"
                }));
                let sc_sampler = samplers.len();
                samplers.push(json!({
                    "input": time_acc,
                    "interpolation": "LINEAR",
                    "output": sc_acc
                }));
                channels.push(json!({
                    "sampler": sc_sampler,
                    "target": { "node": node_idx, "path": "scale" }
                }));
            }

            if tr.morph_weights.len() == sample_times.len()
                && tr.morph_weights.first().is_some_and(|w| !w.is_empty())
            {
                let w_off = bin.len();
                let mut total_scalars = 0usize;
                for frame_w in &tr.morph_weights {
                    for &w in frame_w {
                        bin.extend_from_slice(&w.to_le_bytes());
                        total_scalars += 1;
                    }
                }
                let w_bv = buffer_views.len();
                buffer_views.push(json!({
                    "buffer": 0,
                    "byteOffset": w_off,
                    "byteLength": bin.len() - w_off
                }));
                let w_acc = accessors.len();
                accessors.push(json!({
                    "bufferView": w_bv,
                    "componentType": 5126,
                    "count": total_scalars,
                    "type": "SCALAR"
                }));
                let w_sampler = samplers.len();
                samplers.push(json!({
                    "input": time_acc,
                    "interpolation": "LINEAR",
                    "output": w_acc
                }));
                channels.push(json!({
                    "sampler": w_sampler,
                    "target": { "node": node_idx, "path": "weights" }
                }));
            }
        }

        if !channels.is_empty() {
            animations.push(json!({
                "name": clip.name,
                "channels": channels,
                "samplers": samplers
            }));
        }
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
    if !images.is_empty() {
        gltf_json["images"] = json!(images);
        gltf_json["textures"] = json!(gltf_textures);
        gltf_json["samplers"] = json!(gltf_samplers);
    }
    if !skins.is_empty() {
        gltf_json["skins"] = json!(skins);
    }
    if !animations.is_empty() {
        gltf_json["animations"] = json!(animations);
    }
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

/// Exports a Wavefront `.obj` paired with a PBR-extended `.mtl` material library
/// (`Kd`, `Ke`, `d`, `Ni`, `Pr`, `Pm`, `Pc`, `Pcr`, `Ps`, `aniso`, `anisor`).
pub fn write_scene_to_obj_with_mtl(
    flattened: &FlattenedScene3D,
    mtl_filename: &str,
) -> (String, String, Scene3DStats) {
    let mut obj = format!("# Zenko ZStudio 3D Engine (.obj)\nmtllib {mtl_filename}\n");
    let mut mtl = String::from("# Zenko ZStudio 3D PBR Material Library (.mtl)\n");
    let mut v_offset = 1u32;

    for (mi, mesh) in flattened.meshes.iter().enumerate() {
        let mat_name = format!("mat_{mi}");
        let m = &mesh.material;
        let bc = m.base_color.clamp01();
        let em = m.emissive.clamp01();
        let _ = writeln!(mtl, "\nnewmtl {mat_name}");
        let _ = writeln!(mtl, "Kd {:.5} {:.5} {:.5}", bc.x, bc.y, bc.z);
        let _ = writeln!(mtl, "Ke {:.5} {:.5} {:.5}", em.x, em.y, em.z);
        let _ = writeln!(mtl, "d {:.5}", m.opacity.clamp(0.0, 1.0));
        let _ = writeln!(mtl, "Ni {:.5}", m.ior.clamp(1.0, 2.6));
        let _ = writeln!(mtl, "Pr {:.5}", m.roughness.clamp(0.04, 1.0));
        let _ = writeln!(mtl, "Pm {:.5}", m.metallic.clamp(0.0, 1.0));
        let _ = writeln!(mtl, "Pc {:.5}", m.clearcoat.clamp(0.0, 1.0));
        let _ = writeln!(mtl, "Pcr {:.5}", m.clearcoat_roughness.clamp(0.02, 1.0));
        let _ = writeln!(mtl, "Ps {:.5}", m.sheen.clamp(0.0, 1.0));
        if m.anisotropy.abs() > 1e-3 {
            let _ = writeln!(mtl, "aniso {:.5}", m.anisotropy.abs());
            let _ = writeln!(
                mtl,
                "anisor {:.5}",
                (m.anisotropy_rotation_rad / std::f32::consts::TAU).rem_euclid(1.0)
            );
        }
        let _ = writeln!(mtl, "illum {}", if m.transmission > 0.05 { 7 } else { 2 });

        let _ = writeln!(obj, "o {}", mesh.name);
        let _ = writeln!(obj, "usemtl {mat_name}");
        for v in &mesh.vertices {
            let _ = writeln!(obj, "v {:.6} {:.6} {:.6}", v.pos.x, v.pos.y, v.pos.z);
        }
        for v in &mesh.vertices {
            let _ = writeln!(obj, "vt {:.6} {:.6}", v.uv.x, v.uv.y);
        }
        for v in &mesh.vertices {
            let _ = writeln!(obj, "vn {:.6} {:.6} {:.6}", v.normal.x, v.normal.y, v.normal.z);
        }
        for &[a, b, c] in &mesh.indices {
            let ia = v_offset + a;
            let ib = v_offset + b;
            let ic = v_offset + c;
            let _ = writeln!(obj, "f {ia}/{ia}/{ia} {ib}/{ib}/{ib} {ic}/{ic}/{ic}");
        }
        v_offset += mesh.vertices.len() as u32;
    }

    (obj, mtl, flattened.stats())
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

/// Single preserved part extracted from a glTF 2.0 `.glb` scene graph, keeping its node
/// transform, part name, and full physical PBR material intact.
#[derive(Debug, Clone)]
pub(crate) struct ImportedGlbPart {
    pub name: String,
    pub mesh: RawMesh,
    pub material: Option<ResolvedMaterial3D>,
}

fn parse_gltf_vec3(v: &Value, fallback: Vec3) -> Vec3 {
    v.as_array()
        .filter(|a| a.len() >= 3)
        .map(|a| {
            Vec3::new(
                a[0].as_f64().unwrap_or(f64::from(fallback.x)) as f32,
                a[1].as_f64().unwrap_or(f64::from(fallback.y)) as f32,
                a[2].as_f64().unwrap_or(f64::from(fallback.z)) as f32,
            )
        })
        .unwrap_or(fallback)
}

fn decode_gltf_image_bytes<'a>(
    img: &'a Value,
    buffer_views: &[Value],
    bin: &'a [u8],
) -> Option<std::borrow::Cow<'a, [u8]>> {
    if let Some(bv_idx) = img["bufferView"].as_u64().map(|v| v as usize) {
        let bv = buffer_views.get(bv_idx)?;
        let off = bv["byteOffset"].as_u64().unwrap_or(0) as usize;
        let len = bv["byteLength"].as_u64()? as usize;
        return bin.get(off..off.saturating_add(len)).map(std::borrow::Cow::Borrowed);
    }
    if let Some(uri) = img["uri"].as_str()
        && let Some((_, b64)) = uri.split_once(";base64,")
    {
        return Some(std::borrow::Cow::Owned(decode_base64_bytes(b64)));
    }
    None
}

fn resolve_gltf_texture(
    tex_info: &Value,
    textures: &[Value],
    images: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
    is_srgb: bool,
    cache: &mut std::collections::BTreeMap<(usize, bool), Option<Arc<Texture2D>>>,
) -> Option<Arc<Texture2D>> {
    let tex_idx = tex_info["index"].as_u64()? as usize;
    let img_idx = textures.get(tex_idx)?["source"].as_u64()? as usize;
    let key = (img_idx, is_srgb);
    if let Some(cached) = cache.get(&key) {
        return cached.clone();
    }
    let decoded = images
        .get(img_idx)
        .and_then(|img| decode_gltf_image_bytes(img, buffer_views, bin))
        .and_then(|bytes| Texture2D::from_image_bytes(&bytes, is_srgb))
        .map(Arc::new);
    cache.insert(key, decoded.clone());
    decoded
}

fn parse_gltf_material(
    mat: &Value,
    textures: &[Value],
    images: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
    tex_cache: &mut std::collections::BTreeMap<(usize, bool), Option<Arc<Texture2D>>>,
) -> ResolvedMaterial3D {
    let pbr = &mat["pbrMetallicRoughness"];
    let base_arr = pbr["baseColorFactor"].as_array();
    let base_color = base_arr
        .filter(|a| a.len() >= 3)
        .map(|a| {
            Vec3::new(
                a[0].as_f64().unwrap_or(1.0) as f32,
                a[1].as_f64().unwrap_or(1.0) as f32,
                a[2].as_f64().unwrap_or(1.0) as f32,
            )
            .clamp01()
        })
        .unwrap_or(Vec3::new(0.8, 0.8, 0.8));
    let opacity = base_arr
        .and_then(|a| a.get(3))
        .and_then(Value::as_f64)
        .map(|v| (v as f32).clamp(0.02, 1.0))
        .unwrap_or(1.0);
    let metallic = pbr["metallicFactor"]
        .as_f64()
        .map(|v| (v as f32).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let roughness = pbr["roughnessFactor"]
        .as_f64()
        .map(|v| (v as f32).clamp(0.04, 1.0))
        .unwrap_or(DEFAULT_ROUGHNESS);
    let emissive = parse_gltf_vec3(&mat["emissiveFactor"], Vec3::ZERO).clamp01();
    let double_sided = mat["doubleSided"].as_bool().unwrap_or(false);
    let alpha_cutoff = if mat["alphaMode"].as_str() == Some("MASK") {
        Some(mat["alphaCutoff"].as_f64().unwrap_or(0.5) as f32)
    } else {
        None
    };

    let exts = &mat["extensions"];
    let unlit = exts["KHR_materials_unlit"].is_object();
    let clearcoat = exts["KHR_materials_clearcoat"]["clearcoatFactor"]
        .as_f64()
        .map(|v| (v as f32).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let clearcoat_roughness = exts["KHR_materials_clearcoat"]["clearcoatRoughnessFactor"]
        .as_f64()
        .map(|v| (v as f32).clamp(0.02, 1.0))
        .unwrap_or(DEFAULT_CLEARCOAT_ROUGHNESS);
    let transmission = exts["KHR_materials_transmission"]["transmissionFactor"]
        .as_f64()
        .map(|v| (v as f32).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let ior = exts["KHR_materials_ior"]["ior"]
        .as_f64()
        .map(|v| (v as f32).clamp(1.0, 2.6))
        .unwrap_or(DEFAULT_IOR);
    let thickness = exts["KHR_materials_volume"]["thicknessFactor"]
        .as_f64()
        .map(|v| (v as f32).clamp(0.02, 20.0))
        .unwrap_or(0.5);
    let attenuation_distance = exts["KHR_materials_volume"]["attenuationDistance"]
        .as_f64()
        .map(|v| (v as f32).max(0.05))
        .unwrap_or(1.0);
    let attenuation_color =
        parse_gltf_vec3(&exts["KHR_materials_volume"]["attenuationColor"], Vec3::ONE).clamp01();
    let dispersion = exts["KHR_materials_dispersion"]["dispersion"]
        .as_f64()
        .map(|v| (v as f32).clamp(0.0, 5.0))
        .unwrap_or(0.0);
    let anisotropy = exts["KHR_materials_anisotropy"]["anisotropyStrength"]
        .as_f64()
        .map(|v| (v as f32).clamp(-1.0, 1.0))
        .unwrap_or(0.0);
    let anisotropy_rotation_rad = exts["KHR_materials_anisotropy"]["anisotropyRotation"]
        .as_f64()
        .map(|v| v as f32)
        .unwrap_or(0.0);
    let specular_intensity = exts["KHR_materials_specular"]["specularFactor"]
        .as_f64()
        .map(|v| (v as f32).clamp(0.0, 2.0))
        .unwrap_or(DEFAULT_SPECULAR_INTENSITY);
    let specular_color =
        parse_gltf_vec3(&exts["KHR_materials_specular"]["specularColorFactor"], Vec3::ONE).clamp01();
    let sheen_color_raw = parse_gltf_vec3(&exts["KHR_materials_sheen"]["sheenColorFactor"], Vec3::ZERO);
    let sheen = sheen_color_raw.x.max(sheen_color_raw.y).max(sheen_color_raw.z).clamp(0.0, 1.0);
    let sheen_color = if sheen > 1e-4 {
        sheen_color_raw.scale(1.0 / sheen).clamp01()
    } else {
        Vec3::ONE
    };
    let sheen_roughness = exts["KHR_materials_sheen"]["sheenRoughnessFactor"]
        .as_f64()
        .map(|v| (v as f32).clamp(0.05, 1.0))
        .unwrap_or(0.5);
    let iridescence = exts["KHR_materials_iridescence"]["iridescenceFactor"]
        .as_f64()
        .map(|v| (v as f32).clamp(0.0, 1.0))
        .unwrap_or(0.0);
    let iridescence_ior = exts["KHR_materials_iridescence"]["iridescenceIor"]
        .as_f64()
        .map(|v| (v as f32).clamp(1.0, 2.5))
        .unwrap_or(DEFAULT_IRIDESCENCE_IOR);
    let iridescence_thickness_nm = exts["KHR_materials_iridescence"]["iridescenceThicknessMaximum"]
        .as_f64()
        .map(|v| (v as f32).clamp(80.0, 1200.0))
        .unwrap_or(DEFAULT_IRIDESCENCE_THICKNESS_NM);

    let base_color_map = resolve_gltf_texture(
        &pbr["baseColorTexture"],
        textures,
        images,
        buffer_views,
        bin,
        true,
        tex_cache,
    );
    let metallic_roughness_map = resolve_gltf_texture(
        &pbr["metallicRoughnessTexture"],
        textures,
        images,
        buffer_views,
        bin,
        false,
        tex_cache,
    );
    let normal_map = resolve_gltf_texture(
        &mat["normalTexture"],
        textures,
        images,
        buffer_views,
        bin,
        false,
        tex_cache,
    );
    let normal_scale = mat["normalTexture"]["scale"]
        .as_f64()
        .map(|v| (v as f32).clamp(0.0, 4.0))
        .unwrap_or(1.0);
    let emissive_map = resolve_gltf_texture(
        &mat["emissiveTexture"],
        textures,
        images,
        buffer_views,
        bin,
        true,
        tex_cache,
    );
    let ao_map = resolve_gltf_texture(
        &mat["occlusionTexture"],
        textures,
        images,
        buffer_views,
        bin,
        false,
        tex_cache,
    );

    let parse_khr_uv_xf = |tex_info: &Value| -> Option<UvTransform2D> {
        let xf = tex_info["extensions"]["KHR_texture_transform"].as_object()?;
        let offset = xf
            .get("offset")
            .and_then(Value::as_array)
            .filter(|a| a.len() >= 2)
            .map(|a| {
                [
                    a[0].as_f64().unwrap_or(0.0) as f32,
                    a[1].as_f64().unwrap_or(0.0) as f32,
                ]
            })
            .unwrap_or([0.0, 0.0]);
        let scale = xf
            .get("scale")
            .and_then(Value::as_array)
            .filter(|a| a.len() >= 2)
            .map(|a| {
                [
                    a[0].as_f64().unwrap_or(1.0) as f32,
                    a[1].as_f64().unwrap_or(1.0) as f32,
                ]
            })
            .unwrap_or([1.0, 1.0]);
        let rotation_deg = xf
            .get("rotation")
            .and_then(Value::as_f64)
            .map(|r| (r as f32).to_degrees())
            .unwrap_or(0.0);
        Some(UvTransform2D {
            offset,
            scale,
            rotation_deg,
        })
    };
    let uv_transform = parse_khr_uv_xf(&pbr["baseColorTexture"])
        .or_else(|| parse_khr_uv_xf(&mat["normalTexture"]))
        .or_else(|| parse_khr_uv_xf(&pbr["metallicRoughnessTexture"]))
        .unwrap_or_default();

    ResolvedMaterial3D {
        base_color,
        secondary_color: base_color.scale(0.55),
        metallic,
        roughness,
        emissive,
        opacity,
        clearcoat,
        clearcoat_roughness,
        rim_strength: DEFAULT_RIM_STRENGTH * 0.5,
        flat_shading: false,
        double_sided,
        texture: ProceduralTexture3D::None,
        texture_scale: DEFAULT_TEX_SCALE,
        ior,
        transmission,
        thickness,
        attenuation_color,
        attenuation_distance,
        dispersion,
        anisotropy,
        anisotropy_rotation_rad,
        specular_intensity,
        specular_color,
        sheen,
        sheen_roughness,
        sheen_color,
        iridescence,
        iridescence_ior,
        iridescence_thickness_nm,
        subsurface: 0.0,
        subsurface_color: base_color,
        bump_strength: 0.0,
        triplanar: false,
        alpha_cutoff,
        shadow_catcher: false,
        unlit,
        base_color_map,
        normal_map,
        normal_scale,
        metallic_roughness_map,
        emissive_map,
        ao_map,
        height_map: None,
        height_scale: 0.04,
        uv_transform,
    }
}

fn parse_gltf_node_matrix(node: &Value) -> Mat4 {
    if let Some(arr) = node["matrix"].as_array()
        && arr.len() == 16
    {
        let mut cols = [0.0_f32; 16];
        for (i, slot) in cols.iter_mut().enumerate() {
            *slot = arr[i].as_f64().unwrap_or(0.0) as f32;
        }
        return Mat4::from_cols_array(cols);
    }
    let t = parse_gltf_vec3(&node["translation"], Vec3::ZERO);
    let s = parse_gltf_vec3(&node["scale"], Vec3::ONE);
    let r = node["rotation"]
        .as_array()
        .filter(|a| a.len() == 4)
        .map(|a| {
            Mat4::from_quat([
                a[0].as_f64().unwrap_or(0.0) as f32,
                a[1].as_f64().unwrap_or(0.0) as f32,
                a[2].as_f64().unwrap_or(0.0) as f32,
                a[3].as_f64().unwrap_or(1.0) as f32,
            ])
        })
        .unwrap_or(Mat4::IDENTITY);
    Mat4::from_translation(t).mul(r).mul(Mat4::from_scale(s))
}

fn collect_glb_node_meshes(
    nodes: &[Value],
    node_idx: usize,
    parent: Mat4,
    depth: usize,
    out: &mut Vec<(usize, Mat4, Option<String>)>,
) {
    if depth > 32 {
        return;
    }
    let Some(node) = nodes.get(node_idx) else {
        return;
    };
    let world = parent.mul(parse_gltf_node_matrix(node));
    if let Some(mi) = node["mesh"].as_u64().map(|v| v as usize) {
        let nm = node["name"].as_str().map(ToOwned::to_owned);
        out.push((mi, world, nm));
    }
    if let Some(children) = node["children"].as_array() {
        for ch in children {
            if let Some(ci) = ch.as_u64().map(|v| v as usize) {
                collect_glb_node_meshes(nodes, ci, world, depth + 1, out);
            }
        }
    }
}

/// Imports a glTF 2.0 binary (`.glb`) buffer into multi-part `ImportedGlbPart` records preserving
/// ALL scene-graph node transforms, part names, and embedded glTF 2.0 PBR materials.
pub(crate) fn import_glb_scene_parts(bytes: &[u8]) -> ZStudioResult<Vec<ImportedGlbPart>> {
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
    let textures = root["textures"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let images = root["images"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let mut tex_cache = std::collections::BTreeMap::new();
    let gltf_materials: Vec<ResolvedMaterial3D> = root["materials"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .map(|m| parse_gltf_material(m, textures, images, buffer_views, bin, &mut tex_cache))
                .collect()
        })
        .unwrap_or_default();
    let nodes = root["nodes"].as_array().map(Vec::as_slice).unwrap_or(&[]);

    // Walk default scene hierarchy to preserve node TRS/matrix transforms; fall back to direct mesh list.
    let mut instances = Vec::<(usize, Mat4, Option<String>)>::new();
    let default_scene = root["scene"].as_u64().unwrap_or(0) as usize;
    if let Some(root_nodes) = root["scenes"]
        .as_array()
        .and_then(|s| s.get(default_scene))
        .and_then(|s| s["nodes"].as_array())
        && !nodes.is_empty()
    {
        for rn in root_nodes {
            if let Some(ni) = rn.as_u64().map(|v| v as usize) {
                collect_glb_node_meshes(nodes, ni, Mat4::IDENTITY, 0, &mut instances);
            }
        }
    }
    if instances.is_empty() {
        for mi in 0..meshes.len() {
            instances.push((mi, Mat4::IDENTITY, None));
        }
    }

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

    let mut parts = Vec::<ImportedGlbPart>::new();
    let mut total_tris = 0usize;

    for (inst_idx, (mesh_idx, world_xform, node_name)) in instances.into_iter().enumerate() {
        let Some(m) = meshes.get(mesh_idx) else {
            continue;
        };
        let mesh_name = node_name
            .or_else(|| m["name"].as_str().map(ToOwned::to_owned))
            .unwrap_or_else(|| format!("glb_part_{inst_idx}"));
        let prims = m["primitives"].as_array().map(Vec::as_slice).unwrap_or(&[]);

        for (prim_idx, prim) in prims.iter().enumerate() {
            if total_tris >= MAX_3D_TRIANGLES {
                break;
            }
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

            let mut part_mesh = RawMesh::default();
            let mut any_normals = false;
            for vi in 0..v_count {
                let p_off = pos_off + vi * pos_stride;
                let (Some(px), Some(py), Some(pz)) = (
                    read_f32_le(bin, p_off),
                    read_f32_le(bin, p_off + 4),
                    read_f32_le(bin, p_off + 8),
                ) else {
                    break;
                };
                let raw_p = Vec3::new(px, py, pz);
                let raw_n = if let Some((n_off, n_sr, _, _)) = norm_info {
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
                part_mesh.vertices.push(Vertex3D {
                    pos: world_xform.transform_point(raw_p),
                    normal: world_xform.transform_normal(raw_n),
                    uv,
                });
            }

            if let Some(idx_acc) = prim["indices"].as_u64().map(|v| v as usize)
                && let Some((i_off, _, i_count, comp)) = read_accessor_span(idx_acc)
            {
                let elem_bytes = match comp {
                    5121 => 1usize,
                    5123 => 2usize,
                    5125 => 4usize,
                    _ => 0usize,
                };
                let max_in_bin = if elem_bytes > 0 && i_off <= bin.len() {
                    (bin.len() - i_off) / elem_bytes
                } else {
                    0
                };
                let safe_count = i_count.min(max_in_bin).min(MAX_3D_TRIANGLES * 3);
                let mut raw_idx = Vec::with_capacity(safe_count);
                for k in 0..safe_count {
                    let val = match comp {
                        5121 => bin.get(i_off + k).map(|&b| u32::from(b)),
                        5123 => read_u16_le(bin, i_off + k * 2).map(u32::from),
                        5125 => read_u32_le(bin, i_off + k * 4),
                        _ => None,
                    };
                    if let Some(iv) = val {
                        raw_idx.push(iv);
                    }
                }
                let vlen = part_mesh.vertices.len();
                for tri in raw_idx.chunks_exact(3) {
                    if total_tris >= MAX_3D_TRIANGLES {
                        break;
                    }
                    if (tri[0] as usize) < vlen
                        && (tri[1] as usize) < vlen
                        && (tri[2] as usize) < vlen
                    {
                        part_mesh.indices.push([tri[0], tri[1], tri[2]]);
                        total_tris += 1;
                    }
                }
            } else {
                for k in (0..part_mesh.vertices.len()).step_by(3) {
                    if k + 2 < part_mesh.vertices.len() && total_tris < MAX_3D_TRIANGLES {
                        part_mesh
                            .indices
                            .push([k as u32, (k + 1) as u32, (k + 2) as u32]);
                        total_tris += 1;
                    }
                }
            }

            if part_mesh.indices.is_empty() {
                continue;
            }
            if !any_normals {
                part_mesh.recompute_smooth_normals();
            }
            let mat = prim["material"]
                .as_u64()
                .and_then(|mi| gltf_materials.get(mi as usize))
                .cloned();
            let part_name = if prims.len() <= 1 {
                mesh_name.clone()
            } else {
                format!("{mesh_name}_p{prim_idx}")
            };
            parts.push(ImportedGlbPart {
                name: part_name,
                mesh: part_mesh,
                material: mat,
            });
        }
    }

    Ok(parts)
}

/// Imports a glTF 2.0 binary (`.glb`) buffer into a unified `RawMesh` (zero external crates).
pub fn import_glb_bytes(bytes: &[u8]) -> ZStudioResult<RawMesh> {
    let parts = import_glb_scene_parts(bytes)?;
    let mut out = RawMesh::default();
    for part in parts {
        let base_v = out.vertices.len() as u32;
        out.vertices.extend(part.mesh.vertices);
        for [a, b, c] in part.mesh.indices {
            if out.indices.len() >= MAX_3D_TRIANGLES {
                break;
            }
            out.indices.push([base_v + a, base_v + b, base_v + c]);
        }
    }
    Ok(out)
}

fn unpack_glb_chunks(bytes: &[u8]) -> ZStudioResult<(Value, &[u8])> {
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
    let root: Value = serde_json::from_slice(j_bytes).map_err(|e| {
        ZStudioError::invalid_arg(format!("GLB JSON parse failed: {e}"), "Check GLB file integrity.")
    })?;
    Ok((root, bin_slice.unwrap_or(&[])))
}

fn read_gltf_accessor_f32_flat(
    accessors: &[Value],
    buffer_views: &[Value],
    bin: &[u8],
    acc_idx: usize,
) -> Option<(Vec<f32>, usize)> {
    let acc = accessors.get(acc_idx)?;
    let bv_idx = acc["bufferView"].as_u64()? as usize;
    let bv = buffer_views.get(bv_idx)?;
    let base_off = bv["byteOffset"].as_u64().unwrap_or(0) as usize
        + acc["byteOffset"].as_u64().unwrap_or(0) as usize;
    let count = acc["count"].as_u64()? as usize;
    let comp_type = acc["componentType"].as_u64()? as u32;
    let normalized = acc["normalized"].as_bool().unwrap_or(false);
    let num_comps: usize = match acc["type"].as_str().unwrap_or("SCALAR") {
        "SCALAR" => 1,
        "VEC2" => 2,
        "VEC3" => 3,
        "VEC4" => 4,
        "MAT4" => 16,
        _ => return None,
    };
    let comp_bytes: usize = match comp_type {
        5120 | 5121 => 1,
        5122 | 5123 => 2,
        5125 | 5126 => 4,
        _ => return None,
    };
    let stride = bv["byteStride"]
        .as_u64()
        .map(|s| s as usize)
        .filter(|&s| s > 0)
        .unwrap_or(comp_bytes * num_comps);
    if base_off > bin.len() || stride == 0 {
        return None;
    }
    let max_in_bin = (bin.len() - base_off) / stride + 1;
    let safe_count = count.min(max_in_bin).min(MAX_3D_TRIANGLES * 3);
    let cap = safe_count.checked_mul(num_comps)?;
    let mut out = Vec::with_capacity(cap);
    for i in 0..safe_count {
        let elem = base_off + i * stride;
        for c in 0..num_comps {
            let off = elem + c * comp_bytes;
            let val = match comp_type {
                5126 => read_f32_le(bin, off).unwrap_or(0.0),
                5121 => {
                    let b = f32::from(bin.get(off).copied().unwrap_or(0));
                    if normalized { b / 255.0 } else { b }
                }
                5123 => {
                    let u = f32::from(read_u16_le(bin, off).unwrap_or(0));
                    if normalized { u / 65535.0 } else { u }
                }
                5120 => {
                    let s = f32::from(bin.get(off).copied().unwrap_or(0) as i8);
                    if normalized { (s / 127.0).max(-1.0) } else { s }
                }
                5122 => {
                    let s = f32::from(read_u16_le(bin, off).unwrap_or(0) as i16);
                    if normalized { (s / 32767.0).max(-1.0) } else { s }
                }
                5125 => read_u32_le(bin, off).unwrap_or(0) as f32,
                _ => 0.0,
            };
            out.push(val);
        }
    }
    Some((out, num_comps))
}

/// Imports all glTF 2.0 `animations[]` clips (`LINEAR`, `STEP`, `CUBICSPLINE` across translation,
/// rotation, scale, and morph weights) directly into native `AnimationClip3D` structs!
pub fn import_glb_animations(bytes: &[u8]) -> ZStudioResult<Vec<AnimationClip3D>> {
    let (root, bin) = unpack_glb_chunks(bytes)?;
    let accessors = root["accessors"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let buffer_views = root["bufferViews"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let nodes = root["nodes"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let anims = root["animations"].as_array().map(Vec::as_slice).unwrap_or(&[]);

    let mut out_clips = Vec::new();
    for (ai, anim) in anims.iter().take(MAX_3D_ANIMATION_CLIPS).enumerate() {
        let clip_name = anim["name"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("clip_{ai}"));
        let samplers = anim["samplers"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        let channels = anim["channels"].as_array().map(Vec::as_slice).unwrap_or(&[]);

        let mut tracks = Vec::new();
        let mut max_dur = 0.0_f32;

        for ch in channels {
            let Some(node_idx) = ch["target"]["node"].as_u64().map(|v| v as usize) else {
                continue;
            };
            let Some(sampler_idx) = ch["sampler"].as_u64().map(|v| v as usize) else {
                continue;
            };
            let Some(sampler) = samplers.get(sampler_idx) else {
                continue;
            };
            let property = match ch["target"]["path"].as_str().unwrap_or("") {
                "translation" => AnimationTargetProperty3D::Translation,
                "rotation" => AnimationTargetProperty3D::Rotation,
                "scale" => AnimationTargetProperty3D::Scale,
                "weights" => AnimationTargetProperty3D::MorphWeights,
                _ => continue,
            };
            let Some(in_acc) = sampler["input"].as_u64().map(|v| v as usize) else {
                continue;
            };
            let Some(out_acc) = sampler["output"].as_u64().map(|v| v as usize) else {
                continue;
            };
            let Some((times, _)) = read_gltf_accessor_f32_flat(accessors, buffer_views, bin, in_acc)
            else {
                continue;
            };
            let Some((values, raw_comps)) =
                read_gltf_accessor_f32_flat(accessors, buffer_views, bin, out_acc)
            else {
                continue;
            };
            if times.is_empty() {
                continue;
            }
            let interp = match sampler["interpolation"].as_str().unwrap_or("LINEAR") {
                "STEP" => KeyframeInterpolation3D::Step,
                "CUBICSPLINE" => KeyframeInterpolation3D::CubicSpline,
                _ => KeyframeInterpolation3D::Linear,
            };

            let k_count = times.len();
            let stride = if matches!(property, AnimationTargetProperty3D::MorphWeights) {
                let div = if matches!(interp, KeyframeInterpolation3D::CubicSpline) {
                    k_count * 3
                } else {
                    k_count
                };
                (values.len() / div.max(1)).max(1)
            } else {
                raw_comps
            };

            let mut keyframes = Vec::with_capacity(k_count);
            for ki in 0..k_count {
                let t = times[ki];
                max_dur = max_dur.max(t);
                if matches!(interp, KeyframeInterpolation3D::CubicSpline) {
                    let block = stride * 3;
                    let base = ki * block;
                    if base + block > values.len() {
                        break;
                    }
                    keyframes.push(TrackKeyframe3D {
                        time_sec: t,
                        in_tangent: Some(values[base..base + stride].to_vec()),
                        value: values[base + stride..base + 2 * stride].to_vec(),
                        out_tangent: Some(values[base + 2 * stride..base + block].to_vec()),
                        easing: Easing3D::Linear,
                    });
                } else {
                    let base = ki * stride;
                    if base + stride > values.len() {
                        break;
                    }
                    keyframes.push(TrackKeyframe3D {
                        time_sec: t,
                        value: values[base..base + stride].to_vec(),
                        in_tangent: None,
                        out_tangent: None,
                        easing: Easing3D::Linear,
                    });
                }
            }

            if !keyframes.is_empty() {
                let target_name = nodes
                    .get(node_idx)
                    .and_then(|n| n["name"].as_str())
                    .filter(|s| !s.trim().is_empty())
                    .map(ToOwned::to_owned)
                    .unwrap_or_else(|| format!("node_{node_idx}"));
                tracks.push(AnimationTrack3D {
                    target: target_name,
                    property,
                    interpolation: interp,
                    keyframes,
                });
            }
        }

        if !tracks.is_empty() {
            out_clips.push(AnimationClip3D {
                name: clip_name,
                duration_sec: max_dur,
                loop_mode: LoopMode3D::Loop,
                tracks,
            });
        }
    }
    Ok(out_clips)
}

/// Imports all glTF 2.0 `skins[]` skeletons (joint hierarchy, rest TRS, and `inverseBindMatrices`)
/// into native `Skeleton3D` structures!
pub fn import_glb_skeletons(bytes: &[u8]) -> ZStudioResult<Vec<Skeleton3D>> {
    let (root, bin) = unpack_glb_chunks(bytes)?;
    let accessors = root["accessors"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let buffer_views = root["bufferViews"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let nodes = root["nodes"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let skins = root["skins"].as_array().map(Vec::as_slice).unwrap_or(&[]);

    // Build reverse parent map across glTF nodes
    let mut node_parent = std::collections::HashMap::<usize, usize>::new();
    for (ni, node) in nodes.iter().enumerate() {
        if let Some(children) = node["children"].as_array() {
            for ch in children {
                if let Some(ci) = ch.as_u64().map(|v| v as usize) {
                    node_parent.insert(ci, ni);
                }
            }
        }
    }

    let mut out = Vec::new();
    for (si, skin) in skins.iter().enumerate() {
        let Some(joints_arr) = skin["joints"].as_array() else {
            continue;
        };
        let joint_node_ids: Vec<usize> = joints_arr
            .iter()
            .take(MAX_3D_BONES)
            .filter_map(|v| v.as_u64().map(|u| u as usize))
            .collect();
        if joint_node_ids.is_empty() {
            continue;
        }
        let node_to_bone: std::collections::HashMap<usize, usize> = joint_node_ids
            .iter()
            .enumerate()
            .map(|(bi, &ni)| (ni, bi))
            .collect();

        let mut bones = Vec::with_capacity(joint_node_ids.len());
        for (bi, &ni) in joint_node_ids.iter().enumerate() {
            let node = nodes.get(ni);
            let name = node
                .and_then(|n| n["name"].as_str())
                .filter(|s| !s.trim().is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("bone_{bi}"));
            let parent = node_parent
                .get(&ni)
                .and_then(|pni| node_to_bone.get(pni).copied());
            let (t, q, s) = node
                .map(parse_gltf_node_matrix)
                .unwrap_or(Mat4::IDENTITY)
                .decompose_trs();
            bones.push(Bone3D {
                name,
                parent,
                rest_position: t.to_array(),
                rest_rotation_deg: Mat4::quat_to_euler_deg(q),
                rest_scale: s.to_array(),
                ..Default::default()
            });
        }

        let mut inv_binds = Vec::new();
        if let Some(ibm_acc) = skin["inverseBindMatrices"].as_u64().map(|v| v as usize)
            && let Some((flat, comps)) =
                read_gltf_accessor_f32_flat(accessors, buffer_views, bin, ibm_acc)
            && comps == 16
        {
            for chunk in flat.chunks_exact(16).take(bones.len()) {
                let mut arr = [0.0_f32; 16];
                arr.copy_from_slice(chunk);
                inv_binds.push(arr);
            }
        }

        out.push(Skeleton3D {
            name: skin["name"]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| format!("skin_{si}")),
            bones,
            inverse_bind_matrices: inv_binds,
            ik_chains: Vec::new(),
        });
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
