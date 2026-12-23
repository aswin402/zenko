//! OpenType text shaping (`rustybuzz`) + `vello_cpu::peniko::FontData` bridge
//! sharing Zenko's zero-copy system font discovery (`zenko_zcraft::fonts::FontBundle`).

use crate::error::{ZStudioError, ZStudioResult};
use std::sync::{Arc, OnceLock};
use vello_cpu::Glyph;
use vello_cpu::peniko::{Blob, FontData};
use zenko_zcraft::fonts::{FontBundle, LoadedFont};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StudioFontStyle {
    #[default]
    Regular,
    Bold,
    Italic,
    Mono,
}

impl StudioFontStyle {
    pub fn from_flags(bold: bool, italic: bool, mono: bool) -> Self {
        if mono {
            Self::Mono
        } else if bold {
            Self::Bold
        } else if italic {
            Self::Italic
        } else {
            Self::Regular
        }
    }

    pub const fn svg_family(self) -> &'static str {
        match self {
            Self::Mono => "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace",
            _ => "Inter, system-ui, -apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, sans-serif",
        }
    }

    pub const fn svg_weight(self) -> &'static str {
        match self {
            Self::Bold => "700",
            _ => "400",
        }
    }

    pub const fn svg_style(self) -> &'static str {
        match self {
            Self::Italic => "italic",
            _ => "normal",
        }
    }
}

pub struct StudioFontSet {
    pub bundle: FontBundle,
    pub regular_data: FontData,
    pub bold_data: FontData,
    pub italic_data: FontData,
    pub mono_data: FontData,
}

static STUDIO_FONTS: OnceLock<Result<Arc<StudioFontSet>, String>> = OnceLock::new();

impl StudioFontSet {
    pub fn load_cached() -> ZStudioResult<Arc<Self>> {
        let res = STUDIO_FONTS.get_or_init(|| {
            FontBundle::load_system()
                .map(|bundle| {
                    let regular_data = to_font_data(&bundle.regular);
                    let bold_data = to_font_data(&bundle.bold);
                    let italic_data = to_font_data(&bundle.italic);
                    let mono_data = to_font_data(&bundle.mono);
                    Arc::new(Self {
                        bundle,
                        regular_data,
                        bold_data,
                        italic_data,
                        mono_data,
                    })
                })
                .map_err(|e| e.to_string())
        });
        match res {
            Ok(set) => Ok(Arc::clone(set)),
            Err(msg) => Err(ZStudioError::Font {
                message: msg.clone(),
            }),
        }
    }

    pub fn loaded(&self, style: StudioFontStyle) -> &LoadedFont {
        match style {
            StudioFontStyle::Regular => &self.bundle.regular,
            StudioFontStyle::Bold => &self.bundle.bold,
            StudioFontStyle::Italic => &self.bundle.italic,
            StudioFontStyle::Mono => &self.bundle.mono,
        }
    }

    pub fn font_data(&self, style: StudioFontStyle) -> &FontData {
        match style {
            StudioFontStyle::Regular => &self.regular_data,
            StudioFontStyle::Bold => &self.bold_data,
            StudioFontStyle::Italic => &self.italic_data,
            StudioFontStyle::Mono => &self.mono_data,
        }
    }

    pub fn measure_width_px(&self, text: &str, size_px: f32, style: StudioFontStyle) -> f32 {
        self.loaded(style).measure_width_pt(size_px, text)
    }

    /// Deterministic binary-search font-size solver (`@remotion/layout-utils` `fitText` equivalent):
    /// finds the largest font size in `[min_size_px, max_size_px]` whose wrapped lines fit inside
    /// `max_width_px`, optional `max_height_px`, and optional `max_lines` with zero truncation.
    #[allow(clippy::too_many_arguments)]
    pub fn fit_text_size_px(
        &self,
        text: &str,
        max_width_px: f32,
        max_height_px: Option<f32>,
        min_size_px: f32,
        max_size_px: f32,
        line_height_mult: f32,
        max_lines: Option<usize>,
        style: StudioFontStyle,
    ) -> f32 {
        let lo_bound = min_size_px.clamp(8.0, 240.0);
        let hi_bound = max_size_px.clamp(lo_bound, 240.0);
        if text.trim().is_empty() || max_width_px <= 12.0 {
            return lo_bound;
        }
        let lh_mult = line_height_mult.clamp(1.0, 3.0);
        let fits = |sz: f32| -> bool {
            let lines = self.loaded(style).wrap_text(sz, text, max_width_px);
            if let Some(cap) = max_lines
                && cap > 0
                && lines.len() > cap
            {
                return false;
            }
            if lines
                .iter()
                .any(|line| self.measure_width_px(line, sz, style) > max_width_px + 1.0)
            {
                return false;
            }
            if let Some(max_h) = max_height_px {
                let total_h = (lines.len().max(1) as f32) * (sz * lh_mult);
                if total_h > max_h + 1.0 {
                    return false;
                }
            }
            true
        };

        if fits(hi_bound) {
            return hi_bound;
        }
        let mut lo = lo_bound;
        let mut hi = hi_bound;
        for _ in 0..10 {
            let mid = 0.5 * (lo + hi);
            if fits(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    }

    /// Deterministically wraps `text` to `max_width_px`, enforcing optional `max_lines`
    /// with a clean `…` suffix when truncated.
    pub fn wrap_lines(
        &self,
        text: &str,
        size_px: f32,
        max_width_px: f32,
        style: StudioFontStyle,
        max_lines: Option<usize>,
    ) -> (Vec<String>, bool) {
        let mut lines = self.loaded(style).wrap_text(size_px, text, max_width_px);
        let mut truncated = false;
        if let Some(cap) = max_lines
            && cap > 0
            && lines.len() > cap
        {
            lines.truncate(cap);
            if let Some(last) = lines.last_mut() {
                while !last.is_empty()
                    && self.measure_width_px(&format!("{last}…"), size_px, style) > max_width_px
                {
                    last.pop();
                }
                *last = format!("{}…", last.trim_end());
            }
            truncated = true;
        }
        (lines, truncated)
    }

    /// Shapes a single line of text via `rustybuzz` (HarfBuzz OpenType kerning + ligatures)
    /// into positioned `vello_cpu::Glyph` items rooted at `(origin_x, baseline_y)`.
    pub fn shape_line(
        &self,
        text: &str,
        size_px: f32,
        style: StudioFontStyle,
        origin_x: f32,
        baseline_y: f32,
        letter_spacing_px: f32,
    ) -> (Vec<Glyph>, f32) {
        if text.is_empty() {
            return (Vec::new(), 0.0);
        }
        let font = self.loaded(style);
        let Some(face) = rustybuzz::Face::from_slice(&font.bytes, 0) else {
            return (Vec::new(), 0.0);
        };
        let upem = (face.units_per_em() as f32).max(1.0);
        let scale = size_px / upem;

        let mut buf = rustybuzz::UnicodeBuffer::new();
        buf.push_str(text);
        let output = rustybuzz::shape(&face, &[], buf);
        let infos = output.glyph_infos();
        let positions = output.glyph_positions();

        let mut pen_x = origin_x;
        let mut glyphs = Vec::with_capacity(infos.len());
        for (info, pos) in infos.iter().zip(positions.iter()) {
            let x = pen_x + (pos.x_offset as f32) * scale;
            let y = baseline_y - (pos.y_offset as f32) * scale;
            glyphs.push(Glyph {
                id: info.glyph_id,
                x,
                y,
            });
            pen_x += (pos.x_advance as f32) * scale + letter_spacing_px;
        }
        let total_adv = (pen_x - origin_x).max(0.0);
        (glyphs, total_adv)
    }
}

fn to_font_data(font: &LoadedFont) -> FontData {
    let cloned: Arc<Vec<u8>> = Arc::clone(&font.bytes);
    let dyn_bytes: Arc<dyn AsRef<[u8]> + Send + Sync> = cloned;
    FontData::new(Blob::new(dyn_bytes), 0)
}
