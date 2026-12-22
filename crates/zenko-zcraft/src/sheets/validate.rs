//! Deterministic `.xlsx` workbook structural, XML tag-balance & formula-error QA validator.

use crate::error::ZCraftResult;
use crate::ooxml::{OoxmlArchiveView, XmlEvent, scan_xml_events};
use crate::ooxml_schema::{OoxmlSchemaFault, audit_ooxml_schema};
use crate::sheets::formula::{FormulaCheckReport, evaluate_workbook_formulas};
use crate::sheets::inspect::parse_xlsx_from_archive;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxValidationReport {
    pub valid: bool,
    pub sheet_count: usize,
    pub entry_count: usize,
    pub formula_report: FormulaCheckReport,
    pub unresolved_placeholders: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub schema_faults: Vec<OoxmlSchemaFault>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

const REQUIRED_XLSX_PARTS: &[&str] = &["[Content_Types].xml", "_rels/.rels", "xl/workbook.xml"];

pub fn validate_xlsx_bytes(bytes: &[u8]) -> ZCraftResult<XlsxValidationReport> {
    let archive = OoxmlArchiveView::from_bytes(bytes)?;
    let mut errors = Vec::new();
    let mut warnings = Vec::new();

    for &part in REQUIRED_XLSX_PARTS {
        if !archive.contains(part) {
            errors.push(format!("Missing required OOXML part `{part}`."));
        }
    }

    for part in archive.entry_names() {
        if part.ends_with(".xml")
            && (part == "xl/workbook.xml" || part.starts_with("xl/worksheets/"))
            && let Ok(xml) = archive.read_entry_utf8(part)
            && let Err(msg) = check_xml_balance(&xml)
        {
            errors.push(format!("Malformed XML in `{part}`: {msg}"));
        }
    }

    let mut wb = parse_xlsx_from_archive(&archive)?;
    let sheet_count = wb.sheets.len();
    if sheet_count == 0 {
        errors.push("Workbook contains 0 worksheets.".to_string());
    }

    let mut unresolved = Vec::new();
    for sheet in &wb.sheets {
        for cell in sheet.cells.values() {
            if let crate::sheets::model::CellValue::Text(ref s) = cell.value {
                collect_placeholders(s, &mut unresolved);
            }
        }
    }
    if !unresolved.is_empty() {
        warnings.push(format!(
            "Detected {} unresolved template placeholder(s): {}",
            unresolved.len(),
            unresolved.join(", ")
        ));
    }

    let formula_report = evaluate_workbook_formulas(&mut wb, false);
    for diag in &formula_report.errors {
        errors.push(format!(
            "Formula error at {} (`{}`): {} ({})",
            diag.cell_ref,
            diag.formula,
            diag.evaluated.display_string(),
            diag.detail.as_deref().unwrap_or("evaluation failed")
        ));
    }
    if formula_report.stale_cache_count > 0 {
        warnings.push(format!(
            "{} formula cell(s) have stale cached values; run `edit_xlsx` or recalculate.",
            formula_report.stale_cache_count
        ));
    }

    let schema_report = audit_ooxml_schema(&archive, "xlsx");
    for f in &schema_report.faults {
        errors.push(format!("[{}] {} ({}): {}", f.part, f.path, format!("{:?}", f.kind), f.description));
    }

    Ok(XlsxValidationReport {
        valid: errors.is_empty(),
        sheet_count,
        entry_count: archive.entry_names().len(),
        formula_report,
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
