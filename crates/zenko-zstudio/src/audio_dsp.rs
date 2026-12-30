//! Pure-Rust Studio Audio DSP Engine (zero external crates):
//! - WAV PCM16 mono/stereo decoder + linear resampler + PCM16 WAV encoder
//! - Cooley-Tukey Radix-2 FFT with Hann windowing (`extract_frame_spectrum` -> AudioVisualizer)
//! - ITU-R BS.1770 K-weighted LUFS loudness meter, target normalizer & soft-clip peak limiter
//! - Envelope-follower sidechain BGM ducker (`-12 dB` smooth dip under Kokoro voiceover)
//! - Spectral-flux onset & beat-grid detector (`analyze_wav_audio` -> BPM, beats, silences)
//! - Zero-asset procedural SFX synthesizer (`whoosh`, `pop`, `click`, `chime`, `sub_drop`, `riser`)

use crate::audio::{
    BROADCAST_SAMPLE_RATE, StereoAudio, compute_smart_duck_envelope, decode_wav_stereo_f32,
    measure_bs1770_loudness, normalize_stereo_bs1770, resample_kaiser_sinc,
};
use crate::error::{ZStudioError, ZStudioResult};
use crate::motion::StudioRng;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

pub const DEFAULT_STUDIO_AUDIO_RATE: u32 = 24_000;

/// Procedural sound effect presets synthesized directly in pure-Rust PCM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SfxKind {
    Whoosh,
    Pop,
    Click,
    Chime,
    SubDrop,
    Riser,
}

pub const SFX_KINDS: &[&str] = &["whoosh", "pop", "click", "chime", "sub_drop", "riser"];

impl SfxKind {
    /// Parses an SFX identifier deterministically (zero regex).
    pub fn parse(raw: &str) -> Option<Self> {
        let key = raw.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match key.as_str() {
            "whoosh" | "swoosh" | "swipe" => Some(Self::Whoosh),
            "pop" | "blip" | "bubble" => Some(Self::Pop),
            "click" | "tick" | "tap" => Some(Self::Click),
            "chime" | "bell" | "ding" | "sparkle" => Some(Self::Chime),
            "sub_drop" | "subdrop" | "drop" | "bass_drop" | "boom" => Some(Self::SubDrop),
            "riser" | "swell" | "sweep_up" => Some(Self::Riser),
            _ => None,
        }
    }
}

/// Built-in pure-Rust procedural soundtrack / ambient music beds (zero external audio plugins).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundtrackKind {
    WarmAmbient,
    LofiPad,
    PurrLullaby,
    PulseSynth,
    CinematicSwell,
    SoftRain,
}

pub const SOUNDTRACK_KINDS: &[&str] = &[
    "warm_ambient",
    "lofi_pad",
    "purr_lullaby",
    "pulse_synth",
    "cinematic_swell",
    "soft_rain",
];

impl SoundtrackKind {
    /// Parses a soundtrack identifier or descriptive mood alias deterministically (zero regex).
    pub fn parse(raw: &str) -> Option<Self> {
        let key = raw.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        match key.as_str() {
            "warm_ambient" | "ambient" | "warm" | "calm" | "gentle" => Some(Self::WarmAmbient),
            "lofi_pad" | "lofi" | "lo_fi" | "chill" | "pad" => Some(Self::LofiPad),
            "purr_lullaby" | "purr" | "lullaby" | "cat" | "cozy" | "sleepy" | "sleep" => {
                Some(Self::PurrLullaby)
            }
            "pulse_synth" | "pulse" | "synth" | "tech" | "upbeat" | "electronic" => {
                Some(Self::PulseSynth)
            }
            "cinematic_swell" | "cinematic" | "swell" | "epic" | "dramatic" => {
                Some(Self::CinematicSwell)
            }
            "soft_rain" | "rain" | "nature" | "soothing" => Some(Self::SoftRain),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SfxEvent {
    pub kind: SfxKind,
    pub time_sec: f64,
    #[serde(default = "default_sfx_gain")]
    pub gain_db: f32,
}

fn default_sfx_gain() -> f32 {
    -10.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SilenceWindow {
    pub start_sec: f64,
    pub end_sec: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioAnalysisReport {
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_sec: f64,
    pub integrated_lufs: f64,
    pub momentary_max_lufs: f64,
    pub short_term_max_lufs: f64,
    pub loudness_range_lu: f64,
    pub peak_dbfs: f64,
    pub true_peak_dbtp: f64,
    pub estimated_bpm: f64,
    pub beat_times_sec: Vec<f64>,
    pub onset_times_sec: Vec<f64>,
    pub silence_windows: Vec<SilenceWindow>,
}

/// Decoded mono normalized floating-point audio buffer (`[-1.0, 1.0]`).
#[derive(Debug, Clone)]
pub struct DecodedMonoAudio {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

impl DecodedMonoAudio {
    pub fn duration_sec(&self) -> f64 {
        if self.sample_rate == 0 {
            0.0
        } else {
            (self.samples.len() as f64) / f64::from(self.sample_rate)
        }
    }
}

/// Decodes a standard uncompressed PCM (8/16/24-bit or IEEE float 32-bit) WAV buffer into
/// mono `f32` samples in `[-1.0, 1.0]`.
pub fn decode_wav_mono_f32(wav: &[u8]) -> ZStudioResult<DecodedMonoAudio> {
    if wav.len() < 44 || &wav[0..4] != b"RIFF" || &wav[8..12] != b"WAVE" {
        return Err(ZStudioError::invalid_arg(
            "invalid WAV header (expected RIFF/WAVE)",
            "Provide an uncompressed PCM `.wav` file.",
        ));
    }
    let mut pos = 12usize;
    let mut audio_format = 1u16;
    let mut channels = 1u16;
    let mut sample_rate = DEFAULT_STUDIO_AUDIO_RATE;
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
            .clamp(8_000, 96_000);
            bits_per_sample = u16::from_le_bytes([wav[pos + 14], wav[pos + 15]]);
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
    let samples = match (audio_format, bits_per_sample) {
        (1, 16) => {
            let stride = ch * 2;
            let frames = raw.len() / stride.max(1);
            let mut out = Vec::with_capacity(frames);
            for f in 0..frames {
                let mut acc = 0.0_f32;
                for c in 0..ch {
                    let o = f * stride + c * 2;
                    let v = i16::from_le_bytes([raw[o], raw[o + 1]]);
                    acc += f32::from(v) / 32768.0;
                }
                out.push((acc / (ch as f32)).clamp(-1.0, 1.0));
            }
            out
        }
        (1, 8) => {
            let frames = raw.len() / ch.max(1);
            let mut out = Vec::with_capacity(frames);
            for f in 0..frames {
                let mut acc = 0.0_f32;
                for c in 0..ch {
                    acc += (f32::from(raw[f * ch + c]) - 128.0) / 128.0;
                }
                out.push((acc / (ch as f32)).clamp(-1.0, 1.0));
            }
            out
        }
        (3, 32) => {
            let stride = ch * 4;
            let frames = raw.len() / stride.max(1);
            let mut out = Vec::with_capacity(frames);
            for f in 0..frames {
                let mut acc = 0.0_f32;
                for c in 0..ch {
                    let o = f * stride + c * 4;
                    acc += f32::from_le_bytes([raw[o], raw[o + 1], raw[o + 2], raw[o + 3]]);
                }
                out.push((acc / (ch as f32)).clamp(-1.0, 1.0));
            }
            out
        }
        _ => {
            return Err(ZStudioError::invalid_arg(
                format!("unsupported WAV format={audio_format} bits={bits_per_sample}"),
                "Use 16-bit PCM, 8-bit PCM, or 32-bit float `.wav` audio.",
            ));
        }
    };

    Ok(DecodedMonoAudio {
        sample_rate,
        samples,
    })
}

/// Encodes mono `f32` samples (`[-1.0, 1.0]`) into a standard 16-bit PCM RIFF/WAVE buffer.
pub fn encode_mono_f32_to_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let sr = sample_rate.clamp(8_000, 96_000);
    let data_bytes = (samples.len() * 2) as u32;
    let byte_rate = sr * 2;
    let mut out = Vec::with_capacity(44 + samples.len() * 2);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&data_bytes.saturating_add(36).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&sr.to_le_bytes());
    out.extend_from_slice(&byte_rate.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let clamped = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&clamped.to_le_bytes());
    }
    out
}

/// Linearly resamples mono `f32` audio from `from_rate` to `to_rate`.
pub fn resample_mono_linear(samples: &[f32], from_rate: u32, to_rate: u32) -> Vec<f32> {
    if samples.is_empty() || from_rate == to_rate || from_rate == 0 || to_rate == 0 {
        return samples.to_vec();
    }
    let ratio = f64::from(from_rate) / f64::from(to_rate);
    let out_len = ((samples.len() as f64) / ratio).round().max(1.0) as usize;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = (i as f64) * ratio;
        let idx = (pos.floor() as usize).min(samples.len().saturating_sub(1));
        let next = (idx + 1).min(samples.len().saturating_sub(1));
        let frac = (pos - (idx as f64)) as f32;
        out.push(samples[idx] + (samples[next] - samples[idx]) * frac);
    }
    out
}

// ── Cooley-Tukey Radix-2 FFT & Audio Visualizer Spectrum ─────────────────────

/// Pure-Rust iterative Cooley-Tukey Radix-2 FFT on a power-of-two real input slice with Hann window.
/// Returns `n / 2` normalized frequency-bin magnitudes.
pub fn fft_radix2_magnitudes(real_in: &[f32]) -> Vec<f32> {
    let n = real_in.len().next_power_of_two().clamp(16, 4096);
    let mut re = vec![0.0_f64; n];
    let mut im = vec![0.0_f64; n];
    let copy_len = real_in.len().min(n);
    let denom = (copy_len.saturating_sub(1)).max(1) as f64;
    for i in 0..copy_len {
        let hann = 0.5 * (1.0 - (TAU * (i as f64) / denom).cos());
        re[i] = f64::from(real_in[i]) * hann;
    }

    // Bit-reversal permutation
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

    // Butterfly stages
    let mut len = 2usize;
    while len <= n {
        let half = len >> 1;
        let ang = -TAU / (len as f64);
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

    let norm = (n as f64) * 0.25;
    (0..n / 2)
        .map(|k| ((re[k] * re[k] + im[k] * im[k]).sqrt() / norm) as f32)
        .collect()
}

/// Extracts `num_bars` logarithmically spaced frequency amplitudes in `[0.0, 1.0]` at `time_sec`
/// (Remotion `visualizeAudio` equivalent in pure Rust).
pub fn extract_frame_spectrum(
    audio: &DecodedMonoAudio,
    time_sec: f64,
    num_bars: usize,
) -> Vec<f32> {
    let bars = num_bars.clamp(4, 64);
    if audio.samples.is_empty() || audio.sample_rate == 0 {
        return vec![0.0; bars];
    }
    const FFT_SIZE: usize = 512;
    let center = (time_sec.max(0.0) * f64::from(audio.sample_rate)).round() as usize;
    let start = center.saturating_sub(FFT_SIZE / 2);
    let mut window = [0.0_f32; FFT_SIZE];
    for (i, slot) in window.iter_mut().enumerate() {
        if let Some(&s) = audio.samples.get(start + i) {
            *slot = s;
        }
    }

    let mags = fft_radix2_magnitudes(&window);
    let max_bin = (mags.len().saturating_sub(1)).max(1);
    let mut out = Vec::with_capacity(bars);
    for b in 0..bars {
        // Logarithmic band mapping spanning speech + music bins (skipping DC bin 0).
        let f0 = (b as f64) / (bars as f64);
        let f1 = ((b + 1) as f64) / (bars as f64);
        let b0 = ((max_bin as f64).powf(f0)).floor().max(1.0) as usize;
        let b1 = (((max_bin as f64).powf(f1)).ceil() as usize)
            .max(b0 + 1)
            .min(mags.len());
        let mut sum = 0.0_f32;
        for &m in &mags[b0..b1] {
            sum += m;
        }
        let avg = sum / ((b1 - b0).max(1) as f32);
        // Perceptual compression (dB-like curve) so speech bars feel lively without clipping.
        let shaped = (avg * 5.2).sqrt().clamp(0.04, 1.0);
        out.push(shaped);
    }
    out
}

/// Extracts `num_points` time-domain waveform amplitudes in `[-1.0, 1.0]` centered at `time_sec`.
pub fn extract_frame_waveform(
    audio: &DecodedMonoAudio,
    time_sec: f64,
    num_points: usize,
) -> Vec<f32> {
    let pts = num_points.clamp(8, 128);
    if audio.samples.is_empty() || audio.sample_rate == 0 {
        return vec![0.0; pts];
    }
    let window_samples = ((f64::from(audio.sample_rate) * 0.05).round() as usize).max(pts);
    let center = (time_sec.max(0.0) * f64::from(audio.sample_rate)).round() as usize;
    let start = center.saturating_sub(window_samples / 2);
    let step = (window_samples / pts).max(1);
    let mut out = Vec::with_capacity(pts);
    for i in 0..pts {
        let idx = start + i * step;
        out.push(audio.samples.get(idx).copied().unwrap_or(0.0).clamp(-1.0, 1.0));
    }
    out
}

// ── ITU-R BS.1770 K-Weighted Loudness, Normalization & Sidechain BGM Ducking ──

/// Measures exact ITU-R BS.1770-4 integrated LUFS loudness and sample peak in dBFS.
pub fn measure_lufs_and_peak(samples: &[f32], sample_rate: u32) -> (f64, f64) {
    if samples.is_empty() {
        return (-70.0, -96.0);
    }
    let st = StereoAudio::from_mono_slice(samples, sample_rate);
    let report = measure_bs1770_loudness(&st);
    (report.integrated_lufs, report.sample_peak_dbfs)
}

/// Normalizes audio loudness to `target_lufs` (e.g. `-16.0` for speech) with smooth soft-clip limiting.
pub fn normalize_lufs_with_limiter(samples: &mut [f32], sample_rate: u32, target_lufs: f64) {
    let (cur_lufs, _) = measure_lufs_and_peak(samples, sample_rate);
    if cur_lufs <= -65.0 {
        return;
    }
    let delta_db = (target_lufs - cur_lufs).clamp(-24.0, 24.0);
    let gain = 10.0_f64.powf(delta_db / 20.0) as f32;
    for s in samples.iter_mut() {
        let boosted = *s * gain;
        // Transparent below 0.85; smooth tanh knee above 0.85 preventing harsh digital clipping.
        *s = if boosted.abs() <= 0.85 {
            boosted
        } else {
            boosted.signum() * (0.85 + 0.13 * ((boosted.abs() - 0.85) / 0.15).tanh())
        };
    }
}

/// Mixes optional voiceover, looping/trimmed stereo background music (FilmCraft smart auto-ducked
/// under speech!), and timed procedural SFX hits into a normalized 48 kHz broadcast stereo PCM16 WAV.
pub fn mix_voice_bgm_and_sfx(
    voice_wav: Option<&[u8]>,
    bgm_wav: Option<&[u8]>,
    sfx_events: &[SfxEvent],
    total_duration_sec: f64,
    bgm_base_db: f32,
    bgm_duck_db: f32,
) -> ZStudioResult<Vec<u8>> {
    let sr = BROADCAST_SAMPLE_RATE;
    let total_samples = ((total_duration_sec.max(0.25) * f64::from(sr)).round() as usize).max(1);

    // 1. Decode & Kaiser-sinc resample voiceover to 48 kHz stereo, BS.1770-4 normalized to -16 LUFS
    let mut voice_buf = StereoAudio::silence(total_samples, sr);
    let has_voice = if let Some(vw) = voice_wav {
        let (dec, _) = decode_wav_stereo_f32(vw)?;
        let mut rs = dec.resampled(sr);
        normalize_stereo_bs1770(&mut rs, -16.0, -1.0);
        let n = rs.len().min(total_samples);
        voice_buf.left[..n].copy_from_slice(&rs.left[..n]);
        voice_buf.right[..n].copy_from_slice(&rs.right[..n]);
        true
    } else {
        false
    };

    // 2. FilmCraft prefix-sum Smart Auto-Ducking envelope under active voiceover
    let bgm_base_lin = match has_voice {
        true => 10.0_f32.powf(bgm_base_db.clamp(-36.0, -3.0) / 20.0),
        false => 1.0_f32,
    };
    let mut mix = voice_buf.clone();

    if let Some(bw) = bgm_wav {
        let (dec, _) = decode_wav_stereo_f32(bw)?;
        let mut bgm = dec.resampled(sr);
        if !bgm.is_empty() {
            let target_bgm_lufs = match has_voice {
                true => -18.0,
                false => -16.0,
            };
            normalize_stereo_bs1770(&mut bgm, target_bgm_lufs, -1.0);
            let duck_env = if has_voice {
                compute_smart_duck_envelope(&voice_buf, total_samples, bgm_duck_db, 0.25, 0.28)
            } else {
                vec![1.0_f32; total_samples]
            };
            let fade_out_samples = ((0.6 * f64::from(sr)) as usize).min(total_samples / 3);
            let bgm_len = bgm.len();
            for (i, &duck) in duck_env.iter().enumerate().take(total_samples) {
                let tail_fade = if fade_out_samples > 0 && i >= total_samples - fade_out_samples {
                    ((total_samples - i) as f32) / (fade_out_samples as f32)
                } else {
                    1.0
                };
                let g = bgm_base_lin * duck * tail_fade;
                let si = i % bgm_len;
                mix.left[i] += bgm.left[si] * g;
                mix.right[i] += bgm.right[si] * g;
            }
        }
    }

    // 3. Mix procedural SFX hits at exact timestamps with gentle stereo width
    for (idx, ev) in sfx_events.iter().enumerate() {
        let sfx = synthesize_sfx_pcm(ev.kind, sr, 0x5346_5800_u64.wrapping_add(idx as u64));
        let start = (ev.time_sec.max(0.0) * f64::from(sr)).round() as usize;
        let lin = 10.0_f32.powf(ev.gain_db.clamp(-30.0, 0.0) / 20.0);
        for (k, &s) in sfx.iter().enumerate() {
            let o = start + k;
            if o < total_samples {
                mix.left[o] += s * lin;
                mix.right[o] += s * lin;
            }
        }
    }

    // 4. Final brick-wall look-ahead True-Peak Limiter (-1.0 dBTP)
    crate::audio::dsp_rack::apply_true_peak_limiter(&mut mix, -1.0, 5.0, 60.0);
    let _ = resample_kaiser_sinc(&[], sr, sr); // keep import active cleanly
    Ok(mix.encode_wav_pcm16())
}

// ── Spectral-Flux Onset & Beat Grid Detector ─────────────────────────────────

/// Analyzes a `.wav` buffer for exact BS.1770-4 LUFS/LRA/True-Peak loudness, silence windows,
/// spectral-flux onsets, and estimated tempo + beat grid timestamps.
pub fn analyze_wav_audio(wav: &[u8]) -> ZStudioResult<AudioAnalysisReport> {
    let (stereo, channels) = decode_wav_stereo_f32(wav)?;
    let loudness = measure_bs1770_loudness(&stereo);
    let dec = stereo.to_mono();
    let sr = dec.sample_rate;
    let duration_sec = dec.duration_sec();

    const WIN: usize = 512;
    const HOP: usize = 256;
    let hop_sec = (HOP as f64) / f64::from(sr.max(1));

    let mut prev_spec = vec![0.0_f32; WIN / 2];
    let mut flux = Vec::new();
    let mut frame_rms = Vec::new();
    let mut pos = 0usize;
    while pos + WIN <= dec.samples.len() {
        let slice = &dec.samples[pos..pos + WIN];
        let mut sq = 0.0_f32;
        for &s in slice {
            sq += s * s;
        }
        frame_rms.push((sq / (WIN as f32)).sqrt());
        let spec = fft_radix2_magnitudes(slice);
        let mut f_val = 0.0_f32;
        for (cur, prev) in spec.iter().zip(prev_spec.iter()) {
            let diff = *cur - *prev;
            if diff > 0.0 {
                f_val += diff;
            }
        }
        flux.push(f_val);
        prev_spec = spec;
        pos += HOP;
    }

    // Adaptive local-mean peak picking for real musical/speech onsets
    let mut onset_times_sec = Vec::new();
    let min_gap_frames = ((0.18 / hop_sec).round() as usize).max(1);
    let mut last_onset = 0usize;
    let mean_flux = if flux.is_empty() {
        0.0
    } else {
        flux.iter().sum::<f32>() / (flux.len() as f32)
    };
    let floor_thresh = (mean_flux * 1.45).max(0.08);

    for i in 2..flux.len().saturating_sub(2) {
        let lo = i.saturating_sub(6);
        let hi = (i + 7).min(flux.len());
        let local_avg = flux[lo..hi].iter().sum::<f32>() / ((hi - lo) as f32);
        let thresh = (local_avg * 1.65).max(floor_thresh);
        if flux[i] > thresh
            && flux[i] >= flux[i - 1]
            && flux[i] > flux[i + 1]
            && (onset_times_sec.is_empty() || i >= last_onset + min_gap_frames)
        {
            onset_times_sec.push(((i as f64) * hop_sec * 1000.0).round() / 1000.0);
            last_onset = i;
        }
    }

    // Autocorrelation over spectral-flux envelope to estimate tempo in [60, 180] BPM
    let min_lag = ((60.0 / 180.0) / hop_sec).round().max(1.0) as usize;
    let max_lag = ((60.0 / 60.0) / hop_sec).round().max((min_lag + 1) as f64) as usize;
    let mut best_lag = min_lag;
    let mut best_corr = -1.0_f64;
    if flux.len() > max_lag + 4 {
        for lag in min_lag..=max_lag {
            let mut acc = 0.0_f64;
            for i in 0..(flux.len() - lag) {
                acc += f64::from(flux[i]) * f64::from(flux[i + lag]);
            }
            if acc > best_corr {
                best_corr = acc;
                best_lag = lag;
            }
        }
    }
    let estimated_bpm = if best_corr > 0.01 {
        ((60.0 / ((best_lag as f64) * hop_sec)) * 10.0).round() / 10.0
    } else {
        120.0
    };
    let beat_period = (60.0 / estimated_bpm.clamp(60.0, 180.0)).max(0.25);
    let first_phase = onset_times_sec.first().copied().unwrap_or(0.0) % beat_period;
    let mut beat_times_sec = Vec::new();
    let mut t = first_phase;
    while t < duration_sec {
        beat_times_sec.push((t * 1000.0).round() / 1000.0);
        t += beat_period;
    }

    // Silence windows (< -38 dBFS RMS for >= 0.35s)
    let mut silence_windows = Vec::new();
    let silence_thresh = 0.012_f32;
    let mut sil_start: Option<usize> = None;
    for (i, &rms) in frame_rms.iter().enumerate() {
        if rms < silence_thresh {
            if sil_start.is_none() {
                sil_start = Some(i);
            }
        } else if let Some(st) = sil_start.take() {
            let dur = ((i - st) as f64) * hop_sec;
            if dur >= 0.35 {
                silence_windows.push(SilenceWindow {
                    start_sec: (((st as f64) * hop_sec) * 1000.0).round() / 1000.0,
                    end_sec: (((i as f64) * hop_sec) * 1000.0).round() / 1000.0,
                });
            }
        }
    }
    if let Some(st) = sil_start {
        let dur = ((frame_rms.len() - st) as f64) * hop_sec;
        if dur >= 0.35 {
            silence_windows.push(SilenceWindow {
                start_sec: (((st as f64) * hop_sec) * 1000.0).round() / 1000.0,
                end_sec: (duration_sec * 1000.0).round() / 1000.0,
            });
        }
    }

    Ok(AudioAnalysisReport {
        sample_rate: sr,
        channels,
        duration_sec: (duration_sec * 1000.0).round() / 1000.0,
        integrated_lufs: loudness.integrated_lufs,
        momentary_max_lufs: loudness.momentary_max_lufs,
        short_term_max_lufs: loudness.short_term_max_lufs,
        loudness_range_lu: loudness.loudness_range_lu,
        peak_dbfs: loudness.sample_peak_dbfs,
        true_peak_dbtp: loudness.true_peak_dbtp,
        estimated_bpm,
        beat_times_sec,
        onset_times_sec,
        silence_windows,
    })
}

// ── Zero-Asset Procedural SFX Synthesizer ────────────────────────────────────

/// Synthesizes crisp studio SFX directly into mono `f32` PCM (`[-1.0, 1.0]`).
pub fn synthesize_sfx_pcm(kind: SfxKind, sample_rate: u32, seed: u64) -> Vec<f32> {
    let sr = f64::from(sample_rate.clamp(8_000, 96_000));
    match kind {
        SfxKind::Whoosh => {
            let len = (sr * 0.34).round() as usize;
            let mut rng = StudioRng::new(seed ^ 0x7768_6F6F);
            let mut out = Vec::with_capacity(len);
            let mut lp = 0.0_f64;
            let mut hp = 0.0_f64;
            let mut prev_in = 0.0_f64;
            for i in 0..len {
                let u = (i as f64) / (len.max(1) as f64);
                let env = (u * std::f64::consts::PI).sin().powf(1.35);
                let white = f64::from(rng.next_f32()) * 2.0 - 1.0;
                // Bandpass cutoff sweeps smoothly up and back down
                let cutoff = 280.0 + 2100.0 * (u * std::f64::consts::PI).sin();
                let a = (TAU * cutoff / sr).clamp(0.01, 0.85);
                lp += a * (white - lp);
                hp = 0.88 * (hp + lp - prev_in);
                prev_in = lp;
                out.push((hp * env * 0.85).clamp(-1.0, 1.0) as f32);
            }
            out
        }
        SfxKind::Pop => {
            let len = (sr * 0.11).round() as usize;
            let mut out = Vec::with_capacity(len);
            let mut phase = 0.0_f64;
            for i in 0..len {
                let u = (i as f64) / (len.max(1) as f64);
                let freq = 140.0 + 420.0 * (-u * 7.5).exp();
                let env = (1.0 - (-u * 45.0).exp()) * (-u * 6.5).exp();
                phase += TAU * freq / sr;
                out.push((phase.sin() * env * 0.80) as f32);
            }
            out
        }
        SfxKind::Click => {
            let len = (sr * 0.025).round() as usize;
            let mut rng = StudioRng::new(seed ^ 0x636C_6963);
            let mut out = Vec::with_capacity(len);
            let mut phase = 0.0_f64;
            for i in 0..len {
                let u = (i as f64) / (len.max(1) as f64);
                let env = (-u * 16.0).exp();
                phase += TAU * 1850.0 / sr;
                let noise = (f64::from(rng.next_f32()) * 2.0 - 1.0) * 0.35;
                out.push(((phase.sin() * 0.65 + noise) * env * 0.75) as f32);
            }
            out
        }
        SfxKind::Chime => {
            let len = (sr * 0.48).round() as usize;
            let mut out = Vec::with_capacity(len);
            for i in 0..len {
                let t = (i as f64) / sr;
                let env = (1.0 - (-t * 140.0).exp()) * (-t * 7.2).exp();
                let sig = (TAU * 880.0 * t).sin() * 0.55
                    + (TAU * 1320.0 * t).sin() * 0.30
                    + (TAU * 2640.0 * t).sin() * 0.15 * (-t * 12.0).exp();
                out.push((sig * env * 0.75) as f32);
            }
            out
        }
        SfxKind::SubDrop => {
            let len = (sr * 0.44).round() as usize;
            let mut out = Vec::with_capacity(len);
            let mut phase = 0.0_f64;
            for i in 0..len {
                let u = (i as f64) / (len.max(1) as f64);
                let freq = 42.0 + 78.0 * (-u * 4.5).exp();
                let env = (1.0 - (-u * 30.0).exp()) * (1.0 - u).powf(1.4);
                phase += TAU * freq / sr;
                out.push((phase.sin() * env * 0.85) as f32);
            }
            out
        }
        SfxKind::Riser => {
            let len = (sr * 0.55).round() as usize;
            let mut out = Vec::with_capacity(len);
            let mut phase = 0.0_f64;
            for i in 0..len {
                let u = (i as f64) / (len.max(1) as f64);
                let freq = 220.0 * 4.0_f64.powf(u);
                let env = u.powf(1.6) * (1.0 - ((u - 0.92).max(0.0) / 0.08).min(1.0));
                phase += TAU * freq / sr;
                out.push(((phase.sin() * 0.7 + (phase * 1.5).sin() * 0.3) * env * 0.70) as f32);
            }
            out
        }
    }
}

// ── Zero-Asset Procedural Soundtrack / Ambient Synthesizer ───────────────────

/// Synthesizes a smooth, musical pure-Rust procedural soundtrack / ambient bed (`-16 LUFS` WAV)
/// for videos rendered without external audio plugins or BGM files.
pub fn synthesize_soundtrack_wav(
    kind: SoundtrackKind,
    duration_sec: f64,
    sample_rate: u32,
    seed: u64,
) -> Vec<u8> {
    let sr_u32 = sample_rate.clamp(8_000, 96_000);
    let sr = f64::from(sr_u32);
    let dur = duration_sec.clamp(0.5, 180.0);
    let total = (dur * sr).round().max(1.0) as usize;
    let fade_in = ((0.25 * sr) as usize).min(total / 4).max(1);
    let fade_out = ((0.55 * sr) as usize).min(total / 3).max(1);

    let mut samples = vec![0.0_f32; total];
    let mut rng = StudioRng::new(seed ^ 0x5354_4B5F);
    let mut lp_state = 0.0_f64;
    let mut lp_state2 = 0.0_f64;

    // Gentle chord progressions (Hz) selected purely by soundtrack table
    const WARM_CHORDS: &[[f64; 3]] = &[
        [174.61, 220.00, 261.63], // Fmaj
        [196.00, 246.94, 293.66], // Gmaj
        [164.81, 196.00, 246.94], // Emin
        [220.00, 261.63, 329.63], // Amin
    ];
    const LOFI_CHORDS: &[[f64; 4]] = &[
        [146.83, 220.00, 261.63, 329.63], // Dm9
        [196.00, 246.94, 293.66, 349.23], // G7
        [130.81, 196.00, 246.94, 293.66], // Cmaj9
        [164.81, 220.00, 261.63, 329.63], // Am7
    ];
    const LULLABY_NOTES: &[f64] = &[523.25, 659.25, 783.99, 659.25, 587.33, 659.25, 523.25, 440.00];

    for (i, slot) in samples.iter_mut().enumerate() {
        let t = (i as f64) / sr;
        let u = (i as f64) / (total as f64);

        let raw = match kind {
            SoundtrackKind::WarmAmbient => {
                let chord_idx = ((t / 2.5).floor() as usize) % WARM_CHORDS.len();
                let chord = WARM_CHORDS[chord_idx];
                let breathe = 0.78 + 0.22 * (TAU * 0.22 * t).sin();
                let shimmer = 0.14 * (TAU * (chord[2] * 2.0) * t).sin() * (0.5 + 0.5 * (TAU * 0.35 * t).sin());
                let pad = (TAU * chord[0] * t).sin() * 0.42
                    + (TAU * (chord[1] * 1.002) * t).sin() * 0.30
                    + (TAU * (chord[2] * 0.998) * t).sin() * 0.24
                    + shimmer;
                pad * breathe
            }
            SoundtrackKind::LofiPad => {
                let chord_idx = ((t / 2.0).floor() as usize) % LOFI_CHORDS.len();
                let chord = LOFI_CHORDS[chord_idx];
                let wow = 1.0 + 0.0025 * (TAU * 0.7 * t).sin();
                let mut sum = 0.0_f64;
                for (n_idx, &f) in chord.iter().enumerate() {
                    let f_w = f * wow;
                    sum += ((TAU * f_w * t).sin() * 0.75 + (TAU * f_w * 2.0 * t).sin() * 0.15)
                        * (0.30 - 0.03 * (n_idx as f64));
                }
                // Soft vinyl warmth (low-passed noise)
                let white = f64::from(rng.next_f32()) * 2.0 - 1.0;
                lp_state += 0.06 * (white - lp_state);
                let beat_phase = (t * 1.4).fract();
                let soft_pulse = 1.0 - 0.18 * (-beat_phase * 7.0).exp();
                (sum * soft_pulse) + lp_state * 0.045
            }
            SoundtrackKind::PurrLullaby => {
                // Organic breathing feline purr (~26 Hz fundamental + warm harmonic rumble)
                // synced to a ~0.28 Hz breath cycle + sparse music-box chime notes.
                let breath = 0.5 + 0.5 * (TAU * 0.28 * t - std::f64::consts::FRAC_PI_2).sin();
                let purr_env = 0.32 + 0.68 * breath.powf(1.3);
                let purr_f0 = 25.5 + 1.5 * breath;
                let purr = (TAU * purr_f0 * t).sin() * 0.45
                    + (TAU * purr_f0 * 2.0 * t).sin() * 0.32
                    + (TAU * purr_f0 * 3.0 * t).sin() * 0.20
                    + (TAU * purr_f0 * 4.0 * t).sin() * 0.10;
                // Soft filtered breath texture
                let white = f64::from(rng.next_f32()) * 2.0 - 1.0;
                lp_state += 0.045 * (white - lp_state);
                let breath_air = lp_state * (0.08 + 0.14 * breath);
                // Delicate warm lullaby celesta notes every 1.25s
                let step = 1.25_f64;
                let note_idx = ((t / step).floor() as usize) % LULLABY_NOTES.len();
                let local_t = t % step;
                let note_env = (1.0 - (-local_t * 60.0).exp()) * (-local_t * 2.4).exp();
                let nf = LULLABY_NOTES[note_idx];
                let chime = ((TAU * nf * t).sin() * 0.70 + (TAU * nf * 2.0 * t).sin() * 0.16)
                    * note_env
                    * 0.30;
                // Warm low cushion drone (C3 + G3)
                let pad = ((TAU * 130.81 * t).sin() * 0.22 + (TAU * 196.00 * t).sin() * 0.14)
                    * (0.75 + 0.25 * breath);
                purr * purr_env * 0.58 + breath_air + chime + pad
            }
            SoundtrackKind::PulseSynth => {
                // Crisp modern 116 BPM tech pulse bass + gentle arpeggio
                let beat_sec = 60.0 / 116.0;
                let beat_pos = (t / beat_sec).fract();
                let step_idx = ((t / (beat_sec * 0.5)).floor() as usize) % 8;
                const ARP: &[f64] = &[220.0, 261.63, 329.63, 392.0, 329.63, 261.63, 293.66, 329.63];
                let bass_f = match (step_idx / 4) % 2 {
                    0 => 55.0,
                    _ => 65.41,
                };
                let kick_env = (-beat_pos * 12.0).exp();
                let kick = (TAU * (46.0 + 70.0 * (-beat_pos * 18.0).exp()) * beat_pos).sin()
                    * kick_env
                    * 0.42;
                let sidechain = 0.45 + 0.55 * (1.0 - (-beat_pos * 8.0).exp());
                let bass = ((TAU * bass_f * t).sin() * 0.6 + (TAU * bass_f * 2.0 * t).sin() * 0.25)
                    * sidechain
                    * 0.42;
                let arp_local = (t % (beat_sec * 0.5)) / (beat_sec * 0.5);
                let arp_env = (1.0 - (-arp_local * 40.0).exp()) * (-arp_local * 5.0).exp();
                let arp = (TAU * ARP[step_idx] * t).sin() * arp_env * 0.28;
                kick + bass + arp
            }
            SoundtrackKind::CinematicSwell => {
                // Slow orchestral-like fifths + harmonic bloom rising across the clip
                let swell = (0.35 + 0.65 * (u * std::f64::consts::PI).sin().powf(0.85))
                    * (0.85 + 0.15 * (TAU * 0.35 * t).sin());
                let sub = (TAU * 65.41 * t).sin() * 0.42;
                let fifth = (TAU * 98.00 * t).sin() * 0.28 + (TAU * 130.81 * t).sin() * 0.26;
                let highs = ((TAU * 261.63 * t).sin() * 0.18 + (TAU * 392.00 * t).sin() * 0.14)
                    * (0.3 + 0.7 * u);
                (sub + fifth + highs) * swell
            }
            SoundtrackKind::SoftRain => {
                // Two-stage low-pass pink/rain noise + occasional soft distant droplet chimes
                let white = f64::from(rng.next_f32()) * 2.0 - 1.0;
                lp_state += 0.14 * (white - lp_state);
                lp_state2 += 0.035 * (lp_state - lp_state2);
                let mod_env = 0.78 + 0.22 * (TAU * 0.17 * t).sin();
                let bed = (lp_state * 0.38 + lp_state2 * 0.95) * mod_env;
                let cushion = (TAU * 146.83 * t).sin() * 0.10 + (TAU * 220.00 * t).sin() * 0.07;
                bed + cushion
            }
        };

        let in_env = match i < fade_in {
            true => (i as f64) / (fade_in as f64),
            false => 1.0,
        };
        let out_env = match i >= total.saturating_sub(fade_out) {
            true => ((total - i) as f64) / (fade_out as f64),
            false => 1.0,
        };
        *slot = (raw * in_env * out_env).clamp(-1.0, 1.0) as f32;
    }

    normalize_lufs_with_limiter(&mut samples, sr_u32, -16.0);
    encode_mono_f32_to_wav(&samples, sr_u32)
}
