//! Deterministic standalone SVG 1.1/2.0 serializer directly from ZStudio `ResolvedScene`.
//! Zero regex, strict XML escaping, gradients, blur filters, crisp paths & typography.

use crate::constants::Rgba8;
use crate::layout::{DrawCmd, ResolvedScene};
use crate::photo_ops::BlendMode;
use crate::scene::ResolvedPaint;
use crate::svg_path::bez_path_to_svg_d;
use crate::vector::{VectorFillRule, VectorFilterSpec, VectorPatternKind};
use std::fmt::Write as _;
use zenko_zcraft::escape_xml;

/// Serializes `ResolvedScene` into a clean, self-contained UTF-8 SVG document.
pub fn render_scene_to_svg(scene: &ResolvedScene) -> String {
    let mut defs = String::new();
    let mut body = String::with_capacity(scene.commands.len() * 96);
    let mut def_counter = 0usize;
    let mut clip_stack: Vec<bool> = Vec::new();

    for cmd in &scene.commands {
        match cmd {
            DrawCmd::BlurredShadow {
                x,
                y,
                w,
                h,
                radius,
                blur,
                color,
            } => {
                def_counter += 1;
                let fid = format!("zs-blur-{def_counter}");
                let std_dev = (*blur * 0.5).max(1.0);
                let _ = write!(
                    defs,
                    r#"<filter id="{fid}" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="{std_dev:.2}"/></filter>"#
                );
                let (hex, op) = color.to_svg_fill_and_opacity();
                let op_attr = op
                    .map(|o| format!(r#" fill-opacity="{o}""#))
                    .unwrap_or_default();
                let _ = writeln!(
                    body,
                    r#"  <rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" rx="{radius:.2}" fill="{hex}"{op_attr} filter="url(#{fid})"/>"#
                );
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
                    continue;
                }
                let (fill_attr, fill_op) =
                    encode_paint_svg(paint, *opacity, &mut defs, &mut def_counter);
                let tf = svg_rotate_attr(*x + *w * 0.5, *y + *h * 0.5, *rotation_deg);
                let _ = writeln!(
                    body,
                    r#"  <rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" rx="{radius:.2}" fill="{fill_attr}"{fill_op}{tf}/>"#
                );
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
                    continue;
                }
                let (hex, op) = apply_opacity(*color, *opacity).to_svg_fill_and_opacity();
                let op_attr = op
                    .map(|o| format!(r#" stroke-opacity="{o}""#))
                    .unwrap_or_default();
                let dash_attr = if dash.is_empty() {
                    String::new()
                } else {
                    let list: Vec<String> = dash.iter().map(|v| format!("{v:.1}")).collect();
                    format!(r#" stroke-dasharray="{}""#, list.join(" "))
                };
                let tf = svg_rotate_attr(*x + *w * 0.5, *y + *h * 0.5, *rotation_deg);
                let _ = writeln!(
                    body,
                    r#"  <rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" rx="{radius:.2}" fill="none" stroke="{hex}" stroke-width="{width:.2}"{op_attr}{dash_attr}{tf}/>"#
                );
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
                    continue;
                }
                let (fill_attr, fill_op) = match fill {
                    Some(p) => encode_paint_svg(p, *opacity, &mut defs, &mut def_counter),
                    None => ("none".to_string(), String::new()),
                };
                let stroke_attr = encode_stroke_svg(*stroke, false, *opacity);
                let _ = writeln!(
                    body,
                    r#"  <circle cx="{cx:.2}" cy="{cy:.2}" r="{r:.2}" fill="{fill_attr}"{fill_op}{stroke_attr}/>"#
                );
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
                    continue;
                }
                let (fill_attr, fill_op) = match fill {
                    Some(p) => encode_paint_svg(p, *opacity, &mut defs, &mut def_counter),
                    None => ("none".to_string(), String::new()),
                };
                let stroke_attr = encode_stroke_svg(*stroke, false, *opacity);
                let _ = writeln!(
                    body,
                    r#"  <ellipse cx="{cx:.2}" cy="{cy:.2}" rx="{rx:.2}" ry="{ry:.2}" fill="{fill_attr}"{fill_op}{stroke_attr}/>"#
                );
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
                    continue;
                }
                let stroke_attr = encode_stroke_svg(Some((*color, *width)), *dashed, *opacity);
                let _ = writeln!(
                    body,
                    r#"  <line x1="{x1:.2}" y1="{y1:.2}" x2="{x2:.2}" y2="{y2:.2}"{stroke_attr}/>"#
                );
            }
            DrawCmd::Path {
                path,
                fill,
                stroke,
                opacity,
            } => {
                if *opacity <= 0.001 {
                    continue;
                }
                let d = bez_path_to_svg_d(path);
                if d.is_empty() {
                    continue;
                }
                let (fill_attr, fill_op) = match fill {
                    Some(p) => encode_paint_svg(p, *opacity, &mut defs, &mut def_counter),
                    None => ("none".to_string(), String::new()),
                };
                let stroke_attr = match *stroke {
                    Some((c, sw, dashed)) => encode_stroke_svg(Some((c, sw)), dashed, *opacity),
                    None => String::new(),
                };
                let _ = writeln!(
                    body,
                    r#"  <path d="{d}" fill="{fill_attr}"{fill_op}{stroke_attr}/>"#
                );
            }
            DrawCmd::TextLine {
                text,
                x,
                baseline_y,
                size_px,
                style,
                color,
                letter_spacing,
                opacity,
            } => {
                if *opacity <= 0.001 || text.is_empty() {
                    continue;
                }
                let (hex, op) = apply_opacity(*color, *opacity).to_svg_fill_and_opacity();
                let op_attr = op
                    .map(|o| format!(r#" fill-opacity="{o}""#))
                    .unwrap_or_default();
                let ls_attr = if letter_spacing.abs() > 0.01 {
                    format!(r#" letter-spacing="{letter_spacing:.2}""#)
                } else {
                    String::new()
                };
                let _ = writeln!(
                    body,
                    r#"  <text x="{x:.2}" y="{baseline_y:.2}" font-family="{}" font-size="{size_px:.2}" font-weight="{}" font-style="{}" fill="{hex}"{op_attr}{ls_attr} xml:space="preserve">{}</text>"#,
                    escape_xml(style.svg_family()),
                    style.svg_weight(),
                    style.svg_style(),
                    escape_xml(text),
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
                    continue;
                }
                let (hex, op) = apply_opacity(*color, *opacity).to_svg_fill_and_opacity();
                let op_attr = op
                    .map(|o| format!(r#" fill-opacity="{o}""#))
                    .unwrap_or_default();
                let tf = svg_rotate_attr(*x, *baseline_y, *rotation_deg);
                let _ = writeln!(
                    body,
                    r#"  <text x="{x:.2}" y="{baseline_y:.2}" font-family="{}" font-size="{size_px:.2}" font-weight="{}" font-style="{}" fill="{hex}"{op_attr}{tf} xml:space="preserve">{}</text>"#,
                    escape_xml(style.svg_family()),
                    style.svg_weight(),
                    style.svg_style(),
                    escape_xml(text),
                );
            }
            DrawCmd::RasterImage {
                x,
                y,
                w,
                h,
                radius,
                png_bytes,
                opacity,
                ..
            } => {
                if *opacity <= 0.001 {
                    continue;
                }
                let b64 = encode_base64(png_bytes);
                let mime = if png_bytes.starts_with(b"RIFF") {
                    "image/webp"
                } else {
                    "image/png"
                };
                let clip_attr = if *radius > 0.5 {
                    def_counter += 1;
                    let cid = format!("zs-clip-{def_counter}");
                    let _ = write!(
                        defs,
                        r#"<clipPath id="{cid}"><rect x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" rx="{radius:.2}"/></clipPath>"#
                    );
                    format!(r#" clip-path="url(#{cid})""#)
                } else {
                    String::new()
                };
                let op_attr = if *opacity < 0.999 {
                    format!(r#" opacity="{opacity:.3}""#)
                } else {
                    String::new()
                };
                let _ = writeln!(
                    body,
                    r#"  <image x="{x:.2}" y="{y:.2}" width="{w:.2}" height="{h:.2}" href="data:{mime};base64,{b64}" preserveAspectRatio="xMidYMid meet"{clip_attr}{op_attr}/>"#
                );
            }
            DrawCmd::PushClip { path } => {
                let d = bez_path_to_svg_d(path);
                if !d.is_empty() {
                    def_counter += 1;
                    let cid = format!("zs-mask-{def_counter}");
                    let _ = write!(defs, r#"<clipPath id="{cid}"><path d="{d}"/></clipPath>"#);
                    let _ = writeln!(body, r#"  <g clip-path="url(#{cid})">"#);
                    clip_stack.push(true);
                } else {
                    clip_stack.push(false);
                }
            }
            DrawCmd::PopClip => {
                if clip_stack.pop() == Some(true) {
                    body.push_str("  </g>\n");
                }
            }
            DrawCmd::PushTransform { affine } => {
                let _ = writeln!(
                    body,
                    r#"  <g transform="matrix({:.5} {:.5} {:.5} {:.5} {:.2} {:.2})">"#,
                    affine[0], affine[1], affine[2], affine[3], affine[4], affine[5]
                );
                clip_stack.push(true);
            }
            DrawCmd::PopTransform => {
                if clip_stack.pop() == Some(true) {
                    body.push_str("  </g>\n");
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
                    continue;
                }
                let d = bez_path_to_svg_d(path);
                if d.is_empty() {
                    continue;
                }
                let (fill_attr, fill_op) = match fill {
                    Some(p) => encode_paint_svg(p, *opacity, &mut defs, &mut def_counter),
                    None => ("none".to_string(), String::new()),
                };
                let rule_attr = match fill_rule {
                    VectorFillRule::EvenOdd => r#" fill-rule="evenodd""#,
                    VectorFillRule::NonZero => "",
                };
                let stroke_attr = if let Some(sp) = stroke_paint {
                    let (s_val, s_op) = encode_paint_svg(sp, *opacity, &mut defs, &mut def_counter);
                    let s_op_fixed = s_op.replace("fill-opacity", "stroke-opacity");
                    let dash_attr = if dash.is_empty() {
                        String::new()
                    } else {
                        let list: Vec<String> = dash.iter().map(|v| format!("{v:.1}")).collect();
                        format!(r#" stroke-dasharray="{}""#, list.join(" "))
                    };
                    format!(
                        r#" stroke="{s_val}" stroke-width="{stroke_width:.2}" stroke-linecap="{}" stroke-linejoin="{}"{s_op_fixed}{dash_attr}"#,
                        stroke_cap.as_svg_str(),
                        stroke_join.as_svg_str()
                    )
                } else {
                    String::new()
                };
                let _ = writeln!(
                    body,
                    r#"  <path d="{d}" fill="{fill_attr}"{fill_op}{rule_attr}{stroke_attr}/>"#
                );
            }
            DrawCmd::PushLayer {
                blend_mode,
                opacity,
                filter,
                mask_path,
                mask_luminance,
            } => {
                let mut attrs = String::new();
                if *blend_mode != BlendMode::Normal {
                    let _ = write!(
                        attrs,
                        r#" style="mix-blend-mode:{}""#,
                        svg_blend_mode_css(*blend_mode)
                    );
                }
                if *opacity < 0.999 {
                    let _ = write!(attrs, r#" opacity="{opacity:.3}""#);
                }
                if let Some(fspec) = filter {
                    def_counter += 1;
                    let fid = format!("zs-flt-{def_counter}");
                    match fspec {
                        VectorFilterSpec::GaussianBlur { std_dev } => {
                            let _ = write!(
                                defs,
                                r#"<filter id="{fid}" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="{std_dev:.2}"/></filter>"#
                            );
                        }
                        VectorFilterSpec::DropShadow {
                            dx,
                            dy,
                            std_dev,
                            color,
                        } => {
                            let theme = zenko_zcraft::constants::resolve_theme(None);
                            let c = Rgba8::resolve(color, theme).unwrap_or(Rgba8::new(0, 0, 0, 140));
                            let (hex, op) = c.to_svg_fill_and_opacity();
                            let op_str = op.unwrap_or_else(|| "1".into());
                            let _ = write!(
                                defs,
                                r#"<filter id="{fid}" x="-30%" y="-30%" width="160%" height="160%"><feDropShadow dx="{dx:.2}" dy="{dy:.2}" stdDeviation="{std_dev:.2}" flood-color="{hex}" flood-opacity="{op_str}"/></filter>"#
                            );
                        }
                        VectorFilterSpec::Offset { dx, dy } => {
                            let _ = write!(
                                defs,
                                r#"<filter id="{fid}"><feOffset dx="{dx:.2}" dy="{dy:.2}"/></filter>"#
                            );
                        }
                    }
                    let _ = write!(attrs, r#" filter="url(#{fid})""#);
                }
                if let Some(mp) = mask_path {
                    let md = bez_path_to_svg_d(mp);
                    if !md.is_empty() {
                        def_counter += 1;
                        let mid = format!("zs-msk-{def_counter}");
                        let mtype = if *mask_luminance { "luminance" } else { "alpha" };
                        let _ = write!(
                            defs,
                            r##"<mask id="{mid}" mask-type="{mtype}"><path d="{md}" fill="#ffffff"/></mask>"##
                        );
                        let _ = write!(attrs, r#" mask="url(#{mid})""#);
                    }
                }
                let _ = writeln!(body, "  <g{attrs}>");
                clip_stack.push(true);
            }
            DrawCmd::PopLayer => {
                if clip_stack.pop() == Some(true) {
                    body.push_str("  </g>\n");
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
    while let Some(pushed) = clip_stack.pop() {
        if pushed {
            body.push_str("  </g>\n");
        }
    }

    let mut out = String::with_capacity(defs.len() + body.len() + 256);
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="{}" viewBox="0 0 {} {}">"#,
        scene.width, scene.height, scene.width, scene.height
    );
    if let Some(title) = &scene.title {
        let _ = writeln!(out, "  <title>{}</title>", escape_xml(title));
    }
    if !defs.is_empty() {
        let _ = writeln!(out, "  <defs>{defs}</defs>");
    }
    out.push_str(&body);
    out.push_str("</svg>\n");
    out
}

fn apply_opacity(c: Rgba8, opacity: f32) -> Rgba8 {
    let a = ((f32::from(c.a) * opacity.clamp(0.0, 1.0)).round()).clamp(0.0, 255.0) as u8;
    c.with_alpha(a)
}

fn encode_paint_svg(
    paint: &ResolvedPaint,
    opacity: f32,
    defs: &mut String,
    counter: &mut usize,
) -> (String, String) {
    match paint {
        ResolvedPaint::Solid(c) => {
            let (hex, op) = apply_opacity(*c, opacity).to_svg_fill_and_opacity();
            let op_attr = op
                .map(|o| format!(r#" fill-opacity="{o}""#))
                .unwrap_or_default();
            (hex, op_attr)
        }
        ResolvedPaint::LinearGradient {
            x0,
            y0,
            x1,
            y1,
            stops,
        } => {
            *counter += 1;
            let id = format!("zs-lg-{counter}");
            let _ = write!(
                defs,
                r#"<linearGradient id="{id}" gradientUnits="userSpaceOnUse" x1="{x0:.2}" y1="{y0:.2}" x2="{x1:.2}" y2="{y1:.2}">"#
            );
            for &(off, col) in stops {
                let (hex, op) = apply_opacity(col, opacity).to_svg_fill_and_opacity();
                let op_attr = op
                    .map(|o| format!(r#" stop-opacity="{o}""#))
                    .unwrap_or_default();
                let _ = write!(
                    defs,
                    r#"<stop offset="{:.1}%" stop-color="{hex}"{op_attr}/>"#,
                    off * 100.0
                );
            }
            defs.push_str("</linearGradient>");
            (format!("url(#{id})"), String::new())
        }
        ResolvedPaint::RadialGradient { cx, cy, r, stops } => {
            *counter += 1;
            let id = format!("zs-rg-{counter}");
            let _ = write!(
                defs,
                r#"<radialGradient id="{id}" gradientUnits="userSpaceOnUse" cx="{cx:.2}" cy="{cy:.2}" r="{r:.2}">"#
            );
            for &(off, col) in stops {
                let (hex, op) = apply_opacity(col, opacity).to_svg_fill_and_opacity();
                let op_attr = op
                    .map(|o| format!(r#" stop-opacity="{o}""#))
                    .unwrap_or_default();
                let _ = write!(
                    defs,
                    r#"<stop offset="{:.1}%" stop-color="{hex}"{op_attr}/>"#,
                    off * 100.0
                );
            }
            defs.push_str("</radialGradient>");
            (format!("url(#{id})"), String::new())
        }
        ResolvedPaint::ConicGradient {
            cx,
            cy,
            start_angle_deg,
            stops,
        } => {
            // SVG 1.1/2.0 lacks native `<conicGradient>`, so emit an aligned smooth linearGradient fallback in `<defs>`
            *counter += 1;
            let id = format!("zs-cg-{counter}");
            let rad = start_angle_deg.to_radians();
            let span = 180.0_f32;
            let x1 = cx - rad.cos() * span;
            let y1 = cy - rad.sin() * span;
            let x2 = cx + rad.cos() * span;
            let y2 = cy + rad.sin() * span;
            let _ = write!(
                defs,
                r#"<linearGradient id="{id}" gradientUnits="userSpaceOnUse" x1="{x1:.2}" y1="{y1:.2}" x2="{x2:.2}" y2="{y2:.2}">"#
            );
            for &(off, col) in stops {
                let (hex, op) = apply_opacity(col, opacity).to_svg_fill_and_opacity();
                let op_attr = op
                    .map(|o| format!(r#" stop-opacity="{o}""#))
                    .unwrap_or_default();
                let _ = write!(
                    defs,
                    r#"<stop offset="{:.1}%" stop-color="{hex}"{op_attr}/>"#,
                    off * 100.0
                );
            }
            defs.push_str("</linearGradient>");
            (format!("url(#{id})"), String::new())
        }
        ResolvedPaint::Pattern {
            kind,
            color,
            background,
            spacing,
            stroke_width,
            angle_deg,
        } => {
            *counter += 1;
            let id = format!("zs-pat-{counter}");
            let s = spacing.clamp(4.0, 128.0);
            let h = s * 0.5;
            let (fg_hex, fg_op) = apply_opacity(*color, opacity).to_svg_fill_and_opacity();
            let fg_op_attr = fg_op
                .map(|o| format!(r#" opacity="{o}""#))
                .unwrap_or_default();
            let tf = if angle_deg.abs() > 1e-3 {
                format!(r#" patternTransform="rotate({angle_deg:.2})""#)
            } else {
                String::new()
            };
            let _ = write!(
                defs,
                r#"<pattern id="{id}" width="{s:.2}" height="{s:.2}" patternUnits="userSpaceOnUse"{tf}>"#
            );
            if let Some(bg_col) = background {
                let (bg_hex, _) = apply_opacity(*bg_col, opacity).to_svg_fill_and_opacity();
                let _ = write!(defs, r#"<rect width="{s:.2}" height="{s:.2}" fill="{bg_hex}"/>"#);
            }
            match kind {
                VectorPatternKind::Dots => {
                    let r = (stroke_width * 0.75).clamp(1.0, s * 0.42);
                    let _ = write!(
                        defs,
                        r#"<circle cx="{h:.2}" cy="{h:.2}" r="{r:.2}" fill="{fg_hex}"{fg_op_attr}/>"#
                    );
                }
                VectorPatternKind::Lines => {
                    let _ = write!(
                        defs,
                        r#"<line x1="0" y1="{h:.2}" x2="{s:.2}" y2="{h:.2}" stroke="{fg_hex}" stroke-width="{stroke_width:.2}"{fg_op_attr}/>"#
                    );
                }
                VectorPatternKind::Crosshatch => {
                    let _ = write!(
                        defs,
                        r#"<line x1="0" y1="{h:.2}" x2="{s:.2}" y2="{h:.2}" stroke="{fg_hex}" stroke-width="{stroke_width:.2}"{fg_op_attr}/><line x1="{h:.2}" y1="0" x2="{h:.2}" y2="{s:.2}" stroke="{fg_hex}" stroke-width="{stroke_width:.2}"{fg_op_attr}/>"#
                    );
                }
                VectorPatternKind::Checker => {
                    let _ = write!(
                        defs,
                        r#"<rect width="{h:.2}" height="{h:.2}" fill="{fg_hex}"{fg_op_attr}/><rect x="{h:.2}" y="{h:.2}" width="{h:.2}" height="{h:.2}" fill="{fg_hex}"{fg_op_attr}/>"#
                    );
                }
                VectorPatternKind::DiagonalStripes => {
                    let _ = write!(
                        defs,
                        r#"<line x1="0" y1="{s:.2}" x2="{s:.2}" y2="0" stroke="{fg_hex}" stroke-width="{stroke_width:.2}"{fg_op_attr}/>"#
                    );
                }
            }
            defs.push_str("</pattern>");
            (format!("url(#{id})"), String::new())
        }
    }
}

const fn svg_blend_mode_css(mode: BlendMode) -> &'static str {
    match mode {
        BlendMode::Normal => "normal",
        BlendMode::Multiply => "multiply",
        BlendMode::Screen => "screen",
        BlendMode::Overlay => "overlay",
        BlendMode::SoftLight => "soft-light",
        BlendMode::HardLight => "hard-light",
        BlendMode::ColorDodge => "color-dodge",
        BlendMode::ColorBurn => "color-burn",
        BlendMode::Darken => "darken",
        BlendMode::Lighten => "lighten",
        BlendMode::Difference => "difference",
        BlendMode::Exclusion => "exclusion",
        BlendMode::Hue => "hue",
        BlendMode::Saturation => "saturation",
        BlendMode::Color => "color",
        BlendMode::Luminosity => "luminosity",
    }
}

fn encode_stroke_svg(stroke: Option<(Rgba8, f32)>, dashed: bool, opacity: f32) -> String {
    let Some((color, width)) = stroke else {
        return String::new();
    };
    let (hex, op) = apply_opacity(color, opacity).to_svg_fill_and_opacity();
    let op_attr = op
        .map(|o| format!(r#" stroke-opacity="{o}""#))
        .unwrap_or_default();
    let dash_attr = if dashed {
        r#" stroke-dasharray="6 5""#
    } else {
        ""
    };
    format!(r#" stroke="{hex}" stroke-width="{width:.2}"{op_attr}{dash_attr}"#)
}

fn svg_rotate_attr(cx: f32, cy: f32, rotation_deg: f32) -> String {
    if rotation_deg.abs() > 1e-4 {
        format!(r#" transform="rotate({rotation_deg:.2} {cx:.2} {cy:.2})""#)
    } else {
        String::new()
    }
}

pub(crate) fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = if chunk.len() > 1 { u32::from(chunk[1]) } else { 0 };
        let b2 = if chunk.len() > 2 { u32::from(chunk[2]) } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}
