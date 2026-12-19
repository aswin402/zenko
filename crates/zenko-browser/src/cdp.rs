//! Pure-Rust Chrome DevTools Protocol (CDP) WebSocket Backend (`CdpBackend`).
//! Zero Node.js, zero Playwright, zero OpenSSL — talks native WebSocket JSON-RPC via
//! `tokio-tungstenite` directly to Chromium / `chrome-headless-shell` (Headless, GUI, or Attach).

use crate::axtree::wildcard_match_ci;
use crate::backend::{BrowserBackend, CdpEngineFlavor, LaunchSpec};
use crate::discovery::{
    DesktopDisplayTarget, detect_desktop_display, discover_chromium_binary,
    discover_lightpanda_binary, discover_moli_binary, discover_obscura_binary,
    discover_running_cdp_endpoint,
};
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
use tokio::process::{Child, ChildStderr, Command};
use tokio::sync::{Mutex, mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;
use zenko_core::{
    BrowserDialogInfo, BrowserDisplayMode, BrowserDownloadInfo, BrowserEmulateSpec,
    BrowserFrameInfo, BrowserRouteRule, BrowserTabInfo, HUB_SUBDIR_ARTIFACTS_DOWNLOADS, Result,
    ZBROWSER_BACKEND_ID_CDP, ZBROWSER_BACKEND_ID_LIGHTPANDA, ZBROWSER_BACKEND_ID_MOLI,
    ZBROWSER_BACKEND_ID_OBSCURA, ZBROWSER_BLOCKED_ASSET_PATTERNS, ZBROWSER_BRIDGE_MISSING_SENTINEL,
    ZBROWSER_BRIDGE_VERSION, ZBROWSER_CDP_FAST_POLL_PROBES, ZBROWSER_CDP_POLL_INTERVAL_MS,
    ZBROWSER_CDP_SLOW_POLL_INTERVAL_MS, ZBROWSER_CDP_STARTUP_TIMEOUT_MS,
    ZBROWSER_CHROMIUM_GUI_GPU_FLAGS, ZBROWSER_CHROMIUM_GUI_HEAP_FLAGS,
    ZBROWSER_CHROMIUM_HEADLESS_HEAP_FLAGS, ZBROWSER_DENIED_CDP_METHODS, ZBROWSER_GUI_AUTOPLAY_FLAG,
    ZBROWSER_HEADLESS_AUDIO_FLAG, ZBROWSER_IGNORED_URL_PREFIXES, ZBROWSER_LOW_RAM_FLAGS,
    ZBROWSER_MAX_TABS, ZBROWSER_MAX_VIEWPORT, ZBROWSER_MIN_VIEWPORT,
    ZBROWSER_STDERR_TAIL_MAX_BYTES, ZBROWSER_TRACKER_URL_PATTERNS, ZenkoError, find_device_preset,
};

pub const ZBROWSER_BRIDGE_JS: &str = include_str!("bridge.js");

/// Returns `true` if a raw CDP method is blocked by Zenko's declarative security denylist.
pub fn is_cdp_method_denied(method: &str) -> bool {
    let lower = method.trim().to_ascii_lowercase();
    ZBROWSER_DENIED_CDP_METHODS.iter().any(|rule| {
        if rule.ends_with('.') {
            lower.starts_with(rule)
        } else {
            lower == *rule
        }
    })
}

fn collect_cdp_frames(
    node: &Value,
    parent_id: Option<&str>,
    active_frame_id: Option<&str>,
    out: &mut Vec<BrowserFrameInfo>,
) {
    if let Some(frame) = node.get("frame") {
        let fid = frame
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if !fid.is_empty() {
            let is_main = parent_id.is_none();
            let active = match active_frame_id {
                Some(sel) => sel == fid,
                None => is_main,
            };
            out.push(BrowserFrameInfo {
                index: out.len(),
                frame_id: fid.clone(),
                parent_id: parent_id.map(String::from),
                name: frame
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                url: frame
                    .get("url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                is_main,
                active,
            });
            if let Some(children) = node.get("childFrames").and_then(Value::as_array) {
                for child in children {
                    collect_cdp_frames(child, Some(&fid), active_frame_id, out);
                }
            }
        }
    }
}

fn sanitize_download_filename(raw: &str, guid: &str) -> String {
    let base = std::path::Path::new(raw)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .trim();
    let clean: String = base
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | '\0' | '\r' | '\n'))
        .take(120)
        .collect();
    match clean.is_empty() || clean == "." || clean == ".." {
        true => format!("download_{guid}"),
        false => clean,
    }
}

#[derive(Default)]
struct CdpEventState {
    pending_dialog: Option<BrowserDialogInfo>,
    downloads: Vec<BrowserDownloadInfo>,
    downloads_dir: PathBuf,
    routes: Vec<BrowserRouteRule>,
}

struct CdpRpc {
    next_id: Arc<AtomicU64>,
    tx: mpsc::UnboundedSender<String>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>,
    events: Arc<Mutex<CdpEventState>>,
    _reader_handle: tokio::task::JoinHandle<()>,
}

impl CdpRpc {
    async fn connect(ws_url: &str, downloads_dir: PathBuf) -> Result<Self> {
        let (ws_stream, _) = tokio_tungstenite::connect_async(ws_url)
            .await
            .map_err(|e| ZenkoError::Tool(format!("CDP WebSocket connect failed ({ws_url}): {e}")))?;
        let (mut write, mut read) = ws_stream.split();
        let (tx, mut rx) = mpsc::unbounded_channel::<String>();
        let next_id = Arc::new(AtomicU64::new(1));
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let events = Arc::new(Mutex::new(CdpEventState {
            pending_dialog: None,
            downloads: Vec::new(),
            downloads_dir,
            routes: Vec::new(),
        }));
        let pending_reader = pending.clone();
        let events_reader = events.clone();
        let tx_reader = tx.clone();
        let id_reader = next_id.clone();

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
                    } else if let Some(method) = val.get("method").and_then(Value::as_str) {
                        let params = val.get("params").cloned().unwrap_or(Value::Null);
                        let sid = val.get("sessionId").and_then(Value::as_str);
                        handle_cdp_push_event(
                            &events_reader,
                            &tx_reader,
                            &id_reader,
                            sid,
                            method,
                            &params,
                        )
                        .await;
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
            next_id,
            tx,
            pending,
            events,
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
        let dur = Duration::from_secs(
            timeout_secs.clamp(2, zenko_core::ZBROWSER_MAX_ACTION_TIMEOUT_SECS),
        );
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

async fn handle_cdp_push_event(
    events: &Arc<Mutex<CdpEventState>>,
    tx: &mpsc::UnboundedSender<String>,
    next_id: &Arc<AtomicU64>,
    session_id: Option<&str>,
    method: &str,
    params: &Value,
) {
    match method {
        "Fetch.requestPaused" => {
            let Some(request_id) = params.get("requestId").and_then(Value::as_str) else {
                return;
            };
            let req_url = params
                .get("request")
                .and_then(|r| r.get("url"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let matched = {
                let st = events.lock().await;
                st.routes
                    .iter()
                    .find(|rule| wildcard_match_ci(&rule.pattern, req_url))
                    .cloned()
            };
            let reply_id = next_id.fetch_add(1, Ordering::Relaxed);
            let (reply_method, reply_params) = match matched {
                Some(rule) if rule.action == "block" => (
                    "Fetch.failRequest",
                    json!({"requestId": request_id, "errorReason": "BlockedByClient"}),
                ),
                Some(rule) if rule.action == "mock" => {
                    let status = match rule.status {
                        0 => 200,
                        s => s,
                    };
                    let ct = match rule.content_type.trim().is_empty() {
                        true => "application/json",
                        false => rule.content_type.as_str(),
                    };
                    let encoded =
                        base64::engine::general_purpose::STANDARD.encode(rule.body.as_bytes());
                    (
                        "Fetch.fulfillRequest",
                        json!({
                            "requestId": request_id,
                            "responseCode": status,
                            "responseHeaders": [
                                {"name": "Content-Type", "value": ct},
                                {"name": "Access-Control-Allow-Origin", "value": "*"}
                            ],
                            "body": encoded
                        }),
                    )
                }
                _ => ("Fetch.continueRequest", json!({"requestId": request_id})),
            };
            let mut msg = json!({
                "id": reply_id,
                "method": reply_method,
                "params": reply_params,
            });
            if let Some(sid) = session_id {
                msg["sessionId"] = json!(sid);
            }
            if let Ok(encoded) = serde_json::to_string(&msg) {
                let _ = tx.send(encoded);
            }
        }
        "Page.javascriptDialogOpening" => {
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
                url: params
                    .get("url")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
                default_prompt: params
                    .get("defaultPrompt")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            };
            events.lock().await.pending_dialog = Some(info);
        }
        "Page.javascriptDialogClosed" => {
            events.lock().await.pending_dialog = None;
        }
        "Browser.downloadWillBegin" => {
            let guid = params
                .get("guid")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if guid.is_empty() {
                return;
            }
            let url = params
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let suggested = params
                .get("suggestedFilename")
                .and_then(Value::as_str)
                .unwrap_or("");
            let filename = sanitize_download_filename(suggested, &guid);
            let mut st = events.lock().await;
            if let Some(existing) = st.downloads.iter_mut().find(|d| d.guid == guid) {
                existing.url = url;
                existing.filename = filename;
            } else {
                st.downloads.push(BrowserDownloadInfo {
                    guid,
                    url,
                    filename,
                    state: "inProgress".into(),
                    received_bytes: 0,
                    total_bytes: 0,
                    hub_path: None,
                    saved_path: None,
                });
                if st.downloads.len() > 40 {
                    st.downloads.remove(0);
                }
            }
        }
        "Browser.downloadProgress" => {
            let guid = params
                .get("guid")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if guid.is_empty() {
                return;
            }
            let state = params
                .get("state")
                .and_then(Value::as_str)
                .unwrap_or("inProgress")
                .to_string();
            let received = params
                .get("receivedBytes")
                .and_then(Value::as_f64)
                .map(|n| n.max(0.0) as u64)
                .unwrap_or(0);
            let total = params
                .get("totalBytes")
                .and_then(Value::as_f64)
                .map(|n| n.max(0.0) as u64)
                .unwrap_or(0);
            let cdp_file_path = params
                .get("filePath")
                .and_then(Value::as_str)
                .map(PathBuf::from);
            let mut st = events.lock().await;
            let downloads_dir = st.downloads_dir.clone();
            if let Some(entry) = st.downloads.iter_mut().find(|d| d.guid == guid) {
                entry.state = state.clone();
                entry.received_bytes = received;
                entry.total_bytes = total;
                if state == "completed" {
                    let src_path = cdp_file_path
                        .filter(|p| p.is_file())
                        .unwrap_or_else(|| downloads_dir.join(&guid));
                    let desired = downloads_dir.join(&entry.filename);
                    let final_path = if src_path.is_file() && src_path != desired {
                        match std::fs::rename(&src_path, &desired) {
                            Ok(()) => desired,
                            Err(_) => src_path,
                        }
                    } else if desired.is_file() {
                        desired
                    } else {
                        src_path
                    };
                    if let Some(fname) = final_path.file_name().and_then(|n| n.to_str()) {
                        entry.filename = fname.to_string();
                        entry.hub_path =
                            Some(format!("hub:{HUB_SUBDIR_ARTIFACTS_DOWNLOADS}/{fname}"));
                    }
                    entry.saved_path = Some(final_path.display().to_string());
                }
            }
        }
        _ => {}
    }
}

pub struct CdpBackend {
    mode: BrowserDisplayMode,
    flavor: CdpEngineFlavor,
    binary_path: Option<String>,
    cdp_http_base: String,
    child: Option<Child>,
    rpc: CdpRpc,
    active_target_id: String,
    active_session_id: String,
    active_frame_id: Option<String>,
    active_frame_context_id: Option<i64>,
    viewport_width: u32,
    viewport_height: u32,
    block_images: bool,
    block_trackers: bool,
    isolated_contexts: HashMap<String, String>,
    overlay_payload: Option<Value>,
    overlay_script_id: Option<String>,
}

impl CdpBackend {
    pub async fn launch(spec: LaunchSpec) -> Result<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| ZenkoError::Tool(format!("CDP HTTP client failed: {e}")))?;

        let proxy_clean = spec
            .proxy_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        let (cdp_http_base, child, binary_path, browser_ws_url) = match spec.flavor {
            CdpEngineFlavor::Moli => {
                if spec.mode == BrowserDisplayMode::Gui {
                    return Err(ZenkoError::Tool(
                        "`moli` is a structure-first headless engine; switch to `cdp` or `webkit` for GUI mode.".into(),
                    ));
                }
                let moli_bin = spec
                    .binary_path
                    .as_ref()
                    .filter(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.to_ascii_lowercase().contains("moli"))
                            && p.is_file()
                    })
                    .cloned()
                    .or_else(discover_moli_binary)
                    .ok_or_else(|| {
                        ZenkoError::Config(
                            "No `moli` binary found on PATH, ~/.local/bin, or ~/.cargo/bin. Install Moli or switch `[browser].backend` to `auto` / `cdp` / `webkit`.".into(),
                        )
                    })?;
                let port = pick_free_local_port()?;
                let mut child = spawn_moli_process(&moli_bin, port, proxy_clean)?;
                let stderr_tail = spawn_bounded_stderr_drain(child.stderr.take());
                let base = format!("http://127.0.0.1:{port}");
                let ws =
                    wait_for_fast_cdp_ws(&http, &base, port, "Moli", &mut child, &stderr_tail)
                        .await?;
                (
                    base,
                    Some(child),
                    Some(moli_bin.to_string_lossy().into_owned()),
                    ws,
                )
            }
            CdpEngineFlavor::Obscura => {
                if spec.mode == BrowserDisplayMode::Gui {
                    return Err(ZenkoError::Tool(
                        "`obscura` is a lightweight headless engine; switch to `cdp` or `webkit` for GUI mode.".into(),
                    ));
                }
                let obs_bin = spec
                    .binary_path
                    .as_ref()
                    .filter(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.to_ascii_lowercase().contains("obscura"))
                            && p.is_file()
                    })
                    .cloned()
                    .or_else(discover_obscura_binary)
                    .ok_or_else(|| {
                        ZenkoError::Config(
                            "No `obscura` binary found on PATH, ~/.local/bin, or ~/.cargo/bin. Install Obscura or switch `[browser].backend` to `auto` / `cdp` / `webkit`.".into(),
                        )
                    })?;
                let port = pick_free_local_port()?;
                let mut child = spawn_obscura_process(
                    &obs_bin,
                    port,
                    proxy_clean,
                    &spec.profile_dir,
                    spec.allow_private_network,
                    spec.stealth_fidelity,
                )?;
                let stderr_tail = spawn_bounded_stderr_drain(child.stderr.take());
                let base = format!("http://127.0.0.1:{port}");
                let ws =
                    wait_for_fast_cdp_ws(&http, &base, port, "Obscura", &mut child, &stderr_tail)
                        .await?;
                (
                    base,
                    Some(child),
                    Some(obs_bin.to_string_lossy().into_owned()),
                    ws,
                )
            }
            CdpEngineFlavor::Lightpanda => {
                if spec.mode == BrowserDisplayMode::Gui {
                    return Err(ZenkoError::Tool(
                        "`lightpanda` is a zero-paint headless engine; switch to `cdp` or `webkit` for GUI mode.".into(),
                    ));
                }
                let lp_bin = spec
                    .binary_path
                    .as_ref()
                    .filter(|p| {
                        p.file_name()
                            .and_then(|n| n.to_str())
                            .is_some_and(|n| n.to_ascii_lowercase().contains("lightpanda"))
                            && p.is_file()
                    })
                    .cloned()
                    .or_else(discover_lightpanda_binary)
                    .ok_or_else(|| {
                        ZenkoError::Config(
                            "No `lightpanda` binary found on PATH or ~/.local/bin. Install Lightpanda or switch `[browser].backend` to `auto` / `cdp` / `webkit`.".into(),
                        )
                    })?;
                let port = pick_free_local_port()?;
                let mut child = spawn_lightpanda_process(&lp_bin, port, proxy_clean)?;
                let stderr_tail = spawn_bounded_stderr_drain(child.stderr.take());
                let base = format!("http://127.0.0.1:{port}");
                let ws = wait_for_fast_cdp_ws(
                    &http,
                    &base,
                    port,
                    "Lightpanda",
                    &mut child,
                    &stderr_tail,
                )
                .await?;
                (
                    base,
                    Some(child),
                    Some(lp_bin.to_string_lossy().into_owned()),
                    ws,
                )
            }
            CdpEngineFlavor::Chromium => {
                let (base, mut child, bin, stderr_tail) = match spec.mode {
                    BrowserDisplayMode::Attach => {
                        let raw = spec
                            .cdp_url
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                            .or_else(discover_running_cdp_endpoint)
                            .ok_or_else(|| {
                                ZenkoError::Config(
                                    "attach mode requires `cdp_url` (e.g. `http://127.0.0.1:9222`) or a running Chrome/Brave instance with remote debugging enabled (`DevToolsActivePort`)."
                                        .into(),
                                )
                            })?;
                        (
                            raw.trim_end_matches('/').to_string(),
                            None,
                            None,
                            Arc::new(std::sync::Mutex::new(String::new())),
                        )
                    }
                    BrowserDisplayMode::Headless | BrowserDisplayMode::Gui => {
                        let override_str = spec
                            .binary_path
                            .as_ref()
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let discovered = discover_chromium_binary(&override_str, spec.mode)
                            .ok_or_else(|| {
                                ZenkoError::Config(
                                    "No Chromium/Chrome/Brave/Edge binary found for `zbrowser`. Install chromium or set `[browser].binary_path` in zenko.toml."
                                        .into(),
                                )
                            })?;
                        let port = pick_free_local_port()?;
                        std::fs::create_dir_all(&spec.profile_dir)?;
                        let mut child = spawn_chromium_process(
                            &discovered.path,
                            discovered.is_headless_shell,
                            spec.mode,
                            port,
                            &spec.profile_dir,
                            spec.viewport_width,
                            spec.viewport_height,
                            proxy_clean,
                            spec.mute_audio,
                        )?;
                        let stderr_tail = spawn_bounded_stderr_drain(child.stderr.take());
                        (
                            format!("http://127.0.0.1:{port}"),
                            Some(child),
                            Some(discovered.path.to_string_lossy().into_owned()),
                            stderr_tail,
                        )
                    }
                };
                let ws = wait_for_cdp_ws(&http, &base, child.as_mut(), &stderr_tail).await?;
                (base, child, bin, ws)
            }
        };

        let _ = std::fs::create_dir_all(&spec.downloads_dir);
        let rpc = CdpRpc::connect(&browser_ws_url, spec.downloads_dir.clone()).await?;

        // Jail browser file downloads into `hub:artifacts/downloads/` with live progress events.
        if spec.flavor == CdpEngineFlavor::Chromium {
            let _ = rpc
                .call(
                    None,
                    "Browser.setDownloadBehavior",
                    json!({
                        "behavior": "allowAndName",
                        "downloadPath": spec.downloads_dir.display().to_string(),
                        "eventsEnabled": true
                    }),
                    6,
                )
                .await;
        }

        // Ensure at least one page target exists and attach with flattened session routing.
        let mut backend = Self {
            mode: spec.mode,
            flavor: spec.flavor,
            binary_path,
            cdp_http_base,
            child,
            rpc,
            active_target_id: String::new(),
            active_session_id: String::new(),
            active_frame_id: None,
            active_frame_context_id: None,
            viewport_width: spec.viewport_width,
            viewport_height: spec.viewport_height,
            block_images: spec.block_images,
            block_trackers: spec.block_trackers,
            isolated_contexts: HashMap::new(),
            overlay_payload: None,
            overlay_script_id: None,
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
        self.active_frame_id = None;
        self.active_frame_context_id = None;

        // Enable core CDP domains in parallel and register `zbrowser_bridge.js` for every new document!
        let _ = tokio::join!(
            self.call_active("Page.enable", json!({}), 8),
            self.call_active("Runtime.enable", json!({}), 8),
            self.call_active("Network.enable", json!({}), 8),
        );
        let mut blocked_urls: Vec<&str> = Vec::new();
        if self.block_images && self.mode == BrowserDisplayMode::Headless {
            blocked_urls.extend_from_slice(ZBROWSER_BLOCKED_ASSET_PATTERNS);
        }
        if self.block_trackers
            && self.mode == BrowserDisplayMode::Headless
            && self.flavor == CdpEngineFlavor::Chromium
        {
            blocked_urls.extend_from_slice(ZBROWSER_TRACKER_URL_PATTERNS);
        }
        if !blocked_urls.is_empty() {
            let _ = self
                .call_active("Network.setBlockedURLs", json!({"urls": blocked_urls}), 6)
                .await;
        }
        if !self.rpc.events.lock().await.routes.is_empty() {
            let _ = self
                .call_active(
                    "Fetch.enable",
                    json!({"patterns": [{"urlPattern": "*", "requestStage": "Request"}]}),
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
        self.overlay_script_id = None;
        if let Some(payload) = self.overlay_payload.clone() {
            let _ = self.install_overlay_document_script(&payload).await;
        }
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

    async fn install_overlay_document_script(&mut self, overlay: &Value) -> Result<()> {
        if let Some(prev_id) = self.overlay_script_id.take() {
            let _ = self
                .call_active(
                    "Page.removeScriptToEvaluateOnNewDocument",
                    json!({"identifier": prev_id}),
                    5,
                )
                .await;
        }
        let cfg_json = serde_json::to_string(overlay)?;
        let src = format!(
            "(() => {{ try {{ const cfg = {cfg_json}; window.__zbrowser_pending_overlay = cfg; const apply = () => {{ try {{ if (window.__zbrowser && window.__zbrowser.configureOverlay) window.__zbrowser.configureOverlay(cfg); }} catch (_) {{}} }}; if (document.documentElement) apply(); document.addEventListener('DOMContentLoaded', apply, {{ once: true }}); window.addEventListener('load', apply, {{ once: true }}); }} catch (_) {{}} }})();"
        );
        if let Ok(res) = self
            .call_active(
                "Page.addScriptToEvaluateOnNewDocument",
                json!({"source": src}),
                6,
            )
            .await
            && let Some(id) = res.get("identifier").and_then(Value::as_str)
        {
            self.overlay_script_id = Some(id.to_string());
        }
        Ok(())
    }

    async fn ensure_bridge_installed(&self) -> Result<()> {
        let mut params = json!({
            "expression": ZBROWSER_BRIDGE_JS,
            "returnByValue": true
        });
        if let Some(ctx_id) = self.active_frame_context_id
            && let Some(obj) = params.as_object_mut()
        {
            obj.insert("contextId".into(), json!(ctx_id));
        }
        let _ = self.call_active("Runtime.evaluate", params, 8).await?;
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
        let mut interactive_since: Option<Instant> = None;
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
                    tokio::time::sleep(Duration::from_millis(140)).await;
                    return;
                }
                if state == "interactive" {
                    let since = *interactive_since.get_or_insert_with(Instant::now);
                    if since.elapsed() >= Duration::from_millis(2_000) {
                        return;
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(75)).await;
        }
    }

    async fn run_cdp_eval(&self, expr: &str, timeout_secs: u64) -> Result<Value> {
        let mut params = json!({
            "expression": expr,
            "awaitPromise": true,
            "returnByValue": true
        });
        if let Some(ctx_id) = self.active_frame_context_id
            && let Some(obj) = params.as_object_mut()
        {
            obj.insert("contextId".into(), json!(ctx_id));
        }
        let res = self
            .call_active("Runtime.evaluate", params, timeout_secs)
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
}

#[async_trait]
impl BrowserBackend for CdpBackend {
    fn backend_name(&self) -> &'static str {
        match self.flavor {
            CdpEngineFlavor::Moli => ZBROWSER_BACKEND_ID_MOLI,
            CdpEngineFlavor::Obscura => ZBROWSER_BACKEND_ID_OBSCURA,
            CdpEngineFlavor::Lightpanda => ZBROWSER_BACKEND_ID_LIGHTPANDA,
            CdpEngineFlavor::Chromium => ZBROWSER_BACKEND_ID_CDP,
        }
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

    fn process_id(&self) -> Option<u32> {
        self.child.as_ref().and_then(Child::id)
    }

    fn supports_visual_capture(&self) -> bool {
        self.flavor == CdpEngineFlavor::Chromium
    }

    fn prefers_compositor_click(&self) -> bool {
        self.flavor == CdpEngineFlavor::Chromium
    }

    async fn resolve_backend_node_center(&mut self, backend_node_id: i64) -> Result<(f64, f64)> {
        let _ = self.call_active("DOM.enable", json!({}), 6).await;
        let _ = self
            .call_active(
                "DOM.scrollIntoViewIfNeeded",
                json!({"backendNodeId": backend_node_id}),
                6,
            )
            .await;
        let model = self
            .call_active(
                "DOM.getBoxModel",
                json!({"backendNodeId": backend_node_id}),
                6,
            )
            .await?;
        let quad = model
            .get("model")
            .and_then(|m| m.get("content").or_else(|| m.get("border")))
            .and_then(Value::as_array)
            .filter(|q| q.len() >= 8)
            .ok_or_else(|| {
                ZenkoError::Tool("AXTree element has no visible box model in viewport".into())
            })?;
        let mut xs = [0.0f64; 4];
        let mut ys = [0.0f64; 4];
        for i in 0..4 {
            xs[i] = quad[i * 2].as_f64().unwrap_or(0.0);
            ys[i] = quad[i * 2 + 1].as_f64().unwrap_or(0.0);
        }
        let cx = xs.iter().sum::<f64>() / 4.0;
        let cy = ys.iter().sum::<f64>() / 4.0;
        Ok((cx, cy))
    }

    async fn list_tabs(&mut self) -> Result<Vec<BrowserTabInfo>> {
        let res = self.rpc.call(None, "Target.getTargets", json!({}), 8).await?;
        let mut tabs: Vec<BrowserTabInfo> = res
            .get("targetInfos")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter(|t| t.get("type").and_then(Value::as_str) == Some("page"))
                    .filter(|t| {
                        let url = t.get("url").and_then(Value::as_str).unwrap_or("");
                        !ZBROWSER_IGNORED_URL_PREFIXES
                            .iter()
                            .any(|prefix| url.starts_with(prefix))
                    })
                    .enumerate()
                    .map(|(idx, t)| {
                        let id = t
                            .get("targetId")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let isolated = t
                            .get("browserContextId")
                            .and_then(Value::as_str)
                            .is_some_and(|cid| self.isolated_contexts.values().any(|v| v == cid));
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
                            isolated,
                            ..BrowserTabInfo::default()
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
            ..BrowserTabInfo::default()
        })
    }

    async fn open_isolated_tab(&mut self, url: &str, space: &str) -> Result<BrowserTabInfo> {
        let existing = self.list_tabs().await?;
        if existing.len() >= ZBROWSER_MAX_TABS {
            return Err(ZenkoError::Tool(format!(
                "maximum tab limit ({ZBROWSER_MAX_TABS}) reached; close a tab first"
            )));
        }
        let ctx_id = match self.isolated_contexts.get(space) {
            Some(cid) => cid.clone(),
            None => {
                let created_ctx = self
                    .rpc
                    .call(
                        None,
                        "Target.createBrowserContext",
                        json!({"disposeOnDetach": true}),
                        8,
                    )
                    .await?;
                let cid = created_ctx
                    .get("browserContextId")
                    .and_then(Value::as_str)
                    .ok_or_else(|| {
                        ZenkoError::Tool(
                            "Target.createBrowserContext returned no browserContextId".into(),
                        )
                    })?
                    .to_string();
                self.isolated_contexts.insert(space.to_string(), cid.clone());
                cid
            }
        };
        let created = self
            .rpc
            .call(
                None,
                "Target.createTarget",
                json!({"url": url, "browserContextId": ctx_id}),
                15,
            )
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
            isolated: true,
            ..BrowserTabInfo::default()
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
        self.active_frame_id = None;
        self.active_frame_context_id = None;
        let nav = self
            .call_active("Page.navigate", json!({"url": url}), timeout_secs)
            .await?;
        if let Some(err_text) = nav.get("errorText").and_then(Value::as_str)
            && !err_text.is_empty()
        {
            return Err(ZenkoError::Tool(format!("navigation failed: {err_text}")));
        }
        self.wait_document_ready(timeout_secs).await;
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
        // Zero-reparse lazy 1-RTT eval: trust `Page.addScriptToEvaluateOnNewDocument` preload
        // and only transmit/parse the 150 KB `bridge.js` payload if the target context lacks it.
        let guarded = format!(
            "(async () => {{ if (!(window.__zbrowser && window.__zbrowser.__v === {ZBROWSER_BRIDGE_VERSION})) return \"{ZBROWSER_BRIDGE_MISSING_SENTINEL}\"; return await (\n{expr}\n); }})()"
        );
        let first = self.run_cdp_eval(&guarded, timeout_secs).await?;
        if first.as_str() == Some(ZBROWSER_BRIDGE_MISSING_SENTINEL) {
            let _ = self.ensure_bridge_installed().await;
            return self.run_cdp_eval(expr, timeout_secs).await;
        }
        Ok(first)
    }

    async fn wait_settle_and_url(&mut self, timeout_secs: u64) -> Result<(String, String)> {
        self.wait_document_ready(timeout_secs).await;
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

    async fn dispatch_mouse_move(&mut self, x: f64, y: f64) -> Result<()> {
        self.call_active(
            "Input.dispatchMouseEvent",
            json!({"type": "mouseMoved", "x": x, "y": y, "buttons": 0}),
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
        let (cdp_btn, btn_mask) = map_mouse_button(button);
        let count = click_count.clamp(1, 3);
        self.call_active(
            "Input.dispatchMouseEvent",
            json!({"type": "mouseMoved", "x": x, "y": y, "buttons": 0}),
            8,
        )
        .await?;
        for n in 1..=count {
            self.call_active(
                "Input.dispatchMouseEvent",
                json!({
                    "type": "mousePressed",
                    "x": x,
                    "y": y,
                    "button": cdp_btn,
                    "buttons": btn_mask,
                    "clickCount": n
                }),
                8,
            )
            .await?;
            self.call_active(
                "Input.dispatchMouseEvent",
                json!({
                    "type": "mouseReleased",
                    "x": x,
                    "y": y,
                    "button": cdp_btn,
                    "buttons": 0,
                    "clickCount": n
                }),
                8,
            )
            .await?;
        }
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
        let n = steps.clamp(2, 30);
        self.call_active(
            "Input.dispatchMouseEvent",
            json!({"type": "mouseMoved", "x": x1, "y": y1, "buttons": 0}),
            8,
        )
        .await?;
        self.call_active(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mousePressed",
                "x": x1,
                "y": y1,
                "button": "left",
                "buttons": 1,
                "clickCount": 1
            }),
            8,
        )
        .await?;
        for i in 1..=n {
            let t = f64::from(i) / f64::from(n);
            let xi = x1 + (x2 - x1) * t;
            let yi = y1 + (y2 - y1) * t;
            self.call_active(
                "Input.dispatchMouseEvent",
                json!({
                    "type": "mouseMoved",
                    "x": xi,
                    "y": yi,
                    "button": "left",
                    "buttons": 1
                }),
                8,
            )
            .await?;
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
        self.call_active(
            "Input.dispatchMouseEvent",
            json!({
                "type": "mouseReleased",
                "x": x2,
                "y": y2,
                "button": "left",
                "buttons": 0,
                "clickCount": 1
            }),
            8,
        )
        .await?;
        Ok(())
    }

    async fn capture_png(&mut self, full_page: bool) -> Result<Vec<u8>> {
        if !self.supports_visual_capture() {
            return Err(ZenkoError::Tool(format!(
                "`{}` is a zero-paint engine and cannot capture PNG screenshots.",
                self.backend_name()
            )));
        }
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

    async fn print_pdf(&mut self) -> Result<Vec<u8>> {
        if !self.supports_visual_capture() {
            return Err(ZenkoError::Tool(format!(
                "`{}` is a zero-paint engine and cannot export PDF documents.",
                self.backend_name()
            )));
        }
        let res = self
            .call_active(
                "Page.printToPDF",
                json!({
                    "printBackground": true,
                    "preferCSSPageSize": true
                }),
                25,
            )
            .await?;
        let b64 = res
            .get("data")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("CDP Page.printToPDF returned no data".into()))?;
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| ZenkoError::Tool(format!("invalid PDF base64: {e}")))
    }

    async fn pending_dialog(&self) -> Option<BrowserDialogInfo> {
        self.rpc.events.lock().await.pending_dialog.clone()
    }

    async fn handle_dialog(&mut self, accept: bool, prompt_text: Option<&str>) -> Result<()> {
        let mut params = json!({"accept": accept});
        if let Some(txt) = prompt_text {
            params["promptText"] = json!(txt);
        }
        self.call_active("Page.handleJavaScriptDialog", params, 10)
            .await?;
        self.rpc.events.lock().await.pending_dialog = None;
        Ok(())
    }

    async fn list_downloads(&self) -> Vec<BrowserDownloadInfo> {
        self.rpc.events.lock().await.downloads.clone()
    }

    async fn raw_cdp(&mut self, method: &str, params: Value) -> Result<Value> {
        let trimmed = method.trim();
        if trimmed.is_empty() || !trimmed.contains('.') {
            return Err(ZenkoError::Tool(
                "`cdp` requires a `Domain.method` name (e.g. `Emulation.setTimezoneOverride`)."
                    .into(),
            ));
        }
        if is_cdp_method_denied(trimmed) {
            return Err(ZenkoError::Tool(format!(
                "CDP method `{trimmed}` is blocked by Zenko's security policy; use the jailed `zbrowser` `upload_file` / `downloads` actions instead."
            )));
        }
        let is_browser_scope = trimmed.starts_with("Browser.") || trimmed.starts_with("Target.");
        match is_browser_scope {
            true => self.rpc.call(None, trimmed, params, 20).await,
            false => self.call_active(trimmed, params, 20).await,
        }
    }

    async fn accessibility_tree(&mut self) -> Result<Option<Vec<Value>>> {
        let _ = self.call_active("Accessibility.enable", json!({}), 6).await;
        let res = self
            .call_active("Accessibility.getFullAXTree", json!({}), 12)
            .await?;
        Ok(res.get("nodes").and_then(Value::as_array).cloned())
    }

    async fn set_cookies(&mut self, cookies: &[Value]) -> Result<usize> {
        let cleaned: Vec<Value> = cookies
            .iter()
            .filter_map(|c| {
                let name = c.get("name").and_then(Value::as_str)?.trim();
                if name.is_empty() {
                    return None;
                }
                let value = c.get("value").and_then(Value::as_str).unwrap_or("");
                let mut item = json!({"name": name, "value": value});
                if let Some(d) = c.get("domain").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    item["domain"] = json!(d);
                }
                if let Some(p) = c.get("path").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    item["path"] = json!(p);
                }
                if let Some(u) = c.get("url").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    item["url"] = json!(u);
                }
                if let Some(sec) = c.get("secure").and_then(Value::as_bool) {
                    item["secure"] = json!(sec);
                }
                if let Some(ho) = c.get("httpOnly").and_then(Value::as_bool) {
                    item["httpOnly"] = json!(ho);
                }
                Some(item)
            })
            .collect();
        if cleaned.is_empty() {
            return Ok(0);
        }
        let count = cleaned.len();
        self.call_active("Network.setCookies", json!({"cookies": cleaned}), 8)
            .await?;
        Ok(count)
    }

    async fn add_route(&mut self, rule: BrowserRouteRule) -> Result<()> {
        {
            let mut st = self.rpc.events.lock().await;
            st.routes.retain(|r| r.pattern != rule.pattern);
            st.routes.push(rule);
        }
        self.call_active(
            "Fetch.enable",
            json!({"patterns": [{"urlPattern": "*", "requestStage": "Request"}]}),
            8,
        )
        .await?;
        Ok(())
    }

    async fn list_routes(&self) -> Vec<BrowserRouteRule> {
        self.rpc.events.lock().await.routes.clone()
    }

    async fn clear_routes(&mut self) -> Result<usize> {
        let count = {
            let mut st = self.rpc.events.lock().await;
            let n = st.routes.len();
            st.routes.clear();
            n
        };
        let _ = self.call_active("Fetch.disable", json!({}), 6).await;
        Ok(count)
    }

    async fn list_cookies(&mut self) -> Result<Vec<Value>> {
        match self.call_active("Network.getCookies", json!({}), 8).await {
            Ok(val) => Ok(val
                .get("cookies")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()),
            Err(_) => {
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
        }
    }

    async fn clear_cookies(&mut self) -> Result<()> {
        if self
            .call_active("Network.clearBrowserCookies", json!({}), 8)
            .await
            .is_err()
        {
            let js = r#"(() => {
                for (const part of (document.cookie || '').split(';')) {
                    const eq = part.indexOf('=');
                    const name = (eq >= 0 ? part.slice(0, eq) : part).trim();
                    if (name) document.cookie = name + '=;expires=Thu, 01 Jan 1970 00:00:00 GMT;path=/';
                }
                return true;
            })()"#;
            let _ = self.eval_bridge(js, 8).await?;
        }
        Ok(())
    }

    async fn upload_files(&mut self, selector: &str, paths: &[String]) -> Result<()> {
        let _ = self.call_active("DOM.enable", json!({}), 8).await;
        let doc = self
            .call_active("DOM.getDocument", json!({"depth": 1, "pierce": true}), 8)
            .await?;
        let root_id = doc
            .get("root")
            .and_then(|r| r.get("nodeId"))
            .and_then(Value::as_i64)
            .ok_or_else(|| ZenkoError::Tool("DOM.getDocument returned no root nodeId".into()))?;
        let found = self
            .call_active(
                "DOM.querySelector",
                json!({"nodeId": root_id, "selector": selector}),
                8,
            )
            .await?;
        let node_id = found
            .get("nodeId")
            .and_then(Value::as_i64)
            .filter(|&id| id > 0)
            .ok_or_else(|| {
                ZenkoError::Tool(format!(
                    "file input element `{selector}` not found in active document"
                ))
            })?;
        self.call_active(
            "DOM.setFileInputFiles",
            json!({"nodeId": node_id, "files": paths}),
            10,
        )
        .await?;
        Ok(())
    }

    async fn emulate(&mut self, spec: &BrowserEmulateSpec) -> Result<Value> {
        let mut applied: Vec<String> = Vec::new();
        let is_reset = spec.reset
            || spec
                .device
                .as_deref()
                .is_some_and(|d| d.trim().eq_ignore_ascii_case("reset"));
        if is_reset {
            let _ = self
                .call_active("Emulation.clearDeviceMetricsOverride", json!({}), 6)
                .await;
            let _ = self
                .call_active("Emulation.clearGeolocationOverride", json!({}), 6)
                .await;
            let _ = self
                .call_active("Emulation.setEmulatedMedia", json!({"features": []}), 6)
                .await;
            let _ = self
                .call_active("Emulation.setTimezoneOverride", json!({"timezoneId": ""}), 6)
                .await;
            let _ = self
                .set_viewport(self.viewport_width, self.viewport_height)
                .await;
            return Ok(json!({
                "ok": true,
                "reset": true,
                "viewport": [self.viewport_width, self.viewport_height],
            }));
        }

        let preset = spec.device.as_deref().and_then(find_device_preset);
        let width = spec
            .viewport_width
            .or_else(|| preset.map(|p| p.width))
            .map(|w| w.clamp(ZBROWSER_MIN_VIEWPORT, ZBROWSER_MAX_VIEWPORT));
        let height = spec
            .viewport_height
            .or_else(|| preset.map(|p| p.height))
            .map(|h| h.clamp(ZBROWSER_MIN_VIEWPORT, ZBROWSER_MAX_VIEWPORT));
        let dpr = spec
            .device_scale_factor
            .or_else(|| preset.map(|p| p.device_scale_factor))
            .unwrap_or(1.0)
            .clamp(1.0, 4.0);
        let mobile = spec
            .mobile
            .or_else(|| preset.map(|p| p.mobile))
            .unwrap_or(false);

        if let (Some(w), Some(h)) = (width, height) {
            self.viewport_width = w;
            self.viewport_height = h;
            self.call_active(
                "Emulation.setDeviceMetricsOverride",
                json!({
                    "width": w,
                    "height": h,
                    "screenWidth": w,
                    "screenHeight": h,
                    "deviceScaleFactor": dpr,
                    "mobile": mobile,
                }),
                8,
            )
            .await?;
            applied.push(format!("viewport={w}x{h}@{dpr}x(mobile={mobile})"));
        }

        if let Some(ref tz) = spec.timezone
            && !tz.trim().is_empty()
        {
            self.call_active(
                "Emulation.setTimezoneOverride",
                json!({"timezoneId": tz.trim()}),
                6,
            )
            .await?;
            applied.push(format!("timezone={}", tz.trim()));
        }

        if let Some(ref loc) = spec.locale
            && !loc.trim().is_empty()
        {
            let _ = self
                .call_active(
                    "Emulation.setLocaleOverride",
                    json!({"locale": loc.trim()}),
                    6,
                )
                .await;
            applied.push(format!("locale={}", loc.trim()));
        }

        if let (Some(lat), Some(lon)) = (spec.latitude, spec.longitude) {
            let acc = spec.accuracy.unwrap_or(50.0).clamp(1.0, 10_000.0);
            self.call_active(
                "Emulation.setGeolocationOverride",
                json!({"latitude": lat, "longitude": lon, "accuracy": acc}),
                6,
            )
            .await?;
            applied.push(format!("geolocation=({lat:.4},{lon:.4})"));
        }

        let mut features: Vec<Value> = Vec::new();
        if let Some(ref scheme) = spec.color_scheme {
            let s = scheme.trim().to_ascii_lowercase();
            if matches!(s.as_str(), "light" | "dark" | "no-preference") {
                features.push(json!({"name": "prefers-color-scheme", "value": s}));
                applied.push(format!("color_scheme={s}"));
            }
        }
        if let Some(rm) = spec.reduced_motion {
            let val = match rm {
                true => "reduce",
                false => "no-preference",
            };
            features.push(json!({"name": "prefers-reduced-motion", "value": val}));
            applied.push(format!("reduced_motion={val}"));
        }
        if !features.is_empty() {
            self.call_active(
                "Emulation.setEmulatedMedia",
                json!({"features": features}),
                6,
            )
            .await?;
        }

        Ok(json!({
            "ok": true,
            "device": preset.map(|p| p.id).or(spec.device.as_deref()),
            "applied": applied,
            "viewport": [self.viewport_width, self.viewport_height],
        }))
    }

    async fn list_frames(&mut self) -> Result<Vec<BrowserFrameInfo>> {
        let tree = self.call_active("Page.getFrameTree", json!({}), 8).await?;
        let mut out = Vec::new();
        if let Some(root) = tree.get("frameTree") {
            collect_cdp_frames(root, None, self.active_frame_id.as_deref(), &mut out);
        }
        if !out.is_empty() && !out.iter().any(|f| f.active) {
            out[0].active = true;
        }
        Ok(out)
    }

    async fn select_frame(&mut self, target: Option<&str>) -> Result<BrowserFrameInfo> {
        let frames = self.list_frames().await?;
        let needle = target.map(str::trim).unwrap_or("");
        if needle.is_empty() || needle.eq_ignore_ascii_case("main") || needle == "0" {
            self.active_frame_id = None;
            self.active_frame_context_id = None;
            let _ = self.ensure_bridge_installed().await;
            let mut main = frames
                .into_iter()
                .next()
                .ok_or_else(|| ZenkoError::Tool("no main frame in active page".into()))?;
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
                        f.frame_id == needle
                            || f.name.eq_ignore_ascii_case(needle)
                            || f.url.to_ascii_lowercase().contains(&lower)
                    })
                    .cloned()
            }
        }
        .ok_or_else(|| ZenkoError::NotFound(format!("iframe `{needle}` not found in page")))?;

        if matched.is_main {
            self.active_frame_id = None;
            self.active_frame_context_id = None;
            let _ = self.ensure_bridge_installed().await;
            return Ok(BrowserFrameInfo {
                active: true,
                ..matched
            });
        }

        let world = self
            .call_active(
                "Page.createIsolatedWorld",
                json!({
                    "frameId": matched.frame_id,
                    "worldName": "zenko_frame",
                    "grantUniveralAccess": false
                }),
                8,
            )
            .await?;
        let ctx_id = world
            .get("executionContextId")
            .and_then(Value::as_i64)
            .ok_or_else(|| {
                ZenkoError::Tool("Page.createIsolatedWorld returned no executionContextId".into())
            })?;
        self.active_frame_id = Some(matched.frame_id.clone());
        self.active_frame_context_id = Some(ctx_id);
        let _ = self.ensure_bridge_installed().await;
        Ok(BrowserFrameInfo {
            active: true,
            ..matched
        })
    }

    async fn suspend_tab_target(&mut self, target_id: &str) -> Result<bool> {
        if target_id == self.active_target_id || target_id.is_empty() {
            return Ok(false);
        }
        let attached = self
            .rpc
            .call(
                None,
                "Target.attachToTarget",
                json!({"targetId": target_id, "flatten": true}),
                8,
            )
            .await?;
        let Some(sid) = attached.get("sessionId").and_then(Value::as_str) else {
            return Ok(false);
        };
        let _ = self
            .rpc
            .call(Some(sid), "Page.navigate", json!({"url": "about:blank"}), 8)
            .await;
        let _ = self
            .rpc
            .call(None, "Target.detachFromTarget", json!({"sessionId": sid}), 6)
            .await;
        Ok(true)
    }

    async fn shutdown(&mut self) -> Result<()> {
        for (_, cid) in self.isolated_contexts.drain() {
            let _ = self
                .rpc
                .call(
                    None,
                    "Target.disposeBrowserContext",
                    json!({"browserContextId": cid}),
                    3,
                )
                .await;
        }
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

    async fn set_overlay(&mut self, overlay: &Value) -> Result<()> {
        self.overlay_payload = Some(overlay.clone());
        self.install_overlay_document_script(overlay).await
    }
}

fn map_mouse_button(raw: &str) -> (&'static str, u8) {
    match raw.trim().to_ascii_lowercase().as_str() {
        "right" | "secondary" => ("right", 2),
        "middle" | "wheel" => ("middle", 4),
        _ => ("left", 1),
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

#[allow(clippy::too_many_arguments)]
fn spawn_chromium_process(
    binary: &PathBuf,
    is_headless_shell: bool,
    mode: BrowserDisplayMode,
    port: u16,
    profile_dir: &PathBuf,
    width: u32,
    height: u32,
    proxy_url: Option<&str>,
    mute_audio: bool,
) -> Result<Child> {
    let mut cmd = Command::new(binary);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    cmd.arg(format!("--remote-debugging-port={port}"));
    cmd.arg(format!("--user-data-dir={}", profile_dir.display()));
    cmd.arg(format!("--window-size={width},{height}"));
    if let Some(proxy) = proxy_url {
        cmd.arg(format!("--proxy-server={proxy}"));
    }
    for flag in ZBROWSER_LOW_RAM_FLAGS {
        cmd.arg(flag);
    }
    if mute_audio || mode == BrowserDisplayMode::Headless {
        cmd.arg(ZBROWSER_HEADLESS_AUDIO_FLAG);
    }

    match mode {
        BrowserDisplayMode::Headless => {
            if !is_headless_shell {
                cmd.arg("--headless=new");
            }
            for flag in ZBROWSER_CHROMIUM_HEADLESS_HEAP_FLAGS {
                cmd.arg(flag);
            }
            cmd.arg("--disable-gpu");
            cmd.arg("--disable-software-rasterizer");
        }
        BrowserDisplayMode::Gui => {
            // Visible desktop window: keep GPU rasterization, generous V8 heap headroom, and audio enabled.
            for flag in ZBROWSER_CHROMIUM_GUI_HEAP_FLAGS {
                cmd.arg(flag);
            }
            #[cfg(target_os = "linux")]
            for flag in ZBROWSER_CHROMIUM_GUI_GPU_FLAGS {
                cmd.arg(flag);
            }
            match detect_desktop_display() {
                Some(DesktopDisplayTarget::Wayland(sock)) => {
                    cmd.env("WAYLAND_DISPLAY", sock);
                }
                Some(DesktopDisplayTarget::X11(disp)) => {
                    cmd.env("DISPLAY", disp);
                }
                Some(DesktopDisplayTarget::Inherited) | None => {}
            }
            if !mute_audio {
                cmd.arg(ZBROWSER_GUI_AUTOPLAY_FLAG);
            }
        }
        BrowserDisplayMode::Attach => {}
    }
    cmd.arg("about:blank");

    cmd.spawn()
        .map_err(|e| ZenkoError::Tool(format!("failed to launch `{}`: {e}", binary.display())))
}

fn spawn_moli_process(binary: &PathBuf, port: u16, proxy_url: Option<&str>) -> Result<Child> {
    let mut cmd = Command::new(binary);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    cmd.args(["serve", "--port"]).arg(port.to_string());
    if let Some(proxy) = proxy_url {
        cmd.env("http_proxy", proxy)
            .env("https_proxy", proxy)
            .env("all_proxy", proxy);
    }
    cmd.spawn()
        .map_err(|e| ZenkoError::Tool(format!("failed to launch `{}`: {e}", binary.display())))
}

fn spawn_obscura_process(
    binary: &PathBuf,
    port: u16,
    proxy_url: Option<&str>,
    profile_dir: &std::path::Path,
    allow_private_network: bool,
    stealth_fidelity: bool,
) -> Result<Child> {
    let storage_dir = profile_dir.join("obscura_data");
    let _ = std::fs::create_dir_all(&storage_dir);
    let mut cmd = Command::new(binary);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    cmd.args(["serve", "--port"])
        .arg(port.to_string())
        .args(["--workers", "1", "--quiet", "--storage-dir"])
        .arg(&storage_dir);
    if stealth_fidelity {
        cmd.arg("--stealth");
    }
    if allow_private_network {
        cmd.arg("--allow-private-network");
    }
    if let Some(proxy) = proxy_url {
        cmd.arg("--proxy").arg(proxy);
        cmd.env("http_proxy", proxy)
            .env("https_proxy", proxy)
            .env("all_proxy", proxy);
    }
    cmd.spawn()
        .map_err(|e| ZenkoError::Tool(format!("failed to launch `{}`: {e}", binary.display())))
}

fn spawn_lightpanda_process(
    binary: &PathBuf,
    port: u16,
    proxy_url: Option<&str>,
) -> Result<Child> {
    let mut cmd = Command::new(binary);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    cmd.args(["serve", "--host", "127.0.0.1", "--port"])
        .arg(port.to_string());
    if let Some(proxy) = proxy_url {
        cmd.arg("--proxy").arg(proxy);
    }
    cmd.spawn()
        .map_err(|e| ZenkoError::Tool(format!("failed to launch `{}`: {e}", binary.display())))
}

/// Continuously drains child stderr until EOF into a bounded ring buffer so long-lived browser
/// processes never block on a full OS stderr pipe while startup failures keep actionable logs.
fn spawn_bounded_stderr_drain(stderr: Option<ChildStderr>) -> Arc<std::sync::Mutex<String>> {
    let buf = Arc::new(std::sync::Mutex::new(String::new()));
    let Some(err) = stderr else {
        return buf;
    };
    let shared = buf.clone();
    tokio::spawn(async move {
        let mut rdr = BufReader::new(err);
        let mut line = String::new();
        loop {
            line.clear();
            match rdr.read_line(&mut line).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    if let Ok(mut guard) = shared.lock() {
                        guard.push_str(&line);
                        if guard.len() > ZBROWSER_STDERR_TAIL_MAX_BYTES {
                            let excess = guard.len() - ZBROWSER_STDERR_TAIL_MAX_BYTES;
                            let cut = guard.ceil_char_boundary(excess);
                            guard.drain(..cut);
                        }
                    }
                }
            }
        }
    });
    buf
}

fn format_stderr_suffix(stderr_tail: &Arc<std::sync::Mutex<String>>) -> String {
    let text = stderr_tail
        .lock()
        .map(|g| g.trim().to_string())
        .unwrap_or_default();
    match text.is_empty() {
        true => String::new(),
        false => format!(" (stderr: {text})"),
    }
}

async fn wait_for_fast_cdp_ws(
    http: &reqwest::Client,
    base_url: &str,
    port: u16,
    engine_label: &str,
    child: &mut Child,
    stderr_tail: &Arc<std::sync::Mutex<String>>,
) -> Result<String> {
    let version_url = format!("{base_url}/json/version");
    let deadline = Instant::now() + Duration::from_millis(ZBROWSER_CDP_STARTUP_TIMEOUT_MS);
    let mut probe = 0u32;
    while Instant::now() < deadline {
        if let Ok(Some(status)) = child.try_wait() {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let suffix = format_stderr_suffix(stderr_tail);
            return Err(ZenkoError::Tool(format!(
                "{engine_label} exited early ({status}) before CDP on port {port} became ready{suffix}"
            )));
        }
        if let Ok(resp) = http.get(&version_url).send().await
            && resp.status().is_success()
            && let Ok(val) = resp.json::<Value>().await
            && let Some(ws) = val.get("webSocketDebuggerUrl").and_then(Value::as_str)
        {
            return Ok(ws.to_string());
        }
        if tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .is_ok()
        {
            return Ok(format!("ws://127.0.0.1:{port}/"));
        }
        probe = probe.saturating_add(1);
        let delay = match probe <= ZBROWSER_CDP_FAST_POLL_PROBES {
            true => ZBROWSER_CDP_POLL_INTERVAL_MS,
            false => ZBROWSER_CDP_SLOW_POLL_INTERVAL_MS,
        };
        tokio::time::sleep(Duration::from_millis(delay)).await;
    }
    let suffix = format_stderr_suffix(stderr_tail);
    Err(ZenkoError::Tool(format!(
        "{engine_label} CDP server on port {port} did not become ready within {}ms{suffix}",
        ZBROWSER_CDP_STARTUP_TIMEOUT_MS
    )))
}

async fn wait_for_cdp_ws(
    http: &reqwest::Client,
    base_url: &str,
    mut child: Option<&mut Child>,
    stderr_tail: &Arc<std::sync::Mutex<String>>,
) -> Result<String> {
    let version_url = format!("{base_url}/json/version");
    let deadline = Instant::now() + Duration::from_millis(ZBROWSER_CDP_STARTUP_TIMEOUT_MS);
    let mut probe = 0u32;
    while Instant::now() < deadline {
        if let Some(c) = child.as_deref_mut()
            && let Ok(Some(status)) = c.try_wait()
        {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let suffix = format_stderr_suffix(stderr_tail);
            return Err(ZenkoError::Tool(format!(
                "browser exited early ({status}) before CDP endpoint `{version_url}` became ready{suffix}"
            )));
        }
        if let Ok(resp) = http.get(&version_url).send().await
            && resp.status().is_success()
            && let Ok(val) = resp.json::<Value>().await
            && let Some(ws) = val.get("webSocketDebuggerUrl").and_then(Value::as_str)
        {
            return Ok(ws.to_string());
        }
        probe = probe.saturating_add(1);
        let delay = match probe <= ZBROWSER_CDP_FAST_POLL_PROBES {
            true => ZBROWSER_CDP_POLL_INTERVAL_MS,
            false => ZBROWSER_CDP_SLOW_POLL_INTERVAL_MS,
        };
        tokio::time::sleep(Duration::from_millis(delay)).await;
    }
    let suffix = format_stderr_suffix(stderr_tail);
    Err(ZenkoError::Tool(format!(
        "browser CDP endpoint `{version_url}` did not become ready within {}ms{suffix}",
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
