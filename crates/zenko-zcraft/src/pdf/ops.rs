//! Structural PDF operations built on pure-Rust `lopdf 0.48`:
//! - Inspect metadata, page dimensions, text extraction, form counts
//! - Multi-PDF merge (bounded, deterministic ObjectId renumbering)
//! - Page-range split (`"1-3,5,8-10"`)
//! - Translucent diagonal text watermark stamping
//! - AcroForm recursive inspection & value filling with `/NeedAppearances true`

use crate::constants::MAX_MERGE_INPUTS;
use crate::error::{ZCraftError, ZCraftResult};
use crate::ir::{
    DocumentFormat, PageSummary, ZCraftBlock, ZCraftDoc, ZCraftMetadata, parse_page_ranges,
};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormFieldInfo {
    pub name: String,
    pub field_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_value: Option<String>,
    pub readonly: bool,
    pub required: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfMergeReceipt {
    pub inputs: usize,
    pub total_pages: usize,
    pub bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfSplitReceipt {
    pub selected_pages: Vec<u32>,
    pub source_pages: usize,
    pub bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfWatermarkReceipt {
    pub pages_stamped: usize,
    pub text: String,
    pub bytes: usize,
}

/// Inspects PDF bytes into a structured `ZCraftDoc` (zero panics, bounded output).
pub fn inspect_pdf_bytes(bytes: &[u8], path: Option<String>) -> ZCraftResult<ZCraftDoc> {
    let doc = Document::load_mem(bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF: {e}"),
            "Ensure the file is a valid uncorrupted PDF document.",
        )
    })?;

    let pages_map = doc.get_pages();
    let page_count = pages_map.len() as u32;
    let form_fields = collect_acroform_fields(&doc).unwrap_or_default();

    let mut metadata = ZCraftMetadata {
        title: read_info_string(&doc, b"Title"),
        author: read_info_string(&doc, b"Author"),
        subject: read_info_string(&doc, b"Subject"),
        creator: read_info_string(&doc, b"Creator"),
        pdf_version: Some(doc.version.clone()),
        page_count,
        byte_size: bytes.len() as u64,
        encrypted: doc.is_encrypted(),
        form_field_count: form_fields.len(),
    };

    let mut page_summaries = Vec::with_capacity(pages_map.len());
    let mut blocks = Vec::new();
    let mut all_text = String::new();

    for (&page_num, &page_id) in &pages_map {
        let (w, h) = page_mediabox_wh(&doc, page_id).unwrap_or((612.0, 792.0));
        let page_text = doc.extract_text(&[page_num]).unwrap_or_default();
        let trimmed = page_text.trim();
        page_summaries.push(PageSummary {
            page: page_num,
            width_pt: w,
            height_pt: h,
            char_count: trimmed.len(),
        });
        if !trimmed.is_empty() {
            if !all_text.is_empty() {
                all_text.push_str("\n\n");
            }
            all_text.push_str(trimmed);
            blocks.push(ZCraftBlock::Heading {
                level: 2,
                text: format!("Page {page_num}"),
            });
            for para in trimmed.split("\n\n") {
                let p = para.trim();
                if !p.is_empty() {
                    blocks.push(ZCraftBlock::Paragraph {
                        text: p.to_string(),
                        bold: false,
                        italic: false,
                        muted: false,
                    });
                }
            }
        }
    }

    if metadata.title.is_none()
        && let Some(first_line) = all_text.lines().find(|l| !l.trim().is_empty())
    {
        let candidate: String = first_line.trim().chars().take(120).collect();
        if !candidate.is_empty() {
            metadata.title = Some(candidate);
        }
    }

    let mut out = ZCraftDoc::new(DocumentFormat::Pdf);
    out.path = path;
    out.metadata = metadata;
    out.pages = page_summaries;
    out.blocks = blocks;
    out.raw_text = (!all_text.is_empty()).then_some(all_text);
    Ok(out)
}

/// Merges multiple PDF byte slices into a single valid PDF document.
pub fn merge_pdf_bytes(inputs: &[&[u8]]) -> ZCraftResult<(Vec<u8>, PdfMergeReceipt)> {
    if inputs.len() < 2 {
        return Err(ZCraftError::invalid_arg(
            "merge_pdf requires at least 2 input PDFs",
            "Pass 2 or more PDF file paths in `inputs`.",
        ));
    }
    if inputs.len() > MAX_MERGE_INPUTS {
        return Err(ZCraftError::security(
            format!(
                "merge_pdf received {} inputs (cap: {MAX_MERGE_INPUTS})",
                inputs.len()
            ),
            "Merge PDFs in batches of 32 or fewer.",
        ));
    }

    let mut max_id: u32 = 1;
    let mut merged_pages: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut merged_objects: BTreeMap<ObjectId, Object> = BTreeMap::new();
    let mut merged_version = String::from("1.7");

    for (idx, bytes) in inputs.iter().enumerate() {
        let mut doc = Document::load_mem(bytes).map_err(|e| {
            ZCraftError::format(
                format!("failed to parse input PDF #{}: {e}", idx + 1),
                "Verify every input file is a valid unencrypted PDF.",
            )
        })?;
        if doc.is_encrypted() {
            return Err(ZCraftError::format(
                format!("input PDF #{} is encrypted and cannot be merged", idx + 1),
                "Decrypt the PDF before merging.",
            ));
        }
        if idx == 0 {
            merged_version = doc.version.clone();
        }
        doc.renumber_objects_with(max_id);
        max_id = doc.max_id + 1;

        let page_ids: Vec<ObjectId> = doc.get_pages().into_values().collect();
        for pid in page_ids {
            if let Ok(obj) = doc.get_object(pid) {
                merged_pages.insert(pid, obj.clone());
            }
        }
        for (oid, obj) in doc.objects {
            if !merged_pages.contains_key(&oid) {
                let is_catalog_or_pages = obj
                    .as_dict()
                    .ok()
                    .and_then(|d| d.get(b"Type").ok())
                    .and_then(|t| t.as_name().ok())
                    .is_some_and(|n| n == b"Catalog" || n == b"Pages");
                if !is_catalog_or_pages {
                    merged_objects.insert(oid, obj);
                }
            }
        }
    }

    let mut out_doc = Document::with_version(merged_version);
    out_doc.objects = merged_objects;
    out_doc.max_id = max_id;

    let pages_id = out_doc.new_object_id();
    let mut kids = Vec::with_capacity(merged_pages.len());
    for (pid, mut page_obj) in merged_pages {
        if let Ok(dict) = page_obj.as_dict_mut() {
            dict.set("Parent", Object::Reference(pages_id));
        }
        out_doc.objects.insert(pid, page_obj);
        kids.push(Object::Reference(pid));
    }
    let total_pages = kids.len();
    let mut pages_dict = Dictionary::new();
    pages_dict.set("Type", Object::Name(b"Pages".to_vec()));
    pages_dict.set("Count", Object::Integer(total_pages as i64));
    pages_dict.set("Kids", Object::Array(kids));
    out_doc.objects.insert(pages_id, Object::Dictionary(pages_dict));

    let catalog_id = out_doc.new_object_id();
    let mut catalog = Dictionary::new();
    catalog.set("Type", Object::Name(b"Catalog".to_vec()));
    catalog.set("Pages", Object::Reference(pages_id));
    out_doc.objects.insert(catalog_id, Object::Dictionary(catalog));
    out_doc.trailer.set("Root", Object::Reference(catalog_id));
    out_doc.renumber_objects();

    let bytes = save_lopdf_to_vec(&mut out_doc)?;
    let receipt = PdfMergeReceipt {
        inputs: inputs.len(),
        total_pages,
        bytes: bytes.len(),
    };
    Ok((bytes, receipt))
}

/// Extracts selected 1-based page ranges (e.g., `"1-3,5"`) into a standalone PDF.
pub fn split_pdf_bytes(
    source_bytes: &[u8],
    page_range_spec: &str,
) -> ZCraftResult<(Vec<u8>, PdfSplitReceipt)> {
    let mut doc = Document::load_mem(source_bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse source PDF: {e}"),
            "Verify the input file is a valid PDF.",
        )
    })?;
    let source_pages = doc.get_pages().len();
    if source_pages == 0 {
        return Err(ZCraftError::format(
            "source PDF has 0 pages",
            "Provide a non-empty PDF document.",
        ));
    }
    let keep = parse_page_ranges(page_range_spec, source_pages as u32)?;
    let drop_pages: Vec<u32> = (1..=source_pages as u32)
        .filter(|p| !keep.contains(p))
        .collect();
    if !drop_pages.is_empty() {
        doc.delete_pages(&drop_pages);
    }
    doc.prune_objects();
    doc.renumber_objects();

    let bytes = save_lopdf_to_vec(&mut doc)?;
    let receipt = PdfSplitReceipt {
        selected_pages: keep,
        source_pages,
        bytes: bytes.len(),
    };
    Ok((bytes, receipt))
}

/// Stamps a diagonal translucent text watermark onto all (or selected) pages of an existing PDF.
pub fn watermark_pdf_bytes(
    source_bytes: &[u8],
    watermark_text: &str,
    page_range_spec: Option<&str>,
) -> ZCraftResult<(Vec<u8>, PdfWatermarkReceipt)> {
    let clean_text = watermark_text.trim();
    if clean_text.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "watermark text cannot be empty",
            "Pass a short watermark string such as `CONFIDENTIAL` or `DRAFT`.",
        ));
    }
    let mut doc = Document::load_mem(source_bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for watermarking: {e}"),
            "Verify the input file is a valid unencrypted PDF.",
        )
    })?;
    let pages_map = doc.get_pages();
    let total = pages_map.len() as u32;
    let target_pages = match page_range_spec.filter(|s| !s.trim().is_empty()) {
        Some(spec) => parse_page_ranges(spec, total)?,
        None => (1..=total).collect(),
    };

    // Add standard Helvetica-Bold font & translucent ExtGState once
    let font_id = doc.add_object(Object::Dictionary(Dictionary::from_iter([
        (b"Type".to_vec(), Object::Name(b"Font".to_vec())),
        (b"Subtype".to_vec(), Object::Name(b"Type1".to_vec())),
        (b"BaseFont".to_vec(), Object::Name(b"Helvetica-Bold".to_vec())),
    ])));
    let gs_id = doc.add_object(Object::Dictionary(Dictionary::from_iter([
        (b"Type".to_vec(), Object::Name(b"ExtGState".to_vec())),
        (b"ca".to_vec(), Object::Real(0.14)),
        (b"CA".to_vec(), Object::Real(0.14)),
    ])));

    let escaped = escape_pdf_literal(clean_text);
    let mut stamped = 0usize;

    for page_num in target_pages {
        let Some(&page_id) = pages_map.get(&page_num) else {
            continue;
        };
        let (w, h) = page_mediabox_wh(&doc, page_id).unwrap_or((612.0, 792.0));
        let est_width = (clean_text.len() as f32) * 28.0;
        let cx = (w * 0.5) - (est_width * 0.36);
        let cy = (h * 0.5) - (est_width * 0.24);
        // 35 deg counterclockwise rotation matrix `[cos sin -sin cos tx ty]`
        let overlay = format!(
            "q /ZCraftGS gs 0.917 0.345 0.161 rg BT /ZCraftWmFont 48 Tf 0.819 0.574 -0.574 0.819 {cx:.2} {cy:.2} Tm ({escaped}) Tj ET Q\n"
        );
        let stream_bytes = overlay.into_bytes();
        let mut sdict = Dictionary::new();
        sdict.set("Length", Object::Integer(stream_bytes.len() as i64));
        let overlay_id = doc.add_object(Object::Stream(Stream::new(sdict, stream_bytes)));

        // Ensure page Resources dictionary has `/Font /ZCraftWmFont` and `/ExtGState /ZCraftGS`
        attach_watermark_resources(&mut doc, page_id, font_id, gs_id)?;
        append_page_content_stream(&mut doc, page_id, overlay_id)?;
        stamped += 1;
    }

    let bytes = save_lopdf_to_vec(&mut doc)?;
    let receipt = PdfWatermarkReceipt {
        pages_stamped: stamped,
        text: clean_text.to_string(),
        bytes: bytes.len(),
    };
    Ok((bytes, receipt))
}

/// Lists all AcroForm fields in a PDF.
pub fn list_pdf_forms_bytes(bytes: &[u8]) -> ZCraftResult<Vec<FormFieldInfo>> {
    let doc = Document::load_mem(bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF: {e}"),
            "Verify the file is a valid PDF.",
        )
    })?;
    collect_acroform_fields(&doc)
}

/// Fills AcroForm fields by name and returns updated PDF bytes + count of fields filled.
pub fn fill_pdf_forms(
    source_bytes: &[u8],
    values: &BTreeMap<String, String>,
) -> ZCraftResult<(Vec<u8>, usize, Vec<String>)> {
    if values.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "no form field values supplied",
            "Provide a `values` JSON object mapping field names (from `list_forms`) to values.",
        ));
    }
    let mut doc = Document::load_mem(source_bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF form: {e}"),
            "Verify the file is a valid PDF containing an AcroForm.",
        )
    })?;
    let acroform_id = get_acroform_id(&doc)?;
    let fields_arr = doc
        .get_dictionary(acroform_id)
        .ok()
        .and_then(|d| d.get(b"Fields").ok())
        .and_then(|o| o.as_array().ok())
        .cloned()
        .ok_or_else(|| {
            ZCraftError::form(
                "PDF AcroForm has no `Fields` array",
                "Run `list_forms` first to confirm this PDF has fillable AcroForm fields.",
            )
        })?;

    let mut field_map = HashMap::new();
    build_field_id_map(&doc, &fields_arr, "", &mut field_map);

    let mut filled = 0usize;
    let mut missing = Vec::new();
    for (name, val) in values {
        let Some(&obj_id) = field_map.get(name) else {
            missing.push(name.clone());
            continue;
        };
        if let Ok(dict) = doc.get_object_mut(obj_id).and_then(Object::as_dict_mut) {
            let is_button = dict
                .get(b"FT")
                .ok()
                .and_then(|o| o.as_name().ok())
                .is_some_and(|n| n == b"Btn");
            if is_button {
                let on_val = match val.trim().to_ascii_lowercase().as_str() {
                    "true" | "yes" | "on" | "1" | "checked" => b"Yes".to_vec(),
                    "false" | "no" | "off" | "0" | "unchecked" | "" => b"Off".to_vec(),
                    _ => val.as_bytes().to_vec(),
                };
                dict.set("V", Object::Name(on_val.clone()));
                dict.set("AS", Object::Name(on_val));
            } else {
                dict.set(
                    "V",
                    Object::String(val.as_bytes().to_vec(), StringFormat::Literal),
                );
                // Drop stale appearance stream so viewers regenerate with NeedAppearances
                dict.remove(b"AP");
            }
            filled += 1;
        }
    }

    if let Ok(acro) = doc.get_object_mut(acroform_id).and_then(Object::as_dict_mut) {
        acro.set("NeedAppearances", Object::Boolean(true));
    }

    let bytes = save_lopdf_to_vec(&mut doc)?;
    Ok((bytes, filled, missing))
}

// ── Internal Helpers (Zero Unwraps) ──────────────────────────────────────────

fn save_lopdf_to_vec(doc: &mut Document) -> ZCraftResult<Vec<u8>> {
    let mut out = Vec::new();
    doc.save_to(&mut out).map_err(|e| {
        ZCraftError::io(
            format!("failed to serialize PDF bytes: {e}"),
            "Inspect source PDF structure and retry.",
        )
    })?;
    Ok(out)
}

fn read_info_string(doc: &Document, key: &[u8]) -> Option<String> {
    let info_id = doc.trailer.get(b"Info").ok()?.as_reference().ok()?;
    let dict = doc.get_dictionary(info_id).ok()?;
    let obj = dict.get(key).ok()?;
    decode_pdf_string_obj(obj)
}

fn decode_pdf_string_obj(obj: &Object) -> Option<String> {
    match obj {
        Object::String(bytes, _) => {
            // Decode UTF-16BE BOM strings cleanly if present
            if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
                let units: Vec<u16> = bytes[2..]
                    .chunks_exact(2)
                    .map(|c| u16::from_be_bytes([c[0], c[1]]))
                    .collect();
                Some(String::from_utf16_lossy(&units).trim().to_string())
            } else {
                Some(String::from_utf8_lossy(bytes).trim().to_string())
            }
        }
        Object::Name(name) => Some(String::from_utf8_lossy(name).trim().to_string()),
        _ => None,
    }
    .filter(|s| !s.is_empty())
}

fn page_mediabox_wh(doc: &Document, page_id: ObjectId) -> Option<(f32, f32)> {
    let mut current = Some(page_id);
    for _ in 0..8 {
        let id = current?;
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(arr) = dict.get(b"MediaBox").and_then(Object::as_array)
            && arr.len() == 4
        {
            let x0 = pdf_num(&arr[0])?;
            let y0 = pdf_num(&arr[1])?;
            let x1 = pdf_num(&arr[2])?;
            let y1 = pdf_num(&arr[3])?;
            return Some(((x1 - x0).abs(), (y1 - y0).abs()));
        }
        current = dict.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
    }
    None
}

fn pdf_num(obj: &Object) -> Option<f32> {
    match obj {
        Object::Integer(i) => Some(*i as f32),
        Object::Real(f) => Some(*f as f32),
        _ => None,
    }
}

fn escape_pdf_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            c if c.is_ascii() && !c.is_ascii_control() => out.push(c),
            _ => out.push(' '),
        }
    }
    out
}

fn attach_watermark_resources(
    doc: &mut Document,
    page_id: ObjectId,
    font_id: ObjectId,
    gs_id: ObjectId,
) -> ZCraftResult<()> {
    let existing_res = doc
        .get_dictionary(page_id)
        .ok()
        .and_then(|d| d.get(b"Resources").ok())
        .cloned();

    let mut res_dict = match existing_res {
        Some(Object::Dictionary(d)) => d,
        Some(Object::Reference(rid)) => doc.get_dictionary(rid).cloned().unwrap_or_default(),
        _ => Dictionary::new(),
    };

    let mut font_dict = match res_dict.get(b"Font").ok().cloned() {
        Some(Object::Dictionary(d)) => d,
        Some(Object::Reference(rid)) => doc.get_dictionary(rid).cloned().unwrap_or_default(),
        _ => Dictionary::new(),
    };
    font_dict.set("ZCraftWmFont", Object::Reference(font_id));
    res_dict.set("Font", Object::Dictionary(font_dict));

    let mut gs_dict = match res_dict.get(b"ExtGState").ok().cloned() {
        Some(Object::Dictionary(d)) => d,
        Some(Object::Reference(rid)) => doc.get_dictionary(rid).cloned().unwrap_or_default(),
        _ => Dictionary::new(),
    };
    gs_dict.set("ZCraftGS", Object::Reference(gs_id));
    res_dict.set("ExtGState", Object::Dictionary(gs_dict));

    if let Ok(page_dict) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
        page_dict.set("Resources", Object::Dictionary(res_dict));
    }
    Ok(())
}

fn append_page_content_stream(
    doc: &mut Document,
    page_id: ObjectId,
    overlay_id: ObjectId,
) -> ZCraftResult<()> {
    let existing = doc
        .get_dictionary(page_id)
        .ok()
        .and_then(|d| d.get(b"Contents").ok())
        .cloned();
    let new_contents = match existing {
        Some(Object::Reference(cid)) => {
            Object::Array(vec![Object::Reference(cid), Object::Reference(overlay_id)])
        }
        Some(Object::Array(mut arr)) => {
            arr.push(Object::Reference(overlay_id));
            Object::Array(arr)
        }
        _ => Object::Reference(overlay_id),
    };
    if let Ok(page_dict) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
        page_dict.set("Contents", new_contents);
    }
    Ok(())
}

fn get_acroform_id(doc: &Document) -> ZCraftResult<ObjectId> {
    let catalog = doc.catalog().map_err(|e| {
        ZCraftError::form(
            format!("failed to read PDF catalog: {e}"),
            "Ensure the file is a valid PDF.",
        )
    })?;
    let acro = catalog.get(b"AcroForm").map_err(|_| {
        ZCraftError::form(
            "PDF does not contain an AcroForm dictionary",
            "This PDF has no fillable AcroForm fields.",
        )
    })?;
    match acro {
        Object::Reference(id) => Ok(*id),
        _ => Err(ZCraftError::form(
            "inline AcroForm dictionary without object reference is not editable",
            "Provide a PDF with standard indirect AcroForm fields.",
        )),
    }
}

fn collect_acroform_fields(doc: &Document) -> ZCraftResult<Vec<FormFieldInfo>> {
    let Ok(catalog) = doc.catalog() else {
        return Ok(Vec::new());
    };
    let Ok(acro_obj) = catalog.get(b"AcroForm") else {
        return Ok(Vec::new());
    };
    let acro_dict = match acro_obj {
        Object::Reference(id) => match doc.get_dictionary(*id) {
            Ok(d) => d,
            Err(_) => return Ok(Vec::new()),
        },
        Object::Dictionary(d) => d,
        _ => return Ok(Vec::new()),
    };
    let Ok(fields_arr) = acro_dict.get(b"Fields").and_then(Object::as_array) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    collect_fields_recursive(doc, fields_arr, "", "", &mut out, 0);
    Ok(out)
}

fn collect_fields_recursive(
    doc: &Document,
    fields: &[Object],
    parent_name: &str,
    inherited_ft: &str,
    out: &mut Vec<FormFieldInfo>,
    depth: usize,
) {
    if depth > 16 {
        return;
    }
    for item in fields {
        let Ok(obj_id) = item.as_reference() else {
            continue;
        };
        let Ok(dict) = doc.get_dictionary(obj_id) else {
            continue;
        };
        let partial = dict
            .get(b"T")
            .ok()
            .and_then(decode_pdf_string_obj)
            .unwrap_or_default();
        let full_name = match (parent_name.is_empty(), partial.is_empty()) {
            (true, _) => partial.clone(),
            (false, true) => parent_name.to_string(),
            (false, false) => format!("{parent_name}.{partial}"),
        };
        let ft = dict
            .get(b"FT")
            .ok()
            .and_then(|o| o.as_name().ok())
            .and_then(|n| std::str::from_utf8(n).ok())
            .unwrap_or(inherited_ft);

        let kids = dict.get(b"Kids").ok().and_then(|o| o.as_array().ok());
        let has_named_kids = kids.is_some_and(|arr| {
            arr.iter().any(|k| {
                k.as_reference()
                    .ok()
                    .and_then(|id| doc.get_dictionary(id).ok())
                    .is_some_and(|kd| kd.get(b"T").is_ok())
            })
        });
        if has_named_kids && let Some(arr) = kids {
            collect_fields_recursive(doc, arr, &full_name, ft, out, depth + 1);
            continue;
        }
        if full_name.is_empty() {
            continue;
        }
        let field_type = match ft {
            "Tx" => "text",
            "Btn" => "button",
            "Ch" => "choice",
            "Sig" => "signature",
            _ => "unknown",
        }
        .to_string();
        let flags = dict
            .get(b"Ff")
            .ok()
            .and_then(|o| o.as_i64().ok())
            .unwrap_or(0);
        let options = dict
            .get(b"Opt")
            .ok()
            .and_then(|o| o.as_array().ok())
            .map(|arr| {
                arr.iter()
                    .filter_map(|opt| match opt {
                        Object::Array(pair) => pair.last().and_then(decode_pdf_string_obj),
                        other => decode_pdf_string_obj(other),
                    })
                    .collect()
            })
            .unwrap_or_default();

        out.push(FormFieldInfo {
            name: full_name,
            field_type,
            value: dict.get(b"V").ok().and_then(decode_pdf_string_obj),
            default_value: dict.get(b"DV").ok().and_then(decode_pdf_string_obj),
            readonly: (flags & 1) != 0,
            required: (flags & 2) != 0,
            options,
        });
    }
}

fn build_field_id_map(
    doc: &Document,
    fields: &[Object],
    parent_name: &str,
    map: &mut HashMap<String, ObjectId>,
) {
    for item in fields {
        let Ok(obj_id) = item.as_reference() else {
            continue;
        };
        let Ok(dict) = doc.get_dictionary(obj_id) else {
            continue;
        };
        let partial = dict
            .get(b"T")
            .ok()
            .and_then(decode_pdf_string_obj)
            .unwrap_or_default();
        let full_name = match (parent_name.is_empty(), partial.is_empty()) {
            (true, _) => partial.clone(),
            (false, true) => parent_name.to_string(),
            (false, false) => format!("{parent_name}.{partial}"),
        };
        if let Ok(kids) = dict.get(b"Kids").and_then(Object::as_array) {
            build_field_id_map(doc, kids, &full_name, map);
        }
        if !full_name.is_empty() {
            map.insert(full_name, obj_id);
        }
    }
}
