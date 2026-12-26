//! SQLite persistence for declarative Workflow execution history (`workflow_runs`) and
//! closed-loop aggregated per-workflow telemetry (`WorkflowTelemetry`).

use super::{SqliteStore, parse_dt};
use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use std::collections::{BTreeSet, HashMap};
use zenko_core::{
    Result, WORKFLOW_RUN_DEFAULT_LIMIT, WorkflowRunRecord, WorkflowRunStatus, WorkflowStageOutcome,
    WorkflowTelemetry, WorkflowTrajectoryRecord,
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
        checkpoint_id: r.get(11)?,
        resumed_from_run_id: r.get(12)?,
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
                  total_retries, duration_ms, stage_outcomes_json, summary, created_at,
                  checkpoint_id, resumed_from_run_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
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
                    run.checkpoint_id,
                    run.resumed_from_run_id,
                ],
            )?;
            Ok(())
        })
    }

    /// Loads one persisted workflow run by ID (used for failed-stage resume).
    pub fn get_workflow_run(&self, id: &str) -> Result<Option<WorkflowRunRecord>> {
        let clean = id.trim();
        if clean.is_empty() {
            return Ok(None);
        }
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, workflow_slug, session_id, workspace_dir, goal_override, status,
                        total_retries, duration_ms, stage_outcomes_json, summary, created_at,
                        checkpoint_id, resumed_from_run_id
                 FROM workflow_runs
                 WHERE id = ?1",
                params![clean],
                row_to_workflow_run,
            )
            .optional()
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
                            total_retries, duration_ms, stage_outcomes_json, summary, created_at,
                            checkpoint_id, resumed_from_run_id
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
                            total_retries, duration_ms, stage_outcomes_json, summary, created_at,
                            checkpoint_id, resumed_from_run_id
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

    /// Records Turn-0 workflow recommendations for adoption-rate closed-loop telemetry.
    pub fn record_workflow_recommended(&self, slugs: &[String]) -> Result<usize> {
        let unique: BTreeSet<String> = slugs
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if unique.is_empty() {
            return Ok(0);
        }
        let now_str = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let mut count = 0usize;
            for slug in &unique {
                conn.execute(
                    "INSERT INTO workflow_adoption
                     (workflow_slug, recommended_count, adopted_count, last_recommended_at, updated_at)
                     VALUES (?1, 1, 0, ?2, ?2)
                     ON CONFLICT(workflow_slug) DO UPDATE SET
                        recommended_count = workflow_adoption.recommended_count + 1,
                        last_recommended_at = excluded.last_recommended_at,
                        updated_at = excluded.updated_at",
                    params![slug, now_str],
                )?;
                count += 1;
            }
            Ok(count)
        })
    }

    /// Records a workflow execution triggered from a live session (tracks adoption vs recommendations).
    pub fn record_workflow_adopted(&self, slug: &str) -> Result<()> {
        let clean = slug.trim().to_ascii_lowercase();
        if clean.is_empty() {
            return Ok(());
        }
        let now_str = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO workflow_adoption
                 (workflow_slug, recommended_count, adopted_count, last_recommended_at, updated_at)
                 VALUES (?1, 0, 1, NULL, ?2)
                 ON CONFLICT(workflow_slug) DO UPDATE SET
                    adopted_count = workflow_adoption.adopted_count + 1,
                    updated_at = excluded.updated_at",
                params![clean, now_str],
            )?;
            Ok(())
        })
    }

    /// Computes aggregated pass-rate, retry, duration, and adoption telemetry across all workflows.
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
                    recommended_count: 0,
                    adopted_count: 0,
                    adoption_rate: 0.0,
                    last_recommended_at: None,
                })
            })?;
            for rec in iter.filter_map(std::result::Result::ok) {
                map.insert(rec.slug.clone(), rec);
            }

            if let Ok(mut adopt_stmt) = conn.prepare(
                "SELECT workflow_slug, recommended_count, adopted_count, last_recommended_at
                 FROM workflow_adoption",
            ) && let Ok(rows) = adopt_stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?.max(0) as u64,
                    r.get::<_, i64>(2)?.max(0) as u64,
                    r.get::<_, Option<String>>(3)?.map(|s| parse_dt(&s)),
                ))
            }) {
                for (slug, rec_cnt, adopt_cnt, last_rec) in rows.filter_map(std::result::Result::ok)
                {
                    let rate = match rec_cnt > 0 {
                        true => ((adopt_cnt as f64) / (rec_cnt as f64)).clamp(0.0, 1.0),
                        false => 0.0,
                    };
                    let entry = map.entry(slug.clone()).or_insert_with(|| WorkflowTelemetry {
                        slug,
                        ..WorkflowTelemetry::default()
                    });
                    entry.recommended_count = rec_cnt;
                    entry.adopted_count = adopt_cnt;
                    entry.adoption_rate = rate;
                    entry.last_recommended_at = last_rec;
                }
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

    /// Upserts one observed successful multi-stage trajectory for cross-session AWM workflow mining.
    pub fn record_workflow_trajectory(
        &self,
        signature: &str,
        repo_scope: &str,
        label: &str,
        verify_argv: &[String],
        tool_subset: &[String],
        session_id: &str,
    ) -> Result<WorkflowTrajectoryRecord> {
        let now = Utc::now();
        let now_str = now.to_rfc3339();
        let clean_sig = signature.trim();
        let clean_scope = repo_scope.trim();
        let clean_label = label.trim();
        let clean_sid = session_id.trim();

        self.with_conn(|conn| {
            let existing: Option<(String, String, String, i64, Option<String>)> = conn
                .query_row(
                    "SELECT verify_argv_json, tool_subset_json, sample_sessions_json, occurrences, promoted_slug
                     FROM workflow_trajectories WHERE signature = ?1",
                    params![clean_sig],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?;

            let (merged_verify, merged_tools, merged_sessions, next_occ, promoted_slug) =
                match existing {
                    Some((verify_raw, tools_raw, sess_raw, occ, promoted)) => {
                        let prev_verify: Vec<String> =
                            serde_json::from_str(&verify_raw).unwrap_or_default();
                        let next_verify = match verify_argv.is_empty() {
                            true => prev_verify,
                            false => verify_argv.to_vec(),
                        };
                        let mut tools: BTreeSet<String> =
                            serde_json::from_str::<Vec<String>>(&tools_raw)
                                .unwrap_or_default()
                                .into_iter()
                                .collect();
                        for t in tool_subset {
                            tools.insert(t.clone());
                        }
                        let mut sessions: Vec<String> =
                            serde_json::from_str(&sess_raw).unwrap_or_default();
                        if !clean_sid.is_empty() && !sessions.iter().any(|s| s == clean_sid) {
                            sessions.push(clean_sid.to_string());
                            if sessions.len() > 16 {
                                let drop = sessions.len() - 16;
                                sessions.drain(0..drop);
                            }
                        }
                        (
                            next_verify,
                            tools.into_iter().collect::<Vec<_>>(),
                            sessions,
                            (occ + 1).max(1) as u64,
                            promoted,
                        )
                    }
                    None => {
                        let sessions = match clean_sid.is_empty() {
                            true => Vec::new(),
                            false => vec![clean_sid.to_string()],
                        };
                        (
                            verify_argv.to_vec(),
                            tool_subset.to_vec(),
                            sessions,
                            1u64,
                            None,
                        )
                    }
                };

            let verify_json =
                serde_json::to_string(&merged_verify).unwrap_or_else(|_| "[]".into());
            let tools_json = serde_json::to_string(&merged_tools).unwrap_or_else(|_| "[]".into());
            let sess_json =
                serde_json::to_string(&merged_sessions).unwrap_or_else(|_| "[]".into());

            conn.execute(
                "INSERT INTO workflow_trajectories
                 (signature, repo_scope, label, verify_argv_json, tool_subset_json,
                  sample_sessions_json, occurrences, promoted_slug, last_seen_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(signature) DO UPDATE SET
                    label = excluded.label,
                    verify_argv_json = CASE
                        WHEN excluded.verify_argv_json != '[]' THEN excluded.verify_argv_json
                        ELSE workflow_trajectories.verify_argv_json
                    END,
                    tool_subset_json = excluded.tool_subset_json,
                    sample_sessions_json = excluded.sample_sessions_json,
                    occurrences = excluded.occurrences,
                    last_seen_at = excluded.last_seen_at",
                params![
                    clean_sig,
                    clean_scope,
                    clean_label,
                    verify_json,
                    tools_json,
                    sess_json,
                    next_occ as i64,
                    promoted_slug,
                    now_str,
                ],
            )?;

            Ok(WorkflowTrajectoryRecord {
                signature: clean_sig.to_string(),
                repo_scope: clean_scope.to_string(),
                label: clean_label.to_string(),
                verify_argv: merged_verify,
                tool_subset: merged_tools,
                sample_sessions: merged_sessions,
                occurrences: next_occ,
                promoted_slug,
                last_seen_at: now,
            })
        })
    }

    pub fn mark_workflow_trajectory_promoted(&self, signature: &str, slug: &str) -> Result<()> {
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE workflow_trajectories SET promoted_slug = ?1 WHERE signature = ?2",
                params![slug.trim(), signature.trim()],
            )?;
            Ok(())
        })
    }

    pub fn list_workflow_trajectories(
        &self,
        repo_scope: Option<&str>,
        limit: usize,
    ) -> Result<Vec<WorkflowTrajectoryRecord>> {
        let cap = limit.clamp(1, 100) as i64;
        let filter = repo_scope.map(str::trim).filter(|s| !s.is_empty());
        self.with_conn(|conn| {
            let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<WorkflowTrajectoryRecord> {
                let verify_raw: String = r.get(3)?;
                let tools_raw: String = r.get(4)?;
                let sess_raw: String = r.get(5)?;
                Ok(WorkflowTrajectoryRecord {
                    signature: r.get(0)?,
                    repo_scope: r.get(1)?,
                    label: r.get(2)?,
                    verify_argv: serde_json::from_str(&verify_raw).unwrap_or_default(),
                    tool_subset: serde_json::from_str(&tools_raw).unwrap_or_default(),
                    sample_sessions: serde_json::from_str(&sess_raw).unwrap_or_default(),
                    occurrences: r.get::<_, i64>(6)?.max(0) as u64,
                    promoted_slug: r.get(7)?,
                    last_seen_at: parse_dt(&r.get::<_, String>(8)?),
                })
            };
            match filter {
                Some(scope) => {
                    let mut stmt = conn.prepare(
                        "SELECT signature, repo_scope, label, verify_argv_json, tool_subset_json,
                                sample_sessions_json, occurrences, promoted_slug, last_seen_at
                         FROM workflow_trajectories
                         WHERE repo_scope = ?1
                         ORDER BY occurrences DESC, last_seen_at DESC
                         LIMIT ?2",
                    )?;
                    Ok(stmt
                        .query_map(params![scope, cap], map_row)?
                        .filter_map(std::result::Result::ok)
                        .collect())
                }
                None => {
                    let mut stmt = conn.prepare(
                        "SELECT signature, repo_scope, label, verify_argv_json, tool_subset_json,
                                sample_sessions_json, occurrences, promoted_slug, last_seen_at
                         FROM workflow_trajectories
                         ORDER BY occurrences DESC, last_seen_at DESC
                         LIMIT ?1",
                    )?;
                    Ok(stmt
                        .query_map(params![cap], map_row)?
                        .filter_map(std::result::Result::ok)
                        .collect())
                }
            }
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
            checkpoint_id: Some("cp_test_1".into()),
            resumed_from_run_id: None,
            summary: Some("ok".into()),
            created_at: Utc::now(),
        };
        let r2 = WorkflowRunRecord {
            id: format!("wfr_{}", new_id()),
            status: WorkflowRunStatus::Failed,
            total_retries: 2,
            duration_ms: 800,
            resumed_from_run_id: Some(r1.id.clone()),
            ..r1.clone()
        };
        store.record_workflow_run(&r1).expect("r1");
        store.record_workflow_run(&r2).expect("r2");
        let fetched = store.get_workflow_run(&r2.id).expect("get").expect("some");
        assert_eq!(fetched.checkpoint_id.as_deref(), Some("cp_test_1"));
        assert_eq!(fetched.resumed_from_run_id.as_deref(), Some(r1.id.as_str()));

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

        // Phase 3: workflow adoption telemetry joins cleanly with run stats (and recommended-only slugs)
        store
            .record_workflow_recommended(&["bugfix-verify-loop".into(), "never-run-wf".into()])
            .expect("rec1");
        store
            .record_workflow_recommended(&["bugfix-verify-loop".into()])
            .expect("rec2");
        store.record_workflow_adopted("bugfix-verify-loop").expect("adopt");
        let tel_after = store.workflow_telemetry_for("bugfix-verify-loop");
        assert_eq!(tel_after.recommended_count, 2);
        assert_eq!(tel_after.adopted_count, 1);
        assert!((tel_after.adoption_rate - 0.5).abs() < 1e-6);
        let rec_only = store.workflow_telemetry_for("never-run-wf");
        assert_eq!(rec_only.recommended_count, 1);
        assert_eq!(rec_only.adopted_count, 0);
        assert_eq!(rec_only.total_runs, 0);

        let _ = std::fs::remove_file(path);
    }
}
