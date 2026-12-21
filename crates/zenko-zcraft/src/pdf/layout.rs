//! High-craft pure-Rust PDF layout & pagination compiler built on `krilla 0.8`.
//!
//! Capabilities:
//! - Strict 60/30/10 document themes (`vermilion_print`, `obsidian_vermilion`, `executive_slate`, `minimal_mono`)
//! - Real TrueType/OpenType glyph width measurement & deterministic mixed-style inline span wrapping
//!   (`**bold**`, `*italic*`, `` `code` `` tinted mono pill, `~~strikethrough~~`, clickable `[label](url)` URI annotations, `[^fn]` superscripts)
//! - Crisp vector GFM task checkboxes (`- [x]` / `- [ ]`) & bottom footnote definitions
//! - True 2-pass Auto Table of Contents (`toc: true`) with dot leaders, exact right-aligned page numbers,
//!   and clickable internal PDF jump links (`XyzDestination`) + native hierarchical PDF Outline/Bookmarks
//! - Optional full-page typographic Cover Page (`cover_page: true`), asymmetric `margins`, `orientation`,
//!   custom `footer_text` (`{{page}}` / `{{total}}`), and data-driven `variables` templates
//! - Orphan-safe headings, callout cards, shaded code blocks, KPI grids, multi-page tables, charts, images & watermarks

use crate::constants::{
    CODE_LINE_HEIGHT_RATIO, DEFAULT_MARGIN_PT, DocumentTheme, FONT_SIZE_BODY, FONT_SIZE_CODE,
    FONT_SIZE_DOC_SUBTITLE, FONT_SIZE_DOC_TITLE, FONT_SIZE_FOOTER, FONT_SIZE_H1, FONT_SIZE_H2,
    FONT_SIZE_H3, FONT_SIZE_H4, FONT_SIZE_TABLE, LINE_HEIGHT_RATIO, MAX_MARGIN_PT, MIN_MARGIN_PT,
    PARAGRAPH_GAP_PT, Rgb8, SECTION_GAP_PT, TABLE_CELL_PAD_X, TABLE_CELL_PAD_Y, resolve_page_size,
    resolve_theme,
};
use crate::error::{ZCraftError, ZCraftResult};
use crate::fonts::{FontBundle, FontRole};
use crate::ir::{CellAlign, TaskItem, ZCraftBlock, parse_markdown_to_blocks_rich};
use crate::pdf::inline::{
    INLINE_CODE_PAD_X, InlineStyle, WrappedRichLine, parse_inline_spans, wrap_inline_spans,
};
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Point, Rect, Size, Transform};
use krilla::image::Image;
use krilla::action::{Action, LinkAction};
use krilla::annotation::{Annotation, LinkAnnotation, Target};
use krilla::destination::{Destination, XyzDestination};
use krilla::outline::{Outline, OutlineNode};
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke};
use krilla::surface::Surface;
use krilla::text::TextDirection;
use serde::{Deserialize, Serialize};
use std::path::Path as StdPath;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct PdfMargins {
    #[serde(default = "default_margin_pt")]
    pub top: f32,
    #[serde(default = "default_margin_pt")]
    pub right: f32,
    #[serde(default = "default_margin_pt")]
    pub bottom: f32,
    #[serde(default = "default_margin_pt")]
    pub left: f32,
}

impl Default for PdfMargins {
    fn default() -> Self {
        Self::uniform(DEFAULT_MARGIN_PT)
    }
}

impl PdfMargins {
    pub const fn uniform(m: f32) -> Self {
        Self {
            top: m,
            right: m,
            bottom: m,
            left: m,
        }
    }

    pub fn clamped(self) -> Self {
        Self {
            top: self.top.clamp(MIN_MARGIN_PT, MAX_MARGIN_PT),
            right: self.right.clamp(MIN_MARGIN_PT, MAX_MARGIN_PT),
            bottom: self.bottom.clamp(MIN_MARGIN_PT, MAX_MARGIN_PT),
            left: self.left.clamp(MIN_MARGIN_PT, MAX_MARGIN_PT),
        }
    }
}

fn default_margin_pt() -> f32 {
    DEFAULT_MARGIN_PT
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PdfCreateSpec {
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub subtitle: Option<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub header_text: Option<String>,
    #[serde(default)]
    pub footer_text: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub page_size: Option<String>,
    #[serde(default)]
    pub orientation: Option<String>,
    #[serde(default)]
    pub margin_pt: Option<f32>,
    #[serde(default)]
    pub margins: Option<PdfMargins>,
    #[serde(default = "default_true")]
    pub page_numbers: bool,
    #[serde(default)]
    pub toc: bool,
    #[serde(default)]
    pub cover_page: bool,
    #[serde(default)]
    pub watermark: Option<String>,
    #[serde(default)]
    pub markdown: Option<String>,
    #[serde(default)]
    pub blocks: Vec<ZCraftBlock>,
    #[serde(default)]
    pub variables: Option<serde_json::Value>,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfBuildReceipt {
    pub pages: usize,
    pub bytes: usize,
    pub blocks_rendered: usize,
    pub theme: String,
    pub page_size: String,
    pub fonts_embedded: Vec<String>,
    #[serde(default)]
    pub bookmarks_count: usize,
    #[serde(default)]
    pub links_count: usize,
    #[serde(default)]
    pub toc_entries: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layout_warnings: Vec<String>,
}

// ── Retained Vector Draw Command List (Enables 2-Pass Total Page Count & TOC) ─

enum DrawOp {
    FillRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        color: Rgb8,
        opacity: f32,
    },
    StrokeLine {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        width: f32,
        color: Rgb8,
    },
    StrokePolyline {
        points: Vec<(f32, f32)>,
        width: f32,
        color: Rgb8,
    },
    StrokeRect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        width: f32,
        color: Rgb8,
    },
    Text {
        x: f32,
        baseline_y: f32,
        role: FontRole,
        size_pt: f32,
        color: Rgb8,
        opacity: f32,
        text: String,
    },
    RotatedText {
        cx: f32,
        cy: f32,
        angle_deg: f32,
        role: FontRole,
        size_pt: f32,
        color: Rgb8,
        opacity: f32,
        text: String,
    },
    RasterImage {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        image: Image,
    },
    Chart {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        spec: crate::charts::ChartSpec,
        theme: &'static DocumentTheme,
    },
}

#[derive(Debug, Clone)]
enum PageAnnotation {
    Uri {
        rect: (f32, f32, f32, f32),
        url: String,
        alt: String,
    },
    InternalJump {
        rect: (f32, f32, f32, f32),
        target_page_idx: usize,
        target_y: f32,
        alt: String,
    },
}

#[derive(Debug, Clone)]
struct HeadingAnchor {
    level: u8,
    title: String,
    page_idx: usize,
    y_pt: f32,
}

struct PagePlan {
    ops: Vec<DrawOp>,
    annotations: Vec<PageAnnotation>,
}

struct LayoutEngine<'a> {
    fonts: &'a FontBundle,
    theme: &'static DocumentTheme,
    page_w: f32,
    page_h: f32,
    margins: PdfMargins,
    header_reserve: f32,
    footer_reserve: f32,
    pages: Vec<PagePlan>,
    headings: Vec<HeadingAnchor>,
    y: f32,
    warnings: Vec<String>,
}

impl<'a> LayoutEngine<'a> {
    fn new(
        fonts: &'a FontBundle,
        theme: &'static DocumentTheme,
        page_w: f32,
        page_h: f32,
        margins: PdfMargins,
        has_header: bool,
        has_footer: bool,
    ) -> Self {
        let header_reserve = match has_header {
            true => 20.0,
            false => 0.0,
        };
        let footer_reserve = match has_footer {
            true => 22.0,
            false => 0.0,
        };
        let mut engine = Self {
            fonts,
            theme,
            page_w,
            page_h,
            margins,
            header_reserve,
            footer_reserve,
            pages: Vec::new(),
            headings: Vec::new(),
            y: margins.top + header_reserve,
            warnings: Vec::new(),
        };
        engine.start_new_page();
        engine
    }

    fn content_x(&self) -> f32 {
        self.margins.left
    }

    fn content_w(&self) -> f32 {
        (self.page_w - self.margins.left - self.margins.right).max(72.0)
    }

    fn top_y(&self) -> f32 {
        self.margins.top + self.header_reserve
    }

    fn bottom_y(&self) -> f32 {
        (self.page_h - self.margins.bottom - self.footer_reserve).max(self.top_y() + 36.0)
    }

    fn remaining_h(&self) -> f32 {
        (self.bottom_y() - self.y).max(0.0)
    }

    fn current_page_idx(&self) -> usize {
        self.pages.len().saturating_sub(1)
    }

    fn start_new_page(&mut self) {
        let mut ops = Vec::new();
        if self.theme.paint_page_bg {
            ops.push(DrawOp::FillRect {
                x: 0.0,
                y: 0.0,
                w: self.page_w,
                h: self.page_h,
                color: self.theme.page_bg,
                opacity: 1.0,
            });
        }
        self.pages.push(PagePlan {
            ops,
            annotations: Vec::new(),
        });
        self.y = self.top_y();
    }

    fn ensure_space(&mut self, needed_h: f32) {
        if needed_h > self.remaining_h() && self.y > self.top_y() + 1.0 {
            self.start_new_page();
        }
    }

    fn push_op(&mut self, op: DrawOp) {
        if let Some(page) = self.pages.last_mut() {
            page.ops.push(op);
        }
    }

    fn push_annotation(&mut self, ann: PageAnnotation) {
        if let Some(page) = self.pages.last_mut() {
            page.annotations.push(ann);
        }
    }

    /// Renders a dedicated full-page typographic cover page (60/30/10 discipline).
    fn render_full_cover_page(&mut self, spec: &PdfCreateSpec) {
        // Left vertical accent stripe (10% accent)
        self.push_op(DrawOp::FillRect {
            x: 0.0,
            y: 0.0,
            w: 6.0,
            h: self.page_h,
            color: self.theme.accent,
            opacity: 1.0,
        });

        let x = self.content_x() + 8.0;
        let w = (self.content_w() - 16.0).max(120.0);
        let mut cy = (self.page_h * 0.28).max(self.margins.top + 48.0);

        // Short horizontal accent bar
        self.push_op(DrawOp::FillRect {
            x,
            y: cy,
            w: 56.0,
            h: 3.5,
            color: self.theme.accent,
            opacity: 1.0,
        });
        cy += 22.0;

        let title = spec
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Document");
        let title_size = (FONT_SIZE_DOC_TITLE + 7.0).min(30.0);
        let title_lh = title_size * 1.24;
        for line in self
            .fonts
            .face(FontRole::Bold)
            .wrap_text(title_size, title, w)
        {
            self.push_op(DrawOp::Text {
                x,
                baseline_y: cy + title_size * 0.82,
                role: FontRole::Bold,
                size_pt: title_size,
                color: self.theme.ink_primary,
                opacity: 1.0,
                text: line,
            });
            cy += title_lh;
        }

        if let Some(sub) = spec
            .subtitle
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            cy += 8.0;
            let sub_size = FONT_SIZE_DOC_SUBTITLE + 2.0;
            let sub_lh = sub_size * 1.42;
            for line in self
                .fonts
                .face(FontRole::Regular)
                .wrap_text(sub_size, sub, w)
            {
                self.push_op(DrawOp::Text {
                    x,
                    baseline_y: cy + sub_size * 0.82,
                    role: FontRole::Regular,
                    size_pt: sub_size,
                    color: self.theme.ink_muted,
                    opacity: 1.0,
                    text: line,
                });
                cy += sub_lh;
            }
        }

        cy += 22.0;
        self.push_op(DrawOp::StrokeLine {
            x1: x,
            y1: cy,
            x2: x + w,
            y2: cy,
            width: 0.75,
            color: self.theme.border,
        });

        let mut meta_rows: Vec<(&str, &str)> = Vec::new();
        if let Some(author) = spec
            .author
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            meta_rows.push(("AUTHOR", author));
        }
        if let Some(subject) = spec
            .subject
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            meta_rows.push(("SUBJECT", subject));
        }
        if !meta_rows.is_empty() {
            let mut my = (self.page_h - self.margins.bottom - 26.0 * (meta_rows.len() as f32))
                .max(cy + 24.0);
            for (label, val) in meta_rows {
                self.push_op(DrawOp::Text {
                    x,
                    baseline_y: my + FONT_SIZE_FOOTER * 0.85,
                    role: FontRole::Bold,
                    size_pt: FONT_SIZE_FOOTER,
                    color: self.theme.accent,
                    opacity: 1.0,
                    text: label.to_string(),
                });
                self.push_op(DrawOp::Text {
                    x: x + 76.0,
                    baseline_y: my + FONT_SIZE_BODY * 0.82,
                    role: FontRole::Regular,
                    size_pt: FONT_SIZE_BODY,
                    color: self.theme.ink_primary,
                    opacity: 1.0,
                    text: val.to_string(),
                });
                my += 20.0;
            }
        }

        self.start_new_page();
    }

    /// Renders a styled 2-pass Table of Contents with dot leaders, right-aligned page numbers,
    /// and clickable internal PDF jump links (`XyzDestination`).
    fn render_toc_section(&mut self, entries: &[HeadingAnchor], page_offset: usize) {
        if entries.is_empty() {
            return;
        }
        let x = self.content_x();
        let w = self.content_w();

        self.push_op(DrawOp::FillRect {
            x,
            y: self.y,
            w: 36.0,
            h: 2.5,
            color: self.theme.accent,
            opacity: 1.0,
        });
        self.y += 10.0;
        self.push_op(DrawOp::Text {
            x,
            baseline_y: self.y + FONT_SIZE_H1 * 0.82,
            role: FontRole::Bold,
            size_pt: FONT_SIZE_H1,
            color: self.theme.ink_primary,
            opacity: 1.0,
            text: "Table of Contents".to_string(),
        });
        self.y += FONT_SIZE_H1 * 1.45;
        self.push_op(DrawOp::StrokeLine {
            x1: x,
            y1: self.y,
            x2: x + w,
            y2: self.y,
            width: 0.65,
            color: self.theme.border,
        });
        self.y += 12.0;

        let dot_w = self
            .fonts
            .face(FontRole::Regular)
            .measure_width_pt(FONT_SIZE_BODY, " .")
            .max(3.5);

        for entry in entries {
            let is_h1 = entry.level <= 1;
            let row_sz = if is_h1 {
                FONT_SIZE_BODY + 0.3
            } else {
                FONT_SIZE_BODY - 0.5
            };
            let row_lh = row_sz * 1.62;
            self.ensure_space(row_lh);

            let indent = match entry.level {
                1 => 0.0,
                2 => 14.0,
                _ => 28.0,
            };
            let role = if is_h1 {
                FontRole::Bold
            } else {
                FontRole::Regular
            };
            let color = if is_h1 {
                self.theme.ink_primary
            } else {
                self.theme.ink_muted
            };

            let target_page_idx = page_offset + entry.page_idx;
            let page_num_str = format!("{}", target_page_idx + 1);
            let num_w = self
                .fonts
                .face(FontRole::Bold)
                .measure_width_pt(row_sz, &page_num_str);

            let max_title_w = (w - indent - num_w - 28.0).max(48.0);
            let fitted_title =
                fit_single_line(self.fonts.face(role), row_sz, &entry.title, max_title_w);
            let title_w = self.fonts.face(role).measure_width_pt(row_sz, &fitted_title);

            let row_top = self.y;
            let baseline = row_top + row_sz * 0.82;

            self.push_op(DrawOp::Text {
                x: x + indent,
                baseline_y: baseline,
                role,
                size_pt: row_sz,
                color,
                opacity: 1.0,
                text: fitted_title.clone(),
            });

            // Dot leader connecting title end to right-aligned page number
            let leader_start = x + indent + title_w + 6.0;
            let leader_end = x + w - num_w - 6.0;
            if leader_end - leader_start > dot_w * 2.0 {
                let dots_count = ((leader_end - leader_start) / dot_w).floor() as usize;
                let dots: String = " .".repeat(dots_count.min(180));
                self.push_op(DrawOp::Text {
                    x: leader_start,
                    baseline_y: baseline,
                    role: FontRole::Regular,
                    size_pt: FONT_SIZE_BODY,
                    color: self.theme.border,
                    opacity: 1.0,
                    text: dots,
                });
            }

            self.push_op(DrawOp::Text {
                x: x + w - num_w,
                baseline_y: baseline,
                role: FontRole::Bold,
                size_pt: row_sz,
                color: self.theme.accent,
                opacity: 1.0,
                text: page_num_str,
            });

            self.push_annotation(PageAnnotation::InternalJump {
                rect: (x + indent, row_top, w - indent, row_lh),
                target_page_idx,
                target_y: entry.y_pt,
                alt: format!("Jump to {}", entry.title),
            });

            self.y += row_lh;
        }
    }

    fn render_cover_banner(&mut self, spec: &PdfCreateSpec) {
        let Some(title) = spec
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            return;
        };
        let x = self.content_x();
        let w = self.content_w();
        let title_lines = self
            .fonts
            .face(FontRole::Bold)
            .wrap_text(FONT_SIZE_DOC_TITLE, title, w - 12.0);
        let title_lh = FONT_SIZE_DOC_TITLE * 1.24;

        // Top 3pt accent rule (10% signature color)
        self.push_op(DrawOp::FillRect {
            x,
            y: self.y,
            w: 44.0,
            h: 3.0,
            color: self.theme.accent,
            opacity: 1.0,
        });
        self.y += 12.0;

        for line in title_lines {
            let baseline = self.y + FONT_SIZE_DOC_TITLE * 0.82;
            self.push_op(DrawOp::Text {
                x,
                baseline_y: baseline,
                role: FontRole::Bold,
                size_pt: FONT_SIZE_DOC_TITLE,
                color: self.theme.ink_primary,
                opacity: 1.0,
                text: line,
            });
            self.y += title_lh;
        }

        if let Some(sub) = spec
            .subtitle
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            self.y += 2.0;
            let sub_lines =
                self.fonts
                    .face(FontRole::Regular)
                    .wrap_text(FONT_SIZE_DOC_SUBTITLE, sub, w);
            let sub_lh = FONT_SIZE_DOC_SUBTITLE * LINE_HEIGHT_RATIO;
            for line in sub_lines {
                let baseline = self.y + FONT_SIZE_DOC_SUBTITLE * 0.82;
                self.push_op(DrawOp::Text {
                    x,
                    baseline_y: baseline,
                    role: FontRole::Regular,
                    size_pt: FONT_SIZE_DOC_SUBTITLE,
                    color: self.theme.ink_muted,
                    opacity: 1.0,
                    text: line,
                });
                self.y += sub_lh;
            }
        }

        let mut meta_parts = Vec::new();
        if let Some(author) = spec
            .author
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            meta_parts.push(author.to_string());
        }
        if let Some(subject) = spec
            .subject
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            meta_parts.push(subject.to_string());
        }
        if !meta_parts.is_empty() {
            self.y += 3.0;
            let meta_line = meta_parts.join("  ·  ");
            self.push_op(DrawOp::Text {
                x,
                baseline_y: self.y + FONT_SIZE_FOOTER * 0.85,
                role: FontRole::Regular,
                size_pt: FONT_SIZE_FOOTER + 0.5,
                color: self.theme.ink_muted,
                opacity: 1.0,
                text: meta_line,
            });
            self.y += (FONT_SIZE_FOOTER + 0.5) * 1.4;
        }

        self.y += 6.0;
        self.push_op(DrawOp::StrokeLine {
            x1: x,
            y1: self.y,
            x2: x + w,
            y2: self.y,
            width: 0.75,
            color: self.theme.border,
        });
        self.y += SECTION_GAP_PT;
    }

    fn draw_rich_line(
        &mut self,
        start_x: f32,
        line_top_y: f32,
        base_size_pt: f32,
        base_color: Rgb8,
        line: &WrappedRichLine,
    ) {
        let baseline = line_top_y + base_size_pt * 0.82;
        for run in &line.runs {
            let rx = start_x + run.x_offset;
            let run_color = if run.style.link_url.is_some() || run.style.superscript {
                self.theme.accent
            } else {
                base_color
            };

            if run.style.code {
                let pill_h = base_size_pt * 1.18;
                let pill_y = line_top_y + (base_size_pt * 0.04);
                self.push_op(DrawOp::FillRect {
                    x: rx,
                    y: pill_y,
                    w: run.width_pt,
                    h: pill_h,
                    color: self.theme.surface,
                    opacity: 1.0,
                });
                self.push_op(DrawOp::StrokeRect {
                    x: rx,
                    y: pill_y,
                    w: run.width_pt,
                    h: pill_h,
                    width: 0.4,
                    color: self.theme.border,
                });
            }

            let text_x = if run.style.code {
                rx + INLINE_CODE_PAD_X
            } else {
                rx
            };
            let text_baseline = if run.style.superscript {
                baseline - base_size_pt * 0.30
            } else {
                baseline
            };

            self.push_op(DrawOp::Text {
                x: text_x,
                baseline_y: text_baseline,
                role: run.role,
                size_pt: run.size_pt,
                color: run_color,
                opacity: 1.0,
                text: run.text.clone(),
            });

            if run.style.strike {
                let sy = baseline - run.size_pt * 0.30;
                self.push_op(DrawOp::StrokeLine {
                    x1: rx,
                    y1: sy,
                    x2: rx + run.width_pt,
                    y2: sy,
                    width: 0.65,
                    color: run_color,
                });
            }

            if let Some(ref url) = run.style.link_url {
                let uy = baseline + 1.4;
                self.push_op(DrawOp::StrokeLine {
                    x1: rx,
                    y1: uy,
                    x2: rx + run.width_pt,
                    y2: uy,
                    width: 0.55,
                    color: self.theme.accent,
                });
                self.push_annotation(PageAnnotation::Uri {
                    rect: (rx, line_top_y, run.width_pt, base_size_pt * 1.25),
                    url: url.clone(),
                    alt: format!("{} ({})", run.text.trim(), url),
                });
            }
        }
    }

    fn render_chart(&mut self, chart: &crate::charts::ChartSpec) {
        let chart_h = 216.0_f32;
        self.ensure_space(chart_h + PARAGRAPH_GAP_PT);
        let x = self.content_x();
        let w = self.content_w();
        let y = self.y;
        self.push_op(DrawOp::Chart {
            x,
            y,
            w,
            h: chart_h,
            spec: chart.clone(),
            theme: self.theme,
        });
        self.y += chart_h + SECTION_GAP_PT;
    }

    fn render_block(&mut self, block: &ZCraftBlock) {
        match block {
            ZCraftBlock::Heading { level, text } => self.render_heading(*level, text),
            ZCraftBlock::Paragraph {
                text,
                bold,
                italic,
                muted,
            } => self.render_paragraph(text, *bold, *italic, *muted),
            ZCraftBlock::BulletList { items } => self.render_list(items, false),
            ZCraftBlock::OrderedList { items } => self.render_list(items, true),
            ZCraftBlock::TaskList { items } => self.render_task_list(items),
            ZCraftBlock::Table {
                caption,
                headers,
                rows,
                alignments,
            } => self.render_table(caption.as_deref(), headers, rows, alignments),
            ZCraftBlock::Callout { title, text } => self.render_callout(title.as_deref(), text),
            ZCraftBlock::CodeBlock { language, code } => {
                self.render_code_block(language.as_deref(), code)
            }
            ZCraftBlock::KeyValue { pairs } => self.render_key_value(pairs),
            ZCraftBlock::Image {
                path,
                caption,
                max_width_pt,
                max_height_pt,
            } => self.render_image(path, caption.as_deref(), *max_width_pt, *max_height_pt),
            ZCraftBlock::Chart { chart } => self.render_chart(chart),
            ZCraftBlock::Divider => self.render_divider(),
            ZCraftBlock::PageBreak => {
                if self.y > self.top_y() + 1.0 {
                    self.start_new_page();
                }
            }
        }
    }

    fn render_heading(&mut self, level: u8, text: &str) {
        let size = match level {
            1 => FONT_SIZE_H1,
            2 => FONT_SIZE_H2,
            3 => FONT_SIZE_H3,
            _ => FONT_SIZE_H4,
        };
        let lh = size * 1.30;
        let x = self.content_x();
        let w = self.content_w();
        let lines = self.fonts.face(FontRole::Bold).wrap_text(size, text, w);
        let top_pad = match self.y > self.top_y() + 2.0 {
            true => match level {
                1 => SECTION_GAP_PT,
                2 => 11.0,
                _ => 8.0,
            },
            false => 0.0,
        };
        // Keep-with-next orphan protection: heading + at least 2 body lines must fit
        let needed = top_pad + (lines.len() as f32) * lh + FONT_SIZE_BODY * LINE_HEIGHT_RATIO * 2.0;
        self.ensure_space(needed);
        if self.y > self.top_y() + 2.0 {
            self.y += top_pad;
        }

        // Record heading anchor for 2-pass TOC & native PDF Outline/Bookmarks
        self.headings.push(HeadingAnchor {
            level: level.clamp(1, 4),
            title: text.trim().to_string(),
            page_idx: self.current_page_idx(),
            y_pt: self.y,
        });

        for line in lines {
            self.push_op(DrawOp::Text {
                x,
                baseline_y: self.y + size * 0.82,
                role: FontRole::Bold,
                size_pt: size,
                color: self.theme.ink_primary,
                opacity: 1.0,
                text: line,
            });
            self.y += lh;
        }
        if level == 1 {
            self.y += 2.0;
            self.push_op(DrawOp::StrokeLine {
                x1: x,
                y1: self.y,
                x2: x + w,
                y2: self.y,
                width: 0.65,
                color: self.theme.border,
            });
            self.push_op(DrawOp::FillRect {
                x,
                y: self.y - 0.8,
                w: 32.0,
                h: 1.6,
                color: self.theme.accent,
                opacity: 1.0,
            });
            self.y += 7.0;
        } else {
            self.y += 4.5;
        }
    }

    fn render_paragraph(&mut self, text: &str, bold: bool, italic: bool, muted: bool) {
        let base_style = InlineStyle {
            bold,
            italic,
            ..Default::default()
        };
        let color = match muted {
            true => self.theme.ink_muted,
            false => self.theme.ink_primary,
        };
        let lh = FONT_SIZE_BODY * LINE_HEIGHT_RATIO;
        let x = self.content_x();
        let spans = parse_inline_spans(text, base_style);
        let lines = wrap_inline_spans(self.fonts, FONT_SIZE_BODY, &spans, self.content_w());

        for line in &lines {
            self.ensure_space(lh);
            let top = self.y;
            self.draw_rich_line(x, top, FONT_SIZE_BODY, color, line);
            self.y += lh;
        }
        self.y += PARAGRAPH_GAP_PT;
    }

    fn render_list(&mut self, items: &[String], ordered: bool) {
        let lh = FONT_SIZE_BODY * LINE_HEIGHT_RATIO;
        let x = self.content_x();
        let indent = 16.0_f32;
        let text_w = (self.content_w() - indent).max(60.0);

        for (idx, item) in items.iter().enumerate() {
            let spans = parse_inline_spans(item, InlineStyle::default());
            let lines = wrap_inline_spans(self.fonts, FONT_SIZE_BODY, &spans, text_w);
            self.ensure_space(lh);
            let marker = match ordered {
                true => format!("{}.", idx + 1),
                false => "•".to_string(),
            };
            self.push_op(DrawOp::Text {
                x: x + 3.0,
                baseline_y: self.y + FONT_SIZE_BODY * 0.82,
                role: FontRole::Bold,
                size_pt: FONT_SIZE_BODY,
                color: self.theme.accent,
                opacity: 1.0,
                text: marker,
            });
            for (line_idx, line) in lines.iter().enumerate() {
                if line_idx > 0 {
                    self.ensure_space(lh);
                }
                let top = self.y;
                self.draw_rich_line(
                    x + indent,
                    top,
                    FONT_SIZE_BODY,
                    self.theme.ink_primary,
                    line,
                );
                self.y += lh;
            }
            self.y += 2.5;
        }
        self.y += PARAGRAPH_GAP_PT * 0.7;
    }

    fn render_task_list(&mut self, items: &[TaskItem]) {
        let lh = FONT_SIZE_BODY * LINE_HEIGHT_RATIO;
        let x = self.content_x();
        let indent = 18.0_f32;
        let text_w = (self.content_w() - indent).max(60.0);
        let box_sz = 9.0_f32;

        for item in items {
            let spans = parse_inline_spans(&item.text, InlineStyle::default());
            let lines = wrap_inline_spans(self.fonts, FONT_SIZE_BODY, &spans, text_w);
            self.ensure_space(lh);

            let bx = x + 2.5;
            let by = self.y + 1.4;
            if item.checked {
                self.push_op(DrawOp::FillRect {
                    x: bx,
                    y: by,
                    w: box_sz,
                    h: box_sz,
                    color: self.theme.accent,
                    opacity: 1.0,
                });
                self.push_op(DrawOp::StrokePolyline {
                    points: vec![
                        (bx + 2.0, by + 4.7),
                        (bx + 3.9, by + 6.7),
                        (bx + 7.2, by + 2.4),
                    ],
                    width: 1.35,
                    color: self.theme.page_bg,
                });
            } else {
                self.push_op(DrawOp::StrokeRect {
                    x: bx,
                    y: by,
                    w: box_sz,
                    h: box_sz,
                    width: 0.9,
                    color: self.theme.border,
                });
            }

            let text_color = if item.checked {
                self.theme.ink_muted
            } else {
                self.theme.ink_primary
            };
            for (line_idx, line) in lines.iter().enumerate() {
                if line_idx > 0 {
                    self.ensure_space(lh);
                }
                let top = self.y;
                self.draw_rich_line(x + indent, top, FONT_SIZE_BODY, text_color, line);
                self.y += lh;
            }
            self.y += 3.0;
        }
        self.y += PARAGRAPH_GAP_PT * 0.7;
    }

    fn render_callout(&mut self, title: Option<&str>, text: &str) {
        let x = self.content_x();
        let w = self.content_w();
        let pad_x = 12.0;
        let pad_y = 9.0;
        let inner_w = (w - pad_x * 2.0 - 3.0).max(60.0);
        let lh = FONT_SIZE_BODY * LINE_HEIGHT_RATIO;
        let spans = parse_inline_spans(text, InlineStyle::default());
        let body_lines = wrap_inline_spans(self.fonts, FONT_SIZE_BODY, &spans, inner_w);
        let title_h = match title.filter(|t| !t.trim().is_empty()) {
            Some(_) => FONT_SIZE_BODY * 1.45,
            None => 0.0,
        };
        let box_h = pad_y * 2.0 + title_h + (body_lines.len() as f32) * lh;
        self.ensure_space(box_h);

        let top = self.y;
        self.push_op(DrawOp::FillRect {
            x,
            y: top,
            w,
            h: box_h,
            color: self.theme.surface,
            opacity: 1.0,
        });
        self.push_op(DrawOp::FillRect {
            x,
            y: top,
            w: 3.0,
            h: box_h,
            color: self.theme.accent,
            opacity: 1.0,
        });

        let mut cy = top + pad_y;
        if let Some(t) = title.filter(|s| !s.trim().is_empty()) {
            self.push_op(DrawOp::Text {
                x: x + pad_x + 2.0,
                baseline_y: cy + FONT_SIZE_BODY * 0.82,
                role: FontRole::Bold,
                size_pt: FONT_SIZE_BODY,
                color: self.theme.accent,
                opacity: 1.0,
                text: t.to_string(),
            });
            cy += title_h;
        }
        for line in &body_lines {
            self.draw_rich_line(
                x + pad_x + 2.0,
                cy,
                FONT_SIZE_BODY,
                self.theme.ink_primary,
                line,
            );
            cy += lh;
        }
        self.y = top + box_h + PARAGRAPH_GAP_PT;
    }

    fn render_footnotes(&mut self, footnotes: &[(String, String)]) {
        if footnotes.is_empty() {
            return;
        }
        let fn_sz = FONT_SIZE_FOOTER + 0.5;
        let fn_lh = fn_sz * 1.42;
        self.ensure_space(28.0 + fn_lh);
        self.y += 10.0;
        let x = self.content_x();
        self.push_op(DrawOp::StrokeLine {
            x1: x,
            y1: self.y,
            x2: x + (self.content_w() * 0.35).max(80.0),
            y2: self.y,
            width: 0.6,
            color: self.theme.border,
        });
        self.y += 8.0;

        for (id, body) in footnotes {
            let label = format!("[{id}] ");
            let label_w = self
                .fonts
                .face(FontRole::Bold)
                .measure_width_pt(fn_sz, &label);
            let spans = parse_inline_spans(body, InlineStyle::default());
            let lines = wrap_inline_spans(
                self.fonts,
                fn_sz,
                &spans,
                (self.content_w() - label_w - 4.0).max(60.0),
            );
            self.ensure_space(fn_lh);
            self.push_op(DrawOp::Text {
                x,
                baseline_y: self.y + fn_sz * 0.82,
                role: FontRole::Bold,
                size_pt: fn_sz,
                color: self.theme.accent,
                opacity: 1.0,
                text: label,
            });
            for (l_idx, line) in lines.iter().enumerate() {
                if l_idx > 0 {
                    self.ensure_space(fn_lh);
                }
                let top = self.y;
                self.draw_rich_line(x + label_w + 2.0, top, fn_sz, self.theme.ink_muted, line);
                self.y += fn_lh;
            }
            self.y += 2.0;
        }
    }

    fn render_code_block(&mut self, language: Option<&str>, code: &str) {
        let x = self.content_x();
        let w = self.content_w();
        let pad_x = 10.0;
        let pad_y = 8.0;
        let inner_w = (w - pad_x * 2.0).max(60.0);
        let lh = FONT_SIZE_CODE * CODE_LINE_HEIGHT_RATIO;
        let wrapped = self
            .fonts
            .face(FontRole::Mono)
            .wrap_code(FONT_SIZE_CODE, code, inner_w);

        let mut cursor = 0usize;
        let mut first_chunk = true;
        while cursor < wrapped.len() {
            let lang_h = match (first_chunk, language.filter(|l| !l.is_empty())) {
                (true, Some(_)) => 13.0,
                _ => 0.0,
            };
            let min_chunk_h = pad_y * 2.0 + lang_h + lh * 2.0_f32.min(wrapped.len() as f32);
            self.ensure_space(min_chunk_h);

            let avail = (self.remaining_h() - pad_y * 2.0 - lang_h).max(lh);
            let max_lines = (avail / lh).floor().max(1.0) as usize;
            let end = (cursor + max_lines).min(wrapped.len());
            let slice = &wrapped[cursor..end];
            let box_h = pad_y * 2.0 + lang_h + (slice.len() as f32) * lh;
            let top = self.y;

            self.push_op(DrawOp::FillRect {
                x,
                y: top,
                w,
                h: box_h,
                color: self.theme.surface,
                opacity: 1.0,
            });
            self.push_op(DrawOp::StrokeRect {
                x,
                y: top,
                w,
                h: box_h,
                width: 0.5,
                color: self.theme.border,
            });

            let mut cy = top + pad_y;
            if first_chunk
                && let Some(lang) = language.filter(|l| !l.is_empty())
            {
                self.push_op(DrawOp::Text {
                    x: x + pad_x,
                    baseline_y: cy + FONT_SIZE_FOOTER * 0.82,
                    role: FontRole::Bold,
                    size_pt: FONT_SIZE_FOOTER,
                    color: self.theme.ink_muted,
                    opacity: 1.0,
                    text: lang.to_ascii_uppercase(),
                });
                cy += lang_h;
            }
            for line in slice {
                self.push_op(DrawOp::Text {
                    x: x + pad_x,
                    baseline_y: cy + FONT_SIZE_CODE * 0.82,
                    role: FontRole::Mono,
                    size_pt: FONT_SIZE_CODE,
                    color: self.theme.ink_primary,
                    opacity: 1.0,
                    text: line.clone(),
                });
                cy += lh;
            }
            self.y = top + box_h + 4.0;
            cursor = end;
            first_chunk = false;
            if cursor < wrapped.len() {
                self.start_new_page();
            }
        }
        self.y += PARAGRAPH_GAP_PT * 0.6;
    }

    fn render_key_value(&mut self, pairs: &[(String, String)]) {
        if pairs.is_empty() {
            return;
        }
        let x = self.content_x();
        let w = self.content_w();
        let cols = pairs.len().min(3).max(1);
        let gap = 8.0;
        let card_w = (w - gap * ((cols - 1) as f32)) / (cols as f32);
        let card_h = 42.0;

        for row in pairs.chunks(cols) {
            self.ensure_space(card_h + 6.0);
            let top = self.y;
            for (c_idx, (k, v)) in row.iter().enumerate() {
                let cx = x + (c_idx as f32) * (card_w + gap);
                self.push_op(DrawOp::FillRect {
                    x: cx,
                    y: top,
                    w: card_w,
                    h: card_h,
                    color: self.theme.surface,
                    opacity: 1.0,
                });
                self.push_op(DrawOp::StrokeRect {
                    x: cx,
                    y: top,
                    w: card_w,
                    h: card_h,
                    width: 0.5,
                    color: self.theme.border,
                });
                self.push_op(DrawOp::FillRect {
                    x: cx,
                    y: top,
                    w: card_w,
                    h: 2.0,
                    color: self.theme.accent,
                    opacity: 1.0,
                });
                let k_fit = fit_single_line(
                    self.fonts.face(FontRole::Regular),
                    FONT_SIZE_FOOTER,
                    k,
                    card_w - 14.0,
                );
                let v_fit = fit_single_line(
                    self.fonts.face(FontRole::Bold),
                    FONT_SIZE_H3,
                    v,
                    card_w - 14.0,
                );
                self.push_op(DrawOp::Text {
                    x: cx + 7.0,
                    baseline_y: top + 14.5,
                    role: FontRole::Regular,
                    size_pt: FONT_SIZE_FOOTER,
                    color: self.theme.ink_muted,
                    opacity: 1.0,
                    text: k_fit,
                });
                self.push_op(DrawOp::Text {
                    x: cx + 7.0,
                    baseline_y: top + 31.5,
                    role: FontRole::Bold,
                    size_pt: FONT_SIZE_H3,
                    color: self.theme.ink_primary,
                    opacity: 1.0,
                    text: v_fit,
                });
            }
            self.y = top + card_h + gap;
        }
        self.y += PARAGRAPH_GAP_PT * 0.4;
    }

    fn render_table(
        &mut self,
        caption: Option<&str>,
        headers: &[String],
        rows: &[Vec<String>],
        alignments: &[CellAlign],
    ) {
        let col_count = headers
            .len()
            .max(rows.iter().map(Vec::len).max().unwrap_or(0));
        if col_count == 0 {
            return;
        }
        let x = self.content_x();
        let w = self.content_w();
        let col_widths = compute_proportional_col_widths(self.fonts, headers, rows, col_count, w);
        let lh = FONT_SIZE_TABLE * 1.32;

        if let Some(cap) = caption.filter(|s| !s.trim().is_empty()) {
            self.ensure_space(FONT_SIZE_TABLE * 4.0);
            self.push_op(DrawOp::Text {
                x,
                baseline_y: self.y + FONT_SIZE_TABLE * 0.82,
                role: FontRole::Italic,
                size_pt: FONT_SIZE_TABLE,
                color: self.theme.ink_muted,
                opacity: 1.0,
                text: cap.to_string(),
            });
            self.y += FONT_SIZE_TABLE * 1.45;
        }

        let header_style = InlineStyle {
            bold: true,
            ..Default::default()
        };
        let header_wrapped = wrap_table_row_rich(self.fonts, &header_style, headers, &col_widths);
        let header_h = match headers.is_empty() {
            true => 0.0,
            false => row_height_pt_rich(&header_wrapped, lh),
        };

        let draw_header = |engine: &mut LayoutEngine<'a>| {
            if headers.is_empty() {
                return;
            }
            let top = engine.y;
            engine.push_op(DrawOp::FillRect {
                x,
                y: top,
                w,
                h: header_h,
                color: engine.theme.surface,
                opacity: 1.0,
            });
            engine.push_op(DrawOp::StrokeRect {
                x,
                y: top,
                w,
                h: header_h,
                width: 0.5,
                color: engine.theme.border,
            });
            engine.push_op(DrawOp::StrokeLine {
                x1: x,
                y1: top + header_h,
                x2: x + w,
                y2: top + header_h,
                width: 1.2,
                color: engine.theme.accent,
            });
            draw_row_cells_rich(
                engine,
                x,
                top,
                &col_widths,
                &header_wrapped,
                alignments,
                engine.theme.ink_primary,
                lh,
            );
            engine.y = top + header_h;
        };

        // Ensure header + first row fit together on initial draw
        let body_style = InlineStyle::default();
        let first_row_h = rows.first().map_or(0.0, |r| {
            let wrapped = wrap_table_row_rich(self.fonts, &body_style, r, &col_widths);
            row_height_pt_rich(&wrapped, lh)
        });
        self.ensure_space(header_h + first_row_h + 4.0);
        draw_header(self);

        for (r_idx, row) in rows.iter().enumerate() {
            let wrapped = wrap_table_row_rich(self.fonts, &body_style, row, &col_widths);
            let row_h = row_height_pt_rich(&wrapped, lh);
            if row_h > self.remaining_h() && self.y > self.top_y() + 1.0 {
                self.start_new_page();
                draw_header(self);
            }
            let top = self.y;
            if r_idx % 2 == 1 {
                self.push_op(DrawOp::FillRect {
                    x,
                    y: top,
                    w,
                    h: row_h,
                    color: self.theme.surface_alt,
                    opacity: 1.0,
                });
            }
            self.push_op(DrawOp::StrokeRect {
                x,
                y: top,
                w,
                h: row_h,
                width: 0.4,
                color: self.theme.border,
            });
            draw_row_cells_rich(
                self,
                x,
                top,
                &col_widths,
                &wrapped,
                alignments,
                self.theme.ink_primary,
                lh,
            );
            self.y = top + row_h;
        }
        self.y += PARAGRAPH_GAP_PT;
    }

    fn render_image(
        &mut self,
        path: &str,
        caption: Option<&str>,
        max_w_opt: Option<f32>,
        max_h_opt: Option<f32>,
    ) {
        let img_bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                self.warnings
                    .push(format!("image `{path}` skipped (read failed: {e})"));
                return;
            }
        };
        let ext = StdPath::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let data = Arc::new(img_bytes).into();
        let loaded = match ext.as_str() {
            "png" => Image::from_png(data, true),
            "jpg" | "jpeg" => Image::from_jpeg(data, true),
            "gif" => Image::from_gif(data, true),
            "webp" => Image::from_webp(data, true),
            other => Err(format!("unsupported image extension `{other}`")),
        };
        let image = match loaded {
            Ok(img) => img,
            Err(e) => {
                self.warnings
                    .push(format!("image `{path}` skipped ({e})"));
                return;
            }
        };
        let (px_w, px_h) = image.size();
        if px_w == 0 || px_h == 0 {
            return;
        }
        let max_w = max_w_opt
            .unwrap_or_else(|| self.content_w())
            .clamp(36.0, self.content_w());
        let max_h = max_h_opt
            .unwrap_or_else(|| (self.bottom_y() - self.top_y()) * 0.65)
            .clamp(36.0, (self.bottom_y() - self.top_y()).max(72.0));
        let scale = (max_w / px_w as f32).min(max_h / px_h as f32).min(1.0);
        let draw_w = (px_w as f32 * scale).max(12.0);
        let draw_h = (px_h as f32 * scale).max(12.0);
        let cap_h = match caption.filter(|c| !c.trim().is_empty()) {
            Some(_) => 14.0,
            None => 0.0,
        };
        self.ensure_space(draw_h + cap_h + PARAGRAPH_GAP_PT);
        let x = self.content_x() + (self.content_w() - draw_w) * 0.5;
        let top = self.y;
        self.push_op(DrawOp::RasterImage {
            x,
            y: top,
            w: draw_w,
            h: draw_h,
            image,
        });
        self.y = top + draw_h + 4.0;
        if let Some(cap) = caption.filter(|c| !c.trim().is_empty()) {
            self.push_op(DrawOp::Text {
                x: self.content_x(),
                baseline_y: self.y + FONT_SIZE_FOOTER * 0.85,
                role: FontRole::Italic,
                size_pt: FONT_SIZE_FOOTER,
                color: self.theme.ink_muted,
                opacity: 1.0,
                text: cap.to_string(),
            });
            self.y += cap_h;
        }
        self.y += PARAGRAPH_GAP_PT;
    }

    fn render_divider(&mut self) {
        self.ensure_space(14.0);
        self.y += 4.0;
        let x = self.content_x();
        self.push_op(DrawOp::StrokeLine {
            x1: x,
            y1: self.y,
            x2: x + self.content_w(),
            y2: self.y,
            width: 0.6,
            color: self.theme.border,
        });
        self.y += 10.0;
    }

    fn apply_running_chrome(&mut self, spec: &PdfCreateSpec) {
        let total = self.pages.len();
        let header = spec
            .header_text
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let custom_footer = spec
            .footer_text
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let watermark = spec
            .watermark
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        for (idx, page) in self.pages.iter_mut().enumerate() {
            let skip_chrome = idx == 0 && spec.cover_page;
            if let Some(wm) = watermark {
                page.ops.push(DrawOp::RotatedText {
                    cx: self.page_w * 0.5,
                    cy: self.page_h * 0.5,
                    angle_deg: -35.0,
                    role: FontRole::Bold,
                    size_pt: 54.0,
                    color: self.theme.accent,
                    opacity: 0.11,
                    text: wm.to_string(),
                });
            }
            if skip_chrome {
                continue;
            }
            if let Some(hdr) = header
                && idx > 0
            {
                let hy = self.margins.top - 6.0;
                page.ops.push(DrawOp::Text {
                    x: self.margins.left,
                    baseline_y: hy,
                    role: FontRole::Regular,
                    size_pt: FONT_SIZE_FOOTER,
                    color: self.theme.ink_muted,
                    opacity: 1.0,
                    text: hdr.to_string(),
                });
                page.ops.push(DrawOp::StrokeLine {
                    x1: self.margins.left,
                    y1: hy + 4.0,
                    x2: self.page_w - self.margins.right,
                    y2: hy + 4.0,
                    width: 0.4,
                    color: self.theme.border,
                });
            }
            if spec.page_numbers || custom_footer.is_some() {
                let fy = self.page_h - self.margins.bottom + 12.0;
                page.ops.push(DrawOp::StrokeLine {
                    x1: self.margins.left,
                    y1: fy - 11.0,
                    x2: self.page_w - self.margins.right,
                    y2: fy - 11.0,
                    width: 0.4,
                    color: self.theme.border,
                });
                let page_str = (idx + 1).to_string();
                let total_str = total.to_string();
                if let Some(ft) = custom_footer {
                    let rendered = ft
                        .replace("{{page}}", &page_str)
                        .replace("{{total}}", &total_str);
                    let contains_page = ft.contains("{{page}}");
                    page.ops.push(DrawOp::Text {
                        x: self.margins.left,
                        baseline_y: fy,
                        role: FontRole::Regular,
                        size_pt: FONT_SIZE_FOOTER,
                        color: self.theme.ink_muted,
                        opacity: 1.0,
                        text: rendered,
                    });
                    if spec.page_numbers && !contains_page {
                        let label = format!("Page {page_str} / {total_str}");
                        let lw = self
                            .fonts
                            .face(FontRole::Regular)
                            .measure_width_pt(FONT_SIZE_FOOTER, &label);
                        page.ops.push(DrawOp::Text {
                            x: self.page_w - self.margins.right - lw,
                            baseline_y: fy,
                            role: FontRole::Regular,
                            size_pt: FONT_SIZE_FOOTER,
                            color: self.theme.ink_muted,
                            opacity: 1.0,
                            text: label,
                        });
                    }
                } else {
                    let label = format!("Page {page_str} / {total_str}");
                    let lw = self
                        .fonts
                        .face(FontRole::Regular)
                        .measure_width_pt(FONT_SIZE_FOOTER, &label);
                    page.ops.push(DrawOp::Text {
                        x: self.page_w - self.margins.right - lw,
                        baseline_y: fy,
                        role: FontRole::Regular,
                        size_pt: FONT_SIZE_FOOTER,
                        color: self.theme.ink_muted,
                        opacity: 1.0,
                        text: label,
                    });
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_row_cells_rich(
    engine: &mut LayoutEngine<'_>,
    start_x: f32,
    top_y: f32,
    col_widths: &[f32],
    wrapped: &[Vec<WrappedRichLine>],
    alignments: &[CellAlign],
    color: Rgb8,
    lh: f32,
) {
    let mut cx = start_x;
    for (col_idx, col_w) in col_widths.iter().enumerate() {
        let align = alignments.get(col_idx).copied().unwrap_or(CellAlign::Left);
        if let Some(cell_lines) = wrapped.get(col_idx) {
            let mut cy = top_y + TABLE_CELL_PAD_Y;
            for line in cell_lines {
                let inner_w = (*col_w - TABLE_CELL_PAD_X * 2.0).max(8.0);
                let tx = match align {
                    CellAlign::Left => cx + TABLE_CELL_PAD_X,
                    CellAlign::Center => {
                        cx + TABLE_CELL_PAD_X + ((inner_w - line.width_pt).max(0.0) * 0.5)
                    }
                    CellAlign::Right => {
                        cx + TABLE_CELL_PAD_X + (inner_w - line.width_pt).max(0.0)
                    }
                };
                engine.draw_rich_line(tx, cy, FONT_SIZE_TABLE, color, line);
                cy += lh;
            }
        }
        cx += *col_w;
    }
}

fn compute_proportional_col_widths(
    fonts: &FontBundle,
    headers: &[String],
    rows: &[Vec<String>],
    col_count: usize,
    total_w: f32,
) -> Vec<f32> {
    let mut weights = vec![42.0_f32; col_count];
    for (c, h) in headers.iter().enumerate().take(col_count) {
        let plain = crate::ir::strip_inline_md(h);
        let w = fonts
            .face(FontRole::Bold)
            .measure_width_pt(FONT_SIZE_TABLE, &plain)
            + TABLE_CELL_PAD_X * 2.0;
        weights[c] = weights[c].max(w.min(total_w * 0.45));
    }
    for row in rows.iter().take(40) {
        for (c, cell) in row.iter().enumerate().take(col_count) {
            let plain = crate::ir::strip_inline_md(cell);
            let w = fonts
                .face(FontRole::Regular)
                .measure_width_pt(FONT_SIZE_TABLE, &plain)
                + TABLE_CELL_PAD_X * 2.0;
            weights[c] = weights[c].max(w.min(total_w * 0.48));
        }
    }
    let sum: f32 = weights.iter().sum::<f32>().max(1.0);
    weights.into_iter().map(|wt| (wt / sum) * total_w).collect()
}

fn wrap_table_row_rich(
    fonts: &FontBundle,
    base_style: &InlineStyle,
    cells: &[String],
    col_widths: &[f32],
) -> Vec<Vec<WrappedRichLine>> {
    col_widths
        .iter()
        .enumerate()
        .map(|(idx, &col_w)| {
            let text = cells.get(idx).map_or("", String::as_str);
            let inner_w = (col_w - TABLE_CELL_PAD_X * 2.0).max(18.0);
            let spans = parse_inline_spans(text, base_style.clone());
            wrap_inline_spans(fonts, FONT_SIZE_TABLE, &spans, inner_w)
        })
        .collect()
}

fn row_height_pt_rich(wrapped: &[Vec<WrappedRichLine>], lh: f32) -> f32 {
    let max_lines = wrapped.iter().map(Vec::len).max().unwrap_or(1).max(1);
    TABLE_CELL_PAD_Y * 2.0 + (max_lines as f32) * lh
}

fn fit_single_line(
    font: &crate::fonts::LoadedFont,
    size_pt: f32,
    text: &str,
    max_w: f32,
) -> String {
    if font.measure_width_pt(size_pt, text) <= max_w {
        return text.to_string();
    }
    let mut out = String::new();
    for ch in text.chars() {
        let probe = format!("{out}{ch}…");
        if font.measure_width_pt(size_pt, &probe) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

/// Builds a hierarchical PDF Outline tree (H1 -> nested H2 -> nested H3/H4) from recorded headings.
fn build_pdf_outline(headings: &[HeadingAnchor], page_count: usize) -> Option<Outline> {
    if headings.is_empty() || page_count == 0 {
        return None;
    }
    let mut stack: Vec<(u8, OutlineNode)> = Vec::new();
    let mut roots: Vec<OutlineNode> = Vec::new();

    for h in headings {
        let clamped_page = h.page_idx.min(page_count - 1);
        let dest = XyzDestination::new(clamped_page, Point::from_xy(0.0, h.y_pt.max(0.0)));
        let node = OutlineNode::new(h.title.clone(), dest).with_open(h.level <= 2);

        while let Some((top_lvl, _)) = stack.last() {
            if *top_lvl >= h.level {
                if let Some((_, finished)) = stack.pop() {
                    if let Some((_, parent)) = stack.last_mut() {
                        parent.push_child(finished);
                    } else {
                        roots.push(finished);
                    }
                }
            } else {
                break;
            }
        }
        stack.push((h.level, node));
    }

    while let Some((_, finished)) = stack.pop() {
        if let Some((_, parent)) = stack.last_mut() {
            parent.push_child(finished);
        } else {
            roots.push(finished);
        }
    }

    let mut outline = Outline::new();
    for root in roots {
        outline.push_child(root);
    }
    Some(outline)
}

fn apply_spec_variables(spec: &PdfCreateSpec) -> std::borrow::Cow<'_, PdfCreateSpec> {
    let Some(vars) = spec.variables.as_ref() else {
        return std::borrow::Cow::Borrowed(spec);
    };
    let mut s = spec.clone();
    let apply = |opt: &mut Option<String>| {
        if let Some(val) = opt.as_deref() {
            *opt = Some(crate::template::render_template(val, vars).rendered);
        }
    };
    apply(&mut s.title);
    apply(&mut s.subtitle);
    apply(&mut s.author);
    apply(&mut s.subject);
    apply(&mut s.header_text);
    apply(&mut s.footer_text);
    apply(&mut s.watermark);
    apply(&mut s.markdown);
    std::borrow::Cow::Owned(s)
}

/// Compiles `PdfCreateSpec` (structured blocks and/or Markdown) into pure-Rust PDF bytes via `krilla`.
pub fn build_pdf_bytes(spec: &PdfCreateSpec) -> ZCraftResult<(Vec<u8>, PdfBuildReceipt)> {
    let resolved = apply_spec_variables(spec);
    let spec = resolved.as_ref();

    let fonts = FontBundle::load_system()?;
    let theme = resolve_theme(spec.theme.as_deref());
    let page_preset = resolve_page_size(spec.page_size.as_deref().unwrap_or("letter")).ok_or_else(
        || {
            ZCraftError::invalid_arg(
                format!(
                    "unknown page_size `{}`",
                    spec.page_size.as_deref().unwrap_or("")
                ),
                "Supported presets: `letter`, `a4`, `a3`, `legal`, `a5`, `letter_landscape`, `a4_landscape`, `a3_landscape`, `slide_16_9`, `slide_4_3`.",
            )
        },
    )?;

    let (mut page_w, mut page_h) = (page_preset.width_pt, page_preset.height_pt);
    match spec
        .orientation
        .as_deref()
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("landscape") if page_w < page_h => std::mem::swap(&mut page_w, &mut page_h),
        Some("portrait") if page_w > page_h => std::mem::swap(&mut page_w, &mut page_h),
        _ => {}
    }

    let margins = spec
        .margins
        .unwrap_or_else(|| PdfMargins::uniform(spec.margin_pt.unwrap_or(DEFAULT_MARGIN_PT)))
        .clamped();

    let mut blocks = spec.blocks.clone();
    let mut footnotes: Vec<(String, String)> = Vec::new();
    if let Some(md) = spec.markdown.as_deref().filter(|s| !s.trim().is_empty()) {
        let (parsed_blocks, parsed_fn) = parse_markdown_to_blocks_rich(md);
        blocks.extend(parsed_blocks);
        footnotes = parsed_fn;
    }

    let has_header = spec
        .header_text
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let has_footer = spec.page_numbers
        || spec
            .footer_text
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty());

    // Pass 1 (only when `toc: true`): lay out body cleanly to discover exact heading pages & Y coords
    let toc_headings: Vec<HeadingAnchor> = if spec.toc {
        let mut probe = LayoutEngine::new(
            &fonts, theme, page_w, page_h, margins, has_header, has_footer,
        );
        if !spec.cover_page {
            probe.render_cover_banner(spec);
        }
        for block in &blocks {
            probe.render_block(block);
        }
        probe.headings
    } else {
        Vec::new()
    };

    // Pass 2: final layout with optional Cover Page + exact 2-pass TOC + body + footnotes
    let mut engine = LayoutEngine::new(
        &fonts, theme, page_w, page_h, margins, has_header, has_footer,
    );

    if spec.cover_page {
        engine.render_full_cover_page(spec);
    }

    let toc_entries_count = if spec.toc && !toc_headings.is_empty() {
        let cover_pages = engine.pages.len() - 1;
        // Measure exact page count of TOC block cleanly on a lightweight scratch engine
        let mut toc_probe = LayoutEngine::new(
            &fonts, theme, page_w, page_h, margins, has_header, has_footer,
        );
        toc_probe.render_toc_section(&toc_headings, 0);
        let toc_pages = toc_probe.pages.len();
        let body_start_page = cover_pages + toc_pages;

        engine.render_toc_section(&toc_headings, body_start_page);
        engine.start_new_page();
        toc_headings.len()
    } else {
        0
    };

    if !spec.cover_page {
        engine.render_cover_banner(spec);
    }
    for block in &blocks {
        engine.render_block(block);
    }
    engine.render_footnotes(&footnotes);
    engine.apply_running_chrome(spec);

    // Emit all retained pages + clickable annotations + native PDF Outline into krilla Document
    let mut doc = Document::new();
    let mut meta = Metadata::new()
        .creator("Zenko ZCraft".to_string())
        .language("en".to_string());
    if let Some(t) = spec.title.as_deref().filter(|s| !s.trim().is_empty()) {
        meta = meta.title(t.to_string());
    }
    if let Some(s) = spec.subject.as_deref().filter(|s| !s.trim().is_empty()) {
        meta = meta.description(s.to_string());
    }
    if let Some(a) = spec.author.as_deref().filter(|s| !s.trim().is_empty()) {
        meta = meta.authors(vec![a.to_string()]);
    }
    doc.set_metadata(meta);

    let settings = PageSettings::from_wh(page_w, page_h).ok_or_else(|| {
        ZCraftError::layout(
            "invalid PDF page dimensions",
            "Use a standard page size preset.",
        )
    })?;

    let page_count = engine.pages.len();
    let mut links_count = 0usize;
    for plan in &engine.pages {
        let mut page = doc.start_page_with(settings.clone());
        {
            let mut surface = page.surface();
            for op in &plan.ops {
                execute_draw_op(&mut surface, &fonts, op);
            }
            surface.finish();
        }
        for ann in &plan.annotations {
            match ann {
                PageAnnotation::Uri {
                    rect: (x, y, w, h),
                    url,
                    alt,
                } => {
                    if let Some(r) = Rect::from_ltrb(*x, *y, *x + *w, *y + *h) {
                        let link = LinkAnnotation::new(
                            r,
                            Target::Action(Action::Link(LinkAction::new(url.clone()))),
                        );
                        page.add_annotation(Annotation::new_link(link, Some(alt.clone())));
                        links_count += 1;
                    }
                }
                PageAnnotation::InternalJump {
                    rect: (x, y, w, h),
                    target_page_idx,
                    target_y,
                    alt,
                } => {
                    if *target_page_idx < page_count
                        && let Some(r) = Rect::from_ltrb(*x, *y, *x + *w, *y + *h)
                    {
                        let dest = XyzDestination::new(
                            *target_page_idx,
                            Point::from_xy(0.0, target_y.max(0.0)),
                        );
                        let link = LinkAnnotation::new(
                            r,
                            Target::Destination(Destination::Xyz(dest)),
                        );
                        page.add_annotation(Annotation::new_link(link, Some(alt.clone())));
                        links_count += 1;
                    }
                }
            }
        }
        page.finish();
    }

    let bookmarks_count = engine.headings.len();
    if let Some(outline) = build_pdf_outline(&engine.headings, page_count) {
        doc.set_outline(outline);
    }

    let bytes = doc.finish().map_err(|e| {
        ZCraftError::layout(
            format!("krilla PDF serialization failed: {e:?}"),
            "Check font integrity and image formats, then retry.",
        )
    })?;

    let receipt = PdfBuildReceipt {
        pages: page_count,
        bytes: bytes.len(),
        blocks_rendered: blocks.len(),
        theme: theme.id.to_string(),
        page_size: page_preset.id.to_string(),
        fonts_embedded: fonts.loaded_paths(),
        bookmarks_count,
        links_count,
        toc_entries: toc_entries_count,
        layout_warnings: engine.warnings,
    };
    Ok((bytes, receipt))
}

fn execute_draw_op(surface: &mut Surface<'_>, fonts: &FontBundle, op: &DrawOp) {
    match op {
        DrawOp::FillRect {
            x,
            y,
            w,
            h,
            color,
            opacity,
        } => {
            if let Some(path) = rect_path(*x, *y, *w, *h) {
                surface.set_stroke(None);
                surface.set_fill(Some(make_fill(*color, *opacity)));
                surface.draw_path(&path);
            }
        }
        DrawOp::StrokeLine {
            x1,
            y1,
            x2,
            y2,
            width,
            color,
        } => {
            let mut pb = PathBuilder::new();
            pb.move_to(*x1, *y1);
            pb.line_to(*x2, *y2);
            if let Some(path) = pb.finish() {
                surface.set_fill(None);
                surface.set_stroke(Some(make_stroke(*color, *width)));
                surface.draw_path(&path);
            }
        }
        DrawOp::StrokePolyline {
            points,
            width,
            color,
        } => {
            if points.len() < 2 {
                return;
            }
            let mut pb = PathBuilder::new();
            pb.move_to(points[0].0, points[0].1);
            for &(px, py) in &points[1..] {
                pb.line_to(px, py);
            }
            if let Some(path) = pb.finish() {
                surface.set_fill(None);
                let mut stroke = make_stroke(*color, *width);
                stroke.line_cap = LineCap::Round;
                stroke.line_join = LineJoin::Round;
                surface.set_stroke(Some(stroke));
                surface.draw_path(&path);
            }
        }
        DrawOp::StrokeRect {
            x,
            y,
            w,
            h,
            width,
            color,
        } => {
            if let Some(path) = rect_path(*x, *y, *w, *h) {
                surface.set_fill(None);
                surface.set_stroke(Some(make_stroke(*color, *width)));
                surface.draw_path(&path);
            }
        }
        DrawOp::Text {
            x,
            baseline_y,
            role,
            size_pt,
            color,
            opacity,
            text,
        } => {
            if text.is_empty() {
                return;
            }
            surface.set_stroke(None);
            surface.set_fill(Some(make_fill(*color, *opacity)));
            surface.draw_text(
                Point::from_xy(*x, *baseline_y),
                fonts.face(*role).krilla.clone(),
                *size_pt,
                text,
                false,
                TextDirection::Auto,
            );
        }
        DrawOp::RotatedText {
            cx,
            cy,
            angle_deg,
            role,
            size_pt,
            color,
            opacity,
            text,
        } => {
            if text.is_empty() {
                return;
            }
            let tw = fonts.face(*role).measure_width_pt(*size_pt, text);
            surface.push_transform(&Transform::from_rotate_at(*angle_deg, *cx, *cy));
            surface.set_stroke(None);
            surface.set_fill(Some(make_fill(*color, *opacity)));
            surface.draw_text(
                Point::from_xy(*cx - tw * 0.5, *cy + *size_pt * 0.32),
                fonts.face(*role).krilla.clone(),
                *size_pt,
                text,
                false,
                TextDirection::Auto,
            );
            surface.pop();
        }
        DrawOp::RasterImage { x, y, w, h, image } => {
            if let Some(size) = Size::from_wh(*w, *h) {
                surface.push_transform(&Transform::from_translate(*x, *y));
                surface.draw_image(image.clone(), size);
                surface.pop();
            }
        }
        DrawOp::Chart {
            x,
            y,
            w,
            h,
            spec,
            theme,
        } => {
            crate::charts::draw_chart_on_surface(surface, fonts, theme, spec, *x, *y, *w, *h);
        }
    }
}

fn rect_path(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let mut pb = PathBuilder::new();
    pb.move_to(x, y);
    pb.line_to(x + w, y);
    pb.line_to(x + w, y + h);
    pb.line_to(x, y + h);
    pb.close();
    pb.finish()
}

fn make_fill(c: Rgb8, opacity: f32) -> Fill {
    Fill {
        paint: rgb::Color::new(c.r, c.g, c.b).into(),
        opacity: NormalizedF32::new(opacity.clamp(0.0, 1.0)).unwrap_or(NormalizedF32::ONE),
        rule: FillRule::NonZero,
    }
}

fn make_stroke(c: Rgb8, width: f32) -> Stroke {
    Stroke {
        paint: rgb::Color::new(c.r, c.g, c.b).into(),
        width,
        miter_limit: 4.0,
        line_cap: LineCap::Butt,
        line_join: LineJoin::Miter,
        opacity: NormalizedF32::ONE,
        dash: None,
    }
}
