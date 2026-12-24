//! Declarative Non-Destructive Cleaning / ETL Pipeline (`TransformOp`) & Dataset Diff Engine.

use crate::error::{ZDataError, ZDataResult};
use crate::frame::{Column, DataFrame, DataType, Scalar, format_clean_f64, parse_bool_str, parse_clean_f64};
use crate::pii::{PiiKind, RedactMode, redact_dataframe_pii};
use crate::profile::quantile_sorted;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterOperator {
    Eq,
    Ne,
    Gt,
    Gte,
    Lt,
    Lte,
    Contains,
    StartsWith,
    EndsWith,
    IsNull,
    NotNull,
    In,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FillStrategy {
    #[default]
    Value,
    Mean,
    Median,
    Mode,
    Ffill,
    Bfill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeriveOp {
    Add,
    Sub,
    Mul,
    Div,
    PctChange,
    Log,
    Abs,
    Round,
    Zscore,
    Minmax,
    Lower,
    Upper,
    Trim,
    Year,
    Month,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PivotAggOp {
    #[default]
    Sum,
    Mean,
    Count,
    Min,
    Max,
}

/// Typed declarative ETL operation executed sequentially by `apply_transforms`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TransformOp {
    Select {
        columns: Vec<String>,
    },
    Drop {
        columns: Vec<String>,
    },
    Rename {
        mapping: BTreeMap<String, String>,
    },
    Cast {
        column: String,
        dtype: DataType,
    },
    FillNull {
        column: String,
        #[serde(default)]
        strategy: FillStrategy,
        #[serde(default)]
        value: Option<Value>,
    },
    DropNulls {
        #[serde(default)]
        columns: Option<Vec<String>>,
    },
    Dedup {
        #[serde(default)]
        subset: Option<Vec<String>>,
        #[serde(default)]
        keep_last: bool,
    },
    Filter {
        column: String,
        operator: FilterOperator,
        #[serde(default)]
        value: Option<Value>,
    },
    Sort {
        by: Vec<String>,
        #[serde(default)]
        descending: bool,
    },
    Limit {
        count: usize,
        #[serde(default)]
        offset: usize,
    },
    Sample {
        count: usize,
        #[serde(default = "default_sample_seed")]
        seed: u64,
    },
    Derive {
        name: String,
        kind: DeriveOp,
        column: String,
        #[serde(default)]
        other_column: Option<String>,
        #[serde(default)]
        constant: Option<f64>,
        #[serde(default)]
        decimals: Option<u8>,
    },
    Pivot {
        index: String,
        columns: String,
        values: String,
        #[serde(default)]
        agg: PivotAggOp,
    },
    RedactPii {
        #[serde(default)]
        mode: RedactMode,
        #[serde(default)]
        columns: Option<Vec<String>>,
        #[serde(default)]
        kinds: Option<Vec<PiiKind>>,
    },
}

fn default_sample_seed() -> u64 {
    42
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransformReceipt {
    pub ops_applied: usize,
    pub rows_before: usize,
    pub rows_after: usize,
    pub cols_before: usize,
    pub cols_after: usize,
    pub notes: Vec<String>,
}

/// Applies an ordered pipeline of `TransformOp`s onto `df` non-destructively (returns new `DataFrame`).
pub fn apply_transforms(
    df: &DataFrame,
    ops: &[TransformOp],
) -> ZDataResult<(DataFrame, TransformReceipt)> {
    let rows_before = df.nrows;
    let cols_before = df.ncols();
    let mut cur = df.clone();
    let mut notes = Vec::new();

    for (idx, op) in ops.iter().enumerate() {
        match op {
            TransformOp::Select { columns } => {
                let mut picked = Vec::with_capacity(columns.len());
                for name in columns {
                    picked.push(cur.column(name)?.clone());
                }
                cur = DataFrame::new(cur.name.clone(), picked)?;
            }
            TransformOp::Drop { columns } => {
                let drop_set: HashSet<String> =
                    columns.iter().map(|c| c.to_ascii_lowercase()).collect();
                cur.columns
                    .retain(|c| !drop_set.contains(&c.name.to_ascii_lowercase()));
            }
            TransformOp::Rename { mapping } => {
                for (old, new_name) in mapping {
                    let col = cur.column_mut(old)?;
                    col.name = new_name.clone();
                }
            }
            TransformOp::Cast { column, dtype } => {
                let col = cur.column_mut(column)?;
                for v in &mut col.values {
                    if v.is_null() {
                        continue;
                    }
                    *v = match dtype {
                        DataType::Int => v.as_i64().map_or(Scalar::Null, Scalar::Int),
                        DataType::Float => v.as_f64().map_or(Scalar::Null, Scalar::Float),
                        DataType::Bool => v
                            .as_bool()
                            .or_else(|| parse_bool_str(&v.to_display_string()))
                            .map_or(Scalar::Null, Scalar::Bool),
                        DataType::Text | DataType::Date | DataType::Timestamp => {
                            Scalar::Text(v.to_display_string())
                        }
                        DataType::Null => Scalar::Null,
                    };
                }
                col.dtype = *dtype;
            }
            TransformOp::FillNull {
                column,
                strategy,
                value,
            } => {
                let col = cur.column_mut(column)?;
                let filled = apply_fill_null(col, *strategy, value.as_ref())?;
                notes.push(format!(
                    "op[{idx}] fill_null({column}): filled {filled} null cell(s)"
                ));
            }
            TransformOp::DropNulls { columns } => {
                let target_indices: Vec<usize> = match columns {
                    Some(names) if !names.is_empty() => {
                        let mut idxs = Vec::with_capacity(names.len());
                        for name in names {
                            let i = cur
                                .column_index(name)
                                .ok_or_else(|| ZDataError::column_not_found(name, &cur.column_names()))?;
                            idxs.push(i);
                        }
                        idxs
                    }
                    _ => (0..cur.ncols()).collect(),
                };
                let keep: Vec<usize> = (0..cur.nrows)
                    .filter(|&r| target_indices.iter().all(|&ci| !cur.columns[ci].values[r].is_null()))
                    .collect();
                let dropped = cur.nrows.saturating_sub(keep.len());
                cur = take_rows(&cur, &keep)?;
                notes.push(format!("op[{idx}] drop_nulls: dropped {dropped} row(s)"));
            }
            TransformOp::Dedup { subset, keep_last } => {
                let key_cols: Vec<usize> = match subset {
                    Some(names) if !names.is_empty() => {
                        let mut idxs = Vec::with_capacity(names.len());
                        for name in names {
                            let i = cur
                                .column_index(name)
                                .ok_or_else(|| ZDataError::column_not_found(name, &cur.column_names()))?;
                            idxs.push(i);
                        }
                        idxs
                    }
                    _ => (0..cur.ncols()).collect(),
                };
                let keep = dedup_row_indices(&cur, &key_cols, *keep_last);
                let removed = cur.nrows.saturating_sub(keep.len());
                cur = take_rows(&cur, &keep)?;
                notes.push(format!("op[{idx}] dedup: removed {removed} duplicate row(s)"));
            }
            TransformOp::Filter {
                column,
                operator,
                value,
            } => {
                let ci = cur
                    .column_index(column)
                    .ok_or_else(|| ZDataError::column_not_found(column, &cur.column_names()))?;
                let keep: Vec<usize> = (0..cur.nrows)
                    .filter(|&r| eval_filter(&cur.columns[ci].values[r], *operator, value.as_ref()))
                    .collect();
                cur = take_rows(&cur, &keep)?;
            }
            TransformOp::Sort { by, descending } => {
                let mut key_cols = Vec::with_capacity(by.len());
                for name in by {
                    let i = cur
                        .column_index(name)
                        .ok_or_else(|| ZDataError::column_not_found(name, &cur.column_names()))?;
                    key_cols.push(i);
                }
                let mut order: Vec<usize> = (0..cur.nrows).collect();
                order.sort_by(|&a, &b| {
                    for &ci in &key_cols {
                        let ord = cur.columns[ci].values[a].cmp_total(&cur.columns[ci].values[b]);
                        if ord != Ordering::Equal {
                            return if *descending { ord.reverse() } else { ord };
                        }
                    }
                    a.cmp(&b)
                });
                cur = take_rows(&cur, &order)?;
            }
            TransformOp::Limit { count, offset } => {
                let start = (*offset).min(cur.nrows);
                let end = start.saturating_add(*count).min(cur.nrows);
                let idxs: Vec<usize> = (start..end).collect();
                cur = take_rows(&cur, &idxs)?;
            }
            TransformOp::Sample { count, seed } => {
                let k = (*count).min(cur.nrows);
                let idxs = deterministic_sample_indices(cur.nrows, k, *seed);
                cur = take_rows(&cur, &idxs)?;
            }
            TransformOp::Derive {
                name,
                kind,
                column,
                other_column,
                constant,
                decimals,
            } => {
                let derived = compute_derived_column(
                    &cur,
                    name,
                    *kind,
                    column,
                    other_column.as_deref(),
                    *constant,
                    *decimals,
                )?;
                if let Some(existing_idx) = cur.column_index(name) {
                    cur.columns[existing_idx] = derived;
                } else {
                    cur.columns.push(derived);
                }
            }
            TransformOp::Pivot {
                index,
                columns,
                values,
                agg,
            } => {
                cur = pivot_dataframe(&cur, index, columns, values, *agg)?;
            }
            TransformOp::RedactPii {
                mode,
                columns,
                kinds,
            } => {
                let rcpt = redact_dataframe_pii(
                    &mut cur,
                    *mode,
                    columns.as_deref(),
                    kinds.as_deref(),
                );
                notes.push(format!(
                    "op[{idx}] redact_pii({:?}): redacted {} cell(s)",
                    rcpt.mode, rcpt.cells_redacted
                ));
            }
        }
    }

    cur.reinfer_types();
    let receipt = TransformReceipt {
        ops_applied: ops.len(),
        rows_before,
        rows_after: cur.nrows,
        cols_before,
        cols_after: cur.ncols(),
        notes,
    };
    Ok((cur, receipt))
}

fn take_rows(df: &DataFrame, indices: &[usize]) -> ZDataResult<DataFrame> {
    let mut new_cols = Vec::with_capacity(df.ncols());
    for col in &df.columns {
        let mut vals = Vec::with_capacity(indices.len());
        for &r in indices {
            vals.push(col.values[r].clone());
        }
        new_cols.push(Column {
            name: col.name.clone(),
            dtype: col.dtype,
            values: vals,
        });
    }
    DataFrame::new(df.name.clone(), new_cols)
}

fn apply_fill_null(
    col: &mut Column,
    strategy: FillStrategy,
    value: Option<&Value>,
) -> ZDataResult<usize> {
    let mut filled = 0usize;
    match strategy {
        FillStrategy::Ffill => {
            let mut last = Scalar::Null;
            for v in &mut col.values {
                if v.is_null() {
                    if !last.is_null() {
                        *v = last.clone();
                        filled += 1;
                    }
                } else {
                    last = v.clone();
                }
            }
        }
        FillStrategy::Bfill => {
            let mut next = Scalar::Null;
            for v in col.values.iter_mut().rev() {
                if v.is_null() {
                    if !next.is_null() {
                        *v = next.clone();
                        filled += 1;
                    }
                } else {
                    next = v.clone();
                }
            }
        }
        FillStrategy::Mean => {
            let nums: Vec<f64> = col.values.iter().filter_map(Scalar::as_f64).collect();
            if !nums.is_empty() {
                let mean = nums.iter().sum::<f64>() / (nums.len() as f64);
                let fill_val = Scalar::Float(mean);
                for v in &mut col.values {
                    if v.is_null() {
                        *v = fill_val.clone();
                        filled += 1;
                    }
                }
            }
        }
        FillStrategy::Median => {
            let mut nums: Vec<f64> = col.values.iter().filter_map(Scalar::as_f64).collect();
            if !nums.is_empty() {
                nums.sort_by(f64::total_cmp);
                let med = quantile_sorted(&nums, 0.5);
                let fill_val = Scalar::Float(med);
                for v in &mut col.values {
                    if v.is_null() {
                        *v = fill_val.clone();
                        filled += 1;
                    }
                }
            }
        }
        FillStrategy::Mode => {
            let mut counts: HashMap<String, (usize, Scalar)> = HashMap::new();
            for v in &col.values {
                if !v.is_null() {
                    let k = v.group_key();
                    counts
                        .entry(k)
                        .and_modify(|e| e.0 += 1)
                        .or_insert_with(|| (1, v.clone()));
                }
            }
            if let Some((_, (_, mode_val))) = counts.into_iter().max_by_key(|(_, (c, _))| *c) {
                for v in &mut col.values {
                    if v.is_null() {
                        *v = mode_val.clone();
                        filled += 1;
                    }
                }
            }
        }
        FillStrategy::Value => {
            let fill_val = value.map(Scalar::from_json_value).unwrap_or(Scalar::Int(0));
            for v in &mut col.values {
                if v.is_null() {
                    *v = fill_val.clone();
                    filled += 1;
                }
            }
        }
    }
    Ok(filled)
}

fn dedup_row_indices(df: &DataFrame, key_cols: &[usize], keep_last: bool) -> Vec<usize> {
    let mut seen: HashSet<String> = HashSet::with_capacity(df.nrows.min(4096));
    let mut keep = Vec::with_capacity(df.nrows);
    let mut key = String::new();

    let iter_order: Vec<usize> = if keep_last {
        (0..df.nrows).rev().collect()
    } else {
        (0..df.nrows).collect()
    };

    for r in iter_order {
        key.clear();
        for (i, &ci) in key_cols.iter().enumerate() {
            if i > 0 {
                key.push('\x1F');
            }
            key.push_str(&df.columns[ci].values[r].group_key());
        }
        if seen.insert(key.clone()) {
            keep.push(r);
        }
    }
    if keep_last {
        keep.reverse();
    }
    keep
}

fn eval_filter(cell: &Scalar, op: FilterOperator, rhs: Option<&Value>) -> bool {
    match op {
        FilterOperator::IsNull => cell.is_null(),
        FilterOperator::NotNull => !cell.is_null(),
        FilterOperator::In => {
            let Some(Value::Array(arr)) = rhs else {
                return false;
            };
            arr.iter()
                .map(Scalar::from_json_value)
                .any(|cand| cell.cmp_total(&cand) == Ordering::Equal)
        }
        FilterOperator::Contains | FilterOperator::StartsWith | FilterOperator::EndsWith => {
            if cell.is_null() {
                return false;
            }
            let needle = rhs
                .map(|v| match v {
                    Value::String(s) => s.to_ascii_lowercase(),
                    other => other.to_string().to_ascii_lowercase(),
                })
                .unwrap_or_default();
            let hay = cell.to_display_string().to_ascii_lowercase();
            match op {
                FilterOperator::Contains => hay.contains(&needle),
                FilterOperator::StartsWith => hay.starts_with(&needle),
                FilterOperator::EndsWith => hay.ends_with(&needle),
                _ => false,
            }
        }
        _ => {
            if cell.is_null() {
                return false;
            }
            let target = rhs.map(Scalar::from_json_value).unwrap_or(Scalar::Null);
            let ord = cell.cmp_total(&target);
            match op {
                FilterOperator::Eq => ord == Ordering::Equal,
                FilterOperator::Ne => ord != Ordering::Equal,
                FilterOperator::Gt => ord == Ordering::Greater,
                FilterOperator::Gte => ord != Ordering::Less,
                FilterOperator::Lt => ord == Ordering::Less,
                FilterOperator::Lte => ord != Ordering::Greater,
                _ => false,
            }
        }
    }
}

fn deterministic_sample_indices(n: usize, k: usize, seed: u64) -> Vec<usize> {
    if k >= n {
        return (0..n).collect();
    }
    // SplitMix64 Fisher-Yates partial shuffle (deterministic, zero external RNG crates)
    let mut pool: Vec<usize> = (0..n).collect();
    let mut state = seed ^ 0x9E37_79B9_7F4A_7C15;
    for i in 0..k {
        state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        let rnd = (z ^ (z >> 31)) as usize;
        let j = i + (rnd % (n - i));
        pool.swap(i, j);
    }
    pool.truncate(k);
    pool.sort_unstable();
    pool
}

fn compute_derived_column(
    df: &DataFrame,
    new_name: &str,
    kind: DeriveOp,
    column: &str,
    other_column: Option<&str>,
    constant: Option<f64>,
    decimals: Option<u8>,
) -> ZDataResult<Column> {
    let src = df.column(column)?;
    let other = match other_column {
        Some(o) => Some(df.column(o)?),
        None => None,
    };

    let mut out = Vec::with_capacity(df.nrows);
    match kind {
        DeriveOp::Add | DeriveOp::Sub | DeriveOp::Mul | DeriveOp::Div => {
            for r in 0..df.nrows {
                let a = src.values[r].as_f64();
                let b = match other {
                    Some(oc) => oc.values[r].as_f64(),
                    None => constant,
                };
                let sc = match (a, b) {
                    (Some(x), Some(y)) => match kind {
                        DeriveOp::Add => Scalar::Float(x + y),
                        DeriveOp::Sub => Scalar::Float(x - y),
                        DeriveOp::Mul => Scalar::Float(x * y),
                        DeriveOp::Div => {
                            if y.abs() > 1e-12 {
                                Scalar::Float(x / y)
                            } else {
                                Scalar::Null
                            }
                        }
                        _ => Scalar::Null,
                    },
                    _ => Scalar::Null,
                };
                out.push(sc);
            }
        }
        DeriveOp::PctChange => {
            let mut prev: Option<f64> = None;
            for r in 0..df.nrows {
                let cur_v = src.values[r].as_f64();
                let sc = match (prev, cur_v) {
                    (Some(p), Some(c)) if p.abs() > 1e-12 => Scalar::Float(((c - p) / p) * 100.0),
                    _ => Scalar::Null,
                };
                if cur_v.is_some() {
                    prev = cur_v;
                }
                out.push(sc);
            }
        }
        DeriveOp::Log => {
            for r in 0..df.nrows {
                let sc = src.values[r]
                    .as_f64()
                    .filter(|&x| x > 0.0)
                    .map_or(Scalar::Null, |x| Scalar::Float(x.ln()));
                out.push(sc);
            }
        }
        DeriveOp::Abs => {
            for r in 0..df.nrows {
                let sc = src.values[r]
                    .as_f64()
                    .map_or(Scalar::Null, |x| Scalar::Float(x.abs()));
                out.push(sc);
            }
        }
        DeriveOp::Round => {
            let factor = 10_f64.powi(i32::from(decimals.unwrap_or(2).min(8)));
            for r in 0..df.nrows {
                let sc = src.values[r]
                    .as_f64()
                    .map_or(Scalar::Null, |x| Scalar::Float((x * factor).round() / factor));
                out.push(sc);
            }
        }
        DeriveOp::Zscore | DeriveOp::Minmax => {
            let nums: Vec<f64> = src.values.iter().filter_map(Scalar::as_f64).collect();
            if nums.is_empty() {
                out.resize(df.nrows, Scalar::Null);
            } else if kind == DeriveOp::Zscore {
                let mean = nums.iter().sum::<f64>() / (nums.len() as f64);
                let var = nums.iter().map(|&x| (x - mean).powi(2)).sum::<f64>()
                    / (nums.len().max(1) as f64);
                let sd = var.sqrt();
                for r in 0..df.nrows {
                    let sc = src.values[r].as_f64().map_or(Scalar::Null, |x| {
                        Scalar::Float(if sd > 1e-12 { (x - mean) / sd } else { 0.0 })
                    });
                    out.push(sc);
                }
            } else {
                let lo = nums.iter().copied().fold(f64::INFINITY, f64::min);
                let hi = nums.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let span = hi - lo;
                for r in 0..df.nrows {
                    let sc = src.values[r].as_f64().map_or(Scalar::Null, |x| {
                        Scalar::Float(if span.abs() > 1e-12 { (x - lo) / span } else { 0.0 })
                    });
                    out.push(sc);
                }
            }
        }
        DeriveOp::Lower | DeriveOp::Upper | DeriveOp::Trim | DeriveOp::Year | DeriveOp::Month => {
            for r in 0..df.nrows {
                if src.values[r].is_null() {
                    out.push(Scalar::Null);
                    continue;
                }
                let s = src.values[r].to_display_string();
                let sc = match kind {
                    DeriveOp::Lower => Scalar::Text(s.to_lowercase()),
                    DeriveOp::Upper => Scalar::Text(s.to_uppercase()),
                    DeriveOp::Trim => Scalar::Text(s.trim().to_string()),
                    DeriveOp::Year => s
                        .trim()
                        .get(0..4)
                        .and_then(|y| y.parse::<i64>().ok())
                        .map_or(Scalar::Null, Scalar::Int),
                    DeriveOp::Month => s
                        .trim()
                        .get(5..7)
                        .and_then(|m| m.parse::<i64>().ok())
                        .map_or(Scalar::Null, Scalar::Int),
                    _ => Scalar::Null,
                };
                out.push(sc);
            }
        }
    }

    let dtype = crate::frame::infer_column_dtype(&out);
    Ok(Column {
        name: new_name.to_string(),
        dtype,
        values: out,
    })
}

fn pivot_dataframe(
    df: &DataFrame,
    index_col: &str,
    pivot_col: &str,
    value_col: &str,
    agg: PivotAggOp,
) -> ZDataResult<DataFrame> {
    let idx_c = df.column(index_col)?;
    let piv_c = df.column(pivot_col)?;
    let val_c = df.column(value_col)?;

    let mut row_keys: BTreeSet<String> = BTreeSet::new();
    let mut col_keys: BTreeSet<String> = BTreeSet::new();
    let mut buckets: HashMap<(String, String), Vec<f64>> = HashMap::new();

    for r in 0..df.nrows {
        if idx_c.values[r].is_null() || piv_c.values[r].is_null() {
            continue;
        }
        let rk = idx_c.values[r].to_display_string();
        let ck = piv_c.values[r].to_display_string();
        row_keys.insert(rk.clone());
        col_keys.insert(ck.clone());
        if let Some(v) = val_c.values[r].as_f64() {
            buckets.entry((rk, ck)).or_default().push(v);
        } else if agg == PivotAggOp::Count && !val_c.values[r].is_null() {
            buckets.entry((rk, ck)).or_default().push(1.0);
        }
    }

    let row_list: Vec<String> = row_keys.into_iter().collect();
    let col_list: Vec<String> = col_keys.into_iter().collect();

    let mut out_cols = Vec::with_capacity(1 + col_list.len());
    out_cols.push(Column {
        name: index_col.to_string(),
        dtype: DataType::Text,
        values: row_list.iter().cloned().map(Scalar::Text).collect(),
    });

    for ck in col_list {
        let mut vals = Vec::with_capacity(row_list.len());
        for rk in &row_list {
            let sc = match buckets.get(&(rk.clone(), ck.clone())) {
                None => Scalar::Null,
                Some(nums) if nums.is_empty() => Scalar::Null,
                Some(nums) => {
                    let res = match agg {
                        PivotAggOp::Sum => nums.iter().sum(),
                        PivotAggOp::Mean => nums.iter().sum::<f64>() / (nums.len() as f64),
                        PivotAggOp::Count => nums.len() as f64,
                        PivotAggOp::Min => nums.iter().copied().fold(f64::INFINITY, f64::min),
                        PivotAggOp::Max => nums.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                    };
                    Scalar::Float(res)
                }
            };
            vals.push(sc);
        }
        let dtype = crate::frame::infer_column_dtype(&vals);
        out_cols.push(Column {
            name: ck,
            dtype,
            values: vals,
        });
    }

    DataFrame::new(format!("{}_pivot", df.name), out_cols)
}

// ── Dataset Diff Engine ──────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CellDiffEntry {
    pub row_key: String,
    pub column: String,
    pub before: String,
    pub after: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numeric_delta: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetDiffReport {
    pub rows_before: usize,
    pub rows_after: usize,
    pub added_columns: Vec<String>,
    pub removed_columns: Vec<String>,
    pub added_rows: usize,
    pub removed_rows: usize,
    pub modified_rows: usize,
    pub changed_cells_total: usize,
    pub sample_changes: Vec<CellDiffEntry>,
}

/// Compares two `DataFrame` snapshots (`before` vs `after`) by optional `key_column` or row index.
pub fn diff_datasets(
    before: &DataFrame,
    after: &DataFrame,
    key_column: Option<&str>,
    max_sample_changes: usize,
) -> ZDataResult<DatasetDiffReport> {
    let cols_a: BTreeSet<String> = before.column_names().into_iter().collect();
    let cols_b: BTreeSet<String> = after.column_names().into_iter().collect();
    let added_columns: Vec<String> = cols_b.difference(&cols_a).cloned().collect();
    let removed_columns: Vec<String> = cols_a.difference(&cols_b).cloned().collect();
    let common_cols: Vec<String> = cols_a.intersection(&cols_b).cloned().collect();

    let mut added_rows = 0usize;
    let mut removed_rows = 0usize;
    let mut modified_rows = 0usize;
    let mut changed_cells_total = 0usize;
    let mut sample_changes = Vec::new();
    let cap = max_sample_changes.clamp(1, 100);

    if let Some(key_col) = key_column {
        let kc_a = before.column(key_col)?;
        let kc_b = after.column(key_col)?;
        let mut map_a: HashMap<String, usize> = HashMap::with_capacity(before.nrows);
        for r in 0..before.nrows {
            map_a.insert(kc_a.values[r].to_display_string(), r);
        }
        let mut map_b: HashMap<String, usize> = HashMap::with_capacity(after.nrows);
        for r in 0..after.nrows {
            map_b.insert(kc_b.values[r].to_display_string(), r);
        }

        for k in map_b.keys() {
            if !map_a.contains_key(k) {
                added_rows += 1;
            }
        }
        for (k, &ra) in &map_a {
            let Some(&rb) = map_b.get(k) else {
                removed_rows += 1;
                continue;
            };
            let mut row_changed = false;
            for col_name in &common_cols {
                let va = &before.column(col_name)?.values[ra];
                let vb = &after.column(col_name)?.values[rb];
                if va.cmp_total(vb) != Ordering::Equal {
                    row_changed = true;
                    changed_cells_total += 1;
                    if sample_changes.len() < cap {
                        let num_delta = match (va.as_f64(), vb.as_f64()) {
                            (Some(x), Some(y)) => Some(((y - x) * 10_000.0).round() / 10_000.0),
                            _ => None,
                        };
                        sample_changes.push(CellDiffEntry {
                            row_key: k.clone(),
                            column: col_name.clone(),
                            before: va.to_display_string(),
                            after: vb.to_display_string(),
                            numeric_delta: num_delta,
                        });
                    }
                }
            }
            if row_changed {
                modified_rows += 1;
            }
        }
    } else {
        let shared = before.nrows.min(after.nrows);
        if after.nrows > before.nrows {
            added_rows = after.nrows - before.nrows;
        } else {
            removed_rows = before.nrows - after.nrows;
        }
        for r in 0..shared {
            let mut row_changed = false;
            for col_name in &common_cols {
                let va = &before.column(col_name)?.values[r];
                let vb = &after.column(col_name)?.values[r];
                if va.cmp_total(vb) != Ordering::Equal {
                    row_changed = true;
                    changed_cells_total += 1;
                    if sample_changes.len() < cap {
                        let num_delta = match (va.as_f64(), vb.as_f64()) {
                            (Some(x), Some(y)) => Some(((y - x) * 10_000.0).round() / 10_000.0),
                            _ => None,
                        };
                        sample_changes.push(CellDiffEntry {
                            row_key: format!("row_{r}"),
                            column: col_name.clone(),
                            before: va.to_display_string(),
                            after: vb.to_display_string(),
                            numeric_delta: num_delta,
                        });
                    }
                }
            }
            if row_changed {
                modified_rows += 1;
            }
        }
    }

    let _ = (format_clean_f64, parse_clean_f64);
    Ok(DatasetDiffReport {
        rows_before: before.nrows,
        rows_after: after.nrows,
        added_columns,
        removed_columns,
        added_rows,
        removed_rows,
        modified_rows,
        changed_cells_total,
        sample_changes,
    })
}
