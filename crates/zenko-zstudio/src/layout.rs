//! Deterministic CSS Flexbox/Grid/Stack layout solver & display-list compiler.
//!
//! Compiles a `StudioCanvasSpec` into a single backend-agnostic `ResolvedScene` (`Vec<DrawCmd>`)
//! so `render_raster.rs` (`vello_cpu`) and `render_svg.rs` (SVG 1.1/2.0) produce pixel-aligned
//! geometry, exact text wrapping, syntax tokens, charts, and QR codes with zero duplicated logic.

use crate::anime_motion::{
    SplitTextPreset, eval_scramble_text, eval_split_unit_transform, split_text_units,
};
use crate::compositor::{
    CinemaFxOp, Perspective25DSpec, TrackMatteKind, apply_shape_operators, eval_text_animator_unit,
};
use crate::constants::{
    DEFAULT_CARD_RADIUS_PX, DEFAULT_FONT_SIZE_PX, DEFAULT_GAP_PX, DEFAULT_LINE_HEIGHT_MULT,
    DEFAULT_PADDING_PX, MAX_SCENE_NODES, MAX_TREE_DEPTH, Rgba8, is_code_keyword,
};
use crate::darkroom::{
    LinearImageF32, linear_rgb_to_oklab, linear_to_srgb, oklab_to_linear_rgb, oklab_to_oklch,
    oklch_to_oklab, srgb_u8_to_linear,
};
use crate::engine3d::render_scene3d_to_png;
use crate::error::{ZStudioError, ZStudioResult};
use crate::photo_ops::{BlendMode, decode_image_rgba};
use crate::scene::{
    AudioVisualizerStyle, BackgroundSpec, BoxStyle, DeviceFrameKind, FlexAlign, FlexJustify,
    ImageFit, LayoutAudit, PaintSpec, ResolvedPaint, SceneNode, ShadowSpec, StudioCanvasSpec,
    TerminalEntry, TextAlign, gradient_line_for_angle, resolve_stops,
};
use crate::svg_path::{interpolate_bez_path, parse_svg_path_d, trim_bez_path};
use crate::text_shape::{StudioFontSet, StudioFontStyle};
use crate::vector::{
    MeshGradientSpec, StrokeCap, StrokeJoin, TextOutlineOptions, VectorFillRule, VectorFilterSpec,
    blend_bez_paths_steps, build_arc_path, build_arrow_path, build_regular_polygon_path,
    build_spiral_path, build_star_path, compile_svg_dom_to_commands, expand_stroke_to_path,
    expand_variable_width_stroke, generate_vector_halftone, refit_bez_path_cubics,
    tessellate_mesh_gradient, text_to_bez_path, warp_bez_path_envelope,
};
use crate::vector_ops::{
    PathSampler, RepeaterMode, boolean_svg_d_list,
};
use crate::vfx::{build_mask_reveal_path, emit_particle_commands};
use std::f32::consts::PI;
use std::sync::Arc;
use vello_cpu::kurbo::{Affine, BezPath};
use zenko_zcraft::charts::{ChartKind, ChartSpec, chart_series_color, nice_axis_ceil};
use zenko_zcraft::constants::{DocumentTheme, QR_INK_DARK, QR_QUIET_LIGHT};
use zenko_zcraft::qr::encode_qr_matrix;

#[derive(Debug, Clone)]
pub struct ResolvedScene {
    pub width: u32,
    pub height: u32,
    pub title: Option<String>,
    pub theme_id: &'static str,
    pub commands: Vec<DrawCmd>,
    pub audit: LayoutAudit,
}

#[derive(Debug, Clone)]
pub enum DrawCmd {
    FillRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        paint: ResolvedPaint,
        opacity: f32,
        rotation_deg: f32,
    },
    StrokeRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        color: Rgba8,
        width: f32,
        dash: Vec<f32>,
        opacity: f32,
        rotation_deg: f32,
    },
    BlurredShadow {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        blur: f32,
        color: Rgba8,
    },
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        fill: Option<ResolvedPaint>,
        stroke: Option<(Rgba8, f32)>,
        opacity: f32,
    },
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        fill: Option<ResolvedPaint>,
        stroke: Option<(Rgba8, f32)>,
        opacity: f32,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: Rgba8,
        width: f32,
        dashed: bool,
        opacity: f32,
    },
    Path {
        path: BezPath,
        fill: Option<ResolvedPaint>,
        stroke: Option<(Rgba8, f32, bool)>,
        opacity: f32,
    },
    StyledPath {
        path: BezPath,
        fill: Option<ResolvedPaint>,
        fill_rule: VectorFillRule,
        stroke_paint: Option<ResolvedPaint>,
        stroke_width: f32,
        stroke_cap: StrokeCap,
        stroke_join: StrokeJoin,
        dash: Vec<f32>,
        opacity: f32,
    },
    TextLine {
        text: String,
        x: f32,
        baseline_y: f32,
        size_px: f32,
        style: StudioFontStyle,
        color: Rgba8,
        letter_spacing: f32,
        opacity: f32,
    },
    RotatedText {
        text: String,
        x: f32,
        baseline_y: f32,
        size_px: f32,
        style: StudioFontStyle,
        color: Rgba8,
        rotation_deg: f32,
        opacity: f32,
    },
    RasterImage {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        png_bytes: Arc<Vec<u8>>,
        fit: ImageFit,
        opacity: f32,
    },
    PushClip {
        path: BezPath,
    },
    PopClip,
    PushTransform {
        affine: [f64; 6],
    },
    PopTransform,
    PushLayer {
        blend_mode: BlendMode,
        opacity: f32,
        filter: Option<VectorFilterSpec>,
        mask_path: Option<BezPath>,
        mask_luminance: bool,
    },
    PopLayer,
    AdjustmentLayer {
        ops: Vec<CinemaFxOp>,
        mask_path: Option<BezPath>,
        blend_mode: BlendMode,
        opacity: f32,
        time_sec: f64,
    },
    BeginTrackMatte {
        matte_kind: TrackMatteKind,
    },
    TrackMatteContent,
    EndTrackMatte,
    BeginPerspective25D {
        spec: Perspective25DSpec,
        bounds: (f32, f32, f32, f32),
    },
    EndPerspective25D,
}

struct LayoutCtx<'a> {
    theme: &'static DocumentTheme,
    fonts: &'a StudioFontSet,
    canvas_w: f32,
    canvas_h: f32,
    commands: Vec<DrawCmd>,
    audit: LayoutAudit,
}

impl<'a> LayoutCtx<'a> {
    fn visit_node(&mut self, depth: usize) -> ZStudioResult<()> {
        if depth > MAX_TREE_DEPTH {
            return Err(ZStudioError::SceneLimit {
                message: format!("scene tree depth exceeded {MAX_TREE_DEPTH}"),
            });
        }
        self.audit.node_count += 1;
        if self.audit.node_count > MAX_SCENE_NODES {
            return Err(ZStudioError::SceneLimit {
                message: format!("scene node count exceeded {MAX_SCENE_NODES}"),
            });
        }
        Ok(())
    }

    fn record_contrast(&mut self, fg: Rgba8, bg: Rgba8) {
        if fg.a < 32 || bg.a < 32 {
            return;
        }
        let ratio = fg.contrast_ratio(bg);
        if self.audit.min_contrast_ratio == 0.0 || ratio < self.audit.min_contrast_ratio {
            self.audit.min_contrast_ratio = ratio;
        }
    }

    fn record_bounds_check(&mut self, x: f32, y: f32, w: f32, h: f32) {
        if x + w > self.canvas_w + 4.0 || y + h > self.canvas_h + 4.0 || x < -4.0 || y < -4.0 {
            self.audit.overflow_count += 1;
        }
    }
}

/// Resolves a `StudioCanvasSpec` into a deterministic display list & visual QA audit.
pub fn resolve_scene(spec: &StudioCanvasSpec) -> ZStudioResult<ResolvedScene> {
    let (width, height) = spec.resolve_dimensions()?;
    let theme = spec.resolve_theme_ref();
    let fonts = StudioFontSet::load_cached()?;

    let mut ctx = LayoutCtx {
        theme,
        fonts: &fonts,
        canvas_w: width as f32,
        canvas_h: height as f32,
        commands: Vec::with_capacity(128),
        audit: LayoutAudit::default(),
    };

    emit_background(&mut ctx, spec.background.as_ref());

    let camera_active = spec
        .camera
        .as_ref()
        .is_some_and(|cam| !cam.is_identity());
    if let Some(cam) = spec.camera.as_ref()
        && camera_active
    {
        let cam_affine = cam.to_affine(
            width as f32,
            height as f32,
            spec.time_sec.unwrap_or(0.0),
            42,
        );
        ctx.commands.push(DrawCmd::PushTransform {
            affine: cam_affine.as_coeffs(),
        });
    }

    let pad = spec.padding.unwrap_or(DEFAULT_PADDING_PX).clamp(0.0, 240.0);
    let inner_x = pad;
    let inner_y = pad;
    let inner_w = (width as f32 - pad * 2.0).max(16.0);
    let inner_h = (height as f32 - pad * 2.0).max(16.0);
    let bg_color = Rgba8::from_rgb(theme.page_bg);

    if let Some(root) = &spec.root {
        layout_node(&mut ctx, root, inner_x, inner_y, inner_w, inner_h, bg_color, 1.0, 0)?;
    }

    for layer in &spec.layers {
        layout_node(
            &mut ctx,
            layer,
            0.0,
            0.0,
            width as f32,
            height as f32,
            bg_color,
            1.0,
            0,
        )?;
    }

    if camera_active {
        ctx.commands.push(DrawCmd::PopTransform);
    }

    if ctx.audit.overflow_count > 0 {
        ctx.audit.warnings.push(format!(
            "{} element(s) extend outside the {}x{} canvas bounds",
            ctx.audit.overflow_count, width, height
        ));
    }
    if ctx.audit.clipped_text_count > 0 {
        ctx.audit.warnings.push(format!(
            "{} text block(s) were truncated to max_lines",
            ctx.audit.clipped_text_count
        ));
    }
    if ctx.audit.min_contrast_ratio > 0.0 && ctx.audit.min_contrast_ratio < 3.0 {
        ctx.audit.warnings.push(format!(
            "low text contrast ratio detected ({:.2}:1 < 3.0:1)",
            ctx.audit.min_contrast_ratio
        ));
    }
    ctx.audit.draw_command_count = ctx.commands.len();

    Ok(ResolvedScene {
        width,
        height,
        title: spec.title.clone(),
        theme_id: theme.id,
        commands: ctx.commands,
        audit: ctx.audit,
    })
}

fn emit_background(ctx: &mut LayoutCtx<'_>, bg: Option<&BackgroundSpec>) {
    let w = ctx.canvas_w;
    let h = ctx.canvas_h;
    match bg {
        None => {
            ctx.commands.push(DrawCmd::FillRect {
                x: 0.0,
                y: 0.0,
                w,
                h,
                radius: 0.0,
                paint: ResolvedPaint::Solid(Rgba8::from_rgb(ctx.theme.page_bg)),
                opacity: 1.0,
                rotation_deg: 0.0,
            });
        }
        Some(BackgroundSpec::Solid { color }) => {
            let c = Rgba8::resolve(color, ctx.theme).unwrap_or_else(|| Rgba8::from_rgb(ctx.theme.page_bg));
            ctx.commands.push(DrawCmd::FillRect {
                x: 0.0,
                y: 0.0,
                w,
                h,
                radius: 0.0,
                paint: ResolvedPaint::Solid(c),
                opacity: 1.0,
                rotation_deg: 0.0,
            });
        }
        Some(BackgroundSpec::LinearGradient { angle_deg, stops }) => {
            let resolved = resolve_stops(stops, ctx.theme);
            let paint = if resolved.is_empty() {
                ResolvedPaint::Solid(Rgba8::from_rgb(ctx.theme.page_bg))
            } else {
                let (x0, y0, x1, y1) = gradient_line_for_angle(0.0, 0.0, w, h, *angle_deg);
                ResolvedPaint::LinearGradient {
                    x0,
                    y0,
                    x1,
                    y1,
                    stops: resolved,
                }
            };
            ctx.commands.push(DrawCmd::FillRect {
                x: 0.0,
                y: 0.0,
                w,
                h,
                radius: 0.0,
                paint,
                opacity: 1.0,
                rotation_deg: 0.0,
            });
        }
        Some(BackgroundSpec::RadialGradient { cx, cy, radius, stops }) => {
            let resolved = resolve_stops(stops, ctx.theme);
            let paint = if resolved.is_empty() {
                ResolvedPaint::Solid(Rgba8::from_rgb(ctx.theme.page_bg))
            } else {
                ResolvedPaint::RadialGradient {
                    cx: w * cx.clamp(0.0, 1.0),
                    cy: h * cy.clamp(0.0, 1.0),
                    r: w.max(h) * radius.clamp(0.05, 2.0),
                    stops: resolved,
                }
            };
            ctx.commands.push(DrawCmd::FillRect {
                x: 0.0,
                y: 0.0,
                w,
                h,
                radius: 0.0,
                paint,
                opacity: 1.0,
                rotation_deg: 0.0,
            });
        }
        Some(BackgroundSpec::DotGrid {
            color,
            dot_color,
            spacing,
            dot_radius,
        }) => {
            let base = Rgba8::resolve(color, ctx.theme).unwrap_or_else(|| Rgba8::from_rgb(ctx.theme.page_bg));
            let dot = Rgba8::resolve(dot_color, ctx.theme)
                .unwrap_or_else(|| Rgba8::from_rgb(ctx.theme.border))
                .with_alpha(120);
            ctx.commands.push(DrawCmd::FillRect {
                x: 0.0,
                y: 0.0,
                w,
                h,
                radius: 0.0,
                paint: ResolvedPaint::Solid(base),
                opacity: 1.0,
                rotation_deg: 0.0,
            });
            let step = spacing.clamp(14.0, 160.0);
            let r = dot_radius.clamp(0.6, 4.0);
            let mut y = step * 0.5;
            while y < h {
                let mut x = step * 0.5;
                while x < w {
                    ctx.commands.push(DrawCmd::Circle {
                        cx: x,
                        cy: y,
                        r,
                        fill: Some(ResolvedPaint::Solid(dot)),
                        stroke: None,
                        opacity: 1.0,
                    });
                    x += step;
                }
                y += step;
            }
        }
        Some(BackgroundSpec::LineGrid {
            color,
            line_color,
            spacing,
        }) => {
            let base = Rgba8::resolve(color, ctx.theme).unwrap_or_else(|| Rgba8::from_rgb(ctx.theme.page_bg));
            let lc = Rgba8::resolve(line_color, ctx.theme)
                .unwrap_or_else(|| Rgba8::from_rgb(ctx.theme.border))
                .with_alpha(85);
            ctx.commands.push(DrawCmd::FillRect {
                x: 0.0,
                y: 0.0,
                w,
                h,
                radius: 0.0,
                paint: ResolvedPaint::Solid(base),
                opacity: 1.0,
                rotation_deg: 0.0,
            });
            let step = spacing.clamp(18.0, 180.0);
            let mut x = step;
            while x < w {
                ctx.commands.push(DrawCmd::Line {
                    x1: x,
                    y1: 0.0,
                    x2: x,
                    y2: h,
                    color: lc,
                    width: 1.0,
                    dashed: false,
                    opacity: 1.0,
                });
                x += step;
            }
            let mut y = step;
            while y < h {
                ctx.commands.push(DrawCmd::Line {
                    x1: 0.0,
                    y1: y,
                    x2: w,
                    y2: y,
                    color: lc,
                    width: 1.0,
                    dashed: false,
                    opacity: 1.0,
                });
                y += step;
            }
        }
    }
}

fn node_box_style(node: &SceneNode) -> Option<&BoxStyle> {
    match node {
        SceneNode::Row { style, .. }
        | SceneNode::Column { style, .. }
        | SceneNode::Grid { style, .. }
        | SceneNode::Stack { style, .. }
        | SceneNode::Card { style, .. }
        | SceneNode::Text { style, .. }
        | SceneNode::Badge { style, .. }
        | SceneNode::StatTile { style, .. }
        | SceneNode::ProgressBar { style, .. }
        | SceneNode::CodeBlock { style, .. }
        | SceneNode::Terminal { style, .. }
        | SceneNode::Rect { style, .. }
        | SceneNode::Chart { style, .. }
        | SceneNode::QrCode { style, .. }
        | SceneNode::SvgEmbed { style, .. }
        | SceneNode::Image { style, .. }
        | SceneNode::AnimatedCounter { style, .. }
        | SceneNode::DeviceMockup { style, .. }
        | SceneNode::SpotlightCallout { style, .. }
        | SceneNode::AudioVisualizer { style, .. }
        | SceneNode::Particles { style, .. }
        | SceneNode::MaskedGroup { style, .. }
        | SceneNode::TransformGroup { style, .. }
        | SceneNode::SplitText { style, .. }
        | SceneNode::Viewport3D { style, .. }
        | SceneNode::MeshGradient { style, .. }
        | SceneNode::Halftone { style, .. }
        | SceneNode::TextOutline { style, .. }
        | SceneNode::AdjustmentLayer { style, .. }
        | SceneNode::TrackMatteGroup { style, .. }
        | SceneNode::PerspectiveCard { style, .. } => Some(style),
        SceneNode::Spacer { .. }
        | SceneNode::Circle { .. }
        | SceneNode::Ellipse { .. }
        | SceneNode::Line { .. }
        | SceneNode::Path { .. }
        | SceneNode::PathBoolean { .. }
        | SceneNode::Repeater { .. }
        | SceneNode::TextOnPath { .. }
        | SceneNode::Star { .. }
        | SceneNode::Polygon { .. }
        | SceneNode::Arc { .. }
        | SceneNode::Spiral { .. }
        | SceneNode::Arrow { .. }
        | SceneNode::VariableStroke { .. }
        | SceneNode::EnvelopeWarp { .. }
        | SceneNode::ShapeBlend { .. } => None,
    }
}

fn node_flex(node: &SceneNode) -> f32 {
    match node {
        SceneNode::Spacer { flex, .. } => flex.unwrap_or(0.0).max(0.0),
        other => node_box_style(other)
            .and_then(|s| s.flex)
            .unwrap_or(0.0)
            .max(0.0),
    }
}

/// Measures a node's intrinsic `(width, height)` inside an available box `(avail_w, avail_h)`.
fn measure_node(ctx: &LayoutCtx<'_>, node: &SceneNode, avail_w: f32, avail_h: f32) -> (f32, f32) {
    match node {
        SceneNode::Spacer { width, height, .. } => (width.unwrap_or(0.0), height.unwrap_or(0.0)),
        SceneNode::Text {
            text,
            size,
            bold,
            italic,
            mono,
            line_height,
            max_lines,
            style,
            ..
        } => {
            let fs = StudioFontStyle::from_flags(*bold, *italic, *mono);
            let pad = style.padding.unwrap_or(0.0);
            let box_w = style.width.unwrap_or(avail_w).max(16.0);
            let inner_w = (box_w - pad * 2.0).max(16.0);
            let lh_mult = line_height.unwrap_or(DEFAULT_LINE_HEIGHT_MULT).clamp(1.0, 3.0);
            let base_sz = size.unwrap_or(DEFAULT_FONT_SIZE_PX).clamp(8.0, 240.0);
            let sz = if style.fit_text {
                ctx.fonts.fit_text_size_px(
                    text,
                    inner_w,
                    style.height.map(|bh| (bh - pad * 2.0).max(12.0)),
                    style.min_font_size.unwrap_or(12.0),
                    base_sz,
                    lh_mult,
                    *max_lines,
                    fs,
                )
            } else {
                base_sz
            };
            let lh = sz * lh_mult;
            let (lines, _) = ctx.fonts.wrap_lines(text, sz, inner_w, fs, *max_lines);
            let max_line_w = lines
                .iter()
                .map(|l| ctx.fonts.measure_width_px(l, sz, fs))
                .fold(0.0_f32, f32::max);
            let natural_w = style.width.unwrap_or_else(|| (max_line_w + pad * 2.0).min(avail_w));
            let natural_h = style
                .height
                .unwrap_or_else(|| (lines.len().max(1) as f32) * lh + pad * 2.0);
            (natural_w, natural_h)
        }
        SceneNode::Badge { text, size, style, .. } => {
            let sz = size.unwrap_or(13.0).clamp(9.0, 48.0);
            let text_w = ctx.fonts.measure_width_px(text, sz, StudioFontStyle::Bold);
            let w = style.width.unwrap_or(text_w + 24.0);
            let h = style.height.unwrap_or(sz + 14.0);
            (w, h)
        }
        SceneNode::StatTile {
            delta,
            sparkline,
            style,
            ..
        } => {
            let w = style.width.unwrap_or(avail_w.min(280.0));
            let base_h = 98.0 + if delta.is_some() { 22.0 } else { 0.0 } + if sparkline.len() >= 2 { 34.0 } else { 0.0 };
            let h = style.height.unwrap_or(base_h);
            (w, h)
        }
        SceneNode::ProgressBar { label, style, .. } => {
            let w = style.width.unwrap_or(avail_w);
            let h = style.height.unwrap_or(if label.is_some() { 38.0 } else { 14.0 });
            (w, h)
        }
        SceneNode::CodeBlock {
            code,
            filename,
            language,
            font_size,
            style,
            ..
        } => {
            let sz = font_size.unwrap_or(14.5).clamp(10.0, 32.0);
            let lh = sz * 1.52;
            let header_h = if filename.is_some() || language.is_some() {
                38.0
            } else {
                0.0
            };
            let line_count = code.lines().count().max(1);
            let w = style.width.unwrap_or(avail_w);
            let h = style
                .height
                .unwrap_or(header_h + 28.0 + (line_count as f32) * lh);
            (w, h)
        }
        SceneNode::Terminal {
            title,
            entries,
            font_size,
            style,
            ..
        } => {
            let sz = font_size.unwrap_or(14.0).clamp(10.0, 28.0);
            let lh = sz * 1.5;
            let header_h = if title.is_some() { 38.0 } else { 32.0 };
            let total_lines: usize = entries
                .iter()
                .map(|e| {
                    1 + e
                        .output
                        .as_deref()
                        .map_or(0, |o| o.lines().count().max(1))
                })
                .sum::<usize>()
                .max(1);
            let w = style.width.unwrap_or(avail_w);
            let h = style
                .height
                .unwrap_or(header_h + 28.0 + (total_lines as f32) * lh);
            (w, h)
        }
        SceneNode::Chart { style, .. } => {
            (style.width.unwrap_or(avail_w), style.height.unwrap_or(280.0))
        }
        SceneNode::QrCode { caption, style, .. } => {
            let s = style.width.or(style.height).unwrap_or(140.0);
            let cap_h = if caption.is_some() { 24.0 } else { 0.0 };
            (s, s + cap_h)
        }
        SceneNode::SvgEmbed { style, .. } | SceneNode::Image { style, .. } => {
            (style.width.unwrap_or(avail_w), style.height.unwrap_or(240.0))
        }
        SceneNode::Rect { style, .. } => {
            (style.width.unwrap_or(avail_w), style.height.unwrap_or(80.0))
        }
        SceneNode::Circle { r, .. } => (r * 2.0, r * 2.0),
        SceneNode::Ellipse { rx, ry, .. } => (rx * 2.0, ry * 2.0),
        SceneNode::Line { x1, y1, x2, y2, .. } => ((x2 - x1).abs(), (y2 - y1).abs()),
        SceneNode::Path { style, .. }
        | SceneNode::PathBoolean { style, .. }
        | SceneNode::Repeater { style, .. }
        | SceneNode::TextOnPath { style, .. } => {
            (style.width.unwrap_or(avail_w), style.height.unwrap_or(160.0))
        }
        SceneNode::AnimatedCounter { label, size, style, .. } => {
            let sz = size.unwrap_or(44.0).clamp(16.0, 140.0);
            let label_h = if label.is_some() { 26.0 } else { 0.0 };
            (
                style.width.unwrap_or(avail_w.min(300.0)),
                style.height.unwrap_or(sz * 1.25 + label_h + 32.0),
            )
        }
        SceneNode::DeviceMockup { frame, style, .. } => {
            let (def_w, def_h) = match frame {
                DeviceFrameKind::IphonePro => (300.0, 580.0),
                DeviceFrameKind::Ipad => (520.0, 380.0),
                DeviceFrameKind::MacosWindow
                | DeviceFrameKind::BrowserFrame
                | DeviceFrameKind::TerminalPro => (avail_w.min(820.0), 420.0),
            };
            (style.width.unwrap_or(def_w), style.height.unwrap_or(def_h))
        }
        SceneNode::SpotlightCallout { style, .. }
        | SceneNode::Particles { style, .. }
        | SceneNode::AdjustmentLayer { style, .. } => {
            (style.width.unwrap_or(avail_w), style.height.unwrap_or(avail_h))
        }
        SceneNode::MaskedGroup { style, children, .. }
        | SceneNode::TrackMatteGroup { style, children, .. }
        | SceneNode::PerspectiveCard { style, children, .. } => {
            let w = style.width.unwrap_or(avail_w);
            let mut max_h = 0.0_f32;
            for ch in children {
                max_h = max_h.max(measure_node(ctx, ch, w, avail_h).1);
            }
            (w, style.height.unwrap_or(max_h.max(avail_h)))
        }
        SceneNode::AudioVisualizer { style, .. } => {
            (style.width.unwrap_or(avail_w.min(480.0)), style.height.unwrap_or(110.0))
        }
        SceneNode::Card {
            eyebrow,
            title,
            subtitle,
            gap,
            style,
            children,
            ..
        } => {
            let pad = style.padding.unwrap_or(24.0);
            let g = gap.unwrap_or(12.0);
            let w = style.width.unwrap_or(avail_w);
            let inner_w = (w - pad * 2.0).max(16.0);
            let mut h = pad * 2.0;
            let mut parts = 0usize;
            if eyebrow.is_some() {
                h += 18.0;
                parts += 1;
            }
            if let Some(t) = title {
                let (lines, _) = ctx
                    .fonts
                    .wrap_lines(t, 22.0, inner_w, StudioFontStyle::Bold, Some(3));
                h += (lines.len().max(1) as f32) * 28.0;
                parts += 1;
            }
            if let Some(sub) = subtitle {
                let (lines, _) = ctx
                    .fonts
                    .wrap_lines(sub, 15.0, inner_w, StudioFontStyle::Regular, Some(4));
                h += (lines.len().max(1) as f32) * 22.0;
                parts += 1;
            }
            for ch in children {
                let (_, ch_h) = measure_node(ctx, ch, inner_w, avail_h);
                h += ch_h;
                parts += 1;
            }
            if parts > 1 {
                h += g * ((parts - 1) as f32);
            }
            (w, style.height.unwrap_or(h))
        }
        SceneNode::Column {
            gap,
            style,
            children,
            ..
        } => {
            let pad = style.padding.unwrap_or(0.0);
            let g = gap.unwrap_or(DEFAULT_GAP_PX);
            let w = style.width.unwrap_or(avail_w);
            let inner_w = (w - pad * 2.0).max(16.0);
            let mut total_h = pad * 2.0;
            let mut max_w = 0.0_f32;
            for (i, ch) in children.iter().enumerate() {
                let (cw, ch_h) = measure_node(ctx, ch, inner_w, avail_h);
                max_w = max_w.max(cw);
                total_h += ch_h;
                if i + 1 < children.len() {
                    total_h += g;
                }
            }
            (
                style.width.unwrap_or_else(|| (max_w + pad * 2.0).min(avail_w)),
                style.height.unwrap_or(total_h),
            )
        }
        SceneNode::Row {
            gap,
            style,
            children,
            ..
        } => {
            let pad = style.padding.unwrap_or(0.0);
            let g = gap.unwrap_or(DEFAULT_GAP_PX);
            let w = style.width.unwrap_or(avail_w);
            let inner_w = (w - pad * 2.0).max(16.0);
            let n = children.len().max(1);
            let each_w = ((inner_w - g * ((n - 1) as f32)) / n as f32).max(16.0);
            let mut sum_w = pad * 2.0;
            let mut max_h = 0.0_f32;
            for (i, ch) in children.iter().enumerate() {
                let (cw, ch_h) = measure_node(ctx, ch, each_w, avail_h);
                sum_w += cw;
                max_h = max_h.max(ch_h);
                if i + 1 < children.len() {
                    sum_w += g;
                }
            }
            (
                style.width.unwrap_or_else(|| sum_w.min(avail_w)),
                style.height.unwrap_or(max_h + pad * 2.0),
            )
        }
        SceneNode::Grid {
            columns,
            gap,
            style,
            children,
            ..
        } => {
            let cols = (*columns).clamp(1, 12);
            let pad = style.padding.unwrap_or(0.0);
            let g = gap.unwrap_or(DEFAULT_GAP_PX);
            let w = style.width.unwrap_or(avail_w);
            let inner_w = (w - pad * 2.0).max(16.0);
            let cell_w = ((inner_w - g * ((cols - 1) as f32)) / cols as f32).max(16.0);
            let mut total_h = pad * 2.0;
            let rows = children.chunks(cols).collect::<Vec<_>>();
            for (r_idx, row_slice) in rows.iter().enumerate() {
                let row_h = row_slice
                    .iter()
                    .map(|ch| measure_node(ctx, ch, cell_w, avail_h).1)
                    .fold(0.0_f32, f32::max);
                total_h += row_h;
                if r_idx + 1 < rows.len() {
                    total_h += g;
                }
            }
            (w, style.height.unwrap_or(total_h))
        }
        SceneNode::Stack { style, children } => {
            let w = style.width.unwrap_or(avail_w);
            let has_inset_child = children
                .iter()
                .any(|ch| node_box_style(ch).is_some_and(BoxStyle::has_inset));
            let mut flow_h = 0.0_f32;
            let mut any_h = 0.0_f32;
            for ch in children {
                let (_, ch_h) = measure_node(ctx, ch, w, avail_h);
                any_h = any_h.max(ch_h);
                if !node_box_style(ch).is_some_and(BoxStyle::has_inset) {
                    flow_h = flow_h.max(ch_h);
                }
            }
            let h = style.height.unwrap_or_else(|| {
                if has_inset_child && flow_h > 0.0 {
                    flow_h
                } else {
                    any_h.max(avail_h)
                }
            });
            (w, h)
        }
        SceneNode::TransformGroup { style, children } => {
            let w = style.width.unwrap_or(avail_w);
            let mut max_h = 0.0_f32;
            for ch in children {
                max_h = max_h.max(measure_node(ctx, ch, w, avail_h).1);
            }
            (w, style.height.unwrap_or(max_h.max(avail_h)))
        }
        SceneNode::SplitText {
            text,
            size,
            bold,
            italic,
            mono,
            style,
            ..
        } => {
            let fs = StudioFontStyle::from_flags(*bold, *italic, *mono);
            let sz = size.unwrap_or(36.0).clamp(10.0, 220.0);
            let pad = style.padding.unwrap_or(0.0);
            let box_w = style.width.unwrap_or(avail_w).max(16.0);
            let (lines, _) = ctx
                .fonts
                .wrap_lines(text, sz, (box_w - pad * 2.0).max(16.0), fs, None);
            let lh = sz * 1.25;
            let natural_w = style.width.unwrap_or_else(|| {
                lines
                    .iter()
                    .map(|l| ctx.fonts.measure_width_px(l, sz, fs))
                    .fold(0.0_f32, f32::max)
                    .min(avail_w)
                    + pad * 2.0
            });
            let natural_h = style
                .height
                .unwrap_or_else(|| (lines.len().max(1) as f32) * lh + pad * 2.0);
            (natural_w, natural_h)
        }
        SceneNode::Viewport3D { style, .. } => (
            style.width.unwrap_or(avail_w),
            style.height.unwrap_or(avail_h.min(480.0)),
        ),
        SceneNode::Star { outer_r, style, .. }
        | SceneNode::Arc { outer_r, style, .. }
        | SceneNode::Spiral { outer_r, style, .. } => (
            style.width.unwrap_or(outer_r * 2.0),
            style.height.unwrap_or(outer_r * 2.0),
        ),
        SceneNode::Polygon { radius, style, .. } => (
            style.width.unwrap_or(radius * 2.0),
            style.height.unwrap_or(radius * 2.0),
        ),
        SceneNode::Arrow {
            x1,
            y1,
            x2,
            y2,
            head_width,
            style,
            ..
        } => (
            style.width.unwrap_or((x2 - x1).abs().max(*head_width)),
            style.height.unwrap_or((y2 - y1).abs().max(*head_width)),
        ),
        SceneNode::VariableStroke { style, .. }
        | SceneNode::EnvelopeWarp { style, .. }
        | SceneNode::ShapeBlend { style, .. }
        | SceneNode::MeshGradient { style, .. }
        | SceneNode::Halftone { style, .. } => (
            style.width.unwrap_or(avail_w),
            style.height.unwrap_or(200.0),
        ),
        SceneNode::TextOutline { text, size, style, .. } => {
            let sz = size.unwrap_or(48.0).clamp(8.0, 240.0);
            let tw = ctx.fonts.measure_width_px(text, sz, StudioFontStyle::Bold);
            (
                style.width.unwrap_or(tw.min(avail_w)),
                style.height.unwrap_or(sz * 1.25),
            )
        }
    }
}

fn emit_box_chrome(
    ctx: &mut LayoutCtx<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    style: &BoxStyle,
    default_radius: f32,
    opacity: f32,
) -> Option<Rgba8> {
    let radius = style.radius.unwrap_or(default_radius).max(0.0);
    let rot = 0.0_f32;
    if let Some(sh) = style.shadow {
        let shadow_color = Rgba8::BLACK.with_alpha_f32(sh.alpha * opacity);
        ctx.commands.push(DrawCmd::BlurredShadow {
            x: x + sh.dx,
            y: y + sh.dy,
            w,
            h,
            radius,
            blur: sh.blur.clamp(1.0, 64.0),
            color: shadow_color,
        });
    }
    let mut solid_fill = None;
    if let Some(fill_spec) = &style.fill
        && let Some(paint) = ResolvedPaint::from_spec(fill_spec, (x, y, w, h), ctx.theme)
    {
        if let ResolvedPaint::Solid(c) = paint {
            solid_fill = Some(c);
        }
        ctx.commands.push(DrawCmd::FillRect {
            x,
            y,
            w,
            h,
            radius,
            paint,
            opacity,
            rotation_deg: rot,
        });
    }
    if let Some(stroke_tok) = &style.stroke
        && let Some(stroke_c) = Rgba8::resolve(stroke_tok, ctx.theme)
    {
        let sw = style.stroke_width.unwrap_or(1.25).max(0.5);
        ctx.commands.push(DrawCmd::StrokeRect {
            x,
            y,
            w,
            h,
            radius,
            color: stroke_c,
            width: sw,
            dash: Vec::new(),
            opacity,
            rotation_deg: rot,
        });
    }
    solid_fill
}

fn style_pivot_affine(style: &BoxStyle, px: f32, py: f32) -> Option<[f64; 6]> {
    let base_scale = style.scale.unwrap_or(1.0);
    let sx = f64::from(base_scale * style.scale_x.unwrap_or(1.0));
    let sy = f64::from(base_scale * style.scale_y.unwrap_or(1.0));
    let rot_deg = f64::from(style.rotation_deg.unwrap_or(0.0));
    let kx = f64::from(style.skew_x_deg.unwrap_or(0.0).clamp(-75.0, 75.0))
        .to_radians()
        .tan();
    let ky = f64::from(style.skew_y_deg.unwrap_or(0.0).clamp(-75.0, 75.0))
        .to_radians()
        .tan();

    if (sx - 1.0).abs() < 1e-4
        && (sy - 1.0).abs() < 1e-4
        && rot_deg.abs() < 1e-4
        && kx.abs() < 1e-4
        && ky.abs() < 1e-4
    {
        return None;
    }

    let pxf = f64::from(px);
    let pyf = f64::from(py);
    let skew_mat = Affine::new([1.0, ky, kx, 1.0, 0.0, 0.0]);
    let affine = Affine::translate((pxf, pyf))
        * Affine::rotate(rot_deg.to_radians())
        * skew_mat
        * Affine::scale_non_uniform(sx, sy)
        * Affine::translate((-pxf, -pyf));
    Some(affine.as_coeffs())
}

fn node_transform_affine(node: &SceneNode, x: f32, y: f32, w: f32, h: f32) -> Option<[f64; 6]> {
    let style = match node {
        SceneNode::Row { style, .. }
        | SceneNode::Column { style, .. }
        | SceneNode::Grid { style, .. }
        | SceneNode::Stack { style, .. }
        | SceneNode::Card { style, .. }
        | SceneNode::Text { style, .. }
        | SceneNode::Badge { style, .. }
        | SceneNode::StatTile { style, .. }
        | SceneNode::ProgressBar { style, .. }
        | SceneNode::CodeBlock { style, .. }
        | SceneNode::Terminal { style, .. }
        | SceneNode::Rect { style, .. }
        | SceneNode::Circle { style, .. }
        | SceneNode::Ellipse { style, .. }
        | SceneNode::Line { style, .. }
        | SceneNode::Path { style, .. }
        | SceneNode::PathBoolean { style, .. }
        | SceneNode::Repeater { style, .. }
        | SceneNode::TextOnPath { style, .. }
        | SceneNode::Particles { style, .. }
        | SceneNode::MaskedGroup { style, .. }
        | SceneNode::AnimatedCounter { style, .. }
        | SceneNode::DeviceMockup { style, .. }
        | SceneNode::SpotlightCallout { style, .. }
        | SceneNode::AudioVisualizer { style, .. }
        | SceneNode::Chart { style, .. }
        | SceneNode::QrCode { style, .. }
        | SceneNode::SvgEmbed { style, .. }
        | SceneNode::Image { style, .. }
        | SceneNode::TransformGroup { style, .. }
        | SceneNode::SplitText { style, .. }
        | SceneNode::Viewport3D { style, .. }
        | SceneNode::Star { style, .. }
        | SceneNode::Polygon { style, .. }
        | SceneNode::Arc { style, .. }
        | SceneNode::Spiral { style, .. }
        | SceneNode::Arrow { style, .. }
        | SceneNode::VariableStroke { style, .. }
        | SceneNode::EnvelopeWarp { style, .. }
        | SceneNode::ShapeBlend { style, .. }
        | SceneNode::TextOutline { style, .. }
        | SceneNode::MeshGradient { style, .. }
        | SceneNode::Halftone { style, .. }
        | SceneNode::AdjustmentLayer { style, .. }
        | SceneNode::TrackMatteGroup { style, .. }
        | SceneNode::PerspectiveCard { style, .. } => style,
        SceneNode::Spacer { .. } => return None,
    };

    let ax = style.anchor_x.unwrap_or(0.5);
    let ay = style.anchor_y.unwrap_or(0.5);
    let (px, py) = match node {
        SceneNode::Circle { cx, cy, r, .. } => (cx - r + r * 2.0 * ax, cy - r + r * 2.0 * ay),
        SceneNode::Ellipse { cx, cy, rx, ry, .. } => {
            (cx - rx + rx * 2.0 * ax, cy - ry + ry * 2.0 * ay)
        }
        SceneNode::Line { x1, y1, x2, y2, .. } => (x1 + (x2 - x1) * ax, y1 + (y2 - y1) * ay),
        SceneNode::Path { d, .. } if style.width.is_none() && style.height.is_none() => {
            let bbox = vello_cpu::kurbo::Shape::bounding_box(&parse_svg_path_d(d));
            if bbox.width() > 0.1 || bbox.height() > 0.1 {
                let ox = style.x.unwrap_or(0.0);
                let oy = style.y.unwrap_or(0.0);
                (
                    ox + (bbox.x0 as f32) + (bbox.width() as f32) * ax,
                    oy + (bbox.y0 as f32) + (bbox.height() as f32) * ay,
                )
            } else {
                let bx = style.x.unwrap_or(x);
                let by = style.y.unwrap_or(y);
                (bx + w * ax, by + h * ay)
            }
        }
        SceneNode::TransformGroup { .. } if style.width.is_none() && style.height.is_none() => {
            if let (Some(bx), Some(by)) = (style.x, style.y) {
                (bx, by)
            } else {
                (x + w * ax, y + h * ay)
            }
        }
        _ => {
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            (bx + bw * ax, by + bh * ay)
        }
    };
    style_pivot_affine(style, px, py)
}

#[allow(clippy::too_many_arguments)]
fn layout_node(
    ctx: &mut LayoutCtx<'_>,
    node: &SceneNode,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    parent_bg: Rgba8,
    parent_opacity: f32,
    depth: usize,
) -> ZStudioResult<()> {
    let pushed_tf = if let Some(affine) = node_transform_affine(node, x, y, w, h) {
        ctx.commands.push(DrawCmd::PushTransform { affine });
        true
    } else {
        false
    };
    let (pushed_layer, inner_opacity) = if !matches!(node, SceneNode::AdjustmentLayer { .. })
        && let Some(st) = node_style_opt(node)
    {
        let bm = st.blend_mode.unwrap_or(BlendMode::Normal);
        let filter = st.filter.as_ref().map(|f| resolve_filter_color(f, ctx.theme));
        if bm != BlendMode::Normal || filter.is_some() {
            ctx.commands.push(DrawCmd::PushLayer {
                blend_mode: bm,
                opacity: parent_opacity,
                filter,
                mask_path: None,
                mask_luminance: false,
            });
            (true, 1.0)
        } else {
            (false, parent_opacity)
        }
    } else {
        (false, parent_opacity)
    };
    let res = layout_node_inner(ctx, node, x, y, w, h, parent_bg, inner_opacity, depth);
    if pushed_layer {
        ctx.commands.push(DrawCmd::PopLayer);
    }
    if pushed_tf {
        ctx.commands.push(DrawCmd::PopTransform);
    }
    res
}

fn node_style_opt(node: &SceneNode) -> Option<&BoxStyle> {
    match node {
        SceneNode::Row { style, .. }
        | SceneNode::Column { style, .. }
        | SceneNode::Grid { style, .. }
        | SceneNode::Stack { style, .. }
        | SceneNode::Card { style, .. }
        | SceneNode::Text { style, .. }
        | SceneNode::Badge { style, .. }
        | SceneNode::StatTile { style, .. }
        | SceneNode::ProgressBar { style, .. }
        | SceneNode::CodeBlock { style, .. }
        | SceneNode::Terminal { style, .. }
        | SceneNode::Rect { style, .. }
        | SceneNode::Circle { style, .. }
        | SceneNode::Ellipse { style, .. }
        | SceneNode::Line { style, .. }
        | SceneNode::Path { style, .. }
        | SceneNode::PathBoolean { style, .. }
        | SceneNode::Repeater { style, .. }
        | SceneNode::TextOnPath { style, .. }
        | SceneNode::Particles { style, .. }
        | SceneNode::MaskedGroup { style, .. }
        | SceneNode::AnimatedCounter { style, .. }
        | SceneNode::DeviceMockup { style, .. }
        | SceneNode::SpotlightCallout { style, .. }
        | SceneNode::AudioVisualizer { style, .. }
        | SceneNode::Chart { style, .. }
        | SceneNode::QrCode { style, .. }
        | SceneNode::SvgEmbed { style, .. }
        | SceneNode::Image { style, .. }
        | SceneNode::TransformGroup { style, .. }
        | SceneNode::SplitText { style, .. }
        | SceneNode::Viewport3D { style, .. }
        | SceneNode::Star { style, .. }
        | SceneNode::Polygon { style, .. }
        | SceneNode::Arc { style, .. }
        | SceneNode::Spiral { style, .. }
        | SceneNode::Arrow { style, .. }
        | SceneNode::VariableStroke { style, .. }
        | SceneNode::EnvelopeWarp { style, .. }
        | SceneNode::ShapeBlend { style, .. }
        | SceneNode::TextOutline { style, .. }
        | SceneNode::MeshGradient { style, .. }
        | SceneNode::Halftone { style, .. }
        | SceneNode::AdjustmentLayer { style, .. }
        | SceneNode::TrackMatteGroup { style, .. }
        | SceneNode::PerspectiveCard { style, .. } => Some(style),
        SceneNode::Spacer { .. } => None,
    }
}

fn resolve_filter_color(spec: &VectorFilterSpec, theme: &DocumentTheme) -> VectorFilterSpec {
    match spec {
        VectorFilterSpec::DropShadow {
            dx,
            dy,
            std_dev,
            color,
        } => {
            let c = Rgba8::resolve(color, theme).unwrap_or(Rgba8::new(0, 0, 0, 140));
            VectorFilterSpec::DropShadow {
                dx: *dx,
                dy: *dy,
                std_dev: *std_dev,
                color: format!("#{:02x}{:02x}{:02x}{:02x}", c.r, c.g, c.b, c.a),
            }
        }
        other => other.clone(),
    }
}

fn emit_styled_vector_path(
    ctx: &mut LayoutCtx<'_>,
    path: BezPath,
    rect: (f32, f32, f32, f32),
    style: &BoxStyle,
    default_fill: Option<ResolvedPaint>,
    dashed: bool,
    opacity: f32,
) {
    let fill = style
        .fill
        .as_ref()
        .and_then(|s| ResolvedPaint::from_spec(s, rect, ctx.theme))
        .or(default_fill);
    let stroke_paint = style
        .stroke_paint
        .as_ref()
        .and_then(|s| ResolvedPaint::from_spec(s, rect, ctx.theme))
        .or_else(|| {
            style
                .stroke
                .as_deref()
                .and_then(|s| Rgba8::resolve(s, ctx.theme))
                .map(ResolvedPaint::Solid)
        });
    let dash = style
        .stroke_dash
        .clone()
        .unwrap_or_else(|| if dashed { vec![6.0, 5.0] } else { Vec::new() });
    let use_styled = style.stroke_paint.is_some()
        || style.stroke_cap.is_some()
        || style.stroke_join.is_some()
        || style.fill_rule.is_some()
        || style.stroke_dash.is_some();

    if use_styled {
        ctx.commands.push(DrawCmd::StyledPath {
            path,
            fill,
            fill_rule: style.fill_rule.unwrap_or(VectorFillRule::NonZero),
            stroke_paint,
            stroke_width: style.stroke_width.unwrap_or(2.0).max(0.5),
            stroke_cap: style.stroke_cap.unwrap_or(StrokeCap::Round),
            stroke_join: style.stroke_join.unwrap_or(StrokeJoin::Round),
            dash,
            opacity,
        });
    } else {
        let simple_stroke = match stroke_paint {
            Some(ResolvedPaint::Solid(c)) => {
                Some((c, style.stroke_width.unwrap_or(2.0).max(0.5), dashed))
            }
            _ => None,
        };
        ctx.commands.push(DrawCmd::Path {
            path,
            fill,
            stroke: simple_stroke,
            opacity,
        });
    }
}

#[allow(clippy::too_many_arguments)]
fn layout_node_inner(
    ctx: &mut LayoutCtx<'_>,
    node: &SceneNode,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    parent_bg: Rgba8,
    parent_opacity: f32,
    depth: usize,
) -> ZStudioResult<()> {
    ctx.visit_node(depth)?;
    match node {
        SceneNode::Spacer { .. } => Ok(()),
        SceneNode::Row {
            gap,
            align,
            justify,
            style,
            children,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let local_bg = emit_box_chrome(ctx, bx, by, bw, bh, style, 0.0, op).unwrap_or(parent_bg);
            if children.is_empty() {
                return Ok(());
            }
            let pad = style.padding.unwrap_or(0.0);
            let g = gap.unwrap_or(DEFAULT_GAP_PX);
            let inner_x = bx + pad;
            let inner_y = by + pad;
            let inner_w = (bw - pad * 2.0).max(1.0);
            let inner_h = (bh - pad * 2.0).max(1.0);
            let total_gaps = g * (children.len().saturating_sub(1) as f32);

            let flex_sum: f32 = children.iter().map(node_flex).sum();
            let mut fixed_w = 0.0_f32;
            let mut intrinsic: Vec<(f32, f32)> = Vec::with_capacity(children.len());
            let approx_slot = ((inner_w - total_gaps) / children.len() as f32).max(16.0);
            for ch in children {
                let m = measure_node(ctx, ch, approx_slot, inner_h);
                if node_flex(ch) <= 0.0 {
                    fixed_w += m.0;
                }
                intrinsic.push(m);
            }
            let rem_w = (inner_w - total_gaps - fixed_w).max(0.0);
            let widths: Vec<f32> = children
                .iter()
                .enumerate()
                .map(|(i, ch)| {
                    let f = node_flex(ch);
                    if f > 0.0 && flex_sum > 0.0 {
                        rem_w * (f / flex_sum)
                    } else {
                        intrinsic[i].0
                    }
                })
                .collect();
            let used_w: f32 = widths.iter().sum::<f32>() + total_gaps;
            let extra = (inner_w - used_w).max(0.0);
            let (mut cursor_x, dynamic_gap) = match justify {
                FlexJustify::Start => (inner_x, g),
                FlexJustify::Center => (inner_x + extra * 0.5, g),
                FlexJustify::End => (inner_x + extra, g),
                FlexJustify::Between if children.len() > 1 => {
                    (inner_x, g + extra / ((children.len() - 1) as f32))
                }
                FlexJustify::Around => {
                    let step = extra / (children.len() as f32);
                    (inner_x + step * 0.5, g + step)
                }
                _ => (inner_x, g),
            };
            for (i, ch) in children.iter().enumerate() {
                let cw = widths[i].max(1.0);
                let natural_h = measure_node(ctx, ch, cw, inner_h).1.min(inner_h);
                let (cy, ch_h) = match align {
                    FlexAlign::Stretch => (inner_y, inner_h),
                    FlexAlign::Start => (inner_y, natural_h),
                    FlexAlign::Center => (inner_y + (inner_h - natural_h) * 0.5, natural_h),
                    FlexAlign::End => (inner_y + inner_h - natural_h, natural_h),
                };
                layout_node(ctx, ch, cursor_x, cy, cw, ch_h, local_bg, op, depth + 1)?;
                cursor_x += cw + dynamic_gap;
            }
            Ok(())
        }
        SceneNode::Column {
            gap,
            align,
            justify,
            style,
            children,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let local_bg = emit_box_chrome(ctx, bx, by, bw, bh, style, 0.0, op).unwrap_or(parent_bg);
            if children.is_empty() {
                return Ok(());
            }
            let pad = style.padding.unwrap_or(0.0);
            let g = gap.unwrap_or(DEFAULT_GAP_PX);
            let inner_x = bx + pad;
            let inner_y = by + pad;
            let inner_w = (bw - pad * 2.0).max(1.0);
            let inner_h = (bh - pad * 2.0).max(1.0);
            let total_gaps = g * (children.len().saturating_sub(1) as f32);

            let flex_sum: f32 = children.iter().map(node_flex).sum();
            let mut fixed_h = 0.0_f32;
            let mut intrinsic: Vec<(f32, f32)> = Vec::with_capacity(children.len());
            for ch in children {
                let m = measure_node(ctx, ch, inner_w, inner_h);
                if node_flex(ch) <= 0.0 {
                    fixed_h += m.1;
                }
                intrinsic.push(m);
            }
            let rem_h = (inner_h - total_gaps - fixed_h).max(0.0);
            let heights: Vec<f32> = children
                .iter()
                .enumerate()
                .map(|(i, ch)| {
                    let f = node_flex(ch);
                    if f > 0.0 && flex_sum > 0.0 {
                        rem_h * (f / flex_sum)
                    } else {
                        intrinsic[i].1
                    }
                })
                .collect();
            let used_h: f32 = heights.iter().sum::<f32>() + total_gaps;
            let extra = (inner_h - used_h).max(0.0);
            let (mut cursor_y, dynamic_gap) = match justify {
                FlexJustify::Start => (inner_y, g),
                FlexJustify::Center => (inner_y + extra * 0.5, g),
                FlexJustify::End => (inner_y + extra, g),
                FlexJustify::Between if children.len() > 1 => {
                    (inner_y, g + extra / ((children.len() - 1) as f32))
                }
                FlexJustify::Around => {
                    let step = extra / (children.len() as f32);
                    (inner_y + step * 0.5, g + step)
                }
                _ => (inner_y, g),
            };
            for (i, ch) in children.iter().enumerate() {
                let ch_h = heights[i].max(1.0);
                let nat_w = intrinsic[i].0.min(inner_w);
                let (cx, cw) = match align {
                    FlexAlign::Stretch => (inner_x, inner_w),
                    FlexAlign::Start => (inner_x, nat_w),
                    FlexAlign::Center => (inner_x + (inner_w - nat_w) * 0.5, nat_w),
                    FlexAlign::End => (inner_x + inner_w - nat_w, nat_w),
                };
                layout_node(ctx, ch, cx, cursor_y, cw, ch_h, local_bg, op, depth + 1)?;
                cursor_y += ch_h + dynamic_gap;
            }
            Ok(())
        }
        SceneNode::Grid {
            columns,
            gap,
            style,
            children,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let local_bg = emit_box_chrome(ctx, bx, by, bw, bh, style, 0.0, op).unwrap_or(parent_bg);
            if children.is_empty() {
                return Ok(());
            }
            let cols = (*columns).clamp(1, 12);
            let pad = style.padding.unwrap_or(0.0);
            let g = gap.unwrap_or(DEFAULT_GAP_PX);
            let inner_x = bx + pad;
            let inner_y = by + pad;
            let inner_w = (bw - pad * 2.0).max(1.0);
            let inner_h = (bh - pad * 2.0).max(1.0);
            let cell_w = ((inner_w - g * ((cols - 1) as f32)) / cols as f32).max(16.0);
            let row_slices: Vec<&[SceneNode]> = children.chunks(cols).collect();
            let row_count = row_slices.len().max(1);
            let mut row_heights: Vec<f32> = row_slices
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|ch| measure_node(ctx, ch, cell_w, inner_h).1)
                        .fold(0.0_f32, f32::max)
                })
                .collect();
            let sum_rows: f32 =
                row_heights.iter().sum::<f32>() + g * (row_count.saturating_sub(1) as f32);
            if sum_rows < inner_h && style.flex.unwrap_or(0.0) > 0.0 {
                let extra = (inner_h - sum_rows) / row_count as f32;
                for rh in &mut row_heights {
                    *rh += extra;
                }
            }
            let mut cy = inner_y;
            for (r_idx, row) in row_slices.iter().enumerate() {
                let rh = row_heights[r_idx].max(16.0);
                for (c_idx, ch) in row.iter().enumerate() {
                    let cx = inner_x + (c_idx as f32) * (cell_w + g);
                    layout_node(ctx, ch, cx, cy, cell_w, rh, local_bg, op, depth + 1)?;
                }
                cy += rh + g;
            }
            Ok(())
        }
        SceneNode::Stack { style, children } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let local_bg = emit_box_chrome(ctx, bx, by, bw, bh, style, 0.0, op).unwrap_or(parent_bg);
            for ch in children {
                if let Some(cs) = node_box_style(ch)
                    && cs.has_inset()
                {
                    let avail_cw = (bw
                        - cs.inset_left.unwrap_or(0.0)
                        - cs.inset_right.unwrap_or(0.0))
                    .max(16.0);
                    let avail_ch = (bh
                        - cs.inset_top.unwrap_or(0.0)
                        - cs.inset_bottom.unwrap_or(0.0))
                    .max(16.0);
                    let (mw, mh) = measure_node(ctx, ch, avail_cw, avail_ch);
                    let cw = cs.width.unwrap_or_else(|| {
                        if cs.inset_left.is_some() && cs.inset_right.is_some() {
                            avail_cw
                        } else {
                            mw.min(avail_cw)
                        }
                    });
                    let ch_h = cs.height.unwrap_or_else(|| {
                        if cs.inset_top.is_some() && cs.inset_bottom.is_some() {
                            avail_ch
                        } else {
                            mh.min(avail_ch)
                        }
                    });
                    let cx = match (cs.inset_left, cs.inset_right) {
                        (Some(l), _) => bx + l,
                        (None, Some(r)) => bx + bw - r - cw,
                        (None, None) => bx,
                    };
                    let cy = match (cs.inset_top, cs.inset_bottom) {
                        (Some(t), _) => by + t,
                        (None, Some(b)) => by + bh - b - ch_h,
                        (None, None) => by,
                    };
                    layout_node(ctx, ch, cx, cy, cw, ch_h, local_bg, op, depth + 1)?;
                } else {
                    layout_node(ctx, ch, bx, by, bw, bh, local_bg, op, depth + 1)?;
                }
            }
            Ok(())
        }
        SceneNode::Card {
            eyebrow,
            title,
            subtitle,
            accent_bar,
            gap,
            style,
            children,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let radius = style.radius.unwrap_or(DEFAULT_CARD_RADIUS_PX);
            let pad = style.padding.unwrap_or(24.0);
            let g = gap.unwrap_or(12.0);
            let mut eff_style = style.clone();
            if eff_style.fill.is_none() {
                eff_style.fill = Some(PaintSpec::Color("surface".into()));
            }
            if eff_style.stroke.is_none() {
                eff_style.stroke = Some("border".into());
            }
            if eff_style.shadow.is_none() {
                eff_style.shadow = Some(ShadowSpec {
                    dx: 0.0,
                    dy: 10.0,
                    blur: 22.0,
                    alpha: 0.28,
                });
            }
            let local_bg =
                emit_box_chrome(ctx, bx, by, bw, bh, &eff_style, radius, op).unwrap_or(parent_bg);
            if *accent_bar {
                ctx.commands.push(DrawCmd::FillRect {
                    x: bx + 1.0,
                    y: by + 1.0,
                    w: (bw - 2.0).max(1.0),
                    h: 4.0,
                    radius: 2.0,
                    paint: ResolvedPaint::Solid(Rgba8::from_rgb(ctx.theme.accent)),
                    opacity: op,
                    rotation_deg: 0.0,
                });
            }
            let inner_x = bx + pad;
            let inner_w = (bw - pad * 2.0).max(16.0);
            let mut cy = by + pad + if *accent_bar { 6.0 } else { 0.0 };

            if let Some(eb) = eyebrow {
                let c = Rgba8::from_rgb(ctx.theme.accent);
                ctx.record_contrast(c, local_bg);
                ctx.commands.push(DrawCmd::TextLine {
                    text: eb.to_uppercase(),
                    x: inner_x,
                    baseline_y: cy + 12.0,
                    size_px: 11.5,
                    style: StudioFontStyle::Bold,
                    color: c,
                    letter_spacing: 1.2,
                    opacity: op,
                });
                cy += 18.0 + g;
            }
            if let Some(t) = title {
                let c = Rgba8::from_rgb(ctx.theme.ink_primary);
                ctx.record_contrast(c, local_bg);
                let (lines, trunc) =
                    ctx.fonts
                        .wrap_lines(t, 22.0, inner_w, StudioFontStyle::Bold, Some(3));
                if trunc {
                    ctx.audit.clipped_text_count += 1;
                }
                for line in lines {
                    ctx.commands.push(DrawCmd::TextLine {
                        text: line,
                        x: inner_x,
                        baseline_y: cy + 20.0,
                        size_px: 22.0,
                        style: StudioFontStyle::Bold,
                        color: c,
                        letter_spacing: 0.0,
                        opacity: op,
                    });
                    cy += 28.0;
                }
                cy += g;
            }
            if let Some(sub) = subtitle {
                let c = Rgba8::from_rgb(ctx.theme.ink_muted);
                ctx.record_contrast(c, local_bg);
                let (lines, trunc) =
                    ctx.fonts
                        .wrap_lines(sub, 15.0, inner_w, StudioFontStyle::Regular, Some(4));
                if trunc {
                    ctx.audit.clipped_text_count += 1;
                }
                for line in lines {
                    ctx.commands.push(DrawCmd::TextLine {
                        text: line,
                        x: inner_x,
                        baseline_y: cy + 14.0,
                        size_px: 15.0,
                        style: StudioFontStyle::Regular,
                        color: c,
                        letter_spacing: 0.0,
                        opacity: op,
                    });
                    cy += 22.0;
                }
                cy += g;
            }
            let rem_h = (by + bh - pad - cy).max(16.0);
            if !children.is_empty() {
                let col_wrapper = SceneNode::Column {
                    gap: Some(g),
                    align: FlexAlign::Stretch,
                    justify: FlexJustify::Start,
                    style: BoxStyle::default(),
                    children: children.clone(),
                };
                layout_node(ctx, &col_wrapper, inner_x, cy, inner_w, rem_h, local_bg, op, depth + 1)?;
            }
            ctx.record_bounds_check(bx, by, bw, bh);
            Ok(())
        }
        SceneNode::Text {
            text,
            size,
            bold,
            italic,
            mono,
            color,
            align,
            line_height,
            max_lines,
            letter_spacing,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let local_bg = emit_box_chrome(ctx, bx, by, bw, bh, style, 0.0, op).unwrap_or(parent_bg);
            let pad = style.padding.unwrap_or(0.0);
            let inner_w = (bw - pad * 2.0).max(16.0);
            let lh_mult = line_height.unwrap_or(DEFAULT_LINE_HEIGHT_MULT).clamp(1.0, 3.0);
            let ls = letter_spacing.unwrap_or(0.0);
            let fs = StudioFontStyle::from_flags(*bold, *italic, *mono);
            let base_sz = size.unwrap_or(DEFAULT_FONT_SIZE_PX).clamp(8.0, 240.0);
            let sz = if style.fit_text {
                ctx.fonts.fit_text_size_px(
                    text,
                    inner_w,
                    Some((bh - pad * 2.0).max(12.0)),
                    style.min_font_size.unwrap_or(12.0),
                    base_sz,
                    lh_mult,
                    *max_lines,
                    fs,
                )
            } else {
                base_sz
            };
            let lh = sz * lh_mult;
            let col = color
                .as_deref()
                .and_then(|t| Rgba8::resolve(t, ctx.theme))
                .unwrap_or_else(|| Rgba8::from_rgb(ctx.theme.ink_primary));
            ctx.record_contrast(col, local_bg);

            let (lines, trunc) = ctx.fonts.wrap_lines(text, sz, inner_w, fs, *max_lines);
            if trunc {
                ctx.audit.clipped_text_count += 1;
            }
            let ascent = sz * 0.82;
            for (idx, line) in lines.into_iter().enumerate() {
                let lw = ctx.fonts.measure_width_px(&line, sz, fs)
                    + ls * (line.chars().count().saturating_sub(1) as f32);
                let tx = match align {
                    TextAlign::Left => bx + pad,
                    TextAlign::Center => bx + pad + ((inner_w - lw) * 0.5).max(0.0),
                    TextAlign::Right => bx + pad + (inner_w - lw).max(0.0),
                };
                let baseline_y = by + pad + ascent + (idx as f32) * lh;
                ctx.commands.push(DrawCmd::TextLine {
                    text: line,
                    x: tx,
                    baseline_y,
                    size_px: sz,
                    style: fs,
                    color: col,
                    letter_spacing: ls,
                    opacity: op,
                });
            }
            ctx.record_bounds_check(bx, by, bw, bh);
            Ok(())
        }
        SceneNode::Badge {
            text,
            accent,
            size,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let sz = size.unwrap_or(13.0).clamp(9.0, 48.0);
            let tw = ctx.fonts.measure_width_px(text, sz, StudioFontStyle::Bold);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(tw + 24.0);
            let bh = style.height.unwrap_or(sz + 14.0);
            let fill_c = if *accent {
                Rgba8::from_rgb(ctx.theme.accent).with_alpha(44)
            } else {
                Rgba8::from_rgb(ctx.theme.surface)
            };
            let stroke_c = if *accent {
                Rgba8::from_rgb(ctx.theme.accent).with_alpha(150)
            } else {
                Rgba8::from_rgb(ctx.theme.border)
            };
            let text_c = if *accent {
                Rgba8::from_rgb(ctx.theme.accent)
            } else {
                Rgba8::from_rgb(ctx.theme.ink_primary)
            };
            ctx.commands.push(DrawCmd::FillRect {
                x: bx,
                y: by,
                w: bw,
                h: bh,
                radius: bh * 0.5,
                paint: ResolvedPaint::Solid(fill_c),
                opacity: op,
                rotation_deg: 0.0,
            });
            ctx.commands.push(DrawCmd::StrokeRect {
                x: bx,
                y: by,
                w: bw,
                h: bh,
                radius: bh * 0.5,
                color: stroke_c,
                width: 1.0,
                dash: Vec::new(),
                opacity: op,
                rotation_deg: 0.0,
            });
            ctx.commands.push(DrawCmd::TextLine {
                text: text.clone(),
                x: bx + (bw - tw) * 0.5,
                baseline_y: by + bh * 0.5 + sz * 0.34,
                size_px: sz,
                style: StudioFontStyle::Bold,
                color: text_c,
                letter_spacing: 0.3,
                opacity: op,
            });
            ctx.record_bounds_check(bx, by, bw, bh);
            Ok(())
        }
        SceneNode::StatTile {
            label,
            value,
            delta,
            accent,
            sparkline,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let mut eff = style.clone();
            if eff.fill.is_none() {
                eff.fill = Some(PaintSpec::Color("surface".into()));
            }
            if eff.stroke.is_none() {
                eff.stroke = Some(if *accent { "accent".into() } else { "border".into() });
            }
            let local_bg = emit_box_chrome(ctx, bx, by, bw, bh, &eff, 14.0, op).unwrap_or(parent_bg);
            let pad = style.padding.unwrap_or(20.0);
            let muted = Rgba8::from_rgb(ctx.theme.ink_muted);
            let fg = if *accent {
                Rgba8::from_rgb(ctx.theme.accent)
            } else {
                Rgba8::from_rgb(ctx.theme.ink_primary)
            };
            ctx.record_contrast(fg, local_bg);

            ctx.commands.push(DrawCmd::TextLine {
                text: label.to_uppercase(),
                x: bx + pad,
                baseline_y: by + pad + 11.0,
                size_px: 11.5,
                style: StudioFontStyle::Bold,
                color: muted,
                letter_spacing: 0.9,
                opacity: op,
            });
            ctx.commands.push(DrawCmd::TextLine {
                text: value.clone(),
                x: bx + pad,
                baseline_y: by + pad + 52.0,
                size_px: 34.0,
                style: StudioFontStyle::Bold,
                color: fg,
                letter_spacing: -0.5,
                opacity: op,
            });
            if let Some(d) = delta {
                ctx.commands.push(DrawCmd::TextLine {
                    text: d.clone(),
                    x: bx + pad,
                    baseline_y: by + pad + 74.0,
                    size_px: 13.0,
                    style: StudioFontStyle::Mono,
                    color: Rgba8::from_rgb(ctx.theme.accent),
                    letter_spacing: 0.0,
                    opacity: op,
                });
            }
            if sparkline.len() >= 2 {
                let sx = bx + pad;
                let sy = by + bh - pad - 24.0;
                let sw = (bw - pad * 2.0).max(24.0);
                let sh = 24.0;
                let lo = sparkline.iter().copied().fold(f64::INFINITY, f64::min);
                let hi = sparkline.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let span = (hi - lo).abs().max(1e-6);
                let mut sp = BezPath::new();
                for (i, &val) in sparkline.iter().enumerate() {
                    let px = sx + sw * (i as f32 / (sparkline.len() - 1) as f32);
                    let py = sy + sh - sh * (((val - lo) / span) as f32);
                    if i == 0 {
                        sp.move_to((f64::from(px), f64::from(py)));
                    } else {
                        sp.line_to((f64::from(px), f64::from(py)));
                    }
                }
                ctx.commands.push(DrawCmd::Path {
                    path: sp,
                    fill: None,
                    stroke: Some((Rgba8::from_rgb(ctx.theme.accent), 2.2, false)),
                    opacity: op,
                });
            }
            ctx.record_bounds_check(bx, by, bw, bh);
            Ok(())
        }
        SceneNode::ProgressBar {
            label,
            value_label,
            progress,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let frac = progress.clamp(0.0, 1.0);
            let mut track_y = by;
            if let Some(lbl) = label {
                ctx.commands.push(DrawCmd::TextLine {
                    text: lbl.clone(),
                    x: bx,
                    baseline_y: by + 13.0,
                    size_px: 13.5,
                    style: StudioFontStyle::Bold,
                    color: Rgba8::from_rgb(ctx.theme.ink_primary),
                    letter_spacing: 0.0,
                    opacity: op,
                });
                let v_str = value_label
                    .clone()
                    .unwrap_or_else(|| format!("{:.0}%", frac * 100.0));
                let vw = ctx.fonts.measure_width_px(&v_str, 13.0, StudioFontStyle::Mono);
                ctx.commands.push(DrawCmd::TextLine {
                    text: v_str,
                    x: bx + (bw - vw).max(0.0),
                    baseline_y: by + 13.0,
                    size_px: 13.0,
                    style: StudioFontStyle::Mono,
                    color: Rgba8::from_rgb(ctx.theme.accent),
                    letter_spacing: 0.0,
                    opacity: op,
                });
                track_y += 22.0;
            }
            let bar_h = 10.0;
            ctx.commands.push(DrawCmd::FillRect {
                x: bx,
                y: track_y,
                w: bw,
                h: bar_h,
                radius: bar_h * 0.5,
                paint: ResolvedPaint::Solid(Rgba8::from_rgb(ctx.theme.border)),
                opacity: op,
                rotation_deg: 0.0,
            });
            if frac > 0.0 {
                ctx.commands.push(DrawCmd::FillRect {
                    x: bx,
                    y: track_y,
                    w: (bw * frac).max(bar_h),
                    h: bar_h,
                    radius: bar_h * 0.5,
                    paint: ResolvedPaint::Solid(Rgba8::from_rgb(ctx.theme.accent)),
                    opacity: op,
                    rotation_deg: 0.0,
                });
            }
            Ok(())
        }
        SceneNode::CodeBlock {
            code,
            language,
            filename,
            line_numbers,
            highlight_lines,
            font_size,
            style,
        } => {
            emit_code_block(
                ctx,
                x,
                y,
                w,
                h,
                code,
                language.as_deref(),
                filename.as_deref(),
                *line_numbers,
                highlight_lines,
                font_size.unwrap_or(14.5),
                style,
                parent_opacity,
            );
            Ok(())
        }
        SceneNode::Terminal {
            title,
            prompt,
            entries,
            font_size,
            style,
        } => {
            emit_terminal_window(
                ctx,
                x,
                y,
                w,
                h,
                title.as_deref(),
                prompt.as_deref().unwrap_or("$"),
                entries,
                font_size.unwrap_or(14.0),
                style,
                parent_opacity,
            );
            Ok(())
        }
        SceneNode::Rect { dash, style } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let radius = style.radius.unwrap_or(0.0);
            let rot = 0.0_f32;
            if let Some(sh) = style.shadow {
                ctx.commands.push(DrawCmd::BlurredShadow {
                    x: bx + sh.dx,
                    y: by + sh.dy,
                    w: bw,
                    h: bh,
                    radius,
                    blur: sh.blur.clamp(1.0, 64.0),
                    color: Rgba8::BLACK.with_alpha_f32(sh.alpha * op),
                });
            }
            if let Some(fill_spec) = &style.fill
                && let Some(paint) = ResolvedPaint::from_spec(fill_spec, (bx, by, bw, bh), ctx.theme)
            {
                ctx.commands.push(DrawCmd::FillRect {
                    x: bx,
                    y: by,
                    w: bw,
                    h: bh,
                    radius,
                    paint,
                    opacity: op,
                    rotation_deg: rot,
                });
            }
            if let Some(stroke_tok) = &style.stroke
                && let Some(sc) = Rgba8::resolve(stroke_tok, ctx.theme)
            {
                ctx.commands.push(DrawCmd::StrokeRect {
                    x: bx,
                    y: by,
                    w: bw,
                    h: bh,
                    radius,
                    color: sc,
                    width: style.stroke_width.unwrap_or(1.5).max(0.5),
                    dash: dash.clone(),
                    opacity: op,
                    rotation_deg: rot,
                });
            }
            Ok(())
        }
        SceneNode::Circle { cx, cy, r, style } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let fill = style
                .fill
                .as_ref()
                .and_then(|s| ResolvedPaint::from_spec(s, (cx - r, cy - r, r * 2.0, r * 2.0), ctx.theme));
            let stroke = style
                .stroke
                .as_deref()
                .and_then(|s| Rgba8::resolve(s, ctx.theme))
                .map(|c| (c, style.stroke_width.unwrap_or(1.5).max(0.5)));
            ctx.commands.push(DrawCmd::Circle {
                cx: *cx,
                cy: *cy,
                r: r.max(0.5),
                fill,
                stroke,
                opacity: op,
            });
            Ok(())
        }
        SceneNode::Ellipse {
            cx,
            cy,
            rx,
            ry,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let fill = style.fill.as_ref().and_then(|s| {
                ResolvedPaint::from_spec(s, (cx - rx, cy - ry, rx * 2.0, ry * 2.0), ctx.theme)
            });
            let stroke = style
                .stroke
                .as_deref()
                .and_then(|s| Rgba8::resolve(s, ctx.theme))
                .map(|c| (c, style.stroke_width.unwrap_or(1.5).max(0.5)));
            ctx.commands.push(DrawCmd::Ellipse {
                cx: *cx,
                cy: *cy,
                rx: rx.max(0.5),
                ry: ry.max(0.5),
                fill,
                stroke,
                opacity: op,
            });
            Ok(())
        }
        SceneNode::Line {
            x1,
            y1,
            x2,
            y2,
            arrow_end,
            arrow_start,
            dashed,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let color = style
                .stroke
                .as_deref()
                .and_then(|s| Rgba8::resolve(s, ctx.theme))
                .unwrap_or_else(|| Rgba8::from_rgb(ctx.theme.border));
            let sw = style.stroke_width.unwrap_or(2.0).max(0.5);
            ctx.commands.push(DrawCmd::Line {
                x1: *x1,
                y1: *y1,
                x2: *x2,
                y2: *y2,
                color,
                width: sw,
                dashed: *dashed,
                opacity: op,
            });
            if *arrow_end {
                emit_arrowhead(&mut ctx.commands, *x1, *y1, *x2, *y2, color, sw, op);
            }
            if *arrow_start {
                emit_arrowhead(&mut ctx.commands, *x2, *y2, *x1, *y1, color, sw, op);
            }
            Ok(())
        }
        SceneNode::Path {
            d,
            morph_to,
            morph_progress,
            trim_start,
            trim_end,
            operators,
            time_sec,
            expand_stroke_px,
            dashed,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let mut parsed = parse_svg_path_d(d);
            if let Some(target_d) = morph_to {
                let target_path = parse_svg_path_d(target_d);
                let mp = f64::from(morph_progress.unwrap_or(0.0).clamp(0.0, 1.0));
                parsed = interpolate_bez_path(&parsed, &target_path, mp, 64);
            }
            if !operators.is_empty() {
                parsed = apply_shape_operators(&parsed, operators, time_sec.unwrap_or(0.0));
            }
            if trim_start.is_some() || trim_end.is_some() {
                parsed = trim_bez_path(
                    &parsed,
                    f64::from(trim_start.unwrap_or(0.0)),
                    f64::from(trim_end.unwrap_or(1.0)),
                );
            }
            if let Some(ew) = expand_stroke_px
                && *ew > 0.1
            {
                let dash64: Vec<f64> = style
                    .stroke_dash
                    .as_ref()
                    .map(|d| d.iter().map(|&v| f64::from(v)).collect())
                    .unwrap_or_else(|| if *dashed { vec![6.0, 5.0] } else { Vec::new() });
                parsed = expand_stroke_to_path(
                    &parsed,
                    f64::from(*ew),
                    style.stroke_cap.unwrap_or(StrokeCap::Round),
                    style.stroke_join.unwrap_or(StrokeJoin::Round),
                    4.0,
                    &dash64,
                );
            }
            emit_styled_vector_path(ctx, parsed, (x, y, w, h), style, None, *dashed, op);
            Ok(())
        }
        SceneNode::PathBoolean {
            op: bool_op,
            paths,
            offset_px,
            simplify_px,
            smooth_tol,
            expand_stroke_px,
            dashed,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let mut combined = boolean_svg_d_list(paths, *bool_op, *offset_px, *simplify_px)?;
            if let Some(tol) = smooth_tol
                && *tol > 1e-3
            {
                combined = refit_bez_path_cubics(&combined, f64::from(*tol), 42.0);
            }
            if let Some(ew) = expand_stroke_px
                && *ew > 0.1
            {
                combined = expand_stroke_to_path(
                    &combined,
                    f64::from(*ew),
                    style.stroke_cap.unwrap_or(StrokeCap::Round),
                    style.stroke_join.unwrap_or(StrokeJoin::Round),
                    4.0,
                    &[],
                );
            }
            emit_styled_vector_path(ctx, combined, (x, y, w, h), style, None, *dashed, op);
            Ok(())
        }
        SceneNode::Repeater {
            mode,
            count,
            cols,
            rows,
            spacing_x,
            spacing_y,
            center_x,
            center_y,
            start_angle_deg,
            sweep_deg,
            rotate_items,
            scale_step,
            opacity_step,
            child,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let pivot_x = center_x.unwrap_or(x + w * 0.5);
            let pivot_y = center_y.unwrap_or(y + h * 0.5);
            let start_idx = ctx.commands.len();
            layout_node(ctx, child, x, y, w, h, parent_bg, 1.0, depth + 1)?;
            let template_cmds = ctx.commands.split_off(start_idx);
            if template_cmds.is_empty() {
                return Ok(());
            }

            let instances = build_repeater_instances(
                *mode,
                (*count).clamp(1, 128),
                *cols,
                *rows,
                style.radius.unwrap_or(0.0),
                spacing_x.unwrap_or(48.0),
                spacing_y.unwrap_or(48.0),
                start_angle_deg.unwrap_or(0.0),
                *sweep_deg,
                *rotate_items,
                scale_step.unwrap_or(0.0),
                opacity_step.unwrap_or(0.0),
            );

            for (dx, dy, rot_deg, sx, sy, inst_op) in instances {
                let final_op = (op * inst_op).clamp(0.0, 1.0);
                if final_op <= 0.001 {
                    continue;
                }
                for tmpl in &template_cmds {
                    ctx.commands.push(transform_draw_cmd(
                        tmpl, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy, final_op,
                    ));
                }
            }
            Ok(())
        }
        SceneNode::TextOnPath {
            text,
            d,
            size,
            bold,
            italic,
            mono,
            color,
            letter_spacing,
            start_offset,
            baseline_shift,
            align,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            if text.is_empty() || op <= 0.001 {
                return Ok(());
            }
            let bp = parse_svg_path_d(d);
            let sampler = PathSampler::from_bez_path(&bp, 0.35);
            if sampler.total_length <= 1.0 {
                return Ok(());
            }
            let sz = size.unwrap_or(DEFAULT_FONT_SIZE_PX).clamp(6.0, 240.0);
            let fs = StudioFontStyle::from_flags(*bold, *italic, *mono);
            let ls = letter_spacing.unwrap_or(0.0);
            let shift = baseline_shift.unwrap_or(0.0);
            let ink = color
                .as_deref()
                .and_then(|c| Rgba8::resolve(c, ctx.theme))
                .unwrap_or_else(|| Rgba8::from_rgb(ctx.theme.ink_primary));

            let chars: Vec<(String, f32)> = text
                .chars()
                .map(|ch| {
                    let s = ch.to_string();
                    let adv = ctx.fonts.measure_width_px(&s, sz, fs).max(sz * 0.25) + ls;
                    (s, adv)
                })
                .collect();
            let total_text_w: f64 = chars.iter().map(|(_, adv)| f64::from(*adv)).sum();

            let mut cursor = if let Some(off) = start_offset {
                f64::from(off.clamp(0.0, 1.0)) * sampler.total_length
            } else {
                match align {
                    TextAlign::Left => 0.0,
                    TextAlign::Center => ((sampler.total_length - total_text_w) * 0.5).max(0.0),
                    TextAlign::Right => (sampler.total_length - total_text_w).max(0.0),
                }
            };

            for (ch_str, adv) in chars {
                let mid_dist = cursor + f64::from(adv) * 0.5;
                if let Some(sample) = sampler.sample_at(mid_dist) {
                    let rad = sample.angle_deg.to_radians();
                    let tx = rad.cos();
                    let ty = rad.sin();
                    // Place glyph origin half-advance behind midpoint along tangent + normal baseline shift
                    let gx = sample.x - tx * (adv * 0.5) + sample.nx * shift;
                    let gy = sample.y - ty * (adv * 0.5) + sample.ny * shift;
                    ctx.commands.push(DrawCmd::RotatedText {
                        text: ch_str,
                        x: gx,
                        baseline_y: gy,
                        size_px: sz,
                        style: fs,
                        color: ink,
                        rotation_deg: sample.angle_deg,
                        opacity: op,
                    });
                }
                cursor += f64::from(adv);
                if cursor > sampler.total_length {
                    break;
                }
            }
            Ok(())
        }
        SceneNode::Particles {
            preset,
            shape,
            count,
            time_sec,
            speed,
            gravity,
            size_scale,
            seed,
            colors,
            glyph,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            emit_particle_commands(
                &mut ctx.commands,
                *preset,
                *shape,
                *count,
                time_sec.unwrap_or(0.5),
                bx,
                by,
                bw,
                bh,
                *speed,
                *gravity,
                *size_scale,
                *seed,
                colors,
                glyph.as_deref(),
                op,
                ctx.theme,
            );
            Ok(())
        }
        SceneNode::MaskedGroup {
            mask_path,
            reveal,
            progress,
            style,
            children,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let clip_path = if let Some(d) = mask_path.as_deref().filter(|s| !s.trim().is_empty()) {
                parse_svg_path_d(d)
            } else {
                build_mask_reveal_path(
                    reveal.unwrap_or_default(),
                    bx,
                    by,
                    bw,
                    bh,
                    progress.unwrap_or(1.0),
                    style.radius.unwrap_or(DEFAULT_CARD_RADIUS_PX),
                )
            };
            ctx.commands.push(DrawCmd::PushClip { path: clip_path });
            for ch in children {
                layout_node(ctx, ch, bx, by, bw, bh, parent_bg, op, depth + 1)?;
            }
            ctx.commands.push(DrawCmd::PopClip);
            Ok(())
        }
        SceneNode::AnimatedCounter {
            from,
            to,
            progress,
            prefix,
            suffix,
            decimals,
            thousands_sep,
            label,
            size,
            accent,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let pad = style.padding.unwrap_or(18.0);
            let r = style.radius.unwrap_or(DEFAULT_CARD_RADIUS_PX);

            let card_bg = if let Some(c) = emit_box_chrome(ctx, bx, by, bw, bh, style, r, op) {
                c
            } else {
                let bg = Rgba8::from_rgb(ctx.theme.surface);
                ctx.commands.push(DrawCmd::FillRect {
                    x: bx,
                    y: by,
                    w: bw,
                    h: bh,
                    radius: r,
                    paint: ResolvedPaint::Solid(bg),
                    opacity: op,
                    rotation_deg: 0.0,
                });
                ctx.commands.push(DrawCmd::StrokeRect {
                    x: bx,
                    y: by,
                    w: bw,
                    h: bh,
                    radius: r,
                    color: if *accent {
                        Rgba8::from_rgb(ctx.theme.accent)
                    } else {
                        Rgba8::from_rgb(ctx.theme.border)
                    },
                    width: if *accent { 1.8 } else { 1.0 },
                    dash: Vec::new(),
                    opacity: op,
                    rotation_deg: 0.0,
                });
                bg
            };

            let p = f64::from(progress.unwrap_or(1.0).clamp(0.0, 1.0));
            let val = from + (to - from) * p;
            let formatted = format_counter_number(
                val,
                decimals.unwrap_or(0),
                *thousands_sep,
                prefix.as_deref().unwrap_or(""),
                suffix.as_deref().unwrap_or(""),
            );
            let inner_w = (bw - pad * 2.0).max(24.0);
            let max_sz = size.unwrap_or(44.0).clamp(16.0, 140.0);
            let sz = ctx.fonts.fit_text_size_px(
                &formatted,
                inner_w,
                None,
                style.min_font_size.unwrap_or(14.0),
                max_sz,
                1.15,
                Some(1),
                StudioFontStyle::Bold,
            );
            let num_col = if *accent {
                Rgba8::from_rgb(ctx.theme.accent)
            } else {
                Rgba8::from_rgb(ctx.theme.ink_primary)
            };
            ctx.record_contrast(num_col, card_bg);

            let mut cursor_y = by + pad;
            if let Some(lbl) = label {
                let muted = Rgba8::from_rgb(ctx.theme.ink_muted);
                ctx.record_contrast(muted, card_bg);
                ctx.commands.push(DrawCmd::TextLine {
                    text: lbl.to_uppercase(),
                    x: bx + pad,
                    baseline_y: cursor_y + 12.0,
                    size_px: 12.0,
                    style: StudioFontStyle::Mono,
                    color: muted,
                    letter_spacing: 0.8,
                    opacity: op,
                });
                cursor_y += 24.0;
            }
            ctx.commands.push(DrawCmd::TextLine {
                text: formatted,
                x: bx + pad,
                baseline_y: cursor_y + sz * 0.88,
                size_px: sz,
                style: StudioFontStyle::Bold,
                color: num_col,
                letter_spacing: -0.5,
                opacity: op,
            });
            ctx.record_bounds_check(bx, by, bw, bh);
            Ok(())
        }
        SceneNode::DeviceMockup {
            frame,
            title,
            url,
            style,
            children,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let surface = Rgba8::from_rgb(ctx.theme.surface);
            let surface_alt = Rgba8::from_rgb(ctx.theme.surface_alt);
            let page_bg = Rgba8::from_rgb(ctx.theme.page_bg);
            let border = Rgba8::from_rgb(ctx.theme.border);
            let muted = Rgba8::from_rgb(ctx.theme.ink_muted);
            let accent = Rgba8::from_rgb(ctx.theme.accent);

            let (outer_r, bezel, top_bar_h, bottom_bar_h) = match frame {
                DeviceFrameKind::MacosWindow => (16.0_f32, 2.0_f32, 36.0_f32, 2.0_f32),
                DeviceFrameKind::BrowserFrame => (16.0, 2.0, 46.0, 2.0),
                DeviceFrameKind::TerminalPro => (14.0, 2.0, 34.0, 2.0),
                DeviceFrameKind::IphonePro => (40.0, 12.0, 34.0, 24.0),
                DeviceFrameKind::Ipad => (28.0, 14.0, 16.0, 16.0),
            };
            let radius = style.radius.unwrap_or(outer_r);

            let shadow = style.shadow.unwrap_or(ShadowSpec {
                dx: 0.0,
                dy: 14.0,
                blur: 28.0,
                alpha: 0.36,
            });
            ctx.commands.push(DrawCmd::BlurredShadow {
                x: bx + shadow.dx,
                y: by + shadow.dy,
                w: bw,
                h: bh,
                radius,
                blur: shadow.blur,
                color: Rgba8::new(0, 0, 0, (shadow.alpha.clamp(0.0, 1.0) * 255.0 * op) as u8),
            });

            ctx.commands.push(DrawCmd::FillRect {
                x: bx,
                y: by,
                w: bw,
                h: bh,
                radius,
                paint: ResolvedPaint::Solid(surface),
                opacity: op,
                rotation_deg: 0.0,
            });
            ctx.commands.push(DrawCmd::StrokeRect {
                x: bx,
                y: by,
                w: bw,
                h: bh,
                radius,
                color: border,
                width: if matches!(frame, DeviceFrameKind::IphonePro | DeviceFrameKind::Ipad) {
                    2.2
                } else {
                    1.2
                },
                dash: Vec::new(),
                opacity: op,
                rotation_deg: 0.0,
            });

            match frame {
                DeviceFrameKind::MacosWindow
                | DeviceFrameKind::BrowserFrame
                | DeviceFrameKind::TerminalPro => {
                    ctx.commands.push(DrawCmd::Line {
                        x1: bx + 1.0,
                        y1: by + top_bar_h,
                        x2: bx + bw - 1.0,
                        y2: by + top_bar_h,
                        color: border,
                        width: 1.0,
                        dashed: false,
                        opacity: op,
                    });
                    let dot_y = by + top_bar_h * 0.5;
                    let dot_colors = [accent, border, border];
                    for (di, col) in dot_colors.into_iter().enumerate() {
                        ctx.commands.push(DrawCmd::Circle {
                            cx: bx + 18.0 + (di as f32) * 16.0,
                            cy: dot_y,
                            r: 4.8,
                            fill: Some(ResolvedPaint::Solid(col)),
                            stroke: None,
                            opacity: op,
                        });
                    }
                    if matches!(frame, DeviceFrameKind::BrowserFrame) {
                        let url_w = (bw * 0.52).clamp(120.0, 420.0);
                        let url_h = 24.0;
                        let url_x = bx + (bw - url_w) * 0.5;
                        let url_y = by + (top_bar_h - url_h) * 0.5;
                        ctx.commands.push(DrawCmd::FillRect {
                            x: url_x,
                            y: url_y,
                            w: url_w,
                            h: url_h,
                            radius: 8.0,
                            paint: ResolvedPaint::Solid(surface_alt),
                            opacity: op,
                            rotation_deg: 0.0,
                        });
                        let label_txt = url
                            .as_deref()
                            .or(title.as_deref())
                            .unwrap_or("https://zenko.local");
                        let tw = ctx.fonts.measure_width_px(label_txt, 11.5, StudioFontStyle::Mono);
                        ctx.commands.push(DrawCmd::TextLine {
                            text: label_txt.to_string(),
                            x: url_x + ((url_w - tw) * 0.5).max(10.0),
                            baseline_y: url_y + 15.5,
                            size_px: 11.5,
                            style: StudioFontStyle::Mono,
                            color: muted,
                            letter_spacing: 0.0,
                            opacity: op,
                        });
                    } else if let Some(t) = title {
                        let tw = ctx.fonts.measure_width_px(t, 12.5, StudioFontStyle::Mono);
                        ctx.commands.push(DrawCmd::TextLine {
                            text: t.clone(),
                            x: bx + ((bw - tw) * 0.5).max(76.0),
                            baseline_y: by + top_bar_h * 0.5 + 4.5,
                            size_px: 12.5,
                            style: StudioFontStyle::Mono,
                            color: muted,
                            letter_spacing: 0.0,
                            opacity: op,
                        });
                    }
                }
                DeviceFrameKind::IphonePro => {
                    let pill_w = (bw * 0.30).clamp(64.0, 110.0);
                    let pill_h = 18.0;
                    ctx.commands.push(DrawCmd::FillRect {
                        x: bx + (bw - pill_w) * 0.5,
                        y: by + 12.0,
                        w: pill_w,
                        h: pill_h,
                        radius: 9.0,
                        paint: ResolvedPaint::Solid(page_bg),
                        opacity: op,
                        rotation_deg: 0.0,
                    });
                    let bar_w = (bw * 0.34).clamp(60.0, 120.0);
                    ctx.commands.push(DrawCmd::FillRect {
                        x: bx + (bw - bar_w) * 0.5,
                        y: by + bh - 14.0,
                        w: bar_w,
                        h: 4.0,
                        radius: 2.0,
                        paint: ResolvedPaint::Solid(muted),
                        opacity: op * 0.65,
                        rotation_deg: 0.0,
                    });
                }
                DeviceFrameKind::Ipad => {
                    ctx.commands.push(DrawCmd::Circle {
                        cx: bx + bw * 0.5,
                        cy: by + 8.0,
                        r: 3.0,
                        fill: Some(ResolvedPaint::Solid(border)),
                        stroke: None,
                        opacity: op,
                    });
                }
            }

            let vp_x = bx + bezel;
            let vp_y = by + top_bar_h;
            let vp_w = (bw - bezel * 2.0).max(24.0);
            let vp_h = (bh - top_bar_h - bottom_bar_h).max(24.0);
            let vp_r = (radius - bezel).max(4.0);
            ctx.commands.push(DrawCmd::FillRect {
                x: vp_x,
                y: vp_y,
                w: vp_w,
                h: vp_h,
                radius: vp_r,
                paint: ResolvedPaint::Solid(page_bg),
                opacity: op,
                rotation_deg: 0.0,
            });

            let inner_pad = style.padding.unwrap_or(14.0);
            let child_x = vp_x + inner_pad;
            let child_y = vp_y + inner_pad;
            let child_w = (vp_w - inner_pad * 2.0).max(16.0);
            let child_h = (vp_h - inner_pad * 2.0).max(16.0);
            for child in children {
                layout_node(
                    ctx,
                    child,
                    child_x,
                    child_y,
                    child_w,
                    child_h,
                    page_bg,
                    op,
                    depth + 1,
                )?;
            }
            ctx.record_bounds_check(bx, by, bw, bh);
            Ok(())
        }
        SceneNode::SpotlightCallout {
            target_x,
            target_y,
            target_w,
            target_h,
            dim_opacity,
            label,
            ring_width,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let tx = target_x.clamp(bx, bx + bw);
            let ty = target_y.clamp(by, by + bh);
            let tw = target_w.clamp(8.0, (bx + bw - tx).max(8.0));
            let th = target_h.clamp(8.0, (by + bh - ty).max(8.0));
            let dim = dim_opacity.unwrap_or(0.58).clamp(0.0, 0.92) * op;
            let dim_col = Rgba8::new(5, 5, 7, 255);

            let strips = [
                (bx, by, bw, (ty - by).max(0.0)),
                (bx, ty + th, bw, (by + bh - (ty + th)).max(0.0)),
                (bx, ty, (tx - bx).max(0.0), th),
                (tx + tw, ty, (bx + bw - (tx + tw)).max(0.0), th),
            ];
            for (sx, sy, sw, sh) in strips {
                if sw > 0.5 && sh > 0.5 {
                    ctx.commands.push(DrawCmd::FillRect {
                        x: sx,
                        y: sy,
                        w: sw,
                        h: sh,
                        radius: 0.0,
                        paint: ResolvedPaint::Solid(dim_col),
                        opacity: dim,
                        rotation_deg: 0.0,
                    });
                }
            }

            let accent = style
                .stroke
                .as_deref()
                .and_then(|s| Rgba8::resolve(s, ctx.theme))
                .unwrap_or_else(|| Rgba8::from_rgb(ctx.theme.accent));
            let rw = ring_width.unwrap_or(2.8).clamp(1.0, 10.0);
            let rr = style.radius.unwrap_or(10.0);
            ctx.commands.push(DrawCmd::StrokeRect {
                x: tx - 2.0,
                y: ty - 2.0,
                w: tw + 4.0,
                h: th + 4.0,
                radius: rr + 2.0,
                color: accent.with_alpha(95),
                width: rw * 2.5,
                dash: Vec::new(),
                opacity: op,
                rotation_deg: 0.0,
            });
            ctx.commands.push(DrawCmd::StrokeRect {
                x: tx,
                y: ty,
                w: tw,
                h: th,
                radius: rr,
                color: accent,
                width: rw,
                dash: Vec::new(),
                opacity: op,
                rotation_deg: 0.0,
            });

            if let Some(lbl) = label
                && !lbl.trim().is_empty()
            {
                let font_sz = 14.0_f32;
                let text_w = ctx.fonts.measure_width_px(lbl, font_sz, StudioFontStyle::Bold);
                let pill_w = (text_w + 26.0).min(bw - 16.0);
                let pill_h = 32.0;
                let pill_x = (tx + (tw - pill_w) * 0.5).clamp(bx + 8.0, (bx + bw - pill_w - 8.0).max(bx + 8.0));
                let pill_y = if ty - pill_h - 12.0 >= by + 8.0 {
                    ty - pill_h - 12.0
                } else {
                    (ty + th + 12.0).min(by + bh - pill_h - 8.0)
                };
                let pill_fg = Rgba8::from_rgb(ctx.theme.accent_on_fill);
                ctx.record_contrast(pill_fg, accent);
                ctx.commands.push(DrawCmd::FillRect {
                    x: pill_x,
                    y: pill_y,
                    w: pill_w,
                    h: pill_h,
                    radius: 999.0,
                    paint: ResolvedPaint::Solid(accent),
                    opacity: op,
                    rotation_deg: 0.0,
                });
                ctx.commands.push(DrawCmd::TextLine {
                    text: lbl.clone(),
                    x: pill_x + 13.0,
                    baseline_y: pill_y + 21.0,
                    size_px: font_sz,
                    style: StudioFontStyle::Bold,
                    color: pill_fg,
                    letter_spacing: 0.0,
                    opacity: op,
                });
            }
            Ok(())
        }
        SceneNode::AudioVisualizer {
            style_kind,
            bars,
            values,
            accent,
            mirror,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let _ = emit_box_chrome(ctx, bx, by, bw, bh, style, style.radius.unwrap_or(12.0), op);
            let pad = style.padding.unwrap_or(8.0);
            let ix = bx + pad;
            let iy = by + pad;
            let iw = (bw - pad * 2.0).max(24.0);
            let ih = (bh - pad * 2.0).max(18.0);

            let n = bars.unwrap_or_else(|| if values.is_empty() { 24 } else { values.len() }).clamp(4, 64);
            let mut amps = Vec::with_capacity(n);
            for i in 0..n {
                let raw = values.get(i).copied().unwrap_or_else(|| {
                    // Clean deterministic resting wave shape when rendered as a static card
                    let u = (i as f32) / (n.max(1) as f32);
                    0.22 + 0.55 * (u * PI).sin().powf(1.4) * (0.65 + 0.35 * (u * 13.0).cos().abs())
                });
                amps.push(raw.clamp(0.04, 1.0));
            }

            let primary = if *accent {
                Rgba8::from_rgb(ctx.theme.accent)
            } else {
                Rgba8::from_rgb(ctx.theme.ink_primary)
            };
            let secondary = Rgba8::from_rgb(ctx.theme.border);

            match style_kind {
                AudioVisualizerStyle::Bars => {
                    let gap = (iw / (n as f32) * 0.28).clamp(2.0, 8.0);
                    let bar_w = ((iw - gap * ((n - 1) as f32)) / (n as f32)).max(2.0);
                    let cy = iy + ih * 0.5;
                    for (i, &amp) in amps.iter().enumerate() {
                        let bar_h = (ih * amp).max(4.0);
                        let x_pos = ix + (i as f32) * (bar_w + gap);
                        let y_pos = if *mirror { cy - bar_h * 0.5 } else { iy + ih - bar_h };
                        let col = if amp > 0.42 { primary } else { secondary };
                        ctx.commands.push(DrawCmd::FillRect {
                            x: x_pos,
                            y: y_pos,
                            w: bar_w,
                            h: bar_h,
                            radius: (bar_w * 0.45).min(6.0),
                            paint: ResolvedPaint::Solid(col),
                            opacity: op,
                            rotation_deg: 0.0,
                        });
                    }
                }
                AudioVisualizerStyle::Waveform => {
                    let cy = iy + ih * 0.5;
                    let half_h = ih * 0.46;
                    let mut path = BezPath::new();
                    let denom = (amps.len().saturating_sub(1)).max(1) as f32;
                    for (i, &v) in amps.iter().enumerate() {
                        // Support both signed [-1, 1] and unsigned [0, 1] amplitude arrays smoothly
                        let signed = if v < 0.0 { v } else { (v * 2.0 - 1.0) * if i % 2 == 0 { 1.0 } else { -1.0 } };
                        let px = f64::from(ix + iw * ((i as f32) / denom));
                        let py = f64::from(cy - signed.clamp(-1.0, 1.0) * half_h);
                        if i == 0 {
                            path.move_to((px, py));
                        } else {
                            path.line_to((px, py));
                        }
                    }
                    ctx.commands.push(DrawCmd::Line {
                        x1: ix,
                        y1: cy,
                        x2: ix + iw,
                        y2: cy,
                        color: secondary,
                        width: 1.0,
                        dashed: true,
                        opacity: op * 0.6,
                    });
                    ctx.commands.push(DrawCmd::Path {
                        path,
                        fill: None,
                        stroke: Some((primary, 2.6, false)),
                        opacity: op,
                    });
                }
                AudioVisualizerStyle::RadialRing => {
                    let cx = ix + iw * 0.5;
                    let cy = iy + ih * 0.5;
                    let base_r = (iw.min(ih) * 0.28).max(14.0);
                    let max_spike = (iw.min(ih) * 0.20).max(8.0);
                    ctx.commands.push(DrawCmd::Circle {
                        cx,
                        cy,
                        r: base_r,
                        fill: None,
                        stroke: Some((secondary, 1.4)),
                        opacity: op * 0.75,
                    });
                    for (i, &amp) in amps.iter().enumerate() {
                        let ang = (i as f32) / (amps.len() as f32) * std::f32::consts::TAU - PI * 0.5;
                        let (sn, cs) = ang.sin_cos();
                        let r0 = base_r;
                        let r1 = base_r + max_spike * amp;
                        ctx.commands.push(DrawCmd::Line {
                            x1: cx + cs * r0,
                            y1: cy + sn * r0,
                            x2: cx + cs * r1,
                            y2: cy + sn * r1,
                            color: if amp > 0.45 { primary } else { secondary },
                            width: 2.6,
                            dashed: false,
                            opacity: op,
                        });
                    }
                }
            }
            ctx.record_bounds_check(bx, by, bw, bh);
            Ok(())
        }
        SceneNode::Chart { chart, style } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            emit_chart(ctx, bx, by, bw, bh, chart, op);
            Ok(())
        }
        SceneNode::QrCode {
            data,
            caption,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let size = style.width.or(style.height).unwrap_or(w.min(h)).clamp(48.0, 512.0);
            if let Ok(matrix) = encode_qr_matrix(data) {
                let quiet = 2usize;
                let total_mods = matrix.size + quiet * 2;
                let cell = size / (total_mods as f32);
                ctx.commands.push(DrawCmd::FillRect {
                    x: bx,
                    y: by,
                    w: size,
                    h: size,
                    radius: style.radius.unwrap_or(10.0),
                    paint: ResolvedPaint::Solid(Rgba8::from_rgb(QR_QUIET_LIGHT)),
                    opacity: op,
                    rotation_deg: 0.0,
                });
                let dark = Rgba8::from_rgb(QR_INK_DARK);
                for row in 0..matrix.size {
                    for col in 0..matrix.size {
                        if matrix.get(row, col) {
                            ctx.commands.push(DrawCmd::FillRect {
                                x: bx + ((col + quiet) as f32) * cell,
                                y: by + ((row + quiet) as f32) * cell,
                                w: cell + 0.2,
                                h: cell + 0.2,
                                radius: 0.0,
                                paint: ResolvedPaint::Solid(dark),
                                opacity: op,
                                rotation_deg: 0.0,
                            });
                        }
                    }
                }
                if let Some(cap) = caption {
                    let cw = ctx.fonts.measure_width_px(cap, 12.0, StudioFontStyle::Mono);
                    ctx.commands.push(DrawCmd::TextLine {
                        text: cap.clone(),
                        x: bx + (size - cw) * 0.5,
                        baseline_y: by + size + 16.0,
                        size_px: 12.0,
                        style: StudioFontStyle::Mono,
                        color: Rgba8::from_rgb(ctx.theme.ink_muted),
                        letter_spacing: 0.0,
                        opacity: op,
                    });
                }
            }
            Ok(())
        }
        SceneNode::SvgEmbed { svg, style } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            emit_svg_embed(ctx, bx, by, bw, bh, svg, op);
            Ok(())
        }
        SceneNode::Image {
            png_base64,
            fit,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            if let Some(b64) = png_base64
                && let Some(bytes) = decode_base64_clean(b64)
            {
                let bx = style.x.unwrap_or(x);
                let by = style.y.unwrap_or(y);
                let bw = style.width.unwrap_or(w);
                let bh = style.height.unwrap_or(h);
                ctx.commands.push(DrawCmd::RasterImage {
                    x: bx,
                    y: by,
                    w: bw,
                    h: bh,
                    radius: style.radius.unwrap_or(0.0),
                    png_bytes: Arc::new(bytes),
                    fit: *fit,
                    opacity: op,
                });
            }
            Ok(())
        }
        SceneNode::TransformGroup { style, children } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let local_bg =
                emit_box_chrome(ctx, bx, by, bw, bh, style, 0.0, op).unwrap_or(parent_bg);
            let pad = style.padding.unwrap_or(0.0);
            let ix = bx + pad;
            let iy = by + pad;
            let iw = (bw - pad * 2.0).max(1.0);
            let ih = (bh - pad * 2.0).max(1.0);
            for ch in children {
                layout_node(ctx, ch, ix, iy, iw, ih, local_bg, op, depth + 1)?;
            }
            Ok(())
        }
        SceneNode::SplitText {
            text,
            mode,
            preset,
            progress,
            size,
            bold,
            italic,
            mono,
            color,
            align,
            stagger,
            distance_px,
            time_sec,
            animator,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let local_bg =
                emit_box_chrome(ctx, bx, by, bw, bh, style, 0.0, op).unwrap_or(parent_bg);
            let pad = style.padding.unwrap_or(0.0);
            let inner_w = (bw - pad * 2.0).max(16.0);
            let fs = StudioFontStyle::from_flags(*bold, *italic, *mono);
            let sz = size.unwrap_or(36.0).clamp(10.0, 220.0);
            let lh = sz * 1.25;
            let fg = color
                .as_deref()
                .and_then(|c| Rgba8::resolve(c, ctx.theme))
                .unwrap_or_else(|| Rgba8::from_rgb(ctx.theme.ink_primary));
            ctx.record_contrast(fg, local_bg);

            let prog = progress.unwrap_or(1.0).clamp(0.0, 1.0);
            let dist = distance_px.unwrap_or(28.0);
            let stag = stagger.clone().unwrap_or_default();

            if matches!(preset, SplitTextPreset::Scramble) {
                let frame_seed = ((time_sec.unwrap_or(prog) * 30.0).round() as u64).wrapping_add(17);
                let scrambled = eval_scramble_text(text, prog, frame_seed);
                let (lines, _) = ctx.fonts.wrap_lines(&scrambled, sz, inner_w, fs, None);
                for (li, line) in lines.iter().enumerate() {
                    let lw = ctx.fonts.measure_width_px(line, sz, fs);
                    let lx = match align {
                        TextAlign::Left => bx + pad,
                        TextAlign::Center => bx + pad + (inner_w - lw) * 0.5,
                        TextAlign::Right => bx + pad + (inner_w - lw),
                    };
                    let baseline = by + pad + sz * 0.85 + (li as f32) * lh;
                    ctx.commands.push(DrawCmd::TextLine {
                        text: line.clone(),
                        x: lx,
                        baseline_y: baseline,
                        size_px: sz,
                        style: fs,
                        color: fg,
                        letter_spacing: 0.0,
                        opacity: op,
                    });
                }
                return Ok(());
            }

            let units = split_text_units(text, *mode);
            let total = units.len().max(1);
            let sep_w = match mode {
                crate::anime_motion::SplitTextMode::Words => {
                    ctx.fonts.measure_width_px(" ", sz, fs).max(sz * 0.28)
                }
                crate::anime_motion::SplitTextMode::Chars => 0.0,
                crate::anime_motion::SplitTextMode::Lines => 0.0,
            };

            // Pack units into visual rows respecting inner_w
            let mut rows: Vec<Vec<(usize, &str, f32)>> = Vec::new();
            let mut cur_row: Vec<(usize, &str, f32)> = Vec::new();
            let mut cur_w = 0.0_f32;
            for (idx, u) in units.iter().enumerate() {
                let uw = ctx.fonts.measure_width_px(u, sz, fs);
                let force_break = matches!(mode, crate::anime_motion::SplitTextMode::Lines);
                if !cur_row.is_empty() && (force_break || cur_w + sep_w + uw > inner_w + 1.0) {
                    rows.push(std::mem::take(&mut cur_row));
                    cur_w = 0.0;
                }
                if !cur_row.is_empty() {
                    cur_w += sep_w;
                }
                cur_row.push((idx, u.as_str(), uw));
                cur_w += uw;
            }
            if !cur_row.is_empty() {
                rows.push(cur_row);
            }

            for (ri, row) in rows.iter().enumerate() {
                let row_w: f32 = row.iter().map(|(_, _, uw)| *uw).sum::<f32>()
                    + sep_w * (row.len().saturating_sub(1) as f32);
                let mut cursor_x = match align {
                    TextAlign::Left => bx + pad,
                    TextAlign::Center => bx + pad + (inner_w - row_w) * 0.5,
                    TextAlign::Right => bx + pad + (inner_w - row_w),
                };
                let base_y = by + pad + sz * 0.85 + (ri as f32) * lh;
                for &(unit_idx, unit_txt, uw) in row {
                    let (offset_x, offset_y, scale, rotation_deg, unit_op_raw, extra_track, hue_shift) =
                        if let Some(anim) = animator {
                            let res = eval_text_animator_unit(
                                anim,
                                unit_idx,
                                total,
                                prog,
                                time_sec.unwrap_or(prog),
                            );
                            (
                                res.offset_x,
                                res.offset_y,
                                res.scale,
                                res.rotation_deg,
                                res.opacity,
                                res.tracking_px,
                                res.hue_shift_deg,
                            )
                        } else {
                            let tf = eval_split_unit_transform(
                                *preset, &stag, unit_idx, total, prog, dist,
                            );
                            (
                                tf.offset_x,
                                tf.offset_y,
                                tf.scale,
                                tf.rotation_deg,
                                tf.opacity,
                                0.0,
                                0.0,
                            )
                        };
                    let unit_op = (op * unit_op_raw).clamp(0.0, 1.0);
                    if unit_op > 0.005 {
                        let ux = cursor_x + offset_x;
                        let uy = base_y + offset_y;
                        let cx = f64::from(ux + uw * 0.5);
                        let cy = f64::from(uy - sz * 0.32);
                        let needs_tf =
                            (scale - 1.0).abs() > 1e-3 || rotation_deg.abs() > 1e-2;
                        if needs_tf {
                            let m = Affine::translate((cx, cy))
                                * Affine::rotate(f64::from(rotation_deg).to_radians())
                                * Affine::scale(f64::from(scale))
                                * Affine::translate((-cx, -cy));
                            ctx.commands.push(DrawCmd::PushTransform {
                                affine: m.as_coeffs(),
                            });
                        }
                        let unit_fg = if hue_shift.abs() > 0.5 {
                            shift_rgba_hue_oklch(fg, hue_shift)
                        } else {
                            fg
                        };
                        ctx.commands.push(DrawCmd::TextLine {
                            text: unit_txt.to_string(),
                            x: ux,
                            baseline_y: uy,
                            size_px: sz,
                            style: fs,
                            color: unit_fg,
                            letter_spacing: extra_track,
                            opacity: unit_op,
                        });
                        if needs_tf {
                            ctx.commands.push(DrawCmd::PopTransform);
                        }
                    }
                    cursor_x += uw + sep_w + extra_track;
                }
            }
            ctx.record_bounds_check(bx, by, bw, bh);
            Ok(())
        }
        SceneNode::Viewport3D {
            scene_3d,
            time_sec,
            fit,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let _ = emit_box_chrome(ctx, bx, by, bw, bh, style, 0.0, op);
            let rw = (bw.round() as u32).clamp(64, 1920);
            let rh = (bh.round() as u32).clamp(64, 1920);
            let t = f64::from(time_sec.unwrap_or(0.0));
            let (png_bytes, _) = render_scene3d_to_png(scene_3d, rw, rh, t, ctx.theme)?;
            ctx.commands.push(DrawCmd::RasterImage {
                x: bx,
                y: by,
                w: bw,
                h: bh,
                radius: style.radius.unwrap_or(0.0),
                png_bytes: Arc::new(png_bytes),
                fit: *fit,
                opacity: op,
            });
            ctx.record_bounds_check(bx, by, bw, bh);
            Ok(())
        }
        SceneNode::Star {
            cx,
            cy,
            points,
            outer_r,
            inner_r,
            corner_radius,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let px = cx.unwrap_or(style.x.unwrap_or(x) + style.width.unwrap_or(w) * 0.5);
            let py = cy.unwrap_or(style.y.unwrap_or(y) + style.height.unwrap_or(h) * 0.5);
            let path = build_star_path(
                f64::from(px),
                f64::from(py),
                *points,
                f64::from(*outer_r),
                f64::from(*inner_r),
                f64::from(*corner_radius),
                0.0,
            );
            let rect = (px - outer_r, py - outer_r, outer_r * 2.0, outer_r * 2.0);
            let def_fill = Some(ResolvedPaint::Solid(Rgba8::from_rgb(ctx.theme.accent)));
            emit_styled_vector_path(ctx, path, rect, style, def_fill, false, op);
            Ok(())
        }
        SceneNode::Polygon {
            cx,
            cy,
            sides,
            radius,
            corner_radius,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let px = cx.unwrap_or(style.x.unwrap_or(x) + style.width.unwrap_or(w) * 0.5);
            let py = cy.unwrap_or(style.y.unwrap_or(y) + style.height.unwrap_or(h) * 0.5);
            let path = build_regular_polygon_path(
                f64::from(px),
                f64::from(py),
                *sides,
                f64::from(*radius),
                f64::from(*corner_radius),
                0.0,
            );
            let rect = (px - radius, py - radius, radius * 2.0, radius * 2.0);
            let def_fill = Some(ResolvedPaint::Solid(Rgba8::from_rgb(ctx.theme.surface)));
            emit_styled_vector_path(ctx, path, rect, style, def_fill, false, op);
            Ok(())
        }
        SceneNode::Arc {
            cx,
            cy,
            outer_r,
            inner_r,
            start_angle_deg,
            end_angle_deg,
            pie,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let px = cx.unwrap_or(style.x.unwrap_or(x) + style.width.unwrap_or(w) * 0.5);
            let py = cy.unwrap_or(style.y.unwrap_or(y) + style.height.unwrap_or(h) * 0.5);
            let path = build_arc_path(
                f64::from(px),
                f64::from(py),
                f64::from(*outer_r),
                f64::from(*inner_r),
                f64::from(*start_angle_deg),
                f64::from(*end_angle_deg),
                *pie,
            );
            let rect = (px - outer_r, py - outer_r, outer_r * 2.0, outer_r * 2.0);
            let def_fill = (*pie || *inner_r > 0.5)
                .then(|| ResolvedPaint::Solid(Rgba8::from_rgb(ctx.theme.accent)));
            emit_styled_vector_path(ctx, path, rect, style, def_fill, false, op);
            Ok(())
        }
        SceneNode::Spiral {
            cx,
            cy,
            turns,
            inner_r,
            outer_r,
            growth,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let px = cx.unwrap_or(style.x.unwrap_or(x) + style.width.unwrap_or(w) * 0.5);
            let py = cy.unwrap_or(style.y.unwrap_or(y) + style.height.unwrap_or(h) * 0.5);
            let path = build_spiral_path(
                f64::from(px),
                f64::from(py),
                f64::from(*turns),
                f64::from(*inner_r),
                f64::from(*outer_r),
                f64::from(*growth),
            );
            let rect = (px - outer_r, py - outer_r, outer_r * 2.0, outer_r * 2.0);
            let mut spiral_style = style.clone();
            if spiral_style.stroke.is_none() && spiral_style.stroke_paint.is_none() {
                spiral_style.stroke = Some("accent".into());
            }
            emit_styled_vector_path(ctx, path, rect, &spiral_style, None, false, op);
            Ok(())
        }
        SceneNode::Arrow {
            x1,
            y1,
            x2,
            y2,
            shaft_width,
            head_length,
            head_width,
            double_headed,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let path = build_arrow_path(
                f64::from(*x1),
                f64::from(*y1),
                f64::from(*x2),
                f64::from(*y2),
                f64::from(*shaft_width),
                f64::from(*head_length),
                f64::from(*head_width),
                *double_headed,
            );
            let rx = x1.min(*x2);
            let ry = y1.min(*y2);
            let rw = (x2 - x1).abs().max(*head_width);
            let rh = (y2 - y1).abs().max(*head_width);
            let def_fill = Some(ResolvedPaint::Solid(Rgba8::from_rgb(ctx.theme.accent)));
            emit_styled_vector_path(ctx, path, (rx, ry, rw, rh), style, def_fill, false, op);
            Ok(())
        }
        SceneNode::VariableStroke {
            d,
            widths,
            cap,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let center = parse_svg_path_d(d);
            let outlined = expand_variable_width_stroke(&center, widths, *cap);
            let def_fill = Some(ResolvedPaint::Solid(Rgba8::from_rgb(ctx.theme.accent)));
            emit_styled_vector_path(ctx, outlined, (x, y, w, h), style, def_fill, false, op);
            Ok(())
        }
        SceneNode::EnvelopeWarp { d, warp, style } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let raw = parse_svg_path_d(d);
            let warped = warp_bez_path_envelope(&raw, warp);
            let def_fill = Some(ResolvedPaint::Solid(Rgba8::from_rgb(ctx.theme.accent)));
            emit_styled_vector_path(ctx, warped, (x, y, w, h), style, def_fill, false, op);
            Ok(())
        }
        SceneNode::ShapeBlend {
            from_d,
            to_d,
            steps,
            from_color,
            to_color,
            spine_d,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let from_bp = parse_svg_path_d(from_d);
            let to_bp = parse_svg_path_d(to_d);
            let spine_bp = spine_d.as_deref().map(parse_svg_path_d);
            let c0 = Rgba8::resolve(from_color, ctx.theme)
                .unwrap_or_else(|| Rgba8::from_rgb(ctx.theme.accent));
            let c1 = Rgba8::resolve(to_color, ctx.theme)
                .unwrap_or_else(|| Rgba8::from_rgb(ctx.theme.ink_primary));
            let blend_steps =
                blend_bez_paths_steps(&from_bp, &to_bp, *steps, c0, c1, spine_bp.as_ref());
            let stroke = style
                .stroke
                .as_deref()
                .and_then(|s| Rgba8::resolve(s, ctx.theme))
                .map(|c| (c, style.stroke_width.unwrap_or(1.5).max(0.5), false));
            for st in blend_steps {
                ctx.commands.push(DrawCmd::Path {
                    path: st.path,
                    fill: Some(ResolvedPaint::Solid(st.color)),
                    stroke,
                    opacity: op,
                });
            }
            Ok(())
        }
        SceneNode::TextOutline {
            text,
            size,
            bold,
            italic,
            mono,
            letter_spacing,
            font_base64,
            expand_stroke_px,
            warp,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let sz = size.unwrap_or(48.0).clamp(8.0, 256.0);
            let custom_bytes = font_base64.as_deref().and_then(decode_base64_clean);
            let opts = TextOutlineOptions {
                size_px: sz,
                style: StudioFontStyle::from_flags(*bold, *italic, *mono),
                origin_x: bx,
                baseline_y: by + sz * 0.85,
                letter_spacing_px: letter_spacing.unwrap_or(0.0),
                custom_font_bytes: custom_bytes.as_deref(),
            };
            let (mut bp, adv) = text_to_bez_path(text, &opts)?;
            if let Some(ew) = expand_stroke_px
                && *ew > 0.1
            {
                bp = expand_stroke_to_path(
                    &bp,
                    f64::from(*ew),
                    style.stroke_cap.unwrap_or(StrokeCap::Round),
                    style.stroke_join.unwrap_or(StrokeJoin::Round),
                    4.0,
                    &[],
                );
            }
            if let Some(w_spec) = warp {
                bp = warp_bez_path_envelope(&bp, w_spec);
            }
            let def_fill = Some(ResolvedPaint::Solid(Rgba8::from_rgb(ctx.theme.ink_primary)));
            emit_styled_vector_path(ctx, bp, (bx, by, adv.max(16.0), sz * 1.2), style, def_fill, false, op);
            Ok(())
        }
        SceneNode::MeshGradient {
            rows,
            cols,
            colors,
            subdivisions,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let radius = style.radius.unwrap_or(0.0);
            let clipped = radius > 0.5;
            if clipped {
                let rect = vello_cpu::kurbo::Rect::new(
                    f64::from(bx),
                    f64::from(by),
                    f64::from(bx + bw),
                    f64::from(by + bh),
                );
                let rr = vello_cpu::kurbo::RoundedRect::from_rect(rect, f64::from(radius));
                ctx.commands.push(DrawCmd::PushClip {
                    path: vello_cpu::kurbo::Shape::to_path(&rr, 0.15),
                });
            }
            let spec = MeshGradientSpec {
                rows: *rows,
                cols: *cols,
                colors: colors.clone(),
                subdivisions: *subdivisions,
            };
            for cell in tessellate_mesh_gradient(bx, by, bw, bh, &spec, ctx.theme) {
                ctx.commands.push(DrawCmd::FillRect {
                    x: cell.x,
                    y: cell.y,
                    w: cell.w,
                    h: cell.h,
                    radius: 0.0,
                    paint: ResolvedPaint::Solid(cell.color),
                    opacity: op,
                    rotation_deg: 0.0,
                });
            }
            if clipped {
                ctx.commands.push(DrawCmd::PopClip);
            }
            ctx.record_bounds_check(bx, by, bw, bh);
            Ok(())
        }
        SceneNode::Halftone {
            image_base64,
            cell_px,
            angle_deg,
            shape,
            invert,
            color,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let _ = emit_box_chrome(ctx, bx, by, bw, bh, style, 0.0, op);
            let lin_src = image_base64
                .as_deref()
                .and_then(decode_base64_clean)
                .and_then(|bytes| decode_image_rgba(&bytes).ok())
                .map(|img| LinearImageF32::from_rgba8(&img));
            let path = generate_vector_halftone(
                bx,
                by,
                bw,
                bh,
                lin_src.as_ref(),
                *cell_px,
                *angle_deg,
                *shape,
                *invert,
            );
            let ink = color
                .as_deref()
                .and_then(|c| Rgba8::resolve(c, ctx.theme))
                .unwrap_or_else(|| Rgba8::from_rgb(ctx.theme.accent));
            ctx.commands.push(DrawCmd::Path {
                path,
                fill: Some(ResolvedPaint::Solid(ink)),
                stroke: None,
                opacity: op,
            });
            ctx.record_bounds_check(bx, by, bw, bh);
            Ok(())
        }
        SceneNode::AdjustmentLayer {
            ops,
            mask_path,
            reveal,
            progress,
            time_sec,
            style,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            if op <= 0.001 {
                return Ok(());
            }
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let resolved_mask = if let Some(d) = mask_path.as_deref().filter(|s| !s.trim().is_empty()) {
                Some(parse_svg_path_d(d))
            } else if let Some(rv) = reveal {
                Some(build_mask_reveal_path(
                    *rv,
                    bx,
                    by,
                    bw,
                    bh,
                    progress.unwrap_or(1.0),
                    style.radius.unwrap_or(DEFAULT_CARD_RADIUS_PX),
                ))
            } else if style.x.is_some() || style.y.is_some() || style.width.is_some() || style.height.is_some() {
                Some(build_mask_reveal_path(
                    crate::vfx::MaskRevealKind::RoundedRect,
                    bx,
                    by,
                    bw,
                    bh,
                    1.0,
                    style.radius.unwrap_or(0.0),
                ))
            } else {
                None
            };
            ctx.commands.push(DrawCmd::AdjustmentLayer {
                ops: ops.clone(),
                mask_path: resolved_mask,
                blend_mode: style.blend_mode.unwrap_or(BlendMode::Normal),
                opacity: op,
                time_sec: f64::from(time_sec.unwrap_or(0.0)),
            });
            Ok(())
        }
        SceneNode::TrackMatteGroup {
            matte,
            matte_kind,
            style,
            children,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            if op <= 0.001 {
                return Ok(());
            }
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            ctx.commands.push(DrawCmd::BeginTrackMatte {
                matte_kind: *matte_kind,
            });
            layout_node(ctx, matte, bx, by, bw, bh, parent_bg, 1.0, depth + 1)?;
            ctx.commands.push(DrawCmd::TrackMatteContent);
            for ch in children {
                layout_node(ctx, ch, bx, by, bw, bh, parent_bg, op, depth + 1)?;
            }
            ctx.commands.push(DrawCmd::EndTrackMatte);
            Ok(())
        }
        SceneNode::PerspectiveCard {
            perspective,
            style,
            children,
        } => {
            let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            if op <= 0.001 {
                return Ok(());
            }
            let bx = style.x.unwrap_or(x);
            let by = style.y.unwrap_or(y);
            let bw = style.width.unwrap_or(w);
            let bh = style.height.unwrap_or(h);
            let pad = style.padding.unwrap_or(0.0);
            let ix = bx + pad;
            let iy = by + pad;
            let iw = (bw - pad * 2.0).max(1.0);
            let ih = (bh - pad * 2.0).max(1.0);

            if perspective.is_identity() {
                let local_bg = emit_box_chrome(ctx, bx, by, bw, bh, style, DEFAULT_CARD_RADIUS_PX, op)
                    .unwrap_or(parent_bg);
                for ch in children {
                    layout_node(ctx, ch, ix, iy, iw, ih, local_bg, op, depth + 1)?;
                }
                return Ok(());
            }

            ctx.commands.push(DrawCmd::BeginPerspective25D {
                spec: *perspective,
                bounds: (bx, by, bw, bh),
            });
            let local_bg = emit_box_chrome(ctx, bx, by, bw, bh, style, DEFAULT_CARD_RADIUS_PX, op)
                .unwrap_or(parent_bg);
            for ch in children {
                layout_node(ctx, ch, ix, iy, iw, ih, local_bg, op, depth + 1)?;
            }
            ctx.commands.push(DrawCmd::EndPerspective25D);
            Ok(())
        }
    }
}

pub fn format_counter_number(
    value: f64,
    decimals: u8,
    thousands_sep: bool,
    prefix: &str,
    suffix: &str,
) -> String {
    let dec = usize::from(decimals.min(6));
    let neg = value < 0.0;
    let abs_v = value.abs();
    let raw = format!("{abs_v:.dec$}");
    let (int_part, frac_part) = match raw.split_once('.') {
        Some((i, f)) => (i, Some(f)),
        None => (raw.as_str(), None),
    };
    let grouped = if thousands_sep && int_part.len() > 3 {
        let mut buf = String::with_capacity(int_part.len() + int_part.len() / 3);
        for (idx, ch) in int_part.chars().rev().enumerate() {
            if idx > 0 && idx % 3 == 0 {
                buf.push(',');
            }
            buf.push(ch);
        }
        buf.chars().rev().collect()
    } else {
        int_part.to_string()
    };
    let mut out = String::with_capacity(prefix.len() + grouped.len() + dec + suffix.len() + 2);
    if neg {
        out.push('-');
    }
    out.push_str(prefix);
    out.push_str(&grouped);
    if let Some(f) = frac_part {
        out.push('.');
        out.push_str(f);
    }
    out.push_str(suffix);
    out
}

pub fn emit_arrowhead(
    commands: &mut Vec<DrawCmd>,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    color: Rgba8,
    stroke_w: f32,
    opacity: f32,
) {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-3 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let head_len = (stroke_w * 4.5).clamp(8.0, 16.0);
    let head_half = head_len * 0.48;
    let bx = x2 - ux * head_len;
    let by = y2 - uy * head_len;
    let px = -uy * head_half;
    let py = ux * head_half;
    let mut tri = BezPath::new();
    tri.move_to((f64::from(x2), f64::from(y2)));
    tri.line_to((f64::from(bx + px), f64::from(by + py)));
    tri.line_to((f64::from(bx - px), f64::from(by - py)));
    tri.close_path();
    commands.push(DrawCmd::Path {
        path: tri,
        fill: Some(ResolvedPaint::Solid(color)),
        stroke: None,
        opacity,
    });
}

#[allow(clippy::too_many_arguments)]
fn emit_code_block(
    ctx: &mut LayoutCtx<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    code: &str,
    language: Option<&str>,
    filename: Option<&str>,
    line_numbers: bool,
    highlight_lines: &[usize],
    font_size: f32,
    style: &BoxStyle,
    parent_opacity: f32,
) {
    let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
    let bx = style.x.unwrap_or(x);
    let by = style.y.unwrap_or(y);
    let bw = style.width.unwrap_or(w);
    let bh = style.height.unwrap_or(h);
    let radius = style.radius.unwrap_or(14.0);
    let mut eff = style.clone();
    if eff.fill.is_none() {
        eff.fill = Some(PaintSpec::Color("surface".into()));
    }
    if eff.stroke.is_none() {
        eff.stroke = Some("border".into());
    }
    if eff.shadow.is_none() {
        eff.shadow = Some(ShadowSpec::default());
    }
    let local_bg = emit_box_chrome(ctx, bx, by, bw, bh, &eff, radius, op)
        .unwrap_or_else(|| Rgba8::from_rgb(ctx.theme.surface));

    let has_header = filename.is_some() || language.is_some();
    let header_h = if has_header { 38.0 } else { 0.0 };
    if has_header {
        ctx.commands.push(DrawCmd::Line {
            x1: bx,
            y1: by + header_h,
            x2: bx + bw,
            y2: by + header_h,
            color: Rgba8::from_rgb(ctx.theme.border),
            width: 1.0,
            dashed: false,
            opacity: op,
        });
        // Minimal neutral 60/30/10 window indicator dots (accent + 2 subtle border dots).
        let dots = [
            Rgba8::from_rgb(ctx.theme.accent),
            Rgba8::from_rgb(ctx.theme.border),
            Rgba8::from_rgb(ctx.theme.border),
        ];
        for (i, dc) in dots.iter().enumerate() {
            ctx.commands.push(DrawCmd::Circle {
                cx: bx + 18.0 + (i as f32) * 14.0,
                cy: by + header_h * 0.5,
                r: 4.5,
                fill: Some(ResolvedPaint::Solid(*dc)),
                stroke: None,
                opacity: op,
            });
        }
        if let Some(fname) = filename {
            ctx.commands.push(DrawCmd::TextLine {
                text: fname.to_string(),
                x: bx + 68.0,
                baseline_y: by + header_h * 0.5 + 4.5,
                size_px: 12.5,
                style: StudioFontStyle::Mono,
                color: Rgba8::from_rgb(ctx.theme.ink_primary),
                letter_spacing: 0.0,
                opacity: op,
            });
        }
        if let Some(lang) = language {
            let lw = ctx.fonts.measure_width_px(lang, 11.5, StudioFontStyle::Mono);
            ctx.commands.push(DrawCmd::TextLine {
                text: lang.to_uppercase(),
                x: bx + bw - lw - 18.0,
                baseline_y: by + header_h * 0.5 + 4.0,
                size_px: 11.0,
                style: StudioFontStyle::Mono,
                color: Rgba8::from_rgb(ctx.theme.ink_muted),
                letter_spacing: 0.8,
                opacity: op,
            });
        }
    }

    let sz = font_size.clamp(10.0, 32.0);
    let lh = sz * 1.52;
    let gutter_w = if line_numbers { 42.0 } else { 0.0 };
    let code_x = bx + 18.0 + gutter_w;
    let max_y = by + bh - 12.0;
    let fg = Rgba8::from_rgb(ctx.theme.ink_primary);
    let muted = Rgba8::from_rgb(ctx.theme.ink_muted);
    let accent = Rgba8::from_rgb(ctx.theme.accent);
    let string_tint = fg.lerp(accent, 0.42);
    ctx.record_contrast(fg, local_bg);

    for (idx, raw_line) in code.lines().enumerate() {
        let line_no = idx + 1;
        let row_y = by + header_h + 14.0 + (idx as f32) * lh;
        if row_y + lh > max_y + 4.0 {
            ctx.audit.clipped_text_count += 1;
            break;
        }
        if highlight_lines.contains(&line_no) {
            ctx.commands.push(DrawCmd::FillRect {
                x: bx + 2.0,
                y: row_y - 2.0,
                w: (bw - 4.0).max(1.0),
                h: lh,
                radius: 0.0,
                paint: ResolvedPaint::Solid(accent.with_alpha(32)),
                opacity: op,
                rotation_deg: 0.0,
            });
            ctx.commands.push(DrawCmd::FillRect {
                x: bx + 2.0,
                y: row_y - 2.0,
                w: 3.0,
                h: lh,
                radius: 0.0,
                paint: ResolvedPaint::Solid(accent),
                opacity: op,
                rotation_deg: 0.0,
            });
        }
        let baseline_y = row_y + sz * 0.84;
        if line_numbers {
            let num = format!("{line_no:>3}");
            ctx.commands.push(DrawCmd::TextLine {
                text: num,
                x: bx + 14.0,
                baseline_y,
                size_px: sz * 0.9,
                style: StudioFontStyle::Mono,
                color: muted.with_alpha(175),
                letter_spacing: 0.0,
                opacity: op,
            });
        }
        let clean_line = raw_line.replace('\t', "    ");
        let mut cursor_x = code_x;
        for (tok_text, tok_kind) in tokenize_code_line(&clean_line) {
            let tok_color = match tok_kind {
                CodeTokKind::Keyword => accent,
                CodeTokKind::StringLit => string_tint,
                CodeTokKind::Comment => muted,
                CodeTokKind::Number => accent.lerp(fg, 0.25),
                CodeTokKind::Plain => fg,
            };
            let adv = ctx.fonts.measure_width_px(tok_text, sz, StudioFontStyle::Mono);
            if cursor_x < bx + bw - 16.0 {
                ctx.commands.push(DrawCmd::TextLine {
                    text: tok_text.to_string(),
                    x: cursor_x,
                    baseline_y,
                    size_px: sz,
                    style: StudioFontStyle::Mono,
                    color: tok_color,
                    letter_spacing: 0.0,
                    opacity: op,
                });
            }
            cursor_x += adv;
        }
    }
    ctx.record_bounds_check(bx, by, bw, bh);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CodeTokKind {
    Keyword,
    StringLit,
    Comment,
    Number,
    Plain,
}

/// Deterministic zero-regex syntax tokenizer for `CodeBlock` lines.
fn tokenize_code_line(line: &str) -> Vec<(&str, CodeTokKind)> {
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        // Line comments: `//`, `#`, `--`
        if (b == b'/' && bytes.get(i + 1) == Some(&b'/'))
            || (b == b'-' && bytes.get(i + 1) == Some(&b'-'))
            || (b == b'#' && bytes.get(i + 1) != Some(&b'[') && bytes.get(i + 1) != Some(&b'!'))
        {
            out.push((&line[i..], CodeTokKind::Comment));
            break;
        }
        // Quoted strings
        if b == b'"' || b == b'\'' || b == b'`' {
            let quote = b;
            let start = i;
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push((&line[start..i], CodeTokKind::StringLit));
            continue;
        }
        // Identifiers / keywords
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            let kind = if is_code_keyword(word) {
                CodeTokKind::Keyword
            } else {
                CodeTokKind::Plain
            };
            out.push((word, kind));
            continue;
        }
        // Numeric literals
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
            {
                i += 1;
            }
            out.push((&line[start..i], CodeTokKind::Number));
            continue;
        }
        // Plain punctuation / whitespace run
        let start = i;
        let ch_len = line[i..].chars().next().map_or(1, char::len_utf8);
        i += ch_len;
        while i < bytes.len() {
            let nb = bytes[i];
            if nb.is_ascii_alphanumeric()
                || matches!(nb, b'_' | b'"' | b'\'' | b'`' | b'/' | b'#' | b'-')
            {
                break;
            }
            let step = line[i..].chars().next().map_or(1, char::len_utf8);
            i += step;
        }
        out.push((&line[start..i], CodeTokKind::Plain));
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn emit_terminal_window(
    ctx: &mut LayoutCtx<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    title: Option<&str>,
    prompt: &str,
    entries: &[TerminalEntry],
    font_size: f32,
    style: &BoxStyle,
    parent_opacity: f32,
) {
    let op = parent_opacity * style.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
    let bx = style.x.unwrap_or(x);
    let by = style.y.unwrap_or(y);
    let bw = style.width.unwrap_or(w);
    let bh = style.height.unwrap_or(h);
    let mut eff = style.clone();
    if eff.fill.is_none() {
        eff.fill = Some(PaintSpec::Color("surface".into()));
    }
    if eff.stroke.is_none() {
        eff.stroke = Some("border".into());
    }
    if eff.shadow.is_none() {
        eff.shadow = Some(ShadowSpec::default());
    }
    emit_box_chrome(ctx, bx, by, bw, bh, &eff, 14.0, op);

    let header_h = 36.0;
    ctx.commands.push(DrawCmd::Line {
        x1: bx,
        y1: by + header_h,
        x2: bx + bw,
        y2: by + header_h,
        color: Rgba8::from_rgb(ctx.theme.border),
        width: 1.0,
        dashed: false,
        opacity: op,
    });
    let dots = [
        Rgba8::from_rgb(ctx.theme.accent),
        Rgba8::from_rgb(ctx.theme.border),
        Rgba8::from_rgb(ctx.theme.border),
    ];
    for (i, dc) in dots.iter().enumerate() {
        ctx.commands.push(DrawCmd::Circle {
            cx: bx + 18.0 + (i as f32) * 14.0,
            cy: by + header_h * 0.5,
            r: 4.5,
            fill: Some(ResolvedPaint::Solid(*dc)),
            stroke: None,
            opacity: op,
        });
    }
    if let Some(t) = title {
        let tw = ctx.fonts.measure_width_px(t, 12.0, StudioFontStyle::Mono);
        ctx.commands.push(DrawCmd::TextLine {
            text: t.to_string(),
            x: bx + (bw - tw) * 0.5,
            baseline_y: by + header_h * 0.5 + 4.0,
            size_px: 12.0,
            style: StudioFontStyle::Mono,
            color: Rgba8::from_rgb(ctx.theme.ink_muted),
            letter_spacing: 0.0,
            opacity: op,
        });
    }

    let sz = font_size.clamp(10.0, 28.0);
    let lh = sz * 1.5;
    let fg = Rgba8::from_rgb(ctx.theme.ink_primary);
    let muted = Rgba8::from_rgb(ctx.theme.ink_muted);
    let accent = Rgba8::from_rgb(ctx.theme.accent);
    let prompt_str = format!("{prompt} ");
    let prompt_w = ctx.fonts.measure_width_px(&prompt_str, sz, StudioFontStyle::Mono);
    let mut cy = by + header_h + 16.0;
    let max_y = by + bh - 12.0;

    for entry in entries {
        if cy + lh > max_y + 4.0 {
            break;
        }
        ctx.commands.push(DrawCmd::TextLine {
            text: prompt_str.clone(),
            x: bx + 20.0,
            baseline_y: cy + sz * 0.84,
            size_px: sz,
            style: StudioFontStyle::Mono,
            color: accent,
            letter_spacing: 0.0,
            opacity: op,
        });
        ctx.commands.push(DrawCmd::TextLine {
            text: entry.command.clone(),
            x: bx + 20.0 + prompt_w,
            baseline_y: cy + sz * 0.84,
            size_px: sz,
            style: StudioFontStyle::Mono,
            color: fg,
            letter_spacing: 0.0,
            opacity: op,
        });
        cy += lh;
        if let Some(out) = &entry.output {
            let out_c = if entry.accent_output { accent } else { muted };
            for line in out.lines() {
                if cy + lh > max_y + 4.0 {
                    break;
                }
                ctx.commands.push(DrawCmd::TextLine {
                    text: line.to_string(),
                    x: bx + 20.0,
                    baseline_y: cy + sz * 0.84,
                    size_px: sz * 0.94,
                    style: StudioFontStyle::Mono,
                    color: out_c,
                    letter_spacing: 0.0,
                    opacity: op,
                });
                cy += lh;
            }
        }
        cy += 4.0;
    }
    ctx.record_bounds_check(bx, by, bw, bh);
}

fn emit_chart(
    ctx: &mut LayoutCtx<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    chart: &ChartSpec,
    opacity: f32,
) {
    let surface = Rgba8::from_rgb(ctx.theme.surface);
    let border = Rgba8::from_rgb(ctx.theme.border);
    let fg = Rgba8::from_rgb(ctx.theme.ink_primary);
    let muted = Rgba8::from_rgb(ctx.theme.ink_muted);

    ctx.commands.push(DrawCmd::FillRect {
        x,
        y,
        w,
        h,
        radius: 14.0,
        paint: ResolvedPaint::Solid(surface),
        opacity,
        rotation_deg: 0.0,
    });
    ctx.commands.push(DrawCmd::StrokeRect {
        x,
        y,
        w,
        h,
        radius: 14.0,
        color: border,
        width: 1.0,
        dash: Vec::new(),
        opacity,
        rotation_deg: 0.0,
    });

    let mut top = y + 20.0;
    if let Some(title) = &chart.title {
        ctx.commands.push(DrawCmd::TextLine {
            text: title.clone(),
            x: x + 22.0,
            baseline_y: top + 14.0,
            size_px: 16.0,
            style: StudioFontStyle::Bold,
            color: fg,
            letter_spacing: 0.0,
            opacity,
        });
        top += 28.0;
    }

    if chart.series.is_empty() || chart.categories.is_empty() {
        return;
    }

    // Legend row
    if chart.show_legend && chart.series.len() > 1 {
        let mut lx = x + 22.0;
        for (idx, s) in chart.series.iter().enumerate() {
            let sc = Rgba8::from_rgb(chart_series_color(ctx.theme, idx));
            ctx.commands.push(DrawCmd::FillRect {
                x: lx,
                y: top + 2.0,
                w: 10.0,
                h: 10.0,
                radius: 3.0,
                paint: ResolvedPaint::Solid(sc),
                opacity,
                rotation_deg: 0.0,
            });
            ctx.commands.push(DrawCmd::TextLine {
                text: s.name.clone(),
                x: lx + 15.0,
                baseline_y: top + 11.0,
                size_px: 12.0,
                style: StudioFontStyle::Regular,
                color: muted,
                letter_spacing: 0.0,
                opacity,
            });
            lx += 28.0 + ctx.fonts.measure_width_px(&s.name, 12.0, StudioFontStyle::Regular);
        }
        top += 24.0;
    }

    let plot_x = x + 56.0;
    let plot_y = top + 6.0;
    let plot_w = (w - 78.0).max(40.0);
    let plot_h = (y + h - 38.0 - plot_y).max(40.0);
    let max_raw = chart
        .series
        .iter()
        .flat_map(|s| s.values.iter().copied())
        .fold(0.0_f64, f64::max);
    let axis_max = nice_axis_ceil(max_raw.max(1.0), 4);

    match chart.kind {
        ChartKind::Pie => {
            let values = &chart.series[0].values;
            let total: f64 = values.iter().map(|v| v.max(0.0)).sum::<f64>().max(1e-6);
            let cx = x + w * 0.4;
            let cy = plot_y + plot_h * 0.5;
            let r = (plot_w.min(plot_h) * 0.42).max(20.0);
            let mut angle = -PI * 0.5;
            for (i, &val) in values.iter().enumerate() {
                let sweep = ((val.max(0.0) / total) as f32) * 2.0 * PI;
                let end = angle + sweep;
                let mut wedge = BezPath::new();
                wedge.move_to((f64::from(cx), f64::from(cy)));
                let steps = ((sweep.abs() / 0.2).ceil() as usize).clamp(4, 36);
                for s in 0..=steps {
                    let a = angle + sweep * (s as f32 / steps as f32);
                    wedge.line_to((f64::from(cx + r * a.cos()), f64::from(cy + r * a.sin())));
                }
                wedge.close_path();
                let sc = Rgba8::from_rgb(chart_series_color(ctx.theme, i));
                ctx.commands.push(DrawCmd::Path {
                    path: wedge,
                    fill: Some(ResolvedPaint::Solid(sc)),
                    stroke: Some((surface, 1.5, false)),
                    opacity,
                });
                angle = end;
            }
            // Side labels
            let mut ly = plot_y + 12.0;
            for (i, cat) in chart.categories.iter().enumerate() {
                let val = values.get(i).copied().unwrap_or(0.0);
                let pct = (val.max(0.0) / total) * 100.0;
                let sc = Rgba8::from_rgb(chart_series_color(ctx.theme, i));
                ctx.commands.push(DrawCmd::FillRect {
                    x: cx + r + 28.0,
                    y: ly,
                    w: 10.0,
                    h: 10.0,
                    radius: 3.0,
                    paint: ResolvedPaint::Solid(sc),
                    opacity,
                    rotation_deg: 0.0,
                });
                ctx.commands.push(DrawCmd::TextLine {
                    text: format!("{cat} ({pct:.0}%)"),
                    x: cx + r + 44.0,
                    baseline_y: ly + 9.0,
                    size_px: 12.5,
                    style: StudioFontStyle::Regular,
                    color: fg,
                    letter_spacing: 0.0,
                    opacity,
                });
                ly += 22.0;
            }
        }
        ChartKind::Bar => {
            let n_cats = chart.categories.len().max(1);
            let n_ser = chart.series.len().max(1);
            let group_h = plot_h / n_cats as f32;
            let bar_h = ((group_h * 0.68) / n_ser as f32).clamp(4.0, 26.0);
            for (c_idx, cat) in chart.categories.iter().enumerate() {
                let gy = plot_y + (c_idx as f32) * group_h;
                ctx.commands.push(DrawCmd::TextLine {
                    text: cat.clone(),
                    x: x + 16.0,
                    baseline_y: gy + group_h * 0.5 + 4.0,
                    size_px: 11.5,
                    style: StudioFontStyle::Regular,
                    color: muted,
                    letter_spacing: 0.0,
                    opacity,
                });
                for (s_idx, s) in chart.series.iter().enumerate() {
                    let v = s.values.get(c_idx).copied().unwrap_or(0.0).max(0.0);
                    let bw_bar = (plot_w * ((v / axis_max) as f32)).clamp(2.0, plot_w);
                    let by_bar = gy + group_h * 0.16 + (s_idx as f32) * (bar_h + 2.0);
                    ctx.commands.push(DrawCmd::FillRect {
                        x: plot_x,
                        y: by_bar,
                        w: bw_bar,
                        h: bar_h,
                        radius: 4.0,
                        paint: ResolvedPaint::Solid(Rgba8::from_rgb(chart_series_color(
                            ctx.theme, s_idx,
                        ))),
                        opacity,
                        rotation_deg: 0.0,
                    });
                }
            }
        }
        ChartKind::Column | ChartKind::Line | ChartKind::Area => {
            // Horizontal gridlines & Y ticks
            for step in 0..=4 {
                let frac = step as f32 / 4.0;
                let gy = plot_y + plot_h * (1.0 - frac);
                ctx.commands.push(DrawCmd::Line {
                    x1: plot_x,
                    y1: gy,
                    x2: plot_x + plot_w,
                    y2: gy,
                    color: border.with_alpha(if step == 0 { 220 } else { 110 }),
                    width: 1.0,
                    dashed: step > 0,
                    opacity,
                });
                let tick_val = axis_max * f64::from(frac);
                let tick_lbl = if tick_val >= 1000.0 {
                    format!("{:.1}k", tick_val / 1000.0)
                } else {
                    format!("{tick_val:.0}")
                };
                ctx.commands.push(DrawCmd::TextLine {
                    text: tick_lbl,
                    x: x + 14.0,
                    baseline_y: gy + 4.0,
                    size_px: 10.5,
                    style: StudioFontStyle::Mono,
                    color: muted,
                    letter_spacing: 0.0,
                    opacity,
                });
            }
            let n_cats = chart.categories.len().max(1);
            let group_w = plot_w / n_cats as f32;
            if matches!(chart.kind, ChartKind::Column) {
                let n_ser = chart.series.len().max(1);
                let bar_w = ((group_w * 0.66) / n_ser as f32).clamp(4.0, 48.0);
                let last_cat_left = chart.categories.last().map_or(plot_x + plot_w, |cat| {
                    let tw = ctx.fonts.measure_width_px(cat, 11.0, StudioFontStyle::Regular);
                    let gx = plot_x + ((n_cats.saturating_sub(1)) as f32) * group_w;
                    (gx + (group_w - tw) * 0.5).clamp(plot_x, (plot_x + plot_w - tw).max(plot_x))
                });
                let mut last_right_x = f32::NEG_INFINITY;
                for (c_idx, cat) in chart.categories.iter().enumerate() {
                    let gx = plot_x + (c_idx as f32) * group_w;
                    let total_bars_w = (n_ser as f32) * bar_w + ((n_ser - 1) as f32) * 3.0;
                    let start_x = gx + (group_w - total_bars_w) * 0.5;
                    for (s_idx, s) in chart.series.iter().enumerate() {
                        let v = s.values.get(c_idx).copied().unwrap_or(0.0).max(0.0);
                        let bh_bar = (plot_h * ((v / axis_max) as f32)).clamp(2.0, plot_h);
                        let bx_bar = start_x + (s_idx as f32) * (bar_w + 3.0);
                        ctx.commands.push(DrawCmd::FillRect {
                            x: bx_bar,
                            y: plot_y + plot_h - bh_bar,
                            w: bar_w,
                            h: bh_bar,
                            radius: 4.0,
                            paint: ResolvedPaint::Solid(Rgba8::from_rgb(chart_series_color(
                                ctx.theme, s_idx,
                            ))),
                            opacity,
                            rotation_deg: 0.0,
                        });
                    }
                    let tw = ctx.fonts.measure_width_px(cat, 11.0, StudioFontStyle::Regular);
                    let lx = (gx + (group_w - tw) * 0.5)
                        .clamp(plot_x, (plot_x + plot_w - tw).max(plot_x));
                    let is_last = c_idx + 1 == n_cats;
                    if lx >= last_right_x + 12.0 && (is_last || lx + tw + 12.0 <= last_cat_left) {
                        ctx.commands.push(DrawCmd::TextLine {
                            text: cat.clone(),
                            x: lx,
                            baseline_y: plot_y + plot_h + 18.0,
                            size_px: 11.0,
                            style: StudioFontStyle::Regular,
                            color: muted,
                            letter_spacing: 0.0,
                            opacity,
                        });
                        last_right_x = lx + tw;
                    }
                }
            } else {
                // Line / Area
                for (s_idx, s) in chart.series.iter().enumerate() {
                    let sc = Rgba8::from_rgb(chart_series_color(ctx.theme, s_idx));
                    let mut line_path = BezPath::new();
                    let mut area_path = BezPath::new();
                    let mut pts = Vec::with_capacity(n_cats);
                    for c_idx in 0..n_cats {
                        let v = s.values.get(c_idx).copied().unwrap_or(0.0).max(0.0);
                        let px = if n_cats == 1 {
                            plot_x + plot_w * 0.5
                        } else {
                            plot_x + plot_w * (c_idx as f32 / (n_cats - 1) as f32)
                        };
                        let py = plot_y + plot_h * (1.0 - (v / axis_max) as f32);
                        pts.push((px, py));
                        if c_idx == 0 {
                            line_path.move_to((f64::from(px), f64::from(py)));
                            area_path.move_to((f64::from(px), f64::from(plot_y + plot_h)));
                            area_path.line_to((f64::from(px), f64::from(py)));
                        } else {
                            line_path.line_to((f64::from(px), f64::from(py)));
                            area_path.line_to((f64::from(px), f64::from(py)));
                        }
                    }
                    if matches!(chart.kind, ChartKind::Area)
                        && let Some(&(last_x, _)) = pts.last()
                    {
                        area_path.line_to((f64::from(last_x), f64::from(plot_y + plot_h)));
                        area_path.close_path();
                        ctx.commands.push(DrawCmd::Path {
                            path: area_path,
                            fill: Some(ResolvedPaint::Solid(sc.with_alpha(52))),
                            stroke: None,
                            opacity,
                        });
                    }
                    ctx.commands.push(DrawCmd::Path {
                        path: line_path,
                        fill: None,
                        stroke: Some((sc, 2.5, false)),
                        opacity,
                    });
                    for (px, py) in pts {
                        ctx.commands.push(DrawCmd::Circle {
                            cx: px,
                            cy: py,
                            r: 4.0,
                            fill: Some(ResolvedPaint::Solid(sc)),
                            stroke: Some((surface, 1.5)),
                            opacity,
                        });
                    }
                }
                let last_cat_left = chart.categories.last().map_or(plot_x + plot_w, |cat| {
                    let tw = ctx.fonts.measure_width_px(cat, 11.0, StudioFontStyle::Regular);
                    let px = if n_cats == 1 {
                        plot_x + plot_w * 0.5
                    } else {
                        plot_x + plot_w
                    };
                    (px - tw * 0.5).clamp(plot_x, (plot_x + plot_w - tw).max(plot_x))
                });
                let mut last_right_x = f32::NEG_INFINITY;
                for (c_idx, cat) in chart.categories.iter().enumerate() {
                    let px = if n_cats == 1 {
                        plot_x + plot_w * 0.5
                    } else {
                        plot_x + plot_w * (c_idx as f32 / (n_cats - 1) as f32)
                    };
                    let tw = ctx.fonts.measure_width_px(cat, 11.0, StudioFontStyle::Regular);
                    let lx = (px - tw * 0.5).clamp(plot_x, (plot_x + plot_w - tw).max(plot_x));
                    let is_last = c_idx + 1 == n_cats;
                    if lx >= last_right_x + 14.0 && (is_last || lx + tw + 14.0 <= last_cat_left) {
                        ctx.commands.push(DrawCmd::TextLine {
                            text: cat.clone(),
                            x: lx,
                            baseline_y: plot_y + plot_h + 18.0,
                            size_px: 11.0,
                            style: StudioFontStyle::Regular,
                            color: muted,
                            letter_spacing: 0.0,
                            opacity,
                        });
                        last_right_x = lx + tw;
                    }
                }
            }
        }
    }
}

fn emit_svg_embed(
    ctx: &mut LayoutCtx<'_>,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    svg: &str,
    opacity: f32,
) {
    let _ = compile_svg_dom_to_commands(svg, x, y, w, h, opacity, ctx.theme, &mut ctx.commands);
}

/// Minimal zero-dep RFC 4648 Base64 decoder (ignores whitespace) for inline PNG/WebP data.
fn decode_base64_clean(raw: &str) -> Option<Vec<u8>> {
    let trimmed = raw
        .trim()
        .strip_prefix("data:image/png;base64,")
        .or_else(|| raw.trim().strip_prefix("data:image/webp;base64,"))
        .unwrap_or(raw.trim());
    let mut out = Vec::with_capacity((trimmed.len() / 4) * 3);
    let mut buf = 0u32;
    let mut bits = 0u8;
    for b in trimmed.bytes() {
        let val = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        };
        buf = (buf << 6) | u32::from(val);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xff) as u8);
        }
    }
    Some(out)
}

#[allow(clippy::too_many_arguments)]
fn build_repeater_instances(
    mode: RepeaterMode,
    count: u32,
    cols: Option<u32>,
    rows: Option<u32>,
    radius: f32,
    spacing_x: f32,
    spacing_y: f32,
    start_angle_deg: f32,
    sweep_deg: f32,
    rotate_items: bool,
    scale_step: f32,
    opacity_step: f32,
) -> Vec<(f32, f32, f32, f32, f32, f32)> {
    match mode {
        RepeaterMode::Radial => {
            let n = count.clamp(1, 128);
            let denom = if (sweep_deg.abs() - 360.0).abs() < 0.5 {
                n as f32
            } else {
                (n.saturating_sub(1)).max(1) as f32
            };
            (0..n)
                .map(|i| {
                    let frac = (i as f32) / denom;
                    let ang = start_angle_deg + sweep_deg * frac;
                    let rad = ang.to_radians();
                    let dx = radius * rad.cos();
                    let dy = radius * rad.sin();
                    let rot = if rotate_items { ang + 90.0 } else { 0.0 };
                    let sc = (1.0 + scale_step * (i as f32)).clamp(0.05, 8.0);
                    let op = (1.0 + opacity_step * (i as f32)).clamp(0.0, 1.0);
                    (dx, dy, rot, sc, sc, op)
                })
                .collect()
        }
        RepeaterMode::Grid => {
            let c = cols.unwrap_or_else(|| ((count as f32).sqrt().ceil() as u32).max(1)).clamp(1, 16);
            let r = rows.unwrap_or_else(|| count.div_ceil(c)).clamp(1, 16);
            let mut out = Vec::with_capacity((c * r) as usize);
            let mut idx = 0u32;
            for ry in 0..r {
                for cx in 0..c {
                    if idx >= count.min(128) {
                        break;
                    }
                    let dx = (cx as f32 - ((c - 1) as f32) * 0.5) * spacing_x;
                    let dy = (ry as f32 - ((r - 1) as f32) * 0.5) * spacing_y;
                    let sc = (1.0 + scale_step * (idx as f32)).clamp(0.05, 8.0);
                    let op = (1.0 + opacity_step * (idx as f32)).clamp(0.0, 1.0);
                    out.push((dx, dy, 0.0, sc, sc, op));
                    idx += 1;
                }
            }
            out
        }
        RepeaterMode::MirrorX => vec![
            (0.0, 0.0, 0.0, 1.0, 1.0, 1.0),
            (0.0, 0.0, 0.0, -1.0, 1.0, (1.0 + opacity_step).clamp(0.0, 1.0)),
        ],
        RepeaterMode::MirrorY => vec![
            (0.0, 0.0, 0.0, 1.0, 1.0, 1.0),
            (0.0, 0.0, 0.0, 1.0, -1.0, (1.0 + opacity_step).clamp(0.0, 1.0)),
        ],
        RepeaterMode::MirrorXy => vec![
            (0.0, 0.0, 0.0, 1.0, 1.0, 1.0),
            (0.0, 0.0, 0.0, -1.0, 1.0, (1.0 + opacity_step).clamp(0.0, 1.0)),
            (0.0, 0.0, 0.0, 1.0, -1.0, (1.0 + opacity_step).clamp(0.0, 1.0)),
            (0.0, 0.0, 0.0, -1.0, -1.0, (1.0 + opacity_step).clamp(0.0, 1.0)),
        ],
    }
}

#[inline]
fn xform_point(
    px: f32,
    py: f32,
    pivot_x: f32,
    pivot_y: f32,
    dx: f32,
    dy: f32,
    rot_deg: f32,
    sx: f32,
    sy: f32,
) -> (f32, f32) {
    let lx = (px - pivot_x) * sx;
    let ly = (py - pivot_y) * sy;
    let rad = rot_deg.to_radians();
    let c = rad.cos();
    let s = rad.sin();
    (
        pivot_x + (lx * c - ly * s) + dx,
        pivot_y + (lx * s + ly * c) + dy,
    )
}

#[allow(clippy::too_many_arguments)]
fn transform_draw_cmd(
    cmd: &DrawCmd,
    pivot_x: f32,
    pivot_y: f32,
    dx: f32,
    dy: f32,
    rot_deg: f32,
    sx: f32,
    sy: f32,
    op_mul: f32,
) -> DrawCmd {
    let affine = Affine::translate((f64::from(pivot_x + dx), f64::from(pivot_y + dy)))
        * Affine::rotate(f64::from(rot_deg).to_radians())
        * Affine::scale_non_uniform(f64::from(sx), f64::from(sy))
        * Affine::translate((-f64::from(pivot_x), -f64::from(pivot_y)));
    let abs_sx = sx.abs().max(0.05);
    let abs_sy = sy.abs().max(0.05);
    let avg_s = (abs_sx + abs_sy) * 0.5;

    match cmd.clone() {
        DrawCmd::FillRect {
            x,
            y,
            w,
            h,
            radius,
            mut paint,
            opacity,
            rotation_deg,
        } => {
            let (ncx, ncy) = xform_point(
                x + w * 0.5,
                y + h * 0.5,
                pivot_x,
                pivot_y,
                dx,
                dy,
                rot_deg,
                sx,
                sy,
            );
            let nw = w * abs_sx;
            let nh = h * abs_sy;
            xform_paint(&mut paint, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            DrawCmd::FillRect {
                x: ncx - nw * 0.5,
                y: ncy - nh * 0.5,
                w: nw,
                h: nh,
                radius: radius * avg_s,
                paint,
                opacity: opacity * op_mul,
                rotation_deg: rotation_deg + rot_deg,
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
            let (ncx, ncy) = xform_point(
                x + w * 0.5,
                y + h * 0.5,
                pivot_x,
                pivot_y,
                dx,
                dy,
                rot_deg,
                sx,
                sy,
            );
            let nw = w * abs_sx;
            let nh = h * abs_sy;
            DrawCmd::StrokeRect {
                x: ncx - nw * 0.5,
                y: ncy - nh * 0.5,
                w: nw,
                h: nh,
                radius: radius * avg_s,
                color,
                width: width * avg_s,
                dash,
                opacity: opacity * op_mul,
                rotation_deg: rotation_deg + rot_deg,
            }
        }
        DrawCmd::BlurredShadow {
            x,
            y,
            w,
            h,
            radius,
            blur,
            color,
        } => {
            let (ncx, ncy) = xform_point(
                x + w * 0.5,
                y + h * 0.5,
                pivot_x,
                pivot_y,
                dx,
                dy,
                rot_deg,
                sx,
                sy,
            );
            let nw = w * abs_sx;
            let nh = h * abs_sy;
            DrawCmd::BlurredShadow {
                x: ncx - nw * 0.5,
                y: ncy - nh * 0.5,
                w: nw,
                h: nh,
                radius: radius * avg_s,
                blur: blur * avg_s,
                color,
            }
        }
        DrawCmd::Circle {
            cx,
            cy,
            r,
            mut fill,
            stroke,
            opacity,
        } => {
            let (ncx, ncy) = xform_point(cx, cy, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            if let Some(ref mut p) = fill {
                xform_paint(p, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            }
            DrawCmd::Circle {
                cx: ncx,
                cy: ncy,
                r: r * avg_s,
                fill,
                stroke: stroke.map(|(c, sw)| (c, sw * avg_s)),
                opacity: opacity * op_mul,
            }
        }
        DrawCmd::Ellipse {
            cx,
            cy,
            rx,
            ry,
            mut fill,
            stroke,
            opacity,
        } => {
            let (ncx, ncy) = xform_point(cx, cy, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            if let Some(ref mut p) = fill {
                xform_paint(p, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            }
            DrawCmd::Ellipse {
                cx: ncx,
                cy: ncy,
                rx: rx * abs_sx,
                ry: ry * abs_sy,
                fill,
                stroke: stroke.map(|(c, sw)| (c, sw * avg_s)),
                opacity: opacity * op_mul,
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
            let (nx1, ny1) = xform_point(x1, y1, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            let (nx2, ny2) = xform_point(x2, y2, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            DrawCmd::Line {
                x1: nx1,
                y1: ny1,
                x2: nx2,
                y2: ny2,
                color,
                width: width * avg_s,
                dashed,
                opacity: opacity * op_mul,
            }
        }
        DrawCmd::Path {
            mut path,
            mut fill,
            stroke,
            opacity,
        } => {
            path.apply_affine(affine);
            if let Some(ref mut p) = fill {
                xform_paint(p, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            }
            DrawCmd::Path {
                path,
                fill,
                stroke: stroke.map(|(c, sw, d)| (c, sw * avg_s, d)),
                opacity: opacity * op_mul,
            }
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
            let (nx, ny) = xform_point(x, baseline_y, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            if rot_deg.abs() > 1e-3 {
                DrawCmd::RotatedText {
                    text,
                    x: nx,
                    baseline_y: ny,
                    size_px: size_px * avg_s,
                    style,
                    color,
                    rotation_deg: rot_deg,
                    opacity: opacity * op_mul,
                }
            } else {
                DrawCmd::TextLine {
                    text,
                    x: nx,
                    baseline_y: ny,
                    size_px: size_px * avg_s,
                    style,
                    color,
                    letter_spacing,
                    opacity: opacity * op_mul,
                }
            }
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
            let (nx, ny) = xform_point(x, baseline_y, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            DrawCmd::RotatedText {
                text,
                x: nx,
                baseline_y: ny,
                size_px: size_px * avg_s,
                style,
                color,
                rotation_deg: rotation_deg + rot_deg,
                opacity: opacity * op_mul,
            }
        }
        DrawCmd::RasterImage {
            x,
            y,
            w,
            h,
            radius,
            png_bytes,
            fit,
            opacity,
        } => {
            let (ncx, ncy) = xform_point(
                x + w * 0.5,
                y + h * 0.5,
                pivot_x,
                pivot_y,
                dx,
                dy,
                rot_deg,
                sx,
                sy,
            );
            let nw = w * abs_sx;
            let nh = h * abs_sy;
            DrawCmd::RasterImage {
                x: ncx - nw * 0.5,
                y: ncy - nh * 0.5,
                w: nw,
                h: nh,
                radius: radius * avg_s,
                png_bytes,
                fit,
                opacity: opacity * op_mul,
            }
        }
        DrawCmd::PushClip { mut path } => {
            path.apply_affine(affine);
            DrawCmd::PushClip { path }
        }
        DrawCmd::PopClip => DrawCmd::PopClip,
        DrawCmd::PushTransform { affine: inner } => {
            let composed = affine * Affine::new(inner);
            DrawCmd::PushTransform {
                affine: composed.as_coeffs(),
            }
        }
        DrawCmd::PopTransform => DrawCmd::PopTransform,
        DrawCmd::StyledPath {
            mut path,
            mut fill,
            fill_rule,
            mut stroke_paint,
            stroke_width,
            stroke_cap,
            stroke_join,
            dash,
            opacity,
        } => {
            path.apply_affine(affine);
            if let Some(ref mut f) = fill {
                xform_paint(f, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            }
            if let Some(ref mut sp) = stroke_paint {
                xform_paint(sp, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            }
            DrawCmd::StyledPath {
                path,
                fill,
                fill_rule,
                stroke_paint,
                stroke_width: stroke_width * avg_s,
                stroke_cap,
                stroke_join,
                dash,
                opacity: opacity * op_mul,
            }
        }
        DrawCmd::PushLayer {
            blend_mode,
            opacity,
            filter,
            mut mask_path,
            mask_luminance,
        } => {
            if let Some(ref mut mp) = mask_path {
                mp.apply_affine(affine);
            }
            DrawCmd::PushLayer {
                blend_mode,
                opacity: opacity * op_mul,
                filter,
                mask_path,
                mask_luminance,
            }
        }
        DrawCmd::PopLayer => DrawCmd::PopLayer,
        DrawCmd::AdjustmentLayer {
            ops,
            mut mask_path,
            blend_mode,
            opacity,
            time_sec,
        } => {
            if let Some(ref mut mp) = mask_path {
                mp.apply_affine(affine);
            }
            DrawCmd::AdjustmentLayer {
                ops,
                mask_path,
                blend_mode,
                opacity: opacity * op_mul,
                time_sec,
            }
        }
        DrawCmd::BeginTrackMatte { matte_kind } => DrawCmd::BeginTrackMatte { matte_kind },
        DrawCmd::TrackMatteContent => DrawCmd::TrackMatteContent,
        DrawCmd::EndTrackMatte => DrawCmd::EndTrackMatte,
        DrawCmd::BeginPerspective25D { spec, bounds } => {
            let (bx, by, bw, bh) = bounds;
            let (ncx, ncy) = xform_point(
                bx + bw * 0.5,
                by + bh * 0.5,
                pivot_x,
                pivot_y,
                dx,
                dy,
                rot_deg,
                sx,
                sy,
            );
            let nw = bw * abs_sx;
            let nh = bh * abs_sy;
            DrawCmd::BeginPerspective25D {
                spec,
                bounds: (ncx - nw * 0.5, ncy - nh * 0.5, nw, nh),
            }
        }
        DrawCmd::EndPerspective25D => DrawCmd::EndPerspective25D,
    }
}

fn shift_rgba_hue_oklch(c: Rgba8, deg: f32) -> Rgba8 {
    let lin = [
        srgb_u8_to_linear(c.r),
        srgb_u8_to_linear(c.g),
        srgb_u8_to_linear(c.b),
    ];
    let mut lch = oklab_to_oklch(linear_rgb_to_oklab(lin));
    lch[2] = (lch[2] + deg).rem_euclid(360.0);
    let out = oklab_to_linear_rgb(oklch_to_oklab(lch));
    Rgba8::new(
        (linear_to_srgb(out[0]).clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        (linear_to_srgb(out[1]).clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        (linear_to_srgb(out[2]).clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
        c.a,
    )
}

#[allow(clippy::too_many_arguments)]
fn xform_paint(
    paint: &mut ResolvedPaint,
    pivot_x: f32,
    pivot_y: f32,
    dx: f32,
    dy: f32,
    rot_deg: f32,
    sx: f32,
    sy: f32,
) {
    match paint {
        ResolvedPaint::Solid(_) | ResolvedPaint::Pattern { .. } => {}
        ResolvedPaint::LinearGradient { x0, y0, x1, y1, .. } => {
            let (nx0, ny0) = xform_point(*x0, *y0, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            let (nx1, ny1) = xform_point(*x1, *y1, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            *x0 = nx0;
            *y0 = ny0;
            *x1 = nx1;
            *y1 = ny1;
        }
        ResolvedPaint::RadialGradient { cx, cy, r, .. } => {
            let (ncx, ncy) = xform_point(*cx, *cy, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            *cx = ncx;
            *cy = ncy;
            *r *= (sx.abs() + sy.abs()) * 0.5;
        }
        ResolvedPaint::ConicGradient {
            cx,
            cy,
            start_angle_deg,
            ..
        } => {
            let (ncx, ncy) = xform_point(*cx, *cy, pivot_x, pivot_y, dx, dy, rot_deg, sx, sy);
            *cx = ncx;
            *cy = ncy;
            *start_angle_deg += rot_deg;
        }
    }
}
