//! Per-tool Beta-Bernoulli Bayesian health posterior & 3-strike circuit breaker.
//!
//! Inspired by `tool-lattice`'s reliability tracking:
//! - Prior: `Beta(alpha=2.0, beta=0.5)` (`mean = 0.80`).
//! - Success: `alpha += 1.0`, `consecutive_failures = 0`.
//! - Failure: `beta += 1.5`, `consecutive_failures += 1`.
//! - Circuit Open: `consecutive_failures >= 3 && mean < 0.35` -> `0.25x` search multiplier
//!   and excluded from speculative/read-only caching so healthy siblings win automatically.
//! - Bounded evidence window (`alpha + beta <= 40.0`) prevents stale history lock-in.

use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::RwLock;
use zenko_core::{
    TOOL_HEALTH_CIRCUIT_MIN_MEAN, TOOL_HEALTH_CIRCUIT_OPEN_MULT, TOOL_HEALTH_CIRCUIT_STRIKES,
    TOOL_HEALTH_CLOSED_BASE_MULT, TOOL_HEALTH_FAILURE_BETA_DELTA,
    TOOL_HEALTH_HALF_OPEN_COOLDOWN_SECS, TOOL_HEALTH_HALF_OPEN_MULT,
    TOOL_HEALTH_MAX_EVIDENCE_WEIGHT, TOOL_HEALTH_PERSIST_HALFLIFE_HOURS,
    TOOL_HEALTH_PERSIST_RESET_STRIKES_HOURS, TOOL_HEALTH_PRIOR_ALPHA, TOOL_HEALTH_PRIOR_BETA,
    TOOL_HEALTH_SUCCESS_ALPHA_DELTA, ToolHealthRecord,
};

#[derive(Debug, Clone, Copy)]
pub struct ToolHealthState {
    pub alpha: f64,
    pub beta: f64,
    pub consecutive_failures: u32,
    pub total_calls: u64,
    pub last_failure_at: Option<DateTime<Utc>>,
}

impl Default for ToolHealthState {
    fn default() -> Self {
        Self {
            alpha: TOOL_HEALTH_PRIOR_ALPHA,
            beta: TOOL_HEALTH_PRIOR_BETA,
            consecutive_failures: 0,
            total_calls: 0,
            last_failure_at: None,
        }
    }
}

impl ToolHealthState {
    #[inline]
    pub fn posterior_mean(&self) -> f64 {
        let denom = (self.alpha + self.beta).max(1e-9);
        self.alpha / denom
    }

    #[inline]
    pub fn is_circuit_open(&self) -> bool {
        self.consecutive_failures >= TOOL_HEALTH_CIRCUIT_STRIKES
            && self.posterior_mean() < TOOL_HEALTH_CIRCUIT_MIN_MEAN
    }

    /// Returns `true` when an open circuit has waited past `TOOL_HEALTH_HALF_OPEN_COOLDOWN_SECS`
    /// and is eligible for an automatic in-memory recovery probe without waiting for a restart.
    #[inline]
    pub fn is_half_open_at(&self, now: DateTime<Utc>) -> bool {
        self.is_circuit_open()
            && self.last_failure_at.is_some_and(|ts| {
                (now - ts).num_seconds() >= TOOL_HEALTH_HALF_OPEN_COOLDOWN_SECS
            })
    }

    #[inline]
    pub fn ranking_multiplier(&self) -> f64 {
        self.ranking_multiplier_at(Utc::now())
    }

    #[inline]
    pub fn ranking_multiplier_at(&self, now: DateTime<Utc>) -> f64 {
        match (self.is_circuit_open(), self.is_half_open_at(now)) {
            (true, true) => TOOL_HEALTH_HALF_OPEN_MULT,
            (true, false) => TOOL_HEALTH_CIRCUIT_OPEN_MULT,
            (false, _) => {
                TOOL_HEALTH_CLOSED_BASE_MULT
                    + (1.0 - TOOL_HEALTH_CLOSED_BASE_MULT) * self.posterior_mean()
            }
        }
    }

    fn normalize_evidence_cap(&mut self) {
        let total = self.alpha + self.beta;
        if total > TOOL_HEALTH_MAX_EVIDENCE_WEIGHT {
            let scale = TOOL_HEALTH_MAX_EVIDENCE_WEIGHT / total;
            self.alpha = (self.alpha * scale).max(0.5);
            self.beta = (self.beta * scale).max(0.5);
        }
    }
}

#[derive(Debug, Default)]
pub struct ToolHealthTracker {
    states: RwLock<HashMap<String, ToolHealthState>>,
}

impl ToolHealthTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Hydrates persisted tool-health snapshots loaded from SQLite with exponential half-life
    /// decay toward the `Beta(2.0, 0.5)` prior so stale outages heal gracefully across restarts.
    pub fn hydrate_from_records(&self, records: &[ToolHealthRecord]) {
        let now = Utc::now();
        if let Ok(mut map) = self.states.write() {
            for rec in records {
                let elapsed_hours = (now - rec.updated_at).num_seconds().max(0) as f64 / 3600.0;
                let decay = 0.5f64.powf(elapsed_hours / TOOL_HEALTH_PERSIST_HALFLIFE_HOURS.max(0.1));
                let alpha = TOOL_HEALTH_PRIOR_ALPHA
                    + (rec.alpha - TOOL_HEALTH_PRIOR_ALPHA).max(0.0) * decay;
                let beta = TOOL_HEALTH_PRIOR_BETA
                    + (rec.beta - TOOL_HEALTH_PRIOR_BETA).max(0.0) * decay;
                let consecutive_failures =
                    match elapsed_hours >= TOOL_HEALTH_PERSIST_RESET_STRIKES_HOURS {
                        true => 0,
                        false => rec.consecutive_failures,
                    };
                let mut state = ToolHealthState {
                    alpha,
                    beta,
                    consecutive_failures,
                    total_calls: rec.total_calls,
                    last_failure_at: match consecutive_failures > 0 {
                        true => Some(rec.updated_at),
                        false => None,
                    },
                };
                state.normalize_evidence_cap();
                map.insert(rec.tool_name.clone(), state);
            }
        }
    }

    /// Records a real execution outcome (skipping policy denials or user cancellations)
    /// and returns a persistence-ready `ToolHealthRecord` snapshot.
    pub fn record_outcome(&self, tool_name: &str, succeeded: bool) -> ToolHealthRecord {
        let now = Utc::now();
        let mut snap = ToolHealthState::default();
        if let Ok(mut map) = self.states.write() {
            let entry = map.entry(tool_name.to_string()).or_default();
            entry.total_calls = entry.total_calls.saturating_add(1);
            match succeeded {
                true => {
                    entry.alpha += TOOL_HEALTH_SUCCESS_ALPHA_DELTA;
                    entry.consecutive_failures = 0;
                    entry.last_failure_at = None;
                }
                false => {
                    entry.beta += TOOL_HEALTH_FAILURE_BETA_DELTA;
                    entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
                    entry.last_failure_at = Some(now);
                }
            }
            entry.normalize_evidence_cap();
            snap = *entry;
        }
        ToolHealthRecord {
            tool_name: tool_name.to_string(),
            alpha: snap.alpha,
            beta: snap.beta,
            consecutive_failures: snap.consecutive_failures,
            total_calls: snap.total_calls,
            updated_at: now,
        }
    }

    pub fn snapshot(&self, tool_name: &str) -> ToolHealthState {
        self.states
            .read()
            .ok()
            .and_then(|map| map.get(tool_name).copied())
            .unwrap_or_default()
    }

    pub fn is_circuit_open(&self, tool_name: &str) -> bool {
        self.snapshot(tool_name).is_circuit_open()
    }

    pub fn ranking_multiplier(&self, tool_name: &str) -> f64 {
        self.snapshot(tool_name).ranking_multiplier()
    }

    /// Produces the full map of health ranking multipliers for `HybridSearchOverrides`.
    pub fn ranking_multipliers(&self) -> HashMap<String, f64> {
        self.states
            .read()
            .map(|map| {
                map.iter()
                    .map(|(k, v)| (k.clone(), v.ranking_multiplier()))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Resets a tool's Bayesian health posterior & circuit-breaker strikes back to the healthy prior.
    pub fn reset(&self, tool_name: &str) -> ToolHealthRecord {
        let fresh = ToolHealthState::default();
        if let Ok(mut map) = self.states.write() {
            map.insert(tool_name.to_string(), fresh);
        }
        ToolHealthRecord {
            tool_name: tool_name.to_string(),
            alpha: fresh.alpha,
            beta: fresh.beta,
            consecutive_failures: 0,
            total_calls: 0,
            updated_at: Utc::now(),
        }
    }

    /// Lists all tracked tool health states ordered with open circuits first, then lowest reliability.
    pub fn list_snapshots(&self) -> Vec<(String, ToolHealthState)> {
        let mut items: Vec<(String, ToolHealthState)> = self
            .states
            .read()
            .map(|map| map.iter().map(|(k, &v)| (k.clone(), v)).collect())
            .unwrap_or_default();
        items.sort_by(|(a_name, a), (b_name, b)| {
            b.is_circuit_open()
                .cmp(&a.is_circuit_open())
                .then_with(|| a.posterior_mean().total_cmp(&b.posterior_mean()))
                .then_with(|| a_name.cmp(b_name))
        });
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_strike_circuit_breaker_trips_and_recovers() {
        let tracker = ToolHealthTracker::new();
        assert!(!tracker.is_circuit_open("mcp__search__alpha_v1"));

        tracker.record_outcome("mcp__search__alpha_v1", false);
        assert!(!tracker.is_circuit_open("mcp__search__alpha_v1"));
        tracker.record_outcome("mcp__search__alpha_v1", false);
        assert!(!tracker.is_circuit_open("mcp__search__alpha_v1"));
        tracker.record_outcome("mcp__search__alpha_v1", false);
        assert!(tracker.is_circuit_open("mcp__search__alpha_v1"));
        assert!((tracker.ranking_multiplier("mcp__search__alpha_v1") - 0.25).abs() < 1e-9);

        // Recovery on half-open probe success immediately closes circuit
        tracker.record_outcome("mcp__search__alpha_v1", true);
        assert!(!tracker.is_circuit_open("mcp__search__alpha_v1"));
        assert!(tracker.ranking_multiplier("mcp__search__alpha_v1") > 0.75);
    }

    #[test]
    fn established_healthy_tool_resists_transient_blip() {
        let tracker = ToolHealthTracker::new();
        for _ in 0..10 {
            tracker.record_outcome("read_file", true);
        }
        for _ in 0..3 {
            tracker.record_outcome("read_file", false);
        }
        // Posterior mean remains well above 0.35 so established healthy tool does not flap
        assert!(!tracker.is_circuit_open("read_file"));
        assert!(tracker.snapshot("read_file").posterior_mean() > 0.60);
    }

    #[test]
    fn open_circuit_transitions_to_half_open_probe_after_cooldown() {
        let tracker = ToolHealthTracker::new();
        for _ in 0..3 {
            tracker.record_outcome("mcp__flaky__api", false);
        }
        let st = tracker.snapshot("mcp__flaky__api");
        assert!(st.is_circuit_open());
        let tripped_at = st.last_failure_at.expect("last_failure_at");
        assert!(!st.is_half_open_at(tripped_at + chrono::Duration::seconds(30)));
        assert!((st.ranking_multiplier_at(tripped_at + chrono::Duration::seconds(30)) - 0.25).abs() < 1e-9);

        let after_cooldown = tripped_at + chrono::Duration::seconds(TOOL_HEALTH_HALF_OPEN_COOLDOWN_SECS + 5);
        assert!(st.is_half_open_at(after_cooldown));
        assert!((st.ranking_multiplier_at(after_cooldown) - TOOL_HEALTH_HALF_OPEN_MULT).abs() < 1e-9);
    }
}
