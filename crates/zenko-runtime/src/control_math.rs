//! Closed-Loop Mathematical Control Primitives for Zenko's Context, Retrieval & Subagent Engines.
//!
//! Zero external ML crates, zero regex, zero `.unwrap()` in production paths:
//! 1. **DtACI (`DtAciController`):** Dynamically Tuned Adaptive Conformal Inference (Gibbs & Candès 2024)
//!    with multi-rate expert hedge (`Pinball` loss) outputting an online safety margin for token-budget control.
//! 2. **BOCPD (`BocpdChangePointDetector`):** Exact discrete run-length Bayesian Online Change-Point
//!    Detection (Adams & MacKay 2007) with Normal-Inverse-Gamma conjugate Student-t predictive likelihood
//!    detecting abrupt phase/token-burn regime shifts.
//! 3. **Twilight (`twilight_prune_indices`):** Cumulative utility-mass heavy-hitter cutoff eliminating
//!    low-signal context tails to prevent lost-in-the-middle dilution.
//! 4. **AdaGReS (`adagres_select_indices`):** Adaptive Greedy Redundancy-Penalized Submodular selection
//!    (`score(i) - λ(k) * max_jaccard`) maximizing cross-source information diversity.
//! 5. **Wilson-UCB (`wilson_ucb_score`):** Closed-form Wilson upper confidence bound preventing
//!    cold-start starvation for low-sample tools/skills/memories.
//! 6. **Analytical `evaluate_subagent_split_analytical`:** Pre-spawn token-economics gate comparing
//!    cold child bootstrap + return overhead against parent context-pressure marginal cost.

use std::collections::BTreeSet;
use zenko_core::{
    ADAGRES_BASE_REDUNDANCY_LAMBDA, BOCPD_CHANGEPOINT_THRESHOLD, BOCPD_HAZARD_LAMBDA,
    BOCPD_MAX_RUN_LENGTH, CONTEXT_TAIL_LOCAL_MAX_RATIO, CONTEXT_TAIL_MAX_TOKENS,
    CONTEXT_TAIL_MIN_TOKENS, DTACI_GAMMA_EXPERTS, DTACI_TARGET_ALPHA, LOGDET_GAMMA, LOGDET_TAU,
    SUBAGENT_SPLIT_COLD_BOOTSTRAP_TOKENS, SUBAGENT_SPLIT_FORK_OVERHEAD_TOKENS,
    SUBAGENT_SPLIT_PRESSURE_APPROVE_RATIO, SUBAGENT_SPLIT_RETURN_OVERHEAD_TOKENS,
    SUBAGENT_SPLIT_WASTE_THRESHOLD_TOKENS, SubagentSplitEvaluation, SubagentSplitVerdict,
    TWILIGHT_MASS_THRESHOLD, TWILIGHT_MIN_KEEP_ITEMS, TWILIGHT_MIN_TAIL_SCORE_RATIO,
    WILSON_UCB_Z_90,
};

// ─── 1. DtACI (Dynamically Tuned Adaptive Conformal Inference) ───────────────

#[derive(Debug, Clone)]
pub struct DtAciController {
    target_alpha: f64,
    expert_alphas: Vec<f64>,
    expert_weights: Vec<f64>,
    active_alpha: f64,
    updates: u64,
}

impl Default for DtAciController {
    fn default() -> Self {
        Self::new(DTACI_TARGET_ALPHA)
    }
}

impl DtAciController {
    pub fn new(target_alpha: f64) -> Self {
        let clamped = target_alpha.clamp(0.02, 0.35);
        let k = DTACI_GAMMA_EXPERTS.len().max(1);
        Self {
            target_alpha: clamped,
            expert_alphas: vec![clamped; k],
            expert_weights: vec![1.0 / (k as f64); k],
            active_alpha: clamped,
            updates: 0,
        }
    }

    #[inline]
    fn pinball_loss(beta: f64, alpha_cand: f64, target: f64) -> f64 {
        let diff = beta - alpha_cand;
        match diff >= 0.0 {
            true => target * diff,
            false => (target - 1.0) * diff,
        }
    }

    /// Updates all gamma experts from a binary miscoverage indicator (`miscovered = true` when
    /// actual prompt tokens exceeded predicted budget envelope) and returns the new effective alpha.
    pub fn update(&mut self, miscovered: bool) -> f64 {
        let err = match miscovered {
            true => 1.0,
            false => 0.0,
        };
        let eta = 0.35f64;
        let sigma = 0.05f64;
        let k = self.expert_alphas.len().max(1);
        let uniform = 1.0 / (k as f64);

        // Multiplicative weights update with Pinball loss + fixed-share mixing (prevents weight collapse)
        let mut weight_sum = 0.0f64;
        for (i, &cand_alpha) in self.expert_alphas.iter().enumerate() {
            let loss = Self::pinball_loss(err, cand_alpha, self.target_alpha);
            let w = self.expert_weights[i] * (-eta * loss).exp();
            self.expert_weights[i] = w;
            weight_sum += w;
        }
        if weight_sum > f64::EPSILON {
            for w in &mut self.expert_weights {
                *w = (1.0 - sigma) * (*w / weight_sum) + sigma * uniform;
            }
        } else {
            for w in &mut self.expert_weights {
                *w = uniform;
            }
        }

        // Advance each gamma expert's conformal quantile
        for (i, alpha_i) in self.expert_alphas.iter_mut().enumerate() {
            let gamma = DTACI_GAMMA_EXPERTS.get(i).copied().unwrap_or(0.04);
            *alpha_i = (*alpha_i + gamma * (self.target_alpha - err)).clamp(0.01, 0.45);
        }

        // Weighted consensus alpha
        let consensus: f64 = self
            .expert_alphas
            .iter()
            .zip(self.expert_weights.iter())
            .map(|(a, w)| a * w)
            .sum();
        self.active_alpha = consensus.clamp(0.01, 0.45);
        self.updates = self.updates.saturating_add(1);
        self.active_alpha
    }

    pub fn active_alpha(&self) -> f64 {
        self.active_alpha
    }

    /// Maps `active_alpha` to a smooth compaction-trigger safety multiplier in `[0.78, 0.96]`:
    /// repeated under-predictions drive `active_alpha` downward -> tighter safety ratio (`0.78`),
    /// while well-calibrated sessions safely relax up to `0.96`.
    pub fn budget_safety_ratio(&self) -> f64 {
        let delta = self.active_alpha - self.target_alpha;
        (0.90 + 0.50 * delta).clamp(0.78, 0.96)
    }
}

// ─── 2. BOCPD (Bayesian Online Change-Point Detection) ───────────────────────

#[derive(Debug, Clone)]
struct NigSufficientStats {
    mu: f64,
    kappa: f64,
    alpha: f64,
    beta: f64,
}

impl Default for NigSufficientStats {
    fn default() -> Self {
        Self {
            mu: 0.0,
            kappa: 1.0,
            alpha: 1.0,
            beta: 1.0,
        }
    }
}

impl NigSufficientStats {
    /// Student-t predictive density `t_{2α}(x | μ, β(κ+1)/(ακ))` computed in log-space for stability.
    fn predictive_pdf(&self, x: f64) -> f64 {
        let df = 2.0 * self.alpha;
        let scale_sq = (self.beta * (self.kappa + 1.0) / (self.alpha * self.kappa)).max(1e-6);
        let z_sq = ((x - self.mu) * (x - self.mu)) / (df * scale_sq);
        let log_norm = log_gamma(0.5 * (df + 1.0))
            - log_gamma(0.5 * df)
            - 0.5 * (df * std::f64::consts::PI * scale_sq).ln();
        let log_kernel = -0.5 * (df + 1.0) * (1.0 + z_sq).ln();
        (log_norm + log_kernel).exp().max(1e-30)
    }

    fn update(&self, x: f64) -> Self {
        let kappa_n = self.kappa + 1.0;
        let mu_n = (self.kappa * self.mu + x) / kappa_n;
        let alpha_n = self.alpha + 0.5;
        let diff = x - self.mu;
        let beta_n = self.beta + 0.5 * (self.kappa * diff * diff) / kappa_n;
        Self {
            mu: mu_n,
            kappa: kappa_n,
            alpha: alpha_n,
            beta: beta_n.max(1e-6),
        }
    }
}

/// Lanczos approximation for `ln(Gamma(z))` (pure Rust, ~15-digit accuracy for `z > 0`).
fn log_gamma(z: f64) -> f64 {
    const COEFFS: [f64; 9] = [
        0.9999999999998099,
        676.5203681218851,
        -1259.1392167224028,
        771.3234287776531,
        -176.6150291621406,
        12.507343278686905,
        -0.13857109526572012,
        9.984369578019572e-6,
        1.5056327351493116e-7,
    ];
    let z_adj = z - 1.0;
    let mut x = COEFFS[0];
    for (idx, &c) in COEFFS.iter().enumerate().skip(1) {
        x += c / (z_adj + idx as f64);
    }
    let t = z_adj + 7.5;
    0.5 * (2.0 * std::f64::consts::PI).ln() + (z_adj + 0.5) * t.ln() - t + x.ln()
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BocpdObservation {
    pub map_run_length: usize,
    pub changepoint_prob: f64,
    pub regime_shifted: bool,
}

#[derive(Debug, Clone)]
pub struct BocpdChangePointDetector {
    hazard: f64,
    max_run: usize,
    run_probs: Vec<f64>,
    stats: Vec<NigSufficientStats>,
    observations: u64,
    last_obs: BocpdObservation,
}

impl Default for BocpdChangePointDetector {
    fn default() -> Self {
        Self::new(BOCPD_HAZARD_LAMBDA, BOCPD_MAX_RUN_LENGTH)
    }
}

impl BocpdChangePointDetector {
    pub fn new(hazard_lambda: f64, max_run: usize) -> Self {
        let hazard = (1.0 / hazard_lambda.max(2.0)).clamp(0.01, 0.5);
        Self {
            hazard,
            max_run: max_run.clamp(4, 128),
            run_probs: vec![1.0],
            stats: vec![NigSufficientStats::default()],
            observations: 0,
            last_obs: BocpdObservation::default(),
        }
    }

    /// Ingests a positive scalar observation (e.g., `ln(1 + prompt_tokens)`), updates the exact
    /// run-length posterior, and detects abrupt phase/regime transitions.
    pub fn update(&mut self, value: f64) -> BocpdObservation {
        let x = value.max(0.0).ln_1p();
        if self.observations == 0 {
            self.stats[0] = NigSufficientStats {
                mu: x,
                kappa: 1.0,
                alpha: 1.5,
                beta: 0.25,
            };
        }

        let k = self.run_probs.len();
        let mut pred_probs = Vec::with_capacity(k);
        for st in &self.stats {
            pred_probs.push(st.predictive_pdf(x));
        }

        let mut next_probs = vec![0.0f64; (k + 1).min(self.max_run)];
        let mut cp_mass = 0.0f64;
        for i in 0..k {
            let joint = self.run_probs[i] * pred_probs[i];
            cp_mass += joint * self.hazard;
            let grow_idx = i + 1;
            if grow_idx < next_probs.len() {
                next_probs[grow_idx] += joint * (1.0 - self.hazard);
            } else {
                let tail = next_probs.len() - 1;
                next_probs[tail] += joint * (1.0 - self.hazard);
            }
        }
        next_probs[0] = cp_mass;

        let total: f64 = next_probs.iter().sum();
        if total > f64::EPSILON {
            for p in &mut next_probs {
                *p /= total;
            }
        } else {
            next_probs.fill(0.0);
            next_probs[0] = 1.0;
        }

        // Advance conjugate sufficient statistics; index 0 gets fresh prior centered near recent scale
        let prior = NigSufficientStats {
            mu: self.stats[0].mu,
            kappa: 0.5,
            alpha: 1.5,
            beta: 0.25,
        };
        let mut next_stats = Vec::with_capacity(next_probs.len());
        next_stats.push(prior);
        for st in self.stats.iter().take(next_probs.len().saturating_sub(1)) {
            next_stats.push(st.update(x));
        }

        self.run_probs = next_probs;
        self.stats = next_stats;
        self.observations = self.observations.saturating_add(1);

        let map_run_length = self
            .run_probs
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map(|(idx, _)| idx)
            .unwrap_or(0);
        // Posterior mass concentrated on fresh run lengths `r <= 1` signals a regime shift
        let changepoint_prob = self
            .run_probs
            .iter()
            .take(2)
            .sum::<f64>()
            .clamp(0.0, 1.0);
        let regime_shifted = self.observations >= 4 && changepoint_prob >= BOCPD_CHANGEPOINT_THRESHOLD;

        let obs = BocpdObservation {
            map_run_length,
            changepoint_prob,
            regime_shifted,
        };
        self.last_obs = obs;
        obs
    }

    pub fn last_observation(&self) -> BocpdObservation {
        self.last_obs
    }
}

// ─── 3. Twilight Heavy-Hitter Cumulative-Mass Cutoff ─────────────────────────

/// Given descending relevance scores, computes the minimal prefix count to retain so cumulative
/// utility mass reaches `mass_threshold` (default `0.92`) while always preserving `min_keep`
/// items and trimming low-ratio tail noise (`score < min_tail_ratio * top_score`).
pub fn twilight_prune_count(
    descending_scores: &[f64],
    mass_threshold: f64,
    min_keep: usize,
    min_tail_ratio: f64,
) -> usize {
    let n = descending_scores.len();
    if n <= min_keep {
        return n;
    }
    let top = descending_scores[0].max(f64::EPSILON);
    let total_mass: f64 = descending_scores.iter().map(|&s| s.max(0.0)).sum();
    if total_mass <= f64::EPSILON {
        return min_keep.min(n);
    }

    let tau = mass_threshold.clamp(0.50, 0.995);
    let floor = top * min_tail_ratio.clamp(0.05, 0.95);
    let mut cumulative = 0.0f64;
    let mut keep = 0usize;

    for (idx, &s) in descending_scores.iter().enumerate() {
        let pos = s.max(0.0);
        if idx >= min_keep && ((cumulative / total_mass) >= tau || pos < floor) {
            break;
        }
        cumulative += pos;
        keep = idx + 1;
    }
    keep.clamp(min_keep.min(n), n)
}

/// Convenience helper using Zenko's declarative Twilight defaults (`0.92` mass, min 3 items).
pub fn twilight_prune_default(descending_scores: &[f64]) -> usize {
    twilight_prune_count(
        descending_scores,
        TWILIGHT_MASS_THRESHOLD,
        TWILIGHT_MIN_KEEP_ITEMS,
        TWILIGHT_MIN_TAIL_SCORE_RATIO,
    )
}

// ─── 4. AdaGReS Adaptive Greedy Redundancy-Penalized Selection ───────────────

#[inline]
fn jaccard_overlap(a: &BTreeSet<String>, b: &BTreeSet<String>) -> f64 {
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let inter = a.intersection(b).count() as f64;
    let union = (a.len() + b.len()) as f64 - inter;
    match union > 0.0 {
        true => inter / union,
        false => 0.0,
    }
}

/// Selects up to `limit` candidate indices maximizing adaptive marginal utility:
/// `marginal(i) = score(i) - λ(k) * max_{j ∈ S} jaccard(tokens(i), tokens(j))`
/// where `λ(k) = base_lambda * (1 + k / limit)` tightens diversity as the slate fills.
pub fn adagres_select_indices(
    scores: &[f64],
    token_sets: &[BTreeSet<String>],
    limit: usize,
    base_lambda: f64,
) -> Vec<usize> {
    let n = scores.len().min(token_sets.len());
    let cap = limit.min(n);
    if cap == 0 {
        return Vec::new();
    }
    let lambda0 = base_lambda.clamp(0.0, 1.0);
    let mut selected: Vec<usize> = Vec::with_capacity(cap);
    let mut used = vec![false; n];

    for step in 0..cap {
        let adaptive_lambda = lambda0 * (1.0 + (step as f64) / (cap as f64));
        let mut best_idx: Option<usize> = None;
        let mut best_val = f64::NEG_INFINITY;

        for idx in 0..n {
            if used[idx] {
                continue;
            }
            let max_sim = selected
                .iter()
                .map(|&sel| jaccard_overlap(&token_sets[idx], &token_sets[sel]))
                .fold(0.0f64, f64::max);
            let marginal = scores[idx] - adaptive_lambda * max_sim;
            if marginal > best_val {
                best_val = marginal;
                best_idx = Some(idx);
            }
        }
        let Some(chosen) = best_idx else {
            break;
        };
        used[chosen] = true;
        selected.push(chosen);
    }
    selected
}

/// Convenience wrapper using Zenko's declarative AdaGReS base redundancy penalty (`0.32`).
pub fn adagres_select_default(
    scores: &[f64],
    token_sets: &[BTreeSet<String>],
    limit: usize,
) -> Vec<usize> {
    adagres_select_indices(scores, token_sets, limit, ADAGRES_BASE_REDUNDANCY_LAMBDA)
}

// ─── 5. Wilson Score Upper Confidence Bound (Wilson-UCB) ─────────────────────

/// Closed-form Wilson upper confidence bound in `[0.0, 1.0]`.
/// Cold-start entities (`total == 0`) receive optimistic prior `0.85` so new tools/skills are
/// never permanently starved before accumulating evidence.
pub fn wilson_ucb_score(successes: f64, total: f64, z: f64) -> f64 {
    if total <= f64::EPSILON {
        return 0.85;
    }
    let p = (successes / total).clamp(0.0, 1.0);
    let z2 = z * z;
    let denom = 1.0 + z2 / total;
    let center = p + z2 / (2.0 * total);
    let radius = z * ((p * (1.0 - p) + z2 / (4.0 * total)) / total).max(0.0).sqrt();
    ((center + radius) / denom).clamp(0.0, 1.0)
}

pub fn wilson_ucb_90(successes: f64, total: f64) -> f64 {
    wilson_ucb_score(successes, total, WILSON_UCB_Z_90)
}

// ─── 6. Analytical Subagent Split ROI Gate (`EvaluateSubagentSplit`) ─────────

const ROLE_EXPANSION_MULTIPLIERS: &[(&str, f64)] = &[
    ("coder", 8.0),
    ("researcher", 7.0),
    ("explorer", 6.0),
    ("architect", 6.0),
    ("reviewer", 5.0),
    ("drafter", 4.5),
];

#[derive(Debug, Clone)]
pub struct SubagentSplitInputs<'a> {
    pub role_id: &'a str,
    pub goal: &'a str,
    pub context: Option<&'a str>,
    pub parent_context_tokens: usize,
    pub parent_context_window: usize,
    pub run_in_background: bool,
    pub worktree_requested: bool,
    pub fork_context: bool,
    pub has_output_schema: bool,
    pub cheaper_model_ratio: f64,
}

/// Evaluates whether delegating a subtask to an isolated subagent beats executing inline in the
/// parent session's warm KV prefix (zero LLM tokens, deterministic economics).
pub fn evaluate_subagent_split_analytical(inp: &SubagentSplitInputs<'_>) -> SubagentSplitEvaluation {
    let window = inp.parent_context_window.max(1) as f64;
    let parent_fill_ratio = ((inp.parent_context_tokens as f64) / window).clamp(0.0, 1.0);
    let cold_bootstrap_tokens = SUBAGENT_SPLIT_COLD_BOOTSTRAP_TOKENS
        + match inp.fork_context {
            true => SUBAGENT_SPLIT_FORK_OVERHEAD_TOKENS,
            false => 0,
        };

    let prompt_bytes = inp.goal.len() + inp.context.map_or(0, str::len);
    let prompt_tokens = prompt_bytes.div_ceil(4).max(60) as f64;
    let role_mult = ROLE_EXPANSION_MULTIPLIERS
        .iter()
        .find_map(|&(r, m)| match r == inp.role_id {
            true => Some(m),
            false => None,
        })
        .unwrap_or(6.0);
    let estimated_child_work_tokens = (prompt_tokens * role_mult).clamp(800.0, 32_000.0) as usize;

    let cost_ratio = inp.cheaper_model_ratio.clamp(0.10, 2.0);
    let pressure_penalty = 1.0 + 2.2 * (parent_fill_ratio - 0.45).max(0.0);
    let inline_marginal_cost_tokens = (estimated_child_work_tokens as f64) * pressure_penalty;
    let split_total_cost_tokens = ((cold_bootstrap_tokens + estimated_child_work_tokens) as f64)
        * cost_ratio
        + (SUBAGENT_SPLIT_RETURN_OVERHEAD_TOKENS as f64);
    let net_token_savings = inline_marginal_cost_tokens - split_total_cost_tokens;

    let (verdict, reason) = match () {
        _ if inp.run_in_background => (
            SubagentSplitVerdict::Approve,
            "Parallel background fan-out justifies cold subagent bootstrap.".into(),
        ),
        _ if inp.worktree_requested => (
            SubagentSplitVerdict::Approve,
            "Git worktree isolation requires a dedicated child subagent.".into(),
        ),
        _ if inp.has_output_schema => (
            SubagentSplitVerdict::Approve,
            "Strict structured `output_schema` contract benefits from isolated child execution."
                .into(),
        ),
        _ if cost_ratio <= 0.55 => (
            SubagentSplitVerdict::Approve,
            format!(
                "Cheaper specialist tier (cost ratio {:.2}x) yields net savings of {:.0} equiv tok.",
                cost_ratio, net_token_savings
            ),
        ),
        _ if parent_fill_ratio >= SUBAGENT_SPLIT_PRESSURE_APPROVE_RATIO => (
            SubagentSplitVerdict::Approve,
            format!(
                "High parent context fill ({:.0}%) makes isolated subagent offloading cheaper than compaction.",
                parent_fill_ratio * 100.0
            ),
        ),
        _ if net_token_savings >= -SUBAGENT_SPLIT_WASTE_THRESHOLD_TOKENS => (
            SubagentSplitVerdict::Approve,
            format!(
                "Analytical split ROI acceptable (net {:+.0} tok vs {:.0}% parent fill).",
                net_token_savings,
                parent_fill_ratio * 100.0
            ),
        ),
        _ => (
            SubagentSplitVerdict::InlinePreferred,
            format!(
                "Small synchronous `{}` subtask (~{} work tok) on a lightly loaded parent ({:.0}% fill) incurs ~{} tok cold bootstrap overhead (net {:.0} tok) — prefer executing inline unless isolation/parallelism is needed.",
                inp.role_id,
                estimated_child_work_tokens,
                parent_fill_ratio * 100.0,
                cold_bootstrap_tokens,
                net_token_savings
            ),
        ),
    };

    SubagentSplitEvaluation {
        verdict,
        parent_fill_ratio,
        cold_bootstrap_tokens,
        estimated_child_work_tokens,
        inline_marginal_cost_tokens,
        split_total_cost_tokens,
        net_token_savings,
        reason,
    }
}

// ─── 7. Rank-1 Incremental Woodbury Log-Det Diversity Selection (MemKernel) ──

/// Deterministic Rank-1 incremental Woodbury / Gram-Schmidt Log-Det selector (exact MemKernel
/// `mk_store.cpp` math): maximizes `sum log(1 + w_p * d_p^2)` while updating residual orthogonal
/// projections `d_p^2 <- max(0, d_p^2 - (v_p^T u_t)^2)` in `O(K * N * d)`.
pub fn woodbury_logdet_select_indices(scores: &[f64], vectors: &[Vec<f32>], k: usize) -> Vec<usize> {
    let n = scores.len().min(vectors.len());
    let cap = k.min(n);
    if cap == 0 {
        return Vec::new();
    }
    let dim = vectors.first().map(Vec::len).unwrap_or(0);
    if dim == 0 {
        return (0..cap).collect();
    }

    let s_max = scores
        .iter()
        .take(n)
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let weights: Vec<f64> = scores
        .iter()
        .take(n)
        .map(|&s| {
            let scaled = ((s - s_max) / LOGDET_TAU.max(1e-6)).clamp(-40.0, 0.0);
            LOGDET_GAMMA * scaled.exp()
        })
        .collect();

    // Pre-normalize dense candidate vectors to unit L2 norm in f64 for numerical stability.
    let unit_vecs: Vec<Vec<f64>> = vectors
        .iter()
        .take(n)
        .map(|v| {
            let norm = v
                .iter()
                .take(dim)
                .map(|&x| f64::from(x) * f64::from(x))
                .sum::<f64>()
                .sqrt();
            match norm > 1e-12 {
                true => v.iter().take(dim).map(|&x| f64::from(x) / norm).collect(),
                false => vec![0.0; dim],
            }
        })
        .collect();

    let mut d2: Vec<f64> = unit_vecs
        .iter()
        .map(|v| {
            let sq: f64 = v.iter().map(|&x| x * x).sum();
            match sq > 1e-12 {
                true => 1.0,
                false => 0.5,
            }
        })
        .collect();
    let mut selected = vec![false; n];
    let mut picked = Vec::with_capacity(cap);
    let mut u_basis: Vec<Vec<f64>> = Vec::with_capacity(cap);

    for _ in 0..cap {
        let mut best_idx: Option<usize> = None;
        let mut best_gain = f64::NEG_INFINITY;
        for i in 0..n {
            if selected[i] {
                continue;
            }
            let gain = (1.0 + weights[i] * d2[i]).ln();
            let better = match best_idx {
                None => true,
                Some(prev) => {
                    gain > best_gain + 1e-12
                        || ((gain - best_gain).abs() <= 1e-12 && scores[i] > scores[prev])
                }
            };
            if better {
                best_gain = gain;
                best_idx = Some(i);
            }
        }
        let Some(p) = best_idx else {
            break;
        };
        selected[p] = true;
        picked.push(p);

        // Exact Rank-1 Woodbury update: r = v_p - sum_{m < t} (u_m^T v_p) u_m
        let vp = &unit_vecs[p];
        let mut r = vp.clone();
        for um in &u_basis {
            let dot: f64 = um.iter().zip(vp.iter()).map(|(a, b)| a * b).sum();
            if dot.abs() > 1e-12 {
                for (ri, &umi) in r.iter_mut().zip(um.iter()) {
                    *ri -= dot * umi;
                }
            }
        }
        let denom = 1.0 + weights[p] * d2[p];
        if denom > 1e-12 {
            let scale = (weights[p] / denom).sqrt();
            let u_t: Vec<f64> = r.into_iter().map(|x| x * scale).collect();
            for i in 0..n {
                if !selected[i] {
                    let proj: f64 = unit_vecs[i]
                        .iter()
                        .zip(u_t.iter())
                        .map(|(a, b)| a * b)
                        .sum();
                    d2[i] = (d2[i] - proj * proj).max(0.0);
                }
            }
            u_basis.push(u_t);
        }
    }

    picked
}

/// Scales Tier-3 tail context budget proportionally for small local `n_ctx` (`4k–16k`) windows
/// while preserving the full `CONTEXT_TAIL_MAX_TOKENS` (`4_000`) cap on large cloud windows.
pub fn compute_effective_tail_budget(context_window: usize) -> usize {
    if context_window == 0 {
        return CONTEXT_TAIL_MAX_TOKENS;
    }
    let proportional = ((context_window as f64) * CONTEXT_TAIL_LOCAL_MAX_RATIO).round() as usize;
    proportional.clamp(CONTEXT_TAIL_MIN_TOKENS, CONTEXT_TAIL_MAX_TOKENS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dtaci_tightens_safety_ratio_on_miscoverage_and_relaxes_when_calibrated() {
        let mut ctrl = DtAciController::default();
        let initial = ctrl.budget_safety_ratio();
        for _ in 0..8 {
            ctrl.update(true);
        }
        let tightened = ctrl.budget_safety_ratio();
        assert!(
            tightened < initial,
            "repeated miscoverage must tighten safety ratio: init={initial}, tight={tightened}"
        );

        for _ in 0..30 {
            ctrl.update(false);
        }
        let relaxed = ctrl.budget_safety_ratio();
        assert!(
            relaxed > tightened,
            "calibrated turns must relax safety ratio: tight={tightened}, relax={relaxed}"
        );
    }

    #[test]
    fn bocpd_detects_abrupt_token_burn_regime_shift() {
        let mut det = BocpdChangePointDetector::default();
        // Stable steady regime around ~1_200 tokens
        for v in [1200.0, 1240.0, 1180.0, 1220.0, 1210.0, 1190.0, 1230.0, 1205.0] {
            let obs = det.update(v);
            assert!(obs.changepoint_prob.is_finite());
        }
        let calm = det.last_observation();
        assert!(calm.map_run_length >= 3, "calm={calm:?}");

        // Abrupt 40x token spike triggers regime shift detection
        let spike = det.update(55_000.0);
        assert!(
            spike.changepoint_prob > calm.changepoint_prob && spike.regime_shifted,
            "calm={calm:?}, spike={spike:?}"
        );
    }

    #[test]
    fn twilight_and_adagres_prune_noise_tail_and_suppress_redundant_duplicates() {
        let scores = [0.95, 0.90, 0.85, 0.20, 0.12, 0.05];
        assert_eq!(twilight_prune_default(&scores), 3);

        let mk_set = |words: &[&str]| -> BTreeSet<String> {
            words.iter().map(|s| s.to_string()).collect()
        };
        let cand_scores = [0.95, 0.93, 0.82];
        let cand_tokens = [
            mk_set(&["sqlite", "wal", "journal", "cache"]),
            mk_set(&["sqlite", "wal", "journal", "cache"]), // exact duplicate of 0
            mk_set(&["fastcdc", "gear", "chunk", "delta"]), // complementary topic
        ];
        let picked = adagres_select_default(&cand_scores, &cand_tokens, 2);
        assert_eq!(picked, vec![0, 2], "AdaGReS should prefer diverse #2 over duplicate #1");
    }

    #[test]
    fn wilson_ucb_and_subagent_split_gate_behave_analytically() {
        let cold = wilson_ucb_90(0.0, 0.0);
        let proven_good = wilson_ucb_90(19.0, 20.0);
        let proven_bad = wilson_ucb_90(1.0, 20.0);
        assert!(proven_good > cold && cold > proven_bad);

        // Tiny sync inherit spawn on nearly empty parent -> InlinePreferred
        let tiny = evaluate_subagent_split_analytical(&SubagentSplitInputs {
            role_id: "explorer",
            goal: "Find line number of foo",
            context: None,
            parent_context_tokens: 4_000,
            parent_context_window: 128_000,
            run_in_background: false,
            worktree_requested: false,
            fork_context: false,
            has_output_schema: false,
            cheaper_model_ratio: 1.0,
        });
        assert_eq!(tiny.verdict, SubagentSplitVerdict::InlinePreferred);

        // High-fill parent or parallel background fan-out -> Approve
        let hot_parent = evaluate_subagent_split_analytical(&SubagentSplitInputs {
            role_id: "coder",
            goal: "Refactor storage module",
            context: None,
            parent_context_tokens: 96_000,
            parent_context_window: 128_000,
            run_in_background: false,
            worktree_requested: false,
            fork_context: false,
            has_output_schema: false,
            cheaper_model_ratio: 1.0,
        });
        assert_eq!(hot_parent.verdict, SubagentSplitVerdict::Approve);
    }

    #[test]
    fn woodbury_logdet_diversifies_redundant_vectors_and_tail_budget_scales_for_local_n_ctx() {
        // Items 0 and 1 are identical embeddings (score 0.95 & 0.93); item 2 is orthogonal (score 0.88).
        let scores = vec![0.95, 0.93, 0.88];
        let vecs = vec![
            vec![1.0, 0.0, 0.0, 0.0],
            vec![1.0, 0.0, 0.0, 0.0],
            vec![0.0, 1.0, 0.0, 0.0],
        ];
        let picked = woodbury_logdet_select_indices(&scores, &vecs, 2);
        assert_eq!(
            picked,
            vec![0, 2],
            "Woodbury Log-Det must pick orthogonal #2 ahead of collinear duplicate #1"
        );

        assert_eq!(compute_effective_tail_budget(128_000), CONTEXT_TAIL_MAX_TOKENS);
        assert_eq!(compute_effective_tail_budget(8_192), 1_802);
        assert_eq!(compute_effective_tail_budget(4_096), 901);
        assert_eq!(compute_effective_tail_budget(1_024), CONTEXT_TAIL_MIN_TOKENS);
    }
}
