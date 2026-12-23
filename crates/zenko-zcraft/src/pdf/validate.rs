//! Deterministic PDF structural & PDF/A compliance validator (zero external tools).

use crate::error::{ZCraftError, ZCraftResult};
use lopdf::{Document, Object};
use serde::{Deserialize, Serialize};

const PDF_STANDARD_14_FONTS: &[&str] = &[
    "Helvetica",
    "Helvetica-Bold",
    "Helvetica-Oblique",
    "Helvetica-BoldOblique",
    "Times-Roman",
    "Times-Bold",
    "Times-Italic",
    "Times-BoldItalic",
    "Courier",
    "Courier-Bold",
    "Courier-Oblique",
    "Courier-BoldOblique",
    "Symbol",
    "ZapfDingbats",
];

/// Returns true when `name` is one of the 14 ISO 32000-1 built-in Type1 PDF fonts guaranteed
/// to exist in every standard PDF 1.7 viewer (still forbidden without embedding in strict PDF/A).
pub fn is_pdf_standard_14_font(name: &str) -> bool {
    let trimmed = name.trim().trim_start_matches('/');
    PDF_STANDARD_14_FONTS
        .iter()
        .any(|std14| std14.eq_ignore_ascii_case(trimmed))
}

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
    #[serde(default)]
    pub arlington_checks_passed: bool,
    #[serde(default)]
    pub dangling_refs: usize,
    #[serde(default)]
    pub annotation_count: usize,
    #[serde(default)]
    pub bookmark_count: usize,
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
    } else {
        let non_std14: Vec<&str> = unembedded_fonts
            .iter()
            .map(String::as_str)
            .filter(|f| !is_pdf_standard_14_font(f))
            .collect();
        if !non_std14.is_empty() {
            warnings.push(format!(
                "Non-embedded font(s) rely on viewer substitution: {}",
                non_std14.join(", ")
            ));
        }
    }

    // Arlington-inspired ISO 32000 structural object-graph audit (broken refs, Page/Parent/MediaBox, Annots, Outlines)
    let (dangling_refs, annotation_count, bookmark_count, arlington_errors) =
        audit_arlington_structure(&doc, &pages);
    let arlington_checks_passed = arlington_errors.is_empty();
    for msg in arlington_errors {
        errors.push(msg);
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
        arlington_checks_passed,
        dangling_refs,
        annotation_count,
        bookmark_count,
        errors,
        warnings,
    })
}

fn audit_arlington_structure(
    doc: &Document,
    pages: &std::collections::BTreeMap<u32, lopdf::ObjectId>,
) -> (usize, usize, usize, Vec<String>) {
    let mut errors = Vec::new();
    let mut dangling_refs = 0usize;
    let mut annotation_count = 0usize;

    // 1. Verify Catalog + `/Pages` entry exist
    match doc.catalog() {
        Ok(cat) => {
            if let Ok(pages_ref) = cat.get(b"Pages").and_then(Object::as_reference) {
                if !doc.objects.contains_key(&pages_ref) {
                    dangling_refs += 1;
                    errors.push(format!(
                        "Arlington check: Catalog `/Pages` references missing object {:?}.",
                        pages_ref
                    ));
                }
            } else {
                errors.push("Arlington check: Catalog missing `/Pages` reference.".to_string());
            }
        }
        Err(_) => {
            errors.push("Arlington check: Trailer missing valid `/Root` Catalog.".to_string());
        }
    }

    // 2. Audit every Page's `/Parent`, `/MediaBox`, and `/Annots` entries
    for (&page_num, &page_id) in pages {
        let Ok(pdict) = doc.get_dictionary(page_id) else {
            dangling_refs += 1;
            errors.push(format!("Arlington check: Page {page_num} object missing."));
            continue;
        };
        if let Ok(parent_ref) = pdict.get(b"Parent").and_then(Object::as_reference)
            && !doc.objects.contains_key(&parent_ref)
        {
            dangling_refs += 1;
            errors.push(format!(
                "Arlington check: Page {page_num} `/Parent` references missing object {:?}.",
                parent_ref
            ));
        }
        if !has_valid_mediabox(doc, page_id) {
            errors.push(format!(
                "Arlington check: Page {page_num} missing valid 4-number `/MediaBox`."
            ));
        }
        if let Ok(annots_obj) = pdict.get(b"Annots") {
            let arr = match annots_obj {
                Object::Array(a) => Some(a),
                Object::Reference(rid) => {
                    if !doc.objects.contains_key(rid) {
                        dangling_refs += 1;
                        errors.push(format!(
                            "Arlington check: Page {page_num} `/Annots` references missing object {:?}.",
                            rid
                        ));
                        None
                    } else {
                        doc.get_object(*rid).ok().and_then(|o| o.as_array().ok())
                    }
                }
                _ => None,
            };
            if let Some(a) = arr {
                for item in a {
                    annotation_count += 1;
                    let adict = match item {
                        Object::Reference(rid) => {
                            if !doc.objects.contains_key(rid) {
                                dangling_refs += 1;
                                errors.push(format!(
                                    "Arlington check: Page {page_num} annotation ref {:?} is dangling.",
                                    rid
                                ));
                                continue;
                            }
                            doc.get_dictionary(*rid).ok()
                        }
                        Object::Dictionary(d) => Some(d),
                        _ => None,
                    };
                    if let Some(d) = adict {
                        if d.get(b"Subtype").is_err() {
                            errors.push(format!(
                                "Arlington check: Page {page_num} annotation missing required `/Subtype`."
                            ));
                        }
                        if d.get(b"Rect")
                            .and_then(Object::as_array)
                            .is_err_and(|_| true)
                            || d.get(b"Rect")
                                .and_then(Object::as_array)
                                .is_ok_and(|r| r.len() != 4)
                        {
                            errors.push(format!(
                                "Arlington check: Page {page_num} annotation missing valid 4-element `/Rect`."
                            ));
                        }
                    }
                }
            }
        }
    }

    // 3. Count outline bookmark items & verify outline link references aren't dangling
    let mut bookmark_count = 0usize;
    if let Ok(cat) = doc.catalog()
        && let Ok(outlines_ref) = cat.get(b"Outlines").and_then(Object::as_reference)
    {
        if let Ok(odict) = doc.get_dictionary(outlines_ref) {
            if let Ok(first_id) = odict.get(b"First").and_then(Object::as_reference) {
                let mut cur = Some(first_id);
                let mut seen = std::collections::HashSet::new();
                while let Some(id) = cur {
                    if !seen.insert(id) || bookmark_count >= 512 {
                        break;
                    }
                    let Ok(item) = doc.get_dictionary(id) else {
                        dangling_refs += 1;
                        errors.push(format!(
                            "Arlington check: Outline item {:?} is dangling.",
                            id
                        ));
                        break;
                    };
                    bookmark_count += 1;
                    cur = item.get(b"Next").ok().and_then(|o| o.as_reference().ok());
                }
            }
        } else {
            dangling_refs += 1;
            errors.push("Arlington check: Catalog `/Outlines` reference is dangling.".to_string());
        }
    }

    (dangling_refs, annotation_count, bookmark_count, errors)
}

fn has_valid_mediabox(doc: &Document, page_id: lopdf::ObjectId) -> bool {
    let mut cur = Some(page_id);
    for _ in 0..8 {
        let Some(id) = cur else {
            return false;
        };
        let Ok(d) = doc.get_dictionary(id) else {
            return false;
        };
        if let Ok(arr) = d.get(b"MediaBox").and_then(Object::as_array)
            && arr.len() == 4
        {
            return true;
        }
        cur = d.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
    }
    false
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
