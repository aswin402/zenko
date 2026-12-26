//! Phase 5 first-class async subagent orchestration tools (`spawn_agent`, `agent_list`,
//! `agent_message`, `agent_wait`, `agent_kill`) — zero `/commands` dependency, declarative roles.

use async_trait::async_trait;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    AGENT_CONTROL_ACTIONS, AgentDeliveryAction, AgentMessageOptions, MODEL_ROUTING_ROLES,
    ModelRoutingRole, ResourceLockKey, Result, RiskLevel, SUBAGENT_DEFAULT_WAIT_SECS,
    SUBAGENT_LIST_DEFAULT_LIMIT, SUBAGENT_MAX_WAIT_SECS, SUBAGENT_ROLE_REGISTRY, SubagentBridge,
    SubagentSpawnRequest, SubagentWorkspaceMode, TOOL_AGENT_CONTROL, TOOL_AGENT_WORKTREE,
    TOOL_SPAWN_AGENT, Tool, ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSpec,
    WORKTREE_ACTIONS, WorktreeAction, ZenkoError,
};

pub struct SpawnAgentTool {
    bridge: Arc<dyn SubagentBridge>,
}

impl SpawnAgentTool {
    pub fn new(bridge: Arc<dyn SubagentBridge>) -> Self {
        Self { bridge }
    }
}

#[async_trait]
impl Tool for SpawnAgentTool {
    fn toolset(&self) -> zenko_core::ToolSet {
        zenko_core::ToolSet::Subagents
    }

    fn spec(&self) -> ToolSpec {
        let role_enum: Vec<Value> = SUBAGENT_ROLE_REGISTRY
            .iter()
            .map(|r| Value::String(r.id.to_string()))
            .collect();
        let role_ids: Vec<&str> = SUBAGENT_ROLE_REGISTRY.iter().map(|r| r.id).collect();
        let tier_enum: Vec<Value> = MODEL_ROUTING_ROLES
            .iter()
            .map(|&r| Value::String(r.to_string()))
            .collect();
        ToolSpec {
            name: TOOL_SPAWN_AGENT.into(),
            description: format!(
                "Delegate a subtask to an isolated child subagent (`{}`). Set `run_in_background: true` for parallel fan-out + `agent_control`; `coder` defaults to a git worktree; `custom` accepts `custom_directive`, `cognitive_tier`, `read_only`, and `tool_subset`.",
                role_ids.join("`, `")
            ),
            parameters: json!({
                "type": "object",
                "properties": {
                    "role": { "type": "string", "enum": role_enum, "description": "Role profile." },
                    "goal": { "type": "string", "description": "Concrete self-contained objective." },
                    "context": { "type": "string", "description": "Focused handoff notes (paths, constraints, findings)." },
                    "custom_directive": { "type": "string", "description": "Custom specialist persona/instructions." },
                    "cognitive_tier": { "type": "string", "enum": tier_enum, "description": "Model routing slot (`fast`, `lead`, `plan`, `advisor`)." },
                    "read_only": { "type": "boolean", "description": "Clamp child to read-only tools." },
                    "tool_subset": { "type": "array", "items": { "type": "string" }, "description": "Narrowed tool allowlist." },
                    "allowed_paths": { "type": "array", "items": { "type": "string" }, "description": "Workspace-relative path prefixes (monotonically narrowed)." },
                    "allowed_domains": { "type": "array", "items": { "type": "string" }, "description": "Lowercase host/domain suffixes (monotonically narrowed)." },
                    "run_in_background": { "type": "boolean", "description": "Return child ID immediately for parallel fan-out." },
                    "workspace": { "type": "string", "enum": ["inherit", "worktree"], "description": "Workspace isolation mode." },
                    "output_schema": { "type": "object", "description": "JSON Schema for structured child output." },
                    "model": { "type": "string", "description": "Explicit model ID override." },
                    "fork_context": { "type": "boolean", "description": "Inject bounded parent branch digest." },
                    "include_uncommitted": { "type": "boolean", "description": "Snapshot uncommitted changes into worktree." },
                    "max_duration_secs": { "type": "integer", "description": "Wall-clock timeout cap (seconds)." },
                    "max_cost_usd": { "type": "number", "description": "USD spend ceiling." },
                    "evaluate_only": { "type": "boolean", "description": "When true, runs the zero-token analytical `EvaluateSubagentSplit` ROI gate without spawning a child." }
                },
                "required": ["role", "goal"]
            }),
            risk: RiskLevel::Safe,
        }
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Shared
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Eager
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let role = args
            .get("role")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `role`".into()))?
            .to_string();
        let goal = args
            .get("goal")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `goal`".into()))?
            .to_string();
        let context = args
            .get("context")
            .and_then(Value::as_str)
            .map(String::from);
        let run_in_background = args
            .get("run_in_background")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let workspace_mode = args
            .get("workspace")
            .and_then(Value::as_str)
            .map(SubagentWorkspaceMode::from_str_loose);
        let output_schema = args.get("output_schema").filter(|v| v.is_object()).cloned();
        let model_override = args.get("model").and_then(Value::as_str).map(String::from);
        let fork_context = args
            .get("fork_context")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let include_uncommitted = args
            .get("include_uncommitted")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let max_duration_secs = args.get("max_duration_secs").and_then(Value::as_u64);
        let max_cost_usd = args.get("max_cost_usd").and_then(Value::as_f64);
        let custom_directive = args
            .get("custom_directive")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        let cognitive_tier = args
            .get("cognitive_tier")
            .and_then(Value::as_str)
            .and_then(ModelRoutingRole::parse);
        let read_only = args.get("read_only").and_then(Value::as_bool);
        let tool_subset: Vec<String> = args
            .get("tool_subset")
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
        let allowed_paths: Vec<String> = args
            .get("allowed_paths")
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
        let allowed_domains: Vec<String> = args
            .get("allowed_domains")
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
        let resource_scope = zenko_core::ResourceScope::from_raw(&allowed_paths, &allowed_domains);
        let evaluate_only = args
            .get("evaluate_only")
            .and_then(Value::as_bool)
            .unwrap_or(false);

        let spawn_req = SubagentSpawnRequest {
            parent_session_id: ctx.session_id.clone(),
            role,
            goal,
            context,
            run_in_background,
            workspace_mode,
            output_schema,
            model_override,
            fork_context,
            include_uncommitted,
            max_duration_secs,
            max_cost_usd,
            custom_directive,
            cognitive_tier,
            read_only,
            tool_subset,
            resource_scope,
        };

        if evaluate_only {
            let eval = self.bridge.evaluate_subagent_split(&spawn_req).await?;
            return Ok(ToolOutput {
                content: format!(
                    "EvaluateSubagentSplit verdict=`{}` (parent_fill={:.0}%, bootstrap={} tok, est_work={} tok, net={:+.0} tok): {}",
                    eval.verdict.as_str(),
                    eval.parent_fill_ratio * 100.0,
                    eval.cold_bootstrap_tokens,
                    eval.estimated_child_work_tokens,
                    eval.net_token_savings,
                    eval.reason
                ),
                is_error: false,
                diff: None,
                metadata: serde_json::to_value(&eval).ok(),
            });
        }

        let rec = self.bridge.spawn_agent(spawn_req).await?;

        let content = match run_in_background {
            true => format!(
                "Spawned background `{}` subagent `{}` (workspace={}, branch={}). Use `agent_wait` or `agent_message` to coordinate.",
                rec.role,
                rec.id,
                rec.workspace_mode.as_str(),
                rec.worktree_branch.as_deref().unwrap_or("inherit")
            ),
            false => {
                let mut lines = vec![format!(
                    "Subagent `{}` (role={}, status={}, tokens={}, cost=${:.4})",
                    rec.id,
                    rec.role,
                    rec.status.as_str(),
                    rec.tokens_used,
                    rec.cost_usd
                )];
                if let Some(ref br) = rec.worktree_branch {
                    lines.push(format!(
                        "Worktree branch: `{br}` ({} changed file(s))",
                        rec.changed_files.len()
                    ));
                }
                if let Some(ref stat) = rec.diff_stat {
                    lines.push(format!("Diff stat:\n{stat}"));
                }
                match (&rec.structured_output, &rec.summary) {
                    (Some(structured), _) => lines.push(format!(
                        "Structured JSON:\n{}",
                        serde_json::to_string_pretty(structured).unwrap_or_default()
                    )),
                    (None, Some(sum)) => lines.push(format!("Summary:\n{sum}")),
                    (None, None) => {}
                }
                lines.join("\n")
            }
        };

        let mut out = ToolOutput::ok(content);
        out.metadata = serde_json::to_value(&rec).ok();
        Ok(out)
    }
}

/// Unified deferred subagent lifecycle tool (`list`, `message`, `wait`, `kill`).
/// Legacy names (`agent_list`, `agent_message`, `agent_wait`, `agent_kill`) resolve cleanly
/// via `TOOL_ACTION_SHIMS` before policy and concurrency dispatch.
pub struct AgentControlTool {
    bridge: Arc<dyn SubagentBridge>,
}

impl AgentControlTool {
    pub fn new(bridge: Arc<dyn SubagentBridge>) -> Self {
        Self { bridge }
    }
}

#[async_trait]
impl Tool for AgentControlTool {
    fn toolset(&self) -> zenko_core::ToolSet {
        zenko_core::ToolSet::Subagents
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Shared
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match args
            .get("action")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("message") => {
                let to = args
                    .get("to")
                    .or_else(|| args.get("agent_id"))
                    .and_then(Value::as_str)
                    .unwrap_or("default");
                ToolConcurrency::Keyed(ResourceLockKey::Agent(to.to_string()))
            }
            Some("kill") => {
                let id = args
                    .get("agent_id")
                    .or_else(|| args.get("to"))
                    .and_then(Value::as_str)
                    .unwrap_or("default");
                ToolConcurrency::Keyed(ResourceLockKey::Agent(id.to_string()))
            }
            _ => ToolConcurrency::Shared,
        }
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_AGENT_CONTROL.into(),
            description: "Inspect, message, await, or terminate spawned child subagents (`list`, `message`, `wait`, `kill`). Nuclear-family isolated; `message` live-steers or resumes idle children; `wait` is zero-CPU event-driven.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": AGENT_CONTROL_ACTIONS,
                        "description": "Subagent lifecycle operation (`list`, `message`, `wait`, `kill`)."
                    },
                    "all": { "type": "boolean", "description": "List subagents across all sessions (`list`)." },
                    "limit": { "type": "integer", "description": "Max records returned (`list`)." },
                    "to": { "type": "string", "description": "Target agent/session ID (`message`)." },
                    "message": { "type": "string", "description": "Instruction or steering update (`message`)." },
                    "resume": { "type": "boolean", "description": "Resume completed/idle child on `message` (default true)." },
                    "interrupt": { "type": "boolean", "description": "Interrupt running child and restart with `message`." },
                    "agent_ids": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "Subagent IDs to await (`wait`; empty = all running children)."
                    },
                    "wait_all": { "type": "boolean", "description": "Wait for all listed agents (`wait`, default true; false = first finished)." },
                    "timeout_secs": { "type": "integer", "description": "Max seconds to wait (`wait`)." },
                    "agent_id": { "type": "string", "description": "Target subagent ID (`kill`, or fallback for `message`/`wait`)." },
                    "remove_worktree": { "type": "boolean", "description": "Remove temporary git worktree & branch on `kill` (default true)." }
                },
                "required": ["action"]
            }),
            risk: RiskLevel::Safe,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "list".to_string());

        match action.as_str() {
            "list" => {
                let all = args.get("all").and_then(Value::as_bool).unwrap_or(false);
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(SUBAGENT_LIST_DEFAULT_LIMIT as u64) as usize;
                let parent_filter = match all {
                    true => None,
                    false => Some(ctx.session_id.as_str()),
                };
                let list = self.bridge.list_agents(parent_filter, limit)?;
                let content = match list.is_empty() {
                    true => "No subagents found.".to_string(),
                    false => list
                        .iter()
                        .map(|r| {
                            format!(
                                "- {} [{}] status={} depth={} ws={} branch={} tokens={}",
                                r.id,
                                r.role,
                                r.status.as_str(),
                                r.depth,
                                r.workspace_mode.as_str(),
                                r.worktree_branch.as_deref().unwrap_or("-"),
                                r.tokens_used
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                };
                let mut out = ToolOutput::ok(content);
                out.metadata = serde_json::to_value(&list).ok();
                Ok(out)
            }
            "message" => {
                let to = args
                    .get("to")
                    .or_else(|| args.get("agent_id"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("missing `to`".into()))?;
                let message = args
                    .get("message")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("missing `message`".into()))?;
                let resume = args.get("resume").and_then(Value::as_bool).unwrap_or(true);
                let interrupt = args
                    .get("interrupt")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let mail = self
                    .bridge
                    .send_message(
                        &ctx.session_id,
                        to,
                        message,
                        AgentMessageOptions { resume, interrupt },
                    )
                    .await?;
                let delivery = mail
                    .delivery_action
                    .map(AgentDeliveryAction::as_str)
                    .unwrap_or("queued");
                let mut out = ToolOutput::ok(format!(
                    "Delivered message `{}` to `{}` (action={delivery}).",
                    mail.id, mail.to_session_id
                ));
                out.metadata = serde_json::to_value(&mail).ok();
                Ok(out)
            }
            "wait" => {
                let mut agent_ids: Vec<String> = args
                    .get("agent_ids")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(String::from)
                            .collect()
                    })
                    .unwrap_or_default();
                if agent_ids.is_empty()
                    && let Some(single) = args
                        .get("agent_id")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                {
                    agent_ids.push(single.to_string());
                }
                let wait_all = args
                    .get("wait_all")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let timeout_secs = args
                    .get("timeout_secs")
                    .and_then(Value::as_u64)
                    .unwrap_or(SUBAGENT_DEFAULT_WAIT_SECS)
                    .clamp(1, SUBAGENT_MAX_WAIT_SECS);
                let records = self
                    .bridge
                    .wait_agents(
                        &ctx.session_id,
                        &agent_ids,
                        wait_all,
                        Duration::from_secs(timeout_secs),
                    )
                    .await?;
                let content = match records.is_empty() {
                    true => "No matching subagents to await.".to_string(),
                    false => records
                        .iter()
                        .map(|r| {
                            let body = match (&r.structured_output, &r.summary) {
                                (Some(v), _) => serde_json::to_string_pretty(v).unwrap_or_default(),
                                (None, Some(s)) => s.clone(),
                                (None, None) => "(still running)".to_string(),
                            };
                            let wt_info = match &r.worktree_branch {
                                Some(br) => format!(" branch={br} changed={}", r.changed_files.len()),
                                None => String::new(),
                            };
                            format!(
                                "### {} [{}] status={}{wt_info}\n{}",
                                r.id,
                                r.role,
                                r.status.as_str(),
                                body
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("\n\n"),
                };
                let mut out = ToolOutput::ok(content);
                out.metadata = serde_json::to_value(&records).ok();
                Ok(out)
            }
            "kill" => {
                let agent_id = args
                    .get("agent_id")
                    .or_else(|| args.get("to"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("missing `agent_id`".into()))?;
                let remove_wt = args
                    .get("remove_worktree")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                match self
                    .bridge
                    .kill_agent(&ctx.session_id, agent_id, remove_wt)
                    .await?
                {
                    Some(rec) => {
                        let mut out = ToolOutput::ok(format!(
                            "Terminated subagent `{}` (status={}, worktree_removed={remove_wt}).",
                            rec.id,
                            rec.status.as_str()
                        ));
                        out.metadata = serde_json::to_value(&rec).ok();
                        Ok(out)
                    }
                    None => Ok(ToolOutput::err(format!("Subagent `{agent_id}` not found."))),
                }
            }
            other => Err(ZenkoError::Tool(format!(
                "Unknown `agent_control` action `{other}`. Expected one of: {}",
                AGENT_CONTROL_ACTIONS.join(", ")
            ))),
        }
    }
}

pub struct AgentWorktreeTool {
    bridge: Arc<dyn SubagentBridge>,
}

impl AgentWorktreeTool {
    pub fn new(bridge: Arc<dyn SubagentBridge>) -> Self {
        Self { bridge }
    }
}

#[async_trait]
impl Tool for AgentWorktreeTool {
    fn toolset(&self) -> zenko_core::ToolSet {
        zenko_core::ToolSet::Subagents
    }

    fn spec(&self) -> ToolSpec {
        let action_enum: Vec<Value> = WORKTREE_ACTIONS
            .iter()
            .map(|&a| Value::String(a.to_string()))
            .collect();
        ToolSpec {
            name: TOOL_AGENT_WORKTREE.into(),
            description: "Inspect (`diff`), merge (`merge`), discard (`discard`), or garbage-collect (`prune`) isolated git worktrees owned by subagents. Always inspect `diff` before calling `merge`.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": action_enum,
                        "description": "Worktree lifecycle action."
                    },
                    "agent_id": {
                        "type": "string",
                        "description": "Target subagent ID (required for `diff`, `merge`, `discard`)."
                    },
                    "cleanup": {
                        "type": "boolean",
                        "description": "For `merge`: remove the temporary worktree & branch after a clean merge (default true)."
                    }
                },
                "required": ["action"]
            }),
            risk: RiskLevel::Moderate,
        }
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        let parsed = args
            .get("action")
            .and_then(Value::as_str)
            .and_then(WorktreeAction::parse);
        match parsed {
            Some(WorktreeAction::Diff) => ToolConcurrency::Shared,
            Some(WorktreeAction::Merge | WorktreeAction::Prune) => {
                ToolConcurrency::Keyed(ResourceLockKey::Git)
            }
            _ => {
                let id = args
                    .get("agent_id")
                    .and_then(Value::as_str)
                    .unwrap_or("default");
                ToolConcurrency::Keyed(ResourceLockKey::Agent(id.to_string()))
            }
        }
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let raw_action = args
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `action`".into()))?;
        let action = WorktreeAction::parse(raw_action).ok_or_else(|| {
            ZenkoError::Tool(format!(
                "Unknown `agent_worktree` action `{raw_action}`. Valid actions: {}.",
                WORKTREE_ACTIONS.join(", ")
            ))
        })?;

        match action {
            WorktreeAction::Diff => {
                let agent_id = args
                    .get("agent_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`agent_id` is required for `diff`".into()))?;
                match self
                    .bridge
                    .inspect_worktree_diff(&ctx.session_id, agent_id)
                    .await?
                {
                    Some(rep) => {
                        let content = format!(
                            "Worktree `{}` (branch=`{}`, dirty_baseline={}, changes={}):\n{}\n\n{}",
                            rep.agent_id,
                            rep.branch,
                            rep.dirty_baseline,
                            rep.has_changes,
                            rep.diff_stat,
                            rep.patch_preview
                        );
                        let mut out = ToolOutput::ok(content);
                        out.metadata = serde_json::to_value(&rep).ok();
                        Ok(out)
                    }
                    None => Ok(ToolOutput::err(format!(
                        "No isolated git worktree found for subagent `{agent_id}`."
                    ))),
                }
            }
            WorktreeAction::Merge => {
                let agent_id = args
                    .get("agent_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`agent_id` is required for `merge`".into()))?;
                let cleanup = args.get("cleanup").and_then(Value::as_bool).unwrap_or(true);
                let rep = self
                    .bridge
                    .merge_worktree(&ctx.session_id, agent_id, cleanup)
                    .await?;
                let mut out = ToolOutput::ok(format!(
                    "Merged worktree branch `{}` (merged={}, cleaned_up={}, files={}).",
                    rep.branch,
                    rep.merged,
                    rep.cleaned_up,
                    rep.changed_files.len()
                ));
                out.metadata = serde_json::to_value(&rep).ok();
                Ok(out)
            }
            WorktreeAction::Discard => {
                let agent_id = args
                    .get("agent_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        ZenkoError::Tool("`agent_id` is required for `discard`".into())
                    })?;
                let rep = self
                    .bridge
                    .discard_worktree(&ctx.session_id, agent_id)
                    .await?;
                let mut out = ToolOutput::ok(format!(
                    "Discarded worktree branch `{}` without merging (cleaned_up={}).",
                    rep.branch, rep.cleaned_up
                ));
                out.metadata = serde_json::to_value(&rep).ok();
                Ok(out)
            }
            WorktreeAction::Prune => {
                let rep = self.bridge.prune_orphan_worktrees().await?;
                let mut out = ToolOutput::ok(format!(
                    "Pruned {} orphaned worktree director(ies).",
                    rep.removed_count
                ));
                out.metadata = serde_json::to_value(&rep).ok();
                Ok(out)
            }
        }
    }
}
