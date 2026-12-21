//! High-craft pure-Rust PDF layout & pagination compiler built on `krilla 0.8`.
//!
//! Capabilities:
//! - Strict 60/30/10 document themes (`vermilion_print`, `obsidian_vermilion`, `executive_slate`, `minimal_mono`)
//! - Real TrueType/OpenType glyph width measurement & deterministic line wrapping (zero guesses)
//! - Orphan-safe headings (keep-with-next), callout cards, shaded code blocks, KPI grids, dividers
//! - Multi-page tables with proportional column sizing, cell wrapping, zebra rows, and repeating headers
//! - Embedded PNG/JPEG/GIF/WebP images scaled cleanly inside content bounds
//! - Running headers, `Page N / M` footers, and optional diagonal translucent watermarks

use crate::constants::{
    CODE_LINE_HEIGHT_RATIO, DEFAULT_MARGIN_PT, DocumentTheme, FONT_SIZE_BODY, FONT_SIZE_CODE,
    FONT_SIZE_DOC_SUBTITLE, FONT_SIZE_DOC_TITLE, FONT_SIZE_FOOTER, FONT_SIZE_H1, FONT_SIZE_H2,
    FONT_SIZE_H3, FONT_SIZE_H4, FONT_SIZE_TABLE, LINE_HEIGHT_RATIO, MAX_MARGIN_PT, MIN_MARGIN_PT,
    PARAGRAPH_GAP_PT, Rgb8, SECTION_GAP_PT, TABLE_CELL_PAD_X, TABLE_CELL_PAD_Y, resolve_page_size,
    resolve_theme,
};
use crate::error::{ZCraftError, ZCraftResult};
use crate::fonts::{FontBundle, FontRole};
use crate::ir::{CellAlign, ZCraftBlock, parse_markdown_to_blocks};
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{Path, PathBuilder, Point, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, LineCap, LineJoin, Stroke};
use krilla::surface::Surface;
use krilla::text::TextDirection;
use serde::{Deserialize, Serialize};
use std::path::Path as StdPath;
use std::sync::Arc;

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
    pub theme: Option<String>,
    #[serde(default)]
    pub page_size: Option<String>,
    #[serde(default)]
    pub margin_pt: Option<f32>,
    #[serde(default = "default_true")]
    pub page_numbers: bool,
    #[serde(default)]
    pub watermark: Option<String>,
    #[serde(default)]
    pub markdown: Option<String>,
    #[serde(default)]
    pub blocks: Vec<ZCraftBlock>,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layout_warnings: Vec<String>,
}

// ── Retained Vector Draw Command List (Enables 2-Pass Total Page Count `N / M`) ──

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

struct PagePlan {
    ops: Vec<DrawOp>,
}

struct LayoutEngine<'a> {
    fonts: &'a FontBundle,
    theme: &'static DocumentTheme,
    page_w: f32,
    page_h: f32,
    margin: f32,
    header_reserve: f32,
    footer_reserve: f32,
    pages: Vec<PagePlan>,
    y: f32,
    warnings: Vec<String>,
}

impl<'a> LayoutEngine<'a> {
    fn new(
        fonts: &'a FontBundle,
        theme: &'static DocumentTheme,
        page_w: f32,
        page_h: f32,
        margin: f32,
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
            margin,
            header_reserve,
            footer_reserve,
            pages: Vec::new(),
            y: margin + header_reserve,
            warnings: Vec::new(),
        };
        engine.start_new_page();
        engine
    }

    fn content_x(&self) -> f32 {
        self.margin
    }

    fn content_w(&self) -> f32 {
        (self.page_w - 2.0 * self.margin).max(72.0)
    }

    fn top_y(&self) -> f32 {
        self.margin + self.header_reserve
    }

    fn bottom_y(&self) -> f32 {
        (self.page_h - self.margin - self.footer_reserve).max(self.top_y() + 36.0)
    }

    fn remaining_h(&self) -> f32 {
        (self.bottom_y() - self.y).max(0.0)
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
        self.pages.push(PagePlan { ops });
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

    fn render_cover_banner(&mut self, spec: &PdfCreateSpec) {
        let Some(title) = spec.title.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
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

        if let Some(sub) = spec.subtitle.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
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
        if let Some(author) = spec.author.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            meta_parts.push(author.to_string());
        }
        if let Some(subject) = spec.subject.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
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

        let color = match level {
            1 => self.theme.ink_primary,
            2 => self.theme.ink_primary,
            _ => self.theme.ink_primary,
        };
        for line in lines {
            self.push_op(DrawOp::Text {
                x,
                baseline_y: self.y + size * 0.82,
                role: FontRole::Bold,
                size_pt: size,
                color,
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
        let role = match (bold, italic) {
            (true, _) => FontRole::Bold,
            (false, true) => FontRole::Italic,
            (false, false) => FontRole::Regular,
        };
        let color = match muted {
            true => self.theme.ink_muted,
            false => self.theme.ink_primary,
        };
        let lh = FONT_SIZE_BODY * LINE_HEIGHT_RATIO;
        let x = self.content_x();
        let lines = self
            .fonts
            .face(role)
            .wrap_text(FONT_SIZE_BODY, text, self.content_w());

        for line in lines {
            self.ensure_space(lh);
            self.push_op(DrawOp::Text {
                x,
                baseline_y: self.y + FONT_SIZE_BODY * 0.82,
                role,
                size_pt: FONT_SIZE_BODY,
                color,
                opacity: 1.0,
                text: line,
            });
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
            let lines = self
                .fonts
                .face(FontRole::Regular)
                .wrap_text(FONT_SIZE_BODY, item, text_w);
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
            for (line_idx, line) in lines.into_iter().enumerate() {
                if line_idx > 0 {
                    self.ensure_space(lh);
                }
                self.push_op(DrawOp::Text {
                    x: x + indent,
                    baseline_y: self.y + FONT_SIZE_BODY * 0.82,
                    role: FontRole::Regular,
                    size_pt: FONT_SIZE_BODY,
                    color: self.theme.ink_primary,
                    opacity: 1.0,
                    text: line,
                });
                self.y += lh;
            }
            self.y += 2.5;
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
        let body_lines = self
            .fonts
            .face(FontRole::Regular)
            .wrap_text(FONT_SIZE_BODY, text, inner_w);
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
        for line in body_lines {
            self.push_op(DrawOp::Text {
                x: x + pad_x + 2.0,
                baseline_y: cy + FONT_SIZE_BODY * 0.82,
                role: FontRole::Regular,
                size_pt: FONT_SIZE_BODY,
                color: self.theme.ink_primary,
                opacity: 1.0,
                text: line,
            });
            cy += lh;
        }
        self.y = top + box_h + PARAGRAPH_GAP_PT;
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

        let header_wrapped = wrap_table_row(self.fonts, FontRole::Bold, headers, &col_widths);
        let header_h = match headers.is_empty() {
            true => 0.0,
            false => row_height_pt(&header_wrapped, lh),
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
            draw_row_cells(
                engine,
                x,
                top,
                &col_widths,
                &header_wrapped,
                alignments,
                FontRole::Bold,
                engine.theme.ink_primary,
                lh,
            );
            engine.y = top + header_h;
        };

        // Ensure header + first row fit together on initial draw
        let first_row_h = rows.first().map_or(0.0, |r| {
            let wrapped = wrap_table_row(self.fonts, FontRole::Regular, r, &col_widths);
            row_height_pt(&wrapped, lh)
        });
        self.ensure_space(header_h + first_row_h + 4.0);
        draw_header(self);

        for (r_idx, row) in rows.iter().enumerate() {
            let wrapped = wrap_table_row(self.fonts, FontRole::Regular, row, &col_widths);
            let row_h = row_height_pt(&wrapped, lh);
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
            draw_row_cells(
                self,
                x,
                top,
                &col_widths,
                &wrapped,
                alignments,
                FontRole::Regular,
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
        let watermark = spec
            .watermark
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        for (idx, page) in self.pages.iter_mut().enumerate() {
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
            if let Some(hdr) = header
                && idx > 0
            {
                let hy = self.margin - 6.0;
                page.ops.push(DrawOp::Text {
                    x: self.margin,
                    baseline_y: hy,
                    role: FontRole::Regular,
                    size_pt: FONT_SIZE_FOOTER,
                    color: self.theme.ink_muted,
                    opacity: 1.0,
                    text: hdr.to_string(),
                });
                page.ops.push(DrawOp::StrokeLine {
                    x1: self.margin,
                    y1: hy + 4.0,
                    x2: self.page_w - self.margin,
                    y2: hy + 4.0,
                    width: 0.4,
                    color: self.theme.border,
                });
            }
            if spec.page_numbers {
                let fy = self.page_h - self.margin + 12.0;
                let label = format!("Page {} / {}", idx + 1, total);
                let lw = self
                    .fonts
                    .face(FontRole::Regular)
                    .measure_width_pt(FONT_SIZE_FOOTER, &label);
                page.ops.push(DrawOp::StrokeLine {
                    x1: self.margin,
                    y1: fy - 11.0,
                    x2: self.page_w - self.margin,
                    y2: fy - 11.0,
                    width: 0.4,
                    color: self.theme.border,
                });
                page.ops.push(DrawOp::Text {
                    x: self.page_w - self.margin - lw,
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

#[allow(clippy::too_many_arguments)]
fn draw_row_cells(
    engine: &mut LayoutEngine<'_>,
    start_x: f32,
    top_y: f32,
    col_widths: &[f32],
    wrapped: &[Vec<String>],
    alignments: &[CellAlign],
    role: FontRole,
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
                let tw = engine.fonts.face(role).measure_width_pt(FONT_SIZE_TABLE, line);
                let tx = match align {
                    CellAlign::Left => cx + TABLE_CELL_PAD_X,
                    CellAlign::Center => cx + TABLE_CELL_PAD_X + ((inner_w - tw).max(0.0) * 0.5),
                    CellAlign::Right => cx + TABLE_CELL_PAD_X + (inner_w - tw).max(0.0),
                };
                engine.push_op(DrawOp::Text {
                    x: tx,
                    baseline_y: cy + FONT_SIZE_TABLE * 0.82,
                    role,
                    size_pt: FONT_SIZE_TABLE,
                    color,
                    opacity: 1.0,
                    text: line.clone(),
                });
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
        let w = fonts
            .face(FontRole::Bold)
            .measure_width_pt(FONT_SIZE_TABLE, h)
            + TABLE_CELL_PAD_X * 2.0;
        weights[c] = weights[c].max(w.min(total_w * 0.45));
    }
    for row in rows.iter().take(40) {
        for (c, cell) in row.iter().enumerate().take(col_count) {
            let w = fonts
                .face(FontRole::Regular)
                .measure_width_pt(FONT_SIZE_TABLE, cell)
                + TABLE_CELL_PAD_X * 2.0;
            weights[c] = weights[c].max(w.min(total_w * 0.48));
        }
    }
    let sum: f32 = weights.iter().sum::<f32>().max(1.0);
    weights.into_iter().map(|wt| (wt / sum) * total_w).collect()
}

fn wrap_table_row(
    fonts: &FontBundle,
    role: FontRole,
    cells: &[String],
    col_widths: &[f32],
) -> Vec<Vec<String>> {
    col_widths
        .iter()
        .enumerate()
        .map(|(idx, &col_w)| {
            let text = cells.get(idx).map_or("", String::as_str);
            let inner_w = (col_w - TABLE_CELL_PAD_X * 2.0).max(18.0);
            fonts.face(role).wrap_text(FONT_SIZE_TABLE, text, inner_w)
        })
        .collect()
}

fn row_height_pt(wrapped: &[Vec<String>], lh: f32) -> f32 {
    let max_lines = wrapped.iter().map(Vec::len).max().unwrap_or(1).max(1);
    TABLE_CELL_PAD_Y * 2.0 + (max_lines as f32) * lh
}

fn fit_single_line(font: &crate::fonts::LoadedFont, size_pt: f32, text: &str, max_w: f32) -> String {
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

/// Compiles `PdfCreateSpec` (structured blocks and/or Markdown) into pure-Rust PDF bytes via `krilla`.
pub fn build_pdf_bytes(spec: &PdfCreateSpec) -> ZCraftResult<(Vec<u8>, PdfBuildReceipt)> {
    let fonts = FontBundle::load_system()?;
    let theme = resolve_theme(spec.theme.as_deref());
    let page_preset = resolve_page_size(spec.page_size.as_deref().unwrap_or("letter")).ok_or_else(
        || {
            ZCraftError::invalid_arg(
                format!(
                    "unknown page_size `{}`",
                    spec.page_size.as_deref().unwrap_or("")
                ),
                "Supported presets: `letter`, `a4`, `legal`, `a5`, `letter_landscape`, `a4_landscape`, `slide_16_9`, `slide_4_3`.",
            )
        },
    )?;
    let margin = spec
        .margin_pt
        .unwrap_or(DEFAULT_MARGIN_PT)
        .clamp(MIN_MARGIN_PT, MAX_MARGIN_PT);

    let mut blocks = spec.blocks.clone();
    if let Some(md) = spec.markdown.as_deref().filter(|s| !s.trim().is_empty()) {
        blocks.extend(parse_markdown_to_blocks(md));
    }

    let has_header = spec
        .header_text
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());
    let mut engine = LayoutEngine::new(
        &fonts,
        theme,
        page_preset.width_pt,
        page_preset.height_pt,
        margin,
        has_header,
        spec.page_numbers,
    );

    engine.render_cover_banner(spec);
    for block in &blocks {
        engine.render_block(block);
    }
    engine.apply_running_chrome(spec);

    // Emit all retained pages into krilla Document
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

    let settings = PageSettings::from_wh(page_preset.width_pt, page_preset.height_pt).ok_or_else(
        || ZCraftError::layout("invalid PDF page dimensions", "Use a standard page size preset."),
    )?;

    let page_count = engine.pages.len();
    for plan in &engine.pages {
        let mut page = doc.start_page_with(settings.clone());
        let mut surface = page.surface();
        for op in &plan.ops {
            execute_draw_op(&mut surface, &fonts, op);
        }
        surface.finish();
        page.finish();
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
