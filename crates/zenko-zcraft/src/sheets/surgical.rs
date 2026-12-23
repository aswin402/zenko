//! Lossless surgical `.xlsx` editor (preserves untouched worksheets, charts, drawings, styles,
//! and media parts byte-for-byte!), CSV <-> XLSX converters, and pure-Rust XLSX -> PDF/Markdown.

use crate::error::{ZCraftError, ZCraftResult};
use crate::ooxml::{OoxmlArchive, escape_xml};
use crate::pdf::{PdfBuildReceipt, PdfCreateSpec, build_pdf_bytes};
use crate::sheets::create::{
    SheetSpec, XlsxBuildReceipt, XlsxCreateSpec, build_xlsx_bytes, render_cell_xml,
    render_worksheet_xml, sanitize_sheet_name,
};
use crate::sheets::formula::{FormulaCheckReport, evaluate_workbook_formulas};
use crate::sheets::inspect::{inspect_xlsx_bytes, parse_xlsx_from_archive};
use crate::sheets::model::{
    CellCoord, CellData, SheetGrid, parse_csv, parse_sheet_cell_ref, write_csv,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxCellPatch {
    /// Target cell coordinate (`Sheet1!B4` or bare `B4` using `sheet` field / first sheet)
    pub cell: String,
    /// Optional sheet name override when `cell` omits `Sheet!`
    #[serde(default)]
    pub sheet: Option<String>,
    /// New value (number, bool, string, or `"=SUM(A1:A5)"` formula)
    pub value: Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct XlsxEditRequest {
    #[serde(default)]
    pub cell_updates: Vec<XlsxCellPatch>,
    /// Optional rows to append to a named sheet (`sheet` -> `rows`)
    #[serde(default)]
    pub append_rows: BTreeMap<String, Vec<Vec<Value>>>,
    /// Optional new blank sheets to add
    #[serde(default)]
    pub add_sheets: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxEditReceipt {
    pub bytes: usize,
    pub cells_updated: usize,
    pub rows_appended: usize,
    pub sheets_added: usize,
    pub sheets_touched: Vec<String>,
    pub untouched_parts_preserved: usize,
    pub formula_report: FormulaCheckReport,
}

/// Surgically edits an `.xlsx` workbook, recalculating all formulas across sheets and writing
/// ONLY touched sheet XML parts while preserving all untouched sheets, charts, drawings, styles,
/// and media byte-for-byte intact!
pub fn edit_xlsx_bytes(
    source_bytes: &[u8],
    req: &XlsxEditRequest,
) -> ZCraftResult<(Vec<u8>, XlsxEditReceipt)> {
    let mut archive = OoxmlArchive::from_bytes(source_bytes)?;
    let total_parts = archive.entry_names().len();
    let mut wb = parse_xlsx_from_archive(&archive)?;
    if wb.sheets.is_empty() {
        return Err(ZCraftError::format(
            "workbook contains 0 worksheets",
            "Provide a valid `.xlsx` workbook with at least one sheet.",
        ));
    }

    let mut touched_sheet_indices: BTreeSet<usize> = BTreeSet::new();
    let mut added_sheet_indices: Vec<usize> = Vec::new();
    let mut cells_updated = 0usize;
    let mut rows_appended = 0usize;

    // 1. Add requested new sheets (allocate non-colliding sheetN.xml paths!)
    let mut next_sheet_num = find_next_worksheet_file_num(&archive, &wb);
    for raw_name in &req.add_sheets {
        let name = sanitize_sheet_name(raw_name, wb.sheets.len() + 1);
        if wb.sheet(&name).is_none() {
            let new_idx = wb.sheets.len();
            let xml_path = format!("xl/worksheets/sheet{next_sheet_num}.xml");
            next_sheet_num += 1;
            wb.sheets.push(SheetGrid {
                name,
                xml_path,
                ..Default::default()
            });
            added_sheet_indices.push(new_idx);
            touched_sheet_indices.insert(new_idx);
        }
    }

    // 2. Apply cell updates (preserving existing cell style index!)
    for patch in &req.cell_updates {
        let (parsed_sheet, coord) = parse_sheet_cell_ref(&patch.cell)?;
        let target_sheet_name = parsed_sheet
            .as_deref()
            .or(patch.sheet.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let s_idx = match target_sheet_name {
            Some(name) => wb
                .sheets
                .iter()
                .position(|s| s.name.eq_ignore_ascii_case(name))
                .ok_or_else(|| {
                    ZCraftError::invalid_arg(
                        format!("worksheet `{name}` not found"),
                        format!("Available sheets: {}", wb.sheet_names().join(", ")),
                    )
                })?,
            None => 0,
        };

        let existing_style = wb.sheets[s_idx]
            .cells
            .get(&coord)
            .and_then(|c| c.style_idx);
        let mut cell = CellData::from_json_value(&patch.value);
        cell.style_idx = existing_style;
        wb.sheets[s_idx].cells.insert(coord, cell);
        touched_sheet_indices.insert(s_idx);
        cells_updated += 1;
    }

    // 3. Append rows cleanly below current sheet bottom
    for (sheet_name, rows) in &req.append_rows {
        let s_idx = wb
            .sheets
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(sheet_name))
            .ok_or_else(|| {
                ZCraftError::invalid_arg(
                    format!("worksheet `{sheet_name}` not found for append_rows"),
                    format!("Available sheets: {}", wb.sheet_names().join(", ")),
                )
            })?;
        let (start_r, _) = wb.sheets[s_idx].dimensions();
        for (offset, row) in rows.iter().enumerate() {
            let r = start_r + offset as u32;
            for (c_idx, val) in row.iter().enumerate() {
                let coord = CellCoord::new(r, c_idx as u16);
                let cell = CellData::from_json_value(val);
                wb.sheets[s_idx].cells.insert(coord, cell);
            }
            rows_appended += 1;
        }
        if !rows.is_empty() {
            touched_sheet_indices.insert(s_idx);
        }
    }

    // 4. Recalculate ALL formulas across the workbook; any sheet with updated formula caches is also written!
    let prev_formula_vals: BTreeMap<(usize, CellCoord), crate::sheets::model::CellValue> = wb
        .sheets
        .iter()
        .enumerate()
        .flat_map(|(si, s)| {
            s.cells
                .iter()
                .filter(|(_, c)| c.formula.is_some())
                .map(move |(&coord, c)| ((si, coord), c.value.clone()))
        })
        .collect();

    let formula_report = evaluate_workbook_formulas(&mut wb, true);
    for ((si, coord), prev_val) in prev_formula_vals {
        if let Some(now_cell) = wb.sheets.get(si).and_then(|s| s.cells.get(&coord))
            && now_cell.value != prev_val
        {
            touched_sheet_indices.insert(si);
        }
    }

    // 5. Surgically patch `<sheetData>...</sheetData>` inside existing touched sheets
    //    (preserving `<sheetPr>`, `<cols>`, `<mergeCells>`, `<conditionalFormatting>`, `<drawing>`, etc.!)
    let mut parts_written = 0usize;
    let mut sheets_touched = Vec::new();
    for s_idx in &touched_sheet_indices {
        let grid = &wb.sheets[*s_idx];
        sheets_touched.push(grid.name.clone());
        if archive.contains(&grid.xml_path) {
            let orig_xml = archive.read_entry_utf8(&grid.xml_path)?;
            let patched = replace_sheet_data_preserving_chrome(&orig_xml, grid);
            archive.write_entry(&grid.xml_path, patched.as_bytes())?;
        } else {
            let fresh = render_worksheet_xml(grid, false, &[], &[], false);
            archive.write_entry(&grid.xml_path, fresh.as_bytes())?;
        }
        parts_written += 1;
    }

    // 6. Register any newly added sheets in workbook.xml, workbook.xml.rels, and [Content_Types].xml
    if !added_sheet_indices.is_empty() {
        register_added_sheets(&mut archive, &wb, &added_sheet_indices)?;
        parts_written += 3;
    }

    let bytes = archive.to_bytes()?;
    let receipt = XlsxEditReceipt {
        bytes: bytes.len(),
        cells_updated,
        rows_appended,
        sheets_added: added_sheet_indices.len(),
        sheets_touched,
        untouched_parts_preserved: total_parts.saturating_sub(parts_written),
        formula_report,
    };
    Ok((bytes, receipt))
}

/// Replaces only `<sheetData>...</sheetData>` inside an existing worksheet XML so drawings,
/// charts, conditional formatting, freeze panes, column widths, and merged cells stay intact!
pub(crate) fn replace_sheet_data_preserving_chrome(orig_xml: &str, grid: &SheetGrid) -> String {
    let mut rows_map: BTreeMap<u32, Vec<(u16, &CellData)>> = BTreeMap::new();
    for (coord, cell) in &grid.cells {
        rows_map.entry(coord.row).or_default().push((coord.col, cell));
    }
    let mut inner = String::with_capacity(grid.cells.len() * 64);
    for (r_idx, cells) in rows_map {
        inner.push_str(&format!(r#"<row r="{}">"#, r_idx + 1));
        for (c_idx, cell) in cells {
            inner.push_str(&render_cell_xml(r_idx, c_idx, cell));
        }
        inner.push_str("</row>");
    }
    let replacement = format!("<sheetData>{inner}</sheetData>");

    if let Some(start) = orig_xml.find("<sheetData") {
        if let Some(end_close) = orig_xml[start..].find("</sheetData>") {
            let end = start + end_close + "</sheetData>".len();
            let mut out = String::with_capacity(orig_xml.len() + replacement.len());
            out.push_str(&orig_xml[..start]);
            out.push_str(&replacement);
            out.push_str(&orig_xml[end..]);
            return out;
        }
        if let Some(self_close) = orig_xml[start..].find("/>") {
            let end = start + self_close + 2;
            let mut out = String::with_capacity(orig_xml.len() + replacement.len());
            out.push_str(&orig_xml[..start]);
            out.push_str(&replacement);
            out.push_str(&orig_xml[end..]);
            return out;
        }
    }
    render_worksheet_xml(grid, false, &[], &[], false)
}

/// Computes the next unused `sheetN.xml` number across both the ZIP archive and in-memory sheets
/// so newly added worksheets never overwrite an existing `sheetN.xml` after earlier sheet deletions.
pub(crate) fn find_next_worksheet_file_num(
    archive: &OoxmlArchive,
    wb: &crate::sheets::model::WorkbookModel,
) -> usize {
    let parse_sheet_num = |path: &str| -> Option<usize> {
        path.rsplit('/')
            .next()
            .and_then(|f| f.strip_prefix("sheet"))
            .and_then(|s| s.strip_suffix(".xml"))
            .and_then(|n| n.parse::<usize>().ok())
    };
    let mut max_num = wb.sheets.len();
    for name in archive.entry_names() {
        if let Some(n) = parse_sheet_num(name) {
            max_num = max_num.max(n);
        }
    }
    for sh in &wb.sheets {
        if let Some(n) = parse_sheet_num(&sh.xml_path) {
            max_num = max_num.max(n);
        }
    }
    max_num + 1
}

pub(crate) fn register_added_sheets(
    archive: &mut OoxmlArchive,
    wb: &crate::sheets::model::WorkbookModel,
    added_indices: &[usize],
) -> ZCraftResult<()> {
    // 1. xl/workbook.xml — scan existing `sheetId` attributes so new IDs never collide!
    let mut wb_xml = archive.read_entry_utf8("xl/workbook.xml")?;
    let mut max_sheet_id: usize = wb.sheets.len();
    for ev in crate::ooxml::scan_xml_events(&wb_xml) {
        if let crate::ooxml::XmlEvent::StartTag { name, attrs_raw }
        | crate::ooxml::XmlEvent::EmptyTag { name, attrs_raw } = ev
            && crate::word::inspect::local_name(name) == "sheet"
            && let Some(id_val) = crate::word::inspect::extract_xml_attr(attrs_raw, "sheetId")
                .and_then(|s| s.parse::<usize>().ok())
        {
            max_sheet_id = max_sheet_id.max(id_val);
        }
    }
    let assigned: Vec<(usize, usize, String)> = added_indices
        .iter()
        .enumerate()
        .map(|(offset, &idx)| {
            let sid = max_sheet_id + offset + 1;
            let xml_path = wb.sheets[idx].xml_path.clone();
            (idx, sid, xml_path)
        })
        .collect();

    if let Some(pos) = wb_xml.rfind("</sheets>") {
        let mut insert = String::new();
        for &(idx, sid, _) in &assigned {
            let sheet = &wb.sheets[idx];
            insert.push_str(&format!(
                r#"<sheet name="{}" sheetId="{sid}" r:id="rIdZCraftSheet{sid}"/>"#,
                escape_xml(&sheet.name)
            ));
        }
        wb_xml.insert_str(pos, &insert);
        archive.write_entry("xl/workbook.xml", wb_xml.as_bytes())?;
    }

    // 2. xl/_rels/workbook.xml.rels
    let rels_path = "xl/_rels/workbook.xml.rels";
    if archive.contains(rels_path) {
        let mut rels = archive.read_entry_utf8(rels_path)?;
        if let Some(pos) = rels.rfind("</Relationships>") {
            let mut insert = String::new();
            for &(_, sid, ref xml_path) in &assigned {
                let rel_target = xml_path.strip_prefix("xl/").unwrap_or(xml_path.as_str());
                insert.push_str(&format!(
                    r#"<Relationship Id="rIdZCraftSheet{sid}" Type="{rel_ws}" Target="{rel_target}"/>"#,
                    rel_ws = crate::constants::ooxml_ns::REL_TYPE_WORKSHEET,
                ));
            }
            rels.insert_str(pos, &insert);
            archive.write_entry(rels_path, rels.as_bytes())?;
        }
    }

    // 3. [Content_Types].xml
    if archive.contains("[Content_Types].xml") {
        let mut ct = archive.read_entry_utf8("[Content_Types].xml")?;
        if let Some(pos) = ct.rfind("</Types>") {
            let mut insert = String::new();
            for &(_, _, ref xml_path) in &assigned {
                let part = format!("/{xml_path}");
                if !ct.contains(&part) {
                    insert.push_str(&format!(
                        r#"<Override PartName="{part}" ContentType="{ct_ws}"/>"#,
                        ct_ws = crate::constants::ooxml_ns::CT_WORKSHEET,
                    ));
                }
            }
            ct.insert_str(pos, &insert);
            archive.write_entry("[Content_Types].xml", ct.as_bytes())?;
        }
    }
    Ok(())
}

// ── CSV <-> XLSX & Pure-Rust XLSX -> PDF / Markdown ──────────────────────────

pub fn csv_to_xlsx_bytes(
    csv_text: &str,
    sheet_name: Option<&str>,
    theme: Option<&str>,
) -> ZCraftResult<(Vec<u8>, XlsxBuildReceipt)> {
    let parsed = parse_csv(csv_text);
    let (headers, data_rows) = match parsed.split_first() {
        Some((first, rest)) => (
            first.clone(),
            rest.iter()
                .map(|r| r.iter().map(|c| Value::String(c.clone())).collect())
                .collect(),
        ),
        None => (Vec::new(), Vec::new()),
    };
    let spec = XlsxCreateSpec {
        title: sheet_name.map(ToOwned::to_owned),
        author: Some("Zenko ZCraft".into()),
        theme: theme.map(ToOwned::to_owned),
        sheets: vec![SheetSpec {
            name: sheet_name.unwrap_or("Data").to_string(),
            headers,
            rows: data_rows,
            freeze_header: true,
            auto_filter: true,
            ..Default::default()
        }],
    };
    build_xlsx_bytes(&spec)
}

pub fn xlsx_to_csv(xlsx_bytes: &[u8], sheet_name: Option<&str>) -> ZCraftResult<String> {
    let wb = crate::sheets::inspect::parse_xlsx_workbook(xlsx_bytes)?;
    let sheet = match sheet_name.filter(|s| !s.trim().is_empty()) {
        Some(name) => wb.sheet(name).ok_or_else(|| {
            ZCraftError::invalid_arg(
                format!("sheet `{name}` not found"),
                format!("Available sheets: {}", wb.sheet_names().join(", ")),
            )
        })?,
        None => wb.sheets.first().ok_or_else(|| {
            ZCraftError::format("workbook has 0 sheets", "Provide a non-empty workbook.")
        })?,
    };
    Ok(write_csv(&sheet.to_formatted_dense_rows(&wb.style_formats)))
}

pub fn xlsx_to_markdown(xlsx_bytes: &[u8]) -> ZCraftResult<String> {
    let summary = inspect_xlsx_bytes(xlsx_bytes, None)?;
    let mut md = String::new();
    for block in &summary.doc.blocks {
        match block {
            crate::ir::ZCraftBlock::Heading { text, .. } => {
                md.push_str(&format!("# {text}\n\n"));
            }
            crate::ir::ZCraftBlock::Table { headers, rows, .. } => {
                if !headers.is_empty() {
                    md.push_str("| ");
                    md.push_str(&headers.join(" | "));
                    md.push_str(" |\n| ");
                    md.push_str(&vec!["---"; headers.len()].join(" | "));
                    md.push_str(" |\n");
                }
                for r in rows {
                    md.push_str("| ");
                    md.push_str(&r.join(" | "));
                    md.push_str(" |\n");
                }
                md.push('\n');
            }
            crate::ir::ZCraftBlock::Chart { chart } => {
                if let Some(ref t) = chart.title {
                    md.push_str(&format!("### Chart: {t} ({})\n\n", chart.kind.as_str()));
                }
            }
            _ => {}
        }
    }
    Ok(md)
}

pub fn xlsx_to_pdf_bytes(
    xlsx_bytes: &[u8],
    theme: Option<&str>,
    page_size: Option<&str>,
) -> ZCraftResult<(Vec<u8>, PdfBuildReceipt)> {
    let summary = inspect_xlsx_bytes(xlsx_bytes, None)?;
    let spec = PdfCreateSpec {
        title: summary.doc.metadata.title.clone(),
        subtitle: Some(format!("{} worksheet(s)", summary.sheets.len())),
        author: summary.doc.metadata.author.clone(),
        subject: None,
        header_text: summary.doc.metadata.title.clone(),
        theme: theme.map(ToOwned::to_owned),
        page_size: Some(page_size.unwrap_or("a4_landscape").to_string()),
        margin_pt: Some(36.0),
        page_numbers: true,
        watermark: None,
        markdown: None,
        blocks: summary.doc.blocks,
        ..Default::default()
    };
    build_pdf_bytes(&spec)
}
