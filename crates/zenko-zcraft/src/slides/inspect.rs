//! Lossless pure-Rust `.pptx` (PresentationML) inspector built over `OoxmlArchive` +
//! zero-regex XML FSM (`scan_xml_events`).

use crate::error::{ZCraftError, ZCraftResult};
use crate::ir::{DocumentFormat, PageSummary, ZCraftBlock, ZCraftDoc, ZCraftMetadata};
use crate::ooxml::{OoxmlArchiveView, OoxmlRead, XmlEvent, decode_xml_entities, scan_xml_events};
use crate::slides::model::{
    DeckModel, ParsedShape, ParsedSlide, ParsedSlideChart, ParsedSlideImage, ParsedSlideTable,
    SlideBox, emu_to_pt,
};
use crate::word::inspect::{extract_xml_attr, local_name};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlideMetaSummary {
    pub index: usize,
    pub title: Option<String>,
    pub shape_count: usize,
    pub table_count: usize,
    pub has_notes: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PptxInspectSummary {
    pub doc: ZCraftDoc,
    pub slide_width_pt: f32,
    pub slide_height_pt: f32,
    pub slides: Vec<SlideMetaSummary>,
    pub master_count: usize,
    pub layout_count: usize,
    pub chart_count: usize,
    pub media_count: usize,
}

pub fn parse_pptx_deck(bytes: &[u8]) -> ZCraftResult<DeckModel> {
    let archive = OoxmlArchiveView::from_bytes(bytes)?;
    parse_pptx_from_archive(&archive)
}

pub(crate) fn parse_pptx_from_archive<A: OoxmlRead>(archive: &A) -> ZCraftResult<DeckModel> {
    let pres_xml = archive.read_entry_utf8("ppt/presentation.xml").map_err(|_| {
        ZCraftError::format(
            "invalid PPTX package: missing `ppt/presentation.xml`",
            "Verify the file is a valid `.pptx` PowerPoint presentation.",
        )
    })?;

    let rel_map = if archive.contains("ppt/_rels/presentation.xml.rels")
        && let Ok(rels_xml) = archive.read_entry_utf8("ppt/_rels/presentation.xml.rels")
    {
        parse_rels_map(&rels_xml)
    } else {
        HashMap::new()
    };

    let (slide_rids, slide_width_pt, slide_height_pt) = parse_presentation_structure(&pres_xml);
    let mut deck = DeckModel {
        title: None,
        author: None,
        slide_width_pt,
        slide_height_pt,
        slides: Vec::with_capacity(slide_rids.len()),
    };

    if archive.contains("docProps/core.xml")
        && let Ok(core_xml) = archive.read_entry_utf8("docProps/core.xml")
    {
        extract_core_meta(&core_xml, &mut deck);
    }

    for (idx, rid) in slide_rids.into_iter().enumerate() {
        let xml_path = rel_map
            .get(&rid)
            .map(|t| normalize_ppt_target(t))
            .unwrap_or_else(|| format!("ppt/slides/slide{}.xml", idx + 1));

        let mut slide = ParsedSlide {
            index: idx,
            xml_path: xml_path.clone(),
            ..Default::default()
        };

        let mut chart_refs: Vec<(SlideBox, String)> = Vec::new();
        let mut pic_refs: Vec<(SlideBox, String)> = Vec::new();
        if let Ok(slide_xml) = archive.read_entry_utf8(&xml_path) {
            parse_slide_xml(&slide_xml, &mut slide, &mut chart_refs, &mut pic_refs);
        }

        // Check slide rels for associated notesSlide, embedded DrawingML charts & pictures
        let rels_path = slide_rels_path(&xml_path);
        if archive.contains(&rels_path)
            && let Ok(s_rels) = archive.read_entry_utf8(&rels_path)
        {
            if let Some(notes_target) = find_notes_target(&s_rels) {
                let notes_path = normalize_slide_relative_target(&notes_target);
                if archive.contains(&notes_path)
                    && let Ok(notes_xml) = archive.read_entry_utf8(&notes_path)
                {
                    let text = extract_plain_notes(&notes_xml);
                    if !text.trim().is_empty() {
                        slide.notes = Some(text);
                    }
                    slide.notes_xml_path = Some(notes_path);
                }
            }
            if !chart_refs.is_empty() || !pic_refs.is_empty() {
                let slide_rel_map = parse_rels_map(&s_rels);
                for (bounds, rid) in chart_refs {
                    if let Some(target) = slide_rel_map.get(&rid) {
                        let c_path = normalize_slide_relative_target(target);
                        if let Ok(c_xml) = archive.read_entry_utf8(&c_path)
                            && let Some(chart) = crate::charts::parse_chart_space_xml(&c_xml)
                        {
                            slide.charts.push(ParsedSlideChart { bounds, chart });
                        }
                    }
                }
                for (bounds, rid) in pic_refs {
                    if let Some(target) = slide_rel_map.get(&rid) {
                        let m_path = normalize_slide_relative_target(target);
                        if let Ok(raw_bytes) = archive.read_entry(&m_path) {
                            let ext = m_path
                                .rsplit_once('.')
                                .map(|(_, e)| e.to_ascii_lowercase())
                                .unwrap_or_default();
                            slide.images.push(ParsedSlideImage {
                                bounds,
                                media_path: m_path,
                                ext,
                                bytes: raw_bytes.to_vec(),
                            });
                        }
                    }
                }
            }
        }

        deck.slides.push(slide);
    }

    Ok(deck)
}

pub fn inspect_pptx_bytes(
    bytes: &[u8],
    display_path: Option<String>,
) -> ZCraftResult<PptxInspectSummary> {
    let archive = OoxmlArchiveView::from_bytes(bytes)?;
    let deck = parse_pptx_from_archive(&archive)?;

    let mut doc = ZCraftDoc::new(DocumentFormat::Pptx);
    doc.path = display_path;
    doc.metadata = ZCraftMetadata {
        title: deck.title.clone(),
        author: deck.author.clone(),
        page_count: deck.slides.len() as u32,
        byte_size: bytes.len() as u64,
        ..Default::default()
    };

    let mut slide_metas = Vec::with_capacity(deck.slides.len());
    let mut raw_chunks = Vec::new();

    for slide in &deck.slides {
        let title = slide.title_text();
        slide_metas.push(SlideMetaSummary {
            index: slide.index,
            title: title.clone(),
            shape_count: slide.shapes.len(),
            table_count: slide.tables.len(),
            has_notes: slide.notes.is_some(),
            notes: slide.notes.clone(),
        });

        let heading_text = title
            .clone()
            .unwrap_or_else(|| format!("Slide {}", slide.index + 1));
        doc.blocks.push(ZCraftBlock::Heading {
            level: 1,
            text: heading_text.clone(),
        });

        let mut slide_lines = vec![heading_text.clone()];
        let mut skipped_primary_title = false;
        for shape in &slide.shapes {
            if shape.name == "FooterSlideNum" || shape.paragraphs.is_empty() {
                continue;
            }
            if shape.is_title
                && !skipped_primary_title
                && shape.paragraphs.join(" ").trim() == heading_text.trim()
            {
                skipped_primary_title = true;
                continue;
            }
            if shape.is_mono {
                let code = shape.paragraphs.join("\n");
                slide_lines.push(code.clone());
                doc.blocks.push(ZCraftBlock::CodeBlock {
                    language: None,
                    code,
                });
            } else {
                for p in &shape.paragraphs {
                    slide_lines.push(p.clone());
                    doc.blocks.push(ZCraftBlock::Paragraph {
                        text: p.clone(),
                        bold: false,
                        italic: false,
                        muted: false,
                    });
                }
            }
        }
        for tbl in &slide.tables {
            if let Some((first, rest)) = tbl.rows.split_first() {
                doc.blocks.push(ZCraftBlock::Table {
                    caption: None,
                    headers: first.clone(),
                    rows: rest.to_vec(),
                    alignments: Vec::new(),
                });
                for row in &tbl.rows {
                    slide_lines.push(row.join(" | "));
                }
            }
        }
        if let Some(ref notes) = slide.notes {
            slide_lines.push(format!("Notes: {notes}"));
        }

        let joined = slide_lines.join("\n");
        doc.pages.push(PageSummary {
            page: (slide.index + 1) as u32,
            width_pt: deck.slide_width_pt,
            height_pt: deck.slide_height_pt,
            char_count: joined.chars().count(),
        });
        raw_chunks.push(joined);
    }

    doc.raw_text = Some(raw_chunks.join("\n\n---\n\n"));

    let mut master_count = 0usize;
    let mut layout_count = 0usize;
    let mut chart_count = 0usize;
    let mut media_count = 0usize;
    for name in archive.entry_names() {
        if name.starts_with("ppt/slideMasters/") && name.ends_with(".xml") {
            master_count += 1;
        } else if name.starts_with("ppt/slideLayouts/") && name.ends_with(".xml") {
            layout_count += 1;
        } else if name.starts_with("ppt/charts/") && name.ends_with(".xml") {
            chart_count += 1;
        } else if name.starts_with("ppt/media/") {
            media_count += 1;
        }
    }

    Ok(PptxInspectSummary {
        doc,
        slide_width_pt: deck.slide_width_pt,
        slide_height_pt: deck.slide_height_pt,
        slides: slide_metas,
        master_count,
        layout_count,
        chart_count,
        media_count,
    })
}

fn parse_rels_map(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for ev in scan_xml_events(xml) {
        if let XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } = ev
            && local_name(name) == "Relationship"
            && let (Some(id), Some(target)) = (
                extract_xml_attr(attrs_raw, "Id"),
                extract_xml_attr(attrs_raw, "Target"),
            )
        {
            map.insert(id, target);
        }
    }
    map
}

fn find_notes_target(rels_xml: &str) -> Option<String> {
    for ev in scan_xml_events(rels_xml) {
        if let XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } = ev
            && local_name(name) == "Relationship"
            && extract_xml_attr(attrs_raw, "Type")
                .as_deref()
                .is_some_and(|t| t.contains("notesSlide"))
        {
            return extract_xml_attr(attrs_raw, "Target");
        }
    }
    None
}

fn parse_presentation_structure(xml: &str) -> (Vec<String>, f32, f32) {
    let mut rids = Vec::new();
    let mut w_pt = 960.0_f32;
    let mut h_pt = 540.0_f32;

    for ev in scan_xml_events(xml) {
        if let XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } = ev {
            match local_name(name) {
                "sldId" => {
                    if let Some(rid) = extract_xml_attr(attrs_raw, "r:id")
                        .or_else(|| extract_xml_attr(attrs_raw, "id"))
                    {
                        rids.push(rid);
                    }
                }
                "sldSz" => {
                    if let Some(cx) = extract_xml_attr(attrs_raw, "cx").and_then(|v| v.parse::<i64>().ok()) {
                        w_pt = emu_to_pt(cx);
                    }
                    if let Some(cy) = extract_xml_attr(attrs_raw, "cy").and_then(|v| v.parse::<i64>().ok()) {
                        h_pt = emu_to_pt(cy);
                    }
                }
                _ => {}
            }
        }
    }
    (rids, w_pt, h_pt)
}

fn extract_core_meta(xml: &str, deck: &mut DeckModel) {
    let mut active = "";
    for ev in scan_xml_events(xml) {
        match ev {
            XmlEvent::StartTag { name, .. } => active = local_name(name),
            XmlEvent::EndTag { .. } => active = "",
            XmlEvent::Text(raw) => {
                let text = decode_xml_entities(raw).trim().to_string();
                if text.is_empty() {
                    continue;
                }
                match active {
                    "title" => deck.title = Some(text),
                    "creator" => deck.author = Some(text),
                    _ => {}
                }
            }
            XmlEvent::EmptyTag { .. } => {}
        }
    }
}

struct SlideParseCtx<'a> {
    slide: &'a mut ParsedSlide,
    in_sp: bool,
    in_pic: bool,
    in_graphic_frame: bool,
    in_sp_pr: bool,
    in_ln: bool,
    in_cust_path: bool,
    cust_path_w: f32,
    cust_path_h: f32,
    in_transition: bool,
    cur_shape: ParsedShape,
    cur_table: ParsedSlideTable,
    cur_chart_rid: Option<String>,
    cur_pic_bounds: SlideBox,
    cur_pic_rid: Option<String>,
}

impl SlideParseCtx<'_> {
    /// Unified handler for attributes that may appear on either `StartTag` or `EmptyTag`
    /// (eliminating duplicated match arms across open/self-closing XML elements).
    fn apply_tag_attrs(&mut self, tag: &str, attrs_raw: &str) {
        match tag {
            "morph" if self.in_transition => self.slide.transition = Some("morph".into()),
            "fade" | "push" | "wipe" | "cut" | "split"
                if self.in_transition && self.slide.transition.is_none() =>
            {
                self.slide.transition = Some(tag.to_string());
            }
            "chart" if self.in_graphic_frame => {
                if let Some(rid) = extract_xml_attr(attrs_raw, "r:id")
                    .or_else(|| extract_xml_attr(attrs_raw, "id"))
                {
                    self.cur_chart_rid = Some(rid);
                }
            }
            "blip" if self.in_pic => {
                if let Some(rid) = extract_xml_attr(attrs_raw, "r:embed")
                    .or_else(|| extract_xml_attr(attrs_raw, "embed"))
                {
                    self.cur_pic_rid = Some(rid);
                }
            }
            "cNvPr" if self.in_sp => {
                if let Some(id) = extract_xml_attr(attrs_raw, "id").and_then(|v| v.parse::<u32>().ok()) {
                    self.cur_shape.shape_id = id;
                }
                if let Some(nm) = extract_xml_attr(attrs_raw, "name") {
                    let lower = nm.to_ascii_lowercase();
                    self.cur_shape.is_title =
                        lower == "title" || lower == "quote" || lower.starts_with("title ");
                    self.cur_shape.name = nm;
                }
            }
            "srgbClr" if self.in_sp && self.in_sp_pr => {
                if let Some(val) = extract_xml_attr(attrs_raw, "val") {
                    match (self.in_ln, self.cur_shape.fill_hex.is_none()) {
                        (true, _) => self.cur_shape.stroke_hex = Some(val),
                        (false, true) => self.cur_shape.fill_hex = Some(val),
                        (false, false) => {}
                    }
                }
            }
            "tailEnd" if self.in_sp && self.in_ln => {
                if extract_xml_attr(attrs_raw, "type").as_deref() != Some("none") {
                    self.cur_shape.arrow_end = true;
                }
            }
            "pt" if self.in_sp && self.in_cust_path => {
                if let (Some(px), Some(py)) = (
                    extract_xml_attr(attrs_raw, "x").and_then(|v| v.parse::<f32>().ok()),
                    extract_xml_attr(attrs_raw, "y").and_then(|v| v.parse::<f32>().ok()),
                ) {
                    self.cur_shape
                        .custom_points
                        .push((px / self.cust_path_w, py / self.cust_path_h));
                }
            }
            "close" if self.in_sp && self.in_cust_path => {
                self.cur_shape.custom_closed = true;
            }
            "ph" if self.in_sp => {
                if let Some(ph_t) = extract_xml_attr(attrs_raw, "type")
                    && (ph_t == "title" || ph_t == "ctrTitle")
                {
                    self.cur_shape.is_title = true;
                }
            }
            "off" => {
                let x = extract_xml_attr(attrs_raw, "x")
                    .and_then(|v| v.parse::<i64>().ok())
                    .map(emu_to_pt)
                    .unwrap_or(0.0);
                let y = extract_xml_attr(attrs_raw, "y")
                    .and_then(|v| v.parse::<i64>().ok())
                    .map(emu_to_pt)
                    .unwrap_or(0.0);
                match (self.in_sp, self.in_pic, self.in_graphic_frame) {
                    (true, _, _) => {
                        self.cur_shape.bounds.x = x;
                        self.cur_shape.bounds.y = y;
                    }
                    (false, true, _) => {
                        self.cur_pic_bounds.x = x;
                        self.cur_pic_bounds.y = y;
                    }
                    (false, false, true) => {
                        self.cur_table.bounds.x = x;
                        self.cur_table.bounds.y = y;
                    }
                    _ => {}
                }
            }
            "ext" => {
                let w = extract_xml_attr(attrs_raw, "cx")
                    .and_then(|v| v.parse::<i64>().ok())
                    .map(emu_to_pt)
                    .unwrap_or(0.0);
                let h = extract_xml_attr(attrs_raw, "cy")
                    .and_then(|v| v.parse::<i64>().ok())
                    .map(emu_to_pt)
                    .unwrap_or(0.0);
                match (self.in_sp, self.in_pic, self.in_graphic_frame) {
                    (true, _, _) => {
                        self.cur_shape.bounds.w = w;
                        self.cur_shape.bounds.h = h;
                    }
                    (false, true, _) => {
                        self.cur_pic_bounds.w = w;
                        self.cur_pic_bounds.h = h;
                    }
                    (false, false, true) => {
                        self.cur_table.bounds.w = w;
                        self.cur_table.bounds.h = h;
                    }
                    _ => {}
                }
            }
            "latin" if self.in_sp => {
                if let Some(tf) = extract_xml_attr(attrs_raw, "typeface")
                    && tf.to_ascii_lowercase().contains("mono")
                {
                    self.cur_shape.is_mono = true;
                }
            }
            "rPr" if self.in_sp => {
                if let Some(sz) = extract_xml_attr(attrs_raw, "sz").and_then(|v| v.parse::<f32>().ok()) {
                    let pt = sz / 100.0;
                    if self.cur_shape.font_size_pt == 0.0 || pt > self.cur_shape.font_size_pt {
                        self.cur_shape.font_size_pt = pt;
                    }
                }
            }
            _ => {}
        }
    }
}

fn parse_slide_xml(
    xml: &str,
    slide: &mut ParsedSlide,
    chart_refs: &mut Vec<(SlideBox, String)>,
    pic_refs: &mut Vec<(SlideBox, String)>,
) {
    let mut ctx = SlideParseCtx {
        slide,
        in_sp: false,
        in_pic: false,
        in_graphic_frame: false,
        in_sp_pr: false,
        in_ln: false,
        in_cust_path: false,
        cust_path_w: 10_000.0,
        cust_path_h: 10_000.0,
        in_transition: false,
        cur_shape: ParsedShape::default(),
        cur_table: ParsedSlideTable::default(),
        cur_chart_rid: None,
        cur_pic_bounds: SlideBox::default(),
        cur_pic_rid: None,
    };
    let mut in_tbl = false;
    let mut in_t = false;
    let mut cur_para = String::new();
    let mut in_para = false;
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_cell = String::new();
    let mut in_cell = false;

    for ev in scan_xml_events(xml) {
        match ev {
            XmlEvent::StartTag { name, attrs_raw } => {
                let tag = local_name(name);
                match tag {
                    "transition" => ctx.in_transition = true,
                    "sp" => {
                        ctx.in_sp = true;
                        ctx.cur_shape = ParsedShape::default();
                    }
                    "pic" => {
                        ctx.in_pic = true;
                        ctx.cur_pic_bounds = SlideBox::default();
                        ctx.cur_pic_rid = None;
                    }
                    "cxnSp" => {
                        ctx.in_sp = true;
                        ctx.cur_shape = ParsedShape {
                            is_connector: true,
                            ..Default::default()
                        };
                    }
                    "graphicFrame" => {
                        ctx.in_graphic_frame = true;
                        ctx.cur_table = ParsedSlideTable::default();
                        ctx.cur_chart_rid = None;
                    }
                    "tbl" if ctx.in_graphic_frame => in_tbl = true,
                    "tr" if in_tbl => cur_row.clear(),
                    "tc" if in_tbl => {
                        in_cell = true;
                        cur_cell.clear();
                    }
                    "spPr" if ctx.in_sp => ctx.in_sp_pr = true,
                    "ln" if ctx.in_sp && ctx.in_sp_pr => {
                        ctx.in_ln = true;
                        if let Some(w_emu) =
                            extract_xml_attr(attrs_raw, "w").and_then(|v| v.parse::<i64>().ok())
                        {
                            ctx.cur_shape.stroke_width_pt = emu_to_pt(w_emu).max(0.5);
                        }
                    }
                    "xfrm" if ctx.in_sp && ctx.in_sp_pr => {
                        if extract_xml_attr(attrs_raw, "flipH").as_deref() == Some("1") {
                            ctx.cur_shape.flip_h = true;
                        }
                        if extract_xml_attr(attrs_raw, "flipV").as_deref() == Some("1") {
                            ctx.cur_shape.flip_v = true;
                        }
                    }
                    "prstGeom" if ctx.in_sp && ctx.in_sp_pr => {
                        ctx.cur_shape.geom_kind = extract_xml_attr(attrs_raw, "prst");
                    }
                    "custGeom" if ctx.in_sp && ctx.in_sp_pr => {
                        ctx.cur_shape.geom_kind = Some("custom".into());
                    }
                    "path" if ctx.in_sp && ctx.in_sp_pr => {
                        ctx.in_cust_path = true;
                        ctx.cust_path_w = extract_xml_attr(attrs_raw, "w")
                            .and_then(|v| v.parse::<f32>().ok())
                            .filter(|v| *v > 0.0)
                            .unwrap_or(10_000.0);
                        ctx.cust_path_h = extract_xml_attr(attrs_raw, "h")
                            .and_then(|v| v.parse::<f32>().ok())
                            .filter(|v| *v > 0.0)
                            .unwrap_or(10_000.0);
                    }
                    "solidFill" if ctx.in_sp && ctx.in_sp_pr && !ctx.in_ln => {
                        ctx.cur_shape.is_card = true;
                    }
                    "p" if ctx.in_sp => {
                        in_para = true;
                        cur_para.clear();
                    }
                    "t" if (ctx.in_sp && in_para) || in_cell => in_t = true,
                    _ => ctx.apply_tag_attrs(tag, attrs_raw),
                }
            }
            XmlEvent::EmptyTag { name, attrs_raw } => {
                ctx.apply_tag_attrs(local_name(name), attrs_raw);
            }
            XmlEvent::Text(raw) if in_t => {
                let decoded = decode_xml_entities(raw);
                match (in_cell, in_para) {
                    (true, _) => cur_cell.push_str(&decoded),
                    (false, true) => cur_para.push_str(&decoded),
                    _ => {}
                }
            }
            XmlEvent::EndTag { name } => match local_name(name) {
                "t" => in_t = false,
                "p" if ctx.in_sp && in_para => {
                    in_para = false;
                    let trimmed = cur_para.trim().to_string();
                    if !trimmed.is_empty() {
                        ctx.cur_shape.paragraphs.push(trimmed);
                    }
                }
                "ln" if ctx.in_sp => ctx.in_ln = false,
                "path" if ctx.in_sp => ctx.in_cust_path = false,
                "spPr" => {
                    ctx.in_sp_pr = false;
                    ctx.in_ln = false;
                    ctx.in_cust_path = false;
                }
                "sp" | "cxnSp" if ctx.in_sp => {
                    ctx.in_sp = false;
                    ctx.in_sp_pr = false;
                    ctx.in_ln = false;
                    ctx.in_cust_path = false;
                    ctx.slide.shapes.push(std::mem::take(&mut ctx.cur_shape));
                }
                "pic" if ctx.in_pic => {
                    ctx.in_pic = false;
                    if let Some(rid) = ctx.cur_pic_rid.take() {
                        pic_refs.push((ctx.cur_pic_bounds, rid));
                    }
                }
                "tc" if in_cell => {
                    in_cell = false;
                    cur_row.push(cur_cell.trim().to_string());
                    cur_cell.clear();
                }
                "tr" if in_tbl => {
                    if !cur_row.is_empty() {
                        ctx.cur_table.rows.push(std::mem::take(&mut cur_row));
                    }
                }
                "tbl" if in_tbl => {
                    in_tbl = false;
                    if !ctx.cur_table.rows.is_empty() {
                        ctx.slide.tables.push(std::mem::take(&mut ctx.cur_table));
                    }
                }
                "graphicFrame" => {
                    if let Some(rid) = ctx.cur_chart_rid.take() {
                        chart_refs.push((ctx.cur_table.bounds, rid));
                    }
                    ctx.in_graphic_frame = false;
                    in_tbl = false;
                }
                "transition" => ctx.in_transition = false,
                _ => {}
            },
            XmlEvent::Text(_) => {}
        }
    }
}

fn extract_plain_notes(xml: &str) -> String {
    let mut in_t = false;
    let mut lines = Vec::new();
    let mut cur = String::new();
    for ev in scan_xml_events(xml) {
        match ev {
            XmlEvent::StartTag { name, .. } if local_name(name) == "t" => in_t = true,
            XmlEvent::EndTag { name } if local_name(name) == "t" => in_t = false,
            XmlEvent::EndTag { name } if local_name(name) == "p" => {
                let trimmed = cur.trim().to_string();
                if !trimmed.is_empty() {
                    lines.push(trimmed);
                }
                cur.clear();
            }
            XmlEvent::Text(raw) if in_t => cur.push_str(&decode_xml_entities(raw)),
            _ => {}
        }
    }
    lines.join("\n")
}

pub(crate) fn slide_rels_path(slide_xml_path: &str) -> String {
    match slide_xml_path.rsplit_once('/') {
        Some((dir, file)) => format!("{dir}/_rels/{file}.rels"),
        None => format!("_rels/{slide_xml_path}.rels"),
    }
}

fn normalize_ppt_target(target: &str) -> String {
    let clean = target.trim_start_matches('/');
    if clean.starts_with("ppt/") {
        clean.to_string()
    } else if let Some(stripped) = clean.strip_prefix("../") {
        format!("ppt/{stripped}")
    } else {
        format!("ppt/{clean}")
    }
}

fn normalize_slide_relative_target(target: &str) -> String {
    let clean = target.trim_start_matches('/');
    if clean.starts_with("ppt/") {
        clean.to_string()
    } else if let Some(stripped) = clean.strip_prefix("../") {
        format!("ppt/{stripped}")
    } else {
        format!("ppt/slides/{clean}")
    }
}
