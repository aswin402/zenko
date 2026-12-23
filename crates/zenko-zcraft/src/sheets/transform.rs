//! Pure-Rust deterministic Excel data transformation, targeted range slicing, and live Pivot
//! table generation (inspired by `gridcraft`, zero regex, zero `.unwrap()`, zero new crates).
//!
//! Capabilities:
//! - `read_xlsx_range_bytes`: bounded A1 range slice (`Sales!A1:F25`) with formatted display values + formulas
//! - `transform_xlsx_bytes`: filter rows (`eq|ne|gt|gte|lt|lte|contains|starts_with|ends_with|not_empty|is_empty`),
//!   multi-key sort (numeric-aware + string tie-break), deduplicate by column(s), and row limit —
//!   preserving untouched sheets, styles, charts, and media byte-for-byte
//! - `pivot_xlsx_bytes`: GroupBy (`row_field` × optional `col_field`, `sum|avg|count|min|max`) emitted
//!   as a clean Pivot worksheet with optional live `=SUMIFS` / `=COUNTIFS` / `=AVERAGEIFS` + `=SUM` totals!

use crate::constants::XLSX_FILTER_OPS;
use crate::error::{ZCraftError, ZCraftResult};
use crate::ooxml::{OoxmlArchive, OoxmlArchiveView};
use crate::sheets::create::{render_worksheet_xml, sanitize_sheet_name};
use crate::sheets::formula::{FormulaCheckReport, evaluate_workbook_formulas};
use crate::sheets::inspect::parse_xlsx_from_archive;
use crate::sheets::model::{
    CellCoord, CellData, CellValue, SheetGrid, WorkbookModel, format_a1, parse_a1,
};
use crate::sheets::numfmt::format_cell_value_with_numfmt;
use crate::sheets::surgical::{
    find_next_worksheet_file_num, register_added_sheets, replace_sheet_data_preserving_chrome,
};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashSet};

// ── Targeted A1 Range Reader ─────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxRangeSlice {
    pub sheet: String,
    pub range: String,
    pub start_row: u32,
    pub end_row: u32,
    pub start_col: u16,
    pub end_col: u16,
    pub row_count: usize,
    pub col_count: usize,
    pub rows: Vec<Vec<String>>,
    pub raw_values: Vec<Vec<CellValue>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub formulas: BTreeMap<String, String>,
}

/// Reads an exact bounded A1 slice such as `"Sales!A1:F25"`, `"'Q1 Data'!B2:D12"`, or `"A1:E10"`,
/// returning `numfmt`-formatted display strings, raw typed values, and any cell formulas in range.
pub fn read_xlsx_range_bytes(bytes: &[u8], range_ref: &str) -> ZCraftResult<XlsxRangeSlice> {
    let archive = OoxmlArchiveView::from_bytes(bytes)?;
    let wb = parse_xlsx_from_archive(&archive)?;
    if wb.sheets.is_empty() {
        return Err(ZCraftError::format(
            "workbook contains 0 worksheets",
            "Provide a valid `.xlsx` workbook with at least one worksheet.",
        ));
    }

    let (sheet_opt, start, end) = parse_sheet_range_ref(range_ref)?;
    let sheet = match sheet_opt {
        Some(ref name) => wb.sheet(name).ok_or_else(|| {
            ZCraftError::invalid_arg(
                format!("worksheet `{name}` not found"),
                format!("Available sheets: {}", wb.sheet_names().join(", ")),
            )
        })?,
        None => &wb.sheets[0],
    };

    let r0 = start.row.min(end.row);
    let r1 = start.row.max(end.row);
    let c0 = start.col.min(end.col);
    let c1 = start.col.max(end.col);
    let total_cells = u64::from(r1 - r0 + 1) * u64::from(c1 - c0 + 1);
    if total_cells > 50_000 {
        return Err(ZCraftError::invalid_arg(
            format!("range `{range_ref}` covers {total_cells} cells (cap is 50,000)"),
            "Request a smaller slice such as `Sheet1!A1:Z200`.",
        ));
    }

    let mut rows = Vec::with_capacity((r1 - r0 + 1) as usize);
    let mut raw_values = Vec::with_capacity((r1 - r0 + 1) as usize);
    let mut formulas = BTreeMap::new();

    for r in r0..=r1 {
        let mut disp_row = Vec::with_capacity(usize::from(c1 - c0 + 1));
        let mut val_row = Vec::with_capacity(usize::from(c1 - c0 + 1));
        for c in c0..=c1 {
            let coord = CellCoord::new(r, c);
            if let Some(cell) = sheet.cells.get(&coord) {
                let fmt = cell
                    .style_idx
                    .and_then(|s| wb.style_formats.get(s as usize))
                    .map(String::as_str);
                disp_row.push(format_cell_value_with_numfmt(&cell.value, fmt));
                val_row.push(cell.value.clone());
                if let Some(ref f) = cell.formula {
                    formulas.insert(coord.to_a1(), format!("={f}"));
                }
            } else {
                disp_row.push(String::new());
                val_row.push(CellValue::Empty);
            }
        }
        rows.push(disp_row);
        raw_values.push(val_row);
    }

    let canonical_range = format!("{}:{}", format_a1(r0, c0), format_a1(r1, c1));
    Ok(XlsxRangeSlice {
        sheet: sheet.name.clone(),
        range: canonical_range,
        start_row: r0 + 1,
        end_row: r1 + 1,
        start_col: c0 + 1,
        end_col: c1 + 1,
        row_count: rows.len(),
        col_count: usize::from(c1 - c0 + 1),
        rows,
        raw_values,
        formulas,
    })
}

fn parse_sheet_range_ref(raw: &str) -> ZCraftResult<(Option<String>, CellCoord, CellCoord)> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "empty Excel range reference",
            "Provide an A1 range such as `Sheet1!A1:F25` or `A1:D10`.",
        ));
    }
    let (sheet_opt, coords_part) = match trimmed.rsplit_once('!') {
        Some((s, rest)) => {
            let clean_sheet = s.trim().trim_matches('\'').replace("''", "'");
            if clean_sheet.is_empty() {
                return Err(ZCraftError::invalid_arg(
                    format!("empty sheet name in `{trimmed}`"),
                    "Provide `SheetName!A1:D10` or bare `A1:D10`.",
                ));
            }
            (Some(clean_sheet), rest.trim())
        }
        None => (None, trimmed),
    };
    if let Some((a, b)) = coords_part.split_once(':') {
        Ok((sheet_opt, parse_a1(a)?, parse_a1(b)?))
    } else {
        let single = parse_a1(coords_part)?;
        Ok((sheet_opt, single, single))
    }
}

// ── Deterministic Filter / Sort / Deduplicate Transform ──────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum XlsxFilterOp {
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    Lte,
    Contains,
    StartsWith,
    EndsWith,
    NotEmpty,
    IsEmpty,
}

impl XlsxFilterOp {
    pub fn parse(raw: &str) -> ZCraftResult<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "eq" | "=" | "==" => Ok(Self::Eq),
            "ne" | "<>" | "!=" => Ok(Self::Ne),
            "gt" | ">" => Ok(Self::Gt),
            "gte" | ">=" => Ok(Self::Gte),
            "lt" | "<" => Ok(Self::Lt),
            "lte" | "<=" => Ok(Self::Lte),
            "contains" => Ok(Self::Contains),
            "starts_with" | "startswith" => Ok(Self::StartsWith),
            "ends_with" | "endswith" => Ok(Self::EndsWith),
            "not_empty" | "non_empty" => Ok(Self::NotEmpty),
            "is_empty" | "empty" => Ok(Self::IsEmpty),
            other => Err(ZCraftError::invalid_arg(
                format!("unsupported filter op `{other}`"),
                format!("Valid filter ops: {}", XLSX_FILTER_OPS.join(", ")),
            )),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxFilterSpec {
    /// Column header name (case-insensitive) or Excel column letter (`A`, `C`)
    pub column: String,
    /// Operator (`eq|ne|gt|gte|lt|lte|contains|starts_with|ends_with|not_empty|is_empty`)
    pub op: String,
    #[serde(default)]
    pub value: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxSortSpec {
    /// Column header name (case-insensitive) or Excel column letter (`A`, `C`)
    pub column: String,
    #[serde(default)]
    pub descending: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct XlsxTransformRequest {
    /// Source worksheet name (defaults to first sheet)
    #[serde(default)]
    pub sheet: Option<String>,
    /// Optional target worksheet name; when omitted, updates `sheet` in-place
    #[serde(default)]
    pub target_sheet: Option<String>,
    #[serde(default = "default_true")]
    pub has_header: bool,
    #[serde(default)]
    pub filters: Vec<XlsxFilterSpec>,
    #[serde(default)]
    pub sort_by: Vec<XlsxSortSpec>,
    /// Optional column names/letters used to deduplicate rows (keeps first occurrence)
    #[serde(default)]
    pub deduplicate_columns: Option<Vec<String>>,
    /// Deduplicate across all columns when true and `deduplicate_columns` is unset
    #[serde(default)]
    pub deduplicate_all: bool,
    /// Optional cap on kept data rows after filtering, deduplicating, and sorting
    #[serde(default)]
    pub limit: Option<usize>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxTransformReceipt {
    pub bytes: usize,
    pub source_sheet: String,
    pub target_sheet: String,
    pub rows_before: usize,
    pub rows_after: usize,
    pub rows_filtered_out: usize,
    pub duplicates_removed: usize,
    pub untouched_parts_preserved: usize,
    pub formula_report: FormulaCheckReport,
}

/// Applies deterministic filtering, deduplication, sorting, and optional row capping to an `.xlsx`
/// worksheet (in-place or into a new `target_sheet`), preserving untouched sheets/charts/media!
pub fn transform_xlsx_bytes(
    source_bytes: &[u8],
    req: &XlsxTransformRequest,
) -> ZCraftResult<(Vec<u8>, XlsxTransformReceipt)> {
    let mut archive = OoxmlArchive::from_bytes(source_bytes)?;
    let total_parts = archive.entry_names().len();
    let mut wb = parse_xlsx_from_archive(&archive)?;
    if wb.sheets.is_empty() {
        return Err(ZCraftError::format(
            "workbook contains 0 worksheets",
            "Provide a valid `.xlsx` workbook.",
        ));
    }

    let src_idx = resolve_sheet_idx(&wb, req.sheet.as_deref())?;
    let source_sheet_name = wb.sheets[src_idx].name.clone();
    let (row_count, col_count) = wb.sheets[src_idx].dimensions();

    if row_count == 0 || col_count == 0 {
        return Err(ZCraftError::invalid_arg(
            format!("worksheet `{source_sheet_name}` is empty"),
            "Provide a worksheet with data rows to transform.",
        ));
    }

    // Extract structured rows preserving CellData (value, style_idx)
    let mut all_rows: Vec<Vec<Option<CellData>>> = Vec::with_capacity(row_count as usize);
    for r in 0..row_count {
        let mut row = Vec::with_capacity(usize::from(col_count));
        for c in 0..col_count {
            row.push(wb.sheets[src_idx].cells.get(&CellCoord::new(r, c)).cloned());
        }
        all_rows.push(row);
    }

    let (header_row, mut data_rows) = match req.has_header && !all_rows.is_empty() {
        true => (Some(all_rows.remove(0)), all_rows),
        false => (None, all_rows),
    };

    let header_names: Vec<String> = match &header_row {
        Some(hdr) => hdr
            .iter()
            .map(|opt| {
                opt.as_ref()
                    .map(|c| c.value.display_string())
                    .unwrap_or_default()
            })
            .collect(),
        None => Vec::new(),
    };

    let rows_before = data_rows.len();

    // 1. Resolve filter specs & apply filters
    let parsed_filters: Vec<(usize, XlsxFilterOp, CellValue)> = req
        .filters
        .iter()
        .map(|f| {
            let col_idx = resolve_col_index(&f.column, &header_names, usize::from(col_count))?;
            let op = XlsxFilterOp::parse(&f.op)?;
            let rhs = f
                .value
                .as_ref()
                .map(|v| CellData::from_json_value(v).value)
                .unwrap_or(CellValue::Empty);
            Ok((col_idx, op, rhs))
        })
        .collect::<ZCraftResult<Vec<_>>>()?;

    if !parsed_filters.is_empty() {
        data_rows.retain(|row| {
            parsed_filters.iter().all(|(col_idx, op, rhs)| {
                let cell_val = row
                    .get(*col_idx)
                    .and_then(|o| o.as_ref())
                    .map(|c| &c.value)
                    .unwrap_or(&CellValue::Empty);
                eval_filter_predicate(cell_val, *op, rhs)
            })
        });
    }
    let rows_after_filter = data_rows.len();
    let rows_filtered_out = rows_before.saturating_sub(rows_after_filter);

    // 2. Deduplicate (preserving first occurrence order)
    let dedup_cols: Option<Vec<usize>> = if let Some(ref cols) = req.deduplicate_columns {
        Some(
            cols.iter()
                .map(|c| resolve_col_index(c, &header_names, usize::from(col_count)))
                .collect::<ZCraftResult<Vec<_>>>()?,
        )
    } else if req.deduplicate_all {
        Some((0..usize::from(col_count)).collect())
    } else {
        None
    };

    let mut duplicates_removed = 0usize;
    if let Some(ref cols) = dedup_cols {
        let mut seen: HashSet<Vec<String>> = HashSet::new();
        let mut unique = Vec::with_capacity(data_rows.len());
        for row in data_rows {
            let key: Vec<String> = cols
                .iter()
                .map(|&ci| {
                    row.get(ci)
                        .and_then(|o| o.as_ref())
                        .map(|c| c.value.display_string().trim().to_ascii_lowercase())
                        .unwrap_or_default()
                })
                .collect();
            if seen.insert(key) {
                unique.push(row);
            } else {
                duplicates_removed += 1;
            }
        }
        data_rows = unique;
    }

    // 3. Multi-key sort (numeric-aware with case-insensitive string tie-break)
    let parsed_sorts: Vec<(usize, bool)> = req
        .sort_by
        .iter()
        .map(|s| {
            let ci = resolve_col_index(&s.column, &header_names, usize::from(col_count))?;
            Ok((ci, s.descending))
        })
        .collect::<ZCraftResult<Vec<_>>>()?;

    if !parsed_sorts.is_empty() {
        data_rows.sort_by(|a, b| {
            for &(ci, desc) in &parsed_sorts {
                let va = a
                    .get(ci)
                    .and_then(|o| o.as_ref())
                    .map(|c| &c.value)
                    .unwrap_or(&CellValue::Empty);
                let vb = b
                    .get(ci)
                    .and_then(|o| o.as_ref())
                    .map(|c| &c.value)
                    .unwrap_or(&CellValue::Empty);
                let ord = compare_sort_values(va, vb);
                if ord != Ordering::Equal {
                    return match desc {
                        true => ord.reverse(),
                        false => ord,
                    };
                }
            }
            Ordering::Equal
        });
    }

    // 4. Optional row limit
    if let Some(limit) = req.limit {
        data_rows.truncate(limit);
    }
    let rows_after = data_rows.len();

    // 5. Rebuild target SheetGrid cells
    let mut new_cells: BTreeMap<CellCoord, CellData> = BTreeMap::new();
    let mut row_cursor = 0u32;
    if let Some(hdr) = header_row {
        for (c_idx, opt) in hdr.into_iter().enumerate() {
            if let Some(cell) = opt {
                new_cells.insert(CellCoord::new(0, c_idx as u16), cell);
            }
        }
        row_cursor = 1;
    }
    for (offset, row) in data_rows.into_iter().enumerate() {
        let r = row_cursor + offset as u32;
        for (c_idx, opt) in row.into_iter().enumerate() {
            if let Some(mut cell) = opt {
                // Drop stale row-relative formulas after row reordering/filtering, preserving evaluated values
                if !parsed_sorts.is_empty() || !parsed_filters.is_empty() || dedup_cols.is_some() {
                    cell.formula = None;
                }
                new_cells.insert(CellCoord::new(r, c_idx as u16), cell);
            }
        }
    }

    // 6. Write back either in-place or to `target_sheet`
    let (target_idx, target_sheet_name, added_indices) = match req
        .target_sheet
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(t_name) => {
            if let Some(existing) = wb
                .sheets
                .iter()
                .position(|s| s.name.eq_ignore_ascii_case(t_name))
            {
                let name = wb.sheets[existing].name.clone();
                wb.sheets[existing].cells = new_cells;
                (existing, name, Vec::new())
            } else {
                let clean_name = sanitize_sheet_name(t_name, wb.sheets.len() + 1);
                let new_idx = wb.sheets.len();
                let next_num = find_next_worksheet_file_num(&archive, &wb);
                let xml_path = format!("xl/worksheets/sheet{next_num}.xml");
                wb.sheets.push(SheetGrid {
                    name: clean_name.clone(),
                    xml_path,
                    cells: new_cells,
                    frozen_rows: u32::from(req.has_header),
                    merged_cells: 0,
                });
                (new_idx, clean_name, vec![new_idx])
            }
        }
        None => {
            wb.sheets[src_idx].cells = new_cells;
            (src_idx, source_sheet_name.clone(), Vec::new())
        }
    };

    let formula_report = evaluate_workbook_formulas(&mut wb, true);
    let mut parts_written = 0usize;
    let target_grid = &wb.sheets[target_idx];
    if archive.contains(&target_grid.xml_path) {
        let orig = archive.read_entry_utf8(&target_grid.xml_path)?;
        let patched = replace_sheet_data_preserving_chrome(&orig, target_grid);
        archive.write_entry(&target_grid.xml_path, patched.as_bytes())?;
    } else {
        let fresh = render_worksheet_xml(target_grid, req.has_header, &[], &[], false);
        archive.write_entry(&target_grid.xml_path, fresh.as_bytes())?;
    }
    parts_written += 1;

    if !added_indices.is_empty() {
        register_added_sheets(&mut archive, &wb, &added_indices)?;
        parts_written += 3;
    }

    let bytes = archive.to_bytes()?;
    let byte_len = bytes.len();
    Ok((
        bytes,
        XlsxTransformReceipt {
            bytes: byte_len,
            source_sheet: source_sheet_name,
            target_sheet: target_sheet_name,
            rows_before,
            rows_after,
            rows_filtered_out,
            duplicates_removed,
            untouched_parts_preserved: total_parts.saturating_sub(parts_written),
            formula_report,
        },
    ))
}

// ── Live Pivot / GroupBy Table Generator ─────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PivotAgg {
    Sum,
    Avg,
    Count,
    Min,
    Max,
}

impl PivotAgg {
    pub fn parse(raw: &str) -> ZCraftResult<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "sum" => Ok(Self::Sum),
            "avg" | "average" | "mean" => Ok(Self::Avg),
            "count" => Ok(Self::Count),
            "min" => Ok(Self::Min),
            "max" => Ok(Self::Max),
            other => Err(ZCraftError::invalid_arg(
                format!("unsupported pivot aggregation `{other}`"),
                "Use one of: `sum`, `avg`, `count`, `min`, `max`.",
            )),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sum => "Sum",
            Self::Avg => "Average",
            Self::Count => "Count",
            Self::Min => "Min",
            Self::Max => "Max",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxPivotRequest {
    /// Source worksheet name (defaults to first sheet)
    #[serde(default)]
    pub source_sheet: Option<String>,
    /// Target pivot worksheet name (defaults to `"Pivot"`)
    #[serde(default)]
    pub target_sheet: Option<String>,
    /// Column name or letter to group rows by (e.g. `"Region"` or `"A"`)
    pub row_field: String,
    /// Optional column name or letter to cross-tab across columns (e.g. `"Quarter"`)
    #[serde(default)]
    pub col_field: Option<String>,
    /// Column name or letter containing numeric/counted values (e.g. `"Revenue"`)
    pub value_field: String,
    /// Aggregation function: `sum` | `avg` | `count` | `min` | `max` (default: `sum`)
    #[serde(default = "default_sum")]
    pub agg: String,
    /// When true (default), emits live `=SUMIFS` / `=COUNTIFS` / `=AVERAGEIFS` / `=MAXIFS` / `=MINIFS`
    /// and `=SUM` total formulas linked dynamically to `source_sheet`!
    #[serde(default = "default_true")]
    pub live_formulas: bool,
}

fn default_sum() -> String {
    "sum".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XlsxPivotReceipt {
    pub bytes: usize,
    pub source_sheet: String,
    pub target_sheet: String,
    pub row_groups: usize,
    pub col_groups: usize,
    pub aggregation: String,
    pub live_formulas: bool,
    pub grand_total: f64,
    pub untouched_parts_preserved: usize,
    pub formula_report: FormulaCheckReport,
}

/// Builds a GroupBy Pivot / Cross-Tab worksheet inside an `.xlsx` workbook with optional live
/// cross-sheet Excel formulas (`SUMIFS`/`COUNTIFS`/`AVERAGEIFS`/`MAXIFS`/`MINIFS` + `SUM` totals),
/// pre-evaluates every formula cache, and preserves all untouched workbook parts byte-for-byte!
pub fn pivot_xlsx_bytes(
    source_bytes: &[u8],
    req: &XlsxPivotRequest,
) -> ZCraftResult<(Vec<u8>, XlsxPivotReceipt)> {
    let mut archive = OoxmlArchive::from_bytes(source_bytes)?;
    let total_parts = archive.entry_names().len();
    let mut wb = parse_xlsx_from_archive(&archive)?;
    if wb.sheets.is_empty() {
        return Err(ZCraftError::format(
            "workbook contains 0 worksheets",
            "Provide a valid `.xlsx` workbook.",
        ));
    }

    let agg = PivotAgg::parse(&req.agg)?;
    let src_idx = resolve_sheet_idx(&wb, req.source_sheet.as_deref())?;
    let source_sheet_name = wb.sheets[src_idx].name.clone();
    let (row_count, col_count) = wb.sheets[src_idx].dimensions();
    if row_count < 2 || col_count == 0 {
        return Err(ZCraftError::invalid_arg(
            format!("source sheet `{source_sheet_name}` needs a header row and at least 1 data row"),
            "Ensure row 1 contains headers and rows 2+ contain data.",
        ));
    }

    let header_names: Vec<String> = (0..col_count)
        .map(|c| {
            wb.sheets[src_idx]
                .cells
                .get(&CellCoord::new(0, c))
                .map(|cell| cell.value.display_string())
                .unwrap_or_default()
        })
        .collect();

    let row_col_idx = resolve_col_index(&req.row_field, &header_names, usize::from(col_count))?;
    let val_col_idx = resolve_col_index(&req.value_field, &header_names, usize::from(col_count))?;
    let col_col_idx = match req
        .col_field
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        Some(cf) => Some(resolve_col_index(cf, &header_names, usize::from(col_count))?),
        None => None,
    };

    // Collect distinct sorted row & column keys + bucketed numeric/count values
    let mut row_keys_set: BTreeSet<String> = BTreeSet::new();
    let mut col_keys_set: BTreeSet<String> = BTreeSet::new();
    let mut buckets: BTreeMap<(String, String), Vec<f64>> = BTreeMap::new();

    for r in 1..row_count {
        let r_key = wb.sheets[src_idx]
            .cells
            .get(&CellCoord::new(r, row_col_idx as u16))
            .map(|c| c.value.display_string().trim().to_string())
            .unwrap_or_default();
        if r_key.is_empty() {
            continue;
        }
        let c_key = match col_col_idx {
            Some(ci) => wb.sheets[src_idx]
                .cells
                .get(&CellCoord::new(r, ci as u16))
                .map(|c| c.value.display_string().trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "(Blank)".to_string()),
            None => String::new(),
        };
        row_keys_set.insert(r_key.clone());
        if col_col_idx.is_some() {
            col_keys_set.insert(c_key.clone());
        }

        let val_cell = wb.sheets[src_idx]
            .cells
            .get(&CellCoord::new(r, val_col_idx as u16));
        let entry = buckets.entry((r_key, c_key)).or_default();
        match agg {
            PivotAgg::Count => {
                if val_cell.is_some_and(|c| !c.value.is_empty()) {
                    entry.push(1.0);
                }
            }
            _ => {
                if let Some(n) = val_cell.and_then(|c| c.value.as_f64()) {
                    entry.push(n);
                }
            }
        }
    }

    let row_keys: Vec<String> = row_keys_set.into_iter().collect();
    let col_keys: Vec<String> = match col_col_idx.is_some() {
        true => col_keys_set.into_iter().collect(),
        false => vec![format!("{} of {}", agg.label(), req.value_field)],
    };

    if row_keys.is_empty() {
        return Err(ZCraftError::invalid_arg(
            format!("no non-empty groups found in column `{}`", req.row_field),
            "Verify `row_field` points to a populated grouping column.",
        ));
    }

    let quoted_src = quote_sheet_name(&source_sheet_name);
    let last_src_row = row_count; // 1-based inclusive
    let src_row_range = format!(
        "{quoted_src}!${}2:${}{last_src_row}",
        col_letters(row_col_idx as u16),
        col_letters(row_col_idx as u16)
    );
    let src_val_range = format!(
        "{quoted_src}!${}2:${}{last_src_row}",
        col_letters(val_col_idx as u16),
        col_letters(val_col_idx as u16)
    );
    let src_col_range = col_col_idx.map(|ci| {
        format!(
            "{quoted_src}!${}2:${}{last_src_row}",
            col_letters(ci as u16),
            col_letters(ci as u16)
        )
    });

    let mut cells: BTreeMap<CellCoord, CellData> = BTreeMap::new();
    let has_cross_tab = col_col_idx.is_some();

    // Only apply ZCraft's styled `cellXfs` indices (1/2/9) when the target workbook's `styles.xml`
    // actually defines >= 10 `xf` entries (avoids Excel repair dialogs on third-party workbooks!).
    let has_zcraft_styles = wb.style_formats.len() >= 10;
    let pick_style = |idx: u32| -> Option<u32> { has_zcraft_styles.then_some(idx) };
    let summary_fn = match agg {
        PivotAgg::Avg => "AVERAGE",
        PivotAgg::Min => "MIN",
        PivotAgg::Max => "MAX",
        PivotAgg::Sum | PivotAgg::Count => "SUM",
    };

    // Row 0: Pivot headers
    cells.insert(
        CellCoord::new(0, 0),
        CellData {
            value: CellValue::Text(
                header_names
                    .get(row_col_idx)
                    .cloned()
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| req.row_field.clone()),
            ),
            formula: None,
            style_idx: pick_style(1),
        },
    );
    for (ci, ck) in col_keys.iter().enumerate() {
        cells.insert(
            CellCoord::new(0, (ci + 1) as u16),
            CellData {
                value: CellValue::Text(ck.clone()),
                formula: None,
                style_idx: pick_style(1),
            },
        );
    }
    let total_col_idx: Option<u16> = has_cross_tab.then_some((col_keys.len() + 1) as u16);
    if let Some(tci) = total_col_idx {
        cells.insert(
            CellCoord::new(0, tci),
            CellData {
                value: CellValue::Text("Total".to_string()),
                formula: None,
                style_idx: pick_style(1),
            },
        );
    }

    // Data rows (1..=row_keys.len())
    let mut grand_total_acc = 0.0_f64;
    for (r_offset, rk) in row_keys.iter().enumerate() {
        let r = (r_offset + 1) as u32;
        let zebra = r_offset % 2 == 1;
        cells.insert(
            CellCoord::new(r, 0),
            CellData {
                value: CellValue::Text(rk.clone()),
                formula: None,
                style_idx: pick_style(if zebra { 2 } else { 0 }),
            },
        );

        for (c_offset, ck) in col_keys.iter().enumerate() {
            let c = (c_offset + 1) as u16;
            let bucket_key = match has_cross_tab {
                true => (rk.clone(), ck.clone()),
                false => (rk.clone(), String::new()),
            };
            let vals = buckets.get(&bucket_key).map(Vec::as_slice).unwrap_or(&[]);
            let computed = aggregate_slice(vals, agg);
            grand_total_acc += computed;

            let formula = if req.live_formulas {
                let row_ref = format!("$A{}", r + 1);
                let col_hdr_ref = format!("{}$1", col_letters(c));
                Some(build_pivot_cell_formula(
                    agg,
                    &src_val_range,
                    &src_row_range,
                    &row_ref,
                    src_col_range.as_deref(),
                    &col_hdr_ref,
                ))
            } else {
                None
            };

            cells.insert(
                CellCoord::new(r, c),
                CellData {
                    value: CellValue::Number(computed),
                    formula,
                    style_idx: pick_style(if zebra { 2 } else { 0 }),
                },
            );
        }

        if let Some(tci) = total_col_idx {
            let first_c = format_a1(r, 1);
            let last_c = format_a1(r, col_keys.len() as u16);
            cells.insert(
                CellCoord::new(r, tci),
                CellData {
                    value: CellValue::Empty,
                    formula: Some(format!("{summary_fn}({first_c}:{last_c})")),
                    style_idx: pick_style(9),
                },
            );
        }
    }

    // Grand Total bottom row
    let total_r = (row_keys.len() + 1) as u32;
    cells.insert(
        CellCoord::new(total_r, 0),
        CellData {
            value: CellValue::Text("Grand Total".to_string()),
            formula: None,
            style_idx: pick_style(1),
        },
    );
    let last_val_col = total_col_idx.unwrap_or(col_keys.len() as u16);
    for c in 1..=last_val_col {
        let top = format_a1(1, c);
        let bot = format_a1(row_keys.len() as u32, c);
        cells.insert(
            CellCoord::new(total_r, c),
            CellData {
                value: CellValue::Empty,
                formula: Some(format!("{summary_fn}({top}:{bot})")),
                style_idx: pick_style(9),
            },
        );
    }

    // Write/replace target pivot worksheet
    let raw_target = req
        .target_sheet
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Pivot");

    let (target_idx, target_sheet_name, added_indices) = if let Some(existing) = wb
        .sheets
        .iter()
        .position(|s| s.name.eq_ignore_ascii_case(raw_target))
    {
        let name = wb.sheets[existing].name.clone();
        wb.sheets[existing].cells = cells;
        wb.sheets[existing].frozen_rows = 1;
        (existing, name, Vec::new())
    } else {
        let clean = sanitize_sheet_name(raw_target, wb.sheets.len() + 1);
        let new_idx = wb.sheets.len();
        let next_num = find_next_worksheet_file_num(&archive, &wb);
        let xml_path = format!("xl/worksheets/sheet{next_num}.xml");
        wb.sheets.push(SheetGrid {
            name: clean.clone(),
            xml_path,
            cells,
            frozen_rows: 1,
            merged_cells: 0,
        });
        (new_idx, clean, vec![new_idx])
    };

    let formula_report = evaluate_workbook_formulas(&mut wb, true);
    let grand_total = wb.sheets[target_idx]
        .cells
        .get(&CellCoord::new(total_r, last_val_col))
        .and_then(|c| c.value.as_f64())
        .unwrap_or(grand_total_acc);

    let mut parts_written = 0usize;
    let target_grid = &wb.sheets[target_idx];
    if archive.contains(&target_grid.xml_path) {
        let orig = archive.read_entry_utf8(&target_grid.xml_path)?;
        let patched = replace_sheet_data_preserving_chrome(&orig, target_grid);
        archive.write_entry(&target_grid.xml_path, patched.as_bytes())?;
    } else {
        let fresh = render_worksheet_xml(target_grid, true, &[], &[], false);
        archive.write_entry(&target_grid.xml_path, fresh.as_bytes())?;
    }
    parts_written += 1;

    if !added_indices.is_empty() {
        register_added_sheets(&mut archive, &wb, &added_indices)?;
        parts_written += 3;
    }

    let bytes = archive.to_bytes()?;
    let byte_len = bytes.len();
    Ok((
        bytes,
        XlsxPivotReceipt {
            bytes: byte_len,
            source_sheet: source_sheet_name,
            target_sheet: target_sheet_name,
            row_groups: row_keys.len(),
            col_groups: if has_cross_tab { col_keys.len() } else { 1 },
            aggregation: agg.label().to_ascii_lowercase(),
            live_formulas: req.live_formulas,
            grand_total,
            untouched_parts_preserved: total_parts.saturating_sub(parts_written),
            formula_report,
        },
    ))
}

fn build_pivot_cell_formula(
    agg: PivotAgg,
    val_range: &str,
    row_range: &str,
    row_ref: &str,
    col_range: Option<&str>,
    col_ref: &str,
) -> String {
    match (agg, col_range) {
        (PivotAgg::Count, Some(cr)) => {
            format!("COUNTIFS({row_range},{row_ref},{cr},{col_ref})")
        }
        (PivotAgg::Count, None) => format!("COUNTIF({row_range},{row_ref})"),
        (PivotAgg::Sum, Some(cr)) => {
            format!("SUMIFS({val_range},{row_range},{row_ref},{cr},{col_ref})")
        }
        (PivotAgg::Sum, None) => format!("SUMIF({row_range},{row_ref},{val_range})"),
        (PivotAgg::Avg, Some(cr)) => {
            format!("IFERROR(AVERAGEIFS({val_range},{row_range},{row_ref},{cr},{col_ref}),0)")
        }
        (PivotAgg::Avg, None) => {
            format!("IFERROR(AVERAGEIF({row_range},{row_ref},{val_range}),0)")
        }
        (PivotAgg::Max, Some(cr)) => {
            format!("MAXIFS({val_range},{row_range},{row_ref},{cr},{col_ref})")
        }
        (PivotAgg::Max, None) => format!("MAXIFS({val_range},{row_range},{row_ref})"),
        (PivotAgg::Min, Some(cr)) => {
            format!("MINIFS({val_range},{row_range},{row_ref},{cr},{col_ref})")
        }
        (PivotAgg::Min, None) => format!("MINIFS({val_range},{row_range},{row_ref})"),
    }
}

fn aggregate_slice(vals: &[f64], agg: PivotAgg) -> f64 {
    if vals.is_empty() {
        return 0.0;
    }
    match agg {
        PivotAgg::Sum => vals.iter().sum(),
        PivotAgg::Count => vals.len() as f64,
        PivotAgg::Avg => vals.iter().sum::<f64>() / (vals.len() as f64),
        PivotAgg::Min => vals.iter().copied().fold(f64::INFINITY, f64::min),
        PivotAgg::Max => vals.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    }
}

// ── Shared Helpers ───────────────────────────────────────────────────────────

fn resolve_sheet_idx(wb: &WorkbookModel, name: Option<&str>) -> ZCraftResult<usize> {
    match name.map(str::trim).filter(|s| !s.is_empty()) {
        Some(n) => wb
            .sheets
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(n))
            .ok_or_else(|| {
                ZCraftError::invalid_arg(
                    format!("worksheet `{n}` not found"),
                    format!("Available sheets: {}", wb.sheet_names().join(", ")),
                )
            }),
        None => Ok(0),
    }
}

fn resolve_col_index(
    spec: &str,
    headers: &[String],
    col_count: usize,
) -> ZCraftResult<usize> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "empty column selector",
            "Specify a header name (e.g. `Region`) or Excel column letter (e.g. `A`).",
        ));
    }
    // 1. Exact or case-insensitive header match
    if let Some(idx) = headers
        .iter()
        .position(|h| h.trim().eq_ignore_ascii_case(trimmed))
    {
        return Ok(idx);
    }
    // 2. Excel column letters (`A`..`ZZ`)
    if trimmed.len() <= 3 && trimmed.bytes().all(|b| b.is_ascii_alphabetic()) {
        let mut col_num: usize = 0;
        for b in trimmed.bytes() {
            col_num = col_num * 26 + usize::from(b.to_ascii_uppercase() - b'A') + 1;
        }
        let idx = col_num.saturating_sub(1);
        if idx < col_count {
            return Ok(idx);
        }
    }
    // 3. Zero-based numeric column index
    if let Ok(idx) = trimmed.parse::<usize>()
        && idx < col_count
    {
        return Ok(idx);
    }
    Err(ZCraftError::invalid_arg(
        format!("column `{trimmed}` not found"),
        format!("Available columns: {}", headers.join(", ")),
    ))
}

fn eval_filter_predicate(cell: &CellValue, op: XlsxFilterOp, rhs: &CellValue) -> bool {
    match op {
        XlsxFilterOp::NotEmpty => !cell.is_empty(),
        XlsxFilterOp::IsEmpty => cell.is_empty(),
        XlsxFilterOp::Contains => cell
            .display_string()
            .to_ascii_lowercase()
            .contains(&rhs.display_string().to_ascii_lowercase()),
        XlsxFilterOp::StartsWith => cell
            .display_string()
            .to_ascii_lowercase()
            .starts_with(&rhs.display_string().to_ascii_lowercase()),
        XlsxFilterOp::EndsWith => cell
            .display_string()
            .to_ascii_lowercase()
            .ends_with(&rhs.display_string().to_ascii_lowercase()),
        XlsxFilterOp::Eq => compare_sort_values(cell, rhs) == Ordering::Equal,
        XlsxFilterOp::Ne => compare_sort_values(cell, rhs) != Ordering::Equal,
        XlsxFilterOp::Gt => compare_sort_values(cell, rhs) == Ordering::Greater,
        XlsxFilterOp::Gte => compare_sort_values(cell, rhs) != Ordering::Less,
        XlsxFilterOp::Lt => compare_sort_values(cell, rhs) == Ordering::Less,
        XlsxFilterOp::Lte => compare_sort_values(cell, rhs) != Ordering::Greater,
    }
}

fn compare_sort_values(a: &CellValue, b: &CellValue) -> Ordering {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => {
            if (x - y).abs() <= 1e-11 {
                Ordering::Equal
            } else {
                x.total_cmp(&y)
            }
        }
        _ => a
            .display_string()
            .trim()
            .to_ascii_lowercase()
            .cmp(&b.display_string().trim().to_ascii_lowercase()),
    }
}

fn col_letters(col: u16) -> String {
    let a1 = format_a1(0, col);
    a1.trim_end_matches(|c: char| c.is_ascii_digit()).to_string()
}

fn quote_sheet_name(name: &str) -> String {
    let needs_quotes = name.bytes().any(|b| !(b.is_ascii_alphanumeric() || b == b'_'));
    match needs_quotes {
        true => format!("'{}'", name.replace('\'', "''")),
        false => name.to_string(),
    }
}
