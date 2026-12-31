pub mod api;
pub mod daemon;
pub mod middleware;

use axum::Router;
use axum::body::Body;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::middleware::from_fn_with_state;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post, put};
use rust_embed::Embed;
use std::borrow::Cow;
use std::future::IntoFuture;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use tower_http::CompressionLevel;
use tower_http::compression::predicate::{DefaultPredicate, Predicate};
use tower_http::compression::CompressionLayer;
use tower_http::limit::RequestBodyLimitLayer;
use tracing::info;
use zenko_core::{
    DEFAULT_SHUTDOWN_GRACE_SECS, IMMUTABLE_STATIC_FILES, IMMUTABLE_STATIC_PREFIXES, Result,
    ZenkoError,
};
use zenko_runtime::AgentRuntime;

/// Marker extension placed on zero-copy embedded assets served over loopback (`127.0.0.1` /
/// `localhost`) so `CompressionLayer` delivers raw `.rodata` slices directly with exact
/// `Content-Length` and zero on-the-fly `flate2` CPU/buffer overhead.
#[derive(Clone, Copy)]
struct LoopbackDirectAsset;

#[derive(Clone, Default)]
struct LoopbackAwareCompression {
    inner: DefaultPredicate,
}

impl Predicate for LoopbackAwareCompression {
    fn should_compress<B: axum::body::HttpBody>(&self, response: &axum::http::Response<B>) -> bool {
        if response.extensions().get::<LoopbackDirectAsset>().is_some() {
            return false;
        }
        if let Some(ct) = response
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            && (ct.starts_with("font/") || ct.starts_with("image/") || ct.starts_with("video/") || ct.starts_with("audio/"))
        {
            return false;
        }
        self.inner.should_compress(response)
    }
}

fn is_loopback_request(headers: &HeaderMap) -> bool {
    match headers.get(header::HOST).and_then(|v| v.to_str().ok()) {
        None => true,
        Some(raw) => {
            let host = raw
                .strip_prefix('[')
                .and_then(|s| s.split(']').next())
                .unwrap_or_else(|| raw.split(':').next().unwrap_or(raw));
            matches!(host, "127.0.0.1" | "localhost" | "::1")
        }
    }
}

fn is_immutable_static_path(path: &str) -> bool {
    IMMUTABLE_STATIC_PREFIXES.iter().any(|p| path.starts_with(p))
        || IMMUTABLE_STATIC_FILES.contains(&path)
}

#[derive(Embed)]
#[folder = "../../webui/dist"]
struct EmbeddedWebAssets;

#[derive(Clone)]
pub struct WebState {
    pub runtime: Arc<AgentRuntime>,
    pub telegram_reload: Arc<Notify>,
    pub shutdown: CancellationToken,
    pub oauth: api::OpenAiOAuthFlowManager,
}

fn asset_etag(hash: [u8; 32]) -> String {
    let mut out = String::with_capacity(18);
    out.push('"');
    for b in &hash[..8] {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out.push('"');
    out
}

fn serve_embedded_asset(
    req_headers: &HeaderMap,
    asset: rust_embed::EmbeddedFile,
    mime: &str,
    cache_control: &str,
) -> Response {
    let etag = asset_etag(asset.metadata.sha256_hash());
    if let Some(inm) = req_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        && (inm.trim() == etag || inm.split(',').any(|t| t.trim() == etag))
    {
        return Response::builder()
            .status(StatusCode::NOT_MODIFIED)
            .header(header::ETAG, etag)
            .header(header::CACHE_CONTROL, cache_control)
            .body(Body::empty())
            .unwrap_or_else(|_| StatusCode::NOT_MODIFIED.into_response());
    }
    // Zero-copy static body from binary `.rodata` in release builds (`Cow::Borrowed`)
    let content_len = asset.data.len();
    let body = match asset.data {
        Cow::Borrowed(slice) => Body::from(slice),
        Cow::Owned(vec) => Body::from(vec),
    };
    let mut resp = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, cache_control)
        .header(header::ETAG, etag)
        .header(header::CONTENT_LENGTH, content_len)
        .body(body)
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    if is_loopback_request(req_headers) {
        resp.extensions_mut().insert(LoopbackDirectAsset);
    }
    resp
}

async fn serve_spa(headers: HeaderMap, uri: Uri) -> Response {
    let raw_path = uri.path().trim_start_matches('/');
    // Never mask missing `/api/*` or `/v1/*` endpoints with `200 OK index.html`
    if raw_path == "api"
        || raw_path.starts_with("api/")
        || raw_path == "v1"
        || raw_path.starts_with("v1/")
    {
        return (
            StatusCode::NOT_FOUND,
            axum::Json(serde_json::json!({ "error": "not found" })),
        )
            .into_response();
    }
    let path = if raw_path.is_empty() {
        "index.html"
    } else {
        raw_path
    };

    if let Some(asset) = EmbeddedWebAssets::get(path) {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        let cache = match is_immutable_static_path(path) {
            true => "public, max-age=31536000, immutable",
            false => "no-cache",
        };
        return serve_embedded_asset(&headers, asset, mime.as_ref(), cache);
    }

    // SPA client-route fallback to index.html
    if let Some(index) = EmbeddedWebAssets::get("index.html") {
        return serve_embedded_asset(&headers, index, "text/html; charset=utf-8", "no-cache");
    }

    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Zenko WebUI assets not built. Run `bun run build` inside webui/.",
    )
        .into_response()
}

pub fn build_router(state: WebState) -> Router {
    let public_routes = Router::new()
        .route("/api/health", get(api::api_health))
        .route("/api/login", post(api::api_login))
        .route("/api/bootstrap", get(api::api_bootstrap))
        .route("/api/schemas/studio", get(api::api_schemas_studio))
        .route("/api/schemas/settings", get(api::api_schemas_settings))
        .route("/api/webhooks/{source}", post(api::api_webhook_ingest));

    let protected_routes = Router::new()
        // Core Telemetry, Dashboard, Logs, Models & SSE
        .route("/api/events", get(api::api_events_sse))
        .route("/api/telemetry", get(api::api_telemetry))
        .route("/api/dashboard", get(api::api_dashboard))
        .route("/api/logs", get(api::api_logs))
        .route("/api/models", get(api::api_models))
        .route(
            "/api/models/favorites/toggle",
            post(api::api_toggle_favorite_model),
        )
        .route("/api/models/reliability", get(api::api_model_reliability))
        .route(
            "/api/local-runtimes",
            get(api::api_get_local_runtimes).post(api::api_upsert_local_runtime),
        )
        .route(
            "/api/local-runtimes/stop",
            post(api::api_stop_local_runtime),
        )
        .route(
            "/api/local-runtimes/{id}",
            delete(api::api_delete_local_runtime),
        )
        .route(
            "/api/local-runtimes/{id}/start",
            post(api::api_start_local_runtime),
        )
        .route(
            "/api/oauth/openai-codex/start",
            post(api::api_oauth_openai_codex_start),
        )
        .route(
            "/api/oauth/openai-codex/cancel",
            post(api::api_oauth_openai_codex_cancel),
        )
        .route(
            "/api/oauth/openai-codex/status",
            get(api::api_oauth_openai_codex_status),
        )
        .route(
            "/api/oauth/openai-codex",
            delete(api::api_oauth_openai_codex_logout),
        )
        .route("/api/eval/run", get(api::api_eval_run).post(api::api_eval_run))
        .route("/api/tools/lattice", get(api::api_get_tool_lattice))
        .route(
            "/api/tools/health/{name}/reset",
            post(api::api_reset_tool_health),
        )
        .route(
            "/api/mcp/pins/{server}/{tool}/repin",
            post(api::api_repin_mcp_tool),
        )
        .route("/api/audit", get(api::api_audit_run).post(api::api_audit_run))
        .route("/api/audit/chain", get(api::api_audit_chain))
        .route("/api/traces", get(api::api_get_traces))
        .route("/api/traces/flush", post(api::api_flush_traces))
        .route("/api/utcp", get(api::api_list_utcp_sources))
        .route("/api/utcp/resync", post(api::api_resync_utcp_sources))
        .route("/api/packs/export", post(api::api_export_pack))
        .route("/api/packs/import", post(api::api_import_pack))
        .route("/api/packs/recommend", get(api::api_recommend_packs))
        .route("/api/packs/install", post(api::api_install_starter_pack))
        // Host Environment Registry (`zenko://host/` — specs, apps, directory bookmarks, learned patterns)
        .route("/api/host", get(api::api_get_host))
        .route("/api/host/refresh", post(api::api_refresh_host))
        .route("/api/host/dirs", post(api::api_bookmark_host_dir))
        .route("/api/host/dirs/{alias}", delete(api::api_delete_host_dir))
        .route("/api/host/apps/pin", post(api::api_pin_host_app))
        .route(
            "/api/host/patterns/{intent}",
            delete(api::api_delete_host_pattern),
        )
        // Sessions, Projects & Approvals
        .route(
            "/api/projects",
            get(api::api_list_projects).post(api::api_create_project),
        )
        .route(
            "/api/projects/{id}",
            patch(api::api_update_project).delete(api::api_delete_project),
        )
        .route(
            "/api/sessions",
            get(api::api_list_sessions).post(api::api_create_session),
        )
        .route("/api/sessions/search", get(api::api_search_sessions))
        .route(
            "/api/sessions/{id}",
            get(api::api_get_session)
                .patch(api::api_update_session)
                .delete(api::api_delete_session),
        )
        .route("/api/sessions/{id}/clear", post(api::api_clear_session))
        .route("/api/sessions/{id}/messages", post(api::api_send_message))
        .route(
            "/api/sessions/{id}/attachments/{file}",
            get(api::api_get_session_attachment),
        )
        .route("/api/workspace/files", get(api::api_search_workspace_files))
        .route(
            "/api/attachments/clipboard",
            post(api::api_read_clipboard_attachments),
        )
        .route("/api/suggest", post(api::api_suggest))
        .route(
            "/api/suggest/config",
            get(api::api_suggest_stats).patch(api::api_update_suggest_config),
        )
        .route(
            "/api/notifications/config",
            get(api::api_get_notifications_config).patch(api::api_update_notifications_config),
        )
        // Voice (TTS Read Aloud + STT Mic Dictation + Local CPU Model Manager)
        .route(
            "/api/voice/config",
            get(api::api_get_voice_config).patch(api::api_update_voice_config),
        )
        .route("/api/voice/tts", post(api::api_voice_tts))
        .route("/api/voice/tts/stream", post(api::api_voice_tts_stream))
        .route("/api/voice/stt", post(api::api_voice_stt))
        .route(zenko_core::VOICE_LIVE_WS_PATH, get(api::api_voice_stt_live_ws))
        .route("/api/voice/local/status", get(api::api_voice_local_status))
        .route("/api/voice/local/control", post(api::api_voice_local_control))
        .route(
            "/api/voice/models/{id}/download",
            post(api::api_download_voice_model),
        )
        .route(
            "/api/voice/models/{id}",
            delete(api::api_delete_voice_model),
        )
        .route("/api/sessions/{id}/steer", post(api::api_steer_session))
        .route(
            "/api/sessions/{id}/background",
            post(api::api_background_session),
        )
        .route("/api/sessions/{id}/queue", get(api::api_list_session_queue))
        .route(
            "/api/sessions/{id}/queue/{qid}",
            delete(api::api_cancel_session_queue),
        )
        .route(
            "/api/sessions/{id}/queue/{qid}/steer",
            post(api::api_steer_queued_prompt),
        )
        .route("/api/sessions/{id}/stop", post(api::api_stop_session))
        .route("/api/sessions/{id}/branch", post(api::api_switch_branch))
        .route("/api/sessions/{id}/context", get(api::api_get_session_context))
        .route("/api/sessions/{id}/zpowers", get(api::api_get_session_zpowers))
        .route("/api/sessions/{id}/export", get(api::api_export_session))
        .route("/api/export", get(api::api_export_batch))
        // Phase 6: Durable SQLite Task DAG, Plan Approval & Shadow-Git Checkpoints / Rewind
        .route(
            "/api/sessions/{id}/tasks",
            get(api::api_list_session_tasks).post(api::api_create_session_task),
        )
        .route(
            "/api/sessions/{id}/tasks/{tid}",
            patch(api::api_update_session_task).delete(api::api_delete_session_task),
        )
        .route(
            "/api/sessions/{id}/tasks/{tid}/claim",
            post(api::api_claim_session_task),
        )
        .route(
            "/api/sessions/{id}/approve-plan",
            post(api::api_approve_session_plan),
        )
        .route(
            "/api/sessions/{id}/checkpoints",
            get(api::api_list_session_checkpoints),
        )
        .route(
            "/api/checkpoints/{cp_id}/diff",
            get(api::api_diff_checkpoint),
        )
        .route("/api/sessions/{id}/rewind", post(api::api_rewind_session))
        .route("/api/checkpoints/prune", post(api::api_prune_checkpoints))
        .route("/api/approvals/{id}", post(api::api_resolve_approval))
        // Autonomous Orchestrator & Interactive Clarifications
        .route("/api/clarifications", get(api::api_list_clarifications))
        .route("/api/clarifications/{id}", post(api::api_resolve_clarification))
        .route("/api/orchestrator/triage", post(api::api_orchestrator_triage))
        // Phase 5 / 5.5 Async Subagents, Worktrees & Inter-Agent Mailbox
        .route(
            "/api/agents",
            get(api::api_list_agents).post(api::api_spawn_agent),
        )
        .route("/api/agents/prune", post(api::api_prune_agent_worktrees))
        .route(
            "/api/agents/{id}",
            get(api::api_get_agent).delete(api::api_kill_agent),
        )
        .route("/api/agents/{id}/message", post(api::api_message_agent))
        .route("/api/agents/{id}/diff", get(api::api_agent_diff))
        .route("/api/agents/{id}/merge", post(api::api_merge_agent_worktree))
        .route(
            "/api/agents/{id}/discard",
            post(api::api_discard_agent_worktree),
        )
        // Unified ZenkoTasks Control Plane (full CRUD; `/api/tasks` mirrors `/api/jobs`)
        .route(
            "/api/jobs",
            get(api::api_list_jobs).post(api::api_start_job),
        )
        .route(
            "/api/tasks",
            get(api::api_list_jobs).post(api::api_start_job),
        )
        .route("/api/jobs/prune", post(api::api_prune_jobs))
        .route("/api/tasks/prune", post(api::api_prune_jobs))
        .route(
            "/api/jobs/{id}",
            patch(api::api_update_job).delete(api::api_delete_job),
        )
        .route(
            "/api/tasks/{id}",
            patch(api::api_update_job).delete(api::api_delete_job),
        )
        .route("/api/jobs/{id}/output", get(api::api_read_job_output))
        .route("/api/tasks/{id}/output", get(api::api_read_job_output))
        .route("/api/jobs/{id}/clear", post(api::api_clear_job_output))
        .route("/api/tasks/{id}/clear", post(api::api_clear_job_output))
        .route("/api/jobs/{id}/wait", post(api::api_wait_job))
        .route("/api/tasks/{id}/wait", post(api::api_wait_job))
        .route("/api/jobs/{id}/input", post(api::api_job_input))
        .route("/api/tasks/{id}/input", post(api::api_job_input))
        .route("/api/jobs/{id}/stdin", post(api::api_job_input))
        .route("/api/tasks/{id}/stdin", post(api::api_job_input))
        .route("/api/jobs/{id}/restart", post(api::api_restart_job))
        .route("/api/tasks/{id}/restart", post(api::api_restart_job))
        .route("/api/jobs/{id}/stop", post(api::api_stop_job))
        .route("/api/tasks/{id}/stop", post(api::api_stop_job))
        // Zenko Hub (`~/zenko_hub/` creations browser) & ZCraft live artifact preview/inspect/download/QA/copy
        .route("/api/hub", get(api::api_list_hub))
        .route("/api/zcraft/file", get(api::api_zcraft_file))
        .route("/api/zcraft/inspect", get(api::api_zcraft_inspect))
        .route("/api/zcraft/preview", get(api::api_zcraft_preview))
        .route("/api/zcraft/qa", get(api::api_zcraft_qa))
        .route("/api/zcraft/destinations", get(api::api_zcraft_destinations))
        .route("/api/zcraft/copy", post(api::api_zcraft_copy))
        .route("/api/zcraft/quick-op", post(api::api_zcraft_quick_op))
        // Right Sidebar Generative Widgets (`ZWidgets` — built-in + AI-created + Vault secrets)
        .route(
            "/api/widgets",
            get(api::api_list_widgets).post(api::api_upsert_widget),
        )
        .route(
            "/api/widgets/{id}",
            patch(api::api_patch_widget).delete(api::api_delete_widget),
        )
        .route("/api/widgets/{id}/refresh", post(api::api_refresh_widget))
        .route("/api/widgets/{id}/action", post(api::api_widget_action))
        .route("/api/widgets/{id}/secret", post(api::api_set_widget_secret))
        .route("/api/zcraft/templates", get(api::api_zcraft_templates))
        .route("/api/zcraft/from-template", post(api::api_zcraft_from_template))
        .route("/api/zcraft/meta", get(api::api_zcraft_meta))
        .route("/api/zcraft/open", post(api::api_zcraft_open))
        // ZStudio live interactive darkroom grading, material studio, scene-cut detection & video trim/interchange
        .route("/api/zstudio/presets", get(api::api_zstudio_presets))
        .route("/api/zstudio/photo-grade", post(api::api_zstudio_photo_grade))
        .route("/api/zstudio/video-cuts", get(api::api_zstudio_video_cuts))
        .route("/api/zstudio/video-trim", post(api::api_zstudio_video_trim))
        .route(
            "/api/zstudio/material/presets",
            get(api::api_zstudio_material_presets),
        )
        .route(
            "/api/zstudio/material/preview-glb",
            post(api::api_zstudio_material_preview_glb),
        )
        .route("/api/zstudio/project", get(api::api_zstudio_project_get))
        .route(
            "/api/zstudio/project/save",
            post(api::api_zstudio_project_save),
        )
        .route(
            "/api/zstudio/project/history",
            post(api::api_zstudio_project_history),
        )
        .route(
            "/api/zstudio/project/preview",
            post(api::api_zstudio_project_preview),
        )
        .route(
            "/api/zstudio/project/render",
            post(api::api_zstudio_project_render),
        )
        // Component Customization Engine
        .route("/api/ui/active", put(api::api_update_active_ui))
        .route("/api/ui/preset/{preset_id}", post(api::api_apply_ui_preset))
        .route("/api/ui/profiles", post(api::api_create_ui_profile))
        .route(
            "/api/ui/profiles/{id}/activate",
            post(api::api_activate_ui_profile),
        )
        .route(
            "/api/ui/background-image",
            post(api::api_upload_background_image),
        )
        .route(
            "/api/ui/background-image/{filename}",
            get(api::api_serve_background_image),
        )
        .route("/api/chat/greeting", get(api::api_chat_greeting))
        // Setup & Gateways
        .route("/api/setup", post(api::api_save_setup))
        .route("/api/setup/fallbacks", patch(api::api_update_fallbacks))
        .route("/api/setup/streaming", patch(api::api_update_streaming))
        .route(
            "/api/vault/keys",
            get(api::api_list_vault_keys).post(api::api_upsert_vault_key),
        )
        .route("/api/vault/keys/{slot}", delete(api::api_delete_vault_key))
        .route("/api/context/concise", patch(api::api_update_context_concise))
        .route("/api/context/zmode", patch(api::api_update_context_zmode))
        // Native Token Economy Engine
        .route("/api/economy", get(api::api_get_economy))
        .route("/api/economy/config", patch(api::api_update_economy_config))
        .route("/api/economy/micro-skills", post(api::api_add_micro_skill))
        .route(
            "/api/economy/micro-skills/{id}",
            delete(api::api_retire_micro_skill),
        )
        .route("/api/economy/tools/prune", post(api::api_prune_tool))
        .route("/api/economy/tools/restore", post(api::api_restore_tool))
        .route("/api/economy/tools/reaudit", post(api::api_reaudit_tools))
        .route(
            "/api/economy/minimalism/debt",
            get(api::api_economy_minimalism_debt),
        )
        .route(
            "/api/economy/minimalism/audit",
            get(api::api_economy_minimalism_audit),
        )
        .route("/api/economy/discover", get(api::api_economy_discover))
        .route(
            "/api/economy/filters/verify",
            get(api::api_economy_verify_filters),
        )
        .route(
            "/api/economy/filters/trust",
            post(api::api_economy_trust_filters).delete(api::api_economy_untrust_filters),
        )
        .route("/api/economy/evolve", post(api::api_economy_evolve))
        .route(
            "/api/setup/verify-provider",
            post(api::api_verify_provider),
        )
        .route(
            "/api/setup/verify-openrouter",
            post(api::api_verify_provider),
        )
        .route("/api/setup/verify-telegram", post(api::api_verify_telegram))
        .route(
            "/api/gateways/telegram",
            get(api::api_get_telegram).post(api::api_update_telegram),
        )
        .route(
            "/api/gateways/telegram/pair",
            post(api::api_create_telegram_pair),
        )
        .route(
            "/api/gateways/telegram/peers/{peer_id}",
            delete(api::api_delete_telegram_peer),
        )
        // Memory, Skills & Automation
        .route("/api/memory", get(api::api_get_memory))
        .route("/api/memory/doc/{name}", put(api::api_save_doc))
        .route("/api/memory/entries", post(api::api_add_memory))
        .route(
            "/api/memory/entries/{id}",
            patch(api::api_update_memory).delete(api::api_delete_memory),
        )
        .route(
            "/api/memory/dream",
            get(api::api_get_dream_status).post(api::api_run_dream),
        )
        .route("/api/memory/history", get(api::api_list_memory_history))
        .route("/api/memory/rollback", post(api::api_rollback_memory_doc))
        .route("/api/memory/consolidate", post(api::api_consolidate_memories))
        .route("/api/memory/forget", post(api::api_forget_semantic))
        .route("/api/context/browse", get(api::api_context_browse))
        .route("/api/context/retrieve", get(api::api_context_retrieve))
        .route("/api/context/manifest", get(api::api_context_manifest))
        // Unified Knowledge Graph (MegaMemory + Graphify + Obsidian)
        .route("/api/graph", get(api::api_get_knowledge_graph))
        .route("/api/graph/explain", get(api::api_explain_knowledge_node))
        .route("/api/graph/path", get(api::api_knowledge_graph_path))
        .route("/api/graph/query", get(api::api_query_knowledge_graph))
        .route(
            "/api/graph/link",
            post(api::api_create_graph_link)
                .patch(api::api_update_graph_link)
                .delete(api::api_delete_graph_link),
        )
        .route(
            "/api/graph/concepts",
            post(api::api_create_graph_concept)
                .put(api::api_update_graph_concept)
                .delete(api::api_delete_graph_concept),
        )
        .route(
            "/api/graph/concepts/merge",
            post(api::api_merge_graph_concepts),
        )
        .route(
            "/api/context/aliases",
            get(api::api_context_aliases).post(api::api_upsert_context_alias),
        )
        .route("/api/context/outcomes", get(api::api_context_outcomes))
        .route(
            "/api/workflows",
            get(api::api_list_workflows).post(api::api_save_workflow),
        )
        .route("/api/workflows/runs", get(api::api_list_workflow_runs))
        .route(
            "/api/workflows/snapshots",
            get(api::api_list_workflow_snapshots),
        )
        .route(
            "/api/workflows/{slug}",
            get(api::api_get_workflow)
                .patch(api::api_patch_workflow)
                .delete(api::api_delete_workflow),
        )
        .route(
            "/api/workflows/{slug}/snapshots",
            get(api::api_list_workflow_snapshots_for_slug),
        )
        .route(
            "/api/workflows/{slug}/rollback",
            post(api::api_rollback_workflow),
        )
        .route(
            "/api/workflows/{slug}/approve",
            post(api::api_approve_workflow),
        )
        .route("/api/workflows/{slug}/run", post(api::api_run_workflow))
        .route(
            "/api/context/relations",
            get(api::api_context_relations)
                .post(api::api_link_context_relation)
                .delete(api::api_unlink_context_relation),
        )
        .route("/api/skills", get(api::api_list_skills))
        .route("/api/skills/health", get(api::api_skill_health))
        .route("/api/skills/history", get(api::api_list_skill_history))
        .route("/api/skills/rollback", post(api::api_rollback_skill))
        .route(
            "/api/skills/patches/{id}/apply",
            post(api::api_apply_skill_patch),
        )
        .route(
            "/api/skills/patches/{id}/dismiss",
            post(api::api_dismiss_skill_patch),
        )
        .route(
            "/api/skills/{slug}",
            get(api::api_get_skill)
                .put(api::api_save_skill)
                .patch(api::api_patch_skill)
                .delete(api::api_delete_skill),
        )
        .route(
            "/api/skills/{slug}/subfile",
            get(api::api_get_skill_subfile)
                .put(api::api_put_skill_subfile)
                .patch(api::api_patch_skill_subfile)
                .delete(api::api_delete_skill_subfile),
        )
        .route("/api/skills/{slug}/approve", post(api::api_approve_skill))
        .route("/api/skills/{slug}/toggle", post(api::api_toggle_skill))
        .route("/api/automation", get(api::api_get_automation))
        .route(
            "/api/hooks",
            get(api::api_get_hooks).patch(api::api_update_hooks),
        )
        .route(
            "/api/goals",
            get(api::api_list_goals).post(api::api_create_goal),
        )
        .route(
            "/api/goals/{id}",
            get(api::api_get_goal)
                .patch(api::api_update_goal)
                .delete(api::api_delete_goal),
        )
        .route("/api/goals/{id}/run", post(api::api_run_goal_now))
        .route("/api/triggers", get(api::api_list_triggers))
        .route("/api/triggers/webhooks", post(api::api_upsert_webhook_rule))
        .route(
            "/api/triggers/webhooks/{id}",
            delete(api::api_delete_webhook_rule),
        )
        .route("/api/triggers/watchers", post(api::api_upsert_watcher))
        .route(
            "/api/triggers/watchers/{id}",
            delete(api::api_delete_watcher),
        )
        .route("/api/cron", post(api::api_create_cron))
        .route(
            "/api/cron/{id}",
            patch(api::api_update_cron).delete(api::api_delete_cron),
        )
        .route("/api/cron/{id}/run", post(api::api_run_cron_now))
        // Phase 7: External MCP Client Servers, Pooled LSP & Pluggable Web Search
        .route(
            "/api/mcp/servers",
            get(api::api_list_mcp_servers).post(api::api_upsert_mcp_server),
        )
        .route(
            "/api/mcp/servers/{name}",
            delete(api::api_delete_mcp_server),
        )
        .route(
            "/api/mcp/servers/{name}/sync",
            post(api::api_sync_mcp_server),
        )
        .route(
            "/api/mcp/servers/{name}/toggle",
            post(api::api_toggle_mcp_server),
        )
        .route("/api/lsp/status", get(api::api_lsp_status))
        .route("/api/lsp/stop", post(api::api_lsp_stop))
        .route("/api/web-search", put(api::api_update_web_search))
        .route("/api/web-search/stats", get(api::api_web_search_stats))
        .route(
            "/api/web-search/cache",
            delete(api::api_clear_web_search_cache),
        )
        // Internal Research Vault (Hybrid FTS5 + TurboQuant CRUD & Conditional Delta Refresh)
        .route("/api/research-vault", get(api::api_research_vault_overview))
        .route("/api/research-vault/recall", get(api::api_research_vault_recall))
        .route(
            "/api/research-vault/topics",
            post(api::api_research_vault_upsert_topic),
        )
        .route(
            "/api/research-vault/topics/{slug}",
            get(api::api_research_vault_get_topic)
                .patch(api::api_research_vault_patch_topic)
                .delete(api::api_research_vault_delete_topic),
        )
        .route(
            "/api/research-vault/topics/{slug}/refresh",
            post(api::api_research_vault_refresh_topic),
        )
        .route(
            "/api/research-vault/sources",
            post(api::api_research_vault_add_source)
                .delete(api::api_research_vault_delete_source),
        )
        .route(
            "/api/research-vault/sources/pin",
            patch(api::api_research_vault_pin_source),
        )
        .route("/api/research-vault/prune", post(api::api_research_vault_prune))
        .route(
            "/api/research-vault/config",
            put(api::api_research_vault_update_config),
        )
        .route("/api/browser/status", get(api::api_browser_status))
        .route("/api/browser/config", put(api::api_update_browser_config))
        .route("/api/browser/open", post(api::api_browser_open))
        .route("/api/browser/action", post(api::api_browser_control))
        .route("/api/browser/doctor", get(api::api_browser_doctor))
        .route("/api/browser/inspector", get(api::api_browser_inspector))
        .route("/api/browser/screenshot", get(api::api_browser_screenshot))
        .route("/api/browser/takeover", post(api::api_browser_takeover))
        .route("/api/browser/tab/switch", post(api::api_browser_tab_switch))
        .route("/api/browser/tab/close", post(api::api_browser_tab_close))
        .route(
            "/api/browser/bookmarks",
            get(api::api_browser_bookmarks_list).post(api::api_browser_bookmarks_add),
        )
        .route(
            "/api/browser/bookmarks/{id}",
            delete(api::api_browser_bookmarks_delete),
        )
        .route(
            "/api/browser/history",
            get(api::api_browser_history_list).delete(api::api_browser_history_clear),
        )
        .route(
            "/api/browser/logins",
            get(api::api_browser_logins_list).post(api::api_browser_logins_save),
        )
        .route(
            "/api/browser/logins/{id}",
            delete(api::api_browser_logins_delete),
        )
        // OpenAI-Compatible Agent-to-Agent API (protected by admin Bearer/cookie auth)
        .route("/v1/models", get(api::api_openai_models))
        .route(
            "/v1/chat/completions",
            post(api::api_openai_chat_completions),
        )
        // MCP 2025-2026 Streamable HTTP Server (`POST`/`DELETE /mcp`, loopback CSRF + auth guarded)
        .route(
            "/mcp",
            post(api::api_mcp_http_post).delete(api::api_mcp_http_delete),
        )
        .layer(from_fn_with_state(
            state.clone(),
            api::require_api_auth_middleware,
        ));

    public_routes
        .merge(protected_routes)
        // Embedded Static SPA Fallback (zero Node.js at runtime)
        .fallback(serve_spa)
        .layer(from_fn_with_state(
            state.clone(),
            api::security_headers_and_host_guard_middleware,
        ))
        .layer(from_fn_with_state(
            state.clone(),
            middleware::hono_logger_middleware,
        ))
        .layer(DefaultBodyLimit::max(
            zenko_core::WEBUI_MAX_REQUEST_BODY_BYTES,
        ))
        .layer(RequestBodyLimitLayer::new(
            zenko_core::WEBUI_MAX_REQUEST_BODY_BYTES,
        ))
        .layer(
            CompressionLayer::new()
                .quality(CompressionLevel::Fastest)
                .compress_when(LoopbackAwareCompression::default()),
        )
        .with_state(state)
}

/// Running handle for an embedded Zenko WebUI server bound to a local socket.
pub struct EmbeddedServerHandle {
    pub addr: SocketAddr,
    pub task: tokio::task::JoinHandle<Result<()>>,
}

/// Bind an HTTP listener on `bind_addr` (pass port `0` for an ephemeral loopback port)
/// and spawn the embedded Zenko WebUI Axum router until `cancel` is triggered.
pub async fn spawn_embedded(
    runtime: Arc<AgentRuntime>,
    telegram_reload: Arc<Notify>,
    cancel: CancellationToken,
    bind_addr: SocketAddr,
) -> Result<EmbeddedServerHandle> {
    let state = WebState {
        runtime,
        telegram_reload,
        shutdown: cancel.clone(),
        oauth: api::OpenAiOAuthFlowManager::default(),
    };
    let app = build_router(state);

    let listener = tokio::net::TcpListener::bind(bind_addr).await?;
    let local_addr = listener.local_addr()?;
    info!(url = %format!("http://{local_addr}"), "zenko WebUI listening (embedded static bundle)");

    let task = tokio::spawn(async move {
        let srv_cancel = cancel.clone();
        let mut server = Box::pin(
            axum::serve(
                listener,
                app.into_make_service_with_connect_info::<SocketAddr>(),
            )
            .with_graceful_shutdown(async move {
                srv_cancel.cancelled().await;
            })
            .into_future(),
        );

        let grace = Duration::from_secs(DEFAULT_SHUTDOWN_GRACE_SECS);
        tokio::select! {
            res = &mut server => {
                res.map_err(|e| ZenkoError::Gateway(format!("webui server error: {e}")))?;
            }
            _ = cancel.cancelled() => {
                if let Ok(res) = tokio::time::timeout(grace, &mut server).await {
                    res.map_err(|e| ZenkoError::Gateway(format!("webui server error: {e}")))?;
                }
            }
        }
        Ok(())
    });

    Ok(EmbeddedServerHandle {
        addr: local_addr,
        task,
    })
}

pub async fn serve(
    runtime: Arc<AgentRuntime>,
    telegram_reload: Arc<Notify>,
    cancel: CancellationToken,
) -> Result<()> {
    let cfg = runtime.config();
    let addr_str = format!("{}:{}", cfg.webui.bind, cfg.webui.port);
    let addr: SocketAddr = addr_str
        .parse()
        .map_err(|e| ZenkoError::Config(format!("invalid webui bind `{addr_str}`: {e}")))?;

    let handle = spawn_embedded(runtime, telegram_reload, cancel, addr).await?;
    handle
        .task
        .await
        .map_err(|e| ZenkoError::Gateway(format!("webui server task panicked: {e}")))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use futures_util::StreamExt;
    use tower::ServiceExt;
    use zenko_core::ZenkoConfig;

    #[tokio::test]
    async fn webui_serves_embedded_spa_and_api() {
        let dir = std::env::temp_dir().join(format!("zenko_web_test_{}", zenko_core::new_id()));
        let mut cfg = ZenkoConfig::default();
        cfg.general.data_dir = dir.display().to_string();
        cfg.general.hub_dir = dir.join("hub").display().to_string();
        cfg.general.workspace_dir = dir.display().to_string();
        cfg.general.setup_completed = true;
        cfg.webui.require_auth = false;

        let (rt, _logs) =
            AgentRuntime::build(dir.join("zenko.toml"), cfg).expect("build runtime");
        let shutdown = CancellationToken::new();
        let app = build_router(WebState {
            runtime: rt.clone(),
            telegram_reload: Arc::new(Notify::new()),
            shutdown: shutdown.clone(),
            oauth: api::OpenAiOAuthFlowManager::default(),
        });

        // Verify zero-copy static asset ETag & 304 Not Modified roundtrip
        let root_resp = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).expect("root req"))
            .await
            .expect("root resp");
        assert_eq!(root_resp.status(), StatusCode::OK);
        let etag = root_resp
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .expect("root asset must include ETag")
            .to_string();
        let not_mod = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header(header::IF_NONE_MATCH, etag)
                    .body(Body::empty())
                    .expect("304 req"),
            )
            .await
            .expect("304 resp");
        assert_eq!(not_mod.status(), StatusCode::NOT_MODIFIED);

        for path in [
            "/",
            "/api/health",
            "/api/bootstrap",
            "/api/dashboard",
            "/api/gateways/telegram",
            "/api/memory",
            "/api/memory/dream",
            "/api/memory/history",
            "/api/sessions/search?q=test",
            "/api/automation",
            "/api/logs",
            "/api/jobs",
            "/api/tasks",
            "/api/hub",
            "/api/clarifications",
            "/api/agents",
            "/api/models",
            "/v1/models",
        ] {
            let resp = app
                .clone()
                .oneshot(Request::builder().uri(path).body(Body::empty()).expect("req"))
                .await
                .expect("resp");
            assert_eq!(resp.status(), StatusCode::OK, "path {path} failed");
        }

        let boot_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/bootstrap")
                    .body(Body::empty())
                    .expect("bootstrap req"),
            )
            .await
            .expect("bootstrap resp");
        assert_eq!(boot_resp.status(), StatusCode::OK);
        let boot_bytes = axum::body::to_bytes(boot_resp.into_body(), 4 * 1024 * 1024)
            .await
            .expect("bootstrap body");
        let boot_json: serde_json::Value =
            serde_json::from_slice(&boot_bytes).expect("bootstrap json");
        let chat_presets = boot_json["chat_ui_presets"]
            .as_array()
            .expect("chat_ui_presets array");
        assert_eq!(chat_presets.len(), 3);
        assert!(chat_presets
            .iter()
            .any(|p| p["id"] == "interleaved" && p["execution_flow_mode"] == "interleaved"));
        let global_theme_cats = boot_json["global_theme_schema"]
            .as_array()
            .expect("global_theme_schema array");
        assert_eq!(global_theme_cats.len(), zenko_core::GLOBAL_THEME_SCHEMA.len());
        let schema_cats = boot_json["studio_schema"]
            .as_array()
            .expect("studio_schema array");
        assert_eq!(schema_cats.len(), zenko_core::STUDIO_SCHEMA.len());
        assert!(schema_cats.iter().any(|c| c["id"] == "left_menubar"));
        assert!(schema_cats.iter().any(|c| c["id"] == "right_menubar"));
        assert!(schema_cats.iter().any(|c| c["id"] == "preview_sidebar"));

        // Verify fresh installs default to Warm Terracotta and serve the embedded Kitsune SVG favicon
        let initial_active = rt.store.get_active_ui_profile().expect("initial profile");
        assert_eq!(initial_active.config.preset_id, "warm_terracotta");
        let fav_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/favicon.svg")
                    .body(Body::empty())
                    .expect("favicon req"),
            )
            .await
            .expect("favicon resp");
        assert_eq!(fav_resp.status(), StatusCode::OK);
        let fav_bytes = axum::body::to_bytes(fav_resp.into_body(), 256 * 1024)
            .await
            .expect("favicon body");
        let fav_str = std::str::from_utf8(&fav_bytes).expect("favicon utf8");
        assert!(fav_str.contains("<svg") && fav_str.contains("viewBox=\"0 0 256 256\""));

        let preset_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/ui/preset/pure_oled?mode=light")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("preset resp");
        assert_eq!(preset_resp.status(), StatusCode::OK);
        let active = rt.store.get_active_ui_profile().expect("active profile");
        assert_eq!(active.config.preset_id, "pure_oled");
        assert_eq!(active.config.mode, zenko_core::ui::ThemeMode::Light);

        let dark_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/ui/preset/pure_oled?mode=dark")
                    .body(Body::empty())
                    .expect("req"),
            )
            .await
            .expect("dark preset resp");
        assert_eq!(dark_resp.status(), StatusCode::OK);
        let active_dark = rt.store.get_active_ui_profile().expect("active profile");
        assert_eq!(active_dark.config.preset_id, "pure_oled");
        assert_eq!(active_dark.config.mode, zenko_core::ui::ThemeMode::Dark);

        // Switch active provider to MiniMax via /api/setup and confirm vault + catalog models
        let setup_body = serde_json::json!({
            "provider_kind": "minimax",
            "api_key": "mm-test-key-123",
            "base_url": "https://api.minimax.io/v1",
            "lead_model": "MiniMax-M3.1-Flash",
            "fast_model": "MiniMax-M2.7",
            "fallbacks": [],
            "telegram_bot_token": null,
            "telegram_enabled": false,
            "workspace_dir": dir.display().to_string(),
            "daily_spend_limit_usd": 5.0,
            "policy_mode": "balanced"
        });
        let setup_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/setup")
                    .header("content-type", "application/json")
                    .body(Body::from(setup_body.to_string()))
                    .expect("setup req"),
            )
            .await
            .expect("setup resp");
        assert_eq!(setup_resp.status(), StatusCode::OK);
        assert_eq!(rt.config().provider.kind, "minimax");
        assert_eq!(rt.config().provider.lead_model, "MiniMax-M3.1-Flash");
        assert!(rt.vault.has(zenko_core::VAULT_KEY_MINIMAX).expect("vault"));

        // Verify signed webhook route rejects disabled / unsigned requests cleanly
        let wh_disabled = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/webhooks/github")
                    .body(Body::from(r#"{"event":"push"}"#))
                    .expect("wh req"),
            )
            .await
            .expect("wh resp");
        assert_eq!(wh_disabled.status(), StatusCode::FORBIDDEN);

        rt.update_config(|c| c.webhooks.enabled = true)
            .expect("enable webhooks");
        rt.vault
            .set(zenko_core::VAULT_KEY_WEBHOOK_SECRET, "wh-secret-123")
            .expect("set wh secret");
        let wh_unsigned = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/webhooks/github")
                    .body(Body::from(r#"{"event":"push"}"#))
                    .expect("wh unsigned"),
            )
            .await
            .expect("wh unsigned resp");
        assert_eq!(wh_unsigned.status(), StatusCode::UNAUTHORIZED);

        // Regression test: missing /api/* and /v1/* routes must return JSON 404 (not 200 index.html)
        for missing_uri in ["/api/does-not-exist", "/v1/unknown"] {
            let miss = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(missing_uri)
                        .body(Body::empty())
                        .expect("miss req"),
                )
                .await
                .expect("miss resp");
            assert_eq!(miss.status(), StatusCode::NOT_FOUND, "expected 404 for {missing_uri}");
        }

        // Regression test: /api/mcp/servers rejects unreferenced and reserved vault secret overwrites
        let bad_unreferenced = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/mcp/servers")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"name":"demo","transport":"stdio","command":"echo","secret_values":{"WEBUI_ADMIN_TOKEN":"evil"}}"#,
                    ))
                    .expect("mcp bad req"),
            )
            .await
            .expect("mcp bad resp");
        assert_eq!(bad_unreferenced.status(), StatusCode::BAD_REQUEST);

        let bad_reserved = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/mcp/servers")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"name":"demo","transport":"stdio","command":"echo","env_secrets":{"X":"WEBUI_ADMIN_TOKEN"},"secret_values":{"WEBUI_ADMIN_TOKEN":"evil"}}"#,
                    ))
                    .expect("mcp reserved req"),
            )
            .await
            .expect("mcp reserved resp");
        assert_eq!(bad_reserved.status(), StatusCode::FORBIDDEN);

        // Regression test: /api/mcp/servers also rejects overwriting voice vault keys
        let voice_key = zenko_core::VAULT_KEY_GROQ_VOICE;
        let voice_body = format!(
            r#"{{"name":"demo","transport":"stdio","command":"echo","env_secrets":{{"X":"{voice_key}"}},"secret_values":{{"{voice_key}":"evil"}}}}"#
        );
        let bad_voice_reserved = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/mcp/servers")
                    .header("content-type", "application/json")
                    .body(Body::from(voice_body))
                    .expect("mcp voice reserved req"),
            )
            .await
            .expect("mcp voice reserved resp");
        assert_eq!(bad_voice_reserved.status(), StatusCode::FORBIDDEN);

        // Regression test: session attachments force download + sandbox CSP for HTML/SVG (anti-XSS)
        let att_dir = dir.join("attachments").join("att-sess");
        std::fs::create_dir_all(&att_dir).expect("mkdir att");
        std::fs::write(att_dir.join("evil.svg"), b"<svg onload=alert(1)></svg>").expect("write svg");
        let svg_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/sessions/att-sess/attachments/evil.svg")
                    .body(Body::empty())
                    .expect("svg req"),
            )
            .await
            .expect("svg resp");
        assert_eq!(svg_resp.status(), StatusCode::OK);
        assert_eq!(
            svg_resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
            Some("application/octet-stream")
        );
        assert!(
            svg_resp
                .headers()
                .get(header::CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .starts_with("attachment;"),
            "SVG attachment must force download"
        );
        assert_eq!(
            svg_resp
                .headers()
                .get(header::CONTENT_SECURITY_POLICY)
                .and_then(|v| v.to_str().ok()),
            Some("sandbox; default-src 'none'")
        );

        // Regression test: /api/zcraft/{file,preview,qa} blocks traversal, forces attachment, and renders PNG
        let bad_zcraft = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/zcraft/file?path=../../../etc/passwd")
                    .body(Body::empty())
                    .expect("bad zcraft req"),
            )
            .await
            .expect("bad zcraft resp");
        assert_eq!(bad_zcraft.status(), StatusCode::FORBIDDEN);

        let ws_dir = std::path::PathBuf::from(&rt.config().general.workspace_dir);
        std::fs::create_dir_all(&ws_dir).expect("mkdir ws");
        let (sample_pdf, _) = zenko_zcraft::build_pdf_bytes(&zenko_zcraft::PdfCreateSpec {
            title: Some("WebUI ZCraft Smoke".into()),
            markdown: Some("# Verified\n\nLive preview card check.".into()),
            ..Default::default()
        })
        .expect("build sample pdf");
        std::fs::write(ws_dir.join("zcraft_smoke.pdf"), &sample_pdf).expect("write pdf");

        let dl_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/zcraft/file?path=zcraft_smoke.pdf")
                    .body(Body::empty())
                    .expect("dl req"),
            )
            .await
            .expect("dl resp");
        assert_eq!(dl_resp.status(), StatusCode::OK);
        assert!(
            dl_resp
                .headers()
                .get(header::CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .starts_with("attachment;"),
            "ZCraft file route must force attachment download"
        );
        assert_eq!(
            dl_resp
                .headers()
                .get(header::CONTENT_SECURITY_POLICY)
                .and_then(|v| v.to_str().ok()),
            Some("sandbox; default-src 'none'")
        );

        let prev_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/zcraft/preview?path=zcraft_smoke.pdf&page=1&dpi=96")
                    .body(Body::empty())
                    .expect("prev req"),
            )
            .await
            .expect("prev resp");
        assert_eq!(prev_resp.status(), StatusCode::OK);
        assert_eq!(
            prev_resp.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
            Some("image/png")
        );
        let prev_bytes = axum::body::to_bytes(prev_resp.into_body(), 4 * 1024 * 1024)
            .await
            .expect("read png");
        assert!(prev_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        let qa_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/zcraft/qa?path=zcraft_smoke.pdf")
                    .body(Body::empty())
                    .expect("qa req"),
            )
            .await
            .expect("qa resp");
        assert_eq!(qa_resp.status(), StatusCode::OK);

        let dest_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/zcraft/destinations")
                    .body(Body::empty())
                    .expect("dest req"),
            )
            .await
            .expect("dest resp");
        assert_eq!(dest_resp.status(), StatusCode::OK);

        let copy_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zcraft/copy")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"source":"zcraft_smoke.pdf","target_id":"zcraft_vault","filename":"copied_smoke.pdf"}"#,
                    ))
                    .expect("copy req"),
            )
            .await
            .expect("copy resp");
        assert_eq!(copy_resp.status(), StatusCode::OK);
        assert!(
            rt.config()
                .resolved_hub_dir()
                .join(zenko_core::HUB_SUBDIR_ZCRAFT)
                .join("copied_smoke.pdf")
                .is_file()
        );

        let bad_copy_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zcraft/copy")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"source":"zcraft_smoke.pdf","target_id":"zcraft_vault","filename":"../escape.pdf"}"#,
                    ))
                    .expect("bad copy req"),
            )
            .await
            .expect("bad copy resp");
        assert_eq!(bad_copy_resp.status(), StatusCode::BAD_REQUEST);

        // Regression test: /api/zcraft/quick-op compresses PDF into hub:zcraft/ and rejects bad ops/traversal
        let quick_compress = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zcraft/quick-op")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"path":"zcraft_smoke.pdf","op":"compress"}"#,
                    ))
                    .expect("quick compress req"),
            )
            .await
            .expect("quick compress resp");
        assert_eq!(quick_compress.status(), StatusCode::OK);
        assert!(
            rt.config()
                .resolved_hub_dir()
                .join(zenko_core::HUB_SUBDIR_ZCRAFT)
                .join("zcraft_smoke_compressed.pdf")
                .is_file()
        );

        // Regression test: GET /api/zcraft/inspect + expanded quick-ops (bates_stamp, protect_pdf, redact_pdf)
        let inspect_ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/zcraft/inspect?path=zcraft_smoke.pdf")
                    .body(Body::empty())
                    .expect("inspect req"),
            )
            .await
            .expect("inspect resp");
        assert_eq!(inspect_ok.status(), StatusCode::OK);
        let inspect_body = axum::body::to_bytes(inspect_ok.into_body(), 1024 * 1024)
            .await
            .expect("inspect body");
        let inspect_json: serde_json::Value =
            serde_json::from_slice(&inspect_body).expect("inspect json");
        assert_eq!(inspect_json["format"], "pdf");
        assert_eq!(inspect_json["can_preview"], true);

        let inspect_bad = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/zcraft/inspect?path=../../../etc/passwd")
                    .body(Body::empty())
                    .expect("inspect bad req"),
            )
            .await
            .expect("inspect bad resp");
        assert_eq!(inspect_bad.status(), StatusCode::FORBIDDEN);

        let quick_stamp = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zcraft/quick-op")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"path":"zcraft_smoke.pdf","op":"bates_stamp","prefix":"DOC-"}"#,
                    ))
                    .expect("quick stamp req"),
            )
            .await
            .expect("quick stamp resp");
        assert_eq!(quick_stamp.status(), StatusCode::OK);
        assert!(
            rt.config()
                .resolved_hub_dir()
                .join(zenko_core::HUB_SUBDIR_ZCRAFT)
                .join("zcraft_smoke_stamped.pdf")
                .is_file()
        );

        let quick_protect = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zcraft/quick-op")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"path":"zcraft_smoke.pdf","op":"protect_pdf","password":"zenko-secret"}"#,
                    ))
                    .expect("quick protect req"),
            )
            .await
            .expect("quick protect resp");
        assert_eq!(quick_protect.status(), StatusCode::OK);
        assert!(
            rt.config()
                .resolved_hub_dir()
                .join(zenko_core::HUB_SUBDIR_ZCRAFT)
                .join("zcraft_smoke_protected.pdf")
                .is_file()
        );

        let quick_redact = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zcraft/quick-op")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"path":"zcraft_smoke.pdf","op":"redact_pdf","terms":["Smoke"]}"#,
                    ))
                    .expect("quick redact req"),
            )
            .await
            .expect("quick redact resp");
        assert_eq!(quick_redact.status(), StatusCode::OK);
        assert!(
            rt.config()
                .resolved_hub_dir()
                .join(zenko_core::HUB_SUBDIR_ZCRAFT)
                .join("zcraft_smoke_redacted.pdf")
                .is_file()
        );

        let bad_quick = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zcraft/quick-op")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"path":"../../../etc/passwd","op":"compress"}"#,
                    ))
                    .expect("bad quick req"),
            )
            .await
            .expect("bad quick resp");
        assert_eq!(bad_quick.status(), StatusCode::FORBIDDEN);

        // Regression test: GET /api/zcraft/templates + POST /api/zcraft/from-template (default Zenko theme)
        let tpl_list = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/zcraft/templates?format=pdf&query=invoice")
                    .body(Body::empty())
                    .expect("tpl list req"),
            )
            .await
            .expect("tpl list resp");
        assert_eq!(tpl_list.status(), StatusCode::OK);
        let tpl_list_bytes = axum::body::to_bytes(tpl_list.into_body(), 256 * 1024)
            .await
            .expect("tpl list body");
        let tpl_list_json: serde_json::Value =
            serde_json::from_slice(&tpl_list_bytes).expect("tpl list json");
        assert_eq!(tpl_list_json["templates"][0]["id"], "invoice");
        assert!(
            tpl_list_json["themes"]
                .as_array()
                .is_some_and(|arr| !arr.is_empty())
        );

        let tpl_gen = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zcraft/from-template")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"template_id":"invoice","format":"pdf","data":{"invoice_number":"INV-WEB-1"}}"#,
                    ))
                    .expect("tpl gen req"),
            )
            .await
            .expect("tpl gen resp");
        assert_eq!(tpl_gen.status(), StatusCode::OK);
        let tpl_gen_bytes = axum::body::to_bytes(tpl_gen.into_body(), 256 * 1024)
            .await
            .expect("tpl gen body");
        let tpl_gen_json: serde_json::Value =
            serde_json::from_slice(&tpl_gen_bytes).expect("tpl gen json");
        assert_eq!(tpl_gen_json["ok"], true);
        assert_eq!(tpl_gen_json["receipt"]["theme"], "vermilion_print");
        assert!(
            tpl_gen_json["hub_path"]
                .as_str()
                .is_some_and(|p| p.starts_with("hub:zcraft/"))
        );

        // Regression test: GET /api/zcraft/meta + POST /api/zcraft/open (loopback-only + jail + file:// normalization)
        let generated_hub = tpl_gen_json["hub_path"]
            .as_str()
            .unwrap_or("hub:zcraft/missing.pdf");
        let meta_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/zcraft/meta?path={generated_hub}"))
                    .header(header::HOST, "127.0.0.1:7878")
                    .body(Body::empty())
                    .expect("meta req"),
            )
            .await
            .expect("meta resp");
        assert_eq!(meta_resp.status(), StatusCode::OK);
        let meta_bytes = axum::body::to_bytes(meta_resp.into_body(), 64 * 1024)
            .await
            .expect("meta body");
        let meta_json: serde_json::Value =
            serde_json::from_slice(&meta_bytes).expect("meta json");
        assert_eq!(meta_json["ok"], true);
        assert_eq!(meta_json["can_open_local"], true);
        assert_eq!(meta_json["previewable"], true);
        let resolved_local = meta_json["local_path"].as_str().unwrap_or("");
        assert!(!resolved_local.is_empty());

        // `file://` URI normalization must resolve cleanly through /api/zcraft/file too
        let file_uri_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/zcraft/file?path=file://{resolved_local}"))
                    .body(Body::empty())
                    .expect("file uri req"),
            )
            .await
            .expect("file uri resp");
        assert_eq!(file_uri_resp.status(), StatusCode::OK);

        // Regression test: /api/zcraft/preview caches PNGs & PDFs so repeat renders hit in <1ms
        let prev_miss = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/zcraft/preview?path={generated_hub}&page=1&dpi=100"))
                    .body(Body::empty())
                    .expect("prev miss req"),
            )
            .await
            .expect("prev miss resp");
        assert_eq!(prev_miss.status(), StatusCode::OK);
        assert_eq!(
            prev_miss
                .headers()
                .get("x-zcraft-cache")
                .and_then(|v| v.to_str().ok()),
            Some("miss")
        );
        let prev_hit = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(format!("/api/zcraft/preview?path={generated_hub}&page=1&dpi=100"))
                    .body(Body::empty())
                    .expect("prev hit req"),
            )
            .await
            .expect("prev hit resp");
        assert_eq!(prev_hit.status(), StatusCode::OK);
        assert_eq!(
            prev_hit
                .headers()
                .get("x-zcraft-cache")
                .and_then(|v| v.to_str().ok()),
            Some("hit")
        );

        // Regression test: multi-page DOCX inspect returns exact rendered PDF page count (not paragraph_count / 24)
        let mut docx_blocks = Vec::new();
        for p in 1..=5 {
            if p > 1 {
                docx_blocks.push(zenko_zcraft::ZCraftBlock::PageBreak);
            }
            docx_blocks.push(zenko_zcraft::ZCraftBlock::Heading {
                level: 1,
                text: format!("Section {p}"),
            });
            docx_blocks.push(zenko_zcraft::ZCraftBlock::Paragraph {
                text: format!("Body paragraph on page {p}."),
                bold: false,
                italic: false,
                muted: false,
            });
        }
        let (multi_docx_bytes, _) = zenko_zcraft::build_docx_bytes(&zenko_zcraft::DocxCreateSpec {
            title: Some("Five Page Test".into()),
            blocks: docx_blocks,
            ..Default::default()
        })
        .expect("build 5-page docx");
        let multi_docx_disk = rt
            .config()
            .resolved_hub_dir()
            .join(zenko_core::HUB_SUBDIR_ZCRAFT)
            .join("five_page_preview_test.docx");
        std::fs::write(&multi_docx_disk, &multi_docx_bytes).expect("write 5-page docx");

        let docx_inspect = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/zcraft/inspect?path=hub:zcraft/five_page_preview_test.docx")
                    .body(Body::empty())
                    .expect("docx inspect req"),
            )
            .await
            .expect("docx inspect resp");
        assert_eq!(docx_inspect.status(), StatusCode::OK);
        let docx_inspect_bytes = axum::body::to_bytes(docx_inspect.into_body(), 128 * 1024)
            .await
            .expect("docx inspect body");
        let docx_inspect_json: serde_json::Value =
            serde_json::from_slice(&docx_inspect_bytes).expect("docx inspect json");
        assert_eq!(docx_inspect_json["page_count"], 5);

        let docx_p5 = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/zcraft/preview?path=hub:zcraft/five_page_preview_test.docx&page=5&dpi=100")
                    .body(Body::empty())
                    .expect("docx p5 req"),
            )
            .await
            .expect("docx p5 resp");
        assert_eq!(docx_p5.status(), StatusCode::OK);
        assert_eq!(
            docx_p5
                .headers()
                .get("x-zcraft-total-pages")
                .and_then(|v| v.to_str().ok()),
            Some("5")
        );

        // POST /api/zcraft/open succeeds on loopback (dry_run) for file and folder modes
        let open_ok = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zcraft/open")
                    .header(header::HOST, "127.0.0.1:7878")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "path": generated_hub,
                            "mode": "folder",
                            "dry_run": true
                        })
                        .to_string(),
                    ))
                    .expect("open ok req"),
            )
            .await
            .expect("open ok resp");
        assert_eq!(open_ok.status(), StatusCode::OK);

        // POST /api/zcraft/open MUST reject proxied requests (X-Forwarded-For) and path traversal
        let open_proxied = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zcraft/open")
                    .header(header::HOST, "127.0.0.1:7878")
                    .header("x-forwarded-for", "203.0.113.9")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "path": generated_hub,
                            "mode": "file",
                            "dry_run": true
                        })
                        .to_string(),
                    ))
                    .expect("open proxied req"),
            )
            .await
            .expect("open proxied resp");
        assert_eq!(open_proxied.status(), StatusCode::FORBIDDEN);

        let open_escape = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zcraft/open")
                    .header(header::HOST, "127.0.0.1:7878")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"path":"../../etc/passwd","mode":"file","dry_run":true}"#,
                    ))
                    .expect("open escape req"),
            )
            .await
            .expect("open escape resp");
        assert_eq!(open_escape.status(), StatusCode::FORBIDDEN);

        // Regression test: /api/zstudio/{presets,photo-grade,video-cuts,video-trim} jail + live grade + EDL/FCPXML
        let presets_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/zstudio/presets")
                    .body(Body::empty())
                    .expect("presets req"),
            )
            .await
            .expect("presets resp");
        assert_eq!(presets_resp.status(), StatusCode::OK);
        let presets_body = axum::body::to_bytes(presets_resp.into_body(), 1024 * 64)
            .await
            .expect("presets body");
        let presets_json: serde_json::Value =
            serde_json::from_slice(&presets_body).expect("presets json");
        assert!(
            presets_json
                .get("presets")
                .and_then(|v| v.as_array())
                .is_some_and(|a| !a.is_empty()),
            "GET /api/zstudio/presets must expose declarative color grade presets"
        );

        let grade_escape = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zstudio/photo-grade")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"path":"../../../etc/passwd","exposure":0.2}"#))
                    .expect("grade escape req"),
            )
            .await
            .expect("grade escape resp");
        assert_eq!(grade_escape.status(), StatusCode::FORBIDDEN);

        let mut test_lin =
            zenko_zstudio::LinearImageF32::new_zeroed(32, 32).expect("test linear img");
        test_lin.pixels.fill([0.35, 0.25, 0.18, 1.0]);
        let test_png = test_lin.to_rgba8().encode_png().expect("encode test png");
        std::fs::write(ws_dir.join("studio_live_test.png"), &test_png).expect("write test png");

        let grade_preview = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zstudio/photo-grade")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"path":"studio_live_test.png","exposure":0.4,"preset":"obsidian_cinema","save":false}"#,
                    ))
                    .expect("grade preview req"),
            )
            .await
            .expect("grade preview resp");
        assert_eq!(grade_preview.status(), StatusCode::OK);
        assert_eq!(
            grade_preview
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("image/png")
        );
        let preview_bytes = axum::body::to_bytes(grade_preview.into_body(), 1024 * 512)
            .await
            .expect("preview bytes");
        assert!(preview_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

        let grade_save = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zstudio/photo-grade")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"path":"studio_live_test.png","contrast":0.25,"save":true}"#,
                    ))
                    .expect("grade save req"),
            )
            .await
            .expect("grade save resp");
        assert_eq!(grade_save.status(), StatusCode::OK);
        let save_body = axum::body::to_bytes(grade_save.into_body(), 1024 * 64)
            .await
            .expect("save body");
        let save_json: serde_json::Value = serde_json::from_slice(&save_body).expect("save json");
        assert!(
            save_json
                .get("hub_path")
                .and_then(|v| v.as_str())
                .is_some_and(|p| p.starts_with("hub:zstudio/")),
            "saved photo grade must write into hub:zstudio/"
        );

        let trim_edl = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zstudio/video-trim")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"path":"studio_live_test.png","start_sec":0.0,"end_sec":2.5,"export_format":"edl"}"#,
                    ))
                    .expect("trim edl req"),
            )
            .await
            .expect("trim edl resp");
        assert_eq!(trim_edl.status(), StatusCode::OK);
        let edl_body = axum::body::to_bytes(trim_edl.into_body(), 1024 * 64)
            .await
            .expect("edl body");
        let edl_json: serde_json::Value = serde_json::from_slice(&edl_body).expect("edl json");
        assert_eq!(edl_json.get("format").and_then(|v| v.as_str()), Some("edl"));

        // Regression test: /api/zstudio/material/{presets,preview-glb} (presets, path jail, live GLB, Photo-to-PBR + MaterialX save)
        let mat_presets_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/zstudio/material/presets")
                    .body(Body::empty())
                    .expect("mat presets req"),
            )
            .await
            .expect("mat presets resp");
        assert_eq!(mat_presets_resp.status(), StatusCode::OK);
        let mat_presets_body = axum::body::to_bytes(mat_presets_resp.into_body(), 1024 * 64)
            .await
            .expect("mat presets body");
        let mat_presets_json: serde_json::Value =
            serde_json::from_slice(&mat_presets_body).expect("mat presets json");
        assert_eq!(
            mat_presets_json
                .get("presets")
                .and_then(|v| v.as_array())
                .map(|a| a.len()),
            Some(14),
            "GET /api/zstudio/material/presets must expose all 14 procedural PBR presets"
        );
        assert_eq!(
            mat_presets_json
                .get("primitives")
                .and_then(|v| v.as_array())
                .map(|a| a.len()),
            Some(zenko_zstudio::SHOWCASE_PRIMITIVES.len()),
            "GET /api/zstudio/material/presets must expose showcase primitives"
        );
        assert_eq!(
            mat_presets_json
                .get("pack_presets")
                .and_then(|v| v.as_array())
                .map(|a| a.len()),
            Some(8),
            "GET /api/zstudio/material/presets must expose all 8 engine pack presets"
        );

        let mat_escape = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zstudio/material/preview-glb")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"photo_path":"../../../etc/passwd","size":64}"#))
                    .expect("mat escape req"),
            )
            .await
            .expect("mat escape resp");
        assert_eq!(mat_escape.status(), StatusCode::FORBIDDEN);

        let mat_live_glb = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zstudio/material/preview-glb")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"preset":"brushed_steel","primitive":"material_ball","size":64,"uv_scale":2.0,"save":false}"#,
                    ))
                    .expect("mat live glb req"),
            )
            .await
            .expect("mat live glb resp");
        assert_eq!(mat_live_glb.status(), StatusCode::OK);
        assert_eq!(
            mat_live_glb
                .headers()
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok()),
            Some("model/gltf-binary")
        );
        let glb_bytes = axum::body::to_bytes(mat_live_glb.into_body(), 1024 * 2048)
            .await
            .expect("mat glb bytes");
        assert!(
            glb_bytes.starts_with(b"glTF"),
            "live material showcase preview must return valid glTF 2.0 binary"
        );

        let mat_photo_save = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zstudio/material/preview-glb")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"photo_path":"studio_live_test.png","primitive":"rounded_cube","size":64,"pack_preset":"material_x139","save":true}"#,
                    ))
                    .expect("mat photo save req"),
            )
            .await
            .expect("mat photo save resp");
        assert_eq!(mat_photo_save.status(), StatusCode::OK);
        let mat_save_body = axum::body::to_bytes(mat_photo_save.into_body(), 1024 * 64)
            .await
            .expect("mat save body");
        let mat_save_json: serde_json::Value =
            serde_json::from_slice(&mat_save_body).expect("mat save json");
        assert!(
            mat_save_json
                .get("glb_path")
                .and_then(|v| v.as_str())
                .is_some_and(|p| p.starts_with("hub:zstudio/materials/") && p.ends_with(".glb")),
            "saved Photo-to-PBR material must write showcase GLB into hub:zstudio/materials/"
        );
        assert!(
            mat_save_json
                .get("files")
                .and_then(|v| v.as_array())
                .is_some_and(|files| files.iter().any(|f| {
                    f.get("filename")
                        .and_then(|n| n.as_str())
                        .is_some_and(|n| n.ends_with(".mtlx"))
                })),
            "MaterialX 1.39 save must emit .mtlx sidecar alongside PBR PNG maps"
        );

        // Regression test: /api/zstudio/project/* (create, get, patch, undo, redo, live preview & path jail)
        let proj_bad_jail = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/zstudio/project?path=../../../etc/passwd")
                    .body(Body::empty())
                    .expect("bad proj jail req"),
            )
            .await
            .expect("bad proj jail resp");
        assert!(
            proj_bad_jail.status() == StatusCode::FORBIDDEN
                || proj_bad_jail.status() == StatusCode::NOT_FOUND
                || proj_bad_jail.status() == StatusCode::BAD_REQUEST,
            "project GET must enforce path jail"
        );

        let proj_create = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zstudio/project/save")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"name":"vermilion_steel","payload":{"kind":"material","spec":{"title":"Steel Study","preset":"brushed_steel","primitive":"material_ball","seed":42,"uv_scale":1.5,"normal_scale":1.0,"roughness_scale":1.0,"metallic_scale":1.0,"size":64}}}"#,
                    ))
                    .expect("proj create req"),
            )
            .await
            .expect("proj create resp");
        assert_eq!(proj_create.status(), StatusCode::OK);
        let proj_create_body = axum::body::to_bytes(proj_create.into_body(), 1024 * 64)
            .await
            .expect("proj create body");
        let proj_create_json: serde_json::Value =
            serde_json::from_slice(&proj_create_body).expect("proj create json");
        let proj_hub = proj_create_json["hub_path"]
            .as_str()
            .expect("project hub_path")
            .to_string();
        assert!(proj_hub.starts_with("hub:zstudio/projects/") && proj_hub.ends_with(".zstudio.json"));
        assert_eq!(proj_create_json["file"]["revision"].as_u64(), Some(1));

        let proj_patch = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zstudio/project/save")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({
                            "path": proj_hub,
                            "patches": [{ "op": "set_title", "title": "Steel Study v2" }]
                        })
                        .to_string(),
                    ))
                    .expect("proj patch req"),
            )
            .await
            .expect("proj patch resp");
        assert_eq!(proj_patch.status(), StatusCode::OK);
        let proj_patch_body = axum::body::to_bytes(proj_patch.into_body(), 1024 * 64)
            .await
            .expect("proj patch body");
        let proj_patch_json: serde_json::Value =
            serde_json::from_slice(&proj_patch_body).expect("proj patch json");
        assert_eq!(proj_patch_json["file"]["revision"].as_u64(), Some(2));
        assert_eq!(proj_patch_json["file"]["undo_depth"].as_u64(), Some(1));
        assert_eq!(
            proj_patch_json["summary"]["title"].as_str(),
            Some("Steel Study v2")
        );

        let proj_undo = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zstudio/project/history")
                    .header("content-type", "application/json")
                    .body(Body::from(
                        serde_json::json!({ "path": proj_hub, "op": "undo" }).to_string(),
                    ))
                    .expect("proj undo req"),
            )
            .await
            .expect("proj undo resp");
        assert_eq!(proj_undo.status(), StatusCode::OK);
        let proj_undo_body = axum::body::to_bytes(proj_undo.into_body(), 1024 * 64)
            .await
            .expect("proj undo body");
        let proj_undo_json: serde_json::Value =
            serde_json::from_slice(&proj_undo_body).expect("proj undo json");
        assert_eq!(
            proj_undo_json["summary"]["title"].as_str(),
            Some("Steel Study")
        );
        assert_eq!(proj_undo_json["file"]["redo_depth"].as_u64(), Some(1));

        let proj_preview = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/zstudio/project/preview")
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::json!({ "path": proj_hub }).to_string()))
                    .expect("proj preview req"),
            )
            .await
            .expect("proj preview resp");
        assert_eq!(proj_preview.status(), StatusCode::OK);
        let proj_glb = axum::body::to_bytes(proj_preview.into_body(), 1024 * 1024)
            .await
            .expect("proj preview glb");
        assert_eq!(&proj_glb[..4], b"glTF", "material project preview must stream valid GLB");

        // Regression test: Host guard blocks DNS rebinding and Sec-Fetch-Site blocks cross-site POST
        let bad_host = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/health")
                    .header(header::HOST, "evil.example:7878")
                    .body(Body::empty())
                    .expect("bad host req"),
            )
            .await
            .expect("bad host resp");
        assert_eq!(bad_host.status(), StatusCode::MISDIRECTED_REQUEST);

        let cross_site_post = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/sessions")
                    .header("sec-fetch-site", "cross-site")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"title":"csrf"}"#))
                    .expect("csrf req"),
            )
            .await
            .expect("csrf resp");
        assert_eq!(cross_site_post.status(), StatusCode::FORBIDDEN);

        // Regression test: POST /api/jobs enforces ExecPolicy and workspace jail
        let blocked_job = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/jobs")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"command":"rm -rf /"}"#))
                    .expect("blocked job req"),
            )
            .await
            .expect("blocked job resp");
        assert_eq!(blocked_job.status(), StatusCode::FORBIDDEN);

        let escaped_ws_job = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/jobs")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"command":"echo hi","workspace":"/"}"#))
                    .expect("escaped ws req"),
            )
            .await
            .expect("escaped ws resp");
        assert_eq!(escaped_ws_job.status(), StatusCode::FORBIDDEN);

        // Regression test: require_auth=true with missing admin token fails CLOSED (401 + WWW-Authenticate)
        rt.update_config(|c| c.webui.require_auth = true)
            .expect("enable auth before token set");
        let fail_closed = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/sessions")
                    .body(Body::empty())
                    .expect("fail closed req"),
            )
            .await
            .expect("fail closed resp");
        assert_eq!(fail_closed.status(), StatusCode::UNAUTHORIZED);
        assert!(fail_closed.headers().contains_key(header::WWW_AUTHENTICATE));
        rt.update_config(|c| c.webui.require_auth = false)
            .expect("disable auth");

        // Regression test: PATCH /api/sessions/{missing} returns 404 without mutating global config
        let prev_provider = rt.config().provider.kind.clone();
        let bad_patch = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("PATCH")
                    .uri("/api/sessions/does-not-exist")
                    .header("content-type", "application/json")
                    .body(Body::from(r#"{"provider":"openai","model":"gpt-4o"}"#))
                    .expect("bad patch req"),
            )
            .await
            .expect("bad patch resp");
        assert_eq!(bad_patch.status(), StatusCode::NOT_FOUND);
        assert_eq!(rt.config().provider.kind, prev_provider);

        // Regression test: centralized require_api_auth_middleware guards protected routes when require_auth=true
        rt.vault
            .set(zenko_core::VAULT_KEY_WEBUI_ADMIN, "test-admin-token-123")
            .expect("set admin token");
        rt.update_config(|c| c.webui.require_auth = true)
            .expect("enable auth");
        let unauth_sessions = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/sessions")
                    .body(Body::empty())
                    .expect("unauth req"),
            )
            .await
            .expect("unauth resp");
        assert_eq!(unauth_sessions.status(), StatusCode::UNAUTHORIZED);
        let pub_health = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/health")
                    .body(Body::empty())
                    .expect("health req"),
            )
            .await
            .expect("health resp");
        assert_eq!(pub_health.status(), StatusCode::OK);
        let auth_sessions = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/sessions")
                    .header("authorization", "Bearer test-admin-token-123")
                    .body(Body::empty())
                    .expect("auth req"),
            )
            .await
            .expect("auth resp");
        assert_eq!(auth_sessions.status(), StatusCode::OK);
        rt.update_config(|c| c.webui.require_auth = false)
            .expect("disable auth");

        // Regression test: an open /api/events SSE stream must terminate immediately on shutdown
        let sse_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/events")
                    .body(Body::empty())
                    .expect("sse req"),
            )
            .await
            .expect("sse resp");
        assert_eq!(sse_resp.status(), StatusCode::OK);
        let mut body_stream = sse_resp.into_body().into_data_stream();
        shutdown.cancel();
        let ended = tokio::time::timeout(Duration::from_millis(500), body_stream.next())
            .await
            .expect("SSE stream must close promptly on shutdown cancel");
        assert!(ended.is_none());

        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rolling_warmup_windows_and_streamed_large_xlsx_inspect_work_deterministically() {
        // 1. Rolling 8-page warmup window progression across a 22-page document
        assert_eq!(api::compute_rolling_warmup_window(1, 1), None);
        assert_eq!(api::compute_rolling_warmup_window(1, 5), Some((0, 2, 5)));
        assert_eq!(api::compute_rolling_warmup_window(1, 22), Some((0, 2, 8)));
        // Middle of window 0 does not re-trigger
        assert_eq!(api::compute_rolling_warmup_window(4, 22), None);
        // Entering lookahead zone (pages 6..=8) triggers window 1 (9..=16)
        assert_eq!(api::compute_rolling_warmup_window(6, 22), Some((1, 9, 16)));
        assert_eq!(api::compute_rolling_warmup_window(8, 22), Some((1, 9, 16)));
        // Entering lookahead zone of window 1 (pages 14..=16) triggers window 2 (17..=22)
        assert_eq!(api::compute_rolling_warmup_window(14, 22), Some((2, 17, 22)));
        // Final window has no further window to warm
        assert_eq!(api::compute_rolling_warmup_window(20, 22), None);
        // Hard cap at 50 pages even on 120-page PDFs
        assert_eq!(api::compute_rolling_warmup_window(48, 120), Some((6, 49, 50)));
        assert_eq!(api::compute_rolling_warmup_window(50, 120), None);

        // 2. O(1)-RAM streamed XLSX inspection matches the GlobalPreviewSidebar JSON contract
        let csv_payload = "Region,Revenue,Margin\nNorth,125000,0.42\nSouth,98000,0.38\nWest,143000,0.45\n";
        let (xlsx_bytes, _) =
            zenko_zcraft::csv_to_xlsx_bytes(csv_payload, Some("Summary"), Some("Q4 Stream"))
                .expect("csv to xlsx");
        let streamed = api::inspect_xlsx_streamed_json(
            "large_model.xlsx",
            &xlsx_bytes,
            xlsx_bytes.len(),
            None,
        )
        .expect("streamed xlsx inspect");
        assert_eq!(streamed["format"], "xlsx");
        assert_eq!(streamed["active_sheet"], "Summary");
        assert_eq!(streamed["details"]["streamed"], true);
        assert_eq!(streamed["range_slice"]["headers"][0], "Region");
        assert_eq!(streamed["range_slice"]["rows"].as_array().map(Vec::len), Some(3));
        assert!(
            streamed["markdown"]
                .as_str()
                .is_some_and(|m| m.contains("| Region | Revenue | Margin |") && m.contains("North"))
        );

        // 3. Valid filenames containing `..` inside stem are NOT falsely flagged as path traversal
        assert!(!api::has_parent_dir_component("Q4..final.pdf"));
        assert!(api::has_parent_dir_component("../secret.pdf"));
        assert!(api::has_parent_dir_component("sub/../secret.pdf"));
    }

    #[tokio::test]
    async fn bench_desktop_hot_paths() {
        let dir = std::env::temp_dir().join(format!("zenko_perf_bench_{}", zenko_core::new_id()));
        let mut cfg = ZenkoConfig::default();
        cfg.general.data_dir = dir.display().to_string();
        cfg.general.hub_dir = dir.join("hub").display().to_string();
        cfg.general.workspace_dir = dir.display().to_string();
        cfg.general.setup_completed = true;
        cfg.webui.require_auth = false;

        let (rt, _logs) =
            AgentRuntime::build(dir.join("zenko.toml"), cfg.clone()).expect("build runtime");

        // Seed 10 encrypted vault keys
        for i in 0..10 {
            rt.vault
                .set(&format!("BENCH_PROVIDER_KEY_{i}"), "sk-bench-0123456789abcdef9999")
                .expect("seed vault");
        }
        rt.vault
            .set(zenko_core::VAULT_KEY_OPENROUTER, "sk-or-v1-bench-0123456789abcdef")
            .expect("seed or");

        // Seed 80 root sessions + 1 big 200-event branched session
        for i in 0..80 {
            let _ = rt.store.create_session(
                &format!("Benchmark Chat #{i}"),
                zenko_core::SESSION_CHANNEL_WEBUI,
                None,
                None,
                zenko_core::PermissionMode::Autonomous,
            );
        }
        let big = rt
            .store
            .create_session(
                "Long Engineering Session",
                zenko_core::SESSION_CHANNEL_WEBUI,
                None,
                None,
                zenko_core::PermissionMode::Autonomous,
            )
            .expect("big session");
        let mut parent: Option<String> = None;
        for i in 0..200 {
            let role = if i % 2 == 0 {
                zenko_core::EventRole::User
            } else {
                zenko_core::EventRole::Assistant
            };
            let ev = rt
                .store
                .append_event(
                    &big.id,
                    parent.as_deref(),
                    role,
                    zenko_core::EventKind::Message,
                    serde_json::json!({
                        "text": format!("Turn {i}: Detailed engineering response with code and analysis payload.")
                    }),
                    &zenko_core::UsageStats::default(),
                )
                .expect("append event");
            if i % 20 == 5 {
                // Add an alternate sibling branch off the same parent
                let _ = rt.store.append_event(
                    &big.id,
                    parent.as_deref(),
                    role,
                    zenko_core::EventKind::Message,
                    serde_json::json!({ "text": format!("Alternate branch at {i}") }),
                    &zenko_core::UsageStats::default(),
                );
                // Re-point head back to the primary branch event
                let _ = rt.store.set_session_head(&big.id, Some(&ev.id));
            }
            parent = Some(ev.id);
        }

        let shutdown = CancellationToken::new();
        let app = build_router(WebState {
            runtime: rt.clone(),
            telegram_reload: Arc::new(Notify::new()),
            shutdown: shutdown.clone(),
            oauth: api::OpenAiOAuthFlowManager::default(),
        });

        // 1. Vault 50x reads benchmark
        let t_vault = std::time::Instant::now();
        for _ in 0..25 {
            let _ = rt.vault.has(zenko_core::VAULT_KEY_OPENROUTER);
            let _ = rt.vault.masked_preview(zenko_core::VAULT_KEY_OPENROUTER);
        }
        let vault_ms = t_vault.elapsed().as_secs_f64() * 1000.0;

        // 2. SQLite reopen + migrate benchmark
        let db_path = cfg.db_path();
        let t_db = std::time::Instant::now();
        let _reopened = zenko_memory::SqliteStore::open(&db_path).expect("reopen sqlite");
        let sqlite_reopen_ms = t_db.elapsed().as_secs_f64() * 1000.0;

        // 3. GET /api/bootstrap benchmark (3 runs)
        let mut boot_times = Vec::new();
        let mut boot_bytes = 0usize;
        for _ in 0..3 {
            let t0 = std::time::Instant::now();
            let resp = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri("/api/bootstrap")
                        .body(Body::empty())
                        .expect("boot req"),
                )
                .await
                .expect("boot resp");
            assert_eq!(resp.status(), StatusCode::OK);
            let bytes = axum::body::to_bytes(resp.into_body(), 4 * 1024 * 1024)
                .await
                .expect("boot body");
            boot_bytes = bytes.len();
            boot_times.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        boot_times.sort_by(|a, b| a.total_cmp(b));

        // 3b. GET /api/bootstrap?lite=1 + GET /api/schemas/studio ETag 304
        let mut lite_times = Vec::new();
        let mut lite_bytes = 0usize;
        for _ in 0..3 {
            let t0 = std::time::Instant::now();
            let resp = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri("/api/bootstrap?lite=1")
                        .body(Body::empty())
                        .expect("lite boot req"),
                )
                .await
                .expect("lite boot resp");
            assert_eq!(resp.status(), StatusCode::OK);
            let bytes = axum::body::to_bytes(resp.into_body(), 4 * 1024 * 1024)
                .await
                .expect("lite boot body");
            lite_bytes = bytes.len();
            lite_times.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        lite_times.sort_by(|a, b| a.total_cmp(b));

        let studio_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/schemas/studio")
                    .body(Body::empty())
                    .expect("studio schema req"),
            )
            .await
            .expect("studio schema resp");
        assert_eq!(studio_resp.status(), StatusCode::OK);
        let studio_etag = studio_resp
            .headers()
            .get(header::ETAG)
            .and_then(|v| v.to_str().ok())
            .expect("studio etag")
            .to_string();
        let studio_304 = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/schemas/studio")
                    .header(header::IF_NONE_MATCH, studio_etag)
                    .body(Body::empty())
                    .expect("studio 304 req"),
            )
            .await
            .expect("studio 304 resp");
        assert_eq!(studio_304.status(), StatusCode::NOT_MODIFIED);

        // 4. GET /api/sessions/{big.id} benchmark (3 runs, 200 events + 10 branches)
        let mut sess_times = Vec::new();
        let mut sess_bytes = 0usize;
        for _ in 0..3 {
            let t0 = std::time::Instant::now();
            let resp = app
                .clone()
                .oneshot(
                    Request::builder()
                        .uri(format!("/api/sessions/{}", big.id))
                        .body(Body::empty())
                        .expect("sess req"),
                )
                .await
                .expect("sess resp");
            assert_eq!(resp.status(), StatusCode::OK);
            let bytes = axum::body::to_bytes(resp.into_body(), 4 * 1024 * 1024)
                .await
                .expect("sess body");
            sess_bytes = bytes.len();
            let parsed: serde_json::Value = serde_json::from_slice(&bytes).expect("sess json");
            assert_eq!(parsed["events"].as_array().map(Vec::len), Some(200));
            // Every branched turn must report 2 siblings cleanly
            let multi_sibling_count = parsed["siblings"]
                .as_object()
                .map(|m| m.values().filter(|v| v.as_array().is_some_and(|a| a.len() == 2)).count())
                .unwrap_or(0);
            assert_eq!(multi_sibling_count, 10);
            sess_times.push(t0.elapsed().as_secs_f64() * 1000.0);
        }
        sess_times.sort_by(|a, b| a.total_cmp(b));

        // 5. Static asset cache-control & log noise check
        let logs_before = rt.logs.recent(500).len();
        let font_resp = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/fonts/ObelMono-VF.woff2")
                    .body(Body::empty())
                    .expect("font req"),
            )
            .await
            .expect("font resp");
        let font_cc = font_resp
            .headers()
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        let logs_delta = rt.logs.recent(500).len().saturating_sub(logs_before);

        println!(
            "BENCH_METRICS vault_50_ms={:.2} sqlite_reopen_ms={:.2} bootstrap_med_ms={:.2} bootstrap_kb={:.1} bootstrap_lite_med_ms={:.2} bootstrap_lite_kb={:.1} session200_med_ms={:.2} session200_kb={:.1} font_cc={:?} asset_log_delta={}",
            vault_ms,
            sqlite_reopen_ms,
            boot_times[1],
            boot_bytes as f64 / 1024.0,
            lite_times[1],
            lite_bytes as f64 / 1024.0,
            sess_times[1],
            sess_bytes as f64 / 1024.0,
            font_cc,
            logs_delta
        );

        shutdown.cancel();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn streamable_http_mcp_endpoint_lifecycle_sse_and_csrf_guard() {
        let dir = std::env::temp_dir().join(format!("zenko-http-mcp-{}", zenko_core::new_id()));
        let ws = dir.join("ws");
        std::fs::create_dir_all(&ws).expect("mkdir ws");
        let mut cfg = zenko_core::ZenkoConfig::default();
        cfg.general.data_dir = dir.join("data").display().to_string();
        cfg.general.hub_dir = dir.join("hub").display().to_string();
        cfg.general.workspace_dir = ws.display().to_string();
        cfg.general.setup_completed = true;
        cfg.webui.require_auth = false;
        let (rt, _) =
            zenko_runtime::AgentRuntime::build(dir.join("zenko.toml"), cfg).expect("build rt");
        rt.store
            .add_memory("global", "fact", "HTTP MCP Fact", "Streamable HTTP works", 1.1)
            .expect("seed mem");

        let shutdown = CancellationToken::new();
        let app = build_router(WebState {
            runtime: rt,
            telegram_reload: Arc::new(Notify::new()),
            shutdown: shutdown.clone(),
            oauth: api::OpenAiOAuthFlowManager::default(),
        });

        // 1. Cross-origin CSRF guard -> 403 Forbidden
        let csrf = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::ORIGIN, "https://evil.example")
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#))
                    .expect("csrf req"),
            )
            .await
            .expect("csrf resp");
        assert_eq!(csrf.status(), StatusCode::FORBIDDEN);

        // 2. Initialize mints Mcp-Session-Id
        let init = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp?profile=core")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#))
                    .expect("init req"),
            )
            .await
            .expect("init resp");
        assert_eq!(init.status(), StatusCode::OK);
        let sid = init
            .headers()
            .get(zenko_core::MCP_HTTP_SESSION_HEADER)
            .and_then(|v| v.to_str().ok())
            .expect("Mcp-Session-Id header")
            .to_string();
        assert!(sid.starts_with("mcp_"));

        // 3. SSE framing (`Accept: text/event-stream`) + `zenko_pipe` call
        let pipe_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/call",
            "params": {
                "name": zenko_core::MCP_TOOL_PIPE,
                "arguments": {
                    "steps": [
                        { "op": "memory_search", "query": "HTTP MCP Fact", "limit": 3 },
                        { "op": "project", "fields": ["title"] }
                    ]
                }
            }
        });
        let sse = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/mcp")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(header::ACCEPT, "text/event-stream")
                    .header(zenko_core::MCP_HTTP_SESSION_HEADER, &sid)
                    .body(Body::from(pipe_req.to_string()))
                    .expect("sse req"),
            )
            .await
            .expect("sse resp");
        assert_eq!(sse.status(), StatusCode::OK);
        let body = String::from_utf8(
            axum::body::to_bytes(sse.into_body(), 1024 * 1024)
                .await
                .expect("sse body")
                .to_vec(),
        )
        .expect("utf8");
        assert!(body.starts_with("event: message\ndata: "));
        assert!(body.contains("HTTP MCP Fact"));

        // 4. DELETE /mcp terminates session
        let del = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("DELETE")
                    .uri("/mcp")
                    .header(zenko_core::MCP_HTTP_SESSION_HEADER, &sid)
                    .body(Body::empty())
                    .expect("del req"),
            )
            .await
            .expect("del resp");
        assert_eq!(del.status(), StatusCode::OK);

        shutdown.cancel();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn sessions_messages_accepts_large_json_attachment_over_2mib() {
        let dir = std::env::temp_dir().join(format!("zenko-big-att-{}", zenko_core::new_id()));
        let ws = dir.join("ws");
        std::fs::create_dir_all(&ws).expect("mkdir ws");
        let mut cfg = zenko_core::ZenkoConfig::default();
        cfg.general.data_dir = dir.join("data").display().to_string();
        cfg.general.hub_dir = dir.join("hub").display().to_string();
        cfg.general.workspace_dir = ws.display().to_string();
        cfg.general.setup_completed = true;
        cfg.webui.require_auth = false;
        let (rt, _) =
            zenko_runtime::AgentRuntime::build(dir.join("zenko.toml"), cfg).expect("build rt");
        let session = rt
            .store
            .create_session(
                "Large Image Attachment",
                "webui",
                None,
                None,
                zenko_core::PermissionMode::Autonomous,
            )
            .expect("sess");

        let shutdown = CancellationToken::new();
        let app = build_router(WebState {
            runtime: rt,
            telegram_reload: Arc::new(Notify::new()),
            shutdown: shutdown.clone(),
            oauth: api::OpenAiOAuthFlowManager::default(),
        });

        // 2.4 MiB raw image => ~3.2 MiB base64 JSON body (exceeds Axum's 2 MiB default limit!).
        let mut raw_png = vec![0u8; 2_400_000];
        raw_png[..8].copy_from_slice(b"\x89PNG\r\n\x1a\n");
        let b64 = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &raw_png);
        let payload = serde_json::json!({
            "text": "describe this screenshot",
            "attachments": [{
                "name": "large-screenshot.png",
                "mime_type": "image/png",
                "size_bytes": raw_png.len(),
                "kind": "image",
                "data_base64": b64,
            }]
        });

        let resp = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(format!("/api/sessions/{}/messages", session.id))
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(payload.to_string()))
                    .expect("req"),
            )
            .await
            .expect("resp");

        assert_ne!(
            resp.status(),
            StatusCode::PAYLOAD_TOO_LARGE,
            "DefaultBodyLimit must match WEBUI_MAX_REQUEST_BODY_BYTES so >2 MiB image uploads succeed"
        );
        assert_eq!(resp.status(), StatusCode::ACCEPTED);

        shutdown.cancel();
        let _ = std::fs::remove_dir_all(dir);
    }
}
