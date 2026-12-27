//! Pure-Rust, Zero-LLM Offline Self-Improvement Benchmark & Regression Eval Harness.
//!
//! Deterministically replays stored `MemoryKind::Case` / `Feedback` troubleshooting entries
//! against live hierarchical `zenko://` retrieval (`Recall@K` + `MRR`), audits skill friction
//! regressions, computes chronological workflow pass-rate deltas, summarizes closed-loop
//! `context_outcomes` utility & Universal Model Booster reliability, and outputs concrete
//! regression recommendations (zero regex, zero `.unwrap()`, zero network calls).

use chrono::Utc;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;
use zenko_core::{
    CONTEXT_OUTCOME_DEFAULT_LIMIT, CONTEXT_URI_SCHEME, EVAL_DEFAULT_CASE_LIMIT,
    EVAL_DEFAULT_RUN_LIMIT, EVAL_HEALTHY_MIN_COMPOSITE, EVAL_RETRIEVAL_TOP_K,
    EVAL_WARN_MIN_COMPOSITE, EvalCaseReplayItem, EvalSkillRegressionItem, EvalWorkflowDeltaItem,
    MODEL_RELIABILITY_DEFAULT_LIMIT, MemoryEntry, MemoryKind, Result, SelfImprovementEvalReport,
    SkillHealthStatus, SkillsConfig, WorkflowRunRecord, WorkflowRunStatus, compact_preview,
};
use zenko_memory::{
    SnapshotManager, SqliteStore, filter_query_terms, hierarchical_retrieve,
    project_scope_for_workspace,
};

/// Extracts a realistic deterministic diagnostic query from a recorded `Case` or `Feedback` entry
/// (prefers explicit `Symptom:` line when present, falling back to title + first line, zero regex).
fn build_case_replay_query(entry: &MemoryEntry) -> String {
    let symptom_line = entry.content.lines().find_map(|raw| {
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();
        lower
            .strip_prefix("symptom:")
            .map(|_| trimmed[8..].trim())
            .filter(|s| s.len() >= 8)
    });
    let raw = match symptom_line {
        Some(sym) => format!("{} {sym}", entry.title),
        None => {
            let first = entry
                .content
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .unwrap_or("");
            format!("{} {first}", entry.title)
        }
    };
    let terms: Vec<String> = filter_query_terms(&raw).into_iter().take(10).collect();
    match terms.is_empty() {
        true => compact_preview(&entry.title, 96),
        false => terms.join(" "),
    }
}

/// Computes chronological workflow pass-rate delta comparing the newer half of runs against
/// the older half (runs arrive newest-first from SQLite).
fn compute_workflow_pass_delta(runs: &[&WorkflowRunRecord]) -> (f64, f64, f64) {
    if runs.is_empty() {
        return (1.0, 1.0, 0.0);
    }
    let total = runs.len() as f64;
    let passed = runs
        .iter()
        .filter(|r| r.status == WorkflowRunStatus::Succeeded)
        .count() as f64;
    let overall = passed / total;
    if runs.len() < 2 {
        return (overall, overall, 0.0);
    }
    let split = runs.len() / 2;
    let recent_slice = &runs[..split];
    let older_slice = &runs[split..];
    let recent_rate = recent_slice
        .iter()
        .filter(|r| r.status == WorkflowRunStatus::Succeeded)
        .count() as f64
        / recent_slice.len() as f64;
    let older_rate = older_slice
        .iter()
        .filter(|r| r.status == WorkflowRunStatus::Succeeded)
        .count() as f64
        / older_slice.len() as f64;
    (overall, recent_rate, recent_rate - older_rate)
}

/// Runs the complete offline Self-Improvement Benchmark & Regression Eval Harness against
/// the workspace's live SQLite store and `SnapshotManager`.
pub fn run_self_improvement_eval(
    store: &SqliteStore,
    snapshots: &SnapshotManager,
    skills_cfg: &SkillsConfig,
    workspace_dir: &Path,
    case_limit: usize,
) -> Result<SelfImprovementEvalReport> {
    let started = Instant::now();
    let cap = match case_limit {
        0 => EVAL_DEFAULT_CASE_LIMIT,
        n => n.clamp(1, 100),
    };
    let proj_scope = project_scope_for_workspace(workspace_dir);
    let memories = store.list_memories_scoped(Some(&proj_scope), true, false, 200)?;

    // 1. Replay recorded `Case` (and fallback `Feedback`) memories through live hierarchical retrieval
    let mut replay_candidates: Vec<&MemoryEntry> = memories
        .iter()
        .filter(|m| MemoryKind::from_str_loose(&m.kind) == MemoryKind::Case)
        .collect();
    if replay_candidates.len() < cap {
        for m in &memories {
            if replay_candidates.len() >= cap {
                break;
            }
            if MemoryKind::from_str_loose(&m.kind) == MemoryKind::Feedback {
                replay_candidates.push(m);
            }
        }
    }
    replay_candidates.truncate(cap);

    let mut case_replays = Vec::with_capacity(replay_candidates.len());
    let mut recall_hits = 0usize;
    let mut mrr_sum = 0.0f64;

    for entry in replay_candidates {
        let q = build_case_replay_query(entry);
        let expected_uri = format!("{CONTEXT_URI_SCHEME}memories/{}", entry.id);
        let t0 = Instant::now();
        let res = hierarchical_retrieve(
            store,
            snapshots,
            skills_cfg,
            &q,
            "zenko://memories",
            zenko_core::ContextRetrieveMode::Quick,
            EVAL_RETRIEVAL_TOP_K,
        );
        let elapsed_ms = t0.elapsed().as_millis() as u64;
        let (hit_rank, top_hit_uri) = match res {
            Ok(ref r) => {
                let rank = r
                    .hits
                    .iter()
                    .position(|h| h.uri.eq_ignore_ascii_case(&expected_uri))
                    .map(|idx| idx + 1);
                let top = r.hits.first().map(|h| h.uri.clone());
                (rank, top)
            }
            Err(_) => (None, None),
        };
        let recall_at_k = hit_rank.is_some();
        let rr = match hit_rank {
            Some(r) if r > 0 => 1.0 / (r as f64),
            _ => 0.0,
        };
        if recall_at_k {
            recall_hits += 1;
        }
        mrr_sum += rr;
        case_replays.push(EvalCaseReplayItem {
            case_id: entry.id.clone(),
            title: compact_preview(&entry.title, 72),
            query: compact_preview(&q, 96),
            hit_rank,
            recall_at_k,
            reciprocal_rank: rr,
            top_hit_uri,
            elapsed_ms,
        });
    }

    let cases_evaluated = case_replays.len();
    let retrieval_recall_at_k = match cases_evaluated {
        0 => 1.0,
        n => recall_hits as f64 / n as f64,
    };
    let retrieval_mrr = match cases_evaluated {
        0 => 1.0,
        n => mrr_sum / n as f64,
    };

    // 2. Closed-Loop Context Outcome Utility summary
    let outcomes = store
        .list_context_outcomes(CONTEXT_OUTCOME_DEFAULT_LIMIT)
        .unwrap_or_default();
    let tracked_outcome_uris = outcomes.len();
    let avg_context_utility = match tracked_outcome_uris {
        0 => 1.0,
        n => outcomes.iter().map(|o| o.utility_score).sum::<f64>() / n as f64,
    };
    let low_utility_uris = outcomes.iter().filter(|o| o.utility_score < 0.90).count();

    // 3. Skill Regression & High-Friction Audit
    let skill_rows = store.list_skill_telemetry().unwrap_or_default();
    let skills_evaluated = skill_rows.len();
    let mut regressed_skills = Vec::new();
    for sk in &skill_rows {
        if matches!(
            sk.health,
            SkillHealthStatus::Regressed | SkillHealthStatus::HighFriction
        ) {
            let delta = sk
                .baseline_friction_rate
                .map(|base| sk.friction_rate - base);
            regressed_skills.push(EvalSkillRegressionItem {
                slug: sk.slug.clone(),
                health: sk.health,
                friction_rate: sk.friction_rate,
                baseline_friction_rate: sk.baseline_friction_rate,
                delta,
                loaded_count: sk.loaded_count,
            });
        }
    }

    // 3b. Tier-2 Semantic Overlap & Tier-3 Observational Skill Lift + `evals.json` Trigger Replay
    let active_catalog = snapshots
        .list_skills_with_config(skills_cfg)
        .unwrap_or_default();
    let skill_overlap_report = zenko_memory::analyze_skill_catalog_overlap(&active_catalog);
    let domain_baseline = store.get_skill_lift_baseline(&proj_scope).ok().flatten();
    let skill_lift_summaries = crate::skill_lift::compute_skill_lift_summaries(
        &skill_rows,
        &active_catalog,
        domain_baseline.as_ref(),
    );
    let trigger_replay_reports =
        crate::skill_lift::evaluate_all_skill_trigger_contracts(&active_catalog);

    // 4. Workflow Trajectory Pass-Rate & Chronological Delta Audit
    let runs = store
        .list_workflow_runs(None, EVAL_DEFAULT_RUN_LIMIT)
        .unwrap_or_default();
    let mut by_slug: BTreeMap<&str, Vec<&WorkflowRunRecord>> = BTreeMap::new();
    for r in &runs {
        by_slug.entry(r.workflow_slug.as_str()).or_default().push(r);
    }
    let mut workflow_deltas = Vec::with_capacity(by_slug.len());
    for (slug, slug_runs) in &by_slug {
        let (overall, recent, delta) = compute_workflow_pass_delta(slug_runs);
        let total_runs = slug_runs.len() as u64;
        let avg_duration_ms = slug_runs.iter().map(|r| r.duration_ms).sum::<u64>() / total_runs.max(1);
        let total_retries = slug_runs.iter().map(|r| u64::from(r.total_retries)).sum();
        workflow_deltas.push(EvalWorkflowDeltaItem {
            slug: (*slug).to_string(),
            total_runs,
            pass_rate: overall,
            recent_pass_rate: recent,
            delta,
            avg_duration_ms,
            total_retries,
        });
    }
    workflow_deltas.sort_by(|a, b| a.delta.total_cmp(&b.delta).then_with(|| a.slug.cmp(&b.slug)));
    let all_run_refs: Vec<&WorkflowRunRecord> = runs.iter().collect();
    let (workflow_overall_pass_rate, _, workflow_pass_rate_delta) =
        compute_workflow_pass_delta(&all_run_refs);
    let workflows_evaluated = workflow_deltas.len();

    // 5. Universal Model Booster Reliability Summary
    let model_rows = store
        .list_model_reliability(MODEL_RELIABILITY_DEFAULT_LIMIT)
        .unwrap_or_default();
    let models_tracked = model_rows.len();
    let high_friction_models = model_rows.iter().filter(|m| m.high_friction).count();
    let avg_model_reliability = match models_tracked {
        0 => 1.0,
        n => model_rows.iter().map(|m| m.reliability_score).sum::<f64>() / n as f64,
    };

    // 6. Weighted Composite Health Score (adapts cleanly to populated subsystems)
    let mut weight_sum = 0.0f64;
    let mut score_sum = 0.0f64;
    if cases_evaluated > 0 {
        let ret_score = 0.65 * retrieval_recall_at_k + 0.35 * retrieval_mrr;
        score_sum += 0.30 * ret_score;
        weight_sum += 0.30;
    }
    if tracked_outcome_uris > 0 {
        let norm_util = ((avg_context_utility - 0.55) / (1.35 - 0.55)).clamp(0.0, 1.0);
        score_sum += 0.20 * norm_util;
        weight_sum += 0.20;
    }
    if skills_evaluated > 0 {
        let healthy_ratio = (skills_evaluated.saturating_sub(regressed_skills.len()) as f64)
            / (skills_evaluated as f64);
        score_sum += 0.20 * healthy_ratio;
        weight_sum += 0.20;
    }
    if workflows_evaluated > 0 {
        let wf_score = (workflow_overall_pass_rate + 0.25 * workflow_pass_rate_delta).clamp(0.0, 1.0);
        score_sum += 0.15 * wf_score;
        weight_sum += 0.15;
    }
    if models_tracked > 0 {
        score_sum += 0.15 * avg_model_reliability;
        weight_sum += 0.15;
    }
    let composite_score = match weight_sum > 0.0 {
        true => (score_sum / weight_sum).clamp(0.0, 1.0),
        false => 1.0,
    };
    let grade = match composite_score {
        s if s >= EVAL_HEALTHY_MIN_COMPOSITE && regressed_skills.iter().all(|r| r.health != SkillHealthStatus::Regressed) => "healthy".to_string(),
        s if s >= EVAL_WARN_MIN_COMPOSITE => "watch".to_string(),
        _ => "degraded".to_string(),
    };

    // 7. Concrete deterministic recommendations
    let mut recommendations = Vec::new();
    for sk in &regressed_skills {
        match sk.health {
            SkillHealthStatus::Regressed => recommendations.push(format!(
                "Skill `{}` regressed (friction {:.0}% vs baseline {:.0}%) — roll back or inspect recent patch.",
                sk.slug,
                sk.friction_rate * 100.0,
                sk.baseline_friction_rate.unwrap_or(0.0) * 100.0
            )),
            SkillHealthStatus::HighFriction => recommendations.push(format!(
                "Skill `{}` shows high friction ({:.0}% over {} loads) — trigger Dream to stage a targeted patch.",
                sk.slug,
                sk.friction_rate * 100.0,
                sk.loaded_count
            )),
            _ => {}
        }
    }
    if cases_evaluated > 0 && retrieval_recall_at_k < 0.75 {
        recommendations.push(format!(
            "Case retrieval Recall@{} is {:.0}% ({}/{}) — run in-place memory consolidation (`memory_tool(consolidate)`) to sharpen duplicate clusters.",
            EVAL_RETRIEVAL_TOP_K,
            retrieval_recall_at_k * 100.0,
            recall_hits,
            cases_evaluated
        ));
    }
    for wf in &workflow_deltas {
        if wf.total_runs >= 2 && wf.delta <= -0.20 {
            recommendations.push(format!(
                "Workflow `{}` pass rate regressed by {:.0}% recently ({:.0}% -> {:.0}%) — inspect stage outcomes or enable `auto_checkpoint`.",
                wf.slug,
                wf.delta * 100.0,
                (wf.recent_pass_rate - wf.delta) * 100.0,
                wf.recent_pass_rate * 100.0
            ));
        }
    }
    if high_friction_models > 0 {
        recommendations.push(format!(
            "{high_friction_models} model profile(s) triggered empirical high-friction Adaptive Tool-Schema Diet — configure a stronger `plan_model` / `advisor_model` slot for Strike-2 upward escalation."
        ));
    }
    if low_utility_uris > 0 {
        recommendations.push(format!(
            "{low_utility_uris} context URI(s) have depressed utility (<0.90x) — review or archive noisy entries in Context Graph."
        ));
    }
    for pair in skill_overlap_report.catalog_overlaps.iter().take(3) {
        recommendations.push(format!(
            "Skills `{}` and `{}` overlap {:.0}% semantically ({}) — consolidate to save ~{} tok.",
            pair.slug_a,
            pair.slug_b,
            pair.similarity * 100.0,
            pair.recommendation.as_str(),
            skill_overlap_report.estimated_redundant_tokens
        ));
    }
    for hit in skill_overlap_report.intra_redundancies.iter().take(2) {
        recommendations.push(format!(
            "Skill `{}` repeats {:.0}% similar guidance across `{}` and `{}` — tighten duplicate sections.",
            hit.slug,
            hit.similarity * 100.0,
            hit.section_a,
            hit.section_b
        ));
    }
    for lift in skill_lift_summaries
        .iter()
        .filter(|s| s.verdict == zenko_core::SkillLiftVerdict::NegativeLift)
        .take(3)
    {
        recommendations.push(format!(
            "Skill `{}` shows negative observational lift ({:+.0}% composite · 5D {}/100 over {} loaded turns vs {} baseline; Turn-0 auto-demoted) — refine or retire via Dream.",
            lift.slug,
            lift.composite_lift * 100.0,
            lift.dimensions.overall,
            lift.treatment_turns,
            lift.baseline_turns
        ));
    }
    for tr in trigger_replay_reports.iter().filter(|r| !r.passed).take(3) {
        recommendations.push(format!(
            "Skill `{}` failed `evals.json` trigger replay (precision {:.0}%, recall {:.0}%; {} missed, {} false-triggered) — tune `triggers` frontmatter.",
            tr.slug,
            tr.precision * 100.0,
            tr.recall * 100.0,
            tr.missed_positive_prompts.len(),
            tr.false_triggered_negative_prompts.len()
        ));
    }
    if let Ok(health_rows) = store.list_tool_health() {
        for rec in health_rows
            .iter()
            .filter(|r| {
                let mean = r.alpha / (r.alpha + r.beta).max(1e-9);
                r.consecutive_failures >= zenko_core::TOOL_HEALTH_CIRCUIT_STRIKES
                    && mean < zenko_core::TOOL_HEALTH_CIRCUIT_MIN_MEAN
            })
            .take(5)
        {
            recommendations.push(format!(
                "Tool `{}` circuit breaker is OPEN ({} consecutive failures; reliability {:.0}%) — inspect connectivity or reset via Settings -> Token Economy -> Lattice.",
                rec.tool_name,
                rec.consecutive_failures,
                (rec.alpha / (rec.alpha + rec.beta).max(1e-9)) * 100.0
            ));
        }
    }
    if let Ok(pins) = store.list_mcp_tool_pins(None) {
        for pin in pins.iter().filter(|p| p.quarantined).take(5) {
            recommendations.push(format!(
                "MCP tool `{}::{}` is QUARANTINED ({}) — audit server changes or re-pin if upgraded legitimately.",
                pin.server_name,
                pin.tool_name,
                pin.quarantine_reason
                    .as_deref()
                    .unwrap_or("schema hash drift")
            ));
        }
    }
    if recommendations.is_empty() {
        recommendations.push(
            "All evaluated self-improvement signals are healthy with zero detected regressions.".into(),
        );
    }

    Ok(SelfImprovementEvalReport {
        generated_at: Utc::now(),
        workspace_dir: workspace_dir.display().to_string(),
        elapsed_ms: started.elapsed().as_millis() as u64,
        grade,
        composite_score,
        retrieval_top_k: EVAL_RETRIEVAL_TOP_K,
        cases_evaluated,
        retrieval_recall_at_k,
        retrieval_mrr,
        tracked_outcome_uris,
        avg_context_utility,
        low_utility_uris,
        skills_evaluated,
        regressed_skills,
        workflows_evaluated,
        workflow_overall_pass_rate,
        workflow_pass_rate_delta,
        workflow_deltas,
        models_tracked,
        high_friction_models,
        avg_model_reliability,
        case_replays,
        recommendations,
        skill_overlap: Some(skill_overlap_report),
        skill_lift_summaries,
        trigger_replay_reports,
    })
}

/// StrideKV Distinct-Batch Amplification vs. Synchronized Periodic Stride Benchmark report.
/// Evaluates `batch_size` *distinct* (non-replicated!) deterministic sessions over `steps` tool
/// iterations so batch-level OR-gate amplification is measured honestly rather than masked.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DistinctBatchStrideBenchReport {
    pub batch_size: usize,
    pub steps: usize,
    pub stride: usize,
    pub per_request_drift_prob: f64,
    pub theoretical_adaptive_stall_rate: f64,
    pub empirical_adaptive_stall_rate: f64,
    pub strided_refresh_rate: f64,
    pub retrieval_reduction_ratio: f64,
}

/// Deterministic zero-RNG distinct-batch simulation comparing unaligned per-request adaptive
/// triggers against StrideKV batch-synchronized periodic stride `t mod s == 0`.
pub fn benchmark_distinct_batch_strided_reuse(
    batch_size: usize,
    steps: usize,
    stride: usize,
    per_request_drift_prob: f64,
) -> DistinctBatchStrideBenchReport {
    let b = batch_size.max(1);
    let total_steps = steps.max(1);
    let s = stride.max(1);
    let p = per_request_drift_prob.clamp(0.0, 1.0);
    let threshold = (p * (u32::MAX as f64)) as u32;

    let mut adaptive_stalls = 0usize;
    let mut strided_refreshes = 0usize;
    for step in 0..total_steps {
        let mut any_req_drifted = false;
        for req_idx in 0..b {
            // SplitMix64 hash over distinct `(req_idx, step)` — never replicated across batch!
            let mut z = ((req_idx as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
                ^ ((step as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9))
                ^ 0x94D0_49BB_1331_11EB;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            let sample = ((z ^ (z >> 31)) & 0xFFFF_FFFF) as u32;
            if sample < threshold {
                any_req_drifted = true;
                break;
            }
        }
        if any_req_drifted {
            adaptive_stalls += 1;
        }
        if crate::prefix_cache::should_refresh_working_set(step, step > 0, s, false) {
            strided_refreshes += 1;
        }
    }

    let empirical_adaptive = (adaptive_stalls as f64) / (total_steps as f64);
    let strided_rate = (strided_refreshes as f64) / (total_steps as f64);
    let theoretical =
        crate::agents::SubagentSupervisor::compute_distinct_batch_amplification_prob(p, b);
    DistinctBatchStrideBenchReport {
        batch_size: b,
        steps: total_steps,
        stride: s,
        per_request_drift_prob: p,
        theoretical_adaptive_stall_rate: theoretical,
        empirical_adaptive_stall_rate: empirical_adaptive,
        strided_refresh_rate: strided_rate,
        retrieval_reduction_ratio: (1.0 - strided_rate).clamp(0.0, 1.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use zenko_core::{ModelTurnObservation, new_id};

    #[test]
    fn offline_eval_harness_replays_cases_flags_skill_regression_and_computes_workflow_delta() {
        let dir = std::env::temp_dir().join(format!("zenko_eval_test_{}", new_id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let data_dir = dir.join("data");
        let store = SqliteStore::open(data_dir.join("zenko.db")).expect("open");
        let snapshots = SnapshotManager::new(&data_dir, &dir);
        let scope = project_scope_for_workspace(&dir);

        // Seed two realistic troubleshooting Case entries
        let c1 = store
            .upsert_memory_dedup_with_secrets(
                &scope,
                MemoryKind::Case.as_str(),
                "Case: SQLite WAL busy_timeout deadlock",
                "Symptom: database is locked during parallel write transactions.\nRoot Cause: busy_timeout missing.\nVerified Fix: enable WAL + busy_timeout=5000.",
                1.3,
                None,
                None,
                false,
                &[],
            )
            .expect("seed c1");
        let _c2 = store
            .upsert_memory_dedup_with_secrets(
                &scope,
                MemoryKind::Case.as_str(),
                "Case: Checkpoint rewind nested data_dir guard",
                "Symptom: shadow git cat-file bad file when data_dir lives inside workspace.\nVerified Fix: exclude canonical data_dir during workspace walks.",
                1.3,
                None,
                None,
                false,
                &[],
            )
            .expect("seed c2");

        // Seed a regressed skill (clean baseline -> post-patch friction)
        let sk_set: BTreeSet<String> = ["rust-ci".into()].into_iter().collect();
        for _ in 0..4 {
            store
                .record_turn_skill_telemetry(&sk_set, &sk_set, true, 0)
                .expect("clean");
        }
        store
            .record_skill_patch_baseline("rust-ci")
            .expect("baseline");
        for _ in 0..3 {
            store
                .record_turn_skill_telemetry(&sk_set, &sk_set, true, 2)
                .expect("post patch friction");
        }

        // Seed workflow runs: older 2 succeeded, newer 2 failed -> delta = -1.0
        for (idx, status) in [
            WorkflowRunStatus::Succeeded,
            WorkflowRunStatus::Succeeded,
            WorkflowRunStatus::Failed,
            WorkflowRunStatus::Failed,
        ]
        .into_iter()
        .enumerate()
        {
            store
                .record_workflow_run(&WorkflowRunRecord {
                    id: format!("wfr_eval_{idx}"),
                    workflow_slug: "bugfix-verify-loop".into(),
                    session_id: None,
                    workspace_dir: dir.display().to_string(),
                    goal_override: None,
                    status,
                    total_retries: 0,
                    duration_ms: 50,
                    stage_outcomes: Vec::new(),
                    checkpoint_id: None,
                    resumed_from_run_id: None,
                    summary: None,
                    created_at: Utc::now() + chrono::Duration::seconds(idx as i64),
                })
                .expect("record run");
        }

        // Seed high-friction model reliability
        for _ in 0..3 {
            store
                .record_model_turn_reliability(&ModelTurnObservation {
                    provider_kind: "ollama".into(),
                    model_id: "local/small-test".into(),
                    task_kind: "standard".into(),
                    passed: false,
                    tool_calls: 4,
                    tool_errors: 2,
                    json_coercions: 2,
                    adaptive_retries: 1,
                    escalations: 0,
                })
                .expect("record mrel");
        }

        let report = run_self_improvement_eval(
            &store,
            &snapshots,
            &SkillsConfig::default(),
            &dir,
            10,
        )
        .expect("eval");

        assert_eq!(report.cases_evaluated, 2);
        assert!(
            report.retrieval_recall_at_k >= 0.5,
            "expected seeded cases to be recalled: {:?}",
            report.case_replays
        );
        assert!(
            report
                .case_replays
                .iter()
                .any(|c| c.case_id == c1.entry.id && c.recall_at_k),
            "expected c1 recalled: {:?}",
            report.case_replays
        );
        assert_eq!(report.regressed_skills.len(), 1);
        assert_eq!(report.regressed_skills[0].slug, "rust-ci");
        assert_eq!(report.regressed_skills[0].health, SkillHealthStatus::Regressed);
        assert_eq!(report.workflows_evaluated, 1);
        assert!(
            report.workflow_pass_rate_delta < -0.5,
            "expected negative workflow pass delta, got {}",
            report.workflow_pass_rate_delta
        );
        assert_eq!(report.high_friction_models, 1);
        assert_ne!(report.grade, "healthy");
        assert!(!report.recommendations.is_empty());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn distinct_batch_stride_benchmark_exposes_adaptive_amplification_and_strided_savings() {
        let rep = benchmark_distinct_batch_strided_reuse(16, 200, 2, 0.15);
        assert!(
            rep.empirical_adaptive_stall_rate > 0.80,
            "B=16 distinct batch with p=0.15 must show high adaptive stall amplification: {rep:?}"
        );
        assert!(
            (rep.strided_refresh_rate - 0.50).abs() <= 0.01,
            "s=2 periodic stride must refresh exactly 50% of steps: {rep:?}"
        );
        assert!(rep.strided_refresh_rate < rep.empirical_adaptive_stall_rate);
    }
}
