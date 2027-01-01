use crate::agents::{
    SubagentSupervisor, extract_json_for_schema, format_output_schema_instruction,
    validate_json_schema,
};
use crate::artifacts;
use crate::checkpoint::CheckpointManager;
use crate::compaction::{
    CheckpointPlan, build_abandoned_branch_summary, build_compaction_prompt_with_focus,
    build_deterministic_checkpoint, compact_messages_to_budget_calibrated,
    effective_compaction_window, estimate_messages_tokens_calibrated, estimate_text_tokens,
    estimate_text_tokens_calibrated, estimate_tool_specs_tokens,
    estimate_tool_specs_tokens_calibrated, is_provider_context_overflow_error, message_raw_bytes,
    microcompact_messages_at_pinned_cut, microcompact_messages_calibrated,
    microcompact_messages_guarded,
    plan_checkpoint_split_calibrated,
    prepend_checkpoint_to_messages, sanitize_message_tool_pairs, slice_from_latest_checkpoint,
    tool_specs_raw_bytes, usable_input_window,
};
use crate::file_state::SessionFileTracker;
use crate::jobs::LocalJobSupervisor;
use crate::local_runtime::LocalRuntimeSupervisor;
use crate::log_store::{CategorizedLogSink, install_panic_hook, wire_debug_enabled};
use crate::orchestrator::{
    self, GuardVerdict, PhaseGateDecision, SharedClarificationHub, detect_text_doom_loop,
    escalate_on_pivot, execution_plan_from_session_tasks, format_plan_summary,
    format_session_tasks_prompt_block, is_read_only_shell_command, load_latest_active_plan,
};
use crate::orchestrator::brainstorm::ClarificationHub;
use crate::orchestrator::triage::{TriageInput, classify_turn};
use crate::policy::{
    evaluate_verify_command_safety, is_tool_allowed_in_plan_schema, run_hooks,
};
use crate::prefix_cache::SessionPrefixTracker;
use crate::scheduler::execute_tool_waves;
use crate::telemetry::{LogBuffer, current_rss_bytes};
use crate::tool_router;
use async_trait::async_trait;
use chrono::Utc;
use croner::Cron;
use futures_util::StreamExt;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock, Weak};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{Mutex as AsyncMutex, Notify, broadcast, mpsc, oneshot};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};
use zenko_core::{
    APPROVAL_RESOLVER_CANCELLED, APPROVAL_RESOLVER_STEERED, APPROVAL_RESOLVER_TIMEOUT,
    ATTACH_DEFAULT_REPLAY_EVENTS, AgentEvent, ApprovalDecision, ApprovalRecord, ApprovalStatus,
    BackgroundJobRecord, BackgroundJobStatus, BatchToolRequest, BatchToolStepOutcome,
    CHECKPOINT_LABEL_MAX_CHARS, CHECKPOINT_LIST_DEFAULT_LIMIT, COMPACTION_MAX_CHECKPOINT_TOKENS,
    COMPACTION_REASONING_MAX_CHECKPOINT_TOKENS, ChatMessage, ChatRequest, ClarificationOption, CodeMinimalismMode,
    CompactionCheckpointPayload, ConciseMode, ContextBreakdown, ContextBridge, CronJob,
    CronKind, DEFAULT_APPROVAL_TIMEOUT_SECS, DEFAULT_CONTEXT_WINDOW_FALLBACK,
    DEFAULT_EVENT_BROADCAST_CAPACITY, DEFAULT_LOG_BUFFER_CAPACITY, DEFAULT_PAIRING_TTL_MINS,
    DaemonTelemetry, DreamRunRecord, DreamStatus, EVAL_DEFAULT_CASE_LIMIT, ESCALATION_OPT_PIVOT,
    ESCALATION_OPT_STOP,
    EXTERNAL_TOOL_REAPER_INTERVAL_SECS, EventKind, EventRole, ExecutionPlan, ExportOptions,
    ExportReport, FILE_MODE_OWNER_ONLY, FileStateBridge, GOAL_LOOP_DEFAULT_INTERVAL_SECS,
    GOAL_LOOP_DEFAULT_MAX_BUDGET_USD, GOAL_LOOP_DEFAULT_MAX_ITERATIONS,
    GOAL_LOOP_DEFAULT_NOTIFY_CHANNEL, GOAL_LOOP_DEFAULT_STALL_LIMIT, GOAL_LOOP_LIST_DEFAULT_LIMIT,
    GOAL_LOOP_MAX_ITERATIONS_CAP, GOAL_LOOP_MAX_STALL_CAP, GOAL_LOOP_RUNS_DEFAULT_LIMIT,
    GoalLoopBridge, GoalLoopCreateRequest, GoalLoopPatch, GoalLoopRecord, GoalLoopRun,
    GoalLoopStatus, HUB_CATEGORIES, HUB_SUBDIR_SCRIPTS, HookEvent, HubEntry,
    IDLE_DB_COMPACT_EVERY_TICKS, IPC_FRAME_CHUNK, IPC_FRAME_DONE,
    IPC_FRAME_EVENT, IPC_FRAME_SNAPSHOT, IPC_METHOD_AGENTS_DIFF, IPC_METHOD_AGENTS_DISCARD,
    IPC_METHOD_AGENTS_GET, IPC_METHOD_AGENTS_KILL, IPC_METHOD_AGENTS_LIST, IPC_METHOD_AGENTS_MERGE,
    IPC_METHOD_AGENTS_MESSAGE, IPC_METHOD_AGENTS_PRUNE, IPC_METHOD_AGENTS_SPAWN,
    IPC_METHOD_AGENTS_WAIT, IPC_METHOD_APPROVAL_RESOLVE, IPC_METHOD_APPROVALS_LIST, IPC_METHOD_ASK,
    IPC_METHOD_AUDIT_RUN,
    IPC_METHOD_CHECKPOINTS_DIFF, IPC_METHOD_CHECKPOINTS_LIST, IPC_METHOD_CHECKPOINTS_PRUNE,
    IPC_METHOD_CHECKPOINTS_REWIND, IPC_METHOD_CLARIFICATION_RESOLVE,
    IPC_METHOD_CLARIFICATIONS_LIST, IPC_METHOD_CRON_CREATE, IPC_METHOD_CRON_DELETE,
    IPC_METHOD_CRON_LIST, IPC_METHOD_CRON_RUN_NOW, IPC_METHOD_CRON_UPDATE,
    IPC_METHOD_ECONOMY_EVOLVE, IPC_METHOD_EVAL_RUN,
    IPC_METHOD_EXPORT_SESSION, IPC_METHOD_GOAL_CREATE, IPC_METHOD_GOAL_DELETE, IPC_METHOD_GOAL_GET,
    IPC_METHOD_GOAL_RUN_NOW, IPC_METHOD_GOAL_UPDATE, IPC_METHOD_GOALS_LIST,
    IPC_METHOD_HOST_BOOKMARK_DIR, IPC_METHOD_HOST_FORGET_PATTERN, IPC_METHOD_HOST_PIN_APP,
    IPC_METHOD_HOST_REFRESH, IPC_METHOD_HOST_REMOVE_DIR, IPC_METHOD_HOST_SNAPSHOT,
    IPC_METHOD_HOOKS_STATUS, IPC_METHOD_HOOKS_UPDATE, IPC_METHOD_HUB_LIST,
    IPC_METHOD_JOBS_DELETE, IPC_METHOD_JOBS_FOLLOW, IPC_METHOD_JOBS_INPUT, IPC_METHOD_JOBS_LIST,
    IPC_METHOD_JOBS_PRUNE, IPC_METHOD_JOBS_READ, IPC_METHOD_JOBS_RESTART, IPC_METHOD_JOBS_START,
    IPC_METHOD_JOBS_STOP, IPC_METHOD_JOBS_UPDATE, IPC_METHOD_JOBS_WAIT, IPC_METHOD_LOGS_FOLLOW,
    IPC_METHOD_LOGS_QUERY, IPC_METHOD_LOGS_RECENT, IPC_METHOD_LOGS_STATS, IPC_METHOD_LSP_STATUS,
    IPC_METHOD_LSP_STOP, IPC_METHOD_MCP_SERVER_DELETE, IPC_METHOD_MCP_SERVER_SYNC,
    IPC_METHOD_MODEL_RELIABILITY,
    IPC_METHOD_CONTEXT_ALIAS_UPSERT, IPC_METHOD_CONTEXT_ALIASES, IPC_METHOD_CONTEXT_BROWSE,
    IPC_METHOD_CONTEXT_LINK, IPC_METHOD_CONTEXT_MANIFEST, IPC_METHOD_CONTEXT_OUTCOMES,
    IPC_METHOD_CONTEXT_RELATIONS, IPC_METHOD_CONTEXT_RETRIEVE, IPC_METHOD_CONTEXT_UNLINK, IPC_METHOD_MCP_SERVER_UPSERT,
    IPC_METHOD_MCP_SERVERS_LIST, IPC_METHOD_MEMORY_ADD, IPC_METHOD_MEMORY_CONSOLIDATE,
    IPC_METHOD_MEMORY_DELETE, IPC_METHOD_MEMORY_DREAM, IPC_METHOD_MEMORY_HISTORY,
    IPC_METHOD_MEMORY_ROLLBACK, IPC_METHOD_MEMORY_SEARCH, IPC_METHOD_MEMORY_UPDATE,
    IPC_METHOD_ORCHESTRATOR_TRIAGE, IPC_METHOD_PACK_EXPORT, IPC_METHOD_PACK_IMPORT,
    IPC_METHOD_PACK_INSTALL, IPC_METHOD_PACK_RECOMMEND,
    IPC_METHOD_PAIR, IPC_METHOD_SESSION_APPROVE_PLAN,
    IPC_METHOD_SESSION_ATTACH, IPC_METHOD_SESSION_BACKGROUND, IPC_METHOD_SESSION_CLEAR,
    IPC_METHOD_SESSION_CONTEXT, IPC_METHOD_SESSION_DELETE, IPC_METHOD_SESSION_GET,
    IPC_METHOD_SESSION_QUEUE_CANCEL, IPC_METHOD_SESSION_QUEUE_LIST, IPC_METHOD_SESSION_STEER,
    IPC_METHOD_SESSIONS_LIST, IPC_METHOD_SESSIONS_SEARCH, IPC_METHOD_SKILL_APPROVE,
    IPC_METHOD_SKILL_GET, IPC_METHOD_SKILL_HEALTH, IPC_METHOD_SKILL_HISTORY,
    IPC_METHOD_SKILL_MANAGE, IPC_METHOD_SKILL_PATCH_APPLY, IPC_METHOD_SKILL_PATCH_DISMISS,
    IPC_METHOD_SKILL_ROLLBACK, IPC_METHOD_SKILLS_LIST, IPC_METHOD_STATUS, IPC_METHOD_STOP,
    IPC_METHOD_TASKS_DAG_CREATE, IPC_METHOD_TASKS_DAG_DELETE, IPC_METHOD_TASKS_DAG_LIST,
    IPC_METHOD_TASKS_DAG_UPDATE, IPC_METHOD_TRIGGERS_LIST, IPC_METHOD_WORKFLOW_APPROVE,
    IPC_METHOD_WORKFLOW_DELETE, IPC_METHOD_WORKFLOW_GET, IPC_METHOD_WORKFLOW_RUN,
    IPC_METHOD_WORKFLOW_RUNS, IPC_METHOD_WORKFLOW_SAVE, IPC_METHOD_WORKFLOWS_LIST,
    JOB_DEFAULT_LIST_LIMIT,
    JOB_DEFAULT_READ_BYTES, JOB_DEFAULT_WAIT_SECS, JOB_MAX_WAIT_SECS,
    JOB_NOTICE_CMD_PREVIEW_CHARS, JOB_WAKE_COALESCE_MS, JobSupervisor, LEAKED_TOOL_MARKUP_MARKERS,
    LOG_CATEGORIES, LlmDelta,
    LlmProvider, LogFilter, LspConfig, MAX_PARALLEL_TOOLS, MEMORY_SCOPE_GLOBAL,
    MODEL_BOOSTER_ESCALATE_STRIKE_THRESHOLD, MODEL_CACHE_TTL_SECS, MODEL_KV_COMPACT_REGISTRY_KEY,
    MODEL_KV_LEGACY_COMPACT_THRESHOLD_BYTES, MODEL_KV_PROVIDER_PREFIX, MODEL_KV_REGISTRY_KEY,
    MODEL_RELIABILITY_DEFAULT_LIMIT, MUTATING_FILE_TOOLS, McpServerConfig, McpServerStatus,
    ModelInfo, ModelReliabilityRecord, ModelRoutingRole, ModelTurnObservation, NOTE_KIND_BRAINSTORM_SPEC,
    NOTE_KIND_CLARIFICATION_DECISION, NOTE_KIND_CONCISE_MODE, NOTE_KIND_DEFERRED_TOOLS,
    NOTE_KIND_EXECUTION_PLAN, NOTE_KIND_FRICTION_SIGNAL, NOTE_KIND_MINIMALISM_MODE,
    NOTE_KIND_ORCHESTRATE_CONTROL, NOTE_KIND_PLAN_APPROVED, NOTE_KIND_REWIND_SUMMARY,
    NOTE_KIND_SKILL_CRUD, ORCH_MAX_TRUNCATION_RETRIES,
    ORCH_MONITORING_TOOLS, ORCH_REASONING_MAX_OUTPUT_CAP, ORCH_REASONING_MIN_MAX_TOKENS,
    ORCH_STAGE_ADAPTIVE_LOOP, ORCH_STAGE_BUDGET_GUARD, ORCH_STAGE_CHECKPOINT,
    ORCH_STAGE_CIRCUIT_BREAKER,
    ORCH_STAGE_COMPACTION, ORCH_STAGE_CONCISE, ORCH_STAGE_ECONOMY, ORCH_STAGE_ESCALATED,
    ORCH_STAGE_GEAR_SHIFT, ORCH_STAGE_INTENT_GATE, ORCH_STAGE_MICROCOMPACT, ORCH_STAGE_MINIMALISM,
    ORCH_STAGE_MODEL_BOOSTER,
    ORCH_STAGE_PACING, ORCH_STAGE_PHASE_GATE, ORCH_STAGE_PLAN_MODE, ORCH_STAGE_POSTURE,
    ORCH_STAGE_SYNTHESIS, ORCH_STAGE_TODO_SYNC, ORCH_STAGE_TOOL_ACTIVATED, ORCH_STAGE_TRIAGED,
    ORCH_STAGE_TRUNCATION_RECOVERY, ORCH_STAGE_VERIFICATION_GATE, OrchestrateControlReceipt,
    OrchestrateControlRequest, OrchestratorBridge, PeerRole, PermissionMode, QueuedPrompt,
    ReasoningEffort, Result, RewindMode, RewindRequest, SESSION_MAX_JOB_NOTICES, SHELL_BIN_UNIX,
    STEERING_PREVIEW_CHARS, SUBAGENT_CUSTOM_DIRECTIVE_MAX_CHARS, SUBAGENT_DEFAULT_WAIT_SECS,
    SUBAGENT_LIST_DEFAULT_LIMIT, SUBAGENT_MAX_WAIT_SECS, SUBAGENT_SCHEMA_MAX_RETRIES, SecretVault,
    SendMode, Session, SessionDispatchState, SessionEvent, SessionSearchFilter, SessionStatus,
    SessionTask, AutoDispatchDecision, resolve_auto_send_mode,
    SessionTaskPatch, SessionTaskStatus, SkillAuthor, SkillManageAction, SkillStatus, SkillsConfig,
    SubagentBridge, SubagentRecord, SubagentSpawnRequest, SubagentWorkspaceMode,
    TOOL_AGENT_WORKTREE, TOOL_ASK_CLARIFICATION, TOOL_ASK_USER, TOOL_BATCH_TOOLS,
    TOOL_CODE_MINIMALISM, TOOL_GIT,
    TOOL_INVOKE_TOOL, TOOL_LSP, TOOL_MEMORY, TOOL_ORCHESTRATE_CONTROL, TOOL_PLAN_UPDATE,
    TOOL_RECORD_BRAINSTORM, TOOL_SESSION_TASK, TOOL_SHELL_EXEC, TOOL_DELEGATE_CODEX,
    TOOL_DELEGATE_GEMINI, TOOL_SPAWN_AGENT,
    TOOL_TOKEN_ECONOMY, TOOL_TOOL_SEARCH, TaskKind, ToolAvailabilityContext, ToolBatchBridge,
    ToolCall, ToolConcurrency, ToolContext, ToolOutput, ToolSet, ToolSetSummary, ToolSpec,
    TriageReport, TriggerRateLimiter, TriggerStatusEntry, TurnPosture, UsageStats, WebSearchConfig,
    DebtScanReport, DiffAuditReport, ECONOMY_FAST_JUDGE_MAX_TOKENS,
    ECONOMY_SHELL_OUTPUT_PREVIEW_CHARS, EconomyBridge, EconomyLedgerKind, RepoAuditReport,
    RepoMicroSkill, TokenEconomyReport, WorktreeAction, WorktreeDiffReport, WorktreePruneReport,
    ZenkoConfig, ZenkoError, compact_preview, find_concise_mode, find_minimalism_mode,
    find_provider, find_subagent_role, is_git_tool_args_mutating, is_lsp_tool_args_mutating,
    is_memory_mutating_action, new_goal_loop_id, new_id, new_session_task_id,
    render_concise_prompt_block, render_economy_prompt_block, render_minimalism_prompt_block,
    render_repo_micro_skills_block,
};
use zenko_memory::{
    SnapshotManager, SqliteStore, WorkspaceSnapshot, parse_since_window,
    project_scope_for_workspace, resolve_git_root,
};
use zenko_providers::{CompactModelRegistry, UnifiedLlmProvider};
use zenko_tools::{
    ToolRegistry,
    lsp::LspPoolManager,
    mcp_client::McpClientManager,
    pty::PtySessionManager,
};

#[derive(Debug, Clone, Default)]
pub struct TurnOptions {
    pub parent_event_override: Option<Option<String>>,
    pub workspace_override: Option<PathBuf>,
    pub model_override: Option<String>,
    pub permission_override: Option<PermissionMode>,
    /// When true, tools requiring HITL approval fail fast with a clear policy message
    /// instead of blocking up to 300s (used for standalone CLI and unattended headless runs).
    pub headless_no_wait: bool,
    /// Non-destructive concurrency behavior when a turn is already active on the same session:
    /// `Queue` waits cleanly, `Steer` injects guidance mid-flight, `Interrupt` cancels & replaces.
    pub send_mode: SendMode,
    /// Optional Phase 5 subagent role ID enforcing declarative tool allowlists & prompt addendum.
    pub role_id: Option<String>,
    /// Optional per-turn tool iteration cap override (used by subagent roles).
    pub max_iterations_override: Option<usize>,
    /// Optional JSON Schema enforcing structured JSON return payload from subagents.
    pub output_schema: Option<Value>,
    /// Optional parent/supervisor cancellation token linked via `child_token()`.
    pub external_cancel: Option<CancellationToken>,
    /// Optional per-turn/subagent USD spend ceiling enforced alongside `daily_spend_limit_usd`.
    pub max_cost_usd_override: Option<f64>,
    /// Optional LLM-authored specialist directive appended to subagent system instructions.
    pub custom_directive: Option<String>,
    /// Optional explicit read-only clamp for dynamic specialist subagents.
    pub custom_read_only: Option<bool>,
    /// Optional narrowed tool allowlist intersected with role & permission policy.
    pub custom_tool_subset: Vec<String>,
    /// Optional monotonic argument-level path & domain resource scope intersected with parent scope.
    pub resource_scope: zenko_core::ResourceScope,
    /// Optional user-attached images, documents, and workspace paths for this turn.
    pub attachments: Vec<zenko_core::UserAttachment>,
    /// Optional explicit local tool-calling wire profile override (`auto`, `native`,
    /// `compact_native`, `compact_tscg_gbnf`) used for settings or A/B eval benchmarking.
    pub local_profile_override: Option<zenko_core::LocalToolProfile>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PendingControlShift {
    pub posture: Option<TurnPosture>,
    pub cognitive_tier: Option<ModelRoutingRole>,
    pub reasoning_effort: Option<ReasoningEffort>,
    pub concise_mode: Option<ConciseMode>,
    pub minimalism_mode: Option<CodeMinimalismMode>,
    pub zmode: Option<zenko_core::ZMode>,
    pub compact_context: bool,
    pub compact_focus: Option<String>,
    pub rationale: Option<String>,
}

#[derive(Debug, Clone)]
enum WakeupNotice {
    ShellJob(String),
    Subagent { agent_id: String, summary: String },
}

impl WakeupNotice {
    fn as_text(&self) -> &str {
        match self {
            Self::ShellJob(s) => s.as_str(),
            Self::Subagent { summary, .. } => summary.as_str(),
        }
    }
}

/// Single-source-of-truth session tool visibility & invocation scope shared across
/// schema generation, `<deferred_tools>` catalogs, `tool_search`, unknown-tool fuzzy hints,
/// and `batch_tools` inner execution (zero duplicated role/Plan policy logic).
#[derive(Debug, Clone)]
pub(crate) struct SessionToolScope {
    pub role_id: Option<String>,
    pub active_model: Option<String>,
    pub permission: PermissionMode,
    pub custom_read_only: bool,
    /// KV-cache-safe Plan Mode ("mask, don't remove"): when true on a root interactive session
    /// with `freeze_tool_schemas`, keep `tools[]` byte-identical across `Plan` <-> `Autonomous`
    /// transitions while enforcing strict read-only policy in `ExecPolicy` + `<plan_mode>` reminder.
    pub freeze_plan_schemas: bool,
    pub custom_tool_subset: HashSet<String>,
    /// Explicit capability-lattice bottom (`⊥`, `none:none`): when true, ALL tools are denied.
    /// Guarantees disjoint parent→child subset intersections NEVER widen to an empty-set wildcard.
    pub scope_denied_all: bool,
    /// Monotonic argument-level path-prefix & domain resource capability scope.
    pub resource_scope: zenko_core::ResourceScope,
    pub demoted_tools: BTreeSet<String>,
    pub availability: ToolAvailabilityContext,
}

/// Result of computing the monotonic capability meet `P ⊓ R` when spawning a child subagent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ChildScopeMeet {
    pub permission: PermissionMode,
    pub read_only: bool,
    pub tool_subset: Vec<String>,
    pub denied_all: bool,
    pub resource_scope: zenko_core::ResourceScope,
}

impl SessionToolScope {
    #[inline]
    pub(crate) fn is_denied_all(&self) -> bool {
        self.scope_denied_all
            || self
                .custom_tool_subset
                .contains(zenko_core::TOOL_SCOPE_BOTTOM_SENTINEL)
    }

    /// Monotonic capability meet (`P ⊓ R`) inspired by `tool-lattice`'s `MiniScope`:
    /// 1. Child can NEVER escape a parent's read-only constraint or permission ceiling.
    /// 2. If parent has a scoped `custom_tool_subset`, child cannot widen to unrestricted `[]`.
    /// 3. If `parent ∩ requested = ∅`, clamps to explicit bottom sentinel (`none:none`)
    ///    so disjoint subsets NEVER silently fall back to empty-set wildcard access!
    /// 4. Intersects path-prefix & domain resource scopes via `ResourceScope::meet`.
    pub(crate) fn meet_child_request(
        parent: &SessionToolScope,
        role_desc: Option<&zenko_core::SubagentRoleDescriptor>,
        requested_read_only: Option<bool>,
        requested_subset: &[String],
        requested_resource_scope: &zenko_core::ResourceScope,
    ) -> ChildScopeMeet {
        let resource_scope =
            zenko_core::ResourceScope::meet(&parent.resource_scope, requested_resource_scope);
        let parent_role_ro = parent
            .role_id
            .as_deref()
            .and_then(find_subagent_role)
            .is_some_and(|r| r.read_only);
        let parent_ro =
            parent.custom_read_only || parent_role_ro || parent.permission == PermissionMode::Plan;
        let effective_read_only = parent_ro
            || role_desc.is_some_and(|r| r.read_only)
            || requested_read_only.unwrap_or(false);
        let role_perm = match effective_read_only {
            true => PermissionMode::Plan,
            false => parent.permission,
        };
        let permission = PermissionMode::strictest(parent.permission, role_perm);

        let req_set: BTreeSet<String> = requested_subset
            .iter()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(|s| match s == zenko_core::TOOL_SCOPE_BOTTOM_SENTINEL {
                true => s.to_string(),
                false => zenko_core::resolve_tool_name_alias(s).to_string(),
            })
            .collect();

        if parent.is_denied_all() || req_set.contains(zenko_core::TOOL_SCOPE_BOTTOM_SENTINEL) {
            return ChildScopeMeet {
                permission,
                read_only: effective_read_only,
                tool_subset: vec![zenko_core::TOOL_SCOPE_BOTTOM_SENTINEL.to_string()],
                denied_all: true,
                resource_scope,
            };
        }

        let parent_set: BTreeSet<String> = parent
            .custom_tool_subset
            .iter()
            .map(|s| zenko_core::resolve_tool_name_alias(s.trim()).to_string())
            .filter(|s| !s.is_empty())
            .collect();

        match (parent_set.is_empty(), req_set.is_empty()) {
            (true, true) => ChildScopeMeet {
                permission,
                read_only: effective_read_only,
                tool_subset: Vec::new(),
                denied_all: false,
                resource_scope,
            },
            (true, false) => ChildScopeMeet {
                permission,
                read_only: effective_read_only,
                tool_subset: req_set.into_iter().collect(),
                denied_all: false,
                resource_scope,
            },
            (false, true) => ChildScopeMeet {
                permission,
                read_only: effective_read_only,
                tool_subset: parent_set.into_iter().collect(),
                denied_all: false,
                resource_scope,
            },
            (false, false) => {
                let intersection: Vec<String> =
                    parent_set.intersection(&req_set).cloned().collect();
                match intersection.is_empty() {
                    true => ChildScopeMeet {
                        permission,
                        read_only: effective_read_only,
                        tool_subset: vec![zenko_core::TOOL_SCOPE_BOTTOM_SENTINEL.to_string()],
                        denied_all: true,
                        resource_scope,
                    },
                    false => ChildScopeMeet {
                        permission,
                        read_only: effective_read_only,
                        tool_subset: intersection,
                        denied_all: false,
                        resource_scope,
                    },
                }
            }
        }
    }

    pub(crate) fn permits_spec(&self, spec: &ToolSpec) -> bool {
        if self.is_denied_all() {
            return false;
        }
        if let Some(role_desc) = self.role_id.as_deref().and_then(find_subagent_role)
            && !role_desc.permits_tool(&spec.name)
        {
            return false;
        }
        let filter_plan_schema = (self.permission == PermissionMode::Plan
            && !self.freeze_plan_schemas)
            || self.custom_read_only;
        if filter_plan_schema && !is_tool_allowed_in_plan_schema(spec) {
            return false;
        }
        if !self.custom_tool_subset.is_empty() && !self.custom_tool_subset.contains(&spec.name) {
            return false;
        }
        true
    }

    pub(crate) fn permits_invocation(
        &self,
        tool_name: &str,
        args: &Value,
    ) -> std::result::Result<(), String> {
        if self.is_denied_all() {
            return Err(format!(
                "Tool `{tool_name}` denied: session capability scope is empty (`{}`).",
                zenko_core::TOOL_SCOPE_BOTTOM_SENTINEL
            ));
        }
        if !self.custom_tool_subset.is_empty() && !self.custom_tool_subset.contains(tool_name) {
            return Err(format!(
                "Tool `{tool_name}` is outside this session's scoped `tool_subset`."
            ));
        }
        self.resource_scope.permits_tool_args(tool_name, args)?;
        let is_mutating_for_ro = matches!(
            orchestrator::classify_tool_category(tool_name, args),
            orchestrator::ToolCategory::Mutation
        ) || zenko_core::is_tool_call_mutating_for_read_only(
            tool_name, args,
        );
        match (
            self.role_id.as_deref().and_then(find_subagent_role),
            self.custom_read_only,
        ) {
            (Some(role_desc), _) => {
                let mutating_mem = tool_name == TOOL_MEMORY
                    && zenko_core::is_scoped_tool_call_mutating(TOOL_MEMORY, args);
                let blocked_by_ro = (role_desc.read_only || self.custom_read_only) && is_mutating_for_ro;
                match !role_desc.permits_tool(tool_name) || mutating_mem || blocked_by_ro {
                    true => Err(format!(
                        "Subagent role `{}` policy denied tool `{}`.",
                        role_desc.id, tool_name
                    )),
                    false => Ok(()),
                }
            }
            (None, true) => match is_mutating_for_ro {
                true => Err(format!(
                    "Read-only session scope denied mutating tool `{tool_name}`."
                )),
                false => Ok(()),
            },
            (None, false) => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct ReadLessSessionStats {
    calls: usize,
    bytes_saved: u64,
    tokens_saved: usize,
}

fn sum_persisted_read_less_stats(branch: &[SessionEvent]) -> (usize, u64, usize) {
    let mut calls = 0usize;
    let mut bytes_saved = 0u64;
    let mut tokens_saved = 0usize;
    for ev in branch {
        if ev.role != EventRole::Tool || ev.kind != EventKind::ToolResult {
            continue;
        }
        if let Some(rl) = ev.content_json.get("read_less").and_then(Value::as_object) {
            calls = calls.saturating_add(1);
            bytes_saved = bytes_saved.saturating_add(
                rl.get("bytes_saved").and_then(Value::as_u64).unwrap_or(0),
            );
            tokens_saved = tokens_saved.saturating_add(
                rl.get("tokens_saved")
                    .and_then(Value::as_u64)
                    .unwrap_or(0) as usize,
            );
        }
    }
    (calls, bytes_saved, tokens_saved)
}

#[derive(Default)]
pub(crate) struct SessionControl {
    steer_queue: Mutex<VecDeque<String>>,
    job_notices: Mutex<VecDeque<WakeupNotice>>,
    active_tools: Mutex<HashMap<String, usize>>,
    pending_control: Mutex<Option<PendingControlShift>>,
    explicit_model_locked: AtomicBool,
    active_scope: Mutex<Option<SessionToolScope>>,
    concise_mode_override: Mutex<Option<ConciseMode>>,
    minimalism_mode_override: Mutex<Option<CodeMinimalismMode>>,
    zmode_override: Mutex<Option<zenko_core::ZMode>>,
    read_less_stats: Mutex<ReadLessSessionStats>,
    output_dedup: Mutex<crate::read_less::SessionOutputDedup>,
    loaded_scoped_rules: Mutex<BTreeSet<String>>,
    /// Session-scoped skills already loaded via `skill_view` since session boot or last
    /// Stage-B compaction checkpoint (enforces cross-turn Loaded-Skill Idempotence).
    loaded_skills: Mutex<BTreeSet<String>>,
    /// Session-scoped symbolic `WorldState` predicates for Horn-clause precondition chaining
    /// and dynamic Ready-Frontier gating (`F*(S*, W)`).
    world_state: Mutex<zenko_core::WorldState>,
    /// Per-session cross-turn `zenko://` recall deduplication window (`dedup_turns`),
    /// reset cleanly alongside `loaded_skills` on Stage-B compaction.
    context_dedup: Mutex<zenko_memory::SessionContextDedupWindow>,
    recall_turn_counter: AtomicUsize,
    last_microcompact_cut: AtomicUsize,
    last_search_query: Mutex<Option<(String, Vec<String>)>>,
    last_succeeded_tool: Mutex<Option<String>>,
    tainted_by_untrusted_output: AtomicBool,
    confidentiality_tier: AtomicU8,
    quarantined_outputs: AtomicU64,
    ifc_approved_tools: Mutex<HashSet<String>>,
    /// Fine-grained per-value opaque IFC handle registry (`$ref_N`, `$child_<role>_<N>`).
    ifc_handles: Mutex<zenko_core::SessionIfcHandles>,
    /// Session-persisted `<system_reminder>` blocks anchored by event ID so multi-turn prompt
    /// histories remain byte-identical across consecutive user turns (zero `HistoryDiverged` drift).
    anchored_reminders: Mutex<HashMap<String, Vec<String>>>,
    /// Turn-bounded saturating context pin leases (`PinWithLease`) shielding files/invariants from eviction.
    pin_leases: Mutex<zenko_core::ContextPinRegistry>,
    /// Active explicit model override (`provider::model` or model ID) currently executing on this session,
    /// inherited by spawned subagents, workflow `agent_loop` stages, and created goal loops.
    active_turn_model: Mutex<Option<String>>,
    session_turn_counter: AtomicU64,
}

/// RAII guard binding the active explicit turn model override while a turn executes.
pub(crate) struct ActiveSessionModelGuard {
    ctrl: Arc<SessionControl>,
    prev: Option<String>,
}

impl ActiveSessionModelGuard {
    pub(crate) fn enter(ctrl: Arc<SessionControl>, model: Option<String>) -> Self {
        let prev = ctrl
            .active_turn_model
            .lock()
            .ok()
            .and_then(|mut slot| std::mem::replace(&mut *slot, model));
        Self { ctrl, prev }
    }
}

impl Drop for ActiveSessionModelGuard {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.ctrl.active_turn_model.lock() {
            *slot = self.prev.take();
        }
    }
}

/// RAII guard binding the live `SessionToolScope` while a turn executes (restores previous scope on drop).
pub(crate) struct ActiveSessionScopeGuard {
    ctrl: Arc<SessionControl>,
    prev: Option<SessionToolScope>,
}

impl ActiveSessionScopeGuard {
    pub(crate) fn enter(ctrl: Arc<SessionControl>, scope: SessionToolScope) -> Self {
        let prev = ctrl
            .active_scope
            .lock()
            .ok()
            .and_then(|mut slot| slot.replace(scope));
        Self { ctrl, prev }
    }
}

impl Drop for ActiveSessionScopeGuard {
    fn drop(&mut self) {
        if let Ok(mut slot) = self.ctrl.active_scope.lock() {
            *slot = self.prev.take();
        }
    }
}

/// RAII multiset counter tracking in-flight tool names on a session (cleanup guaranteed on cancel/error).
pub(crate) struct ActiveToolGuard {
    ctrl: Arc<SessionControl>,
    tool_name: String,
}

impl ActiveToolGuard {
    pub(crate) fn enter(ctrl: Arc<SessionControl>, tool_name: String) -> Self {
        if let Ok(mut map) = ctrl.active_tools.lock() {
            *map.entry(tool_name.clone()).or_insert(0) += 1;
        }
        Self { ctrl, tool_name }
    }
}

impl Drop for ActiveToolGuard {
    fn drop(&mut self) {
        if let Ok(mut map) = self.ctrl.active_tools.lock()
            && let Some(count) = map.get_mut(&self.tool_name) {
                match *count <= 1 {
                    true => {
                        map.remove(&self.tool_name);
                    }
                    false => *count -= 1,
                }
            }
    }
}

pub(crate) struct ExecutedToolCall {
    pub(crate) tool_call_id: String,
    pub(crate) tool_name: String,
    pub(crate) arguments: Value,
    pub(crate) output: ToolOutput,
    pub(crate) duration_ms: u64,
    pub(crate) was_coerced: bool,
    pub(crate) via_invoke_proxy: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TurnResult {
    pub session_id: String,
    pub reply: String,
    pub model: String,
    pub usage: UsageStats,
    pub tool_calls_count: usize,
    #[serde(default)]
    pub hit_max_iterations: bool,
    #[serde(default)]
    pub tool_errors: u32,
    #[serde(default)]
    pub touched_files: Vec<String>,
}

/// Leak-free `Weak<AgentRuntime>` bridge connecting `tool_search` & `context_inspect`
/// in `zenko-tools` to live session context & deferred tool state without reference cycles.
mod bridges;
mod ipc;
mod loops;
pub(crate) mod turn;
#[cfg(test)]
mod tests;
use bridges::*;

#[derive(Debug, Clone, PartialEq, Eq)]
struct KnowledgeGraphCacheKey {
    workspace_dir: PathBuf,
    db_epoch: u64,
    fs_fingerprint: u64,
    domains: Option<std::collections::BTreeSet<zenko_core::KnowledgeNodeDomain>>,
    include_inferred: bool,
    include_orphans: bool,
    include_code: bool,
    max_nodes: usize,
}

#[derive(Clone)]
struct CachedKnowledgeGraph {
    key: KnowledgeGraphCacheKey,
    snapshot: Arc<zenko_core::KnowledgeGraphSnapshot>,
    report_md: Arc<String>,
    csr: Arc<zenko_memory::CsrKnowledgeGraph>,
    search_index: Arc<std::sync::OnceLock<zenko_memory::KnowledgeGraphSearchIndex>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SkillHealthCacheKey {
    workspace_dir: PathBuf,
    skill_fs_fingerprint: u64,
    skill_db_fingerprint: u64,
    quality_min_score: u8,
    auto_split_threshold: usize,
    allow_workspace_overrides: bool,
    workspace_policy: zenko_core::WorkspaceSkillPolicy,
}

#[derive(Clone)]
struct CachedSkillHealth {
    key: SkillHealthCacheKey,
    report: Arc<zenko_core::SkillHealthReport>,
}

fn compute_skill_fs_fingerprint(data_dir: &Path, workspace_dir: &Path) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |v: u64| {
        h ^= v;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    let dirs = [
        data_dir.join("skills"),
        workspace_dir.join(".zenko").join("skills"),
        workspace_dir.join(".git"),
    ];
    for dir in dirs {
        if let Ok(meta) = std::fs::metadata(&dir) {
            mix(1);
            if let Ok(mt) = meta.modified()
                && let Ok(dur) = mt.duration_since(std::time::UNIX_EPOCH)
            {
                mix(dur.as_secs());
                mix(u64::from(dur.subsec_nanos()));
            }
            if let Ok(rd) = std::fs::read_dir(&dir) {
                let mut count = 0u64;
                for entry in rd.flatten().take(128) {
                    count = count.saturating_add(1);
                    if let Ok(em) = entry.metadata() {
                        mix(em.len());
                        if let Ok(emt) = em.modified()
                            && let Ok(ed) = emt.duration_since(std::time::UNIX_EPOCH)
                        {
                            mix(ed.as_secs());
                        }
                    }
                }
                mix(count);
            }
        } else {
            mix(0);
        }
    }
    h
}

/// Fast deterministic filesystem metadata fingerprint (entry counts + mtimes) over disk-backed
/// graph roots so external edits to skills, workflows, Brain, Hub Wiki, or OKF invalidate the
/// in-memory Knowledge Graph cache automatically in < 0.2ms.
fn compute_kg_fs_fingerprint(data_dir: &Path, workspace_dir: &Path, hub_dir: &Path) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |v: u64| {
        h ^= v;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    };
    let dirs = [
        data_dir.join("skills"),
        data_dir.join("workflows"),
        workspace_dir.join(".zenko").join("skills"),
        workspace_dir.join(".zenko").join("workflows"),
        workspace_dir.join(".zenko").join("brain"),
        workspace_dir.join(".zenko").join("knowledge"),
        hub_dir.join("wiki"),
    ];
    for dir in dirs {
        if let Ok(meta) = std::fs::metadata(&dir) {
            mix(1);
            if let Ok(mt) = meta.modified()
                && let Ok(dur) = mt.duration_since(std::time::UNIX_EPOCH)
            {
                mix(dur.as_secs());
                mix(u64::from(dur.subsec_nanos()));
            }
            if let Ok(rd) = std::fs::read_dir(&dir) {
                let mut count = 0u64;
                for entry in rd.flatten().take(128) {
                    count = count.saturating_add(1);
                    if let Ok(em) = entry.metadata() {
                        mix(em.len());
                        if let Ok(emt) = em.modified()
                            && let Ok(ed) = emt.duration_since(std::time::UNIX_EPOCH)
                        {
                            mix(ed.as_secs());
                        }
                    }
                }
                mix(count);
            }
        } else {
            mix(0);
        }
    }
    h
}

pub struct AgentRuntime {
    config_path: PathBuf,
    config: RwLock<ZenkoConfig>,
    pub store: SqliteStore,
    pub snapshots: Arc<SnapshotManager>,
    pub vault: Arc<SecretVault>,
    pub provider: UnifiedLlmProvider,
    pub tools: Arc<ToolRegistry>,
    pub http: Client,
    pub events: broadcast::Sender<AgentEvent>,
    pub logs: LogBuffer,
    pub log_sink: Arc<CategorizedLogSink>,
    pub security_audit: Arc<zenko_core::SecurityAuditLog>,
    pub jobs: Arc<LocalJobSupervisor>,
    pub local_runtimes: Arc<LocalRuntimeSupervisor>,
    pub subagents: Arc<SubagentSupervisor>,
    pub checkpoints: Arc<CheckpointManager>,
    pub clarifications: SharedClarificationHub,
    web_search_cfg: Arc<RwLock<WebSearchConfig>>,
    research_vault_cfg: Arc<RwLock<zenko_core::ResearchVaultConfig>>,
    browser_cfg: Arc<RwLock<zenko_core::BrowserConfig>>,
    lsp_cfg: Arc<RwLock<LspConfig>>,
    mcp_servers_cfg: Arc<RwLock<Vec<McpServerConfig>>>,
    skills_cfg: Arc<RwLock<SkillsConfig>>,
    pub browser: Arc<zenko_browser::BrowserManager>,
    pub lsp: Arc<LspPoolManager>,
    pub mcp_clients: Arc<McpClientManager>,
    pub utcp_clients: Arc<zenko_tools::UtcpClientManager>,
    pub otlp: Arc<zenko_core::OtlpTraceCollector>,
    otlp_flushing: Arc<AtomicBool>,
    pub file_state: Arc<SessionFileTracker>,
    pub prefix_cache: Arc<SessionPrefixTracker>,
    pub tool_health: Arc<zenko_tools::ToolHealthTracker>,
    pub read_cache: Arc<zenko_tools::WriteEpochReadCache>,
    pub jargon_aligner: Arc<zenko_tools::JargonAligner>,
    pub glossary: Arc<Mutex<zenko_memory::GlossaryGraph>>,
    pub tool_graph: Arc<zenko_tools::ToolTransitionGraph>,
    pub pty: Arc<PtySessionManager>,
    os_sandbox: Arc<AtomicBool>,
    pub trigger_limiter: Arc<TriggerRateLimiter>,
    started_at: Instant,
    turn_seq: AtomicU64,
    last_workspace_mutation_ms: AtomicU64,
    session_locks: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
    goal_locks: Mutex<HashMap<String, Arc<AsyncMutex<()>>>>,
    session_controls: Arc<Mutex<HashMap<String, Arc<SessionControl>>>>,
    active_cancels: Mutex<HashMap<String, (u64, CancellationToken)>>,
    demote_signals: Mutex<HashMap<String, (u64, Arc<Notify>)>>,
    pending_approvals: Mutex<HashMap<String, (String, oneshot::Sender<ApprovalDecision>)>>,
    always_allowed: RwLock<HashSet<String>>,
    activated_deferred: Mutex<HashMap<String, BTreeSet<String>>>,
    /// Hermes + Oh My Pi KV-cache lock: freezes each session's initial prompt snapshot so
    /// mid-session memory edits never bust Tier-1/Tier-2 prompt caches.
    frozen_snapshots: Mutex<HashMap<String, (PathBuf, Arc<WorkspaceSnapshot>)>>,
    /// LMCache / CacheBlend prefix lock: freezes each session's initial micro-skill set so
    /// mid-session micro-skill promotions route to Tier-3 tail without busting Tier-1 KV cache.
    frozen_micro_skills: Mutex<HashMap<String, Vec<zenko_core::RepoMicroSkill>>>,
    /// Per-session KV-cache lock for Goldilocks knapsack + Token Economy tool demotions so
    /// turn-end telemetry updates never mutate Chunk 0 (`<deferred_tools>`) or Chunk 1 (`tools[]`)
    /// mid-session when `freeze_tool_schemas` is enabled.
    frozen_tool_demotions: Mutex<HashMap<String, BTreeSet<String>>>,
    /// Tier-3 volatile delta notices surfaced cleanly when memory changes mid-session.
    memory_deltas: Mutex<HashMap<String, Vec<String>>>,
    /// Incremental epoch + filesystem-fingerprint Knowledge Graph + ZCSR cache (avoids full
    /// graph/Louvain/TurboQuant rebuilds across `/api/graph`, `explain`, `path`, and `query`).
    kg_cache: Mutex<Option<CachedKnowledgeGraph>>,
    /// Incremental skill-filesystem + skill-DB fingerprint cache eliminating redundant `O(N^2)`
    /// overlap/lint/security scans on `/api/memory?q=` and `/api/skills/health`.
    skill_health_cache: Mutex<Option<CachedSkillHealth>>,
    cron_notify: Arc<Notify>,
    pub dream_notify: Arc<Notify>,
    pub goal_notify: Arc<Notify>,
    pub watcher_notify: Arc<Notify>,
    wake_tx: mpsc::UnboundedSender<String>,
    wake_rx: Mutex<Option<mpsc::UnboundedReceiver<String>>>,
    telegram_connected: AtomicBool,
    cached_models: Mutex<Option<(Instant, Vec<ModelInfo>)>>,
}

impl AgentRuntime {
    pub fn build(config_path: PathBuf, config: ZenkoConfig) -> Result<(Arc<Self>, LogBuffer)> {
        let data_dir = config.resolved_data_dir();
        let workspace_dir = config.resolved_workspace_dir();
        let hub_dir = config.ensure_hub_layout()?;
        std::fs::create_dir_all(&data_dir)?;

        let store = SqliteStore::open(config.db_path())?;
        let recovered = store.recover_interrupted_sessions()?;
        if recovered > 0 {
            info!(recovered, "recovered interrupted sessions after restart");
        }
        let recovered_jobs = store.recover_interrupted_jobs().unwrap_or(0);
        if recovered_jobs > 0 {
            info!(recovered_jobs, "marked stale background jobs as interrupted");
        }
        let recovered_agents = store.recover_interrupted_subagents().unwrap_or(0);
        if recovered_agents > 0 {
            info!(recovered_agents, "marked stale subagents as killed after restart");
        }

        let snapshots = Arc::new(
            SnapshotManager::new(&data_dir, &workspace_dir).with_hub_dir(&hub_dir),
        );
        snapshots.ensure_defaults()?;

        let vault = Arc::new(SecretVault::open(config.vault_path(), config.vault_key_path()));

        let http = Client::builder()
            .pool_max_idle_per_host(4)
            .pool_idle_timeout(Duration::from_secs(zenko_core::PROVIDER_HTTP_POOL_IDLE_TIMEOUT_SECS))
            .tcp_keepalive(Duration::from_secs(zenko_core::PROVIDER_HTTP_TCP_KEEPALIVE_SECS))
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| ZenkoError::Config(format!("failed to build http client: {e}")))?;

        let provider_desc = find_provider(&config.provider.kind);
        let api_key = vault.get(provider_desc.vault_secret_key)?;
        let provider = UnifiedLlmProvider::for_provider(
            http.clone(),
            config.provider.kind.clone(),
            config.provider.base_url.clone(),
            api_key,
        )
        .with_vault(Arc::clone(&vault));

        let (events, _) = broadcast::channel(DEFAULT_EVENT_BROADCAST_CAPACITY);
        let logs = LogBuffer::new(DEFAULT_LOG_BUFFER_CAPACITY, events.clone());
        let log_sink = CategorizedLogSink::start(&data_dir, store.clone(), vault.clone());
        logs.attach_sink(log_sink.clone());
        let security_audit = Arc::new(zenko_core::SecurityAuditLog::open(
            data_dir.join(zenko_core::SECURITY_AUDIT_LOG_FILENAME),
        ));
        install_panic_hook(log_sink.logs_dir().to_path_buf());

        let session_controls: Arc<Mutex<HashMap<String, Arc<SessionControl>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let (wake_tx, wake_rx) = mpsc::unbounded_channel();
        let notice_controls = session_controls.clone();
        let notice_wake_tx = wake_tx.clone();
        let os_sandbox = Arc::new(AtomicBool::new(config.policy.os_sandbox));
        let pty = PtySessionManager::new();
        let jobs = LocalJobSupervisor::new_with_sandbox(
            &data_dir,
            &hub_dir,
            os_sandbox.clone(),
            store.clone(),
            events.clone(),
            Some(Arc::new(move |rec| {
                let exit_tag = rec
                    .exit_code
                    .map(|c| format!(" (exit_code={c})"))
                    .unwrap_or_default();
                let notice = format!(
                    "Background job `{}` finished with status `{}`{exit_tag}. Command: `{}`. Output ({} bytes) at {}. Use `job_read` if you need its output.",
                    rec.id,
                    rec.status.as_str(),
                    compact_preview(&rec.command, JOB_NOTICE_CMD_PREVIEW_CHARS),
                    rec.bytes_written,
                    rec.log_path
                );
                push_job_notice(&notice_controls, &rec.session_id, WakeupNotice::ShellJob(notice));
                if matches!(
                    rec.status,
                    BackgroundJobStatus::Completed | BackgroundJobStatus::Failed
                ) {
                    let _ = notice_wake_tx.send(rec.session_id.clone());
                }
            })),
        );

        let cron_notify = Arc::new(Notify::new());
        let local_runtimes = Arc::new(LocalRuntimeSupervisor::new(http.clone(), logs.clone()));
        let clarifications = ClarificationHub::new(store.clone(), events.clone());
        let checkpoints = CheckpointManager::new(data_dir.clone(), store.clone(), events.clone());
        let subagents = Arc::new(SubagentSupervisor::new());
        let ctx_bridge = Arc::new(RuntimeContextBridge::new());
        let batch_bridge = Arc::new(RuntimeBatchBridge::new());
        let subagent_bridge = Arc::new(RuntimeSubagentBridge::new());
        let goal_bridge = Arc::new(RuntimeGoalLoopBridge::new());
        let economy_bridge = Arc::new(RuntimeEconomyBridge::new());
        let zpowers_bridge = Arc::new(RuntimeZPowersBridge::new());
        let workflow_bridge = Arc::new(RuntimeWorkflowBridge::new());
        let host_bridge = Arc::new(RuntimeHostEnvBridge::new());
        let skill_opt_bridge = Arc::new(RuntimeSkillOptBridge::new());
        let web_search_cfg = Arc::new(RwLock::new(config.web_search.clone()));
        let research_vault_cfg = Arc::new(RwLock::new(config.research_vault.clone()));
        let browser_cfg = Arc::new(RwLock::new(config.browser.clone()));
        let lsp_cfg = Arc::new(RwLock::new(config.lsp.clone()));
        let mcp_servers_cfg = Arc::new(RwLock::new(config.mcp_servers.clone()));
        let skills_cfg = Arc::new(RwLock::new(config.skills.clone()));
        let browser = zenko_browser::BrowserManager::new_with_hub(
            data_dir.clone(),
            config.resolved_hub_dir(),
            browser_cfg.clone(),
            vault.clone(),
        );
        if let Ok(active_ui) = store.get_active_ui_profile() {
            use zenko_core::BrowserThemeFromUi as _;
            browser.set_theme_colors(zenko_core::BrowserThemeColors::from_ui(&active_ui.config));
        }
        let lsp = LspPoolManager::new(lsp_cfg.clone());
        let mcp_clients = McpClientManager::new(
            mcp_servers_cfg.clone(),
            store.clone(),
            vault.clone(),
            http.clone(),
        );
        let otlp = Arc::new(zenko_core::OtlpTraceCollector::new(
            &config.telemetry.service_name,
            env!("CARGO_PKG_VERSION"),
        ));
        let utcp_clients = zenko_tools::UtcpClientManager::new_with_otlp(
            http.clone(),
            store.clone(),
            vault.clone(),
            otlp.clone(),
        );

        let tool_reg = ToolRegistry::default_suite_with_deps(
            http.clone(),
            store.clone(),
            snapshots.clone(),
            cron_notify.clone(),
            Some(jobs.clone() as Arc<dyn JobSupervisor>),
            Some(clarifications.clone() as Arc<dyn OrchestratorBridge>),
            zenko_tools::RuntimeToolDeps {
                pty: Some(pty.clone()),
                os_sandbox: Some(os_sandbox.clone()),
                skills_cfg: Some(skills_cfg.clone()),
                vault: Some(vault.clone()),
            },
        );
        tool_reg.register_phase7_tools(
            http.clone(),
            store.clone(),
            web_search_cfg.clone(),
            research_vault_cfg.clone(),
            browser.clone(),
            vault.clone(),
            lsp.clone(),
            mcp_clients.clone(),
        );
        tool_reg.register_phase8_tools(
            snapshots.clone(),
            vault.clone(),
            skills_cfg.clone(),
            goal_bridge.clone() as Arc<dyn GoalLoopBridge>,
        );
        tool_reg.register_context_tools(ctx_bridge.clone() as Arc<dyn ContextBridge>);
        tool_reg.register_zpowers_tool(zpowers_bridge.clone() as Arc<dyn zenko_core::ZPowersBridge>);
        tool_reg.register_workflow_tool(
            workflow_bridge.clone() as Arc<dyn zenko_core::WorkflowBridge>,
        );
        tool_reg.register_host_tools(host_bridge.clone() as Arc<dyn zenko_core::HostEnvBridge>);
        tool_reg.register_economy_tool(economy_bridge.clone() as Arc<dyn EconomyBridge>);
        tool_reg.register_skill_opt_tool(
            skill_opt_bridge.clone() as Arc<dyn zenko_core::SkillOptBridge>,
        );
        tool_reg.register_batch_tool(batch_bridge.clone() as Arc<dyn ToolBatchBridge>);
        tool_reg.register_subagent_tools(subagent_bridge.clone() as Arc<dyn SubagentBridge>);
        mcp_clients.hydrate_cached_tools(&tool_reg);
        utcp_clients.hydrate_cached_tools(&config.utcp_sources, &tool_reg);
        let tools = Arc::new(tool_reg);

        let tool_health = Arc::new(zenko_tools::ToolHealthTracker::new());
        if let Ok(rows) = store.list_tool_health() {
            tool_health.hydrate_from_records(&rows);
        }
        let jargon_aligner = Arc::new(zenko_tools::JargonAligner::new());
        if let Ok(rows) = store.list_jargon_aliases() {
            jargon_aligner.hydrate_from_records(&rows);
        }
        if let Ok(Some(metric_json)) = store.get_kv(zenko_core::TOOL_JARGON_STATE_KV_KEY) {
            let _ = jargon_aligner.import_metric_state_json(&metric_json);
        }
        let glossary = Arc::new(Mutex::new(
            store
                .get_kv(zenko_core::GLOSSARY_KV_STATE_KEY)
                .ok()
                .flatten()
                .map(|raw| zenko_memory::GlossaryGraph::from_json(&raw))
                .unwrap_or_default(),
        ));
        let tool_graph = Arc::new(zenko_tools::ToolTransitionGraph::new());
        if let Ok(rows) = store.list_tool_transitions() {
            tool_graph.hydrate_from_records(&rows);
        }

        let rt = Arc::new(Self {
            config_path,
            config: RwLock::new(config),
            store,
            snapshots,
            vault,
            provider,
            tools,
            http,
            events,
            logs: logs.clone(),
            log_sink,
            security_audit,
            jobs,
            local_runtimes,
            subagents,
            checkpoints,
            clarifications,
            web_search_cfg,
            research_vault_cfg,
            browser_cfg,
            lsp_cfg,
            mcp_servers_cfg,
            skills_cfg,
            browser,
            lsp,
            mcp_clients,
            utcp_clients,
            otlp,
            otlp_flushing: Arc::new(AtomicBool::new(false)),
            file_state: Arc::new(SessionFileTracker::new()),
            prefix_cache: Arc::new(SessionPrefixTracker::new()),
            tool_health,
            read_cache: Arc::new(zenko_tools::WriteEpochReadCache::new()),
            jargon_aligner,
            glossary,
            tool_graph,
            pty,
            os_sandbox,
            trigger_limiter: Arc::new(TriggerRateLimiter::new()),
            started_at: Instant::now(),
            turn_seq: AtomicU64::new(1),
            last_workspace_mutation_ms: AtomicU64::new(0),
            session_locks: Mutex::new(HashMap::new()),
            goal_locks: Mutex::new(HashMap::new()),
            session_controls,
            active_cancels: Mutex::new(HashMap::new()),
            demote_signals: Mutex::new(HashMap::new()),
            pending_approvals: Mutex::new(HashMap::new()),
            always_allowed: RwLock::new(HashSet::new()),
            activated_deferred: Mutex::new(HashMap::new()),
            frozen_snapshots: Mutex::new(HashMap::new()),
            frozen_micro_skills: Mutex::new(HashMap::new()),
            frozen_tool_demotions: Mutex::new(HashMap::new()),
            memory_deltas: Mutex::new(HashMap::new()),
            kg_cache: Mutex::new(None),
            skill_health_cache: Mutex::new(None),
            cron_notify,
            dream_notify: Arc::new(Notify::new()),
            goal_notify: Arc::new(Notify::new()),
            watcher_notify: Arc::new(Notify::new()),
            wake_tx,
            wake_rx: Mutex::new(Some(wake_rx)),
            telegram_connected: AtomicBool::new(false),
            cached_models: Mutex::new(None),
        });
        ctx_bridge.bind(Arc::downgrade(&rt));
        batch_bridge.bind(Arc::downgrade(&rt));
        subagent_bridge.bind(Arc::downgrade(&rt));
        goal_bridge.bind(Arc::downgrade(&rt));
        economy_bridge.bind(Arc::downgrade(&rt));
        zpowers_bridge.bind(Arc::downgrade(&rt));
        workflow_bridge.bind(Arc::downgrade(&rt));
        host_bridge.bind(Arc::downgrade(&rt));
        skill_opt_bridge.bind(Arc::downgrade(&rt));
        rt.clarifications.bind_runtime(Arc::downgrade(&rt));

        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let art_dir = data_dir.clone();
            let cp_mgr = rt.checkpoints.clone();
            let cp_cfg = rt.config().checkpoints;
            let zp_cfg = rt.config().orchestrator.zpowers;
            let zp_ws = rt.config().resolved_workspace_dir();
            let bg_store = rt.store.clone();
            let bg_tools = rt.tools.clone();
            handle.spawn(async move {
                let catalog_health = bg_tools.audit_catalog_health();
                if catalog_health.sibling_collisions > 0 || catalog_health.black_hole_tools > 0 {
                    tracing::warn!(
                        inspected = catalog_health.inspected_tools,
                        sibling_collisions = catalog_health.sibling_collisions,
                        black_hole_tools = catalog_health.black_hole_tools,
                        "Tool catalog health auditor detected potential tool collisions or black-hole descriptions"
                    );
                }
                artifacts::prune_old_artifacts(&art_dir).await;
                let _ = crate::zpowers::prune_workspace_sessions(
                    &zp_ws,
                    zp_cfg.max_sessions_per_workspace,
                    zp_cfg.retention_days,
                );
                if cp_cfg.enabled {
                    let _ = cp_mgr.prune_checkpoints(&cp_cfg).await;
                }
                    // Defer heavy VACUUM / host sync past initial UI boot so cold startup &
                    // first `/api/bootstrap` never contend on the SQLite mutex.
                    tokio::time::sleep(Duration::from_secs(zenko_core::STARTUP_VACUUM_DELAY_SECS))
                        .await;
                    let _ = tokio::task::spawn_blocking(move || {
                        if let Ok(Some(len)) = bg_store.kv_value_len(MODEL_KV_REGISTRY_KEY) {
                            if len >= MODEL_KV_LEGACY_COMPACT_THRESHOLD_BYTES {
                                if let Ok(Some(raw)) = bg_store.get_kv(MODEL_KV_REGISTRY_KEY)
                                    && let Some(compact) =
                                        CompactModelRegistry::parse_raw_models_dev_bytes(
                                            raw.as_bytes(),
                                        )
                                    && let Some(compact_json) = compact.to_compact_json()
                                {
                                    let _ = bg_store
                                        .set_kv(MODEL_KV_COMPACT_REGISTRY_KEY, &compact_json);
                                }
                                let _ = bg_store.delete_kv(MODEL_KV_REGISTRY_KEY);
                            } else {
                                let _ = bg_store.delete_kv(MODEL_KV_REGISTRY_KEY);
                            }
                        }
                        let _ = bg_store.vacuum_if_bloated();
                        let _ = zenko_memory::sync_host_environment(&bg_store, &zp_ws, false);
                    })
                    .await;
            });
        }

        Ok((rt, logs))
    }

    pub fn config(&self) -> ZenkoConfig {
        self.config
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    /// Non-blocking snapshot of the currently cached model list for the active provider, if warm.
    pub fn peek_cached_models(&self) -> Option<Vec<ModelInfo>> {
        self.cached_models
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|(_, list)| list.clone()))
    }

    /// Re-syncs the active provider's vault credentials and clears cached model listings
    /// after out-of-band credential updates (such as OAuth sign-in / sign-out).
    pub fn refresh_active_provider_credentials(&self) {
        let cfg = self.config();
        let desc = find_provider(&cfg.provider.kind);
        let key = self.vault.get(desc.vault_secret_key).ok().flatten();
        self.provider.update_provider(
            Some(cfg.provider.kind),
            Some(cfg.provider.base_url),
            key,
        );
        if let Ok(mut guard) = self.cached_models.lock() {
            *guard = None;
        }
    }

    pub fn update_config(&self, mutate: impl FnOnce(&mut ZenkoConfig)) -> Result<ZenkoConfig> {
        let updated = {
            let mut guard = self
                .config
                .write()
                .map_err(|_| ZenkoError::Config("config lock poisoned".into()))?;
            mutate(&mut guard);
            guard.save(&self.config_path)?;
            guard.clone()
        };
        self.snapshots.set_workspace_dir(updated.resolved_workspace_dir());
        let _ = updated.ensure_hub_layout();
        self.snapshots.set_hub_dir(updated.resolved_hub_dir());
        self.os_sandbox
            .store(updated.policy.os_sandbox, Ordering::Relaxed);
        let provider_desc = find_provider(&updated.provider.kind);
        let api_key = self.vault.get(provider_desc.vault_secret_key)?;
        self.provider.update_provider(
            Some(updated.provider.kind.clone()),
            Some(updated.provider.base_url.clone()),
            api_key,
        );
        if let Ok(mut guard) = self.cached_models.lock() {
            *guard = None;
        }
        if let Ok(mut w) = self.web_search_cfg.write() {
            *w = updated.web_search.clone();
        }
        if let Ok(mut rv) = self.research_vault_cfg.write() {
            *rv = updated.research_vault.clone();
        }
        zenko_tools::zsearch::extract::set_research_vault_stage_config(&updated.research_vault);
        if let Ok(mut b) = self.browser_cfg.write() {
            *b = updated.browser.clone();
        }
        if let Ok(mut l) = self.lsp_cfg.write() {
            *l = updated.lsp.clone();
        }
        if let Ok(mut m) = self.mcp_servers_cfg.write() {
            *m = updated.mcp_servers.clone();
        }
        if let Ok(mut sk) = self.skills_cfg.write() {
            *sk = updated.skills.clone();
        }
        self.cron_notify.notify_one();
        self.goal_notify.notify_one();
        self.watcher_notify.notify_one();
        Ok(updated)
    }

    /// Runs conditional HTTP `ETag`/`If-Modified-Since` + `SHA-256` delta refresh on all active
    /// canonical URLs attached to a Research Vault topic and mirrors updated dossiers to `hub:research/`.
    pub async fn refresh_research_topic(
        &self,
        slug: &str,
        trigger: &str,
        cancel: CancellationToken,
    ) -> Result<zenko_core::ResearchRefreshReport> {
        let secrets = self.vault.all_values();
        let hub = self.config().resolved_hub_dir();
        zenko_tools::research_vault_tool::refresh_research_topic_sources(
            &self.http,
            &self.store,
            &hub,
            slug,
            trigger,
            &secrets,
            cancel,
        )
        .await
    }

    /// Synchronizes one configured external MCP server (`tools/list`), refreshing SQLite cache,
    /// hot-swapping `mcp__<server>__*` proxies inside `ToolRegistry`, and emitting SSE status.
    pub async fn sync_mcp_server(&self, name: &str) -> Result<McpServerStatus> {
        let status = self.mcp_clients.sync_server(name, &self.tools).await?;
        let servers = self.mcp_clients.list_status().await;
        self.emit(AgentEvent::McpServersUpdated { servers });
        Ok(status)
    }

    /// Synchronizes all enabled proxy-free UTCP discovery sources (`/.well-known/utcp`),
    /// enforcing shared `TP1`–`TP4` poisoning & SHA-256 rug-pull pinning with atomic route swap.
    pub async fn sync_all_utcp_sources(&self) -> Vec<zenko_tools::UtcpSyncSummary> {
        let sources = self.config().utcp_sources;
        let mut summaries = Vec::with_capacity(sources.len());
        for src in sources.into_iter().filter(|s| s.enabled) {
            match self.utcp_clients.sync_source(&src, &self.tools).await {
                Ok(summary) => summaries.push(summary),
                Err(e) => {
                    warn!(source = %src.name, error = %e, "UTCP discovery sync failed");
                }
            }
        }
        summaries
    }

    /// Exports all buffered OTLP spans via HTTP POST Proto3-JSON with W3C `traceparent` header.
    /// Drains exported spans strictly on HTTP 2xx so transient network errors preserve telemetry.
    pub async fn flush_otlp_traces(
        &self,
        endpoint_override: Option<&str>,
    ) -> zenko_core::OtlpFlushReport {
        let cfg = self.config().telemetry;
        let endpoint = endpoint_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(cfg.otlp_endpoint.trim())
            .to_string();
        if endpoint.is_empty() {
            return zenko_core::OtlpFlushReport {
                ok: false,
                exported_spans: 0,
                endpoint,
                status_code: None,
                error: Some("No OTLP endpoint configured in `[telemetry].otlp_endpoint`.".into()),
            };
        }
        export_otlp_batch(&self.http, &self.otlp, &endpoint).await
    }

    /// Non-blocking background auto-flush trigger when `[telemetry].enabled` is true and buffered
    /// spans reach `auto_flush_batch_size`, protected by an atomic in-flight guard.
    pub(crate) fn maybe_spawn_otlp_auto_flush(&self, cfg: &ZenkoConfig) {
        let t = &cfg.telemetry;
        if !t.enabled
            || t.otlp_endpoint.trim().is_empty()
            || self.otlp.buffered_len() < t.auto_flush_batch_size.max(1)
        {
            return;
        }
        if self
            .otlp_flushing
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            self.otlp_flushing.store(false, Ordering::Release);
            return;
        };
        let http = self.http.clone();
        let otlp = self.otlp.clone();
        let endpoint = t.otlp_endpoint.trim().to_string();
        let flag = self.otlp_flushing.clone();
        handle.spawn(async move {
            let _ = export_otlp_batch(&http, &otlp, &endpoint).await;
            flag.store(false, Ordering::Release);
        });
    }
}

async fn export_otlp_batch(
    http: &Client,
    otlp: &zenko_core::OtlpTraceCollector,
    endpoint: &str,
) -> zenko_core::OtlpFlushReport {
    let Some((count, payload)) = otlp.snapshot_export_batch() else {
        return zenko_core::OtlpFlushReport {
            ok: true,
            exported_spans: 0,
            endpoint: endpoint.to_string(),
            status_code: Some(200),
            error: None,
        };
    };
    let traceparent = otlp.w3c_traceparent_for("otlp.export");
    let res = http
        .post(endpoint)
        .timeout(Duration::from_secs(zenko_core::OTLP_EXPORT_TIMEOUT_SECS))
        .header("content-type", "application/json")
        .header("traceparent", traceparent)
        .json(&payload)
        .send()
        .await;
    match res {
        Ok(resp) => {
            let code = resp.status().as_u16();
            match resp.status().is_success() {
                true => {
                    otlp.ack_exported(count);
                    zenko_core::OtlpFlushReport {
                        ok: true,
                        exported_spans: count,
                        endpoint: endpoint.to_string(),
                        status_code: Some(code),
                        error: None,
                    }
                }
                false => zenko_core::OtlpFlushReport {
                    ok: false,
                    exported_spans: 0,
                    endpoint: endpoint.to_string(),
                    status_code: Some(code),
                    error: Some(format!("OTLP endpoint returned HTTP {code}")),
                },
            }
        }
        Err(e) => zenko_core::OtlpFlushReport {
            ok: false,
            exported_spans: 0,
            endpoint: endpoint.to_string(),
            status_code: None,
            error: Some(e.to_string()),
        },
    }
}

impl AgentRuntime {

    /// Builds a live Tool Lattice & Health telemetry report surfacing the read cache, Bayesian
    /// tool circuit breakers, learned jargon aliases, transition graph, and MCP schema pins.
    pub fn tool_lattice_report(&self) -> Result<zenko_core::ToolLatticeReport> {
        let avail = self.effective_session_scope("").availability;
        let (eager_tools, deferred_tools) =
            self.tools
                .exposure_counts_with_demotions(&BTreeSet::new(), &avail, |_| true);
        let all_specs = self.tools.specs();
        let mcp_tools = all_specs
            .iter()
            .filter(|s| s.name.starts_with(zenko_core::MCP_TOOL_PREFIX))
            .count();

        let health_rows = self.tool_health.list_snapshots();
        let health: Vec<zenko_core::ToolLatticeHealthItem> = health_rows
            .into_iter()
            .map(|(tool_name, st)| zenko_core::ToolLatticeHealthItem {
                tool_name,
                alpha: st.alpha,
                beta: st.beta,
                posterior_mean: st.posterior_mean(),
                ranking_multiplier: st.ranking_multiplier(),
                consecutive_failures: st.consecutive_failures,
                total_calls: st.total_calls,
                circuit_open: st.is_circuit_open(),
            })
            .collect();
        let open_circuits = health.iter().filter(|h| h.circuit_open).count();

        let rc = self.read_cache.stats();
        let rc_total = rc.hits.saturating_add(rc.misses);
        let hit_rate = match rc_total {
            0 => 0.0,
            n => rc.hits as f64 / n as f64,
        };
        let read_cache = zenko_core::ToolLatticeReadCacheStats {
            hits: rc.hits,
            misses: rc.misses,
            hit_rate,
            stale_epoch_drops: rc.stale_epoch_drops,
            external_drift_drops: rc.external_drift_drops,
            aba_aborted_stores: rc.aba_aborted_stores,
            invalidations: rc.invalidations,
            speculative_prefetches: rc.speculative_prefetches,
            speculative_hits: rc.speculative_hits,
            speculative_rejected_unsafe: rc.speculative_rejected_unsafe,
        };

        let jargon_aliases: Vec<zenko_core::ToolLatticeJargonItem> = self
            .jargon_aligner
            .list_aliases(24)
            .into_iter()
            .map(|rec| {
                let total = rec.pos.saturating_add(rec.neg);
                let precision = match total {
                    0 => 0.0,
                    n => rec.pos as f64 / n as f64,
                };
                zenko_core::ToolLatticeJargonItem {
                    stem: rec.stem,
                    tool_name: rec.tool_name,
                    pos: rec.pos,
                    neg: rec.neg,
                    precision,
                }
            })
            .collect();
        let transitions = self.tool_graph.top_edges(24);
        let mcp_pins = self.store.list_mcp_tool_pins(None).unwrap_or_default();
        let quarantined_mcp_pins = mcp_pins.iter().filter(|p| p.quarantined).count();

        Ok(zenko_core::ToolLatticeReport {
            catalog: zenko_core::ToolLatticeCatalogSummary {
                total_tools: all_specs.len(),
                eager_tools,
                deferred_tools,
                mcp_tools,
                open_circuits,
                quarantined_mcp_pins,
            },
            read_cache,
            health,
            jargon_aliases,
            transitions,
            mcp_pins,
        })
    }

    /// Resets a tool's circuit breaker and Bayesian health state back to the healthy prior.
    pub fn reset_tool_health(&self, tool_name: &str) -> Result<zenko_core::ToolHealthRecord> {
        let trimmed = tool_name.trim();
        if trimmed.is_empty() {
            return Err(ZenkoError::Config("tool name cannot be empty".into()));
        }
        let rec = self.tool_health.reset(trimmed);
        self.store.upsert_tool_health(&rec)?;
        Ok(rec)
    }

    /// Clears a quarantined MCP tool's stored SHA-256 schema pin and immediately re-syncs its
    /// server so legitimately upgraded schemas are re-scanned (still blocking hostile payloads)
    /// and re-pinned cleanly.
    pub async fn repin_mcp_tool(&self, server_name: &str, tool_name: &str) -> Result<bool> {
        let srv = server_name.trim();
        let tool = tool_name.trim();
        if srv.is_empty() || tool.is_empty() {
            return Err(ZenkoError::Config(
                "MCP server_name and tool_name cannot be empty".into(),
            ));
        }
        let removed = self.store.delete_mcp_tool_pin(srv, tool)?;
        if removed {
            let _ = self.sync_mcp_server(srv).await;
        }
        Ok(removed)
    }

    /// Adds or replaces an external MCP server in `zenko.toml`, disconnects any stale live session
    /// for that server, and optionally triggers immediate `tools/list` discovery.
    pub async fn upsert_mcp_server(
        &self,
        mut server: McpServerConfig,
        sync_now: bool,
    ) -> Result<(Vec<McpServerStatus>, Option<String>)> {
        server.name = server.name.trim().to_string();
        if server.name.is_empty() {
            return Err(ZenkoError::Config("MCP server `name` cannot be empty".into()));
        }
        let target_name = server.name.clone();
        let enabled = server.enabled;
        self.mcp_clients.disconnect_server(&target_name).await;
        self.update_config(|cfg| {
            match cfg
                .mcp_servers
                .iter_mut()
                .find(|s| s.name.eq_ignore_ascii_case(&target_name))
            {
                Some(existing) => *existing = server,
                None => cfg.mcp_servers.push(server),
            }
        })?;
        let mut sync_err = None;
        if !enabled {
            let _ = self.mcp_clients.sync_server(&target_name, &self.tools).await;
        } else if sync_now
            && let Err(e) = self.mcp_clients.sync_server(&target_name, &self.tools).await {
                sync_err = Some(e.to_string());
            }
        let servers = self.mcp_clients.list_status().await;
        self.emit(AgentEvent::McpServersUpdated {
            servers: servers.clone(),
        });
        Ok((servers, sync_err))
    }

    /// Removes an external MCP server from `zenko.toml`, tears down its connection, clears its
    /// cached SQLite catalog, and unregisters all `mcp__<name>__*` tools live.
    pub async fn delete_mcp_server(&self, name: &str) -> Result<bool> {
        let trimmed = name.trim().to_string();
        let mut removed = false;
        self.update_config(|cfg| {
            let before = cfg.mcp_servers.len();
            cfg.mcp_servers
                .retain(|s| !s.name.eq_ignore_ascii_case(&trimmed));
            removed = cfg.mcp_servers.len() < before;
        })?;
        self.mcp_clients.remove_server(&trimmed, &self.tools).await;
        let servers = self.mcp_clients.list_status().await;
        self.emit(AgentEvent::McpServersUpdated { servers });
        Ok(removed)
    }

    /// Low-RAM periodic idle reaper evicting idle LSP servers, external MCP client sessions,
    /// expired model metadata caches, and truncating idle SQLite WAL files.
    pub async fn run_external_tool_reaper(self: Arc<Self>, cancel: CancellationToken) {
        let mut interval =
            tokio::time::interval(Duration::from_secs(EXTERNAL_TOOL_REAPER_INTERVAL_SECS));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut ticks: u64 = 0;
        loop {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => break,
                _ = interval.tick() => {
                    ticks = ticks.wrapping_add(1);
                    for dirty_name in self.mcp_clients.dirty_servers().await {
                        let _ = self.sync_mcp_server(&dirty_name).await;
                    }
                    let _ = self.lsp.evict_idle().await;
                    let _ = self.mcp_clients.evict_idle().await;
                    let _ = self.pty.reap_idle().await;
                    let _ = self.read_cache.sweep_expired();
                    self.evict_idle_session_maps();
                    if ticks.is_multiple_of(IDLE_DB_COMPACT_EVERY_TICKS) {
                        self.provider.evict_expired_metadata_cache();
                        if let Ok(mut guard) = self.cached_models.lock()
                            && let Some((ts, _)) = guard.as_ref()
                            && ts.elapsed() >= Duration::from_secs(MODEL_CACHE_TTL_SECS)
                        {
                            *guard = None;
                        }
                        let is_idle = self
                            .active_cancels
                            .lock()
                            .map(|g| g.is_empty())
                            .unwrap_or(false);
                        if is_idle {
                            let st = self.store.clone();
                            let _ = tokio::task::spawn_blocking(move || {
                                let _ = st.compact_wal();
                            })
                            .await;
                        }
                    }
                }
            }
        }
    }

    /// Reclaims expired in-memory session caches and trims idle SQLite page-cache memory
    /// (called periodically by the idle reaper and immediately on Desktop Tray hibernation).
    pub fn compact_idle_memory(&self) {
        let _ = self.read_cache.sweep_expired();
        self.evict_idle_session_maps();
        self.provider.evict_expired_metadata_cache();
        let is_idle = self
            .active_cancels
            .lock()
            .map(|g| g.is_empty())
            .unwrap_or(false);
        if is_idle {
            let _ = self.store.compact_wal();
        }
    }

    fn evict_idle_session_maps(&self) {
        let active: HashSet<String> = self
            .active_cancels
            .lock()
            .map(|g| g.keys().cloned().collect())
            .unwrap_or_default();
        let cap = zenko_core::RUNTIME_IDLE_MAP_MAX_ENTRIES;

        if let Ok(mut g) = self.session_controls.lock()
            && g.len() > cap
        {
            g.retain(|sid, _| active.contains(sid));
        }
        if let Ok(mut g) = self.activated_deferred.lock()
            && g.len() > cap
        {
            g.retain(|sid, _| active.contains(sid));
        }
        if let Ok(mut g) = self.frozen_tool_demotions.lock()
            && g.len() > cap
        {
            g.retain(|sid, _| active.contains(sid));
        }
        if let Ok(mut g) = self.memory_deltas.lock()
            && g.len() > cap
        {
            g.retain(|sid, _| active.contains(sid));
        }
    }

    /// Cleanly terminates all pooled LSP servers, external MCP client sessions, and persistent PTYs.
    pub async fn shutdown_external_tools(&self) {
        self.lsp.stop_all().await;
        self.mcp_clients.stop_all().await;
        let _ = self.pty.close_all().await;
    }

    pub fn refresh_provider_credentials(&self) -> Result<()> {
        let cfg = self.config();
        let provider_desc = find_provider(&cfg.provider.kind);
        let api_key = self.vault.get(provider_desc.vault_secret_key)?;
        self.provider.update_provider(
            Some(cfg.provider.kind),
            Some(cfg.provider.base_url),
            api_key,
        );
        if let Ok(mut guard) = self.cached_models.lock() {
            *guard = None;
        }
        Ok(())
    }

    pub fn set_telegram_connected(&self, connected: bool) {
        self.telegram_connected.store(connected, Ordering::Relaxed);
    }

    pub fn is_telegram_connected(&self) -> bool {
        self.telegram_connected.load(Ordering::Relaxed)
    }

    pub fn notify_cron_updated(&self) {
        self.cron_notify.notify_one();
    }

    pub fn dream_status(&self) -> DreamStatus {
        crate::dream::dream_status(self)
    }

    pub async fn run_dream_now(
        self: &Arc<Self>,
        trigger: &str,
        force: bool,
    ) -> Result<DreamRunRecord> {
        crate::dream::run_dream_cycle(self, trigger, force, CancellationToken::new()).await
    }

    pub fn subscribe(&self) -> broadcast::Receiver<AgentEvent> {
        self.events.subscribe()
    }

    pub fn emit(&self, ev: AgentEvent) {
        let _ = self.events.send(ev);
    }

    pub async fn notify_session_ended(&self, session_id: &str) {
        let cfg = self.config();
        let _ = run_hooks(
            &cfg.hooks,
            &cfg.policy,
            HookEvent::SessionEnd,
            None,
            json!({ "session_id": session_id }),
        )
        .await;
    }

    /// Promotes a session out of Read-Only Plan Mode (`PermissionMode::Plan`) into `target_mode`
    /// (`Balanced` or `Autonomous` or `Strict`), persists a `NOTE_KIND_PLAN_APPROVED` trace note,
    /// and broadcasts `AgentEvent::PlanApproved` so WebUI/CLI/Telegram update instantaneously.
    pub fn approve_session_plan(
        &self,
        session_id: &str,
        target_mode: PermissionMode,
    ) -> Result<(Session, usize)> {
        let session = self
            .store
            .get_session(session_id)?
            .ok_or_else(|| ZenkoError::NotFound(format!("session `{session_id}` not found")))?;
        let new_mode = match target_mode {
            PermissionMode::Plan => PermissionMode::Autonomous,
            other => other,
        };
        self.store
            .update_session_meta(session_id, None, None, Some(new_mode))?;
        let tasks = self
            .clarifications
            .list_session_tasks(session_id)
            .unwrap_or_default();
        let task_count = tasks.len();
        let _ = self.store.append_event(
            session_id,
            session.head_event_id.as_deref(),
            EventRole::System,
            EventKind::SystemNote,
            json!({
                "note_kind": NOTE_KIND_PLAN_APPROVED,
                "previous_mode": session.permission_mode.as_str(),
                "new_mode": new_mode.as_str(),
                "task_count": task_count,
                "text": format!("Plan approved; promoted session permission mode from `{}` to `{}` ({task_count} tracked DAG task(s)).", session.permission_mode.as_str(), new_mode.as_str()),
            }),
            &UsageStats::default(),
        );
        let updated = self
            .store
            .get_session(session_id)?
            .unwrap_or(session);
        self.emit(AgentEvent::PlanApproved {
            session_id: session_id.to_string(),
            new_mode,
            task_count,
        });
        self.emit(AgentEvent::SessionUpdated {
            session_id: session_id.to_string(),
            status: updated.status,
            title: Some(updated.title.clone()),
        });
        Ok((updated, task_count))
    }

    pub fn telemetry(&self) -> DaemonTelemetry {
        let cfg = self.config();
        let active_sessions = self
            .active_cancels
            .lock()
            .map(|m| m.len())
            .unwrap_or(0);
        let pending_approvals = self
            .store
            .list_pending_approvals()
            .map(|v| v.len())
            .unwrap_or(0);
        let daily_cost_usd = self.store.daily_cost_usd().unwrap_or(0.0);
        let (total_cost_usd, cache_hit_pct) = self
            .store
            .total_usage_summary()
            .unwrap_or((0.0, 0.0));

        DaemonTelemetry {
            pid: std::process::id(),
            uptime_secs: self.started_at.elapsed().as_secs(),
            rss_bytes: current_rss_bytes(),
            db_size_bytes: self.store.db_size_bytes(),
            active_sessions,
            active_jobs: self.jobs.active_count(),
            pending_approvals,
            daily_cost_usd,
            total_cost_usd,
            cache_hit_pct,
            telegram_connected: self.is_telegram_connected(),
            telegram_bot_username: cfg.telegram.bot_username,
        }
    }

    pub fn has_active_turns(&self) -> bool {
        self.active_cancels
            .lock()
            .map(|m| !m.is_empty())
            .unwrap_or(false)
    }

    /// Synchronizes the Local Model Runtime Supervisor with the currently active provider/model:
    /// starts/switches to any matching configured local launcher (stopping any previous managed
    /// local server first), stops a managed local server if switching to a cloud provider, and
    /// forces a live `/props` + `/v1/models` metadata refresh so `context_length` is accurate.
    pub async fn sync_active_local_runtime(&self) -> Result<zenko_core::LocalRuntimeSnapshot> {
        let cfg = self.config();
        let resolved_id = self
            .local_runtimes
            .ensure_for_provider_model(&cfg, &cfg.provider.kind, &cfg.provider.lead_model)
            .await?;

        if let Some(live_id) = resolved_id {
            let matched = cfg
                .provider
                .find_local_runtime(&cfg.provider.kind, &cfg.provider.lead_model)
                .cloned();
            if let Some(entry) = matched {
                let needs_url_sync = !entry.base_url.trim().is_empty()
                    && entry.base_url.trim() != cfg.provider.base_url.trim();
                let needs_model_sync = cfg.provider.lead_model.trim().is_empty()
                    || (entry.model_id.trim().is_empty()
                        && cfg.provider.lead_model.eq_ignore_ascii_case(&entry.id));
                if needs_url_sync || needs_model_sync {
                    let _ = self.update_config(|c| {
                        if needs_url_sync {
                            c.provider.base_url = entry.base_url.clone();
                        }
                        if needs_model_sync {
                            c.provider.lead_model = live_id.clone();
                            c.provider.fast_model = live_id.clone();
                        }
                    });
                }
            }
            let fresh_cfg = self.config();
            let _ = self
                .list_models_for(
                    &fresh_cfg.provider.kind,
                    Some(&fresh_cfg.provider.base_url),
                    true,
                )
                .await;
        }

        Ok(self
            .local_runtimes
            .snapshot(&self.config().provider.local_runtimes))
    }

    pub async fn list_models_cached(&self) -> Result<Vec<ModelInfo>> {
        let cfg = self.config();
        self.list_models_for(&cfg.provider.kind, Some(&cfg.provider.base_url), false)
            .await
    }

    /// Discovers live working models for any provider (FREE models sorted first),
    /// hydrating exact context/pricing via live `models.dev` + Ollama `/api/show` + llama.cpp `/props`,
    /// merging user-configured `local_runtimes` launchers so stopped local models remain selectable,
    /// with SQLite `kv_store` persistence for offline resilience (zero hardcoded models).
    pub async fn list_models_for(
        &self,
        provider_kind: &str,
        base_url_override: Option<&str>,
        force_refresh: bool,
    ) -> Result<Vec<ModelInfo>> {
        let cfg = self.config();
        let desc = find_provider(provider_kind);
        let is_active = desc.id.eq_ignore_ascii_case(&cfg.provider.kind)
            && base_url_override
                .map(|u| u.trim().is_empty() || u.trim() == cfg.provider.base_url.trim())
                .unwrap_or(true);

        if is_active && !force_refresh
            && let Ok(guard) = self.cached_models.lock()
                && let Some((ts, models)) = guard.as_ref()
                    && ts.elapsed() < Duration::from_secs(MODEL_CACHE_TTL_SECS)
                        && !models.is_empty()
                    {
                        return Ok(merge_local_runtime_models(
                            models.clone(),
                            desc.id,
                            &cfg.provider.local_runtimes,
                        ));
                    }

        let effective_url = base_url_override
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .unwrap_or(match is_active {
                true => cfg.provider.base_url.as_str(),
                false => desc.default_base_url,
            });
        let api_key = self.vault.get(desc.vault_secret_key).ok().flatten();

        // Lazily hydrate compact `models.dev` index (~145 KB) only on demand (never at daemon boot)
        if !force_refresh
            && !desc.metadata_keys.is_empty()
            && self.provider.cached_metadata_registry().is_none()
            && let Ok(Some(compact_raw)) = self.store.get_kv(MODEL_KV_COMPACT_REGISTRY_KEY)
            && let Some(compact) = CompactModelRegistry::from_compact_json(&compact_raw)
        {
            self.provider.seed_compact_registry(Arc::new(compact));
        }

        let kv_key = format!("{MODEL_KV_PROVIDER_PREFIX}{}", desc.id);
        match self
            .provider
            .discover_models_for(
                desc.id,
                Some(effective_url),
                api_key.as_deref().map(|z| z.as_str()),
                force_refresh,
            )
            .await
        {
            Ok(models) => {
                let merged =
                    merge_local_runtime_models(models, desc.id, &cfg.provider.local_runtimes);
                if is_active
                    && let Ok(mut guard) = self.cached_models.lock() {
                        *guard = Some((Instant::now(), merged.clone()));
                    }
                if let Ok(serialized) = serde_json::to_string(&merged) {
                    let _ = self.store.set_kv(&kv_key, &serialized);
                }
                if let Some(reg) = self.provider.cached_metadata_registry()
                    && let Some(reg_str) = reg.to_compact_json() {
                        let _ = self.store.set_kv(MODEL_KV_COMPACT_REGISTRY_KEY, &reg_str);
                    }
                Ok(merged)
            }
            Err(err) => {
                let cached_models = self
                    .store
                    .get_kv(&kv_key)
                    .ok()
                    .flatten()
                    .and_then(|raw| serde_json::from_str::<Vec<ModelInfo>>(&raw).ok())
                    .unwrap_or_default();
                let merged = merge_local_runtime_models(
                    cached_models,
                    desc.id,
                    &cfg.provider.local_runtimes,
                );
                match merged.is_empty() {
                    false => Ok(merged),
                    true => Err(err),
                }
            }
        }
    }

    /// Lazily resolves model metadata from the in-memory or SQLite-persisted compact `models.dev`
    /// Resolves `(target_provider, bare_model)` for either a plain model ID or an explicit
    /// `provider::model` cross-provider route, honoring an explicit serving `provider_override`.
    pub(crate) fn resolve_route_target<'a>(
        &self,
        raw_model: &'a str,
        provider_override: Option<&'a str>,
    ) -> (&'static zenko_core::ProviderDescriptor, &'a str) {
        let active_desc = find_provider(&self.config().provider.kind);
        match provider_override {
            Some(pid) => {
                let desc = find_provider(pid);
                let bare = zenko_core::parse_fallback_route(raw_model, desc.id)
                    .map(|(_, m)| m)
                    .unwrap_or_else(|| raw_model.trim());
                (desc, bare)
            }
            None => zenko_core::parse_fallback_route(raw_model, active_desc.id)
                .unwrap_or_else(|| (active_desc, raw_model.trim())),
        }
    }

    /// Looks up a single model in the cached model list for `desc` (in-memory for the active
    /// configured provider, or SQLite `kv_state` for cold-start & cross-provider routes without
    /// polluting the active provider's in-memory cache).
    fn resolve_cached_provider_model(
        &self,
        desc: &'static zenko_core::ProviderDescriptor,
        bare_model: &str,
    ) -> Option<ModelInfo> {
        let is_active_provider = desc.id.eq_ignore_ascii_case(&self.config().provider.kind);
        if is_active_provider {
            let from_mem = self.cached_models.lock().ok().and_then(|guard| {
                guard.as_ref().and_then(|(_, list)| {
                    list.iter()
                        .find(|m| m.id.eq_ignore_ascii_case(bare_model))
                        .cloned()
                })
            });
            if from_mem.is_some() {
                return from_mem;
            }
        }
        let kv_key = format!("{MODEL_KV_PROVIDER_PREFIX}{}", desc.id);
        let cached_json = self.store.get_kv(&kv_key).ok()??;
        let list = serde_json::from_str::<Vec<ModelInfo>>(&cached_json).ok()?;
        if list.is_empty() {
            return None;
        }
        let found = list
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(bare_model))
            .cloned();
        if is_active_provider
            && let Ok(mut guard) = self.cached_models.lock()
            && guard.is_none()
        {
            *guard = Some((Instant::now(), list));
        }
        found
    }

    /// Looks up external metadata for `bare_model` against `desc`'s compact models.dev
    /// registry (`models_dev_compact_v2`) so models omitted by a provider's `/models` endpoint
    /// (e.g. `MiniMax-M2.7`) or routed cross-provider still get their exact context window,
    /// max output, pricing, and reasoning flag.
    fn resolve_compact_model_meta_for(
        &self,
        desc: &'static zenko_core::ProviderDescriptor,
        bare_model: &str,
    ) -> Option<zenko_providers::ExternalModelMeta> {
        let reg = match self.provider.cached_metadata_registry() {
            Some(existing) => existing,
            None => {
                let raw = self.store.get_kv(MODEL_KV_COMPACT_REGISTRY_KEY).ok()??;
                let parsed = Arc::new(CompactModelRegistry::from_compact_json(&raw)?);
                self.provider.seed_compact_registry(parsed.clone());
                parsed
            }
        };
        reg.lookup_model(desc.metadata_keys, bare_model).cloned()
    }

    pub(crate) fn resolve_context_window(&self, model_id: &str) -> u64 {
        self.resolve_context_window_for(None, model_id)
    }

    pub(crate) fn resolve_context_window_for(
        &self,
        provider_override: Option<&str>,
        model_id: &str,
    ) -> u64 {
        let (desc, bare_model) = self.resolve_route_target(model_id, provider_override);
        if let Some(len) = self
            .resolve_cached_provider_model(desc, bare_model)
            .and_then(|m| m.context_length)
            .filter(|&n| n >= 4_096)
        {
            return len;
        }
        if let Some(len) = self
            .resolve_compact_model_meta_for(desc, bare_model)
            .and_then(|m| m.context_length)
            .filter(|&n| n >= 4_096)
        {
            return len;
        }
        DEFAULT_CONTEXT_WINDOW_FALLBACK
    }

    /// Returns `Some(true|false)` when `model_id` is hydrated in `cached_models` or compact metadata registry.
    fn resolve_supports_reasoning(&self, model_id: &str) -> Option<bool> {
        self.resolve_supports_reasoning_for(None, model_id)
    }

    fn resolve_supports_reasoning_for(
        &self,
        provider_override: Option<&str>,
        model_id: &str,
    ) -> Option<bool> {
        let (desc, bare_model) = self.resolve_route_target(model_id, provider_override);
        self.resolve_cached_provider_model(desc, bare_model)
            .map(|m| m.supports_reasoning)
            .or_else(|| {
                self.resolve_compact_model_meta_for(desc, bare_model)
                    .map(|m| m.supports_reasoning)
            })
    }

    fn resolve_max_output_tokens(&self, model_id: &str) -> Option<u32> {
        self.resolve_max_output_tokens_for(None, model_id)
    }

    pub(crate) fn resolve_max_output_tokens_for(
        &self,
        provider_override: Option<&str>,
        model_id: &str,
    ) -> Option<u32> {
        let (desc, bare_model) = self.resolve_route_target(model_id, provider_override);
        self.resolve_cached_provider_model(desc, bare_model)
            .and_then(|m| m.max_output_tokens)
            .and_then(|v| u32::try_from(v).ok())
            .or_else(|| {
                self.resolve_compact_model_meta_for(desc, bare_model)
                    .and_then(|m| m.max_output_tokens)
                    .and_then(|v| u32::try_from(v).ok())
            })
    }

    /// Resolves live `(prompt_price_per_m, completion_price_per_m)` from cached provider models
    /// or SQLite `models_dev_compact_v2` for the resolved target provider (zero hardcoded prices).
    fn resolve_model_pricing_for(
        &self,
        desc: &'static zenko_core::ProviderDescriptor,
        bare_model: &str,
    ) -> Option<(f64, f64)> {
        self.resolve_cached_provider_model(desc, bare_model)
            .and_then(|m| Some((m.prompt_price_per_m?, m.completion_price_per_m?)))
            .or_else(|| {
                let meta = self.resolve_compact_model_meta_for(desc, bare_model)?;
                Some((meta.prompt_price_per_m?, meta.completion_price_per_m?))
            })
    }

    /// Hydrates `usage.cost_usd` from live model pricing on the actual serving provider when the
    /// upstream omits `usage.cost` (MiniMax, OpenAI, DeepSeek, Gemini), preserving exact
    /// provider-billed cost whenever already populated (e.g. OpenRouter). Subscription OAuth &
    /// local-free serving providers always record `$0.00` API spend so plan usage never trips
    /// pay-per-token spend limits.
    pub(crate) fn hydrate_usage_cost_for(
        &self,
        provider_override: Option<&str>,
        model_id: &str,
        usage: &mut UsageStats,
    ) {
        if usage.cost_usd > 0.0 || (usage.prompt_tokens == 0 && usage.completion_tokens == 0) {
            return;
        }
        let (desc, bare_model) = self.resolve_route_target(model_id, provider_override);
        if desc.uses_oauth || desc.is_local_free {
            return;
        }
        let Some((prompt_pm, completion_pm)) = self.resolve_model_pricing_for(desc, bare_model) else {
            return;
        };
        let computed = compute_fallback_usage_cost(usage, prompt_pm, completion_pm);
        if computed > 0.0 {
            usage.cost_usd = computed;
        }
    }

    /// Computes a safe output-token ceiling so reasoning models (which share `max_tokens` across
    /// thinking + tool JSON + final text) are never starved by a legacy 4096 cap.
    fn effective_output_budget(&self, configured: u32, model_id: &str, orchestrated: bool) -> u32 {
        self.effective_output_budget_for_effort(configured, model_id, orchestrated, None)
    }

    fn effective_output_budget_for_effort(
        &self,
        configured: u32,
        model_id: &str,
        orchestrated: bool,
        effort: Option<ReasoningEffort>,
    ) -> u32 {
        let needs_reasoning_headroom = orchestrated
            || effort.is_some()
            || self.resolve_supports_reasoning_for(None, model_id) != Some(false);
        let base = match needs_reasoning_headroom {
            true => configured.max(ORCH_REASONING_MIN_MAX_TOKENS),
            false => configured,
        };
        let desired = match effort {
            Some(eff) => ((base as f64) * eff.budget_multiplier()).round().max(1024.0) as u32,
            None => base,
        };
        match self.resolve_max_output_tokens(model_id) {
            Some(model_cap) if model_cap >= configured => desired.min(model_cap),
            _ => desired,
        }
    }

    fn session_mutex(&self, session_id: &str) -> Arc<AsyncMutex<()>> {
        let mut map = match self.session_locks.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if map.len() > 256 {
            map.retain(|_, lock| Arc::strong_count(lock) > 1);
        }
        map.entry(session_id.to_string())
            .or_insert_with(|| Arc::new(AsyncMutex::new(())))
            .clone()
    }

    /// Per-goal async serialization lock preventing concurrent scheduler & manual `/run` races.
    pub fn goal_lock(&self, goal_id: &str) -> Arc<AsyncMutex<()>> {
        let mut map = match self.goal_locks.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if map.len() > 256 {
            map.retain(|_, lock| Arc::strong_count(lock) > 1);
        }
        map.entry(goal_id.to_string())
            .or_insert_with(|| Arc::new(AsyncMutex::new(())))
            .clone()
    }

    pub(crate) fn session_control(&self, session_id: &str) -> Arc<SessionControl> {
        let mut map = match self.session_controls.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        map.entry(session_id.to_string())
            .or_insert_with(|| Arc::new(SessionControl::default()))
            .clone()
    }

    pub(crate) fn snapshot_always_allowed(&self) -> HashSet<String> {
        self.always_allowed
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn is_session_running(&self, session_id: &str) -> bool {
        self.active_cancels
            .lock()
            .map(|m| m.contains_key(session_id))
            .unwrap_or(false)
    }

    fn is_monitoring_tool_active(&self, session_id: &str) -> bool {
        let ctrl_opt = self
            .session_controls
            .lock()
            .ok()
            .and_then(|map| map.get(session_id).cloned());
        let Some(ctrl) = ctrl_opt else {
            return false;
        };
        ctrl.active_tools
            .lock()
            .map(|map| {
                map.keys()
                    .any(|name| ORCH_MONITORING_TOOLS.contains(&name.as_str()))
            })
            .unwrap_or(false)
    }

    /// Deterministically resolves how an incoming prompt should be dispatched (`StartTurn`,
    /// `Steer`, or `Queue`) without any imperative `if/else` ladders.
    pub fn resolve_session_dispatch(
        &self,
        session_id: &str,
        requested: SendMode,
    ) -> AutoDispatchDecision {
        let is_running = self.is_session_running(session_id);
        match (requested, is_running) {
            (_, false) => AutoDispatchDecision::StartTurn,
            (SendMode::Interrupt, true) => AutoDispatchDecision::StartTurn,
            (SendMode::Steer, true) => AutoDispatchDecision::Steer,
            (SendMode::Queue, true) => AutoDispatchDecision::Queue,
            (SendMode::Auto, true) => resolve_auto_send_mode(SessionDispatchState {
                is_running: true,
                active_jobs: self.jobs.active_background_jobs_count_for_session(session_id),
                active_subagents: self.subagents.active_count_for_parent(session_id),
                is_monitoring_tool_active: self.is_monitoring_tool_active(session_id),
            }),
        }
    }

    pub fn active_sessions_count(&self) -> usize {
        self.active_cancels
            .lock()
            .map(|m| m.len())
            .unwrap_or(0)
    }

    /// Injects non-destructive steering guidance into an actively running session turn
    /// so it pivots cleanly at the next iteration boundary without cancelling in-flight work.
    /// If the session is paused on a pending HITL approval, steering immediately unblocks it.
    pub fn steer_session(&self, session_id: &str, text: &str) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() || !self.is_session_running(session_id) {
            return false;
        }
        let ctrl = self.session_control(session_id);
        if let Ok(mut q) = ctrl.steer_queue.lock() {
            q.push_back(trimmed.to_string());
        }
        self.emit(AgentEvent::SteeringAccepted {
            session_id: session_id.to_string(),
            preview: compact_preview(trimmed, STEERING_PREVIEW_CHARS),
        });

        let pending_ids: Vec<String> = self
            .pending_approvals
            .lock()
            .map(|map| {
                map.iter()
                    .filter(|(_, (sid, _))| sid == session_id)
                    .map(|(aid, _)| aid.clone())
                    .collect()
            })
            .unwrap_or_default();
        for aid in pending_ids {
            let _ = self.resolve_approval(&aid, ApprovalDecision::Deny, APPROVAL_RESOLVER_STEERED);
        }
        self.clarifications.unblock_for_steering(session_id, trimmed);
        true
    }

    /// Runs the deterministic Phase 2 triage classifier for any prompt (zero LLM tokens).
    pub fn triage_prompt(
        &self,
        prompt: &str,
        permission_mode: Option<PermissionMode>,
    ) -> TriageReport {
        let cfg = self.config();
        classify_turn(&TriageInput {
            prompt,
            prior_turn_errors: 0,
            permission_mode: permission_mode.unwrap_or(cfg.policy.mode),
            has_fast_model: !cfg.provider.fast_model.trim().is_empty(),
            has_plan_model: !cfg.provider.plan_model.trim().is_empty(),
        })
    }

    /// Hydrates session-scoped activated deferred tools from persisted `NOTE_KIND_DEFERRED_TOOLS`
    /// notes on the active branch and merges them with in-memory state.
    fn hydrate_activated_deferred(
        &self,
        session_id: &str,
        branch_events: &[SessionEvent],
    ) -> BTreeSet<String> {
        let demoted = self.economy_demoted_tools_for_session(session_id);
        let mut set = BTreeSet::new();
        for ev in branch_events {
            if ev.role == EventRole::System
                && ev.kind == EventKind::SystemNote
                && ev.content_json.get("note_kind").and_then(Value::as_str)
                    == Some(NOTE_KIND_DEFERRED_TOOLS)
                && let Some(arr) = ev.content_json.get("tools").and_then(Value::as_array) {
                    for name in arr.iter().filter_map(Value::as_str) {
                        if self.tools.is_deferred_or_demoted(name, &demoted) {
                            set.insert(name.to_string());
                        }
                    }
                }
        }
        if let Ok(mut map) = self.activated_deferred.lock() {
            let entry = map.entry(session_id.to_string()).or_default();
            entry.extend(set.iter().cloned());
            return entry.clone();
        }
        set
    }

    pub(crate) fn activate_deferred_tools(&self, session_id: &str, names: &[String]) -> Vec<String> {
        let demoted = self.economy_demoted_tools_for_session(session_id);
        let mut newly = Vec::new();
        if let Ok(mut map) = self.activated_deferred.lock() {
            let entry = map.entry(session_id.to_string()).or_default();
            for name in names {
                if self.tools.is_deferred_or_demoted(name, &demoted) && entry.insert(name.clone()) {
                    newly.push(name.clone());
                }
            }
        }
        newly
    }

    fn activated_deferred_for(&self, session_id: &str) -> BTreeSet<String> {
        self.activated_deferred
            .lock()
            .ok()
            .and_then(|map| map.get(session_id).cloned())
            .unwrap_or_default()
    }

    pub fn clear_session_deferred_tools(&self, session_id: &str) {
        if let Ok(mut map) = self.activated_deferred.lock() {
            map.remove(session_id);
        }
        if let Ok(mut snaps) = self.frozen_snapshots.lock() {
            snaps.remove(session_id);
        }
        if let Ok(mut ms) = self.frozen_micro_skills.lock() {
            ms.remove(session_id);
        }
        if let Ok(mut td) = self.frozen_tool_demotions.lock() {
            td.remove(session_id);
        }
        self.read_cache.clear_session(session_id);
        self.prefix_cache.clear_session(session_id);
        if let Ok(mut deltas) = self.memory_deltas.lock() {
            deltas.remove(session_id);
        }
        if let Ok(mut ctrls) = self.session_controls.lock() {
            ctrls.remove(session_id);
        }
    }

    /// Freezes a session's initial `WorkspaceSnapshot` at session boot (Hermes / Oh My Pi pattern)
    /// so mid-session `MEMORY.md` / `PROJECT_MEMORY.md` / Dream writes never bust active KV caches.
    fn frozen_snapshot_for_session(
        &self,
        session_id: &str,
        workspace_dir: &std::path::Path,
        cfg: &ZenkoConfig,
    ) -> Result<Arc<WorkspaceSnapshot>> {
        if let Ok(map) = self.frozen_snapshots.lock()
            && let Some((cached_ws, snap)) = map.get(session_id)
                && cached_ws == workspace_dir {
                    return Ok(snap.clone());
                }
        let scope = self.effective_session_scope(session_id);
        let active_zmode = self.effective_zmode(
            session_id,
            cfg,
            &self.store.get_active_branch(session_id).unwrap_or_default(),
        );
        let max_repo_rules_bytes = match active_zmode {
            zenko_core::ZMode::Ultra => zenko_core::MAX_REPO_RULES_BYTES_ULTRA,
            zenko_core::ZMode::High => zenko_core::MAX_REPO_RULES_BYTES_HIGH,
            zenko_core::ZMode::Balanced => zenko_core::MAX_REPO_RULES_BYTES_BALANCED,
            zenko_core::ZMode::Lite => zenko_core::MAX_REPO_RULES_BYTES,
        };
        let policy_flags = zenko_memory::SnapshotPolicyFlags {
            zpowers_enabled: scope.availability.zpowers_enabled && !scope.availability.is_subagent,
            ask_user_enabled: !scope.availability.is_subagent,
            web_search_enabled: scope.availability.web_search_enabled,
            max_repo_rules_bytes,
        };
        let zmode_skill_cap = zenko_core::find_zmode(active_zmode).skill_catalog_max_tokens;
        let mut effective_skills_cfg = cfg.skills.clone();
        effective_skills_cfg.catalog_max_tokens = match cfg.skills.catalog_max_tokens {
            0 => zmode_skill_cap,
            cap => cap.min(zmode_skill_cap),
        };
        let loaded = match workspace_dir == self.snapshots.workspace_dir() {
            true => self.snapshots.load_snapshot_with_policy_flags(
                cfg.context.auto_repo_rules,
                &effective_skills_cfg,
                policy_flags,
            )?,
            false => SnapshotManager::new(cfg.resolved_data_dir(), workspace_dir)
                .with_hub_dir(cfg.resolved_hub_dir())
                .load_snapshot_with_policy_flags(
                    cfg.context.auto_repo_rules,
                    &effective_skills_cfg,
                    policy_flags,
                )?,
        };
        let arc = Arc::new(loaded);
        if let Ok(mut map) = self.frozen_snapshots.lock() {
            if map.len() > 64 {
                let active_sids: HashSet<String> = self
                    .active_cancels
                    .lock()
                    .map(|m| m.keys().cloned().collect())
                    .unwrap_or_default();
                map.retain(|sid, _| active_sids.contains(sid));
                if map.len() > 64
                    && let Some(evict_key) = map
                        .keys()
                        .find(|k| k.as_str() != session_id && !active_sids.contains(k.as_str()))
                        .cloned()
                    {
                        map.remove(&evict_key);
                    }
            }
            map.insert(session_id.to_string(), (workspace_dir.to_path_buf(), arc.clone()));
        }
        Ok(arc)
    }

    /// Freezes initial active micro-skills per session so mid-session promotions never mutate
    /// Tier-1 `effective_system_prompt`; returns `(frozen_tier1_skills, newly_promoted_tail_skills)`.
    fn partition_session_micro_skills(
        &self,
        session_id: &str,
        live_skills: Vec<zenko_core::RepoMicroSkill>,
    ) -> (Vec<zenko_core::RepoMicroSkill>, Vec<zenko_core::RepoMicroSkill>) {
        let Ok(mut map) = self.frozen_micro_skills.lock() else {
            return (live_skills, Vec::new());
        };
        match map.get(session_id) {
            Some(frozen) => {
                let frozen_sigs: HashSet<&str> =
                    frozen.iter().map(|s| s.signature.as_str()).collect();
                let delta: Vec<zenko_core::RepoMicroSkill> = live_skills
                    .into_iter()
                    .filter(|s| !frozen_sigs.contains(s.signature.as_str()))
                    .collect();
                (frozen.clone(), delta)
            }
            None => {
                if map.len() > zenko_core::PREFIX_CACHE_MAX_SESSIONS
                    && let Some(evict_key) = map.keys().find(|k| k.as_str() != session_id).cloned()
                {
                    map.remove(&evict_key);
                }
                map.insert(session_id.to_string(), live_skills.clone());
                (live_skills, Vec::new())
            }
        }
    }

    pub fn record_memory_delta(&self, session_id: &str, note: String) {
        if let Ok(mut map) = self.memory_deltas.lock() {
            let list = map.entry(session_id.to_string()).or_default();
            if list.len() < 8 {
                list.push(note);
            }
        }
    }

    /// Surfaces a non-cache-breaking Tier-3 `<memory_delta>` to all sessions currently holding a
    /// frozen snapshot when persistent memory changes out-of-band (Dream or WebUI edit).
    pub fn broadcast_memory_delta(&self, note: String) {
        let sids: Vec<String> = self
            .frozen_snapshots
            .lock()
            .map(|m| m.keys().cloned().collect())
            .unwrap_or_default();
        if sids.is_empty() {
            return;
        }
        if let Ok(mut map) = self.memory_deltas.lock() {
            for sid in sids {
                let list = map.entry(sid).or_default();
                if list.len() < 8 {
                    list.push(note.clone());
                }
            }
        }
    }

    /// Emits `AgentEvent::SkillUpdated` and broadcasts a non-cache-breaking Tier-3 `<memory_delta>`
    /// so active sessions immediately learn about newly created, patched, approved, toggled, or
    /// rolled-back skills without invalidating frozen Tier-1/Tier-2 KV prefixes.
    pub fn notify_skill_updated(&self, slug: &str, action: &str, status: &str) {
        let uri = format!(
            "{}skills/{}",
            zenko_core::CONTEXT_URI_SCHEME,
            slug.trim().to_ascii_lowercase()
        );
        let _ = self.store.mark_tier_uri_and_ancestors_dirty(&uri);
        self.store.bump_graph_epoch();
        self.emit(AgentEvent::SkillUpdated {
            slug: slug.to_string(),
            action: action.to_string(),
            status: status.to_string(),
        });
        self.broadcast_memory_delta(format!(
            "Skill `{slug}` {action} (status={status}). Call `skill_view(\"{slug}\")` to inspect or load updated instructions."
        ));
    }

    /// Reads the live active skill list for `workspace_dir` honoring `cfg.skills` so Turn-N
    /// Tier-3 `<recommended_skills>` immediately reflects newly approved/toggled skills without
    /// mutating the frozen Tier-2 prefix.
    pub(crate) fn live_skills_for_workspace(
        &self,
        workspace_dir: &std::path::Path,
        cfg: &ZenkoConfig,
    ) -> Vec<zenko_memory::SkillDoc> {
        let res = match workspace_dir == self.snapshots.workspace_dir() {
            true => self.snapshots.list_skills_with_config(&cfg.skills),
            false => SnapshotManager::new(cfg.resolved_data_dir(), workspace_dir)
                .with_hub_dir(cfg.resolved_hub_dir())
                .list_skills_with_config(&cfg.skills),
        };
        res.unwrap_or_default()
    }

    /// Returns aggregated closed-loop Skill Health: SQLite telemetry, 5D observational lift,
    /// deterministic lint & declarative 0-100 quality scores, semantic overlap, code-vs-docs drift,
    /// zero-regex security reports, trigger replays, rejected-edit buffer, and pending proposals.
    pub fn skill_health_report(&self) -> Result<zenko_core::SkillHealthReport> {
        let cfg = self.config();
        let ws = self.snapshots.workspace_dir();
        let data_dir = cfg.resolved_data_dir();
        let cache_key = SkillHealthCacheKey {
            workspace_dir: ws.clone(),
            skill_fs_fingerprint: compute_skill_fs_fingerprint(&data_dir, &ws),
            skill_db_fingerprint: self.store.skill_health_db_fingerprint(),
            quality_min_score: cfg.skills.opt.quality_min_score,
            auto_split_threshold: cfg.skills.opt.auto_split_threshold_tokens,
            allow_workspace_overrides: cfg.skills.allow_workspace_overrides,
            workspace_policy: cfg.skills.workspace_policy,
        };
        if let Ok(guard) = self.skill_health_cache.lock()
            && let Some(ref cached) = *guard
            && cached.key == cache_key
        {
            return Ok((*cached.report).clone());
        }

        let skills = self.snapshots.list_skills_with_config(&cfg.skills)?;
        let known_tools: BTreeSet<String> = self
            .tools
            .specs()
            .into_iter()
            .map(|s| s.name)
            .collect();
        let overlap_report = zenko_memory::analyze_skill_catalog_overlap(&skills);
        let lint = zenko_memory::lint_all_skills_with_overlap(
            &skills,
            Some(&known_tools),
            Some(&overlap_report),
        );
        let mut lint_by_slug: HashMap<&str, Vec<zenko_core::SkillLintFinding>> = HashMap::new();
        for f in &lint {
            lint_by_slug
                .entry(f.slug.as_str())
                .or_default()
                .push(f.clone());
        }
        let telemetry = self.store.list_skill_telemetry().unwrap_or_default();
        let patch_proposals = self
            .store
            .list_skill_patch_proposals(true, 40)
            .unwrap_or_default();
        let scope = zenko_memory::project_scope_for_workspace(&ws);
        let domain_baseline = self.store.get_skill_lift_baseline(&scope).ok().flatten();
        let lift_summaries = crate::skill_lift::compute_skill_lift_summaries(
            &telemetry,
            &skills,
            domain_baseline.as_ref(),
        );
        let drift_audit =
            crate::skill_opt::audit_skill_freshness_and_drift(&self.snapshots, &cfg.skills, &ws);
        let conflict_map: HashMap<&str, &zenko_core::SkillConflictReport> = drift_audit
            .conflict_reports
            .iter()
            .map(|r| (r.slug.as_str(), r))
            .collect();
        let security_reports: Vec<zenko_core::SkillSecurityReport> = skills
            .iter()
            .map(|sk| {
                zenko_memory::scan_skill_security(
                    sk,
                    sk.source_dir.as_deref().map(std::path::Path::new),
                )
            })
            .collect();
        let quality_reports = skills
            .iter()
            .zip(security_reports.iter())
            .map(|(sk, sec)| {
                let findings = lint_by_slug
                    .get(sk.slug.as_str())
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                zenko_memory::score_skill_quality_with_precomputed(
                    sk,
                    findings,
                    sec,
                    conflict_map.get(sk.slug.as_str()).copied(),
                    cfg.skills.opt.quality_min_score,
                )
            })
            .collect();
        let trigger_replays = crate::skill_lift::evaluate_all_skill_trigger_contracts(&skills);
        let rejected_edits = self
            .store
            .list_rejected_skill_edits(None, zenko_core::SKILL_OPT_REJECTED_BUFFER_LIMIT)
            .unwrap_or_default();
        let report = zenko_core::SkillHealthReport {
            telemetry,
            lint,
            patch_proposals,
            lift_summaries,
            overlap: Some(overlap_report),
            quality_reports,
            conflict_reports: drift_audit.conflict_reports,
            rejected_edits,
            trigger_replays,
            security_reports,
        };
        if let Ok(mut guard) = self.skill_health_cache.lock() {
            *guard = Some(CachedSkillHealth {
                key: cache_key,
                report: Arc::new(report.clone()),
            });
        }
        Ok(report)
    }

    /// Resolves any unified `zenko://` context URI at progressive L0/L1/L2 tier.
    pub fn browse_context_uri(
        &self,
        uri: &str,
        tier: zenko_core::ContextTier,
    ) -> Result<zenko_core::ContextNodeView> {
        let cfg = self.config();
        zenko_memory::resolve_context_uri(&self.store, &self.snapshots, &cfg.skills, uri, tier)
    }

    fn get_or_build_knowledge_graph_cached(
        &self,
        domains: Option<std::collections::BTreeSet<zenko_core::KnowledgeNodeDomain>>,
        include_inferred: bool,
        include_orphans: bool,
        include_code: bool,
        max_nodes: usize,
    ) -> Result<CachedKnowledgeGraph> {
        let cfg = self.config();
        let data_dir = cfg.resolved_data_dir();
        let ws = self.snapshots.workspace_dir();
        let hub = self.snapshots.hub_dir();
        let db_epoch = self.store.graph_write_epoch();
        let fs_fingerprint = compute_kg_fs_fingerprint(&data_dir, &ws, &hub);
        let key = KnowledgeGraphCacheKey {
            workspace_dir: ws.clone(),
            db_epoch,
            fs_fingerprint,
            domains: domains.clone(),
            include_inferred,
            include_orphans,
            include_code,
            max_nodes,
        };
        if let Ok(guard) = self.kg_cache.lock()
            && let Some(ref cached) = *guard
            && cached.key == key
        {
            return Ok(cached.clone());
        }

        let (extra_nodes, extra_edges) = match include_code {
            true => zenko_tools::knowledge_graph_tool::extract_code_subsystem_graph_extras(&ws, 220),
            false => (Vec::new(), Vec::new()),
        };
        let snap = zenko_memory::knowledge_graph::build_unified_knowledge_graph(
            &self.store,
            &self.snapshots,
            &cfg.skills,
            zenko_memory::knowledge_graph::KnowledgeGraphBuildOptions {
                max_nodes,
                domains,
                include_inferred,
                include_orphans,
                extra_nodes,
                extra_edges,
            },
        )?;
        let report_md = zenko_memory::knowledge_graph::render_graph_report_markdown(&snap);
        let csr = zenko_memory::CsrKnowledgeGraph::from_snapshot(&snap);
        if key.domains.is_none() {
            let cache_dir = data_dir.join("cache");
            if std::fs::create_dir_all(&cache_dir).is_ok() {
                let zcsr_path = cache_dir.join(zenko_core::KG_ZCSR_CACHE_FILENAME);
                let tmp_path = cache_dir.join(format!("{}.tmp", zenko_core::KG_ZCSR_CACHE_FILENAME));
                let bytes = csr.to_compact_bytes();
                if std::fs::write(&tmp_path, &bytes).is_ok() {
                    let _ = std::fs::rename(&tmp_path, &zcsr_path);
                }
            }
        }
        let cached = CachedKnowledgeGraph {
            key,
            snapshot: Arc::new(snap),
            report_md: Arc::new(report_md),
            csr: Arc::new(csr),
            search_index: Arc::new(std::sync::OnceLock::new()),
        };
        if let Ok(mut guard) = self.kg_cache.lock() {
            *guard = Some(cached.clone());
        }
        Ok(cached)
    }

    /// Returns shared zero-clone `Arc` handles to the cached unified Knowledge Graph snapshot and
    /// `GRAPH_REPORT.md` briefing.
    pub fn get_knowledge_graph_snapshot_arc(
        &self,
        domains: Option<std::collections::BTreeSet<zenko_core::KnowledgeNodeDomain>>,
        include_inferred: bool,
        include_orphans: bool,
        include_code: bool,
        max_nodes: usize,
    ) -> Result<(Arc<zenko_core::KnowledgeGraphSnapshot>, Arc<String>)> {
        let cached = self.get_or_build_knowledge_graph_cached(
            domains,
            include_inferred,
            include_orphans,
            include_code,
            max_nodes,
        )?;
        Ok((cached.snapshot, cached.report_md))
    }

    /// Builds (or returns cached) unified Zenko Knowledge Graph (all 10 `zenko://` roots + optional
    /// live code subsystems from `arch_graph`) plus a Graphify-style `GRAPH_REPORT.md` briefing.
    /// Automatically invalidates on any SQLite write epoch or disk artifact mtime/count change,
    /// and persists compact `ZCSR` binary snapshots to `<data_dir>/cache/kg.zcsr`.
    pub fn build_knowledge_graph_snapshot(
        &self,
        domains: Option<std::collections::BTreeSet<zenko_core::KnowledgeNodeDomain>>,
        include_inferred: bool,
        include_orphans: bool,
        include_code: bool,
        max_nodes: usize,
    ) -> Result<(zenko_core::KnowledgeGraphSnapshot, String)> {
        let (snap, report) = self.get_knowledge_graph_snapshot_arc(
            domains,
            include_inferred,
            include_orphans,
            include_code,
            max_nodes,
        )?;
        Ok(((*snap).clone(), (*report).clone()))
    }

    /// Loads the latest persisted compact `ZCSR` binary graph snapshot from `<data_dir>/cache/kg.zcsr`.
    pub fn load_cached_zcsr_graph(&self) -> Option<zenko_memory::CsrKnowledgeGraph> {
        let zcsr_path = self
            .config()
            .resolved_data_dir()
            .join("cache")
            .join(zenko_core::KG_ZCSR_CACHE_FILENAME);
        let bytes = std::fs::read(zcsr_path).ok()?;
        zenko_memory::CsrKnowledgeGraph::from_compact_bytes(&bytes)
    }

    pub fn explain_knowledge_graph_node(
        &self,
        uri: &str,
        include_code: bool,
    ) -> Result<zenko_core::KnowledgeGraphExplainResult> {
        let cfg = self.config();
        let cached = self.get_or_build_knowledge_graph_cached(
            None,
            true,
            true,
            include_code,
            zenko_core::KNOWLEDGE_GRAPH_DEFAULT_MAX_NODES,
        )?;
        zenko_memory::knowledge_graph::explain_knowledge_node(
            &self.store,
            &self.snapshots,
            &cfg.skills,
            &cached.snapshot,
            uri,
        )
    }

    pub fn shortest_knowledge_graph_path(
        &self,
        from: &str,
        to: &str,
        include_code: bool,
    ) -> Result<zenko_core::KnowledgeGraphPathResult> {
        let cached = self.get_or_build_knowledge_graph_cached(
            None,
            true,
            true,
            include_code,
            zenko_core::KNOWLEDGE_GRAPH_DEFAULT_MAX_NODES,
        )?;
        Ok(zenko_memory::knowledge_graph::shortest_knowledge_path(
            &cached.snapshot,
            from,
            to,
        ))
    }

    pub fn query_knowledge_graph_nodes(
        &self,
        query: &str,
        domain: Option<zenko_core::KnowledgeNodeDomain>,
        limit: usize,
        include_code: bool,
    ) -> Result<zenko_core::KnowledgeGraphQueryResult> {
        let cached = self.get_or_build_knowledge_graph_cached(
            None,
            true,
            true,
            include_code,
            zenko_core::KNOWLEDGE_GRAPH_DEFAULT_MAX_NODES,
        )?;
        let index = cached
            .search_index
            .get_or_init(|| zenko_memory::KnowledgeGraphSearchIndex::build(&cached.snapshot));
        Ok(zenko_memory::knowledge_graph::query_knowledge_graph_indexed(
            &cached.snapshot,
            &cached.csr,
            index,
            query,
            domain,
            limit,
        ))
    }

    pub fn upsert_knowledge_graph_concept(
        &self,
        scope_opt: Option<&str>,
        title: &str,
        concept_kind: &str,
        summary: &str,
        why_exists: Option<&str>,
        parent_uri: Option<&str>,
    ) -> Result<String> {
        let proj_scope = zenko_memory::project_scope_for_workspace(&self.snapshots.workspace_dir());
        let scope = match scope_opt.map(str::trim) {
            Some("global") => zenko_core::MEMORY_SCOPE_GLOBAL.to_string(),
            Some("project") | None | Some("") => proj_scope,
            Some(custom) => custom.to_string(),
        };
        let secrets = self.vault.all_values();
        zenko_memory::knowledge_graph::upsert_knowledge_concept(
            &self.store,
            &scope,
            title,
            concept_kind,
            summary,
            why_exists,
            parent_uri,
            &[],
            None,
            &secrets,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_knowledge_graph_concept(
        &self,
        uri: &str,
        title: Option<&str>,
        concept_kind: Option<&str>,
        summary: Option<&str>,
        why_exists: Option<Option<&str>>,
        parent_uri: Option<Option<&str>>,
    ) -> Result<String> {
        let secrets = self.vault.all_values();
        zenko_memory::knowledge_graph::update_knowledge_concept(
            &self.store,
            uri,
            title,
            concept_kind,
            summary,
            why_exists,
            parent_uri,
            &secrets,
        )
    }

    pub fn delete_knowledge_graph_concept(&self, uri: &str) -> Result<bool> {
        zenko_memory::knowledge_graph::delete_knowledge_concept(&self.store, uri)
    }

    pub fn merge_knowledge_graph_concepts(
        &self,
        source_uri: &str,
        target_uri: &str,
    ) -> Result<(String, usize)> {
        let secrets = self.vault.all_values();
        zenko_memory::knowledge_graph::merge_knowledge_concepts(
            &self.store,
            source_uri,
            target_uri,
            &secrets,
        )
    }

    /// Runs best-first hierarchical cross-store retrieval across `zenko://` with trajectory receipts.
    pub fn retrieve_context_hierarchical(
        &self,
        query: &str,
        scope_uri: &str,
        mode: zenko_core::ContextRetrieveMode,
        limit: usize,
    ) -> Result<zenko_core::HierarchicalRetrievalResult> {
        let cfg = self.config();
        zenko_memory::hierarchical_retrieve(
            &self.store,
            &self.snapshots,
            &cfg.skills,
            query,
            scope_uri,
            mode,
            limit,
        )
    }

    /// Builds a token-budgeted greedy value-per-token context manifest for `scope_uri`.
    pub fn build_context_manifest(
        &self,
        scope_uri: &str,
        focus: Option<&str>,
        max_tokens: usize,
    ) -> Result<zenko_core::ContextManifest> {
        let cfg = self.config();
        zenko_memory::build_context_manifest(
            &self.store,
            &self.snapshots,
            &cfg.skills,
            scope_uri,
            focus,
            max_tokens,
        )
    }

    /// Upserts a rename-proof URI alias (`alias_uri -> canonical_uri`).
    pub fn upsert_context_alias(
        &self,
        alias_uri: &str,
        canonical_uri: &str,
        reason: &str,
    ) -> Result<zenko_core::ContextAlias> {
        self.store
            .upsert_context_alias(alias_uri, canonical_uri, reason)
    }

    /// Lists recorded URI aliases (optionally filtered to one canonical target).
    pub fn list_context_aliases(
        &self,
        canonical_uri: Option<&str>,
        limit: usize,
    ) -> Result<Vec<zenko_core::ContextAlias>> {
        self.store.list_context_aliases(canonical_uri, limit)
    }

    /// Lists closed-loop context outcome utility telemetry across `zenko://` URIs.
    pub fn list_context_outcomes(
        &self,
        limit: usize,
    ) -> Result<Vec<zenko_core::ContextOutcomeRecord>> {
        self.store.list_context_outcomes(limit)
    }

    /// Validates every executable command in a workflow DAG against `ExecPolicy` at authoring/approval time.
    pub fn validate_workflow_policy(&self, spec: &zenko_core::WorkflowSpec) -> Result<()> {
        let cfg = self.config();
        let _ = zenko_memory::validate_and_partition_workflow_waves(spec)?;
        for st in &spec.stages {
            match st.kind {
                zenko_core::WorkflowStageKind::Deterministic
                | zenko_core::WorkflowStageKind::VerifyGate => {
                    crate::policy::evaluate_verify_command_safety(&cfg.policy, &st.command)
                        .map_err(ZenkoError::PolicyDenied)?;
                }
                zenko_core::WorkflowStageKind::ParallelFanOut => {
                    for argv in &st.parallel_commands {
                        crate::policy::evaluate_verify_command_safety(&cfg.policy, argv)
                            .map_err(ZenkoError::PolicyDenied)?;
                    }
                }
                zenko_core::WorkflowStageKind::AgentLoop => {}
            }
        }
        Ok(())
    }

    /// Lists all declarative workflows honoring workspace trust policy paired with live telemetry.
    pub fn list_workflows(
        &self,
        workspace_override: Option<&Path>,
    ) -> Result<Vec<(zenko_core::WorkflowSpec, zenko_core::WorkflowTelemetry)>> {
        let cfg = self.config();
        let data_dir = cfg.resolved_data_dir();
        let ws = workspace_override
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let tel_map = self.store.workflow_telemetry_map().unwrap_or_default();
        Ok(zenko_memory::list_workflows_with_policy(
            &data_dir,
            &ws,
            cfg.skills.allow_workspace_overrides,
        )
        .into_iter()
        .map(|wf| {
            let tel = tel_map.get(&wf.slug).cloned().unwrap_or_else(|| {
                zenko_core::WorkflowTelemetry {
                    slug: wf.slug.clone(),
                    ..Default::default()
                }
            });
            (wf, tel)
        })
        .collect())
    }

    pub fn get_workflow(
        &self,
        workspace_override: Option<&Path>,
        slug: &str,
    ) -> Result<Option<(zenko_core::WorkflowSpec, zenko_core::WorkflowTelemetry)>> {
        let cfg = self.config();
        let data_dir = cfg.resolved_data_dir();
        let ws = workspace_override
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        Ok(zenko_memory::get_workflow_with_policy(
            &data_dir,
            &ws,
            slug,
            cfg.skills.allow_workspace_overrides,
        )
        .map(|wf| {
            let tel = self.store.workflow_telemetry_for(&wf.slug);
            (wf, tel)
        }))
    }

    /// Emits `AgentEvent::WorkflowUpdated` and broadcasts a non-cache-breaking Tier-3 `<memory_delta>`
    /// so active sessions, WebUI SSE, and Telegram owners immediately learn about workflow lifecycle updates.
    pub fn notify_workflow_updated(&self, slug: &str, action: &str, status: &str) {
        let uri = format!(
            "{}workflows/{}",
            zenko_core::CONTEXT_URI_SCHEME,
            slug.trim().to_ascii_lowercase()
        );
        let _ = self.store.mark_tier_uri_and_ancestors_dirty(&uri);
        self.store.bump_graph_epoch();
        self.emit(AgentEvent::WorkflowUpdated {
            slug: slug.to_string(),
            action: action.to_string(),
            status: status.to_string(),
        });
        self.broadcast_memory_delta(format!(
            "Workflow `zenko://workflows/{slug}` {action} (status={status})."
        ));
    }

    pub fn save_workflow(
        &self,
        workspace_override: Option<&Path>,
        spec: zenko_core::WorkflowSpec,
        workspace_scope: bool,
    ) -> Result<zenko_core::WorkflowSpec> {
        self.validate_workflow_policy(&spec)?;
        let cfg = self.config();
        let data_dir = cfg.resolved_data_dir();
        let ws = workspace_override
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let secrets = self.vault.all_values();
        let saved = zenko_memory::save_workflow(&data_dir, &ws, spec, workspace_scope, &secrets)?;
        if let Some(ref sid) = saved.stable_id {
            let _ = self.store.upsert_context_alias(
                &format!("{}{sid}", zenko_core::CONTEXT_ID_PREFIX),
                &format!("{}workflows/{}", zenko_core::CONTEXT_URI_SCHEME, saved.slug),
                "Workflow stable context ID",
            );
        }
        let action = match saved.author {
            SkillAuthor::Dream => "dream_propose",
            _ => "create",
        };
        self.notify_workflow_updated(&saved.slug, action, saved.status.as_str());
        Ok(saved)
    }

    pub fn patch_workflow(
        &self,
        workspace_override: Option<&Path>,
        slug: &str,
        patch: zenko_core::WorkflowPatchSpec,
    ) -> Result<(
        zenko_core::WorkflowSpec,
        Option<zenko_core::WorkflowVersionSnapshot>,
    )> {
        let cfg = self.config();
        let data_dir = cfg.resolved_data_dir();
        let ws = workspace_override
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let secrets = self.vault.all_values();
        let (saved, snap) = zenko_memory::patch_workflow(&data_dir, &ws, slug, patch, &secrets)?;
        if let Err(err) = self.validate_workflow_policy(&saved) {
            if let Some(ref prev) = snap {
                let _ = zenko_memory::rollback_workflow(&data_dir, &ws, &prev.id, &secrets);
            }
            return Err(err);
        }
        self.notify_workflow_updated(&saved.slug, "patch", saved.status.as_str());
        Ok((saved, snap))
    }

    pub fn set_workflow_status(
        &self,
        workspace_override: Option<&Path>,
        slug: &str,
        status: zenko_core::WorkflowStatus,
    ) -> Result<zenko_core::WorkflowSpec> {
        let cfg = self.config();
        let data_dir = cfg.resolved_data_dir();
        let ws = workspace_override
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        if status == zenko_core::WorkflowStatus::Active
            && let Some(candidate) = zenko_memory::get_workflow(&data_dir, &ws, slug)
        {
            self.validate_workflow_policy(&candidate)?;
        }
        let updated = zenko_memory::set_workflow_status(&data_dir, &ws, slug, status)?;
        self.notify_workflow_updated(&updated.slug, status.as_str(), updated.status.as_str());
        Ok(updated)
    }

    pub fn approve_workflow(
        &self,
        workspace_override: Option<&Path>,
        slug: &str,
    ) -> Result<zenko_core::WorkflowSpec> {
        self.set_workflow_status(workspace_override, slug, zenko_core::WorkflowStatus::Active)
    }

    pub fn list_workflow_snapshots(
        &self,
        slug: Option<&str>,
    ) -> Result<Vec<zenko_core::WorkflowVersionSnapshot>> {
        let data_dir = self.config().resolved_data_dir();
        zenko_memory::list_workflow_snapshots(&data_dir, slug)
    }

    pub fn rollback_workflow(
        &self,
        workspace_override: Option<&Path>,
        snapshot_id: &str,
    ) -> Result<zenko_core::WorkflowSpec> {
        let cfg = self.config();
        let data_dir = cfg.resolved_data_dir();
        let ws = workspace_override
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let secrets = self.vault.all_values();
        let restored = zenko_memory::rollback_workflow(&data_dir, &ws, snapshot_id, &secrets)?;
        self.validate_workflow_policy(&restored)?;
        self.notify_workflow_updated(&restored.slug, "rollback", restored.status.as_str());
        Ok(restored)
    }

    pub fn delete_workflow(
        &self,
        workspace_override: Option<&Path>,
        slug: &str,
    ) -> Result<bool> {
        let cfg = self.config();
        let data_dir = cfg.resolved_data_dir();
        let ws = workspace_override
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let deleted = zenko_memory::delete_workflow(&data_dir, &ws, slug)?;
        if deleted {
            let clean = zenko_memory::sanitize_workflow_slug(slug)
                .unwrap_or_else(|_| slug.trim().to_ascii_lowercase());
            let wf_uri = format!("{}workflows/{clean}", zenko_core::CONTEXT_URI_SCHEME);
            let _ = self.store.purge_context_uri(&wf_uri);
            self.notify_workflow_updated(&clean, "delete", "deleted");
        }
        Ok(deleted)
    }

    pub fn list_workflow_runs(
        &self,
        slug: Option<&str>,
        limit: usize,
    ) -> Result<Vec<zenko_core::WorkflowRunRecord>> {
        self.store.list_workflow_runs(slug, limit)
    }

    pub async fn run_workflow(
        self: &Arc<Self>,
        slug: &str,
        goal_override: Option<&str>,
        session_id: Option<&str>,
        workspace_override: Option<&Path>,
        resume_run_id: Option<&str>,
        cancel: CancellationToken,
    ) -> Result<zenko_core::WorkflowRunRecord> {
        let cfg = self.config();
        let ws = workspace_override
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        crate::workflows::execute_workflow(
            self,
            slug,
            goal_override,
            session_id,
            &ws,
            resume_run_id,
            cancel,
        )
        .await
    }

    /// Lists cross-store typed context relations (either touching `uri` or most recent).
    pub fn list_context_relations(
        &self,
        uri: Option<&str>,
        limit: usize,
    ) -> Result<Vec<zenko_core::ContextRelation>> {
        match uri.map(str::trim).filter(|s| !s.is_empty()) {
            Some(u) => self.store.list_context_relations_for_uri(u, limit),
            None => self.store.list_recent_context_relations(limit),
        }
    }

    /// Upserts a typed cross-store relation edge between two `zenko://` URIs.
    pub fn link_context_relation(
        &self,
        from_uri: &str,
        to_uri: &str,
        kind: zenko_core::ContextRelationKind,
        reason: &str,
        weight: Option<f64>,
    ) -> Result<zenko_core::ContextRelation> {
        self.store
            .upsert_context_relation(from_uri, to_uri, kind, reason, weight)
    }

    /// Deletes a cross-store relation edge between `from_uri` and `to_uri` (optionally scoped by kind).
    pub fn unlink_context_relation(
        &self,
        from_uri: &str,
        to_uri: &str,
        kind: Option<zenko_core::ContextRelationKind>,
    ) -> Result<bool> {
        self.store.delete_context_relation(from_uri, to_uri, kind)
    }

    /// Runs deterministic in-place memory consolidation (Union-Find over SimHash64 + Jaccard).
    pub fn consolidate_memories(
        &self,
        scope_filter: Option<&str>,
        dry_run: bool,
    ) -> Result<zenko_core::MemoryConsolidationReport> {
        let cfg = self.config();
        let proj_scope = project_scope_for_workspace(&cfg.resolved_workspace_dir());
        let (scope_opt, include_global) = match scope_filter
            .unwrap_or("current")
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "global" => (None, false),
            "project" => (Some(proj_scope.as_str()), false),
            "all" => (None, true),
            _ => (Some(proj_scope.as_str()), true),
        };
        self.store
            .consolidate_memories_in_place(scope_opt, include_global, dry_run)
    }

    /// Operator-approved application of a staged `SkillPatchProposal` (writes `.history/` backup,
    /// patches the skill safely, marks the proposal `applied`, and broadcasts live skill sync).
    pub fn apply_skill_patch_proposal(
        &self,
        proposal_id: &str,
    ) -> Result<(zenko_memory::SkillDoc, String)> {
        let Some(prop) = self.store.get_skill_patch_proposal(proposal_id)? else {
            return Err(ZenkoError::NotFound(format!(
                "skill patch proposal `{proposal_id}` not found"
            )));
        };
        if prop.status != zenko_core::SkillPatchProposalStatus::Pending {
            return Err(ZenkoError::Tool(format!(
                "skill patch proposal `{proposal_id}` is already {}",
                prop.status.as_str()
            )));
        }
        let cfg = self.config();
        let secrets = self.vault.all_values();
        let (doc, diff, backup_snap) = self.snapshots.patch_skill_with_secrets(
            &prop.slug,
            &prop.old_text,
            &prop.new_text,
            "dream_patch_apply",
            &secrets,
            cfg.skills.max_history_snapshots,
        )?;
        let _ = self.store.mark_skill_patch_applied_with_snapshot(
            proposal_id,
            backup_snap.as_ref().map(|s| s.id.as_str()),
        );
        let _ = self.store.record_skill_patch_baseline(&doc.slug);
        self.notify_skill_updated(&doc.slug, "patch_applied", doc.status.as_str());
        Ok((doc, diff))
    }

    /// Dismisses a pending `SkillPatchProposal` without mutating any skill file.
    pub fn dismiss_skill_patch_proposal(&self, proposal_id: &str) -> Result<bool> {
        let slug = self
            .store
            .get_skill_patch_proposal(proposal_id)?
            .map(|p| p.slug)
            .unwrap_or_default();
        let changed = self.store.set_skill_patch_proposal_status(
            proposal_id,
            zenko_core::SkillPatchProposalStatus::Dismissed,
        )?;
        if changed && !slug.is_empty() {
            self.emit(AgentEvent::SkillUpdated {
                slug,
                action: "patch_dismissed".into(),
                status: "dismissed".into(),
            });
        }
        Ok(changed)
    }

    fn drain_memory_deltas(&self, session_id: &str) -> Vec<String> {
        self.memory_deltas
            .lock()
            .ok()
            .and_then(|mut map| map.remove(session_id))
            .unwrap_or_default()
    }

    /// Computes live Phase-3 per-tier token usage, KV-cache hit %, Stage-A microcompaction
    /// savings, active Stage-B checkpoint, deferred tool stats, and spilled artifact count.
    pub async fn inspect_session_context(&self, session_id: &str) -> Result<ContextBreakdown> {
        let cfg = self.config();
        let session = self
            .store
            .get_session(session_id)?
            .ok_or_else(|| ZenkoError::NotFound(format!("session `{session_id}` not found")))?;
        let branch = self.store.get_active_branch(session_id)?;
        let workspace_dir = session
            .workspace_dir
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let repo_scope = project_scope_for_workspace(&workspace_dir);
        let snapshot = self.frozen_snapshot_for_session(session_id, &workspace_dir, &cfg)?;

        let (active_provider, active_model) = match session
            .model_override
            .clone()
            .filter(|m| !m.trim().is_empty())
        {
            Some(ov) => (None, ov),
            None => branch
                .iter()
                .rev()
                .find_map(|ev| {
                    let model = ev
                        .content_json
                        .get("model")
                        .and_then(Value::as_str)
                        .filter(|m| !m.trim().is_empty())?
                        .to_string();
                    let provider = ev
                        .content_json
                        .get("provider")
                        .and_then(Value::as_str)
                        .filter(|p| !p.trim().is_empty())
                        .map(String::from);
                    Some((provider, model))
                })
                .unwrap_or_else(|| (None, cfg.provider.lead_model.clone())),
        };
        let context_window =
            self.resolve_context_window_for(active_provider.as_deref(), &active_model);

        self.hydrate_session_prefix_cache(session_id);
        let scope = self.effective_session_scope(session_id);
        let economy_pruned_tools = match cfg.economy.enabled && cfg.economy.auto_tool_prune {
            true => self.store.list_pruned_tools(&repo_scope).unwrap_or_default(),
            false => BTreeSet::new(),
        };
        let effective_demotions = self
            .frozen_tool_demotions_for(session_id)
            .unwrap_or_else(|| economy_pruned_tools.clone());
        let active_micro_skills = match cfg.economy.enabled && cfg.economy.auto_micro_skills {
            true => self
                .frozen_micro_skills
                .lock()
                .ok()
                .and_then(|m| m.get(session_id).cloned())
                .unwrap_or_else(|| {
                    crate::economy::active_micro_skills_for_repo(&self.store, &repo_scope)
                }),
            false => Vec::new(),
        };
        let activated = match cfg.context.freeze_tool_schemas {
            true => BTreeSet::new(),
            false => self.hydrate_activated_deferred(session_id, &branch),
        };
        let active_specs = self.tools.specs_for_session_with_demotions(
            cfg.context.deferred_tool_loading,
            &activated,
            &effective_demotions,
            &scope.availability,
            |spec| scope.permits_spec(spec),
        );
        let (eager_tools_count, deferred_available_count) =
            self.tools.exposure_counts_with_demotions(
                &effective_demotions,
                &scope.availability,
                |spec| scope.permits_spec(spec),
            );
        let active_concise_mode = self.effective_concise_mode(session_id, &cfg, &branch);
        let style_yield = match self.has_explicit_concise_override(session_id, &branch) {
            true => None,
            false => snapshot.custom_prose_style_source.as_deref(),
        };
        let active_minimalism_mode = self.effective_minimalism_mode(session_id, &cfg, &branch);
        let active_zmode = self.effective_zmode(session_id, &cfg, &branch);
        let deferred_catalog = match cfg.context.deferred_tool_loading {
            true => self.tools.deferred_catalog_text_with_options(
                &effective_demotions,
                &scope.availability,
                zenko_core::find_zmode(active_zmode).compact_deferred_catalog,
                |spec| scope.permits_spec(spec),
            ),
            false => None,
        };
        let mut effective_sys = snapshot.compose_system_prompt(deferred_catalog.as_deref());
        if let Some(concise_block) = render_concise_prompt_block(
            active_concise_mode,
            cfg.context.auto_clarity,
            scope.availability.read_only,
            style_yield,
        ) {
            effective_sys.push_str("\n\n");
            effective_sys.push_str(&concise_block);
        }
        if let Some(econ_block) = render_economy_prompt_block(
            cfg.economy.enabled,
            self.can_scope_use_economy_tool(&scope),
            scope.availability.read_only,
        ) {
            effective_sys.push_str("\n\n");
            effective_sys.push_str(&econ_block);
        }
        if let Some(min_block) = render_minimalism_prompt_block(
            active_minimalism_mode,
            self.can_scope_use_minimalism_tool(&scope),
            scope.availability.read_only,
        ) {
            effective_sys.push_str("\n\n");
            effective_sys.push_str(&min_block);
        }
        if let Some(ms_block) = render_repo_micro_skills_block(&active_micro_skills) {
            effective_sys.push_str("\n\n");
            effective_sys.push_str(&ms_block);
        }
        let calibrated_bpt = self.prefix_cache.calibrated_bpt(session_id);
        let sys_tokens = estimate_text_tokens_calibrated(&effective_sys, calibrated_bpt);
        let tool_schema_tokens =
            estimate_tool_specs_tokens_calibrated(&active_specs, calibrated_bpt);
        let prefix_tokens = sys_tokens + tool_schema_tokens;
        let active_output_reserve =
            self.effective_output_budget(cfg.provider.max_tokens, &active_model, false);

        let ckpt_slice = slice_from_latest_checkpoint(&branch);
        let anchored_reminders = self.snapshot_anchored_reminders(session_id);
        let mut raw_messages = events_to_chat_messages_with_reminders(
            &ckpt_slice.kept_events,
            &active_model,
            &anchored_reminders,
        );
        if let Some(ref ckpt) = ckpt_slice.checkpoint {
            prepend_checkpoint_to_messages(&mut raw_messages, ckpt);
        }
        let proactive_window = effective_compaction_window(
            context_window,
            zenko_core::find_zmode(active_zmode).compaction_window_cap,
        );
        let held_cut = self.session_microcompact_cut(session_id);
        let (mc_messages, mc_stats) = match cfg.context.enabled {
            true => microcompact_messages_guarded(
                raw_messages,
                proactive_window,
                active_output_reserve,
                prefix_tokens,
                cfg.context.microcompact_trigger_ratio,
                cfg.context.compaction_trigger_ratio,
                calibrated_bpt,
                held_cut,
                true,
            ),
            false => (raw_messages, Default::default()),
        };

        let has_conversation_events = ckpt_slice
            .kept_events
            .iter()
            .any(|ev| matches!(ev.role, EventRole::User | EventRole::Assistant))
            || ckpt_slice.checkpoint.is_some();
        let last_turn_context_tokens = ckpt_slice
            .kept_events
            .iter()
            .rev()
            .find(|ev| ev.role == EventRole::Assistant && ev.tokens_in > 0)
            .map(|ev| ev.tokens_in.saturating_add(ev.tokens_out))
            .unwrap_or(0);
        let history_tokens = estimate_messages_tokens_calibrated(&mc_messages, calibrated_bpt);
        let total_tokens = prefix_tokens + history_tokens;
        let utilization_pct = match context_window > 0 {
            true => ((total_tokens as f64 / context_window as f64) * 1000.0).round() / 10.0,
            false => 0.0,
        };

        let (sum_in, sum_cache) = branch.iter().fold((0u64, 0u64), |(acc_in, acc_c), ev| {
            (acc_in + ev.tokens_in, acc_c + ev.cache_read_tokens)
        });
        let cache_hit_pct = match sum_in > 0 {
            true => ((sum_cache as f64 / sum_in as f64) * 1000.0).round() / 10.0,
            false => 0.0,
        };

        let spilled_artifacts_count =
            artifacts::count_session_artifacts(&cfg.resolved_data_dir(), session_id).await;
        let (live_rl_calls, live_rl_bytes, live_rl_tokens) = self.read_less_stats_for(session_id);
        let (persisted_rl_calls, persisted_rl_bytes, persisted_rl_tokens) =
            sum_persisted_read_less_stats(&branch);
        let read_less_calls_compressed = persisted_rl_calls.max(live_rl_calls);
        let read_less_bytes_saved = persisted_rl_bytes.max(live_rl_bytes);
        let read_less_tokens_saved = persisted_rl_tokens.max(live_rl_tokens);

        let econ_sum = self
            .store
            .summarize_economy_ledger(&repo_scope, cfg.economy.p90_multiplier)
            .unwrap_or_default();
        let code_metrics = self
            .store
            .get_repo_code_metrics(&repo_scope)
            .unwrap_or_default();

        let okf_concepts_count = match zenko_memory::okf::has_okf_discovery_dir(&workspace_dir) {
            true => zenko_memory::okf::scan_okf_catalog(&workspace_dir).len(),
            false => 0,
        };
        let prefix_eval = self.prefix_cache.last_evaluation(session_id);
        let session_vars_count = self
            .store
            .list_session_vars(session_id)
            .map(|v| v.len())
            .unwrap_or(0);

        Ok(ContextBreakdown {
            session_id: session_id.to_string(),
            model: active_model,
            context_window,
            total_tokens,
            utilization_pct,
            tier1_tokens: snapshot.tier1_tokens,
            tier1_hash: snapshot.tier1_hash.clone(),
            tier2_tokens: sys_tokens.saturating_sub(snapshot.tier1_tokens),
            repo_rules_loaded: snapshot.repo_rules_loaded.clone(),
            tool_schema_tokens,
            eager_tools_count,
            deferred_active_count: activated.len(),
            deferred_available_count,
            history_tokens,
            microcompacted_tools_count: mc_stats.compacted_tools,
            microcompacted_tokens_saved: mc_stats.tokens_saved,
            active_checkpoint_id: ckpt_slice.checkpoint_event_id,
            checkpoints_count: ckpt_slice.checkpoints_count,
            spilled_artifacts_count,
            cache_hit_pct,
            concise_mode: active_concise_mode,
            auto_clarity: cfg.context.auto_clarity,
            read_less_enabled: cfg.context.read_less,
            read_less_calls_compressed,
            read_less_bytes_saved,
            read_less_tokens_saved,
            economy_net_tokens_saved: econ_sum.net_tokens_saved,
            economy_active_micro_skills: econ_sum.active_micro_skills,
            economy_pruned_tools_count: econ_sum.pruned_tools_count,
            economy_p90_turn_calls: econ_sum.p90_turn_calls,
            minimalism_mode: active_minimalism_mode,
            economy_lines_added: code_metrics.lines_added,
            economy_lines_deleted: code_metrics.lines_deleted,
            zmode: active_zmode,
            zmode_customized: cfg.is_zmode_customized(),
            cache_stability_warnings: snapshot.cache_stability_warnings.clone(),
            scoped_rules_loaded: self.hydrate_loaded_scoped_rules(session_id, &branch),
            nested_repo_docs_count: snapshot.nested_repo_docs.len(),
            project_brain_pages_count: snapshot.project_brain_pages_count,
            hub_wiki_pages_count: snapshot.hub_wiki_pages_count,
            okf_concepts_count,
            prefix_cache_key: prefix_eval.as_ref().map(|e| e.prompt_cache_key.clone()),
            prefix_drift_reason: prefix_eval
                .as_ref()
                .map(|e| e.drift_reason)
                .unwrap_or_default(),
            prefix_hit_ratio_pct: prefix_eval.as_ref().map_or(0, |e| e.hit_ratio_pct),
            calibrated_bytes_per_token: (calibrated_bpt * 100.0).round() / 100.0,
            session_vars_count,
            microcompact_trigger_ratio: cfg.context.microcompact_trigger_ratio,
            compaction_trigger_ratio: cfg.context.compaction_trigger_ratio,
            proactive_compaction_window: proactive_window,
            has_conversation_events,
            last_turn_context_tokens,
        })
    }

    /// Computes granular per-tool / per-file token attribution hogs, budget growth forecast,
    /// SSA page-fault stats, hoisted volatile token count, and 2D IFC quarantine telemetry.
    pub async fn inspect_token_attribution_and_forecast(
        &self,
        session_id: &str,
        top_k: usize,
        upcoming_turns: usize,
    ) -> Result<zenko_core::ContextAttributionForecast> {
        let breakdown = self.inspect_session_context(session_id).await?;
        let branch = self.store.get_active_branch(session_id)?;
        let ckpt_slice = slice_from_latest_checkpoint(&branch);
        let bpt = self.prefix_cache.calibrated_bpt(session_id);

        // Map tool_call_id -> (tool_name, target_label) so tool results attribute cleanly to files/commands.
        let mut call_meta: HashMap<String, (String, String)> = HashMap::new();
        let mut agg: HashMap<(String, String), (usize, usize)> = HashMap::new();
        let mut user_exchanges = 0usize;

        for ev in &ckpt_slice.kept_events {
            match (ev.role, ev.kind) {
                (EventRole::User, EventKind::Message) => {
                    user_exchanges += 1;
                    let txt = ev
                        .content_json
                        .get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let toks = estimate_text_tokens_calibrated(txt, bpt);
                    let e = agg
                        .entry(("user_prompt".to_string(), "messages".to_string()))
                        .or_insert((0, 0));
                    e.0 += 1;
                    e.1 += toks;
                }
                (EventRole::Assistant, EventKind::ToolCall) => {
                    if let Some(calls) = ev.content_json.get("tool_calls").and_then(Value::as_array)
                    {
                        for tc in calls {
                            let id = tc.get("id").and_then(Value::as_str).unwrap_or("");
                            let name = tc.get("name").and_then(Value::as_str).unwrap_or("tool");
                            let args = tc.get("arguments").unwrap_or(&Value::Null);
                            let target = args
                                .get("path")
                                .or_else(|| args.get("file_path"))
                                .or_else(|| args.get("tool"))
                                .or_else(|| args.get("url"))
                                .or_else(|| args.get("command"))
                                .or_else(|| args.get("pattern"))
                                .and_then(Value::as_str)
                                .map(|s| compact_preview(s, 48))
                                .unwrap_or_else(|| "default".to_string());
                            if !id.is_empty() {
                                call_meta.insert(id.to_string(), (name.to_string(), target));
                            }
                        }
                    }
                }
                (EventRole::Tool, EventKind::ToolResult) => {
                    let tid = ev
                        .content_json
                        .get("tool_call_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let (tool_name, target) = call_meta.get(tid).cloned().unwrap_or_else(|| {
                        let name = ev
                            .content_json
                            .get("tool_name")
                            .and_then(Value::as_str)
                            .unwrap_or("tool")
                            .to_string();
                        (name, "output".to_string())
                    });
                    let content = ev
                        .content_json
                        .get("content")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let toks = estimate_text_tokens_calibrated(content, bpt);
                    let e = agg.entry((tool_name, target)).or_insert((0, 0));
                    e.0 += 1;
                    e.1 += toks;
                }
                _ => {}
            }
        }

        let denom = breakdown.total_tokens.max(1) as f64;
        let mut consumers: Vec<zenko_core::TokenAttributionEntry> = agg
            .into_iter()
            .map(|((tool_name, target), (calls, tokens))| {
                let label = format!("{tool_name}({target})");
                zenko_core::TokenAttributionEntry {
                    label,
                    tool_name,
                    target,
                    calls,
                    tokens,
                    share_pct: ((tokens as f64 / denom) * 1000.0).round() / 10.0,
                }
            })
            .collect();
        consumers.sort_by(|a, b| b.tokens.cmp(&a.tokens).then_with(|| a.label.cmp(&b.label)));
        consumers.truncate(top_k.clamp(1, 25));

        let usable = usable_input_window(
            breakdown.proactive_compaction_window,
            self.config().provider.max_tokens,
        );
        let stage_a_budget = ((usable as f64) * breakdown.microcompact_trigger_ratio) as usize;
        let stage_b_budget = ((usable as f64) * breakdown.compaction_trigger_ratio) as usize;
        let avg_per_exchange = (breakdown.history_tokens / user_exchanges.max(1)).max(250);
        let projected = breakdown
            .total_tokens
            .saturating_add(avg_per_exchange.saturating_mul(upcoming_turns));
        let turns_to_a = stage_a_budget
            .saturating_sub(breakdown.total_tokens)
            .div_ceil(avg_per_exchange);
        let turns_to_b = stage_b_budget
            .saturating_sub(breakdown.total_tokens)
            .div_ceil(avg_per_exchange);
        let (ssa_faults, ssa_refreshes, hoisted_volatile) =
            self.prefix_cache.ssa_and_hoist_stats(session_id);
        let (dtaci_safety_ratio, bocpd_changepoint_prob, bocpd_regime_shifted) =
            self.prefix_cache.control_math_telemetry(session_id);

        Ok(zenko_core::ContextAttributionForecast {
            session_id: session_id.to_string(),
            total_tokens: breakdown.total_tokens,
            context_window: breakdown.context_window,
            stage_a_budget_tokens: stage_a_budget,
            stage_b_budget_tokens: stage_b_budget,
            avg_tokens_per_exchange: avg_per_exchange,
            projected_tokens_after_horizon: projected,
            estimated_turns_until_stage_a: turns_to_a,
            estimated_turns_until_stage_b: turns_to_b,
            ssa_page_faults: ssa_faults,
            ssa_external_refreshes: ssa_refreshes,
            hoisted_volatile_tokens: hoisted_volatile,
            quarantined_outputs: self.session_quarantined_count(session_id),
            confidentiality_tier: self.session_confidentiality(session_id).as_str().to_string(),
            dtaci_safety_ratio,
            bocpd_changepoint_prob,
            bocpd_regime_shifted,
            top_consumers: consumers,
        })
    }

    /// Queues an immediate focused Stage-B checkpoint compaction on `session_id` via `pending_control`.
    pub async fn request_focused_compaction(
        &self,
        session_id: &str,
        focus_query: Option<&str>,
    ) -> Result<String> {
        let ctrl = self.session_control(session_id);
        let focus = focus_query
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from);
        if let Ok(mut slot) = ctrl.pending_control.lock() {
            let mut shift = slot.take().unwrap_or(PendingControlShift {
                posture: None,
                cognitive_tier: None,
                reasoning_effort: None,
                concise_mode: None,
                minimalism_mode: None,
                zmode: None,
                compact_context: true,
                compact_focus: focus.clone(),
                rationale: Some("Focused compaction requested via `context_inspect`".into()),
            });
            shift.compact_context = true;
            if focus.is_some() {
                shift.compact_focus = focus.clone();
            }
            *slot = Some(shift);
        }
        Ok(match focus {
            Some(q) => format!(
                "Queued focused Stage-B context compaction for next iteration (preserving `{q}`)."
            ),
            None => "Queued Stage-B context compaction for next iteration.".to_string(),
        })
    }

    pub fn pin_context_with_lease(
        &self,
        session_id: &str,
        target: &str,
        reason: &str,
        ttl_turns: Option<u64>,
    ) -> Result<zenko_core::ContextPinLease> {
        let ctrl = self.session_control(session_id);
        let turn = ctrl.session_turn_counter.load(Ordering::Relaxed);
        let effective_ttl = ttl_turns.or(Some(zenko_core::PIN_LEASE_DEFAULT_TTL_TURNS));
        let mut reg = ctrl
            .pin_leases
            .lock()
            .map_err(|_| ZenkoError::Config("pin_leases lock poisoned".into()))?;
        reg.pin(target, reason, turn, effective_ttl)
            .ok_or_else(|| ZenkoError::Tool("Pin target cannot be empty.".into()))
    }

    pub fn unpin_context(&self, session_id: &str, target: &str) -> Result<bool> {
        let ctrl = self.session_control(session_id);
        let mut reg = ctrl
            .pin_leases
            .lock()
            .map_err(|_| ZenkoError::Config("pin_leases lock poisoned".into()))?;
        Ok(reg.unpin(target))
    }

    pub fn list_context_pins(&self, session_id: &str) -> Vec<zenko_core::ContextPinLease> {
        let ctrl = self.session_control(session_id);
        ctrl.pin_leases
            .lock()
            .map(|r| r.active_pins())
            .unwrap_or_default()
    }

    pub(crate) fn advance_session_turn_and_expire_pins(&self, session_id: &str) -> u64 {
        let ctrl = self.session_control(session_id);
        let next_turn = ctrl
            .session_turn_counter
            .fetch_add(1, Ordering::AcqRel)
            .saturating_add(1);
        if let Ok(mut reg) = ctrl.pin_leases.lock() {
            let _ = reg.expire_leases(next_turn);
        }
        next_turn
    }

    pub(crate) fn active_pinned_targets(&self, session_id: &str) -> BTreeSet<String> {
        let ctrl = self.session_control(session_id);
        ctrl.pin_leases
            .lock()
            .map(|r| r.protected_targets())
            .unwrap_or_default()
    }

    /// Zero-LLM IterResearch Markovian Horizon Reset: compiles a deterministic
    /// `[MARKOV_STATE_CAPSULE]` checkpoint from SQLite session state (goal, file ledger,
    /// active pins, verified fix lessons, tasks, recent errors) without any LLM API call.
    pub async fn trigger_markov_horizon_reset(
        &self,
        session_id: &str,
        focus_note: Option<&str>,
    ) -> Result<String> {
        let branch = self.store.get_active_branch(session_id)?;
        let ckpt_slice = slice_from_latest_checkpoint(&branch);
        if ckpt_slice.kept_events.len() <= zenko_core::MARKOV_RESET_KEEP_RECENT_EVENTS {
            return Ok(format!(
                "Session `{session_id}` already has only {} active event(s); Markovian horizon reset not needed.",
                ckpt_slice.kept_events.len()
            ));
        }

        let keep_n = zenko_core::MARKOV_RESET_KEEP_RECENT_EVENTS;
        let split_at = ckpt_slice.kept_events.len().saturating_sub(keep_n);
        let first_kept_id = ckpt_slice
            .kept_events
            .get(split_at)
            .map(|e| e.id.clone())
            .unwrap_or_default();
        let file_ledger = crate::compaction::extract_compaction_file_ledger(
            &ckpt_slice.kept_events,
            ckpt_slice.checkpoint.as_ref().map(|c| &c.file_ledger),
        );
        let original_goal = ckpt_slice
            .checkpoint
            .as_ref()
            .and_then(|c| c.original_goal.clone())
            .or_else(|| {
                branch
                    .iter()
                    .find(|e| e.role == EventRole::User)
                    .and_then(|e| e.content_json.get("text").and_then(Value::as_str))
                    .map(|s| compact_preview(s, 360))
            })
            .unwrap_or_default();
        let active_pins = self.list_context_pins(session_id);
        let fix_lessons = self.prefix_cache.verified_fix_lessons(session_id);
        let pending_tasks = self
            .clarifications
            .list_session_tasks(session_id)
            .unwrap_or_default();
        let recent_errors: Vec<String> = ckpt_slice
            .kept_events
            .iter()
            .rev()
            .filter(|e| {
                e.role == EventRole::Tool
                    && e.content_json
                        .get("is_error")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
            })
            .filter_map(|e| {
                let tool = e
                    .content_json
                    .get("tool_name")
                    .and_then(Value::as_str)
                    .unwrap_or("tool");
                let text = e
                    .content_json
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
                Some(format!("`{tool}`: {}", compact_preview(line, 110)))
            })
            .take(5)
            .collect();

        let est_before: usize = ckpt_slice
            .kept_events
            .iter()
            .take(split_at)
            .map(|e| estimate_text_tokens(&e.content_json.to_string()))
            .sum();
        let payload = crate::compaction::build_markov_horizon_reset_checkpoint(
            &original_goal,
            &file_ledger,
            &active_pins,
            &fix_lessons,
            &pending_tasks,
            &recent_errors,
            focus_note,
            first_kept_id,
            split_at,
            est_before,
        );
        let head_id = branch.last().map(|e| e.id.as_str());
        let ckpt_json = serde_json::to_value(&payload).unwrap_or_else(|_| json!({}));
        let _ = self.store.append_event(
            session_id,
            head_id,
            EventRole::System,
            EventKind::CompactionCheckpoint,
            ckpt_json,
            &UsageStats::default(),
        )?;
        self.clear_session_output_dedup(session_id);
        self.clear_session_scoped_rules(session_id);
        self.clear_session_loaded_skills(session_id);
        self.set_session_microcompact_cut(session_id, 0);
        self.emit(AgentEvent::OrchestratorUpdated {
            session_id: session_id.to_string(),
            stage: zenko_core::ORCH_STAGE_MARKOV_RESET.into(),
            tier: zenko_core::ExecutionTier::Standard,
            detail: format!(
                "Zero-LLM Markovian horizon reset: compacted {} event(s) (~{} -> ~{} tok)",
                split_at, payload.estimated_tokens_before, payload.estimated_tokens_after
            ),
            model: None,
        });
        Ok(format!(
            "Markovian horizon reset complete (zero LLM calls): compacted {} event(s) into `[MARKOV_STATE_CAPSULE]` (~{} -> ~{} tok, {} pin(s), {} fix lesson(s), {} open task(s)).",
            split_at,
            payload.estimated_tokens_before,
            payload.estimated_tokens_after,
            active_pins.len(),
            fix_lessons.len(),
            pending_tasks
                .iter()
                .filter(|t| !matches!(t.status, SessionTaskStatus::Done | SessionTaskStatus::Failed))
                .count()
        ))
    }

    /// Exports a deterministic cross-session & subagent-safe structured handoff packet
    /// (`context_inspect(action="handoff")`), independent of `zpowers` mode.
    pub async fn export_universal_handoff_packet(
        &self,
        session_id: &str,
    ) -> Result<zenko_core::UniversalHandoffPacket> {
        let session = self
            .store
            .get_session(session_id)?
            .ok_or_else(|| ZenkoError::NotFound(format!("session `{session_id}` not found")))?;
        let branch = self.store.get_active_branch(session_id)?;
        let ckpt_slice = slice_from_latest_checkpoint(&branch);
        let file_ledger = crate::compaction::extract_compaction_file_ledger(
            &ckpt_slice.kept_events,
            ckpt_slice.checkpoint.as_ref().map(|c| &c.file_ledger),
        );
        let active_goal = ckpt_slice
            .checkpoint
            .as_ref()
            .and_then(|c| c.original_goal.clone())
            .or_else(|| {
                branch
                    .iter()
                    .find(|e| e.role == EventRole::User)
                    .and_then(|e| e.content_json.get("text").and_then(Value::as_str))
                    .map(|s| compact_preview(s, 360))
            })
            .unwrap_or_else(|| session.title.clone());
        let active_pins = self.list_context_pins(session_id);
        let verified_fix_lessons = self.prefix_cache.verified_fix_lessons(session_id);
        let unresolved_errors: Vec<String> = ckpt_slice
            .kept_events
            .iter()
            .rev()
            .take(12)
            .filter(|e| {
                e.role == EventRole::Tool
                    && e.content_json
                        .get("is_error")
                        .and_then(Value::as_bool)
                        .unwrap_or(false)
            })
            .filter_map(|e| {
                let tool = e
                    .content_json
                    .get("tool_name")
                    .and_then(Value::as_str)
                    .unwrap_or("tool");
                let text = e
                    .content_json
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
                Some(format!("`{tool}`: {}", compact_preview(line, 110)))
            })
            .take(5)
            .collect();
        let pending_tasks: Vec<String> = self
            .clarifications
            .list_session_tasks(session_id)
            .unwrap_or_default()
            .into_iter()
            .filter(|t| !matches!(t.status, SessionTaskStatus::Done | SessionTaskStatus::Failed))
            .take(16)
            .map(|t| format!("[{}] {}: {}", t.status.as_str(), t.id, t.title))
            .collect();
        let session_var_keys: Vec<String> = self
            .store
            .list_session_vars(session_id)
            .unwrap_or_default()
            .into_iter()
            .map(|v| v.key)
            .take(24)
            .collect();

        let mut md = format!(
            "# Zenko Universal Handoff Packet\n- Session: `{}` ({})\n- Branch Head: `{}`\n- Active Goal: {}\n",
            session.id,
            session.title,
            session.head_event_id.as_deref().unwrap_or("root"),
            active_goal
        );
        if !file_ledger.files_modified.is_empty() {
            md.push_str(&format!(
                "- Modified Files: {}\n",
                file_ledger.files_modified.join(", ")
            ));
        }
        if !file_ledger.files_read.is_empty() {
            md.push_str(&format!(
                "- Read Files: {}\n",
                file_ledger.files_read.join(", ")
            ));
        }
        if !active_pins.is_empty() {
            md.push_str("- Active Pin Leases:\n");
            for p in &active_pins {
                md.push_str(&format!("  - `{}` (x{}): {}\n", p.target, p.refcount, p.reason));
            }
        }
        if !verified_fix_lessons.is_empty() {
            md.push_str("- Verified Fix Lessons:\n");
            for l in &verified_fix_lessons {
                md.push_str(&format!("  - {l}\n"));
            }
        }
        if !pending_tasks.is_empty() {
            md.push_str("- Pending Tasks:\n");
            for t in &pending_tasks {
                md.push_str(&format!("  - {t}\n"));
            }
        }
        if !unresolved_errors.is_empty() {
            md.push_str("- Recent Unresolved Errors:\n");
            for e in &unresolved_errors {
                md.push_str(&format!("  - {e}\n"));
            }
        }
        if !session_var_keys.is_empty() {
            md.push_str(&format!("- Session Vars: {}\n", session_var_keys.join(", ")));
        }

        Ok(zenko_core::UniversalHandoffPacket {
            session_id: session.id,
            title: session.title,
            branch_head_id: session.head_event_id,
            active_goal,
            files_read: file_ledger.files_read,
            files_modified: file_ledger.files_modified,
            active_pins,
            verified_fix_lessons,
            unresolved_errors,
            pending_tasks,
            session_var_keys,
            markdown: md,
        })
    }

    /// Loads or deterministically provisions a persisted 32-byte key in SQLite `kv_state`
    /// (with Vault priority when available) for HMAC-SHA256 signing without hardcoding secrets.
    fn persisted_signing_key(&self, kv_key: &str) -> Vec<u8> {
        if let Ok(Some(v)) = self.vault.get(kv_key)
            && !v.trim().is_empty()
        {
            return v.as_bytes().to_vec();
        }
        if let Ok(Some(existing)) = self.store.get_kv(kv_key)
            && !existing.trim().is_empty()
        {
            return existing.into_bytes();
        }
        let generated = format!("{}{}", new_id(), new_id());
        let _ = self.store.set_kv(kv_key, &generated);
        generated.into_bytes()
    }

    /// Computes a deterministic per-session RFC 2104 HMAC-SHA256 `cache_salt` isolating KV cache
    /// slots across sessions on self-hosted OpenAI-compatible engines (CVE-2025-46570).
    pub(crate) fn session_kv_cache_salt(&self, session_id: &str, model_id: &str) -> String {
        let key = self.persisted_signing_key(zenko_core::CACHE_SALT_SIGNING_KEY_KV);
        zenko_core::compute_kv_cache_salt(&key, session_id, model_id)
    }

    /// Clears output deduplicators across all active sessions (used by 10-layer erasure).
    pub(crate) fn clear_all_output_dedups(&self) -> usize {
        let Ok(map) = self.session_controls.lock() else {
            return 0;
        };
        let mut count = 0usize;
        for ctrl in map.values() {
            if let Ok(mut dedup) = ctrl.output_dedup.lock() {
                dedup.clear();
                count = count.saturating_add(1);
            }
        }
        count
    }

    /// Executes Zenko's 10-layer semantic `ErasureCoordinator` (`dry_run` preview or live scrub),
    /// verifying zero residue and returning a Vault-HMAC signed `ErasureReceipt`.
    pub async fn forget_semantic(
        &self,
        session_id: &str,
        query: &str,
        reason: &str,
        dry_run: bool,
    ) -> Result<zenko_core::ErasureReceipt> {
        let cfg = self.config();
        let data_dir = cfg.resolved_data_dir();
        let workspace_dir = self.session_workspace_dir(session_id);
        let hub_dir = cfg.resolved_hub_dir();
        let signing_key = self.persisted_signing_key(zenko_core::ERASURE_SIGNING_KEY_KV);
        let ctx = crate::erasure::ErasureContext {
            store: &self.store,
            security_audit: &self.security_audit,
            data_dir: &data_dir,
            workspace_dir: &workspace_dir,
            hub_dir: &hub_dir,
            signing_key: &signing_key,
            session_id,
        };
        let receipt = crate::erasure::execute_ten_layer_erasure(
            &ctx,
            query,
            reason,
            dry_run,
            |q, is_dry| {
                let mut matched = 0usize;
                let mut scrubbed = 0usize;
                if let Ok(mut g) = self.glossary.lock() {
                    if is_dry {
                        let lower = q.trim().to_ascii_lowercase();
                        matched = matched.saturating_add(
                            g.links()
                                .iter()
                                .filter(|l| l.source.contains(&lower) || l.target.contains(&lower))
                                .count(),
                        );
                    } else {
                        let rem = g.remove_matching(q);
                        matched = matched.saturating_add(rem);
                        scrubbed = scrubbed.saturating_add(rem);
                        if rem > 0
                            && let Some(json) = g.to_json()
                        {
                            let _ = self.store.set_kv(zenko_core::GLOSSARY_KV_STATE_KEY, &json);
                        }
                    }
                }
                if !is_dry {
                    let pfx = self.prefix_cache.clear_all_sessions();
                    let rcache = self.read_cache.clear_all();
                    let dedup = self.clear_all_output_dedups();
                    let jargon = self.jargon_aligner.remove_matching_stems(q);
                    if let Ok(mut snaps) = self.frozen_snapshots.lock() {
                        snaps.clear();
                    }
                    let extra = pfx
                        .saturating_add(rcache)
                        .saturating_add(dedup)
                        .saturating_add(jargon);
                    matched = matched.saturating_add(extra);
                    scrubbed = scrubbed.saturating_add(extra);
                }
                crate::erasure::MemoryCacheScrubCounts { matched, scrubbed }
            },
        )?;
        if !dry_run {
            self.broadcast_memory_delta(format!(
                "10-layer semantic erasure completed (receipt `{}` · scrubbed={}).",
                receipt.receipt_id, receipt.total_scrubbed
            ));
        }
        Ok(receipt)
    }

    /// Registers a zero-embedding domain synonym/definition/relation edge in `GlossaryGraph`
    /// and persists it cleanly to SQLite `kv_state`.
    pub fn register_glossary_link(
        &self,
        source: &str,
        target: &str,
        kind: zenko_core::GlossaryLinkKind,
    ) -> Result<zenko_core::GlossaryLink> {
        let link = {
            let mut guard = self
                .glossary
                .lock()
                .map_err(|_| ZenkoError::Tool("glossary lock poisoned".into()))?;
            let added = guard.add_link(source, target, kind).ok_or_else(|| {
                ZenkoError::Tool("source and target must be non-empty distinct terms".into())
            })?;
            if let Some(json) = guard.to_json() {
                let _ = self.store.set_kv(zenko_core::GLOSSARY_KV_STATE_KEY, &json);
            }
            added
        };
        Ok(link)
    }

    /// Lists all active domain links in `GlossaryGraph`.
    pub fn list_glossary_links(&self) -> Vec<zenko_core::GlossaryLink> {
        self.glossary
            .lock()
            .map(|g| g.links())
            .unwrap_or_default()
    }

    /// Appends canonical Union-Find synonyms & 1-hop related terms from `GlossaryGraph` to `query`.
    pub fn expand_query_with_glossary(&self, query: &str) -> String {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        let terms: Vec<String> = self
            .glossary
            .lock()
            .map(|g| {
                g.expand_query_terms(trimmed, zenko_core::GLOSSARY_MAX_EXPANSIONS)
                    .into_iter()
                    .map(|(t, _)| t)
                    .collect()
            })
            .unwrap_or_default();
        match terms.is_empty() {
            true => trimmed.to_string(),
            false => format!("{trimmed} {}", terms.join(" ")),
        }
    }

    /// Runs the modular Context Retrieval Engine across Repo Project Brain, Personal Hub Wiki,
    /// OKF Knowledge Catalog, Scoped/Global SQLite Memories, and Progressive Skills.
    pub async fn retrieve_ranked_context(
        &self,
        session_id: &str,
        query: &str,
        limit: usize,
    ) -> Result<zenko_core::ContextRetrievalReport> {
        let cfg = self.config();
        let workspace_dir = self
            .store
            .get_session(session_id)
            .ok()
            .flatten()
            .and_then(|s| s.workspace_dir)
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let hub_dir = cfg.resolved_hub_dir();
        let data_dir = cfg.resolved_data_dir();
        let store = self.store.clone();
        let recent_turns: Vec<String> = self
            .store
            .get_active_branch(session_id)
            .unwrap_or_default()
            .into_iter()
            .filter(|ev| ev.role == zenko_core::EventRole::User)
            .filter_map(|ev| ev.content_json.get("text").and_then(Value::as_str).map(String::from))
            .rev()
            .take(zenko_core::QUERY_REWRITE_MAX_HISTORY_TURNS)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();
        let q = self.expand_query_with_glossary(query);
        tokio::task::spawn_blocking(move || {
            let mgr = SnapshotManager::new(&data_dir, &workspace_dir).with_hub_dir(&hub_dir);
            crate::context_engine::retrieve_ranked_context_with_history(
                &store,
                &mgr,
                &workspace_dir,
                &hub_dir,
                &q,
                &recent_turns,
                limit,
            )
        })
        .await
        .map_err(|e| ZenkoError::Tool(format!("context retrieval worker failed: {e}")))
    }

    pub fn resolve_repo_scope(&self, workspace_dir: Option<&Path>) -> String {
        let cfg = self.config();
        let ws = workspace_dir
            .map(Path::to_path_buf)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        project_scope_for_workspace(&ws)
    }

    pub(crate) fn session_workspace_dir(&self, session_id: &str) -> PathBuf {
        let cfg = self.config();
        self.store
            .get_session(session_id)
            .ok()
            .flatten()
            .and_then(|s| s.workspace_dir)
            .map(|w| w.trim().to_string())
            .filter(|w| !w.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir())
    }

    pub(crate) fn resolve_zpowers_root_session_id(&self, session_id: &str) -> String {
        let mut cur = session_id.to_string();
        let mut seen = HashSet::new();
        seen.insert(cur.clone());
        while let Ok(Some(sess)) = self.store.get_session(&cur) {
            let Some(parent) = sess.parent_session_id.filter(|p| !p.trim().is_empty()) else {
                break;
            };
            if !seen.insert(parent.clone()) {
                break;
            }
            cur = parent;
        }
        cur
    }

    pub fn cleanup_session_zpowers(&self, session_id: &str) {
        let ws = self.session_workspace_dir(session_id);
        let _ = crate::zpowers::remove_session_workspace(&ws, session_id);
    }

    pub fn inspect_session_zpowers(
        &self,
        session_id: &str,
        include_content: bool,
    ) -> Result<zenko_core::ZPowersSessionView> {
        let cfg = self.config();
        let _ = self
            .store
            .get_session(session_id)?
            .ok_or_else(|| ZenkoError::NotFound(format!("session `{session_id}` not found")))?;
        let root_sid = self.resolve_zpowers_root_session_id(session_id);
        let ws = self.session_workspace_dir(&root_sid);
        Ok(crate::zpowers::inspect_session_zpowers(
            &ws,
            &root_sid,
            cfg.orchestrator.zpowers.mode,
            include_content,
        ))
    }

    async fn capture_review_git_diff(workspace_dir: &Path) -> String {
        let mut cmd = tokio::process::Command::new("git");
        cmd.args(["diff", "HEAD"])
            .current_dir(workspace_dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        cmd.env("GIT_TERMINAL_PROMPT", "0");
        let diff_out = match cmd.output().await {
            Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).to_string(),
            _ => String::new(),
        };
        let mut st_cmd = tokio::process::Command::new("git");
        st_cmd
            .args(["status", "--short"])
            .current_dir(workspace_dir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        st_cmd.env("GIT_TERMINAL_PROMPT", "0");
        let status_out = match st_cmd.output().await {
            Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).to_string(),
            _ => String::new(),
        };
        let combined = match (status_out.trim().is_empty(), diff_out.trim().is_empty()) {
            (true, true) => "(No uncommitted git changes detected.)".to_string(),
            (false, true) => format!("Git status:\n{}", status_out.trim()),
            (true, false) => diff_out,
            (false, false) => format!("Git status:\n{}\n\nGit diff HEAD:\n{}", status_out.trim(), diff_out),
        };
        compact_preview(&combined, zenko_core::ZPOWERS_REVIEW_DIFF_MAX_CHARS)
    }

    pub async fn execute_zpowers_action(
        self: &Arc<Self>,
        ctx: &ToolContext,
        req: zenko_core::ZPowersActionRequest,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let cfg = self.config();
        let zp_cfg = &cfg.orchestrator.zpowers;
        let root_sid = self.resolve_zpowers_root_session_id(&ctx.session_id);
        let ws = match root_sid == ctx.session_id {
            true => ctx.workspace_dir.clone(),
            false => self.session_workspace_dir(&root_sid),
        };
        let (title, parent_id) = self
            .store
            .get_session(&root_sid)
            .ok()
            .flatten()
            .map(|s| (s.title, s.parent_session_id))
            .unwrap_or_else(|| (String::new(), None));

        match req.action {
            zenko_core::ZPowersAction::Status => {
                let view = crate::zpowers::inspect_session_zpowers(
                    &ws,
                    &root_sid,
                    zp_cfg.mode,
                    req.include_content,
                );
                let out = serde_json::to_string_pretty(&view)
                    .unwrap_or_else(|_| format!("ZPowers phase={}", view.state.phase.as_str()));
                Ok(ToolOutput::ok(out))
            }
            zenko_core::ZPowersAction::WriteSpec => {
                let content = req.content.as_deref().unwrap_or("");
                let (path, state) = crate::zpowers::write_spec_doc(
                    &ws,
                    &root_sid,
                    &title,
                    parent_id.as_deref(),
                    req.title.as_deref(),
                    content,
                    zp_cfg,
                )?;
                let rel = path
                    .strip_prefix(&ws)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| path.display().to_string());
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: root_sid,
                    stage: zenko_core::ORCH_STAGE_ZPOWERS.into(),
                    tier: zenko_core::ExecutionTier::Orchestrated,
                    detail: format!("Recorded design spec -> `{rel}` (phase={})", state.phase.as_str()),
                    model: None,
                });
                Ok(ToolOutput::ok(format!("Saved ZPowers spec to `{rel}`.")))
            }
            zenko_core::ZPowersAction::WritePlan => {
                let content = req.content.as_deref().unwrap_or("");
                let (path, state) = crate::zpowers::write_plan_doc(
                    &ws,
                    &root_sid,
                    &title,
                    parent_id.as_deref(),
                    req.title.as_deref(),
                    content,
                    zp_cfg,
                )?;
                let mut parsed_tasks = crate::zpowers::parse_markdown_plan_tasks(&root_sid, content);
                let (synced_count, synced_dag_block) = match !parsed_tasks.is_empty()
                    && crate::orchestrator::validate_and_normalize_session_tasks(&mut parsed_tasks)
                        .is_ok()
                    && self
                        .store
                        .replace_session_tasks(&root_sid, &parsed_tasks)
                        .is_ok()
                {
                    true => {
                        let count = parsed_tasks.len();
                        let dag_block = format_session_tasks_prompt_block(&parsed_tasks);
                        self.emit(AgentEvent::SessionTasksUpdated {
                            session_id: root_sid.clone(),
                            tasks: parsed_tasks,
                        });
                        (count, dag_block)
                    }
                    false => (0, None),
                };
                let rel = path
                    .strip_prefix(&ws)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| path.display().to_string());
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: root_sid,
                    stage: zenko_core::ORCH_STAGE_ZPOWERS.into(),
                    tier: zenko_core::ExecutionTier::Orchestrated,
                    detail: format!(
                        "Recorded implementation plan -> `{rel}` ({synced_count} live todo(s), phase={})",
                        state.phase.as_str()
                    ),
                    model: None,
                });
                Ok(ToolOutput::ok(match (synced_count > 0, synced_dag_block) {
                    (true, Some(dag)) => format!(
                        "Saved ZPowers plan to `{rel}` and synced {synced_count} sequential 1-by-1 live todo(s) to the session Task DAG.\n{dag}"
                    ),
                    (true, None) => format!(
                        "Saved ZPowers plan to `{rel}` and synced {synced_count} live todo item(s) to the session Task DAG."
                    ),
                    (false, _) => format!("Saved ZPowers plan to `{rel}`."),
                }))
            }
            zenko_core::ZPowersAction::LogDebug => {
                let hyp = req.hypothesis.as_deref().unwrap_or("");
                let ev = req.evidence.as_deref().unwrap_or("");
                let out_txt = req.outcome.as_deref().unwrap_or("investigating");
                let (path, state) = crate::zpowers::log_debug_entry(
                    &ws,
                    &root_sid,
                    &title,
                    parent_id.as_deref(),
                    hyp,
                    ev,
                    out_txt,
                    false,
                    zp_cfg,
                )?;
                let rel = path
                    .strip_prefix(&ws)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| path.display().to_string());
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: root_sid,
                    stage: zenko_core::ORCH_STAGE_ZPOWERS.into(),
                    tier: zenko_core::ExecutionTier::Standard,
                    detail: format!(
                        "Logged debug hypothesis -> `{rel}` (strikes={}/{})",
                        state.debug_strikes, zp_cfg.debug_strike_limit
                    ),
                    model: None,
                });
                Ok(ToolOutput::ok(format!(
                    "Logged systematic debugging entry to `{rel}` (strikes={}/{}).",
                    state.debug_strikes, zp_cfg.debug_strike_limit
                )))
            }
            zenko_core::ZPowersAction::RecordReview => {
                let stage = req.stage.ok_or_else(|| {
                    ZenkoError::Tool("`stage` (`spec` or `quality`) is required for `record_review`".into())
                })?;
                let verdict = req.verdict.ok_or_else(|| {
                    ZenkoError::Tool(
                        "`verdict` (`approved`, `changes_requested`, or `blocked`) is required for `record_review`"
                            .into(),
                    )
                })?;
                let summary = req.summary.as_deref().or(req.content.as_deref()).unwrap_or("");
                let (path, receipt, _state) = crate::zpowers::record_review(
                    &ws,
                    &root_sid,
                    &title,
                    parent_id.as_deref(),
                    stage,
                    verdict,
                    summary,
                    &req.findings,
                    zp_cfg,
                )?;
                let rel = path
                    .strip_prefix(&ws)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| path.display().to_string());
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: root_sid,
                    stage: zenko_core::ORCH_STAGE_ZPOWERS.into(),
                    tier: zenko_core::ExecutionTier::Orchestrated,
                    detail: format!(
                        "Review #{} ({}) -> {} (`{rel}`)",
                        receipt.number,
                        receipt.stage.as_str(),
                        receipt.verdict.as_str()
                    ),
                    model: None,
                });
                Ok(ToolOutput::ok(format!(
                    "Recorded {} review #{} ({}) to `{rel}`.",
                    receipt.stage.as_str(),
                    receipt.number,
                    receipt.verdict.as_str()
                )))
            }
            zenko_core::ZPowersAction::RunReview => {
                if ctx.session_id != root_sid {
                    return Ok(ToolOutput::err(
                        "`zpowers(action=\"run_review\")` must be invoked by the root orchestrator; subagents should use `record_review`.",
                    ));
                }
                if cancel.is_cancelled() {
                    return Err(ZenkoError::Cancelled);
                }
                let zp_dir = crate::zpowers::zpowers_dir(&ws, &root_sid);
                let spec_txt = std::fs::read_to_string(zp_dir.join(zenko_core::ZPOWERS_SPEC_FILE))
                    .ok()
                    .map(|s| compact_preview(&s, zenko_core::ZPOWERS_REVIEW_CONTEXT_MAX_CHARS))
                    .unwrap_or_default();
                let plan_txt = std::fs::read_to_string(zp_dir.join(zenko_core::ZPOWERS_PLAN_FILE))
                    .ok()
                    .map(|s| compact_preview(&s, zenko_core::ZPOWERS_REVIEW_CONTEXT_MAX_CHARS))
                    .unwrap_or_default();
                let diff_txt = Self::capture_review_git_diff(&ws).await;
                let stages: Vec<zenko_core::ZPowersReviewStage> = match req.stage {
                    Some(s) => vec![s],
                    None => vec![
                        zenko_core::ZPowersReviewStage::Spec,
                        zenko_core::ZPowersReviewStage::Quality,
                    ],
                };

                let mut stage_summaries: Vec<String> = Vec::with_capacity(stages.len());
                for stage in stages {
                    if cancel.is_cancelled() {
                        return Err(ZenkoError::Cancelled);
                    }
                    let goal = match stage {
                        zenko_core::ZPowersReviewStage::Spec => {
                            zenko_core::ZPOWERS_REVIEW_PROMPT_SPEC.to_string()
                        }
                        zenko_core::ZPowersReviewStage::Quality => {
                            zenko_core::ZPOWERS_REVIEW_PROMPT_QUALITY.to_string()
                        }
                    };
                    let mut context_parts: Vec<String> = Vec::new();
                    if !spec_txt.is_empty() {
                        context_parts.push(format!("=== Session Spec (`spec.md`) ===\n{spec_txt}"));
                    }
                    if !plan_txt.is_empty() {
                        context_parts.push(format!("=== Session Plan (`plan.md`) ===\n{plan_txt}"));
                    }
                    if let Some(ref extra) = req.summary
                        && !extra.trim().is_empty()
                    {
                        context_parts.push(format!("=== Review Focus ===\n{}", extra.trim()));
                    }
                    context_parts.push(format!("=== Live Workspace Diff ===\n{diff_txt}"));

                    let spawn_req = SubagentSpawnRequest {
                        parent_session_id: root_sid.clone(),
                        role: zenko_core::ZPOWERS_REVIEW_ROLE_ID.to_string(),
                        goal,
                        context: Some(context_parts.join("\n\n")),
                        run_in_background: false,
                        workspace_mode: Some(SubagentWorkspaceMode::Inherit),
                        output_schema: None,
                        model_override: None,
                        fork_context: false,
                        include_uncommitted: false,
                        max_duration_secs: None,
                        max_cost_usd: None,
                        custom_directive: None,
                        cognitive_tier: None,
                        read_only: Some(true),
                        tool_subset: Vec::new(),
                        resource_scope: zenko_core::ResourceScope::default(),
                    };
                    let rec = self.subagents.spawn_agent(self, spawn_req).await?;
                    let raw_report = rec
                        .summary
                        .unwrap_or_else(|| "Reviewer subagent returned no summary.".to_string());
                    let verdict = crate::zpowers::parse_review_verdict_from_report(&raw_report);
                    let findings = crate::zpowers::extract_review_findings(&raw_report);
                    let (path, receipt, _state) = crate::zpowers::record_review(
                        &ws,
                        &root_sid,
                        &title,
                        parent_id.as_deref(),
                        stage,
                        verdict,
                        &raw_report,
                        &findings,
                        zp_cfg,
                    )?;
                    let rel = path
                        .strip_prefix(&ws)
                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                        .unwrap_or_else(|_| path.display().to_string());
                    self.emit(AgentEvent::OrchestratorUpdated {
                        session_id: root_sid.clone(),
                        stage: zenko_core::ORCH_STAGE_ZPOWERS.into(),
                        tier: zenko_core::ExecutionTier::Orchestrated,
                        detail: format!(
                            "Independent {} review #{} -> {} (`{rel}`)",
                            receipt.stage.as_str(),
                            receipt.number,
                            receipt.verdict.as_str()
                        ),
                        model: None,
                    });
                    stage_summaries.push(format!(
                        "- Stage `{}` (#{} -> `{}` saved at `{rel}`): {}",
                        receipt.stage.as_str(),
                        receipt.number,
                        receipt.verdict.as_str(),
                        compact_preview(&raw_report, 420)
                    ));
                    if verdict == zenko_core::ZPowersReviewVerdict::Blocked {
                        break;
                    }
                }
                Ok(ToolOutput::ok(format!(
                    "Completed independent fresh-subagent ZPowers review:\n{}",
                    stage_summaries.join("\n")
                )))
            }
            zenko_core::ZPowersAction::WriteWalkthrough => {
                let summary = req.summary.as_deref().or(req.content.as_deref()).unwrap_or("");
                let (path, _state) = crate::zpowers::write_walkthrough(
                    &ws,
                    &root_sid,
                    &title,
                    parent_id.as_deref(),
                    req.title.as_deref(),
                    summary,
                    &req.files_changed,
                    &req.verification,
                    &req.next_steps,
                    zp_cfg,
                )?;
                let rel = path
                    .strip_prefix(&ws)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| path.display().to_string());
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: root_sid,
                    stage: zenko_core::ORCH_STAGE_ZPOWERS.into(),
                    tier: zenko_core::ExecutionTier::Orchestrated,
                    detail: format!("Recorded final walkthrough -> `{rel}`"),
                    model: None,
                });
                Ok(ToolOutput::ok(format!("Saved ZPowers walkthrough to `{rel}`.")))
            }
            zenko_core::ZPowersAction::FastTrack => {
                let reason = req.reason.as_deref().unwrap_or("");
                let state = crate::zpowers::record_fast_track(
                    &ws,
                    &root_sid,
                    &title,
                    parent_id.as_deref(),
                    reason,
                    zp_cfg,
                )?;
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: root_sid,
                    stage: zenko_core::ORCH_STAGE_ZPOWERS.into(),
                    tier: zenko_core::ExecutionTier::Instant,
                    detail: format!(
                        "Fast-track approved: {}",
                        state.fast_track_reason.as_deref().unwrap_or(reason)
                    ),
                    model: None,
                });
                Ok(ToolOutput::ok(format!(
                    "ZPowers fast-track recorded ({}). Plan-first gate unlocked for this session.",
                    state.fast_track_reason.as_deref().unwrap_or(reason)
                )))
            }
            zenko_core::ZPowersAction::Promote => {
                let doc_name = req.doc_name.as_deref().ok_or_else(|| {
                    ZenkoError::Tool("`doc_name` is required for `promote`".into())
                })?;
                let dest_path = req.dest_path.as_deref().ok_or_else(|| {
                    ZenkoError::Tool("`dest_path` is required for `promote`".into())
                })?;
                let promoted = crate::zpowers::promote_doc(&ws, &root_sid, doc_name, dest_path)?;
                let rel = promoted
                    .strip_prefix(&ws)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| promoted.display().to_string());
                Ok(ToolOutput::ok(format!(
                    "Promoted ZPowers `{doc_name}` to tracked `{rel}`."
                )))
            }
            zenko_core::ZPowersAction::Handoff => {
                let branch = self.store.get_active_branch(&root_sid).unwrap_or_default();
                let ckpt = slice_from_latest_checkpoint(&branch);
                let goal = branch
                    .iter()
                    .find(|ev| ev.role == EventRole::User && ev.kind == EventKind::Message)
                    .and_then(|ev| ev.content_json.get("text").and_then(Value::as_str))
                    .map(|s| compact_preview(s, 360))
                    .unwrap_or_else(|| title.clone());
                let event_refs: Vec<&SessionEvent> = branch.iter().collect();
                let ledger = crate::compaction::extract_compaction_file_ledger(
                    &event_refs,
                    ckpt.checkpoint.as_ref().map(|c| &c.file_ledger),
                );
                let tasks = self
                    .store
                    .list_session_tasks(&root_sid)
                    .unwrap_or_default();
                let zp_view = crate::zpowers::inspect_session_zpowers(
                    &ws,
                    &root_sid,
                    zp_cfg.mode,
                    false,
                );
                let mut md = format!(
                    "# Zenko Structured Handoff Packet (`{root_sid}`)\n\
                     - **Goal:** {goal}\n\
                     - **ZPowers Phase:** `{}` (mode=`{}`)\n",
                    zp_view.state.phase.as_str(),
                    zp_view.state.mode.as_str()
                );
                if !ledger.files_modified.is_empty()
                    || !ledger.files_created.is_empty()
                    || !ledger.files_read.is_empty()
                {
                    md.push_str("\n## File Ledger\n");
                    if !ledger.files_modified.is_empty() {
                        md.push_str(&format!("- Modified: {}\n", ledger.files_modified.join(", ")));
                    }
                    if !ledger.files_created.is_empty() {
                        md.push_str(&format!("- Created: {}\n", ledger.files_created.join(", ")));
                    }
                    if !ledger.files_read.is_empty() {
                        md.push_str(&format!(
                            "- Read ({}): {}\n",
                            ledger.files_read.len(),
                            ledger
                                .files_read
                                .iter()
                                .take(12)
                                .cloned()
                                .collect::<Vec<_>>()
                                .join(", ")
                        ));
                    }
                    if !ledger.artifacts.is_empty() {
                        md.push_str(&format!("- Artifacts: {}\n", ledger.artifacts.join(", ")));
                    }
                }
                if !tasks.is_empty() {
                    md.push_str("\n## Session Tasks\n");
                    for t in &tasks {
                        md.push_str(&format!(
                            "- [{}] {} — {}\n",
                            t.status.as_str(),
                            t.title,
                            compact_preview(&t.description, 100)
                        ));
                    }
                }
                Ok(ToolOutput {
                    content: md,
                    is_error: false,
                    diff: None,
                    metadata: Some(json!({
                        "session_id": root_sid,
                        "goal": goal,
                        "zpowers_phase": zp_view.state.phase.as_str(),
                        "file_ledger": ledger,
                        "tasks_count": tasks.len(),
                    })),
                })
            }
        }
    }

    pub(crate) fn economy_demoted_tools_for_session(&self, session_id: &str) -> BTreeSet<String> {
        let cfg = self.config();
        let mut demoted = match cfg.economy.enabled && cfg.economy.auto_tool_prune {
            true => {
                let ws = self.session_workspace_dir(session_id);
                let scope = project_scope_for_workspace(&ws);
                self.store.list_pruned_tools(&scope).unwrap_or_default()
            }
            false => BTreeSet::new(),
        };
        // Synchronize live Goldilocks knapsack / Schema Diet demotions from the active turn scope
        // so `tool_search` and `list_toolsets` always discover every budget-demoted tool cleanly.
        let active_scope = self.effective_session_scope(session_id);
        demoted.extend(active_scope.demoted_tools);
        demoted
    }

    pub(crate) fn can_scope_use_economy_tool(&self, scope: &SessionToolScope) -> bool {
        self.tools.get(TOOL_TOKEN_ECONOMY).is_some_and(|tool| {
            tool.is_available(&scope.availability) && scope.permits_spec(&tool.spec())
        })
    }

    pub(crate) fn can_scope_use_minimalism_tool(&self, scope: &SessionToolScope) -> bool {
        self.tools.get(TOOL_CODE_MINIMALISM).is_some_and(|tool| {
            tool.is_available(&scope.availability) && scope.permits_spec(&tool.spec())
        })
    }

    pub async fn minimalism_debt_scan(&self, workspace_dir: Option<&Path>) -> Result<DebtScanReport> {
        let cfg = self.config();
        let ws = workspace_dir
            .map(Path::to_path_buf)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let scope = project_scope_for_workspace(&ws);
        let report = tokio::task::spawn_blocking(move || {
            zenko_tools::minimalism::scan_workspace_debt(&ws)
        })
        .await
        .map_err(|e| ZenkoError::Tool(format!("debt scan failed: {e}")))?;
        let _ = self.store.update_repo_debt_count(&scope, report.total_found);
        Ok(report)
    }

    pub async fn minimalism_audit_workspace(
        &self,
        workspace_dir: Option<&Path>,
        staged: bool,
    ) -> Result<(DiffAuditReport, RepoAuditReport)> {
        let cfg = self.config();
        let ws = workspace_dir
            .map(Path::to_path_buf)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let scope = project_scope_for_workspace(&ws);
        let (diff_rep, repo_rep) = tokio::task::spawn_blocking(move || {
            let d = zenko_tools::minimalism::audit_git_diff_minimalism(&ws, staged);
            let r = zenko_tools::minimalism::audit_workspace_minimalism(&ws);
            (d, r)
        })
        .await
        .map_err(|e| ZenkoError::Tool(format!("minimalism audit failed: {e}")))?;
        let _ = self.store.update_repo_debt_count(&scope, repo_rep.debt_count);
        Ok((diff_rep, repo_rep))
    }

    pub fn economy_report(&self, workspace_dir: Option<&Path>) -> Result<TokenEconomyReport> {
        let cfg = self.config();
        let ws = workspace_dir
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let scope = self.resolve_repo_scope(Some(&ws));
        crate::economy::build_economy_report(
            &self.store,
            &cfg.economy,
            &scope,
            &cfg.resolved_data_dir(),
            &ws,
        )
    }

    pub fn economy_discover_missed_savings(
        &self,
        workspace_dir: Option<&Path>,
        limit: usize,
    ) -> Result<Vec<zenko_core::MissedSavingsOpportunity>> {
        let cfg = self.config();
        let ws = workspace_dir
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        self.store.discover_missed_savings(Some(&ws), limit)
    }

    pub fn economy_verify_custom_filters(
        &self,
        workspace_dir: Option<&Path>,
    ) -> Result<zenko_core::CustomFilterVerifyReport> {
        let cfg = self.config();
        let ws = workspace_dir
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let path = crate::read_less::custom_filters::project_filter_path(&ws);
        Ok(crate::read_less::custom_filters::verify_filter_file_at(&path))
    }

    pub fn economy_trust_project_filters(
        &self,
        workspace_dir: Option<&Path>,
    ) -> Result<(String, zenko_core::CustomFilterVerifyReport)> {
        let cfg = self.config();
        let ws = workspace_dir
            .map(PathBuf::from)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let scope = self.resolve_repo_scope(Some(&ws));
        crate::read_less::custom_filters::trust_project_filter_file(&self.store, &scope, &ws)
            .map_err(ZenkoError::Config)
    }

    pub fn economy_untrust_project_filters(&self, workspace_dir: Option<&Path>) -> Result<bool> {
        let scope = self.resolve_repo_scope(workspace_dir);
        self.store.untrust_filter_file(&scope)
    }

    pub fn economy_add_micro_skill(
        &self,
        workspace_dir: Option<&Path>,
        fact: &str,
        failed_cmd: Option<&str>,
        fixed_cmd: Option<&str>,
    ) -> Result<RepoMicroSkill> {
        let scope = self.resolve_repo_scope(workspace_dir);
        crate::economy::add_manual_micro_skill(&self.store, &scope, fact, failed_cmd, fixed_cmd)
    }

    pub fn economy_retire_micro_skill(&self, id: &str) -> Result<bool> {
        self.store.retire_micro_skill(id)
    }

    pub fn economy_apply_tool_prune(
        &self,
        workspace_dir: Option<&Path>,
        tool_name: &str,
    ) -> Result<bool> {
        let scope = self.resolve_repo_scope(workspace_dir);
        self.store.set_tool_pruned(&scope, tool_name, true, false)
    }

    pub fn economy_restore_tool(
        &self,
        workspace_dir: Option<&Path>,
        tool_name: &str,
        pin: bool,
    ) -> Result<bool> {
        let scope = self.resolve_repo_scope(workspace_dir);
        self.store.set_tool_pruned(&scope, tool_name, false, pin)
    }

    pub fn economy_reaudit_tools(&self, workspace_dir: Option<&Path>) -> Result<usize> {
        let scope = self.resolve_repo_scope(workspace_dir);
        self.store.reaudit_pruned_tools(&scope)
    }

    /// Optional opt-in fast-model semantic loop judge invoked only when `cfg.economy.optional_fast_judge`
    /// is enabled AND a turn breaches its empirical `1.25 x P90` call envelope. Fails open cleanly
    /// and logs exact background token overhead into `economy_ledger`.
    pub(super) async fn run_optional_economy_loop_judge(
        &self,
        cfg: &ZenkoConfig,
        repo_scope: &str,
        reason: &str,
        tool_name: &str,
        last_error_output: &str,
        cancel: &CancellationToken,
    ) -> Option<String> {
        let judge_model = [cfg.provider.fast_model.as_str(), cfg.provider.lead_model.as_str()]
            .into_iter()
            .map(str::trim)
            .find(|m| !m.is_empty())?;
        let req = zenko_core::ChatRequest {
            session_id: format!("econ_judge_{}", new_id()),
            model: judge_model.to_string(),
            fallbacks: Vec::new(),
            system_prompt: "You are a concise engineering loop-breaker judge. Given a failing tool loop signal, output 1-2 concrete sentences telling the agent what assumption to check or how to change strategy. No filler.".into(),
            messages: vec![zenko_core::ChatMessage {
                role: EventRole::User,
                content: format!(
                    "Trigger: {reason}\nTool: {tool_name}\nLatest error excerpt:\n{}",
                    compact_preview(last_error_output, 600)
                ),
                reasoning_content: None,
                reasoning_items: Vec::new(),
                tool_calls: Vec::new(),
                tool_call_id: None,
                name: None,
                images: Vec::new(),
            }],
            tools: Vec::new(),
            disable_tool_calls: false,
            temperature: 0.1,
            max_tokens: ECONOMY_FAST_JUDGE_MAX_TOKENS,
            enable_streaming: false,
            enable_prompt_caching: false,
            sticky_session_routing: false,
            provider_sort: cfg.provider.provider_sort.clone(),
            reasoning_effort: None,
            prompt_cache_key: None,
            output_schema: None,
            disable_strict_schemas: false,
            preserve_vision_payload: false,
            cache_salt: None,
            skip_kv_cache_save: false,
            prompt_cache_ttl: None,
            llama_slot_id: None,
            llama_n_keep: None,
            local_controls: zenko_core::LocalInferenceControls::default(),
        };

        let out = tokio::time::timeout(Duration::from_secs(10), async {
            let mut stream = self.provider.stream_chat(req, cancel.clone()).await?;
            let mut text = String::new();
            let mut usage = UsageStats::default();
            while let Some(item) = stream.next().await {
                match item? {
                    LlmDelta::Text(t) => text.push_str(&t),
                    LlmDelta::Usage(u) => usage = u,
                    _ => {}
                }
            }
            Ok::<(String, UsageStats), ZenkoError>((text, usage))
        })
        .await
        .ok()?
        .ok()?;

        let (text, usage) = out;
        let overhead_toks = usage.prompt_tokens.saturating_add(usage.completion_tokens) as i64;
        if overhead_toks > 0 {
            let _ = self.store.record_economy_ledger_event(
                repo_scope,
                EconomyLedgerKind::OverheadJudge,
                overhead_toks,
                -usage.cost_usd.abs(),
                &format!("Loop judge ({judge_model})"),
            );
        }
        let clean = text.trim().to_string();
        match clean.is_empty() {
            true => None,
            false => Some(clean),
        }
    }

    /// Builds a fresh Tier-1 `ZenkoSuggestIndex` from SQLite prompt history, active workspace paths,
    /// and recent memory/Knowledge Graph entity titles.
    fn build_suggest_index(&self, cfg: &ZenkoConfig) -> crate::suggest::ZenkoSuggestIndex {
        let ws = cfg.resolved_workspace_dir();
        let ws_str = ws.display().to_string();
        let limit = cfg.autocomplete.max_history_prompts.clamp(20, 2_000);
        let history = self
            .store
            .list_recent_user_prompts(limit)
            .unwrap_or_default();
        let mut slot_targets = match cfg.autocomplete.use_workspace_slots {
            true => crate::suggest::collect_workspace_slot_targets(&ws, 240),
            false => Vec::new(),
        };
        if cfg.autocomplete.use_workspace_slots
            && let Ok(entries) = self.store.list_memories(60)
        {
            for entry in entries {
                let title = entry.title.trim();
                if title.len() >= 3 && title.len() <= 48 && !title.contains('\n') {
                    slot_targets.push(title.to_string());
                }
            }
        }
        crate::suggest::ZenkoSuggestIndex::build(
            &history,
            &ws_str,
            slot_targets,
            cfg.autocomplete.use_phrase_graph,
            cfg.autocomplete.use_workspace_slots,
        )
    }

    /// Returns ZenkoSuggest index statistics for Settings diagnostics.
    pub fn suggest_stats(&self) -> crate::suggest::SuggestStats {
        let cfg = self.config();
        let idx = self.build_suggest_index(&cfg);
        idx.stats(&cfg.autocomplete)
    }

    /// Computes an inline ghost-text prompt completion using Tier-1 local `ZenkoSuggest`
    /// (<3 ms offline Rust trie + Kneser-Ney phrase graph + workspace slots) with optional
    /// Tier-2 bounded fast-AI fallback when `allow_ai` is true and mode is `Hybrid` or `AiOnly`.
    pub async fn suggest_completion(
        &self,
        prefix: &str,
        allow_ai: bool,
    ) -> crate::suggest::SuggestResponse {
        let started = std::time::Instant::now();
        let cfg = self.config();
        let mode = cfg.autocomplete.mode;
        if !cfg.autocomplete.enabled || mode == zenko_core::AutocompleteMode::Off {
            return crate::suggest::SuggestResponse {
                completion: String::new(),
                source: "off".into(),
                confidence: 0.0,
                alternates: Vec::new(),
                latency_ms: started.elapsed().as_millis() as u64,
                engine_mode: mode.as_str().to_string(),
            };
        }

        let mut candidates = match mode {
            zenko_core::AutocompleteMode::AiOnly => Vec::new(),
            _ => {
                let idx = self.build_suggest_index(&cfg);
                idx.suggest(prefix)
            }
        };

        let top_conf = candidates.first().map(|c| c.confidence).unwrap_or(0.0);
        let should_try_ai = allow_ai
            && prefix.trim().chars().count() >= 4
            && match mode {
                zenko_core::AutocompleteMode::AiOnly => true,
                zenko_core::AutocompleteMode::Hybrid => top_conf < 0.58,
                _ => false,
            };

        if should_try_ai
            && let Some(ai_suffix) = self.run_suggest_ai_fallback(&cfg, prefix).await
            && !ai_suffix.trim().is_empty()
        {
            candidates.insert(
                0,
                crate::suggest::SuggestCandidate {
                    completion: ai_suffix,
                    source: "fast_ai".into(),
                    confidence: 0.76,
                },
            );
            candidates.truncate(zenko_core::SUGGEST_MAX_CANDIDATES);
        }

        let (completion, source, confidence) = match candidates.first() {
            Some(best) => (best.completion.clone(), best.source.clone(), best.confidence),
            None => (String::new(), "none".into(), 0.0),
        };
        let alternates = candidates.into_iter().skip(1).collect();

        crate::suggest::SuggestResponse {
            completion,
            source,
            confidence,
            alternates,
            latency_ms: started.elapsed().as_millis() as u64,
            engine_mode: mode.as_str().to_string(),
        }
    }

    async fn run_suggest_ai_fallback(&self, cfg: &ZenkoConfig, prefix: &str) -> Option<String> {
        let model = [
            cfg.autocomplete.ai_model.as_str(),
            cfg.provider.fast_model.as_str(),
            cfg.provider.lead_model.as_str(),
        ]
        .into_iter()
        .map(str::trim)
        .find(|m| !m.is_empty())?
        .to_string();

        let trimmed = prefix.chars().rev().take(280).collect::<String>();
        let tail: String = trimmed.chars().rev().collect();
        let req = ChatRequest {
            session_id: format!("suggest_{}", new_id()),
            model,
            fallbacks: Vec::new(),
            system_prompt: "You are an inline ghost-text autocomplete engine for a coding & AI agent chat box. Given the user's partial prompt, output ONLY the natural 3 to 12 word continuation suffix that comes immediately after the final character. Never repeat the prefix, never wrap in quotes, no explanations, single line only.".into(),
            messages: vec![ChatMessage {
                role: EventRole::User,
                content: tail,
                reasoning_content: None,
                reasoning_items: Vec::new(),
                tool_calls: Vec::new(),
                tool_call_id: None,
                name: None,
                images: Vec::new(),
            }],
            tools: Vec::new(),
            disable_tool_calls: true,
            temperature: 0.15,
            max_tokens: zenko_core::SUGGEST_AI_MAX_TOKENS,
            enable_streaming: false,
            enable_prompt_caching: false,
            sticky_session_routing: false,
            provider_sort: cfg.provider.provider_sort.clone(),
            reasoning_effort: None,
            prompt_cache_key: None,
            output_schema: None,
            disable_strict_schemas: false,
            preserve_vision_payload: false,
            cache_salt: None,
            skip_kv_cache_save: false,
            prompt_cache_ttl: None,
            llama_slot_id: None,
            llama_n_keep: None,
            local_controls: zenko_core::LocalInferenceControls::default(),
        };

        let cancel = CancellationToken::new();
        let timeout = Duration::from_secs(zenko_core::SUGGEST_AI_TIMEOUT_SECS);
        let text = tokio::time::timeout(timeout, async {
            let mut stream = self.provider.stream_chat(req, cancel.clone()).await?;
            let mut out = String::new();
            while let Some(item) = stream.next().await {
                if let LlmDelta::Text(t) = item? {
                    out.push_str(&t);
                    if out.len() >= zenko_core::SUGGEST_MAX_GHOST_CHARS {
                        break;
                    }
                }
            }
            Ok::<String, ZenkoError>(out)
        })
        .await
        .ok()?
        .ok()?;

        let single_line = text
            .lines()
            .next()
            .unwrap_or("")
            .trim_matches(|c| c == '"' || c == '\'' || c == '`');
        let cleaned = match single_line.strip_prefix(prefix) {
            Some(stripped) => stripped,
            None => single_line,
        };
        let needs_space = !prefix.ends_with(char::is_whitespace)
            && !cleaned.is_empty()
            && !cleaned.starts_with(char::is_whitespace)
            && cleaned
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric());
        let final_str = match needs_space {
            true => format!(" {cleaned}"),
            false => cleaned.to_string(),
        };
        match final_str.trim().is_empty() {
            true => None,
            false => Some(final_str),
        }
    }

    /// Async Stage-B iterative-merge checkpoint summarizer using `compaction_model -> fast_model
    /// -> active_model` with automatic zero-LLM deterministic fallback on timeout or error.
    #[allow(clippy::too_many_arguments)]
    async fn run_stage_b_compaction(
        &self,
        cfg: &ZenkoConfig,
        session_id: &str,
        active_model: &str,
        plan: &CheckpointPlan<'_>,
        prior_checkpoint: Option<&CompactionCheckpointPayload>,
        active_exec_plan: Option<&ExecutionPlan>,
        prefix_tokens: usize,
        compact_focus: Option<&str>,
        cancel: &CancellationToken,
    ) -> CompactionCheckpointPayload {
        let plan_summary = active_exec_plan.map(format_plan_summary);
        let (sys_prompt, user_body) = build_compaction_prompt_with_focus(
            plan,
            prior_checkpoint,
            plan_summary.as_deref(),
            compact_focus,
        );

        let comp_model = [
            cfg.provider.compaction_model.as_str(),
            cfg.provider.fast_model.as_str(),
            active_model,
        ]
        .into_iter()
        .map(str::trim)
        .find(|m| !m.is_empty())
        .unwrap_or(active_model)
        .to_string();

        // Reasoning-capable compaction models (e.g. MiniMax-M2.7) share max_tokens between
        // internal thinking and final summary text; allocate headroom so summary isn't starved.
        let comp_max_tokens = match self.resolve_supports_reasoning(&comp_model) {
            Some(false) => COMPACTION_MAX_CHECKPOINT_TOKENS,
            _ => COMPACTION_REASONING_MAX_CHECKPOINT_TOKENS,
        };

        let comp_req = ChatRequest {
            session_id: session_id.to_string(),
            model: comp_model.clone(),
            fallbacks: Vec::new(),
            system_prompt: sys_prompt,
            messages: vec![ChatMessage {
                role: EventRole::User,
                content: user_body,
                reasoning_content: None,
                reasoning_items: Vec::new(),
                tool_calls: Vec::new(),
                tool_call_id: None,
                name: None,
                images: Vec::new(),
            }],
            tools: Vec::new(),
            disable_tool_calls: false,
            temperature: 0.1,
            max_tokens: comp_max_tokens,
            enable_streaming: false,
            enable_prompt_caching: false,
            sticky_session_routing: false,
            provider_sort: cfg.provider.provider_sort.clone(),
            reasoning_effort: None,
            prompt_cache_key: None,
            output_schema: None,
            disable_strict_schemas: false,
            preserve_vision_payload: false,
            cache_salt: None,
            skip_kv_cache_save: false,
            prompt_cache_ttl: None,
            llama_slot_id: None,
            llama_n_keep: None,
            local_controls: zenko_core::LocalInferenceControls::default(),
        };

        let llm_attempt = tokio::time::timeout(Duration::from_secs(45), async {
            let mut stream = self.provider.stream_chat(comp_req, cancel.clone()).await?;
            let mut summary = String::new();
            let mut usage = UsageStats::default();
            while let Some(item) = stream.next().await {
                match item? {
                    LlmDelta::Text(t) => summary.push_str(&t),
                    LlmDelta::Usage(u) => usage = u,
                    LlmDelta::Thinking(_)
                    | LlmDelta::ReasoningItem(_)
                    | LlmDelta::ToolCallComplete(_)
                    | LlmDelta::Done { .. } => {}
                }
            }
            Ok::<(String, UsageStats), ZenkoError>((summary, usage))
        })
        .await;

        match llm_attempt {
            Ok(Ok((summary, mut usage))) if !summary.trim().is_empty() => {
                let (comp_desc, comp_bare_model) = self.resolve_route_target(&comp_model, None);
                self.hydrate_usage_cost_for(Some(comp_desc.id), comp_bare_model, &mut usage);
                if usage.prompt_tokens > 0 || usage.completion_tokens > 0 || usage.cost_usd > 0.0 {
                    let _ = self.store.record_usage(
                        session_id,
                        comp_desc.id,
                        comp_bare_model,
                        &usage,
                    );
                }
                let clean = summary.trim().to_string();
                let after =
                    prefix_tokens + plan.estimated_kept_tokens + estimate_text_tokens(&clean);
                CompactionCheckpointPayload {
                    version: 2,
                    summary: clean,
                    first_kept_event_id: plan.first_kept_event_id.clone(),
                    compacted_events_count: plan.compacted_events_count,
                    estimated_tokens_before: plan.estimated_tokens_before,
                    estimated_tokens_after: after,
                    model: comp_model,
                    created_at: Utc::now(),
                    original_goal: plan.original_goal.clone(),
                    file_ledger: plan.file_ledger.clone(),
                }
            }
            other => {
                if let Ok(Err(e)) = other {
                    warn!(session_id = %session_id, error = %e, "Stage-B compaction LLM failed; using deterministic fallback");
                }
                build_deterministic_checkpoint(
                    plan,
                    prior_checkpoint,
                    plan_summary.as_deref(),
                    prefix_tokens,
                )
            }
        }
    }

    /// Signals an active foreground `shell_exec` tool call on `session_id` to seamlessly
    /// hand off to the background job supervisor without losing output or killing the process.
    pub fn demote_foreground_job(&self, session_id: &str) -> bool {
        if let Ok(map) = self.demote_signals.lock()
            && let Some((_, notify)) = map.get(session_id) {
                notify.notify_waiters();
                return true;
            }
        false
    }

    /// Atomically persists a follow-up prompt into the durable SQLite `session_queue` and
    /// broadcasts the updated queue count so WebUI/CLI clients reflect it immediately.
    pub fn enqueue_session_followup(
        &self,
        session_id: &str,
        text: &str,
    ) -> Result<(QueuedPrompt, usize)> {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Err(ZenkoError::Config("queued prompt cannot be empty".into()));
        }
        let (queued, count) = self.store.enqueue_followup(session_id, trimmed)?;
        self.emit(AgentEvent::QueueUpdated {
            session_id: session_id.to_string(),
            queued_count: count,
        });
        Ok((queued, count))
    }

    /// Cancels a persisted follow-up prompt from `session_queue` and broadcasts updated count.
    pub fn cancel_session_followup(
        &self,
        session_id: &str,
        queue_id: &str,
    ) -> Result<(bool, usize)> {
        let cancelled = self.store.cancel_queued_followup(session_id, queue_id)?;
        let count = self
            .store
            .list_queued_followups(session_id)
            .map(|v| v.len())
            .unwrap_or(0);
        if cancelled {
            self.emit(AgentEvent::QueueUpdated {
                session_id: session_id.to_string(),
                queued_count: count,
            });
        }
        Ok((cancelled, count))
    }

    /// Atomically removes a specific queued follow-up from `session_queue` and injects it as
    /// live steering guidance into the running turn (or returns `false` if already dispatched/idle).
    pub fn promote_queued_to_steer(
        &self,
        session_id: &str,
        queue_id: &str,
    ) -> Result<(bool, usize)> {
        if !self.is_session_running(session_id) {
            let count = self
                .store
                .list_queued_followups(session_id)
                .map(|v| v.len())
                .unwrap_or(0);
            return Ok((false, count));
        }
        let popped = self.store.pop_queued_followup_by_id(session_id, queue_id)?;
        let count = self
            .store
            .list_queued_followups(session_id)
            .map(|v| v.len())
            .unwrap_or(0);
        match popped {
            Some(item) => {
                let steered = self.steer_session(session_id, &item.text);
                if !steered {
                    // Session went idle between check and pop; re-enqueue so the prompt is never dropped.
                    let (_, new_count) = self.store.enqueue_followup(session_id, &item.text)?;
                    self.emit(AgentEvent::QueueUpdated {
                        session_id: session_id.to_string(),
                        queued_count: new_count,
                    });
                    return Ok((false, new_count));
                }
                self.emit(AgentEvent::QueueUpdated {
                    session_id: session_id.to_string(),
                    queued_count: count,
                });
                Ok((true, count))
            }
            None => Ok((false, count)),
        }
    }

    fn drain_steering(&self, session_id: &str) -> Vec<String> {
        let ctrl = self.session_control(session_id);
        ctrl.steer_queue
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    }

    /// Queues an LLM-sovereign live orchestration directive (`posture`, `cognitive_tier`,
    /// `reasoning_effort`) onto the active session control block and emits live WebUI/CLI events.
    pub(crate) fn queue_orchestrate_control(
        &self,
        session_id: &str,
        req: &OrchestrateControlRequest,
    ) -> OrchestrateControlReceipt {
        let cfg = self.config();
        let ctrl = self.session_control(session_id);
        let model_locked = ctrl.explicit_model_locked.load(Ordering::Relaxed);
        let resolved_model = match (req.cognitive_tier, model_locked) {
            (Some(role), false) => {
                orchestrator::router::select_turn_model(&cfg, None, None, role, None)
                    .map(|dec| dec.model_id)
            }
            _ => None,
        };

        let resolved_concise = req
            .concise_mode
            .or_else(|| req.zmode.map(|zm| zenko_core::find_zmode(zm).concise_mode));
        let resolved_minimalism = req
            .minimalism_mode
            .or_else(|| req.zmode.map(|zm| zenko_core::find_zmode(zm).minimalism_mode));

        let has_shift = req.posture.is_some()
            || req.cognitive_tier.is_some()
            || req.reasoning_effort.is_some()
            || resolved_concise.is_some()
            || resolved_minimalism.is_some()
            || req.zmode.is_some()
            || req.compact_context;
        if has_shift && let Ok(mut slot) = ctrl.pending_control.lock() {
            let entry = slot.get_or_insert_with(PendingControlShift::default);
            if req.posture.is_some() {
                entry.posture = req.posture;
            }
            if req.cognitive_tier.is_some() {
                entry.cognitive_tier = req.cognitive_tier;
            }
            if req.reasoning_effort.is_some() {
                entry.reasoning_effort = req.reasoning_effort;
            }
            if resolved_concise.is_some() {
                entry.concise_mode = resolved_concise;
            }
            if resolved_minimalism.is_some() {
                entry.minimalism_mode = resolved_minimalism;
            }
            if req.zmode.is_some() {
                entry.zmode = req.zmode;
            }
            if req.compact_context {
                entry.compact_context = true;
                if req.compact_focus.is_some() {
                    entry.compact_focus = req.compact_focus.clone();
                }
            }
            if req.rationale.is_some() {
                entry.rationale = req.rationale.clone();
            }
        }
        if let Some(zm) = req.zmode {
            self.set_session_zmode(session_id, zm);
            self.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.to_string(),
                stage: zenko_core::ORCH_STAGE_ZMODE.into(),
                tier: zenko_core::ExecutionTier::Standard,
                detail: format!("ZMode -> `{}`", zm.as_str()),
                model: None,
            });
        }
        if let Some(cm) = resolved_concise {
            self.set_session_concise_mode(session_id, cm);
            if req.zmode.is_none() {
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: session_id.to_string(),
                    stage: ORCH_STAGE_CONCISE.into(),
                    tier: zenko_core::ExecutionTier::Standard,
                    detail: format!("Concise mode -> `{}`", cm.as_str()),
                    model: None,
                });
            }
        }
        if let Some(mm) = resolved_minimalism {
            self.set_session_minimalism_mode(session_id, mm);
            if req.zmode.is_none() {
                self.emit(AgentEvent::OrchestratorUpdated {
                    session_id: session_id.to_string(),
                    stage: ORCH_STAGE_MINIMALISM.into(),
                    tier: zenko_core::ExecutionTier::Standard,
                    detail: format!("Code minimalism -> `{}`", mm.as_str()),
                    model: None,
                });
            }
        }

        if let Some(posture) = req.posture {
            let reason_suffix = req
                .rationale
                .as_deref()
                .map(|r| format!(" — {r}"))
                .unwrap_or_default();
            self.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.to_string(),
                stage: ORCH_STAGE_POSTURE.into(),
                tier: zenko_core::ExecutionTier::Orchestrated,
                detail: format!("LLM posture -> `{}`{reason_suffix}", posture.as_str()),
                model: None,
            });
        }
        if req.cognitive_tier.is_some() || req.reasoning_effort.is_some() {
            let mut tags = Vec::new();
            if let Some(t) = req.cognitive_tier {
                tags.push(format!("tier={}", t.as_str()));
            }
            if let Some(e) = req.reasoning_effort {
                tags.push(format!("effort={}", e.as_str()));
            }
            if model_locked && req.cognitive_tier.is_some() {
                tags.push("model_locked".into());
            }
            self.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.to_string(),
                stage: ORCH_STAGE_GEAR_SHIFT.into(),
                tier: zenko_core::ExecutionTier::Orchestrated,
                detail: format!("LLM gear shift ({})", tags.join(", ")),
                model: resolved_model.clone(),
            });
        }

        OrchestrateControlReceipt {
            posture: req.posture,
            cognitive_tier: req.cognitive_tier,
            resolved_model,
            reasoning_effort: req.reasoning_effort,
            concise_mode: resolved_concise,
            minimalism_mode: resolved_minimalism,
            zmode: req.zmode,
            recon_summary: None,
            compact_scheduled: req.compact_context,
            rationale: req.rationale.clone(),
            model_locked_by_override: model_locked,
        }
    }

    pub(crate) fn session_microcompact_cut(&self, session_id: &str) -> usize {
        self.session_control(session_id)
            .last_microcompact_cut
            .load(Ordering::Relaxed)
    }

    pub(crate) fn set_session_microcompact_cut(&self, session_id: &str, cut: usize) {
        self.session_control(session_id)
            .last_microcompact_cut
            .store(cut, Ordering::Relaxed);
    }

    pub(crate) fn record_read_less_savings(
        &self,
        session_id: &str,
        bytes_saved: u64,
        tokens_saved: usize,
    ) {
        let ctrl = self.session_control(session_id);
        if let Ok(mut st) = ctrl.read_less_stats.lock() {
            st.calls = st.calls.saturating_add(1);
            st.bytes_saved = st.bytes_saved.saturating_add(bytes_saved);
            st.tokens_saved = st.tokens_saved.saturating_add(tokens_saved);
        }
    }

    pub(crate) fn check_or_record_output_dedup(
        &self,
        session_id: &str,
        tool_name: &str,
        raw: &str,
        is_error: bool,
    ) -> Option<crate::read_less::OutputDedupHit> {
        let ctrl = self.session_control(session_id);
        ctrl.output_dedup
            .lock()
            .ok()
            .and_then(|mut dedup| dedup.check_or_record(tool_name, raw, is_error))
    }

    pub(crate) fn attach_output_dedup_handle(
        &self,
        session_id: &str,
        tool_name: &str,
        raw: &str,
        handle: String,
    ) {
        let ctrl = self.session_control(session_id);
        if let Ok(mut dedup) = ctrl.output_dedup.lock() {
            dedup.attach_artifact_handle(tool_name, raw, handle);
        }
    }

    pub(crate) fn clear_session_output_dedup(&self, session_id: &str) {
        let ctrl = self.session_control(session_id);
        if let Ok(mut dedup) = ctrl.output_dedup.lock() {
            dedup.clear();
        }
    }

    pub(crate) fn offload_session_boilerplate(
        &self,
        session_id: &str,
        tool_name: &str,
        text: &str,
    ) -> Option<(String, usize)> {
        let ctrl = self.session_control(session_id);
        ctrl.output_dedup
            .lock()
            .ok()
            .and_then(|mut dedup| dedup.offload_repeating_boilerplate(tool_name, text))
    }

    /// Atomically claims a nested DOX/repo-rule relative path for single-injection in this session.
    /// Returns `true` only the first time the scope is entered (bounded by `DOX_MAX_SCOPED_RULES_PER_SESSION`).
    pub(crate) fn claim_unloaded_scoped_rule(&self, session_id: &str, rel_path: &str) -> bool {
        let ctrl = self.session_control(session_id);
        ctrl.loaded_scoped_rules
            .lock()
            .ok()
            .is_some_and(|mut set| {
                if set.len() >= zenko_core::DOX_MAX_SCOPED_RULES_PER_SESSION {
                    return false;
                }
                set.insert(rel_path.to_string())
            })
    }

    pub(crate) fn clear_session_scoped_rules(&self, session_id: &str) {
        let ctrl = self.session_control(session_id);
        if let Ok(mut set) = ctrl.loaded_scoped_rules.lock() {
            set.clear();
        }
    }

    /// Hydrates session-scoped JIT DOX / nested `AGENTS.md` rule paths from post-checkpoint
    /// `EventKind::ToolResult` events on `branch_events` (both structured `scoped_rules_injected`
    /// metadata and inline `<scoped_repo_rules path="...">` blocks, including `batch_tools`),
    /// merging them into `SessionControl` so daemon restarts never duplicate active scoped rules.
    pub(crate) fn hydrate_loaded_scoped_rules(
        &self,
        session_id: &str,
        branch_events: &[SessionEvent],
    ) -> Vec<String> {
        let ckpt_slice = slice_from_latest_checkpoint(branch_events);
        let mut discovered: BTreeSet<String> = BTreeSet::new();
        for ev in &ckpt_slice.kept_events {
            if ev.kind != EventKind::ToolResult {
                continue;
            }
            if let Some(arr) = ev
                .content_json
                .get(zenko_core::DOX_SCOPED_RULES_META_KEY)
                .and_then(Value::as_array)
            {
                for path in arr.iter().filter_map(Value::as_str).map(str::trim) {
                    if !path.is_empty() {
                        discovered.insert(path.to_string());
                    }
                }
            }
            if let Some(content) = ev.content_json.get("content").and_then(Value::as_str) {
                let prefix = zenko_core::DOX_SCOPED_RULES_TAG_PREFIX;
                let mut cursor = 0usize;
                while let Some(rel) = content[cursor..].find(prefix) {
                    let start = cursor + rel + prefix.len();
                    let Some(end_rel) = content[start..].find("\">") else {
                        break;
                    };
                    let path = content[start..start + end_rel].trim();
                    if !path.is_empty() {
                        discovered.insert(path.to_string());
                    }
                    cursor = start + end_rel + 2;
                }
            }
        }
        let ctrl = self.session_control(session_id);
        if let Ok(mut set) = ctrl.loaded_scoped_rules.lock() {
            for path in discovered {
                if set.len() >= zenko_core::DOX_MAX_SCOPED_RULES_PER_SESSION {
                    break;
                }
                set.insert(path);
            }
            return set.iter().cloned().collect();
        }
        discovered.into_iter().collect()
    }

    /// Executes 3-mode checkpoint rewind and atomically invalidates per-session output-dedup,
    /// JIT scoped-rule state (and file-freshness state when code is restored) so post-rewind calls
    /// never cite abandoned future branches or stale file hashes.
    pub async fn rewind_checkpoint(
        &self,
        req: &zenko_core::RewindRequest,
    ) -> Result<zenko_core::RewindReport> {
        let cp_cfg = self.config().checkpoints;
        let report = self.checkpoints.rewind(&cp_cfg, req).await?;
        self.clear_session_output_dedup(&report.session_id);
        self.clear_session_scoped_rules(&report.session_id);
        self.clear_session_loaded_skills(&report.session_id);
        self.read_cache.clear_session(&report.session_id);
        if matches!(
            req.mode,
            zenko_core::RewindMode::CodeAndConversation | zenko_core::RewindMode::CodeOnly
        ) {
            self.file_state.clear_session(&report.session_id);
        }
        Ok(report)
    }

    pub fn read_less_stats_for(&self, session_id: &str) -> (usize, u64, usize) {
        let ctrl = self.session_control(session_id);
        ctrl.read_less_stats
            .lock()
            .map(|st| (st.calls, st.bytes_saved, st.tokens_saved))
            .unwrap_or((0, 0, 0))
    }

    /// Sums durable Read-Less compression savings persisted in SQLite `ToolResult` events on `branch`
    /// so `context_inspect` and WebUI Context Breakdown retain exact totals across daemon restarts.
    pub fn persisted_read_less_stats(&self, branch: &[SessionEvent]) -> (usize, u64, usize) {
        sum_persisted_read_less_stats(branch)
    }

    pub fn set_session_zmode(&self, session_id: &str, mode: zenko_core::ZMode) {
        let ctrl = self.session_control(session_id);
        if let Ok(mut slot) = ctrl.zmode_override.lock() {
            *slot = Some(mode);
        }
    }

    /// Resolves the active `ZMode` for a session: live override -> persisted branch note -> global config.
    pub fn effective_zmode(
        &self,
        session_id: &str,
        cfg: &ZenkoConfig,
        branch: &[SessionEvent],
    ) -> zenko_core::ZMode {
        let ctrl = self.session_control(session_id);
        if let Ok(slot) = ctrl.zmode_override.lock()
            && let Some(mode) = *slot
        {
            return mode;
        }
        for ev in branch.iter().rev() {
            if ev.role != EventRole::System || ev.kind != EventKind::SystemNote {
                continue;
            }
            let nk = ev.content_json.get("note_kind").and_then(Value::as_str);
            let parsed = match nk {
                Some(zenko_core::NOTE_KIND_ZMODE) => ev
                    .content_json
                    .get("zmode")
                    .and_then(Value::as_str)
                    .and_then(zenko_core::ZMode::parse),
                Some(NOTE_KIND_ORCHESTRATE_CONTROL) => ev
                    .content_json
                    .get("control")
                    .and_then(|c| c.get("zmode"))
                    .and_then(Value::as_str)
                    .and_then(zenko_core::ZMode::parse),
                _ => None,
            };
            if let Some(mode) = parsed {
                return mode;
            }
        }
        cfg.context.zmode
    }

    pub fn set_session_concise_mode(&self, session_id: &str, mode: ConciseMode) {
        let ctrl = self.session_control(session_id);
        if let Ok(mut slot) = ctrl.concise_mode_override.lock() {
            *slot = Some(mode);
        }
    }

    /// Resolves the active English `ConciseMode` for a session: live session override ->
    /// latest persisted branch `orchestrate_control` / `concise_mode` note -> global config.
    pub fn effective_concise_mode(
        &self,
        session_id: &str,
        cfg: &ZenkoConfig,
        branch: &[SessionEvent],
    ) -> ConciseMode {
        let ctrl = self.session_control(session_id);
        if let Ok(slot) = ctrl.concise_mode_override.lock()
            && let Some(mode) = *slot
        {
            return mode;
        }
        for ev in branch.iter().rev() {
            if ev.role != EventRole::System || ev.kind != EventKind::SystemNote {
                continue;
            }
            let nk = ev.content_json.get("note_kind").and_then(Value::as_str);
            let parsed = match nk {
                Some(NOTE_KIND_CONCISE_MODE) => ev
                    .content_json
                    .get("concise_mode")
                    .and_then(Value::as_str)
                    .and_then(ConciseMode::parse),
                Some(NOTE_KIND_ORCHESTRATE_CONTROL) => ev
                    .content_json
                    .get("control")
                    .and_then(|c| c.get("concise_mode"))
                    .and_then(Value::as_str)
                    .and_then(ConciseMode::parse),
                _ => None,
            };
            if let Some(mode) = parsed {
                return mode;
            }
        }
        cfg.context.concise_mode
    }

    /// Returns `true` when the user or LLM explicitly overrode `concise_mode` in this session
    /// (live control or persisted branch note), taking precedence over automatic custom-style yield.
    pub fn has_explicit_concise_override(&self, session_id: &str, branch: &[SessionEvent]) -> bool {
        let ctrl = self.session_control(session_id);
        if let Ok(slot) = ctrl.concise_mode_override.lock()
            && slot.is_some()
        {
            return true;
        }
        branch.iter().rev().any(|ev| {
            ev.role == EventRole::System
                && ev.kind == EventKind::SystemNote
                && match ev.content_json.get("note_kind").and_then(Value::as_str) {
                    Some(NOTE_KIND_CONCISE_MODE) => ev
                        .content_json
                        .get("concise_mode")
                        .and_then(Value::as_str)
                        .and_then(ConciseMode::parse)
                        .is_some(),
                    Some(NOTE_KIND_ORCHESTRATE_CONTROL) => ev
                        .content_json
                        .get("control")
                        .and_then(|c| c.get("concise_mode"))
                        .and_then(Value::as_str)
                        .and_then(ConciseMode::parse)
                        .is_some(),
                    _ => false,
                }
        })
    }

    pub fn set_session_minimalism_mode(&self, session_id: &str, mode: CodeMinimalismMode) {
        let ctrl = self.session_control(session_id);
        if let Ok(mut slot) = ctrl.minimalism_mode_override.lock() {
            *slot = Some(mode);
        }
    }

    /// Resolves the active `CodeMinimalismMode` for a session: live session override ->
    /// latest persisted branch `orchestrate_control` / `minimalism_mode` note -> global config.
    pub fn effective_minimalism_mode(
        &self,
        session_id: &str,
        cfg: &ZenkoConfig,
        branch: &[SessionEvent],
    ) -> CodeMinimalismMode {
        let ctrl = self.session_control(session_id);
        if let Ok(slot) = ctrl.minimalism_mode_override.lock()
            && let Some(mode) = *slot
        {
            return mode;
        }
        for ev in branch.iter().rev() {
            if ev.role != EventRole::System || ev.kind != EventKind::SystemNote {
                continue;
            }
            let nk = ev.content_json.get("note_kind").and_then(Value::as_str);
            let parsed = match nk {
                Some(NOTE_KIND_MINIMALISM_MODE) => ev
                    .content_json
                    .get("minimalism_mode")
                    .and_then(Value::as_str)
                    .and_then(CodeMinimalismMode::parse),
                Some(NOTE_KIND_ORCHESTRATE_CONTROL) => ev
                    .content_json
                    .get("control")
                    .and_then(|c| c.get("minimalism_mode"))
                    .and_then(Value::as_str)
                    .and_then(CodeMinimalismMode::parse),
                _ => None,
            };
            if let Some(mode) = parsed {
                return mode;
            }
        }
        cfg.economy.minimalism_mode
    }

    fn take_pending_control(&self, session_id: &str) -> Option<PendingControlShift> {
        let ctrl = self.session_control(session_id);
        ctrl.pending_control
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }

    fn drain_job_notices(&self, session_id: &str) -> Vec<WakeupNotice> {
        let ctrl = self.session_control(session_id);
        ctrl.job_notices
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    }

    fn has_job_notices(&self, session_id: &str) -> bool {
        let ctrl = self.session_control(session_id);
        ctrl.job_notices
            .lock()
            .map(|q| !q.is_empty())
            .unwrap_or(false)
    }

    /// Removes pending wakeup notices for subagents that the parent already awaited via `agent_wait`,
    /// preventing spurious delayed wakeup turns after synchronous collection.
    pub fn clear_subagent_wakeup_notices(&self, parent_session_id: &str, agent_ids: &[String]) {
        if agent_ids.is_empty() {
            return;
        }
        let ctrl = self.session_control(parent_session_id);
        if let Ok(mut q) = ctrl.job_notices.lock() {
            q.retain(|n| match n {
                WakeupNotice::Subagent { agent_id, .. } => !agent_ids.iter().any(|id| id == agent_id),
                WakeupNotice::ShellJob(_) => true,
            });
        }
    }

    pub fn cancel_session(&self, session_id: &str) -> bool {
        self.subagents.cancel_descendants(&self.store, session_id);
        if let Ok(map) = self.active_cancels.lock()
            && let Some((_, tok)) = map.get(session_id) {
                tok.cancel();
                return true;
            }
        false
    }

    /// Pushes a typed background-subagent completion notice into `parent_session_id`
    /// and signals the zero-polling coalesced wakeup loop.
    pub fn notify_subagent_finished(&self, parent_session_id: &str, rec: &SubagentRecord) {
        let wt_info = match (&rec.worktree_branch, rec.changed_files.is_empty()) {
            (Some(br), false) => format!(
                " Worktree branch `{br}` modified {} file(s): {}.",
                rec.changed_files.len(),
                rec.changed_files.join(", ")
            ),
            (Some(br), true) => format!(" Worktree branch `{br}` had no file changes."),
            (None, _) => String::new(),
        };
        let summary = compact_preview(rec.summary.as_deref().unwrap_or("(no summary)"), 400);
        let notice = format!(
            "Subagent `{}` (role={}, status={}) finished.{wt_info} Summary: {summary}",
            rec.id,
            rec.role,
            rec.status.as_str()
        );
        push_job_notice(
            &self.session_controls,
            parent_session_id,
            WakeupNotice::Subagent {
                agent_id: rec.id.clone(),
                summary: notice,
            },
        );
        let _ = self.wake_tx.send(parent_session_id.to_string());
    }

    pub(crate) fn has_configured_mcp_servers(&self) -> bool {
        self.mcp_servers_cfg
            .read()
            .map(|list| list.iter().any(|s| s.enabled))
            .unwrap_or(false)
    }

    pub(crate) fn effective_session_scope(&self, session_id: &str) -> SessionToolScope {
        let ctrl = self.session_control(session_id);
        if let Ok(slot) = ctrl.active_scope.lock()
            && let Some(scope) = slot.as_ref()
        {
            return scope.clone();
        }
        let sess = self.store.get_session(session_id).ok().flatten();
        let role_id = sess.as_ref().and_then(|s| s.agent_role.clone());
        let permission = sess
            .as_ref()
            .map(|s| s.permission_mode)
            .unwrap_or_else(|| self.config().policy.mode);
        let role_ro = role_id
            .as_deref()
            .and_then(find_subagent_role)
            .is_some_and(|r| r.read_only);
        let active_model = sess
            .as_ref()
            .and_then(|s| s.model_override.clone())
            .filter(|m| !m.trim().is_empty())
            .or_else(|| {
                let lead = self.config().provider.lead_model.trim().to_string();
                match lead.is_empty() {
                    true => None,
                    false => Some(lead),
                }
            });
        let freeze_plan_schemas =
            self.config().context.freeze_tool_schemas && role_id.is_none();
        SessionToolScope {
            role_id: role_id.clone(),
            active_model,
            permission,
            custom_read_only: false,
            freeze_plan_schemas,
            custom_tool_subset: HashSet::new(),
            scope_denied_all: false,
            resource_scope: zenko_core::ResourceScope::default(),
            demoted_tools: BTreeSet::new(),
            availability: ToolAvailabilityContext {
                has_mcp_servers: self.has_configured_mcp_servers(),
                has_skills: self.has_installed_skills(),
                zpowers_enabled: self.config().orchestrator.zpowers.mode
                    != zenko_core::ZPowersMode::Off,
                web_search_enabled: self.config().web_search.enabled,
                browser_enabled: self.config().browser.enabled,
                is_subagent: role_id.is_some(),
                read_only: role_ro
                    || (permission == PermissionMode::Plan && !freeze_plan_schemas),
            },
        }
    }

    pub(crate) fn update_active_scope_model(&self, session_id: &str, model_id: &str) {
        let ctrl = self.session_control(session_id);
        if let Ok(mut slot) = ctrl.active_scope.lock()
            && let Some(ref mut scope) = *slot
        {
            scope.active_model = Some(model_id.to_string());
        }
    }

    pub(crate) fn set_last_search_query(
        &self,
        session_id: &str,
        query: &str,
        candidates: &[String],
    ) {
        let ctrl = self.session_control(session_id);
        if let Ok(mut slot) = ctrl.last_search_query.lock() {
            *slot = Some((query.to_string(), candidates.to_vec()));
        }
    }

    pub(crate) fn clear_last_search_query(&self, session_id: &str) {
        let ctrl = self.session_control(session_id);
        if let Ok(mut slot) = ctrl.last_search_query.lock() {
            *slot = None;
        }
    }

    /// Consumes the pending `tool_search` query (single-use `slot.take()`) ONLY when `tool_name`
    /// was surfaced by that search (or when candidate list is empty), returning `(query, hard_negatives)`
    /// where `hard_negatives` are the unselected sibling tools surfaced by that same search.
    pub(crate) fn take_last_search_query_and_siblings_for_tool(
        &self,
        session_id: &str,
        tool_name: &str,
    ) -> Option<(String, Vec<String>)> {
        let ctrl = self.session_control(session_id);
        let mut slot = ctrl.last_search_query.lock().ok()?;
        let matches_candidate = slot
            .as_ref()
            .is_some_and(|(_, cands)| cands.is_empty() || cands.iter().any(|c| c == tool_name));
        match matches_candidate {
            true => slot.take().map(|(q, cands)| {
                let hard_negatives = cands
                    .into_iter()
                    .filter(|c| c != tool_name)
                    .collect();
                (q, hard_negatives)
            }),
            false => None,
        }
    }

    pub(crate) fn snapshot_session_world_state(&self, session_id: &str) -> zenko_core::WorldState {
        let ctrl = self.session_control(session_id);
        ctrl.world_state
            .lock()
            .ok()
            .map(|ws| ws.clone())
            .unwrap_or_default()
    }

    pub(crate) fn apply_session_world_effects(
        &self,
        session_id: &str,
        add_effects: &[String],
        del_effects: &[String],
    ) {
        if add_effects.is_empty() && del_effects.is_empty() {
            return;
        }
        let ctrl = self.session_control(session_id);
        if let Ok(mut ws) = ctrl.world_state.lock() {
            ws.apply_effects(add_effects, del_effects);
        }
    }

    pub(crate) fn session_world_missing_preconditions(
        &self,
        session_id: &str,
        preconditions: &[String],
    ) -> Vec<String> {
        if preconditions.is_empty() {
            return Vec::new();
        }
        let ctrl = self.session_control(session_id);
        ctrl.world_state
            .lock()
            .ok()
            .map(|ws| {
                ws.missing(preconditions)
                    .into_iter()
                    .map(String::from)
                    .collect()
            })
            .unwrap_or_else(|| preconditions.to_vec())
    }

    pub(crate) fn store_session_ifc_handle(
        &self,
        session_id: &str,
        prefix: &str,
        raw: impl Into<String>,
        label: zenko_core::IfcLabel,
        provenance: impl Into<String>,
    ) -> String {
        let ctrl = self.session_control(session_id);
        match ctrl.ifc_handles.lock() {
            Ok(mut handles) => handles.store_handle(prefix, raw, label, provenance),
            Err(poisoned) => poisoned
                .into_inner()
                .store_handle(prefix, raw, label, provenance),
        }
    }

    pub(crate) fn inspect_session_ifc_args(
        &self,
        session_id: &str,
        args: &Value,
    ) -> (Value, zenko_core::IfcLabel, Vec<String>) {
        let ctrl = self.session_control(session_id);
        match ctrl.ifc_handles.lock() {
            Ok(handles) => handles.inspect_and_resolve_args(args, zenko_core::IfcLabel::TRUSTED_PUBLIC),
            Err(poisoned) => poisoned
                .into_inner()
                .inspect_and_resolve_args(args, zenko_core::IfcLabel::TRUSTED_PUBLIC),
        }
    }

    pub(crate) fn approval_signing_key(&self) -> Vec<u8> {
        let cfg = self.config();
        if let Ok(bytes) = std::fs::read(cfg.vault_key_path())
            && bytes.len() >= 16
        {
            return bytes;
        }
        if let Ok(Some(saved)) = self.store.get_kv(zenko_core::TOOL_APPROVAL_SIGNING_KEY_KV)
            && saved.len() >= 16
        {
            return saved.into_bytes();
        }
        let generated = format!("{}{}", new_id(), new_id());
        let _ = self
            .store
            .set_kv(zenko_core::TOOL_APPROVAL_SIGNING_KEY_KV, &generated);
        generated.into_bytes()
    }

    pub(crate) fn record_security_audit(
        &self,
        session_id: &str,
        kind: zenko_core::SecurityAuditEventKind,
        tool_name: Option<&str>,
        detail: impl Into<String>,
        metadata: Value,
    ) {
        self.security_audit.record(zenko_core::SecurityAuditEvent::now(
            session_id, kind, tool_name, detail, metadata,
        ));
    }

    pub(crate) fn active_model_override_for_session(&self, session_id: &str) -> Option<String> {
        let live = self
            .session_control(session_id)
            .active_turn_model
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .filter(|m| !m.trim().is_empty());
        if live.is_some() {
            return live;
        }
        self.store
            .get_session(session_id)
            .ok()
            .flatten()
            .and_then(|s| s.model_override)
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
    }

    pub(crate) fn frozen_tool_demotions_for(&self, session_id: &str) -> Option<BTreeSet<String>> {
        if let Some(cached) = self
            .frozen_tool_demotions
            .lock()
            .ok()
            .and_then(|map| map.get(session_id).cloned())
        {
            return Some(cached);
        }
        let kv_key = format!("{}{session_id}", zenko_core::PREFIX_FROZEN_DEMOTIONS_KV_PREFIX);
        let raw = self.store.get_kv(&kv_key).ok().flatten()?;
        let parsed: BTreeSet<String> = serde_json::from_str(&raw).ok()?;
        if let Ok(mut map) = self.frozen_tool_demotions.lock() {
            map.insert(session_id.to_string(), parsed.clone());
        }
        Some(parsed)
    }

    pub(crate) fn set_frozen_tool_demotions(&self, session_id: &str, demotions: BTreeSet<String>) {
        if let Ok(raw) = serde_json::to_string(&demotions) {
            let kv_key = format!("{}{session_id}", zenko_core::PREFIX_FROZEN_DEMOTIONS_KV_PREFIX);
            let _ = self.store.set_kv(&kv_key, &raw);
        }
        if let Ok(mut map) = self.frozen_tool_demotions.lock() {
            map.insert(session_id.to_string(), demotions);
        }
    }

    pub(crate) fn hydrate_session_prefix_cache(&self, session_id: &str) {
        if self.prefix_cache.has_chain(session_id) {
            return;
        }
        let kv_key = format!("{}{session_id}", zenko_core::PREFIX_CACHE_STATE_KV_PREFIX);
        if let Ok(Some(raw)) = self.store.get_kv(&kv_key)
            && let Ok(saved) =
                serde_json::from_str::<crate::prefix_cache::PersistedPrefixCacheState>(&raw)
        {
            self.prefix_cache.hydrate_persisted_state(session_id, saved);
        }
    }

    pub(crate) fn persist_session_prefix_cache(&self, session_id: &str) {
        if let Some(state) = self.prefix_cache.export_persisted_state(session_id)
            && let Ok(raw) = serde_json::to_string(&state)
        {
            let kv_key = format!("{}{session_id}", zenko_core::PREFIX_CACHE_STATE_KV_PREFIX);
            let _ = self.store.set_kv(&kv_key, &raw);
        }
    }

    pub(crate) fn mark_session_untrusted_taint(&self, session_id: &str) {
        let ctrl = self.session_control(session_id);
        ctrl.tainted_by_untrusted_output
            .store(true, Ordering::Release);
    }

    pub(crate) fn reset_session_untrusted_taint(&self, session_id: &str) {
        let ctrl = self.session_control(session_id);
        ctrl.tainted_by_untrusted_output
            .store(false, Ordering::Release);
    }

    pub(crate) fn is_session_untrusted_tainted(&self, session_id: &str) -> bool {
        let ctrl = self.session_control(session_id);
        ctrl.tainted_by_untrusted_output.load(Ordering::Acquire)
    }

    pub(crate) fn elevate_session_confidentiality(
        &self,
        session_id: &str,
        tier: zenko_core::ConfidentialityTier,
    ) {
        let ctrl = self.session_control(session_id);
        ctrl.confidentiality_tier
            .fetch_max(tier as u8, Ordering::AcqRel);
    }

    pub(crate) fn session_confidentiality(
        &self,
        session_id: &str,
    ) -> zenko_core::ConfidentialityTier {
        let ctrl = self.session_control(session_id);
        zenko_core::ConfidentialityTier::from_u8(ctrl.confidentiality_tier.load(Ordering::Acquire))
    }

    pub(crate) fn approve_session_ifc_tool(&self, session_id: &str, tool_name: &str) {
        let ctrl = self.session_control(session_id);
        if let Ok(mut set) = ctrl.ifc_approved_tools.lock() {
            set.insert(tool_name.to_string());
        }
    }

    pub(crate) fn is_session_ifc_tool_approved(&self, session_id: &str, tool_name: &str) -> bool {
        let ctrl = self.session_control(session_id);
        ctrl.ifc_approved_tools
            .lock()
            .ok()
            .is_some_and(|set| set.contains(tool_name))
    }

    pub(crate) fn mark_session_skill_loaded(&self, session_id: &str, slug: &str) {
        let trimmed = slug.trim();
        if trimmed.is_empty() {
            return;
        }
        let ctrl = self.session_control(session_id);
        if let Ok(mut set) = ctrl.loaded_skills.lock()
            && set.len() < zenko_core::SESSION_LOADED_SKILLS_MAX
        {
            set.insert(trimmed.to_ascii_lowercase());
        }
        if let Ok(mut ws) = ctrl.world_state.lock() {
            ws.insert(&zenko_core::WorldState::skill_loaded_predicate(trimmed));
        }
    }

    pub(crate) fn snapshot_session_loaded_skills(&self, session_id: &str) -> BTreeSet<String> {
        let ctrl = self.session_control(session_id);
        ctrl.loaded_skills
            .lock()
            .ok()
            .map(|set| set.clone())
            .unwrap_or_default()
    }

    pub(crate) fn clear_session_loaded_skills(&self, session_id: &str) {
        let ctrl = self.session_control(session_id);
        if let Ok(mut set) = ctrl.loaded_skills.lock() {
            set.clear();
        }
        if let Ok(mut ws) = ctrl.world_state.lock() {
            ws.clear_skill_predicates();
        }
        if let Ok(mut dedup) = ctrl.context_dedup.lock() {
            dedup.clear();
        }
    }

    pub(crate) fn next_session_recall_turn(&self, session_id: &str) -> usize {
        let ctrl = self.session_control(session_id);
        ctrl.recall_turn_counter
            .fetch_add(1, Ordering::AcqRel)
            .saturating_add(1)
    }

    pub(crate) fn classify_session_context_dedup(
        &self,
        session_id: &str,
        uri: &str,
        turn_idx: usize,
    ) -> zenko_memory::DedupAction {
        let ctrl = self.session_control(session_id);
        ctrl.context_dedup
            .lock()
            .ok()
            .map(|mut win| win.classify_and_record(uri, turn_idx))
            .unwrap_or(zenko_memory::DedupAction::EmitFull)
    }

    pub(crate) fn snapshot_anchored_reminders(
        &self,
        session_id: &str,
    ) -> HashMap<String, Vec<String>> {
        let ctrl = self.session_control(session_id);
        let Ok(mut guard) = ctrl.anchored_reminders.lock() else {
            return HashMap::new();
        };
        if guard.is_empty() {
            let kv_key = format!(
                "{}{session_id}",
                zenko_core::PREFIX_ANCHORED_REMINDERS_KV_PREFIX
            );
            if let Ok(Some(raw)) = self.store.get_kv(&kv_key)
                && let Ok(restored) = serde_json::from_str::<HashMap<String, Vec<String>>>(&raw)
                && !restored.is_empty()
            {
                *guard = restored;
            }
        }
        guard.clone()
    }

    pub(crate) fn record_anchored_reminder(
        &self,
        session_id: &str,
        anchor_event_id: &str,
        reminder: String,
    ) {
        let ctrl = self.session_control(session_id);
        let serialized = match ctrl.anchored_reminders.lock() {
            Ok(mut map) => {
                if map.is_empty() {
                    let kv_key = format!(
                        "{}{session_id}",
                        zenko_core::PREFIX_ANCHORED_REMINDERS_KV_PREFIX
                    );
                    if let Ok(Some(raw)) = self.store.get_kv(&kv_key)
                        && let Ok(restored) =
                            serde_json::from_str::<HashMap<String, Vec<String>>>(&raw)
                    {
                        *map = restored;
                    }
                }
                if map.len() >= zenko_core::PREFIX_ANCHORED_REMINDERS_MAX_PER_SESSION
                    && !map.contains_key(anchor_event_id)
                    && let Some(oldest_key) = map.keys().min().cloned()
                {
                    map.remove(&oldest_key);
                }
                map.entry(anchor_event_id.to_string())
                    .or_default()
                    .push(reminder);
                serde_json::to_string(&*map).ok()
            }
            Err(_) => None,
        };
        if let Some(json_str) = serialized {
            let kv_key = format!(
                "{}{session_id}",
                zenko_core::PREFIX_ANCHORED_REMINDERS_KV_PREFIX
            );
            let _ = self.store.set_kv(&kv_key, &json_str);
        }
    }

    pub(crate) fn record_quarantined_output(&self, session_id: &str) {
        let ctrl = self.session_control(session_id);
        ctrl.quarantined_outputs.fetch_add(1, Ordering::AcqRel);
    }

    pub(crate) fn session_quarantined_count(&self, session_id: &str) -> u64 {
        let ctrl = self.session_control(session_id);
        ctrl.quarantined_outputs.load(Ordering::Acquire)
    }

    pub(crate) fn last_succeeded_tool(&self, session_id: &str) -> Option<String> {
        let ctrl = self.session_control(session_id);
        ctrl.last_succeeded_tool
            .lock()
            .ok()
            .and_then(|slot| slot.clone())
    }

    pub(crate) fn swap_last_succeeded_tool(
        &self,
        session_id: &str,
        tool_name: &str,
    ) -> Option<String> {
        let ctrl = self.session_control(session_id);
        ctrl.last_succeeded_tool
            .lock()
            .ok()
            .and_then(|mut slot| slot.replace(tool_name.to_string()))
    }

    pub(crate) fn has_installed_skills(&self) -> bool {
        self.snapshots
            .list_skills()
            .map(|list| !list.is_empty())
            .unwrap_or(false)
    }

    #[cfg(test)]
    pub(crate) fn coerce_tool_call_args(&self, tool_name: &str, args: Value) -> Value {
        self.coerce_tool_call_args_tracked(tool_name, args).0
    }

    pub(crate) fn coerce_tool_call_args_tracked(
        &self,
        tool_name: &str,
        args: Value,
    ) -> (Value, bool) {
        let (mut coerced, mut was_coerced) = match self.tools.get(tool_name) {
            Some(tool) => {
                let is_ro = tool.concurrency() == zenko_core::ToolConcurrency::Shared;
                zenko_tools::coerce::coerce_and_repair_args_for_tool(
                    args,
                    &tool.spec().parameters,
                    is_ro,
                )
            }
            None => (args, false),
        };
        if tool_name == TOOL_INVOKE_TOOL
            && let Some((inner_name, _)) = zenko_core::peek_invoke_proxy_target(&coerced)
            && let Some(inner_tool) = self.tools.get(inner_name)
        {
            let schema = inner_tool.spec().parameters;
            let inner_is_ro = inner_tool.concurrency() == zenko_core::ToolConcurrency::Shared;
            let arg_key = match coerced.get("args").is_some() {
                true => "args",
                false => "arguments",
            };
            if let Some(obj) = coerced.as_object_mut()
                && let Some(raw_inner) = obj.remove(arg_key)
            {
                let (repaired, inner_changed) =
                    zenko_tools::coerce::coerce_and_repair_args_for_tool(
                        raw_inner,
                        &schema,
                        inner_is_ro,
                    );
                was_coerced |= inner_changed;
                obj.insert("args".into(), repaired);
            }
        }
        // Also coerce inner `batch_tools` step payloads upfront so pre-mutation checkpoint
        // detection and role/read-only classifiers inspect clean normalized arguments.
        if tool_name == TOOL_BATCH_TOOLS
            && let Some(calls) = coerced.get_mut("calls").and_then(Value::as_array_mut)
        {
            for item in calls.iter_mut() {
                let raw_name = item
                    .get("tool")
                    .or_else(|| item.get("name"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                let inner_name = zenko_core::resolve_tool_name_alias(raw_name).to_string();
                if inner_name.is_empty() || inner_name == TOOL_BATCH_TOOLS {
                    continue;
                }
                if let Some(inner_tool) = self.tools.get(&inner_name) {
                    let schema = inner_tool.spec().parameters;
                    let arg_key = match item.get("args").is_some() {
                        true => "args",
                        false => "arguments",
                    };
                    if let Some(obj) = item.as_object_mut()
                        && let Some(raw_inner) = obj.remove(arg_key)
                    {
                        let inner_is_ro =
                            inner_tool.concurrency() == zenko_core::ToolConcurrency::Shared;
                        let (repaired, inner_changed) =
                            zenko_tools::coerce::coerce_and_repair_args_for_tool(
                                raw_inner,
                                &schema,
                                inner_is_ro,
                            );
                        was_coerced |= inner_changed;
                        obj.insert("args".to_string(), repaired);
                    }
                }
            }
        }
        (coerced, was_coerced)
    }

    /// Ensures the managed local server (`llama_cpp` / `ollama` / `custom`) is running and aligned
    /// whenever a turn starts or escalates mid-turn to a different local GGUF model.
    pub(crate) async fn ensure_local_runtime_for_model(
        &self,
        cfg: &ZenkoConfig,
        model: &str,
    ) -> Result<Option<String>> {
        let (provider_desc, bare_model) = self.resolve_route_target(model, None);
        let resolved = self
            .local_runtimes
            .ensure_for_provider_model(cfg, provider_desc.id, bare_model)
            .await?;
        if let Some(matched_entry) = cfg.provider.find_local_runtime(provider_desc.id, bare_model)
            && !matched_entry.base_url.trim().is_empty()
            && provider_desc.id.eq_ignore_ascii_case(&cfg.provider.kind)
        {
            self.provider.update_provider(
                Some(provider_desc.id.to_string()),
                Some(matched_entry.base_url.clone()),
                None,
            );
        }
        Ok(resolved)
    }

    /// 1-Shot GBNF Constrained Repair Micro-Retry (`llama_cpp` only):
    /// When a local model emits unrecoverable `{"_raw": "..."}` JSON arguments that even our
    /// zero-regex repair state machine could not parse, issues ONE fast constrained call with
    /// `tools: []` and exact single-tool GBNF grammar to turn the broken text into valid JSON.
    pub(crate) async fn repair_raw_tool_args_with_gbnf(
        &self,
        cfg: &ZenkoConfig,
        session_id: &str,
        model: &str,
        tool_name: &str,
        raw_payload: &str,
        cancel: &CancellationToken,
    ) -> Option<Value> {
        let tool = self.tools.get(tool_name)?;
        let spec = tool.spec();
        let compiled = zenko_providers::gbnf::compile_single_tool_args_gbnf(&spec)?;
        let is_ro = tool.concurrency() == zenko_core::ToolConcurrency::Shared;
        let tscg = zenko_tools::tscg::compile_tool_tscg(&spec, None);
        let req = ChatRequest {
            session_id: format!("gbnf_repair_{session_id}"),
            model: model.to_string(),
            fallbacks: Vec::new(),
            system_prompt: "Output ONLY a single valid JSON object matching the required tool arguments schema.".into(),
            messages: vec![ChatMessage {
                role: EventRole::User,
                content: format!(
                    "Tool signature: {}\nMalformed arguments:\n{}\nEmit ONLY the corrected JSON object.",
                    tscg.signature,
                    compact_preview(raw_payload, 1_200)
                ),
                reasoning_content: None,
                reasoning_items: Vec::new(),
                tool_calls: Vec::new(),
                tool_call_id: None,
                name: None,
                images: Vec::new(),
            }],
            tools: Vec::new(),
            disable_tool_calls: false,
            temperature: 0.0,
            max_tokens: zenko_core::LOCAL_GBNF_REPAIR_MAX_TOKENS,
            enable_streaming: false,
            enable_prompt_caching: false,
            sticky_session_routing: false,
            provider_sort: cfg.provider.provider_sort.clone(),
            reasoning_effort: None,
            prompt_cache_key: None,
            output_schema: None,
            disable_strict_schemas: false,
            preserve_vision_payload: false,
            cache_salt: None,
            skip_kv_cache_save: true,
            prompt_cache_ttl: None,
            llama_slot_id: None,
            llama_n_keep: None,
            local_controls: zenko_core::LocalInferenceControls {
                grammar: Some(compiled.grammar),
                grammar_lazy: false,
                grammar_triggers: Vec::new(),
                tool_choice_override: None,
                omit_temperature: false,
                sampling: Some(zenko_core::LocalSamplingOverrides {
                    temperature: Some(0.0),
                    ..Default::default()
                }),
                chat_template_kwargs: Some(serde_json::json!({ "enable_thinking": false })),
                parallel_tool_calls: None,
                thinking_budget_tokens: Some(0),
            },
        };
        let repaired_text = tokio::time::timeout(Duration::from_secs(20), async {
            let mut stream = self.provider.stream_chat(req, cancel.clone()).await.ok()?;
            let mut text = String::new();
            while let Some(item) = stream.next().await {
                if let Ok(LlmDelta::Text(chunk)) = item {
                    text.push_str(&chunk);
                }
            }
            Some(text)
        })
        .await
        .ok()??;
        let parsed = zenko_tools::coerce::repair_json_value(&repaired_text)
            .filter(Value::is_object)?;
        let (coerced, _) =
            zenko_tools::coerce::coerce_and_repair_args_for_tool(parsed, &spec.parameters, is_ro);
        coerced.is_object().then_some(coerced)
    }

    pub fn list_model_reliability(&self, limit: usize) -> Result<Vec<ModelReliabilityRecord>> {
        self.store.list_model_reliability(limit)
    }

    pub fn run_self_improvement_eval(
        &self,
        workspace_override: Option<&Path>,
        case_limit: usize,
    ) -> Result<zenko_core::SelfImprovementEvalReport> {
        let cfg = self.config();
        let ws = workspace_override
            .map(Path::to_path_buf)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let snaps = SnapshotManager::new(cfg.resolved_data_dir(), &ws)
            .with_hub_dir(cfg.resolved_hub_dir());
        crate::eval::run_self_improvement_eval(&self.store, &snaps, &cfg.skills, &ws, case_limit)
    }

    pub fn run_harness_audit(
        &self,
        workspace_override: Option<&Path>,
    ) -> Result<zenko_core::HarnessAuditReport> {
        let cfg = self.config();
        let ws = workspace_override
            .map(Path::to_path_buf)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let snaps = SnapshotManager::new(cfg.resolved_data_dir(), &ws)
            .with_hub_dir(cfg.resolved_hub_dir());
        let known_tools: BTreeSet<String> = self
            .tools
            .specs()
            .into_iter()
            .map(|s| s.name)
            .collect();
        crate::audit::run_harness_audit(
            &cfg,
            &self.config_path,
            &self.vault,
            &snaps,
            &ws,
            Some(&known_tools),
        )
    }

    pub fn hook_profile_status(&self) -> zenko_core::HookProfileStatus {
        let cfg = self.config();
        crate::quality_hooks::build_hook_profile_status(&cfg)
    }

    pub fn evolve_instincts(
        &self,
        workspace_override: Option<&Path>,
        dry_run: bool,
    ) -> Result<zenko_core::InstinctEvolutionReport> {
        let cfg = self.config();
        let ws = workspace_override
            .map(Path::to_path_buf)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let repo_root = resolve_git_root(&ws);
        let scope = project_scope_for_workspace(&repo_root);
        let snaps = SnapshotManager::new(cfg.resolved_data_dir(), &ws)
            .with_hub_dir(cfg.resolved_hub_dir());
        let known_secrets = self.vault.all_values();
        let rep = crate::economy::run_instinct_evolution(
            &self.store,
            &snaps,
            &cfg.skills,
            &scope,
            &known_secrets,
            dry_run,
            Utc::now(),
        )?;
        if !dry_run {
            for cl in rep.clusters.iter().filter(|c| c.drafted) {
                self.notify_skill_updated(&cl.proposed_slug, "evolved", "draft");
            }
        }
        Ok(rep)
    }

    pub fn update_hook_profile(
        &self,
        req: &zenko_core::HookProfileUpdateRequest,
    ) -> Result<zenko_core::HookProfileStatus> {
        let updated = self.update_config(|cfg| {
            if let Some(profile) = req.profile {
                cfg.policy.hook_profile = profile;
            }
            if let Some(ref disabled) = req.disabled_hooks {
                let mut dedup: BTreeSet<String> = BTreeSet::new();
                for item in disabled {
                    let norm = item.trim().to_ascii_lowercase();
                    if !norm.is_empty() {
                        dedup.insert(norm);
                    }
                }
                cfg.policy.disabled_hooks = dedup.into_iter().collect();
            }
            if let Some(ref id) = req.disable_hook {
                let norm = id.trim().to_ascii_lowercase();
                if !norm.is_empty()
                    && !cfg
                        .policy
                        .disabled_hooks
                        .iter()
                        .any(|x| x.eq_ignore_ascii_case(&norm))
                {
                    cfg.policy.disabled_hooks.push(norm);
                }
            }
            if let Some(ref id) = req.enable_hook {
                let norm = id.trim().to_ascii_lowercase();
                cfg.policy
                    .disabled_hooks
                    .retain(|x| !x.eq_ignore_ascii_case(&norm));
            }
        })?;
        Ok(crate::quality_hooks::build_hook_profile_status(&updated))
    }

    pub fn export_capability_pack(
        &self,
        workspace_override: Option<&Path>,
        req: &zenko_core::CapabilityPackExportRequest,
    ) -> Result<zenko_core::CapabilityPack> {
        let cfg = self.config();
        let data_dir = cfg.resolved_data_dir();
        let ws = workspace_override
            .map(Path::to_path_buf)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let snaps = SnapshotManager::new(&data_dir, &ws).with_hub_dir(cfg.resolved_hub_dir());
        let known_secrets = self.vault.all_values();
        zenko_memory::export_capability_pack(
            &self.store,
            &snaps,
            &cfg.skills,
            &data_dir,
            &ws,
            req,
            &known_secrets,
        )
    }

    pub fn recommend_starter_packs(
        &self,
        workspace_override: Option<&Path>,
    ) -> zenko_core::StarterPackRecommendationReport {
        let cfg = self.config();
        let data_dir = cfg.resolved_data_dir();
        let ws = workspace_override
            .map(Path::to_path_buf)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let snaps = SnapshotManager::new(&data_dir, &ws).with_hub_dir(cfg.resolved_hub_dir());
        zenko_memory::recommend_starter_packs(&snaps, &cfg.skills, &data_dir, &ws)
    }

    pub fn install_starter_pack(
        &self,
        workspace_override: Option<&Path>,
        req: &zenko_core::StarterPackInstallRequest,
    ) -> Result<zenko_core::CapabilityPackImportReport> {
        let cfg = self.config();
        let ws = workspace_override
            .map(Path::to_path_buf)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let pack = zenko_memory::build_starter_pack_for_workspace(
            &req.pack_id,
            Some(&ws),
            req.skills_only,
            req.workflows_only,
        )?;
        self.import_capability_pack(
            workspace_override,
            &pack,
            req.workspace_scope,
            req.activate,
        )
    }

    pub fn import_capability_pack(
        &self,
        workspace_override: Option<&Path>,
        pack: &zenko_core::CapabilityPack,
        workspace_scope: bool,
        activate: bool,
    ) -> Result<zenko_core::CapabilityPackImportReport> {
        let cfg = self.config();
        let data_dir = cfg.resolved_data_dir();
        let ws = workspace_override
            .map(Path::to_path_buf)
            .unwrap_or_else(|| cfg.resolved_workspace_dir());
        let snaps = SnapshotManager::new(&data_dir, &ws).with_hub_dir(cfg.resolved_hub_dir());
        let known_secrets = self.vault.all_values();
        let report = zenko_memory::import_capability_pack(
            &self.store,
            &snaps,
            &cfg.skills,
            &data_dir,
            &ws,
            pack,
            workspace_scope,
            activate,
            &known_secrets,
            |argv| {
                crate::policy::evaluate_verify_command_safety(&cfg.policy, argv)
                    .map_err(ZenkoError::PolicyDenied)
            },
        )?;
        if report.imported_workflows > 0 {
            let status_str = match activate {
                true => "active",
                false => "draft",
            };
            self.notify_workflow_updated(&report.pack_name, "pack_import", status_str);
        }
        Ok(report)
    }

    pub fn host_snapshot(&self, ensure_fresh: bool) -> Result<zenko_core::HostSnapshot> {
        let ws = self.config().resolved_workspace_dir();
        match ensure_fresh {
            true => zenko_memory::sync_host_environment(&self.store, &ws, false),
            false => self
                .store
                .host_snapshot(zenko_core::HOST_DEFAULT_LIST_LIMIT),
        }
    }

    pub fn refresh_host_environment(&self) -> Result<zenko_core::HostSnapshot> {
        let ws = self.config().resolved_workspace_dir();
        zenko_memory::sync_host_environment(&self.store, &ws, true)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn bookmark_host_dir(
        &self,
        alias: &str,
        path: &str,
        category: &str,
        tags: Vec<String>,
        trust_tier: zenko_core::HostDirTrustTier,
        source: zenko_core::HostDirSource,
        description: &str,
    ) -> Result<zenko_core::HostDirBookmark> {
        let trimmed = path.trim();
        let expanded = if let Some(rest) = trimmed.strip_prefix("~/") {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(|h| PathBuf::from(h).join(rest).display().to_string())
                .unwrap_or_else(|| trimmed.to_string())
        } else {
            trimmed.to_string()
        };
        let p = Path::new(&expanded);
        if !p.is_dir() {
            return Err(ZenkoError::NotFound(format!(
                "directory `{expanded}` does not exist on disk"
            )));
        }
        let canonical = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
        let bm = zenko_core::HostDirBookmark {
            alias: alias.to_string(),
            path: canonical.display().to_string(),
            category: category.to_string(),
            tags,
            trust_tier,
            source,
            description: description.to_string(),
            use_count: 1,
            exists: true,
            verified_at: Utc::now(),
        };
        self.store.upsert_host_dir(&bm)
    }

    pub async fn desktop_open(
        &self,
        req: zenko_core::HostDesktopOpenRequest,
        cancel: CancellationToken,
    ) -> Result<zenko_core::HostDesktopOpenOutcome> {
        let cfg = self.config();
        let ws = cfg.resolved_workspace_dir();
        crate::host_launch::execute_desktop_open(&self.store, &cfg.policy, &ws, req, cancel).await
    }

    pub fn cancel_all_sessions(&self) {
        if let Ok(map) = self.active_cancels.lock() {
            for (_, tok) in map.values() {
                tok.cancel();
            }
        }
    }

    pub fn resolve_approval(
        &self,
        approval_id: &str,
        decision: ApprovalDecision,
        resolved_by: &str,
    ) -> Result<Option<ApprovalRecord>> {
        let rec = self
            .store
            .resolve_approval(approval_id, decision, resolved_by)?;
        if let Some(ref r) = rec {
            match decision {
                ApprovalDecision::AlwaysAllow => {
                    if let Ok(mut set) = self.always_allowed.write() {
                        set.insert(r.tool_name.clone());
                    }
                    self.approve_session_ifc_tool(&r.session_id, &r.tool_name);
                }
                ApprovalDecision::Approve => {
                    self.approve_session_ifc_tool(&r.session_id, &r.tool_name);
                }
                ApprovalDecision::Deny => {}
            }
            if let Ok(mut map) = self.pending_approvals.lock()
                && let Some((_, tx)) = map.remove(approval_id) {
                    let _ = tx.send(decision);
                }
            self.emit(AgentEvent::ToolApprovalResolved {
                approval_id: approval_id.to_string(),
                session_id: r.session_id.clone(),
                decision,
                resolved_by: resolved_by.to_string(),
            });
        }
        Ok(rec)
    }

}

fn is_workspace_mutating_call(tc: &ToolCall) -> Option<&str> {
    let name = zenko_core::resolve_tool_name_alias(tc.name.as_str());
    match name {
        n if MUTATING_FILE_TOOLS.contains(&n) => {
            // Skip workspace `shadow_git` snapshots when a file edit exclusively targets `hub:`
            // (which lives outside `workspace_dir` and would otherwise produce an empty checkpoint).
            let targets_hub_only = tc
                .arguments
                .get("path")
                .and_then(Value::as_str)
                .map(str::trim)
                .is_some_and(|p| p.starts_with(zenko_core::HUB_PATH_PREFIX));
            match targets_hub_only {
                true => None,
                false => Some(n),
            }
        }
        TOOL_INVOKE_TOOL => {
            let (inner_name, inner_args) = zenko_core::peek_invoke_proxy_target(&tc.arguments)?;
            let inner_tc = ToolCall::new("", inner_name, inner_args.clone());
            is_workspace_mutating_call(&inner_tc).map(|_| TOOL_INVOKE_TOOL)
        }
        TOOL_BATCH_TOOLS => {
            for (inner_name, inner_args) in zenko_core::extract_batch_call_targets(&tc.arguments) {
                let inner_tc = ToolCall::new("", inner_name, inner_args.clone());
                if is_workspace_mutating_call(&inner_tc).is_some() {
                    return Some(TOOL_BATCH_TOOLS);
                }
            }
            None
        }
        TOOL_SHELL_EXEC => {
            let cmd = tc
                .arguments
                .get("command")
                .and_then(Value::as_str)
                .unwrap_or("");
            match is_read_only_shell_command(cmd) {
                true => None,
                false => Some(name),
            }
        }
        zenko_core::TOOL_SCRIPT_BLOCK => {
            let action = tc
                .arguments
                .get("action")
                .and_then(Value::as_str)
                .and_then(zenko_core::ScriptBlockAction::parse);
            match action {
                Some(zenko_core::ScriptBlockAction::Run) => Some(name),
                _ => None,
            }
        }
        TOOL_GIT => match is_git_tool_args_mutating(&tc.arguments) {
            true => Some(name),
            false => None,
        },
        TOOL_LSP => match is_lsp_tool_args_mutating(&tc.arguments) {
            true => Some(name),
            false => None,
        },
        zenko_core::TOOL_CODE_REFACTOR => match zenko_core::is_code_refactor_args_mutating(&tc.arguments) {
            true => Some(name),
            false => None,
        },
        zenko_core::TOOL_PROJECT_BRAIN => match zenko_core::is_brain_tool_args_mutating(&tc.arguments) {
            true => Some(name),
            false => None,
        },
        zenko_core::TOOL_KNOWLEDGE_CATALOG => match zenko_core::is_okf_tool_args_mutating(&tc.arguments) {
            true => Some(name),
            false => None,
        },
        zenko_core::TOOL_ARCH_MAP => match zenko_core::is_arch_map_args_mutating(&tc.arguments) {
            true => Some(name),
            false => None,
        },
        zenko_core::TOOL_SKILL_MANAGE => match zenko_core::is_skill_manage_args_mutating(&tc.arguments) {
            true => Some(name),
            false => None,
        },
        zenko_core::TOOL_SKILL_COMPILE => match zenko_core::is_skill_compile_args_mutating(&tc.arguments) {
            true => Some(name),
            false => None,
        },
        TOOL_AGENT_WORKTREE => {
            let action = tc
                .arguments
                .get("action")
                .and_then(Value::as_str)
                .and_then(WorktreeAction::parse);
            match action {
                Some(WorktreeAction::Merge) => Some(name),
                _ => None,
            }
        }
        TOOL_DELEGATE_CODEX | TOOL_DELEGATE_GEMINI => {
            match tc.arguments.get("read_only").and_then(Value::as_bool) {
                Some(true) => None,
                _ => Some(name),
            }
        }
        TOOL_SPAWN_AGENT => {
            let ws_mode = tc
                .arguments
                .get("workspace")
                .and_then(Value::as_str)
                .map(SubagentWorkspaceMode::from_str_loose)
                .unwrap_or(SubagentWorkspaceMode::Inherit);
            match (
                zenko_core::is_scoped_tool_call_mutating(TOOL_SPAWN_AGENT, &tc.arguments),
                ws_mode,
            ) {
                (true, SubagentWorkspaceMode::Inherit) => Some(name),
                _ => None,
            }
        }
        _ => None,
    }
}

fn agent_event_session_id(ev: &AgentEvent) -> Option<&str> {
    match ev {
        AgentEvent::SessionUpdated { session_id, .. }
        | AgentEvent::UserMessageAccepted { session_id, .. }
        | AgentEvent::ThinkingDelta { session_id, .. }
        | AgentEvent::TextDelta { session_id, .. }
        | AgentEvent::ToolCallStarted { session_id, .. }
        | AgentEvent::ToolApprovalResolved { session_id, .. }
        | AgentEvent::ToolCallFinished { session_id, .. }
        | AgentEvent::TurnCompleted { session_id, .. }
        | AgentEvent::TurnError { session_id, .. }
        | AgentEvent::SteeringAccepted { session_id, .. }
        | AgentEvent::QueueUpdated { session_id, .. }
        | AgentEvent::OrchestratorUpdated { session_id, .. }
        | AgentEvent::BrainstormRecorded { session_id, .. }
        | AgentEvent::PlanUpdated { session_id, .. }
        | AgentEvent::ClarificationResolved { session_id, .. }
        | AgentEvent::SessionTasksUpdated { session_id, .. }
        | AgentEvent::PlanApproved { session_id, .. } => Some(session_id.as_str()),
        AgentEvent::CheckpointCreated { checkpoint } => Some(checkpoint.session_id.as_str()),
        AgentEvent::SessionRewound { report } => Some(report.session_id.as_str()),
        AgentEvent::ToolApprovalRequested { approval } => Some(approval.session_id.as_str()),
        AgentEvent::ClarificationRequested { clarification } => Some(clarification.session_id.as_str()),
        AgentEvent::JobUpdated { job } => Some(job.session_id.as_str()),
        AgentEvent::JobOutputDelta { session_id, .. } => Some(session_id.as_str()),
        AgentEvent::SubagentSpawned { agent } | AgentEvent::SubagentCompleted { agent } => {
            Some(agent.parent_session_id.as_str())
        }
        AgentEvent::SubagentMessage { message } => Some(message.to_session_id.as_str()),
        AgentEvent::GoalLoopUpdated { goal } => Some(goal.session_id.as_str()),
        AgentEvent::GatewayPaired { .. }
        | AgentEvent::McpServersUpdated { .. }
        | AgentEvent::SkillUpdated { .. }
        | AgentEvent::WorkflowUpdated { .. }
        | AgentEvent::Telemetry(_)
        | AgentEvent::Log(_) => None,
    }
}

fn append_cache_safe_reminder(messages: &mut Vec<ChatMessage>, reminder: String) {
    let wrapped = format!("<system_reminder>\n{reminder}\n</system_reminder>");
    match messages.last_mut() {
        Some(last) if last.role == EventRole::User => {
            if !last.content.is_empty() {
                last.content.push_str("\n\n");
            }
            last.content.push_str(&wrapped);
        }
        _ => {
            messages.push(ChatMessage {
                role: EventRole::User,
                content: wrapped,
                reasoning_content: None,
                reasoning_items: Vec::new(),
                tool_calls: Vec::new(),
                tool_call_id: None,
                name: None,
                images: Vec::new(),
            });
        }
    }
}

fn events_to_chat_messages_with_reminders(
    events: &[&SessionEvent],
    active_model: &str,
    anchored_reminders: &HashMap<String, Vec<String>>,
) -> Vec<ChatMessage> {
    use base64::Engine as _;
    let mut out = Vec::with_capacity(events.len());
    // Attach at most the latest N screenshot images from disk so vision-capable models directly see the browser
    // without bloating SQLite or earlier turns' context windows.
    let mut vision_event_indices: Vec<usize> = events
        .iter()
        .enumerate()
        .filter(|(_, ev)| {
            ev.role == EventRole::Tool
                && ev
                    .content_json
                    .get("image_path")
                    .and_then(Value::as_str)
                    .is_some_and(|p| !p.trim().is_empty())
        })
        .map(|(idx, _)| idx)
        .collect();
    // Epoch-quantized retention for visual tool screenshots: advance eviction only in multiples
    // of `VISION_HISTORY_RETENTION_EPOCH_QUANTUM` so consecutive visual renders keep a
    // byte-identical KV prompt cache prefix instead of sliding 1-by-1 and busting KV cache.
    let tool_vision_quantum = zenko_core::VISION_HISTORY_RETENTION_EPOCH_QUANTUM.max(1);
    if vision_event_indices.len() > zenko_core::ZBROWSER_VISION_MAX_ATTACHMENTS_PER_TURN {
        let excess =
            vision_event_indices.len() - zenko_core::ZBROWSER_VISION_MAX_ATTACHMENTS_PER_TURN;
        let keep_from = (excess / tool_vision_quantum) * tool_vision_quantum;
        if keep_from > 0 {
            vision_event_indices = vision_event_indices.split_off(keep_from);
        }
    }

    // Bound user-attached vision images replayed into the active context window so older turns
    // do not bloat prompt payloads while the latest user screenshots remain visible to vision models.
    let mut user_vision_refs: Vec<(usize, usize)> = Vec::new();
    for (ev_idx, ev) in events.iter().copied().enumerate() {
        if ev.role != EventRole::User {
            continue;
        }
        if let Some(arr) = ev.content_json.get("attachments").and_then(Value::as_array) {
            for (att_idx, item) in arr.iter().enumerate() {
                let is_img = item
                    .get("kind")
                    .and_then(Value::as_str)
                    .is_some_and(|k| k == "image")
                    || item
                        .get("mime_type")
                        .and_then(Value::as_str)
                        .is_some_and(|m| m.starts_with("image/"));
                let has_path = item
                    .get("saved_path")
                    .and_then(Value::as_str)
                    .is_some_and(|p| !p.trim().is_empty());
                if is_img && has_path {
                    user_vision_refs.push((ev_idx, att_idx));
                }
            }
        }
    }
    if user_vision_refs.len() > zenko_core::COMPOSER_VISION_MAX_IMAGES_PER_TURN {
        let excess = user_vision_refs.len() - zenko_core::COMPOSER_VISION_MAX_IMAGES_PER_TURN;
        let keep_from = (excess / tool_vision_quantum) * tool_vision_quantum;
        if keep_from > 0 {
            user_vision_refs = user_vision_refs.split_off(keep_from);
        }
    }

    let mut pending_images: Vec<zenko_core::ImageAttachment> = Vec::new();

    for (ev_idx, ev) in events.iter().copied().enumerate() {
        if ev.role != EventRole::Tool && !pending_images.is_empty() {
            out.push(ChatMessage {
                role: EventRole::User,
                content: "Attached browser screenshot(s) from the previous tool call for visual inspection.".into(),
                reasoning_content: None,
                reasoning_items: Vec::new(),
                tool_calls: Vec::new(),
                tool_call_id: None,
                name: None,
                images: std::mem::take(&mut pending_images),
            });
        }
        match ev.role {
            EventRole::User => {
                let mut text = ev
                    .content_json
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let mut user_images: Vec<zenko_core::ImageAttachment> = Vec::new();
                if let Some(raw_atts) = ev.content_json.get("attachments")
                    && let Ok(atts) = serde_json::from_value::<Vec<zenko_core::UserAttachment>>(raw_atts.clone())
                    && !atts.is_empty()
                {
                    let mut notes = String::new();
                    for (att_idx, att) in atts.iter().enumerate() {
                        let is_img = att.kind == zenko_core::UserAttachmentKind::Image
                            || att.mime_type.starts_with("image/");
                        if is_img
                            && user_vision_refs.contains(&(ev_idx, att_idx))
                            && let Some(path) = att.saved_path.as_deref()
                            && let Ok(bytes) = std::fs::read(path)
                            && !bytes.is_empty()
                            && bytes.len() <= zenko_core::COMPOSER_VISION_MAX_IMAGE_BYTES
                        {
                            let mime = match att.mime_type.starts_with("image/") {
                                true => att.mime_type.clone(),
                                false => "image/png".into(),
                            };
                            user_images.push(zenko_core::ImageAttachment {
                                mime_type: mime,
                                data_base64: base64::engine::general_purpose::STANDARD.encode(&bytes),
                                label: Some(att.name.clone()),
                            });
                        }
                        let loc = att
                            .workspace_path
                            .as_deref()
                            .or(att.saved_path.as_deref())
                            .unwrap_or("");
                        notes.push_str(&format!(
                            "\n- [{}] {} ({}, {} bytes{})",
                            att.kind.as_str(),
                            att.name,
                            att.mime_type,
                            att.size_bytes,
                            match loc.is_empty() {
                                true => String::new(),
                                false => format!(", path: {loc}"),
                            }
                        ));
                        if let Some(excerpt) = att.text_excerpt.as_deref()
                            && !excerpt.trim().is_empty()
                        {
                            notes.push_str("\n```\n");
                            notes.push_str(excerpt);
                            notes.push_str("\n```");
                        }
                    }
                    if !notes.is_empty() {
                        if !text.trim().is_empty() {
                            text.push_str("\n\n");
                        }
                        text.push_str("<attached_files>");
                        text.push_str(&notes);
                        text.push_str("\n</attached_files>");
                    }
                }
                out.push(ChatMessage {
                    role: EventRole::User,
                    content: text,
                    reasoning_content: None,
                    reasoning_items: Vec::new(),
                    tool_calls: Vec::new(),
                    tool_call_id: None,
                    name: None,
                    images: user_images,
                });
            }
            EventRole::Assistant => {
                let text = ev
                    .content_json
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let same_model = ev
                    .content_json
                    .get("model")
                    .and_then(Value::as_str)
                    .is_none_or(|m| m.is_empty() || m == active_model);
                let reasoning_content = match same_model {
                    true => ev
                        .content_json
                        .get("thinking")
                        .and_then(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                        .map(String::from),
                    false => None,
                };
                let reasoning_items: Vec<Value> = match same_model {
                    true => ev
                        .content_json
                        .get("reasoning_items")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default(),
                    false => Vec::new(),
                };
                let tool_calls: Vec<ToolCall> = ev
                    .content_json
                    .get("tool_calls")
                    .and_then(|v| serde_json::from_value(v.clone()).ok())
                    .unwrap_or_default();
                out.push(ChatMessage {
                    role: EventRole::Assistant,
                    content: text,
                    reasoning_content,
                    reasoning_items,
                    tool_calls,
                    tool_call_id: None,
                    name: None,
                    images: Vec::new(),
                });
            }
            EventRole::Tool => {
                let content = ev
                    .content_json
                    .get("content")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let call_id = ev
                    .content_json
                    .get("tool_call_id")
                    .and_then(Value::as_str)
                    .map(String::from);
                let name = ev
                    .content_json
                    .get("tool_name")
                    .and_then(Value::as_str)
                    .map(String::from);
                out.push(ChatMessage {
                    role: EventRole::Tool,
                    content,
                    reasoning_content: None,
                    reasoning_items: Vec::new(),
                    tool_calls: Vec::new(),
                    tool_call_id: call_id,
                    name,
                    images: Vec::new(),
                });
                if vision_event_indices.contains(&ev_idx) {
                    let img_paths: Vec<&str> = ev
                        .content_json
                        .get("image_paths")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .collect::<Vec<_>>()
                        })
                        .filter(|v| !v.is_empty())
                        .unwrap_or_else(|| {
                            ev.content_json
                                .get("image_path")
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|s| !s.is_empty())
                                .into_iter()
                                .collect()
                        });
                    for path in img_paths
                        .into_iter()
                        .take(zenko_core::ZBROWSER_VISION_MAX_ATTACHMENTS_PER_TURN)
                    {
                        if let Ok(bytes) = std::fs::read(path)
                            && !bytes.is_empty()
                            && bytes.len() <= zenko_core::ZBROWSER_VISION_MAX_IMAGE_BYTES
                        {
                            let mime_type = match std::path::Path::new(path)
                                .extension()
                                .and_then(|e| e.to_str())
                                .unwrap_or("")
                                .to_ascii_lowercase()
                                .as_str()
                            {
                                "jpg" | "jpeg" => "image/jpeg",
                                "webp" => "image/webp",
                                "gif" => "image/gif",
                                _ => "image/png",
                            };
                            pending_images.push(zenko_core::ImageAttachment {
                                mime_type: mime_type.into(),
                                data_base64: base64::engine::general_purpose::STANDARD
                                    .encode(&bytes),
                                label: Some(path.to_string()),
                            });
                        }
                    }
                }
            }
            EventRole::System => {}
        }
        if ev.role != EventRole::System
            && let Some(reminders) = anchored_reminders.get(&ev.id)
        {
            if !pending_images.is_empty() {
                out.push(ChatMessage {
                    role: EventRole::User,
                    content: "Attached browser screenshot(s) from the previous tool call for visual inspection.".into(),
                    reasoning_content: None,
                    reasoning_items: Vec::new(),
                    tool_calls: Vec::new(),
                    tool_call_id: None,
                    name: None,
                    images: std::mem::take(&mut pending_images),
                });
            }
            for reminder in reminders {
                append_cache_safe_reminder(&mut out, reminder.clone());
            }
        }
    }
    if !pending_images.is_empty() {
        out.push(ChatMessage {
            role: EventRole::User,
            content: "Attached browser screenshot(s) from the previous tool call for visual inspection.".into(),
            reasoning_content: None,
            reasoning_items: Vec::new(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            name: None,
            images: pending_images,
        });
    }
    out
}

fn make_session_title(prompt: &str) -> String {
    let clean: String = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    match (clean.is_empty(), clean.len() <= 48) {
        (true, _) => zenko_core::DEFAULT_SESSION_TITLE.to_string(),
        (false, true) => clean,
        (false, false) => {
            let cut = clean.floor_char_boundary(48);
            format!("{}...", &clean[..cut])
        }
    }
}

fn push_job_notice(
    controls: &Arc<Mutex<HashMap<String, Arc<SessionControl>>>>,
    session_id: &str,
    notice: WakeupNotice,
) {
    let ctrl = {
        let mut map = match controls.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        map.entry(session_id.to_string())
            .or_insert_with(|| Arc::new(SessionControl::default()))
            .clone()
    };
    if let Ok(mut q) = ctrl.job_notices.lock() {
        if q.len() >= SESSION_MAX_JOB_NOTICES {
            q.pop_front();
        }
        q.push_back(notice);
    }
}

fn build_script_command(script_path: &std::path::Path) -> String {
    let quoted = format!("'{}'", script_path.display().to_string().replace('\'', "'\\''"));
    let ext = script_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase());
    match ext.as_deref() {
        Some("py") => format!("python3 {quoted}"),
        Some("js" | "mjs" | "cjs") => format!("node {quoted}"),
        _ => format!("{SHELL_BIN_UNIX} {quoted}"),
    }
}

/// Merges user-configured `local_runtimes` launchers for `provider_id` into live/cached
/// discovered models so stopped local models remain visible & selectable in pickers, while
/// preserving live `/props` / `/api/show` metadata and enriching raw file-path names with
/// the launcher's human-friendly label.
fn merge_local_runtime_models(
    mut models: Vec<ModelInfo>,
    provider_id: &str,
    entries: &[zenko_core::LocalModelRuntimeConfig],
) -> Vec<ModelInfo> {
    for entry in entries
        .iter()
        .filter(|e| e.provider.eq_ignore_ascii_case(provider_id))
    {
        let target_id = entry.effective_model_id().to_string();
        if let Some(existing) = models.iter_mut().find(|m| {
            m.id.eq_ignore_ascii_case(&target_id) || m.id.eq_ignore_ascii_case(&entry.id)
        }) {
            if !entry.label.trim().is_empty()
                && (existing.name == existing.id || existing.name.contains('/'))
            {
                existing.name = entry.label.clone();
            }
            existing.is_free = true;
            continue;
        }
        models.push(ModelInfo {
            id: target_id,
            name: entry.label.clone(),
            context_length: None,
            max_output_tokens: None,
            prompt_price_per_m: Some(0.0),
            completion_price_per_m: Some(0.0),
            is_free: true,
            supports_tools: true,
            supports_reasoning: false,
            source: zenko_core::LOCAL_RUNTIME_SOURCE_TAG.to_string(),
        });
    }
    models
}

/// Pure deterministic fallback USD cost calculation applying `PROMPT_CACHE_READ_COST_MULTIPLIER`
/// to cached prompt tokens whenever a provider omits `usage.cost`.
pub(crate) fn compute_fallback_usage_cost(
    usage: &UsageStats,
    prompt_price_per_m: f64,
    completion_price_per_m: f64,
) -> f64 {
    if usage.cost_usd > 0.0 {
        return usage.cost_usd;
    }
    if (prompt_price_per_m <= 0.0 && completion_price_per_m <= 0.0)
        || (usage.prompt_tokens == 0 && usage.completion_tokens == 0)
    {
        return 0.0;
    }
    let cached = usage.cache_read_tokens.min(usage.prompt_tokens);
    let uncached = usage.prompt_tokens.saturating_sub(cached);
    let in_cost = ((uncached as f64)
        + (cached as f64) * zenko_core::PROMPT_CACHE_READ_COST_MULTIPLIER)
        * (prompt_price_per_m.max(0.0) / 1_000_000.0);
    let out_cost =
        (usage.completion_tokens as f64) * (completion_price_per_m.max(0.0) / 1_000_000.0);
    in_cost + out_cost
}

