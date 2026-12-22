//! Deterministic `.pptx` structural, XML tag-balance, unresolved-placeholder, and
//! TrueType font-metric bounding-box overflow / AABB shape overlap QA validator.

use crate::error::ZCraftResult;
use crate::fonts::FontBundle;
use crate::ooxml::{OoxmlArchiveView, XmlEvent, scan_xml_events};
use crate::ooxml_schema::{OoxmlSchemaFault, audit_ooxml_schema};
use crate::slides::inspect::parse_pptx_from_archive;
use crate::slides::layout_solver::{SlideLayoutAudit, audit_deck_layout};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PptxValidationReport {
    pub valid: bool,
    pub slide_count: usize,
    pub entry_count: usize,
    pub layout_audit: SlideLayoutAudit,
    pub unresolved_placeholders: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schema_faults: Vec<OoxmlSchemaFault>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

const REQUIRED_PPTX_PARTS: &[&str] = &["[Content_Types].xml", "_rels/.rels", "ppt/presentation.xml"];

pub fn validate_pptx_bytes(bytes: &[u8]) -> ZCraftResult<PptxValidationReport> {
    let archive = OoxmlArchiveView::from_bytes(bytes)?;
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    for &part in REQUIRED_PPTX_PARTS {
        if !archive.contains(part) {
            errors.push(format!("Missing required OOXML part `{part}`."));
        }
    }

    for part in archive.entry_names() {
        if part.ends_with(".xml")
            && (part == "ppt/presentation.xml"
                || part.starts_with("ppt/slides/slide")
                || part.starts_with("ppt/notesSlides/notesSlide"))
            && let Ok(xml) = archive.read_entry_utf8(part)
            && let Err(msg) = check_xml_balance(&xml)
        {
            errors.push(format!("Malformed XML in `{part}`: {msg}"));
        }
    }

    let deck = parse_pptx_from_archive(&archive)?;
    let slide_count = deck.slides.len();
    if slide_count == 0 {
        errors.push("Presentation contains 0 slides.".to_string());
    }

    let mut unresolved = Vec::new();
    for slide in &deck.slides {
        for shape in &slide.shapes {
            for p in &shape.paragraphs {
                collect_placeholders(p, &mut unresolved);
            }
        }
        if let Some(ref notes) = slide.notes {
            collect_placeholders(notes, &mut unresolved);
        }
    }
    if !unresolved.is_empty() {
        warnings.push(format!(
            "Detected {} unresolved template placeholder(s): {}",
            unresolved.len(),
            unresolved.join(", ")
        ));
    }

    let fonts = FontBundle::load_system()?;
    let layout_audit = audit_deck_layout(&deck, &fonts);
    for ov in &layout_audit.overflows {
        warnings.push(ov.recommendation.clone());
    }
    for ol in &layout_audit.overlaps {
        warnings.push(format!(
            "Overlapping text shapes on slide {}: `{}` overlaps `{}` ({:.1} pt²).",
            ol.slide_index + 1,
            ol.shape_a,
            ol.shape_b,
            ol.overlap_area_pt2
        ));
    }

    let schema_report = audit_ooxml_schema(&archive, "pptx");
    for f in &schema_report.faults {
        errors.push(format!("[{}] {} ({}): {}", f.part, f.path, format!("{:?}", f.kind), f.description));
    }

    Ok(PptxValidationReport {
        valid: errors.is_empty(),
        slide_count,
        entry_count: archive.entry_names().len(),
        layout_audit,
        unresolved_placeholders: unresolved,
        schema_faults: schema_report.faults,
        errors,
        warnings,
    })
}

fn check_xml_balance(xml: &str) -> Result<(), String> {
    let mut stack: Vec<&str> = Vec::new();
    for ev in scan_xml_events(xml) {
        match ev {
            XmlEvent::StartTag { name, .. } => stack.push(name),
            XmlEvent::EndTag { name } => match stack.pop() {
                Some(open) if open == name => {}
                Some(open) => {
                    return Err(format!("mismatched closing tag `</{name}>` for `<{open}>`"));
                }
                None => return Err(format!("unexpected closing tag `</{name}>`")),
            },
            XmlEvent::EmptyTag { .. } | XmlEvent::Text(_) => {}
        }
    }
    if let Some(unclosed) = stack.last() {
        return Err(format!("unclosed tag `<{unclosed}>`"));
    }
    Ok(())
}

fn collect_placeholders(text: &str, out: &mut Vec<String>) {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i + 3 < bytes.len() {
        if bytes[i] == b'{'
            && bytes[i + 1] == b'{'
            && let Some(end_rel) = text[i + 2..].find("}}")
            && end_rel > 0
            && end_rel <= 48
        {
            let token = text[i..i + 2 + end_rel + 2].trim().to_string();
            if !token.contains('\n') && !out.contains(&token) && out.len() < 16 {
                out.push(token);
            }
            i += 2 + end_rel + 2;
            continue;
        }
        i += 1;
    }
}
