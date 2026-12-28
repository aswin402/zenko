//! Pure-Rust Pro Vector Engine (Wave 2 — inspired by `storytold/vectorcraft`, zero new external crates):
//! - Planar-arrangement exact Path Booleans (`unite`, `subtract`, `intersect`, `exclude`) via
//!   exact edge-intersection subdivision, midpoint-normal winding classification & contour stitching
//! - Miter/bevel Offset Path expansion & contraction (`offset_bez_path`)
//! - Ramer-Douglas-Peucker path simplification (`simplify_bez_path`)
//! - Arc-length parameterization & tangent sampling (`PathSampler`) powering `TextOnPath`
//! - Direct Pure-Rust Vector PDF Export (`render_scene_to_pdf`) via workspace `krilla`

use crate::constants::Rgba8;
use crate::error::{ZStudioError, ZStudioResult};
use crate::layout::{DrawCmd, ResolvedScene};
use crate::scene::{ImageFit, ResolvedPaint};
use crate::svg_path::parse_svg_path_d;
use crate::text_shape::StudioFontStyle;
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{Path as KrillaPath, PathBuilder, Point as KPoint, Size, Transform};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{
    Fill, FillRule, LineCap, LineJoin, LinearGradient as KrillaLinearGrad, Paint as KrillaPaint,
    RadialGradient as KrillaRadialGrad, SpreadMethod, Stop as KrillaStop, Stroke as KrillaStroke,
    StrokeDash,
};
use krilla::surface::Surface;
use krilla::text::TextDirection;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use vello_cpu::kurbo::{BezPath, PathEl, Point};
use zenko_zcraft::fonts::{FontBundle, FontRole};
use zenko_zcraft::media::decode_krilla_image;

/// Pathfinder boolean operation on closed vector shapes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathBooleanOp {
    #[default]
    Unite,
    Subtract,
    Intersect,
    Exclude,
}

pub const PATH_BOOLEAN_OPS: &[&str] = &["unite", "subtract", "intersect", "exclude"];

/// Declarative repeater symmetry / tiling mode for `SceneNode::Repeater`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepeaterMode {
    #[default]
    Radial,
    Grid,
    MirrorX,
    MirrorY,
    MirrorXy,
}

#[derive(Debug, Clone, Copy)]
pub struct PathSample {
    pub x: f32,
    pub y: f32,
    pub angle_deg: f32,
    pub nx: f32,
    pub ny: f32,
}

/// Cumulative arc-length sampler along a `BezPath` (supports curved/circular `TextOnPath`).
#[derive(Debug, Clone)]
pub struct PathSampler {
    pts: Vec<[f64; 2]>,
    cum_len: Vec<f64>,
    pub total_length: f64,
}

impl PathSampler {
    pub fn from_bez_path(path: &BezPath, tolerance: f64) -> Self {
        let polys = flatten_bez_path_subpaths(path, tolerance.max(0.15));
        let pts = polys
            .into_iter()
            .max_by(|a, b| polyline_len(a).total_cmp(&polyline_len(b)))
            .unwrap_or_default();
        let mut cum_len = Vec::with_capacity(pts.len());
        let mut acc = 0.0_f64;
        for (i, p) in pts.iter().enumerate() {
            if i > 0 {
                let prev = pts[i - 1];
                acc += (p[0] - prev[0]).hypot(p[1] - prev[1]);
            }
            cum_len.push(acc);
        }
        Self {
            pts,
            cum_len,
            total_length: acc,
        }
    }

    pub fn sample_at(&self, dist: f64) -> Option<PathSample> {
        if self.pts.len() < 2 || self.total_length <= 1e-6 {
            return None;
        }
        let d = dist.clamp(0.0, self.total_length);
        let idx = match self
            .cum_len
            .binary_search_by(|v| v.total_cmp(&d))
        {
            Ok(i) => i.min(self.pts.len() - 2),
            Err(i) => i.saturating_sub(1).min(self.pts.len() - 2),
        };
        let p0 = self.pts[idx];
        let p1 = self.pts[idx + 1];
        let s0 = self.cum_len[idx];
        let seg_len = (self.cum_len[idx + 1] - s0).max(1e-9);
        let t = ((d - s0) / seg_len).clamp(0.0, 1.0);
        let x = p0[0] + (p1[0] - p0[0]) * t;
        let y = p0[1] + (p1[1] - p0[1]) * t;
        let dx = p1[0] - p0[0];
        let dy = p1[1] - p0[1];
        let len = dx.hypot(dy).max(1e-9);
        let tx = dx / len;
        let ty = dy / len;
        let angle_deg = dy.atan2(dx).to_degrees() as f32;
        Some(PathSample {
            x: x as f32,
            y: y as f32,
            angle_deg,
            nx: (-ty) as f32,
            ny: tx as f32,
        })
    }
}

fn polyline_len(pts: &[[f64; 2]]) -> f64 {
    let mut s = 0.0;
    for w in pts.windows(2) {
        s += (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]);
    }
    s
}

// ── BezPath Adaptive Flattening (de Casteljau) ───────────────────────────────

fn flatten_bez_path_subpaths(path: &BezPath, tol: f64) -> Vec<Vec<[f64; 2]>> {
    let mut subpaths: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut cur: Vec<[f64; 2]> = Vec::new();
    let mut start = [0.0_f64; 2];
    let mut last = [0.0_f64; 2];

    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                if cur.len() >= 2 {
                    subpaths.push(std::mem::take(&mut cur));
                } else {
                    cur.clear();
                }
                start = [p.x, p.y];
                last = start;
                cur.push(start);
            }
            PathEl::LineTo(p) => {
                let pt = [p.x, p.y];
                if (pt[0] - last[0]).hypot(pt[1] - last[1]) > 1e-6 {
                    cur.push(pt);
                    last = pt;
                }
            }
            PathEl::QuadTo(p1, p2) => {
                flatten_quad(last, [p1.x, p1.y], [p2.x, p2.y], tol, 0, &mut cur);
                last = [p2.x, p2.y];
            }
            PathEl::CurveTo(p1, p2, p3) => {
                flatten_cubic(
                    last,
                    [p1.x, p1.y],
                    [p2.x, p2.y],
                    [p3.x, p3.y],
                    tol,
                    0,
                    &mut cur,
                );
                last = [p3.x, p3.y];
            }
            PathEl::ClosePath => {
                if (start[0] - last[0]).hypot(start[1] - last[1]) > 1e-6 && !cur.is_empty() {
                    cur.push(start);
                }
                if cur.len() >= 2 {
                    subpaths.push(std::mem::take(&mut cur));
                } else {
                    cur.clear();
                }
                last = start;
            }
        }
    }
    if cur.len() >= 2 {
        subpaths.push(cur);
    }
    subpaths
}

fn flatten_quad(
    p0: [f64; 2],
    p1: [f64; 2],
    p2: [f64; 2],
    tol: f64,
    depth: u8,
    out: &mut Vec<[f64; 2]>,
) {
    let mx = 0.5 * (p0[0] + p2[0]);
    let my = 0.5 * (p0[1] + p2[1]);
    let err = (p1[0] - mx).hypot(p1[1] - my) * 0.5;
    if err <= tol || depth >= 10 {
        out.push(p2);
        return;
    }
    let q0 = mid(p0, p1);
    let q1 = mid(p1, p2);
    let r = mid(q0, q1);
    flatten_quad(p0, q0, r, tol, depth + 1, out);
    flatten_quad(r, q1, p2, tol, depth + 1, out);
}

fn flatten_cubic(
    p0: [f64; 2],
    p1: [f64; 2],
    p2: [f64; 2],
    p3: [f64; 2],
    tol: f64,
    depth: u8,
    out: &mut Vec<[f64; 2]>,
) {
    let d1 = point_seg_dist(p1, p0, p3);
    let d2 = point_seg_dist(p2, p0, p3);
    if d1.max(d2) <= tol || depth >= 10 {
        out.push(p3);
        return;
    }
    let a = mid(p0, p1);
    let b = mid(p1, p2);
    let c = mid(p2, p3);
    let d = mid(a, b);
    let e = mid(b, c);
    let f = mid(d, e);
    flatten_cubic(p0, a, d, f, tol, depth + 1, out);
    flatten_cubic(f, e, c, p3, tol, depth + 1, out);
}

#[inline]
fn mid(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [0.5 * (a[0] + b[0]), 0.5 * (a[1] + b[1])]
}

fn point_seg_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let vx = b[0] - a[0];
    let vy = b[1] - a[1];
    let len2 = vx * vx + vy * vy;
    if len2 <= 1e-12 {
        return (p[0] - a[0]).hypot(p[1] - a[1]);
    }
    let t = (((p[0] - a[0]) * vx + (p[1] - a[1]) * vy) / len2).clamp(0.0, 1.0);
    let proj = [a[0] + t * vx, a[1] + t * vy];
    (p[0] - proj[0]).hypot(p[1] - proj[1])
}

fn close_ring_vertices(mut ring: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    if ring.len() >= 2
        && let (Some(&first), Some(&last)) = (ring.first(), ring.last())
        && (first[0] - last[0]).hypot(first[1] - last[1]) < 1e-5
    {
        ring.pop();
    }
    let mut clean: Vec<[f64; 2]> = Vec::with_capacity(ring.len());
    for pt in ring {
        if let Some(&prev) = clean.last()
            && (pt[0] - prev[0]).hypot(pt[1] - prev[1]) < 1e-5
        {
            continue;
        }
        clean.push(pt);
    }
    clean
}

fn signed_area(ring: &[[f64; 2]]) -> f64 {
    if ring.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    let n = ring.len();
    for i in 0..n {
        let a = ring[i];
        let b = ring[(i + 1) % n];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    sum * 0.5
}

// ── Exact Planar-Arrangement Path Boolean Engine ─────────────────────────────

/// Computes an exact boolean operation (`unite`, `subtract`, `intersect`, `exclude`) across two
/// `BezPath` shapes, returning a clean closed `BezPath`.
pub fn boolean_bez_paths(a: &BezPath, b: &BezPath, op: PathBooleanOp) -> BezPath {
    let polys_a: Vec<Vec<[f64; 2]>> = flatten_bez_path_subpaths(a, 0.45)
        .into_iter()
        .map(close_ring_vertices)
        .filter(|r| r.len() >= 3 && signed_area(r).abs() > 1e-4)
        .collect();
    let polys_b: Vec<Vec<[f64; 2]>> = flatten_bez_path_subpaths(b, 0.45)
        .into_iter()
        .map(close_ring_vertices)
        .filter(|r| r.len() >= 3 && signed_area(r).abs() > 1e-4)
        .collect();

    let contours = boolean_polygons(&polys_a, &polys_b, op);
    contours_to_bez_path(&contours)
}

/// Sequentially reduces an ordered list of SVG `d` strings with `op` (e.g. `A - B - C` or `A ∪ B ∪ C`).
pub fn boolean_svg_d_list(
    paths_d: &[String],
    op: PathBooleanOp,
    offset_px: Option<f32>,
    simplify_px: Option<f32>,
) -> ZStudioResult<BezPath> {
    if paths_d.is_empty() {
        return Err(ZStudioError::invalid_arg(
            "`path_boolean` requires at least 1 SVG path in `paths`",
            "Provide `paths: [\"M...Z\", \"M...Z\"]`.",
        ));
    }
    let mut acc = parse_svg_path_d(&paths_d[0]);
    for raw_d in &paths_d[1..] {
        let next = parse_svg_path_d(raw_d);
        acc = boolean_bez_paths(&acc, &next, op);
    }
    if let Some(delta) = offset_px
        && delta.abs() > 1e-3
    {
        acc = offset_bez_path(&acc, f64::from(delta), 4.0);
    }
    if let Some(eps) = simplify_px
        && eps > 1e-3
    {
        acc = simplify_bez_path(&acc, f64::from(eps));
    }
    Ok(acc)
}

#[derive(Clone, Copy)]
struct Seg2 {
    a: [f64; 2],
    b: [f64; 2],
}

fn collect_edges(polys: &[Vec<[f64; 2]>]) -> Vec<Seg2> {
    let mut edges = Vec::new();
    for ring in polys {
        let n = ring.len();
        for i in 0..n {
            let a = ring[i];
            let b = ring[(i + 1) % n];
            if (b[0] - a[0]).hypot(b[1] - a[1]) > 1e-6 {
                edges.push(Seg2 { a, b });
            }
        }
    }
    edges
}

fn boolean_polygons(
    polys_a: &[Vec<[f64; 2]>],
    polys_b: &[Vec<[f64; 2]>],
    op: PathBooleanOp,
) -> Vec<Vec<[f64; 2]>> {
    if polys_a.is_empty() {
        return match op {
            PathBooleanOp::Unite | PathBooleanOp::Exclude => polys_b.to_vec(),
            PathBooleanOp::Subtract | PathBooleanOp::Intersect => Vec::new(),
        };
    }
    if polys_b.is_empty() {
        return match op {
            PathBooleanOp::Unite | PathBooleanOp::Subtract | PathBooleanOp::Exclude => {
                polys_a.to_vec()
            }
            PathBooleanOp::Intersect => Vec::new(),
        };
    }

    let mut all_edges = collect_edges(polys_a);
    all_edges.extend(collect_edges(polys_b));

    // 1. Exact pairwise edge subdivision at every intersection & collinear overlap endpoint
    let n = all_edges.len();
    let mut splits: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; n];

    for i in 0..n {
        let e1 = all_edges[i];
        let (x1_min, x1_max) = (e1.a[0].min(e1.b[0]) - 1e-6, e1.a[0].max(e1.b[0]) + 1e-6);
        let (y1_min, y1_max) = (e1.a[1].min(e1.b[1]) - 1e-6, e1.a[1].max(e1.b[1]) + 1e-6);
        for j in (i + 1)..n {
            let e2 = all_edges[j];
            if e2.a[0].max(e2.b[0]) < x1_min
                || e2.a[0].min(e2.b[0]) > x1_max
                || e2.a[1].max(e2.b[1]) < y1_min
                || e2.a[1].min(e2.b[1]) > y1_max
            {
                continue;
            }
            let dx1 = e1.b[0] - e1.a[0];
            let dy1 = e1.b[1] - e1.a[1];
            let dx2 = e2.b[0] - e2.a[0];
            let dy2 = e2.b[1] - e2.a[1];
            let denom = dx1 * dy2 - dy1 * dx2;
            if denom.abs() > 1e-10 {
                let rx = e2.a[0] - e1.a[0];
                let ry = e2.a[1] - e1.a[1];
                let t = (rx * dy2 - ry * dx2) / denom;
                let u = (rx * dy1 - ry * dx1) / denom;
                if (-1e-7..=1.0 + 1e-7).contains(&t) && (-1e-7..=1.0 + 1e-7).contains(&u) {
                    splits[i].push(t.clamp(0.0, 1.0));
                    splits[j].push(u.clamp(0.0, 1.0));
                }
            } else {
                // Collinear overlap check: project endpoints onto opposite segment
                if point_seg_dist(e2.a, e1.a, e1.b) < 1e-5 {
                    splits[i].push(project_t(e2.a, e1.a, e1.b));
                }
                if point_seg_dist(e2.b, e1.a, e1.b) < 1e-5 {
                    splits[i].push(project_t(e2.b, e1.a, e1.b));
                }
                if point_seg_dist(e1.a, e2.a, e2.b) < 1e-5 {
                    splits[j].push(project_t(e1.a, e2.a, e2.b));
                }
                if point_seg_dist(e1.b, e2.a, e2.b) < 1e-5 {
                    splits[j].push(project_t(e1.b, e2.a, e2.b));
                }
            }
        }
    }

    // 2. Classify each atomic sub-segment by probing exact winding numbers on both sides of midpoint
    let mut kept_oriented: Vec<([f64; 2], [f64; 2])> = Vec::new();
    let mut seen_undirected: HashMap<((i64, i64), (i64, i64)), bool> = HashMap::new();

    for (edge, ts) in all_edges.iter().zip(splits.iter_mut()) {
        ts.sort_by(|a, b| a.total_cmp(b));
        ts.dedup_by(|a, b| (*a - *b).abs() < 1e-6);

        for win in ts.windows(2) {
            let p0 = lerp_pt(edge.a, edge.b, win[0]);
            let p1 = lerp_pt(edge.a, edge.b, win[1]);
            let len = (p1[0] - p0[0]).hypot(p1[1] - p0[1]);
            if len < 1e-4 {
                continue;
            }
            let k0 = quant_key(p0);
            let k1 = quant_key(p1);
            if k0 == k1 {
                continue;
            }
            let undir = if k0 < k1 { (k0, k1) } else { (k1, k0) };
            if seen_undirected.contains_key(&undir) {
                continue;
            }

            let m = mid(p0, p1);
            let nx = -(p1[1] - p0[1]) / len;
            let ny = (p1[0] - p0[0]) / len;
            let eps = (len * 0.01).clamp(1e-4, 0.02);
            let left_pt = [m[0] + nx * eps, m[1] + ny * eps];
            let right_pt = [m[0] - nx * eps, m[1] - ny * eps];

            let in_left = eval_bool_membership(
                point_in_polys_nonzero(left_pt, polys_a),
                point_in_polys_nonzero(left_pt, polys_b),
                op,
            );
            let in_right = eval_bool_membership(
                point_in_polys_nonzero(right_pt, polys_a),
                point_in_polys_nonzero(right_pt, polys_b),
                op,
            );

            if in_left != in_right {
                seen_undirected.insert(undir, true);
                // Orient so interior is consistently on the left of directed edge (p0 -> p1)
                if in_left {
                    kept_oriented.push((p0, p1));
                } else {
                    kept_oriented.push((p1, p0));
                }
            }
        }
    }

    stitch_oriented_contours(&kept_oriented)
}

#[inline]
fn eval_bool_membership(in_a: bool, in_b: bool, op: PathBooleanOp) -> bool {
    match op {
        PathBooleanOp::Unite => in_a || in_b,
        PathBooleanOp::Subtract => in_a && !in_b,
        PathBooleanOp::Intersect => in_a && in_b,
        PathBooleanOp::Exclude => in_a ^ in_b,
    }
}

#[inline]
fn project_t(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let vx = b[0] - a[0];
    let vy = b[1] - a[1];
    let len2 = (vx * vx + vy * vy).max(1e-12);
    (((p[0] - a[0]) * vx + (p[1] - a[1]) * vy) / len2).clamp(0.0, 1.0)
}

#[inline]
fn lerp_pt(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

#[inline]
fn quant_key(p: [f64; 2]) -> (i64, i64) {
    ((p[0] * 1000.0).round() as i64, (p[1] * 1000.0).round() as i64)
}

fn point_in_polys_nonzero(pt: [f64; 2], polys: &[Vec<[f64; 2]>]) -> bool {
    let mut wn = 0i32;
    for ring in polys {
        let n = ring.len();
        for i in 0..n {
            let a = ring[i];
            let b = ring[(i + 1) % n];
            if a[1] <= pt[1] {
                if b[1] > pt[1] && is_left(a, b, pt) > 0.0 {
                    wn += 1;
                }
            } else if b[1] <= pt[1] && is_left(a, b, pt) < 0.0 {
                wn -= 1;
            }
        }
    }
    wn != 0
}

#[inline]
fn is_left(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (p[1] - a[1]) - (p[0] - a[0]) * (b[1] - a[1])
}

fn stitch_oriented_contours(edges: &[([f64; 2], [f64; 2])]) -> Vec<Vec<[f64; 2]>> {
    if edges.is_empty() {
        return Vec::new();
    }
    let mut adj: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (idx, &(a, _)) in edges.iter().enumerate() {
        adj.entry(quant_key(a)).or_default().push(idx);
    }

    let mut used = vec![false; edges.len()];
    let mut contours: Vec<Vec<[f64; 2]>> = Vec::new();

    for start_idx in 0..edges.len() {
        if used[start_idx] {
            continue;
        }
        let mut ring: Vec<[f64; 2]> = Vec::new();
        let mut cur_idx = start_idx;
        let start_key = quant_key(edges[start_idx].0);

        for _ in 0..=edges.len() {
            if used[cur_idx] {
                break;
            }
            used[cur_idx] = true;
            let (a, b) = edges[cur_idx];
            ring.push(a);
            let b_key = quant_key(b);
            if b_key == start_key {
                break;
            }

            // Pick next unused outgoing edge from `b_key` (preferring sharpest right turn for clean loops)
            let incoming_angle = (b[1] - a[1]).atan2(b[0] - a[0]);
            let next_opt = adj.get(&b_key).and_then(|cands| {
                cands
                    .iter()
                    .copied()
                    .filter(|&c| !used[c])
                    .min_by(|&i1, &i2| {
                        let ang1 = turn_angle(incoming_angle, edges[i1]);
                        let ang2 = turn_angle(incoming_angle, edges[i2]);
                        ang1.total_cmp(&ang2)
                    })
            });

            match next_opt {
                Some(nxt) => cur_idx = nxt,
                None => {
                    ring.push(b);
                    break;
                }
            }
        }
        if ring.len() >= 3 && signed_area(&ring).abs() > 1e-3 {
            contours.push(ring);
        }
    }
    contours
}

fn turn_angle(prev_angle: f64, edge: ([f64; 2], [f64; 2])) -> f64 {
    let next_angle = (edge.1[1] - edge.0[1]).atan2(edge.1[0] - edge.0[0]);
    let mut diff = next_angle - prev_angle;
    while diff <= -std::f64::consts::PI {
        diff += std::f64::consts::TAU;
    }
    while diff > std::f64::consts::PI {
        diff -= std::f64::consts::TAU;
    }
    diff
}

fn contours_to_bez_path(contours: &[Vec<[f64; 2]>]) -> BezPath {
    let mut bp = BezPath::new();
    for ring in contours {
        if ring.len() < 3 {
            continue;
        }
        bp.move_to(Point::new(ring[0][0], ring[0][1]));
        for p in &ring[1..] {
            bp.line_to(Point::new(p[0], p[1]));
        }
        bp.close_path();
    }
    bp
}

// ── Miter/Bevel Offset Path & RDP Simplification ─────────────────────────────

/// Expands (`delta_px > 0`) or contracts (`delta_px < 0`) closed subpaths with miter-limited bevel joins.
pub fn offset_bez_path(path: &BezPath, delta_px: f64, miter_limit: f64) -> BezPath {
    if delta_px.abs() < 1e-4 {
        return path.clone();
    }
    let limit = miter_limit.clamp(1.0, 10.0);
    let subpaths = flatten_bez_path_subpaths(path, 0.45);
    let mut out_rings: Vec<Vec<[f64; 2]>> = Vec::new();

    for raw_ring in subpaths {
        let mut ring = close_ring_vertices(raw_ring);
        if ring.len() < 3 {
            continue;
        }
        // Normalize winding to CCW (positive area in Y-down screen coordinates -> outward normal is (dy, -dx))
        let area = signed_area(&ring);
        let was_neg = area < 0.0;
        if was_neg {
            ring.reverse();
        }
        let n = ring.len();
        let mut offset_ring: Vec<[f64; 2]> = Vec::with_capacity(n * 2);

        for i in 0..n {
            let p_prev = ring[(i + n - 1) % n];
            let p_cur = ring[i];
            let p_next = ring[(i + 1) % n];

            let (n1x, n1y) = outward_normal_ccw(p_prev, p_cur);
            let (n2x, n2y) = outward_normal_ccw(p_cur, p_next);

            let a1 = [p_cur[0] + n1x * delta_px, p_cur[1] + n1y * delta_px];
            let a2 = [p_cur[0] + n2x * delta_px, p_cur[1] + n2y * delta_px];

            let bx = n1x + n2x;
            let by = n1y + n2y;
            let b_len = bx.hypot(by);
            if b_len < 1e-6 {
                offset_ring.push(a1);
                offset_ring.push(a2);
                continue;
            }
            let ux = bx / b_len;
            let uy = by / b_len;
            let cos_half = (ux * n1x + uy * n1y).max(1e-4);
            let miter_len = delta_px / cos_half;

            if miter_len.abs() <= delta_px.abs() * limit {
                offset_ring.push([p_cur[0] + ux * miter_len, p_cur[1] + uy * miter_len]);
            } else {
                offset_ring.push(a1);
                offset_ring.push(a2);
            }
        }
        if was_neg {
            offset_ring.reverse();
        }
        if offset_ring.len() >= 3 && signed_area(&offset_ring).abs() > 1e-3 {
            out_rings.push(offset_ring);
        }
    }

    contours_to_bez_path(&out_rings)
}

#[inline]
fn outward_normal_ccw(a: [f64; 2], b: [f64; 2]) -> (f64, f64) {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len = dx.hypot(dy).max(1e-9);
    // In screen Y-down coordinates, positive signed area runs clockwise visually,
    // so outward normal points along (dy, -dx).
    (dy / len, -dx / len)
}

/// Ramer-Douglas-Peucker simplification removing redundant collinear vertices.
pub fn simplify_bez_path(path: &BezPath, epsilon_px: f64) -> BezPath {
    if epsilon_px <= 1e-4 {
        return path.clone();
    }
    let subpaths = flatten_bez_path_subpaths(path, 0.35);
    let mut out = BezPath::new();
    for sp in subpaths {
        let closed = sp.len() >= 3
            && (sp[0][0] - sp[sp.len() - 1][0]).hypot(sp[0][1] - sp[sp.len() - 1][1]) < 1e-4;
        let simplified = rdp_simplify(&sp, epsilon_px);
        if simplified.len() < 2 {
            continue;
        }
        out.move_to(Point::new(simplified[0][0], simplified[0][1]));
        for p in &simplified[1..] {
            out.line_to(Point::new(p[0], p[1]));
        }
        if closed {
            out.close_path();
        }
    }
    out
}

fn rdp_simplify(pts: &[[f64; 2]], eps: f64) -> Vec<[f64; 2]> {
    if pts.len() <= 2 {
        return pts.to_vec();
    }
    let first = pts[0];
    let last = pts[pts.len() - 1];
    let mut max_dist = -1.0_f64;
    let mut split_idx = 0usize;
    for (i, &p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
        let d = point_seg_dist(p, first, last);
        if d > max_dist {
            max_dist = d;
            split_idx = i;
        }
    }
    if max_dist > eps {
        let mut left = rdp_simplify(&pts[..=split_idx], eps);
        let right = rdp_simplify(&pts[split_idx..], eps);
        left.pop();
        left.extend(right);
        left
    } else {
        vec![first, last]
    }
}

// ── Direct Pure-Rust Vector PDF Exporter (`krilla`) ──────────────────────────

/// Renders a `ResolvedScene` directly to a crisp standalone Vector PDF document (`krilla`),
/// preserving TrueType fonts, cubic Bezier vector paths, gradients, opacity, and rotations.
pub fn render_scene_to_pdf(scene: &ResolvedScene) -> ZStudioResult<Vec<u8>> {
    let w = (scene.width as f32).max(1.0);
    let h = (scene.height as f32).max(1.0);
    let settings = PageSettings::from_wh(w, h).ok_or_else(|| ZStudioError::DimensionLimit {
        message: format!("invalid PDF page dimensions {}x{}", scene.width, scene.height),
    })?;

    let fonts = FontBundle::load_system()
        .map_err(|e| ZStudioError::render(format!("PDF font discovery failed: {e}")))?;

    let mut doc = Document::new();
    {
        let mut page = doc.start_page_with(settings);
        let mut surface = page.surface();
        let mut clip_stack: Vec<bool> = Vec::new();
        for cmd in &scene.commands {
            draw_cmd_to_pdf_surface(&mut surface, &fonts, cmd, &mut clip_stack);
        }
        while let Some(pushed) = clip_stack.pop() {
            if pushed {
                surface.pop();
            }
        }
    }

    doc.finish()
        .map_err(|e| ZStudioError::encode(format!("Vector PDF finish failed: {e:?}")))
}

fn draw_cmd_to_pdf_surface(
    surface: &mut Surface<'_>,
    fonts: &FontBundle,
    cmd: &DrawCmd,
    clip_stack: &mut Vec<bool>,
) {
    match cmd {
        DrawCmd::BlurredShadow {
            x,
            y,
            w,
            h,
            radius,
            color,
            ..
        } => {
            if let Some(p) = krilla_rounded_rect(*x, *y, *w, *h, *radius) {
                surface.set_stroke(None);
                surface.set_fill(Some(krilla_solid_fill(
                    *color,
                    (f32::from(color.a) / 255.0) * 0.45,
                )));
                surface.draw_path(&p);
            }
        }
        DrawCmd::FillRect {
            x,
            y,
            w,
            h,
            radius,
            paint,
            opacity,
            rotation_deg,
        } => {
            if *opacity <= 0.001 {
                return;
            }
            if let Some(p) = krilla_rounded_rect(*x, *y, *w, *h, *radius) {
                let rotated = push_rotation_pdf(surface, *x + *w * 0.5, *y + *h * 0.5, *rotation_deg);
                surface.set_stroke(None);
                surface.set_fill(Some(krilla_fill_from_paint(paint, *opacity)));
                surface.draw_path(&p);
                if rotated {
                    surface.pop();
                }
            }
        }
        DrawCmd::StrokeRect {
            x,
            y,
            w,
            h,
            radius,
            color,
            width,
            dash,
            opacity,
            rotation_deg,
        } => {
            if *opacity <= 0.001 {
                return;
            }
            if let Some(p) = krilla_rounded_rect(*x, *y, *w, *h, *radius) {
                let rotated = push_rotation_pdf(surface, *x + *w * 0.5, *y + *h * 0.5, *rotation_deg);
                surface.set_fill(None);
                surface.set_stroke(Some(krilla_stroke(*color, *width, dash, *opacity)));
                surface.draw_path(&p);
                if rotated {
                    surface.pop();
                }
            }
        }
        DrawCmd::Circle {
            cx,
            cy,
            r,
            fill,
            stroke,
            opacity,
        } => {
            if *opacity <= 0.001 {
                return;
            }
            if let Some(p) = krilla_ellipse(*cx, *cy, *r, *r) {
                if let Some(fp) = fill {
                    surface.set_stroke(None);
                    surface.set_fill(Some(krilla_fill_from_paint(fp, *opacity)));
                    surface.draw_path(&p);
                }
                if let Some((c, sw)) = stroke {
                    surface.set_fill(None);
                    surface.set_stroke(Some(krilla_stroke(*c, *sw, &[], *opacity)));
                    surface.draw_path(&p);
                }
            }
        }
        DrawCmd::Ellipse {
            cx,
            cy,
            rx,
            ry,
            fill,
            stroke,
            opacity,
        } => {
            if *opacity <= 0.001 {
                return;
            }
            if let Some(p) = krilla_ellipse(*cx, *cy, *rx, *ry) {
                if let Some(fp) = fill {
                    surface.set_stroke(None);
                    surface.set_fill(Some(krilla_fill_from_paint(fp, *opacity)));
                    surface.draw_path(&p);
                }
                if let Some((c, sw)) = stroke {
                    surface.set_fill(None);
                    surface.set_stroke(Some(krilla_stroke(*c, *sw, &[], *opacity)));
                    surface.draw_path(&p);
                }
            }
        }
        DrawCmd::Line {
            x1,
            y1,
            x2,
            y2,
            color,
            width,
            dashed,
            opacity,
        } => {
            if *opacity <= 0.001 {
                return;
            }
            let mut pb = PathBuilder::new();
            pb.move_to(*x1, *y1);
            pb.line_to(*x2, *y2);
            if let Some(p) = pb.finish() {
                let dash_arr: &[f32] = if *dashed { &[6.0, 5.0] } else { &[] };
                surface.set_fill(None);
                surface.set_stroke(Some(krilla_stroke(*color, *width, dash_arr, *opacity)));
                surface.draw_path(&p);
            }
        }
        DrawCmd::Path {
            path,
            fill,
            stroke,
            opacity,
        } => {
            if *opacity <= 0.001 {
                return;
            }
            if let Some(kp) = bez_path_to_krilla(path) {
                if let Some(fp) = fill {
                    surface.set_stroke(None);
                    surface.set_fill(Some(krilla_fill_from_paint(fp, *opacity)));
                    surface.draw_path(&kp);
                }
                if let Some((c, sw, dashed)) = stroke {
                    let dash_arr: &[f32] = if *dashed { &[6.0, 5.0] } else { &[] };
                    surface.set_fill(None);
                    surface.set_stroke(Some(krilla_stroke(*c, *sw, dash_arr, *opacity)));
                    surface.draw_path(&kp);
                }
            }
        }
        DrawCmd::TextLine {
            text,
            x,
            baseline_y,
            size_px,
            style,
            color,
            opacity,
            ..
        } => {
            if *opacity <= 0.001 || text.is_empty() {
                return;
            }
            let role = studio_style_to_font_role(*style);
            surface.set_stroke(None);
            surface.set_fill(Some(krilla_solid_fill(*color, *opacity)));
            surface.draw_text(
                KPoint::from_xy(*x, *baseline_y),
                fonts.face(role).krilla.clone(),
                *size_px,
                text,
                false,
                TextDirection::Auto,
            );
        }
        DrawCmd::RotatedText {
            text,
            x,
            baseline_y,
            size_px,
            style,
            color,
            rotation_deg,
            opacity,
        } => {
            if *opacity <= 0.001 || text.is_empty() {
                return;
            }
            let role = studio_style_to_font_role(*style);
            let rotated = push_rotation_pdf(surface, *x, *baseline_y, *rotation_deg);
            surface.set_stroke(None);
            surface.set_fill(Some(krilla_solid_fill(*color, *opacity)));
            surface.draw_text(
                KPoint::from_xy(*x, *baseline_y),
                fonts.face(role).krilla.clone(),
                *size_px,
                text,
                false,
                TextDirection::Auto,
            );
            if rotated {
                surface.pop();
            }
        }
        DrawCmd::RasterImage {
            x,
            y,
            w,
            h,
            png_bytes,
            fit,
            opacity,
            ..
        } => {
            if *opacity <= 0.001 {
                return;
            }
            if let Some(k_img) = decode_krilla_image((**png_bytes).clone()) {
                let (iw, ih) = k_img.size();
                let iw_f = (iw as f32).max(1.0);
                let ih_f = (ih as f32).max(1.0);
                let scale = match fit {
                    ImageFit::Contain => (*w / iw_f).min(*h / ih_f),
                    ImageFit::Cover => (*w / iw_f).max(*h / ih_f),
                };
                let draw_w = (iw_f * scale).max(1.0);
                let draw_h = (ih_f * scale).max(1.0);
                let dx = *x + (*w - draw_w) * 0.5;
                let dy = *y + (*h - draw_h) * 0.5;
                if let Some(sz) = Size::from_wh(draw_w, draw_h) {
                    surface.push_transform(&Transform::from_translate(dx, dy));
                    surface.draw_image(k_img, sz);
                    surface.pop();
                }
            }
        }
        DrawCmd::PushClip { path } => {
            if let Some(kp) = bez_path_to_krilla(path) {
                surface.push_clip_path(&kp, &FillRule::NonZero);
                clip_stack.push(true);
            } else {
                clip_stack.push(false);
            }
        }
        DrawCmd::PopClip => {
            if clip_stack.pop() == Some(true) {
                surface.pop();
            }
        }
        DrawCmd::PushTransform { affine } => {
            let tf = Transform::from_row(
                affine[0] as f32,
                affine[1] as f32,
                affine[2] as f32,
                affine[3] as f32,
                affine[4] as f32,
                affine[5] as f32,
            );
            surface.push_transform(&tf);
            clip_stack.push(true);
        }
        DrawCmd::PopTransform => {
            if clip_stack.pop() == Some(true) {
                surface.pop();
            }
        }
        DrawCmd::StyledPath {
            path,
            fill,
            fill_rule,
            stroke_paint,
            stroke_width,
            stroke_cap,
            stroke_join,
            dash,
            opacity,
        } => {
            if *opacity <= 0.001 {
                return;
            }
            if let Some(kp) = bez_path_to_krilla(path) {
                if let Some(fp) = fill {
                    let mut kf = krilla_fill_from_paint(fp, *opacity);
                    kf.rule = match fill_rule {
                        crate::vector::VectorFillRule::EvenOdd => FillRule::EvenOdd,
                        crate::vector::VectorFillRule::NonZero => FillRule::NonZero,
                    };
                    surface.set_stroke(None);
                    surface.set_fill(Some(kf));
                    surface.draw_path(&kp);
                }
                if let Some(sp) = stroke_paint {
                    let stroke_col = match sp {
                        ResolvedPaint::Solid(c) => *c,
                        ResolvedPaint::LinearGradient { stops, .. }
                        | ResolvedPaint::RadialGradient { stops, .. }
                        | ResolvedPaint::ConicGradient { stops, .. } => stops
                            .first()
                            .map(|(_, c)| *c)
                            .unwrap_or(Rgba8::new(234, 88, 41, 255)),
                        ResolvedPaint::Pattern { color, .. } => *color,
                    };
                    let mut ks = krilla_stroke(stroke_col, *stroke_width, dash, *opacity);
                    ks.line_cap = match stroke_cap {
                        crate::vector::StrokeCap::Butt => LineCap::Butt,
                        crate::vector::StrokeCap::Round => LineCap::Round,
                        crate::vector::StrokeCap::Square => LineCap::Square,
                    };
                    ks.line_join = match stroke_join {
                        crate::vector::StrokeJoin::Miter => LineJoin::Miter,
                        crate::vector::StrokeJoin::Round => LineJoin::Round,
                        crate::vector::StrokeJoin::Bevel => LineJoin::Bevel,
                    };
                    surface.set_fill(None);
                    surface.set_stroke(Some(ks));
                    surface.draw_path(&kp);
                }
            }
        }
        DrawCmd::PushLayer { mask_path, .. } => {
            if let Some(mp) = mask_path
                && let Some(kp) = bez_path_to_krilla(mp)
            {
                surface.push_clip_path(&kp, &FillRule::NonZero);
                clip_stack.push(true);
            } else {
                clip_stack.push(false);
            }
        }
        DrawCmd::PopLayer => {
            if clip_stack.pop() == Some(true) {
                surface.pop();
            }
        }
        DrawCmd::AdjustmentLayer { .. }
        | DrawCmd::BeginTrackMatte { .. }
        | DrawCmd::TrackMatteContent
        | DrawCmd::EndTrackMatte
        | DrawCmd::BeginPerspective25D { .. }
        | DrawCmd::EndPerspective25D => {}
    }
}

fn studio_style_to_font_role(style: StudioFontStyle) -> FontRole {
    match style {
        StudioFontStyle::Regular => FontRole::Regular,
        StudioFontStyle::Bold => FontRole::Bold,
        StudioFontStyle::Italic => FontRole::Italic,
        StudioFontStyle::Mono => FontRole::Mono,
    }
}

fn push_rotation_pdf(surface: &mut Surface<'_>, cx: f32, cy: f32, deg: f32) -> bool {
    if deg.abs() <= 1e-4 {
        return false;
    }
    surface.push_transform(&Transform::from_rotate_at(deg, cx, cy));
    true
}

fn norm_alpha(c: Rgba8, opacity: f32) -> NormalizedF32 {
    let a = ((f32::from(c.a) / 255.0) * opacity.clamp(0.0, 1.0)).clamp(0.0, 1.0);
    NormalizedF32::new(a).unwrap_or(NormalizedF32::ONE)
}

fn krilla_solid_fill(c: Rgba8, opacity: f32) -> Fill {
    Fill {
        paint: rgb::Color::new(c.r, c.g, c.b).into(),
        opacity: norm_alpha(c, opacity),
        rule: FillRule::NonZero,
    }
}

fn krilla_fill_from_paint(paint: &ResolvedPaint, opacity: f32) -> Fill {
    match paint {
        ResolvedPaint::Solid(c) => krilla_solid_fill(*c, opacity),
        ResolvedPaint::LinearGradient {
            x0,
            y0,
            x1,
            y1,
            stops,
        } => {
            let k_stops: Vec<KrillaStop> = stops
                .iter()
                .map(|&(off, col)| KrillaStop {
                    offset: NormalizedF32::new(off.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ZERO),
                    color: rgb::Color::new(col.r, col.g, col.b).into(),
                    opacity: norm_alpha(col, opacity),
                })
                .collect();
            let grad = KrillaLinearGrad {
                x1: *x0,
                y1: *y0,
                x2: *x1,
                y2: *y1,
                transform: Transform::identity(),
                spread_method: SpreadMethod::Pad,
                stops: k_stops,
                anti_alias: true,
            };
            Fill {
                paint: KrillaPaint::from(grad),
                opacity: NormalizedF32::ONE,
                rule: FillRule::NonZero,
            }
        }
        ResolvedPaint::RadialGradient { cx, cy, r, stops } => {
            let k_stops: Vec<KrillaStop> = stops
                .iter()
                .map(|&(off, col)| KrillaStop {
                    offset: NormalizedF32::new(off.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ZERO),
                    color: rgb::Color::new(col.r, col.g, col.b).into(),
                    opacity: norm_alpha(col, opacity),
                })
                .collect();
            let grad = KrillaRadialGrad {
                fx: *cx,
                fy: *cy,
                fr: 0.0,
                cx: *cx,
                cy: *cy,
                cr: r.max(1.0),
                transform: Transform::identity(),
                spread_method: SpreadMethod::Pad,
                stops: k_stops,
                anti_alias: true,
            };
            Fill {
                paint: KrillaPaint::from(grad),
                opacity: NormalizedF32::ONE,
                rule: FillRule::NonZero,
            }
        }
        ResolvedPaint::ConicGradient {
            cx,
            cy,
            start_angle_deg,
            stops,
        } => {
            let rad = start_angle_deg.to_radians();
            let span = 180.0_f32;
            let k_stops: Vec<KrillaStop> = stops
                .iter()
                .map(|&(off, col)| KrillaStop {
                    offset: NormalizedF32::new(off.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ZERO),
                    color: rgb::Color::new(col.r, col.g, col.b).into(),
                    opacity: norm_alpha(col, opacity),
                })
                .collect();
            let grad = KrillaLinearGrad {
                x1: cx - rad.cos() * span,
                y1: cy - rad.sin() * span,
                x2: cx + rad.cos() * span,
                y2: cy + rad.sin() * span,
                transform: Transform::identity(),
                spread_method: SpreadMethod::Pad,
                stops: k_stops,
                anti_alias: true,
            };
            Fill {
                paint: KrillaPaint::from(grad),
                opacity: NormalizedF32::ONE,
                rule: FillRule::NonZero,
            }
        }
        ResolvedPaint::Pattern { color, .. } => krilla_solid_fill(*color, opacity),
    }
}

fn krilla_stroke(c: Rgba8, width: f32, dash: &[f32], opacity: f32) -> KrillaStroke {
    let stroke_dash = if dash.is_empty() {
        None
    } else {
        Some(StrokeDash {
            array: dash.to_vec(),
            offset: 0.0,
        })
    };
    KrillaStroke {
        paint: rgb::Color::new(c.r, c.g, c.b).into(),
        width: width.max(0.25),
        miter_limit: 4.0,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        opacity: norm_alpha(c, opacity),
        dash: stroke_dash,
    }
}

fn krilla_rounded_rect(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<KrillaPath> {
    let r = radius.clamp(0.0, (w * 0.5).min(h * 0.5));
    let mut pb = PathBuilder::new();
    if r <= 0.1 {
        pb.move_to(x, y);
        pb.line_to(x + w, y);
        pb.line_to(x + w, y + h);
        pb.line_to(x, y + h);
        pb.close();
        return pb.finish();
    }
    const K: f32 = 0.552_284_8;
    let kr = r * K;
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.cubic_to(x + w - r + kr, y, x + w, y + r - kr, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.cubic_to(
        x + w,
        y + h - r + kr,
        x + w - r + kr,
        y + h,
        x + w - r,
        y + h,
    );
    pb.line_to(x + r, y + h);
    pb.cubic_to(x + r - kr, y + h, x, y + h - r + kr, x, y + h - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - kr, x + r - kr, y, x + r, y);
    pb.close();
    pb.finish()
}

fn krilla_ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Option<KrillaPath> {
    const K: f32 = 0.552_284_8;
    let kx = rx * K;
    let ky = ry * K;
    let mut pb = PathBuilder::new();
    pb.move_to(cx + rx, cy);
    pb.cubic_to(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry);
    pb.cubic_to(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy);
    pb.cubic_to(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry);
    pb.cubic_to(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy);
    pb.close();
    pb.finish()
}

fn bez_path_to_krilla(bp: &BezPath) -> Option<KrillaPath> {
    let mut pb = PathBuilder::new();
    let mut has_any = false;
    for el in bp.elements() {
        has_any = true;
        match *el {
            PathEl::MoveTo(p) => pb.move_to(p.x as f32, p.y as f32),
            PathEl::LineTo(p) => pb.line_to(p.x as f32, p.y as f32),
            PathEl::QuadTo(p1, p2) => {
                pb.quad_to(p1.x as f32, p1.y as f32, p2.x as f32, p2.y as f32)
            }
            PathEl::CurveTo(p1, p2, p3) => pb.cubic_to(
                p1.x as f32,
                p1.y as f32,
                p2.x as f32,
                p2.y as f32,
                p3.x as f32,
                p3.y as f32,
            ),
            PathEl::ClosePath => pb.close(),
        }
    }
    if has_any { pb.finish() } else { None }
}
