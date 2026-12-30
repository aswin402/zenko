//! Curve-Preserving Vector Geometry, Stroke Expansion, Variable-Width Strokes, Parametric
//! Primitives, Envelope Warps, Shape Blending, Vector Halftone, and Mesh Gradients.

use super::{MAX_BLEND_STEPS, MAX_HALFTONE_DOTS, MAX_MESH_SUBDIV};
use crate::constants::Rgba8;
use crate::darkroom::{LinearImageF32, linear_luma, linear_to_srgb};
use crate::motion::interpolate_rgba_oklab;
use crate::svg_path::interpolate_bez_path;
use crate::vector_ops::{PathBooleanOp, PathSampler, boolean_bez_paths};
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};
use vello_cpu::kurbo::{
    BezPath, Cap, Join, PathEl, Point, Rect, Shape, Stroke, StrokeOpts, stroke as kurbo_stroke,
};
use zenko_zcraft::constants::DocumentTheme;

// ============================================================================
// 1. Shared Vector Style, Pattern, and Filter Descriptors
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrokeCap {
    #[default]
    Round,
    Butt,
    Square,
}

impl StrokeCap {
    pub const fn to_kurbo(self) -> Cap {
        match self {
            Self::Round => Cap::Round,
            Self::Butt => Cap::Butt,
            Self::Square => Cap::Square,
        }
    }

    pub const fn as_svg_str(self) -> &'static str {
        match self {
            Self::Round => "round",
            Self::Butt => "butt",
            Self::Square => "square",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StrokeJoin {
    #[default]
    Round,
    Miter,
    Bevel,
}

impl StrokeJoin {
    pub const fn to_kurbo(self) -> Join {
        match self {
            Self::Round => Join::Round,
            Self::Miter => Join::Miter,
            Self::Bevel => Join::Bevel,
        }
    }

    pub const fn as_svg_str(self) -> &'static str {
        match self {
            Self::Round => "round",
            Self::Miter => "miter",
            Self::Bevel => "bevel",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VectorFillRule {
    #[default]
    NonZero,
    EvenOdd,
}

impl VectorFillRule {
    pub const fn as_svg_str(self) -> &'static str {
        match self {
            Self::NonZero => "nonzero",
            Self::EvenOdd => "evenodd",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VectorPatternKind {
    #[default]
    Dots,
    Lines,
    Crosshatch,
    Checker,
    DiagonalStripes,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VectorPatternSpec {
    #[serde(default, alias = "pattern")]
    pub pattern_kind: VectorPatternKind,
    #[serde(default = "default_pat_fg")]
    pub color: String,
    #[serde(default)]
    pub background: Option<String>,
    #[serde(default = "default_pat_spacing")]
    pub spacing: f32,
    #[serde(default = "default_pat_stroke")]
    pub stroke_width: f32,
    #[serde(default)]
    pub angle_deg: f32,
}

fn default_pat_fg() -> String {
    "accent".into()
}
fn default_pat_spacing() -> f32 {
    14.0
}
fn default_pat_stroke() -> f32 {
    2.0
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VectorFilterSpec {
    GaussianBlur {
        #[serde(default = "default_blur_std")]
        std_dev: f32,
    },
    DropShadow {
        #[serde(default)]
        dx: f32,
        #[serde(default = "default_ds_dy")]
        dy: f32,
        #[serde(default = "default_blur_std")]
        std_dev: f32,
        #[serde(default = "default_ds_color")]
        color: String,
    },
    Offset {
        dx: f32,
        dy: f32,
    },
}

fn default_blur_std() -> f32 {
    4.0
}
fn default_ds_dy() -> f32 {
    6.0
}
fn default_ds_color() -> String {
    "#00000088".into()
}

// ============================================================================
// 2. Schneider Cubic Bézier Curve Fitting & Curve-Preserving Booleans
// ============================================================================

#[inline]
fn v_add(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] + b[0], a[1] + b[1]]
}
#[inline]
fn v_sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}
#[inline]
fn v_scale(a: [f64; 2], s: f64) -> [f64; 2] {
    [a[0] * s, a[1] * s]
}
#[inline]
fn v_dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
#[inline]
fn v_dist2(a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    dx * dx + dy * dy
}
#[inline]
fn v_norm(a: [f64; 2]) -> [f64; 2] {
    let len = a[0].hypot(a[1]);
    if len > 1e-12 {
        [a[0] / len, a[1] / len]
    } else {
        [1.0, 0.0]
    }
}

#[inline]
fn eval_cubic(c: [[f64; 2]; 4], t: f64) -> [f64; 2] {
    let u = 1.0 - t;
    let b0 = u * u * u;
    let b1 = 3.0 * u * u * t;
    let b2 = 3.0 * u * t * t;
    let b3 = t * t * t;
    [
        b0 * c[0][0] + b1 * c[1][0] + b2 * c[2][0] + b3 * c[3][0],
        b0 * c[0][1] + b1 * c[1][1] + b2 * c[2][1] + b3 * c[3][1],
    ]
}

#[inline]
fn eval_cubic_d1(c: [[f64; 2]; 4], t: f64) -> [f64; 2] {
    let u = 1.0 - t;
    let d0 = v_scale(v_sub(c[1], c[0]), 3.0 * u * u);
    let d1 = v_scale(v_sub(c[2], c[1]), 6.0 * u * t);
    let d2 = v_scale(v_sub(c[3], c[2]), 3.0 * t * t);
    v_add(v_add(d0, d1), d2)
}

#[inline]
fn eval_cubic_d2(c: [[f64; 2]; 4], t: f64) -> [f64; 2] {
    let u = 1.0 - t;
    let a = v_sub(v_sub(c[2], v_scale(c[1], 2.0)), v_scale(c[0], -1.0));
    let b = v_sub(v_sub(c[3], v_scale(c[2], 2.0)), v_scale(c[1], -1.0));
    v_add(v_scale(a, 6.0 * u), v_scale(b, 6.0 * t))
}

fn chord_length_params(pts: &[[f64; 2]]) -> Vec<f64> {
    let n = pts.len();
    let mut u = vec![0.0_f64; n];
    for i in 1..n {
        u[i] = u[i - 1] + v_dist2(pts[i], pts[i - 1]).sqrt();
    }
    let total = u[n - 1].max(1e-9);
    for val in &mut u {
        *val /= total;
    }
    u
}

fn generate_cubic(
    pts: &[[f64; 2]],
    u: &[f64],
    t_hat1: [f64; 2],
    t_hat2: [f64; 2],
) -> [[f64; 2]; 4] {
    let first = pts[0];
    let last = pts[pts.len() - 1];
    let mut c00 = 0.0_f64;
    let mut c01 = 0.0_f64;
    let mut c11 = 0.0_f64;
    let mut x0 = 0.0_f64;
    let mut x1 = 0.0_f64;

    for (pt, &ui) in pts.iter().zip(u.iter()) {
        let om = 1.0 - ui;
        let b0 = om * om * om;
        let b1 = 3.0 * om * om * ui;
        let b2 = 3.0 * om * ui * ui;
        let b3 = ui * ui * ui;

        let a1 = v_scale(t_hat1, b1);
        let a2 = v_scale(t_hat2, b2);
        c00 += v_dot(a1, a1);
        c01 += v_dot(a1, a2);
        c11 += v_dot(a2, a2);

        let base = v_add(v_scale(first, b0 + b1), v_scale(last, b2 + b3));
        let tmp = v_sub(*pt, base);
        x0 += v_dot(a1, tmp);
        x1 += v_dot(a2, tmp);
    }

    let det = c00 * c11 - c01 * c01;
    let (alpha_l, alpha_r) = if det.abs() > 1e-12 {
        ((x0 * c11 - x1 * c01) / det, (c00 * x1 - c01 * x0) / det)
    } else {
        (0.0, 0.0)
    };

    let seg_len = v_dist2(first, last).sqrt();
    let eps = 1e-6 * seg_len.max(1.0);
    let (al, ar) = if alpha_l < eps || alpha_r < eps {
        let d = seg_len / 3.0;
        (d, d)
    } else {
        (alpha_l, alpha_r)
    };

    [
        first,
        v_add(first, v_scale(t_hat1, al)),
        v_add(last, v_scale(t_hat2, ar)),
        last,
    ]
}

fn max_fit_error(pts: &[[f64; 2]], bez: [[f64; 2]; 4], u: &[f64]) -> (f64, usize) {
    let mut max_err = 0.0_f64;
    let mut split_idx = pts.len() / 2;
    for i in 1..(pts.len().saturating_sub(1)) {
        let err = v_dist2(eval_cubic(bez, u[i]), pts[i]);
        if err >= max_err {
            max_err = err;
            split_idx = i;
        }
    }
    (max_err, split_idx)
}

fn reparameterize_newton(pts: &[[f64; 2]], u: &mut [f64], bez: [[f64; 2]; 4]) {
    for (pt, ui) in pts.iter().zip(u.iter_mut()) {
        let q = eval_cubic(bez, *ui);
        let q1 = eval_cubic_d1(bez, *ui);
        let q2 = eval_cubic_d2(bez, *ui);
        let diff = v_sub(q, *pt);
        let num = v_dot(diff, q1);
        let den = v_dot(q1, q1) + v_dot(diff, q2);
        if den.abs() > 1e-12 {
            *ui = (*ui - num / den).clamp(0.0, 1.0);
        }
    }
}

fn fit_cubic_recursive(
    pts: &[[f64; 2]],
    t_hat1: [f64; 2],
    t_hat2: [f64; 2],
    error_sq: f64,
    depth: u8,
    out: &mut Vec<[[f64; 2]; 4]>,
) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    if n == 2 {
        let d = v_dist2(pts[0], pts[1]).sqrt() / 3.0;
        out.push([
            pts[0],
            v_add(pts[0], v_scale(t_hat1, d)),
            v_add(pts[1], v_scale(t_hat2, d)),
            pts[1],
        ]);
        return;
    }

    let mut u = chord_length_params(pts);
    let mut bez = generate_cubic(pts, &u, t_hat1, t_hat2);
    let (mut err, mut split) = max_fit_error(pts, bez, &u);
    if err <= error_sq || depth >= 10 {
        out.push(bez);
        return;
    }

    // Up to 4 Newton-Raphson reparameterization refinements before splitting
    if err < error_sq * 4.5 {
        for _ in 0..4 {
            reparameterize_newton(pts, &mut u, bez);
            bez = generate_cubic(pts, &u, t_hat1, t_hat2);
            let (e2, sp2) = max_fit_error(pts, bez, &u);
            err = e2;
            split = sp2;
            if err <= error_sq {
                out.push(bez);
                return;
            }
        }
    }

    let split = split.clamp(1, n - 2);
    let t_center = v_norm(v_sub(pts[split - 1], pts[split + 1]));
    fit_cubic_recursive(&pts[..=split], t_hat1, t_center, error_sq, depth + 1, out);
    fit_cubic_recursive(
        &pts[split..],
        v_scale(t_center, -1.0),
        t_hat2,
        error_sq,
        depth + 1,
        out,
    );
}

/// Philip J. Schneider (1990) C1 cubic Bézier spline fitter with automatic sharp-corner splitting.
pub fn fit_cubic_bezier_chain(
    pts: &[[f64; 2]],
    closed: bool,
    tolerance_px: f64,
    corner_angle_deg: f64,
) -> BezPath {
    let mut out = BezPath::new();
    if pts.len() < 2 {
        return out;
    }
    let tol = tolerance_px.clamp(0.08, 20.0);
    let err_sq = tol * tol;
    let cos_corner = corner_angle_deg.clamp(15.0, 175.0).to_radians().cos();

    // Detect sharp corner indices so geometric corners stay crisp while curved spans become smooth cubics
    let mut corners: Vec<usize> = Vec::new();
    let n = pts.len();
    if !closed {
        corners.push(0);
    }
    for i in 0..n {
        if !closed && (i == 0 || i == n - 1) {
            continue;
        }
        let prev = pts[(i + n - 1) % n];
        let cur = pts[i];
        let next = pts[(i + 1) % n];
        let d_in = v_norm(v_sub(cur, prev));
        let d_out = v_norm(v_sub(next, cur));
        // Turning angle > corner_angle_deg means dot(d_in, d_out) < cos(corner_angle_deg)
        if v_dot(d_in, d_out) < cos_corner {
            corners.push(i);
        }
    }
    if !closed {
        corners.push(n - 1);
    } else if corners.is_empty() {
        corners.push(0);
    }

    let mut spans: Vec<Vec<[f64; 2]>> = Vec::new();
    if closed {
        let m = corners.len();
        for ci in 0..m {
            let start = corners[ci];
            let end = corners[(ci + 1) % m];
            let mut span = Vec::new();
            let mut idx = start;
            loop {
                span.push(pts[idx]);
                if idx == end && span.len() > 1 {
                    break;
                }
                idx = (idx + 1) % n;
                if span.len() > n + 1 {
                    break;
                }
            }
            if span.len() >= 2 {
                spans.push(span);
            }
        }
    } else {
        for win in corners.windows(2) {
            if win[1] > win[0] {
                spans.push(pts[win[0]..=win[1]].to_vec());
            }
        }
    }

    let mut moved = false;
    for span in spans {
        if span.len() == 2 {
            if !moved {
                out.move_to(Point::new(span[0][0], span[0][1]));
                moved = true;
            }
            out.line_to(Point::new(span[1][0], span[1][1]));
            continue;
        }
        let t1 = v_norm(v_sub(span[1], span[0]));
        let t2 = v_norm(v_sub(span[span.len() - 2], span[span.len() - 1]));
        let mut cubics = Vec::new();
        fit_cubic_recursive(&span, t1, t2, err_sq, 0, &mut cubics);
        for c in cubics {
            if !moved {
                out.move_to(Point::new(c[0][0], c[0][1]));
                moved = true;
            }
            // Emit straight LineTo when control handles stay collinear within tolerance
            let l_err1 = pt_seg_dist(c[1], c[0], c[3]);
            let l_err2 = pt_seg_dist(c[2], c[0], c[3]);
            if l_err1.max(l_err2) < tol * 0.2 {
                out.line_to(Point::new(c[3][0], c[3][1]));
            } else {
                out.curve_to(
                    Point::new(c[1][0], c[1][1]),
                    Point::new(c[2][0], c[2][1]),
                    Point::new(c[3][0], c[3][1]),
                );
            }
        }
    }
    if closed && moved {
        out.close_path();
    }
    out
}

#[inline]
fn pt_seg_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = v_sub(b, a);
    let len2 = v_dot(ab, ab);
    if len2 <= 1e-12 {
        return v_dist2(p, a).sqrt();
    }
    let t = (v_dot(v_sub(p, a), ab) / len2).clamp(0.0, 1.0);
    v_dist2(p, v_add(a, v_scale(ab, t))).sqrt()
}

/// Refits every subpath in `path` into compact smooth cubic Bézier chains (preserving sharp corners).
pub fn refit_bez_path_cubics(path: &BezPath, tolerance_px: f64, corner_angle_deg: f64) -> BezPath {
    let mut combined = BezPath::new();
    let subpaths = flatten_to_subpaths(path, (tolerance_px * 0.35).clamp(0.15, 1.5));
    for (pts, closed) in subpaths {
        let fitted = fit_cubic_bezier_chain(&pts, closed, tolerance_px, corner_angle_deg);
        for el in fitted.elements() {
            combined.push(*el);
        }
    }
    combined
}

/// Curve-preserving pathfinder boolean: runs exact planar boolean followed by Schneider cubic
/// Bézier refitting so union/subtract/intersect/exclude of curved shapes stay smooth & compact.
pub fn boolean_bez_paths_smooth(
    a: &BezPath,
    b: &BezPath,
    op: PathBooleanOp,
    smooth_tol_px: f64,
) -> BezPath {
    let raw = boolean_bez_paths(a, b, op);
    if smooth_tol_px <= 1e-4 {
        return raw;
    }
    refit_bez_path_cubics(&raw, smooth_tol_px, 42.0)
}

fn flatten_to_subpaths(path: &BezPath, tol: f64) -> Vec<(Vec<[f64; 2]>, bool)> {
    let mut out = Vec::new();
    let mut cur: Vec<[f64; 2]> = Vec::new();
    let mut start = [0.0_f64; 2];

    let push_pt = |list: &mut Vec<[f64; 2]>, p: [f64; 2]| {
        if list.last().is_none_or(|&prev| v_dist2(prev, p) > 1e-8) {
            list.push(p);
        }
    };

    vello_cpu::kurbo::flatten(path.elements().iter().copied(), tol.max(0.1), |el| {
        match el {
            PathEl::MoveTo(p) => {
                if cur.len() >= 2 {
                    out.push((std::mem::take(&mut cur), false));
                } else {
                    cur.clear();
                }
                start = [p.x, p.y];
                cur.push(start);
            }
            PathEl::LineTo(p) => push_pt(&mut cur, [p.x, p.y]),
            PathEl::ClosePath => {
                if cur.len() >= 2
                    && let Some(&last) = cur.last()
                    && v_dist2(last, start) < 1e-6
                {
                    cur.pop();
                }
                if cur.len() >= 3 {
                    out.push((std::mem::take(&mut cur), true));
                } else {
                    cur.clear();
                }
            }
            _ => {}
        }
    });
    if cur.len() >= 2 {
        out.push((cur, false));
    }
    out
}

// ============================================================================
// 3. Expand Stroke (`kurbo::stroke`) & Variable-Width Stroke Profile (Width Tool)
// ============================================================================

/// Converts any stroked `BezPath` (with custom caps, joins, miter limit, and dashes) into a
/// clean filled vector outline `BezPath` via Nehab 2020 Euler-spiral stroke expansion.
pub fn expand_stroke_to_path(
    path: &BezPath,
    width: f64,
    cap: StrokeCap,
    join: StrokeJoin,
    miter_limit: f64,
    dashes: &[f64],
) -> BezPath {
    let mut style = Stroke::new(width.max(0.2))
        .with_caps(cap.to_kurbo())
        .with_join(join.to_kurbo())
        .with_miter_limit(miter_limit.clamp(1.0, 12.0));
    if !dashes.is_empty() {
        style = style.with_dashes(0.0, dashes.iter().copied());
    }
    let raw = kurbo_stroke(
        path.elements().iter().copied(),
        &style,
        &StrokeOpts::default(),
        0.25,
    );
    let mut closed = BezPath::new();
    let mut open_sub = false;
    for el in raw.elements() {
        match *el {
            PathEl::MoveTo(_) => {
                if open_sub {
                    closed.close_path();
                }
                closed.push(*el);
                open_sub = true;
            }
            PathEl::ClosePath => {
                closed.close_path();
                open_sub = false;
            }
            other => closed.push(other),
        }
    }
    if open_sub {
        closed.close_path();
    }
    closed
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct WidthProfileStop {
    /// Normalized arc-length position along the stroke in `[0.0, 1.0]`.
    pub t: f32,
    /// Optional symmetric total stroke width at `t` (split equally left/right when `left`/`right` omitted).
    #[serde(default)]
    pub width: Option<f32>,
    /// Optional asymmetric left half-width at `t`.
    #[serde(default)]
    pub left: Option<f32>,
    /// Optional asymmetric right half-width at `t`.
    #[serde(default)]
    pub right: Option<f32>,
}

impl WidthProfileStop {
    fn half_widths(&self) -> (f64, f64) {
        let base = f64::from(self.width.unwrap_or(6.0).max(0.0)) * 0.5;
        let l = self.left.map(|v| f64::from(v.max(0.0))).unwrap_or(base);
        let r = self.right.map(|v| f64::from(v.max(0.0))).unwrap_or(base);
        (l, r)
    }
}

fn eval_width_profile(stops: &[WidthProfileStop], t: f64) -> (f64, f64) {
    if stops.is_empty() {
        return (3.0, 3.0);
    }
    let u = t.clamp(0.0, 1.0);
    if stops.len() == 1 || u <= f64::from(stops[0].t) {
        return stops[0].half_widths();
    }
    let last = stops[stops.len() - 1];
    if u >= f64::from(last.t) {
        return last.half_widths();
    }
    for win in stops.windows(2) {
        let t0 = f64::from(win[0].t);
        let t1 = f64::from(win[1].t);
        if u >= t0 && u <= t1 {
            let span = (t1 - t0).max(1e-6);
            let k = ((u - t0) / span).clamp(0.0, 1.0);
            // Smooth C1 Hermite ease between width profile nodes
            let s = k * k * (3.0 - 2.0 * k);
            let (l0, r0) = win[0].half_widths();
            let (l1, r1) = win[1].half_widths();
            return (l0 + (l1 - l0) * s, r0 + (r1 - r0) * s);
        }
    }
    last.half_widths()
}

/// VectorCraft / Illustrator Width Tool: converts a centerline `BezPath` + variable-width profile
/// stops into a closed, Schneider-refitted calligraphic filled outline `BezPath`.
pub fn expand_variable_width_stroke(
    centerline: &BezPath,
    raw_stops: &[WidthProfileStop],
    cap: StrokeCap,
) -> BezPath {
    let mut stops = raw_stops.to_vec();
    stops.sort_by(|a, b| a.t.total_cmp(&b.t));

    let subpaths = flatten_to_subpaths(centerline, 0.5);
    let mut result = BezPath::new();

    for (pts, closed) in subpaths {
        if pts.len() < 2 {
            continue;
        }
        let n = pts.len();
        let mut cum = vec![0.0_f64; n];
        for i in 1..n {
            cum[i] = cum[i - 1] + v_dist2(pts[i], pts[i - 1]).sqrt();
        }
        let total = cum[n - 1].max(1e-6);

        let mut left_rail = Vec::with_capacity(n + 8);
        let mut right_rail = Vec::with_capacity(n + 8);

        for i in 0..n {
            let tangent = if closed {
                let prev = pts[(i + n - 1) % n];
                let next = pts[(i + 1) % n];
                v_norm(v_sub(next, prev))
            } else if i == 0 {
                v_norm(v_sub(pts[1], pts[0]))
            } else if i == n - 1 {
                v_norm(v_sub(pts[n - 1], pts[n - 2]))
            } else {
                v_norm(v_sub(pts[i + 1], pts[i - 1]))
            };
            let nx = -tangent[1];
            let ny = tangent[0];
            let t = cum[i] / total;
            let (lw, rw) = eval_width_profile(&stops, t);
            left_rail.push([pts[i][0] + nx * lw, pts[i][1] + ny * lw]);
            right_rail.push([pts[i][0] - nx * rw, pts[i][1] - ny * rw]);
        }

        if closed {
            let outer = fit_cubic_bezier_chain(&left_rail, true, 0.45, 50.0);
            right_rail.reverse();
            let inner = fit_cubic_bezier_chain(&right_rail, true, 0.45, 50.0);
            for el in outer.elements() {
                result.push(*el);
            }
            for el in inner.elements() {
                result.push(*el);
            }
        } else {
            let mut ring = Vec::with_capacity(n * 2 + 12);
            ring.extend_from_slice(&left_rail);

            // End cap around pts[n - 1]
            let end_t = v_norm(v_sub(pts[n - 1], pts[n - 2]));
            let (end_l, end_r) = eval_width_profile(&stops, 1.0);
            let end_rad = 0.5 * (end_l + end_r);
            if matches!(cap, StrokeCap::Round) && end_rad > 0.25 {
                let start_ang = (-end_t[0]).atan2(end_t[1]);
                for k in 1..6 {
                    let a = start_ang - (k as f64 / 6.0) * PI;
                    ring.push([
                        pts[n - 1][0] + a.cos() * end_rad,
                        pts[n - 1][1] + a.sin() * end_rad,
                    ]);
                }
            } else if matches!(cap, StrokeCap::Square) && end_rad > 0.25 {
                let l_tip = left_rail[n - 1];
                let r_tip = right_rail[n - 1];
                ring.push(v_add(l_tip, v_scale(end_t, end_rad)));
                ring.push(v_add(r_tip, v_scale(end_t, end_rad)));
            }

            for p in right_rail.iter().rev() {
                ring.push(*p);
            }

            // Start cap around pts[0]
            let start_t = v_norm(v_sub(pts[1], pts[0]));
            let (st_l, st_r) = eval_width_profile(&stops, 0.0);
            let st_rad = 0.5 * (st_l + st_r);
            if matches!(cap, StrokeCap::Round) && st_rad > 0.25 {
                let start_ang = start_t[0].atan2(-start_t[1]);
                for k in 1..6 {
                    let a = start_ang - (k as f64 / 6.0) * PI;
                    ring.push([
                        pts[0][0] + a.cos() * st_rad,
                        pts[0][1] + a.sin() * st_rad,
                    ]);
                }
            } else if matches!(cap, StrokeCap::Square) && st_rad > 0.25 {
                let r_tip = right_rail[0];
                let l_tip = left_rail[0];
                ring.push(v_sub(r_tip, v_scale(start_t, st_rad)));
                ring.push(v_sub(l_tip, v_scale(start_t, st_rad)));
            }

            let fitted = fit_cubic_bezier_chain(&ring, true, 0.45, 48.0);
            for el in fitted.elements() {
                result.push(*el);
            }
        }
    }
    result
}

// ============================================================================
// 4. Parametric Vector Primitives (Star, RegularPolygon, Arc, Spiral, Arrow)
// ============================================================================

fn rounded_polygon_to_path(verts: &[[f64; 2]], corner_radius: f64) -> BezPath {
    let mut bp = BezPath::new();
    let n = verts.len();
    if n < 3 {
        return bp;
    }
    let cr = corner_radius.max(0.0);
    if cr <= 1e-3 {
        bp.move_to(Point::new(verts[0][0], verts[0][1]));
        for v in &verts[1..] {
            bp.line_to(Point::new(v[0], v[1]));
        }
        bp.close_path();
        return bp;
    }

    for i in 0..n {
        let prev = verts[(i + n - 1) % n];
        let cur = verts[i];
        let next = verts[(i + 1) % n];
        let len_in = v_dist2(prev, cur).sqrt().max(1e-6);
        let len_out = v_dist2(next, cur).sqrt().max(1e-6);
        let r = cr.min(len_in * 0.45).min(len_out * 0.45);
        let d_in = v_norm(v_sub(prev, cur));
        let d_out = v_norm(v_sub(next, cur));
        let p_in = v_add(cur, v_scale(d_in, r));
        let p_out = v_add(cur, v_scale(d_out, r));
        if i == 0 {
            bp.move_to(Point::new(p_in[0], p_in[1]));
        } else {
            bp.line_to(Point::new(p_in[0], p_in[1]));
        }
        bp.quad_to(Point::new(cur[0], cur[1]), Point::new(p_out[0], p_out[1]));
    }
    bp.close_path();
    bp
}

pub fn build_star_path(
    cx: f64,
    cy: f64,
    points: u32,
    outer_r: f64,
    inner_r: f64,
    corner_radius: f64,
    rotation_deg: f64,
) -> BezPath {
    let n = points.clamp(3, 64) as usize;
    let rot = rotation_deg.to_radians() - PI * 0.5;
    let mut verts = Vec::with_capacity(n * 2);
    for i in 0..(n * 2) {
        let r = if i % 2 == 0 {
            outer_r.max(1.0)
        } else {
            inner_r.max(0.5)
        };
        let ang = rot + (i as f64) * PI / (n as f64);
        verts.push([cx + ang.cos() * r, cy + ang.sin() * r]);
    }
    rounded_polygon_to_path(&verts, corner_radius)
}

pub fn build_regular_polygon_path(
    cx: f64,
    cy: f64,
    sides: u32,
    radius: f64,
    corner_radius: f64,
    rotation_deg: f64,
) -> BezPath {
    let n = sides.clamp(3, 64) as usize;
    let rot = rotation_deg.to_radians() - PI * 0.5;
    let r = radius.max(1.0);
    let mut verts = Vec::with_capacity(n);
    for i in 0..n {
        let ang = rot + (i as f64) * TAU / (n as f64);
        verts.push([cx + ang.cos() * r, cy + ang.sin() * r]);
    }
    rounded_polygon_to_path(&verts, corner_radius)
}

fn push_circular_arc_cubics(
    bp: &mut BezPath,
    cx: f64,
    cy: f64,
    r: f64,
    a0: f64,
    a1: f64,
    move_first: bool,
) {
    let sweep = a1 - a0;
    let segs = ((sweep.abs() / (PI * 0.45)).ceil() as usize).clamp(1, 16);
    let step = sweep / (segs as f64);
    let k = (4.0 / 3.0) * (step * 0.25).tan();

    for i in 0..segs {
        let t0 = a0 + (i as f64) * step;
        let t1 = t0 + step;
        let (s0, c0) = t0.sin_cos();
        let (s1, c1) = t1.sin_cos();
        let p0 = Point::new(cx + r * c0, cy + r * s0);
        let p3 = Point::new(cx + r * c1, cy + r * s1);
        let p1 = Point::new(p0.x - k * r * s0, p0.y + k * r * c0);
        let p2 = Point::new(p3.x + k * r * s1, p3.y - k * r * c1);
        if i == 0 && move_first {
            bp.move_to(p0);
        }
        bp.curve_to(p1, p2, p3);
    }
}

/// Exact cubic-Bézier parametric Arc, Pie Wedge, or Donut Ring segment.
pub fn build_arc_path(
    cx: f64,
    cy: f64,
    outer_r: f64,
    inner_r: f64,
    start_angle_deg: f64,
    end_angle_deg: f64,
    pie: bool,
) -> BezPath {
    let mut bp = BezPath::new();
    let r_out = outer_r.max(1.0);
    let r_in = inner_r.clamp(0.0, r_out - 0.5);
    let a0 = (start_angle_deg - 90.0).to_radians();
    let mut a1 = (end_angle_deg - 90.0).to_radians();
    if (a1 - a0).abs() < 1e-4 {
        a1 = a0 + TAU * 0.75;
    }

    push_circular_arc_cubics(&mut bp, cx, cy, r_out, a0, a1, true);
    if r_in > 0.5 {
        let p_in_end = Point::new(cx + r_in * a1.cos(), cy + r_in * a1.sin());
        bp.line_to(p_in_end);
        push_circular_arc_cubics(&mut bp, cx, cy, r_in, a1, a0, false);
        bp.close_path();
    } else if pie {
        bp.line_to(Point::new(cx, cy));
        bp.close_path();
    }
    bp
}

/// Smooth cubic-fitted Archimedean or logarithmic Spiral path.
pub fn build_spiral_path(
    cx: f64,
    cy: f64,
    turns: f64,
    inner_r: f64,
    outer_r: f64,
    growth: f64,
) -> BezPath {
    let t_clamped = turns.clamp(0.25, 16.0);
    let samples = ((t_clamped * 36.0).ceil() as usize).clamp(24, 512);
    let r0 = inner_r.max(0.0);
    let r1 = outer_r.max(r0 + 2.0);
    let g = growth.clamp(0.3, 3.0);

    let mut pts = Vec::with_capacity(samples + 1);
    for i in 0..=samples {
        let frac = (i as f64) / (samples as f64);
        let r = r0 + (r1 - r0) * frac.powf(g);
        let ang = frac * t_clamped * TAU - PI * 0.5;
        pts.push([cx + ang.cos() * r, cy + ang.sin() * r]);
    }
    fit_cubic_bezier_chain(&pts, false, 0.35, 75.0)
}

/// Parametric clean polygon Arrow (`single` or `double_headed`) with exact shaft + arrowhead geometry.
pub fn build_arrow_path(
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    shaft_width: f64,
    head_length: f64,
    head_width: f64,
    double_headed: bool,
) -> BezPath {
    let mut bp = BezPath::new();
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = dx.hypot(dy);
    if len < 1e-4 {
        return bp;
    }
    let ux = dx / len;
    let uy = dy / len;
    let nx = -uy;
    let ny = ux;

    let max_hl = (len * if double_headed { 0.45 } else { 0.85 }).max(1e-3);
    let hl = head_length.clamp(4.0_f64.min(max_hl), max_hl);
    let sw = (shaft_width * 0.5).max(0.5);
    let hw = (head_width * 0.5).max(sw * 1.3);

    let pt = |along: f64, perp: f64| -> Point {
        Point::new(x1 + ux * along + nx * perp, y1 + uy * along + ny * perp)
    };

    if double_headed {
        bp.move_to(pt(0.0, 0.0));
        bp.line_to(pt(hl, hw));
        bp.line_to(pt(hl, sw));
        bp.line_to(pt(len - hl, sw));
        bp.line_to(pt(len - hl, hw));
        bp.line_to(pt(len, 0.0));
        bp.line_to(pt(len - hl, -hw));
        bp.line_to(pt(len - hl, -sw));
        bp.line_to(pt(hl, -sw));
        bp.line_to(pt(hl, -hw));
        bp.close_path();
    } else {
        bp.move_to(pt(0.0, sw));
        bp.line_to(pt(len - hl, sw));
        bp.line_to(pt(len - hl, hw));
        bp.line_to(pt(len, 0.0));
        bp.line_to(pt(len - hl, -hw));
        bp.line_to(pt(len - hl, -sw));
        bp.line_to(pt(0.0, -sw));
        bp.close_path();
    }
    bp
}

// ============================================================================
// 5. Envelope Mesh Warp (`Arc`, `Arch`, `Flag`, `Wave`, `Bulge`, `Perspective`, `Quad`)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EnvelopeWarpSpec {
    Arc {
        #[serde(default = "default_warp_bend")]
        bend: f32,
    },
    Arch {
        #[serde(default = "default_warp_bend")]
        bend: f32,
    },
    Flag {
        #[serde(default = "default_warp_bend")]
        bend: f32,
    },
    Wave {
        #[serde(default = "default_warp_bend")]
        amplitude: f32,
        #[serde(default = "default_warp_freq")]
        cycles: f32,
    },
    Bulge {
        #[serde(default = "default_warp_bend")]
        strength: f32,
    },
    Perspective {
        /// Horizontal trapezoid taper at top edge (`-0.8..=0.8`).
        #[serde(default = "default_warp_bend")]
        top_taper: f32,
        #[serde(default)]
        skew_x: f32,
    },
    /// Bilinear free-form quad deformation in normalized `[0..1]` box coordinates.
    Quad {
        tl: [f32; 2],
        tr: [f32; 2],
        br: [f32; 2],
        bl: [f32; 2],
    },
}

fn default_warp_bend() -> f32 {
    0.35
}
fn default_warp_freq() -> f32 {
    1.5
}

/// Applies non-linear 2D envelope deformation to any `BezPath` and refits to smooth cubics.
pub fn warp_bez_path_envelope(path: &BezPath, spec: &EnvelopeWarpSpec) -> BezPath {
    let bbox: Rect = path.bounding_box();
    let w = bbox.width().max(1e-4);
    let h = bbox.height().max(1e-4);
    let x0 = bbox.x0;
    let y0 = bbox.y0;

    let map_pt = |p: [f64; 2]| -> [f64; 2] {
        let u = ((p[0] - x0) / w).clamp(0.0, 1.0);
        let v = ((p[1] - y0) / h).clamp(0.0, 1.0);
        let (nu, nv) = match spec {
            EnvelopeWarpSpec::Arc { bend } => {
                let b = f64::from(bend.clamp(-1.0, 1.0));
                let ang = (u - 0.5) * b * PI;
                let lift = (1.0 - ang.cos()) * 0.5 * b.signum() - b * 0.35 * (1.0 - (2.0 * u - 1.0).powi(2));
                (0.5 + (u - 0.5) * (1.0 - 0.12 * b.abs() * (1.0 - v)), v + lift)
            }
            EnvelopeWarpSpec::Arch { bend } => {
                let b = f64::from(bend.clamp(-1.0, 1.0));
                let arch = -b * (u * (1.0 - u) * 4.0) * 0.5;
                (u, v + arch)
            }
            EnvelopeWarpSpec::Flag { bend } => {
                let b = f64::from(bend.clamp(-1.0, 1.0));
                let wave = (u * TAU).sin() * b * 0.25;
                (u, v + wave)
            }
            EnvelopeWarpSpec::Wave { amplitude, cycles } => {
                let amp = f64::from(amplitude.clamp(-1.0, 1.0)) * 0.28;
                let cyc = f64::from(cycles.clamp(0.25, 8.0));
                (u, v + (u * cyc * TAU).sin() * amp)
            }
            EnvelopeWarpSpec::Bulge { strength } => {
                let s = f64::from(strength.clamp(-1.0, 1.0));
                let dx = u - 0.5;
                let dy = v - 0.5;
                let r2 = (dx * dx + dy * dy).min(0.5);
                let factor = 1.0 + s * (0.5 - r2) * 1.4;
                (0.5 + dx * factor, 0.5 + dy * factor)
            }
            EnvelopeWarpSpec::Perspective { top_taper, skew_x } => {
                let tap = f64::from(top_taper.clamp(-0.85, 0.85));
                let sk = f64::from(skew_x.clamp(-0.8, 0.8));
                let scale_x = 1.0 - tap * (1.0 - v);
                (0.5 + (u - 0.5) * scale_x + sk * (1.0 - v), v)
            }
            EnvelopeWarpSpec::Quad { tl, tr, br, bl } => {
                let top_x = f64::from(tl[0]) * (1.0 - u) + f64::from(tr[0]) * u;
                let top_y = f64::from(tl[1]) * (1.0 - u) + f64::from(tr[1]) * u;
                let bot_x = f64::from(bl[0]) * (1.0 - u) + f64::from(br[0]) * u;
                let bot_y = f64::from(bl[1]) * (1.0 - u) + f64::from(br[1]) * u;
                (top_x * (1.0 - v) + bot_x * v, top_y * (1.0 - v) + bot_y * v)
            }
        };
        [x0 + nu * w, y0 + nv * h]
    };

    let subpaths = flatten_to_subpaths(path, 0.8);
    let mut out = BezPath::new();
    for (pts, closed) in subpaths {
        let warped: Vec<[f64; 2]> = pts.into_iter().map(map_pt).collect();
        let fitted = fit_cubic_bezier_chain(&warped, closed, 0.55, 48.0);
        for el in fitted.elements() {
            out.push(*el);
        }
    }
    out
}

// ============================================================================
// 6. Shape Blend (Morph + Oklab Color + Optional Spine Path)
// ============================================================================

#[derive(Debug, Clone)]
pub struct ShapeBlendStep {
    pub path: BezPath,
    pub color: Rgba8,
    pub t: f32,
}

/// Generates `steps` smooth interpolated shapes between `from` and `to` (with perceptual Oklab
/// color blending and optional `spine` trajectory alignment).
pub fn blend_bez_paths_steps(
    from: &BezPath,
    to: &BezPath,
    steps: u32,
    from_color: Rgba8,
    to_color: Rgba8,
    spine: Option<&BezPath>,
) -> Vec<ShapeBlendStep> {
    let count = steps.clamp(2, MAX_BLEND_STEPS as u32);
    let sampler = spine.map(|sp| PathSampler::from_bez_path(sp, 0.5));
    let mut out = Vec::with_capacity(count as usize);

    for i in 0..count {
        let t = (i as f64) / ((count - 1) as f64);
        let mut p = interpolate_bez_path(from, to, t, 64);
        if let Some(ref s) = sampler
            && let Some(sample) = s.sample_at(s.total_length * t)
        {
            let bb = p.bounding_box();
            let dx = f64::from(sample.x) - bb.center().x;
            let dy = f64::from(sample.y) - bb.center().y;
            p.apply_affine(vello_cpu::kurbo::Affine::translate((dx, dy)));
        }
        out.push(ShapeBlendStep {
            path: p,
            color: interpolate_rgba_oklab(from_color, to_color, t as f32),
            t: t as f32,
        });
    }
    out
}

// ============================================================================
// 7. Vector Halftone Screen Generator & Coons-Patch Mesh Gradient Tessellator
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HalftoneShape {
    #[default]
    Circle,
    Diamond,
    Square,
    Line,
}

/// Generates clean resolution-independent vector halftone dots/lines over `(x, y, w, h)` sampled
/// from an optional `LinearImageF32` (falls back to a smooth diagonal ramp if `source` is `None`).
#[allow(clippy::too_many_arguments)]
pub fn generate_vector_halftone(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    source: Option<&LinearImageF32>,
    cell_px: f32,
    angle_deg: f32,
    shape: HalftoneShape,
    invert: bool,
) -> BezPath {
    let cell = cell_px.clamp(3.0, 64.0) as f64;
    let rad = f64::from(angle_deg).to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let cx = f64::from(x) + f64::from(w) * 0.5;
    let cy = f64::from(y) + f64::from(h) * 0.5;
    let diag = f64::from(w).hypot(f64::from(h)) * 0.55;
    let half_steps = (diag / cell).ceil() as i32;

    let mut out = BezPath::new();
    let mut emitted = 0usize;

    for gy in -half_steps..=half_steps {
        for gx in -half_steps..=half_steps {
            if emitted >= MAX_HALFTONE_DOTS {
                return out;
            }
            let lx = (gx as f64) * cell;
            let ly = (gy as f64) * cell;
            let px = cx + lx * cos_a - ly * sin_a;
            let py = cy + lx * sin_a + ly * cos_a;
            if px < f64::from(x)
                || px > f64::from(x + w)
                || py < f64::from(y)
                || py > f64::from(y + h)
            {
                continue;
            }
            let u = ((px - f64::from(x)) / f64::from(w).max(1.0)).clamp(0.0, 1.0);
            let v = ((py - f64::from(y)) / f64::from(h).max(1.0)).clamp(0.0, 1.0);

            let luma = if let Some(img) = source {
                let ix = (u * f64::from(img.width.saturating_sub(1))).round() as i32;
                let iy = (v * f64::from(img.height.saturating_sub(1))).round() as i32;
                let p = img.get_clamped(ix, iy);
                f64::from(linear_to_srgb(linear_luma([p[0], p[1], p[2]])))
            } else {
                0.15 + 0.75 * (0.5 * u + 0.5 * v)
            };

            let weight = if invert { luma } else { 1.0 - luma };
            let r = (weight.clamp(0.0, 1.0).sqrt() * cell * 0.46).min(cell * 0.48);
            if r < 0.35 {
                continue;
            }
            emitted += 1;

            match shape {
                HalftoneShape::Circle => {
                    let k = 0.552_284_75 * r;
                    out.move_to(Point::new(px + r, py));
                    out.curve_to(
                        Point::new(px + r, py + k),
                        Point::new(px + k, py + r),
                        Point::new(px, py + r),
                    );
                    out.curve_to(
                        Point::new(px - k, py + r),
                        Point::new(px - r, py + k),
                        Point::new(px - r, py),
                    );
                    out.curve_to(
                        Point::new(px - r, py - k),
                        Point::new(px - k, py - r),
                        Point::new(px, py - r),
                    );
                    out.curve_to(
                        Point::new(px + k, py - r),
                        Point::new(px + r, py - k),
                        Point::new(px + r, py),
                    );
                    out.close_path();
                }
                HalftoneShape::Diamond => {
                    out.move_to(Point::new(px, py - r));
                    out.line_to(Point::new(px + r, py));
                    out.line_to(Point::new(px, py + r));
                    out.line_to(Point::new(px - r, py));
                    out.close_path();
                }
                HalftoneShape::Square => {
                    out.move_to(Point::new(px - r, py - r));
                    out.line_to(Point::new(px + r, py - r));
                    out.line_to(Point::new(px + r, py + r));
                    out.line_to(Point::new(px - r, py + r));
                    out.close_path();
                }
                HalftoneShape::Line => {
                    let half_l = cell * 0.52;
                    let half_t = (weight.clamp(0.0, 1.0) * cell * 0.42).max(0.35);
                    let dx = cos_a * half_l;
                    let dy = sin_a * half_l;
                    let nx = -sin_a * half_t;
                    let ny = cos_a * half_t;
                    out.move_to(Point::new(px - dx + nx, py - dy + ny));
                    out.line_to(Point::new(px + dx + nx, py + dy + ny));
                    out.line_to(Point::new(px + dx - nx, py + dy - ny));
                    out.line_to(Point::new(px - dx - nx, py - dy - ny));
                    out.close_path();
                }
            }
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshGradientSpec {
    #[serde(default = "default_mesh_dim")]
    pub rows: usize,
    #[serde(default = "default_mesh_dim")]
    pub cols: usize,
    /// Row-major `rows * cols` hex/theme color tokens for the Coons-patch control lattice.
    pub colors: Vec<String>,
    /// Tessellation subdivisions per mesh cell (`4..=24`, default `10`).
    #[serde(default = "default_mesh_subdiv")]
    pub subdivisions: usize,
}

fn default_mesh_dim() -> usize {
    2
}
fn default_mesh_subdiv() -> usize {
    10
}

#[derive(Debug, Clone, Copy)]
pub struct MeshCellPatch {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: Rgba8,
}

/// Evaluates a smooth perceptual Oklab Coons-patch Mesh Gradient lattice across `(x, y, w, h)`
/// with zero hairline seams (0.6px micro-bleed) compatible across Raster, SVG, and Vector PDF.
pub fn tessellate_mesh_gradient(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    spec: &MeshGradientSpec,
    theme: &DocumentTheme,
) -> Vec<MeshCellPatch> {
    let rows = spec.rows.clamp(2, 6);
    let cols = spec.cols.clamp(2, 6);
    let fallback = Rgba8::from_rgb(theme.surface);
    let mut grid = Vec::with_capacity(rows * cols);
    for i in 0..(rows * cols) {
        let c = spec
            .colors
            .get(i)
            .and_then(|tok| Rgba8::resolve(tok, theme))
            .unwrap_or(fallback);
        grid.push(c);
    }

    let sub = spec.subdivisions.clamp(3, MAX_MESH_SUBDIV);
    let cell_w = w / ((cols - 1) as f32);
    let cell_h = h / ((rows - 1) as f32);
    let step_w = cell_w / (sub as f32);
    let step_h = cell_h / (sub as f32);
    let mut out = Vec::with_capacity((rows - 1) * (cols - 1) * sub * sub);

    for r in 0..(rows - 1) {
        for c in 0..(cols - 1) {
            let c00 = grid[r * cols + c];
            let c10 = grid[r * cols + c + 1];
            let c01 = grid[(r + 1) * cols + c];
            let c11 = grid[(r + 1) * cols + c + 1];

            for sy in 0..sub {
                let v = ((sy as f32) + 0.5) / (sub as f32);
                // Smooth Hermite Coons blending prevents Mach banding across patch boundaries
                let sv = v * v * (3.0 - 2.0 * v);
                for sx in 0..sub {
                    let u = ((sx as f32) + 0.5) / (sub as f32);
                    let su = u * u * (3.0 - 2.0 * u);
                    let top = interpolate_rgba_oklab(c00, c10, su);
                    let bot = interpolate_rgba_oklab(c01, c11, su);
                    let col = interpolate_rgba_oklab(top, bot, sv);
                    out.push(MeshCellPatch {
                        x: x + (c as f32) * cell_w + (sx as f32) * step_w,
                        y: y + (r as f32) * cell_h + (sy as f32) * step_h,
                        w: step_w + 0.65,
                        h: step_h + 0.65,
                        color: col,
                    });
                }
            }
        }
    }
    out
}
