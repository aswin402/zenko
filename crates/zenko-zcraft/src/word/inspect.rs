//! Lossless zero-regex `.docx` inspector into `ZCraftDoc` IR + revision/comment telemetry.

use crate::constants::MAX_EMBED_IMAGE_BYTES;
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

    let parsed = parse_document_xml(&doc_xml, &image_rels);
    let mut raw_text = String::new();
    for block in &parsed.blocks {
        match block {
            ZCraftBlock::Heading { text, .. } | ZCraftBlock::Paragraph { text, .. } => {
                if !raw_text.is_empty() {
                    raw_text.push('\n');
                }
                raw_text.push_str(text);
            }
            ZCraftBlock::Table { headers, rows, .. } => {
                if !headers.is_empty() {
                    if !raw_text.is_empty() {
                        raw_text.push('\n');
                    }
                    raw_text.push_str(&headers.join(" | "));
                }
                for row in rows {
                    raw_text.push('\n');
                    raw_text.push_str(&row.join(" | "));
                }
            }
            _ => {}
        }
    }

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
    })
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

fn parse_document_xml(xml: &str, image_rels: &BTreeMap<String, String>) -> ParsedDocumentBody {
    let events = scan_xml_events(xml);
    let mut blocks = Vec::new();
    let mut paragraph_count = 0usize;
    let mut table_count = 0usize;
    let mut tracked_insertions = 0usize;
    let mut tracked_deletions = 0usize;

    let mut in_table = false;
    let mut table_depth = 0usize;
    let mut current_table_rows: Vec<Vec<String>> = Vec::new();
    let mut current_row: Vec<String> = Vec::new();
    let mut in_cell = false;
    let mut cell_text = String::new();

    let mut in_para = false;
    let mut para_text = String::new();
    let mut para_style: Option<String> = None;
    let mut para_has_num = false;
    let mut para_bold = false;
    let mut para_italic = false;
    let mut para_images: Vec<ZCraftBlock> = Vec::new();
    let mut para_equations: Vec<String> = Vec::new();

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
                            if !latex.is_empty() {
                                if in_para && !in_table {
                                    para_equations.push(latex);
                                } else if in_para && in_cell {
                                    para_text.push_str(&format!("${latex}$"));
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
                    table_depth += 1;
                    if table_depth == 1 {
                        in_table = true;
                        current_table_rows.clear();
                    }
                }
                "tr" if in_table && table_depth == 1 => {
                    current_row.clear();
                }
                "tc" if in_table && table_depth == 1 => {
                    in_cell = true;
                    cell_text.clear();
                }
                "p" => {
                    in_para = true;
                    para_text.clear();
                    para_style = None;
                    para_has_num = false;
                    para_bold = false;
                    para_italic = false;
                    para_images.clear();
                    para_equations.clear();
                }
                "drawing" if in_para && del_depth == 0 => {
                    in_drawing = true;
                    draw_w_pt = None;
                    draw_h_pt = None;
                    draw_alt = None;
                    draw_rid = None;
                }
                "extent" if in_drawing && draw_w_pt.is_none() => {
                    if let Some(cx) = extract_xml_attr(attrs_raw, "cx").and_then(|v| v.parse::<i64>().ok()) {
                        let pt = emu_to_pt(cx);
                        if pt > 4.0 {
                            draw_w_pt = Some(pt);
                        }
                    }
                    if let Some(cy) = extract_xml_attr(attrs_raw, "cy").and_then(|v| v.parse::<i64>().ok()) {
                        let pt = emu_to_pt(cy);
                        if pt > 4.0 {
                            draw_h_pt = Some(pt);
                        }
                    }
                }
                "docPr" if in_drawing && draw_alt.is_none() => {
                    draw_alt = extract_xml_attr(attrs_raw, "descr")
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| extract_xml_attr(attrs_raw, "name").filter(|s| !s.trim().is_empty()));
                }
                "blip" if in_drawing && draw_rid.is_none() => {
                    draw_rid = extract_xml_attr(attrs_raw, "r:embed")
                        .or_else(|| extract_xml_attr(attrs_raw, "embed"));
                }
                "pStyle" if in_para => {
                    para_style = extract_xml_attr(attrs_raw, "w:val")
                        .or_else(|| extract_xml_attr(attrs_raw, "val"));
                }
                "numPr" if in_para => {
                    para_has_num = true;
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
                "extent" if in_drawing && draw_w_pt.is_none() => {
                    if let Some(cx) = extract_xml_attr(attrs_raw, "cx").and_then(|v| v.parse::<i64>().ok()) {
                        let pt = emu_to_pt(cx);
                        if pt > 4.0 {
                            draw_w_pt = Some(pt);
                        }
                    }
                    if let Some(cy) = extract_xml_attr(attrs_raw, "cy").and_then(|v| v.parse::<i64>().ok()) {
                        let pt = emu_to_pt(cy);
                        if pt > 4.0 {
                            draw_h_pt = Some(pt);
                        }
                    }
                }
                "docPr" if in_drawing && draw_alt.is_none() => {
                    draw_alt = extract_xml_attr(attrs_raw, "descr")
                        .filter(|s| !s.trim().is_empty())
                        .or_else(|| extract_xml_attr(attrs_raw, "name").filter(|s| !s.trim().is_empty()));
                }
                "blip" if in_drawing && draw_rid.is_none() => {
                    draw_rid = extract_xml_attr(attrs_raw, "r:embed")
                        .or_else(|| extract_xml_attr(attrs_raw, "embed"));
                }
                "pStyle" if in_para => {
                    para_style = extract_xml_attr(attrs_raw, "w:val")
                        .or_else(|| extract_xml_attr(attrs_raw, "val"));
                }
                "b" if in_para => {
                    let off = extract_xml_attr(attrs_raw, "w:val")
                        .is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
                    if !off {
                        para_bold = true;
                    }
                }
                "i" if in_para => {
                    let off = extract_xml_attr(attrs_raw, "w:val")
                        .is_some_and(|v| v == "0" || v.eq_ignore_ascii_case("false"));
                    if !off {
                        para_italic = true;
                    }
                }
                "tab" if in_para && del_depth == 0 => {
                    para_text.push('\t');
                }
                "br" if in_para && del_depth == 0 => {
                    if extract_xml_attr(attrs_raw, "w:type").as_deref() == Some("page") {
                        if !in_table {
                            blocks.push(ZCraftBlock::PageBreak);
                        }
                    } else {
                        para_text.push('\n');
                    }
                }
                "ins" => tracked_insertions += 1,
                "del" => tracked_deletions += 1,
                _ => {}
            },
            XmlEvent::Text(raw) if in_text && del_depth == 0 => {
                para_text.push_str(&decode_xml_entities(raw));
            }
            XmlEvent::EndTag { name } => match local_name(name) {
                "t" => {
                    in_text = false;
                }
                "del" => {
                    del_depth = del_depth.saturating_sub(1);
                }
                "drawing" if in_drawing => {
                    in_drawing = false;
                    if let Some(rid) = draw_rid.take()
                        && let Some(target) = image_rels.get(&rid)
                    {
                        para_images.push(ZCraftBlock::Image {
                            path: format!("mem://{target}"),
                            caption: draw_alt.take(),
                            max_width_pt: draw_w_pt.take(),
                            max_height_pt: draw_h_pt.take(),
                        });
                    }
                }
                "p" if in_para => {
                    in_para = false;
                    let clean = para_text.trim().to_string();
                    let clean_is_empty = clean.is_empty();
                    if in_table && in_cell {
                        if !clean_is_empty {
                            if !cell_text.is_empty() {
                                cell_text.push(' ');
                            }
                            cell_text.push_str(&clean);
                        }
                        para_images.clear();
                    } else {
                        if !clean_is_empty {
                            paragraph_count += 1;
                            if let Some(level) = heading_level_from_style(para_style.as_deref()) {
                                blocks.push(ZCraftBlock::Heading { level, text: clean });
                            } else if para_has_num {
                                if let Some(ZCraftBlock::BulletList { items }) = blocks.last_mut() {
                                    items.push(clean);
                                } else {
                                    blocks.push(ZCraftBlock::BulletList { items: vec![clean] });
                                }
                            } else {
                                blocks.push(ZCraftBlock::Paragraph {
                                    text: clean,
                                    bold: para_bold,
                                    italic: para_italic,
                                    muted: false,
                                });
                            }
                        }
                        if !para_equations.is_empty() {
                            if clean_is_empty {
                                for eq in para_equations.drain(..) {
                                    blocks.push(ZCraftBlock::Equation {
                                        latex: eq,
                                        label: None,
                                    });
                                }
                            } else {
                                let inline_eqs: Vec<String> =
                                    para_equations.drain(..).map(|e| format!("${e}$")).collect();
                                if let Some(ZCraftBlock::Paragraph { text, .. }) = blocks.last_mut() {
                                    text.push(' ');
                                    text.push_str(&inline_eqs.join(" "));
                                }
                            }
                        }
                        if !para_images.is_empty() {
                            blocks.append(&mut para_images);
                        }
                    }
                }
                "tc" if in_table && table_depth == 1 && in_cell => {
                    in_cell = false;
                    current_row.push(cell_text.trim().to_string());
                    cell_text.clear();
                }
                "tr" if in_table && table_depth == 1 => {
                    if !current_row.is_empty() {
                        current_table_rows.push(std::mem::take(&mut current_row));
                    }
                }
                "tbl" if in_table => {
                    table_depth = table_depth.saturating_sub(1);
                    if table_depth == 0 {
                        in_table = false;
                        if !current_table_rows.is_empty() {
                            table_count += 1;
                            let headers = current_table_rows.remove(0);
                            let alignments = vec![CellAlign::Left; headers.len()];
                            blocks.push(ZCraftBlock::Table {
                                caption: None,
                                headers,
                                rows: std::mem::take(&mut current_table_rows),
                                alignments,
                            });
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
