//! FilmCraft-inspired WSOLA Pitch-Preserving Stereo Time-Stretch, Two-Stage GCC-PHAT-β
//! Sync-by-Waveform, and Multi-Band Radix-2 FFT Audio Reactivity (`SubBass|Bass|Mid|Treble`).
//!
//! Zero external crates, zero `.unwrap()`/`.expect()`.

use crate::audio::dsp_rack::fft_complex_in_place;
use crate::audio::loudness::{StereoAudio, resample_kaiser_sinc};
use crate::audio_dsp::{DecodedMonoAudio, fft_radix2_magnitudes};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

// ── WSOLA Pitch-Preserving Stereo Time-Stretch ───────────────────────────────

/// Stretches or compresses stereo audio playback speed (`0.25x..=4.0x`) while preserving vocal
/// & musical pitch using FilmCraft's WSOLA algorithm (15 ms hop / 30 ms sin² COLA grains,
/// ±8 ms search window down to 62 Hz fundamentals, coherent L/R alignment via mono sum).
pub fn wsola_time_stretch_stereo(input: &StereoAudio, speed: f64) -> StereoAudio {
    let spd = speed.clamp(0.25, 4.0);
    let in_len = input.len();
    if in_len < 64 || (spd - 1.0).abs() < 1e-3 {
        return input.clone();
    }

    let sr = f64::from(input.sample_rate.max(8_000));
    let hop_out = ((0.015 * sr).round() as usize).clamp(32, 2048);
    let grain_len = hop_out * 2; // 30 ms grain = exact 50% overlap COLA with sin² window
    let tol = ((0.008 * sr).round() as usize).clamp(16, hop_out);
    let out_len = ((in_len as f64) / spd).round().max(1.0) as usize;

    // Raised-cosine sin²(pi * i / grain_len) has exact unity COLA sum at 50% overlap!
    let window: Vec<f32> = (0..grain_len)
        .map(|i| {
            let s = (PI * (i as f64) / (grain_len as f64)).sin();
            (s * s) as f32
        })
        .collect();

    // Mono alignment reference so L/R remain strictly phase-coherent
    let mono: Vec<f32> = (0..in_len)
        .map(|i| 0.5 * (input.left[i] + input.right[i]))
        .collect();

    let mut out_l = vec![0.0_f32; out_len + grain_len];
    let mut out_r = vec![0.0_f32; out_len + grain_len];
    let mut out_w = vec![0.0_f32; out_len + grain_len];

    // Seed first grain at index 0
    let first_end = grain_len.min(in_len);
    for i in 0..first_end {
        let w = window[i];
        out_l[i] += input.left[i] * w;
        out_r[i] += input.right[i] * w;
        out_w[i] += w;
    }

    let mut prev_src_pos = 0usize;
    let mut out_pos = hop_out;

    while out_pos < out_len {
        let target_src = ((out_pos as f64) * spd).round() as isize;
        let nat_ref = prev_src_pos.saturating_add(hop_out);
        let best_src = if nat_ref + hop_out <= in_len {
            let min_s = (target_src - (tol as isize)).max(0) as usize;
            let max_s = (target_src + (tol as isize))
                .clamp(0, in_len.saturating_sub(grain_len) as isize) as usize;
            find_best_wsola_offset(&mono, nat_ref, min_s, max_s, hop_out)
        } else {
            target_src.clamp(0, in_len.saturating_sub(1) as isize) as usize
        };

        let avail = (in_len.saturating_sub(best_src)).min(grain_len);
        for i in 0..avail {
            let w = window[i];
            out_l[out_pos + i] += input.left[best_src + i] * w;
            out_r[out_pos + i] += input.right[best_src + i] * w;
            out_w[out_pos + i] += w;
        }
        prev_src_pos = best_src;
        out_pos += hop_out;
    }

    out_l.truncate(out_len);
    out_r.truncate(out_len);
    for i in 0..out_len {
        let w = out_w[i];
        if w > 1e-5 {
            out_l[i] /= w;
            out_r[i] /= w;
        }
    }

    StereoAudio {
        sample_rate: input.sample_rate,
        left: out_l,
        right: out_r,
    }
}

/// Coarse-then-fine normalized cross-correlation maximizing grain continuity.
fn find_best_wsola_offset(
    mono: &[f32],
    ref_start: usize,
    min_s: usize,
    max_s: usize,
    cmp_len: usize,
) -> usize {
    if min_s >= max_s || ref_start + cmp_len > mono.len() {
        return min_s.min(mono.len().saturating_sub(1));
    }
    let ref_slice = &mono[ref_start..ref_start + cmp_len];
    let mut ref_e = 0.0_f64;
    for &v in ref_slice {
        ref_e += f64::from(v) * f64::from(v);
    }
    if ref_e < 1e-8 {
        return (min_s + max_s) / 2;
    }

    let score = |cand: usize, stride: usize| -> f64 {
        if cand + cmp_len > mono.len() {
            return f64::NEG_INFINITY;
        }
        let mut dot = 0.0_f64;
        let mut ce = 0.0_f64;
        let mut i = 0usize;
        while i < cmp_len {
            let a = f64::from(ref_slice[i]);
            let b = f64::from(mono[cand + i]);
            dot += a * b;
            ce += b * b;
            i += stride;
        }
        if ce < 1e-10 {
            0.0
        } else {
            dot / ce.sqrt()
        }
    };

    // Coarse search (step 4)
    let mut best_c = min_s;
    let mut best_val = f64::NEG_INFINITY;
    let mut c = min_s;
    while c <= max_s {
        let s = score(c, 4);
        if s > best_val {
            best_val = s;
            best_c = c;
        }
        c += 4;
    }

    // Fine refinement (±4 around coarse best, step 1)
    let fine_lo = best_c.saturating_sub(4).max(min_s);
    let fine_hi = (best_c + 4).min(max_s);
    best_val = f64::NEG_INFINITY;
    for fc in fine_lo..=fine_hi {
        let s = score(fc, 1);
        if s > best_val {
            best_val = s;
            best_c = fc;
        }
    }
    best_c
}

// ── FilmCraft Two-Stage GCC-PHAT-β Sync-by-Waveform ──────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WaveformSyncResult {
    /// Positive offset means `target` should start `offset_sec` later to align with `reference`.
    pub offset_sec: f64,
    pub offset_samples: i64,
    /// Peak-to-RMS correlation strength (`> 6.0` indicates strong lock).
    pub confidence: f64,
    /// Ratio of best peak to strongest alternative peak >= 50 ms away (`> 1.5` unambiguous).
    pub distinctness: f64,
    /// True if the strongest correlation peak was negative (phase-inverted track).
    pub polarity_inverted: bool,
}

/// Aligns `target` to `reference` with FilmCraft's two-stage **GCC-PHAT-β** ($\beta = 0.75$):
/// 1. Coarse stage: Kaiser-sinc decimated to `<= 8 kHz`, FFT GCC-PHAT-β finding global lag, confidence & distinctness.
/// 2. Fine stage: full-rate cross-correlation on the loudest common window + parabolic sub-sample peak fit.
pub fn sync_audio_gcc_phat(reference: &StereoAudio, target: &StereoAudio) -> WaveformSyncResult {
    if reference.is_empty() || target.is_empty() {
        return WaveformSyncResult {
            offset_sec: 0.0,
            offset_samples: 0,
            confidence: 0.0,
            distinctness: 0.0,
            polarity_inverted: false,
        };
    }

    let ref_sr = reference.sample_rate.max(8_000);
    let ref_mono = reference.to_mono().samples;
    let tgt_mono_raw = target.to_mono().samples;
    let tgt_mono = if target.sample_rate == ref_sr {
        tgt_mono_raw
    } else {
        resample_kaiser_sinc(&tgt_mono_raw, target.sample_rate, ref_sr)
    };

    // Stage 1: Coarse GCC-PHAT-β at <= 8 kHz
    let coarse_sr = ref_sr.min(8_000);
    let ref_c = if ref_sr > coarse_sr {
        resample_kaiser_sinc(&ref_mono, ref_sr, coarse_sr)
    } else {
        ref_mono.clone()
    };
    let tgt_c = if ref_sr > coarse_sr {
        resample_kaiser_sinc(&tgt_mono, ref_sr, coarse_sr)
    } else {
        tgt_mono.clone()
    };

    // Cap coarse window at 65,536 samples (~8.2s at 8 kHz) for instant bounded latency
    let max_c = 32_768usize;
    let rc_len = ref_c.len().min(max_c);
    let tc_len = tgt_c.len().min(max_c);
    let n_fft = (rc_len + tc_len).next_power_of_two().clamp(256, 65_536);

    let (coarse_lag_f, confidence, distinctness, inverted) =
        gcc_phat_beta_fft(&ref_c[..rc_len], &tgt_c[..tc_len], n_fft, coarse_sr, 0.75);
    let coarse_offset_sec = coarse_lag_f / f64::from(coarse_sr);

    // Stage 2: Fine full-rate refinement within ±25 ms around coarse lag
    let coarse_full = (coarse_offset_sec * f64::from(ref_sr)).round() as isize;
    let fine_radius = ((0.025 * f64::from(ref_sr)).round() as isize).clamp(8, 2048);
    let win_len = ref_mono.len().min(tgt_mono.len()).min(131_072);

    // Choose loudest anchor region in `ref_mono` if longer than `win_len`
    let ref_start = if ref_mono.len() > win_len {
        let mut best_s = 0usize;
        let mut best_e = -1.0_f64;
        let step = (win_len / 4).max(256);
        let mut s = 0usize;
        while s + win_len <= ref_mono.len() {
            let e: f64 = ref_mono[s..s + win_len]
                .iter()
                .step_by(8)
                .map(|&v| f64::from(v) * f64::from(v))
                .sum();
            if e > best_e {
                best_e = e;
                best_s = s;
            }
            s += step;
        }
        best_s
    } else {
        0
    };

    let sign = if inverted { -1.0_f64 } else { 1.0_f64 };
    let eval_lag = |lag: isize| -> f64 {
        let mut acc = 0.0_f64;
        let mut cnt = 0usize;
        let t_base = (ref_start as isize) - lag;
        let step = if win_len > 32_768 { 2 } else { 1 };
        let mut i = 0usize;
        while i < win_len {
            let ti = t_base + (i as isize);
            if ti >= 0 && (ti as usize) < tgt_mono.len() {
                acc += f64::from(ref_mono[ref_start + i]) * f64::from(tgt_mono[ti as usize]) * sign;
                cnt += 1;
            }
            i += step;
        }
        if cnt == 0 { 0.0 } else { acc / (cnt as f64) }
    };

    let mut best_lag = coarse_full;
    let mut best_val = f64::NEG_INFINITY;
    for lag in (coarse_full - fine_radius)..=(coarse_full + fine_radius) {
        let v = eval_lag(lag);
        if v > best_val {
            best_val = v;
            best_lag = lag;
        }
    }

    // Parabolic sub-sample refinement
    let y_m1 = eval_lag(best_lag - 1);
    let y_0 = best_val;
    let y_p1 = eval_lag(best_lag + 1);
    let denom = y_m1 - 2.0 * y_0 + y_p1;
    let sub_delta = if denom.abs() > 1e-12 {
        (0.5 * (y_m1 - y_p1) / denom).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    let fine_lag_samples = (best_lag as f64) + sub_delta;
    let offset_sec = fine_lag_samples / f64::from(ref_sr);

    WaveformSyncResult {
        offset_sec: (offset_sec * 10_000.0).round() / 10_000.0,
        offset_samples: fine_lag_samples.round() as i64,
        confidence: (confidence * 100.0).round() / 100.0,
        distinctness: (distinctness * 100.0).round() / 100.0,
        polarity_inverted: inverted,
    }
}

fn gcc_phat_beta_fft(
    ref_sig: &[f32],
    tgt_sig: &[f32],
    n_fft: usize,
    sr: u32,
    beta: f64,
) -> (f64, f64, f64, bool) {
    let mut a_re = vec![0.0_f64; n_fft];
    let mut a_im = vec![0.0_f64; n_fft];
    let mut b_re = vec![0.0_f64; n_fft];
    let mut b_im = vec![0.0_f64; n_fft];

    for (dst, &s) in a_re.iter_mut().zip(ref_sig.iter()) {
        *dst = f64::from(s);
    }
    for (dst, &s) in b_re.iter_mut().zip(tgt_sig.iter()) {
        *dst = f64::from(s);
    }

    fft_complex_in_place(&mut a_re, &mut a_im, false);
    fft_complex_in_place(&mut b_re, &mut b_im, false);

    // Cross-power spectrum A * conj(B) weighted by |A * conj(B)|^(-beta)
    let mut c_re = vec![0.0_f64; n_fft];
    let mut c_im = vec![0.0_f64; n_fft];
    for k in 0..n_fft {
        let re = a_re[k] * b_re[k] + a_im[k] * b_im[k];
        let im = a_im[k] * b_re[k] - a_re[k] * b_im[k];
        let mag = re.hypot(im);
        let weight = if mag > 1e-12 { mag.powf(-beta) } else { 0.0 };
        c_re[k] = re * weight;
        c_im[k] = im * weight;
    }

    fft_complex_in_place(&mut c_re, &mut c_im, true);

    let mut best_idx = 0usize;
    let mut best_abs = 0.0_f64;
    let mut best_signed = 0.0_f64;
    let mut sq_sum = 0.0_f64;
    for (i, &val) in c_re.iter().enumerate() {
        sq_sum += val * val;
        let av = val.abs();
        if av > best_abs {
            best_abs = av;
            best_signed = val;
            best_idx = i;
        }
    }
    let rms = (sq_sum / (n_fft as f64)).sqrt().max(1e-12);
    let confidence = best_abs / rms;

    // Second strongest peak >= 50 ms away
    let excl = ((0.050 * f64::from(sr)).round() as usize).max(8);
    let mut second_abs = 0.0_f64;
    for (i, &val) in c_re.iter().enumerate() {
        let d = (i as isize - best_idx as isize).unsigned_abs();
        let circ_d = d.min(n_fft.saturating_sub(d));
        if circ_d >= excl && val.abs() > second_abs {
            second_abs = val.abs();
        }
    }
    let distinctness = if second_abs > 1e-12 {
        best_abs / second_abs
    } else {
        confidence
    };

    let signed_lag = if best_idx <= n_fft / 2 {
        best_idx as f64
    } else {
        (best_idx as f64) - (n_fft as f64)
    };
    (signed_lag, confidence, distinctness, best_signed < 0.0)
}

// ── Multi-Band Radix-2 FFT Audio Reactivity ──────────────────────────────────

/// Frequency band selector for `MotionExpression::AudioEnvelope` (`full | sub_bass | bass | mid | treble`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioBandKind {
    #[default]
    Full,
    SubBass,
    Bass,
    Mid,
    Treble,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct MultiBandEnvelope {
    pub full: f32,
    pub sub_bass: f32,
    pub bass: f32,
    pub mid: f32,
    pub treble: f32,
}

/// Extracts normalized `[0.0, 1.0]` energy across all 4 musical frequency bands (`SubBass` 20–60 Hz,
/// `Bass` 60–250 Hz, `Mid` 250–2500 Hz, `Treble` 2500–12000 Hz) + wideband `Full` at `time_sec`.
pub fn extract_multiband_at(audio: &DecodedMonoAudio, time_sec: f64) -> MultiBandEnvelope {
    if audio.samples.is_empty() || audio.sample_rate == 0 || time_sec < 0.0 {
        return MultiBandEnvelope::default();
    }
    const FFT_N: usize = 1024;
    let sr = f64::from(audio.sample_rate);
    let center = (time_sec * sr).round() as usize;
    let start = center.saturating_sub(FFT_N / 2);
    let mut win = [0.0_f32; FFT_N];
    for (i, slot) in win.iter_mut().enumerate() {
        if let Some(&s) = audio.samples.get(start + i) {
            *slot = s;
        }
    }
    let mags = fft_radix2_magnitudes(&win);
    let bin_hz = sr / (FFT_N as f64);

    let band_energy = |lo_hz: f64, hi_hz: f64, gain: f32| -> f32 {
        let b0 = ((lo_hz / bin_hz).floor() as usize).clamp(1, mags.len().saturating_sub(1));
        let b1 = ((hi_hz / bin_hz).ceil() as usize).clamp(b0 + 1, mags.len());
        let mut sq = 0.0_f32;
        for &m in &mags[b0..b1] {
            sq += m * m;
        }
        let rms = (sq / ((b1 - b0).max(1) as f32)).sqrt();
        (rms * gain).sqrt().clamp(0.0, 1.0)
    };

    let sub_bass = band_energy(20.0, 60.0, 6.5);
    let bass = band_energy(60.0, 250.0, 6.0);
    let mid = band_energy(250.0, 2500.0, 7.5);
    let treble = band_energy(2500.0, 12_000.0, 9.0);
    let full = (0.15 * sub_bass + 0.30 * bass + 0.35 * mid + 0.20 * treble).clamp(0.0, 1.0);
    MultiBandEnvelope {
        full,
        sub_bass,
        bass,
        mid,
        treble,
    }
}

/// Evaluates normalized `[0.0, 1.0]` energy for a single requested `AudioBandKind` at `time_sec`.
pub fn sample_audio_band_at(audio: &DecodedMonoAudio, time_sec: f64, band: AudioBandKind) -> f32 {
    let mb = extract_multiband_at(audio, time_sec);
    match band {
        AudioBandKind::Full => mb.full,
        AudioBandKind::SubBass => mb.sub_bass,
        AudioBandKind::Bass => mb.bass,
        AudioBandKind::Mid => mb.mid,
        AudioBandKind::Treble => mb.treble,
    }
}
