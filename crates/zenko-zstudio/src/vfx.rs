//! Pure-Rust After-Effects VFX & Procedural Motion Engine (Wave 3 — inspired by `storytold/effectcraft`):
//! - Stateless, frame-seekable, Rayon-parallelizable Procedural Particle Emitter
//!   (`confetti`, `snow`, `sparks`, `stars`, `bokeh`, `bubbles`, `float_text`, `embers`)
//! - Animated Track Mattes & Clip Masks (`MaskRevealKind`: `wipe_left`, `wipe_right`, `wipe_up`,
//!   `wipe_down`, `circle_iris`, `rounded_rect` + arbitrary SVG `mask_path`)
//! - Zero-Regex Procedural Motion Expressions & Loop Modes (`LoopMode`: `clamp`, `cycle`, `pingpong`,
//!   `continue`; `MotionExpression`: `wiggle`, `sine`, `bounce`, `beat_pulse`, `linear_rate`)

use crate::audio::{AudioBandKind, MultiBandEnvelope};
use crate::constants::Rgba8;
use crate::layout::DrawCmd;
use crate::motion::{EasingKind, StudioRng, fbm_2d};
use crate::scene::ResolvedPaint;
use crate::text_shape::StudioFontStyle;
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;
use vello_cpu::kurbo::{BezPath, Circle, Point, Rect, RoundedRect, Shape};
use zenko_zcraft::constants::DocumentTheme;

/// Curated procedural particle presets (`SceneNode::Particles`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParticlePreset {
    #[default]
    Confetti,
    Snow,
    Sparks,
    Stars,
    Bokeh,
    Bubbles,
    FloatText,
    Embers,
}

pub const PARTICLE_PRESETS: &[&str] = &[
    "confetti",
    "snow",
    "sparks",
    "stars",
    "bokeh",
    "bubbles",
    "float_text",
    "embers",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParticleShape {
    Dot,
    Star,
    Confetti,
    Ring,
    Diamond,
    Sparkle,
    Glyph,
}

/// Built-in animated clip-mask reveal presets (`SceneNode::MaskedGroup`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskRevealKind {
    #[default]
    WipeLeft,
    WipeRight,
    WipeUp,
    WipeDown,
    CircleIris,
    RoundedRect,
}

pub const MASK_REVEAL_KINDS: &[&str] = &[
    "wipe_left",
    "wipe_right",
    "wipe_up",
    "wipe_down",
    "circle_iris",
    "rounded_rect",
];

/// After-Effects-style `loopOut` behavior for `MotionTrack` beyond `[start_sec, start_sec + duration_sec]`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopMode {
    #[default]
    Clamp,
    Cycle,
    #[serde(alias = "pingpong")]
    PingPong,
    Continue,
}

/// Zero-regex declarative procedural expression layered onto any `MotionTrack` value.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MotionExpression {
    /// Smooth multi-octave 1D fBm noise matching After Effects `wiggle(freq, amp)`.
    Wiggle {
        #[serde(default = "default_wiggle_freq")]
        freq: f32,
        #[serde(default = "default_wiggle_amp")]
        amp: f32,
        #[serde(default = "default_wiggle_octaves")]
        octaves: u8,
        #[serde(default)]
        seed: Option<u64>,
    },
    /// Smooth harmonic sine wave (`amp * sin(2*pi*freq*t + phase)`).
    Sine {
        #[serde(default = "default_sine_freq")]
        freq: f32,
        #[serde(default = "default_wiggle_amp")]
        amp: f32,
        #[serde(default)]
        phase_deg: f32,
    },
    /// Damped harmonic bounce (`amp * |sin(pi*freq*t)| * exp(-decay*t)`).
    Bounce {
        #[serde(default = "default_bounce_freq")]
        freq: f32,
        #[serde(default = "default_wiggle_amp")]
        amp: f32,
        #[serde(default = "default_bounce_decay")]
        decay: f32,
    },
    /// Crisp exponential beat-synced pulse driven by explicit BPM or detected `beat_times_sec`.
    BeatPulse {
        #[serde(default = "default_bpm")]
        bpm: f32,
        #[serde(default = "default_pulse_amp")]
        amp: f32,
        #[serde(default = "default_pulse_decay")]
        decay: f32,
        #[serde(default)]
        beat_times_sec: Vec<f32>,
    },
    /// Continuous linear rate (`per_sec * elapsed_sec`, ideal for steady spins & pans).
    LinearRate { per_sec: f32 },
    /// Audio-reactive lip-sync / multi-band FFT energy curve (`offset + scale * band_energy.powf(power)`).
    AudioEnvelope {
        #[serde(default = "default_audio_scale")]
        scale: f32,
        #[serde(default)]
        offset: f32,
        #[serde(default = "default_audio_scale")]
        power: f32,
        /// Frequency band (`full` wideband/lip-sync, `sub_bass`, `bass`, `mid`, `treble`).
        #[serde(default)]
        band: AudioBandKind,
    },
}

fn default_wiggle_freq() -> f32 {
    2.0
}
fn default_wiggle_amp() -> f32 {
    12.0
}
fn default_wiggle_octaves() -> u8 {
    3
}
fn default_sine_freq() -> f32 {
    0.5
}
fn default_bounce_freq() -> f32 {
    2.5
}
fn default_bounce_decay() -> f32 {
    2.2
}
fn default_bpm() -> f32 {
    120.0
}
fn default_pulse_amp() -> f32 {
    0.18
}
fn default_pulse_decay() -> f32 {
    10.0
}
fn default_audio_scale() -> f32 {
    1.0
}

// ── Track Evaluation with LoopMode & MotionExpression ────────────────────────

/// Evaluates a track's keyframe value with `LoopMode` (`clamp`, `cycle`, `pingpong`, `continue`).
pub fn eval_track_value_with_loop(
    t_sec: f64,
    start_sec: f64,
    duration_sec: f64,
    from: f32,
    to: f32,
    easing: EasingKind,
    loop_mode: LoopMode,
) -> f32 {
    let dur = duration_sec.max(1e-4);
    let elapsed = t_sec - start_sec;
    if elapsed <= 0.0 {
        return from;
    }

    match loop_mode {
        LoopMode::Clamp => {
            let u = (elapsed / dur).clamp(0.0, 1.0);
            let e = easing.eval(u, dur) as f32;
            from + (to - from) * e
        }
        LoopMode::Cycle => {
            let u = (elapsed / dur).rem_euclid(1.0);
            let e = easing.eval(u, dur) as f32;
            from + (to - from) * e
        }
        LoopMode::PingPong => {
            let phase = (elapsed / dur).rem_euclid(2.0);
            let u = if phase <= 1.0 { phase } else { 2.0 - phase };
            let e = easing.eval(u, dur) as f32;
            from + (to - from) * e
        }
        LoopMode::Continue => {
            if elapsed <= dur {
                let u = (elapsed / dur).clamp(0.0, 1.0);
                let e = easing.eval(u, dur) as f32;
                from + (to - from) * e
            } else {
                // Estimate final velocity at u = 1.0 via backward finite difference
                let eps = 0.01_f64;
                let slope_u = (easing.eval(1.0, dur) - easing.eval(1.0 - eps, dur)) / eps;
                let extra_u = (elapsed - dur) / dur;
                to + (to - from) * (slope_u * extra_u) as f32
            }
        }
    }
}

/// Evaluates a declarative `MotionExpression` offset at timestamp `t_sec` (seconds).
pub fn eval_motion_expression(
    expr: &MotionExpression,
    t_sec: f64,
    start_sec: f64,
    base_seed: u64,
    sibling_idx: usize,
) -> f32 {
    eval_motion_expression_with_audio(
        expr,
        t_sec,
        start_sec,
        base_seed,
        sibling_idx,
        0.0,
        MultiBandEnvelope::default(),
    )
}

/// Evaluates a declarative `MotionExpression` with lip-sync + multi-band FFT audio reactivity.
pub fn eval_motion_expression_with_audio(
    expr: &MotionExpression,
    t_sec: f64,
    start_sec: f64,
    base_seed: u64,
    sibling_idx: usize,
    audio_lipsync: f32,
    bands: MultiBandEnvelope,
) -> f32 {
    let local = (t_sec - start_sec).max(0.0);
    match expr {
        MotionExpression::Wiggle {
            freq,
            amp,
            octaves,
            seed,
        } => {
            let f = f64::from(freq.clamp(0.05, 30.0));
            let oct = (*octaves).clamp(1, 5);
            let s = seed.unwrap_or(base_seed ^ 0x5749_4747);
            let n = fbm_2d(s, local * f, (sibling_idx as f64) * 3.17, oct) as f32;
            n * (*amp)
        }
        MotionExpression::Sine {
            freq,
            amp,
            phase_deg,
        } => {
            let phase = f64::from(*phase_deg).to_radians();
            ((TAU * f64::from(*freq) * local + phase).sin() as f32) * (*amp)
        }
        MotionExpression::Bounce { freq, amp, decay } => {
            let env = (-f64::from(decay.max(0.0)) * local).exp();
            let wave = (std::f64::consts::PI * f64::from(freq.max(0.1)) * local)
                .sin()
                .abs();
            (wave * env) as f32 * (*amp)
        }
        MotionExpression::BeatPulse {
            bpm,
            amp,
            decay,
            beat_times_sec,
        } => {
            let dt = if !beat_times_sec.is_empty() {
                // Find time since most recent beat <= t_sec
                let mut best = f64::INFINITY;
                for &bt in beat_times_sec {
                    let diff = t_sec - f64::from(bt);
                    if diff >= 0.0 && diff < best {
                        best = diff;
                    }
                }
                best
            } else {
                let period = 60.0 / f64::from(bpm.clamp(30.0, 240.0));
                t_sec.max(0.0) % period
            };
            if dt.is_finite() {
                ((-f64::from(decay.clamp(1.0, 40.0)) * dt).exp() as f32) * (*amp)
            } else {
                0.0
            }
        }
        MotionExpression::LinearRate { per_sec } => (*per_sec) * (local as f32),
        MotionExpression::AudioEnvelope {
            scale,
            offset,
            power,
            band,
        } => {
            let energy = match band {
                AudioBandKind::Full => audio_lipsync.max(bands.full),
                AudioBandKind::SubBass => bands.sub_bass,
                AudioBandKind::Bass => bands.bass,
                AudioBandKind::Mid => bands.mid,
                AudioBandKind::Treble => bands.treble,
            };
            *offset + (*scale) * energy.clamp(0.0, 1.0).powf(power.clamp(0.2, 4.0))
        }
    }
}

// ── Animated Clip-Mask Geometry Builders ─────────────────────────────────────

/// Constructs the exact clip `BezPath` for `SceneNode::MaskedGroup` at normalized `progress` `[0, 1]`.
pub fn build_mask_reveal_path(
    reveal: MaskRevealKind,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    progress: f32,
    radius: f32,
) -> BezPath {
    let p = progress.clamp(0.0, 1.0);
    let x0 = f64::from(x);
    let y0 = f64::from(y);
    let wf = f64::from(w.max(1.0));
    let hf = f64::from(h.max(1.0));
    let r = f64::from(radius.max(0.0));

    match reveal {
        MaskRevealKind::WipeLeft => {
            let cw = (wf * f64::from(p)).max(0.01);
            Rect::new(x0, y0, x0 + cw, y0 + hf).to_path(0.15)
        }
        MaskRevealKind::WipeRight => {
            let cw = (wf * f64::from(p)).max(0.01);
            Rect::new(x0 + wf - cw, y0, x0 + wf, y0 + hf).to_path(0.15)
        }
        MaskRevealKind::WipeUp => {
            let ch = (hf * f64::from(p)).max(0.01);
            Rect::new(x0, y0 + hf - ch, x0 + wf, y0 + hf).to_path(0.15)
        }
        MaskRevealKind::WipeDown => {
            let ch = (hf * f64::from(p)).max(0.01);
            Rect::new(x0, y0, x0 + wf, y0 + ch).to_path(0.15)
        }
        MaskRevealKind::CircleIris => {
            let max_r = (wf * 0.5).hypot(hf * 0.5);
            let cur_r = (max_r * f64::from(p)).max(0.01);
            Circle::new(Point::new(x0 + wf * 0.5, y0 + hf * 0.5), cur_r).to_path(0.15)
        }
        MaskRevealKind::RoundedRect => {
            let cx = x0 + wf * 0.5;
            let cy = y0 + hf * 0.5;
            let hw = (wf * 0.5 * f64::from(p)).max(0.01);
            let hh = (hf * 0.5 * f64::from(p)).max(0.01);
            RoundedRect::from_rect(Rect::new(cx - hw, cy - hh, cx + hw, cy + hh), r).to_path(0.15)
        }
    }
}

// ── Stateless Analytical Procedural Particle System ──────────────────────────

#[allow(clippy::too_many_arguments)]
pub fn emit_particle_commands(
    commands: &mut Vec<DrawCmd>,
    preset: ParticlePreset,
    shape_override: Option<ParticleShape>,
    count: u32,
    time_sec: f32,
    box_x: f32,
    box_y: f32,
    box_w: f32,
    box_h: f32,
    speed: f32,
    gravity: Option<f32>,
    size_scale: f32,
    seed: u64,
    colors: &[String],
    glyph: Option<&str>,
    parent_opacity: f32,
    theme: &DocumentTheme,
) {
    let n = count.clamp(1, 256);
    let t = time_sec.max(0.0);
    let spd = speed.clamp(0.1, 6.0);
    let sz_mul = size_scale.clamp(0.2, 5.0);
    let base_op = parent_opacity.clamp(0.0, 1.0);
    if base_op <= 0.001 {
        return;
    }

    let palette: Vec<Rgba8> = if !colors.is_empty() {
        colors
            .iter()
            .filter_map(|c| Rgba8::resolve(c, theme))
            .collect()
    } else {
        default_particle_palette(preset, theme)
    };
    let palette = if palette.is_empty() {
        vec![Rgba8::from_rgb(theme.accent)]
    } else {
        palette
    };

    let shape = shape_override.unwrap_or(match preset {
        ParticlePreset::Confetti => ParticleShape::Confetti,
        ParticlePreset::Snow => ParticleShape::Dot,
        ParticlePreset::Sparks | ParticlePreset::Embers => ParticleShape::Sparkle,
        ParticlePreset::Stars => ParticleShape::Star,
        ParticlePreset::Bokeh => ParticleShape::Dot,
        ParticlePreset::Bubbles => ParticleShape::Ring,
        ParticlePreset::FloatText => ParticleShape::Glyph,
    });
    let text_glyph = glyph.filter(|s| !s.is_empty()).unwrap_or("Z");

    for i in 0..n {
        let mut rng = StudioRng::new(seed ^ ((i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)));
        let r0 = rng.next_f32();
        let r1 = rng.next_f32();
        let r2 = rng.next_f32();
        let r3 = rng.next_f32();
        let r4 = rng.next_f32();
        let r5 = rng.next_f32();

        let color = palette[(i as usize) % palette.len()];

        // Analytical stateless position, size, rotation & alpha at arbitrary timestamp `t`
        let (px, py, size, rot_deg, alpha) = match preset {
            ParticlePreset::Confetti => {
                let life = (2.2 + r4 * 1.8) / spd;
                let age = (t + r5 * life) % life;
                let u = age / life;
                let x0 = box_x + box_w * (0.12 + 0.76 * r0);
                let y0 = box_y + box_h * (0.05 + 0.15 * r1);
                let vx = (r2 - 0.5) * 140.0 * spd;
                let vy = (-70.0 - r3 * 90.0) * spd;
                let g = gravity.unwrap_or(210.0) * spd;
                let sway = (age * (3.0 + r4 * 3.0) + r5 * 6.28).sin() * 24.0;
                let x = x0 + vx * age + sway;
                let y = y0 + vy * age + 0.5 * g * age * age;
                let fade = smooth_life_alpha(u, 0.08, 0.22);
                let spin = (r3 * 360.0) + age * (140.0 + r4 * 260.0) * if i % 2 == 0 { 1.0 } else { -1.0 };
                (x, y, (7.0 + r2 * 6.0) * sz_mul, spin, fade * 0.92)
            }
            ParticlePreset::Snow => {
                let life = (4.0 + r4 * 3.5) / spd;
                let age = (t + r5 * life) % life;
                let u = age / life;
                let x0 = box_x + box_w * r0;
                let sway = (age * (1.2 + r2 * 1.5) + r3 * 6.28).sin() * (14.0 + r4 * 22.0);
                let x = x0 + sway;
                let y = box_y + u * box_h;
                let fade = smooth_life_alpha(u, 0.12, 0.18);
                (x, y, (2.2 + r1 * 3.8) * sz_mul, 0.0, fade * (0.45 + 0.45 * r3))
            }
            ParticlePreset::Sparks => {
                let life = (0.9 + r4 * 0.9) / spd;
                let age = (t + r5 * life) % life;
                let u = age / life;
                let angle = -std::f32::consts::FRAC_PI_2 + (r0 - 0.5) * 1.8;
                let vel = (110.0 + r1 * 180.0) * spd;
                let g = gravity.unwrap_or(320.0) * spd;
                let cx = box_x + box_w * 0.5;
                let cy = box_y + box_h * 0.65;
                let x = cx + angle.cos() * vel * age;
                let y = cy + angle.sin() * vel * age + 0.5 * g * age * age;
                let fade = smooth_life_alpha(u, 0.05, 0.35);
                let rot = (angle.sin() * vel + g * age).atan2(angle.cos() * vel).to_degrees();
                (x, y, (3.0 + r2 * 4.0) * sz_mul * (1.0 - 0.5 * u), rot, fade)
            }
            ParticlePreset::Stars => {
                let x = box_x + box_w * (0.05 + 0.90 * r0);
                let y = box_y + box_h * (0.05 + 0.90 * r1);
                let twinkle = 0.5 + 0.5 * ((t * (1.8 + r2 * 2.8) * spd) + r3 * 6.28).sin();
                let pulse_sz = (4.0 + r4 * 7.5) * sz_mul * (0.65 + 0.45 * twinkle);
                let rot = r5 * 45.0 + t * 14.0 * spd;
                (x, y, pulse_sz, rot, 0.25 + 0.72 * twinkle)
            }
            ParticlePreset::Bokeh => {
                let x = box_x + box_w * r0 + (t * (0.28 + r2 * 0.3) * spd + r4 * 6.28).sin() * 28.0;
                let y = box_y + box_h * r1 + (t * (0.22 + r3 * 0.25) * spd + r5 * 6.28).cos() * 22.0;
                let breathe = 0.7 + 0.3 * (t * 0.8 * spd + r3 * 6.28).sin();
                (x, y, (18.0 + r4 * 34.0) * sz_mul * breathe, 0.0, 0.09 + 0.13 * r2)
            }
            ParticlePreset::Bubbles => {
                let life = (3.4 + r4 * 2.6) / spd;
                let age = (t + r5 * life) % life;
                let u = age / life;
                let x = box_x + box_w * (0.08 + 0.84 * r0)
                    + (age * (2.0 + r2 * 1.6) + r3 * 6.28).sin() * 18.0;
                let y = box_y + box_h * (1.0 - u);
                let fade = smooth_life_alpha(u, 0.14, 0.22);
                (x, y, (5.5 + r1 * 11.0) * sz_mul, 0.0, fade * 0.75)
            }
            ParticlePreset::FloatText => {
                let life = (2.8 + r4 * 1.6) / spd;
                let age = (t + r5 * life) % life;
                let u = age / life;
                let x = box_x + box_w * (0.20 + 0.60 * r0)
                    + (age * 2.2 + r3 * 6.28).sin() * 14.0
                    + u * 26.0;
                let y = box_y + box_h * (0.85 - 0.75 * u);
                let fade = smooth_life_alpha(u, 0.15, 0.30);
                let sc = 0.65 + 0.55 * u;
                let tilt = (age * 1.8 + r2 * 6.28).sin() * 12.0;
                (x, y, (15.0 + r1 * 8.0) * sz_mul * sc, tilt, fade * 0.90)
            }
            ParticlePreset::Embers => {
                let life = (2.6 + r4 * 2.2) / spd;
                let age = (t + r5 * life) % life;
                let u = age / life;
                let g = gravity.unwrap_or(-55.0) * spd;
                let x = box_x + box_w * r0 + (age * (2.4 + r2 * 2.0) + r3 * 6.28).sin() * 20.0;
                let y = box_y + box_h * (0.95 - 0.85 * u) + 0.15 * g * age * age;
                let fade = smooth_life_alpha(u, 0.10, 0.35);
                (x, y, (2.4 + r1 * 3.8) * sz_mul * (1.0 - 0.4 * u), r4 * 90.0, fade * 0.90)
            }
        };

        let final_op = (alpha * base_op).clamp(0.0, 1.0);
        if final_op <= 0.01 || size <= 0.2 {
            continue;
        }
        // Cull particles outside expanded bounding margin
        if px < box_x - 64.0
            || px > box_x + box_w + 64.0
            || py < box_y - 64.0
            || py > box_y + box_h + 64.0
        {
            continue;
        }

        emit_single_particle_cmd(commands, shape, px, py, size, rot_deg, color, final_op, text_glyph);
    }
}

#[inline]
fn smooth_life_alpha(u: f32, fade_in: f32, fade_out: f32) -> f32 {
    let fi = if fade_in > 1e-4 {
        (u / fade_in).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let fo = if fade_out > 1e-4 {
        ((1.0 - u) / fade_out).clamp(0.0, 1.0)
    } else {
        1.0
    };
    fi.min(fo)
}

fn default_particle_palette(preset: ParticlePreset, theme: &DocumentTheme) -> Vec<Rgba8> {
    let accent = Rgba8::from_rgb(theme.accent);
    let fg = Rgba8::from_rgb(theme.ink_primary);
    let muted = Rgba8::from_rgb(theme.ink_muted);
    match preset {
        ParticlePreset::Confetti => vec![
            accent,
            fg,
            Rgba8::new(250, 204, 21, 255),
            Rgba8::new(96, 165, 250, 255),
            Rgba8::new(52, 211, 153, 255),
        ],
        ParticlePreset::Snow | ParticlePreset::Bubbles => vec![fg, muted],
        ParticlePreset::Sparks | ParticlePreset::Embers => {
            vec![accent, Rgba8::new(251, 191, 36, 255), fg]
        }
        ParticlePreset::Stars => vec![fg, accent, Rgba8::new(253, 224, 71, 255)],
        ParticlePreset::Bokeh => vec![accent, fg, muted],
        ParticlePreset::FloatText => vec![fg, muted, accent],
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_single_particle_cmd(
    commands: &mut Vec<DrawCmd>,
    shape: ParticleShape,
    x: f32,
    y: f32,
    size: f32,
    rot_deg: f32,
    color: Rgba8,
    opacity: f32,
    glyph: &str,
) {
    match shape {
        ParticleShape::Dot => {
            commands.push(DrawCmd::Circle {
                cx: x,
                cy: y,
                r: size,
                fill: Some(ResolvedPaint::Solid(color)),
                stroke: None,
                opacity,
            });
        }
        ParticleShape::Ring => {
            commands.push(DrawCmd::Circle {
                cx: x,
                cy: y,
                r: size,
                fill: None,
                stroke: Some((color, (size * 0.16).clamp(1.0, 2.5))),
                opacity,
            });
        }
        ParticleShape::Confetti => {
            let w = size * 1.35;
            let h = size * 0.58;
            commands.push(DrawCmd::FillRect {
                x: x - w * 0.5,
                y: y - h * 0.5,
                w,
                h,
                radius: (h * 0.3).min(2.0),
                paint: ResolvedPaint::Solid(color),
                opacity,
                rotation_deg: rot_deg,
            });
        }
        ParticleShape::Diamond => {
            commands.push(DrawCmd::FillRect {
                x: x - size * 0.65,
                y: y - size * 0.65,
                w: size * 1.3,
                h: size * 1.3,
                radius: 1.0,
                paint: ResolvedPaint::Solid(color),
                opacity,
                rotation_deg: rot_deg + 45.0,
            });
        }
        ParticleShape::Star | ParticleShape::Sparkle => {
            let spikes = if matches!(shape, ParticleShape::Sparkle) {
                4
            } else {
                5
            };
            let inner_ratio = if matches!(shape, ParticleShape::Sparkle) {
                0.28
            } else {
                0.44
            };
            let path = build_star_path(x, y, size, size * inner_ratio, spikes, rot_deg);
            commands.push(DrawCmd::Path {
                path,
                fill: Some(ResolvedPaint::Solid(color)),
                stroke: None,
                opacity,
            });
        }
        ParticleShape::Glyph => {
            commands.push(DrawCmd::RotatedText {
                text: glyph.to_string(),
                x,
                baseline_y: y,
                size_px: size.clamp(8.0, 96.0),
                style: StudioFontStyle::Bold,
                color,
                rotation_deg: rot_deg,
                opacity,
            });
        }
    }
}

fn build_star_path(
    cx: f32,
    cy: f32,
    outer_r: f32,
    inner_r: f32,
    spikes: usize,
    rot_deg: f32,
) -> BezPath {
    let mut bp = BezPath::new();
    let total = spikes * 2;
    let base_rad = f64::from(rot_deg).to_radians() - std::f64::consts::FRAC_PI_2;
    for i in 0..total {
        let ang = base_rad + (i as f64) * std::f64::consts::PI / (spikes as f64);
        let r = if i % 2 == 0 {
            f64::from(outer_r)
        } else {
            f64::from(inner_r)
        };
        let px = f64::from(cx) + ang.cos() * r;
        let py = f64::from(cy) + ang.sin() * r;
        if i == 0 {
            bp.move_to(Point::new(px, py));
        } else {
            bp.line_to(Point::new(px, py));
        }
    }
    bp.close_path();
    bp
}
