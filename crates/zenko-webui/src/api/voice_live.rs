//! Real-time WebSocket endpoint (`/api/voice/stt/live`) for Zenko **Voice Flow**.
//!
//! Accepts binary 16 kHz mono little-endian PCM16 frames directly from the browser `AudioWorklet`
//! (zero base64, zero WAV container overhead) and streams stabilized `committed` + `interim`
//! word deltas back over JSON frames using:
//! - Native Rust Candle Whisper direct PCM inference + `AdaptiveSpeechVad` + `LocalAgreement-2`
//! - Native Rust `tokio-tungstenite` Deepgram Nova-3 bidirectional WebSocket proxy (Vault key server-side)
//! - Native Rust VAD + in-memory WAV windowing + `LocalAgreement-2` for Groq, Sarvam, OpenAI & Custom.

use super::voice::{load_voice_keys, voice_models_root};
use super::*;
use axum::extract::ws::{Message as WsMessage, WebSocket, WebSocketUpgrade};
use futures_util::SinkExt as _;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use zenko_core::{
    VOICE_ATD_NANO_MODEL_ID, VOICE_LIVE_MIN_SPEECH_SAMPLES, VOICE_LIVE_SAMPLE_RATE,
    VoiceSttLiveTransport, find_voice_stt_live_profile,
};
use zenko_providers::{
    AdaptiveSpeechVad, AtdNanoSession, CompletedUtterance, DeepgramBridgeCmd, DeepgramBridgeEvent,
    LocalAgreementTracker, UtteranceBoundary, decode_pcm16_le_into, is_atd_nano_installed,
    is_local_voice_model_installed, schedule_atd_idle_reap, spawn_deepgram_live_bridge,
    transcribe_live_pcm_window,
};

#[derive(Deserialize, Default)]
pub struct VoiceLiveQuery {
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub clean_fillers: Option<bool>,
}

#[derive(Deserialize)]
struct LiveClientControl {
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    playing: Option<bool>,
}

async fn send_ws_json(socket: &mut WebSocket, payload: Value) -> bool {
    socket
        .send(WsMessage::Text(payload.to_string().into()))
        .await
        .is_ok()
}

pub async fn api_voice_stt_live_ws(
    ws: WebSocketUpgrade,
    State(state): State<WebState>,
    Query(query): Query<VoiceLiveQuery>,
) -> Response {
    ws.max_message_size(512 * 1024)
        .on_upgrade(move |socket| handle_voice_live_socket(socket, state, query))
}

async fn handle_voice_live_socket(
    mut socket: WebSocket,
    state: WebState,
    query: VoiceLiveQuery,
) {
    let cfg = state.runtime.config();
    let provider = query
        .provider
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cfg.voice.stt_provider)
        .to_string();
    let language = query
        .language
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cfg.voice.stt_language)
        .to_string();
    let clean_fillers = query.clean_fillers.unwrap_or(cfg.voice.stt_clean_fillers);
    let profile = find_voice_stt_live_profile(&provider);
    let keys = load_voice_keys(&state);
    let models_root = voice_models_root(&cfg);

    match profile.transport {
        VoiceSttLiveTransport::BrowserSpeech => {
            let _ = send_ws_json(
                &mut socket,
                json!({
                    "type": "error",
                    "message": "STT provider is set to Browser Live — switch to Built-in Rust Whisper, Groq, or Deepgram for native Rust Voice Flow."
                }),
            )
            .await;
            let _ = socket.close().await;
        }
        VoiceSttLiveTransport::DeepgramWs => {
            run_deepgram_live_session(
                &mut socket,
                &cfg.voice,
                &keys,
                &provider,
                &language,
                profile.endpoint_silence_ms,
                clean_fillers,
            )
            .await;
        }
        VoiceSttLiveTransport::NativePcmWindow | VoiceSttLiveTransport::CloudWavWindow => {
            if profile.transport == VoiceSttLiveTransport::NativePcmWindow
                && !is_local_voice_model_installed(&models_root, &cfg.voice.active_local_stt_model)
            {
                let _ = send_ws_json(
                    &mut socket,
                    json!({
                        "type": "error",
                        "message": format!(
                            "Local Rust Whisper model `{}` is not downloaded yet. Open Settings -> Speech-to-Text and click Download (24–42 MB).",
                            cfg.voice.active_local_stt_model
                        )
                    }),
                )
                .await;
                let _ = socket.close().await;
                return;
            }
            run_windowed_live_session(
                &mut socket,
                cfg.voice,
                keys,
                profile,
                provider,
                language,
                models_root,
                clean_fillers,
            )
            .await;
        }
    }
}

async fn run_deepgram_live_session(
    socket: &mut WebSocket,
    voice_cfg: &zenko_core::VoiceConfig,
    keys: &zenko_providers::VoiceApiKeys,
    provider: &str,
    language: &str,
    endpointing_ms: u32,
    clean_fillers: bool,
) {
    let Some(api_key) = keys
        .deepgram
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    else {
        let _ = send_ws_json(
            socket,
            json!({ "type": "error", "message": "DEEPGRAM_API_KEY not configured in Settings -> Speech-to-Text." }),
        )
        .await;
        let _ = socket.close().await;
        return;
    };

    let (cmd_tx, mut ev_rx) = match spawn_deepgram_live_bridge(
        api_key,
        &voice_cfg.stt_model,
        language,
        endpointing_ms,
        clean_fillers,
    )
    .await
    {
        Ok(pair) => pair,
        Err(e) => {
            let _ = send_ws_json(socket, json!({ "type": "error", "message": e.to_string() })).await;
            let _ = socket.close().await;
            return;
        }
    };

    if !send_ws_json(
        socket,
        json!({
            "type": "ready",
            "provider": provider,
            "transport": "deepgram_ws",
            "sample_rate": VOICE_LIVE_SAMPLE_RATE,
        }),
    )
    .await
    {
        let _ = cmd_tx.send(DeepgramBridgeCmd::Close).await;
        return;
    }

    let mut frame_buf = Vec::with_capacity(1_600);
    let mut stop_sent = false;
    loop {
        tokio::select! {
            ws_in = socket.recv() => {
                match ws_in {
                    Some(Ok(WsMessage::Binary(bin))) => {
                        frame_buf.clear();
                        let metrics = decode_pcm16_le_into(&bin, &mut frame_buf);
                        if cmd_tx.send(DeepgramBridgeCmd::Audio(bin.to_vec())).await.is_err() {
                            break;
                        }
                        let _ = send_ws_json(
                            socket,
                            json!({
                                "type": "vad",
                                "speaking": metrics.rms >= zenko_core::VOICE_LIVE_VAD_MIN_RMS,
                                "rms": metrics.rms,
                            }),
                        )
                        .await;
                    }
                    Some(Ok(WsMessage::Text(txt))) => {
                        if let Ok(ctrl) = serde_json::from_str::<LiveClientControl>(txt.as_str()) {
                            match ctrl.kind.as_str() {
                                "flush" => {
                                    let _ = cmd_tx.send(DeepgramBridgeCmd::Finalize).await;
                                }
                                "stop" => {
                                    stop_sent = true;
                                    let _ = cmd_tx.send(DeepgramBridgeCmd::Finalize).await;
                                    let _ = cmd_tx.send(DeepgramBridgeCmd::Close).await;
                                }
                                _ => {}
                            }
                        }
                    }
                    Some(Ok(WsMessage::Close(_))) | None | Some(Err(_)) => {
                        let _ = cmd_tx.send(DeepgramBridgeCmd::Close).await;
                        break;
                    }
                    _ => {}
                }
            }
            dg_ev = ev_rx.recv() => {
                match dg_ev {
                    Some(DeepgramBridgeEvent::Delta { delta, latency_ms }) => {
                        if !send_ws_json(
                            socket,
                            json!({
                                "type": "delta",
                                "committed": delta.committed,
                                "interim": delta.interim,
                                "latency_ms": latency_ms,
                            }),
                        )
                        .await
                        {
                            break;
                        }
                    }
                    Some(DeepgramBridgeEvent::Error(msg)) => {
                        let _ = send_ws_json(socket, json!({ "type": "error", "message": msg })).await;
                        break;
                    }
                    Some(DeepgramBridgeEvent::Closed) | None => {
                        if stop_sent {
                            let _ = send_ws_json(
                                socket,
                                json!({ "type": "final", "committed": "", "interim": "" }),
                            )
                            .await;
                        }
                        break;
                    }
                }
            }
        }
    }
    let _ = socket.close().await;
}

enum PassKind {
    Incremental,
    Final(UtteranceBoundary),
}

struct PassOutput {
    kind: PassKind,
    text: zenko_core::Result<String>,
    latency_ms: u64,
}

#[allow(clippy::too_many_arguments)]
async fn run_windowed_live_session(
    socket: &mut WebSocket,
    voice_cfg: zenko_core::VoiceConfig,
    keys: zenko_providers::VoiceApiKeys,
    profile: zenko_core::VoiceSttLiveProfile,
    provider: String,
    language: String,
    models_root: std::path::PathBuf,
    clean_fillers: bool,
) {
    let transport_str = match profile.transport {
        VoiceSttLiveTransport::NativePcmWindow => "native_rust_pcm",
        VoiceSttLiveTransport::CloudWavWindow => "cloud_wav_window",
        _ => "window",
    };
    // Optional streaming ATD-Nano neural barge-in & end-of-turn detector (auto-active when installed).
    let atd_session: Option<Arc<Mutex<AtdNanoSession>>> = if is_atd_nano_installed(&models_root) {
        let root_clone = models_root.clone();
        tokio::task::spawn_blocking(move || AtdNanoSession::open(&root_clone))
            .await
            .ok()
            .and_then(|res| res.ok())
            .map(|s| Arc::new(Mutex::new(s)))
    } else {
        None
    };
    let turn_detector_id: Option<&str> = atd_session.as_ref().map(|_| VOICE_ATD_NANO_MODEL_ID);

    if !send_ws_json(
        socket,
        json!({
            "type": "ready",
            "provider": provider,
            "transport": transport_str,
            "sample_rate": VOICE_LIVE_SAMPLE_RATE,
            "turn_detector": turn_detector_id,
        }),
    )
    .await
    {
        return;
    }

    let mut vad = AdaptiveSpeechVad::new(profile.endpoint_silence_ms, profile.max_window_samples);
    let mut tracker = LocalAgreementTracker::new();
    let mut decode_buf = Vec::with_capacity(2_048);
    let mut pending_final: VecDeque<CompletedUtterance> = VecDeque::with_capacity(4);
    let mut in_flight: Option<tokio::task::JoinHandle<PassOutput>> = None;
    let mut stop_requested = false;
    let mut assistant_playing = false;
    let mut last_vad_speaking = false;
    let mut vad_frame_tick: u32 = 0;

    let spawn_pass = |kind: PassKind,
                      pcm: Vec<f32>,
                      voice_cfg: zenko_core::VoiceConfig,
                      keys: zenko_providers::VoiceApiKeys,
                      provider: String,
                      language: String,
                      models_root: std::path::PathBuf|
     -> tokio::task::JoinHandle<PassOutput> {
        let is_final = matches!(kind, PassKind::Final(_));
        tokio::spawn(async move {
            let started = Instant::now();
            let res = transcribe_live_pcm_window(
                &voice_cfg,
                &keys,
                profile,
                &provider,
                &language,
                models_root,
                pcm,
                is_final,
            )
            .await
            .map(|r| r.text);
            PassOutput {
                kind,
                text: res,
                latency_ms: started.elapsed().as_millis() as u64,
            }
        })
    };

    loop {
        // Dispatch next pass strictly with concurrency = 1 (finalized utterances take priority).
        if in_flight.is_none() {
            if let Some(done_utt) = pending_final.pop_front() {
                in_flight = Some(spawn_pass(
                    PassKind::Final(done_utt.boundary),
                    done_utt.samples,
                    voice_cfg.clone(),
                    keys.clone(),
                    provider.clone(),
                    language.clone(),
                    models_root.clone(),
                ));
            } else if stop_requested {
                let tail = tracker.finalize_utterance("", clean_fillers, false);
                let _ = send_ws_json(
                    socket,
                    json!({
                        "type": "final",
                        "committed": tail.committed,
                        "interim": "",
                    }),
                )
                .await;
                break;
            }
        }

        tokio::select! {
            ws_in = socket.recv() => {
                match ws_in {
                    Some(Ok(WsMessage::Binary(bin))) => {
                        if stop_requested {
                            continue;
                        }
                        decode_buf.clear();
                        let metrics = decode_pcm16_le_into(&bin, &mut decode_buf);
                        let outcome = vad.feed_frame(&decode_buf, metrics);
                        vad_frame_tick = vad_frame_tick.wrapping_add(1);

                        if outcome.speaking != last_vad_speaking || vad_frame_tick.is_multiple_of(2) {
                            last_vad_speaking = outcome.speaking;
                            if !send_ws_json(
                                socket,
                                json!({
                                    "type": "vad",
                                    "speaking": outcome.speaking,
                                    "rms": outcome.rms,
                                }),
                            )
                            .await
                            {
                                break;
                            }
                        }

                        if let Some(done_utt) = outcome.completed {
                            if pending_final.len() < 4 {
                                pending_final.push_back(done_utt);
                            }
                        } else if in_flight.is_none()
                            && outcome.speaking
                            && outcome.active_samples >= VOICE_LIVE_MIN_SPEECH_SAMPLES
                            && outcome.samples_since_last_pass >= profile.step_samples
                        {
                            let snap = vad.snapshot_active();
                            vad.mark_pass_dispatched();
                            in_flight = Some(spawn_pass(
                                PassKind::Incremental,
                                snap,
                                voice_cfg.clone(),
                                keys.clone(),
                                provider.clone(),
                                language.clone(),
                                models_root.clone(),
                            ));
                        }

                        // Advance ATD-Nano neural barge-in & semantic end-of-turn detector (320ms ticks).
                        if let Some(ref atd_arc) = atd_session {
                            let atd_ref = Arc::clone(atd_arc);
                            let pcm_copy = decode_buf.clone();
                            let playing_now = assistant_playing;
                            if let Ok(Ok(decisions)) = tokio::task::spawn_blocking(move || {
                                let mut guard = atd_ref.lock().map_err(|_| {
                                    zenko_core::ZenkoError::Provider("ATD-Nano lock poisoned".into())
                                })?;
                                guard.push_pcm(&pcm_copy, playing_now)
                            })
                            .await
                            {
                                for dec in decisions {
                                    if !send_ws_json(
                                        socket,
                                        json!({
                                            "type": "turn",
                                            "event": dec.event_name,
                                            "raw_event": dec.raw_event_name,
                                            "stop_playback": dec.stop_playback,
                                            "commit_turn": dec.commit_turn,
                                            "silence_timeout": dec.silence_timeout,
                                            "step_ms": dec.step_ms,
                                        }),
                                    )
                                    .await
                                    {
                                        break;
                                    }
                                    if dec.commit_turn
                                        && pending_final.len() < 4
                                        && vad.active_len() >= VOICE_LIVE_MIN_SPEECH_SAMPLES
                                        && let Some(rem) = vad.drain_remaining()
                                    {
                                        pending_final.push_back(CompletedUtterance {
                                            boundary: UtteranceBoundary::Endpoint,
                                            samples: rem,
                                        });
                                    }
                                }
                            }
                        }
                    }
                    Some(Ok(WsMessage::Text(txt))) => {
                        if let Ok(ctrl) = serde_json::from_str::<LiveClientControl>(txt.as_str()) {
                            match ctrl.kind.as_str() {
                                "assistant_state" => {
                                    assistant_playing = ctrl.playing.unwrap_or(false);
                                }
                                "flush" => {
                                    if let Some(rem) = vad.drain_remaining() {
                                        pending_final.push_back(CompletedUtterance {
                                            boundary: UtteranceBoundary::Endpoint,
                                            samples: rem,
                                        });
                                    }
                                }
                                "stop" => {
                                    stop_requested = true;
                                    if let Some(rem) = vad.drain_remaining() {
                                        pending_final.push_back(CompletedUtterance {
                                            boundary: UtteranceBoundary::Endpoint,
                                            samples: rem,
                                        });
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    Some(Ok(WsMessage::Close(_))) | None | Some(Err(_)) => {
                        break;
                    }
                    _ => {}
                }
            }
            done = async {
                match in_flight.as_mut() {
                    Some(handle) => Some(handle.await),
                    None => std::future::pending().await,
                }
            } => {
                in_flight = None;
                let Some(Ok(out)) = done else {
                    continue;
                };
                match out.text {
                    Ok(raw_text) => {
                        let (delta, is_utt_end) = match out.kind {
                            PassKind::Incremental => {
                                (tracker.push_hypothesis(&raw_text, clean_fillers), false)
                            }
                            PassKind::Final(boundary) => {
                                let keep_tail = boundary == UtteranceBoundary::Rollover;
                                (tracker.finalize_utterance(&raw_text, clean_fillers, keep_tail), true)
                            }
                        };
                        if !delta.committed.is_empty() || !delta.interim.is_empty() || is_utt_end {
                            if !send_ws_json(
                                socket,
                                json!({
                                    "type": "delta",
                                    "committed": delta.committed,
                                    "interim": delta.interim,
                                    "speaking": vad.is_speaking(),
                                    "utterance_end": is_utt_end,
                                    "latency_ms": out.latency_ms,
                                }),
                            )
                            .await
                            {
                                break;
                            }
                        }
                    }
                    Err(e) => {
                        let _ = send_ws_json(
                            socket,
                            json!({ "type": "error", "message": e.to_string() }),
                        )
                        .await;
                        break;
                    }
                }

                // Coalescing catch-up: if at least one step of fresh speech accumulated while the worker ran, fire immediately.
                if !stop_requested
                    && pending_final.is_empty()
                    && vad.is_speaking()
                    && vad.active_len() >= VOICE_LIVE_MIN_SPEECH_SAMPLES
                    && vad.samples_since_last_pass() >= profile.step_samples
                {
                    let snap = vad.snapshot_active();
                    vad.mark_pass_dispatched();
                    in_flight = Some(spawn_pass(
                        PassKind::Incremental,
                        snap,
                        voice_cfg.clone(),
                        keys.clone(),
                        provider.clone(),
                        language.clone(),
                        models_root.clone(),
                    ));
                }
            }
        }
    }

    if let Some(handle) = in_flight.take() {
        handle.abort();
    }
    if atd_session.is_some() {
        schedule_atd_idle_reap(voice_cfg.stt_idle_unload_secs);
    }
    let _ = socket.close().await;
}
