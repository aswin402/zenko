use super::*;
use base64::Engine as _;
use std::path::{Path as FsPath, PathBuf};
use zenko_core::{
    VAULT_KEY_DEEPGRAM_VOICE, VAULT_KEY_GROQ_VOICE, VAULT_KEY_OPENAI, VAULT_KEY_SARVAM_VOICE,
    VAULT_KEY_VOICE_CUSTOM, VOICE_DEFAULT_LOCAL_HEALTH_URL, VOICE_DEFAULT_LOCAL_PORT,
    VOICE_EDGE_VOICES, VOICE_KOKORO_VOICES, VOICE_LOCAL_ENGINE_SUBDIR,
    VOICE_LOCAL_HEALTH_TIMEOUT_SECS, VOICE_LOCAL_LOG_FILE, VOICE_LOCAL_MODEL_CATALOG,
    VOICE_LOCAL_PID_FILE, VOICE_LOCAL_SCRIPT_NAME, VOICE_MAX_MODEL_DOWNLOAD_BYTES,
    VOICE_STT_PROVIDER_REGISTRY, VOICE_TTS_PROVIDER_REGISTRY, find_voice_local_model,
};
use zenko_providers::{
    SttRequest, TtsRequest, VoiceApiKeys, synthesize_speech, transcribe_audio,
};

fn voice_models_root(cfg: &zenko_core::ZenkoConfig) -> PathBuf {
    cfg.resolved_data_dir().join("models").join("voice")
}

fn voice_engine_root(cfg: &zenko_core::ZenkoConfig) -> PathBuf {
    cfg.resolved_data_dir().join(VOICE_LOCAL_ENGINE_SUBDIR)
}

fn dir_size_bytes(dir: &FsPath, depth: u8) -> u64 {
    if depth > 2 {
        return 0;
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in rd.flatten() {
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file() {
            total = total.saturating_add(meta.len());
        } else if meta.is_dir() {
            total = total.saturating_add(dir_size_bytes(&entry.path(), depth + 1));
        }
    }
    total
}

fn derive_local_base_url(tts_url: &str, stt_url: &str) -> String {
    let raw = match tts_url.trim().is_empty() {
        false => tts_url.trim(),
        true => stt_url.trim(),
    };
    if let Some(idx) = raw.find("/v1/") {
        return raw[..idx].trim_end_matches('/').to_string();
    }
    if let Some(rest) = raw.strip_prefix("http://").or_else(|| raw.strip_prefix("https://")) {
        let scheme = match raw.starts_with("https://") {
            true => "https://",
            false => "http://",
        };
        let host_port = rest.split('/').next().unwrap_or("");
        if !host_port.is_empty() {
            return format!("{scheme}{host_port}");
        }
    }
    VOICE_DEFAULT_LOCAL_HEALTH_URL
        .trim_end_matches("/health")
        .to_string()
}

fn extract_local_port(base_url: &str) -> u16 {
    let stripped = base_url
        .strip_prefix("http://")
        .or_else(|| base_url.strip_prefix("https://"))
        .unwrap_or(base_url);
    let authority = stripped.split('/').next().unwrap_or("");
    authority
        .rsplit_once(':')
        .and_then(|(_, p)| p.parse::<u16>().ok())
        .filter(|&p| p >= 1024)
        .unwrap_or(VOICE_DEFAULT_LOCAL_PORT)
}

fn load_voice_keys(state: &WebState) -> VoiceApiKeys {
    VoiceApiKeys {
        groq: state.runtime.vault.get(VAULT_KEY_GROQ_VOICE).ok().flatten(),
        sarvam: state.runtime.vault.get(VAULT_KEY_SARVAM_VOICE).ok().flatten(),
        deepgram: state.runtime.vault.get(VAULT_KEY_DEEPGRAM_VOICE).ok().flatten(),
        openai: state.runtime.vault.get(VAULT_KEY_OPENAI).ok().flatten(),
        custom: state.runtime.vault.get(VAULT_KEY_VOICE_CUSTOM).ok().flatten(),
    }
}

fn build_local_models_status(cfg: &zenko_core::ZenkoConfig) -> Vec<Value> {
    let root = voice_models_root(cfg);
    VOICE_LOCAL_MODEL_CATALOG
        .iter()
        .map(|m| {
            let dir = root.join(m.id);
            let file_path = dir.join(m.filename);
            let primary_meta = std::fs::metadata(&file_path).ok();
            let dir_bytes = match dir.is_dir() {
                true => dir_size_bytes(&dir, 0),
                false => 0,
            };
            let installed = primary_meta.as_ref().is_some_and(|mt| mt.len() > 0)
                || dir_bytes >= 1_000_000;
            let size_on_disk = match dir_bytes > 0 {
                true => dir_bytes,
                false => primary_meta.map(|mt| mt.len()).unwrap_or(0),
            };
            json!({
                "id": m.id,
                "kind": m.kind,
                "label": m.label,
                "repo_id": m.repo_id,
                "hf_url": m.hf_url,
                "direct_download_url": m.direct_download_url,
                "can_direct_download": !m.direct_download_url.is_empty(),
                "filename": m.filename,
                "size_label": m.size_label,
                "ram_label": m.ram_label,
                "languages": m.languages,
                "recommended_badge": m.recommended_badge,
                "notes": m.notes,
                "installed": installed,
                "size_on_disk_bytes": size_on_disk,
                "local_path": file_path.display().to_string(),
            })
        })
        .collect()
}

pub async fn api_get_voice_config(State(state): State<WebState>) -> Response {
    let cfg = state.runtime.config();
    let models = build_local_models_status(&cfg);
    Json(json!({
        "config": cfg.voice,
        "tts_providers": VOICE_TTS_PROVIDER_REGISTRY,
        "stt_providers": VOICE_STT_PROVIDER_REGISTRY,
        "edge_voices": VOICE_EDGE_VOICES,
        "kokoro_voices": VOICE_KOKORO_VOICES,
        "local_models": models,
        "models_dir": voice_models_root(&cfg).display().to_string(),
        "keys": {
            "groq": state.runtime.vault.has(VAULT_KEY_GROQ_VOICE).unwrap_or(false),
            "sarvam": state.runtime.vault.has(VAULT_KEY_SARVAM_VOICE).unwrap_or(false),
            "deepgram": state.runtime.vault.has(VAULT_KEY_DEEPGRAM_VOICE).unwrap_or(false),
            "openai": state.runtime.vault.has(VAULT_KEY_OPENAI).unwrap_or(false),
            "custom": state.runtime.vault.has(VAULT_KEY_VOICE_CUSTOM).unwrap_or(false),
        },
    }))
    .into_response()
}

#[derive(Deserialize, Default)]
pub struct VoiceConfigPatch {
    pub tts_provider: Option<String>,
    pub tts_voice_en: Option<String>,
    pub tts_voice_ta: Option<String>,
    pub tts_auto_detect_tamil: Option<bool>,
    pub tts_rate: Option<f32>,
    pub tts_local_url: Option<String>,
    pub tts_model: Option<String>,
    pub stt_provider: Option<String>,
    pub stt_language: Option<String>,
    pub stt_model: Option<String>,
    pub stt_local_url: Option<String>,
    pub auto_send_after_dictation: Option<bool>,
    pub active_local_tts_model: Option<String>,
    pub active_local_stt_model: Option<String>,
    pub groq_api_key: Option<String>,
    pub sarvam_api_key: Option<String>,
    pub deepgram_api_key: Option<String>,
    pub custom_api_key: Option<String>,
}

pub async fn api_update_voice_config(
    State(state): State<WebState>,
    Json(patch): Json<VoiceConfigPatch>,
) -> Response {
    for (slot, val) in [
        (VAULT_KEY_GROQ_VOICE, patch.groq_api_key.as_deref()),
        (VAULT_KEY_SARVAM_VOICE, patch.sarvam_api_key.as_deref()),
        (VAULT_KEY_DEEPGRAM_VOICE, patch.deepgram_api_key.as_deref()),
        (VAULT_KEY_VOICE_CUSTOM, patch.custom_api_key.as_deref()),
    ] {
        if let Some(raw) = val {
            let trimmed = raw.trim();
            if !trimmed.is_empty()
                && let Err(e) = state.runtime.vault.set(slot, trimmed)
            {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("vault write failed for {slot}: {e}") })),
                )
                    .into_response();
            }
        }
    }

    let updated = state.runtime.update_config(|cfg| {
        if let Some(v) = patch.tts_provider.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            cfg.voice.tts_provider = v.to_string();
        }
        if let Some(v) = patch.tts_voice_en.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            cfg.voice.tts_voice_en = v.to_string();
        }
        if let Some(v) = patch.tts_voice_ta.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            cfg.voice.tts_voice_ta = v.to_string();
        }
        if let Some(v) = patch.tts_auto_detect_tamil {
            cfg.voice.tts_auto_detect_tamil = v;
        }
        if let Some(v) = patch.tts_rate {
            cfg.voice.tts_rate = v.clamp(0.5, 2.0);
        }
        if let Some(v) = patch.tts_local_url.as_deref().map(str::trim) {
            cfg.voice.tts_local_url = v.to_string();
        }
        if let Some(v) = patch.tts_model.as_deref().map(str::trim) {
            cfg.voice.tts_model = v.to_string();
        }
        if let Some(v) = patch.stt_provider.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            cfg.voice.stt_provider = v.to_string();
        }
        if let Some(v) = patch.stt_language.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            cfg.voice.stt_language = v.to_string();
        }
        if let Some(v) = patch.stt_model.as_deref().map(str::trim) {
            cfg.voice.stt_model = v.to_string();
        }
        if let Some(v) = patch.stt_local_url.as_deref().map(str::trim) {
            cfg.voice.stt_local_url = v.to_string();
        }
        if let Some(v) = patch.auto_send_after_dictation {
            cfg.voice.auto_send_after_dictation = v;
        }
        if let Some(v) = patch.active_local_tts_model.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            cfg.voice.active_local_tts_model = v.to_string();
        }
        if let Some(v) = patch.active_local_stt_model.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            cfg.voice.active_local_stt_model = v.to_string();
        }
    });

    match updated {
        Ok(cfg) => Json(json!({
            "ok": true,
            "config": cfg.voice,
            "keys": {
                "groq": state.runtime.vault.has(VAULT_KEY_GROQ_VOICE).unwrap_or(false),
                "sarvam": state.runtime.vault.has(VAULT_KEY_SARVAM_VOICE).unwrap_or(false),
                "deepgram": state.runtime.vault.has(VAULT_KEY_DEEPGRAM_VOICE).unwrap_or(false),
                "openai": state.runtime.vault.has(VAULT_KEY_OPENAI).unwrap_or(false),
                "custom": state.runtime.vault.has(VAULT_KEY_VOICE_CUSTOM).unwrap_or(false),
            },
        }))
        .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct VoiceTtsReq {
    pub text: String,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub voice: Option<String>,
    #[serde(default)]
    pub rate: Option<f32>,
}

pub async fn api_voice_tts(
    State(state): State<WebState>,
    Json(req): Json<VoiceTtsReq>,
) -> Response {
    let cfg = state.runtime.config();
    let keys = load_voice_keys(&state);
    let tts_req = TtsRequest {
        text: req.text,
        provider_override: req.provider,
        voice_override: req.voice,
        rate_override: req.rate,
    };
    match synthesize_speech(&cfg.voice, &keys, &tts_req).await {
        Ok(audio) => axum::response::Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, audio.mime_type)
            .header("X-Zenko-Voice-Provider", audio.provider)
            .header("X-Zenko-Voice-Name", audio.voice)
            .header(header::CACHE_CONTROL, "no-store")
            .body(axum::body::Body::from(audio.bytes))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct VoiceSttReq {
    pub audio_base64: String,
    #[serde(default = "default_audio_mime")]
    pub mime_type: String,
    #[serde(default = "default_audio_filename")]
    pub filename: String,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
}

fn default_audio_mime() -> String { "audio/webm".into() }
fn default_audio_filename() -> String { "dictation.webm".into() }

pub async fn api_voice_stt(
    State(state): State<WebState>,
    Json(req): Json<VoiceSttReq>,
) -> Response {
    let started = std::time::Instant::now();
    let cleaned = match req.audio_base64.trim().strip_prefix("data:") {
        Some(rest) => match rest.find(";base64,") {
            Some(pos) => &rest[(pos + ";base64,".len())..],
            None => req.audio_base64.trim(),
        },
        None => req.audio_base64.trim(),
    };
    let audio_bytes = match base64::engine::general_purpose::STANDARD.decode(cleaned) {
        Ok(b) => b,
        Err(e) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("invalid audio base64: {e}") })),
            )
                .into_response();
        }
    };
    let cfg = state.runtime.config();
    let keys = load_voice_keys(&state);
    let stt_req = SttRequest {
        audio_bytes,
        mime_type: req.mime_type,
        filename: req.filename,
        provider_override: req.provider,
        language_override: req.language,
    };
    match transcribe_audio(&cfg.voice, &keys, &stt_req).await {
        Ok(res) => Json(json!({
            "text": res.text,
            "provider": res.provider,
            "language": res.language,
            "latency_ms": started.elapsed().as_millis() as u64,
        }))
        .into_response(),
        Err(e) => (
            StatusCode::BAD_GATEWAY,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

pub async fn api_download_voice_model(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    let Some(model) = find_voice_local_model(&id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("unknown voice model `{id}`") })),
        )
            .into_response();
    };
    if model.direct_download_url.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "This model is a multi-file Hugging Face repository — open the Hugging Face link to download its full bundle.",
                "hf_url": model.hf_url,
            })),
        )
            .into_response();
    }

    let cfg = state.runtime.config();
    let dest_dir = voice_models_root(&cfg).join(model.id);
    if let Err(e) = tokio::fs::create_dir_all(&dest_dir).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to create model directory: {e}") })),
        )
            .into_response();
    }
    let tmp_path = dest_dir.join(format!("{}.part", model.filename));
    let final_path = dest_dir.join(model.filename);

    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(300))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("download client init failed: {e}") })),
            )
                .into_response();
        }
    };

    let resp = match client.get(model.direct_download_url).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": format!("Hugging Face returned HTTP {}", r.status()) })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(json!({ "error": format!("download failed: {e}") })),
            )
                .into_response();
        }
    };

    if let Some(len) = resp.content_length()
        && len > VOICE_MAX_MODEL_DOWNLOAD_BYTES
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "model file exceeds maximum allowed download size" })),
        )
            .into_response();
    }

    let mut file = match tokio::fs::File::create(&tmp_path).await {
        Ok(f) => f,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("failed to create file: {e}") })),
            )
                .into_response();
        }
    };
    let mut stream = resp.bytes_stream();
    let mut written = 0u64;
    use futures_util::StreamExt as _;
    use tokio::io::AsyncWriteExt as _;
    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(bytes) => {
                written = written.saturating_add(bytes.len() as u64);
                if written > VOICE_MAX_MODEL_DOWNLOAD_BYTES {
                    let _ = tokio::fs::remove_file(&tmp_path).await;
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({ "error": "download exceeded size cap" })),
                    )
                        .into_response();
                }
                if let Err(e) = file.write_all(&bytes).await {
                    let _ = tokio::fs::remove_file(&tmp_path).await;
                    return (
                        StatusCode::INTERNAL_SERVER_ERROR,
                        Json(json!({ "error": format!("disk write error: {e}") })),
                    )
                        .into_response();
                }
            }
            Err(e) => {
                let _ = tokio::fs::remove_file(&tmp_path).await;
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({ "error": format!("stream interrupted: {e}") })),
                )
                    .into_response();
            }
        }
    }
    let _ = file.flush().await;
    drop(file);
    if let Err(e) = tokio::fs::rename(&tmp_path, &final_path).await {
        let _ = tokio::fs::remove_file(&tmp_path).await;
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("failed to finalize model file: {e}") })),
        )
            .into_response();
    }

    Json(json!({
        "ok": true,
        "id": model.id,
        "local_path": final_path.display().to_string(),
        "size_bytes": written,
        "local_models": build_local_models_status(&cfg),
    }))
    .into_response()
}

pub async fn api_delete_voice_model(
    State(state): State<WebState>,
    Path(id): Path<String>,
) -> Response {
    let Some(model) = find_voice_local_model(&id) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("unknown voice model `{id}`") })),
        )
            .into_response();
    };
    let cfg = state.runtime.config();
    let dir = voice_models_root(&cfg).join(model.id);
    if dir.exists() {
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
    Json(json!({
        "ok": true,
        "id": model.id,
        "local_models": build_local_models_status(&cfg),
    }))
    .into_response()
}

async fn probe_local_voice_status(cfg: &zenko_core::ZenkoConfig) -> Value {
    let engine_dir = voice_engine_root(cfg);
    let venv_py = engine_dir.join(".venv").join("bin").join("python");
    let script_path = engine_dir.join(VOICE_LOCAL_SCRIPT_NAME);
    let engine_installed = venv_py.is_file() && script_path.is_file();
    let base_url = derive_local_base_url(&cfg.voice.tts_local_url, &cfg.voice.stt_local_url);
    let health_url = format!("{base_url}/health");

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(VOICE_LOCAL_HEALTH_TIMEOUT_SECS))
        .build();

    let (online, health, error) = match client {
        Ok(c) => match c.get(&health_url).send().await {
            Ok(resp) if resp.status().is_success() => match resp.json::<Value>().await {
                Ok(val) => (true, Some(val), None),
                Err(e) => (false, None, Some(format!("invalid health json: {e}"))),
            },
            Ok(resp) => (
                false,
                None,
                Some(format!("local voice server HTTP {}", resp.status())),
            ),
            Err(e) => (false, None, Some(e.to_string())),
        },
        Err(e) => (false, None, Some(e.to_string())),
    };

    json!({
        "online": online,
        "engine_installed": engine_installed,
        "base_url": base_url,
        "engine_dir": engine_dir.display().to_string(),
        "health": health,
        "error": error,
    })
}

pub async fn api_voice_local_status(State(state): State<WebState>) -> Response {
    let cfg = state.runtime.config();
    Json(probe_local_voice_status(&cfg).await).into_response()
}

#[derive(Deserialize)]
pub struct VoiceLocalControlReq {
    pub action: String,
}

pub async fn api_voice_local_control(
    State(state): State<WebState>,
    Json(req): Json<VoiceLocalControlReq>,
) -> Response {
    let cfg = state.runtime.config();
    let engine_dir = voice_engine_root(&cfg);
    let base_url = derive_local_base_url(&cfg.voice.tts_local_url, &cfg.voice.stt_local_url);

    match req.action.trim() {
        "unload" => {
            let unload_url = format!("{base_url}/v1/unload");
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(5))
                .build();
            match client {
                Ok(c) => match c.post(&unload_url).send().await {
                    Ok(resp) if resp.status().is_success() => {
                        let body = resp.json::<Value>().await.unwrap_or_else(|_| json!({ "ok": true }));
                        let status = probe_local_voice_status(&cfg).await;
                        Json(json!({ "ok": true, "result": body, "status": status })).into_response()
                    }
                    Ok(resp) => (
                        StatusCode::BAD_GATEWAY,
                        Json(json!({ "error": format!("unload returned HTTP {}", resp.status()) })),
                    )
                        .into_response(),
                    Err(e) => (
                        StatusCode::BAD_GATEWAY,
                        Json(json!({ "error": format!("local voice engine unreachable: {e}") })),
                    )
                        .into_response(),
                },
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response(),
            }
        }
        "stop" => {
            let _ = tokio::process::Command::new("systemctl")
                .args(["--user", "stop", "zenko-voice.service"])
                .status()
                .await;
            let pid_path = engine_dir.join(VOICE_LOCAL_PID_FILE);
            if let Ok(raw) = std::fs::read_to_string(&pid_path)
                && let Ok(pid) = raw.trim().parse::<u32>()
            {
                let _ = tokio::process::Command::new("kill")
                    .arg("-TERM")
                    .arg(pid.to_string())
                    .status()
                    .await;
                let _ = std::fs::remove_file(&pid_path);
            }
            tokio::time::sleep(Duration::from_millis(350)).await;
            let status = probe_local_voice_status(&cfg).await;
            Json(json!({ "ok": true, "status": status })).into_response()
        }
        "start" => {
            let current = probe_local_voice_status(&cfg).await;
            if current.get("online").and_then(Value::as_bool).unwrap_or(false) {
                return Json(json!({ "ok": true, "already_running": true, "status": current }))
                    .into_response();
            }
            let venv_py = engine_dir.join(".venv").join("bin").join("python");
            let script_path = engine_dir.join(VOICE_LOCAL_SCRIPT_NAME);
            if !venv_py.is_file() || !script_path.is_file() {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({
                        "error": "Local voice engine not installed yet. Run `./scripts/install_local_voice.sh` first.",
                        "status": current,
                    })),
                )
                    .into_response();
            }

            let systemd_started = tokio::process::Command::new("systemctl")
                .args(["--user", "start", "zenko-voice.service"])
                .status()
                .await
                .is_ok_and(|s| s.success());
            if systemd_started {
                for _ in 0..16 {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                    let st = probe_local_voice_status(&cfg).await;
                    if st.get("online").and_then(Value::as_bool).unwrap_or(false) {
                        return Json(json!({ "ok": true, "managed_by": "systemd", "status": st }))
                            .into_response();
                    }
                }
            }

            let logs_dir = cfg.resolved_data_dir().join("logs");
            let _ = std::fs::create_dir_all(&logs_dir);
            let log_file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(logs_dir.join(VOICE_LOCAL_LOG_FILE));
            let port = extract_local_port(&base_url);
            let models_dir = voice_models_root(&cfg);

            let mut cmd = std::process::Command::new(&venv_py);
            cmd.arg(&script_path)
                .arg("--host")
                .arg("127.0.0.1")
                .arg("--port")
                .arg(port.to_string())
                .arg("--models-dir")
                .arg(&models_dir)
                .stdin(std::process::Stdio::null());
            if let Ok(lf) = log_file
                && let Ok(lf_err) = lf.try_clone()
            {
                cmd.stdout(std::process::Stdio::from(lf))
                    .stderr(std::process::Stdio::from(lf_err));
            } else {
                cmd.stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null());
            }

            match cmd.spawn() {
                Ok(child) => {
                    let _ = std::fs::write(
                        engine_dir.join(VOICE_LOCAL_PID_FILE),
                        child.id().to_string(),
                    );
                    for _ in 0..16 {
                        tokio::time::sleep(Duration::from_millis(250)).await;
                        let st = probe_local_voice_status(&cfg).await;
                        if st.get("online").and_then(Value::as_bool).unwrap_or(false) {
                            return Json(json!({ "ok": true, "pid": child.id(), "status": st }))
                                .into_response();
                        }
                    }
                    let st = probe_local_voice_status(&cfg).await;
                    Json(json!({ "ok": true, "pid": child.id(), "status": st })).into_response()
                }
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("failed to launch local voice engine: {e}") })),
                )
                    .into_response(),
            }
        }
        other => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("unsupported action `{other}` (use start|stop|unload)") })),
        )
            .into_response(),
    }
}
