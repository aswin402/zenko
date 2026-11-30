//! Unified multi-action `zbrowser` tool — dual-mode (Headless + GUI + Attach) native
//! Rust CDP browser controller with Dehydrated Semantic Trees, differential `ui_diff`,
//! Prune4Web filtering, batch `fill_form`, network/console ring buffers, and Set-of-Mark screenshots.

use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use zenko_browser::{BrowserManager, clamp_browser_chars};
use zenko_core::{
    BrowserAction, BrowserBackendKind, BrowserDisplayMode, HUB_SUBDIR_MEDIA_IMAGES,
    ResourceLockKey, Result, RiskLevel, TOOL_ZBROWSER, Tool, ToolAvailabilityContext,
    ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSet, ToolSpec, WebExtractFormat,
    ZBROWSER_ALL_ACTIONS, ZBROWSER_BACKENDS, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
    ZBROWSER_DISPLAY_MODES, ZCRAWL_EXTRACT_FORMATS, ZenkoError,
};

pub struct ZBrowserTool {
    manager: Arc<BrowserManager>,
}

impl ZBrowserTool {
    pub fn new(manager: Arc<BrowserManager>) -> Self {
        Self { manager }
    }
}

#[async_trait]
impl Tool for ZBrowserTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::Web
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Keyed(ResourceLockKey::Browser)
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Eager
    }

    fn is_available(&self, ctx: &ToolAvailabilityContext) -> bool {
        ctx.browser_enabled
    }

    fn spec(&self) -> ToolSpec {
        let mut props = serde_json::Map::new();
        for (k, v) in [
            ("action", json!({ "type": "string", "enum": ZBROWSER_ALL_ACTIONS, "description": "Browser operation to execute." })),
            ("url", json!({ "type": "string", "description": "HTTP/HTTPS URL for `open` or `navigate`." })),
            ("mode", json!({ "type": "string", "enum": ZBROWSER_DISPLAY_MODES, "description": "Display mode for `open` (`headless`, `gui`, `attach`)." })),
            ("backend", json!({ "type": "string", "enum": ZBROWSER_BACKENDS, "description": "Rendering engine override for `open` (`auto`, `cdp` Chromium, or `webkit` ultra-light Linux WebKit2GTK sidecar)." })),
            ("profile", json!({ "type": "string", "description": "Optional persistent profile slug (default `default`)." })),
            ("cdp_url", json!({ "type": "string", "description": "Optional CDP HTTP endpoint for `attach` mode (e.g. `http://127.0.0.1:9222`)." })),
            ("new_tab", json!({ "type": "boolean", "description": "Open URL in a new tab during `navigate`." })),
            ("tab", json!({ "type": "string", "description": "Tab index or targetId for `switch_tab` / `close_tab`." })),
            ("index", json!({ "type": "integer", "description": "Element index `[N]` from `tree` for `click`/`type`/`select`/`scroll`." })),
            ("selector", json!({ "type": "string", "description": "Optional CSS selector fallback." })),
            ("text", json!({ "type": "string", "description": "Text to type, match for `click`/`wait_for`, or search." })),
            ("label", json!({ "type": "string", "description": "Accessible label or select option label." })),
            ("value", json!({ "type": "string", "description": "Option value for `select`." })),
            ("fields", json!({ "type": "array", "description": "Batch fields for `fill_form`: `[{\"index\"|\"selector\"|\"label\", \"value\"}]`.", "items": { "type": "object" } })),
            ("clear", json!({ "type": "boolean", "description": "Clear input before typing (default true)." })),
            ("submit", json!({ "type": "boolean", "description": "Submit form / press Enter after `type` or `fill_form`." })),
            ("confirm_sensitive", json!({ "type": "boolean", "description": "Set true ONLY after explicit user confirmation for checkout/payment/delete actions." })),
            ("diff", json!({ "type": "boolean", "description": "Return only added/changed/removed elements in `tree`." })),
            ("query", json!({ "type": "string", "description": "Prune4Web keyword filter for `tree` or URL substring filter for `network`." })),
            ("role", json!({ "type": "string", "description": "ARIA/tag role filter for `tree` (e.g. `button`, `link`, `textbox`)." })),
            ("viewport_only", json!({ "type": "boolean", "description": "Restrict `tree` to elements inside the current viewport." })),
            ("direction", json!({ "type": "string", "enum": ["down", "up", "top", "bottom"], "description": "Scroll direction." })),
            ("amount", json!({ "type": "integer", "description": "Scroll distance in pixels." })),
            ("key", json!({ "type": "string", "description": "Key name for `press_key` (e.g. `Enter`, `Escape`, `Tab`, `ArrowDown`)." })),
            ("url_contains", json!({ "type": "string", "description": "URL substring condition for `wait_for`." })),
            ("network_idle", json!({ "type": "boolean", "description": "Wait until inflight fetch/XHR count reaches 0." })),
            ("gone", json!({ "type": "boolean", "description": "Invert `wait_for` to wait until element/text disappears." })),
            ("timeout_ms", json!({ "type": "integer", "description": "Timeout in milliseconds for `wait_for` (500..30000)." })),
            ("annotated", json!({ "type": "boolean", "description": "Overlay numbered `[0],[1]` Set-of-Mark badges on `screenshot`." })),
            ("full_page", json!({ "type": "boolean", "description": "Capture beyond viewport in `screenshot`." })),
            ("level", json!({ "type": "string", "enum": ["error", "warn", "log"], "description": "Console level filter." })),
            ("limit", json!({ "type": "integer", "description": "Max ring-buffer entries for `network`/`console`." })),
            ("expression", json!({ "type": "string", "description": "JavaScript expression for `eval_js`." })),
            ("format", json!({ "type": "string", "enum": ZCRAWL_EXTRACT_FORMATS, "description": "Extraction mode for `extract`: `markdown` (default), `structured` (live JSON-LD, OpenGraph, feeds, HTML tables), or `both`." })),
            ("max_chars", json!({ "type": "integer", "description": "Output char budget (800..24000, default 9000)." })),
            ("viewport_width", json!({ "type": "integer", "description": "Optional viewport width for `open`." })),
            ("viewport_height", json!({ "type": "integer", "description": "Optional viewport height for `open`." })),
        ] {
            props.insert(k.into(), v);
        }
        ToolSpec {
            name: TOOL_ZBROWSER.into(),
            description: "Unified native Rust agent browser (`headless`, `gui`, or `attach`; engines: `auto`, `cdp` Chromium, or `webkit` ultra-light native Linux WebKit2GTK sidecar; lazy-started & auto-hibernates to 0 MB when idle). Supports compact `[0],[1]` semantic DOM trees (`tree` with `diff`/`query`/`role`), live Markdown & structured JSON-LD/OpenGraph/table extraction (`extract`), framework-safe `click`/`type`/`fill_form`/`select`/`scroll`/`press_key` returning inline `ui_diff`, deterministic `wait_for`, multi-tab management, `network`/`console` ring buffers, Set-of-Mark `screenshot`, and live Headless<->GUI switching (`show`/`hide`) for human login/CAPTCHA handoff.".into(),
            parameters: json!({
                "type": "object",
                "properties": Value::Object(props),
                "required": ["action"]
            }),
            risk: RiskLevel::Moderate,
        }
    }

    async fn execute(
        &self,
        ctx: &ToolContext,
        args: Value,
        cancel: CancellationToken,
    ) -> Result<ToolOutput> {
        let raw_action = args
            .get("action")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `action` for `zbrowser`".into()))?;
        let action = BrowserAction::parse(raw_action).ok_or_else(|| {
            ZenkoError::Tool(format!(
                "invalid `zbrowser` action `{raw_action}` (valid: {})",
                ZBROWSER_ALL_ACTIONS.join(", ")
            ))
        })?;
        let max_chars = clamp_browser_chars(args.get("max_chars").and_then(Value::as_u64));

        let fut = self.dispatch_action(ctx, action, &args, max_chars);
        tokio::select! {
            _ = cancel.cancelled() => Err(ZenkoError::Cancelled),
            res = fut => res,
        }
    }
}

impl ZBrowserTool {
    async fn dispatch_action(
        &self,
        ctx: &ToolContext,
        action: BrowserAction,
        args: &Value,
        max_chars: usize,
    ) -> Result<ToolOutput> {
        match action {
            BrowserAction::Status => {
                let st = self.manager.status().await;
                let avail = match st.available_backends.is_empty() {
                    true => "none".to_string(),
                    false => st.available_backends.join(","),
                };
                let state_str = match st.running {
                    true => format!(
                        "running (backend={}, mode={}, profile={}, tabs={}, idle={}s/{}s, available=[{}])",
                        st.backend,
                        st.mode.as_str(),
                        st.profile,
                        st.tab_count,
                        st.idle_secs,
                        st.idle_timeout_secs,
                        avail
                    ),
                    false => format!(
                        "hibernated/0 MB RAM (backend={}, configured={}, default_mode={}, available=[{}], binary={})",
                        st.backend,
                        st.configured_backend,
                        st.mode.as_str(),
                        avail,
                        st.binary_path.as_deref().unwrap_or("not detected")
                    ),
                };
                let mut out = ToolOutput::ok(format!("ZBrowser Status: {state_str}"));
                out.metadata = serde_json::to_value(&st).ok();
                Ok(out)
            }
            BrowserAction::Open => {
                let mode = args
                    .get("mode")
                    .and_then(Value::as_str)
                    .and_then(BrowserDisplayMode::parse);
                let backend = args
                    .get("backend")
                    .and_then(Value::as_str)
                    .and_then(BrowserBackendKind::parse);
                let profile = args.get("profile").and_then(Value::as_str);
                let cdp_url = args.get("cdp_url").and_then(Value::as_str);
                let url = args.get("url").and_then(Value::as_str);
                let viewport = match (
                    args.get("viewport_width").and_then(Value::as_u64),
                    args.get("viewport_height").and_then(Value::as_u64),
                ) {
                    (Some(w), Some(h)) => Some((w as u32, h as u32)),
                    _ => None,
                };
                let st = self
                    .manager
                    .open(mode, backend, profile, cdp_url, viewport, url)
                    .await?;
                let mut out = ToolOutput::ok(format!(
                    "ZBrowser ready (backend={}, mode={}, profile={}, tabs={}, url={}).",
                    st.backend,
                    st.mode.as_str(),
                    st.profile,
                    st.tab_count,
                    st.active_url.as_deref().unwrap_or("about:blank")
                ));
                out.metadata = serde_json::to_value(&st).ok();
                Ok(out)
            }
            BrowserAction::Show => {
                let st = self.manager.set_mode(BrowserDisplayMode::Gui).await?;
                let mut out = ToolOutput::ok(format!(
                    "ZBrowser switched to visible GUI window (tabs={}, url={}). You can hand off login/CAPTCHA to the user with `ask_user`.",
                    st.tab_count,
                    st.active_url.as_deref().unwrap_or("about:blank")
                ));
                out.metadata = serde_json::to_value(&st).ok();
                Ok(out)
            }
            BrowserAction::Hide => {
                let st = self.manager.set_mode(BrowserDisplayMode::Headless).await?;
                let mut out = ToolOutput::ok(format!(
                    "ZBrowser switched to silent Headless mode (tabs={}, url={}).",
                    st.tab_count,
                    st.active_url.as_deref().unwrap_or("about:blank")
                ));
                out.metadata = serde_json::to_value(&st).ok();
                Ok(out)
            }
            BrowserAction::Navigate => {
                let url = args
                    .get("url")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`navigate` requires `url`".into()))?;
                let new_tab = args.get("new_tab").and_then(Value::as_bool).unwrap_or(false);
                let (final_url, title, tab) = self.manager.navigate(url, new_tab).await?;
                let tree = self
                    .manager
                    .call_bridge_method(
                        "tree",
                        json!({"diff": false, "maxChars": max_chars.min(4_500)}),
                        ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                    )
                    .await
                    .ok();
                let tree_text = tree
                    .as_ref()
                    .and_then(|v| v.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let mut out = ToolOutput::ok(format!(
                    "Navigated tab #{} -> {} ({})\n\n{}",
                    tab.index, final_url, title, tree_text
                ));
                out.metadata = Some(json!({"tab": tab, "url": final_url, "title": title}));
                Ok(out)
            }
            BrowserAction::Back => {
                let (u, t) = self.manager.back().await?;
                Ok(ToolOutput::ok(format!("Navigated back -> {u} ({t})")))
            }
            BrowserAction::Forward => {
                let (u, t) = self.manager.forward().await?;
                Ok(ToolOutput::ok(format!("Navigated forward -> {u} ({t})")))
            }
            BrowserAction::Reload => {
                let (u, t) = self.manager.reload().await?;
                Ok(ToolOutput::ok(format!("Reloaded -> {u} ({t})")))
            }
            BrowserAction::Tabs => {
                let tabs = self.manager.list_tabs().await?;
                let lines: Vec<String> = tabs
                    .iter()
                    .map(|t| {
                        let mark = match t.active {
                            true => "*",
                            false => " ",
                        };
                        format!("{mark} [{}] {} — {} (id={})", t.index, t.title, t.url, t.id)
                    })
                    .collect();
                let mut out = ToolOutput::ok(format!(
                    "Open Tabs ({}):\n{}",
                    tabs.len(),
                    lines.join("\n")
                ));
                out.metadata = serde_json::to_value(&tabs).ok();
                Ok(out)
            }
            BrowserAction::SwitchTab => {
                let tab_ref = args
                    .get("tab")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .or_else(|| args.get("tab").and_then(Value::as_u64).map(|n| n.to_string()))
                    .ok_or_else(|| ZenkoError::Tool("`switch_tab` requires `tab`".into()))?;
                let tab = self.manager.switch_tab(&tab_ref).await?;
                let mut out = ToolOutput::ok(format!(
                    "Switched to tab [{}] {} ({})",
                    tab.index, tab.title, tab.url
                ));
                out.metadata = serde_json::to_value(&tab).ok();
                Ok(out)
            }
            BrowserAction::CloseTab => {
                let tab_ref = args
                    .get("tab")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .or_else(|| args.get("tab").and_then(Value::as_u64).map(|n| n.to_string()));
                let remaining = self.manager.close_tab(tab_ref.as_deref()).await?;
                Ok(ToolOutput::ok(format!(
                    "Closed tab. Remaining open tabs: {}.",
                    remaining.len()
                )))
            }
            BrowserAction::Tree => {
                let payload = json!({
                    "diff": args.get("diff").and_then(Value::as_bool).unwrap_or(false),
                    "query": args.get("query").and_then(Value::as_str).unwrap_or(""),
                    "role": args.get("role").and_then(Value::as_str).unwrap_or(""),
                    "viewportOnly": args.get("viewport_only").and_then(Value::as_bool).unwrap_or(false),
                    "maxChars": max_chars,
                });
                let val = self
                    .manager
                    .call_bridge_method("tree", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS)
                    .await?;
                let text = val
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("(empty semantic tree)")
                    .to_string();
                let mut out = ToolOutput::ok(text);
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::Extract => {
                let fmt = args
                    .get("format")
                    .and_then(Value::as_str)
                    .and_then(WebExtractFormat::parse)
                    .unwrap_or_default();
                let mut structured_val = Value::Null;
                let mut structured_text = String::new();
                if matches!(fmt, WebExtractFormat::Structured | WebExtractFormat::Both) {
                    structured_val = self
                        .manager
                        .call_bridge_method(
                            "extractStructured",
                            json!({}),
                            ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                        )
                        .await?;
                    structured_text = serde_json::to_string_pretty(&structured_val)
                        .unwrap_or_else(|_| "{}".into());
                }
                if fmt == WebExtractFormat::Structured {
                    if structured_text.len() > max_chars {
                        let cut = structured_text.floor_char_boundary(max_chars.saturating_sub(24));
                        structured_text.truncate(cut);
                        structured_text.push_str("\n…[truncated at max_chars]");
                    }
                    let mut out = ToolOutput::ok(structured_text);
                    out.metadata = Some(structured_val);
                    return Ok(out);
                }
                let payload = json!({
                    "selector": args.get("selector").and_then(Value::as_str),
                    "maxChars": max_chars,
                });
                let val = self
                    .manager
                    .call_bridge_method("extract", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS)
                    .await?;
                let url = val.get("url").and_then(Value::as_str).unwrap_or("");
                let title = val.get("title").and_then(Value::as_str).unwrap_or("");
                let md = val.get("markdown").and_then(Value::as_str).unwrap_or("");
                let mut combined = match fmt {
                    WebExtractFormat::Both => format!(
                        "# {title}\nURL: {url}\n\n## Structured Data\n```json\n{structured_text}\n```\n\n## Page Content\n{md}"
                    ),
                    _ => format!("# {title}\nURL: {url}\n\n{md}"),
                };
                if combined.len() > max_chars {
                    let cut = combined.floor_char_boundary(max_chars.saturating_sub(24));
                    combined.truncate(cut);
                    combined.push_str("\n…[truncated at max_chars]");
                }
                let mut out = ToolOutput::ok(combined);
                out.metadata = Some(match fmt {
                    WebExtractFormat::Both => json!({"extract": val, "structured": structured_val}),
                    _ => val,
                });
                Ok(out)
            }
            BrowserAction::Click => {
                let confirm = args
                    .get("confirm_sensitive")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !confirm
                    && let Some(txt) = args.get("text").or_else(|| args.get("label")).and_then(Value::as_str)
                    && BrowserManager::looks_sensitive_action(txt)
                {
                    return Ok(ToolOutput::err(format!(
                        "Blocked potentially irreversible click target `{txt}` — ask the user for confirmation via `ask_user` first, then retry with `confirm_sensitive: true`."
                    )));
                }
                let payload = json!({
                    "index": args.get("index").and_then(Value::as_u64),
                    "selector": args.get("selector").and_then(Value::as_str),
                    "text": args.get("text").or_else(|| args.get("label")).and_then(Value::as_str),
                });
                let val = self
                    .manager
                    .call_bridge_method("click", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS)
                    .await?;
                Ok(format_action_receipt("Click", val))
            }
            BrowserAction::Type => {
                let text = args
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`type` requires `text`".into()))?;
                let payload = json!({
                    "index": args.get("index").and_then(Value::as_u64),
                    "selector": args.get("selector").and_then(Value::as_str),
                    "label": args.get("label").and_then(Value::as_str),
                    "text": text,
                    "clear": args.get("clear").and_then(Value::as_bool).unwrap_or(true),
                    "submit": args.get("submit").and_then(Value::as_bool).unwrap_or(false),
                });
                let val = self
                    .manager
                    .call_bridge_method("type", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS)
                    .await?;
                Ok(format_action_receipt("Type", val))
            }
            BrowserAction::FillForm => {
                let fields = args
                    .get("fields")
                    .and_then(Value::as_array)
                    .ok_or_else(|| ZenkoError::Tool("`fill_form` requires `fields` array".into()))?;
                let payload = json!({
                    "fields": fields,
                    "submit": args.get("submit").and_then(Value::as_bool).unwrap_or(false),
                });
                let val = self
                    .manager
                    .call_bridge_method("fillForm", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS)
                    .await?;
                Ok(format_action_receipt("FillForm", val))
            }
            BrowserAction::Select => {
                let payload = json!({
                    "index": args.get("index").and_then(Value::as_u64),
                    "selector": args.get("selector").and_then(Value::as_str),
                    "value": args.get("value").and_then(Value::as_str),
                    "label": args.get("label").and_then(Value::as_str),
                });
                let val = self
                    .manager
                    .call_bridge_method("select", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS)
                    .await?;
                Ok(format_action_receipt("Select", val))
            }
            BrowserAction::Scroll => {
                let payload = json!({
                    "direction": args.get("direction").and_then(Value::as_str).unwrap_or("down"),
                    "amount": args.get("amount").and_then(Value::as_u64),
                    "index": args.get("index").and_then(Value::as_u64),
                    "selector": args.get("selector").and_then(Value::as_str),
                });
                let val = self
                    .manager
                    .call_bridge_method("scroll", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS)
                    .await?;
                Ok(format_action_receipt("Scroll", val))
            }
            BrowserAction::PressKey => {
                let key = args
                    .get("key")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`press_key` requires `key`".into()))?;
                let diff = self.manager.press_key(key, 0).await?;
                let diff_txt = diff
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("(no diff)");
                let mut out = ToolOutput::ok(format!("Pressed `{key}`.\n\n{diff_txt}"));
                out.metadata = Some(diff);
                Ok(out)
            }
            BrowserAction::WaitFor => {
                let timeout_ms = args
                    .get("timeout_ms")
                    .and_then(Value::as_u64)
                    .unwrap_or(10_000)
                    .clamp(500, 30_000);
                let payload = json!({
                    "text": args.get("text").and_then(Value::as_str),
                    "selector": args.get("selector").and_then(Value::as_str),
                    "urlContains": args.get("url_contains").and_then(Value::as_str),
                    "networkIdle": args.get("network_idle").and_then(Value::as_bool).unwrap_or(false),
                    "gone": args.get("gone").and_then(Value::as_bool).unwrap_or(false),
                    "timeoutMs": timeout_ms,
                });
                let val = self
                    .manager
                    .call_bridge_method("waitFor", payload, (timeout_ms / 1000) + 5)
                    .await?;
                let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(false);
                let ms = val.get("waited_ms").and_then(Value::as_u64).unwrap_or(0);
                let url = val.get("url").and_then(Value::as_str).unwrap_or("");
                let mut out = match ok {
                    true => ToolOutput::ok(format!("Condition met in {ms}ms (url={url}).")),
                    false => ToolOutput::err(format!("Condition timed out after {ms}ms (url={url}).")),
                };
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::Network => {
                let payload = json!({
                    "limit": args.get("limit").and_then(Value::as_u64).unwrap_or(25),
                    "filter": args.get("query").and_then(Value::as_str).unwrap_or(""),
                    "clear": args.get("clear").and_then(Value::as_bool).unwrap_or(false),
                });
                let val = self
                    .manager
                    .call_bridge_method("network", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS)
                    .await?;
                let entries = val
                    .get("entries")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if entries.is_empty() {
                    return Ok(ToolOutput::ok("No captured fetch/XHR requests yet."));
                }
                let lines: Vec<String> = entries
                    .iter()
                    .map(|e| {
                        let method = e.get("method").and_then(Value::as_str).unwrap_or("GET");
                        let status = e.get("status").and_then(Value::as_u64).unwrap_or(0);
                        let ms = e.get("ms").and_then(Value::as_u64).unwrap_or(0);
                        let url = e.get("url").and_then(Value::as_str).unwrap_or("");
                        let prev = e.get("preview").and_then(Value::as_str).unwrap_or("");
                        match prev.is_empty() {
                            true => format!("- {method} {status} ({ms}ms) {url}"),
                            false => format!("- {method} {status} ({ms}ms) {url}\n  preview: {prev}"),
                        }
                    })
                    .collect();
                let mut text = format!("Network Ring ({} shown):\n{}", lines.len(), lines.join("\n"));
                if text.len() > max_chars {
                    let cut = text.floor_char_boundary(max_chars.saturating_sub(1));
                    text.truncate(cut);
                    text.push('…');
                }
                let mut out = ToolOutput::ok(text);
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::Console => {
                let payload = json!({
                    "limit": args.get("limit").and_then(Value::as_u64).unwrap_or(25),
                    "level": args.get("level").and_then(Value::as_str).unwrap_or(""),
                    "clear": args.get("clear").and_then(Value::as_bool).unwrap_or(false),
                });
                let val = self
                    .manager
                    .call_bridge_method("console", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS)
                    .await?;
                let entries = val
                    .get("entries")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if entries.is_empty() {
                    return Ok(ToolOutput::ok("No captured console logs or errors."));
                }
                let lines: Vec<String> = entries
                    .iter()
                    .map(|e| {
                        let lvl = e.get("level").and_then(Value::as_str).unwrap_or("log");
                        let txt = e.get("text").and_then(Value::as_str).unwrap_or("");
                        format!("[{lvl}] {txt}")
                    })
                    .collect();
                let mut out = ToolOutput::ok(format!("Console Ring ({}):\n{}", lines.len(), lines.join("\n")));
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::Screenshot => {
                let annotated = args.get("annotated").and_then(Value::as_bool).unwrap_or(false);
                let full_page = args.get("full_page").and_then(Value::as_bool).unwrap_or(false);
                let (png, url, title) = self.manager.screenshot(annotated, full_page).await?;
                let dir = ctx.hub_dir.join(HUB_SUBDIR_MEDIA_IMAGES);
                std::fs::create_dir_all(&dir)?;
                let filename = format!("zbrowser_{}.png", Utc::now().format("%Y%m%dT%H%M%S%.3fZ"));
                let file_path = dir.join(&filename);
                std::fs::write(&file_path, &png)?;
                let hub_ref = format!("hub:{HUB_SUBDIR_MEDIA_IMAGES}/{filename}");
                let mut out = ToolOutput::ok(format!(
                    "Captured {} screenshot ({} bytes) -> `{}` ({})\nURL: {} ({})",
                    match annotated {
                        true => "annotated Set-of-Mark",
                        false => "clean",
                    },
                    png.len(),
                    hub_ref,
                    file_path.display(),
                    url,
                    title
                ));
                out.metadata = Some(json!({
                    "path": file_path.display().to_string(),
                    "hub_path": hub_ref,
                    "bytes": png.len(),
                    "annotated": annotated,
                    "url": url,
                    "title": title,
                }));
                Ok(out)
            }
            BrowserAction::EvalJs => {
                let expr = args
                    .get("expression")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`eval_js` requires `expression`".into()))?;
                let val = self.manager.eval_js(expr).await?;
                let mut rendered = serde_json::to_string_pretty(&val).unwrap_or_else(|_| "null".into());
                if rendered.len() > max_chars {
                    let cut = rendered.floor_char_boundary(max_chars.saturating_sub(1));
                    rendered.truncate(cut);
                    rendered.push('…');
                }
                let mut out = ToolOutput::ok(rendered);
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::Close => {
                let closed = self.manager.close().await?;
                Ok(ToolOutput::ok(match closed {
                    true => "ZBrowser closed and reclaimed to 0 MB RAM.",
                    false => "ZBrowser was already hibernated (0 MB RAM).",
                }))
            }
        }
    }
}

fn format_action_receipt(label: &str, val: Value) -> ToolOutput {
    let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(true);
    if !ok {
        let err = val
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("browser action failed");
        let mut out = ToolOutput::err(format!("{label} failed: {err}"));
        out.metadata = Some(val);
        return out;
    }
    let ui_diff = val.get("ui_diff").and_then(Value::as_str).unwrap_or("");
    let url = val.get("url").and_then(Value::as_str).unwrap_or("");
    let navigated = val
        .get("navigated")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let summary = match (navigated, ui_diff.is_empty()) {
        (true, true) => format!("{label} triggered navigation -> {url}."),
        (true, false) => format!("{label} triggered navigation -> {url}.\n\n{ui_diff}"),
        (false, true) => format!("{label} succeeded (url={url})."),
        (false, false) => format!("{label} succeeded.\n\n{ui_diff}"),
    };
    let mut out = ToolOutput::ok(summary);
    out.metadata = Some(val);
    out
}
