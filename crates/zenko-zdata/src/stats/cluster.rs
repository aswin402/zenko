//! Deterministic Pure-Rust K-Means++ Clustering with Automatic Z-Score Standardization,
//! Silhouette Scoring & Auto-K Selection.

use crate::constants::{DEFAULT_CLUSTER_MAX_ITERS, MAX_CLUSTER_K, MAX_SILHOUETTE_SAMPLE};
use crate::error::{ZDataError, ZDataResult};
use crate::frame::{Column, DataFrame, DataType, Scalar};
use crate::stats::{SplitMix64, round6};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterProfile {
    pub cluster_id: usize,
    pub size: usize,
    pub pct: f64,
    pub centroid: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClusterReport {
    pub dataset: String,
    pub features: Vec<String>,
    pub k: usize,
    pub auto_k_selected: bool,
    pub n_clustered: usize,
    pub n_skipped_nulls: usize,
    pub iterations: usize,
    pub inertia: f64,
    pub silhouette_score: f64,
    pub clusters: Vec<ClusterProfile>,
}

/// Clusters rows of `df` on numeric `features` (or all numeric columns when omitted) using
/// Z-score normalization, deterministic SplitMix64 K-Means++ seeding, Lloyd iterations,
/// and optional auto-K Silhouette selection. Returns `(ClusterReport, labeled_dataframe)` where
/// `labeled_dataframe` appends a `cluster_id` column cleanly.
pub fn kmeans_cluster(
    df: &DataFrame,
    features: Option<&[String]>,
    k: Option<usize>,
    seed: u64,
    max_iters: Option<usize>,
) -> ZDataResult<(ClusterReport, DataFrame)> {
    let feat_indices: Vec<usize> = match features {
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

    if feat_indices.is_empty() {
        return Err(ZDataError::invalid_arg(
            "clustering requires at least 1 numeric feature column",
            "Pass `features: [\"col_a\", \"col_b\"]` or load a dataset with numeric columns.",
        ));
    }
    let feat_names: Vec<String> = feat_indices
        .iter()
        .map(|&i| df.columns[i].name.clone())
        .collect();
    let d = feat_indices.len();

    // Collect complete numeric feature vectors
    let mut row_map: Vec<usize> = Vec::new();
    let mut raw_points: Vec<Vec<f64>> = Vec::new();
    for r in 0..df.nrows {
        let mut pt = Vec::with_capacity(d);
        let mut ok = true;
        for &ci in &feat_indices {
            if let Some(v) = df.columns[ci].values[r].as_f64() {
                pt.push(v);
            } else {
                ok = false;
                break;
            }
        }
        if ok {
            row_map.push(r);
            raw_points.push(pt);
        }
    }

    let n = raw_points.len();
    if n < 4 {
        return Err(ZDataError::invalid_arg(
            format!("clustering needs at least 4 complete numeric rows (found {n})"),
            "Ensure the chosen features contain >= 4 complete non-null numeric rows.",
        ));
    }

    // Z-score standardize each dimension so scales are comparable
    let mut means = vec![0.0; d];
    let mut sds = vec![1.0; d];
    for j in 0..d {
        let m = raw_points.iter().map(|p| p[j]).sum::<f64>() / (n as f64);
        let var = raw_points
            .iter()
            .map(|p| (p[j] - m).powi(2))
            .sum::<f64>()
            / (n as f64);
        let sd = var.sqrt();
        means[j] = m;
        sds[j] = if sd > 1e-12 { sd } else { 1.0 };
    }
    let scaled: Vec<Vec<f64>> = raw_points
        .iter()
        .map(|p| {
            (0..d)
                .map(|j| (p[j] - means[j]) / sds[j])
                .collect()
        })
        .collect();

    let iters_cap = max_iters.unwrap_or(DEFAULT_CLUSTER_MAX_ITERS).clamp(5, 500);

    let (chosen_k, auto_selected, best_fit) = match k {
        Some(fixed_k) => {
            if fixed_k < 2 || fixed_k > MAX_CLUSTER_K || fixed_k >= n {
                return Err(ZDataError::invalid_arg(
                    format!("invalid cluster count `k={fixed_k}` for {n} rows (valid: 2..={})", (n - 1).min(MAX_CLUSTER_K)),
                    "Choose `k` between 2 and `min(16, rows - 1)` or omit `k` for auto-selection.",
                ));
            }
            let fit = run_kmeans_once(&scaled, fixed_k, seed, iters_cap);
            (fixed_k, false, fit)
        }
        None => {
            let max_cand = 8usize.min(n - 1);
            let mut best: Option<(usize, KMeansFit)> = None;
            for cand_k in 2..=max_cand {
                let fit = run_kmeans_once(&scaled, cand_k, seed.wrapping_add(cand_k as u64), iters_cap);
                let better = match &best {
                    None => true,
                    Some((_, prev)) => fit.silhouette > prev.silhouette + 1e-6,
                };
                if better {
                    best = Some((cand_k, fit));
                }
            }
            let (bk, bfit) = best.unwrap_or_else(|| {
                let f = run_kmeans_once(&scaled, 2, seed, iters_cap);
                (2, f)
            });
            (bk, true, bfit)
        }
    };

    // Build unscaled cluster centroids & counts
    let mut counts = vec![0usize; chosen_k];
    let mut raw_sums = vec![vec![0.0; d]; chosen_k];
    for (idx, &cid) in best_fit.labels.iter().enumerate() {
        counts[cid] += 1;
        for j in 0..d {
            raw_sums[cid][j] += raw_points[idx][j];
        }
    }

    let mut profiles = Vec::with_capacity(chosen_k);
    for cid in 0..chosen_k {
        let mut centroid = BTreeMap::new();
        for j in 0..d {
            let val = if counts[cid] > 0 {
                raw_sums[cid][j] / (counts[cid] as f64)
            } else {
                means[j]
            };
            centroid.insert(feat_names[j].clone(), round6(val));
        }
        profiles.push(ClusterProfile {
            cluster_id: cid,
            size: counts[cid],
            pct: round6((counts[cid] as f64 / n as f64) * 100.0),
            centroid,
        });
    }

    // Build labeled DataFrame copy with appended `cluster_id` column
    let mut cluster_vals = vec![Scalar::Null; df.nrows];
    for (&orig_r, &cid) in row_map.iter().zip(&best_fit.labels) {
        cluster_vals[orig_r] = Scalar::Int(cid as i64);
    }
    let mut labeled_cols = df.columns.clone();
    let label_col_name = if df.column_index("cluster_id").is_some() {
        "zdata_cluster_id".to_string()
    } else {
        "cluster_id".to_string()
    };
    labeled_cols.push(Column {
        name: label_col_name,
        dtype: DataType::Int,
        values: cluster_vals,
    });
    let labeled_df = DataFrame::new(format!("{}_clustered", df.name), labeled_cols)?;

    let report = ClusterReport {
        dataset: df.name.clone(),
        features: feat_names,
        k: chosen_k,
        auto_k_selected: auto_selected,
        n_clustered: n,
        n_skipped_nulls: df.nrows.saturating_sub(n),
        iterations: best_fit.iterations,
        inertia: round6(best_fit.inertia),
        silhouette_score: round6(best_fit.silhouette),
        clusters: profiles,
    };

    Ok((report, labeled_df))
}

struct KMeansFit {
    labels: Vec<usize>,
    inertia: f64,
    iterations: usize,
    silhouette: f64,
}

fn run_kmeans_once(points: &[Vec<f64>], k: usize, seed: u64, max_iters: usize) -> KMeansFit {
    let n = points.len();
    let d = points[0].len();
    let mut rng = SplitMix64::new(seed);

    // K-Means++ deterministic seeding
    let mut centroids: Vec<Vec<f64>> = Vec::with_capacity(k);
    let first_idx = (rng.next_u64() as usize) % n;
    centroids.push(points[first_idx].clone());

    let mut min_dist_sq = vec![f64::INFINITY; n];
    for _ in 1..k {
        let last_c = &centroids[centroids.len() - 1];
        let mut total_w = 0.0;
        for i in 0..n {
            let d2 = sq_dist(&points[i], last_c);
            if d2 < min_dist_sq[i] {
                min_dist_sq[i] = d2;
            }
            total_w += min_dist_sq[i];
        }
        let chosen = if total_w <= 1e-15 {
            (rng.next_u64() as usize) % n
        } else {
            let target = rng.next_f64() * total_w;
            let mut acc = 0.0;
            let mut pick = n - 1;
            for (i, &w) in min_dist_sq.iter().enumerate() {
                acc += w;
                if acc >= target {
                    pick = i;
                    break;
                }
            }
            pick
        };
        centroids.push(points[chosen].clone());
    }

    // Lloyd iterations
    let mut labels = vec![0usize; n];
    let mut iterations = 0usize;
    let mut inertia = 0.0;

    for iter in 0..max_iters {
        iterations = iter + 1;
        let mut changed = false;
        inertia = 0.0;
        for i in 0..n {
            let mut best_c = 0usize;
            let mut best_d2 = f64::INFINITY;
            for (c_idx, c_vec) in centroids.iter().enumerate() {
                let d2 = sq_dist(&points[i], c_vec);
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_c = c_idx;
                }
            }
            inertia += best_d2;
            if labels[i] != best_c {
                labels[i] = best_c;
                changed = true;
            }
        }
        if !changed && iter > 0 {
            break;
        }

        let mut sums = vec![vec![0.0; d]; k];
        let mut counts = vec![0usize; k];
        for i in 0..n {
            let c = labels[i];
            counts[c] += 1;
            for j in 0..d {
                sums[c][j] += points[i][j];
            }
        }
        for c in 0..k {
            if counts[c] > 0 {
                let inv = 1.0 / (counts[c] as f64);
                for j in 0..d {
                    centroids[c][j] = sums[c][j] * inv;
                }
            }
        }
    }

    let silhouette = compute_silhouette(points, &labels, k, seed);
    KMeansFit {
        labels,
        inertia,
        iterations,
        silhouette,
    }
}

fn compute_silhouette(points: &[Vec<f64>], labels: &[usize], k: usize, seed: u64) -> f64 {
    let n = points.len();
    if n < 3 || k < 2 {
        return 0.0;
    }

    // Deterministically subsample for O(M^2) silhouette when dataset is large
    let sample_indices: Vec<usize> = if n <= MAX_SILHOUETTE_SAMPLE {
        (0..n).collect()
    } else {
        let mut rng = SplitMix64::new(seed ^ 0x51A0_CAFE);
        let mut idx: Vec<usize> = (0..n).collect();
        for i in 0..MAX_SILHOUETTE_SAMPLE {
            let j = i + ((rng.next_u64() as usize) % (n - i));
            idx.swap(i, j);
        }
        idx.truncate(MAX_SILHOUETTE_SAMPLE);
        idx
    };

    let m = sample_indices.len();
    let mut sum_s = 0.0;
    let mut valid = 0usize;

    for &i in &sample_indices {
        let ci = labels[i];
        let mut dist_sums = vec![0.0; k];
        let mut dist_cnts = vec![0usize; k];
        for &j in &sample_indices {
            if i == j {
                continue;
            }
            let cj = labels[j];
            dist_sums[cj] += sq_dist(&points[i], &points[j]).sqrt();
            dist_cnts[cj] += 1;
        }
        if dist_cnts[ci] == 0 {
            continue;
        }
        let a_i = dist_sums[ci] / (dist_cnts[ci] as f64);
        let mut b_i = f64::INFINITY;
        for c in 0..k {
            if c == ci || dist_cnts[c] == 0 {
                continue;
            }
            let mean_d = dist_sums[c] / (dist_cnts[c] as f64);
            if mean_d < b_i {
                b_i = mean_d;
            }
        }
        if !b_i.is_finite() {
            continue;
        }
        let denom = a_i.max(b_i);
        if denom > 1e-12 {
            sum_s += (b_i - a_i) / denom;
            valid += 1;
        }
    }

    if valid == 0 || m == 0 {
        0.0
    } else {
        (sum_s / (valid as f64)).clamp(-1.0, 1.0)
    }
}

fn sq_dist(a: &[f64], b: &[f64]) -> f64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| {
            let d = x - y;
            d * d
        })
        .sum()
}
