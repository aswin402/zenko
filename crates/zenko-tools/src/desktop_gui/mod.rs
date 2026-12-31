//! Unified native desktop GUI inspection, Set-of-Mark visual QA, and accessibility-first
//! automation tool (`desktop_gui`) for native apps outside ZBrowser.
//!
//! Architecture:
//! - Pure-Rust AT-SPI2 over D-Bus (`zbus`, zero `libatspi` SIGABRT risk) for `[dN]` semantic refs,
//!   structural tree diffs, and Tier-1 semantic actions (`DoAction`/`EditableText`/`GrabFocus`).
//! - Multi-backend screenshot capture + pure-Rust Vermilion Set-of-Mark `[dN]` badges + automatic
//!   vision attachment (`hub:media/images/desktop_*.png`) + pixel/tree `diff` verification.
//! - Argv-only Tier-2 input fallback (`xdotool`/`ydotool`/`wtype`/`wmctrl`) + clipboard read/write.

pub mod atspi;
pub mod input;
pub mod screenshot;
pub mod som;

use async_trait::async_trait;
use chrono::Utc;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::RwLock;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use zenko_browser::png_diff::diff_png_bytes;
use zenko_core::{
    DESKTOP_GUI_ACTIONS, DESKTOP_GUI_DIFF_DEFAULT_TOLERANCE, DESKTOP_GUI_DIFF_OPS,
    DESKTOP_GUI_MAX_NODES, DESKTOP_GUI_MOUSE_BUTTONS, DESKTOP_GUI_SCROLL_DIRECTIONS,
    DESKTOP_GUI_WAIT_MS_MAX, DESKTOP_GUI_WAIT_MS_MIN, HUB_SUBDIR_MEDIA_IMAGES, ResourceLockKey,
    Result, RiskLevel, TOOL_DESKTOP_GUI, Tool, ToolAvailabilityContext, ToolConcurrency,
    ToolContext, ToolExposure, ToolOutput, ToolSet, ToolSpec, ZBROWSER_VISION_MAX_IMAGE_BYTES,
    ZenkoError, is_desktop_gui_args_mutating,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DesktopGuiAction {
    Status,
    Windows,
    Tree,
    Screenshot,
    Click,
    Type,
    PressKey,
    Scroll,
    Focus,
    ClipboardRead,
    ClipboardWrite,
    Wait,
    Diff,
}

impl DesktopGuiAction {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "status" => Some(Self::Status),
            "windows" => Some(Self::Windows),
            "tree" => Some(Self::Tree),
            "screenshot" => Some(Self::Screenshot),
            "click" => Some(Self::Click),
            "type" => Some(Self::Type),
            "press_key" => Some(Self::PressKey),
            "scroll" => Some(Self::Scroll),
            "focus" => Some(Self::Focus),
            "clipboard_read" => Some(Self::ClipboardRead),
            "clipboard_write" => Some(Self::ClipboardWrite),
            "wait" => Some(Self::Wait),
            "diff" => Some(Self::Diff),
            _ => None,
        }
    }
}

#[derive(Default)]
struct DesktopSessionState {
    last_tree: Option<atspi::DesktopTreeSnapshot>,
    baseline_tree: Option<atspi::DesktopTreeSnapshot>,
    baseline_png: Option<Vec<u8>>,
}

pub struct DesktopGuiTool {
    sessions: RwLock<HashMap<String, DesktopSessionState>>,
}

impl Default for DesktopGuiTool {
    fn default() -> Self {
        Self::new()
    }
}

impl DesktopGuiTool {
    pub fn new() -> Self {
        Self {
            sessions: RwLock::new(HashMap::new()),
        }
    }

    fn store_tree(&self, session_id: &str, snap: atspi::DesktopTreeSnapshot) {
        if let Ok(mut guard) = self.sessions.write() {
            guard.entry(session_id.to_string()).or_default().last_tree = Some(snap);
        }
    }

    fn cached_tree(&self, session_id: &str) -> Option<atspi::DesktopTreeSnapshot> {
        self.sessions
            .read()
            .ok()
            .and_then(|g| g.get(session_id).and_then(|s| s.last_tree.clone()))
    }

    fn parse_str_opt<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
        args.get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    }

    fn parse_crop(args: &Value) -> Option<screenshot::CaptureCrop> {
        let obj = args.get("crop")?.as_object()?;
        let x = obj.get("x")?.as_u64()? as u32;
        let y = obj.get("y")?.as_u64()? as u32;
        let width = obj.get("width")?.as_u64()? as u32;
        let height = obj.get("height")?.as_u64()? as u32;
        Some(screenshot::CaptureCrop {
            x,
            y,
            width,
            height,
        })
    }

    async fn resolve_target_node(
        &self,
        session_id: &str,
        args: &Value,
    ) -> Option<atspi::DesktopNode> {
        let ref_id = Self::parse_str_opt(args, "ref");
        let label = Self::parse_str_opt(args, "label").or_else(|| Self::parse_str_opt(args, "name"));
        let role = Self::parse_str_opt(args, "role");
        let exact = args.get("exact").and_then(Value::as_bool).unwrap_or(false);
        if ref_id.is_none() && label.is_none() && role.is_none() {
            return None;
        }
        if let Some(snap) = self.cached_tree(session_id)
            && let Some(found) = atspi::resolve_node_target(&snap, ref_id, label, role, exact)
        {
            return Some(found.clone());
        }
        let app_filter = Self::parse_str_opt(args, "app").or_else(|| Self::parse_str_opt(args, "window"));
        if let Ok(fresh) = atspi::capture_tree_atspi(app_filter, DESKTOP_GUI_MAX_NODES).await {
            let found = atspi::resolve_node_target(&fresh, ref_id, label, role, exact).cloned();
            self.store_tree(session_id, fresh);
            return found;
        }
        None
    }

    async fn save_hub_png(ctx: &ToolContext, prefix: &str, png: &[u8]) -> Result<(String, String)> {
        let dir = ctx.hub_dir.join(HUB_SUBDIR_MEDIA_IMAGES);
        tokio::fs::create_dir_all(&dir).await?;
        let fname = format!("{prefix}_{}.png", Utc::now().format("%Y%m%dT%H%M%S%.3fZ"));
        let abs = dir.join(&fname);
        tokio::fs::write(&abs, png).await?;
        let hub_ref = format!("hub:{HUB_SUBDIR_MEDIA_IMAGES}/{fname}");
        Ok((abs.display().to_string(), hub_ref))
    }

    async fn handle_status(&self) -> Result<ToolOutput> {
        let atspi_ok = atspi::probe_atspi().await;
        let caps = input::probe_desktop_status(atspi_ok);
        let summary = serde_json::to_string_pretty(&caps)
            .map_err(|e| ZenkoError::Tool(format!("failed to serialize desktop status: {e}")))?;
        Ok(ToolOutput::ok(format!(
            "Desktop GUI Automation Capabilities:\n{summary}"
        )))
    }

    async fn handle_windows(&self) -> Result<ToolOutput> {
        let (backend, wins) = match atspi::list_windows_atspi().await {
            Ok(w) if !w.is_empty() => ("atspi2-dbus", w),
            _ => ("cli-fallback", input::list_windows_cli().await),
        };
        if wins.is_empty() {
            let wayland_hint = match std::env::var_os("WAYLAND_DISPLAY").is_some() {
                true => " Hint: on GNOME/Wayland, apps expose windows over AT-SPI2 only when `org.gnome.desktop.interface toolkit-accessibility` is enabled.",
                false => "",
            };
            return Ok(ToolOutput::ok(format!(
                "No open desktop windows discovered (backend={backend}).{wayland_hint}"
            )));
        }
        let mut out = format!("Open Desktop Windows ({}, backend={backend}):\n", wins.len());
        for (idx, w) in wins.iter().enumerate() {
            let active = match w.active {
                true => " [ACTIVE]",
                false => "",
            };
            let geom = match w.bbox {
                Some(b) => format!(" @({},{},{}x{})", b.x, b.y, b.width, b.height),
                None => String::new(),
            };
            out.push_str(&format!(
                "  {}. {} — \"{}\"{active}{geom}\n",
                idx + 1,
                w.app_name,
                w.title
            ));
        }
        Ok(ToolOutput::ok(out))
    }

    async fn handle_tree(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput> {
        let app_filter = Self::parse_str_opt(args, "app").or_else(|| Self::parse_str_opt(args, "window"));
        let max_nodes = args
            .get("max_nodes")
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or(DESKTOP_GUI_MAX_NODES);
        let max_chars = args
            .get("max_chars")
            .and_then(Value::as_u64)
            .map(|n| n.clamp(800, 24_000) as usize)
            .unwrap_or(8_000);
        let diff_mode = args.get("diff").and_then(Value::as_bool).unwrap_or(false);

        let snap = match atspi::capture_tree_atspi(app_filter, max_nodes).await {
            Ok(s) => s,
            Err(err) => {
                let mut fallback = atspi::empty_snapshot(app_filter.map(String::from), "unavailable");
                fallback.windows = input::list_windows_cli().await;
                let text = format!(
                    "AT-SPI2 accessibility tree unavailable ({err}).\n{}",
                    atspi::format_desktop_tree(&fallback, max_chars)
                );
                self.store_tree(&ctx.session_id, fallback);
                return Ok(ToolOutput::ok(text));
            }
        };

        let delta = match diff_mode {
            true => self
                .cached_tree(&ctx.session_id)
                .map(|prev| atspi::diff_desktop_trees(&prev, &snap)),
            false => None,
        };
        let formatted = atspi::format_desktop_tree(&snap, max_chars);
        self.store_tree(&ctx.session_id, snap);

        match delta {
            Some(d) => Ok(ToolOutput::ok(format!("{d}\n{formatted}"))),
            None => Ok(ToolOutput::ok(formatted)),
        }
    }

    async fn handle_screenshot(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput> {
        let annotated = args.get("annotated").and_then(Value::as_bool).unwrap_or(false);
        let app_filter = Self::parse_str_opt(args, "app").or_else(|| Self::parse_str_opt(args, "window"));
        let crop = Self::parse_crop(args);
        let max_dim = args.get("max_dim").and_then(Value::as_u64).map(|v| v as u32);

        let som_snapshot = match annotated {
            true => match atspi::capture_tree_atspi(app_filter, DESKTOP_GUI_MAX_NODES).await {
                Ok(snap) => {
                    self.store_tree(&ctx.session_id, snap.clone());
                    Some(snap)
                }
                Err(_) => self.cached_tree(&ctx.session_id),
            },
            false => None,
        };
        let som_nodes = som_snapshot.as_ref().map(|s| s.nodes.as_slice());

        let shot = screenshot::capture_desktop_screenshot(crop, som_nodes, max_dim).await?;
        let (abs_path, hub_ref) = Self::save_hub_png(ctx, "desktop", &shot.png_bytes).await?;
        let vision_attached =
            !shot.png_bytes.is_empty() && shot.png_bytes.len() <= ZBROWSER_VISION_MAX_IMAGE_BYTES;

        let mut text = format!(
            "Captured {} desktop screenshot ({}x{}, orig {}x{}, {} bytes, backend={}) -> `{hub_ref}` ({abs_path})",
            match annotated {
                true => "annotated Set-of-Mark",
                false => "clean",
            },
            shot.width,
            shot.height,
            shot.orig_width,
            shot.orig_height,
            shot.png_bytes.len(),
            shot.backend
        );
        if annotated {
            text.push_str(&format!("\nOverlays drawn: {} [dN] refs", shot.annotated_count));
            if let Some(ref snap) = som_snapshot {
                text.push_str("\n\n");
                text.push_str(&atspi::format_desktop_tree(snap, 3_600));
            }
        }

        let mut out = ToolOutput::ok(text);
        out.metadata = Some(json!({
            "path": abs_path,
            "hub_path": hub_ref,
            "bytes": shot.png_bytes.len(),
            "width": shot.width,
            "height": shot.height,
            "orig_width": shot.orig_width,
            "orig_height": shot.orig_height,
            "annotated": annotated,
            "annotated_count": shot.annotated_count,
            "backend": shot.backend,
            "vision_attached": vision_attached,
        }));
        Ok(out)
    }

    async fn handle_click(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput> {
        let button = Self::parse_str_opt(args, "button").unwrap_or("left");
        let double_click = args.get("double_click").and_then(Value::as_bool).unwrap_or(false);
        let explicit_xy = match (args.get("x").and_then(Value::as_i64), args.get("y").and_then(Value::as_i64)) {
            (Some(x), Some(y)) => Some((x as i32, y as i32)),
            _ => None,
        };

        if let Some(node) = self.resolve_target_node(&ctx.session_id, args).await {
            if button.eq_ignore_ascii_case("left") && !double_click {
                let tier1 = atspi::semantic_click_atspi(&node).await;
                if tier1.handled {
                    return Ok(ToolOutput::ok(format!(
                        "{} ({} \"{}\")",
                        tier1.detail, node.role, node.name
                    )));
                }
            }
            if node.bbox.is_valid() {
                let (cx, cy) = node.bbox.center();
                let res = input::click_at_xy(cx, cy, button, double_click).await?;
                return Ok(ToolOutput::ok(format!(
                    "{res} on [{}] {} \"{}\"",
                    node.ref_id, node.role, node.name
                )));
            }
        }

        if let Some((x, y)) = explicit_xy {
            let res = input::click_at_xy(x, y, button, double_click).await?;
            return Ok(ToolOutput::ok(res));
        }

        Err(ZenkoError::Tool(
            "click requires a valid `ref` (`d1`), `label`/`role` matching an element from `tree`, or explicit `(x, y)` coordinates".into(),
        ))
    }

    async fn handle_type(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput> {
        let text = args
            .get("text")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("missing `text` for `desktop_gui(action=\"type\")`".into()))?;
        let clear = args.get("clear").and_then(Value::as_bool).unwrap_or(false);
        let submit = args.get("submit").and_then(Value::as_bool).unwrap_or(false);

        if let Some(node) = self.resolve_target_node(&ctx.session_id, args).await {
            let _ = atspi::semantic_focus_atspi(&node).await;
            let tier1 = atspi::semantic_set_text_atspi(&node, text, clear).await;
            if tier1.handled {
                if submit {
                    let _ = input::press_key_cli("Return").await;
                }
                return Ok(ToolOutput::ok(format!(
                    "{} ({} \"{}\"{})",
                    tier1.detail,
                    node.role,
                    node.name,
                    match submit {
                        true => ", submitted",
                        false => "",
                    }
                )));
            }
            if node.bbox.is_valid() {
                let (cx, cy) = node.bbox.center();
                let _ = input::click_at_xy(cx, cy, "left", false).await;
            }
        }

        if clear {
            let _ = input::press_key_cli("Control+a").await;
            let _ = input::press_key_cli("BackSpace").await;
        }
        let res = input::type_text_cli(text, submit).await?;
        Ok(ToolOutput::ok(res))
    }

    async fn handle_press_key(&self, args: &Value) -> Result<ToolOutput> {
        let key = Self::parse_str_opt(args, "key").ok_or_else(|| {
            ZenkoError::Tool("missing `key` for `desktop_gui(action=\"press_key\")`".into())
        })?;
        let res = input::press_key_cli(key).await?;
        Ok(ToolOutput::ok(res))
    }

    async fn handle_scroll(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput> {
        let direction = Self::parse_str_opt(args, "direction").unwrap_or("down");
        let amount = args.get("amount").and_then(Value::as_u64).unwrap_or(4) as u32;
        let coords = match (args.get("x").and_then(Value::as_i64), args.get("y").and_then(Value::as_i64)) {
            (Some(x), Some(y)) => Some((x as i32, y as i32)),
            _ => self
                .resolve_target_node(&ctx.session_id, args)
                .await
                .filter(|n| n.bbox.is_valid())
                .map(|n| n.bbox.center()),
        };
        let res = input::scroll_at_xy(coords, direction, amount).await?;
        Ok(ToolOutput::ok(res))
    }

    async fn handle_focus(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput> {
        if let Some(node) = self.resolve_target_node(&ctx.session_id, args).await {
            let tier1 = atspi::semantic_focus_atspi(&node).await;
            if tier1.handled {
                return Ok(ToolOutput::ok(tier1.detail));
            }
        }
        let target = Self::parse_str_opt(args, "window")
            .or_else(|| Self::parse_str_opt(args, "app"))
            .or_else(|| Self::parse_str_opt(args, "label"))
            .ok_or_else(|| {
                ZenkoError::Tool(
                    "focus requires `window`, `app`, `ref`, or `label`".into(),
                )
            })?;
        let res = input::focus_window_cli(target).await?;
        Ok(ToolOutput::ok(res))
    }

    async fn handle_wait(&self, args: &Value, cancel: CancellationToken) -> Result<ToolOutput> {
        let ms = args
            .get("wait_ms")
            .and_then(Value::as_u64)
            .unwrap_or(500)
            .clamp(DESKTOP_GUI_WAIT_MS_MIN, DESKTOP_GUI_WAIT_MS_MAX);
        tokio::select! {
            _ = cancel.cancelled() => Err(ZenkoError::Cancelled),
            _ = tokio::time::sleep(Duration::from_millis(ms)) => Ok(ToolOutput::ok(format!("Waited {ms} ms."))),
        }
    }

    async fn handle_diff(&self, ctx: &ToolContext, args: &Value) -> Result<ToolOutput> {
        let diff_op = Self::parse_str_opt(args, "diff_op").unwrap_or("compare");
        let visual = args.get("visual").and_then(Value::as_bool).unwrap_or(true);
        let tolerance = args
            .get("tolerance")
            .and_then(Value::as_u64)
            .map(|t| t.min(255) as u8)
            .unwrap_or(DESKTOP_GUI_DIFF_DEFAULT_TOLERANCE);
        let app_filter = Self::parse_str_opt(args, "app").or_else(|| Self::parse_str_opt(args, "window"));

        match diff_op.to_ascii_lowercase().as_str() {
            "clear" => {
                if let Ok(mut guard) = self.sessions.write()
                    && let Some(st) = guard.get_mut(&ctx.session_id)
                {
                    st.baseline_png = None;
                    st.baseline_tree = None;
                }
                Ok(ToolOutput::ok("Cleared desktop diff baseline for this session."))
            }
            "baseline" => {
                let tree = atspi::capture_tree_atspi(app_filter, DESKTOP_GUI_MAX_NODES).await.ok();
                let shot = match visual {
                    true => Some(screenshot::capture_desktop_screenshot(Self::parse_crop(args), None, None).await?),
                    false => None,
                };
                if let Ok(mut guard) = self.sessions.write() {
                    let st = guard.entry(ctx.session_id.clone()).or_default();
                    st.baseline_tree = tree.clone();
                    st.baseline_png = shot.as_ref().map(|s| s.png_bytes.clone());
                }
                let tree_info = match tree {
                    Some(t) => format!("tree fp={:016x} ({} nodes)", t.fingerprint, t.nodes.len()),
                    None => "tree unavailable".into(),
                };
                let shot_info = match shot {
                    Some(s) => format!("screenshot {}x{} ({} bytes)", s.width, s.height, s.png_bytes.len()),
                    None => "visual=false".into(),
                };
                Ok(ToolOutput::ok(format!(
                    "Saved desktop diff baseline ({tree_info}, {shot_info})."
                )))
            }
            _ => {
                let (prev_tree, prev_png) = self
                    .sessions
                    .read()
                    .ok()
                    .and_then(|g| {
                        g.get(&ctx.session_id)
                            .map(|s| (s.baseline_tree.clone(), s.baseline_png.clone()))
                    })
                    .unwrap_or((None, None));
                if prev_tree.is_none() && prev_png.is_none() {
                    return Err(ZenkoError::Tool(
                        "no desktop baseline saved yet — call `desktop_gui(action=\"diff\", diff_op=\"baseline\")` first".into(),
                    ));
                }

                let mut sections = Vec::new();
                if let Some(before_t) = prev_tree
                    && let Ok(after_t) = atspi::capture_tree_atspi(app_filter, DESKTOP_GUI_MAX_NODES).await
                {
                    sections.push(atspi::diff_desktop_trees(&before_t, &after_t));
                    self.store_tree(&ctx.session_id, after_t);
                }

                let mut metadata = None;
                if visual && let Some(before_png) = prev_png {
                    let after_shot =
                        screenshot::capture_desktop_screenshot(Self::parse_crop(args), None, None)
                            .await?;
                    let (report, diff_png) =
                        diff_png_bytes(&before_png, &after_shot.png_bytes, tolerance).map_err(
                            |e| ZenkoError::Tool(format!("desktop pixel diff failed: {e}")),
                        )?;
                    let (abs_path, hub_ref) =
                        Self::save_hub_png(ctx, "desktop_diff", &diff_png).await?;
                    let vision_attached =
                        !diff_png.is_empty() && diff_png.len() <= ZBROWSER_VISION_MAX_IMAGE_BYTES;
                    sections.push(format!(
                        "Visual diff: {:.2}% changed ({}/{} px, max_delta={}, tol={}) -> `{hub_ref}` ({abs_path})",
                        report.changed_pct,
                        report.changed_pixels,
                        report.total_pixels,
                        report.max_channel_delta,
                        report.tolerance
                    ));
                    metadata = Some(json!({
                        "path": abs_path,
                        "hub_path": hub_ref,
                        "bytes": diff_png.len(),
                        "changed_pct": report.changed_pct,
                        "changed_pixels": report.changed_pixels,
                        "vision_attached": vision_attached,
                    }));
                }

                let mut out = ToolOutput::ok(sections.join("\n"));
                out.metadata = metadata;
                Ok(out)
            }
        }
    }
}

#[async_trait]
impl Tool for DesktopGuiTool {
    fn toolset(&self) -> ToolSet {
        ToolSet::Execution
    }

    fn exposure(&self) -> ToolExposure {
        ToolExposure::Deferred
    }

    fn is_available(&self, ctx: &ToolAvailabilityContext) -> bool {
        !ctx.is_subagent
    }

    fn concurrency(&self) -> ToolConcurrency {
        ToolConcurrency::Keyed(ResourceLockKey::Desktop)
    }

    fn concurrency_for_args(&self, args: &Value) -> ToolConcurrency {
        match is_desktop_gui_args_mutating(args) {
            true => ToolConcurrency::Keyed(ResourceLockKey::Desktop),
            false => ToolConcurrency::Shared,
        }
    }

    fn spec(&self) -> ToolSpec {
        ToolSpec {
            name: TOOL_DESKTOP_GUI.into(),
            description: "Native desktop GUI inspection, Set-of-Mark visual QA, and accessibility-first automation for desktop apps outside ZBrowser. Reads live Linux AT-SPI2 accessibility trees (`[dN]` refs), captures clean or Vermilion Set-of-Mark annotated screenshots (auto-attached for vision), performs tiered semantic/coordinate click, type, press_key, scroll, focus, clipboard read/write, bounded wait, and baseline visual/tree `diff`.".into(),
            parameters: json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": DESKTOP_GUI_ACTIONS,
                        "description": "Desktop GUI operation to execute."
                    },
                    "app": { "type": "string", "description": "Filter by application name substring." },
                    "window": { "type": "string", "description": "Filter or focus target window title substring." },
                    "ref": { "type": "string", "description": "Accessibility element ref from `tree`/`screenshot` (e.g. `d4` or `@d4`)." },
                    "label": { "type": "string", "description": "Accessible label/name substring to locate an element." },
                    "role": { "type": "string", "description": "Accessible role substring (e.g. `push button`, `text`, `menu item`)." },
                    "exact": { "type": "boolean", "description": "Require exact label match instead of substring." },
                    "x": { "type": "integer", "description": "Screen X coordinate (px) for click/scroll fallback." },
                    "y": { "type": "integer", "description": "Screen Y coordinate (px) for click/scroll fallback." },
                    "button": { "type": "string", "enum": DESKTOP_GUI_MOUSE_BUTTONS, "description": "Mouse button (default `left`)." },
                    "double_click": { "type": "boolean", "description": "Emit double-click." },
                    "text": { "type": "string", "description": "Text to type or write to clipboard." },
                    "clear": { "type": "boolean", "description": "Clear existing input text before typing." },
                    "submit": { "type": "boolean", "description": "Press Enter after typing." },
                    "key": { "type": "string", "description": "Key or chord for `press_key` (e.g. `Return`, `Control+s`, `Alt+F4`)." },
                    "direction": { "type": "string", "enum": DESKTOP_GUI_SCROLL_DIRECTIONS, "description": "Scroll direction." },
                    "amount": { "type": "integer", "minimum": 1, "maximum": 30, "description": "Scroll wheel ticks (default 4)." },
                    "annotated": { "type": "boolean", "description": "Overlay Vermilion Set-of-Mark `[dN]` boxes on `screenshot`." },
                    "crop": {
                        "type": "object",
                        "properties": {
                            "x": { "type": "integer", "minimum": 0 },
                            "y": { "type": "integer", "minimum": 0 },
                            "width": { "type": "integer", "minimum": 1 },
                            "height": { "type": "integer", "minimum": 1 }
                        },
                        "required": ["x", "y", "width", "height"],
                        "description": "Optional screen-space crop rectangle for `screenshot` or `diff`."
                    },
                    "max_dim": { "type": "integer", "minimum": 320, "maximum": 2560, "description": "Max output dimension (px) for screenshot scaling." },
                    "max_nodes": { "type": "integer", "minimum": 16, "maximum": 180, "description": "Max accessibility nodes returned by `tree`." },
                    "max_chars": { "type": "integer", "minimum": 800, "maximum": 24000, "description": "Output char budget for `tree`." },
                    "diff": { "type": "boolean", "description": "Include structural delta vs previous `tree` snapshot." },
                    "diff_op": { "type": "string", "enum": DESKTOP_GUI_DIFF_OPS, "description": "`baseline`, `compare`, or `clear` for `action=\"diff\"`." },
                    "visual": { "type": "boolean", "description": "Include pixel PNG diff for `action=\"diff\"` (default true)." },
                    "tolerance": { "type": "integer", "minimum": 0, "maximum": 255, "description": "Per-channel pixel tolerance for `diff`." },
                    "wait_ms": { "type": "integer", "minimum": 50, "maximum": 15000, "description": "Bounded wait duration in ms." }
                },
                "required": ["action"]
            }),
            risk: RiskLevel::Safe,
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
            .ok_or_else(|| ZenkoError::Tool("missing `action` for `desktop_gui`".into()))?;
        let action = DesktopGuiAction::parse(raw_action).ok_or_else(|| {
            ZenkoError::Tool(format!(
                "invalid `desktop_gui` action `{raw_action}` (valid: {})",
                DESKTOP_GUI_ACTIONS.join(", ")
            ))
        })?;

        let fut = async {
            match action {
                DesktopGuiAction::Status => self.handle_status().await,
                DesktopGuiAction::Windows => self.handle_windows().await,
                DesktopGuiAction::Tree => self.handle_tree(ctx, &args).await,
                DesktopGuiAction::Screenshot => self.handle_screenshot(ctx, &args).await,
                DesktopGuiAction::Click => self.handle_click(ctx, &args).await,
                DesktopGuiAction::Type => self.handle_type(ctx, &args).await,
                DesktopGuiAction::PressKey => self.handle_press_key(&args).await,
                DesktopGuiAction::Scroll => self.handle_scroll(ctx, &args).await,
                DesktopGuiAction::Focus => self.handle_focus(ctx, &args).await,
                DesktopGuiAction::ClipboardRead => {
                    let text = input::clipboard_read().await?;
                    Ok(ToolOutput::ok(text))
                }
                DesktopGuiAction::ClipboardWrite => {
                    let text = args.get("text").and_then(Value::as_str).ok_or_else(|| {
                        ZenkoError::Tool(
                            "missing `text` for `desktop_gui(action=\"clipboard_write\")`".into(),
                        )
                    })?;
                    let msg = input::clipboard_write(text).await?;
                    Ok(ToolOutput::ok(msg))
                }
                DesktopGuiAction::Wait => self.handle_wait(&args, cancel.clone()).await,
                DesktopGuiAction::Diff => self.handle_diff(ctx, &args).await,
            }
        };

        tokio::select! {
            _ = cancel.cancelled() => Err(ZenkoError::Cancelled),
            res = fut => res,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_browser::png_diff::{DecodedPng, decode_png_rgba};

    #[test]
    fn som_renders_vermilion_boxes_and_downscales_cleanly() {
        let img = DecodedPng {
            width: 800,
            height: 600,
            rgba: vec![16u8; 800 * 600 * 4],
        };
        let boxes = vec![som::SomBox {
            label: "d1".into(),
            x: 100,
            y: 80,
            width: 140,
            height: 44,
        }];
        let (png, w, h, sx, sy) =
            som::encode_vision_bounded_png(&img, Some(&boxes), 400, 512 * 1024).unwrap();
        assert_eq!(w, 400);
        assert_eq!(h, 300);
        assert!((sx - 0.5).abs() < 1e-6);
        assert!((sy - 0.5).abs() < 1e-6);
        let decoded = decode_png_rgba(&png).unwrap();
        let (accent, _, _) = som::theme_som_palette();
        // Top-left corner of scaled box (50, 40) must carry the canonical theme accent pixel.
        let idx = ((40usize * 400usize) + 50usize) * 4;
        assert_eq!(&decoded.rgba[idx..idx + 3], &accent[..3]);
    }

    #[test]
    fn atspi_tree_resolve_and_diff_work_deterministically() {
        let node = atspi::DesktopNode {
            ref_id: "d1".into(),
            app_name: "Calculator".into(),
            role: "push button".into(),
            name: "Equals".into(),
            description: String::new(),
            value: None,
            states: vec!["focusable".into()],
            actions: vec!["click".into()],
            bbox: atspi::DesktopBBox {
                x: 10,
                y: 20,
                width: 60,
                height: 40,
            },
            depth: 2,
            bus_name: String::new(),
            object_path: String::new(),
        };
        let snap1 = atspi::DesktopTreeSnapshot {
            captured_at: "2026-01-01T00:00:00Z".into(),
            app_filter: None,
            windows: vec![],
            nodes: vec![node.clone()],
            fingerprint: atspi::build_tree_fingerprint(&[], std::slice::from_ref(&node)),
            backend: "test".into(),
        };
        let found_ref = atspi::resolve_node_target(&snap1, Some("@d1"), None, None, false);
        assert_eq!(found_ref.map(|n| n.name.as_str()), Some("Equals"));
        let found_label =
            atspi::resolve_node_target(&snap1, None, Some("equal"), Some("button"), false);
        assert_eq!(found_label.map(|n| n.ref_id.as_str()), Some("d1"));

        let mut snap2 = snap1.clone();
        snap2.nodes.push(atspi::DesktopNode {
            ref_id: "d2".into(),
            name: "Clear".into(),
            ..node
        });
        snap2.fingerprint = atspi::build_tree_fingerprint(&[], &snap2.nodes);
        let delta = atspi::diff_desktop_trees(&snap1, &snap2);
        assert!(delta.contains("+1 added"));
        assert!(delta.contains("Clear"));
    }

    #[test]
    fn concurrency_and_mutation_classification_match_read_only_contract() {
        let tool = DesktopGuiTool::new();
        assert_eq!(
            tool.concurrency_for_args(&json!({ "action": "screenshot" })),
            ToolConcurrency::Shared
        );
        assert_eq!(
            tool.concurrency_for_args(&json!({ "action": "tree" })),
            ToolConcurrency::Shared
        );
        assert_eq!(
            tool.concurrency_for_args(&json!({ "action": "click", "ref": "d1" })),
            ToolConcurrency::Keyed(ResourceLockKey::Desktop)
        );
        assert!(!is_desktop_gui_args_mutating(&json!({ "action": "status" })));
        assert!(!is_desktop_gui_args_mutating(&json!({ "action": "diff", "diff_op": "compare" })));
        assert!(is_desktop_gui_args_mutating(&json!({ "action": "type", "text": "hi" })));
        assert!(is_desktop_gui_args_mutating(&json!({ "action": "clipboard_write", "text": "x" })));
        assert_eq!(input::normalize_xdotool_key("Control+Shift+Enter"), "ctrl+shift+Return");
    }

    #[tokio::test]
    async fn status_and_wait_execute_safely() {
        let tool = DesktopGuiTool::new();
        let tmp = std::env::temp_dir().join(format!("zenko_desktop_test_{}", zenko_core::new_id()));
        let ctx = ToolContext {
            session_id: "sess_test".into(),
            workspace_dir: tmp.clone(),
            data_dir: tmp.clone(),
            hub_dir: tmp,
            shell_timeout_secs: 30,
            auto_background_after_secs: 30,
            max_output_bytes: 65_536,
            headless_no_wait: true,
            demote_bg: std::sync::Arc::new(tokio::sync::Notify::new()),
            file_state: None,
        };
        let out = tool
            .execute(&ctx, json!({ "action": "status" }), CancellationToken::new())
            .await
            .unwrap();
        assert!(out.content.contains("Desktop GUI Automation Capabilities"));
        let waited = tool
            .execute(
                &ctx,
                json!({ "action": "wait", "wait_ms": 50 }),
                CancellationToken::new(),
            )
            .await
            .unwrap();
        assert!(waited.content.contains("Waited 50 ms"));
    }
}
