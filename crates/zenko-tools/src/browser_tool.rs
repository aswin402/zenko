//! Unified multi-action `zbrowser` tool — dual-mode (Headless + GUI + Attach) native
//! Rust CDP browser controller with Dehydrated Semantic Trees, differential `ui_diff`,
//! Prune4Web filtering, batch `fill_form`, network/console ring buffers, and Set-of-Mark screenshots.

use crate::web::{build_ssrf_safe_http_client, read_bounded_response_bytes, verify_url_safe};
use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use zenko_browser::flow::{
    list_saved_flows, load_saved_flow, render_flow_url, save_flow_to_hub,
};
use zenko_browser::{BrowserManager, clamp_browser_chars};
use zenko_core::{
    BrowserAction, BrowserBackendKind, BrowserDisplayMode, BrowserEmulateSpec,
    DEFAULT_WEB_FETCH_USER_AGENT, HUB_SUBDIR_ARTIFACTS, HUB_SUBDIR_ARTIFACTS_TRACES,
    HUB_SUBDIR_MEDIA_IMAGES, ResourceLockKey, Result, RiskLevel, TOOL_ZBROWSER, Tool,
    ToolAvailabilityContext, ToolConcurrency, ToolContext, ToolExposure, ToolOutput, ToolSet,
    ToolSpec, WebExtractFormat, ZBROWSER_ALL_ACTIONS, ZBROWSER_AUDIT_MAX_FINDINGS,
    ZBROWSER_AUDIT_MODES, ZBROWSER_BACKENDS, ZBROWSER_BATCH_MAX_STEPS, ZBROWSER_BATCH_RECIPE_OPS,
    ZBROWSER_BOOKMARK_OPS, ZBROWSER_COLOR_SCHEMES,
    ZBROWSER_COOKIE_OPS, ZBROWSER_CREDENTIAL_OPS, ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
    ZBROWSER_DIALOG_OPS, ZBROWSER_DIFF_OPS, ZBROWSER_DISPLAY_MODES, ZBROWSER_EMULATE_DEVICES,
    ZBROWSER_FLOW_OPS, ZBROWSER_FRAME_OPS, ZBROWSER_HISTORY_OPS, ZBROWSER_MAX_ACTION_TIMEOUT_SECS,
    ZBROWSER_MOUSE_BUTTONS, ZBROWSER_PAGE_AGENT_OPS, ZBROWSER_PIXEL_DIFF_DEFAULT_TOLERANCE,
    ZBROWSER_RESOURCE_POLICIES, ZBROWSER_ROUTE_OPS, ZBROWSER_SCROLL_DIRECTIONS, ZBROWSER_STATE_OPS,
    ZBROWSER_VISION_MAX_IMAGE_BYTES, ZBROWSER_WAIT_MS_MAX, ZBROWSER_WAIT_MS_MIN,
    ZBROWSER_WCAG_AA_LARGE_RATIO, ZBROWSER_WCAG_AA_NORMAL_RATIO, ZCRAWL_EXTRACT_FORMATS,
    ZCRAWL_VIRTUAL_SCROLL_DEFAULT_STEPS, ZCRAWL_VIRTUAL_SCROLL_MAX_STEPS, ZenkoError,
    sanitize_untrusted_markup,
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
        ToolExposure::Deferred
    }

    fn is_available(&self, ctx: &ToolAvailabilityContext) -> bool {
        ctx.browser_enabled
    }

    fn spec(&self) -> ToolSpec {
        let mut props = serde_json::Map::new();
        for (k, v) in [
            ("action", json!({ "type": "string", "enum": ZBROWSER_ALL_ACTIONS, "description": "Action to run." })),
            ("url", json!({ "type": "string", "description": "Target HTTP/HTTPS URL, or local `hub:` / workspace asset path (auto-resolves to Zenko Fullscreen Preview)." })),
            ("mode", json!({ "type": "string", "enum": ZBROWSER_DISPLAY_MODES, "description": "headless|gui|attach." })),
            ("backend", json!({ "type": "string", "enum": ZBROWSER_BACKENDS, "description": "Engine override (default auto)." })),
            ("profile", json!({ "type": "string", "description": "Persistent browser profile slug." })),
            ("workspace", json!({ "type": "string", "description": "Named tab workspace slug." })),
            ("isolated", json!({ "type": "boolean", "description": "Use ephemeral incognito profile." })),
            ("cdp_url", json!({ "type": "string", "description": "Existing Chrome DevTools WS/HTTP URL (`attach`)." })),
            ("new_tab", json!({ "type": "boolean", "description": "Open URL in a fresh tab." })),
            ("tab", json!({ "type": "string", "description": "Tab index/id/URL." })),
            ("min_idle_secs", json!({ "type": "integer", "description": "Idle threshold for tab suspension (seconds)." })),
            ("ref", json!({ "type": "string", "description": "Element ref `@eN` or `axN`." })),
            ("index", json!({ "type": "integer", "description": "Element index `[N]`." })),
            ("selector", json!({ "type": "string", "description": "CSS selector." })),
            ("x", json!({ "type": "number", "description": "Viewport X coordinate (px)." })),
            ("y", json!({ "type": "number", "description": "Viewport Y coordinate (px)." })),
            ("to_x", json!({ "type": "number", "description": "Drag destination X (px)." })),
            ("to_y", json!({ "type": "number", "description": "Drag destination Y (px)." })),
            ("from_ref", json!({ "type": "string", "description": "Drag source element ref." })),
            ("from_index", json!({ "type": "integer", "description": "Drag source element index." })),
            ("from_selector", json!({ "type": "string", "description": "Drag source CSS selector." })),
            ("to_ref", json!({ "type": "string", "description": "Drag target element ref." })),
            ("to_index", json!({ "type": "integer", "description": "Drag target element index." })),
            ("to_selector", json!({ "type": "string", "description": "Drag target CSS selector." })),
            ("steps", json!({ "type": "integer", "description": "Interpolated drag motion steps." })),
            ("button", json!({ "type": "string", "enum": ZBROWSER_MOUSE_BUTTONS, "description": "Mouse button." })),
            ("double_click", json!({ "type": "boolean", "description": "Emit double-click." })),
            ("compositor", json!({ "type": "boolean", "description": "Dispatch native OS/compositor input event." })),
            ("force", json!({ "type": "boolean", "description": "Override strict click actionability/occlusion guard." })),
            ("text", json!({ "type": "string", "description": "Input text, visible text locator, or wait substring." })),
            ("label", json!({ "type": "string", "description": "Semantic locator: form label text." })),
            ("placeholder", json!({ "type": "string", "description": "Semantic locator: match input placeholder." })),
            ("exact", json!({ "type": "boolean", "description": "Exact semantic locator text/name match." })),
            ("value", json!({ "type": "string", "description": "Option value (`select_option`) or field value." })),
            ("fields", json!({ "type": "array", "items": { "type": "object" }, "description": "Form fields for fill_form." })),
            ("file_paths", json!({ "type": "array", "items": { "type": "string" }, "description": "Jailed files for upload_file." })),
            ("cookie_op", json!({ "type": "string", "enum": ZBROWSER_COOKIE_OPS, "description": "Cookie operation." })),
            ("reveal", json!({ "type": "boolean", "description": "Unmask redacted cookie values." })),
            ("dialog_op", json!({ "type": "string", "enum": ZBROWSER_DIALOG_OPS, "description": "Alert/confirm/prompt action." })),
            ("prompt_text", json!({ "type": "string", "description": "Reply text for JS prompt dialog." })),
            ("cdp_method", json!({ "type": "string", "description": "Raw CDP Domain.method." })),
            ("cdp_params", json!({ "type": "object", "description": "JSON params for `cdp_method`." })),
            ("page_agent_op", json!({ "type": "string", "enum": ZBROWSER_PAGE_AGENT_OPS, "description": "In-page multi-step macro op." })),
            ("page_agent_steps", json!({ "type": "array", "items": { "type": "object" }, "description": "Steps for `page_agent` run." })),
            ("devtools_op", json!({ "type": "string", "enum": ["open", "close", "toggle"], "description": "DevTools panel op." })),
            ("enable", json!({ "type": "boolean", "description": "Enable/disable toggle." })),
            ("clear", json!({ "type": "boolean", "description": "Clear input before typing or flush log ring." })),
            ("submit", json!({ "type": "boolean", "description": "Press Enter/submit after typing." })),
            ("confirm_sensitive", json!({ "type": "boolean", "description": "True only after user confirms." })),
            ("diff", json!({ "type": "boolean", "description": "Return delta vs prior snapshot (`inspect`)." })),
            ("axtree", json!({ "type": "boolean", "description": "Include compressed accessibility tree (`inspect`)." })),
            ("wait_stable", json!({ "type": "boolean", "description": "Wait for DOM idle before inspecting." })),
            ("diff_op", json!({ "type": "string", "enum": ZBROWSER_DIFF_OPS, "description": "Baseline/compare op for `diff`." })),
            ("visual", json!({ "type": "boolean", "description": "Use pixel PNG diff (`diff`)." })),
            ("tolerance", json!({ "type": "integer", "description": "Per-channel pixel diff tolerance (0..255)." })),
            ("audit", json!({ "type": "boolean", "description": "Run visual/layout audit (`inspect`)." })),
            ("audit_mode", json!({ "type": "string", "enum": ZBROWSER_AUDIT_MODES, "description": "layout | taste | taste_responsive (4-breakpoint visual finish gate)." })),
            ("resource_policy", json!({ "type": "string", "enum": ZBROWSER_RESOURCE_POLICIES, "description": "Live network diet: agent_default | text_only | full_render." })),
            ("flow_op", json!({ "type": "string", "enum": ZBROWSER_FLOW_OPS, "description": "API flow op: discover | save | list | replay." })),
            ("params", json!({ "type": "object", "description": "Query param overrides for `flow(flow_op=\"replay\")`." })),
            ("use_cookies", json!({ "type": "boolean", "description": "Attach live matching-origin browser cookies in-memory during flow replay." })),
            ("virtual_scroll", json!({ "type": "boolean", "description": "Incremental scroll harvest for virtualized lists (`extract`)." })),
            ("device", json!({ "type": "string", "enum": ZBROWSER_EMULATE_DEVICES, "description": "Device emulation preset." })),
            ("device_scale_factor", json!({ "type": "number", "description": "Emulated DPR (e.g. 2.0)." })),
            ("mobile", json!({ "type": "boolean", "description": "Emulate mobile touch/UA." })),
            ("timezone", json!({ "type": "string", "description": "IANA timezone ID (`emulate`)." })),
            ("locale", json!({ "type": "string", "description": "BCP-47 locale (`emulate`)." })),
            ("latitude", json!({ "type": "number", "description": "Mock geolocation latitude." })),
            ("longitude", json!({ "type": "number", "description": "Mock geolocation longitude." })),
            ("accuracy", json!({ "type": "number", "description": "Mock geolocation accuracy (m)." })),
            ("color_scheme", json!({ "type": "string", "enum": ZBROWSER_COLOR_SCHEMES, "description": "Preferred color scheme." })),
            ("reduced_motion", json!({ "type": "boolean", "description": "Emulate prefers-reduced-motion." })),
            ("reset", json!({ "type": "boolean", "description": "Reset emulation overrides." })),
            ("frame_op", json!({ "type": "string", "enum": ZBROWSER_FRAME_OPS, "description": "Iframe op." })),
            ("frame", json!({ "type": "string", "description": "Iframe index, name, or URL substring." })),
            ("export_name", json!({ "type": "string", "description": "HAR export slug." })),
            ("name", json!({ "type": "string", "description": "State, flow, baseline, or accessible element name." })),
            ("state_op", json!({ "type": "string", "enum": ZBROWSER_STATE_OPS, "description": "Saved session state op." })),
            ("bookmark_op", json!({ "type": "string", "enum": ZBROWSER_BOOKMARK_OPS, "description": "Bookmark op: list | add | remove | open." })),
            ("credential_op", json!({ "type": "string", "enum": ZBROWSER_CREDENTIAL_OPS, "description": "Encrypted vault login op: list | save | delete | autofill (raw passwords never returned)." })),
            ("history_op", json!({ "type": "string", "enum": ZBROWSER_HISTORY_OPS, "description": "Browsing history op: list | search | clear." })),
            ("recipe_op", json!({ "type": "string", "enum": ZBROWSER_BATCH_RECIPE_OPS, "description": "Batch/recipe op: run | save | replay | list | delete | compile_recent." })),
            ("batch_steps", json!({ "type": "array", "items": { "type": "object" }, "description": "Ordered action steps for single-turn `batch` execution or recipe save (max 16)." })),
            ("parallel_urls", json!({ "type": "array", "items": { "type": "string" }, "description": "Up to 6 HTTP/HTTPS URLs to open and extract concurrently in 1 `batch` call." })),
            ("stop_on_error", json!({ "type": "boolean", "description": "Abort `batch` immediately on first failing step (default true)." })),
            ("description", json!({ "type": "string", "description": "Optional recipe description (`batch(recipe_op=\"save\")`)." })),
            ("username", json!({ "type": "string", "description": "Login username/email for `credentials`." })),
            ("password", json!({ "type": "string", "description": "Login password encrypted into SecretVault (`credentials(save)`)." })),
            ("folder", json!({ "type": "string", "description": "Optional bookmark folder name." })),
            ("remember_session", json!({ "type": "boolean", "description": "Remember persistent cookies/session on login." })),
            ("route_op", json!({ "type": "string", "enum": ZBROWSER_ROUTE_OPS, "description": "Network mock/block route op." })),
            ("pattern", json!({ "type": "string", "description": "URL glob pattern (`route`)." })),
            ("status_code", json!({ "type": "integer", "description": "Mock HTTP status (`route`)." })),
            ("content_type", json!({ "type": "string", "description": "Mock response Content-Type (`route`)." })),
            ("body", json!({ "type": "string", "description": "Mock response body (`route`)." })),
            ("query", json!({ "type": "string", "description": "Filter substring (`network`/`inspect`/`find`)." })),
            ("role", json!({ "type": "string", "description": "ARIA role for semantic locator." })),
            ("viewport_only", json!({ "type": "boolean", "description": "Limit `inspect` to visible viewport elements." })),
            ("direction", json!({ "type": "string", "enum": ZBROWSER_SCROLL_DIRECTIONS, "description": "Scroll direction." })),
            ("amount", json!({ "type": "integer", "description": "Scroll pixels." })),
            ("key", json!({ "type": "string", "description": "Keyboard key/chord (`press`, e.g. `Enter`, `Control+a`)." })),
            ("url_contains", json!({ "type": "string", "description": "URL substring to wait for (`wait`)." })),
            ("network_idle", json!({ "type": "boolean", "description": "Wait for network idle (`wait`)." })),
            ("gone", json!({ "type": "boolean", "description": "Wait for element/text to disappear (`wait`)." })),
            ("wait_ms", json!({ "type": "integer", "description": "Delay ms (100..15000); never shell sleep." })),
            ("timeout_ms", json!({ "type": "integer", "description": "Wait timeout ms." })),
            ("annotated", json!({ "type": "boolean", "description": "Draw Set-of-Mark ref badges on screenshot." })),
            ("full_page", json!({ "type": "boolean", "description": "Capture full scrollable page." })),
            ("level", json!({ "type": "string", "enum": ["error", "warn", "log"], "description": "Console log level filter." })),
            ("limit", json!({ "type": "integer", "description": "Max entries returned." })),
            ("expression", json!({ "type": "string", "description": "JS expression for eval_js." })),
            ("script", json!({ "type": "string", "description": "Alias for `expression` in eval_js." })),
            ("js", json!({ "type": "string", "description": "Alias for `expression` in eval_js." })),
            ("code", json!({ "type": "string", "description": "Alias for `expression` in eval_js." })),
            ("format", json!({ "type": "string", "enum": ZCRAWL_EXTRACT_FORMATS, "description": "Extract output format." })),
            ("max_chars", json!({ "type": "integer", "description": "Char cap (800..24000)." })),
            ("viewport_width", json!({ "type": "integer", "description": "Viewport width (px)." })),
            ("viewport_height", json!({ "type": "integer", "description": "Viewport height (px)." })),
        ] {
            props.insert(k.into(), v);
        }
        ToolSpec {
            name: TOOL_ZBROWSER.into(),
            description: "Headless or GUI browser automation (WebKit/Firefox/CDP): open URLs, inspect DOM & accessibility tree (`@eN` refs), click, type, fill forms, upload files, manage tabs/cookies/credentials/bookmarks, run `batch` recipes, intercept network routes, capture `screenshot` or `pdf`, and inspect console/network logs.".into(),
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
    /// Dispatches each `BrowserAction` through a heap-boxed domain handler (`Box::pin`) so
    /// unrelated action futures (e.g. `Flow` HTTP replay, `Diff` PNG comparison, `Open` launch)
    /// never inflate a single monolithic async stack frame on Tokio worker threads.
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
            BrowserAction::Open => Box::pin(self.handle_open_action(ctx, args, ws)).await,
            BrowserAction::Status
            | BrowserAction::Show
            | BrowserAction::Hide
            | BrowserAction::Close => Box::pin(self.handle_lifecycle_action(action)).await,
            BrowserAction::Navigate
            | BrowserAction::Back
            | BrowserAction::Forward
            | BrowserAction::Reload => {
                Box::pin(self.handle_navigation_action(ctx, action, args, max_chars, ws)).await
            }
            BrowserAction::Tabs
            | BrowserAction::SwitchTab
            | BrowserAction::CloseTab
            | BrowserAction::SuspendIdle => {
                Box::pin(self.handle_tabs_action(action, args, ws)).await
            }
            BrowserAction::Tree | BrowserAction::Extract => {
                Box::pin(self.handle_read_action(action, args, max_chars, ws)).await
            }
            BrowserAction::Inspect => {
                Box::pin(self.handle_inspect_action(args, max_chars, ws)).await
            }
            BrowserAction::Diff => {
                Box::pin(self.handle_diff_action(ctx, args, max_chars, ws)).await
            }
            BrowserAction::Click
            | BrowserAction::Hover
            | BrowserAction::MoveCursor
            | BrowserAction::DragDrop
            | BrowserAction::Scroll
            | BrowserAction::PressKey => {
                Box::pin(self.handle_pointer_action(action, args, ws)).await
            }
            BrowserAction::Type
            | BrowserAction::FillForm
            | BrowserAction::Select
            | BrowserAction::UploadFile
            | BrowserAction::WaitFor => {
                Box::pin(self.handle_form_action(ctx, action, args, ws)).await
            }
            BrowserAction::Dialog
            | BrowserAction::Downloads
            | BrowserAction::State
            | BrowserAction::Route
            | BrowserAction::Emulate
            | BrowserAction::Frame => {
                Box::pin(self.handle_session_state_action(action, args, ws)).await
            }
            BrowserAction::Network
            | BrowserAction::Console
            | BrowserAction::Cookies => {
                Box::pin(self.handle_telemetry_action(ctx, action, args, max_chars, ws)).await
            }
            BrowserAction::Screenshot | BrowserAction::Pdf => {
                Box::pin(self.handle_capture_action(ctx, action, args, ws)).await
            }
            BrowserAction::EvalJs
            | BrowserAction::Cdp
            | BrowserAction::PageAgent
            | BrowserAction::DevTools => {
                Box::pin(self.handle_scripting_action(action, args, max_chars, ws)).await
            }
            BrowserAction::Flow => {
                Box::pin(self.handle_flow_action(ctx, args, max_chars, ws)).await
            }
            BrowserAction::Bookmarks
            | BrowserAction::Credentials
            | BrowserAction::History => {
                Box::pin(self.handle_profile_action(action, args, ws)).await
            }
            BrowserAction::Batch => {
                Box::pin(self.handle_batch_action(ctx, args, max_chars, ws)).await
            }
        }
    }

    #[inline(never)]
    async fn handle_lifecycle_action(&self, action: BrowserAction) -> Result<ToolOutput> {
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
            BrowserAction::Close => {
                let closed = self.manager.close().await?;
                Ok(ToolOutput::ok(match closed {
                    true => "ZBrowser closed and reclaimed to 0 MB RAM.",
                    false => "ZBrowser was already hibernated (0 MB RAM).",
                }))
            }
            _ => Err(ZenkoError::Tool("unexpected lifecycle action".into())),
        }
    }

    #[inline(never)]
    async fn handle_open_action(
        &self,
        ctx: &ToolContext,
        args: &Value,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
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
        let resolved_url = args
            .get("url")
            .and_then(Value::as_str)
            .map(|raw| resolve_browser_preview_url(raw, ctx));
        let url = resolved_url.as_deref();
        let resource_policy = args
            .get("resource_policy")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let viewport = match (
            args.get("viewport_width").and_then(Value::as_u64),
            args.get("viewport_height").and_then(Value::as_u64),
        ) {
            (Some(w), Some(h)) => Some((w as u32, h as u32)),
            _ => None,
        };
        let (st, applied_policy) = match resource_policy {
            Some(rp) => {
                let _ = self
                    .manager
                    .open(mode, backend, profile, cdp_url, viewport, None)
                    .await?;
                let pol_val = self.manager.apply_resource_policy(rp, ws).await?;
                if let Some(target_url) = url.filter(|u| !u.trim().is_empty()) {
                    let _ = self.manager.navigate(target_url, false, ws, false).await?;
                }
                let updated = self.manager.status().await;
                (updated, Some(pol_val))
            }
            None => (
                self.manager
                    .open(mode, backend, profile, cdp_url, viewport, url)
                    .await?,
                None,
            ),
        };
        let policy_note = applied_policy
            .as_ref()
            .and_then(|v| v.get("resource_policy").and_then(Value::as_str))
            .map(|p| format!(", resource_policy={p}"))
            .unwrap_or_default();
        let mut out = ToolOutput::ok(format!(
            "ZBrowser ready (backend={}, mode={}, profile={}, tabs={}, url={}{policy_note}).",
            st.backend,
            st.mode.as_str(),
            st.profile,
            st.tab_count,
            st.active_url.as_deref().unwrap_or("about:blank")
        ));
        let mut meta = serde_json::to_value(&st).unwrap_or_else(|_| json!({}));
        if let (Some(pol), Some(obj)) = (applied_policy, meta.as_object_mut()) {
            obj.insert("resource_policy".into(), pol);
        }
        out.metadata = Some(meta);
        Ok(out)
    }

    #[inline(never)]
    async fn handle_navigation_action(
        &self,
        ctx: &ToolContext,
        action: BrowserAction,
        args: &Value,
        max_chars: usize,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
        match action {
            BrowserAction::Navigate => {
                let raw_url = args
                    .get("url")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ZenkoError::Tool("`navigate` requires `url`".into()))?;
                let resolved_url = resolve_browser_preview_url(raw_url, ctx);
                let new_tab = args.get("new_tab").and_then(Value::as_bool).unwrap_or(false);
                let isolated = args.get("isolated").and_then(Value::as_bool).unwrap_or(false);
                let (final_url, title, tab) = self
                    .manager
                    .navigate(&resolved_url, new_tab, ws, isolated)
                    .await?;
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
            _ => Err(ZenkoError::Tool("unexpected navigation action".into())),
        }
    }

    #[inline(never)]
    async fn handle_tabs_action(
        &self,
        action: BrowserAction,
        args: &Value,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
        match action {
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
            _ => Err(ZenkoError::Tool("unexpected tabs action".into())),
        }
    }

    #[inline(never)]
    async fn handle_read_action(
        &self,
        action: BrowserAction,
        args: &Value,
        max_chars: usize,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
        match action {
            BrowserAction::Tree => {
                let use_axtree = args
                    .get("axtree")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let query = args.get("query").and_then(Value::as_str).unwrap_or("");
                let role = args.get("role").and_then(Value::as_str).unwrap_or("");
                let limit = args
                    .get("limit")
                    .and_then(Value::as_u64)
                    .filter(|&n| n > 0)
                    .map(|n| n as usize);
                let val = if use_axtree {
                    let wait_stable = args
                        .get("wait_stable")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    self.manager
                        .snapshot_axtree_with_limit(query, role, max_chars, limit, wait_stable, ws)
                        .await?
                } else {
                    let payload = json!({
                        "diff": args.get("diff").and_then(Value::as_bool).unwrap_or(false),
                        "query": query,
                        "role": role,
                        "viewportOnly": args.get("viewport_only").and_then(Value::as_bool).unwrap_or(false),
                        "maxChars": max_chars,
                        "limit": limit,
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
            _ => Err(ZenkoError::Tool("unexpected read action".into())),
        }
    }

    #[inline(never)]
    async fn handle_inspect_action(
        &self,
        args: &Value,
        max_chars: usize,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
        let audit_mode = args
            .get("audit_mode")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty());
        if args.get("audit").and_then(Value::as_bool).unwrap_or(false) || audit_mode.is_some() {
            let mode = audit_mode.as_deref().unwrap_or("layout");
            let val = match mode {
                "taste_responsive" | "responsive" => {
                    self.manager
                        .taste_audit_responsive(
                            ZBROWSER_AUDIT_MAX_FINDINGS,
                            ZBROWSER_WCAG_AA_NORMAL_RATIO,
                            ZBROWSER_WCAG_AA_LARGE_RATIO,
                            ws,
                        )
                        .await?
                }
                "taste" => {
                    let payload = json!({
                        "maxFindings": ZBROWSER_AUDIT_MAX_FINDINGS,
                        "minContrastNormal": ZBROWSER_WCAG_AA_NORMAL_RATIO,
                        "minContrastLarge": ZBROWSER_WCAG_AA_LARGE_RATIO,
                    });
                    self.manager
                        .call_bridge_method(
                            "tasteAudit",
                            payload,
                            ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                            ws,
                        )
                        .await?
                }
                _ => {
                    let payload = json!({
                        "maxFindings": ZBROWSER_AUDIT_MAX_FINDINGS,
                        "minContrastNormal": ZBROWSER_WCAG_AA_NORMAL_RATIO,
                        "minContrastLarge": ZBROWSER_WCAG_AA_LARGE_RATIO,
                    });
                    self.manager
                        .call_bridge_method(
                            "auditLayout",
                            payload,
                            ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS,
                            ws,
                        )
                        .await?
                }
            };
            let mut rendered = serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into());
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
            "role": args.get("role").and_then(Value::as_str),
            "name": args.get("name").and_then(Value::as_str),
            "placeholder": args.get("placeholder").and_then(Value::as_str),
            "exact": args.get("exact").and_then(Value::as_bool).unwrap_or(false),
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

    #[inline(never)]
    async fn handle_diff_action(
        &self,
        ctx: &ToolContext,
        args: &Value,
        max_chars: usize,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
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
                tokio::fs::create_dir_all(&dir).await?;
                let slug = sanitize_artifact_slug(name);
                let fname = format!(
                    "zbrowser_diff_{slug}_{}.png",
                    Utc::now().format("%Y%m%dT%H%M%S%.3fZ")
                );
                let fpath = dir.join(&fname);
                tokio::fs::write(&fpath, &png_bytes).await?;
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

    #[inline(never)]
    async fn handle_pointer_action(
        &self,
        action: BrowserAction,
        args: &Value,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
        match action {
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
                let click_count =
                    match args.get("double_click").and_then(Value::as_bool).unwrap_or(false) {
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
                            "role": args.get("role").and_then(Value::as_str),
                            "name": args.get("name").and_then(Value::as_str),
                            "placeholder": args.get("placeholder").and_then(Value::as_str),
                            "exact": args.get("exact").and_then(Value::as_bool).unwrap_or(false),
                            "force": args.get("force").and_then(Value::as_bool).unwrap_or(false),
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
                    "role": args.get("role").and_then(Value::as_str),
                    "name": args.get("name").and_then(Value::as_str),
                    "placeholder": args.get("placeholder").and_then(Value::as_str),
                    "exact": args.get("exact").and_then(Value::as_bool).unwrap_or(false),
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
            _ => Err(ZenkoError::Tool("unexpected pointer action".into())),
        }
    }

    #[inline(never)]
    async fn handle_form_action(
        &self,
        ctx: &ToolContext,
        action: BrowserAction,
        args: &Value,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
        match action {
            BrowserAction::Type => {
                let text = args
                    .get("text")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("`type` requires `text`".into()))?;
                let payload = json!({
                    "ref": args.get("ref").and_then(Value::as_str),
                    "index": args.get("index").and_then(Value::as_u64),
                    "selector": args.get("selector").and_then(Value::as_str),
                    "role": args.get("role").and_then(Value::as_str),
                    "name": args.get("name").and_then(Value::as_str),
                    "placeholder": args.get("placeholder").and_then(Value::as_str),
                    "exact": args.get("exact").and_then(Value::as_bool).unwrap_or(false),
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
                    "role": args.get("role").and_then(Value::as_str),
                    "name": args.get("name").and_then(Value::as_str),
                    "exact": args.get("exact").and_then(Value::as_bool).unwrap_or(false),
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
                    let jailed = crate::jail::resolve_readable_path_for_session(
                        &ctx.workspace_dir,
                        &ctx.hub_dir,
                        &ctx.data_dir,
                        &ctx.session_id,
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
            _ => Err(ZenkoError::Tool("unexpected form action".into())),
        }
    }

    #[inline(never)]
    async fn handle_session_state_action(
        &self,
        action: BrowserAction,
        args: &Value,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
        match action {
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
                let resource_policy = args
                    .get("resource_policy")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty());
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
                let mut val = self.manager.emulate(&spec, ws).await?;
                if let Some(rp) = resource_policy {
                    let pol_res = self.manager.apply_resource_policy(rp, ws).await?;
                    if let Some(obj) = val.as_object_mut() {
                        if let Some(applied) = obj.get_mut("applied").and_then(Value::as_object_mut)
                            && let Some(canon) = pol_res.get("resource_policy").cloned()
                        {
                            applied.insert("resource_policy".into(), canon);
                        }
                        obj.insert("resource_policy".into(), pol_res);
                    }
                }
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
            _ => Err(ZenkoError::Tool("unexpected session state action".into())),
        }
    }

    #[inline(never)]
    async fn handle_telemetry_action(
        &self,
        ctx: &ToolContext,
        action: BrowserAction,
        args: &Value,
        max_chars: usize,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
        match action {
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
                    tokio::fs::create_dir_all(&dir).await?;
                    let fname = format!("{slug}.har");
                    let fpath = dir.join(&fname);
                    let pretty = serde_json::to_string_pretty(&har)?;
                    tokio::fs::write(&fpath, pretty).await?;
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
            _ => Err(ZenkoError::Tool("unexpected telemetry action".into())),
        }
    }

    #[inline(never)]
    async fn handle_capture_action(
        &self,
        ctx: &ToolContext,
        action: BrowserAction,
        args: &Value,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
        match action {
            BrowserAction::Screenshot => {
                let annotated = args.get("annotated").and_then(Value::as_bool).unwrap_or(false);
                let full_page = args.get("full_page").and_then(Value::as_bool).unwrap_or(false);
                let (png, url, title, visual_summary) =
                    self.manager.screenshot(annotated, full_page, ws).await?;
                let dir = ctx.hub_dir.join(HUB_SUBDIR_MEDIA_IMAGES);
                tokio::fs::create_dir_all(&dir).await?;
                let filename = format!("zbrowser_{}.png", Utc::now().format("%Y%m%dT%H%M%S%.3fZ"));
                let file_path = dir.join(&filename);
                tokio::fs::write(&file_path, &png).await?;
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
                tokio::fs::create_dir_all(&dir).await?;
                let filename = format!("zbrowser_{}.pdf", Utc::now().format("%Y%m%dT%H%M%S%.3fZ"));
                let file_path = dir.join(&filename);
                tokio::fs::write(&file_path, &pdf).await?;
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
            _ => Err(ZenkoError::Tool("unexpected capture action".into())),
        }
    }

    #[inline(never)]
    async fn handle_scripting_action(
        &self,
        action: BrowserAction,
        args: &Value,
        max_chars: usize,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
        match action {
            BrowserAction::EvalJs => {
                let expr = ["expression", "script", "js", "code"]
                    .iter()
                    .find_map(|k| {
                        args.get(*k)
                            .and_then(Value::as_str)
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                    })
                    .ok_or_else(|| {
                        ZenkoError::Tool(
                            "`eval_js` requires `expression` (or alias `script` / `js` / `code`)"
                                .into(),
                        )
                    })?;
                let timeout_secs = args
                    .get("timeout_ms")
                    .and_then(Value::as_u64)
                    .map(|ms| ms.div_ceil(1000).clamp(2, ZBROWSER_MAX_ACTION_TIMEOUT_SECS))
                    .unwrap_or(ZBROWSER_DEFAULT_ACTION_TIMEOUT_SECS);
                let val = self
                    .manager
                    .eval_js_with_timeout(expr, timeout_secs, ws)
                    .await?;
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
                    "maxChars": max_chars,
                    "name": args.get("name").and_then(Value::as_str),
                    "params": args.get("params").cloned().unwrap_or_else(|| json!({})),
                    "submit": args.get("submit").and_then(Value::as_bool).unwrap_or(true),
                    "steps": args.get("page_agent_steps").or_else(|| args.get("steps")).cloned().unwrap_or_else(|| json!([])),
                });
                let val = self.manager.page_agent(op, payload, ws).await?;
                if val.get("ok").and_then(Value::as_bool) == Some(false) {
                    let err = val
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("page_agent action failed");
                    let mut out = ToolOutput::err(format!("PageAgent ({op}) failed: {err}"));
                    out.metadata = Some(val);
                    return Ok(out);
                }
                let text = match op.trim().to_ascii_lowercase().as_str() {
                    "tools" | "webmcp" | "list_tools" => {
                        let tools = val
                            .get("tools")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        match tools.is_empty() {
                            true => format!(
                                "WebMCP Tools (0) on {}: page exposes no `navigator.modelContext`/`document.modelContext` or `<form toolname>` tools.",
                                val.get("url").and_then(Value::as_str).unwrap_or("")
                            ),
                            false => {
                                let lines: Vec<String> = tools
                                    .iter()
                                    .map(|t| {
                                        let tname = t.get("name").and_then(Value::as_str).unwrap_or("");
                                        let src = t.get("source").and_then(Value::as_str).unwrap_or("");
                                        let desc = t.get("description").and_then(Value::as_str).unwrap_or("");
                                        format!("- `{tname}` [{src}]: {desc}")
                                    })
                                    .collect();
                                format!(
                                    "WebMCP Tools ({}) on {}:\n{}\n\nInvoke with `zbrowser(action=\"page_agent\", page_agent_op=\"call_tool\", name=\"<tool>\", params={{...}})`.",
                                    tools.len(),
                                    val.get("url").and_then(Value::as_str).unwrap_or(""),
                                    lines.join("\n")
                                )
                            }
                        }
                    }
                    "call_tool" | "invoke_tool" => {
                        let tool_name = val.get("tool").and_then(Value::as_str).unwrap_or("tool");
                        let cs = val.get("change_summary").and_then(Value::as_str).unwrap_or("");
                        let body = serde_json::to_string_pretty(&val.get("result").cloned().unwrap_or_else(|| val.clone()))
                            .unwrap_or_else(|_| "{}".into());
                        match cs.is_empty() {
                            true => format!("WebMCP `{tool_name}` result:\n{body}"),
                            false => format!("WebMCP `{tool_name}` result:\n{cs}\n\n{body}"),
                        }
                    }
                    _ => val
                        .get("summary")
                        .and_then(Value::as_str)
                        .map(String::from)
                        .unwrap_or_else(|| {
                            serde_json::to_string_pretty(&val).unwrap_or_else(|_| "{}".into())
                        }),
                };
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
            _ => Err(ZenkoError::Tool("unexpected scripting action".into())),
        }
    }

    #[inline(never)]
    async fn handle_flow_action(
        &self,
        ctx: &ToolContext,
        args: &Value,
        max_chars: usize,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
        let op = args
            .get("flow_op")
            .or_else(|| args.get("op"))
            .and_then(Value::as_str)
            .unwrap_or("discover")
            .trim()
            .to_ascii_lowercase();
        match op.as_str() {
            "list" => {
                let flows = list_saved_flows(&ctx.hub_dir)?;
                if flows.is_empty() {
                    return Ok(ToolOutput::ok(
                        "Saved API Flows (0): none yet. Browse a page and run `zbrowser(action=\"flow\", flow_op=\"discover\")` then `flow_op=\"save\"`.",
                    ));
                }
                let lines: Vec<String> = flows
                    .iter()
                    .map(|f| {
                        let pnames: Vec<&str> = f.params.iter().map(|p| p.name.as_str()).collect();
                        format!(
                            "- `{}`: {} {} (params=[{}])",
                            f.name,
                            f.method,
                            f.url_template,
                            pnames.join(", ")
                        )
                    })
                    .collect();
                let mut out = ToolOutput::ok(format!(
                    "Saved API Flows ({}):\n{}",
                    flows.len(),
                    lines.join("\n")
                ));
                out.metadata = serde_json::to_value(&flows).ok();
                Ok(out)
            }
            "save" => {
                let name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZenkoError::Tool("`flow(flow_op=\"save\")` requires `name`".into())
                    })?;
                let filter = args
                    .get("pattern")
                    .or_else(|| args.get("url"))
                    .or_else(|| args.get("query"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let (page_url, candidates) = self.manager.discover_flows(filter, 80, ws).await?;
                let chosen = candidates.first().ok_or_else(|| {
                    ZenkoError::Tool(format!(
                        "No captured first-party API endpoints matched `{filter}`. Interact with the page first, then run `flow(flow_op=\"discover\")`."
                    ))
                })?;
                let (saved, hub_path) =
                    save_flow_to_hub(&ctx.hub_dir, name, &page_url, chosen, &BTreeMap::new())?;
                let pnames: Vec<&str> = saved.params.iter().map(|p| p.name.as_str()).collect();
                let mut out = ToolOutput::ok(format!(
                    "Saved API flow `{}` -> `{hub_path}`\n{} {}\nParams: [{}]\nReplay directly at 0 MB browser RAM via `zbrowser(action=\"flow\", flow_op=\"replay\", name=\"{}\", params={{...}})`.",
                    saved.name,
                    saved.method,
                    saved.url_template,
                    pnames.join(", "),
                    saved.name
                ));
                out.metadata = serde_json::to_value(&saved).ok();
                Ok(out)
            }
            "replay" => {
                let name = args
                    .get("name")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZenkoError::Tool("`flow(flow_op=\"replay\")` requires `name`".into())
                    })?;
                let saved = load_saved_flow(&ctx.hub_dir, name)?;
                let mut overrides: BTreeMap<String, String> = BTreeMap::new();
                if let Some(obj) = args.get("params").and_then(Value::as_object) {
                    for (k, v) in obj {
                        let sval = match v {
                            Value::String(s) => s.clone(),
                            Value::Number(n) => n.to_string(),
                            Value::Bool(b) => b.to_string(),
                            other => other.to_string(),
                        };
                        overrides.insert(k.clone(), sval);
                    }
                }
                let final_url = render_flow_url(&saved.url_template, &saved.params, &overrides);
                verify_url_safe(&final_url).await?;
                let client = build_ssrf_safe_http_client()?;
                let method = reqwest::Method::from_bytes(saved.method.as_bytes())
                    .unwrap_or(reqwest::Method::GET);
                let mut req = client
                    .request(method, &final_url)
                    .header("User-Agent", DEFAULT_WEB_FETCH_USER_AGENT);
                for (hk, hv) in &saved.headers {
                    req = req.header(hk.as_str(), hv.as_str());
                }
                if args
                    .get("use_cookies")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                    && let Some(cookie_hdr) = self.manager.cookies_header_for_url(&final_url).await
                {
                    req = req.header("Cookie", cookie_hdr);
                }
                if let Some(body) = args.get("body").and_then(Value::as_str) {
                    req = req.body(body.to_string());
                }
                let t0 = std::time::Instant::now();
                let resp = req
                    .send()
                    .await
                    .map_err(|e| ZenkoError::Tool(format!("flow replay failed: {e}")))?;
                let status = resp.status().as_u16();
                let elapsed_ms = t0.elapsed().as_millis() as u64;
                let bytes = read_bounded_response_bytes(
                    resp,
                    zenko_core::DEFAULT_WEB_FETCH_MAX_BYTES,
                )
                .await
                .map_err(|e| ZenkoError::Tool(format!("flow replay read failed: {e}")))?;
                let raw_text = String::from_utf8_lossy(&bytes);
                let cleaned = self
                    .manager
                    .scrub_text(&sanitize_untrusted_markup(&raw_text));
                let mut body_out = match serde_json::from_str::<Value>(&cleaned) {
                    Ok(v) => serde_json::to_string_pretty(&v).unwrap_or(cleaned),
                    Err(_) => cleaned,
                };
                if body_out.len() > max_chars {
                    let cut = body_out.floor_char_boundary(max_chars.saturating_sub(24));
                    body_out.truncate(cut);
                    body_out.push_str("\n…[truncated at max_chars]");
                }
                let msg = format!(
                    "Flow `{}` replay ({} {} -> HTTP {} in {}ms, direct HTTP):\n\n{body_out}",
                    saved.name, saved.method, final_url, status, elapsed_ms
                );
                let mut out = match status >= 400 {
                    true => ToolOutput::err(msg),
                    false => ToolOutput::ok(msg),
                };
                out.metadata = Some(json!({
                    "flow": saved.name,
                    "method": saved.method,
                    "url": final_url,
                    "status": status,
                    "elapsed_ms": elapsed_ms,
                }));
                Ok(out)
            }
            _ => {
                let filter = args
                    .get("pattern")
                    .or_else(|| args.get("query"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(60);
                let (page_url, candidates) =
                    self.manager.discover_flows(filter, limit, ws).await?;
                if candidates.is_empty() {
                    return Ok(ToolOutput::ok(format!(
                        "API Flow Discover (page={page_url}): 0 first-party API endpoints captured yet. Interact with the page (search/paginate/click) so XHR/fetch traffic fires, then re-run `flow(flow_op=\"discover\")`."
                    )));
                }
                let lines: Vec<String> = candidates
                    .iter()
                    .take(12)
                    .enumerate()
                    .map(|(i, ep)| {
                        let pnames: Vec<&str> =
                            ep.params.iter().map(|p| p.name.as_str()).collect();
                        let party = match ep.first_party {
                            true => "1st-party",
                            false => "3rd-party",
                        };
                        format!(
                            "{}. [score={}] {} {} ({}, HTTP {}, {}, {:.0}ms, params=[{}])",
                            i + 1,
                            ep.score,
                            ep.method,
                            ep.url_template,
                            party,
                            ep.status,
                            ep.mime,
                            ep.ms,
                            pnames.join(", ")
                        )
                    })
                    .collect();
                let mut out = ToolOutput::ok(format!(
                    "Discovered {} API flow candidate(s) on {}:\n{}\n\nSave any candidate via `zbrowser(action=\"flow\", flow_op=\"save\", name=\"<slug>\", pattern=\"<substring>\")`.",
                    candidates.len(),
                    page_url,
                    lines.join("\n")
                ));
                out.metadata = serde_json::to_value(&candidates).ok();
                Ok(out)
            }
        }
    }

    #[inline(never)]
    async fn handle_profile_action(
        &self,
        action: BrowserAction,
        args: &Value,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
        match action {
            BrowserAction::Bookmarks => {
                let op = args
                    .get("bookmark_op")
                    .or_else(|| args.get("op"))
                    .and_then(Value::as_str)
                    .unwrap_or("list")
                    .trim()
                    .to_ascii_lowercase();
                match op.as_str() {
                    "add" | "save" => {
                        let raw_url = args.get("url").and_then(Value::as_str).map(str::trim);
                        let (url, fallback_title) = match raw_url.filter(|s| !s.is_empty()) {
                            Some(u) => (u.to_string(), None),
                            None => {
                                let info = self
                                    .manager
                                    .call_bridge_method("info", json!({}), 6, ws)
                                    .await
                                    .unwrap_or(Value::Null);
                                (
                                    info.get("url")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_string(),
                                    info.get("title").and_then(Value::as_str).map(String::from),
                                )
                            }
                        };
                        let title = args
                            .get("name")
                            .or_else(|| args.get("label"))
                            .and_then(Value::as_str)
                            .or(fallback_title.as_deref());
                        let folder = args.get("folder").and_then(Value::as_str);
                        let bm = self.manager.bookmarks_add(&url, title, folder, Vec::new())?;
                        let mut out = ToolOutput::ok(format!(
                            "Bookmarked `{}` -> {} (id={})",
                            bm.title, bm.url, bm.id
                        ));
                        out.metadata = serde_json::to_value(&bm).ok();
                        Ok(out)
                    }
                    "remove" | "delete" => {
                        let key = args
                            .get("name")
                            .or_else(|| args.get("url"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let removed = self.manager.bookmarks_remove(key)?;
                        Ok(ToolOutput::ok(match removed {
                            true => format!("Removed bookmark `{key}`."),
                            false => format!("Bookmark `{key}` not found."),
                        }))
                    }
                    "open" => {
                        let q = args
                            .get("query")
                            .or_else(|| args.get("name"))
                            .or_else(|| args.get("url"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let matches = self.manager.bookmarks_list(q);
                        let bm = matches.first().ok_or_else(|| {
                            ZenkoError::NotFound(format!("no bookmark matching `{q}`"))
                        })?;
                        let new_tab = args.get("new_tab").and_then(Value::as_bool).unwrap_or(false);
                        let (final_url, title, tab) =
                            self.manager.navigate(&bm.url, new_tab, ws, false).await?;
                        let mut out = ToolOutput::ok(format!(
                            "Opened bookmark `{}` -> {} ({}) in tab #{}.",
                            bm.title, final_url, title, tab.index
                        ));
                        out.metadata = Some(json!({"bookmark": bm, "tab": tab}));
                        Ok(out)
                    }
                    _ => {
                        let q = args.get("query").and_then(Value::as_str).unwrap_or("");
                        let list = self.manager.bookmarks_list(q);
                        if list.is_empty() {
                            return Ok(ToolOutput::ok("Bookmarks (0): none saved yet."));
                        }
                        let lines: Vec<String> = list
                            .iter()
                            .take(40)
                            .map(|b| {
                                let fld = match b.folder.is_empty() {
                                    true => String::new(),
                                    false => format!(" [{}]", b.folder),
                                };
                                format!("- `{}`{fld}: {} (id={})", b.title, b.url, b.id)
                            })
                            .collect();
                        let mut out = ToolOutput::ok(format!(
                            "Bookmarks ({}):\n{}",
                            list.len(),
                            lines.join("\n")
                        ));
                        out.metadata = serde_json::to_value(&list).ok();
                        Ok(out)
                    }
                }
            }
            BrowserAction::Credentials => {
                let op = args
                    .get("credential_op")
                    .or_else(|| args.get("op"))
                    .and_then(Value::as_str)
                    .unwrap_or("list")
                    .trim()
                    .to_ascii_lowercase();
                match op.as_str() {
                    "save" => {
                        let domain = args
                            .get("url")
                            .or_else(|| args.get("name"))
                            .and_then(Value::as_str)
                            .ok_or_else(|| {
                                ZenkoError::Tool(
                                    "`credentials(save)` requires `url` (or domain in `name`)".into(),
                                )
                            })?;
                        let username = args
                            .get("username")
                            .and_then(Value::as_str)
                            .ok_or_else(|| {
                                ZenkoError::Tool("`credentials(save)` requires `username`".into())
                            })?;
                        let password = args
                            .get("password")
                            .and_then(Value::as_str)
                            .ok_or_else(|| {
                                ZenkoError::Tool("`credentials(save)` requires `password`".into())
                            })?;
                        let label = args.get("label").and_then(Value::as_str);
                        let remember = args
                            .get("remember_session")
                            .and_then(Value::as_bool)
                            .unwrap_or(true);
                        let meta = self.manager.saved_logins_save(
                            domain, username, password, label, remember,
                        )?;
                        let mut out = ToolOutput::ok(format!(
                            "Saved encrypted login for `{}` ({}, id={}) into Zenko's AES-256-GCM SecretVault.",
                            meta.domain, meta.username, meta.id
                        ));
                        out.metadata = serde_json::to_value(&meta).ok();
                        Ok(out)
                    }
                    "delete" | "remove" => {
                        let key = args
                            .get("name")
                            .or_else(|| args.get("url"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let removed = self.manager.saved_logins_delete(key)?;
                        Ok(ToolOutput::ok(match removed {
                            true => format!("Deleted encrypted login `{key}` from SecretVault."),
                            false => format!("No saved login found matching `{key}`."),
                        }))
                    }
                    "autofill" | "fill" => {
                        let key = args
                            .get("name")
                            .or_else(|| args.get("url"))
                            .and_then(Value::as_str);
                        let username = args.get("username").and_then(Value::as_str);
                        let submit = args.get("submit").and_then(Value::as_bool).unwrap_or(false);
                        let val = self
                            .manager
                            .autofill_saved_login(key, username, submit, ws)
                            .await?;
                        Ok(format_action_receipt("AutofillLogin", val))
                    }
                    _ => {
                        let q = args
                            .get("query")
                            .or_else(|| args.get("url"))
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let list = self.manager.saved_logins_list(q);
                        if list.is_empty() {
                            return Ok(ToolOutput::ok(
                                "Saved Logins (0): none stored in SecretVault yet. Save logins in WebUI Settings -> Browser or `credentials(credential_op=\"save\")`.",
                            ));
                        }
                        let lines: Vec<String> = list
                            .iter()
                            .map(|m| {
                                format!(
                                    "- `{}`: user=`{}` (label=\"{}\", id={}, password=[ENCRYPTED_IN_VAULT])",
                                    m.domain, m.username, m.label, m.id
                                )
                            })
                            .collect();
                        let mut out = ToolOutput::ok(format!(
                            "Saved Encrypted Logins ({}):\n{}\n\nAutofill securely without exposing passwords via `zbrowser(action=\"credentials\", credential_op=\"autofill\", name=\"<domain_or_id>\", submit=true)`.",
                            list.len(),
                            lines.join("\n")
                        ));
                        out.metadata = serde_json::to_value(&list).ok();
                        Ok(out)
                    }
                }
            }
            BrowserAction::History => {
                let op = args
                    .get("history_op")
                    .or_else(|| args.get("op"))
                    .and_then(Value::as_str)
                    .unwrap_or("list")
                    .trim()
                    .to_ascii_lowercase();
                if op == "clear" {
                    let count = self.manager.history_clear()?;
                    return Ok(ToolOutput::ok(format!(
                        "Cleared {count} browsing history entry(s)."
                    )));
                }
                let q = args.get("query").and_then(Value::as_str).unwrap_or("");
                let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(25) as usize;
                let list = self.manager.history_list(q, limit);
                if list.is_empty() {
                    return Ok(ToolOutput::ok("Browsing History (0): no matching visits."));
                }
                let lines: Vec<String> = list
                    .iter()
                    .map(|e| format!("- {} ({}x) — {}", e.url, e.visit_count, e.title))
                    .collect();
                let mut out = ToolOutput::ok(format!(
                    "Browsing History ({}):\n{}",
                    list.len(),
                    lines.join("\n")
                ));
                out.metadata = serde_json::to_value(&list).ok();
                Ok(out)
            }
            _ => Err(ZenkoError::Tool("unexpected profile action".into())),
        }
    }

    /// Ego-Lite / Lightpanda PandaScript-inspired single-turn batched multi-step execution
    /// and deterministic 0-token recipe persistence (`browser_recipes.json`).
    #[inline(never)]
    async fn handle_batch_action(
        &self,
        ctx: &ToolContext,
        args: &Value,
        max_chars: usize,
        ws: Option<&str>,
    ) -> Result<ToolOutput> {
        let op = args
            .get("recipe_op")
            .or_else(|| args.get("op"))
            .and_then(Value::as_str)
            .unwrap_or("run")
            .trim()
            .to_ascii_lowercase();

        match op.as_str() {
            "list" => {
                let q = args.get("query").and_then(Value::as_str).unwrap_or("");
                let list = self.manager.recipes_list(q);
                if list.is_empty() {
                    return Ok(ToolOutput::ok(
                        "Saved Browser Recipes (0): save one with `zbrowser(action=\"batch\", recipe_op=\"save\", name=\"...\", batch_steps=[...])`.",
                    ));
                }
                let lines: Vec<String> = list
                    .iter()
                    .map(|r| {
                        format!(
                            "- [{}] {} ({} step(s), {} run(s)) — {}",
                            r.id, r.name, r.steps.len(), r.run_count, r.description
                        )
                    })
                    .collect();
                let mut out = ToolOutput::ok(format!(
                    "Saved Browser Recipes ({}):\n{}",
                    list.len(),
                    lines.join("\n")
                ));
                out.metadata = serde_json::to_value(&list).ok();
                return Ok(out);
            }
            "delete" | "remove" => {
                let target = args
                    .get("name")
                    .or_else(|| args.get("id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let removed = self.manager.recipes_delete(target)?;
                return Ok(ToolOutput::ok(match removed {
                    true => format!("Deleted browser recipe `{target}`."),
                    false => format!("No browser recipe matched `{target}`."),
                }));
            }
            "save" => {
                let name = args.get("name").and_then(Value::as_str).unwrap_or("");
                let desc = args.get("description").and_then(Value::as_str);
                let steps = extract_batch_steps(args)?;
                let saved = self.manager.recipes_save(name, desc, steps)?;
                let mut out = ToolOutput::ok(format!(
                    "Saved deterministic browser recipe `{}` (`{}`) with {} step(s). Replay anytime with `zbrowser(action=\"batch\", recipe_op=\"replay\", name=\"{}\")`.",
                    saved.name,
                    saved.id,
                    saved.steps.len(),
                    saved.name
                ));
                out.metadata = serde_json::to_value(&saved).ok();
                return Ok(out);
            }
            "compile_recent" => {
                let name = args.get("name").and_then(Value::as_str).unwrap_or("");
                let desc = args.get("description").and_then(Value::as_str);
                let saved = self.manager.compile_recent_recipe(name, desc).await?;
                let mut out = ToolOutput::ok(format!(
                    "Compiled {} verified session step(s) into deterministic 0-token recipe `{}` (`{}`). Replay anytime with `zbrowser(action=\"batch\", recipe_op=\"replay\", name=\"{}\")`.",
                    saved.steps.len(),
                    saved.name,
                    saved.id,
                    saved.name
                ));
                out.metadata = serde_json::to_value(&saved).ok();
                return Ok(out);
            }
            _ => {}
        }

        // Parallel multi-tab fan-out extraction (`parallel_urls: [...]`) in 1 tool call.
        if op == "run"
            && let Some(urls_arr) = args.get("parallel_urls").and_then(Value::as_array)
            && !urls_arr.is_empty()
        {
            let urls: Vec<String> = urls_arr
                .iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect();
            let fmt = args
                .get("format")
                .and_then(Value::as_str)
                .unwrap_or("markdown");
            let per_page = (max_chars / urls.len().max(1)).clamp(600, 4_000);
            let res = self
                .manager
                .parallel_fanout_extract(&urls, per_page, fmt)
                .await?;
            let fetched = res.get("fetched").and_then(Value::as_u64).unwrap_or(0);
            let total = res.get("total").and_then(Value::as_u64).unwrap_or(0);
            let ms = res.get("elapsed_ms").and_then(Value::as_u64).unwrap_or(0);
            let mut blocks: Vec<String> = Vec::new();
            if let Some(pages) = res.get("pages").and_then(Value::as_array) {
                for (i, p) in pages.iter().enumerate() {
                    let u = p.get("url").and_then(Value::as_str).unwrap_or("");
                    if p.get("ok").and_then(Value::as_bool) == Some(true) {
                        let title = p.get("title").and_then(Value::as_str).unwrap_or("");
                        let content = p.get("content").and_then(Value::as_str).unwrap_or("");
                        blocks.push(format!("### {}. {} ({})\n{}", i + 1, title, u, content));
                    } else {
                        let err = p.get("error").and_then(Value::as_str).unwrap_or("failed");
                        blocks.push(format!("### {}. {} — ERROR: {}", i + 1, u, err));
                    }
                }
            }
            let mut out = ToolOutput::ok(format!(
                "Parallel browser fan-out: {fetched}/{total} page(s) in {ms}ms.\n\n{}",
                blocks.join("\n\n")
            ));
            out.metadata = Some(res);
            return Ok(out);
        }

        let (recipe_label, steps): (Option<String>, Vec<Value>) = match op.as_str() {
            "replay" => {
                let target = args
                    .get("name")
                    .or_else(|| args.get("id"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let rec = self.manager.recipes_get(target).ok_or_else(|| {
                    ZenkoError::NotFound(format!(
                        "browser recipe `{target}` not found — list saved recipes with `zbrowser(action=\"batch\", recipe_op=\"list\")`"
                    ))
                })?;
                self.manager.recipes_record_run(&rec.id);
                (Some(rec.name), rec.steps)
            }
            _ => (None, extract_batch_steps(args)?),
        };

        if steps.len() > ZBROWSER_BATCH_MAX_STEPS {
            return Err(ZenkoError::Tool(format!(
                "`batch` exceeds max {} steps (got {})",
                ZBROWSER_BATCH_MAX_STEPS,
                steps.len()
            )));
        }

        let stop_on_error = args
            .get("stop_on_error")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let started = std::time::Instant::now();
        let mut step_reports: Vec<Value> = Vec::with_capacity(steps.len());
        let mut trace_lines: Vec<String> = Vec::with_capacity(steps.len());
        let mut last_content = String::new();
        let mut all_ok = true;
        let mut executed = 0usize;

        for (idx, raw_step) in steps.iter().enumerate() {
            let mut step_args = raw_step.clone();
            if let Some(obj) = step_args.as_object_mut() {
                if !obj.contains_key("workspace")
                    && let Some(w) = ws
                {
                    obj.insert("workspace".into(), json!(w));
                }
            } else {
                return Err(ZenkoError::Tool(format!(
                    "batch step #{} must be a JSON object with an `action` field",
                    idx + 1
                )));
            }
            let raw_act = step_args
                .get("action")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    ZenkoError::Tool(format!("batch step #{} missing `action`", idx + 1))
                })?;
            let step_action = BrowserAction::parse(raw_act).ok_or_else(|| {
                ZenkoError::Tool(format!(
                    "batch step #{} has invalid action `{raw_act}`",
                    idx + 1
                ))
            })?;
            if step_action == BrowserAction::Batch {
                return Err(ZenkoError::Tool(format!(
                    "batch step #{}: nested `batch` calls are disallowed",
                    idx + 1
                )));
            }

            let step_t0 = std::time::Instant::now();
            executed += 1;
            match Box::pin(self.dispatch_action(ctx, step_action, &step_args, max_chars)).await {
                Ok(out) => {
                    let ms = step_t0.elapsed().as_millis() as u64;
                    let ok = !out.is_error;
                    let paused_by_human = out
                        .metadata
                        .as_ref()
                        .and_then(|m| m.get("paused_by_human"))
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let first_line = out
                        .content
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(160)
                        .collect::<String>();
                    trace_lines.push(format!(
                        "  {}. [{}] {} ({}ms) — {}",
                        idx + 1,
                        match ok {
                            true => "OK",
                            false => "ERR",
                        },
                        step_action.as_str(),
                        ms,
                        first_line
                    ));
                    step_reports.push(json!({
                        "step": idx + 1,
                        "action": step_action.as_str(),
                        "ok": ok,
                        "ms": ms,
                        "summary": first_line,
                    }));
                    last_content = out.content;
                    if paused_by_human {
                        all_ok = false;
                        break;
                    }
                    if !ok {
                        all_ok = false;
                        if stop_on_error {
                            break;
                        }
                    }
                }
                Err(err) => {
                    let ms = step_t0.elapsed().as_millis() as u64;
                    let msg = err.to_string();
                    trace_lines.push(format!(
                        "  {}. [ERR] {} ({}ms) — {}",
                        idx + 1,
                        step_action.as_str(),
                        ms,
                        msg
                    ));
                    step_reports.push(json!({
                        "step": idx + 1,
                        "action": step_action.as_str(),
                        "ok": false,
                        "ms": ms,
                        "error": msg,
                    }));
                    last_content = msg;
                    all_ok = false;
                    if stop_on_error {
                        break;
                    }
                }
            }
        }

        let total_ms = started.elapsed().as_millis() as u64;
        let header = match recipe_label.as_deref() {
            Some(name) => format!(
                "Browser recipe `{name}`: {executed}/{} step(s) in {total_ms}ms ({}).",
                steps.len(),
                match all_ok {
                    true => "PASS",
                    false => "STOPPED",
                }
            ),
            None => format!(
                "Browser batch: {executed}/{} step(s) in {total_ms}ms ({}).",
                steps.len(),
                match all_ok {
                    true => "PASS",
                    false => "STOPPED",
                }
            ),
        };
        let mut body = format!("{header}\n{}", trace_lines.join("\n"));
        if !last_content.is_empty() {
            body.push_str("\n\nFinal step output:\n");
            body.push_str(&last_content);
        }
        let mut out = match all_ok {
            true => ToolOutput::ok(body),
            false => ToolOutput::err(body),
        };
        out.metadata = Some(json!({
            "ok": all_ok,
            "recipe": recipe_label,
            "executed": executed,
            "total": steps.len(),
            "elapsed_ms": total_ms,
            "steps": step_reports,
        }));
        Ok(out)
    }
}

fn extract_batch_steps(args: &Value) -> Result<Vec<Value>> {
    let arr = args
        .get("batch_steps")
        .and_then(Value::as_array)
        .or_else(|| args.get("steps").and_then(Value::as_array))
        .ok_or_else(|| {
            ZenkoError::Tool(
                "`batch` requires a non-empty `batch_steps` array of step objects (e.g. `[{\"action\":\"navigate\",\"url\":\"...\"},{\"action\":\"tree\",\"axtree\":true}]`).".into(),
            )
        })?;
    if arr.is_empty() {
        return Err(ZenkoError::Tool(
            "`batch_steps` cannot be empty".into(),
        ));
    }
    Ok(arr.clone())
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
    let watchdog_hint = val
        .get("watchdog_hint")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    if !ok {
        let err = val
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("browser action failed");
        let mut msg = format!("{label} failed: {err}");
        if let Some(hint) = watchdog_hint {
            msg.push_str("\n\n");
            msg.push_str(hint);
        }
        let mut out = ToolOutput::err(msg);
        out.metadata = Some(val);
        return out;
    }
    let ui_diff = val.get("ui_diff").and_then(Value::as_str).unwrap_or("");
    let url = val.get("url").and_then(Value::as_str).unwrap_or("");
    let change_summary = val
        .get("change_summary")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let navigated = val
        .get("navigated")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut summary = match navigated {
        true => format!("{label} triggered navigation -> {url}."),
        false => format!("{label} succeeded (url={url})."),
    };
    if let Some(cs) = change_summary {
        summary.push('\n');
        summary.push_str(cs);
    }
    if let Some(hint) = watchdog_hint {
        summary.push('\n');
        summary.push_str(hint);
    }
    if !ui_diff.is_empty() {
        summary.push_str("\n\n");
        summary.push_str(ui_diff);
    }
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

const PREVIEW_EXT_KIND_TABLE: &[(&str, &str)] = &[
    ("glb", "model3d"),
    ("gltf", "model3d"),
    ("obj", "model3d"),
    ("stl", "model3d"),
    ("3mf", "model3d"),
    ("png", "image"),
    ("jpg", "image"),
    ("jpeg", "image"),
    ("webp", "image"),
    ("svg", "image"),
    ("gif", "image"),
    ("apng", "image"),
    ("mp4", "video"),
    ("m4v", "video"),
    ("webm", "video"),
    ("mov", "video"),
    ("mkv", "video"),
    ("mp3", "audio"),
    ("wav", "audio"),
    ("ogg", "audio"),
    ("opus", "audio"),
    ("flac", "audio"),
    ("m4a", "audio"),
    ("aac", "audio"),
    ("xlsx", "sheet"),
    ("xls", "sheet"),
    ("ods", "sheet"),
    ("csv", "sheet"),
    ("md", "markdown"),
    ("markdown", "markdown"),
    ("pdf", "document"),
    ("docx", "document"),
    ("doc", "document"),
    ("pptx", "document"),
    ("ppt", "document"),
    ("odp", "document"),
    ("odt", "document"),
    ("rtf", "document"),
    ("epub", "document"),
    ("blend", "document"),
    ("blend1", "document"),
    ("blend2", "document"),
];

fn percent_encode_query_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 16);
    for b in raw.bytes() {
        let is_unreserved =
            b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if is_unreserved {
            out.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

/// Automatically converts local `hub:...` or workspace previewable file paths into Zenko's
/// loopback Fullscreen Preview URL so `zbrowser(action="open", url="hub:zstudio/model.glb")`
/// works on the very first call without needing to reverse-engineer WebUI query parameters.
fn resolve_browser_preview_url(raw_url: &str, ctx: &ToolContext) -> String {
    let trimmed = raw_url.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("about:")
    {
        return trimmed.to_string();
    }

    let is_hub = trimmed.starts_with("hub:");
    let resolved = crate::jail::resolve_readable_path_for_session(
        &ctx.workspace_dir,
        &ctx.hub_dir,
        &ctx.data_dir,
        &ctx.session_id,
        trimmed,
        true,
    );
    let Ok(file_path) = resolved else {
        return trimmed.to_string();
    };
    if !is_hub && !file_path.is_file() {
        return trimmed.to_string();
    }

    let title = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("Preview");
    let ext = file_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let kind = PREVIEW_EXT_KIND_TABLE
        .iter()
        .find_map(|&(e, k)| (e == ext).then_some(k))
        .unwrap_or("code");

    let canonical_path = if is_hub {
        trimmed.to_string()
    } else if let Ok(rel_hub) = file_path.strip_prefix(&ctx.hub_dir) {
        format!("hub:{}", rel_hub.display())
    } else {
        trimmed.to_string()
    };

    let port = std::env::var("ZENKO_WEBUI_PORT")
        .ok()
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(zenko_core::DEFAULT_WEBUI_PORT);

    format!(
        "http://{}:{port}/?zenko_preview=fullscreen&kind={kind}&path={}&title={}&ext={}",
        zenko_core::DEFAULT_WEBUI_BIND,
        percent_encode_query_component(&canonical_path),
        percent_encode_query_component(title),
        percent_encode_query_component(&ext),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::RwLock;
    use tokio::sync::Notify;
    use zenko_core::{BrowserConfig, SecretVault};

    #[test]
    fn resolve_browser_preview_url_maps_hub_assets_and_preserves_http_urls() {
        let tmp = std::env::temp_dir().join(format!("zenko_zbrowser_prev_{}", zenko_core::new_id()));
        let zstudio_dir = tmp.join("zstudio");
        std::fs::create_dir_all(&zstudio_dir).expect("mkdir");
        std::fs::write(zstudio_dir.join("cat.glb"), b"glTF").expect("write glb");
        let ctx = test_ctx(&tmp);

        assert_eq!(
            resolve_browser_preview_url("https://example.com/a?b=1", &ctx),
            "https://example.com/a?b=1"
        );
        let resolved = resolve_browser_preview_url("hub:zstudio/cat.glb", &ctx);
        assert!(resolved.starts_with("http://127.0.0.1:"));
        assert!(resolved.contains("zenko_preview=fullscreen"));
        assert!(resolved.contains("kind=model3d"));
        assert!(resolved.contains("path=hub%3Azstudio%2Fcat.glb"));
        assert!(resolved.contains("ext=glb"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    fn test_ctx(tmp: &std::path::Path) -> ToolContext {
        ToolContext {
            session_id: "sess_test".into(),
            workspace_dir: tmp.to_path_buf(),
            data_dir: tmp.to_path_buf(),
            hub_dir: tmp.to_path_buf(),
            shell_timeout_secs: 30,
            auto_background_after_secs: 30,
            max_output_bytes: 32_768,
            headless_no_wait: true,
            demote_bg: Arc::new(Notify::new()),
            file_state: None,
        }
    }

    #[test]
    fn dispatch_action_future_stays_compact_and_never_bloats_worker_stack() {
        let tmp = std::env::temp_dir().join(format!("zenko_zbrowser_fut_{}", zenko_core::new_id()));
        let _ = std::fs::create_dir_all(&tmp);
        let vault = Arc::new(SecretVault::open(tmp.join("vault.enc"), tmp.join("vault.key")));
        let cfg = Arc::new(RwLock::new(BrowserConfig::default()));
        let mgr = BrowserManager::new(tmp.clone(), cfg, vault);
        let tool = ZBrowserTool::new(mgr);
        let ctx = test_ctx(&tmp);
        let args = json!({"action": "open", "mode": "gui", "backend": "cdp"});
        let fut = tool.dispatch_action(&ctx, BrowserAction::Open, &args, 8_000);
        let fut_bytes = std::mem::size_of_val(&fut);
        assert!(
            fut_bytes < 16_384,
            "ZBrowserTool::dispatch_action future regressed to {fut_bytes} bytes (must stay < 16 KiB via Box::pin domain handlers)"
        );
        drop(fut);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
