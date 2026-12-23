//! PresentationML (`.pptx`) coordinate geometry (EMU <-> PDF points), declarative slide layouts,
//! and lossless parsed deck model.

use serde::{Deserialize, Serialize};

/// Exact ECMA-376 DrawingML unit conversion: `1 inch = 72 pt = 914,400 EMU`, so `1 pt = 12,700 EMU`.
pub const EMU_PER_PT: f64 = 12_700.0;

pub fn pt_to_emu(pt: f32) -> i64 {
    (f64::from(pt) * EMU_PER_PT).round() as i64
}

pub fn emu_to_pt(emu: i64) -> f32 {
    (emu as f64 / EMU_PER_PT) as f32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlideAspect {
    #[default]
    Widescreen16x9,
    Standard4x3,
}

impl SlideAspect {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            Some("4:3" | "4_3" | "standard" | "slide_4_3" | "standard_4x3") => Self::Standard4x3,
            _ => Self::Widescreen16x9,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Widescreen16x9 => "16:9",
            Self::Standard4x3 => "4:3",
        }
    }

    pub fn size_pt(self) -> (f32, f32) {
        match self {
            Self::Widescreen16x9 => (960.0, 540.0),
            Self::Standard4x3 => (720.0, 540.0),
        }
    }

    pub fn size_emu(self) -> (i64, i64) {
        let (w, h) = self.size_pt();
        (pt_to_emu(w), pt_to_emu(h))
    }
}

/// Axis-aligned bounding box in points `(x, y)` from top-left slide corner.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct SlideBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl SlideBox {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    /// Returns overlapping intersection area in `pt^2` if two boxes strictly overlap past `epsilon`.
    pub fn overlap_area(self, other: Self, epsilon: f32) -> f32 {
        let ox = self.right().min(other.right()) - self.x.max(other.x);
        let oy = self.bottom().min(other.bottom()) - self.y.max(other.y);
        if ox > epsilon && oy > epsilon {
            ox * oy
        } else {
            0.0
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlideLayoutKind {
    Title,
    Section,
    #[default]
    Bullets,
    TwoColumn,
    Metrics,
    Table,
    Chart,
    SvgCanvas,
    Image,
    Diagram,
    Code,
    Quote,
}

impl SlideLayoutKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Section => "section",
            Self::Bullets => "bullets",
            Self::TwoColumn => "two_column",
            Self::Metrics => "metrics",
            Self::Table => "table",
            Self::Chart => "chart",
            Self::SvgCanvas => "svg_canvas",
            Self::Image => "image",
            Self::Diagram => "diagram",
            Self::Code => "code",
            Self::Quote => "quote",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlideDiagramKind {
    #[default]
    Timeline,
    Process,
    Funnel,
    Matrix2x2,
}

impl SlideDiagramKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Timeline => "timeline",
            Self::Process => "process",
            Self::Funnel => "funnel",
            Self::Matrix2x2 => "matrix_2x2",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlideDiagramItem {
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metric: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlideDiagramSpec {
    #[serde(default)]
    pub kind: SlideDiagramKind,
    #[serde(default)]
    pub items: Vec<SlideDiagramItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlideTransitionKind {
    Fade,
    Push,
    Wipe,
    Morph,
    Cut,
    Split,
}

impl SlideTransitionKind {
    pub fn parse(raw: Option<&str>) -> Option<Self> {
        match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            Some("fade") => Some(Self::Fade),
            Some("push") => Some(Self::Push),
            Some("wipe") => Some(Self::Wipe),
            Some("morph") => Some(Self::Morph),
            Some("cut") => Some(Self::Cut),
            Some("split") => Some(Self::Split),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fade => "fade",
            Self::Push => "push",
            Self::Wipe => "wipe",
            Self::Morph => "morph",
            Self::Cut => "cut",
            Self::Split => "split",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlideAnimationKind {
    Appear,
    Fade,
    FlyIn,
    Wipe,
}

impl SlideAnimationKind {
    pub fn parse(raw: Option<&str>) -> Option<Self> {
        match raw.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
            Some("appear") => Some(Self::Appear),
            Some("fade") => Some(Self::Fade),
            Some("fly_in" | "flyin" | "fly") => Some(Self::FlyIn),
            Some("wipe") => Some(Self::Wipe),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Appear => "appear",
            Self::Fade => "fade",
            Self::FlyIn => "fly_in",
            Self::Wipe => "wipe",
        }
    }

    /// ECMA-376 PowerPoint `(presetID, presetSubtype)` pair for entrance effects.
    pub fn ecma_preset(self) -> (u32, u32) {
        match self {
            Self::Appear => (1, 0),
            Self::Fade => (10, 0),
            Self::FlyIn => (2, 4), // from bottom
            Self::Wipe => (22, 8), // from left
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlideMetric {
    pub label: String,
    pub value: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlideTableSpec {
    #[serde(default)]
    pub headers: Vec<String>,
    #[serde(default)]
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SlideSpec {
    #[serde(default)]
    pub layout: Option<SlideLayoutKind>,
    #[serde(default)]
    pub kicker: Option<String>,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub bullets: Vec<String>,
    #[serde(default)]
    pub left_title: Option<String>,
    #[serde(default)]
    pub left_items: Vec<String>,
    #[serde(default)]
    pub right_title: Option<String>,
    #[serde(default)]
    pub right_items: Vec<String>,
    #[serde(default)]
    pub metrics: Vec<SlideMetric>,
    #[serde(default)]
    pub table: Option<SlideTableSpec>,
    #[serde(default)]
    pub chart: Option<crate::charts::ChartSpec>,
    /// Optional inline `<svg>` vector diagram compiled directly into natively editable DrawingML shapes
    #[serde(default)]
    pub svg: Option<String>,
    /// Optional local PNG/JPEG/GIF/WebP path embedded cleanly into `ppt/media/` + `<p:pic>`
    #[serde(default)]
    pub image: Option<String>,
    /// Optional caption displayed beneath the embedded slide image
    #[serde(default)]
    pub image_caption: Option<String>,
    /// Optional declarative smart diagram compiled into natively editable DrawingML shapes
    #[serde(default)]
    pub diagram: Option<SlideDiagramSpec>,
    #[serde(default)]
    pub transition: Option<SlideTransitionKind>,
    #[serde(default)]
    pub animation: Option<SlideAnimationKind>,
    #[serde(default)]
    pub animate_by_paragraph: bool,
    #[serde(default)]
    pub code: Option<String>,
    #[serde(default)]
    pub code_language: Option<String>,
    #[serde(default)]
    pub quote: Option<String>,
    #[serde(default)]
    pub quote_author: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

impl SlideSpec {
    /// Deterministically infers the best layout when `layout` is omitted.
    pub fn resolved_layout(&self, index: usize) -> SlideLayoutKind {
        if let Some(kind) = self.layout {
            return kind;
        }
        if self.svg.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            return SlideLayoutKind::SvgCanvas;
        }
        if self.image.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            return SlideLayoutKind::Image;
        }
        if self.diagram.as_ref().is_some_and(|d| !d.items.is_empty()) {
            return SlideLayoutKind::Diagram;
        }
        if self.chart.is_some() {
            return SlideLayoutKind::Chart;
        }
        if self.table.is_some() {
            return SlideLayoutKind::Table;
        }
        if !self.metrics.is_empty() {
            return SlideLayoutKind::Metrics;
        }
        if self.code.as_deref().is_some_and(|c| !c.trim().is_empty()) {
            return SlideLayoutKind::Code;
        }
        if self.quote.as_deref().is_some_and(|q| !q.trim().is_empty()) {
            return SlideLayoutKind::Quote;
        }
        if !self.left_items.is_empty() || !self.right_items.is_empty() {
            return SlideLayoutKind::TwoColumn;
        }
        if index == 0 && self.bullets.is_empty() {
            return SlideLayoutKind::Title;
        }
        if self.bullets.is_empty() && self.subtitle.is_some() {
            return SlideLayoutKind::Section;
        }
        SlideLayoutKind::Bullets
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PptxCreateSpec {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub aspect: Option<String>,
    #[serde(default = "default_true")]
    pub slide_numbers: bool,
    #[serde(default)]
    pub default_transition: Option<SlideTransitionKind>,
    #[serde(default)]
    pub default_animation: Option<SlideAnimationKind>,
    #[serde(default)]
    pub markdown: Option<String>,
    #[serde(default)]
    pub slides: Vec<SlideSpec>,
    #[serde(default)]
    pub variables: Option<serde_json::Value>,
    /// Optional corporate `.pptx` template bytes whose SlideMaster, SlideLayouts, and Theme are cloned intact.
    #[serde(skip)]
    pub template_pptx: Option<Vec<u8>>,
}

fn default_true() -> bool {
    true
}

impl Default for PptxCreateSpec {
    fn default() -> Self {
        Self {
            title: None,
            subtitle: None,
            author: None,
            theme: None,
            aspect: None,
            slide_numbers: true,
            default_transition: None,
            default_animation: None,
            markdown: None,
            slides: Vec::new(),
            variables: None,
            template_pptx: None,
        }
    }
}

// ── Lossless Parsed Presentation Model (Inspect / Validate / PDF Render) ─────

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedShape {
    pub shape_id: u32,
    pub name: String,
    pub bounds: SlideBox,
    pub is_title: bool,
    pub is_mono: bool,
    pub is_card: bool,
    pub is_accent_fill: bool,
    pub font_size_pt: f32,
    pub paragraphs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geom_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_hex: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_hex: Option<String>,
    #[serde(default)]
    pub stroke_width_pt: f32,
    #[serde(default)]
    pub is_connector: bool,
    #[serde(default)]
    pub flip_h: bool,
    #[serde(default)]
    pub flip_v: bool,
    #[serde(default)]
    pub arrow_end: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_points: Vec<(f32, f32)>,
    #[serde(default)]
    pub custom_closed: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedSlideTable {
    pub bounds: SlideBox,
    pub rows: Vec<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedSlideChart {
    pub bounds: SlideBox,
    pub chart: crate::charts::ChartSpec,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedSlideImage {
    pub bounds: SlideBox,
    pub media_path: String,
    pub ext: String,
    #[serde(skip)]
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParsedSlide {
    pub index: usize,
    pub xml_path: String,
    pub notes_xml_path: Option<String>,
    pub shapes: Vec<ParsedShape>,
    pub tables: Vec<ParsedSlideTable>,
    #[serde(default)]
    pub charts: Vec<ParsedSlideChart>,
    #[serde(default)]
    pub images: Vec<ParsedSlideImage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transition: Option<String>,
    pub notes: Option<String>,
}

impl ParsedSlide {
    pub fn title_text(&self) -> Option<String> {
        self.shapes
            .iter()
            .find(|s| s.is_title && !s.paragraphs.is_empty())
            .or_else(|| self.shapes.iter().find(|s| !s.paragraphs.is_empty()))
            .map(|s| s.paragraphs.join(" ").trim().to_string())
            .filter(|t| !t.is_empty())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DeckModel {
    pub title: Option<String>,
    pub author: Option<String>,
    pub slide_width_pt: f32,
    pub slide_height_pt: f32,
    pub slides: Vec<ParsedSlide>,
}
