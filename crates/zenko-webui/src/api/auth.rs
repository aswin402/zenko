use super::*;
use futures_util::StreamExt as _;

const SESSION_COOKIE: &str = "zenko_token";

pub fn is_authorized(state: &WebState, headers: &HeaderMap) -> bool {
    let cfg = state.runtime.config();
    if !cfg.webui.require_auth {
        return true;
    }
    // Fail-closed whenever `require_auth` is enabled: a missing/empty admin token or vault
    // read error must NEVER fall open to unauthenticated access.
    let expected = match state.runtime.vault.get(VAULT_KEY_WEBUI_ADMIN) {
        Ok(Some(tok)) if !tok.trim().is_empty() => tok,
        Ok(_) | Err(_) => return false,
    };

    if let Some(auth) = headers.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok())
        && let Some(tok) = auth.strip_prefix("Bearer ")
            && SecretVault::verify_secret_eq(tok.trim(), expected.as_str()) {
                return true;
            }

    if let Some(cookie_hdr) = headers.get(header::COOKIE).and_then(|v| v.to_str().ok()) {
        for part in cookie_hdr.split(';') {
            if let Some((k, v)) = part.trim().split_once('=')
                && k == SESSION_COOKIE && SecretVault::verify_secret_eq(v.trim(), expected.as_str()) {
                    return true;
                }
        }
    }

    false
}

/// Axum authentication middleware applied once to the entire protected `/api/*` + `/v1/*`
/// sub-router, eliminating duplicated per-handler auth boilerplate.
pub async fn require_api_auth_middleware(
    State(state): State<WebState>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    if is_authorized(&state, req.headers()) {
        next.run(req).await
    } else {
        (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer realm=\"zenko\"")],
            Json(json!({"error": "unauthorized"})),
        )
            .into_response()
    }
}

/// Typed JSON API error helper implementing `IntoResponse` + `From<zenko_core::ZenkoError>`.
#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub String);

impl ApiError {
    pub fn internal(err: impl std::fmt::Display) -> Self {
        Self(StatusCode::INTERNAL_SERVER_ERROR, err.to_string())
    }

    pub fn bad_request(err: impl std::fmt::Display) -> Self {
        Self(StatusCode::BAD_REQUEST, err.to_string())
    }

    pub fn not_found(msg: impl Into<String>) -> Self {
        Self(StatusCode::NOT_FOUND, msg.into())
    }
}

impl From<zenko_core::ZenkoError> for ApiError {
    fn from(err: zenko_core::ZenkoError) -> Self {
        match &err {
            zenko_core::ZenkoError::NotFound(_) => Self(StatusCode::NOT_FOUND, err.to_string()),
            zenko_core::ZenkoError::PolicyDenied(_) => Self(StatusCode::FORBIDDEN, err.to_string()),
            zenko_core::ZenkoError::Config(_) => Self(StatusCode::BAD_REQUEST, err.to_string()),
            _ => Self(StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1}))).into_response()
    }
}

pub async fn api_health() -> Json<Value> {
    Json(json!({"status": "ok", "agent": "zenko"}))
}

#[derive(Deserialize)]
pub struct LoginReq {
    token: String,
}

fn is_safe_cookie_token(tok: &str) -> bool {
    !tok.is_empty()
        && tok.len() <= 512
        && tok
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~'))
}

fn extract_host_without_port(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix('[') {
        return rest.split(']').next().unwrap_or(trimmed);
    }
    trimmed.split(':').next().unwrap_or(trimmed)
}

fn is_allowed_request_host(bind: &str, raw_host: &str) -> bool {
    let host = extract_host_without_port(raw_host).to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    let bind_norm = bind.trim().trim_matches(['[', ']']).to_ascii_lowercase();
    // Wildcard binds intentionally listen on all hostnames/interfaces.
    if matches!(bind_norm.as_str(), "0.0.0.0" | "::" | "*") {
        return true;
    }
    if matches!(host.as_str(), "localhost" | "127.0.0.1" | "::1") {
        return true;
    }
    !bind_norm.is_empty() && host == bind_norm
}

/// Defense-in-depth HTTP security middleware:
/// 1. Validates `Host` header against configured bind address to defeat localhost DNS rebinding.
/// 2. Rejects cross-site (`Sec-Fetch-Site: cross-site`) state-changing requests to cookie-authed `/api/*`.
/// 3. Attaches baseline browser security headers (`nosniff`, `X-Frame-Options`, `Referrer-Policy`, COOP/CORP).
pub async fn security_headers_and_host_guard_middleware(
    State(state): State<WebState>,
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let cfg = state.runtime.config();
    if let Some(host_val) = req.headers().get(header::HOST).and_then(|v| v.to_str().ok())
        && !is_allowed_request_host(&cfg.webui.bind, host_val)
    {
        return (
            StatusCode::MISDIRECTED_REQUEST,
            Json(json!({"error": "invalid Host header"})),
        )
            .into_response();
    }

    let path = req.uri().path();
    let is_state_changing = matches!(
        *req.method(),
        axum::http::Method::POST
            | axum::http::Method::PUT
            | axum::http::Method::PATCH
            | axum::http::Method::DELETE
    );
    let is_exempt = path.starts_with("/api/webhooks/")
        || req
            .headers()
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("Bearer "));
    if is_state_changing
        && !is_exempt
        && path.starts_with("/api/")
        && req
            .headers()
            .get("sec-fetch-site")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.eq_ignore_ascii_case("cross-site"))
    {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({"error": "cross-site state-changing request rejected"})),
        )
            .into_response();
    }

    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers
        .entry(header::X_CONTENT_TYPE_OPTIONS)
        .or_insert_with(|| axum::http::HeaderValue::from_static("nosniff"));
    headers
        .entry(header::X_FRAME_OPTIONS)
        .or_insert_with(|| axum::http::HeaderValue::from_static("DENY"));
    headers
        .entry(header::REFERRER_POLICY)
        .or_insert_with(|| axum::http::HeaderValue::from_static("no-referrer"));
    headers
        .entry(header::HeaderName::from_static("cross-origin-opener-policy"))
        .or_insert_with(|| axum::http::HeaderValue::from_static("same-origin"));
    headers
        .entry(header::HeaderName::from_static("cross-origin-resource-policy"))
        .or_insert_with(|| axum::http::HeaderValue::from_static("same-origin"));
    resp
}

pub async fn api_login(
    State(state): State<WebState>,
    headers: HeaderMap,
    Json(req): Json<LoginReq>,
) -> Response {
    let cfg = state.runtime.config();
    if !cfg.webui.require_auth {
        return Json(json!({"ok": true})).into_response();
    }
    let provided = req.token.trim();
    let is_https = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("https"));
    // Fail-closed on missing admin token or vault errors, mirroring `is_authorized`.
    match state.runtime.vault.get(VAULT_KEY_WEBUI_ADMIN) {
        Ok(Some(exp)) if !exp.trim().is_empty() => {
            if is_safe_cookie_token(provided)
                && SecretVault::verify_secret_eq(provided, exp.as_str())
            {
                let secure_attr = if is_https { "; Secure" } else { "" };
                let cookie = format!(
                    "{SESSION_COOKIE}={provided}; Path=/; HttpOnly; SameSite=Strict{secure_attr}; Max-Age=2592000"
                );
                return ([(header::SET_COOKIE, cookie)], Json(json!({"ok": true}))).into_response();
            }
            (
                StatusCode::UNAUTHORIZED,
                [(header::WWW_AUTHENTICATE, "Bearer realm=\"zenko\"")],
                Json(json!({"error": "Invalid admin token"})),
            )
                .into_response()
        }
        Ok(_) => (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Bearer realm=\"zenko\"")],
            Json(json!({"error": "WebUI admin token is not configured in vault"})),
        )
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": "Vault unavailable; authentication failed closed"})),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct BootstrapQuery {
    #[serde(default)]
    pub lite: Option<String>,
}

impl BootstrapQuery {
    fn is_lite(&self) -> bool {
        self.lite
            .as_deref()
            .is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
    }
}

fn static_schema_etag(bytes: &[u8]) -> String {
    let hash = SecretVault::hash_secret(&String::from_utf8_lossy(bytes));
    let prefix = hash.get(..16).unwrap_or(&hash);
    format!("\"{prefix}\"")
}

fn cached_studio_schemas_bytes() -> &'static (Bytes, String) {
    static CACHE: std::sync::OnceLock<(Bytes, String)> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        let payload = json!({
            "presets": UiCustomization::builtin_presets(),
            "chat_ui_presets": CHAT_UI_STYLE_PRESETS,
            "global_theme_schema": GLOBAL_THEME_SCHEMA,
            "studio_schema": STUDIO_SCHEMA,
        });
        let raw = Bytes::from(serde_json::to_vec(&payload).unwrap_or_default());
        let etag = static_schema_etag(&raw);
        (raw, etag)
    })
}

fn cached_settings_static_value() -> &'static Value {
    static CACHE: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        json!({
            "settings_schema": SETTINGS_STUDIO_SCHEMA,
            "execution_policy_options": EXECUTION_POLICY_OPTIONS,
            "browser_engine_options": BROWSER_ENGINE_OPTIONS,
            "browser_launch_mode_options": BROWSER_LAUNCH_MODE_OPTIONS,
        })
    })
}

fn cached_full_static_schemas_value() -> &'static Value {
    static CACHE: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    CACHE.get_or_init(|| {
        json!({
            "global_theme_schema": GLOBAL_THEME_SCHEMA,
            "studio_schema": STUDIO_SCHEMA,
            "settings_schema": SETTINGS_STUDIO_SCHEMA,
        })
    })
}

/// `GET /api/schemas/studio` — pre-serialized, immutable-ETag Studio & Theme schemas (lazy-loaded).
pub async fn api_schemas_studio(headers: HeaderMap) -> Response {
    let (bytes, etag) = cached_studio_schemas_bytes();
    if let Some(inm) = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        && (inm.trim() == etag.as_str() || inm.split(',').any(|t| t.trim() == etag.as_str()))
    {
        return axum::response::Response::builder()
            .status(StatusCode::NOT_MODIFIED)
            .header(header::ETAG, etag.as_str())
            .header(header::CACHE_CONTROL, "public, max-age=86400")
            .body(axum::body::Body::empty())
            .unwrap_or_else(|_| StatusCode::NOT_MODIFIED.into_response());
    }
    axum::response::Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ETAG, etag.as_str())
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .header(header::CONTENT_LENGTH, bytes.len())
        .body(axum::body::Body::from(bytes.clone()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

/// `GET /api/schemas/settings` — Settings studio schema + cached CLI agent discovery (lazy-loaded).
pub async fn api_schemas_settings() -> Response {
    let mut obj = cached_settings_static_value().clone();
    if let Some(map) = obj.as_object_mut() {
        map.insert("cli_agents".into(), json!(zenko_core::discover_cli_agents()));
    }
    Json(obj).into_response()
}

pub async fn api_bootstrap(
    State(state): State<WebState>,
    Query(q): Query<BootstrapQuery>,
    headers: HeaderMap,
) -> Response {
    let lite = q.is_lite();
    let authorized = is_authorized(&state, &headers);
    let active_profile = state
        .runtime
        .store
        .get_active_ui_profile()
        .unwrap_or_else(|_| UiProfile {
            id: "default".into(),
            name: "Zenko Vermilion".into(),
            is_active: true,
            config: UiCustomization::default(),
            updated_at: Utc::now(),
        });

    if !authorized {
        return Json(json!({
            "authorized": false,
            "active_profile": active_profile,
            "presets": UiCustomization::builtin_presets(),
        }))
        .into_response();
    }

    let cfg = state.runtime.config();
    let mut sessions = state.runtime.store.list_root_sessions(120).unwrap_or_default();
    if sessions.is_empty()
        && let Ok(s) = state
            .runtime
            .store
            .create_session(
                zenko_core::DEFAULT_SESSION_TITLE,
                zenko_core::SESSION_CHANNEL_WEBUI,
                None,
                None,
                cfg.policy.mode,
            )
    {
        sessions.push(s);
    }
    let cached_models = state.runtime.peek_cached_models();
    for s in &mut sessions {
        if s.model_override
            .as_deref()
            .map(str::trim)
            .is_some_and(|m| !m.is_empty())
            && zenko_runtime::orchestrator::router::sanitize_session_model_override(
                &cfg,
                s.model_override.as_deref(),
                cached_models.as_deref(),
            )
            .is_none()
        {
            s.model_override = None;
            let _ = state
                .runtime
                .store
                .update_session_meta(&s.id, None, Some(None), None);
        }
    }
    let projects = state.runtime.store.list_chat_projects().unwrap_or_default();

    let telemetry = state.runtime.telemetry();
    let profiles = state.runtime.store.list_ui_profiles().unwrap_or_default();
    let pending_approvals = state.runtime.store.list_pending_approvals().unwrap_or_default();
    let pending_clarifications = state.runtime.clarifications.list_pending_clarifications(None);
    let configured_providers: HashMap<&'static str, bool> = PROVIDER_REGISTRY
        .iter()
        .map(|p| {
            let has = !p.requires_api_key
                || state.runtime.vault.has(p.vault_secret_key).unwrap_or(false);
            (p.id, has)
        })
        .collect();
    let provider_key_previews: HashMap<&'static str, String> = PROVIDER_REGISTRY
        .iter()
        .filter_map(|p| {
            if !p.requires_api_key {
                return None;
            }
            if p.uses_oauth {
                return zenko_providers::load_session_from_vault(&state.runtime.vault)
                    .map(|s| (p.id, s.display_preview()));
            }
            state
                .runtime
                .vault
                .masked_preview(p.vault_secret_key)
                .map(|masked| (p.id, masked))
        })
        .collect();
    let active_provider = find_provider(&cfg.provider.kind);
    let has_provider_key = !active_provider.requires_api_key
        || state
            .runtime
            .vault
            .has(active_provider.vault_secret_key)
            .unwrap_or(false);
    let has_openrouter_key = state
        .runtime
        .vault
        .has(VAULT_KEY_OPENROUTER)
        .unwrap_or(false);
    let has_telegram_token = state
        .runtime
        .vault
        .has(VAULT_KEY_TELEGRAM)
        .unwrap_or(false);
    let has_brave_search_key = state
        .runtime
        .vault
        .has(VAULT_KEY_BRAVE_SEARCH)
        .unwrap_or(false);
    let has_tavily_search_key = state
        .runtime
        .vault
        .has(VAULT_KEY_TAVILY_SEARCH)
        .unwrap_or(false);
    let mcp_servers = state.runtime.mcp_clients.list_status().await;
    let lsp_active = state.runtime.lsp.list_status().await;
    // Instant O(1) snapshot summary — never blocks `/api/bootstrap` with a recursive workspace walk.
    let (snapshot_tokens, skills_count) = state.runtime.snapshots.cached_summary();
    let log_counts = state.runtime.store.log_category_counts().unwrap_or_default();

    let mut payload = json!({
        "authorized": true,
        "lite": lite,
        "config": cfg,
        "telemetry": telemetry,
        "sessions": sessions,
        "active_profile": active_profile,
        "profiles": profiles,
        "presets": UiCustomization::builtin_presets(),
        "chat_ui_presets": CHAT_UI_STYLE_PRESETS,
        "providers": PROVIDER_REGISTRY,
        "concise_modes": CONCISE_MODE_REGISTRY,
        "minimalism_modes": CODE_MINIMALISM_REGISTRY,
        "zmodes": ZMODE_REGISTRY,
        "thinking_levels": THINKING_LEVEL_REGISTRY,
        "zmode_customized": cfg.is_zmode_customized(),
        "configured_providers": configured_providers,
        "provider_key_previews": provider_key_previews,
        "pending_approvals": pending_approvals,
        "pending_clarifications": pending_clarifications,
        "has_provider_key": has_provider_key,
        "has_openrouter_key": has_openrouter_key,
        "has_telegram_token": has_telegram_token,
        "has_brave_search_key": has_brave_search_key,
        "has_tavily_search_key": has_tavily_search_key,
        "web_search_providers": WEB_SEARCH_PROVIDER_REGISTRY,
        "mcp_servers": mcp_servers,
        "lsp_registry": LSP_SERVER_REGISTRY,
        "lsp_active": lsp_active,
        "workspace_dir": cfg.resolved_workspace_dir().display().to_string(),
        "hub_dir": cfg.resolved_hub_dir().display().to_string(),
        "hub_categories": HUB_CATEGORIES,
        "task_kinds": TASK_KINDS,
        "snapshot_tokens": snapshot_tokens,
        "skills_count": skills_count,
        "log_categories": LOG_CATEGORIES,
        "log_counts": log_counts,
        "logs_dir": state.runtime.log_sink.logs_dir().display().to_string(),
        "jobs": state.runtime.jobs.list_jobs(None, None, JOB_DEFAULT_LIST_LIMIT).unwrap_or_default(),
        "subagent_roles": SUBAGENT_ROLE_REGISTRY,
        "subagents": state.runtime.store.list_subagents(None, SUBAGENT_LIST_DEFAULT_LIMIT).unwrap_or_default(),
    });
    if let Some(obj) = payload.as_object_mut() {
        obj.insert("projects".into(), json!(projects));
        obj.insert("project_icons".into(), json!(zenko_core::CHAT_PROJECT_ICON_OPTIONS));
        obj.insert("execution_policy_options".into(), json!(EXECUTION_POLICY_OPTIONS));
        obj.insert("browser_engine_options".into(), json!(BROWSER_ENGINE_OPTIONS));
        obj.insert("browser_launch_mode_options".into(), json!(BROWSER_LAUNCH_MODE_OPTIONS));
        obj.insert("cli_agents".into(), json!(zenko_core::discover_cli_agents()));
        obj.insert(
            "openai_codex_oauth".into(),
            json!(state.oauth.status(&state.runtime.vault)),
        );
        obj.insert(
            "local_runtime".into(),
            json!(
                state
                    .runtime
                    .local_runtimes
                    .snapshot(&cfg.provider.local_runtimes)
            ),
        );
        if !lite {
            let static_schemas = cached_full_static_schemas_value();
            if let Some(s) = static_schemas.get("global_theme_schema") {
                obj.insert("global_theme_schema".into(), s.clone());
            }
            if let Some(s) = static_schemas.get("studio_schema") {
                obj.insert("studio_schema".into(), s.clone());
            }
            if let Some(s) = static_schemas.get("settings_schema") {
                obj.insert("settings_schema".into(), s.clone());
            }
        }
    }
    Json(payload).into_response()
}

pub async fn api_events_sse(State(state): State<WebState>) -> Response {
    let rx = state.runtime.subscribe();
    let shutdown = state.shutdown.clone();
    let stream = futures_util::stream::unfold((rx, shutdown), |(mut rx, shutdown)| async move {
        loop {
            let item = tokio::select! {
                biased;
                _ = shutdown.cancelled() => return None,
                msg = rx.recv() => msg,
            };
            match item {
                Ok(ev) => {
                    if let Ok(data) = serde_json::to_string(&ev) {
                        return Some((
                            Ok::<SseEvent, Infallible>(SseEvent::default().data(data)),
                            (rx, shutdown),
                        ));
                    }
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return None,
            }
        }
    })
    .fuse();
    Sse::new(stream)
        .keep_alive(KeepAlive::new().interval(Duration::from_secs(DEFAULT_SSE_KEEPALIVE_SECS)))
        .into_response()
}

