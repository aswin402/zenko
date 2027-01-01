//! Pure-Rust In-Process Local Voice Engine (Candle 0.11 Kokoro-82M TTS + Candle 0.11 Whisper STT).
//!
//! Zero Python, zero external daemon, zero FFmpeg, zero OpenSSL, zero `espeak-ng`,
//! zero build-time network downloads.
//! Models are lazy-loaded into memory on first use from `<data_dir>/models/voice/<model_id>/`
//! and automatically evicted after idle timeout (`VOICE_NATIVE_IDLE_UNLOAD_SECS`) or via
//! `unload_native_voice_models()`.

use candle_core::{DType, Device, IndexOp, Tensor};
use candle_nn::{VarBuilder, ops::softmax};
use candle_transformers::models::whisper::{self as whisper_mod, Config as WhisperConfig};
use candle_transformers::quantized_var_builder;
use misaki_rs::G2P;
use omp_voice_kokoro::{KModel, ModelConfig as KokoroConfig};
use serde::Serialize;
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokenizers::Tokenizer;
use zenko_core::{
    Result, VOICE_KOKORO_DEFAULT_MODEL_ID, VOICE_KOKORO_DEFAULT_VOICE,
    VOICE_KOKORO_FIRST_CHUNK_MAX_TOKENS, VOICE_KOKORO_INTER_CHUNK_PAUSE_MS,
    VOICE_KOKORO_MAX_CHUNK_TOKENS, VOICE_NATIVE_IDLE_UNLOAD_SECS,
    VOICE_TTS_STREAM_CHANNEL_CAPACITY, VOICE_TTS_STREAM_FLAG_FINAL, VOICE_TTS_STREAM_MAGIC,
    VOICE_TTS_STREAM_VERSION, VOICE_WHISPER_DEFAULT_MODEL_ID, VOICE_WHISPER_MAX_DECODE_TOKENS,
    VOICE_WHISPER_N_FFT, VOICE_WHISPER_SAMPLE_RATE, VoiceLocalEngine, ZenkoError,
    find_voice_local_model,
};

use crate::onnx_runtime::phonemize_english;
use crate::voice::{SttResult, TtsAudio};

const WHISPER_HOP_LENGTH: usize = 160;
const WHISPER_SILENCE_RMS_THRESHOLD: f32 = 0.008;
const WHISPER_SILENCE_LEAD_FRAMES: usize = 20;
const WHISPER_SILENCE_TRAIL_FRAMES: usize = 30;
const WHISPER_COMPACT_TAIL_FRAMES: usize = 128;
const WHISPER_MIN_CTX_FRAMES: usize = 448;
const WHISPER_NO_SPEECH_EARLY_EXIT: f64 = 0.88;
/// Matches OpenAI Whisper `SuppressBlank`: when `no_speech_prob` is below this ceiling,
/// suppress premature `<|endoftext|>` on `step == 0` so quantized Q4_0 weights do not
/// drop clearly audible speech segments with an immediate EOT token.
const WHISPER_SUPPRESS_BLANK_NO_SPEECH_MAX: f64 = 0.60;
const WHISPER_NGRAM_MAX_SHORT_PERIOD: usize = 9;
const WHISPER_NGRAM_MAX_CLAUSE_PERIOD: usize = 48;

#[derive(Debug, Clone, Serialize)]
pub struct NativeVoiceStatus {
    pub tts_loaded: bool,
    pub stt_loaded: bool,
    pub tts_model: Option<String>,
    pub stt_model: Option<String>,
    pub tts_installed: bool,
    pub stt_installed: bool,
    pub idle_unload_secs: u64,
    pub rss_mb: f64,
}

enum WhisperBackend {
    Normal(whisper_mod::model::Whisper),
    Quantized(whisper_mod::quantized_model::Whisper),
}

impl WhisperBackend {
    fn config(&self) -> &WhisperConfig {
        match self {
            Self::Normal(m) => &m.config,
            Self::Quantized(m) => &m.config,
        }
    }

    fn encoder_forward(&mut self, x: &Tensor, flush: bool) -> candle_core::Result<Tensor> {
        match self {
            Self::Normal(m) => m.encoder.forward(x, flush),
            Self::Quantized(m) => m.encoder.forward(x, flush),
        }
    }

    fn decoder_forward(
        &mut self,
        x: &Tensor,
        xa: &Tensor,
        flush: bool,
    ) -> candle_core::Result<Tensor> {
        match self {
            Self::Normal(m) => m.decoder.forward(x, xa, flush),
            Self::Quantized(m) => m.decoder.forward(x, xa, flush),
        }
    }

    fn decoder_final_linear(&self, x: &Tensor) -> candle_core::Result<Tensor> {
        match self {
            Self::Normal(m) => m.decoder.final_linear(x),
            Self::Quantized(m) => m.decoder.final_linear(x),
        }
    }

    fn reset_kv_cache(&mut self) {
        match self {
            Self::Normal(m) => m.reset_kv_cache(),
            Self::Quantized(m) => m.reset_kv_cache(),
        }
    }
}

struct CachedTtsEngine {
    model_id: String,
    model_dir: PathBuf,
    config: KokoroConfig,
    model: KModel,
    g2p_us: Option<G2P>,
    g2p_gb: Option<G2P>,
    voice_cache: HashMap<String, Tensor>,
    last_used: Instant,
}

struct CachedSttEngine {
    model_id: String,
    backend: WhisperBackend,
    tokenizer: Tokenizer,
    mel_filters: Vec<f32>,
    mel_filter_spans: Vec<(usize, usize)>,
    suppress_tokens: Tensor,
    sot_token: u32,
    transcribe_token: u32,
    eot_token: u32,
    no_timestamps_token: u32,
    no_speech_token: u32,
    last_used: Instant,
}

#[derive(Default, Clone)]
struct VoiceRuntimeSnapshot {
    tts_loaded: bool,
    stt_loaded: bool,
    tts_model: Option<String>,
    stt_model: Option<String>,
}

/// Separate TTS, STT, and lightweight status locks so `GET /api/voice/config` NEVER blocks
/// waiting for in-flight Whisper or Kokoro inference.
fn tts_cache_cell() -> &'static Mutex<Option<CachedTtsEngine>> {
    static CELL: OnceLock<Mutex<Option<CachedTtsEngine>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

fn stt_cache_cell() -> &'static Mutex<Option<CachedSttEngine>> {
    static CELL: OnceLock<Mutex<Option<CachedSttEngine>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

fn status_snapshot_cell() -> &'static Mutex<VoiceRuntimeSnapshot> {
    static CELL: OnceLock<Mutex<VoiceRuntimeSnapshot>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(VoiceRuntimeSnapshot::default()))
}

fn set_tts_snapshot(model_id: Option<String>) {
    if let Ok(mut snap) = status_snapshot_cell().lock() {
        snap.tts_loaded = model_id.is_some();
        snap.tts_model = model_id;
    }
}

fn set_stt_snapshot(model_id: Option<String>) {
    if let Ok(mut snap) = status_snapshot_cell().lock() {
        snap.stt_loaded = model_id.is_some();
        snap.stt_model = model_id;
    }
}

fn evict_stale_tts(slot: &mut Option<CachedTtsEngine>, idle_secs: u64) {
    if let Some(tts) = slot.as_ref()
        && (idle_secs == 0 || Instant::now().duration_since(tts.last_used) >= Duration::from_secs(idle_secs))
    {
        *slot = None;
        set_tts_snapshot(None);
    }
}

fn evict_stale_stt(slot: &mut Option<CachedSttEngine>, idle_secs: u64) {
    if let Some(stt) = slot.as_ref()
        && (idle_secs == 0 || Instant::now().duration_since(stt.last_used) >= Duration::from_secs(idle_secs))
    {
        *slot = None;
        set_stt_snapshot(None);
    }
}

fn schedule_idle_reap(is_tts: bool, delay_secs: u64, used_at: Instant) {
    if delay_secs == 0 {
        return;
    }
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            tokio::time::sleep(Duration::from_secs(delay_secs)).await;
            if is_tts {
                if let Ok(mut guard) = tts_cache_cell().try_lock()
                    && guard.as_ref().is_some_and(|t| t.last_used <= used_at)
                {
                    *guard = None;
                    set_tts_snapshot(None);
                }
            } else if let Ok(mut guard) = stt_cache_cell().try_lock()
                && guard.as_ref().is_some_and(|s| s.last_used <= used_at)
            {
                *guard = None;
                set_stt_snapshot(None);
            }
        });
    }
}

fn current_rss_mb() -> f64 {
    #[cfg(target_os = "linux")]
    {
        if let Ok(raw) = std::fs::read_to_string("/proc/self/statm")
            && let Some(rss_pages) = raw
                .split_whitespace()
                .nth(1)
                .and_then(|s| s.parse::<u64>().ok())
        {
            let page_size = 4096.0_f64;
            return ((rss_pages as f64 * page_size) / (1024.0 * 1024.0) * 10.0).round() / 10.0;
        }
    }
    0.0
}

/// Checks whether every required file of a catalog local voice model is present on disk.
pub fn is_local_voice_model_installed(models_root: &Path, model_id: &str) -> bool {
    let Some(desc) = find_voice_local_model(model_id) else {
        return false;
    };
    let dir = models_root.join(desc.id);
    if desc.files.is_empty() {
        return false;
    }
    desc.files.iter().all(|f| {
        let path = dir.join(f.relative_path);
        if std::fs::metadata(&path).is_ok_and(|m| m.len() > 0) {
            return true;
        }
        // Recognize converted mmap safetensors cache in place of original `.pth` weights.
        if f.relative_path == "kokoro-v1_0.pth" {
            let st_path = dir.join("kokoro-v1_0.safetensors");
            return std::fs::metadata(&st_path).is_ok_and(|m| m.len() > 0);
        }
        false
    })
}

/// Returns live in-process status of Zenko's native local TTS & STT engines (Candle + ONNX).
/// Strictly non-blocking — reads lightweight snapshots without waiting on active inference.
pub fn native_voice_status(
    models_root: &Path,
    active_tts_model: &str,
    active_stt_model: &str,
) -> NativeVoiceStatus {
    let candle_snap = status_snapshot_cell()
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let onnx_snap = crate::onnx_voice::onnx_runtime_snapshot();
    let nemo_stt_model = crate::nemo_tdt::nemo_stt_loaded_model();
    let tinyasr_model = crate::tinyasr_voice::tinyasr_loaded_model();
    let tts_id = match active_tts_model.trim().is_empty() {
        true => VOICE_KOKORO_DEFAULT_MODEL_ID,
        false => active_tts_model.trim(),
    };
    let stt_id = match active_stt_model.trim().is_empty() {
        true => VOICE_WHISPER_DEFAULT_MODEL_ID,
        false => active_stt_model.trim(),
    };
    NativeVoiceStatus {
        tts_loaded: candle_snap.tts_loaded || onnx_snap.tts_loaded,
        stt_loaded: candle_snap.stt_loaded
            || onnx_snap.stt_loaded
            || nemo_stt_model.is_some()
            || tinyasr_model.is_some(),
        tts_model: onnx_snap.tts_model.or(candle_snap.tts_model),
        stt_model: tinyasr_model
            .or(nemo_stt_model)
            .or(onnx_snap.stt_model)
            .or(candle_snap.stt_model),
        tts_installed: is_local_voice_model_installed(models_root, tts_id),
        stt_installed: is_local_voice_model_installed(models_root, stt_id),
        idle_unload_secs: VOICE_NATIVE_IDLE_UNLOAD_SECS,
        rss_mb: current_rss_mb(),
    }
}

/// Immediately drops any idle in-process Candle or ONNX TTS/STT weights from memory.
pub fn unload_native_voice_models() -> Vec<String> {
    let mut unloaded = Vec::new();
    if let Ok(mut guard) = tts_cache_cell().try_lock()
        && let Some(tts) = guard.take()
    {
        set_tts_snapshot(None);
        unloaded.push(format!("tts:{}", tts.model_id));
    }
    if let Ok(mut guard) = stt_cache_cell().try_lock()
        && let Some(stt) = guard.take()
    {
        set_stt_snapshot(None);
        unloaded.push(format!("stt:{}", stt.model_id));
    }
    unloaded.extend(crate::onnx_voice::unload_onnx_voice_models());
    unloaded.extend(crate::nemo_tdt::unload_nemo_stt_models());
    unloaded.extend(crate::tinyasr_voice::unload_tinyasr_models());
    unloaded.extend(crate::atd_nano::unload_atd_nano_model());
    unloaded
}

fn resolve_kokoro_voice(raw: &str) -> String {
    let trimmed = raw.trim();
    const PREFIXES: &[&str] = &["af_", "am_", "bf_", "bm_"];
    match PREFIXES.iter().any(|p| trimmed.starts_with(p)) {
        true => trimmed.to_string(),
        false => VOICE_KOKORO_DEFAULT_VOICE.to_string(),
    }
}

/// Shared float32 -> signed 16-bit little-endian PCM quantization routine.
fn write_pcm16_le(samples: &[f32], out: &mut Vec<u8>) {
    out.reserve(samples.len().saturating_mul(2));
    for &s in samples {
        let q = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&q.to_le_bytes());
    }
}

/// Pure-Rust 16-bit mono PCM WAV encoder.
pub fn encode_pcm16_mono_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len().saturating_mul(2)) as u32;
    let mut wav = Vec::with_capacity(44 + data_len as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36u32.saturating_add(data_len)).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate.saturating_mul(2)).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    write_pcm16_le(samples, &mut wav);
    wav
}

/// 12-byte binary header for Zenko incremental PCM TTS streaming (`application/vnd.zenko.tts-stream`).
/// Layout (LE): `[0..4] magic "ZKTS"`, `[4] version`, `[5] channels (1)`, `[6..8] bits (16)`, `[8..12] sample_rate`.
pub fn encode_pcm_stream_header(sample_rate: u32) -> [u8; 12] {
    let mut hdr = [0u8; 12];
    hdr[0..4].copy_from_slice(&VOICE_TTS_STREAM_MAGIC);
    hdr[4] = VOICE_TTS_STREAM_VERSION;
    hdr[5] = 1;
    hdr[6..8].copy_from_slice(&16u16.to_le_bytes());
    hdr[8..12].copy_from_slice(&sample_rate.to_le_bytes());
    hdr
}

/// Length-prefixed binary PCM frame: `[0..4] payload_bytes`, `[4..6] pause_before_ms`, `[6..8] flags`, `[8..] i16 LE PCM`.
pub fn encode_pcm_stream_frame(samples: &[f32], pause_before_ms: u16, is_final: bool) -> Vec<u8> {
    let payload_len = (samples.len().saturating_mul(2)) as u32;
    let flags: u16 = match is_final {
        true => VOICE_TTS_STREAM_FLAG_FINAL,
        false => 0,
    };
    let mut frame = Vec::with_capacity(8 + payload_len as usize);
    frame.extend_from_slice(&payload_len.to_le_bytes());
    frame.extend_from_slice(&pause_before_ms.to_le_bytes());
    frame.extend_from_slice(&flags.to_le_bytes());
    write_pcm16_le(samples, &mut frame);
    frame
}

/// Deterministic Slaney-scaled Mel filterbank matching OpenAI Whisper / `librosa.filters.mel`.
pub fn build_whisper_mel_filters(num_mel_bins: usize) -> Vec<f32> {
    let n_fft = VOICE_WHISPER_N_FFT;
    let n_freqs = n_fft / 2 + 1;
    let sr = VOICE_WHISPER_SAMPLE_RATE as f64;
    let fmin = 0.0_f64;
    let fmax = sr / 2.0;

    let f_sp = 200.0 / 3.0;
    let min_log_hz = 1000.0_f64;
    let min_log_mel = min_log_hz / f_sp;
    let logstep = 6.4_f64.ln() / 27.0;

    let hz_to_mel = |hz: f64| -> f64 {
        match hz >= min_log_hz {
            true => min_log_mel + (hz / min_log_hz).ln() / logstep,
            false => hz / f_sp,
        }
    };
    let mel_to_hz = |mel: f64| -> f64 {
        match mel >= min_log_mel {
            true => min_log_hz * (logstep * (mel - min_log_mel)).exp(),
            false => mel * f_sp,
        }
    };

    let mel_min = hz_to_mel(fmin);
    let mel_max = hz_to_mel(fmax);
    let n_points = num_mel_bins + 2;
    let mut mel_f = Vec::with_capacity(n_points);
    for i in 0..n_points {
        let m = mel_min + (mel_max - mel_min) * (i as f64) / ((n_points - 1) as f64);
        mel_f.push(mel_to_hz(m));
    }

    let mut fft_freqs = Vec::with_capacity(n_freqs);
    for k in 0..n_freqs {
        fft_freqs.push((k as f64) * (sr / (n_fft as f64)));
    }

    let mut weights = vec![0.0_f32; num_mel_bins * n_freqs];
    for m in 0..num_mel_bins {
        let f_left = mel_f[m];
        let f_center = mel_f[m + 1];
        let f_right = mel_f[m + 2];
        let denom_l = (f_center - f_left).max(1e-12);
        let denom_r = (f_right - f_center).max(1e-12);
        let enorm = 2.0 / (f_right - f_left).max(1e-12);
        let row_offset = m * n_freqs;
        for (k, &f) in fft_freqs.iter().enumerate() {
            let lower = (f - f_left) / denom_l;
            let upper = (f_right - f) / denom_r;
            let val = lower.min(upper).max(0.0) * enorm;
            weights[row_offset + k] = val as f32;
        }
    }
    weights
}

/// Pure-Rust PCM/IEEE-float WAV decoder producing 16 kHz mono `f32` samples (`[-1.0, 1.0]`).
pub fn decode_wav_pcm_16k_mono(bytes: &[u8]) -> Result<Vec<f32>> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(ZenkoError::Provider(
            "Built-in Rust STT expects PCM WAV audio (16-bit or 32-bit float)".into(),
        ));
    }

    let mut audio_format: u16 = 0;
    let mut channels: u16 = 0;
    let mut sample_rate: u32 = 0;
    let mut bits_per_sample: u16 = 0;
    let mut data_slice: Option<&[u8]> = None;

    let mut offset = 12usize;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes([
            bytes[offset + 4],
            bytes[offset + 5],
            bytes[offset + 6],
            bytes[offset + 7],
        ]) as usize;
        offset += 8;
        let end = offset.saturating_add(size).min(bytes.len());
        match id {
            b"fmt " if end - offset >= 16 => {
                audio_format = u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
                channels = u16::from_le_bytes([bytes[offset + 2], bytes[offset + 3]]);
                sample_rate = u32::from_le_bytes([
                    bytes[offset + 4],
                    bytes[offset + 5],
                    bytes[offset + 6],
                    bytes[offset + 7],
                ]);
                bits_per_sample = u16::from_le_bytes([bytes[offset + 14], bytes[offset + 15]]);
            }
            b"data" => {
                data_slice = Some(&bytes[offset..end]);
            }
            _ => {}
        }
        offset = end + (size & 1);
    }

    let Some(data) = data_slice else {
        return Err(ZenkoError::Provider("WAV missing `data` chunk".into()));
    };
    if channels == 0 || sample_rate == 0 {
        return Err(ZenkoError::Provider("WAV missing valid `fmt ` header".into()));
    }

    let ch = channels as usize;
    let raw_mono: Vec<f32> = match (audio_format, bits_per_sample) {
        (1, 16) => {
            let frame_bytes = ch * 2;
            let frames = data.len() / frame_bytes;
            let mut out = Vec::with_capacity(frames);
            for f in 0..frames {
                let mut acc = 0.0_f32;
                let base = f * frame_bytes;
                for c in 0..ch {
                    let i = base + c * 2;
                    let s = i16::from_le_bytes([data[i], data[i + 1]]);
                    acc += (s as f32) / 32768.0;
                }
                out.push(acc / (ch as f32));
            }
            out
        }
        (1, 24) => {
            let frame_bytes = ch * 3;
            let frames = data.len() / frame_bytes;
            let mut out = Vec::with_capacity(frames);
            for f in 0..frames {
                let mut acc = 0.0_f32;
                let base = f * frame_bytes;
                for c in 0..ch {
                    let i = base + c * 3;
                    let sign = match (data[i + 2] & 0x80) != 0 {
                        true => 0xFF,
                        false => 0x00,
                    };
                    let val = i32::from_le_bytes([data[i], data[i + 1], data[i + 2], sign]);
                    acc += (val as f32) / 8_388_608.0;
                }
                out.push(acc / (ch as f32));
            }
            out
        }
        (3, 32) => {
            let frame_bytes = ch * 4;
            let frames = data.len() / frame_bytes;
            let mut out = Vec::with_capacity(frames);
            for f in 0..frames {
                let mut acc = 0.0_f32;
                let base = f * frame_bytes;
                for c in 0..ch {
                    let i = base + c * 4;
                    let val = f32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]);
                    acc += val.clamp(-1.0, 1.0);
                }
                out.push(acc / (ch as f32));
            }
            out
        }
        _ => {
            return Err(ZenkoError::Provider(format!(
                "unsupported WAV format={audio_format} bits={bits_per_sample} (expected 16/24-bit PCM or 32-bit float)"
            )));
        }
    };

    if raw_mono.is_empty() {
        return Err(ZenkoError::Provider("WAV audio contains zero samples".into()));
    }
    if sample_rate as usize == VOICE_WHISPER_SAMPLE_RATE {
        return Ok(raw_mono);
    }

    let ratio = (VOICE_WHISPER_SAMPLE_RATE as f64) / (sample_rate as f64);
    let dst_len = ((raw_mono.len() as f64) * ratio).round().max(1.0) as usize;
    let mut resampled = Vec::with_capacity(dst_len);
    let max_idx = raw_mono.len() - 1;
    // Anti-alias box filter when downsampling (e.g. 48k -> 16k) to avoid spectral folding.
    let step = (sample_rate as f64) / (VOICE_WHISPER_SAMPLE_RATE as f64);
    let radius = if step > 1.25 {
        ((step * 0.5).floor() as usize).max(1)
    } else {
        0
    };
    for i in 0..dst_len {
        let src_pos = (i as f64) / ratio;
        if radius > 0 {
            let center = (src_pos.round() as usize).min(max_idx);
            let lo = center.saturating_sub(radius);
            let hi = (center + radius).min(max_idx);
            let mut sum = 0.0_f32;
            for &s in &raw_mono[lo..=hi] {
                sum += s;
            }
            resampled.push(sum / ((hi - lo + 1) as f32));
        } else {
            let idx0 = (src_pos.floor() as usize).min(max_idx);
            let idx1 = (idx0 + 1).min(max_idx);
            let frac = (src_pos - (idx0 as f64)) as f32;
            resampled.push(raw_mono[idx0] * (1.0 - frac) + raw_mono[idx1] * frac);
        }
    }
    Ok(resampled)
}

fn ensure_kokoro_safetensors_cache(dir: &Path) -> Result<PathBuf> {
    let st_path = dir.join("kokoro-v1_0.safetensors");
    if std::fs::metadata(&st_path).is_ok_and(|m| m.len() > 1_000_000) {
        return Ok(st_path);
    }
    let pth_path = dir.join("kokoro-v1_0.pth");
    if !pth_path.is_file() {
        return Err(ZenkoError::Provider(format!(
            "Kokoro weights missing in {}",
            dir.display()
        )));
    }
    // One-time conversion from Python Pickle `.pth` -> flat memory-mapped `.safetensors`:
    // cuts future cold reload from ~4.8s + 650 MB Pickle peak down to ~150ms mmap!
    let mut tensors: HashMap<String, Tensor> = HashMap::new();
    for top_key in ["bert", "bert_encoder", "decoder", "predictor", "text_encoder"] {
        let sub = candle_core::pickle::read_all_with_key(&pth_path, Some(top_key)).map_err(|e| {
            ZenkoError::Provider(format!(
                "failed loading Kokoro `.pth` section `{top_key}`: {e}"
            ))
        })?;
        for (name, tensor) in sub {
            let full = format!("{top_key}.{name}");
            let clean = full.replace(".module.", ".");
            tensors.insert(clean, tensor);
        }
    }
    let tmp_path = dir.join("kokoro-v1_0.safetensors.part");
    candle_core::safetensors::save(&tensors, &tmp_path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_path);
        ZenkoError::Provider(format!("failed saving Kokoro safetensors cache: {e}"))
    })?;
    drop(tensors);
    std::fs::rename(&tmp_path, &st_path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_path);
        ZenkoError::Provider(format!("failed finalizing Kokoro safetensors cache: {e}"))
    })?;
    // Remove legacy Pickle `.pth` once safetensors cache is safely finalized so disk stays ~317 MB.
    let _ = std::fs::remove_file(&pth_path);
    Ok(st_path)
}

fn load_kokoro_engine(models_root: &Path, model_id: &str) -> Result<CachedTtsEngine> {
    let dir = models_root.join(model_id);
    let config_path = dir.join("config.json");
    let voices_dir = dir.join("voices");

    if !config_path.is_file()
        || !voices_dir.is_dir()
        || (!dir.join("kokoro-v1_0.safetensors").is_file() && !dir.join("kokoro-v1_0.pth").is_file())
    {
        return Err(ZenkoError::Provider(format!(
            "Local Rust TTS model `{model_id}` is not downloaded yet. Open Settings -> Text-to-Speech (TTS) and click Download."
        )));
    }

    let cfg_str = std::fs::read_to_string(&config_path)
        .map_err(|e| ZenkoError::Provider(format!("failed reading Kokoro config.json: {e}")))?;
    let config: KokoroConfig = serde_json::from_str(&cfg_str)
        .map_err(|e| ZenkoError::Provider(format!("invalid Kokoro config.json: {e}")))?;

    let st_path = ensure_kokoro_safetensors_cache(&dir)?;
    // SAFETY: kokoro-v1_0.safetensors is an immutable local cache owned by Zenko.
    let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[st_path], DType::F32, &Device::Cpu) }
        .map_err(|e| ZenkoError::Provider(format!("failed mmap Kokoro safetensors: {e}")))?;
    let model = KModel::load(&config, vb)
        .map_err(|e| ZenkoError::Provider(format!("Kokoro-82M Candle init failed: {e}")))?;

    Ok(CachedTtsEngine {
        model_id: model_id.to_string(),
        model_dir: dir,
        config,
        model,
        g2p_us: None,
        g2p_gb: None,
        voice_cache: HashMap::new(),
        last_used: Instant::now(),
    })
}

/// Extracts the raw uncompressed little-endian f32 tensor (`*/data/0`) from a PyTorch `.pt` ZIP archive
/// via its ZIP Central Directory (`PK\x01\x02`), which always carries exact sizes even when local headers
/// use streaming data descriptors (`flag & 0x08`).
fn extract_pt_raw_f32_tensor(bytes: &[u8]) -> Result<Tensor> {
    let mut pos = 0usize;
    while pos + 46 <= bytes.len() {
        let Some(rel) = bytes[pos..].windows(4).position(|w| w == b"PK\x01\x02") else {
            break;
        };
        let cd = pos + rel;
        if cd + 46 > bytes.len() {
            break;
        }
        let method = u16::from_le_bytes([bytes[cd + 10], bytes[cd + 11]]);
        let uncomp_size = u32::from_le_bytes([
            bytes[cd + 24],
            bytes[cd + 25],
            bytes[cd + 26],
            bytes[cd + 27],
        ]) as usize;
        let name_len = u16::from_le_bytes([bytes[cd + 28], bytes[cd + 29]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[cd + 30], bytes[cd + 31]]) as usize;
        let comment_len = u16::from_le_bytes([bytes[cd + 32], bytes[cd + 33]]) as usize;
        let local_off = u32::from_le_bytes([
            bytes[cd + 42],
            bytes[cd + 43],
            bytes[cd + 44],
            bytes[cd + 45],
        ]) as usize;

        let name_start = cd + 46;
        let name_end = name_start.saturating_add(name_len).min(bytes.len());
        let name = std::str::from_utf8(&bytes[name_start..name_end]).unwrap_or("");
        if name.ends_with("/data/0") && method == 0 && uncomp_size > 0 && local_off + 30 <= bytes.len()
        {
            let l_name = u16::from_le_bytes([bytes[local_off + 26], bytes[local_off + 27]]) as usize;
            let l_extra = u16::from_le_bytes([bytes[local_off + 28], bytes[local_off + 29]]) as usize;
            let data_start = local_off.saturating_add(30).saturating_add(l_name).saturating_add(l_extra);
            let data_end = data_start.saturating_add(uncomp_size);
            if data_end <= bytes.len() {
                let raw = &bytes[data_start..data_end];
                if raw.len() % (256 * 4) != 0 {
                    return Err(ZenkoError::Provider(format!(
                        "unexpected Kokoro voice byte length {}",
                        raw.len()
                    )));
                }
                let count = raw.len() / 4;
                let rows = count / 256;
                let mut floats = Vec::with_capacity(count);
                for chunk in raw.chunks_exact(4) {
                    floats.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
                }
                return Tensor::from_vec(floats, (rows, 256), &Device::Cpu).map_err(|e| {
                    ZenkoError::Provider(format!("Kokoro voice tensor init failed: {e}"))
                });
            }
        }
        pos = name_end
            .saturating_add(extra_len)
            .saturating_add(comment_len)
            .max(cd + 4);
    }
    Err(ZenkoError::Provider(
        "PyTorch voice `.pt` archive missing uncompressed `/data/0` tensor".into(),
    ))
}

fn load_kokoro_voice_tensor(engine: &mut CachedTtsEngine, voice: &str) -> Result<Tensor> {
    if let Some(existing) = engine.voice_cache.get(voice) {
        return Ok(existing.clone());
    }
    let primary = engine.model_dir.join("voices").join(format!("{voice}.pt"));
    let path = match primary.is_file() {
        true => primary,
        false => engine
            .model_dir
            .join("voices")
            .join(format!("{VOICE_KOKORO_DEFAULT_VOICE}.pt")),
    };
    if !path.is_file() {
        return Err(ZenkoError::Provider(format!(
            "Kokoro voice embedding missing at {}",
            path.display()
        )));
    }
    let bytes = std::fs::read(&path)
        .map_err(|e| ZenkoError::Provider(format!("failed reading Kokoro voice `{voice}`: {e}")))?;
    let tensor_f32 = extract_pt_raw_f32_tensor(&bytes)?;
    engine
        .voice_cache
        .insert(voice.to_string(), tensor_f32.clone());
    Ok(tensor_f32)
}

pub(crate) fn phonemes_to_chunks_progressive(
    phonemes: &str,
    vocab: &HashMap<String, i64>,
    first_chunk_max_tokens: usize,
    steady_chunk_max_tokens: usize,
) -> Vec<Vec<i64>> {
    let mut ids_with_break: Vec<(i64, u8)> = Vec::with_capacity(phonemes.len());
    let mut buf = [0u8; 4];
    for ch in phonemes.chars() {
        let brk = match ch {
            '.' | '!' | '?' | '\n' => 3,
            ',' | ';' | ':' => 2,
            c if c.is_whitespace() => 1,
            _ => 0,
        };
        if let Some(&id) = vocab.get(ch.encode_utf8(&mut buf) as &str) {
            ids_with_break.push((id, brk));
        }
    }
    if ids_with_break.is_empty() {
        return Vec::new();
    }
    let first_cap = first_chunk_max_tokens.max(1);
    let steady_cap = steady_chunk_max_tokens.max(1);
    let mut chunks = Vec::new();
    let mut start = 0usize;
    while start < ids_with_break.len() {
        let cap = match chunks.is_empty() {
            true => first_cap,
            false => steady_cap,
        };
        let limit = (start + cap).min(ids_with_break.len());
        let end = match limit == ids_with_break.len() {
            true => limit,
            false => (1u8..=3u8)
                .rev()
                .find_map(|rank| {
                    ids_with_break[start..limit]
                        .iter()
                        .rposition(|&(_, b)| b == rank)
                        .map(|off| start + off + 1)
                })
                .unwrap_or(limit),
        };
        let chunk: Vec<i64> = ids_with_break[start..end].iter().map(|&(id, _)| id).collect();
        if !chunk.is_empty() {
            chunks.push(chunk);
        }
        start = end;
    }
    chunks
}

#[allow(dead_code)]
fn phonemes_to_chunks(phonemes: &str, vocab: &HashMap<String, i64>) -> Vec<Vec<i64>> {
    phonemes_to_chunks_progressive(
        phonemes,
        vocab,
        VOICE_KOKORO_MAX_CHUNK_TOKENS,
        VOICE_KOKORO_MAX_CHUNK_TOKENS,
    )
}

fn token_id(tokenizer: &Tokenizer, token: &str) -> Result<u32> {
    tokenizer
        .token_to_id(token)
        .ok_or_else(|| ZenkoError::Provider(format!("Whisper tokenizer missing token `{token}`")))
}

fn load_whisper_engine(models_root: &Path, model_id: &str) -> Result<CachedSttEngine> {
    let dir = models_root.join(model_id);
    let config_path = dir.join("config.json");
    let tokenizer_path = dir.join("tokenizer.json");
    let gguf_path = dir.join("model.gguf");
    let safetensors_path = dir.join("model.safetensors");

    if !config_path.is_file()
        || !tokenizer_path.is_file()
        || (!gguf_path.is_file() && !safetensors_path.is_file())
    {
        return Err(ZenkoError::Provider(format!(
            "Local Rust STT model `{model_id}` is not downloaded yet. Open Settings -> Speech-to-Text (STT) and click Download."
        )));
    }

    let cfg_str = std::fs::read_to_string(&config_path)
        .map_err(|e| ZenkoError::Provider(format!("failed reading Whisper config.json: {e}")))?;
    let config: WhisperConfig = serde_json::from_str(&cfg_str)
        .map_err(|e| ZenkoError::Provider(format!("invalid Whisper config.json: {e}")))?;
    let tokenizer = Tokenizer::from_file(&tokenizer_path)
        .map_err(|e| ZenkoError::Provider(format!("failed loading Whisper tokenizer.json: {e}")))?;

    let device = Device::Cpu;
    let mel_filters = build_whisper_mel_filters(config.num_mel_bins);
    let mel_filter_spans = build_mel_filter_spans(&mel_filters, config.num_mel_bins);

    let suppress_vec: Vec<f32> = (0..config.vocab_size as u32)
        .map(|i| match config.suppress_tokens.contains(&i) {
            true => f32::NEG_INFINITY,
            false => 0.0_f32,
        })
        .collect();
    let suppress_tokens = Tensor::new(suppress_vec.as_slice(), &device)
        .map_err(|e| ZenkoError::Provider(format!("Whisper suppress tensor failed: {e}")))?;

    let sot_token = token_id(&tokenizer, whisper_mod::SOT_TOKEN)?;
    let transcribe_token = token_id(&tokenizer, whisper_mod::TRANSCRIBE_TOKEN)?;
    let eot_token = token_id(&tokenizer, whisper_mod::EOT_TOKEN)?;
    let no_timestamps_token = token_id(&tokenizer, whisper_mod::NO_TIMESTAMPS_TOKEN)?;
    let no_speech_token = whisper_mod::NO_SPEECH_TOKENS
        .iter()
        .find_map(|tok| tokenizer.token_to_id(tok))
        .ok_or_else(|| ZenkoError::Provider("Whisper tokenizer missing no-speech token".into()))?;

    let backend = match gguf_path.is_file() {
        true => {
            let vb = quantized_var_builder::VarBuilder::from_gguf(&gguf_path, &device)
                .map_err(|e| ZenkoError::Provider(format!("failed loading Whisper GGUF: {e}")))?;
            let model = whisper_mod::quantized_model::Whisper::load(&vb, config)
                .map_err(|e| ZenkoError::Provider(format!("Whisper GGUF model init failed: {e}")))?;
            WhisperBackend::Quantized(model)
        }
        false => {
            // SAFETY: model.safetensors is an immutable local checkpoint file owned by Zenko.
            let vb = unsafe {
                VarBuilder::from_mmaped_safetensors(&[safetensors_path], DType::F32, &device)
            }
            .map_err(|e| {
                ZenkoError::Provider(format!("failed mapping Whisper safetensors: {e}"))
            })?;
            let model = whisper_mod::model::Whisper::load(&vb, config).map_err(|e| {
                ZenkoError::Provider(format!("Whisper safetensors model init failed: {e}"))
            })?;
            WhisperBackend::Normal(model)
        }
    };

    Ok(CachedSttEngine {
        model_id: model_id.to_string(),
        backend,
        tokenizer,
        mel_filters,
        mel_filter_spans,
        suppress_tokens,
        sot_token,
        transcribe_token,
        eot_token,
        no_timestamps_token,
        no_speech_token,
        last_used: Instant::now(),
    })
}

/// Precomputed zero-allocation 400-point (16 × 25 Cooley-Tukey) real FFT & Hann window tables.
struct WhisperFftTables {
    hann: [f32; VOICE_WHISPER_N_FFT],
    dft25_cos: [[f32; 25]; 13],
    dft25_sin: [[f32; 25]; 13],
    tw400_re: [[f32; 25]; 16],
    tw400_im: [[f32; 25]; 16],
    tw16_re: [f32; 8],
    tw16_im: [f32; 8],
}

fn whisper_fft_tables() -> &'static WhisperFftTables {
    static TABLES: OnceLock<WhisperFftTables> = OnceLock::new();
    TABLES.get_or_init(|| {
        let mut hann = [0.0_f32; VOICE_WHISPER_N_FFT];
        for (i, slot) in hann.iter_mut().enumerate() {
            *slot = 0.5 * (1.0 - (TAU * (i as f32) / (VOICE_WHISPER_N_FFT as f32)).cos());
        }
        let mut dft25_cos = [[0.0_f32; 25]; 13];
        let mut dft25_sin = [[0.0_f32; 25]; 13];
        for k2 in 0..13 {
            for n2 in 0..25 {
                let ang = TAU * ((k2 * n2) as f32) / 25.0;
                dft25_cos[k2][n2] = ang.cos();
                dft25_sin[k2][n2] = -ang.sin();
            }
        }
        let mut tw400_re = [[0.0_f32; 25]; 16];
        let mut tw400_im = [[0.0_f32; 25]; 16];
        for n1 in 0..16 {
            for k2 in 0..25 {
                let ang = TAU * ((n1 * k2) as f32) / 400.0;
                tw400_re[n1][k2] = ang.cos();
                tw400_im[n1][k2] = -ang.sin();
            }
        }
        let mut tw16_re = [0.0_f32; 8];
        let mut tw16_im = [0.0_f32; 8];
        for k in 0..8 {
            let ang = TAU * (k as f32) / 16.0;
            tw16_re[k] = ang.cos();
            tw16_im[k] = -ang.sin();
        }
        WhisperFftTables {
            hann,
            dft25_cos,
            dft25_sin,
            tw400_re,
            tw400_im,
            tw16_re,
            tw16_im,
        }
    })
}

fn build_mel_filter_spans(filters: &[f32], num_mel_bins: usize) -> Vec<(usize, usize)> {
    let n_freqs = VOICE_WHISPER_N_FFT / 2 + 1;
    let mut spans = Vec::with_capacity(num_mel_bins);
    for j in 0..num_mel_bins {
        let row = &filters[j * n_freqs..(j + 1) * n_freqs];
        let start = row.iter().position(|&v| v > 0.0).unwrap_or(0);
        let end = row
            .iter()
            .rposition(|&v| v > 0.0)
            .map(|p| p + 1)
            .unwrap_or(start);
        spans.push((start, end));
    }
    spans
}

#[inline]
fn fft16_inplace(re: &mut [f32; 16], im: &mut [f32; 16], tw_re: &[f32; 8], tw_im: &[f32; 8]) {
    const BITREV: [usize; 16] = [0, 8, 4, 12, 2, 10, 6, 14, 1, 9, 5, 13, 3, 11, 7, 15];
    let mut r = [0.0_f32; 16];
    let mut m = [0.0_f32; 16];
    for (dst, &src) in BITREV.iter().enumerate() {
        r[dst] = re[src];
        m[dst] = im[src];
    }
    for (half, step) in [(1usize, 8usize), (2, 4), (4, 2), (8, 1)] {
        let len = half * 2;
        let mut base = 0usize;
        while base < 16 {
            for j in 0..half {
                let wr = tw_re[j * step];
                let wi = tw_im[j * step];
                let i0 = base + j;
                let i1 = i0 + half;
                let tr = wr * r[i1] - wi * m[i1];
                let ti = wr * m[i1] + wi * r[i1];
                r[i1] = r[i0] - tr;
                m[i1] = m[i0] - ti;
                r[i0] += tr;
                m[i0] += ti;
            }
            base += len;
        }
    }
    *re = r;
    *im = m;
}

/// Computes Whisper-compatible 201-bin power spectrum (`power[0]=|X[0]|^2`, `power[1..200]=2|X[k]|^2`,
/// `power[200]=|X[200]|^2`) for one 400-sample windowed real frame with zero heap allocations.
fn whisper_frame_power_spectrum(frame: &[f32; VOICE_WHISPER_N_FFT], power_out: &mut [f32; 201]) {
    let t = whisper_fft_tables();
    let mut mid_re = [[0.0_f32; 25]; 16];
    let mut mid_im = [[0.0_f32; 25]; 16];

    for n1 in 0..16 {
        let mut col = [0.0_f32; 25];
        for n2 in 0..25 {
            col[n2] = frame[16 * n2 + n1];
        }
        // k2 = 0 (purely real)
        let mut sum0 = 0.0_f32;
        for &v in &col {
            sum0 += v;
        }
        mid_re[n1][0] = sum0;
        mid_im[n1][0] = 0.0;

        // Conjugate symmetry of real 25-point DFT: compute k2 = 1..=12, mirror to 25 - k2.
        for k2 in 1..13 {
            let cos_row = &t.dft25_cos[k2];
            let sin_row = &t.dft25_sin[k2];
            let mut sr = 0.0_f32;
            let mut si = 0.0_f32;
            for n2 in 0..25 {
                let x = col[n2];
                sr += x * cos_row[n2];
                si += x * sin_row[n2];
            }
            let mirror = 25 - k2;
            let wr = t.tw400_re[n1][k2];
            let wi = t.tw400_im[n1][k2];
            mid_re[n1][k2] = sr * wr - si * wi;
            mid_im[n1][k2] = sr * wi + si * wr;

            let mwr = t.tw400_re[n1][mirror];
            let mwi = t.tw400_im[n1][mirror];
            mid_re[n1][mirror] = sr * mwr + si * mwi;
            mid_im[n1][mirror] = sr * mwi - si * mwr;
        }
    }

    for k2 in 0..25 {
        let mut col_re = [0.0_f32; 16];
        let mut col_im = [0.0_f32; 16];
        for n1 in 0..16 {
            col_re[n1] = mid_re[n1][k2];
            col_im[n1] = mid_im[n1][k2];
        }
        fft16_inplace(&mut col_re, &mut col_im, &t.tw16_re, &t.tw16_im);
        for k1 in 0..16 {
            let k = 25 * k1 + k2;
            if k <= 200 {
                let mag2 = col_re[k1] * col_re[k1] + col_im[k1] * col_im[k1];
                power_out[k] = match k == 0 || k == 200 {
                    true => mag2,
                    false => 2.0 * mag2,
                };
            }
        }
    }
}

/// Trims leading & trailing silence from 16 kHz mono PCM while preserving natural speech margins.
/// Returns an empty slice when the entire recording is pure ambient silence.
pub fn trim_pcm_silence(pcm: &[f32]) -> &[f32] {
    if pcm.len() < WHISPER_HOP_LENGTH {
        return &[];
    }
    let total_frames = pcm.len() / WHISPER_HOP_LENGTH;
    let thresh_sq = WHISPER_SILENCE_RMS_THRESHOLD * WHISPER_SILENCE_RMS_THRESHOLD;

    let frame_active = |frame_idx: usize| -> bool {
        let start = frame_idx * WHISPER_HOP_LENGTH;
        let end = (start + WHISPER_HOP_LENGTH).min(pcm.len());
        let slice = &pcm[start..end];
        let mut sum_sq = 0.0_f32;
        for &s in slice {
            sum_sq += s * s;
        }
        (sum_sq / (slice.len().max(1) as f32)) >= thresh_sq
    };

    let Some(first_active) = (0..total_frames).find(|&i| frame_active(i)) else {
        return &[];
    };
    let last_active = (0..total_frames)
        .rev()
        .find(|&i| frame_active(i))
        .unwrap_or(first_active);

    let start_sample = first_active.saturating_sub(WHISPER_SILENCE_LEAD_FRAMES) * WHISPER_HOP_LENGTH;
    let end_sample = ((last_active + 1 + WHISPER_SILENCE_TRAIL_FRAMES) * WHISPER_HOP_LENGTH).min(pcm.len());
    &pcm[start_sample..end_sample]
}

/// Computes compact audio context frame count (even multiple of 64, <= 3000) for fast CPU encoding
/// on short clips while using full 3000-frame windows for long clips.
pub fn compact_whisper_mel_frames(pcm_samples: usize) -> usize {
    let raw_frames = pcm_samples / WHISPER_HOP_LENGTH + 1;
    if raw_frames >= whisper_mod::N_FRAMES {
        return raw_frames.div_ceil(2) * 2;
    }
    let padded = (raw_frames + WHISPER_COMPACT_TAIL_FRAMES).max(WHISPER_MIN_CTX_FRAMES);
    padded.div_ceil(64).saturating_mul(64).min(whisper_mod::N_FRAMES)
}

/// Fast, zero-allocation-per-frame Whisper log-mel spectrogram extractor matching OpenAI Whisper
/// and `candle_transformers::models::whisper::audio::pcm_to_mel`, computing STFT only on active
/// speech frames and filling silence padding directly with the silent log-mel floor.
pub fn compute_whisper_mel_fast(
    samples: &[f32],
    filters: &[f32],
    spans: &[(usize, usize)],
    num_mel_bins: usize,
    target_frames: usize,
) -> Vec<f32> {
    let t = whisper_fft_tables();
    let n_freqs = VOICE_WHISPER_N_FFT / 2 + 1;
    let silent_log10 = 1e-10_f32.log10();
    let mut mel = vec![silent_log10; num_mel_bins * target_frames];
    let active_frames = (samples.len() / WHISPER_HOP_LENGTH + 1).min(target_frames);

    let mut frame_buf = [0.0_f32; VOICE_WHISPER_N_FFT];
    let mut power_buf = [0.0_f32; 201];
    let mut global_max = silent_log10;

    for frame_idx in 0..active_frames {
        let offset = frame_idx * WHISPER_HOP_LENGTH;
        let avail = samples.len().saturating_sub(offset).min(VOICE_WHISPER_N_FFT);
        for j in 0..avail {
            frame_buf[j] = t.hann[j] * samples[offset + j];
        }
        if avail < VOICE_WHISPER_N_FFT {
            frame_buf[avail..].fill(0.0);
        }

        whisper_frame_power_spectrum(&frame_buf, &mut power_buf);

        for j in 0..num_mel_bins {
            let (k_start, k_end) = spans.get(j).copied().unwrap_or((0, n_freqs));
            let row_base = j * n_freqs;
            let mut sum = 0.0_f32;
            for k in k_start..k_end {
                sum += power_buf[k] * filters[row_base + k];
            }
            let log_v = sum.max(1e-10_f32).log10();
            if log_v > global_max {
                global_max = log_v;
            }
            mel[j * target_frames + frame_idx] = log_v;
        }
    }

    let floor = global_max - 8.0_f32;
    for v in &mut mel {
        *v = v.max(floor) * 0.25_f32 + 1.0_f32;
    }
    mel
}

/// Detects trailing 1-token, short n-gram (2..=9 repeated 3×), or full-clause/sentence
/// (10..=48 tokens repeated 2× back-to-back) Whisper repetition hallucination loops and
/// returns the redundant suffix length to trim.
pub fn detect_ngram_repeat_trim(generated: &[u32]) -> Option<usize> {
    let len = generated.len();
    if len >= 4 {
        let last = generated[len - 1];
        if generated[len - 4..].iter().all(|&tok| tok == last) {
            return Some(3);
        }
    }
    for period in 2..=WHISPER_NGRAM_MAX_SHORT_PERIOD {
        let needed = period * 3;
        if len >= needed {
            let a = &generated[len - period..len];
            let b = &generated[len - 2 * period..len - period];
            let c = &generated[len - 3 * period..len - 2 * period];
            if a == b && b == c {
                return Some(period * 2);
            }
        }
    }
    let max_clause = (len / 2).min(WHISPER_NGRAM_MAX_CLAUSE_PERIOD);
    for period in (WHISPER_NGRAM_MAX_SHORT_PERIOD + 1)..=max_clause {
        let a = &generated[len - period..len];
        let b = &generated[len - 2 * period..len - period];
        if a == b {
            return Some(period);
        }
    }
    None
}

fn run_whisper_segment(
    stt: &mut CachedSttEngine,
    mel_seg: &Tensor,
    speech_secs: f32,
    streaming_tight_budget: bool,
) -> Result<String> {
    stt.backend.reset_kv_cache();
    let audio_features = stt
        .backend
        .encoder_forward(mel_seg, true)
        .map_err(|e| ZenkoError::Provider(format!("Whisper encoder failed: {e}")))?;

    let max_positions = stt.backend.config().max_target_positions;
    let tokens_per_sec = match streaming_tight_budget {
        true => 7.5_f32,
        false => 10.0_f32,
    };
    let min_tokens = match streaming_tight_budget {
        true => 16usize,
        false => 32usize,
    };
    let duration_budget =
        ((speech_secs * tokens_per_sec).ceil() as usize).clamp(min_tokens, VOICE_WHISPER_MAX_DECODE_TOKENS);
    let sample_len = (max_positions / 2).min(duration_budget);
    let mut tokens: Vec<u32> = vec![stt.sot_token, stt.transcribe_token, stt.no_timestamps_token];
    let prompt_len = tokens.len();

    let mut no_speech_prob = 0.0_f64;

    for step in 0..sample_len {
        let tokens_t = Tensor::new(tokens.as_slice(), mel_seg.device())
            .and_then(|t| t.unsqueeze(0))
            .map_err(|e| ZenkoError::Provider(format!("Whisper token tensor failed: {e}")))?;
        let ys = stt
            .backend
            .decoder_forward(&tokens_t, &audio_features, step == 0)
            .map_err(|e| ZenkoError::Provider(format!("Whisper decoder failed: {e}")))?;

        if step == 0 {
            let first_logits = stt
                .backend
                .decoder_final_linear(
                    &ys.i((..1, 0..1))
                        .map_err(|e| ZenkoError::Provider(format!("slice failed: {e}")))?,
                )
                .and_then(|t| t.i(0))
                .and_then(|t| t.i(0))
                .map_err(|e| ZenkoError::Provider(format!("first logits failed: {e}")))?;
            if let Ok(probs) = softmax(&first_logits, 0)
                && let Ok(p) = probs
                    .i(stt.no_speech_token as usize)
                    .and_then(|v| v.to_scalar::<f32>())
            {
                no_speech_prob = p as f64;
                if no_speech_prob > WHISPER_NO_SPEECH_EARLY_EXIT {
                    return Ok(String::new());
                }
            }
        }

        let (_, seq_len, _) = ys
            .dims3()
            .map_err(|e| ZenkoError::Provider(format!("decoder output dims invalid: {e}")))?;
        let logits = stt
            .backend
            .decoder_final_linear(
                &ys.i((..1, seq_len - 1..))
                    .map_err(|e| ZenkoError::Provider(format!("tail slice failed: {e}")))?,
            )
            .and_then(|t| t.i(0))
            .and_then(|t| t.i(0))
            .and_then(|t| t.broadcast_add(&stt.suppress_tokens))
            .map_err(|e| ZenkoError::Provider(format!("Whisper logits failed: {e}")))?;

        let mut logits_v: Vec<f32> = logits
            .to_vec1()
            .map_err(|e| ZenkoError::Provider(format!("Whisper logits to_vec failed: {e}")))?;
        // OpenAI Whisper `SuppressBlank`: prevent quantized Q4_0 logits from emitting premature
        // `<|endoftext|>` on step 0 when the encoder already confirmed audible speech.
        if step == 0
            && no_speech_prob < WHISPER_SUPPRESS_BLANK_NO_SPEECH_MAX
            && let Some(eot_slot) = logits_v.get_mut(stt.eot_token as usize)
        {
            *eot_slot = f32::NEG_INFINITY;
        }
        let next_token = logits_v
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(idx, _)| idx as u32)
            .unwrap_or(stt.eot_token);

        if next_token == stt.eot_token || tokens.len() >= max_positions {
            break;
        }
        tokens.push(next_token);
        if let Some(trim_len) = detect_ngram_repeat_trim(&tokens[prompt_len..]) {
            let keep = tokens.len().saturating_sub(trim_len).max(prompt_len);
            tokens.truncate(keep);
            break;
        }
    }

    if no_speech_prob > 0.85 && tokens.len() <= prompt_len + 2 {
        return Ok(String::new());
    }
    let generated: Vec<u32> = tokens
        .into_iter()
        .skip(prompt_len)
        .filter(|&tok| tok < stt.no_timestamps_token)
        .collect();
    let text = stt
        .tokenizer
        .decode(&generated, true)
        .map_err(|e| ZenkoError::Provider(format!("Whisper token decode failed: {e}")))?;
    Ok(text.trim().to_string())
}

struct PreparedKokoroPlan {
    voice_pack: Tensor,
    chunks: Vec<Vec<i64>>,
    sample_rate: u32,
    pack_rows: usize,
    used_at: Instant,
}

fn ensure_and_prepare_kokoro(
    guard: &mut Option<CachedTtsEngine>,
    models_root: &Path,
    model_id_clean: &str,
    kokoro_voice: &str,
    text: &str,
    idle_unload_secs: u64,
    first_chunk_max_tokens: usize,
    steady_chunk_max_tokens: usize,
) -> Result<PreparedKokoroPlan> {
    evict_stale_tts(guard, idle_unload_secs);

    let needs_load = match guard.as_ref() {
        Some(existing) => existing.model_id != model_id_clean,
        None => true,
    };
    if needs_load {
        *guard = None;
        set_tts_snapshot(None);
        let loaded = load_kokoro_engine(models_root, model_id_clean)?;
        set_tts_snapshot(Some(loaded.model_id.clone()));
        *guard = Some(loaded);
    }

    let engine = guard
        .as_mut()
        .ok_or_else(|| ZenkoError::Provider("native TTS engine failed to initialize".into()))?;
    let used_at = Instant::now();
    engine.last_used = used_at;

    let voice_pack = load_kokoro_voice_tensor(engine, kokoro_voice)?;
    let is_gb = kokoro_voice.starts_with("bf_") || kokoro_voice.starts_with("bm_");
    let phonemes = phonemize_english(&mut engine.g2p_us, &mut engine.g2p_gb, None, text, is_gb)?;
    let chunks = phonemes_to_chunks_progressive(
        &phonemes,
        &engine.config.vocab,
        first_chunk_max_tokens,
        steady_chunk_max_tokens,
    );
    if chunks.is_empty() {
        return Err(ZenkoError::Provider(
            "nothing speakable produced by English G2P".into(),
        ));
    }
    let sample_rate = engine.config.sample_rate.max(16_000);
    let pack_rows = voice_pack.dim(0).unwrap_or(1);
    Ok(PreparedKokoroPlan {
        voice_pack,
        chunks,
        sample_rate,
        pack_rows,
        used_at,
    })
}

fn forward_kokoro_chunk(
    engine: &CachedTtsEngine,
    voice_pack: &Tensor,
    pack_rows: usize,
    chunk: &[i64],
    speed: f32,
) -> Result<Vec<f32>> {
    let row_idx = chunk.len().min(pack_rows.saturating_sub(1));
    let ref_s = voice_pack
        .i(row_idx)
        .and_then(|t| t.reshape((1, 256)))
        .map_err(|e| ZenkoError::Provider(format!("voice style slice failed: {e}")))?;
    let audio_t = engine
        .model
        .forward(chunk, &ref_s, speed, &Device::Cpu)
        .map_err(|e| ZenkoError::Provider(format!("Kokoro-82M Candle forward failed: {e}")))?;
    audio_t
        .flatten_all()
        .and_then(|t| t.to_vec1())
        .map_err(|e| ZenkoError::Provider(format!("Kokoro audio extract failed: {e}")))
}

/// Streaming handle for native Candle Kokoro-82M incremental PCM output.
/// Uses the single shared in-process model instance (0 extra RAM) and a bounded
/// backpressure channel (`VOICE_TTS_STREAM_CHANNEL_CAPACITY`) that stops inference
/// immediately if the caller cancels or disconnects.
pub struct NativeTtsStream {
    pub sample_rate: u32,
    pub voice: String,
    pub rx: tokio::sync::mpsc::Receiver<Vec<u8>>,
}

/// Synthesizes local speech and streams length-prefixed 16-bit LE PCM (`ZKTS`) frames
/// via declarative `VoiceLocalEngine` dispatch (Candle Kokoro, Chotu-TTS, Kitten-TTS-2, Kokoro Q4 ONNX, NeuTTS-2E).
pub async fn synthesize_native_tts_stream(
    models_root: PathBuf,
    model_id: String,
    text: String,
    voice: String,
    rate: f32,
    idle_unload_secs: u64,
) -> Result<NativeTtsStream> {
    let model_id_clean = match model_id.trim().is_empty() {
        true => VOICE_KOKORO_DEFAULT_MODEL_ID.to_string(),
        false => model_id.trim().to_string(),
    };
    let engine = find_voice_local_model(&model_id_clean)
        .map(|d| d.engine)
        .unwrap_or(VoiceLocalEngine::CandleKokoro);
    match engine {
        VoiceLocalEngine::OnnxChotu
        | VoiceLocalEngine::OnnxKitten
        | VoiceLocalEngine::OnnxKokoro
        | VoiceLocalEngine::OnnxNeuTts => {
            return crate::onnx_voice::synthesize_onnx_tts_stream(
                models_root,
                model_id_clean,
                engine,
                text,
                voice,
                rate,
                idle_unload_secs,
            )
            .await;
        }
        VoiceLocalEngine::CliPhonon | VoiceLocalEngine::CliZonos3 => {
            return Err(ZenkoError::Provider(format!(
                "local model `{model_id_clean}` uses buffered WAV synthesis"
            )));
        }
        VoiceLocalEngine::CandleKokoro => {}
        _ => {
            return Err(ZenkoError::Provider(format!(
                "model `{model_id_clean}` is not a TTS model"
            )));
        }
    }

    let kokoro_voice = resolve_kokoro_voice(&voice);
    let speed = rate.clamp(0.5, 2.0);
    let (init_tx, init_rx) = tokio::sync::oneshot::channel::<Result<(u32, String)>>();
    let (frame_tx, frame_rx) =
        tokio::sync::mpsc::channel::<Vec<u8>>(VOICE_TTS_STREAM_CHANNEL_CAPACITY);

    tokio::task::spawn_blocking(move || {
        let mut guard = match tts_cache_cell().lock() {
            Ok(g) => g,
            Err(_) => {
                let _ = init_tx.send(Err(ZenkoError::Provider(
                    "native TTS cache lock poisoned".into(),
                )));
                return;
            }
        };

        let plan = match ensure_and_prepare_kokoro(
            &mut guard,
            &models_root,
            &model_id_clean,
            &kokoro_voice,
            &text,
            idle_unload_secs,
            VOICE_KOKORO_FIRST_CHUNK_MAX_TOKENS,
            VOICE_KOKORO_MAX_CHUNK_TOKENS,
        ) {
            Ok(p) => p,
            Err(e) => {
                let _ = init_tx.send(Err(e));
                return;
            }
        };

        if init_tx.send(Ok((plan.sample_rate, kokoro_voice))).is_err() {
            return;
        }

        if frame_tx
            .blocking_send(encode_pcm_stream_header(plan.sample_rate).to_vec())
            .is_err()
        {
            return;
        }

        let total_chunks = plan.chunks.len();
        if let Some(engine) = guard.as_ref() {
            for (idx, chunk) in plan.chunks.iter().enumerate() {
                if frame_tx.is_closed() {
                    break;
                }
                let Ok(samples) = forward_kokoro_chunk(
                    engine,
                    &plan.voice_pack,
                    plan.pack_rows,
                    chunk,
                    speed,
                ) else {
                    break;
                };
                let pause_ms = match idx > 0 {
                    true => VOICE_KOKORO_INTER_CHUNK_PAUSE_MS,
                    false => 0,
                };
                let frame = encode_pcm_stream_frame(&samples, pause_ms, idx + 1 == total_chunks);
                if frame_tx.blocking_send(frame).is_err() {
                    break;
                }
            }
        }

        if idle_unload_secs == 0 {
            *guard = None;
            set_tts_snapshot(None);
        }
        drop(guard);
        schedule_idle_reap(true, idle_unload_secs, plan.used_at);
    });

    let (sample_rate, resolved_voice) = init_rx
        .await
        .map_err(|_| ZenkoError::Provider("native TTS stream worker cancelled".into()))??;

    Ok(NativeTtsStream {
        sample_rate,
        voice: resolved_voice,
        rx: frame_rx,
    })
}

/// Synthesizes local speech (`audio/wav`) via declarative `VoiceLocalEngine` dispatch
/// across Candle, ONNX Runtime (`Chotu`, `Kitten-2-Mini`, `Kokoro-Q4`, `NeuTTS-2E`), and native CLI (`Phonon`, `ZONOS3`).
pub async fn synthesize_native_tts(
    models_root: PathBuf,
    model_id: String,
    text: String,
    voice: String,
    rate: f32,
    idle_unload_secs: u64,
) -> Result<TtsAudio> {
    let model_id_clean = match model_id.trim().is_empty() {
        true => VOICE_KOKORO_DEFAULT_MODEL_ID.to_string(),
        false => model_id.trim().to_string(),
    };
    let engine = find_voice_local_model(&model_id_clean)
        .map(|d| d.engine)
        .unwrap_or(VoiceLocalEngine::CandleKokoro);
    match engine {
        VoiceLocalEngine::OnnxChotu
        | VoiceLocalEngine::OnnxKitten
        | VoiceLocalEngine::OnnxKokoro
        | VoiceLocalEngine::OnnxNeuTts => {
            return crate::onnx_voice::synthesize_onnx_tts(
                models_root,
                model_id_clean,
                engine,
                text,
                voice,
                rate,
                idle_unload_secs,
            )
            .await;
        }
        VoiceLocalEngine::CliPhonon => {
            return crate::cli_voice::synthesize_phonon_cli(
                models_root,
                model_id_clean,
                text,
                voice,
                rate,
            )
            .await;
        }
        VoiceLocalEngine::CliZonos3 => {
            return crate::cli_voice::synthesize_zonos3_cli(
                models_root,
                model_id_clean,
                text,
                voice,
                rate,
            )
            .await;
        }
        VoiceLocalEngine::CandleKokoro => {}
        _ => {
            return Err(ZenkoError::Provider(format!(
                "model `{model_id_clean}` is not a TTS model"
            )));
        }
    }

    let kokoro_voice = resolve_kokoro_voice(&voice);
    let speed = rate.clamp(0.5, 2.0);

    let (result, used_at) = tokio::task::spawn_blocking(move || -> Result<(TtsAudio, Instant)> {
        let mut guard = tts_cache_cell()
            .lock()
            .map_err(|_| ZenkoError::Provider("native TTS cache lock poisoned".into()))?;
        let plan = ensure_and_prepare_kokoro(
            &mut guard,
            &models_root,
            &model_id_clean,
            &kokoro_voice,
            &text,
            idle_unload_secs,
            VOICE_KOKORO_MAX_CHUNK_TOKENS,
            VOICE_KOKORO_MAX_CHUNK_TOKENS,
        )?;

        let pause_samples = (plan.sample_rate as usize) / 12;
        let mut pcm_out: Vec<f32> = Vec::new();
        let engine = guard
            .as_ref()
            .ok_or_else(|| ZenkoError::Provider("native TTS engine unavailable".into()))?;

        for (idx, chunk) in plan.chunks.iter().enumerate() {
            let samples =
                forward_kokoro_chunk(engine, &plan.voice_pack, plan.pack_rows, chunk, speed)?;
            if idx > 0 && !pcm_out.is_empty() {
                pcm_out.extend(std::iter::repeat_n(0.0_f32, pause_samples));
            }
            pcm_out.extend_from_slice(&samples);
        }

        if idle_unload_secs == 0 {
            *guard = None;
            set_tts_snapshot(None);
        }

        let wav_bytes = encode_pcm16_mono_wav(&pcm_out, plan.sample_rate);
        Ok((
            TtsAudio {
                bytes: wav_bytes,
                mime_type: "audio/wav".into(),
                provider: "native_rust".into(),
                voice: kokoro_voice,
            },
            plan.used_at,
        ))
    })
    .await
    .map_err(|e| ZenkoError::Provider(format!("native TTS worker panicked: {e}")))??;

    schedule_idle_reap(true, idle_unload_secs, used_at);
    Ok(result)
}

fn transcribe_pcm_16k_blocking(
    models_root: &Path,
    model_id_clean: &str,
    pcm_16k: &[f32],
    idle_unload_secs: u64,
    streaming_tight_budget: bool,
) -> Result<(SttResult, Instant)> {
    let trimmed = trim_pcm_silence(pcm_16k);
    if trimmed.is_empty() {
        return Ok((
            SttResult {
                text: String::new(),
                provider: "native_rust".into(),
                language: "en".into(),
            },
            Instant::now(),
        ));
    }

    let mut guard = stt_cache_cell()
        .lock()
        .map_err(|_| ZenkoError::Provider("native STT cache lock poisoned".into()))?;
    evict_stale_stt(&mut guard, idle_unload_secs);

    let needs_load = match guard.as_ref() {
        Some(existing) => existing.model_id != model_id_clean,
        None => true,
    };
    if needs_load {
        *guard = None;
        set_stt_snapshot(None);
        let loaded = load_whisper_engine(models_root, model_id_clean)?;
        set_stt_snapshot(Some(loaded.model_id.clone()));
        *guard = Some(loaded);
    }

    let stt = guard
        .as_mut()
        .ok_or_else(|| ZenkoError::Provider("native STT engine failed to initialize".into()))?;
    let now = Instant::now();
    stt.last_used = now;

    let num_mel_bins = stt.backend.config().num_mel_bins;
    let mel_frames = compact_whisper_mel_frames(trimmed.len());
    let mel_vec = compute_whisper_mel_fast(
        trimmed,
        &stt.mel_filters,
        &stt.mel_filter_spans,
        num_mel_bins,
        mel_frames,
    );
    if mel_frames == 0 {
        if idle_unload_secs == 0 {
            *guard = None;
            set_stt_snapshot(None);
        }
        return Ok((
            SttResult {
                text: String::new(),
                provider: "native_rust".into(),
                language: "en".into(),
            },
            now,
        ));
    }

    let mel = Tensor::from_vec(mel_vec, (1, num_mel_bins, mel_frames), &Device::Cpu)
        .map_err(|e| ZenkoError::Provider(format!("Whisper mel tensor failed: {e}")))?;

    let total_speech_secs = (trimmed.len() as f32) / (VOICE_WHISPER_SAMPLE_RATE as f32);
    let mut seek = 0usize;
    let mut parts: Vec<String> = Vec::new();
    while seek < mel_frames {
        let seg_len = (mel_frames - seek).min(whisper_mod::N_FRAMES);
        if seg_len < 16 {
            break;
        }
        let mel_seg = mel
            .narrow(2, seek, seg_len)
            .map_err(|e| ZenkoError::Provider(format!("Whisper mel narrow failed: {e}")))?;
        let seg_secs = ((seg_len as f32) / 100.0).min(total_speech_secs.max(1.0));
        let chunk_text = run_whisper_segment(stt, &mel_seg, seg_secs, streaming_tight_budget)?;
        if !chunk_text.is_empty() {
            parts.push(chunk_text);
        }
        seek += seg_len;
    }

    if idle_unload_secs == 0 {
        *guard = None;
        set_stt_snapshot(None);
    }

    Ok((
        SttResult {
            text: parts.join(" ").trim().to_string(),
            provider: "native_rust".into(),
            language: "en".into(),
        },
        now,
    ))
}

/// Transcribes pre-decoded 16 kHz mono `f32` PCM speech purely in-process via declarative
/// `VoiceLocalEngine` dispatch (`TinyASR`, `Moonshine Q4`, `Parakeet/Koyal TDT`, `Qwen3-ASR`,
/// or `Candle Whisper GGUF/Safetensors`), honoring an optional language hint (`"auto"`, `"en"`, `"ta"`, ...).
pub async fn transcribe_native_pcm_16k_with_lang(
    models_root: PathBuf,
    model_id: String,
    pcm_16k: Vec<f32>,
    language_hint: String,
    idle_unload_secs: u64,
    streaming_tight_budget: bool,
) -> Result<SttResult> {
    let model_id_clean = match model_id.trim().is_empty() {
        true => VOICE_WHISPER_DEFAULT_MODEL_ID.to_string(),
        false => model_id.trim().to_string(),
    };
    let engine = find_voice_local_model(&model_id_clean)
        .map(|d| d.engine)
        .unwrap_or(VoiceLocalEngine::CandleWhisper);
    match engine {
        VoiceLocalEngine::TinyAsr => {
            return crate::tinyasr_voice::transcribe_tinyasr_pcm_16k(
                models_root,
                model_id_clean,
                pcm_16k,
                language_hint,
                idle_unload_secs,
                streaming_tight_budget,
            )
            .await;
        }
        VoiceLocalEngine::OnnxMoonshine => {
            return crate::onnx_voice::transcribe_moonshine_pcm_16k(
                models_root,
                model_id_clean,
                pcm_16k,
                idle_unload_secs,
                streaming_tight_budget,
            )
            .await;
        }
        VoiceLocalEngine::OnnxParakeetTdt | VoiceLocalEngine::OnnxNemoTdt => {
            return crate::nemo_tdt::transcribe_nemo_tdt_pcm_16k(
                models_root,
                model_id_clean,
                engine,
                pcm_16k,
                idle_unload_secs,
            )
            .await;
        }
        VoiceLocalEngine::CliQwen3Asr => {
            return crate::cli_voice::transcribe_qwen3_asr_cli(
                models_root,
                model_id_clean,
                pcm_16k,
            )
            .await;
        }
        _ => {}
    }

    let (result, used_at) = tokio::task::spawn_blocking(move || {
        transcribe_pcm_16k_blocking(
            &models_root,
            &model_id_clean,
            &pcm_16k,
            idle_unload_secs,
            streaming_tight_budget,
        )
    })
    .await
    .map_err(|e| ZenkoError::Provider(format!("native STT worker panicked: {e}")))??;

    schedule_idle_reap(false, idle_unload_secs, used_at);
    Ok(result)
}

/// Backwards-compatible wrapper defaulting `language_hint` to `"auto"`.
pub async fn transcribe_native_pcm_16k(
    models_root: PathBuf,
    model_id: String,
    pcm_16k: Vec<f32>,
    idle_unload_secs: u64,
    streaming_tight_budget: bool,
) -> Result<SttResult> {
    transcribe_native_pcm_16k_with_lang(
        models_root,
        model_id,
        pcm_16k,
        "auto".to_string(),
        idle_unload_secs,
        streaming_tight_budget,
    )
    .await
}

/// Transcribes WAV speech purely locally with an explicit language hint.
pub async fn transcribe_native_stt_with_lang(
    models_root: PathBuf,
    model_id: String,
    audio_bytes: Vec<u8>,
    language_hint: String,
    idle_unload_secs: u64,
) -> Result<SttResult> {
    let pcm_16k = tokio::task::spawn_blocking(move || decode_wav_pcm_16k_mono(&audio_bytes))
        .await
        .map_err(|e| ZenkoError::Provider(format!("WAV decode worker panicked: {e}")))??;
    transcribe_native_pcm_16k_with_lang(
        models_root,
        model_id,
        pcm_16k,
        language_hint,
        idle_unload_secs,
        false,
    )
    .await
}

/// Transcribes WAV speech purely locally (TinyASR, Moonshine Q4, Parakeet Tamil-Kili, Koyal Tamil,
/// Qwen3-ASR GGUF, or Candle Whisper) by decoding to 16 kHz mono PCM and sharing the unified dispatcher.
pub async fn transcribe_native_stt(
    models_root: PathBuf,
    model_id: String,
    audio_bytes: Vec<u8>,
    idle_unload_secs: u64,
) -> Result<SttResult> {
    transcribe_native_stt_with_lang(
        models_root,
        model_id,
        audio_bytes,
        "auto".to_string(),
        idle_unload_secs,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_whisper_mel_parity_silence_trim_ngram_guard_and_nonblocking_status() {
        // 1. Silence trimming
        let pure_silence = vec![0.0_f32; 16_000];
        assert!(trim_pcm_silence(&pure_silence).is_empty());

        let mut padded_tone = vec![0.0_f32; 32_000];
        for i in 12_000..20_000 {
            padded_tone[i] = ((i as f32 / 16_000.0) * 440.0 * TAU).sin() * 0.4;
        }
        let trimmed = trim_pcm_silence(&padded_tone);
        assert!(trimmed.len() < padded_tone.len());
        assert!(trimmed.len() >= 8_000, "speech body must remain intact");

        // 2. Compact audio_ctx sizing
        assert_eq!(compact_whisper_mel_frames(48_000), 448); // 3s -> 448 frames vs 3000!
        assert!(compact_whisper_mel_frames(80_000) <= 704);
        assert_eq!(compact_whisper_mel_frames(480_000), 3002);

        // 3. Exact mathematical parity with Candle's pcm_to_mel on active frames
        let filters = build_whisper_mel_filters(80);
        let spans = build_mel_filter_spans(&filters, 80);
        let clip: Vec<f32> = (0..16_000)
            .map(|i| {
                let t = i as f32 / 16_000.0;
                (t * 320.0 * TAU).sin() * 0.35 + (t * 880.0 * TAU).sin() * 0.2
            })
            .collect();
        let ref_mel = candle_transformers::models::whisper::audio::log_mel_spectrogram_(
            &clip,
            &filters,
            VOICE_WHISPER_N_FFT,
            WHISPER_HOP_LENGTH,
            80,
            false,
        );
        let ref_frames = ref_mel.len() / 80;
        let fast_mel = compute_whisper_mel_fast(&clip, &filters, &spans, 80, ref_frames);
        assert_eq!(fast_mel.len(), ref_mel.len());
        let mut max_diff = 0.0_f32;
        for (&a, &b) in fast_mel.iter().zip(ref_mel.iter()) {
            let d = (a - b).abs();
            if d > max_diff {
                max_diff = d;
            }
        }
        assert!(
            max_diff < 1e-3,
            "fast 16x25 FFT mel diverged from Candle reference: max_diff={max_diff}"
        );

        // 4. Multi-token hallucination loop detector
        assert_eq!(detect_ngram_repeat_trim(&[10, 20, 30, 40]), None);
        assert_eq!(detect_ngram_repeat_trim(&[10, 42, 42, 42, 42]), Some(3));
        assert_eq!(
            detect_ngram_repeat_trim(&[1, 2, 7, 8, 9, 7, 8, 9, 7, 8, 9]),
            Some(6)
        );

        // 5. Non-blocking native_voice_status even when STT mutex is held!
        let _stt_lock = stt_cache_cell().lock().expect("acquire stt lock");
        let t0 = Instant::now();
        let _status = native_voice_status(Path::new("/tmp"), "kokoro-82m-candle", "whisper-tiny-en-q8");
        assert!(
            t0.elapsed() < Duration::from_millis(200),
            "native_voice_status must never block on STT inference mutex"
        );
    }

    #[test]
    fn whisper_mel_filters_and_wav_roundtrip_work_deterministically() {
        let filters = build_whisper_mel_filters(80);
        assert_eq!(filters.len(), 80 * 201);
        assert!(filters.iter().all(|v| v.is_finite() && *v >= 0.0));
        let row_sum: f32 = filters[0..201].iter().sum();
        assert!(row_sum > 0.0, "first mel filter bin must have positive area");

        let sr: u32 = 24_000;
        let samples: Vec<f32> = (0..2400)
            .map(|i| ((i as f32 / sr as f32) * 440.0 * std::f32::consts::TAU).sin() * 0.5)
            .collect();
        let wav = encode_pcm16_mono_wav(&samples, sr);
        let decoded = decode_wav_pcm_16k_mono(&wav).expect("decode synthetic wav");
        assert_eq!(decoded.len(), 1600);
        assert!(decoded.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
    }

    #[test]
    fn detect_ngram_repeat_trim_catches_full_sentence_whisper_loops() {
        // 15-token clause repeated twice back-to-back (matching real Whisper Q8 sentence loops).
        let clause: Vec<u32> = (100..115).collect();
        let mut doubled = clause.clone();
        doubled.extend_from_slice(&clause);
        assert_eq!(detect_ngram_repeat_trim(&doubled), Some(15));
        // Distinct non-repeating 20-token sequence stays untouched.
        let unique: Vec<u32> = (200..220).collect();
        assert_eq!(detect_ngram_repeat_trim(&unique), None);
    }

    /// Live pure-Rust end-to-end Kokoro-82M (mmap safetensors) -> Whisper Tiny EN Q4_0 & Q8_0 roundtrip.
    #[tokio::test]
    #[ignore]
    async fn live_pure_rust_kokoro_tts_to_whisper_stt_roundtrip() {
        let home = std::env::var("HOME").expect("HOME env");
        let root = PathBuf::from(home)
            .join(".zenko")
            .join("models")
            .join("voice");

        // 1. First TTS call converts `.pth` -> mmap `.safetensors` (if not already converted) and unloads immediately (0s).
        let t0 = Instant::now();
        let audio = synthesize_native_tts(
            root.clone(),
            "kokoro-82m-candle".into(),
            "Hello! Pure Rust offline voice synthesis is working smoothly.".into(),
            "af_heart".into(),
            1.0,
            0,
        )
        .await
        .expect("native Kokoro synthesis");
        let tts_first_ms = t0.elapsed().as_millis();
        assert!(audio.bytes.len() > 20_000, "expected real WAV bytes");
        assert!(
            root.join("kokoro-82m-candle/kokoro-v1_0.safetensors").is_file(),
            "expected kokoro-v1_0.safetensors mmap cache to be created"
        );
        assert!(
            !native_voice_status(&root, "kokoro-82m-candle", "whisper-tiny-en-q4").tts_loaded,
            "idle_unload_secs=0 must unload TTS immediately"
        );

        // 2. Reload Kokoro fresh from mmap `.safetensors` (0 MB -> load -> synth -> unload) to verify fast cold reload!
        let t_mmap = Instant::now();
        let audio_mmap = synthesize_native_tts(
            root.clone(),
            "kokoro-82m-candle".into(),
            "Quick reload test.".into(),
            "af_heart".into(),
            1.0,
            0,
        )
        .await
        .expect("native Kokoro mmap reload synthesis");
        let tts_mmap_reload_ms = t_mmap.elapsed().as_millis();
        assert!(audio_mmap.bytes.len() > 10_000);

        // 3. Benchmark 4-bit Whisper Tiny EN (24.5 MB Q4_0) with immediate unload (0s)
        let t_q4 = Instant::now();
        let stt_q4 = transcribe_native_stt(
            root.clone(),
            "whisper-tiny-en-q4".into(),
            audio.bytes.clone(),
            0,
        )
        .await
        .expect("native Whisper Q4_0 transcription");
        let stt_q4_ms = t_q4.elapsed().as_millis();
        assert!(
            !native_voice_status(&root, "kokoro-82m-candle", "whisper-tiny-en-q4").stt_loaded,
            "idle_unload_secs=0 must unload STT immediately"
        );

        // 4. Compare against 8-bit Whisper Tiny EN (42.2 MB Q8_0) if installed
        let q8_summary = if is_local_voice_model_installed(&root, "whisper-tiny-en-q8") {
            let t_q8 = Instant::now();
            let stt_q8 = transcribe_native_stt(
                root.clone(),
                "whisper-tiny-en-q8".into(),
                audio.bytes.clone(),
                0,
            )
            .await
            .expect("native Whisper Q8_0 transcription");
            format!("Q8={}ms ({:?})", t_q8.elapsed().as_millis(), stt_q8.text)
        } else {
            "Q8=not-installed".to_string()
        };

        println!(
            "PURE RUST 4-BIT & MMAP BENCH: TTS first={}ms mmap_cold={}ms | STT Q4={}ms ({:?}) | {}",
            tts_first_ms, tts_mmap_reload_ms, stt_q4_ms, stt_q4.text, q8_summary
        );
        let lower = stt_q4.text.to_lowercase();
        assert!(
            lower.contains("hello") && lower.contains("voice") && lower.contains("working"),
            "unexpected Q4_0 transcript: {:?}",
            stt_q4.text
        );
    }

    #[tokio::test]
    #[ignore = "requires all 7 local voice models in ~/.zenko/models/voice"]
    async fn live_all_seven_local_voice_models() {
        let home = std::env::var("HOME").expect("HOME env");
        let root = PathBuf::from(home).join(".zenko/models/voice");
        let sample_text = "Hello from Zenko, local speech synthesis is working smoothly.";

        let tts_cases: &[(&str, &str)] = &[
            ("chotu-tts-v0.3-int8", "af_heart"),
            ("kitten-tts-2-mini-int4", "eleanor"),
            ("kokoro-82m-onnx-q4", "af_heart"),
            ("kokoro-82m-candle", "af_heart"),
            ("phonon-31m-en-q4k", "default"),
            ("neutts-2e-int8", "emily"),
            ("zonos3-mini-q4", "Savannah_en-American_F_1"),
        ];

        let mut failures: Vec<String> = Vec::new();
        let mut generated_wavs: Vec<(&str, Vec<u8>)> = Vec::new();

        for &(model_id, voice) in tts_cases {
            let installed = is_local_voice_model_installed(&root, model_id);
            if !installed {
                failures.push(format!("{model_id}: NOT INSTALLED"));
                println!("TTS {:<24} | NOT INSTALLED", model_id);
                continue;
            }
            let t0 = Instant::now();
            match synthesize_native_tts(
                root.clone(),
                model_id.into(),
                sample_text.into(),
                voice.into(),
                1.0,
                0,
            )
            .await
            {
                Ok(audio) => {
                    let ms = t0.elapsed().as_millis();
                    let wav_len = audio.bytes.len();
                    let sr = if wav_len >= 28 {
                        u32::from_le_bytes([
                            audio.bytes[24],
                            audio.bytes[25],
                            audio.bytes[26],
                            audio.bytes[27],
                        ])
                    } else {
                        0
                    };
                    let pcm_samples: Vec<f32> = audio
                        .bytes
                        .get(44..)
                        .unwrap_or(&[])
                        .chunks_exact(2)
                        .map(|c| i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.0)
                        .collect();
                    let dur_s = if sr > 0 {
                        pcm_samples.len() as f64 / sr as f64
                    } else {
                        0.0
                    };
                    let rms = if !pcm_samples.is_empty() {
                        (pcm_samples.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>()
                            / pcm_samples.len() as f64)
                            .sqrt()
                    } else {
                        0.0
                    };
                    let rtf = if dur_s > 0.0 {
                        (ms as f64 / 1000.0) / dur_s
                    } else {
                        999.0
                    };
                    println!(
                        "TTS {:<24} | OK | {:>6} ms | dur={:.2}s | sr={}Hz | rms={:.4} | RTF={:.3}x | bytes={}",
                        model_id, ms, dur_s, sr, rms, rtf, wav_len
                    );
                    if dur_s < 0.5 || rms < 0.003 {
                        failures.push(format!(
                            "{model_id}: audio too short or silent (dur={dur_s:.2}s, rms={rms:.4})"
                        ));
                    } else {
                        generated_wavs.push((model_id, audio.bytes));
                    }
                }
                Err(e) => {
                    println!("TTS {:<24} | ERR | {}", model_id, e);
                    failures.push(format!("{model_id}: {e}"));
                }
            }
        }

        // Measure warm streaming TTFA for all 3 in-process streaming ONNX TTS engines.
        for &(model_id, voice) in &[
            ("chotu-tts-v0.3-int8", "af_heart"),
            ("kitten-tts-2-mini-int4", "eleanor"),
            ("kokoro-82m-onnx-q4", "af_heart"),
        ] {
            if !is_local_voice_model_installed(&root, model_id) {
                continue;
            }
            // Prime once, then time warm streaming TTFA + total.
            let _ = synthesize_native_tts(
                root.clone(),
                model_id.into(),
                "Warmup.".into(),
                voice.into(),
                1.0,
                60,
            )
            .await;
            let t0 = Instant::now();
            match synthesize_native_tts_stream(
                root.clone(),
                model_id.into(),
                sample_text.into(),
                voice.into(),
                1.0,
                0,
            )
            .await
            {
                Ok(mut stream) => {
                    let mut ttfa_ms = None;
                    let mut total_bytes = 0usize;
                    let mut frames = 0usize;
                    while let Some(chunk) = stream.rx.recv().await {
                        if ttfa_ms.is_none() && frames > 0 {
                            ttfa_ms = Some(t0.elapsed().as_millis());
                        }
                        total_bytes += chunk.len();
                        frames += 1;
                    }
                    let total_ms = t0.elapsed().as_millis();
                    println!(
                        "STREAM {:<21} | WARM | TTFA={:>4} ms | total={:>5} ms | frames={} | bytes={}",
                        model_id,
                        ttfa_ms.unwrap_or(total_ms),
                        total_ms,
                        frames,
                        total_bytes
                    );
                    if frames < 2 || total_bytes < 10_000 {
                        failures.push(format!(
                            "stream {model_id}: insufficient stream data (frames={frames}, bytes={total_bytes})"
                        ));
                    }
                }
                Err(e) => {
                    failures.push(format!("stream {model_id}: {e}"));
                }
            }
        }

        // Now verify Moonshine Tiny Q4 STT (cold + warm) and compare with Whisper Tiny Q4 across every TTS WAV!
        for stt_id in ["moonshine-tiny-q4", "whisper-tiny-en-q4"] {
            if !is_local_voice_model_installed(&root, stt_id) {
                failures.push(format!("{stt_id}: NOT INSTALLED"));
                println!("STT {:<24} | NOT INSTALLED", stt_id);
                continue;
            }
            for (idx, (src_tts, wav)) in generated_wavs.iter().enumerate() {
                let keep_warm = if idx + 1 < generated_wavs.len() { 60 } else { 0 };
                let t0 = Instant::now();
                match transcribe_native_stt(root.clone(), stt_id.into(), wav.clone(), keep_warm).await {
                    Ok(res) => {
                        let ms = t0.elapsed().as_millis();
                        println!(
                            "STT {:<24} <- {:<24} | {:>5} ms ({}) | {:?}",
                            stt_id,
                            src_tts,
                            ms,
                            if idx == 0 { "cold" } else { "warm" },
                            res.text
                        );
                        let lower = res.text.to_ascii_lowercase();
                        let hits = ["hello", "speech", "working", "smooth", "local"]
                            .iter()
                            .filter(|&&kw| lower.contains(kw))
                            .count();
                        if hits < 2 {
                            failures.push(format!(
                                "{stt_id} <- {src_tts}: low intelligibility ({:?})",
                                res.text
                            ));
                        }
                    }
                    Err(e) => {
                        println!("STT {:<24} <- {:<24} | ERR | {}", stt_id, src_tts, e);
                        failures.push(format!("{stt_id} <- {src_tts}: {e}"));
                    }
                }
            }
        }

        assert!(
            failures.is_empty(),
            "Local voice model live smoke failures:\n{}",
            failures.join("\n")
        );
    }

    #[tokio::test]
    #[ignore = "requires local EN/TA/Tanglish STT models in ~/.zenko/models/voice"]
    async fn live_multilingual_stt_en_ta_tanglish() {
        let home = std::env::var("HOME").expect("HOME env");
        let root = PathBuf::from(home).join(".zenko/models/voice");

        // Synthesize 3 real test clips locally (zero network): English (Phonon), Tamil + Tanglish (ZONOS3).
        let en_wav = synthesize_native_tts(
            root.clone(),
            "phonon-31m-en-q4k".into(),
            "Hello from Zenko, local speech recognition is working smoothly.".into(),
            "default".into(),
            1.0,
            0,
        )
        .await
        .expect("English TTS clip")
        .bytes;

        let ta_wav = synthesize_native_tts(
            root.clone(),
            "zonos3-mini-q4".into(),
            "வணக்கம், தமிழ் பேச்சு அங்கீகாரம் நன்றாக வேலை செய்கிறது.".into(),
            "Sravya_te_F_1".into(),
            1.0,
            0,
        )
        .await
        .expect("Tamil TTS clip")
        .bytes;

        let tanglish_wav = synthesize_native_tts(
            root.clone(),
            "zonos3-mini-q4".into(),
            "வணக்கம் நண்பா, இந்த React component bug fix பண்ணி test பண்ணுங்க please.".into(),
            "Sravya_te_F_1".into(),
            1.0,
            0,
        )
        .await
        .expect("Tanglish TTS clip")
        .bytes;
        println!(
            "CLIPS: en={}B ta={}B tanglish={}B",
            en_wav.len(),
            ta_wav.len(),
            tanglish_wav.len()
        );

        let mut failures: Vec<String> = Vec::new();

        // 1. Pure-English fast ONNX models
        for stt_id in ["moonshine-base-q4", "moonshine-tiny-q4"] {
            if !is_local_voice_model_installed(&root, stt_id) {
                failures.push(format!("{stt_id}: NOT INSTALLED"));
                continue;
            }
            let t0 = Instant::now();
            let r_cold = transcribe_native_stt(root.clone(), stt_id.into(), en_wav.clone(), 60).await;
            let cold_ms = t0.elapsed().as_millis();
            let t1 = Instant::now();
            let r_warm = transcribe_native_stt(root.clone(), stt_id.into(), en_wav.clone(), 0).await;
            let warm_ms = t1.elapsed().as_millis();
            match (r_cold, r_warm) {
                (Ok(_), Ok(res)) => {
                    println!(
                        "STT {:<26} [EN]       | cold={:>5}ms warm={:>4}ms | {:?}",
                        stt_id, cold_ms, warm_ms, res.text
                    );
                    let low = res.text.to_ascii_lowercase();
                    if !low.contains("hello") || !low.contains("working") {
                        failures.push(format!("{stt_id} [EN]: low accuracy {:?}", res.text));
                    }
                }
                (Err(e), _) | (_, Err(e)) => {
                    println!("STT {:<26} [EN]       | ERR | {}", stt_id, e);
                    failures.push(format!("{stt_id} [EN]: {e}"));
                }
            }
        }

        // 2. Tamil / Tanglish / Multilingual local models
        for stt_id in [
            "parakeet-tamil-kili-int8",
            "koyal-ta-120m-int8",
            "tamil-asr-qwen3-q4",
        ] {
            if !is_local_voice_model_installed(&root, stt_id) {
                failures.push(format!("{stt_id}: NOT INSTALLED"));
                println!("STT {:<26} | NOT INSTALLED", stt_id);
                continue;
            }
            let clips: &[(&str, &Vec<u8>)] = &[
                ("EN", &en_wav),
                ("TA", &ta_wav),
                ("TANGLISH", &tanglish_wav),
            ];
            for (idx, &(label, wav)) in clips.iter().enumerate() {
                let keep = if idx + 1 < clips.len() { 60 } else { 0 };
                let t0 = Instant::now();
                match transcribe_native_stt(root.clone(), stt_id.into(), wav.clone(), keep).await {
                    Ok(res) => {
                        let ms = t0.elapsed().as_millis();
                        println!(
                            "STT {:<26} [{:<8}] | {:>6}ms | {:?}",
                            stt_id, label, ms, res.text
                        );
                        if res.text.trim().is_empty() {
                            failures.push(format!("{stt_id} [{label}]: empty transcript"));
                        }
                    }
                    Err(e) => {
                        println!("STT {:<26} [{:<8}] | ERR | {}", stt_id, label, e);
                        failures.push(format!("{stt_id} [{label}]: {e}"));
                    }
                }
            }
        }

        assert!(
            failures.is_empty(),
            "Local multilingual STT live smoke failures:\n{}",
            failures.join("\n")
        );
    }

    #[test]
    fn progressive_phoneme_chunking_keeps_first_chunk_compact_and_frames_pcm_stream() {
        let mut vocab = HashMap::new();
        for (idx, ch) in ['a', 'b', ' ', '.', ','].into_iter().enumerate() {
            vocab.insert(ch.to_string(), (idx + 1) as i64);
        }
        let phonemes = "aaaa aaaa. bbbb bbbb bbbb bbbb. aaaa aaaa aaaa.";
        let chunks = phonemes_to_chunks_progressive(phonemes, &vocab, 12, 24);
        assert!(chunks.len() >= 2);
        assert!(chunks[0].len() <= 12);
        assert!(chunks[1].len() <= 24);

        let hdr = encode_pcm_stream_header(24_000);
        assert_eq!(&hdr[0..4], &VOICE_TTS_STREAM_MAGIC);
        assert_eq!(hdr[4], VOICE_TTS_STREAM_VERSION);
        assert_eq!(hdr[5], 1);
        assert_eq!(u16::from_le_bytes([hdr[6], hdr[7]]), 16);
        assert_eq!(u32::from_le_bytes([hdr[8], hdr[9], hdr[10], hdr[11]]), 24_000);

        let frame = encode_pcm_stream_frame(&[0.0, 1.0, -1.0], 83, true);
        assert_eq!(u32::from_le_bytes([frame[0], frame[1], frame[2], frame[3]]), 6);
        assert_eq!(u16::from_le_bytes([frame[4], frame[5]]), 83);
        assert_eq!(u16::from_le_bytes([frame[6], frame[7]]), VOICE_TTS_STREAM_FLAG_FINAL);
        assert_eq!(frame.len(), 14);
    }
}
