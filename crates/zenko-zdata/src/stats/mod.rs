//! Pure-Rust Statistical Modeling, Anomaly Detection, Regression, Hypothesis Testing,
//! Time-Series Forecasting, K-Means++ Clustering & Cohort/Funnel Analytics (Wave 2).
//!
//! Zero external ML/math crates, zero regex, zero production `.unwrap()`/`.expect()`/`panic!`.

pub mod anomalies;
pub mod cluster;
pub mod cohort;
pub mod correlate;
pub mod forecast;
pub mod hypothesis;
pub mod regression;

pub use anomalies::{
    AnomalyEntry, AnomalyMethod, AnomalyReport, detect_anomalies,
};
pub use cluster::{
    ClusterProfile, ClusterReport, kmeans_cluster,
};
pub use cohort::{
    CohortFunnelReport, CohortRetentionRow, FunnelStepResult, analyze_cohort_retention,
    analyze_funnel,
};
pub use correlate::{
    CorrelationMethod, CorrelationPair, CorrelationReport, compute_correlation_matrix,
};
pub use forecast::{
    ForecastModelKind, ForecastPoint, ForecastReport, forecast_series,
};
pub use hypothesis::{
    AbTestMethod, AbTestReport, GroupSummary, ab_test_dataframe, ab_test_proportions,
};
pub use regression::{
    FeatureCoefficient, RegressionPrediction, RegressionReport, ols_regress,
};

use std::cmp::Ordering;

// ── Shared Special Functions & Linear Algebra Primitives ─────────────────────

/// Rounds `x` to 6 decimal places for crisp JSON payloads (guards non-finite values to `0.0`).
pub(crate) fn round6(x: f64) -> f64 {
    if !x.is_finite() {
        return 0.0;
    }
    let r = (x * 1_000_000.0).round() / 1_000_000.0;
    if r == 0.0 { 0.0 } else { r }
}

/// Deterministic SplitMix64 PRNG (zero external `rand` dependency, reproducible across platforms).
#[derive(Debug, Clone)]
pub(crate) struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    pub(crate) fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    pub(crate) fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub(crate) fn next_f64(&mut self) -> f64 {
        // Uniform in [0, 1) using top 53 bits
        ((self.next_u64() >> 11) as f64) * (1.0 / ((1u64 << 53) as f64))
    }
}

/// Computes standard normal CDF $\Phi(z)$ accurate to $< 1.5 \times 10^{-7}$
/// via Abramowitz & Stegun 7.1.26 rational approximation of `erf`.
pub fn normal_cdf(z: f64) -> f64 {
    if !z.is_finite() {
        return if z.is_sign_positive() { 1.0 } else { 0.0 };
    }
    0.5 * (1.0 + erf_approx(z / std::f64::consts::SQRT_2))
}

/// Two-tailed p-value for standard normal Z statistic.
pub fn normal_two_tailed_p(z: f64) -> f64 {
    if !z.is_finite() {
        return 0.0;
    }
    (2.0 * (1.0 - normal_cdf(z.abs()))).clamp(0.0, 1.0)
}

/// Inverse standard normal CDF $\Phi^{-1}(p)$ (Acklam's rational approximation, accurate to $10^{-9}$).
pub fn normal_inv_cdf(p: f64) -> f64 {
    let p = p.clamp(1e-15, 1.0 - 1e-15);
    const A: [f64; 6] = [
        -3.969_683_028_665_376e1,
        2.209_460_984_245_205e2,
        -2.759_285_104_469_687e2,
        1.383_577_518_672_690e2,
        -3.066_479_806_614_716e1,
        2.506_628_277_459_239e0,
    ];
    const B: [f64; 5] = [
        -5.447_609_879_822_406e1,
        1.615_858_368_580_409e2,
        -1.556_989_798_598_866e2,
        6.680_131_188_771_972e1,
        -1.328_068_155_288_572e1,
    ];
    const C: [f64; 6] = [
        -7.784_894_002_430_293e-3,
        -3.223_964_580_411_365e-1,
        -2.400_758_277_161_838e0,
        -2.549_732_539_343_734e0,
        4.374_664_141_464_968e0,
        2.938_163_982_698_783e0,
    ];
    const D: [f64; 4] = [
        7.784_695_709_041_462e-3,
        3.224_671_290_700_398e-1,
        2.445_134_137_142_996e0,
        3.754_408_661_907_416e0,
    ];
    const P_LOW: f64 = 0.02425;
    const P_HIGH: f64 = 1.0 - P_LOW;

    if p < P_LOW {
        let q = (-2.0 * p.ln()).sqrt();
        (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    } else if p <= P_HIGH {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q
            / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0)
    } else {
        let q = (-2.0 * (1.0 - p).ln()).sqrt();
        -(((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    }
}

fn erf_approx(x: f64) -> f64 {
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let ax = x.abs();
    let t = 1.0 / (1.0 + 0.327_591_1 * ax);
    let poly = ((((1.061_405_429 * t - 1.453_152_027) * t + 1.421_413_741) * t - 0.284_496_736)
        * t
        + 0.254_829_592)
        * t;
    sign * (1.0 - poly * (-ax * ax).exp())
}

/// Lanczos approximation for $\ln\Gamma(z)$ accurate to ~15 digits for $z > 0$.
pub(crate) fn ln_gamma(z: f64) -> f64 {
    const COEFFS: [f64; 9] = [
        0.999_999_999_999_809_9,
        676.520_368_121_885_1,
        -1_259.139_216_722_402_8,
        771.323_428_777_653_1,
        -176.615_029_162_140_6,
        12.507_343_278_686_905,
        -0.138_571_095_265_720_12,
        9.984_369_578_019_572e-6,
        1.505_632_735_149_311_6e-7,
    ];
    let z = z - 1.0;
    let mut x = COEFFS[0];
    for (i, &c) in COEFFS.iter().enumerate().skip(1) {
        x += c / (z + i as f64);
    }
    let t = z + 7.5;
    0.5 * (2.0 * std::f64::consts::PI).ln() + (z + 0.5) * t.ln() - t + x.ln()
}

/// Regularized incomplete beta function $I_x(a, b)$ using Lentz's modified continued fraction.
pub(crate) fn regularized_incomplete_beta(x: f64, a: f64, b: f64) -> f64 {
    if !x.is_finite() || x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let ln_bt = ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b) + a * x.ln() + b * (1.0 - x).ln();
    let bt = ln_bt.exp();
    if x < (a + 1.0) / (a + b + 2.0) {
        (bt * betacf(x, a, b) / a).clamp(0.0, 1.0)
    } else {
        (1.0 - bt * betacf(1.0 - x, b, a) / b).clamp(0.0, 1.0)
    }
}

fn betacf(x: f64, a: f64, b: f64) -> f64 {
    const MAX_IT: usize = 200;
    const EPS: f64 = 3e-12;
    const FPMIN: f64 = 1e-30;

    let qab = a + b;
    let qap = a + 1.0;
    let qam = a - 1.0;
    let mut c = 1.0;
    let mut d = 1.0 - qab * x / qap;
    if d.abs() < FPMIN {
        d = FPMIN;
    }
    d = 1.0 / d;
    let mut h = d;

    for m in 1..=MAX_IT {
        let mf = m as f64;
        let m2 = 2.0 * mf;
        // Even step
        let aa = mf * (b - mf) * x / ((qam + m2) * (a + m2));
        d = 1.0 + aa * d;
        if d.abs() < FPMIN {
            d = FPMIN;
        }
        c = 1.0 + aa / c;
        if c.abs() < FPMIN {
            c = FPMIN;
        }
        d = 1.0 / d;
        h *= d * c;

        // Odd step
        let aa = -(a + mf) * (qab + mf) * x / ((a + m2) * (qap + m2));
        d = 1.0 + aa * d;
        if d.abs() < FPMIN {
            d = FPMIN;
        }
        c = 1.0 + aa / c;
        if c.abs() < FPMIN {
            c = FPMIN;
        }
        d = 1.0 / d;
        let del = d * c;
        h *= del;
        if (del - 1.0).abs() < EPS {
            break;
        }
    }
    h
}

/// Exact two-tailed p-value for Student's t-distribution with `df > 0` degrees of freedom.
pub fn student_t_two_tailed_p(t_stat: f64, df: f64) -> f64 {
    if !t_stat.is_finite() {
        return 0.0;
    }
    if df <= 0.0 || !df.is_finite() {
        return normal_two_tailed_p(t_stat);
    }
    if df > 1e6 {
        return normal_two_tailed_p(t_stat);
    }
    let x = df / (df + t_stat * t_stat);
    regularized_incomplete_beta(x, 0.5 * df, 0.5).clamp(0.0, 1.0)
}

/// Upper-tail p-value for Fisher's F-distribution with `(df1, df2)` degrees of freedom.
pub fn f_upper_tail_p(f_stat: f64, df1: f64, df2: f64) -> f64 {
    if !f_stat.is_finite() || f_stat <= 0.0 || df1 <= 0.0 || df2 <= 0.0 {
        return 1.0;
    }
    let x = df2 / (df2 + df1 * f_stat);
    regularized_incomplete_beta(x, 0.5 * df2, 0.5 * df1).clamp(0.0, 1.0)
}

/// Approximate critical t-value $t_{1 - \alpha/2, \nu}$ via Cornfield/Hill Cornish-Fisher expansion
/// (exact for $\nu \to \infty$ and accurate to $< 0.002$ even for small $\nu \ge 2$).
pub fn student_t_critical(df: f64, alpha_two_tailed: f64) -> f64 {
    let z = normal_inv_cdf(1.0 - alpha_two_tailed * 0.5);
    if !df.is_finite() || df <= 0.0 {
        return z;
    }
    if df > 1e5 {
        return z;
    }
    // 4-term Cornish-Fisher expansion for Student-t quantile
    let z2 = z * z;
    let z3 = z2 * z;
    let z5 = z3 * z2;
    let z7 = z5 * z2;
    let g1 = (z3 + z) / 4.0;
    let g2 = (5.0 * z5 + 16.0 * z3 + 3.0 * z) / 96.0;
    let g3 = (3.0 * z7 + 19.0 * z5 + 17.0 * z3 - 15.0 * z) / 384.0;
    let t_init = z + g1 / df + g2 / (df * df) + g3 / (df * df * df);
    // Refine via 2 bisection/secant steps using exact `student_t_two_tailed_p` when df is small
    if df < 30.0 {
        let mut lo = z.max(0.0);
        let mut hi = (t_init * 1.5).max(lo + 4.0);
        while student_t_two_tailed_p(hi, df) > alpha_two_tailed && hi < 1e4 {
            hi *= 2.0;
        }
        for _ in 0..40 {
            let mid = 0.5 * (lo + hi);
            if student_t_two_tailed_p(mid, df) > alpha_two_tailed {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        return 0.5 * (lo + hi);
    }
    t_init
}

/// Computes fractional average ranks (1-based) for Spearman correlation and Mann-Whitney U.
pub(crate) fn average_ranks(values: &[f64]) -> Vec<f64> {
    let n = values.len();
    let mut indexed: Vec<(usize, f64)> = values.iter().copied().enumerate().collect();
    indexed.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(Ordering::Equal));

    let mut ranks = vec![0.0; n];
    let mut i = 0usize;
    while i < n {
        let mut j = i + 1;
        while j < n && (indexed[j].1 - indexed[i].1).abs() <= 1e-12 {
            j += 1;
        }
        let avg_rank = 0.5 * ((i + 1 + j) as f64);
        for item in &indexed[i..j] {
            ranks[item.0] = avg_rank;
        }
        i = j;
    }
    ranks
}

/// Householder QR least-squares solver for $X \beta \approx y$ where $X$ is $n \times p$ (row-major).
/// Returns `(beta, r_upper_pxp)` or `None` if rank-deficient.
pub(crate) fn householder_qr_ols(
    x_rows: &[Vec<f64>],
    y: &[f64],
) -> Option<(Vec<f64>, Vec<Vec<f64>>)> {
    let n = x_rows.len();
    let p = x_rows.first()?.len();
    if n < p || p == 0 || y.len() != n {
        return None;
    }

    // Column-major copy for cache-friendly Householder reflections
    let mut a: Vec<Vec<f64>> = vec![vec![0.0; n]; p];
    for r in 0..n {
        for c in 0..p {
            a[c][r] = x_rows[r][c];
        }
    }
    let mut rhs = y.to_vec();

    for k in 0..p {
        // Compute norm of a[k][k..n]
        let mut norm_sq = 0.0;
        for r in k..n {
            norm_sq += a[k][r] * a[k][r];
        }
        let norm = norm_sq.sqrt();
        if !norm.is_finite() || norm <= 1e-12 {
            return None;
        }
        let sign = if a[k][k] >= 0.0 { 1.0 } else { -1.0 };
        let alpha = -sign * norm;
        let v0 = a[k][k] - alpha;

        // Reflector vector v stored in slice v_tail (with v[0] = 1.0)
        let mut v_norm_sq = 1.0;
        let mut v = vec![0.0; n - k];
        v[0] = 1.0;
        for r in (k + 1)..n {
            let val = a[k][r] / v0;
            v[r - k] = val;
            v_norm_sq += val * val;
        }
        let tau = 2.0 / v_norm_sq;

        // Apply reflection to remaining columns k..p
        a[k][k] = alpha;
        for r in (k + 1)..n {
            a[k][r] = 0.0;
        }
        for j in (k + 1)..p {
            let mut dot = 0.0;
            for r in k..n {
                dot += v[r - k] * a[j][r];
            }
            let scale = tau * dot;
            for r in k..n {
                a[j][r] -= scale * v[r - k];
            }
        }

        // Apply reflection to rhs
        let mut dot_y = 0.0;
        for r in k..n {
            dot_y += v[r - k] * rhs[r];
        }
        let scale_y = tau * dot_y;
        for r in k..n {
            rhs[r] -= scale_y * v[r - k];
        }
    }

    // Extract p x p upper triangular R
    let mut r_mat = vec![vec![0.0; p]; p];
    for row in 0..p {
        for col in row..p {
            r_mat[row][col] = a[col][row];
        }
        if r_mat[row][row].abs() <= 1e-10 {
            return None;
        }
    }

    // Back-substitution for R * beta = rhs[0..p]
    let mut beta = vec![0.0; p];
    for i in (0..p).rev() {
        let mut sum = rhs[i];
        for j in (i + 1)..p {
            sum -= r_mat[i][j] * beta[j];
        }
        beta[i] = sum / r_mat[i][i];
        if !beta[i].is_finite() {
            return None;
        }
    }

    Some((beta, r_mat))
}

/// Computes $(X^T X)^{-1} = R^{-1} (R^{-1})^T$ from upper-triangular $R$ ($p \times p$).
pub(crate) fn invert_upper_triangular_gram(r_mat: &[Vec<f64>]) -> Option<Vec<Vec<f64>>> {
    let p = r_mat.len();
    let mut r_inv = vec![vec![0.0; p]; p];
    for j in 0..p {
        let diag = r_mat[j][j];
        if diag.abs() <= 1e-12 {
            return None;
        }
        r_inv[j][j] = 1.0 / diag;
        for i in (0..j).rev() {
            let mut sum = 0.0;
            for k in (i + 1)..=j {
                sum += r_mat[i][k] * r_inv[k][j];
            }
            r_inv[i][j] = -sum / r_mat[i][i];
        }
    }
    let mut xtx_inv = vec![vec![0.0; p]; p];
    for i in 0..p {
        for j in 0..p {
            let mut sum = 0.0;
            let start = i.max(j);
            for k in start..p {
                sum += r_inv[i][k] * r_inv[j][k];
            }
            xtx_inv[i][j] = sum;
        }
    }
    Some(xtx_inv)
}
