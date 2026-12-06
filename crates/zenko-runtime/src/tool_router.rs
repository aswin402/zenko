//! Modular Codex-inspired `ToolRouter` dispatch pipeline.
//! Separates tool lookup, fuzzy suggestions, availability gating, schema-guided coercion,
//! lifecycle hooks, ExecPolicy, HITL approval, execution, warm LSP diagnostics-on-edit,
//! and oversized artifact spilling out of the main turn loop into focused composable stages.

use crate::artifacts;
use crate::policy::{PolicyVerdict, evaluate_policy, run_hooks};
use crate::read_less;
use crate::runtime::{ActiveSessionScopeGuard, ActiveToolGuard, AgentRuntime, ExecutedToolCall};
use serde_json::{Value, json};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    ARTIFACT_PATH_PREFIX, AgentEvent, ApprovalDecision, DOX_MAX_SCOPED_RULE_BYTES,
    DOX_SCOPED_RULES_META_KEY, DOX_SCOPED_RULES_TAG_CLOSE, DOX_SCOPED_RULES_TAG_PREFIX, HookEvent,
    MUTATING_FILE_TOOLS, ORCH_STAGE_READ_LESS, ORCH_STAGE_SHUNT, ORCH_STAGE_TOOL_ACTIVATED,
    PermissionMode, REPO_RULE_FILES, Result, SHUNT_META_FIELD_ACTION,
    SHUNT_META_FIELD_SOURCE_KIND, SHUNT_META_FIELD_TOKENS_SAVED, SHUNT_META_KEY,
    ScriptBlockAction, ShuntActionKind, SkillManageAction, TOOL_APPLY_PATCH,
    TOOL_ARG_PREVIEW_PRIORITY_KEYS, TOOL_CODE_SEARCH, TOOL_GIT, TOOL_HASH_EDIT, TOOL_INVOKE_TOOL,
    TOOL_LSP, TOOL_PROJECT_BRAIN, TOOL_READ_FILE, TOOL_SCRIPT_BLOCK,
    TOOL_SEARCH_FUZZY_MAX_SUGGESTIONS, TOOL_SHELL_EXEC, TOOL_SKILL_MANAGE, TOOL_SKILL_VIEW,
    TOOL_TOOL_SEARCH, TOOL_WRITE_FILE, Tool, ToolCall, ToolConcurrency, ToolContext, ToolOutput,
    ToolSpec, ZenkoConfig, ZenkoError, is_brain_tool_args_mutating, is_git_tool_args_mutating,
    is_lsp_tool_args_mutating, resolve_tool_name_alias,
};
use zenko_tools::coerce::{coerce_and_repair_args_tracked, format_compact_schema_hint};

/// Classifies the wave-scheduler concurrency lock for a tool invocation, escalating any
/// call requiring HITL approval or policy denial to `ToolConcurrency::Global`.
pub(crate) fn classify_tool_call(
    rt: &AgentRuntime,
    cfg: &ZenkoConfig,
    effective_permission: PermissionMode,
    tc: &ToolCall,
) -> ToolConcurrency {
    let eff_name = resolve_tool_name_alias(&tc.name);
    // Unwrap `invoke_tool` so parallel `Shared` / disjoint `Keyed` deferred calls run concurrently!
    if eff_name == TOOL_INVOKE_TOOL
        && let Some(target_name) = tc
            .arguments
            .get("tool")
            .or_else(|| tc.arguments.get("name"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != TOOL_INVOKE_TOOL)
    {
        let inner = ToolCall {
            id: tc.id.clone(),
            name: resolve_tool_name_alias(target_name).to_string(),
            arguments: tc
                .arguments
                .get("args")
                .or_else(|| tc.arguments.get("arguments"))
                .cloned()
                .unwrap_or(Value::Null),
        };
        return classify_tool_call(rt, cfg, effective_permission, &inner);
    }
    let Some(tool) = rt.tools.get(eff_name) else {
        return ToolConcurrency::Global;
    };
    let base = tool.concurrency_for_args(&tc.arguments);
    if base == ToolConcurrency::Global {
        return ToolConcurrency::Global;
    }
    let allowed_set = rt.snapshot_always_allowed();
    match evaluate_policy(
        effective_permission,
        &cfg.policy,
        &tool.spec(),
        &tc.arguments,
        &allowed_set,
    ) {
        PolicyVerdict::Allow => base,
        PolicyVerdict::AskUser | PolicyVerdict::Deny(_) => ToolConcurrency::Global,
    }
}

/// Stage 1: Resolve tool by name with scoped Damerau-Levenshtein fuzzy suggestions and
/// dynamic `Tool::is_available` environment gating.
fn resolve_tool_for_session(
    rt: &AgentRuntime,
    session_id: &str,
    tc: &ToolCall,
) -> std::result::Result<Arc<dyn Tool>, ToolOutput> {
    let scope = rt.effective_session_scope(session_id);
    let Some(tool) = rt.tools.get(&tc.name) else {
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
        return Err(ToolOutput::err(hint));
    };

    if !tool.is_available(&scope.availability) {
        return Err(ToolOutput::err(format!(
            "Tool `{}` is not available in the current session environment or scope.",
            tc.name
        )));
    }
    Ok(tool)
}

fn is_argument_validation_error(msg: &str) -> bool {
    let low = msg.to_ascii_lowercase();
    const PARAM_ERROR_CUES: &[&str] = &[
        "missing ",
        "requires ",
        "required",
        "invalid ",
        "unknown action",
        "expected ",
        "must be ",
        "cannot be empty",
        "not a valid",
    ];
    PARAM_ERROR_CUES.iter().any(|cue| low.contains(cue))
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

/// Enforces Codex-style tamper protection for `.zenko/config.toml`, `.zenko/filters/`,
/// and sibling `.zenko/sessions/<other>/` folders on file-mutating tool calls.
fn check_zenko_project_tamper_guard(
    workspace_dir: &Path,
    session_id: &str,
    tool_name: &str,
    arguments: &Value,
) -> Option<String> {
    match tool_name {
        TOOL_WRITE_FILE | TOOL_HASH_EDIT => arguments
            .get("path")
            .and_then(Value::as_str)
            .and_then(|p| {
                crate::zpowers::check_protected_project_zenko_write(
                    workspace_dir,
                    p,
                    Some(session_id),
                )
            }),
        TOOL_APPLY_PATCH => {
            let patch = arguments.get("patch").and_then(Value::as_str).unwrap_or("");
            const PATCH_PREFIXES: &[&str] = &[
                zenko_core::CODEX_PATCH_ADD_FILE,
                zenko_core::CODEX_PATCH_UPDATE_FILE,
                zenko_core::CODEX_PATCH_DELETE_FILE,
                zenko_core::UNIFIED_DIFF_NEW_PREFIX,
            ];
            for line in patch.lines() {
                let trimmed = line.trim();
                for prefix in PATCH_PREFIXES {
                    if let Some(rest) = trimmed.strip_prefix(prefix) {
                        let candidate = rest.trim().trim_start_matches("b/");
                        if let Some(err) = crate::zpowers::check_protected_project_zenko_write(
                            workspace_dir,
                            candidate,
                            Some(session_id),
                        ) {
                            return Some(err);
                        }
                    }
                }
            }
            None
        }
        _ => None,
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
    tool: &Arc<dyn Tool>,
    spec: &ToolSpec,
    tc: &ToolCall,
    args_preview: &str,
    cancel: &CancellationToken,
) -> Result<ToolOutput> {
    // Built-in zero-subprocess secret-leak pre-write guard (`Minimal+`, blocking)
    if let Some(blocked) = crate::quality_hooks::check_pre_tool_secret_guard(
        &cfg.policy,
        &tc.name,
        &tc.arguments,
        &rt.vault.all_values(),
    ) {
        rt.emit(AgentEvent::OrchestratorUpdated {
            session_id: session_id.to_string(),
            stage: zenko_core::ORCH_STAGE_QUALITY_GATE.into(),
            tier: zenko_core::ExecutionTier::Standard,
            detail: format!("Secret-leak guard blocked `{}` write", tc.name),
            model: None,
        });
        return Ok(ToolOutput::err(blocked));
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
    let verdict = evaluate_policy(
        effective_permission,
        &cfg.policy,
        spec,
        &tc.arguments,
        &allowed_set,
    );

    let approved = match verdict {
        PolicyVerdict::Deny(reason) => {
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
            match rt
                .request_hitl_approval(
                    session_id,
                    &tc.id,
                    &tc.name,
                    args_preview,
                    spec.risk,
                    cancel,
                )
                .await?
            {
                ApprovalDecision::Approve | ApprovalDecision::AlwaysAllow => true,
                ApprovalDecision::Deny => false,
            }
        }
        PolicyVerdict::Allow => true,
    };

    if !approved {
        return Ok(ToolOutput::err(
            "Tool execution skipped (user denied or steered the turn with updated instructions).",
        ));
    }

    activate_deferred_if_needed(rt, session_id, &tc.name);

    let scope_now = rt.effective_session_scope(session_id);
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
            let mut out = match tool
                .execute(tool_ctx, tc.arguments.clone(), cancel.clone())
                .await
            {
                Ok(out) => out,
                Err(ZenkoError::Cancelled) => return Err(ZenkoError::Cancelled),
                Err(err) => return Ok(format_tool_error_with_schema(spec, err)),
            };
            if !out.is_error {
                if !out.content.ends_with('\n') {
                    out.content.push('\n');
                }
                out.content.push_str(&note);
                let shunt_meta = json!({
                    SHUNT_META_FIELD_ACTION: ShuntActionKind::Advise.as_str(),
                    SHUNT_META_FIELD_SOURCE_KIND: source_kind.as_str(),
                    "target_path": target_path,
                    "total_lines": total_lines,
                    SHUNT_META_FIELD_TOKENS_SAVED: 0,
                });
                out.metadata = match out.metadata {
                    Some(Value::Object(mut map)) => {
                        map.insert(SHUNT_META_KEY.into(), shunt_meta);
                        Some(Value::Object(map))
                    }
                    Some(other) => Some(json!({ "data": other, SHUNT_META_KEY: shunt_meta })),
                    None => Some(json!({ SHUNT_META_KEY: shunt_meta })),
                };
            }
            return Ok(out);
        }
        crate::shunt::ShuntDecision::PassThrough => {}
    }

    match tool
        .execute(tool_ctx, tc.arguments.clone(), cancel.clone())
        .await
    {
        Ok(out) => Ok(out),
        Err(ZenkoError::Cancelled) => Err(ZenkoError::Cancelled),
        Err(err) => Ok(format_tool_error_with_schema(spec, err)),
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
            && !trimmed.starts_with("hub:")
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
                            .strip_prefix("*** Update File:")
                            .or_else(|| trimmed.strip_prefix("*** Add File:"))
                            .or_else(|| trimmed.strip_prefix("*** Move to:"));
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
                    && !p.starts_with("hub:")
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

/// Full 5-stage `ToolRouter` dispatch pipeline shared by top-level turns and `batch_tools`.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn dispatch_tool_call(
    rt: &AgentRuntime,
    cfg: &ZenkoConfig,
    session_id: &str,
    effective_permission: PermissionMode,
    tool_ctx: &ToolContext,
    headless_no_wait: bool,
    mut tc: ToolCall,
    cancel: &CancellationToken,
) -> Result<ExecutedToolCall> {
    if cancel.is_cancelled() {
        return Err(ZenkoError::Cancelled);
    }

    let start_ts = Instant::now();

    // Normalize common LLM tool-name aliases (`bash_exec` -> `shell_exec`) strictly BEFORE
    // ExecPolicy, HITL approval, and sandbox gates so no security check is ever bypassed.
    let canonical = resolve_tool_name_alias(&tc.name).to_string();
    if canonical != tc.name {
        tc.name = canonical;
    }

    // Stage 1: Resolve tool & dynamic availability gate.
    let tool = match resolve_tool_for_session(rt, session_id, &tc) {
        Ok(t) => t,
        Err(output) => {
            return Ok(ExecutedToolCall {
                tool_call_id: tc.id,
                tool_name: tc.name,
                arguments: tc.arguments,
                output,
                duration_ms: 0,
                was_coerced: false,
            });
        }
    };

    // Stage 2: Schema-guided zero-regex argument coercion & priority-ordered preview.
    let spec = tool.spec();
    let (coerced_args, was_coerced) = coerce_and_repair_args_tracked(tc.arguments, &spec.parameters);
    tc.arguments = coerced_args;
    let args_preview = format_prioritized_args_preview(&tc.arguments, 320);

    // Reject unrecovered malformed/truncated JSON payloads (`{"_raw": "..."}`) cleanly BEFORE
    // ExecPolicy, HITL approval, or tool execution so the model gets an exact diagnostic instead
    // of a misleading `missing <field>` error that triggers blind retries.
    if let Some(raw_err) = diagnose_unrecovered_raw_args(&tc.name, &tc.arguments) {
        rt.emit(AgentEvent::ToolCallStarted {
            session_id: session_id.to_string(),
            call_id: tc.id.clone(),
            tool_name: tc.name.clone(),
            args_preview,
            risk: spec.risk,
        });
        let output = ToolOutput::err(raw_err);
        rt.emit(AgentEvent::ToolCallFinished {
            session_id: session_id.to_string(),
            call_id: tc.id.clone(),
            tool_name: tc.name.clone(),
            is_error: true,
            output_preview: truncate_preview(&output.content, 240),
            diff: None,
            duration_ms: start_ts.elapsed().as_millis() as u64,
        });
        return Ok(ExecutedToolCall {
            tool_call_id: tc.id,
            tool_name: tc.name,
            arguments: tc.arguments,
            output,
            duration_ms: start_ts.elapsed().as_millis() as u64,
            was_coerced: true,
        });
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
    rt.emit(AgentEvent::ToolCallStarted {
        session_id: session_id.to_string(),
        call_id: tc.id.clone(),
        tool_name: tc.name.clone(),
        args_preview: args_preview.clone(),
        risk: spec.risk,
    });

    // Stage 3 & 4: PreToolUse hook, ExecPolicy, HITL approval, deferred activation, execution.
    let mut tool_output = authorize_and_invoke(
        rt,
        cfg,
        session_id,
        effective_permission,
        tool_ctx,
        headless_no_wait,
        &tool,
        &spec,
        &tc,
        &args_preview,
        cancel,
    )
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
        if let Some(p) = tc
            .arguments
            .get("path")
            .or_else(|| tc.arguments.get("file_path"))
            .and_then(Value::as_str)
        {
            rt.prefix_cache
                .invalidate_file(session_id, &tool_ctx.workspace_dir, p);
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
        && read_less::is_read_less_eligible(&tc.name)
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

    rt.emit(AgentEvent::ToolCallFinished {
        session_id: session_id.to_string(),
        call_id: tc.id.clone(),
        tool_name: tc.name.clone(),
        is_error: tool_output.is_error,
        duration_ms,
        diff: tool_output.diff.clone(),
        output_preview: truncate_preview(&tool_output.content, 600),
    });

    if tc.name == TOOL_SKILL_VIEW
        && !tool_output.is_error
        && let Some(allowed) = tool_output
            .metadata
            .as_ref()
            .and_then(|m| m.get("skill"))
            .and_then(|s| s.get("allowed_tools"))
            .and_then(Value::as_array)
    {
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

    Ok(ExecutedToolCall {
        tool_call_id: tc.id,
        tool_name: tc.name,
        arguments: tc.arguments,
        output: tool_output,
        duration_ms,
        was_coerced,
    })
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
}
