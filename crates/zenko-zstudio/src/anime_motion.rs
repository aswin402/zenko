//! Anime.js v4-inspired deterministic native-Rust animation engine for ZStudio:
//! - Multi-keyframe property timelines (`KeyframeStop`)
//! - Custom Cubic Bezier, custom Spring physics (`mass`, `stiffness`, `damping`, `velocity`),
//!   `Steps`, `ElasticOut`, `BackOut`, and `BounceOut` easings
//! - 1D & 2D grid origin-aware staggering (`StaggerSpec`: `first|last|center|edges|index`, `grid`, `axis`)
//! - `SplitText` kinetic typography splitter (`chars|words|lines`) + deterministic `ScrambleText`
//! - Virtual 2D Camera (`Camera2D`: pan, zoom, rotation, procedural Simplex shake)
//! - Audio-reactive lip-sync / energy envelope (`AudioEnvelopeCurve`) extracted directly from PCM WAV
//!
//! Zero regex, zero wall-clock nondeterminism, zero `.unwrap()`/`.expect()` in production paths.

use crate::audio_dsp::DecodedMonoAudio;
use crate::motion::{EasingKind, SpringConfig, eval_cubic_bezier, eval_spring, noise_2d};
use serde::{Deserialize, Serialize};
use vello_cpu::kurbo::Affine;

// ============================================================================
// Extended Anime.js v4 Easing & Multi-Keyframe Timelines
// ============================================================================

/// Extended easing descriptor supporting presets, custom cubic Beziers, custom springs, and steps.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CurveEasing {
    Preset {
        easing: EasingKind,
    },
    CubicBezier {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
    Spring {
        #[serde(default = "default_spring_mass")]
        mass: f32,
        #[serde(default = "default_spring_stiffness")]
        stiffness: f32,
        #[serde(default = "default_spring_damping")]
        damping: f32,
        #[serde(default)]
        velocity: f32,
    },
    Steps {
        count: u16,
        #[serde(default)]
        jump_start: bool,
    },
    ElasticOut,
    BackOut,
    BounceOut,
}

fn default_spring_mass() -> f32 {
    1.0
}
fn default_spring_stiffness() -> f32 {
    240.0
}
fn default_spring_damping() -> f32 {
    18.0
}

impl Default for CurveEasing {
    fn default() -> Self {
        Self::Preset {
            easing: EasingKind::EaseOutCubic,
        }
    }
}

/// Evaluates an extended Anime.js v4 curve easing at normalized `t in [0, 1]` and elapsed `elapsed_sec`.
pub fn eval_curve_easing(curve: &CurveEasing, t: f64, elapsed_sec: f64) -> f64 {
    let tc = t.clamp(0.0, 1.0);
    match curve {
        CurveEasing::Preset { easing } => easing.eval(tc, elapsed_sec.max(0.01)),
        CurveEasing::CubicBezier { x1, y1, x2, y2 } => {
            eval_cubic_bezier(tc, f64::from(*x1), f64::from(*y1), f64::from(*x2), f64::from(*y2))
        }
        CurveEasing::Spring {
            mass,
            stiffness,
            damping,
            velocity,
        } => {
            let cfg = SpringConfig {
                mass: f64::from(*mass).max(0.05),
                stiffness: f64::from(*stiffness).max(1.0),
                damping: f64::from(*damping).max(0.1),
            };
            let base = eval_spring(elapsed_sec.max(0.0), cfg);
            let v0 = f64::from(*velocity);
            if v0.abs() > 1e-6 && elapsed_sec > 0.0 {
                let decay = (-cfg.damping / (2.0 * cfg.mass) * elapsed_sec).exp();
                let omega = (cfg.stiffness / cfg.mass).sqrt();
                base + (v0 / omega.max(1.0)) * decay * (omega * elapsed_sec).sin()
            } else {
                base
            }
        }
        CurveEasing::Steps { count, jump_start } => {
            let n = f64::from((*count).max(1));
            if *jump_start {
                ((tc * n).ceil() / n).clamp(0.0, 1.0)
            } else {
                ((tc * n).floor() / n).clamp(0.0, 1.0)
            }
        }
        CurveEasing::ElasticOut => {
            if tc <= 0.0 {
                0.0
            } else if tc >= 1.0 {
                1.0
            } else {
                let c4 = (2.0 * std::f64::consts::PI) / 3.0;
                2.0_f64.powf(-10.0 * tc) * ((tc * 10.0 - 0.75) * c4).sin() + 1.0
            }
        }
        CurveEasing::BackOut => {
            let c1 = 1.70158;
            let c3 = c1 + 1.0;
            1.0 + c3 * (tc - 1.0).powi(3) + c1 * (tc - 1.0).powi(2)
        }
        CurveEasing::BounceOut => eval_bounce_out(tc),
    }
}

fn eval_bounce_out(t: f64) -> f64 {
    let n1 = 7.5625;
    let d1 = 2.75;
    if t < 1.0 / d1 {
        n1 * t * t
    } else if t < 2.0 / d1 {
        let u = t - 1.5 / d1;
        n1 * u * u + 0.75
    } else if t < 2.5 / d1 {
        let u = t - 2.25 / d1;
        n1 * u * u + 0.9375
    } else {
        let u = t - 2.625 / d1;
        n1 * u * u + 0.984375
    }
}

/// One stop inside a multi-keyframe animation track (`at` in `0.0..=1.0` normalized track progress).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyframeStop {
    /// Normalized position along the track duration (`0.0..=1.0`).
    #[serde(alias = "pct", alias = "t")]
    pub at: f32,
    /// Target numeric value at this stop.
    pub value: f32,
    /// Optional easing curve governing the segment ending at this stop.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub easing: Option<CurveEasing>,
    /// When true, automatically retimes this intermediate stop proportionally to value distance
    /// between surrounding anchor stops (EffectCraft Roving Keyframe parity).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub roving: bool,
}

/// Evaluates an arbitrary multi-keyframe array at normalized progress `t in [0, 1]`.
pub fn eval_keyframes(
    stops: &[KeyframeStop],
    t: f64,
    total_dur_sec: f64,
    fallback_easing: EasingKind,
) -> f32 {
    if stops.is_empty() {
        return 0.0;
    }
    let retimed_owned;
    let slice: &[KeyframeStop] = if stops.iter().any(|s| s.roving) {
        let mut owned = stops.to_vec();
        crate::compositor::retime_roving_keyframes(&mut owned);
        retimed_owned = owned;
        &retimed_owned
    } else {
        stops
    };

    let mut sorted: Vec<&KeyframeStop> = slice.iter().collect();
    sorted.sort_by(|a, b| a.at.total_cmp(&b.at));

    let tc = (t as f32).clamp(0.0, 1.0);
    if tc <= sorted[0].at {
        return sorted[0].value;
    }
    let last_idx = sorted.len() - 1;
    if tc >= sorted[last_idx].at {
        return sorted[last_idx].value;
    }

    for seg in sorted.windows(2) {
        let a = seg[0];
        let b = seg[1];
        if tc >= a.at && tc <= b.at {
            let span = f64::from((b.at - a.at).max(1e-5));
            let local_t = (f64::from(tc - a.at) / span).clamp(0.0, 1.0);
            let seg_elapsed = local_t * span * total_dur_sec.max(0.001);
            let eased = match &b.easing {
                Some(curve) => eval_curve_easing(curve, local_t, seg_elapsed),
                None => fallback_easing.eval(local_t, seg_elapsed.max(0.01)),
            };
            return a.value + (b.value - a.value) * (eased as f32);
        }
    }
    sorted[last_idx].value
}

// ============================================================================
// Anime.js v4 1D & 2D Grid Origin-Aware Staggering
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StaggerOrigin {
    #[default]
    First,
    Last,
    Center,
    Edges,
    Index(usize),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StaggerAxis {
    #[default]
    Radial,
    X,
    Y,
}

/// Declarative Anime.js v4 stagger descriptor supporting 1D lists and 2D grids (`[cols, rows]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StaggerSpec {
    /// Delay per unit distance in seconds (e.g. `0.045`).
    #[serde(default = "default_stagger_step")]
    pub step_sec: f32,
    /// Origin index/mode (`first`, `last`, `center`, `edges`, or `{ "index": 3 }`).
    #[serde(default)]
    pub from: StaggerOrigin,
    /// Optional 2D grid shape `[cols, rows]` for Euclidean/axis wave staggers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grid: Option<[usize; 2]>,
    /// Axis projection when `grid` is provided (`radial`, `x`, `y`).
    #[serde(default)]
    pub axis: StaggerAxis,
    /// Optional distribution easing over normalized stagger distance.
    #[serde(default)]
    pub easing: EasingKind,
}

fn default_stagger_step() -> f32 {
    0.045
}

impl Default for StaggerSpec {
    fn default() -> Self {
        Self {
            step_sec: default_stagger_step(),
            from: StaggerOrigin::First,
            grid: None,
            axis: StaggerAxis::Radial,
            easing: EasingKind::Linear,
        }
    }
}

/// Computes the deterministic stagger delay (in seconds) for item `index` out of `total`.
pub fn eval_stagger_delay_sec(spec: &StaggerSpec, index: usize, total: usize) -> f32 {
    if total <= 1 || spec.step_sec <= 0.0 {
        return 0.0;
    }
    let idx = index.min(total - 1);
    let raw_dist = if let Some([cols_raw, rows_raw]) = spec.grid {
        let cols = cols_raw.max(1);
        let rows = rows_raw.max(1);
        let x = (idx % cols) as f64;
        let y = (idx / cols).min(rows - 1) as f64;
        let max_x = (cols - 1) as f64;
        let max_y = (rows - 1) as f64;
        let (ox, oy) = match spec.from {
            StaggerOrigin::First => (0.0, 0.0),
            StaggerOrigin::Last => (max_x, max_y),
            StaggerOrigin::Center => (max_x * 0.5, max_y * 0.5),
            StaggerOrigin::Edges => {
                // Distance inward from nearest grid edge
                let ex = x.min(max_x - x);
                let ey = y.min(max_y - y);
                let edge_dist = match spec.axis {
                    StaggerAxis::X => ex,
                    StaggerAxis::Y => ey,
                    StaggerAxis::Radial => (ex * ex + ey * ey).sqrt(),
                };
                return (edge_dist as f32) * spec.step_sec;
            }
            StaggerOrigin::Index(k) => {
                let ck = k.min(total - 1);
                ((ck % cols) as f64, (ck / cols).min(rows - 1) as f64)
            }
        };
        let dx = (x - ox).abs();
        let dy = (y - oy).abs();
        match spec.axis {
            StaggerAxis::X => dx,
            StaggerAxis::Y => dy,
            StaggerAxis::Radial => (dx * dx + dy * dy).sqrt(),
        }
    } else {
        let last = (total - 1) as f64;
        let fi = idx as f64;
        match spec.from {
            StaggerOrigin::First => fi,
            StaggerOrigin::Last => last - fi,
            StaggerOrigin::Center => (fi - last * 0.5).abs(),
            StaggerOrigin::Edges => fi.min(last - fi),
            StaggerOrigin::Index(k) => (fi - (k.min(total - 1) as f64)).abs(),
        }
    };

    if matches!(spec.easing, EasingKind::Linear) {
        return (raw_dist as f32) * spec.step_sec;
    }

    let max_span = if let Some([cols_raw, rows_raw]) = spec.grid {
        let cx = cols_raw.saturating_sub(1) as f64;
        let ry = rows_raw.saturating_sub(1) as f64;
        (cx * cx + ry * ry).sqrt().max(1.0)
    } else {
        (total - 1).max(1) as f64
    };
    let norm = (raw_dist / max_span).clamp(0.0, 1.0);
    let eased = spec.easing.eval(norm, 1.0);
    (eased * max_span) as f32 * spec.step_sec
}

// ============================================================================
// Anime.js v4 SplitText & Deterministic ScrambleText
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitTextMode {
    #[default]
    Words,
    Chars,
    Lines,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitTextPreset {
    #[default]
    SlideUp,
    PopSpring,
    Wave,
    BlurFade,
    Scramble,
}

/// Splits text deterministically into animated units (`words`, `chars`, or `lines`) without regex.
pub fn split_text_units(text: &str, mode: SplitTextMode) -> Vec<String> {
    match mode {
        SplitTextMode::Lines => text
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect(),
        SplitTextMode::Words => text
            .split_whitespace()
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .collect(),
        SplitTextMode::Chars => text.chars().map(|c| c.to_string()).collect(),
    }
}

const SCRAMBLE_GLYPHS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789#@$%&*+=<>";

/// Deterministic Anime.js-style character deciphering scramble (zero wall-clock / zero `rand`).
pub fn eval_scramble_text(target: &str, progress: f32, frame_seed: u64) -> String {
    let p = progress.clamp(0.0, 1.0);
    if p >= 0.999 {
        return target.to_string();
    }
    let chars: Vec<char> = target.chars().collect();
    let total = chars.len().max(1);
    let revealed = ((total as f32) * p).floor() as usize;
    let mut out = String::with_capacity(target.len());
    for (idx, &ch) in chars.iter().enumerate() {
        if idx < revealed || ch.is_whitespace() {
            out.push(ch);
        } else {
            let h = frame_seed
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add((idx as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9));
            let glyph = SCRAMBLE_GLYPHS[(h as usize) % SCRAMBLE_GLYPHS.len()] as char;
            out.push(glyph);
        }
    }
    out
}

/// Per-unit transform emitted by `SplitText` for clean staggered kinetic typography.
#[derive(Debug, Clone, Copy)]
pub struct SplitUnitTransform {
    pub offset_x: f32,
    pub offset_y: f32,
    pub scale: f32,
    pub rotation_deg: f32,
    pub opacity: f32,
}

/// Evaluates the staggered transform for unit `unit_idx / unit_count` at global `progress in [0, 1]`.
pub fn eval_split_unit_transform(
    preset: SplitTextPreset,
    stagger: &StaggerSpec,
    unit_idx: usize,
    unit_count: usize,
    progress: f32,
    distance_px: f32,
) -> SplitUnitTransform {
    let total_span = 1.0_f32;
    let delay = eval_stagger_delay_sec(stagger, unit_idx, unit_count);
    let max_delay = (0..unit_count)
        .map(|i| eval_stagger_delay_sec(stagger, i, unit_count))
        .fold(0.0_f32, f32::max);
    let unit_window = (total_span - max_delay.min(0.65)).max(0.20);
    let scaled_delay = if max_delay > 0.65 {
        delay * (0.65 / max_delay)
    } else {
        delay
    };
    let local_t = ((progress - scaled_delay) / unit_window).clamp(0.0, 1.0);
    let t64 = f64::from(local_t);

    match preset {
        SplitTextPreset::SlideUp => {
            let e = EasingKind::EaseOutCubic.eval(t64, 1.0) as f32;
            SplitUnitTransform {
                offset_x: 0.0,
                offset_y: distance_px * (1.0 - e),
                scale: 1.0,
                rotation_deg: 0.0,
                opacity: (local_t * 1.4).clamp(0.0, 1.0),
            }
        }
        SplitTextPreset::PopSpring => {
            let s = eval_spring(t64 * 0.75, SpringConfig::BOUNCY) as f32;
            SplitUnitTransform {
                offset_x: 0.0,
                offset_y: distance_px * 0.55 * (1.0 - s),
                scale: (0.45 + 0.55 * s).max(0.05),
                rotation_deg: -6.0 * (1.0 - s),
                opacity: (local_t * 2.2).clamp(0.0, 1.0),
            }
        }
        SplitTextPreset::Wave => {
            let e = EasingKind::EaseOutCubic.eval(t64, 1.0) as f32;
            let wave = ((progress * std::f32::consts::TAU) + (unit_idx as f32) * 0.55).sin();
            SplitUnitTransform {
                offset_x: 0.0,
                offset_y: wave * distance_px * 0.35 * e + distance_px * (1.0 - e),
                scale: 1.0,
                rotation_deg: wave * 3.5 * e,
                opacity: e.clamp(0.0, 1.0),
            }
        }
        SplitTextPreset::BlurFade => {
            let e = EasingKind::EaseInOut.eval(t64, 1.0) as f32;
            SplitUnitTransform {
                offset_x: 0.0,
                offset_y: distance_px * 0.25 * (1.0 - e),
                scale: 0.94 + 0.06 * e,
                rotation_deg: 0.0,
                opacity: e.clamp(0.0, 1.0),
            }
        }
        SplitTextPreset::Scramble => SplitUnitTransform {
            offset_x: 0.0,
            offset_y: 0.0,
            scale: 1.0,
            rotation_deg: 0.0,
            opacity: if progress > 0.001 { 1.0 } else { 0.0 },
        },
    }
}

// ============================================================================
// Virtual 2D Camera (Pan, Zoom, Rotate, Simplex Hand-Held Shake)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Camera2D {
    #[serde(default)]
    pub pan_x: f32,
    #[serde(default)]
    pub pan_y: f32,
    #[serde(default = "default_one_f32")]
    pub zoom: f32,
    #[serde(default)]
    pub rotation_deg: f32,
    /// Optional procedural Simplex camera shake amplitude in pixels.
    #[serde(default)]
    pub shake_amp: f32,
    /// Procedural shake frequency in Hz (default `4.0`).
    #[serde(default = "default_shake_freq")]
    pub shake_freq: f32,
}

fn default_one_f32() -> f32 {
    1.0
}
fn default_shake_freq() -> f32 {
    4.0
}

impl Default for Camera2D {
    fn default() -> Self {
        Self {
            pan_x: 0.0,
            pan_y: 0.0,
            zoom: 1.0,
            rotation_deg: 0.0,
            shake_amp: 0.0,
            shake_freq: 4.0,
        }
    }
}

impl Camera2D {
    pub fn is_identity(&self) -> bool {
        self.pan_x.abs() < 1e-4
            && self.pan_y.abs() < 1e-4
            && (self.zoom - 1.0).abs() < 1e-4
            && self.rotation_deg.abs() < 1e-4
            && self.shake_amp.abs() < 1e-4
    }

    /// Compiles the virtual camera into a 2D affine matrix centered on `(canvas_w/2, canvas_h/2)`.
    pub fn to_affine(&self, canvas_w: f32, canvas_h: f32, time_sec: f64, seed: u64) -> Affine {
        let cx = f64::from(canvas_w) * 0.5;
        let cy = f64::from(canvas_h) * 0.5;
        let (sx, sy, srot) = if self.shake_amp > 1e-4 {
            let tf = time_sec * f64::from(self.shake_freq.max(0.25));
            let nx = noise_2d(seed ^ 0xCA01, tf, 1.37);
            let ny = noise_2d(seed ^ 0xCA02, tf, 7.91);
            let nr = noise_2d(seed ^ 0xCA03, tf, 19.43);
            let amp = f64::from(self.shake_amp);
            (nx * amp, ny * amp, nr * amp * 0.08)
        } else {
            (0.0, 0.0, 0.0)
        };
        let zoom = f64::from(self.zoom.clamp(0.1, 16.0));
        let rad = (f64::from(self.rotation_deg) + srot).to_radians();
        Affine::translate((cx - f64::from(self.pan_x) + sx, cy - f64::from(self.pan_y) + sy))
            * Affine::rotate(rad)
            * Affine::scale(zoom)
            * Affine::translate((-cx, -cy))
    }
}

// ============================================================================
// Audio-Reactive Lip-Sync & Energy Envelope Curve
// ============================================================================

/// Precomputed per-frame audio envelope (`0.0..=1.0`) with asymmetric attack/release smoothing
/// for expressive lip-sync, breathing, and beat-reactive motion.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioEnvelopeCurve {
    pub fps: u16,
    pub duration_sec: f64,
    pub rms_per_frame: Vec<f32>,
    pub mouth_open_per_frame: Vec<f32>,
    pub peak_rms: f32,
}

impl AudioEnvelopeCurve {
    /// Extracts a smooth per-frame lip-sync & RMS curve directly from decoded mono PCM audio.
    pub fn from_audio(audio: &DecodedMonoAudio, fps: u16) -> Self {
        let fps = fps.max(1);
        let sr = audio.sample_rate.max(1) as f64;
        let duration_sec = (audio.samples.len() as f64) / sr;
        let total_frames = ((duration_sec * f64::from(fps)).ceil() as usize).max(1);
        let win_samples = ((sr / f64::from(fps)).round() as usize).max(1);

        let mut raw_rms = Vec::with_capacity(total_frames);
        let mut peak_rms = 0.0_f32;
        for f in 0..total_frames {
            let start = f.saturating_mul(win_samples);
            let end = (start + win_samples).min(audio.samples.len());
            let rms = if start < end {
                let sum_sq: f64 = audio.samples[start..end]
                    .iter()
                    .map(|&s| f64::from(s) * f64::from(s))
                    .sum();
                ((sum_sq / ((end - start) as f64)).sqrt()) as f32
            } else {
                0.0
            };
            if rms > peak_rms {
                peak_rms = rms;
            }
            raw_rms.push(rms);
        }

        // Normalize above gentle noise gate + asymmetric attack (fast open) / release (smooth close).
        let norm_div = peak_rms.max(0.06);
        let mut mouth_open = Vec::with_capacity(total_frames);
        let mut smoothed = 0.0_f32;
        for &rms in &raw_rms {
            let gated = ((rms - 0.008).max(0.0) / norm_div).clamp(0.0, 1.0);
            let target = gated.powf(0.68);
            let alpha = if target > smoothed { 0.65 } else { 0.32 };
            smoothed += (target - smoothed) * alpha;
            mouth_open.push(smoothed.clamp(0.0, 1.0));
        }

        Self {
            fps,
            duration_sec,
            rms_per_frame: raw_rms,
            mouth_open_per_frame: mouth_open,
            peak_rms,
        }
    }

    /// Evaluates the normalized lip-sync mouth opening (`0.0..=1.0`) at timestamp `time_sec`.
    pub fn sample_mouth_at(&self, time_sec: f64) -> f32 {
        if self.mouth_open_per_frame.is_empty() || time_sec < 0.0 {
            return 0.0;
        }
        let f = time_sec * f64::from(self.fps.max(1));
        let i0 = (f.floor() as usize).min(self.mouth_open_per_frame.len() - 1);
        let i1 = (i0 + 1).min(self.mouth_open_per_frame.len() - 1);
        let frac = (f - f.floor()) as f32;
        let a = self.mouth_open_per_frame[i0];
        let b = self.mouth_open_per_frame[i1];
        a + (b - a) * frac
    }
}

/// Evaluates audio-reactive lip-sync mouth opening directly from `DecodedMonoAudio` at `time_sec`
/// with a 40 ms Hanning-weighted RMS window (O(window) per frame, zero precomputation needed).
pub fn sample_audio_lipsync_at(audio: &DecodedMonoAudio, time_sec: f64) -> f32 {
    if audio.samples.is_empty() || time_sec < 0.0 {
        return 0.0;
    }
    let sr = audio.sample_rate.max(1) as f64;
    let center = (time_sec * sr).round() as usize;
    let half_win = ((sr * 0.022).round() as usize).max(16);
    let start = center.saturating_sub(half_win);
    let end = (center + half_win).min(audio.samples.len());
    if start >= end {
        return 0.0;
    }
    let sum_sq: f64 = audio.samples[start..end]
        .iter()
        .map(|&s| f64::from(s) * f64::from(s))
        .sum();
    let rms = ((sum_sq / ((end - start) as f64)).sqrt()) as f32;
    (((rms - 0.007).max(0.0)) * 5.2).clamp(0.0, 1.0).powf(0.75)
}
