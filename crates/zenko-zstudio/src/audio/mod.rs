//! FilmCraft-inspired 48 kHz Broadcast Stereo Audio DSP, Multi-Bus Mixer, Exact Rational Timebase,
//! ITU-R BS.1770-4 Loudness Metering, WSOLA Pitch-Preserving Time-Stretch & GCC-PHAT-β Sync
//! (100% pure Rust, zero external crate dependencies, zero `.unwrap()`/`.expect()` in production paths).
//!
//! Modular architecture:
//! - `timebase`: Exact integer `Tick(i64)` at `254_016_000_000` ticks/sec + `RationalFrameRate` + SMPTE formatting
//! - `loudness`: Planar stereo `StereoAudio`, Kaiser-windowed sinc resampler, 4× polyphase BS.1770-4
//!   True-Peak interpolator, exact two-stage gated BS.1770-4 / EBU R128 LUFS & LRA meter, and Smart Auto-Ducking
//! - `dsp_rack`: RBJ `f64` Transposed Direct Form II Parametric EQ, Soft-Knee Compressor, Gate/Expander,
//!   Monotonic-Deque Brick-Wall Look-Ahead True-Peak Limiter, Speech Enhance, DeEsser, DeHum,
//!   STFT Minimum-Statistics DeNoise, Statistical DeReverb, and Mid/Side Stereo Width
//! - `stretch_sync`: WSOLA pitch-preserving stereo time-stretch, two-stage GCC-PHAT-β waveform sync,
//!   and multi-band Radix-2 FFT audio reactivity (`SubBass`, `Bass`, `Mid`, `Treble`)
//! - `mixer`: 48 kHz stereo multi-track & submix bus mixer with constant-power panning, fade curves,
//!   block-cut invariant processing, smart voice ducking, and broadcast mastering

pub mod dsp_rack;
pub mod loudness;
pub mod mixer;
pub mod stretch_sync;
pub mod timebase;

pub use dsp_rack::{
    AudioFxOp, BiquadF64, BiquadKind, EqBandSpec, apply_audio_fx_op, apply_audio_fx_stack,
    fx_stack_latency_samples,
};
pub use loudness::{
    LoudnessReport, StereoAudio, compute_smart_duck_envelope, decode_wav_stereo_f32,
    measure_bs1770_loudness, measure_true_peak_linear, normalize_stereo_bs1770,
    resample_kaiser_sinc,
};
pub use mixer::{
    AudioAutomationCurve, AudioAutomationPoint, AudioFadeCurve, AudioMixBus, AudioMixClip,
    AudioMixReceipt, AudioMixSpec, AudioMixTrack, AudioTrackRole, constant_power_pan_gains,
    render_audio_mix,
};
pub use stretch_sync::{
    AudioBandKind, MultiBandEnvelope, WaveformSyncResult, extract_multiband_at,
    sample_audio_band_at, sync_audio_gcc_phat, wsola_time_stretch_stereo,
};
pub use timebase::{RationalFrameRate, TICKS_PER_SECOND, Tick, TimeRange};

/// Broadcast stereo audio constants (centralized, zero magic numbers).
pub const BROADCAST_SAMPLE_RATE: u32 = 48_000;
pub const PARAM_BLOCK_SAMPLES: usize = 64;
pub const MAX_MIXER_TRACKS: usize = 32;
pub const MAX_CLIPS_PER_TRACK: usize = 128;
pub const MAX_AUDIO_FX_PER_STRIP: usize = 16;
pub const MAX_MIX_DURATION_SEC: f64 = 600.0;
pub const MAX_WAV_SAMPLE_RATE: u32 = 192_000;
pub const MIN_WAV_SAMPLE_RATE: u32 = 8_000;
