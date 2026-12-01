//! Ultra-light native Linux WebKit2GTK-4.1 `BrowserBackend` speaking framed NDJSON
//! over stdin/stdout to the `zenko-webkit` sidecar (zero open ports, zero Node.js).
//! Provides full Chrome-parity controls: native GDK pointer/click/drag/key synthesis,
//! Accessibility Tree + `[axN]` resolution, JS dialog interception, jailed downloads,
//! in-memory Cairo PDF export, iframe targeting, route mocking, DevTools toggle,
//! and live Zenko theme-matched minimal window chrome.

use crate::backend::{BrowserBackend, LaunchSpec};
use crate::discovery::{discover_webkit_sidecar, discover_xvfb_binary};
use async_trait::async_trait;
use base64::Engine;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{Mutex, oneshot};
use zenko_core::{
    BrowserDialogInfo, BrowserDisplayMode, BrowserDownloadInfo, BrowserEmulateSpec,
    BrowserFrameInfo, BrowserRouteRule, BrowserTabInfo, BrowserThemeColors,
    HUB_SUBDIR_ARTIFACTS_DOWNLOADS, Result, ZBROWSER_BACKEND_ID_WEBKIT, ZBROWSER_MAX_TABS,
    ZBROWSER_WAYLAND_SOCKET_CANDIDATES, ZBROWSER_WEBKIT_GUI_ENV, ZBROWSER_WEBKIT_RAM_DIET_ENV,
    ZBROWSER_WEBKIT_STARTUP_TIMEOUT_MS, ZBROWSER_X11_DISPLAY_CANDIDATES, ZenkoError,
};

struct SidecarRpc {
    stdin: Mutex<ChildStdin>,
    next_id: AtomicU64,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
    _reader_task: tokio::task::JoinHandle<()>,
}

impl SidecarRpc {
    async fn stderr_summary(&self) -> String {
        let guard = self.stderr_tail.lock().await;
        if guard.is_empty() {
            return String::new();
        }
        let joined = guard.iter().cloned().collect::<Vec<_>>().join(" | ");
        format!(" (stderr: {joined})")
    }

    async fn call(&self, method: &str, params: Value, timeout_secs: u64) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        {
            self.pending.lock().await.insert(id, tx);
        }
        let line = serde_json::to_string(&json!({
            "id": id,
            "method": method,
            "params": params,
        }))?;
        {
            let mut stdin = self.stdin.lock().await;
            if let Err(e) = stdin.write_all(format!("{line}\n").as_bytes()).await {
                self.pending.lock().await.remove(&id);
                let tail = self.stderr_summary().await;
                return Err(ZenkoError::Tool(format!(
                    "zenko-webkit write failed: {e}{tail}"
                )));
            }
            let _ = stdin.flush().await;
        }
        match tokio::time::timeout(Duration::from_secs(timeout_secs.max(2)), rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => {
                let tail = self.stderr_summary().await;
                Err(ZenkoError::Tool(format!(
                    "zenko-webkit sidecar closed before replying{tail}"
                )))
            }
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(ZenkoError::Tool(format!(
                    "zenko-webkit RPC `{method}` timed out after {timeout_secs}s"
                )))
            }
        }
    }
}

pub struct WebKitBackend {
    mode: BrowserDisplayMode,
    sidecar_path: PathBuf,
    rpc: SidecarRpc,
    child: Option<Child>,
    xvfb: Option<Child>,
    routes: Vec<BrowserRouteRule>,
    human_takeover: Arc<AtomicBool>,
}

impl WebKitBackend {
    pub async fn launch(spec: LaunchSpec) -> Result<Self> {
        if spec.mode == BrowserDisplayMode::Attach {
            return Err(ZenkoError::Tool(
                "`attach` mode requires the `cdp` backend (external Chrome DevTools URL); WebKit2GTK does not expose a CDP port.".into(),
            ));
        }
        let sidecar_path = discover_webkit_sidecar().ok_or_else(|| {
            ZenkoError::Tool(
                "`zenko-webkit` sidecar binary not found. Build it with `cargo build -p zenko-webkit` (or `just build`), or switch `[browser].backend = \"cdp\"`.".into(),
            )
        })?;

        std::fs::create_dir_all(&spec.profile_dir)?;
        std::fs::create_dir_all(&spec.downloads_dir)?;

        let (xvfb, virtual_display) = match spec.mode {
            BrowserDisplayMode::Headless => {
                let (proc, disp) =
                    spawn_xvfb(spec.viewport_width, spec.viewport_height).await?;
                (Some(proc), Some(disp))
            }
            BrowserDisplayMode::Gui => (None, None),
            BrowserDisplayMode::Attach => unreachable!(),
        };

        let mut cmd = Command::new(&sidecar_path);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        cmd.arg("--mode").arg(match spec.mode {
            BrowserDisplayMode::Gui => "gui",
            BrowserDisplayMode::Headless | BrowserDisplayMode::Attach => "headless",
        });
        cmd.arg("--profile-dir").arg(&spec.profile_dir);
        cmd.arg("--downloads-dir").arg(&spec.downloads_dir);
        cmd.arg("--width").arg(spec.viewport_width.to_string());
        cmd.arg("--height").arg(spec.viewport_height.to_string());
        cmd.arg("--theme-bg").arg(&spec.theme.bg);
        cmd.arg("--theme-surface").arg(&spec.theme.surface);
        cmd.arg("--theme-border").arg(&spec.theme.border);
        cmd.arg("--theme-text").arg(&spec.theme.text);
        cmd.arg("--theme-muted").arg(&spec.theme.muted);
        cmd.arg("--theme-accent").arg(&spec.theme.accent);
        cmd.arg("--theme-mode").arg(&spec.theme.mode);
        cmd.arg("--theme-chrome").arg(&spec.theme.chrome_style);
        cmd.arg("--theme-controls").arg(&spec.theme.window_controls);
        if spec.block_images && spec.mode == BrowserDisplayMode::Headless {
            cmd.arg("--block-images");
        }
        if spec.mute_audio {
            cmd.arg("--mute-audio");
        }
        if spec.no_focus_steal {
            cmd.arg("--no-focus-steal");
        }
        // Clear legacy software-compositing overrides that trigger SIGSEGV (-11) on WebKit2GTK 2.52+.
        cmd.env_remove("WEBKIT_DISABLE_DMABUF_RENDERER");
        cmd.env_remove("WEBKIT_DISABLE_COMPOSITING_MODE");
        cmd.env_remove("GDK_GL");

        let env_table = match spec.mode {
            BrowserDisplayMode::Gui => ZBROWSER_WEBKIT_GUI_ENV,
            BrowserDisplayMode::Headless | BrowserDisplayMode::Attach => {
                ZBROWSER_WEBKIT_RAM_DIET_ENV
            }
        };
        for &(k, v) in env_table {
            cmd.env(k, v);
        }

        if let Some(proxy) = spec
            .proxy_url
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            cmd.env("http_proxy", proxy);
            cmd.env("https_proxy", proxy);
            cmd.env("all_proxy", proxy);
        }

        match virtual_display {
            Some(ref disp) => {
                // Headless Xvfb uses Mesa software GL (`LIBGL_ALWAYS_SOFTWARE=1` from `ZBROWSER_WEBKIT_RAM_DIET_ENV`)
                // so WebKit2GTK 2.52's compositor runs reliably with full video/PNG/click support.
                cmd.env("DISPLAY", disp);
                cmd.env_remove("WAYLAND_DISPLAY");
                cmd.env("GDK_BACKEND", "x11");
            }
            None => {
                // In GUI mode, auto-discover the active Wayland or X11 socket if the daemon
                // was started without desktop display variables in its environment.
                if let Some((kind, target)) = discover_missing_gui_display() {
                    match kind {
                        "wayland" => {
                            cmd.env("WAYLAND_DISPLAY", target);
                        }
                        "x11" => {
                            cmd.env_remove("WAYLAND_DISPLAY");
                            cmd.env("DISPLAY", target);
                        }
                        _ => {}
                    }
                }
            }
        }

        let mut child = cmd.spawn().map_err(|e| {
            ZenkoError::Tool(format!(
                "failed to launch `{}`: {e}",
                sidecar_path.display()
            ))
        })?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| ZenkoError::Tool("zenko-webkit missing stdin pipe".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| ZenkoError::Tool("zenko-webkit missing stdout pipe".into()))?;
        let stderr = child.stderr.take();

        let mut lines = BufReader::new(stdout).lines();
        let ready_timeout = Duration::from_millis(ZBROWSER_WEBKIT_STARTUP_TIMEOUT_MS);
        let ready_line = tokio::time::timeout(ready_timeout, lines.next_line()).await;
        match ready_line {
            Ok(Ok(Some(line))) => {
                let parsed: Value = serde_json::from_str(&line).unwrap_or(Value::Null);
                if parsed.get("ready").and_then(Value::as_bool) != Some(true) {
                    let err_tail = read_stderr_brief(stderr).await;
                    let _ = child.kill().await;
                    return Err(ZenkoError::Tool(format!(
                        "zenko-webkit failed startup handshake: {line} {err_tail}"
                    )));
                }
            }
            Ok(Ok(None)) => {
                let err_tail = read_stderr_brief(stderr).await;
                let _ = child.kill().await;
                return Err(ZenkoError::Tool(format!(
                    "zenko-webkit exited before ready: {err_tail}"
                )));
            }
            Ok(Err(e)) => {
                let _ = child.kill().await;
                return Err(ZenkoError::Tool(format!(
                    "zenko-webkit stdout read error: {e}"
                )));
            }
            Err(_) => {
                let _ = child.kill().await;
                return Err(ZenkoError::Tool(format!(
                    "zenko-webkit did not become ready within {}ms",
                    ZBROWSER_WEBKIT_STARTUP_TIMEOUT_MS
                )));
            }
        }

        let stderr_tail: Arc<Mutex<VecDeque<String>>> = Arc::new(Mutex::new(VecDeque::with_capacity(12)));
        if let Some(err_stream) = stderr {
            let tail_ref = stderr_tail.clone();
            tokio::spawn(async move {
                let mut rdr = BufReader::new(err_stream).lines();
                while let Ok(Some(line)) = rdr.next_line().await {
                    let clean = line.trim();
                    if clean.is_empty() {
                        continue;
                    }
                    let mut guard = tail_ref.lock().await;
                    if guard.len() >= 10 {
                        guard.pop_front();
                    }
                    guard.push_back(clean.chars().take(180).collect());
                }
            });
        }

        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let human_takeover = Arc::new(AtomicBool::new(false));
        let pending_reader = pending.clone();
        let takeover_reader = human_takeover.clone();
        let tail_reader = stderr_tail.clone();
        let reader_task = tokio::spawn(async move {
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(val) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                match val.get("event").and_then(Value::as_str) {
                    Some("human_takeover_toggled") => {
                        let paused = val
                            .get("human_control")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        takeover_reader.store(paused, Ordering::Relaxed);
                        continue;
                    }
                    Some("web_process_terminated") => {
                        let reason = val
                            .get("reason")
                            .and_then(Value::as_str)
                            .unwrap_or("unknown");
                        let reloaded = val
                            .get("auto_reloaded")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        let mut guard = tail_reader.lock().await;
                        if guard.len() >= 10 {
                            guard.pop_front();
                        }
                        guard.push_back(format!(
                            "web_process_terminated(reason={reason}, auto_reloaded={reloaded})"
                        ));
                        continue;
                    }
                    _ => {}
                }
                let Some(id) = val.get("id").and_then(Value::as_u64) else {
                    continue;
                };
                let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(false);
                let result = match ok {
                    true => Ok(val.get("result").cloned().unwrap_or(Value::Null)),
                    false => {
                        let msg = val
                            .get("error")
                            .and_then(Value::as_str)
                            .unwrap_or("zenko-webkit RPC error");
                        Err(ZenkoError::Tool(msg.to_string()))
                    }
                };
                if let Some(tx) = pending_reader.lock().await.remove(&id) {
                    let _ = tx.send(result);
                }
            }
            let tail = {
                let g = tail_reader.lock().await;
                if g.is_empty() {
                    String::new()
                } else {
                    format!(" (stderr: {})", g.iter().cloned().collect::<Vec<_>>().join(" | "))
                }
            };
            let mut map = pending_reader.lock().await;
            for (_, tx) in map.drain() {
                let _ = tx.send(Err(ZenkoError::Tool(format!(
                    "zenko-webkit sidecar disconnected{tail}"
                ))));
            }
        });

        Ok(Self {
            mode: spec.mode,
            sidecar_path,
            rpc: SidecarRpc {
                stdin: Mutex::new(stdin),
                next_id: AtomicU64::new(1),
                pending,
                stderr_tail,
                _reader_task: reader_task,
            },
            child: Some(child),
            xvfb,
            routes: Vec::new(),
            human_takeover,
        })
    }

    async fn sync_routes_to_page(&mut self) {
        if self.routes.is_empty() {
            let _ = self
                .eval_bridge("window.__zbrowser && window.__zbrowser.setRoutes([])", 5)
                .await;
            return;
        }
        if let Ok(rules_json) = serde_json::to_string(&self.routes) {
            let _ = self
                .eval_bridge(
                    &format!("window.__zbrowser && window.__zbrowser.setRoutes({rules_json})"),
                    5,
                )
                .await;
        }
    }
}

#[cfg(target_os = "linux")]
fn linux_runtime_dir() -> Option<PathBuf> {
    if let Ok(v) = std::env::var("XDG_RUNTIME_DIR")
        && !v.trim().is_empty()
    {
        return Some(PathBuf::from(v));
    }
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let uid = status.lines().find_map(|line| {
        let rest = line.strip_prefix("Uid:")?;
        rest.split_whitespace().next()?.parse::<u32>().ok()
    })?;
    Some(PathBuf::from(format!("/run/user/{uid}")))
}

fn wayland_socket_reachable(sock: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        let p = std::path::Path::new(sock);
        if p.is_absolute() {
            return p.exists();
        }
        linux_runtime_dir().is_some_and(|dir| dir.join(sock).exists())
    }
    #[cfg(not(target_os = "linux"))]
    {
        !sock.is_empty()
    }
}

fn x11_display_reachable(disp: &str) -> bool {
    #[cfg(target_os = "linux")]
    {
        match disp.strip_prefix(':') {
            Some(rest) => {
                let num = rest.split('.').next().unwrap_or("");
                !num.is_empty() && PathBuf::from(format!("/tmp/.X11-unix/X{num}")).exists()
            }
            None => !disp.trim().is_empty(),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        !disp.is_empty()
    }
}

/// Discovers a reachable Linux desktop Wayland or X11 socket when `zenko web` runs
/// in a daemon environment where `WAYLAND_DISPLAY` / `DISPLAY` were not inherited.
fn discover_missing_gui_display() -> Option<(&'static str, String)> {
    let has_wayland = std::env::var("WAYLAND_DISPLAY")
        .ok()
        .is_some_and(|v| !v.trim().is_empty() && wayland_socket_reachable(v.trim()));
    if has_wayland {
        return None;
    }
    let has_x11 = std::env::var("DISPLAY")
        .ok()
        .is_some_and(|v| !v.trim().is_empty() && x11_display_reachable(v.trim()));
    if has_x11 {
        return None;
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(runtime_dir) = linux_runtime_dir() {
            for sock in ZBROWSER_WAYLAND_SOCKET_CANDIDATES {
                if runtime_dir.join(sock).exists() {
                    return Some(("wayland", (*sock).to_string()));
                }
            }
        }
        for num in ZBROWSER_X11_DISPLAY_CANDIDATES {
            if PathBuf::from(format!("/tmp/.X11-unix/X{num}")).exists() {
                return Some(("x11", format!(":{num}")));
            }
        }
        None
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

async fn read_stderr_brief(stderr: Option<tokio::process::ChildStderr>) -> String {
    let Some(err) = stderr else {
        return String::new();
    };
    let mut rdr = BufReader::new(err);
    let mut buf = String::new();
    let _ = tokio::time::timeout(Duration::from_millis(600), async {
        let mut line = String::new();
        while buf.len() < 800 {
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

async fn spawn_xvfb(width: u32, height: u32) -> Result<(Child, String)> {
    let xvfb_bin = discover_xvfb_binary().ok_or_else(|| {
        ZenkoError::Tool(
            "Headless WebKit2GTK requires `Xvfb` (install `xvfb` / `xorg-server-xvfb`) or use GUI mode / `cdp` backend.".into(),
        )
    })?;

    let screen_spec = format!("{}x{}x24", width.max(640), height.max(480));
    let mut cmd = Command::new(&xvfb_bin);
    cmd.args([
        "-displayfd",
        "1",
        "-screen",
        "0",
        &screen_spec,
        "-nolisten",
        "tcp",
        "-noreset",
    ])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .map_err(|e| ZenkoError::Tool(format!("failed to start Xvfb: {e}")))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| ZenkoError::Tool("Xvfb missing stdout displayfd pipe".into()))?;

    let mut lines = BufReader::new(stdout).lines();
    let line = tokio::time::timeout(Duration::from_secs(5), lines.next_line())
        .await
        .map_err(|_| ZenkoError::Tool("Xvfb timed out allocating virtual display".into()))?
        .map_err(|e| ZenkoError::Tool(format!("Xvfb displayfd read error: {e}")))?
        .ok_or_else(|| ZenkoError::Tool("Xvfb exited before reporting display number".into()))?;

    let num = line.trim();
    if num.is_empty() || !num.chars().all(|c| c.is_ascii_digit()) {
        let _ = child.kill().await;
        return Err(ZenkoError::Tool(format!(
            "Xvfb reported invalid display number `{num}`"
        )));
    }
    Ok((child, format!(":{num}")))
}

#[async_trait]
impl BrowserBackend for WebKitBackend {
    fn backend_name(&self) -> &'static str {
        ZBROWSER_BACKEND_ID_WEBKIT
    }

    fn mode(&self) -> BrowserDisplayMode {
        self.mode
    }

    fn binary_path(&self) -> Option<&str> {
        self.sidecar_path.to_str()
    }

    fn cdp_endpoint(&self) -> Option<&str> {
        None
    }

    fn is_alive(&mut self) -> bool {
        match self.child.as_mut() {
            Some(c) => matches!(c.try_wait(), Ok(None)),
            None => false,
        }
    }

    fn process_id(&self) -> Option<u32> {
        self.child.as_ref().and_then(Child::id)
    }

    fn prefers_compositor_click(&self) -> bool {
        true
    }

    async fn resolve_backend_node_center(&mut self, backend_node_id: i64) -> Result<(f64, f64)> {
        let val = self
            .eval_bridge(
                &format!("window.__zbrowser.resolveAxNode({backend_node_id})"),
                8,
            )
            .await?;
        let ok = val.get("ok").and_then(Value::as_bool).unwrap_or(false);
        if !ok {
            let msg = val
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("AXTree node not found on active WebKit page");
            return Err(ZenkoError::Tool(msg.to_string()));
        }
        let cx = val
            .get("x")
            .and_then(Value::as_f64)
            .ok_or_else(|| ZenkoError::Tool("AXTree node missing x coordinate".into()))?;
        let cy = val
            .get("y")
            .and_then(Value::as_f64)
            .ok_or_else(|| ZenkoError::Tool("AXTree node missing y coordinate".into()))?;
        Ok((cx, cy))
    }

    async fn list_tabs(&mut self) -> Result<Vec<BrowserTabInfo>> {
        let val = self.rpc.call("list_tabs", json!({}), 8).await?;
        let tabs = val
            .get("tabs")
            .cloned()
            .and_then(|v| serde_json::from_value::<Vec<BrowserTabInfo>>(v).ok())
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
        let val = self
            .rpc
            .call("open_tab", json!({"url": url, "timeout_secs": 25}), 30)
            .await?;
        if !self.routes.is_empty() {
            self.sync_routes_to_page().await;
        }
        Ok(BrowserTabInfo {
            id: val
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("wk-tab")
                .to_string(),
            index: val
                .get("index")
                .and_then(Value::as_u64)
                .map(|n| n as usize)
                .unwrap_or(existing.len()),
            title: val
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            url: val
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or(url)
                .to_string(),
            active: true,
            ..BrowserTabInfo::default()
        })
    }

    async fn switch_tab(&mut self, tab_ref: &str) -> Result<BrowserTabInfo> {
        let val = self
            .rpc
            .call("switch_tab", json!({"tab": tab_ref}), 8)
            .await?;
        let tab = val
            .get("tab")
            .cloned()
            .and_then(|v| serde_json::from_value::<BrowserTabInfo>(v).ok())
            .ok_or_else(|| ZenkoError::Tool("invalid tab payload from zenko-webkit".into()))?;
        Ok(tab)
    }

    async fn close_tab(&mut self, tab_ref: Option<&str>) -> Result<Vec<BrowserTabInfo>> {
        let val = self
            .rpc
            .call("close_tab", json!({"tab": tab_ref}), 8)
            .await?;
        let tabs = val
            .get("tabs")
            .cloned()
            .and_then(|v| serde_json::from_value::<Vec<BrowserTabInfo>>(v).ok())
            .unwrap_or_default();
        Ok(tabs)
    }

    async fn navigate(&mut self, url: &str, timeout_secs: u64) -> Result<(String, String)> {
        let val = self
            .rpc
            .call(
                "navigate",
                json!({"url": url, "timeout_secs": timeout_secs}),
                timeout_secs + 5,
            )
            .await?;
        if !self.routes.is_empty() {
            self.sync_routes_to_page().await;
        }
        let final_url = val
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or(url)
            .to_string();
        let title = val
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        Ok((final_url, title))
    }

    async fn history_delta(&mut self, delta: i32) -> Result<(String, String)> {
        let val = self
            .rpc
            .call("history_delta", json!({"delta": delta}), 20)
            .await?;
        let url = val
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let title = val
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        Ok((url, title))
    }

    async fn reload(&mut self) -> Result<(String, String)> {
        let val = self.rpc.call("reload", json!({}), 25).await?;
        if !self.routes.is_empty() {
            self.sync_routes_to_page().await;
        }
        let url = val
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let title = val
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        Ok((url, title))
    }

    async fn set_viewport(&mut self, width: u32, height: u32) -> Result<()> {
        let _ = self
            .rpc
            .call("set_viewport", json!({"width": width, "height": height}), 8)
            .await?;
        Ok(())
    }

    async fn eval_bridge(&mut self, expr: &str, timeout_secs: u64) -> Result<Value> {
        self.rpc
            .call("eval_bridge", json!({"expr": expr}), timeout_secs + 3)
            .await
    }

    async fn wait_settle_and_url(&mut self, timeout_secs: u64) -> Result<(String, String)> {
        let val = self
            .rpc
            .call(
                "wait_settle_and_url",
                json!({"timeout_secs": timeout_secs}),
                timeout_secs + 5,
            )
            .await?;
        let url = val
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let title = val
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        Ok((url, title))
    }

    async fn dispatch_key(&mut self, key: &str, modifiers: u8) -> Result<()> {
        let _ = self
            .rpc
            .call(
                "dispatch_key",
                json!({"key": key, "modifiers": modifiers}),
                10,
            )
            .await?;
        Ok(())
    }

    async fn dispatch_mouse_move(&mut self, x: f64, y: f64) -> Result<()> {
        let _ = self
            .rpc
            .call("mouse_move", json!({"x": x, "y": y}), 6)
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
        let res = self
            .rpc
            .call(
                "mouse_click",
                json!({
                    "x": x,
                    "y": y,
                    "button": button,
                    "click_count": click_count,
                }),
                8,
            )
            .await?;
        // If native GDK pointer synthesis wasn't realized (e.g. unmapped window), dispatch DOM click at (x, y).
        if res.get("native").and_then(Value::as_bool) != Some(true) {
            let _ = self
                .eval_bridge(
                    &format!(
                        "window.__zbrowser.clickAt({{\"x\":{x},\"y\":{y},\"button\":{},\"clickCount\":{click_count}}})",
                        serde_json::to_string(button)?
                    ),
                    8,
                )
                .await;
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
        let _ = self
            .rpc
            .call(
                "drag_drop",
                json!({"x1": x1, "y1": y1, "x2": x2, "y2": y2, "steps": steps}),
                10,
            )
            .await?;
        Ok(())
    }

    async fn toggle_devtools(&mut self, op: &str) -> Result<Value> {
        self.rpc.call("devtools", json!({"op": op}), 6).await
    }

    async fn update_theme(&mut self, theme: &BrowserThemeColors) -> Result<()> {
        let payload = serde_json::to_value(theme)?;
        let _ = self.rpc.call("set_theme", payload, 5).await;
        Ok(())
    }

    async fn set_overlay(&mut self, overlay: &Value) -> Result<()> {
        let mut payload = overlay.clone();
        if let Some(obj) = payload.as_object_mut() {
            obj.insert(
                "paused".into(),
                json!(self.human_takeover.load(Ordering::Relaxed)),
            );
        }
        let _ = self.rpc.call("set_overlay", payload, 5).await;
        Ok(())
    }

    async fn capture_png(&mut self, full_page: bool) -> Result<Vec<u8>> {
        let val = self
            .rpc
            .call("capture_png", json!({"full_page": full_page}), 25)
            .await?;
        let b64 = val
            .get("png_base64")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("zenko-webkit snapshot returned no PNG data".into()))?;
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| ZenkoError::Tool(format!("invalid WebKit PNG base64: {e}")))
    }

    async fn print_pdf(&mut self) -> Result<Vec<u8>> {
        let val = self.rpc.call("print_pdf", json!({}), 25).await?;
        let b64 = val
            .get("pdf_base64")
            .and_then(Value::as_str)
            .ok_or_else(|| ZenkoError::Tool("zenko-webkit PDF export returned no data".into()))?;
        base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| ZenkoError::Tool(format!("invalid WebKit PDF base64: {e}")))
    }

    async fn pending_dialog(&self) -> Option<BrowserDialogInfo> {
        let val = self.rpc.call("pending_dialog", json!({}), 4).await.ok()?;
        let d = val.get("dialog")?;
        if d.is_null() {
            return None;
        }
        Some(BrowserDialogInfo {
            dialog_type: d
                .get("dialog_type")
                .and_then(Value::as_str)
                .unwrap_or("alert")
                .to_string(),
            message: d
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            url: d
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            default_prompt: String::new(),
        })
    }

    async fn handle_dialog(&mut self, accept: bool, prompt_text: Option<&str>) -> Result<()> {
        let _ = self
            .rpc
            .call(
                "handle_dialog",
                json!({"accept": accept, "prompt_text": prompt_text}),
                8,
            )
            .await?;
        Ok(())
    }

    async fn list_downloads(&self) -> Vec<BrowserDownloadInfo> {
        let Ok(val) = self.rpc.call("list_downloads", json!({}), 5).await else {
            return Vec::new();
        };
        val.get("downloads")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(|d| {
                        let filename = d
                            .get("filename")
                            .and_then(Value::as_str)
                            .unwrap_or("download.bin")
                            .to_string();
                        BrowserDownloadInfo {
                            guid: d
                                .get("guid")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                            url: d
                                .get("url")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string(),
                            filename: filename.clone(),
                            saved_path: d
                                .get("saved_path")
                                .and_then(Value::as_str)
                                .map(String::from),
                            hub_path: Some(format!(
                                "hub:{HUB_SUBDIR_ARTIFACTS_DOWNLOADS}/{filename}"
                            )),
                            total_bytes: d
                                .get("total_bytes")
                                .and_then(Value::as_u64)
                                .unwrap_or(0),
                            received_bytes: d
                                .get("received_bytes")
                                .and_then(Value::as_u64)
                                .unwrap_or(0),
                            state: d
                                .get("state")
                                .and_then(Value::as_str)
                                .unwrap_or("unknown")
                                .to_string(),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    async fn accessibility_tree(&mut self) -> Result<Option<Vec<Value>>> {
        let val = self
            .eval_bridge("window.__zbrowser.axSnapshot()", 10)
            .await?;
        Ok(val.as_array().cloned())
    }

    async fn add_route(&mut self, rule: BrowserRouteRule) -> Result<()> {
        self.routes.retain(|r| r.pattern != rule.pattern);
        self.routes.push(rule);
        self.sync_routes_to_page().await;
        Ok(())
    }

    async fn list_routes(&self) -> Vec<BrowserRouteRule> {
        self.routes.clone()
    }

    async fn clear_routes(&mut self) -> Result<usize> {
        let n = self.routes.len();
        self.routes.clear();
        self.sync_routes_to_page().await;
        Ok(n)
    }

    async fn emulate(&mut self, spec: &BrowserEmulateSpec) -> Result<Value> {
        if let (Some(w), Some(h)) = (spec.viewport_width, spec.viewport_height) {
            self.set_viewport(w, h).await?;
        }
        if spec.reset {
            let _ = self
                .rpc
                .call("set_user_agent", json!({"user_agent": ""}), 6)
                .await;
        } else if spec.mobile == Some(true) {
            let _ = self
                .rpc
                .call(
                    "set_user_agent",
                    json!({"user_agent": "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Mobile Safari/537.36"}),
                    6,
                )
                .await;
        }
        let spec_json = serde_json::to_string(spec)?;
        let _ = self
            .eval_bridge(
                &format!("window.__zbrowser.applyEmulation({spec_json})"),
                8,
            )
            .await;
        Ok(json!({
            "ok": true,
            "backend": self.backend_name(),
            "applied": spec,
        }))
    }

    async fn list_frames(&mut self) -> Result<Vec<BrowserFrameInfo>> {
        let val = self
            .eval_bridge("window.__zbrowser.listFrames()", 6)
            .await?;
        let frames = val
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| serde_json::from_value::<BrowserFrameInfo>(v.clone()).ok())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        Ok(frames)
    }

    async fn select_frame(&mut self, target: Option<&str>) -> Result<BrowserFrameInfo> {
        let arg = serde_json::to_string(&target.unwrap_or("main"))?;
        let val = self
            .eval_bridge(&format!("window.__zbrowser.selectFrame({arg})"), 6)
            .await?;
        if val.get("ok").and_then(Value::as_bool) != Some(true) {
            let err = val
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("frame not found");
            return Err(ZenkoError::Tool(err.to_string()));
        }
        let frame = val
            .get("frame")
            .cloned()
            .and_then(|v| serde_json::from_value::<BrowserFrameInfo>(v).ok())
            .ok_or_else(|| ZenkoError::Tool("invalid frame metadata".into()))?;
        Ok(frame)
    }

    async fn suspend_tab_target(&mut self, target_id: &str) -> Result<bool> {
        let val = self
            .rpc
            .call("suspend_tab", json!({"tab": target_id}), 8)
            .await?;
        Ok(val
            .get("suspended")
            .and_then(Value::as_bool)
            .unwrap_or(false))
    }

    async fn shutdown(&mut self) -> Result<()> {
        let _ = self.rpc.call("shutdown", json!({}), 3).await;
        if let Some(mut child) = self.child.take() {
            let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        if let Some(mut xvfb) = self.xvfb.take() {
            let _ = xvfb.kill().await;
            let _ = xvfb.wait().await;
        }
        Ok(())
    }
}
