//! Lossless zero-regex `.docx` inspector into `ZCraftDoc` IR + revision/comment telemetry.

use crate::constants::{DOCUMENT_THEMES, MAX_EMBED_IMAGE_BYTES, Rgb8};
use crate::error::{ZCraftError, ZCraftResult};
use crate::ir::{CellAlign, DocumentFormat, ZCraftBlock, ZCraftDoc, ZCraftMetadata};
use crate::math::omml_to_latex;
use crate::ooxml::{OoxmlArchiveView, OoxmlRead, XmlEvent, decode_xml_entities, scan_xml_events};
use crate::slides::model::emu_to_pt;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocxInspectSummary {
    pub doc: ZCraftDoc,
    pub paragraph_count: usize,
    pub table_count: usize,
    pub tracked_insertions: usize,
    pub tracked_deletions: usize,
    pub comment_count: usize,
    pub header_parts: Vec<String>,
    pub footer_parts: Vec<String>,
    pub media_count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detected_theme: Option<String>,
}

pub fn inspect_docx_bytes(bytes: &[u8], path: Option<String>) -> ZCraftResult<DocxInspectSummary> {
    let archive = OoxmlArchiveView::from_bytes(bytes)?;
    inspect_docx_from_archive(&archive, bytes.len() as u64, path)
}

/// Inspects a `.docx` package and also extracts any referenced `word/media/*` raster assets
/// keyed by their `mem://word/media/...` virtual IR paths for pure-Rust DOCX -> PDF rendering.
pub fn inspect_docx_with_media(
    bytes: &[u8],
    path: Option<String>,
) -> ZCraftResult<(DocxInspectSummary, BTreeMap<String, Vec<u8>>)> {
    let archive = OoxmlArchiveView::from_bytes(bytes)?;
    let summary = inspect_docx_from_archive(&archive, bytes.len() as u64, path)?;
    let mut media = BTreeMap::new();
    collect_embedded_media_from_blocks(&archive, &summary.doc.blocks, &mut media);
    Ok((summary, media))
}

fn collect_embedded_media_from_blocks<A: OoxmlRead>(
    archive: &A,
    blocks: &[ZCraftBlock],
    out: &mut BTreeMap<String, Vec<u8>>,
) {
    const MAX_DOCX_MEDIA_LOAD: usize = 32;
    for block in blocks {
        if out.len() >= MAX_DOCX_MEDIA_LOAD {
            return;
        }
        match block {
            ZCraftBlock::Image { path, .. } => {
                if let Some(entry_name) = path.strip_prefix("mem://")
                    && !out.contains_key(path)
                    && let Ok(raw) = archive.read_entry(entry_name)
                    && !raw.is_empty()
                    && raw.len() <= MAX_EMBED_IMAGE_BYTES
                {
                    out.insert(path.clone(), raw);
                }
            }
            ZCraftBlock::Card { blocks: inner, .. } => {
                collect_embedded_media_from_blocks(archive, inner, out);
            }
            ZCraftBlock::Columns { columns, .. } => {
                for col in columns {
                    collect_embedded_media_from_blocks(archive, col, out);
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn inspect_docx_from_archive<A: OoxmlRead>(
    archive: &A,
    byte_size: u64,
    path: Option<String>,
) -> ZCraftResult<DocxInspectSummary> {
    let doc_xml = archive.read_entry_utf8("word/document.xml").map_err(|_| {
        ZCraftError::format(
            "invalid DOCX package: missing `word/document.xml`",
            "Verify the file is a valid `.docx` OpenXML Word document.",
        )
    })?;

    let mut metadata = ZCraftMetadata {
        byte_size,
        page_count: 1,
        ..Default::default()
    };
    if archive.contains("docProps/core.xml")
        && let Ok(core_xml) = archive.read_entry_utf8("docProps/core.xml")
    {
        extract_core_props(&core_xml, &mut metadata);
    }

    let mut header_parts = Vec::new();
    let mut footer_parts = Vec::new();
    let mut media_count = 0usize;
    for name in archive.entry_names() {
        if name.starts_with("word/header") && name.ends_with(".xml") {
            header_parts.push(name.clone());
        } else if name.starts_with("word/footer") && name.ends_with(".xml") {
            footer_parts.push(name.clone());
        } else if name.starts_with("word/media/") {
            media_count += 1;
        }
    }

    let comment_count = if archive.contains("word/comments.xml")
        && let Ok(cxml) = archive.read_entry_utf8("word/comments.xml")
    {
        scan_xml_events(&cxml)
            .iter()
            .filter(|ev| matches!(ev, XmlEvent::StartTag { name, .. } if local_name(name) == "comment"))
            .count()
    } else {
        0
    };

    let image_rels = if archive.contains("word/_rels/document.xml.rels")
        && let Ok(rels_xml) = archive.read_entry_utf8("word/_rels/document.xml.rels")
    {
        parse_document_image_rels(&rels_xml)
    } else {
        BTreeMap::new()
    };

    let detected_theme = detect_docx_theme_id(archive, &doc_xml);
    let parsed = parse_document_xml(&doc_xml, &image_rels);
    let mut raw_text = String::new();
    collect_blocks_raw_text(&parsed.blocks, &mut raw_text);

    // Estimate page count (~450 words/page minimum 1)
    let word_count = raw_text.split_whitespace().count();
    metadata.page_count = ((word_count / 450) as u32 + 1).max(1);
    if metadata.title.is_none()
        && let Some(first_heading) = parsed.blocks.iter().find_map(|b| match b {
            ZCraftBlock::Heading { text, .. } => Some(text.clone()),
            _ => None,
        })
    {
        metadata.title = Some(first_heading);
    }

    let mut doc = ZCraftDoc::new(DocumentFormat::Docx);
    doc.path = path;
    doc.metadata = metadata;
    doc.blocks = parsed.blocks;
    doc.raw_text = (!raw_text.is_empty()).then_some(raw_text);

    Ok(DocxInspectSummary {
        doc,
        paragraph_count: parsed.paragraph_count,
        table_count: parsed.table_count,
        tracked_insertions: parsed.tracked_insertions,
        tracked_deletions: parsed.tracked_deletions,
        comment_count,
        header_parts,
        footer_parts,
        media_count,
        detected_theme,
    })
}

fn collect_blocks_raw_text(blocks: &[ZCraftBlock], out: &mut String) {
    let push_line = |buf: &mut String, text: &str| {
        if text.is_empty() {
            return;
        }
        if !buf.is_empty() {
            buf.push('\n');
        }
        buf.push_str(text);
    };
    for block in blocks {
        match block {
            ZCraftBlock::Heading { text, .. }
            | ZCraftBlock::Paragraph { text, .. }
            | ZCraftBlock::CodeBlock { code: text, .. } => push_line(out, text),
            ZCraftBlock::Callout { title, text } => {
                if let Some(t) = title.as_deref().filter(|s| !s.is_empty()) {
                    push_line(out, &format!("{t}: {text}"));
                } else {
                    push_line(out, text);
                }
            }
            ZCraftBlock::BulletList { items } | ZCraftBlock::OrderedList { items } => {
                for item in items {
                    push_line(out, item);
                }
            }
            ZCraftBlock::TaskList { items } => {
                for item in items {
                    push_line(out, &item.text);
                }
            }
            ZCraftBlock::Table { headers, rows, .. } => {
                if !headers.is_empty() {
                    push_line(out, &headers.join(" | "));
                }
                for row in rows {
                    push_line(out, &row.join(" | "));
                }
            }
            ZCraftBlock::Card {
                title,
                subtitle,
                blocks: inner,
                ..
            } => {
                if let Some(t) = title.as_deref() {
                    push_line(out, t);
                }
                if let Some(sub) = subtitle.as_deref() {
                    push_line(out, sub);
                }
                collect_blocks_raw_text(inner, out);
            }
            ZCraftBlock::Columns { columns, .. } => {
                for col in columns {
                    collect_blocks_raw_text(col, out);
                }
            }
            _ => {}
        }
    }
}

/// Detects the closest registered Zenko 60/30/10 theme (`DOCUMENT_THEMES`) from
/// `word/document.xml` background/borders, `word/numbering.xml` bullet accents, and
/// `word/styles.xml` default ink color without hardcoding palette hex values.
fn detect_docx_theme_id<A: OoxmlRead>(archive: &A, doc_xml: &str) -> Option<String> {
    let mut page_bg: Option<Rgb8> = None;
    let mut border_colors: Vec<Rgb8> = Vec::new();
    let mut in_border_ctx = false;

    for ev in scan_xml_events(doc_xml) {
        match ev {
            XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } => {
                let loc = local_name(name);
                match loc {
                    "background" if page_bg.is_none() => {
                        if let Some(rgb) = extract_xml_attr(attrs_raw, "w:color")
                            .or_else(|| extract_xml_attr(attrs_raw, "color"))
                            .and_then(|v| Rgb8::from_hex(&v))
                        {
                            page_bg = Some(rgb);
                        }
                    }
                    "pBdr" | "tblBorders" | "tcBorders" => {
                        in_border_ctx = matches!(ev, XmlEvent::StartTag { .. });
                    }
                    "top" | "bottom" | "left" | "right" if in_border_ctx => {
                        if let Some(rgb) = extract_xml_attr(attrs_raw, "w:color")
                            .or_else(|| extract_xml_attr(attrs_raw, "color"))
                            .and_then(|v| Rgb8::from_hex(&v))
                            && border_colors.len() < 32
                            && !border_colors.contains(&rgb)
                        {
                            border_colors.push(rgb);
                        }
                    }
                    _ => {}
                }
            }
            XmlEvent::EndTag { name } => {
                if matches!(local_name(name), "pBdr" | "tblBorders" | "tcBorders") {
                    in_border_ctx = false;
                }
            }
            _ => {}
        }
    }

    let mut numbering_accents: Vec<Rgb8> = Vec::new();
    if archive.contains("word/numbering.xml")
        && let Ok(num_xml) = archive.read_entry_utf8("word/numbering.xml")
    {
        for ev in scan_xml_events(&num_xml) {
            if let XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } =
                ev
                && local_name(name) == "color"
                && let Some(rgb) = extract_xml_attr(attrs_raw, "w:val")
                    .or_else(|| extract_xml_attr(attrs_raw, "val"))
                    .and_then(|v| Rgb8::from_hex(&v))
                && !numbering_accents.contains(&rgb)
            {
                numbering_accents.push(rgb);
            }
        }
    }

    let mut default_ink: Option<Rgb8> = None;
    if archive.contains("word/styles.xml")
        && let Ok(st_xml) = archive.read_entry_utf8("word/styles.xml")
    {
        let mut in_doc_defaults = false;
        for ev in scan_xml_events(&st_xml) {
            match ev {
                XmlEvent::StartTag { name, .. } if local_name(name) == "docDefaults" => {
                    in_doc_defaults = true;
                }
                XmlEvent::EndTag { name } if local_name(name) == "docDefaults" => {
                    break;
                }
                XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw }
                    if in_doc_defaults && local_name(name) == "color" =>
                {
                    if let Some(rgb) = extract_xml_attr(attrs_raw, "w:val")
                        .or_else(|| extract_xml_attr(attrs_raw, "val"))
                        .and_then(|v| Rgb8::from_hex(&v))
                    {
                        default_ink = Some(rgb);
                        break;
                    }
                }
                _ => {}
            }
        }
    }

    let mut best: Option<(&'static str, i32)> = None;
    for theme in DOCUMENT_THEMES {
        let mut score = 0i32;
        if theme.paint_page_bg {
            if page_bg == Some(theme.page_bg) {
                score += 12;
            } else {
                score -= 10;
            }
        }
        if numbering_accents.contains(&theme.accent) {
            score += 8;
        } else if border_colors.contains(&theme.accent) {
            score += 6;
        }
        if default_ink == Some(theme.ink_primary) {
            score += 4;
        }
        if score >= 6 && best.is_none_or(|(_, prev)| score > prev) {
            best = Some((theme.id, score));
        }
    }

    best.map(|(id, _)| id.to_string())
}

struct ParsedDocumentBody {
    blocks: Vec<ZCraftBlock>,
    paragraph_count: usize,
    table_count: usize,
    tracked_insertions: usize,
    tracked_deletions: usize,
}

fn parse_document_image_rels(rels_xml: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for ev in scan_xml_events(rels_xml) {
        let attrs_raw = match ev {
            XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw }
                if local_name(name) == "Relationship" =>
            {
                attrs_raw
            }
            _ => continue,
        };
        let Some(id) = extract_xml_attr(attrs_raw, "Id") else {
            continue;
        };
        let Some(rel_type) = extract_xml_attr(attrs_raw, "Type") else {
            continue;
        };
        if !rel_type.ends_with("/image") {
            continue;
        }
        let Some(target) = extract_xml_attr(attrs_raw, "Target") else {
            continue;
        };
        let normalized = normalize_word_rel_target(&target);
        if !normalized.is_empty() {
            map.insert(id, normalized);
        }
    }
    map
}

fn normalize_word_rel_target(raw: &str) -> String {
    let trimmed = raw.trim().replace('\\', "/");
    let stripped = trimmed.trim_start_matches('/');
    if stripped.starts_with("word/") {
        stripped.to_string()
    } else if let Some(rest) = stripped.strip_prefix("../") {
        rest.to_string()
    } else {
        format!("word/{stripped}")
    }
}

#[derive(Default)]
struct TableCellBuilder {
    plain_text: String,
    blocks: Vec<ZCraftBlock>,
    in_tc_pr: bool,
    has_shading: bool,
}

#[derive(Default)]
struct TableBuilder {
    rows: Vec<Vec<TableCellBuilder>>,
    current_row: Vec<TableCellBuilder>,
    in_cell: bool,
    current_cell: TableCellBuilder,
    in_tbl_pr: bool,
    in_tbl_borders: bool,
    /// `[top, bottom, left, right, insideH, insideV]` -> `Some(true)` means explicitly `none`/`nil`.
    border_none_flags: [Option<bool>; 6],
    has_left_accent_border: bool,
    grid_widths: Vec<u32>,
}

impl TableBuilder {
    fn record_border_side(&mut self, side: &str, attrs_raw: &str) {
        let idx = match side {
            "top" => 0,
            "bottom" => 1,
            "left" => 2,
            "right" => 3,
            "insideH" => 4,
            "insideV" => 5,
            _ => return,
        };
        let val = extract_xml_attr(attrs_raw, "w:val")
            .or_else(|| extract_xml_attr(attrs_raw, "val"))
            .unwrap_or_default();
        let is_none = val.eq_ignore_ascii_case("none") || val.eq_ignore_ascii_case("nil");
        self.border_none_flags[idx] = Some(is_none);
        if idx == 2 && !is_none {
            let sz = extract_xml_attr(attrs_raw, "w:sz")
                .or_else(|| extract_xml_attr(attrs_raw, "sz"))
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0);
            if sz >= 16 {
                self.has_left_accent_border = true;
            }
        }
    }

    fn into_block(mut self, table_count: &mut usize) -> Option<ZCraftBlock> {
        if self.rows.is_empty() {
            return None;
        }
        let all_borders_none = self.border_none_flags.iter().all(|f| *f == Some(true));

        // 1. Borderless single-row multi-column layout table -> `ZCraftBlock::Columns`
        if self.rows.len() == 1
            && all_borders_none
            && (2..=4).contains(&self.rows[0].len())
        {
            let cells = self.rows.remove(0);
            let col_count = cells.len();
            let columns: Vec<Vec<ZCraftBlock>> = cells.into_iter().map(|c| c.blocks).collect();
            let has_any_content = columns.iter().any(|c| !c.is_empty());
            if has_any_content {
                let ratios = if self.grid_widths.len() == col_count
                    && self.grid_widths.iter().all(|&w| w > 0)
                {
                    let total: f32 = self.grid_widths.iter().map(|&w| w as f32).sum();
                    self.grid_widths
                        .iter()
                        .map(|&w| ((w as f32 / total) * 100.0).round() / 100.0)
                        .collect()
                } else {
                    Vec::new()
                };
                return Some(ZCraftBlock::Columns {
                    columns,
                    ratios,
                    gap_pt: Some(14.0),
                });
            }
        }

        // 2. Single-cell shaded or accent-railed container -> `ZCraftBlock::Card`
        if self.rows.len() == 1 && self.rows[0].len() == 1 {
            let cell = &self.rows[0][0];
            if (cell.has_shading || self.has_left_accent_border) && !cell.blocks.is_empty() {
                let mut inner = self.rows.remove(0).remove(0).blocks;
                let mut title = None;
                let mut subtitle = None;
                if inner.len() > 1
                    && let Some(ZCraftBlock::Paragraph {
                        text, bold: true, ..
                    }) = inner.first()
                {
                    title = Some(text.clone());
                    inner.remove(0);
                    if inner.len() > 1
                        && let Some(ZCraftBlock::Paragraph {
                            text,
                            muted: true,
                            bold: false,
                            ..
                        }) = inner.first()
                    {
                        subtitle = Some(text.clone());
                        inner.remove(0);
                    }
                }
                return Some(ZCraftBlock::Card {
                    title,
                    subtitle,
                    accent_bar: self.has_left_accent_border,
                    blocks: inner,
                });
            }
        }

        // 3. Standard data table -> `ZCraftBlock::Table`
        *table_count += 1;
        let mut plain_rows: Vec<Vec<String>> = self
            .rows
            .into_iter()
            .map(|row| row.into_iter().map(|c| c.plain_text).collect())
            .collect();
        let headers = plain_rows.remove(0);
        let alignments = vec![CellAlign::Left; headers.len()];
        Some(ZCraftBlock::Table {
            caption: None,
            headers,
            rows: plain_rows,
            alignments,
        })
    }
}

fn is_non_white_shading_fill(attrs_raw: &str) -> bool {
    let Some(fill) = extract_xml_attr(attrs_raw, "w:fill")
        .or_else(|| extract_xml_attr(attrs_raw, "fill"))
    else {
        return false;
    };
    let trimmed = fill.trim();
    !trimmed.is_empty()
        && !trimmed.eq_ignore_ascii_case("auto")
        && !trimmed.eq_ignore_ascii_case("ffffff")
}

fn is_monospace_font_attrs(attrs_raw: &str) -> bool {
    const MONO_HINTS: &[&str] = &["mono", "courier", "consolas", "menlo", "fira code", "jetbrains"];
    let Some(font) = extract_xml_attr(attrs_raw, "w:ascii")
        .or_else(|| extract_xml_attr(attrs_raw, "w:hAnsi"))
        .or_else(|| extract_xml_attr(attrs_raw, "ascii"))
    else {
        return false;
    };
    let lower = font.to_ascii_lowercase();
    MONO_HINTS.iter().any(|hint| lower.contains(hint))
}

#[derive(Default)]
struct ParaBuildState {
    text: String,
    style: Option<String>,
    has_num: bool,
    num_id: Option<u32>,
    in_ppr: bool,
    in_pbdr: bool,
    in_numpr: bool,
    has_shading: bool,
    /// `[top, bottom, left, right]`
    borders: [bool; 4],
    in_run: bool,
    in_rpr: bool,
    run_bold: bool,
    run_italic: bool,
    run_mono: bool,
    run_sz_half_pt: Option<u32>,
    run_text_buf: String,
    text_runs: usize,
    all_runs_bold: bool,
    all_runs_italic: bool,
    all_runs_mono: bool,
    max_sz_half_pt: Option<u32>,
    first_bold_prefix: Option<String>,
    images: Vec<ZCraftBlock>,
    equations: Vec<String>,
}

impl ParaBuildState {
    fn reset(&mut self) {
        self.text.clear();
        self.style = None;
        self.has_num = false;
        self.num_id = None;
        self.in_ppr = false;
        self.in_pbdr = false;
        self.in_numpr = false;
        self.has_shading = false;
        self.borders = [false; 4];
        self.in_run = false;
        self.in_rpr = false;
        self.run_bold = false;
        self.run_italic = false;
        self.run_mono = false;
        self.run_sz_half_pt = None;
        self.run_text_buf.clear();
        self.text_runs = 0;
        self.all_runs_bold = true;
        self.all_runs_italic = true;
        self.all_runs_mono = true;
        self.max_sz_half_pt = None;
        self.first_bold_prefix = None;
        self.images.clear();
        self.equations.clear();
    }

    fn flush_run(&mut self) {
        if !self.run_text_buf.is_empty() {
            let has_visible = !self.run_text_buf.trim().is_empty();
            if has_visible {
                if self.text_runs == 0 && self.run_bold {
                    self.first_bold_prefix = Some(self.run_text_buf.clone());
                }
                self.text_runs += 1;
                if !self.run_bold {
                    self.all_runs_bold = false;
                }
                if !self.run_italic {
                    self.all_runs_italic = false;
                }
                if !self.run_mono {
                    self.all_runs_mono = false;
                }
                if let Some(sz) = self.run_sz_half_pt {
                    self.max_sz_half_pt = Some(self.max_sz_half_pt.map_or(sz, |m| m.max(sz)));
                }
            }
            self.text.push_str(&self.run_text_buf);
            self.run_text_buf.clear();
        }
        self.in_run = false;
        self.in_rpr = false;
        self.run_bold = false;
        self.run_italic = false;
        self.run_mono = false;
        self.run_sz_half_pt = None;
    }

    fn emit_into(&mut self, target: &mut Vec<ZCraftBlock>, count_paragraphs: &mut usize, in_table: bool) {
        self.flush_run();
        let clean = self.text.trim().to_string();
        let clean_is_empty = clean.is_empty();

        if !clean_is_empty {
            if !in_table {
                *count_paragraphs += 1;
            }
            let is_code_block = self.has_shading && self.text_runs > 0 && self.all_runs_mono;
            let is_callout = self.has_shading
                && self.borders[2]
                && !(self.borders[0] && self.borders[1] && self.borders[3])
                && !is_code_block
                && self.equations.is_empty();

            if let Some(level) = heading_level_from_style(self.style.as_deref()) {
                target.push(ZCraftBlock::Heading { level, text: clean });
            } else if is_code_block {
                let code = self.text.trim_matches('\n').to_string();
                target.push(ZCraftBlock::CodeBlock {
                    language: None,
                    code,
                });
            } else if is_callout {
                let (title, body) = match self.first_bold_prefix.as_deref() {
                    Some(prefix) if prefix.trim_end().ends_with(':') => {
                        let trimmed_prefix = prefix.trim();
                        let label = trimmed_prefix.trim_end_matches(':').trim();
                        let rest = clean
                            .strip_prefix(trimmed_prefix)
                            .map(str::trim)
                            .unwrap_or(&clean);
                        if !label.is_empty() && label.len() <= 64 && !rest.is_empty() {
                            (Some(label.to_string()), rest.to_string())
                        } else {
                            (None, clean)
                        }
                    }
                    _ => (None, clean),
                };
                target.push(ZCraftBlock::Callout { title, text: body });
            } else if self.has_num {
                if self.num_id == Some(2) {
                    if let Some(ZCraftBlock::OrderedList { items }) = target.last_mut() {
                        items.push(clean);
                    } else {
                        target.push(ZCraftBlock::OrderedList { items: vec![clean] });
                    }
                } else if let Some(ZCraftBlock::BulletList { items }) = target.last_mut() {
                    items.push(clean);
                } else {
                    target.push(ZCraftBlock::BulletList { items: vec![clean] });
                }
            } else {
                let bold = self.text_runs > 0 && self.all_runs_bold;
                let italic = self.text_runs > 0 && self.all_runs_italic;
                let muted = !bold && self.max_sz_half_pt.is_some_and(|sz| sz <= 18);
                target.push(ZCraftBlock::Paragraph {
                    text: clean,
                    bold,
                    italic,
                    muted,
                });
            }
        }

        if !self.equations.is_empty() {
            if clean_is_empty {
                for eq in self.equations.drain(..) {
                    target.push(ZCraftBlock::Equation {
                        latex: eq,
                        label: None,
                    });
                }
            } else {
                let inline_eqs: Vec<String> =
                    self.equations.drain(..).map(|e| format!("${e}$")).collect();
                if let Some(ZCraftBlock::Paragraph { text, .. }) = target.last_mut() {
                    text.push(' ');
                    text.push_str(&inline_eqs.join(" "));
                }
            }
        }

        if !self.images.is_empty() {
            target.append(&mut self.images);
        }
    }
}

fn parse_document_xml(xml: &str, image_rels: &BTreeMap<String, String>) -> ParsedDocumentBody {
    let events = scan_xml_events(xml);
    let mut blocks = Vec::new();
    let mut paragraph_count = 0usize;
    let mut table_count = 0usize;
    let mut tracked_insertions = 0usize;
    let mut tracked_deletions = 0usize;

    let mut table_stack: Vec<TableBuilder> = Vec::new();
    let mut in_para = false;
    let mut para = ParaBuildState::default();

    let mut math_depth = 0usize;
    let mut math_xml_buf = String::new();

    let mut in_drawing = false;
    let mut draw_w_pt: Option<f32> = None;
    let mut draw_h_pt: Option<f32> = None;
    let mut draw_alt: Option<String> = None;
    let mut draw_rid: Option<String> = None;

    let mut in_text = false;
    let mut del_depth = 0usize;

    for ev in events {
        if math_depth > 0 {
            match ev {
                XmlEvent::StartTag { name, attrs_raw } => {
                    if local_name(name) == "oMath" {
                        math_depth += 1;
                    }
                    math_xml_buf.push('<');
                    math_xml_buf.push_str(name);
                    if !attrs_raw.trim().is_empty() {
                        math_xml_buf.push(' ');
                        math_xml_buf.push_str(attrs_raw.trim());
                    }
                    math_xml_buf.push('>');
                }
                XmlEvent::EmptyTag { name, attrs_raw } => {
                    math_xml_buf.push('<');
                    math_xml_buf.push_str(name);
                    if !attrs_raw.trim().is_empty() {
                        math_xml_buf.push(' ');
                        math_xml_buf.push_str(attrs_raw.trim());
                    }
                    math_xml_buf.push_str("/>");
                }
                XmlEvent::Text(raw) => math_xml_buf.push_str(raw),
                XmlEvent::EndTag { name } => {
                    math_xml_buf.push_str("</");
                    math_xml_buf.push_str(name);
                    math_xml_buf.push('>');
                    if local_name(name) == "oMath" {
                        math_depth = math_depth.saturating_sub(1);
                        if math_depth == 0 {
                            let latex = omml_to_latex(&math_xml_buf);
                            math_xml_buf.clear();
                            if !latex.is_empty() && in_para {
                                if table_stack.is_empty() {
                                    para.equations.push(latex);
                                } else {
                                    para.run_text_buf.push_str(&format!("${latex}$"));
                                }
                            }
                        }
                    }
                }
            }
            continue;
        }
        match ev {
            XmlEvent::StartTag { name, attrs_raw } => match local_name(name) {
                "oMath" if in_para && del_depth == 0 => {
                    math_depth = 1;
                    math_xml_buf.clear();
                    math_xml_buf.push_str("<m:oMath>");
                }
                "tbl" => {
                    table_stack.push(TableBuilder::default());
                }
                "tblPr" if !in_para => {
                    if let Some(tbl) = table_stack.last_mut()
                        && !tbl.in_cell
                    {
                        tbl.in_tbl_pr = true;
                    }
                }
                "tblBorders" if !in_para => {
                    if let Some(tbl) = table_stack.last_mut()
                        && tbl.in_tbl_pr
                    {
                        tbl.in_tbl_borders = true;
                    }
                }
                "tr" => {
                    if let Some(tbl) = table_stack.last_mut() {
                        tbl.current_row.clear();
                    }
                }
                "tc" => {
                    if let Some(tbl) = table_stack.last_mut() {
                        tbl.in_cell = true;
                        tbl.current_cell = TableCellBuilder::default();
                    }
                }
                "tcPr" if !in_para => {
                    if let Some(tbl) = table_stack.last_mut()
                        && tbl.in_cell
                    {
                        tbl.current_cell.in_tc_pr = true;
                    }
                }
                "p" => {
                    in_para = true;
                    para.reset();
                }
                "pPr" if in_para => {
                    para.in_ppr = true;
                }
                "pBdr" if in_para && para.in_ppr => {
                    para.in_pbdr = true;
                }
                "numPr" if in_para && para.in_ppr => {
                    para.has_num = true;
                    para.in_numpr = true;
                }
                "r" if in_para && del_depth == 0 => {
                    para.flush_run();
                    para.in_run = true;
                }
                "rPr" if in_para && para.in_run => {
                    para.in_rpr = true;
                }
                "drawing" if in_para && del_depth == 0 => {
                    in_drawing = true;
                    draw_w_pt = None;
                    draw_h_pt = None;
                    draw_alt = None;
                    draw_rid = None;
                }
                "extent" if in_drawing && draw_w_pt.is_none() => {
                    if let Some(cx) =
                        extract_xml_attr(attrs_raw, "cx").and_then(|v| v.parse::<i64>().ok())
                    {
                        let pt = emu_to_pt(cx);
                        if pt > 4.0 {
                            draw_w_pt = Some(pt);
                        }
                    }
                    if let Some(cy) =
                        extract_xml_attr(attrs_raw, "cy").and_then(|v| v.parse::<i64>().ok())
                    {
                        let pt = emu_to_pt(cy);
                        if pt > 4.0 {
                            draw_h_pt = Some(pt);
                        }
                    }
                }
                "docPr" if in_drawing && draw_alt.is_none() => {
                    draw_alt = extract_xml_attr(attrs_raw, "descr")
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| {
                            extract_xml_attr(attrs_raw, "name").filter(|s| !s.trim().is_empty())
                        });
                }
                "blip" if in_drawing && draw_rid.is_none() => {
                    draw_rid = extract_xml_attr(attrs_raw, "r:embed")
                        .or_else(|| extract_xml_attr(attrs_raw, "embed"));
                }
                "pStyle" if in_para => {
                    para.style = extract_xml_attr(attrs_raw, "w:val")
                        .or_else(|| extract_xml_attr(attrs_raw, "val"));
                }
                "ins" => {
                    tracked_insertions += 1;
                }
                "del" => {
                    tracked_deletions += 1;
                    del_depth += 1;
                }
                "t" if in_para && del_depth == 0 => {
                    in_text = true;
                }
                _ => {}
            },
            XmlEvent::EmptyTag { name, attrs_raw } => match local_name(name) {
                "gridCol" if !in_para => {
                    if let Some(tbl) = table_stack.last_mut()
                        && !tbl.in_cell
                        && let Some(w) = extract_xml_attr(attrs_raw, "w:w")
                            .or_else(|| extract_xml_attr(attrs_raw, "w"))
                            .and_then(|v| v.parse::<u32>().ok())
                    {
                        tbl.grid_widths.push(w);
                    }
                }
                side @ ("top" | "bottom" | "left" | "right" | "insideH" | "insideV") => {
                    if in_para && para.in_pbdr {
                        let val = extract_xml_attr(attrs_raw, "w:val")
                            .or_else(|| extract_xml_attr(attrs_raw, "val"))
                            .unwrap_or_default();
                        let active =
                            !val.eq_ignore_ascii_case("none") && !val.eq_ignore_ascii_case("nil");
                        match side {
                            "top" => para.borders[0] = active,
                            "bottom" => para.borders[1] = active,
                            "left" => para.borders[2] = active,
                            "right" => para.borders[3] = active,
                            _ => {}
                        }
                    } else if !in_para
                        && let Some(tbl) = table_stack.last_mut()
                        && tbl.in_tbl_borders
                    {
                        tbl.record_border_side(side, attrs_raw);
                    }
                }
                "shd" => {
                    if in_para && para.in_ppr && !para.in_rpr {
                        if is_non_white_shading_fill(attrs_raw) {
                            para.has_shading = true;
                        }
                    } else if !in_para
                        && let Some(tbl) = table_stack.last_mut()
                        && tbl.in_cell
                        && tbl.current_cell.in_tc_pr
                        && is_non_white_shading_fill(attrs_raw)
                    {
                        tbl.current_cell.has_shading = true;
                    }
                }
                "numId" if in_para && para.in_numpr => {
                    para.num_id = extract_xml_attr(attrs_raw, "w:val")
                        .or_else(|| extract_xml_attr(attrs_raw, "val"))
                        .and_then(|v| v.parse::<u32>().ok());
                }
                "extent" if in_drawing && draw_w_pt.is_none() => {
                    if let Some(cx) =
                        extract_xml_attr(attrs_raw, "cx").and_then(|v| v.parse::<i64>().ok())
                    {
                        let pt = emu_to_pt(cx);
                        if pt > 4.0 {
                            draw_w_pt = Some(pt);
                        }
                    }
                    if let Some(cy) =
                        extract_xml_attr(attrs_raw, "cy").and_then(|v| v.parse::<i64>().ok())
                    {
                        let pt = emu_to_pt(cy);
                        if pt > 4.0 {
                            draw_h_pt = Some(pt);
                        }
                    }
                }
                "docPr" if in_drawing && draw_alt.is_none() => {
                    draw_alt = extract_xml_attr(attrs_raw, "descr")
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| {
                            extract_xml_attr(attrs_raw, "name").filter(|s| !s.trim().is_empty())
                        });
                }
                "blip" if in_drawing && draw_rid.is_none() => {
                    draw_rid = extract_xml_attr(attrs_raw, "r:embed")
                        .or_else(|| extract_xml_attr(attrs_raw, "embed"));
                }
                "pStyle" if in_para => {
                    para.style = extract_xml_attr(attrs_raw, "w:val")
                        .or_else(|| extract_xml_attr(attrs_raw, "val"));
                }
                "rFonts" if in_para && para.in_rpr => {
                    if is_monospace_font_attrs(attrs_raw) {
                        para.run_mono = true;
                    }
                }
                "sz" if in_para && para.in_rpr => {
                    if let Some(sz) = extract_xml_attr(attrs_raw, "w:val")
                        .or_else(|| extract_xml_attr(attrs_raw, "val"))
                        .and_then(|v| v.parse::<u32>().ok())
                    {
                        para.run_sz_half_pt = Some(sz);
                    }
                }
                "b" if in_para && para.in_rpr => {
                    let off = extract_xml_attr(attrs_raw, "w:val")
                        .is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
                    if !off {
                        para.run_bold = true;
                    }
                }
                "i" if in_para && para.in_rpr => {
                    let off = extract_xml_attr(attrs_raw, "w:val")
                        .is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
                    if !off {
                        para.run_italic = true;
                    }
                }
                "tab" if in_para && del_depth == 0 => {
                    para.run_text_buf.push('\t');
                }
                "br" if in_para && del_depth == 0 => {
                    if extract_xml_attr(attrs_raw, "w:type").as_deref() == Some("page") {
                        if table_stack.is_empty() {
                            blocks.push(ZCraftBlock::PageBreak);
                        }
                    } else {
                        para.run_text_buf.push('\n');
                    }
                }
                "ins" => tracked_insertions += 1,
                "del" => tracked_deletions += 1,
                _ => {}
            },
            XmlEvent::Text(raw) if in_text && del_depth == 0 => {
                para.run_text_buf.push_str(&decode_xml_entities(raw));
            }
            XmlEvent::EndTag { name } => match local_name(name) {
                "t" => {
                    in_text = false;
                }
                "rPr" if in_para => {
                    para.in_rpr = false;
                }
                "r" if in_para => {
                    para.flush_run();
                }
                "pBdr" if in_para => {
                    para.in_pbdr = false;
                }
                "numPr" if in_para => {
                    para.in_numpr = false;
                }
                "pPr" if in_para => {
                    para.in_ppr = false;
                }
                "del" => {
                    del_depth = del_depth.saturating_sub(1);
                }
                "drawing" if in_drawing => {
                    in_drawing = false;
                    if let Some(rid) = draw_rid.take()
                        && let Some(target) = image_rels.get(&rid)
                    {
                        para.images.push(ZCraftBlock::Image {
                            path: format!("mem://{target}"),
                            caption: draw_alt.take(),
                            max_width_pt: draw_w_pt.take(),
                            max_height_pt: draw_h_pt.take(),
                        });
                    }
                }
                "p" if in_para => {
                    in_para = false;
                    para.flush_run();
                    let clean_plain = para.text.trim().to_string();
                    if let Some(tbl) = table_stack.last_mut()
                        && tbl.in_cell
                    {
                        if !clean_plain.is_empty() {
                            if !tbl.current_cell.plain_text.is_empty() {
                                tbl.current_cell.plain_text.push(' ');
                            }
                            tbl.current_cell.plain_text.push_str(&clean_plain);
                        }
                        para.emit_into(&mut tbl.current_cell.blocks, &mut paragraph_count, true);
                    } else {
                        para.emit_into(&mut blocks, &mut paragraph_count, false);
                    }
                }
                "tcPr" if !in_para => {
                    if let Some(tbl) = table_stack.last_mut()
                        && tbl.in_cell
                    {
                        tbl.current_cell.in_tc_pr = false;
                    }
                }
                "tc" => {
                    if let Some(tbl) = table_stack.last_mut()
                        && tbl.in_cell
                    {
                        tbl.in_cell = false;
                        let cell = std::mem::take(&mut tbl.current_cell);
                        tbl.current_row.push(cell);
                    }
                }
                "tr" => {
                    if let Some(tbl) = table_stack.last_mut()
                        && !tbl.current_row.is_empty()
                    {
                        let row = std::mem::take(&mut tbl.current_row);
                        tbl.rows.push(row);
                    }
                }
                "tblBorders" if !in_para => {
                    if let Some(tbl) = table_stack.last_mut() {
                        tbl.in_tbl_borders = false;
                    }
                }
                "tblPr" if !in_para => {
                    if let Some(tbl) = table_stack.last_mut() {
                        tbl.in_tbl_pr = false;
                    }
                }
                "tbl" => {
                    if let Some(finished) = table_stack.pop()
                        && let Some(block) = finished.into_block(&mut table_count)
                    {
                        if let Some(parent) = table_stack.last_mut()
                            && parent.in_cell
                        {
                            parent.current_cell.blocks.push(block);
                        } else {
                            blocks.push(block);
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    ParsedDocumentBody {
        blocks,
        paragraph_count,
        table_count,
        tracked_insertions,
        tracked_deletions,
    }
}

fn extract_core_props(xml: &str, meta: &mut ZCraftMetadata) {
    let mut current: Option<&str> = None;
    let mut buf = String::new();
    for ev in scan_xml_events(xml) {
        match ev {
            XmlEvent::StartTag { name, .. } => {
                let loc = local_name(name);
                if matches!(loc, "title" | "creator" | "subject") {
                    current = Some(loc);
                    buf.clear();
                }
            }
            XmlEvent::Text(t) if current.is_some() => {
                buf.push_str(&decode_xml_entities(t));
            }
            XmlEvent::EndTag { .. } => {
                if let Some(tag) = current.take() {
                    let val = buf.trim().to_string();
                    if !val.is_empty() {
                        match tag {
                            "title" => meta.title = Some(val),
                            "creator" => meta.author = Some(val),
                            "subject" => meta.subject = Some(val),
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

pub(crate) fn local_name(tag: &str) -> &str {
    tag.rsplit_once(':').map_or(tag, |(_, loc)| loc)
}

pub(crate) fn extract_xml_attr(attrs_raw: &str, attr_name: &str) -> Option<String> {
    let mut rest = attrs_raw;
    while !rest.is_empty() {
        rest = rest.trim_start();
        let eq = rest.find('=')?;
        let key = rest[..eq].trim();
        let after_eq = rest[eq + 1..].trim_start();
        let quote = after_eq.as_bytes().first().copied()?;
        if quote != b'"' && quote != b'\'' {
            return None;
        }
        let val_rest = &after_eq[1..];
        let end_q = val_rest.find(quote as char)?;
        let val = &val_rest[..end_q];
        if key == attr_name {
            return Some(decode_xml_entities(val));
        }
        rest = &val_rest[end_q + 1..];
    }
    None
}

fn heading_level_from_style(style: Option<&str>) -> Option<u8> {
    let s = style?.trim().to_ascii_lowercase();
    match s.as_str() {
        "title" | "heading1" | "heading 1" | "h1" => Some(1),
        "subtitle" | "heading2" | "heading 2" | "h2" => Some(2),
        "heading3" | "heading 3" | "h3" => Some(3),
        "heading4" | "heading 4" | "h4" => Some(4),
        "heading5" | "heading 5" | "h5" => Some(5),
        "heading6" | "heading 6" | "h6" => Some(6),
        _ => None,
    }
}
