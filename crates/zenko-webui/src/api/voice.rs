use super::*;
use base64::Engine as _;
use std::path::PathBuf;
use zenko_core::{
    VAULT_KEY_DEEPGRAM_VOICE, VAULT_KEY_GROQ_VOICE, VAULT_KEY_OPENAI, VAULT_KEY_SARVAM_VOICE,
    VAULT_KEY_VOICE_CUSTOM, VOICE_EDGE_VOICES, VOICE_LOCAL_MODEL_CATALOG,
    VOICE_MAX_MODEL_DOWNLOAD_BYTES, VOICE_STT_PROVIDER_REGISTRY, VOICE_TTS_PROVIDER_REGISTRY,
    find_voice_local_model,
};
use zenko_providers::{
    SttRequest, TtsRequest, VoiceApiKeys, synthesize_speech, transcribe_audio,
};

fn voice_models_root(cfg: &zenko_core::ZenkoConfig) -> PathBuf {
    cfg.resolved_data_dir().join("models").join("voice")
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
            let meta = std::fs::metadata(&file_path).ok();
            let installed = meta.as_ref().is_some_and(|mt| mt.len() > 0);
            let size_on_disk = meta.map(|mt| mt.len()).unwrap_or(0);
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
