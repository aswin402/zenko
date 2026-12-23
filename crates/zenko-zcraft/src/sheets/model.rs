//! Spreadsheet coordinate algebra (`A1`, `$C$12`, `Sheet1!A1:D10`), typed cell model,
//! and pure-Rust RFC-4180 zero-regex CSV parser/writer.

use crate::error::{ZCraftError, ZCraftResult};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 0-based `(row, col)` spreadsheet coordinate (row 0 = Excel row 1, col 0 = column A).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct CellCoord {
    pub row: u32,
    pub col: u16,
}

impl CellCoord {
    pub const fn new(row: u32, col: u16) -> Self {
        Self { row, col }
    }

    pub fn to_a1(self) -> String {
        format_a1(self.row, self.col)
    }
}

/// Converts 0-based `(row, col)` -> Excel A1 coordinate (`(0, 0) -> "A1"`, `(1, 26) -> "AA2"`).
pub fn format_a1(row: u32, col: u16) -> String {
    let mut c = u32::from(col) + 1;
    let mut letters = Vec::new();
    while c > 0 {
        let rem = (c - 1) % 26;
        letters.push((b'A' + rem as u8) as char);
        c = (c - 1) / 26;
    }
    letters.reverse();
    let col_str: String = letters.into_iter().collect();
    format!("{col_str}{}", row + 1)
}

/// Parses an Excel A1 reference (stripping optional `$` absolute anchors) into 0-based `CellCoord`.
pub fn parse_a1(raw: &str) -> ZCraftResult<CellCoord> {
    let clean = raw.trim();
    let bytes = clean.as_bytes();
    let mut i = 0usize;
    if i < bytes.len() && bytes[i] == b'$' {
        i += 1;
    }
    let col_start = i;
    while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
        i += 1;
    }
    if i == col_start || (i - col_start) > 3 {
        return Err(ZCraftError::invalid_arg(
            format!("invalid cell reference `{clean}`"),
            "Use standard Excel A1 notation such as `A1`, `B12`, or `AA4`.",
        ));
    }
    let mut col_num: u32 = 0;
    for &b in &bytes[col_start..i] {
        let v = u32::from(b.to_ascii_uppercase() - b'A') + 1;
        col_num = col_num * 26 + v;
    }
    if i < bytes.len() && bytes[i] == b'$' {
        i += 1;
    }
    let row_str = &clean[i..];
    let row_1: u32 = row_str.parse().map_err(|_| {
        ZCraftError::invalid_arg(
            format!("invalid row number in cell reference `{clean}`"),
            "Use positive 1-based row numbers such as `A1` or `C25`.",
        )
    })?;
    if row_1 == 0 || col_num == 0 || col_num > 16_384 {
        return Err(ZCraftError::invalid_arg(
            format!("cell reference `{clean}` out of Excel bounds"),
            "Columns must be A..XFD and rows must be >= 1.",
        ));
    }
    Ok(CellCoord {
        row: row_1 - 1,
        col: (col_num - 1) as u16,
    })
}

/// Parses `Sheet1!B4` or `'Q1 Sales'!$C$10` or bare `B4` -> `(Option<sheet_name>, CellCoord)`.
pub fn parse_sheet_cell_ref(raw: &str) -> ZCraftResult<(Option<String>, CellCoord)> {
    let trimmed = raw.trim();
    if let Some((sheet_raw, cell_raw)) = trimmed.rsplit_once('!') {
        let sheet = sheet_raw
            .trim()
            .trim_matches('\'')
            .replace("''", "'");
        if sheet.is_empty() {
            return Err(ZCraftError::invalid_arg(
                format!("empty sheet name in `{trimmed}`"),
                "Specify `SheetName!A1` or bare `A1`.",
            ));
        }
        return Ok((Some(sheet), parse_a1(cell_raw)?));
    }
    Ok((None, parse_a1(trimmed)?))
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum CellValue {
    Empty,
    Number(f64),
    Text(String),
    Bool(bool),
    Error(String),
}

impl CellValue {
    pub fn display_string(&self) -> String {
        match self {
            Self::Empty => String::new(),
            Self::Number(n) => format_number_clean(*n),
            Self::Text(s) => s.clone(),
            Self::Bool(b) => match b {
                true => "TRUE".to_string(),
                false => "FALSE".to_string(),
            },
            Self::Error(e) => e.clone(),
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Number(n) => Some(*n),
            Self::Bool(b) => Some(match b {
                true => 1.0,
                false => 0.0,
            }),
            Self::Text(s) => s.trim().parse::<f64>().ok(),
            Self::Empty | Self::Error(_) => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Empty) || matches!(self, Self::Text(s) if s.is_empty())
    }
}

/// Serializes a finite IEEE-754 number for XML `<v>` persistence without losing sub-`1e-10` precision.
pub fn format_number_xml(n: f64) -> String {
    if !n.is_finite() {
        return "#NUM!".to_string();
    }
    if n == 0.0 {
        return "0".to_string();
    }
    format!("{n}")
}

pub fn format_number_clean(n: f64) -> String {
    if !n.is_finite() {
        return "#NUM!".to_string();
    }
    if (n - n.round()).abs() < 1e-11 && n.abs() < 1e15 {
        format!("{}", n.round() as i64)
    } else {
        // Trim floating-point noise like 0.30000000000000004 cleanly
        let s = format!("{n:.10}");
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        match trimmed {
            "-0" | "" => "0".to_string(),
            other => other.to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CellData {
    pub value: CellValue,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub formula: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style_idx: Option<u32>,
}

impl Default for CellValue {
    fn default() -> Self {
        Self::Empty
    }
}

impl CellData {
    pub fn from_input_str(raw: &str) -> Self {
        let trimmed = raw.trim();
        if let Some(expr) = trimmed.strip_prefix('=') {
            return Self {
                value: CellValue::Empty,
                formula: Some(expr.trim().to_string()),
                style_idx: None,
            };
        }
        if trimmed.is_empty() {
            return Self::default();
        }
        if trimmed.eq_ignore_ascii_case("true") {
            return Self {
                value: CellValue::Bool(true),
                formula: None,
                style_idx: None,
            };
        }
        if trimmed.eq_ignore_ascii_case("false") {
            return Self {
                value: CellValue::Bool(false),
                formula: None,
                style_idx: None,
            };
        }
        if let Ok(num) = trimmed.parse::<f64>()
            && num.is_finite()
        {
            return Self {
                value: CellValue::Number(num),
                formula: None,
                style_idx: None,
            };
        }
        Self {
            value: CellValue::Text(raw.to_string()),
            formula: None,
            style_idx: None,
        }
    }

    pub fn from_json_value(v: &serde_json::Value) -> Self {
        match v {
            serde_json::Value::Null => Self::default(),
            serde_json::Value::Bool(b) => Self {
                value: CellValue::Bool(*b),
                formula: None,
                style_idx: None,
            },
            serde_json::Value::Number(n) => Self {
                value: CellValue::Number(n.as_f64().unwrap_or(0.0)),
                formula: None,
                style_idx: None,
            },
            serde_json::Value::String(s) => Self::from_input_str(s),
            other => Self {
                value: CellValue::Text(other.to_string()),
                formula: None,
                style_idx: None,
            },
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SheetGrid {
    pub name: String,
    pub xml_path: String,
    pub cells: BTreeMap<CellCoord, CellData>,
    pub frozen_rows: u32,
    pub merged_cells: usize,
}

impl SheetGrid {
    pub fn dimensions(&self) -> (u32, u16) {
        let mut max_r = 0u32;
        let mut max_c = 0u16;
        let mut any = false;
        for coord in self.cells.keys() {
            any = true;
            max_r = max_r.max(coord.row);
            max_c = max_c.max(coord.col);
        }
        match any {
            true => (max_r + 1, max_c + 1),
            false => (0, 0),
        }
    }

    pub fn formula_count(&self) -> usize {
        self.cells.values().filter(|c| c.formula.is_some()).count()
    }

    pub fn to_dense_rows(&self) -> Vec<Vec<String>> {
        self.to_formatted_dense_rows(&[])
    }

    /// Renders dense grid cells applying resolved `xl/styles.xml` Excel number formats (`$#,##0.00`,
    /// `0.0%`, `yyyy-mm-dd`, `#,##0`) when present.
    pub fn to_formatted_dense_rows(&self, style_formats: &[String]) -> Vec<Vec<String>> {
        let (rows, cols) = self.dimensions();
        let mut out = vec![vec![String::new(); usize::from(cols)]; rows as usize];
        for (coord, cell) in &self.cells {
            if let Some(slot) = out
                .get_mut(coord.row as usize)
                .and_then(|r| r.get_mut(usize::from(coord.col)))
            {
                let fmt = cell
                    .style_idx
                    .and_then(|s| style_formats.get(s as usize))
                    .map(String::as_str);
                *slot = crate::sheets::numfmt::format_cell_value_with_numfmt(&cell.value, fmt);
            }
        }
        out
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkbookModel {
    pub sheets: Vec<SheetGrid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// Resolved Excel format codes indexed by `cell.style_idx` (from `xl/styles.xml`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub style_formats: Vec<String>,
}

impl WorkbookModel {
    pub fn sheet(&self, name: &str) -> Option<&SheetGrid> {
        self.sheets
            .iter()
            .find(|s| s.name.eq_ignore_ascii_case(name))
    }

    pub fn sheet_mut(&mut self, name: &str) -> Option<&mut SheetGrid> {
        self.sheets
            .iter_mut()
            .find(|s| s.name.eq_ignore_ascii_case(name))
    }

    pub fn sheet_names(&self) -> Vec<String> {
        self.sheets.iter().map(|s| s.name.clone()).collect()
    }
}

// ── Pure-Rust Zero-Regex RFC-4180 CSV Parser & Writer ────────────────────────

pub fn parse_csv(input: &str) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0usize;

    while i < chars.len() {
        let ch = chars[i];
        if in_quotes {
            if ch == '"' {
                if i + 1 < chars.len() && chars[i + 1] == '"' {
                    field.push('"');
                    i += 2;
                    continue;
                }
                in_quotes = false;
                i += 1;
            } else {
                field.push(ch);
                i += 1;
            }
        } else {
            match ch {
                '"' if field.is_empty() => {
                    in_quotes = true;
                    i += 1;
                }
                ',' => {
                    row.push(std::mem::take(&mut field));
                    i += 1;
                }
                '\r' => {
                    if i + 1 < chars.len() && chars[i + 1] == '\n' {
                        i += 2;
                    } else {
                        i += 1;
                    }
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                }
                '\n' => {
                    row.push(std::mem::take(&mut field));
                    rows.push(std::mem::take(&mut row));
                    i += 1;
                }
                other => {
                    field.push(other);
                    i += 1;
                }
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

pub fn write_csv(rows: &[Vec<String>]) -> String {
    let mut out = String::new();
    for row in rows {
        for (idx, cell) in row.iter().enumerate() {
            if idx > 0 {
                out.push(',');
            }
            let needs_quote = cell.contains([',', '"', '\n', '\r']);
            if needs_quote {
                out.push('"');
                for ch in cell.chars() {
                    if ch == '"' {
                        out.push_str("\"\"");
                    } else {
                        out.push(ch);
                    }
                }
                out.push('"');
            } else {
                out.push_str(cell);
            }
        }
        out.push('\n');
    }
    out
}
