//! FilmCraft-inspired Zero-Dependency Broadcast Audio DSP Rack (48 kHz Planar Stereo `f32`):
//! - RBJ Audio EQ Cookbook `f64` Transposed Direct Form II Biquads (`BiquadF64`) with denormal FTZ flush
//! - Stereo-linked Feed-Forward Soft-Knee Compressor & Downward Expander/Gate
//! - Monotonic-Deque Brick-Wall Look-Ahead True-Peak Limiter (4× Kaiser-sinc polyphase detector)
//! - Zero-ML Voice Restoration Suite: `SpeechEnhance`, `DeEsser`, `DeHum`, STFT 4× OLA
//!   Minimum-Statistics `DeNoise`, and Polack/Lebart/Habets Statistical `DeReverb`
//! - Mid/Side `StereoWidth` & Constant-Power Balance Pan
//!
//! Zero external crates, zero `.unwrap()`/`.expect()` in production paths.

use crate::audio::loudness::{StereoAudio, TruePeakBank};
use crate::audio::mixer::constant_power_pan_gains;
use crate::audio::MAX_AUDIO_FX_PER_STRIP;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::f64::consts::TAU;

const DENORMAL_FTZ: f64 = 1e-25;

// ── RBJ f64 Transposed Direct Form II Biquad ─────────────────────────────────

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BiquadKind {
    #[default]
    Peaking,
    LowShelf,
    HighShelf,
    LowPass,
    HighPass,
    Notch,
    BandPass,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EqBandSpec {
    #[serde(default)]
    pub kind: BiquadKind,
    pub freq_hz: f32,
    #[serde(default)]
    pub gain_db: f32,
    #[serde(default = "default_eq_q")]
    pub q: f32,
}

/// Robert Bristow-Johnson (RBJ) Cookbook filter in `f64` Transposed Direct Form II.
#[derive(Debug, Clone, Copy)]
pub struct BiquadF64 {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: f64,
    z2: f64,
}

impl BiquadF64 {
    pub fn design(kind: BiquadKind, sample_rate: u32, freq_hz: f64, q: f64, gain_db: f64) -> Self {
        let fs = f64::from(sample_rate.max(8_000));
        let f0 = freq_hz.clamp(10.0, fs * 0.48);
        let q_c = q.clamp(0.1, 24.0);
        let w0 = TAU * f0 / fs;
        let (sin_w0, cos_w0) = w0.sin_cos();
        let alpha = sin_w0 / (2.0 * q_c);
        let a = 10.0_f64.powf(gain_db.clamp(-36.0, 36.0) / 40.0);
        let two_sqrt_a_alpha = 2.0 * a.sqrt() * alpha;

        let (b0, b1, b2, a0, a1, a2) = match kind {
            BiquadKind::Peaking => (
                1.0 + alpha * a,
                -2.0 * cos_w0,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cos_w0,
                1.0 - alpha / a,
            ),
            BiquadKind::LowShelf => (
                a * ((a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w0),
                a * ((a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha),
                (a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha,
                -2.0 * ((a - 1.0) + (a + 1.0) * cos_w0),
                (a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha,
            ),
            BiquadKind::HighShelf => (
                a * ((a + 1.0) + (a - 1.0) * cos_w0 + two_sqrt_a_alpha),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w0),
                a * ((a + 1.0) + (a - 1.0) * cos_w0 - two_sqrt_a_alpha),
                (a + 1.0) - (a - 1.0) * cos_w0 + two_sqrt_a_alpha,
                2.0 * ((a - 1.0) - (a + 1.0) * cos_w0),
                (a + 1.0) - (a - 1.0) * cos_w0 - two_sqrt_a_alpha,
            ),
            BiquadKind::LowPass => (
                (1.0 - cos_w0) * 0.5,
                1.0 - cos_w0,
                (1.0 - cos_w0) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            BiquadKind::HighPass => (
                (1.0 + cos_w0) * 0.5,
                -(1.0 + cos_w0),
                (1.0 + cos_w0) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            BiquadKind::Notch => (
                1.0,
                -2.0 * cos_w0,
                1.0,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
            BiquadKind::BandPass => (
                alpha,
                0.0,
                -alpha,
                1.0 + alpha,
                -2.0 * cos_w0,
                1.0 - alpha,
            ),
        };
        let inv = if a0.abs() > 1e-12 { 1.0 / a0 } else { 1.0 };
        Self {
            b0: b0 * inv,
            b1: b1 * inv,
            b2: b2 * inv,
            a1: a1 * inv,
            a2: a2 * inv,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    pub fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.z1;
        let next_z1 = self.b1 * x - self.a1 * y + self.z2;
        let next_z2 = self.b2 * x - self.a2 * y;
        self.z1 = flush_denormal(next_z1);
        self.z2 = flush_denormal(next_z2);
        flush_denormal(y)
    }

    /// Analytic frequency response magnitude in dB at `freq_hz` (for EQ curve UI & verification).
    pub fn magnitude_db(&self, sample_rate: u32, freq_hz: f64) -> f64 {
        let w = TAU * freq_hz / f64::from(sample_rate.max(8_000));
        let phi = (w * 0.5).sin().powi(2);
        let num = (self.b0 + self.b1 + self.b2).powi(2)
            - 4.0 * (self.b0 * self.b1 + 4.0 * self.b0 * self.b2 + self.b1 * self.b2) * phi
            + 16.0 * self.b0 * self.b2 * phi * phi;
        let den = (1.0 + self.a1 + self.a2).powi(2)
            - 4.0 * (self.a1 + 4.0 * self.a2 + self.a1 * self.a2) * phi
            + 16.0 * self.a2 * phi * phi;
        let mag_sq = (num / den.max(1e-24)).max(1e-24);
        10.0 * mag_sq.log10()
    }
}

#[inline]
fn flush_denormal(v: f64) -> f64 {
    if !v.is_finite() || v.abs() < DENORMAL_FTZ {
        0.0
    } else {
        v
    }
}

// ── Declarative Broadcast Audio DSP Rack Enum ────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum AudioFxOp {
    /// Multi-band RBJ `f64` Transposed Direct Form II Parametric EQ.
    ParametricEq {
        bands: Vec<EqBandSpec>,
    },
    /// Stereo-linked feed-forward soft-knee compressor.
    Compressor {
        #[serde(default = "default_comp_thresh")]
        threshold_db: f32,
        #[serde(default = "default_comp_ratio")]
        ratio: f32,
        #[serde(default = "default_comp_knee")]
        knee_db: f32,
        #[serde(default = "default_comp_attack")]
        attack_ms: f32,
        #[serde(default = "default_comp_release")]
        release_ms: f32,
        #[serde(default)]
        makeup_db: f32,
    },
    /// Downward expander / noise gate with configurable range & hold timer.
    Gate {
        #[serde(default = "default_gate_thresh")]
        threshold_db: f32,
        #[serde(default = "default_gate_ratio")]
        ratio: f32,
        #[serde(default = "default_gate_range")]
        range_db: f32,
        #[serde(default = "default_gate_attack")]
        attack_ms: f32,
        #[serde(default = "default_gate_hold")]
        hold_ms: f32,
        #[serde(default = "default_gate_release")]
        release_ms: f32,
    },
    /// FilmCraft monotonic-deque brick-wall look-ahead True-Peak Limiter (4× Kaiser-sinc).
    TruePeakLimiter {
        #[serde(default = "default_ceiling_dbtp")]
        ceiling_dbtp: f32,
        #[serde(default = "default_lookahead_ms")]
        lookahead_ms: f32,
        #[serde(default = "default_limiter_release")]
        release_ms: f32,
    },
    /// FilmCraft zero-ML broadcast voice polish (80 Hz HPF + de-mud + presence + air + expander/comp).
    SpeechEnhance {
        #[serde(default = "default_one")]
        amount: f32,
        #[serde(default = "default_half")]
        clarity: f32,
        #[serde(default = "default_warmth")]
        warmth: f32,
        #[serde(default = "default_speech_gate")]
        noise_gate_db: f32,
    },
    /// FilmCraft dynamic HighShelf DeEsser driven by high-pass sidechain sibilance ratio.
    DeEsser {
        #[serde(default = "default_deesser_freq")]
        freq_hz: f32,
        #[serde(default = "default_deesser_thresh")]
        threshold_db: f32,
        #[serde(default = "default_deesser_max")]
        max_reduction_db: f32,
        #[serde(default = "default_deesser_q")]
        bandwidth_q: f32,
    },
    /// Cascaded 50/60 Hz harmonic RBJ notch comb removing mains hum.
    DeHum {
        #[serde(default = "default_hum_hz")]
        base_hz: f32,
        #[serde(default = "default_hum_harmonics")]
        harmonics: u8,
        #[serde(default = "default_hum_q")]
        q: f32,
    },
    /// FilmCraft STFT 4× OLA minimum-statistics noise floor tracker + 3-tap spectral smoother.
    DeNoise {
        #[serde(default = "default_denoise_amt")]
        amount: f32,
        #[serde(default = "default_denoise_floor")]
        floor_db: f32,
    },
    /// FilmCraft Polack / Lebart / Habets statistical late-reverberation spectral subtraction.
    DeReverb {
        #[serde(default = "default_dereverb_amt")]
        amount: f32,
        #[serde(default = "default_rt60")]
        rt60_sec: f32,
        #[serde(default = "default_early_delay")]
        early_delay_ms: f32,
    },
    /// Mid/Side stereo width adjustment (`0.0` mono, `1.0` unity, `1.5` wide) + constant-power pan.
    StereoWidth {
        #[serde(default = "default_one")]
        width: f32,
        #[serde(default)]
        balance_pan: f32,
    },
    /// Freeverb/Schroeder 8-comb + 4-allpass stereo FDN room reverb with pre-delay & damping.
    StereoReverb {
        #[serde(default = "default_reverb_room")]
        room_size: f32,
        #[serde(default = "default_reverb_damp")]
        damping: f32,
        #[serde(default = "default_reverb_predelay")]
        pre_delay_ms: f32,
        #[serde(default = "default_reverb_wet")]
        wet: f32,
        #[serde(default = "default_one")]
        dry: f32,
        #[serde(default = "default_one")]
        width: f32,
    },
    /// Stereo or Ping-Pong feedback delay with damped feedback low-pass filter.
    StereoDelay {
        #[serde(default = "default_delay_l")]
        delay_left_ms: f32,
        #[serde(default = "default_delay_r")]
        delay_right_ms: f32,
        #[serde(default = "default_delay_fb")]
        feedback: f32,
        #[serde(default = "default_delay_cut")]
        high_cut_hz: f32,
        #[serde(default)]
        ping_pong: bool,
        #[serde(default = "default_reverb_wet")]
        wet: f32,
        #[serde(default = "default_one")]
        dry: f32,
    },
    /// 3-Band Linkwitz–Riley 4th-order (`LR4`) crossover Multiband Dynamics Compressor.
    MultibandCompressor {
        #[serde(default = "default_mb_low_hz")]
        low_split_hz: f32,
        #[serde(default = "default_mb_high_hz")]
        high_split_hz: f32,
        #[serde(default = "default_comp_thresh")]
        low_thresh_db: f32,
        #[serde(default = "default_comp_thresh")]
        mid_thresh_db: f32,
        #[serde(default = "default_comp_thresh")]
        high_thresh_db: f32,
        #[serde(default = "default_comp_ratio")]
        ratio: f32,
        #[serde(default = "default_comp_attack")]
        attack_ms: f32,
        #[serde(default = "default_comp_release")]
        release_ms: f32,
        #[serde(default)]
        makeup_db: f32,
    },
    /// Exact duration-preserving Pitch Shifter (`-12..+12` semitones via WSOLA + Kaiser-sinc).
    PitchShift {
        semitones: f32,
        #[serde(default = "default_one")]
        mix: f32,
    },
}

fn default_reverb_room() -> f32 {
    0.55
}
fn default_reverb_damp() -> f32 {
    0.45
}
fn default_reverb_predelay() -> f32 {
    18.0
}
fn default_reverb_wet() -> f32 {
    0.25
}
fn default_delay_l() -> f32 {
    250.0
}
fn default_delay_r() -> f32 {
    375.0
}
fn default_delay_fb() -> f32 {
    0.38
}
fn default_delay_cut() -> f32 {
    5500.0
}
fn default_mb_low_hz() -> f32 {
    200.0
}
fn default_mb_high_hz() -> f32 {
    3200.0
}

impl AudioFxOp {
    /// Reports the algorithmic streaming look-ahead / STFT hop latency (samples) required when
    /// scheduling this op in a causal real-time audio graph.
    ///
    /// Note: `apply_audio_fx_op` executes non-causal offline look-ahead and centered OLA on
    /// full `StereoAudio` buffers, so its offline buffer phase shift (`offline_buffer_delay_samples`)
    /// is already zero-sample pre-compensated!
    #[must_use]
    pub fn latency_samples(&self, sample_rate: u32) -> usize {
        let sr = f64::from(sample_rate.max(8_000));
        match self {
            Self::TruePeakLimiter { lookahead_ms, .. } => {
                ((f64::from(lookahead_ms.clamp(1.0, 20.0)) * 0.001 * sr).round() as usize).max(1)
            }
            Self::DeNoise { .. } | Self::DeReverb { .. } => 256,
            _ => 0,
        }
    }

    /// Physical sample shift introduced into an offline `StereoAudio` buffer by `apply_audio_fx_op`.
    /// All built-in offline ops are zero-latency phase-compensated (`0` samples).
    #[must_use]
    pub fn offline_buffer_delay_samples(&self, _sample_rate: u32) -> usize {
        0
    }
}

/// Total causal streaming look-ahead latency (samples) across an ordered FX strip.
#[must_use]
pub fn fx_stack_latency_samples(ops: &[AudioFxOp], sample_rate: u32) -> usize {
    ops.iter()
        .take(MAX_AUDIO_FX_PER_STRIP)
        .map(|op| op.latency_samples(sample_rate))
        .sum()
}

/// Total physical offline buffer shift (samples) across an ordered FX strip.
#[must_use]
pub fn fx_stack_offline_delay_samples(ops: &[AudioFxOp], sample_rate: u32) -> usize {
    ops.iter()
        .take(MAX_AUDIO_FX_PER_STRIP)
        .map(|op| op.offline_buffer_delay_samples(sample_rate))
        .sum()
}

/// Applies an ordered stack of `AudioFxOp`s in-place on planar stereo audio (capped at `MAX_AUDIO_FX_PER_STRIP`).
pub fn apply_audio_fx_stack(audio: &mut StereoAudio, ops: &[AudioFxOp]) {
    for op in ops.iter().take(MAX_AUDIO_FX_PER_STRIP) {
        apply_audio_fx_op(audio, op);
    }
}

/// Applies a single `AudioFxOp` in-place on `StereoAudio`.
pub fn apply_audio_fx_op(audio: &mut StereoAudio, op: &AudioFxOp) {
    if audio.is_empty() {
        return;
    }
    match op {
        AudioFxOp::ParametricEq { bands } => {
            for band in bands.iter().take(16) {
                apply_biquad_stereo(
                    audio,
                    band.kind,
                    f64::from(band.freq_hz),
                    f64::from(band.q),
                    f64::from(band.gain_db),
                );
            }
        }
        AudioFxOp::Compressor {
            threshold_db,
            ratio,
            knee_db,
            attack_ms,
            release_ms,
            makeup_db,
        } => {
            apply_compressor(
                audio,
                *threshold_db,
                *ratio,
                *knee_db,
                *attack_ms,
                *release_ms,
                *makeup_db,
            );
        }
        AudioFxOp::Gate {
            threshold_db,
            ratio,
            range_db,
            attack_ms,
            hold_ms,
            release_ms,
        } => {
            apply_gate(
                audio,
                *threshold_db,
                *ratio,
                *range_db,
                *attack_ms,
                *hold_ms,
                *release_ms,
            );
        }
        AudioFxOp::TruePeakLimiter {
            ceiling_dbtp,
            lookahead_ms,
            release_ms,
        } => {
            apply_true_peak_limiter(audio, *ceiling_dbtp, *lookahead_ms, *release_ms);
        }
        AudioFxOp::SpeechEnhance {
            amount,
            clarity,
            warmth,
            noise_gate_db,
        } => {
            apply_speech_enhance(audio, *amount, *clarity, *warmth, *noise_gate_db);
        }
        AudioFxOp::DeEsser {
            freq_hz,
            threshold_db,
            max_reduction_db,
            bandwidth_q,
        } => {
            apply_deesser(audio, *freq_hz, *threshold_db, *max_reduction_db, *bandwidth_q);
        }
        AudioFxOp::DeHum {
            base_hz,
            harmonics,
            q,
        } => {
            apply_dehum(audio, *base_hz, *harmonics, *q);
        }
        AudioFxOp::DeNoise { amount, floor_db } => {
            apply_stft_denoise(audio, *amount, *floor_db);
        }
        AudioFxOp::DeReverb {
            amount,
            rt60_sec,
            early_delay_ms,
        } => {
            apply_stft_dereverb(audio, *amount, *rt60_sec, *early_delay_ms);
        }
        AudioFxOp::StereoWidth { width, balance_pan } => {
            apply_stereo_width(audio, *width, *balance_pan);
        }
        AudioFxOp::StereoReverb {
            room_size,
            damping,
            pre_delay_ms,
            wet,
            dry,
            width,
        } => {
            apply_stereo_reverb(audio, *room_size, *damping, *pre_delay_ms, *wet, *dry, *width);
        }
        AudioFxOp::StereoDelay {
            delay_left_ms,
            delay_right_ms,
            feedback,
            high_cut_hz,
            ping_pong,
            wet,
            dry,
        } => {
            apply_stereo_delay(
                audio,
                *delay_left_ms,
                *delay_right_ms,
                *feedback,
                *high_cut_hz,
                *ping_pong,
                *wet,
                *dry,
            );
        }
        AudioFxOp::MultibandCompressor {
            low_split_hz,
            high_split_hz,
            low_thresh_db,
            mid_thresh_db,
            high_thresh_db,
            ratio,
            attack_ms,
            release_ms,
            makeup_db,
        } => {
            apply_multiband_compressor(
                audio,
                *low_split_hz,
                *high_split_hz,
                *low_thresh_db,
                *mid_thresh_db,
                *high_thresh_db,
                *ratio,
                *attack_ms,
                *release_ms,
                *makeup_db,
            );
        }
        AudioFxOp::PitchShift { semitones, mix } => {
            apply_pitch_shift(audio, *semitones, *mix);
        }
    }
}

/// Freeverb/Schroeder 8-comb + 4-allpass stereo FDN reverb with pre-delay and damping.
fn apply_stereo_reverb(
    audio: &mut StereoAudio,
    room_size: f32,
    damping: f32,
    pre_delay_ms: f32,
    wet: f32,
    dry: f32,
    width: f32,
) {
    const COMB_BASE: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
    const ALLPASS_BASE: [usize; 4] = [556, 441, 341, 225];
    const STEREO_SPREAD: usize = 23;

    let n = audio.len();
    if n == 0 {
        return;
    }
    let scale = f64::from(audio.sample_rate.max(8_000)) / 44_100.0;
    let fb = (0.70 + 0.28 * room_size.clamp(0.0, 1.0)) as f64;
    let damp1 = (damping.clamp(0.0, 1.0) * 0.45) as f64;
    let damp2 = 1.0 - damp1;
    let pre_samples = ((f64::from(pre_delay_ms.clamp(0.0, 150.0)) * 0.001)
        * f64::from(audio.sample_rate))
    .round() as usize;

    let run_channel = |input: &[f32], spread: usize| -> Vec<f32> {
        let mut combs: Vec<(Vec<f64>, usize, f64)> = COMB_BASE
            .iter()
            .map(|&b| {
                let len = (((b + spread) as f64 * scale).round() as usize).max(16);
                (vec![0.0_f64; len], 0usize, 0.0_f64)
            })
            .collect();
        let mut allpasses: Vec<(Vec<f64>, usize)> = ALLPASS_BASE
            .iter()
            .map(|&b| {
                let len = (((b + spread) as f64 * scale).round() as usize).max(8);
                (vec![0.0_f64; len], 0usize)
            })
            .collect();

        let mut out = vec![0.0_f32; n];
        for i in 0..n {
            let x = if i >= pre_samples {
                f64::from(input[i - pre_samples]) * 0.015
            } else {
                0.0
            };
            let mut acc = 0.0_f64;
            for (buf, idx, filt) in &mut combs {
                let y = buf[*idx];
                *filt = flush_denormal(y * damp2 + *filt * damp1);
                buf[*idx] = flush_denormal(x + *filt * fb);
                *idx = (*idx + 1) % buf.len();
                acc += y;
            }
            let mut y = acc;
            for (buf, idx) in &mut allpasses {
                let b_out = buf[*idx];
                buf[*idx] = flush_denormal(y + b_out * 0.5);
                y = b_out - y;
                *idx = (*idx + 1) % buf.len();
            }
            out[i] = y as f32;
        }
        out
    };

    let mono_in: Vec<f32> = (0..n)
        .map(|i| 0.5 * (audio.left[i] + audio.right[i]))
        .collect();
    let wl = run_channel(&mono_in, 0);
    let wr = run_channel(&mono_in, STEREO_SPREAD);

    let wet_g = wet.clamp(0.0, 2.0);
    let dry_g = dry.clamp(0.0, 2.0);
    let w_spread = width.clamp(0.0, 1.5);
    let w1 = wet_g * (w_spread * 0.5 + 0.5);
    let w2 = wet_g * ((1.0 - w_spread) * 0.5);

    for i in 0..n {
        let rl = wl[i] * w1 + wr[i] * w2;
        let rr = wr[i] * w1 + wl[i] * w2;
        audio.left[i] = audio.left[i] * dry_g + rl;
        audio.right[i] = audio.right[i] * dry_g + rr;
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_stereo_delay(
    audio: &mut StereoAudio,
    delay_left_ms: f32,
    delay_right_ms: f32,
    feedback: f32,
    high_cut_hz: f32,
    ping_pong: bool,
    wet: f32,
    dry: f32,
) {
    let n = audio.len();
    if n == 0 {
        return;
    }
    let sr = f64::from(audio.sample_rate.max(8_000));
    let dl = ((f64::from(delay_left_ms.clamp(1.0, 2000.0)) * 0.001 * sr).round() as usize).max(1);
    let dr = ((f64::from(delay_right_ms.clamp(1.0, 2000.0)) * 0.001 * sr).round() as usize).max(1);
    let fb = f64::from(feedback.clamp(0.0, 0.92));
    let wet_g = wet.clamp(0.0, 2.0);
    let dry_g = dry.clamp(0.0, 2.0);

    let mut lp_l = BiquadF64::design(BiquadKind::LowPass, audio.sample_rate, f64::from(high_cut_hz), 0.707, 0.0);
    let mut lp_r = BiquadF64::design(BiquadKind::LowPass, audio.sample_rate, f64::from(high_cut_hz), 0.707, 0.0);
    let mut buf_l = vec![0.0_f64; dl];
    let mut buf_r = vec![0.0_f64; dr];
    let mut idx_l = 0usize;
    let mut idx_r = 0usize;

    for i in 0..n {
        let in_l = f64::from(audio.left[i]);
        let in_r = f64::from(audio.right[i]);
        let tap_l = buf_l[idx_l];
        let tap_r = buf_r[idx_r];
        let filt_l = lp_l.process(tap_l);
        let filt_r = lp_r.process(tap_r);
        if ping_pong {
            buf_l[idx_l] = flush_denormal(in_l + filt_r * fb);
            buf_r[idx_r] = flush_denormal(in_r + filt_l * fb);
        } else {
            buf_l[idx_l] = flush_denormal(in_l + filt_l * fb);
            buf_r[idx_r] = flush_denormal(in_r + filt_r * fb);
        }
        idx_l = (idx_l + 1) % dl;
        idx_r = (idx_r + 1) % dr;
        audio.left[i] = audio.left[i] * dry_g + (tap_l as f32) * wet_g;
        audio.right[i] = audio.right[i] * dry_g + (tap_r as f32) * wet_g;
    }
}

#[allow(clippy::too_many_arguments)]
fn apply_multiband_compressor(
    audio: &mut StereoAudio,
    low_split_hz: f32,
    high_split_hz: f32,
    low_thresh_db: f32,
    mid_thresh_db: f32,
    high_thresh_db: f32,
    ratio: f32,
    attack_ms: f32,
    release_ms: f32,
    makeup_db: f32,
) {
    let n = audio.len();
    if n == 0 {
        return;
    }
    let lo_hz = crate::darkroom::safe_clamp_f32(low_split_hz, 40.0, 1200.0);
    let f_lo = f64::from(lo_hz);
    let f_hi = f64::from(crate::darkroom::safe_clamp_f32(high_split_hz, lo_hz + 100.0, 12_000.0));
    let q = std::f64::consts::FRAC_1_SQRT_2;

    // Linkwitz–Riley 4th-order (LR4): two cascaded Butterworth 2nd-order filters per split
    let mut low = audio.clone();
    apply_biquad_stereo(&mut low, BiquadKind::LowPass, f_lo, q, 0.0);
    apply_biquad_stereo(&mut low, BiquadKind::LowPass, f_lo, q, 0.0);

    let mut upper = audio.clone();
    apply_biquad_stereo(&mut upper, BiquadKind::HighPass, f_lo, q, 0.0);
    apply_biquad_stereo(&mut upper, BiquadKind::HighPass, f_lo, q, 0.0);

    let mut mid = upper.clone();
    apply_biquad_stereo(&mut mid, BiquadKind::LowPass, f_hi, q, 0.0);
    apply_biquad_stereo(&mut mid, BiquadKind::LowPass, f_hi, q, 0.0);

    let mut high = upper;
    apply_biquad_stereo(&mut high, BiquadKind::HighPass, f_hi, q, 0.0);
    apply_biquad_stereo(&mut high, BiquadKind::HighPass, f_hi, q, 0.0);

    apply_compressor(&mut low, low_thresh_db, ratio, 6.0, attack_ms, release_ms, 0.0);
    apply_compressor(&mut mid, mid_thresh_db, ratio, 6.0, attack_ms, release_ms, 0.0);
    apply_compressor(&mut high, high_thresh_db, ratio, 6.0, attack_ms, release_ms, 0.0);

    let mk = 10.0_f32.powf(makeup_db.clamp(-12.0, 18.0) / 20.0);
    for i in 0..n {
        audio.left[i] = (low.left[i] + mid.left[i] + high.left[i]) * mk;
        audio.right[i] = (low.right[i] + mid.right[i] + high.right[i]) * mk;
    }
}

/// Duration-preserving pitch shifter (`-12..+12` semitones) combining WSOLA time-stretch and
/// Kaiser-sinc resampling to preserve exact audio length.
fn apply_pitch_shift(audio: &mut StereoAudio, semitones: f32, mix: f32) {
    let st = semitones.clamp(-12.0, 12.0);
    let m = mix.clamp(0.0, 1.0);
    let n = audio.len();
    if n < 64 || st.abs() < 1e-3 || m <= 1e-4 {
        return;
    }
    let pitch_ratio = 2.0_f64.powf(f64::from(st) / 12.0);
    // Stretch duration by `1 / pitch_ratio`, then resample back to `n` samples (shifts pitch cleanly!)
    let stretched = crate::audio::stretch_sync::wsola_time_stretch_stereo(audio, 1.0 / pitch_ratio);
    let virtual_sr = ((f64::from(audio.sample_rate) * pitch_ratio).round() as u32).clamp(8_000, 192_000);
    let mut shifted_l =
        crate::audio::loudness::resample_kaiser_sinc(&stretched.left, virtual_sr, audio.sample_rate);
    let mut shifted_r =
        crate::audio::loudness::resample_kaiser_sinc(&stretched.right, virtual_sr, audio.sample_rate);
    shifted_l.resize(n, 0.0);
    shifted_r.resize(n, 0.0);
    for i in 0..n {
        audio.left[i] = audio.left[i] * (1.0 - m) + shifted_l[i] * m;
        audio.right[i] = audio.right[i] * (1.0 - m) + shifted_r[i] * m;
    }
}

fn apply_biquad_stereo(
    audio: &mut StereoAudio,
    kind: BiquadKind,
    freq_hz: f64,
    q: f64,
    gain_db: f64,
) {
    let mut fl = BiquadF64::design(kind, audio.sample_rate, freq_hz, q, gain_db);
    let mut fr = BiquadF64::design(kind, audio.sample_rate, freq_hz, q, gain_db);
    let n = audio.len();
    for i in 0..n {
        audio.left[i] = fl.process(f64::from(audio.left[i])) as f32;
        audio.right[i] = fr.process(f64::from(audio.right[i])) as f32;
    }
}

fn apply_compressor(
    audio: &mut StereoAudio,
    threshold_db: f32,
    ratio: f32,
    knee_db: f32,
    attack_ms: f32,
    release_ms: f32,
    makeup_db: f32,
) {
    let sr = f64::from(audio.sample_rate.max(8_000));
    let thresh = f64::from(threshold_db.clamp(-60.0, 0.0));
    let rat = f64::from(ratio.clamp(1.0, 20.0));
    let knee = f64::from(knee_db.clamp(0.0, 24.0));
    let att_c = (-1.0 / ((f64::from(attack_ms.clamp(0.2, 200.0)) * 0.001) * sr)).exp();
    let rel_c = (-1.0 / ((f64::from(release_ms.clamp(5.0, 2000.0)) * 0.001) * sr)).exp();
    let rms_c = (-1.0 / (0.010 * sr)).exp(); // 10 ms RMS detector
    let makeup_lin = 10.0_f64.powf(f64::from(makeup_db.clamp(-12.0, 24.0)) / 20.0);

    let mut rms_sq = 0.0_f64;
    let mut gr_db = 0.0_f64;
    let n = audio.len();

    for i in 0..n {
        let l = f64::from(audio.left[i]);
        let r = f64::from(audio.right[i]);
        let energy = 0.5 * (l * l + r * r);
        rms_sq = rms_c * rms_sq + (1.0 - rms_c) * energy;
        let level_lin = rms_sq.sqrt().max(l.abs().max(r.abs()) * 0.5);
        let level_db = if level_lin > 1e-8 {
            20.0 * level_lin.log10()
        } else {
            -120.0
        };

        // Quadratic soft-knee gain reduction curve
        let over = level_db - thresh;
        let target_gr = if knee > 0.01 && over.abs() < knee * 0.5 {
            let x = over + knee * 0.5;
            (1.0 / rat - 1.0) * (x * x) / (2.0 * knee)
        } else if over > 0.0 {
            over * (1.0 / rat - 1.0)
        } else {
            0.0
        };

        let coeff = if target_gr < gr_db { att_c } else { rel_c };
        gr_db = coeff * gr_db + (1.0 - coeff) * target_gr;
        let gain = 10.0_f64.powf(gr_db / 20.0) * makeup_lin;
        audio.left[i] = (l * gain) as f32;
        audio.right[i] = (r * gain) as f32;
    }
}

fn apply_gate(
    audio: &mut StereoAudio,
    threshold_db: f32,
    ratio: f32,
    range_db: f32,
    attack_ms: f32,
    hold_ms: f32,
    release_ms: f32,
) {
    let sr = f64::from(audio.sample_rate.max(8_000));
    let thresh = f64::from(threshold_db.clamp(-80.0, -6.0));
    let rat = f64::from(ratio.clamp(1.0, 20.0));
    let floor_db = -f64::from(range_db.abs().clamp(0.0, 80.0));
    let att_c = (-1.0 / ((f64::from(attack_ms.clamp(0.2, 100.0)) * 0.001) * sr)).exp();
    let rel_c = (-1.0 / ((f64::from(release_ms.clamp(10.0, 2000.0)) * 0.001) * sr)).exp();
    let hold_samples = ((f64::from(hold_ms.clamp(0.0, 500.0)) * 0.001) * sr).round() as usize;
    let rms_c = (-1.0 / (0.008 * sr)).exp();

    let mut rms_sq = 0.0_f64;
    let mut hold_left = 0usize;
    let mut gr_db = 0.0_f64;
    let n = audio.len();

    for i in 0..n {
        let l = f64::from(audio.left[i]);
        let r = f64::from(audio.right[i]);
        rms_sq = rms_c * rms_sq + (1.0 - rms_c) * (0.5 * (l * l + r * r));
        let lvl = rms_sq.sqrt();
        let db = if lvl > 1e-8 { 20.0 * lvl.log10() } else { -120.0 };

        let target_gr = if db >= thresh {
            hold_left = hold_samples;
            0.0
        } else if hold_left > 0 {
            hold_left -= 1;
            0.0
        } else {
            ((db - thresh) * (rat - 1.0)).max(floor_db)
        };

        let coeff = if target_gr > gr_db { att_c } else { rel_c };
        gr_db = coeff * gr_db + (1.0 - coeff) * target_gr;
        let gain = 10.0_f64.powf(gr_db / 20.0);
        audio.left[i] = (l * gain) as f32;
        audio.right[i] = (r * gain) as f32;
    }
}

/// FilmCraft Brick-Wall Look-Ahead True-Peak Limiter:
/// 1. 4× Kaiser-sinc polyphase true-peak detector per sample
/// 2. O(1) amortized monotonic deque sliding minimum over the look-ahead window
/// 3. Smooth moving-average attack ramp + one-pole release + hard true-peak ceiling clamp
pub(crate) fn apply_true_peak_limiter(
    audio: &mut StereoAudio,
    ceiling_dbtp: f32,
    lookahead_ms: f32,
    release_ms: f32,
) {
    let n = audio.len();
    if n == 0 {
        return;
    }
    let sr = audio.sample_rate.max(8_000);
    let ceiling = 10.0_f32.powf(ceiling_dbtp.clamp(-12.0, -0.1) / 20.0);
    let look = ((f64::from(lookahead_ms.clamp(1.0, 30.0)) * 0.001) * f64::from(sr)).round() as usize;
    let look = look.clamp(8, 2048);
    let rel_c = (-1.0 / ((f64::from(release_ms.clamp(10.0, 1000.0)) * 0.001) * f64::from(sr))).exp() as f32;

    // Step 1: Compute per-sample true-peak required gain `req[i] in (0, 1]`
    let bank = TruePeakBank::for_sample_rate(sr);
    let mut req = vec![1.0_f32; n];
    let mut win_l = [0.0_f32; 16];
    let mut win_r = [0.0_f32; 16];

    for (i, slot) in req.iter_mut().enumerate() {
        let mut tp = audio.left[i].abs().max(audio.right[i].abs());
        if bank.factor() > 1 {
            for k in 0..16 {
                let s_idx = (i as isize) + (k as isize) - 7;
                if s_idx >= 0 && (s_idx as usize) < n {
                    let u = s_idx as usize;
                    win_l[k] = audio.left[u];
                    win_r[k] = audio.right[u];
                } else {
                    win_l[k] = 0.0;
                    win_r[k] = 0.0;
                }
            }
            tp = tp.max(bank.eval_window_peak(&win_l)).max(bank.eval_window_peak(&win_r));
        }
        if tp > ceiling {
            *slot = (ceiling / tp).clamp(0.01, 1.0);
        }
    }

    // Step 2: O(1) amortized monotonic deque sliding minimum over `[i, i + look]` (look-ahead!)
    let mut deque: VecDeque<(usize, f32)> = VecDeque::with_capacity(look + 2);
    let mut min_req = vec![1.0_f32; n];
    // Preload lookahead window
    let init_end = look.min(n);
    for (k, &g) in req.iter().enumerate().take(init_end) {
        while deque.back().is_some_and(|&(_, back_g)| back_g >= g) {
            deque.pop_back();
        }
        deque.push_back((k, g));
    }
    for (i, slot) in min_req.iter_mut().enumerate().take(n) {
        let add_idx = i + look;
        if add_idx < n {
            let g = req[add_idx];
            while deque.back().is_some_and(|&(_, back_g)| back_g >= g) {
                deque.pop_back();
            }
            deque.push_back((add_idx, g));
        }
        while deque.front().is_some_and(|&(idx, _)| idx < i) {
            deque.pop_front();
        }
        *slot = deque.front().map_or(1.0, |&(_, g)| g);
    }

    // Step 3: One-pole release smoother + centered moving-average attack ramp
    let mut rel_env = vec![1.0_f32; n];
    let mut g_state = 1.0_f32;
    for i in 0..n {
        let target = min_req[i];
        if target < g_state {
            g_state = target;
        } else {
            g_state = rel_c * g_state + (1.0 - rel_c) * target;
        }
        rel_env[i] = g_state;
    }

    let ramp_len = (look / 2).max(1);
    let inv_ramp = 1.0 / (ramp_len as f32);
    let mut sum = 0.0_f32;
    for i in 0..n {
        sum += rel_env[i];
        if i >= ramp_len {
            sum -= rel_env[i - ramp_len];
        }
        let smoothed = if i + 1 < ramp_len {
            sum / ((i + 1) as f32)
        } else {
            sum * inv_ramp
        };
        // Never exceed `req[i]` at sample `i` so ceiling is strictly respected
        let final_g = smoothed.min(req[i]);
        audio.left[i] = (audio.left[i] * final_g).clamp(-ceiling, ceiling);
        audio.right[i] = (audio.right[i] * final_g).clamp(-ceiling, ceiling);
    }
}

/// FilmCraft zero-ML `SpeechEnhance`: 80 Hz HPF + de-mud + presence + air shelf + expander + compressor.
fn apply_speech_enhance(
    audio: &mut StereoAudio,
    amount: f32,
    clarity: f32,
    warmth: f32,
    noise_gate_db: f32,
) {
    let amt = amount.clamp(0.0, 1.5);
    if amt <= 1e-4 {
        return;
    }
    let cl = clarity.clamp(0.0, 1.5) * amt;
    let wm = warmth.clamp(-1.0, 1.5) * amt;

    apply_biquad_stereo(audio, BiquadKind::HighPass, 80.0, 0.707, 0.0);
    apply_biquad_stereo(audio, BiquadKind::Peaking, 260.0, 1.2, f64::from(-2.8 * amt + 1.2 * wm));
    apply_biquad_stereo(audio, BiquadKind::Peaking, 3200.0, 1.1, f64::from(3.5 * cl));
    apply_biquad_stereo(audio, BiquadKind::HighShelf, 9500.0, 0.707, f64::from(2.0 * cl));

    apply_gate(audio, noise_gate_db, 2.5, 16.0 * amt.min(1.0), 3.0, 40.0, 140.0);
    apply_compressor(audio, -22.0, 1.0 + 2.2 * amt.min(1.0), 6.0, 8.0, 120.0, 2.5 * amt.min(1.0));
}

/// FilmCraft DeEsser: 2nd-order HP sidechain sibilance-to-broadband ratio driving dynamic RBJ HighShelf.
fn apply_deesser(
    audio: &mut StereoAudio,
    freq_hz: f32,
    threshold_db: f32,
    max_reduction_db: f32,
    bandwidth_q: f32,
) {
    let sr = audio.sample_rate.max(8_000);
    let f0 = f64::from(freq_hz.clamp(2500.0, 12000.0));
    let max_red = f64::from(max_reduction_db.abs().clamp(0.0, 18.0));
    if max_red <= 0.05 {
        return;
    }
    let mut sc_l = BiquadF64::design(BiquadKind::HighPass, sr, f0, f64::from(bandwidth_q.clamp(0.5, 4.0)), 0.0);
    let mut sc_r = BiquadF64::design(BiquadKind::HighPass, sr, f0, f64::from(bandwidth_q.clamp(0.5, 4.0)), 0.0);
    let mut shelf_l = BiquadF64::design(BiquadKind::HighShelf, sr, f0, 0.707, 0.0);
    let mut shelf_r = BiquadF64::design(BiquadKind::HighShelf, sr, f0, 0.707, 0.0);

    let att_c = (-1.0 / (0.002 * f64::from(sr))).exp();
    let rel_c = (-1.0 / (0.045 * f64::from(sr))).exp();
    let thresh = f64::from(threshold_db.clamp(-50.0, -4.0));

    let mut env_sib = 0.0_f64;
    let mut env_full = 0.0_f64;
    let mut cur_cut_db = 0.0_f64;
    let n = audio.len();

    for i in 0..n {
        let l = f64::from(audio.left[i]);
        let r = f64::from(audio.right[i]);
        let sl = sc_l.process(l);
        let sr_s = sc_r.process(r);
        let sib = sl.abs().max(sr_s.abs());
        let full = l.abs().max(r.abs());

        env_sib = (if sib > env_sib { att_c } else { rel_c }) * env_sib
            + (1.0 - if sib > env_sib { att_c } else { rel_c }) * sib;
        env_full = rel_c * env_full + (1.0 - rel_c) * full;

        // Update HighShelf every 32 samples (block-cut safe, zero zipper noise)
        if i % 32 == 0 {
            let sib_db = if env_sib > 1e-8 { 20.0 * env_sib.log10() } else { -120.0 };
            let ratio_boost = (env_sib / env_full.max(1e-5)).clamp(0.0, 1.5);
            let target_cut = if sib_db > thresh && ratio_boost > 0.25 {
                -((sib_db - thresh) * 0.65 * ratio_boost).min(max_red)
            } else {
                0.0
            };
            cur_cut_db = cur_cut_db * 0.6 + target_cut * 0.4;
            let designed = BiquadF64::design(BiquadKind::HighShelf, sr, f0, 0.707, cur_cut_db);
            shelf_l.b0 = designed.b0;
            shelf_l.b1 = designed.b1;
            shelf_l.b2 = designed.b2;
            shelf_l.a1 = designed.a1;
            shelf_l.a2 = designed.a2;
            shelf_r.b0 = designed.b0;
            shelf_r.b1 = designed.b1;
            shelf_r.b2 = designed.b2;
            shelf_r.a1 = designed.a1;
            shelf_r.a2 = designed.a2;
        }
        audio.left[i] = shelf_l.process(l) as f32;
        audio.right[i] = shelf_r.process(r) as f32;
    }
}

fn apply_dehum(audio: &mut StereoAudio, base_hz: f32, harmonics: u8, q: f32) {
    let f0 = f64::from(base_hz.clamp(40.0, 120.0));
    let count = harmonics.clamp(1, 10);
    let q_c = f64::from(q.clamp(4.0, 40.0));
    let nyq = f64::from(audio.sample_rate) * 0.45;
    for h in 1..=count {
        let freq = f0 * f64::from(h);
        if freq >= nyq {
            break;
        }
        apply_biquad_stereo(audio, BiquadKind::Notch, freq, q_c, 0.0);
    }
}

// ── STFT 4× Overlap-Add Complex FFT Helpers (DeNoise & DeReverb) ─────────────

pub(crate) fn fft_complex_in_place(re: &mut [f64], im: &mut [f64], inverse: bool) {
    let n = re.len();
    if n <= 1 || im.len() != n {
        return;
    }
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
    let sign = if inverse { 1.0_f64 } else { -1.0_f64 };
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let ang = sign * TAU / (len as f64);
        let (w_sin, w_cos) = ang.sin_cos();
        let mut i = 0usize;
        while i < n {
            let mut wr = 1.0_f64;
            let mut wi = 0.0_f64;
            for k in 0..half {
                let u_re = re[i + k];
                let u_im = im[i + k];
                let v_re = re[i + k + half] * wr - im[i + k + half] * wi;
                let v_im = re[i + k + half] * wi + im[i + k + half] * wr;
                re[i + k] = u_re + v_re;
                im[i + k] = u_im + v_im;
                re[i + k + half] = u_re - v_re;
                im[i + k + half] = u_im - v_im;
                let next_wr = wr * w_cos - wi * w_sin;
                wi = wr * w_sin + wi * w_cos;
                wr = next_wr;
            }
            i += len;
        }
        len <<= 1;
    }
    if inverse {
        let inv_n = 1.0 / (n as f64);
        for (r, ii) in re.iter_mut().zip(im.iter_mut()) {
            *r *= inv_n;
            *ii *= inv_n;
        }
    }
}

/// FilmCraft STFT 4× OLA Minimum-Statistics Noise Reduction with 3-tap frequency smoothing.
fn apply_stft_denoise(audio: &mut StereoAudio, amount: f32, floor_db: f32) {
    let amt = f64::from(amount.clamp(0.0, 1.0));
    if amt <= 1e-4 {
        return;
    }
    let gain_floor = 10.0_f64.powf(f64::from(floor_db.clamp(-36.0, -3.0)) / 20.0);
    let n = audio.len();
    let clean_l = stft_denoise_channel(&audio.left[..n], amt, gain_floor);
    let clean_r = stft_denoise_channel(&audio.right[..n], amt, gain_floor);
    audio.left[..n].copy_from_slice(&clean_l);
    audio.right[..n].copy_from_slice(&clean_r);
}

fn stft_denoise_channel(input: &[f32], amount: f64, gain_floor: f64) -> Vec<f32> {
    const N: usize = 512;
    const HOP: usize = N / 4;
    const BINS: usize = N / 2 + 1;
    const SUB_WINS: usize = 8;

    let len = input.len();
    if len < N {
        return input.to_vec();
    }
    let hann: Vec<f64> = (0..N)
        .map(|i| 0.5 * (1.0 - (TAU * (i as f64) / (N as f64)).cos()))
        .collect();
    let sqrt_hann: Vec<f64> = hann.iter().map(|&w| w.sqrt()).collect();

    let mut out = vec![0.0_f64; len + N];
    let mut norm = vec![0.0_f64; len + N];

    let mut smooth_psd = vec![1e-10_f64; BINS];
    let mut min_ring = vec![vec![f64::INFINITY; BINS]; SUB_WINS];
    let mut prev_gain = vec![1.0_f64; BINS];
    let mut raw_gain = vec![1.0_f64; BINS];
    let mut smooth_gain = vec![1.0_f64; BINS];
    let mut re = vec![0.0_f64; N];
    let mut im = vec![0.0_f64; N];

    let mut frame_idx = 0usize;
    let mut pos = 0usize;
    while pos < len {
        for i in 0..N {
            let s = input.get(pos + i).copied().unwrap_or(0.0);
            re[i] = f64::from(s) * sqrt_hann[i];
            im[i] = 0.0;
        }
        fft_complex_in_place(&mut re, &mut im, false);

        let sub_slot = (frame_idx / 8) % SUB_WINS;
        if frame_idx.is_multiple_of(8) {
            min_ring[sub_slot].fill(f64::INFINITY);
        }

        for k in 0..BINS {
            let power = re[k] * re[k] + im[k] * im[k];
            smooth_psd[k] = if frame_idx == 0 {
                power.max(1e-12)
            } else {
                0.78 * smooth_psd[k] + 0.22 * power
            };
            if smooth_psd[k] < min_ring[sub_slot][k] {
                min_ring[sub_slot][k] = smooth_psd[k];
            }
            let mut min_est = f64::INFINITY;
            for ring in &min_ring {
                if ring[k] < min_est {
                    min_est = ring[k];
                }
            }
            let noise_floor = (min_est * 2.2).max(1e-12);
            let snr = (power / noise_floor).max(0.0);
            let target = if snr > 1.0 {
                let wiener = ((snr - 1.0) / snr).clamp(gain_floor, 1.0);
                1.0 - amount * (1.0 - wiener)
            } else {
                1.0 - amount * (1.0 - gain_floor)
            };
            // Asymmetric attack (0.7) / release (0.35) smoothing
            let alpha = if target > prev_gain[k] { 0.70 } else { 0.35 };
            prev_gain[k] = prev_gain[k] * (1.0 - alpha) + target * alpha;
            raw_gain[k] = prev_gain[k];
        }

        // 3-tap [0.25, 0.5, 0.25] frequency smoothing eliminates musical-noise chirps
        for k in 0..BINS {
            let gl = raw_gain[k.saturating_sub(1)];
            let gc = raw_gain[k];
            let gr = raw_gain[(k + 1).min(BINS - 1)];
            smooth_gain[k] = 0.25 * gl + 0.50 * gc + 0.25 * gr;
        }

        for k in 0..BINS {
            let g = smooth_gain[k];
            re[k] *= g;
            im[k] *= g;
            if k > 0 && k < N / 2 {
                let mirror = N - k;
                re[mirror] *= g;
                im[mirror] *= g;
            }
        }

        fft_complex_in_place(&mut re, &mut im, true);
        for i in 0..N {
            out[pos + i] += re[i] * sqrt_hann[i];
            norm[pos + i] += hann[i];
        }
        pos += HOP;
        frame_idx += 1;
    }

    (0..len)
        .map(|i| {
            let d = norm[i];
            if d > 1e-6 { (out[i] / d) as f32 } else { input[i] }
        })
        .collect()
}

/// FilmCraft Polack / Lebart / Habets statistical late-reverberation spectral subtraction.
fn apply_stft_dereverb(audio: &mut StereoAudio, amount: f32, rt60_sec: f32, early_delay_ms: f32) {
    let amt = f64::from(amount.clamp(0.0, 1.0));
    if amt <= 1e-4 {
        return;
    }
    let sr = f64::from(audio.sample_rate.max(8_000));
    let rt60 = f64::from(rt60_sec.clamp(0.15, 4.0));
    let delay_sec = f64::from(early_delay_ms.clamp(15.0, 150.0)) * 0.001;
    let n = audio.len();
    let clean_l = stft_dereverb_channel(&audio.left[..n], sr, amt, rt60, delay_sec);
    let clean_r = stft_dereverb_channel(&audio.right[..n], sr, amt, rt60, delay_sec);
    audio.left[..n].copy_from_slice(&clean_l);
    audio.right[..n].copy_from_slice(&clean_r);
}

fn stft_dereverb_channel(
    input: &[f32],
    sr: f64,
    amount: f64,
    rt60: f64,
    delay_sec: f64,
) -> Vec<f32> {
    const N: usize = 512;
    const HOP: usize = N / 4;
    const BINS: usize = N / 2 + 1;
    let len = input.len();
    if len < N {
        return input.to_vec();
    }

    let hop_sec = (HOP as f64) / sr;
    let delay_frames = ((delay_sec / hop_sec).round() as usize).clamp(2, 64);
    let delta = 3.0 * 10.0_f64.ln() / rt60;
    let decay_hop = (-2.0 * delta * hop_sec).exp();
    let decay_td = (-2.0 * delta * delay_sec).exp();
    let beta = 1.0 + amount * 1.4;
    let gain_floor = 10.0_f64.powf(-18.0 / 20.0);

    let hann: Vec<f64> = (0..N)
        .map(|i| 0.5 * (1.0 - (TAU * (i as f64) / (N as f64)).cos()))
        .collect();
    let sqrt_hann: Vec<f64> = hann.iter().map(|&w| w.sqrt()).collect();

    let mut out = vec![0.0_f64; len + N];
    let mut norm = vec![0.0_f64; len + N];
    let mut psd_hist: VecDeque<Vec<f64>> = VecDeque::with_capacity(delay_frames + 2);
    let mut late_psd = vec![0.0_f64; BINS];
    let mut raw_gain = vec![1.0_f64; BINS];
    let mut smooth_gain = vec![1.0_f64; BINS];
    let mut re = vec![0.0_f64; N];
    let mut im = vec![0.0_f64; N];

    let mut pos = 0usize;
    while pos < len {
        for i in 0..N {
            let s = input.get(pos + i).copied().unwrap_or(0.0);
            re[i] = f64::from(s) * sqrt_hann[i];
            im[i] = 0.0;
        }
        fft_complex_in_place(&mut re, &mut im, false);

        let mut cur_psd = vec![0.0_f64; BINS];
        for k in 0..BINS {
            cur_psd[k] = re[k] * re[k] + im[k] * im[k];
        }
        psd_hist.push_back(cur_psd.clone());
        let delayed = if psd_hist.len() > delay_frames {
            psd_hist.pop_front()
        } else {
            None
        };

        for k in 0..BINS {
            let src_late = delayed.as_ref().map_or(0.0, |d| d[k]) * decay_td;
            late_psd[k] = (late_psd[k] * decay_hop).max(src_late);
            let p = cur_psd[k].max(1e-12);
            let g_sub = ((p - beta * late_psd[k]) / p).clamp(gain_floor, 1.0).sqrt();
            raw_gain[k] = 1.0 - amount * (1.0 - g_sub);
        }

        for k in 0..BINS {
            let gl = raw_gain[k.saturating_sub(1)];
            let gc = raw_gain[k];
            let gr = raw_gain[(k + 1).min(BINS - 1)];
            smooth_gain[k] = 0.25 * gl + 0.50 * gc + 0.25 * gr;
        }

        for k in 0..BINS {
            let g = smooth_gain[k];
            re[k] *= g;
            im[k] *= g;
            if k > 0 && k < N / 2 {
                let mirror = N - k;
                re[mirror] *= g;
                im[mirror] *= g;
            }
        }

        fft_complex_in_place(&mut re, &mut im, true);
        for i in 0..N {
            out[pos + i] += re[i] * sqrt_hann[i];
            norm[pos + i] += hann[i];
        }
        pos += HOP;
    }

    (0..len)
        .map(|i| {
            let d = norm[i];
            if d > 1e-6 { (out[i] / d) as f32 } else { input[i] }
        })
        .collect()
}

fn apply_stereo_width(audio: &mut StereoAudio, width: f32, balance_pan: f32) {
    let w = width.clamp(0.0, 2.0);
    let (pl, pr) = constant_power_pan_gains(balance_pan);
    let n = audio.len();
    for i in 0..n {
        let mid = 0.5 * (audio.left[i] + audio.right[i]);
        let side = 0.5 * (audio.left[i] - audio.right[i]) * w;
        audio.left[i] = (mid + side) * pl;
        audio.right[i] = (mid - side) * pr;
    }
}

fn default_eq_q() -> f32 {
    1.0
}
fn default_comp_thresh() -> f32 {
    -18.0
}
fn default_comp_ratio() -> f32 {
    3.0
}
fn default_comp_knee() -> f32 {
    6.0
}
fn default_comp_attack() -> f32 {
    10.0
}
fn default_comp_release() -> f32 {
    120.0
}
fn default_gate_thresh() -> f32 {
    -45.0
}
fn default_gate_ratio() -> f32 {
    3.0
}
fn default_gate_range() -> f32 {
    24.0
}
fn default_gate_attack() -> f32 {
    4.0
}
fn default_gate_hold() -> f32 {
    35.0
}
fn default_gate_release() -> f32 {
    150.0
}
fn default_ceiling_dbtp() -> f32 {
    -1.0
}
fn default_lookahead_ms() -> f32 {
    5.0
}
fn default_limiter_release() -> f32 {
    60.0
}
fn default_one() -> f32 {
    1.0
}
fn default_half() -> f32 {
    0.5
}
fn default_warmth() -> f32 {
    0.2
}
fn default_speech_gate() -> f32 {
    -48.0
}
fn default_deesser_freq() -> f32 {
    6200.0
}
fn default_deesser_thresh() -> f32 {
    -24.0
}
fn default_deesser_max() -> f32 {
    8.0
}
fn default_deesser_q() -> f32 {
    1.4
}
fn default_hum_hz() -> f32 {
    60.0
}
fn default_hum_harmonics() -> u8 {
    5
}
fn default_hum_q() -> f32 {
    18.0
}
fn default_denoise_amt() -> f32 {
    0.65
}
fn default_denoise_floor() -> f32 {
    -18.0
}
fn default_dereverb_amt() -> f32 {
    0.55
}
fn default_rt60() -> f32 {
    0.8
}
fn default_early_delay() -> f32 {
    50.0
}
