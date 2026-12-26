//! Shared headless background service supervisor for Zenko daemons (`zenko web` and `zenko-desktop`).
//! Centralizes background worker spawning and graceful teardown so CLI and Desktop share one path.

use std::sync::Arc;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    JobSupervisor, LogChannel, LogDirection, LogStatusTone, emit_hono_line, find_provider,
};
use zenko_gateways::TelegramGateway;
use zenko_runtime::{
    AgentRuntime, run_activity_logger, run_dream_worker, run_goal_loop_scheduler,
    run_workspace_watchers,
};

/// Spawn all background Zenko daemons (activity logger, cron, job wakeup, dream worker,
/// goal loops, workspace watchers, external tool reaper, orphan worktree prune, shield
/// preflight, local IPC server, Telegram gateway, and provider model cache warmup).
pub fn spawn_background_services(
    runtime: Arc<AgentRuntime>,
    telegram_reload: Arc<Notify>,
    cancel: CancellationToken,
) {
    let act_rt = runtime.clone();
    let act_cancel = cancel.clone();
    tokio::spawn(async move {
        run_activity_logger(act_rt, act_cancel).await;
    });

    let cron_rt = runtime.clone();
    let cron_cancel = cancel.clone();
    tokio::spawn(async move {
        cron_rt.run_cron_scheduler(cron_cancel).await;
    });

    let wake_rt = runtime.clone();
    let wake_cancel = cancel.clone();
    tokio::spawn(async move {
        wake_rt.run_job_wakeup_loop(wake_cancel).await;
    });

    let dream_rt = runtime.clone();
    let dream_cancel = cancel.clone();
    tokio::spawn(async move {
        run_dream_worker(dream_rt, dream_cancel).await;
    });

    let goal_rt = runtime.clone();
    let goal_cancel = cancel.clone();
    tokio::spawn(async move {
        run_goal_loop_scheduler(goal_rt, goal_cancel).await;
    });

    let watch_rt = runtime.clone();
    let watch_cancel = cancel.clone();
    tokio::spawn(async move {
        run_workspace_watchers(watch_rt, watch_cancel).await;
    });

    let reaper_rt = runtime.clone();
    let reaper_cancel = cancel.clone();
    tokio::spawn(async move {
        reaper_rt.run_external_tool_reaper(reaper_cancel).await;
    });

    // Optional local model idle-unload watcher (no-op when idle_unload_secs == 0, the 24/7 default)
    let local_reaper_rt = runtime.clone();
    let local_reaper_cancel = cancel.clone();
    tokio::spawn(async move {
        let check_rt = local_reaper_rt.clone();
        local_reaper_rt
            .local_runtimes
            .run_idle_reaper(move || check_rt.has_active_turns(), local_reaper_cancel)
            .await;
    });

    // Non-blocking startup sweep removing crash-orphaned git worktrees under ~/.zenko/worktrees/
    let prune_rt = runtime.clone();
    tokio::spawn(async move {
        if let Ok(rep) = prune_rt.subagents.prune_orphan_worktrees(&prune_rt).await
            && rep.removed_count > 0
        {
            let entry = emit_hono_line(
                LogDirection::Work,
                LogChannel::System,
                &format!("pruned {} orphan subagent worktree(s)", rep.removed_count),
                Some(("worktree", LogStatusTone::Ok)),
                Some("boot"),
            );
            prune_rt.logs.push(entry);
        }
    });

    // Non-blocking zero-LLM Zenko Shield security preflight (deferred slightly & run on
    // blocking pool so cold startup / first `/api/bootstrap` never competes with repo walks).
    let shield_rt = runtime.clone();
    let shield_cancel = cancel.clone();
    tokio::spawn(async move {
        tokio::select! {
            biased;
            _ = shield_cancel.cancelled() => return,
            _ = tokio::time::sleep(std::time::Duration::from_millis(600)) => {}
        }
        let audit_rt = shield_rt.clone();
        if let Ok(Ok(rep)) = tokio::task::spawn_blocking(move || audit_rt.run_harness_audit(None)).await {
            let (dir, tone, msg) = match rep.critical_count > 0 || rep.high_count > 0 {
                true => {
                    let mut top_ids: Vec<&str> = Vec::with_capacity(4);
                    for f in &rep.findings {
                        let id = f.id.as_str();
                        if !top_ids.contains(&id) {
                            top_ids.push(id);
                            if top_ids.len() >= 4 {
                                break;
                            }
                        }
                    }
                    (
                        LogDirection::Warn,
                        LogStatusTone::Warn,
                        format!(
                            "Zenko Shield preflight Grade {} ({}/100): {} critical, {} high [{}] — run `zenko audit`",
                            rep.grade,
                            rep.score,
                            rep.critical_count,
                            rep.high_count,
                            top_ids.join(", ")
                        ),
                    )
                }
                false => (
                    LogDirection::Work,
                    LogStatusTone::Ok,
                    format!(
                        "Zenko Shield preflight Grade {} ({}/100 · {} checks clean)",
                        rep.grade, rep.score, rep.checks_run
                    ),
                ),
            };
            let entry = emit_hono_line(
                dir,
                LogChannel::System,
                &msg,
                Some(("shield", tone)),
                Some(&format!("{}ms", rep.elapsed_ms)),
            );
            shield_rt.logs.push(entry);
        }
    });

    let ipc_rt = runtime.clone();
    let ipc_cancel = cancel.clone();
    tokio::spawn(async move {
        ipc_rt.run_ipc_server(ipc_cancel).await;
    });

    let tg_gw = Arc::new(TelegramGateway::new(runtime.clone(), telegram_reload));
    let tg_cancel = cancel.clone();
    tokio::spawn(async move {
        tg_gw.run(tg_cancel).await;
    });

    // Non-blocking boot warmup: auto-start active configured local launcher (24/7 ready)
    // and warm provider models & compact catalog.
    let warm_rt = runtime;
    let warm_cancel = cancel;
    tokio::spawn(async move {
        tokio::select! {
            biased;
            _ = warm_cancel.cancelled() => {}
            _ = async {
                let _ = warm_rt.sync_active_local_runtime().await;
                let _ = warm_rt.list_models_cached().await;
            } => {}
        }
    });
}

/// Emit standard startup summary lines to the structured runtime log stream.
pub fn emit_boot_summary(runtime: &Arc<AgentRuntime>, surface_label: &str, url: &str) {
    let cfg = runtime.config();
    let provider_desc = find_provider(&cfg.provider.kind);
    let rss_mb = zenko_runtime::current_rss_bytes() as f64 / (1024.0 * 1024.0);
    let stream_meta = match cfg.provider.enable_streaming {
        true => "stream on",
        false => "stream off",
    };
    let (tg_status, tg_tone, tg_meta) = match cfg.telegram.enabled {
        true => ("enabled", LogStatusTone::Info, "polling"),
        false => ("idle", LogStatusTone::Neutral, "run `zenko setup`"),
    };

    for entry in [
        emit_hono_line(
            LogDirection::Out,
            LogChannel::System,
            &format!("{surface_label:<8} {url}"),
            Some(("ready", LogStatusTone::Ok)),
            Some(&format!("{rss_mb:.1} MB RSS")),
        ),
        emit_hono_line(
            LogDirection::Out,
            LogChannel::System,
            &format!(
                "provider {} · {}",
                provider_desc.label,
                match cfg.provider.lead_model.is_empty() {
                    true => "auto",
                    false => cfg.provider.lead_model.as_str(),
                }
            ),
            Some(("ready", LogStatusTone::Ok)),
            Some(stream_meta),
        ),
        emit_hono_line(
            LogDirection::Out,
            LogChannel::System,
            "telegram gateway",
            Some((tg_status, tg_tone)),
            Some(tg_meta),
        ),
    ] {
        runtime.logs.push(entry);
    }
}

/// Gracefully cancel background loops, terminate active subagents/tools/jobs, and flush logs.
pub async fn shutdown_runtime(
    runtime: &Arc<AgentRuntime>,
    cancel: &CancellationToken,
    surface_label: &str,
) {
    cancel.cancel();
    runtime.cancel_all_sessions();
    runtime.subagents.kill_all(runtime).await;
    runtime.shutdown_external_tools().await;
    runtime.jobs.stop_all().await;
    let local_entries = runtime.config().provider.local_runtimes;
    let _ = runtime.local_runtimes.stop_active(&local_entries).await;
    let telemetry_cfg = runtime.config().telemetry;
    if telemetry_cfg.enabled && !telemetry_cfg.otlp_endpoint.trim().is_empty() {
        let _ = runtime.flush_otlp_traces(None).await;
    }
    let stopped_entry = emit_hono_line(
        LogDirection::Out,
        LogChannel::System,
        surface_label,
        Some(("stopped", LogStatusTone::Neutral)),
        None,
    );
    runtime.logs.push(stopped_entry);
    runtime.logs.flush();
}
