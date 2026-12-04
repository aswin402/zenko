//! SQLite persistence for declarative Workflow execution history (`workflow_runs`) and
//! closed-loop aggregated per-workflow telemetry (`WorkflowTelemetry`).

use super::{SqliteStore, parse_dt};
use rusqlite::params;
use std::collections::HashMap;
use zenko_core::{
    Result, WORKFLOW_RUN_DEFAULT_LIMIT, WorkflowRunRecord, WorkflowRunStatus, WorkflowStageOutcome,
    WorkflowTelemetry,
};

fn row_to_workflow_run(r: &rusqlite::Row<'_>) -> rusqlite::Result<WorkflowRunRecord> {
    let stages_raw: String = r.get(8)?;
    let stage_outcomes: Vec<WorkflowStageOutcome> =
        serde_json::from_str(&stages_raw).unwrap_or_default();
    Ok(WorkflowRunRecord {
        id: r.get(0)?,
        workflow_slug: r.get(1)?,
        session_id: r.get(2)?,
        workspace_dir: r.get(3)?,
        goal_override: r.get(4)?,
        status: WorkflowRunStatus::from_str_loose(&r.get::<_, String>(5)?),
        total_retries: r.get::<_, i64>(6)?.max(0) as u32,
        duration_ms: r.get::<_, i64>(7)?.max(0) as u64,
        stage_outcomes,
        summary: r.get(9)?,
        created_at: parse_dt(&r.get::<_, String>(10)?),
    })
}

impl SqliteStore {
    /// Persists one completed declarative workflow run.
    pub fn record_workflow_run(&self, run: &WorkflowRunRecord) -> Result<()> {
        let stages_json =
            serde_json::to_string(&run.stage_outcomes).unwrap_or_else(|_| "[]".into());
        let created_str = run.created_at.to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO workflow_runs
                 (id, workflow_slug, session_id, workspace_dir, goal_override, status,
                  total_retries, duration_ms, stage_outcomes_json, summary, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    run.id,
                    run.workflow_slug,
                    run.session_id,
                    run.workspace_dir,
                    run.goal_override,
                    run.status.as_str(),
                    i64::from(run.total_retries),
                    run.duration_ms as i64,
                    stages_json,
                    run.summary,
                    created_str,
                ],
            )?;
            Ok(())
        })
    }

    /// Lists recent workflow runs (optionally filtered to one `workflow_slug`).
    pub fn list_workflow_runs(
        &self,
        slug: Option<&str>,
        limit: usize,
    ) -> Result<Vec<WorkflowRunRecord>> {
        let cap = match limit {
            0 => WORKFLOW_RUN_DEFAULT_LIMIT,
            n => n.clamp(1, 200),
        } as i64;
        let filter = slug.map(str::trim).filter(|s| !s.is_empty());
        self.with_conn(|conn| match filter {
            Some(s) => {
                let mut stmt = conn.prepare(
                    "SELECT id, workflow_slug, session_id, workspace_dir, goal_override, status,
                            total_retries, duration_ms, stage_outcomes_json, summary, created_at
                     FROM workflow_runs
                     WHERE workflow_slug = ?1
                     ORDER BY created_at DESC
                     LIMIT ?2",
                )?;
                let rows = stmt
                    .query_map(params![s, cap], row_to_workflow_run)?
                    .filter_map(std::result::Result::ok)
                    .collect();
                Ok(rows)
            }
            None => {
                let mut stmt = conn.prepare(
                    "SELECT id, workflow_slug, session_id, workspace_dir, goal_override, status,
                            total_retries, duration_ms, stage_outcomes_json, summary, created_at
                     FROM workflow_runs
                     ORDER BY created_at DESC
                     LIMIT ?1",
                )?;
                let rows = stmt
                    .query_map(params![cap], row_to_workflow_run)?
                    .filter_map(std::result::Result::ok)
                    .collect();
                Ok(rows)
            }
        })
    }

    /// Computes aggregated pass-rate, retry, and duration telemetry across all executed workflows.
    pub fn workflow_telemetry_map(&self) -> Result<HashMap<String, WorkflowTelemetry>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT workflow_slug,
                        COUNT(*) AS total_runs,
                        SUM(CASE WHEN status = 'succeeded' THEN 1 ELSE 0 END) AS passed_runs,
                        SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END) AS failed_runs,
                        SUM(total_retries) AS total_retries,
                        AVG(duration_ms) AS avg_duration_ms,
                        MAX(created_at) AS last_run_at
                 FROM workflow_runs
                 GROUP BY workflow_slug",
            )?;
            let mut map = HashMap::new();
            let iter = stmt.query_map([], |r| {
                let slug: String = r.get(0)?;
                let total_runs = r.get::<_, i64>(1)?.max(0) as u64;
                let passed_runs = r.get::<_, Option<i64>>(2)?.unwrap_or(0).max(0) as u64;
                let failed_runs = r.get::<_, Option<i64>>(3)?.unwrap_or(0).max(0) as u64;
                let total_retries = r.get::<_, Option<i64>>(4)?.unwrap_or(0).max(0) as u64;
                let avg_duration_ms = r.get::<_, Option<f64>>(5)?.unwrap_or(0.0).max(0.0) as u64;
                let last_run_at = r.get::<_, Option<String>>(6)?.map(|s| parse_dt(&s));
                let pass_rate = match total_runs > 0 {
                    true => (passed_runs as f64) / (total_runs as f64),
                    false => 0.0,
                };
                Ok(WorkflowTelemetry {
                    slug,
                    total_runs,
                    passed_runs,
                    failed_runs,
                    total_retries,
                    avg_duration_ms,
                    pass_rate,
                    last_run_at,
                })
            })?;
            for rec in iter.filter_map(std::result::Result::ok) {
                map.insert(rec.slug.clone(), rec);
            }
            Ok(map)
        })
    }

    pub fn workflow_telemetry_for(&self, slug: &str) -> WorkflowTelemetry {
        self.workflow_telemetry_map()
            .ok()
            .and_then(|mut m| m.remove(slug))
            .unwrap_or_else(|| WorkflowTelemetry {
                slug: slug.to_string(),
                ..WorkflowTelemetry::default()
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use zenko_core::{WorkflowStageKind, new_id};

    #[test]
    fn workflow_runs_persist_and_aggregate_telemetry() {
        let path = std::env::temp_dir().join(format!("zenko_wf_runs_{}.db", new_id()));
        let store = SqliteStore::open(&path).expect("open");

        let r1 = WorkflowRunRecord {
            id: format!("wfr_{}", new_id()),
            workflow_slug: "bugfix-verify-loop".into(),
            session_id: Some("sess_1".into()),
            workspace_dir: "/tmp/ws".into(),
            goal_override: Some("Fix parser".into()),
            status: WorkflowRunStatus::Succeeded,
            total_retries: 1,
            duration_ms: 420,
            stage_outcomes: vec![WorkflowStageOutcome {
                stage_id: "recon".into(),
                kind: WorkflowStageKind::ParallelFanOut,
                succeeded: true,
                attempts: 1,
                exit_code: Some(0),
                duration_ms: 40,
                output_excerpt: "clean".into(),
            }],
            summary: Some("ok".into()),
            created_at: Utc::now(),
        };
        let r2 = WorkflowRunRecord {
            id: format!("wfr_{}", new_id()),
            status: WorkflowRunStatus::Failed,
            total_retries: 2,
            duration_ms: 800,
            ..r1.clone()
        };
        store.record_workflow_run(&r1).expect("r1");
        store.record_workflow_run(&r2).expect("r2");

        let listed = store
            .list_workflow_runs(Some("bugfix-verify-loop"), 10)
            .expect("list");
        assert_eq!(listed.len(), 2);
        let tel = store.workflow_telemetry_for("bugfix-verify-loop");
        assert_eq!(tel.total_runs, 2);
        assert_eq!(tel.passed_runs, 1);
        assert_eq!(tel.failed_runs, 1);
        assert_eq!(tel.total_retries, 3);
        assert!((tel.pass_rate - 0.5).abs() < 1e-6);

        let _ = std::fs::remove_file(path);
    }
}
