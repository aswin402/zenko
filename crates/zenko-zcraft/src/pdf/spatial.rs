//! Pure-Rust Marker-Inspired Spatial PDF Layout Engine (zero ML weights, zero Python, zero regex).
//!
//! Algorithms implemented natively over `lopdf` content streams:
//! 1. Full 2D CTM + Text Matrix (`q`/`Q`/`cm`/`BT`/`ET`/`Tm`/`Td`/`TD`/`T*`/`Tf`/`Tj`/`TJ`) span extractor
//! 2. Recursive XY-Cut Spatial Partitioning for true multi-column reading order
//! 3. Statistical running header / footer / page-number artifact stripper (digit-normalized signatures)
//! 4. Document-wide weighted font-size histogram for deterministic `#` / `##` / `###` heading inference
//! 5. X-interval coordinate-cluster table reconstructor for digital PDFs -> GFM Markdown tables
//! 6. Scanned-page & garbled-text detector (`needs_vision_ocr_pages`) for selective VLM escalation
//! 7. Heading-aware semantic RAG chunker with exact `(page, bbox)` grounding

use crate::constants::{
    PDF_FOOTER_BAND_RATIO, PDF_GARBLED_TEXT_MAX_RATIO, PDF_HEADER_BAND_RATIO,
    PDF_HEADING_H1_RATIO, PDF_HEADING_H2_RATIO, PDF_HEADING_H3_RATIO,
    PDF_RAG_DEFAULT_CHUNK_CHARS, PDF_RAG_MIN_CHUNK_CHARS, PDF_REPEAT_ARTIFACT_MIN_RATIO,
    PDF_SCANNED_MAX_PRINTABLE_CHARS, PDF_XYCUT_MIN_GUTTER_RATIO, PDF_XYCUT_MIN_PROSE_COL_CHARS,
    PDF_XYCUT_MIN_PROSE_COL_WORDS,
};
use crate::error::{ZCraftError, ZCraftResult};
use lopdf::content::Content;
use lopdf::{Document, Encoding, Object, ObjectId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct PdfBBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl PdfBBox {
    pub fn union(self, other: Self) -> Self {
        if self.w <= 0.0 && self.h <= 0.0 {
            return other;
        }
        if other.w <= 0.0 && other.h <= 0.0 {
            return self;
        }
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = (self.x + self.w).max(other.x + other.w);
        let y1 = (self.y + self.h).max(other.y + other.h);
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0).max(0.0),
            h: (y1 - y0).max(0.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpatialBlockKind {
    Heading,
    Paragraph,
    Table,
    ListItem,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfSpatialBlock {
    pub page: u32,
    pub kind: SpatialBlockKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading_level: Option<u8>,
    pub bbox: PdfBBox,
    pub font_size_pt: f32,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub table_rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfRagChunk {
    pub chunk_id: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub heading_path: Vec<String>,
    pub page_start: u32,
    pub page_end: u32,
    pub bbox: PdfBBox,
    pub char_count: usize,
    pub token_est: usize,
    pub markdown: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfSpatialOptions {
    pub strip_artifacts: bool,
    pub reconstruct_tables: bool,
    pub chunk_max_chars: usize,
}

impl Default for PdfSpatialOptions {
    fn default() -> Self {
        Self {
            strip_artifacts: true,
            reconstruct_tables: true,
            chunk_max_chars: PDF_RAG_DEFAULT_CHUNK_CHARS,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfSpatialReport {
    pub page_count: u32,
    pub body_font_pt: f32,
    pub artifacts_stripped: usize,
    pub tables_reconstructed: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub multi_column_pages: Vec<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs_vision_ocr_pages: Vec<u32>,
    pub markdown: String,
    pub blocks: Vec<PdfSpatialBlock>,
    pub chunks: Vec<PdfRagChunk>,
}

#[derive(Debug, Clone)]
struct TextSpan {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    font_size: f32,
    text: String,
}

impl TextSpan {
    fn x1(&self) -> f32 {
        self.x + self.w
    }

    fn y1(&self) -> f32 {
        self.y + self.h
    }

    fn bbox(&self) -> PdfBBox {
        PdfBBox {
            x: self.x,
            y: self.y,
            w: self.w,
            h: self.h,
        }
    }
}

#[derive(Debug, Clone)]
struct VisualLine {
    page: u32,
    bbox: PdfBBox,
    font_size: f32,
    cells: Vec<(f32, f32, String)>,
    text: String,
}

struct PageExtraction {
    page_num: u32,
    width_pt: f32,
    height_pt: f32,
    spans: Vec<TextSpan>,
    fallback_text: String,
    image_count: usize,
    garbage_chars: usize,
    total_chars: usize,
}

/// Lightweight span entry exported internally for coordinate-grounded PDF search & auto-highlighting.
#[derive(Debug, Clone)]
pub(crate) struct LocatedPageSpan {
    pub page: u32,
    pub page_height: f32,
    pub bbox: PdfBBox,
    pub text: String,
}

/// Extracts visual lines with top-left bounding boxes across every page for coordinate-grounded search.
pub(crate) fn extract_located_lines(doc: &Document) -> Vec<LocatedPageSpan> {
    let mut out = Vec::new();
    for (&page_num, &page_id) in &doc.get_pages() {
        let pe = extract_single_page(doc, page_num, page_id);
        let lines = cluster_region_into_lines(page_num, &pe.spans);
        for line in lines {
            out.push(LocatedPageSpan {
                page: page_num,
                page_height: pe.height_pt,
                bbox: line.bbox,
                text: line.text,
            });
        }
    }
    out
}

/// Runs Zenko's full pure-Rust Marker-inspired spatial layout extractor over a PDF byte stream.
pub fn extract_pdf_spatial(
    bytes: &[u8],
    opts: &PdfSpatialOptions,
) -> ZCraftResult<PdfSpatialReport> {
    let doc = Document::load_mem(bytes).map_err(|e| {
        ZCraftError::format(
            format!("failed to parse PDF for spatial extraction: {e}"),
            "Ensure the file is a valid unencrypted PDF document.",
        )
    })?;

    let pages_map = doc.get_pages();
    let page_count = pages_map.len() as u32;
    let mut extracted_pages = Vec::with_capacity(pages_map.len());
    let mut needs_vision_ocr_pages = Vec::new();

    for (&page_num, &page_id) in &pages_map {
        let pe = extract_single_page(&doc, page_num, page_id);
        let printable_chars: usize = if !pe.spans.is_empty() {
            pe.spans
                .iter()
                .map(|s| s.text.chars().filter(|c| !c.is_whitespace()).count())
                .sum()
        } else {
            pe.fallback_text
                .chars()
                .filter(|c| !c.is_whitespace())
                .count()
        };
        let garbage_ratio = if pe.total_chars > 0 {
            pe.garbage_chars as f32 / pe.total_chars as f32
        } else {
            0.0
        };
        let is_scanned = (printable_chars <= PDF_SCANNED_MAX_PRINTABLE_CHARS && pe.image_count > 0)
            || (pe.total_chars > 20 && garbage_ratio >= PDF_GARBLED_TEXT_MAX_RATIO);
        if is_scanned {
            needs_vision_ocr_pages.push(page_num);
        }
        extracted_pages.push(pe);
    }

    // 1. Order every page via Recursive XY-Cut and group into visual lines
    let mut multi_column_pages = Vec::new();
    let mut page_lines: Vec<(u32, f32, Vec<VisualLine>)> = Vec::with_capacity(extracted_pages.len());

    for pe in &extracted_pages {
        if pe.spans.is_empty() {
            // Fallback for PDFs with exotic Type3/custom streams where lopdf extract_text succeeded
            let mut synthetic = Vec::new();
            let mut cy = 72.0_f32;
            for line in pe.fallback_text.lines() {
                let clean = line.trim();
                if clean.is_empty() {
                    continue;
                }
                synthetic.push(VisualLine {
                    page: pe.page_num,
                    bbox: PdfBBox {
                        x: 54.0,
                        y: cy,
                        w: (pe.width_pt - 108.0).max(100.0),
                        h: 12.0,
                    },
                    font_size: 10.5,
                    cells: vec![(54.0, pe.width_pt - 54.0, clean.to_string())],
                    text: clean.to_string(),
                });
                cy += 14.0;
            }
            page_lines.push((pe.page_num, pe.height_pt, synthetic));
            continue;
        }

        let mut saw_column_split = false;
        let ordered_regions = xy_cut_regions(&pe.spans, pe.width_pt, 0, &mut saw_column_split);
        if saw_column_split {
            multi_column_pages.push(pe.page_num);
        }

        let mut lines = Vec::new();
        for region in ordered_regions {
            lines.extend(cluster_region_into_lines(pe.page_num, &region));
        }
        page_lines.push((pe.page_num, pe.height_pt, lines));
    }

    // 2. Statistical running header / footer / page-number artifact stripping
    let artifacts_stripped = if opts.strip_artifacts {
        strip_running_artifacts(&mut page_lines)
    } else {
        0
    };

    // 3. Weighted document-wide font-size histogram -> modal body font size
    let body_font_pt = infer_body_font_size(&page_lines);

    // 4. Reconstruct headings, tables, list items, and paragraphs into grounded spatial blocks
    let mut blocks = Vec::new();
    let mut tables_reconstructed = 0usize;
    for (_, _, lines) in &page_lines {
        let (page_blocks, tbl_count) = build_blocks_from_lines(lines, body_font_pt, opts.reconstruct_tables);
        tables_reconstructed += tbl_count;
        blocks.extend(page_blocks);
    }

    // 5. Render clean Markdown & build heading-aware grounded RAG chunks
    let markdown = render_blocks_to_markdown(&blocks);
    let chunks = build_semantic_rag_chunks(
        &blocks,
        opts.chunk_max_chars.max(PDF_RAG_MIN_CHUNK_CHARS),
    );

    Ok(PdfSpatialReport {
        page_count,
        body_font_pt: (body_font_pt * 10.0).round() / 10.0,
        artifacts_stripped,
        tables_reconstructed,
        multi_column_pages,
        needs_vision_ocr_pages,
        markdown,
        blocks,
        chunks,
    })
}

// ── 1. PDF Content-Stream CTM + Text Matrix Span Extractor ───────────────────

#[derive(Debug, Clone, Copy)]
struct Mat2D([f32; 6]);

impl Mat2D {
    const IDENTITY: Self = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);

    fn mul(self, rhs: Self) -> Self {
        let [a1, b1, c1, d1, e1, f1] = self.0;
        let [a2, b2, c2, d2, e2, f2] = rhs.0;
        Self([
            a1 * a2 + b1 * c2,
            a1 * b2 + b1 * d2,
            c1 * a2 + d1 * c2,
            c1 * b2 + d1 * d2,
            e1 * a2 + f1 * c2 + e2,
            e1 * b2 + f1 * d2 + f2,
        ])
    }

    fn translate(tx: f32, ty: f32) -> Self {
        Self([1.0, 0.0, 0.0, 1.0, tx, ty])
    }

    fn transform_point(self, x: f32, y: f32) -> (f32, f32) {
        let [a, b, c, d, e, f] = self.0;
        (a * x + c * y + e, b * x + d * y + f)
    }

    fn scale_y(self) -> f32 {
        let [_, _, c, d, _, _] = self.0;
        (c * c + d * d).sqrt().max(0.01)
    }
}

fn obj_as_f32(obj: &Object) -> Option<f32> {
    match obj {
        Object::Real(r) => Some(*r as f32),
        Object::Integer(i) => Some(*i as f32),
        _ => None,
    }
}

fn extract_single_page(doc: &Document, page_num: u32, page_id: ObjectId) -> PageExtraction {
    let (width_pt, height_pt) = page_mediabox_wh(doc, page_id).unwrap_or((612.0, 792.0));
    let mut image_count = count_page_image_xobjects(doc, page_id);
    let fallback_text = doc.extract_text(&[page_num]).unwrap_or_default();

    // Load page font encodings cleanly
    let mut font_encodings: HashMap<Vec<u8>, Encoding<'_>> = HashMap::new();
    if let Ok(fonts) = doc.get_page_fonts(page_id) {
        for (name, font_dict) in fonts {
            if let Ok(enc) = font_dict.get_font_encoding(doc) {
                font_encodings.insert(name, enc);
            }
        }
    }

    let raw_content = doc.get_page_content(page_id);
    if raw_content.is_empty() {
        return PageExtraction {
            page_num,
            width_pt,
            height_pt,
            spans: Vec::new(),
            fallback_text,
            image_count,
            garbage_chars: 0,
            total_chars: 0,
        };
    }
    let Ok(content) = Content::decode(&raw_content) else {
        return PageExtraction {
            page_num,
            width_pt,
            height_pt,
            spans: Vec::new(),
            fallback_text,
            image_count,
            garbage_chars: 0,
            total_chars: 0,
        };
    };

    let mut ctm = Mat2D::IDENTITY;
    let mut ctm_stack: Vec<Mat2D> = Vec::new();
    let mut in_text = false;
    let mut tm = Mat2D::IDENTITY;
    let mut tlm = Mat2D::IDENTITY;
    let mut leading = 0.0_f32;
    let mut font_size = 10.5_f32;
    let mut cur_font: Vec<u8> = Vec::new();

    let mut spans = Vec::new();
    let mut total_chars = 0usize;
    let mut garbage_chars = 0usize;

    for op in &content.operations {
        match op.operator.as_str() {
            "q" => ctm_stack.push(ctm),
            "Q" => {
                if let Some(prev) = ctm_stack.pop() {
                    ctm = prev;
                }
            }
            "cm" if op.operands.len() >= 6 => {
                if let (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)) = (
                    obj_as_f32(&op.operands[0]),
                    obj_as_f32(&op.operands[1]),
                    obj_as_f32(&op.operands[2]),
                    obj_as_f32(&op.operands[3]),
                    obj_as_f32(&op.operands[4]),
                    obj_as_f32(&op.operands[5]),
                ) {
                    ctm = Mat2D([a, b, c, d, e, f]).mul(ctm);
                }
            }
            "BT" => {
                in_text = true;
                tm = Mat2D::IDENTITY;
                tlm = Mat2D::IDENTITY;
            }
            "ET" => {
                in_text = false;
            }
            "Tf" if op.operands.len() >= 2 => {
                if let Ok(name) = op.operands[0].as_name() {
                    cur_font = name.to_vec();
                }
                if let Some(sz) = obj_as_f32(&op.operands[1]) {
                    font_size = sz.abs().clamp(3.0, 144.0);
                }
            }
            "TL" if !op.operands.is_empty() => {
                if let Some(tl) = obj_as_f32(&op.operands[0]) {
                    leading = tl;
                }
            }
            "Tm" if in_text && op.operands.len() >= 6 => {
                if let (Some(a), Some(b), Some(c), Some(d), Some(e), Some(f)) = (
                    obj_as_f32(&op.operands[0]),
                    obj_as_f32(&op.operands[1]),
                    obj_as_f32(&op.operands[2]),
                    obj_as_f32(&op.operands[3]),
                    obj_as_f32(&op.operands[4]),
                    obj_as_f32(&op.operands[5]),
                ) {
                    tm = Mat2D([a, b, c, d, e, f]);
                    tlm = tm;
                }
            }
            "Td" if in_text && op.operands.len() >= 2 => {
                if let (Some(tx), Some(ty)) =
                    (obj_as_f32(&op.operands[0]), obj_as_f32(&op.operands[1]))
                {
                    tlm = Mat2D::translate(tx, ty).mul(tlm);
                    tm = tlm;
                }
            }
            "TD" if in_text && op.operands.len() >= 2 => {
                if let (Some(tx), Some(ty)) =
                    (obj_as_f32(&op.operands[0]), obj_as_f32(&op.operands[1]))
                {
                    leading = -ty;
                    tlm = Mat2D::translate(tx, ty).mul(tlm);
                    tm = tlm;
                }
            }
            "T*" if in_text => {
                tlm = Mat2D::translate(0.0, -leading).mul(tlm);
                tm = tlm;
            }
            "Tj" | "'" | "\"" if in_text => {
                if op.operator == "'" || op.operator == "\"" {
                    tlm = Mat2D::translate(0.0, -leading).mul(tlm);
                    tm = tlm;
                }
                if let Some(raw_bytes) = op.operands.last().and_then(|o| o.as_str().ok()) {
                    let decoded = decode_pdf_bytes(&cur_font, &font_encodings, raw_bytes);
                    push_decoded_span(
                        &decoded,
                        height_pt,
                        font_size,
                        ctm,
                        &mut tm,
                        &mut spans,
                        &mut total_chars,
                        &mut garbage_chars,
                    );
                }
            }
            "TJ" if in_text => {
                if let Some(Ok(arr)) = op.operands.first().map(Object::as_array) {
                    let mut combined = String::new();
                    for item in arr {
                        match item {
                            Object::String(bytes, _) => {
                                combined.push_str(&decode_pdf_bytes(&cur_font, &font_encodings, bytes));
                            }
                            Object::Integer(adj) if *adj <= -180 => combined.push(' '),
                            Object::Real(adj) if *adj <= -180.0 => combined.push(' '),
                            _ => {}
                        }
                    }
                    push_decoded_span(
                        &combined,
                        height_pt,
                        font_size,
                        ctm,
                        &mut tm,
                        &mut spans,
                        &mut total_chars,
                        &mut garbage_chars,
                    );
                }
            }
            "BI" | "ID" => {
                image_count += 1;
            }
            _ => {}
        }
    }

    // If decoded content-stream spans look garbled (e.g. custom subset ToUnicode CMap) while
    // `lopdf::extract_text` extracted cleaner text, let the caller fall back seamlessly!
    let span_chars: usize = spans.iter().map(|s| s.text.len()).sum();
    if span_chars == 0 && !fallback_text.trim().is_empty() {
        total_chars = fallback_text.chars().count();
    }

    PageExtraction {
        page_num,
        width_pt,
        height_pt,
        spans,
        fallback_text,
        image_count,
        garbage_chars,
        total_chars,
    }
}

#[allow(clippy::too_many_arguments)]
fn push_decoded_span(
    text: &str,
    page_height: f32,
    font_size: f32,
    ctm: Mat2D,
    tm: &mut Mat2D,
    spans: &mut Vec<TextSpan>,
    total_chars: &mut usize,
    garbage_chars: &mut usize,
) {
    let mut cleaned = String::with_capacity(text.len());
    for ch in text.chars() {
        *total_chars += 1;
        if ch == '\u{FFFD}' || (ch.is_control() && !matches!(ch, '\t' | '\n' | '\r')) {
            *garbage_chars += 1;
        } else {
            cleaned.push(ch);
        }
    }
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return;
    }

    let combined = tm.mul(ctm);
    let eff_size = (font_size * combined.scale_y()).clamp(4.0, 144.0);
    let (px, py_bottom) = combined.transform_point(0.0, 0.0);
    // Convert PDF bottom-left origin to top-left origin
    let top_y = (page_height - py_bottom - eff_size * 0.85).max(0.0);
    let est_w = (trimmed.chars().count() as f32 * eff_size * 0.52).max(eff_size * 0.5);

    spans.push(TextSpan {
        x: px,
        y: top_y,
        w: est_w,
        h: eff_size * 1.15,
        font_size: eff_size,
        text: trimmed.to_string(),
    });
    // Advance text matrix cursor horizontally by approximate string width
    *tm = Mat2D::translate(trimmed.chars().count() as f32 * font_size * 0.52, 0.0).mul(*tm);
}

fn decode_pdf_bytes(
    font_name: &[u8],
    encodings: &HashMap<Vec<u8>, Encoding<'_>>,
    bytes: &[u8],
) -> String {
    if let Some(enc) = encodings.get(font_name)
        && let Ok(decoded) = Document::decode_text(enc, bytes)
        && !decoded.is_empty()
    {
        return decoded;
    }
    if bytes.starts_with(&[0xFE, 0xFF]) && bytes.len() >= 4 {
        let utf16: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&utf16);
    }
    String::from_utf8_lossy(bytes).into_owned()
}

fn page_mediabox_wh(doc: &Document, page_id: ObjectId) -> Option<(f32, f32)> {
    let mut cur = Some(page_id);
    for _ in 0..8 {
        let id = cur?;
        let dict = doc.get_dictionary(id).ok()?;
        if let Ok(arr) = dict.get(b"MediaBox").and_then(Object::as_array)
            && arr.len() >= 4
            && let (Some(x0), Some(y0), Some(x1), Some(y1)) = (
                obj_as_f32(&arr[0]),
                obj_as_f32(&arr[1]),
                obj_as_f32(&arr[2]),
                obj_as_f32(&arr[3]),
            )
        {
            return Some(((x1 - x0).abs(), (y1 - y0).abs()));
        }
        cur = dict.get(b"Parent").and_then(Object::as_reference).ok();
    }
    None
}

fn count_page_image_xobjects(doc: &Document, page_id: ObjectId) -> usize {
    let Ok((res_opt, res_ids)) = doc.get_page_resources(page_id) else {
        return 0;
    };
    let mut count = 0usize;
    if let Some(res_dict) = res_opt {
        count += count_images_in_resource_dict(doc, res_dict);
    }
    for rid in res_ids {
        if let Ok(res_dict) = doc.get_dictionary(rid) {
            count += count_images_in_resource_dict(doc, res_dict);
        }
    }
    count
}

fn count_images_in_resource_dict(doc: &Document, res_dict: &lopdf::Dictionary) -> usize {
    let Ok(xobj_obj) = res_dict.get(b"XObject") else {
        return 0;
    };
    let xobj_dict = match xobj_obj {
        Object::Dictionary(d) => Some(d),
        Object::Reference(r) => doc.get_dictionary(*r).ok(),
        _ => None,
    };
    let Some(dict) = xobj_dict else {
        return 0;
    };
    let mut count = 0usize;
    for (_, val) in dict.iter() {
        let stream_dict = match val {
            Object::Stream(s) => Some(&s.dict),
            Object::Reference(r) => doc.get_object(*r).ok().and_then(|o| match o {
                Object::Stream(s) => Some(&s.dict),
                Object::Dictionary(d) => Some(d),
                _ => None,
            }),
            _ => None,
        };
        if stream_dict
            .and_then(|d| d.get(b"Subtype").ok())
            .and_then(|o| o.as_name().ok())
            == Some(b"Image")
        {
            count += 1;
        }
    }
    count
}

// ── 2. Recursive XY-Cut Multi-Column Spatial Partitioning ────────────────────

/// Recursively partitions a set of spans via projection-profile XY-Cut:
/// 1. First attempts a clean horizontal Y-cut separating full-width banners/footers from body columns
/// 2. Next attempts a clean vertical X-cut when a wide vertical gutter separates multi-line columns
/// 3. Falls back cleanly to a single reading-order region.
fn xy_cut_regions(
    spans: &[TextSpan],
    page_w: f32,
    depth: usize,
    saw_column_split: &mut bool,
) -> Vec<Vec<TextSpan>> {
    if spans.len() <= 3 || depth >= 6 {
        return vec![spans.to_vec()];
    }

    // Attempt vertical X-cut first when ALL spans cleanly split across a vertical gutter with >=2 lines per side
    let min_x_gutter = (page_w * PDF_XYCUT_MIN_GUTTER_RATIO).max(16.0);
    if let Some(split_x) = find_widest_gutter(
        spans.iter().map(|s| (s.x, s.x1())).collect(),
        min_x_gutter,
    ) {
        let (left, right): (Vec<TextSpan>, Vec<TextSpan>) = spans
            .iter()
            .cloned()
            .partition(|s| (s.x + s.x1()) * 0.5 < split_x);

        let left_lines = distinct_y_bands(&left);
        let right_lines = distinct_y_bands(&right);
        // Only treat as true multi-column prose (and NOT a tabular grid!) when BOTH sides have
        // multi-line vertical depth, overlap in Y, and carry prose-length multi-word lines.
        if left_lines >= 2
            && right_lines >= 2
            && vertical_ranges_overlap(&left, &right)
            && is_prose_column(&left)
            && is_prose_column(&right)
        {
            *saw_column_split = true;
            let mut out = xy_cut_regions(&left, page_w, depth + 1, saw_column_split);
            out.extend(xy_cut_regions(&right, page_w, depth + 1, saw_column_split));
            return out;
        }
    }

    // Attempt horizontal Y-cut separating top full-width banner / bottom section from columns
    let avg_h = spans.iter().map(|s| s.h).sum::<f32>() / spans.len().max(1) as f32;
    let min_y_gutter = (avg_h * 1.15).max(12.0);
    if let Some(split_y) = find_widest_gutter(
        spans.iter().map(|s| (s.y, s.y1())).collect(),
        min_y_gutter,
    ) {
        let (top, bottom): (Vec<TextSpan>, Vec<TextSpan>) = spans
            .iter()
            .cloned()
            .partition(|s| (s.y + s.y1()) * 0.5 < split_y);
        if !top.is_empty() && !bottom.is_empty() {
            let mut out = xy_cut_regions(&top, page_w, depth + 1, saw_column_split);
            out.extend(xy_cut_regions(&bottom, page_w, depth + 1, saw_column_split));
            return out;
        }
    }

    vec![spans.to_vec()]
}

fn find_widest_gutter(mut intervals: Vec<(f32, f32)>, min_gap: f32) -> Option<f32> {
    if intervals.len() < 2 {
        return None;
    }
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f32, f32)> = Vec::with_capacity(intervals.len());
    for (start, end) in intervals {
        if let Some(last) = merged.last_mut()
            && start <= last.1
        {
            last.1 = last.1.max(end);
            continue;
        }
        merged.push((start, end));
    }
    let mut best_gap = min_gap;
    let mut best_mid = None;
    for pair in merged.windows(2) {
        let gap = pair[1].0 - pair[0].1;
        if gap >= best_gap {
            best_gap = gap;
            best_mid = Some((pair[0].1 + pair[1].0) * 0.5);
        }
    }
    best_mid
}

fn distinct_y_bands(spans: &[TextSpan]) -> usize {
    let mut ys: Vec<f32> = spans.iter().map(|s| s.y).collect();
    ys.sort_by(f32::total_cmp);
    let mut count = 0usize;
    let mut last_y = f32::NEG_INFINITY;
    for y in ys {
        if y - last_y > 6.0 {
            count += 1;
            last_y = y;
        }
    }
    count
}

fn is_prose_column(spans: &[TextSpan]) -> bool {
    if spans.is_empty() {
        return false;
    }
    let lines = cluster_region_into_lines(0, spans);
    if lines.len() < 2 {
        return false;
    }
    let total_chars: usize = lines.iter().map(|l| l.text.chars().count()).sum();
    let total_words: usize = lines
        .iter()
        .map(|l| l.text.split_whitespace().count())
        .sum();
    let avg_chars = total_chars as f32 / lines.len() as f32;
    let avg_words = total_words as f32 / lines.len() as f32;
    avg_chars >= PDF_XYCUT_MIN_PROSE_COL_CHARS && avg_words >= PDF_XYCUT_MIN_PROSE_COL_WORDS
}

fn vertical_ranges_overlap(a: &[TextSpan], b: &[TextSpan]) -> bool {
    let a_min = a.iter().map(|s| s.y).fold(f32::INFINITY, f32::min);
    let a_max = a.iter().map(|s| s.y1()).fold(f32::NEG_INFINITY, f32::max);
    let b_min = b.iter().map(|s| s.y).fold(f32::INFINITY, f32::min);
    let b_max = b.iter().map(|s| s.y1()).fold(f32::NEG_INFINITY, f32::max);
    let overlap = a_max.min(b_max) - a_min.max(b_min);
    overlap > 12.0
}

fn cluster_region_into_lines(page: u32, spans: &[TextSpan]) -> Vec<VisualLine> {
    if spans.is_empty() {
        return Vec::new();
    }
    let mut sorted = spans.to_vec();
    sorted.sort_by(|a, b| a.y.total_cmp(&b.y).then_with(|| a.x.total_cmp(&b.x)));

    let mut groups: Vec<Vec<TextSpan>> = Vec::new();
    for sp in sorted {
        if let Some(last_group) = groups.last_mut()
            && let Some(anchor) = last_group.first()
        {
            let tol = (anchor.font_size.min(sp.font_size) * 0.45).clamp(3.0, 9.0);
            if (sp.y - anchor.y).abs() <= tol {
                last_group.push(sp);
                continue;
            }
        }
        groups.push(vec![sp]);
    }

    let mut lines = Vec::with_capacity(groups.len());
    for mut g in groups {
        g.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut bbox = PdfBBox::default();
        let mut weighted_fs = 0.0_f32;
        let mut total_w = 0.0_f32;
        for sp in &g {
            bbox = bbox.union(sp.bbox());
            let w = sp.text.chars().count().max(1) as f32;
            weighted_fs += sp.font_size * w;
            total_w += w;
        }
        let avg_fs = if total_w > 0.0 {
            weighted_fs / total_w
        } else {
            10.5
        };

        // Group spans separated by large horizontal gaps into table cell candidates
        let cell_gap_thresh = (avg_fs * 1.8).max(14.0);
        let mut cells: Vec<(f32, f32, String)> = Vec::new();
        for sp in &g {
            if let Some(last) = cells.last_mut()
                && sp.x - last.1 <= cell_gap_thresh
            {
                let needs_space = (sp.x - last.1) > (sp.font_size * 0.16)
                    && !last.2.ends_with(' ')
                    && !sp.text.starts_with(' ');
                if needs_space {
                    last.2.push(' ');
                }
                last.2.push_str(&sp.text);
                last.1 = last.1.max(sp.x1());
                continue;
            }
            cells.push((sp.x, sp.x1(), sp.text.clone()));
        }

        let full_text = cells
            .iter()
            .map(|(_, _, t)| t.trim())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        if !full_text.is_empty() {
            lines.push(VisualLine {
                page,
                bbox,
                font_size: avg_fs,
                cells,
                text: full_text,
            });
        }
    }
    lines
}

// ── 3. Statistical Running Header / Footer / Page-Number Stripper ────────────

fn normalize_artifact_signature(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut in_digits = false;
    let mut prev_ws = true;
    for ch in raw.trim().chars() {
        if ch.is_ascii_digit() {
            if !in_digits {
                out.push('#');
                in_digits = true;
                prev_ws = false;
            }
        } else if ch.is_whitespace() {
            in_digits = false;
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            in_digits = false;
            prev_ws = false;
            out.push(ch.to_ascii_lowercase());
        }
    }
    out.trim().to_string()
}

fn is_page_number_chrome(sig: &str) -> bool {
    matches!(
        sig,
        "#" | "- # -" | "page #" | "page # / #" | "page # of #" | "# / #" | "# of #"
    )
}

fn strip_running_artifacts(page_lines: &mut [(u32, f32, Vec<VisualLine>)]) -> usize {
    let total_pages = page_lines.len();
    if total_pages < 2 {
        return 0;
    }

    let mut sig_page_hits: HashMap<String, usize> = HashMap::new();
    for (_, page_h, lines) in page_lines.iter() {
        let header_cut = *page_h * PDF_HEADER_BAND_RATIO;
        let footer_cut = *page_h * (1.0 - PDF_FOOTER_BAND_RATIO);
        let mut seen_on_page = std::collections::HashSet::new();
        for line in lines {
            if line.bbox.y <= header_cut || line.bbox.y >= footer_cut {
                let sig = normalize_artifact_signature(&line.text);
                if !sig.is_empty() && seen_on_page.insert(sig.clone()) {
                    *sig_page_hits.entry(sig).or_insert(0) += 1;
                }
            }
        }
    }

    let min_hits = ((total_pages as f32) * PDF_REPEAT_ARTIFACT_MIN_RATIO)
        .ceil()
        .max(2.0) as usize;
    let mut stripped = 0usize;

    for (_, page_h, lines) in page_lines.iter_mut() {
        let header_cut = *page_h * PDF_HEADER_BAND_RATIO;
        let footer_cut = *page_h * (1.0 - PDF_FOOTER_BAND_RATIO);
        let before = lines.len();
        lines.retain(|line| {
            let in_chrome_band = line.bbox.y <= header_cut || line.bbox.y >= footer_cut;
            if !in_chrome_band {
                return true;
            }
            let sig = normalize_artifact_signature(&line.text);
            let is_repeating = sig_page_hits.get(&sig).copied().unwrap_or(0) >= min_hits;
            !(is_repeating || is_page_number_chrome(&sig))
        });
        stripped += before.saturating_sub(lines.len());
    }
    stripped
}

// ── 4. Weighted Font-Size Histogram & Table/Block Reconstruction ─────────────

fn infer_body_font_size(page_lines: &[(u32, f32, Vec<VisualLine>)]) -> f32 {
    let mut buckets: BTreeMap<i32, usize> = BTreeMap::new();
    for (_, _, lines) in page_lines {
        for line in lines {
            let key = (line.font_size * 2.0).round() as i32; // 0.5pt buckets
            *buckets.entry(key).or_insert(0) += line.text.chars().count().max(1);
        }
    }
    buckets
        .into_iter()
        .max_by_key(|(_, weight)| *weight)
        .map(|(bucket, _)| (bucket as f32) * 0.5)
        .unwrap_or(10.5)
        .clamp(6.0, 24.0)
}

fn classify_heading_level(line: &VisualLine, body_font_pt: f32) -> Option<u8> {
    if line.cells.len() > 1 || line.text.chars().count() > 140 {
        return None;
    }
    let ratio = line.font_size / body_font_pt.max(1.0);
    match ratio {
        r if r >= PDF_HEADING_H1_RATIO => Some(1),
        r if r >= PDF_HEADING_H2_RATIO => Some(2),
        r if r >= PDF_HEADING_H3_RATIO => Some(3),
        _ => None,
    }
}

fn is_bullet_line(text: &str) -> bool {
    let t = text.trim_start();
    t.starts_with("• ")
        || t.starts_with("- ")
        || t.starts_with("* ")
        || t.starts_with("– ")
        || t.starts_with("▪ ")
}

fn build_blocks_from_lines(
    lines: &[VisualLine],
    body_font_pt: f32,
    reconstruct_tables: bool,
) -> (Vec<PdfSpatialBlock>, usize) {
    let mut blocks = Vec::new();
    let mut tables_count = 0usize;
    let mut i = 0usize;

    while i < lines.len() {
        // Check for contiguous multi-cell table block (>=2 rows each with >=2 horizontal cells)
        if reconstruct_tables && lines[i].cells.len() >= 2 {
            let mut end = i + 1;
            while end < lines.len()
                && lines[end].cells.len() >= 2
                && (lines[end].bbox.y - lines[end - 1].bbox.y) <= (body_font_pt * 3.5).max(34.0)
            {
                end += 1;
            }
            if end - i >= 2 {
                let table_slice = &lines[i..end];
                let rows = align_table_columns(table_slice);
                let mut bbox = PdfBBox::default();
                for l in table_slice {
                    bbox = bbox.union(l.bbox);
                }
                let md_preview = format_table_markdown(&rows);
                blocks.push(PdfSpatialBlock {
                    page: table_slice[0].page,
                    kind: SpatialBlockKind::Table,
                    heading_level: None,
                    bbox,
                    font_size_pt: table_slice[0].font_size,
                    text: md_preview,
                    table_rows: rows,
                });
                tables_count += 1;
                i = end;
                continue;
            }
        }

        let line = &lines[i];
        if let Some(level) = classify_heading_level(line, body_font_pt) {
            blocks.push(PdfSpatialBlock {
                page: line.page,
                kind: SpatialBlockKind::Heading,
                heading_level: Some(level),
                bbox: line.bbox,
                font_size_pt: line.font_size,
                text: line.text.clone(),
                table_rows: Vec::new(),
            });
            i += 1;
            continue;
        }

        if is_bullet_line(&line.text) {
            blocks.push(PdfSpatialBlock {
                page: line.page,
                kind: SpatialBlockKind::ListItem,
                heading_level: None,
                bbox: line.bbox,
                font_size_pt: line.font_size,
                text: line.text.clone(),
                table_rows: Vec::new(),
            });
            i += 1;
            continue;
        }

        // Merge consecutive close body lines into one clean paragraph!
        let mut para_text = line.text.clone();
        let mut para_bbox = line.bbox;
        let base_fs = line.font_size;
        let mut j = i + 1;
        while j < lines.len() {
            let next = &lines[j];
            let v_gap = next.bbox.y - (lines[j - 1].bbox.y + lines[j - 1].bbox.h);
            let same_para = next.cells.len() == 1
                && classify_heading_level(next, body_font_pt).is_none()
                && !is_bullet_line(&next.text)
                && (next.font_size - base_fs).abs() <= 1.5
                && v_gap <= (base_fs * 0.95).max(9.0)
                && v_gap >= -base_fs;
            if !same_para {
                break;
            }
            if para_text.ends_with('-') {
                para_text.pop();
                para_text.push_str(&next.text);
            } else {
                para_text.push(' ');
                para_text.push_str(&next.text);
            }
            para_bbox = para_bbox.union(next.bbox);
            j += 1;
        }

        blocks.push(PdfSpatialBlock {
            page: line.page,
            kind: SpatialBlockKind::Paragraph,
            heading_level: None,
            bbox: para_bbox,
            font_size_pt: base_fs,
            text: para_text,
            table_rows: Vec::new(),
        });
        i = j;
    }

    (blocks, tables_count)
}

fn align_table_columns(lines: &[VisualLine]) -> Vec<Vec<String>> {
    // Cluster cell X-start anchors into canonical column boundaries
    let mut anchors: Vec<f32> = Vec::new();
    for line in lines {
        for &(x0, _, _) in &line.cells {
            if !anchors.iter().any(|&a| (a - x0).abs() <= 18.0) {
                anchors.push(x0);
            }
        }
    }
    anchors.sort_by(f32::total_cmp);
    let col_count = anchors.len().max(2);

    let mut rows = Vec::with_capacity(lines.len());
    for line in lines {
        let mut row = vec![String::new(); col_count];
        for (x0, _, text) in &line.cells {
            let col_idx = anchors
                .iter()
                .enumerate()
                .min_by(|(_, a), (_, b)| (**a - *x0).abs().total_cmp(&(**b - *x0).abs()))
                .map(|(idx, _)| idx)
                .unwrap_or(0);
            if !row[col_idx].is_empty() {
                row[col_idx].push(' ');
            }
            row[col_idx].push_str(&text.trim().replace('|', "\\|"));
        }
        rows.push(row);
    }
    rows
}

fn format_table_markdown(rows: &[Vec<String>]) -> String {
    let Some((hdr, body)) = rows.split_first() else {
        return String::new();
    };
    let mut md = String::new();
    md.push_str("| ");
    md.push_str(&hdr.join(" | "));
    md.push_str(" |\n| ");
    md.push_str(&vec!["---"; hdr.len()].join(" | "));
    md.push_str(" |\n");
    for r in body {
        md.push_str("| ");
        md.push_str(&r.join(" | "));
        md.push_str(" |\n");
    }
    md.trim_end().to_string()
}

fn render_block_markdown(block: &PdfSpatialBlock) -> String {
    match block.kind {
        SpatialBlockKind::Heading => {
            let hashes = "#".repeat(usize::from(block.heading_level.unwrap_or(2).clamp(1, 6)));
            format!("{hashes} {}", block.text)
        }
        SpatialBlockKind::Table => block.text.clone(),
        SpatialBlockKind::ListItem => {
            let clean = block
                .text
                .trim_start_matches(['•', '-', '*', '–', '▪'])
                .trim();
            format!("- {clean}")
        }
        SpatialBlockKind::Paragraph => block.text.clone(),
    }
}

fn render_blocks_to_markdown(blocks: &[PdfSpatialBlock]) -> String {
    let mut out = String::new();
    let mut prev_list = false;
    for block in blocks {
        let rendered = render_block_markdown(block);
        let is_list = block.kind == SpatialBlockKind::ListItem;
        if !out.is_empty() {
            if is_list && prev_list {
                out.push('\n');
            } else {
                out.push_str("\n\n");
            }
        }
        out.push_str(&rendered);
        prev_list = is_list;
    }
    out
}

// ── 5. Heading-Aware Semantic RAG Chunker with (page, bbox) Grounding ────────

fn build_semantic_rag_chunks(blocks: &[PdfSpatialBlock], max_chars: usize) -> Vec<PdfRagChunk> {
    let mut chunks = Vec::new();
    let mut heading_stack: Vec<(u8, String)> = Vec::new();

    let mut cur_md = String::new();
    let mut cur_headings: Vec<String> = Vec::new();
    let mut cur_page_start = 0u32;
    let mut cur_page_end = 0u32;
    let mut cur_bbox = PdfBBox::default();

    let flush = |chunks: &mut Vec<PdfRagChunk>,
                 cur_md: &mut String,
                 cur_headings: &[String],
                 p_start: &mut u32,
                 p_end: &mut u32,
                 bbox: &mut PdfBBox| {
        let trimmed = cur_md.trim().to_string();
        if trimmed.is_empty() {
            cur_md.clear();
            return;
        }
        let char_count = trimmed.chars().count();
        chunks.push(PdfRagChunk {
            chunk_id: chunks.len(),
            heading_path: cur_headings.to_vec(),
            page_start: *p_start,
            page_end: *p_end,
            bbox: *bbox,
            char_count,
            token_est: char_count.div_ceil(4),
            markdown: trimmed,
        });
        cur_md.clear();
        *p_start = 0;
        *p_end = 0;
        *bbox = PdfBBox::default();
    };

    for block in blocks {
        let rendered = render_block_markdown(block);
        if block.kind == SpatialBlockKind::Heading {
            flush(
                &mut chunks,
                &mut cur_md,
                &cur_headings,
                &mut cur_page_start,
                &mut cur_page_end,
                &mut cur_bbox,
            );
            let lvl = block.heading_level.unwrap_or(2);
            while heading_stack.last().is_some_and(|(l, _)| *l >= lvl) {
                heading_stack.pop();
            }
            heading_stack.push((lvl, block.text.clone()));
            cur_headings = heading_stack.iter().map(|(_, t)| t.clone()).collect();
        }

        if !cur_md.is_empty() && cur_md.len() + rendered.len() + 2 > max_chars {
            flush(
                &mut chunks,
                &mut cur_md,
                &cur_headings,
                &mut cur_page_start,
                &mut cur_page_end,
                &mut cur_bbox,
            );
        }

        if cur_page_start == 0 {
            cur_page_start = block.page;
        }
        cur_page_end = block.page;
        cur_bbox = cur_bbox.union(block.bbox);
        if !cur_md.is_empty() {
            cur_md.push_str("\n\n");
        }
        cur_md.push_str(&rendered);
    }

    flush(
        &mut chunks,
        &mut cur_md,
        &cur_headings,
        &mut cur_page_start,
        &mut cur_page_end,
        &mut cur_bbox,
    );
    chunks
}
