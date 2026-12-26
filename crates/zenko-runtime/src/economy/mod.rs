//! Native Rust Token Economy Engine (inspired by Microsoft TokenEconomizer).
//! Coordinates cross-session repository Micro-Skills, experience-driven soft Tool Pruning
//! (demoting unused non-core tools to deferred while preserving 100% reachability via `invoke_tool`),
//! empirical `1.25 x P90` turn-envelope loop baselines, and the honest Net ROI Ledger.

pub mod evolve;
pub mod micro_skills;

pub use evolve::{
    compute_micro_skill_confidence, run_instinct_evolution, should_retire_by_decay,
};

use micro_skills::{
    ShellTraceEntry, ToolTraceEntry, detect_contradicted_micro_skills,
    detect_contradicted_tool_micro_skills, detect_hit_micro_skills, detect_hit_tool_micro_skills,
    micro_skill_signature, mine_turn_shell_micro_skills, mine_turn_tool_micro_skills,
};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use zenko_core::{
    CodeMinimalismMode, ECONOMY_PROTECTED_CORE_TOOLS, ECONOMY_SHELL_OUTPUT_PREVIEW_CHARS,
    EconomyConfig, EconomyLedgerKind, MicroSkillStatus, RepoMicroSkill, Result, TOOL_BATCH_TOOLS,
    TOOL_CODE_MINIMALISM, TOOL_INVOKE_TOOL, TOOL_SHELL_EXEC, TokenEconomyReport, ToolOutput,
    find_minimalism_mode,
};
use zenko_memory::SqliteStore;

/// Lightweight per-turn trace accumulator (bounded RAM, zero extra network/LLM calls).
#[derive(Debug, Default)]
pub struct TurnEconomyTrace {
    pub repo_scope: String,
    pub used_tools: BTreeSet<String>,
    pub shell_traces: Vec<ShellTraceEntry>,
    pub tool_traces: Vec<ToolTraceEntry>,
    pub injected_skills: Vec<RepoMicroSkill>,
    pub pruned_tokens_saved_per_iter: usize,
    pub iters_executed: usize,
    pub read_less_tokens_saved: usize,
    pub read_less_by_cmd: BTreeMap<String, usize>,
    pub output_dedup_hits: usize,
    pub output_dedup_tokens_saved: usize,
    pub output_dedup_by_cmd: Vec<(String, usize)>,
    pub prefix_chunk_ref_hits: usize,
    pub prefix_chunk_ref_tokens_saved: usize,
    pub shunt_hits: usize,
    pub shunt_tokens_saved: usize,
    pub shunt_by_source: Vec<(String, usize)>,
    pub raw_bypasses: Vec<String>,
    pub ccr_recoveries: usize,
    pub loop_guard_interventions: usize,
    pub lines_added: u64,
    pub lines_deleted: u64,
    pub new_files_created: usize,
    pub bloat_hints_issued: usize,
    pub bloat_hint_emitted: bool,
}

impl TurnEconomyTrace {
    pub fn new(repo_scope: String) -> Self {
        Self {
            repo_scope,
            ..Self::default()
        }
    }

    pub fn record_tool_use(&mut self, tool_name: &str) {
        self.used_tools.insert(tool_name.to_string());
    }

    pub fn record_shell_outcome(&mut self, command: &str, is_error: bool, output: &str) {
        if self.shell_traces.len() >= 48 {
            return;
        }
        let preview: String = output.chars().take(ECONOMY_SHELL_OUTPUT_PREVIEW_CHARS).collect();
        self.shell_traces.push(ShellTraceEntry {
            command: command.to_string(),
            is_error,
            output_preview: preview,
        });
    }

    pub fn record_tool_outcome(
        &mut self,
        tool_name: &str,
        action: Option<&str>,
        is_error: bool,
        output: &str,
    ) {
        if self.tool_traces.len() >= 48 {
            return;
        }
        let preview: String = output.chars().take(ECONOMY_SHELL_OUTPUT_PREVIEW_CHARS).collect();
        self.tool_traces.push(ToolTraceEntry {
            tool_name: tool_name.to_string(),
            action: action.map(String::from),
            is_error,
            output_preview: preview,
        });
    }
}

/// Deterministically extracts tool utilization, shell fail->fix traces, and Read-Less savings
/// from any completed tool call (including unwrapped `invoke_tool` calls and `batch_tools` inner steps).
pub fn record_tool_outcome_in_economy_trace(
    trace: &mut TurnEconomyTrace,
    eff_tool_name: &str,
    eff_tool_args: &Value,
    output: &ToolOutput,
) {
    trace.record_tool_use(eff_tool_name);
    if !output.is_error
        && let Some(ref diff) = output.diff
    {
        let (added, deleted, new_files) =
            zenko_tools::minimalism::parse_unified_diff_counts(diff);
        trace.lines_added = trace.lines_added.saturating_add(added);
        trace.lines_deleted = trace.lines_deleted.saturating_add(deleted);
        trace.new_files_created = trace.new_files_created.saturating_add(new_files);
    }
    if eff_tool_name == TOOL_BATCH_TOOLS {
        if let Some(steps) = output
            .metadata
            .as_ref()
            .and_then(|m| m.get("steps"))
            .and_then(Value::as_array)
        {
            for step in steps {
                let status = step.get("status").and_then(Value::as_str).unwrap_or("");
                if status == "skipped" {
                    continue;
                }
                if let Some(inner_tool) = step.get("tool").and_then(Value::as_str) {
                    trace.record_tool_use(inner_tool);
                    if inner_tool == TOOL_SHELL_EXEC
                        && let Some(cmd) = step.get("shell_command").and_then(Value::as_str)
                    {
                        let preview = step
                            .get("output_preview")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        trace.record_shell_outcome(cmd, status == "error", preview);
                    }
                }
                if step
                    .get("ccr_recovery")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    trace.ccr_recoveries = trace.ccr_recoveries.saturating_add(1);
                }
                if let Some(shunt_tok) = step
                    .get(zenko_core::SHUNT_BATCH_STEP_TOKENS_SAVED_KEY)
                    .and_then(Value::as_u64)
                    .filter(|&v| v > 0)
                {
                    trace.shunt_hits = trace.shunt_hits.saturating_add(1);
                    trace.shunt_tokens_saved =
                        trace.shunt_tokens_saved.saturating_add(shunt_tok as usize);
                    trace
                        .shunt_by_source
                        .push(("batch".to_string(), shunt_tok as usize));
                }
                let dedup_tok = step
                    .get("output_dedup_tokens_saved")
                    .and_then(Value::as_u64)
                    .filter(|&v| v > 0);
                let saved_tok = step.get("read_less_tokens_saved").and_then(Value::as_u64);
                match (dedup_tok, saved_tok) {
                    (Some(tok), _) => {
                        trace.output_dedup_hits = trace.output_dedup_hits.saturating_add(1);
                        trace.output_dedup_tokens_saved = trace
                            .output_dedup_tokens_saved
                            .saturating_add(tok as usize);
                    }
                    (None, Some(tok)) => {
                        trace.read_less_tokens_saved =
                            trace.read_less_tokens_saved.saturating_add(tok as usize);
                    }
                    (None, None) => {}
                }
            }
        }
        return;
    }
    if eff_tool_name == TOOL_SHELL_EXEC {
        if let Some(cmd) = eff_tool_args.get("command").and_then(Value::as_str) {
            trace.record_shell_outcome(cmd, output.is_error, &output.content);
        }
    } else {
        let act = eff_tool_args.get("action").and_then(Value::as_str);
        trace.record_tool_outcome(eff_tool_name, act, output.is_error, &output.content);
    }
    if output
        .metadata
        .as_ref()
        .and_then(|m| m.get("ccr_recovery"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        trace.ccr_recoveries = trace.ccr_recoveries.saturating_add(1);
    }
    if output
        .metadata
        .as_ref()
        .and_then(|m| m.get("raw_bypass"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        let fam = output
            .metadata
            .as_ref()
            .and_then(|m| m.get("command_family"))
            .and_then(Value::as_str)
            .unwrap_or("shell");
        trace.raw_bypasses.push(fam.to_string());
    }
    if let Some(shunt_tok) = output
        .metadata
        .as_ref()
        .and_then(|m| m.get(zenko_core::SHUNT_META_KEY))
        .and_then(|s| s.get(zenko_core::SHUNT_META_FIELD_TOKENS_SAVED))
        .and_then(Value::as_u64)
        .filter(|&v| v > 0)
    {
        let src = output
            .metadata
            .as_ref()
            .and_then(|m| m.get(zenko_core::SHUNT_META_KEY))
            .and_then(|s| s.get(zenko_core::SHUNT_META_FIELD_SOURCE_KIND))
            .and_then(Value::as_str)
            .unwrap_or(zenko_core::SHUNT_META_KEY);
        trace.shunt_hits = trace.shunt_hits.saturating_add(1);
        trace.shunt_tokens_saved = trace.shunt_tokens_saved.saturating_add(shunt_tok as usize);
        trace
            .shunt_by_source
            .push((src.to_string(), shunt_tok as usize));
    }
    let dedup_meta = output.metadata.as_ref().and_then(|m| m.get("output_dedup"));
    let read_less_meta = output.metadata.as_ref().and_then(|m| m.get("read_less"));
    match (
        dedup_meta.and_then(|od| od.get("tokens_saved")).and_then(Value::as_u64),
        read_less_meta
            .and_then(|rl| rl.get("tokens_saved"))
            .and_then(Value::as_u64),
    ) {
        (Some(dedup_tok), _) => {
            let fam = dedup_meta
                .and_then(|od| od.get("command_family"))
                .and_then(Value::as_str)
                .unwrap_or("shell");
            trace.output_dedup_hits = trace.output_dedup_hits.saturating_add(1);
            trace.output_dedup_tokens_saved = trace
                .output_dedup_tokens_saved
                .saturating_add(dedup_tok as usize);
            trace
                .output_dedup_by_cmd
                .push((fam.to_string(), dedup_tok as usize));
        }
        (None, Some(saved_tok)) => {
            let fam = read_less_meta
                .and_then(|rl| rl.get("command_family"))
                .and_then(Value::as_str)
                .unwrap_or("shell");
            trace.read_less_tokens_saved =
                trace.read_less_tokens_saved.saturating_add(saved_tok as usize);
            *trace
                .read_less_by_cmd
                .entry(fam.to_string())
                .or_insert(0) += saved_tok as usize;
        }
        (None, None) => {}
    }
}

/// Deterministic 1-shot advisory minimalism guard driven purely by `CODE_MINIMALISM_REGISTRY`.
/// Fires at most once per turn when additive code churn or new-file creation crosses the active
/// mode's declared threshold, nudging the orchestrator to run `code_minimalism(action="audit_diff")`.
pub fn maybe_emit_bloat_hint(
    mode: CodeMinimalismMode,
    trace: &mut TurnEconomyTrace,
) -> Option<String> {
    if trace.bloat_hint_emitted || !mode.is_active() {
        return None;
    }
    let desc = find_minimalism_mode(mode);
    let net_loc = trace.lines_added.saturating_sub(trace.lines_deleted);
    let heavy_net_addition = desc.bloat_hint_net_loc > 0
        && net_loc >= desc.bloat_hint_net_loc
        && trace.lines_deleted.saturating_mul(4) < trace.lines_added;
    let heavy_new_files =
        desc.bloat_hint_new_files > 0 && trace.new_files_created >= desc.bloat_hint_new_files;

    match heavy_net_addition || heavy_new_files {
        false => None,
        true => {
            trace.bloat_hint_emitted = true;
            trace.bloat_hints_issued = trace.bloat_hints_issued.saturating_add(1);
            Some(format!(
                "Code Minimalism ({}) check: this turn added +{} / -{} LOC ({} new file(s)). Before finalizing, run `{TOOL_INVOKE_TOOL}(tool=\"{TOOL_CODE_MINIMALISM}\", args={{\"action\":\"audit_diff\"}})` (or review against the 7-rung Simplicity Ladder) to confirm no helper was duplicated, no speculative wrapper was added, and all safety checks remain intact.",
                desc.id, trace.lines_added, trace.lines_deleted, trace.new_files_created
            ))
        }
    }
}

/// Summary of deterministic post-turn economy updates emitted as telemetry when non-empty.
#[derive(Debug, Default)]
pub struct EconomyTurnUpdate {
    pub newly_pruned_tools: Vec<String>,
    /// True when `freeze_tool_schemas` keeps current session tools frozen so newly pruned
    /// tools take effect starting on the next session.
    pub pruned_deferred_to_next_session: bool,
    pub reaudited_tools: usize,
    pub mined_micro_skills: usize,
    pub retired_micro_skills: usize,
    pub net_tokens_delta: i64,
    pub lines_added: u64,
    pub lines_deleted: u64,
}

impl EconomyTurnUpdate {
    pub fn summary_line(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.mined_micro_skills > 0 {
            parts.push(format!("+{} micro-skill evidence", self.mined_micro_skills));
        }
        if self.retired_micro_skills > 0 {
            parts.push(format!("{} retired", self.retired_micro_skills));
        }
        if !self.newly_pruned_tools.is_empty() {
            let label = match self.pruned_deferred_to_next_session {
                true => "next-session soft-prune",
                false => "soft-pruned",
            };
            parts.push(format!("{label} {}", self.newly_pruned_tools.join(", ")));
        }
        if self.reaudited_tools > 0 {
            parts.push(format!("re-audited {} tool(s)", self.reaudited_tools));
        }
        if self.net_tokens_delta > 0 {
            parts.push(format!("~{} tok saved", self.net_tokens_delta));
        }
        if self.lines_added > 0 || self.lines_deleted > 0 {
            parts.push(format!("+{} / -{} LOC", self.lines_added, self.lines_deleted));
        }
        match parts.is_empty() {
            true => None,
            false => Some(parts.join(" · ")),
        }
    }
}

/// Executes all zero-LLM post-turn Token Economy updates in SQLite (fails open on storage errors).
#[allow(clippy::too_many_arguments)]
pub fn after_turn_update(
    store: &SqliteStore,
    cfg: &EconomyConfig,
    session_id: &str,
    eager_tools: &[(String, u32)],
    trace: &TurnEconomyTrace,
    tool_calls_count: usize,
    succeeded: bool,
) -> EconomyTurnUpdate {
    if !cfg.enabled {
        return EconomyTurnUpdate::default();
    }
    let scope = &trace.repo_scope;
    let mut update = EconomyTurnUpdate::default();

    // 1. Micro-skill contradiction retirement, hit-rate tracking, and zero-LLM shell + tool recovery mining
    if cfg.auto_micro_skills {
        let mut contradicted =
            detect_contradicted_micro_skills(&trace.injected_skills, &trace.shell_traces);
        contradicted.extend(detect_contradicted_tool_micro_skills(
            &trace.injected_skills,
            &trace.tool_traces,
        ));
        contradicted.sort();
        contradicted.dedup();
        for id in contradicted {
            if store.record_micro_skill_contradiction(&id).unwrap_or(false) {
                update.retired_micro_skills += 1;
            }
        }
        let mut hits = detect_hit_micro_skills(&trace.injected_skills, &trace.shell_traces);
        hits.extend(detect_hit_tool_micro_skills(
            &trace.injected_skills,
            &trace.tool_traces,
        ));
        // Contextual exposure tracking: only count an exposure on turns that actually invoked
        // the micro-skill's toolchain/command head (or hit it), so unrelated turns never decay
        // dormant micro-skills unfairly.
        let active_shell_heads: BTreeSet<String> = trace
            .shell_traces
            .iter()
            .filter_map(|s| micro_skills::extract_command_head(&s.command))
            .collect();
        let active_tool_names: BTreeSet<String> = trace
            .tool_traces
            .iter()
            .map(|t| t.tool_name.to_ascii_lowercase())
            .collect();
        let relevant_injected_ids: Vec<String> = trace
            .injected_skills
            .iter()
            .filter(|s| {
                if hits.contains(&s.id) {
                    return true;
                }
                let head_match = micro_skills::extract_command_head(&s.fixed_cmd)
                    .or_else(|| micro_skills::extract_command_head(&s.failed_cmd))
                    .is_some_and(|h| active_shell_heads.contains(&h));
                let tool_match = s
                    .failed_cmd
                    .split_whitespace()
                    .next()
                    .is_some_and(|tok| active_tool_names.contains(&tok.to_ascii_lowercase()));
                head_match || tool_match
            })
            .map(|s| s.id.clone())
            .collect();
        if let Ok(demoted_low_rate) =
            store.record_micro_skill_exposures(&relevant_injected_ids, &hits)
        {
            update.retired_micro_skills += demoted_low_rate;
        }
        if !relevant_injected_ids.is_empty() {
            let _ = store.record_economy_ledger_event(
                scope,
                EconomyLedgerKind::MicroSkill,
                0,
                0.0,
                &format!(
                    "contextually exposed {} active micro-skill(s)",
                    relevant_injected_ids.len()
                ),
            );
        }

        let mut mined = mine_turn_shell_micro_skills(&trace.shell_traces);
        mined.extend(mine_turn_tool_micro_skills(&trace.tool_traces));
        for item in mined {
            if store
                .upsert_micro_skill_evidence(
                    scope,
                    &item.signature,
                    &item.fact,
                    &item.failed_cmd,
                    &item.fixed_cmd,
                    session_id,
                    cfg.micro_skill_min_sessions,
                )
                .is_ok()
            {
                update.mined_micro_skills += 1;
            }
        }
    }

    // 2. Per-repo tool utilization tracking + soft-demotion pruning
    if let Ok(newly_pruned) =
        store.record_turn_tool_usage(scope, session_id, eager_tools, &trace.used_tools, cfg)
    {
        update.newly_pruned_tools = newly_pruned;
    }

    // 3. Turn-length baseline tracking (for empirical 1.25x P90 loop guard) + periodic tool re-audit
    if let Ok(total_tasks) = store.record_turn_baseline(
        scope,
        tool_calls_count,
        trace.iters_executed.max(1),
        succeeded,
    ) {
        let cadence = u64::from(cfg.tool_prune_reaudit_tasks.max(1));
        if cfg.auto_tool_prune && total_tasks > 0 && total_tasks.is_multiple_of(cadence) {
            update.reaudited_tools = store.reaudit_pruned_tools(scope).unwrap_or(0);
        }
    }

    // 4. Net Economy Ledger accounting (Read-Less + Output-Dedup + Raw-Bypass + Tool-Prune + Loop-Guard + CCR Backfire)
    if trace.read_less_tokens_saved > 0 {
        let mut accounted = 0usize;
        for (fam, tok) in &trace.read_less_by_cmd {
            if *tok > 0 {
                accounted = accounted.saturating_add(*tok);
                let _ = store.record_economy_ledger_event_with_cmd(
                    scope,
                    EconomyLedgerKind::ReadLess,
                    *tok as i64,
                    0.0,
                    fam,
                    &format!("Read-Less ({fam}) tool output compression"),
                );
            }
        }
        let remainder = trace.read_less_tokens_saved.saturating_sub(accounted);
        if remainder > 0 {
            let _ = store.record_economy_ledger_event_with_cmd(
                scope,
                EconomyLedgerKind::ReadLess,
                remainder as i64,
                0.0,
                "batch",
                "Read-Less tool output compression",
            );
        }
        update.net_tokens_delta += trace.read_less_tokens_saved as i64;
    }
    if trace.output_dedup_hits > 0 {
        if trace.output_dedup_by_cmd.len() == trace.output_dedup_hits {
            for (fam, tok) in &trace.output_dedup_by_cmd {
                let _ = store.record_economy_ledger_event_with_cmd(
                    scope,
                    EconomyLedgerKind::OutputDedup,
                    *tok as i64,
                    0.0,
                    fam,
                    &format!("Session tool output deduplication ({fam})"),
                );
            }
        } else {
            for idx in 0..trace.output_dedup_hits {
                let delta = match idx == 0 {
                    true => trace.output_dedup_tokens_saved as i64,
                    false => 0,
                };
                let _ = store.record_economy_ledger_event_with_cmd(
                    scope,
                    EconomyLedgerKind::OutputDedup,
                    delta,
                    0.0,
                    "batch",
                    "Session tool output deduplication",
                );
            }
        }
        update.net_tokens_delta += trace.output_dedup_tokens_saved as i64;
    }
    if trace.prefix_chunk_ref_hits > 0 {
        let _ = store.record_economy_ledger_event_with_cmd(
            scope,
            EconomyLedgerKind::PrefixChunkRef,
            trace.prefix_chunk_ref_tokens_saved as i64,
            0.0,
            "prefix_ref",
            &format!(
                "Cross-turn live-prefix file-stat chunk references ({} hit(s))",
                trace.prefix_chunk_ref_hits
            ),
        );
        update.net_tokens_delta += trace.prefix_chunk_ref_tokens_saved as i64;
    }
    if trace.shunt_hits > 0 {
        for (src, tok) in &trace.shunt_by_source {
            let _ = store.record_economy_ledger_event_with_cmd(
                scope,
                EconomyLedgerKind::Shunt,
                *tok as i64,
                0.0,
                src,
                &format!("Shunt large-read redirect ({src})"),
            );
        }
        update.net_tokens_delta += trace.shunt_tokens_saved as i64;
    }
    for fam in &trace.raw_bypasses {
        let _ = store.record_economy_ledger_event_with_cmd(
            scope,
            EconomyLedgerKind::RawBypass,
            0,
            0.0,
            fam,
            &format!("Raw bypass requested for `{fam}` command"),
        );
    }
    if trace.ccr_recoveries > 0 {
        for _ in 0..trace.ccr_recoveries {
            let _ = store.record_economy_ledger_event(
                scope,
                EconomyLedgerKind::CcrRecovery,
                0,
                0.0,
                "CCR artifact recovery read",
            );
        }
    }
    let total_prune_saved = trace
        .pruned_tokens_saved_per_iter
        .saturating_mul(trace.iters_executed.max(1));
    if total_prune_saved > 0 {
        let _ = store.record_economy_ledger_event(
            scope,
            EconomyLedgerKind::ToolPrune,
            total_prune_saved as i64,
            0.0,
            &format!(
                "Soft-pruned schemas across {} turn iteration(s)",
                trace.iters_executed.max(1)
            ),
        );
        update.net_tokens_delta += total_prune_saved as i64;
    }
    if trace.loop_guard_interventions > 0 {
        let _ = store.record_economy_ledger_event(
            scope,
            EconomyLedgerKind::LoopGuard,
            0,
            0.0,
            &format!(
                "{} P90 turn-envelope loop redirect(s)",
                trace.loop_guard_interventions
            ),
        );
    }

    // 5. Real per-repository code churn & minimalism metrics (zero synthetic estimates)
    if trace.lines_added > 0
        || trace.lines_deleted > 0
        || trace.new_files_created > 0
        || trace.bloat_hints_issued > 0
    {
        let _ = store.record_turn_code_metrics(
            scope,
            trace.lines_added,
            trace.lines_deleted,
            trace.new_files_created,
            trace.bloat_hints_issued,
        );
        update.lines_added = trace.lines_added;
        update.lines_deleted = trace.lines_deleted;
    }

    update
}

/// Builds a complete `TokenEconomyReport` for WebUI, CLI, and the deferred `token_economy` tool.
pub fn build_economy_report(
    store: &SqliteStore,
    cfg: &EconomyConfig,
    repo_scope: &str,
    data_dir: &Path,
    workspace_dir: &Path,
) -> Result<TokenEconomyReport> {
    let summary = store.summarize_economy_ledger(repo_scope, cfg.p90_multiplier)?;
    let code_metrics = store.get_repo_code_metrics(repo_scope)?;
    let by_command = store.query_economy_by_command(repo_scope).unwrap_or_default();
    let filter_status = crate::read_less::custom_filters::inspect_filter_trust_status(
        store,
        repo_scope,
        data_dir,
        workspace_dir,
    );
    let micro_skills = store.list_repo_micro_skills(repo_scope, true)?;
    let tool_usage = store.list_repo_tool_usage(repo_scope)?;
    let pruned_tools: Vec<String> = tool_usage
        .iter()
        .filter(|t| t.pruned_to_deferred)
        .map(|t| t.tool_name.clone())
        .collect();
    let near_threshold = cfg.tool_prune_min_prompts.saturating_sub(3).max(1);
    let prune_candidates: Vec<String> = tool_usage
        .iter()
        .filter(|t| {
            !t.pruned_to_deferred
                && !t.manually_pinned
                && !ECONOMY_PROTECTED_CORE_TOOLS.contains(&t.tool_name.as_str())
                && t.prompts_since_used >= near_threshold
        })
        .map(|t| t.tool_name.clone())
        .collect();

    Ok(TokenEconomyReport {
        repo_scope: repo_scope.to_string(),
        config: cfg.clone(),
        summary,
        code_metrics,
        by_command,
        filter_status,
        micro_skills,
        tool_usage,
        pruned_tools,
        prune_candidates,
    })
}

/// Helper for manual micro-skill creation using the shared deterministic FNV-1a signature.
pub fn add_manual_micro_skill(
    store: &SqliteStore,
    repo_scope: &str,
    fact: &str,
    failed_cmd: Option<&str>,
    fixed_cmd: Option<&str>,
) -> Result<RepoMicroSkill> {
    let failed = failed_cmd.unwrap_or("").trim();
    let fixed = fixed_cmd.unwrap_or("").trim();
    let sig_input = match (failed.is_empty(), fixed.is_empty()) {
        (false, false) => format!("{failed}=>{fixed}"),
        _ => fact.trim().to_string(),
    };
    let sig = micro_skill_signature(&sig_input);
    store.insert_manual_micro_skill(repo_scope, &sig, fact, failed, fixed)
}

/// Returns active corroborated micro-skills ready for Tier-2 injection.
pub fn active_micro_skills_for_repo(
    store: &SqliteStore,
    repo_scope: &str,
) -> Vec<RepoMicroSkill> {
    store
        .list_repo_micro_skills(repo_scope, false)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| s.status == MicroSkillStatus::Active)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn record_tool_outcome_unwraps_batch_tools_and_shell_fail_fix() {
        let mut trace = TurnEconomyTrace::new("project:test".into());
        let batch_out = ToolOutput {
            content: "Batch completed".into(),
            is_error: false,
            diff: None,
            metadata: Some(json!({
                "total": 4,
                "steps": [
                    {
                        "index": 0,
                        "tool": "web_search",
                        "status": "ok",
                        "duration_ms": 12,
                        "quiet": false
                    },
                    {
                        "index": 1,
                        "tool": "shell_exec",
                        "status": "error",
                        "duration_ms": 8,
                        "quiet": true,
                        "shell_command": "pytest -q",
                        "output_preview": "bash: pytest: command not found (exit_code: 127)"
                    },
                    {
                        "index": 2,
                        "tool": "shell_exec",
                        "status": "ok",
                        "duration_ms": 42,
                        "quiet": true,
                        "shell_command": "uv run pytest -q",
                        "output_preview": "12 passed in 0.4s",
                        "read_less_tokens_saved": 350
                    },
                    {
                        "index": 3,
                        "tool": "git_tool",
                        "status": "skipped",
                        "duration_ms": 0,
                        "quiet": false
                    },
                    {
                        "index": 4,
                        "tool": "glob_find",
                        "status": "ok",
                        "duration_ms": 5,
                        "quiet": true,
                        "output_dedup_tokens_saved": 280
                    },
                    {
                        "index": 5,
                        "tool": "read_file",
                        "status": "ok",
                        "duration_ms": 4,
                        "quiet": false,
                        "ccr_recovery": true
                    }
                ]
            })),
        };

        record_tool_outcome_in_economy_trace(&mut trace, TOOL_BATCH_TOOLS, &json!({}), &batch_out);

        assert!(trace.used_tools.contains("web_search"));
        assert!(trace.used_tools.contains("shell_exec"));
        assert!(trace.used_tools.contains("glob_find"));
        assert!(!trace.used_tools.contains("git_tool"), "skipped step must not count as used");
        assert_eq!(trace.read_less_tokens_saved, 350);
        assert_eq!(trace.output_dedup_hits, 1);
        assert_eq!(trace.output_dedup_tokens_saved, 280);
        assert_eq!(trace.ccr_recoveries, 1);
        assert_eq!(trace.shell_traces.len(), 2);

        let mined = mine_turn_shell_micro_skills(&trace.shell_traces);
        assert_eq!(mined.len(), 1);
        assert!(mined[0].fact.contains("uv run pytest"));
    }

    #[test]
    fn diff_loc_tracking_and_one_shot_bloat_hint_respect_minimalism_mode() {
        let mut trace = TurnEconomyTrace::new("project:test".into());
        let mut big_diff = String::from("diff --git a/src/a.rs b/src/a.rs\n--- /dev/null\n+++ b/src/a.rs\n@@ -0,0 +1,80 @@\n");
        for i in 0..80 {
            big_diff.push_str(&format!("+let line_{i} = {i};\n"));
        }
        let edit_out = ToolOutput {
            content: "wrote src/a.rs".into(),
            is_error: false,
            diff: Some(big_diff),
            metadata: None,
        };
        record_tool_outcome_in_economy_trace(&mut trace, "write_file", &json!({}), &edit_out);
        assert_eq!(trace.lines_added, 80);
        assert_eq!(trace.lines_deleted, 0);
        assert_eq!(trace.new_files_created, 1);

        // Off and Full (threshold 140) stay silent at +80 LOC; Ultra (threshold 70) fires once!
        assert!(maybe_emit_bloat_hint(CodeMinimalismMode::Off, &mut trace).is_none());
        assert!(maybe_emit_bloat_hint(CodeMinimalismMode::Full, &mut trace).is_none());
        let first = maybe_emit_bloat_hint(CodeMinimalismMode::Ultra, &mut trace).expect("ultra hint");
        assert!(first.contains(TOOL_CODE_MINIMALISM));
        assert!(first.contains("+80 / -0 LOC"));
        assert_eq!(trace.bloat_hints_issued, 1);
        assert!(
            maybe_emit_bloat_hint(CodeMinimalismMode::Ultra, &mut trace).is_none(),
            "bloat hint must be strictly 1-shot per turn"
        );
    }

    #[test]
    fn output_dedup_and_ccr_recovery_telemetry_persists_in_sqlite_ledger() {
        let db_path = std::env::temp_dir().join(format!("zenko_econ_chisle_{}.db", zenko_core::new_id()));
        let store = SqliteStore::open(&db_path).expect("open db");
        let cfg = EconomyConfig::default();
        let mut trace = TurnEconomyTrace::new("project:chisle".into());

        let dedup_out = ToolOutput {
            content: "[dedup: identical]".into(),
            is_error: false,
            diff: None,
            metadata: Some(json!({
                "output_dedup": { "calls_ago": 2, "tokens_saved": 420 },
                "read_less": { "shape": "dedup", "tokens_saved": 420 }
            })),
        };
        record_tool_outcome_in_economy_trace(&mut trace, TOOL_SHELL_EXEC, &json!({}), &dedup_out);

        let ccr_out = ToolOutput {
            content: "1:aaaa| raw artifact slice".into(),
            is_error: false,
            diff: None,
            metadata: Some(json!({ "ccr_recovery": true })),
        };
        record_tool_outcome_in_economy_trace(&mut trace, "read_file", &json!({}), &ccr_out);

        assert_eq!(trace.output_dedup_hits, 1);
        assert_eq!(trace.output_dedup_tokens_saved, 420);
        assert_eq!(trace.read_less_tokens_saved, 0, "must not double-count dedup into read_less");
        assert_eq!(trace.ccr_recoveries, 1);

        let upd = after_turn_update(&store, &cfg, "sess_c1", &[], &trace, 2, true);
        assert_eq!(upd.net_tokens_delta, 420);

        let sum = store
            .summarize_economy_ledger("project:chisle", cfg.p90_multiplier)
            .expect("summary");
        assert_eq!(sum.output_dedup_hits, 1);
        assert_eq!(sum.output_dedup_tokens_saved, 420);
        assert_eq!(sum.ccr_recoveries, 1);
        assert_eq!(sum.net_tokens_saved, 420);

        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn per_command_savings_raw_bypass_and_missed_savings_discover_persist_cleanly() {
        let db_path = std::env::temp_dir().join(format!("zenko_econ_rtk_{}.db", zenko_core::new_id()));
        let store = SqliteStore::open(&db_path).expect("open db");
        let cfg = EconomyConfig::default();
        let mut trace = TurnEconomyTrace::new("project:rtk".into());

        let cargo_out = ToolOutput {
            content: "compressed cargo output".into(),
            is_error: false,
            diff: None,
            metadata: Some(json!({
                "read_less": { "shape": "compiler_diag", "command_family": "cargo", "tokens_saved": 640 }
            })),
        };
        record_tool_outcome_in_economy_trace(&mut trace, TOOL_SHELL_EXEC, &json!({ "command": "cargo check" }), &cargo_out);

        let raw_out = ToolOutput {
            content: "raw docker output".into(),
            is_error: false,
            diff: None,
            metadata: Some(json!({ "raw_bypass": true, "command_family": "docker" })),
        };
        record_tool_outcome_in_economy_trace(&mut trace, TOOL_SHELL_EXEC, &json!({ "command": "docker ps", "raw": true }), &raw_out);

        let _ = after_turn_update(&store, &cfg, "sess_r1", &[], &trace, 2, true);

        let by_cmd = store.query_economy_by_command("project:rtk").expect("by_command");
        let cargo_row = by_cmd.iter().find(|r| r.command_family == "cargo").expect("cargo stat");
        assert_eq!(cargo_row.tokens_saved, 640);
        assert_eq!(cargo_row.calls, 1);
        let docker_row = by_cmd.iter().find(|r| r.command_family == "docker").expect("docker stat");
        assert_eq!(docker_row.raw_bypasses, 1);

        let sum = store.summarize_economy_ledger("project:rtk", cfg.p90_multiplier).expect("summary");
        assert_eq!(sum.raw_bypasses, 1);

        // Record an uncompressed bulky shell_exec event pair and verify `discover_missed_savings` finds it
        let sess = store
            .create_session("Discover Test", "webui", None, None, zenko_core::PermissionMode::Autonomous)
            .expect("session");
        let _ = store
            .append_event(
                &sess.id,
                None,
                zenko_core::EventRole::Assistant,
                zenko_core::EventKind::ToolCall,
                json!({ "call_id": "call_disc_1", "name": "shell_exec", "arguments": { "command": "bazel build //app:server" } }),
                &zenko_core::UsageStats::default(),
            )
            .expect("tc event");
        let _ = store
            .append_event(
                &sess.id,
                None,
                zenko_core::EventRole::Tool,
                zenko_core::EventKind::ToolResult,
                json!({ "call_id": "call_disc_1", "name": "shell_exec", "content": "INFO: noisy build line\n".repeat(120) }),
                &zenko_core::UsageStats::default(),
            )
            .expect("tr event");

        let discovered = store.discover_missed_savings(None, 5).expect("discover");
        assert!(
            discovered.iter().any(|d| d.command_prefix == "bazel build" && d.estimated_missed_tokens > 200),
            "expected bazel build in discovered opportunities: {discovered:?}"
        );

        let _ = std::fs::remove_file(&db_path);
    }

    #[test]
    fn shunt_savings_persist_in_sqlite_economy_ledger() {
        let db_path =
            std::env::temp_dir().join(format!("zenko_econ_shunt_{}.db", zenko_core::new_id()));
        let store = SqliteStore::open(&db_path).expect("open db");
        let cfg = EconomyConfig::default();
        let mut trace = TurnEconomyTrace::new("project:shunt".into());

        let shunt_out = ToolOutput {
            content: "File: big.rs (outline)\n[shunt: redirected]".into(),
            is_error: false,
            diff: None,
            metadata: Some(json!({
                zenko_core::SHUNT_META_KEY: {
                    "action": "redirect",
                    "source_kind": "read_file",
                    "target_path": "big.rs",
                    "total_lines": 500,
                    "tokens_saved": 1_250
                }
            })),
        };
        record_tool_outcome_in_economy_trace(&mut trace, "read_file", &json!({ "path": "big.rs" }), &shunt_out);

        assert_eq!(trace.shunt_hits, 1);
        assert_eq!(trace.shunt_tokens_saved, 1_250);
        assert_eq!(trace.read_less_tokens_saved, 0);

        let upd = after_turn_update(&store, &cfg, "sess_s1", &[], &trace, 1, true);
        assert_eq!(upd.net_tokens_delta, 1_250);

        let sum = store
            .summarize_economy_ledger("project:shunt", cfg.p90_multiplier)
            .expect("summary");
        assert_eq!(sum.shunt_hits, 1);
        assert_eq!(sum.shunt_tokens_saved, 1_250);
        assert_eq!(sum.net_tokens_saved, 1_250);

        let _ = std::fs::remove_file(&db_path);
    }
}
