//! Pure-Rust CAD & Manufacturing Exporters for ZStudio 3D (Zero External CAD/ZIP Crates):
//! - **3MF Core 1.2.3 (`.3mf`)**: OPC ZIP archive with millimeter scaling, multi-material colors,
//!   and 9-check 3D-Printing DFM (Design for Manufacturing) audit (`audit_3d_print_dfm`).
//! - **Analytic B-Rep STEP AP214 (`.step` / `.stp`)**: ISO 10303-21 `MANIFOLD_SOLID_BREP` with
//!   coplanar planar-face merging (so boxes export as 6 clean planar `ADVANCED_FACE`s!),
//!   deduplicated `CARTESIAN_POINT` / `VERTEX_POINT` / `EDGE_CURVE` topology.
//! - **Dimensioned 4-View Engineering Blueprint (`.svg`)**: 1200x900 Front / Right / Top / Iso
//!   technical drawing with silhouette + crease extraction, exact W×H×D callouts & title block.

use super::cad_ops::{DVec3, PolyMesh};
use super::csg_exact::simplify_coplanar_poly;
use super::geometry::RawMesh;
use super::invariants::{MeshInvariants, analyze_part_features, lint_assembly};
use super::math::linear_to_srgb_u8;
use super::{FlattenedScene3D, Scene3DStats};
use crate::error::{ZStudioError, ZStudioResult};
use flate2::Compression;
use flate2::write::DeflateEncoder;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::io::Write as _;
use zenko_zcraft::constants::DocumentTheme;

// ============================================================================
// Minimal Pure-Rust Deflate ZIP Archive Builder (For 3MF OPC Packaging)
// ============================================================================

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn build_zip_archive(entries: &[(&str, &[u8])]) -> ZStudioResult<Vec<u8>> {
    let mut out = Vec::new();
    let mut central = Vec::new();

    for &(name, raw) in entries {
        let name_bytes = name.as_bytes();
        let crc = crc32_ieee(raw);
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
        enc.write_all(raw)
            .map_err(|e| ZStudioError::encode(format!("3MF deflate write failed: {e}")))?;
        let compressed = enc
            .finish()
            .map_err(|e| ZStudioError::encode(format!("3MF deflate finish failed: {e}")))?;
        let local_offset = out.len() as u32;

        // Local file header (PK\x03\x04)
        out.extend_from_slice(&0x0403_4b50_u32.to_le_bytes());
        out.extend_from_slice(&20u16.to_le_bytes()); // version needed: 2.0
        out.extend_from_slice(&0u16.to_le_bytes()); // flags
        out.extend_from_slice(&8u16.to_le_bytes()); // method: Deflate
        out.extend_from_slice(&0u16.to_le_bytes()); // mod time
        out.extend_from_slice(&0u16.to_le_bytes()); // mod date
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
        out.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // extra len
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&compressed);

        // Central directory entry (PK\x01\x02)
        central.extend_from_slice(&0x0201_4b50_u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes()); // version made by
        central.extend_from_slice(&20u16.to_le_bytes()); // version needed
        central.extend_from_slice(&0u16.to_le_bytes()); // flags
        central.extend_from_slice(&8u16.to_le_bytes()); // Deflate
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
        central.extend_from_slice(&(raw.len() as u32).to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes()); // extra len
        central.extend_from_slice(&0u16.to_le_bytes()); // comment len
        central.extend_from_slice(&0u16.to_le_bytes()); // disk start
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attr
        central.extend_from_slice(&0u32.to_le_bytes()); // external attr
        central.extend_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);

    // End of central directory (PK\x05\x06)
    out.extend_from_slice(&0x0605_4b50_u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    Ok(out)
}

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

// ============================================================================
// 1. 3MF Core 1.2.3 Exporter & 9-Check 3D-Printing DFM Audit
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DfmCheckItem {
    pub id: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DfmPrintReport {
    pub printable: bool,
    pub unit_scale_mm: f32,
    pub dimensions_mm: [f32; 3],
    pub volume_cm3: f64,
    pub overhang_percent: f32,
    pub min_wall_mm: Option<f32>,
    pub checks: Vec<DfmCheckItem>,
    pub warnings: Vec<String>,
}

/// Runs 9 deterministic 3D-printing DFM checks (FDM 0.4mm nozzle, 220x220x250mm bed baseline).
pub fn audit_3d_print_dfm(flattened: &FlattenedScene3D, unit_scale_mm: f32) -> DfmPrintReport {
    let sc = unit_scale_mm.clamp(0.1, 1000.0);
    let real_meshes: Vec<&super::WorldMesh> = flattened
        .meshes
        .iter()
        .filter(|m| m.name != "studio_ground" && !m.indices.is_empty())
        .collect();
    let lint = lint_assembly(&flattened.meshes);

    let size_u = flattened.bounds_max.sub(flattened.bounds_min);
    let dims_mm = [size_u.x * sc, size_u.y * sc, size_u.z * sc];
    let min_y_world = flattened.bounds_min.y;

    let mut total_vol_mm3 = 0.0_f64;
    let mut total_area = 0.0_f64;
    let mut overhang_area = 0.0_f64;
    let mut base_area = 0.0_f64;
    let mut min_wall_mm: Option<f32> = None;
    let cos_45 = -(45.0_f64.to_radians().cos());
    let base_eps = (size_u.y * 0.02).max(1e-3);

    for m in &real_meshes {
        let feat = analyze_part_features(m);
        total_vol_mm3 += feat.invariants.signed_volume.max(0.0) * f64::from(sc).powi(3);
        if let Some(wt) = feat.wall_thickness {
            let wm = wt.min * sc;
            min_wall_mm = Some(min_wall_mm.map_or(wm, |cur| cur.min(wm)));
        }
        for &[i0, i1, i2] in &m.indices {
            let a = DVec3::from_f32(m.vertices[i0 as usize].pos);
            let b = DVec3::from_f32(m.vertices[i1 as usize].pos);
            let c = DVec3::from_f32(m.vertices[i2 as usize].pos);
            let cr = b.sub(a).cross(c.sub(a));
            let area = cr.length() * 0.5;
            if area < 1e-10 {
                continue;
            }
            let n = cr.scale(1.0 / (area * 2.0));
            total_area += area;
            let avg_y = ((a.y + b.y + c.y) / 3.0) as f32;
            if avg_y <= min_y_world + base_eps && n.y < -0.85 {
                base_area += area;
            } else if n.y < cos_45 && avg_y > min_y_world + base_eps {
                overhang_area += area;
            }
        }
    }

    let overhang_pct = if total_area > 1e-8 {
        ((overhang_area / total_area) * 100.0) as f32
    } else {
        0.0
    };
    let footprint_area = f64::from((size_u.x * size_u.z).max(1e-5));
    let base_ratio = base_area / footprint_area;
    let min_base_dim = dims_mm[0].min(dims_mm[2]).max(0.1);
    let aspect_ratio = dims_mm[1] / min_base_dim;
    let fits_bed = dims_mm[0] <= 220.0 && dims_mm[2] <= 220.0 && dims_mm[1] <= 250.0;
    let wall_ok = min_wall_mm.is_none_or(|w| w >= 0.8);

    let checks = vec![
        DfmCheckItem {
            id: "watertight".into(),
            passed: lint.all_watertight,
            detail: if lint.all_watertight {
                "all parts closed watertight".into()
            } else {
                "open boundary or non-manifold edges detected".into()
            },
        },
        DfmCheckItem {
            id: "outward_orientation".into(),
            passed: lint.inverted_parts == 0,
            detail: format!("{} inverted part(s)", lint.inverted_parts),
        },
        DfmCheckItem {
            id: "manifold_edges".into(),
            passed: lint.non_manifold_parts == 0,
            detail: format!("{} non-manifold part(s)", lint.non_manifold_parts),
        },
        DfmCheckItem {
            id: "min_volume".into(),
            passed: total_vol_mm3 >= 10.0,
            detail: format!("{:.2} cm3 ({:.1} mm3)", total_vol_mm3 / 1000.0, total_vol_mm3),
        },
        DfmCheckItem {
            id: "bed_envelope_220x220x250mm".into(),
            passed: fits_bed,
            detail: format!("{:.1} x {:.1} x {:.1} mm", dims_mm[0], dims_mm[1], dims_mm[2]),
        },
        DfmCheckItem {
            id: "min_wall_thickness_0.8mm".into(),
            passed: wall_ok,
            detail: min_wall_mm
                .map(|w| format!("min wall {w:.2} mm"))
                .unwrap_or_else(|| "n/a".into()),
        },
        DfmCheckItem {
            id: "overhangs_45deg".into(),
            passed: overhang_pct <= 18.0,
            detail: format!("{overhang_pct:.1}% surface area > 45 deg overhang"),
        },
        DfmCheckItem {
            id: "bed_adhesion_base".into(),
            passed: base_ratio >= 0.05,
            detail: format!("{:.1}% footprint contacts build plate", base_ratio * 100.0),
        },
        DfmCheckItem {
            id: "stability_aspect_ratio".into(),
            passed: aspect_ratio <= 6.0 && lint.disconnected_islands == 0,
            detail: format!(
                "H/base={aspect_ratio:.2}, disconnected_islands={}",
                lint.disconnected_islands
            ),
        },
    ];

    let warnings: Vec<String> = checks
        .iter()
        .filter(|c| !c.passed)
        .map(|c| format!("{}: {}", c.id, c.detail))
        .collect();
    let printable = lint.all_watertight && lint.non_manifold_parts == 0 && lint.inverted_parts == 0 && fits_bed;

    DfmPrintReport {
        printable,
        unit_scale_mm: sc,
        dimensions_mm: dims_mm,
        volume_cm3: total_vol_mm3 / 1000.0,
        overhang_percent: overhang_pct,
        min_wall_mm,
        checks,
        warnings,
    }
}

/// Exports a flattened 3D scene as a compliant millimeter `.3mf` OPC ZIP archive.
pub fn write_scene_to_3mf(
    flattened: &FlattenedScene3D,
    unit_scale_mm: f32,
) -> ZStudioResult<(Vec<u8>, Scene3DStats)> {
    let sc = unit_scale_mm.clamp(0.1, 1000.0);
    let content_types = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
</Types>
"#;
    let rels = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>
"#;

    let mut xml = String::with_capacity(flattened.total_triangles * 48 + 1024);
    xml.push_str(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02">
  <metadata name="Application">Zenko ZStudio 3D Engine</metadata>
  <resources>
    <basematerials id="1">
"#,
    );

    let real_meshes: Vec<&super::WorldMesh> = flattened
        .meshes
        .iter()
        .filter(|m| m.name != "studio_ground" && !m.indices.is_empty())
        .collect();
    for (idx, m) in real_meshes.iter().enumerate() {
        let r = linear_to_srgb_u8(m.material.base_color.x);
        let g = linear_to_srgb_u8(m.material.base_color.y);
        let b = linear_to_srgb_u8(m.material.base_color.z);
        let _ = writeln!(
            xml,
            "      <base name=\"{}\" displaycolor=\"#{r:02X}{g:02X}{b:02X}\"/>",
            xml_escape(&format!("mat_{idx}_{}", m.name))
        );
    }
    xml.push_str("    </basematerials>\n");

    let mut build_ids = Vec::with_capacity(real_meshes.len());
    for (idx, m) in real_meshes.iter().enumerate() {
        let obj_id = idx + 2;
        build_ids.push(obj_id);
        let _ = writeln!(
            xml,
            "    <object id=\"{obj_id}\" name=\"{}\" type=\"model\" pid=\"1\" pindex=\"{idx}\">\n      <mesh>\n        <vertices>",
            xml_escape(&m.name)
        );
        // Convert Y-up Zenko space -> Z-up 3MF millimeter space cleanly (`(x, -z, y)`)
        for v in &m.vertices {
            let x = v.pos.x * sc;
            let y = -v.pos.z * sc;
            let z = v.pos.y * sc;
            let _ = writeln!(xml, "          <vertex x=\"{x:.5}\" y=\"{y:.5}\" z=\"{z:.5}\"/>");
        }
        xml.push_str("        </vertices>\n        <triangles>\n");
        for &[a, b, c] in &m.indices {
            let _ = writeln!(xml, "          <triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\"/>");
        }
        xml.push_str("        </triangles>\n      </mesh>\n    </object>\n");
    }

    xml.push_str("  </resources>\n  <build>\n");
    for oid in build_ids {
        let _ = writeln!(xml, "    <item objectid=\"{oid}\"/>");
    }
    xml.push_str("  </build>\n</model>\n");

    let zip_bytes = build_zip_archive(&[
        ("[Content_Types].xml", content_types.as_bytes()),
        ("_rels/.rels", rels.as_bytes()),
        ("3D/3dmodel.model", xml.as_bytes()),
    ])?;
    Ok((zip_bytes, flattened.stats()))
}

// ============================================================================
// 2. Analytic B-Rep STEP AP214 (`ISO-10303-21`) Exporter
// ============================================================================

struct StepWriter {
    next_id: usize,
    lines: String,
}

impl StepWriter {
    fn new() -> Self {
        Self {
            next_id: 1,
            lines: String::with_capacity(16_384),
        }
    }

    fn emit(&mut self, body: &str) -> usize {
        let id = self.next_id;
        self.next_id += 1;
        let _ = writeln!(self.lines, "#{id} = {body};");
        id
    }

    fn point(&mut self, p: DVec3) -> usize {
        self.emit(&format!(
            "CARTESIAN_POINT('',({:.6},{:.6},{:.6}))",
            p.x, p.y, p.z
        ))
    }

    fn dir(&mut self, d: DVec3) -> usize {
        let n = d.normalize();
        self.emit(&format!(
            "DIRECTION('',({:.6},{:.6},{:.6}))",
            n.x, n.y, n.z
        ))
    }
}

/// Groups strictly coplanar adjacent triangles into maximal planar faces and extracts ordered
/// outer boundary vertex cycles so a cube exports as 6 clean planar B-Rep `ADVANCED_FACE`s!
fn extract_coplanar_brep_faces(poly: &PolyMesh) -> Vec<(DVec3, DVec3, Vec<u32>)> {
    let nf = poly.faces.len();
    if nf == 0 {
        return Vec::new();
    }
    let normals: Vec<DVec3> = (0..nf).map(|i| poly.face_normal(i)).collect();
    let cos_flat = 1.0 - 1e-5;

    let mut edge_adj: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (fi, f) in poly.faces.iter().enumerate() {
        for &(a, b) in &[
            (f.verts[0], f.verts[1]),
            (f.verts[1], f.verts[2]),
            (f.verts[2], f.verts[0]),
        ] {
            let key = if a < b { (a, b) } else { (b, a) };
            edge_adj.entry(key).or_default().push(fi);
        }
    }

    let mut visited = vec![false; nf];
    let mut regions = Vec::new();

    for start in 0..nf {
        if visited[start] {
            continue;
        }
        visited[start] = true;
        let seed_n = normals[start];
        let seed_p = poly.positions[poly.faces[start].verts[0] as usize];
        let mut stack = vec![start];
        let mut group = Vec::new();

        while let Some(fi) = stack.pop() {
            group.push(fi);
            let f = &poly.faces[fi];
            for &(a, b) in &[
                (f.verts[0], f.verts[1]),
                (f.verts[1], f.verts[2]),
                (f.verts[2], f.verts[0]),
            ] {
                let key = if a < b { (a, b) } else { (b, a) };
                if let Some(adj) = edge_adj.get(&key) {
                    for &nb in adj {
                        if !visited[nb] && normals[nb].dot(seed_n) >= cos_flat {
                            let np = poly.positions[poly.faces[nb].verts[0] as usize];
                            if np.sub(seed_p).dot(seed_n).abs() < 1e-4 {
                                visited[nb] = true;
                                stack.push(nb);
                            }
                        }
                    }
                }
            }
        }

        // Extract directed boundary edges (cancelling interior opposing half-edges inside the group)
        let mut half_edges: BTreeSet<(u32, u32)> = BTreeSet::new();
        for &fi in &group {
            let [a, b, c] = poly.faces[fi].verts;
            for (u, v) in [(a, b), (b, c), (c, a)] {
                if !half_edges.remove(&(v, u)) {
                    half_edges.insert((u, v));
                }
            }
        }

        // Chain directed boundary edges into simple closed polygon loop(s); fall back to triangles on holes
        let mut next_map: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for &(u, v) in &half_edges {
            next_map.entry(u).or_default().push(v);
        }
        let is_single_simple_loop = next_map.values().all(|v| v.len() == 1) && !half_edges.is_empty();
        if is_single_simple_loop {
            let mut remaining = half_edges.clone();
            let mut loops = Vec::new();
            while let Some(&(start_u, _)) = remaining.iter().next() {
                let mut loop_verts = Vec::new();
                let mut cur = start_u;
                let mut guard = remaining.len() + 2;
                while guard > 0 {
                    guard -= 1;
                    loop_verts.push(cur);
                    let Some(&nxt) = next_map.get(&cur).and_then(|v| v.first()) else {
                        break;
                    };
                    remaining.remove(&(cur, nxt));
                    cur = nxt;
                    if cur == start_u {
                        break;
                    }
                }
                if loop_verts.len() >= 3 {
                    loops.push(loop_verts);
                }
            }
            if loops.len() == 1 {
                regions.push((seed_p, seed_n, loops.remove(0)));
                continue;
            }
        }
        // Complex face with interior hole(s): emit exact individual triangles preserving full manifold closure
        for fi in group {
            let [a, b, c] = poly.faces[fi].verts;
            regions.push((poly.positions[a as usize], normals[fi], vec![a, b, c]));
        }
    }
    regions
}

/// Exports a flattened 3D scene as ISO 10303-21 AP214 `MANIFOLD_SOLID_BREP` `.step` CAD text.
pub fn write_scene_to_step(
    flattened: &FlattenedScene3D,
    model_name: &str,
    unit_scale_mm: f32,
) -> ZStudioResult<(String, Scene3DStats)> {
    let sc = f64::from(unit_scale_mm.clamp(0.1, 1000.0));
    let mut w = StepWriter::new();

    // Standard AP214 product & millimeter unit context
    let app_ctx = w.emit("APPLICATION_CONTEXT('automotive_design')");
    let _app_proto = w.emit(&format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app_ctx})"
    ));
    let prod_ctx = w.emit(&format!("PRODUCT_CONTEXT('',#{app_ctx},'mechanical')"));
    let safe_name = model_name.replace('\'', "");
    let prod = w.emit(&format!(
        "PRODUCT('{safe_name}','{safe_name}','',(#{prod_ctx}))"
    ));
    let pdf = w.emit(&format!("PRODUCT_DEFINITION_FORMATION('','',#{prod})"));
    let pd_ctx = w.emit(&format!(
        "PRODUCT_DEFINITION_CONTEXT('part definition',#{app_ctx},'design')"
    ));
    let pd = w.emit(&format!("PRODUCT_DEFINITION('design','',#{pdf},#{pd_ctx})"));
    let pds = w.emit(&format!("PRODUCT_DEFINITION_SHAPE('','',#{pd})"));
    let len_unit = w.emit("( LENGTH_UNIT() NAMED_UNIT(*) SI_UNIT(.MILLI.,.METRE.) )");
    let ang_unit = w.emit("( NAMED_UNIT(*) PLANE_ANGLE_UNIT() SI_UNIT($,.RADIAN.) )");
    let solid_unit = w.emit("( NAMED_UNIT(*) SI_UNIT($,.STERADIAN.) SOLID_ANGLE_UNIT() )");
    let unc = w.emit(&format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-05),#{len_unit},'distance_accuracy_value','confusion accuracy')"
    ));
    let geom_ctx = w.emit(&format!(
        "( GEOMETRIC_REPRESENTATION_CONTEXT(3) GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc})) GLOBAL_UNIT_ASSIGNED_CONTEXT((#{len_unit},#{ang_unit},#{solid_unit})) REPRESENTATION_CONTEXT('{safe_name}','3D') )"
    ));

    let mut solid_ids = Vec::new();

    for mesh in &flattened.meshes {
        if mesh.name == "studio_ground" || mesh.indices.is_empty() {
            continue;
        }
        let raw = RawMesh {
            vertices: mesh.vertices.clone(),
            indices: mesh.indices.clone(),
        };
        let poly = simplify_coplanar_poly(&PolyMesh::from_raw_mesh(&raw));
        let brep_faces = extract_coplanar_brep_faces(&poly);
        if brep_faces.is_empty() {
            continue;
        }

        // Emit deduplicated VERTEX_POINT entities in millimeter coordinates
        let mut vert_ids = Vec::with_capacity(poly.positions.len());
        for &p in &poly.positions {
            let pt_id = w.point(p.scale(sc));
            let vp_id = w.emit(&format!("VERTEX_POINT('',#{pt_id})"));
            vert_ids.push((pt_id, vp_id));
        }

        // Deduplicate undirected EDGE_CURVE entities (`(min, max) -> edge_curve_id`)
        let mut edge_curves: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        let mut adv_face_ids = Vec::with_capacity(brep_faces.len());

        for (origin, normal, loop_v) in brep_faces {
            let m = loop_v.len();
            if m < 3 {
                continue;
            }
            let mut oe_ids = Vec::with_capacity(m);
            for k in 0..m {
                let u = loop_v[k];
                let v = loop_v[(k + 1) % m];
                if u == v {
                    continue;
                }
                let (key, forward) = if u < v { ((u, v), true) } else { ((v, u), false) };
                let ec_id = if let Some(&existing) = edge_curves.get(&key) {
                    existing
                } else {
                    let pu = poly.positions[key.0 as usize].scale(sc);
                    let pv = poly.positions[key.1 as usize].scale(sc);
                    let dir = pv.sub(pu);
                    let d_id = w.dir(dir);
                    let vec_id = w.emit(&format!("VECTOR('',#{d_id},1.0)"));
                    let line_id = w.emit(&format!("LINE('',#{},#{vec_id})", vert_ids[key.0 as usize].0));
                    let ec = w.emit(&format!(
                        "EDGE_CURVE('',#{},#{},#{line_id},.T.)",
                        vert_ids[key.0 as usize].1, vert_ids[key.1 as usize].1
                    ));
                    edge_curves.insert(key, ec);
                    ec
                };
                let flag = if forward { ".T." } else { ".F." };
                let oe = w.emit(&format!("ORIENTED_EDGE('',*,*,#{ec_id},{flag})"));
                oe_ids.push(oe);
            }
            if oe_ids.len() < 3 {
                continue;
            }
            let oe_list = oe_ids
                .iter()
                .map(|id| format!("#{id}"))
                .collect::<Vec<_>>()
                .join(",");
            let el_id = w.emit(&format!("EDGE_LOOP('',({oe_list}))"));
            let fob_id = w.emit(&format!("FACE_OUTER_BOUND('',#{el_id},.T.)"));

            let ref_hint = if normal.y.abs() < 0.9 {
                DVec3::UP
            } else {
                DVec3::new(1.0, 0.0, 0.0)
            };
            let ref_dir = normal.cross(ref_hint).normalize();
            let orig_id = w.point(origin.scale(sc));
            let n_id = w.dir(normal);
            let r_id = w.dir(ref_dir);
            let ax_id = w.emit(&format!("AXIS2_PLACEMENT_3D('',#{orig_id},#{n_id},#{r_id})"));
            let plane_id = w.emit(&format!("PLANE('',#{ax_id})"));
            let af_id = w.emit(&format!("ADVANCED_FACE('',(#{fob_id}),#{plane_id},.T.)"));
            adv_face_ids.push(af_id);
        }

        if !adv_face_ids.is_empty() {
            let af_list = adv_face_ids
                .iter()
                .map(|id| format!("#{id}"))
                .collect::<Vec<_>>()
                .join(",");
            let cs_id = w.emit(&format!("CLOSED_SHELL('',({af_list}))"));
            let part_safe = mesh.name.replace('\'', "");
            let msb_id = w.emit(&format!("MANIFOLD_SOLID_BREP('{part_safe}',#{cs_id})"));
            solid_ids.push(msb_id);
        }
    }

    if !solid_ids.is_empty() {
        let s_list = solid_ids
            .iter()
            .map(|id| format!("#{id}"))
            .collect::<Vec<_>>()
            .join(",");
        let rep = w.emit(&format!(
            "ADVANCED_BREP_SHAPE_REPRESENTATION('{safe_name}',({s_list}),#{geom_ctx})"
        ));
        let _sdr = w.emit(&format!("SHAPE_DEFINITION_REPRESENTATION(#{pds},#{rep})"));
    }

    let mut step = String::with_capacity(w.lines.len() + 512);
    step.push_str("ISO-10303-21;\nHEADER;\n");
    let _ = writeln!(
        step,
        "FILE_DESCRIPTION(('Zenko ZStudio Analytic B-Rep CAD Export'),'2;1');"
    );
    let _ = writeln!(
        step,
        "FILE_NAME('{safe_name}.step','2026-01-01T00:00:00',('Zenko'),('Zenko ZStudio'),'Zenko ZStudio 3D','Zenko ZStudio','');"
    );
    step.push_str("FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n");
    step.push_str(&w.lines);
    step.push_str("ENDSEC;\nEND-ISO-10303-21;\n");

    Ok((step, flattened.stats()))
}

// ============================================================================
// 3. Dimensioned 4-View Engineering Blueprint `.svg` Generator (1200x900)
// ============================================================================

/// Generates a crisp 1200x900 dimensioned 4-view orthographic + isometric `.svg` engineering
/// blueprint styled cleanly with Zenko's active 60/30/10 theme (zero external crates).
pub fn write_blueprint_svg(
    flattened: &FlattenedScene3D,
    title: &str,
    theme: &DocumentTheme,
) -> (String, Scene3DStats) {
    let bg = format!("#{}", theme.page_bg.to_hex());
    let surface = format!("#{}", theme.surface.to_hex());
    let fg = format!("#{}", theme.ink_primary.to_hex());
    let muted = format!("#{}", theme.ink_muted.to_hex());
    let border = format!("#{}", theme.border.to_hex());
    let accent = format!("#{}", theme.accent.to_hex());

    let bmin = DVec3::from_f32(flattened.bounds_min);
    let bmax = DVec3::from_f32(flattened.bounds_max);
    let center = bmin.lerp(bmax, 0.5);
    let size = bmax.sub(bmin);
    let max_dim = size.x.max(size.y).max(size.z).max(1e-3);

    // Compute overall volume & watertight badge
    let mut total_vol = 0.0_f64;
    let mut all_wt = true;
    for m in &flattened.meshes {
        if m.name == "studio_ground" {
            continue;
        }
        let inv = MeshInvariants::compute_for_world_mesh(m);
        total_vol += inv.signed_volume.max(0.0);
        if !inv.watertight {
            all_wt = false;
        }
    }

    let mut svg = String::with_capacity(32_768);
    let _ = writeln!(
        svg,
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 900" width="1200" height="900">
  <rect width="1200" height="900" fill="{bg}"/>
  <rect x="18" y="18" width="1164" height="864" rx="10" fill="{surface}" stroke="{border}" stroke-width="1.5"/>
  <line x1="600" y1="18" x2="600" y2="792" stroke="{border}" stroke-width="1" stroke-dasharray="6 4"/>
  <line x1="18" y1="405" x2="1182" y2="405" stroke="{border}" stroke-width="1" stroke-dasharray="6 4"/>
  <line x1="18" y1="792" x2="1182" y2="792" stroke="{border}" stroke-width="1.5"/>"##
    );

    // 4 engineering views: (label, box_x, box_y, box_w, box_h, right_ax, up_ax, view_dir, dim_h_val, dim_v_val)
    let iso_v = DVec3::new(1.0, 0.75, 1.0).normalize();
    let iso_r = DVec3::UP.cross(iso_v).normalize();
    let iso_u = iso_v.cross(iso_r).normalize();

    let views: [(&str, f64, f64, f64, f64, DVec3, DVec3, DVec3, Option<(f64, &str)>, Option<(f64, &str)>); 4] = [
        (
            "FRONT (+Z)",
            28.0, 28.0, 562.0, 368.0,
            DVec3::new(1.0, 0.0, 0.0), DVec3::new(0.0, 1.0, 0.0), DVec3::new(0.0, 0.0, 1.0),
            Some((size.x, "W")), Some((size.y, "H")),
        ),
        (
            "RIGHT (+X)",
            610.0, 28.0, 562.0, 368.0,
            DVec3::new(0.0, 0.0, -1.0), DVec3::new(0.0, 1.0, 0.0), DVec3::new(1.0, 0.0, 0.0),
            Some((size.z, "D")), Some((size.y, "H")),
        ),
        (
            "TOP (+Y)",
            28.0, 415.0, 562.0, 368.0,
            DVec3::new(1.0, 0.0, 0.0), DVec3::new(0.0, 0.0, -1.0), DVec3::new(0.0, 1.0, 0.0),
            Some((size.x, "W")), Some((size.z, "D")),
        ),
        (
            "ISOMETRIC",
            610.0, 415.0, 562.0, 368.0,
            iso_r, iso_u, iso_v,
            None, None,
        ),
    ];

    let cos_crease = 28.0_f64.to_radians().cos();

    for (label, bx, by, bw, bh, ax_r, ax_u, view_dir, dim_h, dim_v) in views {
        let _ = writeln!(
            svg,
            r##"  <text x="{:.1}" y="{:.1}" fill="{muted}" font-family="monospace" font-size="12" font-weight="600" letter-spacing="1.2">{label}</text>"##,
            bx + 14.0,
            by + 22.0
        );

        let scale = (bw.min(bh) * 0.62) / (max_dim * 1.15);
        let cx = bx + bw * 0.5;
        let cy = by + bh * 0.52;

        let mut min_px = f64::INFINITY;
        let mut max_px = f64::NEG_INFINITY;
        let mut min_py = f64::INFINITY;
        let mut max_py = f64::NEG_INFINITY;
        // Deduplicate undirected projected 2D segments quantized to 0.1px and drop zero-length edges
        let mut dedup_segs: BTreeMap<((i32, i32), (i32, i32)), (f64, f64, f64, f64, bool)> =
            BTreeMap::new();

        for m in &flattened.meshes {
            if m.name == "studio_ground" || m.indices.is_empty() {
                continue;
            }
            let raw = RawMesh {
                vertices: m.vertices.clone(),
                indices: m.indices.clone(),
            };
            let poly = PolyMesh::from_raw_mesh(&raw);
            let f_norms: Vec<DVec3> = (0..poly.faces.len()).map(|i| poly.face_normal(i)).collect();
            let mut edge_adj: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
            for (fi, f) in poly.faces.iter().enumerate() {
                for &(a, b) in &[
                    (f.verts[0], f.verts[1]),
                    (f.verts[1], f.verts[2]),
                    (f.verts[2], f.verts[0]),
                ] {
                    let key = if a < b { (a, b) } else { (b, a) };
                    edge_adj.entry(key).or_default().push(fi);
                }
            }
            for (&(u, v), adj) in &edge_adj {
                let is_boundary = adj.len() == 1;
                let is_crease = adj.len() == 2 && f_norms[adj[0]].dot(f_norms[adj[1]]) < cos_crease;
                let is_silhouette = adj.len() == 2
                    && (f_norms[adj[0]].dot(view_dir) >= 0.0)
                        != (f_norms[adj[1]].dot(view_dir) >= 0.0);
                if !(is_boundary || is_crease || is_silhouette) {
                    continue;
                }
                let pu = poly.positions[u as usize].sub(center);
                let pv = poly.positions[v as usize].sub(center);
                let x0 = cx + pu.dot(ax_r) * scale;
                let y0 = cy - pu.dot(ax_u) * scale;
                let x1 = cx + pv.dot(ax_r) * scale;
                let y1 = cy - pv.dot(ax_u) * scale;
                min_px = min_px.min(x0).min(x1);
                max_px = max_px.max(x0).max(x1);
                min_py = min_py.min(y0).min(y1);
                max_py = max_py.max(y0).max(y1);
                if (x1 - x0).hypot(y1 - y0) < 0.25 {
                    continue;
                }
                let q0 = ((x0 * 10.0).round() as i32, (y0 * 10.0).round() as i32);
                let q1 = ((x1 * 10.0).round() as i32, (y1 * 10.0).round() as i32);
                if q0 == q1 {
                    continue;
                }
                let key = if q0 <= q1 { (q0, q1) } else { (q1, q0) };
                let bold = is_silhouette || is_boundary;
                dedup_segs
                    .entry(key)
                    .and_modify(|entry| entry.4 |= bold)
                    .or_insert((x0, y0, x1, y1, bold));
            }
        }

        // Draw crisp crease lines first, then bold silhouette outlines on top
        let mut segs: Vec<(f64, f64, f64, f64, bool)> = dedup_segs.into_values().collect();
        segs.sort_by_key(|s| s.4);
        for &(x0, y0, x1, y1, bold) in &segs {
            let (col, sw) = if bold { (fg.as_str(), 1.5) } else { (muted.as_str(), 0.85) };
            let _ = writeln!(
                svg,
                r##"  <line x1="{x0:.1}" y1="{y0:.1}" x2="{x1:.1}" y2="{y1:.1}" stroke="{col}" stroke-width="{sw}" stroke-linecap="round"/>"##
            );
        }

        // Exact architectural dimension callouts (W, H, D)
        if min_px.is_finite() {
            if let Some((val, tag)) = dim_h {
                let dy = (max_py + 22.0).min(by + bh - 12.0);
                let _ = writeln!(
                    svg,
                    r##"  <line x1="{min_px:.1}" y1="{dy:.1}" x2="{max_px:.1}" y2="{dy:.1}" stroke="{accent}" stroke-width="1.2"/>
  <line x1="{min_px:.1}" y1="{:.1}" x2="{min_px:.1}" y2="{:.1}" stroke="{accent}" stroke-width="1.2"/>
  <line x1="{max_px:.1}" y1="{:.1}" x2="{max_px:.1}" y2="{:.1}" stroke="{accent}" stroke-width="1.2"/>
  <text x="{:.1}" y="{:.1}" fill="{accent}" text-anchor="middle" font-family="monospace" font-size="11" font-weight="600">{tag} = {val:.3}</text>"##,
                    dy - 5.0,
                    dy + 5.0,
                    dy - 5.0,
                    dy + 5.0,
                    0.5 * (min_px + max_px),
                    dy + 14.0
                );
            }
            if let Some((val, tag)) = dim_v {
                let dx = (max_px + 22.0).min(bx + bw - 48.0);
                let _ = writeln!(
                    svg,
                    r##"  <line x1="{dx:.1}" y1="{min_py:.1}" x2="{dx:.1}" y2="{max_py:.1}" stroke="{accent}" stroke-width="1.2"/>
  <line x1="{:.1}" y1="{min_py:.1}" x2="{:.1}" y2="{min_py:.1}" stroke="{accent}" stroke-width="1.2"/>
  <line x1="{:.1}" y1="{max_py:.1}" x2="{:.1}" y2="{max_py:.1}" stroke="{accent}" stroke-width="1.2"/>
  <text x="{:.1}" y="{:.1}" fill="{accent}" font-family="monospace" font-size="11" font-weight="600">{tag}={val:.3}</text>"##,
                    dx - 5.0,
                    dx + 5.0,
                    dx - 5.0,
                    dx + 5.0,
                    dx + 7.0,
                    0.5 * (min_py + max_py) + 4.0
                );
            }
        }
    }

    // Engineering Title Block (bottom bar)
    let wt_label = if all_wt { "WATERTIGHT MANIFOLD" } else { "OPEN SHELL" };
    let _ = writeln!(
        svg,
        r##"  <text x="36" y="832" fill="{fg}" font-family="monospace" font-size="18" font-weight="700">{}</text>
  <text x="36" y="858" fill="{muted}" font-family="monospace" font-size="12">ZENKO ZSTUDIO 3D BLUEPRINT · {} PARTS · {} TRIS · VOL {:.4} · {wt_label}</text>
  <text x="1164" y="834" fill="{accent}" text-anchor="end" font-family="monospace" font-size="14" font-weight="700">W {:.3} × H {:.3} × D {:.3}</text>
  <text x="1164" y="858" fill="{muted}" text-anchor="end" font-family="monospace" font-size="11">ORTHOGRAPHIC 3RD-ANGLE + ISOMETRIC</text>
</svg>"##,
        xml_escape(title),
        flattened.meshes.len(),
        flattened.total_triangles,
        total_vol,
        size.x,
        size.y,
        size.z
    );

    (svg, flattened.stats())
}
