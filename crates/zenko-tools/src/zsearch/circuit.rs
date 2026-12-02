//! Lightweight per-engine health, circuit-breaker, and token-bucket rate limiter for `zsearch`.
//! Prevents slow, rate-limited, or temporarily broken upstream engines from stalling
//! parallel search fan-outs or triggering IP bans (zero background threads, zero busy-polling).

use serde::Serialize;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use zenko_core::{
    ZSEARCH_CB_COOLDOWN_SECS, ZSEARCH_CB_FAILURE_THRESHOLD, ZSEARCH_RATE_LIMIT_BURST_CAP,
    ZSEARCH_RATE_LIMIT_DEFAULT_RPM, ZSEARCH_RETRY_AFTER_MAX_SECS, ZSEARCH_RETRY_AFTER_MIN_SECS,
    find_zsearch_engine,
};

#[derive(Debug, Clone)]
pub struct EngineHealth {
    pub consecutive_failures: u32,
    pub total_calls: u64,
    pub total_failures: u64,
    pub rate_limit_hits: u64,
    pub ema_latency_ms: f64,
    pub open_until: Option<Instant>,
    pub rate_limited_until: Option<Instant>,
    pub tokens: f64,
    pub last_refill: Option<Instant>,
}

impl Default for EngineHealth {
    fn default() -> Self {
        Self {
            consecutive_failures: 0,
            total_calls: 0,
            total_failures: 0,
            rate_limit_hits: 0,
            ema_latency_ms: 0.0,
            open_until: None,
            rate_limited_until: None,
            tokens: ZSEARCH_RATE_LIMIT_BURST_CAP as f64,
            last_refill: None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct EngineHealthSummary {
    pub engine: String,
    pub label: String,
    pub max_rpm: u32,
    pub total_calls: u64,
    pub total_failures: u64,
    pub rate_limit_hits: u64,
    pub ema_latency_ms: u64,
    pub state: &'static str,
    pub cooldown_remaining_secs: u64,
}

pub struct CircuitBreakerTable {
    failure_threshold: u32,
    cooldown: Duration,
    inner: Mutex<HashMap<&'static str, EngineHealth>>,
}

impl Default for CircuitBreakerTable {
    fn default() -> Self {
        Self::new(
            ZSEARCH_CB_FAILURE_THRESHOLD,
            Duration::from_secs(ZSEARCH_CB_COOLDOWN_SECS),
        )
    }
}

impl CircuitBreakerTable {
    pub fn new(failure_threshold: u32, cooldown: Duration) -> Self {
        Self {
            failure_threshold: failure_threshold.max(1),
            cooldown,
            inner: Mutex::new(HashMap::new()),
        }
    }

    fn engine_max_rpm(engine_id: &str) -> u32 {
        find_zsearch_engine(engine_id)
            .map(|d| d.max_rpm)
            .unwrap_or(ZSEARCH_RATE_LIMIT_DEFAULT_RPM)
            .max(1)
    }

    /// Returns `true` when the engine is healthy and neither circuit-open nor in `Retry-After` cooldown.
    pub fn allow(&self, engine_id: &'static str) -> bool {
        let Ok(guard) = self.inner.lock() else {
            return true;
        };
        let Some(health) = guard.get(engine_id) else {
            return true;
        };
        let now = Instant::now();
        if let Some(until) = health.open_until
            && now < until
        {
            return false;
        }
        if let Some(until) = health.rate_limited_until
            && now < until
        {
            return false;
        }
        true
    }

    /// Attempts to consume 1 token from the engine's per-minute token bucket (zero-thread pacing).
    /// Returns `false` if the engine is in cooldown or burst-throttled.
    pub fn try_acquire_slot(&self, engine_id: &'static str) -> bool {
        let Ok(mut guard) = self.inner.lock() else {
            return true;
        };
        let now = Instant::now();
        let max_rpm = Self::engine_max_rpm(engine_id);
        let burst = (ZSEARCH_RATE_LIMIT_BURST_CAP as f64).min(max_rpm as f64).max(1.0);
        let entry = guard.entry(engine_id).or_insert_with(|| EngineHealth {
            tokens: burst,
            last_refill: Some(now),
            ..Default::default()
        });
        if let Some(until) = entry.open_until
            && now < until
        {
            return false;
        }
        if let Some(until) = entry.rate_limited_until
            && now < until
        {
            return false;
        }
        let elapsed_secs = entry
            .last_refill
            .map(|prev| now.saturating_duration_since(prev).as_secs_f64())
            .unwrap_or(60.0);
        let refill = elapsed_secs * (max_rpm as f64 / 60.0);
        entry.tokens = (entry.tokens + refill).min(burst);
        entry.last_refill = Some(now);
        if entry.tokens >= 1.0 {
            entry.tokens -= 1.0;
            true
        } else {
            entry.rate_limit_hits = entry.rate_limit_hits.saturating_add(1);
            false
        }
    }

    /// Applies an explicit upstream `Retry-After` / HTTP 429 / 202 cooldown without tripping global failures.
    pub fn record_rate_limit(&self, engine_id: &'static str, retry_after_secs: u64) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        let secs = retry_after_secs.clamp(ZSEARCH_RETRY_AFTER_MIN_SECS, ZSEARCH_RETRY_AFTER_MAX_SECS);
        let now = Instant::now();
        let entry = guard.entry(engine_id).or_default();
        entry.total_calls = entry.total_calls.saturating_add(1);
        entry.rate_limit_hits = entry.rate_limit_hits.saturating_add(1);
        entry.tokens = 0.0;
        entry.last_refill = Some(now);
        entry.rate_limited_until = Some(now + Duration::from_secs(secs));
    }

    pub fn record_success(&self, engine_id: &'static str, latency_ms: u64) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        let entry = guard.entry(engine_id).or_default();
        entry.consecutive_failures = 0;
        entry.open_until = None;
        entry.rate_limited_until = None;
        entry.total_calls = entry.total_calls.saturating_add(1);
        let sample = latency_ms as f64;
        entry.ema_latency_ms = match entry.total_calls {
            1 => sample,
            _ => entry.ema_latency_ms * 0.75 + sample * 0.25,
        };
    }

    pub fn record_failure(&self, engine_id: &'static str, latency_ms: u64) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        let entry = guard.entry(engine_id).or_default();
        entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
        entry.total_calls = entry.total_calls.saturating_add(1);
        entry.total_failures = entry.total_failures.saturating_add(1);
        let sample = latency_ms as f64;
        entry.ema_latency_ms = match entry.total_calls {
            1 => sample,
            _ => entry.ema_latency_ms * 0.75 + sample * 0.25,
        };
        if entry.consecutive_failures >= self.failure_threshold {
            entry.open_until = Some(Instant::now() + self.cooldown);
        }
    }

    pub fn snapshot(&self) -> HashMap<&'static str, EngineHealth> {
        self.inner.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn snapshot_summary(&self) -> Vec<EngineHealthSummary> {
        let map = self.snapshot();
        let now = Instant::now();
        let mut out: Vec<EngineHealthSummary> = map
            .into_iter()
            .map(|(eid, h)| {
                let desc = find_zsearch_engine(eid);
                let (state, rem) = match (h.open_until, h.rate_limited_until) {
                    (Some(until), _) if until > now => (
                        "circuit_open",
                        until.saturating_duration_since(now).as_secs(),
                    ),
                    (_, Some(until)) if until > now => (
                        "rate_limited",
                        until.saturating_duration_since(now).as_secs(),
                    ),
                    _ => ("healthy", 0),
                };
                EngineHealthSummary {
                    engine: eid.to_string(),
                    label: desc.map(|d| d.label).unwrap_or(eid).to_string(),
                    max_rpm: desc
                        .map(|d| d.max_rpm)
                        .unwrap_or(ZSEARCH_RATE_LIMIT_DEFAULT_RPM),
                    total_calls: h.total_calls,
                    total_failures: h.total_failures,
                    rate_limit_hits: h.rate_limit_hits,
                    ema_latency_ms: h.ema_latency_ms.round() as u64,
                    state,
                    cooldown_remaining_secs: rem,
                }
            })
            .collect();
        out.sort_by(|a, b| a.engine.cmp(&b.engine));
        out
    }
}
