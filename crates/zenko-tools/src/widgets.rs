//! Native AI Agent tool (`widget_tool`) for creating, installing, configuring, and managing
//! live generative widgets inside Zenko's Right Widget Sidebar (`ZWidgets`).

use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    Result, RiskLevel, SecretVault, TOOL_WIDGETS, Tool, ToolConcurrency, ToolContext, ToolExposure,
    ToolOutput, ToolSet, ToolSpec, WIDGET_CATALOG, WidgetCreatedBy, WidgetDataSource, WidgetKind,
    WidgetManifest, WidgetRenderer, WidgetSecretRequirement, WidgetSize, WidgetStore, ZenkoError,
    build_catalog_widget, find_widget_catalog_entry, normalize_widget_secret_key,
    validate_widget_id, widget_vault_storage_key,
};

/// Lets Zenko's AI agent install catalog widgets, build brand-new custom generative widgets
/// (declarative KPI/chart cards or sandboxed interactive HTML/SVG/JS widgets), connect live
/// HTTP JSON or local OS data sources, and request missing API keys cleanly via Zenko's Vault.
pub struct WidgetTool {
    vault: Option<Arc<SecretVault>>,
}

impl WidgetTool {
    pub fn new() -> Self {
        Self { vault: None }
    }

    pub fn with_vault(mut self, vault: Arc<SecretVault>) -> Self {
        self.vault = Some(vault);
        self
    }

    fn missing_secrets(&self, reqs: &[WidgetSecretRequirement]) -> Vec<WidgetSecretRequirement> {
        let Some(ref vault) = self.vault else {
            return reqs.to_vec();
        };
        reqs.iter()
            .filter(|req| {
                !widget_vault_storage_key(&req.key)
                    .ok()
                    .and_then(|k| vault.has(&k).ok())
                    .unwrap_or(false)
            })
            .cloned()
            .collect()
    }
}

impl Default for WidgetTool {
    fn default() -> Self {
        Self::new()
    }
}

fn parse_widget_kind(raw: Option<&str>) -> WidgetKind {
    match raw.map(str::trim).unwrap_or("generative") {
        "weather" => WidgetKind::Weather,
        "stocks" => WidgetKind::Stocks,
        "focus_clock" => WidgetKind::FocusClock,
        "music_player" => WidgetKind::MusicPlayer,
        "system_pulse" => WidgetKind::SystemPulse,
        "quick_notes" => WidgetKind::QuickNotes,
        "custom" => WidgetKind::Custom,
        _ => WidgetKind::Generative,
    }
}

fn parse_widget_size(raw: Option<&str>) -> WidgetSize {
    match raw.map(str::trim).unwrap_or("standard") {
        "compact" | "sm" => WidgetSize::Compact,
        "expanded" | "lg" => WidgetSize::Expanded,
        _ => WidgetSize::Standard,
    }
}

fn parse_widget_renderer(raw: Option<&str>, has_html: bool) -> WidgetRenderer {
    match raw.map(str::trim) {
        Some("builtin") => WidgetRenderer::Builtin,
        Some("sandbox_html") => WidgetRenderer::SandboxHtml,
        Some("declarative") => WidgetRenderer::Declarative,
        _ => match has_html {
            true => WidgetRenderer::SandboxHtml,
            false => WidgetRenderer::Declarative,
        },
    }
}

fn parse_data_source(raw: Option<&Value>, kind: WidgetKind) -> Result<WidgetDataSource> {
    let Some(val) = raw else {
        return Ok(match kind {
            WidgetKind::Weather
            | WidgetKind::Stocks
            | WidgetKind::MusicPlayer
            | WidgetKind::SystemPulse => WidgetDataSource::Builtin,
            _ => WidgetDataSource::Static,
        });
    };
    let ds_type = val
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("static");
    match ds_type {
        "builtin" => Ok(WidgetDataSource::Builtin),
        "static" => Ok(WidgetDataSource::Static),
        "http_json" => {
            let url = val
                .get("url")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|u| !u.is_empty())
                .ok_or_else(|| ZenkoError::Tool("http_json data_source requires `url`".into()))?
                .to_string();
            let method = val
                .get("method")
                .and_then(Value::as_str)
                .unwrap_or("GET")
                .to_string();
            let mut headers = BTreeMap::new();
            if let Some(map) = val.get("headers").and_then(Value::as_object) {
                for (k, v) in map {
                    if let Some(s) = v.as_str() {
                        headers.insert(k.clone(), s.to_string());
                    }
                }
            }
            let body = val.get("body").and_then(Value::as_str).map(String::from);
            let json_path = val
                .get("json_path")
                .and_then(Value::as_str)
                .map(String::from);
            Ok(WidgetDataSource::HttpJson {
                url,
                method,
                headers,
                body,
                json_path,
            })
        }
        "local_command" => {
            let program = val
                .get("program")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .ok_or_else(|| {
                    ZenkoError::Tool("local_command data_source requires `program`".into())
                })?
                .to_string();
            let args = val
                .get("args")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(String::from)
                        .collect()
                })
                .unwrap_or_default();
            Ok(WidgetDataSource::LocalCommand { program, args })
        }
        other => Err(ZenkoError::Tool(format!(
            "unsupported data_source type `{other}` (use builtin, static, http_json, or local_command)"
        ))),
    }
}

fn parse_required_secrets(raw: Option<&Value>) -> Result<Vec<WidgetSecretRequirement>> {
    let Some(arr) = raw.and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let key = item
            .get("key")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("required_secrets item missing `key`".into()))?;
        let clean_key = normalize_widget_secret_key(key)?;
        let label = item
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or(&clean_key)
            .to_string();
        let description = item
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let docs_url = item
            .get("docs_url")
            .and_then(Value::as_str)
            .map(String::from);
        out.push(WidgetSecretRequirement {
            key: clean_key,
            label,
            description,
            docs_url,
        });
    }
    Ok(out)
}

#[async_trait]
impl Tool for WidgetTool {
    fn spec(&self) -> ToolSpec {
        let mut props = serde_json::Map::new();
        props.insert(
            "action".into(),
            json!({
                "type": "string",
                "enum": ["list", "install_catalog", "create", "upsert", "configure", "set_secret", "remove"],
                "description": "Operation: `list` installed & catalog widgets; `install_catalog` installs a built-in widget (`weather`, `stocks`, `focus_clock`, `music_player`, `system_pulse`, `quick_notes`); `create`/`upsert` installs a custom generative widget (declarative KPI/chart layout or sandboxed interactive HTML/SVG/JS widget inheriting Zenko's live 60/30/10 CSS tokens); `configure` patches config/size/state; `set_secret` stores a user-supplied API key into Zenko's encrypted Vault; `remove` deletes a widget."
            }),
        );
        props.insert(
            "catalog_id".into(),
            json!({
                "type": "string",
                "enum": ["weather", "stocks", "focus_clock", "music_player", "system_pulse", "quick_notes"],
                "description": "Built-in widget ID for `install_catalog`."
            }),
        );
        props.insert(
            "id".into(),
            json!({
                "type": "string",
                "description": "Widget identifier (lowercase alphanumerics, `_`, `-`, e.g. `spotify_deck` or `github_prs`)."
            }),
        );
        props.insert(
            "title".into(),
            json!({ "type": "string", "description": "Display title shown in the Right Widget Sidebar card header." }),
        );
        props.insert(
            "subtitle".into(),
            json!({ "type": "string", "description": "Short subtitle shown beneath the title." }),
        );
        props.insert(
            "icon".into(),
            json!({ "type": "string", "description": "Icon glyph key (`sparkles`, `music`, `cloud_sun`, `trending_up`, `timer`, `activity`, `sticky_note`, `globe`, `terminal`, `cpu`, `bell`, `code`)." }),
        );
        props.insert(
            "renderer".into(),
            json!({
                "type": "string",
                "enum": ["declarative", "sandbox_html", "builtin"],
                "description": "`declarative` renders structured KPI/sparkline/bar/row specs; `sandbox_html` renders custom animated HTML/CSS/SVG/JS inside a themed sandboxed iframe (uses `var(--bg)`, `var(--surface)`, `var(--card)`, `var(--border)`, `var(--fg)`, `var(--muted)`, `var(--accent)`, `window.__ZENKO_WIDGET_DATA__`)."
            }),
        );
        props.insert(
            "size".into(),
            json!({ "type": "string", "enum": ["compact", "standard", "expanded"] }),
        );
        props.insert(
            "refresh_secs".into(),
            json!({ "type": "integer", "description": "Auto-refresh interval in seconds (0 disables polling; min 15)." }),
        );
        props.insert(
            "config".into(),
            json!({ "type": "object", "description": "Widget configuration JSON (e.g. `{\"city\": \"Tokyo\"}` or `{\"symbols\": [\"NVDA\", \"TSLA\"]}`)." }),
        );
        props.insert(
            "data_source".into(),
            json!({
                "type": "object",
                "description": "Live backend data source: `{\"type\": \"http_json\", \"url\": \"https://...\", \"headers\": {\"Authorization\": \"Bearer {{secret:my_key}}\"}, \"json_path\": \"data\"}` or `{\"type\": \"local_command\", \"program\": \"playerctl\", \"args\": [\"status\"]}` or `{\"type\": \"static\"}`."
            }),
        );
        props.insert(
            "required_secrets".into(),
            json!({
                "type": "array",
                "description": "API keys/tokens needed by this widget (stored encrypted in Zenko Vault). Each item: `{\"key\": \"api_key_name\", \"label\": \"Service API Key\", \"description\": \"...\", \"docs_url\": \"https://...\"}`.",
                "items": { "type": "object" }
            }),
        );
        props.insert(
            "declarative_spec".into(),
            json!({
                "type": "object",
                "description": "For `declarative` renderer: `{ \"headline\": \"...\", \"badge\": \"...\", \"metrics\": [{\"label\":\"..\",\"value\":\"..\",\"delta\":\"..\"}], \"sparkline\": [1,2,3], \"bars\": [{\"label\":\"..\",\"pct\":72}], \"rows\": [{\"title\":\"..\",\"meta\":\"..\"}] }`."
            }),
        );
        props.insert(
            "html_template".into(),
            json!({
                "type": "string",
                "description": "For `sandbox_html` renderer: self-contained HTML/CSS/SVG/JS widget fragment styled strictly with Zenko CSS variables (`var(--bg)`, `var(--surface)`, `var(--card)`, `var(--border)`, `var(--fg)`, `var(--muted)`, `var(--accent)`)."
            }),
        );
        props.insert(
            "secret_key".into(),
            json!({ "type": "string", "description": "Logical secret key name for `set_secret`." }),
        );
        props.insert(
            "secret_value".into(),
            json!({ "type": "string", "description": "Secret value to store encrypted in Zenko Vault for `set_secret`." }),
        );

        ToolSpec {
            name: TOOL_WIDGETS.into(),
            description: "Install, build, configure, and manage live animated widgets inside Zenko's Right Widget Sidebar (Weather, Stocks, Focus Clock, Music Player, System Pulse, Scratchpad, or brand-new custom generative widgets with live APIs/local commands and encrypted Vault API keys). Always call this when the user asks to add, create, customize, or remove a sidebar widget; if required API keys are missing from Vault, ask the user cleanly via `ask_user` or direct them to the inline encrypted Vault card.".into(),
            parameters: json!({
                "type": "object",
                "properties": Value::Object(props),
                "required": ["action"]
            }),
            risk: RiskLevel::Moderate,
        }
    }

    fn toolset(&self) -> ToolSet {
        ToolSet::Memory
    }

    fn is_available(&self, ctx: &zenko_core::ToolAvailabilityContext) -> bool {
        !ctx.is_subagent
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Global
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match args.get("action").and_then(Value::as_str) {
            Some("list") => ToolConcurrency::Shared,
            _ => ToolConcurrency::Global,
        }
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        _cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let store = WidgetStore::new(&ctx.data_dir);
        let action = args
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `action`".into()))?;

        match action {
            "list" => {
                let widgets = store.load_or_seed()?;
                let summary: Vec<Value> = widgets
                    .iter()
                    .map(|w| {
                        let missing = self.missing_secrets(&w.required_secrets);
                        json!({
                            "id": w.id,
                            "title": w.title,
                            "subtitle": w.subtitle,
                            "kind": w.kind,
                            "renderer": w.renderer,
                            "size": w.size,
                            "needs_setup": !missing.is_empty(),
                            "missing_secrets": missing,
                        })
                    })
                    .collect();
                Ok(ToolOutput::ok(
                    serde_json::to_string_pretty(&json!({
                        "installed": summary,
                        "catalog": WIDGET_CATALOG,
                    }))
                    .unwrap_or_default(),
                ))
            }
            "install_catalog" => {
                let cat_id = args
                    .get("catalog_id")
                    .or_else(|| args.get("id"))
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        ZenkoError::Tool("`install_catalog` requires `catalog_id`".into())
                    })?;
                let entry = find_widget_catalog_entry(cat_id).ok_or_else(|| {
                    ZenkoError::Tool(format!("unknown catalog widget `{cat_id}`"))
                })?;
                let mut manifest =
                    build_catalog_widget(entry, 0, args.get("config").cloned());
                manifest.created_by = WidgetCreatedBy::Agent;
                if let Some(title) = args.get("title").and_then(Value::as_str) {
                    manifest.title = title.to_string();
                }
                if let Some(size) = args.get("size").and_then(Value::as_str) {
                    manifest.size = parse_widget_size(Some(size));
                }
                let saved = store.upsert(manifest)?;
                Ok(ToolOutput::ok(
                    serde_json::to_string_pretty(&json!({
                        "status": "installed",
                        "widget_id": saved.id,
                        "title": saved.title,
                        "open_right_sidebar": true,
                    }))
                    .unwrap_or_default(),
                ))
            }
            "create" | "upsert" => {
                let id_raw = args
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`create` requires `id`".into()))?;
                let id = validate_widget_id(id_raw)?;
                let title = args
                    .get("title")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`create` requires `title`".into()))?
                    .to_string();
                let html_template = args
                    .get("html_template")
                    .and_then(Value::as_str)
                    .map(String::from);
                let kind = parse_widget_kind(args.get("kind").and_then(Value::as_str));
                let renderer = parse_widget_renderer(
                    args.get("renderer").and_then(Value::as_str),
                    html_template.is_some(),
                );
                let data_source = parse_data_source(args.get("data_source"), kind)?;
                let required_secrets = parse_required_secrets(args.get("required_secrets"))?;
                let missing = self.missing_secrets(&required_secrets);
                let now = Utc::now();

                let manifest = WidgetManifest {
                    id,
                    title,
                    subtitle: args
                        .get("subtitle")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                    icon: args
                        .get("icon")
                        .and_then(Value::as_str)
                        .unwrap_or("sparkles")
                        .to_string(),
                    kind,
                    renderer,
                    size: parse_widget_size(args.get("size").and_then(Value::as_str)),
                    refresh_secs: args
                        .get("refresh_secs")
                        .and_then(Value::as_u64)
                        .map(|n| n as u32)
                        .unwrap_or(300),
                    enabled: true,
                    pinned: args.get("pinned").and_then(Value::as_bool).unwrap_or(false),
                    order: 0,
                    config: args.get("config").cloned().unwrap_or_else(|| json!({})),
                    data_source,
                    required_secrets,
                    declarative_spec: args.get("declarative_spec").cloned(),
                    html_template,
                    state: args.get("state").cloned().unwrap_or_else(|| json!({})),
                    cached_data: args.get("initial_data").cloned(),
                    last_refreshed_at: None,
                    last_error: None,
                    created_by: WidgetCreatedBy::Agent,
                    created_at: now,
                    updated_at: now,
                };

                let saved = store.upsert(manifest)?;
                Ok(ToolOutput::ok(
                    serde_json::to_string_pretty(&json!({
                        "status": if missing.is_empty() { "installed" } else { "installed_needs_secrets" },
                        "widget_id": saved.id,
                        "title": saved.title,
                        "renderer": saved.renderer,
                        "needs_setup": !missing.is_empty(),
                        "missing_secrets": missing,
                        "open_right_sidebar": true,
                        "next_step": if missing.is_empty() {
                            "Widget is live in the Right Widget Sidebar."
                        } else {
                            "Ask the user for the missing secret(s) via `ask_user` (or tell them they can paste it directly into the encrypted Vault prompt on the widget card in the Right Widget Sidebar), then call `widget_tool` with `action: \"set_secret\"` if provided."
                        }
                    }))
                    .unwrap_or_default(),
                ))
            }
            "configure" => {
                let id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`configure` requires `id`".into()))?;
                let mut widget = store.get(id)?.ok_or_else(|| {
                    ZenkoError::Tool(format!("widget `{id}` is not installed"))
                })?;
                if let Some(title) = args.get("title").and_then(Value::as_str) {
                    widget.title = title.to_string();
                }
                if let Some(subtitle) = args.get("subtitle").and_then(Value::as_str) {
                    widget.subtitle = subtitle.to_string();
                }
                if let Some(size) = args.get("size").and_then(Value::as_str) {
                    widget.size = parse_widget_size(Some(size));
                }
                if let Some(pinned) = args.get("pinned").and_then(Value::as_bool) {
                    widget.pinned = pinned;
                }
                if let Some(cfg) = args.get("config").and_then(Value::as_object) {
                    if !widget.config.is_object() {
                        widget.config = json!({});
                    }
                    if let Some(dst) = widget.config.as_object_mut() {
                        for (k, v) in cfg {
                            dst.insert(k.clone(), v.clone());
                        }
                    }
                }
                if let Some(spec) = args.get("declarative_spec") {
                    widget.declarative_spec = Some(spec.clone());
                }
                if let Some(html) = args.get("html_template").and_then(Value::as_str) {
                    widget.html_template = Some(html.to_string());
                }
                let saved = store.upsert(widget)?;
                Ok(ToolOutput::ok(
                    serde_json::to_string_pretty(&json!({
                        "status": "updated",
                        "widget_id": saved.id,
                        "open_right_sidebar": true,
                    }))
                    .unwrap_or_default(),
                ))
            }
            "set_secret" => {
                let vault = self.vault.as_ref().ok_or_else(|| {
                    ZenkoError::Tool("SecretVault is not available in this context".into())
                })?;
                let key = args
                    .get("secret_key")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`set_secret` requires `secret_key`".into()))?;
                let val = args
                    .get("secret_value")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZenkoError::Tool("`set_secret` requires non-empty `secret_value`".into())
                    })?;
                let storage_key = widget_vault_storage_key(key)?;
                vault.set(&storage_key, val)?;
                Ok(ToolOutput::ok(
                    serde_json::to_string_pretty(&json!({
                        "status": "secret_saved",
                        "secret_key": normalize_widget_secret_key(key)?,
                        "open_right_sidebar": true,
                    }))
                    .unwrap_or_default(),
                ))
            }
            "remove" => {
                let id = args
                    .get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`remove` requires `id`".into()))?;
                let removed = store.remove(id)?;
                Ok(ToolOutput::ok(
                    serde_json::to_string_pretty(&json!({
                        "status": if removed { "removed" } else { "not_found" },
                        "widget_id": id,
                    }))
                    .unwrap_or_default(),
                ))
            }
            other => Err(ZenkoError::Tool(format!(
                "unsupported widget_tool action `{other}`"
            ))),
        }
    }
}
