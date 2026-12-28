//! EffectCraft-inspired Procedural Vector Shape Operators (100% pure Rust, deterministic,
//! bounded segment budgets, exact analytical Jacobian cubic tangent mapping on `Twist`).

use crate::compositor::{MAX_SHAPE_OP_SEGMENTS, MAX_SHAPE_OPS};
use crate::motion::fbm_2d;
use crate::svg_path::trim_bez_path;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use vello_cpu::kurbo::{
    Affine, BezPath, CubicBez, ParamCurve, ParamCurveArclen, PathEl, PathSeg, Point, Shape, Vec2,
};

/// Declarative procedural shape operator stack applied to any `BezPath` before painting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ShapeOperator {
    /// Trims path(s) to `[start, end]` (`0.0..=1.0`) with wrap-around `offset_deg` (`0..360`).
    /// When `individual` is true, trims each subpath independently; otherwise trims as one chain.
    TrimPaths {
        #[serde(default)]
        start: f32,
        #[serde(default = "default_one")]
        end: f32,
        #[serde(default)]
        offset_deg: f32,
        #[serde(default)]
        individual: bool,
    },
    /// Circular-arc cubic Bézier corner filleting at tangent discontinuities.
    RoundCorners {
        #[serde(default = "default_corner_radius")]
        radius: f32,
    },
    /// Centroid-relative vertex/handle cubic warp (positive = floral bloat, negative = starburst pucker).
    PuckerBloat {
        #[serde(default = "default_pucker_amount")]
        amount_pct: f32,
    },
    /// Radial angle twist with exact analytical Jacobian transformation of cubic Bézier handles.
    Twist {
        #[serde(default = "default_twist_deg")]
        angle_deg: f32,
        #[serde(default)]
        center_x: Option<f32>,
        #[serde(default)]
        center_y: Option<f32>,
    },
    /// Arc-length resampled alternating perpendicular ridges (sharp corner or smooth cubic peaks).
    ZigZag {
        #[serde(default = "default_zigzag_size")]
        size: f32,
        #[serde(default = "default_zigzag_ridges")]
        ridges_per_seg: u32,
        #[serde(default = "default_true")]
        smooth: bool,
    },
    /// Deterministic seeded fBm organic path displacement (`wiggles_per_sec` animates over `time_sec`).
    WigglePaths {
        #[serde(default = "default_wiggle_size")]
        size: f32,
        #[serde(default = "default_wiggle_detail")]
        detail: f32,
        #[serde(default = "default_wiggle_wps")]
        wiggles_per_sec: f32,
        #[serde(default = "default_wiggle_corr")]
        correlation: f32,
        #[serde(default)]
        phase: f32,
        #[serde(default = "default_shape_seed")]
        seed: u64,
    },
    /// Geometric path-level repeater cloning and transforming the path `copies` times.
    PathRepeater {
        #[serde(default = "default_copies")]
        copies: u32,
        #[serde(default)]
        offset_x: f32,
        #[serde(default)]
        offset_y: f32,
        #[serde(default)]
        rotation_deg: f32,
        #[serde(default = "default_one")]
        scale: f32,
        #[serde(default)]
        anchor_x: Option<f32>,
        #[serde(default)]
        anchor_y: Option<f32>,
    },
}

/// Applies an ordered stack of EffectCraft `ShapeOperator`s deterministically to `path`.
pub fn apply_shape_operators(path: &BezPath, ops: &[ShapeOperator], time_sec: f32) -> BezPath {
    if ops.is_empty() || path.elements().is_empty() {
        return path.clone();
    }
    let mut cur = path.clone();
    for op in ops.iter().take(MAX_SHAPE_OPS) {
        if cur.elements().len() > MAX_SHAPE_OP_SEGMENTS {
            break;
        }
        cur = match op {
            ShapeOperator::TrimPaths {
                start,
                end,
                offset_deg,
                individual,
            } => apply_trim_paths(&cur, *start, *end, *offset_deg, *individual),
            ShapeOperator::RoundCorners { radius } => apply_round_corners(&cur, f64::from(*radius)),
            ShapeOperator::PuckerBloat { amount_pct } => {
                apply_pucker_bloat(&cur, f64::from(*amount_pct))
            }
            ShapeOperator::Twist {
                angle_deg,
                center_x,
                center_y,
            } => apply_twist(&cur, f64::from(*angle_deg), *center_x, *center_y),
            ShapeOperator::ZigZag {
                size,
                ridges_per_seg,
                smooth,
            } => apply_zig_zag(&cur, f64::from(*size), *ridges_per_seg, *smooth),
            ShapeOperator::WigglePaths {
                size,
                detail,
                wiggles_per_sec,
                correlation,
                phase,
                seed,
            } => apply_wiggle_paths(
                &cur,
                f64::from(*size),
                f64::from(*detail),
                f64::from(*wiggles_per_sec),
                f64::from(*correlation),
                f64::from(*phase),
                *seed,
                f64::from(time_sec),
            ),
            ShapeOperator::PathRepeater {
                copies,
                offset_x,
                offset_y,
                rotation_deg,
                scale,
                anchor_x,
                anchor_y,
            } => apply_path_repeater(
                &cur,
                *copies,
                f64::from(*offset_x),
                f64::from(*offset_y),
                f64::from(*rotation_deg),
                f64::from(*scale),
                *anchor_x,
                *anchor_y,
            ),
        };
    }
    cur
}

// ── 1. Trim Paths (Simultaneous & Per-Subpath with Wrap-Around Offset) ───────

fn apply_trim_paths(
    path: &BezPath,
    start: f32,
    end: f32,
    offset_deg: f32,
    individual: bool,
) -> BezPath {
    let s_raw = f64::from(start.clamp(0.0, 1.0));
    let e_raw = f64::from(end.clamp(0.0, 1.0));
    let (lo, hi) = if s_raw <= e_raw {
        (s_raw, e_raw)
    } else {
        (e_raw, s_raw)
    };
    let span = hi - lo;
    if span <= 1e-6 {
        return BezPath::new();
    }
    if span >= 1.0 - 1e-6 {
        return path.clone();
    }

    let offset_frac = f64::from(offset_deg).rem_euclid(360.0) / 360.0;
    let trim_one = |p: &BezPath| -> BezPath {
        let a = (lo + offset_frac).rem_euclid(1.0);
        let b = a + span;
        if b <= 1.0 {
            trim_bez_path(p, a, b)
        } else {
            let mut combined = trim_bez_path(p, a, 1.0);
            let wrap = trim_bez_path(p, 0.0, b - 1.0);
            for el in wrap.elements() {
                combined.push(*el);
            }
            combined
        }
    };

    if !individual {
        return trim_one(path);
    }

    let mut out = BezPath::new();
    for sub in split_subpaths(path) {
        let trimmed = trim_one(&sub);
        for el in trimmed.elements() {
            out.push(*el);
        }
    }
    out
}

// ── 2. Round Corners (Circular-Arc Cubic Fillet) ─────────────────────────────

fn apply_round_corners(path: &BezPath, radius: f64) -> BezPath {
    let r = radius.clamp(0.0, 256.0);
    if r <= 1e-3 {
        return path.clone();
    }
    let mut out = BezPath::new();
    for sub in split_subpaths(path) {
        let (pts, closed) = extract_subpath_polyline(&sub);
        if pts.len() < 3 {
            for el in sub.elements() {
                out.push(*el);
            }
            continue;
        }
        let n = pts.len();
        let mut started = false;
        let last_corner_idx = if closed { n } else { n - 1 };

        if !closed {
            out.move_to(pts[0]);
            started = true;
        }

        let start_i = if closed { 0 } else { 1 };
        for i in start_i..last_corner_idx {
            let prev = pts[(i + n - 1) % n];
            let curr = pts[i];
            let next = pts[(i + 1) % n];
            let v_in = curr - prev;
            let v_out = next - curr;
            let len_in = v_in.hypot();
            let len_out = v_out.hypot();
            if len_in < 1e-4 || len_out < 1e-4 {
                continue;
            }
            let d_in = v_in / len_in;
            let d_out = v_out / len_out;
            let dot = (-d_in).dot(d_out).clamp(-1.0, 1.0);
            let half_angle = dot.acos() * 0.5;
            if half_angle < 0.02 || (PI * 0.5 - half_angle).abs() < 1e-3 {
                if !started {
                    out.move_to(curr);
                    started = true;
                } else {
                    out.line_to(curr);
                }
                continue;
            }
            let max_trim = (len_in * 0.45).min(len_out * 0.45);
            let trim = (r / half_angle.tan()).min(max_trim);
            let actual_r = trim * half_angle.tan();
            let p_start = curr - d_in * trim;
            let p_end = curr + d_out * trim;
            // Exact circular arc cubic Bézier handle factor: k = (4/3) * tan(sweep / 4)
            let sweep = PI - 2.0 * half_angle;
            let handle_len = (4.0 / 3.0) * (sweep * 0.25).tan() * actual_r;
            let c1 = p_start + d_in * handle_len;
            let c2 = p_end - d_out * handle_len;

            if !started {
                out.move_to(p_start);
                started = true;
            } else {
                out.line_to(p_start);
            }
            out.curve_to(c1, c2, p_end);
        }

        if closed {
            out.close_path();
        } else if let Some(&last) = pts.last() {
            out.line_to(last);
        }
    }
    out
}

// ── 3. Pucker & Bloat (Centroid-Relative Cubic Warp) ─────────────────────────

fn apply_pucker_bloat(path: &BezPath, amount_pct: f64) -> BezPath {
    let amt = (amount_pct / 100.0).clamp(-3.0, 3.0);
    if amt.abs() < 1e-4 {
        return path.clone();
    }
    let bbox = path.bounding_box();
    let center = bbox.center();
    let mut out = BezPath::new();

    for sub in split_subpaths(path) {
        let mut cur = Point::ZERO;
        let mut start = Point::ZERO;
        let mut first_moved = false;
        let mut closed = false;

        for seg in sub.segments() {
            let cubic = seg_to_cubic(seg);
            let p0 = cubic.p0;
            let p3 = cubic.p3;
            // Pull vertices toward center for positive bloat, push handles outward (and vice versa)
            let v0 = lerp_pt(p0, center, amt * 0.5);
            let v3 = lerp_pt(p3, center, amt * 0.5);
            let mid_c1 = lerp_pt(cubic.p1, center, -amt * 0.85);
            let mid_c2 = lerp_pt(cubic.p2, center, -amt * 0.85);
            if !first_moved {
                out.move_to(v0);
                start = v0;
                first_moved = true;
            } else if cur.distance(v0) > 1e-3 {
                out.move_to(v0);
            }
            out.curve_to(mid_c1, mid_c2, v3);
            cur = v3;
        }
        if sub.elements().iter().any(|e| matches!(e, PathEl::ClosePath)) {
            closed = true;
        }
        if closed && first_moved {
            if cur.distance(start) > 1e-3 {
                out.line_to(start);
            }
            out.close_path();
        }
    }
    out
}

// ── 4. Twist (Radial Warp with Exact Analytical Jacobian Cubic Handles) ──────

fn apply_twist(
    path: &BezPath,
    angle_deg: f64,
    center_x: Option<f32>,
    center_y: Option<f32>,
) -> BezPath {
    if angle_deg.abs() < 1e-3 {
        return path.clone();
    }
    let bbox = path.bounding_box();
    let cx = center_x.map_or(bbox.center().x, f64::from);
    let cy = center_y.map_or(bbox.center().y, f64::from);
    let max_r = (bbox.width().hypot(bbox.height()) * 0.5).max(1.0);
    let k = angle_deg.to_radians() / max_r;

    let warp_pt = |p: Point| -> Point {
        let dx = p.x - cx;
        let dy = p.y - cy;
        let r = dx.hypot(dy);
        let theta = k * r;
        let (s, c) = theta.sin_cos();
        Point::new(cx + dx * c - dy * s, cy + dx * s + dy * c)
    };

    // Exact analytical 2x2 Jacobian J = d(warp_pt)/d(x, y) applied to cubic tangent vectors
    let warp_tangent = |p: Point, v: Vec2| -> Vec2 {
        let dx = p.x - cx;
        let dy = p.y - cy;
        let r = dx.hypot(dy);
        let theta = k * r;
        let (s, c) = theta.sin_cos();
        let rx = dx * c - dy * s;
        let ry = dx * s + dy * c;
        let base_x = v.x * c - v.y * s;
        let base_y = v.x * s + v.y * c;
        if r < 1e-5 {
            return Vec2::new(base_x, base_y);
        }
        let dr = (dx * v.x + dy * v.y) / r;
        let dtheta = k * dr;
        Vec2::new(base_x - ry * dtheta, base_y + rx * dtheta)
    };

    let mut out = BezPath::new();
    for sub in split_subpaths(path) {
        let mut started = false;
        let mut seg_count = 0usize;
        for seg in sub.segments() {
            // Subdivide long segments slightly so strong twists remain ultra-smooth
            let pieces = ((angle_deg.abs() / 45.0).ceil() as usize).clamp(1, 6);
            for i in 0..pieces {
                if seg_count >= MAX_SHAPE_OP_SEGMENTS {
                    break;
                }
                let t0 = (i as f64) / (pieces as f64);
                let t1 = ((i + 1) as f64) / (pieces as f64);
                let c = seg_to_cubic(seg.subsegment(t0..t1));
                let wp0 = warp_pt(c.p0);
                let wp3 = warp_pt(c.p3);
                let t_in = warp_tangent(c.p0, c.p1 - c.p0);
                let t_out = warp_tangent(c.p3, c.p2 - c.p3);
                if !started {
                    out.move_to(wp0);
                    started = true;
                }
                out.curve_to(wp0 + t_in, wp3 + t_out, wp3);
                seg_count += 1;
            }
        }
        if started && sub.elements().iter().any(|e| matches!(e, PathEl::ClosePath)) {
            out.close_path();
        }
    }
    out
}

// ── 5. Zig Zag (Arc-Length Resampled Corner or Smooth Cubic Ridges) ──────────

fn apply_zig_zag(path: &BezPath, size: f64, ridges_per_seg: u32, smooth: bool) -> BezPath {
    let amp = size.clamp(0.0, 200.0);
    let ridges = ridges_per_seg.clamp(1, 64) as usize;
    if amp < 0.05 {
        return path.clone();
    }
    let mut out = BezPath::new();
    let mut total_segs = 0usize;

    for sub in split_subpaths(path) {
        let closed = sub.elements().iter().any(|e| matches!(e, PathEl::ClosePath));
        let mut pts: Vec<Point> = Vec::new();
        let mut sign = 1.0_f64;

        for seg in sub.segments() {
            let steps = (ridges * 2).max(2);
            if total_segs + steps > MAX_SHAPE_OP_SEGMENTS {
                break;
            }
            for i in 0..steps {
                let t0 = (i as f64) / (steps as f64);
                let t1 = ((i + 1) as f64) / (steps as f64);
                let p = seg.eval(t0);
                let p_next = seg.eval(t1);
                let tang = p_next - p;
                let tlen = tang.hypot().max(1e-6);
                let normal = Vec2::new(-tang.y / tlen, tang.x / tlen);
                let displaced = if i == 0 && pts.is_empty() {
                    p
                } else {
                    p + normal * (amp * sign)
                };
                pts.push(displaced);
                sign = -sign;
                total_segs += 1;
            }
            if !closed {
                pts.push(seg.end());
            }
        }

        emit_catmull_or_polyline(&mut out, &pts, closed, smooth);
    }
    out
}

// ── 6. Wiggle Paths (Deterministic Seeded fBm Organic Displacement) ──────────

#[allow(clippy::too_many_arguments)]
fn apply_wiggle_paths(
    path: &BezPath,
    size: f64,
    detail: f64,
    wiggles_per_sec: f64,
    correlation: f64,
    phase: f64,
    seed: u64,
    time_sec: f64,
) -> BezPath {
    let amp = size.clamp(0.0, 200.0);
    if amp < 0.05 {
        return path.clone();
    }
    let det = detail.clamp(1.0, 32.0);
    let corr = correlation.clamp(0.0, 1.0);
    let t_coord = time_sec * wiggles_per_sec.clamp(0.0, 30.0) + phase;
    let mut out = BezPath::new();
    let mut budget = 0usize;

    for (sub_idx, sub) in split_subpaths(path).into_iter().enumerate() {
        let closed = sub.elements().iter().any(|e| matches!(e, PathEl::ClosePath));
        let mut pts: Vec<Point> = Vec::new();
        let mut cursor = 0usize;

        for seg in sub.segments() {
            let seg_len = seg.arclen(0.5).max(1.0);
            let steps = ((seg_len / 60.0) * det).round().clamp(2.0, 48.0) as usize;
            if budget + steps > MAX_SHAPE_OP_SEGMENTS {
                break;
            }
            for i in 0..steps {
                let u = (i as f64) / (steps as f64);
                let p = seg.eval(u);
                let spatial = (cursor as f64) * (1.15 - corr * 0.85) * 0.45 + (sub_idx as f64) * 5.3;
                let nx = fbm_2d(seed, spatial, t_coord, 3);
                let ny = fbm_2d(seed ^ 0xA5A5_5A5A, spatial + 17.1, t_coord + 3.7, 3);
                pts.push(Point::new(p.x + nx * amp, p.y + ny * amp));
                cursor += 1;
                budget += 1;
            }
            if !closed {
                pts.push(seg.end());
            }
        }
        emit_catmull_or_polyline(&mut out, &pts, closed, true);
    }
    out
}

// ── 7. Path Repeater ─────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn apply_path_repeater(
    path: &BezPath,
    copies: u32,
    offset_x: f64,
    offset_y: f64,
    rotation_deg: f64,
    scale: f64,
    anchor_x: Option<f32>,
    anchor_y: Option<f32>,
) -> BezPath {
    let n = copies.clamp(1, 64);
    if n <= 1 {
        return path.clone();
    }
    let bbox = path.bounding_box();
    let ax = anchor_x.map_or(bbox.center().x, f64::from);
    let ay = anchor_y.map_or(bbox.center().y, f64::from);
    let step_rot = rotation_deg.to_radians();
    let step_scale = scale.clamp(0.2, 2.0);
    let mut out = BezPath::new();

    for i in 0..n {
        if out.elements().len() + path.elements().len() > MAX_SHAPE_OP_SEGMENTS {
            break;
        }
        let fi = f64::from(i);
        let sc = step_scale.powi(i as i32);
        let tf = Affine::translate((ax + offset_x * fi, ay + offset_y * fi))
            * Affine::rotate(step_rot * fi)
            * Affine::scale(sc)
            * Affine::translate((-ax, -ay));
        let mut inst = path.clone();
        inst.apply_affine(tf);
        for el in inst.elements() {
            out.push(*el);
        }
    }
    out
}

// ── Subpath & Curve Helpers ──────────────────────────────────────────────────

fn split_subpaths(path: &BezPath) -> Vec<BezPath> {
    let mut subs = Vec::new();
    let mut cur = BezPath::new();
    for el in path.elements() {
        if matches!(el, PathEl::MoveTo(_)) && !cur.elements().is_empty() {
            subs.push(std::mem::take(&mut cur));
        }
        cur.push(*el);
    }
    if !cur.elements().is_empty() {
        subs.push(cur);
    }
    subs
}

fn extract_subpath_polyline(sub: &BezPath) -> (Vec<Point>, bool) {
    let mut pts = Vec::new();
    let mut closed = false;
    for el in sub.elements() {
        match *el {
            PathEl::MoveTo(p) | PathEl::LineTo(p) => {
                if pts.last().is_none_or(|prev: &Point| prev.distance(p) > 1e-3) {
                    pts.push(p);
                }
            }
            PathEl::QuadTo(p1, p2) => {
                if let Some(&p0) = pts.last() {
                    let seg = PathSeg::Quad(vello_cpu::kurbo::QuadBez::new(p0, p1, p2));
                    for k in 1..=6 {
                        pts.push(seg.eval((k as f64) / 6.0));
                    }
                }
            }
            PathEl::CurveTo(p1, p2, p3) => {
                if let Some(&p0) = pts.last() {
                    let seg = PathSeg::Cubic(CubicBez::new(p0, p1, p2, p3));
                    for k in 1..=8 {
                        pts.push(seg.eval((k as f64) / 8.0));
                    }
                }
            }
            PathEl::ClosePath => closed = true,
        }
    }
    if closed && pts.len() >= 2 && pts.first().zip(pts.last()).is_some_and(|(a, b)| a.distance(*b) < 1e-3) {
        pts.pop();
    }
    (pts, closed)
}

fn seg_to_cubic(seg: PathSeg) -> CubicBez {
    match seg {
        PathSeg::Line(l) => CubicBez::new(
            l.p0,
            lerp_pt(l.p0, l.p1, 1.0 / 3.0),
            lerp_pt(l.p0, l.p1, 2.0 / 3.0),
            l.p1,
        ),
        PathSeg::Quad(q) => q.raise(),
        PathSeg::Cubic(c) => c,
    }
}

#[inline]
fn lerp_pt(a: Point, b: Point, t: f64) -> Point {
    Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

fn emit_catmull_or_polyline(out: &mut BezPath, pts: &[Point], closed: bool, smooth: bool) {
    if pts.is_empty() {
        return;
    }
    out.move_to(pts[0]);
    if !smooth || pts.len() < 3 {
        for &p in &pts[1..] {
            out.line_to(p);
        }
        if closed {
            out.close_path();
        }
        return;
    }
    let n = pts.len();
    let seg_count = if closed { n } else { n - 1 };
    for i in 0..seg_count {
        let p0 = if closed {
            pts[(i + n - 1) % n]
        } else {
            pts[i.saturating_sub(1)]
        };
        let p1 = pts[i];
        let p2 = pts[(i + 1) % n];
        let p3 = if closed {
            pts[(i + 2) % n]
        } else {
            pts[(i + 2).min(n - 1)]
        };
        let c1 = p1 + (p2 - p0) / 6.0;
        let c2 = p2 - (p3 - p1) / 6.0;
        out.curve_to(c1, c2, p2);
    }
    if closed {
        out.close_path();
    }
}

fn default_one() -> f32 {
    1.0
}
fn default_corner_radius() -> f32 {
    12.0
}
fn default_pucker_amount() -> f32 {
    25.0
}
fn default_twist_deg() -> f32 {
    90.0
}
fn default_zigzag_size() -> f32 {
    10.0
}
fn default_zigzag_ridges() -> u32 {
    4
}
fn default_true() -> bool {
    true
}
fn default_wiggle_size() -> f32 {
    8.0
}
fn default_wiggle_detail() -> f32 {
    4.0
}
fn default_wiggle_wps() -> f32 {
    1.5
}
fn default_wiggle_corr() -> f32 {
    0.5
}
fn default_shape_seed() -> u64 {
    0x5348_4150_455F_3031
}
fn default_copies() -> u32 {
    4
}
