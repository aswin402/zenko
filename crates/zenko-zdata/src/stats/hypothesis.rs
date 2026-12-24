//! Pure-Rust Hypothesis & A/B Testing Engine
//! (Welch's Unequal-Variance t-Test, Two-Proportion Z-Test & Non-Parametric Mann-Whitney U Test).

use crate::constants::DEFAULT_SIGNIFICANCE_ALPHA;
use crate::error::{ZDataError, ZDataResult};
use crate::frame::DataFrame;
use crate::profile::quantile_sorted;
use crate::stats::{
    average_ranks, normal_inv_cdf, normal_two_tailed_p, round6, student_t_critical,
    student_t_two_tailed_p,
};
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AbTestMethod {
    #[default]
    Auto,
    WelchT,
    TwoProportionZ,
    MannWhitneyU,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GroupSummary {
    pub label: String,
    pub n: usize,
    pub mean: f64,
    pub stddev: f64,
    pub median: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AbTestReport {
    pub method_used: AbTestMethod,
    pub alpha: f64,
    pub control: GroupSummary,
    pub treatment: GroupSummary,
    pub absolute_lift: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relative_lift_pct: Option<f64>,
    pub ci_lower: f64,
    pub ci_upper: f64,
    pub test_statistic: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub degrees_of_freedom: Option<f64>,
    pub p_value: f64,
    pub effect_size: f64,
    pub effect_size_name: String,
    pub significant: bool,
    pub verdict: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommended_sample_per_group_80pct_power: Option<usize>,
}

/// Runs an A/B test directly from summary conversion counts (zero input file needed).
pub fn ab_test_proportions(
    control_label: &str,
    control_conversions: usize,
    control_total: usize,
    treatment_label: &str,
    treatment_conversions: usize,
    treatment_total: usize,
    alpha: Option<f64>,
) -> ZDataResult<AbTestReport> {
    if control_total == 0 || treatment_total == 0 {
        return Err(ZDataError::invalid_arg(
            "group sample totals must be > 0",
            "Pass positive `control_total` and `treatment_total` counts.",
        ));
    }
    if control_conversions > control_total || treatment_conversions > treatment_total {
        return Err(ZDataError::invalid_arg(
            "conversions cannot exceed group total",
            "Ensure `control_conversions <= control_total` and `treatment_conversions <= treatment_total`.",
        ));
    }

    let alpha = alpha
        .unwrap_or(DEFAULT_SIGNIFICANCE_ALPHA)
        .clamp(1e-4, 0.25);
    let n1 = control_total as f64;
    let n2 = treatment_total as f64;
    let p1 = control_conversions as f64 / n1;
    let p2 = treatment_conversions as f64 / n2;
    let sd1 = (p1 * (1.0 - p1)).sqrt();
    let sd2 = (p2 * (1.0 - p2)).sqrt();

    let diff = p2 - p1;
    let rel_lift = (p1.abs() > 1e-12).then(|| (diff / p1) * 100.0);

    let p_pool = (control_conversions + treatment_conversions) as f64 / (n1 + n2);
    let se_pool = (p_pool * (1.0 - p_pool) * (1.0 / n1 + 1.0 / n2)).sqrt();
    let z_stat = if se_pool > 1e-15 { diff / se_pool } else { 0.0 };
    let p_val = normal_two_tailed_p(z_stat);

    let se_unpooled = (p1 * (1.0 - p1) / n1 + p2 * (1.0 - p2) / n2).sqrt();
    let z_crit = normal_inv_cdf(1.0 - alpha * 0.5);
    let ci_lo = diff - z_crit * se_unpooled;
    let ci_hi = diff + z_crit * se_unpooled;

    // Cohen's h effect size for two proportions
    let cohens_h = 2.0 * (p2.sqrt().asin() - p1.sqrt().asin());
    let significant = p_val < alpha;
    let verdict = classify_verdict(significant, diff);

    // Sample size per arm for 80% power at observed lift
    let z_beta = normal_inv_cdf(0.80);
    let rec_n = if diff.abs() > 1e-6 {
        let num = (z_crit * (2.0 * p_pool * (1.0 - p_pool)).sqrt()
            + z_beta * (p1 * (1.0 - p1) + p2 * (1.0 - p2)).sqrt())
        .powi(2);
        Some((num / (diff * diff)).ceil().clamp(1.0, 1e9) as usize)
    } else {
        None
    };

    Ok(AbTestReport {
        method_used: AbTestMethod::TwoProportionZ,
        alpha: round6(alpha),
        control: GroupSummary {
            label: control_label.to_string(),
            n: control_total,
            mean: round6(p1),
            stddev: round6(sd1),
            median: if p1 >= 0.5 { 1.0 } else { 0.0 },
        },
        treatment: GroupSummary {
            label: treatment_label.to_string(),
            n: treatment_total,
            mean: round6(p2),
            stddev: round6(sd2),
            median: if p2 >= 0.5 { 1.0 } else { 0.0 },
        },
        absolute_lift: round6(diff),
        relative_lift_pct: rel_lift.map(round6),
        ci_lower: round6(ci_lo),
        ci_upper: round6(ci_hi),
        test_statistic: round6(z_stat),
        degrees_of_freedom: None,
        p_value: round6(p_val),
        effect_size: round6(cohens_h),
        effect_size_name: "cohens_h".to_string(),
        significant,
        verdict: verdict.to_string(),
        recommended_sample_per_group_80pct_power: rec_n,
    })
}

/// Runs a two-sample hypothesis / A/B test on `metric_column` partitioned by `group_column`.
pub fn ab_test_dataframe(
    df: &DataFrame,
    group_column: &str,
    metric_column: &str,
    control_label: Option<&str>,
    treatment_label: Option<&str>,
    method: AbTestMethod,
    alpha: Option<f64>,
) -> ZDataResult<AbTestReport> {
    let g_col = df.column(group_column)?;
    let m_col = df.column(metric_column)?;

    let mut buckets: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for r in 0..df.nrows {
        if g_col.values[r].is_null() {
            continue;
        }
        let Some(val) = m_col.values[r].as_f64() else {
            continue;
        };
        let key = g_col.values[r].to_display_string();
        if !key.is_empty() {
            buckets.entry(key).or_default().push(val);
        }
    }

    let (ctrl_name, treat_name) = match (control_label, treatment_label) {
        (Some(c), Some(t)) => (c.to_string(), t.to_string()),
        _ => {
            let keys: Vec<String> = buckets.keys().cloned().collect();
            if keys.len() < 2 {
                return Err(ZDataError::invalid_arg(
                    format!(
                        "group column `{group_column}` has fewer than 2 distinct groups ({})",
                        keys.len()
                    ),
                    "Ensure `group_column` contains at least 2 distinct variant labels.",
                ));
            }
            let c = control_label
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| keys[0].clone());
            let t = treatment_label
                .map(ToOwned::to_owned)
                .or_else(|| keys.iter().find(|k| *k != &c).cloned())
                .unwrap_or_else(|| keys[1].clone());
            (c, t)
        }
    };

    let ctrl_vals = find_bucket_ci(&buckets, &ctrl_name).ok_or_else(|| {
        ZDataError::invalid_arg(
            format!("control group `{ctrl_name}` not found in `{group_column}`"),
            format!(
                "Available groups: {}",
                buckets.keys().cloned().collect::<Vec<_>>().join(", ")
            ),
        )
    })?;
    let treat_vals = find_bucket_ci(&buckets, &treat_name).ok_or_else(|| {
        ZDataError::invalid_arg(
            format!("treatment group `{treat_name}` not found in `{group_column}`"),
            format!(
                "Available groups: {}",
                buckets.keys().cloned().collect::<Vec<_>>().join(", ")
            ),
        )
    })?;

    if ctrl_vals.len() < 2 || treat_vals.len() < 2 {
        return Err(ZDataError::invalid_arg(
            format!(
                "each A/B group needs >= 2 numeric observations (control={}, treatment={})",
                ctrl_vals.len(),
                treat_vals.len()
            ),
            "Provide larger sample sizes for both groups.",
        ));
    }

    let is_binary = ctrl_vals
        .iter()
        .chain(treat_vals.iter())
        .all(|&x| x == 0.0 || x == 1.0);

    let chosen = match method {
        AbTestMethod::Auto => {
            if is_binary {
                AbTestMethod::TwoProportionZ
            } else {
                AbTestMethod::WelchT
            }
        }
        other => other,
    };

    match chosen {
        AbTestMethod::TwoProportionZ => {
            let c_conv = ctrl_vals.iter().filter(|&&x| x > 0.5).count();
            let t_conv = treat_vals.iter().filter(|&&x| x > 0.5).count();
            ab_test_proportions(
                &ctrl_name,
                c_conv,
                ctrl_vals.len(),
                &treat_name,
                t_conv,
                treat_vals.len(),
                alpha,
            )
        }
        AbTestMethod::WelchT | AbTestMethod::Auto => {
            run_welch_t(&ctrl_name, ctrl_vals, &treat_name, treat_vals, alpha)
        }
        AbTestMethod::MannWhitneyU => {
            run_mann_whitney(&ctrl_name, ctrl_vals, &treat_name, treat_vals, alpha)
        }
    }
}

fn run_welch_t(
    ctrl_name: &str,
    xs: &[f64],
    treat_name: &str,
    ys: &[f64],
    alpha: Option<f64>,
) -> ZDataResult<AbTestReport> {
    let alpha = alpha
        .unwrap_or(DEFAULT_SIGNIFICANCE_ALPHA)
        .clamp(1e-4, 0.25);
    let (m1, v1, med1) = mean_var_median(xs);
    let (m2, v2, med2) = mean_var_median(ys);
    let n1 = xs.len() as f64;
    let n2 = ys.len() as f64;

    let diff = m2 - m1;
    let rel_lift = (m1.abs() > 1e-12).then(|| (diff / m1) * 100.0);

    let se1 = v1 / n1;
    let se2 = v2 / n2;
    let se_tot = (se1 + se2).sqrt();

    let df_num = (se1 + se2).powi(2);
    let df_den = (se1 * se1) / (n1 - 1.0) + (se2 * se2) / (n2 - 1.0);
    let df = if df_den > 1e-18 {
        (df_num / df_den).max(1.0)
    } else {
        (n1 + n2 - 2.0).max(1.0)
    };

    let t_stat = if se_tot > 1e-15 { diff / se_tot } else { 0.0 };
    let p_val = student_t_two_tailed_p(t_stat, df);
    let t_crit = student_t_critical(df, alpha);
    let ci_lo = diff - t_crit * se_tot;
    let ci_hi = diff + t_crit * se_tot;

    let pooled_sd = (((n1 - 1.0) * v1 + (n2 - 1.0) * v2) / (n1 + n2 - 2.0).max(1.0)).sqrt();
    let cohens_d = if pooled_sd > 1e-12 {
        diff / pooled_sd
    } else {
        0.0
    };
    let significant = p_val < alpha;

    let z_a = normal_inv_cdf(1.0 - alpha * 0.5);
    let z_b = normal_inv_cdf(0.80);
    let rec_n = if diff.abs() > 1e-9 && (v1 + v2) > 1e-12 {
        let req = ((z_a + z_b).powi(2) * (v1 + v2)) / (diff * diff);
        Some(req.ceil().clamp(2.0, 1e9) as usize)
    } else {
        None
    };

    Ok(AbTestReport {
        method_used: AbTestMethod::WelchT,
        alpha: round6(alpha),
        control: GroupSummary {
            label: ctrl_name.to_string(),
            n: xs.len(),
            mean: round6(m1),
            stddev: round6(v1.sqrt()),
            median: round6(med1),
        },
        treatment: GroupSummary {
            label: treat_name.to_string(),
            n: ys.len(),
            mean: round6(m2),
            stddev: round6(v2.sqrt()),
            median: round6(med2),
        },
        absolute_lift: round6(diff),
        relative_lift_pct: rel_lift.map(round6),
        ci_lower: round6(ci_lo),
        ci_upper: round6(ci_hi),
        test_statistic: round6(t_stat),
        degrees_of_freedom: Some(round6(df)),
        p_value: round6(p_val),
        effect_size: round6(cohens_d),
        effect_size_name: "cohens_d".to_string(),
        significant,
        verdict: classify_verdict(significant, diff).to_string(),
        recommended_sample_per_group_80pct_power: rec_n,
    })
}

fn run_mann_whitney(
    ctrl_name: &str,
    xs: &[f64],
    treat_name: &str,
    ys: &[f64],
    alpha: Option<f64>,
) -> ZDataResult<AbTestReport> {
    let alpha = alpha
        .unwrap_or(DEFAULT_SIGNIFICANCE_ALPHA)
        .clamp(1e-4, 0.25);
    let (m1, v1, med1) = mean_var_median(xs);
    let (m2, v2, med2) = mean_var_median(ys);

    let n1 = xs.len() as f64;
    let n2 = ys.len() as f64;
    let n_tot = n1 + n2;

    let mut combined = Vec::with_capacity(xs.len() + ys.len());
    combined.extend_from_slice(xs);
    combined.extend_from_slice(ys);
    let ranks = average_ranks(&combined);

    let r2: f64 = ranks[xs.len()..].iter().sum();
    let u2 = r2 - (n2 * (n2 + 1.0)) * 0.5;
    let mu_u = 0.5 * n1 * n2;

    // Tie correction sum(t^3 - t)
    let mut sorted = combined;
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let mut tie_term = 0.0;
    let mut i = 0usize;
    while i < sorted.len() {
        let mut j = i + 1;
        while j < sorted.len() && (sorted[j] - sorted[i]).abs() <= 1e-12 {
            j += 1;
        }
        let t = (j - i) as f64;
        if t > 1.0 {
            tie_term += t * t * t - t;
        }
        i = j;
    }

    let var_u = (n1 * n2 / 12.0) * ((n_tot + 1.0) - tie_term / (n_tot * (n_tot - 1.0)).max(1.0));
    let sd_u = var_u.max(0.0).sqrt();
    let diff_u = u2 - mu_u;
    let z_stat = if sd_u > 1e-12 {
        let cont = (diff_u.abs() - 0.5).max(0.0) * diff_u.signum();
        cont / sd_u
    } else {
        0.0
    };
    let p_val = normal_two_tailed_p(z_stat);

    // Rank-biserial correlation in [-1, 1]
    let r_biserial = (2.0 * u2) / (n1 * n2) - 1.0;
    let diff_med = med2 - med1;
    let rel_lift = (m1.abs() > 1e-12).then(|| ((m2 - m1) / m1) * 100.0);
    let se_mean = (v1 / n1 + v2 / n2).sqrt();
    let z_crit = normal_inv_cdf(1.0 - alpha * 0.5);
    let significant = p_val < alpha;

    Ok(AbTestReport {
        method_used: AbTestMethod::MannWhitneyU,
        alpha: round6(alpha),
        control: GroupSummary {
            label: ctrl_name.to_string(),
            n: xs.len(),
            mean: round6(m1),
            stddev: round6(v1.sqrt()),
            median: round6(med1),
        },
        treatment: GroupSummary {
            label: treat_name.to_string(),
            n: ys.len(),
            mean: round6(m2),
            stddev: round6(v2.sqrt()),
            median: round6(med2),
        },
        absolute_lift: round6(diff_med),
        relative_lift_pct: rel_lift.map(round6),
        ci_lower: round6((m2 - m1) - z_crit * se_mean),
        ci_upper: round6((m2 - m1) + z_crit * se_mean),
        test_statistic: round6(u2),
        degrees_of_freedom: None,
        p_value: round6(p_val),
        effect_size: round6(r_biserial),
        effect_size_name: "rank_biserial_r".to_string(),
        significant,
        verdict: classify_verdict(significant, if diff_med.abs() > 1e-12 { diff_med } else { r_biserial }).to_string(),
        recommended_sample_per_group_80pct_power: None,
    })
}

fn find_bucket_ci<'a>(
    buckets: &'a BTreeMap<String, Vec<f64>>,
    label: &str,
) -> Option<&'a Vec<f64>> {
    buckets.get(label).or_else(|| {
        buckets
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(label))
            .map(|(_, v)| v)
    })
}

fn mean_var_median(vals: &[f64]) -> (f64, f64, f64) {
    let n = vals.len() as f64;
    let mean = vals.iter().sum::<f64>() / n;
    let var = vals.iter().map(|&x| (x - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0);
    let mut sorted = vals.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(Ordering::Equal));
    let med = quantile_sorted(&sorted, 0.5);
    (mean, var, med)
}

fn classify_verdict(significant: bool, lift: f64) -> &'static str {
    match (significant, lift > 0.0, lift < 0.0) {
        (true, true, _) => "statistically_significant_increase",
        (true, _, true) => "statistically_significant_decrease",
        _ => "no_significant_difference",
    }
}
