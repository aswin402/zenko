//! Single-Pass Welford Statistical Profiler, Quantile/Histogram Engine & Data Quality Auditor.

use crate::constants::{DEFAULT_HISTOGRAM_BINS, DEFAULT_TOP_K_VALUES};
use crate::frame::{Column, DataFrame, DataType, Scalar};
use crate::pii::scan_dataframe_pii;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistogramBin {
    pub low: f64,
    pub high: f64,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NumericSummary {
    pub min: f64,
    pub max: f64,
    pub sum: f64,
    pub mean: f64,
    pub stddev: f64,
    pub skewness: f64,
    pub kurtosis: f64,
    pub p01: f64,
    pub p05: f64,
    pub p25: f64,
    pub median: f64,
    pub p75: f64,
    pub p95: f64,
    pub p99: f64,
    pub iqr: f64,
    pub zero_count: usize,
    pub negative_count: usize,
    pub histogram: Vec<HistogramBin>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValueFrequency {
    pub value: String,
    pub count: usize,
    pub pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnProfile {
    pub name: String,
    pub dtype: DataType,
    pub non_null: usize,
    pub null_count: usize,
    pub null_pct: f64,
    pub distinct_count: usize,
    pub unique_pct: f64,
    pub entropy_bits: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numeric: Option<NumericSummary>,
    pub top_values: Vec<ValueFrequency>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_len: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_len: Option<usize>,
    pub pii_kinds: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetProfile {
    pub name: String,
    pub rows: usize,
    pub cols: usize,
    pub duplicate_rows: usize,
    pub memory_estimate_bytes: usize,
    pub primary_key_candidates: Vec<String>,
    pub warnings: Vec<String>,
    pub columns: Vec<ColumnProfile>,
}

/// Computes a comprehensive statistical, structural, and quality profile of `df`.
pub fn profile_dataframe(df: &DataFrame) -> DatasetProfile {
    let pii_report = scan_dataframe_pii(df);
    let mut pii_map: HashMap<&str, Vec<String>> = HashMap::new();
    for f in &pii_report.affected_columns {
        pii_map.insert(f.column.as_str(), f.kinds.clone());
    }

    let mut columns = Vec::with_capacity(df.ncols());
    let mut pk_candidates = Vec::new();
    let mut warnings = Vec::new();
    let mut est_bytes = 0usize;

    for col in &df.columns {
        est_bytes += estimate_column_bytes(col);
        let prof = profile_column(col, pii_map.remove(col.name.as_str()).unwrap_or_default());

        if df.nrows >= 2 && prof.null_count == 0 && prof.distinct_count == df.nrows {
            pk_candidates.push(col.name.clone());
        }
        if prof.null_pct >= 25.0 {
            warnings.push(format!(
                "column `{}` has {:.1}% missing values ({}/{})",
                col.name, prof.null_pct, prof.null_count, df.nrows
            ));
        }
        if df.nrows >= 5 && prof.distinct_count <= 1 && prof.non_null > 0 {
            warnings.push(format!(
                "column `{}` is constant (only {} unique non-null value)",
                col.name, prof.distinct_count
            ));
        }
        if !prof.pii_kinds.is_empty() {
            warnings.push(format!(
                "column `{}` contains potential PII ({})",
                col.name,
                prof.pii_kinds.join(", ")
            ));
        }
        columns.push(prof);
    }

    let duplicate_rows = count_duplicate_rows(df);
    if duplicate_rows > 0 {
        warnings.push(format!(
            "dataset contains {duplicate_rows} exact duplicate row(s)"
        ));
    }

    DatasetProfile {
        name: df.name.clone(),
        rows: df.nrows,
        cols: df.ncols(),
        duplicate_rows,
        memory_estimate_bytes: est_bytes,
        primary_key_candidates: pk_candidates,
        warnings,
        columns,
    }
}

fn profile_column(col: &Column, pii_kinds: Vec<String>) -> ColumnProfile {
    let total = col.values.len();
    let mut null_count = 0usize;
    let mut freq: HashMap<String, usize> = HashMap::new();
    let mut nums: Vec<f64> = Vec::new();
    let mut min_len: Option<usize> = None;
    let mut max_len: Option<usize> = None;

    for v in &col.values {
        if v.is_null() {
            null_count += 1;
            continue;
        }
        let key = v.to_display_string();
        if !col.dtype.is_numeric() {
            let len = key.chars().count();
            min_len = Some(min_len.map_or(len, |m| m.min(len)));
            max_len = Some(max_len.map_or(len, |m| m.max(len)));
        }
        *freq.entry(key).or_insert(0) += 1;
        if col.dtype.is_numeric()
            && let Some(n) = v.as_f64()
        {
            nums.push(n);
        }
    }

    let non_null = total.saturating_sub(null_count);
    let distinct_count = freq.len();
    let null_pct = if total > 0 {
        (null_count as f64 / total as f64) * 100.0
    } else {
        0.0
    };
    let unique_pct = if non_null > 0 {
        (distinct_count as f64 / non_null as f64) * 100.0
    } else {
        0.0
    };

    // Shannon entropy H = -sum(p * log2(p))
    let entropy_bits = if non_null > 0 {
        let denom = non_null as f64;
        freq.values()
            .map(|&c| {
                let p = c as f64 / denom;
                if p > 0.0 { -p * p.log2() } else { 0.0 }
            })
            .sum::<f64>()
    } else {
        0.0
    };

    let mut top: Vec<(String, usize)> = freq.into_iter().collect();
    top.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let top_values: Vec<ValueFrequency> = top
        .into_iter()
        .take(DEFAULT_TOP_K_VALUES)
        .map(|(value, count)| ValueFrequency {
            value,
            count,
            pct: if non_null > 0 {
                round2((count as f64 / non_null as f64) * 100.0)
            } else {
                0.0
            },
        })
        .collect();

    let numeric = if !nums.is_empty() {
        Some(compute_numeric_summary(&mut nums))
    } else {
        None
    };

    ColumnProfile {
        name: col.name.clone(),
        dtype: col.dtype,
        non_null,
        null_count,
        null_pct: round2(null_pct),
        distinct_count,
        unique_pct: round2(unique_pct),
        entropy_bits: round4(entropy_bits),
        numeric,
        top_values,
        min_len,
        max_len,
        pii_kinds,
    }
}

/// Computes Welford higher-moment stats, sorted linear-interpolated quantiles, and 10-bin histogram.
pub fn compute_numeric_summary(nums: &mut [f64]) -> NumericSummary {
    nums.sort_by(f64::total_cmp);
    let n = nums.len() as f64;
    let min = nums[0];
    let max = nums[nums.len() - 1];
    let sum: f64 = nums.iter().sum();
    let mean = sum / n;

    let mut m2 = 0.0_f64;
    let mut m3 = 0.0_f64;
    let mut m4 = 0.0_f64;
    let mut zero_count = 0usize;
    let mut negative_count = 0usize;

    for &x in nums.iter() {
        if x == 0.0 {
            zero_count += 1;
        } else if x < 0.0 {
            negative_count += 1;
        }
        let d = x - mean;
        let d2 = d * d;
        m2 += d2;
        m3 += d2 * d;
        m4 += d2 * d2;
    }

    let variance = if nums.len() > 1 { m2 / (n - 1.0) } else { 0.0 };
    let stddev = variance.max(0.0).sqrt();
    let pop_var = m2 / n;
    let skewness = if pop_var > 1e-18 {
        (m3 / n) / pop_var.powf(1.5)
    } else {
        0.0
    };
    let kurtosis = if pop_var > 1e-18 {
        (m4 / n) / (pop_var * pop_var) - 3.0
    } else {
        0.0
    };

    let p01 = quantile_sorted(nums, 0.01);
    let p05 = quantile_sorted(nums, 0.05);
    let p25 = quantile_sorted(nums, 0.25);
    let median = quantile_sorted(nums, 0.50);
    let p75 = quantile_sorted(nums, 0.75);
    let p95 = quantile_sorted(nums, 0.95);
    let p99 = quantile_sorted(nums, 0.99);
    let iqr = p75 - p25;

    let histogram = build_histogram(nums, min, max, DEFAULT_HISTOGRAM_BINS);

    NumericSummary {
        min: round4(min),
        max: round4(max),
        sum: round4(sum),
        mean: round4(mean),
        stddev: round4(stddev),
        skewness: round4(skewness),
        kurtosis: round4(kurtosis),
        p01: round4(p01),
        p05: round4(p05),
        p25: round4(p25),
        median: round4(median),
        p75: round4(p75),
        p95: round4(p95),
        p99: round4(p99),
        iqr: round4(iqr),
        zero_count,
        negative_count,
        histogram,
    }
}

pub fn quantile_sorted(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let pos = q.clamp(0.0, 1.0) * ((sorted.len() - 1) as f64);
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    let frac = pos - (lo as f64);
    sorted[lo] * (1.0 - frac) + sorted[hi] * frac
}

fn build_histogram(sorted: &[f64], min: f64, max: f64, bins: usize) -> Vec<HistogramBin> {
    if sorted.is_empty() || bins == 0 {
        return Vec::new();
    }
    let span = max - min;
    if span.abs() < 1e-12 {
        return vec![HistogramBin {
            low: round4(min),
            high: round4(max),
            count: sorted.len(),
        }];
    }
    let step = span / (bins as f64);
    let mut counts = vec![0usize; bins];
    for &v in sorted {
        let mut idx = ((v - min) / step).floor() as usize;
        if idx >= bins {
            idx = bins - 1;
        }
        counts[idx] += 1;
    }
    counts
        .into_iter()
        .enumerate()
        .map(|(i, count)| HistogramBin {
            low: round4(min + (i as f64) * step),
            high: round4(min + ((i + 1) as f64) * step),
            count,
        })
        .collect()
}

fn count_duplicate_rows(df: &DataFrame) -> usize {
    if df.nrows <= 1 || df.columns.is_empty() {
        return 0;
    }
    let mut seen: HashSet<String> = HashSet::with_capacity(df.nrows.min(4096));
    let mut dups = 0usize;
    let mut key = String::new();
    for r in 0..df.nrows {
        key.clear();
        for (ci, col) in df.columns.iter().enumerate() {
            if ci > 0 {
                key.push('\x1F');
            }
            key.push_str(&col.values[r].group_key());
        }
        if !seen.insert(key.clone()) {
            dups += 1;
        }
    }
    dups
}

fn estimate_column_bytes(col: &Column) -> usize {
    let base = col.values.len() * std::mem::size_of::<Scalar>();
    let str_bytes: usize = col
        .values
        .iter()
        .map(|v| match v {
            Scalar::Text(s) => s.len(),
            _ => 0,
        })
        .sum();
    base + str_bytes
}

#[inline]
fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[inline]
fn round4(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}
