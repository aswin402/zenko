//! Pure-Rust in-process `anandh8x/ATD-Nano` streaming barge-in & end-of-turn detector.
//!
//! Zero Python, zero regex, zero `.unwrap()` in production paths:
//! - Exact Slaney 80-bin log-mel & 16 causal prosody features (`atd_nano::dsp`).
//! - Exact 4 causal assistant playback timing features (`BotStateTracker`, `[1, 1, 4]`).
//! - Stateful FP32 ONNX Runtime inference (`models/model_fp32.onnx`) carrying GRU hidden state
//!   `[1, 1, 256]` + three EMA memory vectors `[1, 64]` across 320 ms (5,120-sample) ticks.
//! - Causal split decoder (`Interrupt` barge-in with backchannel guard + `EvidenceEnd` semantic
//!   end-of-turn accumulator loaded directly from `bundle_config.json`).

mod dsp;

pub use dsp::{compute_prosody_tick, compute_smart_turn_log_mel};

use crate::onnx_runtime::{build_cpu_session, extract_f32_vec};
use ort::{
    session::{Session, SessionInputValue},
    value::Tensor,
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use zenko_core::{
    Result, VOICE_ATD_NANO_BOT_FEAT_DIM, VOICE_ATD_NANO_EVENT_NAMES, VOICE_ATD_NANO_HIDDEN_DIM,
    VOICE_ATD_NANO_MEL_BINS, VOICE_ATD_NANO_MEL_FRAMES, VOICE_ATD_NANO_MEL_WINDOW_SAMPLES,
    VOICE_ATD_NANO_MEM_DIM, VOICE_ATD_NANO_MODEL_ID, VOICE_ATD_NANO_NUM_CLASSES,
    VOICE_ATD_NANO_PRIOR_RATIO, VOICE_ATD_NANO_PROSODY_DIM, VOICE_ATD_NANO_PROSODY_WINDOW_SAMPLES,
    VOICE_ATD_NANO_SAMPLE_RATE, VOICE_ATD_NANO_TICK_SAMPLES, ZenkoError,
};

#[derive(Debug, Clone, Deserialize)]
pub struct AtdNanoBundleConfig {
    pub model_file: String,
    pub interrupt: [f32; 4],
    pub end: [f32; 4],
}

impl Default for AtdNanoBundleConfig {
    fn default() -> Self {
        Self {
            model_file: "models/model_fp32.onnx".to_string(),
            interrupt: [0.5, 0.5, 0.4, 0.35],
            end: [1.8, 0.55, 0.2, 6.0],
        }
    }
}

/// Output decision emitted for each 320 ms (5,120-sample) streaming ATD-Nano tick.
#[derive(Debug, Clone, Serialize)]
pub struct AtdNanoDecision {
    pub tick: u64,
    pub t_s: f64,
    pub event_name: &'static str,
    pub raw_event_name: &'static str,
    pub dec_idx: usize,
    pub stop_playback: bool,
    pub commit_turn: bool,
    pub silence_timeout: bool,
    pub assistant_playing: bool,
    pub probs: [f32; VOICE_ATD_NANO_NUM_CLASSES],
    pub step_ms: f32,
}

// ── Precomputed Static DSP Tables (Zero Heap Thrash Per Tick) ────────────────

// ── Causal Assistant State & Split Decoder (Interrupt + EvidenceEnd) ─────────

#[derive(Debug, Default, Clone)]
pub struct BotStateTracker {
    bot_speaking: bool,
    bot_onset_s: Option<f64>,
    bot_stop_s: Option<f64>,
    bot_pause_end_s: Option<f64>,
}

impl BotStateTracker {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn set_bot_speaking(&mut self, speaking: bool, t_s: f64) {
        if speaking && !self.bot_speaking {
            if let Some(stop_s) = self.bot_stop_s
                && t_s - stop_s >= 0.2 - 1e-9
            {
                self.bot_pause_end_s = Some(t_s);
            }
            self.bot_onset_s = Some(t_s);
        } else if !speaking && self.bot_speaking {
            self.bot_stop_s = Some(t_s);
        }
        self.bot_speaking = speaking;
    }

    pub fn features(&self, t_s: f64) -> [f32; VOICE_ATD_NANO_BOT_FEAT_DIM] {
        let clip = |dt: f64| ((dt.max(0.0).min(5.0)) / 5.0) as f32;
        let mut out = [0.0_f32; VOICE_ATD_NANO_BOT_FEAT_DIM];
        out[2] = self.bot_pause_end_s.map_or(1.0, |p| clip(t_s - p));
        if self.bot_speaking
            && let Some(onset) = self.bot_onset_s
        {
            out[0] = 1.0;
            out[1] = clip(t_s - onset);
            out[3] = 0.0;
        } else {
            out[3] = self.bot_stop_s.map_or(1.0, |s| clip(t_s - s));
        }
        out
    }
}

#[derive(Debug, Clone)]
struct InterruptPolicy {
    threshold: f32,
    bc_guard: f32,
    onset_threshold: f32,
    min_rise: f32,
    prev_bc: f32,
    prev_taken: f32,
    cooldown: u8,
}

impl InterruptPolicy {
    fn from_cfg(c: [f32; 4]) -> Self {
        Self {
            threshold: c[0],
            bc_guard: c[1],
            onset_threshold: c[2],
            min_rise: c[3],
            prev_bc: 0.0,
            prev_taken: 0.0,
            cooldown: 0,
        }
    }

    fn step(&mut self, p: &[f32; VOICE_ATD_NANO_NUM_CLASSES]) -> bool {
        let taken = p[3];
        let adjusted =
            taken * VOICE_ATD_NANO_PRIOR_RATIO / (1.0 - taken + VOICE_ATD_NANO_PRIOR_RATIO * taken);
        let recent_bc = self.prev_bc + p[4];
        let onset = (adjusted - self.prev_taken) >= self.min_rise && recent_bc < 0.15;
        self.prev_taken = adjusted;
        self.prev_bc = p[4];
        let blocked = self.cooldown > 0;
        self.cooldown = self.cooldown.saturating_sub(1);
        let required = match onset {
            true => self.onset_threshold,
            false => self.threshold,
        };
        if blocked || adjusted < required || (recent_bc > self.bc_guard && adjusted < 0.7) {
            return false;
        }
        self.cooldown = 3;
        true
    }
}

#[derive(Debug, Clone)]
struct EvidenceEndPolicy {
    early: f32,
    normal: f32,
    late: f32,
    late_tick: u32,
    active: bool,
    quiet: u32,
    total: f32,
}

impl EvidenceEndPolicy {
    fn from_cfg(c: [f32; 4]) -> Self {
        Self {
            early: c[0],
            normal: c[1],
            late: c[2],
            late_tick: c[3].max(1.0) as u32,
            active: false,
            quiet: 0,
            total: 0.0,
        }
    }

    fn step(&mut self, p: &[f32; VOICE_ATD_NANO_NUM_CLASSES]) -> (bool, bool) {
        if (p[1] + p[3] + p[6]) >= 0.45 && p[4] < 0.35 {
            self.active = true;
            self.quiet = 0;
            self.total = p[7];
        } else if self.active {
            if (p[0] + p[7]) < 0.55 {
                self.quiet = 0;
                self.total = 0.0;
                return (false, false);
            }
            self.quiet += 1;
            self.total += p[7];
            if self.quiet >= 7 {
                self.active = false;
                return (true, true);
            }
            let threshold = if self.quiet >= self.late_tick {
                self.late
            } else if self.quiet >= 4 {
                self.normal
            } else {
                self.early
            };
            if self.quiet >= 3 && self.total >= threshold {
                self.active = false;
                return (true, false);
            }
        }
        (false, false)
    }
}

#[derive(Debug, Clone)]
pub struct SplitDecoder {
    interrupt: InterruptPolicy,
    endpoint: EvidenceEndPolicy,
}

impl SplitDecoder {
    pub fn from_bundle(cfg: &AtdNanoBundleConfig) -> Self {
        Self {
            interrupt: InterruptPolicy::from_cfg(cfg.interrupt),
            endpoint: EvidenceEndPolicy::from_cfg(cfg.end),
        }
    }

    pub fn step_logits(
        &mut self,
        logits: &[f32; VOICE_ATD_NANO_NUM_CLASSES],
        playing: bool,
    ) -> (bool, bool, bool, usize) {
        let mut z = *logits;
        z[5] = f32::NEG_INFINITY;
        let max_z = z.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let mut p = [0.0_f32; VOICE_ATD_NANO_NUM_CLASSES];
        let mut sum = 0.0_f32;
        for (i, &val) in z.iter().enumerate() {
            if val.is_finite() {
                let e = (val - max_z).exp();
                p[i] = e;
                sum += e;
            }
        }
        if sum > 0.0 {
            for v in &mut p {
                *v /= sum;
            }
        }
        let taken = self.interrupt.step(&p);
        let (commit, timeout) = self.endpoint.step(&p);
        let idx = if taken {
            3
        } else if commit {
            7
        } else if p[4] >= 0.5 {
            4
        } else if (p[1] + p[3] + p[6]) > (p[0] + p[7]) {
            1
        } else {
            0
        };
        (playing && taken, commit, timeout, idx)
    }
}

// ── Shared ONNX Runtime Cache & Streaming Session ────────────────────────────

struct SharedAtdModel {
    session: Mutex<Session>,
    mel_input_name: String,
    config: AtdNanoBundleConfig,
    last_used: Mutex<Instant>,
}

static ATD_MODEL_CACHE: OnceLock<Mutex<Option<Arc<SharedAtdModel>>>> = OnceLock::new();

fn atd_cache_cell() -> &'static Mutex<Option<Arc<SharedAtdModel>>> {
    ATD_MODEL_CACHE.get_or_init(|| Mutex::new(None))
}

pub(crate) fn unload_atd_nano_model() -> Vec<String> {
    if let Ok(mut guard) = atd_cache_cell().try_lock()
        && guard.take().is_some()
    {
        return vec![format!("turn:{}", VOICE_ATD_NANO_MODEL_ID)];
    }
    Vec::new()
}

pub fn is_atd_nano_installed(models_root: &Path) -> bool {
    let dir = models_root.join(VOICE_ATD_NANO_MODEL_ID);
    std::fs::metadata(dir.join("models/model_fp32.onnx")).is_ok_and(|m| m.len() > 0)
        && std::fs::metadata(dir.join("bundle_config.json")).is_ok_and(|m| m.len() > 0)
}

fn load_or_get_atd_model(models_root: &Path) -> Result<Arc<SharedAtdModel>> {
    let mut guard = atd_cache_cell()
        .lock()
        .map_err(|_| ZenkoError::Provider("ATD-Nano cache lock poisoned".into()))?;
    if let Some(existing) = guard.as_ref() {
        if let Ok(mut ts) = existing.last_used.lock() {
            *ts = Instant::now();
        }
        return Ok(Arc::clone(existing));
    }

    let dir = models_root.join(VOICE_ATD_NANO_MODEL_ID);
    let cfg_path = dir.join("bundle_config.json");
    let config: AtdNanoBundleConfig = std::fs::read_to_string(&cfg_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let onnx_path = dir.join(&config.model_file);
    if !onnx_path.is_file() {
        return Err(ZenkoError::Provider(format!(
            "ATD-Nano ONNX model not found at `{}`",
            onnx_path.display()
        )));
    }
    let session = build_cpu_session(&onnx_path)?;
    let mel_input_name = session
        .inputs()
        .first()
        .map(|i| i.name().to_string())
        .unwrap_or_else(|| "mel".to_string());

    let shared = Arc::new(SharedAtdModel {
        session: Mutex::new(session),
        mel_input_name,
        config,
        last_used: Mutex::new(Instant::now()),
    });
    *guard = Some(Arc::clone(&shared));
    Ok(shared)
}

/// Stateful per-stream `ATD-Nano` turn-taking & barge-in predictor.
pub struct AtdNanoSession {
    model: Arc<SharedAtdModel>,
    decoder: SplitDecoder,
    tracker: BotStateTracker,
    hidden: Vec<f32>,  // [1, 1, 256]
    m0: Vec<f32>,      // [1, 64]
    m1: Vec<f32>,      // [1, 64]
    m2: Vec<f32>,      // [1, 64]
    history: Vec<f32>, // trailing 8.0 s (128,000 samples)
    pending: VecDeque<f32>,
    tick: u64,
}

impl AtdNanoSession {
    pub fn open(models_root: &Path) -> Result<Self> {
        let model = load_or_get_atd_model(models_root)?;
        let decoder = SplitDecoder::from_bundle(&model.config);
        Ok(Self {
            model,
            decoder,
            tracker: BotStateTracker::default(),
            hidden: vec![0.0_f32; VOICE_ATD_NANO_HIDDEN_DIM],
            m0: vec![0.0_f32; VOICE_ATD_NANO_MEM_DIM],
            m1: vec![0.0_f32; VOICE_ATD_NANO_MEM_DIM],
            m2: vec![0.0_f32; VOICE_ATD_NANO_MEM_DIM],
            history: vec![0.0_f32; VOICE_ATD_NANO_MEL_WINDOW_SAMPLES],
            pending: VecDeque::with_capacity(VOICE_ATD_NANO_TICK_SAMPLES * 2),
            tick: 0,
        })
    }

    pub fn reset(&mut self) {
        self.decoder = SplitDecoder::from_bundle(&self.model.config);
        self.tracker.reset();
        self.hidden.fill(0.0);
        self.m0.fill(0.0);
        self.m1.fill(0.0);
        self.m2.fill(0.0);
        self.history.fill(0.0);
        self.pending.clear();
        self.tick = 0;
    }

    /// Feeds arbitrary 16 kHz mono `f32` samples and returns one `AtdNanoDecision` per completed
    /// 320 ms (5,120-sample) tick.
    pub fn push_pcm(
        &mut self,
        samples: &[f32],
        assistant_playing: bool,
    ) -> Result<Vec<AtdNanoDecision>> {
        self.pending.extend(samples.iter().copied());
        let mut decisions = Vec::new();
        let mut chunk = vec![0.0_f32; VOICE_ATD_NANO_TICK_SAMPLES];
        while self.pending.len() >= VOICE_ATD_NANO_TICK_SAMPLES {
            for slot in &mut chunk {
                *slot = self.pending.pop_front().unwrap_or(0.0);
            }
            decisions.push(self.step_tick(&chunk, assistant_playing)?);
        }
        Ok(decisions)
    }

    /// Advances exactly one 320 ms (5,120-sample) tick through ATD-Nano ONNX Runtime.
    pub fn step_tick(
        &mut self,
        chunk_5120: &[f32],
        assistant_playing: bool,
    ) -> Result<AtdNanoDecision> {
        if chunk_5120.len() != VOICE_ATD_NANO_TICK_SAMPLES {
            return Err(ZenkoError::Provider(format!(
                "ATD-Nano expects {VOICE_ATD_NANO_TICK_SAMPLES} samples per tick, got {}",
                chunk_5120.len()
            )));
        }
        let started = Instant::now();
        let win_len = VOICE_ATD_NANO_MEL_WINDOW_SAMPLES;
        self.history.copy_within(VOICE_ATD_NANO_TICK_SAMPLES..win_len, 0);
        self.history[win_len - VOICE_ATD_NANO_TICK_SAMPLES..].copy_from_slice(chunk_5120);

        let t_s = ((self.tick + 1) as f64) * (VOICE_ATD_NANO_TICK_SAMPLES as f64)
            / (VOICE_ATD_NANO_SAMPLE_RATE as f64);
        self.tracker.set_bot_speaking(assistant_playing, t_s);

        let mel = compute_smart_turn_log_mel(&self.history);
        let prosody_slice = &self.history[win_len - VOICE_ATD_NANO_PROSODY_WINDOW_SAMPLES..];
        let aux = compute_prosody_tick(prosody_slice);
        let bot = self.tracker.features(t_s);

        let mel_tensor = Tensor::from_array((
            [1usize, VOICE_ATD_NANO_MEL_BINS, VOICE_ATD_NANO_MEL_FRAMES],
            mel,
        ))
        .map_err(|e| ZenkoError::Provider(format!("ATD-Nano mel tensor error: {e}")))?;
        let h_tensor = Tensor::from_array(([1usize, 1, VOICE_ATD_NANO_HIDDEN_DIM], self.hidden.clone()))
            .map_err(|e| ZenkoError::Provider(format!("ATD-Nano h_in tensor error: {e}")))?;
        let bot_tensor = Tensor::from_array(([1usize, 1, VOICE_ATD_NANO_BOT_FEAT_DIM], bot.to_vec()))
            .map_err(|e| ZenkoError::Provider(format!("ATD-Nano bot tensor error: {e}")))?;
        let aux_tensor = Tensor::from_array(([1usize, 1, VOICE_ATD_NANO_PROSODY_DIM], aux.to_vec()))
            .map_err(|e| ZenkoError::Provider(format!("ATD-Nano aux tensor error: {e}")))?;
        let m0_tensor = Tensor::from_array(([1usize, VOICE_ATD_NANO_MEM_DIM], self.m0.clone()))
            .map_err(|e| ZenkoError::Provider(format!("ATD-Nano m0 tensor error: {e}")))?;
        let m1_tensor = Tensor::from_array(([1usize, VOICE_ATD_NANO_MEM_DIM], self.m1.clone()))
            .map_err(|e| ZenkoError::Provider(format!("ATD-Nano m1 tensor error: {e}")))?;
        let m2_tensor = Tensor::from_array(([1usize, VOICE_ATD_NANO_MEM_DIM], self.m2.clone()))
            .map_err(|e| ZenkoError::Provider(format!("ATD-Nano m2 tensor error: {e}")))?;

        let inputs: Vec<(std::borrow::Cow<'_, str>, SessionInputValue<'_>)> = vec![
            (
                std::borrow::Cow::Borrowed(self.model.mel_input_name.as_str()),
                SessionInputValue::from(mel_tensor),
            ),
            (
                std::borrow::Cow::Borrowed("h_in"),
                SessionInputValue::from(h_tensor),
            ),
            (
                std::borrow::Cow::Borrowed("bot_features"),
                SessionInputValue::from(bot_tensor),
            ),
            (
                std::borrow::Cow::Borrowed("aux"),
                SessionInputValue::from(aux_tensor),
            ),
            (
                std::borrow::Cow::Borrowed("m0_in"),
                SessionInputValue::from(m0_tensor),
            ),
            (
                std::borrow::Cow::Borrowed("m1_in"),
                SessionInputValue::from(m1_tensor),
            ),
            (
                std::borrow::Cow::Borrowed("m2_in"),
                SessionInputValue::from(m2_tensor),
            ),
        ];

        let (logits_vec, h_next, m0_next, m1_next, m2_next) = {
            let mut sess = self
                .model
                .session
                .lock()
                .map_err(|_| ZenkoError::Provider("ATD-Nano session lock poisoned".into()))?;
            let outputs = sess
                .run(inputs)
                .map_err(|e| ZenkoError::Provider(format!("ATD-Nano inference failed: {e}")))?;
            if outputs.len() < 5 {
                return Err(ZenkoError::Provider(format!(
                    "ATD-Nano ONNX returned {} outputs, expected 5",
                    outputs.len()
                )));
            }
            let ev = extract_f32_vec(&outputs[0])?.1;
            let hn = extract_f32_vec(&outputs[1])?.1;
            let m0n = extract_f32_vec(&outputs[2])?.1;
            let m1n = extract_f32_vec(&outputs[3])?.1;
            let m2n = extract_f32_vec(&outputs[4])?.1;
            (ev, hn, m0n, m1n, m2n)
        };

        if let Ok(mut ts) = self.model.last_used.lock() {
            *ts = Instant::now();
        }
        if h_next.len() == VOICE_ATD_NANO_HIDDEN_DIM {
            self.hidden = h_next;
        }
        if m0_next.len() == VOICE_ATD_NANO_MEM_DIM {
            self.m0 = m0_next;
        }
        if m1_next.len() == VOICE_ATD_NANO_MEM_DIM {
            self.m1 = m1_next;
        }
        if m2_next.len() == VOICE_ATD_NANO_MEM_DIM {
            self.m2 = m2_next;
        }

        let mut logits = [0.0_f32; VOICE_ATD_NANO_NUM_CLASSES];
        for (dst, &src) in logits.iter_mut().zip(logits_vec.iter()) {
            *dst = src;
        }
        let (stop_playback, commit_turn, silence_timeout, dec_idx) =
            self.decoder.step_logits(&logits, assistant_playing);

        let max_l = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let mut probs = [0.0_f32; VOICE_ATD_NANO_NUM_CLASSES];
        let mut p_sum = 0.0_f32;
        let mut raw_idx = 0usize;
        let mut raw_best = f32::NEG_INFINITY;
        for (i, &l) in logits.iter().enumerate() {
            if l > raw_best {
                raw_best = l;
                raw_idx = i;
            }
            let e = (l - max_l).exp();
            probs[i] = e;
            p_sum += e;
        }
        if p_sum > 0.0 {
            for p in &mut probs {
                *p /= p_sum;
            }
        }

        let cur_tick = self.tick;
        self.tick += 1;
        Ok(AtdNanoDecision {
            tick: cur_tick,
            t_s,
            event_name: VOICE_ATD_NANO_EVENT_NAMES[dec_idx.min(VOICE_ATD_NANO_NUM_CLASSES - 1)],
            raw_event_name: VOICE_ATD_NANO_EVENT_NAMES[raw_idx.min(VOICE_ATD_NANO_NUM_CLASSES - 1)],
            dec_idx,
            stop_playback,
            commit_turn,
            silence_timeout,
            assistant_playing,
            probs,
            step_ms: (started.elapsed().as_secs_f64() * 1000.0) as f32,
        })
    }
}

/// Schedules background eviction of the cached ATD-Nano ONNX session after `idle_unload_secs`.
pub fn schedule_atd_idle_reap(idle_unload_secs: u64) {
    if idle_unload_secs == 0 {
        return;
    }
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(idle_unload_secs)).await;
        if let Ok(mut guard) = atd_cache_cell().try_lock() {
            let expired = guard.as_ref().is_some_and(|shared| {
                shared
                    .last_used
                    .lock()
                    .is_ok_and(|ts| ts.elapsed() >= Duration::from_secs(idle_unload_secs))
            });
            if expired {
                guard.take();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    #[test]
    fn atd_nano_mel_and_prosody_features_are_finite_and_distinguish_speech_from_silence() {
        let silence = vec![0.0_f32; VOICE_ATD_NANO_MEL_WINDOW_SAMPLES];
        let mel_sil = compute_smart_turn_log_mel(&silence);
        assert_eq!(mel_sil.len(), VOICE_ATD_NANO_MEL_BINS * VOICE_ATD_NANO_MEL_FRAMES);
        assert!(mel_sil.iter().all(|v| v.is_finite()));

        // Synthesize a voiced 180 Hz speech-like tone in the trailing 1 second
        let mut speech = vec![0.0_f32; VOICE_ATD_NANO_PROSODY_WINDOW_SAMPLES];
        for (i, slot) in speech.iter_mut().enumerate().skip(16_000) {
            let t = (i as f32) / (VOICE_ATD_NANO_SAMPLE_RATE as f32);
            *slot = 0.25 * (TAU * 180.0 * t).sin() + 0.12 * (TAU * 360.0 * t).sin();
        }
        let p_sil = compute_prosody_tick(&silence[..VOICE_ATD_NANO_PROSODY_WINDOW_SAMPLES]);
        let p_sp = compute_prosody_tick(&speech);
        assert!(p_sil.iter().all(|v| v.is_finite()));
        assert!(p_sp.iter().all(|v| v.is_finite()));
        // Active ratio in last 32 frames (idx 9) and voiced ratio (idx 4) must be ~1.0 for tone vs 0.0 for silence
        assert!(p_sp[9] > 0.9 && p_sil[9] < 0.01);
        assert!(p_sp[4] > 0.8 && p_sil[4] < 0.01);
    }

    #[test]
    fn atd_nano_split_decoder_handles_barge_in_backchannel_and_turn_commit() {
        let cfg = AtdNanoBundleConfig::default();
        let mut dec = SplitDecoder::from_bundle(&cfg);

        // Strong user_turn_taken (class 3) while assistant is playing triggers stop_playback
        let mut taken_logits = [-4.0_f32; VOICE_ATD_NANO_NUM_CLASSES];
        taken_logits[3] = 5.0;
        let (stop, commit, _to, idx) = dec.step_logits(&taken_logits, true);
        assert!(stop && !commit && idx == 3);

        // Subsequent backchannel (class 4) must NOT trigger stop_playback
        let mut bc_logits = [-4.0_f32; VOICE_ATD_NANO_NUM_CLASSES];
        bc_logits[4] = 5.0;
        let (stop2, commit2, _, idx2) = dec.step_logits(&bc_logits, true);
        assert!(!stop2 && !commit2 && idx2 == 4);

        // User speaks (class 1), then emits strong end-of-turn evidence (class 7) for 3 quiet ticks
        let mut sp_logits = [-4.0_f32; VOICE_ATD_NANO_NUM_CLASSES];
        sp_logits[1] = 4.0;
        let _ = dec.step_logits(&sp_logits, false);

        let mut end_logits = [-4.0_f32; VOICE_ATD_NANO_NUM_CLASSES];
        end_logits[7] = 5.0;
        let (_, c1, _, _) = dec.step_logits(&end_logits, false);
        let (_, c2, _, _) = dec.step_logits(&end_logits, false);
        let (_, c3, timeout3, idx3) = dec.step_logits(&end_logits, false);
        assert!(!c1 && !c2 && c3 && !timeout3 && idx3 == 7);
    }

    #[test]
    fn bot_state_tracker_tracks_onset_stop_and_pause() {
        let mut tr = BotStateTracker::default();
        assert_eq!(tr.features(0.32), [0.0, 0.0, 1.0, 1.0]);
        tr.set_bot_speaking(true, 1.0);
        let f1 = tr.features(2.0);
        assert_eq!(f1[0], 1.0);
        assert!((f1[1] - 0.2).abs() < 1e-5);
        assert_eq!(f1[3], 0.0);
        tr.set_bot_speaking(false, 2.5);
        let f2 = tr.features(3.5);
        assert_eq!(f2[0], 0.0);
        assert!((f2[3] - 0.2).abs() < 1e-5);
    }

    #[tokio::test]
    #[ignore = "live local ATD-Nano ONNX streaming benchmark (requires downloaded atd-nano-fp32)"]
    async fn live_atd_nano_streaming_barge_in_and_eot_benchmark() {
        let root = std::path::PathBuf::from(std::env::var("HOME").expect("HOME"))
            .join(".zenko")
            .join("models")
            .join("voice");
        assert!(is_atd_nano_installed(&root), "atd-nano-fp32 must be installed");

        // Synthesize realistic human speech via Kokoro TTS, decode to 16 kHz PCM, then append 3s silence
        let tts = crate::native_voice::synthesize_native_tts(
            root.clone(),
            "kokoro-82m-onnx-q4".into(),
            "Wait a second, stop right there and let me ask a different question.".into(),
            "af_heart".into(),
            1.0,
            60,
        )
        .await
        .expect("kokoro tts");
        let mut speech_pcm =
            crate::native_voice::decode_wav_pcm_16k_mono(&tts.bytes).expect("decode wav");
        // 1s leading silence + speech + 2.6s trailing silence
        let mut stream_pcm = vec![0.0_f32; 16_000];
        stream_pcm.append(&mut speech_pcm);
        stream_pcm.extend(std::iter::repeat_n(0.0_f32, 41_600));

        let mut sess = AtdNanoSession::open(&root).expect("open atd-nano");
        let mut saw_speaking_or_taken = false;
        let mut saw_commit = false;
        let mut total_ms = 0.0_f32;
        let mut ticks = 0usize;
        for chunk in stream_pcm.chunks_exact(VOICE_ATD_NANO_TICK_SAMPLES) {
            let assistant_playing = ticks < 6;
            let d = sess.step_tick(chunk, assistant_playing).expect("step tick");
            total_ms += d.step_ms;
            ticks += 1;
            println!(
                "tick={:02} t={:.2}s play={} ev={:<11} raw={:<11} stop={} commit={} p_spk={:.2} p_tak={:.2} p_end={:.2} ({:.1}ms)",
                d.tick,
                d.t_s,
                d.assistant_playing,
                d.event_name,
                d.raw_event_name,
                d.stop_playback,
                d.commit_turn,
                d.probs[1],
                d.probs[3],
                d.probs[7],
                d.step_ms
            );
            if matches!(d.event_name, "speaking" | "taken") || d.stop_playback {
                saw_speaking_or_taken = true;
            }
            if d.commit_turn {
                saw_commit = true;
            }
        }
        println!(
            "ATD-Nano avg step_ms = {:.2} ms across {ticks} ticks (320ms real-time budget)",
            total_ms / (ticks.max(1) as f32)
        );
        assert!(ticks > 5);
        assert!(saw_speaking_or_taken, "ATD-Nano should detect active speech/barge-in");
        assert!(saw_commit, "ATD-Nano should commit turn after trailing silence");
    }
}
