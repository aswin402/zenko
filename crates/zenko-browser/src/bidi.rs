//! Pure-Rust W3C WebDriver BiDi WebSocket Backend (`BidiBackend`) for Firefox / LibreWolf / Zen.
//! Zero GeckoDriver, zero Node.js, zero Python — launches Firefox with `--remote-debugging-port`
//! and speaks native WebDriver BiDi JSON-RPC over `tokio-tungstenite`.

use crate::backend::{BrowserBackend, LaunchSpec};
use crate::cdp::ZBROWSER_BRIDGE_JS;
use crate::discovery::discover_firefox_binary;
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
    BrowserDisplayMode, BrowserTabInfo, Result, ZBROWSER_BACKEND_ID_FIREFOX,
    ZBROWSER_CDP_POLL_INTERVAL_MS, ZBROWSER_CDP_STARTUP_TIMEOUT_MS, ZBROWSER_MAX_TABS,
    ZBROWSER_SNAP_FIREFOX_PROFILE_REL, ZenkoError,
};

struct BidiRpc {
    next_id: Arc<AtomicU64>,
    tx: mpsc::UnboundedSender<String>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>,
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
        let pending_reader = pending.clone();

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
                    && let Some(id) = val.get("id").and_then(Value::as_u64)
                {
                    let resp = match val.get("type").and_then(Value::as_str) {
                        Some("error") => {
                            let err = val.get("error").and_then(Value::as_str).unwrap_or("bidi_error");
                            let msg = val.get("message").and_then(Value::as_str).unwrap_or("BiDi call failed");
                            Err(ZenkoError::Tool(format!("WebDriver BiDi {err}: {msg}")))
                        }
                        _ => Ok(val.get("result").cloned().unwrap_or(Value::Null)),
                    };
                    if let Some(waiter) = pending_reader.lock().await.remove(&id) {
                        let _ = waiter.send(resp);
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
        write_firefox_prefs(&profile_dir, spec.mute_audio);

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
        let _ = rpc
            .call(
                "script.addPreloadScript",
                json!({"functionDeclaration": preload_fn}),
                8,
            )
            .await;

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
        };
        let _ = backend
            .set_viewport(spec.viewport_width, spec.viewport_height)
            .await;
        let _ = backend.ensure_bridge().await;
        Ok(backend)
    }

    async fn ensure_bridge(&self) -> Result<()> {
        let _ = self
            .rpc
            .call(
                "script.evaluate",
                json!({
                    "expression": ZBROWSER_BRIDGE_JS,
                    "target": {"context": self.active_context},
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
                    "target": {"context": self.active_context},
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
        let _ = self.ensure_bridge().await;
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
        }
        Ok(remaining)
    }

    async fn navigate(&mut self, url: &str, timeout_secs: u64) -> Result<(String, String)> {
        self.rpc
            .call(
                "browsingContext.navigate",
                json!({
                    "context": self.active_context,
                    "url": url,
                    "wait": "complete"
                }),
                timeout_secs,
            )
            .await?;
        tokio::time::sleep(Duration::from_millis(200)).await;
        let _ = self.ensure_bridge().await;
        Ok(self.current_url_and_title().await)
    }

    async fn history_delta(&mut self, delta: i32) -> Result<(String, String)> {
        self.rpc
            .call(
                "browsingContext.traverseHistory",
                json!({"context": self.active_context, "delta": delta}),
                12,
            )
            .await?;
        tokio::time::sleep(Duration::from_millis(220)).await;
        let _ = self.ensure_bridge().await;
        Ok(self.current_url_and_title().await)
    }

    async fn reload(&mut self) -> Result<(String, String)> {
        self.rpc
            .call(
                "browsingContext.reload",
                json!({"context": self.active_context, "wait": "complete"}),
                15,
            )
            .await?;
        let _ = self.ensure_bridge().await;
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
        let _ = self.ensure_bridge().await;
        self.eval_raw(expr, timeout_secs).await
    }

    async fn wait_settle_and_url(&mut self, _timeout_secs: u64) -> Result<(String, String)> {
        tokio::time::sleep(Duration::from_millis(260)).await;
        let _ = self.ensure_bridge().await;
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

    async fn shutdown(&mut self) -> Result<()> {
        let _ = self.rpc.call("session.end", json!({}), 3).await;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        Ok(())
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

fn write_firefox_prefs(profile_dir: &PathBuf, mute_audio: bool) {
    let autoplay_pref = match mute_audio {
        true => "user_pref(\"media.volume_scale\", \"0.0\");\n",
        false => "user_pref(\"media.autoplay.default\", 0);\nuser_pref(\"media.autoplay.blocking_policy\", 0);\n",
    };
    let prefs = format!(
        "user_pref(\"browser.shell.checkDefaultBrowser\", false);\n\
         user_pref(\"datareporting.policy.dataSubmissionEnabled\", false);\n\
         user_pref(\"toolkit.telemetry.enabled\", false);\n\
         {autoplay_pref}"
    );
    let _ = std::fs::write(profile_dir.join("user.js"), prefs);
}
