//! Zero-regex deterministic SVG path `d` parser -> `kurbo::BezPath` plus arc-to-cubic
//! conversion and parametric Bezier path trimming (`trim_bez_path`) for draw-on animations.

use crate::constants::MAX_PATH_COMMANDS;
use std::f64::consts::{FRAC_PI_2, PI};
use vello_cpu::kurbo::{BezPath, ParamCurve, ParamCurveArclen, PathEl, PathSeg, Point};

/// Parses an SVG path `d` attribute string into a `kurbo::BezPath` with zero regexes.
/// Supports `M/m`, `L/l`, `H/h`, `V/v`, `C/c`, `S/s`, `Q/q`, `T/t`, `A/a`, and `Z/z`.
pub fn parse_svg_path_d(d: &str) -> BezPath {
    let mut path = BezPath::new();
    let mut cursor = PathCursor::new(d);
    let mut cur = Point::ZERO;
    let mut start = Point::ZERO;
    let mut last_cubic_ctrl: Option<Point> = None;
    let mut last_quad_ctrl: Option<Point> = None;
    let mut cmd: Option<u8> = None;
    let mut commands_parsed = 0usize;

    while commands_parsed < MAX_PATH_COMMANDS {
        cursor.skip_ws_and_commas();
        if cursor.is_eof() {
            break;
        }
        if let Some(ch) = cursor.peek_command() {
            cursor.bump();
            cmd = Some(ch);
        }
        let Some(active) = cmd else {
            break;
        };
        commands_parsed += 1;

        match active {
            b'M' | b'm' => {
                let Some((x, y)) = cursor.next_pair() else {
                    break;
                };
                let pt = if active == b'm' {
                    Point::new(cur.x + x, cur.y + y)
                } else {
                    Point::new(x, y)
                };
                path.move_to(pt);
                cur = pt;
                start = pt;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
                // Per SVG spec, subsequent coordinate pairs after M/m are implicit L/l.
                cmd = Some(if active == b'm' { b'l' } else { b'L' });
            }
            b'L' | b'l' => {
                let Some((x, y)) = cursor.next_pair() else {
                    break;
                };
                let pt = if active == b'l' {
                    Point::new(cur.x + x, cur.y + y)
                } else {
                    Point::new(x, y)
                };
                path.line_to(pt);
                cur = pt;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            b'H' | b'h' => {
                let Some(x) = cursor.next_number() else {
                    break;
                };
                let nx = if active == b'h' { cur.x + x } else { x };
                let pt = Point::new(nx, cur.y);
                path.line_to(pt);
                cur = pt;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            b'V' | b'v' => {
                let Some(y) = cursor.next_number() else {
                    break;
                };
                let ny = if active == b'v' { cur.y + y } else { y };
                let pt = Point::new(cur.x, ny);
                path.line_to(pt);
                cur = pt;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            b'C' | b'c' => {
                let (Some((x1, y1)), Some((x2, y2)), Some((x, y))) =
                    (cursor.next_pair(), cursor.next_pair(), cursor.next_pair())
                else {
                    break;
                };
                let rel = active == b'c';
                let c1 = to_pt(cur, x1, y1, rel);
                let c2 = to_pt(cur, x2, y2, rel);
                let end = to_pt(cur, x, y, rel);
                path.curve_to(c1, c2, end);
                last_cubic_ctrl = Some(c2);
                last_quad_ctrl = None;
                cur = end;
            }
            b'S' | b's' => {
                let (Some((x2, y2)), Some((x, y))) = (cursor.next_pair(), cursor.next_pair())
                else {
                    break;
                };
                let rel = active == b's';
                let c1 = last_cubic_ctrl.map_or(cur, |prev| reflect(prev, cur));
                let c2 = to_pt(cur, x2, y2, rel);
                let end = to_pt(cur, x, y, rel);
                path.curve_to(c1, c2, end);
                last_cubic_ctrl = Some(c2);
                last_quad_ctrl = None;
                cur = end;
            }
            b'Q' | b'q' => {
                let (Some((x1, y1)), Some((x, y))) = (cursor.next_pair(), cursor.next_pair())
                else {
                    break;
                };
                let rel = active == b'q';
                let c1 = to_pt(cur, x1, y1, rel);
                let end = to_pt(cur, x, y, rel);
                path.quad_to(c1, end);
                last_quad_ctrl = Some(c1);
                last_cubic_ctrl = None;
                cur = end;
            }
            b'T' | b't' => {
                let Some((x, y)) = cursor.next_pair() else {
                    break;
                };
                let rel = active == b't';
                let c1 = last_quad_ctrl.map_or(cur, |prev| reflect(prev, cur));
                let end = to_pt(cur, x, y, rel);
                path.quad_to(c1, end);
                last_quad_ctrl = Some(c1);
                last_cubic_ctrl = None;
                cur = end;
            }
            b'A' | b'a' => {
                let (Some(rx), Some(ry), Some(x_rot), Some(large), Some(sweep), Some((x, y))) = (
                    cursor.next_number(),
                    cursor.next_number(),
                    cursor.next_number(),
                    cursor.next_flag(),
                    cursor.next_flag(),
                    cursor.next_pair(),
                ) else {
                    break;
                };
                let end = to_pt(cur, x, y, active == b'a');
                append_svg_arc(&mut path, cur, end, rx, ry, x_rot, large, sweep);
                cur = end;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            b'Z' | b'z' => {
                path.close_path();
                cur = start;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
                cmd = None;
            }
            _ => break,
        }
    }

    path
}

/// Parametrically trims `path` to the fractional arc-length window `[start_frac, end_frac]`
/// in `[0.0, 1.0]`, powering crisp SVG stroke draw-on / reveal animations cleanly.
pub fn trim_bez_path(path: &BezPath, start_frac: f64, end_frac: f64) -> BezPath {
    let s_frac = start_frac.clamp(0.0, 1.0);
    let e_frac = end_frac.clamp(0.0, 1.0);
    if e_frac <= s_frac {
        return BezPath::new();
    }
    if s_frac <= 0.0 && e_frac >= 1.0 {
        return path.clone();
    }

    let segs: Vec<(PathSeg, f64)> = path
        .segments()
        .map(|seg| (seg, seg.arclen(0.25)))
        .collect();
    let total_len: f64 = segs.iter().map(|(_, l)| *l).sum();
    if total_len <= 1e-6 {
        return BezPath::new();
    }

    let target_start = s_frac * total_len;
    let target_end = e_frac * total_len;
    let mut out = BezPath::new();
    let mut acc = 0.0;
    let mut last_end: Option<Point> = None;

    for (seg, seg_len) in segs {
        let seg_start = acc;
        let seg_end = acc + seg_len;
        acc = seg_end;
        if seg_len <= 1e-6 || seg_end <= target_start || seg_start >= target_end {
            continue;
        }
        let t0 = ((target_start - seg_start) / seg_len).clamp(0.0, 1.0);
        let t1 = ((target_end - seg_start) / seg_len).clamp(0.0, 1.0);
        let sub = seg.subsegment(t0..t1);
        let sub_start = sub.start();
        let needs_move = last_end.is_none_or(|p| p.distance(sub_start) > 1e-3);
        if needs_move {
            out.move_to(sub_start);
        }
        match sub {
            PathSeg::Line(l) => out.line_to(l.p1),
            PathSeg::Quad(q) => out.quad_to(q.p1, q.p2),
            PathSeg::Cubic(c) => out.curve_to(c.p1, c.p2, c.p3),
        }
        last_end = Some(sub.end());
    }

    out
}

/// Formats a `kurbo::BezPath` back to compact SVG path `d` syntax.
pub fn bez_path_to_svg_d(path: &BezPath) -> String {
    let mut out = String::new();
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                push_fmt(&mut out, format_args!("M{:.2} {:.2} ", p.x, p.y));
            }
            PathEl::LineTo(p) => {
                push_fmt(&mut out, format_args!("L{:.2} {:.2} ", p.x, p.y));
            }
            PathEl::QuadTo(p1, p2) => {
                push_fmt(
                    &mut out,
                    format_args!("Q{:.2} {:.2} {:.2} {:.2} ", p1.x, p1.y, p2.x, p2.y),
                );
            }
            PathEl::CurveTo(p1, p2, p3) => {
                push_fmt(
                    &mut out,
                    format_args!(
                        "C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} ",
                        p1.x, p1.y, p2.x, p2.y, p3.x, p3.y
                    ),
                );
            }
            PathEl::ClosePath => out.push_str("Z "),
        }
    }
    out.trim_end().to_string()
}

fn push_fmt(buf: &mut String, args: std::fmt::Arguments<'_>) {
    let _ = std::fmt::Write::write_fmt(buf, args);
}

fn to_pt(cur: Point, x: f64, y: f64, rel: bool) -> Point {
    if rel {
        Point::new(cur.x + x, cur.y + y)
    } else {
        Point::new(x, y)
    }
}

fn reflect(ctrl: Point, anchor: Point) -> Point {
    Point::new(2.0 * anchor.x - ctrl.x, 2.0 * anchor.y - ctrl.y)
}

/// Converts an SVG elliptical arc (W3C SVG 1.1 F.6.5 / F.6.6) into cubic Bezier segments.
#[allow(clippy::too_many_arguments)]
fn append_svg_arc(
    path: &mut BezPath,
    p1: Point,
    p2: Point,
    mut rx: f64,
    mut ry: f64,
    x_axis_rotation_deg: f64,
    large_arc: bool,
    sweep: bool,
) {
    if (p1.x - p2.x).abs() < 1e-9 && (p1.y - p2.y).abs() < 1e-9 {
        return;
    }
    rx = rx.abs();
    ry = ry.abs();
    if rx < 1e-9 || ry < 1e-9 {
        path.line_to(p2);
        return;
    }

    let phi = x_axis_rotation_deg.to_radians();
    let cos_phi = phi.cos();
    let sin_phi = phi.sin();

    let dx2 = (p1.x - p2.x) * 0.5;
    let dy2 = (p1.y - p2.y) * 0.5;
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;

    let mut rx_sq = rx * rx;
    let mut ry_sq = ry * ry;
    let x1p_sq = x1p * x1p;
    let y1p_sq = y1p * y1p;

    let lambda = x1p_sq / rx_sq + y1p_sq / ry_sq;
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
        rx_sq = rx * rx;
        ry_sq = ry * ry;
    }

    let num = (rx_sq * ry_sq - rx_sq * y1p_sq - ry_sq * x1p_sq).max(0.0);
    let den = (rx_sq * y1p_sq + ry_sq * x1p_sq).max(1e-12);
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * -(ry * x1p / rx);

    let cx = cos_phi * cxp - sin_phi * cyp + (p1.x + p2.x) * 0.5;
    let cy = sin_phi * cxp + cos_phi * cyp + (p1.y + p2.y) * 0.5;

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = vec_angle(1.0, 0.0, ux, uy);
    let mut dtheta = vec_angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= 2.0 * PI;
    } else if sweep && dtheta < 0.0 {
        dtheta += 2.0 * PI;
    }

    let n_segs = (dtheta.abs() / FRAC_PI_2).ceil().clamp(1.0, 16.0) as usize;
    let delta = dtheta / n_segs as f64;
    let alpha = (4.0 / 3.0) * (delta * 0.25).tan();

    for i in 0..n_segs {
        let a1 = theta1 + i as f64 * delta;
        let a2 = a1 + delta;
        let (sin1, cos1) = a1.sin_cos();
        let (sin2, cos2) = a2.sin_cos();

        let q1x = cos1 - alpha * sin1;
        let q1y = sin1 + alpha * cos1;
        let q2x = cos2 + alpha * sin2;
        let q2y = sin2 - alpha * cos2;

        let map_pt = |ex: f64, ey: f64| -> Point {
            let sx = rx * ex;
            let sy = ry * ey;
            Point::new(cx + cos_phi * sx - sin_phi * sy, cy + sin_phi * sx + cos_phi * sy)
        };

        path.curve_to(map_pt(q1x, q1y), map_pt(q2x, q2y), map_pt(cos2, sin2));
    }
}

fn vec_angle(ux: f64, uy: f64, vx: f64, vy: f64) -> f64 {
    let dot = ux * vx + uy * vy;
    let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt().max(1e-12);
    let ang = (dot / len).clamp(-1.0, 1.0).acos();
    if ux * vy - uy * vx < 0.0 { -ang } else { ang }
}

struct PathCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> PathCursor<'a> {
    fn new(s: &'a str) -> Self {
        Self {
            bytes: s.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn bump(&mut self) {
        if self.pos < self.bytes.len() {
            self.pos += 1;
        }
    }

    fn skip_ws_and_commas(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\n' | b'\r' | b',' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek_command(&self) -> Option<u8> {
        let &b = self.bytes.get(self.pos)?;
        match b {
            b'M' | b'm' | b'L' | b'l' | b'H' | b'h' | b'V' | b'v' | b'C' | b'c' | b'S' | b's'
            | b'Q' | b'q' | b'T' | b't' | b'A' | b'a' | b'Z' | b'z' => Some(b),
            _ => None,
        }
    }

    fn next_flag(&mut self) -> Option<bool> {
        self.skip_ws_and_commas();
        match self.bytes.get(self.pos).copied()? {
            b'0' => {
                self.pos += 1;
                Some(false)
            }
            b'1' => {
                self.pos += 1;
                Some(true)
            }
            _ => None,
        }
    }

    fn next_number(&mut self) -> Option<f64> {
        self.skip_ws_and_commas();
        let start = self.pos;
        if self.pos < self.bytes.len()
            && matches!(self.bytes[self.pos], b'+' | b'-')
        {
            self.pos += 1;
        }
        let mut saw_digit = false;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            saw_digit = true;
            self.pos += 1;
        }
        if self.pos < self.bytes.len() && self.bytes[self.pos] == b'.' {
            self.pos += 1;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                saw_digit = true;
                self.pos += 1;
            }
        }
        if !saw_digit {
            self.pos = start;
            return None;
        }
        if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'e' | b'E') {
            let exp_pos = self.pos;
            self.pos += 1;
            if self.pos < self.bytes.len() && matches!(self.bytes[self.pos], b'+' | b'-') {
                self.pos += 1;
            }
            let mut saw_exp = false;
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                saw_exp = true;
                self.pos += 1;
            }
            if !saw_exp {
                self.pos = exp_pos;
            }
        }
        std::str::from_utf8(&self.bytes[start..self.pos])
            .ok()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|v| v.is_finite())
    }

    fn next_pair(&mut self) -> Option<(f64, f64)> {
        let x = self.next_number()?;
        let y = self.next_number()?;
        Some((x, y))
    }
}
