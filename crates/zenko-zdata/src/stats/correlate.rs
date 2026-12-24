//! Pearson & Spearman Correlation Matrix Engine with Exact Two-Tailed p-Values.

use crate::constants::MAX_CORRELATION_COLS;
use crate::error::{ZDataError, ZDataResult};
use crate::frame::{DataFrame, Scalar};
use crate::stats::{average_ranks, round6, student_t_two_tailed_p};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CorrelationMethod {
    #[default]
    Pearson,
    Spearman,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorrelationPair {
    pub col_a: String,
    pub col_b: String,
    pub r: f64,
    pub p_value: f64,
    pub n_pairs: usize,
    pub strength: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CorrelationReport {
    pub dataset: String,
    pub method: CorrelationMethod,
    pub columns: Vec<String>,
    pub matrix: Vec<Vec<Option<f64>>>,
    pub top_pairs: Vec<CorrelationPair>,
}

/// Computes the pairwise Pearson or Spearman correlation matrix across selected (or all numeric)
/// columns in `df`, returning both the dense matrix and the strongest ranked non-trivial pairs.
pub fn compute_correlation_matrix(
    df: &DataFrame,
    columns: Option<&[String]>,
    method: CorrelationMethod,
    top_k: usize,
) -> ZDataResult<CorrelationReport> {
    let selected_indices: Vec<usize> = match columns {
        Some(names) if !names.is_empty() => {
            let mut out = Vec::with_capacity(names.len());
            for name in names {
                let idx = df
                    .column_index(name)
                    .ok_or_else(|| ZDataError::column_not_found(name, &df.column_names()))?;
                out.push(idx);
            }
            out
        }
        _ => df
            .columns
            .iter()
            .enumerate()
            .filter(|(_, c)| c.dtype.is_numeric())
            .map(|(i, _)| i)
            .collect(),
    };

    if selected_indices.len() < 2 {
        return Err(ZDataError::invalid_arg(
            "correlation requires at least 2 numeric columns",
            "Pass `columns: [\"col_a\", \"col_b\", ...]` or load a dataset with >= 2 numeric columns.",
        ));
    }
    if selected_indices.len() > MAX_CORRELATION_COLS {
        return Err(ZDataError::limit(format!(
            "correlation requested on {} columns (max {MAX_CORRELATION_COLS}); pass an explicit `columns` subset",
            selected_indices.len()
        )));
    }

    let k = selected_indices.len();
    let col_names: Vec<String> = selected_indices
        .iter()
        .map(|&i| df.columns[i].name.clone())
        .collect();
    let col_nums: Vec<Vec<Option<f64>>> = selected_indices
        .iter()
        .map(|&i| df.columns[i].values.iter().map(Scalar::as_f64).collect())
        .collect();

    let mut matrix: Vec<Vec<Option<f64>>> = vec![vec![None; k]; k];
    let mut pairs: Vec<CorrelationPair> = Vec::new();

    for i in 0..k {
        matrix[i][i] = Some(1.0);
        for j in (i + 1)..k {
            let mut xs = Vec::new();
            let mut ys = Vec::new();
            for r in 0..df.nrows {
                if let (Some(x), Some(y)) = (col_nums[i][r], col_nums[j][r]) {
                    xs.push(x);
                    ys.push(y);
                }
            }
            if let Some((r_val, p_val)) = pairwise_correlation(&xs, &ys, method) {
                let r_clean = round6(r_val);
                matrix[i][j] = Some(r_clean);
                matrix[j][i] = Some(r_clean);
                pairs.push(CorrelationPair {
                    col_a: col_names[i].clone(),
                    col_b: col_names[j].clone(),
                    r: r_clean,
                    p_value: round6(p_val),
                    n_pairs: xs.len(),
                    strength: classify_correlation_strength(r_val).to_string(),
                });
            }
        }
    }

    pairs.sort_by(|a, b| {
        b.r.abs()
            .partial_cmp(&a.r.abs())
            .unwrap_or(Ordering::Equal)
    });
    pairs.truncate(top_k.clamp(1, 50));

    Ok(CorrelationReport {
        dataset: df.name.clone(),
        method,
        columns: col_names,
        matrix,
        top_pairs: pairs,
    })
}

fn pairwise_correlation(xs: &[f64], ys: &[f64], method: CorrelationMethod) -> Option<(f64, f64)> {
    let n = xs.len().min(ys.len());
    if n < 3 {
        return None;
    }
    let (a, b): (Vec<f64>, Vec<f64>) = match method {
        CorrelationMethod::Pearson => (xs[..n].to_vec(), ys[..n].to_vec()),
        CorrelationMethod::Spearman => (average_ranks(&xs[..n]), average_ranks(&ys[..n])),
    };

    let mean_a = a.iter().sum::<f64>() / (n as f64);
    let mean_b = b.iter().sum::<f64>() / (n as f64);
    let mut num = 0.0;
    let mut da2 = 0.0;
    let mut db2 = 0.0;
    for i in 0..n {
        let da = a[i] - mean_a;
        let db = b[i] - mean_b;
        num += da * db;
        da2 += da * da;
        db2 += db * db;
    }
    let denom = (da2 * db2).sqrt();
    if denom <= 1e-12 || !denom.is_finite() {
        return None;
    }
    let r = (num / denom).clamp(-1.0, 1.0);
    let p_val = if (1.0 - r * r).abs() <= 1e-12 {
        0.0
    } else {
        let df = (n - 2) as f64;
        let t = r * (df / (1.0 - r * r)).sqrt();
        student_t_two_tailed_p(t, df)
    };
    Some((r, p_val))
}

fn classify_correlation_strength(r: f64) -> &'static str {
    let a = r.abs();
    match () {
        _ if a >= 0.85 => "very_strong",
        _ if a >= 0.65 => "strong",
        _ if a >= 0.40 => "moderate",
        _ if a >= 0.20 => "weak",
        _ => "negligible",
    }
}
