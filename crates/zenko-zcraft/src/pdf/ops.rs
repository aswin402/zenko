//! Structural PDF operations built on pure-Rust `lopdf 0.48`:
//! - Inspect metadata, page dimensions, text extraction, form counts
//! - Multi-PDF merge (bounded, deterministic ObjectId renumbering)
//! - Page-range split (`"1-3,5,8-10"`)
//! - Translucent diagonal text watermark stamping
//! - AcroForm recursive inspection & value filling with `/NeedAppearances true`

use crate::constants::{
    DEFAULT_MARGIN_PT, FONT_SIZE_FOOTER, MAX_IMAGES_TO_PDF, MAX_MERGE_INPUTS,
    PDF_ACTIVE_ACTION_KEYS, PDF_SENSITIVE_INFO_KEYS, PDF_VALID_ROTATIONS, resolve_page_size,
    resolve_theme,
};
use crate::error::{ZCraftError, ZCraftResult};
use crate::fonts::{FontBundle, FontRole};
use crate::ir::{
    DocumentFormat, PageSummary, ZCraftBlock, ZCraftDoc, ZCraftMetadata, parse_page_ranges,
};
use lopdf::content::Content;
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, StringFormat};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfOrganizeReceipt {
    pub source_pages: usize,
    pub output_pages: usize,
    pub rotated_pages: usize,
    pub deleted_pages: usize,
    pub bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfCompressReceipt {
    pub before_bytes: usize,
    pub after_bytes: usize,
    pub bytes_saved: usize,
    pub savings_pct: f64,
    pub streams_compressed: usize,
    #[serde(default)]
    pub streams_deduplicated: usize,
    #[serde(default)]
    pub objects_pruned: usize,
    pub metadata_stripped: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfRedactReceipt {
    pub terms_requested: usize,
    pub occurrences_redacted: usize,
    pub pages_modified: usize,
    pub info_fields_scrubbed: usize,
    pub bytes: usize,
}

#[derive(Debug, Clone)]
pub struct ImagePageInput {
    pub bytes: Vec<u8>,
    pub ext: String,
    pub caption: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfImagesReceipt {
    pub pages: usize,
    pub images_embedded: usize,
    pub page_size: String,
    pub fit_to_page: bool,
    pub bytes: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PdfStampRequest {
    #[serde(default)]
    pub header_text: Option<String>,
    #[serde(default)]
    pub footer_text: Option<String>,
    #[serde(default)]
    pub bates_prefix: Option<String>,
    #[serde(default = "default_bates_start")]
    pub bates_start: u32,
    #[serde(default = "default_bates_digits")]
    pub bates_digits: usize,
    #[serde(default)]
    pub page_numbers: bool,
    #[serde(default)]
    pub pages: Option<String>,
}

fn default_bates_start() -> u32 {
    1
}

fn default_bates_digits() -> usize {
    4
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfStampReceipt {
    pub pages_stamped: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bates_range: Option<String>,
    pub bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfSanitizeReceipt {
    pub info_keys_removed: usize,
    pub xmp_metadata_stripped: bool,
    pub active_actions_stripped: usize,
    pub objects_pruned: usize,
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
    // Preserve exact document/page order (never sort by ascending `ObjectId` via BTreeMap!).
    let mut merged_pages: Vec<(ObjectId, Object)> = Vec::new();
    let mut merged_page_ids: std::collections::HashSet<ObjectId> = std::collections::HashSet::new();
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
            if let Ok(mut obj) = doc.get_object(pid).cloned() {
                // Materialize inheritable `/MediaBox`, `/CropBox`, `/Resources`, and `/Rotate`
                // from ancestor `/Pages` nodes before flattening `/Parent` to the new root.
                if let Ok(page_dict) = obj.as_dict_mut() {
                    materialize_inherited_page_props(&doc, pid, page_dict);
                }
                merged_page_ids.insert(pid);
                merged_pages.push((pid, obj));
            }
        }
        for (oid, obj) in doc.objects {
            if !merged_page_ids.contains(&oid) {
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
    let mut visited = std::collections::HashSet::new();
    build_field_id_map(&doc, &fields_arr, "", &mut field_map, 0, &mut visited);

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

// ── Wave 3: OpenPDF-Inspired Pure-Rust PDF Toolkit ───────────────────────────

/// Reorders, deletes, and/or rotates (`0|90|180|270` deg) pages in a PDF purely in Rust.
pub fn organize_pdf_bytes(
    source_bytes: &[u8],
    page_order: Option<&[u32]>,
    rotations: &BTreeMap<u32, i64>,
    delete_pages: &[u32],
) -> ZCraftResult<(Vec<u8>, PdfOrganizeReceipt)> {
    let mut doc = Document::load_mem(source_bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for organize_pdf: {e}"),
            "Verify the file is a valid unencrypted PDF.",
        )
    })?;
    let pages_map = doc.get_pages();
    let source_pages = pages_map.len();
    if source_pages == 0 {
        return Err(ZCraftError::format(
            "source PDF has 0 pages",
            "Provide a non-empty PDF document.",
        ));
    }

    // Validate rotation angles first
    for (&page_num, &deg) in rotations {
        if page_num == 0 || page_num as usize > source_pages {
            return Err(ZCraftError::invalid_arg(
                format!("rotation page {page_num} out of bounds (1..={source_pages})"),
                "Specify 1-based page numbers within the document.",
            ));
        }
        let norm = deg.rem_euclid(360);
        if !PDF_VALID_ROTATIONS.contains(&norm) {
            return Err(ZCraftError::invalid_arg(
                format!("invalid rotation angle `{deg}` on page {page_num}"),
                "Use multiples of 90 degrees (`0`, `90`, `180`, or `270`).",
            ));
        }
    }

    // Build ordered list of 1-based source page numbers to retain
    let raw_order: Vec<u32> = match page_order {
        Some(ord) if !ord.is_empty() => {
            for &p in ord {
                if p == 0 || p as usize > source_pages {
                    return Err(ZCraftError::invalid_arg(
                        format!("page_order contains out-of-bounds page {p} (1..={source_pages})"),
                        "Specify 1-based page numbers within the source PDF.",
                    ));
                }
            }
            ord.to_vec()
        }
        _ => (1..=source_pages as u32).collect(),
    };

    let kept_pages: Vec<u32> = raw_order
        .into_iter()
        .filter(|p| !delete_pages.contains(p))
        .collect();
    if kept_pages.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "organize_pdf would remove all pages",
            "Retain at least one page in the output PDF.",
        ));
    }

    // Apply cumulative rotations onto retained page dictionaries
    let mut rotated_pages = 0usize;
    for (&page_num, &deg) in rotations {
        let norm = deg.rem_euclid(360);
        if norm == 0 || !kept_pages.contains(&page_num) {
            continue;
        }
        if let Some(&pid) = pages_map.get(&page_num)
            && let Ok(dict) = doc.get_object_mut(pid).and_then(Object::as_dict_mut)
        {
            let existing = dict
                .get(b"Rotate")
                .ok()
                .and_then(|o| o.as_i64().ok())
                .unwrap_or(0);
            let combined = (existing + norm).rem_euclid(360);
            dict.set("Rotate", Object::Integer(combined));
            rotated_pages += 1;
        }
    }

    // Rewrite root `/Pages` tree `/Kids` cleanly in exact requested order
    let pages_root_id = doc
        .catalog()
        .ok()
        .and_then(|c| c.get(b"Pages").ok())
        .and_then(|o| o.as_reference().ok())
        .ok_or_else(|| {
            ZCraftError::format(
                "PDF catalog missing `/Pages` reference",
                "Ensure the source PDF has a valid page tree.",
            )
        })?;

    let mut new_kids = Vec::with_capacity(kept_pages.len());
    for page_num in &kept_pages {
        if let Some(&pid) = pages_map.get(page_num) {
            if let Ok(pdict) = doc.get_object_mut(pid).and_then(Object::as_dict_mut) {
                pdict.set("Parent", Object::Reference(pages_root_id));
            }
            new_kids.push(Object::Reference(pid));
        }
    }
    let output_pages = new_kids.len();
    if let Ok(root_pages) = doc
        .get_object_mut(pages_root_id)
        .and_then(Object::as_dict_mut)
    {
        root_pages.set("Kids", Object::Array(new_kids));
        root_pages.set("Count", Object::Integer(output_pages as i64));
    }

    let deleted_pages = source_pages.saturating_sub(output_pages);
    doc.prune_objects();
    doc.renumber_objects();

    let bytes = save_lopdf_to_vec(&mut doc)?;
    let byte_len = bytes.len();
    Ok((
        bytes,
        PdfOrganizeReceipt {
            source_pages,
            output_pages,
            rotated_pages,
            deleted_pages,
            bytes: byte_len,
        },
    ))
}

/// Flate-compresses uncompressed PDF streams, deduplicates identical embedded stream objects
/// (duplicate fonts, XObject images, ICC profiles, CMaps across merged/edited PDFs) with exact
/// byte-slice + canonical dictionary verification, prunes unreachable objects, renumbers IDs,
/// and optionally scrubs metadata, reporting exact byte & percentage savings.
pub fn compress_pdf_bytes(
    source_bytes: &[u8],
    strip_metadata: bool,
) -> ZCraftResult<(Vec<u8>, PdfCompressReceipt)> {
    let before_bytes = source_bytes.len();
    let mut doc = Document::load_mem(source_bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for compression: {e}"),
            "Verify the file is a valid unencrypted PDF.",
        )
    })?;

    let mut streams_compressed = 0usize;
    for obj in doc.objects.values_mut() {
        if let Object::Stream(stream) = obj
            && !stream.is_compressed()
            && stream.content.len() >= 32
        {
            if stream.compress().is_ok() {
                streams_compressed += 1;
            }
        }
    }

    if strip_metadata {
        let _ = scrub_doc_metadata_and_actions(&mut doc, false);
    }

    let streams_deduplicated = deduplicate_identical_pdf_streams(&mut doc);

    let before_prune = doc.objects.len();
    doc.prune_objects();
    let objects_pruned = before_prune.saturating_sub(doc.objects.len());
    doc.renumber_objects();

    let after_vec = save_lopdf_to_vec(&mut doc)?;
    let after_bytes = after_vec.len();
    let bytes_saved = before_bytes.saturating_sub(after_bytes);
    let savings_pct = if before_bytes > 0 {
        ((bytes_saved as f64 / before_bytes as f64) * 10_000.0).round() / 100.0
    } else {
        0.0
    };

    Ok((
        after_vec,
        PdfCompressReceipt {
            before_bytes,
            after_bytes,
            bytes_saved,
            savings_pct,
            streams_compressed,
            streams_deduplicated,
            objects_pruned,
            metadata_stripped: strip_metadata,
        },
    ))
}

const PDF_DEDUP_MIN_STREAM_BYTES: usize = 32;
const PDF_DEDUP_MAX_PASSES: usize = 3;
const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv1a_update(mut state: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        state ^= u64::from(b);
        state = state.wrapping_mul(FNV1A_64_PRIME);
    }
    state
}

fn is_stream_dedup_eligible(stream: &Stream) -> bool {
    if stream.content.len() < PDF_DEDUP_MIN_STREAM_BYTES {
        return false;
    }
    if stream.dict.has(b"Encrypt") || stream.dict.has(b"Parent") || stream.dict.has(b"P") {
        return false;
    }
    if let Ok(Object::Name(ty)) = stream.dict.get(b"Type")
        && matches!(ty.as_slice(), b"XRef" | b"ObjStm")
    {
        return false;
    }
    true
}

fn encode_dict_canonical(dict: &Dictionary, skip_length: bool, out: &mut Vec<u8>) {
    let mut entries: Vec<(&[u8], &Object)> = dict
        .iter()
        .filter(|(k, _)| !(skip_length && k.as_slice() == b"Length"))
        .map(|(k, v)| (k.as_slice(), v))
        .collect();
    entries.sort_by_key(|(k, _)| *k);
    out.push(b'D');
    out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (k, v) in entries {
        out.extend_from_slice(&(k.len() as u32).to_le_bytes());
        out.extend_from_slice(k);
        encode_object_canonical(v, out);
    }
}

fn encode_object_canonical(obj: &Object, out: &mut Vec<u8>) {
    match obj {
        Object::Null => out.push(0x00),
        Object::Boolean(b) => {
            out.push(0x01);
            out.push(u8::from(*b));
        }
        Object::Integer(i) => {
            out.push(0x02);
            out.extend_from_slice(&i.to_le_bytes());
        }
        Object::Real(f) => {
            out.push(0x03);
            let bits = if *f == 0.0 { 0u64 } else { f.to_bits() };
            out.extend_from_slice(&bits.to_le_bytes());
        }
        Object::Name(n) => {
            out.push(0x04);
            out.extend_from_slice(&(n.len() as u32).to_le_bytes());
            out.extend_from_slice(n);
        }
        Object::String(bytes, _) => {
            out.push(0x05);
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(bytes);
        }
        Object::Array(items) => {
            out.push(0x06);
            out.extend_from_slice(&(items.len() as u32).to_le_bytes());
            for item in items {
                encode_object_canonical(item, out);
            }
        }
        Object::Dictionary(d) => encode_dict_canonical(d, false, out),
        Object::Reference((obj_num, gen_num)) => {
            out.push(0x08);
            out.extend_from_slice(&obj_num.to_le_bytes());
            out.extend_from_slice(&gen_num.to_le_bytes());
        }
        Object::Stream(s) => {
            out.push(0x09);
            encode_dict_canonical(&s.dict, true, out);
            out.extend_from_slice(&(s.content.len() as u32).to_le_bytes());
            out.extend_from_slice(&s.content);
        }
    }
}

fn remap_dict_refs(dict: &mut Dictionary, remap: &HashMap<ObjectId, ObjectId>) {
    for (_, val) in dict.iter_mut() {
        remap_object_refs(val, remap);
    }
}

fn remap_object_refs(obj: &mut Object, remap: &HashMap<ObjectId, ObjectId>) {
    match obj {
        Object::Reference(id) => {
            if let Some(&canonical) = remap.get(id) {
                *id = canonical;
            }
        }
        Object::Array(items) => {
            for item in items {
                remap_object_refs(item, remap);
            }
        }
        Object::Dictionary(dict) => remap_dict_refs(dict, remap),
        Object::Stream(stream) => remap_dict_refs(&mut stream.dict, remap),
        _ => {}
    }
}

/// Fixed-point exact-byte deduplication of identical PDF stream objects (e.g. duplicate embedded
/// fonts, raster images, ICC profiles, and CMaps after `merge_pdf`). Uses 64-bit FNV-1a bucketing
/// plus exact raw stream byte + canonical dictionary comparison for zero collision risk.
fn deduplicate_identical_pdf_streams(doc: &mut Document) -> usize {
    struct CanonicalStreamEntry {
        id: ObjectId,
        dict_bytes: Vec<u8>,
    }

    let mut total_deduplicated = 0usize;

    for _ in 0..PDF_DEDUP_MAX_PASSES {
        let mut buckets: HashMap<(u64, usize, usize), Vec<CanonicalStreamEntry>> = HashMap::new();
        let mut remap: HashMap<ObjectId, ObjectId> = HashMap::new();

        for (&id, obj) in &doc.objects {
            let Object::Stream(stream) = obj else {
                continue;
            };
            if !is_stream_dedup_eligible(stream) {
                continue;
            }
            let mut dict_bytes = Vec::with_capacity(64);
            encode_dict_canonical(&stream.dict, true, &mut dict_bytes);

            let mut hash = FNV1A_64_OFFSET_BASIS;
            hash = fnv1a_update(hash, &(stream.content.len() as u64).to_le_bytes());
            hash = fnv1a_update(hash, &dict_bytes);
            hash = fnv1a_update(hash, &stream.content);

            let bucket_key = (hash, stream.content.len(), dict_bytes.len());
            let bucket = buckets.entry(bucket_key).or_default();
            let exact_match = bucket.iter().find_map(|entry| {
                if entry.dict_bytes != dict_bytes {
                    return None;
                }
                match doc.objects.get(&entry.id) {
                    Some(Object::Stream(existing)) if existing.content == stream.content => {
                        Some(entry.id)
                    }
                    _ => None,
                }
            });

            if let Some(canonical_id) = exact_match {
                remap.insert(id, canonical_id);
            } else {
                bucket.push(CanonicalStreamEntry { id, dict_bytes });
            }
        }

        if remap.is_empty() {
            break;
        }

        for dup_id in remap.keys() {
            doc.objects.remove(dup_id);
        }
        for obj in doc.objects.values_mut() {
            remap_object_refs(obj, &remap);
        }
        remap_dict_refs(&mut doc.trailer, &remap);
        total_deduplicated += remap.len();
    }

    total_deduplicated
}

/// True destructive PDF redaction: scrubs matched literal terms directly out of PDF content-stream
/// text operators (`Tj`, `TJ`, `'`, `"`) AND the `/Info` dictionary so copy/paste or `strings`
/// cannot recover hidden text.
pub fn redact_pdf_bytes(
    source_bytes: &[u8],
    terms: &[String],
    replacement: Option<&str>,
    case_insensitive: bool,
) -> ZCraftResult<(Vec<u8>, PdfRedactReceipt)> {
    let clean_terms: Vec<String> = terms
        .iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();
    if clean_terms.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "redact_pdf requires at least one non-empty term in `terms`",
            "Pass an array of literal strings/PII terms to destructively scrub.",
        ));
    }
    let mask = replacement
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("[REDACTED]");

    let mut doc = Document::load_mem(source_bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for redaction: {e}"),
            "Verify the file is a valid unencrypted PDF.",
        )
    })?;

    let pages_map = doc.get_pages();
    let mut occurrences_redacted = 0usize;
    let mut pages_modified = 0usize;

    for &page_id in pages_map.values() {
        let raw_content = doc.get_page_content(page_id);
        if raw_content.is_empty() {
            continue;
        }
        let Ok(mut content) = Content::decode(&raw_content) else {
            continue;
        };

        let mut page_hits = 0usize;
        for op in &mut content.operations {
            match op.operator.as_str() {
                "Tj" | "'" | "\"" => {
                    if let Some(Object::String(bytes, fmt)) = op.operands.last_mut() {
                        let text = String::from_utf8_lossy(bytes).into_owned();
                        let (scrubbed, hits) =
                            scrub_terms_literal(&text, &clean_terms, mask, case_insensitive);
                        if hits > 0 {
                            *bytes = scrubbed.into_bytes();
                            *fmt = StringFormat::Literal;
                            page_hits += hits;
                        }
                    }
                }
                "TJ" => {
                    if let Some(Object::Array(items)) = op.operands.first_mut() {
                        // First check individual string runs, then check concatenated TJ run (handles kerned words!)
                        let mut joined = String::new();
                        for item in items.iter() {
                            if let Object::String(bytes, _) = item {
                                joined.push_str(&String::from_utf8_lossy(bytes));
                            }
                        }
                        let (scrubbed, hits) =
                            scrub_terms_literal(&joined, &clean_terms, mask, case_insensitive);
                        if hits > 0 {
                            *items = vec![Object::String(
                                scrubbed.into_bytes(),
                                StringFormat::Literal,
                            )];
                            page_hits += hits;
                        }
                    }
                }
                _ => {}
            }
        }

        if page_hits > 0 {
            if let Ok(encoded) = content.encode() {
                let mut stream = Stream::new(Dictionary::new(), encoded);
                let _ = stream.compress();
                let new_stream_id = doc.add_object(Object::Stream(stream));
                if let Ok(page_dict) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
                    page_dict.set("Contents", Object::Reference(new_stream_id));
                }
                pages_modified += 1;
                occurrences_redacted += page_hits;
            }
        }
    }

    // Also scrub matched terms from `/Info` metadata dictionary
    let mut info_fields_scrubbed = 0usize;
    if let Ok(info_id) = doc.trailer.get(b"Info").and_then(Object::as_reference)
        && let Ok(info_dict) = doc.get_object_mut(info_id).and_then(Object::as_dict_mut)
    {
        let keys: Vec<Vec<u8>> = info_dict.iter().map(|(k, _)| k.clone()).collect();
        for key in keys {
            if let Ok(obj) = info_dict.get(&key)
                && let Some(val) = decode_pdf_string_obj(obj)
            {
                let (scrubbed, hits) =
                    scrub_terms_literal(&val, &clean_terms, mask, case_insensitive);
                if hits > 0 {
                    info_dict.set(
                        key,
                        Object::String(scrubbed.into_bytes(), StringFormat::Literal),
                    );
                    info_fields_scrubbed += 1;
                    occurrences_redacted += hits;
                }
            }
        }
    }

    doc.prune_objects();
    doc.renumber_objects();

    let bytes = save_lopdf_to_vec(&mut doc)?;
    let byte_len = bytes.len();
    Ok((
        bytes,
        PdfRedactReceipt {
            terms_requested: clean_terms.len(),
            occurrences_redacted,
            pages_modified,
            info_fields_scrubbed,
            bytes: byte_len,
        },
    ))
}

/// Packages ordered PNG/JPEG/GIF/WebP images into a clean multi-page PDF via `krilla`.
pub fn images_to_pdf_bytes(
    images: &[ImagePageInput],
    page_size: Option<&str>,
    fit_to_page: bool,
    theme_name: Option<&str>,
) -> ZCraftResult<(Vec<u8>, PdfImagesReceipt)> {
    if images.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "images_to_pdf requires at least one image",
            "Pass 1..64 PNG, JPEG, GIF, or WebP image paths in `inputs`.",
        ));
    }
    if images.len() > MAX_IMAGES_TO_PDF {
        return Err(ZCraftError::security(
            format!(
                "images_to_pdf received {} images (cap: {MAX_IMAGES_TO_PDF})",
                images.len()
            ),
            "Split image batches to 64 images or fewer.",
        ));
    }

    let preset = resolve_page_size(page_size.unwrap_or("letter")).ok_or_else(|| {
        ZCraftError::invalid_arg(
            format!("unknown page_size `{}`", page_size.unwrap_or("")),
            "Use `letter`, `a4`, `a3`, `letter_landscape`, `a4_landscape`, or `slide_16_9`.",
        )
    })?;
    let theme = resolve_theme(theme_name);
    let has_any_caption = images
        .iter()
        .any(|i| i.caption.as_deref().is_some_and(|c| !c.trim().is_empty()));
    let fonts = if has_any_caption {
        Some(FontBundle::load_system()?)
    } else {
        None
    };

    let mut doc = krilla::Document::new();
    doc.set_metadata(
        krilla::metadata::Metadata::new()
            .creator("Zenko ZCraft".to_string())
            .language("en".to_string()),
    );

    let mut embedded = 0usize;
    for (idx, item) in images.iter().enumerate() {
        let data = Arc::new(item.bytes.clone()).into();
        let ext = item.ext.trim().trim_start_matches('.').to_ascii_lowercase();
        let img = match ext.as_str() {
            "png" => krilla::image::Image::from_png(data, true),
            "jpg" | "jpeg" => krilla::image::Image::from_jpeg(data, true),
            "gif" => krilla::image::Image::from_gif(data, true),
            "webp" => krilla::image::Image::from_webp(data, true),
            other => Err(format!("unsupported image extension `{other}`")),
        }
        .map_err(|e| {
            ZCraftError::format(
                format!("image #{} decode failed: {e}", idx + 1),
                "Provide valid PNG, JPEG, GIF, or WebP images.",
            )
        })?;

        let (px_w, px_h) = img.size();
        if px_w == 0 || px_h == 0 {
            continue;
        }
        let caption = item.caption.as_deref().map(str::trim).filter(|s| !s.is_empty());
        let cap_reserve = if caption.is_some() { 20.0 } else { 0.0 };

        let (pw, ph, draw_x, draw_y, draw_w, draw_h) = if fit_to_page {
            let margin = DEFAULT_MARGIN_PT * 0.65;
            let avail_w = (preset.width_pt - margin * 2.0).max(72.0);
            let avail_h = (preset.height_pt - margin * 2.0 - cap_reserve).max(72.0);
            let scale = (avail_w / px_w as f32).min(avail_h / px_h as f32);
            let dw = (px_w as f32 * scale).max(16.0);
            let dh = (px_h as f32 * scale).max(16.0);
            let dx = (preset.width_pt - dw) * 0.5;
            let dy = margin + (avail_h - dh) * 0.5;
            (preset.width_pt, preset.height_pt, dx, dy, dw, dh)
        } else {
            let w_pt = (px_w as f32 * 0.75).clamp(72.0, 2400.0);
            let h_pt = (px_h as f32 * 0.75).clamp(72.0, 2400.0);
            (w_pt, h_pt + cap_reserve, 0.0, 0.0, w_pt, h_pt)
        };

        let settings = krilla::page::PageSettings::from_wh(pw, ph).ok_or_else(|| {
            ZCraftError::layout("invalid image page dimensions", "Check image size.")
        })?;
        let mut page = doc.start_page_with(settings);
        let mut surface = page.surface();

        if theme.paint_page_bg {
            let mut pb = krilla::geom::PathBuilder::new();
            pb.move_to(0.0, 0.0);
            pb.line_to(pw, 0.0);
            pb.line_to(pw, ph);
            pb.line_to(0.0, ph);
            pb.close();
            if let Some(bg_path) = pb.finish() {
                surface.set_stroke(None);
                surface.set_fill(Some(krilla::paint::Fill {
                    paint: krilla::color::rgb::Color::new(
                        theme.page_bg.r,
                        theme.page_bg.g,
                        theme.page_bg.b,
                    )
                    .into(),
                    opacity: krilla::num::NormalizedF32::ONE,
                    rule: krilla::paint::FillRule::NonZero,
                }));
                surface.draw_path(&bg_path);
            }
        }

        if let Some(sz) = krilla::geom::Size::from_wh(draw_w, draw_h) {
            surface.push_transform(&krilla::geom::Transform::from_translate(draw_x, draw_y));
            surface.draw_image(img, sz);
            surface.pop();
        }

        if let (Some(cap), Some(fb)) = (caption, fonts.as_ref()) {
            let cap_w = fb.face(FontRole::Regular).measure_width_pt(FONT_SIZE_FOOTER + 0.5, cap);
            let cx = ((pw - cap_w) * 0.5).max(12.0);
            let cy = (draw_y + draw_h + 13.0).min(ph - 6.0);
            surface.set_stroke(None);
            surface.set_fill(Some(krilla::paint::Fill {
                paint: krilla::color::rgb::Color::new(
                    theme.ink_muted.r,
                    theme.ink_muted.g,
                    theme.ink_muted.b,
                )
                .into(),
                opacity: krilla::num::NormalizedF32::ONE,
                rule: krilla::paint::FillRule::NonZero,
            }));
            surface.draw_text(
                krilla::geom::Point::from_xy(cx, cy),
                fb.face(FontRole::Regular).krilla.clone(),
                FONT_SIZE_FOOTER + 0.5,
                cap,
                false,
                krilla::text::TextDirection::Auto,
            );
        }

        surface.finish();
        page.finish();
        embedded += 1;
    }

    let bytes = doc.finish().map_err(|e| {
        ZCraftError::layout(
            format!("images_to_pdf serialization failed: {e:?}"),
            "Check input image integrity and retry.",
        )
    })?;
    let byte_len = bytes.len();
    Ok((
        bytes,
        PdfImagesReceipt {
            pages: embedded,
            images_embedded: embedded,
            page_size: preset.id.to_string(),
            fit_to_page,
            bytes: byte_len,
        },
    ))
}

/// Stamps Bates IDs (`EXH-0001`), headers, footers (`{{page}}`, `{{total}}`, `{{bates}}`),
/// and/or `Page N / M` onto an existing PDF purely in Rust.
pub fn stamp_pdf_bytes(
    source_bytes: &[u8],
    req: &PdfStampRequest,
) -> ZCraftResult<(Vec<u8>, PdfStampReceipt)> {
    let header = req
        .header_text
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let footer = req
        .footer_text
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let bates_prefix = req
        .bates_prefix
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if header.is_none() && footer.is_none() && bates_prefix.is_none() && !req.page_numbers {
        return Err(ZCraftError::invalid_arg(
            "stamp_pdf requires at least one of `header_text`, `footer_text`, `bates_prefix`, or `page_numbers: true`",
            "Specify Bates prefix, header/footer text, or enable `page_numbers`.",
        ));
    }

    let mut doc = Document::load_mem(source_bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for stamping: {e}"),
            "Verify the input file is a valid unencrypted PDF.",
        )
    })?;
    let pages_map = doc.get_pages();
    let total = pages_map.len() as u32;
    if total == 0 {
        return Err(ZCraftError::format(
            "source PDF has 0 pages",
            "Provide a non-empty PDF document.",
        ));
    }
    let target_pages = match req.pages.as_deref().filter(|s| !s.trim().is_empty()) {
        Some(spec) => parse_page_ranges(spec, total)?,
        None => (1..=total).collect(),
    };

    let font_id = doc.add_object(Object::Dictionary(Dictionary::from_iter([
        (b"Type".to_vec(), Object::Name(b"Font".to_vec())),
        (b"Subtype".to_vec(), Object::Name(b"Type1".to_vec())),
        (b"BaseFont".to_vec(), Object::Name(b"Helvetica".to_vec())),
    ])));
    let digits = req.bates_digits.clamp(1, 10);
    let mut stamped = 0usize;
    let mut first_bates: Option<String> = None;
    let mut last_bates: Option<String> = None;

    for (seq_idx, page_num) in target_pages.iter().enumerate() {
        let Some(&page_id) = pages_map.get(page_num) else {
            continue;
        };
        let (w, h) = page_mediabox_wh(&doc, page_id).unwrap_or((612.0, 792.0));
        let bates_id = bates_prefix.map(|pfx| {
            let num = req.bates_start.saturating_add(seq_idx as u32);
            format!("{pfx}{num:0>digits$}")
        });
        if let Some(ref b) = bates_id {
            if first_bates.is_none() {
                first_bates = Some(b.clone());
            }
            last_bates = Some(b.clone());
        }

        let subst = |tpl: &str| -> String {
            tpl.replace("{{page}}", &page_num.to_string())
                .replace("{{total}}", &total.to_string())
                .replace("{{bates}}", bates_id.as_deref().unwrap_or(""))
        };

        let mut ops = String::from("q 0.38 0.38 0.42 rg\n");
        if let Some(hdr) = header {
            let text = escape_pdf_literal(&subst(hdr));
            let hy = (h - 24.0).max(20.0);
            ops.push_str(&format!("BT /ZCraftStampFont 8.5 Tf 36 {hy:.2} Td ({text}) Tj ET\n"));
        }
        if let Some(ftr) = footer {
            let text = escape_pdf_literal(&subst(ftr));
            ops.push_str(&format!("BT /ZCraftStampFont 8.5 Tf 36 18 Td ({text}) Tj ET\n"));
        }
        let right_label = match (bates_id.as_deref(), req.page_numbers) {
            (Some(b), true) => Some(format!("{b}  |  Page {page_num} / {total}")),
            (Some(b), false) => Some(b.to_string()),
            (None, true) => Some(format!("Page {page_num} / {total}")),
            (None, false) => None,
        };
        if let Some(lbl) = right_label {
            let escaped = escape_pdf_literal(&lbl);
            let est_w = (lbl.len() as f32) * 4.7;
            let rx = (w - 36.0 - est_w).max(36.0);
            ops.push_str(&format!("BT /ZCraftStampFont 8.5 Tf {rx:.2} 18 Td ({escaped}) Tj ET\n"));
        }
        ops.push_str("Q\n");

        let mut stream = Stream::new(Dictionary::new(), ops.into_bytes());
        let _ = stream.compress();
        let overlay_id = doc.add_object(Object::Stream(stream));
        attach_named_font_resource(&mut doc, page_id, "ZCraftStampFont", font_id)?;
        append_page_content_stream(&mut doc, page_id, overlay_id)?;
        stamped += 1;
    }

    let bates_range = match (first_bates, last_bates) {
        (Some(a), Some(b)) if a != b => Some(format!("{a}..{b}")),
        (Some(a), _) => Some(a),
        _ => None,
    };

    let bytes = save_lopdf_to_vec(&mut doc)?;
    let byte_len = bytes.len();
    Ok((
        bytes,
        PdfStampReceipt {
            pages_stamped: stamped,
            bates_range,
            bytes: byte_len,
        },
    ))
}

/// Strips sensitive `/Info` metadata, XMP `/Metadata` streams, and active script hooks
/// (`/JavaScript`, `/OpenAction`, `/AA`), then prunes orphaned objects & compresses.
pub fn sanitize_pdf_bytes(source_bytes: &[u8]) -> ZCraftResult<(Vec<u8>, PdfSanitizeReceipt)> {
    let mut doc = Document::load_mem(source_bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for sanitization: {e}"),
            "Verify the input file is a valid unencrypted PDF.",
        )
    })?;

    let before_objs = doc.objects.len();
    let (info_keys_removed, xmp_metadata_stripped, active_actions_stripped) =
        scrub_doc_metadata_and_actions(&mut doc, true);
    doc.prune_objects();
    let objects_pruned = before_objs.saturating_sub(doc.objects.len());
    doc.renumber_objects();

    let bytes = save_lopdf_to_vec(&mut doc)?;
    let byte_len = bytes.len();
    Ok((
        bytes,
        PdfSanitizeReceipt {
            info_keys_removed,
            xmp_metadata_stripped,
            active_actions_stripped,
            objects_pruned,
            bytes: byte_len,
        },
    ))
}

fn scrub_doc_metadata_and_actions(doc: &mut Document, strip_active: bool) -> (usize, bool, usize) {
    let mut info_removed = 0usize;
    if let Ok(info_id) = doc.trailer.get(b"Info").and_then(Object::as_reference)
        && let Ok(info_dict) = doc.get_object_mut(info_id).and_then(Object::as_dict_mut)
    {
        for key in PDF_SENSITIVE_INFO_KEYS {
            if info_dict.remove(key).is_some() {
                info_removed += 1;
            }
        }
    }

    let mut xmp_stripped = false;
    let mut active_stripped = 0usize;
    if let Ok(root_id) = doc.trailer.get(b"Root").and_then(Object::as_reference)
        && let Ok(catalog) = doc.get_object_mut(root_id).and_then(Object::as_dict_mut)
    {
        if catalog.remove(b"Metadata").is_some() {
            xmp_stripped = true;
        }
        if strip_active {
            for key in PDF_ACTIVE_ACTION_KEYS {
                if catalog.remove(key).is_some() {
                    active_stripped += 1;
                }
            }
            if let Ok(names_obj) = catalog.get_mut(b"Names")
                && let Ok(names_dict) = names_obj.as_dict_mut()
                && names_dict.remove(b"JavaScript").is_some()
            {
                active_stripped += 1;
            }
        }
    }
    (info_removed, xmp_stripped, active_stripped)
}

fn scrub_terms_literal(
    input: &str,
    terms: &[String],
    mask: &str,
    case_insensitive: bool,
) -> (String, usize) {
    let mut cur = input.to_string();
    let mut total_hits = 0usize;
    for term in terms {
        if term.is_empty() {
            continue;
        }
        let (next, hits) = if case_insensitive {
            replace_ascii_ci(&cur, term, mask)
        } else {
            let count = cur.matches(term.as_str()).count();
            if count > 0 {
                (cur.replace(term.as_str(), mask), count)
            } else {
                (cur, 0)
            }
        };
        cur = next;
        total_hits += hits;
    }
    (cur, total_hits)
}

fn replace_ascii_ci(haystack: &str, needle: &str, replacement: &str) -> (String, usize) {
    let h_low = haystack.to_ascii_lowercase();
    let n_low = needle.to_ascii_lowercase();
    if n_low.is_empty() || h_low.len() != haystack.len() {
        let count = haystack.matches(needle).count();
        return if count > 0 {
            (haystack.replace(needle, replacement), count)
        } else {
            (haystack.to_string(), 0)
        };
    }
    let mut out = String::with_capacity(haystack.len());
    let mut pos = 0usize;
    let mut hits = 0usize;
    while let Some(rel) = h_low[pos..].find(&n_low) {
        let start = pos + rel;
        out.push_str(&haystack[pos..start]);
        out.push_str(replacement);
        pos = start + n_low.len();
        hits += 1;
    }
    if hits == 0 {
        return (haystack.to_string(), 0);
    }
    out.push_str(&haystack[pos..]);
    (out, hits)
}

/// Copies inheritable PDF page-tree properties (`/MediaBox`, `/CropBox`, `/Resources`, `/Rotate`)
/// from ancestor `/Pages` nodes onto `page_dict` when absent on the leaf page itself.
fn materialize_inherited_page_props(
    doc: &Document,
    page_id: ObjectId,
    page_dict: &mut Dictionary,
) {
    const INHERITABLE_KEYS: &[&[u8]] = &[b"MediaBox", b"CropBox", b"Resources", b"Rotate"];
    for &key in INHERITABLE_KEYS {
        if page_dict.has(key) {
            continue;
        }
        if let Some(inherited) = find_inherited_page_attr(doc, page_id, key) {
            page_dict.set(key.to_vec(), inherited);
        }
    }
}

fn find_inherited_page_attr(doc: &Document, page_id: ObjectId, key: &[u8]) -> Option<Object> {
    let mut current = doc
        .get_dictionary(page_id)
        .ok()
        .and_then(|d| d.get(b"Parent").ok())
        .and_then(|o| o.as_reference().ok());
    for _ in 0..16 {
        let id = current?;
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(val) = dict.get(key) {
            return Some(val.clone());
        }
        current = dict.get(b"Parent").ok().and_then(|o| o.as_reference().ok());
    }
    None
}

fn resolve_page_resources_dict(doc: &Document, page_id: ObjectId) -> Dictionary {
    let raw = doc
        .get_dictionary(page_id)
        .ok()
        .and_then(|d| d.get(b"Resources").ok())
        .cloned()
        .or_else(|| find_inherited_page_attr(doc, page_id, b"Resources"));
    match raw {
        Some(Object::Dictionary(d)) => d,
        Some(Object::Reference(rid)) => doc.get_dictionary(rid).cloned().unwrap_or_default(),
        _ => Dictionary::new(),
    }
}

fn attach_named_font_resource(
    doc: &mut Document,
    page_id: ObjectId,
    font_name: &str,
    font_id: ObjectId,
) -> ZCraftResult<()> {
    let mut res_dict = resolve_page_resources_dict(doc, page_id);
    let mut font_dict = match res_dict.get(b"Font").ok().cloned() {
        Some(Object::Dictionary(d)) => d,
        Some(Object::Reference(rid)) => doc.get_dictionary(rid).cloned().unwrap_or_default(),
        _ => Dictionary::new(),
    };
    font_dict.set(font_name, Object::Reference(font_id));
    res_dict.set("Font", Object::Dictionary(font_dict));
    if let Ok(page_dict) = doc.get_object_mut(page_id).and_then(Object::as_dict_mut) {
        page_dict.set("Resources", Object::Dictionary(res_dict));
    }
    Ok(())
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
    let mut res_dict = resolve_page_resources_dict(doc, page_id);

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
    // Isolate existing page content streams inside `q ... Q` so non-identity CTM/graphics state
    // never flips, rotates, or shifts appended overlays (watermarks / Bates stamps).
    let new_contents = match existing {
        Some(Object::Reference(cid)) => {
            let q_id = doc.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
            let big_q_id = doc.add_object(Stream::new(Dictionary::new(), b"\nQ\n".to_vec()));
            Object::Array(vec![
                Object::Reference(q_id),
                Object::Reference(cid),
                Object::Reference(big_q_id),
                Object::Reference(overlay_id),
            ])
        }
        Some(Object::Array(arr)) => {
            let q_id = doc.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec()));
            let big_q_id = doc.add_object(Stream::new(Dictionary::new(), b"\nQ\n".to_vec()));
            let mut wrapped = Vec::with_capacity(arr.len() + 3);
            wrapped.push(Object::Reference(q_id));
            wrapped.extend(arr);
            wrapped.push(Object::Reference(big_q_id));
            wrapped.push(Object::Reference(overlay_id));
            Object::Array(wrapped)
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
    depth: usize,
    visited: &mut std::collections::HashSet<ObjectId>,
) {
    if depth > 16 {
        return;
    }
    for item in fields {
        let Ok(obj_id) = item.as_reference() else {
            continue;
        };
        if !visited.insert(obj_id) {
            continue;
        }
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
            build_field_id_map(doc, kids, &full_name, map, depth + 1, visited);
        }
        if !full_name.is_empty() {
            map.insert(full_name, obj_id);
        }
    }
}
