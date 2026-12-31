//! Pure-Rust Typed DAG Workflow Stage Executor (`zenko://workflows/<slug>`).
//!
//! Executes declarative multi-stage DAG workflows in Kahn topological order:
//! - `Deterministic`: safe argv-only command via `evaluate_verify_command_safety` + `run_verify_argv` (0 LLM tokens).
//! - `ParallelFanOut`: concurrent safe argv-only commands via `futures_util::future::join_all` (0 LLM tokens).
//! - `AgentLoop`: bounded isolated execution turn with scoped `custom_tool_subset`, `max_iterations_override`,
//!   optional `skill_slug`, and upstream stage outputs injected cleanly.
//! - `VerifyGate`: deterministic argv pass/fail gate; on failure, extracts Actionable Side Information (ASI)
//!   + auto-recalled verified `MemoryKind::Case` via `AdaptiveLoopState` and loops back to `on_fail_stage`
//!   up to `max_retries` times.

use crate::adaptive_loop::AdaptiveLoopState;
use crate::goals::run_verify_argv;
use crate::orchestrator::router::select_turn_model;
use crate::policy::evaluate_verify_command_safety;
use crate::runtime::{AgentRuntime, TurnOptions};
use chrono::Utc;
use futures_util::future::join_all;
use serde_json::json;
use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use zenko_core::{
    AgentEvent, CONTEXT_URI_SCHEME, ContextRelationKind, ExecutionTier, ORCH_STAGE_WORKFLOW,
    Result, RewindMode, RewindRequest, TOOL_SHELL_EXEC, WORKFLOW_MAX_PARALLEL_WAVE_STAGES,
    WORKFLOW_MAX_STAGE_RETRIES, WORKFLOW_STAGE_TIMEOUT_SECS, WorkflowRunRecord, WorkflowRunStatus,
    WorkflowSpec, WorkflowStage, WorkflowStageKind, WorkflowStageOutcome, WorkflowStatus,
    ZenkoError, compact_preview, new_id,
};
use zenko_memory::{get_workflow_with_policy, validate_and_partition_workflow_waves};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct WorkflowStageHandoff {
    stage_id: String,
    kind: String,
    succeeded: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    touched_files: Vec<String>,
    summary: String,
}

fn encode_stage_handoff(
    stage: &WorkflowStage,
    succeeded: bool,
    exit_code: Option<i32>,
    touched_files: Vec<String>,
    raw_output: &str,
) -> String {
    let handoff = WorkflowStageHandoff {
        stage_id: stage.id.clone(),
        kind: stage.kind.as_str().into(),
        succeeded,
        exit_code,
        touched_files,
        summary: compact_preview(raw_output, zenko_core::WORKFLOW_STAGE_HANDOFF_MAX_CHARS),
    };
    serde_json::to_string_pretty(&handoff)
        .unwrap_or_else(|_| compact_preview(raw_output, zenko_core::WORKFLOW_STAGE_HANDOFF_MAX_CHARS))
}

fn format_upstream_context(
    stage: &WorkflowStage,
    outputs: &HashMap<String, String>,
    goal_override: Option<&str>,
    repair_feedback: Option<&str>,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.push(format!(
        "Workflow Stage `{}` ({}): {}",
        stage.id,
        stage.title,
        stage.prompt.as_deref().unwrap_or(&stage.title)
    ));
    if let Some(goal) = goal_override.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(format!("Task Objective:\n{goal}"));
    }
    if let Some(ref sk) = stage.skill_slug {
        parts.push(format!(
            "Attached Skill: `{}` ({}skills/{sk}) is pre-loaded in your stage contract.",
            sk, CONTEXT_URI_SCHEME
        ));
    }
    if !stage.depends_on.is_empty() {
        let mut upstream = String::from("Upstream Stage Handoffs (structured JSON):");
        for dep in &stage.depends_on {
            if let Some(out) = outputs.get(&dep.to_ascii_lowercase()) {
                upstream.push_str(&format!("\n### [{dep}]\n```json\n{out}\n```"));
            }
        }
        parts.push(upstream);
    }
    if let Some(fb) = repair_feedback.map(str::trim).filter(|s| !s.is_empty()) {
        parts.push(format!("Verification Gate Failure Feedback (fix this before finishing):\n{fb}"));
    }
    parts.join("\n\n")
}

#[allow(clippy::too_many_arguments)]
async fn run_single_stage(
    runtime: &Arc<AgentRuntime>,
    workflow_slug: &str,
    stage: &WorkflowStage,
    caller_session_id: Option<&str>,
    workspace_dir: &Path,
    goal_override: Option<&str>,
    upstream_outputs: &HashMap<String, String>,
    repair_feedback: Option<&str>,
    known_secrets: &[String],
    cancel: &CancellationToken,
) -> Result<(bool, Option<i32>, String, u64)> {
    let started = Instant::now();
    let cfg = runtime.config();
    let timeout = Duration::from_secs(WORKFLOW_STAGE_TIMEOUT_SECS);

    match stage.kind {
        WorkflowStageKind::Deterministic | WorkflowStageKind::VerifyGate => {
            let normalized_cmd =
                zenko_core::normalize_workflow_command_argv(stage.command.clone());
            evaluate_verify_command_safety(&cfg.policy, &normalized_cmd)
                .map_err(ZenkoError::PolicyDenied)?;
            let outcome =
                run_verify_argv(&normalized_cmd, workspace_dir, timeout, known_secrets).await;
            let ok = outcome.exit_code == 0 && !outcome.timed_out;
            let receipt_note = match (ok, stage.kind == WorkflowStageKind::VerifyGate) {
                (true, true) => runtime
                    .store
                    .issue_and_store_execution_receipt(
                        workflow_slug,
                        "workflow_verify_gate",
                        &normalized_cmd.join(" "),
                        &outcome.output_excerpt,
                        0,
                    )
                    .ok()
                    .map(|r| format!(" [poem_receipt: {}]", r.id))
                    .unwrap_or_default(),
                _ => String::new(),
            };
            let excerpt = match outcome.output_excerpt.trim().is_empty() {
                true => format!("exit {}{receipt_note}", outcome.exit_code),
                false => format!(
                    "{}{receipt_note}",
                    compact_preview(&outcome.output_excerpt, zenko_core::WORKFLOW_STAGE_HANDOFF_MAX_CHARS)
                ),
            };
            let handoff = encode_stage_handoff(stage, ok, Some(outcome.exit_code), Vec::new(), &excerpt);
            Ok((
                ok,
                Some(outcome.exit_code),
                handoff,
                started.elapsed().as_millis() as u64,
            ))
        }
        WorkflowStageKind::ParallelFanOut => {
            let normalized_cmds: Vec<Vec<String>> = stage
                .parallel_commands
                .iter()
                .cloned()
                .map(zenko_core::normalize_workflow_command_argv)
                .collect();
            for argv in &normalized_cmds {
                evaluate_verify_command_safety(&cfg.policy, argv).map_err(ZenkoError::PolicyDenied)?;
            }
            let futs = normalized_cmds.iter().map(|argv| {
                let cmd_label = argv.join(" ");
                async move {
                    let res = run_verify_argv(argv, workspace_dir, timeout, known_secrets).await;
                    (cmd_label, res)
                }
            });
            let results = join_all(futs).await;
            let mut all_ok = true;
            let mut first_err_code: Option<i32> = Some(0);
            let mut merged = String::new();
            for (label, res) in results {
                let ok = res.exit_code == 0 && !res.timed_out;
                if !ok {
                    all_ok = false;
                    if first_err_code == Some(0) {
                        first_err_code = Some(res.exit_code);
                    }
                }
                merged.push_str(&format!(
                    "$ {label} (exit {})\n{}\n",
                    res.exit_code,
                    compact_preview(&res.output_excerpt, 600)
                ));
            }
            let handoff = encode_stage_handoff(
                stage,
                all_ok,
                first_err_code,
                Vec::new(),
                merged.trim(),
            );
            Ok((
                all_ok,
                first_err_code,
                handoff,
                started.elapsed().as_millis() as u64,
            ))
        }
        WorkflowStageKind::AgentLoop => {
            let prompt = format_upstream_context(
                stage,
                upstream_outputs,
                goal_override,
                repair_feedback,
            );
            let stage_session = runtime.store.create_workflow_stage_session(
                &format!("Workflow `{workflow_slug}` · {}", stage.id),
                caller_session_id,
                &workspace_dir.display().to_string(),
                cfg.policy.mode,
            )?;
            let mut effective_tool_subset = stage.allowed_tools.clone();
            let directive = stage.skill_slug.as_deref().map(|sk| {
                let mgr = zenko_memory::SnapshotManager::new(&cfg.resolved_data_dir(), workspace_dir)
                    .with_hub_dir(cfg.resolved_hub_dir());
                match mgr.read_skill_with_config(sk, None, &cfg.skills) {
                    Ok((skill_doc, _)) => {
                        if !skill_doc.allowed_tools.is_empty() {
                            let _ = runtime
                                .activate_deferred_tools(&stage_session.id, &skill_doc.allowed_tools);
                            if !effective_tool_subset.is_empty() {
                                for t in &skill_doc.allowed_tools {
                                    if !effective_tool_subset
                                        .iter()
                                        .any(|e| e.eq_ignore_ascii_case(t))
                                    {
                                        effective_tool_subset.push(t.clone());
                                    }
                                }
                            }
                        }
                        let sub_note = match skill_doc.subfiles.is_empty() {
                            true => String::new(),
                            false => format!(
                                "\nReference subfiles available via `skill_view(slug=\"{}\", file_path=...)`: {}",
                                skill_doc.slug,
                                skill_doc.subfiles.join(", ")
                            ),
                        };
                        format!(
                            "Workflow stage `{}` contract: follow pre-loaded skill `{}` ({}skills/{}) strictly within this stage objective.\n\n<preloaded_skill slug=\"{}\">\n{}\n</preloaded_skill>{sub_note}",
                            stage.id,
                            skill_doc.name,
                            CONTEXT_URI_SCHEME,
                            skill_doc.slug,
                            skill_doc.slug,
                            compact_preview(
                                &skill_doc.content,
                                zenko_core::WORKFLOW_STAGE_SKILL_PRELOAD_MAX_CHARS
                            )
                        )
                    }
                    Err(_) => format!(
                        "Workflow stage `{}` contract: follow `{}skills/{sk}` and stay strictly within this stage objective.",
                        stage.id, CONTEXT_URI_SCHEME
                    ),
                }
            });
            let stage_model = stage
                .model_tier
                .and_then(|role| select_turn_model(&cfg, None, None, role, None))
                .map(|d| d.model_id)
                .or_else(|| {
                    caller_session_id
                        .and_then(|sid| runtime.active_model_override_for_session(sid))
                });
            let turn_res = runtime
                .run_turn_with_options(
                    &stage_session.id,
                    &prompt,
                    TurnOptions {
                        workspace_override: Some(workspace_dir.to_path_buf()),
                        model_override: stage_model,
                        headless_no_wait: true,
                        max_iterations_override: stage.max_iterations.map(|n| n as usize),
                        external_cancel: Some(cancel.clone()),
                        custom_directive: directive,
                        custom_tool_subset: effective_tool_subset,
                        ..TurnOptions::default()
                    },
                )
                .await;
            match turn_res {
                Ok(res) => {
                    // Real AgentLoop success detection: hitting max_iterations without finishing
                    // or returning an empty reply after cancellation is a stage failure, never green.
                    let ok = !res.hit_max_iterations
                        && !cancel.is_cancelled()
                        && !res.reply.trim().is_empty();
                    let exit_code = match ok {
                        true => Some(0),
                        false => Some(1),
                    };
                    let body = match res.hit_max_iterations {
                        true => format!(
                            "[agent_loop reached max_iterations without completion (tool_errors={})] {}",
                            res.tool_errors, res.reply
                        ),
                        false => res.reply,
                    };
                    let handoff =
                        encode_stage_handoff(stage, ok, exit_code, res.touched_files, &body);
                    Ok((ok, exit_code, handoff, started.elapsed().as_millis() as u64))
                }
                Err(e) => {
                    let msg = format!("agent_loop error: {e}");
                    let handoff = encode_stage_handoff(stage, false, Some(1), Vec::new(), &msg);
                    Ok((false, Some(1), handoff, started.elapsed().as_millis() as u64))
                }
            }
        }
    }
}

/// Executes a declarative workflow DAG end-to-end in wave-parallel topological order,
/// supporting per-stage cognitive model tiers, optional Shadow-Git checkpoints & failure rollback,
/// failed-stage resume (`resume_run_id`), SQLite telemetry (`workflow_runs`), and outcome reinforcement.
pub async fn execute_workflow(
    runtime: &Arc<AgentRuntime>,
    slug: &str,
    goal_override: Option<&str>,
    caller_session_id: Option<&str>,
    workspace_dir: &Path,
    resume_run_id: Option<&str>,
    cancel: CancellationToken,
) -> Result<WorkflowRunRecord> {
    let started = Instant::now();
    let cfg = runtime.config();
    let data_dir = cfg.resolved_data_dir();
    let spec: WorkflowSpec = get_workflow_with_policy(
        &data_dir,
        workspace_dir,
        slug,
        cfg.skills.allow_workspace_overrides,
    )
    .ok_or_else(|| {
        ZenkoError::NotFound(format!("workflow `{slug}` not found under zenko://workflows/"))
    })?;
    if spec.status == WorkflowStatus::Draft {
        return Err(ZenkoError::Tool(format!(
            "workflow `{}` is still a `draft` — approve it first via `workflow_tool(action=\"approve\", slug=\"{}\")` before execution",
            spec.slug, spec.slug
        )));
    }
    if spec.status == WorkflowStatus::Archived {
        return Err(ZenkoError::Tool(format!(
            "workflow `{}` is archived",
            spec.slug
        )));
    }

    let waves = validate_and_partition_workflow_waves(&spec)?;
    if caller_session_id.is_some() {
        let _ = runtime.store.record_workflow_adopted(&spec.slug);
    }
    let stage_by_id: HashMap<String, &WorkflowStage> = spec
        .stages
        .iter()
        .map(|s| (s.id.to_ascii_lowercase(), s))
        .collect();
    let known_secrets = runtime.vault.all_values();

    let mut stage_outcomes: Vec<WorkflowStageOutcome> = Vec::with_capacity(spec.stages.len());
    let mut outputs_by_id: HashMap<String, String> = HashMap::new();
    let mut completed_stage_ids: BTreeSet<String> = BTreeSet::new();
    let mut effective_goal: Option<String> = goal_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let clean_resume_id = resume_run_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    if let Some(ref rid) = clean_resume_id {
        let prior = runtime.store.get_workflow_run(rid)?.ok_or_else(|| {
            ZenkoError::NotFound(format!("workflow run `{rid}` not found for resume"))
        })?;
        if prior.workflow_slug != spec.slug {
            return Err(ZenkoError::Tool(format!(
                "cannot resume run `{rid}` (workflow `{}`) as `{}`",
                prior.workflow_slug, spec.slug
            )));
        }
        if effective_goal.is_none() {
            effective_goal = prior.goal_override.clone();
        }
        for st in &prior.stage_outcomes {
            if st.succeeded && !st.stage_id.contains('#') {
                let key = st.stage_id.to_ascii_lowercase();
                outputs_by_id.insert(key.clone(), st.output_excerpt.clone());
                completed_stage_ids.insert(key);
            }
        }
    }

    let run_id = format!("wfr_{}", new_id());
    let checkpoint_id = match spec.auto_checkpoint && cfg.checkpoints.enabled && workspace_dir.exists() {
        true => {
            let cp_session = caller_session_id
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("workflow");
            runtime
                .checkpoints
                .capture_checkpoint(
                    &cfg.checkpoints,
                    cp_session,
                    &run_id,
                    None,
                    workspace_dir,
                    "workflow",
                    format!("Workflow `{}` pre-run", compact_preview(&spec.slug, 36)),
                    false,
                )
                .await
                .ok()
                .map(|cp| cp.id)
        }
        false => None,
    };

    let mut adaptive = AdaptiveLoopState::new();
    let mut total_retries: u32 = 0;
    let mut run_status = WorkflowRunStatus::Succeeded;
    let mut last_summary: Option<String> = None;

    'waves: for (wave_idx, wave) in waves.iter().enumerate() {
        if cancel.is_cancelled() {
            run_status = WorkflowRunStatus::Cancelled;
            last_summary = Some("Workflow cancelled before completing all waves.".into());
            break;
        }

        let mut parallel_batch: Vec<usize> = Vec::new();
        let mut repair_gates: Vec<usize> = Vec::new();

        for &idx in wave {
            let stage = &spec.stages[idx];
            let key = stage.id.to_ascii_lowercase();
            if completed_stage_ids.contains(&key) {
                let cached = outputs_by_id.get(&key).cloned().unwrap_or_default();
                stage_outcomes.push(WorkflowStageOutcome {
                    stage_id: stage.id.clone(),
                    kind: stage.kind,
                    succeeded: true,
                    attempts: 0,
                    exit_code: Some(0),
                    duration_ms: 0,
                    output_excerpt: format!(
                        "[resumed from {}] {}",
                        clean_resume_id.as_deref().unwrap_or("prior"),
                        compact_preview(&cached, 240)
                    ),
                });
                continue;
            }
            let has_repair_loop = stage.kind == WorkflowStageKind::VerifyGate
                && stage.max_retries > 0
                && stage
                    .on_fail_stage
                    .as_deref()
                    .is_some_and(|t| !t.trim().is_empty());
            match has_repair_loop {
                true => repair_gates.push(idx),
                false => parallel_batch.push(idx),
            }
        }

        // 1. Run independent wave stages concurrently in bounded parallel chunks
        if !parallel_batch.is_empty() {
            if let Some(sid) = caller_session_id {
                let stage_names: Vec<&str> = parallel_batch
                    .iter()
                    .map(|&i| spec.stages[i].id.as_str())
                    .collect();
                runtime.emit(AgentEvent::OrchestratorUpdated {
                    session_id: sid.to_string(),
                    stage: ORCH_STAGE_WORKFLOW.into(),
                    tier: ExecutionTier::Orchestrated,
                    detail: format!(
                        "Workflow `{}` -> wave {} ({})",
                        spec.slug,
                        wave_idx + 1,
                        stage_names.join(" || ")
                    ),
                    model: None,
                });
            }

            let snapshot_outputs = outputs_by_id.clone();
            let mut wave_failed = false;
            for chunk in parallel_batch.chunks(WORKFLOW_MAX_PARALLEL_WAVE_STAGES.max(1)) {
                let futs = chunk.iter().map(|&idx| {
                    let stage = &spec.stages[idx];
                    let goal_ref = effective_goal.as_deref();
                    let out_ref = &snapshot_outputs;
                    let secrets_ref = &known_secrets;
                    let cancel_ref = &cancel;
                    let wf_slug = spec.slug.as_str();
                    async move {
                        let res = run_single_stage(
                            runtime,
                            wf_slug,
                            stage,
                            caller_session_id,
                            workspace_dir,
                            goal_ref,
                            out_ref,
                            None,
                            secrets_ref,
                            cancel_ref,
                        )
                        .await;
                        (idx, res)
                    }
                });
                let results = join_all(futs).await;
                for (idx, res) in results {
                    let stage = &spec.stages[idx];
                    let (stage_ok, exit_code, output, ms) = res?;
                    outputs_by_id.insert(stage.id.to_ascii_lowercase(), output.clone());
                    stage_outcomes.push(WorkflowStageOutcome {
                        stage_id: stage.id.clone(),
                        kind: stage.kind,
                        succeeded: stage_ok,
                        attempts: 1,
                        exit_code,
                        duration_ms: ms,
                        output_excerpt: output.clone(),
                    });
                    last_summary = Some(compact_preview(&output, 320));
                    if !stage_ok {
                        wave_failed = true;
                    }
                }
                if wave_failed || cancel.is_cancelled() {
                    break;
                }
            }
            if wave_failed {
                run_status = WorkflowRunStatus::Failed;
                break 'waves;
            }
        }

        // 2. Run VerifyGate stages with bounded repair back-edges sequentially
        for idx in repair_gates {
            if cancel.is_cancelled() {
                run_status = WorkflowRunStatus::Cancelled;
                last_summary = Some("Workflow cancelled before verify gate.".into());
                break 'waves;
            }
            let stage = &spec.stages[idx];
            if let Some(sid) = caller_session_id {
                runtime.emit(AgentEvent::OrchestratorUpdated {
                    session_id: sid.to_string(),
                    stage: ORCH_STAGE_WORKFLOW.into(),
                    tier: ExecutionTier::Orchestrated,
                    detail: format!(
                        "Workflow `{}` -> stage `{}` ({})",
                        spec.slug,
                        stage.id,
                        stage.kind.as_str()
                    ),
                    model: None,
                });
            }

            let max_retries = stage.max_retries.min(WORKFLOW_MAX_STAGE_RETRIES);
            let mut attempts: u32 = 0;
            let mut stage_elapsed_ms: u64 = 0;

            let (stage_ok, last_exit, last_output) = loop {
                attempts = attempts.saturating_add(1);
                let (ok, exit_code, out, ms) = run_single_stage(
                    runtime,
                    &spec.slug,
                    stage,
                    caller_session_id,
                    workspace_dir,
                    effective_goal.as_deref(),
                    &outputs_by_id,
                    None,
                    &known_secrets,
                    &cancel,
                )
                .await?;
                stage_elapsed_ms = stage_elapsed_ms.saturating_add(ms);

                if ok || attempts > max_retries {
                    break (ok, exit_code, out);
                }
                let Some(ref repair_id) = stage.on_fail_stage else {
                    break (ok, exit_code, out);
                };
                let Some(repair_stage) = stage_by_id.get(&repair_id.to_ascii_lowercase()) else {
                    break (ok, exit_code, out);
                };
                total_retries = total_retries.saturating_add(1);
                let mut feedback = out.clone();
                if let Some(asi_action) = adaptive.on_tool_failure(
                    &runtime.store,
                    workspace_dir,
                    TOOL_SHELL_EXEC,
                    &json!({ "command": stage.command.join(" ") }),
                    &out,
                    false,
                ) {
                    feedback.push_str("\n\n");
                    feedback.push_str(&asi_action.hint_xml);
                }
                let (rep_ok, rep_exit, rep_out, rep_ms) = run_single_stage(
                    runtime,
                    &spec.slug,
                    repair_stage,
                    caller_session_id,
                    workspace_dir,
                    effective_goal.as_deref(),
                    &outputs_by_id,
                    Some(&feedback),
                    &known_secrets,
                    &cancel,
                )
                .await?;
                outputs_by_id.insert(repair_stage.id.to_ascii_lowercase(), rep_out.clone());
                stage_outcomes.push(WorkflowStageOutcome {
                    stage_id: format!("{}#repair{attempts}", repair_stage.id),
                    kind: repair_stage.kind,
                    succeeded: rep_ok,
                    attempts,
                    exit_code: rep_exit,
                    duration_ms: rep_ms,
                    output_excerpt: rep_out,
                });
                if !rep_ok {
                    break (ok, exit_code, out);
                }
            };

            outputs_by_id.insert(stage.id.to_ascii_lowercase(), last_output.clone());
            stage_outcomes.push(WorkflowStageOutcome {
                stage_id: stage.id.clone(),
                kind: stage.kind,
                succeeded: stage_ok,
                attempts,
                exit_code: last_exit,
                duration_ms: stage_elapsed_ms,
                output_excerpt: last_output.clone(),
            });
            last_summary = Some(compact_preview(&last_output, 320));
            if !stage_ok {
                run_status = WorkflowRunStatus::Failed;
                break 'waves;
            }
        }
    }

    if let Some(ref cp_id) = checkpoint_id {
        if let Err(err) = runtime
            .checkpoints
            .finalize_checkpoint(&cfg.checkpoints, cp_id)
            .await
        {
            tracing::warn!(
                workflow = %spec.slug,
                checkpoint_id = %cp_id,
                error = %err,
                "failed to finalize workflow checkpoint"
            );
        }
        if run_status == WorkflowRunStatus::Failed && spec.rollback_on_failure {
            match runtime
                .rewind_checkpoint(&RewindRequest {
                    checkpoint_id: cp_id.clone(),
                    mode: RewindMode::CodeOnly,
                    files: Vec::new(),
                    overwrite_manual_edits: true,
                    summarize_abandoned: false,
                })
                .await
            {
                Ok(report) => {
                    let note = format!(
                        "Auto-rolled back to checkpoint {} ({} restored, {} deleted).",
                        &cp_id[..cp_id.len().min(8)],
                        report.restored_files.len(),
                        report.deleted_files.len()
                    );
                    last_summary = Some(match last_summary {
                        Some(prev) => format!("{prev} | {note}"),
                        None => note,
                    });
                }
                Err(err) => {
                    tracing::warn!(
                        workflow = %spec.slug,
                        checkpoint_id = %cp_id,
                        error = %err,
                        "workflow rollback_on_failure rewind failed"
                    );
                    let note = format!("Auto-rollback failed: {err}");
                    last_summary = Some(match last_summary {
                        Some(prev) => format!("{prev} | {note}"),
                        None => note,
                    });
                }
            }
        }
    }

    let record = WorkflowRunRecord {
        id: run_id,
        workflow_slug: spec.slug.clone(),
        session_id: caller_session_id.map(str::to_string),
        workspace_dir: workspace_dir.display().to_string(),
        goal_override: effective_goal,
        status: run_status,
        total_retries,
        duration_ms: started.elapsed().as_millis() as u64,
        stage_outcomes,
        checkpoint_id,
        resumed_from_run_id: clean_resume_id,
        summary: last_summary,
        created_at: Utc::now(),
    };

    let _ = runtime.store.record_workflow_run(&record);
    let wf_uri = format!("{CONTEXT_URI_SCHEME}workflows/{}", spec.slug);
    let mut uris: BTreeSet<String> = adaptive.recalled_uris().clone();
    uris.insert(wf_uri.clone());
    let _ = runtime.store.record_turn_context_outcomes(
        &uris,
        run_status == WorkflowRunStatus::Succeeded,
        total_retries,
    );
    if let Some(sid) = caller_session_id.map(str::trim).filter(|s| !s.is_empty()) {
        let _ = runtime.store.upsert_context_relation(
            &wf_uri,
            &format!("{CONTEXT_URI_SCHEME}sessions/{sid}"),
            ContextRelationKind::AppliesTo,
            &format!("Executed workflow `{}` ({})", spec.slug, run_status.as_str()),
            None,
        );
    } else {
        let _ = runtime.store.upsert_context_relation(
            &wf_uri,
            &format!("{CONTEXT_URI_SCHEME}host/dirs/workspace"),
            ContextRelationKind::AppliesTo,
            &format!(
                "Executed workflow `{}` directly against workspace ({})",
                spec.slug,
                run_status.as_str()
            ),
            None,
        );
    }

    // Auto-link referenced stage skills and companion starter-pack skills into the zenko:// graph.
    let mut linked_skills: BTreeSet<String> = BTreeSet::new();
    for stage in &spec.stages {
        if let Some(skill_slug) = stage
            .skill_slug
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            && linked_skills.insert(skill_slug.to_ascii_lowercase())
        {
            let _ = runtime.store.upsert_context_relation(
                &wf_uri,
                &format!("{CONTEXT_URI_SCHEME}skills/{skill_slug}"),
                ContextRelationKind::Cites,
                &format!("Workflow `{}` stage `{}` invokes skill `{skill_slug}`", spec.slug, stage.id),
                None,
            );
        }
    }
    if let Some(companion) = zenko_memory::starter_pack_companion_skill(&spec.slug)
        && linked_skills.insert(companion.to_ascii_lowercase())
    {
        let _ = runtime.store.upsert_context_relation(
            &wf_uri,
            &format!("{CONTEXT_URI_SCHEME}skills/{companion}"),
            ContextRelationKind::RelatedTo,
            &format!("Starter pack verification workflow `{}` pairs with skill `{companion}`", spec.slug),
            None,
        );
    }

    Ok(record)
}
