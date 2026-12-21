//! Deterministic PDF structural & PDF/A compliance validator (zero external tools).

use crate::error::{ZCraftError, ZCraftResult};
use lopdf::{Document, Object};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfValidationReport {
    pub valid: bool,
    pub page_count: usize,
    pub encrypted: bool,
    pub pdf_version: String,
    pub has_xmp_metadata: bool,
    pub has_output_intent: bool,
    pub unembedded_fonts: Vec<String>,
    pub unresolved_placeholders: Vec<String>,
    pub pdf_a_checked: bool,
    pub pdf_a_compliant: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf_a_level: Option<String>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

/// Validates PDF structure, scans for leftover `{{placeholder}}` template tokens,
/// and optionally audits PDF/A compliance (embedded fonts, XMP metadata, forbidden actions).
pub fn validate_pdf_bytes(bytes: &[u8], check_pdf_a: bool) -> ZCraftResult<PdfValidationReport> {
    let doc = Document::load_mem(bytes).map_err(|e| {
        ZCraftError::validation(
            format!("PDF structural parse failed: {e}"),
            "The PDF xref table or object syntax is corrupted; regenerate the document.",
        )
    })?;

    let pages = doc.get_pages();
    let page_count = pages.len();
    let encrypted = doc.is_encrypted();
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    let mut unembedded_fonts = Vec::new();
    let mut unresolved_placeholders = Vec::new();
    let mut has_xmp_metadata = false;
    let mut has_output_intent = false;
    let mut pdf_a_level = None;

    if page_count == 0 {
        errors.push("Document has 0 pages.".to_string());
    }
    if check_pdf_a && encrypted {
        errors.push("Encryption is forbidden in PDF/A documents.".to_string());
    }

    // Scan PDF objects for Catalog XMP/OutputIntent, embedded fonts, and forbidden PDF/A actions
    for object in doc.objects.values() {
        if let Object::Dictionary(dict) = object {
            let type_name = dict.get(b"Type").ok().and_then(|o| o.as_name().ok());
            match type_name {
                Some(b"Catalog") => {
                    has_xmp_metadata = dict.get(b"Metadata").is_ok();
                    has_output_intent = dict
                        .get(b"OutputIntents")
                        .ok()
                        .and_then(|o| o.as_array().ok())
                        .is_some_and(|a| !a.is_empty());
                }
                Some(b"Font") => {
                    let subtype = dict.get(b"Subtype").ok().and_then(|o| o.as_name().ok());
                    // Type0 delegates embedding to its DescendantFonts CIDFont
                    if subtype != Some(b"Type0") && subtype != Some(b"Type3") {
                        let embedded = is_font_embedded(&doc, dict);
                        if !embedded {
                            let fname = dict
                                .get(b"BaseFont")
                                .ok()
                                .and_then(|o| o.as_name().ok())
                                .map(|n| String::from_utf8_lossy(n).into_owned())
                                .unwrap_or_else(|| "UnknownFont".to_string());
                            if !unembedded_fonts.contains(&fname) {
                                unembedded_fonts.push(fname);
                            }
                        }
                    }
                }
                _ => {}
            }

            if check_pdf_a
                && let Ok(action) = dict.get(b"S").and_then(Object::as_name)
                && matches!(action, b"JavaScript" | b"JS" | b"Launch" | b"Sound" | b"Movie")
            {
                errors.push(format!(
                    "Forbidden PDF/A action `/{}` detected.",
                    String::from_utf8_lossy(action)
                ));
            }
        } else if let Object::Stream(stream) = object
            && stream.dict.get(b"Type").ok().and_then(|o| o.as_name().ok()) == Some(b"Metadata")
            && let Ok(raw) = stream.decompressed_content()
        {
            let xml = String::from_utf8_lossy(&raw);
            if let Some(level) = extract_pdf_a_level(&xml) {
                pdf_a_level = Some(level);
            }
        }
    }

    // Scan extracted text deterministically (zero regex) for forgotten `{{...}}` placeholders
    for &page_num in pages.keys() {
        if let Ok(text) = doc.extract_text(&[page_num]) {
            collect_unresolved_placeholders(&text, &mut unresolved_placeholders);
        }
    }
    if !unresolved_placeholders.is_empty() {
        warnings.push(format!(
            "Detected {} unresolved template placeholder(s): {}",
            unresolved_placeholders.len(),
            unresolved_placeholders.join(", ")
        ));
    }

    if check_pdf_a {
        if !has_xmp_metadata {
            errors.push("Missing XMP metadata stream required by PDF/A.".to_string());
        }
        if !has_output_intent {
            warnings.push(
                "No OutputIntent color profile declared (recommended for strict PDF/A-2b)."
                    .to_string(),
            );
        }
        for font in &unembedded_fonts {
            errors.push(format!(
                "Font `{font}` is not embedded (PDF/A requires all fonts embedded)."
            ));
        }
    } else if !unembedded_fonts.is_empty() {
        warnings.push(format!(
            "Non-embedded font(s) rely on viewer substitution: {}",
            unembedded_fonts.join(", ")
        ));
    }

    let valid = errors.is_empty();
    let pdf_a_compliant = check_pdf_a && valid;

    Ok(PdfValidationReport {
        valid,
        page_count,
        encrypted,
        pdf_version: doc.version,
        has_xmp_metadata,
        has_output_intent,
        unembedded_fonts,
        unresolved_placeholders,
        pdf_a_checked: check_pdf_a,
        pdf_a_compliant,
        pdf_a_level,
        errors,
        warnings,
    })
}

fn is_font_embedded(doc: &Document, font_dict: &lopdf::Dictionary) -> bool {
    let Ok(desc_obj) = font_dict.get(b"FontDescriptor") else {
        return false;
    };
    let desc = match desc_obj {
        Object::Reference(id) => doc.get_dictionary(*id).ok(),
        Object::Dictionary(d) => Some(d),
        _ => None,
    };
    desc.is_some_and(|d| {
        d.get(b"FontFile").is_ok() || d.get(b"FontFile2").is_ok() || d.get(b"FontFile3").is_ok()
    })
}

fn extract_pdf_a_level(xml: &str) -> Option<String> {
    let part = xml
        .split("pdfaid:part>")
        .nth(1)?
        .split('<')
        .next()?
        .trim();
    let conf = xml
        .split("pdfaid:conformance>")
        .nth(1)
        .and_then(|s| s.split('<').next())
        .unwrap_or("B")
        .trim()
        .to_ascii_uppercase();
    Some(format!("PDF/A-{part}{conf}"))
}

fn collect_unresolved_placeholders(text: &str, out: &mut Vec<String>) {
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i + 3 < bytes.len() {
        if bytes[i] == b'{' && bytes[i + 1] == b'{' {
            if let Some(end_rel) = text[i + 2..].find("}}")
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
        }
        i += 1;
    }
}
