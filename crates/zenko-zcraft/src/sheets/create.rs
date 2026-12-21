//! Standards-compliant ECMA-376 `.xlsx` workbook compiler built directly over `OoxmlArchive`.
//!
//! Features:
//! - Strict 60/30/10 theme styling (`vermilion_print`, `obsidian_vermilion`, `executive_slate`, `minimal_mono`)
//! - Pre-evaluates every formula (`=SUM(...)`, `=NPV(...)`, etc.) and writes BOTH `<f>` and cached `<v>`
//! - Deterministic auto-column-width sizing (prevents Excel `###` truncation!)
//! - Frozen top header pane (`ySplit="1"`), `<autoFilter>`, zebra rows, currency/percent/integer formats
//! - Optional native OOXML `<conditionalFormatting>` rules

use crate::charts::{ChartSpec, render_chart_space_xml};
use crate::constants::{DocumentTheme, Rgb8, resolve_theme};
use crate::error::{ZCraftError, ZCraftResult};
use crate::ooxml::{OoxmlArchive, escape_xml};
use crate::sheets::formula::{FormulaCheckReport, evaluate_workbook_formulas};
use crate::sheets::model::{
    CellCoord, CellData, CellValue, SheetGrid, WorkbookModel, format_a1, format_number_clean,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConditionalRuleSpec {
    /// Cell range in A1 notation, e.g. `C2:C20`
    pub range: String,
    /// Operator: `less_than` | `greater_than` | `equal` | `not_equal`
    pub operator: String,
    /// Threshold formula/value, e.g. `"0"`
    pub threshold: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DataValidationSpec {
    /// Target A1 range, e.g. `D2:D50`
    pub range: String,
    /// Allowed dropdown options, e.g. `["Open", "In Progress", "Closed"]`
    pub options: Vec<String>,
    #[serde(default = "default_true")]
    pub allow_blank: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SheetSpec {
    pub name: String,
    #[serde(default)]
    pub headers: Vec<String>,
    #[serde(default)]
    pub rows: Vec<Vec<Value>>,
    #[serde(default = "default_true")]
    pub freeze_header: bool,
    #[serde(default = "default_true")]
    pub auto_filter: bool,
    /// Optional column format hints per column (`general` | `currency` | `percent` | `integer`)
    #[serde(default)]
    pub column_formats: Vec<String>,
    #[serde(default)]
    pub conditional_rules: Vec<ConditionalRuleSpec>,
    /// Optional native Excel `<dataValidations>` dropdown list rules
    #[serde(default)]
    pub data_validations: Vec<DataValidationSpec>,
    /// Optional native editable DrawingML charts embedded on this worksheet
    #[serde(default)]
    pub charts: Vec<ChartSpec>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct XlsxCreateSpec {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    pub sheets: Vec<SheetSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxBuildReceipt {
    pub bytes: usize,
    pub sheet_count: usize,
    pub total_rows: usize,
    pub chart_count: usize,
    pub validation_count: usize,
    pub theme: String,
    pub formula_report: FormulaCheckReport,
}

// Style indices inside `xl/styles.xml`:
// 0 = Normal text/general
// 1 = Header (bold + surface fill + accent bottom border)
// 2 = Zebra row text/general
// 3 = Currency (`$#,##0.00`)
// 4 = Percent (`0.0%`)
// 5 = Integer (`#,##0`)
// 6 = Zebra Currency
// 7 = Zebra Percent
// 8 = Zebra Integer
// 9 = Formula emphasis (bold right-aligned general)

pub fn build_xlsx_bytes(spec: &XlsxCreateSpec) -> ZCraftResult<(Vec<u8>, XlsxBuildReceipt)> {
    if spec.sheets.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "create_xlsx requires at least one sheet",
            "Provide `sheets: [{ \"name\": \"Summary\", \"headers\": [...], \"rows\": [...] }]`.",
        ));
    }
    let theme = resolve_theme(spec.theme.as_deref());

    // 1. Build in-memory WorkbookModel first so cross-sheet formulas evaluate accurately!
    let mut wb = WorkbookModel {
        sheets: Vec::with_capacity(spec.sheets.len()),
        title: spec.title.clone(),
        author: spec.author.clone(),
    };
    let mut total_rows = 0usize;

    for (idx, sheet_spec) in spec.sheets.iter().enumerate() {
        let name = sanitize_sheet_name(&sheet_spec.name, idx + 1);
        let mut cells = BTreeMap::new();
        let mut row_cursor = 0u32;

        if !sheet_spec.headers.is_empty() {
            for (c_idx, h) in sheet_spec.headers.iter().enumerate() {
                cells.insert(
                    CellCoord::new(0, c_idx as u16),
                    CellData {
                        value: CellValue::Text(h.clone()),
                        formula: None,
                        style_idx: Some(1),
                    },
                );
            }
            row_cursor = 1;
        }

        for (r_offset, row) in sheet_spec.rows.iter().enumerate() {
            let r = row_cursor + r_offset as u32;
            let zebra = r_offset % 2 == 1;
            for (c_idx, val) in row.iter().enumerate() {
                let mut cell = CellData::from_json_value(val);
                let fmt_hint = sheet_spec
                    .column_formats
                    .get(c_idx)
                    .map(String::as_str)
                    .unwrap_or("general");
                cell.style_idx = Some(resolve_cell_style_idx(fmt_hint, zebra, cell.formula.is_some()));
                cells.insert(CellCoord::new(r, c_idx as u16), cell);
            }
        }
        total_rows += sheet_spec.rows.len() + usize::from(!sheet_spec.headers.is_empty());

        wb.sheets.push(SheetGrid {
            name,
            xml_path: format!("xl/worksheets/sheet{}.xml", idx + 1),
            cells,
            frozen_rows: match sheet_spec.freeze_header && !sheet_spec.headers.is_empty() {
                true => 1,
                false => 0,
            },
            merged_cells: 0,
        });
    }

    // 2. Evaluate all formulas across sheets and populate cached `<v>` values!
    let formula_report = evaluate_workbook_formulas(&mut wb, true);

    // 3. Emit standards-compliant OOXML `.xlsx` archive (including native charts & data validations!)
    let mut archive = OoxmlArchive::new();
    let sheet_count = wb.sheets.len();
    let mut drawing_nums: Vec<usize> = Vec::new();
    let mut next_chart_num = 1usize;
    let mut total_validations = 0usize;

    for (idx, grid) in wb.sheets.iter().enumerate() {
        let s_spec = &spec.sheets[idx];
        let sheet_num = idx + 1;
        total_validations += s_spec.data_validations.len();
        let has_charts = !s_spec.charts.is_empty();

        let xml = render_worksheet_xml(
            grid,
            s_spec.auto_filter && !s_spec.headers.is_empty(),
            &s_spec.conditional_rules,
            &s_spec.data_validations,
            has_charts,
        );
        archive.write_entry(&grid.xml_path, xml.as_bytes())?;

        if has_charts {
            drawing_nums.push(sheet_num);
            let (_, col_count) = grid.dimensions();
            let default_anchor_col = col_count.saturating_add(1).max(3);
            let mut chart_ids_for_drawing = Vec::with_capacity(s_spec.charts.len());

            for (c_offset, chart) in s_spec.charts.iter().enumerate() {
                let c_num = next_chart_num;
                next_chart_num += 1;
                let chart_xml = render_chart_space_xml(chart, theme);
                archive.write_entry(&format!("xl/charts/chart{c_num}.xml"), chart_xml.as_bytes())?;
                chart_ids_for_drawing.push((c_offset + 1, c_num, chart));
            }

            let drawing_xml = render_sheet_drawing_xml(&chart_ids_for_drawing, default_anchor_col);
            archive.write_entry(
                &format!("xl/drawings/drawing{sheet_num}.xml"),
                drawing_xml.as_bytes(),
            )?;

            let drawing_rels = render_drawing_rels_xml(&chart_ids_for_drawing);
            archive.write_entry(
                &format!("xl/drawings/_rels/drawing{sheet_num}.xml.rels"),
                drawing_rels.as_bytes(),
            )?;

            let ws_rels = format!(
                concat!(
                    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
                    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
                    r#"<Relationship Id="rIdDraw1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing" Target="../drawings/drawing{sheet_num}.xml"/>"#,
                    r#"</Relationships>"#
                ),
                sheet_num = sheet_num
            );
            archive.write_entry(
                &format!("xl/worksheets/_rels/sheet{sheet_num}.xml.rels"),
                ws_rels.as_bytes(),
            )?;
        }
    }

    let chart_count = next_chart_num - 1;
    archive.write_entry(
        "[Content_Types].xml",
        content_types_xml(sheet_count, &drawing_nums, chart_count).as_bytes(),
    )?;
    archive.write_entry("_rels/.rels", ROOT_RELS_XML.as_bytes())?;
    archive.write_entry("docProps/core.xml", core_props_xml(spec).as_bytes())?;
    archive.write_entry("docProps/app.xml", APP_PROPS_XML.as_bytes())?;
    archive.write_entry("xl/workbook.xml", workbook_xml(&wb).as_bytes())?;
    archive.write_entry("xl/_rels/workbook.xml.rels", workbook_rels_xml(sheet_count).as_bytes())?;
    archive.write_entry("xl/styles.xml", styles_xml(theme).as_bytes())?;

    let bytes = archive.to_bytes()?;
    let receipt = XlsxBuildReceipt {
        bytes: bytes.len(),
        sheet_count,
        total_rows,
        chart_count,
        validation_count: total_validations,
        theme: theme.id.to_string(),
        formula_report,
    };
    Ok((bytes, receipt))
}

pub(crate) fn render_worksheet_xml(
    grid: &SheetGrid,
    auto_filter: bool,
    conditional_rules: &[ConditionalRuleSpec],
    data_validations: &[DataValidationSpec],
    has_drawing: bool,
) -> String {
    let (row_count, col_count) = grid.dimensions();

    // Auto-column-width math: track max display char count per column (clamped 10..48 chars)
    let mut col_widths = vec![10.0_f32; usize::from(col_count)];
    for (coord, cell) in &grid.cells {
        let disp = cell.value.display_string();
        let w = (disp.chars().count() as f32 + 4.0).clamp(10.0, 48.0);
        if let Some(slot) = col_widths.get_mut(usize::from(coord.col)) {
            *slot = slot.max(w);
        }
    }

    let mut cols_xml = String::new();
    if !col_widths.is_empty() {
        cols_xml.push_str("<cols>");
        for (idx, width) in col_widths.iter().enumerate() {
            let c1 = idx + 1;
            cols_xml.push_str(&format!(
                r#"<col min="{c1}" max="{c1}" width="{width:.2}" customWidth="1"/>"#
            ));
        }
        cols_xml.push_str("</cols>");
    }

    let views_xml = match grid.frozen_rows > 0 {
        true => format!(
            r#"<sheetViews><sheetView workbookViewId="0"><pane ySplit="{}" topLeftCell="A{}" activePane="bottomLeft" state="frozen"/></sheetView></sheetViews>"#,
            grid.frozen_rows,
            grid.frozen_rows + 1
        ),
        false => r#"<sheetViews><sheetView workbookViewId="0"/></sheetViews>"#.to_string(),
    };

    // Group sparse cells by row index in sorted order
    let mut rows_map: BTreeMap<u32, Vec<(u16, &CellData)>> = BTreeMap::new();
    for (coord, cell) in &grid.cells {
        rows_map.entry(coord.row).or_default().push((coord.col, cell));
    }

    let mut sheet_data = String::with_capacity(grid.cells.len() * 64);
    for (r_idx, cells) in rows_map {
        let r1 = r_idx + 1;
        let ht = match r_idx == 0 && grid.frozen_rows > 0 {
            true => r#" ht="24" customHeight="1""#,
            false => "",
        };
        sheet_data.push_str(&format!(r#"<row r="{r1}"{ht}>"#));
        for (c_idx, cell) in cells {
            sheet_data.push_str(&render_cell_xml(r_idx, c_idx, cell));
        }
        sheet_data.push_str("</row>");
    }

    let filter_xml = match auto_filter && row_count > 0 && col_count > 0 {
        true => format!(
            r#"<autoFilter ref="A1:{}"/>"#,
            format_a1(row_count - 1, col_count - 1)
        ),
        false => String::new(),
    };

    let mut cf_xml = String::new();
    for (i, rule) in conditional_rules.iter().enumerate() {
        let op = match rule.operator.trim().to_ascii_lowercase().as_str() {
            "less_than" | "lt" | "<" => "lessThan",
            "greater_than" | "gt" | ">" => "greaterThan",
            "not_equal" | "ne" | "<>" => "notEqual",
            _ => "equal",
        };
        let prio = i + 1;
        cf_xml.push_str(&format!(
            r#"<conditionalFormatting sqref="{}"><cfRule type="cellIs" dxfId="0" priority="{prio}" operator="{op}"><formula>{}</formula></cfRule></conditionalFormatting>"#,
            escape_xml(&rule.range),
            escape_xml(&rule.threshold)
        ));
    }

    let dv_xml = if !data_validations.is_empty() {
        let mut inner = String::new();
        for dv in data_validations {
            let allow_blank = u8::from(dv.allow_blank);
            let list_expr = format!(
                "\"{}\"",
                dv.options
                    .iter()
                    .map(|o| o.replace('"', ""))
                    .collect::<Vec<_>>()
                    .join(",")
            );
            inner.push_str(&format!(
                r#"<dataValidation type="list" allowBlank="{allow_blank}" showInputMessage="1" showErrorMessage="1" sqref="{}"><formula1>{}</formula1></dataValidation>"#,
                escape_xml(&dv.range),
                escape_xml(&list_expr),
            ));
        }
        format!(
            r#"<dataValidations count="{}">{inner}</dataValidations>"#,
            data_validations.len()
        )
    } else {
        String::new()
    };

    let drawing_xml = if has_drawing {
        r#"<drawing r:id="rIdDraw1"/>"#
    } else {
        ""
    };

    let dim_ref = match row_count > 0 && col_count > 0 {
        true => format!("A1:{}", format_a1(row_count - 1, col_count - 1)),
        false => "A1".to_string(),
    };

    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
            r#"<dimension ref="{dim_ref}"/>{views_xml}{cols_xml}"#,
            r#"<sheetData>{sheet_data}</sheetData>{filter_xml}{cf_xml}{dv_xml}{drawing_xml}</worksheet>"#
        ),
        dim_ref = dim_ref,
        views_xml = views_xml,
        cols_xml = cols_xml,
        sheet_data = sheet_data,
        filter_xml = filter_xml,
        cf_xml = cf_xml,
        dv_xml = dv_xml,
        drawing_xml = drawing_xml,
    )
}

fn render_sheet_drawing_xml(
    charts: &[(usize, usize, &ChartSpec)],
    default_col: u16,
) -> String {
    let mut anchors = String::new();
    for (idx, &(rid_num, chart_num, chart)) in charts.iter().enumerate() {
        let from_col = chart.anchor_col.unwrap_or(default_col);
        let from_row = chart.anchor_row.unwrap_or((idx as u32) * 16 + 1);
        let to_col = from_col + 8;
        let to_row = from_row + 14;
        let name = chart
            .title
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("Zenko Chart");
        anchors.push_str(&format!(
            concat!(
                r#"<xdr:twoCellAnchor>"#,
                r#"<xdr:from><xdr:col>{from_col}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{from_row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:from>"#,
                r#"<xdr:to><xdr:col>{to_col}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{to_row}</xdr:row><xdr:rowOff>0</xdr:rowOff></xdr:to>"#,
                r#"<xdr:graphicFrame macro=""><xdr:nvGraphicFramePr><xdr:cNvPr id="{cid}" name="{name}"/><xdr:cNvGraphicFramePr/></xdr:nvGraphicFramePr>"#,
                r#"<xdr:xfrm><a:off x="0" y="0"/><a:ext cx="0" cy="0"/></xdr:xfrm>"#,
                r#"<a:graphic><a:graphicData uri="http://schemas.openxmlformats.org/drawingml/2006/chart">"#,
                r#"<c:chart xmlns:c="http://schemas.openxmlformats.org/drawingml/2006/chart" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" r:id="rId{rid_num}"/>"#,
                r#"</a:graphicData></a:graphic></xdr:graphicFrame><xdr:clientData/></xdr:twoCellAnchor>"#
            ),
            from_col = from_col,
            from_row = from_row,
            to_col = to_col,
            to_row = to_row,
            cid = chart_num + 1,
            name = escape_xml(name),
            rid_num = rid_num,
        ));
    }
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<xdr:wsDr xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" "#,
            r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">{anchors}</xdr:wsDr>"#
        ),
        anchors = anchors,
    )
}

fn render_drawing_rels_xml(charts: &[(usize, usize, &ChartSpec)]) -> String {
    let mut rels = String::new();
    for &(rid_num, chart_num, _) in charts {
        rels.push_str(&format!(
            r#"<Relationship Id="rId{rid_num}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart" Target="../charts/chart{chart_num}.xml"/>"#
        ));
    }
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#
        ),
        rels = rels,
    )
}

pub(crate) fn render_cell_xml(row: u32, col: u16, cell: &CellData) -> String {
    let r_ref = format_a1(row, col);
    let s_attr = cell
        .style_idx
        .map(|s| format!(r#" s="{s}""#))
        .unwrap_or_default();

    if let Some(ref formula) = cell.formula {
        let f_esc = escape_xml(formula);
        return match &cell.value {
            CellValue::Number(n) if n.is_finite() => format!(
                r#"<c r="{r_ref}"{s_attr}><f>{f_esc}</f><v>{}</v></c>"#,
                format_number_clean(*n)
            ),
            CellValue::Number(_) => {
                format!(r#"<c r="{r_ref}"{s_attr} t="e"><f>{f_esc}</f><v>#NUM!</v></c>"#)
            }
            CellValue::Bool(b) => format!(
                r#"<c r="{r_ref}"{s_attr} t="b"><f>{f_esc}</f><v>{}</v></c>"#,
                u8::from(*b)
            ),
            CellValue::Text(s) => format!(
                r#"<c r="{r_ref}"{s_attr} t="str"><f>{f_esc}</f><v>{}</v></c>"#,
                escape_xml(s)
            ),
            CellValue::Error(e) => format!(
                r#"<c r="{r_ref}"{s_attr} t="e"><f>{f_esc}</f><v>{}</v></c>"#,
                escape_xml(e)
            ),
            CellValue::Empty => format!(r#"<c r="{r_ref}"{s_attr}><f>{f_esc}</f></c>"#),
        };
    }

    match &cell.value {
        CellValue::Empty => format!(r#"<c r="{r_ref}"{s_attr}/>"#),
        CellValue::Number(n) if n.is_finite() => {
            format!(r#"<c r="{r_ref}"{s_attr}><v>{}</v></c>"#, format_number_clean(*n))
        }
        CellValue::Number(_) => format!(r#"<c r="{r_ref}"{s_attr} t="e"><v>#NUM!</v></c>"#),
        CellValue::Bool(b) => {
            format!(r#"<c r="{r_ref}"{s_attr} t="b"><v>{}</v></c>"#, u8::from(*b))
        }
        CellValue::Error(e) => {
            format!(r#"<c r="{r_ref}"{s_attr} t="e"><v>{}</v></c>"#, escape_xml(e))
        }
        CellValue::Text(s) => format!(
            r#"<c r="{r_ref}"{s_attr} t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
            escape_xml(s)
        ),
    }
}

fn resolve_cell_style_idx(fmt_hint: &str, zebra: bool, is_formula: bool) -> u32 {
    match fmt_hint.trim().to_ascii_lowercase().as_str() {
        "currency" | "usd" | "money" => match zebra {
            true => 6,
            false => 3,
        },
        "percent" | "pct" | "%" => match zebra {
            true => 7,
            false => 4,
        },
        "integer" | "int" => match zebra {
            true => 8,
            false => 5,
        },
        _ if is_formula => 9,
        _ => match zebra {
            true => 2,
            false => 0,
        },
    }
}

pub(crate) fn sanitize_sheet_name(raw: &str, fallback_idx: usize) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .filter(|c| !matches!(c, '\\' | '/' | '?' | '*' | '[' | ']' | ':'))
        .take(31)
        .collect();
    match clean.is_empty() {
        true => format!("Sheet{fallback_idx}"),
        false => clean,
    }
}

fn argb(c: Rgb8) -> String {
    format!("FF{:02X}{:02X}{:02X}", c.r, c.g, c.b)
}

fn content_types_xml(sheet_count: usize, drawing_nums: &[usize], chart_count: usize) -> String {
    let mut overrides = String::new();
    for i in 1..=sheet_count {
        overrides.push_str(&format!(
            r#"<Override PartName="/xl/worksheets/sheet{i}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#
        ));
    }
    for &d in drawing_nums {
        overrides.push_str(&format!(
            r#"<Override PartName="/xl/drawings/drawing{d}.xml" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>"#
        ));
    }
    for c in 1..=chart_count {
        overrides.push_str(&format!(
            r#"<Override PartName="/xl/charts/chart{c}.xml" ContentType="application/vnd.openxmlformats-officedocument.drawingml.chart+xml"/>"#
        ));
    }
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
            r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#,
            r#"<Default Extension="xml" ContentType="application/xml"/>"#,
            r#"<Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
            r#"<Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#,
            r#"<Override PartName="/docProps/core.xml" ContentType="application/vnd.openxmlformats-package.core-properties+xml"/>"#,
            r#"<Override PartName="/docProps/app.xml" ContentType="application/vnd.openxmlformats-officedocument.extended-properties+xml"/>"#,
            "{overrides}</Types>"
        ),
        overrides = overrides,
    )
}

const ROOT_RELS_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    r#"<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>"#,
    r#"<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/package/2006/relationships/metadata/core-properties" Target="docProps/core.xml"/>"#,
    r#"<Relationship Id="rId3" Type="http://schemas.openxmlformats.org/package/2006/relationships/extended-properties" Target="docProps/app.xml"/>"#,
    r#"</Relationships>"#
);

fn core_props_xml(spec: &XlsxCreateSpec) -> String {
    let title = escape_xml(spec.title.as_deref().unwrap_or(""));
    let author = escape_xml(spec.author.as_deref().unwrap_or("Zenko ZCraft"));
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<cp:coreProperties xmlns:cp="http://schemas.openxmlformats.org/package/2006/metadata/core-properties" "#,
            r#"xmlns:dc="http://purl.org/dc/elements/1.1/">"#,
            r#"<dc:title>{title}</dc:title><dc:creator>{author}</dc:creator></cp:coreProperties>"#
        ),
        title = title,
        author = author,
    )
}

const APP_PROPS_XML: &str = concat!(
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
    r#"<Properties xmlns="http://schemas.openxmlformats.org/officeDocument/2006/extended-properties">"#,
    r#"<Application>Zenko ZCraft</Application></Properties>"#
);

fn workbook_xml(wb: &WorkbookModel) -> String {
    let mut sheets_xml = String::new();
    for (idx, sheet) in wb.sheets.iter().enumerate() {
        let id = idx + 1;
        sheets_xml.push_str(&format!(
            r#"<sheet name="{}" sheetId="{id}" r:id="rId{id}"/>"#,
            escape_xml(&sheet.name)
        ));
    }
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" "#,
            r#"xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">"#,
            r#"<sheets>{sheets_xml}</sheets></workbook>"#
        ),
        sheets_xml = sheets_xml,
    )
}

fn workbook_rels_xml(sheet_count: usize) -> String {
    let mut rels = String::new();
    for i in 1..=sheet_count {
        rels.push_str(&format!(
            r#"<Relationship Id="rId{i}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{i}.xml"/>"#
        ));
    }
    let styles_rid = sheet_count + 1;
    rels.push_str(&format!(
        r#"<Relationship Id="rId{styles_rid}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>"#
    ));
    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{rels}</Relationships>"#
        ),
        rels = rels,
    )
}

fn styles_xml(theme: &DocumentTheme) -> String {
    let ink = argb(theme.ink_primary);
    let accent = argb(theme.accent);
    let surface = argb(theme.surface);
    let surface_alt = argb(theme.surface_alt);
    let border = argb(theme.border);

    format!(
        concat!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#,
            r#"<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
            r#"<numFmts count="3">"#,
            r##"<numFmt numFmtId="164" formatCode="$#,##0.00"/>"##,
            r##"<numFmt numFmtId="165" formatCode="0.0%"/>"##,
            r##"<numFmt numFmtId="166" formatCode="#,##0"/>"##,
            r#"</numFmts>"#,
            r#"<fonts count="3">"#,
            r#"<font><sz val="10"/><color rgb="{ink}"/><name val="Liberation Sans"/></font>"#,
            r#"<font><b/><sz val="10"/><color rgb="{ink}"/><name val="Liberation Sans"/></font>"#,
            r#"<font><b/><sz val="10"/><color rgb="{accent}"/><name val="Liberation Sans"/></font>"#,
            r#"</fonts>"#,
            r#"<fills count="4">"#,
            r#"<fill><patternFill patternType="none"/></fill>"#,
            r#"<fill><patternFill patternType="gray125"/></fill>"#,
            r#"<fill><patternFill patternType="solid"><fgColor rgb="{surface}"/></patternFill></fill>"#,
            r#"<fill><patternFill patternType="solid"><fgColor rgb="{surface_alt}"/></patternFill></fill>"#,
            r#"</fills>"#,
            r#"<borders count="3">"#,
            r#"<border><left/><right/><top/><bottom/><diagonal/></border>"#,
            r#"<border><left/><right/><top/><bottom style="medium"><color rgb="{accent}"/></bottom><diagonal/></border>"#,
            r#"<border><left/><right/><top/><bottom style="thin"><color rgb="{border}"/></bottom><diagonal/></border>"#,
            r#"</borders>"#,
            r#"<cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs>"#,
            r#"<cellXfs count="10">"#,
            r#"<xf numFmtId="0" fontId="0" fillId="0" borderId="2" xfId="0"/>"#,
            r#"<xf numFmtId="0" fontId="1" fillId="2" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1"/>"#,
            r#"<xf numFmtId="0" fontId="0" fillId="3" borderId="2" xfId="0" applyFill="1" applyBorder="1"/>"#,
            r#"<xf numFmtId="164" fontId="0" fillId="0" borderId="2" xfId="0" applyNumberFormat="1" applyAlignment="1"><alignment horizontal="right"/></xf>"#,
            r#"<xf numFmtId="165" fontId="0" fillId="0" borderId="2" xfId="0" applyNumberFormat="1" applyAlignment="1"><alignment horizontal="right"/></xf>"#,
            r#"<xf numFmtId="166" fontId="0" fillId="0" borderId="2" xfId="0" applyNumberFormat="1" applyAlignment="1"><alignment horizontal="right"/></xf>"#,
            r#"<xf numFmtId="164" fontId="0" fillId="3" borderId="2" xfId="0" applyNumberFormat="1" applyFill="1" applyAlignment="1"><alignment horizontal="right"/></xf>"#,
            r#"<xf numFmtId="165" fontId="0" fillId="3" borderId="2" xfId="0" applyNumberFormat="1" applyFill="1" applyAlignment="1"><alignment horizontal="right"/></xf>"#,
            r#"<xf numFmtId="166" fontId="0" fillId="3" borderId="2" xfId="0" applyNumberFormat="1" applyFill="1" applyAlignment="1"><alignment horizontal="right"/></xf>"#,
            r#"<xf numFmtId="0" fontId="1" fillId="0" borderId="2" xfId="0" applyFont="1" applyAlignment="1"><alignment horizontal="right"/></xf>"#,
            r#"</cellXfs>"#,
            r#"<dxfs count="1"><dxf><font><b/><color rgb="{accent}"/></font><fill><patternFill patternType="solid"><bgColor rgb="{surface}"/></patternFill></fill></dxf></dxfs>"#,
            r#"</styleSheet>"#
        ),
        ink = ink,
        accent = accent,
        surface = surface,
        surface_alt = surface_alt,
        border = border,
    )
}
