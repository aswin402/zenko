//! Native Local Model Runtime Supervisor (`llama_cpp`, `ollama`, `custom`).
//!
//! Eliminates manual terminal management for local GGUF / inference servers:
//! - Selecting a configured local model launcher deterministically terminates any previously
//!   running Zenko-managed server process group (`SIGTERM -> grace -> SIGKILL`), verifies port
//!   release, spawns the new server in an isolated Unix process group with bounded 200-line log
//!   capture, polls `/health` + `/v1/models`, and resolves the live model ID.
//! - Attaches safely to an already-running external local server without ever killing a process
//!   Zenko did not spawn.
//! - Runs 24/7 always-on by default (`idle_unload_secs == 0`), with optional user-configured
//!   inactivity unloading when explicitly requested.
//! - Zero hardcoding, zero regex, zero `if/else` ladders, zero production `.unwrap()`.

use crate::telemetry::LogBuffer;
use chrono::{DateTime, Utc};
use reqwest::Client;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::TcpStream;
use tokio::process::{Child, Command};
use tokio::sync::Mutex as AsyncMutex;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    KILL_BIN_UNIX, LLAMA_CPP_SLOTS_DEFAULT_COUNT, LLAMA_CPP_SLOTS_MAX_COUNT,
    LOCAL_RUNTIME_CPU_AFFINITY_BIN, LOCAL_RUNTIME_HEALTH_POLL_INITIAL_MS,
    LOCAL_RUNTIME_HEALTH_POLL_MAX_MS, LOCAL_RUNTIME_IDLE_CHECK_INTERVAL_SECS,
    LOCAL_RUNTIME_MAX_LOG_LINES, LOCAL_RUNTIME_MEMINFO_PATH, LOCAL_RUNTIME_MIN_FREE_RAM_MIB_FLOOR,
    LOCAL_RUNTIME_PORT_RELEASE_WAIT_MS, LOCAL_RUNTIME_PROBE_TIMEOUT_MS,
    LOCAL_RUNTIME_SIGKILL_WAIT_MS, LOCAL_RUNTIME_STOP_GRACE_MS, LocalModelRuntimeConfig,
    LocalRuntimeSnapshot, LocalRuntimeStateKind, LogChannel, LogDirection, LogStatusTone,
    PROVIDER_ID_LLAMA_CPP, Result, SAFE_SHELL_ENV_KEYS, SHELL_BIN_BASH_UNIX, SHELL_BIN_UNIX,
    ZenkoConfig, ZenkoError, emit_hono_line, expand_tilde, find_provider, is_loopback_http_url,
};

struct ManagedChild {
    entry_id: String,
    base_url: String,
    pid: Option<u32>,
    child: Child,
}

#[derive(Default)]
struct SupervisorInner {
    status: LocalRuntimeStateKind,
    active_entry_id: Option<String>,
    active_provider: Option<String>,
    active_label: Option<String>,
    active_base_url: Option<String>,
    resolved_model_id: Option<String>,
    pid: Option<u32>,
    managed: bool,
    started_at: Option<DateTime<Utc>>,
    last_used_at: Option<DateTime<Utc>>,
    last_used_mono: Option<Instant>,
    last_error: Option<String>,
    idle_unload_secs: u64,
    active_slot_count: usize,
    log_ring: VecDeque<String>,
}

impl SupervisorInner {
    fn push_log(&mut self, line: String) {
        if self.log_ring.len() >= LOCAL_RUNTIME_MAX_LOG_LINES {
            self.log_ring.pop_front();
        }
        self.log_ring.push_back(line);
    }

    fn reset_to_stopped(&mut self) {
        self.status = LocalRuntimeStateKind::Stopped;
        self.active_entry_id = None;
        self.active_provider = None;
        self.active_label = None;
        self.active_base_url = None;
        self.resolved_model_id = None;
        self.pid = None;
        self.managed = false;
        self.started_at = None;
        self.last_used_mono = None;
        self.idle_unload_secs = 0;
        self.active_slot_count = LLAMA_CPP_SLOTS_DEFAULT_COUNT;
    }

    fn to_snapshot(&self, entries: &[LocalModelRuntimeConfig]) -> LocalRuntimeSnapshot {
        LocalRuntimeSnapshot {
            status: self.status,
            active_entry_id: self.active_entry_id.clone(),
            active_provider: self.active_provider.clone(),
            active_label: self.active_label.clone(),
            active_base_url: self.active_base_url.clone(),
            resolved_model_id: self.resolved_model_id.clone(),
            pid: self.pid,
            managed: self.managed,
            started_at: self.started_at.map(|t| t.to_rfc3339()),
            last_used_at: self.last_used_at.map(|t| t.to_rfc3339()),
            last_error: self.last_error.clone(),
            idle_unload_secs: self.idle_unload_secs,
            log_tail: self.log_ring.iter().cloned().collect(),
            entries: entries.to_vec(),
        }
    }
}

pub struct LocalRuntimeSupervisor {
    http: Client,
    logs: LogBuffer,
    op_lock: AsyncMutex<()>,
    managed_child: AsyncMutex<Option<ManagedChild>>,
    inner: Arc<RwLock<SupervisorInner>>,
}

impl LocalRuntimeSupervisor {
    pub fn new(http: Client, logs: LogBuffer) -> Self {
        Self {
            http,
            logs,
            op_lock: AsyncMutex::new(()),
            managed_child: AsyncMutex::new(None),
            inner: Arc::new(RwLock::new(SupervisorInner::default())),
        }
    }

    pub fn snapshot(&self, entries: &[LocalModelRuntimeConfig]) -> LocalRuntimeSnapshot {
        self.inner
            .read()
            .map(|g| g.to_snapshot(entries))
            .unwrap_or_else(|_| LocalRuntimeSnapshot {
                entries: entries.to_vec(),
                ..LocalRuntimeSnapshot::default()
            })
    }

    pub fn touch_active(&self) {
        if let Ok(mut g) = self.inner.write()
            && matches!(
                g.status,
                LocalRuntimeStateKind::Running | LocalRuntimeStateKind::Attached
            )
        {
            g.last_used_at = Some(Utc::now());
            g.last_used_mono = Some(Instant::now());
        }
    }

    /// Returns the discovered or configured parallel KV slot count (`-np`) for the active local
    /// `llama-server` (always clamped to `1..=LLAMA_CPP_SLOTS_MAX_COUNT`).
    pub fn active_llama_slot_count(&self) -> usize {
        self.inner
            .read()
            .ok()
            .map(|g| {
                g.active_slot_count
                    .clamp(LLAMA_CPP_SLOTS_DEFAULT_COUNT, LLAMA_CPP_SLOTS_MAX_COUNT)
            })
            .unwrap_or(LLAMA_CPP_SLOTS_DEFAULT_COUNT)
    }

    fn emit_sys_log(&self, detail: &str, badge: &str, tone: LogStatusTone, meta: Option<&str>) {
        let entry = emit_hono_line(
            LogDirection::Work,
            LogChannel::System,
            detail,
            Some((badge, tone)),
            meta,
        );
        self.logs.push(entry);
    }

    /// Ensures the local server for `entry` is active and ready.
    /// Terminates any previously running Zenko-managed server before spawning a different model.
    pub async fn start_entry(
        &self,
        entry: &LocalModelRuntimeConfig,
        all_entries: &[LocalModelRuntimeConfig],
    ) -> Result<LocalRuntimeSnapshot> {
        if !is_loopback_http_url(&entry.base_url) {
            return Err(ZenkoError::PolicyDenied(format!(
                "Local model runtime `{}` must target a loopback HTTP URL (`127.0.0.1`, `localhost`, or `[::1]`); got `{}`",
                entry.label, entry.base_url
            )));
        }

        let _guard = self.op_lock.lock().await;

        // 1. Check if this exact entry is already active & healthy
        let already_same = self.check_already_running_same(entry).await;
        if already_same {
            self.touch_active();
            return Ok(self.snapshot(all_entries));
        }

        // 2. If another Zenko-managed server is active and stop_on_switch (or same host:port),
        //    terminate its full process group cleanly before launching the new model.
        let prev_managed_base = self.take_conflicting_managed_child(entry).await;
        if let Some(prev) = prev_managed_base {
            let prev_id = prev.entry_id.clone();
            let prev_url = prev.base_url.clone();
            self.set_stopping_state(&prev_id);
            self.emit_sys_log(
                &format!("stopping previous local runtime `{prev_id}` before switching"),
                "local",
                LogStatusTone::Neutral,
                prev.pid.map(|p| format!("pid {p}")).as_deref(),
            );
            terminate_managed_child(prev).await;
            wait_for_port_release(&prev_url, LOCAL_RUNTIME_PORT_RELEASE_WAIT_MS).await;
        } else {
            // If switching away from an attached Ollama model with no custom script, politely
            // ask Ollama to unload VRAM (`keep_alive: 0`) so RAM/VRAM is reclaimed.
            self.maybe_unload_attached_ollama(entry).await;
        }

        // 3. Probe whether an external server is ALREADY healthy on `entry.base_url`
        if let Ok(live_models) = probe_live_models(&self.http, &entry.base_url).await {
            let matches_requested = entry.model_id.trim().is_empty()
                || live_models
                    .iter()
                    .any(|m| m.eq_ignore_ascii_case(entry.model_id.trim()));
            if matches_requested {
                let resolved = resolve_preferred_model_id(entry, &live_models);
                let discovered_slots = resolve_llama_slot_count(&self.http, entry).await;
                let now = Utc::now();
                if let Ok(mut g) = self.inner.write() {
                    g.status = LocalRuntimeStateKind::Attached;
                    g.active_entry_id = Some(entry.id.clone());
                    g.active_provider = Some(entry.provider.clone());
                    g.active_label = Some(entry.label.clone());
                    g.active_base_url = Some(entry.base_url.clone());
                    g.resolved_model_id = resolved.clone();
                    g.pid = None;
                    g.managed = false;
                    g.started_at = Some(now);
                    g.last_used_at = Some(now);
                    g.last_used_mono = Some(Instant::now());
                    g.last_error = None;
                    g.idle_unload_secs = entry.idle_unload_secs;
                    g.active_slot_count = discovered_slots;
                }
                self.emit_sys_log(
                    &format!("attached to existing local server for `{}`", entry.label),
                    "local",
                    LogStatusTone::Ok,
                    Some(entry.base_url.as_str()),
                );
                return Ok(self.snapshot(all_entries));
            }
            if !entry.command.trim().is_empty() {
                let served = live_models.first().map(String::as_str).unwrap_or("unknown");
                let msg = format!(
                    "External server already listening on {} (serving `{served}`); stop it or assign a distinct port for `{}`.",
                    entry.base_url, entry.label
                );
                self.set_failed_state(entry, msg.clone());
                return Err(ZenkoError::Provider(msg));
            }
        }

        // 4. Preflight host RAM headroom check (StrideKV/FreeKV-style `/proc/meminfo` OOM guard)
        let required_ram_mib = entry
            .min_available_ram_mib
            .unwrap_or(LOCAL_RUNTIME_MIN_FREE_RAM_MIB_FLOOR);
        if required_ram_mib > 0
            && let Err(msg) = check_host_ram_headroom(required_ram_mib)
        {
            self.set_failed_state(entry, msg.clone());
            self.emit_sys_log(&msg, "local", LogStatusTone::Err, Some("ram-preflight"));
            return Err(ZenkoError::Provider(msg));
        }

        // 5. Spawn managed local server command/script
        let cmd_text = entry.command.trim();
        if cmd_text.is_empty() {
            let msg = format!(
                "No start command configured for `{}` and {} is not reachable.",
                entry.label, entry.base_url
            );
            self.set_failed_state(entry, msg.clone());
            return Err(ZenkoError::Provider(msg));
        }

        let now = Utc::now();
        if let Ok(mut g) = self.inner.write() {
            g.status = LocalRuntimeStateKind::Starting;
            g.active_entry_id = Some(entry.id.clone());
            g.active_provider = Some(entry.provider.clone());
            g.active_label = Some(entry.label.clone());
            g.active_base_url = Some(entry.base_url.clone());
            g.resolved_model_id = match entry.model_id.trim().is_empty() {
                true => None,
                false => Some(entry.model_id.trim().to_string()),
            };
            g.pid = None;
            g.managed = true;
            g.started_at = Some(now);
            g.last_used_at = Some(now);
            g.last_used_mono = Some(Instant::now());
            g.last_error = None;
            g.idle_unload_secs = entry.idle_unload_secs;
            g.log_ring.clear();
            g.push_log(format!("[zenko] launching `{}` -> {}", entry.label, entry.base_url));
        }

        self.emit_sys_log(
            &format!("starting local model `{}`", entry.label),
            "local",
            LogStatusTone::Info,
            Some(entry.base_url.as_str()),
        );

        let mut cmd = build_local_runtime_command(entry);
        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let msg = format!("Failed to spawn local launcher `{}`: {e}", entry.label);
                self.set_failed_state(entry, msg.clone());
                return Err(ZenkoError::Provider(msg));
            }
        };
        let pid = child.id();
        if let Ok(mut g) = self.inner.write() {
            g.pid = pid;
        }

        if let Some(stdout) = child.stdout.take() {
            spawn_log_pump(stdout, self.inner.clone(), "out");
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_log_pump(stderr, self.inner.clone(), "err");
        }

        // 5. Poll readiness until healthy, child crashes, or startup timeout expires
        let deadline = Instant::now() + Duration::from_secs(entry.clamped_startup_timeout_secs());
        let mut poll_ms = LOCAL_RUNTIME_HEALTH_POLL_INITIAL_MS;
        let ready_models: std::result::Result<Vec<String>, String> = loop {
            match child.try_wait() {
                Ok(Some(status)) => {
                    let tail = self.recent_error_tail(6);
                    break Err(format!(
                        "Local launcher `{}` exited early ({status}).{}",
                        entry.label,
                        match tail.is_empty() {
                            true => String::new(),
                            false => format!(" Last logs:\n{tail}"),
                        }
                    ));
                }
                Ok(None) => {}
                Err(e) => {
                    break Err(format!("Failed monitoring local launcher `{}`: {e}", entry.label));
                }
            }

            if probe_health_ready(&self.http, &entry.base_url, &entry.health_path).await {
                let models = probe_live_models(&self.http, &entry.base_url)
                    .await
                    .unwrap_or_default();
                break Ok(models);
            }

            if Instant::now() >= deadline {
                let tail = self.recent_error_tail(6);
                break Err(format!(
                    "Timed out after {}s waiting for `{}` at {} to become healthy.{}",
                    entry.clamped_startup_timeout_secs(),
                    entry.label,
                    entry.base_url,
                    match tail.is_empty() {
                        true => String::new(),
                        false => format!(" Last logs:\n{tail}"),
                    }
                ));
            }

            tokio::time::sleep(Duration::from_millis(poll_ms)).await;
            poll_ms = (poll_ms + 100).min(LOCAL_RUNTIME_HEALTH_POLL_MAX_MS);
        };

        match ready_models {
            Ok(live_models) => {
                let resolved = resolve_preferred_model_id(entry, &live_models);
                let discovered_slots = resolve_llama_slot_count(&self.http, entry).await;
                {
                    let mut slot = self.managed_child.lock().await;
                    *slot = Some(ManagedChild {
                        entry_id: entry.id.clone(),
                        base_url: entry.base_url.clone(),
                        pid,
                        child,
                    });
                }
                let ready_at = Utc::now();
                if let Ok(mut g) = self.inner.write() {
                    g.status = LocalRuntimeStateKind::Running;
                    g.resolved_model_id = resolved.clone();
                    g.last_used_at = Some(ready_at);
                    g.last_used_mono = Some(Instant::now());
                    g.last_error = None;
                    g.active_slot_count = discovered_slots;
                    g.push_log(format!(
                        "[zenko] ready: {} (pid={}, kv_slots={})",
                        entry.base_url,
                        pid.map(|p| p.to_string()).unwrap_or_else(|| "?".into()),
                        discovered_slots
                    ));
                }
                self.emit_sys_log(
                    &format!("local model `{}` ready", entry.label),
                    "local",
                    LogStatusTone::Ok,
                    pid.map(|p| format!("pid {p}")).as_deref(),
                );
                Ok(self.snapshot(all_entries))
            }
            Err(err_msg) => {
                let doomed = ManagedChild {
                    entry_id: entry.id.clone(),
                    base_url: entry.base_url.clone(),
                    pid,
                    child,
                };
                terminate_managed_child(doomed).await;
                self.set_failed_state(entry, err_msg.clone());
                self.emit_sys_log(&err_msg, "local", LogStatusTone::Err, None);
                Err(ZenkoError::Provider(err_msg))
            }
        }
    }

    /// Gracefully stops the currently active Zenko-managed local server (or detaches from an
    /// externally started server without terminating it).
    pub async fn stop_active(
        &self,
        all_entries: &[LocalModelRuntimeConfig],
    ) -> Result<LocalRuntimeSnapshot> {
        let _guard = self.op_lock.lock().await;
        let active_child = {
            let mut slot = self.managed_child.lock().await;
            slot.take()
        };

        if let Some(child) = active_child {
            let entry_id = child.entry_id.clone();
            let base_url = child.base_url.clone();
            let pid = child.pid;
            self.set_stopping_state(&entry_id);
            terminate_managed_child(child).await;
            wait_for_port_release(&base_url, LOCAL_RUNTIME_PORT_RELEASE_WAIT_MS).await;
            if let Ok(mut g) = self.inner.write() {
                g.push_log(format!("[zenko] stopped `{entry_id}`"));
                g.reset_to_stopped();
            }
            self.emit_sys_log(
                &format!("stopped local model `{entry_id}`"),
                "local",
                LogStatusTone::Neutral,
                pid.map(|p| format!("pid {p}")).as_deref(),
            );
        } else if let Ok(mut g) = self.inner.write() {
            if g.status == LocalRuntimeStateKind::Attached {
                g.push_log("[zenko] detached from external local server".into());
            }
            g.reset_to_stopped();
        }

        Ok(self.snapshot(all_entries))
    }

    /// Stops any active Zenko-managed server whose `entry_id` matches `id` (used before deleting an entry).
    pub async fn stop_if_entry(
        &self,
        id: &str,
        all_entries: &[LocalModelRuntimeConfig],
    ) -> Result<LocalRuntimeSnapshot> {
        let is_active = self
            .inner
            .read()
            .ok()
            .and_then(|g| g.active_entry_id.clone())
            .is_some_and(|cur| cur.eq_ignore_ascii_case(id.trim()));
        match is_active {
            true => self.stop_active(all_entries).await,
            false => Ok(self.snapshot(all_entries)),
        }
    }

    /// Unified turn/switch entrypoint:
    /// - If `(provider_id, model_id)` matches a saved `local_runtimes` entry, starts/switches to it
    ///   and returns its resolved live `model_id` (if discovered).
    /// - If switching to a cloud provider while a Zenko-managed local server is running, stops the
    ///   local server automatically so RAM/VRAM is reclaimed immediately.
    pub async fn ensure_for_provider_model(
        &self,
        cfg: &ZenkoConfig,
        provider_id: &str,
        model_id: &str,
    ) -> Result<Option<String>> {
        let desc = find_provider(provider_id);
        if let Some(entry) = cfg.provider.find_local_runtime(desc.id, model_id) {
            let snap = self.start_entry(entry, &cfg.provider.local_runtimes).await?;
            return Ok(snap.resolved_model_id);
        }

        // External `llama_cpp` server without a configured launcher entry: still probe `/slots`
        // once per base_url so multi-slot `id_slot` affinity works seamlessly out of the box.
        if desc.id == PROVIDER_ID_LLAMA_CPP && is_loopback_http_url(&cfg.provider.base_url) {
            let already_probed = self.inner.read().ok().is_some_and(|g| {
                g.active_base_url
                    .as_deref()
                    .is_some_and(|u| normalize_origin(u) == normalize_origin(&cfg.provider.base_url))
                    && g.active_slot_count > 0
            });
            if !already_probed
                && let Some(slots) = zenko_providers::discovery::probe_llama_cpp_slot_count(
                    &self.http,
                    &cfg.provider.base_url,
                )
                .await
                && let Ok(mut g) = self.inner.write()
            {
                g.active_base_url = Some(cfg.provider.base_url.clone());
                g.active_slot_count =
                    slots.clamp(LLAMA_CPP_SLOTS_DEFAULT_COUNT, LLAMA_CPP_SLOTS_MAX_COUNT);
            }
        }

        // Switching to a cloud provider (or a different non-managed model on a local provider):
        // stop any previously Zenko-managed local model cleanly so RAM/VRAM isn't held unnecessarily.
        let has_managed = self.managed_child.lock().await.is_some();
        let should_stop = has_managed
            && (!desc.is_local_free && desc.id != "custom");
        if should_stop {
            let _ = self.stop_active(&cfg.provider.local_runtimes).await;
        }
        Ok(None)
    }

    /// Background idle-unload watcher: strictly no-op when `idle_unload_secs == 0` (the 24/7
    /// autonomous default!). Only unloads a Zenko-managed server when the user explicitly sets
    /// `idle_unload_secs > 0`, no turns are active, and inactivity exceeds that threshold.
    pub async fn run_idle_reaper<F>(&self, is_any_turn_active: F, cancel: CancellationToken)
    where
        F: Fn() -> bool + Send + Sync,
    {
        let mut interval =
            tokio::time::interval(Duration::from_secs(LOCAL_RUNTIME_IDLE_CHECK_INTERVAL_SECS));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                biased;
                _ = cancel.cancelled() => break,
                _ = interval.tick() => {
                    let should_unload = self.inner.read().ok().is_some_and(|g| {
                        g.managed
                            && g.status == LocalRuntimeStateKind::Running
                            && g.idle_unload_secs > 0
                            && g.last_used_mono.is_some_and(|t| {
                                t.elapsed() >= Duration::from_secs(g.idle_unload_secs)
                            })
                    });
                    if should_unload && !is_any_turn_active() {
                        let _ = self.stop_active(&[]).await;
                    }
                }
            }
        }
    }

    async fn check_already_running_same(&self, entry: &LocalModelRuntimeConfig) -> bool {
        let (same_id, is_managed, cur_status) = match self.inner.read() {
            Ok(g) => (
                g.active_entry_id
                    .as_deref()
                    .is_some_and(|id| id.eq_ignore_ascii_case(&entry.id)),
                g.managed,
                g.status,
            ),
            Err(_) => return false,
        };
        if !same_id
            || !matches!(
                cur_status,
                LocalRuntimeStateKind::Running | LocalRuntimeStateKind::Attached
            )
        {
            return false;
        }

        if is_managed {
            let mut slot = self.managed_child.lock().await;
            let alive = match slot.as_mut() {
                Some(mc) => matches!(mc.child.try_wait(), Ok(None)),
                None => false,
            };
            if !alive {
                *slot = None;
                return false;
            }
        }

        probe_health_ready(&self.http, &entry.base_url, &entry.health_path).await
    }

    async fn take_conflicting_managed_child(
        &self,
        next: &LocalModelRuntimeConfig,
    ) -> Option<ManagedChild> {
        let mut slot = self.managed_child.lock().await;
        let should_take = match slot.as_ref() {
            Some(cur) => {
                !cur.entry_id.eq_ignore_ascii_case(&next.id)
                    && (next.stop_on_switch
                        || normalize_origin(&cur.base_url) == normalize_origin(&next.base_url))
            }
            None => false,
        };
        match should_take {
            true => slot.take(),
            false => None,
        }
    }

    async fn maybe_unload_attached_ollama(&self, next: &LocalModelRuntimeConfig) {
        let prev = self.inner.read().ok().and_then(|g| {
            let is_ollama_attached = !g.managed
                && g.status == LocalRuntimeStateKind::Attached
                && g.active_provider.as_deref() == Some("ollama")
                && g.active_entry_id
                    .as_deref()
                    .is_none_or(|id| !id.eq_ignore_ascii_case(&next.id));
            match is_ollama_attached {
                true => Some((g.active_base_url.clone()?, g.resolved_model_id.clone()?)),
                false => None,
            }
        });
        if let Some((base_url, prev_model)) = prev {
            let origin = normalize_origin(&base_url);
            let url = format!("{origin}/api/generate");
            let _ = self
                .http
                .post(&url)
                .timeout(Duration::from_millis(LOCAL_RUNTIME_PROBE_TIMEOUT_MS))
                .json(&json!({ "model": prev_model, "keep_alive": 0 }))
                .send()
                .await;
        }
    }

    fn set_stopping_state(&self, entry_id: &str) {
        if let Ok(mut g) = self.inner.write() {
            g.status = LocalRuntimeStateKind::Stopping;
            g.push_log(format!("[zenko] stopping `{entry_id}`..."));
        }
    }

    fn set_failed_state(&self, entry: &LocalModelRuntimeConfig, error: String) {
        if let Ok(mut g) = self.inner.write() {
            g.status = LocalRuntimeStateKind::Failed;
            g.active_entry_id = Some(entry.id.clone());
            g.active_provider = Some(entry.provider.clone());
            g.active_label = Some(entry.label.clone());
            g.active_base_url = Some(entry.base_url.clone());
            g.pid = None;
            g.managed = false;
            g.last_error = Some(error.clone());
            g.push_log(format!("[zenko] error: {error}"));
        }
    }

    fn recent_error_tail(&self, max_lines: usize) -> String {
        self.inner
            .read()
            .ok()
            .map(|g| {
                let skip = g.log_ring.len().saturating_sub(max_lines);
                g.log_ring
                    .iter()
                    .skip(skip)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    }
}

fn normalize_origin(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    trimmed
        .strip_suffix("/v1")
        .unwrap_or(trimmed)
        .to_string()
}

fn extract_loopback_host_port(base_url: &str) -> Option<(String, u16)> {
    let rest = base_url
        .trim()
        .strip_prefix("http://")
        .or_else(|| base_url.trim().strip_prefix("HTTP://"))?;
    let authority = rest.split('/').next()?;
    if let Some(ipv6_rest) = authority.strip_prefix('[') {
        let (host, after) = ipv6_rest.split_once(']')?;
        let port = match after.strip_prefix(':') {
            Some(p) => p.parse::<u16>().ok()?,
            None => 80,
        };
        return Some((host.to_string(), port));
    }
    match authority.split_once(':') {
        Some((h, p)) => Some((h.to_string(), p.parse::<u16>().ok()?)),
        None => Some((authority.to_string(), 80)),
    }
}

async fn wait_for_port_release(base_url: &str, max_wait_ms: u64) {
    let Some((host, port)) = extract_loopback_host_port(base_url) else {
        return;
    };
    let deadline = Instant::now() + Duration::from_millis(max_wait_ms);
    while Instant::now() < deadline {
        let connected = tokio::time::timeout(
            Duration::from_millis(120),
            TcpStream::connect((host.as_str(), port)),
        )
        .await
        .is_ok_and(|res| res.is_ok());
        if !connected {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn probe_health_ready(client: &Client, base_url: &str, health_path: &str) -> bool {
    let origin = normalize_origin(base_url);
    let trimmed_health = health_path.trim();
    if !trimmed_health.is_empty() {
        let url = match trimmed_health.starts_with('/') {
            true => format!("{origin}{trimmed_health}"),
            false => format!("{origin}/{trimmed_health}"),
        };
        if let Ok(resp) = client
            .get(&url)
            .timeout(Duration::from_millis(LOCAL_RUNTIME_PROBE_TIMEOUT_MS))
            .send()
            .await
            && resp.status().is_success()
        {
            return true;
        }
    }
    probe_live_models(client, base_url).await.is_ok()
}

async fn probe_live_models(client: &Client, base_url: &str) -> std::result::Result<Vec<String>, ()> {
    let url = format!("{}/models", base_url.trim().trim_end_matches('/'));
    let resp = client
        .get(&url)
        .timeout(Duration::from_millis(LOCAL_RUNTIME_PROBE_TIMEOUT_MS))
        .send()
        .await
        .map_err(|_| ())?;
    if !resp.status().is_success() {
        return Err(());
    }
    let val: Value = resp.json().await.map_err(|_| ())?;
    let items = val
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| val.get("models").and_then(Value::as_array));
    let ids = items
        .map(|arr| {
            arr.iter()
                .filter_map(|m| {
                    m.get("id")
                        .or_else(|| m.get("name"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from)
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(ids)
}

fn resolve_preferred_model_id(
    entry: &LocalModelRuntimeConfig,
    live_models: &[String],
) -> Option<String> {
    let explicit = entry.model_id.trim();
    if !explicit.is_empty() {
        if let Some(matched) = live_models.iter().find(|m| m.eq_ignore_ascii_case(explicit)) {
            return Some(matched.clone());
        }
        return Some(explicit.to_string());
    }
    live_models.first().cloned()
}

async fn resolve_llama_slot_count(client: &Client, entry: &LocalModelRuntimeConfig) -> usize {
    if let Some(explicit) = entry.kv_slot_count
        && explicit > 0
    {
        return (explicit as usize).clamp(LLAMA_CPP_SLOTS_DEFAULT_COUNT, LLAMA_CPP_SLOTS_MAX_COUNT);
    }
    if entry.provider.eq_ignore_ascii_case(PROVIDER_ID_LLAMA_CPP)
        && let Some(probed) =
            zenko_providers::discovery::probe_llama_cpp_slot_count(client, &entry.base_url).await
    {
        return probed.clamp(LLAMA_CPP_SLOTS_DEFAULT_COUNT, LLAMA_CPP_SLOTS_MAX_COUNT);
    }
    LLAMA_CPP_SLOTS_DEFAULT_COUNT
}

/// Zero-regex parser for Linux `/proc/meminfo` extracting `MemAvailable` in MiB.
pub fn parse_proc_meminfo_available_mib(raw: &str) -> Option<u64> {
    for line in raw.lines() {
        let Some(rest) = line.strip_prefix("MemAvailable:") else {
            continue;
        };
        let kib = rest
            .split_ascii_whitespace()
            .next()
            .and_then(|tok| tok.parse::<u64>().ok())?;
        return Some(kib / 1024);
    }
    None
}

fn check_host_ram_headroom(min_mib: u64) -> std::result::Result<Option<u64>, String> {
    #[cfg(target_os = "linux")]
    {
        let Ok(raw) = std::fs::read_to_string(LOCAL_RUNTIME_MEMINFO_PATH) else {
            return Ok(None);
        };
        let Some(avail_mib) = parse_proc_meminfo_available_mib(&raw) else {
            return Ok(None);
        };
        if avail_mib < min_mib {
            return Err(format!(
                "Host RAM headroom preflight failed: only {avail_mib} MiB MemAvailable (< required floor {min_mib} MiB). Free memory or lower `--ctx-size`/`min_available_ram_mib` before launching."
            ));
        }
        Ok(Some(avail_mib))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = min_mib;
        Ok(None)
    }
}

fn build_local_runtime_command(entry: &LocalModelRuntimeConfig) -> Command {
    let shell_bin = match Path::new(SHELL_BIN_BASH_UNIX).is_file() {
        true => SHELL_BIN_BASH_UNIX,
        false => SHELL_BIN_UNIX,
    };
    let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|raw| std::env::split_paths(&raw).collect())
        .unwrap_or_default();
    let use_taskset = cfg!(target_os = "linux")
        && entry.validated_cpu_affinity().is_some()
        && zenko_memory::find_binary_on_path(LOCAL_RUNTIME_CPU_AFFINITY_BIN, &path_dirs).is_some();
    let mut cmd = match (use_taskset, entry.validated_cpu_affinity()) {
        (true, Some(affinity)) => {
            let mut c = Command::new(LOCAL_RUNTIME_CPU_AFFINITY_BIN);
            c.arg("-c").arg(affinity).arg(shell_bin);
            c
        }
        _ => Command::new(shell_bin),
    };
    cmd.arg("-c")
        .arg(entry.command.trim())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    #[cfg(unix)]
    cmd.process_group(0);

    let work_dir: Option<PathBuf> = match entry.working_dir.trim().is_empty() {
        true => None,
        false => {
            let p = expand_tilde(entry.working_dir.trim());
            p.is_dir().then_some(p)
        }
    };
    if let Some(wd) = work_dir {
        cmd.current_dir(wd);
    }

    cmd.env_clear();
    for key in SAFE_SHELL_ENV_KEYS {
        if let Ok(val) = std::env::var(key) {
            cmd.env(key, val);
        }
    }
    // Ensure `~/.local/bin` is present in PATH so user wrapper scripts (e.g. `lfm3`)
    // work seamlessly even when Zenko Desktop is launched via an OS `.desktop` entry.
    if let Ok(home) = std::env::var("HOME") {
        let local_bin = format!("{home}/.local/bin");
        let cur_path = std::env::var("PATH").unwrap_or_default();
        if !cur_path.split(':').any(|seg| seg == local_bin) {
            let next_path = match cur_path.is_empty() {
                true => local_bin,
                false => format!("{local_bin}:{cur_path}"),
            };
            cmd.env("PATH", next_path);
        }
    }
    for (k, v) in &entry.env {
        let trimmed = k.trim();
        if !trimmed.is_empty() {
            cmd.env(trimmed, v);
        }
    }
    cmd
}

fn spawn_log_pump<R>(reader: R, inner: Arc<RwLock<SupervisorInner>>, stream_tag: &'static str)
where
    R: tokio::io::AsyncRead + Unpin + Send + 'static,
{
    tokio::spawn(async move {
        let mut lines = BufReader::new(reader).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let clean = line.trim_end();
            if clean.is_empty() {
                continue;
            }
            if let Ok(mut g) = inner.write() {
                g.push_log(format!("[{stream_tag}] {clean}"));
            }
        }
    });
}

async fn terminate_managed_child(mut managed: ManagedChild) {
    #[cfg(unix)]
    if let Some(p) = managed.pid {
        let pgid_arg = format!("-{p}");
        let _ = Command::new(KILL_BIN_UNIX)
            .args(["-TERM", &pgid_arg])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;

        if tokio::time::timeout(
            Duration::from_millis(LOCAL_RUNTIME_STOP_GRACE_MS),
            managed.child.wait(),
        )
        .await
        .is_ok()
        {
            return;
        }

        let _ = Command::new(KILL_BIN_UNIX)
            .args(["-KILL", &pgid_arg])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .await;
    }

    let _ = managed.child.start_kill();
    let _ = tokio::time::timeout(
        Duration::from_millis(LOCAL_RUNTIME_SIGKILL_WAIT_MS),
        managed.child.wait(),
    )
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn pick_free_port() -> u16 {
        std::net::TcpListener::bind("127.0.0.1:0")
            .expect("bind ephemeral port")
            .local_addr()
            .expect("local addr")
            .port()
    }

    fn python_stub_server_cmd(port: u16, model_id: &str) -> String {
        format!(
            "python3 -c 'import http.server, json\nclass H(http.server.BaseHTTPRequestHandler):\n  def log_message(self, *a): pass\n  def do_GET(self):\n    self.send_response(200); self.send_header(\"Content-Type\", \"application/json\"); self.end_headers()\n    body = {{\"status\":\"ok\"}} if self.path==\"/health\" else {{\"data\":[{{\"id\":\"{model_id}\"}}]}}\n    self.wfile.write(json.dumps(body).encode())\nhttp.server.HTTPServer((\"127.0.0.1\", {port}), H).serve_forever()'"
        )
    }

    fn make_entry(id: &str, port: u16, model_id: &str) -> LocalModelRuntimeConfig {
        LocalModelRuntimeConfig {
            id: id.into(),
            provider: zenko_core::PROVIDER_ID_LLAMA_CPP.into(),
            label: format!("Stub {id}"),
            model_id: model_id.into(),
            base_url: format!("http://127.0.0.1:{port}/v1"),
            command: python_stub_server_cmd(port, model_id),
            working_dir: String::new(),
            env: BTreeMap::new(),
            health_path: "/health".into(),
            startup_timeout_secs: 15,
            idle_unload_secs: 0,
            stop_on_switch: true,
            kv_slot_count: None,
            min_available_ram_mib: None,
            cpu_affinity: None,
            tool_profile: zenko_core::LocalToolProfile::Auto,
            use_server_sampling: true,
            sampling: None,
            disable_thinking: false,
        }
    }

    #[tokio::test]
    async fn rejects_non_loopback_base_url() {
        let (tx, _) = tokio::sync::broadcast::channel(16);
        let sup = LocalRuntimeSupervisor::new(Client::new(), LogBuffer::new(16, tx));
        let bad = LocalModelRuntimeConfig {
            id: "remote".into(),
            provider: "custom".into(),
            label: "Remote".into(),
            model_id: "m".into(),
            base_url: "https://example.com/v1".into(),
            command: "echo hi".into(),
            working_dir: String::new(),
            env: BTreeMap::new(),
            health_path: "/health".into(),
            startup_timeout_secs: 10,
            idle_unload_secs: 0,
            stop_on_switch: true,
            kv_slot_count: None,
            min_available_ram_mib: None,
            cpu_affinity: None,
            tool_profile: zenko_core::LocalToolProfile::Auto,
            use_server_sampling: true,
            sampling: None,
            disable_thinking: false,
        };
        let err = sup.start_entry(&bad, &[bad.clone()]).await.expect_err("must reject remote");
        assert!(matches!(err, ZenkoError::PolicyDenied(_)));
    }

    #[test]
    fn meminfo_parser_and_cpu_affinity_and_slot_assignment_are_deterministic() {
        let sample = "MemTotal:       32768000 kB\nMemFree:         2048000 kB\nMemAvailable:   16384000 kB\n";
        assert_eq!(parse_proc_meminfo_available_mib(sample), Some(16_000));
        assert_eq!(parse_proc_meminfo_available_mib("MemTotal: 100 kB\n"), None);

        let mut e = make_entry("slot-test", 18080, "m");
        e.cpu_affinity = Some("0-7,16-23".into());
        assert_eq!(e.validated_cpu_affinity(), Some("0-7,16-23"));
        e.cpu_affinity = Some("0-7; rm -rf /".into());
        assert_eq!(e.validated_cpu_affinity(), None);

        let s_a = zenko_core::compute_deterministic_llama_slot("sess_alpha", 4);
        let s_b = zenko_core::compute_deterministic_llama_slot("sess_alpha", 4);
        assert_eq!(s_a, s_b);
        assert!((0..4).contains(&s_a));
        assert_eq!(zenko_core::compute_deterministic_llama_slot("sess_alpha", 1), 0);
        assert_eq!(zenko_core::compute_llama_n_keep(1500, 8192), Some(1500));
        assert_eq!(zenko_core::compute_llama_n_keep(6000, 8192), Some(3686));
    }

    #[tokio::test]
    async fn starts_switches_terminates_previous_and_stops_cleanly() {
        let port = pick_free_port();
        let (tx, _) = tokio::sync::broadcast::channel(16);
        let sup = LocalRuntimeSupervisor::new(Client::new(), LogBuffer::new(32, tx));
        let a = make_entry("model-a", port, "gguf-model-a");
        let b = make_entry("model-b", port, "gguf-model-b");
        let entries = vec![a.clone(), b.clone()];

        // 1. Start Model A
        let s1 = sup.start_entry(&a, &entries).await.expect("start A");
        assert_eq!(s1.status, LocalRuntimeStateKind::Running);
        assert!(s1.managed);
        assert_eq!(s1.active_entry_id.as_deref(), Some("model-a"));
        assert_eq!(s1.resolved_model_id.as_deref(), Some("gguf-model-a"));
        let pid_a = s1.pid.expect("pid A");

        // 2. Switch to Model B on the SAME port -> Model A process group must terminate first!
        let s2 = sup.start_entry(&b, &entries).await.expect("switch to B");
        assert_eq!(s2.status, LocalRuntimeStateKind::Running);
        assert_eq!(s2.active_entry_id.as_deref(), Some("model-b"));
        assert_eq!(s2.resolved_model_id.as_deref(), Some("gguf-model-b"));
        assert_ne!(s2.pid, Some(pid_a));

        // 3. Switching to a cloud provider auto-stops the Zenko-managed local server!
        let mut cfg = ZenkoConfig::default();
        cfg.provider.local_runtimes = entries.clone();
        let cloud_res = sup
            .ensure_for_provider_model(&cfg, "openrouter", "openai/gpt-4o")
            .await
            .expect("switch to cloud");
        assert!(cloud_res.is_none());
        let s3 = sup.snapshot(&entries);
        assert_eq!(s3.status, LocalRuntimeStateKind::Stopped);
        assert!(s3.pid.is_none());
    }
}
