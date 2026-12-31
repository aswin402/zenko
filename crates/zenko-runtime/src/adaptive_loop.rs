//! Zero-LLM Adaptive Self-Correcting Loop Engine (Reflexion ASI + Failure Case Auto-Recall +
//! Deterministic Strategy-Shift Escalation + Model-Tier Scaffolding Rails).
//!
//! Pure Rust, zero regex, zero `.unwrap()` in production paths, zero `/commands`:
//! 1. Extracts crisp **Actionable Side Information (ASI)** from failing tool output.
//! 2. Immediately recalls verified `MemoryKind::Case` / `MemoryKind::Feedback` fixes from SQLite
//!    before the LLM wastes retries guessing.
//! 3. Escalates deterministic `RecoveryStrategy` (`DirectFix -> WidenContext -> DecomposeAndVerify`)
//!    when identical normalized failure signatures repeat.
//! 4. Tracks every recalled `zenko://` URI during a turn so end-of-turn outcome telemetry feeds
//!    back into `context_outcomes` and `context_relations` edge weights.

use serde_json::Value;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use zenko_core::{
    ADAPTIVE_LOOP_CASE_MIN_SCORE, ADAPTIVE_LOOP_DECOMPOSE_STRIKE_THRESHOLD,
    ADAPTIVE_LOOP_MAX_FAILURE_CASES, ADAPTIVE_LOOP_WIDEN_STRIKE_THRESHOLD,
    CASE_MINER_MAX_SYMPTOM_CHARS, CASE_MINER_MIN_SYMPTOM_CHARS, CONTEXT_URI_SCHEME,
    FAILURE_DIAGNOSTIC_PRIORITY_MARKERS, FNV1A_OFFSET_BASIS, FNV1A_PRIME,
    MODEL_BOOSTER_DIET_CORE_TOOLS, MemoryEntry, MemoryKind, RecoveryStrategy, ToolSpec,
    compact_preview,
};
use zenko_memory::{SqliteStore, filter_query_terms, project_scope_for_workspace};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailureAsi {
    pub tool_name: String,
    pub target_label: String,
    pub diagnostic_line: String,
    pub signature_hash: u64,
    pub query: String,
}

#[derive(Debug, Clone)]
pub struct AdaptiveRecoveryAction {
    pub strategy: RecoveryStrategy,
    pub strikes: u32,
    pub matched_cases: Vec<MemoryEntry>,
    pub hint_xml: String,
    pub detail: String,
}

#[derive(Debug, Clone, Default)]
pub struct AdaptiveLoopState {
    signature_strikes: HashMap<u64, u32>,
    shown_case_ids: BTreeSet<String>,
    recalled_context_uris: BTreeSet<String>,
    pub interventions: u32,
}

/// Computes a deterministic digit-normalized FNV-1a fingerprint so identical errors on shifting
/// line numbers / PIDs / timestamps collapse to the exact same failure signature (zero regex).
pub fn fingerprint_diagnostic(tool_name: &str, target_label: &str, diagnostic_line: &str) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    let mut feed = |s: &str| {
        let mut prev_digit = false;
        let mut prev_space = false;
        for b in s.bytes() {
            let lower = b.to_ascii_lowercase();
            let norm = match lower {
                b'0'..=b'9' => {
                    if prev_digit {
                        continue;
                    }
                    prev_digit = true;
                    prev_space = false;
                    b'#'
                }
                b' ' | b'\t' | b'\r' | b'\n' => {
                    if prev_space {
                        continue;
                    }
                    prev_space = true;
                    prev_digit = false;
                    b' '
                }
                other => {
                    prev_digit = false;
                    prev_space = false;
                    other
                }
            };
            hash ^= u64::from(norm);
            hash = hash.wrapping_mul(FNV1A_PRIME);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(FNV1A_PRIME);
    };
    feed(tool_name);
    feed(target_label);
    feed(diagnostic_line);
    hash
}

fn extract_target_label(args: &Value) -> String {
    for key in ["command", "path", "file_path", "target", "url", "uri", "slug"] {
        if let Some(raw) = args
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return match key {
                "command" => compact_preview(
                    &raw.split_whitespace().take(3).collect::<Vec<_>>().join(" "),
                    48,
                ),
                _ => compact_preview(raw, 64),
            };
        }
    }
    "tool".to_string()
}

fn score_diagnostic_line(lower: &str) -> i32 {
    let specific = zenko_core::FAILURE_DIAGNOSTIC_SPECIFIC_MARKERS
        .iter()
        .filter(|(m, _)| lower.contains(m))
        .map(|(_, w)| *w)
        .max()
        .unwrap_or(0);
    let base = match specific > 0 {
        true => specific,
        false => match FAILURE_DIAGNOSTIC_PRIORITY_MARKERS
            .iter()
            .any(|m| lower.contains(m))
        {
            true => 1,
            false => 0,
        },
    };
    if base == 0 {
        return 0;
    }
    let is_wrapper = zenko_core::FAILURE_DIAGNOSTIC_WRAPPER_MARKERS
        .iter()
        .any(|m| lower.contains(m));
    match is_wrapper {
        true => (base - 2).max(1),
        false => base,
    }
}

pub fn extract_failure_asi(tool_name: &str, args: &Value, output: &str) -> Option<FailureAsi> {
    let mut fallback: Option<&str> = None;
    let mut best: Option<(&str, i32)> = None;
    for raw in output.lines() {
        let trimmed = raw.trim();
        if trimmed.len() < CASE_MINER_MIN_SYMPTOM_CHARS {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        let score = score_diagnostic_line(&lower);
        if score > 0 && best.is_none_or(|(_, prev)| score > prev) {
            best = Some((trimmed, score));
            if score >= 5 {
                break;
            }
        }
        if fallback.is_none() {
            fallback = Some(trimmed);
        }
    }
    let line = best.map(|(s, _)| s).or(fallback)?;
    let diagnostic_line = compact_preview(line, CASE_MINER_MAX_SYMPTOM_CHARS);
    let target_label = extract_target_label(args);
    let signature_hash = fingerprint_diagnostic(tool_name, &target_label, &diagnostic_line);
    let combined = format!("{target_label} {diagnostic_line}");
    let query = filter_query_terms(&combined)
        .into_iter()
        .take(8)
        .collect::<Vec<_>>()
        .join(" ");
    Some(FailureAsi {
        tool_name: tool_name.to_string(),
        target_label,
        diagnostic_line,
        signature_hash,
        query,
    })
}

fn strategy_for_strikes(strikes: u32) -> RecoveryStrategy {
    match strikes {
        s if s >= ADAPTIVE_LOOP_DECOMPOSE_STRIKE_THRESHOLD => RecoveryStrategy::DecomposeAndVerify,
        s if s >= ADAPTIVE_LOOP_WIDEN_STRIKE_THRESHOLD => RecoveryStrategy::WidenContext,
        _ => RecoveryStrategy::DirectFix,
    }
}

/// Unified capacity signal for tight-window step-by-step scaffolding rails:
/// purely driven by context capacity (never hardcoded model-name or SLM/LLM substrings).
pub fn should_use_compact_model_rails(_model_id: &str, context_window: u64) -> bool {
    context_window <= 32_768
}

/// Active Universal Model Booster profile resolved continuously from context window size
/// and Bayesian Beta-Binomial SQLite `model_reliability` friction (zero hardcoded vendor lists,
/// zero binary SLM-vs-LLM stereotyping).
#[derive(Debug, Clone, PartialEq)]
pub struct ModelBoosterProfile {
    pub compact_rails: bool,
    pub schema_diet: bool,
    pub empirical_high_friction: bool,
    pub friction_score: f64,
    pub schema_budget_tokens: usize,
    pub detail: Option<String>,
}

/// Computes continuous Beta-Binomial smoothed empirical friction in `[0.0, 1.0]` for
/// `(provider_kind, model_id, task_kind)`. Brand-new models start at `0.0` (never stereotyped);
/// observed tool errors, JSON coercions, and failed turns smoothly raise friction.
pub fn compute_beta_binomial_friction(
    store: &SqliteStore,
    provider_kind: &str,
    model_id: &str,
    task_kind: &str,
) -> f64 {
    let Ok(Some(rec)) = store.get_model_reliability(provider_kind, model_id, task_kind) else {
        return 0.0;
    };
    if rec.turns_total == 0 && rec.tool_calls == 0 {
        return 0.0;
    }
    let call_denom = rec.tool_calls as f64 + zenko_core::TOOL_BUDGET_PRIOR_CALLS;
    let turn_denom = rec.turns_total as f64 + zenko_core::TOOL_BUDGET_PRIOR_TURNS;
    let err_rate = rec.tool_errors as f64 / call_denom;
    let coerce_rate = rec.json_coercions as f64 / call_denom;
    let failed_turns = rec.turns_total.saturating_sub(rec.turns_passed) as f64;
    let fail_rate = failed_turns / turn_denom;
    (0.45 * err_rate + 0.30 * coerce_rate + 0.25 * fail_rate).clamp(0.0, 1.0)
}

/// Computes the Goldilocks upfront tool-schema token budget as a smooth function of context
/// window size and empirical friction:
/// 1. Base capacity scales with `context_window * TOOL_BUDGET_CONTEXT_FRACTION`, clamped to
///    `[TOOL_BUDGET_MIN_TOKENS, TOOL_BUDGET_MAX_TOKENS]` so huge windows never bloat schemas.
/// 2. Empirical Beta-Binomial friction `f ∈ [0, 1]` attenuates that bounded cap cleanly even
///    on 128k–1M context models, bounded below by `TOOL_BUDGET_MIN_TOKENS`.
pub fn compute_goldilocks_schema_budget(context_window: u64, friction: f64) -> usize {
    let f = friction.clamp(0.0, 1.0);
    let base_cap = ((context_window as f64) * zenko_core::TOOL_BUDGET_CONTEXT_FRACTION).clamp(
        zenko_core::TOOL_BUDGET_MIN_TOKENS as f64,
        zenko_core::TOOL_BUDGET_MAX_TOKENS as f64,
    );
    let attenuated = base_cap * (1.0 - zenko_core::TOOL_BUDGET_FRICTION_DAMPING * f);
    attenuated
        .round()
        .max(zenko_core::TOOL_BUDGET_MIN_TOKENS as f64) as usize
}

fn tool_utility_prior(name: &str) -> f64 {
    zenko_core::TOOL_UTILITY_PRIORS
        .iter()
        .find_map(|&(tool, weight)| match tool == name {
            true => Some(weight),
            false => None,
        })
        .unwrap_or(zenko_core::TOOL_UTILITY_DEFAULT_PRIOR)
}

/// Computes the continuous Bayesian empirical utility posterior for an optional tool in a repo:
/// combines the declarative prior `TOOL_UTILITY_PRIORS[name]` with log-smoothed call frequency
/// and exponential idle-prompt recency decay from SQLite `repo_tool_usage`.
/// Cold-start tools (no history row) evaluate identically to their static prior (`mult == 1.0`).
pub fn compute_empirical_tool_utility(
    name: &str,
    usage: Option<&zenko_core::RepoToolUsage>,
) -> f64 {
    let prior = tool_utility_prior(name);
    let Some(u) = usage else {
        return prior;
    };
    let ln_calls = (1.0 + u.call_count as f64).ln();
    let freq_boost = ln_calls / (ln_calls + zenko_core::TOOL_UTILITY_EMPIRICAL_HALF_LIFE_LOG);
    let recency = (-(u.prompts_since_used as f64) / zenko_core::TOOL_UTILITY_IDLE_DECAY_PROMPTS).exp();
    // Wilson-UCB exploration term prevents small-sample starvation while converging cleanly
    let wilson = crate::control_math::wilson_ucb_90(
        u.call_count as f64,
        u.call_count as f64 + u.prompts_since_used as f64,
    );
    let mult = (zenko_core::TOOL_UTILITY_EMPIRICAL_MIN_MULT
        + zenko_core::TOOL_UTILITY_RECENCY_WEIGHT * (0.85 * recency + 0.15 * wilson)
        + zenko_core::TOOL_UTILITY_FREQ_WEIGHT * freq_boost * (0.5 + 0.5 * recency))
        .clamp(
            zenko_core::TOOL_UTILITY_EMPIRICAL_MIN_MULT,
            zenko_core::TOOL_UTILITY_EMPIRICAL_MAX_MULT,
        );
    prior * mult
}

/// Computes the ZMode-aware Goldilocks upfront tool-schema token budget, cleanly capping
/// `compute_goldilocks_schema_budget` by `find_zmode(zmode).tool_schema_budget_cap` so `High`
/// and `Ultra` ZModes deliver genuinely compact upfront tool bundles.
pub fn compute_goldilocks_schema_budget_for_zmode(
    context_window: u64,
    friction: f64,
    zmode: zenko_core::ZMode,
) -> usize {
    let base = compute_goldilocks_schema_budget(context_window, friction);
    let cap = zenko_core::find_zmode(zmode)
        .tool_schema_budget_cap
        .max(zenko_core::TOOL_BUDGET_MIN_TOKENS);
    base.min(cap)
}

/// Computes the continuous local-compact tool-schema token budget (`420..=1,600` tok) for
/// tight-window (`<=32K`) local GGUF / Ollama models, replacing the `1,800` cloud floor so
/// 350M–9B models stay fast and sharp on CPU.
pub fn compute_local_compact_schema_budget(context_window: u64, friction: f64) -> usize {
    let f = friction.clamp(0.0, 1.0);
    let base_cap = ((context_window as f64) * zenko_core::LOCAL_COMPACT_BUDGET_FRACTION).clamp(
        zenko_core::LOCAL_COMPACT_BUDGET_MIN_TOKENS as f64,
        zenko_core::LOCAL_COMPACT_BUDGET_MAX_TOKENS as f64,
    );
    let attenuated = base_cap * (1.0 - zenko_core::TOOL_BUDGET_FRICTION_DAMPING * f);
    attenuated
        .round()
        .max(zenko_core::LOCAL_COMPACT_BUDGET_MIN_TOKENS as f64) as usize
}

/// Declaratively resolves the active `LocalToolProfile` for a turn (zero hardcoding, pure match):
/// - Explicit per-turn override (`--profile` / `TurnOptions`) wins when non-`Auto`.
/// - Per-runtime launcher config (`LocalModelRuntimeConfig::tool_profile`) wins next when non-`Auto`.
/// - Under `Auto`, activates `CompactNative` for local-free tight-window (`<=32K`) or empirically
///   high-friction local models (disabled when structured `output_schema` or subagent mode needs
///   standard full prompts), keeping cloud/large-context models untouched (`Native`).
pub fn resolve_effective_local_tool_profile(
    explicit_override: Option<zenko_core::LocalToolProfile>,
    runtime_entry: Option<&zenko_core::LocalModelRuntimeConfig>,
    is_local_free: bool,
    context_window: u64,
    booster: &ModelBoosterProfile,
    has_output_schema: bool,
) -> zenko_core::LocalToolProfile {
    use zenko_core::LocalToolProfile;
    if let Some(ov) = explicit_override
        && ov != LocalToolProfile::Auto
    {
        return ov;
    }
    if let Some(entry) = runtime_entry
        && entry.tool_profile != LocalToolProfile::Auto
    {
        return entry.tool_profile;
    }
    match (
        is_local_free,
        has_output_schema,
        context_window <= zenko_core::LOCAL_COMPACT_CONTEXT_THRESHOLD
            || booster.empirical_high_friction,
    ) {
        (true, false, true) => LocalToolProfile::CompactNative,
        _ => LocalToolProfile::Native,
    }
}

/// Evaluates the unified continuous Goldilocks tool-budget & scaffolding profile from context
/// capacity and empirical SQLite `model_reliability` telemetry.
pub fn evaluate_model_booster_profile(
    store: &SqliteStore,
    provider_kind: &str,
    model_id: &str,
    task_kind: &str,
    context_window: u64,
) -> ModelBoosterProfile {
    evaluate_model_booster_profile_for_zmode(
        store,
        provider_kind,
        model_id,
        task_kind,
        context_window,
        zenko_core::ZMode::Lite,
    )
}

/// ZMode-aware variant of `evaluate_model_booster_profile`.
pub fn evaluate_model_booster_profile_for_zmode(
    store: &SqliteStore,
    provider_kind: &str,
    model_id: &str,
    task_kind: &str,
    context_window: u64,
    zmode: zenko_core::ZMode,
) -> ModelBoosterProfile {
    let empirical_high_friction = store.is_model_high_friction(provider_kind, model_id, task_kind);
    let friction_score =
        compute_beta_binomial_friction(store, provider_kind, model_id, task_kind);
    let schema_budget_tokens =
        compute_goldilocks_schema_budget_for_zmode(context_window, friction_score, zmode);
    let compact_rails = should_use_compact_model_rails(model_id, context_window)
        || empirical_high_friction
        || friction_score >= zenko_core::TOOL_BUDGET_SCAFFOLD_FRICTION_THRESHOLD;
    let small_context = context_window <= 32_768;
    let schema_diet = small_context
        || empirical_high_friction
        || schema_budget_tokens < zenko_core::TOOL_BUDGET_MAX_TOKENS;
    let detail = match (empirical_high_friction, small_context) {
        (true, true) => Some(format!(
            "Goldilocks Tool Budget: {} tok (friction={:.2}, <=32k context)",
            schema_budget_tokens, friction_score
        )),
        (true, false) => Some(format!(
            "Goldilocks Tool Budget: {} tok (empirical friction={:.2})",
            schema_budget_tokens, friction_score
        )),
        (false, true) => Some(format!(
            "Goldilocks Tool Budget: {} tok (<=32k context)",
            schema_budget_tokens
        )),
        (false, false) => None,
    };
    ModelBoosterProfile {
        compact_rails,
        schema_diet,
        empirical_high_friction,
        friction_score,
        schema_budget_tokens,
        detail,
    }
}

/// Utility-per-token density knapsack selector (cold-start wrapper using static priors only).
pub fn compute_knapsack_tool_demotions<F>(
    eager_specs: &[ToolSpec],
    activated_deferred: &BTreeSet<String>,
    budget_tokens: usize,
    token_estimator: F,
) -> BTreeSet<String>
where
    F: Fn(&ToolSpec) -> usize,
{
    compute_knapsack_tool_demotions_with_usage(
        eager_specs,
        activated_deferred,
        &[],
        budget_tokens,
        token_estimator,
    )
}

fn embed_tool_spec_for_knapsack(spec: &ToolSpec) -> [f32; zenko_core::TOOL_HYBRID_EMBED_DIM] {
    let raw = format!("{} {}", spec.name, spec.description);
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_ascii_alphanumeric())
        .map(|s| s.to_ascii_lowercase())
        .filter(|s| s.len() >= 2)
        .collect();
    zenko_tools::hybrid_search::embed_tokens_256(&tokens).0
}

#[inline]
fn cosine_sim_256(
    a: &[f32; zenko_core::TOOL_HYBRID_EMBED_DIM],
    b: &[f32; zenko_core::TOOL_HYBRID_EMBED_DIM],
) -> f64 {
    let mut dot = 0.0f64;
    for i in 0..zenko_core::TOOL_HYBRID_EMBED_DIM {
        dot += (a[i] as f64) * (b[i] as f64);
    }
    dot.max(0.0)
}

fn knapsack_excess_entropy(utilities: &[f64]) -> f64 {
    if utilities.len() <= 1 {
        return 0.0;
    }
    let max_u = utilities
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    let temp = zenko_core::TOOL_KNAPSACK_ENTROPY_TEMP.max(0.05);
    let weights: Vec<f64> = utilities
        .iter()
        .map(|&u| ((u - max_u) / temp).exp())
        .collect();
    let sum: f64 = weights.iter().sum();
    if sum <= 1e-12 {
        return 0.0;
    }
    let entropy: f64 = weights
        .iter()
        .map(|&w| {
            let p = w / sum;
            match p > 1e-12 {
                true => -p * p.ln(),
                false => 0.0,
            }
        })
        .sum();
    (entropy - zenko_core::TOOL_KNAPSACK_ENTROPY_CAP).max(0.0)
}

/// Jevons-Invariant Submodular Empirical Utility Knapsack Selector:
/// 1. Always retains the Orthogonal Core invariants (`MODEL_BOOSTER_DIET_CORE_TOOLS`), any
///    `activated_deferred`, and any tool with `manually_pinned == true` in `repo_usage`.
/// 2. Iteratively selects optional eager tools maximizing net marginal gain:
///    `u(t) - lambda_card (Jevons cognitive tax) - gamma * sibling_confusion(t, S) - delta * ΔH_excess(S)`
///    normalized by token footprint, with deterministic name tie-breaking so `tools[]` stays
///    100% KV-cache-stable across turns and never packs low-value distractor clones even when
///    schemas are compressed.
/// 3. Overflow or negative-marginal-gain optional tools are demoted into
///    `SessionToolScope.demoted_tools` (100% discoverable via `tool_search` & `invoke_tool`).
pub fn compute_knapsack_tool_demotions_with_usage<F>(
    eager_specs: &[ToolSpec],
    activated_deferred: &BTreeSet<String>,
    repo_usage: &[zenko_core::RepoToolUsage],
    budget_tokens: usize,
    token_estimator: F,
) -> BTreeSet<String>
where
    F: Fn(&ToolSpec) -> usize,
{
    let usage_by_name: HashMap<&str, &zenko_core::RepoToolUsage> = repo_usage
        .iter()
        .map(|u| (u.tool_name.as_str(), u))
        .collect();
    let mut used_tokens = 0usize;
    let mut kept_embeds: Vec<[f32; zenko_core::TOOL_HYBRID_EMBED_DIM]> = Vec::new();
    let mut kept_utilities: Vec<f64> = Vec::new();
    let mut optional: Vec<(&ToolSpec, usize, f64, [f32; zenko_core::TOOL_HYBRID_EMBED_DIM])> =
        Vec::new();

    for spec in eager_specs {
        let tok = token_estimator(spec).max(1);
        let usage = usage_by_name.get(spec.name.as_str()).copied();
        let utility = compute_empirical_tool_utility(&spec.name, usage);
        let emb = embed_tool_spec_for_knapsack(spec);
        let is_pinned = MODEL_BOOSTER_DIET_CORE_TOOLS.contains(&spec.name.as_str())
            || activated_deferred.contains(&spec.name)
            || usage.is_some_and(|u| u.manually_pinned);
        if is_pinned {
            used_tokens = used_tokens.saturating_add(tok);
            kept_embeds.push(emb);
            kept_utilities.push(utility);
        } else {
            optional.push((spec, tok, utility, emb));
        }
    }

    let mut chosen = vec![false; optional.len()];
    let mut cur_excess_entropy = knapsack_excess_entropy(&kept_utilities);

    loop {
        let mut best: Option<(usize, f64, f64)> = None;
        for (idx, (spec, tok, utility, emb)) in optional.iter().enumerate() {
            if chosen[idx] || used_tokens.saturating_add(*tok) > budget_tokens {
                continue;
            }
            let confusion: f64 = kept_embeds
                .iter()
                .map(|ke| (cosine_sim_256(emb, ke) - zenko_core::TOOL_KNAPSACK_CONFUSION_THRESHOLD).max(0.0))
                .sum();
            let mut next_utils = kept_utilities.clone();
            next_utils.push(*utility);
            let next_excess_entropy = knapsack_excess_entropy(&next_utils);
            let delta_entropy = (next_excess_entropy - cur_excess_entropy).max(0.0);

            let marginal = *utility
                - zenko_core::TOOL_KNAPSACK_JEVONS_CARD_PENALTY
                - zenko_core::TOOL_KNAPSACK_CONFUSION_PENALTY * confusion
                - zenko_core::TOOL_KNAPSACK_ENTROPY_PENALTY * delta_entropy;
            if marginal <= 0.0 {
                continue;
            }
            let density = marginal / (*tok as f64);
            let is_better = match best {
                None => true,
                Some((best_idx, best_density, _)) => match density.total_cmp(&best_density) {
                    std::cmp::Ordering::Greater => true,
                    std::cmp::Ordering::Equal => spec.name < optional[best_idx].0.name,
                    std::cmp::Ordering::Less => false,
                },
            };
            if is_better {
                best = Some((idx, density, next_excess_entropy));
            }
        }

        match best {
            Some((idx, _, next_excess_entropy)) => {
                chosen[idx] = true;
                used_tokens = used_tokens.saturating_add(optional[idx].1);
                kept_embeds.push(optional[idx].3);
                kept_utilities.push(optional[idx].2);
                cur_excess_entropy = next_excess_entropy;
            }
            None => break,
        }
    }

    let mut demoted = BTreeSet::new();
    for (idx, (spec, _, _, _)) in optional.into_iter().enumerate() {
        if !chosen[idx] {
            demoted.insert(spec.name.clone());
        }
    }
    demoted
}

/// Computes non-core eager tool names to demote into the compact deferred catalog when Adaptive
/// Tool-Schema Diet is active — keeping essential core tools (`MODEL_BOOSTER_DIET_CORE_TOOLS`)
/// and explicitly activated tools eager while all other tools stay callable via `invoke_tool`.
pub fn compute_schema_diet_demotions(
    eager_specs: &[ToolSpec],
    activated_deferred: &BTreeSet<String>,
) -> BTreeSet<String> {
    eager_specs
        .iter()
        .filter(|spec| {
            !MODEL_BOOSTER_DIET_CORE_TOOLS.contains(&spec.name.as_str())
                && !activated_deferred.contains(&spec.name)
        })
        .map(|spec| spec.name.clone())
        .collect()
}

impl AdaptiveLoopState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a `zenko://` context URI touched/recalled during this turn for end-of-turn
    /// closed-loop outcome reinforcement in `context_outcomes`.
    pub fn track_recalled_uri(&mut self, uri: impl Into<String>) {
        let u = uri.into();
        let trimmed = u.trim();
        if trimmed
            .get(..CONTEXT_URI_SCHEME.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(CONTEXT_URI_SCHEME))
        {
            self.recalled_context_uris.insert(trimmed.to_string());
        }
    }

    pub fn recalled_uris(&self) -> &BTreeSet<String> {
        &self.recalled_context_uris
    }

    /// Evaluates a failing tool call: extracts ASI, auto-recalls verified `Case`/`Feedback`
    /// memories, escalates `RecoveryStrategy` on repeat strikes, and returns an actionable hint
    /// when a rescue case, strategy shift, or compact-model rail applies.
    pub fn on_tool_failure(
        &mut self,
        store: &SqliteStore,
        workspace_dir: &Path,
        tool_name: &str,
        args: &Value,
        output: &str,
        compact_model_rails: bool,
    ) -> Option<AdaptiveRecoveryAction> {
        let asi = extract_failure_asi(tool_name, args, output)?;
        let strikes = {
            let entry = self.signature_strikes.entry(asi.signature_hash).or_insert(0);
            *entry = entry.saturating_add(1);
            *entry
        };
        let strategy = strategy_for_strikes(strikes);

        let lower_out = output.to_ascii_lowercase();
        let is_readonly_not_found = tool_name == zenko_core::TOOL_READ_FILE
            && (lower_out.contains("not found")
                || lower_out.contains("no such file")
                || lower_out.contains("does not exist"));
        let is_landlock_gui_block = tool_name == zenko_core::TOOL_SHELL_EXEC
            && zenko_core::LANDLOCK_GUI_SANDBOX_MARKERS
                .iter()
                .any(|m| lower_out.contains(m));

        let mut matched_cases: Vec<MemoryEntry> = Vec::new();
        if !asi.query.trim().is_empty() {
            let proj_scope = project_scope_for_workspace(workspace_dir);
            let query_terms = filter_query_terms(&asi.diagnostic_line);
            let min_overlap = match query_terms.len() {
                0 => 0,
                1 => 1,
                _ => 2,
            };
            if let Ok(hits) = store.search_memory_hybrid(
                &asi.query,
                Some(&proj_scope),
                true,
                Some(workspace_dir),
                8,
            ) {
                for h in hits {
                    if matched_cases.len() >= ADAPTIVE_LOOP_MAX_FAILURE_CASES {
                        break;
                    }
                    let kind = MemoryKind::from_str_loose(&h.entry.kind);
                    let is_fix_kind = matches!(kind, MemoryKind::Case | MemoryKind::Feedback);
                    let hay = format!("{} {}", h.entry.title, h.entry.content).to_ascii_lowercase();
                    let overlap_count = query_terms
                        .iter()
                        .filter(|t| hay.contains(t.as_str()))
                        .count();
                    let has_diag_overlap = min_overlap > 0 && overlap_count >= min_overlap;
                    if !is_fix_kind
                        || !has_diag_overlap
                        || h.score < ADAPTIVE_LOOP_CASE_MIN_SCORE
                        || !self.shown_case_ids.insert(h.entry.id.clone())
                    {
                        continue;
                    }
                    self.track_recalled_uri(format!("{CONTEXT_URI_SCHEME}memories/{}", h.entry.id));
                    matched_cases.push(h.entry);
                }
            }
        }

        let should_emit = is_landlock_gui_block
            || !matched_cases.is_empty()
            || strategy != RecoveryStrategy::DirectFix
            || (compact_model_rails && !is_readonly_not_found);
        if !should_emit {
            return None;
        }

        self.interventions = self.interventions.saturating_add(1);
        let mut body = format!(
            "<adaptive_recovery_hint strategy=\"{}\" strikes=\"{strikes}\" target=\"{}\">\n\
             diagnostic: {}\n\
             guidance: {}",
            strategy.as_str(),
            asi.target_label,
            asi.diagnostic_line,
            strategy.guidance(),
        );
        if is_landlock_gui_block {
            body.push_str(
                "\nsandbox_hint: GUI desktop apps cannot write to `/run/user` or dconf/tray sockets inside Landlock-sandboxed `shell_exec`. Launch desktop GUI apps via `invoke_tool(tool=\"desktop_open\", args={\"app_id\":\"<id>\",\"target\":\"<real_disk_path>\",\"detach\":true})` instead of `shell_exec`.",
            );
        }
        if compact_model_rails {
            body.push_str("\nscaffolding_rail: Apply ONE targeted fix for the diagnostic line above, then immediately re-run the exact failing verification check before making unrelated edits.");
        }
        if !matched_cases.is_empty() {
            body.push_str("\nverified_past_cases (inspect full entry via `read_file(path=\"zenko://memories/<id>\", mode=\"l2\")`):");
            for c in &matched_cases {
                body.push_str(&format!(
                    "\n  - `{}memories/{}` [{}] {}: {}",
                    CONTEXT_URI_SCHEME,
                    c.id,
                    c.kind,
                    compact_preview(&c.title, 72),
                    compact_preview(&c.content, 180)
                ));
            }
        }
        body.push_str("\n</adaptive_recovery_hint>");

        let detail = match matched_cases.is_empty() {
            true => format!(
                "Strategy shift -> {} (strike #{strikes} on `{}`)",
                strategy.as_str(),
                asi.target_label
            ),
            false => format!(
                "Auto-recalled {} verified case(s) + {} (strike #{strikes} on `{}`)",
                matched_cases.len(),
                strategy.as_str(),
                asi.target_label
            ),
        };

        Some(AdaptiveRecoveryAction {
            strategy,
            strikes,
            matched_cases,
            hint_xml: body,
            detail,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn adaptive_loop_auto_recalls_verified_cases_dedups_and_escalates_strategy() {
        let dir = std::env::temp_dir().join(format!("zenko_adaptive_loop_{}", zenko_core::new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let store = SqliteStore::open(dir.join("test.db")).expect("open");
        let scope = project_scope_for_workspace(&dir);

        let saved = store
            .upsert_memory_dedup_with_secrets(
                &scope,
                MemoryKind::Case.as_str(),
                "Case: cargo check fix in lib.rs",
                "Symptom: error[E0603]: module `turn` is private in crate::runtime.\nTouched Files: crates/zenko-runtime/src/runtime/mod.rs\nVerified Fix: mark `pub(crate) mod turn;`.",
                1.4,
                None,
                None,
                false,
                &[],
            )
            .expect("seed case");

        let mut loop_state = AdaptiveLoopState::new();
        let args = json!({ "command": "cargo check --workspace" });

        // Strike 1: immediately recalls matching verified Case (even on frontier model without compact rails)
        let a1 = loop_state
            .on_tool_failure(
                &store,
                &dir,
                zenko_core::TOOL_SHELL_EXEC,
                &args,
                "Compiling zenko-runtime\nerror[E0603]: module `turn` is private at line 224\naborting",
                false,
            )
            .expect("strike 1 should recall verified case");
        assert_eq!(a1.strategy, RecoveryStrategy::DirectFix);
        assert_eq!(a1.strikes, 1);
        assert_eq!(a1.matched_cases.len(), 1);
        assert_eq!(a1.matched_cases[0].id, saved.entry.id);
        assert!(a1.hint_xml.contains(&saved.entry.id));
        assert!(
            loop_state
                .recalled_uris()
                .contains(&format!("{CONTEXT_URI_SCHEME}memories/{}", saved.entry.id))
        );

        // Strike 2 with shifted line number (digit-normalized fingerprint matches!) -> WidenContext, case not spammed again
        let a2 = loop_state
            .on_tool_failure(
                &store,
                &dir,
                zenko_core::TOOL_SHELL_EXEC,
                &args,
                "Compiling zenko-runtime\nerror[E0603]: module `turn` is private at line 319\naborting",
                false,
            )
            .expect("strike 2 escalates to WidenContext");
        assert_eq!(a2.strategy, RecoveryStrategy::WidenContext);
        assert_eq!(a2.strikes, 2);
        assert!(a2.matched_cases.is_empty(), "same case must not spam twice in one turn");

        // Strike 3 -> DecomposeAndVerify
        let a3 = loop_state
            .on_tool_failure(
                &store,
                &dir,
                zenko_core::TOOL_SHELL_EXEC,
                &args,
                "error[E0603]: module `turn` is private at line 402",
                true,
            )
            .expect("strike 3 escalates to DecomposeAndVerify");
        assert_eq!(a3.strategy, RecoveryStrategy::DecomposeAndVerify);
        assert_eq!(a3.strikes, 3);
        assert!(a3.hint_xml.contains("scaffolding_rail:"));

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn model_booster_profile_triggers_schema_diet_on_empirical_friction_or_small_context() {
        let dir = std::env::temp_dir().join(format!("zenko_booster_prof_{}", zenko_core::new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let store = SqliteStore::open(dir.join("test.db")).expect("open");

        let clean = evaluate_model_booster_profile(
            &store,
            "openrouter",
            "acme/frontier-coder",
            "orchestrated",
            128_000,
        );
        assert!(!clean.compact_rails);
        assert!(!clean.schema_diet);
        assert!(!clean.empirical_high_friction);

        // Seed empirical high coercion + error friction for an arbitrary large-context model
        for _ in 0..3 {
            let _ = store.record_model_turn_reliability(&zenko_core::ModelTurnObservation {
                provider_kind: "openrouter".into(),
                model_id: "acme/frontier-coder".into(),
                task_kind: "orchestrated".into(),
                passed: false,
                tool_calls: 4,
                tool_errors: 2,
                json_coercions: 2,
                adaptive_retries: 1,
                escalations: 0,
            });
        }
        let boosted = evaluate_model_booster_profile(
            &store,
            "openrouter",
            "acme/frontier-coder",
            "orchestrated",
            128_000,
        );
        assert!(boosted.empirical_high_friction);
        assert!(boosted.compact_rails);
        assert!(boosted.schema_diet);
        assert!(boosted.detail.is_some());

        let specs = vec![
            ToolSpec {
                name: "read_file".into(),
                description: String::new(),
                parameters: json!({}),
                risk: zenko_core::RiskLevel::Safe,
            },
            ToolSpec {
                name: "web_search".into(),
                description: String::new(),
                parameters: json!({}),
                risk: zenko_core::RiskLevel::Safe,
            },
            ToolSpec {
                name: "zbrowser".into(),
                description: String::new(),
                parameters: json!({}),
                risk: zenko_core::RiskLevel::Moderate,
            },
        ];
        let mut activated = BTreeSet::new();
        activated.insert("web_search".to_string());
        let demoted = compute_schema_diet_demotions(&specs, &activated);
        assert!(!demoted.contains("read_file"));
        assert!(!demoted.contains("web_search"));
        assert!(demoted.contains("zbrowser"));

        // Continuous Goldilocks schema budget + utility-density knapsack
        let low_ctx_budget = compute_goldilocks_schema_budget(16_384, 0.0);
        let mid_ctx_budget = compute_goldilocks_schema_budget(64_000, 0.0);
        let high_ctx_budget = compute_goldilocks_schema_budget(200_000, 0.0);
        let high_friction_budget = compute_goldilocks_schema_budget(64_000, 0.6);
        let high_ctx_friction_budget = compute_goldilocks_schema_budget(200_000, 0.6);
        assert!(low_ctx_budget <= mid_ctx_budget && mid_ctx_budget <= high_ctx_budget);
        assert!(high_friction_budget < mid_ctx_budget);
        assert!(
            high_ctx_friction_budget < high_ctx_budget,
            "empirical friction must attenuate budget even on 200k-context models"
        );
        assert!(boosted.friction_score > 0.25);

        let knap_specs = vec![
            ToolSpec { name: "read_file".into(), description: String::new(), parameters: json!({}), risk: zenko_core::RiskLevel::Safe },
            ToolSpec { name: "batch_tools".into(), description: String::new(), parameters: json!({}), risk: zenko_core::RiskLevel::Safe },
            ToolSpec { name: "skill_view".into(), description: String::new(), parameters: json!({}), risk: zenko_core::RiskLevel::Safe },
            ToolSpec { name: "spawn_agent".into(), description: String::new(), parameters: json!({}), risk: zenko_core::RiskLevel::Moderate },
        ];
        // Tight budget (700 tok): core tools (`read_file`=300 + `batch_tools`=200 = 500) + high-density `skill_view`(150) fit; heavy `spawn_agent`(900) demotes!
        let knap_demoted = compute_knapsack_tool_demotions(&knap_specs, &BTreeSet::new(), 700, |s| match s.name.as_str() {
            "read_file" => 300,
            "batch_tools" => 200,
            "skill_view" => 150,
            "spawn_agent" => 900,
            _ => 100,
        });
        assert!(!knap_demoted.contains("read_file"));
        assert!(!knap_demoted.contains("batch_tools"), "batch_tools must stay in Orthogonal Core");
        assert!(!knap_demoted.contains("skill_view"), "high-density skill_view fits budget");
        assert!(knap_demoted.contains("spawn_agent"), "heavy spawn_agent demotes cleanly");

        // Empirical Bayesian tool-utility posterior: active tool overtakes dormant tool of equal
        // schema cost, manually pinned tool never demotes, and cold-start equals static prior.
        let now = chrono::Utc::now();
        let make_usage = |name: &str, calls: u64, idle: u32, pinned: bool| zenko_core::RepoToolUsage {
            repo_scope: "repo".into(),
            tool_name: name.into(),
            call_count: calls,
            prompts_since_used: idle,
            sessions_observed: 3,
            estimated_schema_tokens: 200,
            pruned_to_deferred: false,
            manually_pinned: pinned,
            last_used_at: (calls > 0).then_some(now),
            updated_at: now,
        };
        let u_cold = compute_empirical_tool_utility("zpowers", None);
        let u_hot = compute_empirical_tool_utility("zpowers", Some(&make_usage("zpowers", 20, 0, false)));
        let u_stale = compute_empirical_tool_utility("zpowers", Some(&make_usage("zpowers", 0, 25, false)));
        assert!((u_cold - 1.05).abs() < 1e-6);
        assert!(u_hot > u_cold, "frequently used tool must gain utility: hot={u_hot} cold={u_cold}");
        assert!(u_stale < u_cold, "dormant tool must decay: stale={u_stale} cold={u_cold}");

        let emp_specs = vec![
            ToolSpec { name: "read_file".into(), description: String::new(), parameters: json!({}), risk: zenko_core::RiskLevel::Safe },
            ToolSpec { name: "tool_alpha".into(), description: String::new(), parameters: json!({}), risk: zenko_core::RiskLevel::Safe },
            ToolSpec { name: "tool_beta".into(), description: String::new(), parameters: json!({}), risk: zenko_core::RiskLevel::Safe },
            ToolSpec { name: "tool_pinned".into(), description: String::new(), parameters: json!({}), risk: zenko_core::RiskLevel::Safe },
        ];
        let usage_rows = vec![
            make_usage("tool_alpha", 0, 30, false),
            make_usage("tool_beta", 18, 0, false),
            make_usage("tool_pinned", 0, 50, true),
        ];
        // Budget = 600: read_file(200) + tool_pinned(200) = 400 pinned; only ONE of alpha(200)/beta(200) fits -> hot beta wins!
        let emp_demoted = compute_knapsack_tool_demotions_with_usage(
            &emp_specs,
            &BTreeSet::new(),
            &usage_rows,
            600,
            |_| 200,
        );
        assert!(!emp_demoted.contains("tool_pinned"), "manually pinned tool must never demote");
        assert!(!emp_demoted.contains("tool_beta"), "active empirical tool must win budget slot");
        assert!(emp_demoted.contains("tool_alpha"), "dormant tool must yield budget slot");

        // ZMode-aware Goldilocks budget: monotonic tightening (Ultra <= High <= Balanced <= Lite)
        let b_lite = compute_goldilocks_schema_budget_for_zmode(200_000, 0.0, zenko_core::ZMode::Lite);
        let b_bal = compute_goldilocks_schema_budget_for_zmode(200_000, 0.0, zenko_core::ZMode::Balanced);
        let b_high = compute_goldilocks_schema_budget_for_zmode(200_000, 0.0, zenko_core::ZMode::High);
        let b_ultra = compute_goldilocks_schema_budget_for_zmode(200_000, 0.0, zenko_core::ZMode::Ultra);
        assert!(b_ultra <= b_high && b_high <= b_bal && b_bal <= b_lite);
        assert_eq!(b_ultra, zenko_core::ZMODE_ULTRA_TOOL_SCHEMA_BUDGET_CAP);
        assert_eq!(b_lite, zenko_core::ZMODE_LITE_TOOL_SCHEMA_BUDGET_CAP);

        // Diagnostic specificity: root `error[E0308]` beats earlier generic wrapper `error: could not compile`
        let cargo_out = "error: could not compile `zenko-runtime` due to 1 previous error\nerror[E0308]: mismatched types in src/turn.rs:42\n";
        let asi = extract_failure_asi(
            zenko_core::TOOL_SHELL_EXEC,
            &json!({ "command": "cargo check" }),
            cargo_out,
        )
        .expect("asi");
        assert!(
            asi.diagnostic_line.contains("error[E0308]"),
            "root diagnostic must beat wrapper line: {}",
            asi.diagnostic_line
        );

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn jevons_knapsack_demotes_redundant_sibling_clones_and_keeps_distinct_tools() {
        let specs = vec![
            ToolSpec {
                name: "read_file".into(),
                description: "Read local file contents from workspace".into(),
                parameters: json!({}),
                risk: zenko_core::RiskLevel::Safe,
            },
            ToolSpec {
                name: "read_file_clone_a".into(),
                description: "Read local file contents from workspace mirror".into(),
                parameters: json!({}),
                risk: zenko_core::RiskLevel::Safe,
            },
            ToolSpec {
                name: "postgres_query".into(),
                description: "Execute SQL select queries against PostgreSQL database tables".into(),
                parameters: json!({}),
                risk: zenko_core::RiskLevel::Safe,
            },
        ];
        // Even with a tight budget for only 1 optional tool, distinct `postgres_query` beats
        // the redundant `read_file_clone_a` sibling due to pairwise confusion penalty!
        let demoted = compute_knapsack_tool_demotions_with_usage(
            &specs,
            &BTreeSet::new(),
            &[],
            400,
            |_| 200,
        );
        assert!(!demoted.contains("postgres_query"));
        assert!(demoted.contains("read_file_clone_a"));
    }

    #[test]
    fn landlock_gui_sandbox_failure_emits_explicit_desktop_open_sandbox_hint() {
        let dir = std::env::temp_dir().join(format!("zenko_sandbox_hint_{}", zenko_core::new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let store = SqliteStore::open(dir.join("test.db")).expect("open");
        let scope = project_scope_for_workspace(&dir);
        let _ = store
            .upsert_memory_dedup_with_secrets(
                &scope,
                MemoryKind::Feedback.as_str(),
                "ZData-only file policy",
                "Only use zdata tools for CSV analytics files.",
                1.4,
                None,
                None,
                false,
                &[],
            )
            .expect("seed unrelated feedback");
        let mut loop_state = AdaptiveLoopState::new();
        let args = json!({ "command": "/home/aswin/.local/bin/zuno" });
        let out = "dconf-CRITICAL: unable to create file '/run/user/1000/dconf/user': Permission denied\nthread 'main' panicked at tray icon error";

        let action = loop_state
            .on_tool_failure(&store, &dir, zenko_core::TOOL_SHELL_EXEC, &args, out, false)
            .expect("action");
        assert!(
            action.matched_cases.is_empty(),
            "unrelated single-word feedback memory must not fire on GUI Landlock error: {:?}",
            action.matched_cases
        );
        assert!(
            action.hint_xml.contains("sandbox_hint:")
                && action.hint_xml.contains(zenko_core::TOOL_DESKTOP_OPEN),
            "GUI Landlock failure must redirect immediately to desktop_open: {}",
            action.hint_xml
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn local_tool_profile_resolves_compact_for_tight_local_and_honors_overrides() {
        use zenko_core::LocalToolProfile;
        let clean_booster = ModelBoosterProfile {
            compact_rails: true,
            schema_diet: true,
            empirical_high_friction: false,
            friction_score: 0.0,
            schema_budget_tokens: 1_800,
            detail: None,
        };
        assert_eq!(
            resolve_effective_local_tool_profile(None, None, true, 32_768, &clean_booster, false),
            LocalToolProfile::CompactNative
        );
        assert_eq!(
            resolve_effective_local_tool_profile(None, None, false, 128_000, &clean_booster, false),
            LocalToolProfile::Native
        );
        assert_eq!(
            resolve_effective_local_tool_profile(
                Some(LocalToolProfile::CompactTscgGbnf),
                None,
                true,
                32_768,
                &clean_booster,
                false
            ),
            LocalToolProfile::CompactTscgGbnf
        );
        assert_eq!(
            resolve_effective_local_tool_profile(
                Some(LocalToolProfile::Native),
                None,
                true,
                16_384,
                &clean_booster,
                false
            ),
            LocalToolProfile::Native
        );
        let b_16k = compute_local_compact_schema_budget(16_384, 0.0);
        let b_16k_fric = compute_local_compact_schema_budget(16_384, 0.8);
        assert!((420..=1_600).contains(&b_16k));
        assert!(b_16k_fric < b_16k && b_16k_fric >= 420);
    }
}
