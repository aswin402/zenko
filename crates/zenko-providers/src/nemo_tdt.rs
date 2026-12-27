//! Pure-Rust NeMo Log-Mel Frontend + In-Process ONNX TDT Greedy Decoders
//! for Zenko's local Tamil, Tanglish, and English Conformer/Parakeet ASR models:
//! - **`parakeet-tamil-kili-int8`** (`shrirajh/parakeet-tamil-kili`): 0.6B Parakeet-TDT-v3
//!   fine-tuned for conversational Tamil + Tanglish code-switching (keeps English in Latin script).
//! - **`koyal-ta-120m-int8`** (`adalat-ai/koyal-ta-120m-1.0-onnx`): 120M FastConformer-TDT
//!   for compact punctuated Tamil with numerals.
//!
//! Zero Python, zero external crates for FFT/mel DSP, automatic idle RAM eviction.

use crate::native_voice::trim_pcm_silence;
use crate::onnx_runtime::{
    build_cpu_session, build_cpu_session_with_threads, extract_f32_vec, load_npz_f32_arrays,
};
use crate::voice::SttResult;
use ort::{
    session::{Session, SessionInputValue},
    value::{DynValue, Tensor, TensorElementType, ValueType},
};
use serde::Deserialize;
use std::f64::consts::PI;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use zenko_core::{
    Result, VOICE_NEMO_HOP_LENGTH, VOICE_NEMO_LOG_GUARD, VOICE_NEMO_N_FFT, VOICE_NEMO_PREEMPH,
    VOICE_NEMO_SAMPLE_RATE, VOICE_NEMO_STD_EPS, VOICE_NEMO_WIN_LENGTH, VoiceLocalEngine,
    ZenkoError,
};

// ── Shared Pure-Rust Radix-2 FFT + Slaney Mel Filterbank + NeMo Frontend ─────

/// In-place iterative Cooley-Tukey radix-2 FFT (`n` must be a power of two).
fn fft_radix2_inplace(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n);

    // Bit-reversal permutation.
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    // Butterfly stages.
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let ang = -2.0 * PI / (len as f64);
        let wlen_re = ang.cos();
        let wlen_im = ang.sin();
        let mut start = 0usize;
        while start < n {
            let (mut w_re, mut w_im) = (1.0_f64, 0.0_f64);
            for k in 0..half {
                let u_idx = start + k;
                let v_idx = u_idx + half;
                let vr = re[v_idx] * w_re - im[v_idx] * w_im;
                let vi = re[v_idx] * w_im + im[v_idx] * w_re;
                re[v_idx] = re[u_idx] - vr;
                im[v_idx] = im[u_idx] - vi;
                re[u_idx] += vr;
                im[u_idx] += vi;
                let next_re = w_re * wlen_re - w_im * wlen_im;
                w_im = w_re * wlen_im + w_im * wlen_re;
                w_re = next_re;
            }
            start += len;
        }
        len <<= 1;
    }
}

fn hz_to_mel_slaney(f: f64) -> f64 {
    let f_min = 0.0_f64;
    let f_sp = 200.0 / 3.0;
    let min_log_hz = 1000.0_f64;
    let min_log_mel = (min_log_hz - f_min) / f_sp;
    let logstep = (6.4_f64).ln() / 27.0;
    match f >= min_log_hz {
        true => min_log_mel + (f.max(1e-10) / min_log_hz).ln() / logstep,
        false => (f - f_min) / f_sp,
    }
}

fn mel_to_hz_slaney(m: f64) -> f64 {
    let f_sp = 200.0 / 3.0;
    let min_log_hz = 1000.0_f64;
    let min_log_mel = 15.0_f64;
    let logstep = (6.4_f64).ln() / 27.0;
    match m >= min_log_mel {
        true => min_log_hz * (logstep * (m - min_log_mel)).exp(),
        false => m * f_sp,
    }
}

/// Computes Slaney-normalized triangular mel filterbank `[n_mels, n_fft/2 + 1]` matching `librosa`/`NeMo`.
fn build_slaney_mel_filterbank(sample_rate: usize, n_fft: usize, n_mels: usize) -> Vec<f32> {
    let n_bins = n_fft / 2 + 1;
    let f_max = (sample_rate as f64) * 0.5;
    let mel_lo = hz_to_mel_slaney(0.0);
    let mel_hi = hz_to_mel_slaney(f_max);
    let mut mel_hz = Vec::with_capacity(n_mels + 2);
    for i in 0..(n_mels + 2) {
        let m = mel_lo + (mel_hi - mel_lo) * (i as f64) / ((n_mels + 1) as f64);
        mel_hz.push(mel_to_hz_slaney(m));
    }

    let mut fb = vec![0.0_f32; n_mels * n_bins];
    let bin_hz = (sample_rate as f64) / (n_fft as f64);
    for m in 0..n_mels {
        let left = mel_hz[m];
        let center = mel_hz[m + 1];
        let right = mel_hz[m + 2];
        let enorm = 2.0 / (right - left).max(1e-12);
        let d_left = (center - left).max(1e-12);
        let d_right = (right - center).max(1e-12);
        for b in 0..n_bins {
            let f = (b as f64) * bin_hz;
            let lower = (f - left) / d_left;
            let upper = (right - f) / d_right;
            let w = lower.min(upper).max(0.0) * enorm;
            fb[m * n_bins + b] = w as f32;
        }
    }
    fb
}

struct NemoMelFrontend {
    n_fft: usize,
    hop: usize,
    n_mels: usize,
    preemph: f32,
    log_guard: f32,
    std_eps: f32,
    window: Vec<f32>, // centered in `n_fft`
    fb: Vec<f32>,     // `[n_mels, n_fft / 2 + 1]`
}

impl NemoMelFrontend {
    fn new(
        sample_rate: usize,
        n_fft: usize,
        win_length: usize,
        hop: usize,
        n_mels: usize,
        preemph: f32,
        log_guard: f32,
        std_eps: f32,
        fb_override: Option<Vec<f32>>,
        window_override: Option<Vec<f32>>,
    ) -> Self {
        let fb = fb_override.unwrap_or_else(|| build_slaney_mel_filterbank(sample_rate, n_fft, n_mels));
        let raw_win = window_override.unwrap_or_else(|| {
            let denom = (win_length.saturating_sub(1)).max(1) as f64;
            (0..win_length)
                .map(|i| (0.5 * (1.0 - (2.0 * PI * (i as f64) / denom).cos())) as f32)
                .collect()
        });
        let mut window = vec![0.0_f32; n_fft];
        let off = n_fft.saturating_sub(raw_win.len()) / 2;
        let copy_len = raw_win.len().min(n_fft.saturating_sub(off));
        window[off..off + copy_len].copy_from_slice(&raw_win[..copy_len]);
        Self {
            n_fft,
            hop,
            n_mels,
            preemph,
            log_guard,
            std_eps,
            window,
            fb,
        }
    }

    /// Computes NeMo `FilterbankFeatures`: `[1, n_mels, total_frames]` and valid length `valid_frames`.
    fn compute(&self, pcm_16k: &[f32]) -> (Vec<f32>, usize, usize) {
        let n = pcm_16k.len();
        if n == 0 {
            return (vec![0.0_f32; self.n_mels], 1, 1);
        }
        let pad = self.n_fft / 2;
        let mut padded = vec![0.0_f32; pad + n + pad];
        padded[pad] = pcm_16k[0];
        for i in 1..n {
            padded[pad + i] = pcm_16k[i] - self.preemph * pcm_16k[i - 1];
        }

        let total_frames = if padded.len() >= self.n_fft {
            (padded.len() - self.n_fft) / self.hop + 1
        } else {
            1
        };
        let valid_frames = (n / self.hop).max(1).min(total_frames);
        let n_bins = self.n_fft / 2 + 1;

        let mut mel = vec![0.0_f32; self.n_mels * total_frames];
        let mut re = vec![0.0_f64; self.n_fft];
        let mut im = vec![0.0_f64; self.n_fft];
        let mut power = vec![0.0_f32; n_bins];

        for t in 0..total_frames {
            let start = t * self.hop;
            for k in 0..self.n_fft {
                let s = padded.get(start + k).copied().unwrap_or(0.0);
                re[k] = (s * self.window[k]) as f64;
                im[k] = 0.0;
            }
            fft_radix2_inplace(&mut re, &mut im);
            for b in 0..n_bins {
                power[b] = (re[b] * re[b] + im[b] * im[b]) as f32;
            }
            for m in 0..self.n_mels {
                let row = &self.fb[m * n_bins..(m + 1) * n_bins];
                let mut acc = 0.0_f32;
                for b in 0..n_bins {
                    acc += row[b] * power[b];
                }
                mel[m * total_frames + t] = (acc + self.log_guard).ln();
            }
        }

        // Per-feature mean/std normalization over valid frames `[0..valid_frames)`, zeroing tail.
        let denom_var = valid_frames.saturating_sub(1).max(1) as f64;
        for m in 0..self.n_mels {
            let row = &mut mel[m * total_frames..(m + 1) * total_frames];
            let mean = row[..valid_frames].iter().map(|&v| v as f64).sum::<f64>()
                / (valid_frames as f64);
            let var = row[..valid_frames]
                .iter()
                .map(|&v| {
                    let d = (v as f64) - mean;
                    d * d
                })
                .sum::<f64>()
                / denom_var;
            let inv_std = 1.0 / (var.sqrt() + (self.std_eps as f64));
            for slot in &mut row[..valid_frames] {
                *slot = (((*slot as f64) - mean) * inv_std) as f32;
            }
            for slot in &mut row[valid_frames..] {
                *slot = 0.0;
            }
        }

        (mel, total_frames, valid_frames)
    }
}

// ── Metadata Deserializers ───────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
struct ParakeetFeatureMeta {
    #[serde(default = "default_sr")]
    sample_rate: usize,
    #[serde(default = "default_n_fft")]
    n_fft: usize,
    #[serde(default = "default_win_len")]
    win_length: usize,
    #[serde(default = "default_hop")]
    hop_length: usize,
    #[serde(default = "default_mels_128")]
    n_mels: usize,
    #[serde(default = "default_preemph")]
    preemph: f32,
    #[serde(default = "default_log_guard")]
    log_guard: f32,
    #[serde(default = "default_std_eps")]
    std_eps: f32,
}

fn default_sr() -> usize { VOICE_NEMO_SAMPLE_RATE }
fn default_n_fft() -> usize { VOICE_NEMO_N_FFT }
fn default_win_len() -> usize { VOICE_NEMO_WIN_LENGTH }
fn default_hop() -> usize { VOICE_NEMO_HOP_LENGTH }
fn default_mels_128() -> usize { 128 }
fn default_preemph() -> f32 { VOICE_NEMO_PREEMPH }
fn default_log_guard() -> f32 { VOICE_NEMO_LOG_GUARD }
fn default_std_eps() -> f32 { VOICE_NEMO_STD_EPS }

#[derive(Debug, Deserialize)]
struct ParakeetMeta {
    pieces: Vec<String>,
    blank: usize,
    durations: Vec<usize>,
    #[serde(default = "default_max_sym")]
    max_symbols: usize,
    features: Option<ParakeetFeatureMeta>,
}

fn default_max_sym() -> usize { 10 }

#[derive(Debug, Deserialize)]
struct KoyalConfig {
    #[serde(default = "default_mels_80")]
    features_size: usize,
    #[serde(default = "default_max_sym")]
    max_tokens_per_step: usize,
    #[serde(default = "default_tdt_durations")]
    tdt_durations: Vec<usize>,
    #[serde(default = "default_pred_state")]
    pred_state: Vec<usize>,
}

fn default_mels_80() -> usize { 80 }
fn default_tdt_durations() -> Vec<usize> { vec![0, 1, 2, 3, 4] }
fn default_pred_state() -> Vec<usize> { vec![1, 640] }

// ── Cached NeMo / Parakeet TDT ONNX Engine ───────────────────────────────────

enum NemoSttBackend {
    /// Separate encoder + pred + joint ONNX (e.g. `parakeet-tamil-kili-int8`).
    ParakeetSplit {
        encoder: Session,
        pred: Session,
        joint: Session,
        frontend: NemoMelFrontend,
        pieces: Vec<String>,
        blank: usize,
        durations: Vec<usize>,
        max_symbols: usize,
        pred_layers: i64,
        pred_hidden: i64,
    },
    /// Standard NeMo combined `encoder-model.int8.onnx` + `decoder_joint-model.int8.onnx` (e.g. `koyal-ta-120m-int8`).
    NemoCombined {
        encoder: Session,
        decoder_joint: Session,
        frontend: NemoMelFrontend,
        pieces: Vec<String>,
        blank: usize,
        durations: Vec<usize>,
        max_symbols: usize,
        pred_layers: i64,
        pred_hidden: i64,
    },
}

struct CachedNemoStt {
    model_id: String,
    backend: NemoSttBackend,
    last_used: Instant,
}

fn nemo_stt_cell() -> &'static Mutex<Option<CachedNemoStt>> {
    static CELL: OnceLock<Mutex<Option<CachedNemoStt>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

fn nemo_snap_cell() -> &'static Mutex<Option<String>> {
    static CELL: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

pub(crate) fn nemo_stt_loaded_model() -> Option<String> {
    nemo_snap_cell().lock().ok().and_then(|g| g.clone())
}

fn set_nemo_snap(model_id: Option<String>) {
    if let Ok(mut g) = nemo_snap_cell().lock() {
        *g = model_id;
    }
}

pub(crate) fn unload_nemo_stt_models() -> Vec<String> {
    if let Ok(mut g) = nemo_stt_cell().try_lock()
        && let Some(e) = g.take()
    {
        set_nemo_snap(None);
        return vec![format!("nemo-stt:{}", e.model_id)];
    }
    Vec::new()
}

fn schedule_nemo_idle_reap(delay_secs: u64, used_at: Instant) {
    if delay_secs == 0 {
        return;
    }
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        handle.spawn(async move {
            tokio::time::sleep(Duration::from_secs(delay_secs)).await;
            if let Ok(mut g) = nemo_stt_cell().try_lock()
                && g.as_ref().is_some_and(|s| s.last_used <= used_at)
            {
                *g = None;
                set_nemo_snap(None);
            }
        });
    }
}

fn parse_vocab_txt(path: &Path) -> Result<(Vec<String>, usize)> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| ZenkoError::Provider(format!("failed reading `{}`: {e}", path.display())))?;
    let mut entries: Vec<(usize, String)> = Vec::new();
    let mut blank_id: Option<usize> = None;
    for line in raw.lines() {
        let trimmed = line.trim_end_matches('\r');
        if trimmed.is_empty() {
            continue;
        }
        let Some((tok, id_str)) = trimmed.rsplit_once(' ') else {
            continue;
        };
        let Ok(id) = id_str.trim().parse::<usize>() else {
            continue;
        };
        if tok == "<blk>" || tok == "<blank>" {
            blank_id = Some(id);
        }
        entries.push((id, tok.to_string()));
    }
    if entries.is_empty() {
        return Err(ZenkoError::Provider(format!(
            "vocab file `{}` contained no valid token entries",
            path.display()
        )));
    }
    let max_id = entries.iter().map(|(id, _)| *id).max().unwrap_or(0);
    let mut pieces = vec![String::new(); max_id + 1];
    for (id, tok) in entries {
        pieces[id] = tok;
    }
    let blank = blank_id.unwrap_or(max_id);
    Ok((pieces, blank))
}

fn load_nemo_stt_engine(
    models_root: &Path,
    model_id: &str,
    engine: VoiceLocalEngine,
) -> Result<CachedNemoStt> {
    let dir = models_root.join(model_id);
    let backend = match engine {
        VoiceLocalEngine::OnnxParakeetTdt => {
            let enc_path = dir.join("encoder_int8.onnx");
            let pred_path = dir.join("pred.onnx");
            let joint_path = dir.join("joint.onnx");
            let meta_path = dir.join("meta.json");
            if !enc_path.is_file() || !pred_path.is_file() || !joint_path.is_file() || !meta_path.is_file() {
                return Err(ZenkoError::Provider(format!(
                    "Parakeet Tamil-Kili `{model_id}` is not downloaded yet. Open Settings -> Speech-to-Text and click Download."
                )));
            }
            let meta_raw = std::fs::read_to_string(&meta_path)
                .map_err(|e| ZenkoError::Provider(format!("failed reading meta.json: {e}")))?;
            let meta: ParakeetMeta = serde_json::from_str(&meta_raw)
                .map_err(|e| ZenkoError::Provider(format!("invalid meta.json: {e}")))?;
            let npz_path = dir.join("frontend.npz");
            let (fb_ov, win_ov) = match npz_path.is_file() {
                true => match load_npz_f32_arrays(&npz_path) {
                    Ok(map) => (
                        map.get("fb").map(|(_, v)| v.clone()),
                        map.get("window").map(|(_, v)| v.clone()),
                    ),
                    Err(_) => (None, None),
                },
                false => (None, None),
            };
            let fc = meta.features;
            let frontend = NemoMelFrontend::new(
                fc.as_ref().map_or(VOICE_NEMO_SAMPLE_RATE, |f| f.sample_rate),
                fc.as_ref().map_or(VOICE_NEMO_N_FFT, |f| f.n_fft),
                fc.as_ref().map_or(VOICE_NEMO_WIN_LENGTH, |f| f.win_length),
                fc.as_ref().map_or(VOICE_NEMO_HOP_LENGTH, |f| f.hop_length),
                fc.as_ref().map_or(128, |f| f.n_mels),
                fc.as_ref().map_or(VOICE_NEMO_PREEMPH, |f| f.preemph),
                fc.as_ref().map_or(VOICE_NEMO_LOG_GUARD, |f| f.log_guard),
                fc.as_ref().map_or(VOICE_NEMO_STD_EPS, |f| f.std_eps),
                fb_ov,
                win_ov,
            );
            let encoder = build_cpu_session(&enc_path)?;
            let pred = build_cpu_session_with_threads(&pred_path, 1)?;
            let joint = build_cpu_session_with_threads(&joint_path, 1)?;
            // Inspect `h` input shape `[L, 1, H]` dynamically from `pred.onnx`.
            let (pred_layers, pred_hidden) = pred
                .inputs()
                .iter()
                .find(|i| i.name() == "h")
                .and_then(|i| match i.dtype() {
                    ValueType::Tensor { shape, .. } if shape.len() >= 3 => {
                        let l = shape[0];
                        let h = shape[2];
                        Some((if l > 0 { l } else { 2 }, if h > 0 { h } else { 640 }))
                    }
                    _ => None,
                })
                .unwrap_or((2, 640));

            NemoSttBackend::ParakeetSplit {
                encoder,
                pred,
                joint,
                frontend,
                pieces: meta.pieces,
                blank: meta.blank,
                durations: if meta.durations.is_empty() {
                    vec![0, 1, 2, 3, 4]
                } else {
                    meta.durations
                },
                max_symbols: meta.max_symbols.max(1),
                pred_layers,
                pred_hidden,
            }
        }
        VoiceLocalEngine::OnnxNemoTdt => {
            let enc_path = dir.join("encoder-model.int8.onnx");
            let dec_path = dir.join("decoder_joint-model.int8.onnx");
            let vocab_path = dir.join("vocab.txt");
            let cfg_path = dir.join("config.json");
            if !enc_path.is_file() || !dec_path.is_file() || !vocab_path.is_file() {
                return Err(ZenkoError::Provider(format!(
                    "Koyal Tamil `{model_id}` is not downloaded yet. Open Settings -> Speech-to-Text and click Download."
                )));
            }
            let cfg: KoyalConfig = std::fs::read_to_string(&cfg_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or(KoyalConfig {
                    features_size: 80,
                    max_tokens_per_step: 10,
                    tdt_durations: vec![0, 1, 2, 3, 4],
                    pred_state: vec![1, 640],
                });
            let (pieces, blank) = parse_vocab_txt(&vocab_path)?;
            let frontend = NemoMelFrontend::new(
                VOICE_NEMO_SAMPLE_RATE,
                VOICE_NEMO_N_FFT,
                VOICE_NEMO_WIN_LENGTH,
                VOICE_NEMO_HOP_LENGTH,
                cfg.features_size,
                VOICE_NEMO_PREEMPH,
                VOICE_NEMO_LOG_GUARD,
                VOICE_NEMO_STD_EPS,
                None,
                None,
            );
            let encoder = build_cpu_session(&enc_path)?;
            let decoder_joint = build_cpu_session_with_threads(&dec_path, 1)?;
            let pred_layers = cfg.pred_state.first().copied().unwrap_or(1) as i64;
            let pred_hidden = cfg.pred_state.get(1).copied().unwrap_or(640) as i64;

            NemoSttBackend::NemoCombined {
                encoder,
                decoder_joint,
                frontend,
                pieces,
                blank,
                durations: if cfg.tdt_durations.is_empty() {
                    vec![0, 1, 2, 3, 4]
                } else {
                    cfg.tdt_durations
                },
                max_symbols: cfg.max_tokens_per_step.max(1),
                pred_layers,
                pred_hidden,
            }
        }
        other => {
            return Err(ZenkoError::Provider(format!(
                "engine `{other:?}` is not a NeMo/Parakeet ONNX STT engine"
            )));
        }
    };
    Ok(CachedNemoStt {
        model_id: model_id.to_string(),
        backend,
        last_used: Instant::now(),
    })
}

fn argmax_slice(slice: &[f32]) -> usize {
    slice
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(idx, _)| idx)
        .unwrap_or(0)
}

fn detokenize_sentencepiece(pieces: &[String], ids: &[usize]) -> String {
    let mut out = String::with_capacity(ids.len() * 4);
    for &id in ids {
        if let Some(tok) = pieces.get(id) {
            // Skip special control tokens like `<|pnc|>`, `<unk>`, `<blk>`.
            if tok.starts_with("<|") && tok.ends_with("|>") {
                continue;
            }
            if tok == "<unk>" || tok == "<pad>" || tok == "<blk>" {
                continue;
            }
            out.push_str(tok);
        }
    }
    out.replace('\u{2581}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn run_parakeet_split(
    encoder: &mut Session,
    pred: &mut Session,
    joint: &mut Session,
    frontend: &NemoMelFrontend,
    pieces: &[String],
    blank: usize,
    durations: &[usize],
    max_symbols: usize,
    pred_layers: i64,
    pred_hidden: i64,
    pcm_16k: &[f32],
) -> Result<String> {
    let (mel, total_frames, valid_frames) = frontend.compute(pcm_16k);
    let feats_t = Tensor::from_array((
        vec![1_i64, frontend.n_mels as i64, total_frames as i64],
        mel,
    ))
    .map_err(|e| ZenkoError::Provider(format!("Parakeet feats tensor failed: {e}")))?;
    let flen_t = Tensor::from_array((vec![1_i64], vec![valid_frames as i64]))
        .map_err(|e| ZenkoError::Provider(format!("Parakeet flen tensor failed: {e}")))?;

    let enc_out = encoder
        .run(vec![
            ("feats".to_string(), SessionInputValue::from(feats_t)),
            ("flen".to_string(), SessionInputValue::from(flen_t)),
        ])
        .map_err(|e| ZenkoError::Provider(format!("Parakeet encoder failed: {e}")))?;

    let enc_val = (enc_out.len() > 0)
        .then(|| &enc_out[0])
        .ok_or_else(|| ZenkoError::Provider("Parakeet encoder produced no output".into()))?;
    let (enc_dims, enc_flat) = extract_f32_vec(enc_val)?;
    if enc_dims.len() < 3 {
        return Err(ZenkoError::Provider(format!(
            "unexpected Parakeet encoder shape {enc_dims:?}"
        )));
    }
    let enc_frames_cap = enc_dims[1] as usize;
    let enc_dim = enc_dims[2] as usize;
    let enc_len = if enc_out.len() >= 2 {
        enc_out[1]
            .try_extract_tensor::<i64>()
            .ok()
            .and_then(|(_, d)| d.first().copied())
            .map(|n| (n.max(0) as usize).min(enc_frames_cap))
            .unwrap_or(enc_frames_cap)
    } else {
        enc_frames_cap
    };
    drop(enc_out);

    if enc_len == 0 || enc_dim == 0 {
        return Ok(String::new());
    }

    // Initialize LSTM prediction state by stepping on `blank` with zero `(h, c)`.
    let state_shape = vec![pred_layers, 1_i64, pred_hidden];
    let state_elems = (pred_layers * pred_hidden) as usize;
    let mut h_val: DynValue = Tensor::from_array((state_shape.clone(), vec![0.0_f32; state_elems]))
        .map_err(|e| ZenkoError::Provider(format!("Parakeet h init failed: {e}")))?
        .into_dyn();
    let mut c_val: DynValue = Tensor::from_array((state_shape, vec![0.0_f32; state_elems]))
        .map_err(|e| ZenkoError::Provider(format!("Parakeet c init failed: {e}")))?
        .into_dyn();

    let step_pred = |pred_sess: &mut Session, label: i64, h: &DynValue, c: &DynValue| -> Result<(DynValue, DynValue, DynValue)> {
        let out_names: Vec<String> = pred_sess
            .outputs()
            .iter()
            .map(|o| o.name().to_string())
            .collect();
        let lbl_t = Tensor::from_array((vec![1_i64, 1_i64], vec![label]))
            .map_err(|e| ZenkoError::Provider(format!("Parakeet label tensor failed: {e}")))?;
        let mut out = pred_sess
            .run(vec![
                ("label".to_string(), SessionInputValue::from(lbl_t)),
                ("h".to_string(), SessionInputValue::from(h)),
                ("c".to_string(), SessionInputValue::from(c)),
            ])
            .map_err(|e| ZenkoError::Provider(format!("Parakeet pred step failed: {e}")))?;
        let g = out
            .remove(out_names.first().map(String::as_str).unwrap_or("g"))
            .ok_or_else(|| ZenkoError::Provider("Parakeet pred missing g output".into()))?;
        let h2 = out
            .remove(out_names.get(1).map(String::as_str).unwrap_or("h2"))
            .ok_or_else(|| ZenkoError::Provider("Parakeet pred missing h2 output".into()))?;
        let c2 = out
            .remove(out_names.get(2).map(String::as_str).unwrap_or("c2"))
            .ok_or_else(|| ZenkoError::Provider("Parakeet pred missing c2 output".into()))?;
        Ok((g, h2, c2))
    };

    let (mut g_val, h0, c0) = step_pred(pred, blank as i64, &h_val, &c_val)?;
    h_val = h0;
    c_val = c0;

    let v1 = blank + 1;
    let mut t = 0usize;
    let mut sym = 0usize;
    let mut ids: Vec<usize> = Vec::with_capacity(enc_len);

    while t < enc_len {
        let frame_slice = enc_flat[t * enc_dim..(t + 1) * enc_dim].to_vec();
        let f_t = Tensor::from_array((vec![1_i64, enc_dim as i64], frame_slice))
            .map_err(|e| ZenkoError::Provider(format!("Parakeet f frame tensor failed: {e}")))?;
        let j_out = joint
            .run(vec![
                ("f".to_string(), SessionInputValue::from(f_t)),
                ("g".to_string(), SessionInputValue::from(&g_val)),
            ])
            .map_err(|e| ZenkoError::Provider(format!("Parakeet joint step failed: {e}")))?;
        let j_val = (j_out.len() > 0)
            .then(|| &j_out[0])
            .ok_or_else(|| ZenkoError::Provider("Parakeet joint returned empty".into()))?;
        let (_, logits) = extract_f32_vec(j_val)?;
        drop(j_out);

        if logits.len() <= v1 {
            break;
        }
        let k = argmax_slice(&logits[..v1]);
        let d_idx = argmax_slice(&logits[v1..]);
        let d = durations.get(d_idx).copied().unwrap_or(1);

        if k == blank {
            t += d.max(1);
            sym = 0;
            continue;
        }
        ids.push(k);
        let (next_g, next_h, next_c) = step_pred(pred, k as i64, &h_val, &c_val)?;
        g_val = next_g;
        h_val = next_h;
        c_val = next_c;

        if d == 0 {
            sym += 1;
            if sym >= max_symbols {
                t += 1;
                sym = 0;
            }
        } else {
            t += d;
            sym = 0;
        }
    }

    Ok(detokenize_sentencepiece(pieces, &ids))
}

fn int_tensor_matching_input(
    session: &Session,
    input_name: &str,
    dims: Vec<i64>,
    vals: &[i64],
) -> Result<DynValue> {
    let wants_i32 = session.inputs().iter().any(|inp| {
        inp.name() == input_name
            && matches!(
                inp.dtype(),
                ValueType::Tensor {
                    ty: TensorElementType::Int32,
                    ..
                }
            )
    });
    match wants_i32 {
        true => {
            let v: Vec<i32> = vals.iter().map(|&x| x as i32).collect();
            Ok(Tensor::from_array((dims, v))
                .map_err(|e| ZenkoError::Provider(format!("i32 tensor `{input_name}` failed: {e}")))?
                .into_dyn())
        }
        false => Ok(Tensor::from_array((dims, vals.to_vec()))
            .map_err(|e| ZenkoError::Provider(format!("i64 tensor `{input_name}` failed: {e}")))?
            .into_dyn()),
    }
}

fn run_nemo_combined_tdt(
    encoder: &mut Session,
    decoder_joint: &mut Session,
    frontend: &NemoMelFrontend,
    pieces: &[String],
    blank: usize,
    durations: &[usize],
    max_symbols: usize,
    pred_layers: i64,
    pred_hidden: i64,
    pcm_16k: &[f32],
) -> Result<String> {
    let (mel, total_frames, valid_frames) = frontend.compute(pcm_16k);
    let enc_sig_name = encoder
        .inputs()
        .first()
        .map(|i| i.name().to_string())
        .unwrap_or_else(|| "audio_signal".to_string());
    let enc_len_name = encoder
        .inputs()
        .get(1)
        .map(|i| i.name().to_string())
        .unwrap_or_else(|| "length".to_string());

    let sig_t = Tensor::from_array((
        vec![1_i64, frontend.n_mels as i64, total_frames as i64],
        mel,
    ))
    .map_err(|e| ZenkoError::Provider(format!("NeMo encoder audio_signal failed: {e}")))?;
    let len_t = int_tensor_matching_input(encoder, &enc_len_name, vec![1_i64], &[valid_frames as i64])?;

    let enc_out = encoder
        .run(vec![
            (enc_sig_name, SessionInputValue::from(sig_t)),
            (enc_len_name, SessionInputValue::from(len_t)),
        ])
        .map_err(|e| ZenkoError::Provider(format!("NeMo encoder forward failed: {e}")))?;

    let enc_val = (enc_out.len() > 0)
        .then(|| &enc_out[0])
        .ok_or_else(|| ZenkoError::Provider("NeMo encoder returned no output".into()))?;
    let (enc_dims, enc_flat) = extract_f32_vec(enc_val)?;
    if enc_dims.len() < 3 {
        return Err(ZenkoError::Provider(format!(
            "unexpected NeMo encoder shape {enc_dims:?}"
        )));
    }
    // NeMo encoder output is `[1, D, T']` (channel-first).
    let enc_dim = enc_dims[1] as usize;
    let enc_frames_cap = enc_dims[2] as usize;
    let enc_len = if enc_out.len() >= 2 {
        enc_out[1]
            .try_extract_tensor::<i64>()
            .ok()
            .and_then(|(_, d)| d.first().copied())
            .or_else(|| {
                enc_out[1]
                    .try_extract_tensor::<i32>()
                    .ok()
                    .and_then(|(_, d)| d.first().copied().map(|x| x as i64))
            })
            .map(|n| (n.max(0) as usize).min(enc_frames_cap))
            .unwrap_or(enc_frames_cap)
    } else {
        enc_frames_cap
    };
    drop(enc_out);

    if enc_len == 0 || enc_dim == 0 {
        return Ok(String::new());
    }

    let state_shape = vec![pred_layers, 1_i64, pred_hidden];
    let state_elems = (pred_layers * pred_hidden) as usize;
    let mut s1: DynValue = Tensor::from_array((state_shape.clone(), vec![0.0_f32; state_elems]))
        .map_err(|e| ZenkoError::Provider(format!("NeMo state1 init failed: {e}")))?
        .into_dyn();
    let mut s2: DynValue = Tensor::from_array((state_shape, vec![0.0_f32; state_elems]))
        .map_err(|e| ZenkoError::Provider(format!("NeMo state2 init failed: {e}")))?
        .into_dyn();

    let dec_out_names: Vec<String> = decoder_joint
        .outputs()
        .iter()
        .map(|o| o.name().to_string())
        .collect();
    let s1_out_name = dec_out_names
        .iter()
        .find(|n| n.contains("state") && n.ends_with('1'))
        .cloned()
        .unwrap_or_else(|| "output_states_1".to_string());
    let s2_out_name = dec_out_names
        .iter()
        .find(|n| n.contains("state") && n.ends_with('2'))
        .cloned()
        .unwrap_or_else(|| "output_states_2".to_string());

    let v1 = blank + 1;
    let mut last_label = blank as i64;
    let mut t = 0usize;
    let mut sym = 0usize;
    let mut ids: Vec<usize> = Vec::with_capacity(enc_len);
    let mut frame_buf = vec![0.0_f32; enc_dim];

    while t < enc_len {
        // Extract `[1, D, 1]` from `[1, D, T']` at column `t`.
        for d_idx in 0..enc_dim {
            frame_buf[d_idx] = enc_flat[d_idx * enc_frames_cap + t];
        }
        let enc_t = Tensor::from_array((vec![1_i64, enc_dim as i64, 1_i64], frame_buf.clone()))
            .map_err(|e| ZenkoError::Provider(format!("NeMo encoder_outputs tensor failed: {e}")))?;
        let targets_t =
            int_tensor_matching_input(decoder_joint, "targets", vec![1_i64, 1_i64], &[last_label])?;
        let tlen_t =
            int_tensor_matching_input(decoder_joint, "target_length", vec![1_i64], &[1_i64])?;

        let mut out = decoder_joint
            .run(vec![
                ("encoder_outputs".to_string(), SessionInputValue::from(enc_t)),
                ("targets".to_string(), SessionInputValue::from(targets_t)),
                ("target_length".to_string(), SessionInputValue::from(tlen_t)),
                ("input_states_1".to_string(), SessionInputValue::from(&s1)),
                ("input_states_2".to_string(), SessionInputValue::from(&s2)),
            ])
            .map_err(|e| ZenkoError::Provider(format!("NeMo decoder_joint step failed: {e}")))?;

        let logits = {
            let out_v = out
                .get("outputs")
                .or_else(|| (out.len() > 0).then(|| &out[0]))
                .ok_or_else(|| ZenkoError::Provider("NeMo decoder_joint missing outputs".into()))?;
            extract_f32_vec(out_v)?.1
        };

        if logits.len() < v1 {
            break;
        }
        let k = argmax_slice(&logits[..v1]);
        let d = if logits.len() > v1 {
            let d_idx = argmax_slice(&logits[v1..]);
            durations.get(d_idx).copied().unwrap_or(1)
        } else {
            // Pure RNN-T fallback (no duration head).
            usize::from(k == blank)
        };

        if k == blank {
            t += d.max(1);
            sym = 0;
            continue;
        }
        ids.push(k);
        last_label = k as i64;
        if let Some(ns1) = out.remove(&s1_out_name) {
            s1 = ns1;
        }
        if let Some(ns2) = out.remove(&s2_out_name) {
            s2 = ns2;
        }
        drop(out);

        if d == 0 {
            sym += 1;
            if sym >= max_symbols {
                t += 1;
                sym = 0;
            }
        } else {
            t += d;
            sym = 0;
        }
    }

    Ok(detokenize_sentencepiece(pieces, &ids))
}

/// Transcribes raw 16 kHz mono `f32` PCM via in-process Parakeet-TDT or NeMo-TDT ONNX.
pub async fn transcribe_nemo_tdt_pcm_16k(
    models_root: std::path::PathBuf,
    model_id: String,
    engine: VoiceLocalEngine,
    pcm_16k: Vec<f32>,
    idle_unload_secs: u64,
) -> Result<SttResult> {
    let (res, used_at) = tokio::task::spawn_blocking(move || -> Result<(SttResult, Instant)> {
        let trimmed = trim_pcm_silence(&pcm_16k);
        if trimmed.len() < 1_600 {
            return Ok((
                SttResult {
                    text: String::new(),
                    provider: "native_rust".into(),
                    language: "ta-en".into(),
                },
                Instant::now(),
            ));
        }

        let mut guard = nemo_stt_cell()
            .lock()
            .map_err(|_| ZenkoError::Provider("NeMo STT cache lock poisoned".into()))?;
        if let Some(existing) = guard.as_ref()
            && (existing.model_id != model_id
                || (idle_unload_secs > 0
                    && Instant::now().duration_since(existing.last_used)
                        >= Duration::from_secs(idle_unload_secs)))
        {
            *guard = None;
            set_nemo_snap(None);
        }
        if guard.is_none() {
            let loaded = load_nemo_stt_engine(&models_root, &model_id, engine)?;
            set_nemo_snap(Some(loaded.model_id.clone()));
            *guard = Some(loaded);
        }
        let slot = guard
            .as_mut()
            .ok_or_else(|| ZenkoError::Provider("NeMo STT engine unavailable".into()))?;
        let now = Instant::now();
        slot.last_used = now;

        let (text, lang) = match &mut slot.backend {
            NemoSttBackend::ParakeetSplit {
                encoder,
                pred,
                joint,
                frontend,
                pieces,
                blank,
                durations,
                max_symbols,
                pred_layers,
                pred_hidden,
            } => (
                run_parakeet_split(
                    encoder,
                    pred,
                    joint,
                    frontend,
                    pieces,
                    *blank,
                    durations,
                    *max_symbols,
                    *pred_layers,
                    *pred_hidden,
                    trimmed,
                )?,
                "ta-en",
            ),
            NemoSttBackend::NemoCombined {
                encoder,
                decoder_joint,
                frontend,
                pieces,
                blank,
                durations,
                max_symbols,
                pred_layers,
                pred_hidden,
            } => (
                run_nemo_combined_tdt(
                    encoder,
                    decoder_joint,
                    frontend,
                    pieces,
                    *blank,
                    durations,
                    *max_symbols,
                    *pred_layers,
                    *pred_hidden,
                    trimmed,
                )?,
                "ta",
            ),
        };

        if idle_unload_secs == 0 {
            *guard = None;
            set_nemo_snap(None);
        }

        Ok((
            SttResult {
                text,
                provider: "native_rust".into(),
                language: lang.to_string(),
            },
            now,
        ))
    })
    .await
    .map_err(|e| ZenkoError::Provider(format!("NeMo TDT STT worker panicked: {e}")))??;

    schedule_nemo_idle_reap(idle_unload_secs, used_at);
    Ok(res)
}
