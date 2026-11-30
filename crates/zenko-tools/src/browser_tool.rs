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
    BrowserAction, BrowserBackendKind, BrowserDisplayMode, BrowserEmulateSpec,
    HUB_SUBDIR_ARTIFACTS, HUB_SUBDIR_ARTIFACTS_TRACES, HUB_SUBDIR_MEDIA_IMAGES, ResourceLockKey,
    Result, RiskLevel, TOOL_ZBROWSER, Tool, ToolAvailabilityContext, ToolConcurrency, ToolContext,
    ToolExposure, ToolOutput, ToolSet, ToolSpec, WebExtractFormat, ZBROWSER_ALL_ACTIONS,
    ZBROWSER_AUDIT_MAX_FINDINGS, ZBROWSER_BACKENDS, ZBROWSER_COLOR_SCHEMES, ZBROWSER_COOKIE_OPS,
    ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS, ZBROWSER_DIALOG_OPS, ZBROWSER_DIFF_OPS,
    ZBROWSER_DISPLAY_MODES, ZBROWSER_EMULATE_DEVICES, ZBROWSER_FRAME_OPS, ZBROWSER_MOUSE_BUTTONS,
    ZBROWSER_PIXEL_DIFF_DEFAULT_TOLERANCE, ZBROWSER_ROUTE_OPS, ZBROWSER_STATE_OPS,
    ZBROWSER_VISION_MAX_IMAGE_BYTES, ZBROWSER_WAIT_MS_MAX, ZBROWSER_WAIT_MS_MIN,
    ZBROWSER_WCAG_AA_LARGE_RATIO, ZBROWSER_WCAG_AA_NORMAL_RATIO, ZCRAWL_EXTRACT_FORMATS,
    ZCRAWL_VIRTUAL_SCROLL_DEFAULT_STEPS, ZCRAWL_VIRTUAL_SCROLL_MAX_STEPS, ZenkoError,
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
            ("action", json!({ "type": "string", "enum": ZBROWSER_ALL_ACTIONS, "description": "Operation to execute." })),
            ("url", json!({ "type": "string", "description": "HTTP(S) URL for open/navigate." })),
            ("mode", json!({ "type": "string", "enum": ZBROWSER_DISPLAY_MODES, "description": "Launch mode: headless|gui|attach." })),
            ("backend", json!({ "type": "string", "enum": ZBROWSER_BACKENDS, "description": "Engine override (default auto follows priority order)." })),
            ("profile", json!({ "type": "string", "description": "Persistent profile slug." })),
            ("workspace", json!({ "type": "string", "description": "Tab workspace namespace." })),
            ("isolated", json!({ "type": "boolean", "description": "Isolated BrowserContext Space tab." })),
            ("cdp_url", json!({ "type": "string", "description": "CDP endpoint for attach mode." })),
            ("new_tab", json!({ "type": "boolean", "description": "Open navigate URL in new tab." })),
            ("tab", json!({ "type": "string", "description": "Tab index/id/URL for switch_tab/close_tab." })),
            ("min_idle_secs", json!({ "type": "integer", "description": "Min idle seconds for suspend_idle." })),
            ("ref", json!({ "type": "string", "description": "Element ref (`@eN` or `axN`) from tree." })),
            ("index", json!({ "type": "integer", "description": "Element index `[N]` from tree." })),
            ("selector", json!({ "type": "string", "description": "CSS selector target." })),
            ("x", json!({ "type": "number", "description": "Viewport X for click/drag_drop." })),
            ("y", json!({ "type": "number", "description": "Viewport Y for click/drag_drop." })),
            ("to_x", json!({ "type": "number", "description": "Destination X for drag_drop." })),
            ("to_y", json!({ "type": "number", "description": "Destination Y for drag_drop." })),
            ("from_ref", json!({ "type": "string", "description": "Source ref for drag_drop." })),
            ("from_index", json!({ "type": "integer", "description": "Source index for drag_drop." })),
            ("from_selector", json!({ "type": "string", "description": "Source CSS selector for drag_drop." })),
            ("to_ref", json!({ "type": "string", "description": "Destination ref for drag_drop." })),
            ("to_index", json!({ "type": "integer", "description": "Destination index for drag_drop." })),
            ("to_selector", json!({ "type": "string", "description": "Destination CSS selector for drag_drop." })),
            ("steps", json!({ "type": "integer", "description": "Steps for drag_drop or virtual_scroll." })),
            ("button", json!({ "type": "string", "enum": ZBROWSER_MOUSE_BUTTONS, "description": "Mouse button." })),
            ("double_click", json!({ "type": "boolean", "description": "Double-click via compositor." })),
            ("compositor", json!({ "type": "boolean", "description": "Override trusted compositor mouse click (auto on CDP/BiDi)." })),
            ("text", json!({ "type": "string", "description": "Text to type or match." })),
            ("label", json!({ "type": "string", "description": "Accessible label or select option." })),
            ("value", json!({ "type": "string", "description": "Option value for select." })),
            ("fields", json!({ "type": "array", "description": "Fields for fill_form.", "items": { "type": "object" } })),
            ("file_paths", json!({ "type": "array", "description": "Jailed file paths for upload_file.", "items": { "type": "string" } })),
            ("cookie_op", json!({ "type": "string", "enum": ZBROWSER_COOKIE_OPS, "description": "list|clear." })),
            ("reveal", json!({ "type": "boolean", "description": "Reveal sensitive cookie values." })),
            ("dialog_op", json!({ "type": "string", "enum": ZBROWSER_DIALOG_OPS, "description": "status|accept|dismiss." })),
            ("prompt_text", json!({ "type": "string", "description": "Text for JS prompt()." })),
            ("cdp_method", json!({ "type": "string", "description": "Raw CDP Domain.method." })),
            ("cdp_params", json!({ "type": "object", "description": "Raw CDP params object." })),
            ("page_agent_op", json!({ "type": "string", "enum": ["observe", "act", "highlight", "status"], "description": "Page-Agent op: observe|act|highlight|status." })),
            ("page_agent_steps", json!({ "type": "array", "description": "Steps array for page_agent(act).", "items": { "type": "object" } })),
            ("devtools_op", json!({ "type": "string", "enum": ["open", "close", "toggle"], "description": "WebKit DevTools op." })),
            ("enable", json!({ "type": "boolean", "description": "Toggle for page_agent(highlight)." })),
            ("clear", json!({ "type": "boolean", "description": "Clear input/ring buffer." })),
            ("submit", json!({ "type": "boolean", "description": "Submit after type/fill_form." })),
            ("confirm_sensitive", json!({ "type": "boolean", "description": "True only after user confirmation." })),
            ("diff", json!({ "type": "boolean", "description": "Differential tree output." })),
            ("axtree", json!({ "type": "boolean", "description": "Compact CDP AXTree (`axN` refs clickable)." })),
            ("wait_stable", json!({ "type": "boolean", "description": "Quiet-window settle for axtree." })),
            ("diff_op", json!({ "type": "string", "enum": ZBROWSER_DIFF_OPS, "description": "baseline|compare." })),
            ("visual", json!({ "type": "boolean", "description": "Pure-Rust PNG pixel-diff in diff." })),
            ("tolerance", json!({ "type": "integer", "description": "Pixel tolerance 0..255 for visual diff." })),
            ("audit", json!({ "type": "boolean", "description": "Layout + WCAG AA contrast audit in inspect." })),
            ("virtual_scroll", json!({ "type": "boolean", "description": "Infinite-scroll capture in scroll." })),
            ("device", json!({ "type": "string", "enum": ZBROWSER_EMULATE_DEVICES, "description": "Emulate preset or reset." })),
            ("device_scale_factor", json!({ "type": "number", "description": "Emulate DPR 1..4." })),
            ("mobile", json!({ "type": "boolean", "description": "Emulate mobile viewport." })),
            ("timezone", json!({ "type": "string", "description": "Emulate IANA timezone." })),
            ("locale", json!({ "type": "string", "description": "Emulate BCP-47 locale." })),
            ("latitude", json!({ "type": "number", "description": "Emulate geolocation lat." })),
            ("longitude", json!({ "type": "number", "description": "Emulate geolocation lon." })),
            ("accuracy", json!({ "type": "number", "description": "Geolocation accuracy (m)." })),
            ("color_scheme", json!({ "type": "string", "enum": ZBROWSER_COLOR_SCHEMES, "description": "Emulate color scheme." })),
            ("reduced_motion", json!({ "type": "boolean", "description": "Emulate reduced motion." })),
            ("reset", json!({ "type": "boolean", "description": "Reset emulation overrides." })),
            ("frame_op", json!({ "type": "string", "enum": ZBROWSER_FRAME_OPS, "description": "list|select|main." })),
            ("frame", json!({ "type": "string", "description": "Target iframe index/id/name/url." })),
            ("export_name", json!({ "type": "string", "description": "HAR 1.2 export slug for network." })),
            ("name", json!({ "type": "string", "description": "Baseline/state snapshot slug." })),
            ("state_op", json!({ "type": "string", "enum": ZBROWSER_STATE_OPS, "description": "save|load|list." })),
            ("route_op", json!({ "type": "string", "enum": ZBROWSER_ROUTE_OPS, "description": "block|mock|list|clear." })),
            ("pattern", json!({ "type": "string", "description": "Wildcard URL pattern for route." })),
            ("status_code", json!({ "type": "integer", "description": "HTTP status for route(mock)." })),
            ("content_type", json!({ "type": "string", "description": "Content-Type for route(mock)." })),
            ("body", json!({ "type": "string", "description": "Body for route(mock)." })),
            ("query", json!({ "type": "string", "description": "Filter string for tree/network." })),
            ("role", json!({ "type": "string", "description": "ARIA role filter for tree." })),
            ("viewport_only", json!({ "type": "boolean", "description": "Viewport-only tree elements." })),
            ("direction", json!({ "type": "string", "enum": ["down", "up", "top", "bottom"], "description": "Scroll direction." })),
            ("amount", json!({ "type": "integer", "description": "Scroll pixels." })),
            ("key", json!({ "type": "string", "description": "Key for press_key." })),
            ("url_contains", json!({ "type": "string", "description": "URL substring for wait_for." })),
            ("network_idle", json!({ "type": "boolean", "description": "Wait for network idle." })),
            ("gone", json!({ "type": "boolean", "description": "Invert wait_for condition." })),
            ("wait_ms", json!({ "type": "integer", "description": "Timed delay ms (100..15000) in wait_for; never use shell sleep." })),
            ("timeout_ms", json!({ "type": "integer", "description": "wait_for timeout ms (500..30000)." })),
            ("annotated", json!({ "type": "boolean", "description": "Set-of-Mark badges on screenshot." })),
            ("full_page", json!({ "type": "boolean", "description": "Full-page screenshot." })),
            ("level", json!({ "type": "string", "enum": ["error", "warn", "log"], "description": "Console level filter." })),
            ("limit", json!({ "type": "integer", "description": "Max ring entries." })),
            ("expression", json!({ "type": "string", "description": "JS expression for eval_js." })),
            ("format", json!({ "type": "string", "enum": ZCRAWL_EXTRACT_FORMATS, "description": "extract: markdown|structured|both." })),
            ("max_chars", json!({ "type": "integer", "description": "Output char cap (800..24000)." })),
            ("viewport_width", json!({ "type": "integer", "description": "Viewport width." })),
            ("viewport_height", json!({ "type": "integer", "description": "Viewport height." })),
        ] {
            props.insert(k.into(), v);
        }
        ToolSpec {
            name: TOOL_ZBROWSER.into(),
            description: "Native Rust multi-engine agent browser (`webkit` Zenko Browser -> `firefox` BiDi -> `helium`/`safari`/`brave`/`vivaldi`/`edge` -> `cdp` Chrome; `headless`|`gui`|`attach`, auto-hibernates to 0 MB). Supports `@eN` & clickable `axN` AXTree refs, trusted compositor clicks/drag_drop, `wait_for(wait_ms=...)`, `inspect(audit=true)` WCAG/layout audits, `diff(visual=true)` PNG pixel-diff, `emulate`, `frame`, `route`, `state`, `dialog`, `downloads`, HAR 1.2 `network(export_name)`, `screenshot`, `pdf`, and `show`/`hide`.".into(),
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
        let workspace_owned = args
            .get("workspace")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .unwrap_or_else(|| ctx.session_id.clone());
        let ws = Some(workspace_owned.as_str());

        match action {
            BrowserAction::Status => {
                let st = self.manager.status().await;
                let avail = match st.available_backends.is_empty() {
                    true => "none".to_string(),
                    false => st.available_backends.join(","),
                };
                let rss_str = match st.rss_mb {
                    Some(mb) => format!("{mb} MB RSS"),
                    None => "n/a".to_string(),
                };
                let dialog_note = match st.pending_dialog.as_ref() {
                    Some(d) => format!(", pending_dialog={}(\"{}\")", d.dialog_type, d.message),
                    None => String::new(),
                };
                let state_str = match st.running {
                    true => format!(
                        "running (backend={}, mode={}, profile={}, ram={}, tabs={} [{} suspended], downloads={}, workspaces=[{}], idle={}s/{}s, available=[{}]{})",
                        st.backend,
                        st.mode.as_str(),
                        st.profile,
                        rss_str,
                        st.tab_count,
                        st.suspended_tab_count,
                        st.downloads_count,
                        st.workspaces.join(","),
                        st.idle_secs,
                        st.idle_timeout_secs,
                        avail,
                        dialog_note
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
                    "ZBrowser switched to visible GUI window (backend={}, tabs={}, url={}). You can hand off login/CAPTCHA to the user with `ask_user`.",
                    st.backend,
                    st.tab_count,
                    st.active_url.as_deref().unwrap_or("about:blank")
                ));
                out.metadata = serde_json::to_value(&st).ok();
                Ok(out)
            }
            BrowserAction::Hide => {
                let st = self.manager.set_mode(BrowserDisplayMode::Headless).await?;
                let mut out = ToolOutput::ok(format!(
                    "ZBrowser switched to silent Headless mode (backend={}, tabs={}, url={}).",
                    st.backend,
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
                let isolated = args.get("isolated").and_then(Value::as_bool).unwrap_or(false);
                let (final_url, title, tab) =
                    self.manager.navigate(url, new_tab, ws, isolated).await?;
                let tree = self
                    .manager
                    .call_bridge_method(
                        "tree",
                        json!({"diff": false, "maxChars": max_chars.min(4_500)}),
                        ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                        ws,
                    )
                    .await
                    .ok();
                let tree_text = tree
                    .as_ref()
                    .and_then(|v| v.get("text"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let iso_tag = match tab.isolated {
                    true => " [isolated Space]",
                    false => "",
                };
                let mut out = ToolOutput::ok(format!(
                    "Navigated tab #{} [ws={}]{iso_tag} -> {} ({})\n\n{}",
                    tab.index, tab.workspace, final_url, title, tree_text
                ));
                out.metadata = Some(json!({"tab": tab, "url": final_url, "title": title}));
                Ok(out)
            }
            BrowserAction::Back => {
                let (u, t) = self.manager.back(ws).await?;
                Ok(ToolOutput::ok(format!("Navigated back -> {u} ({t})")))
            }
            BrowserAction::Forward => {
                let (u, t) = self.manager.forward(ws).await?;
                Ok(ToolOutput::ok(format!("Navigated forward -> {u} ({t})")))
            }
            BrowserAction::Reload => {
                let (u, t) = self.manager.reload(ws).await?;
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
                        let iso = match t.isolated {
                            true => " [isolated]",
                            false => "",
                        };
                        let susp = match t.suspended {
                            true => " [suspended]",
                            false => "",
                        };
                        format!(
                            "{mark} [{}] [ws={}]{iso}{susp} {} — {} (id={})",
                            t.index, t.workspace, t.title, t.url, t.id
                        )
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
                let tab = self.manager.switch_tab(&tab_ref, ws).await?;
                let mut out = ToolOutput::ok(format!(
                    "Switched to tab [{}] [ws={}] {} ({})",
                    tab.index, tab.workspace, tab.title, tab.url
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
            BrowserAction::SuspendIdle => {
                let min_idle = args.get("min_idle_secs").and_then(Value::as_u64);
                let suspended = self.manager.suspend_idle_tabs(min_idle).await?;
                let mut out = ToolOutput::ok(format!(
                    "Suspended {suspended} inactive background tab(s) to free RAM/CPU (saved URLs restore automatically on `switch_tab`)."
                ));
                out.metadata = Some(json!({"suspended": suspended}));
                Ok(out)
            }
            BrowserAction::Tree => {
                let use_axtree = args
                    .get("axtree")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let query = args.get("query").and_then(Value::as_str).unwrap_or("");
                let role = args.get("role").and_then(Value::as_str).unwrap_or("");
                let val = if use_axtree {
                    let wait_stable = args
                        .get("wait_stable")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    self.manager
                        .snapshot_axtree(query, role, max_chars, wait_stable, ws)
                        .await?
                } else {
                    let payload = json!({
                        "diff": args.get("diff").and_then(Value::as_bool).unwrap_or(false),
                        "query": query,
                        "role": role,
                        "viewportOnly": args.get("viewport_only").and_then(Value::as_bool).unwrap_or(false),
                        "maxChars": max_chars,
                    });
                    self.manager
                        .call_bridge_method(
                            "tree",
                            payload,
                            ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                            ws,
                        )
                        .await?
                };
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
                            ws,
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
                    .call_bridge_method(
                        "extract",
                        payload,
                        ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                        ws,
                    )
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
            BrowserAction::Inspect => {
                if args.get("audit").and_then(Value::as_bool).unwrap_or(false) {
                    let payload = json!({
                        "maxFindings": ZBROWSER_AUDIT_MAX_FINDINGS,
                        "minContrastNormal": ZBROWSER_WCAG_AA_NORMAL_RATIO,
                        "minContrastLarge": ZBROWSER_WCAG_AA_LARGE_RATIO,
                    });
                    let val = self
                        .manager
                        .call_bridge_method(
                            "auditLayout",
                            payload,
                            ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                            ws,
                        )
                        .await?;
                    let mut rendered =
                        serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into());
                    if rendered.len() > max_chars {
                        let cut = rendered.floor_char_boundary(max_chars.saturating_sub(24));
                        rendered.truncate(cut);
                        rendered.push_str("\n…[truncated at max_chars]");
                    }
                    let mut out = ToolOutput::ok(rendered);
                    out.metadata = Some(val);
                    return Ok(out);
                }
                let payload = json!({
                    "ref": args.get("ref").and_then(Value::as_str),
                    "index": args.get("index").and_then(Value::as_u64),
                    "selector": args.get("selector").and_then(Value::as_str),
                    "text": args.get("text").or_else(|| args.get("label")).and_then(Value::as_str),
                });
                let val = self
                    .manager
                    .call_bridge_method("inspect", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS, ws)
                    .await?;
                if val.get("ok").and_then(Value::as_bool) != Some(true) {
                    return Ok(format_action_receipt("Inspect", val));
                }
                let rendered = serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into());
                let mut out = ToolOutput::ok(rendered);
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::Diff => {
                let op = args
                    .get("diff_op")
                    .and_then(Value::as_str)
                    .unwrap_or("compare");
                let name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("default");
                if args.get("visual").and_then(Value::as_bool).unwrap_or(false) {
                    let full_page = args
                        .get("full_page")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let tolerance = args
                        .get("tolerance")
                        .and_then(Value::as_u64)
                        .unwrap_or(u64::from(ZBROWSER_PIXEL_DIFF_DEFAULT_TOLERANCE))
                        .min(255) as u8;
                    let (mut val, diff_png) = self
                        .manager
                        .visual_diff(op, name, full_page, tolerance, ws)
                        .await?;
                    let mut diff_hub_path: Option<String> = None;
                    if let Some(png_bytes) = diff_png {
                        let dir = ctx.hub_dir.join(HUB_SUBDIR_MEDIA_IMAGES);
                        std::fs::create_dir_all(&dir)?;
                        let slug = sanitize_artifact_slug(name);
                        let fname = format!(
                            "zbrowser_diff_{slug}_{}.png",
                            Utc::now().format("%Y%m%dT%H%M%S%.3fZ")
                        );
                        let fpath = dir.join(&fname);
                        std::fs::write(&fpath, &png_bytes)?;
                        let hub_ref = format!("hub:{HUB_SUBDIR_MEDIA_IMAGES}/{fname}");
                        if let Some(obj) = val.as_object_mut() {
                            obj.insert("diff_hub_path".into(), json!(hub_ref));
                            obj.insert("diff_path".into(), json!(fpath.display().to_string()));
                        }
                        diff_hub_path = Some(hub_ref);
                    }
                    let msg = match val.get("op").and_then(Value::as_str) {
                        Some("baseline") => format!(
                            "Recorded visual PNG baseline `{}` ({}x{}, {} bytes).",
                            val.get("baseline").and_then(Value::as_str).unwrap_or(name),
                            val.get("width").and_then(Value::as_u64).unwrap_or(0),
                            val.get("height").and_then(Value::as_u64).unwrap_or(0),
                            val.get("bytes").and_then(Value::as_u64).unwrap_or(0)
                        ),
                        _ => {
                            let rep = val.get("report");
                            let changed = rep
                                .and_then(|r| r.get("changed_pixels"))
                                .and_then(Value::as_u64)
                                .unwrap_or(0);
                            let pct = rep
                                .and_then(|r| r.get("changed_pct"))
                                .and_then(Value::as_f64)
                                .unwrap_or(0.0);
                            let max_d = rep
                                .and_then(|r| r.get("max_channel_delta"))
                                .and_then(Value::as_u64)
                                .unwrap_or(0);
                            let img_note = match diff_hub_path.as_deref() {
                                Some(p) => format!("\nDiff image: `{p}`"),
                                None => String::new(),
                            };
                            format!(
                                "Visual pixel-diff vs `{name}`: {changed} changed pixel(s) ({pct:.2}%, max_delta={max_d}, tolerance={tolerance}).{img_note}"
                            )
                        }
                    };
                    let mut out = ToolOutput::ok(msg);
                    out.metadata = Some(val);
                    return Ok(out);
                }
                let use_axtree = args
                    .get("axtree")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let val = self
                    .manager
                    .diff(op, name, use_axtree, max_chars, ws)
                    .await?;
                let msg = match val.get("text").and_then(Value::as_str) {
                    Some(t) => t.to_string(),
                    None => format!(
                        "Recorded snapshot baseline `{}` ({} chars, fp={}).",
                        val.get("baseline").and_then(Value::as_str).unwrap_or(name),
                        val.get("chars").and_then(Value::as_u64).unwrap_or(0),
                        val.get("fingerprint").and_then(Value::as_str).unwrap_or("")
                    ),
                };
                let mut out = ToolOutput::ok(msg);
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::Click => {
                let confirm = args
                    .get("confirm_sensitive")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if !confirm
                    && let Some(txt) = args
                        .get("text")
                        .or_else(|| args.get("label"))
                        .and_then(Value::as_str)
                    && BrowserManager::looks_sensitive_action(txt)
                {
                    return Ok(ToolOutput::err(format!(
                        "Blocked potentially irreversible click target `{txt}` — ask the user for confirmation via `ask_user` first, then retry with `confirm_sensitive: true`."
                    )));
                }
                let button = args
                    .get("button")
                    .and_then(Value::as_str)
                    .unwrap_or("left");
                let click_count = match args.get("double_click").and_then(Value::as_bool).unwrap_or(false) {
                    true => 2,
                    false => 1,
                };
                let compositor_override = args.get("compositor").and_then(Value::as_bool);
                let val = match (
                    args.get("x").and_then(Value::as_f64),
                    args.get("y").and_then(Value::as_f64),
                ) {
                    (Some(x), Some(y)) => {
                        self.manager
                            .click_compositor(x, y, button, click_count, ws)
                            .await?
                    }
                    _ => {
                        let target = json!({
                            "ref": args.get("ref").and_then(Value::as_str),
                            "index": args.get("index").and_then(Value::as_u64),
                            "selector": args.get("selector").and_then(Value::as_str),
                            "text": args.get("text").or_else(|| args.get("label")).and_then(Value::as_str),
                        });
                        self.manager
                            .click_smart(target, button, click_count, compositor_override, ws)
                            .await?
                    }
                };
                Ok(format_action_receipt("Click", val))
            }
            BrowserAction::Hover => {
                let payload = json!({
                    "ref": args.get("ref").and_then(Value::as_str),
                    "index": args.get("index").and_then(Value::as_u64),
                    "selector": args.get("selector").and_then(Value::as_str),
                    "text": args.get("text").or_else(|| args.get("label")).and_then(Value::as_str),
                });
                let val = self
                    .manager
                    .call_bridge_method("hover", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS, ws)
                    .await?;
                Ok(format_action_receipt("Hover", val))
            }
            BrowserAction::MoveCursor => {
                let xy = match (
                    args.get("x").and_then(Value::as_f64),
                    args.get("y").and_then(Value::as_f64),
                ) {
                    (Some(x), Some(y)) => Some((x, y)),
                    _ => None,
                };
                let target = json!({
                    "ref": args.get("ref").and_then(Value::as_str),
                    "index": args.get("index").and_then(Value::as_u64),
                    "selector": args.get("selector").and_then(Value::as_str),
                    "text": args.get("text").or_else(|| args.get("label")).and_then(Value::as_str),
                });
                let val = self.manager.move_cursor(target, xy, ws).await?;
                Ok(format_action_receipt("MoveCursor", val))
            }
            BrowserAction::DragDrop => {
                let from_xy = match (
                    args.get("x").and_then(Value::as_f64),
                    args.get("y").and_then(Value::as_f64),
                ) {
                    (Some(x), Some(y)) => Some((x, y)),
                    _ => None,
                };
                let to_xy = match (
                    args.get("to_x").and_then(Value::as_f64),
                    args.get("to_y").and_then(Value::as_f64),
                ) {
                    (Some(x), Some(y)) => Some((x, y)),
                    _ => None,
                };
                let from_target = json!({
                    "ref": args.get("from_ref").or_else(|| args.get("ref")).and_then(Value::as_str),
                    "index": args.get("from_index").or_else(|| args.get("index")).and_then(Value::as_u64),
                    "selector": args.get("from_selector").or_else(|| args.get("selector")).and_then(Value::as_str),
                });
                let to_target = json!({
                    "ref": args.get("to_ref").and_then(Value::as_str),
                    "index": args.get("to_index").and_then(Value::as_u64),
                    "selector": args.get("to_selector").and_then(Value::as_str),
                });
                let steps = args
                    .get("steps")
                    .and_then(Value::as_u64)
                    .unwrap_or(10)
                    .clamp(2, 30) as u8;
                let val = self
                    .manager
                    .drag_drop(from_target, from_xy, to_target, to_xy, steps, ws)
                    .await?;
                Ok(format_action_receipt("DragDrop", val))
            }
            BrowserAction::Type => {
                let text = args
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`type` requires `text`".into()))?;
                let payload = json!({
                    "ref": args.get("ref").and_then(Value::as_str),
                    "index": args.get("index").and_then(Value::as_u64),
                    "selector": args.get("selector").and_then(Value::as_str),
                    "label": args.get("label").and_then(Value::as_str),
                    "text": text,
                    "clear": args.get("clear").and_then(Value::as_bool).unwrap_or(true),
                    "submit": args.get("submit").and_then(Value::as_bool).unwrap_or(false),
                });
                let val = self
                    .manager
                    .call_bridge_method("type", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS, ws)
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
                    .call_bridge_method(
                        "fillForm",
                        payload,
                        ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                        ws,
                    )
                    .await?;
                Ok(format_action_receipt("FillForm", val))
            }
            BrowserAction::Select => {
                let payload = json!({
                    "ref": args.get("ref").and_then(Value::as_str),
                    "index": args.get("index").and_then(Value::as_u64),
                    "selector": args.get("selector").and_then(Value::as_str),
                    "value": args.get("value").and_then(Value::as_str),
                    "label": args.get("label").and_then(Value::as_str),
                });
                let val = self
                    .manager
                    .call_bridge_method("select", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS, ws)
                    .await?;
                Ok(format_action_receipt("Select", val))
            }
            BrowserAction::UploadFile => {
                let raw_paths: Vec<String> = args
                    .get("file_paths")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                            .collect()
                    })
                    .unwrap_or_default();
                if raw_paths.is_empty() {
                    return Err(ZenkoError::Tool(
                        "`upload_file` requires non-empty `file_paths` array".into(),
                    ));
                }
                let mut resolved_paths: Vec<String> = Vec::with_capacity(raw_paths.len());
                for raw in &raw_paths {
                    let jailed = crate::jail::resolve_readable_path(
                        &ctx.workspace_dir,
                        &ctx.hub_dir,
                        &ctx.data_dir,
                        raw,
                        true,
                    )?;
                    if !jailed.is_file() {
                        return Err(ZenkoError::Tool(format!(
                            "`upload_file` path `{raw}` is not a regular file"
                        )));
                    }
                    resolved_paths.push(jailed.display().to_string());
                }
                let target = json!({
                    "ref": args.get("ref").and_then(Value::as_str),
                    "index": args.get("index").and_then(Value::as_u64),
                    "selector": args.get("selector").and_then(Value::as_str),
                    "label": args.get("label").and_then(Value::as_str),
                });
                let val = self
                    .manager
                    .upload_file(target, &resolved_paths, ws)
                    .await?;
                Ok(format_action_receipt("UploadFile", val))
            }
            BrowserAction::Scroll => {
                let virtual_scroll = args
                    .get("virtual_scroll")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let steps = args
                    .get("steps")
                    .and_then(Value::as_u64)
                    .map(|n| n as usize)
                    .unwrap_or(ZCRAWL_VIRTUAL_SCROLL_DEFAULT_STEPS)
                    .clamp(1, ZCRAWL_VIRTUAL_SCROLL_MAX_STEPS);
                let payload = json!({
                    "direction": args.get("direction").and_then(Value::as_str).unwrap_or("down"),
                    "amount": args.get("amount").and_then(Value::as_u64),
                    "ref": args.get("ref").and_then(Value::as_str),
                    "index": args.get("index").and_then(Value::as_u64),
                    "selector": args.get("selector").and_then(Value::as_str),
                    "virtualScroll": virtual_scroll,
                    "steps": steps,
                });
                let timeout = match virtual_scroll {
                    true => ((steps as u64) * 2).clamp(15, 45),
                    false => ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                };
                let val = self
                    .manager
                    .call_bridge_method("scroll", payload, timeout, ws)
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
                let has_target = args.get("ref").and_then(Value::as_str).is_some()
                    || args.get("index").and_then(Value::as_u64).is_some()
                    || args.get("selector").and_then(Value::as_str).is_some()
                    || args
                        .get("text")
                        .or_else(|| args.get("label"))
                        .and_then(Value::as_str)
                        .is_some();
                let target = has_target.then(|| {
                    json!({
                        "ref": args.get("ref").and_then(Value::as_str),
                        "index": args.get("index").and_then(Value::as_u64),
                        "selector": args.get("selector").and_then(Value::as_str),
                        "text": args.get("text").or_else(|| args.get("label")).and_then(Value::as_str),
                    })
                });
                let diff = self.manager.press_key(key, 0, target, ws).await?;
                let diff_txt = diff
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or("(no diff)");
                let mut out = ToolOutput::ok(format!("Pressed `{key}`.\n\n{diff_txt}"));
                out.metadata = Some(diff);
                Ok(out)
            }
            BrowserAction::WaitFor => {
                let has_condition = args.get("text").and_then(Value::as_str).is_some()
                    || args.get("selector").and_then(Value::as_str).is_some()
                    || args.get("url_contains").and_then(Value::as_str).is_some()
                    || args
                        .get("network_idle")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                if let Some(raw_wait_ms) = args.get("wait_ms").and_then(Value::as_u64)
                    && !has_condition
                {
                    let delay_ms = raw_wait_ms.clamp(ZBROWSER_WAIT_MS_MIN, ZBROWSER_WAIT_MS_MAX);
                    tokio::time::sleep(std::time::Duration::from_millis(delay_ms)).await;
                    let info = self
                        .manager
                        .call_bridge_method("info", json!({}), 6, ws)
                        .await
                        .unwrap_or(Value::Null);
                    let url = info.get("url").and_then(Value::as_str).unwrap_or("");
                    let title = info.get("title").and_then(Value::as_str).unwrap_or("");
                    let mut out = ToolOutput::ok(format!(
                        "Waited {delay_ms}ms (url={url}, title={title})."
                    ));
                    out.metadata = Some(json!({
                        "ok": true,
                        "waited_ms": delay_ms,
                        "url": url,
                        "title": title,
                    }));
                    return Ok(out);
                }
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
                    .call_bridge_method("waitFor", payload, (timeout_ms / 1000) + 5, ws)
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
            BrowserAction::Dialog => {
                let op = args
                    .get("dialog_op")
                    .and_then(Value::as_str)
                    .unwrap_or("status");
                let prompt_text = args.get("prompt_text").and_then(Value::as_str);
                let val = self.manager.dialog(op, prompt_text, ws).await?;
                let rendered = match val.get("op").and_then(Value::as_str) {
                    Some("accept") => "Accepted JavaScript dialog.".to_string(),
                    Some("dismiss") => "Dismissed JavaScript dialog.".to_string(),
                    _ => match val.get("pending").filter(|v| !v.is_null()) {
                        Some(d) => format!(
                            "Active JS dialog: type={}, message=\"{}\"",
                            d.get("dialog_type").and_then(Value::as_str).unwrap_or("alert"),
                            d.get("message").and_then(Value::as_str).unwrap_or("")
                        ),
                        None => "No active JavaScript dialog.".to_string(),
                    },
                };
                let mut out = ToolOutput::ok(rendered);
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::Downloads => {
                let list = self.manager.downloads().await?;
                if list.is_empty() {
                    let mut out = ToolOutput::ok(
                        "Downloads (0): no browser downloads captured yet (saved downloads land in `hub:artifacts/downloads/`).",
                    );
                    out.metadata = Some(json!({"downloads": []}));
                    return Ok(out);
                }
                let lines: Vec<String> = list
                    .iter()
                    .map(|d| {
                        let path_part = d
                            .hub_path
                            .as_deref()
                            .or(d.saved_path.as_deref())
                            .unwrap_or("pending");
                        format!(
                            "- [{}] {} ({} bytes) -> `{}` ({})",
                            d.state, d.filename, d.received_bytes, path_part, d.url
                        )
                    })
                    .collect();
                let mut out = ToolOutput::ok(format!(
                    "Downloads ({}):\n{}",
                    list.len(),
                    lines.join("\n")
                ));
                out.metadata = serde_json::to_value(&list).ok();
                Ok(out)
            }
            BrowserAction::State => {
                let op = args
                    .get("state_op")
                    .and_then(Value::as_str)
                    .unwrap_or("list");
                let name = args.get("name").and_then(Value::as_str);
                let val = self.manager.state(op, name, ws).await?;
                let rendered = serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into());
                let mut out = ToolOutput::ok(rendered);
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::Route => {
                let op = args
                    .get("route_op")
                    .and_then(Value::as_str)
                    .unwrap_or("list");
                let pattern = args.get("pattern").and_then(Value::as_str);
                let status = args
                    .get("status_code")
                    .and_then(Value::as_u64)
                    .unwrap_or(200)
                    .min(599) as u16;
                let ct = args.get("content_type").and_then(Value::as_str);
                let body = args.get("body").and_then(Value::as_str);
                let val = self
                    .manager
                    .route(op, pattern, status, ct, body, ws)
                    .await?;
                let rendered = serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into());
                let mut out = ToolOutput::ok(rendered);
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::Emulate => {
                let spec = BrowserEmulateSpec {
                    device: args.get("device").and_then(Value::as_str).map(String::from),
                    viewport_width: args.get("viewport_width").and_then(Value::as_u64).map(|v| v as u32),
                    viewport_height: args.get("viewport_height").and_then(Value::as_u64).map(|v| v as u32),
                    device_scale_factor: args.get("device_scale_factor").and_then(Value::as_f64),
                    mobile: args.get("mobile").and_then(Value::as_bool),
                    timezone: args.get("timezone").and_then(Value::as_str).map(String::from),
                    locale: args.get("locale").and_then(Value::as_str).map(String::from),
                    latitude: args.get("latitude").and_then(Value::as_f64),
                    longitude: args.get("longitude").and_then(Value::as_f64),
                    accuracy: args.get("accuracy").and_then(Value::as_f64),
                    color_scheme: args.get("color_scheme").and_then(Value::as_str).map(String::from),
                    reduced_motion: args.get("reduced_motion").and_then(Value::as_bool),
                    reset: args.get("reset").and_then(Value::as_bool).unwrap_or(false),
                };
                let val = self.manager.emulate(&spec, ws).await?;
                let rendered = serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into());
                let mut out = ToolOutput::ok(format!("Emulation updated:\n{rendered}"));
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::Frame => {
                let op = args
                    .get("frame_op")
                    .and_then(Value::as_str)
                    .unwrap_or("list");
                let target = args.get("frame").and_then(Value::as_str);
                let val = self.manager.frames(op, target, ws).await?;
                let rendered = serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into());
                let mut out = ToolOutput::ok(rendered);
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::Network => {
                let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(25);
                let filter = args.get("query").and_then(Value::as_str).unwrap_or("");
                let clear = args.get("clear").and_then(Value::as_bool).unwrap_or(false);
                if let Some(export_raw) = args
                    .get("export_name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let slug = sanitize_artifact_slug(export_raw);
                    let (har, count, page_url) = self
                        .manager
                        .export_network_har(filter, limit.max(60), clear, ws)
                        .await?;
                    let dir = ctx.hub_dir.join(HUB_SUBDIR_ARTIFACTS_TRACES);
                    std::fs::create_dir_all(&dir)?;
                    let fname = format!("{slug}.har");
                    let fpath = dir.join(&fname);
                    let pretty = serde_json::to_string_pretty(&har)?;
                    std::fs::write(&fpath, pretty)?;
                    let hub_ref = format!("hub:{HUB_SUBDIR_ARTIFACTS_TRACES}/{fname}");
                    let mut out = ToolOutput::ok(format!(
                        "Exported HAR 1.2 network trace ({count} entries, page={page_url}) -> `{hub_ref}` ({}).",
                        fpath.display()
                    ));
                    out.metadata = Some(json!({
                        "hub_path": hub_ref,
                        "path": fpath.display().to_string(),
                        "entries": count,
                        "url": page_url,
                    }));
                    return Ok(out);
                }
                let payload = json!({
                    "limit": limit,
                    "filter": filter,
                    "clear": clear,
                });
                let val = self
                    .manager
                    .call_bridge_method("network", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS, ws)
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
                    .call_bridge_method("console", payload, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS, ws)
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
            BrowserAction::Cookies => {
                let op = args
                    .get("cookie_op")
                    .and_then(Value::as_str)
                    .unwrap_or("list");
                let reveal = args.get("reveal").and_then(Value::as_bool).unwrap_or(false);
                let val = self.manager.cookies(op, reveal, ws).await?;
                if val.get("cleared").and_then(Value::as_bool) == Some(true) {
                    let mut out = ToolOutput::ok("Cleared browser cookies for active session.");
                    out.metadata = Some(val);
                    return Ok(out);
                }
                let cookies = val
                    .get("cookies")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let redacted = val
                    .get("redacted_count")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                if cookies.is_empty() {
                    let mut out = ToolOutput::ok("Cookies (0): none set for current origin.");
                    out.metadata = Some(val);
                    return Ok(out);
                }
                let lines: Vec<String> = cookies
                    .iter()
                    .take(60)
                    .map(|c| {
                        let name = c.get("name").and_then(Value::as_str).unwrap_or("");
                        let value = c.get("value").and_then(Value::as_str).unwrap_or("");
                        let domain = c.get("domain").and_then(Value::as_str).unwrap_or("");
                        format!("- {name}={value} (domain={domain})")
                    })
                    .collect();
                let mut out = ToolOutput::ok(format!(
                    "Cookies ({} total, {} redacted):\n{}",
                    cookies.len(),
                    redacted,
                    lines.join("\n")
                ));
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::Screenshot => {
                let annotated = args.get("annotated").and_then(Value::as_bool).unwrap_or(false);
                let full_page = args.get("full_page").and_then(Value::as_bool).unwrap_or(false);
                let (png, url, title, visual_summary) =
                    self.manager.screenshot(annotated, full_page, ws).await?;
                let dir = ctx.hub_dir.join(HUB_SUBDIR_MEDIA_IMAGES);
                std::fs::create_dir_all(&dir)?;
                let filename = format!("zbrowser_{}.png", Utc::now().format("%Y%m%dT%H%M%S%.3fZ"));
                let file_path = dir.join(&filename);
                std::fs::write(&file_path, &png)?;
                let hub_ref = format!("hub:{HUB_SUBDIR_MEDIA_IMAGES}/{filename}");
                let mut text = format!(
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
                );
                if let Some(ref summary) = visual_summary
                    && !summary.trim().is_empty()
                {
                    text.push_str("\n\n");
                    text.push_str(summary);
                }
                let mut out = ToolOutput::ok(text);
                let vision_attached = !png.is_empty() && png.len() <= ZBROWSER_VISION_MAX_IMAGE_BYTES;
                out.metadata = Some(json!({
                    "path": file_path.display().to_string(),
                    "hub_path": hub_ref,
                    "bytes": png.len(),
                    "annotated": annotated,
                    "url": url,
                    "title": title,
                    "vision_attached": vision_attached,
                }));
                Ok(out)
            }
            BrowserAction::Pdf => {
                let (pdf, url, title) = self.manager.export_pdf(ws).await?;
                let dir = ctx.hub_dir.join(HUB_SUBDIR_ARTIFACTS);
                std::fs::create_dir_all(&dir)?;
                let filename = format!("zbrowser_{}.pdf", Utc::now().format("%Y%m%dT%H%M%S%.3fZ"));
                let file_path = dir.join(&filename);
                std::fs::write(&file_path, &pdf)?;
                let hub_ref = format!("hub:{HUB_SUBDIR_ARTIFACTS}/{filename}");
                let mut out = ToolOutput::ok(format!(
                    "Exported PDF ({} bytes) -> `{}` ({})\nURL: {} ({})",
                    pdf.len(),
                    hub_ref,
                    file_path.display(),
                    url,
                    title
                ));
                out.metadata = Some(json!({
                    "path": file_path.display().to_string(),
                    "hub_path": hub_ref,
                    "bytes": pdf.len(),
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
                let val = self.manager.eval_js(expr, ws).await?;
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
            BrowserAction::Cdp => {
                let method = args
                    .get("cdp_method")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZenkoError::Tool(
                            "`cdp` requires `cdp_method` (e.g. `Emulation.setTimezoneOverride`)"
                                .into(),
                        )
                    })?;
                let params = args
                    .get("cdp_params")
                    .cloned()
                    .unwrap_or_else(|| json!({}));
                let val = self.manager.raw_cdp(method, params, ws).await?;
                let mut rendered =
                    serde_json::to_string_pretty(&val).unwrap_or_else(|_| "null".into());
                if rendered.len() > max_chars {
                    let cut = rendered.floor_char_boundary(max_chars.saturating_sub(1));
                    rendered.truncate(cut);
                    rendered.push('…');
                }
                let mut out = ToolOutput::ok(format!("CDP `{method}` result:\n{rendered}"));
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::PageAgent => {
                let op = args
                    .get("page_agent_op")
                    .or_else(|| args.get("op"))
                    .and_then(Value::as_str)
                    .unwrap_or("observe");
                let payload = json!({
                    "viewportOnly": args.get("viewport_only").and_then(Value::as_bool).unwrap_or(false),
                    "enable": args.get("enable").and_then(Value::as_bool).unwrap_or(true),
                    "steps": args.get("page_agent_steps").or_else(|| args.get("steps")).cloned().unwrap_or_else(|| json!([])),
                });
                let val = self.manager.page_agent(op, payload, ws).await?;
                let text = val
                    .get("summary")
                    .and_then(Value::as_str)
                    .map(String::from)
                    .unwrap_or_else(|| {
                        serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into())
                    });
                let mut out = ToolOutput::ok(text);
                out.metadata = Some(val);
                Ok(out)
            }
            BrowserAction::DevTools => {
                let op = args
                    .get("devtools_op")
                    .or_else(|| args.get("op"))
                    .and_then(Value::as_str)
                    .unwrap_or("toggle");
                let val = self.manager.devtools(op, ws).await?;
                let rendered = serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into());
                let mut out = ToolOutput::ok(format!("DevTools ({op}):\n{rendered}"));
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

fn sanitize_artifact_slug(raw: &str) -> String {
    let clean: String = raw
        .trim()
        .chars()
        .map(|c| match c.is_ascii_alphanumeric() {
            true => c.to_ascii_lowercase(),
            false => '-',
        })
        .take(40)
        .collect();
    let trimmed = clean.trim_matches('-').to_string();
    match trimmed.is_empty() {
        true => "default".into(),
        false => trimmed,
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
    let mut summary = match (navigated, ui_diff.is_empty()) {
        (true, true) => format!("{label} triggered navigation -> {url}."),
        (true, false) => format!("{label} triggered navigation -> {url}.\n\n{ui_diff}"),
        (false, true) => format!("{label} succeeded (url={url})."),
        (false, false) => format!("{label} succeeded.\n\n{ui_diff}"),
    };
    if let Some(dlg) = val.get("pending_dialog").filter(|v| !v.is_null()) {
        let dtype = dlg.get("dialog_type").and_then(Value::as_str).unwrap_or("alert");
        let msg = dlg.get("message").and_then(Value::as_str).unwrap_or("");
        summary.push_str(&format!(
            "\n\nActive JS {dtype} dialog detected (\"{msg}\") — call `zbrowser(action=\"dialog\", dialog_op=\"accept\"|\"dismiss\")`."
        ));
    }
    let mut out = ToolOutput::ok(summary);
    out.metadata = Some(val);
    out
}
