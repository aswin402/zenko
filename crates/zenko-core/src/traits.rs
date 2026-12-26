use crate::error::Result;
use crate::types::{
    AgentMailMessage, AgentMessageOptions, BackgroundJobRecord, BatchToolRequest,
    BatchToolStepOutcome, BrainstormSpec, ChatRequest, ClarificationAnswer, ClarificationOption,
    ClarificationRecord, ContextBreakdown, ContextRetrievalReport, ExecutionPlan,
    FileFreshnessCheck,
    GoalLoopCreateRequest, GoalLoopPatch, GoalLoopRecord, GoalLoopRun, JobReadChunk, LlmDelta,
    ModelInfo, OrchestrateControlReceipt, OrchestrateControlRequest, RepoMicroSkill, SessionTask,
    SessionTaskPatch, SubagentRecord, SubagentSpawnRequest, TaskKind, TokenEconomyReport,
    ToolAvailabilityContext, ToolConcurrency, ToolExposure, ToolOutput, ToolSet, ToolSetSummary,
    ToolSpec, WorkflowPatchSpec, WorkflowRunRecord, WorkflowSpec, WorkflowStatus,
    WorkflowTelemetry, WorkflowVersionSnapshot, WorktreeDiffReport, WorktreePruneReport,
};
use async_trait::async_trait;
use futures_core::Stream;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

pub type DeltaStream = Pin<Box<dyn Stream<Item = Result<LlmDelta>> + Send>>;

#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn id(&self) -> &str;

    async fn list_models(&self) -> Result<Vec<ModelInfo>>;

    async fn verify_key(&self) -> Result<()>;

    async fn stream_chat(
        &self,
        req: ChatRequest,
        cancel: CancellationToken,
    ) -> Result<DeltaStream>;
}

/// Session-scoped file-freshness tracker bridging `zenko-runtime` and `zenko-tools`
/// (Claude Code stale-read guard pattern with bounded RAM footprint).
pub trait FileStateBridge: Send + Sync + std::fmt::Debug {
    /// Records a known-good SHA-256 content fingerprint for a canonical path after read or write.
    fn record_file_state(&self, session_id: &str, canonical_path: &Path, sha256: String, bytes: u64);

    /// Removes tracking for a deleted file path.
    fn forget_file_state(&self, session_id: &str, canonical_path: &Path);

    /// Checks whether `current_sha256` matches the last observed state in `session_id`.
    fn check_file_freshness(
        &self,
        session_id: &str,
        canonical_path: &Path,
        current_sha256: &str,
    ) -> FileFreshnessCheck;
}

#[derive(Debug, Clone)]
pub struct ToolContext {
    pub session_id: String,
    pub workspace_dir: PathBuf,
    pub data_dir: PathBuf,
    /// User-visible default creations home (`~/zenko_hub/`).
    pub hub_dir: PathBuf,
    pub shell_timeout_secs: u64,
    pub auto_background_after_secs: u64,
    pub max_output_bytes: usize,
    /// When true, tools such as `ask_clarification` auto-resolve deterministically instead of blocking.
    pub headless_no_wait: bool,
    /// Live signal triggered when a user/API requests demoting the active foreground
    /// command to an async background job without killing it.
    pub demote_bg: Arc<Notify>,
    /// Optional session file-freshness tracker enforcing stale-read & blind-overwrite protection.
    pub file_state: Option<Arc<dyn FileStateBridge>>,
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn spec(&self) -> ToolSpec;

    /// Declarative `ToolSet` domain grouping (zero hardcoded name-to-category tables).
    fn toolset(&self) -> ToolSet {
        ToolSet::CoreFs
    }

    /// Declarative dynamic readiness check (Hermes `check_fn` pattern): returning `false`
    /// keeps unconfigured or context-inapplicable tools out of schemas and catalogs.
    fn is_available(&self, _ctx: &ToolAvailabilityContext) -> bool {
        true
    }

    /// Declarative default concurrency lock scope used by the parallel wave scheduler.
    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Global
    }

    /// Declarative schema exposure (`Eager` vs `Deferred` for prompt-cache-safe lazy tool loading).
    fn exposure(&self) -> ToolExposure {
        ToolExposure::Eager
    }

    /// Optional argument-aware concurrency refinement (e.g. keyed file locks or read vs write actions).
    fn concurrency_for_args(&self, _args: &serde_json::Value) -> ToolConcurrency {
        self.concurrency()
    }

    /// Declarative operational metadata (taint source, external health tracking, timeout tier,
    /// and Stage-A compaction eligibility). Defaults to `resolve_tool_metadata(&spec.name)` so
    /// built-in and dynamic MCP tools share a single authoritative policy table.
    fn metadata(&self) -> crate::ToolMetadata {
        crate::resolve_tool_metadata(&self.spec().name)
    }

    /// Optional STRIPS/Horn symbolic precondition, effect, and negative-routing contract
    /// (zero-lexical-overlap prerequisite resolution, ready-frontier gating, and TSCG hints).
    fn precondition_contract(&self) -> crate::ToolPreconditionContract {
        crate::ToolPreconditionContract::default()
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: serde_json::Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput>;
}

/// Async background process & ZenkoTasks supervisor shared between `zenko-runtime` and `zenko-tools`.
#[async_trait]
pub trait JobSupervisor: Send + Sync {
    async fn spawn_shell(
        &self,
        session_id: &str,
        command: &str,
        workspace_dir: &Path,
        kind: TaskKind,
        label: Option<String>,
        notify_on_complete: bool,
    ) -> Result<BackgroundJobRecord>;

    /// Enables reactive completion wakeups for a running task (used when demoting foreground -> bg).
    fn enable_completion_notify(&self, job_id: &str);

    fn list_jobs(
        &self,
        session_id: Option<&str>,
        kind: Option<TaskKind>,
        limit: usize,
    ) -> Result<Vec<BackgroundJobRecord>>;

    fn get_job(&self, job_id: &str) -> Result<Option<BackgroundJobRecord>>;

    fn update_job_meta(
        &self,
        job_id: &str,
        label: Option<String>,
        kind: Option<TaskKind>,
    ) -> Result<Option<BackgroundJobRecord>>;

    async fn restart_job(&self, job_id: &str) -> Result<BackgroundJobRecord>;

    async fn delete_job(&self, job_id: &str) -> Result<bool>;

    async fn prune_jobs(&self, kind: Option<TaskKind>) -> Result<usize>;

    async fn read_job_output(
        &self,
        job_id: &str,
        byte_offset: Option<u64>,
        max_bytes: usize,
    ) -> Result<JobReadChunk>;

    async fn clear_job_output(&self, job_id: &str) -> Result<Option<BackgroundJobRecord>>;

    async fn send_input(&self, job_id: &str, input: &str) -> Result<()>;

    async fn stop_job(&self, job_id: &str) -> Result<Option<BackgroundJobRecord>>;

    async fn wait_job(
        &self,
        job_id: &str,
        timeout: std::time::Duration,
    ) -> Result<Option<BackgroundJobRecord>>;

    async fn stop_session_jobs(&self, session_id: &str) -> usize;

    async fn stop_all(&self);

    fn active_count(&self) -> usize;
}

/// Bridge connecting orchestrator tools (`record_brainstorm`, `plan_update`, `ask_clarification`)
/// in `zenko-tools` to `zenko-runtime` without circular dependencies.
#[async_trait]
pub trait OrchestratorBridge: Send + Sync {
    /// Normalizes, scores, and broadcasts a structured `BrainstormSpec` to connected clients.
    fn record_brainstorm(&self, session_id: &str, spec: &BrainstormSpec) -> Result<BrainstormSpec>;

    /// Validates DAG invariants (cycle-free dependencies) and broadcasts a live `ExecutionPlan`.
    fn update_plan(&self, session_id: &str, plan: &ExecutionPlan) -> Result<ExecutionPlan>;

    /// Requests rich structured user interaction (`ask_user`: option list, multi-step question flow,
    /// recommendation card, free-form data input, or feedback) — auto-resolving safely where defaults
    /// exist or returning `needs_user_input` for required missing data in headless mode.
    async fn request_ask_user(
        &self,
        session_id: &str,
        spec: crate::types::AskUserRequestSpec,
        headless_no_wait: bool,
        cancel: CancellationToken,
    ) -> Result<ClarificationAnswer>;

    /// Backwards-compatible wrapper forwarding simple multiple-choice clarifications into `request_ask_user`.
    async fn request_clarification(
        &self,
        session_id: &str,
        question: &str,
        context: &str,
        options: Vec<ClarificationOption>,
        headless_no_wait: bool,
        cancel: CancellationToken,
    ) -> Result<ClarificationAnswer> {
        self.request_ask_user(
            session_id,
            crate::types::AskUserRequestSpec {
                kind: crate::types::AskUserKind::OptionList,
                title: String::new(),
                question: question.to_string(),
                context: context.to_string(),
                selection_mode: crate::types::AskUserSelectionMode::Single,
                options,
                steps: Vec::new(),
                fields: Vec::new(),
                recommendation: None,
                allow_custom: true,
                allow_auto_default: true,
            },
            headless_no_wait,
            cancel,
        )
        .await
    }

    /// Lists currently pending clarifications (optionally filtered by session).
    fn list_pending_clarifications(&self, session_id: Option<&str>) -> Vec<ClarificationRecord>;

    /// Lists all SQLite-backed Task DAG nodes for a session in deterministic priority/creation order.
    fn list_session_tasks(&self, session_id: &str) -> Result<Vec<SessionTask>>;

    /// Computes topologically ready tasks (`pending` whose `depends_on` prerequisites are all `done`).
    fn ready_session_tasks(&self, session_id: &str) -> Result<Vec<SessionTask>>;

    /// Validates DAG acyclicity and inserts a durable SQLite task node.
    fn create_session_task(&self, session_id: &str, task: SessionTask) -> Result<SessionTask>;

    /// Applies a partial update to an existing task node while preserving DAG acyclicity & transitive blocks.
    fn update_session_task(
        &self,
        session_id: &str,
        task_id: &str,
        patch: SessionTaskPatch,
    ) -> Result<SessionTask>;

    /// Atomically creates and updates multiple session tasks in a single DAG lock, single SQLite
    /// transaction, and single `SessionTasksUpdated` broadcast (eliminating N-event batch chatter).
    /// When `replace_existing` is true, atomically clears obsolete tasks before inserting `creates`.
    fn batch_upsert_session_tasks(
        &self,
        session_id: &str,
        creates: Vec<SessionTask>,
        updates: Vec<(String, SessionTaskPatch)>,
        replace_existing: bool,
    ) -> Result<(usize, usize, Vec<SessionTask>)> {
        if replace_existing {
            let _ = self.clear_session_tasks(session_id)?;
        }
        let mut created = 0usize;
        let mut updated = 0usize;
        for task in creates {
            let _ = self.create_session_task(session_id, task)?;
            created += 1;
        }
        for (id, patch) in updates {
            let _ = self.update_session_task(session_id, &id, patch)?;
            updated += 1;
        }
        let all = self.list_session_tasks(session_id)?;
        Ok((created, updated, all))
    }

    /// Atomically claims an unclaimed (or already self-owned) ready task for `owner_agent` in SQLite.
    fn claim_session_task(
        &self,
        session_id: &str,
        task_id: &str,
        owner_agent: &str,
    ) -> Result<SessionTask>;

    /// Deletes a single task node and removes dangling dependency references from downstream nodes.
    fn delete_session_task(&self, session_id: &str, task_id: &str) -> Result<bool>;

    /// Clears all task DAG nodes for `session_id`.
    fn clear_session_tasks(&self, session_id: &str) -> Result<usize>;

    /// Applies an LLM-initiated orchestration directive (posture, cognitive gear shift, or on-demand recon).
    async fn apply_orchestrate_control(
        &self,
        session_id: &str,
        workspace_dir: &Path,
        req: OrchestrateControlRequest,
    ) -> Result<OrchestrateControlReceipt>;
}

/// Bridge connecting Phase 3 / Tool v2 context tools (`tool_search`, `context_inspect`) in `zenko-tools`
/// to `AgentRuntime` without circular dependencies.
#[async_trait]
pub trait ContextBridge: Send + Sync {
    /// Searches deferred tool schemas via BM25/token scoring (scoped to the session's active
    /// role/permission/availability bounds), activates matching tools, and returns their specs.
    fn search_and_activate_deferred_tools(
        &self,
        session_id: &str,
        query: &str,
        limit: usize,
    ) -> Vec<ToolSpec>;

    /// Activates permitted deferred tools by `ToolSet` domain (or `None` + `activate_all` for all
    /// permitted deferred tools) and/or explicit tool `names`, enforcing active role & policy scope.
    fn activate_deferred_by_scope(
        &self,
        session_id: &str,
        toolset: Option<ToolSet>,
        activate_all: bool,
        names: &[String],
        query: Option<&str>,
        limit: usize,
    ) -> Vec<ToolSpec>;

    /// Ready-Frontier variant of `activate_deferred_by_scope`: resolves symbolic Horn-clause
    /// prerequisites against the session's `WorldState`, prunes already-satisfied prerequisites,
    /// and enforces Pink-Elephant Opacity on locked downstream tools.
    fn activate_deferred_with_frontier(
        &self,
        session_id: &str,
        toolset: Option<ToolSet>,
        activate_all: bool,
        names: &[String],
        query: Option<&str>,
        limit: usize,
    ) -> crate::ReadyFrontierReport {
        let ready_tools = self.activate_deferred_by_scope(
            session_id,
            toolset,
            activate_all,
            names,
            query,
            limit,
        );
        crate::ReadyFrontierReport {
            ready_tools,
            ..crate::ReadyFrontierReport::default()
        }
    }

    /// Lists all `ToolSet` domains containing at least one tool permitted for `session_id`.
    fn list_permitted_toolsets(&self, session_id: &str) -> Vec<ToolSetSummary>;

    /// Computes live per-tier token usage, cache hit %, microcompaction savings, active checkpoint,
    /// and spilled artifacts count for `session_id`.
    async fn inspect_session_context(&self, session_id: &str) -> Result<ContextBreakdown>;

    /// Returns per-file/per-tool token attribution hogs, budget growth forecast, SSA fault counts,
    /// volatile hoisting count, and live 2D IFC security telemetry for `session_id`.
    async fn inspect_token_attribution_and_forecast(
        &self,
        _session_id: &str,
        _top_k: usize,
        _upcoming_turns: usize,
    ) -> Result<crate::ContextAttributionForecast> {
        Ok(crate::ContextAttributionForecast::default())
    }

    /// Queues an immediate focused Stage-B checkpoint compaction on `session_id` preserving `focus_query`.
    async fn request_focused_compaction(
        &self,
        _session_id: &str,
        _focus_query: Option<&str>,
    ) -> Result<String> {
        Ok("Focused compaction queued for next turn boundary.".into())
    }

    /// Pins a file path or context invariant with a saturating refcount & optional turn-bounded TTL lease.
    fn pin_context_with_lease(
        &self,
        _session_id: &str,
        target: &str,
        reason: &str,
        ttl_turns: Option<u64>,
    ) -> Result<crate::ContextPinLease> {
        Ok(crate::ContextPinLease {
            target: target.trim().to_string(),
            reason: reason.trim().to_string(),
            refcount: 1,
            created_turn: 0,
            expires_at_turn: ttl_turns,
        })
    }

    /// Decrements a context pin refcount (removing the pin once refcount reaches 0).
    fn unpin_context(&self, _session_id: &str, _target: &str) -> Result<bool> {
        Ok(false)
    }

    /// Lists all active turn-bounded context pin leases on `session_id`.
    fn list_context_pins(&self, _session_id: &str) -> Vec<crate::ContextPinLease> {
        Vec::new()
    }

    /// Performs a zero-LLM IterResearch Markovian Horizon Reset on `session_id`, persisting a
    /// deterministic `[MARKOV_STATE_CAPSULE]` checkpoint and clearing stale pre-tail bloat.
    async fn trigger_markov_horizon_reset(
        &self,
        _session_id: &str,
        _focus_note: Option<&str>,
    ) -> Result<String> {
        Ok("Markovian horizon reset unavailable in this context.".into())
    }

    /// Exports a deterministic cross-session & subagent-safe structured handoff packet.
    async fn export_universal_handoff_packet(
        &self,
        session_id: &str,
    ) -> Result<crate::UniversalHandoffPacket> {
        Ok(crate::UniversalHandoffPacket {
            session_id: session_id.to_string(),
            ..crate::UniversalHandoffPacket::default()
        })
    }

    /// Executes 10-layer semantic erasure (`dry_run` preview or live scrub) returning a signed receipt.
    async fn forget_semantic(
        &self,
        _session_id: &str,
        query: &str,
        reason: &str,
        dry_run: bool,
    ) -> Result<crate::ErasureReceipt> {
        Ok(crate::ErasureReceipt {
            receipt_id: crate::new_id(),
            query: query.to_string(),
            reason: reason.to_string(),
            dry_run,
            layers: Vec::new(),
            total_matched: 0,
            total_scrubbed: 0,
            tombstone_created: false,
            zero_residue_verified: true,
            hmac_sha256: String::new(),
            timestamp: chrono::Utc::now(),
        })
    }

    /// Registers a zero-embedding domain synonym/definition/relation edge in `GlossaryGraph`.
    fn register_glossary_link(
        &self,
        source: &str,
        target: &str,
        kind: crate::GlossaryLinkKind,
    ) -> Result<crate::GlossaryLink> {
        Ok(crate::GlossaryLink {
            source: source.trim().to_ascii_lowercase(),
            target: target.trim().to_ascii_lowercase(),
            kind,
        })
    }

    /// Lists active domain links stored in `GlossaryGraph`.
    fn list_glossary_links(&self) -> Vec<crate::GlossaryLink> {
        Vec::new()
    }

    /// Runs unified multi-source context retrieval across SQLite memories, repo Project Brain,
    /// personal Hub Wiki, OKF Knowledge Catalog, and Skills with explicit precedence + relevance scoring.
    async fn retrieve_ranked_context(
        &self,
        session_id: &str,
        query: &str,
        limit: usize,
    ) -> Result<ContextRetrievalReport> {
        let _ = (session_id, limit);
        Ok(ContextRetrievalReport {
            query: query.to_string(),
            workspace_scope: String::new(),
            total_candidates: 0,
            items: Vec::new(),
        })
    }

    /// Runs Zenko Shield's zero-LLM 8-domain Harness Security & Hygiene Audit for `workspace_dir`.
    async fn run_harness_audit(
        &self,
        _workspace_dir: &std::path::Path,
    ) -> Result<crate::HarnessAuditReport> {
        Err(crate::ZenkoError::Tool(
            "harness security audit bridge unavailable in this context".into(),
        ))
    }

    /// Returns live effective Hook Profile & built-in quality-gate hook status.
    async fn hook_profile_status(&self) -> Option<crate::HookProfileStatus> {
        None
    }

    /// Returns detected stack packs (auto-active vs optional) for `workspace_dir`.
    async fn recommend_starter_packs(
        &self,
        _workspace_dir: &std::path::Path,
    ) -> Option<crate::StarterPackRecommendationReport> {
        None
    }
}

/// Bridge connecting wave-aware `batch_tools` and KV-cache-safe `invoke_tool` in `zenko-tools`
/// to `AgentRuntime`'s policy-enforced parallel wave executor without circular dependencies.
#[async_trait]
pub trait ToolBatchBridge: Send + Sync {
    async fn execute_batch(
        &self,
        ctx: &ToolContext,
        req: BatchToolRequest,
        cancel: CancellationToken,
    ) -> Result<Vec<BatchToolStepOutcome>>;

    /// Invokes a single permitted tool (typically deferred or external MCP) through the full
    /// `ToolRouter` pipeline while keeping top-level provider `tools[]` byte-frozen for KV caching.
    async fn invoke_single(
        &self,
        ctx: &ToolContext,
        tool: String,
        args: serde_json::Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let outcomes = self
            .execute_batch(
                ctx,
                BatchToolRequest {
                    calls: vec![crate::types::BatchToolCallItem {
                        tool,
                        args,
                        bind_as: None,
                        quiet: false,
                        extract: None,
                    }],
                    stop_on_error: true,
                    max_chars_per_call: ctx.max_output_bytes,
                },
                cancel,
            )
            .await?;
        Ok(match outcomes.into_iter().next() {
            Some(step) => ToolOutput {
                content: step.content,
                is_error: step.is_error,
                diff: step.diff,
                metadata: None,
            },
            None => ToolOutput::err("Tool invocation produced no output."),
        })
    }
}

/// Bridge connecting Phase 5 subagent tools (`spawn_agent`, `agent_list`, `agent_message`,
/// `agent_wait`, `agent_kill`) in `zenko-tools` to `AgentRuntime` without circular dependencies.
#[async_trait]
pub trait SubagentBridge: Send + Sync {
    /// Analytical pre-spawn ROI gate (`EvaluateSubagentSplit`) comparing cold child bootstrap cost
    /// against parent context pressure without spending any LLM tokens.
    async fn evaluate_subagent_split(
        &self,
        req: &SubagentSpawnRequest,
    ) -> Result<crate::SubagentSplitEvaluation> {
        let _ = req;
        Ok(crate::SubagentSplitEvaluation {
            verdict: crate::SubagentSplitVerdict::Approve,
            parent_fill_ratio: 0.0,
            cold_bootstrap_tokens: crate::SUBAGENT_SPLIT_COLD_BOOTSTRAP_TOKENS,
            estimated_child_work_tokens: 2_000,
            inline_marginal_cost_tokens: 2_000.0,
            split_total_cost_tokens: 2_000.0,
            net_token_savings: 0.0,
            reason: "Default approval (analytical bridge unavailable).".into(),
        })
    }

    /// Spawns a scoped child agent (blocking until completion or returning immediately when `run_in_background`).
    async fn spawn_agent(&self, req: SubagentSpawnRequest) -> Result<SubagentRecord>;

    /// Lists spawned subagents (optionally filtered by `parent_session_id`).
    fn list_agents(
        &self,
        parent_session_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<SubagentRecord>>;

    /// Fetches a single subagent record by ID.
    fn get_agent(&self, agent_id: &str) -> Result<Option<SubagentRecord>>;

    /// Sends a nuclear-family-enforced mailbox message from `from_session_id` to `to_session_id`,
    /// optionally resuming idle/completed children or interrupting active ones.
    async fn send_message(
        &self,
        from_session_id: &str,
        to_session_id: &str,
        message: &str,
        opts: AgentMessageOptions,
    ) -> Result<AgentMailMessage>;

    /// Zero-CPU event-driven await for one or more background child agents.
    async fn wait_agents(
        &self,
        parent_session_id: &str,
        agent_ids: &[String],
        wait_all: bool,
        timeout: std::time::Duration,
    ) -> Result<Vec<SubagentRecord>>;

    /// Cascade-cancels a subagent and its descendants, stops child shell jobs, and optionally removes its worktree.
    async fn kill_agent(
        &self,
        caller_session_id: &str,
        agent_id: &str,
        remove_worktree: bool,
    ) -> Result<Option<SubagentRecord>>;

    /// Inspects git diff / changed files inside a worktree-isolated subagent (subtree-ownership enforced).
    async fn inspect_worktree_diff(
        &self,
        caller_session_id: &str,
        agent_id: &str,
    ) -> Result<Option<WorktreeDiffReport>>;

    /// Cleanly merges a completed worktree subagent's branch into the parent repository (subtree-ownership enforced).
    async fn merge_worktree(
        &self,
        caller_session_id: &str,
        agent_id: &str,
        cleanup: bool,
    ) -> Result<WorktreeDiffReport>;

    /// Discards a completed/terminated subagent's git worktree & temporary branch without merging.
    async fn discard_worktree(
        &self,
        caller_session_id: &str,
        agent_id: &str,
    ) -> Result<WorktreeDiffReport>;

    /// Safely prunes orphaned crash-leftover worktree directories under `<data_dir>/worktrees/`.
    async fn prune_orphan_worktrees(&self) -> Result<WorktreePruneReport>;
}

/// Bridge connecting Phase 8 `goal_loop` tool in `zenko-tools` to `AgentRuntime` without cycles.
#[async_trait]
pub trait GoalLoopBridge: Send + Sync {
    fn list_goals(&self, limit: usize) -> Result<Vec<GoalLoopRecord>>;
    fn get_goal(&self, id: &str) -> Result<Option<(GoalLoopRecord, Vec<GoalLoopRun>)>>;
    fn create_goal(&self, req: GoalLoopCreateRequest) -> Result<GoalLoopRecord>;
    fn update_goal(&self, id: &str, patch: GoalLoopPatch) -> Result<Option<GoalLoopRecord>>;
    async fn trigger_goal_now(&self, id: &str) -> Result<GoalLoopRecord>;
    fn delete_goal(&self, id: &str) -> Result<bool>;
}

/// Bridge connecting the deferred `workflow_tool` in `zenko-tools` to `AgentRuntime`'s
/// declarative `zenko://workflows/` DAG store and stage executor without crate cycles.
#[async_trait]
pub trait WorkflowBridge: Send + Sync {
    fn list_workflows(&self, workspace_dir: &Path) -> Result<Vec<(WorkflowSpec, WorkflowTelemetry)>>;
    fn get_workflow(
        &self,
        workspace_dir: &Path,
        slug: &str,
    ) -> Result<Option<(WorkflowSpec, WorkflowTelemetry)>>;
    fn save_workflow(
        &self,
        workspace_dir: &Path,
        spec: WorkflowSpec,
        workspace_scope: bool,
    ) -> Result<WorkflowSpec>;
    fn patch_workflow(
        &self,
        workspace_dir: &Path,
        slug: &str,
        patch: WorkflowPatchSpec,
    ) -> Result<(WorkflowSpec, Option<WorkflowVersionSnapshot>)>;
    fn set_workflow_status(
        &self,
        workspace_dir: &Path,
        slug: &str,
        status: WorkflowStatus,
    ) -> Result<WorkflowSpec>;
    fn approve_workflow(&self, workspace_dir: &Path, slug: &str) -> Result<WorkflowSpec>;
    fn delete_workflow(&self, workspace_dir: &Path, slug: &str) -> Result<bool>;
    fn validate_workflow_policy(&self, spec: &WorkflowSpec) -> Result<()>;
    fn list_workflow_snapshots(
        &self,
        workspace_dir: &Path,
        slug: Option<&str>,
    ) -> Result<Vec<WorkflowVersionSnapshot>>;
    fn rollback_workflow(
        &self,
        workspace_dir: &Path,
        snapshot_id: &str,
    ) -> Result<WorkflowSpec>;
    fn list_workflow_runs(
        &self,
        slug: Option<&str>,
        limit: usize,
    ) -> Result<Vec<WorkflowRunRecord>>;
    async fn run_workflow(
        &self,
        slug: &str,
        goal_override: Option<&str>,
        session_id: Option<&str>,
        workspace_dir: &Path,
        resume_run_id: Option<&str>,
        cancel: CancellationToken,
    ) -> Result<WorkflowRunRecord>;
}

/// Bridge connecting the deferred `token_economy` and `code_minimalism` tools in `zenko-tools` to `AgentRuntime`.
pub trait EconomyBridge: Send + Sync {
    fn economy_report(&self, workspace_dir: &Path) -> Result<TokenEconomyReport>;
    fn add_micro_skill(
        &self,
        workspace_dir: &Path,
        fact: &str,
        failed_cmd: Option<&str>,
        fixed_cmd: Option<&str>,
    ) -> Result<RepoMicroSkill>;
    fn retire_micro_skill(&self, id: &str) -> Result<bool>;
    fn apply_tool_prune(&self, workspace_dir: &Path, tool_name: &str) -> Result<bool>;
    fn restore_tool(&self, workspace_dir: &Path, tool_name: &str, pin: bool) -> Result<bool>;
    fn reaudit_pruned_tools(&self, workspace_dir: &Path) -> Result<usize>;
    fn session_minimalism_mode(&self, session_id: &str) -> crate::types::CodeMinimalismMode;
    fn update_repo_debt_count(&self, workspace_dir: &Path, debt_count: usize) -> Result<()>;
    fn discover_missed_savings(
        &self,
        workspace_dir: &Path,
        limit: usize,
    ) -> Result<Vec<crate::types::MissedSavingsOpportunity>>;
    fn verify_custom_filters(
        &self,
        workspace_dir: &Path,
    ) -> Result<crate::types::CustomFilterVerifyReport>;
}

/// Bridge connecting the deferred `zpowers` tool in `zenko-tools` to `AgentRuntime`'s
/// per-session `.zenko/sessions/<id>/zpowers/` workspace & plan-first state machine.
#[async_trait]
pub trait ZPowersBridge: Send + Sync {
    async fn execute_zpowers(
        &self,
        ctx: &ToolContext,
        req: crate::types::ZPowersActionRequest,
        cancel: CancellationToken,
    ) -> Result<ToolOutput>;

    fn inspect_session_zpowers(
        &self,
        session_id: &str,
        include_content: bool,
    ) -> Result<crate::types::ZPowersSessionView>;
}

/// Bridge connecting the deferred `host_env` and `desktop_open` tools in `zenko-tools` to
/// `AgentRuntime`'s SQLite Host Environment Registry, XDG/OS probe, and ExecPolicy-audited
/// detached GUI launcher without crate cycles.
#[async_trait]
pub trait HostEnvBridge: Send + Sync {
    fn host_snapshot(&self, ensure_fresh: bool) -> Result<crate::types::HostSnapshot>;
    fn refresh_host(&self) -> Result<crate::types::HostSnapshot>;
    fn find_apps(&self, query: Option<&str>, category: Option<&str>, limit: usize) -> Result<Vec<crate::types::HostApp>>;
    fn find_dirs(&self, query: Option<&str>, limit: usize) -> Result<Vec<crate::types::HostDirBookmark>>;
    fn bookmark_dir(
        &self,
        alias: &str,
        path: &str,
        category: &str,
        tags: Vec<String>,
        trust_tier: crate::types::HostDirTrustTier,
        source: crate::types::HostDirSource,
        description: &str,
    ) -> Result<crate::types::HostDirBookmark>;
    fn remove_dir_bookmark(&self, alias: &str) -> Result<bool>;
    fn pin_app(&self, app_id: &str, pinned: bool, category_override: Option<crate::types::HostAppCategory>) -> Result<Option<crate::types::HostApp>>;
    fn list_patterns(&self, query: Option<&str>, limit: usize) -> Result<Vec<crate::types::HostAppPattern>>;
    #[allow(clippy::too_many_arguments)]
    fn record_pattern(
        &self,
        intent_key: &str,
        label: &str,
        target_kind: &str,
        app_id: &str,
        dir_alias: Option<&str>,
        command_template: Vec<String>,
        notes: &str,
        detach_gui: bool,
        succeeded: bool,
    ) -> Result<crate::types::HostAppPattern>;
    fn forget_pattern(&self, intent_key: &str) -> Result<bool>;
    async fn desktop_open(
        &self,
        req: crate::types::HostDesktopOpenRequest,
        cancel: CancellationToken,
    ) -> Result<crate::types::HostDesktopOpenOutcome>;
}

/// Bridge connecting `skill_eval` in `zenko-tools` to `AgentRuntime`'s SkillOpt evaluation harness,
/// paired A/B `evalkit`, full health report, regression auto-rollback, and Sleep cycle without crate cycles.
#[async_trait]
pub trait SkillOptBridge: Send + Sync {
    fn full_skill_health(&self) -> Result<crate::types::SkillHealthReport>;
    async fn run_skill_eval(
        &self,
        slug: Option<&str>,
        workspace_dir: &Path,
        run_verifiers: bool,
        cancel: CancellationToken,
    ) -> Result<serde_json::Value>;
    async fn compare_skill_candidate(
        &self,
        slug: &str,
        candidate_content: Option<&str>,
        proposal_id: Option<&str>,
        workspace_dir: &Path,
        cancel: CancellationToken,
    ) -> Result<crate::types::EvalKitComparison>;
    async fn run_sleep_cycle(
        &self,
        workspace_dir: &Path,
        dry_run: bool,
        cancel: CancellationToken,
    ) -> Result<crate::types::SkillOptSleepSummary>;
    fn rollback_regressed_skills(&self) -> Result<Vec<String>>;
}

#[derive(Debug, Clone, Copy)]
pub struct ChannelCapabilities {
    pub streaming_draft: bool,
    pub inline_buttons: bool,
    pub forum_topics: bool,
}
