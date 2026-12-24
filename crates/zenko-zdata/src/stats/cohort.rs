//! Pure-Rust Cohort Retention Matrix & Conversion Funnel Analyzer.

use crate::constants::MAX_COHORT_PERIODS;
use crate::error::{ZDataError, ZDataResult};
use crate::frame::DataFrame;
use crate::stats::round6;
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunnelStepResult {
    pub step: String,
    pub users: usize,
    pub step_conversion_pct: f64,
    pub cumulative_conversion_pct: f64,
    pub dropoff_users: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CohortRetentionRow {
    pub cohort: String,
    pub cohort_size: usize,
    pub retained_counts: Vec<usize>,
    pub retention_pct: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum CohortFunnelReport {
    Funnel {
        dataset: String,
        step_column: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        user_column: Option<String>,
        overall_conversion_pct: f64,
        #[serde(skip_serializing_if = "Option::is_none")]
        biggest_dropoff_step: Option<String>,
        steps: Vec<FunnelStepResult>,
    },
    Cohort {
        dataset: String,
        user_column: String,
        date_column: String,
        period_granularity: String,
        max_period_offset: usize,
        cohorts: Vec<CohortRetentionRow>,
    },
}

/// Computes an ordered conversion funnel over `step_column` (deduplicated per `user_column`
/// when provided, or raw event counts otherwise).
pub fn analyze_funnel(
    df: &DataFrame,
    step_column: &str,
    ordered_steps: &[String],
    user_column: Option<&str>,
) -> ZDataResult<CohortFunnelReport> {
    if ordered_steps.len() < 2 {
        return Err(ZDataError::invalid_arg(
            "funnel analysis requires at least 2 ordered `steps`",
            "Pass `steps: [\"visit\", \"signup\", \"activate\", \"paid\"]`.",
        ));
    }
    let s_col = df.column(step_column)?;
    let u_col = match user_column {
        Some(name) if !name.trim().is_empty() => Some(df.column(name)?),
        _ => None,
    };

    let mut step_counts: Vec<usize> = vec![0; ordered_steps.len()];
    if let Some(uc) = u_col {
        let mut user_sets: Vec<HashSet<String>> = vec![HashSet::new(); ordered_steps.len()];
        for r in 0..df.nrows {
            if s_col.values[r].is_null() || uc.values[r].is_null() {
                continue;
            }
            let st = s_col.values[r].to_display_string();
            let uid = uc.values[r].to_display_string();
            if uid.is_empty() {
                continue;
            }
            if let Some(pos) = ordered_steps
                .iter()
                .position(|target| target.eq_ignore_ascii_case(st.trim()))
            {
                user_sets[pos].insert(uid);
            }
        }
        // Strict sequential progression: users at step k must have reached all prior steps 0..k
        let mut active: HashSet<String> = user_sets[0].clone();
        step_counts[0] = active.len();
        for idx in 1..ordered_steps.len() {
            active.retain(|u| user_sets[idx].contains(u));
            step_counts[idx] = active.len();
        }
    } else {
        for r in 0..df.nrows {
            if s_col.values[r].is_null() {
                continue;
            }
            let st = s_col.values[r].to_display_string();
            if let Some(pos) = ordered_steps
                .iter()
                .position(|target| target.eq_ignore_ascii_case(st.trim()))
            {
                step_counts[pos] += 1;
            }
        }
    }

    let top_n = step_counts[0];
    let mut results = Vec::with_capacity(ordered_steps.len());
    let mut worst_drop_step: Option<String> = None;
    let mut worst_drop_pct = -1.0_f64;

    for (idx, step_name) in ordered_steps.iter().enumerate() {
        let cur = step_counts[idx];
        let prev = if idx == 0 { cur } else { step_counts[idx - 1] };
        let step_conv = if idx == 0 {
            if cur > 0 { 100.0 } else { 0.0 }
        } else if prev > 0 {
            (cur as f64 / prev as f64) * 100.0
        } else {
            0.0
        };
        let cum_conv = if top_n > 0 {
            (cur as f64 / top_n as f64) * 100.0
        } else {
            0.0
        };
        let dropoff = if idx == 0 {
            0
        } else {
            prev.saturating_sub(cur)
        };
        if idx > 0 && prev > 0 {
            let drop_pct = 100.0 - step_conv;
            if drop_pct > worst_drop_pct {
                worst_drop_pct = drop_pct;
                worst_drop_step = Some(step_name.clone());
            }
        }
        results.push(FunnelStepResult {
            step: step_name.clone(),
            users: cur,
            step_conversion_pct: round6(step_conv),
            cumulative_conversion_pct: round6(cum_conv),
            dropoff_users: dropoff,
        });
    }

    let overall = results
        .last()
        .map_or(0.0, |r| r.cumulative_conversion_pct);

    Ok(CohortFunnelReport::Funnel {
        dataset: df.name.clone(),
        step_column: s_col.name.clone(),
        user_column: u_col.map(|c| c.name.clone()),
        overall_conversion_pct: overall,
        biggest_dropoff_step: worst_drop_step,
        steps: results,
    })
}

/// Computes a period-over-period user cohort retention matrix (`month` or `week` granularity)
/// from event rows `(user_column, date_column)`.
pub fn analyze_cohort_retention(
    df: &DataFrame,
    user_column: &str,
    date_column: &str,
    granularity: Option<&str>,
) -> ZDataResult<CohortFunnelReport> {
    let u_col = df.column(user_column)?;
    let d_col = df.column(date_column)?;

    let period_granularity: &'static str = match granularity
        .unwrap_or("month")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "week" | "weekly" => "week",
        "day" | "daily" => "day",
        _ => "month",
    };

    let mut user_periods: HashMap<String, Vec<i64>> = HashMap::new();
    let mut period_labels: BTreeMap<i64, String> = BTreeMap::new();

    for r in 0..df.nrows {
        if u_col.values[r].is_null() || d_col.values[r].is_null() {
            continue;
        }
        let uid = u_col.values[r].to_display_string();
        let raw_date = d_col.values[r].to_display_string();
        if uid.is_empty() {
            continue;
        }
        let Some((period_idx, label)) = parse_period_bucket(&raw_date, period_granularity) else {
            continue;
        };
        period_labels.entry(period_idx).or_insert(label);
        user_periods.entry(uid).or_default().push(period_idx);
    }

    if user_periods.is_empty() {
        return Err(ZDataError::invalid_arg(
            format!("no valid `(user, ISO date)` rows found across `{user_column}` and `{date_column}`"),
            "Ensure `date_column` uses ISO `YYYY-MM-DD` (or `YYYY-MM`) timestamps.",
        ));
    }

    // Group users by their first-seen cohort period
    let mut cohort_users: BTreeMap<i64, HashSet<String>> = BTreeMap::new();
    let mut cohort_offset_active: BTreeMap<i64, BTreeMap<usize, HashSet<String>>> = BTreeMap::new();
    let mut max_offset = 0usize;

    for (uid, periods) in user_periods {
        let Some(&first_p) = periods.iter().min() else {
            continue;
        };
        cohort_users.entry(first_p).or_default().insert(uid.clone());
        let unique_p: BTreeSet<i64> = periods.into_iter().collect();
        for p in unique_p {
            let diff = (p - first_p).max(0) as usize;
            if diff <= MAX_COHORT_PERIODS {
                if diff > max_offset {
                    max_offset = diff;
                }
                cohort_offset_active
                    .entry(first_p)
                    .or_default()
                    .entry(diff)
                    .or_default()
                    .insert(uid.clone());
            }
        }
    }

    let mut rows = Vec::with_capacity(cohort_users.len());
    for (cohort_p, members) in cohort_users {
        let size = members.len();
        let active_map = cohort_offset_active.get(&cohort_p);
        let mut counts = Vec::with_capacity(max_offset + 1);
        let mut pcts = Vec::with_capacity(max_offset + 1);
        for off in 0..=max_offset {
            let cnt = active_map
                .and_then(|m| m.get(&off))
                .map_or(0, HashSet::len);
            counts.push(cnt);
            let pct = if size > 0 {
                (cnt as f64 / size as f64) * 100.0
            } else {
                0.0
            };
            pcts.push(round6(pct));
        }
        let label = period_labels
            .get(&cohort_p)
            .cloned()
            .unwrap_or_else(|| cohort_p.to_string());
        rows.push(CohortRetentionRow {
            cohort: label,
            cohort_size: size,
            retained_counts: counts,
            retention_pct: pcts,
        });
    }

    Ok(CohortFunnelReport::Cohort {
        dataset: df.name.clone(),
        user_column: u_col.name.clone(),
        date_column: d_col.name.clone(),
        period_granularity: period_granularity.to_string(),
        max_period_offset: max_offset,
        cohorts: rows,
    })
}

fn parse_period_bucket(raw: &str, granularity: &str) -> Option<(i64, String)> {
    let t = raw.trim();
    if t.len() >= 10
        && let Ok(d) = NaiveDate::parse_from_str(&t[..10], "%Y-%m-%d")
    {
        return match granularity {
            "day" => {
                let epoch = NaiveDate::from_ymd_opt(1970, 1, 1)?;
                Some(((d - epoch).num_days(), d.format("%Y-%m-%d").to_string()))
            }
            "week" => {
                let epoch = NaiveDate::from_ymd_opt(1970, 1, 5)?; // Monday anchor
                let week_idx = (d - epoch).num_days().div_euclid(7);
                let iso = d.iso_week();
                Some((week_idx, format!("{}-W{:02}", iso.year(), iso.week())))
            }
            _ => {
                let month_idx = i64::from(d.year()) * 12 + i64::from(d.month() - 1);
                Some((month_idx, format!("{:04}-{:02}", d.year(), d.month())))
            }
        };
    }
    // Also support `YYYY-MM` directly for monthly cohorts
    if t.len() == 7 && t.as_bytes()[4] == b'-' {
        let y: i32 = t[0..4].parse().ok()?;
        let m: u32 = t[5..7].parse().ok()?;
        if (1..=12).contains(&m) {
            let month_idx = i64::from(y) * 12 + i64::from(m - 1);
            return Some((month_idx, format!("{y:04}-{m:02}")));
        }
    }
    None
}
