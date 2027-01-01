//! Native Rust real-time **Voice Flow** streaming Speech-to-Text engine.
//!
//! Zero regex, zero `if/else` ladders, bounded low-RAM ring buffers:
//! - Single-pass little-endian PCM16 → `f32` decoder + RMS energy & Zero-Crossing Rate (ZCR).
//! - `AdaptiveSpeechVad`: EMA ambient noise-floor tracking, 300 ms circular pre-roll ring so
//!   onset consonants are never clipped, silence gating (0% inference cost during silence),
//!   650 ms pause endpointing, and 12 s bounded rollover with 2 s overlap.
//! - `LocalAgreementTracker`: deterministic word-level Longest Common Prefix (LCP) stabilizer
//!   (LocalAgreement-2) with rollover overlap deduplication and zero-regex filler-word cleanup.
//! - Direct zero-WAV-overhead in-process Candle Whisper path (`native_rust`), true bidirectional
//!   `tokio-tungstenite` TLS WebSocket proxy for Deepgram Nova-3, and in-memory WAV windowing for
//!   Groq, Sarvam, OpenAI, and Custom endpoints.

use crate::native_voice::{encode_pcm16_mono_wav, transcribe_native_pcm_16k_with_lang};
use crate::voice::{SttRequest, SttResult, VoiceApiKeys, transcribe_audio};
use futures_util::{SinkExt as _, StreamExt as _};
use serde::Serialize;
use serde_json::Value;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::{Duration, Instant};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message as TungsteniteMsg;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use url::Url;
use zenko_core::{
    Result, VOICE_DEEPGRAM_LIVE_WS_URL, VOICE_LIVE_FILLER_WORDS, VOICE_LIVE_PREROLL_SAMPLES,
    VOICE_LIVE_ROLLOVER_KEEP_SAMPLES, VOICE_LIVE_SAMPLE_RATE, VOICE_LIVE_VAD_MAX_ZCR,
    VOICE_LIVE_VAD_MIN_RMS, VOICE_LIVE_VAD_NOISE_EMA_ALPHA, VOICE_LIVE_VAD_NOISE_MULT,
    VoiceConfig, VoiceSttLiveProfile, VoiceSttLiveTransport, ZenkoError,
};

pub type DeepgramWsStream = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Instantaneous acoustic metrics computed during PCM16 decoding.
#[derive(Debug, Clone, Copy, Default)]
pub struct PcmFrameMetrics {
    pub sample_count: usize,
    pub rms: f32,
    pub zcr: f32,
}

/// Decodes raw little-endian 16-bit signed mono PCM bytes into `out` while computing RMS energy
/// and Zero-Crossing Rate (ZCR) in a single cache-friendly pass.
pub fn decode_pcm16_le_into(bytes: &[u8], out: &mut Vec<f32>) -> PcmFrameMetrics {
    let sample_count = bytes.len() / 2;
    if sample_count == 0 {
        return PcmFrameMetrics::default();
    }
    out.reserve(sample_count);
    let mut sum_sq = 0.0_f64;
    let mut zero_crossings = 0usize;
    let mut prev_pos = false;

    for (idx, chunk) in bytes.chunks_exact(2).enumerate() {
        let raw = i16::from_le_bytes([chunk[0], chunk[1]]);
        let sample = (raw as f32) * (1.0_f32 / 32768.0_f32);
        out.push(sample);
        sum_sq += (sample as f64) * (sample as f64);
        let cur_pos = sample >= 0.0;
        if idx > 0 && cur_pos != prev_pos {
            zero_crossings += 1;
        }
        prev_pos = cur_pos;
    }

    let rms = ((sum_sq / sample_count as f64).sqrt()) as f32;
    let zcr = match sample_count > 1 {
        true => (zero_crossings as f32) / ((sample_count - 1) as f32),
        false => 0.0,
    };
    PcmFrameMetrics {
        sample_count,
        rms,
        zcr,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VadPhase {
    Silent,
    Speaking,
    TrailingSilence,
}

/// Reason a live speech window finished and should be flushed to a final pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UtteranceBoundary {
    /// Clean pause >= `endpoint_silence_ms`: commit all words and reset completely.
    Endpoint,
    /// Continuous monologue hit `max_window_samples`: commit and preserve overlap tail.
    Rollover,
}

#[derive(Debug, Clone)]
pub struct CompletedUtterance {
    pub boundary: UtteranceBoundary,
    pub samples: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct VadFeedOutcome {
    pub speaking: bool,
    pub rms: f32,
    pub active_samples: usize,
    pub samples_since_last_pass: usize,
    pub completed: Option<CompletedUtterance>,
}

/// Bounded-RAM adaptive voice activity detector with 300 ms pre-roll ring buffer.
pub struct AdaptiveSpeechVad {
    phase: VadPhase,
    noise_floor_rms: f32,
    preroll: VecDeque<f32>,
    active_buf: Vec<f32>,
    samples_since_pass: usize,
    trailing_silence_samples: usize,
    endpoint_silence_samples: usize,
    max_window_samples: usize,
    rollover_keep_samples: usize,
}

impl AdaptiveSpeechVad {
    pub fn new(endpoint_silence_ms: u32, max_window_samples: usize) -> Self {
        let endpoint_silence_samples =
            ((VOICE_LIVE_SAMPLE_RATE as u64 * endpoint_silence_ms as u64) / 1000) as usize;
        let bounded_max = max_window_samples.max(VOICE_LIVE_PREROLL_SAMPLES * 2);
        let rollover_keep = VOICE_LIVE_ROLLOVER_KEEP_SAMPLES.min(bounded_max / 3);
        Self {
            phase: VadPhase::Silent,
            noise_floor_rms: VOICE_LIVE_VAD_MIN_RMS * 0.4,
            preroll: VecDeque::with_capacity(VOICE_LIVE_PREROLL_SAMPLES),
            active_buf: Vec::with_capacity(bounded_max.min(64_000)),
            samples_since_pass: 0,
            trailing_silence_samples: 0,
            endpoint_silence_samples: endpoint_silence_samples.max(1_600),
            max_window_samples: bounded_max,
            rollover_keep_samples: rollover_keep,
        }
    }

    pub fn is_speaking(&self) -> bool {
        matches!(self.phase, VadPhase::Speaking | VadPhase::TrailingSilence)
    }

    pub fn active_len(&self) -> usize {
        self.active_buf.len()
    }

    pub fn samples_since_last_pass(&self) -> usize {
        self.samples_since_pass
    }

    /// Marks that an incremental streaming pass was launched on the current buffer.
    pub fn mark_pass_dispatched(&mut self) {
        self.samples_since_pass = 0;
    }

    /// Snapshots the active speech buffer without resetting it (used for incremental passes).
    pub fn snapshot_active(&self) -> Vec<f32> {
        self.active_buf.clone()
    }

    /// Drains any remaining active speech when the user clicks Done/Stop.
    pub fn drain_remaining(&mut self) -> Option<Vec<f32>> {
        self.phase = VadPhase::Silent;
        self.samples_since_pass = 0;
        self.trailing_silence_samples = 0;
        match self.active_buf.is_empty() {
            true => None,
            false => Some(std::mem::take(&mut self.active_buf)),
        }
    }

    fn push_preroll(&mut self, frame: &[f32]) {
        for &s in frame {
            if self.preroll.len() >= VOICE_LIVE_PREROLL_SAMPLES {
                self.preroll.pop_front();
            }
            self.preroll.push_back(s);
        }
    }

    /// Feeds one decoded 16 kHz mono `f32` frame + its acoustic metrics through the VAD FSM.
    pub fn feed_frame(&mut self, frame: &[f32], metrics: PcmFrameMetrics) -> VadFeedOutcome {
        if frame.is_empty() {
            return VadFeedOutcome {
                speaking: self.is_speaking(),
                rms: 0.0,
                active_samples: self.active_buf.len(),
                samples_since_last_pass: self.samples_since_pass,
                completed: None,
            };
        }

        let threshold = VOICE_LIVE_VAD_MIN_RMS.max(self.noise_floor_rms * VOICE_LIVE_VAD_NOISE_MULT);
        let frame_is_speech = metrics.rms >= threshold && metrics.zcr <= VOICE_LIVE_VAD_MAX_ZCR;

        let mut completed: Option<CompletedUtterance> = None;

        match (self.phase, frame_is_speech) {
            (VadPhase::Silent, false) => {
                // Adapt ambient noise floor slowly during silence (clamped so loud spikes don't deafen VAD).
                let clamped = metrics.rms.min(VOICE_LIVE_VAD_MIN_RMS * 1.5);
                self.noise_floor_rms = self.noise_floor_rms * (1.0 - VOICE_LIVE_VAD_NOISE_EMA_ALPHA)
                    + clamped * VOICE_LIVE_VAD_NOISE_EMA_ALPHA;
                self.push_preroll(frame);
            }
            (VadPhase::Silent, true) => {
                self.phase = VadPhase::Speaking;
                self.trailing_silence_samples = 0;
                self.active_buf.clear();
                self.active_buf.extend(self.preroll.drain(..));
                self.active_buf.extend_from_slice(frame);
                self.samples_since_pass = self.active_buf.len();
            }
            (VadPhase::Speaking | VadPhase::TrailingSilence, true) => {
                self.phase = VadPhase::Speaking;
                self.trailing_silence_samples = 0;
                self.active_buf.extend_from_slice(frame);
                self.samples_since_pass = self.samples_since_pass.saturating_add(frame.len());
            }
            (VadPhase::Speaking | VadPhase::TrailingSilence, false) => {
                self.phase = VadPhase::TrailingSilence;
                self.active_buf.extend_from_slice(frame);
                self.trailing_silence_samples =
                    self.trailing_silence_samples.saturating_add(frame.len());
                self.samples_since_pass = self.samples_since_pass.saturating_add(frame.len());

                if self.trailing_silence_samples >= self.endpoint_silence_samples {
                    let samples = std::mem::take(&mut self.active_buf);
                    self.phase = VadPhase::Silent;
                    self.trailing_silence_samples = 0;
                    self.samples_since_pass = 0;
                    self.preroll.clear();
                    completed = Some(CompletedUtterance {
                        boundary: UtteranceBoundary::Endpoint,
                        samples,
                    });
                }
            }
        }

        // Enforce strict bounded active window for continuous monologues (>12s) with 2s overlap tail.
        if completed.is_none() && self.active_buf.len() >= self.max_window_samples {
            let full = std::mem::take(&mut self.active_buf);
            let keep_start = full.len().saturating_sub(self.rollover_keep_samples);
            self.active_buf.extend_from_slice(&full[keep_start..]);
            self.samples_since_pass = 0;
            self.trailing_silence_samples = 0;
            completed = Some(CompletedUtterance {
                boundary: UtteranceBoundary::Rollover,
                samples: full,
            });
        }

        VadFeedOutcome {
            speaking: self.is_speaking(),
            rms: metrics.rms,
            active_samples: self.active_buf.len(),
            samples_since_last_pass: self.samples_since_pass,
            completed,
        }
    }
}

#[derive(Debug, Clone)]
struct WordToken {
    display: String,
    key: String,
}

fn normalize_word_key(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_alphanumeric() || *c == '\'')
        .flat_map(char::to_lowercase)
        .collect()
}

fn tokenize_words(text: &str) -> Vec<WordToken> {
    text.split_whitespace()
        .filter_map(|w| {
            let key = normalize_word_key(w);
            match key.is_empty() {
                true => None,
                false => Some(WordToken {
                    display: w.to_string(),
                    key,
                }),
            }
        })
        .collect()
}

/// Deterministic zero-regex hesitation filler cleaner (`um`, `uh`, `umm`, `er`, `erm`, `hmm`).
/// Strips standalone filler tokens while leaving real words (`umbrella`, `error`, `summary`) untouched.
pub fn clean_live_fillers(input: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    for raw in input.split_whitespace() {
        let key = normalize_word_key(raw);
        let is_filler = !key.is_empty() && VOICE_LIVE_FILLER_WORDS.contains(&key.as_str());
        if !is_filler {
            kept.push(raw);
        }
    }
    kept.join(" ")
}

/// Incremental delta emitted to the browser composer on every live pass.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LiveSttDelta {
    /// Newly locked words to append permanently into the prompt textarea.
    pub committed: String,
    /// Unconfirmed trailing words rendered inline as subtle ghost text.
    pub interim: String,
}

/// Pure-Rust `LocalAgreement-2` word-level Longest Common Prefix (LCP) stabilizer.
///
/// Compares two consecutive hypotheses over the sliding speech window:
/// words agreed identically by two consecutive passes are locked into `committed`, while the
/// volatile tail remains in `interim` until confirmed or flushed at an utterance endpoint.
#[derive(Debug, Default)]
pub struct LocalAgreementTracker {
    committed_keys: Vec<String>,
    prev_hyp: Vec<WordToken>,
    rollover_tail_keys: Vec<String>,
}

impl LocalAgreementTracker {
    pub fn new() -> Self {
        Self::default()
    }

    fn strip_rollover_overlap(&self, words: Vec<WordToken>) -> Vec<WordToken> {
        if self.rollover_tail_keys.is_empty() || words.is_empty() {
            return words;
        }
        let max_k = self.rollover_tail_keys.len().min(words.len());
        for k in (1..=max_k).rev() {
            let tail_slice = &self.rollover_tail_keys[self.rollover_tail_keys.len() - k..];
            let head_matches = tail_slice
                .iter()
                .zip(words.iter().take(k))
                .all(|(a, b)| a == &b.key);
            if head_matches {
                return words.into_iter().skip(k).collect();
            }
        }
        words
    }

    fn prepare_words(&self, raw_text: &str, clean_fillers: bool) -> Vec<WordToken> {
        let cleaned = match clean_fillers {
            true => clean_live_fillers(raw_text),
            false => raw_text.trim().to_string(),
        };
        let words = tokenize_words(&cleaned);
        match self.committed_keys.is_empty() {
            true => self.strip_rollover_overlap(words),
            false => words,
        }
    }

    /// Processes a live streaming hypothesis and returns any newly stabilized words + muted tail.
    pub fn push_hypothesis(&mut self, raw_text: &str, clean_fillers: bool) -> LiveSttDelta {
        let curr = self.prepare_words(raw_text, clean_fillers);
        if curr.is_empty() {
            return LiveSttDelta::default();
        }

        let committed_len = self.committed_keys.len();

        // Find longest common prefix between `prev_hyp` and `curr` starting at `committed_len`.
        let mut lcp_end = committed_len.min(curr.len()).min(self.prev_hyp.len());
        while lcp_end < curr.len()
            && lcp_end < self.prev_hyp.len()
            && curr[lcp_end].key == self.prev_hyp[lcp_end].key
        {
            lcp_end += 1;
        }

        let newly_committed = match lcp_end > committed_len {
            true => {
                let mut out = Vec::with_capacity(lcp_end - committed_len);
                for tok in &curr[committed_len..lcp_end] {
                    self.committed_keys.push(tok.key.clone());
                    out.push(tok.display.as_str());
                }
                out.join(" ")
            }
            false => String::new(),
        };

        let interim_start = self.committed_keys.len().min(curr.len());
        let interim = curr[interim_start..]
            .iter()
            .map(|t| t.display.as_str())
            .collect::<Vec<_>>()
            .join(" ");

        self.prev_hyp = curr;

        LiveSttDelta {
            committed: newly_committed,
            interim,
        }
    }

    /// Commits all remaining unconfirmed words at an endpoint pause, rollover, or Stop event.
    pub fn finalize_utterance(
        &mut self,
        raw_text: &str,
        clean_fillers: bool,
        keep_rollover_tail: bool,
    ) -> LiveSttDelta {
        let final_words = {
            let parsed = self.prepare_words(raw_text, clean_fillers);
            match parsed.is_empty() {
                true => std::mem::take(&mut self.prev_hyp),
                false => parsed,
            }
        };

        let start = self.committed_keys.len().min(final_words.len());
        let mut committed_parts: Vec<&str> = Vec::with_capacity(final_words.len() - start);
        for tok in &final_words[start..] {
            self.committed_keys.push(tok.key.clone());
            committed_parts.push(tok.display.as_str());
        }
        let committed = committed_parts.join(" ");

        if keep_rollover_tail {
            let tail_start = self.committed_keys.len().saturating_sub(8);
            self.rollover_tail_keys = self.committed_keys[tail_start..].to_vec();
        } else {
            self.rollover_tail_keys.clear();
        }
        self.committed_keys.clear();
        self.prev_hyp.clear();

        LiveSttDelta {
            committed,
            interim: String::new(),
        }
    }
}

/// Runs one live transcription pass over a 16 kHz mono `f32` PCM speech window.
///
/// - `native_rust`: zero WAV encode/decode overhead — feeds `pcm_16k` directly into Candle Whisper.
/// - Cloud / local HTTP providers (`groq`, `sarvam`, `openai`, `local_server`): encodes a compact
///   in-memory 16 kHz mono WAV and reuses `transcribe_audio`.
#[allow(clippy::too_many_arguments)]
pub async fn transcribe_live_pcm_window(
    cfg: &VoiceConfig,
    keys: &VoiceApiKeys,
    profile: VoiceSttLiveProfile,
    provider_id: &str,
    language: &str,
    models_root: PathBuf,
    pcm_16k: Vec<f32>,
    is_final_pass: bool,
) -> Result<SttResult> {
    if pcm_16k.is_empty() {
        return Ok(SttResult {
            text: String::new(),
            provider: provider_id.to_string(),
            language: language.to_string(),
        });
    }

    match profile.transport {
        VoiceSttLiveTransport::NativePcmWindow => {
            transcribe_native_pcm_16k_with_lang(
                models_root,
                cfg.active_local_stt_model.clone(),
                pcm_16k,
                language.to_string(),
                cfg.stt_idle_unload_secs,
                !is_final_pass,
            )
            .await
        }
        VoiceSttLiveTransport::CloudWavWindow => {
            let wav_bytes = encode_pcm16_mono_wav(&pcm_16k, VOICE_LIVE_SAMPLE_RATE);
            let req = SttRequest {
                audio_bytes: wav_bytes,
                mime_type: "audio/wav".into(),
                filename: "live_flow.wav".into(),
                provider_override: Some(provider_id.to_string()),
                model_override: None,
                language_override: Some(language.to_string()),
                models_root: Some(models_root),
            };
            transcribe_audio(cfg, keys, &req).await
        }
        VoiceSttLiveTransport::DeepgramWs => Err(ZenkoError::Provider(
            "Deepgram live mode uses direct WebSocket streaming".into(),
        )),
        VoiceSttLiveTransport::BrowserSpeech => Err(ZenkoError::Provider(
            "Browser SpeechRecognition runs client-side".into(),
        )),
    }
}

/// Opens an authenticated TLS WebSocket directly to Deepgram Nova-3 (`VOICE_DEEPGRAM_LIVE_WS_URL`)
/// so the encrypted Vault API key never leaves Rust.
pub async fn connect_deepgram_live_ws(
    api_key: &str,
    model: &str,
    language: &str,
    endpointing_ms: u32,
) -> Result<DeepgramWsStream> {
    let mut url = Url::parse(VOICE_DEEPGRAM_LIVE_WS_URL)
        .map_err(|e| ZenkoError::Provider(format!("invalid Deepgram WS URL: {e}")))?;
    let resolved_model = match model.trim() {
        m if m.starts_with("nova-") || m == "enhanced" || m == "base" => m,
        _ => "nova-3",
    };
    {
        let mut pairs = url.query_pairs_mut();
        pairs.append_pair("model", resolved_model);
        pairs.append_pair("encoding", "linear16");
        pairs.append_pair("sample_rate", &VOICE_LIVE_SAMPLE_RATE.to_string());
        pairs.append_pair("channels", "1");
        pairs.append_pair("interim_results", "true");
        pairs.append_pair("smart_format", "true");
        pairs.append_pair("punctuate", "true");
        pairs.append_pair("endpointing", &endpointing_ms.to_string());
        match language.trim() {
            "ta" | "ta-IN" => {
                pairs.append_pair("language", "ta");
            }
            "en" | "en-US" | "en-IN" => {
                pairs.append_pair("language", "en");
            }
            _ => {
                pairs.append_pair("language", "multi");
            }
        }
    }

    let mut request = url
        .as_str()
        .into_client_request()
        .map_err(|e| ZenkoError::Provider(format!("Deepgram WS request build failed: {e}")))?;
    let auth_hdr = format!("Token {}", api_key.trim())
        .parse()
        .map_err(|e| ZenkoError::Provider(format!("invalid Deepgram Authorization header: {e}")))?;
    request.headers_mut().insert("Authorization", auth_hdr);

    let (ws, _) = tokio::time::timeout(
        Duration::from_secs(12),
        tokio_tungstenite::connect_async(request),
    )
    .await
    .map_err(|_| ZenkoError::Provider("Deepgram live WebSocket timed out".into()))?
    .map_err(|e| ZenkoError::Provider(format!("Deepgram live WebSocket connect failed: {e}")))?;
    Ok(ws)
}

/// Parses a Deepgram Nova-3 WebSocket JSON `Results` message into a unified `LiveSttDelta`.
pub fn parse_deepgram_live_message(payload: &str, clean_fillers: bool) -> Option<LiveSttDelta> {
    let json: Value = serde_json::from_str(payload).ok()?;
    if json.get("type").and_then(Value::as_str) != Some("Results") {
        return None;
    }
    let raw = json
        .get("channel")
        .and_then(|c| c.get("alternatives"))
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|alt| alt.get("transcript"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if raw.is_empty() {
        return None;
    }
    let text = match clean_fillers {
        true => clean_live_fillers(raw),
        false => raw.to_string(),
    };
    if text.is_empty() {
        return None;
    }
    let is_final = json
        .get("is_final")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    match is_final {
        true => Some(LiveSttDelta {
            committed: text,
            interim: String::new(),
        }),
        false => Some(LiveSttDelta {
            committed: String::new(),
            interim: text,
        }),
    }
}

/// Commands sent from a WebUI WebSocket session to the encapsulated Deepgram live WS bridge.
#[derive(Debug)]
pub enum DeepgramBridgeCmd {
    Audio(Vec<u8>),
    Finalize,
    Close,
}

/// Events emitted from the Deepgram live WS bridge back to the WebUI WebSocket handler.
#[derive(Debug)]
pub enum DeepgramBridgeEvent {
    Delta { delta: LiveSttDelta, latency_ms: u64 },
    Error(String),
    Closed,
}

/// Spawns a bounded-channel full-duplex TLS bridge to Deepgram Nova-3 live streaming WS so
/// downstream crates (`zenko-webui`) need zero `tokio-tungstenite` dependency and Vault keys
/// never leave Rust.
pub async fn spawn_deepgram_live_bridge(
    api_key: &str,
    model: &str,
    language: &str,
    endpointing_ms: u32,
    clean_fillers: bool,
) -> Result<(
    tokio::sync::mpsc::Sender<DeepgramBridgeCmd>,
    tokio::sync::mpsc::Receiver<DeepgramBridgeEvent>,
)> {
    let ws = connect_deepgram_live_ws(api_key, model, language, endpointing_ms).await?;
    let (mut ws_tx, mut ws_rx) = ws.split();
    let (cmd_tx, mut cmd_rx) = tokio::sync::mpsc::channel::<DeepgramBridgeCmd>(64);
    let (ev_tx, ev_rx) = tokio::sync::mpsc::channel::<DeepgramBridgeEvent>(64);

    let last_audio_sent = std::sync::Arc::new(std::sync::Mutex::new(Instant::now()));
    let last_sent_writer = last_audio_sent.clone();
    let ev_tx_err = ev_tx.clone();

    tokio::spawn(async move {
        while let Some(cmd) = cmd_rx.recv().await {
            let res = match cmd {
                DeepgramBridgeCmd::Audio(bytes) => {
                    if let Ok(mut ts) = last_sent_writer.lock() {
                        *ts = Instant::now();
                    }
                    ws_tx.send(TungsteniteMsg::Binary(bytes.into())).await
                }
                DeepgramBridgeCmd::Finalize => {
                    ws_tx
                        .send(TungsteniteMsg::Text(r#"{"type":"Finalize"}"#.into()))
                        .await
                }
                DeepgramBridgeCmd::Close => {
                    let _ = ws_tx
                        .send(TungsteniteMsg::Text(r#"{"type":"CloseStream"}"#.into()))
                        .await;
                    let _ = ws_tx.close().await;
                    break;
                }
            };
            if let Err(e) = res {
                let _ = ev_tx_err
                    .send(DeepgramBridgeEvent::Error(format!(
                        "Deepgram WS send failed: {e}"
                    )))
                    .await;
                break;
            }
        }
    });

    tokio::spawn(async move {
        while let Some(msg) = ws_rx.next().await {
            match msg {
                Ok(TungsteniteMsg::Text(txt)) => {
                    if let Some(delta) = parse_deepgram_live_message(txt.as_str(), clean_fillers) {
                        let latency_ms = last_audio_sent
                            .lock()
                            .map(|ts| ts.elapsed().as_millis() as u64)
                            .unwrap_or(0);
                        if ev_tx
                            .send(DeepgramBridgeEvent::Delta { delta, latency_ms })
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                }
                Ok(TungsteniteMsg::Close(_)) => break,
                Ok(_) => {}
                Err(e) => {
                    let _ = ev_tx
                        .send(DeepgramBridgeEvent::Error(format!(
                            "Deepgram WS read failed: {e}"
                        )))
                        .await;
                    break;
                }
            }
        }
        let _ = ev_tx.send(DeepgramBridgeEvent::Closed).await;
    });

    Ok((cmd_tx, ev_rx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn sine_pcm16_bytes(samples: usize, freq_hz: f32, amp: f32) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(samples * 2);
        for i in 0..samples {
            let t = (i as f32) / (VOICE_LIVE_SAMPLE_RATE as f32);
            let s = ((t * freq_hz * TAU).sin() * amp * 32767.0).clamp(-32768.0, 32767.0) as i16;
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn pcm16_decoder_and_adaptive_vad_handle_preroll_endpoint_and_rollover() {
        let mut vad = AdaptiveSpeechVad::new(300, 16_000); // 300ms endpoint, 1s max window for fast test
        let mut frame = Vec::new();

        // 1. Feed 400ms of silence — must stay Silent and populate pre-roll.
        let silent = vec![0u8; 3_200]; // 1600 samples = 100ms
        for _ in 0..4 {
            frame.clear();
            let m = decode_pcm16_le_into(&silent, &mut frame);
            let out = vad.feed_frame(&frame, m);
            assert!(!out.speaking);
            assert!(out.completed.is_none());
        }

        // 2. Feed 200ms of clean 260 Hz voice tone — must activate with pre-roll preserved!
        let voice = sine_pcm16_bytes(1_600, 260.0, 0.35);
        frame.clear();
        let m = decode_pcm16_le_into(&voice, &mut frame);
        assert!(m.rms > 0.2 && m.zcr < 0.1);
        let out = vad.feed_frame(&frame, m);
        assert!(out.speaking);
        assert!(out.active_samples > 1_600, "pre-roll samples must be prepended on speech onset");

        // 3. Feed 300ms trailing silence -> must emit EndpointReached cleanly.
        let mut endpoint_hit = None;
        for _ in 0..3 {
            frame.clear();
            let m = decode_pcm16_le_into(&silent, &mut frame);
            let out = vad.feed_frame(&frame, m);
            if let Some(c) = out.completed {
                endpoint_hit = Some(c);
            }
        }
        let ep = endpoint_hit.expect("endpoint must trigger after 300ms silence");
        assert_eq!(ep.boundary, UtteranceBoundary::Endpoint);
        assert!(!vad.is_speaking());

        // 4. Continuous speech past max_window_samples -> must emit Rollover with bounded buffer.
        let mut rollover_hit = None;
        for _ in 0..12 {
            frame.clear();
            let m = decode_pcm16_le_into(&voice, &mut frame);
            let out = vad.feed_frame(&frame, m);
            if let Some(c) = out.completed {
                rollover_hit = Some(c);
                break;
            }
        }
        let roll = rollover_hit.expect("rollover must trigger at max window");
        assert_eq!(roll.boundary, UtteranceBoundary::Rollover);
        assert!(vad.active_len() < 16_000, "active window must stay bounded after rollover");
    }

    #[test]
    fn local_agreement_2_locks_stable_prefix_dedups_rollover_and_cleans_fillers() {
        assert_eq!(
            clean_live_fillers("Um, hello uh world erm umbrella summary error"),
            "hello world umbrella summary error"
        );

        let mut tracker = LocalAgreementTracker::new();

        // Pass 1: nothing committed yet (needs 2-pass agreement)
        let d1 = tracker.push_hypothesis("Um check the build", true);
        assert_eq!(d1.committed, "");
        assert_eq!(d1.interim, "check the build");

        // Pass 2: "check the" agreed (even with casing/punctuation shift!), "status" is new tail
        let d2 = tracker.push_hypothesis("Check the build status now", true);
        assert_eq!(d2.committed, "Check the build");
        assert_eq!(d2.interim, "status now");

        // Pass 3: "status" now agreed
        let d3 = tracker.push_hypothesis("Check the build status please", true);
        assert_eq!(d3.committed, "status");
        assert_eq!(d3.interim, "please");

        // Rollover finalize keeps tail for overlap dedup
        let fin = tracker.finalize_utterance("Check the build status please.", true, true);
        assert_eq!(fin.committed, "please.");
        assert_eq!(fin.interim, "");

        // Next rolled window starts with overlapped "status please" -> stripped automatically!
        let next_p1 = tracker.push_hypothesis("status please and run tests", true);
        assert_eq!(next_p1.committed, "");
        assert_eq!(next_p1.interim, "and run tests");

        let next_fin = tracker.finalize_utterance("status please and run tests", true, false);
        assert_eq!(next_fin.committed, "and run tests");
    }

    #[test]
    fn parses_deepgram_live_interim_and_final_deltas() {
        let interim_json = r#"{"type":"Results","is_final":false,"channel":{"alternatives":[{"transcript":"uh deploy zenko"}]}}"#;
        let d1 = parse_deepgram_live_message(interim_json, true).expect("interim delta");
        assert_eq!(d1.committed, "");
        assert_eq!(d1.interim, "deploy zenko");

        let final_json = r#"{"type":"Results","is_final":true,"channel":{"alternatives":[{"transcript":"deploy zenko now."}]}}"#;
        let d2 = parse_deepgram_live_message(final_json, true).expect("final delta");
        assert_eq!(d2.committed, "deploy zenko now.");
        assert_eq!(d2.interim, "");
    }
}
