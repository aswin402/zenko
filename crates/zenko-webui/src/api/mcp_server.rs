//! MCP 2025–2026 Streamable HTTP Server (`POST`/`DELETE /mcp`) mounted directly inside
//! Zenko's embedded Axum WebUI/Daemon (`crates/zenko-webui`).
//!
//! Features:
//! - Stateful `Mcp-Session-Id` lifecycle (`POST` initialize -> session token, `DELETE` revoke)
//! - Loopback `Origin` CSRF `403` guard (paired with outer `security_headers_and_host_guard_middleware`)
//! - Lean tool-surface profiles (`?profile=core|dev|full`, default `core` = 12 tools)
//! - Dual wire framing: standard `application/json` OR `text/event-stream` SSE when `Accept` requests it
//! - Native `zenko://` MCP Resources (`resources/list`, `resources/templates/list`, `resources/read`)
//! - In-process `zenko_pipe` Code Mode + `zenko_dispatch` lazy meta-router with zero subprocess overhead.

use super::*;
use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};
use zenko_core::{
    CONTEXT_ID_PREFIX, CONTEXT_MANIFEST_DEFAULT_MAX_TOKENS, CONTEXT_RETRIEVE_DEFAULT_LIMIT,
    CONTEXT_URI_SCHEME, ContextRetrieveMode, ContextRoot, ContextTier, MCP_CORE_TOOLS,
    MCP_HTTP_SESSION_HEADER, MCP_PIPE_MAX_STEPS, MCP_PROTOCOL_VERSION, MCP_SERVER_NAME,
    MCP_SERVER_VERSION, MCP_TOOL_DISPATCH, MCP_TOOL_PIPE, McpToolProfile,
};
use zenko_memory::{
    SnapshotManager, build_context_manifest, build_static_dynamic_profile, hierarchical_retrieve,
    resolve_context_uri,
};

static MCP_HTTP_SESSIONS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn mcp_sessions() -> &'static Mutex<HashSet<String>> {
    MCP_HTTP_SESSIONS.get_or_init(|| Mutex::new(HashSet::new()))
}

#[derive(Debug, Deserialize, Default)]
pub struct McpHttpQuery {
    #[serde(default)]
    pub profile: Option<String>,
}

fn is_loopback_origin(origin: &str) -> bool {
    let low = origin.trim().to_ascii_lowercase();
    low.starts_with("http://127.0.0.1")
        || low.starts_with("http://localhost")
        || low.starts_with("http://[::1]")
        || low.starts_with("tauri://localhost")
        || low.starts_with("http://tauri.localhost")
        || low.starts_with("https://tauri.localhost")
}

fn jsonrpc_ok(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn jsonrpc_err(id: Value, code: i32, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message }
    })
}

fn http_mcp_tool_catalog() -> Vec<Value> {
    vec![
        json!({
            "name": "zenko_status",
            "description": "Inspect live Zenko daemon health, sessions, and workspace telemetry.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": "zenko_sessions_list",
            "description": "List recent Zenko sessions with IDs, titles, channel, and token usage.",
            "inputSchema": { "type": "object", "properties": { "limit": { "type": "integer" } } }
        }),
        json!({
            "name": "zenko_memory_search",
            "description": "Hybrid FTS5 + TurboQuant-QJL + Model2Vec memory search with optional `min_score` and `show_forgotten`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer" },
                    "min_score": { "type": "number" },
                    "show_forgotten": { "type": "boolean" }
                }
            }
        }),
        json!({
            "name": "zenko_memory_add",
            "description": "Store a durable memory entry into Zenko's persistent SQLite FTS5 + TurboQuant store.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "content": { "type": "string" },
                    "kind": { "type": "string" },
                    "scope": { "type": "string" }
                },
                "required": ["title", "content"]
            }
        }),
        json!({
            "name": "zenko_context_retrieve",
            "description": "Progressive hierarchical `zenko://` retrieval across memories, brain, wiki, OKF, skills, and research.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "scope": { "type": "string" },
                    "limit": { "type": "integer" }
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": "zenko_context_manifest",
            "description": "Build a CELF multi-resolution submodular context manifest under a strict token budget.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "scope": { "type": "string" },
                    "focus": { "type": "string" },
                    "max_tokens": { "type": "integer" }
                }
            }
        }),
        json!({
            "name": "zenko_context_browse",
            "description": "Read a `zenko://` context URI at progressive disclosure tier `l0` | `l1` | `l2`.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "uri": { "type": "string" },
                    "tier": { "type": "string", "enum": ["l0", "l1", "l2"] }
                }
            }
        }),
        json!({
            "name": "zenko_ask",
            "description": "Run a turn through the live in-process Zenko autonomous agent runtime.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "prompt": { "type": "string" },
                    "session_id": { "type": "string" }
                },
                "required": ["prompt"]
            }
        }),
        json!({
            "name": "zenko_workflow_run",
            "description": "List or inspect registered Zenko declarative DAG workflows.",
            "inputSchema": { "type": "object", "properties": { "slug": { "type": "string" } } }
        }),
        json!({
            "name": "zenko_audit",
            "description": "Return current static/dynamic Supermemory profile & verified FAQ count.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
        json!({
            "name": MCP_TOOL_PIPE,
            "description": "Code Mode in-process pipeline executing up to 8 chained retrieval/filter/pack/project stages in a single HTTP round-trip.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "steps": { "type": "array", "items": { "type": "object" } }
                },
                "required": ["steps"]
            }
        }),
        json!({
            "name": MCP_TOOL_DISPATCH,
            "description": "Lazy meta-router (`list` | `search` | `call`) across all Streamable HTTP MCP tools.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "search", "call"] },
                    "query": { "type": "string" },
                    "tool": { "type": "string" },
                    "arguments": { "type": "object" }
                }
            }
        }),
        json!({
            "name": "zenko_faq_match",
            "description": "Sub-millisecond verified FAQ direct-hit lookup with numeric conflict protection.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "limit": { "type": "integer" }
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": "zenko_profile",
            "description": "Compile Zenko's disjoint `[STATIC PROFILE]` and `[DYNAMIC FOCUS]` memory views.",
            "inputSchema": { "type": "object", "properties": {} }
        }),
    ]
}

fn execute_http_mcp_pipe(state: &WebState, args: &Value) -> std::result::Result<Value, String> {
    let steps = args
        .get("steps")
        .and_then(Value::as_array)
        .ok_or_else(|| "`zenko_pipe` requires `steps` array".to_string())?;
    if steps.is_empty() || steps.len() > MCP_PIPE_MAX_STEPS {
        return Err(format!(
            "`zenko_pipe` expects 1..={MCP_PIPE_MAX_STEPS} steps"
        ));
    }
    let cfg = state.runtime.config();
    let snaps = SnapshotManager::new(cfg.resolved_data_dir(), cfg.resolved_workspace_dir())
        .with_hub_dir(cfg.resolved_hub_dir());
    let proj = project_scope_for_workspace(&cfg.resolved_workspace_dir());

    let mut items: Vec<Value> = Vec::new();
    let mut rendered: Option<String> = None;

    for step in steps {
        let op = step
            .get("op")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        match op.as_str() {
            "memory_search" => {
                let q = step.get("query").and_then(Value::as_str).unwrap_or("");
                let lim = step.get("limit").and_then(Value::as_u64).unwrap_or(10) as usize;
                let min_score = step.get("min_score").and_then(Value::as_f64).unwrap_or(0.0);
                let hits = state
                    .runtime
                    .store
                    .search_memory_hybrid_opts(
                        q,
                        Some(&proj),
                        true,
                        Some(&cfg.resolved_workspace_dir()),
                        lim,
                        min_score,
                        false,
                    )
                    .map_err(|e| e.to_string())?;
                items = hits
                    .into_iter()
                    .map(|h| {
                        json!({
                            "uri": format!("{CONTEXT_URI_SCHEME}memories/{}", h.entry.id),
                            "id": h.entry.id,
                            "title": h.entry.title,
                            "snippet": zenko_core::compact_preview(&h.entry.content, 240),
                            "score": h.score,
                        })
                    })
                    .collect();
            }
            "faq_match" => {
                let q = step.get("query").and_then(Value::as_str).unwrap_or("");
                let lim = step.get("limit").and_then(Value::as_u64).unwrap_or(5) as usize;
                let hits = state
                    .runtime
                    .store
                    .match_faq(q, Some(&proj), lim)
                    .map_err(|e| e.to_string())?;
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
                let prof = build_static_dynamic_profile(&state.runtime.store, Some(&proj))
                    .map_err(|e| e.to_string())?;
                rendered = Some(format!(
                    "{}\n{}",
                    prof.rendered_static.trim(),
                    prof.rendered_dynamic.trim()
                ));
                items = prof
                    .static_items
                    .into_iter()
                    .chain(prof.dynamic_items.into_iter())
                    .map(|p| json!({ "id": p.memory_id, "title": p.title, "snippet": p.summary, "score": p.score }))
                    .collect();
            }
            "retrieve" => {
                let q = step.get("query").and_then(Value::as_str).unwrap_or("");
                let scope = step
                    .get("scope")
                    .and_then(Value::as_str)
                    .unwrap_or(CONTEXT_URI_SCHEME);
                let lim = step
                    .get("limit")
                    .and_then(Value::as_u64)
                    .unwrap_or(CONTEXT_RETRIEVE_DEFAULT_LIMIT as u64)
                    as usize;
                let res = hierarchical_retrieve(
                    &state.runtime.store,
                    &snaps,
                    &cfg.skills,
                    q,
                    scope,
                    ContextRetrieveMode::Quick,
                    lim,
                )
                .map_err(|e| e.to_string())?;
                items = res
                    .hits
                    .into_iter()
                    .map(|h| json!({ "uri": h.uri, "title": h.title, "snippet": h.snippet, "score": h.final_score }))
                    .collect();
            }
            "filter" => {
                let min_score = step.get("min_score").and_then(Value::as_f64);
                let contains = step
                    .get("contains")
                    .and_then(Value::as_str)
                    .map(|s| s.trim().to_ascii_lowercase())
                    .filter(|s| !s.is_empty());
                items.retain(|it| {
                    let s_ok = min_score.is_none_or(|ms| {
                        it.get("score").and_then(Value::as_f64).unwrap_or(1.0) >= ms
                    });
                    let t_ok = contains
                        .as_ref()
                        .is_none_or(|needle| it.to_string().to_ascii_lowercase().contains(needle));
                    s_ok && t_ok
                });
                if let Some(lim) = step.get("limit").and_then(Value::as_u64) {
                    items.truncate(lim as usize);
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
                    &state.runtime.store,
                    &snaps,
                    &cfg.skills,
                    scope,
                    focus,
                    max_tokens,
                )
                .map_err(|e| e.to_string())?;
                rendered = Some(manifest.rendered);
                items = manifest
                    .entries
                    .into_iter()
                    .map(|e| json!({ "uri": e.uri, "title": e.title, "snippet": e.summary_l0, "score": e.density_score }))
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
            other => return Err(format!("unsupported `zenko_pipe` op `{other}`")),
        }
    }

    Ok(json!({ "count": items.len(), "items": items, "rendered": rendered }))
}

async fn execute_http_mcp_tool(
    state: &WebState,
    name: &str,
    args: Value,
) -> std::result::Result<Value, String> {
    let cfg = state.runtime.config();
    let proj = project_scope_for_workspace(&cfg.resolved_workspace_dir());
    let snaps = SnapshotManager::new(cfg.resolved_data_dir(), cfg.resolved_workspace_dir())
        .with_hub_dir(cfg.resolved_hub_dir());

    match name {
        "zenko_status" => Ok(json!({
            "running": true,
            "version": MCP_SERVER_VERSION,
            "workspace": cfg.resolved_workspace_dir().display().to_string(),
            "memory_revision": state.runtime.store.memory_revision(),
        })),
        "zenko_sessions_list" => {
            let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
            let list = state
                .runtime
                .store
                .list_sessions(limit)
                .map_err(|e| e.to_string())?;
            serde_json::to_value(list).map_err(|e| e.to_string())
        }
        "zenko_memory_search" => {
            let q = args.get("query").and_then(Value::as_str).unwrap_or("");
            let lim = args.get("limit").and_then(Value::as_u64).unwrap_or(15) as usize;
            let min_score = args.get("min_score").and_then(Value::as_f64).unwrap_or(0.0);
            let show_forgotten = args
                .get("show_forgotten")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let hits = state
                .runtime
                .store
                .search_memory_hybrid_opts(
                    q,
                    Some(&proj),
                    true,
                    Some(&cfg.resolved_workspace_dir()),
                    lim,
                    min_score,
                    show_forgotten,
                )
                .map_err(|e| e.to_string())?;
            serde_json::to_value(hits).map_err(|e| e.to_string())
        }
        "zenko_memory_add" => {
            let title = args
                .get("title")
                .and_then(Value::as_str)
                .ok_or_else(|| "missing `title`".to_string())?;
            let content = args
                .get("content")
                .and_then(Value::as_str)
                .ok_or_else(|| "missing `content`".to_string())?;
            if !zenko_core::screen_text_with_mind(content).allowed {
                return Err("MIND anti-poisoning guard rejected memory content".to_string());
            }
            let kind = args.get("kind").and_then(Value::as_str).unwrap_or("fact");
            let scope = args
                .get("scope")
                .and_then(Value::as_str)
                .unwrap_or(proj.as_str());
            let entry = state
                .runtime
                .store
                .add_memory(scope, kind, title, content, 1.0)
                .map_err(|e| e.to_string())?;
            serde_json::to_value(entry).map_err(|e| e.to_string())
        }
        "zenko_context_retrieve" => {
            let q = args
                .get("query")
                .and_then(Value::as_str)
                .ok_or_else(|| "missing `query`".to_string())?;
            let scope = args
                .get("scope")
                .and_then(Value::as_str)
                .unwrap_or(CONTEXT_URI_SCHEME);
            let lim = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(CONTEXT_RETRIEVE_DEFAULT_LIMIT as u64) as usize;
            let res = hierarchical_retrieve(
                &state.runtime.store,
                &snaps,
                &cfg.skills,
                q,
                scope,
                ContextRetrieveMode::Quick,
                lim,
            )
            .map_err(|e| e.to_string())?;
            serde_json::to_value(res).map_err(|e| e.to_string())
        }
        "zenko_context_manifest" => {
            let scope = args
                .get("scope")
                .and_then(Value::as_str)
                .unwrap_or(CONTEXT_URI_SCHEME);
            let focus = args.get("focus").and_then(Value::as_str);
            let max_tokens = args
                .get("max_tokens")
                .and_then(Value::as_u64)
                .unwrap_or(CONTEXT_MANIFEST_DEFAULT_MAX_TOKENS as u64)
                as usize;
            let manifest = build_context_manifest(
                &state.runtime.store,
                &snaps,
                &cfg.skills,
                scope,
                focus,
                max_tokens,
            )
            .map_err(|e| e.to_string())?;
            serde_json::to_value(manifest).map_err(|e| e.to_string())
        }
        "zenko_context_browse" => {
            let uri = args
                .get("uri")
                .and_then(Value::as_str)
                .unwrap_or(CONTEXT_URI_SCHEME);
            let tier = args
                .get("tier")
                .and_then(Value::as_str)
                .and_then(ContextTier::parse)
                .unwrap_or(ContextTier::L1);
            let node = resolve_context_uri(&state.runtime.store, &snaps, &cfg.skills, uri, tier)
                .map_err(|e| e.to_string())?;
            serde_json::to_value(node).map_err(|e| e.to_string())
        }
        "zenko_ask" => {
            let prompt = args
                .get("prompt")
                .and_then(Value::as_str)
                .ok_or_else(|| "missing `prompt`".to_string())?;
            let sid = match args.get("session_id").and_then(Value::as_str) {
                Some(s) if !s.trim().is_empty() => s.trim().to_string(),
                _ => state
                    .runtime
                    .store
                    .create_session(
                        "MCP HTTP Session",
                        "mcp_http",
                        None,
                        None,
                        PermissionMode::Balanced,
                    )
                    .map_err(|e| e.to_string())?
                    .id,
            };
            let reply = state
                .runtime
                .run_turn(&sid, prompt, None)
                .await
                .map_err(|e| e.to_string())?;
            Ok(json!({
                "session_id": sid,
                "reply": reply,
            }))
        }
        "zenko_workflow_run" => {
            let list = zenko_memory::list_workflows(
                &cfg.resolved_data_dir(),
                &cfg.resolved_workspace_dir(),
            );
            Ok(json!({
                "workflows": list.into_iter().map(|w| json!({ "slug": w.slug, "name": w.name, "stages": w.stages.len() })).collect::<Vec<_>>()
            }))
        }
        "zenko_audit" | "zenko_profile" => {
            let prof = build_static_dynamic_profile(&state.runtime.store, Some(&proj))
                .map_err(|e| e.to_string())?;
            let faqs = state
                .runtime
                .store
                .list_faqs(Some(&proj), 50)
                .unwrap_or_default();
            Ok(json!({
                "profile": prof,
                "faq_count": faqs.len(),
            }))
        }
        "zenko_faq_match" => {
            let q = args.get("query").and_then(Value::as_str).unwrap_or("");
            let lim = args.get("limit").and_then(Value::as_u64).unwrap_or(5) as usize;
            let hits = state
                .runtime
                .store
                .match_faq(q, Some(&proj), lim)
                .map_err(|e| e.to_string())?;
            serde_json::to_value(hits).map_err(|e| e.to_string())
        }
        MCP_TOOL_PIPE => execute_http_mcp_pipe(state, &args),
        MCP_TOOL_DISPATCH => {
            let action = args
                .get("action")
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .unwrap_or_else(|| match args.get("tool").is_some() {
                    true => "call".into(),
                    false => "list".into(),
                });
            match action.as_str() {
                "list" => {
                    let catalog = http_mcp_tool_catalog();
                    Ok(json!({ "total": catalog.len(), "tools": catalog }))
                }
                "search" => {
                    let q = args
                        .get("query")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .to_ascii_lowercase();
                    let matches: Vec<Value> = http_mcp_tool_catalog()
                        .into_iter()
                        .filter(|t| q.is_empty() || t.to_string().to_ascii_lowercase().contains(&q))
                        .collect();
                    Ok(json!({ "query": q, "count": matches.len(), "tools": matches }))
                }
                "call" => {
                    let target = args
                        .get("tool")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .ok_or_else(|| "`zenko_dispatch` call requires `tool`".to_string())?;
                    if target == MCP_TOOL_DISPATCH {
                        return Err("recursive `zenko_dispatch` call is forbidden".to_string());
                    }
                    let inner = args.get("arguments").cloned().unwrap_or_else(|| json!({}));
                    Box::pin(execute_http_mcp_tool(state, target, inner)).await
                }
                other => Err(format!("unsupported `zenko_dispatch` action `{other}`")),
            }
        }
        other => Err(format!("unknown Streamable HTTP MCP tool `{other}`")),
    }
}

/// `POST /mcp` — MCP 2025–2026 Streamable HTTP JSON-RPC endpoint (JSON or SSE framing).
pub async fn api_mcp_http_post(
    State(state): State<WebState>,
    headers: HeaderMap,
    Query(query): Query<McpHttpQuery>,
    Json(req): Json<Value>,
) -> Response {
    // Explicit Origin CSRF guard against cross-site browser requests.
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok())
        && !is_loopback_origin(origin)
    {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "cross-origin /mcp request rejected" })),
        )
            .into_response();
    }

    let profile = query
        .profile
        .as_deref()
        .and_then(McpToolProfile::parse)
        .unwrap_or(McpToolProfile::Core);
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
    let id = req.get("id").cloned();

    // JSON-RPC notifications (no `id`) return 202 Accepted cleanly per MCP Streamable HTTP spec.
    if id.is_none() {
        return StatusCode::ACCEPTED.into_response();
    }
    let req_id = id.unwrap_or(Value::Null);

    let incoming_sid = headers
        .get(MCP_HTTP_SESSION_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    let mut response_sid = incoming_sid.clone();
    let rpc_body = match method {
        "initialize" => {
            let sid = format!("mcp_{}", new_id());
            if let Ok(mut guard) = mcp_sessions().lock() {
                if guard.len() > 256 {
                    guard.clear();
                }
                guard.insert(sid.clone());
            }
            response_sid = Some(sid);
            jsonrpc_ok(
                req_id,
                json!({
                    "protocolVersion": MCP_PROTOCOL_VERSION,
                    "capabilities": { "tools": {}, "resources": {} },
                    "serverInfo": {
                        "name": MCP_SERVER_NAME,
                        "version": MCP_SERVER_VERSION,
                        "transport": "streamable_http",
                        "profile": profile.as_str(),
                    }
                }),
            )
        }
        "ping" => jsonrpc_ok(req_id, json!({})),
        "resources/list" => {
            let resources: Vec<Value> = ContextRoot::ALL
                .iter()
                .map(|r| {
                    json!({
                        "uri": format!("{CONTEXT_URI_SCHEME}{}", r.as_str()),
                        "name": format!("zenko://{}", r.as_str()),
                        "description": r.description(),
                        "mimeType": "text/markdown",
                    })
                })
                .collect();
            jsonrpc_ok(req_id, json!({ "resources": resources }))
        }
        "resources/templates/list" => jsonrpc_ok(
            req_id,
            json!({
                "resourceTemplates": [
                    {
                        "uriTemplate": format!("{CONTEXT_URI_SCHEME}{{root}}/{{path}}"),
                        "name": "Zenko Context Node",
                        "mimeType": "text/markdown",
                    },
                    {
                        "uriTemplate": format!("{CONTEXT_ID_PREFIX}{{stable_id}}"),
                        "name": "Zenko Stable Context ID",
                        "mimeType": "text/markdown",
                    }
                ]
            }),
        ),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            let (base, tier) = match uri.split_once('?') {
                Some((b, qs)) => {
                    let t = qs
                        .split('&')
                        .filter_map(|p| p.split_once('='))
                        .find(|(k, _)| k.eq_ignore_ascii_case("tier"))
                        .and_then(|(_, v)| ContextTier::parse(v))
                        .unwrap_or(ContextTier::L1);
                    (b, t)
                }
                None => (uri, ContextTier::L1),
            };
            let cfg = state.runtime.config();
            let snaps = SnapshotManager::new(cfg.resolved_data_dir(), cfg.resolved_workspace_dir())
                .with_hub_dir(cfg.resolved_hub_dir());
            match resolve_context_uri(&state.runtime.store, &snaps, &cfg.skills, base, tier) {
                Ok(node) => jsonrpc_ok(
                    req_id,
                    json!({
                        "contents": [{
                            "uri": node.uri,
                            "mimeType": "text/markdown",
                            "text": node.body,
                        }]
                    }),
                ),
                Err(e) => jsonrpc_err(req_id, -32002, &e.to_string()),
            }
        }
        "tools/list" => {
            let all = http_mcp_tool_catalog();
            let total = all.len();
            let tools: Vec<Value> = all
                .into_iter()
                .filter(|t| {
                    let name = t.get("name").and_then(Value::as_str).unwrap_or("");
                    match profile {
                        McpToolProfile::Full => true,
                        McpToolProfile::Core => MCP_CORE_TOOLS.contains(&name),
                        McpToolProfile::Dev => {
                            MCP_CORE_TOOLS.contains(&name) || matches!(name, "zenko_faq_match" | "zenko_profile")
                        }
                    }
                })
                .collect();
            jsonrpc_ok(
                req_id,
                json!({
                    "tools": tools,
                    "profile": profile.as_str(),
                    "totalCatalogTools": total,
                }),
            )
        }
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match execute_http_mcp_tool(&state, name, args).await {
                Ok(data) => {
                    let text = serde_json::to_string_pretty(&data)
                        .unwrap_or_else(|_| data.to_string());
                    jsonrpc_ok(
                        req_id,
                        json!({
                            "content": [{ "type": "text", "text": text }],
                            "structuredContent": data,
                            "isError": false,
                        }),
                    )
                }
                Err(msg) => jsonrpc_ok(
                    req_id,
                    json!({
                        "content": [{ "type": "text", "text": format!("Error: {msg}") }],
                        "isError": true,
                    }),
                ),
            }
        }
        other => jsonrpc_err(req_id, -32601, &format!("method not found: {other}")),
    };

    let wants_sse = headers
        .get(header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|a| a.contains("text/event-stream"));

    let mut resp = match wants_sse {
        true => {
            let payload = format!(
                "event: message\ndata: {}\n\n",
                serde_json::to_string(&rpc_body).unwrap_or_else(|_| "{}".to_string())
            );
            (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "text/event-stream; charset=utf-8")],
                payload,
            )
                .into_response()
        }
        false => (StatusCode::OK, Json(rpc_body)).into_response(),
    };

    if let Some(sid) = response_sid
        && let Ok(val) = header::HeaderValue::from_str(&sid)
    {
        resp.headers_mut()
            .insert(header::HeaderName::from_static(MCP_HTTP_SESSION_HEADER), val);
    }
    resp
}

/// `DELETE /mcp` — terminates an active MCP Streamable HTTP session (`Mcp-Session-Id`).
pub async fn api_mcp_http_delete(headers: HeaderMap) -> Response {
    if let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok())
        && !is_loopback_origin(origin)
    {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "cross-origin /mcp delete rejected" })),
        )
            .into_response();
    }
    let Some(sid) = headers
        .get(MCP_HTTP_SESSION_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "missing Mcp-Session-Id header" })),
        )
            .into_response();
    };
    let existed = mcp_sessions()
        .lock()
        .ok()
        .map(|mut guard| guard.remove(sid))
        .unwrap_or(false);
    match existed {
        true => (StatusCode::OK, Json(json!({ "terminated": true, "session_id": sid }))).into_response(),
        false => (StatusCode::NOT_FOUND, Json(json!({ "terminated": false, "session_id": sid }))).into_response(),
    }
}
