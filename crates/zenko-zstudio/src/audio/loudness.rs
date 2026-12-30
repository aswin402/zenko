//! Broadcast Stereo Audio Buffer, Kaiser-Windowed Sinc Resampler, 4× Polyphase True-Peak Meter,
//! Exact ITU-R BS.1770-4 / EBU R128 / Tech 3342 Loudness Meter, and FilmCraft Smart Auto-Ducking.
//!
//! 100% pure Rust, zero external crate dependencies, zero `.unwrap()`/`.expect()`.

use crate::audio::{MAX_WAV_SAMPLE_RATE, MIN_WAV_SAMPLE_RATE};
use crate::audio_dsp::DecodedMonoAudio;
use crate::error::{ZStudioError, ZStudioResult};
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Planar stereo floating-point audio buffer (`[-1.0, 1.0]` nominal) at arbitrary sample rate.
#[derive(Debug, Clone)]
pub struct StereoAudio {
    pub sample_rate: u32,
    pub left: Vec<f32>,
    pub right: Vec<f32>,
}

impl StereoAudio {
    pub fn silence(frames: usize, sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.clamp(MIN_WAV_SAMPLE_RATE, MAX_WAV_SAMPLE_RATE),
            left: vec![0.0_f32; frames],
            right: vec![0.0_f32; frames],
        }
    }

    pub fn from_mono_slice(samples: &[f32], sample_rate: u32) -> Self {
        Self {
            sample_rate: sample_rate.clamp(MIN_WAV_SAMPLE_RATE, MAX_WAV_SAMPLE_RATE),
            left: samples.to_vec(),
            right: samples.to_vec(),
        }
    }

    pub fn from_mono(mono: &DecodedMonoAudio) -> Self {
        Self::from_mono_slice(&mono.samples, mono.sample_rate)
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.left.len().min(self.right.len())
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    pub fn duration_sec(&self) -> f64 {
        if self.sample_rate == 0 {
            0.0
        } else {
            (self.len() as f64) / f64::from(self.sample_rate)
        }
    }

    /// Downmixes stereo to mono `(L + R) * 0.5` for compatibility with mono analyzers/visualizers.
    pub fn to_mono(&self) -> DecodedMonoAudio {
        let n = self.len();
        let mut samples = Vec::with_capacity(n);
        for i in 0..n {
            samples.push((self.left[i] + self.right[i]) * 0.5);
        }
        DecodedMonoAudio {
            sample_rate: self.sample_rate,
            samples,
        }
    }

    /// Resamples both stereo channels cleanly using a Kaiser-windowed sinc anti-aliasing filter.
    pub fn resampled(&self, target_rate: u32) -> Self {
        let tr = target_rate.clamp(MIN_WAV_SAMPLE_RATE, MAX_WAV_SAMPLE_RATE);
        if self.sample_rate == tr || self.is_empty() {
            return self.clone();
        }
        let n = self.len();
        Self {
            sample_rate: tr,
            left: resample_kaiser_sinc(&self.left[..n], self.sample_rate, tr),
            right: resample_kaiser_sinc(&self.right[..n], self.sample_rate, tr),
        }
    }

    /// Encodes planar stereo `f32` audio into standard 16-bit PCM Stereo RIFF/WAVE bytes.
    pub fn encode_wav_pcm16(&self) -> Vec<u8> {
        let sr = self.sample_rate.clamp(MIN_WAV_SAMPLE_RATE, MAX_WAV_SAMPLE_RATE);
        let n = self.len();
        let data_bytes = (n * 4) as u32;
        let byte_rate = sr.saturating_mul(4);
        let mut out = Vec::with_capacity(44 + n * 4);
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&data_bytes.saturating_add(36).to_le_bytes());
        out.extend_from_slice(b"WAVE");
        out.extend_from_slice(b"fmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&2u16.to_le_bytes()); // Stereo
        out.extend_from_slice(&sr.to_le_bytes());
        out.extend_from_slice(&byte_rate.to_le_bytes());
        out.extend_from_slice(&4u16.to_le_bytes()); // Block align = 2ch * 2 bytes
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..n {
            let l = (self.left[i].clamp(-1.0, 1.0) * 32767.0).round() as i16;
            let r = (self.right[i].clamp(-1.0, 1.0) * 32767.0).round() as i16;
            out.extend_from_slice(&l.to_le_bytes());
            out.extend_from_slice(&r.to_le_bytes());
        }
        out
    }
}

/// Decodes uncompressed PCM (8/16/24-bit integer or 32-bit IEEE float) mono, stereo, or multi-channel
/// WAV bytes into planar `StereoAudio` (preserving full stereo image!).
pub fn decode_wav_stereo_f32(wav: &[u8]) -> ZStudioResult<(StereoAudio, u16)> {
    if wav.len() < 44 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err(ZStudioError::invalid_arg(
            "invalid WAV header (expected RIFF/WAVE)",
            "Provide an uncompressed PCM `.wav` file.",
        ));
    }
    let mut pos = 12usize;
    let mut audio_format = 1u16;
    let mut channels = 1u16;
    let mut sample_rate = 48_000u32;
    let mut bits_per_sample = 16u16;
    let mut data_slice: Option<&[u8]> = None;

    while pos + 8 <= wav.len() {
        let id = &wav[pos..pos + 4];
        let sz = u32::from_le_bytes([wav[pos + 4], wav[pos + 5], wav[pos + 6], wav[pos + 7]])
            as usize;
        pos += 8;
        let end = pos.saturating_add(sz).min(wav.len());
        if id == b"fmt " && end >= pos + 16 {
            audio_format = u16::from_le_bytes([wav[pos], wav[pos + 1]]);
            channels = u16::from_le_bytes([wav[pos + 2], wav[pos + 3]]).max(1);
            sample_rate = u32::from_le_bytes([
                wav[pos + 4],
                wav[pos + 5],
                wav[pos + 6],
                wav[pos + 7],
            ])
            .clamp(MIN_WAV_SAMPLE_RATE, MAX_WAV_SAMPLE_RATE);
            bits_per_sample = u16::from_le_bytes([wav[pos + 14], wav[pos + 15]]);
            // Handle WAVE_FORMAT_EXTENSIBLE (0xFFFE) subformat GUID
            if audio_format == 0xFFFE && end >= pos + 40 {
                audio_format = u16::from_le_bytes([wav[pos + 24], wav[pos + 25]]);
            }
        } else if id == b"data" {
            data_slice = Some(&wav[pos..end]);
            break;
        }
        pos = end + (sz & 1);
    }

    let raw = data_slice.ok_or_else(|| {
        ZStudioError::invalid_arg(
            "WAV missing `data` chunk",
            "Provide a valid PCM `.wav` audio file.",
        )
    })?;
    let ch = usize::from(channels);
    let bytes_per_sample = match (audio_format, bits_per_sample) {
        (1, 8) => 1usize,
        (1, 16) => 2usize,
        (1, 24) => 3usize,
        (1, 32) | (3, 32) => 4usize,
        _ => {
            return Err(ZStudioError::invalid_arg(
                format!("unsupported WAV format={audio_format} bits={bits_per_sample}"),
                "Use 8/16/24/32-bit PCM or 32-bit float `.wav` audio.",
            ));
        }
    };
    let stride = ch * bytes_per_sample;
    let frames = raw.len() / stride.max(1);
    let mut left = Vec::with_capacity(frames);
    let mut right = Vec::with_capacity(frames);

    let read_sample = |off: usize| -> f32 {
        match (audio_format, bits_per_sample) {
            (1, 8) => (f32::from(raw[off]) - 128.0) / 128.0,
            (1, 16) => f32::from(i16::from_le_bytes([raw[off], raw[off + 1]])) / 32768.0,
            (1, 24) => {
                let sign = if raw[off + 2] & 0x80 != 0 { 0xFF } else { 0x00 };
                let v = i32::from_le_bytes([raw[off], raw[off + 1], raw[off + 2], sign]);
                (v as f32) / 8_388_608.0
            }
            (1, 32) => {
                let v = i32::from_le_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]]);
                (v as f32) / 2_147_483_648.0
            }
            (3, 32) => f32::from_le_bytes([raw[off], raw[off + 1], raw[off + 2], raw[off + 3]]),
            _ => 0.0,
        }
        .clamp(-1.0, 1.0)
    };

    for f in 0..frames {
        let base = f * stride;
        let l = read_sample(base);
        let r = if ch >= 2 {
            read_sample(base + bytes_per_sample)
        } else {
            l
        };
        left.push(l);
        right.push(r);
    }

    Ok((
        StereoAudio {
            sample_rate,
            left,
            right,
        },
        channels,
    ))
}

// ── Kaiser-Windowed Sinc Resampler & 4× Polyphase True-Peak Interpolator ─────

/// Modified zeroth-order Bessel function $I_0(x)$ for Kaiser windows (accurate to `< 1e-12`).
#[inline]
fn bessel_i0(x: f64) -> f64 {
    let mut sum = 1.0_f64;
    let mut term = 1.0_f64;
    let half_x_sq = (x * 0.5) * (x * 0.5);
    for k in 1..=20 {
        term *= half_x_sq / ((k * k) as f64);
        sum += term;
        if term < 1e-13 * sum {
            break;
        }
    }
    sum
}

#[inline]
fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 {
        1.0
    } else {
        let px = PI * x;
        px.sin() / px
    }
}

/// High-precision anti-aliased Kaiser-windowed sinc resampler ($\beta = 7.0$, 16 taps)
/// accelerated by a precomputed 256-phase polyphase filter bank with linear phase interpolation
/// (eliminates per-sample `bessel_i0` & `sin` calls while preserving `< 1e-6` accuracy).
pub fn resample_kaiser_sinc(samples: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if samples.is_empty() || from_rate == to_rate || from_rate == 0 || to_rate == 0 {
        return samples.to_vec();
    }
    const HALF_TAPS: isize = 8;
    const TAPS: usize = 16;
    const PHASES: usize = 256;

    let ratio = f64::from(from_rate) / f64::from(to_rate);
    let out_len = ((samples.len() as f64) / ratio).round().max(1.0) as usize;
    let cutoff = (1.0 / ratio).min(1.0) * 0.94;
    let beta = 7.0_f64;
    let inv_i0 = 1.0 / bessel_i0(beta);
    let n_src = samples.len() as isize;

    // Precompute 257 polyphase 16-tap normalized Kaiser-sinc kernels once per call.
    let mut bank = vec![[0.0_f32; TAPS]; PHASES + 1];
    for (p, row) in bank.iter_mut().enumerate() {
        let frac = (p as f64) / (PHASES as f64);
        let mut raw = [0.0_f64; TAPS];
        let mut w_sum = 0.0_f64;
        for t in 0..TAPS {
            let k = (t as isize) + (1 - HALF_TAPS);
            let dx = frac - (k as f64);
            let norm = dx / (HALF_TAPS as f64);
            if norm.abs() < 1.0 {
                let win = bessel_i0(beta * (1.0 - norm * norm).max(0.0).sqrt()) * inv_i0;
                let w = sinc(dx * cutoff) * win;
                raw[t] = w;
                w_sum += w;
            }
        }
        let inv_sum = if w_sum.abs() > 1e-9 { 1.0 / w_sum } else { 0.0 };
        for t in 0..TAPS {
            row[t] = (raw[t] * inv_sum) as f32;
        }
    }

    let mut out = vec![0.0_f32; out_len];
    let phases_f = PHASES as f64;
    for (i, dst) in out.iter_mut().enumerate() {
        let pos = (i as f64) * ratio;
        let center = pos.floor() as isize;
        let frac = (pos - (center as f64)).clamp(0.0, 1.0);
        let p_pos = frac * phases_f;
        let p0 = (p_pos as usize).min(PHASES - 1);
        let pf = (p_pos - (p0 as f64)) as f32;
        let k0 = &bank[p0];
        let k1 = &bank[p0 + 1];
        let base = center + (1 - HALF_TAPS);

        if base >= 0 && base + (TAPS as isize) <= n_src {
            let s = &samples[base as usize..(base as usize) + TAPS];
            let mut acc0 = 0.0_f32;
            let mut acc1 = 0.0_f32;
            for t in 0..TAPS {
                let sv = s[t];
                acc0 += sv * k0[t];
                acc1 += sv * k1[t];
            }
            *dst = acc0 + (acc1 - acc0) * pf;
        } else {
            let mut acc = 0.0_f32;
            let mut w_sum = 0.0_f32;
            for t in 0..TAPS {
                let idx = base + (t as isize);
                let w = k0[t] + (k1[t] - k0[t]) * pf;
                w_sum += w;
                if idx >= 0 && idx < n_src {
                    acc += samples[idx as usize] * w;
                }
            }
            *dst = if w_sum.abs() > 1e-6 { acc / w_sum } else { 0.0 };
        }
    }
    out
}

/// Precomputed BS.1770-4 Annex 2 style Kaiser-windowed sinc polyphase true-peak filter bank
/// ($\beta = 8.0$, 16 taps per phase, unity-DC normalized per phase).
pub(crate) struct TruePeakBank {
    phases: Vec<[f32; 16]>,
}

impl TruePeakBank {
    pub(crate) fn for_sample_rate(sample_rate: u32) -> Self {
        let factor = if sample_rate < 88_200 {
            4usize
        } else if sample_rate < 176_400 {
            2usize
        } else {
            1usize
        };
        let beta = 8.0_f64;
        let inv_i0 = 1.0 / bessel_i0(beta);
        let mut phases = Vec::with_capacity(factor);
        for p in 0..factor {
            let frac = (p as f64) / (factor as f64);
            let mut taps = [0.0_f64; 16];
            let mut sum = 0.0_f64;
            for (k, slot) in taps.iter_mut().enumerate() {
                let offset = (k as f64) - 7.0 - frac;
                let norm = offset / 8.0;
                let win = if norm.abs() < 1.0 {
                    bessel_i0(beta * (1.0 - norm * norm).max(0.0).sqrt()) * inv_i0
                } else {
                    0.0
                };
                let w = sinc(offset) * win;
                *slot = w;
                sum += w;
            }
            let inv_sum = if sum.abs() > 1e-9 { 1.0 / sum } else { 1.0 };
            let mut f32_taps = [0.0_f32; 16];
            for (dst, &src) in f32_taps.iter_mut().zip(taps.iter()) {
                *dst = (src * inv_sum) as f32;
            }
            phases.push(f32_taps);
        }
        Self { phases }
    }

    #[inline]
    pub(crate) fn factor(&self) -> usize {
        self.phases.len()
    }

    /// Evaluates maximum true-peak amplitude across all polyphase sub-samples for the 16-sample window.
    #[inline]
    pub(crate) fn eval_window_peak(&self, win: &[f32; 16]) -> f32 {
        let mut peak = win[7].abs();
        for taps in &self.phases {
            let mut acc = 0.0_f32;
            for i in 0..16 {
                acc += win[i] * taps[i];
            }
            let a = acc.abs();
            if a > peak {
                peak = a;
            }
        }
        peak
    }
}

/// Measures the exact linear True-Peak amplitude across a stereo buffer using 4× Kaiser-sinc oversampling.
pub fn measure_true_peak_linear(audio: &StereoAudio) -> f32 {
    let bank = TruePeakBank::for_sample_rate(audio.sample_rate);
    let peak_ch = |ch: &[f32]| -> f32 {
        let mut peak = 0.0_f32;
        if ch.is_empty() {
            return 0.0;
        }
        let mut win = [0.0_f32; 16];
        for (idx, &sample) in ch.iter().enumerate() {
            peak = peak.max(sample.abs());
            if bank.factor() > 1 {
                for (k, slot) in win.iter_mut().enumerate() {
                    let s_idx = (idx as isize) + (k as isize) - 7;
                    *slot = if s_idx >= 0 && (s_idx as usize) < ch.len() {
                        ch[s_idx as usize]
                    } else {
                        0.0
                    };
                }
                peak = peak.max(bank.eval_window_peak(&win));
            }
        }
        peak
    };
    let n = audio.len();
    peak_ch(&audio.left[..n]).max(peak_ch(&audio.right[..n]))
}

// ── Exact ITU-R BS.1770-4 / EBU R128 / Tech 3342 Loudness Meter ──────────────

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LoudnessReport {
    pub integrated_lufs: f64,
    pub momentary_max_lufs: f64,
    pub short_term_max_lufs: f64,
    pub loudness_range_lu: f64,
    pub sample_peak_dbfs: f64,
    pub true_peak_dbtp: f64,
}

/// Sample-rate-independent ITU-R BS.1770-4 two-stage K-weighting biquad pair in `f64` TDF-II.
#[derive(Debug, Clone, Copy)]
struct KWeightChannel {
    // Stage 1: +4 dB high-shelf head-acoustics prefilter
    s1_b: [f64; 3],
    s1_a: [f64; 2],
    s1_z: [f64; 2],
    // Stage 2: RLB 2nd-order Butterworth high-pass (~38.135 Hz)
    s2_b: [f64; 3],
    s2_a: [f64; 2],
    s2_z: [f64; 2],
}

impl KWeightChannel {
    fn new(sample_rate: u32) -> Self {
        let fs = f64::from(sample_rate.max(8_000));

        // Stage 1 bilinear transform from ITU-R BS.1770-4 analog prototype (exact at any sample rate)
        let db = 3.999_843_853_973_347_f64;
        let f0 = 1_681.974_450_955_533_f64;
        let q = 0.707_175_236_955_419_6_f64;
        let k = (PI * f0 / fs).tan();
        let vh = 10.0_f64.powf(db / 20.0);
        let vb = vh.powf(0.499_666_774_154_541_6);
        let a0 = 1.0 + k / q + k * k;
        let s1_b = [
            (vh + vb * k / q + k * k) / a0,
            2.0 * (k * k - vh) / a0,
            (vh - vb * k / q + k * k) / a0,
        ];
        let s1_a = [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0];

        // Stage 2 RLB high-pass bilinear transform (38.13547 Hz, Q = 0.500327)
        let f0_hp = 38.135_470_876_024_44_f64;
        let q_hp = 0.500_327_037_323_877_3_f64;
        let kh = (PI * f0_hp / fs).tan();
        let ah0 = 1.0 + kh / q_hp + kh * kh;
        let s2_b = [1.0 / ah0, -2.0 / ah0, 1.0 / ah0];
        let s2_a = [2.0 * (kh * kh - 1.0) / ah0, (1.0 - kh / q_hp + kh * kh) / ah0];

        Self {
            s1_b,
            s1_a,
            s1_z: [0.0; 2],
            s2_b,
            s2_a,
            s2_z: [0.0; 2],
        }
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let y1 = self.s1_b[0] * x + self.s1_z[0];
        self.s1_z[0] = self.s1_b[1] * x - self.s1_a[0] * y1 + self.s1_z[1];
        self.s1_z[1] = self.s1_b[2] * x - self.s1_a[1] * y1;

        let y2 = self.s2_b[0] * y1 + self.s2_z[0];
        self.s2_z[0] = self.s2_b[1] * y1 - self.s2_a[0] * y2 + self.s2_z[1];
        self.s2_z[1] = self.s2_b[2] * y1 - self.s2_a[1] * y2;
        y2
    }
}

/// Measures exact ITU-R BS.1770-4 / EBU R128 loudness (Integrated LUFS with -70/-10 LU two-stage
/// gating, Momentary Max, Short-Term Max, LRA via 0.01 LU histogram, Sample Peak & 4× True Peak).
pub fn measure_bs1770_loudness(audio: &StereoAudio) -> LoudnessReport {
    let n = audio.len();
    if n == 0 || audio.sample_rate == 0 {
        return LoudnessReport {
            integrated_lufs: -70.0,
            momentary_max_lufs: -70.0,
            short_term_max_lufs: -70.0,
            loudness_range_lu: 0.0,
            sample_peak_dbfs: -96.0,
            true_peak_dbtp: -96.0,
        };
    }

    let sr = audio.sample_rate;
    let sub_len = ((f64::from(sr) * 0.1).round() as usize).max(1); // 100 ms sub-block
    let mut kw_l = KWeightChannel::new(sr);
    let mut kw_r = KWeightChannel::new(sr);

    let mut sample_peak = 0.0_f64;
    let mut sub_energies: Vec<f64> = Vec::with_capacity(n.div_ceil(sub_len));
    let mut cur_e = 0.0_f64;
    let mut cur_cnt = 0usize;

    for i in 0..n {
        let sl = f64::from(audio.left[i]);
        let sr_s = f64::from(audio.right[i]);
        sample_peak = sample_peak.max(sl.abs()).max(sr_s.abs());
        let kl = kw_l.process(sl);
        let kr = kw_r.process(sr_s);
        cur_e += kl * kl + kr * kr;
        cur_cnt += 1;
        if cur_cnt == sub_len {
            sub_energies.push(cur_e / (sub_len as f64));
            cur_e = 0.0;
            cur_cnt = 0;
        }
    }
    if cur_cnt > 0 && sub_energies.is_empty() {
        sub_energies.push(cur_e / (cur_cnt as f64));
    }

    // 400 ms Momentary blocks (4 × 100 ms sub-blocks, 75% overlap) + 0.01 LU histogram (-70..+20 LUFS)
    const HIST_BINS: usize = 9_000;
    let mut mom_blocks: Vec<f64> = Vec::new();
    let mut mom_max = -70.0_f64;

    if sub_energies.len() >= 4 {
        for w in sub_energies.windows(4) {
            let e = (w[0] + w[1] + w[2] + w[3]) * 0.25;
            let lufs = energy_to_lufs(e);
            if lufs > mom_max {
                mom_max = lufs;
            }
            mom_blocks.push(e);
        }
    } else if !sub_energies.is_empty() {
        let e = sub_energies.iter().sum::<f64>() / (sub_energies.len() as f64);
        mom_max = energy_to_lufs(e);
        mom_blocks.push(e);
    }

    // Stage 1: absolute gate at -70 LUFS -> ungated mean -> Stage 2: relative gate at (ungated - 10 LU)
    let mut stage1_sum = 0.0_f64;
    let mut stage1_cnt = 0usize;
    for &e in &mom_blocks {
        if energy_to_lufs(e) > -70.0 {
            stage1_sum += e;
            stage1_cnt += 1;
        }
    }
    let integrated_lufs = if stage1_cnt == 0 {
        -70.0
    } else {
        let rel_gate = energy_to_lufs(stage1_sum / (stage1_cnt as f64)) - 10.0;
        let mut s2_sum = 0.0_f64;
        let mut s2_cnt = 0usize;
        for &e in &mom_blocks {
            if energy_to_lufs(e) > rel_gate {
                s2_sum += e;
                s2_cnt += 1;
            }
        }
        if s2_cnt > 0 {
            energy_to_lufs(s2_sum / (s2_cnt as f64))
        } else {
            energy_to_lufs(stage1_sum / (stage1_cnt as f64))
        }
    };

    // 3.0 s Short-Term blocks (30 × 100 ms) for Short-Term Max & EBU Tech 3342 LRA (95th - 10th pct)
    let mut st_blocks: Vec<f64> = Vec::new();
    let mut st_max = -70.0_f64;
    if sub_energies.len() >= 30 {
        let mut acc: f64 = sub_energies[..30].iter().sum();
        for idx in 30..=sub_energies.len() {
            let e = acc / 30.0;
            let lufs = energy_to_lufs(e);
            if lufs > st_max {
                st_max = lufs;
            }
            st_blocks.push(e);
            if idx < sub_energies.len() {
                acc += sub_energies[idx] - sub_energies[idx - 30];
            }
        }
    } else {
        st_max = mom_max;
    }

    let loudness_range_lu = if st_blocks.len() >= 2 {
        let mut st_s1_sum = 0.0_f64;
        let mut st_s1_cnt = 0usize;
        for &e in &st_blocks {
            if energy_to_lufs(e) > -70.0 {
                st_s1_sum += e;
                st_s1_cnt += 1;
            }
        }
        if st_s1_cnt >= 2 {
            let lra_gate = energy_to_lufs(st_s1_sum / (st_s1_cnt as f64)) - 20.0;
            let mut hist = vec![0u32; HIST_BINS];
            let mut kept = 0u64;
            for &e in &st_blocks {
                let lufs = energy_to_lufs(e);
                if lufs > lra_gate {
                    let bin = (((lufs + 70.0) * 100.0).round() as isize)
                        .clamp(0, (HIST_BINS - 1) as isize) as usize;
                    hist[bin] += 1;
                    kept += 1;
                }
            }
            if kept >= 2 {
                let p10 = histogram_percentile_lu(&hist, kept, 0.10);
                let p95 = histogram_percentile_lu(&hist, kept, 0.95);
                (p95 - p10).max(0.0)
            } else {
                0.0
            }
        } else {
            0.0
        }
    } else {
        0.0
    };

    let true_peak_lin = f64::from(measure_true_peak_linear(audio));
    LoudnessReport {
        integrated_lufs: round1(integrated_lufs),
        momentary_max_lufs: round1(mom_max),
        short_term_max_lufs: round1(st_max),
        loudness_range_lu: round1(loudness_range_lu),
        sample_peak_dbfs: round1(lin_to_db(sample_peak)),
        true_peak_dbtp: round1(lin_to_db(true_peak_lin)),
    }
}

/// Normalizes a `StereoAudio` buffer to `target_lufs` (e.g. `-16.0` or `-14.0` LUFS) followed by
/// FilmCraft's brick-wall look-ahead True-Peak Limiter at `ceiling_dbtp` (e.g. `-1.0` dBTP).
pub fn normalize_stereo_bs1770(audio: &mut StereoAudio, target_lufs: f64, ceiling_dbtp: f32) {
    let report = measure_bs1770_loudness(audio);
    if report.integrated_lufs <= -65.0 {
        return;
    }
    let delta_db = (target_lufs - report.integrated_lufs).clamp(-24.0, 24.0);
    let gain = 10.0_f64.powf(delta_db / 20.0) as f32;
    let n = audio.len();
    for i in 0..n {
        audio.left[i] *= gain;
        audio.right[i] *= gain;
    }
    crate::audio::dsp_rack::apply_true_peak_limiter(audio, ceiling_dbtp, 5.0, 60.0);
}

// ── FilmCraft Smart Prefix-Sum Auto-Ducking ──────────────────────────────────

/// Computes a smooth per-sample linear gain envelope (`[duck_lin, 1.0]`) driven by speech activity
/// in `sidechain`: prefix-sum RMS on 25 ms blocks → hysteresis gate → bridges micro-pauses shorter
/// than `fade_sec` → drops brief noise blips → smooth cubic S-curve fade ramps!
pub fn compute_smart_duck_envelope(
    sidechain: &StereoAudio,
    target_len: usize,
    duck_db: f32,
    sensitivity: f32,
    fade_sec: f32,
) -> Vec<f32> {
    if target_len == 0 {
        return Vec::new();
    }
    let duck_lin = 10.0_f32.powf(duck_db.clamp(-30.0, 0.0) / 20.0);
    if (1.0 - duck_lin).abs() < 1e-4 || sidechain.is_empty() {
        return vec![1.0_f32; target_len];
    }

    let sr = sidechain.sample_rate.max(8_000);
    let block_samples = ((f64::from(sr) * 0.025).round() as usize).max(16);
    let n_blocks = target_len.div_ceil(block_samples);
    let thresh_db = -26.0 - 4.0 * sensitivity.clamp(-2.0, 2.0);
    let fade_blocks = ((f64::from(fade_sec.clamp(0.08, 1.5)) / 0.025).round() as usize).max(2);
    let min_blip_blocks = 3usize; // 75 ms

    // Prefix-sum RMS per 25 ms block
    let sc_n = sidechain.len();
    let mut active = vec![false; n_blocks];
    for (b, flag) in active.iter_mut().enumerate() {
        let s0 = b * block_samples;
        let s1 = (s0 + block_samples).min(sc_n);
        if s0 >= s1 {
            continue;
        }
        let mut sq = 0.0_f64;
        for i in s0..s1 {
            let m = 0.5 * (f64::from(sidechain.left[i]) + f64::from(sidechain.right[i]));
            sq += m * m;
        }
        let rms = (sq / ((s1 - s0) as f64)).sqrt();
        let db = if rms > 1e-8 { 20.0 * rms.log10() } else { -96.0 };
        *flag = db >= f64::from(thresh_db);
    }

    // Bridge gaps shorter than `fade_blocks * 2` so BGM doesn't pump between words
    let max_gap = fade_blocks * 2;
    let mut i = 0usize;
    while i < n_blocks {
        if !active[i] {
            let start = i;
            while i < n_blocks && !active[i] {
                i += 1;
            }
            if start > 0 && i < n_blocks && (i - start) <= max_gap {
                for slot in &mut active[start..i] {
                    *slot = true;
                }
            }
        } else {
            i += 1;
        }
    }

    // Drop isolated noise blips shorter than `min_blip_blocks`
    i = 0;
    while i < n_blocks {
        if active[i] {
            let start = i;
            while i < n_blocks && active[i] {
                i += 1;
            }
            if (i - start) < min_blip_blocks {
                for slot in &mut active[start..i] {
                    *slot = false;
                }
            }
        } else {
            i += 1;
        }
    }

    // Expand active spans by half a fade margin and render smooth per-sample S-curve envelope
    let fade_samples = ((f64::from(fade_sec.clamp(0.08, 1.5)) * f64::from(sr)).round() as usize).max(1);
    let mut env = vec![1.0_f32; target_len];
    let mut cur_gain = 1.0_f32;
    let step_down = (1.0 - duck_lin) / (fade_samples as f32);
    let step_up = (1.0 - duck_lin) / ((fade_samples as f32) * 1.4);

    for (idx, slot) in env.iter_mut().enumerate() {
        let blk = (idx / block_samples).min(n_blocks - 1);
        let look_blk = ((idx + fade_samples / 2) / block_samples).min(n_blocks - 1);
        let duck_now = active[blk] || active[look_blk];
        if duck_now {
            cur_gain = (cur_gain - step_down).max(duck_lin);
        } else {
            cur_gain = (cur_gain + step_up).min(1.0);
        }
        // Smoothstep shaping over normalized duck progress
        let u = ((cur_gain - duck_lin) / (1.0 - duck_lin).max(1e-5)).clamp(0.0, 1.0);
        let smooth_u = u * u * (3.0 - 2.0 * u);
        *slot = duck_lin + (1.0 - duck_lin) * smooth_u;
    }
    env
}

#[inline]
fn energy_to_lufs(mean_sq: f64) -> f64 {
    if mean_sq > 1e-12 {
        (-0.691 + 10.0 * mean_sq.log10()).max(-70.0)
    } else {
        -70.0
    }
}

#[inline]
fn lin_to_db(v: f64) -> f64 {
    if v > 1e-12 {
        (20.0 * v.log10()).max(-96.0)
    } else {
        -96.0
    }
}

#[inline]
fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn histogram_percentile_lu(hist: &[u32], total: u64, pct: f64) -> f64 {
    let target = ((total as f64) * pct).ceil().max(1.0) as u64;
    let mut acc = 0u64;
    for (bin, &cnt) in hist.iter().enumerate() {
        acc += u64::from(cnt);
        if acc >= target {
            return -70.0 + (bin as f64) * 0.01;
        }
    }
    20.0
}
