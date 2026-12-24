//! Pure-Rust Columnar `DataFrame` IR & Zero-Regex Multi-Format I/O
//! (RFC-4180 CSV/TSV byte state machine, JSON/NDJSON flattener, Excel `.xlsx` via `zenko-zcraft`,
//! Markdown pipe tables, and read-only SQLite 3 loader/exporter).

use crate::constants::{
    DataFormat, JSON_ROW_ARRAY_KEYS, MAX_DATA_COLS, MAX_DATA_FILE_BYTES, MAX_DATA_ROWS,
    MAX_JSON_FLATTEN_DEPTH, NULL_SENTINELS,
};
use crate::error::{ZDataError, ZDataResult};
use rusqlite::{Connection, OpenFlags, types::ValueRef};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use zenko_zcraft::{CellCoord, CellValue, SheetSpec, XlsxCreateSpec, build_xlsx_bytes, parse_xlsx_workbook};

/// Inferred logical column data type.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataType {
    #[default]
    Null,
    Bool,
    Int,
    Float,
    Date,
    Timestamp,
    Text,
}

impl DataType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool => "bool",
            Self::Int => "int",
            Self::Float => "float",
            Self::Date => "date",
            Self::Timestamp => "timestamp",
            Self::Text => "text",
        }
    }

    pub const fn is_numeric(self) -> bool {
        matches!(self, Self::Int | Self::Float)
    }

    pub const fn sqlite_affinity(self) -> &'static str {
        match self {
            Self::Bool | Self::Int => "INTEGER",
            Self::Float => "REAL",
            Self::Null | Self::Date | Self::Timestamp | Self::Text => "TEXT",
        }
    }
}

/// Typed cell value stored inside a columnar `Column`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Scalar {
    #[default]
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
}

impl Scalar {
    pub fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Int(v) => Some(*v as f64),
            Self::Float(v) if v.is_finite() => Some(*v),
            Self::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            Self::Text(s) => parse_clean_f64(s),
            Self::Null | Self::Float(_) => None,
        }
    }

    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(v) => Some(*v),
            Self::Float(v) if v.is_finite() && (v - v.round()).abs() < 1e-9 => Some(v.round() as i64),
            Self::Bool(b) => Some(i64::from(*b)),
            Self::Text(s) => s.trim().parse::<i64>().ok(),
            Self::Null | Self::Float(_) => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            Self::Int(v) => Some(*v != 0),
            Self::Text(s) => parse_bool_str(s),
            Self::Null | Self::Float(_) => None,
        }
    }

    pub fn to_display_string(&self) -> String {
        match self {
            Self::Null => String::new(),
            Self::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            Self::Int(v) => v.to_string(),
            Self::Float(v) => format_clean_f64(*v),
            Self::Text(s) => s.clone(),
        }
    }

    pub fn as_str_cow(&self) -> Cow<'_, str> {
        match self {
            Self::Text(s) => Cow::Borrowed(s.as_str()),
            other => Cow::Owned(other.to_display_string()),
        }
    }

    pub fn to_json_value(&self) -> Value {
        match self {
            Self::Null => Value::Null,
            Self::Bool(b) => Value::Bool(*b),
            Self::Int(v) => json!(*v),
            Self::Float(v) if v.is_finite() => json!(*v),
            Self::Float(_) => Value::Null,
            Self::Text(s) => Value::String(s.clone()),
        }
    }

    pub fn from_json_value(v: &Value) -> Self {
        match v {
            Value::Null => Self::Null,
            Value::Bool(b) => Self::Bool(*b),
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Self::Int(i)
                } else if let Some(f) = n.as_f64().filter(|x| x.is_finite()) {
                    Self::Float(f)
                } else {
                    Self::Null
                }
            }
            Value::String(s) => {
                if is_null_sentinel(s) {
                    Self::Null
                } else {
                    Self::Text(s.clone())
                }
            }
            other => Self::Text(other.to_string()),
        }
    }

    /// Deterministic total ordering (`Null` sorts last, numerics compare numerically, strings lexically).
    pub fn cmp_total(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Null, Self::Null) => Ordering::Equal,
            (Self::Null, _) => Ordering::Greater,
            (_, Self::Null) => Ordering::Less,
            (Self::Int(a), Self::Int(b)) => a.cmp(b),
            (Self::Int(a), Self::Float(b)) => (*a as f64).total_cmp(b),
            (Self::Float(a), Self::Int(b)) => a.total_cmp(&(*b as f64)),
            (Self::Float(a), Self::Float(b)) => a.total_cmp(b),
            (Self::Bool(a), Self::Bool(b)) => a.cmp(b),
            _ => self.to_display_string().cmp(&other.to_display_string()),
        }
    }

    /// Canonical string key suitable for HashMap/BTreeMap grouping & deduplication.
    pub fn group_key(&self) -> String {
        match self {
            Self::Null => "\0NULL".to_string(),
            Self::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            Self::Int(v) => v.to_string(),
            Self::Float(v) => format_clean_f64(*v),
            Self::Text(s) => s.clone(),
        }
    }
}

/// Single typed column inside a `DataFrame`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    pub dtype: DataType,
    pub values: Vec<Scalar>,
}

/// Pure-Rust columnar tabular dataset with strict memory/dimension invariants.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DataFrame {
    pub name: String,
    pub columns: Vec<Column>,
    pub nrows: usize,
}

impl DataFrame {
    pub fn new(name: impl Into<String>, columns: Vec<Column>) -> ZDataResult<Self> {
        if columns.len() > MAX_DATA_COLS {
            return Err(ZDataError::limit(format!(
                "dataset has {} columns (max {MAX_DATA_COLS})",
                columns.len()
            )));
        }
        let nrows = columns.first().map_or(0, |c| c.values.len());
        if nrows > MAX_DATA_ROWS {
            return Err(ZDataError::limit(format!(
                "dataset has {nrows} rows (max {MAX_DATA_ROWS})"
            )));
        }
        for col in &columns {
            if col.values.len() != nrows {
                return Err(ZDataError::format(format!(
                    "column `{}` length {} does not match row count {nrows}",
                    col.name,
                    col.values.len()
                )));
            }
        }
        Ok(Self {
            name: name.into(),
            columns,
            nrows,
        })
    }

    pub fn ncols(&self) -> usize {
        self.columns.len()
    }

    pub fn column_names(&self) -> Vec<String> {
        self.columns.iter().map(|c| c.name.clone()).collect()
    }

    pub fn column_index(&self, name: &str) -> Option<usize> {
        self.columns
            .iter()
            .position(|c| c.name == name)
            .or_else(|| {
                self.columns
                    .iter()
                    .position(|c| c.name.eq_ignore_ascii_case(name))
            })
    }

    pub fn column(&self, name: &str) -> ZDataResult<&Column> {
        let idx = self
            .column_index(name)
            .ok_or_else(|| ZDataError::column_not_found(name, &self.column_names()))?;
        Ok(&self.columns[idx])
    }

    pub fn column_mut(&mut self, name: &str) -> ZDataResult<&mut Column> {
        let idx = self
            .column_index(name)
            .ok_or_else(|| ZDataError::column_not_found(name, &self.column_names()))?;
        Ok(&mut self.columns[idx])
    }

    /// Re-infers `dtype` for every column from its current values.
    pub fn reinfer_types(&mut self) {
        for col in &mut self.columns {
            col.dtype = infer_column_dtype(&col.values);
        }
    }

    /// Loads a dataset from a local file path, auto-dispatching by extension.
    pub fn from_file(path: &Path, sheet_or_table: Option<&str>) -> ZDataResult<Self> {
        let meta = std::fs::metadata(path)?;
        if meta.len() > MAX_DATA_FILE_BYTES {
            return Err(ZDataError::limit(format!(
                "file `{}` is {} bytes (exceeds {MAX_DATA_FILE_BYTES}-byte limit)",
                path.display(),
                meta.len()
            )));
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("dataset")
            .to_string();
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("csv");
        let fmt = DataFormat::from_str_or_ext(ext).ok_or_else(|| {
            ZDataError::invalid_arg(
                format!("unsupported dataset extension `.{ext}`"),
                "Supported formats: `.csv`, `.tsv`, `.json`, `.jsonl`, `.xlsx`, `.md`, `.sqlite`/`.db`.",
            )
        })?;

        match fmt {
            DataFormat::Sqlite => Self::from_sqlite_file(path, sheet_or_table, MAX_DATA_ROWS),
            DataFormat::Csv => {
                let bytes = std::fs::read(path)?;
                Self::from_csv_bytes(&bytes, &stem, None, true)
            }
            DataFormat::Tsv => {
                let bytes = std::fs::read(path)?;
                Self::from_csv_bytes(&bytes, &stem, Some(b'\t'), true)
            }
            DataFormat::Json | DataFormat::Jsonl => {
                let bytes = std::fs::read(path)?;
                Self::from_json_bytes(&bytes, &stem)
            }
            DataFormat::Xlsx => {
                let bytes = std::fs::read(path)?;
                Self::from_xlsx_bytes(&bytes, &stem, sheet_or_table)
            }
            DataFormat::Markdown => {
                let bytes = std::fs::read(path)?;
                Self::from_markdown_bytes(&bytes, &stem)
            }
        }
    }

    /// Pure-Rust RFC-4180 zero-regex byte-state-machine CSV/TSV parser with auto delimiter inference.
    pub fn from_csv_bytes(
        raw: &[u8],
        name: &str,
        delimiter_override: Option<u8>,
        has_header: bool,
    ) -> ZDataResult<Self> {
        let data = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(raw);
        let text = String::from_utf8_lossy(data);
        if text.trim().is_empty() {
            return Err(ZDataError::format("CSV/TSV input is empty"));
        }

        let delim = delimiter_override.unwrap_or_else(|| detect_csv_delimiter(text.as_bytes()));
        let rows = parse_delimited_rfc4180(text.as_bytes(), delim)?;
        if rows.is_empty() {
            return Err(ZDataError::format("CSV/TSV contains 0 rows"));
        }

        let max_cols = rows.iter().map(Vec::len).max().unwrap_or(0);
        if max_cols == 0 {
            return Err(ZDataError::format("CSV/TSV contains 0 columns"));
        }
        if max_cols > MAX_DATA_COLS {
            return Err(ZDataError::limit(format!(
                "CSV/TSV has {max_cols} columns (max {MAX_DATA_COLS})"
            )));
        }

        let (raw_headers, data_rows): (Vec<String>, &[Vec<String>]) = if has_header {
            (rows[0].clone(), &rows[1..])
        } else {
            (
                (0..max_cols).map(|i| format!("col_{}", i + 1)).collect(),
                &rows[..],
            )
        };
        if data_rows.len() > MAX_DATA_ROWS {
            return Err(ZDataError::limit(format!(
                "CSV/TSV has {} data rows (max {MAX_DATA_ROWS})",
                data_rows.len()
            )));
        }

        let headers = normalize_column_headers(&raw_headers, max_cols);
        let mut raw_cols: Vec<Vec<String>> = vec![Vec::with_capacity(data_rows.len()); max_cols];
        for r in data_rows {
            for c_idx in 0..max_cols {
                let cell = r.get(c_idx).map(String::as_str).unwrap_or("");
                raw_cols[c_idx].push(cell.to_string());
            }
        }

        let mut columns = Vec::with_capacity(max_cols);
        for (col_name, col_strs) in headers.into_iter().zip(raw_cols.into_iter()) {
            let (dtype, values) = infer_and_parse_string_column(&col_strs);
            columns.push(Column {
                name: col_name,
                dtype,
                values,
            });
        }

        Self::new(name, columns)
    }

    /// Parses JSON arrays of objects, common wrapper objects (`{"data": [...]}`), or NDJSON/JSONL,
    /// recursively dot-flattening nested JSON objects cleanly.
    pub fn from_json_bytes(raw: &[u8], name: &str) -> ZDataResult<Self> {
        let data = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(raw);
        let text = String::from_utf8_lossy(data);
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(ZDataError::format("JSON/JSONL input is empty"));
        }

        let objects: Vec<Map<String, Value>> = if let Ok(val) = serde_json::from_str::<Value>(trimmed)
        {
            extract_json_object_rows(val)?
        } else {
            // Try NDJSON / JSONL line-by-line
            let mut out = Vec::new();
            for (line_no, line) in trimmed.lines().enumerate() {
                let lt = line.trim();
                if lt.is_empty() {
                    continue;
                }
                let v: Value = serde_json::from_str(lt).map_err(|e| {
                    ZDataError::format(format!("invalid JSON/JSONL at line {}: {e}", line_no + 1))
                })?;
                match v {
                    Value::Object(m) => out.push(m),
                    other => {
                        let mut m = Map::new();
                        m.insert("value".into(), other);
                        out.push(m);
                    }
                }
                if out.len() > MAX_DATA_ROWS {
                    return Err(ZDataError::limit(format!(
                        "JSONL exceeds max {MAX_DATA_ROWS} rows"
                    )));
                }
            }
            out
        };

        if objects.is_empty() {
            return Err(ZDataError::format("JSON/JSONL contains 0 row objects"));
        }
        if objects.len() > MAX_DATA_ROWS {
            return Err(ZDataError::limit(format!(
                "JSON contains {} rows (max {MAX_DATA_ROWS})",
                objects.len()
            )));
        }

        // Flatten nested objects preserving deterministic key discovery order
        let mut flattened_rows: Vec<BTreeMap<String, Value>> = Vec::with_capacity(objects.len());
        let mut col_order: Vec<String> = Vec::new();
        let mut seen_cols: HashSet<String> = HashSet::new();

        for obj in objects {
            let mut flat = BTreeMap::new();
            flatten_json_map("", &obj, 0, &mut flat);
            for k in flat.keys() {
                if seen_cols.insert(k.clone()) {
                    col_order.push(k.clone());
                }
            }
            if col_order.len() > MAX_DATA_COLS {
                return Err(ZDataError::limit(format!(
                    "flattened JSON exceeds max {MAX_DATA_COLS} columns"
                )));
            }
            flattened_rows.push(flat);
        }

        let nrows = flattened_rows.len();
        let mut columns = Vec::with_capacity(col_order.len());
        for col_name in col_order {
            let mut vals = Vec::with_capacity(nrows);
            for row in &flattened_rows {
                let sc = row
                    .get(&col_name)
                    .map(Scalar::from_json_value)
                    .unwrap_or(Scalar::Null);
                vals.push(sc);
            }
            let (dtype, coerced) = coerce_scalar_column(vals);
            columns.push(Column {
                name: col_name,
                dtype,
                values: coerced,
            });
        }

        Self::new(name, columns)
    }

    /// Reads an `.xlsx` worksheet cleanly via `zenko-zcraft`'s pure-Rust OOXML parser.
    pub fn from_xlsx_bytes(
        bytes: &[u8],
        name: &str,
        sheet_name: Option<&str>,
    ) -> ZDataResult<Self> {
        let wb = parse_xlsx_workbook(bytes)
            .map_err(|e| ZDataError::format(format!("XLSX parse error: {e}")))?;
        let sheet = match sheet_name {
            Some(target) => wb
                .sheets
                .iter()
                .find(|s| s.name.eq_ignore_ascii_case(target))
                .ok_or_else(|| {
                    let avail: Vec<&str> = wb.sheets.iter().map(|s| s.name.as_str()).collect();
                    ZDataError::invalid_arg(
                        format!("worksheet `{target}` not found"),
                        format!("Available sheets: {}", avail.join(", ")),
                    )
                })?,
            None => wb
                .sheets
                .first()
                .ok_or_else(|| ZDataError::format("XLSX workbook contains 0 sheets"))?,
        };

        let (rows, cols) = sheet.dimensions();
        if rows == 0 || cols == 0 {
            return Err(ZDataError::format(format!(
                "worksheet `{}` is empty",
                sheet.name
            )));
        }
        let ncols = usize::from(cols);
        let nrows_total = rows as usize;
        if ncols > MAX_DATA_COLS {
            return Err(ZDataError::limit(format!(
                "worksheet `{}` has {ncols} columns (max {MAX_DATA_COLS})",
                sheet.name
            )));
        }
        if nrows_total.saturating_sub(1) > MAX_DATA_ROWS {
            return Err(ZDataError::limit(format!(
                "worksheet `{}` has {} data rows (max {MAX_DATA_ROWS})",
                sheet.name,
                nrows_total - 1
            )));
        }

        let mut raw_headers = Vec::with_capacity(ncols);
        for c in 0..cols {
            let h = sheet
                .cells
                .get(&CellCoord::new(0, c))
                .map(|cd| cd.value.display_string())
                .unwrap_or_default();
            raw_headers.push(h);
        }
        let headers = normalize_column_headers(&raw_headers, ncols);

        let data_row_count = nrows_total.saturating_sub(1);
        let mut columns = Vec::with_capacity(ncols);
        for (c_idx, col_name) in headers.into_iter().enumerate() {
            let c_u16 = c_idx as u16;
            let mut vals = Vec::with_capacity(data_row_count);
            for r in 1..rows {
                let sc = match sheet.cells.get(&CellCoord::new(r, c_u16)).map(|cd| &cd.value) {
                    None | Some(CellValue::Empty) => Scalar::Null,
                    Some(CellValue::Bool(b)) => Scalar::Bool(*b),
                    Some(CellValue::Number(n)) if n.is_finite() => {
                        if (*n - n.round()).abs() < 1e-9 && n.abs() < 9e15 {
                            Scalar::Int(n.round() as i64)
                        } else {
                            Scalar::Float(*n)
                        }
                    }
                    Some(CellValue::Number(_)) => Scalar::Null,
                    Some(CellValue::Text(s)) if is_null_sentinel(s) => Scalar::Null,
                    Some(CellValue::Text(s)) => Scalar::Text(s.clone()),
                    Some(CellValue::Error(e)) => Scalar::Text(e.clone()),
                };
                vals.push(sc);
            }
            let (dtype, coerced) = coerce_scalar_column(vals);
            columns.push(Column {
                name: col_name,
                dtype,
                values: coerced,
            });
        }

        Self::new(name, columns)
    }

    /// Parses the first GitHub-Flavored Markdown pipe table cleanly (zero regex).
    pub fn from_markdown_bytes(raw: &[u8], name: &str) -> ZDataResult<Self> {
        let text = String::from_utf8_lossy(raw);
        let lines: Vec<&str> = text.lines().collect();
        let mut header_idx = None;
        for i in 0..lines.len().saturating_sub(1) {
            if lines[i].contains('|') && is_md_separator_line(lines[i + 1]) {
                header_idx = Some(i);
                break;
            }
        }
        let start = header_idx.ok_or_else(|| {
            ZDataError::format("no Markdown pipe table found in input")
        })?;

        let raw_headers = split_md_row(lines[start]);
        let ncols = raw_headers.len();
        if ncols == 0 || ncols > MAX_DATA_COLS {
            return Err(ZDataError::format("Markdown table has invalid column count"));
        }
        let headers = normalize_column_headers(&raw_headers, ncols);

        let mut raw_cols: Vec<Vec<String>> = vec![Vec::new(); ncols];
        for &line in &lines[(start + 2)..] {
            let trimmed = line.trim();
            if trimmed.is_empty() || !trimmed.contains('|') {
                break;
            }
            let cells = split_md_row(trimmed);
            for c in 0..ncols {
                raw_cols[c].push(cells.get(c).cloned().unwrap_or_default());
            }
            if raw_cols[0].len() > MAX_DATA_ROWS {
                return Err(ZDataError::limit(format!(
                    "Markdown table exceeds max {MAX_DATA_ROWS} rows"
                )));
            }
        }

        let mut columns = Vec::with_capacity(ncols);
        for (col_name, col_strs) in headers.into_iter().zip(raw_cols.into_iter()) {
            let (dtype, values) = infer_and_parse_string_column(&col_strs);
            columns.push(Column {
                name: col_name,
                dtype,
                values,
            });
        }
        Self::new(name, columns)
    }

    /// Lists worksheet names inside an `.xlsx` workbook via `zenko-zcraft`.
    pub fn list_xlsx_sheets(path: &Path) -> ZDataResult<Vec<String>> {
        let meta = std::fs::metadata(path)?;
        if meta.len() > MAX_DATA_FILE_BYTES {
            return Err(ZDataError::limit(format!(
                "file `{}` is {} bytes (exceeds {MAX_DATA_FILE_BYTES}-byte limit)",
                path.display(),
                meta.len()
            )));
        }
        let bytes = std::fs::read(path)?;
        let wb = parse_xlsx_workbook(&bytes)
            .map_err(|e| ZDataError::format(format!("XLSX parse error: {e}")))?;
        Ok(wb.sheets.into_iter().map(|s| s.name).collect())
    }

    /// Lists user tables inside an existing SQLite database (strict read-only).
    pub fn list_sqlite_tables(path: &Path) -> ZDataResult<Vec<String>> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| ZDataError::sql(format!("cannot open SQLite `{}`: {e}", path.display())))?;
        let mut stmt = conn
            .prepare("SELECT name FROM sqlite_master WHERE type IN ('table', 'view') AND name NOT LIKE 'sqlite_%' ORDER BY name")
            .map_err(|e| ZDataError::sql(format!("failed to list SQLite tables: {e}")))?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|e| ZDataError::sql(format!("SQLite table scan error: {e}")))?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| ZDataError::sql(e.to_string()))?);
        }
        Ok(out)
    }

    /// Loads a table from an existing SQLite database in strict read-only mode.
    pub fn from_sqlite_file(
        path: &Path,
        table_name: Option<&str>,
        max_rows: usize,
    ) -> ZDataResult<Self> {
        let tables = Self::list_sqlite_tables(path)?;
        let target = match table_name {
            Some(t) => tables
                .iter()
                .find(|existing| existing.eq_ignore_ascii_case(t))
                .cloned()
                .ok_or_else(|| {
                    ZDataError::invalid_arg(
                        format!("SQLite table `{t}` not found"),
                        format!("Available tables: {}", tables.join(", ")),
                    )
                })?,
            None => tables
                .first()
                .cloned()
                .ok_or_else(|| ZDataError::format("SQLite database contains 0 user tables"))?,
        };

        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| ZDataError::sql(format!("cannot open SQLite `{}`: {e}", path.display())))?;
        let safe_ident = quote_sqlite_ident(&target);
        let cap = max_rows.min(MAX_DATA_ROWS);
        let sql = format!("SELECT * FROM {safe_ident} LIMIT {cap}");
        Self::from_sqlite_query(&conn, &sql, &target, cap)
    }

    /// Executes a prepared SQLite SELECT statement and materializes its rows into a typed `DataFrame`.
    pub fn from_sqlite_query(
        conn: &Connection,
        sql: &str,
        name: &str,
        max_rows: usize,
    ) -> ZDataResult<Self> {
        let mut stmt = conn
            .prepare(sql)
            .map_err(|e| ZDataError::sql(format!("SQL prepare failed: {e}")))?;
        let raw_cols: Vec<String> = stmt.column_names().into_iter().map(ToOwned::to_owned).collect();
        let ncols = raw_cols.len();
        if ncols == 0 {
            return Self::new(name, Vec::new());
        }
        if ncols > MAX_DATA_COLS {
            return Err(ZDataError::limit(format!(
                "SQL result has {ncols} columns (max {MAX_DATA_COLS})"
            )));
        }
        let headers = normalize_column_headers(&raw_cols, ncols);
        let mut col_vals: Vec<Vec<Scalar>> = vec![Vec::new(); ncols];

        let mut rows = stmt
            .query([])
            .map_err(|e| ZDataError::sql(format!("SQL execution failed: {e}")))?;
        let mut count = 0usize;
        while let Some(row) = rows
            .next()
            .map_err(|e| ZDataError::sql(format!("SQL row fetch error: {e}")))?
        {
            if count >= max_rows {
                break;
            }
            for (c_idx, col_vec) in col_vals.iter_mut().enumerate() {
                let sc = match row.get_ref(c_idx) {
                    Ok(ValueRef::Null) | Err(_) => Scalar::Null,
                    Ok(ValueRef::Integer(i)) => Scalar::Int(i),
                    Ok(ValueRef::Real(f)) if f.is_finite() => Scalar::Float(f),
                    Ok(ValueRef::Real(_)) => Scalar::Null,
                    Ok(ValueRef::Text(b)) => Scalar::Text(String::from_utf8_lossy(b).into_owned()),
                    Ok(ValueRef::Blob(b)) => Scalar::Text(format!("<blob {} bytes>", b.len())),
                };
                col_vec.push(sc);
            }
            count += 1;
        }

        let mut columns = Vec::with_capacity(ncols);
        for (col_name, vals) in headers.into_iter().zip(col_vals.into_iter()) {
            let dtype = infer_column_dtype(&vals);
            columns.push(Column {
                name: col_name,
                dtype,
                values: vals,
            });
        }
        Self::new(name, columns)
    }

    // ── Exporters ────────────────────────────────────────────────────────────

    pub fn to_csv_string(&self, delimiter: u8) -> String {
        let sep = delimiter as char;
        let mut out = String::with_capacity(self.nrows.saturating_mul(self.ncols() * 12).max(256));
        for (ci, col) in self.columns.iter().enumerate() {
            if ci > 0 {
                out.push(sep);
            }
            write_csv_field(&mut out, &col.name, sep);
        }
        out.push('\n');
        for r in 0..self.nrows {
            for (ci, col) in self.columns.iter().enumerate() {
                if ci > 0 {
                    out.push(sep);
                }
                let s = col.values[r].to_display_string();
                write_csv_field(&mut out, &s, sep);
            }
            out.push('\n');
        }
        out
    }

    pub fn to_json_rows(&self, max_rows: Option<usize>) -> Vec<Value> {
        let limit = max_rows.map_or(self.nrows, |m| m.min(self.nrows));
        let mut out = Vec::with_capacity(limit);
        for r in 0..limit {
            let mut obj = Map::with_capacity(self.ncols());
            for col in &self.columns {
                obj.insert(col.name.clone(), col.values[r].to_json_value());
            }
            out.push(Value::Object(obj));
        }
        out
    }

    pub fn to_json_string(&self, pretty: bool) -> ZDataResult<String> {
        let rows = self.to_json_rows(None);
        if pretty {
            serde_json::to_string_pretty(&rows)
        } else {
            serde_json::to_string(&rows)
        }
        .map_err(|e| ZDataError::format(format!("JSON export failed: {e}")))
    }

    pub fn to_jsonl_string(&self) -> ZDataResult<String> {
        let mut out = String::new();
        for row in self.to_json_rows(None) {
            let line = serde_json::to_string(&row)
                .map_err(|e| ZDataError::format(format!("JSONL export failed: {e}")))?;
            out.push_str(&line);
            out.push('\n');
        }
        Ok(out)
    }

    pub fn to_markdown_table(&self, max_rows: usize) -> String {
        if self.columns.is_empty() {
            return "_Empty dataset (0 columns)._".to_string();
        }
        let mut out = String::new();
        out.push('|');
        for col in &self.columns {
            out.push(' ');
            out.push_str(&col.name.replace('|', "\\|"));
            out.push_str(" |");
        }
        out.push('\n');
        out.push('|');
        for col in &self.columns {
            if col.dtype.is_numeric() {
                out.push_str(" ---: |");
            } else {
                out.push_str(" --- |");
            }
        }
        out.push('\n');
        let take = self.nrows.min(max_rows);
        for r in 0..take {
            out.push('|');
            for col in &self.columns {
                let txt = col.values[r]
                    .to_display_string()
                    .replace('|', "\\|")
                    .replace('\n', " ");
                out.push(' ');
                out.push_str(&txt);
                out.push_str(" |");
            }
            out.push('\n');
        }
        if self.nrows > take {
            out.push_str(&format!("\n_Showing {take} of {} rows._\n", self.nrows));
        }
        out
    }

    pub fn to_xlsx_bytes(
        &self,
        title: Option<&str>,
        theme: Option<&str>,
    ) -> ZDataResult<Vec<u8>> {
        let headers = self.column_names();
        let col_formats: Vec<String> = self
            .columns
            .iter()
            .map(|c| match c.dtype {
                DataType::Int => "integer".to_string(),
                _ => "general".to_string(),
            })
            .collect();
        let mut rows = Vec::with_capacity(self.nrows);
        for r in 0..self.nrows {
            let mut row = Vec::with_capacity(self.ncols());
            for col in &self.columns {
                row.push(col.values[r].to_json_value());
            }
            rows.push(row);
        }
        let sheet_title = sanitize_sheet_name(&self.name);
        let spec = XlsxCreateSpec {
            title: title.map(ToOwned::to_owned).or_else(|| Some(self.name.clone())),
            theme: theme.map(ToOwned::to_owned),
            sheets: vec![SheetSpec {
                name: sheet_title,
                headers,
                rows,
                freeze_header: true,
                auto_filter: true,
                column_formats: col_formats,
                ..Default::default()
            }],
            ..Default::default()
        };
        let (bytes, _) = build_xlsx_bytes(&spec)
            .map_err(|e| ZDataError::format(format!("XLSX export failed: {e}")))?;
        Ok(bytes)
    }

    /// Exports this `DataFrame` to any supported `DataFormat` as bytes.
    pub fn export_bytes(
        &self,
        format: DataFormat,
        theme: Option<&str>,
    ) -> ZDataResult<Vec<u8>> {
        match format {
            DataFormat::Csv => Ok(self.to_csv_string(b',').into_bytes()),
            DataFormat::Tsv => Ok(self.to_csv_string(b'\t').into_bytes()),
            DataFormat::Json => Ok(self.to_json_string(true)?.into_bytes()),
            DataFormat::Jsonl => Ok(self.to_jsonl_string()?.into_bytes()),
            DataFormat::Markdown => Ok(self.to_markdown_table(self.nrows).into_bytes()),
            DataFormat::Xlsx => self.to_xlsx_bytes(None, theme),
            DataFormat::Sqlite => self.to_sqlite_bytes(),
        }
    }

    pub fn to_sqlite_bytes(&self) -> ZDataResult<Vec<u8>> {
        let unique = format!(
            "zenko_zdata_export_{}_{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        );
        let tmp = std::env::temp_dir().join(unique);
        let res = (|| -> ZDataResult<Vec<u8>> {
            let conn = Connection::open(&tmp)
                .map_err(|e| ZDataError::sql(format!("SQLite create failed: {e}")))?;
            crate::sql::load_dataframe_into_sqlite(&conn, &self.name, self)?;
            drop(conn);
            Ok(std::fs::read(&tmp)?)
        })();
        let _ = std::fs::remove_file(&tmp);
        res
    }

    /// Compact structured preview payload for LLM responses.
    pub fn preview_payload(&self, max_rows: usize) -> Value {
        let schema: Vec<Value> = self
            .columns
            .iter()
            .map(|c| json!({ "name": c.name, "dtype": c.dtype.as_str() }))
            .collect();
        json!({
            "name": self.name,
            "rows": self.nrows,
            "cols": self.ncols(),
            "schema": schema,
            "sample_rows": self.to_json_rows(Some(max_rows)),
            "truncated": self.nrows > max_rows,
        })
    }
}

// ── Deterministic Parsing, Type Inference & Formatting Helpers ───────────────

pub fn quote_sqlite_ident(raw: &str) -> String {
    let escaped = raw.replace('"', "\"\"");
    format!("\"{escaped}\"")
}

pub fn sanitize_table_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len().max(4));
    for (idx, ch) in raw.chars().enumerate() {
        let valid = ch.is_ascii_alphanumeric() || ch == '_';
        if idx == 0 && ch.is_ascii_digit() {
            out.push('t');
            out.push('_');
        }
        out.push(if valid { ch.to_ascii_lowercase() } else { '_' });
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "data".to_string()
    } else {
        trimmed.to_string()
    }
}

fn sanitize_sheet_name(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| match c {
            '\\' | '/' | '?' | '*' | '[' | ']' | ':' => '_',
            _ => c,
        })
        .take(31)
        .collect();
    if clean.trim().is_empty() {
        "Data".to_string()
    } else {
        clean
    }
}

pub fn is_null_sentinel(raw: &str) -> bool {
    let t = raw.trim();
    if t.is_empty() {
        return true;
    }
    NULL_SENTINELS.iter().any(|&s| t.eq_ignore_ascii_case(s))
}

pub fn parse_bool_str(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "y" => Some(true),
        "false" | "no" | "n" => Some(false),
        _ => None,
    }
}

/// Parses clean numeric strings (optional leading `$`, commas in thousands like `1,234.56`, optional `%`).
pub fn parse_clean_f64(raw: &str) -> Option<f64> {
    let t = raw.trim();
    if t.is_empty() {
        return None;
    }
    if let Ok(v) = t.parse::<f64>()
        && v.is_finite()
    {
        return Some(v);
    }
    // Try stripping currency sign / thousands commas cleanly without regex
    let mut cleaned = String::with_capacity(t.len());
    let mut has_digit = false;
    let stripped = t.strip_prefix('$').unwrap_or(t);
    for ch in stripped.chars() {
        match ch {
            ',' => {}
            '0'..='9' => {
                has_digit = true;
                cleaned.push(ch);
            }
            '.' | '-' | '+' | 'e' | 'E' => cleaned.push(ch),
            _ => return None,
        }
    }
    if !has_digit {
        return None;
    }
    cleaned.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub fn format_clean_f64(v: f64) -> String {
    if !v.is_finite() {
        return String::new();
    }
    if (v - v.round()).abs() < 1e-11 && v.abs() < 1e15 {
        format!("{}", v.round() as i64)
    } else {
        let s = format!("{v:.6}");
        let trimmed = s.trim_end_matches('0').trim_end_matches('.');
        if trimmed == "-0" || trimmed.is_empty() {
            "0".to_string()
        } else {
            trimmed.to_string()
        }
    }
}

/// Checks ISO-8601 date (`YYYY-MM-DD`) via deterministic byte checks (zero regex).
pub fn is_iso_date(raw: &str) -> bool {
    let b = raw.trim().as_bytes();
    if b.len() != 10 {
        return false;
    }
    b[0..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit)
        && matches!(
            (&raw.trim()[5..7]).parse::<u8>(),
            Ok(1..=12)
        )
        && matches!(
            (&raw.trim()[8..10]).parse::<u8>(),
            Ok(1..=31)
        )
}

/// Checks ISO-8601 timestamp (`YYYY-MM-DD[T ]HH:MM...`) via deterministic byte checks.
pub fn is_iso_timestamp(raw: &str) -> bool {
    let s = raw.trim();
    if s.len() < 16 || !s.is_ascii() {
        return false;
    }
    let b = s.as_bytes();
    is_iso_date(&s[..10])
        && (b[10] == b'T' || b[10] == b' ')
        && b[11].is_ascii_digit()
        && b[12].is_ascii_digit()
        && b[13] == b':'
        && b[14].is_ascii_digit()
        && b[15].is_ascii_digit()
}

fn infer_and_parse_string_column(raw: &[String]) -> (DataType, Vec<Scalar>) {
    let mut non_null = 0usize;
    let mut all_bool = true;
    let mut all_int = true;
    let mut all_float = true;
    let mut all_date = true;
    let mut all_ts = true;

    for s in raw {
        if is_null_sentinel(s) {
            continue;
        }
        non_null += 1;
        let t = s.trim();
        if all_bool && parse_bool_str(t).is_none() {
            all_bool = false;
        }
        if all_int && t.parse::<i64>().is_err() {
            all_int = false;
        }
        if all_float && parse_clean_f64(t).is_none() {
            all_float = false;
        }
        if all_date && !is_iso_date(t) {
            all_date = false;
        }
        if all_ts && !is_iso_timestamp(t) {
            all_ts = false;
        }
    }

    if non_null == 0 {
        return (DataType::Null, vec![Scalar::Null; raw.len()]);
    }
    if all_bool {
        let vals = raw
            .iter()
            .map(|s| {
                if is_null_sentinel(s) {
                    Scalar::Null
                } else {
                    Scalar::Bool(parse_bool_str(s).unwrap_or(false))
                }
            })
            .collect();
        return (DataType::Bool, vals);
    }
    if all_int {
        let vals = raw
            .iter()
            .map(|s| {
                if is_null_sentinel(s) {
                    Scalar::Null
                } else {
                    s.trim().parse::<i64>().map_or(Scalar::Null, Scalar::Int)
                }
            })
            .collect();
        return (DataType::Int, vals);
    }
    if all_float {
        let vals = raw
            .iter()
            .map(|s| {
                if is_null_sentinel(s) {
                    Scalar::Null
                } else {
                    parse_clean_f64(s).map_or(Scalar::Null, Scalar::Float)
                }
            })
            .collect();
        return (DataType::Float, vals);
    }
    let dtype = if all_date {
        DataType::Date
    } else if all_ts {
        DataType::Timestamp
    } else {
        DataType::Text
    };
    let vals = raw
        .iter()
        .map(|s| {
            if is_null_sentinel(s) {
                Scalar::Null
            } else {
                Scalar::Text(s.trim().to_string())
            }
        })
        .collect();
    (dtype, vals)
}

fn coerce_scalar_column(vals: Vec<Scalar>) -> (DataType, Vec<Scalar>) {
    let dtype = infer_column_dtype(&vals);
    if dtype == DataType::Float {
        let out = vals
            .into_iter()
            .map(|v| match v {
                Scalar::Int(i) => Scalar::Float(i as f64),
                other => other,
            })
            .collect();
        return (DataType::Float, out);
    }
    (dtype, vals)
}

pub fn infer_column_dtype(vals: &[Scalar]) -> DataType {
    let mut has_bool = false;
    let mut has_int = false;
    let mut has_float = false;
    let mut has_text = false;
    let mut all_date = true;
    let mut all_ts = true;

    for v in vals {
        match v {
            Scalar::Null => {}
            Scalar::Bool(_) => has_bool = true,
            Scalar::Int(_) => has_int = true,
            Scalar::Float(_) => has_float = true,
            Scalar::Text(s) => {
                has_text = true;
                if all_date && !is_iso_date(s) {
                    all_date = false;
                }
                if all_ts && !is_iso_timestamp(s) {
                    all_ts = false;
                }
            }
        }
    }

    if !has_bool && !has_int && !has_float && !has_text {
        return DataType::Null;
    }
    if has_text {
        if !has_bool && !has_int && !has_float {
            if all_date {
                return DataType::Date;
            }
            if all_ts {
                return DataType::Timestamp;
            }
        }
        return DataType::Text;
    }
    if has_float {
        return DataType::Float;
    }
    if has_int {
        return if has_bool { DataType::Text } else { DataType::Int };
    }
    DataType::Bool
}

fn normalize_column_headers(raw: &[String], ncols: usize) -> Vec<String> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::with_capacity(ncols);
    for i in 0..ncols {
        let base = raw
            .get(i)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| format!("col_{}", i + 1));
        let mut candidate = base.clone();
        let mut suffix = 2usize;
        while !seen.insert(candidate.to_ascii_lowercase()) {
            candidate = format!("{base}_{suffix}");
            suffix += 1;
        }
        out.push(candidate);
    }
    out
}

fn detect_csv_delimiter(bytes: &[u8]) -> u8 {
    let candidates: &[u8] = &[b',', b'\t', b';', b'|'];
    let mut sample_lines: Vec<&[u8]> = Vec::new();
    let mut start = 0usize;
    let mut in_quotes = false;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'"' {
            in_quotes = !in_quotes;
        } else if b == b'\n' && !in_quotes {
            let line = &bytes[start..i];
            if !line.is_empty() {
                sample_lines.push(line);
                if sample_lines.len() >= 16 {
                    break;
                }
            }
            start = i + 1;
        }
    }
    if sample_lines.is_empty() && !bytes.is_empty() {
        sample_lines.push(bytes);
    }

    let mut best_delim = b',';
    let mut best_score = 0i64;
    for &delim in candidates {
        let mut counts = Vec::with_capacity(sample_lines.len());
        for line in &sample_lines {
            let mut in_q = false;
            let mut cnt = 0usize;
            for &b in *line {
                if b == b'"' {
                    in_q = !in_q;
                } else if b == delim && !in_q {
                    cnt += 1;
                }
            }
            counts.push(cnt);
        }
        let first = counts.first().copied().unwrap_or(0);
        if first == 0 {
            continue;
        }
        let consistent = counts.iter().filter(|&&c| c == first).count() as i64;
        let score = consistent * 100 + first as i64;
        if score > best_score {
            best_score = score;
            best_delim = delim;
        }
    }
    best_delim
}

#[derive(Clone, Copy)]
enum CsvState {
    FieldStart,
    Unquoted,
    Quoted,
    QuoteInQuoted,
}

fn parse_delimited_rfc4180(bytes: &[u8], delim: u8) -> ZDataResult<Vec<Vec<String>>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field: Vec<u8> = Vec::new();
    let mut state = CsvState::FieldStart;

    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        match state {
            CsvState::FieldStart => {
                if b == b'"' {
                    state = CsvState::Quoted;
                } else if b == delim {
                    row.push(String::new());
                } else if b == b'\r' {
                    if bytes.get(i + 1) == Some(&b'\n') {
                        i += 1;
                    }
                    if !row.is_empty() {
                        row.push(String::new());
                        rows.push(std::mem::take(&mut row));
                    }
                } else if b == b'\n' {
                    if !row.is_empty() {
                        row.push(String::new());
                        rows.push(std::mem::take(&mut row));
                    }
                } else {
                    field.push(b);
                    state = CsvState::Unquoted;
                }
            }
            CsvState::Unquoted => {
                if b == delim {
                    row.push(String::from_utf8_lossy(&field).into_owned());
                    field.clear();
                    state = CsvState::FieldStart;
                } else if b == b'\r' || b == b'\n' {
                    if b == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                        i += 1;
                    }
                    row.push(String::from_utf8_lossy(&field).into_owned());
                    field.clear();
                    rows.push(std::mem::take(&mut row));
                    state = CsvState::FieldStart;
                } else {
                    field.push(b);
                }
            }
            CsvState::Quoted => {
                if b == b'"' {
                    state = CsvState::QuoteInQuoted;
                } else {
                    field.push(b);
                }
            }
            CsvState::QuoteInQuoted => {
                if b == b'"' {
                    field.push(b'"');
                    state = CsvState::Quoted;
                } else if b == delim {
                    row.push(String::from_utf8_lossy(&field).into_owned());
                    field.clear();
                    state = CsvState::FieldStart;
                } else if b == b'\r' || b == b'\n' {
                    if b == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                        i += 1;
                    }
                    row.push(String::from_utf8_lossy(&field).into_owned());
                    field.clear();
                    rows.push(std::mem::take(&mut row));
                    state = CsvState::FieldStart;
                } else {
                    field.push(b);
                    state = CsvState::Unquoted;
                }
            }
        }
        if rows.len() > MAX_DATA_ROWS + 1 {
            return Err(ZDataError::limit(format!(
                "CSV/TSV exceeds max {MAX_DATA_ROWS} rows"
            )));
        }
        i += 1;
    }

    if !field.is_empty() || !row.is_empty() {
        row.push(String::from_utf8_lossy(&field).into_owned());
        rows.push(row);
    }
    Ok(rows)
}

fn write_csv_field(out: &mut String, field: &str, sep: char) {
    let needs_quote = field.contains(sep)
        || field.contains('"')
        || field.contains('\n')
        || field.contains('\r');
    if !needs_quote {
        out.push_str(field);
        return;
    }
    out.push('"');
    for ch in field.chars() {
        if ch == '"' {
            out.push('"');
        }
        out.push(ch);
    }
    out.push('"');
}

fn extract_json_object_rows(val: Value) -> ZDataResult<Vec<Map<String, Value>>> {
    match val {
        Value::Array(arr) => Ok(arr
            .into_iter()
            .map(|item| match item {
                Value::Object(m) => m,
                other => {
                    let mut m = Map::new();
                    m.insert("value".into(), other);
                    m
                }
            })
            .collect()),
        Value::Object(mut obj) => {
            for &key in JSON_ROW_ARRAY_KEYS {
                if let Some(Value::Array(arr)) = obj.remove(key) {
                    return extract_json_object_rows(Value::Array(arr));
                }
            }
            Ok(vec![obj])
        }
        _ => Err(ZDataError::format(
            "JSON root must be an array of objects or an object containing a row array",
        )),
    }
}

fn flatten_json_map(
    prefix: &str,
    map: &Map<String, Value>,
    depth: usize,
    out: &mut BTreeMap<String, Value>,
) {
    for (k, v) in map {
        let key = if prefix.is_empty() {
            k.clone()
        } else {
            format!("{prefix}.{k}")
        };
        if let Value::Object(nested) = v
            && depth < MAX_JSON_FLATTEN_DEPTH
            && !nested.is_empty()
        {
            flatten_json_map(&key, nested, depth + 1, out);
        } else {
            out.insert(key, v.clone());
        }
    }
}

fn is_md_separator_line(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.contains('-') || !trimmed.contains('|') {
        return false;
    }
    trimmed
        .chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_md_row(line: &str) -> Vec<String> {
    let t = line.trim().trim_start_matches('|').trim_end_matches('|');
    t.split('|').map(|cell| cell.trim().to_string()).collect()
}
