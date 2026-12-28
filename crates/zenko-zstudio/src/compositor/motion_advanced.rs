//! EffectCraft-inspired Advanced Motion Math:
//! - 96-sample 5-point Gauss-Legendre Arc-Length Parameterized Spatial Bézier Paths + 4-step Newton inversion
//! - Roving Keyframe Retiming (constant-velocity intermediate waypoints)
//! - Per-Character Text Range & Wiggly Selectors (6 shapes, seeded Fisher-Yates randomize, hue/tracking/transform)
//! - Responsive Design — Time (protected intro/outro spans preserved at 100% speed on stretch)
//! - 8-Probe Adaptive Shutter-Angle Motion Blur Sample Estimator

use crate::anime_motion::{Camera2D, CurveEasing, KeyframeStop};
use crate::compositor::{MAX_ADAPTIVE_BLUR_SAMPLES, MAX_TEXT_SELECTOR_UNITS, SPATIAL_ARC_SAMPLES};
use crate::motion::{EasingKind, StudioRng, noise_2d};
use crate::timeline::{MotionProperty, MotionTrack};
use serde::{Deserialize, Serialize};
use vello_cpu::kurbo::{BezPath, CubicBez, ParamCurve, ParamCurveDeriv, PathSeg, Point, Vec2};

/// 5-point Gauss-Legendre quadrature nodes and weights on `[0, 1]`.
const GL5_NODES: [f64; 5] = [
    0.046_910_077_030_668_004,
    0.230_765_344_947_158_45,
    0.5,
    0.769_234_655_052_841_5,
    0.953_089_922_969_332,
];
const GL5_WEIGHTS: [f64; 5] = [
    0.118_463_442_528_094_54,
    0.239_314_335_249_683_24,
    0.284_444_444_444_444_44,
    0.239_314_335_249_683_24,
    0.118_463_442_528_094_54,
];

/// A 2D spatial motion-path keyframe with optional cubic handles & EffectCraft `roving` flag.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpatialKeyframe {
    /// Normalized track position (`0.0..=1.0`); overwritten automatically when `roving == true`.
    #[serde(default, alias = "t")]
    pub at: f32,
    pub x: f32,
    pub y: f32,
    /// Optional relative incoming tangent `[dx, dy]`. Auto-computed via Catmull-Rom `(c - a)/6` when omitted.
    #[serde(default)]
    pub in_tangent: Option<[f32; 2]>,
    /// Optional relative outgoing tangent `[dx, dy]`. Auto-computed via Catmull-Rom `(c - a)/6` when omitted.
    #[serde(default)]
    pub out_tangent: Option<[f32; 2]>,
    /// When true, retimes this waypoint proportionally to spatial arc length for constant speed.
    #[serde(default)]
    pub roving: bool,
    #[serde(default)]
    pub easing: Option<CurveEasing>,
}

/// Sampled point + tangent heading on an arc-length parameterized spatial motion path.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpatialSample {
    pub x: f32,
    pub y: f32,
    pub angle_deg: f32,
}

/// Arc-length parameterized cubic Bézier chain using 96-sample 5-point Gauss-Legendre quadrature
/// and 4-step Newton-Raphson inversion for exact constant-speed motion along arbitrary curves.
#[derive(Debug, Clone)]
pub struct SpatialMotionPath {
    segments: Vec<SpatialArcSegment>,
    cumulative_end: Vec<f64>,
    pub total_length: f64,
}

#[derive(Debug, Clone)]
struct SpatialArcSegment {
    cubic: CubicBez,
    arc_table: Vec<f64>,
    length: f64,
}

impl SpatialArcSegment {
    fn from_cubic(cubic: CubicBez) -> Self {
        let n = SPATIAL_ARC_SAMPLES;
        let mut arc_table = Vec::with_capacity(n + 1);
        arc_table.push(0.0);
        let mut acc = 0.0_f64;
        for i in 0..n {
            let t0 = (i as f64) / (n as f64);
            let t1 = ((i + 1) as f64) / (n as f64);
            acc += gl5_arclen(cubic, t0, t1);
            arc_table.push(acc);
        }
        Self {
            cubic,
            arc_table,
            length: acc,
        }
    }

    /// Inverts arc length `s in [0, self.length]` to curve parameter `t in [0, 1]` via
    /// binary search on the 96-sample table followed by 4-step Newton-Raphson refinement.
    fn parameter_at_length(&self, s: f64) -> f64 {
        if self.length <= 1e-8 {
            return 0.0;
        }
        let target = s.clamp(0.0, self.length);
        let idx = self
            .arc_table
            .partition_point(|&v| v < target)
            .clamp(1, self.arc_table.len() - 1);
        let s0 = self.arc_table[idx - 1];
        let s1 = self.arc_table[idx];
        let n = (self.arc_table.len() - 1) as f64;
        let frac = if (s1 - s0).abs() > 1e-9 {
            ((target - s0) / (s1 - s0)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut t = (((idx - 1) as f64) + frac) / n;

        // 4-step Newton-Raphson refinement using analytical speed `|dC/dt|`
        let deriv = self.cubic.deriv();
        for _ in 0..4 {
            let cur_s = gl5_arclen(self.cubic, 0.0, t);
            let err = cur_s - target;
            if err.abs() < 1e-6 {
                break;
            }
            let speed = deriv.eval(t).to_vec2().hypot();
            if speed < 1e-6 {
                break;
            }
            t = (t - err / speed).clamp(0.0, 1.0);
        }
        t
    }
}

impl SpatialMotionPath {
    /// Constructs an arc-length parameterized spatial motion path from any `kurbo::BezPath`.
    pub fn from_bez_path(path: &BezPath) -> Self {
        let mut segments = Vec::new();
        let mut cumulative_end = Vec::new();
        let mut total_length = 0.0_f64;

        for seg in path.segments() {
            let cubic = match seg {
                PathSeg::Line(l) => CubicBez::new(
                    l.p0,
                    Point::new(
                        l.p0.x + (l.p1.x - l.p0.x) / 3.0,
                        l.p0.y + (l.p1.y - l.p0.y) / 3.0,
                    ),
                    Point::new(
                        l.p0.x + (l.p1.x - l.p0.x) * (2.0 / 3.0),
                        l.p0.y + (l.p1.y - l.p0.y) * (2.0 / 3.0),
                    ),
                    l.p1,
                ),
                PathSeg::Quad(q) => q.raise(),
                PathSeg::Cubic(c) => c,
            };
            let arc_seg = SpatialArcSegment::from_cubic(cubic);
            total_length += arc_seg.length;
            cumulative_end.push(total_length);
            segments.push(arc_seg);
        }
        Self {
            segments,
            cumulative_end,
            total_length,
        }
    }

    /// Constructs a smooth spatial path from `SpatialKeyframe` waypoints using Catmull-Rom
    /// Auto-Bezier tangents `(c - a) / 6.0` wherever explicit handles are omitted.
    pub fn from_spatial_keyframes(keys: &[SpatialKeyframe]) -> Self {
        if keys.len() < 2 {
            return Self {
                segments: Vec::new(),
                cumulative_end: Vec::new(),
                total_length: 0.0,
            };
        }
        let n = keys.len();
        let pts: Vec<Point> = keys
            .iter()
            .map(|k| Point::new(f64::from(k.x), f64::from(k.y)))
            .collect();

        let mut segments = Vec::with_capacity(n - 1);
        let mut cumulative_end = Vec::with_capacity(n - 1);
        let mut total_length = 0.0_f64;

        for i in 0..(n - 1) {
            let p0 = pts[i];
            let p3 = pts[i + 1];
            let out_t = keys[i].out_tangent.map_or_else(
                || {
                    if i == 0 {
                        (p3 - p0) / 3.0
                    } else {
                        (pts[i + 1] - pts[i - 1]) / 6.0
                    }
                },
                |[dx, dy]| Vec2::new(f64::from(dx), f64::from(dy)),
            );
            let in_t = keys[i + 1].in_tangent.map_or_else(
                || {
                    if i + 2 >= n {
                        (p0 - p3) / 3.0
                    } else {
                        (pts[i] - pts[i + 2]) / 6.0
                    }
                },
                |[dx, dy]| Vec2::new(f64::from(dx), f64::from(dy)),
            );
            let cubic = CubicBez::new(p0, p0 + out_t, p3 + in_t, p3);
            let arc_seg = SpatialArcSegment::from_cubic(cubic);
            total_length += arc_seg.length;
            cumulative_end.push(total_length);
            segments.push(arc_seg);
        }

        Self {
            segments,
            cumulative_end,
            total_length,
        }
    }

    /// Samples exact constant-velocity position & tangent heading at normalized `fraction in [0, 1]`.
    pub fn sample_at_fraction(&self, fraction: f64) -> Option<SpatialSample> {
        if self.segments.is_empty() {
            return None;
        }
        let target_s = fraction.clamp(0.0, 1.0) * self.total_length;
        let seg_idx = self
            .cumulative_end
            .partition_point(|&end_s| end_s < target_s)
            .min(self.segments.len() - 1);
        let prev_end = if seg_idx == 0 {
            0.0
        } else {
            self.cumulative_end[seg_idx - 1]
        };
        let local_s = (target_s - prev_end).max(0.0);
        let seg = &self.segments[seg_idx];
        let t = seg.parameter_at_length(local_s);
        let pt = seg.cubic.eval(t);
        let mut tang = seg.cubic.deriv().eval(t).to_vec2();
        if tang.hypot() < 1e-6 {
            // Endpoint stationary tangent fallback
            let t_alt = if t < 0.5 { (t + 0.01).min(1.0) } else { (t - 0.01).max(0.0) };
            tang = seg.cubic.deriv().eval(t_alt).to_vec2();
        }
        let angle_deg = tang.y.atan2(tang.x).to_degrees() as f32;
        Some(SpatialSample {
            x: pt.x as f32,
            y: pt.y as f32,
            angle_deg,
        })
    }

    pub fn segment_lengths(&self) -> Vec<f64> {
        self.segments.iter().map(|s| s.length).collect()
    }
}

fn gl5_arclen(cubic: CubicBez, t0: f64, t1: f64) -> f64 {
    let dt = t1 - t0;
    if dt.abs() < 1e-12 {
        return 0.0;
    }
    let deriv = cubic.deriv();
    let mut sum = 0.0_f64;
    for i in 0..5 {
        let t = t0 + dt * GL5_NODES[i];
        let v = deriv.eval(t).to_vec2();
        sum += GL5_WEIGHTS[i] * v.hypot();
    }
    sum * dt
}

// ── Roving Keyframe Retiming (EffectCraft `retime_roving`) ───────────────────

/// Retimes contiguous `roving == true` runs inside 1D `KeyframeStop` arrays proportionally to
/// cumulative value distance so intermediate stops glide at constant velocity.
pub fn retime_roving_keyframes(stops: &mut [KeyframeStop]) {
    let n = stops.len();
    if n < 3 {
        return;
    }
    let mut i = 1usize;
    while i < n - 1 {
        if !stops[i].roving {
            i += 1;
            continue;
        }
        let run_start = i - 1;
        let mut run_end = i + 1;
        while run_end < n - 1 && stops[run_end].roving {
            run_end += 1;
        }
        let t_start = f64::from(stops[run_start].at);
        let t_end = f64::from(stops[run_end].at);
        let t_span = (t_end - t_start).max(1e-6);

        let mut cum = Vec::with_capacity(run_end - run_start + 1);
        cum.push(0.0_f64);
        let mut total_dist = 0.0_f64;
        for k in run_start..run_end {
            total_dist += f64::from((stops[k + 1].value - stops[k].value).abs());
            cum.push(total_dist);
        }

        let steps = (run_end - run_start) as f64;
        for (rel_off, stop) in stops[(run_start + 1)..run_end].iter_mut().enumerate() {
            let rel = rel_off + 1;
            let frac = if total_dist > 1e-6 {
                cum[rel] / total_dist
            } else {
                (rel as f64) / steps
            };
            stop.at = (t_start + t_span * frac) as f32;
            stop.easing = Some(CurveEasing::Preset {
                easing: EasingKind::Linear,
            });
        }
        i = run_end + 1;
    }
}

/// Retimes contiguous `roving == true` runs inside 2D `SpatialKeyframe` arrays proportionally to
/// exact Gauss-Legendre spatial cubic arc length!
pub fn retime_roving_spatial(keys: &mut [SpatialKeyframe]) {
    let n = keys.len();
    if n < 3 {
        return;
    }
    let path = SpatialMotionPath::from_spatial_keyframes(keys);
    let seg_lens = path.segment_lengths();
    if seg_lens.len() + 1 != n {
        return;
    }
    let mut i = 1usize;
    while i < n - 1 {
        if !keys[i].roving {
            i += 1;
            continue;
        }
        let run_start = i - 1;
        let mut run_end = i + 1;
        while run_end < n - 1 && keys[run_end].roving {
            run_end += 1;
        }
        let t_start = f64::from(keys[run_start].at);
        let t_end = f64::from(keys[run_end].at);
        let t_span = (t_end - t_start).max(1e-6);

        let mut cum = Vec::with_capacity(run_end - run_start + 1);
        cum.push(0.0_f64);
        let mut total_len = 0.0_f64;
        for &sl in &seg_lens[run_start..run_end] {
            total_len += sl;
            cum.push(total_len);
        }
        let steps = (run_end - run_start) as f64;
        for (rel_off, key) in keys[(run_start + 1)..run_end].iter_mut().enumerate() {
            let rel = rel_off + 1;
            let frac = if total_len > 1e-6 {
                cum[rel] / total_len
            } else {
                (rel as f64) / steps
            };
            key.at = (t_start + t_span * frac) as f32;
            key.easing = Some(CurveEasing::Preset {
                easing: EasingKind::Linear,
            });
        }
        i = run_end + 1;
    }
}

// ── Per-Character Text Range & Wiggly Selectors (EffectCraft `selectors.rs`) ──

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextRangeShape {
    #[default]
    Square,
    RampUp,
    RampDown,
    Triangle,
    Round,
    Smooth,
}

/// EffectCraft-grade per-character/word/line Text Animator with Range Selector + Wiggly Selector.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TextAnimatorSpec {
    /// Range start in `[0.0, 1.0]` (animatable by `SplitText.progress` when `drive_offset_with_progress` is true).
    #[serde(default)]
    pub start: f32,
    /// Range end in `[0.0, 1.0]` (default `1.0`).
    #[serde(default = "default_one")]
    pub end: f32,
    /// Range shift offset in `[-1.0, 1.0]`.
    #[serde(default)]
    pub offset: f32,
    #[serde(default)]
    pub shape: TextRangeShape,
    /// Smoothness feather on `Square` shape (`0.0..=1.0`, default `0.35`).
    #[serde(default = "default_smoothness")]
    pub smoothness: f32,
    /// When true, applies deterministic Fisher-Yates permutation to unit order.
    #[serde(default)]
    pub randomize_order: bool,
    #[serde(default = "default_selector_seed")]
    pub seed: u64,
    /// When true, `SplitText.progress` sweeps the selector offset smoothly across the text.
    #[serde(default = "default_true")]
    pub drive_offset_with_progress: bool,
    /// Optional Wiggly Selector frequency in wiggles/sec (`0.0` = disabled).
    #[serde(default)]
    pub wiggly_freq: f32,
    /// Wiggly Selector amplitude multiplier (`0.0..=1.0`).
    #[serde(default)]
    pub wiggly_amp: f32,
    /// Wiggly spatial correlation (`0.0` = independent chars, `1.0` = uniform).
    #[serde(default = "default_half")]
    pub wiggly_correlation: f32,
    // Per-unit animated property deltas modulated by selector weight `w in [-1, 1]`
    #[serde(default)]
    pub offset_x: f32,
    #[serde(default)]
    pub offset_y: f32,
    #[serde(default)]
    pub scale_delta: f32,
    #[serde(default)]
    pub rotation_deg: f32,
    #[serde(default)]
    pub opacity_from: Option<f32>,
    #[serde(default)]
    pub tracking_px: f32,
    #[serde(default)]
    pub hue_shift_deg: f32,
}

impl Default for TextAnimatorSpec {
    fn default() -> Self {
        Self {
            start: 0.0,
            end: 1.0,
            offset: 0.0,
            shape: TextRangeShape::RampUp,
            smoothness: default_smoothness(),
            randomize_order: false,
            seed: default_selector_seed(),
            drive_offset_with_progress: true,
            wiggly_freq: 0.0,
            wiggly_amp: 0.0,
            wiggly_correlation: default_half(),
            offset_x: 0.0,
            offset_y: 28.0,
            scale_delta: 0.0,
            rotation_deg: 0.0,
            opacity_from: Some(0.0),
            tracking_px: 0.0,
            hue_shift_deg: 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TextAnimatorUnitResult {
    pub weight: f32,
    pub offset_x: f32,
    pub offset_y: f32,
    pub scale: f32,
    pub rotation_deg: f32,
    pub opacity: f32,
    pub tracking_px: f32,
    pub hue_shift_deg: f32,
}

/// Evaluates the per-unit transform and color shift for an EffectCraft `TextAnimatorSpec`.
pub fn eval_text_animator_unit(
    spec: &TextAnimatorSpec,
    unit_idx: usize,
    unit_count: usize,
    progress: f32,
    time_sec: f32,
) -> TextAnimatorUnitResult {
    let total = unit_count.clamp(1, MAX_TEXT_SELECTOR_UNITS);
    let idx = unit_idx.min(total - 1);

    let mapped_idx = if spec.randomize_order && total > 1 {
        let mut perm: Vec<usize> = (0..total).collect();
        let mut rng = StudioRng::new(spec.seed ^ 0x5445_5854_5345_4C01);
        for k in (1..total).rev() {
            let j = (rng.next_u64() as usize) % (k + 1);
            perm.swap(k, j);
        }
        perm[idx]
    } else {
        idx
    };

    let u = ((mapped_idx as f32) + 0.5) / (total as f32);
    let sweep = if spec.drive_offset_with_progress {
        // Sweep from full active offset (1.0 weight) at progress=0 to fully settled (0.0) at progress=1
        progress.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let s = (spec.start + spec.offset + sweep).clamp(-1.0, 2.0);
    let e = (spec.end + spec.offset + sweep).clamp(-1.0, 2.0);
    let (lo, hi) = if s <= e { (s, e) } else { (e, s) };
    let span = (hi - lo).max(1e-4);

    let mut weight = if u < lo {
        match spec.shape {
            TextRangeShape::RampDown => 1.0,
            _ => 0.0,
        }
    } else if u > hi {
        match spec.shape {
            TextRangeShape::RampUp => 1.0,
            _ => 0.0,
        }
    } else {
        let t = ((u - lo) / span).clamp(0.0, 1.0);
        match spec.shape {
            TextRangeShape::Square => {
                let sm = spec.smoothness.clamp(0.0, 0.5);
                if sm <= 1e-4 {
                    1.0
                } else {
                    let edge_l = (t / sm).clamp(0.0, 1.0);
                    let edge_r = ((1.0 - t) / sm).clamp(0.0, 1.0);
                    edge_l.min(edge_r)
                }
            }
            TextRangeShape::RampUp => t,
            TextRangeShape::RampDown => 1.0 - t,
            TextRangeShape::Triangle => 1.0 - (2.0 * t - 1.0).abs(),
            TextRangeShape::Round => (1.0 - (2.0 * t - 1.0).powi(2)).max(0.0).sqrt(),
            TextRangeShape::Smooth => 0.5 - 0.5 * (t * std::f32::consts::TAU).cos(),
        }
    };

    if spec.wiggly_freq > 1e-3 && spec.wiggly_amp.abs() > 1e-4 {
        let corr = spec.wiggly_correlation.clamp(0.0, 1.0);
        let spatial = (mapped_idx as f64) * f64::from(1.0 - corr * 0.92) * 0.85;
        let temporal = f64::from(time_sec) * f64::from(spec.wiggly_freq.clamp(0.05, 30.0));
        let wig = noise_2d(spec.seed ^ 0x5749_474C, spatial, temporal) as f32;
        weight = (weight + wig * spec.wiggly_amp).clamp(-1.0, 1.5);
    }

    let opacity = match spec.opacity_from {
        Some(op0) => (1.0 + (op0.clamp(0.0, 1.0) - 1.0) * weight.clamp(0.0, 1.0)).clamp(0.0, 1.0),
        None => 1.0,
    };

    TextAnimatorUnitResult {
        weight,
        offset_x: spec.offset_x * weight,
        offset_y: spec.offset_y * weight,
        scale: (1.0 + spec.scale_delta * weight).clamp(0.05, 6.0),
        rotation_deg: spec.rotation_deg * weight,
        opacity,
        tracking_px: spec.tracking_px * weight,
        hue_shift_deg: spec.hue_shift_deg * weight,
    }
}

// ── Responsive Design — Time (Protected Intro/Outro Spans) ───────────────────

/// Preserves protected intro & outro animation spans at 100% native speed while stretching or
/// compressing the unprotected middle span to match any target scene duration (e.g. voiceover).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ResponsiveTimeSpec {
    /// Native scene design duration in seconds before stretching.
    pub source_duration_sec: f32,
    /// Protected intro span from `[0, protected_intro_sec]` played at 100% speed.
    #[serde(default)]
    pub protected_intro_sec: f32,
    /// Protected outro span at the end of the scene played at 100% speed.
    #[serde(default)]
    pub protected_outro_sec: f32,
}

/// Maps `local_sec` inside a scene of `target_duration_sec` back into the original design timeline
/// honoring `ResponsiveTimeSpec` protected intro/outro spans.
pub fn eval_responsive_time_sec(
    local_sec: f64,
    target_duration_sec: f64,
    spec: ResponsiveTimeSpec,
) -> f64 {
    let src_dur = f64::from(spec.source_duration_sec).max(0.05);
    let tgt_dur = target_duration_sec.max(0.05);
    let intro = f64::from(spec.protected_intro_sec.max(0.0)).min(src_dur * 0.45).min(tgt_dur * 0.45);
    let outro = f64::from(spec.protected_outro_sec.max(0.0)).min((src_dur - intro) * 0.9).min((tgt_dur - intro) * 0.9);

    let t = local_sec.clamp(0.0, tgt_dur);
    if t <= intro {
        return t;
    }
    let tgt_outro_start = (tgt_dur - outro).max(intro);
    let src_outro_start = (src_dur - outro).max(intro);
    if t >= tgt_outro_start {
        return (src_outro_start + (t - tgt_outro_start)).clamp(0.0, src_dur);
    }
    let tgt_mid = (tgt_outro_start - intro).max(1e-5);
    let src_mid = (src_outro_start - intro).max(0.0);
    let frac = ((t - intro) / tgt_mid).clamp(0.0, 1.0);
    intro + frac * src_mid
}

// ── EffectCraft 8-Probe Adaptive Shutter-Angle Motion Blur Estimator ─────────

const SHUTTER_PROBES: usize = 8;

/// Estimates the optimal sub-frame motion-blur sample count (`1..=max_samples`) by probing
/// active motion tracks and 2D camera velocity across 8 points in the shutter window.
/// Static frames return `1` (zero wasted multi-sample work); fast motion smoothly scales up.
pub fn estimate_adaptive_blur_samples(
    tracks: &[MotionTrack],
    camera: Option<&Camera2D>,
    local_sec: f64,
    shutter_sec: f64,
    max_samples: u8,
) -> usize {
    let cap = usize::from(max_samples.clamp(1, MAX_ADAPTIVE_BLUR_SAMPLES));
    if cap <= 1 || shutter_sec <= 1e-5 {
        return 1;
    }

    let mut max_travel_px = 0.0_f64;
    if let Some(cam) = camera
        && cam.shake_amp > 0.25
    {
        max_travel_px = max_travel_px.max(f64::from(cam.shake_amp) * 0.5);
    }

    let t0 = (local_sec - shutter_sec * 0.5).max(0.0);
    for tr in tracks {
        let weight_px = match tr.property {
            MotionProperty::TranslateX
            | MotionProperty::TranslateY
            | MotionProperty::CameraPanX
            | MotionProperty::CameraPanY
            | MotionProperty::SpotlightX
            | MotionProperty::SpotlightY
            | MotionProperty::NoiseDriftX
            | MotionProperty::NoiseDriftY => 1.0,
            MotionProperty::RotationDeg
            | MotionProperty::CameraRotate
            | MotionProperty::SkewX
            | MotionProperty::SkewY
            | MotionProperty::PerspectiveRx
            | MotionProperty::PerspectiveRy => 3.5,
            MotionProperty::Scale
            | MotionProperty::ScaleX
            | MotionProperty::ScaleY
            | MotionProperty::CameraZoom => 180.0,
            MotionProperty::FollowPath | MotionProperty::TrimStart | MotionProperty::TrimEnd | MotionProperty::Progress => 220.0,
            _ => 0.0,
        };
        if weight_px <= 0.0 {
            continue;
        }
        let dur = f64::from(tr.duration_sec).max(1e-4);
        let start = f64::from(tr.start_sec);
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for p in 0..SHUTTER_PROBES {
            let frac = (p as f64) / ((SHUTTER_PROBES - 1) as f64);
            let ts = t0 + frac * shutter_sec;
            let u = ((ts - start) / dur).clamp(0.0, 1.0);
            let e = tr.easing.eval(u, dur);
            let val = f64::from(tr.from) + f64::from(tr.to - tr.from) * e;
            lo = lo.min(val);
            hi = hi.max(val);
        }
        max_travel_px = max_travel_px.max((hi - lo) * weight_px);
    }

    if max_travel_px < 0.75 {
        return 1;
    }
    (max_travel_px.ceil() as usize).clamp(2, cap)
}

fn default_one() -> f32 {
    1.0
}
fn default_smoothness() -> f32 {
    0.35
}
fn default_selector_seed() -> u64 {
    0x5345_4C45_4354_3031
}
fn default_true() -> bool {
    true
}
fn default_half() -> f32 {
    0.5
}
