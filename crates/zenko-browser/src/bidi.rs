//! Pure-Rust W3C WebDriver BiDi WebSocket Backend (`BidiBackend`) for Firefox / LibreWolf / Zen.
//! Zero GeckoDriver, zero Node.js, zero Python — launches Firefox with `--remote-debugging-port`
//! and speaks native WebDriver BiDi JSON-RPC over `tokio-tungstenite`.

use crate::backend::{BrowserBackend, LaunchSpec};
use crate::cdp::ZBROWSER_BRIDGE_JS;
use crate::discovery::{DesktopDisplayTarget, detect_desktop_display, discover_firefox_binary};
use async_trait::async_trait;
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;
use zenko_core::{
    BrowserDialogInfo, BrowserDisplayMode, BrowserFrameInfo, BrowserTabInfo, Result,
    ZBROWSER_BACKEND_ID_FIREFOX, ZBROWSER_BRIDGE_MISSING_SENTINEL, ZBROWSER_BRIDGE_VERSION,
    ZBROWSER_CDP_POLL_INTERVAL_MS, ZBROWSER_CDP_STARTUP_TIMEOUT_MS, ZBROWSER_FIREFOX_GUI_PREFS,
    ZBROWSER_FIREFOX_LOW_RAM_PREFS, ZBROWSER_MAX_TABS, ZBROWSER_SNAP_FIREFOX_PROFILE_REL,
    ZenkoError,
};

#[derive(Default)]
struct BidiEventState {
    pending_dialog: Option<BrowserDialogInfo>,
}

struct BidiRpc {
    next_id: Arc<AtomicU64>,
    tx: mpsc::UnboundedSender<String>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>,
    events: Arc<Mutex<BidiEventState>>,
    _reader_handle: tokio::task::JoinHandle<()>,
}

impl BidiRpc {
    async fn connect(ws_url: &str) -> Result<Self> {
        let (ws_stream, _) = tokio_tungstenite::connect_async(ws_url)
            .await
            .map_err(|e| ZenkoError::Tool(format!("WebDriver BiDi connect failed ({ws_url}): {e}")))?;
        let (mut write, mut read) = ws_stream.split();
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        let next_id = Arc::new(AtomicU64::new(1));
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let events = Arc::new(Mutex::new(BidiEventState::default()));
        let pending_reader = pending.clone();
        let events_reader = events.clone();

        let writer_handle = tokio::spawn(async move {
            while let Some(msg) = rx.recv().await {
                if write.send(Message::Text(msg.into())).await.is_err() {
                    break;
                }
            }
        });

        let reader_handle = tokio::spawn(async move {
            while let Some(frame) = read.next().await {
                let Ok(msg) = frame else {
                    break;
                };
                if let Message::Text(text) = msg
                    && let Ok(val) = serde_json::from_str::<Value>(text.as_str())
                {
                    if let Some(id) = val.get("id").and_then(Value::as_u64) {
                        let resp = match val.get("type").and_then(Value::as_str) {
                            Some("error") => {
                                let err = val
                                    .get("error")
                                    .and_then(Value::as_str)
                                    .unwrap_or("bidi_error");
                                let msg = val
                                    .get("message")
                                    .and_then(Value::as_str)
                                    .unwrap_or("BiDi call failed");
                                Err(ZenkoError::Tool(format!("WebDriver BiDi {err}: {msg}")))
                            }
                            _ => Ok(val.get("result").cloned().unwrap_or(Value::Null)),
                        };
                        if let Some(waiter) = pending_reader.lock().await.remove(&id) {
                            let _ = waiter.send(resp);
                        }
                    } else if val.get("type").and_then(Value::as_str) == Some("event")
                        && let Some(method) = val.get("method").and_then(Value::as_str)
                    {
                        let params = val.get("params").cloned().unwrap_or(Value::Null);
                        match method {
                            "browsingContext.userPromptOpened" => {
                                let info = BrowserDialogInfo {
                                    dialog_type: params
                                        .get("type")
                                        .and_then(Value::as_str)
                                        .unwrap_or("alert")
                                        .to_string(),
                                    message: params
                                        .get("message")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_string(),
                                    url: String::new(),
                                    default_prompt: params
                                        .get("defaultValue")
                                        .and_then(Value::as_str)
                                        .unwrap_or("")
                                        .to_string(),
                                };
                                events_reader.lock().await.pending_dialog = Some(info);
                            }
                            "browsingContext.userPromptClosed" => {
                                events_reader.lock().await.pending_dialog = None;
                            }
                            _ => {}
                        }
                    }
                }
            }
            writer_handle.abort();
            let mut map = pending_reader.lock().await;
            for (_, waiter) in map.drain() {
                let _ = waiter.send(Err(ZenkoError::Tool("WebDriver BiDi disconnected".into())));
            }
        });

        Ok(Self {
            next_id,
            tx,
            pending,
            events,
            _reader_handle: reader_handle,
        })
    }

    async fn call(&self, method: &str, params: Value, timeout_secs: u64) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (otx, orx) = oneshot::channel();
        self.pending.lock().await.insert(id, otx);
        let payload = json!({
            "id": id,
            "method": method,
            "params": params,
        });
        self.tx
            .send(payload.to_string())
            .map_err(|_| ZenkoError::Tool("WebDriver BiDi channel closed".into()))?;
        match tokio::time::timeout(Duration::from_secs(timeout_secs.max(3)), orx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err(ZenkoError::Tool("WebDriver BiDi response channel dropped".into())),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(ZenkoError::Tool(format!(
                    "WebDriver BiDi `{method}` timed out after {timeout_secs}s"
                )))
            }
        }
    }
}

pub struct BidiBackend {
    mode: BrowserDisplayMode,
    binary_path: String,
    endpoint: String,
    child: Option<Child>,
    rpc: BidiRpc,
    active_context: String,
    active_frame_context: Option<String>,
    overlay_preload_id: Option<String>,
    isolated_user_contexts: Vec<String>,
}

impl BidiBackend {
    pub async fn launch(spec: LaunchSpec) -> Result<Self> {
        let override_str = spec
            .binary_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bin = discover_firefox_binary(&override_str).ok_or_else(|| {
            ZenkoError::Config(
                "No real Firefox/LibreWolf/Zen binary found (Ubuntu snap stub is skipped). Install Firefox or select another backend in Settings."
                    .into(),
            )
        })?;
        let port = pick_free_port()?;
        let profile_dir = resolve_firefox_profile_dir(&bin, &spec.profile_dir);
        std::fs::create_dir_all(&profile_dir)?;
        write_firefox_prefs(&profile_dir, spec.mode, spec.mute_audio);

        let mut cmd = Command::new(&bin);
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        cmd.arg("--remote-debugging-port")
            .arg(port.to_string())
            .arg("--profile")
            .arg(&profile_dir)
            .arg("--no-remote");
        if spec.mode == BrowserDisplayMode::Headless {
            cmd.arg("--headless");
        } else {
            match detect_desktop_display() {
                Some(DesktopDisplayTarget::Wayland(sock)) => {
                    cmd.env("WAYLAND_DISPLAY", sock);
                }
                Some(DesktopDisplayTarget::X11(disp)) => {
                    cmd.env("DISPLAY", disp);
                }
                Some(DesktopDisplayTarget::Inherited) | None => {}
            }
        }
        cmd.arg("about:blank");

        let mut child = cmd
            .spawn()
            .map_err(|e| ZenkoError::Tool(format!("failed to launch `{}`: {e}", bin.display())))?;
        let stderr = child.stderr.take();

        let ws_url = format!("ws://127.0.0.1:{port}/session");
        let rpc = match wait_for_bidi_rpc(&ws_url, &mut child).await {
            Ok(rpc) => rpc,
            Err(e) => {
                let err_tail = read_bidi_stderr_brief(stderr).await;
                let _ = child.kill().await;
                let suffix = match err_tail.is_empty() {
                    true => String::new(),
                    false => format!(" (stderr: {err_tail})"),
                };
                return Err(ZenkoError::Tool(format!("{e}{suffix}")));
            }
        };
        let _ = rpc
            .call(
                "session.new",
                json!({
                    "capabilities": {
                        "alwaysMatch": {
                            "acceptInsecureCerts": false
                        }
                    }
                }),
                12,
            )
            .await?;

        let preload_fn = format!("() => {{ {ZBROWSER_BRIDGE_JS} }}");
        let _ = tokio::join!(
            rpc.call(
                "script.addPreloadScript",
                json!({"functionDeclaration": preload_fn}),
                8,
            ),
            rpc.call(
                "session.subscribe",
                json!({
                    "events": [
                        "browsingContext.userPromptOpened",
                        "browsingContext.userPromptClosed"
                    ]
                }),
                6,
            ),
        );

        let tree = rpc.call("browsingContext.getTree", json!({}), 8).await?;
        let active_context = tree
            .get("contexts")
            .and_then(Value::as_array)
            .and_then(|a| a.first())
            .and_then(|c| c.get("context"))
            .and_then(Value::as_str)
            .map(String::from)
            .unwrap_or_default();
        let active_context = match active_context.is_empty() {
            true => {
                let created = rpc
                    .call("browsingContext.create", json!({"type": "tab"}), 10)
                    .await?;
                created
                    .get("context")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ZenkoError::Tool("Firefox BiDi returned no browsing context".into()))?
                    .to_string()
            }
            false => active_context,
        };

        let mut backend = Self {
            mode: spec.mode,
            binary_path: bin.to_string_lossy().into_owned(),
            endpoint: ws_url,
            child: Some(child),
            rpc,
            active_context,
            active_frame_context: None,
            overlay_preload_id: None,
            isolated_user_contexts: Vec::new(),
        };
        if spec.mode == BrowserDisplayMode::Headless {
            let _ = backend
                .set_viewport(spec.viewport_width, spec.viewport_height)
                .await;
        }
        let _ = backend.ensure_bridge().await;
        Ok(backend)
    }

    fn eval_target_context(&self) -> &str {
        self.active_frame_context
            .as_deref()
            .unwrap_or(self.active_context.as_str())
    }

    async fn ensure_bridge(&self) -> Result<()> {
        let _ = self
            .rpc
            .call(
                "script.evaluate",
                json!({
                    "expression": ZBROWSER_BRIDGE_JS,
                    "target": {"context": self.eval_target_context()},
                    "awaitPromise": false
                }),
                8,
            )
            .await;
        Ok(())
    }

    async fn current_url_and_title(&self) -> (String, String) {
        let res = self
            .eval_raw("JSON.stringify({url: location.href, title: document.title || ''})", 6)
            .await;
        match res {
            Ok(Value::String(s)) => match serde_json::from_str::<Value>(&s) {
                Ok(obj) => (
                    obj.get("url").and_then(Value::as_str).unwrap_or("").to_string(),
                    obj.get("title").and_then(Value::as_str).unwrap_or("").to_string(),
                ),
                Err(_) => (String::new(), String::new()),
            },
            _ => (String::new(), String::new()),
        }
    }

    async fn eval_raw(&self, expr: &str, timeout_secs: u64) -> Result<Value> {
        let wrapped = format!(
            "Promise.resolve((() => {{ return ({expr}); }})()).then(v => JSON.stringify(v === undefined ? null : v))"
        );
        let res = self
            .rpc
            .call(
                "script.evaluate",
                json!({
                    "expression": wrapped,
                    "target": {"context": self.eval_target_context()},
                    "awaitPromise": true
                }),
                timeout_secs,
            )
            .await?;
        if res.get("type").and_then(Value::as_str) == Some("exception") {
            let text = res
                .get("exceptionDetails")
                .and_then(|d| d.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("Firefox BiDi script exception");
            return Err(ZenkoError::Tool(text.to_string()));
        }
        let raw_str = res
            .get("result")
            .and_then(|r| r.get("value"))
            .and_then(Value::as_str)
            .unwrap_or("null");
        Ok(serde_json::from_str(raw_str).unwrap_or(Value::String(raw_str.to_string())))
    }
}

#[async_trait]
impl BrowserBackend for BidiBackend {
    fn backend_name(&self) -> &'static str {
        ZBROWSER_BACKEND_ID_FIREFOX
    }

    fn mode(&self) -> BrowserDisplayMode {
        self.mode
    }

    fn binary_path(&self) -> Option<&str> {
        Some(self.binary_path.as_str())
    }

    fn cdp_endpoint(&self) -> Option<&str> {
        Some(self.endpoint.as_str())
    }

    fn is_alive(&mut self) -> bool {
        match self.child.as_mut() {
            Some(c) => matches!(c.try_wait(), Ok(None)),
            None => true,
        }
    }

    fn process_id(&self) -> Option<u32> {
        self.child.as_ref().and_then(Child::id)
    }

    fn prefers_compositor_click(&self) -> bool {
        true
    }

    async fn list_tabs(&mut self) -> Result<Vec<BrowserTabInfo>> {
        let tree = self
            .rpc
            .call("browsingContext.getTree", json!({"maxDepth": 0}), 8)
            .await?;
        let tabs: Vec<BrowserTabInfo> = tree
            .get("contexts")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .enumerate()
                    .map(|(idx, c)| {
                        let id = c
                            .get("context")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let url = c
                            .get("url")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        BrowserTabInfo {
                            active: id == self.active_context,
                            id,
                            index: idx,
                            title: String::new(),
                            url,
                            ..BrowserTabInfo::default()
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(tabs)
    }

    async fn open_tab(&mut self, url: &str) -> Result<BrowserTabInfo> {
        let existing = self.list_tabs().await?;
        if existing.len() >= ZBROWSER_MAX_TABS {
            return Err(ZenkoError::Tool(format!(
                "maximum tab limit ({ZBROWSER_MAX_TABS}) reached; close a tab first"
            )));
        }
        let created = self
            .rpc
            .call("browsingContext.create", json!({"type": "tab"}), 10)
            .await?;
        let ctx_id = created
            .get("context")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("Firefox BiDi create returned no context".into()))?
            .to_string();
        self.active_context = ctx_id.clone();
        self.active_frame_context = None;
        let (final_url, title) = self.navigate(url, 25).await?;
        Ok(BrowserTabInfo {
            id: ctx_id,
            index: existing.len(),
            title,
            url: final_url,
            active: true,
            ..BrowserTabInfo::default()
        })
    }

    async fn open_isolated_tab(&mut self, url: &str, _space: &str) -> Result<BrowserTabInfo> {
        let existing = self.list_tabs().await?;
        if existing.len() >= ZBROWSER_MAX_TABS {
            return Err(ZenkoError::Tool(format!(
                "maximum tab limit ({ZBROWSER_MAX_TABS}) reached; close a tab first"
            )));
        }
        let user_ctx_res = self
            .rpc
            .call("browser.createUserContext", json!({}), 8)
            .await;
        let mut create_params = json!({"type": "tab"});
        let mut is_isolated = false;
        if let Ok(uc) = user_ctx_res
            && let Some(uc_id) = uc.get("userContext").and_then(Value::as_str)
        {
            create_params["userContext"] = json!(uc_id);
            self.isolated_user_contexts.push(uc_id.to_string());
            is_isolated = true;
        }
        let created = self
            .rpc
            .call("browsingContext.create", create_params, 10)
            .await?;
        let ctx_id = created
            .get("context")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("Firefox BiDi create returned no context".into()))?
            .to_string();
        self.active_context = ctx_id.clone();
        self.active_frame_context = None;
        let (final_url, title) = self.navigate(url, 25).await?;
        Ok(BrowserTabInfo {
            id: ctx_id,
            index: existing.len(),
            title,
            url: final_url,
            active: true,
            isolated: is_isolated,
            ..BrowserTabInfo::default()
        })
    }

    async fn switch_tab(&mut self, tab_ref: &str) -> Result<BrowserTabInfo> {
        let tabs = self.list_tabs().await?;
        let needle = tab_ref.trim();
        let target = match needle.parse::<usize>() {
            Ok(idx) => tabs.get(idx).cloned(),
            Err(_) => tabs
                .iter()
                .find(|t| t.id == needle || t.url.contains(needle))
                .cloned(),
        }
        .ok_or_else(|| ZenkoError::NotFound(format!("Firefox tab `{needle}` not found")))?;
        let _ = self
            .rpc
            .call(
                "browsingContext.activate",
                json!({"context": target.id}),
                6,
            )
            .await;
        self.active_context = target.id.clone();
        self.active_frame_context = None;
        Ok(BrowserTabInfo {
            active: true,
            ..target
        })
    }

    async fn close_tab(&mut self, tab_ref: Option<&str>) -> Result<Vec<BrowserTabInfo>> {
        let tabs = self.list_tabs().await?;
        let close_id = match tab_ref.map(str::trim).filter(|s| !s.is_empty()) {
            Some(r) => match r.parse::<usize>() {
                Ok(idx) => tabs.get(idx).map(|t| t.id.clone()),
                Err(_) => tabs.iter().find(|t| t.id == r).map(|t| t.id.clone()),
            },
            None => Some(self.active_context.clone()),
        }
        .ok_or_else(|| ZenkoError::NotFound("Firefox target tab not found".into()))?;
        let _ = self
            .rpc
            .call("browsingContext.close", json!({"context": close_id}), 8)
            .await;
        let remaining = self.list_tabs().await?;
        if close_id == self.active_context
            && let Some(first) = remaining.first()
        {
            self.active_context = first.id.clone();
            self.active_frame_context = None;
        }
        Ok(remaining)
    }

    async fn navigate(&mut self, url: &str, timeout_secs: u64) -> Result<(String, String)> {
        self.active_frame_context = None;
        self.rpc
            .call(
                "browsingContext.navigate",
                json!({
                    "context": self.active_context,
                    "url": url,
                    "wait": "interactive"
                }),
                timeout_secs,
            )
            .await?;
        tokio::time::sleep(Duration::from_millis(180)).await;
        Ok(self.current_url_and_title().await)
    }

    async fn history_delta(&mut self, delta: i32) -> Result<(String, String)> {
        self.active_frame_context = None;
        self.rpc
            .call(
                "browsingContext.traverseHistory",
                json!({"context": self.active_context, "delta": delta}),
                12,
            )
            .await?;
        tokio::time::sleep(Duration::from_millis(200)).await;
        Ok(self.current_url_and_title().await)
    }

    async fn reload(&mut self) -> Result<(String, String)> {
        self.active_frame_context = None;
        self.rpc
            .call(
                "browsingContext.reload",
                json!({"context": self.active_context, "wait": "interactive"}),
                15,
            )
            .await?;
        tokio::time::sleep(Duration::from_millis(160)).await;
        Ok(self.current_url_and_title().await)
    }

    async fn set_viewport(&mut self, width: u32, height: u32) -> Result<()> {
        self.rpc
            .call(
                "browsingContext.setViewport",
                json!({
                    "context": self.active_context,
                    "viewport": {"width": width, "height": height}
                }),
                8,
            )
            .await?;
        Ok(())
    }

    async fn eval_bridge(&mut self, expr: &str, timeout_secs: u64) -> Result<Value> {
        // Zero-reparse lazy 1-RTT eval: trust `script.addPreloadScript` and only inject the
        // 150 KB `bridge.js` payload if the target browsing context lacks it.
        let guarded = format!(
            "(() => {{ if (!(window.__zbrowser && window.__zbrowser.__v === {ZBROWSER_BRIDGE_VERSION})) return \"{ZBROWSER_BRIDGE_MISSING_SENTINEL}\"; return (\n{expr}\n); }})()"
        );
        let first = self.eval_raw(&guarded, timeout_secs).await?;
        if first.as_str() == Some(ZBROWSER_BRIDGE_MISSING_SENTINEL) {
            let _ = self.ensure_bridge().await;
            return self.eval_raw(expr, timeout_secs).await;
        }
        Ok(first)
    }

    async fn wait_settle_and_url(&mut self, _timeout_secs: u64) -> Result<(String, String)> {
        tokio::time::sleep(Duration::from_millis(220)).await;
        Ok(self.current_url_and_title().await)
    }

    async fn dispatch_key(&mut self, key: &str, _modifiers: u8) -> Result<()> {
        let mapped = match key {
            "Enter" => "\u{E007}",
            "Tab" => "\u{E004}",
            "Escape" => "\u{E00C}",
            "Backspace" => "\u{E003}",
            "ArrowDown" => "\u{E015}",
            "ArrowUp" => "\u{E013}",
            "ArrowLeft" => "\u{E012}",
            "ArrowRight" => "\u{E014}",
            " " | "Space" => " ",
            other => other,
        };
        self.rpc
            .call(
                "input.performActions",
                json!({
                    "context": self.active_context,
                    "actions": [{
                        "type": "key",
                        "id": "kbd",
                        "actions": [
                            {"type": "keyDown", "value": mapped},
                            {"type": "keyUp", "value": mapped}
                        ]
                    }]
                }),
                8,
            )
            .await?;
        Ok(())
    }

    async fn dispatch_mouse_move(&mut self, x: f64, y: f64) -> Result<()> {
        self.rpc
            .call(
                "input.performActions",
                json!({
                    "context": self.active_context,
                    "actions": [{
                        "type": "pointer",
                        "id": "mouse",
                        "parameters": {"pointerType": "mouse"},
                        "actions": [{
                            "type": "pointerMove",
                            "x": x.round() as i64,
                            "y": y.round() as i64,
                            "origin": "viewport"
                        }]
                    }]
                }),
                8,
            )
            .await?;
        Ok(())
    }

    async fn dispatch_mouse_click(
        &mut self,
        x: f64,
        y: f64,
        button: &str,
        click_count: u8,
    ) -> Result<()> {
        let btn_code = match button.trim().to_ascii_lowercase().as_str() {
            "right" => 2,
            "middle" => 1,
            _ => 0,
        };
        let mut seq = vec![json!({
            "type": "pointerMove",
            "x": x.round() as i64,
            "y": y.round() as i64,
            "origin": "viewport"
        })];
        for _ in 0..click_count.clamp(1, 2) {
            seq.push(json!({"type": "pointerDown", "button": btn_code}));
            seq.push(json!({"type": "pointerUp", "button": btn_code}));
        }
        self.rpc
            .call(
                "input.performActions",
                json!({
                    "context": self.active_context,
                    "actions": [{
                        "type": "pointer",
                        "id": "mouse",
                        "parameters": {"pointerType": "mouse"},
                        "actions": seq
                    }]
                }),
                8,
            )
            .await?;
        Ok(())
    }

    async fn dispatch_drag_drop(
        &mut self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        steps: u8,
    ) -> Result<()> {
        let n = steps.clamp(2, 24);
        let mut seq = vec![
            json!({"type": "pointerMove", "x": x1.round() as i64, "y": y1.round() as i64, "origin": "viewport"}),
            json!({"type": "pointerDown", "button": 0}),
        ];
        for i in 1..=n {
            let t = f64::from(i) / f64::from(n);
            let xi = (x1 + (x2 - x1) * t).round() as i64;
            let yi = (y1 + (y2 - y1) * t).round() as i64;
            seq.push(json!({"type": "pointerMove", "x": xi, "y": yi, "duration": 15, "origin": "viewport"}));
        }
        seq.push(json!({"type": "pointerUp", "button": 0}));
        self.rpc
            .call(
                "input.performActions",
                json!({
                    "context": self.active_context,
                    "actions": [{
                        "type": "pointer",
                        "id": "mouse",
                        "parameters": {"pointerType": "mouse"},
                        "actions": seq
                    }]
                }),
                10,
            )
            .await?;
        Ok(())
    }

    async fn accessibility_tree(&mut self) -> Result<Option<Vec<Value>>> {
        let val = self.eval_bridge("window.__zbrowser.axSnapshot()", 10).await?;
        Ok(val.as_array().cloned())
    }

    async fn resolve_backend_node_center(&mut self, backend_node_id: i64) -> Result<(f64, f64)> {
        let val = self
            .eval_bridge(&format!("window.__zbrowser.resolveAxNode({backend_node_id})"), 8)
            .await?;
        let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(false);
        if !ok {
            return Err(ZenkoError::Tool("AXTree node not found on Firefox page".into()));
        }
        let cx = val
            .get("x")
            .and_then(Value::as_f64)
            .ok_or_else(|| ZenkoError::Tool("missing x".into()))?;
        let cy = val
            .get("y")
            .and_then(Value::as_f64)
            .ok_or_else(|| ZenkoError::Tool("missing y".into()))?;
        Ok((cx, cy))
    }

    async fn capture_png(&mut self, full_page: bool) -> Result<Vec<u8>> {
        let origin = match full_page {
            true => "document",
            false => "viewport",
        };
        let res = self
            .rpc
            .call(
                "browsingContext.captureScreenshot",
                json!({"context": self.active_context, "origin": origin}),
                15,
            )
            .await?;
        let b64 = res
            .get("data")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("Firefox BiDi screenshot returned no data".into()))?;
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| ZenkoError::Tool(format!("invalid Firefox screenshot base64: {e}")))
    }

    async fn print_pdf(&mut self) -> Result<Vec<u8>> {
        let res = self
            .rpc
            .call(
                "browsingContext.print",
                json!({"context": self.active_context, "background": true}),
                20,
            )
            .await?;
        let b64 = res
            .get("data")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("Firefox BiDi print returned no data".into()))?;
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| ZenkoError::Tool(format!("invalid Firefox PDF base64: {e}")))
    }

    async fn set_overlay(&mut self, overlay: &Value) -> Result<()> {
        if let Some(prev_id) = self.overlay_preload_id.take() {
            let _ = self
                .rpc
                .call("script.removePreloadScript", json!({"script": prev_id}), 5)
                .await;
        }
        let cfg_json = serde_json::to_string(overlay)?;
        let decl = format!(
            "() => {{ try {{ const cfg = {cfg_json}; window.__zbrowser_pending_overlay = cfg; const apply = () => {{ try {{ if (window.__zbrowser && window.__zbrowser.configureOverlay) window.__zbrowser.configureOverlay(cfg); }} catch (_) {{}} }}; if (document.documentElement) apply(); document.addEventListener('DOMContentLoaded', apply, {{ once: true }}); window.addEventListener('load', apply, {{ once: true }}); }} catch (_) {{}} }}"
        );
        if let Ok(res) = self
            .rpc
            .call(
                "script.addPreloadScript",
                json!({"functionDeclaration": decl}),
                6,
            )
            .await
            && let Some(id) = res.get("script").and_then(Value::as_str)
        {
            self.overlay_preload_id = Some(id.to_string());
        }
        Ok(())
    }

    async fn pending_dialog(&self) -> Option<BrowserDialogInfo> {
        self.rpc.events.lock().await.pending_dialog.clone()
    }

    async fn handle_dialog(&mut self, accept: bool, prompt_text: Option<&str>) -> Result<()> {
        let mut params = json!({
            "context": self.active_context,
            "accept": accept,
        });
        if let Some(txt) = prompt_text {
            params["userText"] = json!(txt);
        }
        self.rpc
            .call("browsingContext.handleUserPrompt", params, 8)
            .await?;
        self.rpc.events.lock().await.pending_dialog = None;
        Ok(())
    }

    async fn list_cookies(&mut self) -> Result<Vec<Value>> {
        if let Ok(res) = self
            .rpc
            .call(
                "storage.getCookies",
                json!({"partition": {"type": "context", "context": self.active_context}}),
                8,
            )
            .await
            && let Some(arr) = res.get("cookies").and_then(Value::as_array)
        {
            let normalized: Vec<Value> = arr
                .iter()
                .map(|c| {
                    let val_str = c
                        .get("value")
                        .and_then(|v| v.get("value").and_then(Value::as_str).or_else(|| v.as_str()))
                        .unwrap_or("");
                    json!({
                        "name": c.get("name").and_then(Value::as_str).unwrap_or(""),
                        "value": val_str,
                        "domain": c.get("domain").and_then(Value::as_str).unwrap_or(""),
                        "path": c.get("path").and_then(Value::as_str).unwrap_or("/"),
                        "httpOnly": c.get("httpOnly").and_then(Value::as_bool).unwrap_or(false),
                        "secure": c.get("secure").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect();
            return Ok(normalized);
        }
        let js = r#"(() => {
            const raw = document.cookie || '';
            if (!raw.trim()) return [];
            return raw.split(';').map((pair) => {
                const idx = pair.indexOf('=');
                const name = (idx >= 0 ? pair.slice(0, idx) : pair).trim();
                const value = idx >= 0 ? pair.slice(idx + 1).trim() : '';
                return { name, value, domain: location.hostname, path: '/', httpOnly: false, secure: location.protocol === 'https:' };
            }).filter((c) => c.name.length > 0);
        })()"#;
        let val = self.eval_bridge(js, 8).await?;
        Ok(val.as_array().cloned().unwrap_or_default())
    }

    async fn set_cookies(&mut self, cookies: &[Value]) -> Result<usize> {
        let mut applied = 0usize;
        for c in cookies {
            let Some(name) = c.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()) else {
                continue;
            };
            let value = c.get("value").and_then(Value::as_str).unwrap_or("");
            let domain = c.get("domain").and_then(Value::as_str).unwrap_or("");
            let path = c.get("path").and_then(Value::as_str).unwrap_or("/");
            let mut cookie_obj = json!({
                "name": name,
                "value": { "type": "string", "value": value },
                "path": path,
                "httpOnly": c.get("httpOnly").and_then(Value::as_bool).unwrap_or(false),
                "secure": c.get("secure").and_then(Value::as_bool).unwrap_or(false),
            });
            if !domain.is_empty() {
                cookie_obj["domain"] = json!(domain);
            }
            let bidi_ok = self
                .rpc
                .call(
                    "storage.setCookie",
                    json!({
                        "cookie": cookie_obj,
                        "partition": {"type": "context", "context": self.active_context}
                    }),
                    6,
                )
                .await
                .is_ok();
            if bidi_ok {
                applied += 1;
            }
        }
        Ok(applied)
    }

    async fn clear_cookies(&mut self) -> Result<()> {
        let _ = self
            .rpc
            .call(
                "storage.deleteCookies",
                json!({"partition": {"type": "context", "context": self.active_context}}),
                8,
            )
            .await;
        Ok(())
    }

    async fn list_frames(&mut self) -> Result<Vec<BrowserFrameInfo>> {
        let tree = self
            .rpc
            .call(
                "browsingContext.getTree",
                json!({"root": self.active_context}),
                8,
            )
            .await?;
        let mut frames = Vec::new();
        let active_sel = self
            .active_frame_context
            .as_deref()
            .unwrap_or(self.active_context.as_str());
        if let Some(roots) = tree.get("contexts").and_then(Value::as_array) {
            for root in roots {
                collect_bidi_frames(root, None, active_sel, &mut frames);
            }
        }
        Ok(frames)
    }

    async fn select_frame(&mut self, target: Option<&str>) -> Result<BrowserFrameInfo> {
        let frames = self.list_frames().await?;
        let needle = target.map(str::trim).unwrap_or("");
        if needle.is_empty() || needle.eq_ignore_ascii_case("main") || needle == "0" {
            self.active_frame_context = None;
            let mut main = frames
                .into_iter()
                .next()
                .ok_or_else(|| ZenkoError::Tool("no main frame in Firefox tab".into()))?;
            main.active = true;
            return Ok(main);
        }
        let matched = match needle.parse::<usize>() {
            Ok(idx) => frames.get(idx).cloned(),
            Err(_) => {
                let lower = needle.to_ascii_lowercase();
                frames
                    .iter()
                    .find(|f| {
                        f.frame_id == needle || f.url.to_ascii_lowercase().contains(&lower)
                    })
                    .cloned()
            }
        }
        .ok_or_else(|| ZenkoError::NotFound(format!("Firefox iframe `{needle}` not found")))?;
        self.active_frame_context = match matched.is_main {
            true => None,
            false => Some(matched.frame_id.clone()),
        };
        Ok(BrowserFrameInfo {
            active: true,
            ..matched
        })
    }

    async fn shutdown(&mut self) -> Result<()> {
        for uc_id in self.isolated_user_contexts.drain(..) {
            let _ = self
                .rpc
                .call("browser.removeUserContext", json!({"userContext": uc_id}), 3)
                .await;
        }
        let _ = self.rpc.call("session.end", json!({}), 3).await;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        Ok(())
    }
}

fn collect_bidi_frames(
    node: &Value,
    parent_id: Option<&str>,
    active_ctx: &str,
    out: &mut Vec<BrowserFrameInfo>,
) {
    let fid = node
        .get("context")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if fid.is_empty() {
        return;
    }
    let is_main = parent_id.is_none();
    out.push(BrowserFrameInfo {
        index: out.len(),
        frame_id: fid.clone(),
        parent_id: parent_id.map(String::from),
        name: String::new(),
        url: node
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        is_main,
        active: fid == active_ctx,
    });
    if let Some(children) = node.get("children").and_then(Value::as_array) {
        for child in children {
            collect_bidi_frames(child, Some(&fid), active_ctx, out);
        }
    }
}

fn pick_free_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| ZenkoError::Tool(format!("failed to reserve BiDi port: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| ZenkoError::Tool(format!("failed to read BiDi port: {e}")))?
        .port();
    drop(listener);
    Ok(port)
}

fn is_snap_firefox_binary(bin: &std::path::Path) -> bool {
    let raw = bin.to_string_lossy();
    if raw.contains("/snap/") {
        return true;
    }
    std::fs::canonicalize(bin)
        .ok()
        .is_some_and(|resolved| resolved.to_string_lossy().contains("/snap/"))
}

fn resolve_firefox_profile_dir(bin: &std::path::Path, base_profile_dir: &std::path::Path) -> PathBuf {
    if is_snap_firefox_binary(bin)
        && let Some(home) = dirs::home_dir()
    {
        let leaf = base_profile_dir
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("default");
        return home.join(ZBROWSER_SNAP_FIREFOX_PROFILE_REL).join(leaf);
    }
    base_profile_dir.join("firefox_bidi")
}

async fn read_bidi_stderr_brief(stderr: Option<tokio::process::ChildStderr>) -> String {
    let Some(err) = stderr else {
        return String::new();
    };
    let mut rdr = BufReader::new(err);
    let mut buf = String::new();
    let _ = tokio::time::timeout(Duration::from_millis(500), async {
        let mut line = String::new();
        while buf.len() < 600 {
            line.clear();
            match rdr.read_line(&mut line).await {
                Ok(0) | Err(_) => break,
                Ok(_) => buf.push_str(&line),
            }
        }
    })
    .await;
    buf.trim().to_string()
}

async fn wait_for_bidi_rpc(ws_url: &str, child: &mut Child) -> Result<BidiRpc> {
    let deadline = Instant::now() + Duration::from_millis(ZBROWSER_CDP_STARTUP_TIMEOUT_MS);
    let mut last_err = String::new();
    while Instant::now() < deadline {
        if let Ok(Some(status)) = child.try_wait() {
            return Err(ZenkoError::Tool(format!(
                "Firefox exited early ({status}) before WebDriver BiDi `{ws_url}` became ready"
            )));
        }
        match BidiRpc::connect(ws_url).await {
            Ok(rpc) => return Ok(rpc),
            Err(e) => {
                last_err = e.to_string();
                tokio::time::sleep(Duration::from_millis(ZBROWSER_CDP_POLL_INTERVAL_MS)).await;
            }
        }
    }
    Err(ZenkoError::Tool(format!(
        "Firefox WebDriver BiDi `{ws_url}` did not become ready: {last_err}"
    )))
}

fn write_firefox_prefs(profile_dir: &PathBuf, mode: BrowserDisplayMode, mute_audio: bool) {
    let mut prefs = String::new();
    let table = match mode {
        BrowserDisplayMode::Gui => ZBROWSER_FIREFOX_GUI_PREFS,
        BrowserDisplayMode::Headless | BrowserDisplayMode::Attach => ZBROWSER_FIREFOX_LOW_RAM_PREFS,
    };
    for &(key, val) in table {
        prefs.push_str(&format!("user_pref(\"{key}\", {val});\n"));
    }
    match mute_audio {
        true => prefs.push_str("user_pref(\"media.volume_scale\", \"0.0\");\n"),
        false => {
            prefs.push_str("user_pref(\"media.autoplay.default\", 0);\n");
            prefs.push_str("user_pref(\"media.autoplay.blocking_policy\", 0);\n");
        }
    }
    let _ = std::fs::write(profile_dir.join("user.js"), prefs);
}
