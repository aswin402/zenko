//! Pure-Rust Time-Series Forecasting Engine (Holt-Winters Exponential Smoothing with
//! Deterministic Auto Grid-Search, Seasonality Auto-Detection & 80%/95% Prediction Intervals).

use crate::constants::{DEFAULT_FORECAST_HORIZON, MAX_FORECAST_HORIZON};
use crate::error::{ZDataError, ZDataResult};
use crate::frame::DataFrame;
use crate::stats::round6;
use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ForecastModelKind {
    #[default]
    Auto,
    Simple,
    HoltDamped,
    HoltWintersAdditive,
    HoltWintersMultiplicative,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForecastPoint {
    pub step: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    pub point: f64,
    pub lower_80: f64,
    pub upper_80: f64,
    pub lower_95: f64,
    pub upper_95: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForecastReport {
    pub dataset: String,
    pub value_column: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date_column: Option<String>,
    pub model_used: ForecastModelKind,
    pub n_history: usize,
    pub horizon: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub season_length: Option<usize>,
    pub alpha: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beta: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gamma: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub damping_phi: Option<f64>,
    pub in_sample_rmse: f64,
    pub in_sample_mae: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_sample_mape_pct: Option<f64>,
    pub trend_direction: String,
    pub last_observed: f64,
    pub forecast: Vec<ForecastPoint>,
}

#[derive(Clone)]
struct FittedModel {
    kind: ForecastModelKind,
    alpha: f64,
    beta: Option<f64>,
    gamma: Option<f64>,
    phi: Option<f64>,
    season_len: Option<usize>,
    level: f64,
    trend: f64,
    seasonals: Vec<f64>,
    sse: f64,
    mae: f64,
    mape_pct: Option<f64>,
    resid_sd: f64,
    bic: f64,
}

/// Forecasts `horizon` future steps of `value_column` using Holt-Winters / Holt damped / Simple
/// Exponential Smoothing with deterministic parameter optimization & 80%/95% prediction intervals.
pub fn forecast_series(
    df: &DataFrame,
    value_column: &str,
    date_column: Option<&str>,
    horizon: Option<usize>,
    model: ForecastModelKind,
    season_length: Option<usize>,
) -> ZDataResult<ForecastReport> {
    let val_col = df.column(value_column)?;
    let date_col = match date_column {
        Some(name) if !name.trim().is_empty() => Some(df.column(name)?),
        _ => None,
    };

    let mut series: Vec<f64> = Vec::new();
    let mut dates: Vec<NaiveDate> = Vec::new();
    for r in 0..df.nrows {
        if let Some(v) = val_col.values[r].as_f64() {
            series.push(v);
            if let Some(dc) = date_col {
                let raw = dc.values[r].to_display_string();
                if let Some(d) = parse_date_prefix(&raw) {
                    dates.push(d);
                }
            }
        }
    }

    let n = series.len();
    if n < 4 {
        return Err(ZDataError::invalid_arg(
            format!("time series `{value_column}` has only {n} numeric values (need >= 4)"),
            "Provide a numeric series with at least 4 ordered observations.",
        ));
    }
    let h = horizon
        .unwrap_or(DEFAULT_FORECAST_HORIZON)
        .clamp(1, MAX_FORECAST_HORIZON);

    let detected_season = season_length
        .filter(|&m| m >= 2 && n >= m * 2)
        .or_else(|| detect_seasonality(&series));
    let all_positive = series.iter().all(|&x| x > 1e-9);

    let best = match model {
        ForecastModelKind::Simple => fit_simple(&series),
        ForecastModelKind::HoltDamped => fit_holt_damped(&series),
        ForecastModelKind::HoltWintersAdditive => {
            let m = detected_season.ok_or_else(|| {
                ZDataError::invalid_arg(
                    "seasonal Holt-Winters requires at least `2 * season_length` observations",
                    "Pass `season_length` (e.g. 7 or 12) with at least 2 full seasons, or use `model: \"auto\"`.",
                )
            })?;
            fit_holt_winters(&series, m, false)
        }
        ForecastModelKind::HoltWintersMultiplicative => {
            if !all_positive {
                return Err(ZDataError::invalid_arg(
                    "multiplicative Holt-Winters requires strictly positive values",
                    "Use `holt_winters_additive` or `auto` for series containing zero or negative values.",
                ));
            }
            let m = detected_season.ok_or_else(|| {
                ZDataError::invalid_arg(
                    "seasonal Holt-Winters requires at least `2 * season_length` observations",
                    "Pass `season_length` with >= 2 full seasons, or use `model: \"auto\"`.",
                )
            })?;
            fit_holt_winters(&series, m, true)
        }
        ForecastModelKind::Auto => {
            let mut candidates = vec![fit_simple(&series), fit_holt_damped(&series)];
            if let Some(m) = detected_season {
                candidates.push(fit_holt_winters(&series, m, false));
                if all_positive {
                    candidates.push(fit_holt_winters(&series, m, true));
                }
            }
            candidates
                .into_iter()
                .min_by(|a, b| a.bic.partial_cmp(&b.bic).unwrap_or(std::cmp::Ordering::Equal))
                .unwrap_or_else(|| fit_holt_damped(&series))
        }
    };

    let future_dates = extrapolate_dates(&dates, h);
    let mut points = Vec::with_capacity(h);
    const Z80: f64 = 1.281_551_6;
    const Z95: f64 = 1.959_964_0;

    for step in 1..=h {
        let pt = predict_step(&best, step);
        // Horizon-widening forecast error std: sigma * sqrt(1 + alpha^2 * (step - 1))
        let h_mult = (1.0 + best.alpha * best.alpha * ((step - 1) as f64)).sqrt();
        let se_h = best.resid_sd * h_mult;
        points.push(ForecastPoint {
            step,
            date: future_dates.get(step - 1).cloned(),
            point: round6(pt),
            lower_80: round6(pt - Z80 * se_h),
            upper_80: round6(pt + Z80 * se_h),
            lower_95: round6(pt - Z95 * se_h),
            upper_95: round6(pt + Z95 * se_h),
        });
    }

    let last_obs = *series.last().unwrap_or(&0.0);
    let last_pt = points.last().map_or(last_obs, |p| p.point);
    let rel_delta = if last_obs.abs() > 1e-9 {
        (last_pt - last_obs) / last_obs.abs()
    } else {
        last_pt - last_obs
    };
    let trend_direction = match () {
        _ if rel_delta > 0.02 => "upward",
        _ if rel_delta < -0.02 => "downward",
        _ => "flat",
    };

    let rmse = (best.sse / (n as f64)).sqrt();
    Ok(ForecastReport {
        dataset: df.name.clone(),
        value_column: val_col.name.clone(),
        date_column: date_col.map(|c| c.name.clone()),
        model_used: best.kind,
        n_history: n,
        horizon: h,
        season_length: best.season_len,
        alpha: round6(best.alpha),
        beta: best.beta.map(round6),
        gamma: best.gamma.map(round6),
        damping_phi: best.phi.map(round6),
        in_sample_rmse: round6(rmse),
        in_sample_mae: round6(best.mae),
        in_sample_mape_pct: best.mape_pct.map(round6),
        trend_direction: trend_direction.to_string(),
        last_observed: round6(last_obs),
        forecast: points,
    })
}

fn predict_step(m: &FittedModel, step: usize) -> f64 {
    let hf = step as f64;
    let damped_h = match m.phi {
        Some(phi) if (phi - 1.0).abs() > 1e-9 => {
            // phi + phi^2 + ... + phi^h = phi * (1 - phi^h) / (1 - phi)
            phi * (1.0 - phi.powi(step as i32)) / (1.0 - phi)
        }
        _ => hf,
    };
    let base = m.level + damped_h * m.trend;
    match m.kind {
        ForecastModelKind::HoltWintersAdditive if !m.seasonals.is_empty() => {
            let sl = m.seasonals.len();
            base + m.seasonals[(step - 1) % sl]
        }
        ForecastModelKind::HoltWintersMultiplicative if !m.seasonals.is_empty() => {
            let sl = m.seasonals.len();
            base * m.seasonals[(step - 1) % sl]
        }
        _ => base,
    }
}

fn fit_simple(y: &[f64]) -> FittedModel {
    let n = y.len();
    let eval = |alpha: f64| -> FittedModel {
        let mut level = y[0];
        let mut sse = 0.0;
        let mut abs_sum = 0.0;
        let mut ape_sum = 0.0;
        let mut ape_n = 0usize;
        for &obs in y.iter().skip(1) {
            let err = obs - level;
            sse += err * err;
            abs_sum += err.abs();
            if obs.abs() > 1e-9 {
                ape_sum += (err.abs() / obs.abs()) * 100.0;
                ape_n += 1;
            }
            level = alpha * obs + (1.0 - alpha) * level;
        }
        let denom = (n - 1).max(1) as f64;
        let resid_sd = (sse / (n.saturating_sub(2)).max(1) as f64).sqrt();
        let bic = compute_bic(n, sse, 2);
        FittedModel {
            kind: ForecastModelKind::Simple,
            alpha,
            beta: None,
            gamma: None,
            phi: None,
            season_len: None,
            level,
            trend: 0.0,
            seasonals: Vec::new(),
            sse,
            mae: abs_sum / denom,
            mape_pct: (ape_n > 0).then(|| ape_sum / (ape_n as f64)),
            resid_sd,
            bic,
        }
    };

    let mut best = eval(0.3);
    for step in 1..=19 {
        let cand = eval(step as f64 * 0.05);
        if cand.sse < best.sse {
            best = cand;
        }
    }
    best
}

fn fit_holt_damped(y: &[f64]) -> FittedModel {
    let n = y.len();
    let init_trend = if n >= 3 {
        0.5 * ((y[1] - y[0]) + (y[2] - y[1]))
    } else {
        y[1] - y[0]
    };

    let eval = |alpha: f64, beta: f64, phi: f64| -> FittedModel {
        let mut level = y[0];
        let mut trend = init_trend;
        let mut sse = 0.0;
        let mut abs_sum = 0.0;
        let mut ape_sum = 0.0;
        let mut ape_n = 0usize;

        for &obs in y.iter().skip(1) {
            let pred = level + phi * trend;
            let err = obs - pred;
            sse += err * err;
            abs_sum += err.abs();
            if obs.abs() > 1e-9 {
                ape_sum += (err.abs() / obs.abs()) * 100.0;
                ape_n += 1;
            }
            let prev_level = level;
            level = alpha * obs + (1.0 - alpha) * pred;
            trend = beta * (level - prev_level) + (1.0 - beta) * phi * trend;
        }
        let denom = (n - 1).max(1) as f64;
        let resid_sd = (sse / (n.saturating_sub(3)).max(1) as f64).sqrt();
        let bic = compute_bic(n, sse, 4);
        FittedModel {
            kind: ForecastModelKind::HoltDamped,
            alpha,
            beta: Some(beta),
            gamma: None,
            phi: Some(phi),
            season_len: None,
            level,
            trend,
            seasonals: Vec::new(),
            sse,
            mae: abs_sum / denom,
            mape_pct: (ape_n > 0).then(|| ape_sum / (ape_n as f64)),
            resid_sd,
            bic,
        }
    };

    const ALPHAS: [f64; 5] = [0.1, 0.25, 0.45, 0.65, 0.85];
    const BETAS: [f64; 4] = [0.02, 0.1, 0.25, 0.45];
    const PHIS: [f64; 3] = [0.85, 0.95, 1.0];

    let mut best = eval(0.3, 0.1, 0.95);
    for &a in &ALPHAS {
        for &b in &BETAS {
            for &p in &PHIS {
                let cand = eval(a, b, p);
                if cand.sse < best.sse {
                    best = cand;
                }
            }
        }
    }
    // Fine local refinement around coarse winner
    let ba = best.alpha;
    let bb = best.beta.unwrap_or(0.1);
    let bp = best.phi.unwrap_or(0.95);
    for da in [-0.06, 0.0, 0.06] {
        for db in [-0.04, 0.0, 0.04] {
            let na = (ba + da).clamp(0.02, 0.98);
            let nb = (bb + db).clamp(0.01, 0.90);
            let cand = eval(na, nb, bp);
            if cand.sse < best.sse {
                best = cand;
            }
        }
    }
    best
}

fn fit_holt_winters(y: &[f64], m: usize, multiplicative: bool) -> FittedModel {
    let n = y.len();
    let season0_mean = y[..m].iter().sum::<f64>() / (m as f64);
    let season1_mean = y[m..(2 * m)].iter().sum::<f64>() / (m as f64);
    let init_trend = (season1_mean - season0_mean) / (m as f64);
    let init_seasonals: Vec<f64> = (0..m)
        .map(|i| {
            if multiplicative {
                if season0_mean.abs() > 1e-9 {
                    (y[i] / season0_mean).clamp(0.05, 20.0)
                } else {
                    1.0
                }
            } else {
                y[i] - season0_mean
            }
        })
        .collect();

    let eval = |alpha: f64, beta: f64, gamma: f64| -> FittedModel {
        let mut level = season0_mean;
        let mut trend = init_trend;
        let mut seas = init_seasonals.clone();
        let mut sse = 0.0;
        let mut abs_sum = 0.0;
        let mut ape_sum = 0.0;
        let mut ape_n = 0usize;

        for (t, &obs) in y.iter().enumerate() {
            let s_idx = t % m;
            let s_prev = seas[s_idx];
            let pred = if multiplicative {
                (level + trend) * s_prev
            } else {
                level + trend + s_prev
            };
            if t >= m {
                let err = obs - pred;
                sse += err * err;
                abs_sum += err.abs();
                if obs.abs() > 1e-9 {
                    ape_sum += (err.abs() / obs.abs()) * 100.0;
                    ape_n += 1;
                }
            }
            let prev_level = level;
            if multiplicative {
                let denom_s = if s_prev.abs() > 1e-9 { s_prev } else { 1.0 };
                level = alpha * (obs / denom_s) + (1.0 - alpha) * (level + trend);
                trend = beta * (level - prev_level) + (1.0 - beta) * trend;
                let denom_l = if level.abs() > 1e-9 { level } else { 1.0 };
                seas[s_idx] = (gamma * (obs / denom_l) + (1.0 - gamma) * s_prev).clamp(0.05, 20.0);
            } else {
                level = alpha * (obs - s_prev) + (1.0 - alpha) * (level + trend);
                trend = beta * (level - prev_level) + (1.0 - beta) * trend;
                seas[s_idx] = gamma * (obs - level) + (1.0 - gamma) * s_prev;
            }
        }

        // Rotate seasonals so index 0 aligns with next step `n`
        let next_offset = n % m;
        let mut aligned = Vec::with_capacity(m);
        for i in 0..m {
            aligned.push(seas[(next_offset + i) % m]);
        }

        let eval_n = (n.saturating_sub(m)).max(1);
        let resid_sd = (sse / (eval_n.saturating_sub(3)).max(1) as f64).sqrt();
        let bic = compute_bic(eval_n, sse, 4 + m.min(6));
        FittedModel {
            kind: if multiplicative {
                ForecastModelKind::HoltWintersMultiplicative
            } else {
                ForecastModelKind::HoltWintersAdditive
            },
            alpha,
            beta: Some(beta),
            gamma: Some(gamma),
            phi: None,
            season_len: Some(m),
            level,
            trend,
            seasonals: aligned,
            sse,
            mae: abs_sum / (eval_n as f64),
            mape_pct: (ape_n > 0).then(|| ape_sum / (ape_n as f64)),
            resid_sd,
            bic,
        }
    };

    const ALPHAS: [f64; 4] = [0.15, 0.35, 0.55, 0.80];
    const BETAS: [f64; 3] = [0.02, 0.12, 0.30];
    const GAMMAS: [f64; 3] = [0.05, 0.25, 0.50];

    let mut best = eval(0.35, 0.12, 0.25);
    for &a in &ALPHAS {
        for &b in &BETAS {
            for &g in &GAMMAS {
                let cand = eval(a, b, g);
                if cand.sse < best.sse {
                    best = cand;
                }
            }
        }
    }
    best
}

fn compute_bic(n: usize, sse: f64, k_params: usize) -> f64 {
    let nf = n.max(2) as f64;
    let mse = (sse / nf).max(1e-18);
    nf * mse.ln() + (k_params as f64) * nf.ln()
}

/// Auto-detects strong seasonal periodicity ($m \in \{4, 7, 12, 24\}$) via sample ACF.
fn detect_seasonality(y: &[f64]) -> Option<usize> {
    let n = y.len();
    if n < 10 {
        return None;
    }
    let mean = y.iter().sum::<f64>() / (n as f64);
    let denom: f64 = y.iter().map(|&v| (v - mean).powi(2)).sum();
    if denom <= 1e-12 {
        return None;
    }

    let mut best_m = None;
    let mut best_acf = 0.35_f64;
    for &m in &[4usize, 7, 12, 24] {
        if n < m * 2 + 2 {
            continue;
        }
        let mut cov = 0.0;
        for i in m..n {
            cov += (y[i] - mean) * (y[i - m] - mean);
        }
        let acf = cov / denom;
        if acf > best_acf {
            best_acf = acf;
            best_m = Some(m);
        }
    }
    best_m
}

fn parse_date_prefix(raw: &str) -> Option<NaiveDate> {
    let s = raw.trim();
    if s.len() < 10 {
        return None;
    }
    NaiveDate::parse_from_str(&s[..10], "%Y-%m-%d").ok()
}

fn extrapolate_dates(dates: &[NaiveDate], horizon: usize) -> Vec<String> {
    if dates.len() < 2 {
        return Vec::new();
    }
    let last = *dates.last().unwrap_or(&dates[0]);
    let prev = dates[dates.len() - 2];
    let gap_days = (last - prev).num_days();
    if gap_days <= 0 {
        return Vec::new();
    }

    let mut out = Vec::with_capacity(horizon);
    // Recognize monthly cadence (28..=31 days) cleanly
    if (28..=31).contains(&gap_days) {
        let mut y = last.year();
        let mut m = last.month();
        let day = last.day();
        for _ in 0..horizon {
            m += 1;
            if m > 12 {
                m = 1;
                y += 1;
            }
            let d = NaiveDate::from_ymd_opt(y, m, day)
                .or_else(|| NaiveDate::from_ymd_opt(y, m, 28))
                .unwrap_or(last);
            out.push(d.format("%Y-%m-%d").to_string());
        }
    } else {
        let mut cur = last;
        for _ in 0..horizon {
            cur += Duration::days(gap_days);
            out.push(cur.format("%Y-%m-%d").to_string());
        }
    }
    out
}
