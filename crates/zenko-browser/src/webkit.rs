//! Ultra-light native Linux WebKit2GTK-4.1 `BrowserBackend` speaking framed NDJSON
//! over stdin/stdout to the `zenko-webkit` sidecar (zero open ports, zero Node.js).
//! Provides full Chrome-parity controls: native GDK pointer/click/drag/key synthesis,
//! Accessibility Tree + `[axN]` resolution, JS dialog interception, jailed downloads,
//! in-memory Cairo PDF export, iframe targeting, route mocking, DevTools toggle,
//! and live Zenko theme-matched minimal window chrome.

use crate::backend::{BrowserBackend, LaunchSpec};
use crate::discovery::{
    DesktopDisplayTarget, browser_ipc_socket_path, detect_desktop_display, detect_x11_display,
    discover_desktop_browser_binary, discover_webkit_sidecar, discover_xvfb_binary,
};
use async_trait::async_trait;
use base64::Engine;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{Mutex, oneshot};
use zenko_core::{
    BrowserDialogInfo, BrowserDisplayMode, BrowserDownloadInfo, BrowserEmulateSpec,
    BrowserFrameInfo, BrowserRouteRule, BrowserTabInfo, BrowserThemeColors,
    HUB_SUBDIR_ARTIFACTS_DOWNLOADS, Result, ZBROWSER_BACKEND_ID_WEBKIT,
    ZBROWSER_IPC_CONNECT_TIMEOUT_MS, ZBROWSER_MAX_TABS, ZBROWSER_UPLOAD_MAX_FILE_BYTES,
    ZBROWSER_UPLOAD_MIME_TYPES, ZBROWSER_WEBKIT_GUI_ENV, ZBROWSER_WEBKIT_RAM_DIET_ENV,
    ZBROWSER_WEBKIT_RESPECT_HOST_DPI_ENV, ZBROWSER_WEBKIT_STARTUP_TIMEOUT_MS, ZenkoError,
};

enum RpcWriter {
    Child(ChildStdin),
    #[cfg(unix)]
    Unix(tokio::net::unix::OwnedWriteHalf),
}

impl RpcWriter {
    async fn write_frame(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        match self {
            Self::Child(s) => {
                s.write_all(bytes).await?;
                s.flush().await
            }
            #[cfg(unix)]
            Self::Unix(s) => {
                s.write_all(bytes).await?;
                s.flush().await
            }
        }
    }
}

struct SidecarRpc {
    writer: Mutex<RpcWriter>,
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
            let mut writer = self.writer.lock().await;
            if let Err(e) = writer.write_frame(format!("{line}\n").as_bytes()).await {
                self.pending.lock().await.remove(&id);
                let tail = self.stderr_summary().await;
                return Err(ZenkoError::Tool(format!(
                    "zenko-webkit write failed: {e}{tail}"
                )));
            }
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

struct SharedXvfb {
    child: Child,
    display: String,
    width: u32,
    height: u32,
}

static SHARED_XVFB: OnceLock<Mutex<Option<SharedXvfb>>> = OnceLock::new();

pub struct WebKitBackend {
    mode: BrowserDisplayMode,
    sidecar_path: PathBuf,
    rpc: SidecarRpc,
    child: Arc<std::sync::Mutex<Option<Child>>>,
    attached_external: bool,
    remote_pid: Option<u32>,
    connected: Arc<AtomicBool>,
    using_xvfb: bool,
    routes: Vec<BrowserRouteRule>,
    human_takeover: Arc<AtomicBool>,
    human_takeover_dirty: Arc<AtomicBool>,
}

fn spawn_rpc_reader_task<R>(
    mut lines: tokio::io::Lines<R>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>,
    human_takeover: Arc<AtomicBool>,
    human_takeover_dirty: Arc<AtomicBool>,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
    child_reaper: Arc<std::sync::Mutex<Option<Child>>>,
    connected: Arc<AtomicBool>,
) -> tokio::task::JoinHandle<()>
where
    R: AsyncBufRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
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
                    human_takeover.store(paused, Ordering::Relaxed);
                    human_takeover_dirty.store(true, Ordering::Relaxed);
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
                    let mut guard = stderr_tail.lock().await;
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
            if let Some(tx) = pending.lock().await.remove(&id) {
                let _ = tx.send(result);
            }
        }
        connected.store(false, Ordering::Relaxed);
        let tail = {
            let g = stderr_tail.lock().await;
            if g.is_empty() {
                String::new()
            } else {
                format!(
                    " (stderr: {})",
                    g.iter().cloned().collect::<Vec<_>>().join(" | ")
                )
            }
        };
        let mut map = pending.lock().await;
        for (_, tx) in map.drain() {
            let _ = tx.send(Err(ZenkoError::Tool(format!(
                "zenko-webkit sidecar disconnected{tail}"
            ))));
        }
        drop(map);
        // Reap an exited owned sidecar promptly on EOF so no `<defunct>` zombie lingers.
        let maybe_child = child_reaper.lock().ok().and_then(|mut g| g.take());
        if let Some(mut c) = maybe_child {
            let reaped =
                tokio::time::timeout(Duration::from_millis(800), c.wait())
                    .await
                    .is_ok();
            if !reaped
                && let Ok(mut g) = child_reaper.lock()
                && g.is_none()
            {
                *g = Some(c);
            }
        }
    })
}

impl Drop for WebKitBackend {
    fn drop(&mut self) {
        self.rpc._reader_task.abort();
        if let Ok(mut guard) = self.child.lock()
            && let Some(mut c) = guard.take()
        {
            let _ = c.start_kill();
            let _ = c.try_wait();
        }
    }
}

impl WebKitBackend {
    /// Attempts to attach live to an already-running standalone desktop `zenko-browser`
    /// listening on `<data_dir>/zenko-browser.sock` without spawning a duplicate window.
    #[cfg(unix)]
    async fn try_attach_standalone_socket(spec: &LaunchSpec) -> Option<Self> {
        let sock_path = browser_ipc_socket_path(&spec.data_dir);
        if !sock_path.exists() {
            return None;
        }
        let connect_timeout = Duration::from_millis(ZBROWSER_IPC_CONNECT_TIMEOUT_MS);
        let stream = tokio::time::timeout(
            connect_timeout,
            tokio::net::UnixStream::connect(&sock_path),
        )
        .await
        .ok()?
        .ok()?;
        let (read_half, write_half) = stream.into_split();
        let mut lines = BufReader::new(read_half).lines();
        let ready_line = tokio::time::timeout(connect_timeout, lines.next_line())
            .await
            .ok()?
            .ok()??;
        let parsed: Value = serde_json::from_str(&ready_line).ok()?;
        if parsed.get("ready").and_then(Value::as_bool) != Some(true) {
            return None;
        }
        let remote_pid = parsed.get("pid").and_then(Value::as_u64).map(|p| p as u32);
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let stderr_tail: Arc<Mutex<VecDeque<String>>> =
            Arc::new(Mutex::new(VecDeque::with_capacity(12)));
        let human_takeover = Arc::new(AtomicBool::new(false));
        let human_takeover_dirty = Arc::new(AtomicBool::new(false));
        let connected = Arc::new(AtomicBool::new(true));
        let child_slot: Arc<std::sync::Mutex<Option<Child>>> =
            Arc::new(std::sync::Mutex::new(None));
        let reader_task = spawn_rpc_reader_task(
            lines,
            pending.clone(),
            human_takeover.clone(),
            human_takeover_dirty.clone(),
            stderr_tail.clone(),
            child_slot.clone(),
            connected.clone(),
        );
        let bin_path = discover_desktop_browser_binary().unwrap_or(sock_path);
        Some(Self {
            mode: BrowserDisplayMode::Gui,
            sidecar_path: bin_path,
            rpc: SidecarRpc {
                writer: Mutex::new(RpcWriter::Unix(write_half)),
                next_id: AtomicU64::new(1),
                pending,
                stderr_tail,
                _reader_task: reader_task,
            },
            child: child_slot,
            attached_external: true,
            remote_pid,
            connected,
            using_xvfb: false,
            routes: Vec::new(),
            human_takeover,
            human_takeover_dirty,
        })
    }

    pub async fn launch(spec: LaunchSpec) -> Result<Self> {
        #[cfg(unix)]
        if matches!(spec.mode, BrowserDisplayMode::Gui | BrowserDisplayMode::Attach)
            && let Some(attached) = Self::try_attach_standalone_socket(&spec).await
        {
            return Ok(attached);
        }
        if spec.mode == BrowserDisplayMode::Attach {
            return Err(ZenkoError::Tool(
                "no live standalone `zenko-browser` desktop session found on UNIX socket; launch `zenko browser open` or use `cdp` backend for external Chrome DevTools.".into(),
            ));
        }
        let sidecar_path = discover_webkit_sidecar().ok_or_else(|| {
            ZenkoError::Tool(
                "`zenko-webkit` sidecar binary not found. Build it with `cargo build -p zenko-webkit` (or `just build`), or switch `[browser].backend = \"cdp\"`.".into(),
            )
        })?;

        std::fs::create_dir_all(&spec.profile_dir)?;
        std::fs::create_dir_all(&spec.downloads_dir)?;

        // Offscreen-first X11/XWayland routing:
        // - When an X11 or XWayland display is reachable (`:0`, etc.), run BOTH Headless
        //   (`GtkOffscreenWindow`, zero Xvfb overhead) and GUI (`GtkWindow`) on `GDK_BACKEND=x11`
        //   so WebKit2GTK 2.52+ never hits Wayland `GdkOffscreenWindow` GL aborts AND supports
        //   instant zero-state-loss in-place `show`/`hide` reparenting.
        // - On pure-Wayland (no XWayland) or displayless servers/CI, Headless falls back cleanly
        //   to private `Xvfb` (`LIBGL_ALWAYS_SOFTWARE=1`), while GUI uses native Wayland.
        let x11_display = detect_x11_display();
        let (using_xvfb, x11_target, wayland_fallback) = match (spec.mode, x11_display) {
            (BrowserDisplayMode::Headless, Some(disp)) => (false, Some(disp), None),
            (BrowserDisplayMode::Headless, None) => {
                let disp = acquire_shared_xvfb(
                    spec.viewport_width.max(zenko_core::ZBROWSER_XVFB_MIN_WIDTH),
                    spec.viewport_height.max(zenko_core::ZBROWSER_XVFB_MIN_HEIGHT),
                )
                .await?;
                (true, Some(disp), None)
            }
            (BrowserDisplayMode::Gui, Some(disp)) => (false, Some(disp), None),
            (BrowserDisplayMode::Gui, None) => (false, None, detect_desktop_display()),
            (BrowserDisplayMode::Attach, _) => unreachable!(),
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
        cmd.arg("--data-dir").arg(&spec.data_dir);
        cmd.arg("--downloads-dir").arg(&spec.downloads_dir);
        cmd.arg("--search-engine").arg(&spec.search_engine);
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
        if spec.block_trackers {
            cmd.arg("--block-trackers");
        }
        if spec.mute_audio {
            cmd.arg("--mute-audio");
        }
        if spec.no_focus_steal {
            cmd.arg("--no-focus-steal");
        }
        if !spec.remember_sessions {
            cmd.arg("--no-remember-sessions");
        }
        if spec.restore_last_session {
            cmd.arg("--restore-session");
        }
        if spec.debug_logging {
            cmd.arg("--debug-logging");
            cmd.env("GST_DEBUG", "2");
        }

        // Explicitly strip legacy compositing-disable overrides that cause SIGSEGV (-11)
        // inside WebKit2GTK 2.52+ on composited sites (e.g. YouTube).
        cmd.env_remove("WEBKIT_DISABLE_DMABUF_RENDERER");
        cmd.env_remove("WEBKIT_DISABLE_COMPOSITING_MODE");
        cmd.env_remove("GDK_GL");

        let respect_host_dpi = std::env::var(ZBROWSER_WEBKIT_RESPECT_HOST_DPI_ENV)
            .is_ok_and(|v| matches!(v.trim(), "1" | "true" | "yes"));

        let env_table = match spec.mode {
            BrowserDisplayMode::Gui => ZBROWSER_WEBKIT_GUI_ENV,
            BrowserDisplayMode::Headless | BrowserDisplayMode::Attach => {
                ZBROWSER_WEBKIT_RAM_DIET_ENV
            }
        };
        for &(k, v) in env_table {
            let skip_dpi_key =
                respect_host_dpi && matches!(k, "GDK_SCALE" | "GDK_DPI_SCALE");
            if !skip_dpi_key {
                cmd.env(k, v);
            }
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

        match (x11_target, wayland_fallback) {
            (Some(disp), _) => {
                cmd.env("DISPLAY", disp);
                cmd.env_remove("WAYLAND_DISPLAY");
                cmd.env("GDK_BACKEND", "x11");
                if using_xvfb {
                    cmd.env("LIBGL_ALWAYS_SOFTWARE", "1");
                }
            }
            (None, Some(DesktopDisplayTarget::Wayland(sock))) => {
                cmd.env("WAYLAND_DISPLAY", sock);
            }
            (None, Some(DesktopDisplayTarget::X11(disp))) => {
                cmd.env_remove("WAYLAND_DISPLAY");
                cmd.env("DISPLAY", disp);
                cmd.env("GDK_BACKEND", "x11");
            }
            (None, Some(DesktopDisplayTarget::Inherited) | None) => {}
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
        let human_takeover_dirty = Arc::new(AtomicBool::new(false));
        let connected = Arc::new(AtomicBool::new(true));
        let child_slot: Arc<std::sync::Mutex<Option<Child>>> =
            Arc::new(std::sync::Mutex::new(Some(child)));
        let reader_task = spawn_rpc_reader_task(
            lines,
            pending.clone(),
            human_takeover.clone(),
            human_takeover_dirty.clone(),
            stderr_tail.clone(),
            child_slot.clone(),
            connected.clone(),
        );

        Ok(Self {
            mode: spec.mode,
            sidecar_path,
            rpc: SidecarRpc {
                writer: Mutex::new(RpcWriter::Child(stdin)),
                next_id: AtomicU64::new(1),
                pending,
                stderr_tail,
                _reader_task: reader_task,
            },
            child: child_slot,
            attached_external: false,
            remote_pid: None,
            connected,
            using_xvfb,
            routes: Vec::new(),
            human_takeover,
            human_takeover_dirty,
        })
    }

    async fn list_cookies_inner(&mut self, url: Option<&str>) -> Result<Vec<Value>> {
        let params = match url {
            Some(u) if !u.trim().is_empty() => json!({ "url": u.trim() }),
            _ => json!({}),
        };
        let val = self.rpc.call("list_cookies", params, 10).await?;
        if val.get("supported").and_then(Value::as_bool) == Some(true) {
            return Ok(val
                .get("cookies")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default());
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
        let fallback = self.eval_bridge(js, 8).await?;
        Ok(fallback.as_array().cloned().unwrap_or_default())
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

/// Probes a running standalone desktop `zenko-browser` UNIX socket without spawning anything.
#[cfg(unix)]
pub async fn probe_standalone_browser_socket(data_dir: &Path) -> Value {
    let sock_path = browser_ipc_socket_path(data_dir);
    let socket_str = sock_path.display().to_string();
    if !sock_path.exists() {
        return json!({
            "running": false,
            "socket_path": socket_str,
        });
    }
    let timeout = Duration::from_millis(ZBROWSER_IPC_CONNECT_TIMEOUT_MS);
    let Ok(Ok(stream)) =
        tokio::time::timeout(timeout, tokio::net::UnixStream::connect(&sock_path)).await
    else {
        return json!({
            "running": false,
            "stale_socket": true,
            "socket_path": socket_str,
        });
    };
    let (read_half, mut write_half) = stream.into_split();
    let mut lines = BufReader::new(read_half).lines();
    let Ok(Ok(Some(hs_line))) = tokio::time::timeout(timeout, lines.next_line()).await else {
        return json!({
            "running": false,
            "socket_path": socket_str,
        });
    };
    let hs: Value = serde_json::from_str(&hs_line).unwrap_or(Value::Null);
    if hs.get("ready").and_then(Value::as_bool) != Some(true) {
        return json!({
            "running": false,
            "socket_path": socket_str,
        });
    }
    let req = "{\"id\":1,\"method\":\"list_tabs\",\"params\":{}}\n";
    let tabs = if write_half.write_all(req.as_bytes()).await.is_ok()
        && write_half.flush().await.is_ok()
    {
        let mut found_tabs = Value::Array(Vec::new());
        for _ in 0..6 {
            match tokio::time::timeout(timeout, lines.next_line()).await {
                Ok(Ok(Some(line))) => {
                    if let Ok(v) = serde_json::from_str::<Value>(&line)
                        && v.get("id").and_then(Value::as_u64) == Some(1)
                    {
                        found_tabs = v
                            .get("result")
                            .and_then(|r| r.get("tabs"))
                            .cloned()
                            .unwrap_or_else(|| json!([]));
                        break;
                    }
                }
                _ => break,
            }
        }
        found_tabs
    } else {
        json!([])
    };
    json!({
        "running": true,
        "socket_path": socket_str,
        "pid": hs.get("pid").cloned().unwrap_or(Value::Null),
        "backend": hs.get("backend").cloned().unwrap_or_else(|| json!(ZBROWSER_BACKEND_ID_WEBKIT)),
        "gui": hs.get("gui").and_then(Value::as_bool).unwrap_or(true),
        "standalone": hs.get("standalone").and_then(Value::as_bool).unwrap_or(true),
        "tabs": tabs,
    })
}

#[cfg(not(unix))]
pub async fn probe_standalone_browser_socket(data_dir: &Path) -> Value {
    json!({
        "running": false,
        "socket_path": browser_ipc_socket_path(data_dir).display().to_string(),
    })
}

/// Resolves an upload file's MIME type via O(log K) binary search over the centralized
/// sorted `ZBROWSER_UPLOAD_MIME_TYPES` table (zero hardcoding / zero regex).
pub(crate) fn infer_upload_mime(path: &Path) -> &'static str {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ZBROWSER_UPLOAD_MIME_TYPES.binary_search_by_key(&ext.as_str(), |&(k, _)| k) {
        Ok(idx) => ZBROWSER_UPLOAD_MIME_TYPES[idx].1,
        Err(_) => "application/octet-stream",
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

/// Acquires or reuses a process-wide warm `Xvfb` display in 0ms on launches #2+, avoiding
/// repeated Xvfb startup/teardown overhead while keeping `kill_on_drop(true)` process hygiene.
async fn acquire_shared_xvfb(width: u32, height: u32) -> Result<String> {
    let slot = SHARED_XVFB.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().await;
    if let Some(existing) = guard.as_mut() {
        let alive = matches!(existing.child.try_wait(), Ok(None));
        if alive && existing.width >= width && existing.height >= height {
            return Ok(existing.display.clone());
        }
        let _ = existing.child.start_kill();
        let _ = existing.child.try_wait();
        *guard = None;
    }
    let (child, display) = spawn_xvfb(width, height).await?;
    *guard = Some(SharedXvfb {
        child,
        display: display.clone(),
        width,
        height,
    });
    Ok(display)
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
        if self.attached_external {
            return self.connected.load(Ordering::Relaxed);
        }
        if !self.connected.load(Ordering::Relaxed) {
            return false;
        }
        match self.child.lock() {
            Ok(mut guard) => match guard.as_mut() {
                Some(c) => match c.try_wait() {
                    Ok(None) => true,
                    Ok(Some(_)) | Err(_) => {
                        *guard = None;
                        false
                    }
                },
                None => false,
            },
            Err(_) => false,
        }
    }

    fn process_id(&self) -> Option<u32> {
        if self.attached_external {
            return self.remote_pid;
        }
        self.child
            .lock()
            .ok()
            .and_then(|g| g.as_ref().and_then(Child::id))
    }

    fn is_attached_external(&self) -> bool {
        self.attached_external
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

    async fn open_isolated_tab(&mut self, url: &str, space: &str) -> Result<BrowserTabInfo> {
        let existing = self.list_tabs().await?;
        if existing.len() >= ZBROWSER_MAX_TABS {
            return Err(ZenkoError::Tool(format!(
                "maximum tab limit ({ZBROWSER_MAX_TABS}) reached; close a tab first"
            )));
        }
        let val = self
            .rpc
            .call(
                "open_isolated_tab",
                json!({"url": url, "space": space, "timeout_secs": 25, "isolated": true}),
                30,
            )
            .await?;
        if !self.routes.is_empty() {
            self.sync_routes_to_page().await;
        }
        Ok(BrowserTabInfo {
            id: val
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("wk-iso-tab")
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
            isolated: val
                .get("isolated")
                .and_then(Value::as_bool)
                .unwrap_or(true),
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

    async fn set_resource_policy(&mut self, policy: &str) -> Result<()> {
        let _ = self
            .rpc
            .call("set_resource_policy", json!({"policy": policy}), 8)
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
            let paused = self.human_takeover.load(Ordering::Relaxed);
            if self.human_takeover_dirty.swap(false, Ordering::Relaxed) {
                obj.insert("paused".into(), json!(paused));
                obj.insert("force_paused".into(), json!(true));
            } else if paused {
                obj.insert("paused".into(), json!(true));
            }
        }
        let _ = self.rpc.call("set_overlay", payload, 5).await;
        Ok(())
    }

    fn is_human_takeover(&self) -> bool {
        self.human_takeover.load(Ordering::Relaxed)
    }

    fn set_human_takeover(&self, paused: bool) {
        self.human_takeover.store(paused, Ordering::Relaxed);
        self.human_takeover_dirty.store(true, Ordering::Relaxed);
    }

    async fn set_window_mode(
        &mut self,
        mode: BrowserDisplayMode,
        mute_audio: bool,
    ) -> Result<bool> {
        if self.attached_external {
            return Ok(mode == BrowserDisplayMode::Gui);
        }
        if mode == BrowserDisplayMode::Attach || self.using_xvfb {
            return Ok(false);
        }
        if self.mode == mode {
            return Ok(true);
        }
        let res = self
            .rpc
            .call(
                "set_window_mode",
                json!({
                    "gui": mode == BrowserDisplayMode::Gui,
                    "steal_focus": false,
                    "mute_audio": mute_audio,
                }),
                10,
            )
            .await?;
        let switched = res.get("ok").and_then(Value::as_bool).unwrap_or(true);
        if switched {
            self.mode = mode;
        }
        Ok(switched)
    }

    async fn list_cookies(&mut self) -> Result<Vec<Value>> {
        self.list_cookies_inner(None).await
    }

    async fn list_cookies_for_url(&mut self, url: &str) -> Result<Vec<Value>> {
        self.list_cookies_inner(Some(url)).await
    }

    async fn set_cookies(&mut self, cookies: &[Value]) -> Result<usize> {
        if cookies.is_empty() {
            return Ok(0);
        }
        let val = self
            .rpc
            .call("set_cookies", json!({ "cookies": cookies }), 12)
            .await?;
        if val.get("supported").and_then(Value::as_bool) == Some(true) {
            return Ok(val.get("applied").and_then(Value::as_u64).unwrap_or(0) as usize);
        }
        let mut applied = 0usize;
        for c in cookies {
            let Some(name) = c
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let value = c.get("value").and_then(Value::as_str).unwrap_or("");
            let path = c.get("path").and_then(Value::as_str).unwrap_or("/");
            let js = format!(
                "document.cookie = {} + '=' + {} + '; path=' + {}; true",
                serde_json::to_string(name)?,
                serde_json::to_string(value)?,
                serde_json::to_string(path)?
            );
            if self.eval_bridge(&js, 5).await.is_ok() {
                applied += 1;
            }
        }
        Ok(applied)
    }

    async fn clear_cookies(&mut self) -> Result<()> {
        let val = self.rpc.call("clear_cookies", json!({}), 12).await?;
        if val.get("supported").and_then(Value::as_bool) == Some(true) {
            return Ok(());
        }
        let js = r#"(() => {
            for (const part of (document.cookie || '').split(';')) {
                const eq = part.indexOf('=');
                const name = (eq >= 0 ? part.slice(0, eq) : part).trim();
                if (name) {
                    document.cookie = name + '=;expires=Thu, 01 Jan 1970 00:00:00 GMT;path=/';
                }
            }
            return true;
        })()"#;
        let _ = self.eval_bridge(js, 8).await?;
        Ok(())
    }

    async fn upload_files(&mut self, selector: &str, paths: &[String]) -> Result<()> {
        let mut specs = Vec::with_capacity(paths.len());
        for raw_path in paths {
            let p = Path::new(raw_path);
            let meta = std::fs::metadata(p).map_err(|e| {
                ZenkoError::Tool(format!("cannot read upload file `{}`: {e}", p.display()))
            })?;
            if meta.len() > ZBROWSER_UPLOAD_MAX_FILE_BYTES as u64 {
                return Err(ZenkoError::Tool(format!(
                    "upload file `{}` exceeds {} MB WebKit upload cap",
                    p.display(),
                    ZBROWSER_UPLOAD_MAX_FILE_BYTES / (1024 * 1024)
                )));
            }
            let bytes = std::fs::read(p).map_err(|e| {
                ZenkoError::Tool(format!("failed reading upload file `{}`: {e}", p.display()))
            })?;
            let filename = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("upload.bin")
                .to_string();
            let mime = infer_upload_mime(p);
            let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
            specs.push(json!({
                "name": filename,
                "mime": mime,
                "data_base64": b64,
            }));
        }
        let expr = format!(
            "window.__zbrowser.setFileInputFiles({}, {})",
            serde_json::to_string(selector)?,
            serde_json::to_string(&specs)?,
        );
        let res = self.eval_bridge(&expr, 15).await?;
        if res.get("ok").and_then(Value::as_bool) != Some(true) {
            let err = res
                .get("error")
                .and_then(Value::as_str)
                .unwrap_or("failed to attach files to `<input type=\"file\">`");
            return Err(ZenkoError::Tool(err.to_string()));
        }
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
            if spec.viewport_width.is_none() || spec.viewport_height.is_none() {
                let _ = self
                    .set_viewport(
                        zenko_core::ZBROWSER_DEFAULT_VIEWPORT_WIDTH,
                        zenko_core::ZBROWSER_DEFAULT_VIEWPORT_HEIGHT,
                    )
                    .await;
            }
            let _ = self
                .rpc
                .call("set_user_agent", json!({"user_agent": ""}), 6)
                .await;
        } else if spec.mobile == Some(true) {
            let _ = self
                .rpc
                .call(
                    "set_user_agent",
                    json!({"user_agent": zenko_core::ZBROWSER_MOBILE_USER_AGENT}),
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

    async fn trim_memory(&mut self) -> Result<Value> {
        let mut val = self.rpc.call("trim_memory", json!({}), 8).await?;
        if let Some(obj) = val.as_object_mut() {
            obj.insert("trimmed".into(), json!(true));
            obj.insert("backend".into(), json!(self.backend_name()));
        }
        Ok(val)
    }

    async fn shutdown(&mut self) -> Result<()> {
        if self.attached_external {
            // Safely detach from a user's running standalone desktop browser without closing it.
            let _ = self.rpc.call("detach", json!({}), 2).await;
            self.connected.store(false, Ordering::Relaxed);
            self.rpc._reader_task.abort();
            return Ok(());
        }
        let _ = self.rpc.call("shutdown", json!({}), 3).await;
        let maybe_child = self.child.lock().ok().and_then(|mut g| g.take());
        if let Some(mut child) = maybe_child {
            let _ = tokio::time::timeout(Duration::from_secs(2), child.wait()).await;
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        Ok(())
    }
}
