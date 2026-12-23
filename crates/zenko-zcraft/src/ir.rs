//! Unified Addressable Document IR (`ZCraftDoc`) + zero-regex Markdown block parser
//! + deterministic node path selector parser (`p[3]`, `table[0].r[1].c[2]`, `Sheet1!A1:D10`).

use crate::constants::MAX_BLOCKS_PER_DOC;
use crate::error::{ZCraftError, ZCraftResult};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocumentFormat {
    Pdf,
    Docx,
    Xlsx,
    Pptx,
    Markdown,
    Html,
    Csv,
    Text,
}

impl DocumentFormat {
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "pdf" => Some(Self::Pdf),
            "docx" => Some(Self::Docx),
            "xlsx" | "xlsm" => Some(Self::Xlsx),
            "pptx" => Some(Self::Pptx),
            "md" | "markdown" => Some(Self::Markdown),
            "html" | "htm" => Some(Self::Html),
            "csv" => Some(Self::Csv),
            "txt" | "text" => Some(Self::Text),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Docx => "docx",
            Self::Xlsx => "xlsx",
            Self::Pptx => "pptx",
            Self::Markdown => "markdown",
            Self::Html => "html",
            Self::Csv => "csv",
            Self::Text => "text",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DetailLevel {
    MetadataOnly,
    #[default]
    Summary,
    Full,
}

impl DetailLevel {
    pub fn parse(raw: Option<&str>) -> Self {
        match raw.unwrap_or("summary").trim().to_ascii_lowercase().as_str() {
            "metadata_only" | "metadata" | "meta" => Self::MetadataOnly,
            "full" | "all" => Self::Full,
            _ => Self::Summary,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum CellAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ZCraftMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subject: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub creator: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pdf_version: Option<String>,
    pub page_count: u32,
    pub byte_size: u64,
    pub encrypted: bool,
    pub form_field_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskItem {
    pub text: String,
    #[serde(default)]
    pub checked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ZCraftBlock {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph {
        text: String,
        #[serde(default)]
        bold: bool,
        #[serde(default)]
        italic: bool,
        #[serde(default)]
        muted: bool,
    },
    BulletList {
        items: Vec<String>,
    },
    OrderedList {
        items: Vec<String>,
    },
    TaskList {
        items: Vec<TaskItem>,
    },
    Table {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        alignments: Vec<CellAlign>,
    },
    Callout {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        text: String,
    },
    CodeBlock {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        language: Option<String>,
        code: String,
    },
    KeyValue {
        pairs: Vec<(String, String)>,
    },
    Image {
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        caption: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_width_pt: Option<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_height_pt: Option<f32>,
    },
    Chart {
        chart: crate::charts::ChartSpec,
    },
    QrCode {
        data: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        size_pt: Option<f32>,
    },
    Card {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        subtitle: Option<String>,
        #[serde(default = "default_card_accent")]
        accent_bar: bool,
        #[serde(default)]
        blocks: Vec<ZCraftBlock>,
    },
    Columns {
        columns: Vec<Vec<ZCraftBlock>>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        ratios: Vec<f32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap_pt: Option<f32>,
    },
    Equation {
        latex: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
    },
    Divider,
    PageBreak,
}

fn default_card_accent() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageSummary {
    pub page: u32,
    pub width_pt: f32,
    pub height_pt: f32,
    pub char_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ZCraftDoc {
    pub format: DocumentFormat,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub metadata: ZCraftMetadata,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<PageSummary>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<ZCraftBlock>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_text: Option<String>,
}

impl ZCraftDoc {
    pub fn new(format: DocumentFormat) -> Self {
        Self {
            format,
            path: None,
            metadata: ZCraftMetadata::default(),
            pages: Vec::new(),
            blocks: Vec::new(),
            raw_text: None,
        }
    }

    pub fn outline(&self) -> Vec<String> {
        let mut items = Vec::new();
        for block in &self.blocks {
            if let ZCraftBlock::Heading { level, text } = block {
                items.push(format!("H{level}: {text}"));
            }
        }
        items
    }

    pub fn estimate_tokens(&self) -> usize {
        let mut chars = self.raw_text.as_deref().map_or(0, str::len);
        if chars == 0 {
            for block in &self.blocks {
                chars += match block {
                    ZCraftBlock::Heading { text, .. } | ZCraftBlock::Paragraph { text, .. } => {
                        text.len()
                    }
                    ZCraftBlock::BulletList { items } | ZCraftBlock::OrderedList { items } => {
                        items.iter().map(String::len).sum()
                    }
                    ZCraftBlock::TaskList { items } => items.iter().map(|i| i.text.len()).sum(),
                    ZCraftBlock::Table { headers, rows, .. } => {
                        headers.iter().map(String::len).sum::<usize>()
                            + rows
                                .iter()
                                .flat_map(|r| r.iter())
                                .map(String::len)
                                .sum::<usize>()
                    }
                    ZCraftBlock::Callout { title, text } => {
                        title.as_deref().map_or(0, str::len) + text.len()
                    }
                    ZCraftBlock::CodeBlock { code, .. } => code.len(),
                    ZCraftBlock::KeyValue { pairs } => {
                        pairs.iter().map(|(k, v)| k.len() + v.len()).sum()
                    }
                    ZCraftBlock::Image { caption, .. } => caption.as_deref().map_or(0, str::len),
                    ZCraftBlock::Chart { chart } => {
                        chart.title.as_deref().map_or(0, str::len)
                            + chart.categories.iter().map(String::len).sum::<usize>()
                            + chart.series.iter().map(|s| s.name.len() + s.values.len() * 6).sum::<usize>()
                    }
                    ZCraftBlock::QrCode { data, label, .. } => {
                        data.len() + label.as_deref().map_or(0, str::len)
                    }
                    ZCraftBlock::Card { title, subtitle, blocks, .. } => {
                        title.as_deref().map_or(0, str::len)
                            + subtitle.as_deref().map_or(0, str::len)
                            + blocks.len() * 40
                    }
                    ZCraftBlock::Columns { columns, .. } => {
                        columns.iter().map(|c| c.len() * 40).sum()
                    }
                    ZCraftBlock::Equation { latex, label } => {
                        latex.len() + label.as_deref().map_or(0, str::len)
                    }
                    ZCraftBlock::Divider | ZCraftBlock::PageBreak => 0,
                };
            }
        }
        chars.div_ceil(4)
    }

    pub fn plain_text(&self) -> String {
        if let Some(raw) = &self.raw_text {
            return raw.clone();
        }
        let mut out = String::new();
        for block in &self.blocks {
            match block {
                ZCraftBlock::Heading { text, .. } | ZCraftBlock::Paragraph { text, .. } => {
                    out.push_str(text);
                    out.push('\n');
                }
                ZCraftBlock::BulletList { items } | ZCraftBlock::OrderedList { items } => {
                    for item in items {
                        out.push_str(item);
                        out.push('\n');
                    }
                }
                ZCraftBlock::TaskList { items } => {
                    for item in items {
                        out.push_str(if item.checked { "[x] " } else { "[ ] " });
                        out.push_str(&item.text);
                        out.push('\n');
                    }
                }
                ZCraftBlock::Table { headers, rows, .. } => {
                    if !headers.is_empty() {
                        out.push_str(&headers.join(" | "));
                        out.push('\n');
                    }
                    for row in rows {
                        out.push_str(&row.join(" | "));
                        out.push('\n');
                    }
                }
                ZCraftBlock::Callout { title, text } => {
                    if let Some(t) = title {
                        out.push_str(t);
                        out.push_str(": ");
                    }
                    out.push_str(text);
                    out.push('\n');
                }
                ZCraftBlock::CodeBlock { code, .. } => {
                    out.push_str(code);
                    out.push('\n');
                }
                ZCraftBlock::KeyValue { pairs } => {
                    for (k, v) in pairs {
                        out.push_str(k);
                        out.push_str(": ");
                        out.push_str(v);
                        out.push('\n');
                    }
                }
                ZCraftBlock::Image { caption, path, .. } => {
                    out.push_str(caption.as_deref().unwrap_or(path));
                    out.push('\n');
                }
                ZCraftBlock::Chart { chart } => {
                    if let Some(ref t) = chart.title {
                        out.push_str(t);
                        out.push('\n');
                    }
                    for ser in &chart.series {
                        out.push_str(&ser.name);
                        out.push_str(": ");
                        let vals: Vec<String> = ser.values.iter().map(|v| format!("{v}")).collect();
                        out.push_str(&vals.join(", "));
                        out.push('\n');
                    }
                }
                ZCraftBlock::QrCode { data, label, .. } => {
                    if let Some(lbl) = label {
                        out.push_str(lbl);
                        out.push_str(": ");
                    }
                    out.push_str(data);
                    out.push('\n');
                }
                ZCraftBlock::Card { title, subtitle, blocks, .. } => {
                    if let Some(t) = title {
                        out.push_str(t);
                        out.push('\n');
                    }
                    if let Some(s) = subtitle {
                        out.push_str(s);
                        out.push('\n');
                    }
                    for child in blocks {
                        if let ZCraftBlock::Paragraph { text, .. } | ZCraftBlock::Heading { text, .. } = child {
                            out.push_str(text);
                            out.push('\n');
                        }
                    }
                }
                ZCraftBlock::Columns { columns, .. } => {
                    for col in columns {
                        for child in col {
                            if let ZCraftBlock::Paragraph { text, .. } | ZCraftBlock::Heading { text, .. } = child {
                                out.push_str(text);
                                out.push('\n');
                            }
                        }
                    }
                }
                ZCraftBlock::Equation { latex, .. } => {
                    out.push_str(latex);
                    out.push('\n');
                }
                ZCraftBlock::Divider | ZCraftBlock::PageBreak => {}
            }
        }
        out
    }

    pub fn to_view_json(&self, detail: DetailLevel) -> serde_json::Value {
        match detail {
            DetailLevel::MetadataOnly => serde_json::json!({
                "format": self.format,
                "path": self.path,
                "metadata": self.metadata,
            }),
            DetailLevel::Summary => serde_json::json!({
                "format": self.format,
                "path": self.path,
                "metadata": self.metadata,
                "estimated_tokens": self.estimate_tokens(),
                "outline": self.outline(),
                "block_count": self.blocks.len(),
                "pages": self.pages,
            }),
            DetailLevel::Full => serde_json::json!({
                "format": self.format,
                "path": self.path,
                "metadata": self.metadata,
                "estimated_tokens": self.estimate_tokens(),
                "outline": self.outline(),
                "pages": self.pages,
                "blocks": self.blocks,
                "text": self.raw_text,
            }),
        }
    }
}

// ── Deterministic Path Selector Parser (Zero Regex) ──────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NodeSelector {
    Paragraph(usize),
    Heading(usize),
    TableCell { table: usize, row: usize, col: usize },
    Page(u32),
    Slide { slide: usize, child: Option<String> },
    SheetRange { sheet: String, range: String },
}

pub fn parse_node_selector(input: &str) -> ZCraftResult<NodeSelector> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "empty node selector",
            "Use selectors like `p[0]`, `h[1]`, `table[0].r[1].c[2]`, `page[1]`, `slide[2]`, or `Sheet1!A1:D10`.",
        ));
    }
    if let Some((sheet, range)) = trimmed.split_once('!') {
        let s = sheet.trim().trim_matches('\'');
        let r = range.trim();
        if !s.is_empty() && !r.is_empty() {
            return Ok(NodeSelector::SheetRange {
                sheet: s.to_string(),
                range: r.to_string(),
            });
        }
    }
    if let Some(idx) = parse_indexed_prefix(trimmed, "p") {
        return Ok(NodeSelector::Paragraph(idx));
    }
    if let Some(idx) = parse_indexed_prefix(trimmed, "h") {
        return Ok(NodeSelector::Heading(idx));
    }
    if let Some(idx) = parse_indexed_prefix(trimmed, "page") {
        let page = u32::try_from(idx).map_err(|_| {
            ZCraftError::invalid_arg("page index out of u32 range", "Specify a 1-based page number.")
        })?;
        return Ok(NodeSelector::Page(page));
    }
    if let Some(rest) = trimmed.strip_prefix("table[")
        && let Some((t_str, tail)) = rest.split_once("].")
        && let Ok(table) = t_str.parse::<usize>()
    {
        let mut parts = tail.split('.');
        let r_part = parts.next().unwrap_or("");
        let c_part = parts.next().unwrap_or("");
        if let (Some(row), Some(col)) = (
            parse_indexed_prefix(r_part, "r").or_else(|| parse_indexed_prefix(r_part, "row")),
            parse_indexed_prefix(c_part, "c").or_else(|| parse_indexed_prefix(c_part, "cell")),
        ) {
            return Ok(NodeSelector::TableCell { table, row, col });
        }
    }
    if let Some(rest) = trimmed.strip_prefix("slide[")
        && let Some((s_str, tail)) = rest.split_once(']')
        && let Ok(slide) = s_str.parse::<usize>()
    {
        let child = tail
            .strip_prefix('.')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned);
        return Ok(NodeSelector::Slide { slide, child });
    }
    Err(ZCraftError::invalid_arg(
        format!("invalid node selector `{trimmed}`"),
        "Use `p[N]`, `h[N]`, `table[T].r[R].c[C]`, `page[N]`, `slide[N]` or `Sheet1!A1:D10`.",
    ))
}

fn parse_indexed_prefix(raw: &str, prefix: &str) -> Option<usize> {
    let rest = raw.strip_prefix(prefix)?.strip_prefix('[')?.strip_suffix(']')?;
    rest.parse::<usize>().ok()
}

// ── Deterministic Zero-Regex Page Range Parser ("1-3,5,8-10") ────────────────

pub fn parse_page_ranges(spec: &str, max_page: u32) -> ZCraftResult<Vec<u32>> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "empty page range",
            "Specify 1-based page ranges like `1`, `1-3`, or `1-3,5,8`.",
        ));
    }
    let mut pages = Vec::new();
    for token in trimmed.split(',') {
        let part = token.trim();
        if part.is_empty() {
            continue;
        }
        if let Some((start_s, end_s)) = part.split_once('-') {
            let start = start_s.trim().parse::<u32>().map_err(|_| {
                ZCraftError::invalid_arg(
                    format!("invalid range start `{start_s}` in `{part}`"),
                    "Use positive integers like `1-4`.",
                )
            })?;
            let end = end_s.trim().parse::<u32>().map_err(|_| {
                ZCraftError::invalid_arg(
                    format!("invalid range end `{end_s}` in `{part}`"),
                    "Use positive integers like `1-4`.",
                )
            })?;
            if start == 0 || end == 0 || start > end || end > max_page {
                return Err(ZCraftError::invalid_arg(
                    format!("page range `{part}` out of bounds (document has {max_page} page(s))"),
                    format!("Specify 1-based pages within 1..={max_page}."),
                ));
            }
            for p in start..=end {
                if !pages.contains(&p) {
                    pages.push(p);
                }
            }
        } else {
            let p = part.parse::<u32>().map_err(|_| {
                ZCraftError::invalid_arg(
                    format!("invalid page number `{part}`"),
                    "Use positive 1-based page numbers like `1,3,5`.",
                )
            })?;
            if p == 0 || p > max_page {
                return Err(ZCraftError::invalid_arg(
                    format!("page {p} out of bounds (document has {max_page} page(s))"),
                    format!("Specify 1-based pages within 1..={max_page}."),
                ));
            }
            if !pages.contains(&p) {
                pages.push(p);
            }
        }
    }
    if pages.is_empty() {
        return Err(ZCraftError::invalid_arg(
            "no pages selected",
            format!("Specify at least one page within 1..={max_page}."),
        ));
    }
    Ok(pages)
}

// ── Deterministic Zero-Regex Markdown -> Vec<ZCraftBlock> Parser ─────────────

pub fn parse_markdown_to_blocks(markdown: &str) -> Vec<ZCraftBlock> {
    parse_markdown_internal(markdown, false).0
}

/// Parses Markdown while preserving inline formatting markers (`**bold**`, `*italic*`, `` `code` ``,
/// `~~strike~~`, `[label](url)`, `[^fn]`) and collecting GFM footnote definitions (`[^id]: body`).
pub fn parse_markdown_to_blocks_rich(markdown: &str) -> (Vec<ZCraftBlock>, Vec<(String, String)>) {
    parse_markdown_internal(markdown, true)
}

fn format_inline(raw: &str, preserve_inline: bool) -> String {
    if preserve_inline {
        raw.to_string()
    } else {
        strip_inline_md(raw)
    }
}

fn parse_markdown_internal(
    markdown: &str,
    preserve_inline: bool,
) -> (Vec<ZCraftBlock>, Vec<(String, String)>) {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut blocks = Vec::new();
    let mut footnotes: Vec<(String, String)> = Vec::new();
    let mut i = 0usize;

    while i < lines.len() && blocks.len() < MAX_BLOCKS_PER_DOC {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }
        // GFM Footnote definition: `[^id]: Footnote body`
        if let Some((fn_id, fn_body)) = parse_footnote_def(trimmed) {
            footnotes.push((fn_id.to_string(), format_inline(fn_body, preserve_inline)));
            i += 1;
            continue;
        }
        if trimmed == "\x0c"
            || trimmed.eq_ignore_ascii_case("<!-- pagebreak -->")
            || trimmed.eq_ignore_ascii_case("\\pagebreak")
        {
            blocks.push(ZCraftBlock::PageBreak);
            i += 1;
            continue;
        }
        if is_horizontal_rule(trimmed) {
            blocks.push(ZCraftBlock::Divider);
            i += 1;
            continue;
        }
        // Display LaTeX math block: `$$...$$` (single-line or multi-line)
        if let Some(after_open) = trimmed.strip_prefix("$$") {
            let rest = after_open.trim();
            if let Some(inner) = rest.strip_suffix("$$")
                && !inner.trim().is_empty()
            {
                blocks.push(ZCraftBlock::Equation {
                    latex: inner.trim().to_string(),
                    label: None,
                });
                i += 1;
                continue;
            }
            i += 1;
            let mut math_lines = Vec::new();
            if !rest.is_empty() {
                math_lines.push(rest);
            }
            while i < lines.len() {
                let lt = lines[i].trim();
                if let Some(before_close) = lt.strip_suffix("$$") {
                    if !before_close.trim().is_empty() {
                        math_lines.push(before_close.trim());
                    }
                    i += 1;
                    break;
                }
                math_lines.push(lt);
                i += 1;
            }
            let joined = math_lines.join(" ").trim().to_string();
            if !joined.is_empty() {
                blocks.push(ZCraftBlock::Equation {
                    latex: joined,
                    label: None,
                });
            }
            continue;
        }
        // Fenced code block
        if let Some(fence) = trimmed.strip_prefix("```") {
            let language = {
                let l = fence.trim();
                (!l.is_empty()).then(|| l.to_string())
            };
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() {
                if lines[i].trim().starts_with("```") {
                    i += 1;
                    break;
                }
                code_lines.push(lines[i]);
                i += 1;
            }
            blocks.push(ZCraftBlock::CodeBlock {
                language,
                code: code_lines.join("\n"),
            });
            continue;
        }
        // Standalone Markdown image: `![Caption / Alt](path/to/image.png)`
        if let Some((caption, path)) = parse_standalone_image(trimmed) {
            blocks.push(ZCraftBlock::Image {
                path,
                caption,
                max_width_pt: None,
                max_height_pt: None,
            });
            i += 1;
            continue;
        }
        // ATX Heading (# .. ######)
        if let Some((level, text)) = parse_atx_heading(trimmed) {
            blocks.push(ZCraftBlock::Heading {
                level,
                text: strip_inline_md(text),
            });
            i += 1;
            continue;
        }
        // GFM Table (header + separator row)
        if trimmed.contains('|')
            && i + 1 < lines.len()
            && let Some(alignments) = parse_table_separator(lines[i + 1].trim())
        {
            let headers = split_table_row_mode(trimmed, preserve_inline);
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() {
                let row_trim = lines[i].trim();
                if row_trim.is_empty() || !row_trim.contains('|') {
                    break;
                }
                rows.push(split_table_row_mode(row_trim, preserve_inline));
                i += 1;
            }
            blocks.push(ZCraftBlock::Table {
                caption: None,
                headers,
                rows,
                alignments,
            });
            continue;
        }
        // Blockquote / Callout
        if trimmed.starts_with('>') {
            let mut quote_lines = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim();
                if let Some(rest) = t.strip_prefix('>') {
                    quote_lines.push(rest.trim());
                    i += 1;
                } else {
                    break;
                }
            }
            let (title, body) = split_callout_title(&quote_lines);
            blocks.push(ZCraftBlock::Callout {
                title,
                text: format_inline(&body, preserve_inline),
            });
            continue;
        }
        // GFM Task list (`- [x] Done` / `- [ ] Todo`)
        if parse_task_item(trimmed).is_some() {
            let mut items = Vec::new();
            while i < lines.len() {
                if let Some((checked, text)) = parse_task_item(lines[i].trim()) {
                    items.push(TaskItem {
                        text: format_inline(text, preserve_inline),
                        checked,
                    });
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(ZCraftBlock::TaskList { items });
            continue;
        }
        // Unordered list
        if parse_bullet_item(trimmed).is_some() {
            let mut items = Vec::new();
            while i < lines.len() {
                let t = lines[i].trim();
                if parse_task_item(t).is_some() {
                    break;
                }
                if let Some(item) = parse_bullet_item(t) {
                    items.push(format_inline(item, preserve_inline));
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(ZCraftBlock::BulletList { items });
            continue;
        }
        // Ordered list
        if parse_ordered_item(trimmed).is_some() {
            let mut items = Vec::new();
            while i < lines.len() {
                if let Some(item) = parse_ordered_item(lines[i].trim()) {
                    items.push(format_inline(item, preserve_inline));
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(ZCraftBlock::OrderedList { items });
            continue;
        }
        // Standard paragraph (coalesce consecutive plain lines)
        let mut para = Vec::new();
        while i < lines.len() {
            let t = lines[i].trim();
            if t.is_empty()
                || t == "\x0c"
                || is_horizontal_rule(t)
                || t.starts_with("```")
                || t.starts_with("$$")
                || t.starts_with('>')
                || parse_footnote_def(t).is_some()
                || parse_standalone_image(t).is_some()
                || parse_atx_heading(t).is_some()
                || parse_task_item(t).is_some()
                || parse_bullet_item(t).is_some()
                || parse_ordered_item(t).is_some()
                || (t.contains('|')
                    && i + 1 < lines.len()
                    && parse_table_separator(lines[i + 1].trim()).is_some())
            {
                break;
            }
            para.push(t);
            i += 1;
        }
        if !para.is_empty() {
            blocks.push(ZCraftBlock::Paragraph {
                text: format_inline(&para.join(" "), preserve_inline),
                bold: false,
                italic: false,
                muted: false,
            });
        }
    }

    (blocks, footnotes)
}

fn parse_standalone_image(s: &str) -> Option<(Option<String>, String)> {
    let inner = s.strip_prefix("![")?.strip_suffix(')')?;
    let (alt_raw, target_raw) = inner.split_once("](")?;
    let target_trim = target_raw.trim();
    let path_str = if let Some(rest) = target_trim.strip_prefix('<') {
        rest.split_once('>')?.0.trim()
    } else {
        target_trim.split_whitespace().next()?
    };
    if path_str.is_empty() {
        return None;
    }
    let alt = alt_raw.trim();
    let caption = (!alt.is_empty()).then(|| alt.to_string());
    Some((caption, path_str.to_string()))
}

fn parse_task_item(s: &str) -> Option<(bool, &str)> {
    let rest = parse_bullet_item(s)?;
    if let Some(tail) = rest
        .strip_prefix("[x] ")
        .or_else(|| rest.strip_prefix("[X] "))
    {
        return Some((true, tail.trim()));
    }
    if let Some(tail) = rest.strip_prefix("[ ] ") {
        return Some((false, tail.trim()));
    }
    None
}

fn parse_footnote_def(s: &str) -> Option<(&str, &str)> {
    let rest = s.strip_prefix("[^")?;
    let (id, after) = rest.split_once("]:")?;
    if id.is_empty()
        || id.len() > 16
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    {
        return None;
    }
    let body = after.trim();
    if body.is_empty() {
        return None;
    }
    Some((id, body))
}

fn is_horizontal_rule(s: &str) -> bool {
    let bytes: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    bytes.len() >= 3
        && matches!(bytes[0], b'-' | b'*' | b'_')
        && bytes.iter().all(|b| *b == bytes[0])
}

fn parse_atx_heading(s: &str) -> Option<(u8, &str)> {
    let hashes = s.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) {
        let rest = s[hashes..].strip_prefix(' ')?;
        let title = rest.trim().trim_end_matches('#').trim();
        if !title.is_empty() {
            return Some((hashes as u8, title));
        }
    }
    None
}

fn parse_bullet_item(s: &str) -> Option<&str> {
    s.strip_prefix("- ")
        .or_else(|| s.strip_prefix("* "))
        .or_else(|| s.strip_prefix("• "))
        .map(str::trim)
}

fn parse_ordered_item(s: &str) -> Option<&str> {
    let digits = s.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 4 {
        return None;
    }
    let after = &s[digits..];
    after
        .strip_prefix(". ")
        .or_else(|| after.strip_prefix(") "))
        .map(str::trim)
}

fn parse_table_separator(s: &str) -> Option<Vec<CellAlign>> {
    if !s.contains('-') {
        return None;
    }
    let cells = split_table_row_raw(s);
    if cells.is_empty() {
        return None;
    }
    let mut aligns = Vec::with_capacity(cells.len());
    for cell in cells {
        let c = cell.trim();
        if c.is_empty() {
            return None;
        }
        let left_colon = c.starts_with(':');
        let right_colon = c.ends_with(':');
        let core = c.trim_matches(':');
        if core.len() < 2 || !core.bytes().all(|b| b == b'-') {
            return None;
        }
        aligns.push(match (left_colon, right_colon) {
            (true, true) => CellAlign::Center,
            (false, true) => CellAlign::Right,
            _ => CellAlign::Left,
        });
    }
    Some(aligns)
}

fn split_table_row_raw(s: &str) -> Vec<&str> {
    let trimmed = s.trim().trim_start_matches('|').trim_end_matches('|');
    trimmed.split('|').map(str::trim).collect()
}

fn split_table_row_mode(s: &str, preserve_inline: bool) -> Vec<String> {
    split_table_row_raw(s)
        .into_iter()
        .map(|cell| format_inline(cell, preserve_inline))
        .collect()
}

fn split_callout_title(lines: &[&str]) -> (Option<String>, String) {
    if let Some(first) = lines.first() {
        let f = first.trim();
        if let Some(inner) = f.strip_prefix("[!").and_then(|r| r.strip_suffix(']')) {
            return (Some(inner.trim().to_string()), lines[1..].join(" "));
        }
        if let Some(rest) = f.strip_prefix("**")
            && let Some((title, tail)) = rest.split_once("**")
        {
            let tail_clean = tail.trim_start_matches(':').trim();
            let mut body_parts = Vec::new();
            if !tail_clean.is_empty() {
                body_parts.push(tail_clean);
            }
            body_parts.extend(lines[1..].iter().copied());
            return (Some(title.trim().to_string()), body_parts.join(" "));
        }
    }
    (None, lines.join(" "))
}

/// Deterministic zero-regex Markdown inline marker stripper (`**bold**`, `*italic*`, `` `code` ``, `[label](url)`).
pub fn strip_inline_md(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < chars.len() {
        match chars[i] {
            '\\' if i + 1 < chars.len() => {
                out.push(chars[i + 1]);
                i += 2;
            }
            '`' => {
                i += 1;
            }
            '*' | '_' => {
                if i + 1 < chars.len() && chars[i + 1] == chars[i] {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            '[' => {
                // Parse `[label](url)` cleanly
                if let Some(close_bracket) = chars[i + 1..].iter().position(|&c| c == ']') {
                    let b_idx = i + 1 + close_bracket;
                    if b_idx + 1 < chars.len() && chars[b_idx + 1] == '(' {
                        if let Some(close_paren) = chars[b_idx + 2..].iter().position(|&c| c == ')')
                        {
                            for &c in &chars[i + 1..b_idx] {
                                out.push(c);
                            }
                            i = b_idx + 2 + close_paren + 1;
                            continue;
                        }
                    }
                }
                out.push('[');
                i += 1;
            }
            ch => {
                out.push(ch);
                i += 1;
            }
        }
    }
    out
}
