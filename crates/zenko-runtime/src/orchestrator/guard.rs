//! Deterministic Orchestrator State Machine, Canonical Loop Detector, Doom-Loop Guard &
//! Verification/Plan Completion Gate.
//! Zero regex, zero `if/else` ladders, zero LLM cost — pure `match` dispatch, quote-aware
//! shell operator lexer, sorted-key canonical JSON FNV-1a hashing, digit-normalized error
//! signatures, and exact line-hash doom-loop detection.

use crate::orchestrator::plan::{incomplete_steps, plan_progress};
use serde_json::Value;
use std::collections::{BTreeSet, HashMap, VecDeque};
use zenko_core::{
    BackgroundJobStatus, CODEX_PATCH_ADD_FILE, CODEX_PATCH_DELETE_FILE, CODEX_PATCH_MOVE_TO,
    CODEX_PATCH_UPDATE_FILE, DeliberationDepth, ExecutionPlan, ExecutionTier, IntentKind,
    LOOP_GUARD_HISTORY_RING_CAP, LOOP_GUARD_K_CYCLE_MAX_PERIOD, MUTATING_FILE_TOOLS,
    ORCH_ITER_WRAPUP_REMAINING, ORCH_LOOP_REPEAT_THRESHOLD, ORCH_LOOP_WINDOW_SIZE,
    ORCH_MAX_CONSECUTIVE_ERRORS, ORCH_MAX_PIVOTS_BEFORE_ESCALATE,
    ORCH_MAX_PLAN_CONTINUATION_NUDGES, ORCH_MAX_TOTAL_CONTINUATION_NUDGES,
    ORCH_NON_ERROR_REPEAT_THRESHOLD, ORCH_OSCILLATION_THRESHOLD, ORCH_STAGE_PHASE_GATE,
    ORCH_TEXT_DOOM_MIN_LINE_CHARS, ORCH_TEXT_DOOM_MIN_LINES, ORCH_TEXT_DOOM_REPEAT_THRESHOLD,
    OrchestratorPhase, PLANNING_TOOLS, READ_ONLY_FIND_MUTATING_FLAGS,
    READ_ONLY_GIT_TAG_MUTATING_FLAGS, READ_ONLY_GIT_TAG_VALUE_FLAGS,
    READ_ONLY_SED_MUTATING_FLAGS, READ_ONLY_SHELL_CMD_PREFIXES, READ_ONLY_TOOLS,
    THINKING_GUARD_HARD_CHAR_CAP, THINKING_GUARD_MIN_CHARS, THINKING_GUARD_REPEAT_LINE_WINDOW,
    THINKING_GUARD_REPEAT_MIN_HITS, TODO_DRIFT_MAX_NUDGES, TODO_DRIFT_MUTATION_ITERS, TODO_DRIFT_STALE_ITERS, TOOL_APPLY_PATCH,
    TOOL_BATCH_TOOLS, TOOL_CODE_REFACTOR, TOOL_GIT, TOOL_HASH_EDIT, TOOL_INVOKE_TOOL,
    TOOL_JOB_WAIT, TOOL_LSP, TOOL_PLAN_UPDATE, TOOL_PROJECT_BRAIN, TOOL_READ_FILE,
    TOOL_RECORD_BRAINSTORM, TOOL_SESSION_TASK, TOOL_SHELL_EXEC, TOOL_SPAWN_AGENT,
    TOOL_TOKEN_ECONOMY, TOOL_ZBROWSER, TOOL_ZPOWERS, UNIFIED_DIFF_DEV_NULL,
    UNIFIED_DIFF_NEW_PREFIX, UNIFIED_DIFF_OLD_PREFIX, UNIFIED_DIFF_RENAME_FROM,
    UNIFIED_DIFF_RENAME_TO, VERIFICATION_CMD_PREFIXES, VERIFICATION_SCRIPT_RUNNERS,
    VERIFICATION_SHELL_TOOLS, VERIFICATION_SPOOF_FLAGS_CI, VERIFICATION_SPOOF_FLAGS_EXACT,
    ZPOWERS_DEFAULT_DEBUG_STRIKE_LIMIT, ZPOWERS_GUIDED_MAX_GATE_REDIRECTS,
    ZPOWERS_KNOWLEDGE_EXEMPT_TOOLS, ZPOWERS_MICRO_EDIT_MAX_BYTES, ZPOWERS_MICRO_EDIT_MAX_HUNKS,
    ZPOWERS_MICRO_EDIT_MAX_LINES, ZPOWERS_STRICT_HANDOFF_MIN_FILES,
    ZPOWERS_STRICT_MAX_GATE_REDIRECTS, ZPowersAction, ZPowersMode, ZPowersPhase, ZPowersState,
    compact_preview, extract_batch_call_targets, is_brain_tool_args_mutating,
    is_code_refactor_args_mutating, is_economy_args_mutating, is_git_tool_args_mutating,
    is_lsp_tool_args_mutating, is_scoped_tool_call_mutating, is_zbrowser_args_mutating,
    is_zpowers_args_mutating, peek_invoke_proxy_target, resolve_tool_name_alias,
};

use zenko_core::{FNV1A_OFFSET_BASIS, FNV1A_PRIME};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCategory {
    ReadOnly,
    Planning,
    Mutation,
    Verification,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PhaseGateDecision {
    Allow,
    Redirect {
        stage: &'static str,
        reason: String,
        hint: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardVerdict {
    Continue,
    Pivot { reason: String, hint: String },
    Escalate { reason: String, summary: String },
}

#[derive(Debug, Clone)]
struct CallFingerprint {
    tool_name: String,
    args_hash: u64,
    out_hash: u64,
    is_error: bool,
}

/// Returns `true` for Zenko's internal per-session workspace artifacts (`.zenko/sessions/...`)
/// so editing ephemeral plan/walkthrough files never inflates mutated-source counts or resets
/// code verification state.
fn is_internal_zenko_session_path(norm: &str) -> bool {
    let slash = norm.replace('\\', "/");
    slash.starts_with(".zenko/sessions/") || slash.contains("/.zenko/sessions/")
}

/// Unwraps KV-cache-safe `invoke_tool` proxy arguments into the canonical underlying `(tool_name, args)`.
fn unwrap_invoke_tool_args<'a>(tool_name: &'a str, arguments: &'a Value) -> (&'a str, &'a Value) {
    let canonical = resolve_tool_name_alias(tool_name);
    match canonical == TOOL_INVOKE_TOOL {
        true => peek_invoke_proxy_target(arguments).unwrap_or((canonical, arguments)),
        false => (canonical, arguments),
    }
}

/// Deterministic zero-regex check for tool calls that record a plan, spec, or explicit fast-track
/// capable of satisfying the ZPowers pre-mutation gate for sibling mutations in the same wave.
pub fn call_satisfies_plan_gate(tool_name: &str, arguments: &Value) -> bool {
    let (eff_name, eff_args) = unwrap_invoke_tool_args(tool_name, arguments);
    match eff_name {
        TOOL_RECORD_BRAINSTORM | TOOL_PLAN_UPDATE => true,
        TOOL_SESSION_TASK => matches!(
            eff_args
                .get("action")
                .and_then(Value::as_str)
                .and_then(zenko_core::SessionTaskAction::parse),
            Some(
                zenko_core::SessionTaskAction::Create
                    | zenko_core::SessionTaskAction::Update
                    | zenko_core::SessionTaskAction::Batch
                    | zenko_core::SessionTaskAction::Claim
            )
        ),
        TOOL_ZPOWERS => matches!(
            eff_args
                .get("action")
                .and_then(Value::as_str)
                .and_then(ZPowersAction::parse),
            Some(ZPowersAction::WriteSpec | ZPowersAction::WritePlan | ZPowersAction::FastTrack)
        ),
        _ => false,
    }
}

/// Returns `true` when `tool_name` (including via `invoke_tool` or `batch_tools`) only mutates
/// non-code knowledge/memory stores (`ZPOWERS_KNOWLEDGE_EXEMPT_TOOLS`) rather than workspace source code.
fn is_zpowers_knowledge_exempt(tool_name: &str, arguments: &Value) -> bool {
    let tool_name = resolve_tool_name_alias(tool_name);
    if tool_name == TOOL_INVOKE_TOOL {
        return match peek_invoke_proxy_target(arguments) {
            Some((inner_name, inner_args)) => is_zpowers_knowledge_exempt(inner_name, inner_args),
            None => false,
        };
    }
    if tool_name == TOOL_BATCH_TOOLS {
        let targets = extract_batch_call_targets(arguments);
        let mut saw_mutating = false;
        for (inner_name, inner_args) in targets {
            if classify_tool_category(inner_name, inner_args) == ToolCategory::Mutation {
                saw_mutating = true;
                if !is_zpowers_knowledge_exempt(inner_name, inner_args) {
                    return false;
                }
            }
        }
        return saw_mutating;
    }
    ZPOWERS_KNOWLEDGE_EXEMPT_TOOLS.contains(&tool_name)
}

/// Deterministic tool classifier driving the `OrchestratorPhase` state machine.
pub fn classify_tool_category(tool_name: &str, arguments: &Value) -> ToolCategory {
    let tool_name = resolve_tool_name_alias(tool_name);
    if tool_name == TOOL_INVOKE_TOOL {
        return match peek_invoke_proxy_target(arguments) {
            Some((inner_name, inner_args)) => classify_tool_category(inner_name, inner_args),
            None => ToolCategory::ReadOnly,
        };
    }
    if tool_name == TOOL_BATCH_TOOLS {
        let targets = extract_batch_call_targets(arguments);
        let mut saw_verify = false;
        let mut saw_plan = false;
        for (inner_name, inner_args) in targets {
            match classify_tool_category(inner_name, inner_args) {
                ToolCategory::Mutation => return ToolCategory::Mutation,
                ToolCategory::Verification => saw_verify = true,
                ToolCategory::Planning => saw_plan = true,
                _ => {}
            }
        }
        return match (saw_verify, saw_plan) {
            (true, _) => ToolCategory::Verification,
            (false, true) => ToolCategory::Planning,
            (false, false) => ToolCategory::ReadOnly,
        };
    }
    match (
        MUTATING_FILE_TOOLS.contains(&tool_name) || is_scoped_tool_call_mutating(tool_name, arguments),
        PLANNING_TOOLS.contains(&tool_name)
            || (tool_name == TOOL_ZPOWERS && !is_zpowers_args_mutating(arguments)),
        READ_ONLY_TOOLS.contains(&tool_name)
            || (tool_name == TOOL_GIT && !is_git_tool_args_mutating(arguments))
            || (tool_name == TOOL_LSP && !is_lsp_tool_args_mutating(arguments))
            || (tool_name == TOOL_ZBROWSER && !is_zbrowser_args_mutating(arguments))
            || (tool_name == zenko_core::TOOL_DESKTOP_GUI
                && !zenko_core::is_desktop_gui_args_mutating(arguments))
            || (tool_name == TOOL_TOKEN_ECONOMY && !is_economy_args_mutating(arguments))
            || (tool_name == TOOL_PROJECT_BRAIN && !is_brain_tool_args_mutating(arguments))
            || (tool_name == zenko_core::TOOL_KNOWLEDGE_CATALOG
                && !zenko_core::is_okf_tool_args_mutating(arguments))
            || (tool_name == zenko_core::TOOL_RESEARCH_VAULT
                && !zenko_core::is_research_vault_args_mutating(arguments))
            || (tool_name == TOOL_CODE_REFACTOR && !is_code_refactor_args_mutating(arguments)),
        VERIFICATION_SHELL_TOOLS.contains(&tool_name),
    ) {
        (true, _, _, _) => ToolCategory::Mutation,
        (_, true, _, _) => ToolCategory::Planning,
        (_, _, true, _) => ToolCategory::ReadOnly,
        (_, _, _, true) => {
            let cmd = arguments
                .get("command")
                .and_then(Value::as_str)
                .unwrap_or("");
            match (
                tool_name == TOOL_JOB_WAIT
                    || tool_name == zenko_core::TOOL_JOB_TOOL
                    || is_verification_command(cmd),
                is_read_only_shell_command(cmd),
                is_shell_mutation_command(cmd),
            ) {
                (true, _, _) => ToolCategory::Verification,
                (false, true, _) => ToolCategory::ReadOnly,
                (false, false, true) => ToolCategory::Mutation,
                (false, false, false) => ToolCategory::Other,
            }
        }
        _ => ToolCategory::Other,
    }
}

/// Stateful per-turn execution monitor enforcing:
/// 1. `OrchestratorPhase` state machine (`Recon -> Plan -> Execute -> Verify -> Done`)
/// 2. Pre-tool read/plan-before-write phase gate on `Orchestrated` turns
/// 3. Canonical-JSON & digit-normalized failing + non-error spinning loop detection
/// 4. Oscillating file-edit thrashing & consecutive error streak circuit breaker
/// 5. Hard `Escalate` verdict after `ORCH_MAX_PIVOTS_BEFORE_ESCALATE` pivots
/// 6. Post-edit build/test verification gate + unfinished DAG plan-step completion gate
#[derive(Debug, Default)]
pub struct ExecutionGuard {
    intent: IntentKind,
    deliberation: DeliberationDepth,
    phase: OrchestratorPhase,
    phase_gate_nudges: usize,
    read_or_planned: bool,
    window: VecDeque<CallFingerprint>,
    k_cycle_window: VecDeque<CallFingerprint>,
    consecutive_errors: usize,
    file_edit_counts: HashMap<String, usize>,
    read_files: BTreeSet<String>,
    mutated_files: BTreeSet<String>,
    pending_verification_jobs: BTreeSet<String>,
    verification_ran: bool,
    last_verification_failed: bool,
    verify_nudges: usize,
    plan_nudges: usize,
    total_continuation_nudges: usize,
    last_completed_steps: usize,
    pivot_count: usize,
    active_plan: Option<ExecutionPlan>,
    brainstorm_recorded: bool,
    plan_recorded: bool,
    read_probe_streak: usize,
    wrapup_nudge_sent: bool,
    p90_envelope_calls: usize,
    p90_redirect_sent: bool,
    total_tool_calls: usize,
    total_tool_errors: usize,
    zpowers_mode: ZPowersMode,
    fast_track_reason: Option<String>,
    debug_strike_limit: usize,
    zpowers_debug_triggered: bool,
    reviews_recorded: usize,
    walkthrough_recorded: bool,
    active_session_id: Option<String>,
    workspace_dir: Option<std::path::PathBuf>,
    iters_since_task_update: usize,
    mutating_iters_since_task_update: usize,
    todo_drift_nudges: usize,
    desktop_ops_active: bool,
}

impl ExecutionGuard {
    pub fn new(tier: ExecutionTier, intent: IntentKind, deliberation: DeliberationDepth) -> Self {
        let initial_phase = match (tier, intent.is_read_only()) {
            (ExecutionTier::Orchestrated, _) | (_, true) => OrchestratorPhase::Recon,
            (ExecutionTier::Instant | ExecutionTier::Standard, false) => OrchestratorPhase::Execute,
        };
        Self {
            intent,
            deliberation,
            phase: initial_phase,
            zpowers_mode: ZPowersMode::Advisory,
            debug_strike_limit: ZPOWERS_DEFAULT_DEBUG_STRIKE_LIMIT,
            ..Self::default()
        }
    }

    /// Configures ZPowers enforcement mode and hydrates persisted session-level progress
    /// purely from live workstream state (zero hardcoded turn-number rules):
    /// - When open todo tasks exist (`has_open_tasks == true`) or a freshly recorded plan has
    ///   not yet started mutating files (e.g., Plan Mode -> Execute), `plan_recorded` carries over.
    /// - When a prior workstream already finished (`Done`, mutated & closed all todos, or prior
    ///   `fast_track`), planning readiness resets cleanly so the orchestrator decides fresh.
    pub fn configure_zpowers(
        &mut self,
        mode: ZPowersMode,
        has_open_tasks: bool,
        has_completed_tasks: bool,
        strike_limit: usize,
        workspace_dir: std::path::PathBuf,
        session_id: String,
        state: &ZPowersState,
    ) {
        self.zpowers_mode = mode;
        self.debug_strike_limit = strike_limit.max(1);
        self.workspace_dir = Some(workspace_dir);
        self.active_session_id = Some(session_id);

        let prior_workstream_finished = !has_open_tasks
            && (has_completed_tasks
                || state.phase == ZPowersPhase::Done
                || state.fast_track_reason.is_some()
                || !state.mutated_files.is_empty());

        if !prior_workstream_finished {
            if state.spec_recorded {
                self.brainstorm_recorded = true;
            }
            if has_open_tasks || state.plan_recorded {
                self.plan_recorded = true;
                self.read_or_planned = true;
            }
        }
        self.reviews_recorded = state.reviews.len();
        self.walkthrough_recorded = match prior_workstream_finished {
            true => false,
            false => state.walkthrough_recorded,
        };
    }

    pub fn zpowers_debug_triggered(&self) -> bool {
        self.zpowers_debug_triggered
    }

    pub fn clear_zpowers_debug_triggered(&mut self) {
        self.zpowers_debug_triggered = false;
    }

    pub fn mutated_files_set(&self) -> &BTreeSet<String> {
        &self.mutated_files
    }

    pub fn verification_state(&self) -> (bool, bool) {
        (self.verification_ran, self.last_verification_failed)
    }

    pub fn phase(&self) -> OrchestratorPhase {
        self.phase
    }

    pub fn intent(&self) -> IntentKind {
        self.intent
    }

    pub fn deliberation(&self) -> DeliberationDepth {
        self.deliberation
    }

    pub fn active_plan(&self) -> Option<&ExecutionPlan> {
        self.active_plan.as_ref()
    }

    /// Hydrates an existing unfinished DAG plan carried forward from an earlier turn.
    pub fn hydrate_active_plan(&mut self, plan: ExecutionPlan) {
        let (done, _, _) = plan_progress(&plan);
        if done > self.last_completed_steps {
            self.last_completed_steps = done;
            // Genuine forward progress resets the local continuation nudge counter (bounded by total cap)
            self.plan_nudges = 0;
        }
        self.read_or_planned = true;
        self.plan_recorded = true;
        self.phase = match self.phase {
            OrchestratorPhase::Recon => OrchestratorPhase::Plan,
            other => other,
        };
        self.active_plan = Some(plan);
    }

    pub fn update_active_plan(&mut self, plan: ExecutionPlan) {
        self.hydrate_active_plan(plan);
    }

    /// Grants a clean retry budget after interactive human approval to pivot & continue.
    pub fn reset_after_escalation(&mut self) {
        self.pivot_count = 0;
        self.consecutive_errors = 0;
        self.window.clear();
    }

    /// Records a wave-level Phase Gate nudge ONCE after partitioning all tool calls in a wave,
    /// guaranteeing multi-mutation waves cannot bypass the gate on the 2nd write in the same wave.
    pub fn record_phase_gate_nudge(&mut self) {
        self.phase_gate_nudges = self.phase_gate_nudges.saturating_add(1);
    }

    /// Records a text/reasoning doom-loop recovery pivot so retries stay strictly bounded.
    pub fn record_text_doom_pivot(&mut self) {
        self.pivot_count = self.pivot_count.saturating_add(1);
    }

    /// Configures the empirical per-repository `1.25 x P90` turn-envelope threshold (`0` disables).
    pub fn set_p90_envelope(&mut self, envelope_calls: usize) {
        self.p90_envelope_calls = envelope_calls;
    }

    pub fn p90_redirect_triggered(&self) -> bool {
        self.p90_redirect_sent
    }

    fn is_mutation_inside_own_session_dir(&self, tool_name: &str, arguments: &Value) -> bool {
        let (Some(ws), Some(sid)) = (self.workspace_dir.as_deref(), self.active_session_id.as_deref())
        else {
            return false;
        };
        match tool_name {
            zenko_core::TOOL_WRITE_FILE | zenko_core::TOOL_HASH_EDIT => arguments
                .get("path")
                .and_then(Value::as_str)
                .is_some_and(|p| crate::zpowers::is_path_inside_active_session_workspace(ws, p, sid)),
            _ => false,
        }
    }

    /// ZPowers Sovereign Plan-First Pre-Tool Gate (purely state-driven; zero turn-number rules):
    /// - Read-only Q&A, exploration, planning, verification, and writes inside the session's own
    ///   `.zenko/sessions/<id>/` folder ALWAYS pass through with zero overhead.
    /// - Before mutating workspace code when no active plan/todo exists (and no `fast_track`
    ///   was declared), redirects cleanly so the orchestrator itself decides: either create a
    ///   bite-sized plan + todo checklist (`plan_update` / `session_task` / `zpowers.write_plan`)
    ///   or explicitly declare `zpowers.fast_track` for a tiny surgical fix.
    pub fn check_pre_tool_phase_gate(
        &self,
        enabled: bool,
        tool_name: &str,
        arguments: &Value,
    ) -> PhaseGateDecision {
        if !enabled
            || self.fast_track_reason.is_some()
            || matches!(self.zpowers_mode, ZPowersMode::Off | ZPowersMode::Advisory)
        {
            return PhaseGateDecision::Allow;
        }
        let category = classify_tool_category(tool_name, arguments);
        if category != ToolCategory::Mutation {
            return PhaseGateDecision::Allow;
        }
        if self.is_mutation_inside_own_session_dir(tool_name, arguments)
            || is_zpowers_knowledge_exempt(tool_name, arguments)
            || (self.desktop_ops_active
                && self.mutated_files.is_empty()
                && tool_name == TOOL_SHELL_EXEC)
        {
            return PhaseGateDecision::Allow;
        }

        let zp_dir = self
            .active_session_id
            .as_deref()
            .map(crate::zpowers::workspace_rel_zpowers_dir)
            .unwrap_or_else(|| ".zenko/sessions/<id>/zpowers".to_string());

        match self.zpowers_mode {
            ZPowersMode::Off | ZPowersMode::Advisory => PhaseGateDecision::Allow,
            ZPowersMode::Guided => {
                if self.is_grounded_micro_surgical_edit(tool_name, arguments) {
                    return PhaseGateDecision::Allow;
                }
                match !self.plan_recorded
                    && self.phase_gate_nudges < ZPOWERS_GUIDED_MAX_GATE_REDIRECTS
                {
                    true => PhaseGateDecision::Redirect {
                        stage: ORCH_STAGE_PHASE_GATE,
                        reason: format!(
                            "ZPowers plan-first gate: create a plan/todo checklist or declare `fast_track` before editing (`{tool_name}`)"
                        ),
                        hint: format!(
                            "<orchestrator_hint type=\"zpowers_plan_first\">\n\
                             ZPowers Plan-First Gate: before modifying code, follow the disciplined workflow:\n\
                             1. Check `<available_skills>` (and `<recommended_skills>`) and load ONLY 1-2 directly applicable skills via `skill_view(slug)` (or `{TOOL_INVOKE_TOOL}(tool=\"skill_view\", ...)`) when needed.\n\
                             2. Create a concrete bite-sized todo checklist via `session_task(action=\"batch\", tasks=[...])` OR write `{zp_dir}/plan.md` + auto-synced todos via `{TOOL_INVOKE_TOOL}(tool=\"{TOOL_ZPOWERS}\", args={{\"action\":\"write_plan\",\"title\":\"...\",\"content\":\"...\"}})`, then execute todos strictly one by one.\n\
                             3. ONLY if this edit is genuinely a trivial 1-line surgical fix, call `{TOOL_INVOKE_TOOL}(tool=\"{TOOL_ZPOWERS}\", args={{\"action\":\"fast_track\",\"reason\":\"...\"}})`.\n\
                             </orchestrator_hint>"
                        ),
                    },
                    false => PhaseGateDecision::Allow,
                }
            }
            ZPowersMode::Strict => match (
                self.deliberation == DeliberationDepth::Deliberate && !self.brainstorm_recorded,
                !self.plan_recorded,
                self.phase_gate_nudges < ZPOWERS_STRICT_MAX_GATE_REDIRECTS,
            ) {
                (true, _, true) => PhaseGateDecision::Redirect {
                    stage: ORCH_STAGE_PHASE_GATE,
                    reason: format!(
                        "ZPowers strict spec gate: record a design spec before editing (`{tool_name}`)"
                    ),
                    hint: format!(
                        "<orchestrator_hint type=\"zpowers_spec_first\">\n\
                         ZPowers Strict Gate: load ONLY 1-2 directly matching skills via `skill_view(slug)` if needed, record a concise design spec via `{TOOL_INVOKE_TOOL}(tool=\"{TOOL_ZPOWERS}\", args={{\"action\":\"write_spec\",\"title\":\"...\",\"content\":\"...\"}})` (saved to `{zp_dir}/spec.md`), then create a sequential 1-by-1 todo plan via `session_task(action=\"batch\", tasks=[...])` or `{TOOL_INVOKE_TOOL}(tool=\"{TOOL_ZPOWERS}\", args={{\"action\":\"write_plan\",...}})`.\n\
                         </orchestrator_hint>"
                    ),
                },
                (false, true, true) => PhaseGateDecision::Redirect {
                    stage: ORCH_STAGE_PHASE_GATE,
                    reason: format!(
                        "ZPowers strict plan gate: record an implementation plan/todo checklist before editing (`{tool_name}`)"
                    ),
                    hint: format!(
                        "<orchestrator_hint type=\"zpowers_plan_first\">\n\
                         ZPowers Strict Gate: translate your spec into sequential 1-by-1 DAG todos via `session_task(action=\"batch\", tasks=[...])` or `{TOOL_INVOKE_TOOL}(tool=\"{TOOL_ZPOWERS}\", args={{\"action\":\"write_plan\",\"title\":\"...\",\"content\":\"...\"}})` (auto-synced to `{zp_dir}/plan.md` and live SQLite todos with Step 1 active) before modifying files.\n\
                         </orchestrator_hint>"
                    ),
                },
                _ => PhaseGateDecision::Allow,
            },
        }
    }

    fn advance_phase(&mut self, category: ToolCategory, is_error: bool) {
        self.phase = match (self.phase, category, is_error) {
            (OrchestratorPhase::Recon, ToolCategory::ReadOnly, false) => {
                self.read_or_planned = true;
                OrchestratorPhase::Plan
            }
            (OrchestratorPhase::Recon | OrchestratorPhase::Plan, ToolCategory::Planning, false) => {
                self.read_or_planned = true;
                OrchestratorPhase::Plan
            }
            (_, ToolCategory::Mutation, false) => {
                self.read_or_planned = true;
                OrchestratorPhase::Execute
            }
            (_, ToolCategory::Verification, false) => OrchestratorPhase::Verify,
            (cur, _, _) => cur,
        };
    }

    fn escalate_or_pivot(&mut self, reason: String, pivot_hint: String) -> GuardVerdict {
        self.pivot_count += 1;
        match self.pivot_count >= ORCH_MAX_PIVOTS_BEFORE_ESCALATE {
            true => {
                let summary = format!(
                    "Escalated after {} circuit-breaker pivots (latest: {reason}; phase={}).",
                    self.pivot_count,
                    self.phase.as_str()
                );
                GuardVerdict::Escalate { reason, summary }
            }
            false => GuardVerdict::Pivot {
                reason,
                hint: pivot_hint,
            },
        }
    }

    /// Updates planning/spec/fast-track guard flags immediately after a stage-1 planning call
    /// succeeds inside a mixed planning+mutation tool wave so sibling mutations in that same wave
    /// can be evaluated against the freshly persisted plan without a wasted LLM round-trip.
    pub fn apply_same_wave_planning_outcome(
        &mut self,
        tool_name: &str,
        arguments: &Value,
        is_error: bool,
    ) {
        if is_error {
            return;
        }
        let (eff_name, eff_args) = unwrap_invoke_tool_args(tool_name, arguments);
        self.record_planning_outcome(eff_name, eff_args);
        if eff_name == TOOL_BATCH_TOOLS
            && let Some(calls) = eff_args.get("calls").and_then(Value::as_array)
        {
            for item in calls {
                let inner_name = item
                    .get("tool")
                    .or_else(|| item.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if inner_name.is_empty() || inner_name == TOOL_BATCH_TOOLS {
                    continue;
                }
                let inner_args = item
                    .get("args")
                    .or_else(|| item.get("arguments"))
                    .unwrap_or(&Value::Null);
                let (u_name, u_args) = unwrap_invoke_tool_args(inner_name, inner_args);
                self.record_planning_outcome(u_name, u_args);
            }
        }
    }

    /// Returns `true` when a `ZPowersMode::Guided` mutation is provably a grounded, single-file
    /// micro-surgical diff (`apply_patch` or `hash_edit`):
    /// - Non-`Deliberate` deliberation depth (`Strict` mode & `Deliberate` tasks always plan first)
    /// - Target file was explicitly read via `read_file` in this turn
    /// - Single-file mutation surface (`mutated_files` empty or contains only this exact target)
    /// - Payload strictly bounded by `ZPOWERS_MICRO_EDIT_MAX_{HUNKS,LINES,BYTES}` (no create/delete/move)
    /// Verification Iron Law (`check_completion_gate`) remains 100% enforced afterwards.
    fn is_grounded_micro_surgical_edit(&self, tool_name: &str, arguments: &Value) -> bool {
        if self.zpowers_mode != ZPowersMode::Guided
            || self.deliberation == DeliberationDepth::Deliberate
        {
            return false;
        }
        let (eff_name, eff_args) = unwrap_invoke_tool_args(tool_name, arguments);
        let Some(target) = extract_micro_surgical_edit_target(
            eff_name,
            eff_args,
            self.workspace_dir.as_deref(),
        ) else {
            return false;
        };
        let target_read = self.read_files.contains(&target);
        let single_file_surface = self.mutated_files.is_empty()
            || (self.mutated_files.len() == 1 && self.mutated_files.contains(&target));
        target_read && single_file_surface
    }

    fn record_planning_outcome(&mut self, tool_name: &str, arguments: &Value) {
        match tool_name {
            TOOL_READ_FILE => {
                if let Some(p) = arguments
                    .get("path")
                    .or_else(|| arguments.get("file_path"))
                    .and_then(Value::as_str)
                {
                    let norm = normalize_guard_path(p, self.workspace_dir.as_deref());
                    if !norm.is_empty() && !is_internal_zenko_session_path(&norm) {
                        self.read_files.insert(norm);
                    }
                }
            }
            zenko_core::TOOL_DESKTOP_OPEN | zenko_core::TOOL_DESKTOP_GUI => {
                self.desktop_ops_active = true
            }
            TOOL_RECORD_BRAINSTORM => self.brainstorm_recorded = true,
            TOOL_PLAN_UPDATE => self.plan_recorded = true,
            TOOL_SESSION_TASK => {
                let act = arguments
                    .get("action")
                    .and_then(Value::as_str)
                    .and_then(zenko_core::SessionTaskAction::parse);
                if matches!(
                    act,
                    Some(
                        zenko_core::SessionTaskAction::Create
                            | zenko_core::SessionTaskAction::Update
                            | zenko_core::SessionTaskAction::Batch
                            | zenko_core::SessionTaskAction::Claim
                    )
                ) {
                    self.plan_recorded = true;
                }
            }
            TOOL_ZPOWERS => {
                let act = arguments
                    .get("action")
                    .and_then(Value::as_str)
                    .and_then(ZPowersAction::parse);
                match act {
                    Some(ZPowersAction::WriteSpec) => self.brainstorm_recorded = true,
                    Some(ZPowersAction::WritePlan) => self.plan_recorded = true,
                    Some(ZPowersAction::FastTrack) => {
                        let reason = arguments
                            .get("reason")
                            .and_then(Value::as_str)
                            .unwrap_or("fast_track");
                        self.fast_track_reason = Some(reason.to_string());
                    }
                    Some(ZPowersAction::RecordReview | ZPowersAction::RunReview) => {
                        self.reviews_recorded = self.reviews_recorded.saturating_add(1);
                    }
                    Some(ZPowersAction::WriteWalkthrough) => {
                        self.walkthrough_recorded = true;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    pub fn record_tool_outcome(
        &mut self,
        tool_name: &str,
        arguments: &Value,
        is_error: bool,
        output: &str,
        metadata: Option<&Value>,
    ) -> GuardVerdict {
        // Unwrap KV-cache-safe `invoke_tool` proxy so mutation, verification, and planning
        // guards observe the exact underlying deferred tool seamlessly.
        let legacy_job_wait = tool_name.eq_ignore_ascii_case(TOOL_JOB_WAIT)
            || peek_invoke_proxy_target(arguments)
                .is_some_and(|(inner, _)| inner.eq_ignore_ascii_case(TOOL_JOB_WAIT));
        let (tool_name, arguments) = unwrap_invoke_tool_args(tool_name, arguments);
        let category = classify_tool_category(tool_name, arguments);
        self.advance_phase(category, is_error);

        // Track structured planning & ZPowers artifacts recorded during the turn
        if !is_error {
            self.record_planning_outcome(tool_name, arguments);
        }

        // Track mutated workspace files, planning steps & verified completions inside `batch_tools`
        if tool_name == TOOL_BATCH_TOOLS
            && let Some(calls) = arguments.get("calls").and_then(Value::as_array)
        {
            let steps_meta = metadata.and_then(|m| m.get("steps")).and_then(Value::as_array);
            for (idx, item) in calls.iter().enumerate() {
                let raw_name = item
                    .get("tool")
                    .or_else(|| item.get("name"))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .unwrap_or("");
                if raw_name.is_empty() {
                    continue;
                }
                let raw_args = item
                    .get("args")
                    .or_else(|| item.get("arguments"))
                    .unwrap_or(&Value::Null);
                let (inner_name, inner_args) = unwrap_invoke_tool_args(raw_name, raw_args);
                if inner_name == TOOL_BATCH_TOOLS || inner_name == TOOL_INVOKE_TOOL {
                    continue;
                }
                let step_status = steps_meta
                    .and_then(|arr| arr.get(idx))
                    .and_then(|s| s.get("status"))
                    .and_then(Value::as_str)
                    .unwrap_or(match is_error {
                        true => "error",
                        false => "ok",
                    });
                if step_status == "ok" {
                    self.record_planning_outcome(inner_name, inner_args);
                }
                match (step_status, inner_name) {
                    ("ok", n) if MUTATING_FILE_TOOLS.contains(&n) => {
                        if let Some(p) = inner_args
                            .get("path")
                            .or_else(|| inner_args.get("file_path"))
                            .and_then(Value::as_str)
                        {
                            let norm = normalize_guard_path(p, self.workspace_dir.as_deref());
                            if !norm.is_empty() && !is_internal_zenko_session_path(&norm) {
                                self.mutated_files.insert(norm.clone());
                                *self.file_edit_counts.entry(norm).or_insert(0) += 1;
                                self.verification_ran = false;
                            }
                        }
                    }
                    ("ok", TOOL_SHELL_EXEC) => {
                        let cmd = inner_args
                            .get("command")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let is_explicit_verify = is_verification_command(cmd);
                        if !is_explicit_verify && is_shell_mutation_command(cmd) {
                            self.verification_ran = false;
                        } else {
                            let is_verify = is_explicit_verify
                                || (!self.mutated_files.is_empty()
                                    && !cmd.trim().is_empty()
                                    && !is_read_only_shell_command(cmd));
                            if is_verify {
                                self.verification_ran = true;
                                self.last_verification_failed = false;
                            }
                        }
                    }
                    ("ok", TOOL_LSP) => {
                        if inner_args
                            .get("action")
                            .and_then(Value::as_str)
                            .is_some_and(|a| a.eq_ignore_ascii_case("diagnostics"))
                        {
                            self.verification_ran = true;
                            self.last_verification_failed = false;
                        }
                    }
                    ("error", TOOL_SHELL_EXEC) => {
                        let cmd = inner_args
                            .get("command")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if is_verification_command(cmd) {
                            self.verification_ran = false;
                            self.last_verification_failed = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        if !is_error
            && (MUTATING_FILE_TOOLS.contains(&tool_name)
                || (tool_name == TOOL_LSP && is_lsp_tool_args_mutating(arguments)))
        {
            // Deduplicate normalized paths across `arguments` and `metadata.edited_files` so
            // a single `apply_patch`/`write_file`/`hash_edit` call is counted ONCE per file,
            // preventing 2x over-counting from falsely tripping the edit-oscillation breaker.
            let mut touched: BTreeSet<String> = BTreeSet::new();
            let ws_ref = self.workspace_dir.as_deref();
            let mut insert_norm = |raw_p: &str| {
                let norm = normalize_guard_path(raw_p, ws_ref);
                if !norm.is_empty() && !is_internal_zenko_session_path(&norm) {
                    touched.insert(norm);
                }
            };
            if let Some(p) = arguments.get("path").and_then(Value::as_str) {
                insert_norm(p);
            }
            if let Some(files) = arguments.get("files").and_then(Value::as_array) {
                for item in files {
                    if let Some(p) = item.get("move_to").or_else(|| item.get("path")).and_then(Value::as_str) {
                        insert_norm(p);
                    }
                }
            }
            if let Some(meta_files) = metadata
                .and_then(|m| m.get("edited_files"))
                .and_then(Value::as_array)
            {
                for item in meta_files {
                    if let Some(p) = item.as_str() {
                        insert_norm(p);
                    }
                }
            }
            for norm in touched {
                self.mutated_files.insert(norm.clone());
                *self.file_edit_counts.entry(norm).or_insert(0) += 1;
                self.verification_ran = false;
            }
        }
        if is_error && tool_name == TOOL_SHELL_EXEC {
            let cmd = arguments
                .get("command")
                .and_then(Value::as_str)
                .unwrap_or("");
            if is_verification_command(cmd) {
                self.verification_ran = false;
                self.last_verification_failed = true;
            }
        }
        if !is_error {
            match tool_name {
                TOOL_SHELL_EXEC => {
                    let cmd = arguments
                        .get("command")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let status = metadata.and_then(|m| m.get("status")).and_then(Value::as_str);
                    let job_id = metadata.and_then(|m| m.get("id")).and_then(Value::as_str);
                    // Accept any passing non-spoof, non-mutating shell check (never mistake
                    // `cat >> file` / `sed -i` file writes for a passing verification check).
                    let is_explicit_verify = is_verification_command(cmd);
                    if !is_explicit_verify && is_shell_mutation_command(cmd) {
                        self.verification_ran = false;
                    } else {
                        let is_substantive_check = !self.mutated_files.is_empty()
                            && !cmd.trim().is_empty()
                            && !is_read_only_shell_command(cmd);
                        if is_explicit_verify || is_substantive_check {
                            match (status, job_id) {
                                (Some(s), Some(jid)) if s == BackgroundJobStatus::Running.as_str() => {
                                    self.pending_verification_jobs.insert(jid.to_string());
                                }
                                (None, _) => {
                                    self.verification_ran = true;
                                    self.last_verification_failed = false;
                                }
                                (Some(s), _)
                                    if s == BackgroundJobStatus::Completed.as_str()
                                        && metadata
                                            .and_then(|m| m.get("exit_code"))
                                            .and_then(Value::as_i64)
                                            == Some(0) =>
                                {
                                    self.verification_ran = true;
                                    self.last_verification_failed = false;
                                }
                                _ => {}
                            }
                        }
                    }
                }
                TOOL_LSP => {
                    if !is_lsp_tool_args_mutating(arguments) && !self.mutated_files.is_empty() {
                        self.verification_ran = true;
                        self.last_verification_failed = false;
                    }
                }
                TOOL_SPAWN_AGENT => {
                    let role = arguments.get("role").and_then(Value::as_str).unwrap_or("");
                    let bg = arguments
                        .get("run_in_background")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    if !bg && matches!(role, "verifier" | "critic") && !self.mutated_files.is_empty()
                    {
                        self.verification_ran = true;
                        self.last_verification_failed = false;
                    }
                }
                TOOL_JOB_WAIT | zenko_core::TOOL_JOB_TOOL
                    if legacy_job_wait
                        || tool_name == TOOL_JOB_WAIT
                        || arguments
                            .get("action")
                            .and_then(Value::as_str)
                            .is_some_and(|a| a.eq_ignore_ascii_case("wait")) =>
                {
                    let jid = arguments
                        .get("job_id")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let job_meta = metadata.and_then(|m| m.get("job"));
                    let status_done = job_meta
                        .and_then(|j| j.get("status"))
                        .and_then(Value::as_str)
                        == Some(BackgroundJobStatus::Completed.as_str());
                    let exit_zero = job_meta
                        .and_then(|j| j.get("exit_code"))
                        .and_then(Value::as_i64)
                        == Some(0);
                    let cmd_in_meta = job_meta
                        .and_then(|j| j.get("command"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if status_done
                        && exit_zero
                        && (self.pending_verification_jobs.remove(jid)
                            || is_verification_command(cmd_in_meta))
                    {
                        self.verification_ran = true;
                        self.last_verification_failed = false;
                    } else if job_meta
                        .and_then(|j| j.get("status"))
                        .and_then(Value::as_str)
                        == Some(BackgroundJobStatus::Failed.as_str())
                        && (self.pending_verification_jobs.remove(jid)
                            || is_verification_command(cmd_in_meta))
                    {
                        self.verification_ran = false;
                        self.last_verification_failed = true;
                    }
                }
                _ => {}
            }
        }

        let batch_made_progress = tool_name == TOOL_BATCH_TOOLS
            && metadata
                .and_then(|m| m.get("succeeded"))
                .and_then(Value::as_u64)
                .is_some_and(|n| n > 0);
        let streak_is_error = is_error && !batch_made_progress;

        self.total_tool_calls = self.total_tool_calls.saturating_add(1);
        match streak_is_error {
            true => {
                self.consecutive_errors = self.consecutive_errors.saturating_add(1);
                self.total_tool_errors = self.total_tool_errors.saturating_add(1);
            }
            false => self.consecutive_errors = 0,
        }

        let args_hash = hash_canonical_json(arguments);
        let out_hash = match is_error {
            true => hash_normalized_error(&compact_preview(output, 180)),
            false => fingerprint_u64(&compact_preview(output, 180)),
        };

        if self.window.len() >= ORCH_LOOP_WINDOW_SIZE {
            self.window.pop_front();
        }
        let fp = CallFingerprint {
            tool_name: tool_name.to_string(),
            args_hash,
            out_hash,
            is_error,
        };
        self.window.push_back(fp.clone());
        if self.k_cycle_window.len() >= LOOP_GUARD_HISTORY_RING_CAP {
            self.k_cycle_window.pop_front();
        }
        self.k_cycle_window.push_back(fp);

        // 1. Repeated identical failing call detection (canonical JSON + digit-normalized stderr)
        if is_error {
            let same_failures = self
                .window
                .iter()
                .filter(|fp| {
                    fp.is_error
                        && fp.tool_name == tool_name
                        && fp.args_hash == args_hash
                        && fp.out_hash == out_hash
                })
                .count();
            if same_failures >= ORCH_LOOP_REPEAT_THRESHOLD {
                self.window.clear();
                let reason = format!(
                    "Repeated identical failing `{tool_name}` call ({same_failures}x)"
                );
                let hint = format!(
                    "<orchestrator_hint type=\"circuit_breaker\">\n\
                     Loop detector triggered: {reason}. Stop repeating the same invocation. \
                     Re-read the target file/error carefully, inspect assumptions, and pivot to a different approach or call `record_brainstorm` / `ask_user` if blocked.\n\
                     </orchestrator_hint>"
                );
                return self.escalate_or_pivot(reason, hint);
            }
        }

        // 2. Non-error spinning detection (identical successful calls yielding identical output)
        if !is_error && category != ToolCategory::Planning {
            let same_noop = self
                .window
                .iter()
                .filter(|fp| {
                    !fp.is_error
                        && fp.tool_name == tool_name
                        && fp.args_hash == args_hash
                        && fp.out_hash == out_hash
                })
                .count();
            if same_noop >= ORCH_NON_ERROR_REPEAT_THRESHOLD {
                self.window.clear();
                let reason = format!(
                    "Non-error spin loop on `{tool_name}` ({same_noop}x identical args & output)"
                );
                let hint = format!(
                    "<orchestrator_hint type=\"spin_loop\">\n\
                     Spin detector triggered: `{tool_name}` was called {same_noop} times with identical arguments and returned identical output. \
                     Use the information already in context to move forward with the next concrete step instead of re-querying.\n\
                     </orchestrator_hint>"
                );
                return self.escalate_or_pivot(reason, hint);
            }
        }

        // 2b. Periodic `k`-cycle tool-sequence loop detector (`k = 2..=4`, e.g. `A->B->A->B`
        // or `A->B->C->A->B->C` with identical canonical arguments and stagnant/failing outcomes).
        if category != ToolCategory::Planning
            && let Some(period) = detect_k_cycle_period(&self.k_cycle_window)
        {
            let cycle_tools: Vec<&str> = self
                .k_cycle_window
                .iter()
                .rev()
                .take(period)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .map(|c| c.tool_name.as_str())
                .collect();
            let seq = cycle_tools.join(" -> ");
            self.k_cycle_window.clear();
            self.window.clear();
            let reason = format!(
                "Periodic {period}-step tool cycle detected (`{seq}` repeated with identical args)"
            );
            let hint = format!(
                "<orchestrator_hint type=\"k_cycle_loop\">\n\
                 Loop detector triggered: {reason}. Break the repeating cycle immediately — inspect ground-truth state, change strategy, or consult the user via `ask_user` if blocked.\n\
                 </orchestrator_hint>"
            );
            return self.escalate_or_pivot(reason, hint);
        }

        // 3. Oscillating file-edit detection (same file mutated repeatedly with errors or thrashing)
        if MUTATING_FILE_TOOLS.contains(&tool_name)
            && let Some(path) = arguments.get("path").and_then(Value::as_str) {
                let norm = path.trim().trim_start_matches("./");
                let edit_err_repeats = self
                    .window
                    .iter()
                    .filter(|fp| {
                        MUTATING_FILE_TOOLS.contains(&fp.tool_name.as_str()) && fp.is_error
                    })
                    .count();
                let total_edits = self.file_edit_counts.get(norm).copied().unwrap_or(0);
                if edit_err_repeats >= ORCH_OSCILLATION_THRESHOLD
                    || (total_edits >= ORCH_OSCILLATION_THRESHOLD + 2 && !self.verification_ran)
                {
                    self.file_edit_counts.remove(norm);
                    let reason = format!("Repeated edit thrashing on `{norm}`");
                    let hint = format!(
                        "<orchestrator_hint type=\"edit_oscillation\">\n\
                         Edit oscillation detected on `{norm}`. Re-read the relevant section cleanly with `read_file`, verify hashes/structure, and plan a single clean edit before modifying again.\n\
                         </orchestrator_hint>"
                    );
                    return self.escalate_or_pivot(reason, hint);
                }
            }

        // 4. Consecutive error streak & ZPowers 3-Strike Systematic Debugging Breaker
        // Only escalate to ZPowers systematic debugging (`phase=debug`) after workspace mutations
        // have started and for non-planning failures; pre-mutation recon probes or planning schema
        // typos use the standard streak threshold without locking the session into debug phase.
        let zpowers_debug_enforced =
            matches!(self.zpowers_mode, ZPowersMode::Guided | ZPowersMode::Strict)
                && !self.mutated_files.is_empty()
                && category != ToolCategory::Planning;
        let strike_threshold = match zpowers_debug_enforced {
            false => ORCH_MAX_CONSECUTIVE_ERRORS,
            true => self.debug_strike_limit.max(1).min(ORCH_MAX_CONSECUTIVE_ERRORS),
        };
        if self.consecutive_errors >= strike_threshold {
            let count = self.consecutive_errors;
            self.consecutive_errors = 0;
            let zp_dir = self
                .active_session_id
                .as_deref()
                .map(crate::zpowers::workspace_rel_zpowers_dir)
                .unwrap_or_else(|| ".zenko/sessions/<id>/zpowers".to_string());
            let (reason, hint) = match zpowers_debug_enforced {
                false => (
                    format!("{count} consecutive failing tool calls"),
                    format!(
                        "<orchestrator_hint type=\"error_streak\">\n\
                         Circuit breaker triggered after {count} consecutive tool errors. Pause mutations, summarize what failed, inspect ground truth with read-only tools, and pivot strategy.\n\
                         </orchestrator_hint>"
                    ),
                ),
                true => {
                    self.zpowers_debug_triggered = true;
                    (
                        format!(
                            "ZPowers {count}-strike systematic debugging breaker triggered"
                        ),
                        format!(
                            "<orchestrator_hint type=\"zpowers_debug_breaker\">\n\
                             ZPowers 3-Strike Systematic Debugging Breaker ({count} consecutive failures): STOP patching symptoms immediately.\n\
                             1. Read the full error/stack trace and inspect ground-truth code with read-only tools.\n\
                             2. Log one falsifiable root-cause hypothesis via `{TOOL_ZPOWERS}(action=\"log_debug\", hypothesis=\"...\", evidence=\"...\")` (recorded in `{zp_dir}/debug.md`) and load `skill_view(slug=\"zpowers-debug\")` if needed.\n\
                             3. Question the underlying architecture/assumptions before making another edit, or consult the user via `ask_user` if genuinely blocked.\n\
                             </orchestrator_hint>"
                        ),
                    )
                }
            };
            return self.escalate_or_pivot(reason, hint);
        }

        // 5. Empirical P90 Turn-Envelope + Arg-Varying Oscillation Guard (bounded to 1 redirect/turn)
        // Skip once post-edit verification has already passed and all planned steps are complete,
        // and count only recent unrecovered errors for `tool_name` (resetting once 2 consecutive
        // calls to that tool succeeded so stale early-turn probes never trigger false oscillation).
        let plan_completed_and_verified = self.verification_ran
            && self
                .active_plan
                .as_ref()
                .is_some_and(|p| incomplete_steps(p).is_empty());
        if self.p90_envelope_calls > 0
            && !self.p90_redirect_sent
            && !plan_completed_and_verified
            && self.total_tool_calls > self.p90_envelope_calls
            && streak_is_error
        {
            let err_density =
                (self.total_tool_errors as f64) / (self.total_tool_calls.max(1) as f64);
            let mut same_tool_errors = 0usize;
            let mut consecutive_same_tool_ok = 0usize;
            for fp in self.window.iter().rev().filter(|fp| fp.tool_name == tool_name) {
                match fp.is_error {
                    true => {
                        same_tool_errors += 1;
                        consecutive_same_tool_ok = 0;
                    }
                    false => {
                        consecutive_same_tool_ok += 1;
                        if consecutive_same_tool_ok >= 2 {
                            break;
                        }
                    }
                }
            }
            if err_density >= zenko_core::ECONOMY_LOOP_ERROR_DENSITY_RATIO
                || same_tool_errors >= zenko_core::ECONOMY_LOOP_OSCILLATION_MIN_ERRORS
            {
                self.p90_redirect_sent = true;
                let reason = format!(
                    "P90 turn envelope exceeded ({}/{} calls, {:.0}% errors; {} recent `{tool_name}` failures)",
                    self.total_tool_calls,
                    self.p90_envelope_calls,
                    err_density * 100.0,
                    same_tool_errors
                );
                let hint = format!(
                    "<orchestrator_hint type=\"p90_loop_guard\">\n\
                     Adaptive loop guard triggered: {reason}. This task has exceeded this repository's historical P90 call budget while hitting recurring errors.\n\
                     Stop incremental trial-and-error immediately: step back, inspect root-cause ground truth cleanly, change strategy, or summarize blockers for the user.\n\
                     </orchestrator_hint>"
                );
                return self.escalate_or_pivot(reason, hint);
            }
        }

        GuardVerdict::Continue
    }

    /// Purely objective iteration-budget awareness: notifies the LLM ONCE when only a few
    /// iterations remain before wrap-up, surfacing any remaining open Task DAG items so the
    /// orchestrator can finish verification and close completed todos before budget exhaustion.
    pub fn check_iteration_pacing(
        &mut self,
        enabled: bool,
        iter_idx: usize,
        max_iters: usize,
        wave_had_plan_or_mutation: bool,
        tasks: &[zenko_core::SessionTask],
        dag_already_surfaced: bool,
    ) -> Option<(String, String)> {
        if !enabled {
            return None;
        }
        match wave_had_plan_or_mutation {
            true => self.read_probe_streak = 0,
            false => self.read_probe_streak = self.read_probe_streak.saturating_add(1),
        }

        let remaining = max_iters.saturating_sub(iter_idx + 1);
        if remaining > 0 && remaining <= ORCH_ITER_WRAPUP_REMAINING && !self.wrapup_nudge_sent {
            self.wrapup_nudge_sent = true;
            let open_count = tasks
                .iter()
                .filter(|t| t.status != zenko_core::SessionTaskStatus::Done)
                .count();
            let detail = match open_count > 0 {
                true => format!(
                    "Iteration budget low ({remaining} remaining; {open_count}/{} todo(s) open)",
                    tasks.len()
                ),
                false => format!("Iteration budget low ({remaining} remaining)"),
            };
            let dag_suffix = match (!dag_already_surfaced && open_count > 0)
                .then(|| super::plan::format_session_tasks_prompt_block(tasks))
                .flatten()
            {
                Some(dag) => format!(
                    "\nFinish remaining edits/verification and batch-update your open todos via `session_task(action=\"batch\", tasks=[...])` before the turn ends:\n{dag}"
                ),
                None => String::new(),
            };
            let hint = format!(
                "<orchestrator_hint type=\"pacing\">\n\
                 Heads-up: {remaining} tool iteration(s) remain in this turn's budget. Wrap up any pending steps or synthesize your response cleanly.{dag_suffix}\n\
                 </orchestrator_hint>"
            );
            return Some((detail, hint));
        }
        None
    }

    /// Single-shot, non-blocking advisory completion check:
    /// - Never forces brainstorming or nags on read-only turns.
    /// - Offers at most ONE concise advisory note if files were mutated without any verification
    ///   check yet, or if the LLM's own active DAG plan still has unfinished steps (resets only
    ///   when the LLM makes genuine forward DAG progress, capped by `ORCH_MAX_TOTAL_CONTINUATION_NUDGES`).
    pub fn check_completion_gate(&mut self, enabled: bool) -> Option<String> {
        if !enabled || self.intent.is_read_only() {
            self.phase = OrchestratorPhase::Done;
            return None;
        }

        let iron_law_enforced = matches!(self.zpowers_mode, ZPowersMode::Guided | ZPowersMode::Strict);
        let needs_verify = !self.mutated_files.is_empty()
            && !self.verification_ran
            && self.verify_nudges == 0;
        let needs_strict_handoff = self.zpowers_mode == ZPowersMode::Strict
            && self.mutated_files.len() >= ZPOWERS_STRICT_HANDOFF_MIN_FILES
            && self.verification_ran
            && !self.walkthrough_recorded
            && self.verify_nudges < 2;
        let unfinished_plan: Vec<String> = self
            .active_plan
            .as_ref()
            .map(|p| {
                incomplete_steps(p)
                    .into_iter()
                    .map(|s| format!("`{}: {}` ({})", s.id, s.title, s.status.as_str()))
                    .collect()
            })
            .unwrap_or_default();
        let local_plan_nudge_cap = match iron_law_enforced {
            true => ORCH_MAX_PLAN_CONTINUATION_NUDGES,
            false => ORCH_MAX_PLAN_CONTINUATION_NUDGES.min(1),
        };
        let needs_plan_continue = !unfinished_plan.is_empty()
            && self.plan_nudges < local_plan_nudge_cap
            && self.total_continuation_nudges < ORCH_MAX_TOTAL_CONTINUATION_NUDGES;

        let fail_note = match self.last_verification_failed {
            true => " Your last verification command FAILED -- fix the root cause and re-run verification before claiming completion.",
            false => "",
        };

        match (needs_verify, needs_plan_continue, needs_strict_handoff) {
            (false, false, false) => {
                self.phase = OrchestratorPhase::Done;
                None
            }
            (false, false, true) => {
                self.verify_nudges += 1;
                Some(format!(
                    "<orchestrator_hint type=\"zpowers_strict_handoff\">\n\
                     ZPowers Strict Gate: {} files were modified and verified. Before concluding, run independent two-stage review (`{TOOL_ZPOWERS}(action=\"run_review\")` or `record_review`) and write the final handoff (`{TOOL_ZPOWERS}(action=\"write_walkthrough\")`).\n\
                     </orchestrator_hint>",
                    self.mutated_files.len()
                ))
            }
            (true, false, _) => {
                self.verify_nudges += 1;
                let files: Vec<&str> = self.mutated_files.iter().map(String::as_str).collect();
                Some(match iron_law_enforced {
                    true => format!(
                        "<orchestrator_hint type=\"zpowers_iron_law\">\n\
                         ZPowers Verification Iron Law: {} file(s) were modified ({}) with NO fresh passing verification run after your last edit.{fail_note} \
                         Run the relevant build, typecheck, or test command directly (without piping through `| tail` or `| head`) and confirm a passing exit code before claiming completion.\n\
                         </orchestrator_hint>",
                        files.len(),
                        files.join(", ")
                    ),
                    false => format!(
                        "<orchestrator_hint type=\"advisory_check\">\n\
                         Advisory: {} file(s) were modified ({}) with no passing check recorded yet.{fail_note} \
                         Run a relevant verification check if appropriate, or respond directly if verification is unnecessary.\n\
                         </orchestrator_hint>",
                        files.len(),
                        files.join(", ")
                    ),
                })
            }
            (false, true, _) => {
                self.plan_nudges += 1;
                self.total_continuation_nudges += 1;
                let first_step = unfinished_plan
                    .first()
                    .map(String::as_str)
                    .unwrap_or("next open step");
                Some(format!(
                    "<orchestrator_hint type=\"advisory_check\">\n\
                     Active plan still lists {} open todo(s): {}. \
                     Execute remaining todos strictly ONE BY ONE starting with {first_step}, verify each step, and mark completed steps `done` via `session_task(action=\"batch\", tasks=[...])` before concluding.\n\
                     </orchestrator_hint>",
                    unfinished_plan.len(),
                    unfinished_plan.join(", ")
                ))
            }
            (true, true, _) => {
                self.verify_nudges += 1;
                self.plan_nudges += 1;
                self.total_continuation_nudges += 1;
                let files: Vec<&str> = self.mutated_files.iter().map(String::as_str).collect();
                Some(format!(
                    "<orchestrator_hint type=\"zpowers_iron_law\">\n\
                     ZPowers Gate: (1) modified file(s) ({}) have no fresh passing post-edit verification check yet{fail_note}, and \
                     (2) active plan still has {} open step(s) ({}). Verify your edits and update/close the plan steps before concluding.\n\
                     </orchestrator_hint>",
                    files.join(", "),
                    unfinished_plan.len(),
                    unfinished_plan.join(", ")
                ))
            }
        }
    }

    pub fn pivot_count(&self) -> usize {
        self.pivot_count
    }

    pub fn mutated_files_count(&self) -> usize {
        self.mutated_files.len()
    }

    pub fn verification_ran(&self) -> bool {
        self.verification_ran
    }

    /// Detects silent Todo-DAG drift during execution across two failure modes:
    /// 1. **Mutation drift** (`mutating_iters_since_task_update >= TODO_DRIFT_MUTATION_ITERS`):
    ///    workspace edits are happening while tracked todos stay stale.
    /// 2. **Recon / stall drift** (`iters_since_task_update >= TODO_DRIFT_STALE_ITERS`):
    ///    prolonged non-updating iterations elapsed with open todos and zero task progress or
    ///    plan replacement (e.g., unbounded exploration or an obsolete plan after workspace pivot).
    /// Returns `Some((telemetry_detail, cache_safe_hint))` bounded by `TODO_DRIFT_MAX_NUDGES`.
    pub fn check_todo_drift(
        &mut self,
        wave_mutated: bool,
        wave_updated_tasks: bool,
        tasks: &[zenko_core::SessionTask],
    ) -> Option<(String, String)> {
        let open_count = tasks
            .iter()
            .filter(|t| t.status != zenko_core::SessionTaskStatus::Done)
            .count();
        if wave_updated_tasks || open_count == 0 {
            self.mutating_iters_since_task_update = 0;
            self.iters_since_task_update = 0;
            return None;
        }
        self.iters_since_task_update = self.iters_since_task_update.saturating_add(1);
        if wave_mutated {
            self.mutating_iters_since_task_update =
                self.mutating_iters_since_task_update.saturating_add(1);
        }
        let mutation_drift = self.mutating_iters_since_task_update >= TODO_DRIFT_MUTATION_ITERS;
        let stale_drift = self.iters_since_task_update >= TODO_DRIFT_STALE_ITERS;
        if (!mutation_drift && !stale_drift) || self.todo_drift_nudges >= TODO_DRIFT_MAX_NUDGES {
            return None;
        }
        let muts = self.mutating_iters_since_task_update;
        let stale = self.iters_since_task_update;
        self.mutating_iters_since_task_update = 0;
        self.iters_since_task_update = 0;
        self.todo_drift_nudges = self.todo_drift_nudges.saturating_add(1);
        let dag = super::plan::format_session_tasks_prompt_block(tasks)?;
        let (cur_task, next_task) = super::plan::select_current_and_next_tasks(tasks);
        let focus_line = match (cur_task, next_task) {
            (Some(cur), Some(nxt)) => format!(
                " Focus strictly ONE BY ONE on `{}` (\"{}\"), verify it, then mark it `done` and advance `{}` to `in_progress`.",
                cur.id, cur.title, nxt.id
            ),
            (Some(cur), None) => format!(
                " Focus on finishing and verifying the final open todo `{}` (\"{}\"), then mark it `done`.",
                cur.id, cur.title
            ),
            (None, _) => String::new(),
        };
        let total = tasks.len();
        let (detail, guidance) = match mutation_drift {
            true => (
                format!(
                    "Todo-DAG drift across {muts} editing wave(s) ({open_count}/{total} open); requesting batch status sync"
                ),
                format!(
                    "Live Todo Check: you have mutated files across {muts} consecutive iteration(s) without updating your tracked todos ({open_count}/{total} still open).{focus_line} \
                     Batch-mark completed steps `done` (with verification evidence) and the single active step `in_progress` in ONE call via `session_task(action=\"batch\", tasks=[...])`:"
                ),
            ),
            false => (
                format!(
                    "Todo-DAG stale across {stale} iteration(s) ({open_count}/{total} open); nudging execution/sync"
                ),
                format!(
                    "Live Todo Check: {stale} consecutive iteration(s) elapsed with {open_count}/{total} open todo(s) and zero task updates.{focus_line} \
                     Stop unbounded exploration and execute the `[CURRENT]` task NOW. If the workspace differs from the original plan and those tasks are obsolete, atomically replace them in ONE call via `session_task(action=\"batch\", replace_existing=true, tasks=[...])` or `zpowers(action=\"write_plan\", ...)`:"
                ),
            ),
        };
        let hint = format!(
            "<orchestrator_hint type=\"todo_sync\">\n\
             {guidance}\n\
             {dag}\n\
             </orchestrator_hint>"
        );
        Some((detail, hint))
    }
}

/// Zero-regex exact line-hash doom-loop detector for degenerate repetitive LLM prose/thinking.
/// Skips fenced code blocks and Markdown table rows, and preserves digits so numbered tables
/// and structured test output never trigger false positives.
pub fn detect_text_doom_loop(text: &str) -> Option<String> {
    let mut in_fence = false;
    let mut prose_lines: Vec<String> = Vec::new();
    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || (trimmed.starts_with('|') && trimmed.ends_with('|')) {
            continue;
        }
        if trimmed.chars().count() >= ORCH_TEXT_DOOM_MIN_LINE_CHARS {
            prose_lines.push(trimmed.to_ascii_lowercase());
        }
    }
    if prose_lines.len() < ORCH_TEXT_DOOM_MIN_LINES {
        return None;
    }
    let mut counts: HashMap<u64, usize> = HashMap::with_capacity(prose_lines.len());
    for line in &prose_lines {
        let h = fingerprint_u64(line);
        let c = counts.entry(h).or_insert(0);
        *c += 1;
        if *c >= ORCH_TEXT_DOOM_REPEAT_THRESHOLD {
            return Some(format!(
                "Degenerate text/reasoning repetition detected ({c}x identical line)"
            ));
        }
    }
    None
}

/// Detects an exact periodic multi-tool cycle (`k = 2..=LOOP_GUARD_K_CYCLE_MAX_PERIOD`) at the
/// tail of the canonical call ring buffer. Requires exact `(tool_name, args_hash)` equality across
/// both repetitions AND either a stagnant identical output hash or an error inside the cycle so
/// legitimate progressing check loops never false-positive.
fn detect_k_cycle_period(ring: &VecDeque<CallFingerprint>) -> Option<usize> {
    let n = ring.len();
    for k in 2..=LOOP_GUARD_K_CYCLE_MAX_PERIOD {
        if n < 2 * k {
            continue;
        }
        let mut all_same_call = true;
        let mut stagnant_or_error = false;
        let mut distinct_calls = false;
        let first = &ring[n - k];
        for off in 0..k {
            let cur = &ring[n - 1 - off];
            let prev = &ring[n - 1 - k - off];
            if cur.tool_name != prev.tool_name || cur.args_hash != prev.args_hash {
                all_same_call = false;
                break;
            }
            if cur.is_error || prev.is_error || cur.out_hash == prev.out_hash {
                stagnant_or_error = true;
            }
            if cur.tool_name != first.tool_name || cur.args_hash != first.args_hash {
                distinct_calls = true;
            }
        }
        if all_same_call && distinct_calls && stagnant_or_error {
            return Some(k);
        }
    }
    None
}

/// Deterministic mid-stream marathon-thinking & repetition-collapse guard (zero regex, O(window)).
/// Invoked periodically while `LlmDelta::Thinking` streams before any text/tool output arrives:
/// 1. Enforces `THINKING_GUARD_HARD_CHAR_CAP` so runaway reasoning cannot burn entire `max_tokens`.
/// 2. Detects tail line repetition (`>= THINKING_GUARD_REPEAT_MIN_HITS` within last 16 lines) OR
///    24-byte shingle collapse (`< 22%` unique shingles over the trailing 2,048 bytes).
pub fn detect_midstream_marathon_thinking(thinking: &str) -> Option<String> {
    if thinking.len() < THINKING_GUARD_MIN_CHARS {
        return None;
    }
    if thinking.len() >= THINKING_GUARD_HARD_CHAR_CAP {
        return Some(format!(
            "Mid-stream marathon thinking exceeded safety ceiling ({} chars) without emitting text or tool calls",
            thinking.len()
        ));
    }

    // 1. Tail line-hash repetition check across last N substantial reasoning lines
    let mut recent_hashes: HashMap<u64, usize> = HashMap::with_capacity(THINKING_GUARD_REPEAT_LINE_WINDOW);
    let mut inspected = 0usize;
    for raw in thinking.lines().rev() {
        let trimmed = raw.trim();
        if trimmed.chars().count() < 20 {
            continue;
        }
        inspected += 1;
        let h = fingerprint_u64(&trimmed.to_ascii_lowercase());
        let c = recent_hashes.entry(h).or_insert(0);
        *c += 1;
        if *c >= THINKING_GUARD_REPEAT_MIN_HITS {
            return Some(format!(
                "Mid-stream degenerate thinking loop detected ({c}x repeated reasoning line)"
            ));
        }
        if inspected >= THINKING_GUARD_REPEAT_LINE_WINDOW {
            break;
        }
    }

    // 2. Trailing 2,048-byte shingle-collapse check (zero-alloc deterministic LZ77 analogue)
    let tail_start = thinking.len().saturating_sub(2_048);
    let mut aligned_start = tail_start;
    while aligned_start < thinking.len() && !thinking.is_char_boundary(aligned_start) {
        aligned_start += 1;
    }
    let tail = thinking[aligned_start..].as_bytes();
    if tail.len() >= 1_024 {
        let step = 8usize;
        let win = 24usize;
        let mut total_shingles = 0usize;
        let mut unique_shingles: BTreeSet<u64> = BTreeSet::new();
        let mut pos = 0usize;
        while pos + win <= tail.len() {
            let mut h = FNV1A_OFFSET_BASIS;
            for &b in &tail[pos..pos + win] {
                h ^= b.to_ascii_lowercase() as u64;
                h = h.wrapping_mul(FNV1A_PRIME);
            }
            unique_shingles.insert(h);
            total_shingles += 1;
            pos += step;
        }
        if total_shingles >= 64 && unique_shingles.len() * 100 < total_shingles * 22 {
            return Some(format!(
                "Mid-stream thinking repetition collapse detected ({}/{} unique tail shingles)",
                unique_shingles.len(),
                total_shingles
            ));
        }
    }

    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShellChainOp {
    None,
    And,
    Or,
    Pipe,
    Semi,
}

/// Parses a heredoc delimiter specification right after `<<` (rejecting bash `<<<` here-strings).
fn parse_heredoc_spec(bytes: &[u8], start: usize) -> Option<(String, bool, usize)> {
    if start < bytes.len() && bytes[start] == b'<' {
        return None;
    }
    let mut pos = start;
    let strip_tabs = match pos < bytes.len() && bytes[pos] == b'-' {
        true => {
            pos += 1;
            true
        }
        false => false,
    };
    while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t') {
        pos += 1;
    }
    let mut delim_bytes: Vec<u8> = Vec::new();
    let mut q_single = false;
    let mut q_double = false;
    while pos < bytes.len() {
        let c = bytes[pos];
        match (q_single, q_double, c) {
            (false, false, b'\'') => {
                q_single = true;
                pos += 1;
            }
            (true, false, b'\'') => {
                q_single = false;
                pos += 1;
            }
            (false, false, b'"') => {
                q_double = true;
                pos += 1;
            }
            (false, true, b'"') => {
                q_double = false;
                pos += 1;
            }
            (false, _, b'\\') if pos + 1 < bytes.len() => {
                delim_bytes.push(bytes[pos + 1]);
                pos += 2;
            }
            (
                false,
                false,
                b' ' | b'\t' | b'\n' | b'\r' | b';' | b'|' | b'&' | b'<' | b'>' | b'(' | b')',
            ) => break,
            _ => {
                delim_bytes.push(c);
                pos += 1;
            }
        }
    }
    let delim = String::from_utf8_lossy(&delim_bytes).into_owned();
    match delim.is_empty() {
        true => None,
        false => Some((delim, strip_tabs, pos)),
    }
}

/// Quote- and heredoc-aware zero-regex scanner splitting shell commands into
/// `(segment, following_operator)` pairs while consuming heredoc bodies without
/// misclassifying embedded newlines as `;` exit-masking chains.
fn split_shell_segments(cmd: &str) -> Vec<(String, ShellChainOp)> {
    let bytes = cmd.as_bytes();
    let mut out = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    let mut pending_heredocs: VecDeque<(String, bool)> = VecDeque::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        match (in_single, in_double, b) {
            (false, false, b'\'') => {
                in_single = true;
                cur.push(b'\'');
                i += 1;
            }
            (true, false, b'\'') => {
                in_single = false;
                cur.push(b'\'');
                i += 1;
            }
            (false, false, b'"') => {
                in_double = true;
                cur.push(b'"');
                i += 1;
            }
            (false, true, b'"') => {
                in_double = false;
                cur.push(b'"');
                i += 1;
            }
            (false, _, b'\\') if i + 1 < bytes.len() => {
                cur.push(b);
                cur.push(bytes[i + 1]);
                i += 2;
            }
            (false, false, b'<') if i + 1 < bytes.len() && bytes[i + 1] == b'<' => {
                if let Some((delim, strip_tabs, end_pos)) = parse_heredoc_spec(bytes, i + 2) {
                    cur.extend_from_slice(&bytes[i..end_pos]);
                    pending_heredocs.push_back((delim, strip_tabs));
                    i = end_pos;
                } else {
                    cur.push(b);
                    i += 1;
                }
            }
            (false, false, b'&') if i + 1 < bytes.len() && bytes[i + 1] == b'&' => {
                out.push((
                    String::from_utf8_lossy(&cur).into_owned(),
                    ShellChainOp::And,
                ));
                cur.clear();
                i += 2;
            }
            (false, false, b'&') => {
                // Keep fd redirections (`2>&1`, `>&2`, `<&0`) intact; split background separator `&`!
                if matches!(cur.last(), Some(b'>' | b'<')) {
                    cur.push(b'&');
                } else {
                    out.push((
                        String::from_utf8_lossy(&cur).into_owned(),
                        ShellChainOp::Semi,
                    ));
                    cur.clear();
                }
                i += 1;
            }
            (false, false, b'|') if i + 1 < bytes.len() && bytes[i + 1] == b'|' => {
                out.push((
                    String::from_utf8_lossy(&cur).into_owned(),
                    ShellChainOp::Or,
                ));
                cur.clear();
                i += 2;
            }
            (false, false, b'|') => {
                out.push((
                    String::from_utf8_lossy(&cur).into_owned(),
                    ShellChainOp::Pipe,
                ));
                cur.clear();
                i += 1;
            }
            (false, false, b';') => {
                out.push((
                    String::from_utf8_lossy(&cur).into_owned(),
                    ShellChainOp::Semi,
                ));
                cur.clear();
                i += 1;
            }
            (false, false, b'\r') if pending_heredocs.is_empty() => {
                out.push((
                    String::from_utf8_lossy(&cur).into_owned(),
                    ShellChainOp::Semi,
                ));
                cur.clear();
                i += 1;
            }
            (false, false, b'\n') => {
                i += 1;
                if !pending_heredocs.is_empty() {
                    while let Some((delim, strip_tabs)) = pending_heredocs.pop_front() {
                        while i < bytes.len() {
                            let line_start = i;
                            while i < bytes.len() && bytes[i] != b'\n' {
                                i += 1;
                            }
                            let line_end = i;
                            if i < bytes.len() && bytes[i] == b'\n' {
                                i += 1;
                            }
                            let raw_line = String::from_utf8_lossy(&bytes[line_start..line_end]);
                            let trimmed = raw_line.trim_end_matches('\r');
                            let candidate = match strip_tabs {
                                true => trimmed.trim_start_matches('\t'),
                                false => trimmed,
                            };
                            if candidate == delim {
                                break;
                            }
                        }
                    }
                    // Only emit `;` separator if another real command follows the closed heredoc
                    if bytes[i..].iter().any(|c| !c.is_ascii_whitespace()) {
                        out.push((
                            String::from_utf8_lossy(&cur).into_owned(),
                            ShellChainOp::Semi,
                        ));
                        cur.clear();
                    }
                } else {
                    out.push((
                        String::from_utf8_lossy(&cur).into_owned(),
                        ShellChainOp::Semi,
                    ));
                    cur.clear();
                }
            }
            _ => {
                cur.push(b);
                i += 1;
            }
        }
    }
    let tail = String::from_utf8_lossy(&cur).into_owned();
    if !tail.trim().is_empty() {
        out.push((tail, ShellChainOp::None));
    }
    out
}

fn is_shell_boundary(bytes: &[u8], idx: usize) -> bool {
    idx >= bytes.len()
        || matches!(
            bytes[idx],
            b' ' | b'\t' | b'\n' | b'\r' | b';' | b'|' | b'&' | b')'
        )
}

struct PendingHeredoc {
    delimiter: Vec<u8>,
    strip_tabs: bool,
    quoted: bool,
}

fn parse_heredoc_delimiter(
    bytes: &[u8],
    start: usize,
    strip_tabs: bool,
) -> Option<(PendingHeredoc, usize)> {
    let mut i = start;
    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
        i += 1;
    }
    if i >= bytes.len()
        || matches!(
            bytes[i],
            b'\n' | b'\r' | b';' | b'|' | b'&' | b'(' | b')' | b'<' | b'>'
        )
    {
        return None;
    }
    let mut delimiter = Vec::new();
    let mut quoted = false;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' => {
                quoted = true;
                i += 1;
                while i < bytes.len() && bytes[i] != b'\'' {
                    delimiter.push(bytes[i]);
                    i += 1;
                }
                if i < bytes.len() {
                    i += 1;
                }
            }
            b'"' => {
                quoted = true;
                i += 1;
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        delimiter.push(bytes[i + 1]);
                        i += 2;
                    } else {
                        delimiter.push(bytes[i]);
                        i += 1;
                    }
                }
                if i < bytes.len() {
                    i += 1;
                }
            }
            b'\\' if i + 1 < bytes.len() => {
                quoted = true;
                delimiter.push(bytes[i + 1]);
                i += 2;
            }
            b' ' | b'\t' | b'\n' | b'\r' | b';' | b'|' | b'&' | b'(' | b')' | b'<' | b'>' => {
                break;
            }
            b => {
                delimiter.push(b);
                i += 1;
            }
        }
    }
    (!delimiter.is_empty()).then_some((
        PendingHeredoc {
            delimiter,
            strip_tabs,
            quoted,
        },
        i,
    ))
}

fn trim_leading_tabs(line: &[u8]) -> &[u8] {
    let start = line.iter().position(|&b| b != b'\t').unwrap_or(line.len());
    &line[start..]
}

fn line_has_unquoted_heredoc_subst(line: &[u8]) -> bool {
    let mut i = 0usize;
    while i < line.len() {
        match line[i] {
            b'\\' if i + 1 < line.len() => i += 2,
            b'$' if i + 1 < line.len() && line[i + 1] == b'(' => return true,
            b'`' => return true,
            _ => i += 1,
        }
    }
    false
}

/// Single-pass quote- and heredoc-aware zero-regex scanner returning `(has_write_redirect, has_cmd_substitution)`:
/// - `has_write_redirect`: unquoted `>` / `>>` / `>(` outside heredoc bodies, excluding benign `2>/dev/null` and `2>&1`.
/// - `has_cmd_substitution`: `$(...)`, backticks, or `<(` process substitution (still detected inside unquoted `<<EOF` bodies).
fn scan_shell_syntax(cmd: &str) -> (bool, bool) {
    let bytes = cmd.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut has_write_redir = false;
    let mut has_subst = false;
    let mut pending_heredocs: VecDeque<PendingHeredoc> = VecDeque::new();
    let mut i = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        match (in_single, in_double, b) {
            (false, false, b'\'') => {
                in_single = true;
                i += 1;
            }
            (true, false, b'\'') => {
                in_single = false;
                i += 1;
            }
            (false, false, b'"') => {
                in_double = true;
                i += 1;
            }
            (false, true, b'"') => {
                in_double = false;
                i += 1;
            }
            (false, _, b'\\') if i + 1 < bytes.len() => {
                i += 2;
            }
            (false, false, b'<') if i + 1 < bytes.len() && bytes[i + 1] == b'<' => {
                if bytes.get(i + 2) == Some(&b'<') {
                    // Bash here-string (`<<<`), not a multiline heredoc.
                    i += 3;
                } else {
                    let strip_tabs = bytes.get(i + 2) == Some(&b'-');
                    let delim_start = i + match strip_tabs {
                        true => 3,
                        false => 2,
                    };
                    match parse_heredoc_delimiter(bytes, delim_start, strip_tabs) {
                        Some((hd, next_i)) => {
                            pending_heredocs.push_back(hd);
                            i = next_i;
                        }
                        None => i += 2,
                    }
                }
            }
            (false, false, b'\n') if !pending_heredocs.is_empty() => {
                i += 1;
                while let Some(hd) = pending_heredocs.pop_front() {
                    while i < bytes.len() {
                        let line_start = i;
                        while i < bytes.len() && bytes[i] != b'\n' {
                            i += 1;
                        }
                        let raw_line = &bytes[line_start..i];
                        let line_no_cr = raw_line.strip_suffix(b"\r").unwrap_or(raw_line);
                        let cmp_line = match hd.strip_tabs {
                            true => trim_leading_tabs(line_no_cr),
                            false => line_no_cr,
                        };
                        if i < bytes.len() {
                            i += 1;
                        }
                        if cmp_line == hd.delimiter.as_slice() {
                            break;
                        }
                        if !hd.quoted && line_has_unquoted_heredoc_subst(line_no_cr) {
                            has_subst = true;
                        }
                    }
                }
            }
            (false, false, b'2')
                if (i == 0 || is_shell_boundary(bytes, i - 1))
                    && bytes[i..].starts_with(b"2>/dev/null")
                    && is_shell_boundary(bytes, i + 11) =>
            {
                i += 11;
            }
            (false, false, b'2')
                if (i == 0 || is_shell_boundary(bytes, i - 1))
                    && bytes[i..].starts_with(b"2>&1")
                    && is_shell_boundary(bytes, i + 4) =>
            {
                i += 4;
            }
            (false, false, b'>') => {
                has_write_redir = true;
                i += 1;
            }
            (false, false, b'<') if i + 1 < bytes.len() && bytes[i + 1] == b'(' => {
                has_subst = true;
                i += 2;
            }
            (false, _, b'$') if i + 1 < bytes.len() && bytes[i + 1] == b'(' => {
                has_subst = true;
                i += 2;
            }
            (false, _, b'`') => {
                has_subst = true;
                i += 1;
            }
            _ => i += 1,
        }
    }
    (has_write_redir, has_subst)
}

/// Strict read-only guard (Plan Mode & ExecPolicy): rejects both write redirections (`>`) AND
/// command/process substitutions (`$(...)`, backticks, `<(`).
fn has_shell_mutation_syntax(cmd: &str) -> bool {
    let (redir, subst) = scan_shell_syntax(cmd);
    redir || subst
}

fn segment_has_sed_in_place(segment: &str) -> bool {
    let raw_tokens: Vec<&str> = segment.split_whitespace().collect();
    raw_tokens.first().is_some_and(|t| t.eq_ignore_ascii_case("sed"))
        && raw_tokens.iter().skip(1).any(|tok| {
            READ_ONLY_SED_MUTATING_FLAGS
                .iter()
                .any(|flag| tok.starts_with(flag))
        })
}

fn segment_has_find_mutation(segment: &str) -> bool {
    let raw_tokens: Vec<&str> = segment.split_whitespace().collect();
    raw_tokens.first().is_some_and(|t| t.eq_ignore_ascii_case("find"))
        && raw_tokens.iter().skip(1).any(|tok| {
            READ_ONLY_FIND_MUTATING_FLAGS
                .iter()
                .any(|flag| tok.eq_ignore_ascii_case(flag))
        })
}

/// Definite file-mutating shell classifier (`>`, `>>`, `sed -i`, `find -delete`/`-exec`) used for
/// `ToolCategory::Mutation`, ZPowers Plan-First Gate, and post-edit verification invalidation.
/// Intentionally does NOT treat benign read-only probes containing `$(command -v ...)` as edits.
fn is_shell_mutation_command(cmd: &str) -> bool {
    scan_shell_syntax(cmd).0
        || split_shell_segments(cmd)
            .iter()
            .any(|(seg, _)| segment_has_sed_in_place(seg) || segment_has_find_mutation(seg))
}

fn segment_is_read_only_git_tag(normalized_tokens: &[&str]) -> bool {
    let is_git_tag = normalized_tokens
        .first()
        .is_some_and(|t| t.eq_ignore_ascii_case("git"))
        && normalized_tokens
            .get(1)
            .is_some_and(|t| t.eq_ignore_ascii_case("tag"));
    if !is_git_tag {
        return false;
    }
    let mut saw_list_flag = false;
    let mut expect_value = false;
    for &tok in normalized_tokens.iter().skip(2) {
        if expect_value {
            expect_value = false;
            continue;
        }
        let is_mutating_flag = READ_ONLY_GIT_TAG_MUTATING_FLAGS.iter().any(|flag| {
            tok == *flag
                || (flag.starts_with("--")
                    && tok.starts_with(flag)
                    && tok.as_bytes().get(flag.len()) == Some(&b'='))
        }) || (tok.starts_with('-')
            && !tok.starts_with("--")
            && tok
                .bytes()
                .skip(1)
                .any(|b| matches!(b, b'a' | b's' | b'u' | b'f' | b'd' | b'm' | b'F')));
        if is_mutating_flag {
            return false;
        }
        match tok {
            "-l" | "--list" => saw_list_flag = true,
            t if READ_ONLY_GIT_TAG_VALUE_FLAGS.contains(&t) => expect_value = true,
            t if t.starts_with('-') => {}
            _ if saw_list_flag => {}
            _ => return false,
        }
    }
    true
}

fn segment_is_read_only_shell(segment: &str) -> bool {
    let raw_tokens: Vec<&str> = segment.split_whitespace().collect();
    if raw_tokens.is_empty() {
        return false;
    }
    // Normalize `git -C <dir> <subcmd...>` -> `git <subcmd...>` so read-only cross-repo git probes
    // (`git -C /other/repo status`, `git -C /other/repo remote -v`) never trigger false checkpoints.
    let normalized_tokens: Vec<&str> = match (
        raw_tokens.first().copied(),
        raw_tokens.get(1).copied(),
        raw_tokens.get(2).copied(),
    ) {
        (Some(bin), Some("-C"), Some(_dir)) if bin.eq_ignore_ascii_case("git") => {
            let mut v = Vec::with_capacity(raw_tokens.len().saturating_sub(2));
            v.push(bin);
            v.extend_from_slice(&raw_tokens[3..]);
            v
        }
        _ => raw_tokens.clone(),
    };
    let is_git_tag_cmd = normalized_tokens
        .first()
        .is_some_and(|t| t.eq_ignore_ascii_case("git"))
        && normalized_tokens
            .get(1)
            .is_some_and(|t| t.eq_ignore_ascii_case("tag"));
    if is_git_tag_cmd {
        return segment_is_read_only_git_tag(&normalized_tokens);
    }
    let lower_tokens: Vec<String> = normalized_tokens
        .iter()
        .take(4)
        .map(|t| t.to_ascii_lowercase())
        .collect();
    let matches_prefix = READ_ONLY_SHELL_CMD_PREFIXES.iter().any(|prefix| {
        lower_tokens.len() >= prefix.len()
            && lower_tokens[..prefix.len()]
                .iter()
                .zip(*prefix)
                .all(|(a, b)| a.as_str() == *b)
    });
    if !matches_prefix {
        return false;
    }
    if lower_tokens.first().map(String::as_str) == Some("find")
        && raw_tokens.iter().any(|tok| {
            READ_ONLY_FIND_MUTATING_FLAGS
                .iter()
                .any(|flag| tok.eq_ignore_ascii_case(flag))
        })
    {
        return false;
    }
    if segment_has_sed_in_place(segment) {
        return false;
    }
    true
}

/// Deterministic zero-regex allowlist verifying that EVERY segment of a shell command is strictly
/// read-only with zero redirection or command/process substitution (enforces Phase-0 Intent Gate).
pub fn is_read_only_shell_command(cmd: &str) -> bool {
    if has_shell_mutation_syntax(cmd) {
        return false;
    }
    let segments = split_shell_segments(cmd);
    !segments.is_empty()
        && segments
            .iter()
            .all(|(seg, _)| segment_is_read_only_shell(seg))
}

fn segment_matches_verification(segment: &str) -> bool {
    let raw_tokens: Vec<&str> = segment.split_whitespace().collect();
    if raw_tokens.is_empty() {
        return false;
    }
    // Reject case-sensitive (`-V`, `-h`) and case-insensitive (`--version`, `--help`, `help`) spoofs
    // while explicitly allowing lowercase `-v` (verbose in `pytest -v`, `cargo test -v`, `go test -v`).
    let is_spoof = raw_tokens.iter().any(|tok| {
        VERIFICATION_SPOOF_FLAGS_EXACT.contains(tok)
            || VERIFICATION_SPOOF_FLAGS_CI
                .iter()
                .any(|f| tok.eq_ignore_ascii_case(f))
    });
    if is_spoof {
        return false;
    }
    let lower_tokens: Vec<String> = raw_tokens
        .iter()
        .take(4)
        .map(|t| t.to_ascii_lowercase())
        .collect();
    let prefix_hit = VERIFICATION_CMD_PREFIXES.iter().any(|prefix| {
        lower_tokens.len() >= prefix.len()
            && lower_tokens[..prefix.len()]
                .iter()
                .zip(*prefix)
                .all(|(a, b)| a.as_str() == *b)
    });
    if prefix_hit {
        return true;
    }
    segment_matches_test_script_runner(&lower_tokens)
}

/// Deterministic zero-regex matcher for direct test-script runner invocations
/// (e.g. `python3 test_calc.py`, `python3 tests/calc_test.py`, `node auth.test.js`).
fn segment_matches_test_script_runner(lower_tokens: &[String]) -> bool {
    let Some(runner) = lower_tokens.first().map(String::as_str) else {
        return false;
    };
    let runner_base = runner.rsplit('/').next().unwrap_or(runner);
    if !VERIFICATION_SCRIPT_RUNNERS.contains(&runner_base) {
        return false;
    }
    lower_tokens.iter().skip(1).any(|tok| {
        if tok.starts_with('-') {
            return false;
        }
        let base = tok.rsplit('/').next().unwrap_or(tok.as_str());
        let stem = base.rsplit_once('.').map(|(s, _)| s).unwrap_or(base);
        stem.starts_with("test_")
            || stem.ends_with("_test")
            || stem.ends_with(".test")
            || stem.ends_with(".spec")
            || stem == "tests"
            || stem == "test"
    })
}

/// Deterministic zero-regex detector for genuine build/test/lint verification shell commands.
/// - Rejects version/help spoofs (`--version`, `-V`, `--help`, `-h`, `help`) while allowing `-v` (verbose).
/// - Rejects exit-status masking chains (`cargo test || true`, `cargo test ; echo ok`, `cargo test | tail`).
/// - Allows strict short-circuit `&&` chains (`cd webui && npm run build`, `cargo check && cargo test`).
pub fn is_verification_command(cmd: &str) -> bool {
    let segments = split_shell_segments(cmd);
    let mut matched_real_verifier = false;

    for (seg, next_op) in segments {
        if !segment_matches_verification(&seg) {
            continue;
        }
        // Only count a verification segment if its failure CANNOT be masked by `||`, `;`, or `|`
        match next_op {
            ShellChainOp::None | ShellChainOp::And => {
                matched_real_verifier = true;
            }
            ShellChainOp::Or | ShellChainOp::Pipe | ShellChainOp::Semi => {
                return false;
            }
        }
    }

    matched_real_verifier
}

/// Canonical JSON 64-bit FNV-1a hash independent of object key insertion order.
pub fn hash_canonical_json(val: &Value) -> u64 {
    let mut h = FNV1A_OFFSET_BASIS;
    feed_canonical_json(&mut h, val);
    h
}

fn feed_bytes(h: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *h ^= u64::from(b);
        *h = h.wrapping_mul(FNV1A_PRIME);
    }
}

fn feed_canonical_json(h: &mut u64, val: &Value) {
    match val {
        Value::Null => feed_bytes(h, b"N"),
        Value::Bool(b) => feed_bytes(h, match b { true => b"T", false => b"F" }),
        Value::Number(n) => {
            feed_bytes(h, b"#");
            feed_bytes(h, n.to_string().as_bytes());
            feed_bytes(h, b";");
        }
        Value::String(s) => {
            feed_bytes(h, b"S");
            feed_bytes(h, s.as_bytes());
            feed_bytes(h, b"\0");
        }
        Value::Array(arr) => {
            feed_bytes(h, b"[");
            for item in arr {
                feed_canonical_json(h, item);
                feed_bytes(h, b",");
            }
            feed_bytes(h, b"]");
        }
        Value::Object(map) => {
            let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
            keys.sort_unstable();
            feed_bytes(h, b"{");
            for k in keys {
                feed_bytes(h, k.as_bytes());
                feed_bytes(h, b":");
                if let Some(v) = map.get(k) {
                    feed_canonical_json(h, v);
                }
                feed_bytes(h, b",");
            }
            feed_bytes(h, b"}");
        }
    }
}

/// Digit-normalized FNV-1a hash collapsing volatile numbers (PIDs, timestamps, line numbers).
fn hash_normalized_error(input: &str) -> u64 {
    let mut h = FNV1A_OFFSET_BASIS;
    let mut in_digits = false;
    for b in input.bytes() {
        match b.is_ascii_digit() {
            true => {
                if !in_digits {
                    feed_bytes(&mut h, b"#");
                    in_digits = true;
                }
            }
            false => {
                in_digits = false;
                feed_bytes(&mut h, &[b.to_ascii_lowercase()]);
            }
        }
    }
    h
}

fn fingerprint_u64(input: &str) -> u64 {
    let mut hash = FNV1A_OFFSET_BASIS;
    feed_bytes(&mut hash, input.as_bytes());
    hash
}

fn normalize_guard_path(raw: &str, workspace_dir: Option<&std::path::Path>) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let rel = workspace_dir
        .and_then(|ws| std::path::Path::new(trimmed).strip_prefix(ws).ok())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| trimmed.to_string());
    rel.trim_start_matches("./").to_string()
}

fn patch_edits_within_micro_bounds(obj: &Value) -> bool {
    if let Some(edits) = obj.get("edits").and_then(Value::as_array) {
        if edits.is_empty() || edits.len() > ZPOWERS_MICRO_EDIT_MAX_HUNKS {
            return false;
        }
        let mut total_lines = 0usize;
        let mut total_bytes = 0usize;
        for item in edits {
            let old_s = item
                .get("old_text")
                .or_else(|| item.get("old_string"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let new_s = item
                .get("new_text")
                .or_else(|| item.get("new_string"))
                .and_then(Value::as_str)
                .unwrap_or("");
            total_lines = total_lines.saturating_add(old_s.lines().count().max(new_s.lines().count()).max(1));
            total_bytes = total_bytes.saturating_add(new_s.len());
        }
        return total_lines <= ZPOWERS_MICRO_EDIT_MAX_LINES
            && total_bytes <= ZPOWERS_MICRO_EDIT_MAX_BYTES;
    }
    let old_s = obj
        .get("old_text")
        .or_else(|| obj.get("old_string"))
        .and_then(Value::as_str);
    let new_s = obj
        .get("new_text")
        .or_else(|| obj.get("new_string"))
        .and_then(Value::as_str);
    let (Some(old_s), Some(new_s)) = (old_s, new_s) else {
        return false;
    };
    let lines = old_s.lines().count().max(new_s.lines().count()).max(1);
    lines <= ZPOWERS_MICRO_EDIT_MAX_LINES && new_s.len() <= ZPOWERS_MICRO_EDIT_MAX_BYTES
}

fn extract_raw_patch_micro_target(
    patch: &str,
    workspace_dir: Option<&std::path::Path>,
) -> Option<String> {
    if patch.is_empty() || patch.len() > ZPOWERS_MICRO_EDIT_MAX_BYTES {
        return None;
    }
    let mut targets: BTreeSet<String> = BTreeSet::new();
    let mut changed_lines = 0usize;
    for line in patch.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with(CODEX_PATCH_ADD_FILE)
            || trimmed.starts_with(CODEX_PATCH_DELETE_FILE)
            || trimmed.starts_with(CODEX_PATCH_MOVE_TO)
            || trimmed.starts_with(UNIFIED_DIFF_RENAME_FROM)
            || trimmed.starts_with(UNIFIED_DIFF_RENAME_TO)
        {
            return None;
        }
        if let Some(rest) = trimmed.strip_prefix(CODEX_PATCH_UPDATE_FILE) {
            let norm = normalize_guard_path(rest, workspace_dir);
            if !norm.is_empty() {
                targets.insert(norm);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix(UNIFIED_DIFF_NEW_PREFIX) {
            let clean = rest.split('\t').next().unwrap_or(rest).trim();
            if clean == UNIFIED_DIFF_DEV_NULL {
                return None;
            }
            let stripped = clean.strip_prefix("b/").unwrap_or(clean);
            let norm = normalize_guard_path(stripped, workspace_dir);
            if !norm.is_empty() {
                targets.insert(norm);
            }
            continue;
        }
        if (line.starts_with('+') && !line.starts_with(UNIFIED_DIFF_NEW_PREFIX))
            || (line.starts_with('-') && !line.starts_with(UNIFIED_DIFF_OLD_PREFIX))
        {
            changed_lines = changed_lines.saturating_add(1);
        }
    }
    match targets.len() == 1 && changed_lines <= ZPOWERS_MICRO_EDIT_MAX_LINES {
        true => targets.into_iter().next(),
        false => None,
    }
}

/// Validates whether a surgical diff call (`apply_patch` or `hash_edit`) operates strictly on a
/// single workspace file within `ZPOWERS_MICRO_EDIT_MAX_{HUNKS,LINES,BYTES}` without creating,
/// deleting, or moving files, returning its normalized workspace path if eligible.
fn extract_micro_surgical_edit_target(
    tool_name: &str,
    arguments: &Value,
    workspace_dir: Option<&std::path::Path>,
) -> Option<String> {
    match tool_name {
        TOOL_APPLY_PATCH => {
            if let Some(patch) = arguments.get("patch").and_then(Value::as_str) {
                return extract_raw_patch_micro_target(patch, workspace_dir);
            }
            if let Some(files) = arguments.get("files").and_then(Value::as_array) {
                if files.len() != 1 {
                    return None;
                }
                let entry = &files[0];
                let action = entry
                    .get("action")
                    .and_then(Value::as_str)
                    .unwrap_or("update");
                if !action.eq_ignore_ascii_case("update") {
                    return None;
                }
                if !patch_edits_within_micro_bounds(entry) {
                    return None;
                }
                let raw = entry
                    .get("path")
                    .or_else(|| entry.get("file_path"))
                    .and_then(Value::as_str)?;
                let norm = normalize_guard_path(raw, workspace_dir);
                return (!norm.is_empty()).then_some(norm);
            }
            if !patch_edits_within_micro_bounds(arguments) {
                return None;
            }
            let raw = arguments
                .get("path")
                .or_else(|| arguments.get("file_path"))
                .and_then(Value::as_str)?;
            let norm = normalize_guard_path(raw, workspace_dir);
            (!norm.is_empty()).then_some(norm)
        }
        TOOL_HASH_EDIT => {
            let raw = arguments
                .get("path")
                .or_else(|| arguments.get("file_path"))
                .and_then(Value::as_str)?;
            let norm = normalize_guard_path(raw, workspace_dir);
            if norm.is_empty() {
                return None;
            }
            let (hunks, total_lines, total_bytes) =
                if let Some(edits) = arguments.get("edits").and_then(Value::as_array) {
                    let mut lines = 0usize;
                    let mut bytes = 0usize;
                    for item in edits {
                        let rep = item.get("replacement").and_then(Value::as_str).unwrap_or("");
                        lines = lines.saturating_add(rep.lines().count().max(1));
                        bytes = bytes.saturating_add(rep.len());
                    }
                    (edits.len(), lines, bytes)
                } else {
                    let rep = arguments
                        .get("replacement")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    (1, rep.lines().count().max(1), rep.len())
                };
            (hunks > 0
                && hunks <= ZPOWERS_MICRO_EDIT_MAX_HUNKS
                && total_lines <= ZPOWERS_MICRO_EDIT_MAX_LINES
                && total_bytes <= ZPOWERS_MICRO_EDIT_MAX_BYTES)
                .then_some(norm)
        }
        _ => None,
    }
}

/// Pure zero-regex GLM / SLM dropped-prefix transcription drift detector:
/// catches cases where the assistant's own reasoning explicitly planned `cd <dir>` before
/// running a shell command, yet the emitted `shell_exec` arguments omitted `cd <dir>` and failed.
pub fn detect_transcription_prefix_drift(
    reasoning_text: &str,
    tool_name: &str,
    tool_args: &Value,
    is_error: bool,
) -> Option<String> {
    if !is_error || tool_name != TOOL_SHELL_EXEC || reasoning_text.trim().is_empty() {
        return None;
    }
    let cmd = tool_args
        .get("command")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if cmd.is_empty() || cmd.starts_with("cd ") || cmd.contains("&& cd ") || cmd.contains("; cd ") {
        return None;
    }
    // Scan reasoning for explicit `cd <dir>` token (ignoring bare `cd` or option flags `-`).
    let mut planned_dir: Option<String> = None;
    let mut rest = reasoning_text;
    while let Some(pos) = rest.find("cd ") {
        let before_ok = pos == 0
            || rest.as_bytes()[pos - 1].is_ascii_whitespace()
            || matches!(rest.as_bytes()[pos - 1], b'`' | b'"' | b'\'' | b'(' | b';');
        let after = rest[pos + 3..].trim_start();
        if before_ok {
            let candidate = after
                .split(|c: char| {
                    c.is_ascii_whitespace() || matches!(c, '`' | '"' | '\'' | ';' | '&' | ')' | ',')
                })
                .next()
                .unwrap_or("")
                .trim_matches(|c| matches!(c, '.' | '/'));
            if !candidate.is_empty()
                && !candidate.starts_with('-')
                && candidate.len() <= 96
                && candidate
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-' | b'.'))
            {
                let raw_tok = after
                    .split(|c: char| {
                        c.is_ascii_whitespace()
                            || matches!(c, '`' | '"' | '\'' | ';' | '&' | ')' | ',')
                    })
                    .next()
                    .unwrap_or("");
                planned_dir = Some(raw_tok.to_string());
                break;
            }
        }
        rest = &rest[pos + 3..];
    }
    let dir = planned_dir?;
    if cmd.contains(&dir) {
        return None;
    }
    Some(format!(
        "<orchestrator_hint type=\"transcription_prefix_drift\">\n\
         Your reasoning planned `cd {dir}`, but the failing `shell_exec` command `{}` omitted that working-directory prefix. Re-run from `{dir}` (e.g. `cd {dir} && ...`) or pass explicit paths.\n\
         </orchestrator_hint>",
        compact_preview(cmd, 80)
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use serde_json::json;
    use zenko_core::{PlanStep, PlanStepStatus};

    #[test]
    fn canonical_json_and_normalized_error_catch_reordered_loops_and_reset_after_escalation() {
        let mut guard = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        let a1 = json!({ "path": "src/main.rs", "start_line": 1 });
        let a2 = json!({ "start_line": 1, "path": "src/main.rs" });
        assert_eq!(hash_canonical_json(&a1), hash_canonical_json(&a2));

        assert_eq!(
            guard.record_tool_outcome("hash_edit", &a1, true, "Hash mismatch at pid 101 line 12", None),
            GuardVerdict::Continue
        );
        assert_eq!(
            guard.record_tool_outcome("hash_edit", &a2, true, "Hash mismatch at pid 202 line 13", None),
            GuardVerdict::Continue
        );
        let third = guard.record_tool_outcome(
            "hash_edit",
            &a1,
            true,
            "Hash mismatch at pid 303 line 14",
            None,
        );
        assert!(matches!(third, GuardVerdict::Pivot { .. }));
        assert_eq!(guard.pivot_count(), 1);

        // Second trip escalates cleanly
        for _ in 0..2 {
            assert_eq!(
                guard.record_tool_outcome("read_file", &json!({"path": "x.rs"}), false, "same content", None),
                GuardVerdict::Continue
            );
        }
        let spin_esc = guard.record_tool_outcome(
            "read_file",
            &json!({"path": "x.rs"}),
            false,
            "same content",
            None,
        );
        assert!(matches!(spin_esc, GuardVerdict::Escalate { .. }));

        // Reset after user approval restores a clean pivot budget
        guard.reset_after_escalation();
        assert_eq!(guard.pivot_count(), 0);
    }

    #[test]
    fn p90_turn_envelope_triggers_single_bounded_redirect_on_arg_varying_oscillation() {
        let mut guard = ExecutionGuard::new(
            ExecutionTier::Standard,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        guard.set_p90_envelope(4);
        // 2 good reads + 2 distinct failing shell calls (at budget=4 -> Continue)
        assert_eq!(
            guard.record_tool_outcome("read_file", &json!({"path": "a.rs"}), false, "ok", None),
            GuardVerdict::Continue
        );
        assert_eq!(
            guard.record_tool_outcome("read_file", &json!({"path": "b.rs"}), false, "ok", None),
            GuardVerdict::Continue
        );
        assert_eq!(
            guard.record_tool_outcome("shell_exec", &json!({"command": "cmd_1"}), true, "err 1", None),
            GuardVerdict::Continue
        );
        assert_eq!(
            guard.record_tool_outcome("shell_exec", &json!({"command": "cmd_2"}), true, "err 2", None),
            GuardVerdict::Continue
        );
        // 5th call breaches P90 envelope (5 > 4) with 3rd shell error -> fires single bounded redirect!
        let fifth = guard.record_tool_outcome(
            "shell_exec",
            &json!({"command": "cmd_3"}),
            true,
            "err 3",
            None,
        );
        assert!(
            matches!(fifth, GuardVerdict::Pivot { ref hint, .. } if hint.contains("p90_loop_guard")),
            "expected p90_loop_guard pivot, got {fifth:?}"
        );
        assert!(guard.p90_redirect_triggered());
    }

    #[test]
    fn sovereign_guard_allows_all_llm_tools_while_keeping_shell_classifier_and_wrapup_intact() {
        // LLM-sovereign guard NEVER keyword-blocks writes or interrupts exploration
        let mut guard = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        assert_eq!(
            guard.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "src/a.rs"})),
            PhaseGateDecision::Allow
        );
        assert_eq!(
            guard.check_pre_tool_phase_gate(true, "shell_exec", &json!({"command": "cargo test"})),
            PhaseGateDecision::Allow
        );

        // Read-only shell classifier (used by ExecPolicy in explicit Plan Mode) remains strict
        for unsafe_cmd in [
            "sed -i 's/a/b/g' src/app.rs",
            "echo x > src/app.rs",
            "echo x 2>/dev/null > src/app.rs",
            "ls 2>/dev/null_evil",
            "ls 2> err.log",
            "cat src/app.rs | tee copy.rs",
            "ls && rm -f src/app.rs",
            "ls \"$(touch pwned)\"",
            "find . -name '*.rs' -delete",
        ] {
            assert!(
                !is_read_only_shell_command(unsafe_cmd),
                "expected `{unsafe_cmd}` to be classified as non-read-only"
            );
        }
        for safe_cmd in [
            "git status",
            "rg -i \"foo > bar\" src/ | head -n 20",
            "ls -la && git diff --stat",
            "ls -la target/debug/zenko 2>/dev/null || ls target 2>/dev/null || echo \"no target dir\"",
            "cd crates && ls -la 2>&1 | head -n 5",
            "find src -name '*.rs'",
        ] {
            assert!(
                is_read_only_shell_command(safe_cmd),
                "expected `{safe_cmd}` to be classified as read-only"
            );
        }

        // Exploration never gets nagged mid-research; only near-end wrap-up notice fires
        for i in 0..10 {
            assert!(guard.check_iteration_pacing(true, i, 24, false, &[], false).is_none());
        }
        let wrap = guard.check_iteration_pacing(true, 19, 24, false, &[], false);
        assert!(matches!(wrap, Some((_, ref h)) if h.contains("4 tool iteration")));

        // Text doom-loop pivot counter increments cleanly so retries stay bounded
        assert_eq!(guard.pivot_count(), 0);
        guard.record_text_doom_pivot();
        assert_eq!(guard.pivot_count(), 1);

        // Advisory turns NEVER get nagged to call record_brainstorm
        let mut advisory = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Advisory,
            DeliberationDepth::Standard,
        );
        assert!(advisory.check_completion_gate(true).is_none());
    }

    #[test]
    fn verification_detector_allows_verbose_and_heredocs_while_rejecting_spoofs_and_chaining() {
        // Spoofs and exit-masking chains MUST be rejected
        assert!(!is_verification_command("cargo check --version"));
        assert!(!is_verification_command("cargo check -V"));
        assert!(!is_verification_command("pytest --help"));
        assert!(!is_verification_command("pytest -h"));
        assert!(!is_verification_command("cargo test || true"));
        assert!(!is_verification_command("cargo test ; echo ok"));
        assert!(!is_verification_command("cargo test | tail -n 10"));
        assert!(!is_verification_command(
            "rustc --crate-type lib - -o /tmp/a.rlib <<'EOF'\npub fn ok() {}\nEOF\necho masked"
        ));

        // Verbose `-v`, strict `&&` chains, and clean heredocs MUST be accepted
        assert!(is_verification_command("pytest -v"));
        assert!(is_verification_command("cargo test -v --workspace"));
        assert!(is_verification_command("go test -v ./..."));
        assert!(is_verification_command("cd webui && npm run build"));
        assert!(is_verification_command("cargo pretty check --workspace && cargo pretty test"));
        assert!(is_verification_command(
            "rustc --crate-type lib - -o /tmp/a.rlib <<'EOF'\n// help comment inside heredoc\npub fn ok() {}\nEOF"
        ));

        // Background shell_exec (`status: running`) must NOT mark verified until job_wait completes with exit_code=0!
        let mut guard = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Deliberate,
        );
        guard.record_tool_outcome("write_file", &json!({"path": "src/a.rs"}), false, "ok", None);
        guard.record_tool_outcome(
            "shell_exec",
            &json!({"command": "cargo pretty test --workspace", "run_in_background": true}),
            false,
            "Started background task",
            Some(&json!({"id": "task_123", "status": "running"})),
        );
        // Timed-out job_wait (`status: running, exit_code: null`) must NOT mark verified!
        guard.record_tool_outcome(
            "job_wait",
            &json!({"job_id": "task_123"}),
            false,
            "still running",
            Some(&json!({"job": {"id": "task_123", "status": "running", "exit_code": null, "command": "cargo pretty test --workspace"}})),
        );
        assert!(!guard.verification_ran, "running bg job must not pass verification");

        // Final completed job_wait with exit_code=0 DOES satisfy verification!
        guard.record_tool_outcome(
            "job_wait",
            &json!({"job_id": "task_123"}),
            false,
            "ok",
            Some(&json!({"job": {"id": "task_123", "status": "completed", "exit_code": 0, "command": "cargo pretty test --workspace"}})),
        );
        assert!(guard.check_completion_gate(true).is_none());
    }

    #[test]
    fn text_doom_loop_ignores_markdown_tables_and_code_blocks_while_catching_true_loops() {
        let valid_table = "\
            Summary of checks:\n\
            | Step 1 | cargo check | passed in 120ms |\n\
            | Step 2 | cargo test  | passed in 240ms |\n\
            | Step 3 | npm build   | passed in 310ms |\n\
            | Step 4 | live e2e    | passed in 450ms |\n\
            | Step 5 | clippy lint | passed in 180ms |\n\
            | Step 6 | trace check | passed in 90ms |\n\
            ```rust\n\
            assert_eq!(items[0], expected[0]);\n\
            assert_eq!(items[1], expected[1]);\n\
            assert_eq!(items[2], expected[2]);\n\
            assert_eq!(items[3], expected[3]);\n\
            assert_eq!(items[4], expected[4]);\n\
            assert_eq!(items[5], expected[5]);\n\
            ```";
        assert!(detect_text_doom_loop(valid_table).is_none());

        let loopy = "I should check the cargo build output again now.\n".repeat(6);
        assert!(detect_text_doom_loop(&loopy).is_some());
    }

    #[test]
    fn completion_gate_is_single_shot_advisory_and_progress_aware() {
        let mut guard = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        guard.record_tool_outcome("write_file", &json!({"path": "src/lib.rs"}), false, "ok", None);
        // Single non-blocking advisory reminder when unverified
        let first = guard.check_completion_gate(true).expect("single advisory check");
        assert!(first.contains("advisory_check"));
        // Second call respects LLM decision without nagging repeatedly
        assert!(guard.check_completion_gate(true).is_none());

        // Passing LSP check clears verification state cleanly
        let mut lsp_guard = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        lsp_guard.record_tool_outcome("write_file", &json!({"path": "src/lib.rs"}), false, "ok", None);
        lsp_guard.record_tool_outcome("lsp_tool", &json!({"action": "diagnostics"}), false, "0 errors", None);
        assert!(lsp_guard.check_completion_gate(true).is_none());

        // Progress-aware plan continuation emits 1 advisory note, unlocks on genuine forward progress
        let mut pguard = ExecutionGuard::new(
            ExecutionTier::Standard,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        pguard.update_active_plan(ExecutionPlan {
            id: "p1".into(),
            goal: "Ship feature".into(),
            steps: vec![
                PlanStep {
                    id: "s1".into(),
                    title: "Read files".into(),
                    status: PlanStepStatus::InProgress,
                    depends_on: vec![],
                    verification: None,
                },
                PlanStep {
                    id: "s2".into(),
                    title: "Write tests".into(),
                    status: PlanStepStatus::Pending,
                    depends_on: vec!["s1".into()],
                    verification: None,
                },
            ],
            rubric_warnings: vec![],
            updated_at: Utc::now(),
        });
        assert!(pguard.check_completion_gate(true).is_some());
        assert!(pguard.check_completion_gate(true).is_none(), "single-shot advisory when no progress");
        pguard.update_active_plan(ExecutionPlan {
            id: "p2".into(),
            goal: "Ship feature".into(),
            steps: vec![
                PlanStep {
                    id: "s1".into(),
                    title: "Read files".into(),
                    status: PlanStepStatus::Completed,
                    depends_on: vec![],
                    verification: None,
                },
                PlanStep {
                    id: "s2".into(),
                    title: "Write tests".into(),
                    status: PlanStepStatus::InProgress,
                    depends_on: vec!["s1".into()],
                    verification: None,
                },
            ],
            rubric_warnings: vec![],
            updated_at: Utc::now(),
        });
        assert!(pguard.check_completion_gate(true).is_some(), "progress unlocks next advisory note");
    }

    #[test]
    fn zpowers_guided_enforces_plan_first_fast_track_3_strike_debug_and_iron_law() {
        let ws = std::env::temp_dir().join("zenko_guard_zp_guided");
        let zp_state = ZPowersState::new("sess_g", ZPowersMode::Guided);
        let mut guard = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        guard.configure_zpowers(
            ZPowersMode::Guided,
            false,
            false,
            3,
            ws.clone(),
            "sess_g".into(),
            &zp_state,
        );

        // Read-only recon and own-session scratch writes are ALWAYS allowed
        assert_eq!(
            guard.check_pre_tool_phase_gate(true, "read_file", &json!({"path": "src/main.rs"})),
            PhaseGateDecision::Allow
        );
        assert_eq!(
            guard.check_pre_tool_phase_gate(
                true,
                "write_file",
                &json!({"path": ".zenko/sessions/sess_g/scratch/notes.md"})
            ),
            PhaseGateDecision::Allow
        );

        // Premature workspace mutation before any plan triggers plan-first redirect
        assert!(matches!(
            guard.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "src/lib.rs"})),
            PhaseGateDecision::Redirect { ref hint, .. } if hint.contains("zpowers_plan_first")
        ));

        // Recording a plan via `zpowers(action="write_plan")` unlocks mutations immediately
        guard.record_tool_outcome(
            TOOL_ZPOWERS,
            &json!({"action": "write_plan", "content": "- [ ] edit src/lib.rs"}),
            false,
            "Saved ZPowers plan",
            None,
        );
        assert_eq!(
            guard.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "src/lib.rs"})),
            PhaseGateDecision::Allow
        );

        // Mutating a file without verification triggers Iron Law completion gate
        guard.record_tool_outcome(
            "write_file",
            &json!({"path": "src/lib.rs"}),
            false,
            "ok",
            None,
        );
        let iron_law = guard
            .check_completion_gate(true)
            .expect("expected Iron Law verification gate");
        assert!(iron_law.contains("zpowers_iron_law"));

        // 3 consecutive failing tool calls trigger the ZPowers 3-strike systematic debugging breaker
        for i in 0..2 {
            assert_eq!(
                guard.record_tool_outcome(
                    "shell_exec",
                    &json!({"command": format!("cargo test case_{i}")}),
                    true,
                    &format!("failed case {i}"),
                    None,
                ),
                GuardVerdict::Continue
            );
        }
        let strike3 = guard.record_tool_outcome(
            "shell_exec",
            &json!({"command": "cargo test case_2"}),
            true,
            "failed case 2",
            None,
        );
        assert!(matches!(
            strike3,
            GuardVerdict::Pivot { ref hint, .. } if hint.contains("zpowers_debug_breaker")
        ));
        assert!(guard.zpowers_debug_triggered());

        // Fast-track bypass unlocks a fresh Guided guard immediately
        let mut ft_guard = ExecutionGuard::new(
            ExecutionTier::Standard,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        ft_guard.configure_zpowers(
            ZPowersMode::Guided,
            false,
            false,
            3,
            ws,
            "sess_ft".into(),
            &ZPowersState::new("sess_ft", ZPowersMode::Guided),
        );
        ft_guard.record_tool_outcome(
            TOOL_ZPOWERS,
            &json!({"action": "fast_track", "reason": "1-line typo fix"}),
            false,
            "fast-track recorded",
            None,
        );
        assert_eq!(
            ft_guard.check_pre_tool_phase_gate(true, "hash_edit", &json!({"path": "src/main.rs"})),
            PhaseGateDecision::Allow
        );
    }

    #[test]
    fn zpowers_strict_and_state_driven_workstream_reset_work_without_turn_hardcoding() {
        let ws = std::env::temp_dir().join("zenko_guard_zp_strict");
        let mut strict = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Deliberate,
        );
        strict.configure_zpowers(
            ZPowersMode::Strict,
            false,
            false,
            3,
            ws.clone(),
            "sess_s".into(),
            &ZPowersState::new("sess_s", ZPowersMode::Strict),
        );

        // Read-only recon always passes immediately with zero ceremony
        assert_eq!(
            strict.check_pre_tool_phase_gate(true, "read_file", &json!({"path": "src/a.rs"})),
            PhaseGateDecision::Allow
        );

        // Strict mode asks for spec first on deliberate tasks
        assert!(matches!(
            strict.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "src/a.rs"})),
            PhaseGateDecision::Redirect { ref hint, .. } if hint.contains("zpowers_spec_first")
        ));
        strict.record_tool_outcome(
            TOOL_ZPOWERS,
            &json!({"action": "write_spec", "content": "# Spec"}),
            false,
            "saved spec",
            None,
        );
        // After spec, asks for plan/todo
        assert!(matches!(
            strict.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "src/a.rs"})),
            PhaseGateDecision::Redirect { ref hint, .. } if hint.contains("zpowers_plan_first")
        ));
        strict.record_tool_outcome(
            TOOL_SESSION_TASK,
            &json!({"action": "create", "title": "Implement a.rs"}),
            false,
            "created task",
            None,
        );
        // After spec + plan, mutation is allowed
        assert_eq!(
            strict.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "src/a.rs"})),
            PhaseGateDecision::Allow
        );

        // State-driven reset: once a prior workstream finished (`Done` + 0 open tasks),
        // a new turn starts fresh and requires a new plan/todo or fast_track (no stale leak!)
        let mut finished_state = ZPowersState::new("sess_next", ZPowersMode::Guided);
        finished_state.plan_recorded = true;
        finished_state.fast_track_reason = Some("previous typo".into());
        finished_state.phase = ZPowersPhase::Done;
        finished_state.mutated_files = vec!["src/old.rs".into()];

        let mut next_turn = ExecutionGuard::new(
            ExecutionTier::Standard,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        next_turn.configure_zpowers(
            ZPowersMode::Guided,
            false,
            false,
            3,
            ws.clone(),
            "sess_next".into(),
            &finished_state,
        );
        assert!(matches!(
            next_turn.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "src/new.rs"})),
            PhaseGateDecision::Redirect { ref hint, .. } if hint.contains("zpowers_plan_first")
        ));

        // Completing all todos (even without workspace_dir mutations, e.g. hub:-only work) must ALSO
        // reset `plan_recorded` so a fresh task on the next turn plans first.
        let mut hub_only_state = ZPowersState::new("sess_hub_next", ZPowersMode::Guided);
        hub_only_state.plan_recorded = true;
        let mut hub_next_turn = ExecutionGuard::new(
            ExecutionTier::Standard,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        hub_next_turn.configure_zpowers(
            ZPowersMode::Guided,
            false,
            true,
            3,
            ws.clone(),
            "sess_hub_next".into(),
            &hub_only_state,
        );
        assert!(matches!(
            hub_next_turn.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "hub:app/main.js"})),
            PhaseGateDecision::Redirect { ref hint, .. } if hint.contains("zpowers_plan_first")
        ));

        // Conversely, if open todos still remain (`has_open_tasks == true`), execution carries over!
        let mut resume_turn = ExecutionGuard::new(
            ExecutionTier::Standard,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        resume_turn.configure_zpowers(
            ZPowersMode::Guided,
            true,
            false,
            3,
            ws,
            "sess_next".into(),
            &finished_state,
        );
        assert_eq!(
            resume_turn.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "src/new.rs"})),
            PhaseGateDecision::Allow
        );

        // Batched `session_task(action="create")` calls inside `batch_tools` MUST satisfy
        // the ZPowers plan-first gate immediately (regression from session 01M8EVBZ05N3E006N5SSBADVT6).
        let mut batched = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        batched.configure_zpowers(
            ZPowersMode::Guided,
            false,
            false,
            3,
            std::env::temp_dir(),
            "sess_batch".into(),
            &ZPowersState::new("sess_batch", ZPowersMode::Guided),
        );
        batched.record_tool_outcome(
            TOOL_BATCH_TOOLS,
            &json!({
                "calls": [
                    { "tool": "session_task", "args": { "action": "create", "title": "Task 1" } },
                    { "tool": "session_task", "args": { "action": "create", "title": "Task 2" } }
                ]
            }),
            false,
            "Batch completed (2/2 ok)",
            Some(&json!({
                "steps": [
                    { "status": "ok" },
                    { "status": "ok" }
                ]
            })),
        );
        assert_eq!(
            batched.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "index.html"})),
            PhaseGateDecision::Allow
        );

        // Native `session_task(action="batch")` unlocks plan-first gate & drift guard catches stale todos
        let mut drift_guard = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        drift_guard.configure_zpowers(
            ZPowersMode::Guided,
            false,
            false,
            3,
            std::env::temp_dir(),
            "sess_drift".into(),
            &ZPowersState::new("sess_drift", ZPowersMode::Guided),
        );
        drift_guard.record_tool_outcome(
            TOOL_SESSION_TASK,
            &json!({ "action": "batch", "tasks": [{ "title": "Edit main.js" }] }),
            false,
            "Batch synced tasks (1 created, 0 updated).",
            None,
        );
        assert_eq!(
            drift_guard.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "main.js"})),
            PhaseGateDecision::Allow
        );
        let open_tasks = vec![zenko_core::SessionTask {
            id: "task_1".into(),
            session_id: "sess_drift".into(),
            branch_event_id: None,
            title: "Edit main.js".into(),
            description: String::new(),
            active_label: None,
            status: zenko_core::SessionTaskStatus::Pending,
            depends_on: Vec::new(),
            owner_agent: None,
            verification_cmd: None,
            verification_evidence: None,
            notes: None,
            priority: 0,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }];
        assert!(drift_guard.check_todo_drift(true, false, &open_tasks).is_none());
        let (detail, nudge) = drift_guard
            .check_todo_drift(true, false, &open_tasks)
            .expect("must nudge after 2 mutating waves with stale todos");
        assert!(detail.contains("editing wave"));
        assert!(nudge.contains("task_1"));
        assert!(nudge.contains("action=\"batch\""));
        assert!(drift_guard.check_todo_drift(false, true, &open_tasks).is_none());
    }

    #[test]
    fn recognizes_node_just_deno_dotnet_verification_and_same_wave_plan_gate() {
        assert!(is_verification_command("node --test md2html.test.js"));
        assert!(is_verification_command("node --check calc.js"));
        assert!(is_verification_command("just verify"));
        assert!(is_verification_command("just test"));
        assert!(is_verification_command("deno test"));
        assert!(is_verification_command("dotnet test"));
        assert!(!is_verification_command("node --test --help"));
        assert!(!is_verification_command("node --test md2html.test.js || true"));

        assert!(call_satisfies_plan_gate(
            TOOL_SESSION_TASK,
            &json!({ "action": "batch", "tasks": [{ "title": "A" }] })
        ));
        assert!(call_satisfies_plan_gate(
            TOOL_INVOKE_TOOL,
            &json!({ "tool": TOOL_ZPOWERS, "args": { "action": "fast_track", "reason": "tiny fix" } })
        ));
        assert!(!call_satisfies_plan_gate(
            TOOL_SESSION_TASK,
            &json!({ "action": "list" })
        ));
        assert!(!call_satisfies_plan_gate(
            "write_file",
            &json!({ "path": "a.js", "content": "1" })
        ));

        let mut wave_guard = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        wave_guard.configure_zpowers(
            ZPowersMode::Guided,
            false,
            false,
            3,
            std::env::temp_dir(),
            "sess_wave".into(),
            &ZPowersState::new("sess_wave", ZPowersMode::Guided),
        );
        // Before stage-1 succeeds, sibling write_file is gated.
        assert!(matches!(
            wave_guard.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "calc.js"})),
            PhaseGateDecision::Redirect { .. }
        ));
        // If stage-1 errors, sibling write_file remains gated.
        wave_guard.apply_same_wave_planning_outcome(
            TOOL_SESSION_TASK,
            &json!({ "action": "batch", "tasks": [] }),
            true,
        );
        assert!(matches!(
            wave_guard.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "calc.js"})),
            PhaseGateDecision::Redirect { .. }
        ));
        // Once stage-1 succeeds, sibling write_file in the same wave proceeds cleanly.
        wave_guard.apply_same_wave_planning_outcome(
            TOOL_SESSION_TASK,
            &json!({ "action": "batch", "tasks": [{ "title": "Write calc.js" }] }),
            false,
        );
        assert_eq!(
            wave_guard.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "calc.js"})),
            PhaseGateDecision::Allow
        );
    }

    #[test]
    fn recognizes_read_only_env_probes_and_git_dash_c_queries() {
        assert!(is_read_only_shell_command(
            "echo 'node:'; node -v 2>/dev/null; npm -v 2>/dev/null; python3 --version; cargo --version; git --version"
        ));
        assert!(is_read_only_shell_command("git -C /tmp/other-repo status --short && git -C /tmp/other-repo remote -v"));
        assert!(is_read_only_shell_command("command -v bun; hostname; pwd"));
        assert!(is_read_only_shell_command(
            "cd /tmp/site && grep -nE \"section|id=\" index.html | sed 's/^[[:space:]]*//' | cut -c1-160 | sort | uniq | tr 'A-Z' 'a-z' | head -80"
        ));
        assert!(!is_read_only_shell_command("sed -i 's/a/b/g' index.html"));
        assert!(!is_read_only_shell_command("sed -i.bak 's/a/b/g' index.html"));
        assert!(!is_read_only_shell_command("sed --in-place 's/a/b/g' index.html"));
        assert!(!is_read_only_shell_command("git -C /tmp/other-repo push origin main"));
        assert!(!is_read_only_shell_command("echo hi > out.txt"));
        assert!(!is_read_only_shell_command("node -e 'require(\"fs\").writeFileSync(\"x\",\"y\")'"));
    }

    #[test]
    fn todo_drift_catches_prolonged_recon_stalls_task_aware_pacing_and_shell_mutations() {
        let open_tasks = vec![zenko_core::SessionTask {
            id: "task_recon".into(),
            session_id: "sess_recon".into(),
            branch_event_id: None,
            title: "Upgrade index.html and styles.css".into(),
            description: String::new(),
            active_label: None,
            status: zenko_core::SessionTaskStatus::InProgress,
            depends_on: Vec::new(),
            owner_agent: None,
            verification_cmd: None,
            verification_evidence: None,
            notes: None,
            priority: 0,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        }];

        // 1. Prolonged non-mutating recon with open todos triggers stale-iteration drift with replace_existing hint
        let mut guard = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        for _ in 0..(TODO_DRIFT_STALE_ITERS - 1) {
            assert!(guard.check_todo_drift(false, false, &open_tasks).is_none());
        }
        let (detail, hint) = guard
            .check_todo_drift(false, false, &open_tasks)
            .expect("stale recon iterations with open todos must trigger todo_sync nudge");
        assert!(detail.contains("stale across"), "detail={detail}");
        assert!(hint.contains("task_recon"), "hint={hint}");
        assert!(hint.contains("replace_existing=true"), "hint={hint}");

        // 2. Task-aware iteration pacing embeds live open Task DAG before budget exhaustion
        let (p_detail, p_hint) = guard
            .check_iteration_pacing(true, 19, 24, false, &open_tasks, false)
            .expect("pacing must fire at 4 remaining");
        assert!(p_detail.contains("1/1 todo(s) open"), "detail={p_detail}");
        assert!(p_hint.contains("task_recon"), "hint={p_hint}");
        assert!(p_hint.contains("session_task(action=\"batch\""), "hint={p_hint}");

        // 2b. When todo_sync already surfaced the DAG on the same wave, pacing skips duplicating it
        let mut dedup_guard = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        let (d_detail, d_hint) = dedup_guard
            .check_iteration_pacing(true, 19, 24, false, &open_tasks, true)
            .expect("pacing still reports low budget");
        assert!(d_detail.contains("1/1 todo(s) open"), "detail={d_detail}");
        assert!(!d_hint.contains("<active_task_dag>"), "must not duplicate DAG on same wave: {d_hint}");

        // 3. Mutating shell_exec (`cat >> styles.css`, `sed -i`) classifies as Mutation and NEVER fakes verification,
        //    while read-only browser probes with `$(command -v ...)` stay `Other` (never blocked by Plan-First Gate!).
        assert_eq!(
            classify_tool_category(
                TOOL_SHELL_EXEC,
                &json!({"command": "for b in chromium node; do printf '%s %s\\n' \"$b\" \"$(command -v $b || echo '-')\"; done"})
            ),
            ToolCategory::Other
        );
        assert_eq!(
            classify_tool_category(
                TOOL_SHELL_EXEC,
                &json!({"command": "cd site && cat >> assets/css/styles.css << 'EOF'\n.a{}\nEOF"})
            ),
            ToolCategory::Mutation
        );
        assert_eq!(
            classify_tool_category(
                TOOL_SHELL_EXEC,
                &json!({"command": "sed -i 's/foo/bar/g' index.html"})
            ),
            ToolCategory::Mutation
        );
        assert_eq!(
            classify_tool_category(
                TOOL_SHELL_EXEC,
                &json!({"command": "grep foo index.html | sed 's/ //g' | cut -c1-40"})
            ),
            ToolCategory::ReadOnly
        );

        // 4. Single edit carrying both `arguments.path` and `metadata.edited_files` must count ONCE (no 2x thrash false positive!)
        let mut edit_guard = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        for i in 0..3 {
            let v = edit_guard.record_tool_outcome(
                "apply_patch",
                &json!({"path": "hub:scripts/audit.mjs", "patch_idx": i}),
                false,
                "patched",
                Some(&json!({"edited_files": ["hub:scripts/audit.mjs"]})),
            );
            assert_eq!(v, GuardVerdict::Continue, "3 edits must not falsely trigger edit oscillation");
        }

        let mut verify_guard = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        verify_guard.record_tool_outcome(
            "write_file",
            &json!({"path": "index.html"}),
            false,
            "ok",
            None,
        );
        verify_guard.record_tool_outcome(
            TOOL_SHELL_EXEC,
            &json!({"command": "cat >> styles.css << 'EOF'\nbody{}\nEOF"}),
            false,
            "",
            None,
        );
        assert!(
            !verify_guard.verification_state().0,
            "file-mutating shell append must never falsely satisfy verification"
        );
    }

    #[test]
    fn zpowers_plan_gate_exempts_research_vault_and_knowledge_persistence() {
        let ws = std::env::temp_dir().join("zenko_guard_rv_exempt");
        let zp_state = ZPowersState::new("sess_research", ZPowersMode::Guided);
        let mut guard = ExecutionGuard::new(
            ExecutionTier::Standard,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        guard.configure_zpowers(
            ZPowersMode::Guided,
            false,
            false,
            3,
            ws,
            "sess_research".into(),
            &zp_state,
        );

        // Saving a Research Vault dossier or memory note is NOT a workspace code edit.
        assert_eq!(
            guard.check_pre_tool_phase_gate(
                true,
                zenko_core::TOOL_RESEARCH_VAULT,
                &json!({"action": "upsert", "slug": "oss-ai-agents", "title": "OSS AI Agents"}),
            ),
            PhaseGateDecision::Allow
        );
        assert_eq!(
            guard.check_pre_tool_phase_gate(
                true,
                TOOL_INVOKE_TOOL,
                &json!({"tool": zenko_core::TOOL_RESEARCH_VAULT, "args": {"action": "upsert"}}),
            ),
            PhaseGateDecision::Allow
        );
        assert_eq!(
            guard.check_pre_tool_phase_gate(
                true,
                zenko_core::TOOL_MEMORY,
                &json!({"action": "write", "title": "note"}),
            ),
            PhaseGateDecision::Allow
        );

        // Actual source-code file edits MUST still be gated!
        assert!(matches!(
            guard.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "src/app.rs"})),
            PhaseGateDecision::Redirect { ref hint, .. } if hint.contains("zpowers_plan_first")
        ));
    }

    #[test]
    fn read_only_git_tool_aliases_and_shell_tag_describe_bypass_plan_gate_and_checkpoints() {
        let ws = std::env::temp_dir().join("zenko_guard_git_ro");
        let zp_state = ZPowersState::new("sess_git_ro", ZPowersMode::Guided);
        let mut guard = ExecutionGuard::new(
            ExecutionTier::Standard,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        guard.configure_zpowers(
            ZPowersMode::Guided,
            false,
            false,
            3,
            ws,
            "sess_git_ro".into(),
            &zp_state,
        );

        // `git_tool` with `command` alias or read-only `tag` action MUST classify ReadOnly and pass!
        assert_eq!(
            classify_tool_category(TOOL_GIT, &json!({"command": "status", "repo": "."})),
            ToolCategory::ReadOnly
        );
        assert_eq!(
            classify_tool_category(TOOL_GIT, &json!({"command": "tag", "repo": "."})),
            ToolCategory::ReadOnly
        );
        assert_eq!(
            guard.check_pre_tool_phase_gate(
                true,
                TOOL_BATCH_TOOLS,
                &json!({
                    "calls": [
                        {"tool": TOOL_GIT, "args": {"command": "status"}},
                        {"tool": TOOL_GIT, "args": {"command": "tag"}},
                        {"tool": TOOL_GIT, "args": {"command": "log", "limit": 5}},
                        {"tool": "read_file", "args": {"path": "CHANGELOG.md"}}
                    ]
                })
            ),
            PhaseGateDecision::Allow
        );

        // Read-only `git tag` / `git describe` shell pipelines must NOT trigger pre-mutation checkpoints.
        assert!(is_read_only_shell_command(
            "git status --short --branch 2>/dev/null | head -20; echo \"---TAGS---\"; git tag --sort=-version:refname | head -5; echo \"---LOG---\"; git log --oneline -5"
        ));
        assert!(is_read_only_shell_command(
            "git remote -v; git rev-parse --short HEAD; git describe --tags --always; date -u +%F; rg -n foo README.md | head -30"
        ));
        assert!(is_read_only_shell_command("git tag -l 'v0.1.*'"));
        assert!(is_read_only_shell_command("git -C /tmp/repo tag"));

        // Mutating `git tag` creation/deletion MUST remain non-read-only!
        assert!(!is_read_only_shell_command("git tag v0.2.0"));
        assert!(!is_read_only_shell_command("git tag -a v0.2.0 -m release"));
        assert!(!is_read_only_shell_command("git tag -d v0.2.0"));
        assert!(!is_read_only_shell_command("git tag -l -d v0.2.0"));
    }

    #[test]
    fn classifier_covers_zbrowser_zpowers_and_aliased_batch_calls() {
        assert_eq!(
            classify_tool_category(TOOL_ZBROWSER, &json!({"action": "eval_js", "script": "1+1"})),
            ToolCategory::Mutation
        );
        assert_eq!(
            classify_tool_category(TOOL_ZBROWSER, &json!({"action": "extract"})),
            ToolCategory::ReadOnly
        );
        assert_eq!(
            classify_tool_category(TOOL_ZPOWERS, &json!({"action": "write_plan"})),
            ToolCategory::Planning
        );
        assert_eq!(
            classify_tool_category(TOOL_ZPOWERS, &json!({"action": "promote"})),
            ToolCategory::Mutation
        );
        assert_eq!(
            classify_tool_category(
                TOOL_BATCH_TOOLS,
                &json!({"calls": [{"tool": "write", "args": {"path": "src/x.rs", "content": "hi"}}]})
            ),
            ToolCategory::Mutation
        );
    }

    #[test]
    fn zpowers_grounded_micro_surgical_auto_fast_track_and_boundaries() {
        let ws = std::env::temp_dir().join("zenko_guard_micro_ft");
        let zp_state = ZPowersState::new("sess_mft", ZPowersMode::Guided);
        let mut guard = ExecutionGuard::new(
            ExecutionTier::Standard,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        guard.configure_zpowers(
            ZPowersMode::Guided,
            false,
            false,
            3,
            ws.clone(),
            "sess_mft".into(),
            &zp_state,
        );

        let small_patch = json!({
            "path": "ledger.py",
            "old_text": "if bal > cents:",
            "new_text": "if bal >= cents:"
        });

        // 1. Un-read file MUST still trigger plan-first redirect
        assert!(matches!(
            guard.check_pre_tool_phase_gate(true, TOOL_APPLY_PATCH, &small_patch),
            PhaseGateDecision::Redirect { ref hint, .. } if hint.contains("zpowers_plan_first")
        ));

        // 2. Reading via `batch_tools([read_file])` grounds `ledger.py` & `test_ledger.py`
        guard.record_tool_outcome(
            TOOL_BATCH_TOOLS,
            &json!({
                "calls": [
                    {"tool": TOOL_READ_FILE, "args": {"path": "./ledger.py"}},
                    {"tool": TOOL_READ_FILE, "args": {"path": "test_ledger.py"}}
                ]
            }),
            false,
            "ok",
            None,
        );

        // 3. Blind whole-file `write_file` MUST STILL redirect even after reading
        assert!(matches!(
            guard.check_pre_tool_phase_gate(true, "write_file", &json!({"path": "ledger.py", "content": "x"})),
            PhaseGateDecision::Redirect { ref hint, .. } if hint.contains("zpowers_plan_first")
        ));

        // 4. Oversized (>16 lines) patch MUST STILL redirect
        let big_new = (0..20).map(|i| format!("line_{i} = {i}")).collect::<Vec<_>>().join("\n");
        assert!(matches!(
            guard.check_pre_tool_phase_gate(
                true,
                TOOL_APPLY_PATCH,
                &json!({"path": "ledger.py", "old_text": "x", "new_text": big_new})
            ),
            PhaseGateDecision::Redirect { ref hint, .. } if hint.contains("zpowers_plan_first")
        ));

        // 5. Multi-file patch MUST STILL redirect
        assert!(matches!(
            guard.check_pre_tool_phase_gate(
                true,
                TOOL_APPLY_PATCH,
                &json!({
                    "files": [
                        {"path": "ledger.py", "old_text": "a", "new_text": "b"},
                        {"path": "test_ledger.py", "old_text": "c", "new_text": "d"}
                    ]
                })
            ),
            PhaseGateDecision::Redirect { ref hint, .. } if hint.contains("zpowers_plan_first")
        ));

        // 6. Grounded 1-file micro-surgical `apply_patch` AND `hash_edit` pass directly!
        assert_eq!(
            guard.check_pre_tool_phase_gate(true, TOOL_APPLY_PATCH, &small_patch),
            PhaseGateDecision::Allow
        );
        assert_eq!(
            guard.check_pre_tool_phase_gate(
                true,
                TOOL_HASH_EDIT,
                &json!({"path": "ledger.py", "op": "replace", "start_line": 29, "start_hash": "abc", "replacement": "    if bal >= cents:"})
            ),
            PhaseGateDecision::Allow
        );
        assert_eq!(
            guard.check_pre_tool_phase_gate(
                true,
                TOOL_APPLY_PATCH,
                &json!({"patch": "--- a/ledger.py\n+++ b/ledger.py\n@@ -29,1 +29,1 @@\n-if bal > cents:\n+if bal >= cents:\n"})
            ),
            PhaseGateDecision::Allow
        );

        // 7. Record the edit -> Iron Law STILL enforces verification AND editing a 2nd file redirects!
        guard.record_tool_outcome(TOOL_APPLY_PATCH, &small_patch, false, "ok", None);
        assert!(
            guard
                .check_completion_gate(true)
                .is_some_and(|h| h.contains("zpowers_iron_law")),
            "Iron Law verification must remain 100% enforced after micro-surgical fast-track"
        );
        assert!(matches!(
            guard.check_pre_tool_phase_gate(
                true,
                TOOL_APPLY_PATCH,
                &json!({"path": "test_ledger.py", "old_text": "1", "new_text": "2"})
            ),
            PhaseGateDecision::Redirect { ref hint, .. } if hint.contains("zpowers_plan_first")
        ));

        // 8. `ZPowersMode::Strict` and `DeliberationDepth::Deliberate` NEVER auto-fast-track!
        let mut delib = ExecutionGuard::new(
            ExecutionTier::Orchestrated,
            IntentKind::Implement,
            DeliberationDepth::Deliberate,
        );
        delib.configure_zpowers(
            ZPowersMode::Guided,
            false,
            false,
            3,
            ws.clone(),
            "sess_delib".into(),
            &zp_state,
        );
        delib.record_tool_outcome(TOOL_READ_FILE, &json!({"path": "ledger.py"}), false, "ok", None);
        assert!(matches!(
            delib.check_pre_tool_phase_gate(true, TOOL_APPLY_PATCH, &small_patch),
            PhaseGateDecision::Redirect { ref hint, .. } if hint.contains("zpowers_plan_first")
        ));

        let mut strict = ExecutionGuard::new(
            ExecutionTier::Standard,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        strict.configure_zpowers(
            ZPowersMode::Strict,
            false,
            false,
            3,
            ws,
            "sess_strict".into(),
            &ZPowersState::new("sess_strict", ZPowersMode::Strict),
        );
        strict.record_tool_outcome(TOOL_READ_FILE, &json!({"path": "ledger.py"}), false, "ok", None);
        assert!(matches!(
            strict.check_pre_tool_phase_gate(true, TOOL_APPLY_PATCH, &small_patch),
            PhaseGateDecision::Redirect { ref hint, .. } if hint.contains("zpowers_plan_first")
        ));
    }

    #[test]
    fn k_cycle_loop_detector_catches_alternating_ab_ab_cycles() {
        let mut guard = ExecutionGuard::new(
            ExecutionTier::Standard,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        let a = json!({"path": "src/auth.rs"});
        let b = json!({"command": "cargo test"});
        assert!(matches!(
            guard.record_tool_outcome(TOOL_READ_FILE, &a, false, "fn verify() {}", None),
            GuardVerdict::Continue
        ));
        assert!(matches!(
            guard.record_tool_outcome(TOOL_SHELL_EXEC, &b, true, "test failed: line 12", None),
            GuardVerdict::Continue
        ));
        assert!(matches!(
            guard.record_tool_outcome(TOOL_READ_FILE, &a, false, "fn verify() {}", None),
            GuardVerdict::Continue
        ));
        let v = guard.record_tool_outcome(TOOL_SHELL_EXEC, &b, true, "test failed: line 12", None);
        assert!(
            matches!(v, GuardVerdict::Pivot { ref hint, .. } if hint.contains("k_cycle_loop")),
            "expected k_cycle_loop pivot, got {v:?}"
        );
    }

    #[test]
    fn midstream_marathon_thinking_detects_repetition_and_hard_cap() {
        let mut repetitive = String::new();
        for _ in 0..80 {
            repetitive.push_str(
                "Wait let me double check the same configuration file again before deciding.\n",
            );
        }
        assert!(detect_midstream_marathon_thinking(&repetitive).is_some());

        let mut diverse = String::new();
        for i in 0..90 {
            diverse.push_str(&format!(
                "Step {i}: inspect distinct module_{i}.rs symbol fn_alpha_{i} line {}.\n",
                i * 17
            ));
        }
        assert!(detect_midstream_marathon_thinking(&diverse).is_none());
    }

    #[test]
    fn transcription_prefix_drift_detects_dropped_cd_prefix_on_failed_shell() {
        let reasoning = "First I need to run `cd webui && npm run build` to verify TypeScript.";
        let failed_args = json!({ "command": "npm run build" });
        let hint = detect_transcription_prefix_drift(reasoning, TOOL_SHELL_EXEC, &failed_args, true)
            .expect("must detect dropped cd webui prefix");
        assert!(hint.contains("cd webui"));

        // Non-error calls or commands that already kept `cd webui` must not fire.
        assert!(
            detect_transcription_prefix_drift(reasoning, TOOL_SHELL_EXEC, &failed_args, false)
                .is_none()
        );
        assert!(
            detect_transcription_prefix_drift(
                reasoning,
                TOOL_SHELL_EXEC,
                &json!({ "command": "cd webui && npm run build" }),
                true
            )
            .is_none()
        );
    }

    #[test]
    fn heredoc_python_verification_with_gt_operator_passes_iron_law_gate() {
        let mut guard = ExecutionGuard::new(
            ExecutionTier::Standard,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        guard.configure_zpowers(
            ZPowersMode::Guided,
            false,
            false,
            3,
            std::env::temp_dir().join("zenko_guard_heredoc"),
            "sess_hd".into(),
            &ZPowersState::new("sess_hd", ZPowersMode::Guided),
        );
        // Simulate mutating a script file
        guard.record_tool_outcome(
            TOOL_APPLY_PATCH,
            &json!({"path": "scripts/make_asset.py"}),
            false,
            "created scripts/make_asset.py",
            None,
        );
        assert!(!guard.verification_ran());

        // Quoted heredoc verification script containing Python `>` comparisons MUST NOT be treated as a write redirect!
        let verify_cmd = "set -e\npython3 - <<'PY'\nassert len(range(2000)) > 1000\nprint('ok')\nPY";
        assert!(!is_shell_mutation_command(verify_cmd));
        assert_eq!(
            guard.record_tool_outcome(
                TOOL_SHELL_EXEC,
                &json!({"command": verify_cmd}),
                false,
                "exit_code: 0\nok",
                Some(&json!({"status": "completed", "exit_code": 0})),
            ),
            GuardVerdict::Continue
        );
        assert!(guard.verification_ran());
        assert!(guard.check_completion_gate(true).is_none());

        // Real redirection on the heredoc header line MUST STILL be detected as a mutation!
        assert!(is_shell_mutation_command("cat <<'EOF' > out.txt\nhello\nEOF"));
        // Unquoted heredoc command substitution MUST STILL flag `has_subst`.
        assert!(scan_shell_syntax("cat <<EOF\n$(id)\nEOF").1);
        // Quoted heredoc does NOT expand `$(...)`.
        assert!(!scan_shell_syntax("cat <<'EOF'\n$(id)\nEOF").1);
    }

    #[test]
    fn p90_guard_resets_same_tool_error_count_after_sustained_recovery_and_partial_batch() {
        let mut guard = ExecutionGuard::new(
            ExecutionTier::Standard,
            IntentKind::Implement,
            DeliberationDepth::Standard,
        );
        guard.set_p90_envelope(4);

        // Two early shell probes fail
        assert_eq!(
            guard.record_tool_outcome(TOOL_SHELL_EXEC, &json!({"command": "probe_1"}), true, "err", None),
            GuardVerdict::Continue
        );
        assert_eq!(
            guard.record_tool_outcome(TOOL_SHELL_EXEC, &json!({"command": "probe_2"}), true, "err", None),
            GuardVerdict::Continue
        );
        // Partial batch with succeeded=1 must NOT trip consecutive error streak
        assert_eq!(
            guard.record_tool_outcome(
                TOOL_BATCH_TOOLS,
                &json!({"calls": []}),
                true,
                "Batch completed (1/2 ok, 1 error(s))",
                Some(&json!({"succeeded": 1, "failed": 1})),
            ),
            GuardVerdict::Continue
        );
        // Two consecutive shell passes demonstrate full recovery
        assert_eq!(
            guard.record_tool_outcome(TOOL_SHELL_EXEC, &json!({"command": "build_1"}), false, "ok", None),
            GuardVerdict::Continue
        );
        assert_eq!(
            guard.record_tool_outcome(TOOL_SHELL_EXEC, &json!({"command": "verify_1"}), false, "ok", None),
            GuardVerdict::Continue
        );
        // A single unrelated failure after recovery (6 > 4 calls, 3/6? actually total_errors=2+1=3/6 -> density 0.50 -> wait, add one more ok read so density < 0.45)
        assert_eq!(
            guard.record_tool_outcome(TOOL_READ_FILE, &json!({"path": "a.rs"}), false, "ok", None),
            GuardVerdict::Continue
        );
        assert_eq!(
            guard.record_tool_outcome(TOOL_READ_FILE, &json!({"path": "b.rs"}), false, "ok", None),
            GuardVerdict::Continue
        );
        // Now total=8, errors=2+1=3 (37.5% < 45%) and recent unrecovered shell errors = 1 (not 3!)
        assert_eq!(
            guard.record_tool_outcome(TOOL_SHELL_EXEC, &json!({"command": "optional_post_hook"}), true, "missing", None),
            GuardVerdict::Continue,
            "recovered shell history must not falsely trigger 3 recent shell failures"
        );
    }
}
