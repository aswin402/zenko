//! Centralized declarative constants, canvas presets, bounds, syntax keywords, and
//! studio template descriptors for Zenko ZStudio (zero scattered magic strings/numbers).

use serde::{Deserialize, Serialize};
use zenko_zcraft::constants::{DocumentTheme, Rgb8};

/// Hard safety bounds to prevent OOM and runaway render loops.
pub const MAX_CANVAS_DIM: u32 = 4096;
pub const MIN_CANVAS_DIM: u32 = 16;
pub const MAX_CANVAS_PIXELS: u64 = 4096 * 4096;
pub const MAX_SCENE_NODES: usize = 2048;
pub const MAX_TREE_DEPTH: usize = 32;
pub const MAX_DIAGRAM_NODES: usize = 256;
pub const MAX_DIAGRAM_EDGES: usize = 1024;
pub const MAX_SVG_INPUT_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_PATH_COMMANDS: usize = 4096;
pub const DEFAULT_CANVAS_WIDTH: u32 = 1200;
pub const DEFAULT_CANVAS_HEIGHT: u32 = 630;
pub const DEFAULT_PADDING_PX: f32 = 48.0;
pub const DEFAULT_GAP_PX: f32 = 20.0;
pub const DEFAULT_FONT_SIZE_PX: f32 = 18.0;
pub const DEFAULT_LINE_HEIGHT_MULT: f32 = 1.45;
pub const DEFAULT_CARD_RADIUS_PX: f32 = 16.0;
pub const DEFAULT_SHADOW_BLUR_PX: f32 = 18.0;

/// Phase 2 motion/animation bounds (bounded RAM & deterministic frame budgets).
pub const DEFAULT_ANIM_FPS: u16 = 24;
pub const MAX_ANIM_FPS: u16 = 60;
pub const MAX_ANIM_FRAMES: u32 = 1800;
pub const MAX_ANIM_DIM: u32 = 1920;
pub const MAX_MOTION_SCENES: usize = 32;
pub const MAX_MOTION_TRACKS_PER_SCENE: usize = 64;
pub const DEFAULT_SCENE_DURATION_SEC: f32 = 2.5;
pub const DEFAULT_TRANSITION_SEC: f32 = 0.4;
pub const STORYBOARD_DEFAULT_COLS: usize = 3;
pub const STORYBOARD_DEFAULT_ROWS: usize = 3;

/// Supported Phase 2 pure-Rust animation output formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioAnimFormat {
    Gif,
    Apng,
    Webp,
    AnimatedSvg,
    Lottie,
}

impl StudioAnimFormat {
    pub fn from_name_or_ext(raw: &str) -> Option<Self> {
        match raw.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "gif" => Some(Self::Gif),
            "apng" | "png" => Some(Self::Apng),
            "webp" | "animated_webp" => Some(Self::Webp),
            "svg" | "animated_svg" => Some(Self::AnimatedSvg),
            "lottie" | "lottie.json" | "lottie_json" | "bodymovin" => Some(Self::Lottie),
            _ => None,
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Gif => "gif",
            Self::Apng => "png",
            Self::Webp => "webp",
            Self::AnimatedSvg => "svg",
            Self::Lottie => "lottie.json",
        }
    }

    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::Gif => "image/gif",
            Self::Apng => "image/png",
            Self::Webp => "image/webp",
            Self::AnimatedSvg => "image/svg+xml",
            Self::Lottie => "application/json",
        }
    }
}

pub const STUDIO_ANIM_FORMATS: &[&str] = &["gif", "apng", "webp", "animated_svg", "lottie"];

/// Supported Phase 3 video output formats & encoder modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioVideoFormat {
    #[default]
    Mp4,
    Webm,
    /// Transparent VP9 WebM with full RGBA alpha channel (`yuva420p`) for web/OBS overlays.
    WebmAlpha,
    /// Transparent 10-bit Apple ProRes 4444 `.mov` (`yuva444p10le`) for NLE/compositor round-tripping.
    MovAlpha,
}

impl StudioVideoFormat {
    pub fn from_name_or_ext(raw: &str) -> Option<Self> {
        match raw.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "mp4" | "m4v" => Some(Self::Mp4),
            "webm" => Some(Self::Webm),
            "webm_alpha" | "vp9_alpha" => Some(Self::WebmAlpha),
            "mov" | "mov_alpha" | "prores" | "prores_4444" => Some(Self::MovAlpha),
            _ => None,
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Webm | Self::WebmAlpha => "webm",
            Self::MovAlpha => "mov",
        }
    }

    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::Mp4 => "video/mp4",
            Self::Webm | Self::WebmAlpha => "video/webm",
            Self::MovAlpha => "video/quicktime",
        }
    }

    pub const fn has_alpha(self) -> bool {
        matches!(self, Self::WebmAlpha | Self::MovAlpha)
    }

    pub const fn requires_ffmpeg(self) -> bool {
        !matches!(self, Self::Mp4)
    }
}

pub const STUDIO_VIDEO_FORMATS: &[&str] = &["mp4", "webm", "webm_alpha", "prores_4444"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VideoEncoderMode {
    /// Uses host `ffmpeg` for ultra-compact H.264+AAC/VP9+Opus when present, falling back
    /// automatically to the 100% pure-Rust H.264 Baseline + ISO-BMFF MP4 encoder with zero external deps.
    #[default]
    Auto,
    /// Forces the 100% pure-Rust H.264 Baseline (`I_PCM` + `P_Skip`) + fast-start MP4 muxer (zero subprocesses).
    PureRust,
    /// Forces host `ffmpeg` encoding (fails cleanly if `ffmpeg` is not installed).
    Ffmpeg,
}

impl VideoEncoderMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Self::Auto),
            "pure_rust" | "rust" | "native" => Some(Self::PureRust),
            "ffmpeg" => Some(Self::Ffmpeg),
            _ => None,
        }
    }
}

/// Named canvas dimension preset.
#[derive(Debug, Clone, Copy)]
pub struct CanvasPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub width: u32,
    pub height: u32,
    pub aspect: &'static str,
}

pub const CANVAS_PRESETS: &[CanvasPreset] = &[
    CanvasPreset {
        id: "og_card",
        label: "Open Graph / Social Card",
        width: 1200,
        height: 630,
        aspect: "1.91:1",
    },
    CanvasPreset {
        id: "hd_1080p",
        label: "Full HD Widescreen",
        width: 1920,
        height: 1080,
        aspect: "16:9",
    },
    CanvasPreset {
        id: "hd_720p",
        label: "HD Widescreen",
        width: 1280,
        height: 720,
        aspect: "16:9",
    },
    CanvasPreset {
        id: "square",
        label: "Square Social / Feed",
        width: 1080,
        height: 1080,
        aspect: "1:1",
    },
    CanvasPreset {
        id: "portrait_reel",
        label: "Vertical Reel / Short",
        width: 1080,
        height: 1920,
        aspect: "9:16",
    },
    CanvasPreset {
        id: "twitter_card",
        label: "X / Twitter Card",
        width: 1200,
        height: 675,
        aspect: "16:9",
    },
    CanvasPreset {
        id: "diagram",
        label: "Architecture / Flowchart Canvas",
        width: 1400,
        height: 900,
        aspect: "14:9",
    },
    CanvasPreset {
        id: "poster_a4",
        label: "Portrait Poster",
        width: 1240,
        height: 1754,
        aspect: "A4",
    },
    CanvasPreset {
        id: "thumbnail",
        label: "Video Thumbnail",
        width: 1280,
        height: 720,
        aspect: "16:9",
    },
    CanvasPreset {
        id: "avatar",
        label: "Avatar / Badge",
        width: 512,
        height: 512,
        aspect: "1:1",
    },
];

pub fn resolve_canvas_preset(id: &str) -> Option<&'static CanvasPreset> {
    let low = id.trim().to_ascii_lowercase();
    CANVAS_PRESETS.iter().find(|p| p.id == low)
}

/// Supported still image / vector output formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StudioImageFormat {
    Svg,
    Png,
    Webp,
    Jpeg,
    Tiff,
    Hdr,
    Pdf,
}

impl StudioImageFormat {
    pub fn from_name_or_ext(raw: &str) -> Option<Self> {
        match raw.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "svg" => Some(Self::Svg),
            "png" => Some(Self::Png),
            "webp" => Some(Self::Webp),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "tif" | "tiff" => Some(Self::Tiff),
            "hdr" | "rgbe" => Some(Self::Hdr),
            "pdf" => Some(Self::Pdf),
            _ => None,
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Jpeg => "jpg",
            Self::Tiff => "tiff",
            Self::Hdr => "hdr",
            Self::Pdf => "pdf",
        }
    }

    pub const fn mime_type(self) -> &'static str {
        match self {
            Self::Svg => "image/svg+xml",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
            Self::Jpeg => "image/jpeg",
            Self::Tiff => "image/tiff",
            Self::Hdr => "image/vnd.radiance",
            Self::Pdf => "application/pdf",
        }
    }
}

pub const STUDIO_IMAGE_FORMATS: &[&str] = &["svg", "png", "webp", "jpg", "tiff", "hdr", "pdf"];
pub const DEFAULT_JPEG_QUALITY: u8 = 92;
pub const DEFAULT_CUBE_LUT_SIZE: usize = 33;
pub const MIN_CUBE_LUT_SIZE: usize = 17;
pub const MAX_CUBE_LUT_SIZE: usize = 65;

/// Supported pure-Rust deterministic diagram kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DiagramKind {
    #[default]
    Flowchart,
    Architecture,
    Sequence,
    State,
    Erd,
    Mindmap,
}

impl DiagramKind {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "flowchart" | "flow" | "dag" | "graph" => Some(Self::Flowchart),
            "architecture" | "arch" | "system" | "infra" => Some(Self::Architecture),
            "sequence" | "seq" => Some(Self::Sequence),
            "state" | "fsm" | "state_machine" => Some(Self::State),
            "erd" | "er" | "schema" | "database" => Some(Self::Erd),
            "mindmap" | "mind_map" | "tree" | "radial" => Some(Self::Mindmap),
            _ => None,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Flowchart => "flowchart",
            Self::Architecture => "architecture",
            Self::Sequence => "sequence",
            Self::State => "state",
            Self::Erd => "erd",
            Self::Mindmap => "mindmap",
        }
    }
}

pub const DIAGRAM_KIND_NAMES: &[&str] = &[
    "flowchart",
    "architecture",
    "sequence",
    "state",
    "erd",
    "mindmap",
];

/// Graph ranking direction for Sugiyama layouts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum RankDirection {
    #[default]
    TopDown,
    LeftRight,
    BottomUp,
    RightLeft,
}

impl RankDirection {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "td" | "tb" | "top_down" | "top-down" => Some(Self::TopDown),
            "lr" | "left_right" | "left-right" => Some(Self::LeftRight),
            "bt" | "bu" | "bottom_up" | "bottom-up" => Some(Self::BottomUp),
            "rl" | "right_left" | "right-left" => Some(Self::RightLeft),
            _ => None,
        }
    }
}

/// Declarative RGBA color with alpha `0..=255`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgba8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba8 {
    pub const TRANSPARENT: Self = Self::new(0, 0, 0, 0);
    pub const BLACK: Self = Self::new(0, 0, 0, 255);
    pub const WHITE: Self = Self::new(255, 255, 255, 255);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn from_rgb(c: Rgb8) -> Self {
        Self::new(c.r, c.g, c.b, 255)
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self::new(self.r, self.g, self.b, a)
    }

    pub fn to_hex_rgb(self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b)
    }

    pub fn with_alpha_f32(self, alpha: f32) -> Self {
        let clamped = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        Self::new(self.r, self.g, self.b, clamped)
    }

    /// Parses `#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`, or semantic theme tokens.
    pub fn resolve(token: &str, theme: &DocumentTheme) -> Option<Self> {
        let trimmed = token.trim();
        if trimmed.is_empty() {
            return None;
        }
        let low = trimmed.to_ascii_lowercase();
        let semantic = match low.as_str() {
            "bg" | "background" | "canvas" => Some(Self::from_rgb(theme.page_bg)),
            "surface" | "card" => Some(Self::from_rgb(theme.surface)),
            "surface_alt" => Some(Self::from_rgb(theme.surface_alt)),
            "fg" | "text" | "primary" => Some(Self::from_rgb(theme.ink_primary)),
            "muted" | "secondary" => Some(Self::from_rgb(theme.ink_muted)),
            "accent" | "brand" | "highlight" => Some(Self::from_rgb(theme.accent)),
            "accent_on_fill" => Some(Self::from_rgb(theme.accent_on_fill)),
            "border" | "stroke" | "line" => Some(Self::from_rgb(theme.border)),
            "accent_soft" => Some(Self::from_rgb(theme.accent).with_alpha(38)),
            "surface_soft" => Some(Self::from_rgb(theme.surface).with_alpha(190)),
            "shadow" => Some(Self::new(0, 0, 0, 96)),
            "transparent" | "none" => Some(Self::TRANSPARENT),
            _ => None,
        };
        if semantic.is_some() {
            return semantic;
        }
        let hex = trimmed.strip_prefix('#').unwrap_or(trimmed);
        if !hex.is_ascii() {
            return None;
        }
        let bytes = hex.as_bytes();
        match bytes.len() {
            3 => {
                let r = parse_nibble(bytes[0])?;
                let g = parse_nibble(bytes[1])?;
                let b = parse_nibble(bytes[2])?;
                Some(Self::new(r * 17, g * 17, b * 17, 255))
            }
            4 => {
                let r = parse_nibble(bytes[0])?;
                let g = parse_nibble(bytes[1])?;
                let b = parse_nibble(bytes[2])?;
                let a = parse_nibble(bytes[3])?;
                Some(Self::new(r * 17, g * 17, b * 17, a * 17))
            }
            6 => {
                let r = parse_hex_byte(bytes[0], bytes[1])?;
                let g = parse_hex_byte(bytes[2], bytes[3])?;
                let b = parse_hex_byte(bytes[4], bytes[5])?;
                Some(Self::new(r, g, b, 255))
            }
            8 => {
                let r = parse_hex_byte(bytes[0], bytes[1])?;
                let g = parse_hex_byte(bytes[2], bytes[3])?;
                let b = parse_hex_byte(bytes[4], bytes[5])?;
                let a = parse_hex_byte(bytes[6], bytes[7])?;
                Some(Self::new(r, g, b, a))
            }
            _ => None,
        }
    }

    pub fn to_vello_color(self) -> vello_cpu::color::AlphaColor<vello_cpu::color::Srgb> {
        vello_cpu::color::AlphaColor::from_rgba8(self.r, self.g, self.b, self.a)
    }

    pub fn to_svg_fill_and_opacity(self) -> (String, Option<String>) {
        let hex = format!("#{:02x}{:02x}{:02x}", self.r, self.g, self.b);
        if self.a == 255 {
            (hex, None)
        } else {
            (hex, Some(format!("{:.3}", f32::from(self.a) / 255.0)))
        }
    }

    /// Relative luminance per WCAG 2.1 for deterministic contrast auditing.
    pub fn relative_luminance(self) -> f32 {
        fn lin(c: u8) -> f32 {
            let s = f32::from(c) / 255.0;
            if s <= 0.03928 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        }
        0.2126 * lin(self.r) + 0.7152 * lin(self.g) + 0.0722 * lin(self.b)
    }

    /// WCAG 2.1 contrast ratio in `[1.0, 21.0]`.
    pub fn contrast_ratio(self, other: Self) -> f32 {
        let l1 = self.relative_luminance();
        let l2 = other.relative_luminance();
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    /// Linear blend between `self` and `other` by `t` in `[0.0, 1.0]`.
    pub fn lerp(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mix = |a: u8, b: u8| -> u8 {
            (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round().clamp(0.0, 255.0) as u8
        };
        Self::new(
            mix(self.r, other.r),
            mix(self.g, other.g),
            mix(self.b, other.b),
            mix(self.a, other.a),
        )
    }
}

fn parse_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn parse_hex_byte(hi: u8, lo: u8) -> Option<u8> {
    Some((parse_nibble(hi)? << 4) | parse_nibble(lo)?)
}

/// Declarative syntax-highlighting keywords (zero regex) for `CodeBlock` rendering.
pub const CODE_KEYWORDS: &[&str] = &[
    "fn", "let", "mut", "pub", "struct", "enum", "impl", "trait", "for", "while", "loop", "if",
    "else", "match", "return", "use", "mod", "const", "static", "async", "await", "move", "where",
    "type", "unsafe", "ref", "in", "as", "self", "Self", "true", "false", "None", "Some", "Ok",
    "Err", "def", "class", "import", "from", "with", "yield", "lambda", "try", "except", "finally",
    "raise", "pass", "break", "continue", "function", "export", "default", "interface", "extends",
    "implements", "new", "var", "null", "undefined", "void", "package", "func", "go", "defer",
    "chan", "select", "case", "switch", "SELECT", "FROM", "WHERE", "JOIN", "GROUP", "ORDER", "BY",
    "INSERT", "INTO", "VALUES", "UPDATE", "SET", "CREATE", "TABLE",
];

pub fn is_code_keyword(word: &str) -> bool {
    CODE_KEYWORDS.contains(&word)
}

/// Declarative ZStudio template descriptor.
#[derive(Debug, Clone, Copy)]
pub struct StudioTemplateDescriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub default_preset: &'static str,
    pub description: &'static str,
    pub tags: &'static [&'static str],
    pub sample_fields: &'static [&'static str],
}

pub const STUDIO_TEMPLATES: &[StudioTemplateDescriptor] = &[
    StudioTemplateDescriptor {
        id: "og_card",
        name: "Open Graph / Social Launch Card",
        category: "social",
        default_preset: "og_card",
        description: "High-impact 60/30/10 editorial social preview card with eyebrow badge, headline, subtitle, metadata chips, and brand footer.",
        tags: &["social", "og", "twitter", "launch", "blog", "card"],
        sample_fields: &["eyebrow", "title", "subtitle", "author", "url", "badges"],
    },
    StudioTemplateDescriptor {
        id: "code_showcase",
        name: "Syntax-Highlighted Code Showcase",
        category: "developer",
        default_preset: "hd_720p",
        description: "Carbon/Ray.so-style code window with syntax highlighting, line numbers, language badge, title, and takeaway caption.",
        tags: &["code", "snippet", "rust", "typescript", "carbon", "dev"],
        sample_fields: &["title", "subtitle", "filename", "language", "code", "highlight_lines"],
    },
    StudioTemplateDescriptor {
        id: "terminal_card",
        name: "CLI / Terminal Output Card",
        category: "developer",
        default_preset: "hd_720p",
        description: "Minimal terminal frame showing commands, structured output, and summary metric callout.",
        tags: &["terminal", "cli", "bash", "shell", "demo"],
        sample_fields: &["title", "shell_title", "commands", "footer"],
    },
    StudioTemplateDescriptor {
        id: "kpi_dashboard",
        name: "Executive KPI & Chart Snapshot",
        category: "analytics",
        default_preset: "hd_1080p",
        description: "Multi-metric KPI strip paired with a crisp native vector chart and insight summary.",
        tags: &["kpi", "metrics", "dashboard", "chart", "analytics", "benchmark"],
        sample_fields: &["title", "subtitle", "metrics", "chart", "footnote"],
    },
    StudioTemplateDescriptor {
        id: "architecture_poster",
        name: "System Architecture Poster",
        category: "engineering",
        default_preset: "diagram",
        description: "Titled architecture poster embedding a deterministic Sugiyama layered diagram with legend and takeaways.",
        tags: &["architecture", "system", "diagram", "flowchart", "poster"],
        sample_fields: &["title", "subtitle", "diagram", "notes"],
    },
    StudioTemplateDescriptor {
        id: "quote_card",
        name: "Editorial Quote / Insight Card",
        category: "editorial",
        default_preset: "square",
        description: "Minimal typographic quote card with accent rule, attribution, and role subtitle.",
        tags: &["quote", "editorial", "social", "square", "minimal"],
        sample_fields: &["eyebrow", "quote", "author", "role"],
    },
    StudioTemplateDescriptor {
        id: "comparison_card",
        name: "Before / After or A vs B Card",
        category: "product",
        default_preset: "hd_720p",
        description: "Clean two-column side-by-side comparison card with highlighted winning column and bullet items.",
        tags: &["compare", "versus", "before", "after", "benchmark"],
        sample_fields: &["title", "subtitle", "left_title", "left_items", "right_title", "right_items"],
    },
    StudioTemplateDescriptor {
        id: "changelog_card",
        name: "Release Notes / Changelog Card",
        category: "product",
        default_preset: "og_card",
        description: "Structured software release card with version pill, date, and categorized highlights.",
        tags: &["release", "changelog", "version", "announcement"],
        sample_fields: &["version", "date", "title", "highlights", "footer"],
    },
];
