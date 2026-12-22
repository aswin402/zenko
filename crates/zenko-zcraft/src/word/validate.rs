//! Deterministic OOXML `.docx` structural & QA validator (zero external tools).

use crate::error::ZCraftResult;
use crate::ooxml::{OoxmlArchiveView, XmlEvent, scan_xml_events};
use crate::ooxml_schema::{OoxmlSchemaFault, audit_ooxml_schema};
use crate::word::inspect::inspect_docx_from_archive;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocxValidationReport {
    pub valid: bool,
    pub entry_count: usize,
    pub paragraph_count: usize,
    pub table_count: usize,
    pub tracked_insertions: usize,
    pub tracked_deletions: usize,
    pub comment_count: usize,
    pub unresolved_placeholders: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schema_faults: Vec<OoxmlSchemaFault>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

const REQUIRED_DOCX_PARTS: &[&str] = &["[Content_Types].xml", "_rels/.rels", "word/document.xml"];

pub fn validate_docx_bytes(bytes: &[u8]) -> ZCraftResult<DocxValidationReport> {
    let archive = OoxmlArchiveView::from_bytes(bytes)?;
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    for &part in REQUIRED_DOCX_PARTS {
        if !archive.contains(part) {
            errors.push(format!("Missing required OOXML part `{part}`."));
        }
    }

    // Verify deterministic XML tag stack balance on main document & comments
    for part in ["word/document.xml", "word/comments.xml", "word/styles.xml"] {
        if archive.contains(part)
            && let Ok(xml) = archive.read_entry_utf8(part)
            && let Err(msg) = check_xml_tag_balance(&xml)
        {
            errors.push(format!("Malformed XML in `{part}`: {msg}"));
        }
    }

    let summary = inspect_docx_from_archive(&archive, bytes.len() as u64, None)?;
    let mut unresolved = Vec::new();
    if let Some(raw) = summary.doc.raw_text.as_deref() {
        collect_placeholders(raw, &mut unresolved);
    }
    for part in summary
        .header_parts
        .iter()
        .chain(summary.footer_parts.iter())
    {
        if let Ok(xml) = archive.read_entry_utf8(part) {
            collect_placeholders(&xml, &mut unresolved);
        }
    }

    if !unresolved.is_empty() {
        warnings.push(format!(
            "Detected {} unresolved template placeholder(s): {}",
            unresolved.len(),
            unresolved.join(", ")
        ));
    }
    if summary.paragraph_count == 0 && summary.table_count == 0 {
        warnings.push("Document body contains 0 paragraphs and 0 tables.".to_string());
    }

    let schema_report = audit_ooxml_schema(&archive, "docx");
    for f in &schema_report.faults {
        errors.push(format!("[{}] {} ({}): {}", f.part, f.path, format!("{:?}", f.kind), f.description));
    }

    Ok(DocxValidationReport {
        valid: errors.is_empty(),
        entry_count: archive.entry_names().len(),
        paragraph_count: summary.paragraph_count,
        table_count: summary.table_count,
        tracked_insertions: summary.tracked_insertions,
        tracked_deletions: summary.tracked_deletions,
        comment_count: summary.comment_count,
        unresolved_placeholders: unresolved,
        schema_faults: schema_report.faults,
        errors,
        warnings,
    })
}

fn check_xml_tag_balance(xml: &str) -> Result<(), String> {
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
            if !token.contains('\n') && !token.contains('<') && !out.contains(&token) && out.len() < 16 {
                out.push(token);
            }
            i += 2 + end_rel + 2;
            continue;
        }
        i += 1;
    }
}
