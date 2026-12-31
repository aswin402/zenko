use super::*;
use zenko_core::{
    LOCAL_RUNTIME_DEFAULT_HEALTH_PATH, LOCAL_RUNTIME_DEFAULT_IDLE_UNLOAD_SECS,
    LOCAL_RUNTIME_DEFAULT_STARTUP_TIMEOUT_SECS, LOCAL_RUNTIME_MAX_COMMAND_BYTES,
    LOCAL_RUNTIME_MAX_ENTRIES, LOCAL_RUNTIME_MAX_STARTUP_TIMEOUT_SECS,
    LOCAL_RUNTIME_MIN_STARTUP_TIMEOUT_SECS, LocalModelRuntimeConfig, is_loopback_http_url,
    sanitize_local_runtime_id,
};

// ─── Local Model Runtime Supervisor API (Human-Only Settings Surface) ─────────

pub async fn api_get_local_runtimes(State(state): State<WebState>) -> Response {
    let cfg = state.runtime.config();
    Json(
        state
            .runtime
            .local_runtimes
            .snapshot(&cfg.provider.local_runtimes),
    )
    .into_response()
}

#[derive(Deserialize)]
pub struct UpsertLocalRuntimeReq {
    #[serde(default)]
    id: Option<String>,
    provider: String,
    label: String,
    command: String,
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    model_id: Option<String>,
    #[serde(default)]
    working_dir: Option<String>,
    #[serde(default)]
    health_path: Option<String>,
    #[serde(default)]
    startup_timeout_secs: Option<u64>,
    #[serde(default)]
    idle_unload_secs: Option<u64>,
    #[serde(default)]
    stop_on_switch: Option<bool>,
    #[serde(default)]
    kv_slot_count: Option<u16>,
    #[serde(default)]
    min_available_ram_mib: Option<u64>,
    #[serde(default)]
    cpu_affinity: Option<String>,
    #[serde(default)]
    env: Option<std::collections::BTreeMap<String, String>>,
    #[serde(default)]
    activate: bool,
}

fn normalize_health_path(raw: Option<&str>) -> String {
    let trimmed = raw
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(LOCAL_RUNTIME_DEFAULT_HEALTH_PATH);
    match trimmed.starts_with('/') {
        true => trimmed.to_string(),
        false => format!("/{trimmed}"),
    }
}

pub async fn api_upsert_local_runtime(
    State(state): State<WebState>,
    Json(req): Json<UpsertLocalRuntimeReq>,
) -> Response {
    let desc = find_provider(&req.provider);
    if !desc.is_local_free && desc.id != "custom" {
        return ApiError::bad_request(format!(
            "Local runtime launchers are only supported for local/custom providers (got `{}`)",
            desc.id
        ))
        .into_response();
    }

    let label = req.label.trim().to_string();
    if label.is_empty() || label.len() > 120 {
        return ApiError::bad_request("Launcher label must be between 1 and 120 characters")
            .into_response();
    }

    let command = req.command.trim().to_string();
    if command.is_empty() || command.len() > LOCAL_RUNTIME_MAX_COMMAND_BYTES {
        return ApiError::bad_request(format!(
            "Start command/script must be 1..={LOCAL_RUNTIME_MAX_COMMAND_BYTES} bytes"
        ))
        .into_response();
    }

    let base_url = req
        .base_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(desc.default_base_url)
        .to_string();
    if !is_loopback_http_url(&base_url) {
        return ApiError::bad_request(
            "Local launcher base_url must target http://127.0.0.1, http://localhost, or http://[::1]",
        )
        .into_response();
    }

    let raw_id_seed = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(label.as_str());
    let entry_id = sanitize_local_runtime_id(raw_id_seed);
    let startup_timeout_secs = req
        .startup_timeout_secs
        .unwrap_or(LOCAL_RUNTIME_DEFAULT_STARTUP_TIMEOUT_SECS)
        .clamp(
            LOCAL_RUNTIME_MIN_STARTUP_TIMEOUT_SECS,
            LOCAL_RUNTIME_MAX_STARTUP_TIMEOUT_SECS,
        );
    let idle_unload_secs = req
        .idle_unload_secs
        .unwrap_or(LOCAL_RUNTIME_DEFAULT_IDLE_UNLOAD_SECS);
    let stop_on_switch = req.stop_on_switch.unwrap_or(true);
    let env: std::collections::BTreeMap<String, String> = req
        .env
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, v)| {
            let kt = k.trim();
            match !kt.is_empty() && kt.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                true => Some((kt.to_string(), v)),
                false => None,
            }
        })
        .collect();

    let entry = LocalModelRuntimeConfig {
        id: entry_id.clone(),
        provider: desc.id.to_string(),
        label,
        model_id: req
            .model_id
            .as_deref()
            .map(str::trim)
            .unwrap_or_default()
            .to_string(),
        base_url,
        command,
        working_dir: req
            .working_dir
            .as_deref()
            .map(str::trim)
            .unwrap_or_default()
            .to_string(),
        health_path: normalize_health_path(req.health_path.as_deref()),
        startup_timeout_secs,
        idle_unload_secs,
        stop_on_switch,
        kv_slot_count: req.kv_slot_count,
        min_available_ram_mib: req.min_available_ram_mib,
        cpu_affinity: req
            .cpu_affinity
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from),
        tool_profile: zenko_core::LocalToolProfile::Auto,
        use_server_sampling: true,
        sampling: None,
        disable_thinking: false,
        env,
    };

    let existing_cfg = state.runtime.config();
    let is_update = existing_cfg
        .provider
        .local_runtimes
        .iter()
        .any(|e| e.id.eq_ignore_ascii_case(&entry_id));
    if !is_update && existing_cfg.provider.local_runtimes.len() >= LOCAL_RUNTIME_MAX_ENTRIES {
        return ApiError::bad_request(format!(
            "Maximum of {LOCAL_RUNTIME_MAX_ENTRIES} local launchers reached"
        ))
        .into_response();
    }

    let entry_clone = entry.clone();
    let activate = req.activate;
    let updated_cfg = match state.runtime.update_config(|c| {
        if let Some(slot) = c
            .provider
            .local_runtimes
            .iter_mut()
            .find(|e| e.id.eq_ignore_ascii_case(&entry_clone.id))
        {
            *slot = entry_clone.clone();
        } else {
            c.provider.local_runtimes.push(entry_clone.clone());
        }
        if activate {
            c.provider.switch_provider(
                &entry_clone.provider,
                Some(&entry_clone.base_url),
                Some(entry_clone.effective_model_id()),
                true,
            );
        }
    }) {
        Ok(cfg) => cfg,
        Err(e) => return ApiError::from(e).into_response(),
    };

    let runtime_snap = match activate {
        true => match state.runtime.sync_active_local_runtime().await {
            Ok(snap) => snap,
            Err(e) => {
                let snap = state
                    .runtime
                    .local_runtimes
                    .snapshot(&updated_cfg.provider.local_runtimes);
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({
                        "error": e.to_string(),
                        "entry": entry,
                        "runtime": snap,
                        "config": updated_cfg,
                    })),
                )
                    .into_response();
            }
        },
        false => state
            .runtime
            .local_runtimes
            .snapshot(&updated_cfg.provider.local_runtimes),
    };

    let final_cfg = state.runtime.config();
    let models = state
        .runtime
        .list_models_for(&entry.provider, Some(&entry.base_url), false)
        .await
        .unwrap_or_default();

    Json(json!({
        "ok": true,
        "entry": entry,
        "runtime": runtime_snap,
        "config": final_cfg,
        "models": models,
    }))
    .into_response()
}

pub async fn api_delete_local_runtime(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    let cfg = state.runtime.config();
    let _ = state
        .runtime
        .local_runtimes
        .stop_if_entry(&id, &cfg.provider.local_runtimes)
        .await;

    let mut removed = false;
    let updated_cfg = match state.runtime.update_config(|c| {
        let before = c.provider.local_runtimes.len();
        c.provider
            .local_runtimes
            .retain(|e| !e.id.eq_ignore_ascii_case(id.trim()));
        removed = c.provider.local_runtimes.len() < before;
    }) {
        Ok(c) => c,
        Err(e) => return ApiError::from(e).into_response(),
    };

    let snap = state
        .runtime
        .local_runtimes
        .snapshot(&updated_cfg.provider.local_runtimes);

    Json(json!({
        "ok": true,
        "deleted": removed,
        "runtime": snap,
        "config": updated_cfg,
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
pub struct StartLocalRuntimeReq {
    #[serde(default = "default_activate_true")]
    activate: bool,
}

fn default_activate_true() -> bool {
    true
}

pub async fn api_start_local_runtime(
    State(state): State<WebState>,
    Path(id): Path<String>,
    body: Option<Json<StartLocalRuntimeReq>>,
) -> Response {
    let activate = body.map(|b| b.activate).unwrap_or(true);
    let cfg = state.runtime.config();
    let Some(entry) = cfg.provider.find_local_runtime_by_id(&id).cloned() else {
        return ApiError::not_found(format!("Local launcher `{id}` not found")).into_response();
    };

    let snap = match state
        .runtime
        .local_runtimes
        .start_entry(&entry, &cfg.provider.local_runtimes)
        .await
    {
        Ok(s) => s,
        Err(e) => {
            let failed_snap = state
                .runtime
                .local_runtimes
                .snapshot(&cfg.provider.local_runtimes);
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({
                    "error": e.to_string(),
                    "runtime": failed_snap,
                })),
            )
                .into_response();
        }
    };

    let updated_cfg = match activate {
        true => {
            let target_model = snap
                .resolved_model_id
                .as_deref()
                .unwrap_or_else(|| entry.effective_model_id())
                .to_string();
            match state.runtime.update_config(|c| {
                c.provider.switch_provider(
                    &entry.provider,
                    Some(&entry.base_url),
                    Some(&target_model),
                    true,
                );
            }) {
                Ok(c) => {
                    let _ = state.runtime.store.clear_session_model_overrides(None);
                    c
                }
                Err(e) => return ApiError::from(e).into_response(),
            }
        }
        false => state.runtime.config(),
    };

    let models = state
        .runtime
        .list_models_for(&entry.provider, Some(&entry.base_url), true)
        .await
        .unwrap_or_default();

    Json(json!({
        "ok": true,
        "runtime": snap,
        "config": updated_cfg,
        "models": models,
    }))
    .into_response()
}

pub async fn api_stop_local_runtime(State(state): State<WebState>) -> Response {
    let cfg = state.runtime.config();
    match state
        .runtime
        .local_runtimes
        .stop_active(&cfg.provider.local_runtimes)
        .await
    {
        Ok(snap) => Json(json!({
            "ok": true,
            "runtime": snap,
        }))
        .into_response(),
        Err(e) => ApiError::from(e).into_response(),
    }
}
