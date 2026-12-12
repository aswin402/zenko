//! Pure-Rust In-Process Local Voice Engine (Candle 0.11 Kokoro-82M TTS + Candle 0.11 Whisper STT).
//!
//! Zero Python, zero external daemon, zero FFmpeg, zero OpenSSL, zero `espeak-ng`,
//! zero build-time network downloads.
//! Models are lazy-loaded into memory on first use from `<data_dir>/models/voice/<model_id>/`
//! and automatically evicted after idle timeout (`VOICE_NATIVE_IDLE_UNLOAD_SECS`) or via
//! `unload_native_voice_models()`.

use candle_core::{DType, Device, IndexOp, Tensor};
use candle_nn::{VarBuilder, ops::softmax};
use candle_transformers::models::whisper::{self as whisper_mod, Config as WhisperConfig, audio};
use candle_transformers::quantized_var_builder;
use misaki_rs::{G2P, Language};
use omp_voice_kokoro::{KModel, ModelConfig as KokoroConfig};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokenizers::Tokenizer;
use zenko_core::{
    Result, VOICE_NATIVE_IDLE_UNLOAD_SECS, VOICE_WHISPER_MAX_DECODE_TOKENS, VOICE_WHISPER_N_FFT,
    VOICE_WHISPER_SAMPLE_RATE, ZenkoError, find_voice_local_model,
};

use crate::voice::{SttResult, TtsAudio};

const DEFAULT_KOKORO_VOICE: &str = "af_heart";
const KOKORO_MAX_CHUNK_TOKENS: usize = 260;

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
    suppress_tokens: Tensor,
    sot_token: u32,
    transcribe_token: u32,
    eot_token: u32,
    no_timestamps_token: u32,
    no_speech_token: u32,
    last_used: Instant,
}

#[derive(Default)]
struct NativeVoiceCache {
    tts: Option<CachedTtsEngine>,
    stt: Option<CachedSttEngine>,
}

fn cache_cell() -> &'static Mutex<NativeVoiceCache> {
    static CELL: OnceLock<Mutex<NativeVoiceCache>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(NativeVoiceCache::default()))
}

fn evict_stale_locked(cache: &mut NativeVoiceCache, tts_idle_secs: u64, stt_idle_secs: u64) {
    let now = Instant::now();
    if let Some(tts) = &cache.tts
        && (tts_idle_secs == 0 || now.duration_since(tts.last_used) >= Duration::from_secs(tts_idle_secs))
    {
        cache.tts = None;
    }
    if let Some(stt) = &cache.stt
        && (stt_idle_secs == 0 || now.duration_since(stt.last_used) >= Duration::from_secs(stt_idle_secs))
    {
        cache.stt = None;
    }
}

fn schedule_idle_reap(is_tts: bool, delay_secs: u64, used_at: Instant) {
    if delay_secs == 0 {
        return;
    }
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            tokio::time::sleep(Duration::from_secs(delay_secs)).await;
            if let Ok(mut guard) = cache_cell().lock() {
                if is_tts {
                    if guard.tts.as_ref().is_some_and(|t| t.last_used <= used_at) {
                        guard.tts = None;
                    }
                } else if guard.stt.as_ref().is_some_and(|s| s.last_used <= used_at) {
                    guard.stt = None;
                }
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

/// Returns live in-process status of Zenko's native Rust Candle TTS & STT engines.
pub fn native_voice_status(
    models_root: &Path,
    active_tts_model: &str,
    active_stt_model: &str,
) -> NativeVoiceStatus {
    let (tts_loaded, stt_loaded, tts_model, stt_model) = match cache_cell().lock() {
        Ok(mut guard) => {
            evict_stale_locked(
                &mut guard,
                VOICE_NATIVE_IDLE_UNLOAD_SECS,
                VOICE_NATIVE_IDLE_UNLOAD_SECS,
            );
            (
                guard.tts.is_some(),
                guard.stt.is_some(),
                guard.tts.as_ref().map(|t| t.model_id.clone()),
                guard.stt.as_ref().map(|s| s.model_id.clone()),
            )
        }
        Err(_) => (false, false, None, None),
    };
    let tts_id = match active_tts_model.trim().is_empty() {
        true => "kokoro-82m-candle",
        false => active_tts_model.trim(),
    };
    let stt_id = match active_stt_model.trim().is_empty() {
        true => "whisper-tiny-en-q8",
        false => active_stt_model.trim(),
    };
    NativeVoiceStatus {
        tts_loaded,
        stt_loaded,
        tts_model,
        stt_model,
        tts_installed: is_local_voice_model_installed(models_root, tts_id),
        stt_installed: is_local_voice_model_installed(models_root, stt_id),
        idle_unload_secs: VOICE_NATIVE_IDLE_UNLOAD_SECS,
        rss_mb: current_rss_mb(),
    }
}

/// Immediately drops any loaded in-process Candle TTS/STT weights from memory.
pub fn unload_native_voice_models() -> Vec<String> {
    let mut unloaded = Vec::new();
    if let Ok(mut guard) = cache_cell().lock() {
        if let Some(tts) = guard.tts.take() {
            unloaded.push(format!("tts:{}", tts.model_id));
        }
        if let Some(stt) = guard.stt.take() {
            unloaded.push(format!("stt:{}", stt.model_id));
        }
    }
    unloaded
}

fn resolve_kokoro_voice(raw: &str) -> String {
    let trimmed = raw.trim();
    const PREFIXES: &[&str] = &["af_", "am_", "bf_", "bm_"];
    match PREFIXES.iter().any(|p| trimmed.starts_with(p)) {
        true => trimmed.to_string(),
        false => DEFAULT_KOKORO_VOICE.to_string(),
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
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let q = (clamped * 32767.0).round() as i16;
        wav.extend_from_slice(&q.to_le_bytes());
    }
    wav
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
    for i in 0..dst_len {
        let src_pos = (i as f64) / ratio;
        let idx0 = (src_pos.floor() as usize).min(max_idx);
        let idx1 = (idx0 + 1).min(max_idx);
        let frac = (src_pos - (idx0 as f64)) as f32;
        resampled.push(raw_mono[idx0] * (1.0 - frac) + raw_mono[idx1] * frac);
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
            .join(format!("{DEFAULT_KOKORO_VOICE}.pt")),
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

fn phonemes_to_chunks(phonemes: &str, vocab: &HashMap<String, i64>) -> Vec<Vec<i64>> {
    let mut ids_with_break: Vec<(i64, u8)> = Vec::new();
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
    let mut chunks = Vec::new();
    let mut start = 0usize;
    while start < ids_with_break.len() {
        let limit = (start + KOKORO_MAX_CHUNK_TOKENS).min(ids_with_break.len());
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
        suppress_tokens,
        sot_token,
        transcribe_token,
        eot_token,
        no_timestamps_token,
        no_speech_token,
        last_used: Instant::now(),
    })
}

fn run_whisper_segment(stt: &mut CachedSttEngine, mel_seg: &Tensor) -> Result<String> {
    stt.backend.reset_kv_cache();
    let audio_features = stt
        .backend
        .encoder_forward(mel_seg, true)
        .map_err(|e| ZenkoError::Provider(format!("Whisper encoder failed: {e}")))?;

    let max_positions = stt.backend.config().max_target_positions;
    let sample_len = (max_positions / 2).min(VOICE_WHISPER_MAX_DECODE_TOKENS);
    let mut tokens: Vec<u32> = vec![stt.sot_token, stt.transcribe_token, stt.no_timestamps_token];
    let prompt_len = tokens.len();

    let mut no_speech_prob = 0.0_f64;
    let mut repeat_run = 0usize;
    let mut prev_tok: Option<u32> = None;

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
                    &ys.i(..1)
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

        let logits_v: Vec<f32> = logits
            .to_vec1()
            .map_err(|e| ZenkoError::Provider(format!("Whisper logits to_vec failed: {e}")))?;
        let next_token = logits_v
            .iter()
            .enumerate()
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(idx, _)| idx as u32)
            .unwrap_or(stt.eot_token);

        if next_token == stt.eot_token || tokens.len() >= max_positions {
            break;
        }
        if prev_tok == Some(next_token) {
            repeat_run += 1;
            if repeat_run >= 6 {
                break;
            }
        } else {
            prev_tok = Some(next_token);
            repeat_run = 0;
        }
        tokens.push(next_token);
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

/// Synthesizes English speech purely in-process using Candle Kokoro-82M (`audio/wav`).
pub async fn synthesize_native_tts(
    models_root: PathBuf,
    model_id: String,
    text: String,
    voice: String,
    rate: f32,
    idle_unload_secs: u64,
) -> Result<TtsAudio> {
    let model_id_clean = match model_id.trim().is_empty() {
        true => "kokoro-82m-candle".to_string(),
        false => model_id.trim().to_string(),
    };
    let kokoro_voice = resolve_kokoro_voice(&voice);
    let speed = rate.clamp(0.5, 2.0);

    let (result, used_at) = tokio::task::spawn_blocking(move || -> Result<(TtsAudio, Instant)> {
        let mut guard = cache_cell()
            .lock()
            .map_err(|_| ZenkoError::Provider("native voice cache lock poisoned".into()))?;
        evict_stale_locked(&mut guard, idle_unload_secs, VOICE_NATIVE_IDLE_UNLOAD_SECS);

        let needs_load = match &guard.tts {
            Some(existing) => existing.model_id != model_id_clean,
            None => true,
        };
        if needs_load {
            guard.tts = None;
            guard.tts = Some(load_kokoro_engine(&models_root, &model_id_clean)?);
        }

        let engine = guard
            .tts
            .as_mut()
            .ok_or_else(|| ZenkoError::Provider("native TTS engine failed to initialize".into()))?;
        let now = Instant::now();
        engine.last_used = now;

        let voice_pack = load_kokoro_voice_tensor(engine, &kokoro_voice)?;
        let g2p = match kokoro_voice.starts_with("bf_") || kokoro_voice.starts_with("bm_") {
            true => engine.g2p_gb.get_or_insert_with(|| G2P::new(Language::EnglishGB)),
            false => engine.g2p_us.get_or_insert_with(|| G2P::new(Language::EnglishUS)),
        };
        let (phonemes, _) = g2p
            .g2p(&text)
            .map_err(|e| ZenkoError::Provider(format!("English G2P failed: {e}")))?;
        let chunks = phonemes_to_chunks(&phonemes, &engine.config.vocab);
        if chunks.is_empty() {
            return Err(ZenkoError::Provider(
                "nothing speakable produced by English G2P".into(),
            ));
        }

        let sample_rate = engine.config.sample_rate.max(16_000);
        let pause_samples = (sample_rate as usize) / 12;
        let mut pcm_out: Vec<f32> = Vec::new();
        let pack_rows = voice_pack.dim(0).unwrap_or(1);

        for (idx, chunk) in chunks.iter().enumerate() {
            let row_idx = chunk.len().min(pack_rows.saturating_sub(1));
            let ref_s = voice_pack
                .i(row_idx)
                .and_then(|t| t.reshape((1, 256)))
                .map_err(|e| ZenkoError::Provider(format!("voice style slice failed: {e}")))?;
            let audio_t = engine
                .model
                .forward(chunk, &ref_s, speed, &Device::Cpu)
                .map_err(|e| {
                    ZenkoError::Provider(format!("Kokoro-82M Candle forward failed: {e}"))
                })?;
            let samples: Vec<f32> = audio_t
                .flatten_all()
                .and_then(|t| t.to_vec1())
                .map_err(|e| ZenkoError::Provider(format!("Kokoro audio extract failed: {e}")))?;
            if idx > 0 && !pcm_out.is_empty() {
                pcm_out.extend(std::iter::repeat_n(0.0_f32, pause_samples));
            }
            pcm_out.extend_from_slice(&samples);
        }

        if idle_unload_secs == 0 {
            guard.tts = None;
        }

        let wav_bytes = encode_pcm16_mono_wav(&pcm_out, sample_rate);
        Ok((
            TtsAudio {
                bytes: wav_bytes,
                mime_type: "audio/wav".into(),
                provider: "native_rust".into(),
                voice: kokoro_voice,
            },
            now,
        ))
    })
    .await
    .map_err(|e| ZenkoError::Provider(format!("native TTS worker panicked: {e}")))??;

    schedule_idle_reap(true, idle_unload_secs, used_at);
    Ok(result)
}

/// Transcribes English WAV speech purely in-process using Candle Whisper (`tiny.en` / `base.en`).
pub async fn transcribe_native_stt(
    models_root: PathBuf,
    model_id: String,
    audio_bytes: Vec<u8>,
    idle_unload_secs: u64,
) -> Result<SttResult> {
    let model_id_clean = match model_id.trim().is_empty() {
        true => "whisper-tiny-en-q4".to_string(),
        false => model_id.trim().to_string(),
    };

    let (result, used_at) = tokio::task::spawn_blocking(move || -> Result<(SttResult, Instant)> {
        let pcm_16k = decode_wav_pcm_16k_mono(&audio_bytes)?;

        let mut guard = cache_cell()
            .lock()
            .map_err(|_| ZenkoError::Provider("native voice cache lock poisoned".into()))?;
        evict_stale_locked(&mut guard, VOICE_NATIVE_IDLE_UNLOAD_SECS, idle_unload_secs);

        let needs_load = match &guard.stt {
            Some(existing) => existing.model_id != model_id_clean,
            None => true,
        };
        if needs_load {
            guard.stt = None;
            guard.stt = Some(load_whisper_engine(&models_root, &model_id_clean)?);
        }

        let stt = guard
            .stt
            .as_mut()
            .ok_or_else(|| ZenkoError::Provider("native STT engine failed to initialize".into()))?;
        let now = Instant::now();
        stt.last_used = now;

        let num_mel_bins = stt.backend.config().num_mel_bins;
        let mel_vec = audio::pcm_to_mel(stt.backend.config(), &pcm_16k, &stt.mel_filters);
        let mel_frames = mel_vec.len() / num_mel_bins;
        if mel_frames == 0 {
            if idle_unload_secs == 0 {
                guard.stt = None;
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
            let chunk_text = run_whisper_segment(stt, &mel_seg)?;
            if !chunk_text.is_empty() {
                parts.push(chunk_text);
            }
            seek += seg_len;
        }

        if idle_unload_secs == 0 {
            guard.stt = None;
        }

        Ok((
            SttResult {
                text: parts.join(" ").trim().to_string(),
                provider: "native_rust".into(),
                language: "en".into(),
            },
            now,
        ))
    })
    .await
    .map_err(|e| ZenkoError::Provider(format!("native STT worker panicked: {e}")))??;

    schedule_idle_reap(false, idle_unload_secs, used_at);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
