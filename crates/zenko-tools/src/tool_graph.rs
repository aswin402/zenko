//! Empirical Co-Invocation Tool Transition Graph (`from_tool -> to_tool`).
//!
//! Computes Laplace-smoothed conditional transition probabilities:
//!   `P(t_next | t_prev) = count(t_prev -> t_next) / (sum_k count(t_prev -> k) + lambda)`
//! and emits bounded additive tie-breaking boosts (`<= TOOL_GRAPH_MAX_BOOST`) for
//! `tool_search` candidates that ALREADY passed lexical/semantic eligibility (so it
//! accelerates multi-step workflows without ever manufacturing false positives).

use std::collections::HashMap;
use std::sync::RwLock;
use zenko_core::{
    TOOL_GRAPH_MAX_BOOST, TOOL_GRAPH_MAX_EDGES, TOOL_GRAPH_SMOOTHING_LAMBDA, ToolTransitionRecord,
};

#[derive(Debug, Default)]
pub struct ToolTransitionGraph {
    /// `from_tool -> (to_tool -> transition count)`
    edges: RwLock<HashMap<String, HashMap<String, u64>>>,
}

impl ToolTransitionGraph {
    pub fn new() -> Self {
        Self::default()
    }

    /// Hydrates persisted edges loaded from SQLite on runtime startup.
    pub fn hydrate_from_records(&self, records: &[ToolTransitionRecord]) {
        if let Ok(mut map) = self.edges.write() {
            for rec in records {
                if rec.count == 0 || rec.from_tool.is_empty() || rec.to_tool.is_empty() {
                    continue;
                }
                *map.entry(rec.from_tool.clone())
                    .or_default()
                    .entry(rec.to_tool.clone())
                    .or_insert(0) += rec.count;
            }
        }
    }

    /// Records a directed successful tool transition (`from_tool -> to_tool`), ignoring self-loops.
    pub fn record_transition(&self, from_tool: &str, to_tool: &str) -> bool {
        if from_tool.is_empty() || to_tool.is_empty() || from_tool == to_tool {
            return false;
        }
        let Ok(mut map) = self.edges.write() else {
            return false;
        };
        let total_edges: usize = map.values().map(HashMap::len).sum();
        let is_new_edge = map
            .get(from_tool)
            .is_none_or(|inner| !inner.contains_key(to_tool));
        if is_new_edge && total_edges >= TOOL_GRAPH_MAX_EDGES {
            // Evict the lowest-count edge to stay strictly memory-bounded.
            if let Some((ev_from, ev_to)) = map
                .iter()
                .flat_map(|(f, inner)| inner.iter().map(move |(t, &c)| (c, f.clone(), t.clone())))
                .min_by_key(|(c, _, _)| *c)
                .map(|(_, f, t)| (f, t))
                && let Some(inner) = map.get_mut(&ev_from)
            {
                inner.remove(&ev_to);
                if inner.is_empty() {
                    map.remove(&ev_from);
                }
            }
        }
        let count = map
            .entry(from_tool.to_string())
            .or_default()
            .entry(to_tool.to_string())
            .or_insert(0);
        *count = count.saturating_add(1);
        true
    }

    /// Computes Laplace-smoothed tie-breaker boosts for candidate follow-up tools after `last_tool`.
    pub fn boosts_after(&self, last_tool: &str) -> HashMap<String, f64> {
        let Ok(map) = self.edges.read() else {
            return HashMap::new();
        };
        let Some(outgoing) = map.get(last_tool) else {
            return HashMap::new();
        };
        let total: u64 = outgoing.values().sum();
        if total == 0 {
            return HashMap::new();
        }
        let denom = total as f64 + TOOL_GRAPH_SMOOTHING_LAMBDA;
        outgoing
            .iter()
            .filter_map(|(to_tool, &cnt)| {
                let prob = cnt as f64 / denom;
                let boost = (prob * TOOL_GRAPH_MAX_BOOST).min(TOOL_GRAPH_MAX_BOOST);
                match boost > 1e-4 {
                    true => Some((to_tool.clone(), boost)),
                    false => None,
                }
            })
            .collect()
    }

    /// Returns the top-`max_k` Laplace-smoothed Markov successors `(tool_name, P(next | from_tool))`
    /// ordered by descending transition probability then ascending tool name (used by Stage-4
    /// cross-turn speculative read-only prefetch).
    pub fn top_successors(&self, from_tool: &str, max_k: usize) -> Vec<(String, f64)> {
        if from_tool.is_empty() || max_k == 0 {
            return Vec::new();
        }
        let Ok(map) = self.edges.read() else {
            return Vec::new();
        };
        let Some(outgoing) = map.get(from_tool) else {
            return Vec::new();
        };
        let total: u64 = outgoing.values().sum();
        if total == 0 {
            return Vec::new();
        }
        let denom = total as f64 + TOOL_GRAPH_SMOOTHING_LAMBDA;
        let mut ranked: Vec<(String, f64)> = outgoing
            .iter()
            .filter_map(|(to_tool, &cnt)| {
                let prob = cnt as f64 / denom;
                match prob > 1e-4 {
                    true => Some((to_tool.clone(), prob)),
                    false => None,
                }
            })
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        ranked.truncate(max_k);
        ranked
    }

    pub fn edge_count(&self) -> usize {
        self.edges
            .read()
            .map(|m| m.values().map(HashMap::len).sum())
            .unwrap_or(0)
    }

    /// Returns the highest-frequency co-invocation tool transitions for telemetry inspection.
    pub fn top_edges(&self, limit: usize) -> Vec<ToolTransitionRecord> {
        let now = chrono::Utc::now();
        let mut rows: Vec<ToolTransitionRecord> = self
            .edges
            .read()
            .map(|m| {
                m.iter()
                    .flat_map(|(from_tool, inner)| {
                        inner.iter().map(move |(to_tool, &count)| ToolTransitionRecord {
                            from_tool: from_tool.clone(),
                            to_tool: to_tool.clone(),
                            count,
                            updated_at: now,
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        rows.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| a.from_tool.cmp(&b.from_tool))
                .then_with(|| a.to_tool.cmp(&b.to_tool))
        });
        rows.truncate(limit);
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn laplace_smoothed_transition_boosts_follow_ups_cleanly() {
        let graph = ToolTransitionGraph::new();
        for _ in 0..5 {
            assert!(graph.record_transition("mcp__sentry__list_issues", "mcp__linear__create_issue"));
        }
        assert!(!graph.record_transition("mcp__sentry__list_issues", "mcp__sentry__list_issues"));

        let boosts = graph.boosts_after("mcp__sentry__list_issues");
        let b = boosts
            .get("mcp__linear__create_issue")
            .copied()
            .unwrap_or(0.0);
        // 5 / (5 + 3) * 0.22 = 0.1375
        assert!(b > 0.12 && b < 0.15, "unexpected boost {b}");

        // Verify `top_successors` returns calibrated Laplace probabilities in descending order
        for _ in 0..2 {
            assert!(graph.record_transition("mcp__sentry__list_issues", "mcp__slack__send_message"));
        }
        let succs = graph.top_successors("mcp__sentry__list_issues", 2);
        assert_eq!(succs.len(), 2);
        assert_eq!(succs[0].0, "mcp__linear__create_issue");
        assert!((succs[0].1 - (5.0 / 10.0)).abs() < 1e-6);
        assert_eq!(succs[1].0, "mcp__slack__send_message");
        assert!((succs[1].1 - (2.0 / 10.0)).abs() < 1e-6);
    }
}
