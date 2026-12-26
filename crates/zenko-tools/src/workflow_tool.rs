//! Deferred `workflow_tool` — list, inspect, validate, create, approve, delete, inspect history,
//! and execute declarative multi-stage DAG Workflows (`zenko://workflows/<slug>`).

use async_trait::async_trait;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    ResourceLockKey, Result, RiskLevel, SkillAuthor, TOOL_WORKFLOW, Tool, ToolAvailabilityContext,
    ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSet, ToolSpec,
    WORKFLOW_ACTIONS_ALL, WORKFLOW_RUN_DEFAULT_LIMIT, WorkflowAction, WorkflowBridge,
    WorkflowPatchSpec, WorkflowSource, WorkflowSpec, WorkflowStage, WorkflowStatus, ZenkoError,
    compact_preview,
};
use zenko_memory::{render_workflow_markdown, validate_and_partition_workflow_waves};

pub struct WorkflowTool {
    bridge: Arc<dyn WorkflowBridge>,
}

impl WorkflowTool {
    pub fn new(bridge: Arc<dyn WorkflowBridge>) -> Self {
        Self { bridge }
    }
}

#[async_trait]
impl Tool for WorkflowTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::Automation
    }

    fn is_available(&self, ctx: &ToolAvailabilityContext) -> bool {
        !ctx.is_subagent
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Shared
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .and_then(WorkflowAction::parse);
        match action {
            Some(a) if !a.is_mutating() => ToolConcurrency::Shared,
            _ => {
                let slug = args
                    .get("slug")
                    .and_then(Value::as_str)
                    .unwrap_or("workflow")
                    .trim()
                    .to_ascii_lowercase();
                ToolConcurrency::Keyed(ResourceLockKey::Workflow(slug))
            }
        }
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_WORKFLOW.into(),
            description: "Manage and execute declarative multi-stage DAG Workflows (`zenko://workflows/<slug>`): `list`, `get`, `validate`, `create`, `patch`, `approve`, `archive`, `delete`, `run`, `history`, `snapshots`, `rollback`. Prefer `patch` for partial edits (metadata, triggers, stage upserts/removals) with automatic `.history/` backups.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": WORKFLOW_ACTIONS_ALL,
                        "description": "Workflow operation"
                    },
                    "slug": { "type": "string", "description": "Workflow kebab-case slug (e.g. `bugfix-verify-loop`)" },
                    "name": { "type": "string", "description": "Human-readable workflow title (for `create` / `patch`)" },
                    "description": { "type": "string", "description": "Concise purpose & when to use this workflow (for `create` / `patch`)" },
                    "status": { "type": "string", "enum": ["active", "draft", "archived"], "description": "Workflow lifecycle status (for `create` / `patch`)" },
                    "triggers": { "type": "array", "items": { "type": "string" }, "description": "Trigger phrases for automatic orchestrator matching" },
                    "add_triggers": { "type": "array", "items": { "type": "string" }, "description": "Trigger phrases to append (for `patch`)" },
                    "remove_triggers": { "type": "array", "items": { "type": "string" }, "description": "Trigger phrases to remove (for `patch`)" },
                    "workspace_scope": { "type": "boolean", "description": "Save into repo `.zenko/workflows/` (true) vs global `~/.zenko/workflows/` (false, default)" },
                    "auto_checkpoint": { "type": "boolean", "description": "Capture a Shadow-Git / ContentBlobs workspace checkpoint before executing mutating stages" },
                    "rollback_on_failure": { "type": "boolean", "description": "Automatically restore the pre-run checkpoint if the workflow terminates with `failed`" },
                    "stages": {
                        "type": "array",
                        "description": "Typed DAG stage definitions (`deterministic`, `parallel_fan_out`, `agent_loop`, `verify_gate`)",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "string" },
                                "title": { "type": "string" },
                                "kind": { "type": "string", "enum": ["deterministic", "agent_loop", "parallel_fan_out", "verify_gate"] },
                                "depends_on": { "type": "array", "items": { "type": "string" } },
                                "command": { "type": "array", "items": { "type": "string" } },
                                "parallel_commands": { "type": "array", "items": { "type": "array", "items": { "type": "string" } } },
                                "prompt": { "type": "string" },
                                "skill_slug": { "type": "string" },
                                "allowed_tools": { "type": "array", "items": { "type": "string" } },
                                "max_iterations": { "type": "integer" },
                                "model_tier": { "type": "string", "enum": ["fast", "lead", "plan", "advisor"] },
                                "on_fail_stage": { "type": "string" },
                                "max_retries": { "type": "integer" }
                            },
                            "required": ["id", "title", "kind"]
                        }
                    },
                    "upsert_stages": {
                        "type": "array",
                        "description": "Stages to add or replace by `id` (for `patch`)"
                    },
                    "remove_stage_ids": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Stage IDs to remove (for `patch`)"
                    },
                    "snapshot_id": { "type": "string", "description": "Snapshot ID from `snapshots` (for `rollback`)" },
                    "cwd": { "type": "string", "description": "Optional target directory override (absolute or relative to session workspace) for `run`, `list`, `get`, or `validate`" },
                    "goal": { "type": "string", "description": "Task-specific objective passed into `agent_loop` stages (for `run`)" },
                    "resume_run_id": { "type": "string", "description": "Optional prior failed run ID (`wfr_...`) to skip already-succeeded stages and resume from failure (for `run`)" },
                    "limit": { "type": "integer", "description": "Max run records to return (for `history`)" }
                },
                "required": ["action"]
            }),
            risk: RiskLevel::Moderate,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let action_raw = args
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `action` for `workflow_tool`".into()))?;
        let action = WorkflowAction::parse(action_raw).ok_or_else(|| {
            ZenkoError::Tool(format!(
                "unknown `workflow_tool` action `{action_raw}` (use list, get, validate, create, approve, delete, run, history)"
            ))
        })?;

        match action {
            WorkflowAction::List => {
                let effective_ws = resolve_optional_workflow_cwd(&ctx.workspace_dir, &args)?;
                let items = self.bridge.list_workflows(&effective_ws)?;
                let mut out = format!("Declarative Workflows ({}):\n", items.len());
                for (wf, tel) in &items {
                    let tel_str = match tel.total_runs > 0 {
                        true => format!(
                            " · {:.0}% pass ({} runs)",
                            tel.pass_rate * 100.0,
                            tel.total_runs
                        ),
                        false => String::new(),
                    };
                    out.push_str(&format!(
                        "- `zenko://workflows/{}` [{}|{}|{} stages{tel_str}] — {}\n",
                        wf.slug,
                        wf.source.as_str(),
                        wf.status.as_str(),
                        wf.stages.len(),
                        compact_preview(&wf.description, 110)
                    ));
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "workflows": items })),
                })
            }
            WorkflowAction::Get => {
                let effective_ws = resolve_optional_workflow_cwd(&ctx.workspace_dir, &args)?;
                let slug = args
                    .get("slug")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`get` requires `slug`".into()))?;
                let Some((wf, tel)) = self.bridge.get_workflow(&effective_ws, slug)? else {
                    return Err(ZenkoError::NotFound(format!("workflow `{slug}` not found")));
                };
                let md = render_workflow_markdown(&wf, Some(&tel));
                Ok(ToolOutput {
                    content: md,
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "workflow": wf, "telemetry": tel })),
                })
            }
            WorkflowAction::Validate => {
                let effective_ws = resolve_optional_workflow_cwd(&ctx.workspace_dir, &args)?;
                let has_inline_stages = args
                    .get("stages")
                    .and_then(Value::as_array)
                    .is_some_and(|a| !a.is_empty());
                let spec = match has_inline_stages {
                    true => parse_workflow_spec_arg(&args, WorkflowStatus::Active)?,
                    false => match args.get("slug").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                        Some(slug) => self
                            .bridge
                            .get_workflow(&effective_ws, slug)?
                            .map(|(wf, _)| wf)
                            .ok_or_else(|| {
                                ZenkoError::NotFound(format!("workflow `{slug}` not found"))
                            })?,
                        None => parse_workflow_spec_arg(&args, WorkflowStatus::Active)?,
                    },
                };
                let waves = validate_and_partition_workflow_waves(&spec)?;
                self.bridge.validate_workflow_policy(&spec)?;
                let wave_ids: Vec<Vec<&str>> = waves
                    .iter()
                    .map(|w| w.iter().map(|&i| spec.stages[i].id.as_str()).collect())
                    .collect();
                let ordered_ids: Vec<&str> = wave_ids.iter().flatten().copied().collect();
                let wave_desc: Vec<String> = wave_ids
                    .iter()
                    .enumerate()
                    .map(|(i, w)| format!("W{}: [{}]", i + 1, w.join(" || ")))
                    .collect();
                Ok(ToolOutput {
                    content: format!(
                        "Workflow `{}` DAG is valid ({} stages across {} wave(s)): {}",
                        spec.slug,
                        spec.stages.len(),
                        waves.len(),
                        wave_desc.join(" -> ")
                    ),
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "valid": true, "order": ordered_ids, "waves": wave_ids })),
                })
            }
            WorkflowAction::Create => {
                let spec = parse_workflow_spec_arg(&args, WorkflowStatus::Active)?;
                let ws_scope = args
                    .get("workspace_scope")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let saved = self
                    .bridge
                    .save_workflow(&ctx.workspace_dir, spec, ws_scope)?;
                Ok(ToolOutput {
                    content: format!(
                        "Saved workflow `zenko://workflows/{}` ({} stages, status={}, source={}, stable_id={}).",
                        saved.slug,
                        saved.stages.len(),
                        saved.status.as_str(),
                        saved.source.as_str(),
                        saved.stable_id.as_deref().unwrap_or("-")
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&saved).ok(),
                })
            }
            WorkflowAction::Patch => {
                let slug = args
                    .get("slug")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`patch` requires `slug`".into()))?;
                let parse_str_vec = |k: &str| -> Vec<String> {
                    args.get(k)
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .map(String::from)
                                .collect()
                        })
                        .unwrap_or_default()
                };
                let upsert_stages: Vec<WorkflowStage> = match args.get("upsert_stages") {
                    Some(v) => serde_json::from_value(v.clone())
                        .map_err(|e| ZenkoError::Tool(format!("invalid `upsert_stages`: {e}")))?,
                    None => Vec::new(),
                };
                let patch = WorkflowPatchSpec {
                    name: args.get("name").and_then(Value::as_str).map(String::from),
                    description: args
                        .get("description")
                        .and_then(Value::as_str)
                        .map(String::from),
                    triggers: args
                        .get("triggers")
                        .and_then(Value::as_array)
                        .map(|_| parse_str_vec("triggers")),
                    add_triggers: parse_str_vec("add_triggers"),
                    remove_triggers: parse_str_vec("remove_triggers"),
                    status: args
                        .get("status")
                        .and_then(Value::as_str)
                        .map(WorkflowStatus::from_str_loose),
                    auto_checkpoint: args.get("auto_checkpoint").and_then(Value::as_bool),
                    rollback_on_failure: args.get("rollback_on_failure").and_then(Value::as_bool),
                    upsert_stages,
                    remove_stage_ids: parse_str_vec("remove_stage_ids"),
                };
                let (saved, snap) = self
                    .bridge
                    .patch_workflow(&ctx.workspace_dir, slug, patch)?;
                Ok(ToolOutput {
                    content: format!(
                        "Patched workflow `zenko://workflows/{}` ({} stages, status={}, backup={}).",
                        saved.slug,
                        saved.stages.len(),
                        saved.status.as_str(),
                        snap.as_ref().map(|s| s.id.as_str()).unwrap_or("none")
                    ),
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "workflow": saved, "backup_snapshot": snap })),
                })
            }
            WorkflowAction::Approve => {
                let slug = args
                    .get("slug")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`approve` requires `slug`".into()))?;
                let approved = self.bridge.approve_workflow(&ctx.workspace_dir, slug)?;
                Ok(ToolOutput {
                    content: format!(
                        "Approved workflow `zenko://workflows/{}` (status={}).",
                        approved.slug,
                        approved.status.as_str()
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&approved).ok(),
                })
            }
            WorkflowAction::Archive => {
                let slug = args
                    .get("slug")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`archive` requires `slug`".into()))?;
                let archived = self.bridge.set_workflow_status(
                    &ctx.workspace_dir,
                    slug,
                    WorkflowStatus::Archived,
                )?;
                Ok(ToolOutput {
                    content: format!(
                        "Archived workflow `zenko://workflows/{}` (status={}).",
                        archived.slug,
                        archived.status.as_str()
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&archived).ok(),
                })
            }
            WorkflowAction::Snapshots => {
                let slug = args.get("slug").and_then(Value::as_str);
                let snaps = self
                    .bridge
                    .list_workflow_snapshots(&ctx.workspace_dir, slug)?;
                if snaps.is_empty() {
                    return Ok(ToolOutput::ok("No workflow version snapshots found."));
                }
                let lines = snaps
                    .iter()
                    .take(25)
                    .map(|s| {
                        format!(
                            "- `{}` (slug=`{}`, reason={}, {}B, {})",
                            s.id,
                            s.slug,
                            s.reason,
                            s.bytes,
                            s.created_at.format("%Y-%m-%d %H:%M UTC")
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                Ok(ToolOutput {
                    content: lines,
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "snapshots": snaps })),
                })
            }
            WorkflowAction::Rollback => {
                let snapshot_id = args
                    .get("snapshot_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`rollback` requires `snapshot_id`".into()))?;
                let restored = self
                    .bridge
                    .rollback_workflow(&ctx.workspace_dir, snapshot_id)?;
                Ok(ToolOutput {
                    content: format!(
                        "Rolled back workflow `zenko://workflows/{}` from snapshot `{snapshot_id}` ({} stages, status={}).",
                        restored.slug,
                        restored.stages.len(),
                        restored.status.as_str()
                    ),
                    is_error: false,
                    diff: None,
                    metadata: serde_json::to_value(&restored).ok(),
                })
            }
            WorkflowAction::Delete => {
                let slug = args
                    .get("slug")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`delete` requires `slug`".into()))?;
                let removed = self.bridge.delete_workflow(&ctx.workspace_dir, slug)?;
                Ok(ToolOutput {
                    content: match removed {
                        true => format!("Deleted custom workflow `{slug}`."),
                        false => format!("No custom workflow `{slug}` found on disk (built-ins cannot be deleted)."),
                    },
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "deleted": removed, "slug": slug })),
                })
            }
            WorkflowAction::History => {
                let slug = args.get("slug").and_then(Value::as_str);
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(WORKFLOW_RUN_DEFAULT_LIMIT as u64) as usize;
                let runs = self.bridge.list_workflow_runs(slug, limit)?;
                let mut out = format!("Workflow runs ({}):\n", runs.len());
                for r in &runs {
                    out.push_str(&format!(
                        "- `{}` [{} | {} | {}ms | retries={}] — {}\n",
                        r.id,
                        r.workflow_slug,
                        r.status.as_str(),
                        r.duration_ms,
                        r.total_retries,
                        compact_preview(r.summary.as_deref().unwrap_or(""), 100)
                    ));
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({ "runs": runs })),
                })
            }
            WorkflowAction::Run => {
                let slug = args
                    .get("slug")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`run` requires `slug`".into()))?;
                let effective_ws = resolve_optional_workflow_cwd(&ctx.workspace_dir, &args)?;
                let goal = args
                    .get("goal")
                    .or_else(|| args.get("prompt"))
                    .and_then(Value::as_str);
                let resume_run_id = args
                    .get("resume_run_id")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
                let run = self
                    .bridge
                    .run_workflow(
                        slug,
                        goal,
                        Some(&ctx.session_id),
                        &effective_ws,
                        resume_run_id,
                        cancel,
                    )
                    .await?;
                let cp_tag = run
                    .checkpoint_id
                    .as_deref()
                    .map(|id| format!(" | cp={id}"))
                    .unwrap_or_default();
                let res_tag = run
                    .resumed_from_run_id
                    .as_deref()
                    .map(|id| format!(" | resumed={id}"))
                    .unwrap_or_default();
                let mut out = format!(
                    "Workflow `zenko://workflows/{}` finished [id={} | status={} | {}ms | retries={}{cp_tag}{res_tag}]:\n",
                    run.workflow_slug,
                    run.id,
                    run.status.as_str(),
                    run.duration_ms,
                    run.total_retries
                );
                for st in &run.stage_outcomes {
                    let badge = match st.succeeded {
                        true => "PASS",
                        false => "FAIL",
                    };
                    out.push_str(&format!(
                        "- [{}] `{}` ({}, {}ms, attempts={}): {}\n",
                        badge,
                        st.stage_id,
                        st.kind.as_str(),
                        st.duration_ms,
                        st.attempts,
                        compact_preview(&st.output_excerpt, 220)
                    ));
                }
                Ok(ToolOutput {
                    content: out,
                    is_error: run.status != zenko_core::WorkflowRunStatus::Succeeded,
                    diff: None,
                    metadata: serde_json::to_value(&run).ok(),
                })
            }
        }
    }
}

fn parse_workflow_spec_arg(args: &Value, default_status: WorkflowStatus) -> Result<WorkflowSpec> {
    let slug = args
        .get("slug")
        .and_then(Value::as_str)
        .ok_or_else(|| ZenkoError::Tool("workflow requires `slug`".into()))?
        .to_string();
    let name = args
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(&slug)
        .to_string();
    let description = args
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("Declarative Zenko DAG workflow")
        .to_string();
    let triggers: Vec<String> = args
        .get("triggers")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect()
        })
        .unwrap_or_default();
    let stages_val = args
        .get("stages")
        .cloned()
        .ok_or_else(|| ZenkoError::Tool("workflow requires non-empty `stages` array".into()))?;
    let stages: Vec<WorkflowStage> = serde_json::from_value(stages_val)
        .map_err(|e| ZenkoError::Tool(format!("invalid `stages` definition: {e}")))?;
    let status = args
        .get("status")
        .and_then(Value::as_str)
        .map(WorkflowStatus::from_str_loose)
        .unwrap_or(default_status);
    Ok(WorkflowSpec {
        slug,
        stable_id: args
            .get("stable_id")
            .and_then(Value::as_str)
            .map(str::to_string),
        name,
        description,
        triggers,
        status,
        source: WorkflowSource::Global,
        author: SkillAuthor::Agent,
        auto_checkpoint: args
            .get("auto_checkpoint")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        rollback_on_failure: args
            .get("rollback_on_failure")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        stages,
        updated_at: None,
    })
}

fn resolve_optional_workflow_cwd(
    default_workspace: &std::path::Path,
    args: &Value,
) -> Result<std::path::PathBuf> {
    let raw = args
        .get("cwd")
        .or_else(|| args.get("working_dir"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(raw) = raw else {
        return Ok(default_workspace.to_path_buf());
    };
    let expanded = match raw.strip_prefix("~/") {
        Some(rest) => match std::env::var_os("HOME") {
            Some(home) => std::path::PathBuf::from(home).join(rest),
            None => std::path::PathBuf::from(raw),
        },
        None if raw == "~" => std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::path::PathBuf::from(raw)),
        None => std::path::PathBuf::from(raw),
    };
    let candidate = match expanded.is_absolute() {
        true => expanded,
        false => default_workspace.join(expanded),
    };
    if !candidate.is_dir() {
        return Err(ZenkoError::Tool(format!(
            "workflow `cwd` does not exist or is not a directory: {}",
            candidate.display()
        )));
    }
    Ok(std::fs::canonicalize(&candidate).unwrap_or(candidate))
}
