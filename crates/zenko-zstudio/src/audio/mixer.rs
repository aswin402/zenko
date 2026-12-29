//! FilmCraft-inspired 48 kHz Stereo Multi-Track & Submix Bus Audio Mixer.
//!
//! Features:
//! - Exact rational `Tick` clip placement + Kaiser-sinc resampling to 48 kHz broadcast stereo
//! - Pitch-preserving WSOLA time-stretch (`maintain_pitch: true`)
//! - Constant-power `-3 dB` center-law stereo panning (`constant_power_pan_gains`)
//! - `ConstantGain`, `ConstantPower` (sin/cos), and `Exponential` clip fade curves
//! - Multi-bus routing (`Tracks -> Submix Buses -> Master`), Mute/Solo, and Smart Voice Auto-Ducking
//! - Broadcast BS.1770-4 / EBU R128 loudness normalization + brick-wall look-ahead True-Peak Limiting

use crate::audio::dsp_rack::{
    AudioFxOp, apply_audio_fx_stack, fx_stack_offline_delay_samples,
};
use crate::audio::loudness::{
    LoudnessReport, StereoAudio, compute_smart_duck_envelope, decode_wav_stereo_f32,
    measure_bs1770_loudness, normalize_stereo_bs1770,
};
use crate::audio::stretch_sync::wsola_time_stretch_stereo;
use crate::audio::timebase::Tick;
use crate::audio::{
    BROADCAST_SAMPLE_RATE, MAX_CLIPS_PER_TRACK, MAX_MIX_DURATION_SEC, MAX_MIXER_TRACKS,
    MAX_WAV_SAMPLE_RATE, MIN_WAV_SAMPLE_RATE, PARAM_BLOCK_SAMPLES,
};
use crate::error::{ZStudioError, ZStudioResult};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

/// Clip fade-in / fade-out shaping curve.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioFadeCurve {
    ConstantGain,
    #[default]
    ConstantPower,
    Exponential,
}

impl AudioFadeCurve {
    #[inline]
    pub fn eval(self, t: f32) -> f32 {
        let u = t.clamp(0.0, 1.0);
        match self {
            Self::ConstantGain => u,
            Self::ConstantPower => (u * FRAC_PI_2).sin(),
            Self::Exponential => {
                if u <= 1e-4 {
                    0.0
                } else {
                    (10.0_f32.powf(2.0 * (u - 1.0)) - 0.01) / 0.99
                }
            }
        }
    }
}

/// Semantic role of a mixer track (tracks marked `Voice` automatically feed Smart Auto-Ducking!).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioTrackRole {
    Voice,
    #[default]
    Music,
    Sfx,
    Ambience,
}

/// Constant-power `-3 dB` unity-center stereo pan law (`pan in [-1.0, 1.0]`).
#[inline]
pub fn constant_power_pan_gains(pan: f32) -> (f32, f32) {
    let p = pan.clamp(-1.0, 1.0);
    // Unity center: at p = 0 -> (1.0, 1.0); hard left -> (sqrt(2), 0.0) clamped cleanly to (1.0, 0.0)
    let angle = (p + 1.0) * 0.5 * FRAC_PI_2;
    let l = (angle.cos() * std::f32::consts::SQRT_2).min(1.0);
    let r = (angle.sin() * std::f32::consts::SQRT_2).min(1.0);
    (l, r)
}

#[derive(Debug, Clone, Default)]
pub struct AudioMixClip {
    /// Raw WAV audio bytes (populated by caller or tool handler from jailed workspace/hub path).
    pub wav_bytes: Vec<u8>,
    /// Start position on the mix timeline in seconds.
    pub start_sec: f64,
    /// Offset into source media in seconds (`source_in`).
    pub source_in_sec: f64,
    /// Optional clip duration override on timeline in seconds (defaults to remaining source length).
    pub duration_sec: Option<f64>,
    pub gain_db: f32,
    pub pan: f32,
    /// Playback speed (`0.25..=4.0`, default `1.0`).
    pub speed: f64,
    /// When true (default), uses WSOLA pitch-preserving time-stretch when `speed != 1.0`.
    pub maintain_pitch: bool,
    pub fade_in_sec: f32,
    pub fade_out_sec: f32,
    pub fade_curve: AudioFadeCurve,
    pub loop_clip: bool,
    pub fx: Vec<AudioFxOp>,
}

/// Keyframe point on a 64-sample block-invariant audio parameter automation curve.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AudioAutomationPoint {
    pub time_sec: f64,
    pub value: f32,
}

/// Piece-wise linear automation lane evaluated strictly on `PARAM_BLOCK_SAMPLES` (64-sample)
/// boundaries with smooth per-sample interpolation (bit-invariant across chunk sizes, zero zipper noise).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AudioAutomationCurve {
    pub points: Vec<AudioAutomationPoint>,
}

impl AudioAutomationCurve {
    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    #[inline]
    pub fn sample_at(&self, time_sec: f64, fallback: f32) -> f32 {
        if self.points.is_empty() {
            return fallback;
        }
        if self.points.len() == 1 || time_sec <= self.points[0].time_sec {
            return self.points[0].value;
        }
        if let Some(last) = self.points.last()
            && time_sec >= last.time_sec
        {
            return last.value;
        }
        let idx = self.points.partition_point(|p| p.time_sec <= time_sec).max(1);
        let a = self.points[idx - 1];
        let b = self.points[idx];
        let t = ((time_sec - a.time_sec) / (b.time_sec - a.time_sec).max(1e-6)).clamp(0.0, 1.0)
            as f32;
        a.value + (b.value - a.value) * t
    }
}

/// Shifts a stereo buffer forward in time by `delay_samples` for exact Plugin Delay Compensation (PDC).
fn apply_pdc_delay(buf: &mut StereoAudio, delay_samples: usize) {
    let n = buf.len();
    if delay_samples == 0 || n == 0 {
        return;
    }
    if delay_samples >= n {
        buf.left.fill(0.0);
        buf.right.fill(0.0);
        return;
    }
    buf.left.copy_within(0..n - delay_samples, delay_samples);
    buf.right.copy_within(0..n - delay_samples, delay_samples);
    buf.left[..delay_samples].fill(0.0);
    buf.right[..delay_samples].fill(0.0);
}

#[derive(Debug, Clone, Default)]
pub struct AudioMixTrack {
    pub id: String,
    /// Optional submix bus ID (`None` or `"master"` routes directly to Master).
    pub bus: Option<String>,
    pub role: AudioTrackRole,
    pub gain_db: f32,
    pub pan: f32,
    /// Optional 64-sample block-invariant volume ride automation curve (in dB).
    pub gain_automation: Option<AudioAutomationCurve>,
    /// Optional 64-sample block-invariant pan ride automation curve (`-1.0..=1.0`).
    pub pan_automation: Option<AudioAutomationCurve>,
    /// Optional causal latency (in samples) already present on this track (e.g. hardware insert or
    /// pre-delayed stem) so Plugin Delay Compensation (PDC) aligns all parallel tracks sample-accurately.
    pub latency_samples: usize,
    pub mute: bool,
    pub solo: bool,
    /// When set (e.g. `-12.0`), automatically ducks this track smoothly under active `Voice` tracks!
    pub duck_under_voice_db: Option<f32>,
    pub duck_sensitivity: f32,
    pub duck_fade_sec: f32,
    pub fx: Vec<AudioFxOp>,
    pub clips: Vec<AudioMixClip>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AudioMixBus {
    pub id: String,
    #[serde(default)]
    pub gain_db: f32,
    #[serde(default)]
    pub pan: f32,
    #[serde(default)]
    pub fx: Vec<AudioFxOp>,
}

#[derive(Debug, Clone)]
pub struct AudioMixSpec {
    pub sample_rate: u32,
    pub duration_sec: Option<f64>,
    pub target_lufs: Option<f64>,
    pub true_peak_ceiling_dbtp: f32,
    pub master_fx: Vec<AudioFxOp>,
    pub buses: Vec<AudioMixBus>,
    pub tracks: Vec<AudioMixTrack>,
}

impl Default for AudioMixSpec {
    fn default() -> Self {
        Self {
            sample_rate: BROADCAST_SAMPLE_RATE,
            duration_sec: None,
            target_lufs: Some(-16.0),
            true_peak_ceiling_dbtp: -1.0,
            master_fx: Vec::new(),
            buses: Vec::new(),
            tracks: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioMixReceipt {
    pub sample_rate: u32,
    pub channels: u16,
    pub duration_sec: f64,
    pub track_count: usize,
    pub bus_count: usize,
    pub bytes: usize,
    pub loudness: LoudnessReport,
}

/// Renders a multi-track 48 kHz stereo audio mix with submix buses, per-clip/track/bus/master
/// DSP racks, WSOLA time-stretch, smart voice auto-ducking, and BS.1770-4 broadcast mastering.
pub fn render_audio_mix(spec: &AudioMixSpec) -> ZStudioResult<(Vec<u8>, AudioMixReceipt)> {
    if spec.tracks.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "audio mix requires at least one track",
            "Provide one or more tracks with WAV clips in `tracks`.",
        ));
    }
    if spec.tracks.len() > MAX_MIXER_TRACKS {
        return Err(ZStudioError::SceneLimit {
            message: format!("audio mix exceeds max {MAX_MIXER_TRACKS} tracks"),
        });
    }

    let sr = spec
        .sample_rate
        .clamp(MIN_WAV_SAMPLE_RATE, MAX_WAV_SAMPLE_RATE);
    let any_solo = spec.tracks.iter().any(|t| t.solo);

    // 1. Decode all clips & infer total mix duration via exact integer `Tick` math
    struct DecodedClipReady {
        audio: StereoAudio,
        start_sample: usize,
        clip_len: usize,
        gain_lin: f32,
        pan_l: f32,
        pan_r: f32,
        fade_in_samples: usize,
        fade_out_samples: usize,
        fade_curve: AudioFadeCurve,
        loop_clip: bool,
    }

    let mut track_clips: Vec<Vec<DecodedClipReady>> = Vec::with_capacity(spec.tracks.len());
    let mut inferred_end_tick = Tick::ZERO;

    for track in &spec.tracks {
        if track.clips.len() > MAX_CLIPS_PER_TRACK {
            return Err(ZStudioError::SceneLimit {
                message: format!(
                    "track `{}` exceeds max {MAX_CLIPS_PER_TRACK} clips",
                    track.id
                ),
            });
        }
        let mut ready = Vec::with_capacity(track.clips.len());
        let active_track = !track.mute && (!any_solo || track.solo);
        if !active_track {
            track_clips.push(ready);
            continue;
        }
        for clip in &track.clips {
            if clip.wav_bytes.is_empty() {
                continue;
            }
            let (decoded, _) = decode_wav_stereo_f32(&clip.wav_bytes)?;
            let mut buf = decoded.resampled(sr);
            // Slice from source_in_sec
            let src_in_tick = Tick::from_secs_f64(clip.source_in_sec.max(0.0));
            let src_in_s = (src_in_tick.to_samples_floor(sr).max(0) as usize).min(buf.len());
            if src_in_s > 0 {
                buf.left.drain(0..src_in_s);
                buf.right.drain(0..src_in_s);
            }
            let spd = if clip.speed > 0.01 {
                clip.speed.clamp(0.25, 4.0)
            } else {
                1.0
            };
            if (spd - 1.0).abs() > 1e-3 {
                buf = if clip.maintain_pitch {
                    wsola_time_stretch_stereo(&buf, spd)
                } else {
                    let virt_sr = ((f64::from(sr) * spd).round() as u32)
                        .clamp(MIN_WAV_SAMPLE_RATE, MAX_WAV_SAMPLE_RATE);
                    let mut raw = buf;
                    raw.sample_rate = virt_sr;
                    raw.resampled(sr)
                };
            }
            if !clip.fx.is_empty() {
                apply_audio_fx_stack(&mut buf, &clip.fx);
            }

            let start_tick = Tick::from_secs_f64(clip.start_sec.max(0.0));
            let start_sample = start_tick.to_samples_floor(sr).max(0) as usize;
            let clip_dur_tick = match clip.duration_sec {
                Some(d) => Tick::from_secs_f64(d.clamp(0.01, MAX_MIX_DURATION_SEC)),
                None => Tick::from_samples(buf.len() as i64, sr),
            };
            let clip_len = clip_dur_tick.to_samples_round(sr).max(1) as usize;
            let end_tick = start_tick.saturating_add(clip_dur_tick);
            if end_tick > inferred_end_tick {
                inferred_end_tick = end_tick;
            }

            let (pan_l, pan_r) = constant_power_pan_gains(clip.pan);
            let gain_lin = 10.0_f32.powf(clip.gain_db.clamp(-60.0, 24.0) / 20.0);
            let fade_in_samples = ((f64::from(clip.fade_in_sec.max(0.0)) * f64::from(sr)).round()
                as usize)
                .min(clip_len / 2);
            let fade_out_samples = ((f64::from(clip.fade_out_sec.max(0.0)) * f64::from(sr)).round()
                as usize)
                .min(clip_len / 2);

            ready.push(DecodedClipReady {
                audio: buf,
                start_sample,
                clip_len,
                gain_lin,
                pan_l,
                pan_r,
                fade_in_samples,
                fade_out_samples,
                fade_curve: clip.fade_curve,
                loop_clip: clip.loop_clip,
            });
        }
        track_clips.push(ready);
    }

    let final_dur_sec = spec
        .duration_sec
        .unwrap_or_else(|| inferred_end_tick.to_secs_f64())
        .clamp(0.1, MAX_MIX_DURATION_SEC);
    let total_samples = (Tick::from_secs_f64(final_dur_sec)
        .to_samples_round(sr)
        .max(1)) as usize;

    // 2. Render each track buffer + accumulate combined Voice sidechain sum
    let mut track_buffers: Vec<StereoAudio> = Vec::with_capacity(spec.tracks.len());
    let mut voice_bus = StereoAudio::silence(total_samples, sr);
    let mut has_voice = false;

    for (t_idx, track) in spec.tracks.iter().enumerate() {
        let mut tbuf = StereoAudio::silence(total_samples, sr);
        for clip in &track_clips[t_idx] {
            let src_len = clip.audio.len();
            if src_len == 0 {
                continue;
            }
            let write_end = (clip.start_sample + clip.clip_len).min(total_samples);
            for out_i in clip.start_sample..write_end {
                let rel = out_i - clip.start_sample;
                let src_i = if clip.loop_clip {
                    rel % src_len
                } else if rel < src_len {
                    rel
                } else {
                    break;
                };
                let mut fade = 1.0_f32;
                if clip.fade_in_samples > 0 && rel < clip.fade_in_samples {
                    fade *= clip
                        .fade_curve
                        .eval((rel as f32) / (clip.fade_in_samples as f32));
                }
                let rem = clip.clip_len.saturating_sub(rel);
                if clip.fade_out_samples > 0 && rem <= clip.fade_out_samples {
                    fade *= clip
                        .fade_curve
                        .eval((rem as f32) / (clip.fade_out_samples as f32));
                }
                let g = clip.gain_lin * fade;
                tbuf.left[out_i] += clip.audio.left[src_i] * g * clip.pan_l;
                tbuf.right[out_i] += clip.audio.right[src_i] * g * clip.pan_r;
            }
        }

        if !track.fx.is_empty() {
            apply_audio_fx_stack(&mut tbuf, &track.fx);
        }

        // Exact 64-sample block-invariant gain & pan automation (zero zipper noise, chunk-cut invariant!)
        let has_auto = track.gain_automation.as_ref().is_some_and(|c| !c.is_empty())
            || track.pan_automation.as_ref().is_some_and(|c| !c.is_empty());
        if has_auto {
            let inv_sr = 1.0 / f64::from(sr);
            let mut pos = 0usize;
            while pos < total_samples {
                let end = (pos + PARAM_BLOCK_SAMPLES).min(total_samples);
                let block_len = (end - pos).max(1) as f32;
                let t0 = pos as f64 * inv_sr;
                let t1 = end as f64 * inv_sr;
                let db0 = track
                    .gain_automation
                    .as_ref()
                    .map_or(track.gain_db, |c| c.sample_at(t0, track.gain_db));
                let db1 = track
                    .gain_automation
                    .as_ref()
                    .map_or(track.gain_db, |c| c.sample_at(t1, track.gain_db));
                let p0 = track
                    .pan_automation
                    .as_ref()
                    .map_or(track.pan, |c| c.sample_at(t0, track.pan));
                let p1 = track
                    .pan_automation
                    .as_ref()
                    .map_or(track.pan, |c| c.sample_at(t1, track.pan));
                let g0 = 10.0_f32.powf(db0.clamp(-60.0, 24.0) / 20.0);
                let g1 = 10.0_f32.powf(db1.clamp(-60.0, 24.0) / 20.0);
                let (pl0, pr0) = constant_power_pan_gains(p0);
                let (pl1, pr1) = constant_power_pan_gains(p1);
                let gl0 = g0 * pl0;
                let gl1 = g1 * pl1;
                let gr0 = g0 * pr0;
                let gr1 = g1 * pr1;
                for i in pos..end {
                    let frac = (i - pos) as f32 / block_len;
                    tbuf.left[i] *= gl0 + (gl1 - gl0) * frac;
                    tbuf.right[i] *= gr0 + (gr1 - gr0) * frac;
                }
                pos = end;
            }
        } else {
            let t_gain = 10.0_f32.powf(track.gain_db.clamp(-60.0, 24.0) / 20.0);
            let (t_pl, t_pr) = constant_power_pan_gains(track.pan);
            for i in 0..total_samples {
                tbuf.left[i] *= t_gain * t_pl;
                tbuf.right[i] *= t_gain * t_pr;
            }
        }

        if track.role == AudioTrackRole::Voice && !track.mute && (!any_solo || track.solo) {
            has_voice = true;
            for i in 0..total_samples {
                voice_bus.left[i] += tbuf.left[i];
                voice_bus.right[i] += tbuf.right[i];
            }
        }
        track_buffers.push(tbuf);
    }

    // 3. Apply FilmCraft Smart Auto-Ducking to any non-voice track requesting `duck_under_voice_db`
    if has_voice {
        for (track, tbuf) in spec.tracks.iter().zip(track_buffers.iter_mut()) {
            if track.role != AudioTrackRole::Voice
                && let Some(duck_db) = track.duck_under_voice_db
                && duck_db < -0.1
            {
                let fade = if track.duck_fade_sec > 0.01 {
                    track.duck_fade_sec
                } else {
                    0.25
                };
                let env = compute_smart_duck_envelope(
                    &voice_bus,
                    total_samples,
                    duck_db,
                    track.duck_sensitivity,
                    fade,
                );
                for (i, &g) in env.iter().enumerate() {
                    tbuf.left[i] *= g;
                    tbuf.right[i] *= g;
                }
            }
        }
    }

    // 4. Automatic Plugin Delay Compensation (PDC) + Submix Bus -> Master routing.
    // Built-in offline FX ops are already zero-latency phase-compensated (`offline_buffer_delay_samples == 0`),
    // while any explicit causal track `latency_samples` (or future causal FX) automatically delays shorter
    // parallel paths so parallel tracks sum in exact sample-accurate phase lock.
    let track_latencies: Vec<usize> = spec
        .tracks
        .iter()
        .map(|t| t.latency_samples.saturating_add(fx_stack_offline_delay_samples(&t.fx, sr)))
        .collect();
    let mut bus_latencies: HashMap<&str, usize> = HashMap::new();
    for bus in &spec.buses {
        bus_latencies.insert(bus.id.as_str(), fx_stack_offline_delay_samples(&bus.fx, sr));
    }
    let track_total_latency: Vec<usize> = spec
        .tracks
        .iter()
        .enumerate()
        .map(|(idx, t)| {
            let bus_lat = t
                .bus
                .as_deref()
                .and_then(|b| bus_latencies.get(b).copied())
                .unwrap_or(0);
            track_latencies[idx].saturating_add(bus_lat)
        })
        .collect();
    let max_pdc_latency = track_total_latency.iter().copied().max().unwrap_or(0);

    let mut bus_map: HashMap<&str, StereoAudio> = HashMap::new();
    for bus in &spec.buses {
        bus_map.insert(bus.id.as_str(), StereoAudio::silence(total_samples, sr));
    }
    let mut master = StereoAudio::silence(total_samples, sr);

    for (idx, (track, mut tbuf)) in spec.tracks.iter().zip(track_buffers.into_iter()).enumerate() {
        let pad = max_pdc_latency.saturating_sub(track_total_latency[idx]);
        if pad > 0 {
            apply_pdc_delay(&mut tbuf, pad);
        }
        let dest = track
            .bus
            .as_deref()
            .filter(|b| !b.is_empty() && !b.eq_ignore_ascii_case("master"))
            .and_then(|b| bus_map.get_mut(b))
            .unwrap_or(&mut master);
        for i in 0..total_samples {
            dest.left[i] += tbuf.left[i];
            dest.right[i] += tbuf.right[i];
        }
    }

    for bus in &spec.buses {
        if let Some(mut bbuf) = bus_map.remove(bus.id.as_str()) {
            if !bus.fx.is_empty() {
                apply_audio_fx_stack(&mut bbuf, &bus.fx);
            }
            let bg = 10.0_f32.powf(bus.gain_db.clamp(-60.0, 24.0) / 20.0);
            let (bpl, bpr) = constant_power_pan_gains(bus.pan);
            for i in 0..total_samples {
                master.left[i] += bbuf.left[i] * bg * bpl;
                master.right[i] += bbuf.right[i] * bg * bpr;
            }
        }
    }

    // 5. Master FX rack + BS.1770-4 Loudness Normalization + Brick-Wall Look-Ahead True-Peak Limiter
    if !spec.master_fx.is_empty() {
        apply_audio_fx_stack(&mut master, &spec.master_fx);
    }
    if let Some(target_lufs) = spec.target_lufs {
        normalize_stereo_bs1770(&mut master, target_lufs, spec.true_peak_ceiling_dbtp);
    } else {
        crate::audio::dsp_rack::apply_true_peak_limiter(
            &mut master,
            spec.true_peak_ceiling_dbtp,
            5.0,
            60.0,
        );
    }

    let loudness = measure_bs1770_loudness(&master);
    let wav = master.encode_wav_pcm16();
    let receipt = AudioMixReceipt {
        sample_rate: sr,
        channels: 2,
        duration_sec: (master.duration_sec() * 1000.0).round() / 1000.0,
        track_count: spec.tracks.len(),
        bus_count: spec.buses.len(),
        bytes: wav.len(),
        loudness,
    };
    Ok((wav, receipt))
}
