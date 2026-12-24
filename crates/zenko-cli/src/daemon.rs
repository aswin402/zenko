use anyhow::Result;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, fmt};
use zenko_core::{
    LogChannel, LogDirection, LogStatusTone, SecretVault, VAULT_KEY_WEBUI_ADMIN, ZenkoConfig,
    emit_hono_line,
};
use zenko_runtime::{AgentRuntime, LogBroadcastLayer};

pub(crate) async fn run_web_daemon(
    config_path: PathBuf,
    port: Option<u16>,
    bind: Option<String>,
) -> Result<()> {
    let mut cfg = ZenkoConfig::load_or_default(&config_path)?;
    if let Some(p) = port {
        cfg.webui.port = p;
    }
    if let Some(b) = bind {
        cfg.webui.bind = b;
    }

    let (runtime, log_buf) = AgentRuntime::build(config_path, cfg.clone())?;

    let tracing_level = match cfg.general.log_level.as_str() {
        "debug" | "trace" => cfg.general.log_level.as_str(),
        _ => "warn",
    };
    let env_filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new(format!("{tracing_level},hyper=warn,reqwest=warn")));
    tracing_subscriber::registry()
        .with(env_filter)
        .with(fmt::layer().with_target(true).compact())
        .with(LogBroadcastLayer::new(log_buf))
        .init();

    if cfg.webui.require_auth && !runtime.vault.has(VAULT_KEY_WEBUI_ADMIN)? {
        let tok = SecretVault::generate_token(16);
        runtime.vault.set(VAULT_KEY_WEBUI_ADMIN, &tok)?;
        // Print generated admin token ONLY to operator stderr on first boot; never write plaintext
        // credentials into SQLite logs, JSONL files, in-memory ring buffers, or SSE broadcasts.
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

    let sig_cancel = cancel.clone();
    let sig_runtime = runtime.clone();
    tokio::spawn(async move {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            let mut sigterm = signal(SignalKind::terminate()).ok();
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = async {
                    if let Some(ref mut s) = sigterm {
                        s.recv().await;
                    } else {
                        std::future::pending::<()>().await;
                    }
                } => {}
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
        }
        let _ = emit_hono_line(
            LogDirection::Warn,
            LogChannel::System,
            "shutdown signal received",
            Some(("stopping", LogStatusTone::Warn)),
            None,
        );
        sig_runtime.cancel_all_sessions();
        sig_cancel.cancel();

        if tokio::signal::ctrl_c().await.is_ok() {
            std::process::exit(130);
        }
    });

    let url = format!("http://{}:{}", cfg.webui.bind, cfg.webui.port);
    zenko_webui::daemon::emit_boot_summary(&runtime, "webui", &url);

    let stop_runtime = runtime.clone();
    let serve_res = match cfg.webui.enabled {
        true => zenko_webui::serve(runtime, tg_reload, cancel.clone()).await,
        false => {
            cancel.cancelled().await;
            Ok(())
        }
    };

    zenko_webui::daemon::shutdown_runtime(&stop_runtime, &cancel, "zenko web").await;
    serve_res?;
    Ok(())
}
