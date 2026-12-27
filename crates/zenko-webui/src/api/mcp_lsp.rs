use super::*;

// ─── Phase 7: External MCP Client Servers, Pooled LSP & Pluggable Web Search ─

pub async fn api_list_mcp_servers(State(state): State<WebState>) -> Response {
    let servers = state.runtime.mcp_clients.list_status().await;
    let configs = state.runtime.mcp_clients.configs();
    Json(json!({
        "servers": servers,
        "configs": configs,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct UpsertMcpServerReq {
    #[serde(flatten)]
    pub server: McpServerConfig,
    #[serde(default)]
    pub sync: bool,
    #[serde(default)]
    pub secret_values: HashMap<String, String>,
}

fn is_reserved_system_vault_key(key: &str) -> bool {
    matches!(
        key,
        VAULT_KEY_WEBUI_ADMIN
            | VAULT_KEY_TELEGRAM
            | VAULT_KEY_OPENROUTER
            | VAULT_KEY_OPENAI
            | VAULT_KEY_BRAVE_SEARCH
            | VAULT_KEY_TAVILY_SEARCH
            | VAULT_KEY_WEBHOOK_SECRET
            | VAULT_KEY_GROQ_VOICE
            | VAULT_KEY_GEMINI_VOICE
            | VAULT_KEY_CARTESIA_VOICE
            | VAULT_KEY_ELEVENLABS_VOICE
            | VAULT_KEY_SARVAM_VOICE
            | VAULT_KEY_DEEPGRAM_VOICE
            | VAULT_KEY_VOICE_CUSTOM
    ) || PROVIDER_REGISTRY
        .iter()
        .any(|p| !p.vault_secret_key.is_empty() && p.vault_secret_key == key)
}

pub async fn api_upsert_mcp_server(
    State(state): State<WebState>,
    Json(req): Json<UpsertMcpServerReq>,
) -> Response {
    let mut referenced_keys: std::collections::HashSet<&str> = req
        .server
        .env_secrets
        .values()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();
    if let Some(auth_key) = req
        .server
        .auth_header_secret
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        referenced_keys.insert(auth_key);
    }
    for (vault_key, raw_val) in &req.secret_values {
        let key = vault_key.trim();
        let val = raw_val.trim();
        if key.is_empty() || val.is_empty() {
            continue;
        }
        if !referenced_keys.contains(key) {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "error": format!(
                        "secret key `{key}` must be referenced by this server's `env_secrets` or `auth_header_secret`"
                    )
                })),
            )
                .into_response();
        }
        if is_reserved_system_vault_key(key) {
            return (
                StatusCode::FORBIDDEN,
                Json(json!({
                    "error": format!(
                        "cannot overwrite reserved system or provider vault key `{key}` via MCP server config"
                    )
                })),
            )
                .into_response();
        }
    }
    for (vault_key, raw_val) in &req.secret_values {
        let key = vault_key.trim();
        let val = raw_val.trim();
        if !key.is_empty() && !val.is_empty()
            && let Err(e) = state.runtime.vault.set(key, val) {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({"error": format!("failed to save secret `{key}`: {e}")})),
                )
                    .into_response();
            }
    }
    match state
        .runtime
        .upsert_mcp_server(req.server, req.sync)
        .await
    {
        Ok((servers, sync_error)) => Json(json!({
            "ok": true,
            "servers": servers,
            "configs": state.runtime.mcp_clients.configs(),
            "sync_error": sync_error,
        }))
        .into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_delete_mcp_server(
    State(state): State<WebState>,
    Path(name): Path<String>,
) -> Response {
    match state.runtime.delete_mcp_server(&name).await {
        Ok(deleted) => Json(json!({
            "ok": true,
            "deleted": deleted,
            "servers": state.runtime.mcp_clients.list_status().await,
            "configs": state.runtime.mcp_clients.configs(),
        }))
        .into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_sync_mcp_server(
    State(state): State<WebState>,
    Path(name): Path<String>,
) -> Response {
    match state.runtime.sync_mcp_server(&name).await {
        Ok(status) => Json(json!({
            "ok": true,
            "status": status,
            "servers": state.runtime.mcp_clients.list_status().await,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({
                "error": e.to_string(),
                "servers": state.runtime.mcp_clients.list_status().await,
            })),
        )
            .into_response(),
    }
}

#[derive(Deserialize, Default)]
pub struct ToggleMcpServerReq {
    pub enabled: Option<bool>,
}

pub async fn api_toggle_mcp_server(
    State(state): State<WebState>,
    Path(name): Path<String>,
    body: Option<Json<ToggleMcpServerReq>>,
) -> Response {
    let Some(mut target) = state.runtime.mcp_clients.find_config(&name) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": format!("MCP server `{name}` not configured")})),
        )
            .into_response();
    };
    let explicit = body.and_then(|Json(b)| b.enabled);
    target.enabled = explicit.unwrap_or(!target.enabled);
    let should_sync = target.enabled;
    match state.runtime.upsert_mcp_server(target, should_sync).await {
        Ok((servers, sync_error)) => Json(json!({
            "ok": true,
            "servers": servers,
            "sync_error": sync_error,
        }))
        .into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({"error": e.to_string()}))).into_response(),
    }
}

pub async fn api_lsp_status(State(state): State<WebState>) -> Response {
    let cfg = state.runtime.config().lsp;
    let active = state.runtime.lsp.list_status().await;
    Json(json!({
        "enabled": cfg.enabled,
        "idle_timeout_secs": cfg.idle_timeout_secs,
        "registry": LSP_SERVER_REGISTRY,
        "active": active,
    }))
    .into_response()
}

pub async fn api_lsp_stop(State(state): State<WebState>) -> Response {
    let stopped = state.runtime.lsp.stop_all().await;
    Json(json!({ "ok": true, "stopped": stopped })).into_response()
}

#[derive(Deserialize)]
pub struct UpdateWebSearchReq {
    pub enabled: Option<bool>,
    pub provider: Option<String>,
    pub searxng_url: Option<String>,
    pub allow_private_searxng: Option<bool>,
    pub default_limit: Option<usize>,
    pub timeout_secs: Option<u64>,
    pub brave_api_key: Option<String>,
    pub tavily_api_key: Option<String>,
}

pub async fn api_update_web_search(
    State(state): State<WebState>,
    Json(req): Json<UpdateWebSearchReq>,
) -> Response {
    if let Some(key) = req.brave_api_key.as_deref().map(str::trim).filter(|s| !s.is_empty())
        && let Err(e) = state.runtime.vault.set(VAULT_KEY_BRAVE_SEARCH, key) {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
                .into_response();
        }
    if let Some(key) = req.tavily_api_key.as_deref().map(str::trim).filter(|s| !s.is_empty())
        && let Err(e) = state.runtime.vault.set(VAULT_KEY_TAVILY_SEARCH, key) {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error": e.to_string()})),
            )
                .into_response();
        }
    match state.runtime.update_config(|cfg| {
        if let Some(v) = req.enabled {
            cfg.web_search.enabled = v;
        }
        if let Some(p) = req.provider.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            cfg.web_search.provider = p.to_ascii_lowercase();
        }
        if let Some(u) = req.searxng_url.as_deref() {
            cfg.web_search.searxng_url = u.trim().to_string();
        }
        if let Some(v) = req.allow_private_searxng {
            cfg.web_search.allow_private_searxng = v;
        }
        if let Some(lim) = req.default_limit {
            cfg.web_search.default_limit = lim.clamp(1, zenko_core::WEB_SEARCH_MAX_LIMIT);
        }
        if let Some(ts) = req.timeout_secs {
            cfg.web_search.timeout_secs = ts.clamp(3, 60);
        }
    }) {
        Ok(updated) => Json(json!({
            "ok": true,
            "web_search": updated.web_search,
            "has_brave_search_key": state.runtime.vault.has(VAULT_KEY_BRAVE_SEARCH).unwrap_or(false),
            "has_tavily_search_key": state.runtime.vault.has(VAULT_KEY_TAVILY_SEARCH).unwrap_or(false),
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_web_search_stats(State(state): State<WebState>) -> Response {
    match state.runtime.store.web_research_cache_stats() {
        Ok(stats) => Json(json!({
            "stats": stats,
            "categories": ZSEARCH_CATEGORY_REGISTRY,
            "engines": ZSEARCH_ENGINE_REGISTRY,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_clear_web_search_cache(State(state): State<WebState>) -> Response {
    match state.runtime.store.clear_web_research_cache() {
        Ok((queries, pages)) => Json(json!({
            "ok": true,
            "cleared_queries": queries,
            "cleared_pages": pages,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

pub async fn api_browser_status(State(state): State<WebState>) -> Response {
    let status = state.runtime.browser.status().await;
    let config = state.runtime.config().browser;
    Json(json!({
        "status": status,
        "config": config,
        "modes": zenko_core::ZBROWSER_DISPLAY_MODES,
        "backends": zenko_core::ZBROWSER_BACKENDS,
        "engines": zenko_core::ZBROWSER_ENGINE_DESCRIPTORS,
        "default_priority_order": zenko_core::ZBROWSER_DEFAULT_PRIORITY_ORDER,
        "beam_styles": zenko_core::ZBROWSER_BEAM_STYLES,
        "beam_colors": zenko_core::ZBROWSER_BEAM_COLORS,
        "cursor_styles": zenko_core::ZBROWSER_CURSOR_STYLES,
        "menu_positions": zenko_core::ZBROWSER_MENU_POSITIONS,
        "chrome_styles": zenko_core::ZBROWSER_CHROME_STYLES,
        "window_control_styles": zenko_core::ZBROWSER_WINDOW_CONTROL_STYLES,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct UpdateBrowserOverlayReq {
    pub chrome_style: Option<String>,
    pub window_controls: Option<String>,
    pub beam_enabled: Option<bool>,
    pub beam_style: Option<String>,
    pub beam_color_variant: Option<String>,
    pub beam_strength: Option<f32>,
    pub cursor_enabled: Option<bool>,
    pub cursor_style: Option<String>,
    pub cursor_size_px: Option<u16>,
    pub floating_menu_enabled: Option<bool>,
    pub floating_menu_position: Option<String>,
    pub page_agent_hud: Option<bool>,
}

#[derive(Deserialize)]
pub struct UpdateBrowserConfigReq {
    pub enabled: Option<bool>,
    pub backend: Option<String>,
    pub priority_order: Option<Vec<String>>,
    pub default_mode: Option<String>,
    pub binary_path: Option<String>,
    pub cdp_url: Option<String>,
    pub proxy_url: Option<String>,
    pub allowed_domains: Option<Vec<String>>,
    pub allow_localhost: Option<bool>,
    pub allow_private_lan: Option<bool>,
    pub block_images_in_headless: Option<bool>,
    pub block_trackers: Option<bool>,
    pub mute_audio_in_gui: Option<bool>,
    pub auto_escalate_spa: Option<bool>,
    pub no_focus_steal: Option<bool>,
    pub idle_timeout_secs: Option<u64>,
    pub tab_suspend_secs: Option<u64>,
    pub viewport_width: Option<u32>,
    pub viewport_height: Option<u32>,
    pub search_engine: Option<String>,
    pub remember_sessions: Option<bool>,
    pub save_history: Option<bool>,
    pub stealth_fidelity: Option<bool>,
    pub debug_logging: Option<bool>,
    pub headless_fast_engine: Option<bool>,
    pub auto_domain_routing: Option<bool>,
    pub restore_last_session: Option<bool>,
    pub overlay: Option<UpdateBrowserOverlayReq>,
}

pub async fn api_update_browser_config(
    State(state): State<WebState>,
    Json(req): Json<UpdateBrowserConfigReq>,
) -> Response {
    if let Some(ref b) = req.backend
        && zenko_core::BrowserBackendKind::parse(b).is_none()
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": format!("Invalid browser backend `{b}` (expected one of: {})", zenko_core::ZBROWSER_BACKENDS.join(", "))})),
        )
            .into_response();
    }
    if let Some(ref m) = req.default_mode
        && zenko_core::BrowserDisplayMode::parse(m).is_none()
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": format!("Invalid browser mode `{m}` (expected headless, gui, or attach)")})),
        )
            .into_response();
    }
    match state.runtime.update_config(|cfg| {
        if let Some(v) = req.enabled {
            cfg.browser.enabled = v;
        }
        if let Some(b) = req
            .backend
            .as_deref()
            .and_then(zenko_core::BrowserBackendKind::parse)
        {
            cfg.browser.backend = b.as_str().to_string();
        }
        if let Some(ref order) = req.priority_order {
            let mut clean: Vec<String> = Vec::new();
            for item in order {
                if let Some(kind) = zenko_core::BrowserBackendKind::parse(item)
                    && kind != zenko_core::BrowserBackendKind::Auto
                {
                    let id = kind.as_str().to_string();
                    if !clean.contains(&id) {
                        clean.push(id);
                    }
                }
            }
            if !clean.is_empty() {
                cfg.browser.priority_order = clean;
            }
        }
        if let Some(m) = req
            .default_mode
            .as_deref()
            .and_then(zenko_core::BrowserDisplayMode::parse)
        {
            cfg.browser.default_mode = m.as_str().to_string();
        }
        if let Some(ref p) = req.binary_path {
            cfg.browser.binary_path = p.trim().to_string();
        }
        if let Some(ref u) = req.cdp_url {
            cfg.browser.cdp_url = u.trim().to_string();
        }
        if let Some(ref p) = req.proxy_url {
            cfg.browser.proxy_url = p.trim().to_string();
        }
        if let Some(ref domains) = req.allowed_domains {
            cfg.browser.allowed_domains = domains
                .iter()
                .map(|d| d.trim().to_string())
                .filter(|d| !d.is_empty())
                .collect();
        }
        if let Some(v) = req.allow_localhost {
            cfg.browser.allow_localhost = v;
        }
        if let Some(v) = req.allow_private_lan {
            cfg.browser.allow_private_lan = v;
        }
        if let Some(v) = req.block_images_in_headless {
            cfg.browser.block_images_in_headless = v;
        }
        if let Some(v) = req.block_trackers {
            cfg.browser.block_trackers = v;
        }
        if let Some(v) = req.mute_audio_in_gui {
            cfg.browser.mute_audio_in_gui = v;
        }
        if let Some(v) = req.auto_escalate_spa {
            cfg.browser.auto_escalate_spa = v;
        }
        if let Some(v) = req.no_focus_steal {
            cfg.browser.no_focus_steal = v;
        }
        if let Some(s) = req.idle_timeout_secs {
            cfg.browser.idle_timeout_secs = s.clamp(30, 3600);
        }
        if let Some(s) = req.tab_suspend_secs {
            cfg.browser.tab_suspend_secs = s.min(3600);
        }
        if let Some(w) = req.viewport_width {
            cfg.browser.viewport_width = w.clamp(
                zenko_core::ZBROWSER_MIN_VIEWPORT,
                zenko_core::ZBROWSER_MAX_VIEWPORT,
            );
        }
        if let Some(h) = req.viewport_height {
            cfg.browser.viewport_height = h.clamp(
                zenko_core::ZBROWSER_MIN_VIEWPORT,
                zenko_core::ZBROWSER_MAX_VIEWPORT,
            );
        }
        if let Some(ref se) = req.search_engine {
            let desc = zenko_core::find_browser_search_engine(se);
            cfg.browser.search_engine = desc.id.to_string();
        }
        if let Some(v) = req.remember_sessions {
            cfg.browser.remember_sessions = v;
        }
        if let Some(v) = req.save_history {
            cfg.browser.save_history = v;
        }
        if let Some(v) = req.stealth_fidelity {
            cfg.browser.stealth_fidelity = v;
        }
        if let Some(v) = req.debug_logging {
            cfg.browser.debug_logging = v;
        }
        if let Some(v) = req.headless_fast_engine {
            cfg.browser.headless_fast_engine = v;
        }
        if let Some(v) = req.auto_domain_routing {
            cfg.browser.auto_domain_routing = v;
        }
        if let Some(v) = req.restore_last_session {
            cfg.browser.restore_last_session = v;
        }
        if let Some(ref ov) = req.overlay {
            if let Some(ref cs) = ov.chrome_style
                && zenko_core::ZBROWSER_CHROME_STYLES.iter().any(|d| d.id == cs.trim())
            {
                cfg.browser.overlay.chrome_style = cs.trim().to_string();
            }
            if let Some(ref wc) = ov.window_controls
                && zenko_core::ZBROWSER_WINDOW_CONTROL_STYLES.iter().any(|d| d.id == wc.trim())
            {
                cfg.browser.overlay.window_controls = wc.trim().to_string();
            }
            if let Some(v) = ov.beam_enabled {
                cfg.browser.overlay.beam_enabled = v;
            }
            if let Some(ref s) = ov.beam_style
                && zenko_core::ZBROWSER_BEAM_STYLES.iter().any(|d| d.id == s.trim())
            {
                cfg.browser.overlay.beam_style = s.trim().to_string();
            }
            if let Some(ref c) = ov.beam_color_variant
                && zenko_core::ZBROWSER_BEAM_COLORS.iter().any(|d| d.id == c.trim())
            {
                cfg.browser.overlay.beam_color_variant = c.trim().to_string();
            }
            if let Some(st) = ov.beam_strength
                && st.is_finite()
            {
                cfg.browser.overlay.beam_strength = st.clamp(0.0, 1.0);
            }
            if let Some(v) = ov.cursor_enabled {
                cfg.browser.overlay.cursor_enabled = v;
            }
            if let Some(ref cs) = ov.cursor_style
                && zenko_core::ZBROWSER_CURSOR_STYLES.iter().any(|d| d.id == cs.trim())
            {
                cfg.browser.overlay.cursor_style = cs.trim().to_string();
            }
            if let Some(sz) = ov.cursor_size_px {
                cfg.browser.overlay.cursor_size_px = sz.clamp(
                    zenko_core::ZBROWSER_MIN_CURSOR_SIZE_PX,
                    zenko_core::ZBROWSER_MAX_CURSOR_SIZE_PX,
                );
            }
            if let Some(v) = ov.floating_menu_enabled {
                cfg.browser.overlay.floating_menu_enabled = v;
            }
            if let Some(ref pos) = ov.floating_menu_position
                && zenko_core::ZBROWSER_MENU_POSITIONS.iter().any(|d| d.id == pos.trim())
            {
                cfg.browser.overlay.floating_menu_position = pos.trim().to_string();
            }
            if let Some(v) = ov.page_agent_hud {
                cfg.browser.overlay.page_agent_hud = v;
            }
        }
    }) {
        Ok(updated) => {
            if let Ok(mut active_ui) = state.runtime.store.get_active_ui_profile() {
                active_ui.config.components.browser =
                    zenko_core::ui::BrowserSlotConfig::from_overlay_config(&updated.browser.overlay);
                active_ui.updated_at = chrono::Utc::now();
                let _ = state.runtime.store.save_ui_profile(&active_ui);
                let theme = zenko_core::BrowserThemeColors::from_ui(&active_ui.config);
                state.runtime.browser.update_theme(theme).await;
            } else {
                state.runtime.browser.sync_overlay().await;
            }
            let status = state.runtime.browser.status().await;
            Json(json!({
                "ok": true,
                "browser": updated.browser,
                "status": status,
            }))
            .into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct BrowserControlReq {
    pub action: String,
}

#[derive(Deserialize)]
pub struct BrowserOpenUrlReq {
    pub url: String,
    #[serde(default)]
    pub new_window: bool,
    #[serde(default)]
    pub fullscreen: bool,
}

/// `POST /api/browser/open`
/// Launches (or single-instance IPC-forwards) a validated `http(s)://` URL directly inside
/// standalone **Zenko Browser** (`zenko-browser`), inheriting Zenko's active 60/30/10 theme.
pub async fn api_browser_open(
    State(state): State<WebState>,
    Json(req): Json<BrowserOpenUrlReq>,
) -> Response {
    let data_dir = state.runtime.config().resolved_data_dir();
    let theme = state
        .runtime
        .store
        .get_active_ui_profile()
        .ok()
        .map(|profile| zenko_core::BrowserThemeColors::from_ui(&profile.config));
    let window_size = match req.fullscreen {
        true => Some((
            zenko_core::ZENKO_BROWSER_FULLSCREEN_DEFAULT_WIDTH,
            zenko_core::ZENKO_BROWSER_FULLSCREEN_DEFAULT_HEIGHT,
        )),
        false => None,
    };

    match zenko_runtime::launch_standalone_zenko_browser(
        &req.url,
        Some(&data_dir),
        theme.as_ref(),
        req.new_window,
        window_size,
    ) {
        Ok(outcome) => Json(json!({
            "ok": true,
            "launched_with": zenko_core::ZBROWSER_DESKTOP_BINARY,
            "binary": outcome.binary,
            "pid": outcome.pid,
            "url": outcome.url,
            "new_window": outcome.new_window,
        }))
        .into_response(),
        Err(err) => {
            let status = match err.contains("binary not found") {
                true => StatusCode::SERVICE_UNAVAILABLE,
                false => StatusCode::BAD_REQUEST,
            };
            (status, Json(json!({ "ok": false, "error": err }))).into_response()
        }
    }
}

pub async fn api_browser_control(
    State(state): State<WebState>,
    Json(req): Json<BrowserControlReq>,
) -> Response {
    let res = match req.action.trim().to_ascii_lowercase().as_str() {
        "show" | "gui" => state
            .runtime
            .browser
            .set_mode(zenko_core::BrowserDisplayMode::Gui)
            .await
            .map(|st| json!({"ok": true, "status": st})),
        "hide" | "headless" => state
            .runtime
            .browser
            .set_mode(zenko_core::BrowserDisplayMode::Headless)
            .await
            .map(|st| json!({"ok": true, "status": st})),
        "close" | "stop" => state.runtime.browser.close().await.map(|closed| {
            json!({"ok": true, "closed": closed})
        }),
        "suspend_idle" | "suspend" => state
            .runtime
            .browser
            .suspend_idle_tabs(Some(0))
            .await
            .map(|suspended| json!({"ok": true, "suspended": suspended})),
        "trim_memory" | "trim" => state
            .runtime
            .browser
            .trim_memory()
            .await
            .map(|res| json!({"ok": true, "trim": res})),
        "dialog_accept" => state
            .runtime
            .browser
            .dialog("accept", None, None)
            .await
            .map(|v| json!({"ok": true, "dialog": v})),
        "dialog_dismiss" => state
            .runtime
            .browser
            .dialog("dismiss", None, None)
            .await
            .map(|v| json!({"ok": true, "dialog": v})),
        "devtools" => state
            .runtime
            .browser
            .devtools("toggle", None)
            .await
            .map(|v| json!({"ok": true, "devtools": v})),
        other => {
            if let Some(kind) = zenko_core::BrowserBackendKind::parse(other) {
                state
                    .runtime
                    .browser
                    .set_backend(kind)
                    .await
                    .map(|st| json!({"ok": true, "status": st}))
            } else {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({"error": format!("Unsupported browser control action `{other}` (expected show, hide, suspend_idle, close, dialog_accept, dialog_dismiss, or a backend id: {})", zenko_core::ZBROWSER_BACKENDS.join(", "))})),
                )
                    .into_response();
            }
        }
    };
    match res {
        Ok(val) => Json(val).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}


pub async fn api_browser_doctor(State(state): State<WebState>) -> Response {
    let report = state.runtime.browser.doctor_report().await;
    Json(report).into_response()
}

pub async fn api_browser_bookmarks_list(State(state): State<WebState>) -> Response {
    let list = state.runtime.browser.bookmarks_list("");
    Json(json!({ "ok": true, "bookmarks": list })).into_response()
}

#[derive(Deserialize)]
pub struct AddBookmarkReq {
    pub url: String,
    pub title: Option<String>,
    pub folder: Option<String>,
    #[serde(default)]
    pub tags: Vec<String>,
}

pub async fn api_browser_bookmarks_add(
    State(state): State<WebState>,
    Json(req): Json<AddBookmarkReq>,
) -> Response {
    match state.runtime.browser.bookmarks_add(
        &req.url,
        req.title.as_deref(),
        req.folder.as_deref(),
        req.tags,
    ) {
        Ok(bm) => Json(json!({ "ok": true, "bookmark": bm })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

pub async fn api_browser_bookmarks_delete(
    State(state): State<WebState>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Response {
    match state.runtime.browser.bookmarks_remove(&id) {
        Ok(removed) => Json(json!({ "ok": true, "removed": removed })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_browser_history_list(State(state): State<WebState>) -> Response {
    let list = state.runtime.browser.history_list("", 80);
    Json(json!({ "ok": true, "history": list })).into_response()
}

pub async fn api_browser_history_clear(State(state): State<WebState>) -> Response {
    match state.runtime.browser.history_clear() {
        Ok(cleared) => Json(json!({ "ok": true, "cleared": cleared })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_browser_logins_list(State(state): State<WebState>) -> Response {
    let list = state.runtime.browser.saved_logins_list("");
    Json(json!({ "ok": true, "logins": list })).into_response()
}

#[derive(Deserialize)]
pub struct SaveLoginReq {
    pub domain: String,
    pub username: String,
    pub password: String,
    pub label: Option<String>,
    pub remember_session: Option<bool>,
}

pub async fn api_browser_logins_save(
    State(state): State<WebState>,
    Json(req): Json<SaveLoginReq>,
) -> Response {
    match state.runtime.browser.saved_logins_save(
        &req.domain,
        &req.username,
        &req.password,
        req.label.as_deref(),
        req.remember_session.unwrap_or(true),
    ) {
        Ok(meta) => Json(json!({ "ok": true, "login": meta })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

pub async fn api_browser_logins_delete(
    State(state): State<WebState>,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Response {
    match state.runtime.browser.saved_logins_delete(&id) {
        Ok(removed) => Json(json!({ "ok": true, "removed": removed })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct BrowserInspectorQuery {
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn api_browser_inspector(
    State(state): State<WebState>,
    axum::extract::Query(q): axum::extract::Query<BrowserInspectorQuery>,
) -> Response {
    let limit = q
        .limit
        .unwrap_or(zenko_core::ZBROWSER_INSPECTOR_DEFAULT_LIMIT);
    let snap = state.runtime.browser.inspector_snapshot(limit).await;
    Json(snap).into_response()
}

pub async fn api_browser_screenshot(State(state): State<WebState>) -> Response {
    match state.runtime.browser.live_preview_screenshot().await {
        Ok(Some(payload)) => Json(json!({ "ok": true, "running": true, "preview": payload })).into_response(),
        Ok(None) => Json(json!({ "ok": true, "running": false, "preview": null })).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct BrowserTakeoverReq {
    pub paused: bool,
}

pub async fn api_browser_takeover(
    State(state): State<WebState>,
    Json(req): Json<BrowserTakeoverReq>,
) -> Response {
    match state.runtime.browser.set_human_takeover(req.paused).await {
        Ok(val) => Json(val).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct BrowserTabRefReq {
    pub tab: String,
}

pub async fn api_browser_tab_switch(
    State(state): State<WebState>,
    Json(req): Json<BrowserTabRefReq>,
) -> Response {
    match state
        .runtime
        .browser
        .switch_tab_if_running(req.tab.trim())
        .await
    {
        Ok(Some(tab)) => {
            let status = state.runtime.browser.status().await;
            Json(json!({ "ok": true, "running": true, "tab": tab, "status": status }))
                .into_response()
        }
        Ok(None) => Json(json!({ "ok": false, "running": false })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_browser_tab_close(
    State(state): State<WebState>,
    Json(req): Json<BrowserTabRefReq>,
) -> Response {
    let tab_opt = {
        let trimmed = req.tab.trim();
        match trimmed.is_empty() {
            true => None,
            false => Some(trimmed),
        }
    };
    match state.runtime.browser.close_tab_if_running(tab_opt).await {
        Ok(Some(tabs)) => {
            let status = state.runtime.browser.status().await;
            Json(json!({ "ok": true, "running": true, "tabs": tabs, "status": status }))
                .into_response()
        }
        Ok(None) => Json(json!({ "ok": false, "running": false })).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}
