//! Centralized declarative tables for page geometries, 60/30/10 document themes,
//! typography scale, and cross-platform font discovery (zero hardcoded magic values).

use serde::{Deserialize, Serialize};

// ── Bounded Resource & Security Caps ─────────────────────────────────────────

pub const MAX_DOC_FILE_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_EMBED_IMAGE_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_ZIP_ENTRIES: usize = 512;
pub const MAX_ZIP_ENTRY_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_ZIP_TOTAL_UNCOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_ZIP_EXPANSION_RATIO: u64 = 100;
pub const MAX_MERGE_INPUTS: usize = 32;
pub const MAX_IMAGES_TO_PDF: usize = 64;
pub const MAX_RENDER_PAGES: usize = 8;
pub const MAX_BLOCKS_PER_DOC: usize = 4096;
pub const MAX_BATCH_OPS: usize = 64;
pub const MAX_NESTED_ARCHIVES: usize = 16;
pub const MAX_FORMULA_RANGE_CELLS: u64 = 100_000;
pub const MAX_FORMULA_DEPTH: usize = 64;
pub const MAX_MATH_DEPTH: usize = 64;
pub const MAX_DUMP_DENSE_CELLS: u64 = 250_000;
pub const MAX_TEMPLATE_DEPTH: usize = 24;
pub const MAX_TEMPLATE_ITERATIONS: usize = 50_000;
pub const MAX_TEMPLATE_OUTPUT_BYTES: usize = 8 * 1024 * 1024;
pub const ZIP_RATIO_CHECK_MIN_BYTES: u64 = 1024 * 1024;
pub const DEFAULT_PREVIEW_DPI: f32 = 144.0;
pub const MIN_PREVIEW_DPI: f32 = 72.0;
pub const MAX_PREVIEW_DPI: f32 = 300.0;
pub const PDF_POINTS_PER_INCH: f32 = 72.0;
pub const DEFAULT_MARGIN_PT: f32 = 54.0;
pub const MIN_MARGIN_PT: f32 = 18.0;
pub const MAX_MARGIN_PT: f32 = 144.0;

/// Environment override pointing to a directory of `.ttf`/`.otf` fonts.
pub const ENV_ZCRAFT_FONT_DIR: &str = "ZENKO_ZCRAFT_FONT_DIR";

// ── Page Geometry Presets (Points: 72 pt = 1 inch) ───────────────────────────

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSizePreset {
    pub id: &'static str,
    pub aliases: &'static [&'static str],
    pub width_pt: f32,
    pub height_pt: f32,
}

pub const PAGE_SIZE_PRESETS: &[PageSizePreset] = &[
    PageSizePreset {
        id: "letter",
        aliases: &["us_letter", "us-letter", "letter_portrait"],
        width_pt: 612.0,
        height_pt: 792.0,
    },
    PageSizePreset {
        id: "a4",
        aliases: &["iso_a4", "a4_portrait"],
        width_pt: 595.28,
        height_pt: 841.89,
    },
    PageSizePreset {
        id: "legal",
        aliases: &["us_legal"],
        width_pt: 612.0,
        height_pt: 1008.0,
    },
    PageSizePreset {
        id: "a5",
        aliases: &["iso_a5"],
        width_pt: 419.53,
        height_pt: 595.28,
    },
    PageSizePreset {
        id: "a3",
        aliases: &["iso_a3", "a3_portrait"],
        width_pt: 841.89,
        height_pt: 1190.55,
    },
    PageSizePreset {
        id: "letter_landscape",
        aliases: &["letter-landscape"],
        width_pt: 792.0,
        height_pt: 612.0,
    },
    PageSizePreset {
        id: "a4_landscape",
        aliases: &["a4-landscape"],
        width_pt: 841.89,
        height_pt: 595.28,
    },
    PageSizePreset {
        id: "a3_landscape",
        aliases: &["a3-landscape"],
        width_pt: 1190.55,
        height_pt: 841.89,
    },
    PageSizePreset {
        id: "slide_16_9",
        aliases: &["16:9", "widescreen", "deck"],
        width_pt: 960.0,
        height_pt: 540.0,
    },
    PageSizePreset {
        id: "slide_4_3",
        aliases: &["4:3", "standard_slide"],
        width_pt: 720.0,
        height_pt: 540.0,
    },
];

pub fn resolve_page_size(name: &str) -> Option<&'static PageSizePreset> {
    let key = name.trim().to_ascii_lowercase();
    PAGE_SIZE_PRESETS
        .iter()
        .find(|p| p.id == key || p.aliases.iter().any(|a| *a == key))
}

// ── Strict 60/30/10 Document Themes ──────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rgb8 {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb8 {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn to_hex(self) -> String {
        format!("{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    pub fn to_argb_hex(self) -> String {
        format!("FF{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Parses `#RRGGBB`, `RRGGBB`, `#RGB`, or `RGB` hex strings without regex or panics.
    pub fn from_hex(raw: &str) -> Option<Self> {
        let hex = raw.trim().trim_start_matches('#');
        if !hex.is_ascii() {
            return None;
        }
        match hex.len() {
            6 => Some(Self {
                r: u8::from_str_radix(&hex[0..2], 16).ok()?,
                g: u8::from_str_radix(&hex[2..4], 16).ok()?,
                b: u8::from_str_radix(&hex[4..6], 16).ok()?,
            }),
            3 => {
                let mut ch = hex.chars();
                let r = ch.next()?.to_digit(16)? as u8;
                let g = ch.next()?.to_digit(16)? as u8;
                let b = ch.next()?.to_digit(16)? as u8;
                Some(Self {
                    r: r * 17,
                    g: g * 17,
                    b: b * 17,
                })
            }
            _ => None,
        }
    }
}

/// Strictly 60/30/10 theme tokens:
/// - 60% `page_bg` (dominant canvas)
/// - 30% `surface` / `surface_alt` / `border` / `ink_primary` / `ink_muted` (neutral structure & typography)
/// - 10% `accent` / `accent_on_fill` (single intentional highlight)
#[derive(Debug, Clone, Copy)]
pub struct DocumentTheme {
    pub id: &'static str,
    pub label: &'static str,
    pub page_bg: Rgb8,
    pub surface: Rgb8,
    pub surface_alt: Rgb8,
    pub border: Rgb8,
    pub ink_primary: Rgb8,
    pub ink_muted: Rgb8,
    pub accent: Rgb8,
    pub accent_on_fill: Rgb8,
    pub paint_page_bg: bool,
}

pub const DEFAULT_THEME_ID: &str = "vermilion_print";
pub const DEFAULT_PRINT_THEME_ID: &str = DEFAULT_THEME_ID;
pub const DEFAULT_DECK_THEME_ID: &str = "obsidian_vermilion";
/// High-contrast QR module ink and quiet-zone canvas shared by PDF & DOCX renderers
/// (guarantees scannable dark-on-light contrast even under dark themes like `obsidian_vermilion`).
pub const QR_INK_DARK: Rgb8 = Rgb8::new(10, 10, 11);
pub const QR_QUIET_LIGHT: Rgb8 = Rgb8::new(255, 255, 255);

pub const DOCUMENT_THEMES: &[DocumentTheme] = &[
    // Crisp print-ready Zenko edition: 60% white paper, 30% obsidian neutrals, 10% #ea5829 vermilion
    DocumentTheme {
        id: "vermilion_print",
        label: "Zenko Vermilion Print (Light)",
        page_bg: Rgb8::new(255, 255, 255),
        surface: Rgb8::new(245, 245, 246),
        surface_alt: Rgb8::new(250, 250, 251),
        border: Rgb8::new(212, 212, 216),
        ink_primary: Rgb8::new(16, 16, 20),
        ink_muted: Rgb8::new(98, 98, 108),
        accent: Rgb8::new(234, 88, 41),
        accent_on_fill: Rgb8::new(255, 255, 255),
        paint_page_bg: false,
    },
    // Signature Zenko Dark: 60% #0a0a0b matte black, 30% #141417 & #f5f5f6, 10% #ea5829 vermilion
    DocumentTheme {
        id: "obsidian_vermilion",
        label: "Zenko Obsidian Vermilion (Dark)",
        page_bg: Rgb8::new(10, 10, 11),
        surface: Rgb8::new(20, 20, 23),
        surface_alt: Rgb8::new(28, 28, 32),
        border: Rgb8::new(46, 46, 54),
        ink_primary: Rgb8::new(245, 245, 246),
        ink_muted: Rgb8::new(161, 161, 170),
        accent: Rgb8::new(234, 88, 41),
        accent_on_fill: Rgb8::new(255, 255, 255),
        paint_page_bg: true,
    },
    // Executive Slate: classic corporate reports & financial memos
    DocumentTheme {
        id: "executive_slate",
        label: "Executive Slate",
        page_bg: Rgb8::new(255, 255, 255),
        surface: Rgb8::new(241, 245, 249),
        surface_alt: Rgb8::new(248, 250, 252),
        border: Rgb8::new(203, 213, 225),
        ink_primary: Rgb8::new(15, 23, 42),
        ink_muted: Rgb8::new(71, 85, 105),
        accent: Rgb8::new(30, 58, 138),
        accent_on_fill: Rgb8::new(255, 255, 255),
        paint_page_bg: false,
    },
    // Minimal Mono: pure editorial black-and-white monochrome
    DocumentTheme {
        id: "minimal_mono",
        label: "Minimal Monochrome",
        page_bg: Rgb8::new(255, 255, 255),
        surface: Rgb8::new(244, 244, 245),
        surface_alt: Rgb8::new(250, 250, 250),
        border: Rgb8::new(212, 212, 216),
        ink_primary: Rgb8::new(9, 9, 11),
        ink_muted: Rgb8::new(82, 82, 91),
        accent: Rgb8::new(24, 24, 27),
        accent_on_fill: Rgb8::new(255, 255, 255),
        paint_page_bg: false,
    },
];

pub fn resolve_theme(name: Option<&str>) -> &'static DocumentTheme {
    let key = name.unwrap_or(DEFAULT_THEME_ID).trim().to_ascii_lowercase();
    DOCUMENT_THEMES
        .iter()
        .find(|t| t.id == key)
        .unwrap_or(&DOCUMENT_THEMES[0])
}

// ── Typography Scale (Points) ────────────────────────────────────────────────

pub const FONT_SIZE_DOC_TITLE: f32 = 22.0;
pub const FONT_SIZE_DOC_SUBTITLE: f32 = 11.5;
pub const FONT_SIZE_H1: f32 = 16.5;
pub const FONT_SIZE_H2: f32 = 13.5;
pub const FONT_SIZE_H3: f32 = 11.5;
pub const FONT_SIZE_H4: f32 = 10.5;
pub const FONT_SIZE_BODY: f32 = 10.2;
pub const FONT_SIZE_CODE: f32 = 8.8;
pub const FONT_SIZE_TABLE: f32 = 9.2;
pub const FONT_SIZE_FOOTER: f32 = 8.2;
pub const LINE_HEIGHT_RATIO: f32 = 1.42;
pub const CODE_LINE_HEIGHT_RATIO: f32 = 1.34;
pub const PARAGRAPH_GAP_PT: f32 = 8.5;
pub const SECTION_GAP_PT: f32 = 14.0;
pub const TABLE_CELL_PAD_X: f32 = 6.5;
pub const TABLE_CELL_PAD_Y: f32 = 5.0;

// ── Declarative Cross-Platform Font Discovery ────────────────────────────────

pub const SYSTEM_FONT_DIRS: &[&str] = &[
    "/usr/share/fonts/truetype",
    "/usr/share/fonts/opentype",
    "/usr/share/fonts/TTF",
    "/usr/share/fonts/OTF",
    "/usr/share/fonts",
    "/usr/local/share/fonts",
    "/System/Library/Fonts",
    "/Library/Fonts",
    "C:\\Windows\\Fonts",
];

pub const SANS_REGULAR_CANDIDATES: &[&str] = &[
    "LiberationSans-Regular.ttf",
    "DejaVuSans.ttf",
    "NotoSans-Regular.ttf",
    "Inter-Regular.ttf",
    "Ubuntu-R.ttf",
    "FreeSans.ttf",
    "Arial.ttf",
    "Helvetica.ttf",
    "segoeui.ttf",
];

pub const SANS_BOLD_CANDIDATES: &[&str] = &[
    "LiberationSans-Bold.ttf",
    "DejaVuSans-Bold.ttf",
    "NotoSans-Bold.ttf",
    "Inter-Bold.ttf",
    "Ubuntu-B.ttf",
    "FreeSansBold.ttf",
    "Arial Bold.ttf",
    "arialbd.ttf",
    "segoeuib.ttf",
];

pub const SANS_ITALIC_CANDIDATES: &[&str] = &[
    "LiberationSans-Italic.ttf",
    "DejaVuSans-Oblique.ttf",
    "NotoSans-Italic.ttf",
    "Inter-Italic.ttf",
    "Ubuntu-RI.ttf",
    "FreeSansOblique.ttf",
    "ariali.ttf",
];

pub const MONO_REGULAR_CANDIDATES: &[&str] = &[
    "LiberationMono-Regular.ttf",
    "DejaVuSansMono.ttf",
    "JetBrainsMono-Regular.ttf",
    "NotoSansMono-Regular.ttf",
    "UbuntuMono-R.ttf",
    "FreeMono.ttf",
    "Consolas.ttf",
    "consola.ttf",
    "Menlo.ttc",
];

// ── Centralized Schema Enums, Extension Tables & Declarative Registries ──────

pub const BATCH_MODE_NAMES: &[&str] = &["atomic", "best_effort", "stop_on_error"];
pub const SLIDE_TRANSITION_NAMES: &[&str] = &["fade", "push", "wipe", "morph", "cut", "split"];
pub const SLIDE_ANIMATION_KINDS: &[&str] = &["appear", "fade", "fly_in", "wipe"];
pub const SLIDE_DIAGRAM_KINDS: &[&str] = &["timeline", "process", "funnel", "matrix_2x2"];
pub const PPTX_PDF_EXPORT_MODES: &[&str] = &[
    "slides",
    "notes_pages",
    "handouts_2",
    "handouts_3",
    "handouts_4",
    "handouts_6",
];
pub const INGEST_OUTPUT_MODES: &[&str] = &["markdown", "chunks", "json"];
pub const PDF_ORIENTATIONS: &[&str] = &["portrait", "landscape"];
pub const PDF_CONFORMANCE_PROFILES: &[&str] =
    &["standard", "pdf_a2b", "pdf_a3b", "pdf_ua1", "pdf_a2b_ua1"];
pub const ZCRAFT_TEMPLATE_FORMATS: &[&str] = &["pdf", "docx", "pptx"];
pub const ZCRAFT_TEMPLATE_CATEGORIES: &[&str] = &[
    "finance",
    "career",
    "executive",
    "sales",
    "legal",
    "engineering",
    "operations",
];
pub const PDF_VALID_ROTATIONS: &[i64] = &[0, 90, 180, 270];
pub const PDF_SENSITIVE_INFO_KEYS: &[&[u8]] = &[
    b"Author",
    b"Creator",
    b"Producer",
    b"Subject",
    b"Keywords",
    b"CreationDate",
    b"ModDate",
    b"Trapped",
];
pub const PDF_ACTIVE_ACTION_KEYS: &[&[u8]] = &[b"JavaScript", b"OpenAction", b"AA", b"JS"];
pub const PDF_QUICK_OPS: &[&str] = &[
    "compress",
    "rotate_90",
    "sanitize",
    "bates_stamp",
    "protect_pdf",
    "redact_pdf",
    "notes_pages",
    "handouts_4",
    "to_markdown",
    "to_pdf",
];
pub const PDF_ANNOTATION_KINDS: &[&str] =
    &["highlight", "underline", "strikeout", "note", "freetext"];
pub const PDF_FORM_FIELD_KINDS: &[&str] = &["text", "checkbox", "dropdown"];
pub const PDF_PAGE_LABEL_STYLES: &[&str] = &[
    "decimal",
    "roman_lower",
    "roman_upper",
    "alpha_lower",
    "alpha_upper",
    "none",
];
pub const XLSX_FILTER_OPS: &[&str] = &[
    "eq",
    "ne",
    "gt",
    "gte",
    "lt",
    "lte",
    "contains",
    "starts_with",
    "ends_with",
    "not_empty",
    "is_empty",
];
pub const XLSX_PIVOT_AGGS: &[&str] = &["sum", "avg", "count", "min", "max"];
pub const DOCX_REVIEW_MODES: &[&str] = &[
    "list",
    "accept_all",
    "reject_all",
    "accept_by_author",
    "reject_by_author",
];
pub const MAIL_MERGE_OUTPUT_MODES: &[&str] = &["merged_pdf", "zip_docx", "zip_pdf"];

// ── Spatial PDF Layout & RAG Chunking Thresholds (Marker-Inspired) ───────────

pub const PDF_HEADER_BAND_RATIO: f32 = 0.11;
pub const PDF_FOOTER_BAND_RATIO: f32 = 0.11;
pub const PDF_REPEAT_ARTIFACT_MIN_RATIO: f32 = 0.50;
pub const PDF_HEADING_H1_RATIO: f32 = 1.45;
pub const PDF_HEADING_H2_RATIO: f32 = 1.20;
pub const PDF_HEADING_H3_RATIO: f32 = 1.08;
pub const PDF_XYCUT_MIN_GUTTER_RATIO: f32 = 0.035;
pub const PDF_XYCUT_MIN_PROSE_COL_CHARS: f32 = 18.0;
pub const PDF_XYCUT_MIN_PROSE_COL_WORDS: f32 = 2.5;
pub const PDF_SCANNED_MAX_PRINTABLE_CHARS: usize = 30;
pub const PDF_GARBLED_TEXT_MAX_RATIO: f32 = 0.25;
pub const PDF_RAG_DEFAULT_CHUNK_CHARS: usize = 1_600;
pub const PDF_RAG_MIN_CHUNK_CHARS: usize = 256;
pub const OOXML_REQUIRED_DEFAULT_EXTS: &[&str] = &["rels", "xml"];
pub const OOXML_MEDIA_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "svg"];
pub const IMAGE_MIME_TYPES: &[(&str, &str)] = &[
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("svg", "image/svg+xml"),
];

pub const DOCUMENT_MIME_TYPES: &[(&str, &str)] = &[
    ("pdf", "application/pdf"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
    (
        "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ),
    ("odt", "application/vnd.oasis.opendocument.text"),
    ("ods", "application/vnd.oasis.opendocument.spreadsheet"),
    ("odp", "application/vnd.oasis.opendocument.presentation"),
    ("rtf", "application/rtf"),
    ("csv", "text/csv; charset=utf-8"),
    ("tsv", "text/tab-separated-values; charset=utf-8"),
    ("md", "text/markdown; charset=utf-8"),
    ("markdown", "text/markdown; charset=utf-8"),
    ("txt", "text/plain; charset=utf-8"),
    ("json", "application/json; charset=utf-8"),
    ("yaml", "text/yaml; charset=utf-8"),
    ("yml", "text/yaml; charset=utf-8"),
    ("toml", "text/plain; charset=utf-8"),
    ("xml", "application/xml; charset=utf-8"),
    ("html", "text/html; charset=utf-8"),
    ("zip", "application/zip"),
    ("apng", "image/apng"),
    ("tif", "image/tiff"),
    ("tiff", "image/tiff"),
    ("dng", "image/x-adobe-dng"),
    ("hdr", "image/vnd.radiance"),
    ("cube", "text/plain; charset=utf-8"),
    ("mp4", "video/mp4"),
    ("m4v", "video/mp4"),
    ("webm", "video/webm"),
    ("mov", "video/quicktime"),
    ("mkv", "video/x-matroska"),
    ("wav", "audio/wav"),
    ("mp3", "audio/mpeg"),
    ("ogg", "audio/ogg"),
    ("opus", "audio/opus"),
    ("flac", "audio/flac"),
    ("m4a", "audio/mp4"),
    ("aac", "audio/aac"),
    ("otio", "application/json; charset=utf-8"),
    ("edl", "text/plain; charset=utf-8"),
    ("fcpxml", "application/xml; charset=utf-8"),
    ("srt", "text/plain; charset=utf-8"),
    ("vtt", "text/vtt; charset=utf-8"),
    ("glb", "model/gltf-binary"),
    ("gltf", "model/gltf+json"),
    ("obj", "model/obj"),
    ("mtl", "text/plain; charset=utf-8"),
    ("mtlx", "application/xml; charset=utf-8"),
    ("stl", "model/stl"),
    ("3mf", "model/3mf"),
];

pub fn lookup_document_mime(ext: &str) -> &'static str {
    let key = ext.trim().trim_start_matches('.');
    if let Some(mime) = lookup_image_mime(key) {
        return mime;
    }
    DOCUMENT_MIME_TYPES
        .iter()
        .find(|(e, _)| e.eq_ignore_ascii_case(key))
        .map_or("application/octet-stream", |(_, mime)| *mime)
}

pub fn lookup_image_mime(ext: &str) -> Option<&'static str> {
    let key = ext.trim().trim_start_matches('.');
    IMAGE_MIME_TYPES
        .iter()
        .find(|(e, _)| e.eq_ignore_ascii_case(key))
        .map(|(_, m)| *m)
}

/// Non-Office formats handled directly by the unified `to_markdown` ingestion hub in `inspect`.
pub const INGEST_EXTENDED_EXTENSIONS: &[&str] = &[
    "ods", "odt", "rtf", "tex", "latex", "epub", "ipynb", "html", "htm", "xhtml", "rss", "atom",
    "eml", "png", "jpg", "jpeg", "webp", "gif",
];

/// Extended formats convertible cleanly to `.md` / `.txt` via `convert_bytes_to_markdown`.
pub const INGEST_CONVERTIBLE_TO_MD_EXTENSIONS: &[&str] = &[
    "ods", "odt", "rtf", "tex", "latex", "epub", "ipynb", "html", "htm", "xhtml", "rss", "atom",
    "xml", "eml", "zip", "png", "jpg", "jpeg", "webp", "gif",
];

pub fn is_extended_ingest_ext(ext: &str) -> bool {
    INGEST_EXTENDED_EXTENSIONS
        .iter()
        .any(|e| e.eq_ignore_ascii_case(ext))
}

pub fn is_convertible_to_md_ext(ext: &str) -> bool {
    INGEST_CONVERTIBLE_TO_MD_EXTENSIONS
        .iter()
        .any(|e| e.eq_ignore_ascii_case(ext))
}

/// Declarative SI tick scaling table for pure-Rust vector chart axes.
pub const CHART_SI_SUFFIXES: &[(f64, &str)] = &[
    (1_000_000_000.0, "B"),
    (1_000_000.0, "M"),
    (1_000.0, "k"),
];

/// Declarative SVG/CSS named colors table (lookup instead of hardcoded inline branches).
pub const SVG_NAMED_COLORS: &[(&str, Rgb8)] = &[
    ("white", Rgb8::new(255, 255, 255)),
    ("black", Rgb8::new(0, 0, 0)),
    ("gray", Rgb8::new(128, 128, 128)),
    ("grey", Rgb8::new(128, 128, 128)),
    ("silver", Rgb8::new(192, 192, 192)),
    ("lightgray", Rgb8::new(211, 211, 211)),
    ("lightgrey", Rgb8::new(211, 211, 211)),
    ("darkgray", Rgb8::new(105, 105, 105)),
    ("darkgrey", Rgb8::new(105, 105, 105)),
    ("red", Rgb8::new(220, 38, 38)),
    ("crimson", Rgb8::new(220, 20, 60)),
    ("orange", Rgb8::new(234, 88, 12)),
    ("coral", Rgb8::new(255, 127, 80)),
    ("gold", Rgb8::new(234, 179, 8)),
    ("yellow", Rgb8::new(250, 204, 21)),
    ("green", Rgb8::new(22, 163, 74)),
    ("lime", Rgb8::new(101, 163, 13)),
    ("teal", Rgb8::new(13, 148, 136)),
    ("cyan", Rgb8::new(6, 182, 212)),
    ("blue", Rgb8::new(37, 99, 235)),
    ("navy", Rgb8::new(30, 58, 138)),
    ("indigo", Rgb8::new(79, 70, 229)),
    ("purple", Rgb8::new(147, 51, 234)),
    ("magenta", Rgb8::new(192, 38, 211)),
    ("pink", Rgb8::new(236, 72, 153)),
    ("brown", Rgb8::new(146, 64, 14)),
];

pub fn lookup_svg_named_color(name: &str) -> Option<Rgb8> {
    let key = name.trim();
    SVG_NAMED_COLORS
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, c)| *c)
}

/// Declarative TIFF IFD0 EXIF tag table (tag ID -> canonical metadata key).
pub const EXIF_IFD0_TAGS: &[(u16, &str)] = &[
    (0x010E, "exif_description"),
    (0x010F, "exif_make"),
    (0x0110, "exif_model"),
    (0x0112, "exif_orientation"),
    (0x0131, "exif_software"),
    (0x0132, "exif_datetime"),
    (0x013B, "exif_artist"),
];

pub fn lookup_exif_ifd0_tag(tag_id: u16) -> Option<&'static str> {
    EXIF_IFD0_TAGS
        .iter()
        .find(|(id, _)| *id == tag_id)
        .map(|(_, key)| *key)
}

/// Centralized ECMA-376 OOXML XML namespaces, OPC relationship types, and MIME content types.
pub mod ooxml_ns {
    pub const NS_DRAWINGML_MAIN: &str = "http://schemas.openxmlformats.org/drawingml/2006/main";
    pub const NS_DRAWINGML_CHART: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";
    pub const NS_DRAWINGML_PIC: &str = "http://schemas.openxmlformats.org/drawingml/2006/picture";
    pub const NS_WP_DRAWING: &str =
        "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing";
    pub const NS_OFFICE_MATH: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/math";
    pub const NS_SPREADSHEETML_MAIN: &str =
        "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    pub const NS_SPREADSHEET_DRAWING: &str =
        "http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing";
    pub const NS_PRESENTATIONML_MAIN: &str =
        "http://schemas.openxmlformats.org/presentationml/2006/main";
    pub const NS_PRESENTATIONML_2015_MORPH: &str =
        "http://schemas.microsoft.com/office/powerpoint/2015/09/main";
    pub const NS_MARKUP_COMPAT: &str =
        "http://schemas.openxmlformats.org/markup-compatibility/2006";
    pub const NS_DOC_RELS: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
    pub const NS_PKG_RELS: &str =
        "http://schemas.openxmlformats.org/package/2006/relationships";
    pub const NS_CONTENT_TYPES: &str =
        "http://schemas.openxmlformats.org/package/2006/content-types";

    pub const REL_TYPE_CHART: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/chart";
    pub const REL_TYPE_DRAWING: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/drawing";
    pub const REL_TYPE_NOTES_SLIDE: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/notesSlide";
    pub const REL_TYPE_SLIDE_LAYOUT: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slideLayout";
    pub const REL_TYPE_HYPERLINK: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink";
    pub const REL_TYPE_FOOTNOTES: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/footnotes";
    pub const REL_TYPE_SETTINGS: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/settings";
    pub const REL_TYPE_IMAGE: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image";
    pub const REL_TYPE_WORKSHEET: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet";
    pub const REL_TYPE_SLIDE: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/slide";
    pub const REL_TYPE_COMMENTS: &str =
        "http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments";

    pub const CT_CHART: &str =
        "application/vnd.openxmlformats-officedocument.drawingml.chart+xml";
    pub const CT_DRAWING: &str = "application/vnd.openxmlformats-officedocument.drawing+xml";
    pub const CT_WORKSHEET: &str =
        "application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml";
    pub const CT_SLIDE: &str =
        "application/vnd.openxmlformats-officedocument.presentationml.slide+xml";
    pub const CT_NOTES_SLIDE: &str =
        "application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml";
    pub const CT_FOOTNOTES: &str =
        "application/vnd.openxmlformats-officedocument.wordprocessingml.footnotes+xml";
    pub const CT_SETTINGS: &str =
        "application/vnd.openxmlformats-officedocument.wordprocessingml.settings+xml";
}
