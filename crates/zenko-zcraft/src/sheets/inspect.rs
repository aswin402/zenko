//! Lossless pure-Rust `.xlsx` inspector built over `OoxmlArchive` + zero-regex XML FSM.
//! Reads `xl/workbook.xml`, `xl/_rels/workbook.xml.rels`, `xl/sharedStrings.xml`, and every
//! worksheet preserving BOTH formulas (`<f>`) and values (`<v>` / `<is>`).

use crate::error::{ZCraftError, ZCraftResult};
use crate::ir::{CellAlign, DocumentFormat, ZCraftBlock, ZCraftDoc, ZCraftMetadata};
use crate::ooxml::{OoxmlArchiveView, OoxmlRead, XmlEvent, decode_xml_entities, scan_xml_events};
use crate::sheets::model::{CellData, CellValue, SheetGrid, WorkbookModel, parse_a1};
use crate::word::inspect::{extract_xml_attr, local_name};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SheetMetaSummary {
    pub name: String,
    pub rows: u32,
    pub cols: u16,
    pub cell_count: usize,
    pub formula_count: usize,
    pub frozen_rows: u32,
    pub merged_cells: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxInspectSummary {
    pub doc: ZCraftDoc,
    pub sheets: Vec<SheetMetaSummary>,
    pub total_formulas: usize,
    pub chart_count: usize,
    pub media_count: usize,
}

pub fn parse_xlsx_workbook(bytes: &[u8]) -> ZCraftResult<WorkbookModel> {
    let archive = OoxmlArchiveView::from_bytes(bytes)?;
    parse_xlsx_from_archive(&archive)
}

pub(crate) fn parse_xlsx_from_archive<A: OoxmlRead>(archive: &A) -> ZCraftResult<WorkbookModel> {
    let wb_xml = archive.read_entry_utf8("xl/workbook.xml").map_err(|_| {
        ZCraftError::format(
            "invalid XLSX package: missing `xl/workbook.xml`",
            "Verify the file is a valid `.xlsx` Excel workbook.",
        )
    })?;

    let rel_map = if archive.contains("xl/_rels/workbook.xml.rels")
        && let Ok(rels_xml) = archive.read_entry_utf8("xl/_rels/workbook.xml.rels")
    {
        parse_rels_map(&rels_xml)
    } else {
        HashMap::new()
    };

    let shared_strings = if archive.contains("xl/sharedStrings.xml")
        && let Ok(ss_xml) = archive.read_entry_utf8("xl/sharedStrings.xml")
    {
        parse_shared_strings(&ss_xml)
    } else {
        Vec::new()
    };

    let mut wb = WorkbookModel::default();
    if archive.contains("xl/styles.xml")
        && let Ok(styles_xml) = archive.read_entry_utf8("xl/styles.xml")
    {
        wb.style_formats = crate::sheets::numfmt::parse_styles_numfmts(&styles_xml);
    }
    if archive.contains("docProps/core.xml")
        && let Ok(core_xml) = archive.read_entry_utf8("docProps/core.xml")
    {
        extract_core_meta(&core_xml, &mut wb);
    }

    let sheet_entries = parse_workbook_sheets(&wb_xml);
    for (idx, (name, rid)) in sheet_entries.into_iter().enumerate() {
        let target_path = rel_map
            .get(&rid)
            .map(|t| normalize_xl_target(t))
            .unwrap_or_else(|| format!("xl/worksheets/sheet{}.xml", idx + 1));

        let mut grid = SheetGrid {
            name,
            xml_path: target_path.clone(),
            ..Default::default()
        };
        if archive.contains(&target_path)
            && let Ok(sheet_xml) = archive.read_entry_utf8(&target_path)
        {
            parse_worksheet_xml(&sheet_xml, &shared_strings, &mut grid);
        }
        wb.sheets.push(grid);
    }

    Ok(wb)
}

pub fn inspect_xlsx_bytes(bytes: &[u8], path: Option<String>) -> ZCraftResult<XlsxInspectSummary> {
    let archive = OoxmlArchiveView::from_bytes(bytes)?;
    let wb = parse_xlsx_from_archive(&archive)?;

    let mut chart_count = 0usize;
    let mut media_count = 0usize;
    let mut parsed_charts = Vec::new();
    let mut chart_paths: Vec<String> = Vec::new();
    for name in archive.entry_names() {
        if name.starts_with("xl/charts/") && name.ends_with(".xml") {
            chart_count += 1;
            chart_paths.push(name.clone());
        } else if name.starts_with("xl/media/") {
            media_count += 1;
        }
    }
    chart_paths.sort();
    for c_path in &chart_paths {
        if let Ok(c_xml) = archive.read_entry_utf8(c_path)
            && let Some(spec) = crate::charts::parse_chart_space_xml(&c_xml)
        {
            parsed_charts.push(spec);
        }
    }

    let mut sheet_summaries = Vec::with_capacity(wb.sheets.len());
    let mut blocks = Vec::new();
    let mut raw_text = String::new();
    let mut total_formulas = 0usize;

    for sheet in &wb.sheets {
        let (rows, cols) = sheet.dimensions();
        let formulas = sheet.formula_count();
        total_formulas += formulas;
        sheet_summaries.push(SheetMetaSummary {
            name: sheet.name.clone(),
            rows,
            cols,
            cell_count: sheet.cells.len(),
            formula_count: formulas,
            frozen_rows: sheet.frozen_rows,
            merged_cells: sheet.merged_cells,
        });

        blocks.push(ZCraftBlock::Heading {
            level: 1,
            text: sheet.name.clone(),
        });
        let dense = sheet.to_formatted_dense_rows(&wb.style_formats);
        if !dense.is_empty() {
            let headers = dense[0].clone();
            let data_rows = dense[1..].to_vec();
            let alignments = vec![CellAlign::Left; headers.len()];
            if !raw_text.is_empty() {
                raw_text.push_str("\n\n");
            }
            raw_text.push_str(&format!("# {}\n", sheet.name));
            raw_text.push_str(&headers.join(" | "));
            for r in &data_rows {
                raw_text.push('\n');
                raw_text.push_str(&r.join(" | "));
            }
            blocks.push(ZCraftBlock::Table {
                caption: Some(sheet.name.clone()),
                headers,
                rows: data_rows,
                alignments,
            });
        }
    }

    if !parsed_charts.is_empty() {
        blocks.push(ZCraftBlock::Heading {
            level: 1,
            text: "Charts".to_string(),
        });
        for chart in parsed_charts {
            blocks.push(ZCraftBlock::Chart { chart });
        }
    }

    let mut doc = ZCraftDoc::new(DocumentFormat::Xlsx);
    doc.path = path;
    doc.metadata = ZCraftMetadata {
        title: wb.title.clone(),
        author: wb.author.clone(),
        page_count: wb.sheets.len().max(1) as u32,
        byte_size: bytes.len() as u64,
        ..Default::default()
    };
    doc.blocks = blocks;
    doc.raw_text = (!raw_text.is_empty()).then_some(raw_text);

    Ok(XlsxInspectSummary {
        doc,
        sheets: sheet_summaries,
        total_formulas,
        chart_count,
        media_count,
    })
}

fn parse_rels_map(xml: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for ev in scan_xml_events(xml) {
        if let XmlEvent::EmptyTag { name, attrs_raw } | XmlEvent::StartTag { name, attrs_raw } = ev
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

fn normalize_xl_target(target: &str) -> String {
    let clean = target.trim().trim_start_matches('/');
    if clean.starts_with("xl/") {
        clean.to_string()
    } else {
        format!("xl/{clean}")
    }
}

fn parse_workbook_sheets(xml: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for ev in scan_xml_events(xml) {
        if let XmlEvent::EmptyTag { name, attrs_raw } | XmlEvent::StartTag { name, attrs_raw } = ev
            && local_name(name) == "sheet"
            && let Some(name_attr) = extract_xml_attr(attrs_raw, "name")
        {
            let rid = extract_xml_attr(attrs_raw, "r:id")
                .or_else(|| extract_xml_attr(attrs_raw, "id"))
                .unwrap_or_default();
            out.push((name_attr, rid));
        }
    }
    out
}

fn parse_shared_strings(xml: &str) -> Vec<String> {
    let mut strings = Vec::new();
    let mut in_si = false;
    let mut in_t = false;
    let mut cur = String::new();
    for ev in scan_xml_events(xml) {
        match ev {
            XmlEvent::StartTag { name, .. } => match local_name(name) {
                "si" => {
                    in_si = true;
                    cur.clear();
                }
                "t" if in_si => in_t = true,
                _ => {}
            },
            XmlEvent::Text(raw) if in_si && in_t => {
                cur.push_str(&decode_xml_entities(raw));
            }
            XmlEvent::EndTag { name } => match local_name(name) {
                "t" => in_t = false,
                "si" if in_si => {
                    in_si = false;
                    strings.push(std::mem::take(&mut cur));
                }
                _ => {}
            },
            _ => {}
        }
    }
    strings
}

fn parse_worksheet_xml(xml: &str, shared_strings: &[String], grid: &mut SheetGrid) {
    let mut cells = BTreeMap::new();
    let mut in_cell = false;
    let mut cur_coord: Option<crate::sheets::model::CellCoord> = None;
    let mut cur_type = String::new();
    let mut cur_style: Option<u32> = None;
    let mut cur_formula: Option<String> = None;
    let mut cur_val_buf = String::new();
    let mut cur_inline_buf = String::new();
    let mut in_f = false;
    let mut in_v = false;
    let mut in_t = false;
    let mut cur_row_hint = 0u32;
    let mut next_col_hint = 0u16;

    for ev in scan_xml_events(xml) {
        match ev {
            XmlEvent::StartTag { name, attrs_raw } => match local_name(name) {
                "pane" => {
                    if let Some(ys) = extract_xml_attr(attrs_raw, "ySplit")
                        && let Ok(n) = ys.parse::<f32>()
                    {
                        grid.frozen_rows = n.max(0.0) as u32;
                    }
                }
                "mergeCell" => grid.merged_cells += 1,
                "row" => {
                    if let Some(r_str) = extract_xml_attr(attrs_raw, "r")
                        && let Ok(r1) = r_str.parse::<u32>()
                    {
                        cur_row_hint = r1.saturating_sub(1);
                    }
                    next_col_hint = 0;
                }
                "c" => {
                    in_cell = true;
                    cur_coord = extract_xml_attr(attrs_raw, "r")
                        .and_then(|r| parse_a1(&r).ok())
                        .or(Some(crate::sheets::model::CellCoord::new(
                            cur_row_hint,
                            next_col_hint,
                        )));
                    if let Some(c) = cur_coord {
                        next_col_hint = c.col.saturating_add(1);
                    }
                    cur_type = extract_xml_attr(attrs_raw, "t").unwrap_or_default();
                    cur_style =
                        extract_xml_attr(attrs_raw, "s").and_then(|s| s.parse::<u32>().ok());
                    cur_formula = None;
                    cur_val_buf.clear();
                    cur_inline_buf.clear();
                }
                "f" if in_cell => {
                    in_f = true;
                    cur_formula = Some(String::new());
                }
                "v" if in_cell => in_v = true,
                "t" if in_cell => in_t = true,
                _ => {}
            },
            XmlEvent::EmptyTag { name, attrs_raw } => match local_name(name) {
                "pane" => {
                    if let Some(ys) = extract_xml_attr(attrs_raw, "ySplit")
                        && let Ok(n) = ys.parse::<f32>()
                    {
                        grid.frozen_rows = n.max(0.0) as u32;
                    }
                }
                "mergeCell" => grid.merged_cells += 1,
                _ => {}
            },
            XmlEvent::Text(raw) if in_cell => {
                let decoded = decode_xml_entities(raw);
                if in_f {
                    if let Some(ref mut f) = cur_formula {
                        f.push_str(&decoded);
                    }
                } else if in_v {
                    cur_val_buf.push_str(&decoded);
                } else if in_t {
                    cur_inline_buf.push_str(&decoded);
                }
            }
            XmlEvent::EndTag { name } => match local_name(name) {
                "f" => in_f = false,
                "v" => in_v = false,
                "t" => in_t = false,
                "c" if in_cell => {
                    in_cell = false;
                    let value = decode_cell_value(
                        &cur_type,
                        &cur_val_buf,
                        &cur_inline_buf,
                        shared_strings,
                    );
                    let formula = cur_formula
                        .take()
                        .map(|f| f.trim().to_string())
                        .filter(|f| !f.is_empty());
                    if let Some(coord) = cur_coord.take()
                        && (formula.is_some() || !value.is_empty())
                    {
                        cells.insert(
                            coord,
                            CellData {
                                value,
                                formula,
                                style_idx: cur_style,
                            },
                        );
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    grid.cells = cells;
}

fn decode_cell_value(
    cell_type: &str,
    v_raw: &str,
    inline_raw: &str,
    shared_strings: &[String],
) -> CellValue {
    match cell_type {
        "s" => v_raw
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|idx| shared_strings.get(idx))
            .map(|s| CellValue::Text(s.clone()))
            .unwrap_or(CellValue::Empty),
        "inlineStr" => CellValue::Text(inline_raw.to_string()),
        "str" => CellValue::Text(v_raw.to_string()),
        "b" => CellValue::Bool(v_raw.trim() == "1" || v_raw.trim().eq_ignore_ascii_case("true")),
        "e" => CellValue::Error(v_raw.trim().to_string()),
        _ => {
            let trimmed = v_raw.trim();
            if trimmed.is_empty() {
                CellValue::Empty
            } else if let Ok(n) = trimmed.parse::<f64>() {
                CellValue::Number(n)
            } else {
                CellValue::Text(trimmed.to_string())
            }
        }
    }
}

fn extract_core_meta(xml: &str, wb: &mut WorkbookModel) {
    let mut cur: Option<&str> = None;
    let mut buf = String::new();
    for ev in scan_xml_events(xml) {
        match ev {
            XmlEvent::StartTag { name, .. } => {
                let loc = local_name(name);
                if matches!(loc, "title" | "creator") {
                    cur = Some(loc);
                    buf.clear();
                }
            }
            XmlEvent::Text(t) if cur.is_some() => buf.push_str(&decode_xml_entities(t)),
            XmlEvent::EndTag { .. } => {
                if let Some(tag) = cur.take() {
                    let v = buf.trim().to_string();
                    if !v.is_empty() {
                        match tag {
                            "title" => wb.title = Some(v),
                            "creator" => wb.author = Some(v),
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
    }
}
