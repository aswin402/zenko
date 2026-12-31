//! Empirical Universal Model Booster reliability ledger (`model_reliability`).
//! Tracks per-`(provider_kind, model_id, task_kind)` pass rates, tool-call error rates,
//! JSON coercion rates, adaptive retries, and escalations in SQLite so Zenko automatically
//! activates Compact Scaffolding Rails and Adaptive Tool-Schema Diet for empirically
//! high-friction models without hardcoding vendor or model lists.

use super::{SqliteStore, parse_dt};
use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use zenko_core::{
    MODEL_RELIABILITY_COERCION_HIGH_PASS_EXEMPT, MODEL_RELIABILITY_DEFAULT_LIMIT,
    MODEL_RELIABILITY_HIGH_COERCION_MIN_ERROR_RATE, MODEL_RELIABILITY_HIGH_COERCION_RATE,
    MODEL_RELIABILITY_HIGH_FRICTION_ERROR_RATE, MODEL_RELIABILITY_LOW_PASS_RATE,
    MODEL_RELIABILITY_MIN_TURNS, ModelReliabilityRecord, ModelTurnObservation, Result,
};

fn normalize_key(raw: &str, fallback: &str) -> String {
    let trimmed = raw.trim();
    match trimmed.is_empty() {
        true => fallback.to_string(),
        false => trimmed.to_string(),
    }
}

/// Computes deterministic Laplace-smoothed reliability metrics and empirical high-friction flag.
pub fn compute_model_reliability_metrics(
    turns_total: u64,
    turns_passed: u64,
    tool_calls: u64,
    tool_errors: u64,
    json_coercions: u64,
) -> (f64, f64, f64, f64, bool) {
    let pass_rate = match turns_total {
        0 => 1.0,
        n => ((turns_passed as f64) + 1.0) / ((n as f64) + 2.0),
    };
    let tool_error_rate = match tool_calls {
        0 => 0.0,
        n => (tool_errors as f64 / n as f64).clamp(0.0, 1.0),
    };
    let coercion_rate = match tool_calls {
        0 => 0.0,
        n => (json_coercions as f64 / n as f64).clamp(0.0, 1.0),
    };
    let reliability_score =
        (0.55 * pass_rate + 0.30 * (1.0 - tool_error_rate) + 0.15 * (1.0 - coercion_rate))
            .clamp(0.0, 1.0);
    let raw_pass_rate = match turns_total {
        0 => 1.0,
        n => turns_passed as f64 / n as f64,
    };
    let coercion_indicates_friction = coercion_rate >= MODEL_RELIABILITY_HIGH_COERCION_RATE
        && (tool_error_rate >= MODEL_RELIABILITY_HIGH_COERCION_MIN_ERROR_RATE
            || raw_pass_rate < MODEL_RELIABILITY_COERCION_HIGH_PASS_EXEMPT);
    let high_friction = turns_total >= MODEL_RELIABILITY_MIN_TURNS
        && (tool_error_rate >= MODEL_RELIABILITY_HIGH_FRICTION_ERROR_RATE
            || coercion_indicates_friction
            || raw_pass_rate < MODEL_RELIABILITY_LOW_PASS_RATE);
    (
        pass_rate,
        tool_error_rate,
        coercion_rate,
        reliability_score,
        high_friction,
    )
}

fn row_to_model_reliability(r: &rusqlite::Row<'_>) -> rusqlite::Result<ModelReliabilityRecord> {
    let turns_total = r.get::<_, i64>(3)?.max(0) as u64;
    let turns_passed = r.get::<_, i64>(4)?.max(0) as u64;
    let tool_calls = r.get::<_, i64>(5)?.max(0) as u64;
    let tool_errors = r.get::<_, i64>(6)?.max(0) as u64;
    let json_coercions = r.get::<_, i64>(7)?.max(0) as u64;
    let adaptive_retries = r.get::<_, i64>(8)?.max(0) as u64;
    let escalations = r.get::<_, i64>(9)?.max(0) as u64;
    let (pass_rate, tool_error_rate, coercion_rate, reliability_score, high_friction) =
        compute_model_reliability_metrics(
            turns_total,
            turns_passed,
            tool_calls,
            tool_errors,
            json_coercions,
        );
    Ok(ModelReliabilityRecord {
        provider_kind: r.get(0)?,
        model_id: r.get(1)?,
        task_kind: r.get(2)?,
        turns_total,
        turns_passed,
        tool_calls,
        tool_errors,
        json_coercions,
        adaptive_retries,
        escalations,
        pass_rate,
        tool_error_rate,
        coercion_rate,
        reliability_score,
        high_friction,
        updated_at: parse_dt(&r.get::<_, String>(10)?),
    })
}

impl SqliteStore {
    /// Atomically accumulates a single turn's empirical metrics into `model_reliability`.
    pub fn record_model_turn_reliability(
        &self,
        obs: &ModelTurnObservation,
    ) -> Result<ModelReliabilityRecord> {
        let provider = normalize_key(&obs.provider_kind, "unknown");
        let model = normalize_key(&obs.model_id, "unknown");
        let task_kind = normalize_key(&obs.task_kind, "standard");
        let now_str = Utc::now().to_rfc3339();
        let passed_inc: i64 = match obs.passed {
            true => 1,
            false => 0,
        };

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO model_reliability
                    (provider_kind, model_id, task_kind, turns_total, turns_passed,
                     tool_calls, tool_errors, json_coercions, adaptive_retries, escalations, updated_at)
                 VALUES (?1, ?2, ?3, 1, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(provider_kind, model_id, task_kind) DO UPDATE SET
                    turns_total = model_reliability.turns_total + 1,
                    turns_passed = model_reliability.turns_passed + excluded.turns_passed,
                    tool_calls = model_reliability.tool_calls + excluded.tool_calls,
                    tool_errors = model_reliability.tool_errors + excluded.tool_errors,
                    json_coercions = model_reliability.json_coercions + excluded.json_coercions,
                    adaptive_retries = model_reliability.adaptive_retries + excluded.adaptive_retries,
                    escalations = model_reliability.escalations + excluded.escalations,
                    updated_at = excluded.updated_at",
                params![
                    provider,
                    model,
                    task_kind,
                    passed_inc,
                    obs.tool_calls as i64,
                    obs.tool_errors as i64,
                    obs.json_coercions as i64,
                    obs.adaptive_retries as i64,
                    obs.escalations as i64,
                    now_str,
                ],
            )?;
            let rec = conn.query_row(
                "SELECT provider_kind, model_id, task_kind, turns_total, turns_passed,
                        tool_calls, tool_errors, json_coercions, adaptive_retries, escalations, updated_at
                 FROM model_reliability
                 WHERE provider_kind = ?1 AND model_id = ?2 AND task_kind = ?3",
                params![provider, model, task_kind],
                row_to_model_reliability,
            )?;
            Ok(rec)
        })
    }

    pub fn get_model_reliability(
        &self,
        provider_kind: &str,
        model_id: &str,
        task_kind: &str,
    ) -> Result<Option<ModelReliabilityRecord>> {
        let provider = normalize_key(provider_kind, "unknown");
        let model = normalize_key(model_id, "unknown");
        let kind = normalize_key(task_kind, "standard");
        self.with_conn(|conn| {
            let rec = conn
                .query_row(
                    "SELECT provider_kind, model_id, task_kind, turns_total, turns_passed,
                            tool_calls, tool_errors, json_coercions, adaptive_retries, escalations, updated_at
                     FROM model_reliability
                     WHERE provider_kind = ?1 AND model_id = ?2 AND task_kind = ?3",
                    params![provider, model, kind],
                    row_to_model_reliability,
                )
                .optional()?;
            Ok(rec)
        })
    }

    /// Returns `true` when empirical SQLite telemetry shows high friction for `(provider, model)`
    /// on either `task_kind` specifically or across all observed task kinds for that model.
    pub fn is_model_high_friction(
        &self,
        provider_kind: &str,
        model_id: &str,
        task_kind: &str,
    ) -> bool {
        if let Ok(Some(rec)) = self.get_model_reliability(provider_kind, model_id, task_kind)
            && rec.turns_total >= MODEL_RELIABILITY_MIN_TURNS
        {
            return rec.high_friction;
        }
        let provider = normalize_key(provider_kind, "unknown");
        let model = normalize_key(model_id, "unknown");
        let agg = self.with_conn(|conn| {
            let row = conn.query_row(
                "SELECT COALESCE(SUM(turns_total), 0), COALESCE(SUM(turns_passed), 0),
                        COALESCE(SUM(tool_calls), 0), COALESCE(SUM(tool_errors), 0),
                        COALESCE(SUM(json_coercions), 0)
                 FROM model_reliability
                 WHERE provider_kind = ?1 AND model_id = ?2",
                params![provider, model],
                |r| {
                    Ok((
                        r.get::<_, i64>(0)?.max(0) as u64,
                        r.get::<_, i64>(1)?.max(0) as u64,
                        r.get::<_, i64>(2)?.max(0) as u64,
                        r.get::<_, i64>(3)?.max(0) as u64,
                        r.get::<_, i64>(4)?.max(0) as u64,
                    ))
                },
            )?;
            Ok(row)
        });
        match agg {
            Ok((turns, passed, calls, errs, coercions)) => {
                compute_model_reliability_metrics(turns, passed, calls, errs, coercions).4
            }
            Err(_) => false,
        }
    }

    pub fn list_model_reliability(&self, limit: usize) -> Result<Vec<ModelReliabilityRecord>> {
        let cap = match limit {
            0 => MODEL_RELIABILITY_DEFAULT_LIMIT,
            n => n.clamp(1, 200),
        } as i64;
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT provider_kind, model_id, task_kind, turns_total, turns_passed,
                        tool_calls, tool_errors, json_coercions, adaptive_retries, escalations, updated_at
                 FROM model_reliability
                 ORDER BY turns_total DESC, updated_at DESC
                 LIMIT ?1",
            )?;
            let rows = stmt
                .query_map(params![cap], row_to_model_reliability)?
                .filter_map(std::result::Result::ok)
                .collect();
            Ok(rows)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::new_id;

    #[test]
    fn model_reliability_accumulates_and_flags_empirical_high_friction() {
        let dir = std::env::temp_dir().join(format!("zenko_mrel_{}", new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let store = SqliteStore::open(dir.join("test.db")).expect("open");

        // Healthy frontier model: 4 clean turns -> not high friction
        for _ in 0..4 {
            let rec = store
                .record_model_turn_reliability(&ModelTurnObservation {
                    provider_kind: "openrouter".into(),
                    model_id: "vendor/strong-model".into(),
                    task_kind: "orchestrated".into(),
                    passed: true,
                    tool_calls: 6,
                    tool_errors: 0,
                    json_coercions: 0,
                    adaptive_retries: 0,
                    escalations: 0,
                })
                .expect("record strong");
            assert!(!rec.high_friction);
        }
        assert!(!store.is_model_high_friction("openrouter", "vendor/strong-model", "orchestrated"));

        // High-coercion / high-error local model: flagged after MODEL_RELIABILITY_MIN_TURNS
        for i in 0..3 {
            let rec = store
                .record_model_turn_reliability(&ModelTurnObservation {
                    provider_kind: "ollama".into(),
                    model_id: "custom/local-coder".into(),
                    task_kind: "standard".into(),
                    passed: i != 1,
                    tool_calls: 5,
                    tool_errors: 2,
                    json_coercions: 2,
                    adaptive_retries: 1,
                    escalations: if i == 2 { 1 } else { 0 },
                })
                .expect("record local");
            if i + 1 >= MODEL_RELIABILITY_MIN_TURNS as usize {
                assert!(rec.high_friction, "expected high_friction once min turns met");
            }
        }
        assert!(store.is_model_high_friction("ollama", "custom/local-coder", "standard"));
        // Aggregate fallback also recognizes high friction on unseen task_kind for the same model
        assert!(store.is_model_high_friction("ollama", "custom/local-coder", "orchestrated"));

        let listed = store.list_model_reliability(10).expect("list");
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].model_id, "vendor/strong-model");
        assert_eq!(listed[1].escalations, 1);
        assert!(listed[0].reliability_score > listed[1].reliability_score);

        // High-pass frontier model with harmless zero-retry JSON coercions must NOT be misclassified
        let (_, _, coerce_rate, _, high_friction) =
            compute_model_reliability_metrics(142, 138, 814, 68, 280);
        assert!(coerce_rate > 0.30);
        assert!(
            !high_friction,
            "97%-pass low-error model with silent coercions must not trigger high_friction"
        );
        // Struggling model with high coercions AND elevated error rate MUST still trigger high_friction
        let (_, _, _, _, struggling_friction) =
            compute_model_reliability_metrics(10, 7, 40, 8, 12);
        assert!(struggling_friction);

        let _ = std::fs::remove_dir_all(dir);
    }
}
