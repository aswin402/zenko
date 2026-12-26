//! Pure-Rust Model Context Protocol (MCP) JSON-RPC 2.0 Stdio Server (`zenko mcp`).
//! Enables ANY external AI agent (Antigravity, Claude Code, Codex, Cursor, scripts) to invoke
//! Zenko's 24/7 autonomous runtime, persistent SQLite FTS5 memory, sessions, and cron scheduler.

use crate::ipc::{ipc_call, is_daemon_offline, unwrap_ipc_result};
use anyhow::Result;
use chrono::Utc;
use croner::Cron;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use zenko_core::{
    CONTEXT_ALIAS_DEFAULT_LIMIT, CONTEXT_ID_PREFIX, CONTEXT_MANIFEST_DEFAULT_MAX_TOKENS,
    CONTEXT_OUTCOME_DEFAULT_LIMIT, CONTEXT_RETRIEVE_DEFAULT_LIMIT, CONTEXT_URI_SCHEME,
    ContextRelationKind, ContextRetrieveMode, ContextRoot, ContextTier, CronJob, CronKind,
    EVAL_DEFAULT_CASE_LIMIT, ExportFormat, ExportOptions, GOAL_LOOP_LIST_DEFAULT_LIMIT,
    GoalLoopCreateRequest, HUB_CATEGORIES, IPC_METHOD_ASK, IPC_METHOD_AUDIT_RUN,
    IPC_METHOD_CHECKPOINTS_LIST,
    IPC_METHOD_CHECKPOINTS_REWIND, IPC_METHOD_CLARIFICATION_RESOLVE,
    IPC_METHOD_CLARIFICATIONS_LIST, IPC_METHOD_CONTEXT_ALIAS_UPSERT, IPC_METHOD_CONTEXT_ALIASES,
    IPC_METHOD_CONTEXT_BROWSE, IPC_METHOD_CONTEXT_LINK, IPC_METHOD_CONTEXT_MANIFEST,
    IPC_METHOD_CONTEXT_OUTCOMES, IPC_METHOD_CONTEXT_RETRIEVE, IPC_METHOD_CONTEXT_UNLINK,
    IPC_METHOD_CRON_CREATE, IPC_METHOD_CRON_DELETE, IPC_METHOD_CRON_LIST, IPC_METHOD_CRON_RUN_NOW,
    IPC_METHOD_CRON_UPDATE, IPC_METHOD_EVAL_RUN, IPC_METHOD_EXPORT_SESSION, IPC_METHOD_GOAL_CREATE,
    IPC_METHOD_GOALS_LIST, IPC_METHOD_HOST_BOOKMARK_DIR, IPC_METHOD_HOST_REFRESH,
    IPC_METHOD_HOST_SNAPSHOT, IPC_METHOD_HUB_LIST,
    IPC_METHOD_JOBS_DELETE, IPC_METHOD_JOBS_INPUT, IPC_METHOD_JOBS_LIST, IPC_METHOD_JOBS_PRUNE,
    IPC_METHOD_JOBS_READ, IPC_METHOD_JOBS_RESTART, IPC_METHOD_JOBS_START, IPC_METHOD_JOBS_STOP,
    IPC_METHOD_JOBS_UPDATE, IPC_METHOD_JOBS_WAIT, IPC_METHOD_LOGS_QUERY, IPC_METHOD_LSP_STATUS,
    IPC_METHOD_MCP_SERVERS_LIST, IPC_METHOD_MEMORY_ADD, IPC_METHOD_MEMORY_CONSOLIDATE,
    IPC_METHOD_MEMORY_SEARCH, IPC_METHOD_MODEL_RELIABILITY, IPC_METHOD_ORCHESTRATOR_TRIAGE,
    IPC_METHOD_PACK_EXPORT, IPC_METHOD_PACK_IMPORT, IPC_METHOD_SESSION_APPROVE_PLAN,
    IPC_METHOD_SESSION_BACKGROUND, IPC_METHOD_SESSION_STEER, IPC_METHOD_SESSIONS_LIST,
    IPC_METHOD_SKILL_APPROVE, IPC_METHOD_SKILLS_LIST, IPC_METHOD_STATUS, IPC_METHOD_TASKS_DAG_LIST,
    IPC_METHOD_WORKFLOW_RUN, IPC_METHOD_WORKFLOW_SAVE, IPC_METHOD_WORKFLOWS_LIST,
    JOB_DEFAULT_LIST_LIMIT, JOB_DEFAULT_READ_BYTES, JOB_DEFAULT_WAIT_SECS, LSP_SERVER_REGISTRY,
    LogFilter, MCP_PIPE_MAX_STEPS, MCP_PROTOCOL_VERSION, MCP_SERVER_NAME, MCP_SERVER_VERSION,
    MCP_TOOL_DISPATCH, MCP_TOOL_PIPE, MEMORY_KINDS, MODEL_RELIABILITY_DEFAULT_LIMIT,
    McpToolProfile,
    PermissionMode, RewindMode, RewindRequest, SecretVault, TaskKind, ZenkoConfig, new_id,
};
use zenko_memory::{
    SnapshotManager, SqliteStore, build_context_manifest, hierarchical_retrieve,
    project_scope_for_workspace, resolve_context_uri,
};
use zenko_runtime::{AgentRuntime, TurnOptions};

struct McpToolSpec {
    name: &'static str,
    description: &'static str,
    schema_fn: fn() -> Value,
}

const MCP_TOOLS: &[McpToolSpec] = &[
    McpToolSpec {
        name: "zenko_ask",
        description: "Delegate a task or prompt to the 24/7 autonomous Zenko AI agent (uses live daemon when running, otherwise standalone). Returns session_id, reply, model, and usage.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "prompt": { "type": "string", "description": "Task or question for Zenko" },
                    "session_id": { "type": "string", "description": "Optional existing session ID to continue" },
                    "workspace": { "type": "string", "description": "Optional workspace directory override" },
                    "model": { "type": "string", "description": "Optional model ID override" },
                    "mode": { "type": "string", "enum": ["plan", "strict", "balanced", "autonomous"], "description": "Tool execution policy for this turn" }
                },
                "required": ["prompt"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_status",
        description: "Check Zenko daemon telemetry (running state, RAM RSS, uptime, daily spend, cache hit rate, active sessions).",
        schema_fn: || json!({ "type": "object", "properties": {} }),
    },
    McpToolSpec {
        name: "zenko_sessions_list",
        description: "List recent Zenko sessions with IDs, titles, channel, status, and token totals.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": "Max sessions to return (default 20)" }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_memory_search",
        description: "Search Zenko's persistent SQLite FTS5 long-term memory.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Search query (empty returns recent entries)" },
                    "limit": { "type": "integer", "description": "Max results (default 15)" }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_memory_add",
        description: "Persist a durable fact, project decision, troubleshooting case, lesson, or preference into Zenko's long-term SQLite FTS5 + TurboQuant memory.",
        schema_fn: || {
            let kinds: Vec<&str> = MEMORY_KINDS.iter().map(|k| k.id).collect();
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "content": { "type": "string" },
                    "kind": { "type": "string", "enum": kinds }
                },
                "required": ["title", "content"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_cron_list",
        description: "List all 24/7 recurring cron jobs and autonomous heartbeats.",
        schema_fn: || json!({ "type": "object", "properties": {} }),
    },
    McpToolSpec {
        name: "zenko_cron_create",
        description: "Schedule a 24/7 recurring cron job, autonomous heartbeat, or zero-token script job (`kind: script` running from ~/zenko_hub/scripts/).",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "cron_expr": { "type": "string", "description": "Standard 5-field cron expression e.g. '0 9 * * *'" },
                    "prompt": { "type": "string", "description": "Autonomous prompt to execute on schedule" },
                    "script_path": { "type": "string", "description": "Script inside ~/zenko_hub/scripts/ when kind=script" },
                    "kind": { "type": "string", "enum": ["cron", "heartbeat", "script"] }
                },
                "required": ["name", "cron_expr"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_cron_update",
        description: "Update, pause, or resume a scheduled cron/heartbeat/script job.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "name": { "type": "string" },
                    "cron_expr": { "type": "string" },
                    "prompt": { "type": "string" },
                    "script_path": { "type": "string" },
                    "enabled": { "type": "boolean" }
                },
                "required": ["id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_cron_run_now",
        description: "Trigger a scheduled cron/script job immediately.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": { "id": { "type": "string" } },
                "required": ["id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_cron_delete",
        description: "Delete a scheduled 24/7 cron job by ID.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string" }
                },
                "required": ["id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_logs_query",
        description: "Query Zenko's categorized persistent logs (session, gateway, webui, tui, cron, system) by category, level, session_id, or text search.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "category": { "type": "string", "enum": ["session", "gateway", "webui", "tui", "cron", "system"] },
                    "level": { "type": "string", "enum": ["INFO", "WARN", "ERROR"] },
                    "session_id": { "type": "string" },
                    "search": { "type": "string" },
                    "limit": { "type": "integer", "description": "Max entries to return (default 50)" }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_jobs_list",
        description: "List running and recent ZenkoTasks (filterable by category `kind` or `session_id`).",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "kind": { "type": "string", "enum": ["all", "shell", "build", "dev", "debug", "script", "cron", "browser", "subagent"] },
                    "limit": { "type": "integer", "description": "Max tasks to return (default 25)" }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_jobs_start",
        description: "Start a categorized background ZenkoTask (shell, build, dev, debug, script, etc.).",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" },
                    "kind": { "type": "string", "enum": ["shell", "build", "dev", "debug", "script", "cron", "browser", "subagent"] },
                    "label": { "type": "string" },
                    "workspace": { "type": "string" }
                },
                "required": ["command"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_jobs_input",
        description: "Write stdin text to a running background ZenkoTask.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "job_id": { "type": "string" },
                    "input": { "type": "string" }
                },
                "required": ["job_id", "input"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_jobs_update",
        description: "Update a ZenkoTask's human label or category kind.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "job_id": { "type": "string" },
                    "label": { "type": "string" },
                    "kind": { "type": "string" }
                },
                "required": ["job_id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_jobs_restart",
        description: "Restart an existing ZenkoTask with the same command, workspace, kind, and label.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": { "job_id": { "type": "string" } },
                "required": ["job_id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_jobs_delete",
        description: "Stop (if running) and delete a ZenkoTask record along with its categorized log file.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": { "job_id": { "type": "string" } },
                "required": ["job_id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_jobs_prune",
        description: "Prune finished ZenkoTasks and remove their log files (optionally filtered by kind).",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": { "kind": { "type": "string" } }
            })
        },
    },
    McpToolSpec {
        name: "zenko_hub_list",
        description: "List categorized creations stored in ~/zenko_hub/ (projects, scripts, media, artifacts).",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "category": { "type": "string", "enum": ["all", "projects", "scripts", "media", "artifacts"] },
                    "limit": { "type": "integer" }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_jobs_read",
        description: "Read streamed stdout/stderr bytes from a background job log.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "job_id": { "type": "string" },
                    "offset": { "type": "integer" },
                    "max_bytes": { "type": "integer" }
                },
                "required": ["job_id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_jobs_stop",
        description: "Stop a running background job and its process group.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "job_id": { "type": "string" }
                },
                "required": ["job_id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_jobs_wait",
        description: "Zero-CPU event-driven wait for a background job to finish (or return its latest output tail after timeout_secs).",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "job_id": { "type": "string" },
                    "timeout_secs": { "type": "integer" }
                },
                "required": ["job_id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_session_steer",
        description: "Inject non-destructive mid-flight steering guidance into an actively running Zenko session turn.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "text": { "type": "string" }
                },
                "required": ["session_id", "text"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_session_background",
        description: "Live-demote an active foreground shell command in a session to an async background job without killing it or losing output.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" }
                },
                "required": ["session_id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_orchestrator_triage",
        description: "Deterministically classify a prompt into ExecutionTier (instant | standard | orchestrated) with complexity/ambiguity score and recommended model role.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "prompt": { "type": "string" },
                    "mode": { "type": "string", "enum": ["plan", "strict", "balanced", "autonomous"] }
                },
                "required": ["prompt"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_clarifications_list",
        description: "List pending interactive clarification decision cards.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": { "session_id": { "type": "string" } }
            })
        },
    },
    McpToolSpec {
        name: "zenko_clarification_resolve",
        description: "Resolve a pending clarification decision card with a chosen option ID.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "id": { "type": "string" },
                    "selected_option_id": { "type": "string" },
                    "custom_answer": { "type": "string" }
                },
                "required": ["id", "selected_option_id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_session_tasks_list",
        description: "List durable SQLite Task DAG items (or only topologically ready tasks) for a session.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "ready_only": { "type": "boolean" }
                },
                "required": ["session_id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_checkpoints_list",
        description: "List shadow-git workspace checkpoints recorded for a session.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "limit": { "type": "integer" }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_session_rewind",
        description: "Safely rewind workspace files and/or conversation history to a checkpoint (preserving manual hand-edits by default).",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "checkpoint_id": { "type": "string" },
                    "mode": { "type": "string", "enum": ["code_and_conversation", "code_only", "conversation_only"] },
                    "files": { "type": "array", "items": { "type": "string" } },
                    "overwrite_manual_edits": { "type": "boolean" },
                    "summarize_abandoned": { "type": "boolean" }
                },
                "required": ["checkpoint_id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_plan_approve",
        description: "Approve a session's Read-Only Plan Mode blueprint and promote its permission mode.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "mode": { "type": "string", "enum": ["autonomous", "balanced", "strict"] }
                },
                "required": ["session_id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_mcp_servers_list",
        description: "List configured external MCP client servers, live connection state, and discovered deferred tools.",
        schema_fn: || json!({ "type": "object", "properties": {} }),
    },
    McpToolSpec {
        name: "zenko_lsp_status",
        description: "Inspect Zenko's pooled Language Server Protocol (LSP) status, supported languages, and active server processes.",
        schema_fn: || json!({ "type": "object", "properties": {} }),
    },
    McpToolSpec {
        name: "zenko_skills_list",
        description: "List Zenko's installed global & workspace procedural skills (including draft skills awaiting approval).",
        schema_fn: || json!({ "type": "object", "properties": {} }),
    },
    McpToolSpec {
        name: "zenko_skill_approve",
        description: "Approve and activate a pending draft procedural skill by slug.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": { "slug": { "type": "string" } },
                "required": ["slug"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_goals_list",
        description: "List Zenko's persistent 24/7 bounded autonomous Goal Loops with iteration/budget/verification status.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": { "limit": { "type": "integer" } }
            })
        },
    },
    McpToolSpec {
        name: "zenko_goal_create",
        description: "Create a persistent 24/7 verify-until-green autonomous Goal Loop.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "goal_text": { "type": "string" },
                    "verify_cmd": { "type": "array", "items": { "type": "string" } },
                    "max_iterations": { "type": "integer" },
                    "max_budget_usd": { "type": "number" }
                },
                "required": ["name", "goal_text", "verify_cmd"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_export_session",
        description: "Export a secret-scrubbed Zenko session trajectory in `jsonl`, `sharegpt`, or `markdown` format.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "format": { "type": "string", "enum": ["jsonl", "sharegpt", "markdown"] },
                    "anonymize_paths": { "type": "boolean" },
                    "include_thinking": { "type": "boolean" }
                },
                "required": ["session_id"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_context_browse",
        description: "Browse or read any unified `zenko://` context URI (including rename-proof `zenko://id/<stable_id>` aliases) at progressive zero-LLM L0/L1/L2 tiers.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "uri": { "type": "string", "description": "Context URI (default `zenko://`)" },
                    "tier": { "type": "string", "enum": ["l0", "l1", "l2"], "description": "Progressive tier (`l0` abstract, `l1` overview default, `l2` full)" }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_context_retrieve",
        description: "Run best-first hierarchical cross-store retrieval across `zenko://` (memories, skills, brain, wiki, research, OKF, sessions) with parent-to-child score propagation, 1-hop relation boosts, and an observable trajectory.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "scope": { "type": "string", "description": "Optional `zenko://...` starting scope (default `zenko://`)" },
                    "mode": { "type": "string", "enum": ["quick", "deep"] },
                    "limit": { "type": "integer" }
                },
                "required": ["query"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_context_manifest",
        description: "Build a token-budgeted broad orientation manifest across `zenko://` packed greedily by value-per-token (salience, freshness, relation centrality, optional focus).",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "scope": { "type": "string", "description": "Optional `zenko://...` scope (default `zenko://`)" },
                    "focus": { "type": "string", "description": "Optional topic focus to prioritize matching items" },
                    "max_tokens": { "type": "integer", "description": format!("Token budget (default {CONTEXT_MANIFEST_DEFAULT_MAX_TOKENS})") }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_context_link",
        description: "Create or update a typed cross-store relation edge between two `zenko://` URIs (automatically mints permanent `zenko://id/<id>` stable IDs).",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "from_uri": { "type": "string" },
                    "to_uri": { "type": "string" },
                    "kind": { "type": "string", "enum": ["derived_from", "implements", "cites", "supersedes", "contradicts", "applies_to", "related_to"] },
                    "reason": { "type": "string" },
                    "weight": { "type": "number" }
                },
                "required": ["from_uri", "to_uri"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_context_unlink",
        description: "Remove a cross-store relation edge between two `zenko://` URIs.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "from_uri": { "type": "string" },
                    "to_uri": { "type": "string" },
                    "kind": { "type": "string" }
                },
                "required": ["from_uri", "to_uri"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_context_aliases",
        description: "List rename-proof context URI aliases and permanent `zenko://id/<stable_id>` mappings (optionally filtered by canonical_uri).",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "canonical_uri": { "type": "string", "description": "Optional canonical `zenko://...` URI filter" },
                    "limit": { "type": "integer", "description": format!("Max aliases to return (default {CONTEXT_ALIAS_DEFAULT_LIMIT})") }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_context_alias_upsert",
        description: "Register or repoint a rename-proof context alias (e.g. legacy URI or `zenko://id/<id>` -> canonical `zenko://...` URI).",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "alias_uri": { "type": "string", "description": "Alias or `zenko://id/<id>` URI to redirect" },
                    "canonical_uri": { "type": "string", "description": "Target canonical `zenko://...` URI" },
                    "reason": { "type": "string", "description": "Optional reason for alias or redirect" }
                },
                "required": ["alias_uri", "canonical_uri"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_context_outcomes",
        description: "List closed-loop outcome utility scores (`context_outcomes`) learned across `zenko://` context URIs from verified turns and friction signals.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": format!("Max outcome records to return (default {CONTEXT_OUTCOME_DEFAULT_LIMIT})") }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_model_reliability",
        description: "List Universal Model Booster empirical per-(provider, model, task_kind) reliability metrics (pass rate, tool error rate, JSON coercion rate, adaptive retries, escalations, and active high-friction diet flags).",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": format!("Max model reliability rows to return (default {MODEL_RELIABILITY_DEFAULT_LIMIT})") }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_eval_run",
        description: "Run Zenko's zero-LLM deterministic Self-Improvement Benchmark & Regression Eval Harness (replays Case symptoms for Recall@K/MRR, flags skill regressions, workflow pass-rate deltas, context utility, and model reliability).",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "description": format!("Max Case/Feedback entries to replay (default {EVAL_DEFAULT_CASE_LIMIT})") }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_audit",
        description: "Run Zenko Shield zero-LLM Harness Security & Hygiene Audit across ExecPolicy, Vault/secrets, network auth, MCP servers, lifecycle hooks, skills, prompt docs, and workspace .gitignore hygiene.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "workspace": { "type": "string", "description": "Optional workspace path override" }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_pack_export",
        description: "Export a secret-scrubbed Cross-Workspace Portable Capability Pack (`.zenko-pack.json`) containing workflows, skills, OKF concepts, research topics, and cross-store relations.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "description": { "type": "string" },
                    "workflow_slugs": { "type": "array", "items": { "type": "string" } },
                    "skill_slugs": { "type": "array", "items": { "type": "string" } },
                    "okf_slugs": { "type": "array", "items": { "type": "string" } },
                    "research_slugs": { "type": "array", "items": { "type": "string" } },
                    "include_builtins": { "type": "boolean" }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_pack_import",
        description: "Safely import a `.zenko-pack.json` Capability Pack with Kahn DAG validation, ExecPolicy command auditing, skill lint checks, and Draft staging by default.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "pack": { "type": "object", "description": "Parsed CapabilityPack JSON object" },
                    "workspace_scope": { "type": "boolean" },
                    "activate": { "type": "boolean", "description": "Default false (stages workflows/skills safely as Draft)" }
                },
                "required": ["pack"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_host_snapshot",
        description: "Inspect Zenko's machine-local Host Environment Registry (`zenko://host/`): system specs, installed GUI/CLI apps, verified directory bookmarks, and learned app-task patterns.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "refresh": { "type": "boolean", "description": "Force fresh OS/XDG probe (default false)" }
                }
            })
        },
    },
    McpToolSpec {
        name: "zenko_host_bookmark_dir",
        description: "Save a verified semantic directory bookmark under `zenko://host/dirs/<alias>` (e.g. `music`, `screenshots`, `invoices`).",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "alias": { "type": "string" },
                    "path": { "type": "string" },
                    "category": { "type": "string" },
                    "description": { "type": "string" },
                    "trust_tier": { "type": "string", "enum": ["read_only", "read_write", "ask_before_write"] }
                },
                "required": ["alias", "path"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_workflows_list",
        description: "List Zenko's declarative multi-stage DAG Workflows (`zenko://workflows/<slug>`) with stage topology and aggregated pass-rate telemetry.",
        schema_fn: || json!({ "type": "object", "properties": {} }),
    },
    McpToolSpec {
        name: "zenko_workflow_save",
        description: "Validate (Kahn DAG topological check) and persist a reusable declarative multi-stage DAG Workflow under `zenko://workflows/<slug>`.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "workflow": { "type": "object", "description": "Full WorkflowSpec JSON object (`slug`, `name`, `description`, `triggers`, `stages`)" },
                    "workspace_scope": { "type": "boolean", "description": "Save into repo `.zenko/workflows/` (true) vs global `~/.zenko/workflows/` (false)" }
                },
                "required": ["workflow"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_workflow_run",
        description: "Execute a declarative multi-stage DAG Workflow (`zenko://workflows/<slug>`) in wave-parallel topological order with optional Shadow-Git checkpointing and failed-stage resume.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "slug": { "type": "string", "description": "Workflow slug to execute" },
                    "goal": { "type": "string", "description": "Optional task objective passed to agent stages" },
                    "resume_run_id": { "type": "string", "description": "Optional prior failed run ID (`wfr_...`) to skip already-succeeded stages" }
                },
                "required": ["slug"]
            })
        },
    },
    McpToolSpec {
        name: "zenko_memory_consolidate",
        description: "Run deterministic zero-LLM in-place memory consolidation (Union-Find over SimHash64 + shingle Jaccard), archiving duplicates, repointing aliases, and linking Supersedes edges.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "scope": { "type": "string", "enum": ["current", "project", "global", "all"] },
                    "dry_run": { "type": "boolean" }
                }
            })
        },
    },
    McpToolSpec {
        name: MCP_TOOL_PIPE,
        description: "Code Mode in-process pipeline executing up to 8 chained Zenko memory/context stages (`memory_search`, `faq_match`, `profile`, `retrieve`, `expand_relations`, `filter`, `pack`, `project`) in one call with zero intermediate LLM round-trips.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "steps": {
                        "type": "array",
                        "description": "Ordered pipeline stages (max 8)",
                        "items": {
                            "type": "object",
                            "properties": {
                                "op": { "type": "string", "enum": ["memory_search", "faq_match", "profile", "retrieve", "expand_relations", "filter", "pack", "project"] },
                                "query": { "type": "string" },
                                "scope": { "type": "string" },
                                "limit": { "type": "integer" },
                                "min_score": { "type": "number" },
                                "max_tokens": { "type": "integer" },
                                "contains": { "type": "string" },
                                "fields": { "type": "array", "items": { "type": "string" } }
                            },
                            "required": ["op"]
                        }
                    }
                },
                "required": ["steps"]
            })
        },
    },
    McpToolSpec {
        name: MCP_TOOL_DISPATCH,
        description: "Lazy meta-router over Zenko's full MCP tool catalog: `search` or `list` specialized tools on demand, or `call` any tool directly without paying full schema tokens upfront.",
        schema_fn: || {
            json!({
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["search", "list", "call"], "description": "Meta-router action (default `call` when `tool` is provided, else `list`)" },
                    "query": { "type": "string", "description": "Keyword filter for `search`" },
                    "tool": { "type": "string", "description": "Target MCP tool name for `call`" },
                    "arguments": { "type": "object", "description": "Arguments forwarded to `tool` on `call`" }
                }
            })
        },
    },
];

pub async fn run_mcp_stdio_with_profile(
    config_path: PathBuf,
    profile: McpToolProfile,
) -> Result<()> {
    let cfg = ZenkoConfig::load_or_default(&config_path)?;
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();

    // Dedicated blocking reader for stdin so Tokio workers never stall.
    std::thread::spawn(move || {
        let stdin = std::io::stdin();
        for line in stdin.lock().lines().map_while(std::result::Result::ok) {
            let trimmed = line.trim().to_string();
            if !trimmed.is_empty() && tx.send(trimmed).is_err() {
                break;
            }
        }
    });

    let mut lazy_runtime: Option<Arc<AgentRuntime>> = None;
    let stdout = std::io::stdout();

    while let Some(raw_line) = rx.recv().await {
        let req: Value = match serde_json::from_str(&raw_line) {
            Ok(v) => v,
            Err(e) => {
                let err_resp = jsonrpc_error(Value::Null, -32700, &format!("parse error: {e}"));
                write_json_line(&stdout, &err_resp)?;
                continue;
            }
        };

        let id = req.get("id").cloned();
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

        // JSON-RPC notifications have no `id` and expect no response.
        if id.is_none() {
            continue;
        }
        let req_id = id.unwrap_or(Value::Null);

        let response = dispatch_mcp_request_with_profile(
            &config_path,
            &cfg,
            &mut lazy_runtime,
            req_id,
            method,
            params,
            profile,
        )
        .await;
        write_json_line(&stdout, &response)?;
    }

    Ok(())
}

fn write_json_line(stdout: &std::io::Stdout, val: &Value) -> Result<()> {
    let mut lock = stdout.lock();
    let encoded = serde_json::to_string(val)?;
    writeln!(lock, "{encoded}")?;
    lock.flush()?;
    Ok(())
}

fn jsonrpc_ok(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn jsonrpc_error(id: Value, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

fn mcp_tools_list_payload_for_profile(profile: McpToolProfile) -> Value {
    let tools: Vec<Value> = MCP_TOOLS
        .iter()
        .filter(|spec| profile.includes_tool(spec.name))
        .map(|spec| {
            json!({
                "name": spec.name,
                "description": spec.description,
                "inputSchema": (spec.schema_fn)(),
            })
        })
        .collect();
    json!({
        "tools": tools,
        "profile": profile.as_str(),
        "totalCatalogTools": MCP_TOOLS.len(),
    })
}

fn mcp_resources_list_payload() -> Value {
    let mut resources: Vec<Value> = ContextRoot::ALL
        .iter()
        .map(|root| {
            json!({
                "uri": format!("{CONTEXT_URI_SCHEME}{}", root.as_str()),
                "name": format!("zenko://{}", root.as_str()),
                "description": root.description(),
                "mimeType": "text/markdown",
            })
        })
        .collect();
    for doc in ["USER.md", "MEMORY.md", zenko_core::PROJECT_MEMORY_DOC_NAME] {
        resources.push(json!({
            "uri": format!("{CONTEXT_URI_SCHEME}memories/docs/{doc}"),
            "name": doc,
            "description": format!("Curated Zenko memory document `{doc}`"),
            "mimeType": "text/markdown",
        }));
    }
    json!({ "resources": resources })
}

fn mcp_resource_templates_payload() -> Value {
    json!({
        "resourceTemplates": [
            {
                "uriTemplate": format!("{CONTEXT_URI_SCHEME}{{root}}/{{path}}"),
                "name": "Zenko Unified Context Node",
                "description": "Read any node across memories, skills, brain, wiki, research, knowledge, or sessions (append `?tier=l0|l1|l2` for progressive tier).",
                "mimeType": "text/markdown",
            },
            {
                "uriTemplate": format!("{CONTEXT_ID_PREFIX}{{stable_id}}"),
                "name": "Zenko Permanent Stable Context ID",
                "description": "Resolve a rename-proof stable context identifier (append `?tier=l0|l1|l2` for progressive tier).",
                "mimeType": "text/markdown",
            }
        ]
    })
}

fn split_resource_uri_and_tier(raw_uri: &str) -> (&str, ContextTier) {
    match raw_uri.trim().split_once('?') {
        Some((base, qs)) => {
            let tier = qs
                .split('&')
                .filter_map(|pair| pair.split_once('='))
                .find(|(k, _)| k.trim().eq_ignore_ascii_case("tier"))
                .and_then(|(_, v)| ContextTier::parse(v))
                .unwrap_or(ContextTier::L1);
            (base.trim(), tier)
        }
        None => (raw_uri.trim(), ContextTier::L1),
    }
}

async fn read_mcp_context_resource(
    cfg: &ZenkoConfig,
    raw_uri: &str,
) -> Result<Value> {
    let (base_uri, tier) = split_resource_uri_and_tier(raw_uri);
    let node_val = match ipc_call(
        cfg,
        IPC_METHOD_CONTEXT_BROWSE,
        json!({ "uri": base_uri, "tier": tier.as_str() }),
    )
    .await
    {
        Ok(resp) => unwrap_ipc_result(resp)?,
        Err(_) => {
            let store = SqliteStore::open(&cfg.db_path())?;
            let snaps = SnapshotManager::new(cfg.resolved_data_dir(), cfg.resolved_workspace_dir())
                .with_hub_dir(cfg.resolved_hub_dir());
            let node = resolve_context_uri(&store, &snaps, &cfg.skills, base_uri, tier)?;
            serde_json::to_value(node)?
        }
    };
    let uri = node_val
        .get("uri")
        .and_then(Value::as_str)
        .unwrap_or(base_uri);
    let text = node_val
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or("");
    Ok(json!({
        "contents": [{
            "uri": uri,
            "mimeType": "text/markdown",
            "text": text,
        }]
    }))
}

#[cfg(test)]
async fn dispatch_mcp_request(
    config_path: &Path,
    cfg: &ZenkoConfig,
    lazy_runtime: &mut Option<Arc<AgentRuntime>>,
    id: Value,
    method: &str,
    params: Value,
) -> Value {
    dispatch_mcp_request_with_profile(
        config_path,
        cfg,
        lazy_runtime,
        id,
        method,
        params,
        McpToolProfile::Full,
    )
    .await
}

async fn dispatch_mcp_request_with_profile(
    config_path: &Path,
    cfg: &ZenkoConfig,
    lazy_runtime: &mut Option<Arc<AgentRuntime>>,
    id: Value,
    method: &str,
    params: Value,
    profile: McpToolProfile,
) -> Value {
    match method {
        "initialize" => jsonrpc_ok(
            id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": {},
                    "resources": {}
                },
                "serverInfo": {
                    "name": MCP_SERVER_NAME,
                    "version": MCP_SERVER_VERSION,
                    "profile": profile.as_str(),
                }
            }),
        ),
        "ping" => jsonrpc_ok(id, json!({})),
        "resources/list" => jsonrpc_ok(id, mcp_resources_list_payload()),
        "resources/templates/list" => jsonrpc_ok(id, mcp_resource_templates_payload()),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            match read_mcp_context_resource(cfg, uri).await {
                Ok(payload) => jsonrpc_ok(id, payload),
                Err(e) => jsonrpc_error(id, -32002, &e.to_string()),
            }
        }
        "tools/list" => jsonrpc_ok(id, mcp_tools_list_payload_for_profile(profile)),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match execute_mcp_tool(config_path, cfg, lazy_runtime, name, args).await {
                Ok(data) => {
                    let text = serde_json::to_string_pretty(&data).unwrap_or_else(|_| data.to_string());
                    jsonrpc_ok(
                        id,
                        json!({
                            "content": [{ "type": "text", "text": text }],
                            "structuredContent": data,
                            "isError": false
                        }),
                    )
                }
                Err(e) => jsonrpc_ok(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": format!("Error: {e}") }],
                        "isError": true
                    }),
                ),
            }
        }
        other => jsonrpc_error(id, -32601, &format!("method not found: {other}")),
    }
}

fn get_or_build_runtime(
    lazy_runtime: &mut Option<Arc<AgentRuntime>>,
    config_path: &Path,
    cfg: &ZenkoConfig,
) -> Result<Arc<AgentRuntime>> {
    if let Some(existing) = lazy_runtime {
        return Ok(existing.clone());
    }
    let (built, _logs) = AgentRuntime::build(config_path.to_path_buf(), cfg.clone())?;
    *lazy_runtime = Some(built.clone());
    Ok(built)
}

async fn execute_mcp_tool(
    config_path: &Path,
    cfg: &ZenkoConfig,
    lazy_runtime: &mut Option<Arc<AgentRuntime>>,
    name: &str,
    args: Value,
) -> Result<Value> {
    match name {
        "zenko_status" => match ipc_call(cfg, IPC_METHOD_STATUS, json!({})).await {
            Ok(resp) => {
                let telemetry = unwrap_ipc_result(resp)?;
                Ok(json!({ "running": true, "telemetry": telemetry }))
            }
            Err(_) => Ok(json!({
                "running": false,
                "config": config_path.display().to_string(),
                "hint": "Start Zenko WebUI & 24/7 daemon with `zenko web`."
            })),
        },
        "zenko_sessions_list" => {
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20);
            match ipc_call(cfg, IPC_METHOD_SESSIONS_LIST, json!({ "limit": limit })).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(cfg.db_path())?;
                    Ok(serde_json::to_value(store.list_sessions(limit as usize)?)?)
                }
            }
        }
        "zenko_memory_search" => {
            let query = args.get("query").and_then(Value::as_str).unwrap_or("");
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(15);
            match ipc_call(
                cfg,
                IPC_METHOD_MEMORY_SEARCH,
                json!({ "query": query, "limit": limit }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(cfg.db_path())?;
                    Ok(serde_json::to_value(
                        store.search_memory_fts(query, limit as usize)?,
                    )?)
                }
            }
        }
        "zenko_memory_add" => {
            let title = args.get("title").and_then(Value::as_str).unwrap_or("Note");
            let content = args
                .get("content")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `content`"))?;
            let kind = args.get("kind").and_then(Value::as_str).unwrap_or("fact");
            match ipc_call(
                cfg,
                IPC_METHOD_MEMORY_ADD,
                json!({ "title": title, "content": content, "kind": kind }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(e) if is_daemon_offline(&e) => {
                    let store = SqliteStore::open(cfg.db_path())?;
                    let vault = SecretVault::open(cfg.vault_path(), cfg.vault_key_path());
                    let vault_secrets = vault.all_values();
                    let res = store.upsert_memory_dedup_with_secrets(
                        zenko_core::MEMORY_SCOPE_GLOBAL,
                        kind,
                        title,
                        content,
                        1.0,
                        None,
                        None,
                        cfg.memory.dedup_enabled,
                        &vault_secrets,
                    )?;
                    let uri = format!("{CONTEXT_URI_SCHEME}memories/{}", res.entry.id);
                    let stable_id = store.ensure_stable_id_for_uri(&uri).ok();
                    let mut val = serde_json::to_value(&res.entry)?;
                    if let Some(obj) = val.as_object_mut() {
                        obj.insert("uri".to_string(), json!(uri));
                        if let Some(ref sid) = stable_id {
                            obj.insert("stable_id".to_string(), json!(sid));
                            obj.insert(
                                "stable_uri".to_string(),
                                json!(format!("{CONTEXT_ID_PREFIX}{sid}")),
                            );
                        }
                    }
                    Ok(val)
                }
                Err(e) => Err(e),
            }
        }
        "zenko_cron_list" => match ipc_call(cfg, IPC_METHOD_CRON_LIST, json!({})).await {
            Ok(resp) => unwrap_ipc_result(resp),
            Err(_) => {
                let store = SqliteStore::open(cfg.db_path())?;
                Ok(serde_json::to_value(store.list_cron_jobs()?)?)
            }
        },
        "zenko_cron_create" => {
            let name_arg = args.get("name").and_then(Value::as_str).unwrap_or("Scheduled Task");
            let expr = args
                .get("cron_expr")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `cron_expr`"))?;
            let prompt = args.get("prompt").and_then(Value::as_str).unwrap_or("");
            let script_path = args
                .get("script_path")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let workflow_slug = args
                .get("workflow_slug")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(String::from);
            let kind = args.get("kind").and_then(Value::as_str).unwrap_or("cron");
            match ipc_call(
                cfg,
                IPC_METHOD_CRON_CREATE,
                json!({
                    "name": name_arg,
                    "cron_expr": expr,
                    "prompt": prompt,
                    "script_path": script_path,
                    "workflow_slug": workflow_slug,
                    "kind": kind
                }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let parsed = Cron::new(expr)
                        .parse()
                        .map_err(|e| anyhow::anyhow!("invalid cron expression: {e}"))?;
                    let store = SqliteStore::open(cfg.db_path())?;
                    let job = CronJob {
                        id: new_id(),
                        name: name_arg.to_string(),
                        cron_expr: expr.to_string(),
                        kind: CronKind::from_str_loose(kind),
                        prompt: prompt.to_string(),
                        script_path,
                        workflow_slug,
                        target_channel: "mcp".into(),
                        target_chat_id: None,
                        target_thread_id: None,
                        enabled: true,
                        next_run_at: parsed.find_next_occurrence(&Utc::now(), false).ok(),
                        last_run_at: None,
                        last_status: None,
                    };
                    store.upsert_cron_job(&job)?;
                    Ok(serde_json::to_value(job)?)
                }
            }
        }
        "zenko_cron_update" => {
            let resp = ipc_call(cfg, IPC_METHOD_CRON_UPDATE, args).await?;
            unwrap_ipc_result(resp)
        }
        "zenko_cron_run_now" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `id`"))?;
            let resp = ipc_call(cfg, IPC_METHOD_CRON_RUN_NOW, json!({ "id": id })).await?;
            unwrap_ipc_result(resp)
        }
        "zenko_cron_delete" => {
            let id = args
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `id`"))?;
            match ipc_call(cfg, IPC_METHOD_CRON_DELETE, json!({ "id": id })).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(cfg.db_path())?;
                    Ok(json!({ "deleted": store.delete_cron_job(id)? }))
                }
            }
        }
        "zenko_logs_query" => {
            let mut filter: LogFilter = serde_json::from_value(args).unwrap_or_default();
            if filter.limit.is_none() {
                filter.limit = Some(50);
            }
            match ipc_call(cfg, IPC_METHOD_LOGS_QUERY, serde_json::to_value(&filter)?).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(cfg.db_path())?;
                    Ok(serde_json::to_value(store.query_logs(&filter)?)?)
                }
            }
        }
        "zenko_jobs_list" => {
            let sid = args.get("session_id").and_then(Value::as_str);
            let kind = args
                .get("kind")
                .and_then(Value::as_str)
                .and_then(TaskKind::parse_filter);
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(JOB_DEFAULT_LIST_LIMIT as u64);
            match ipc_call(
                cfg,
                IPC_METHOD_JOBS_LIST,
                json!({ "session_id": sid, "kind": kind.map(TaskKind::as_str), "limit": limit }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(cfg.db_path())?;
                    Ok(serde_json::to_value(store.list_jobs(sid, kind, limit as usize)?)?)
                }
            }
        }
        "zenko_jobs_start" => {
            let resp = ipc_call(cfg, IPC_METHOD_JOBS_START, args).await?;
            unwrap_ipc_result(resp)
        }
        "zenko_jobs_input" => {
            let resp = ipc_call(cfg, IPC_METHOD_JOBS_INPUT, args).await?;
            unwrap_ipc_result(resp)
        }
        "zenko_jobs_update" => {
            let resp = ipc_call(cfg, IPC_METHOD_JOBS_UPDATE, args).await?;
            unwrap_ipc_result(resp)
        }
        "zenko_jobs_restart" => {
            let resp = ipc_call(cfg, IPC_METHOD_JOBS_RESTART, args).await?;
            unwrap_ipc_result(resp)
        }
        "zenko_jobs_delete" => {
            let resp = ipc_call(cfg, IPC_METHOD_JOBS_DELETE, args).await?;
            unwrap_ipc_result(resp)
        }
        "zenko_jobs_prune" => {
            let resp = ipc_call(cfg, IPC_METHOD_JOBS_PRUNE, args).await?;
            unwrap_ipc_result(resp)
        }
        "zenko_hub_list" => {
            let cat = args
                .get("category")
                .and_then(Value::as_str)
                .map(String::from);
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(100) as usize;
            match ipc_call(cfg, IPC_METHOD_HUB_LIST, args).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let root = cfg.ensure_hub_layout()?;
                    let entries = cfg.list_hub_entries(cat.as_deref(), limit)?;
                    Ok(json!({
                        "hub_dir": root.display().to_string(),
                        "categories": HUB_CATEGORIES,
                        "entries": entries,
                    }))
                }
            }
        }
        "zenko_jobs_read" => {
            let job_id = args
                .get("job_id")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `job_id`"))?;
            let offset = args.get("offset").and_then(Value::as_u64);
            let max_bytes = args
                .get("max_bytes")
                .and_then(Value::as_u64)
                .unwrap_or(JOB_DEFAULT_READ_BYTES as u64);
            match ipc_call(
                cfg,
                IPC_METHOD_JOBS_READ,
                json!({ "job_id": job_id, "offset": offset, "max_bytes": max_bytes }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(cfg.db_path())?;
                    let job = store
                        .get_job(job_id)?
                        .ok_or_else(|| anyhow::anyhow!("job `{job_id}` not found"))?;
                    Ok(serde_json::to_value(
                        zenko_runtime::read_job_log_slice_sync(job, offset, max_bytes as usize)?,
                    )?)
                }
            }
        }
        "zenko_jobs_stop" => {
            let job_id = args
                .get("job_id")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `job_id`"))?;
            let resp = ipc_call(cfg, IPC_METHOD_JOBS_STOP, json!({ "job_id": job_id })).await?;
            unwrap_ipc_result(resp)
        }
        "zenko_jobs_wait" => {
            let job_id = args
                .get("job_id")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `job_id`"))?;
            let timeout_secs = args
                .get("timeout_secs")
                .and_then(Value::as_u64)
                .unwrap_or(JOB_DEFAULT_WAIT_SECS);
            let resp = ipc_call(
                cfg,
                IPC_METHOD_JOBS_WAIT,
                json!({ "job_id": job_id, "timeout_secs": timeout_secs }),
            )
            .await?;
            unwrap_ipc_result(resp)
        }
        "zenko_session_steer" => {
            let sid = args
                .get("session_id")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `session_id`"))?;
            let text = args
                .get("text")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `text`"))?;
            let resp = ipc_call(
                cfg,
                IPC_METHOD_SESSION_STEER,
                json!({ "session_id": sid, "text": text }),
            )
            .await?;
            unwrap_ipc_result(resp)
        }
        "zenko_session_background" => {
            let sid = args
                .get("session_id")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `session_id`"))?;
            let resp = ipc_call(
                cfg,
                IPC_METHOD_SESSION_BACKGROUND,
                json!({ "session_id": sid }),
            )
            .await?;
            unwrap_ipc_result(resp)
        }
        "zenko_orchestrator_triage" => {
            let prompt = args
                .get("prompt")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let mode = args.get("mode").and_then(Value::as_str).map(String::from);
            match ipc_call(cfg, IPC_METHOD_ORCHESTRATOR_TRIAGE, args).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let report = zenko_runtime::orchestrator::triage::classify_turn(
                        &zenko_runtime::orchestrator::triage::TriageInput {
                            prompt: &prompt,
                            prior_turn_errors: 0,
                            permission_mode: mode
                                .as_deref()
                                .map(PermissionMode::from_str_loose)
                                .unwrap_or(cfg.policy.mode),
                            has_fast_model: !cfg.provider.fast_model.trim().is_empty(),
                            has_plan_model: !cfg.provider.plan_model.trim().is_empty(),
                        },
                    );
                    Ok(serde_json::to_value(report)?)
                }
            }
        }
        "zenko_clarifications_list" => {
            let resp = ipc_call(cfg, IPC_METHOD_CLARIFICATIONS_LIST, args).await?;
            unwrap_ipc_result(resp)
        }
        "zenko_clarification_resolve" => {
            let resp = ipc_call(cfg, IPC_METHOD_CLARIFICATION_RESOLVE, args).await?;
            unwrap_ipc_result(resp)
        }
        "zenko_session_tasks_list" => {
            let sid = args
                .get("session_id")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `session_id`"))?
                .to_string();
            let ready_only = args
                .get("ready_only")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            match ipc_call(cfg, IPC_METHOD_TASKS_DAG_LIST, args).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(cfg.db_path())?;
                    let tasks = store.list_session_tasks(&sid)?;
                    let out = match ready_only {
                        true => zenko_runtime::orchestrator::compute_ready_session_tasks(&tasks),
                        false => tasks,
                    };
                    Ok(serde_json::to_value(out)?)
                }
            }
        }
        "zenko_checkpoints_list" => {
            let sid = args
                .get("session_id")
                .and_then(Value::as_str)
                .map(String::from);
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(zenko_core::CHECKPOINT_LIST_DEFAULT_LIMIT as u64)
                as usize;
            match ipc_call(cfg, IPC_METHOD_CHECKPOINTS_LIST, args).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(cfg.db_path())?;
                    Ok(serde_json::to_value(
                        store.list_checkpoints(sid.as_deref(), limit)?,
                    )?)
                }
            }
        }
        "zenko_session_rewind" => {
            let cp_id = args
                .get("checkpoint_id")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `checkpoint_id`"))?
                .to_string();
            match ipc_call(cfg, IPC_METHOD_CHECKPOINTS_REWIND, args.clone()).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(e) if is_daemon_offline(&e) => {
                    let rt = get_or_build_runtime(lazy_runtime, config_path, cfg)?;
                    let mode = args
                        .get("mode")
                        .and_then(Value::as_str)
                        .map(RewindMode::from_str_loose)
                        .unwrap_or(RewindMode::CodeAndConversation);
                    let files = args
                        .get("files")
                        .and_then(Value::as_array)
                        .map(|arr| {
                            arr.iter()
                                .filter_map(Value::as_str)
                                .map(String::from)
                                .collect()
                        })
                        .unwrap_or_default();
                    let overwrite_manual_edits = args
                        .get("overwrite_manual_edits")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let summarize_abandoned = args
                        .get("summarize_abandoned")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    let rep = rt
                        .rewind_checkpoint(&RewindRequest {
                            checkpoint_id: cp_id,
                            mode,
                            files,
                            overwrite_manual_edits,
                            summarize_abandoned,
                        })
                        .await?;
                    Ok(serde_json::to_value(rep)?)
                }
                Err(e) => Err(e),
            }
        }
        "zenko_plan_approve" => {
            let sid = args
                .get("session_id")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `session_id`"))?
                .to_string();
            let mode = args
                .get("mode")
                .and_then(Value::as_str)
                .unwrap_or("autonomous")
                .to_string();
            match ipc_call(cfg, IPC_METHOD_SESSION_APPROVE_PLAN, args).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let rt = get_or_build_runtime(lazy_runtime, config_path, cfg)?;
                    let (sess, task_count) =
                        rt.approve_session_plan(&sid, PermissionMode::from_str_loose(&mode))?;
                    Ok(json!({ "session": sess, "task_count": task_count }))
                }
            }
        }
        "zenko_mcp_servers_list" => match ipc_call(cfg, IPC_METHOD_MCP_SERVERS_LIST, json!({})).await {
            Ok(resp) => unwrap_ipc_result(resp),
            Err(_) => {
                let rt = get_or_build_runtime(lazy_runtime, config_path, cfg)?;
                Ok(json!({
                    "servers": rt.mcp_clients.list_status().await,
                    "configs": rt.mcp_clients.configs(),
                }))
            }
        },
        "zenko_lsp_status" => match ipc_call(cfg, IPC_METHOD_LSP_STATUS, json!({})).await {
            Ok(resp) => {
                let mut val = unwrap_ipc_result(resp)?;
                if let Some(obj) = val.as_object_mut() {
                    obj.insert("registry".into(), serde_json::to_value(LSP_SERVER_REGISTRY)?);
                }
                Ok(val)
            }
            Err(_) => Ok(json!({
                "enabled": cfg.lsp.enabled,
                "idle_timeout_secs": cfg.lsp.idle_timeout_secs,
                "registry": LSP_SERVER_REGISTRY,
                "active": [],
            })),
        },
        "zenko_ask" => {
            let prompt = args
                .get("prompt")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| anyhow::anyhow!("missing `prompt`"))?;
            let session_id = args.get("session_id").and_then(Value::as_str);
            let workspace = args.get("workspace").and_then(Value::as_str);
            let model = args.get("model").and_then(Value::as_str);
            let mode = args.get("mode").and_then(Value::as_str);

            match ipc_call(
                cfg,
                IPC_METHOD_ASK,
                json!({
                    "prompt": prompt,
                    "session_id": session_id,
                    "workspace": workspace,
                    "model": model,
                    "mode": mode,
                    "headless_no_wait": true,
                }),
            )
            .await
            {
                Ok(resp) => return unwrap_ipc_result(resp),
                Err(e) if is_daemon_offline(&e) => {}
                Err(e) => return Err(e),
            }

            let rt = get_or_build_runtime(lazy_runtime, config_path, cfg)?;
            let perm = mode.map(PermissionMode::from_str_loose);
            let sid = match session_id {
                Some(id) => id.to_string(),
                None => rt
                    .store
                    .create_session("MCP Session", "mcp", None, None, perm.unwrap_or(cfg.policy.mode))?
                    .id,
            };
            let turn = rt
                .run_turn_with_options(
                    &sid,
                    prompt,
                    TurnOptions {
                        parent_event_override: None,
                        workspace_override: workspace.map(PathBuf::from),
                        model_override: model.map(String::from),
                        permission_override: perm,
                        headless_no_wait: true,
                        ..TurnOptions::default()
                    },
                )
                .await?;
            Ok(serde_json::to_value(turn)?)
        }
        "zenko_skills_list" => {
            if let Ok(resp) = ipc_call(cfg, IPC_METHOD_SKILLS_LIST, json!({})).await {
                return unwrap_ipc_result(resp);
            }
            let mgr = SnapshotManager::new(cfg.resolved_data_dir(), cfg.resolved_workspace_dir())
                .with_hub_dir(cfg.resolved_hub_dir());
            Ok(serde_json::to_value(mgr.list_skills_with_config(&cfg.skills)?)?)
        }
        "zenko_skill_approve" => {
            let slug = args
                .get("slug")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| anyhow::anyhow!("missing `slug`"))?;
            if let Ok(resp) = ipc_call(cfg, IPC_METHOD_SKILL_APPROVE, json!({ "slug": slug })).await
            {
                return unwrap_ipc_result(resp);
            }
            let mgr = SnapshotManager::new(cfg.resolved_data_dir(), cfg.resolved_workspace_dir())
                .with_hub_dir(cfg.resolved_hub_dir());
            let (doc, snap) = mgr.approve_skill(slug, cfg.skills.max_history_snapshots)?;
            Ok(json!({ "skill": doc, "snapshot": snap }))
        }
        "zenko_goals_list" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(GOAL_LOOP_LIST_DEFAULT_LIMIT as u64) as usize;
            if let Ok(resp) = ipc_call(cfg, IPC_METHOD_GOALS_LIST, json!({ "limit": limit })).await
            {
                return unwrap_ipc_result(resp);
            }
            let store = SqliteStore::open(cfg.db_path())?;
            Ok(serde_json::to_value(store.list_goal_loops(limit)?)?)
        }
        "zenko_goal_create" => {
            let req: GoalLoopCreateRequest = serde_json::from_value(args)?;
            match ipc_call(cfg, IPC_METHOD_GOAL_CREATE, serde_json::to_value(&req)?).await {
                Ok(resp) => return unwrap_ipc_result(resp),
                Err(e) if is_daemon_offline(&e) => {}
                Err(e) => return Err(e),
            }
            let rt = get_or_build_runtime(lazy_runtime, config_path, cfg)?;
            Ok(serde_json::to_value(rt.create_goal_loop(req)?)?)
        }
        "zenko_export_session" => {
            let sid = args
                .get("session_id")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .ok_or_else(|| anyhow::anyhow!("missing `session_id`"))?;
            let opts = ExportOptions {
                format: ExportFormat::from_str_loose(
                    args.get("format").and_then(Value::as_str).unwrap_or("jsonl"),
                ),
                anonymize_paths: args
                    .get("anonymize_paths")
                    .and_then(Value::as_bool)
                    .unwrap_or(true),
                include_thinking: args
                    .get("include_thinking")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                ..ExportOptions::default()
            };
            if let Ok(resp) = ipc_call(
                cfg,
                IPC_METHOD_EXPORT_SESSION,
                json!({ "session_id": sid, "options": opts }),
            )
            .await
            {
                return unwrap_ipc_result(resp);
            }
            let store = SqliteStore::open(cfg.db_path())?;
            let vault = SecretVault::open(cfg.vault_path(), cfg.vault_key_path());
            let home = zenko_core::expand_tilde("~");
            let rep = zenko_runtime::export_session(
                &store,
                sid,
                &opts,
                &vault.all_values(),
                Some(&home),
            )?;
            Ok(serde_json::to_value(rep)?)
        }
        "zenko_context_browse" => {
            let uri = args
                .get("uri")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(CONTEXT_URI_SCHEME);
            let tier = args
                .get("tier")
                .and_then(Value::as_str)
                .and_then(ContextTier::parse)
                .unwrap_or(ContextTier::L1);
            match ipc_call(
                cfg,
                IPC_METHOD_CONTEXT_BROWSE,
                json!({ "uri": uri, "tier": tier.as_str() }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(&cfg.db_path())?;
                    let snaps = SnapshotManager::new(
                        cfg.resolved_data_dir(),
                        cfg.resolved_workspace_dir(),
                    )
                    .with_hub_dir(cfg.resolved_hub_dir());
                    let node = resolve_context_uri(&store, &snaps, &cfg.skills, uri, tier)?;
                    Ok(serde_json::to_value(node)?)
                }
            }
        }
        "zenko_context_retrieve" => {
            let query = args
                .get("query")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `query`"))?;
            let scope = args
                .get("scope")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(CONTEXT_URI_SCHEME);
            let mode = args
                .get("mode")
                .and_then(Value::as_str)
                .map(ContextRetrieveMode::parse)
                .unwrap_or(ContextRetrieveMode::Quick);
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(CONTEXT_RETRIEVE_DEFAULT_LIMIT as u64) as usize;
            match ipc_call(
                cfg,
                IPC_METHOD_CONTEXT_RETRIEVE,
                json!({ "query": query, "scope": scope, "mode": mode.as_str(), "limit": limit }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(&cfg.db_path())?;
                    let snaps = SnapshotManager::new(
                        cfg.resolved_data_dir(),
                        cfg.resolved_workspace_dir(),
                    )
                    .with_hub_dir(cfg.resolved_hub_dir());
                    let res = hierarchical_retrieve(
                        &store,
                        &snaps,
                        &cfg.skills,
                        query,
                        scope,
                        mode,
                        limit,
                    )?;
                    Ok(serde_json::to_value(res)?)
                }
            }
        }
        "zenko_context_manifest" => {
            let scope = args
                .get("scope")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(CONTEXT_URI_SCHEME);
            let focus = args.get("focus").and_then(Value::as_str);
            let max_tokens = args
                .get("max_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(CONTEXT_MANIFEST_DEFAULT_MAX_TOKENS as u64)
                as usize;
            match ipc_call(
                cfg,
                IPC_METHOD_CONTEXT_MANIFEST,
                json!({ "scope": scope, "focus": focus, "max_tokens": max_tokens }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(&cfg.db_path())?;
                    let snaps = SnapshotManager::new(
                        cfg.resolved_data_dir(),
                        cfg.resolved_workspace_dir(),
                    )
                    .with_hub_dir(cfg.resolved_hub_dir());
                    let manifest = build_context_manifest(
                        &store,
                        &snaps,
                        &cfg.skills,
                        scope,
                        focus,
                        max_tokens,
                    )?;
                    Ok(serde_json::to_value(manifest)?)
                }
            }
        }
        "zenko_context_link" => {
            let from_uri = args
                .get("from_uri")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `from_uri`"))?;
            let to_uri = args
                .get("to_uri")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `to_uri`"))?;
            let kind = args
                .get("kind")
                .and_then(Value::as_str)
                .map(ContextRelationKind::parse)
                .unwrap_or(ContextRelationKind::RelatedTo);
            let reason = args.get("reason").and_then(Value::as_str).unwrap_or("");
            let weight = args.get("weight").and_then(Value::as_f64);
            match ipc_call(
                cfg,
                IPC_METHOD_CONTEXT_LINK,
                json!({
                    "from_uri": from_uri,
                    "to_uri": to_uri,
                    "kind": kind.as_str(),
                    "reason": reason,
                    "weight": weight,
                }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(&cfg.db_path())?;
                    let rel = store.upsert_context_relation(from_uri, to_uri, kind, reason, weight)?;
                    Ok(serde_json::to_value(rel)?)
                }
            }
        }
        "zenko_context_unlink" => {
            let from_uri = args
                .get("from_uri")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `from_uri`"))?;
            let to_uri = args
                .get("to_uri")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `to_uri`"))?;
            let kind = args
                .get("kind")
                .and_then(Value::as_str)
                .map(ContextRelationKind::parse);
            match ipc_call(
                cfg,
                IPC_METHOD_CONTEXT_UNLINK,
                json!({
                    "from_uri": from_uri,
                    "to_uri": to_uri,
                    "kind": kind.map(|k| k.as_str()),
                }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(&cfg.db_path())?;
                    let removed = store.delete_context_relation(from_uri, to_uri, kind)?;
                    Ok(json!({ "removed": removed }))
                }
            }
        }
        "zenko_context_aliases" => {
            let canonical_uri = args
                .get("canonical_uri")
                .or_else(|| args.get("uri"))
                .and_then(Value::as_str);
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(CONTEXT_ALIAS_DEFAULT_LIMIT as u64) as usize;
            match ipc_call(
                cfg,
                IPC_METHOD_CONTEXT_ALIASES,
                json!({ "canonical_uri": canonical_uri, "limit": limit }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(&cfg.db_path())?;
                    let aliases = store.list_context_aliases(canonical_uri, limit)?;
                    Ok(json!({ "aliases": aliases }))
                }
            }
        }
        "zenko_context_alias_upsert" => {
            let alias_uri = args
                .get("alias_uri")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `alias_uri`"))?;
            let canonical_uri = args
                .get("canonical_uri")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `canonical_uri`"))?;
            let reason = args.get("reason").and_then(Value::as_str).unwrap_or("");
            match ipc_call(
                cfg,
                IPC_METHOD_CONTEXT_ALIAS_UPSERT,
                json!({
                    "alias_uri": alias_uri,
                    "canonical_uri": canonical_uri,
                    "reason": reason,
                }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(&cfg.db_path())?;
                    let alias = store.upsert_context_alias(alias_uri, canonical_uri, reason)?;
                    Ok(serde_json::to_value(alias)?)
                }
            }
        }
        "zenko_context_outcomes" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(CONTEXT_OUTCOME_DEFAULT_LIMIT as u64) as usize;
            match ipc_call(cfg, IPC_METHOD_CONTEXT_OUTCOMES, json!({ "limit": limit })).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(&cfg.db_path())?;
                    let outcomes = store.list_context_outcomes(limit)?;
                    Ok(json!({ "outcomes": outcomes }))
                }
            }
        }
        "zenko_model_reliability" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(MODEL_RELIABILITY_DEFAULT_LIMIT as u64) as usize;
            match ipc_call(cfg, IPC_METHOD_MODEL_RELIABILITY, json!({ "limit": limit })).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(&cfg.db_path())?;
                    let models = store.list_model_reliability(limit)?;
                    Ok(json!({ "models": models }))
                }
            }
        }
        "zenko_eval_run" => {
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(EVAL_DEFAULT_CASE_LIMIT as u64) as usize;
            match ipc_call(cfg, IPC_METHOD_EVAL_RUN, json!({ "limit": limit })).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(&cfg.db_path())?;
                    let ws = cfg.resolved_workspace_dir();
                    let snaps = SnapshotManager::new(cfg.resolved_data_dir(), &ws)
                        .with_hub_dir(cfg.resolved_hub_dir());
                    let report = zenko_runtime::run_self_improvement_eval(
                        &store,
                        &snaps,
                        &cfg.skills,
                        &ws,
                        limit,
                    )?;
                    Ok(serde_json::to_value(report)?)
                }
            }
        }
        "zenko_audit" => {
            let ws_arg = args.get("workspace").and_then(Value::as_str);
            let params = match ws_arg {
                Some(w) => json!({ "workspace": w }),
                None => json!({}),
            };
            match ipc_call(cfg, IPC_METHOD_AUDIT_RUN, params).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let ws = ws_arg
                        .map(std::path::PathBuf::from)
                        .unwrap_or_else(|| cfg.resolved_workspace_dir());
                    let vault = SecretVault::open(cfg.vault_path(), cfg.vault_key_path());
                    let snaps = SnapshotManager::new(cfg.resolved_data_dir(), &ws)
                        .with_hub_dir(cfg.resolved_hub_dir());
                    let report = zenko_runtime::run_harness_audit(
                        cfg,
                        &ZenkoConfig::default_config_path(),
                        &vault,
                        &snaps,
                        &ws,
                        None,
                    )?;
                    Ok(serde_json::to_value(report)?)
                }
            }
        }
        "zenko_pack_export" => {
            let req: zenko_core::CapabilityPackExportRequest =
                serde_json::from_value(args.clone()).unwrap_or_default();
            match ipc_call(cfg, IPC_METHOD_PACK_EXPORT, serde_json::to_value(&req)?).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(&cfg.db_path())?;
                    let data_dir = cfg.resolved_data_dir();
                    let ws = cfg.resolved_workspace_dir();
                    let snaps = SnapshotManager::new(&data_dir, &ws)
                        .with_hub_dir(cfg.resolved_hub_dir());
                    let vault = SecretVault::open(cfg.vault_path(), cfg.vault_key_path());
                    let secrets = vault.all_values();
                    let pack = zenko_memory::export_capability_pack(
                        &store,
                        &snaps,
                        &cfg.skills,
                        &data_dir,
                        &ws,
                        &req,
                        &secrets,
                    )?;
                    Ok(serde_json::to_value(pack)?)
                }
            }
        }
        "zenko_pack_import" => {
            let pack_val = args
                .get("pack")
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("missing `pack` object"))?;
            let pack: zenko_core::CapabilityPack = serde_json::from_value(pack_val)?;
            let workspace_scope = args
                .get("workspace_scope")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let activate = args
                .get("activate")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            match ipc_call(
                cfg,
                IPC_METHOD_PACK_IMPORT,
                json!({
                    "pack": pack,
                    "workspace_scope": workspace_scope,
                    "activate": activate,
                }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(&cfg.db_path())?;
                    let data_dir = cfg.resolved_data_dir();
                    let ws = cfg.resolved_workspace_dir();
                    let snaps = SnapshotManager::new(&data_dir, &ws)
                        .with_hub_dir(cfg.resolved_hub_dir());
                    let vault = SecretVault::open(cfg.vault_path(), cfg.vault_key_path());
                    let secrets = vault.all_values();
                    let report = zenko_memory::import_capability_pack(
                        &store,
                        &snaps,
                        &cfg.skills,
                        &data_dir,
                        &ws,
                        &pack,
                        workspace_scope,
                        activate,
                        &secrets,
                        |argv| {
                            zenko_runtime::policy::evaluate_verify_command_safety(&cfg.policy, argv)
                                .map_err(zenko_core::ZenkoError::PolicyDenied)
                        },
                    )?;
                    Ok(serde_json::to_value(report)?)
                }
            }
        }
        "zenko_host_snapshot" => {
            let refresh = args
                .get("refresh")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let method = match refresh {
                true => IPC_METHOD_HOST_REFRESH,
                false => IPC_METHOD_HOST_SNAPSHOT,
            };
            match ipc_call(cfg, method, json!({ "ensure_fresh": true })).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(cfg.db_path())?;
                    let ws = cfg.resolved_workspace_dir();
                    let snap = zenko_memory::sync_host_environment(&store, &ws, refresh)?;
                    Ok(serde_json::to_value(snap)?)
                }
            }
        }
        "zenko_host_bookmark_dir" => {
            let alias = args
                .get("alias")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `alias`"))?;
            let path = args
                .get("path")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `path`"))?;
            let category = args
                .get("category")
                .and_then(Value::as_str)
                .unwrap_or("custom");
            let description = args
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("");
            let trust_tier = args
                .get("trust_tier")
                .and_then(Value::as_str)
                .unwrap_or("read_write");
            match ipc_call(
                cfg,
                IPC_METHOD_HOST_BOOKMARK_DIR,
                json!({
                    "alias": alias,
                    "path": path,
                    "category": category,
                    "description": description,
                    "trust_tier": trust_tier,
                }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let p = Path::new(path);
                    if !p.is_dir() {
                        anyhow::bail!("directory `{path}` does not exist on disk");
                    }
                    let store = SqliteStore::open(cfg.db_path())?;
                    let canonical = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
                    let bm = store.upsert_host_dir(&zenko_core::HostDirBookmark {
                        alias: alias.to_string(),
                        path: canonical.display().to_string(),
                        category: category.to_string(),
                        tags: Vec::new(),
                        trust_tier: zenko_core::HostDirTrustTier::parse(trust_tier),
                        source: zenko_core::HostDirSource::User,
                        description: description.to_string(),
                        use_count: 1,
                        exists: true,
                        verified_at: Utc::now(),
                    })?;
                    Ok(serde_json::to_value(bm)?)
                }
            }
        }
        "zenko_workflows_list" => {
            match ipc_call(cfg, IPC_METHOD_WORKFLOWS_LIST, json!({})).await {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(&cfg.db_path())?;
                    let tel_map = store.workflow_telemetry_map().unwrap_or_default();
                    let items: Vec<_> = zenko_memory::list_workflows(
                        &cfg.resolved_data_dir(),
                        &cfg.resolved_workspace_dir(),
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
                    .collect();
                    Ok(json!({ "workflows": items }))
                }
            }
        }
        "zenko_workflow_save" => {
            let wf_val = args
                .get("workflow")
                .cloned()
                .ok_or_else(|| anyhow::anyhow!("missing `workflow`"))?;
            let ws_scope = args
                .get("workspace_scope")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            match ipc_call(
                cfg,
                IPC_METHOD_WORKFLOW_SAVE,
                json!({ "workflow": wf_val, "workspace_scope": ws_scope }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let spec: zenko_core::WorkflowSpec = serde_json::from_value(wf_val)?;
                    let vault = SecretVault::open(cfg.vault_path(), cfg.vault_key_path());
                    let saved = zenko_memory::save_workflow(
                        &cfg.resolved_data_dir(),
                        &cfg.resolved_workspace_dir(),
                        spec,
                        ws_scope,
                        &vault.all_values(),
                    )?;
                    Ok(serde_json::to_value(saved)?)
                }
            }
        }
        "zenko_workflow_run" => {
            let slug = args
                .get("slug")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow::anyhow!("missing `slug`"))?;
            let goal = args
                .get("goal")
                .or_else(|| args.get("prompt"))
                .and_then(Value::as_str);
            let resume_run_id = args.get("resume_run_id").and_then(Value::as_str);
            match ipc_call(
                cfg,
                IPC_METHOD_WORKFLOW_RUN,
                json!({ "slug": slug, "goal": goal, "resume_run_id": resume_run_id }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(e) if is_daemon_offline(&e) => {
                    let rt = get_or_build_runtime(lazy_runtime, config_path, cfg)?;
                    let run = rt
                        .run_workflow(
                            slug,
                            goal,
                            None,
                            None,
                            resume_run_id,
                            tokio_util::sync::CancellationToken::new(),
                        )
                        .await?;
                    Ok(serde_json::to_value(run)?)
                }
                Err(e) => Err(e),
            }
        }
        "zenko_memory_consolidate" => {
            let scope = args.get("scope").and_then(Value::as_str);
            let dry_run = args.get("dry_run").and_then(Value::as_bool).unwrap_or(false);
            match ipc_call(
                cfg,
                IPC_METHOD_MEMORY_CONSOLIDATE,
                json!({ "scope": scope, "dry_run": dry_run }),
            )
            .await
            {
                Ok(resp) => unwrap_ipc_result(resp),
                Err(_) => {
                    let store = SqliteStore::open(&cfg.db_path())?;
                    let proj = project_scope_for_workspace(&cfg.resolved_workspace_dir());
                    let (scope_opt, include_global) = match scope
                        .unwrap_or("current")
                        .trim()
                        .to_ascii_lowercase()
                        .as_str()
                    {
                        "global" => (None, false),
                        "project" => (Some(proj.as_str()), false),
                        "all" => (None, true),
                        _ => (Some(proj.as_str()), true),
                    };
                    let report =
                        store.consolidate_memories_in_place(scope_opt, include_global, dry_run)?;
                    Ok(serde_json::to_value(report)?)
                }
            }
        }
        MCP_TOOL_DISPATCH => {
            let action = args
                .get("action")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .unwrap_or_else(|| {
                    match args.get("tool").and_then(Value::as_str).is_some() {
                        true => "call".to_string(),
                        false => "list".to_string(),
                    }
                });
            match action.as_str() {
                "list" => {
                    let catalog: Vec<Value> = MCP_TOOLS
                        .iter()
                        .map(|s| json!({ "name": s.name, "description": s.description }))
                        .collect();
                    Ok(json!({ "total": catalog.len(), "tools": catalog }))
                }
                "search" => {
                    let q = args
                        .get("query")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_ascii_lowercase();
                    let terms: Vec<&str> = q.split_whitespace().filter(|t| !t.is_empty()).collect();
                    let matches: Vec<Value> = MCP_TOOLS
                        .iter()
                        .filter(|s| {
                            if terms.is_empty() {
                                return true;
                            }
                            let hay = format!("{} {}", s.name, s.description).to_ascii_lowercase();
                            terms.iter().all(|t| hay.contains(t))
                        })
                        .map(|s| {
                            json!({
                                "name": s.name,
                                "description": s.description,
                                "inputSchema": (s.schema_fn)(),
                            })
                        })
                        .collect();
                    Ok(json!({ "query": q, "count": matches.len(), "tools": matches }))
                }
                "call" => {
                    let target = args
                        .get("tool")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| anyhow::anyhow!("`zenko_dispatch` call requires `tool`"))?;
                    if target == MCP_TOOL_DISPATCH {
                        anyhow::bail!("recursive `zenko_dispatch` call is forbidden");
                    }
                    let inner_args = args
                        .get("arguments")
                        .cloned()
                        .unwrap_or_else(|| json!({}));
                    Box::pin(execute_mcp_tool(
                        config_path,
                        cfg,
                        lazy_runtime,
                        target,
                        inner_args,
                    ))
                    .await
                }
                other => anyhow::bail!("unsupported `zenko_dispatch` action `{other}`"),
            }
        }
        MCP_TOOL_PIPE => execute_mcp_pipe(cfg, &args),
        other => anyhow::bail!("unknown MCP tool: {other}"),
    }
}

/// Code Mode in-process multi-stage pipeline (`zenko_pipe`) eliminating intermediate LLM
/// round-trips across chained retrieval, filtering, relation expansion, and CELF packing.
fn execute_mcp_pipe(cfg: &ZenkoConfig, args: &Value) -> Result<Value> {
    let steps = args
        .get("steps")
        .and_then(Value::as_array)
        .ok_or_else(|| anyhow::anyhow!("`zenko_pipe` requires a `steps` array"))?;
    if steps.is_empty() || steps.len() > MCP_PIPE_MAX_STEPS {
        anyhow::bail!(
            "`zenko_pipe` expects 1..={MCP_PIPE_MAX_STEPS} steps (got {})",
            steps.len()
        );
    }

    let store = SqliteStore::open(&cfg.db_path())?;
    let snaps = SnapshotManager::new(cfg.resolved_data_dir(), cfg.resolved_workspace_dir())
        .with_hub_dir(cfg.resolved_hub_dir());
    let proj_scope = project_scope_for_workspace(&cfg.resolved_workspace_dir());

    let mut items: Vec<Value> = Vec::new();
    let mut trace: Vec<Value> = Vec::new();
    let mut last_rendered: Option<String> = None;

    for (idx, step) in steps.iter().enumerate() {
        let op = step
            .get("op")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let before = items.len();
        match op.as_str() {
            "memory_search" => {
                let q = step.get("query").and_then(Value::as_str).unwrap_or("");
                let limit = step.get("limit").and_then(Value::as_u64).unwrap_or(10) as usize;
                let min_score = step.get("min_score").and_then(Value::as_f64).unwrap_or(0.0);
                let hits = store.search_memory_hybrid_opts(
                    q,
                    Some(proj_scope.as_str()),
                    true,
                    Some(&cfg.resolved_workspace_dir()),
                    limit,
                    min_score,
                    false,
                )?;
                items = hits
                    .into_iter()
                    .map(|h| {
                        json!({
                            "uri": format!("{CONTEXT_URI_SCHEME}memories/{}", h.entry.id),
                            "id": h.entry.id,
                            "kind": h.entry.kind,
                            "title": h.entry.title,
                            "snippet": zenko_core::compact_preview(&h.entry.content, 240),
                            "score": h.score,
                        })
                    })
                    .collect();
            }
            "faq_match" => {
                let q = step.get("query").and_then(Value::as_str).unwrap_or("");
                let limit = step.get("limit").and_then(Value::as_u64).unwrap_or(5) as usize;
                let hits = store.match_faq(q, Some(proj_scope.as_str()), limit)?;
                items = hits
                    .into_iter()
                    .map(|h| {
                        json!({
                            "id": h.entry.id,
                            "question": h.entry.question,
                            "answer": h.entry.answer,
                            "score": h.score,
                            "direct_hit": h.direct_hit,
                        })
                    })
                    .collect();
            }
            "profile" => {
                let prof = zenko_memory::build_static_dynamic_profile(&store, Some(&proj_scope))?;
                last_rendered = Some(format!(
                    "{}\n{}",
                    prof.rendered_static.trim(),
                    prof.rendered_dynamic.trim()
                ));
                items = prof
                    .static_items
                    .into_iter()
                    .chain(prof.dynamic_items.into_iter())
                    .map(|p| {
                        json!({
                            "uri": format!("{CONTEXT_URI_SCHEME}memories/{}", p.memory_id),
                            "id": p.memory_id,
                            "kind": p.kind,
                            "title": p.title,
                            "snippet": p.summary,
                            "score": p.score,
                        })
                    })
                    .collect();
            }
            "retrieve" => {
                let q = step.get("query").and_then(Value::as_str).unwrap_or("");
                let scope = step
                    .get("scope")
                    .and_then(Value::as_str)
                    .unwrap_or(CONTEXT_URI_SCHEME);
                let limit = step
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(CONTEXT_RETRIEVE_DEFAULT_LIMIT as u64)
                    as usize;
                let res = hierarchical_retrieve(
                    &store,
                    &snaps,
                    &cfg.skills,
                    q,
                    scope,
                    ContextRetrieveMode::Quick,
                    limit,
                )?;
                items = res
                    .hits
                    .into_iter()
                    .map(|h| {
                        json!({
                            "uri": h.uri,
                            "title": h.title,
                            "snippet": h.snippet,
                            "score": h.final_score,
                            "tier": h.tier.as_str(),
                        })
                    })
                    .collect();
            }
            "expand_relations" => {
                let limit = step.get("limit").and_then(Value::as_u64).unwrap_or(4) as usize;
                let mut added: Vec<Value> = Vec::new();
                for item in &items {
                    let Some(uri) = item.get("uri").and_then(Value::as_str) else {
                        continue;
                    };
                    if let Ok(rels) = store.list_context_relations_for_uri(uri, limit) {
                        for r in rels {
                            let peer = match r.from_uri == uri {
                                true => r.to_uri,
                                false => r.from_uri,
                            };
                            added.push(json!({
                                "uri": peer,
                                "relation": r.kind.as_str(),
                                "via": uri,
                                "score": r.weight,
                            }));
                        }
                    }
                }
                items.extend(added);
            }
            "filter" => {
                let min_score = step.get("min_score").and_then(Value::as_f64);
                let contains = step
                    .get("contains")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty());
                let limit = step.get("limit").and_then(Value::as_u64).map(|n| n as usize);
                items.retain(|it| {
                    let score_ok = min_score.is_none_or(|ms| {
                        it.get("score").and_then(Value::as_f64).unwrap_or(1.0) >= ms
                    });
                    let text_ok = contains
                        .as_ref()
                        .is_none_or(|needle| it.to_string().to_ascii_lowercase().contains(needle));
                    score_ok && text_ok
                });
                if let Some(lim) = limit {
                    items.truncate(lim);
                }
            }
            "pack" => {
                let scope = step
                    .get("scope")
                    .and_then(Value::as_str)
                    .unwrap_or(CONTEXT_URI_SCHEME);
                let focus = step.get("query").and_then(Value::as_str);
                let max_tokens = step
                    .get("max_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(CONTEXT_MANIFEST_DEFAULT_MAX_TOKENS as u64)
                    as usize;
                let manifest = build_context_manifest(
                    &store,
                    &snaps,
                    &cfg.skills,
                    scope,
                    focus,
                    max_tokens,
                )?;
                last_rendered = Some(manifest.rendered);
                items = manifest
                    .entries
                    .into_iter()
                    .map(|e| {
                        json!({
                            "uri": e.uri,
                            "title": e.title,
                            "snippet": e.summary_l0,
                            "est_tokens": e.est_tokens,
                            "score": e.density_score,
                        })
                    })
                    .collect();
            }
            "project" => {
                let fields: Vec<String> = step
                    .get("fields")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                if !fields.is_empty() {
                    items = items
                        .into_iter()
                        .map(|it| {
                            let mut obj = serde_json::Map::new();
                            for f in &fields {
                                if let Some(val) = it.get(f) {
                                    obj.insert(f.clone(), val.clone());
                                }
                            }
                            Value::Object(obj)
                        })
                        .collect();
                }
            }
            other => anyhow::bail!("unsupported `zenko_pipe` stage `{other}`"),
        }
        trace.push(json!({
            "step": idx,
            "op": op,
            "before": before,
            "after": items.len(),
        }));
    }

    Ok(json!({
        "stages": trace,
        "count": items.len(),
        "items": items,
        "rendered": last_rendered,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mcp_protocol_handles_initialize_ping_and_tools_list() {
        let dir = std::env::temp_dir().join(format!("zenko_mcp_test_{}", new_id()));
        let cfg_path = dir.join("zenko.toml");
        let cfg = ZenkoConfig::default();
        let mut rt = None;

        let init = dispatch_mcp_request(&cfg_path, &cfg, &mut rt, json!(1), "initialize", json!({}))
            .await;
        assert_eq!(init["result"]["protocolVersion"], MCP_PROTOCOL_VERSION);
        assert_eq!(init["result"]["serverInfo"]["name"], MCP_SERVER_NAME);

        let list = dispatch_mcp_request(&cfg_path, &cfg, &mut rt, json!(2), "tools/list", json!({}))
            .await;
        let tools = list["result"]["tools"].as_array().expect("tools array");
        assert!(tools.iter().any(|t| t["name"] == "zenko_ask"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_memory_search"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_cron_create"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_logs_query"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_jobs_list"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_jobs_start"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_jobs_delete"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_jobs_wait"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_cron_update"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_hub_list"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_session_steer"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_session_background"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_orchestrator_triage"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_clarifications_list"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_clarification_resolve"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_session_tasks_list"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_checkpoints_list"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_session_rewind"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_plan_approve"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_mcp_servers_list"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_lsp_status"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_skills_list"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_skill_approve"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_goals_list"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_goal_create"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_export_session"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_context_browse"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_context_retrieve"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_context_manifest"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_context_link"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_context_unlink"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_context_aliases"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_context_alias_upsert"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_context_outcomes"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_workflows_list"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_workflow_save"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_workflow_run"));
        assert!(tools.iter().any(|t| t["name"] == "zenko_memory_consolidate"));
        assert!(init["result"]["capabilities"]["resources"].is_object());

        let res_list =
            dispatch_mcp_request(&cfg_path, &cfg, &mut rt, json!(4), "resources/list", json!({}))
                .await;
        let res_items = res_list["result"]["resources"]
            .as_array()
            .expect("resources array");
        assert!(res_items.iter().any(|r| r["uri"] == "zenko://skills"));
        assert!(res_items.iter().any(|r| r["uri"] == "zenko://workflows"));
        assert!(res_items.iter().any(|r| r["uri"] == "zenko://memories"));

        let res_tpl = dispatch_mcp_request(
            &cfg_path,
            &cfg,
            &mut rt,
            json!(5),
            "resources/templates/list",
            json!({}),
        )
        .await;
        let templates = res_tpl["result"]["resourceTemplates"]
            .as_array()
            .expect("templates array");
        assert!(templates
            .iter()
            .any(|t| t["uriTemplate"] == "zenko://id/{stable_id}"));

        let mut isolated_cfg = ZenkoConfig::default();
        isolated_cfg.general.data_dir = dir.join("data").display().to_string();
        isolated_cfg.general.hub_dir = dir.join("hub").display().to_string();
        isolated_cfg.general.workspace_dir = dir.join("ws").display().to_string();
        std::fs::create_dir_all(dir.join("data")).expect("mkdir data");
        std::fs::create_dir_all(dir.join("ws")).expect("mkdir ws");
        let read_res = dispatch_mcp_request(
            &cfg_path,
            &isolated_cfg,
            &mut rt,
            json!(6),
            "resources/read",
            json!({ "uri": "zenko://skills/frontend-taste?tier=l0" }),
        )
        .await;
        assert!(read_res.get("error").is_none(), "read_res={read_res}");
        assert_eq!(
            read_res["result"]["contents"][0]["uri"],
            json!("zenko://skills/frontend-taste")
        );

        let manifest_call = dispatch_mcp_request(
            &cfg_path,
            &isolated_cfg,
            &mut rt,
            json!(7),
            "tools/call",
            json!({
                "name": "zenko_context_manifest",
                "arguments": { "scope": "zenko://skills", "max_tokens": 400 }
            }),
        )
        .await;
        assert_eq!(manifest_call["result"]["isError"], json!(false));
        assert!(
            manifest_call["result"]["structuredContent"]["included_count"]
                .as_u64()
                .unwrap_or(0)
                >= 1
        );

        // Verify zenko_memory_add mints stable_id + zenko_context_alias_upsert & zenko_context_aliases work
        let add_call = dispatch_mcp_request(
            &cfg_path,
            &isolated_cfg,
            &mut rt,
            json!(8),
            "tools/call",
            json!({
                "name": "zenko_memory_add",
                "arguments": {
                    "title": "MCP Stable ID Note",
                    "content": "Every memory created over MCP gets a permanent zenko://id/<id>.",
                    "kind": "fact"
                }
            }),
        )
        .await;
        assert_eq!(add_call["result"]["isError"], json!(false), "add_call={add_call}");
        let mem_uri = add_call["result"]["structuredContent"]["uri"]
            .as_str()
            .expect("uri present")
            .to_string();
        let minted_sid = add_call["result"]["structuredContent"]["stable_id"]
            .as_str()
            .expect("stable_id minted")
            .to_string();
        assert!(minted_sid.starts_with("ctx_"), "sid={minted_sid}");

        let alias_up = dispatch_mcp_request(
            &cfg_path,
            &isolated_cfg,
            &mut rt,
            json!(9),
            "tools/call",
            json!({
                "name": "zenko_context_alias_upsert",
                "arguments": {
                    "alias_uri": "zenko://id/mcp_custom_alias",
                    "canonical_uri": mem_uri,
                    "reason": "MCP alias test"
                }
            }),
        )
        .await;
        assert_eq!(alias_up["result"]["isError"], json!(false), "alias_up={alias_up}");

        let alias_list = dispatch_mcp_request(
            &cfg_path,
            &isolated_cfg,
            &mut rt,
            json!(10),
            "tools/call",
            json!({
                "name": "zenko_context_aliases",
                "arguments": { "canonical_uri": mem_uri }
            }),
        )
        .await;
        assert_eq!(alias_list["result"]["isError"], json!(false), "alias_list={alias_list}");
        let aliases = alias_list["result"]["structuredContent"]["aliases"]
            .as_array()
            .expect("aliases array");
        assert!(
            aliases
                .iter()
                .any(|a| a["alias_uri"] == "zenko://id/mcp_custom_alias"),
            "aliases={aliases:?}"
        );
        assert!(
            aliases
                .iter()
                .any(|a| a["alias_uri"] == format!("{CONTEXT_ID_PREFIX}{minted_sid}")),
            "auto-minted stable_id missing from aliases={aliases:?}"
        );

        let outcomes_call = dispatch_mcp_request(
            &cfg_path,
            &isolated_cfg,
            &mut rt,
            json!(11),
            "tools/call",
            json!({
                "name": "zenko_context_outcomes",
                "arguments": { "limit": 10 }
            }),
        )
        .await;
        assert_eq!(
            outcomes_call["result"]["isError"],
            json!(false),
            "outcomes_call={outcomes_call}"
        );
        assert!(outcomes_call["result"]["structuredContent"]["outcomes"].is_array());

        let wf_list = dispatch_mcp_request(
            &cfg_path,
            &isolated_cfg,
            &mut rt,
            json!(12),
            "tools/call",
            json!({ "name": "zenko_workflows_list", "arguments": {} }),
        )
        .await;
        assert_eq!(wf_list["result"]["isError"], json!(false), "wf_list={wf_list}");
        let wfs = wf_list["result"]["structuredContent"]["workflows"]
            .as_array()
            .expect("workflows array");
        assert!(wfs.len() >= 4, "builtin workflows missing: {wfs:?}");

        let ping = dispatch_mcp_request(&cfg_path, &cfg, &mut rt, json!(3), "ping", json!({})).await;
        assert_eq!(ping["id"], json!(3));
        assert!(ping.get("error").is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn mcp_lean_profiles_dispatch_and_code_mode_pipe() {
        let dir = std::env::temp_dir().join(format!("zenko_mcp_w4_{}", new_id()));
        let cfg_path = dir.join("zenko.toml");
        let ws = dir.join("ws");
        let _ = std::fs::create_dir_all(&ws);
        let mut cfg = ZenkoConfig::default();
        cfg.general.data_dir = dir.join("data").display().to_string();
        cfg.general.hub_dir = dir.join("hub").display().to_string();
        cfg.general.workspace_dir = ws.display().to_string();
        let store = SqliteStore::open(&cfg.db_path()).expect("open");
        store
            .add_memory("global", "fact", "Wave 4 Pipe Fact", "zenko_pipe executes in-process", 1.2)
            .expect("seed");
        drop(store);
        let mut rt = None;

        // 1. Core profile strictly exposes 12 tools (~75%+ smaller than Full)
        let core_list = dispatch_mcp_request_with_profile(
            &cfg_path,
            &cfg,
            &mut rt,
            json!(1),
            "tools/list",
            json!({}),
            McpToolProfile::Core,
        )
        .await;
        let full_list = dispatch_mcp_request_with_profile(
            &cfg_path,
            &cfg,
            &mut rt,
            json!(2),
            "tools/list",
            json!({}),
            McpToolProfile::Full,
        )
        .await;
        let core_tools = core_list["result"]["tools"].as_array().expect("core tools");
        let full_tools = full_list["result"]["tools"].as_array().expect("full tools");
        assert_eq!(core_tools.len(), 12);
        assert!(full_tools.len() > 40);
        let core_bytes = serde_json::to_string(&core_list).expect("ser core").len();
        let full_bytes = serde_json::to_string(&full_list).expect("ser full").len();
        assert!(core_bytes * 3 < full_bytes, "core ({core_bytes}B) must be dramatically leaner than full ({full_bytes}B)");

        // 2. `zenko_dispatch` searches & calls hidden specialized tool, blocks recursion
        let disp_search = dispatch_mcp_request_with_profile(
            &cfg_path,
            &cfg,
            &mut rt,
            json!(3),
            "tools/call",
            json!({
                "name": MCP_TOOL_DISPATCH,
                "arguments": { "action": "search", "query": "workflows" }
            }),
            McpToolProfile::Core,
        )
        .await;
        assert_eq!(disp_search["result"]["isError"], json!(false));
        assert!(disp_search["result"]["structuredContent"]["count"].as_u64().unwrap_or(0) >= 1);

        let disp_call = dispatch_mcp_request_with_profile(
            &cfg_path,
            &cfg,
            &mut rt,
            json!(4),
            "tools/call",
            json!({
                "name": MCP_TOOL_DISPATCH,
                "arguments": { "action": "call", "tool": "zenko_workflows_list", "arguments": {} }
            }),
            McpToolProfile::Core,
        )
        .await;
        assert_eq!(disp_call["result"]["isError"], json!(false));

        let disp_rec = dispatch_mcp_request_with_profile(
            &cfg_path,
            &cfg,
            &mut rt,
            json!(5),
            "tools/call",
            json!({
                "name": MCP_TOOL_DISPATCH,
                "arguments": { "action": "call", "tool": MCP_TOOL_DISPATCH }
            }),
            McpToolProfile::Core,
        )
        .await;
        assert_eq!(disp_rec["result"]["isError"], json!(true));

        // 3. `zenko_pipe` chains memory_search -> filter -> project in one call
        let pipe_res = dispatch_mcp_request_with_profile(
            &cfg_path,
            &cfg,
            &mut rt,
            json!(6),
            "tools/call",
            json!({
                "name": MCP_TOOL_PIPE,
                "arguments": {
                    "steps": [
                        { "op": "memory_search", "query": "Wave 4 Pipe Fact", "limit": 5 },
                        { "op": "filter", "contains": "in-process", "limit": 2 },
                        { "op": "project", "fields": ["title", "score"] }
                    ]
                }
            }),
            McpToolProfile::Core,
        )
        .await;
        assert_eq!(pipe_res["result"]["isError"], json!(false), "pipe_res={pipe_res}");
        let items = pipe_res["result"]["structuredContent"]["items"]
            .as_array()
            .expect("pipe items");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["title"], json!("Wave 4 Pipe Fact"));
        assert!(items[0].get("snippet").is_none(), "project stage must drop unrequested fields");

        let _ = std::fs::remove_dir_all(dir);
    }
}
