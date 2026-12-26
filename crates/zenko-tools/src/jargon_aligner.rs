//! Integrity-gated Online Metric-Learning & OOV-IDF Org-Jargon Aligner.
//!
//! Powered by `tool-lattice`'s `OnlineToolAligner` math (pure Rust, zero external crates):
//! - Learns zero-overlap org slang/acronyms (`"zephyr" -> mcp__k8s__rollout_restart`) in 1 trace
//!   with OOV-IDF dominance (`<= 0.94`) and symmetric hard-negative suppression (`>= -0.32`),
//!   WITHOUT mutating static base embeddings (0.0 pp catastrophic forgetting).
//! - Maintains per-tool EMA query centroids, margin bias, and diagonal Mahalanobis metric weights
//!   `w ∈ [0.5, 2.5]^256` updated via closed-form triplet-hinge subgradients on verified outcomes.
//! - **Integrity Gate:** refuses to learn from untrusted/tainted tool outputs.
//! - **Cold-Start Invariant:** returns exact `0.0` boosts when `total_updates == 0`.
//! - **Durable Persistence:** serializes centroids + diagonal metric weights to compact JSON for
//!   SQLite `kv_state` survival across daemon restarts.

use crate::hybrid_search::{
    embed_tokens_256, light_stem, normalize_query_literals, tokenize_ascii_alnum,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::RwLock;
use zenko_core::{
    TOOL_BM25_STOPWORDS, TOOL_HYBRID_EMBED_DIM, TOOL_JARGON_CENTROID_MAX_BOOST,
    TOOL_JARGON_CENTROID_MIN_SAMPLES, TOOL_JARGON_EMA_ALPHA, TOOL_JARGON_HARD_NEG_PENALTY_CAP,
    TOOL_JARGON_HARD_NEG_UNIT_PENALTY, TOOL_JARGON_MAX_BOOST, TOOL_JARGON_MAX_TERMS,
    TOOL_JARGON_METRIC_LR, TOOL_JARGON_METRIC_MAX_WEIGHT, TOOL_JARGON_METRIC_MIN_WEIGHT,
    TOOL_JARGON_MIN_PRECISION, TOOL_JARGON_MIN_SUPPORT, TOOL_JARGON_MIN_TOKEN_LEN,
    TOOL_JARGON_NEGATIVE_REPEL_LR, TOOL_JARGON_OOV_DOMINANCE_MAX_BOOST, TOOL_JARGON_TRIPLET_MARGIN,
    TOOL_NEGATION_CUES, ToolJargonAliasRecord,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JargonOutcomeTrust {
    /// Derived from a user-authored prompt/query and verified tool invocation.
    VerifiedTrusted,
    /// Derived from untrusted external web/MCP content (poisoning risk -> strictly blocked).
    UntrustedTainted,
}

#[derive(Debug, Clone, Copy, Default)]
struct AliasCounter {
    pos: u32,
    neg: u32,
}

impl AliasCounter {
    #[inline]
    fn precision(&self) -> f64 {
        let total = self.pos.saturating_add(self.neg);
        match total {
            0 => 0.0,
            n => self.pos as f64 / n as f64,
        }
    }
}

#[derive(Debug, Clone)]
struct ToolCentroid {
    vec: [f32; TOOL_HYBRID_EMBED_DIM],
    samples: u32,
    failures: u32,
    margin_bias: f32,
}

#[derive(Debug)]
struct AlignerInner {
    /// OOV stem -> (tool_name -> precision counter)
    aliases: HashMap<String, HashMap<String, AliasCounter>>,
    /// Per-tool EMA centroid + failure counter + margin bias
    centroids: HashMap<String, ToolCentroid>,
    /// Diagonal Mahalanobis metric weights in `[0.5, 2.5]^256`
    metric_weights: [f32; TOOL_HYBRID_EMBED_DIM],
    total_updates: u64,
}

impl Default for AlignerInner {
    fn default() -> Self {
        Self {
            aliases: HashMap::new(),
            centroids: HashMap::new(),
            metric_weights: [1.0f32; TOOL_HYBRID_EMBED_DIM],
            total_updates: 0,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedCentroid {
    vec: Vec<f32>,
    samples: u32,
    #[serde(default)]
    failures: u32,
    #[serde(default)]
    margin_bias: f32,
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedMetricState {
    metric_weights: Vec<f32>,
    centroids: BTreeMap<String, PersistedCentroid>,
    total_updates: u64,
}

#[inline]
fn normalize_vec_256(v: &mut [f32; TOOL_HYBRID_EMBED_DIM]) {
    let mut norm_sq = 0.0f32;
    for x in v.iter() {
        norm_sq += x * x;
    }
    if norm_sq > 1e-12 {
        let inv = norm_sq.sqrt().recip();
        for x in v.iter_mut() {
            *x *= inv;
        }
    }
}

#[inline]
fn weighted_cosine_256(
    weights: &[f32; TOOL_HYBRID_EMBED_DIM],
    a: &[f32; TOOL_HYBRID_EMBED_DIM],
    b: &[f32; TOOL_HYBRID_EMBED_DIM],
) -> f32 {
    let mut dot = 0.0f32;
    let mut na = 0.0f32;
    let mut nb = 0.0f32;
    for i in 0..TOOL_HYBRID_EMBED_DIM {
        let wa = weights[i] * a[i];
        dot += wa * b[i];
        na += wa * wa;
        nb += b[i] * b[i];
    }
    let denom = (na * nb).sqrt();
    match denom > 1e-12 {
        true => (dot / denom).clamp(-1.0, 1.0),
        false => 0.0,
    }
}

#[derive(Debug, Default)]
pub struct JargonAligner {
    inner: RwLock<AlignerInner>,
}

impl JargonAligner {
    pub fn new() -> Self {
        Self::default()
    }

    /// Extracts out-of-vocabulary informative stems from `raw_query` relative to `known_vocab`.
    fn extract_oov_stems(raw_query: &str, known_vocab: &HashSet<String>) -> Vec<String> {
        let normalized = normalize_query_literals(raw_query);
        let tokens = tokenize_ascii_alnum(&normalized);
        let mut out = Vec::new();
        for tok in tokens {
            if tok.len() < TOOL_JARGON_MIN_TOKEN_LEN
                || tok.bytes().all(|b| b.is_ascii_digit())
                || TOOL_BM25_STOPWORDS.contains(&tok.as_str())
                || TOOL_NEGATION_CUES.contains(&tok.as_str())
            {
                continue;
            }
            let stem = light_stem(&tok);
            if !known_vocab.contains(&tok)
                && !known_vocab.contains(&stem)
                && !out.iter().any(|existing| existing == &stem)
            {
                out.push(stem);
            }
        }
        out
    }

    /// Hydrates persisted verified OOV-IDF aliases loaded from SQLite on runtime startup.
    pub fn hydrate_from_records(&self, records: &[ToolJargonAliasRecord]) {
        if let Ok(mut guard) = self.inner.write() {
            for rec in records {
                if rec.stem.is_empty() || rec.tool_name.is_empty() {
                    continue;
                }
                let entry = guard
                    .aliases
                    .entry(rec.stem.clone())
                    .or_default()
                    .entry(rec.tool_name.clone())
                    .or_default();
                entry.pos = entry.pos.max(rec.pos);
                entry.neg = entry.neg.max(rec.neg);
                if rec.pos > 0 {
                    guard.total_updates = guard.total_updates.saturating_add(rec.pos as u64);
                }
            }
        }
    }

    /// Exports learned diagonal metric weights and per-tool centroids as compact JSON for SQLite `kv_state`.
    pub fn export_metric_state_json(&self) -> Option<String> {
        let guard = self.inner.read().ok()?;
        if guard.centroids.is_empty() && guard.total_updates == 0 {
            return None;
        }
        let centroids: BTreeMap<String, PersistedCentroid> = guard
            .centroids
            .iter()
            .map(|(k, c)| {
                (
                    k.clone(),
                    PersistedCentroid {
                        vec: c.vec.to_vec(),
                        samples: c.samples,
                        failures: c.failures,
                        margin_bias: c.margin_bias,
                    },
                )
            })
            .collect();
        let state = PersistedMetricState {
            metric_weights: guard.metric_weights.to_vec(),
            centroids,
            total_updates: guard.total_updates,
        };
        serde_json::to_string(&state).ok()
    }

    /// Hydrates persisted diagonal metric weights and per-tool centroids from SQLite `kv_state`.
    pub fn import_metric_state_json(&self, raw: &str) -> bool {
        let Ok(state) = serde_json::from_str::<PersistedMetricState>(raw) else {
            return false;
        };
        if state.metric_weights.len() != TOOL_HYBRID_EMBED_DIM {
            return false;
        }
        let Ok(mut guard) = self.inner.write() else {
            return false;
        };
        for (i, w) in state.metric_weights.into_iter().enumerate() {
            if w.is_finite() {
                guard.metric_weights[i] =
                    w.clamp(TOOL_JARGON_METRIC_MIN_WEIGHT, TOOL_JARGON_METRIC_MAX_WEIGHT);
            }
        }
        for (tool_name, pc) in state.centroids {
            if pc.vec.len() != TOOL_HYBRID_EMBED_DIM || tool_name.is_empty() {
                continue;
            }
            let mut arr = [0.0f32; TOOL_HYBRID_EMBED_DIM];
            arr.copy_from_slice(&pc.vec);
            normalize_vec_256(&mut arr);
            guard.centroids.insert(
                tool_name,
                ToolCentroid {
                    vec: arr,
                    samples: pc.samples,
                    failures: pc.failures,
                    margin_bias: pc.margin_bias.clamp(-0.15, 0.14),
                },
            );
        }
        guard.total_updates = guard.total_updates.max(state.total_updates);
        true
    }

    /// Records an outcome ONLY when `trust == VerifiedTrusted`, returning `true` if updated.
    pub fn record_verified_outcome(
        &self,
        raw_query: &str,
        tool_name: &str,
        succeeded: bool,
        trust: JargonOutcomeTrust,
        known_vocab: &HashSet<String>,
    ) -> bool {
        let (updated, _) = self.record_verified_outcome_with_hard_negatives(
            raw_query,
            tool_name,
            &[],
            succeeded,
            trust,
            known_vocab,
        );
        updated
    }

    /// Like `record_verified_outcome`, returning modified `ToolJargonAliasRecord` rows.
    pub fn record_verified_outcome_with_deltas(
        &self,
        raw_query: &str,
        tool_name: &str,
        succeeded: bool,
        trust: JargonOutcomeTrust,
        known_vocab: &HashSet<String>,
    ) -> (bool, Vec<ToolJargonAliasRecord>) {
        self.record_verified_outcome_with_hard_negatives(
            raw_query,
            tool_name,
            &[],
            succeeded,
            trust,
            known_vocab,
        )
    }

    /// Full closed-form triplet-hinge metric-learning + OOV alias update:
    /// - When `succeeded == true`: pulls `tool_name`'s centroid toward `q`, applies triplet-hinge
    ///   repulsion + diagonal metric weight updates against `hard_negatives` (unselected siblings
    ///   from the same search), and reinforces OOV aliases.
    /// - When `succeeded == false`: repels `tool_name`'s centroid, lowers `margin_bias`, and
    ///   increments `neg` counters for OOV stems so broken/misrouted tools lose boost cleanly.
    pub fn record_verified_outcome_with_hard_negatives(
        &self,
        raw_query: &str,
        tool_name: &str,
        hard_negatives: &[String],
        succeeded: bool,
        trust: JargonOutcomeTrust,
        known_vocab: &HashSet<String>,
    ) -> (bool, Vec<ToolJargonAliasRecord>) {
        if trust != JargonOutcomeTrust::VerifiedTrusted {
            return (false, Vec::new());
        }
        let oov_stems = Self::extract_oov_stems(raw_query, known_vocab);
        let normalized = normalize_query_literals(raw_query);
        let query_tokens: Vec<String> = tokenize_ascii_alnum(&normalized)
            .into_iter()
            .filter(|t| !TOOL_BM25_STOPWORDS.contains(&t.as_str()))
            .collect();
        if oov_stems.is_empty() && query_tokens.is_empty() {
            return (false, Vec::new());
        }
        let (q_embed, _) = embed_tokens_256(&query_tokens);

        let Ok(mut guard) = self.inner.write() else {
            return (false, Vec::new());
        };

        let now = Utc::now();
        let mut dirty: Vec<ToolJargonAliasRecord> = Vec::new();

        if !succeeded {
            for stem in &oov_stems {
                if let Some(tool_map) = guard.aliases.get_mut(stem) {
                    let target = tool_map.entry(tool_name.to_string()).or_default();
                    target.neg = target.neg.saturating_add(1);
                    dirty.push(ToolJargonAliasRecord {
                        stem: stem.clone(),
                        tool_name: tool_name.to_string(),
                        pos: target.pos,
                        neg: target.neg,
                        updated_at: now,
                    });
                }
            }
            if let Some(centroid) = guard.centroids.get_mut(tool_name) {
                for i in 0..TOOL_HYBRID_EMBED_DIM {
                    centroid.vec[i] -= TOOL_JARGON_NEGATIVE_REPEL_LR * q_embed[i];
                }
                normalize_vec_256(&mut centroid.vec);
                centroid.failures = centroid.failures.saturating_add(1);
                centroid.margin_bias = (centroid.margin_bias - 0.04).clamp(-0.15, 0.14);
                guard.total_updates = guard.total_updates.saturating_add(1);
                return (true, dirty);
            }
            return (!dirty.is_empty(), dirty);
        }

        // Positive verified outcome: update OOV aliases (evicting lowest-support if capped)
        for stem in &oov_stems {
            if !guard.aliases.contains_key(stem) && guard.aliases.len() >= TOOL_JARGON_MAX_TERMS {
                if let Some(evict_key) = guard
                    .aliases
                    .iter()
                    .min_by_key(|(_, tools)| {
                        tools.values().map(|c| c.pos.saturating_add(c.neg)).sum::<u32>()
                    })
                    .map(|(k, _)| k.clone())
                {
                    guard.aliases.remove(&evict_key);
                }
            }
            let tool_map = guard.aliases.entry(stem.clone()).or_default();
            for (other_tool, counter) in tool_map.iter_mut() {
                if other_tool != tool_name {
                    counter.neg = counter.neg.saturating_add(1);
                    dirty.push(ToolJargonAliasRecord {
                        stem: stem.clone(),
                        tool_name: other_tool.clone(),
                        pos: counter.pos,
                        neg: counter.neg,
                        updated_at: now,
                    });
                }
            }
            for neg_tool in hard_negatives {
                if neg_tool == tool_name || neg_tool.is_empty() {
                    continue;
                }
                let neg_counter = tool_map.entry(neg_tool.clone()).or_default();
                neg_counter.neg = neg_counter.neg.saturating_add(1);
                dirty.push(ToolJargonAliasRecord {
                    stem: stem.clone(),
                    tool_name: neg_tool.clone(),
                    pos: neg_counter.pos,
                    neg: neg_counter.neg,
                    updated_at: now,
                });
            }
            let target = tool_map.entry(tool_name.to_string()).or_default();
            target.pos = target.pos.saturating_add(1);
            dirty.push(ToolJargonAliasRecord {
                stem: stem.clone(),
                tool_name: tool_name.to_string(),
                pos: target.pos,
                neg: target.neg,
                updated_at: now,
            });
        }

        // Decaying EMA pull on positive tool centroid
        let pos_vec = {
            let centroid = guard
                .centroids
                .entry(tool_name.to_string())
                .or_insert_with(|| ToolCentroid {
                    vec: q_embed,
                    samples: 0,
                    failures: 0,
                    margin_bias: 0.0,
                });
            let lr = TOOL_JARGON_EMA_ALPHA / (1.0 + 0.08 * (centroid.samples as f32));
            if centroid.samples == 0 {
                centroid.vec = q_embed;
            } else {
                let inv_lr = 1.0 - lr;
                for i in 0..TOOL_HYBRID_EMBED_DIM {
                    centroid.vec[i] = inv_lr * centroid.vec[i] + lr * q_embed[i];
                }
                normalize_vec_256(&mut centroid.vec);
            }
            centroid.samples = centroid.samples.saturating_add(1);
            centroid.margin_bias = (centroid.margin_bias + 0.025).clamp(-0.15, 0.14);
            centroid.vec
        };

        // Closed-form triplet-hinge repulsion + diagonal Mahalanobis metric update
        let weights_snapshot = guard.metric_weights;
        let sim_pos = weighted_cosine_256(&weights_snapshot, &q_embed, &pos_vec);
        let mut weight_deltas = [0.0f32; TOOL_HYBRID_EMBED_DIM];

        for neg_tool in hard_negatives {
            if neg_tool == tool_name || neg_tool.is_empty() {
                continue;
            }
            let neg_vec_opt = guard.centroids.get(neg_tool).map(|c| c.vec);
            let Some(neg_vec) = neg_vec_opt else {
                continue;
            };
            let sim_neg = weighted_cosine_256(&weights_snapshot, &q_embed, &neg_vec);
            if sim_pos - sim_neg < TOOL_JARGON_TRIPLET_MARGIN {
                for i in 0..TOOL_HYBRID_EMBED_DIM {
                    weight_deltas[i] += TOOL_JARGON_METRIC_LR * q_embed[i] * (pos_vec[i] - neg_vec[i]);
                }
                if let Some(nc) = guard.centroids.get_mut(neg_tool) {
                    let repel = 0.35 * TOOL_JARGON_EMA_ALPHA;
                    for i in 0..TOOL_HYBRID_EMBED_DIM {
                        nc.vec[i] -= repel * q_embed[i];
                    }
                    normalize_vec_256(&mut nc.vec);
                    nc.margin_bias = (nc.margin_bias - 0.02).clamp(-0.15, 0.14);
                }
            }
        }

        for i in 0..TOOL_HYBRID_EMBED_DIM {
            if weight_deltas[i] != 0.0 {
                guard.metric_weights[i] = (guard.metric_weights[i] + weight_deltas[i])
                    .clamp(TOOL_JARGON_METRIC_MIN_WEIGHT, TOOL_JARGON_METRIC_MAX_WEIGHT);
            }
        }
        guard.total_updates = guard.total_updates.saturating_add(1);
        (true, dirty)
    }

    /// Computes OOV-IDF dominant alias boosts, symmetric hard-negative penalties, and
    /// diagonal-metric centroid similarity boosts for `raw_query`.
    pub fn compute_boosts(
        &self,
        raw_query: &str,
        known_vocab: &HashSet<String>,
    ) -> HashMap<String, f64> {
        let oov_stems = Self::extract_oov_stems(raw_query, known_vocab);
        let normalized = normalize_query_literals(raw_query);
        let query_tokens: Vec<String> = tokenize_ascii_alnum(&normalized)
            .into_iter()
            .filter(|t| !TOOL_BM25_STOPWORDS.contains(&t.as_str()))
            .collect();
        let (q_embed, _) = embed_tokens_256(&query_tokens);

        let Ok(guard) = self.inner.read() else {
            return HashMap::new();
        };
        // Cold-start invariant: exact zero overhead/perturbation before any verified trace.
        if guard.total_updates == 0 || (guard.aliases.is_empty() && guard.centroids.is_empty()) {
            return HashMap::new();
        }

        let mut boosts: HashMap<String, f64> = HashMap::new();
        let mut neg_penalties: HashMap<String, f64> = HashMap::new();

        // 1. Precision-gated OOV-IDF alias dominance + symmetric hard-negative suppression
        for stem in &oov_stems {
            if let Some(tool_map) = guard.aliases.get(stem) {
                let active_pos_tools = tool_map.values().filter(|c| c.pos >= TOOL_JARGON_MIN_SUPPORT).count();
                for (tool_name, counter) in tool_map {
                    let precision = counter.precision();
                    if counter.pos >= TOOL_JARGON_MIN_SUPPORT
                        && precision >= TOOL_JARGON_MIN_PRECISION
                    {
                        let specificity = 1.0 / (active_pos_tools.max(1) as f64).sqrt();
                        let std_strength = (counter.pos as f64 / (counter.pos as f64 + 0.60))
                            * precision
                            * specificity;
                        let std_boost = TOOL_JARGON_MAX_BOOST * std_strength;
                        let oov_dom_boost = match active_pos_tools == 1 {
                            true => {
                                let oov_str =
                                    (counter.pos as f64 / (counter.pos as f64 + 0.25)) * precision;
                                TOOL_JARGON_OOV_DOMINANCE_MAX_BOOST * oov_str
                            }
                            false => 0.0,
                        };
                        let alias_boost = std_boost.max(oov_dom_boost);
                        let entry = boosts.entry(tool_name.clone()).or_insert(0.0);
                        *entry = (*entry + alias_boost).min(TOOL_JARGON_OOV_DOMINANCE_MAX_BOOST);
                    } else if counter.pos == 0 && counter.neg >= 1 {
                        let unit = (counter.neg as f64 / (counter.neg as f64 + 1.0))
                            * TOOL_JARGON_HARD_NEG_UNIT_PENALTY;
                        let p = neg_penalties.entry(tool_name.clone()).or_insert(0.0);
                        *p = (*p + unit).min(TOOL_JARGON_HARD_NEG_PENALTY_CAP);
                    }
                }
            }
        }

        // 2. Diagonal Mahalanobis-weighted centroid similarity boosts
        for (tool_name, centroid) in &guard.centroids {
            if centroid.samples < TOOL_JARGON_CENTROID_MIN_SAMPLES {
                continue;
            }
            let sim = weighted_cosine_256(&guard.metric_weights, &q_embed, &centroid.vec);
            if sim > 0.32 {
                let conf = centroid.samples as f64 / (centroid.samples as f64 + 1.0);
                let lift = conf
                    * (((sim - 0.25).max(0.0) as f64) * 0.42
                        + (centroid.margin_bias.max(0.0) as f64));
                let capped = lift.min(TOOL_JARGON_CENTROID_MAX_BOOST + 0.14);
                let entry = boosts.entry(tool_name.clone()).or_insert(0.0);
                *entry = (*entry + capped)
                    .min(TOOL_JARGON_OOV_DOMINANCE_MAX_BOOST + TOOL_JARGON_CENTROID_MAX_BOOST);
            }
        }

        // Apply symmetric hard-negative suppression cleanly
        for (tool_name, penalty) in neg_penalties {
            let entry = boosts.entry(tool_name).or_insert(0.0);
            *entry = (*entry - penalty).clamp(-TOOL_JARGON_HARD_NEG_PENALTY_CAP, 0.98);
        }

        boosts
    }

    pub fn learned_term_count(&self) -> usize {
        self.inner.read().map(|g| g.aliases.len()).unwrap_or(0)
    }

    pub fn learned_centroid_count(&self) -> usize {
        self.inner.read().map(|g| g.centroids.len()).unwrap_or(0)
    }

    /// Removes learned jargon stems matching `needle` (case-insensitive) for semantic erasure.
    pub fn remove_matching_stems(&self, needle: &str) -> usize {
        let q = needle.trim().to_ascii_lowercase();
        if q.is_empty() {
            return 0;
        }
        let Ok(mut guard) = self.inner.write() else {
            return 0;
        };
        let before = guard.aliases.len();
        guard
            .aliases
            .retain(|stem, _| !stem.to_ascii_lowercase().contains(&q));
        before.saturating_sub(guard.aliases.len())
    }

    /// Returns top learned OOV-IDF jargon aliases ordered by verified positive support.
    pub fn list_aliases(&self, limit: usize) -> Vec<ToolJargonAliasRecord> {
        let now = Utc::now();
        let mut out: Vec<ToolJargonAliasRecord> = self
            .inner
            .read()
            .map(|g| {
                g.aliases
                    .iter()
                    .flat_map(|(stem, tools)| {
                        tools.iter().map(move |(tool_name, c)| ToolJargonAliasRecord {
                            stem: stem.clone(),
                            tool_name: tool_name.clone(),
                            pos: c.pos,
                            neg: c.neg,
                            updated_at: now,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.sort_by(|a, b| {
            b.pos
                .cmp(&a.pos)
                .then_with(|| a.neg.cmp(&b.neg))
                .then_with(|| a.stem.cmp(&b.stem))
                .then_with(|| a.tool_name.cmp(&b.tool_name))
        });
        out.truncate(limit);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integrity_and_precision_gates_protect_online_jargon_learning() {
        let aligner = JargonAligner::new();
        let vocab: HashSet<String> = ["prod", "deployment", "cluster", "restart"]
            .into_iter()
            .map(String::from)
            .collect();

        // Cold-start invariant: exact empty/zero boost before any update
        assert!(aligner
            .compute_boosts("zephyr bounce the prod deployment", &vocab)
            .is_empty());

        // Untrusted tainted outcome MUST be rejected!
        assert!(!aligner.record_verified_outcome(
            "zephyr bounce the prod deployment",
            "mcp__k8s__delete_pod",
            true,
            JargonOutcomeTrust::UntrustedTainted,
            &vocab,
        ));
        assert_eq!(aligner.learned_term_count(), 0);

        // Verified trusted outcome learns "zephyr" -> rollout_restart in 1 trace with OOV-IDF dominance
        // and suppresses hard negative sibling `mcp__k8s__delete_pod`.
        let (updated, deltas) = aligner.record_verified_outcome_with_hard_negatives(
            "zephyr bounce the prod deployment",
            "mcp__k8s__rollout_restart",
            &["mcp__k8s__delete_pod".to_string()],
            true,
            JargonOutcomeTrust::VerifiedTrusted,
            &vocab,
        );
        assert!(updated);
        assert!(!deltas.is_empty());

        let boosts = aligner.compute_boosts("zephyr bounce the prod deployment", &vocab);
        assert!(
            boosts
                .get("mcp__k8s__rollout_restart")
                .copied()
                .unwrap_or(0.0)
                > 0.70,
            "expected strong 1-trace OOV dominance lift, got {:?}",
            boosts
        );
        assert!(
            boosts
                .get("mcp__k8s__delete_pod")
                .copied()
                .unwrap_or(0.0)
                < 0.0,
            "expected symmetric hard-negative suppression, got {:?}",
            boosts
        );
    }

    #[test]
    fn diagonal_triplet_metric_weights_and_centroids_persist_cleanly() {
        let aligner = JargonAligner::new();
        let vocab: HashSet<String> = ["deploy", "service"].into_iter().map(String::from).collect();

        for _ in 0..3 {
            aligner.record_verified_outcome_with_hard_negatives(
                "ship canary build to staging",
                "tool_canary_deploy",
                &["tool_rollback".into()],
                true,
                JargonOutcomeTrust::VerifiedTrusted,
                &vocab,
            );
            aligner.record_verified_outcome_with_hard_negatives(
                "revert canary build on staging",
                "tool_rollback",
                &["tool_canary_deploy".into()],
                true,
                JargonOutcomeTrust::VerifiedTrusted,
                &vocab,
            );
        }

        let exported = aligner
            .export_metric_state_json()
            .expect("must export non-empty metric state");
        let restored = JargonAligner::new();
        assert!(restored.import_metric_state_json(&exported));
        assert_eq!(restored.learned_centroid_count(), 2);

        // Verified failure repels failing tool cleanly
        let (repelled, _) = restored.record_verified_outcome_with_hard_negatives(
            "ship canary build to staging",
            "tool_rollback",
            &[],
            false,
            JargonOutcomeTrust::VerifiedTrusted,
            &vocab,
        );
        assert!(repelled);
    }
}
