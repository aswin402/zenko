use super::*;
use base64::Engine as _;
use futures_util::StreamExt as _;
use std::path::{Path as FsPath, PathBuf};
use tokio::io::AsyncWriteExt as _;
use zenko_core::{
    VAULT_KEY_CARTESIA_VOICE, VAULT_KEY_DEEPGRAM_VOICE, VAULT_KEY_ELEVENLABS_VOICE,
    VAULT_KEY_GEMINI_VOICE, VAULT_KEY_GROQ_VOICE, VAULT_KEY_OPENAI, VAULT_KEY_SARVAM_VOICE,
    VAULT_KEY_VOICE_CUSTOM, VOICE_EDGE_VOICES, VOICE_INPUT_MODE_REGISTRY, VOICE_KOKORO_VOICES,
    VOICE_LOCAL_MODEL_CATALOG, VOICE_MAX_MODEL_DOWNLOAD_BYTES, VOICE_STT_LIVE_PROFILES,
    VOICE_STT_PROVIDER_REGISTRY, VOICE_TTS_PLAYBACK_PROFILES, VOICE_TTS_PROVIDER_REGISTRY,
    VOICE_TTS_STREAM_CONTENT_TYPE, find_voice_local_model, normalize_voice_input_mode,
};
use zenko_providers::{
    SttRequest, TtsRequest, VoiceApiKeys, is_local_voice_model_installed, native_voice_status,
    strip_markdown_for_speech, synthesize_native_tts_stream, synthesize_speech, transcribe_audio,
    unload_native_voice_models,
};

pub(super) fn voice_models_root(cfg: &zenko_core::ZenkoConfig) -> PathBuf {
    cfg.resolved_data_dir().join("models").join("voice")
}

pub(super) fn load_voice_keys(state: &WebState) -> VoiceApiKeys {
    VoiceApiKeys {
        groq: state.runtime.vault.get(VAULT_KEY_GROQ_VOICE).ok().flatten(),
        gemini: state.runtime.vault.get(VAULT_KEY_GEMINI_VOICE).ok().flatten(),
        cartesia: state.runtime.vault.get(VAULT_KEY_CARTESIA_VOICE).ok().flatten(),
        elevenlabs: state.runtime.vault.get(VAULT_KEY_ELEVENLABS_VOICE).ok().flatten(),
        sarvam: state.runtime.vault.get(VAULT_KEY_SARVAM_VOICE).ok().flatten(),
        deepgram: state.runtime.vault.get(VAULT_KEY_DEEPGRAM_VOICE).ok().flatten(),
        openai: state.runtime.vault.get(VAULT_KEY_OPENAI).ok().flatten(),
        custom: state.runtime.vault.get(VAULT_KEY_VOICE_CUSTOM).ok().flatten(),
    }
}

fn dir_size_bytes(dir: &FsPath, depth: u8) -> u64 {
    if depth > 3 {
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

fn build_local_models_status(cfg: &zenko_core::ZenkoConfig) -> Vec<Value> {
    let root = voice_models_root(cfg);
    VOICE_LOCAL_MODEL_CATALOG
        .iter()
        .map(|m| {
            let dir = root.join(m.id);
            let installed = is_local_voice_model_installed(&root, m.id);
            let size_on_disk = match dir.is_dir() {
                true => dir_size_bytes(&dir, 0),
                false => 0,
            };
            json!({
                "id": m.id,
                "kind": m.kind,
                "engine": m.engine,
                "quant": m.quant,
                "label": m.label,
                "repo_id": m.repo_id,
                "hf_url": m.hf_url,
                "file_count": m.files.len(),
                "can_direct_download": !m.files.is_empty(),
                "size_label": m.size_label,
                "ram_label": m.ram_label,
                "languages": m.languages,
                "default_voice": m.default_voice,
                "voices": m.voices,
                "supports_streaming": m.supports_streaming,
                "recommended_badge": m.recommended_badge,
                "notes": m.notes,
                "installed": installed,
                "size_on_disk_bytes": size_on_disk,
                "local_path": dir.display().to_string(),
            })
        })
        .collect()
}

fn current_native_status(cfg: &zenko_core::ZenkoConfig) -> Value {
    let root = voice_models_root(cfg);
    let mut status = native_voice_status(
        &root,
        &cfg.voice.active_local_tts_model,
        &cfg.voice.active_local_stt_model,
    );
    status.idle_unload_secs = cfg.voice.tts_idle_unload_secs;
    json!(status)
}

fn voice_keys_snapshot(state: &WebState) -> (Value, Value) {
    let slots = [
        ("groq", VAULT_KEY_GROQ_VOICE),
        ("gemini", VAULT_KEY_GEMINI_VOICE),
        ("cartesia", VAULT_KEY_CARTESIA_VOICE),
        ("elevenlabs", VAULT_KEY_ELEVENLABS_VOICE),
        ("sarvam", VAULT_KEY_SARVAM_VOICE),
        ("deepgram", VAULT_KEY_DEEPGRAM_VOICE),
        ("openai", VAULT_KEY_OPENAI),
        ("custom", VAULT_KEY_VOICE_CUSTOM),
    ];
    let mut has_map = serde_json::Map::new();
    let mut preview_map = serde_json::Map::new();
    for (name, slot) in slots {
        let has = state.runtime.vault.has(slot).unwrap_or(false);
        has_map.insert(name.into(), Value::Bool(has));
        if has && let Some(preview) = state.runtime.vault.masked_preview(slot) {
            preview_map.insert(name.into(), Value::String(preview));
        }
    }
    (Value::Object(has_map), Value::Object(preview_map))
}

fn normalize_tts_provider_id(raw: &str) -> String {
    match raw.trim() {
        "" | "browser" => "edge_tts".into(),
        other => other.into(),
    }
}

pub async fn api_get_voice_config(State(state): State<WebState>) -> Response {
    let mut cfg = state.runtime.config();
    cfg.voice.tts_provider = normalize_tts_provider_id(&cfg.voice.tts_provider);
    cfg.voice.stt_input_mode = normalize_voice_input_mode(&cfg.voice.stt_input_mode).to_string();
    let (keys, key_previews) = voice_keys_snapshot(&state);
    Json(json!({
        "config": cfg.voice,
        "tts_providers": VOICE_TTS_PROVIDER_REGISTRY,
        "tts_playback_profiles": VOICE_TTS_PLAYBACK_PROFILES,
        "stt_providers": VOICE_STT_PROVIDER_REGISTRY,
        "stt_live_profiles": VOICE_STT_LIVE_PROFILES,
        "input_modes": VOICE_INPUT_MODE_REGISTRY,
        "edge_voices": VOICE_EDGE_VOICES,
        "kokoro_voices": VOICE_KOKORO_VOICES,
        "local_models": build_local_models_status(&cfg),
        "native_status": current_native_status(&cfg),
        "models_dir": voice_models_root(&cfg).display().to_string(),
        "keys": keys,
        "key_previews": key_previews,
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
    pub stt_input_mode: Option<String>,
    pub stt_clean_fillers: Option<bool>,
    pub auto_send_after_dictation: Option<bool>,
    pub active_local_tts_model: Option<String>,
    pub active_local_stt_model: Option<String>,
    pub tts_idle_unload_secs: Option<u64>,
    pub stt_idle_unload_secs: Option<u64>,
    pub groq_api_key: Option<String>,
    pub gemini_api_key: Option<String>,
    pub cartesia_api_key: Option<String>,
    pub elevenlabs_api_key: Option<String>,
    pub sarvam_api_key: Option<String>,
    pub deepgram_api_key: Option<String>,
    pub openai_api_key: Option<String>,
    pub custom_api_key: Option<String>,
    pub clear_key_slot: Option<String>,
}

pub async fn api_update_voice_config(
    State(state): State<WebState>,
    Json(patch): Json<VoiceConfigPatch>,
) -> Response {
    if let Some(clear_name) = patch.clear_key_slot.as_deref().map(str::trim) {
        let clear_slot = match clear_name {
            "groq" => Some(VAULT_KEY_GROQ_VOICE),
            "gemini" => Some(VAULT_KEY_GEMINI_VOICE),
            "cartesia" => Some(VAULT_KEY_CARTESIA_VOICE),
            "elevenlabs" => Some(VAULT_KEY_ELEVENLABS_VOICE),
            "sarvam" => Some(VAULT_KEY_SARVAM_VOICE),
            "deepgram" => Some(VAULT_KEY_DEEPGRAM_VOICE),
            "openai" => Some(VAULT_KEY_OPENAI),
            "custom" => Some(VAULT_KEY_VOICE_CUSTOM),
            _ => None,
        };
        if let Some(slot) = clear_slot
            && let Err(e) = state.runtime.vault.remove(slot)
        {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("vault remove failed for {slot}: {e}") })),
            )
                .into_response();
        }
    }

    for (slot, val) in [
        (VAULT_KEY_GROQ_VOICE, patch.groq_api_key.as_deref()),
        (VAULT_KEY_GEMINI_VOICE, patch.gemini_api_key.as_deref()),
        (VAULT_KEY_CARTESIA_VOICE, patch.cartesia_api_key.as_deref()),
        (VAULT_KEY_ELEVENLABS_VOICE, patch.elevenlabs_api_key.as_deref()),
        (VAULT_KEY_SARVAM_VOICE, patch.sarvam_api_key.as_deref()),
        (VAULT_KEY_DEEPGRAM_VOICE, patch.deepgram_api_key.as_deref()),
        (VAULT_KEY_OPENAI, patch.openai_api_key.as_deref()),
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
            cfg.voice.tts_provider = normalize_tts_provider_id(v);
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
        if let Some(v) = patch.stt_input_mode.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            cfg.voice.stt_input_mode = normalize_voice_input_mode(v).to_string();
        }
        if let Some(v) = patch.stt_clean_fillers {
            cfg.voice.stt_clean_fillers = v;
        }
        if let Some(v) = patch.auto_send_after_dictation {
            cfg.voice.auto_send_after_dictation = v;
        }
        if let Some(v) = patch
            .active_local_tts_model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            cfg.voice.active_local_tts_model = v.to_string();
        }
        if let Some(v) = patch
            .active_local_stt_model
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            cfg.voice.active_local_stt_model = v.to_string();
        }
        if let Some(v) = patch.tts_idle_unload_secs {
            cfg.voice.tts_idle_unload_secs = v.min(3600);
        }
        if let Some(v) = patch.stt_idle_unload_secs {
            cfg.voice.stt_idle_unload_secs = v.min(3600);
        }
    });

    let (keys, key_previews) = voice_keys_snapshot(&state);
    match updated {
        Ok(cfg) => Json(json!({
            "ok": true,
            "config": cfg.voice,
            "native_status": current_native_status(&cfg),
            "keys": keys,
            "key_previews": key_previews,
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
    pub model_id: Option<String>,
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
        model_override: req.model_id,
        voice_override: req.voice,
        rate_override: req.rate,
        models_root: Some(voice_models_root(&cfg)),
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

/// Incremental binary PCM streaming endpoint for native Candle Kokoro-82M (`POST /api/voice/tts/stream`).
/// Streams length-prefixed 16-bit LE PCM frames as each progressive token chunk finishes using the
/// single shared in-process model instance (zero extra RAM). Falls back transparently to standard
/// audio responses for non-streaming providers so clients never break on provider switches.
pub async fn api_voice_tts_stream(
    State(state): State<WebState>,
    Json(req): Json<VoiceTtsReq>,
) -> Response {
    let cfg = state.runtime.config();
    let resolved_provider = normalize_tts_provider_id(
        req.provider
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&cfg.voice.tts_provider),
    );
    match resolved_provider.as_str() {
        "native_rust" => {
            let active_model_id = req
                .model_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&cfg.voice.active_local_tts_model)
                .to_string();
            let supports_stream = find_voice_local_model(&active_model_id)
                .map(|m| m.supports_streaming)
                .unwrap_or(true);
            if !supports_stream {
                return api_voice_tts(State(state), Json(req)).await;
            }
            let clean = strip_markdown_for_speech(&req.text);
            if clean.is_empty() {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "error": "nothing speakable in message text" })),
                )
                    .into_response();
            }
            let voice = req
                .voice
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&cfg.voice.tts_voice_en)
                .to_string();
            let rate = req.rate.unwrap_or(cfg.voice.tts_rate).clamp(0.5, 2.0);
            match synthesize_native_tts_stream(
                voice_models_root(&cfg),
                active_model_id,
                clean,
                voice,
                rate,
                cfg.voice.tts_idle_unload_secs,
            )
            .await
            {
                Ok(stream_handle) => {
                    let byte_stream = build_fused_tts_byte_stream(stream_handle.rx);
                    axum::response::Response::builder()
                        .status(StatusCode::OK)
                        .header(header::CONTENT_TYPE, VOICE_TTS_STREAM_CONTENT_TYPE)
                        .header("X-Zenko-Voice-Provider", "native_rust")
                        .header("X-Zenko-Voice-Name", stream_handle.voice)
                        .header(
                            "X-Zenko-Audio-Sample-Rate",
                            stream_handle.sample_rate.to_string(),
                        )
                        .header(header::CACHE_CONTROL, "no-store")
                        .body(axum::body::Body::from_stream(byte_stream))
                        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
                }
                Err(e) => (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response(),
            }
        }
        _ => api_voice_tts(State(state), Json(req)).await,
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
    pub model_id: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
}

fn default_audio_mime() -> String {
    "audio/wav".into()
}
fn default_audio_filename() -> String {
    "dictation.wav".into()
}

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
        model_override: req.model_id,
        language_override: req.language,
        models_root: Some(voice_models_root(&cfg)),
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
    if model.files.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "No direct download manifest configured for this model.",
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

    let hf_token = std::env::var("HF_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut total_written = 0u64;
    for file_entry in model.files {
        let final_path = dest_dir.join(file_entry.relative_path);
        if let Ok(meta) = tokio::fs::metadata(&final_path).await
            && meta.len() > 0
        {
            total_written = total_written.saturating_add(meta.len());
            continue;
        }
        // Skip re-downloading Pickle `.pth` if Zenko already converted it to mmap `.safetensors`.
        if file_entry.relative_path == "kokoro-v1_0.pth"
            && let Ok(meta) = tokio::fs::metadata(dest_dir.join("kokoro-v1_0.safetensors")).await
            && meta.len() > 0
        {
            total_written = total_written.saturating_add(meta.len());
            continue;
        }
        if let Some(parent) = final_path.parent()
            && let Err(e) = tokio::fs::create_dir_all(parent).await
        {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("failed to create subdir: {e}") })),
            )
                .into_response();
        }

        let tmp_path = final_path.with_extension("part");
        let mut req_builder = client.get(file_entry.url);
        if let Some(tok) = hf_token.as_deref() {
            req_builder = req_builder.bearer_auth(tok);
        }
        let resp = match req_builder.send().await {
            Ok(r) if r.status().is_success() => r,
            Ok(r) => {
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({
                        "error": format!("Hugging Face returned HTTP {} for {}", r.status(), file_entry.relative_path)
                    })),
                )
                    .into_response();
            }
            Err(e) => {
                return (
                    StatusCode::BAD_GATEWAY,
                    Json(json!({ "error": format!("download failed for {}: {e}", file_entry.relative_path) })),
                )
                    .into_response();
            }
        };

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
        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(bytes) => {
                    total_written = total_written.saturating_add(bytes.len() as u64);
                    if total_written > VOICE_MAX_MODEL_DOWNLOAD_BYTES {
                        let _ = tokio::fs::remove_file(&tmp_path).await;
                        return (
                            StatusCode::BAD_REQUEST,
                            Json(json!({ "error": "model download exceeded size cap" })),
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
                Json(json!({ "error": format!("failed to finalize {}: {e}", file_entry.relative_path) })),
            )
                .into_response();
        }
    }

    Json(json!({
        "ok": true,
        "id": model.id,
        "local_path": dest_dir.display().to_string(),
        "size_bytes": total_written,
        "local_models": build_local_models_status(&cfg),
        "native_status": current_native_status(&cfg),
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
    let _ = unload_native_voice_models();
    let cfg = state.runtime.config();
    let dir = voice_models_root(&cfg).join(model.id);
    if dir.exists() {
        let _ = tokio::fs::remove_dir_all(&dir).await;
    }
    Json(json!({
        "ok": true,
        "id": model.id,
        "local_models": build_local_models_status(&cfg),
        "native_status": current_native_status(&cfg),
    }))
    .into_response()
}

pub async fn api_voice_local_status(State(state): State<WebState>) -> Response {
    let cfg = state.runtime.config();
    Json(current_native_status(&cfg)).into_response()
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
    match req.action.trim() {
        "unload" => {
            let unloaded = unload_native_voice_models();
            Json(json!({
                "ok": true,
                "unloaded": unloaded,
                "native_status": current_native_status(&cfg),
            }))
            .into_response()
        }
        other => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("unsupported action `{other}` (use `unload`)") })),
        )
            .into_response(),
    }
}

/// Wraps the bounded PCM frame receiver in a fused stream so middleware bodies such as
/// `tower_http::compression::CompressionBody` can safely poll after EOF without triggering
/// `futures_util::stream::Unfold`'s post-termination panic.
fn build_fused_tts_byte_stream(
    rx: tokio::sync::mpsc::Receiver<Vec<u8>>,
) -> impl futures_util::Stream<Item = std::result::Result<axum::body::Bytes, std::io::Error>> + Send + 'static
{
    futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|frame| {
            (
                Ok::<axum::body::Bytes, std::io::Error>(axum::body::Bytes::from(frame)),
                rx,
            )
        })
    })
    .fuse()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn tts_byte_stream_is_fused_and_never_panics_when_polled_after_eof() {
        let (tx, rx) = tokio::sync::mpsc::channel::<Vec<u8>>(4);
        tx.send(vec![1, 2, 3, 4]).await.expect("send frame 1");
        tx.send(vec![5, 6]).await.expect("send frame 2");
        drop(tx);

        let mut stream = std::pin::pin!(build_fused_tts_byte_stream(rx));
        let first = stream
            .next()
            .await
            .expect("first frame")
            .expect("first ok");
        assert_eq!(first.as_ref(), &[1, 2, 3, 4]);
        let second = stream
            .next()
            .await
            .expect("second frame")
            .expect("second ok");
        assert_eq!(second.as_ref(), &[5, 6]);
        assert!(stream.next().await.is_none(), "EOF must yield None");
        // Regression for crash.log (`Unfold must not be polled after it returned Poll::Ready(None)`):
        // polling repeatedly after EOF must remain safe and return None.
        assert!(stream.next().await.is_none());
        assert!(stream.next().await.is_none());
    }
}
