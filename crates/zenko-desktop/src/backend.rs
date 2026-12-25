//! Embedded backend lifecycle for the Zenko desktop shell.
//! Attaches cleanly to an already-running `zenko web` daemon if healthy on the configured
//! loopback port, or boots the full in-process `AgentRuntime` + embedded `zenko-webui` server.

use crate::constants::{DAEMON_HEALTH_PROBE_TIMEOUT_MS, DAEMON_TCP_PROBE_TIMEOUT_MS};
use anyhow::{Context, Result};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Notify;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, fmt};
use url::Url;
use zenko_core::{
    LogChannel, LogDirection, LogStatusTone, SecretVault, VAULT_KEY_WEBUI_ADMIN, ZenkoConfig,
    emit_hono_line,
};
use zenko_runtime::{AgentRuntime, LogBroadcastLayer};

/// Running backend attachment mode for the desktop window.
pub enum BackendSession {
    /// Connected to an already-running external `zenko web` daemon (do not shut it down on exit).
    Attached { url: Url },
    /// Owns an in-process `AgentRuntime`, background services, and embedded Axum WebUI server.
    Embedded {
        url: Url,
        runtime: Arc<AgentRuntime>,
        cancel: CancellationToken,
        server_task: JoinHandle<zenko_core::Result<()>>,
    },
}

impl BackendSession {
    pub fn url(&self) -> &Url {
        match self {
            Self::Attached { url } | Self::Embedded { url, .. } => url,
        }
    }

    pub fn mode_label(&self) -> &'static str {
        match self {
            Self::Attached { .. } => "attached daemon",
            Self::Embedded { .. } => "embedded engine",
        }
    }

    /// Reclaims idle SQLite/read-cache memory on tray hibernation (no-op in attached mode).
    pub fn compact_idle_memory(&self) {
        if let Self::Embedded { runtime, .. } = self {
            runtime.compact_idle_memory();
        }
    }

    /// Gracefully tear down the embedded runtime & Axum server (no-op in attached mode).
    pub async fn shutdown(self) {
        if let Self::Embedded {
            runtime,
            cancel,
            server_task,
            ..
        } = self
        {
            zenko_webui::daemon::shutdown_runtime(&runtime, &cancel, "zenko desktop").await;
            let _ = tokio::time::timeout(Duration::from_secs(3), server_task).await;
        }
    }
}

/// Raw zero-TLS HTTP/1.1 GET over loopback (avoids initializing `reqwest`/rustls root certs
/// during startup probes and `--check` smoke tests, cutting ~100-180ms off cold startup).
async fn loopback_http_get(host: &str, port: u16, path: &str, timeout_ms: u64) -> Option<(u16, String)> {
    let deadline = Duration::from_millis(timeout_ms);
    let mut stream = tokio::time::timeout(deadline, TcpStream::connect((host, port)))
        .await
        .ok()?
        .ok()?;
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\nAccept: */*\r\n\r\n"
    );
    tokio::time::timeout(deadline, stream.write_all(req.as_bytes()))
        .await
        .ok()?
        .ok()?;
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let read_res = tokio::time::timeout(deadline, async {
        while buf.len() < 64 * 1024 {
            match stream.read(&mut chunk).await {
                Ok(0) => break,
                Ok(n) => buf.extend_from_slice(&chunk[..n]),
                Err(_) => break,
            }
        }
    })
    .await;
    if read_res.is_err() || buf.is_empty() {
        return None;
    }
    let text = String::from_utf8_lossy(&buf);
    let (head, body) = text.split_once("\r\n\r\n")?;
    let status = head
        .lines()
        .next()?
        .split_whitespace()
        .nth(1)?
        .parse::<u16>()
        .ok()?;
    Some((status, body.to_string()))
}

/// Probe `http://{host}:{port}/api/health` to check whether a healthy Zenko daemon already runs there.
async fn probe_existing_zenko(host: &str, port: u16) -> Option<Url> {
    if port == 0 {
        return None;
    }
    let probe_host = match host {
        "0.0.0.0" | "::" | "[::]" => "127.0.0.1",
        other => other,
    };
    // Sub-millisecond TCP check first so cold boot skips HTTP/TLS work completely when unused.
    let tcp_ok = tokio::time::timeout(
        Duration::from_millis(DAEMON_TCP_PROBE_TIMEOUT_MS),
        TcpStream::connect((probe_host, port)),
    )
    .await
    .ok()
    .and_then(|r| r.ok())
    .is_some();
    if !tcp_ok {
        return None;
    }
    let (status, body) =
        loopback_http_get(probe_host, port, "/api/health", DAEMON_HEALTH_PROBE_TIMEOUT_MS).await?;
    if !(200..300).contains(&status) {
        return None;
    }
    let parsed: serde_json::Value = serde_json::from_str(body.trim()).ok()?;
    let is_zenko = parsed
        .get("status")
        .and_then(|v| v.as_str())
        .is_some_and(|s| s == "ok");
    match is_zenko {
        true => Url::parse(&format!("http://{probe_host}:{port}/")).ok(),
        false => None,
    }
}

/// Boot or attach to the Zenko backend and return the loopback URL ready for the Tauri WebView.
pub async fn start_or_attach(
    config_path: PathBuf,
    port_override: Option<u16>,
    bind_override: Option<String>,
) -> Result<BackendSession> {
    let mut cfg = ZenkoConfig::load_or_default(&config_path)
        .with_context(|| format!("failed loading Zenko config from {}", config_path.display()))?;
    if let Some(p) = port_override {
        cfg.webui.port = p;
    }
    if let Some(b) = bind_override {
        cfg.webui.bind = b;
    }

    // Reuse an already-running Zenko daemon cleanly if one is healthy on the target port.
    if let Some(url) = probe_existing_zenko(&cfg.webui.bind, cfg.webui.port).await {
        let _ = tracing_subscriber::registry()
            .with(
                EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| EnvFilter::new("warn,zenko_desktop=info")),
            )
            .with(fmt::layer().with_target(true).compact())
            .try_init();
        return Ok(BackendSession::Attached { url });
    }

    let (runtime, log_buf) = AgentRuntime::build(config_path, cfg.clone())
        .context("failed to build embedded Zenko AgentRuntime")?;

    let tracing_level = match cfg.general.log_level.as_str() {
        "debug" | "trace" => cfg.general.log_level.as_str(),
        _ => "warn",
    };
    let env_filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(format!("{tracing_level},hyper=warn,reqwest=warn")));
    let _ = tracing_subscriber::registry()
        .with(env_filter)
        .with(fmt::layer().with_target(true).compact())
        .with(LogBroadcastLayer::new(log_buf))
        .try_init();

    if cfg.webui.require_auth && !runtime.vault.has(VAULT_KEY_WEBUI_ADMIN)? {
        let tok = SecretVault::generate_token(16);
        runtime.vault.set(VAULT_KEY_WEBUI_ADMIN, &tok)?;
        eprintln!("  [vault] Initial WebUI admin token generated (saved to vault.enc): {tok}");
        let entry = emit_hono_line(
            LogDirection::Warn,
            LogChannel::System,
            "initial WebUI admin token generated and saved to vault.enc (printed once to stderr)",
            Some(("vault", LogStatusTone::Warn)),
            Some("saved"),
        );
        runtime.logs.push(entry);
    }

    let cancel = CancellationToken::new();
    let tg_reload = Arc::new(Notify::new());

    zenko_webui::daemon::spawn_background_services(
        runtime.clone(),
        tg_reload.clone(),
        cancel.clone(),
    );

    let preferred_ip: IpAddr = cfg
        .webui
        .bind
        .parse()
        .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
    let preferred_addr = SocketAddr::new(preferred_ip, cfg.webui.port);

    // Bind preferred port, or fall back to an OS-assigned loopback port if occupied by another app.
    let server = match zenko_webui::spawn_embedded(
        runtime.clone(),
        tg_reload.clone(),
        cancel.clone(),
        preferred_addr,
    )
    .await
    {
        Ok(handle) => handle,
        Err(_) => {
            let fallback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
            zenko_webui::spawn_embedded(runtime.clone(), tg_reload, cancel.clone(), fallback)
                .await
                .context("failed to bind embedded Zenko WebUI on loopback")?
        }
    };

    let display_host = match server.addr.ip().is_unspecified() {
        true => "127.0.0.1".to_string(),
        false => server.addr.ip().to_string(),
    };
    let url_str = format!("http://{display_host}:{}/", server.addr.port());
    let url = Url::parse(&url_str).with_context(|| format!("invalid loopback URL `{url_str}`"))?;

    zenko_webui::daemon::emit_boot_summary(&runtime, "desktop", &url_str);

    Ok(BackendSession::Embedded {
        url,
        runtime,
        cancel,
        server_task: server.task,
    })
}

/// Perform a deterministic zero-TLS HTTP smoke check against the started backend (`--check` mode).
pub async fn verify_http_health(url: &Url) -> Result<()> {
    let host = url.host_str().unwrap_or("127.0.0.1");
    let port = url
        .port_or_known_default()
        .context("missing loopback port in workspace URL")?;
    let (health_status, _) = loopback_http_get(host, port, "/api/health", 3000)
        .await
        .context("failed connecting to loopback /api/health")?;
    if !(200..300).contains(&health_status) {
        anyhow::bail!("health endpoint returned HTTP {health_status}");
    }
    let (root_status, body) = loopback_http_get(host, port, "/", 3000)
        .await
        .context("failed connecting to loopback /")?;
    if !(200..300).contains(&root_status) {
        anyhow::bail!("WebUI root returned HTTP {root_status}");
    }
    if !body.contains("<title>Zenko</title>") {
        anyhow::bail!("WebUI root did not contain expected Zenko HTML shell");
    }
    Ok(())
}
