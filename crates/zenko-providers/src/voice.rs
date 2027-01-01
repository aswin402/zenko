//! Pure-Rust Voice Engine (TTS + STT) — zero Python, zero OpenSSL, 100% `rustls`.
//!
//! Supported TTS backends:
//! - **`edge_tts`**: Free Microsoft Edge Neural TTS over `rustls` WebSocket (auto-switches
//!   between English & Tamil voices via deterministic Tamil Unicode script detection).
//! - **`sarvam`**: Sarvam AI Bulbul (`bulbul:v2`) for natural Tamil & Indian English.
//! - **`deepgram`**: Deepgram Aura-2 neural TTS.
//! - **`local_server` / `openai`**: OpenAI-compatible `/v1/audio/speech` (Kokoro-82M,
//!   kyutai/pocket-tts, MMS-TTS-Tam sherpa-onnx, OpenAI).
//!
//! Supported STT backends:
//! - **`groq`**: Groq Whisper Turbo (`whisper-large-v3-turbo`) free LPU API.
//! - **`sarvam`**: Sarvam AI Saarika / Saaras for Tamil & Tanglish.
//! - **`deepgram`**: Deepgram Nova-3 multilingual STT.
//! - **`local_server` / `openai`**: OpenAI-compatible `/v1/audio/transcriptions`
//!   (`whisper.cpp` server, `faster-whisper`, `ada-stt-tamil-74m`, `IndicConformer`, OpenAI).

use crate::native_voice::{synthesize_native_tts, transcribe_native_stt_with_lang};
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use zeroize::Zeroizing;
use zenko_core::{
    Result, VOICE_CARTESIA_API_VERSION, VOICE_CARTESIA_TTS_URL, VOICE_DEEPGRAM_STT_URL,
    VOICE_DEEPGRAM_TTS_URL, VOICE_EDGE_SEC_MS_GEC_VERSION, VOICE_EDGE_TRUSTED_CLIENT_TOKEN,
    VOICE_EDGE_TTS_WS_URL, VOICE_ELEVENLABS_TTS_BASE_URL, VOICE_GEMINI_TTS_BASE_URL,
    VOICE_GROQ_STT_URL, VOICE_GROQ_TTS_MAX_CHARS, VOICE_GROQ_TTS_URL, VOICE_HTTP_TIMEOUT_SECS,
    VOICE_MAX_STT_AUDIO_BYTES, VOICE_MAX_TTS_CHARS, VOICE_OPENAI_STT_URL, VOICE_OPENAI_TTS_URL,
    VOICE_SARVAM_STT_URL, VOICE_SARVAM_TTS_URL, VoiceConfig, ZenkoError, new_id,
};

#[derive(Default, Clone)]
pub struct VoiceApiKeys {
    pub groq: Option<Zeroizing<String>>,
    pub gemini: Option<Zeroizing<String>>,
    pub cartesia: Option<Zeroizing<String>>,
    pub elevenlabs: Option<Zeroizing<String>>,
    pub sarvam: Option<Zeroizing<String>>,
    pub deepgram: Option<Zeroizing<String>>,
    pub openai: Option<Zeroizing<String>>,
    pub custom: Option<Zeroizing<String>>,
}

fn secret_str(opt: &Option<Zeroizing<String>>) -> Option<&str> {
    opt.as_ref()
        .map(|z| z.as_str().trim())
        .filter(|s| !s.is_empty())
}

#[derive(Debug, Clone)]
pub struct TtsRequest {
    pub text: String,
    pub provider_override: Option<String>,
    pub model_override: Option<String>,
    pub voice_override: Option<String>,
    pub rate_override: Option<f32>,
    pub models_root: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct TtsAudio {
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub provider: String,
    pub voice: String,
}

#[derive(Debug, Clone)]
pub struct SttRequest {
    pub audio_bytes: Vec<u8>,
    pub mime_type: String,
    pub filename: String,
    pub provider_override: Option<String>,
    pub model_override: Option<String>,
    pub language_override: Option<String>,
    pub models_root: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct SttResult {
    pub text: String,
    pub provider: String,
    pub language: String,
}

/// Deterministic Unicode check for Tamil script (`U+0B80..=U+0BFF`).
pub fn detect_tamil_script(text: &str) -> bool {
    let mut tamil_chars = 0usize;
    for ch in text.chars() {
        if ('\u{0B80}'..='\u{0BFF}').contains(&ch) {
            tamil_chars += 1;
            if tamil_chars >= 2 {
                return true;
            }
        }
    }
    tamil_chars > 0
}

fn strip_xml_block(input: &str, open_tag: &str, close_tag: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut pos = 0usize;
    while pos < input.len() {
        let Some(rel_start) = lower[pos..].find(open_tag) else {
            out.push_str(&input[pos..]);
            break;
        };
        let start = pos + rel_start;
        out.push_str(&input[pos..start]);
        let after_open = start + open_tag.len();
        let Some(rel_end) = lower[after_open..].find(close_tag) else {
            break;
        };
        pos = after_open + rel_end + close_tag.len();
    }
    out
}

/// Deterministic zero-regex markdown cleaner so Read Aloud speaks natural prose instead of symbols.
pub fn strip_markdown_for_speech(input: &str) -> String {
    let without_thoughts = strip_xml_block(
        &strip_xml_block(input, "<thought>", "</thought>"),
        "<thinking>",
        "</thinking>",
    );
    let mut out = String::with_capacity(without_thoughts.len().min(VOICE_MAX_TTS_CHARS));
    let mut in_fence = false;

    for raw_line in without_thoughts.lines() {
        let trimmed = raw_line.trim();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence || trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('|') && trimmed.ends_with('|') {
            continue;
        }
        let line = trimmed
            .trim_start_matches('#')
            .trim_start_matches('>')
            .trim_start_matches("- ")
            .trim_start_matches("* ")
            .trim_start_matches("• ")
            .trim();
        if line.is_empty() || line.chars().all(|c| matches!(c, '-' | '=' | '|' | ':' | ' ')) {
            continue;
        }

        // Convert `[label](url)` -> `label`, drop bare URLs and inline markers `*`, `_`, `` ` ``, `~`
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            if chars[i] == '!'
                && i + 1 < chars.len()
                && chars[i + 1] == '['
                && let Some(close_br) = chars[i + 2..].iter().position(|&c| c == ']')
            {
                let close_idx = i + 2 + close_br;
                if close_idx + 1 < chars.len()
                    && chars[close_idx + 1] == '('
                    && let Some(close_par) = chars[close_idx + 2..].iter().position(|&c| c == ')')
                {
                    i = close_idx + 2 + close_par + 1;
                    continue;
                }
            }
            if chars[i] == '['
                && let Some(close_br) = chars[i + 1..].iter().position(|&c| c == ']')
            {
                let close_idx = i + 1 + close_br;
                if close_idx + 1 < chars.len()
                    && chars[close_idx + 1] == '('
                    && let Some(close_par) = chars[close_idx + 2..].iter().position(|&c| c == ')')
                {
                    for &c in &chars[(i + 1)..close_idx] {
                        if !matches!(c, '`' | '*' | '~') {
                            out.push(c);
                        }
                    }
                    i = close_idx + 2 + close_par + 1;
                    continue;
                }
            }
            if chars[i] == 'h'
                && (chars[i..].starts_with(&['h', 't', 't', 'p', 's', ':', '/', '/'])
                    || chars[i..].starts_with(&['h', 't', 't', 'p', ':', '/', '/']))
            {
                while i < chars.len() && !chars[i].is_whitespace() {
                    i += 1;
                }
                continue;
            }
            let c = chars[i];
            if !matches!(c, '`' | '*' | '~' | '$') {
                out.push(c);
            }
            i += 1;
        }
        out.push(' ');
        if out.chars().count() >= VOICE_MAX_TTS_CHARS {
            break;
        }
    }

    let mut truncated = String::with_capacity(out.len().min(VOICE_MAX_TTS_CHARS));
    for (n, ch) in out.trim().chars().enumerate() {
        if n >= VOICE_MAX_TTS_CHARS {
            break;
        }
        truncated.push(ch);
    }
    truncated
}

fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

/// Computes Microsoft Edge Read Aloud `Sec-MS-GEC` SHA-256 token (5-minute Windows epoch ticks).
pub fn compute_edge_sec_ms_gec(unix_secs: i64) -> String {
    const WIN_EPOCH_SECS: i64 = 11_644_473_600;
    let adjusted = unix_secs + WIN_EPOCH_SECS;
    let rounded = adjusted - (adjusted % 300);
    let ticks = (rounded as i128) * 10_000_000;
    let payload = format!("{ticks}{VOICE_EDGE_TRUSTED_CLIENT_TOKEN}");
    let digest = Sha256::digest(payload.as_bytes());
    hex::encode_upper(digest)
}

fn format_edge_rate(rate: f32) -> String {
    let clamped = rate.clamp(0.5, 2.0);
    let pct = ((clamped - 1.0) * 100.0).round() as i32;
    match pct >= 0 {
        true => format!("+{pct}%"),
        false => format!("{pct}%"),
    }
}

fn build_voice_http_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(VOICE_HTTP_TIMEOUT_SECS))
        .build()
        .map_err(|e| ZenkoError::Provider(format!("voice http client init failed: {e}")))
}

/// Synthesizes speech audio bytes via the configured Voice TTS backend.
pub async fn synthesize_speech(
    cfg: &VoiceConfig,
    keys: &VoiceApiKeys,
    req: &TtsRequest,
) -> Result<TtsAudio> {
    let clean = strip_markdown_for_speech(&req.text);
    if clean.is_empty() {
        return Err(ZenkoError::Provider("nothing speakable in message text".into()));
    }
    let provider = match req
        .provider_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cfg.tts_provider)
    {
        "browser" => "edge_tts",
        other => other,
    };
    let is_tamil = cfg.tts_auto_detect_tamil && detect_tamil_script(&clean);
    let rate = req.rate_override.unwrap_or(cfg.tts_rate).clamp(0.5, 2.0);

    match provider {
        "native_rust" => {
            let models_root = req.models_root.clone().ok_or_else(|| {
                ZenkoError::Provider("models_root required for built-in local TTS".into())
            })?;
            let model_id = req
                .model_override
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&cfg.active_local_tts_model)
                .to_string();
            let voice = req
                .voice_override
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&cfg.tts_voice_en)
                .to_string();
            synthesize_native_tts(
                models_root,
                model_id,
                clean,
                voice,
                rate,
                cfg.tts_idle_unload_secs,
            )
            .await
        }
        "edge_tts" => {
            let voice = req
                .voice_override
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(match is_tamil {
                    true => cfg.tts_voice_ta.as_str(),
                    false => cfg.tts_voice_en.as_str(),
                });
            synthesize_edge_tts(&clean, voice, rate).await
        }
        "gemini" => {
            let key = secret_str(&keys.gemini).ok_or_else(|| {
                ZenkoError::Provider(
                    "GEMINI_API_KEY not configured in Settings -> Providers or Voice".into(),
                )
            })?;
            const GEMINI_TTS_MODELS: &[&str] = &[
                "gemini-2.5-flash-preview-tts",
                "gemini-2.5-pro-preview-tts",
            ];
            let model = match GEMINI_TTS_MODELS.contains(&cfg.tts_model.trim()) {
                true => cfg.tts_model.trim(),
                false => "gemini-2.5-flash-preview-tts",
            };
            const GEMINI_VOICES: &[&str] = &[
                "Kore", "Puck", "Charon", "Fenrir", "Aoede", "Leda", "Zephyr", "Orus",
            ];
            let voice = req
                .voice_override
                .as_deref()
                .map(str::trim)
                .filter(|v| GEMINI_VOICES.contains(v))
                .or_else(|| {
                    let v = cfg.tts_voice_en.trim();
                    GEMINI_VOICES.contains(&v).then_some(v)
                })
                .unwrap_or("Kore");
            synthesize_gemini_tts(&clean, key, model, voice).await
        }
        "groq" => {
            let key = secret_str(&keys.groq).ok_or_else(|| {
                ZenkoError::Provider(
                    "GROQ_API_KEY not configured in Settings -> Providers or Voice".into(),
                )
            })?;
            const GROQ_TTS_MODELS: &[&str] = &[
                "canopylabs/orpheus-v1-english",
                "canopylabs/orpheus-arabic-saudi",
            ];
            let model = match GROQ_TTS_MODELS.contains(&cfg.tts_model.trim()) {
                true => cfg.tts_model.trim(),
                false => "canopylabs/orpheus-v1-english",
            };
            const GROQ_VOICES: &[&str] = &[
                "troy", "hannah", "autumn", "diana", "daniel", "austin", "fahad", "sultan",
                "lulwa", "noura",
            ];
            let voice = req
                .voice_override
                .as_deref()
                .map(str::trim)
                .filter(|v| GROQ_VOICES.contains(v))
                .or_else(|| {
                    let v = cfg.tts_voice_en.trim();
                    GROQ_VOICES.contains(&v).then_some(v)
                })
                .unwrap_or("troy");
            synthesize_groq_tts(&clean, key, model, voice).await
        }
        "cartesia" => {
            let key = secret_str(&keys.cartesia).ok_or_else(|| {
                ZenkoError::Provider("CARTESIA_API_KEY not configured in Settings -> Voice".into())
            })?;
            const CARTESIA_MODELS: &[&str] = &["sonic-3", "sonic-3.6", "sonic-turbo"];
            let model = match CARTESIA_MODELS.contains(&cfg.tts_model.trim()) {
                true => cfg.tts_model.trim(),
                false => "sonic-3",
            };
            let voice_id = req
                .voice_override
                .as_deref()
                .map(str::trim)
                .filter(|v| is_uuid_like(v))
                .or_else(|| {
                    let v = cfg.tts_voice_en.trim();
                    is_uuid_like(v).then_some(v)
                })
                .unwrap_or("f786b574-daa5-4673-aa0c-cbe3e8534c02");
            let lang = match is_tamil {
                true => "ta",
                false => "en",
            };
            synthesize_cartesia_tts(&clean, key, model, voice_id, lang).await
        }
        "elevenlabs" => {
            let key = secret_str(&keys.elevenlabs).ok_or_else(|| {
                ZenkoError::Provider(
                    "ELEVENLABS_API_KEY not configured in Settings -> Voice".into(),
                )
            })?;
            const ELEVENLABS_MODELS: &[&str] = &[
                "eleven_flash_v2_5",
                "eleven_multilingual_v2",
                "eleven_turbo_v2_5",
            ];
            let model = match ELEVENLABS_MODELS.contains(&cfg.tts_model.trim()) {
                true => cfg.tts_model.trim(),
                false => "eleven_flash_v2_5",
            };
            let voice_id = req
                .voice_override
                .as_deref()
                .map(str::trim)
                .filter(|v| is_elevenlabs_voice_id(v))
                .or_else(|| {
                    let v = cfg.tts_voice_en.trim();
                    is_elevenlabs_voice_id(v).then_some(v)
                })
                .unwrap_or("21m00Tcm4TlvDq8ikWAM");
            synthesize_elevenlabs_tts(&clean, key, model, voice_id).await
        }
        "sarvam" => {
            let key = secret_str(&keys.sarvam).ok_or_else(|| {
                ZenkoError::Provider("SARVAM_API_KEY not configured in Settings -> Voice".into())
            })?;
            let voice = req
                .voice_override
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(cfg.tts_voice_en.as_str());
            synthesize_sarvam_tts(&clean, key, is_tamil, rate, &cfg.tts_model, voice).await
        }
        "deepgram" => {
            let key = secret_str(&keys.deepgram).ok_or_else(|| {
                ZenkoError::Provider("DEEPGRAM_API_KEY not configured in Settings -> Voice".into())
            })?;
            let chosen = req
                .voice_override
                .as_deref()
                .map(str::trim)
                .filter(|s| s.starts_with("aura-"))
                .or_else(|| {
                    let v = cfg.tts_voice_en.trim();
                    v.starts_with("aura-").then_some(v)
                })
                .or_else(|| {
                    let m = cfg.tts_model.trim();
                    m.starts_with("aura-").then_some(m)
                });
            synthesize_deepgram_tts(&clean, key, chosen).await
        }
        "local_server" => {
            let url = match cfg.tts_local_url.trim().is_empty() {
                true => zenko_core::VOICE_DEFAULT_LOCAL_TTS_URL,
                false => cfg.tts_local_url.trim(),
            };
            let local_en_voice = match cfg.tts_voice_en.as_str() {
                v if v.starts_with("af_")
                    || v.starts_with("am_")
                    || v.starts_with("bf_")
                    || v.starts_with("bm_") =>
                {
                    v
                }
                _ => "af_heart",
            };
            synthesize_openai_compat_tts(
                url,
                secret_str(&keys.custom),
                &cfg.tts_model,
                &clean,
                req.voice_override.as_deref().unwrap_or(match is_tamil {
                    true => "ta_mms",
                    false => local_en_voice,
                }),
                rate,
                "wav",
                "local_server",
            )
            .await
        }
        "openai" => {
            let key = secret_str(&keys.openai)
                .ok_or_else(|| ZenkoError::Provider("OPENAI_API_KEY not configured".into()))?;
            let model = match cfg.tts_model.trim() {
                "gpt-4o-mini-tts" | "tts-1" | "tts-1-hd" => cfg.tts_model.trim(),
                _ => "gpt-4o-mini-tts",
            };
            const OPENAI_VOICES: &[&str] = &[
                "alloy", "ash", "ballad", "coral", "echo", "fable", "nova", "onyx", "sage",
                "shimmer", "verse",
            ];
            let voice = req
                .voice_override
                .as_deref()
                .map(str::trim)
                .filter(|v| OPENAI_VOICES.contains(v))
                .or_else(|| {
                    let v = cfg.tts_voice_en.trim();
                    OPENAI_VOICES.contains(&v).then_some(v)
                })
                .unwrap_or("alloy");
            synthesize_openai_compat_tts(
                VOICE_OPENAI_TTS_URL,
                Some(key),
                model,
                &clean,
                voice,
                rate,
                "mp3",
                "openai",
            )
            .await
        }
        "browser" => Err(ZenkoError::Provider(
            "TTS provider is set to browser Web Speech API".into(),
        )),
        other => Err(ZenkoError::Provider(format!(
            "unsupported TTS provider `{other}`"
        ))),
    }
}

async fn synthesize_edge_tts(text: &str, voice: &str, rate: f32) -> Result<TtsAudio> {
    let conn_id = hex::encode(new_id().as_bytes());
    let req_id = hex::encode(new_id().as_bytes());
    let gec = compute_edge_sec_ms_gec(chrono::Utc::now().timestamp());
    let ws_url = format!(
        "{VOICE_EDGE_TTS_WS_URL}?TrustedClientToken={VOICE_EDGE_TRUSTED_CLIENT_TOKEN}&ConnectionId={conn_id}&Sec-MS-GEC={gec}&Sec-MS-GEC-Version={VOICE_EDGE_SEC_MS_GEC_VERSION}"
    );

    let mut request = ws_url
        .into_client_request()
        .map_err(|e| ZenkoError::Provider(format!("edge_tts request build failed: {e}")))?;
    let headers = request.headers_mut();
    if let Ok(v) = "chrome-extension://jdiccldimpdaibmpdkjnbmckianbfold".parse() {
        headers.insert("Origin", v);
    }
    if let Ok(v) =
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0.0.0 Safari/537.36 Edg/130.0.0.0".parse()
    {
        headers.insert("User-Agent", v);
    }

    let (mut ws, _) = tokio::time::timeout(
        Duration::from_secs(15),
        tokio_tungstenite::connect_async(request),
    )
    .await
    .map_err(|_| ZenkoError::Provider("Edge TTS WebSocket connect timed out".into()))?
    .map_err(|e| ZenkoError::Provider(format!("Edge TTS WebSocket connect failed: {e}")))?;

    let ts = chrono::Utc::now().format("%a %b %d %Y %H:%M:%S GMT+0000 (Coordinated Universal Time)");
    let config_msg = format!(
        "X-Timestamp:{ts}\r\nContent-Type:application/json; charset=utf-8\r\nPath:speech.config\r\n\r\n{{\"context\":{{\"synthesis\":{{\"audio\":{{\"metadataoptions\":{{\"sentenceBoundaryEnabled\":\"false\",\"wordBoundaryEnabled\":\"false\"}},\"outputFormat\":\"audio-24khz-48kbitrate-mono-mp3\"}}}}}}}}"
    );
    ws.send(WsMessage::Text(config_msg.into()))
        .await
        .map_err(|e| ZenkoError::Provider(format!("Edge TTS config send failed: {e}")))?;

    let rate_str = format_edge_rate(rate);
    let escaped = xml_escape(text);
    let lang = voice.split('-').take(2).collect::<Vec<_>>().join("-");
    let ssml = format!(
        "<speak version='1.0' xmlns='http://www.w3.org/2001/10/synthesis' xml:lang='{lang}'><voice name='{voice}'><prosody pitch='+0Hz' rate='{rate_str}' volume='+0%'>{escaped}</prosody></voice></speak>"
    );
    let ssml_msg = format!(
        "X-RequestId:{req_id}\r\nContent-Type:application/ssml+xml\r\nX-Timestamp:{ts}Z\r\nPath:ssml\r\n\r\n{ssml}"
    );
    ws.send(WsMessage::Text(ssml_msg.into()))
        .await
        .map_err(|e| ZenkoError::Provider(format!("Edge TTS SSML send failed: {e}")))?;

    let mut audio = Vec::with_capacity(32_768);
    let read_result = tokio::time::timeout(Duration::from_secs(30), async {
        while let Some(frame) = ws.next().await {
            match frame {
                Ok(WsMessage::Binary(bin)) => {
                    if bin.len() >= 2 {
                        let header_len = u16::from_be_bytes([bin[0], bin[1]]) as usize;
                        let payload_start = 2 + header_len;
                        if payload_start < bin.len() {
                            audio.extend_from_slice(&bin[payload_start..]);
                        }
                    }
                }
                Ok(WsMessage::Text(txt)) => {
                    if txt.contains("Path:turn.end") {
                        break;
                    }
                }
                Ok(WsMessage::Close(_)) => break,
                Err(e) => return Err(ZenkoError::Provider(format!("Edge TTS stream error: {e}"))),
                _ => {}
            }
        }
        Ok(())
    })
    .await;

    let _ = ws.close(None).await;
    match read_result {
        Ok(Ok(())) => {}
        Ok(Err(e)) => return Err(e),
        Err(_) => return Err(ZenkoError::Provider("Edge TTS synthesis timed out".into())),
    }

    if audio.is_empty() {
        return Err(ZenkoError::Provider(
            "Edge TTS returned empty audio stream".into(),
        ));
    }
    Ok(TtsAudio {
        bytes: audio,
        mime_type: "audio/mpeg".into(),
        provider: "edge_tts".into(),
        voice: voice.to_string(),
    })
}

fn is_uuid_like(s: &str) -> bool {
    s.len() == 36
        && s.as_bytes()
            .iter()
            .enumerate()
            .all(|(i, &b)| match i {
                8 | 13 | 18 | 23 => b == b'-',
                _ => b.is_ascii_hexdigit(),
            })
}

fn is_elevenlabs_voice_id(s: &str) -> bool {
    (16..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn clip_at_word_boundary(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut clipped: String = text.chars().take(max_chars).collect();
    if let Some(last_ws) = clipped.rfind(char::is_whitespace)
        && last_ws >= max_chars / 2
    {
        clipped.truncate(last_ws);
    }
    clipped.trim_end().to_string()
}

fn parse_pcm_sample_rate(mime: &str) -> u32 {
    for part in mime.split(';') {
        let trimmed = part.trim();
        if let Some(raw) = trimmed.strip_prefix("rate=")
            && let Ok(rate) = raw.trim().parse::<u32>()
            && (8_000..=96_000).contains(&rate)
        {
            return rate;
        }
    }
    24_000
}

/// Prepends a standard 44-byte RIFF/WAVE header for 16-bit little-endian mono PCM audio.
pub fn wrap_pcm16_mono_wav(pcm: &[u8], sample_rate: u32) -> Vec<u8> {
    let data_len = u32::try_from(pcm.len()).unwrap_or(u32::MAX - 36);
    let riff_size = data_len.saturating_add(36);
    let byte_rate = sample_rate.saturating_mul(2);
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // Mono
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes()); // Block align
    wav.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(pcm);
    wav
}

async fn synthesize_gemini_tts(
    text: &str,
    api_key: &str,
    model: &str,
    voice: &str,
) -> Result<TtsAudio> {
    let client = build_voice_http_client()?;
    let url = format!("{VOICE_GEMINI_TTS_BASE_URL}/{model}:generateContent");
    let resp = client
        .post(&url)
        .header("x-goog-api-key", api_key)
        .json(&json!({
            "contents": [{ "role": "user", "parts": [{ "text": text }] }],
            "generationConfig": {
                "responseModalities": ["AUDIO"],
                "speechConfig": {
                    "voiceConfig": {
                        "prebuiltVoiceConfig": {
                            "voiceName": voice
                        }
                    }
                }
            }
        }))
        .send()
        .await
        .map_err(|e| ZenkoError::Provider(format!("Gemini TTS request failed: {e}")))?;

    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(ZenkoError::Provider(format!(
            "Gemini TTS HTTP {code}: {}",
            body.chars().take(240).collect::<String>()
        )));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| ZenkoError::Provider(format!("Gemini TTS JSON parse failed: {e}")))?;
    let inline = val
        .pointer("/candidates/0/content/parts/0/inlineData")
        .ok_or_else(|| {
            ZenkoError::Provider("Gemini TTS response missing audio inlineData".into())
        })?;
    let b64 = inline
        .get("data")
        .and_then(Value::as_str)
        .ok_or_else(|| ZenkoError::Provider("Gemini TTS response missing base64 data".into()))?;
    let raw_mime = inline
        .get("mimeType")
        .and_then(Value::as_str)
        .unwrap_or("audio/L16;codec=pcm;rate=24000");
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| ZenkoError::Provider(format!("Gemini TTS base64 decode failed: {e}")))?;

    let (bytes, mime_type) = match raw_mime.to_ascii_lowercase().starts_with("audio/wav")
        || raw_mime.to_ascii_lowercase().starts_with("audio/mpeg")
    {
        true => (decoded, raw_mime.to_string()),
        false => {
            let sr = parse_pcm_sample_rate(raw_mime);
            (wrap_pcm16_mono_wav(&decoded, sr), "audio/wav".to_string())
        }
    };

    Ok(TtsAudio {
        bytes,
        mime_type,
        provider: "gemini".into(),
        voice: voice.to_string(),
    })
}

async fn synthesize_groq_tts(
    text: &str,
    api_key: &str,
    model: &str,
    voice: &str,
) -> Result<TtsAudio> {
    let client = build_voice_http_client()?;
    let clipped = clip_at_word_boundary(text, VOICE_GROQ_TTS_MAX_CHARS);
    let resp = client
        .post(VOICE_GROQ_TTS_URL)
        .bearer_auth(api_key)
        .json(&json!({
            "model": model,
            "input": clipped,
            "voice": voice,
            "response_format": "wav",
        }))
        .send()
        .await
        .map_err(|e| ZenkoError::Provider(format!("Groq Orpheus TTS request failed: {e}")))?;

    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(ZenkoError::Provider(format!(
            "Groq Orpheus TTS HTTP {code}: {}",
            body.chars().take(240).collect::<String>()
        )));
    }
    let mime = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("audio/wav")
        .to_string();
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| ZenkoError::Provider(format!("Groq Orpheus TTS body read failed: {e}")))?
        .to_vec();
    Ok(TtsAudio {
        bytes,
        mime_type: mime,
        provider: "groq".into(),
        voice: voice.to_string(),
    })
}

async fn synthesize_cartesia_tts(
    text: &str,
    api_key: &str,
    model: &str,
    voice_id: &str,
    language: &str,
) -> Result<TtsAudio> {
    let client = build_voice_http_client()?;
    let resp = client
        .post(VOICE_CARTESIA_TTS_URL)
        .bearer_auth(api_key)
        .header("Cartesia-Version", VOICE_CARTESIA_API_VERSION)
        .json(&json!({
            "model_id": model,
            "transcript": text,
            "voice": {
                "mode": "id",
                "id": voice_id,
            },
            "output_format": {
                "container": "wav",
                "encoding": "pcm_s16le",
                "sample_rate": 44100,
            },
            "language": language,
        }))
        .send()
        .await
        .map_err(|e| ZenkoError::Provider(format!("Cartesia TTS request failed: {e}")))?;

    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(ZenkoError::Provider(format!(
            "Cartesia TTS HTTP {code}: {}",
            body.chars().take(240).collect::<String>()
        )));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| ZenkoError::Provider(format!("Cartesia TTS body read failed: {e}")))?
        .to_vec();
    Ok(TtsAudio {
        bytes,
        mime_type: "audio/wav".into(),
        provider: "cartesia".into(),
        voice: voice_id.to_string(),
    })
}

async fn synthesize_elevenlabs_tts(
    text: &str,
    api_key: &str,
    model: &str,
    voice_id: &str,
) -> Result<TtsAudio> {
    let client = build_voice_http_client()?;
    let url = format!("{VOICE_ELEVENLABS_TTS_BASE_URL}/{voice_id}");
    let resp = client
        .post(&url)
        .header("xi-api-key", api_key)
        .header(reqwest::header::ACCEPT, "audio/mpeg")
        .json(&json!({
            "text": text,
            "model_id": model,
            "voice_settings": {
                "stability": 0.5,
                "similarity_boost": 0.75,
            },
        }))
        .send()
        .await
        .map_err(|e| ZenkoError::Provider(format!("ElevenLabs TTS request failed: {e}")))?;

    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(ZenkoError::Provider(format!(
            "ElevenLabs TTS HTTP {code}: {}",
            body.chars().take(240).collect::<String>()
        )));
    }
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| ZenkoError::Provider(format!("ElevenLabs TTS body read failed: {e}")))?
        .to_vec();
    Ok(TtsAudio {
        bytes,
        mime_type: "audio/mpeg".into(),
        provider: "elevenlabs".into(),
        voice: voice_id.to_string(),
    })
}

async fn synthesize_sarvam_tts(
    text: &str,
    api_key: &str,
    is_tamil: bool,
    rate: f32,
    configured_model: &str,
    configured_speaker: &str,
) -> Result<TtsAudio> {
    let client = build_voice_http_client()?;
    let target_lang = match is_tamil {
        true => "ta-IN",
        false => "en-IN",
    };
    const SARVAM_SPEAKERS: &[&str] = &[
        "anushka", "abhilash", "manisha", "vidya", "arya", "karun", "hitesh",
    ];
    let speaker = match SARVAM_SPEAKERS.contains(&configured_speaker.trim()) {
        true => configured_speaker.trim(),
        false => "anushka",
    };
    let model = match configured_model.trim() {
        m if m.starts_with("bulbul:") => m,
        _ => "bulbul:v2",
    };
    let clipped: String = text.chars().take(500).collect();
    let resp = client
        .post(VOICE_SARVAM_TTS_URL)
        .header("api-subscription-key", api_key)
        .json(&json!({
            "inputs": [clipped],
            "target_language_code": target_lang,
            "speaker": speaker,
            "pace": rate.clamp(0.5, 2.0),
            "model": model,
            "enable_preprocessing": true,
        }))
        .send()
        .await
        .map_err(|e| ZenkoError::Provider(format!("Sarvam TTS request failed: {e}")))?;

    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(ZenkoError::Provider(format!(
            "Sarvam TTS HTTP {code}: {}",
            body.chars().take(240).collect::<String>()
        )));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| ZenkoError::Provider(format!("Sarvam TTS JSON parse failed: {e}")))?;
    let b64 = val
        .get("audios")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(Value::as_str)
        .ok_or_else(|| ZenkoError::Provider("Sarvam TTS response missing `audios[0]`".into()))?;
    let wav = base64::engine::general_purpose::STANDARD
        .decode(b64)
        .map_err(|e| ZenkoError::Provider(format!("Sarvam TTS base64 decode failed: {e}")))?;

    Ok(TtsAudio {
        bytes: wav,
        mime_type: "audio/wav".into(),
        provider: "sarvam".into(),
        voice: format!("{speaker} ({target_lang})"),
    })
}

async fn synthesize_deepgram_tts(
    text: &str,
    api_key: &str,
    voice_override: Option<&str>,
) -> Result<TtsAudio> {
    let client = build_voice_http_client()?;
    let model = voice_override
        .map(str::trim)
        .filter(|s| !s.is_empty() && s.starts_with("aura-"))
        .unwrap_or("aura-2-thalia-en");
    let url = format!("{VOICE_DEEPGRAM_TTS_URL}?model={model}");
    let resp = client
        .post(&url)
        .header("Authorization", format!("Token {api_key}"))
        .json(&json!({ "text": text }))
        .send()
        .await
        .map_err(|e| ZenkoError::Provider(format!("Deepgram TTS request failed: {e}")))?;

    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(ZenkoError::Provider(format!(
            "Deepgram TTS HTTP {code}: {}",
            body.chars().take(240).collect::<String>()
        )));
    }
    let mime = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("audio/mpeg")
        .to_string();
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| ZenkoError::Provider(format!("Deepgram TTS body read failed: {e}")))?
        .to_vec();
    Ok(TtsAudio {
        bytes,
        mime_type: mime,
        provider: "deepgram".into(),
        voice: model.to_string(),
    })
}

#[allow(clippy::too_many_arguments)]
async fn synthesize_openai_compat_tts(
    url: &str,
    api_key: Option<&str>,
    model: &str,
    text: &str,
    voice: &str,
    rate: f32,
    response_format: &str,
    provider_label: &str,
) -> Result<TtsAudio> {
    let client = build_voice_http_client()?;
    let mut builder = client.post(url).json(&json!({
        "model": model,
        "input": text,
        "voice": voice,
        "speed": rate.clamp(0.5, 2.0),
        "response_format": response_format,
    }));
    if let Some(key) = api_key.map(str::trim).filter(|s| !s.is_empty()) {
        builder = builder.bearer_auth(key);
    }
    let resp = builder
        .send()
        .await
        .map_err(|e| ZenkoError::Provider(format!("{provider_label} TTS request failed: {e}")))?;

    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(ZenkoError::Provider(format!(
            "{provider_label} TTS HTTP {code}: {}",
            body.chars().take(240).collect::<String>()
        )));
    }
    let mime = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("audio/mpeg")
        .to_string();
    let bytes = resp
        .bytes()
        .await
        .map_err(|e| ZenkoError::Provider(format!("{provider_label} TTS read failed: {e}")))?
        .to_vec();
    Ok(TtsAudio {
        bytes,
        mime_type: mime,
        provider: provider_label.to_string(),
        voice: voice.to_string(),
    })
}

/// Pure-Rust `multipart/form-data` builder (zero extra reqwest feature dependency).
pub fn build_multipart_audio_body(
    boundary: &str,
    fields: &[(&str, &str)],
    file_field: &str,
    filename: &str,
    mime_type: &str,
    file_bytes: &[u8],
) -> Vec<u8> {
    let mut body = Vec::with_capacity(file_bytes.len() + 512);
    for (k, v) in fields {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").as_bytes(),
        );
    }
    let safe_name = filename.replace(['"', '\r', '\n'], "_");
    let safe_mime = mime_type.replace(['\r', '\n'], "");
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"{file_field}\"; filename=\"{safe_name}\"\r\nContent-Type: {safe_mime}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(file_bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

/// Transcribes recorded audio bytes via the configured Voice STT backend.
pub async fn transcribe_audio(
    cfg: &VoiceConfig,
    keys: &VoiceApiKeys,
    req: &SttRequest,
) -> Result<SttResult> {
    if req.audio_bytes.is_empty() {
        return Err(ZenkoError::Provider("audio recording is empty".into()));
    }
    if req.audio_bytes.len() > VOICE_MAX_STT_AUDIO_BYTES {
        return Err(ZenkoError::Provider(
            "audio clip exceeds 16 MiB upload limit".into(),
        ));
    }

    let provider = req
        .provider_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cfg.stt_provider);
    let lang = req
        .language_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cfg.stt_language);

    match provider {
        "native_rust" => {
            let models_root = req.models_root.clone().ok_or_else(|| {
                ZenkoError::Provider("models_root required for built-in local STT".into())
            })?;
            let model_id = req
                .model_override
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&cfg.active_local_stt_model)
                .to_string();
            transcribe_native_stt_with_lang(
                models_root,
                model_id,
                req.audio_bytes.clone(),
                lang.to_string(),
                cfg.stt_idle_unload_secs,
            )
            .await
        }
        "groq" => {
            let key = secret_str(&keys.groq).ok_or_else(|| {
                ZenkoError::Provider("GROQ_API_KEY not configured in Settings -> Voice".into())
            })?;
            const GROQ_MODELS: &[&str] = &[
                "whisper-large-v3-turbo",
                "whisper-large-v3",
                "distil-whisper-large-v3-en",
            ];
            let model = match GROQ_MODELS.contains(&cfg.stt_model.trim()) {
                true => cfg.stt_model.trim(),
                false => "whisper-large-v3-turbo",
            };
            transcribe_openai_multipart(
                VOICE_GROQ_STT_URL,
                Some(key),
                None,
                model,
                lang,
                &req.audio_bytes,
                &req.filename,
                &req.mime_type,
                "groq",
            )
            .await
        }
        "sarvam" => {
            let key = secret_str(&keys.sarvam).ok_or_else(|| {
                ZenkoError::Provider("SARVAM_API_KEY not configured in Settings -> Voice".into())
            })?;
            let lang_code = match lang {
                "ta" | "ta-IN" => "ta-IN",
                "en" | "en-US" | "en-IN" => "en-IN",
                _ => "unknown",
            };
            let model = match cfg.stt_model.trim() {
                m if m.starts_with("saarika:") || m.starts_with("saaras:") => m,
                _ => "saarika:v2.5",
            };
            transcribe_sarvam_stt(
                key,
                model,
                lang_code,
                &req.audio_bytes,
                &req.filename,
                &req.mime_type,
            )
            .await
        }
        "deepgram" => {
            let key = secret_str(&keys.deepgram).ok_or_else(|| {
                ZenkoError::Provider("DEEPGRAM_API_KEY not configured in Settings -> Voice".into())
            })?;
            let model = match cfg.stt_model.trim() {
                m if m.starts_with("nova-") || m == "enhanced" || m == "base" => m,
                _ => "nova-3",
            };
            transcribe_deepgram_stt(key, model, lang, &req.audio_bytes, &req.mime_type).await
        }
        "local_server" => {
            let url = match cfg.stt_local_url.trim().is_empty() {
                true => zenko_core::VOICE_DEFAULT_LOCAL_STT_URL,
                false => cfg.stt_local_url.trim(),
            };
            let model = match cfg.stt_model.trim().is_empty() {
                true => "whisper-1",
                false => cfg.stt_model.trim(),
            };
            transcribe_openai_multipart(
                url,
                secret_str(&keys.custom),
                None,
                model,
                lang,
                &req.audio_bytes,
                &req.filename,
                &req.mime_type,
                "local_server",
            )
            .await
        }
        "openai" => {
            let key = secret_str(&keys.openai)
                .ok_or_else(|| ZenkoError::Provider("OPENAI_API_KEY not configured".into()))?;
            const OPENAI_STT_MODELS: &[&str] =
                &["whisper-1", "gpt-4o-transcribe", "gpt-4o-mini-transcribe"];
            let model = match OPENAI_STT_MODELS.contains(&cfg.stt_model.trim()) {
                true => cfg.stt_model.trim(),
                false => "whisper-1",
            };
            transcribe_openai_multipart(
                VOICE_OPENAI_STT_URL,
                Some(key),
                None,
                model,
                lang,
                &req.audio_bytes,
                &req.filename,
                &req.mime_type,
                "openai",
            )
            .await
        }
        "browser" => Err(ZenkoError::Provider(
            "STT provider is set to Browser Live Dictation".into(),
        )),
        other => Err(ZenkoError::Provider(format!(
            "unsupported STT provider `{other}`"
        ))),
    }
}

#[allow(clippy::too_many_arguments)]
async fn transcribe_openai_multipart(
    url: &str,
    bearer_key: Option<&str>,
    extra_header: Option<(&str, &str)>,
    model: &str,
    lang: &str,
    audio_bytes: &[u8],
    filename: &str,
    mime_type: &str,
    provider_label: &str,
) -> Result<SttResult> {
    let client = build_voice_http_client()?;
    let boundary = format!("----ZenkoVoice{}", new_id());
    let iso_lang = match lang {
        "ta" | "ta-IN" => Some("ta"),
        "en" | "en-US" | "en-IN" => Some("en"),
        _ => None,
    };
    let mut fields: Vec<(&str, &str)> = vec![("model", model)];
    if let Some(l) = iso_lang {
        fields.push(("language", l));
    }
    let body = build_multipart_audio_body(&boundary, &fields, "file", filename, mime_type, audio_bytes);

    let mut builder = client
        .post(url)
        .header(
            reqwest::header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body);
    if let Some(k) = bearer_key.map(str::trim).filter(|s| !s.is_empty()) {
        builder = builder.bearer_auth(k);
    }
    if let Some((hk, hv)) = extra_header {
        builder = builder.header(hk, hv);
    }

    let resp = builder
        .send()
        .await
        .map_err(|e| ZenkoError::Provider(format!("{provider_label} STT request failed: {e}")))?;

    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(ZenkoError::Provider(format!(
            "{provider_label} STT HTTP {code}: {}",
            body.chars().take(240).collect::<String>()
        )));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| ZenkoError::Provider(format!("{provider_label} STT JSON parse failed: {e}")))?;
    let text = val
        .get("text")
        .or_else(|| val.get("transcript"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(SttResult {
        text,
        provider: provider_label.to_string(),
        language: iso_lang.unwrap_or("auto").to_string(),
    })
}

async fn transcribe_sarvam_stt(
    api_key: &str,
    model: &str,
    lang_code: &str,
    audio_bytes: &[u8],
    filename: &str,
    mime_type: &str,
) -> Result<SttResult> {
    let client = build_voice_http_client()?;
    let boundary = format!("----ZenkoSarvam{}", new_id());
    let fields = vec![("model", model), ("language_code", lang_code)];
    let body = build_multipart_audio_body(&boundary, &fields, "file", filename, mime_type, audio_bytes);

    let resp = client
        .post(VOICE_SARVAM_STT_URL)
        .header("api-subscription-key", api_key)
        .header(
            reqwest::header::CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await
        .map_err(|e| ZenkoError::Provider(format!("Sarvam STT request failed: {e}")))?;

    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(ZenkoError::Provider(format!(
            "Sarvam STT HTTP {code}: {}",
            body.chars().take(240).collect::<String>()
        )));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| ZenkoError::Provider(format!("Sarvam STT JSON parse failed: {e}")))?;
    let text = val
        .get("transcript")
        .or_else(|| val.get("text"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(SttResult {
        text,
        provider: "sarvam".into(),
        language: lang_code.to_string(),
    })
}

async fn transcribe_deepgram_stt(
    api_key: &str,
    model: &str,
    lang: &str,
    audio_bytes: &[u8],
    mime_type: &str,
) -> Result<SttResult> {
    let client = build_voice_http_client()?;
    let query = match lang {
        "ta" | "ta-IN" => format!("model={model}&smart_format=true&language=ta"),
        "en" | "en-US" | "en-IN" => format!("model={model}&smart_format=true&language=en"),
        _ => format!("model={model}&smart_format=true&detect_language=true"),
    };
    let url = format!("{VOICE_DEEPGRAM_STT_URL}?{query}");
    let resp = client
        .post(&url)
        .header("Authorization", format!("Token {api_key}"))
        .header(reqwest::header::CONTENT_TYPE, mime_type)
        .body(audio_bytes.to_vec())
        .send()
        .await
        .map_err(|e| ZenkoError::Provider(format!("Deepgram STT request failed: {e}")))?;

    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(ZenkoError::Provider(format!(
            "Deepgram STT HTTP {code}: {}",
            body.chars().take(240).collect::<String>()
        )));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| ZenkoError::Provider(format!("Deepgram STT JSON parse failed: {e}")))?;
    let text = val
        .pointer("/results/channels/0/alternatives/0/transcript")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    Ok(SttResult {
        text,
        provider: "deepgram".into(),
        language: lang.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tamil_detection_markdown_clean_gec_and_multipart() {
        assert!(detect_tamil_script("வணக்கம் நண்பா"));
        assert!(!detect_tamil_script("Hello Zenko world"));
        assert!(detect_tamil_script("Check தமிழ் output"));

        let cleaned = strip_markdown_for_speech(
            "<thought>hidden reasoning</thought>\n## Summary\nCheck [PromptComposer](https://example.com) and https://raw.example.org/file.txt and **fix** `code`.\n| A | B |\n|---|---|\n```rs\nfn main() {}\n```\nDone.",
        );
        assert!(cleaned.contains("Summary"));
        assert!(cleaned.contains("PromptComposer"));
        assert!(!cleaned.contains("hidden reasoning"));
        assert!(!cleaned.contains("fn main"));
        assert!(!cleaned.contains("https://example.com"));
        assert!(!cleaned.contains("raw.example.org"));
        assert!(!cleaned.contains("| A |"));

        let gec = compute_edge_sec_ms_gec(1_700_000_000);
        assert_eq!(gec.len(), 64);
        assert!(gec.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()));

        let body = build_multipart_audio_body(
            "BOUND123",
            &[("model", "whisper-large-v3-turbo")],
            "file",
            "clip.webm",
            "audio/webm",
            b"RIFFdata",
        );
        let s = String::from_utf8_lossy(&body);
        assert!(s.contains("--BOUND123\r\n"));
        assert!(s.contains("name=\"model\""));
        assert!(s.contains("filename=\"clip.webm\""));
        assert!(s.contains("RIFFdata"));
    }

    #[test]
    fn gemini_wav_header_and_free_tts_helpers() {
        let pcm = [0u8, 1u8, 2u8, 3u8, 4u8, 5u8];
        let wav = wrap_pcm16_mono_wav(&pcm, 24_000);
        assert_eq!(wav.len(), 44 + pcm.len());
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]), 24_000);
        assert_eq!(u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]), 6);
        assert_eq!(&wav[44..], &pcm);

        assert_eq!(parse_pcm_sample_rate("audio/L16;codec=pcm;rate=24000"), 24_000);
        assert_eq!(parse_pcm_sample_rate("audio/L16;rate=16000"), 16_000);
        assert_eq!(parse_pcm_sample_rate("audio/pcm"), 24_000);

        assert!(is_uuid_like("f786b574-daa5-4673-aa0c-cbe3e8534c02"));
        assert!(!is_uuid_like("en-US-AriaNeural"));
        assert!(is_elevenlabs_voice_id("21m00Tcm4TlvDq8ikWAM"));
        assert!(!is_elevenlabs_voice_id("en-US-AriaNeural"));

        let clipped = clip_at_word_boundary("one two three four five", 12);
        assert!(clipped.len() <= 12);
        assert_eq!(clipped, "one two");
    }
}
