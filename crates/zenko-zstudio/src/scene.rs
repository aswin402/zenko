//! Unified declarative Scene Graph IR shared across ZStudio static images, SVGs,
//! deterministic diagrams, and animated motion-graphics video frames.

use crate::anime_motion::{Camera2D, SplitTextMode, SplitTextPreset, StaggerSpec};
use crate::compositor::{
    CinemaFxOp, Perspective25DSpec, ShapeOperator, TextAnimatorSpec, TrackMatteKind,
};
use crate::constants::{
    DEFAULT_CANVAS_HEIGHT, DEFAULT_CANVAS_WIDTH, MAX_CANVAS_DIM, MAX_CANVAS_PIXELS,
    MIN_CANVAS_DIM, Rgba8, resolve_canvas_preset,
};
use crate::engine3d::Scene3DSpec;
use crate::error::{ZStudioError, ZStudioResult};
use crate::photo_ops::BlendMode;
use crate::vector::{
    EnvelopeWarpSpec, HalftoneShape, StrokeCap, StrokeJoin, VectorFillRule, VectorFilterSpec,
    VectorPatternKind, VectorPatternSpec, WidthProfileStop,
};
use crate::vector_ops::{PathBooleanOp, RepeaterMode};
use crate::vfx::{MaskRevealKind, ParticlePreset, ParticleShape};
use serde::{Deserialize, Serialize};
use zenko_zcraft::charts::ChartSpec;
use zenko_zcraft::constants::{DEFAULT_DECK_THEME_ID, DocumentTheme, resolve_theme};

/// Top-level specification for rendering a single ZStudio visual canvas (SVG / PNG / WebP).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StudioCanvasSpec {
    /// Named preset (`og_card`, `hd_1080p`, `hd_720p`, `square`, `portrait_reel`, `diagram`, etc.).
    #[serde(default)]
    pub preset: Option<String>,
    /// Explicit pixel width (overrides `preset`).
    #[serde(default)]
    pub width: Option<u32>,
    /// Explicit pixel height (overrides `preset`).
    #[serde(default)]
    pub height: Option<u32>,
    /// Shared Zenko 60/30/10 theme ID (defaults to `obsidian_vermilion`).
    #[serde(default)]
    pub theme: Option<String>,
    /// Optional document/SVG `<title>` metadata.
    #[serde(default)]
    pub title: Option<String>,
    /// Canvas background (solid, gradient, dot-grid, or line-grid).
    #[serde(default)]
    pub background: Option<BackgroundSpec>,
    /// Outer padding in pixels around `root` (defaults to `48.0`).
    #[serde(default)]
    pub padding: Option<f32>,
    /// Primary Flexbox/Grid/Stack root node.
    #[serde(default)]
    pub root: Option<SceneNode>,
    /// Optional absolute/composited layers drawn after `root` (useful for overlays, watermarks, diagrams).
    #[serde(default)]
    pub layers: Vec<SceneNode>,
    /// Optional virtual 2D camera (pan, zoom, rotation, procedural Simplex camera shake).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<Camera2D>,
    /// Optional evaluation timestamp in seconds (used by procedural camera shake, particles, SplitText, Viewport3D).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_sec: Option<f64>,
}

impl StudioCanvasSpec {
    pub fn resolve_dimensions(&self) -> ZStudioResult<(u32, u32)> {
        let preset = self.preset.as_deref().and_then(resolve_canvas_preset);
        let w = self
            .width
            .or_else(|| preset.map(|p| p.width))
            .unwrap_or(DEFAULT_CANVAS_WIDTH);
        let h = self
            .height
            .or_else(|| preset.map(|p| p.height))
            .unwrap_or(DEFAULT_CANVAS_HEIGHT);
        if !(MIN_CANVAS_DIM..=MAX_CANVAS_DIM).contains(&w)
            || !(MIN_CANVAS_DIM..=MAX_CANVAS_DIM).contains(&h)
        {
            return Err(ZStudioError::DimensionLimit {
                message: format!(
                    "canvas {w}x{h} outside allowed range {MIN_CANVAS_DIM}..={MAX_CANVAS_DIM}"
                ),
            });
        }
        if u64::from(w) * u64::from(h) > MAX_CANVAS_PIXELS {
            return Err(ZStudioError::DimensionLimit {
                message: format!("canvas {w}x{h} exceeds max pixel budget ({MAX_CANVAS_PIXELS})"),
            });
        }
        Ok((w, h))
    }

    pub fn resolve_theme_ref(&self) -> &'static DocumentTheme {
        resolve_theme(self.theme.as_deref().or(Some(DEFAULT_DECK_THEME_ID)))
    }

    /// Recursively visits every embedded `SceneNode::Viewport3D` inside `root` and `layers`.
    pub fn visit_viewport_3d_mut<E, F>(&mut self, mut f: F) -> Result<(), E>
    where
        F: FnMut(&mut Scene3DSpec) -> Result<(), E>,
    {
        if let Some(root) = self.root.as_mut() {
            root.visit_viewport_3d_mut(&mut f)?;
        }
        for layer in &mut self.layers {
            layer.visit_viewport_3d_mut(&mut f)?;
        }
        Ok(())
    }
}

/// Declarative canvas background style.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum BackgroundSpec {
    Solid {
        color: String,
    },
    LinearGradient {
        #[serde(default = "default_grad_angle")]
        angle_deg: f32,
        stops: Vec<GradientStopSpec>,
    },
    RadialGradient {
        #[serde(default = "default_half")]
        cx: f32,
        #[serde(default = "default_half")]
        cy: f32,
        #[serde(default = "default_radial_r")]
        radius: f32,
        stops: Vec<GradientStopSpec>,
    },
    DotGrid {
        #[serde(default = "default_bg_token")]
        color: String,
        #[serde(default = "default_border_token")]
        dot_color: String,
        #[serde(default = "default_grid_spacing")]
        spacing: f32,
        #[serde(default = "default_dot_radius")]
        dot_radius: f32,
    },
    LineGrid {
        #[serde(default = "default_bg_token")]
        color: String,
        #[serde(default = "default_border_token")]
        line_color: String,
        #[serde(default = "default_grid_spacing")]
        spacing: f32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GradientStopSpec {
    pub offset: f32,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum PaintSpec {
    Color(String),
    Gradient(GradientPaintSpec),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum GradientPaintSpec {
    Linear {
        #[serde(default = "default_grad_angle")]
        angle_deg: f32,
        stops: Vec<GradientStopSpec>,
    },
    Radial {
        #[serde(default = "default_half")]
        cx: f32,
        #[serde(default = "default_half")]
        cy: f32,
        #[serde(default = "default_radial_r")]
        radius: f32,
        stops: Vec<GradientStopSpec>,
    },
    Conic {
        #[serde(default = "default_half")]
        cx: f32,
        #[serde(default = "default_half")]
        cy: f32,
        #[serde(default)]
        start_angle_deg: f32,
        stops: Vec<GradientStopSpec>,
    },
    Pattern {
        #[serde(flatten)]
        pattern: VectorPatternSpec,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlexAlign {
    #[default]
    Stretch,
    Start,
    Center,
    End,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlexJustify {
    #[default]
    Start,
    Center,
    End,
    Between,
    Around,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ShadowSpec {
    #[serde(default)]
    pub dx: f32,
    #[serde(default = "default_shadow_dy")]
    pub dy: f32,
    #[serde(default = "default_shadow_blur")]
    pub blur: f32,
    #[serde(default = "default_shadow_alpha")]
    pub alpha: f32,
}

impl Default for ShadowSpec {
    fn default() -> Self {
        Self {
            dx: 0.0,
            dy: 8.0,
            blur: 18.0,
            alpha: 0.35,
        }
    }
}

/// Optional common box/transform properties available on any layout or vector node.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BoxStyle {
    /// Explicit absolute X position (when placed inside `layers` or `Stack`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    /// Explicit absolute Y position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    /// Explicit fixed width in pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
    /// Explicit fixed height in pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f32>,
    /// Flex grow weight inside `Row` or `Column`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flex: Option<f32>,
    /// Inner padding (uniform).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<f32>,
    /// Corner radius (or radial orbit radius on `SceneNode::Repeater`) in pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f32>,
    /// Background paint (`"surface"`, `"#141417"`, or gradient).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<PaintSpec>,
    /// Stroke color token/hex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke: Option<String>,
    /// Stroke width in pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_width: Option<f32>,
    /// Optional drop shadow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow: Option<ShadowSpec>,
    /// Opacity `[0.0, 1.0]` (defaults to `1.0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<f32>,
    /// Rotation around element center in degrees (for motion graphics & decorative shapes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rotation_deg: Option<f32>,
    /// Scale multiplier around element pivot (`1.0` default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    /// Independent horizontal scale multiplier (composes with `scale`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_x: Option<f32>,
    /// Independent vertical scale multiplier (composes with `scale`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale_y: Option<f32>,
    /// Horizontal skew in degrees around element pivot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skew_x_deg: Option<f32>,
    /// Vertical skew in degrees around element pivot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skew_y_deg: Option<f32>,
    /// Normalized transform pivot X in `[0.0, 1.0]` (`0.5` = center).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_x: Option<f32>,
    /// Normalized transform pivot Y in `[0.0, 1.0]` (`0.5` = center).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_y: Option<f32>,
    /// Optional semantic ID for targeting/animation in Phase 2/3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Auto-fit text font size inside its container via deterministic binary search (`fitText`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fit_text: bool,
    /// Minimum font size floor in pixels when `fit_text` is enabled (defaults to `12.0`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_font_size: Option<f32>,
    /// W3C/Photoshop compositing blend mode applied to this node/layer (`multiply`, `screen`, `overlay`, etc.).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blend_mode: Option<BlendMode>,
    /// Optional SVG/Vello live filter (`gaussian_blur`, `drop_shadow`, `offset`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<VectorFilterSpec>,
    /// Optional gradient/pattern stroke paint (takes precedence over solid `stroke` color).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_paint: Option<PaintSpec>,
    /// Stroke line cap (`round`, `butt`, `square`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_cap: Option<StrokeCap>,
    /// Stroke line join (`round`, `miter`, `bevel`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_join: Option<StrokeJoin>,
    /// Optional explicit stroke dash pattern in pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stroke_dash: Option<Vec<f32>>,
    /// Path fill rule (`non_zero` or `even_odd`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill_rule: Option<VectorFillRule>,
    /// Container-relative CSS inset offsets (`position: absolute` inside `Stack`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inset_left: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inset_top: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inset_right: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub inset_bottom: Option<f32>,
}

impl BoxStyle {
    pub const fn has_inset(&self) -> bool {
        self.inset_left.is_some()
            || self.inset_top.is_some()
            || self.inset_right.is_some()
            || self.inset_bottom.is_some()
    }
}

/// Declarative visual modes for `SceneNode::AudioVisualizer` (FFT spectrum / waveform / radial).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioVisualizerStyle {
    #[default]
    Bars,
    Waveform,
    RadialRing,
}

/// Declarative device chrome presets for `SceneNode::DeviceMockup`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceFrameKind {
    #[default]
    MacosWindow,
    BrowserFrame,
    IphonePro,
    Ipad,
    TerminalPro,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalEntry {
    /// Command line (rendered after prompt `$ `).
    pub command: String,
    /// Multi-line stdout/result text.
    #[serde(default)]
    pub output: Option<String>,
    /// Highlight output in accent tint (e.g. success/summary line).
    #[serde(default)]
    pub accent_output: bool,
}

/// Declarative Scene Graph node (`#[serde(tag = "kind", rename_all = "snake_case")]`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SceneNode {
    Row {
        #[serde(default)]
        gap: Option<f32>,
        #[serde(default)]
        align: FlexAlign,
        #[serde(default)]
        justify: FlexJustify,
        #[serde(flatten)]
        style: BoxStyle,
        #[serde(default)]
        children: Vec<SceneNode>,
    },
    Column {
        #[serde(default)]
        gap: Option<f32>,
        #[serde(default)]
        align: FlexAlign,
        #[serde(default)]
        justify: FlexJustify,
        #[serde(flatten)]
        style: BoxStyle,
        #[serde(default)]
        children: Vec<SceneNode>,
    },
    Grid {
        #[serde(default = "default_grid_cols")]
        columns: usize,
        #[serde(default)]
        gap: Option<f32>,
        #[serde(flatten)]
        style: BoxStyle,
        #[serde(default)]
        children: Vec<SceneNode>,
    },
    Stack {
        #[serde(flatten)]
        style: BoxStyle,
        #[serde(default)]
        children: Vec<SceneNode>,
    },
    Card {
        #[serde(default)]
        eyebrow: Option<String>,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        subtitle: Option<String>,
        #[serde(default)]
        accent_bar: bool,
        #[serde(default)]
        gap: Option<f32>,
        #[serde(flatten)]
        style: BoxStyle,
        #[serde(default)]
        children: Vec<SceneNode>,
    },
    Spacer {
        #[serde(default)]
        width: Option<f32>,
        #[serde(default)]
        height: Option<f32>,
        #[serde(default)]
        flex: Option<f32>,
    },
    Text {
        text: String,
        #[serde(default)]
        size: Option<f32>,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        italic: bool,
        #[serde(default)]
        mono: bool,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        align: TextAlign,
        #[serde(default)]
        line_height: Option<f32>,
        #[serde(default)]
        max_lines: Option<usize>,
        #[serde(default)]
        letter_spacing: Option<f32>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    Badge {
        text: String,
        #[serde(default)]
        accent: bool,
        #[serde(default)]
        size: Option<f32>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    StatTile {
        label: String,
        value: String,
        #[serde(default)]
        delta: Option<String>,
        #[serde(default)]
        accent: bool,
        #[serde(default)]
        sparkline: Vec<f64>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    ProgressBar {
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        value_label: Option<String>,
        /// Fraction in `[0.0, 1.0]`.
        progress: f32,
        #[serde(flatten)]
        style: BoxStyle,
    },
    CodeBlock {
        code: String,
        #[serde(default)]
        language: Option<String>,
        #[serde(default)]
        filename: Option<String>,
        #[serde(default = "default_true")]
        line_numbers: bool,
        #[serde(default)]
        highlight_lines: Vec<usize>,
        #[serde(default)]
        font_size: Option<f32>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    Terminal {
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        prompt: Option<String>,
        #[serde(default)]
        entries: Vec<TerminalEntry>,
        #[serde(default)]
        font_size: Option<f32>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    Rect {
        #[serde(default)]
        dash: Vec<f32>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        #[serde(flatten)]
        style: BoxStyle,
    },
    Ellipse {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        #[serde(flatten)]
        style: BoxStyle,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        #[serde(default)]
        arrow_end: bool,
        #[serde(default)]
        arrow_start: bool,
        #[serde(default)]
        dashed: bool,
        #[serde(flatten)]
        style: BoxStyle,
    },
    Path {
        /// SVG `d` command string (`M/L/C/Q/A/Z`).
        d: String,
        /// Optional target SVG `d` path for smooth arc-length shape morphing.
        #[serde(default)]
        morph_to: Option<String>,
        /// Shape morph blend factor `[0.0, 1.0]` when `morph_to` is set.
        #[serde(default)]
        morph_progress: Option<f32>,
        /// Optional parametric trim `[0.0, 1.0]` for stroke draw-on effects.
        #[serde(default)]
        trim_start: Option<f32>,
        #[serde(default)]
        trim_end: Option<f32>,
        /// Optional EffectCraft procedural shape operator stack (`trim_paths`, `round_corners`,
        /// `pucker_bloat`, `twist`, `zig_zag`, `wiggle_paths`, `path_repeater`).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        operators: Vec<ShapeOperator>,
        /// Evaluation time in seconds for animated shape operators (auto-filled during timeline renders).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        time_sec: Option<f32>,
        /// When set, expands the stroke of `d` into a filled vector outline (`kurbo::stroke`).
        #[serde(default)]
        expand_stroke_px: Option<f32>,
        #[serde(default)]
        dashed: bool,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Exact pure-Rust planar pathfinder boolean (`unite`, `subtract`, `intersect`, `exclude`)
    /// with optional parallel offset, Schneider cubic refitting (`smooth_tol`), & stroke expansion.
    PathBoolean {
        #[serde(default)]
        op: PathBooleanOp,
        paths: Vec<String>,
        #[serde(default)]
        offset_px: Option<f32>,
        #[serde(default)]
        simplify_px: Option<f32>,
        #[serde(default)]
        smooth_tol: Option<f32>,
        #[serde(default)]
        expand_stroke_px: Option<f32>,
        #[serde(default)]
        dashed: bool,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Declarative vector repeater (`radial`, `grid`, `mirror_x`, `mirror_y`, `mirror_xy`) for
    /// symmetrical logos, emblems, gears, starbursts, and geometric patterns.
    Repeater {
        #[serde(default)]
        mode: RepeaterMode,
        #[serde(default = "default_repeater_count")]
        count: u32,
        #[serde(default)]
        cols: Option<u32>,
        #[serde(default)]
        rows: Option<u32>,
        #[serde(default)]
        spacing_x: Option<f32>,
        #[serde(default)]
        spacing_y: Option<f32>,
        #[serde(default)]
        center_x: Option<f32>,
        #[serde(default)]
        center_y: Option<f32>,
        #[serde(default)]
        start_angle_deg: Option<f32>,
        #[serde(default = "default_full_sweep")]
        sweep_deg: f32,
        #[serde(default = "default_true")]
        rotate_items: bool,
        #[serde(default)]
        scale_step: Option<f32>,
        #[serde(default)]
        opacity_step: Option<f32>,
        child: Box<SceneNode>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Curved / circular / arched typography placed along any SVG `d` Bezier path.
    TextOnPath {
        text: String,
        d: String,
        #[serde(default)]
        size: Option<f32>,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        italic: bool,
        #[serde(default)]
        mono: bool,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        letter_spacing: Option<f32>,
        /// Normalized starting position along path `[0.0, 1.0]`.
        #[serde(default)]
        start_offset: Option<f32>,
        /// Normal shift perpendicular to path in pixels (`< 0` lifts above path).
        #[serde(default)]
        baseline_shift: Option<f32>,
        #[serde(default)]
        align: TextAlign,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Stateless, frame-seekable procedural particle emitter (`confetti`, `snow`, `sparks`,
    /// `stars`, `bokeh`, `bubbles`, `float_text`, `embers`).
    Particles {
        #[serde(default)]
        preset: ParticlePreset,
        #[serde(default)]
        shape: Option<ParticleShape>,
        #[serde(default = "default_particle_count")]
        count: u32,
        /// Explicit evaluation timestamp in seconds (auto-populated from timeline `global_sec` during animation).
        #[serde(default)]
        time_sec: Option<f32>,
        #[serde(default = "default_one_f32")]
        speed: f32,
        #[serde(default)]
        gravity: Option<f32>,
        #[serde(default = "default_one_f32")]
        size_scale: f32,
        #[serde(default = "default_particle_seed")]
        seed: u64,
        #[serde(default)]
        colors: Vec<String>,
        #[serde(default)]
        glyph: Option<String>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Animated clip-mask / track-matte container clipping its children to an arbitrary SVG
    /// `mask_path` or built-in `MaskRevealKind` (`wipe_left`, `circle_iris`, `rounded_rect`, etc.)
    /// driven by `progress` (`[0.0, 1.0]`, animatable via `MotionProperty::Progress`).
    MaskedGroup {
        #[serde(default)]
        mask_path: Option<String>,
        #[serde(default)]
        reveal: Option<MaskRevealKind>,
        #[serde(default)]
        progress: Option<f32>,
        #[serde(flatten)]
        style: BoxStyle,
        #[serde(default)]
        children: Vec<SceneNode>,
    },
    /// Smoothly animated KPI / metric counter (rolls from `from` -> `to` via `progress`).
    AnimatedCounter {
        #[serde(default)]
        from: f64,
        to: f64,
        /// Optional explicit progress `[0.0, 1.0]` (defaults to `1.0` for static renders; driven by `MotionProperty::Progress`).
        #[serde(default)]
        progress: Option<f32>,
        #[serde(default)]
        prefix: Option<String>,
        #[serde(default)]
        suffix: Option<String>,
        #[serde(default)]
        decimals: Option<u8>,
        #[serde(default = "default_true")]
        thousands_sep: bool,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        size: Option<f32>,
        #[serde(default)]
        accent: bool,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Declarative vector device frame (`macos_window`, `browser_frame`, `iphone_pro`, `ipad`, `terminal_pro`).
    DeviceMockup {
        #[serde(default)]
        frame: DeviceFrameKind,
        #[serde(default)]
        title: Option<String>,
        #[serde(default)]
        url: Option<String>,
        #[serde(flatten)]
        style: BoxStyle,
        #[serde(default)]
        children: Vec<SceneNode>,
    },
    /// Dimmed surround spotlight + crisp accent highlight ring + floating callout pill over a target rectangle.
    SpotlightCallout {
        target_x: f32,
        target_y: f32,
        target_w: f32,
        target_h: f32,
        #[serde(default)]
        dim_opacity: Option<f32>,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        ring_width: Option<f32>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Audio-reactive Radix-2 FFT spectrum / waveform / radial visualizer (auto-synced to audio or Simplex fallback).
    AudioVisualizer {
        #[serde(default)]
        style_kind: AudioVisualizerStyle,
        #[serde(default)]
        bars: Option<usize>,
        /// Optional normalized `[0.0, 1.0]` bar amplitudes (auto-filled per frame from FFT when empty).
        #[serde(default)]
        values: Vec<f32>,
        #[serde(default = "default_true")]
        accent: bool,
        #[serde(default = "default_true")]
        mirror: bool,
        #[serde(flatten)]
        style: BoxStyle,
    },
    Chart {
        chart: ChartSpec,
        #[serde(flatten)]
        style: BoxStyle,
    },
    QrCode {
        data: String,
        #[serde(default)]
        caption: Option<String>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    SvgEmbed {
        /// Inline `<svg>...</svg>` markup compiled via pure-Rust SVG parser.
        svg: String,
        #[serde(flatten)]
        style: BoxStyle,
    },
    Image {
        /// Base64-encoded PNG/WebP bytes (or pre-decoded path resolved by tool layer).
        #[serde(default)]
        png_base64: Option<String>,
        #[serde(default)]
        fit: ImageFit,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Hierarchical 2D affine transform group (bones/rigs, nested rotation/scale/skew pivots).
    TransformGroup {
        #[serde(flatten)]
        style: BoxStyle,
        #[serde(default)]
        children: Vec<SceneNode>,
    },
    /// Anime.js v4 kinetic typography (`chars`, `words`, or `lines` with staggered spring/wave/scramble presets).
    SplitText {
        text: String,
        #[serde(default)]
        mode: SplitTextMode,
        #[serde(default)]
        preset: SplitTextPreset,
        #[serde(default)]
        progress: Option<f32>,
        #[serde(default)]
        size: Option<f32>,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        italic: bool,
        #[serde(default)]
        mono: bool,
        #[serde(default)]
        color: Option<String>,
        #[serde(default)]
        align: TextAlign,
        #[serde(default)]
        stagger: Option<StaggerSpec>,
        #[serde(default)]
        distance_px: Option<f32>,
        #[serde(default)]
        time_sec: Option<f32>,
        /// Optional EffectCraft per-character/word/line Range & Wiggly Selector animator.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        animator: Option<TextAnimatorSpec>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Live pure-Rust 3D PBR / CelToon / Clay / Wireframe viewport embedded inside any 2D scene or video.
    Viewport3D {
        scene_3d: Box<Scene3DSpec>,
        #[serde(default)]
        time_sec: Option<f32>,
        #[serde(default)]
        fit: ImageFit,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Parametric Star polygon with optional rounded corners.
    Star {
        #[serde(default)]
        cx: Option<f32>,
        #[serde(default)]
        cy: Option<f32>,
        #[serde(default = "default_star_points")]
        points: u32,
        #[serde(default = "default_outer_r")]
        outer_r: f32,
        #[serde(default = "default_inner_r")]
        inner_r: f32,
        #[serde(default)]
        corner_radius: f32,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Parametric Regular Polygon (`sides >= 3`) with optional rounded corners.
    Polygon {
        #[serde(default)]
        cx: Option<f32>,
        #[serde(default)]
        cy: Option<f32>,
        #[serde(default = "default_poly_sides")]
        sides: u32,
        #[serde(default = "default_outer_r")]
        radius: f32,
        #[serde(default)]
        corner_radius: f32,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Parametric exact cubic-Bézier Arc, Pie Wedge, or Donut Ring segment.
    Arc {
        #[serde(default)]
        cx: Option<f32>,
        #[serde(default)]
        cy: Option<f32>,
        #[serde(default = "default_outer_r")]
        outer_r: f32,
        #[serde(default)]
        inner_r: f32,
        #[serde(default)]
        start_angle_deg: f32,
        #[serde(default = "default_arc_end")]
        end_angle_deg: f32,
        #[serde(default)]
        pie: bool,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Smooth cubic-fitted Archimedean or logarithmic Spiral vector path.
    Spiral {
        #[serde(default)]
        cx: Option<f32>,
        #[serde(default)]
        cy: Option<f32>,
        #[serde(default = "default_spiral_turns")]
        turns: f32,
        #[serde(default = "default_spiral_in")]
        inner_r: f32,
        #[serde(default = "default_outer_r")]
        outer_r: f32,
        #[serde(default = "default_one_f32")]
        growth: f32,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Clean parametric single or double-headed vector Arrow polygon.
    Arrow {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        #[serde(default = "default_arrow_shaft")]
        shaft_width: f32,
        #[serde(default = "default_arrow_head_len")]
        head_length: f32,
        #[serde(default = "default_arrow_head_w")]
        head_width: f32,
        #[serde(default)]
        double_headed: bool,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// VectorCraft Width Tool: variable-width calligraphic stroke outline along any SVG `d` path.
    VariableStroke {
        d: String,
        #[serde(default)]
        widths: Vec<WidthProfileStop>,
        #[serde(default)]
        cap: StrokeCap,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Non-linear 2D envelope mesh warp (`arc`, `arch`, `flag`, `wave`, `bulge`, `perspective`, `quad`).
    EnvelopeWarp {
        d: String,
        warp: EnvelopeWarpSpec,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Interpolated vector Shape Blend between `from_d` and `to_d` (Oklab color ramp + optional spine).
    ShapeBlend {
        from_d: String,
        to_d: String,
        #[serde(default = "default_blend_steps")]
        steps: u32,
        #[serde(default = "default_blend_from")]
        from_color: String,
        #[serde(default = "default_blend_to")]
        to_color: String,
        #[serde(default)]
        spine_d: Option<String>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// OpenType Text-to-Outlines (`TextToPath`) with optional custom `.ttf`/`.otf` base64 font,
    /// stroke expansion, and envelope mesh warp (renders identically everywhere with zero font deps).
    TextOutline {
        text: String,
        #[serde(default)]
        size: Option<f32>,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        italic: bool,
        #[serde(default)]
        mono: bool,
        #[serde(default)]
        letter_spacing: Option<f32>,
        #[serde(default)]
        font_base64: Option<String>,
        #[serde(default)]
        expand_stroke_px: Option<f32>,
        #[serde(default)]
        warp: Option<EnvelopeWarpSpec>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Perceptual Oklab Coons-Patch Mesh Gradient lattice (`rows x cols` colors).
    MeshGradient {
        #[serde(default = "default_mesh_grid")]
        rows: usize,
        #[serde(default = "default_mesh_grid")]
        cols: usize,
        colors: Vec<String>,
        #[serde(default = "default_mesh_sub")]
        subdivisions: usize,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// Resolution-independent Vector Halftone screen (dot/diamond/square/line patterns).
    Halftone {
        #[serde(default)]
        image_base64: Option<String>,
        #[serde(default = "default_halftone_cell")]
        cell_px: f32,
        #[serde(default = "default_halftone_angle")]
        angle_deg: f32,
        #[serde(default)]
        shape: HalftoneShape,
        #[serde(default)]
        invert: bool,
        #[serde(default)]
        color: Option<String>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// EffectCraft-style Adjustment Layer applying 32-bit linear-light Cinema VFX / Darkroom ops
    /// onto everything rendered beneath it, optionally masked by `mask_path` or `reveal`.
    AdjustmentLayer {
        #[serde(default)]
        ops: Vec<CinemaFxOp>,
        #[serde(default)]
        mask_path: Option<String>,
        #[serde(default)]
        reveal: Option<MaskRevealKind>,
        #[serde(default)]
        progress: Option<f32>,
        #[serde(default)]
        time_sec: Option<f32>,
        #[serde(flatten)]
        style: BoxStyle,
    },
    /// EffectCraft Track Matte group modulating `children` by the Alpha or Luma of any arbitrary
    /// `matte` node (shape, text, gradient, particles, or 3D viewport).
    TrackMatteGroup {
        matte: Box<SceneNode>,
        #[serde(default)]
        matte_kind: TrackMatteKind,
        #[serde(flatten)]
        style: BoxStyle,
        #[serde(default)]
        children: Vec<SceneNode>,
    },
    /// 2.5D planar perspective card warp tilting any 2D group/card smoothly in 3D space via exact
    /// 3×3 homography + optional tilt sheen (animatable via `PerspectiveRx`/`PerspectiveRy`/`PerspectiveZ`).
    PerspectiveCard {
        #[serde(default)]
        perspective: Perspective25DSpec,
        #[serde(flatten)]
        style: BoxStyle,
        #[serde(default)]
        children: Vec<SceneNode>,
    },
}

impl SceneNode {
    /// Recursively visits every `Viewport3D` descendant with bounded recursion depth.
    pub fn visit_viewport_3d_mut<E, F>(&mut self, f: &mut F) -> Result<(), E>
    where
        F: FnMut(&mut Scene3DSpec) -> Result<(), E>,
    {
        self.visit_viewport_3d_mut_depth(f, 0)
    }

    fn visit_viewport_3d_mut_depth<E, F>(&mut self, f: &mut F, depth: usize) -> Result<(), E>
    where
        F: FnMut(&mut Scene3DSpec) -> Result<(), E>,
    {
        const MAX_SCENE_WALK_DEPTH: usize = 64;
        if depth > MAX_SCENE_WALK_DEPTH {
            return Ok(());
        }
        match self {
            Self::Viewport3D { scene_3d, .. } => f(scene_3d),
            Self::Row { children, .. }
            | Self::Column { children, .. }
            | Self::Grid { children, .. }
            | Self::Stack { children, .. }
            | Self::Card { children, .. }
            | Self::MaskedGroup { children, .. }
            | Self::DeviceMockup { children, .. }
            | Self::TransformGroup { children, .. }
            | Self::PerspectiveCard { children, .. } => {
                for child in children {
                    child.visit_viewport_3d_mut_depth(f, depth + 1)?;
                }
                Ok(())
            }
            Self::Repeater { child, .. } => child.visit_viewport_3d_mut_depth(f, depth + 1),
            Self::TrackMatteGroup {
                matte, children, ..
            } => {
                matte.visit_viewport_3d_mut_depth(f, depth + 1)?;
                for child in children {
                    child.visit_viewport_3d_mut_depth(f, depth + 1)?;
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageFit {
    #[default]
    Contain,
    Cover,
}

/// Deterministic layout & visual QA audit metrics emitted alongside every render.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LayoutAudit {
    pub node_count: usize,
    pub draw_command_count: usize,
    pub overflow_count: usize,
    pub clipped_text_count: usize,
    pub min_contrast_ratio: f32,
    pub warnings: Vec<String>,
}

/// Structured receipt returned after rendering any ZStudio image/SVG/diagram.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StudioRenderReceipt {
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub bytes: usize,
    pub theme: String,
    pub audit: LayoutAudit,
}

/// Resolved RGBA paint ready for both `vello_cpu` rasterizer and SVG serializer.
#[derive(Debug, Clone)]
pub enum ResolvedPaint {
    Solid(Rgba8),
    LinearGradient {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        stops: Vec<(f32, Rgba8)>,
    },
    RadialGradient {
        cx: f32,
        cy: f32,
        r: f32,
        stops: Vec<(f32, Rgba8)>,
    },
    ConicGradient {
        cx: f32,
        cy: f32,
        start_angle_deg: f32,
        stops: Vec<(f32, Rgba8)>,
    },
    Pattern {
        kind: VectorPatternKind,
        color: Rgba8,
        background: Option<Rgba8>,
        spacing: f32,
        stroke_width: f32,
        angle_deg: f32,
    },
}

impl ResolvedPaint {
    pub fn from_spec(
        spec: &PaintSpec,
        rect: (f32, f32, f32, f32),
        theme: &DocumentTheme,
    ) -> Option<Self> {
        let (x, y, w, h) = rect;
        match spec {
            PaintSpec::Color(tok) => Some(Self::Solid(Rgba8::resolve(tok, theme)?)),
            PaintSpec::Gradient(GradientPaintSpec::Linear { angle_deg, stops }) => {
                let resolved_stops = resolve_stops(stops, theme);
                if resolved_stops.is_empty() {
                    return None;
                }
                let (x0, y0, x1, y1) = gradient_line_for_angle(x, y, w, h, *angle_deg);
                Some(Self::LinearGradient {
                    x0,
                    y0,
                    x1,
                    y1,
                    stops: resolved_stops,
                })
            }
            PaintSpec::Gradient(GradientPaintSpec::Radial { cx, cy, radius, stops }) => {
                let resolved_stops = resolve_stops(stops, theme);
                if resolved_stops.is_empty() {
                    return None;
                }
                Some(Self::RadialGradient {
                    cx: x + w * cx.clamp(0.0, 1.0),
                    cy: y + h * cy.clamp(0.0, 1.0),
                    r: w.max(h) * radius.clamp(0.05, 2.0),
                    stops: resolved_stops,
                })
            }
            PaintSpec::Gradient(GradientPaintSpec::Conic {
                cx,
                cy,
                start_angle_deg,
                stops,
            }) => {
                let resolved_stops = resolve_stops(stops, theme);
                if resolved_stops.is_empty() {
                    return None;
                }
                Some(Self::ConicGradient {
                    cx: x + w * cx.clamp(0.0, 1.0),
                    cy: y + h * cy.clamp(0.0, 1.0),
                    start_angle_deg: *start_angle_deg,
                    stops: resolved_stops,
                })
            }
            PaintSpec::Gradient(GradientPaintSpec::Pattern { pattern }) => {
                let color = Rgba8::resolve(&pattern.color, theme)
                    .unwrap_or_else(|| Rgba8::from_rgb(theme.accent));
                let background = pattern
                    .background
                    .as_deref()
                    .and_then(|bg| Rgba8::resolve(bg, theme));
                Some(Self::Pattern {
                    kind: pattern.pattern_kind,
                    color,
                    background,
                    spacing: pattern.spacing.clamp(4.0, 128.0),
                    stroke_width: pattern.stroke_width.clamp(0.5, 24.0),
                    angle_deg: pattern.angle_deg,
                })
            }
        }
    }
}

pub fn resolve_stops(stops: &[GradientStopSpec], theme: &DocumentTheme) -> Vec<(f32, Rgba8)> {
    let mut out = Vec::with_capacity(stops.len());
    for s in stops {
        if let Some(c) = Rgba8::resolve(&s.color, theme) {
            out.push((s.offset.clamp(0.0, 1.0), c));
        }
    }
    out
}

pub fn gradient_line_for_angle(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    angle_deg: f32,
) -> (f32, f32, f32, f32) {
    let rad = angle_deg.to_radians();
    let dx = rad.cos();
    let dy = rad.sin();
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let half_span = (w * dx.abs() + h * dy.abs()) * 0.5;
    (
        cx - dx * half_span,
        cy - dy * half_span,
        cx + dx * half_span,
        cy + dy * half_span,
    )
}

fn default_grad_angle() -> f32 {
    135.0
}
fn default_half() -> f32 {
    0.5
}
fn default_radial_r() -> f32 {
    0.75
}
fn default_bg_token() -> String {
    "bg".to_string()
}
fn default_border_token() -> String {
    "border".to_string()
}
fn default_grid_spacing() -> f32 {
    28.0
}
fn default_dot_radius() -> f32 {
    1.25
}
fn default_grid_cols() -> usize {
    2
}
fn default_shadow_dy() -> f32 {
    8.0
}
fn default_shadow_blur() -> f32 {
    18.0
}
fn default_shadow_alpha() -> f32 {
    0.35
}
fn default_true() -> bool {
    true
}
fn default_repeater_count() -> u32 {
    8
}
fn default_full_sweep() -> f32 {
    360.0
}
fn default_particle_count() -> u32 {
    36
}
fn default_one_f32() -> f32 {
    1.0
}
fn default_particle_seed() -> u64 {
    42
}
fn default_star_points() -> u32 {
    5
}
fn default_poly_sides() -> u32 {
    6
}
fn default_outer_r() -> f32 {
    64.0
}
fn default_inner_r() -> f32 {
    28.0
}
fn default_arc_end() -> f32 {
    270.0
}
fn default_spiral_turns() -> f32 {
    3.0
}
fn default_spiral_in() -> f32 {
    6.0
}
fn default_arrow_shaft() -> f32 {
    10.0
}
fn default_arrow_head_len() -> f32 {
    24.0
}
fn default_arrow_head_w() -> f32 {
    26.0
}
fn default_blend_steps() -> u32 {
    8
}
fn default_blend_from() -> String {
    "accent".into()
}
fn default_blend_to() -> String {
    "fg".into()
}
fn default_mesh_grid() -> usize {
    2
}
fn default_mesh_sub() -> usize {
    10
}
fn default_halftone_cell() -> f32 {
    10.0
}
fn default_halftone_angle() -> f32 {
    30.0
}
