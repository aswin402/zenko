//! Lightweight per-engine health & circuit-breaker table for `zsearch`.
//! Prevents slow, rate-limited, or temporarily broken upstream engines from stalling
//! parallel search fan-outs (zero background threads, zero busy-polling).

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use zenko_core::{ZSEARCH_CB_COOLDOWN_SECS, ZSEARCH_CB_FAILURE_THRESHOLD};

#[derive(Debug, Clone)]
pub struct EngineHealth {
    pub consecutive_failures: u32,
    pub total_calls: u64,
    pub total_failures: u64,
    pub ema_latency_ms: f64,
    pub open_until: Option<Instant>,
}

impl Default for EngineHealth {
    fn default() -> Self {
        Self {
            consecutive_failures: 0,
            total_calls: 0,
            total_failures: 0,
            ema_latency_ms: 0.0,
            open_until: None,
        }
    }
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

    /// Returns `true` when the engine is healthy or its cooldown window has elapsed (half-open probe).
    pub fn allow(&self, engine_id: &'static str) -> bool {
        let Ok(guard) = self.inner.lock() else {
            return true;
        };
        let Some(health) = guard.get(engine_id) else {
            return true;
        };
        match health.open_until {
            Some(until) => Instant::now() >= until,
            None => true,
        }
    }

    pub fn record_success(&self, engine_id: &'static str, latency_ms: u64) {
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        let entry = guard.entry(engine_id).or_default();
        entry.consecutive_failures = 0;
        entry.open_until = None;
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
}
