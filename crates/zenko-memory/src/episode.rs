//! `EM-LLM` Information-Theoretic Surprise-Boundary Episode Segmentation &
//! `AMA-Bench` Causal Trajectory Tracing (pure Rust, zero LLM, zero regex, zero `.unwrap()`).
//!
//! - Partitions flat conversation/session event streams into coherent episodic chunks wherever
//!   online unigram surprisal + lexical novelty exceeds `running_mean + gamma * running_std`
//!   (Welford single-pass variance, bounded `[EPISODE_MIN_TURNS, EPISODE_MAX_TURNS]`).
//! - Extracts structured causal chains (`State -> Action -> Observation -> Fix -> Outcome`) so
//!   committed session archives preserve root-cause-to-fix reasoning instead of flat transcripts.

use crate::algorithms::{is_stopword, shingle_jaccard, tokenize_terms};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use zenko_core::{
    CAUSAL_TRACE_MAX_DEPTH, EPISODE_MAX_TURNS, EPISODE_MIN_TURNS, EPISODE_SURPRISE_GAMMA,
    compact_preview,
};

/// Minimal turn input for surprise-boundary segmentation and causal trajectory tracing.
#[derive(Debug, Clone)]
pub struct EpisodeTurnInput {
    pub turn_index: usize,
    pub role: String,
    pub text: String,
    pub is_tool_call: bool,
    pub is_error: bool,
}

/// Phase in an `AMA-Bench` causal execution trajectory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CausalPhase {
    State,
    Action,
    Observation,
    Fix,
    Outcome,
}

impl CausalPhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::State => "state",
            Self::Action => "action",
            Self::Observation => "observation",
            Self::Fix => "fix",
            Self::Outcome => "outcome",
        }
    }
}

/// Single node in a causally linked execution trajectory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CausalStep {
    pub turn_index: usize,
    pub phase: CausalPhase,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caused_by: Option<usize>,
}

/// Coherent episodic chunk partitioned by `EM-LLM` information-theoretic surprise peaks.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpisodeSegment {
    pub index: usize,
    pub start_turn: usize,
    pub end_turn: usize,
    pub mean_surprise: f64,
    pub peak_surprise: f64,
    pub topic_signature: Vec<String>,
    pub causal_steps: Vec<CausalStep>,
    pub summary: String,
}

const FAILURE_CUES: &[&str] = &[
    "error",
    "failed",
    "failure",
    "panic",
    "panicked",
    "exception",
    "broken",
    "bug",
    "regression",
    "timeout",
    "denied",
    "rejected",
    "mismatch",
];

const FIX_CUES: &[&str] = &[
    "fixed",
    "fix ",
    "patched",
    "patch ",
    "resolved",
    "updated",
    "replaced",
    "migrated",
    "refactored",
    "added guard",
    "switched to",
];

const OUTCOME_PASS_CUES: &[&str] = &[
    "passed",
    "all tests pass",
    "succeeded",
    "verified",
    "0 failed",
    "clean build",
    "shipped",
    "pushed",
    "completed",
];

fn contains_any_cue(lower: &str, cues: &[&str]) -> bool {
    cues.iter().any(|c| lower.contains(c))
}

fn classify_causal_phase(turn: &EpisodeTurnInput) -> Option<CausalPhase> {
    let lower = turn.text.to_ascii_lowercase();
    let is_user = turn.role.eq_ignore_ascii_case("user");
    match (
        turn.is_error || contains_any_cue(&lower, FAILURE_CUES),
        contains_any_cue(&lower, OUTCOME_PASS_CUES),
        contains_any_cue(&lower, FIX_CUES),
        turn.is_tool_call,
        is_user,
    ) {
        (true, false, false, _, _) => Some(CausalPhase::Observation),
        (_, true, _, _, false) => Some(CausalPhase::Outcome),
        (_, _, true, _, false) => Some(CausalPhase::Fix),
        (_, _, _, true, _) => Some(CausalPhase::Action),
        (_, _, _, false, true) => Some(CausalPhase::State),
        _ => None,
    }
}

/// Extracts `AMA-Bench` causal chains (`State -> Action -> Observation -> Fix -> Outcome`)
/// linking each transition deterministically to its nearest causal predecessor.
pub fn extract_causal_trajectory(turns: &[EpisodeTurnInput]) -> Vec<CausalStep> {
    let mut steps: Vec<CausalStep> = Vec::new();
    let mut last_state: Option<usize> = None;
    let mut last_action: Option<usize> = None;
    let mut last_obs: Option<usize> = None;
    let mut last_fix: Option<usize> = None;

    for turn in turns {
        let trimmed = turn.text.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some(phase) = classify_causal_phase(turn) else {
            continue;
        };
        let caused_by = match phase {
            CausalPhase::State => None,
            CausalPhase::Action => last_obs.or(last_state),
            CausalPhase::Observation => last_action.or(last_state),
            CausalPhase::Fix => last_obs.or(last_action).or(last_state),
            CausalPhase::Outcome => last_fix.or(last_action).or(last_state),
        };
        match phase {
            CausalPhase::State => last_state = Some(turn.turn_index),
            CausalPhase::Action => last_action = Some(turn.turn_index),
            CausalPhase::Observation => last_obs = Some(turn.turn_index),
            CausalPhase::Fix => last_fix = Some(turn.turn_index),
            CausalPhase::Outcome => {}
        }
        steps.push(CausalStep {
            turn_index: turn.turn_index,
            phase,
            summary: compact_preview(trimmed, 140),
            caused_by,
        });
    }
    steps
}

/// Computes scale-invariant bounded `EM-LLM` surprisal `S(t) in [0.0, 1.0]` combining
/// unseen-token rate, smooth inverse-frequency novelty against the active episode vocabulary,
/// and shingle Jaccard topic shift against the rolling episode context.
fn compute_turn_surprise(
    tokens: &[String],
    episode_context: &str,
    cur_text: &str,
    freq: &HashMap<String, usize>,
) -> f64 {
    if tokens.is_empty() {
        return 0.0;
    }
    let n = tokens.len() as f64;
    let unseen = tokens
        .iter()
        .filter(|tok| freq.get(tok.as_str()).copied().unwrap_or(0) == 0)
        .count() as f64;
    let oov_rate = unseen / n;
    let inv_freq_mean: f64 = tokens
        .iter()
        .map(|tok| {
            let c = freq.get(tok.as_str()).copied().unwrap_or(0) as f64;
            1.0 / (1.0 + c)
        })
        .sum::<f64>()
        / n;
    let context_shift = match episode_context.is_empty() {
        true => 1.0,
        false => 1.0 - shingle_jaccard(episode_context, cur_text),
    };
    (0.45 * oov_rate + 0.30 * inv_freq_mean + 0.25 * context_shift).clamp(0.0, 1.0)
}

fn extract_top_topic_terms(turns: &[EpisodeTurnInput], limit: usize) -> Vec<String> {
    let mut counts: HashMap<String, usize> = HashMap::new();
    for t in turns {
        for tok in tokenize_terms(&t.text) {
            if tok.len() >= 4 && !is_stopword(&tok) {
                *counts.entry(tok).or_insert(0) += 1;
            }
        }
    }
    let mut pairs: Vec<(String, usize)> = counts.into_iter().collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    pairs.into_iter().take(limit).map(|(w, _)| w).collect()
}

/// Segments a chronological stream of session turns into coherent episodic boundaries using
/// `EM-LLM` surprisal peaks (`S(t) > running_mean + gamma * running_std`) and annotates each
/// episode with its `AMA-Bench` causal trajectory.
pub fn segment_turns_by_surprise(turns: &[EpisodeTurnInput]) -> Vec<EpisodeSegment> {
    if turns.is_empty() {
        return Vec::new();
    }

    let mut freq: HashMap<String, usize> = HashMap::new();
    let mut surprises: Vec<f64> = Vec::with_capacity(turns.len());
    let mut boundaries: Vec<usize> = vec![0];

    // Welford online mean & variance over non-initial in-episode turns (avoids turn-0 cold-start skew)
    let mut count = 0usize;
    let mut mean = 0.0f64;
    let mut m2 = 0.0f64;
    let mut cur_ep_start = 0usize;
    let mut episode_context = String::new();

    for (i, turn) in turns.iter().enumerate() {
        let tokens: Vec<String> = tokenize_terms(&turn.text)
            .into_iter()
            .filter(|t| t.len() >= 3 && !is_stopword(t))
            .collect();
        let s = compute_turn_surprise(&tokens, &episode_context, &turn.text, &freq);
        surprises.push(s);

        let ep_len = i.saturating_sub(cur_ep_start);
        let std_dev = match count >= 2 {
            true => (m2 / ((count - 1) as f64)).sqrt(),
            false => 0.0,
        };
        let threshold = (mean + EPISODE_SURPRISE_GAMMA * std_dev).max(0.88);
        let surprise_boundary = count >= EPISODE_MIN_TURNS
            && ep_len >= EPISODE_MIN_TURNS
            && s > threshold;
        let max_len_boundary = ep_len >= EPISODE_MAX_TURNS;

        let started_new_episode = i > 0 && (surprise_boundary || max_len_boundary);
        if started_new_episode {
            boundaries.push(i);
            cur_ep_start = i;
            freq.clear();
            episode_context.clear();
        } else if i > 0 {
            // Only accumulate Welford stats for in-episode continuation turns
            count += 1;
            let delta = s - mean;
            mean += delta / (count as f64);
            let delta2 = s - mean;
            m2 += delta * delta2;
        }

        for tok in tokens {
            *freq.entry(tok).or_insert(0) += 1;
        }
        if !episode_context.is_empty() {
            episode_context.push(' ');
        }
        episode_context.push_str(&turn.text);
    }

    let mut episodes: Vec<EpisodeSegment> = Vec::with_capacity(boundaries.len());
    for (ep_idx, &start) in boundaries.iter().enumerate() {
        let end = boundaries
            .get(ep_idx + 1)
            .copied()
            .unwrap_or(turns.len());
        let slice = &turns[start..end];
        if slice.is_empty() {
            continue;
        }
        let s_slice = &surprises[start..end];
        let mean_s = s_slice.iter().sum::<f64>() / (s_slice.len().max(1) as f64);
        let peak_s = s_slice.iter().copied().fold(0.0f64, f64::max);
        let topic_signature = extract_top_topic_terms(slice, 5);
        let causal_steps = extract_causal_trajectory(slice);

        let lead = slice
            .iter()
            .find(|t| t.role.eq_ignore_ascii_case("user"))
            .unwrap_or(&slice[0]);
        let summary = match topic_signature.is_empty() {
            true => compact_preview(&lead.text, 140),
            false => format!(
                "[{}] {}",
                topic_signature.join(", "),
                compact_preview(&lead.text, 110)
            ),
        };

        episodes.push(EpisodeSegment {
            index: ep_idx,
            start_turn: slice[0].turn_index,
            end_turn: slice[slice.len() - 1].turn_index,
            mean_surprise: mean_s,
            peak_surprise: peak_s,
            topic_signature,
            causal_steps,
            summary,
        });
    }
    episodes
}

/// Renders episodic boundaries and causal chains into a compact Markdown overview block
/// suitable for committed session L1 archives (`zenko://sessions/<id>/archives/<n>`).
pub fn format_episodes_overview(episodes: &[EpisodeSegment]) -> String {
    if episodes.is_empty() {
        return String::new();
    }
    let mut out = String::from("## Episodic Segments & Causal Trajectory\n");
    for ep in episodes.iter().take(6) {
        out.push_str(&format!(
            "- Episode {} (turns {}..{}, peak_surprise={:.2}): {}\n",
            ep.index + 1,
            ep.start_turn,
            ep.end_turn,
            ep.peak_surprise,
            ep.summary
        ));
        for step in ep.causal_steps.iter().take(4) {
            let link = match step.caused_by {
                Some(src) => format!(" <- T{src}"),
                None => String::new(),
            };
            out.push_str(&format!(
                "  - [T{} {}{link}] {}\n",
                step.turn_index,
                step.phase.as_str(),
                step.summary
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surprise_segmentation_splits_topic_shifts_and_traces_causal_fix_chain() {
        let turns = vec![
            EpisodeTurnInput {
                turn_index: 0,
                role: "user".into(),
                text: "Fix SQLite WAL lock contention in memory sqlite connection pool".into(),
                is_tool_call: false,
                is_error: false,
            },
            EpisodeTurnInput {
                turn_index: 1,
                role: "assistant".into(),
                text: "Running forge test on sqlite memory pool lock".into(),
                is_tool_call: true,
                is_error: false,
            },
            EpisodeTurnInput {
                turn_index: 2,
                role: "tool".into(),
                text: "error: SQLite database is locked during concurrent sqlite memory write".into(),
                is_tool_call: false,
                is_error: true,
            },
            EpisodeTurnInput {
                turn_index: 3,
                role: "assistant".into(),
                text: "Fixed sqlite busy_timeout and immediate transaction lock in memory pool".into(),
                is_tool_call: false,
                is_error: false,
            },
            EpisodeTurnInput {
                turn_index: 4,
                role: "assistant".into(),
                text: "Verified sqlite tests passed with 0 failed".into(),
                is_tool_call: false,
                is_error: false,
            },
            // Sharp topic shift to WebUI CSS animations -> high surprisal peak!
            EpisodeTurnInput {
                turn_index: 5,
                role: "user".into(),
                text: "Design terracotta kitsune SVG favicon palette animations in React CSS".into(),
                is_tool_call: false,
                is_error: false,
            },
            EpisodeTurnInput {
                turn_index: 6,
                role: "assistant".into(),
                text: "Updated Kitsune SVG color-mix variables and favicon renderer in React CSS".into(),
                is_tool_call: false,
                is_error: false,
            },
            EpisodeTurnInput {
                turn_index: 7,
                role: "assistant".into(),
                text: "Verified Kitsune favicon build succeeded".into(),
                is_tool_call: false,
                is_error: false,
            },
        ];

        let episodes = segment_turns_by_surprise(&turns);
        assert!(
            episodes.len() >= 2,
            "sharp topic shift from SQLite locks to React SVG favicon must trigger episode boundary: {episodes:?}"
        );
        let first_chain = &episodes[0].causal_steps;
        assert!(first_chain.iter().any(|s| s.phase == CausalPhase::Observation));
        assert!(first_chain.iter().any(|s| s.phase == CausalPhase::Fix && s.caused_by.is_some()));
        assert!(first_chain.iter().any(|s| s.phase == CausalPhase::Outcome && s.caused_by.is_some()));
        let md = format_episodes_overview(&episodes);
        assert!(md.contains("Episodic Segments & Causal Trajectory"));
    }

    #[test]
    fn ama_state_dataflow_recovers_zero_overlap_root_cause_across_40_distractors() {
        let mut steps = Vec::new();
        // Step 1 mutates `envoy_cipher_suite` (zero lexical overlap with "handshake alert 70").
        steps.push(StateTrajectoryStep {
            step_idx: 1,
            action: "patch_proxy_yaml".into(),
            observation: "Updated cipher list to strict ChaCha20-only profile.".into(),
            state_reads: vec!["repo_head".into()],
            state_writes: vec!["envoy_cipher_suite".into()],
            succeeded: true,
            timestamp: 100,
        });
        for i in 2..=40 {
            steps.push(StateTrajectoryStep {
                step_idx: i,
                action: format!("lint_module_{i}"),
                observation: format!("Formatting clean in module {i}."),
                state_reads: vec![format!("mod_{i}")],
                state_writes: vec![format!("lint_ok_{i}")],
                succeeded: true,
                timestamp: 100 + i as u64 * 5,
            });
        }
        // Step 41 reads `envoy_cipher_suite` and fails with completely different terminology.
        steps.push(StateTrajectoryStep {
            step_idx: 41,
            action: "probe_tls_endpoint".into(),
            observation: "fatal error: handshake alert 70 from upstream peer".into(),
            state_reads: vec!["envoy_cipher_suite".into()],
            state_writes: Vec::new(),
            succeeded: false,
            timestamp: 400,
        });

        let graph = build_state_dataflow_graph("run-tls", &steps);
        assert!(graph.edges.iter().any(|e| e.from_step == 1 && e.to_step == 41));
        let diagnosis = trace_failure_root_cause(&graph, 41, CAUSAL_TRACE_MAX_DEPTH);
        let root = diagnosis.earliest_root_cause.expect("root cause");
        assert_eq!(root.step_idx, 1);
        assert_eq!(root.via_state_key, "envoy_cipher_suite");
        assert_eq!(root.hops_back, 1);
    }

    #[test]
    fn extract_step_state_keys_identifies_env_vars_and_file_paths_without_regex() {
        let keys = extract_step_state_keys(
            "Updated TLS_MIN_VERSION=1.3 in config/proxy.yaml and crates/zenko-core/src/lib.rs",
        );
        assert!(keys.contains(&"tls_min_version".to_string()));
        assert!(keys.contains(&"config/proxy.yaml".to_string()));
        assert!(keys.contains(&"crates/zenko-core/src/lib.rs".to_string()));
    }
}

// ─── AMA-Bench Objective Action–Observation State-Dataflow Causality Graph ───

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateTrajectoryStep {
    pub step_idx: usize,
    pub action: String,
    pub observation: String,
    #[serde(default)]
    pub state_reads: Vec<String>,
    #[serde(default)]
    pub state_writes: Vec<String>,
    pub succeeded: bool,
    pub timestamp: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CausalDataflowEdge {
    pub from_step: usize,
    pub to_step: usize,
    pub state_key: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StateDataflowGraph {
    pub run_id: String,
    pub steps: Vec<StateTrajectoryStep>,
    pub edges: Vec<CausalDataflowEdge>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CausalRootCauseHop {
    pub step_idx: usize,
    pub action: String,
    pub observation_preview: String,
    pub hops_back: usize,
    pub via_state_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FailureRootCauseReport {
    pub run_id: String,
    pub failed_step_idx: usize,
    pub causal_ancestors: Vec<CausalRootCauseHop>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub earliest_root_cause: Option<CausalRootCauseHop>,
    pub rendered: String,
}

/// Zero-regex deterministic extractor identifying file paths (`dir/file.ext`) and
/// `UPPER_SNAKE_CASE` environment/config keys from raw tool arguments or observations.
pub fn extract_step_state_keys(text: &str) -> Vec<String> {
    let mut keys: BTreeSet<String> = BTreeSet::new();
    for raw_tok in text.split(|c: char| {
        c.is_whitespace() || matches!(c, '"' | '\'' | '`' | ',' | ';' | '(' | ')' | '[' | ']' | '{' | '}')
    }) {
        let tok = raw_tok.trim_matches(|c: char| matches!(c, '.' | ':' | '!' | '?'));
        if tok.len() < 3 {
            continue;
        }
        // Env / config key assignment `TLS_MIN_VERSION=1.3` or bare `UPPER_SNAKE`
        let lhs = tok.split_once('=').map(|(k, _)| k).unwrap_or(tok);
        let is_env_key = lhs.len() >= 4
            && lhs.contains('_')
            && lhs
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
            && lhs.bytes().next().is_some_and(|b| b.is_ascii_uppercase());
        if is_env_key {
            keys.insert(lhs.to_ascii_lowercase());
            continue;
        }
        // Workspace-style file path `foo/bar.ext`
        if tok.contains('/')
            && !tok.starts_with("http://")
            && !tok.starts_with("https://")
            && tok
                .rsplit('/')
                .next()
                .is_some_and(|base| base.contains('.') && base.len() >= 3)
        {
            keys.insert(tok.trim_start_matches("./").to_ascii_lowercase());
        }
    }
    keys.into_iter().take(24).collect()
}

/// Builds an objective write->read state-dataflow causality graph across arbitrary step distances.
pub fn build_state_dataflow_graph(
    run_id: impl Into<String>,
    steps: &[StateTrajectoryStep],
) -> StateDataflowGraph {
    let mut sorted = steps.to_vec();
    sorted.sort_by_key(|s| (s.timestamp, s.step_idx));

    let mut last_writer_by_key: BTreeMap<String, usize> = BTreeMap::new();
    let mut edges = Vec::new();
    let mut seen_edges: BTreeSet<(usize, usize, String)> = BTreeSet::new();

    for step in &sorted {
        for raw_key in &step.state_reads {
            let norm = raw_key.trim().to_ascii_lowercase();
            if norm.is_empty() {
                continue;
            }
            if let Some(&writer_step) = last_writer_by_key.get(&norm)
                && writer_step != step.step_idx
                && seen_edges.insert((writer_step, step.step_idx, norm.clone()))
            {
                edges.push(CausalDataflowEdge {
                    from_step: writer_step,
                    to_step: step.step_idx,
                    state_key: norm,
                });
            }
        }
        for raw_key in &step.state_writes {
            let norm = raw_key.trim().to_ascii_lowercase();
            if !norm.is_empty() {
                last_writer_by_key.insert(norm, step.step_idx);
            }
        }
    }

    StateDataflowGraph {
        run_id: run_id.into(),
        steps: sorted,
        edges,
    }
}

/// Traces backward along `state_caused` write->read dataflow edges from `failed_step_idx`,
/// enforcing strict temporal monotonicity (`ancestor.timestamp <= cur.timestamp`).
pub fn trace_failure_root_cause(
    graph: &StateDataflowGraph,
    failed_step_idx: usize,
    max_depth: usize,
) -> FailureRootCauseReport {
    let depth_cap = max_depth.clamp(1, CAUSAL_TRACE_MAX_DEPTH);
    let step_map: BTreeMap<usize, &StateTrajectoryStep> =
        graph.steps.iter().map(|s| (s.step_idx, s)).collect();
    let mut rev_adj: BTreeMap<usize, Vec<&CausalDataflowEdge>> = BTreeMap::new();
    for edge in &graph.edges {
        rev_adj.entry(edge.to_step).or_default().push(edge);
    }

    let mut visited: BTreeSet<usize> = BTreeSet::new();
    visited.insert(failed_step_idx);
    let mut queue: VecDeque<(usize, usize)> = VecDeque::new();
    queue.push_back((failed_step_idx, 0));
    let mut causal_ancestors: Vec<CausalRootCauseHop> = Vec::new();

    while let Some((cur_idx, depth)) = queue.pop_front() {
        if depth >= depth_cap {
            continue;
        }
        let cur_ts = step_map
            .get(&cur_idx)
            .map(|s| s.timestamp)
            .unwrap_or(u64::MAX);
        if let Some(incoming) = rev_adj.get(&cur_idx) {
            for edge in incoming {
                if visited.contains(&edge.from_step) {
                    continue;
                }
                let Some(anc) = step_map.get(&edge.from_step) else {
                    continue;
                };
                if anc.timestamp > cur_ts {
                    continue;
                }
                visited.insert(edge.from_step);
                causal_ancestors.push(CausalRootCauseHop {
                    step_idx: anc.step_idx,
                    action: anc.action.clone(),
                    observation_preview: compact_preview(&anc.observation, 120),
                    hops_back: depth + 1,
                    via_state_key: edge.state_key.clone(),
                });
                queue.push_back((edge.from_step, depth + 1));
            }
        }
    }

    let earliest_root_cause = causal_ancestors
        .iter()
        .max_by(|a, b| {
            a.hops_back
                .cmp(&b.hops_back)
                .then_with(|| b.step_idx.cmp(&a.step_idx))
        })
        .cloned();

    let mut rendered = format!(
        "# AMA-Bench Causal Root-Cause Trace (`{}` · failed step #{})\n",
        graph.run_id, failed_step_idx
    );
    match &earliest_root_cause {
        Some(rc) => {
            rendered.push_str(&format!(
                "Earliest root cause: step #{} `{}` via state key `{}` ({} hop(s) back) — {}\n",
                rc.step_idx, rc.action, rc.via_state_key, rc.hops_back, rc.observation_preview
            ));
        }
        None => {
            rendered.push_str("No upstream state-dataflow mutators found for this failure step.\n");
        }
    }
    for hop in &causal_ancestors {
        rendered.push_str(&format!(
            "- [hop -{}] step #{} `{}` (via `{}`): {}\n",
            hop.hops_back, hop.step_idx, hop.action, hop.via_state_key, hop.observation_preview
        ));
    }

    FailureRootCauseReport {
        run_id: graph.run_id.clone(),
        failed_step_idx,
        causal_ancestors,
        earliest_root_cause,
        rendered,
    }
}
