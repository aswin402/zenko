//! Deterministic Pure-Rust Anomaly Detection (Modified Z-Score / MAD, Tukey IQR & Rolling Z-Score).

use crate::constants::{
    DEFAULT_ANOMALY_THRESHOLD, DEFAULT_IQR_MULTIPLIER, DEFAULT_ROLLING_WINDOW,
    MAX_ANOMALY_REPORT_ROWS,
};
use crate::error::{ZDataError, ZDataResult};
use crate::frame::DataFrame;
use crate::profile::quantile_sorted;
use crate::stats::round6;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnomalyMethod {
    #[default]
    Mad,
    Iqr,
    RollingZscore,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnomalyEntry {
    pub row_index: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub value: f64,
    pub expected: f64,
    pub score: f64,
    pub direction: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnomalyReport {
    pub dataset: String,
    pub column: String,
    pub method: AnomalyMethod,
    pub evaluated_rows: usize,
    pub anomaly_count: usize,
    pub anomaly_rate_pct: f64,
    pub threshold: f64,
    pub baseline_center: f64,
    pub baseline_spread: f64,
    pub lower_bound: f64,
    pub upper_bound: f64,
    pub anomalies: Vec<AnomalyEntry>,
}

/// Detects statistical anomalies in `column` using robust MAD Modified Z-score, Tukey IQR fences,
/// or trailing-window Rolling Z-score (for non-stationary time-series spikes/drops).
pub fn detect_anomalies(
    df: &DataFrame,
    column: &str,
    method: AnomalyMethod,
    threshold: Option<f64>,
    window: Option<usize>,
    label_column: Option<&str>,
    max_anomalies: usize,
) -> ZDataResult<AnomalyReport> {
    let col = df.column(column)?;
    let label_col = match label_column {
        Some(name) if !name.trim().is_empty() => Some(df.column(name)?),
        _ => None,
    };

    let mut pairs: Vec<(usize, f64)> = Vec::new();
    for (r, val) in col.values.iter().enumerate() {
        if let Some(x) = val.as_f64() {
            pairs.push((r, x));
        }
    }
    if pairs.len() < 4 {
        return Err(ZDataError::invalid_arg(
            format!("column `{column}` has only {} numeric values (need >= 4)", pairs.len()),
            "Pass a numeric column with at least 4 non-null numeric observations.",
        ));
    }

    let mut sorted: Vec<f64> = pairs.iter().map(|&(_, x)| x).collect();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));

    let (thresh, center, spread, lo_bound, hi_bound, mut hits) = match method {
        AnomalyMethod::Mad => {
            let t = threshold.unwrap_or(DEFAULT_ANOMALY_THRESHOLD).max(0.5);
            let median = quantile_sorted(&sorted, 0.5);
            let mut abs_devs: Vec<f64> = sorted.iter().map(|&x| (x - median).abs()).collect();
            abs_devs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
            let mad = quantile_sorted(&abs_devs, 0.5);

            // Standard scale factor 1 / 0.67448975 = 1.4826022185 for normal consistency
            let (effective_center, effective_scale) = if mad > 1e-12 {
                (median, mad * 1.482_602_218_5)
            } else {
                // Fallback to mean/stddev when >50% of values are identical (MAD = 0)
                let mean = sorted.iter().sum::<f64>() / (sorted.len() as f64);
                let var = sorted.iter().map(|&x| (x - mean).powi(2)).sum::<f64>()
                    / ((sorted.len().saturating_sub(1)).max(1) as f64);
                (mean, var.sqrt())
            };

            let lo = effective_center - t * effective_scale;
            let hi = effective_center + t * effective_scale;
            let mut found = Vec::new();
            if effective_scale > 1e-12 {
                for &(r, x) in &pairs {
                    let z = (x - effective_center) / effective_scale;
                    if z.abs() > t {
                        found.push(make_entry(r, x, effective_center, z, label_col));
                    }
                }
            }
            (t, effective_center, effective_scale, lo, hi, found)
        }
        AnomalyMethod::Iqr => {
            let k = threshold.unwrap_or(DEFAULT_IQR_MULTIPLIER).max(0.25);
            let q1 = quantile_sorted(&sorted, 0.25);
            let median = quantile_sorted(&sorted, 0.5);
            let q3 = quantile_sorted(&sorted, 0.75);
            let iqr = (q3 - q1).max(0.0);
            let lo = q1 - k * iqr;
            let hi = q3 + k * iqr;
            let mut found = Vec::new();
            if iqr > 1e-12 {
                for &(r, x) in &pairs {
                    if x < lo || x > hi {
                        let dist = if x > hi {
                            (x - q3) / iqr
                        } else {
                            -(q1 - x) / iqr
                        };
                        found.push(make_entry(r, x, median, dist, label_col));
                    }
                }
            }
            (k, median, iqr, lo, hi, found)
        }
        AnomalyMethod::RollingZscore => {
            let t = threshold.unwrap_or(3.0).max(0.5);
            let win = window
                .unwrap_or(DEFAULT_ROLLING_WINDOW)
                .clamp(3, pairs.len().saturating_sub(1).max(3));
            let mean_all = sorted.iter().sum::<f64>() / (sorted.len() as f64);
            let var_all = sorted.iter().map(|&x| (x - mean_all).powi(2)).sum::<f64>()
                / ((sorted.len().saturating_sub(1)).max(1) as f64);
            let sd_all = var_all.sqrt();
            let mut found = Vec::new();
            for i in win..pairs.len() {
                let slice = &pairs[(i - win)..i];
                let w_mean = slice.iter().map(|&(_, v)| v).sum::<f64>() / (win as f64);
                let w_var = slice
                    .iter()
                    .map(|&(_, v)| (v - w_mean).powi(2))
                    .sum::<f64>()
                    / ((win - 1).max(1) as f64);
                let w_sd = w_var.sqrt();
                let (r, x) = pairs[i];
                if w_sd > 1e-12 {
                    let z = (x - w_mean) / w_sd;
                    if z.abs() > t {
                        found.push(make_entry(r, x, w_mean, z, label_col));
                    }
                }
            }
            (
                t,
                mean_all,
                sd_all,
                mean_all - t * sd_all,
                mean_all + t * sd_all,
                found,
            )
        }
    };

    let anomaly_count = hits.len();
    hits.sort_by(|a, b| {
        b.score
            .abs()
            .partial_cmp(&a.score.abs())
            .unwrap_or(Ordering::Equal)
    });
    hits.truncate(max_anomalies.clamp(1, MAX_ANOMALY_REPORT_ROWS));

    let evaluated = pairs.len();
    let rate = (anomaly_count as f64 / evaluated as f64) * 100.0;

    Ok(AnomalyReport {
        dataset: df.name.clone(),
        column: col.name.clone(),
        method,
        evaluated_rows: evaluated,
        anomaly_count,
        anomaly_rate_pct: round6(rate),
        threshold: round6(thresh),
        baseline_center: round6(center),
        baseline_spread: round6(spread),
        lower_bound: round6(lo_bound),
        upper_bound: round6(hi_bound),
        anomalies: hits,
    })
}

fn make_entry(
    row_index: usize,
    value: f64,
    expected: f64,
    score: f64,
    label_col: Option<&crate::frame::Column>,
) -> AnomalyEntry {
    let label = label_col.and_then(|c| {
        let s = c.values.get(row_index)?.to_display_string();
        (!s.is_empty()).then_some(s)
    });
    AnomalyEntry {
        row_index,
        label,
        value: round6(value),
        expected: round6(expected),
        score: round6(score),
        direction: if score >= 0.0 { "high" } else { "low" }.to_string(),
    }
}
