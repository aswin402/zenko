//! Pure-Rust Lottie / Bodymovin v5.9.6 JSON Exporter for ZStudio Motion Timelines
//! (inspired by EffectCraft `crates/lottie`, zero external crates).
//!
//! Converts any `CompiledMotionTimeline` into a compact, web/mobile-ready Lottie `.json`
//! encoding vector shapes (`FillRect`, `Circle`, `Ellipse`, `Line`, `Path`, `StyledPath` with
//! true cubic Bézier `v`/`i`/`o`/`c` vertices), solid fills, strokes, dashes, and text layers
//! with per-scene `ip`/`op` framing and sampled transform/opacity keyframes.

use crate::constants::Rgba8;
use crate::error::{ZStudioError, ZStudioResult};
use crate::layout::DrawCmd;
use crate::scene::ResolvedPaint;
use crate::timeline::CompiledMotionTimeline;
use crate::vector::{StrokeCap, StrokeJoin};
use serde_json::{Value, json};
use vello_cpu::kurbo::{BezPath, PathEl, Point};

/// Exports a `CompiledMotionTimeline` to a standards-compliant Bodymovin / Lottie v5.9.6 JSON string.
pub fn encode_timeline_to_lottie_json(timeline: &CompiledMotionTimeline) -> ZStudioResult<String> {
    let fps = u32::from(timeline.clock.fps.max(1));
    let total_frames = timeline.clock.total_frames.max(1);
    let name = timeline
        .title
        .clone()
        .unwrap_or_else(|| "zenko_zstudio_motion".to_string());

    let mut layers: Vec<Value> = Vec::new();
    let mut layer_ind = 1u32;

    // Emit scenes in reverse z-order (Lottie index 0 is top-most layer)
    for (scene_idx, sc) in timeline.scenes.iter().enumerate() {
        let ip = sc.start_frame;
        let op = sc.end_frame.max(ip + 1);
        let mid_frame = ip + (op - ip) / 2;
        let resolved_start = timeline.evaluate_frame(ip)?;
        let resolved_mid = timeline.evaluate_frame(mid_frame)?;

        // Sample start & mid opacity transitions for smooth scene fade-in
        let fade_frames = sc.transition_frames.clamp(0, (op - ip) / 2);

        for (cmd_idx, cmd) in resolved_mid.commands.iter().enumerate() {
            let start_op = resolved_start
                .commands
                .get(cmd_idx)
                .map_or(1.0_f32, draw_cmd_opacity);
            let mid_op = draw_cmd_opacity(cmd);
            if let Some(layer) = compile_draw_cmd_to_lottie_layer(
                cmd,
                layer_ind,
                format!("s{scene_idx}_l{cmd_idx}"),
                ip,
                op,
                fade_frames,
                start_op,
                mid_op,
            ) {
                layers.push(layer);
                layer_ind += 1;
            }
        }
    }

    // Lottie composites layer[0] on top, so reverse painter's order
    layers.reverse();

    let doc = json!({
        "v": "5.9.6",
        "fr": fps,
        "ip": 0,
        "op": total_frames,
        "w": timeline.width,
        "h": timeline.height,
        "nm": name,
        "ddd": 0,
        "assets": [],
        "layers": layers
    });

    serde_json::to_string_pretty(&doc)
        .map_err(|e| ZStudioError::encode(format!("Lottie JSON serialization failed: {e}")))
}

#[allow(clippy::too_many_arguments)]
fn compile_draw_cmd_to_lottie_layer(
    cmd: &DrawCmd,
    ind: u32,
    nm: String,
    ip: u32,
    op: u32,
    fade_frames: u32,
    start_opacity: f32,
    mid_opacity: f32,
) -> Option<Value> {
    let ks_opacity = build_opacity_prop(ip, fade_frames, start_opacity, mid_opacity);
    match cmd {
        DrawCmd::FillRect {
            x,
            y,
            w,
            h,
            radius,
            paint,
            rotation_deg,
            ..
        } => {
            let col = primary_paint_rgba(paint);
            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            Some(shape_layer(
                ind,
                nm,
                ip,
                op,
                cx,
                cy,
                *rotation_deg,
                ks_opacity,
                vec![
                    json!({
                        "ty": "rc",
                        "nm": "Rect",
                        "d": 1,
                        "s": { "a": 0, "k": [round2(*w), round2(*h)] },
                        "p": { "a": 0, "k": [0, 0] },
                        "r": { "a": 0, "k": round2(*radius) }
                    }),
                    lottie_fill(col),
                ],
            ))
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
            rotation_deg,
            ..
        } => {
            let cx = x + w * 0.5;
            let cy = y + h * 0.5;
            Some(shape_layer(
                ind,
                nm,
                ip,
                op,
                cx,
                cy,
                *rotation_deg,
                ks_opacity,
                vec![
                    json!({
                        "ty": "rc",
                        "nm": "StrokeRect",
                        "d": 1,
                        "s": { "a": 0, "k": [round2(*w), round2(*h)] },
                        "p": { "a": 0, "k": [0, 0] },
                        "r": { "a": 0, "k": round2(*radius) }
                    }),
                    lottie_stroke(*color, *width, StrokeCap::Round, StrokeJoin::Round, dash),
                ],
            ))
        }
        DrawCmd::Circle {
            cx,
            cy,
            r,
            fill,
            stroke,
            ..
        } => {
            let mut items = vec![json!({
                "ty": "el",
                "nm": "Circle",
                "d": 1,
                "s": { "a": 0, "k": [round2(r * 2.0), round2(r * 2.0)] },
                "p": { "a": 0, "k": [0, 0] }
            })];
            if let Some(p) = fill {
                items.push(lottie_fill(primary_paint_rgba(p)));
            }
            if let Some((sc, sw)) = stroke {
                items.push(lottie_stroke(*sc, *sw, StrokeCap::Round, StrokeJoin::Round, &[]));
            }
            Some(shape_layer(ind, nm, ip, op, *cx, *cy, 0.0, ks_opacity, items))
        }
        DrawCmd::Ellipse {
            cx,
            cy,
            rx,
            ry,
            fill,
            stroke,
            ..
        } => {
            let mut items = vec![json!({
                "ty": "el",
                "nm": "Ellipse",
                "d": 1,
                "s": { "a": 0, "k": [round2(rx * 2.0), round2(ry * 2.0)] },
                "p": { "a": 0, "k": [0, 0] }
            })];
            if let Some(p) = fill {
                items.push(lottie_fill(primary_paint_rgba(p)));
            }
            if let Some((sc, sw)) = stroke {
                items.push(lottie_stroke(*sc, *sw, StrokeCap::Round, StrokeJoin::Round, &[]));
            }
            Some(shape_layer(ind, nm, ip, op, *cx, *cy, 0.0, ks_opacity, items))
        }
        DrawCmd::Line {
            x1,
            y1,
            x2,
            y2,
            color,
            width,
            dashed,
            ..
        } => {
            let mut bp = BezPath::new();
            bp.move_to(Point::new(f64::from(*x1), f64::from(*y1)));
            bp.line_to(Point::new(f64::from(*x2), f64::from(*y2)));
            let mut items = bez_path_to_lottie_shapes(&bp);
            let dash_vec = if *dashed { vec![6.0, 5.0] } else { Vec::new() };
            items.push(lottie_stroke(
                *color,
                *width,
                StrokeCap::Round,
                StrokeJoin::Round,
                &dash_vec,
            ));
            Some(shape_layer(ind, nm, ip, op, 0.0, 0.0, 0.0, ks_opacity, items))
        }
        DrawCmd::Path {
            path,
            fill,
            stroke,
            ..
        } => {
            let mut items = bez_path_to_lottie_shapes(path);
            if items.is_empty() {
                return None;
            }
            if let Some(p) = fill {
                items.push(lottie_fill(primary_paint_rgba(p)));
            }
            if let Some((sc, sw, dashed)) = stroke {
                let dash_vec = if *dashed { vec![6.0, 5.0] } else { Vec::new() };
                items.push(lottie_stroke(
                    *sc,
                    *sw,
                    StrokeCap::Round,
                    StrokeJoin::Round,
                    &dash_vec,
                ));
            }
            Some(shape_layer(ind, nm, ip, op, 0.0, 0.0, 0.0, ks_opacity, items))
        }
        DrawCmd::StyledPath {
            path,
            fill,
            stroke_paint,
            stroke_width,
            stroke_cap,
            stroke_join,
            dash,
            ..
        } => {
            let mut items = bez_path_to_lottie_shapes(path);
            if items.is_empty() {
                return None;
            }
            if let Some(p) = fill {
                items.push(lottie_fill(primary_paint_rgba(p)));
            }
            if let Some(sp) = stroke_paint {
                items.push(lottie_stroke(
                    primary_paint_rgba(sp),
                    *stroke_width,
                    *stroke_cap,
                    *stroke_join,
                    dash,
                ));
            }
            Some(shape_layer(ind, nm, ip, op, 0.0, 0.0, 0.0, ks_opacity, items))
        }
        DrawCmd::TextLine {
            text,
            x,
            baseline_y,
            size_px,
            color,
            ..
        } => Some(text_layer(ind, nm, ip, op, text, *x, *baseline_y, *size_px, *color, 0.0, ks_opacity)),
        DrawCmd::RotatedText {
            text,
            x,
            baseline_y,
            size_px,
            color,
            rotation_deg,
            ..
        } => Some(text_layer(
            ind,
            nm,
            ip,
            op,
            text,
            *x,
            *baseline_y,
            *size_px,
            *color,
            *rotation_deg,
            ks_opacity,
        )),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn shape_layer(
    ind: u32,
    nm: String,
    ip: u32,
    op: u32,
    px: f32,
    py: f32,
    rot_deg: f32,
    ks_opacity: Value,
    mut items: Vec<Value>,
) -> Value {
    items.push(json!({
        "ty": "tr",
        "p": { "a": 0, "k": [0, 0] },
        "a": { "a": 0, "k": [0, 0] },
        "s": { "a": 0, "k": [100, 100] },
        "r": { "a": 0, "k": 0 },
        "o": { "a": 0, "k": 100 }
    }));
    json!({
        "ddd": 0,
        "ind": ind,
        "ty": 4,
        "nm": nm,
        "sr": 1,
        "ks": {
            "o": ks_opacity,
            "r": { "a": 0, "k": round2(rot_deg) },
            "p": { "a": 0, "k": [round2(px), round2(py), 0] },
            "a": { "a": 0, "k": [0, 0, 0] },
            "s": { "a": 0, "k": [100, 100, 100] }
        },
        "ao": 0,
        "shapes": [{
            "ty": "gr",
            "nm": "Group",
            "it": items
        }],
        "ip": ip,
        "op": op,
        "st": 0,
        "bm": 0
    })
}

#[allow(clippy::too_many_arguments)]
fn text_layer(
    ind: u32,
    nm: String,
    ip: u32,
    op: u32,
    text: &str,
    x: f32,
    baseline_y: f32,
    size_px: f32,
    color: Rgba8,
    rot_deg: f32,
    ks_opacity: Value,
) -> Value {
    let rgb = rgba_to_lottie_rgb(color);
    json!({
        "ddd": 0,
        "ind": ind,
        "ty": 5,
        "nm": nm,
        "sr": 1,
        "ks": {
            "o": ks_opacity,
            "r": { "a": 0, "k": round2(rot_deg) },
            "p": { "a": 0, "k": [round2(x), round2(baseline_y), 0] },
            "a": { "a": 0, "k": [0, 0, 0] },
            "s": { "a": 0, "k": [100, 100, 100] }
        },
        "t": {
            "d": {
                "k": [{
                    "s": {
                        "s": round2(size_px),
                        "f": "sans-serif",
                        "t": text,
                        "j": 0,
                        "tr": 0,
                        "lh": round2(size_px * 1.25),
                        "fc": rgb
                    },
                    "t": ip
                }]
            }
        },
        "ip": ip,
        "op": op,
        "st": 0,
        "bm": 0
    })
}

fn build_opacity_prop(ip: u32, fade_frames: u32, start_op: f32, mid_op: f32) -> Value {
    let o0 = (start_op.clamp(0.0, 1.0) * 100.0).round();
    let o1 = (mid_op.clamp(0.0, 1.0) * 100.0).round();
    if fade_frames >= 2 && (o1 - o0).abs() > 1.0 {
        json!({
            "a": 1,
            "k": [
                {
                    "t": ip,
                    "s": [o0],
                    "i": { "x": [0.42], "y": [1.0] },
                    "o": { "x": [0.33], "y": [0.0] }
                },
                {
                    "t": ip + fade_frames,
                    "s": [o1]
                }
            ]
        })
    } else {
        json!({ "a": 0, "k": o1 })
    }
}

fn lottie_fill(color: Rgba8) -> Value {
    json!({
        "ty": "fl",
        "nm": "Fill",
        "c": { "a": 0, "k": rgba_to_lottie_rgba(color) },
        "o": { "a": 0, "k": round2(f32::from(color.a) / 255.0 * 100.0) },
        "r": 1
    })
}

fn lottie_stroke(
    color: Rgba8,
    width: f32,
    cap: StrokeCap,
    join: StrokeJoin,
    dash: &[f32],
) -> Value {
    let lc = match cap {
        StrokeCap::Butt => 1,
        StrokeCap::Round => 2,
        StrokeCap::Square => 3,
    };
    let lj = match join {
        StrokeJoin::Miter => 1,
        StrokeJoin::Round => 2,
        StrokeJoin::Bevel => 3,
    };
    let mut obj = json!({
        "ty": "st",
        "nm": "Stroke",
        "c": { "a": 0, "k": rgba_to_lottie_rgba(color) },
        "o": { "a": 0, "k": round2(f32::from(color.a) / 255.0 * 100.0) },
        "w": { "a": 0, "k": round2(width) },
        "lc": lc,
        "lj": lj
    });
    if !dash.is_empty()
        && let Some(map) = obj.as_object_mut()
    {
        let mut d_arr = Vec::new();
        for (i, &val) in dash.iter().enumerate() {
            d_arr.push(json!({
                "n": if i % 2 == 0 { "d" } else { "g" },
                "v": { "a": 0, "k": round2(val) }
            }));
        }
        map.insert("d".to_string(), Value::Array(d_arr));
    }
    obj
}

fn bez_path_to_lottie_shapes(path: &BezPath) -> Vec<Value> {
    let mut out = Vec::new();
    let mut verts: Vec<[f64; 2]> = Vec::new();
    let mut in_t: Vec<[f64; 2]> = Vec::new();
    let mut out_t: Vec<[f64; 2]> = Vec::new();
    let mut closed = false;

    let flush = |out: &mut Vec<Value>,
                 verts: &mut Vec<[f64; 2]>,
                 in_t: &mut Vec<[f64; 2]>,
                 out_t: &mut Vec<[f64; 2]>,
                 closed: &mut bool| {
        if verts.len() >= 2 {
            out.push(json!({
                "ty": "sh",
                "nm": "Path",
                "d": 1,
                "ks": {
                    "a": 0,
                    "k": {
                        "c": *closed,
                        "v": *verts,
                        "i": *in_t,
                        "o": *out_t
                    }
                }
            }));
        }
        verts.clear();
        in_t.clear();
        out_t.clear();
        *closed = false;
    };

    let mut cur = Point::ZERO;
    for el in path.elements() {
        match *el {
            PathEl::MoveTo(p) => {
                flush(&mut out, &mut verts, &mut in_t, &mut out_t, &mut closed);
                verts.push([round2_f64(p.x), round2_f64(p.y)]);
                in_t.push([0.0, 0.0]);
                out_t.push([0.0, 0.0]);
                cur = p;
            }
            PathEl::LineTo(p) => {
                verts.push([round2_f64(p.x), round2_f64(p.y)]);
                in_t.push([0.0, 0.0]);
                out_t.push([0.0, 0.0]);
                cur = p;
            }
            PathEl::QuadTo(q1, p2) => {
                let c1 = Point::new(cur.x + (q1.x - cur.x) * (2.0 / 3.0), cur.y + (q1.y - cur.y) * (2.0 / 3.0));
                let c2 = Point::new(p2.x + (q1.x - p2.x) * (2.0 / 3.0), p2.y + (q1.y - p2.y) * (2.0 / 3.0));
                if let Some(prev_out) = out_t.last_mut() {
                    *prev_out = [round2_f64(c1.x - cur.x), round2_f64(c1.y - cur.y)];
                }
                verts.push([round2_f64(p2.x), round2_f64(p2.y)]);
                in_t.push([round2_f64(c2.x - p2.x), round2_f64(c2.y - p2.y)]);
                out_t.push([0.0, 0.0]);
                cur = p2;
            }
            PathEl::CurveTo(c1, c2, p3) => {
                if let Some(prev_out) = out_t.last_mut() {
                    *prev_out = [round2_f64(c1.x - cur.x), round2_f64(c1.y - cur.y)];
                }
                verts.push([round2_f64(p3.x), round2_f64(p3.y)]);
                in_t.push([round2_f64(c2.x - p3.x), round2_f64(c2.y - p3.y)]);
                out_t.push([0.0, 0.0]);
                cur = p3;
            }
            PathEl::ClosePath => {
                closed = true;
            }
        }
    }
    flush(&mut out, &mut verts, &mut in_t, &mut out_t, &mut closed);
    out
}

fn draw_cmd_opacity(cmd: &DrawCmd) -> f32 {
    match cmd {
        DrawCmd::FillRect { opacity, .. }
        | DrawCmd::StrokeRect { opacity, .. }
        | DrawCmd::Circle { opacity, .. }
        | DrawCmd::Ellipse { opacity, .. }
        | DrawCmd::Line { opacity, .. }
        | DrawCmd::Path { opacity, .. }
        | DrawCmd::StyledPath { opacity, .. }
        | DrawCmd::TextLine { opacity, .. }
        | DrawCmd::RotatedText { opacity, .. }
        | DrawCmd::RasterImage { opacity, .. }
        | DrawCmd::PushLayer { opacity, .. }
        | DrawCmd::AdjustmentLayer { opacity, .. } => *opacity,
        _ => 1.0,
    }
}

fn primary_paint_rgba(paint: &ResolvedPaint) -> Rgba8 {
    match paint {
        ResolvedPaint::Solid(c) => *c,
        ResolvedPaint::LinearGradient { stops, .. }
        | ResolvedPaint::RadialGradient { stops, .. }
        | ResolvedPaint::ConicGradient { stops, .. } => stops
            .first()
            .map_or(Rgba8::new(234, 88, 41, 255), |(_, c)| *c),
        ResolvedPaint::Pattern { color, .. } => *color,
    }
}

fn rgba_to_lottie_rgb(c: Rgba8) -> [f64; 3] {
    [
        round3(f64::from(c.r) / 255.0),
        round3(f64::from(c.g) / 255.0),
        round3(f64::from(c.b) / 255.0),
    ]
}

fn rgba_to_lottie_rgba(c: Rgba8) -> [f64; 4] {
    [
        round3(f64::from(c.r) / 255.0),
        round3(f64::from(c.g) / 255.0),
        round3(f64::from(c.b) / 255.0),
        round3(f64::from(c.a) / 255.0),
    ]
}

#[inline]
fn round2(v: f32) -> f64 {
    (f64::from(v) * 100.0).round() / 100.0
}

#[inline]
fn round2_f64(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[inline]
fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}
