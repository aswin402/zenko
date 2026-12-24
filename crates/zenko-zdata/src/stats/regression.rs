//! Pure-Rust OLS Multiple Linear Regression via Householder QR Decomposition
//! (Exact t-statistics, two-tailed p-values, standardized betas, F-test & 95% prediction intervals).

use crate::constants::{DEFAULT_SIGNIFICANCE_ALPHA, MAX_REGRESSION_FEATURES};
use crate::error::{ZDataError, ZDataResult};
use crate::frame::DataFrame;
use crate::profile::quantile_sorted;
use crate::stats::{
    f_upper_tail_p, householder_qr_ols, invert_upper_triangular_gram, round6,
    student_t_critical, student_t_two_tailed_p,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeatureCoefficient {
    pub name: String,
    pub coefficient: f64,
    pub std_error: f64,
    pub t_stat: f64,
    pub p_value: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub standardized_beta: Option<f64>,
    pub significant_05: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegressionPrediction {
    pub input: BTreeMap<String, f64>,
    pub predicted: f64,
    pub lower_95: f64,
    pub upper_95: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegressionReport {
    pub dataset: String,
    pub target: String,
    pub features: Vec<String>,
    pub n_observations: usize,
    pub df_residual: usize,
    pub r_squared: f64,
    pub adj_r_squared: f64,
    pub rmse: f64,
    pub mae: f64,
    pub f_stat: f64,
    pub f_p_value: f64,
    pub residual_p05: f64,
    pub residual_median: f64,
    pub residual_p95: f64,
    pub coefficients: Vec<FeatureCoefficient>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub predictions: Vec<RegressionPrediction>,
}

/// Fits an Ordinary Least Squares (OLS) multiple linear regression `target ~ 1 + features...`
/// using Householder QR decomposition and optionally predicts on new `predict_rows`.
pub fn ols_regress(
    df: &DataFrame,
    target: &str,
    features: &[String],
    predict_rows: Option<&[Value]>,
) -> ZDataResult<RegressionReport> {
    if features.is_empty() {
        return Err(ZDataError::invalid_arg(
            "at least 1 feature column is required for `regress`",
            "Pass `features: [\"col_a\", \"col_b\"]` along with `target: \"col_y\"`.",
        ));
    }
    if features.len() > MAX_REGRESSION_FEATURES {
        return Err(ZDataError::limit(format!(
            "regression supports at most {MAX_REGRESSION_FEATURES} features (got {})",
            features.len()
        )));
    }

    let y_col = df.column(target)?;
    let mut x_cols = Vec::with_capacity(features.len());
    let mut feat_names = Vec::with_capacity(features.len());
    for f in features {
        let col = df.column(f)?;
        if col.name.eq_ignore_ascii_case(&y_col.name) {
            return Err(ZDataError::invalid_arg(
                format!("feature `{f}` cannot equal target `{target}`"),
                "Remove the target column from `features`.",
            ));
        }
        feat_names.push(col.name.clone());
        x_cols.push(col);
    }

    let k = x_cols.len();
    let p = k + 1; // intercept + k features
    let mut x_rows: Vec<Vec<f64>> = Vec::new();
    let mut y_vals: Vec<f64> = Vec::new();

    for r in 0..df.nrows {
        let Some(yv) = y_col.values[r].as_f64() else {
            continue;
        };
        let mut row = Vec::with_capacity(p);
        row.push(1.0);
        let mut complete = true;
        for xc in &x_cols {
            if let Some(xv) = xc.values[r].as_f64() {
                row.push(xv);
            } else {
                complete = false;
                break;
            }
        }
        if complete {
            x_rows.push(row);
            y_vals.push(yv);
        }
    }

    let n = y_vals.len();
    if n <= p + 1 {
        return Err(ZDataError::invalid_arg(
            format!(
                "insufficient complete numeric rows for regression (found {n}, need at least {})",
                p + 2
            ),
            "Provide more complete observations or reduce the number of features.",
        ));
    }

    let (beta, r_mat) = householder_qr_ols(&x_rows, &y_vals).ok_or_else(|| {
        ZDataError::format(
            "design matrix is singular or collinear (one or more features are constant or linearly dependent)",
        )
    })?;
    let xtx_inv = invert_upper_triangular_gram(&r_mat).ok_or_else(|| {
        ZDataError::format("failed to invert QR upper factor for standard errors")
    })?;

    // Compute fitted values, residuals, SSE, SST, RMSE, MAE
    let y_mean = y_vals.iter().sum::<f64>() / (n as f64);
    let mut sse = 0.0;
    let mut sst = 0.0;
    let mut abs_err_sum = 0.0;
    let mut residuals = Vec::with_capacity(n);

    for i in 0..n {
        let mut y_hat = 0.0;
        for j in 0..p {
            y_hat += x_rows[i][j] * beta[j];
        }
        let resid = y_vals[i] - y_hat;
        residuals.push(resid);
        sse += resid * resid;
        abs_err_sum += resid.abs();
        let dy = y_vals[i] - y_mean;
        sst += dy * dy;
    }

    let df_resid = n - p;
    let mse = sse / (df_resid as f64);
    let rmse = (sse / (n as f64)).sqrt();
    let mae = abs_err_sum / (n as f64);
    let r_sq = if sst > 1e-12 {
        (1.0 - sse / sst).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let adj_r_sq = if df_resid > 0 && n > 1 {
        1.0 - (1.0 - r_sq) * ((n - 1) as f64 / df_resid as f64)
    } else {
        r_sq
    };

    let msr = ((sst - sse).max(0.0)) / (k as f64);
    let f_stat = if mse > 1e-15 { msr / mse } else { 0.0 };
    let f_p = f_upper_tail_p(f_stat, k as f64, df_resid as f64);

    // Feature standard deviations for standardized beta coefficients
    let y_sd = (sst / ((n - 1).max(1) as f64)).sqrt();
    let mut x_sds = Vec::with_capacity(k);
    for j in 0..k {
        let mean_x = x_rows.iter().map(|row| row[j + 1]).sum::<f64>() / (n as f64);
        let var_x = x_rows
            .iter()
            .map(|row| (row[j + 1] - mean_x).powi(2))
            .sum::<f64>()
            / ((n - 1).max(1) as f64);
        x_sds.push(var_x.sqrt());
    }

    let mut coefficients = Vec::with_capacity(p);
    for j in 0..p {
        let name = if j == 0 {
            "(intercept)".to_string()
        } else {
            feat_names[j - 1].clone()
        };
        let se = (mse * xtx_inv[j][j].max(0.0)).sqrt();
        let t_stat = if se > 1e-15 { beta[j] / se } else { 0.0 };
        let p_val = student_t_two_tailed_p(t_stat, df_resid as f64);
        let std_beta = if j == 0 || y_sd <= 1e-12 {
            None
        } else {
            Some(round6(beta[j] * (x_sds[j - 1] / y_sd)))
        };
        coefficients.push(FeatureCoefficient {
            name,
            coefficient: round6(beta[j]),
            std_error: round6(se),
            t_stat: round6(t_stat),
            p_value: round6(p_val),
            standardized_beta: std_beta,
            significant_05: p_val < DEFAULT_SIGNIFICANCE_ALPHA,
        });
    }

    residuals.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let residual_p05 = quantile_sorted(&residuals, 0.05);
    let residual_median = quantile_sorted(&residuals, 0.5);
    let residual_p95 = quantile_sorted(&residuals, 0.95);

    // Optional out-of-sample predictions with exact 95% prediction intervals
    let mut predictions = Vec::new();
    if let Some(items) = predict_rows {
        let t_crit = student_t_critical(df_resid as f64, DEFAULT_SIGNIFICANCE_ALPHA);
        for item in items.iter().take(100) {
            let Some(obj) = item.as_object() else {
                continue;
            };
            let mut x0 = Vec::with_capacity(p);
            x0.push(1.0);
            let mut input_map = BTreeMap::new();
            let mut ok = true;
            for fname in &feat_names {
                let val = obj
                    .get(fname)
                    .or_else(|| {
                        obj.iter()
                            .find(|(k_key, _)| k_key.eq_ignore_ascii_case(fname))
                            .map(|(_, v)| v)
                    })
                    .and_then(Value::as_f64);
                if let Some(v) = val.filter(|v| v.is_finite()) {
                    x0.push(v);
                    input_map.insert(fname.clone(), round6(v));
                } else {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            let pred: f64 = x0.iter().zip(&beta).map(|(a, b)| a * b).sum();
            // Leverage h0 = x0^T (X^T X)^-1 x0
            let mut h0 = 0.0;
            for r_i in 0..p {
                let mut inner = 0.0;
                for c_j in 0..p {
                    inner += xtx_inv[r_i][c_j] * x0[c_j];
                }
                h0 += x0[r_i] * inner;
            }
            let pred_se = (mse * (1.0 + h0.max(0.0))).sqrt();
            let half_w = t_crit * pred_se;
            predictions.push(RegressionPrediction {
                input: input_map,
                predicted: round6(pred),
                lower_95: round6(pred - half_w),
                upper_95: round6(pred + half_w),
            });
        }
    }

    Ok(RegressionReport {
        dataset: df.name.clone(),
        target: y_col.name.clone(),
        features: feat_names,
        n_observations: n,
        df_residual: df_resid,
        r_squared: round6(r_sq),
        adj_r_squared: round6(adj_r_sq),
        rmse: round6(rmse),
        mae: round6(mae),
        f_stat: round6(f_stat),
        f_p_value: round6(f_p),
        residual_p05: round6(residual_p05),
        residual_median: round6(residual_median),
        residual_p95: round6(residual_p95),
        coefficients,
        predictions,
    })
}
