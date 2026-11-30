//! Pure-Rust Chrome DevTools Protocol (CDP) WebSocket Backend (`CdpBackend`).
//! Zero Node.js, zero Playwright, zero OpenSSL — talks native WebSocket JSON-RPC via
//! `tokio-tungstenite` directly to Chromium / `chrome-headless-shell` (Headless, GUI, or Attach).

use crate::backend::{BrowserBackend, LaunchSpec};
use crate::discovery::discover_chromium_binary;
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
use tokio::process::{Child, Command};
use tokio::sync::{Mutex, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;
use zenko_core::{
    BrowserDisplayMode, BrowserTabInfo, Result, ZBROWSER_CDP_POLL_INTERVAL_MS,
    ZBROWSER_CDP_STARTUP_TIMEOUT_MS, ZBROWSER_LOW_RAM_FLAGS, ZBROWSER_MAX_TABS, ZenkoError,
};

pub const ZBROWSER_BRIDGE_JS: &str = include_str!("bridge.js");

struct CdpRpc {
    next_id: AtomicU64,
    tx: mpsc::UnboundedSender<String>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>,
    _reader_handle: tokio::task::JoinHandle<()>,
}

impl CdpRpc {
    async fn connect(ws_url: &str) -> Result<Self> {
        let (ws_stream, _) = tokio_tungstenite::connect_async(ws_url)
            .await
            .map_err(|e| ZenkoError::Tool(format!("CDP WebSocket connect failed ({ws_url}): {e}")))?;
        let (mut write, mut read) = ws_stream.split();
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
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
                    let resp = match val.get("error") {
                        Some(err) => Err(ZenkoError::Tool(format!(
                            "CDP error: {}",
                            err.get("message")
                                .and_then(Value::as_str)
                                .unwrap_or("unknown CDP error")
                        ))),
                        None => Ok(val.get("result").cloned().unwrap_or(Value::Null)),
                    };
                    if let Some(waiter) = pending_reader.lock().await.remove(&id) {
                        let _ = waiter.send(resp);
                    }
                }
            }
            writer_handle.abort();
            let mut map = pending_reader.lock().await;
            for (_, waiter) in map.drain() {
                let _ = waiter.send(Err(ZenkoError::Tool("CDP WebSocket disconnected".into())));
            }
        });

        Ok(Self {
            next_id: AtomicU64::new(1),
            tx,
            pending,
            _reader_handle: reader_handle,
        })
    }

    async fn call(
        &self,
        session_id: Option<&str>,
        method: &str,
        params: Value,
        timeout_secs: u64,
    ) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut payload = json!({
            "id": id,
            "method": method,
            "params": params,
        });
        if let Some(sid) = session_id {
            payload["sessionId"] = json!(sid);
        }
        let encoded = serde_json::to_string(&payload)?;
        let (resp_tx, resp_rx) = oneshot::channel();
        self.pending.lock().await.insert(id, resp_tx);
        if self.tx.send(encoded).is_err() {
            self.pending.lock().await.remove(&id);
            return Err(ZenkoError::Tool("CDP WebSocket writer closed".into()));
        }
        let dur = Duration::from_secs(timeout_secs.clamp(2, 60));
        match tokio::time::timeout(dur, resp_rx).await {
            Ok(Ok(inner)) => inner,
            Ok(Err(_)) => Err(ZenkoError::Tool(format!("CDP `{method}` channel closed"))),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(ZenkoError::Tool(format!(
                    "CDP `{method}` timed out after {}s",
                    dur.as_secs()
                )))
            }
        }
    }
}

impl Drop for CdpRpc {
    fn drop(&mut self) {
        self._reader_handle.abort();
    }
}

pub struct CdpBackend {
    mode: BrowserDisplayMode,
    binary_path: Option<String>,
    cdp_http_base: String,
    child: Option<Child>,
    rpc: CdpRpc,
    active_target_id: String,
    active_session_id: String,
    viewport_width: u32,
    viewport_height: u32,
    block_images: bool,
}

impl CdpBackend {
    pub async fn launch(spec: LaunchSpec) -> Result<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| ZenkoError::Tool(format!("CDP HTTP client failed: {e}")))?;

        let (cdp_http_base, child, binary_path) = match spec.mode {
            BrowserDisplayMode::Attach => {
                let raw = spec
                    .cdp_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| {
                        ZenkoError::Config(
                            "attach mode requires `cdp_url` (e.g. `http://127.0.0.1:9222`)".into(),
                        )
                    })?;
                (raw.trim_end_matches('/').to_string(), None, None)
            }
            BrowserDisplayMode::Headless | BrowserDisplayMode::Gui => {
                let override_str = spec
                    .binary_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let discovered = discover_chromium_binary(&override_str, spec.mode).ok_or_else(
                    || {
                        ZenkoError::Config(
                            "No Chromium/Chrome/Brave/Edge binary found for `zbrowser`. Install chromium or set `[browser].binary_path` in zenko.toml."
                                .into(),
                        )
                    },
                )?;
                let port = pick_free_local_port()?;
                std::fs::create_dir_all(&spec.profile_dir)?;
                let child = spawn_chromium_process(
                    &discovered.path,
                    discovered.is_headless_shell,
                    spec.mode,
                    port,
                    &spec.profile_dir,
                    spec.viewport_width,
                    spec.viewport_height,
                )?;
                (
                    format!("http://127.0.0.1:{port}"),
                    Some(child),
                    Some(discovered.path.to_string_lossy().into_owned()),
                )
            }
        };

        let browser_ws_url = wait_for_cdp_ws(&http, &cdp_http_base).await?;
        let rpc = CdpRpc::connect(&browser_ws_url).await?;

        // Ensure at least one page target exists and attach with flattened session routing.
        let mut backend = Self {
            mode: spec.mode,
            binary_path,
            cdp_http_base,
            child,
            rpc,
            active_target_id: String::new(),
            active_session_id: String::new(),
            viewport_width: spec.viewport_width,
            viewport_height: spec.viewport_height,
            block_images: spec.block_images,
        };

        let tabs = backend.list_tabs().await?;
        let initial_target = match tabs.first() {
            Some(t) => t.id.clone(),
            None => {
                let created = backend
                    .rpc
                    .call(None, "Target.createTarget", json!({"url": "about:blank"}), 10)
                    .await?;
                created
                    .get("targetId")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string()
            }
        };
        if initial_target.is_empty() {
            return Err(ZenkoError::Tool("failed to acquire initial browser tab".into()));
        }
        backend.attach_to_target(&initial_target).await?;
        Ok(backend)
    }

    async fn attach_to_target(&mut self, target_id: &str) -> Result<()> {
        let attached = self
            .rpc
            .call(
                None,
                "Target.attachToTarget",
                json!({"targetId": target_id, "flatten": true}),
                10,
            )
            .await?;
        let sid = attached
            .get("sessionId")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("Target.attachToTarget missing sessionId".into()))?
            .to_string();

        self.active_target_id = target_id.to_string();
        self.active_session_id = sid;

        // Enable core CDP domains and register `zbrowser_bridge.js` for every new document!
        let _ = self.call_active("Page.enable", json!({}), 8).await;
        let _ = self.call_active("Runtime.enable", json!({}), 8).await;
        let _ = self.call_active("Network.enable", json!({}), 8).await;
        if self.block_images && self.mode == BrowserDisplayMode::Headless {
            let _ = self
                .call_active(
                    "Network.setBlockedURLs",
                    json!({"urls": ["*.png", "*.jpg", "*.jpeg", "*.gif", "*.webp", "*.mp4", "*.woff2"]}),
                    6,
                )
                .await;
        }
        let _ = self
            .call_active(
                "Page.addScriptToEvaluateOnNewDocument",
                json!({"source": ZBROWSER_BRIDGE_JS}),
                8,
            )
            .await;
        if self.mode == BrowserDisplayMode::Headless {
            let _ = self
                .set_viewport(self.viewport_width, self.viewport_height)
                .await;
        }
        let _ = self.ensure_bridge_installed().await;
        Ok(())
    }

    async fn call_active(&self, method: &str, params: Value, timeout_secs: u64) -> Result<Value> {
        self.rpc
            .call(
                Some(self.active_session_id.as_str()),
                method,
                params,
                timeout_secs,
            )
            .await
    }

    async fn ensure_bridge_installed(&self) -> Result<()> {
        let _ = self
            .call_active(
                "Runtime.evaluate",
                json!({
                    "expression": ZBROWSER_BRIDGE_JS,
                    "returnByValue": true
                }),
                8,
            )
            .await?;
        Ok(())
    }

    async fn current_url_and_title(&self) -> (String, String) {
        let res = self
            .call_active(
                "Runtime.evaluate",
                json!({
                    "expression": "({url: location.href, title: document.title || ''})",
                    "returnByValue": true
                }),
                5,
            )
            .await;
        match res {
            Ok(v) => {
                let obj = v.get("result").and_then(|r| r.get("value"));
                let url = obj
                    .and_then(|o| o.get("url"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                let title = obj
                    .and_then(|o| o.get("title"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                (url, title)
            }
            Err(_) => (String::new(), String::new()),
        }
    }

    async fn wait_document_ready(&self, timeout_secs: u64) {
        let deadline = Instant::now() + Duration::from_secs(timeout_secs.clamp(2, 30));
        while Instant::now() < deadline {
            if let Ok(v) = self
                .call_active(
                    "Runtime.evaluate",
                    json!({
                        "expression": "document.readyState",
                        "returnByValue": true
                    }),
                    4,
                )
                .await
            {
                let state = v
                    .get("result")
                    .and_then(|r| r.get("value"))
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if state == "complete" {
                    // Brief settle for immediate SPA hydration
                    tokio::time::sleep(Duration::from_millis(220)).await;
                    return;
                }
            }
            tokio::time::sleep(Duration::from_millis(120)).await;
        }
    }
}

#[async_trait]
impl BrowserBackend for CdpBackend {
    fn backend_name(&self) -> &'static str {
        "cdp_chromium"
    }

    fn mode(&self) -> BrowserDisplayMode {
        self.mode
    }

    fn binary_path(&self) -> Option<&str> {
        self.binary_path.as_deref()
    }

    fn cdp_endpoint(&self) -> Option<&str> {
        Some(self.cdp_http_base.as_str())
    }

    fn is_alive(&mut self) -> bool {
        match self.child.as_mut() {
            Some(child) => matches!(child.try_wait(), Ok(None)),
            None => true,
        }
    }

    async fn list_tabs(&mut self) -> Result<Vec<BrowserTabInfo>> {
        let res = self.rpc.call(None, "Target.getTargets", json!({}), 8).await?;
        let mut tabs: Vec<BrowserTabInfo> = res
            .get("targetInfos")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter(|t| t.get("type").and_then(Value::as_str) == Some("page"))
                    .enumerate()
                    .map(|(idx, t)| {
                        let id = t
                            .get("targetId")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        BrowserTabInfo {
                            active: id == self.active_target_id,
                            id,
                            index: idx,
                            title: t
                                .get("title")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                            url: t
                                .get("url")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !tabs.is_empty() && !tabs.iter().any(|t| t.active) {
            tabs[0].active = true;
        }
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
            .call(None, "Target.createTarget", json!({"url": url}), 15)
            .await?;
        let target_id = created
            .get("targetId")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("Target.createTarget returned no targetId".into()))?
            .to_string();
        let _ = self
            .rpc
            .call(None, "Target.activateTarget", json!({"targetId": target_id}), 6)
            .await;
        self.attach_to_target(&target_id).await?;
        self.wait_document_ready(12).await;
        let _ = self.ensure_bridge_installed().await;
        let (final_url, title) = self.current_url_and_title().await;
        Ok(BrowserTabInfo {
            id: target_id,
            index: existing.len(),
            title,
            url: final_url,
            active: true,
        })
    }

    async fn switch_tab(&mut self, tab_ref: &str) -> Result<BrowserTabInfo> {
        let tabs = self.list_tabs().await?;
        let target = if let Ok(idx) = tab_ref.trim().parse::<usize>() {
            tabs.get(idx).cloned()
        } else {
            tabs.iter()
                .find(|t| t.id == tab_ref.trim() || t.url.contains(tab_ref.trim()))
                .cloned()
        }
        .ok_or_else(|| ZenkoError::NotFound(format!("browser tab `{tab_ref}` not found")))?;

        let _ = self
            .rpc
            .call(
                None,
                "Target.activateTarget",
                json!({"targetId": target.id}),
                6,
            )
            .await;
        self.attach_to_target(&target.id).await?;
        Ok(BrowserTabInfo {
            active: true,
            ..target
        })
    }

    async fn close_tab(&mut self, tab_ref: Option<&str>) -> Result<Vec<BrowserTabInfo>> {
        let tabs = self.list_tabs().await?;
        let close_id = match tab_ref.map(str::trim).filter(|s| !s.is_empty()) {
            Some(r) => {
                if let Ok(idx) = r.parse::<usize>() {
                    tabs.get(idx).map(|t| t.id.clone())
                } else {
                    tabs.iter().find(|t| t.id == r).map(|t| t.id.clone())
                }
            }
            None => Some(self.active_target_id.clone()),
        }
        .ok_or_else(|| ZenkoError::NotFound("target tab not found".into()))?;

        let _ = self
            .rpc
            .call(None, "Target.closeTarget", json!({"targetId": close_id}), 8)
            .await;
        let remaining = self.list_tabs().await?;
        if close_id == self.active_target_id
            && let Some(first) = remaining.first()
        {
            let _ = self.attach_to_target(&first.id).await;
        }
        Ok(remaining)
    }

    async fn navigate(&mut self, url: &str, timeout_secs: u64) -> Result<(String, String)> {
        let nav = self
            .call_active("Page.navigate", json!({"url": url}), timeout_secs)
            .await?;
        if let Some(err_text) = nav.get("errorText").and_then(Value::as_str)
            && !err_text.is_empty()
        {
            return Err(ZenkoError::Tool(format!("navigation failed: {err_text}")));
        }
        self.wait_document_ready(timeout_secs).await;
        let _ = self.ensure_bridge_installed().await;
        Ok(self.current_url_and_title().await)
    }

    async fn history_delta(&mut self, delta: i32) -> Result<(String, String)> {
        let hist = self
            .call_active("Page.getNavigationHistory", json!({}), 8)
            .await?;
        let cur_idx = hist.get("currentIndex").and_then(Value::as_i64).unwrap_or(0);
        let entries = hist
            .get("entries")
            .and_then(Value::as_array)
            .ok_or_else(|| ZenkoError::Tool("no browser navigation history".into()))?;
        let next_idx = cur_idx + i64::from(delta);
        if next_idx < 0 || (next_idx as usize) >= entries.len() {
            return Err(ZenkoError::Tool(
                "no further browser history entry in that direction".into(),
            ));
        }
        let entry_id = entries[next_idx as usize]
            .get("id")
            .and_then(Value::as_i64)
            .ok_or_else(|| ZenkoError::Tool("missing history entry id".into()))?;
        self.call_active(
            "Page.navigateToHistoryEntry",
            json!({"entryId": entry_id}),
            15,
        )
        .await?;
        self.wait_document_ready(12).await;
        let _ = self.ensure_bridge_installed().await;
        Ok(self.current_url_and_title().await)
    }

    async fn reload(&mut self) -> Result<(String, String)> {
        self.call_active("Page.reload", json!({}), 15).await?;
        self.wait_document_ready(12).await;
        let _ = self.ensure_bridge_installed().await;
        Ok(self.current_url_and_title().await)
    }

    async fn set_viewport(&mut self, width: u32, height: u32) -> Result<()> {
        self.viewport_width = width;
        self.viewport_height = height;
        self.call_active(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width": width,
                "height": height,
                "deviceScaleFactor": 1,
                "mobile": false
            }),
            8,
        )
        .await?;
        Ok(())
    }

    async fn eval_bridge(&mut self, expr: &str, timeout_secs: u64) -> Result<Value> {
        let _ = self.ensure_bridge_installed().await;
        let res = self
            .call_active(
                "Runtime.evaluate",
                json!({
                    "expression": expr,
                    "awaitPromise": true,
                    "returnByValue": true
                }),
                timeout_secs,
            )
            .await?;
        if let Some(exc) = res.get("exceptionDetails") {
            let msg = exc
                .get("exception")
                .and_then(|e| e.get("description"))
                .or_else(|| exc.get("text"))
                .and_then(Value::as_str)
                .unwrap_or("JavaScript evaluation failed");
            return Err(ZenkoError::Tool(msg.to_string()));
        }
        Ok(res
            .get("result")
            .and_then(|r| r.get("value"))
            .cloned()
            .unwrap_or(Value::Null))
    }

    async fn wait_settle_and_url(&mut self, timeout_secs: u64) -> Result<(String, String)> {
        self.wait_document_ready(timeout_secs).await;
        let _ = self.ensure_bridge_installed().await;
        Ok(self.current_url_and_title().await)
    }

    async fn dispatch_key(&mut self, key: &str, modifiers: u8) -> Result<()> {
        let (k, code, vkey) = map_key_descriptor(key);
        let text = match k.len() == 1 {
            true => k,
            false => "",
        };
        self.call_active(
            "Input.dispatchKeyEvent",
            json!({
                "type": "keyDown",
                "key": k,
                "code": code,
                "windowsVirtualKeyCode": vkey,
                "modifiers": modifiers,
                "text": text
            }),
            8,
        )
        .await?;
        self.call_active(
            "Input.dispatchKeyEvent",
            json!({
                "type": "keyUp",
                "key": k,
                "code": code,
                "windowsVirtualKeyCode": vkey,
                "modifiers": modifiers
            }),
            8,
        )
        .await?;
        Ok(())
    }

    async fn capture_png(&mut self, full_page: bool) -> Result<Vec<u8>> {
        let res = self
            .call_active(
                "Page.captureScreenshot",
                json!({
                    "format": "png",
                    "captureBeyondViewport": full_page
                }),
                20,
            )
            .await?;
        let b64 = res
            .get("data")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("CDP screenshot returned no data".into()))?;
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| ZenkoError::Tool(format!("invalid screenshot base64: {e}")))
    }

    async fn shutdown(&mut self) -> Result<()> {
        if self.mode != BrowserDisplayMode::Attach {
            let _ = self.rpc.call(None, "Browser.close", json!({}), 3).await;
            if let Some(mut child) = self.child.take() {
                let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
                let _ = child.kill().await;
                let _ = child.wait().await;
            }
        }
        Ok(())
    }
}

fn pick_free_local_port() -> Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")
        .map_err(|e| ZenkoError::Tool(format!("failed to reserve CDP port: {e}")))?;
    let port = listener
        .local_addr()
        .map_err(|e| ZenkoError::Tool(format!("failed to read CDP port: {e}")))?
        .port();
    drop(listener);
    Ok(port)
}

fn spawn_chromium_process(
    binary: &PathBuf,
    is_headless_shell: bool,
    mode: BrowserDisplayMode,
    port: u16,
    profile_dir: &PathBuf,
    width: u32,
    height: u32,
) -> Result<Child> {
    let mut cmd = Command::new(binary);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);

    cmd.arg(format!("--remote-debugging-port={port}"));
    cmd.arg(format!("--user-data-dir={}", profile_dir.display()));
    cmd.arg(format!("--window-size={width},{height}"));
    for flag in ZBROWSER_LOW_RAM_FLAGS {
        cmd.arg(flag);
    }

    match mode {
        BrowserDisplayMode::Headless => {
            if !is_headless_shell {
                cmd.arg("--headless=new");
            }
            cmd.arg("--disable-gpu");
            cmd.arg("--disable-software-rasterizer");
        }
        BrowserDisplayMode::Gui => {
            // Visible desktop window; keep GPU enabled if available for smooth GUI rendering.
        }
        BrowserDisplayMode::Attach => {}
    }
    cmd.arg("about:blank");

    cmd.spawn()
        .map_err(|e| ZenkoError::Tool(format!("failed to launch `{}`: {e}", binary.display())))
}

async fn wait_for_cdp_ws(http: &reqwest::Client, base_url: &str) -> Result<String> {
    let version_url = format!("{base_url}/json/version");
    let deadline = Instant::now() + Duration::from_millis(ZBROWSER_CDP_STARTUP_TIMEOUT_MS);
    while Instant::now() < deadline {
        if let Ok(resp) = http.get(&version_url).send().await
            && resp.status().is_success()
            && let Ok(val) = resp.json::<Value>().await
            && let Some(ws) = val.get("webSocketDebuggerUrl").and_then(Value::as_str)
        {
            return Ok(ws.to_string());
        }
        tokio::time::sleep(Duration::from_millis(ZBROWSER_CDP_POLL_INTERVAL_MS)).await;
    }
    Err(ZenkoError::Tool(format!(
        "browser CDP endpoint `{version_url}` did not become ready within {}ms",
        ZBROWSER_CDP_STARTUP_TIMEOUT_MS
    )))
}

fn map_key_descriptor(raw: &str) -> (&str, &str, u32) {
    match raw.trim() {
        "Enter" | "enter" | "Return" => ("Enter", "Enter", 13),
        "Escape" | "escape" | "Esc" => ("Escape", "Escape", 27),
        "Tab" | "tab" => ("Tab", "Tab", 9),
        "Backspace" | "backspace" => ("Backspace", "Backspace", 8),
        "Delete" | "delete" => ("Delete", "Delete", 46),
        "ArrowDown" | "Down" => ("ArrowDown", "ArrowDown", 40),
        "ArrowUp" | "Up" => ("ArrowUp", "ArrowUp", 38),
        "ArrowLeft" | "Left" => ("ArrowLeft", "ArrowLeft", 37),
        "ArrowRight" | "Right" => ("ArrowRight", "ArrowRight", 39),
        "PageDown" => ("PageDown", "PageDown", 34),
        "PageUp" => ("PageUp", "PageUp", 33),
        "Home" => ("Home", "Home", 36),
        "End" => ("End", "End", 35),
        "Space" | " " => (" ", "Space", 32),
        other => (other, other, 0),
    }
}
