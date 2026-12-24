//! Embedded backend lifecycle for the Zenko desktop shell.
//! Attaches cleanly to an already-running `zenko web` daemon if healthy on the configured
//! loopback port, or boots the full in-process `AgentRuntime` + embedded `zenko-webui` server.

use crate::constants::DAEMON_HEALTH_PROBE_TIMEOUT_MS;
use anyhow::{Context, Result};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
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

/// Probe `http://{host}:{port}/api/health` to check whether a healthy Zenko daemon already runs there.
async fn probe_existing_zenko(host: &str, port: u16) -> Option<Url> {
    let probe_host = match host {
        "0.0.0.0" | "::" | "[::]" => "127.0.0.1",
        other => other,
    };
    let health_url = format!("http://{probe_host}:{port}/api/health");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_millis(DAEMON_HEALTH_PROBE_TIMEOUT_MS))
        .no_proxy()
        .build()
        .ok()?;
    let resp = client.get(&health_url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let body: serde_json::Value = resp.json().await.ok()?;
    let is_zenko = body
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

/// Perform a deterministic HTTP smoke check against the started backend (`--check` mode).
pub async fn verify_http_health(url: &Url) -> Result<()> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(3))
        .no_proxy()
        .build()
        .context("failed to construct smoke-check HTTP client")?;

    let health_url = url.join("api/health")?;
    let health_resp = client.get(health_url).send().await?;
    if !health_resp.status().is_success() {
        anyhow::bail!("health endpoint returned HTTP {}", health_resp.status());
    }
    let root_resp = client.get(url.clone()).send().await?;
    if !root_resp.status().is_success() {
        anyhow::bail!("WebUI root returned HTTP {}", root_resp.status());
    }
    let body = root_resp.text().await?;
    if !body.contains("<title>Zenko</title>") {
        anyhow::bail!("WebUI root did not contain expected Zenko HTML shell");
    }
    Ok(())
}
