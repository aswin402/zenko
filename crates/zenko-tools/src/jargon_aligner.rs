//! Integrity-gated online OOV-IDF org-jargon aligner & EMA query centroid booster.
//!
//! Inspired by `tool-lattice`'s `OnlineLearner`:
//! - Learns zero-overlap org slang/acronyms (e.g. `"zephyr" -> mcp__k8s__rollout_restart`,
//!   `"quokka" -> mcp__linear__create_issue`, `"batphone" -> mcp__pagerduty__trigger_incident`)
//!   WITHOUT mutating static base embeddings (zero catastrophic forgetting).
//! - **Integrity Gate:** refuses to learn from untrusted/tainted tool outputs or failed calls.
//! - **Precision Gate:** only emits an alias boost when `pos / (pos + neg) >= 0.80`.
//! - **Bounded Memory:** capped at `TOOL_JARGON_MAX_TERMS` OOV terms.

use crate::hybrid_search::{
    embed_tokens_256, light_stem, normalize_query_literals, tokenize_ascii_alnum,
};
use chrono::Utc;
use std::collections::{HashMap, HashSet};
use std::sync::RwLock;
use zenko_core::{
    TOOL_BM25_STOPWORDS, TOOL_HYBRID_EMBED_DIM, TOOL_JARGON_CENTROID_MAX_BOOST,
    TOOL_JARGON_CENTROID_MIN_SAMPLES, TOOL_JARGON_EMA_ALPHA, TOOL_JARGON_MAX_BOOST,
    TOOL_JARGON_MAX_TERMS, TOOL_JARGON_MIN_PRECISION, TOOL_JARGON_MIN_SUPPORT,
    TOOL_JARGON_MIN_TOKEN_LEN, TOOL_NEGATION_CUES, ToolJargonAliasRecord,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JargonOutcomeTrust {
    /// Derived from a user-authored prompt/query and verified successful tool invocation.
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
}

#[derive(Debug, Default)]
struct AlignerInner {
    /// OOV stem -> (tool_name -> precision counter)
    aliases: HashMap<String, HashMap<String, AliasCounter>>,
    /// Per-tool EMA centroid of verified query embeddings
    centroids: HashMap<String, ToolCentroid>,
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
            }
        }
    }

    /// Records an outcome ONLY when `trust == VerifiedTrusted` and `succeeded == true`,
    /// returning `true` if any alias or centroid was updated.
    pub fn record_verified_outcome(
        &self,
        raw_query: &str,
        tool_name: &str,
        succeeded: bool,
        trust: JargonOutcomeTrust,
        known_vocab: &HashSet<String>,
    ) -> bool {
        let (updated, _) = self.record_verified_outcome_with_deltas(
            raw_query,
            tool_name,
            succeeded,
            trust,
            known_vocab,
        );
        updated
    }

    /// Like `record_verified_outcome`, also returning the modified `ToolJargonAliasRecord` rows
    /// for incremental SQLite persistence.
    pub fn record_verified_outcome_with_deltas(
        &self,
        raw_query: &str,
        tool_name: &str,
        succeeded: bool,
        trust: JargonOutcomeTrust,
        known_vocab: &HashSet<String>,
    ) -> (bool, Vec<ToolJargonAliasRecord>) {
        if trust != JargonOutcomeTrust::VerifiedTrusted || !succeeded {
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
        for stem in oov_stems {
            if !guard.aliases.contains_key(&stem) && guard.aliases.len() >= TOOL_JARGON_MAX_TERMS {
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
            let target = tool_map.entry(tool_name.to_string()).or_default();
            target.pos = target.pos.saturating_add(1);
            dirty.push(ToolJargonAliasRecord {
                stem,
                tool_name: tool_name.to_string(),
                pos: target.pos,
                neg: target.neg,
                updated_at: now,
            });
        }

        // Update EMA query centroid for `tool_name`
        let centroid = guard
            .centroids
            .entry(tool_name.to_string())
            .or_insert_with(|| ToolCentroid {
                vec: q_embed,
                samples: 0,
            });
        if centroid.samples == 0 {
            centroid.vec = q_embed;
        } else {
            let a = TOOL_JARGON_EMA_ALPHA;
            let inv_a = 1.0 - a;
            let mut norm_sq = 0.0f32;
            for i in 0..TOOL_HYBRID_EMBED_DIM {
                centroid.vec[i] = inv_a * centroid.vec[i] + a * q_embed[i];
                norm_sq += centroid.vec[i] * centroid.vec[i];
            }
            if norm_sq > 1e-12 {
                let inv_norm = norm_sq.sqrt().recip();
                for v in &mut centroid.vec {
                    *v *= inv_norm;
                }
            }
        }
        centroid.samples = centroid.samples.saturating_add(1);
        (true, dirty)
    }

    /// Computes precision-gated OOV-IDF alias + EMA centroid boosts for `raw_query`.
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
        if guard.aliases.is_empty() && guard.centroids.is_empty() {
            return HashMap::new();
        }

        let mut boosts: HashMap<String, f64> = HashMap::new();

        // 1. Precision-gated OOV-IDF alias boosts
        for stem in &oov_stems {
            if let Some(tool_map) = guard.aliases.get(stem) {
                for (tool_name, counter) in tool_map {
                    let precision = counter.precision();
                    if counter.pos >= TOOL_JARGON_MIN_SUPPORT
                        && precision >= TOOL_JARGON_MIN_PRECISION
                    {
                        let support_factor = 1.0 - (-(counter.pos as f64) * 1.1).exp();
                        let alias_boost = TOOL_JARGON_MAX_BOOST * precision * support_factor;
                        let entry = boosts.entry(tool_name.clone()).or_insert(0.0);
                        *entry = (*entry + alias_boost).min(TOOL_JARGON_MAX_BOOST);
                    }
                }
            }
        }

        // 2. Verified EMA centroid similarity boosts (only for tools with >= 2 verified samples)
        for (tool_name, centroid) in &guard.centroids {
            if centroid.samples < TOOL_JARGON_CENTROID_MIN_SAMPLES {
                continue;
            }
            let mut dot = 0.0f32;
            for i in 0..TOOL_HYBRID_EMBED_DIM {
                dot += q_embed[i] * centroid.vec[i];
            }
            if dot >= 0.45 {
                let c_boost = (dot as f64) * TOOL_JARGON_CENTROID_MAX_BOOST;
                let entry = boosts.entry(tool_name.clone()).or_insert(0.0);
                *entry = (*entry + c_boost).min(TOOL_JARGON_MAX_BOOST + TOOL_JARGON_CENTROID_MAX_BOOST);
            }
        }

        boosts
    }

    pub fn learned_term_count(&self) -> usize {
        self.inner.read().map(|g| g.aliases.len()).unwrap_or(0)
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

        // Untrusted tainted outcome MUST be rejected!
        assert!(!aligner.record_verified_outcome(
            "zephyr bounce the prod deployment",
            "mcp__k8s__delete_pod",
            true,
            JargonOutcomeTrust::UntrustedTainted,
            &vocab,
        ));
        assert_eq!(aligner.learned_term_count(), 0);

        // Verified trusted outcome learns "zephyr" -> rollout_restart
        assert!(aligner.record_verified_outcome(
            "zephyr bounce the prod deployment",
            "mcp__k8s__rollout_restart",
            true,
            JargonOutcomeTrust::VerifiedTrusted,
            &vocab,
        ));
        let boosts = aligner.compute_boosts("zephyr bounce the prod deployment", &vocab);
        assert!(
            boosts
                .get("mcp__k8s__rollout_restart")
                .copied()
                .unwrap_or(0.0)
                > 0.40
        );
    }
}
