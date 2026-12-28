//! OpenType Text-to-Outlines (`TextToPath`) & Custom `.ttf`/`.otf` Font Loading
//! powered directly by `rustybuzz` + `rustybuzz::ttf_parser::OutlineBuilder` (zero extra crates).

use crate::error::{ZStudioError, ZStudioResult};
use crate::text_shape::{StudioFontSet, StudioFontStyle};
use rustybuzz::ttf_parser::{GlyphId, OutlineBuilder};
use vello_cpu::kurbo::{BezPath, Point};

#[derive(Debug, Clone)]
pub struct TextOutlineOptions<'a> {
    pub size_px: f32,
    pub style: StudioFontStyle,
    pub origin_x: f32,
    pub baseline_y: f32,
    pub letter_spacing_px: f32,
    /// Optional raw `.ttf` / `.otf` bytes overriding the default system `StudioFontSet`.
    pub custom_font_bytes: Option<&'a [u8]>,
}

impl Default for TextOutlineOptions<'_> {
    fn default() -> Self {
        Self {
            size_px: 48.0,
            style: StudioFontStyle::Bold,
            origin_x: 0.0,
            baseline_y: 48.0,
            letter_spacing_px: 0.0,
            custom_font_bytes: None,
        }
    }
}

struct KurboGlyphOutline<'a> {
    out: &'a mut BezPath,
    scale: f64,
    tx: f64,
    ty: f64,
}

impl OutlineBuilder for KurboGlyphOutline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.out
            .move_to(Point::new(self.tx + f64::from(x) * self.scale, self.ty - f64::from(y) * self.scale));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.out
            .line_to(Point::new(self.tx + f64::from(x) * self.scale, self.ty - f64::from(y) * self.scale));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.out.quad_to(
            Point::new(self.tx + f64::from(x1) * self.scale, self.ty - f64::from(y1) * self.scale),
            Point::new(self.tx + f64::from(x) * self.scale, self.ty - f64::from(y) * self.scale),
        );
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.out.curve_to(
            Point::new(self.tx + f64::from(x1) * self.scale, self.ty - f64::from(y1) * self.scale),
            Point::new(self.tx + f64::from(x2) * self.scale, self.ty - f64::from(y2) * self.scale),
            Point::new(self.tx + f64::from(x) * self.scale, self.ty - f64::from(y) * self.scale),
        );
    }

    fn close(&mut self) {
        self.out.close_path();
    }
}

/// Shapes `text` with full OpenType kerning & ligatures (`rustybuzz`) and extracts exact vector
/// glyph outlines as a standalone `BezPath` (suitable for SVG export with zero font dependencies,
/// gradient strokes, path booleans, or envelope mesh warps).
pub fn text_to_bez_path(
    text: &str,
    opts: &TextOutlineOptions<'_>,
) -> ZStudioResult<(BezPath, f32)> {
    if text.is_empty() {
        return Ok((BezPath::new(), 0.0));
    }

    let cached_fonts;
    let font_bytes: &[u8] = if let Some(custom) = opts.custom_font_bytes {
        custom
    } else {
        cached_fonts = StudioFontSet::load_cached()?;
        &cached_fonts.loaded(opts.style).bytes
    };

    let face = rustybuzz::Face::from_slice(font_bytes, 0).ok_or_else(|| ZStudioError::Font {
        message: "failed to parse OpenType/TrueType font face for text outlines".into(),
    })?;

    let upem = f64::from(face.units_per_em()).max(1.0);
    let size = f64::from(opts.size_px.clamp(4.0, 512.0));
    let scale = size / upem;

    let mut buf = rustybuzz::UnicodeBuffer::new();
    buf.push_str(text);
    let shaped = rustybuzz::shape(&face, &[], buf);
    let infos = shaped.glyph_infos();
    let positions = shaped.glyph_positions();

    let mut path = BezPath::new();
    let mut pen_x = f64::from(opts.origin_x);
    let base_y = f64::from(opts.baseline_y);

    for (info, pos) in infos.iter().zip(positions.iter()) {
        let gx = pen_x + f64::from(pos.x_offset) * scale;
        let gy = base_y - f64::from(pos.y_offset) * scale;
        let mut builder = KurboGlyphOutline {
            out: &mut path,
            scale,
            tx: gx,
            ty: gy,
        };
        let _ = face.outline_glyph(GlyphId(info.glyph_id as u16), &mut builder);
        pen_x += f64::from(pos.x_advance) * scale + f64::from(opts.letter_spacing_px);
    }

    let advance = (pen_x - f64::from(opts.origin_x)).max(0.0) as f32;
    Ok((path, advance))
}
