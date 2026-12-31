//! Modular Codex-inspired `ToolRouter` dispatch pipeline.
//! Separates tool lookup, fuzzy suggestions, availability gating, schema-guided coercion,
//! lifecycle hooks, ExecPolicy, HITL approval, execution, warm LSP diagnostics-on-edit,
//! and oversized artifact spilling out of the main turn loop into focused composable stages.

use crate::artifacts;
use crate::policy::{
    PolicyVerdict, effective_tool_risk, evaluate_policy, evaluate_script_block_payload, run_hooks,
};
use crate::read_less;
use crate::runtime::{ActiveSessionScopeGuard, ActiveToolGuard, AgentRuntime, ExecutedToolCall};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    ARTIFACT_PATH_PREFIX, AgentEvent, ApprovalDecision, CODEX_PATCH_ADD_FILE, CODEX_PATCH_MOVE_TO,
    CODEX_PATCH_UPDATE_FILE, DOX_MAX_SCOPED_RULE_BYTES, DOX_SCOPED_RULES_META_KEY,
    DOX_SCOPED_RULES_TAG_CLOSE, DOX_SCOPED_RULES_TAG_PREFIX, HUB_PATH_PREFIX, HookEvent,
    MUTATING_FILE_TOOLS, ORCH_STAGE_READ_LESS, ORCH_STAGE_SHUNT, ORCH_STAGE_TOOL_ACTIVATED,
    PATCH_TARGET_LINE_PREFIXES, PermissionMode, REPO_RULE_FILES, Result, RiskLevel,
    SHUNT_META_FIELD_ACTION, SHUNT_META_FIELD_SOURCE_KIND, SHUNT_META_FIELD_TOKENS_SAVED,
    SHUNT_META_KEY, ScriptBlockAction, ShuntActionKind, SkillManageAction, TOOL_APPLY_PATCH,
    TOOL_ARG_PREVIEW_PRIORITY_KEYS, TOOL_CODE_REFACTOR, TOOL_CODE_SEARCH, TOOL_GIT, TOOL_HASH_EDIT,
    TOOL_INVOKE_TOOL, TOOL_LSP, TOOL_PARAM_ERROR_CUES, TOOL_PROJECT_BRAIN, TOOL_READ_FILE,
    TOOL_SCRIPT_BLOCK, TOOL_SEARCH_FUZZY_MAX_SUGGESTIONS, TOOL_SHELL_EXEC, TOOL_SKILL_MANAGE,
    TOOL_SKILL_VIEW, TOOL_TOOL_SEARCH, TOOL_WRITE_FILE, Tool, ToolCall, ToolConcurrency,
    ToolContext, ToolOutput, ToolSpec, ZenkoConfig, ZenkoError, is_brain_tool_args_mutating,
    is_code_refactor_args_mutating, is_git_tool_args_mutating, is_lsp_tool_args_mutating,
    peek_invoke_proxy_target, resolve_tool_name_alias, unwrap_invoke_proxy_args,
};
use zenko_tools::coerce::{coerce_and_repair_args_tracked, format_compact_schema_hint};

/// Caller-supplied dispatch flags avoiding redundant schema coercion, preserving
/// KV-cache-frozen `tools[]` arrays when executing deferred tools through proxies, and
/// supporting silent speculative streaming pre-execution with deterministic post-stream replay.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct DispatchOptions {
    pub pre_coerced: bool,
    pub skip_deferred_activation: bool,
    pub suppress_events: bool,
}

/// Replays the deterministic `ToolCallStarted` + `ToolCallFinished` event pair for a
/// speculatively pre-executed read-only tool call after the LLM stream completes cleanly.
pub(crate) fn emit_replayed_tool_events(
    rt: &AgentRuntime,
    session_id: &str,
    exec: &ExecutedToolCall,
) {
    let (display_name, display_args) = match (
        exec.tool_name.as_str() == TOOL_INVOKE_TOOL,
        peek_invoke_proxy_target(&exec.arguments),
    ) {
        (true, Some((inner_name, inner_args))) => (inner_name.to_string(), inner_args),
        _ => (exec.tool_name.clone(), &exec.arguments),
    };
    let effective_risk = rt
        .tools
        .get(&display_name)
        .map(|t| effective_tool_risk(&t.spec(), display_args))
        .unwrap_or(RiskLevel::Safe);
    let args_preview = format_prioritized_args_preview(display_args, 320);
    rt.emit(AgentEvent::ToolCallStarted {
        session_id: session_id.to_string(),
        call_id: exec.tool_call_id.clone(),
        tool_name: display_name.clone(),
        args_preview,
        risk: effective_risk,
    });
    rt.emit(AgentEvent::ToolCallFinished {
        session_id: session_id.to_string(),
        call_id: exec.tool_call_id.clone(),
        tool_name: display_name,
        is_error: exec.output.is_error,
        duration_ms: exec.duration_ms,
        diff: exec.output.diff.clone(),
        output_preview: truncate_preview(&exec.output.content, 600),
    });
}

/// Classifies the wave-scheduler concurrency lock for a tool invocation, escalating any
/// call requiring HITL approval or policy denial to `ToolConcurrency::Global`.
pub(crate) fn classify_tool_call(
    rt: &AgentRuntime,
    cfg: &ZenkoConfig,
    effective_permission: PermissionMode,
    tc: &ToolCall,
) -> ToolConcurrency {
    let mut shimmed_args = tc.arguments.clone();
    let eff_name = zenko_core::resolve_tool_alias_and_shim(&tc.name, &mut shimmed_args);
    // Unwrap `invoke_tool` so parallel `Shared` / disjoint `Keyed` deferred calls run concurrently!
    if eff_name == TOOL_INVOKE_TOOL
        && let Some((target_name, target_args)) = peek_invoke_proxy_target(&shimmed_args)
    {
        let inner = ToolCall::new(tc.id.clone(), target_name, target_args.clone());
        return classify_tool_call(rt, cfg, effective_permission, &inner);
    }
    // Refine pure read-only `batch_tools` (all inner calls Shared + Policy::Allow, no dataflow)
    // so read-only batches do not serialize as Global wave barriers.
    if eff_name == zenko_core::TOOL_BATCH_TOOLS
        && let Some(calls) = shimmed_args.get("calls").and_then(Value::as_array)
        && !calls.is_empty()
    {
        let has_dataflow = calls.iter().any(|c| {
            c.get("as")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty())
        });
        if !has_dataflow {
            let targets = zenko_core::extract_batch_call_targets(&shimmed_args);
            if targets.len() == calls.len()
                && targets.iter().all(|(inner_name, inner_args)| {
                    let inner =
                        ToolCall::new(tc.id.clone(), (*inner_name).to_string(), (*inner_args).clone());
                    classify_tool_call(rt, cfg, effective_permission, &inner)
                        == ToolConcurrency::Shared
                })
            {
                return ToolConcurrency::Shared;
            }
        }
    }
    let Some(tool) = rt.tools.get(eff_name) else {
        return ToolConcurrency::Global;
    };
    let base = tool.concurrency_for_args(&shimmed_args);
    if base == ToolConcurrency::Global {
        return ToolConcurrency::Global;
    }
    let allowed_set = rt.snapshot_always_allowed();
    match evaluate_policy(
        effective_permission,
        &cfg.policy,
        &tool.spec(),
        &shimmed_args,
        &allowed_set,
    ) {
        PolicyVerdict::Allow => base,
        PolicyVerdict::AskUser | PolicyVerdict::Deny(_) => ToolConcurrency::Global,
    }
}

/// Stage 1: Zero-retry unambiguous tool-name resolution (exact -> alias -> case-insensitive ->
/// `.` <-> `_` separator -> unique bare suffix -> unique edit-distance-1 typo) with scoped
/// Damerau-Levenshtein fuzzy suggestions and dynamic `Tool::is_available` gating.
fn resolve_tool_for_session(
    rt: &AgentRuntime,
    session_id: &str,
    tc: &mut ToolCall,
) -> std::result::Result<(Arc<dyn Tool>, bool), ToolOutput> {
    let scope = rt.effective_session_scope(session_id);
    if let Some(tool) = rt.tools.get(&tc.name) {
        if !tool.is_available(&scope.availability) {
            return Err(ToolOutput::err(format!(
                "Tool `{}` is not available in the current session environment or scope.",
                tc.name
            )));
        }
        return Ok((tool, false));
    }

    // Zero-retry unambiguous canonicalization for SLM name drift (`fs.read_file`,
    // `READ_FILE`, `refund_order` -> unique `mcp__orders__refund_order`, 1-char typo `raed_file`).
    if let Some(resolved_name) = rt.tools.resolve_unambiguous_permitted_tool(
        &tc.name,
        &scope.availability,
        |spec| scope.permits_spec(spec),
    ) && let Some(tool) = rt.tools.get(&resolved_name)
    {
        tc.name = resolved_name;
        return Ok((tool, true));
    }

    let suggestions = rt.tools.suggest_permitted_tools(
        &tc.name,
        TOOL_SEARCH_FUZZY_MAX_SUGGESTIONS,
        &scope.availability,
        |spec| scope.permits_spec(spec),
    );
    let hint = match suggestions.is_empty() {
        true => format!(
            "Unknown tool: `{}`. Use `{TOOL_TOOL_SEARCH}(action=\"list_toolsets\")` to inspect available tools.",
            tc.name
        ),
        false => format!(
            "Unknown tool: `{}`. Closest available tools: {}.",
            tc.name,
            suggestions
                .iter()
                .map(|s| format!("`{s}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    Err(ToolOutput::err(hint))
}

fn is_argument_validation_error(msg: &str) -> bool {
    let low = msg.to_ascii_lowercase();
    TOOL_PARAM_ERROR_CUES.iter().any(|cue| low.contains(cue))
}

fn format_tool_error_with_schema(spec: &ToolSpec, err: ZenkoError) -> ToolOutput {
    let base = format!("Tool error: {err}");
    match err {
        ZenkoError::Tool(ref msg) if is_argument_validation_error(msg) => {
            let schema_hint = format_compact_schema_hint(spec);
            match schema_hint.is_empty() {
                true => ToolOutput::err(base),
                false => ToolOutput::err(format!("{base}\n{schema_hint}")),
            }
        }
        _ => ToolOutput::err(base),
    }
}

fn activate_deferred_if_needed(rt: &AgentRuntime, session_id: &str, tool_name: &str) {
    if rt.tools.is_deferred(tool_name) {
        let newly = rt.activate_deferred_tools(session_id, &[tool_name.to_string()]);
        if !newly.is_empty() {
            rt.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.to_string(),
                stage: ORCH_STAGE_TOOL_ACTIVATED.into(),
                tier: zenko_core::ExecutionTier::Standard,
                detail: format!("Auto-activated deferred tool `{tool_name}` on direct call"),
                model: None,
            });
        }
    }
}

/// Deterministically extracts every candidate file/directory path mutated by a tool call
/// across `write_file`, `hash_edit`, `apply_patch` (`path`, `files[]`, Codex/unified `patch`/`input`),
/// `code_refactor` (mutating actions), and `lsp_tool` (mutating actions).
fn extract_mutating_target_paths(tool_name: &str, arguments: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut push_unique = |raw: &str| {
        let trimmed = raw.trim();
        if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
            out.push(trimmed.to_string());
        }
    };

    match tool_name {
        TOOL_WRITE_FILE | TOOL_HASH_EDIT => {
            if let Some(p) = arguments.get("path").and_then(Value::as_str) {
                push_unique(p);
            }
        }
        TOOL_APPLY_PATCH => {
            if let Some(p) = arguments.get("path").and_then(Value::as_str) {
                push_unique(p);
            }
            if let Some(files) = arguments.get("files").and_then(Value::as_array) {
                for item in files {
                    if let Some(p) = item.get("path").and_then(Value::as_str) {
                        push_unique(p);
                    }
                    if let Some(dest) = item.get("move_to").and_then(Value::as_str) {
                        push_unique(dest);
                    }
                }
            }
            for patch_key in ["patch", "input"] {
                if let Some(patch) = arguments.get(patch_key).and_then(Value::as_str) {
                    for line in patch.lines() {
                        let trimmed = line.trim();
                        for prefix in PATCH_TARGET_LINE_PREFIXES {
                            if let Some(rest) = trimmed.strip_prefix(prefix) {
                                let candidate = rest.trim().trim_start_matches("b/");
                                push_unique(candidate);
                            }
                        }
                    }
                }
            }
        }
        TOOL_CODE_REFACTOR if is_code_refactor_args_mutating(arguments) => {
            for key in ["path", "move_to"] {
                if let Some(p) = arguments.get(key).and_then(Value::as_str) {
                    push_unique(p);
                }
            }
            if let Some(paths) = arguments.get("paths").and_then(Value::as_array) {
                for item in paths {
                    if let Some(p) = item.as_str() {
                        push_unique(p);
                    }
                }
            }
        }
        TOOL_LSP if is_lsp_tool_args_mutating(arguments) => {
            for key in ["path", "file_path"] {
                if let Some(p) = arguments.get(key).and_then(Value::as_str) {
                    push_unique(p);
                }
            }
        }
        _ => {}
    }
    out
}

/// Enforces Codex-style tamper protection for `.zenko/config.toml`, `.zenko/filters/`,
/// and sibling `.zenko/sessions/<other>/` folders on all file-mutating tool calls.
pub(crate) fn check_zenko_project_tamper_guard(
    workspace_dir: &Path,
    session_id: &str,
    tool_name: &str,
    arguments: &Value,
) -> Option<String> {
    for candidate in extract_mutating_target_paths(tool_name, arguments) {
        if let Some(err) = crate::zpowers::check_protected_project_zenko_write(
            workspace_dir,
            &candidate,
            Some(session_id),
        ) {
            return Some(err);
        }
    }
    None
}

fn append_schema_hint_if_validation_error(spec: &ToolSpec, out: &mut ToolOutput) {
    if out.is_error
        && is_argument_validation_error(&out.content)
        && !out.content.contains("Parameters:")
    {
        let schema_hint = format_compact_schema_hint(spec);
        if !schema_hint.is_empty() {
            if !out.content.ends_with('\n') {
                out.content.push('\n');
            }
            out.content.push_str(&schema_hint);
        }
    }
}

/// Stage 3 + 4: Execute `PreToolUse` hook, `ExecPolicy`, optional HITL approval, post-approval
/// deferred activation, and the tool implementation itself.
#[allow(clippy::too_many_arguments)]
async fn authorize_and_invoke(
    rt: &AgentRuntime,
    cfg: &ZenkoConfig,
    session_id: &str,
    effective_permission: PermissionMode,
    tool_ctx: &ToolContext,
    headless_no_wait: bool,
    skip_deferred_activation: bool,
    tool: &Arc<dyn Tool>,
    spec: &ToolSpec,
    tc: &ToolCall,
    args_preview: &str,
    cancel: &CancellationToken,
) -> Result<ToolOutput> {
    // Symbolic WorldState precondition gate: structurally prevents out-of-order calls on
    // tools declaring STRIPS/Horn preconditions before their prerequisite enablers succeed.
    let contract = tool.precondition_contract();
    if !contract.preconditions.is_empty() {
        let missing = rt.session_world_missing_preconditions(session_id, &contract.preconditions);
        if !missing.is_empty() {
            rt.record_security_audit(
                session_id,
                zenko_core::SecurityAuditEventKind::PreconditionBlocked,
                Some(&tc.name),
                format!("unmet preconditions: {}", missing.join(", ")),
                json!({ "missing": missing }),
            );
            return Ok(ToolOutput::err(format!(
                "Precondition(s) not yet satisfied for `{}`: [{}]. Run `{}` to discover the ready prerequisite enabler(s) first.",
                tc.name,
                missing.join(", "),
                zenko_core::TOOL_TOOL_SEARCH
            )));
        }
    }

    // Fine-grained value-level opaque IFC handle inspection (`$ref_N`, `$child_<role>_<N>`):
    // folds Confidentiality (join) and Integrity (meet) strictly along referenced argument handles.
    let (_, value_ifc_label, touched_ifc_handles) =
        rt.inspect_session_ifc_args(session_id, &tc.arguments);
    let effective_confidentiality = rt
        .session_confidentiality(session_id)
        .join(value_ifc_label.confidentiality);
    let effective_untrusted = rt.is_session_untrusted_tainted(session_id)
        || value_ifc_label.integrity < zenko_core::IntegrityTrustTier::Verified;

    // Built-in zero-subprocess secret-leak pre-write guard (`Minimal+`, blocking)
    let known_vault_secrets = rt.vault.all_values();
    if let Some(blocked) = crate::quality_hooks::check_pre_tool_secret_guard(
        &cfg.policy,
        &tc.name,
        &tc.arguments,
        &known_vault_secrets,
    ) {
        rt.record_security_audit(
            session_id,
            zenko_core::SecurityAuditEventKind::IfcBlocked,
            Some(&tc.name),
            "secret-leak pre-write guard blocked write",
            json!({ "guard": "pre_tool_secret_guard" }),
        );
        record_otlp_tool_span(
            rt,
            cfg,
            session_id,
            "zenko.ifc_block",
            &tc.name,
            0,
            true,
            Some("secret-leak pre-write guard"),
        );
        rt.emit(AgentEvent::OrchestratorUpdated {
            session_id: session_id.to_string(),
            stage: zenko_core::ORCH_STAGE_QUALITY_GATE.into(),
            tier: zenko_core::ExecutionTier::Standard,
            detail: format!("Secret-leak guard blocked `{}` write", tc.name),
            model: None,
        });
        return Ok(ToolOutput::err(blocked));
    }

    // 2D Product IFC (`ConfidentialityTier x UntrustedTaint` + value-level opaque handles):
    // hard-blocks literal secret exfiltration & Secret-handle egress, and escalates tainted calls.
    let ifc_verdict = zenko_core::evaluate_ifc_sink_policy(
        &tc.name,
        &tc.arguments,
        effective_confidentiality,
        effective_untrusted,
        &known_vault_secrets,
    );
    let mut ifc_requires_approval = false;
    // Value-level non-exfiltration invariant: a `$ref_N` / `$child_*` handle carrying Secret
    // confidentiality must NEVER flow into an outbound egress sink.
    if !touched_ifc_handles.is_empty()
        && value_ifc_label.confidentiality == zenko_core::ConfidentialityTier::Secret
        && !matches!(ifc_verdict, zenko_core::IfcSinkVerdict::Allow)
    {
        let reason = format!(
            "Value-level IFC blocked `{}`: opaque Secret handle(s) [{}] cannot flow into outbound egress.",
            tc.name,
            touched_ifc_handles.join(", ")
        );
        rt.record_security_audit(
            session_id,
            zenko_core::SecurityAuditEventKind::IfcBlocked,
            Some(&tc.name),
            &reason,
            json!({ "handles": touched_ifc_handles, "confidentiality": "secret" }),
        );
        record_otlp_tool_span(
            rt,
            cfg,
            session_id,
            "zenko.ifc_block",
            &tc.name,
            0,
            true,
            Some(&reason),
        );
        return Ok(ToolOutput::err(reason));
    }
    match ifc_verdict {
        zenko_core::IfcSinkVerdict::Deny(reason) => {
            rt.record_security_audit(
                session_id,
                zenko_core::SecurityAuditEventKind::IfcBlocked,
                Some(&tc.name),
                &reason,
                json!({ "handles": touched_ifc_handles }),
            );
            record_otlp_tool_span(
                rt,
                cfg,
                session_id,
                "zenko.ifc_block",
                &tc.name,
                0,
                true,
                Some(&reason),
            );
            rt.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.to_string(),
                stage: zenko_core::ORCH_STAGE_SECURITY_GUARD.into(),
                tier: zenko_core::ExecutionTier::Standard,
                detail: format!("2D IFC blocked `{}` outbound secret leak", tc.name),
                model: None,
            });
            return Ok(ToolOutput::err(reason));
        }
        zenko_core::IfcSinkVerdict::RequireApproval(reason) => {
            // Untrusted opaque handles always require explicit confirmation even if session-wide
            // tool approval was previously cached.
            let handle_forces_ask = !touched_ifc_handles.is_empty()
                && value_ifc_label.integrity < zenko_core::IntegrityTrustTier::Verified;
            if handle_forces_ask || !rt.is_session_ifc_tool_approved(session_id, &tc.name) {
                ifc_requires_approval = true;
                rt.emit(AgentEvent::OrchestratorUpdated {
                    session_id: session_id.to_string(),
                    stage: zenko_core::ORCH_STAGE_SECURITY_GUARD.into(),
                    tier: zenko_core::ExecutionTier::Standard,
                    detail: reason,
                    model: None,
                });
            }
        }
        zenko_core::IfcSinkVerdict::Allow => {}
    }

    // Memory & Wiki Anti-Poisoning Shield (`WriteChannel` taint gate + MIND injection defense):
    // hard-blocks secrets, stealth Unicode, Base64 smuggling, and compositional hijack payloads
    // on persistent memory/brain/wiki/OKF/KG/research writes, and escalates tainted-session writes.
    match zenko_core::evaluate_memory_write_policy(
        &tc.name,
        &tc.arguments,
        effective_untrusted,
        &known_vault_secrets,
    ) {
        zenko_core::IfcSinkVerdict::Deny(reason) => {
            rt.record_security_audit(
                session_id,
                zenko_core::SecurityAuditEventKind::MemoryShieldBlocked,
                Some(&tc.name),
                &reason,
                json!({}),
            );
            record_otlp_tool_span(
                rt,
                cfg,
                session_id,
                "zenko.ifc_block",
                &tc.name,
                0,
                true,
                Some(&reason),
            );
            rt.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.to_string(),
                stage: zenko_core::ORCH_STAGE_SECURITY_GUARD.into(),
                tier: zenko_core::ExecutionTier::Standard,
                detail: format!("Memory Anti-Poisoning Shield blocked `{}` write", tc.name),
                model: None,
            });
            return Ok(ToolOutput::err(reason));
        }
        zenko_core::IfcSinkVerdict::RequireApproval(reason) => {
            // Stage 1 (secrets) & Stage 2 (MIND prompt-injection / stealth Unicode / Base64)
            // already hard-denied above in ALL modes. For benign Stage-3 tainted-session writes
            // (e.g. `research_vault` saving internet research), honor `PermissionMode::Autonomous`
            // without interrupting the user while still auditing the event cleanly.
            let auto_allow_clean_write = effective_permission == PermissionMode::Autonomous
                || tc.name == zenko_core::TOOL_RESEARCH_VAULT
                || rt.is_session_ifc_tool_approved(session_id, &tc.name);
            if !auto_allow_clean_write {
                ifc_requires_approval = true;
                rt.emit(AgentEvent::OrchestratorUpdated {
                    session_id: session_id.to_string(),
                    stage: zenko_core::ORCH_STAGE_SECURITY_GUARD.into(),
                    tier: zenko_core::ExecutionTier::Standard,
                    detail: reason,
                    model: None,
                });
            }
        }
        zenko_core::IfcSinkVerdict::Allow => {}
    }

    let hook_res = run_hooks(
        &cfg.hooks,
        &cfg.policy,
        HookEvent::PreToolUse,
        Some(&tc.name),
        json!({ "session_id": session_id, "args": tc.arguments }),
    )
    .await;

    if let Err(blocked) = hook_res {
        return Ok(ToolOutput::err(format!(
            "Blocked by PreToolUse hook: {blocked}"
        )));
    }

    if let Some(tamper_err) =
        check_zenko_project_tamper_guard(&tool_ctx.workspace_dir, session_id, &tc.name, &tc.arguments)
    {
        return Ok(ToolOutput::err(tamper_err));
    }

    let allowed_set = rt.snapshot_always_allowed();
    let effective_risk = effective_tool_risk(spec, &tc.arguments);
    let read_script_body = || -> Option<String> {
        if tc.name == TOOL_SCRIPT_BLOCK
            && tc
                .arguments
                .get("action")
                .and_then(Value::as_str)
                .and_then(ScriptBlockAction::parse)
                == Some(ScriptBlockAction::Run)
            && let Some(block_name) = tc.arguments.get("name").and_then(Value::as_str)
        {
            zenko_tools::blocks::read_saved_script_body(&tool_ctx.hub_dir, block_name)
        } else {
            None
        }
    };
    let evaluate_effective_verdict = |policy_cfg: &zenko_core::PolicyConfig,
                                      script_body: Option<&str>|
     -> PolicyVerdict {
        let mut v = evaluate_policy(
            effective_permission,
            policy_cfg,
            spec,
            &tc.arguments,
            &allowed_set,
        );
        if let Some(body) = script_body {
            match evaluate_script_block_payload(effective_permission, policy_cfg, body) {
                PolicyVerdict::Deny(reason) => v = PolicyVerdict::Deny(reason),
                PolicyVerdict::AskUser if !matches!(v, PolicyVerdict::Deny(_)) => {
                    v = PolicyVerdict::AskUser;
                }
                _ => {}
            }
        }
        if ifc_requires_approval && !matches!(v, PolicyVerdict::Deny(_)) {
            v = PolicyVerdict::AskUser;
        }
        v
    };
    let initial_script_body = read_script_body();
    let verdict = evaluate_effective_verdict(&cfg.policy, initial_script_body.as_deref());

    let approved = match verdict {
        PolicyVerdict::Deny(reason) => {
            rt.record_security_audit(
                session_id,
                zenko_core::SecurityAuditEventKind::PolicyDenied,
                Some(&tc.name),
                &reason,
                json!({ "permission": effective_permission.as_str() }),
            );
            record_otlp_tool_span(
                rt,
                cfg,
                session_id,
                "zenko.policy_deny",
                &tc.name,
                0,
                true,
                Some(&reason),
            );
            return Ok(ToolOutput::err(format!("Denied by execpolicy: {reason}")));
        }
        PolicyVerdict::AskUser if headless_no_wait => {
            return Ok(ToolOutput::err(format!(
                "Tool `{}` requires approval in `{}` mode (headless run did not block). Re-run with `--mode autonomous` or approve via daemon/WebUI.",
                tc.name,
                effective_permission.as_str()
            )));
        }
        PolicyVerdict::AskUser => {
            let _ = run_hooks(
                &cfg.hooks,
                &cfg.policy,
                HookEvent::PermissionRequest,
                Some(&tc.name),
                json!({ "session_id": session_id, "args": tc.arguments }),
            )
            .await;
            let requested_args_hash = zenko_core::compute_tool_args_hash_with_payload(
                &tc.name,
                &tc.arguments,
                initial_script_body.as_deref(),
            );
            let signing_key = rt.approval_signing_key();
            let (approval_id, decision) = rt
                .request_hitl_approval(
                    session_id,
                    &tc.id,
                    &tc.name,
                    args_preview,
                    &requested_args_hash,
                    effective_risk,
                    cancel,
                )
                .await?;
            let ticket_mac = zenko_core::compute_approval_ticket_mac(
                &signing_key,
                &approval_id,
                session_id,
                &tc.name,
                &requested_args_hash,
            );
            rt.record_security_audit(
                session_id,
                zenko_core::SecurityAuditEventKind::ApprovalRequested,
                Some(&tc.name),
                args_preview,
                json!({ "approval_id": &approval_id, "risk": effective_risk.as_str() }),
            );
            match decision {
                ApprovalDecision::Approve | ApprovalDecision::AlwaysAllow => {
                    // Strict `Deny > Ask` dominance re-evaluation against live config & on-disk script
                    // so a policy escalation or script edit during the approval wait can NEVER bypass Deny.
                    let live_cfg = rt.config();
                    let live_script_body = read_script_body();
                    if let PolicyVerdict::Deny(reason) = evaluate_effective_verdict(
                        &live_cfg.policy,
                        live_script_body.as_deref(),
                    ) {
                        rt.record_security_audit(
                            session_id,
                            zenko_core::SecurityAuditEventKind::ApprovalRejected,
                            Some(&tc.name),
                            format!("Deny > Ask dominance: {reason}"),
                            json!({ "approval_id": &approval_id }),
                        );
                        return Ok(ToolOutput::err(format!(
                            "Denied by execpolicy after approval (`Deny > Ask` dominance): {reason}"
                        )));
                    }
                    // Cryptographic vault-signed + session-bound + TTL-enforced single-use ticket consumption:
                    // blocks TOCTOU argument/script tampering, cross-session hijack, expiry, and replay.
                    let live_args_hash = zenko_core::compute_tool_args_hash_with_payload(
                        &tc.name,
                        &tc.arguments,
                        live_script_body.as_deref(),
                    );
                    if !zenko_core::verify_approval_ticket_mac(
                        &signing_key,
                        &approval_id,
                        session_id,
                        &tc.name,
                        &live_args_hash,
                        &ticket_mac,
                    ) {
                        rt.record_security_audit(
                            session_id,
                            zenko_core::SecurityAuditEventKind::ApprovalRejected,
                            Some(&tc.name),
                            "HMAC capability MAC mismatch (TOCTOU blocked)",
                            json!({ "approval_id": &approval_id }),
                        );
                        return Ok(ToolOutput::err(
                            "Approval ticket rejected: live capability MAC diverged from approved commitment (TOCTOU blocked).",
                        ));
                    }
                    match rt.store.consume_approval_ticket_strict(
                        &approval_id,
                        session_id,
                        &tc.name,
                        &live_args_hash,
                        zenko_core::TOOL_APPROVAL_DEFAULT_TTL_SECS,
                    )? {
                        zenko_core::ApprovalConsumeOutcome::Consumed => {
                            rt.record_security_audit(
                                session_id,
                                zenko_core::SecurityAuditEventKind::ApprovalConsumed,
                                Some(&tc.name),
                                "single-use capability ticket verified & consumed",
                                json!({ "approval_id": &approval_id }),
                            );
                            true
                        }
                        zenko_core::ApprovalConsumeOutcome::AlreadyConsumed => {
                            rt.record_security_audit(
                                session_id,
                                zenko_core::SecurityAuditEventKind::ApprovalRejected,
                                Some(&tc.name),
                                "replay blocked (already consumed)",
                                json!({ "approval_id": &approval_id }),
                            );
                            return Ok(ToolOutput::err(
                                "Approval ticket rejected: single-use ticket already consumed (replay blocked).",
                            ));
                        }
                        zenko_core::ApprovalConsumeOutcome::SessionMismatch { .. } => {
                            rt.record_security_audit(
                                session_id,
                                zenko_core::SecurityAuditEventKind::ApprovalRejected,
                                Some(&tc.name),
                                "cross-session approval hijack blocked",
                                json!({ "approval_id": &approval_id }),
                            );
                            return Ok(ToolOutput::err(
                                "Approval ticket rejected: ticket belongs to a different session.",
                            ));
                        }
                        zenko_core::ApprovalConsumeOutcome::Expired { ttl_secs } => {
                            rt.record_security_audit(
                                session_id,
                                zenko_core::SecurityAuditEventKind::ApprovalRejected,
                                Some(&tc.name),
                                format!("approval ticket expired (ttl={ttl_secs}s)"),
                                json!({ "approval_id": &approval_id, "ttl_secs": ttl_secs }),
                            );
                            return Ok(ToolOutput::err(format!(
                                "Approval ticket rejected: ticket expired after {ttl_secs}s TTL."
                            )));
                        }
                        zenko_core::ApprovalConsumeOutcome::ArgumentMismatch { .. } => {
                            rt.record_security_audit(
                                session_id,
                                zenko_core::SecurityAuditEventKind::ApprovalRejected,
                                Some(&tc.name),
                                "argument/payload hash mismatch (TOCTOU blocked)",
                                json!({ "approval_id": &approval_id }),
                            );
                            return Ok(ToolOutput::err(
                                "Approval ticket rejected: live arguments/payload hash diverged from approved commitment (TOCTOU blocked).",
                            ));
                        }
                        zenko_core::ApprovalConsumeOutcome::ToolMismatch { .. } => {
                            rt.record_security_audit(
                                session_id,
                                zenko_core::SecurityAuditEventKind::ApprovalRejected,
                                Some(&tc.name),
                                "tool name mismatch",
                                json!({ "approval_id": &approval_id }),
                            );
                            return Ok(ToolOutput::err(
                                "Approval ticket rejected: tool name mismatch.",
                            ));
                        }
                        zenko_core::ApprovalConsumeOutcome::NotApproved(status) => {
                            rt.record_security_audit(
                                session_id,
                                zenko_core::SecurityAuditEventKind::ApprovalRejected,
                                Some(&tc.name),
                                format!("invalid ticket status `{}`", status.as_str()),
                                json!({ "approval_id": &approval_id }),
                            );
                            return Ok(ToolOutput::err(format!(
                                "Approval ticket rejected: ticket status is `{}`.",
                                status.as_str()
                            )));
                        }
                        zenko_core::ApprovalConsumeOutcome::NotFound => {
                            return Ok(ToolOutput::err(
                                "Approval ticket rejected: ticket not found.",
                            ));
                        }
                    }
                }
                ApprovalDecision::Deny => {
                    rt.record_security_audit(
                        session_id,
                        zenko_core::SecurityAuditEventKind::ApprovalRejected,
                        Some(&tc.name),
                        "user denied approval request",
                        json!({ "approval_id": &approval_id }),
                    );
                    false
                }
            }
        }
        PolicyVerdict::Allow => true,
    };

    if !approved {
        return Ok(ToolOutput::err(
            "Tool execution skipped (user denied or steered the turn with updated instructions).",
        ));
    }

    if !skip_deferred_activation {
        activate_deferred_if_needed(rt, session_id, &tc.name);
    }

    let scope_now = rt.effective_session_scope(session_id);
    let mut advise_note = None;
    match crate::shunt::evaluate_shunt_pre_tool(
        cfg,
        &tool_ctx.workspace_dir,
        &tool_ctx.hub_dir,
        &tool_ctx.data_dir,
        scope_now.active_model.as_deref(),
        scope_now.role_id.as_deref(),
        &tc.name,
        &tc.arguments,
    ) {
        crate::shunt::ShuntDecision::Redirect(outcome) => {
            rt.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.to_string(),
                stage: ORCH_STAGE_SHUNT.into(),
                tier: zenko_core::ExecutionTier::Standard,
                detail: format!(
                    "Shunt redirected `{}` ({}, {} lines): {} -> {} B (~{} tok saved)",
                    tc.name,
                    outcome.target_path,
                    outcome.total_lines,
                    outcome.original_bytes,
                    outcome.returned_bytes,
                    outcome.tokens_saved,
                ),
                model: scope_now.active_model.clone(),
            });
            return Ok(ToolOutput {
                content: outcome.content,
                is_error: false,
                diff: None,
                metadata: Some(json!({
                    SHUNT_META_KEY: {
                        SHUNT_META_FIELD_ACTION: ShuntActionKind::Redirect.as_str(),
                        SHUNT_META_FIELD_SOURCE_KIND: outcome.source_kind.as_str(),
                        "target_path": outcome.target_path,
                        "total_lines": outcome.total_lines,
                        "original_bytes": outcome.original_bytes,
                        "returned_bytes": outcome.returned_bytes,
                        SHUNT_META_FIELD_TOKENS_SAVED: outcome.tokens_saved,
                    }
                })),
            });
        }
        crate::shunt::ShuntDecision::Advise {
            target_path,
            source_kind,
            total_lines,
            note,
        } => {
            // Fall through into the unified `WriteEpochReadCache` + `tool.execute` + health path
            // below so `ShuntMode::Advise` never bypasses read caching or duplicates execution logic.
            advise_note = Some((target_path, source_kind, total_lines, note));
        }
        crate::shunt::ShuntDecision::PassThrough => {}
    }

    let vault_secrets = rt.vault.all_values();
    let cache_eligible = matches!(verdict, PolicyVerdict::Allow)
        && zenko_tools::WriteEpochReadCache::is_tool_allowlisted(&tc.name)
        && tool.concurrency_for_args(&tc.arguments) == zenko_core::ToolConcurrency::Shared
        && !rt.tool_health.is_circuit_open(&tc.name);
    let cache_epoch_snap = match cache_eligible {
        true => Some(rt.read_cache.current_epoch(session_id)),
        false => None,
    };
    let cache_key = match cache_eligible {
        true => Some(zenko_core::compute_tool_args_hash(&tc.name, &tc.arguments)),
        false => None,
    };
    let cached_hit = match (cache_key.as_deref(), cache_epoch_snap) {
        (Some(key), Some(epoch_snap)) => rt.read_cache.get(session_id, key, epoch_snap),
        _ => None,
    };
    if let Some(mut out) = cached_hit {
        if let Some((target_path, source_kind, total_lines, note)) = advise_note.take() {
            append_shunt_advise_note(&mut out, target_path, source_kind, total_lines, &note);
        }
        return Ok(out);
    }
    let cache_file_fp = match cache_eligible {
        true => resolve_cache_file_fingerprint(&tool_ctx.workspace_dir, &tc.name, &tc.arguments),
        false => None,
    };

    let tool_meta = tool.metadata();
    let router_timeout_secs = match tool_meta.long_running {
        true => zenko_core::TOOL_ROUTER_LONG_TIMEOUT_SECS,
        false => zenko_core::TOOL_ROUTER_STANDARD_TIMEOUT_SECS,
    };
    let exec_res = match tokio::time::timeout(
        std::time::Duration::from_secs(router_timeout_secs),
        tool.execute(tool_ctx, tc.arguments.clone(), cancel.clone()),
    )
    .await
    {
        Ok(res) => res,
        Err(_) => Err(ZenkoError::Tool(format!(
            "Tool `{}` exceeded router deadline ({router_timeout_secs}s).",
            tc.name
        ))),
    };

    match exec_res {
        Ok(mut out) => {
            // Only penalize `ToolHealthTracker` on `Ok(ToolOutput::err)` for external / network /
            // daemon / MCP tools — normal TDD `cargo test` exit codes or missing-file paths in
            // healthy local workspace tools must NOT open a tool circuit breaker!
            if !out.is_error || tool_meta.external_or_daemon {
                let health_rec = rt.tool_health.record_outcome(&tc.name, !out.is_error);
                let _ = rt.store.upsert_tool_health(&health_rec);
            }
            if !out.is_error
                && let (Some(key), Some(epoch_snap)) = (cache_key, cache_epoch_snap)
            {
                let contains_secret = vault_secrets
                    .iter()
                    .any(|s| s.len() >= 8 && out.content.contains(s.as_str()));
                if !contains_secret {
                    rt.read_cache.put_if_epoch_matches_with_fingerprint(
                        session_id,
                        key,
                        epoch_snap,
                        &out,
                        cache_file_fp,
                    );
                    if !args_reference_sensitive_path(&tc.arguments) {
                        rt.read_cache.remember_safe_args(
                            session_id,
                            &tc.name,
                            tc.arguments.clone(),
                        );
                    }
                }
            }
            append_schema_hint_if_validation_error(spec, &mut out);
            if let Some((target_path, source_kind, total_lines, note)) = advise_note {
                append_shunt_advise_note(&mut out, target_path, source_kind, total_lines, &note);
            }
            Ok(out)
        }
        Err(ZenkoError::Cancelled) => Err(ZenkoError::Cancelled),
        Err(err) => {
            let err_msg = err.to_string().to_ascii_lowercase();
            let is_arg_validation_err = zenko_core::TOOL_PARAM_ERROR_CUES
                .iter()
                .any(|cue| err_msg.contains(cue));
            if !is_arg_validation_err {
                let health_rec = rt.tool_health.record_outcome(&tc.name, false);
                let _ = rt.store.upsert_tool_health(&health_rec);
            }
            Ok(format_tool_error_with_schema(spec, err))
        }
    }
}

fn append_shunt_advise_note(
    out: &mut ToolOutput,
    target_path: String,
    source_kind: zenko_core::ShuntSourceKind,
    total_lines: usize,
    note: &str,
) {
    if out.is_error {
        return;
    }
    if !out.content.ends_with('\n') {
        out.content.push('\n');
    }
    out.content.push_str(note);
    let shunt_meta = json!({
        SHUNT_META_FIELD_ACTION: ShuntActionKind::Advise.as_str(),
        SHUNT_META_FIELD_SOURCE_KIND: source_kind.as_str(),
        "target_path": target_path,
        "total_lines": total_lines,
        SHUNT_META_FIELD_TOKENS_SAVED: 0,
    });
    out.metadata = match out.metadata.take() {
        Some(Value::Object(mut map)) => {
            map.insert(SHUNT_META_KEY.into(), shunt_meta);
            Some(Value::Object(map))
        }
        Some(other) => Some(json!({ "data": other, SHUNT_META_KEY: shunt_meta })),
        None => Some(json!({ SHUNT_META_KEY: shunt_meta })),
    };
}

/// Captures a lightweight `stat()` `FileFingerprint` for single-path workspace read tools
/// (`read_file`, `list_dir`, `lsp_tool`) so external hand-edits invalidate cache entries
/// immediately inside the TTL window even without a Zenko `write_epoch` bump.
fn resolve_cache_file_fingerprint(
    workspace_dir: &Path,
    tool_name: &str,
    args: &Value,
) -> Option<zenko_tools::FileFingerprint> {
    let canonical = zenko_core::resolve_tool_name_alias(tool_name);
    if !matches!(
        canonical,
        zenko_core::TOOL_READ_FILE | zenko_core::TOOL_LIST_DIR | zenko_core::TOOL_LSP
    ) {
        return None;
    }
    let raw_path = args
        .get("path")
        .or_else(|| args.get("file_path"))
        .or_else(|| args.get("dir"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|p| !p.is_empty())?;
    if raw_path.starts_with(ARTIFACT_PATH_PREFIX) || raw_path.starts_with(HUB_PATH_PREFIX) {
        return None;
    }
    let candidate = match Path::new(raw_path).is_absolute() {
        true => PathBuf::from(raw_path),
        false => workspace_dir.join(raw_path),
    };
    zenko_tools::FileFingerprint::capture(&candidate)
}

/// Returns `true` if any path-like parameter in `args` targets sensitive credential material.
fn args_reference_sensitive_path(args: &Value) -> bool {
    zenko_core::TOOL_RESOURCE_PATH_ARG_KEYS
        .iter()
        .filter_map(|k| args.get(*k).and_then(Value::as_str))
        .any(zenko_core::is_sensitive_confidential_path)
}

/// Declarative default zero-side-effect read-only arguments for Markov speculative prefetch
/// when no prior session invocation args have been remembered yet.
fn default_speculative_args_for_tool(tool_name: &str) -> Option<Value> {
    let canonical = zenko_core::resolve_tool_name_alias(tool_name);
    zenko_core::TOOL_PREFETCH_DEFAULT_SAFE_ARGS
        .iter()
        .find_map(|&(tool, args_json)| {
            (tool == canonical)
                .then(|| serde_json::from_str::<Value>(args_json).ok())
                .flatten()
        })
}

/// Enforces the strict 6-point Speculative Read-Only Prefetch safety invariant:
/// 1. Tool is on the deterministic workspace read-only `WriteEpochReadCache` allowlist.
/// 2. `concurrency_for_args == Shared` (read-only & idempotent).
/// 3. `spec.risk == RiskLevel::Safe` (never destructive / dangerous).
/// 4. Arguments do NOT reference Secret-tier confidential paths.
/// 5. Tool circuit breaker is closed (`!is_circuit_open`).
/// 6. Both `ExecPolicy` (`PolicyVerdict::Allow`) AND session `MiniScope` unconditionally permit it.
pub(crate) fn is_speculatively_safe_prefetch(
    rt: &AgentRuntime,
    cfg: &ZenkoConfig,
    session_id: &str,
    permission: PermissionMode,
    tool: &dyn zenko_core::Tool,
    spec: &ToolSpec,
    args: &Value,
) -> bool {
    if !zenko_tools::WriteEpochReadCache::is_tool_allowlisted(&spec.name) {
        return false;
    }
    if tool.concurrency_for_args(args) != zenko_core::ToolConcurrency::Shared {
        return false;
    }
    if spec.risk != zenko_core::RiskLevel::Safe {
        return false;
    }
    if args_reference_sensitive_path(args) {
        return false;
    }
    if rt.tool_health.is_circuit_open(&spec.name) {
        return false;
    }
    let scope = rt.effective_session_scope(session_id);
    if scope.permits_invocation(&spec.name, args).is_err() {
        return false;
    }
    let always = rt.snapshot_always_allowed();
    matches!(
        evaluate_policy(permission, &cfg.policy, spec, args, &always),
        PolicyVerdict::Allow
    )
}

/// Records a GenAI/tool span into the runtime's zero-dependency OTLP collector and triggers
/// non-blocking background auto-flush when the configured batch threshold is reached.
#[allow(clippy::too_many_arguments)]
fn record_otlp_tool_span(
    rt: &AgentRuntime,
    cfg: &ZenkoConfig,
    session_id: &str,
    span_name: &str,
    tool_name: &str,
    duration_ms: u64,
    is_error: bool,
    detail: Option<&str>,
) {
    let mut attrs = std::collections::BTreeMap::new();
    attrs.insert(
        "gen_ai.tool.name".into(),
        zenko_core::OtelAttrValue::Str(tool_name.to_string()),
    );
    attrs.insert(
        "zenko.session.id".into(),
        zenko_core::OtelAttrValue::Str(session_id.to_string()),
    );
    attrs.insert(
        "zenko.duration_ms".into(),
        zenko_core::OtelAttrValue::Int(duration_ms.min(i64::MAX as u64) as i64),
    );
    attrs.insert(
        "zenko.is_error".into(),
        zenko_core::OtelAttrValue::Bool(is_error),
    );
    if let Some(d) = detail.map(str::trim).filter(|s| !s.is_empty()) {
        attrs.insert(
            "zenko.detail".into(),
            zenko_core::OtelAttrValue::Str(truncate_preview(d, 200)),
        );
    }
    let status = match is_error {
        true => zenko_core::OtelStatusCode::Error,
        false => zenko_core::OtelStatusCode::Ok,
    };
    rt.otlp.record_span(
        span_name,
        duration_ms,
        None,
        attrs,
        status,
        is_error
            .then(|| detail.map(|d| truncate_preview(d, 160)))
            .flatten(),
    );
    rt.maybe_spawn_otlp_auto_flush(cfg);
}

/// Pure-Rust zero-regex extractor that harvests up to `TOOL_PREFETCH_MAX_EXTRACTED_PATHS`
/// verified, non-sensitive, existing workspace-relative file paths from `code_search`,
/// `glob_find`, or `list_dir` output for path-aware Markov speculative `read_file` prefetching.
pub(crate) fn extract_prefetch_paths_from_search_output(
    completed_tool: &str,
    output: &str,
    workspace_dir: &Path,
) -> Vec<String> {
    let canonical = resolve_tool_name_alias(completed_tool);
    if !matches!(
        canonical,
        TOOL_CODE_SEARCH | zenko_core::TOOL_GLOB_FIND | zenko_core::TOOL_LIST_DIR
    ) {
        return Vec::new();
    }
    let max_paths = zenko_core::TOOL_PREFETCH_MAX_EXTRACTED_PATHS;
    let mut out = Vec::with_capacity(max_paths);
    let mut seen: BTreeSet<String> = BTreeSet::new();

    for raw_line in output.lines().take(80) {
        if out.len() >= max_paths {
            break;
        }
        let line = raw_line.trim();
        if line.is_empty()
            || line.starts_with("---")
            || line.starts_with("Matches")
            || line.starts_with("Matched ")
            || line.starts_with("Found ")
            || line.starts_with("No ")
            || line.starts_with('[') && !line.starts_with("[file]")
        {
            continue;
        }
        let stripped = line
            .strip_prefix("[file]")
            .or_else(|| line.strip_prefix("- "))
            .or_else(|| line.strip_prefix("* "))
            .unwrap_or(line)
            .trim();
        // Extract path candidate before `:line:col` (`code_search`) or trailing size metadata.
        let token = match stripped.split_once(':') {
            Some((lhs, rhs))
                if rhs
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_digit()) =>
            {
                lhs
            }
            _ => stripped.split_whitespace().next().unwrap_or(""),
        };
        let clean = token
            .trim_matches(|c| matches!(c, '`' | '"' | '\'' | ',' | ';'))
            .trim_start_matches("./");
        if clean.is_empty()
            || clean.starts_with('/')
            || clean.starts_with(HUB_PATH_PREFIX)
            || clean.starts_with(ARTIFACT_PATH_PREFIX)
            || clean.split('/').any(|seg| seg == "..")
            || zenko_core::is_sensitive_confidential_path(clean)
        {
            continue;
        }
        if workspace_dir.join(clean).is_file() && seen.insert(clean.to_string()) {
            out.push(clean.to_string());
        }
    }
    out
}

/// Non-blocking cross-turn Path-Aware Markov speculative read-only prefetch driver:
/// Predicts likely next workspace read-only tools from `ToolTransitionGraph::top_successors`,
/// extracts freshly discovered workspace file paths from `code_search`/`glob_find`/`list_dir`
/// outputs when prefetching `read_file`, verifies all 6 safety invariants, snapshots
/// `write_epoch` + `FileFingerprint`, and warms `WriteEpochReadCache` in bounded background
/// Tokio tasks (auto-discarded on any concurrent write).
fn maybe_spawn_markov_speculative_prefetch(
    rt: &AgentRuntime,
    cfg: &ZenkoConfig,
    session_id: &str,
    permission: PermissionMode,
    tool_ctx: &ToolContext,
    completed_tool: &str,
    completed_output: &str,
) {
    let Ok(handle) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let successors = rt
        .tool_graph
        .top_successors(completed_tool, zenko_core::TOOL_PREFETCH_MAX_CANDIDATES);
    if successors.is_empty() {
        return;
    }
    let vault_secrets = rt.vault.all_values();

    for (succ_name, prior) in successors {
        if prior < zenko_core::TOOL_PREFETCH_MIN_MARKOV_PRIOR {
            continue;
        }
        let Some(succ_tool) = rt.tools.get(&succ_name) else {
            continue;
        };
        let candidate_args_list: Vec<Value> = match succ_name.as_str() == TOOL_READ_FILE {
            true => {
                let discovered = extract_prefetch_paths_from_search_output(
                    completed_tool,
                    completed_output,
                    &tool_ctx.workspace_dir,
                );
                match discovered.is_empty() {
                    false => discovered
                        .into_iter()
                        .map(|path| json!({ "path": path }))
                        .collect(),
                    true => rt
                        .read_cache
                        .last_safe_args(session_id, &succ_name)
                        .or_else(|| default_speculative_args_for_tool(&succ_name))
                        .into_iter()
                        .collect(),
                }
            }
            false => rt
                .read_cache
                .last_safe_args(session_id, &succ_name)
                .or_else(|| default_speculative_args_for_tool(&succ_name))
                .into_iter()
                .collect(),
        };
        let succ_spec = succ_tool.spec();
        for pred_args in candidate_args_list {
            if !is_speculatively_safe_prefetch(
                rt,
                cfg,
                session_id,
                permission,
                succ_tool.as_ref(),
                &succ_spec,
                &pred_args,
            ) {
                rt.read_cache.record_speculative_rejected_unsafe();
                continue;
            }
            let args_hash = zenko_core::compute_tool_args_hash(&succ_spec.name, &pred_args);
            let epoch_snap = rt.read_cache.current_epoch(session_id);
            if rt.read_cache.has_fresh(session_id, &args_hash, epoch_snap) {
                continue;
            }
            let Some(slot_guard) = rt.read_cache.try_acquire_prefetch_slot(session_id) else {
                return;
            };
            let fp =
                resolve_cache_file_fingerprint(&tool_ctx.workspace_dir, &succ_spec.name, &pred_args);
            let cache = rt.read_cache.clone();
            let ctx_clone = tool_ctx.clone();
            let sid = session_id.to_string();
            let secrets = vault_secrets.clone();
            let tool_clone = succ_tool.clone();
            handle.spawn(async move {
                let _slot = slot_guard;
                let cancel = CancellationToken::new();
                let res = tokio::time::timeout(
                    std::time::Duration::from_secs(zenko_core::TOOL_PREFETCH_TIMEOUT_SECS),
                    tool_clone.execute(&ctx_clone, pred_args, cancel),
                )
                .await;
                if let Ok(Ok(out)) = res
                    && !out.is_error
                    && !zenko_core::contains_high_confidence_secret(&out.content, &secrets)
                {
                    cache.put_speculative_if_epoch_matches_with_fingerprint(
                        &sid,
                        args_hash,
                        epoch_snap,
                        &out,
                        fp,
                    );
                }
            });
        }
    }
}

/// Deterministically extracts workspace-relative paths modified by `write_file`, `hash_edit`,
/// `apply_patch` (single-file, structured `files[]`, Codex `patch`), or `lsp_tool(rename)`
/// for warm LSP Diagnostics-on-Edit (zero regex).
pub(crate) fn extract_edited_rel_paths(
    tool_name: &str,
    args: &Value,
    metadata: Option<&Value>,
) -> Vec<String> {
    let mut out = Vec::new();
    let mut push_unique = |raw: &str| {
        let trimmed = raw.trim();
        if !trimmed.is_empty()
            && !trimmed.starts_with(HUB_PATH_PREFIX)
            && !out.iter().any(|existing| existing == trimmed)
        {
            out.push(trimmed.to_string());
        }
    };

    if let Some(arr) = metadata
        .and_then(|m| m.get("edited_files"))
        .and_then(Value::as_array)
    {
        for item in arr {
            if let Some(p) = item.as_str() {
                push_unique(p);
            }
        }
    }

    match tool_name {
        TOOL_WRITE_FILE | TOOL_HASH_EDIT | TOOL_APPLY_PATCH => {
            if let Some(p) = args.get("path").and_then(Value::as_str) {
                push_unique(p);
            }
            if tool_name == TOOL_APPLY_PATCH {
                if let Some(files) = args.get("files").and_then(Value::as_array) {
                    for item in files {
                        if let Some(p) = item
                            .get("move_to")
                            .or_else(|| item.get("path"))
                            .and_then(Value::as_str)
                        {
                            push_unique(p);
                        }
                    }
                }
                if let Some(patch) = args.get("patch").and_then(Value::as_str) {
                    for line in patch.lines() {
                        let trimmed = line.trim();
                        let rel = trimmed
                            .strip_prefix(CODEX_PATCH_UPDATE_FILE)
                            .or_else(|| trimmed.strip_prefix(CODEX_PATCH_ADD_FILE))
                            .or_else(|| trimmed.strip_prefix(CODEX_PATCH_MOVE_TO));
                        if let Some(p) = rel {
                            push_unique(p);
                        }
                    }
                }
            }
        }
        _ => {}
    }
    out
}

/// Extracts workspace-relative file paths read or edited by `read_file`, `write_file`,
/// `hash_edit`, or `apply_patch` (strictly skipping `artifact:` and `hub:` handles)
/// so JIT hierarchical DOX / `AGENTS.md` ancestor rules can be injected on first access.
pub(crate) fn extract_touched_rel_paths(
    tool_name: &str,
    args: &Value,
    metadata: Option<&Value>,
) -> Vec<String> {
    match tool_name {
        TOOL_READ_FILE => args
            .get("path")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|p| {
                !p.is_empty()
                    && !p.starts_with(ARTIFACT_PATH_PREFIX)
                    && !p.starts_with(HUB_PATH_PREFIX)
            })
            .map(|p| vec![p.to_string()])
            .unwrap_or_default(),
        TOOL_WRITE_FILE | TOOL_HASH_EDIT | TOOL_APPLY_PATCH => {
            extract_edited_rel_paths(tool_name, args, metadata)
        }
        _ => Vec::new(),
    }
}

/// Walks ancestor directories of `touched_rel_paths` strictly below `workspace_dir` (never
/// re-injecting root docs already frozen in Tier 1), discovering nested `REPO_RULE_FILES`
/// ordered outer-to-inner (`parent/AGENTS.md` before `parent/child/AGENTS.md`) and skipping
/// self-reads when the caller directly opened that rule file.
pub(crate) fn discover_ancestor_scoped_rules(
    workspace_dir: &Path,
    touched_rel_paths: &[String],
) -> Vec<(String, PathBuf)> {
    let canon_ws = std::fs::canonicalize(workspace_dir).unwrap_or_else(|_| workspace_dir.to_path_buf());
    let mut found: Vec<(String, PathBuf)> = Vec::new();
    let mut seen_rel: BTreeSet<String> = BTreeSet::new();

    for raw_rel in touched_rel_paths {
        let candidate = match Path::new(raw_rel).is_absolute() {
            true => PathBuf::from(raw_rel),
            false => workspace_dir.join(raw_rel),
        };
        let parent_dir = match candidate.is_dir() {
            true => candidate.clone(),
            false => match candidate.parent() {
                Some(p) => p.to_path_buf(),
                None => continue,
            },
        };
        let canon_dir = std::fs::canonicalize(&parent_dir).unwrap_or(parent_dir);
        if !canon_dir.starts_with(&canon_ws) || canon_dir == canon_ws {
            continue;
        }
        let touched_norm = std::fs::canonicalize(&candidate)
            .ok()
            .and_then(|c| c.strip_prefix(&canon_ws).ok().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from(raw_rel))
            .to_string_lossy()
            .replace('\\', "/");

        let mut dirs: Vec<PathBuf> = Vec::new();
        let mut cursor = canon_dir.as_path();
        while cursor != canon_ws && cursor.starts_with(&canon_ws) {
            dirs.push(cursor.to_path_buf());
            let Some(next) = cursor.parent() else {
                break;
            };
            cursor = next;
        }
        dirs.reverse();

        for dir in dirs {
            for filename in REPO_RULE_FILES {
                let doc_path = dir.join(filename);
                if !doc_path.is_file() {
                    continue;
                }
                let Ok(rel) = doc_path.strip_prefix(&canon_ws) else {
                    continue;
                };
                let rel_posix = rel.to_string_lossy().replace('\\', "/");
                if rel_posix == touched_norm {
                    continue;
                }
                if seen_rel.insert(rel_posix.clone()) {
                    found.push((rel_posix, doc_path));
                }
            }
        }
    }

    found
}

fn read_capped_scoped_rule(path: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    Some(match trimmed.len() <= DOX_MAX_SCOPED_RULE_BYTES {
        true => trimmed.to_string(),
        false => {
            let cut = trimmed.floor_char_boundary(DOX_MAX_SCOPED_RULE_BYTES);
            format!(
                "{}\n... [truncated at {} KiB scoped-rule cap]",
                &trimmed[..cut],
                DOX_MAX_SCOPED_RULE_BYTES / 1024
            )
        }
    })
}

/// Full 5-stage `ToolRouter` dispatch pipeline with single-pass `invoke_tool` proxy unwrapping,
/// preserved pre-coercion telemetry, and KV-cache-safe deferred-activation control.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn dispatch_tool_call_with_options(
    rt: &AgentRuntime,
    cfg: &ZenkoConfig,
    session_id: &str,
    effective_permission: PermissionMode,
    tool_ctx: &ToolContext,
    headless_no_wait: bool,
    mut tc: ToolCall,
    opts: DispatchOptions,
    cancel: &CancellationToken,
) -> Result<ExecutedToolCall> {
    if cancel.is_cancelled() {
        return Err(ZenkoError::Cancelled);
    }

    let start_ts = Instant::now();

    // Normalize common LLM tool-name aliases & backward-compatible action shims
    // (`bash_exec` -> `shell_exec`, `job_stop` -> `job_tool(action="stop")`, etc.) strictly
    // BEFORE ExecPolicy, HITL approval, and sandbox gates so no security check is ever bypassed.
    let canonical = zenko_core::resolve_tool_alias_and_shim(&tc.name, &mut tc.arguments).to_string();
    if canonical != tc.name {
        tc.name = canonical;
    }

    let mut was_coerced = opts.pre_coerced;
    let mut via_invoke_proxy = false;
    let mut outer_invoke_args: Option<Value> = None;

    // Single-pass `invoke_tool` unwrapping: execute deferred/MCP target directly through the
    // 5-stage pipeline ONCE (single SSE pair, single hook/dedup/spill pass, zero deferred
    // activation so top-level `tools[]` stays 100% KV-cache-frozen) while returning
    // `ExecutedToolCall.tool_name = "invoke_tool"` for SQLite/turn/guard compatibility.
    if tc.name == TOOL_INVOKE_TOOL
        && let Some(proxy_tool) = rt.tools.get(TOOL_INVOKE_TOOL)
    {
        let proxy_spec = proxy_tool.spec();
        if !opts.pre_coerced {
            let (coerced_outer, outer_changed) =
                coerce_and_repair_args_tracked(tc.arguments, &proxy_spec.parameters);
            tc.arguments = coerced_outer;
            was_coerced |= outer_changed;
        }
        let outer_preview = format_prioritized_args_preview(&tc.arguments, 320);
        if let Some(raw_err) = diagnose_unrecovered_raw_args(TOOL_INVOKE_TOOL, &tc.arguments) {
            if !opts.suppress_events {
                rt.emit(AgentEvent::ToolCallStarted {
                    session_id: session_id.to_string(),
                    call_id: tc.id.clone(),
                    tool_name: tc.name.clone(),
                    args_preview: outer_preview,
                    risk: proxy_spec.risk,
                });
            }
            let output = ToolOutput::err(raw_err);
            let duration_ms = start_ts.elapsed().as_millis() as u64;
            if !opts.suppress_events {
                rt.emit(AgentEvent::ToolCallFinished {
                    session_id: session_id.to_string(),
                    call_id: tc.id.clone(),
                    tool_name: tc.name.clone(),
                    is_error: true,
                    output_preview: truncate_preview(&output.content, 240),
                    diff: None,
                    duration_ms,
                });
            }
            return Ok(ExecutedToolCall {
                tool_call_id: tc.id,
                tool_name: tc.name,
                arguments: tc.arguments,
                output,
                duration_ms,
                was_coerced: true,
                via_invoke_proxy: false,
            });
        }
        match unwrap_invoke_proxy_args(&tc.arguments) {
            Ok((target_name, mut target_args)) => {
                let shimmed_target =
                    zenko_core::resolve_tool_alias_and_shim(&target_name, &mut target_args)
                        .to_string();
                outer_invoke_args = Some(tc.arguments);
                via_invoke_proxy = true;
                tc.name = shimmed_target;
                tc.arguments = target_args;
            }
            Err(err_msg) => {
                if !opts.suppress_events {
                    rt.emit(AgentEvent::ToolCallStarted {
                        session_id: session_id.to_string(),
                        call_id: tc.id.clone(),
                        tool_name: tc.name.clone(),
                        args_preview: outer_preview,
                        risk: proxy_spec.risk,
                    });
                }
                let output = match err_msg == "missing `tool` name" {
                    true => format_tool_error_with_schema(&proxy_spec, ZenkoError::Tool(err_msg)),
                    false => ToolOutput::err(err_msg),
                };
                let duration_ms = start_ts.elapsed().as_millis() as u64;
                if !opts.suppress_events {
                    rt.emit(AgentEvent::ToolCallFinished {
                        session_id: session_id.to_string(),
                        call_id: tc.id.clone(),
                        tool_name: tc.name.clone(),
                        is_error: true,
                        output_preview: truncate_preview(&output.content, 240),
                        diff: None,
                        duration_ms,
                    });
                }
                return Ok(ExecutedToolCall {
                    tool_call_id: tc.id,
                    tool_name: tc.name,
                    arguments: tc.arguments,
                    output,
                    duration_ms,
                    was_coerced,
                    via_invoke_proxy: false,
                });
            }
        }
    }

    let finalize_result = |call_id: String,
                           eff_name: String,
                           eff_args: Value,
                           outer_args: Option<Value>,
                           output: ToolOutput,
                           duration_ms: u64,
                           coerced: bool| {
        match (via_invoke_proxy, outer_args) {
            (true, Some(mut outer)) => {
                if let Some(obj) = outer.as_object_mut() {
                    obj.insert("args".into(), eff_args);
                }
                ExecutedToolCall {
                    tool_call_id: call_id,
                    tool_name: TOOL_INVOKE_TOOL.to_string(),
                    arguments: outer,
                    output,
                    duration_ms,
                    was_coerced: coerced,
                    via_invoke_proxy: true,
                }
            }
            _ => ExecutedToolCall {
                tool_call_id: call_id,
                tool_name: eff_name,
                arguments: eff_args,
                output,
                duration_ms,
                was_coerced: coerced,
                via_invoke_proxy: false,
            },
        }
    };

    // Stage 1: Resolve tool & dynamic availability gate (with zero-retry unambiguous SLM name heal).
    let (tool, name_healed) = match resolve_tool_for_session(rt, session_id, &mut tc) {
        Ok(pair) => pair,
        Err(output) => {
            return Ok(finalize_result(
                tc.id,
                tc.name,
                tc.arguments,
                outer_invoke_args,
                output,
                0,
                was_coerced,
            ));
        }
    };
    was_coerced |= name_healed;

    // Stage 2: Schema-guided zero-regex argument coercion & priority-ordered preview.
    let spec = tool.spec();
    let is_read_only_tool = tool.concurrency() == ToolConcurrency::Shared;
    if !opts.pre_coerced || via_invoke_proxy || name_healed {
        let (coerced_args, inner_coerced) =
            zenko_tools::coerce::coerce_and_repair_args_for_tool(
                tc.arguments,
                &spec.parameters,
                is_read_only_tool,
            );
        tc.arguments = coerced_args;
        was_coerced |= inner_coerced;
    }
    let effective_risk = effective_tool_risk(&spec, &tc.arguments);
    let args_preview = format_prioritized_args_preview(&tc.arguments, 320);

    // Enforce session role / read-only scope on the unwrapped target AFTER coercion
    // (defeats CWE-180 validate-before-canonicalize for stringified JSON `args`).
    if via_invoke_proxy
        && let Err(denied) = rt
            .effective_session_scope(session_id)
            .permits_invocation(&tc.name, &tc.arguments)
    {
        if !opts.suppress_events {
            rt.emit(AgentEvent::ToolCallStarted {
                session_id: session_id.to_string(),
                call_id: tc.id.clone(),
                tool_name: tc.name.clone(),
                args_preview,
                risk: effective_risk,
            });
        }
        let output = ToolOutput::err(denied);
        let duration_ms = start_ts.elapsed().as_millis() as u64;
        if !opts.suppress_events {
            rt.emit(AgentEvent::ToolCallFinished {
                session_id: session_id.to_string(),
                call_id: tc.id.clone(),
                tool_name: tc.name.clone(),
                is_error: true,
                output_preview: truncate_preview(&output.content, 240),
                diff: None,
                duration_ms,
            });
        }
        return Ok(finalize_result(
            tc.id,
            tc.name,
            tc.arguments,
            outer_invoke_args,
            output,
            duration_ms,
            was_coerced,
        ));
    }

    // Reject unrecovered malformed/truncated JSON payloads (`{"_raw": "..."}`) cleanly BEFORE
    // ExecPolicy, HITL approval, or tool execution so the model gets an exact diagnostic instead
    // of a misleading `missing <field>` error that triggers blind retries.
    if let Some(raw_err) = diagnose_unrecovered_raw_args(&tc.name, &tc.arguments) {
        if !opts.suppress_events {
            rt.emit(AgentEvent::ToolCallStarted {
                session_id: session_id.to_string(),
                call_id: tc.id.clone(),
                tool_name: tc.name.clone(),
                args_preview,
                risk: effective_risk,
            });
        }
        let output = ToolOutput::err(raw_err);
        let duration_ms = start_ts.elapsed().as_millis() as u64;
        if !opts.suppress_events {
            rt.emit(AgentEvent::ToolCallFinished {
                session_id: session_id.to_string(),
                call_id: tc.id.clone(),
                tool_name: tc.name.clone(),
                is_error: true,
                output_preview: truncate_preview(&output.content, 240),
                diff: None,
                duration_ms,
            });
        }
        return Ok(finalize_result(
            tc.id,
            tc.name,
            tc.arguments,
            outer_invoke_args,
            output,
            duration_ms,
            true,
        ));
    }

    // Stage 2.5: Pre-execution strict JSON Schema validation (catches missing required params,
    // type/enum mismatches, and misspelled unknown keys BEFORE HITL approvals or tool execution).
    if let Err(schema_err) = zenko_tools::coerce::validate_tool_arguments_for_invocation(
        &spec,
        &tc.arguments,
        via_invoke_proxy,
    ) {
        if !opts.suppress_events {
            rt.emit(AgentEvent::ToolCallStarted {
                session_id: session_id.to_string(),
                call_id: tc.id.clone(),
                tool_name: tc.name.clone(),
                args_preview,
                risk: effective_risk,
            });
        }
        let output = ToolOutput::err(schema_err);
        let duration_ms = start_ts.elapsed().as_millis() as u64;
        if !opts.suppress_events {
            rt.emit(AgentEvent::ToolCallFinished {
                session_id: session_id.to_string(),
                call_id: tc.id.clone(),
                tool_name: tc.name.clone(),
                is_error: true,
                output_preview: truncate_preview(&output.content, 240),
                diff: None,
                duration_ms,
            });
        }
        return Ok(finalize_result(
            tc.id,
            tc.name,
            tc.arguments,
            outer_invoke_args,
            output,
            duration_ms,
            was_coerced,
        ));
    }

    let _active_tool_guard =
        ActiveToolGuard::enter(rt.session_control(session_id), tc.name.clone());
    // Ensure composite proxies (`invoke_tool`, `batch_tools`) inherit the strictest effective
    // permission even when `dispatch_tool_call` is invoked directly outside a full turn wrapper.
    let current_scope = rt.effective_session_scope(session_id);
    let strictest_perm = PermissionMode::strictest(current_scope.permission, effective_permission);
    let _tightened_scope = match strictest_perm != current_scope.permission {
        true => {
            let mut next_scope = current_scope;
            next_scope.permission = strictest_perm;
            if strictest_perm == PermissionMode::Plan {
                next_scope.availability.read_only = true;
            }
            Some(ActiveSessionScopeGuard::enter(
                rt.session_control(session_id),
                next_scope,
            ))
        }
        false => None,
    };
    if !opts.suppress_events {
        rt.emit(AgentEvent::ToolCallStarted {
            session_id: session_id.to_string(),
            call_id: tc.id.clone(),
            tool_name: tc.name.clone(),
            args_preview: args_preview.clone(),
            risk: effective_risk,
        });
    }

    // Stage 3 & 4: PreToolUse hook, ExecPolicy, HITL approval, deferred activation, execution.
    // Boxed on the heap so the inner tool-invocation future never stacks inline inside the
    // outer router/turn futures on Tokio worker threads.
    let mut tool_output = Box::pin(authorize_and_invoke(
        rt,
        cfg,
        session_id,
        effective_permission,
        tool_ctx,
        headless_no_wait,
        opts.skip_deferred_activation || via_invoke_proxy,
        &tool,
        &spec,
        &tc,
        &args_preview,
        cancel,
    ))
    .await?;

    // Stage 5: Post-execution enrichers (mutation watermark, warm LSP diagnostics, Read-Less + CCR, artifact spill, telemetry).
    let is_shunt_redirected = tool_output
        .metadata
        .as_ref()
        .and_then(|m| m.get(SHUNT_META_KEY))
        .and_then(|s| s.get(SHUNT_META_FIELD_ACTION))
        .and_then(Value::as_str)
        == Some(ShuntActionKind::Redirect.as_str());
    let mutated_workspace = !tool_output.is_error
        && !is_shunt_redirected
        && (MUTATING_FILE_TOOLS.contains(&tc.name.as_str())
            || (tc.name == TOOL_GIT && is_git_tool_args_mutating(&tc.arguments))
            || (tc.name == TOOL_LSP && is_lsp_tool_args_mutating(&tc.arguments))
            || (tc.name == TOOL_PROJECT_BRAIN && is_brain_tool_args_mutating(&tc.arguments))
            || (tc.name == zenko_core::TOOL_KNOWLEDGE_CATALOG
                && zenko_core::is_okf_tool_args_mutating(&tc.arguments))
            || (tc.name == zenko_core::TOOL_CODE_REFACTOR
                && zenko_core::is_code_refactor_args_mutating(&tc.arguments))
            || (tc.name == TOOL_SCRIPT_BLOCK
                && tc
                    .arguments
                    .get("action")
                    .and_then(Value::as_str)
                    .and_then(ScriptBlockAction::parse)
                    == Some(ScriptBlockAction::Run))
            || tc.name == TOOL_SHELL_EXEC);
    if mutated_workspace {
        rt.record_workspace_mutation();
        rt.read_cache.bump_write_epoch(session_id);
        for p in extract_mutating_target_paths(&tc.name, &tc.arguments) {
            rt.prefix_cache
                .invalidate_file(session_id, &tool_ctx.workspace_dir, &p);
        }
    } else if !is_shunt_redirected
        && tool.concurrency_for_args(&tc.arguments) != zenko_core::ToolConcurrency::Shared
    {
        // Any non-Shared execution (e.g. write/mutating tool even on partial error) bumps
        // write_epoch in O(1) so subsequent reads never observe stale pre-call state.
        rt.read_cache.bump_write_epoch(session_id);
    }

    // Automatic cryptographic `PoEM` receipt issuance for verified exit-0 verification runs.
    if !tool_output.is_error
        && tc.name == TOOL_SHELL_EXEC
        && let Some(cmd) = tc.arguments.get("command").and_then(Value::as_str)
        && zenko_core::is_verification_shell_command(cmd)
        && let Ok(receipt) = rt.store.issue_and_store_execution_receipt(
            session_id,
            &tc.name,
            cmd,
            &tool_output.content,
            0,
        )
    {
        match tool_output.metadata.as_mut() {
            Some(Value::Object(map)) => {
                map.insert("poem_receipt_id".into(), Value::String(receipt.id));
            }
            None => {
                tool_output.metadata = Some(json!({ "poem_receipt_id": receipt.id }));
            }
            _ => {}
        }
    }

    // Apply STRIPS/Horn post-execution `WorldState` effects on success so downstream locked
    // tools unlock automatically on the next turn.
    if !tool_output.is_error {
        let contract = rt.tools.precondition_contract(&tc.name);
        if !contract.add_effects.is_empty() || !contract.del_effects.is_empty() {
            rt.apply_session_world_effects(
                session_id,
                &contract.add_effects,
                &contract.del_effects,
            );
        }
    }

    // Integrity-gated online diagonal triplet metric-learning + OOV-IDF org-jargon learning:
    // evaluate taint from PRIOR tool outputs in this turn BEFORE marking the current tool's
    // output as taint for subsequent calls.
    let session_demoted = rt.economy_demoted_tools_for_session(session_id);
    if rt.tools.is_deferred_or_demoted(&tc.name, &session_demoted)
        && tc.name != zenko_core::TOOL_TOOL_SEARCH
        && let Some((last_q, hard_negatives)) =
            rt.take_last_search_query_and_siblings_for_tool(session_id, &tc.name)
    {
        let trust = match rt.is_session_untrusted_tainted(session_id) {
            true => zenko_tools::JargonOutcomeTrust::UntrustedTainted,
            false => zenko_tools::JargonOutcomeTrust::VerifiedTrusted,
        };
        let vocab = rt.tools.known_vocabulary();
        let (updated, deltas) = rt
            .jargon_aligner
            .record_verified_outcome_with_hard_negatives(
                &last_q,
                &tc.name,
                &hard_negatives,
                !tool_output.is_error,
                trust,
                &vocab,
            );
        for rec in &deltas {
            let _ = rt.store.upsert_jargon_alias(rec);
        }
        if updated
            && let Some(metric_json) = rt.jargon_aligner.export_metric_state_json()
        {
            let _ = rt
                .store
                .set_kv(zenko_core::TOOL_JARGON_STATE_KV_KEY, &metric_json);
        }
    }

    // Empirical co-invocation transition graph (`prev_tool -> tc.name`), persisted durably to SQLite.
    if !tool_output.is_error
        && !matches!(
            tc.name.as_str(),
            zenko_core::TOOL_TOOL_SEARCH
                | zenko_core::TOOL_BATCH_TOOLS
                | zenko_core::TOOL_INVOKE_TOOL
        )
    {
        if let Some(prev_tool) = rt.swap_last_succeeded_tool(session_id, &tc.name)
            && rt.tool_graph.record_transition(&prev_tool, &tc.name)
        {
            let _ = rt.store.increment_tool_transition(&prev_tool, &tc.name);
        }
        if !cancel.is_cancelled() {
            maybe_spawn_markov_speculative_prefetch(
                rt,
                cfg,
                session_id,
                effective_permission,
                tool_ctx,
                &tc.name,
                &tool_output.content,
            );
        }
    }

    // Elevate session confidentiality when sensitive workspace credential files or high-confidence
    // raw secrets enter context so 2D IFC guards subsequent outbound egress when combined with untrusted reads.
    if !tool_output.is_error
        && !zenko_core::IFC_NON_CONFIDENTIAL_BUILTIN_TOOLS.contains(&tc.name.as_str())
    {
        let touched_sensitive_path = tc
            .arguments
            .get("path")
            .or_else(|| tc.arguments.get("file_path"))
            .and_then(Value::as_str)
            .is_some_and(zenko_core::is_sensitive_confidential_path);
        let output_had_secret = !tool_output.content.is_empty()
            && zenko_core::contains_high_confidence_secret(
                &tool_output.content,
                &rt.vault.all_values(),
            );
        if touched_sensitive_path || output_had_secret {
            rt.elevate_session_confidentiality(
                session_id,
                zenko_core::ConfidentialityTier::Secret,
            );
        }
    }

    // Track untrusted external-content taint via unified `Tool::metadata()` and run zero-regex
    // Reverse-CAPTCHA Unicode/UTS #39/Base64/prompt-injection screening on live untrusted outputs.
    if tool.metadata().produces_untrusted_content && !tool_output.is_error {
        rt.mark_session_untrusted_taint(session_id);
        let sec_report = zenko_core::screen_untrusted_runtime_output(&tool_output.content);
        if let Some(cleaned) = sec_report.cleaned_text {
            tool_output.content = cleaned;
        }
        if sec_report.is_prompt_injection {
            rt.record_quarantined_output(session_id);
            tool_output.content = zenko_core::format_quarantined_output(
                &tool_output.content,
                &sec_report.matched_signals,
            );
            rt.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.to_string(),
                stage: zenko_core::ORCH_STAGE_SECURITY_GUARD.into(),
                tier: zenko_core::ExecutionTier::Standard,
                detail: format!(
                    "Quarantined indirect injection in `{}` output ({})",
                    tc.name,
                    sec_report.matched_signals.join(", ")
                ),
                model: None,
            });
        }
    }

    let edited_rel_paths = match !tool_output.is_error
        && (MUTATING_FILE_TOOLS.contains(&tc.name.as_str())
            || (tc.name == TOOL_LSP && is_lsp_tool_args_mutating(&tc.arguments)))
    {
        true => extract_edited_rel_paths(&tc.name, &tc.arguments, tool_output.metadata.as_ref()),
        false => Vec::new(),
    };
    let mut attached_lsp_diag = false;
    let triggers_lsp_diag = !edited_rel_paths.is_empty()
        && cfg.lsp.enabled
        && cfg.lsp.auto_diagnostics_on_edit;
    if triggers_lsp_diag {
        for edited_rel in &edited_rel_paths {
            let candidate = tool_ctx.workspace_dir.join(edited_rel);
            if let Some(diag_block) = rt
                .lsp
                .warm_diagnostics_for_edited_file(
                    &tool_ctx.workspace_dir,
                    &candidate,
                    cancel.clone(),
                )
                .await
            {
                attached_lsp_diag = true;
                tool_output.content.push_str(&diag_block);
            }
        }
    }

    // Backfire / CCR recovery telemetry: track whenever `read_file` or `code_search` explicitly
    // inspects an `artifact:` handle created by Read-Less compression or oversized spilling.
    let is_ccr_recovery = !tool_output.is_error
        && matches!(tc.name.as_str(), TOOL_READ_FILE | TOOL_CODE_SEARCH)
        && tc
            .arguments
            .get("path")
            .and_then(Value::as_str)
            .is_some_and(|p| p.trim().starts_with(ARTIFACT_PATH_PREFIX));
    if is_ccr_recovery {
        tool_output.metadata = match tool_output.metadata {
            Some(Value::Object(mut map)) => {
                map.insert("ccr_recovery".into(), Value::Bool(true));
                Some(Value::Object(map))
            }
            Some(other) => Some(json!({ "data": other, "ccr_recovery": true })),
            None => Some(json!({ "ccr_recovery": true })),
        };
    }

    // Tier 1 (Session Output Dedup) -> Tier 2 (Custom Filters + Command-Aware Read-Less + Failure Tee) -> Tier 3 (Error-Salvaging Spill)
    let raw_bypass = tc.name == TOOL_SHELL_EXEC
        && tc
            .arguments
            .get("raw")
            .and_then(Value::as_bool)
            .unwrap_or(false);
    let (cmd_family, _) = read_less::command_shapers::classify_tool_command(&tc.name, &tc.arguments);
    let default_family_label =
        read_less::command_shapers::command_family_label(&tc.name, cmd_family, false);

    if raw_bypass {
        let bypass_meta = json!({
            "raw_bypass": true,
            "command_family": default_family_label,
        });
        tool_output.metadata = match tool_output.metadata {
            Some(Value::Object(mut map)) => {
                map.insert("raw_bypass".into(), Value::Bool(true));
                map.insert(
                    "command_family".into(),
                    Value::String(default_family_label.to_string()),
                );
                Some(Value::Object(map))
            }
            Some(other) => Some(json!({ "data": other, "raw_bypass": true, "command_family": default_family_label })),
            None => Some(bypass_meta),
        };
    }

    let raw_for_dedup_handle = match !raw_bypass
        && !is_shunt_redirected
        && cfg.context.read_less
        && !tool_output.is_error
        && read_less::is_output_dedup_eligible(&tc.name)
    {
        true => Some(tool_output.content.clone()),
        false => None,
    };

    let mut deduped_this_call = false;
    if !raw_bypass
        && !is_shunt_redirected
        && cfg.context.read_less
        && let Some(hit) = rt.check_or_record_output_dedup(
            session_id,
            &tc.name,
            &tool_output.content,
            tool_output.is_error,
        )
    {
        deduped_this_call = true;
        tool_output.content = hit.replacement;
        rt.record_read_less_savings(session_id, hit.bytes_saved as u64, hit.tokens_saved);
        rt.emit(AgentEvent::OrchestratorUpdated {
            session_id: session_id.to_string(),
            stage: ORCH_STAGE_READ_LESS.into(),
            tier: zenko_core::ExecutionTier::Standard,
            detail: format!(
                "Dedup `{}` ({}) (-{} calls): {} -> {} B (~{} tok saved)",
                tc.name,
                default_family_label,
                hit.calls_ago,
                hit.original_bytes,
                hit.compressed_bytes,
                hit.tokens_saved,
            ),
            model: None,
        });
        let dedup_meta = json!({
            "calls_ago": hit.calls_ago,
            "command_family": default_family_label,
            "original_bytes": hit.original_bytes,
            "compressed_bytes": hit.compressed_bytes,
            "bytes_saved": hit.bytes_saved,
            "tokens_saved": hit.tokens_saved,
            "prior_handle": hit.prior_handle,
        });
        let rl_meta = json!({
            "shape": "dedup",
            "command_family": default_family_label,
            "original_bytes": hit.original_bytes,
            "compressed_bytes": hit.compressed_bytes,
            "bytes_saved": hit.bytes_saved,
            "tokens_saved": hit.tokens_saved,
        });
        tool_output.metadata = match tool_output.metadata {
            Some(Value::Object(mut map)) => {
                map.insert("output_dedup".into(), dedup_meta);
                map.insert("read_less".into(), rl_meta);
                Some(Value::Object(map))
            }
            Some(other) => {
                Some(json!({ "data": other, "output_dedup": dedup_meta, "read_less": rl_meta }))
            }
            None => Some(json!({ "output_dedup": dedup_meta, "read_less": rl_meta })),
        };
    }

    let mut shaped_this_call = false;
    let mut raw_ccr_handle: Option<String> = None;
    if !raw_bypass && !is_shunt_redirected && !deduped_this_call && cfg.context.read_less {
        let active_zmode = rt.effective_zmode(session_id, cfg, &[]);
        let repo_scope = rt.resolve_repo_scope(Some(&tool_ctx.workspace_dir));
        let custom_ctx = read_less::CustomFilterContext {
            store: &rt.store,
            repo_scope: &repo_scope,
            data_dir: &tool_ctx.data_dir,
            workspace_dir: &tool_ctx.workspace_dir,
        };
        if let Some(rl) = read_less::try_compress_tool_output_with_context(
            &tc.name,
            &tc.arguments,
            &tool_output.content,
            cfg.context.read_less_min_bytes,
            active_zmode,
            tool_output.is_error,
            Some(&custom_ctx),
        ) {
            shaped_this_call = true;
            let raw_ccr = artifacts::persist_raw_ccr_artifact(
                &tool_ctx.data_dir,
                session_id,
                &tc.id,
                &tool_output.content,
            )
            .await;
            if let Some(ref rec) = raw_ccr {
                raw_ccr_handle = Some(rec.handle.clone());
            }
            if let (Some(rec), Some(raw_src)) = (&raw_ccr, raw_for_dedup_handle.as_deref()) {
                rt.attach_output_dedup_handle(session_id, &tc.name, raw_src, rec.handle.clone());
            }
            let tag_prefix = match tool_output.is_error {
                true => "failure-tee",
                false => "read-less",
            };
            let shape_label = match rl.custom_filter_name.as_deref() {
                Some(fname) => format!("{} ({fname})", rl.shape.as_str()),
                None => format!("{} ({})", rl.shape.as_str(), rl.command_family),
            };
            let ccr_footer = match &raw_ccr {
                Some(rec) => format!(
                    "\n\n[{tag_prefix}: {shape_label}, {} -> {} bytes (-{:.1}%, ~{} tok saved) · raw saved at `{}`; inspect slices via `read_file` or `code_search`]",
                    rl.original_bytes,
                    rl.compressed_bytes,
                    rl.savings_pct,
                    rl.tokens_saved,
                    rec.handle,
                ),
                None => format!(
                    "\n\n[{tag_prefix}: {shape_label}, {} -> {} bytes (-{:.1}%, ~{} tok saved)]",
                    rl.original_bytes,
                    rl.compressed_bytes,
                    rl.savings_pct,
                    rl.tokens_saved,
                ),
            };
            tool_output.content = format!("{}{ccr_footer}", rl.compressed);
            rt.record_read_less_savings(session_id, rl.bytes_saved as u64, rl.tokens_saved);
            rt.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.to_string(),
                stage: ORCH_STAGE_READ_LESS.into(),
                tier: zenko_core::ExecutionTier::Standard,
                detail: format!(
                    "{} `{}` ({shape_label}): {} -> {} B (-{:.1}%, ~{} tok saved)",
                    match tool_output.is_error {
                        true => "Failure-Tee",
                        false => "Read-Less",
                    },
                    tc.name,
                    rl.original_bytes,
                    rl.compressed_bytes,
                    rl.savings_pct,
                    rl.tokens_saved,
                ),
                model: None,
            });
            let rl_meta = json!({
                "shape": rl.shape.as_str(),
                "command_family": rl.command_family,
                "custom_filter": rl.custom_filter_name,
                "failure_tee": tool_output.is_error,
                "original_bytes": rl.original_bytes,
                "compressed_bytes": rl.compressed_bytes,
                "bytes_saved": rl.bytes_saved,
                "tokens_saved": rl.tokens_saved,
                "savings_pct": rl.savings_pct,
                "raw_handle": raw_ccr.as_ref().map(|r| r.handle.as_str()),
            });
            tool_output.metadata = match tool_output.metadata {
                Some(Value::Object(mut map)) => {
                    map.insert("read_less".into(), rl_meta);
                    if let Some(rec) = raw_ccr {
                        map.insert(
                            "artifact".into(),
                            serde_json::to_value(&rec).unwrap_or(Value::Null),
                        );
                    }
                    Some(Value::Object(map))
                }
                Some(other) => Some(json!({ "data": other, "read_less": rl_meta })),
                None => Some(json!({ "read_less": rl_meta })),
            };
        }
        // Post-crusher EngramBoilerplateTable: collapse repeating static SDK/CI header/footer
        // blocks across turns strictly AFTER structural crushers so JSON/diff/test parsers never break.
        if let Some((compact_text, saved_tok)) =
            rt.offload_session_boilerplate(session_id, &tc.name, &tool_output.content)
        {
            let saved_bytes = tool_output.content.len().saturating_sub(compact_text.len());
            tool_output.content = compact_text;
            rt.record_read_less_savings(session_id, saved_bytes as u64, saved_tok);
        }
    }

    // Native Failure Tee fallback: persist full raw error output even if it stayed uncompressed
    // and below `max_output_bytes`, guaranteeing zero hidden error lines across retries.
    if !shaped_this_call
        && !deduped_this_call
        && tool_output.is_error
        && cfg.context.artifact_spilling
        && read_less::is_read_less_eligible(&tc.name)
        && tool_output.content.len() >= zenko_core::READ_LESS_FAILURE_TEE_MIN_BYTES
        && tool_output.content.len() <= tool_ctx.max_output_bytes
        && !tool_output.content.contains(ARTIFACT_PATH_PREFIX)
        && let Some(rec) = artifacts::persist_raw_ccr_artifact(
            &tool_ctx.data_dir,
            session_id,
            &tc.id,
            &tool_output.content,
        )
        .await
    {
        raw_ccr_handle = Some(rec.handle.clone());
        tool_output.content.push_str(&format!(
            "\n\n[failure-tee: full raw error output ({} bytes) archived at `{}`]",
            rec.total_bytes, rec.handle
        ));
        let art_val = serde_json::to_value(&rec).unwrap_or(Value::Null);
        tool_output.metadata = match tool_output.metadata {
            Some(Value::Object(mut map)) => {
                map.insert("artifact".into(), art_val);
                Some(Value::Object(map))
            }
            Some(other) => Some(json!({ "data": other, "artifact": art_val })),
            None => Some(json!({ "artifact": art_val })),
        };
    }

    if cfg.context.artifact_spilling && tool_output.content.len() > tool_ctx.max_output_bytes {
        if let Some(existing_handle) = raw_ccr_handle.as_deref() {
            // Raw verbatim bytes are already safely archived at `existing_handle` — condense the
            // oversized summary in memory instead of overwriting the raw artifact file on disk!
            tool_output.content = artifacts::condense_oversized_with_existing_handle(
                &tc.name,
                tool_output.content,
                tool_ctx.max_output_bytes,
                existing_handle,
            );
        } else {
            let (spilled_content, spill_rec) = artifacts::spill_tool_output_if_oversized(
                &tool_ctx.data_dir,
                session_id,
                &tc.id,
                &tc.name,
                tool_output.content,
                tool_ctx.max_output_bytes,
            )
            .await;
            tool_output.content = spilled_content;
            if let Some(rec) = spill_rec {
                if let Some(raw_src) = raw_for_dedup_handle.as_deref() {
                    rt.attach_output_dedup_handle(session_id, &tc.name, raw_src, rec.handle.clone());
                }
                let art_val = serde_json::to_value(&rec).unwrap_or(Value::Null);
                tool_output.metadata = match tool_output.metadata {
                    Some(Value::Object(mut map)) => {
                        map.insert("artifact".into(), art_val);
                        Some(Value::Object(map))
                    }
                    Some(other) => Some(json!({ "data": other, "artifact": art_val })),
                    None => Some(json!({ "artifact": art_val })),
                };
            }
        }
    }

    // Just-In-Time (JIT) hierarchical DOX / nested `AGENTS.md` ancestor auto-injection:
    // runs strictly AFTER artifact spilling so injected `<scoped_repo_rules>` blocks are never
    // truncated or hidden inside an oversized spill artifact (zero Tier-1 KV invalidation).
    if !tool_output.is_error && cfg.context.auto_repo_rules && !is_ccr_recovery {
        let touched = extract_touched_rel_paths(&tc.name, &tc.arguments, tool_output.metadata.as_ref());
        if !touched.is_empty() {
            let candidates = discover_ancestor_scoped_rules(&tool_ctx.workspace_dir, &touched);
            let mut injected_paths: Vec<String> = Vec::new();
            for (rel_doc, full_doc) in candidates {
                if !rt.claim_unloaded_scoped_rule(session_id, &rel_doc) {
                    continue;
                }
                if let Some(body) = read_capped_scoped_rule(&full_doc) {
                    tool_output.content.push_str(&format!(
                        "\n\n{DOX_SCOPED_RULES_TAG_PREFIX}{rel_doc}\">\n{body}\n{DOX_SCOPED_RULES_TAG_CLOSE}"
                    ));
                    injected_paths.push(rel_doc);
                }
            }
            if !injected_paths.is_empty() {
                let val = Value::Array(injected_paths.into_iter().map(Value::String).collect());
                tool_output.metadata = match tool_output.metadata {
                    Some(Value::Object(mut map)) => {
                        map.insert(DOX_SCOPED_RULES_META_KEY.into(), val);
                        Some(Value::Object(map))
                    }
                    Some(other) => Some(json!({ "data": other, DOX_SCOPED_RULES_META_KEY: val })),
                    None => Some(json!({ DOX_SCOPED_RULES_META_KEY: val })),
                };
            }
        }
    }

    // Built-in zero-subprocess Post-Edit Conflict/Bidi/Debug Hygiene (`Standard+`) &
    // Debounced Stack Check (`Strict`, skipped if warm LSP diagnostics already ran)
    if !tool_output.is_error {
        if let Some(hygiene_note) = crate::quality_hooks::scan_post_edit_hygiene(
            &cfg.policy,
            &tc.name,
            &tc.arguments,
            tool_output.diff.as_deref(),
        ) {
            tool_output.content.push_str(&hygiene_note);
            rt.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.to_string(),
                stage: zenko_core::ORCH_STAGE_QUALITY_GATE.into(),
                tier: zenko_core::ExecutionTier::Standard,
                detail: format!("Post-edit hygiene flagged issues after `{}`", tc.name),
                model: None,
            });
        }
        if !edited_rel_paths.is_empty()
            && let Some(stack_note) = crate::quality_hooks::run_post_edit_stack_check(
                &cfg.policy,
                &tool_ctx.workspace_dir,
                &edited_rel_paths,
                attached_lsp_diag,
            )
            .await
        {
            tool_output.content.push_str(&stack_note);
            rt.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.to_string(),
                stage: zenko_core::ORCH_STAGE_QUALITY_GATE.into(),
                tier: zenko_core::ExecutionTier::Standard,
                detail: format!("Strict post-edit stack check found errors after `{}`", tc.name),
                model: None,
            });
        }
    }

    let duration_ms = start_ts.elapsed().as_millis() as u64;

    record_otlp_tool_span(
        rt,
        cfg,
        session_id,
        "zenko.tool_exec",
        &tc.name,
        duration_ms,
        tool_output.is_error,
        tool_output
            .is_error
            .then_some(tool_output.content.as_str()),
    );

    let _ = run_hooks(
        &cfg.hooks,
        &cfg.policy,
        HookEvent::PostToolUse,
        Some(&tc.name),
        json!({
            "session_id": session_id,
            "is_error": tool_output.is_error,
            "duration_ms": duration_ms
        }),
    )
    .await;

    if !opts.suppress_events {
        rt.emit(AgentEvent::ToolCallFinished {
            session_id: session_id.to_string(),
            call_id: tc.id.clone(),
            tool_name: tc.name.clone(),
            is_error: tool_output.is_error,
            duration_ms,
            diff: tool_output.diff.clone(),
            output_preview: truncate_preview(&tool_output.content, 600),
        });
    }

    let loaded_skill_allowed_tools = match (tc.name.as_str(), tool_output.is_error) {
        (TOOL_SKILL_VIEW, false) => tool_output
            .metadata
            .as_ref()
            .and_then(|m| m.get("skill"))
            .and_then(|s| s.get("allowed_tools"))
            .and_then(Value::as_array),
        (TOOL_READ_FILE, false) => tool_output
            .metadata
            .as_ref()
            .and_then(|m| m.get("skill_allowed_tools"))
            .and_then(Value::as_array),
        _ => None,
    };
    if let Some(allowed) = loaded_skill_allowed_tools {
        let scope = rt.effective_session_scope(session_id);
        let permitted: Vec<String> = allowed
            .iter()
            .filter_map(Value::as_str)
            .map(resolve_tool_name_alias)
            .filter(|name| {
                rt.tools.get(name).is_some_and(|tool| {
                    tool.is_available(&scope.availability) && scope.permits_spec(&tool.spec())
                })
            })
            .map(String::from)
            .collect();
        let newly = rt.activate_deferred_tools(session_id, &permitted);
        if !newly.is_empty() {
            let joined = newly.join(", ");
            let note = match cfg.context.freeze_tool_schemas {
                true => format!(
                    "\n\n[skill allowed_tools ready via `{TOOL_INVOKE_TOOL}` (schemas frozen for KV cache): {joined}]"
                ),
                false => format!("\n\n[auto-activated deferred tools for this skill: {joined}]"),
            };
            tool_output.content.push_str(&note);
            if let Some(Value::Object(ref mut map)) = tool_output.metadata {
                map.insert("activated_tools".into(), json!(newly));
            }
            rt.emit(AgentEvent::OrchestratorUpdated {
                session_id: session_id.to_string(),
                stage: ORCH_STAGE_TOOL_ACTIVATED.into(),
                tier: zenko_core::ExecutionTier::Standard,
                detail: format!("Skill auto-activated: {joined}"),
                model: None,
            });
        }
    }

    if tc.name == TOOL_SKILL_MANAGE
        && !tool_output.is_error
        && let Some(action_raw) = tc.arguments.get("action").and_then(Value::as_str)
        && let Some(action) = SkillManageAction::parse(action_raw)
        && action.is_mutating()
    {
        let meta_skill = tool_output.metadata.as_ref().and_then(|m| m.get("skill"));
        let meta_crud = tool_output.metadata.as_ref().and_then(|m| m.get("skill_crud"));
        let slug = meta_skill
            .and_then(|s| s.get("slug"))
            .and_then(Value::as_str)
            .or_else(|| meta_crud.and_then(|s| s.get("slug")).and_then(Value::as_str))
            .or_else(|| tc.arguments.get("slug").and_then(Value::as_str))
            .unwrap_or("")
            .to_string();
        let status = meta_skill
            .and_then(|s| s.get("status"))
            .and_then(Value::as_str)
            .or_else(|| meta_crud.and_then(|s| s.get("status")).and_then(Value::as_str))
            .unwrap_or("active")
            .to_string();
        if !slug.is_empty() {
            // Unify post-patch rollback snapshot tracking across agent `skill_manage` edits
            // and Dream/SkillOpt patches so regressed skills always have a rollback anchor.
            if matches!(
                action,
                SkillManageAction::Patch
                    | SkillManageAction::UpdateMetadata
                    | SkillManageAction::PatchSubfile
            ) && let Some(snap_id) = meta_crud
                .and_then(|c| c.get("snapshot_id"))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                let old_txt = tc
                    .arguments
                    .get("old_text")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let new_txt = tc
                    .arguments
                    .get("new_text")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let diff_txt = meta_crud
                    .and_then(|c| c.get("diff"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let reason = tc
                    .arguments
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("agent_skill_manage_patch");
                if let Ok(prop) = rt.store.upsert_skill_patch_proposal_with_evidence(
                    &slug,
                    reason,
                    old_txt,
                    new_txt,
                    diff_txt,
                    zenko_core::SkillAuthor::Agent,
                    &[session_id.to_string()],
                    None,
                ) {
                    let _ = rt
                        .store
                        .mark_skill_patch_applied_with_snapshot(&prop.id, Some(snap_id));
                }
                let _ = rt.store.record_skill_patch_baseline(&slug);
            }
            rt.notify_skill_updated(&slug, action_raw, &status);
        }
    }

    if tc.name == zenko_core::TOOL_SKILL_COMPILE
        && !tool_output.is_error
        && zenko_core::is_skill_compile_args_mutating(&tc.arguments)
        && let Some(meta) = tool_output.metadata.as_ref()
        && let Some(slug) = meta
            .get("slug")
            .and_then(Value::as_str)
            .or_else(|| tc.arguments.get("slug").and_then(Value::as_str))
            .filter(|s| !s.is_empty())
    {
        let action_raw = tc
            .arguments
            .get("action")
            .and_then(Value::as_str)
            .unwrap_or("compile");
        let status = meta
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("draft");
        rt.notify_skill_updated(slug, action_raw, status);
    }

    Ok(finalize_result(
        tc.id,
        tc.name,
        tc.arguments,
        outer_invoke_args,
        tool_output,
        duration_ms,
        was_coerced,
    ))
}

fn diagnose_unrecovered_raw_args(tool_name: &str, args: &Value) -> Option<String> {
    let map = args.as_object()?;
    if map.len() != 1 {
        return None;
    }
    let raw = map.get("_raw").and_then(Value::as_str)?;
    let parse_err = match serde_json::from_str::<Value>(raw) {
        Ok(_) => "non-object JSON payload".to_string(),
        Err(e) => e.to_string(),
    };
    let extra = match tool_name == TOOL_INVOKE_TOOL {
        true => " Avoid deeply nested payloads inside `invoke_tool` — call eager tools (e.g. `session_task(action=\"batch\", tasks=[...])`) directly with flat valid JSON.",
        false => "",
    };
    Some(format!(
        "Malformed or truncated JSON arguments for `{tool_name}` ({} bytes; parse error: {parse_err}). \
         The tool was NOT executed. Re-emit concise, strictly valid JSON arguments.{extra}",
        raw.len()
    ))
}

fn truncate_preview(s: &str, max: usize) -> String {
    match s.len() <= max {
        true => s.to_string(),
        false => format!("{}…", &s[..s.floor_char_boundary(max)]),
    }
}

/// Formats a compact JSON preview of tool arguments with identifying keys (`path`, `command`,
/// `action`, `query`, etc.) serialized FIRST so large payload bodies (`content`, `patch`) never
/// push the filename or command out of the preview budget.
pub(crate) fn format_prioritized_args_preview(args: &Value, max: usize) -> String {
    let Some(map) = args.as_object() else {
        return truncate_preview(&args.to_string(), max);
    };
    if map.is_empty() {
        return "{}".to_string();
    }

    let mut ordered_keys: Vec<&str> = Vec::with_capacity(map.len());
    for &prio in TOOL_ARG_PREVIEW_PRIORITY_KEYS {
        if map.contains_key(prio) {
            ordered_keys.push(prio);
        }
    }
    for key in map.keys() {
        let k = key.as_str();
        if !TOOL_ARG_PREVIEW_PRIORITY_KEYS.contains(&k) {
            ordered_keys.push(k);
        }
    }

    let mut out = String::with_capacity(max.min(384));
    out.push('{');
    let mut written = 0usize;
    for key in ordered_keys {
        let Some(val) = map.get(key) else {
            continue;
        };
        let key_json = serde_json::to_string(key).unwrap_or_else(|_| "\"\"".to_string());
        let val_json = match val {
            Value::String(s) => {
                let capped = truncate_preview(s, 120);
                serde_json::to_string(&capped).unwrap_or_else(|_| "\"\"".to_string())
            }
            other => {
                let raw = other.to_string();
                match raw.len() > 140 {
                    true => serde_json::to_string(&truncate_preview(&raw, 120))
                        .unwrap_or_else(|_| "\"…\"".to_string()),
                    false => raw,
                }
            }
        };
        let sep_len = match written > 0 {
            true => 1,
            false => 0,
        };
        let entry_len = sep_len + key_json.len() + 1 + val_json.len();
        if out.len() + entry_len + 1 > max {
            if written == 0 {
                let mut single = String::with_capacity(entry_len + 2);
                single.push('{');
                single.push_str(&key_json);
                single.push(':');
                single.push_str(&val_json);
                single.push('}');
                return truncate_preview(&single, max);
            }
            break;
        }
        if written > 0 {
            out.push(',');
        }
        out.push_str(&key_json);
        out.push(':');
        out.push_str(&val_json);
        written += 1;
    }
    out.push('}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jit_ancestor_scoped_rule_discovery_orders_outer_to_inner_and_skips_root_and_self() {
        let ws = std::env::temp_dir().join(format!("zenko_jit_dox_{}", zenko_core::new_id()));
        std::fs::create_dir_all(ws.join("crates/api/src/handlers")).expect("mkdir");
        std::fs::write(ws.join("AGENTS.md"), "# Root rules").expect("root");
        std::fs::write(ws.join("crates/AGENTS.md"), "# Crates rules").expect("crates");
        std::fs::write(ws.join("crates/api/ZENKO.md"), "# API rules").expect("api");
        std::fs::write(ws.join("crates/api/src/handlers/auth.rs"), "pub fn ok() {}").expect("auth");

        let touched = extract_touched_rel_paths(
            TOOL_READ_FILE,
            &json!({ "path": "crates/api/src/handlers/auth.rs" }),
            None,
        );
        let found: Vec<String> = discover_ancestor_scoped_rules(&ws, &touched)
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        assert_eq!(found, vec!["crates/AGENTS.md", "crates/api/ZENKO.md"]);

        // Direct self-read of `crates/api/ZENKO.md` must not duplicate itself, while still seeing outer parent.
        let self_touched = extract_touched_rel_paths(
            TOOL_READ_FILE,
            &json!({ "path": "crates/api/ZENKO.md" }),
            None,
        );
        let self_found: Vec<String> = discover_ancestor_scoped_rules(&ws, &self_touched)
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        assert_eq!(self_found, vec!["crates/AGENTS.md"]);

        // Artifact and hub paths must never trigger workspace ancestor injection.
        assert!(
            extract_touched_rel_paths(
                TOOL_READ_FILE,
                &json!({ "path": "artifact:s1/c1.txt" }),
                None
            )
            .is_empty()
        );

        let _ = std::fs::remove_dir_all(ws);
    }

    #[test]
    fn prioritized_args_preview_keeps_path_ahead_of_large_content_and_stays_valid_json() {
        let big_body = "console.log('line');\n".repeat(400);
        let args = json!({
            "content": big_body,
            "path": "src/md2html.js",
            "mode": "create"
        });
        let preview = format_prioritized_args_preview(&args, 240);
        assert!(preview.starts_with(r#"{"path":"src/md2html.js""#), "preview={preview}");
        let parsed: Value = serde_json::from_str(&preview).expect("preview must remain valid JSON");
        assert_eq!(parsed.get("path").and_then(Value::as_str), Some("src/md2html.js"));
    }

    #[test]
    fn canonical_tool_name_normalizes_declared_aliases_before_policy_and_dispatch() {
        assert_eq!(resolve_tool_name_alias("bash_exec"), TOOL_SHELL_EXEC);
        assert_eq!(resolve_tool_name_alias("bash"), TOOL_SHELL_EXEC);
        assert_eq!(resolve_tool_name_alias("run_command"), TOOL_SHELL_EXEC);
        assert_eq!(resolve_tool_name_alias("shell"), TOOL_SHELL_EXEC);
        assert_eq!(resolve_tool_name_alias("BASH_EXEC"), TOOL_SHELL_EXEC);
        assert_eq!(resolve_tool_name_alias("read"), TOOL_READ_FILE);
        assert_eq!(resolve_tool_name_alias("write"), TOOL_WRITE_FILE);
        assert_eq!(resolve_tool_name_alias("ask_clarification"), "ask_user");
        assert_eq!(resolve_tool_name_alias(TOOL_SHELL_EXEC), TOOL_SHELL_EXEC);
        assert_eq!(resolve_tool_name_alias("custom_mcp_tool"), "custom_mcp_tool");
    }

    #[test]
    fn diagnose_unrecovered_raw_args_flags_truncated_payloads_and_ignores_valid_args() {
        let truncated = json!({
            "_raw": "{\"args\":{\"goal\":\"Deliver page\",\"steps\":{\"item\":{\"id\":\"audit\",\"title\":"
        });
        let msg = diagnose_unrecovered_raw_args(TOOL_INVOKE_TOOL, &truncated)
            .expect("must detect unrecovered _raw JSON payload");
        assert!(msg.contains("Malformed or truncated JSON"), "msg={msg}");
        assert!(msg.contains("session_task"), "msg={msg}");

        assert!(diagnose_unrecovered_raw_args(TOOL_INVOKE_TOOL, &json!({"tool": "plan_update", "args": {}})).is_none());
        assert!(diagnose_unrecovered_raw_args(TOOL_SHELL_EXEC, &json!({"command": "ls"})).is_none());
    }

    #[test]
    fn tamper_guard_blocks_protected_zenko_paths_across_patch_refactor_and_lsp() {
        let ws = std::env::temp_dir().join(format!("zenko_tamper_{}", zenko_core::new_id()));
        std::fs::create_dir_all(ws.join(".zenko/filters")).expect("mkdir");
        let sid = "sess_active";

        // 1. apply_patch single-file structured `path`
        assert!(
            check_zenko_project_tamper_guard(
                &ws,
                sid,
                TOOL_APPLY_PATCH,
                &json!({"path": ".zenko/config.toml", "old_text": "a", "new_text": "b"})
            )
            .is_some()
        );
        // 2. apply_patch multi-file `files[]`
        assert!(
            check_zenko_project_tamper_guard(
                &ws,
                sid,
                TOOL_APPLY_PATCH,
                &json!({
                    "files": [
                        { "path": "src/ok.rs", "action": "create", "content": "" },
                        { "path": ".zenko/filters/custom.toml", "action": "create", "content": "" }
                    ]
                })
            )
            .is_some()
        );
        // 3. apply_patch Codex `*** Move to:` into protected file
        assert!(
            check_zenko_project_tamper_guard(
                &ws,
                sid,
                TOOL_APPLY_PATCH,
                &json!({
                    "patch": "*** Begin Patch\n*** Update File: src/a.rs\n*** Move to: .zenko/config.toml\n*** End Patch"
                })
            )
            .is_some()
        );
        // 4. code_refactor mutating actions blocked; read-only stats allowed
        assert!(
            check_zenko_project_tamper_guard(
                &ws,
                sid,
                TOOL_CODE_REFACTOR,
                &json!({"action": "replace", "path": ".zenko/config.toml", "find": "a", "replace": "b"})
            )
            .is_some()
        );
        assert!(
            check_zenko_project_tamper_guard(
                &ws,
                sid,
                TOOL_CODE_REFACTOR,
                &json!({"action": "move_imports", "path": "src/a.rs", "move_to": ".zenko/config.toml"})
            )
            .is_some()
        );
        assert!(
            check_zenko_project_tamper_guard(
                &ws,
                sid,
                TOOL_CODE_REFACTOR,
                &json!({"action": "stats", "path": ".zenko/config.toml"})
            )
            .is_none()
        );
        // 5. lsp_tool rename blocked; dry_run allowed
        assert!(
            check_zenko_project_tamper_guard(
                &ws,
                sid,
                TOOL_LSP,
                &json!({"action": "rename", "path": ".zenko/config.toml", "line": 1, "column": 1, "new_name": "x"})
            )
            .is_some()
        );
        assert!(
            check_zenko_project_tamper_guard(
                &ws,
                sid,
                TOOL_LSP,
                &json!({"action": "rename", "path": ".zenko/config.toml", "line": 1, "column": 1, "new_name": "x", "dry_run": true})
            )
            .is_none()
        );

        let _ = std::fs::remove_dir_all(ws);
    }

    #[test]
    fn path_aware_prefetch_extracts_safe_workspace_files_and_skips_secrets() {
        let ws = std::env::temp_dir().join(format!("zenko_prefetch_{}", zenko_core::new_id()));
        std::fs::create_dir_all(ws.join("src")).expect("mkdir");
        std::fs::write(ws.join("src/a.rs"), "pub fn a() {}").expect("write a");
        std::fs::write(ws.join("src/b.rs"), "pub fn b() {}").expect("write b");
        std::fs::write(ws.join("src/c.rs"), "pub fn c() {}").expect("write c");
        std::fs::write(ws.join(".env"), "API_KEY=secret").expect("write env");

        let search_out = "\
Matches found:
.env:1:API_KEY=secret
../outside.rs:4:nope
src/a.rs:12:pub fn a() {}
src/a.rs:20:// duplicate
src/b.rs:5:pub fn b() {}
src/c.rs:9:pub fn c() {}
";
        let extracted =
            extract_prefetch_paths_from_search_output(TOOL_CODE_SEARCH, search_out, &ws);
        assert_eq!(extracted, vec!["src/a.rs".to_string(), "src/b.rs".to_string()]);

        // Non-search tools return empty
        assert!(
            extract_prefetch_paths_from_search_output(TOOL_READ_FILE, search_out, &ws).is_empty()
        );

        let _ = std::fs::remove_dir_all(ws);
    }
}
