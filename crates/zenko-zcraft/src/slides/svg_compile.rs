//! Pure-Rust Zero-Regex SVG -> Native Editable DrawingML (`<p:sp>` / `<p:cxnSp>` / `<a:custGeom>`)
//! Compiler & `krilla` Vector Renderer (inspired by `hugohe3/ppt-master`).
//!
//! Compiles inline SVG diagrams, timelines, architecture schematics, and infographics directly
//! into **natively editable PowerPoint vector shapes** (NOT blurry raster PNGs) scaled cleanly
//! into any slide bounding box, with matching `krilla` vector rendering for pure-Rust PDF/PNG
//! previews.
//!
//! Supported SVG primitives:
//! - `<rect>` (sharp + rounded `rx`/`ry` -> `rect` / `roundRect`)
//! - `<circle>`, `<ellipse>` (`ellipse`)
//! - `<line>` (native `<p:cxnSp>` connector with exact `flipH`/`flipV` + optional arrowhead)
//! - `<polygon>`, `<polyline>` (native `<a:custGeom>` editable vector paths)
//! - `<path d="M/m L/l H/h V/v C/c Q/q Z/z">` (native `<a:custGeom>` editable vector paths)
//! - `<text>` (positioned `<p:sp>` text boxes with `text-anchor`, `font-size`, `font-weight`)
//! - Nested `<g transform="translate(x, y)">` group translation stack
//! - Theme-aware colors (`#RGB`, `#RRGGBB`, `rgb(r,g,b)`, `theme:accent|surface|ink|muted|border|bg`)

use crate::constants::{DocumentTheme, Rgb8};
use crate::fonts::{FontBundle, FontRole};
use crate::ooxml::{XmlEvent, decode_xml_entities, escape_xml, scan_xml_events};
use crate::slides::model::{SlideBox, pt_to_emu};
use crate::word::inspect::{extract_xml_attr, local_name};
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point};
use krilla::num::NormalizedF32;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke};
use krilla::text::TextDirection;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SvgColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub alpha: f32,
}

impl SvgColor {
    pub fn from_rgb8(c: Rgb8, alpha: f32) -> Self {
        Self {
            r: c.r,
            g: c.g,
            b: c.b,
            alpha: alpha.clamp(0.0, 1.0),
        }
    }

    pub fn to_rgb8(&self) -> Rgb8 {
        Rgb8::new(self.r, self.g, self.b)
    }

    pub fn hex(&self) -> String {
        format!("{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SvgPrimitive {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        rx: f32,
        fill: Option<SvgColor>,
        stroke: Option<SvgColor>,
        stroke_width: f32,
    },
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        fill: Option<SvgColor>,
        stroke: Option<SvgColor>,
        stroke_width: f32,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        stroke: Option<SvgColor>,
        stroke_width: f32,
        arrow_end: bool,
    },
    Polyline {
        points: Vec<(f32, f32)>,
        closed: bool,
        fill: Option<SvgColor>,
        stroke: Option<SvgColor>,
        stroke_width: f32,
    },
    Text {
        x: f32,
        y: f32,
        text: String,
        font_size: f32,
        bold: bool,
        anchor: String,
        fill: SvgColor,
    },
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedSvgCanvas {
    pub vb_x: f32,
    pub vb_y: f32,
    pub vb_w: f32,
    pub vb_h: f32,
    pub primitives: Vec<SvgPrimitive>,
}

#[derive(Debug, Clone, Default)]
pub struct SvgCompileResult {
    pub shapes_xml: String,
    pub element_count: usize,
    pub canvas: ParsedSvgCanvas,
}

/// Parses an inline `<svg>` document into a normalized `ParsedSvgCanvas` without regex.
pub fn parse_svg_canvas(svg: &str, theme: &DocumentTheme) -> ParsedSvgCanvas {
    let mut canvas = ParsedSvgCanvas {
        vb_x: 0.0,
        vb_y: 0.0,
        vb_w: 960.0,
        vb_h: 540.0,
        primitives: Vec::new(),
    };
    let mut tx_stack: Vec<(f32, f32)> = vec![(0.0, 0.0)];
    let mut in_defs = false;
    let mut in_text = false;
    let mut pending_text: Option<(f32, f32, f32, bool, String, SvgColor, String)> = None;

    for ev in scan_xml_events(svg) {
        match ev {
            XmlEvent::StartTag { name, attrs_raw } => {
                let tag = local_name(name).to_ascii_lowercase();
                if matches!(tag.as_str(), "defs" | "style" | "metadata" | "title" | "desc") {
                    in_defs = true;
                    continue;
                }
                if in_defs {
                    continue;
                }
                let (cur_tx, cur_ty) = tx_stack.last().copied().unwrap_or((0.0, 0.0));
                let (dtx, dty) = parse_translate_attr(attrs_raw);
                let next_t = (cur_tx + dtx, cur_ty + dty);

                match tag.as_str() {
                    "svg" => parse_svg_root_viewbox(attrs_raw, &mut canvas),
                    "g" => tx_stack.push(next_t),
                    "text" => {
                        in_text = true;
                        let x = parse_len(attrs_raw, "x").unwrap_or(0.0) + next_t.0;
                        let y = parse_len(attrs_raw, "y").unwrap_or(0.0) + next_t.1;
                        let font_size = parse_len(attrs_raw, "font-size").unwrap_or(14.0).max(6.0);
                        let bold = extract_xml_attr(attrs_raw, "font-weight")
                            .as_deref()
                            .is_some_and(|w| {
                                w.eq_ignore_ascii_case("bold")
                                    || w.parse::<u32>().is_ok_and(|n| n >= 600)
                            });
                        let anchor = extract_xml_attr(attrs_raw, "text-anchor")
                            .unwrap_or_else(|| "start".to_string());
                        let opacity = parse_opacity(attrs_raw);
                        let fill = parse_color_attr(attrs_raw, "fill", opacity, theme)
                            .unwrap_or_else(|| SvgColor::from_rgb8(theme.ink_primary, opacity));
                        pending_text = Some((x, y, font_size, bold, anchor, fill, String::new()));
                    }
                    _ => emit_shape_primitive(&tag, attrs_raw, next_t, theme, &mut canvas.primitives),
                }
            }
            XmlEvent::EmptyTag { name, attrs_raw } => {
                if in_defs {
                    continue;
                }
                let tag = local_name(name).to_ascii_lowercase();
                if tag == "svg" {
                    parse_svg_root_viewbox(attrs_raw, &mut canvas);
                    continue;
                }
                let (cur_tx, cur_ty) = tx_stack.last().copied().unwrap_or((0.0, 0.0));
                let (dtx, dty) = parse_translate_attr(attrs_raw);
                let next_t = (cur_tx + dtx, cur_ty + dty);
                emit_shape_primitive(&tag, attrs_raw, next_t, theme, &mut canvas.primitives);
            }
            XmlEvent::Text(raw) if in_text => {
                if let Some(ref mut pt) = pending_text {
                    pt.6.push_str(&decode_xml_entities(raw));
                }
            }
            XmlEvent::EndTag { name } => {
                let tag = local_name(name).to_ascii_lowercase();
                if matches!(tag.as_str(), "defs" | "style" | "metadata" | "title" | "desc") {
                    in_defs = false;
                } else if tag == "g" && tx_stack.len() > 1 {
                    tx_stack.pop();
                } else if tag == "text" {
                    in_text = false;
                    if let Some((x, y, font_size, bold, anchor, fill, text)) = pending_text.take() {
                        let clean = text.trim().to_string();
                        if !clean.is_empty() {
                            canvas.primitives.push(SvgPrimitive::Text {
                                x,
                                y,
                                text: clean,
                                font_size,
                                bold,
                                anchor,
                                fill,
                            });
                        }
                    }
                }
            }
            XmlEvent::Text(_) => {}
        }
    }

    canvas
}

/// Compiles an inline `<svg>` string into natively editable PowerPoint DrawingML XML shapes
/// scaled uniformly (aspect-preserving, centered) inside `target_bounds`.
pub fn compile_svg_to_drawingml(
    svg: &str,
    target_bounds: SlideBox,
    theme: &DocumentTheme,
    next_shape_id: &mut u32,
) -> SvgCompileResult {
    let canvas = parse_svg_canvas(svg, theme);
    if canvas.primitives.is_empty() || canvas.vb_w <= 0.0 || canvas.vb_h <= 0.0 {
        return SvgCompileResult {
            shapes_xml: String::new(),
            element_count: 0,
            canvas,
        };
    }

    let (scale, ox, oy) = compute_fit_transform(&canvas, target_bounds);
    let mut xml = String::new();
    let mut count = 0usize;

    for (idx, prim) in canvas.primitives.iter().enumerate() {
        let id = *next_shape_id;
        *next_shape_id += 1;
        match prim {
            SvgPrimitive::Rect {
                x,
                y,
                w,
                h,
                rx,
                fill,
                stroke,
                stroke_width,
            } => {
                if *w <= 0.0 || *h <= 0.0 {
                    continue;
                }
                let sx = ox + (*x - canvas.vb_x) * scale;
                let sy = oy + (*y - canvas.vb_y) * scale;
                let sw = *w * scale;
                let sh = *h * scale;
                let geom = if *rx > 0.5 {
                    let min_dim = w.min(*h).max(1.0);
                    let adj = ((*rx / min_dim) * 100_000.0).round().clamp(0.0, 50_000.0) as i64;
                    format!(
                        r#"<a:prstGeom prst="roundRect"><a:avLst><a:gd name="adj" fmla="val {adj}"/></a:avLst></a:prstGeom>"#
                    )
                } else {
                    r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom>"#.to_string()
                };
                xml.push_str(&render_drawingml_shape(
                    id,
                    &format!("SvgRect{idx}"),
                    SlideBox::new(sx, sy, sw, sh),
                    &geom,
                    fill.as_ref(),
                    stroke.as_ref(),
                    *stroke_width * scale,
                ));
                count += 1;
            }
            SvgPrimitive::Ellipse {
                cx,
                cy,
                rx,
                ry,
                fill,
                stroke,
                stroke_width,
            } => {
                if *rx <= 0.0 || *ry <= 0.0 {
                    continue;
                }
                let sx = ox + (*cx - *rx - canvas.vb_x) * scale;
                let sy = oy + (*cy - *ry - canvas.vb_y) * scale;
                let sw = (*rx * 2.0) * scale;
                let sh = (*ry * 2.0) * scale;
                xml.push_str(&render_drawingml_shape(
                    id,
                    &format!("SvgEllipse{idx}"),
                    SlideBox::new(sx, sy, sw, sh),
                    r#"<a:prstGeom prst="ellipse"><a:avLst/></a:prstGeom>"#,
                    fill.as_ref(),
                    stroke.as_ref(),
                    *stroke_width * scale,
                ));
                count += 1;
            }
            SvgPrimitive::Line {
                x1,
                y1,
                x2,
                y2,
                stroke,
                stroke_width,
                arrow_end,
            } => {
                let p1x = ox + (*x1 - canvas.vb_x) * scale;
                let p1y = oy + (*y1 - canvas.vb_y) * scale;
                let p2x = ox + (*x2 - canvas.vb_x) * scale;
                let p2y = oy + (*y2 - canvas.vb_y) * scale;
                let min_x = p1x.min(p2x);
                let min_y = p1y.min(p2y);
                let w = (p2x - p1x).abs().max(0.5);
                let h = (p2y - p1y).abs().max(0.5);
                let flip_h = if p2x < p1x { r#" flipH="1""# } else { "" };
                let flip_v = if p2y < p1y { r#" flipV="1""# } else { "" };
                let col = stroke
                    .as_ref()
                    .map(SvgColor::hex)
                    .unwrap_or_else(|| format!("{:02X}{:02X}{:02X}", theme.border.r, theme.border.g, theme.border.b));
                let lw_emu = pt_to_emu((*stroke_width * scale).max(0.75));
                let tail = if *arrow_end {
                    r#"<a:tailEnd type="triangle" w="med" len="med"/>"#
                } else {
                    ""
                };
                xml.push_str(&format!(
                    concat!(
                        r#"<p:cxnSp><p:nvCxnSpPr><p:cNvPr id="{id}" name="SvgLine{idx}"/><p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr>"#,
                        r#"<p:spPr><a:xfrm{flip_h}{flip_v}><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>"#,
                        r#"<a:prstGeom prst="line"><a:avLst/></a:prstGeom>"#,
                        r#"<a:ln w="{lw_emu}"><a:solidFill><a:srgbClr val="{col}"/></a:solidFill>{tail}</a:ln></p:spPr></p:cxnSp>"#
                    ),
                    id = id,
                    idx = idx,
                    flip_h = flip_h,
                    flip_v = flip_v,
                    x = pt_to_emu(min_x),
                    y = pt_to_emu(min_y),
                    cx = pt_to_emu(w),
                    cy = pt_to_emu(h),
                    lw_emu = lw_emu,
                    col = col,
                    tail = tail,
                ));
                count += 1;
            }
            SvgPrimitive::Polyline {
                points,
                closed,
                fill,
                stroke,
                stroke_width,
            } => {
                if points.len() < 2 {
                    continue;
                }
                let mapped: Vec<(f32, f32)> = points
                    .iter()
                    .map(|&(px, py)| (ox + (px - canvas.vb_x) * scale, oy + (py - canvas.vb_y) * scale))
                    .collect();
                let (mut min_x, mut min_y, mut max_x, mut max_y) =
                    (f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY);
                for &(mx, my) in &mapped {
                    min_x = min_x.min(mx);
                    min_y = min_y.min(my);
                    max_x = max_x.max(mx);
                    max_y = max_y.max(my);
                }
                let w = (max_x - min_x).max(1.0);
                let h = (max_y - min_y).max(1.0);
                let pw = 10_000_i64;
                let ph = 10_000_i64;

                let mut path_cmds = String::new();
                for (p_idx, &(mx, my)) in mapped.iter().enumerate() {
                    let nx = (((mx - min_x) / w) * pw as f32).round() as i64;
                    let ny = (((my - min_y) / h) * ph as f32).round() as i64;
                    if p_idx == 0 {
                        path_cmds.push_str(&format!(r#"<a:moveTo><a:pt x="{nx}" y="{ny}"/></a:moveTo>"#));
                    } else {
                        path_cmds.push_str(&format!(r#"<a:lnTo><a:pt x="{nx}" y="{ny}"/></a:lnTo>"#));
                    }
                }
                if *closed {
                    path_cmds.push_str("<a:close/>");
                }
                let cust_geom = format!(
                    r#"<a:custGeom><a:avLst/><a:gdLst/><a:ahLst/><a:cxnLst/><a:rect l="0" t="0" r="{pw}" b="{ph}"/><a:pathLst><a:path w="{pw}" h="{ph}">{path_cmds}</a:path></a:pathLst></a:custGeom>"#
                );
                xml.push_str(&render_drawingml_shape(
                    id,
                    &format!("SvgPath{idx}"),
                    SlideBox::new(min_x, min_y, w, h),
                    &cust_geom,
                    if *closed { fill.as_ref() } else { None },
                    stroke.as_ref(),
                    *stroke_width * scale,
                ));
                count += 1;
            }
            SvgPrimitive::Text {
                x,
                y,
                text,
                font_size,
                bold,
                anchor,
                fill,
            } => {
                let font_pt = (*font_size * scale).clamp(7.0, 48.0);
                let est_w = (text.chars().count() as f32 * font_pt * 0.65 + 18.0).clamp(40.0, target_bounds.w);
                let box_h = (font_pt * 1.65).max(18.0);
                let anchor_x = ox + (*x - canvas.vb_x) * scale;
                let anchor_y = oy + (*y - canvas.vb_y) * scale;
                let (bx, algn) = match anchor.trim().to_ascii_lowercase().as_str() {
                    "middle" => (anchor_x - est_w * 0.5, "ctr"),
                    "end" => (anchor_x - est_w, "r"),
                    _ => (anchor_x, "l"),
                };
                let by = (anchor_y - font_pt * 1.05).max(target_bounds.y);
                let sz = (font_pt * 100.0).round() as u32;
                let b_attr = if *bold { r#" b="1""# } else { "" };
                xml.push_str(&format!(
                    concat!(
                        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="SvgText{idx}"/><p:cNvSpPr txBox="1"/><p:nvPr/></p:nvSpPr>"#,
                        r#"<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>"#,
                        r#"<a:prstGeom prst="rect"><a:avLst/></a:prstGeom><a:noFill/><a:ln><a:noFill/></a:ln></p:spPr>"#,
                        r#"<p:txBody><a:bodyPr wrap="none" lIns="0" tIns="0" rIns="0" bIns="0"/><a:lstStyle/>"#,
                        r#"<a:p><a:pPr algn="{algn}"/><a:r><a:rPr lang="en-US" sz="{sz}"{b_attr}>"#,
                        r#"<a:solidFill><a:srgbClr val="{hex}"/></a:solidFill><a:latin typeface="Liberation Sans"/></a:rPr>"#,
                        r#"<a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp>"#
                    ),
                    id = id,
                    idx = idx,
                    x = pt_to_emu(bx),
                    y = pt_to_emu(by),
                    cx = pt_to_emu(est_w),
                    cy = pt_to_emu(box_h),
                    algn = algn,
                    sz = sz,
                    b_attr = b_attr,
                    hex = fill.hex(),
                    text = escape_xml(text),
                ));
                count += 1;
            }
        }
    }

    SvgCompileResult {
        shapes_xml: xml,
        element_count: count,
        canvas,
    }
}

/// Renders a `ParsedSvgCanvas` cleanly onto a `krilla` PDF surface within `target_bounds`
/// so PPTX -> PDF -> PNG previews match native DrawingML vector diagrams accurately.
pub fn draw_svg_canvas_on_surface(
    surface: &mut krilla::surface::Surface<'_>,
    fonts: &FontBundle,
    canvas: &ParsedSvgCanvas,
    target_bounds: SlideBox,
) {
    if canvas.primitives.is_empty() || canvas.vb_w <= 0.0 || canvas.vb_h <= 0.0 {
        return;
    }
    let (scale, ox, oy) = compute_fit_transform(canvas, target_bounds);

    for prim in &canvas.primitives {
        match prim {
            SvgPrimitive::Rect {
                x,
                y,
                w,
                h,
                fill,
                stroke,
                stroke_width,
                ..
            } => {
                let sx = ox + (*x - canvas.vb_x) * scale;
                let sy = oy + (*y - canvas.vb_y) * scale;
                let sw = *w * scale;
                let sh = *h * scale;
                if sw <= 0.0 || sh <= 0.0 {
                    continue;
                }
                let mut pb = PathBuilder::new();
                pb.move_to(sx, sy);
                pb.line_to(sx + sw, sy);
                pb.line_to(sx + sw, sy + sh);
                pb.line_to(sx, sy + sh);
                pb.close();
                if let Some(path) = pb.finish() {
                    paint_path(surface, &path, fill.as_ref(), stroke.as_ref(), *stroke_width * scale);
                }
            }
            SvgPrimitive::Ellipse {
                cx,
                cy,
                rx,
                ry,
                fill,
                stroke,
                stroke_width,
            } => {
                let scx = ox + (*cx - canvas.vb_x) * scale;
                let scy = oy + (*cy - canvas.vb_y) * scale;
                let srx = *rx * scale;
                let sry = *ry * scale;
                if srx <= 0.0 || sry <= 0.0 {
                    continue;
                }
                let steps = 36usize;
                let mut pb = PathBuilder::new();
                for s in 0..=steps {
                    let ang = std::f32::consts::TAU * (s as f32 / steps as f32);
                    let px = scx + srx * ang.cos();
                    let py = scy + sry * ang.sin();
                    if s == 0 {
                        pb.move_to(px, py);
                    } else {
                        pb.line_to(px, py);
                    }
                }
                pb.close();
                if let Some(path) = pb.finish() {
                    paint_path(surface, &path, fill.as_ref(), stroke.as_ref(), *stroke_width * scale);
                }
            }
            SvgPrimitive::Line {
                x1,
                y1,
                x2,
                y2,
                stroke,
                stroke_width,
                arrow_end,
            } => {
                let p1x = ox + (*x1 - canvas.vb_x) * scale;
                let p1y = oy + (*y1 - canvas.vb_y) * scale;
                let p2x = ox + (*x2 - canvas.vb_x) * scale;
                let p2y = oy + (*y2 - canvas.vb_y) * scale;
                let mut pb = PathBuilder::new();
                pb.move_to(p1x, p1y);
                pb.line_to(p2x, p2y);
                if let Some(path) = pb.finish() {
                    paint_path(surface, &path, None, stroke.as_ref(), (*stroke_width * scale).max(0.75));
                }
                if *arrow_end
                    && let Some(sc) = stroke.as_ref()
                {
                    let dx = p2x - p1x;
                    let dy = p2y - p1y;
                    let len = (dx * dx + dy * dy).sqrt().max(1.0);
                    let ux = dx / len;
                    let uy = dy / len;
                    let size = ((*stroke_width * scale) * 4.0).clamp(5.0, 12.0);
                    let bx = p2x - ux * size;
                    let by = p2y - uy * size;
                    let px = -uy * (size * 0.45);
                    let py = ux * (size * 0.45);
                    let mut apb = PathBuilder::new();
                    apb.move_to(p2x, p2y);
                    apb.line_to(bx + px, by + py);
                    apb.line_to(bx - px, by - py);
                    apb.close();
                    if let Some(apath) = apb.finish() {
                        paint_path(surface, &apath, Some(sc), None, 0.0);
                    }
                }
            }
            SvgPrimitive::Polyline {
                points,
                closed,
                fill,
                stroke,
                stroke_width,
            } => {
                if points.len() < 2 {
                    continue;
                }
                let mut pb = PathBuilder::new();
                for (i, &(px, py)) in points.iter().enumerate() {
                    let mx = ox + (px - canvas.vb_x) * scale;
                    let my = oy + (py - canvas.vb_y) * scale;
                    if i == 0 {
                        pb.move_to(mx, my);
                    } else {
                        pb.line_to(mx, my);
                    }
                }
                if *closed {
                    pb.close();
                }
                if let Some(path) = pb.finish() {
                    paint_path(
                        surface,
                        &path,
                        if *closed { fill.as_ref() } else { None },
                        stroke.as_ref(),
                        *stroke_width * scale,
                    );
                }
            }
            SvgPrimitive::Text {
                x,
                y,
                text,
                font_size,
                bold,
                anchor,
                fill,
            } => {
                let role = if *bold { FontRole::Bold } else { FontRole::Regular };
                let sz = (*font_size * scale).clamp(7.0, 48.0);
                let tw = fonts.face(role).measure_width_pt(sz, text);
                let ax = ox + (*x - canvas.vb_x) * scale;
                let ay = oy + (*y - canvas.vb_y) * scale;
                let tx = match anchor.trim().to_ascii_lowercase().as_str() {
                    "middle" => ax - tw * 0.5,
                    "end" => ax - tw,
                    _ => ax,
                };
                surface.set_stroke(None);
                surface.set_fill(Some(make_fill(fill)));
                surface.draw_text(
                    Point::from_xy(tx, ay),
                    fonts.face(role).krilla.clone(),
                    sz,
                    text,
                    false,
                    TextDirection::Auto,
                );
            }
        }
    }
}

// ── Internal Geometry, Attribute & Path Helpers (Zero Regex) ─────────────────

fn compute_fit_transform(canvas: &ParsedSvgCanvas, target: SlideBox) -> (f32, f32, f32) {
    let sx = target.w / canvas.vb_w.max(1.0);
    let sy = target.h / canvas.vb_h.max(1.0);
    let scale = sx.min(sy).max(0.01);
    let rendered_w = canvas.vb_w * scale;
    let rendered_h = canvas.vb_h * scale;
    let ox = target.x + (target.w - rendered_w) * 0.5;
    let oy = target.y + (target.h - rendered_h) * 0.5;
    (scale, ox, oy)
}

fn parse_svg_root_viewbox(attrs_raw: &str, canvas: &mut ParsedSvgCanvas) {
    if let Some(vb) = extract_xml_attr(attrs_raw, "viewBox") {
        let nums: Vec<f32> = vb
            .split(|c: char| c.is_ascii_whitespace() || c == ',')
            .filter(|s| !s.is_empty())
            .filter_map(|s| s.parse::<f32>().ok())
            .collect();
        if nums.len() == 4 && nums[2] > 0.0 && nums[3] > 0.0 {
            canvas.vb_x = nums[0];
            canvas.vb_y = nums[1];
            canvas.vb_w = nums[2];
            canvas.vb_h = nums[3];
            return;
        }
    }
    if let Some(w) = parse_len(attrs_raw, "width")
        && w > 0.0
    {
        canvas.vb_w = w;
    }
    if let Some(h) = parse_len(attrs_raw, "height")
        && h > 0.0
    {
        canvas.vb_h = h;
    }
}

fn emit_shape_primitive(
    tag: &str,
    attrs_raw: &str,
    offset: (f32, f32),
    theme: &DocumentTheme,
    out: &mut Vec<SvgPrimitive>,
) {
    let (tx, ty) = offset;
    let opacity = parse_opacity(attrs_raw);
    let fill = parse_color_attr(attrs_raw, "fill", opacity, theme);
    let stroke = parse_color_attr(attrs_raw, "stroke", opacity, theme);
    let stroke_width = parse_len(attrs_raw, "stroke-width").unwrap_or(1.5).max(0.5);

    match tag {
        "rect" => {
            let x = parse_len(attrs_raw, "x").unwrap_or(0.0) + tx;
            let y = parse_len(attrs_raw, "y").unwrap_or(0.0) + ty;
            let w = parse_len(attrs_raw, "width").unwrap_or(0.0);
            let h = parse_len(attrs_raw, "height").unwrap_or(0.0);
            let rx = parse_len(attrs_raw, "rx")
                .or_else(|| parse_len(attrs_raw, "ry"))
                .unwrap_or(0.0);
            if w > 0.0 && h > 0.0 {
                out.push(SvgPrimitive::Rect {
                    x,
                    y,
                    w,
                    h,
                    rx,
                    fill: fill.or_else(|| {
                        if stroke.is_none() {
                            Some(SvgColor::from_rgb8(theme.surface, opacity))
                        } else {
                            None
                        }
                    }),
                    stroke,
                    stroke_width,
                });
            }
        }
        "circle" => {
            let cx = parse_len(attrs_raw, "cx").unwrap_or(0.0) + tx;
            let cy = parse_len(attrs_raw, "cy").unwrap_or(0.0) + ty;
            let r = parse_len(attrs_raw, "r").unwrap_or(0.0);
            if r > 0.0 {
                out.push(SvgPrimitive::Ellipse {
                    cx,
                    cy,
                    rx: r,
                    ry: r,
                    fill: fill.or_else(|| {
                        if stroke.is_none() {
                            Some(SvgColor::from_rgb8(theme.accent, opacity))
                        } else {
                            None
                        }
                    }),
                    stroke,
                    stroke_width,
                });
            }
        }
        "ellipse" => {
            let cx = parse_len(attrs_raw, "cx").unwrap_or(0.0) + tx;
            let cy = parse_len(attrs_raw, "cy").unwrap_or(0.0) + ty;
            let rx = parse_len(attrs_raw, "rx").unwrap_or(0.0);
            let ry = parse_len(attrs_raw, "ry").unwrap_or(0.0);
            if rx > 0.0 && ry > 0.0 {
                out.push(SvgPrimitive::Ellipse {
                    cx,
                    cy,
                    rx,
                    ry,
                    fill,
                    stroke,
                    stroke_width,
                });
            }
        }
        "line" => {
            let x1 = parse_len(attrs_raw, "x1").unwrap_or(0.0) + tx;
            let y1 = parse_len(attrs_raw, "y1").unwrap_or(0.0) + ty;
            let x2 = parse_len(attrs_raw, "x2").unwrap_or(0.0) + tx;
            let y2 = parse_len(attrs_raw, "y2").unwrap_or(0.0) + ty;
            let arrow_end = extract_xml_attr(attrs_raw, "marker-end").is_some()
                || extract_xml_attr(attrs_raw, "data-arrow").as_deref() == Some("true");
            out.push(SvgPrimitive::Line {
                x1,
                y1,
                x2,
                y2,
                stroke: stroke.or_else(|| Some(SvgColor::from_rgb8(theme.accent, opacity))),
                stroke_width,
                arrow_end,
            });
        }
        "polygon" | "polyline" => {
            if let Some(pts_raw) = extract_xml_attr(attrs_raw, "points") {
                let pts = parse_points_list(&pts_raw, tx, ty);
                if pts.len() >= 2 {
                    out.push(SvgPrimitive::Polyline {
                        points: pts,
                        closed: tag == "polygon",
                        fill,
                        stroke,
                        stroke_width,
                    });
                }
            }
        }
        "path" => {
            if let Some(d) = extract_xml_attr(attrs_raw, "d") {
                for (pts, closed) in parse_svg_path_subpaths(&d, tx, ty) {
                    if pts.len() >= 2 {
                        out.push(SvgPrimitive::Polyline {
                            points: pts,
                            closed,
                            fill: fill.clone(),
                            stroke: stroke.clone(),
                            stroke_width,
                        });
                    }
                }
            }
        }
        _ => {}
    }
}

fn parse_len(attrs_raw: &str, name: &str) -> Option<f32> {
    let raw = extract_xml_attr(attrs_raw, name)?;
    let trimmed = raw
        .trim()
        .trim_end_matches("px")
        .trim_end_matches("pt")
        .trim();
    trimmed.parse::<f32>().ok()
}

fn parse_opacity(attrs_raw: &str) -> f32 {
    parse_len(attrs_raw, "opacity")
        .or_else(|| parse_len(attrs_raw, "fill-opacity"))
        .unwrap_or(1.0)
        .clamp(0.0, 1.0)
}

fn parse_translate_attr(attrs_raw: &str) -> (f32, f32) {
    let Some(tf) = extract_xml_attr(attrs_raw, "transform") else {
        return (0.0, 0.0);
    };
    let lower = tf.to_ascii_lowercase();
    let Some(start) = lower.find("translate(") else {
        return (0.0, 0.0);
    };
    let rest = &lower[start + "translate(".len()..];
    let Some(end) = rest.find(')') else {
        return (0.0, 0.0);
    };
    let nums: Vec<f32> = rest[..end]
        .split(|c: char| c == ',' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f32>().ok())
        .collect();
    match nums.as_slice() {
        [x, y, ..] => (*x, *y),
        [x] => (*x, 0.0),
        _ => (0.0, 0.0),
    }
}

fn parse_color_attr(
    attrs_raw: &str,
    name: &str,
    opacity: f32,
    theme: &DocumentTheme,
) -> Option<SvgColor> {
    let raw = extract_xml_attr(attrs_raw, name)?;
    parse_svg_color(&raw, opacity, theme)
}

pub fn parse_svg_color(raw: &str, opacity: f32, theme: &DocumentTheme) -> Option<SvgColor> {
    let s = raw.trim();
    if s.is_empty()
        || s.eq_ignore_ascii_case("none")
        || s.eq_ignore_ascii_case("transparent")
    {
        return None;
    }
    match s.to_ascii_lowercase().as_str() {
        "theme:accent" | "accent" => return Some(SvgColor::from_rgb8(theme.accent, opacity)),
        "theme:bg" | "bg" => return Some(SvgColor::from_rgb8(theme.page_bg, opacity)),
        "theme:surface" | "surface" => return Some(SvgColor::from_rgb8(theme.surface, opacity)),
        "theme:surface_alt" => return Some(SvgColor::from_rgb8(theme.surface_alt, opacity)),
        "theme:ink" | "currentcolor" => return Some(SvgColor::from_rgb8(theme.ink_primary, opacity)),
        "theme:muted" | "muted" => return Some(SvgColor::from_rgb8(theme.ink_muted, opacity)),
        "theme:border" | "border" => return Some(SvgColor::from_rgb8(theme.border, opacity)),
        "white" => return Some(SvgColor::from_rgb8(Rgb8::new(255, 255, 255), opacity)),
        "black" => return Some(SvgColor::from_rgb8(Rgb8::new(0, 0, 0), opacity)),
        "gray" | "grey" => return Some(SvgColor::from_rgb8(Rgb8::new(128, 128, 128), opacity)),
        _ => {}
    }
    if let Some(hex) = s.strip_prefix('#') {
        if hex.len() == 6
            && let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[0..2], 16),
                u8::from_str_radix(&hex[2..4], 16),
                u8::from_str_radix(&hex[4..6], 16),
            )
        {
            return Some(SvgColor {
                r,
                g,
                b,
                alpha: opacity,
            });
        }
        if hex.len() == 3 {
            let mut ch = hex.chars();
            if let (Some(r), Some(g), Some(b)) = (ch.next(), ch.next(), ch.next())
                && let (Some(rv), Some(gv), Some(bv)) = (r.to_digit(16), g.to_digit(16), b.to_digit(16))
            {
                return Some(SvgColor {
                    r: (rv * 17) as u8,
                    g: (gv * 17) as u8,
                    b: (bv * 17) as u8,
                    alpha: opacity,
                });
            }
        }
    }
    let low = s.to_ascii_lowercase();
    if let Some(inner) = low.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
        let parts: Vec<u8> = inner
            .split(',')
            .filter_map(|p| p.trim().parse::<u8>().ok())
            .collect();
        if parts.len() == 3 {
            return Some(SvgColor {
                r: parts[0],
                g: parts[1],
                b: parts[2],
                alpha: opacity,
            });
        }
    }
    None
}

fn parse_points_list(raw: &str, tx: f32, ty: f32) -> Vec<(f32, f32)> {
    let nums: Vec<f32> = raw
        .split(|c: char| c == ',' || c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f32>().ok())
        .collect();
    nums.chunks_exact(2)
        .map(|pair| (pair[0] + tx, pair[1] + ty))
        .collect()
}

/// Deterministic zero-regex tokenizer for SVG `<path d="...">` supporting M/m, L/l, H/h, V/v,
/// C/c (sampled cubic Bézier), Q/q (sampled quadratic Bézier), and Z/z close commands.
fn parse_svg_path_subpaths(d: &str, tx: f32, ty: f32) -> Vec<(Vec<(f32, f32)>, bool)> {
    let mut subpaths: Vec<(Vec<(f32, f32)>, bool)> = Vec::new();
    let mut cur_pts: Vec<(f32, f32)> = Vec::new();
    let mut cx = 0.0_f32;
    let mut cy = 0.0_f32;
    let mut start_x = 0.0_f32;
    let mut start_y = 0.0_f32;

    let bytes = d.as_bytes();
    let mut i = 0usize;
    let mut cmd = b'M';

    let next_num = |idx: &mut usize| -> Option<f32> {
        while *idx < bytes.len()
            && (bytes[*idx].is_ascii_whitespace() || bytes[*idx] == b',')
        {
            *idx += 1;
        }
        if *idx >= bytes.len() {
            return None;
        }
        let begin = *idx;
        if bytes[*idx] == b'+' || bytes[*idx] == b'-' {
            *idx += 1;
        }
        let mut saw_digit = false;
        let mut saw_dot = false;
        while *idx < bytes.len() {
            let b = bytes[*idx];
            if b.is_ascii_digit() {
                saw_digit = true;
                *idx += 1;
            } else if b == b'.' && !saw_dot {
                saw_dot = true;
                *idx += 1;
            } else {
                break;
            }
        }
        if !saw_digit {
            *idx = begin;
            return None;
        }
        d[begin..*idx].parse::<f32>().ok()
    };

    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b',') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i].is_ascii_alphabetic() {
            cmd = bytes[i];
            i += 1;
        }
        match cmd {
            b'M' | b'm' => {
                if !cur_pts.is_empty() {
                    subpaths.push((std::mem::take(&mut cur_pts), false));
                }
                let Some(x) = next_num(&mut i) else { break };
                let Some(y) = next_num(&mut i) else { break };
                if cmd == b'm' {
                    cx += x;
                    cy += y;
                } else {
                    cx = x;
                    cy = y;
                }
                start_x = cx;
                start_y = cy;
                cur_pts.push((cx + tx, cy + ty));
                cmd = if cmd == b'm' { b'l' } else { b'L' };
            }
            b'L' | b'l' => {
                let Some(x) = next_num(&mut i) else { break };
                let Some(y) = next_num(&mut i) else { break };
                if cmd == b'l' {
                    cx += x;
                    cy += y;
                } else {
                    cx = x;
                    cy = y;
                }
                cur_pts.push((cx + tx, cy + ty));
            }
            b'H' | b'h' => {
                let Some(x) = next_num(&mut i) else { break };
                cx = if cmd == b'h' { cx + x } else { x };
                cur_pts.push((cx + tx, cy + ty));
            }
            b'V' | b'v' => {
                let Some(y) = next_num(&mut i) else { break };
                cy = if cmd == b'v' { cy + y } else { y };
                cur_pts.push((cx + tx, cy + ty));
            }
            b'Q' | b'q' => {
                let Some(x1) = next_num(&mut i) else { break };
                let Some(y1) = next_num(&mut i) else { break };
                let Some(x2) = next_num(&mut i) else { break };
                let Some(y2) = next_num(&mut i) else { break };
                let (ax1, ay1, ax2, ay2) = if cmd == b'q' {
                    (cx + x1, cy + y1, cx + x2, cy + y2)
                } else {
                    (x1, y1, x2, y2)
                };
                for step in 1..=8 {
                    let t = step as f32 / 8.0;
                    let mt = 1.0 - t;
                    let px = mt * mt * cx + 2.0 * mt * t * ax1 + t * t * ax2;
                    let py = mt * mt * cy + 2.0 * mt * t * ay1 + t * t * ay2;
                    cur_pts.push((px + tx, py + ty));
                }
                cx = ax2;
                cy = ay2;
            }
            b'C' | b'c' => {
                let Some(x1) = next_num(&mut i) else { break };
                let Some(y1) = next_num(&mut i) else { break };
                let Some(x2) = next_num(&mut i) else { break };
                let Some(y2) = next_num(&mut i) else { break };
                let Some(x3) = next_num(&mut i) else { break };
                let Some(y3) = next_num(&mut i) else { break };
                let (ax1, ay1, ax2, ay2, ax3, ay3) = if cmd == b'c' {
                    (cx + x1, cy + y1, cx + x2, cy + y2, cx + x3, cy + y3)
                } else {
                    (x1, y1, x2, y2, x3, y3)
                };
                for step in 1..=10 {
                    let t = step as f32 / 10.0;
                    let mt = 1.0 - t;
                    let px = mt * mt * mt * cx
                        + 3.0 * mt * mt * t * ax1
                        + 3.0 * mt * t * t * ax2
                        + t * t * t * ax3;
                    let py = mt * mt * mt * cy
                        + 3.0 * mt * mt * t * ay1
                        + 3.0 * mt * t * t * ay2
                        + t * t * t * ay3;
                    cur_pts.push((px + tx, py + ty));
                }
                cx = ax3;
                cy = ay3;
            }
            b'Z' | b'z' => {
                cx = start_x;
                cy = start_y;
                if !cur_pts.is_empty() {
                    subpaths.push((std::mem::take(&mut cur_pts), true));
                }
            }
            _ => {
                // Skip unknown command arguments safely
                if next_num(&mut i).is_none() {
                    i += 1;
                }
            }
        }
    }
    if !cur_pts.is_empty() {
        subpaths.push((cur_pts, false));
    }
    subpaths
}

fn render_drawingml_shape(
    id: u32,
    name: &str,
    bounds: SlideBox,
    geom_xml: &str,
    fill: Option<&SvgColor>,
    stroke: Option<&SvgColor>,
    stroke_width_pt: f32,
) -> String {
    let fill_xml = match fill {
        Some(c) => {
            let alpha_xml = if c.alpha < 0.99 {
                format!(r#"<a:alpha val="{}"/>"#, (c.alpha * 100_000.0).round() as u32)
            } else {
                String::new()
            };
            format!(
                r#"<a:solidFill><a:srgbClr val="{}">{alpha_xml}</a:srgbClr></a:solidFill>"#,
                c.hex()
            )
        }
        None => "<a:noFill/>".to_string(),
    };
    let ln_xml = match stroke {
        Some(c) => format!(
            r#"<a:ln w="{}"><a:solidFill><a:srgbClr val="{}"/></a:solidFill></a:ln>"#,
            pt_to_emu(stroke_width_pt.max(0.5)),
            c.hex()
        ),
        None => r#"<a:ln><a:noFill/></a:ln>"#.to_string(),
    };
    format!(
        concat!(
            r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr>"#,
            r#"<p:spPr><a:xfrm><a:off x="{x}" y="{y}"/><a:ext cx="{cx}" cy="{cy}"/></a:xfrm>"#,
            r#"{geom_xml}{fill_xml}{ln_xml}</p:spPr></p:sp>"#
        ),
        id = id,
        name = escape_xml(name),
        x = pt_to_emu(bounds.x),
        y = pt_to_emu(bounds.y),
        cx = pt_to_emu(bounds.w.max(0.5)),
        cy = pt_to_emu(bounds.h.max(0.5)),
        geom_xml = geom_xml,
        fill_xml = fill_xml,
        ln_xml = ln_xml,
    )
}

fn make_fill(c: &SvgColor) -> Fill {
    Fill {
        paint: rgb::Color::new(c.r, c.g, c.b).into(),
        opacity: NormalizedF32::new(c.alpha.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE),
        rule: FillRule::NonZero,
    }
}

fn make_stroke(c: &SvgColor, width: f32) -> Stroke {
    Stroke {
        paint: rgb::Color::new(c.r, c.g, c.b).into(),
        width: width.max(0.5),
        miter_limit: 4.0,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        opacity: NormalizedF32::new(c.alpha.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE),
        dash: None,
    }
}

fn paint_path(
    surface: &mut krilla::surface::Surface<'_>,
    path: &krilla::geom::Path,
    fill: Option<&SvgColor>,
    stroke: Option<&SvgColor>,
    stroke_width: f32,
) {
    surface.set_fill(fill.map(make_fill));
    surface.set_stroke(stroke.map(|s| make_stroke(s, stroke_width)));
    if fill.is_some() || stroke.is_some() {
        surface.draw_path(path);
    }
}
