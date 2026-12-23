//! Deeper ECMA-376 Open Packaging Conventions (OPC) & OOXML schema integrity linter.
//!
//! Catches the exact structural defects that trigger Microsoft Word/Excel/PowerPoint
//! *"We found a problem with some content"* repair dialogs:
//! - Dangling internal `.rels` `Target` references (resolved per OPC base-part rules)
//! - Duplicate `Relationship Id`s inside any `.rels` manifest
//! - `[Content_Types].xml` missing required `rels`/`xml`/media `Default` extensions or dangling `<Override PartName>` entries
//! - Duplicate structural IDs (DOCX `<w:comment w:id>`, XLSX `<sheet sheetId>` / sheet names, PPTX `<p:sldId id>` and per-slide `<p:cNvPr id>`)

use crate::constants::{OOXML_MEDIA_EXTENSIONS, OOXML_REQUIRED_DEFAULT_EXTS};
use crate::ooxml::{OoxmlRead, XmlEvent, scan_xml_events};
use crate::word::inspect::{extract_xml_attr, local_name};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OoxmlFaultKind {
    CorruptContainer,
    DanglingRelationship,
    DuplicateRelationshipId,
    MissingContentTypeDefault,
    DanglingContentTypeOverride,
    DuplicateStructuralId,
    DuplicateSheetName,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OoxmlSchemaFault {
    pub kind: OoxmlFaultKind,
    pub part: String,
    pub path: String,
    pub description: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OoxmlSchemaReport {
    pub schema_valid: bool,
    pub rels_checked: usize,
    pub overrides_checked: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faults: Vec<OoxmlSchemaFault>,
}

/// Runs deterministic OPC + OOXML manifest, relationship, and duplicate-ID checks over any
/// `OoxmlRead` archive (owned `OoxmlArchive` or zero-copy `OoxmlArchiveView`).
pub fn audit_ooxml_schema<A: OoxmlRead>(archive: &A, format_ext: &str) -> OoxmlSchemaReport {
    let mut faults = Vec::new();
    let mut rels_checked = 0usize;
    let mut overrides_checked = 0usize;

    let all_entries: HashSet<&str> = archive
        .entry_names()
        .into_iter()
        .map(String::as_str)
        .collect();

    // 1. Audit `[Content_Types].xml`
    if let Ok(ct_xml) = archive.read_entry_utf8("[Content_Types].xml") {
        let mut defaults: BTreeSet<String> = BTreeSet::new();
        for ev in scan_xml_events(&ct_xml) {
            if let XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } = ev {
                match local_name(name) {
                    "Default" => {
                        if let Some(ext) = extract_xml_attr(attrs_raw, "Extension") {
                            defaults.insert(ext.to_ascii_lowercase());
                        }
                    }
                    "Override" => {
                        overrides_checked += 1;
                        if let Some(part_name) = extract_xml_attr(attrs_raw, "PartName") {
                            let norm = part_name.trim_start_matches('/');
                            if !all_entries.contains(norm) {
                                faults.push(OoxmlSchemaFault {
                                    kind: OoxmlFaultKind::DanglingContentTypeOverride,
                                    part: "[Content_Types].xml".into(),
                                    path: format!("/Types/Override[@PartName='{part_name}']"),
                                    description: format!(
                                        "Content-Types override references missing package part `{norm}`."
                                    ),
                                });
                            }
                        }
                    }
                    _ => {}
                }
            }
        }

        for &req in OOXML_REQUIRED_DEFAULT_EXTS {
            if !defaults.contains(req) {
                faults.push(OoxmlSchemaFault {
                    kind: OoxmlFaultKind::MissingContentTypeDefault,
                    part: "[Content_Types].xml".into(),
                    path: format!("/Types/Default[@Extension='{req}']"),
                    description: format!(
                        "`[Content_Types].xml` is missing required `<Default Extension=\"{req}\"/>`."
                    ),
                });
            }
        }

        // Check media binary assets have a matching Default extension via centralized table
        let mut checked_media_exts: BTreeSet<String> = BTreeSet::new();
        for &entry in &all_entries {
            if entry.contains("/media/")
                && let Some((_, ext)) = entry.rsplit_once('.')
            {
                let low = ext.to_ascii_lowercase();
                if OOXML_MEDIA_EXTENSIONS.contains(&low.as_str())
                    && checked_media_exts.insert(low.clone())
                    && !defaults.contains(&low)
                {
                    faults.push(OoxmlSchemaFault {
                        kind: OoxmlFaultKind::MissingContentTypeDefault,
                        part: "[Content_Types].xml".into(),
                        path: format!("/Types/Default[@Extension='{low}']"),
                        description: format!(
                            "Archive contains media file `{entry}` but `[Content_Types].xml` lacks `<Default Extension=\"{low}\"/>`."
                        ),
                    });
                }
            }
        }
    }

    // 2. Audit EVERY `.rels` relationship manifest for duplicate IDs & dangling internal targets
    let rels_parts: Vec<String> = archive
        .entry_names()
        .into_iter()
        .filter(|n| n.ends_with(".rels"))
        .cloned()
        .collect();

    for rels_part in &rels_parts {
        let Ok(xml) = archive.read_entry_utf8(rels_part) else {
            continue;
        };
        let base_dir = opc_base_dir_for_rels(rels_part);
        let mut seen_ids: HashSet<String> = HashSet::new();

        for ev in scan_xml_events(&xml) {
            if let XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } = ev
                && local_name(name) == "Relationship"
            {
                rels_checked += 1;
                if let Some(id) = extract_xml_attr(attrs_raw, "Id")
                    && !seen_ids.insert(id.clone())
                {
                    faults.push(OoxmlSchemaFault {
                        kind: OoxmlFaultKind::DuplicateRelationshipId,
                        part: rels_part.clone(),
                        path: format!("/Relationships/Relationship[@Id='{id}']"),
                        description: format!("Duplicate Relationship Id `{id}` inside `{rels_part}`."),
                    });
                }

                let is_external = extract_xml_attr(attrs_raw, "TargetMode")
                    .as_deref()
                    .is_some_and(|m| m.eq_ignore_ascii_case("External"));
                if is_external {
                    continue;
                }
                if let Some(target) = extract_xml_attr(attrs_raw, "Target") {
                    if target.starts_with("http://")
                        || target.starts_with("https://")
                        || target.starts_with("mailto:")
                        || target.starts_with('#')
                    {
                        continue;
                    }
                    let resolved = resolve_opc_target(&base_dir, &target);
                    if !all_entries.contains(resolved.as_str()) {
                        faults.push(OoxmlSchemaFault {
                            kind: OoxmlFaultKind::DanglingRelationship,
                            part: rels_part.clone(),
                            path: format!("/Relationships/Relationship[@Target='{target}']"),
                            description: format!(
                                "Relationship `{target}` in `{rels_part}` resolves to missing part `{resolved}`."
                            ),
                        });
                    }
                }
            }
        }
    }

    // 3. Format-specific structural duplicate-ID checks
    match format_ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
        "docx" => audit_docx_ids(archive, &mut faults),
        "xlsx" => audit_xlsx_ids(archive, &mut faults),
        "pptx" => audit_pptx_ids(archive, &mut faults),
        _ => {}
    }

    OoxmlSchemaReport {
        schema_valid: faults.is_empty(),
        rels_checked,
        overrides_checked,
        faults,
    }
}

fn audit_docx_ids<A: OoxmlRead>(archive: &A, faults: &mut Vec<OoxmlSchemaFault>) {
    if let Ok(xml) = archive.read_entry_utf8("word/comments.xml") {
        let mut ids: HashSet<String> = HashSet::new();
        for ev in scan_xml_events(&xml) {
            if let XmlEvent::StartTag { name, attrs_raw } = ev
                && local_name(name) == "comment"
                && let Some(id) = extract_xml_attr(attrs_raw, "w:id")
                    .or_else(|| extract_xml_attr(attrs_raw, "id"))
                && !ids.insert(id.clone())
            {
                faults.push(OoxmlSchemaFault {
                    kind: OoxmlFaultKind::DuplicateStructuralId,
                    part: "word/comments.xml".into(),
                    path: format!("/w:comments/w:comment[@w:id='{id}']"),
                    description: format!("Duplicate Word comment id `{id}`."),
                });
            }
        }
    }
}

fn audit_xlsx_ids<A: OoxmlRead>(archive: &A, faults: &mut Vec<OoxmlSchemaFault>) {
    if let Ok(xml) = archive.read_entry_utf8("xl/workbook.xml") {
        let mut sheet_ids: HashSet<String> = HashSet::new();
        let mut sheet_names: HashSet<String> = HashSet::new();
        for ev in scan_xml_events(&xml) {
            if let XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } = ev
                && local_name(name) == "sheet"
            {
                if let Some(sid) = extract_xml_attr(attrs_raw, "sheetId")
                    && !sheet_ids.insert(sid.clone())
                {
                    faults.push(OoxmlSchemaFault {
                        kind: OoxmlFaultKind::DuplicateStructuralId,
                        part: "xl/workbook.xml".into(),
                        path: format!("/workbook/sheets/sheet[@sheetId='{sid}']"),
                        description: format!("Duplicate worksheet sheetId `{sid}`."),
                    });
                }
                if let Some(sname) = extract_xml_attr(attrs_raw, "name") {
                    let key = sname.to_ascii_lowercase();
                    if !sheet_names.insert(key) {
                        faults.push(OoxmlSchemaFault {
                            kind: OoxmlFaultKind::DuplicateSheetName,
                            part: "xl/workbook.xml".into(),
                            path: format!("/workbook/sheets/sheet[@name='{sname}']"),
                            description: format!("Duplicate worksheet name `{sname}` (case-insensitive collision)."),
                        });
                    }
                }
            }
        }
    }
}

fn audit_pptx_ids<A: OoxmlRead>(archive: &A, faults: &mut Vec<OoxmlSchemaFault>) {
    if let Ok(xml) = archive.read_entry_utf8("ppt/presentation.xml") {
        let mut sld_ids: HashSet<String> = HashSet::new();
        for ev in scan_xml_events(&xml) {
            if let XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } = ev
                && local_name(name) == "sldId"
                && let Some(id) = extract_xml_attr(attrs_raw, "id")
                && !sld_ids.insert(id.clone())
            {
                faults.push(OoxmlSchemaFault {
                    kind: OoxmlFaultKind::DuplicateStructuralId,
                    part: "ppt/presentation.xml".into(),
                    path: format!("/p:presentation/p:sldIdLst/p:sldId[@id='{id}']"),
                    description: format!("Duplicate slide id `{id}` in `ppt/presentation.xml`."),
                });
            }
        }
    }

    let slide_parts: Vec<String> = archive
        .entry_names()
        .into_iter()
        .filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml"))
        .map(ToOwned::to_owned)
        .collect();
    for sp in slide_parts {
        if let Ok(xml) = archive.read_entry_utf8(&sp) {
            let mut shape_ids: HashSet<String> = HashSet::new();
            for ev in scan_xml_events(&xml) {
                if let XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } = ev
                    && local_name(name) == "cNvPr"
                    && let Some(id) = extract_xml_attr(attrs_raw, "id")
                    && !shape_ids.insert(id.clone())
                {
                    faults.push(OoxmlSchemaFault {
                        kind: OoxmlFaultKind::DuplicateStructuralId,
                        part: sp.clone(),
                        path: format!("//p:cNvPr[@id='{id}']"),
                        description: format!("Duplicate DrawingML shape id `{id}` inside `{sp}`."),
                    });
                }
            }
        }
    }
}

/// Computes the OPC base directory for a `.rels` file:
/// - `_rels/.rels` -> `""`
/// - `ppt/_rels/presentation.xml.rels` -> `"ppt"`
/// - `ppt/slides/_rels/slide1.xml.rels` -> `"ppt/slides"`
fn opc_base_dir_for_rels(rels_path: &str) -> String {
    if let Some((prefix, _)) = rels_path.rsplit_once("/_rels/") {
        prefix.to_string()
    } else {
        String::new()
    }
}

/// Resolves an OPC relative/rooted `Target` against `base_dir` cleanly without touching disk.
fn resolve_opc_target(base_dir: &str, target: &str) -> String {
    let clean_target = target.split('#').next().unwrap_or(target);
    let mut segments: Vec<&str> = Vec::new();
    if !clean_target.starts_with('/') && !base_dir.is_empty() {
        for seg in base_dir.split('/') {
            if !seg.is_empty() {
                segments.push(seg);
            }
        }
    }
    for seg in clean_target.trim_start_matches('/').split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    segments.join("/")
}
