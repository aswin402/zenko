//! Direct SIMD `vello_cpu` rasterizer for ZStudio `ResolvedScene` -> `Pixmap`, PNG, and WebP
//! (zero headless browser, zero intermediate SVG round-trip).

use crate::constants::Rgba8;
use crate::error::{ZStudioError, ZStudioResult};
use crate::layout::{DrawCmd, ResolvedScene};
use crate::scene::{ImageFit, ResolvedPaint};
use crate::text_shape::StudioFontSet;
use image_webp::{ColorType as WebpColorType, WebPEncoder};
use std::io::Cursor;
use std::sync::Arc;
use vello_cpu::kurbo::{Affine, Circle, Ellipse, Line, Point, Rect, RoundedRect, Shape, Stroke};
use vello_cpu::peniko::{
    ColorStop, ColorStops, Extend, Gradient, ImageAlphaType, ImageSampler, LinearGradientPosition,
    RadialGradientPosition,
};
use vello_cpu::{
    Image, ImageSource, Level, Pixmap, RasterizerSettings, RenderContext, RenderMode,
    RenderSettings, Resources,
};

/// Reusable CPU rasterizer session (eliminates buffer reallocations across animation frames).
pub struct StudioRasterSession {
    pub ctx: RenderContext,
    pub resources: Resources,
    pub width: u16,
    pub height: u16,
}

impl StudioRasterSession {
    pub fn new(width: u32, height: u32) -> ZStudioResult<Self> {
        let w = u16::try_from(width).map_err(|_| ZStudioError::DimensionLimit {
            message: format!("width {width} exceeds u16 rasterizer limit"),
        })?;
        let h = u16::try_from(height).map_err(|_| ZStudioError::DimensionLimit {
            message: format!("height {height} exceeds u16 rasterizer limit"),
        })?;
        let settings = RenderSettings {
            level: Level::new(),
            num_threads: 0,
        };
        Ok(Self {
            ctx: RenderContext::new_with(w, h, settings),
            resources: Resources::new(),
            width: w,
            height: h,
        })
    }

    /// Renders `scene` into a newly allocated `Pixmap` (reusing `self.ctx` and `self.resources`).
    pub fn render_pixmap(&mut self, scene: &ResolvedScene) -> ZStudioResult<Pixmap> {
        let fonts = StudioFontSet::load_cached()?;
        self.ctx.reset();
        draw_resolved_scene(&mut self.ctx, &mut self.resources, &fonts, scene);
        self.ctx.flush();
        let mut pixmap = Pixmap::new(self.width, self.height);
        self.ctx.render_with(
            &mut pixmap,
            &mut self.resources,
            RasterizerSettings {
                render_mode: RenderMode::OptimizeSpeed,
                ..Default::default()
            },
        );
        Ok(pixmap)
    }
}

/// Renders a `ResolvedScene` directly to a premultiplied RGBA8 `vello_cpu::Pixmap`.
pub fn render_scene_to_pixmap(scene: &ResolvedScene) -> ZStudioResult<Pixmap> {
    let mut session = StudioRasterSession::new(scene.width, scene.height)?;
    session.render_pixmap(scene)
}

/// Renders a `ResolvedScene` directly to lossless PNG bytes.
pub fn render_scene_to_png(scene: &ResolvedScene) -> ZStudioResult<Vec<u8>> {
    let pixmap = render_scene_to_pixmap(scene)?;
    pixmap
        .into_png()
        .map_err(|e| ZStudioError::encode(format!("PNG encoding failed: {e}")))
}

/// Renders a `ResolvedScene` directly to pure-Rust WebP bytes.
pub fn render_scene_to_webp(scene: &ResolvedScene) -> ZStudioResult<Vec<u8>> {
    let pixmap = render_scene_to_pixmap(scene)?;
    let w = u32::from(pixmap.width());
    let h = u32::from(pixmap.height());
    let rgba = pixmap.take_rgba8(ImageAlphaType::Alpha);
    let mut out = Vec::with_capacity((w as usize * h as usize) / 4);
    WebPEncoder::new(&mut out)
        .encode(&rgba, w, h, WebpColorType::Rgba8)
        .map_err(|e| ZStudioError::encode(format!("WebP encoding failed: {e}")))?;
    Ok(out)
}

fn draw_resolved_scene(
    ctx: &mut RenderContext,
    resources: &mut Resources,
    fonts: &StudioFontSet,
    scene: &ResolvedScene,
) {
    for cmd in &scene.commands {
        ctx.set_transform(Affine::IDENTITY);
        ctx.set_paint_transform(Affine::IDENTITY);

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
                ctx.set_paint(color.to_vello_color());
                let rect = Rect::new(
                    f64::from(*x),
                    f64::from(*y),
                    f64::from(*x + *w),
                    f64::from(*y + *h),
                );
                ctx.fill_blurred_rounded_rect(&rect, *radius, (*blur * 0.5).max(1.0));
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
                apply_rotation(ctx, *x + *w * 0.5, *y + *h * 0.5, *rotation_deg);
                apply_paint(ctx, paint, *opacity);
                let rect = Rect::new(
                    f64::from(*x),
                    f64::from(*y),
                    f64::from(*x + *w),
                    f64::from(*y + *h),
                );
                if *radius <= 0.5 {
                    ctx.fill_rect(&rect);
                } else {
                    let rr = RoundedRect::from_rect(rect, f64::from(*radius));
                    ctx.fill_path(&rr.to_path(0.15));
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
                    continue;
                }
                apply_rotation(ctx, *x + *w * 0.5, *y + *h * 0.5, *rotation_deg);
                ctx.set_paint(apply_opacity(*color, *opacity).to_vello_color());
                let mut stroke = Stroke::new(f64::from(*width));
                if !dash.is_empty() {
                    let d64: Vec<f64> = dash.iter().map(|&v| f64::from(v)).collect();
                    stroke = stroke.with_dashes(0.0, d64);
                }
                ctx.set_stroke(stroke);
                let rect = Rect::new(
                    f64::from(*x),
                    f64::from(*y),
                    f64::from(*x + *w),
                    f64::from(*y + *h),
                );
                if *radius <= 0.5 {
                    ctx.stroke_rect(&rect);
                } else {
                    let rr = RoundedRect::from_rect(rect, f64::from(*radius));
                    ctx.stroke_path(&rr.to_path(0.15));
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
                    continue;
                }
                let path = Circle::new((f64::from(*cx), f64::from(*cy)), f64::from(*r)).to_path(0.15);
                if let Some(p) = fill {
                    apply_paint(ctx, p, *opacity);
                    ctx.fill_path(&path);
                }
                if let Some((c, sw)) = stroke {
                    ctx.set_paint(apply_opacity(*c, *opacity).to_vello_color());
                    ctx.set_stroke(Stroke::new(f64::from(*sw)));
                    ctx.stroke_path(&path);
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
                    continue;
                }
                let path = Ellipse::new(
                    (f64::from(*cx), f64::from(*cy)),
                    (f64::from(*rx), f64::from(*ry)),
                    0.0,
                )
                .to_path(0.15);
                if let Some(p) = fill {
                    apply_paint(ctx, p, *opacity);
                    ctx.fill_path(&path);
                }
                if let Some((c, sw)) = stroke {
                    ctx.set_paint(apply_opacity(*c, *opacity).to_vello_color());
                    ctx.set_stroke(Stroke::new(f64::from(*sw)));
                    ctx.stroke_path(&path);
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
                    continue;
                }
                ctx.set_paint(apply_opacity(*color, *opacity).to_vello_color());
                let mut stroke = Stroke::new(f64::from(*width));
                if *dashed {
                    stroke = stroke.with_dashes(0.0, [6.0, 5.0]);
                }
                ctx.set_stroke(stroke);
                let path =
                    Line::new((f64::from(*x1), f64::from(*y1)), (f64::from(*x2), f64::from(*y2)))
                        .to_path(0.15);
                ctx.stroke_path(&path);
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
                if let Some(p) = fill {
                    apply_paint(ctx, p, *opacity);
                    ctx.fill_path(path);
                }
                if let Some((c, sw, dashed)) = stroke {
                    ctx.set_paint(apply_opacity(*c, *opacity).to_vello_color());
                    let mut st = Stroke::new(f64::from(*sw));
                    if *dashed {
                        st = st.with_dashes(0.0, [6.0, 5.0]);
                    }
                    ctx.set_stroke(st);
                    ctx.stroke_path(path);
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
                if *opacity <= 0.001 || text.is_empty() {
                    continue;
                }
                let (glyphs, _) =
                    fonts.shape_line(text, *size_px, *style, *x, *baseline_y, *letter_spacing);
                if glyphs.is_empty() {
                    continue;
                }
                ctx.set_paint(apply_opacity(*color, *opacity).to_vello_color());
                let font_data = fonts.font_data(*style);
                let _ = ctx
                    .glyph_run(resources, font_data)
                    .font_size(*size_px)
                    .fill_glyphs(glyphs.into_iter());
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
                if *opacity <= 0.001 {
                    continue;
                }
                if let Some(img_pm) = decode_embedded_pixmap(png_bytes) {
                    let iw = f64::from(img_pm.width()).max(1.0);
                    let ih = f64::from(img_pm.height()).max(1.0);
                    let bw = f64::from(*w).max(1.0);
                    let bh = f64::from(*h).max(1.0);
                    let scale = match fit {
                        ImageFit::Contain => (bw / iw).min(bh / ih),
                        ImageFit::Cover => (bw / iw).max(bh / ih),
                    };
                    let dx = f64::from(*x) + (bw - iw * scale) * 0.5;
                    let dy = f64::from(*y) + (bh - ih * scale) * 0.5;

                    let rect = Rect::new(
                        f64::from(*x),
                        f64::from(*y),
                        f64::from(*x + *w),
                        f64::from(*y + *h),
                    );
                    let clip_path = RoundedRect::from_rect(rect, f64::from(*radius)).to_path(0.15);
                    ctx.push_layer(Some(&clip_path), None, Some(*opacity), None, None);
                    ctx.set_paint(Image {
                        image: ImageSource::Pixmap(Arc::new(img_pm)),
                        sampler: ImageSampler {
                            x_extend: Extend::Pad,
                            y_extend: Extend::Pad,
                            ..Default::default()
                        },
                    });
                    ctx.set_paint_transform(Affine::translate((dx, dy)) * Affine::scale(scale));
                    ctx.fill_rect(&rect);
                    ctx.pop_layer();
                }
            }
        }
    }
}

fn decode_embedded_pixmap(bytes: &[u8]) -> Option<Pixmap> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Pixmap::from_png(Cursor::new(bytes)).ok();
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        let mut dec = image_webp::WebPDecoder::new(Cursor::new(bytes)).ok()?;
        let (w, h) = dec.dimensions();
        let w16 = u16::try_from(w).ok()?;
        let h16 = u16::try_from(h).ok()?;
        let has_alpha = dec.has_alpha();
        let mut raw = vec![0u8; dec.output_buffer_size()?];
        dec.read_image(&mut raw).ok()?;
        let rgba = if has_alpha {
            raw
        } else {
            let mut out = Vec::with_capacity((w as usize) * (h as usize) * 4);
            for chunk in raw.chunks_exact(3) {
                out.extend_from_slice(&[chunk[0], chunk[1], chunk[2], 255]);
            }
            out
        };
        return Some(Pixmap::from_parts(
            rgba,
            w16,
            h16,
            vello_cpu::PixelMetadata::new(ImageAlphaType::Alpha, has_alpha),
        ));
    }
    None
}

fn apply_rotation(ctx: &mut RenderContext, cx: f32, cy: f32, rotation_deg: f32) {
    if rotation_deg.abs() > 1e-4 {
        let rad = f64::from(rotation_deg).to_radians();
        let cx = f64::from(cx);
        let cy = f64::from(cy);
        ctx.set_transform(
            Affine::translate((cx, cy)) * Affine::rotate(rad) * Affine::translate((-cx, -cy)),
        );
    }
}

fn apply_opacity(c: Rgba8, opacity: f32) -> Rgba8 {
    let a = ((f32::from(c.a) * opacity.clamp(0.0, 1.0)).round()).clamp(0.0, 255.0) as u8;
    c.with_alpha(a)
}

fn apply_paint(ctx: &mut RenderContext, paint: &ResolvedPaint, opacity: f32) {
    match paint {
        ResolvedPaint::Solid(c) => {
            ctx.set_paint(apply_opacity(*c, opacity).to_vello_color());
        }
        ResolvedPaint::LinearGradient {
            x0,
            y0,
            x1,
            y1,
            stops,
        } => {
            let color_stops: Vec<ColorStop> = stops
                .iter()
                .map(|&(off, col)| ColorStop::from((off, apply_opacity(col, opacity).to_vello_color())))
                .collect();
            let grad = Gradient {
                kind: LinearGradientPosition {
                    start: Point::new(f64::from(*x0), f64::from(*y0)),
                    end: Point::new(f64::from(*x1), f64::from(*y1)),
                }
                .into(),
                stops: ColorStops::from(color_stops.as_slice()),
                extend: Extend::Pad,
                ..Default::default()
            };
            ctx.set_paint(grad);
        }
        ResolvedPaint::RadialGradient { cx, cy, r, stops } => {
            let color_stops: Vec<ColorStop> = stops
                .iter()
                .map(|&(off, col)| ColorStop::from((off, apply_opacity(col, opacity).to_vello_color())))
                .collect();
            let center = Point::new(f64::from(*cx), f64::from(*cy));
            let grad = Gradient {
                kind: RadialGradientPosition {
                    start_center: center,
                    start_radius: 0.0,
                    end_center: center,
                    end_radius: r.max(1.0),
                }
                .into(),
                stops: ColorStops::from(color_stops.as_slice()),
                extend: Extend::Pad,
                ..Default::default()
            };
            ctx.set_paint(grad);
        }
    }
}
