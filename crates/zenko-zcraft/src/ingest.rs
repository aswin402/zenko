//! Unified Pure-Rust `to_markdown` Document Ingestion Hub (inspired by `microsoft/markitdown`).
//!
//! Declarative `DocumentConverter` registry supporting 15+ formats with zero new external crates,
//! zero regex, zero `.unwrap()`, and deterministic bounded chunking (`offset_chars` / `max_chars`)
//! so giant books, notebooks, emails, feeds, and Office archives never blow LLM context windows:
//! - Office & PDF: `.pdf`, `.docx`, `.xlsx`, `.pptx`, `.csv`, `.zip`
//! - E-Books: `.epub` (reuses zip-bomb-safe `OoxmlArchive` + OPF spine reading order)
//! - Notebooks: `.ipynb` (Markdown, fenced code cells, trimmed text outputs, base64 noise stripped)
//! - Web & Feeds: `.html`, `.htm`, `.xhtml`, `.rss`, `.atom` (zero-regex stack FSM)
//! - Email: `.eml` (RFC-5322 headers, MIME multipart, quoted-printable/base64 decoding)
//! - Images: `.jpg`, `.jpeg`, `.png`, `.webp`, `.gif` (pure-Rust binary EXIF TIFF IFD0 + IHDR/tEXt + VP8X)

use crate::archive::digest_zip_archive_bytes;
use crate::constants::lookup_exif_ifd0_tag;
use crate::error::{ZCraftError, ZCraftResult};
use crate::ooxml::{OoxmlArchiveView, XmlEvent, decode_xml_entities, scan_xml_events};
use crate::pdf::{PdfSpatialOptions, extract_pdf_spatial, inspect_pdf_bytes};
use crate::sheets::{parse_csv, xlsx_to_markdown};
use crate::slides::pptx_to_markdown;
use crate::word::docx_to_markdown;
use crate::word::inspect::{extract_xml_attr, local_name};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

pub const DEFAULT_INGEST_MAX_CHARS: usize = 48_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IngestResult {
    pub converter: String,
    pub format: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub total_chars: usize,
    pub offset_chars: usize,
    pub returned_chars: usize,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_offset_chars: Option<usize>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub metadata: BTreeMap<String, String>,
    pub markdown: String,
}

struct RawConversion {
    converter: &'static str,
    format: String,
    title: Option<String>,
    metadata: BTreeMap<String, String>,
    markdown: String,
}

trait DocumentConverter: Sync {
    fn id(&self) -> &'static str;
    fn supports(&self, ext: &str, bytes: &[u8]) -> bool;
    fn convert(&self, filename: Option<&str>, ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion>;
}

/// Converts any supported document/archive/web/email/notebook/ebook/image byte stream to clean,
/// LLM-ready Markdown with deterministic bounded chunk slicing (`offset_chars` / `max_chars`).
pub fn convert_bytes_to_markdown(
    filename_or_ext: &str,
    bytes: &[u8],
    offset_chars: usize,
    max_chars: Option<usize>,
) -> ZCraftResult<IngestResult> {
    let ext = extract_ext_lower(filename_or_ext);
    let converters: &[&dyn DocumentConverter] = &[
        &PdfConverter,
        &DocxConverter,
        &OdtConverter,
        &RtfConverter,
        &LatexConverter,
        &XlsxConverter,
        &OdsConverter,
        &PptxConverter,
        &CsvConverter,
        &EpubConverter,
        &ZipConverter,
        &IpynbConverter,
        &EmlConverter,
        &FeedAndHtmlConverter,
        &ImageMetadataConverter,
        &PlainTextConverter,
    ];

    let mut raw: Option<RawConversion> = None;
    for conv in converters {
        if conv.supports(&ext, bytes) {
            raw = Some(conv.convert(Some(filename_or_ext), &ext, bytes)?);
            break;
        }
    }

    let conv = raw.ok_or_else(|| {
        ZCraftError::format(
            format!("no converter matched `{filename_or_ext}`"),
            "Provide a supported document, notebook, ebook, web page, email, archive, or image file.",
        )
    })?;

    let cap = max_chars.unwrap_or(DEFAULT_INGEST_MAX_CHARS).max(256);
    let total_chars = conv.markdown.chars().count();
    let clamped_offset = offset_chars.min(total_chars);
    let slice: String = conv
        .markdown
        .chars()
        .skip(clamped_offset)
        .take(cap)
        .collect();
    let returned_chars = slice.chars().count();
    let end_pos = clamped_offset + returned_chars;
    let truncated = end_pos < total_chars;

    Ok(IngestResult {
        converter: conv.converter.to_string(),
        format: conv.format,
        title: conv.title,
        total_chars,
        offset_chars: clamped_offset,
        returned_chars,
        truncated,
        next_offset_chars: truncated.then_some(end_pos),
        metadata: conv.metadata,
        markdown: slice,
    })
}

/// Lists all extensions natively supported by Zenko ZCraft's `to_markdown` ingestion hub.
pub const INGEST_SUPPORTED_EXTENSIONS: &[&str] = &[
    "pdf", "docx", "odt", "rtf", "tex", "latex", "xlsx", "ods", "pptx", "csv", "zip", "epub",
    "ipynb", "html", "htm", "xhtml", "rss", "atom", "xml", "eml", "png", "jpg", "jpeg", "webp",
    "gif", "md", "txt", "json", "toml", "yaml", "yml",
];

fn extract_ext_lower(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some((_, ext)) = trimmed.rsplit_once('.') {
        ext.to_ascii_lowercase()
    } else {
        trimmed.trim_start_matches('.').to_ascii_lowercase()
    }
}

// ── Core Office & PDF Converters ─────────────────────────────────────────────

struct PdfConverter;
impl DocumentConverter for PdfConverter {
    fn id(&self) -> &'static str { "pdf" }
    fn supports(&self, ext: &str, bytes: &[u8]) -> bool {
        ext == "pdf" || bytes.starts_with(b"%PDF-")
    }
    fn convert(&self, filename: Option<&str>, _ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let doc = inspect_pdf_bytes(bytes, filename.map(ToOwned::to_owned))?;
        let mut metadata = BTreeMap::new();
        metadata.insert("pages".into(), doc.metadata.page_count.to_string());
        if let Some(ref a) = doc.metadata.author {
            metadata.insert("author".into(), a.clone());
        }
        let markdown = match extract_pdf_spatial(bytes, &PdfSpatialOptions::default()) {
            Ok(spatial) => {
                metadata.insert("body_font_pt".into(), format!("{:.1}", spatial.body_font_pt));
                metadata.insert("artifacts_stripped".into(), spatial.artifacts_stripped.to_string());
                metadata.insert(
                    "tables_reconstructed".into(),
                    spatial.tables_reconstructed.to_string(),
                );
                metadata.insert("rag_chunks".into(), spatial.chunks.len().to_string());
                if !spatial.multi_column_pages.is_empty() {
                    let cols: Vec<String> = spatial
                        .multi_column_pages
                        .iter()
                        .map(ToString::to_string)
                        .collect();
                    metadata.insert("multi_column_pages".into(), cols.join(","));
                }
                if !spatial.needs_vision_ocr_pages.is_empty() {
                    let ocr: Vec<String> = spatial
                        .needs_vision_ocr_pages
                        .iter()
                        .map(ToString::to_string)
                        .collect();
                    metadata.insert("needs_vision_ocr_pages".into(), ocr.join(","));
                }
                if spatial.markdown.trim().is_empty() {
                    doc.plain_text()
                } else {
                    spatial.markdown
                }
            }
            Err(_) => doc.plain_text(),
        };
        Ok(RawConversion {
            converter: self.id(),
            format: "pdf".into(),
            title: doc.metadata.title.clone(),
            metadata,
            markdown,
        })
    }
}

struct DocxConverter;
impl DocumentConverter for DocxConverter {
    fn id(&self) -> &'static str { "docx" }
    fn supports(&self, ext: &str, _bytes: &[u8]) -> bool { ext == "docx" }
    fn convert(&self, _filename: Option<&str>, _ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let md = docx_to_markdown(bytes)?;
        Ok(RawConversion {
            converter: self.id(),
            format: "docx".into(),
            title: None,
            metadata: BTreeMap::new(),
            markdown: md,
        })
    }
}

// ── OpenDocument Text `.odt` Converter (Zero-Regex XML FSM) ──────────────────

struct OdtConverter;
impl DocumentConverter for OdtConverter {
    fn id(&self) -> &'static str { "odt" }
    fn supports(&self, ext: &str, _bytes: &[u8]) -> bool { ext == "odt" }
    fn convert(&self, _filename: Option<&str>, _ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let archive = OoxmlArchiveView::from_bytes(bytes)?;
        let xml = archive.read_entry_utf8("content.xml").map_err(|_| {
            ZCraftError::format(
                "invalid ODT document: missing `content.xml`",
                "Verify the file is a valid OpenDocument `.odt` text file.",
            )
        })?;

        let mut md = String::new();
        let mut title: Option<String> = None;
        let mut in_heading_level: Option<usize> = None;
        let mut in_p = false;
        let mut list_depth = 0usize;
        let mut in_table = false;
        let mut cur_table_rows: Vec<Vec<String>> = Vec::new();
        let mut cur_table_row: Vec<String> = Vec::new();
        let mut cur_text = String::new();

        for ev in scan_xml_events(&xml) {
            match ev {
                XmlEvent::StartTag { name, attrs_raw } => match local_name(name) {
                    "h" => {
                        let lvl = extract_xml_attr(attrs_raw, "text:outline-level")
                            .or_else(|| extract_xml_attr(attrs_raw, "outline-level"))
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(1)
                            .clamp(1, 6);
                        in_heading_level = Some(lvl);
                        cur_text.clear();
                    }
                    "p" => {
                        in_p = true;
                        if !in_table {
                            cur_text.clear();
                        } else if !cur_text.is_empty() {
                            cur_text.push(' ');
                        }
                    }
                    "list" => list_depth += 1,
                    "table" => {
                        in_table = true;
                        cur_table_rows.clear();
                    }
                    "table-row" if in_table => cur_table_row.clear(),
                    "table-cell" if in_table => cur_text.clear(),
                    _ => {}
                },
                XmlEvent::EmptyTag { name, .. } => match local_name(name) {
                    "s" => cur_text.push(' '),
                    "tab" => cur_text.push('\t'),
                    "line-break" => cur_text.push('\n'),
                    _ => {}
                },
                XmlEvent::Text(raw) if in_heading_level.is_some() || in_p => {
                    cur_text.push_str(&decode_xml_entities(raw));
                }
                XmlEvent::Text(_) => {}
                XmlEvent::EndTag { name } => match local_name(name) {
                    "h" => {
                        if let Some(lvl) = in_heading_level.take() {
                            let clean = cur_text.trim().to_string();
                            if !clean.is_empty() {
                                if lvl == 1 && title.is_none() {
                                    title = Some(clean.clone());
                                }
                                md.push_str(&"#".repeat(lvl));
                                md.push(' ');
                                md.push_str(&clean);
                                md.push_str("\n\n");
                            }
                        }
                        cur_text.clear();
                    }
                    "p" => {
                        in_p = false;
                        if !in_table {
                            let clean = cur_text.trim();
                            if !clean.is_empty() {
                                if list_depth > 0 {
                                    md.push_str(&"  ".repeat(list_depth.saturating_sub(1)));
                                    md.push_str("- ");
                                    md.push_str(clean);
                                    md.push('\n');
                                } else {
                                    md.push_str(clean);
                                    md.push_str("\n\n");
                                }
                            }
                            cur_text.clear();
                        }
                    }
                    "list" => {
                        list_depth = list_depth.saturating_sub(1);
                        if list_depth == 0 {
                            md.push('\n');
                        }
                    }
                    "table-cell" if in_table => {
                        cur_table_row.push(cur_text.trim().replace('|', "\\|"));
                        cur_text.clear();
                    }
                    "table-row" if in_table => {
                        if !cur_table_row.is_empty() {
                            cur_table_rows.push(std::mem::take(&mut cur_table_row));
                        }
                    }
                    "table" if in_table => {
                        in_table = false;
                        if let Some((hdr, body)) = cur_table_rows.split_first() {
                            let w = cur_table_rows.iter().map(Vec::len).max().unwrap_or(0);
                            if w > 0 {
                                let pad = |r: &[String]| -> Vec<String> {
                                    (0..w).map(|i| r.get(i).cloned().unwrap_or_default()).collect()
                                };
                                md.push_str("| ");
                                md.push_str(&pad(hdr).join(" | "));
                                md.push_str(" |\n| ");
                                md.push_str(&vec!["---"; w].join(" | "));
                                md.push_str(" |\n");
                                for r in body {
                                    md.push_str("| ");
                                    md.push_str(&pad(r).join(" | "));
                                    md.push_str(" |\n");
                                }
                                md.push('\n');
                            }
                        }
                        cur_table_rows.clear();
                    }
                    _ => {}
                },
            }
        }

        Ok(RawConversion {
            converter: self.id(),
            format: "odt".into(),
            title,
            metadata: BTreeMap::new(),
            markdown: md.trim().to_string(),
        })
    }
}

// ── Rich Text Format `.rtf` Converter (Zero-Regex Stack FSM) ─────────────────

struct RtfConverter;
impl DocumentConverter for RtfConverter {
    fn id(&self) -> &'static str { "rtf" }
    fn supports(&self, ext: &str, bytes: &[u8]) -> bool {
        ext == "rtf" || bytes.starts_with(b"{\\rtf")
    }
    fn convert(&self, _filename: Option<&str>, _ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let src = String::from_utf8_lossy(bytes);
        let md = rtf_to_markdown(&src);
        Ok(RawConversion {
            converter: self.id(),
            format: "rtf".into(),
            title: None,
            metadata: BTreeMap::new(),
            markdown: md,
        })
    }
}

#[derive(Clone, Copy, Default)]
struct RtfGroupState {
    skip: bool,
    uc: usize,
}

fn rtf_to_markdown(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut stack: Vec<RtfGroupState> = vec![RtfGroupState { skip: false, uc: 1 }];
    let mut out = String::with_capacity(input.len() / 2);
    let mut i = 0usize;
    let mut skip_chars_after_unicode = 0usize;

    const SKIP_DESTINATIONS: &[&str] = &[
        "fonttbl",
        "colortbl",
        "stylesheet",
        "info",
        "pict",
        "object",
        "header",
        "footer",
        "headerl",
        "headerr",
        "headerf",
        "footerl",
        "footerr",
        "footerf",
        "listtable",
        "listoverridetable",
        "revtbl",
        "themedata",
        "colorschememapping",
        "datastore",
        "latentstyles",
        "generator",
    ];

    while i < bytes.len() {
        let b = bytes[i];
        let state = stack.last().copied().unwrap_or(RtfGroupState { skip: false, uc: 1 });
        match b {
            b'{' => {
                stack.push(state);
                i += 1;
            }
            b'}' => {
                if stack.len() > 1 {
                    stack.pop();
                }
                i += 1;
            }
            b'\r' | b'\n' => {
                i += 1;
            }
            b'\\' => {
                i += 1;
                if i >= bytes.len() {
                    break;
                }
                let next = bytes[i];
                match next {
                    b'\\' | b'{' | b'}' => {
                        if !state.skip && skip_chars_after_unicode == 0 {
                            out.push(next as char);
                        } else if skip_chars_after_unicode > 0 {
                            skip_chars_after_unicode -= 1;
                        }
                        i += 1;
                    }
                    b'*' => {
                        if let Some(top) = stack.last_mut() {
                            top.skip = true;
                        }
                        i += 1;
                    }
                    b'~' => {
                        if !state.skip {
                            out.push(' ');
                        }
                        i += 1;
                    }
                    b'-' | b'_' => {
                        if !state.skip {
                            out.push('-');
                        }
                        i += 1;
                    }
                    b'\'' => {
                        if i + 2 < bytes.len()
                            && let (Some(hi), Some(lo)) =
                                (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
                        {
                            let val = (hi << 4) | lo;
                            if !state.skip && skip_chars_after_unicode == 0 {
                                out.push(char::from(val));
                            } else if skip_chars_after_unicode > 0 {
                                skip_chars_after_unicode -= 1;
                            }
                            i += 3;
                        } else {
                            i += 1;
                        }
                    }
                    b'a'..=b'z' | b'A'..=b'Z' => {
                        let w_start = i;
                        while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
                            i += 1;
                        }
                        let word = &input[w_start..i];
                        let p_start = i;
                        if i < bytes.len() && bytes[i] == b'-' {
                            i += 1;
                        }
                        while i < bytes.len() && bytes[i].is_ascii_digit() {
                            i += 1;
                        }
                        let param: Option<i32> = if i > p_start {
                            input[p_start..i].parse().ok()
                        } else {
                            None
                        };
                        if i < bytes.len() && bytes[i] == b' ' {
                            i += 1;
                        }

                        if SKIP_DESTINATIONS.iter().any(|d| word.eq_ignore_ascii_case(d)) {
                            if let Some(top) = stack.last_mut() {
                                top.skip = true;
                            }
                        } else if word == "uc" {
                            if let (Some(top), Some(n)) = (stack.last_mut(), param) {
                                top.uc = n.max(0) as usize;
                            }
                        } else if !state.skip {
                            match word {
                                "par" => out.push_str("\n\n"),
                                "line" => out.push('\n'),
                                "tab" => out.push('\t'),
                                "emdash" => out.push('—'),
                                "endash" => out.push('–'),
                                "lquote" => out.push('‘'),
                                "rquote" => out.push('’'),
                                "ldblquote" => out.push('“'),
                                "rdblquote" => out.push('”'),
                                "bullet" => out.push_str("- "),
                                "u" => {
                                    if let Some(cp_raw) = param {
                                        let cp = if cp_raw < 0 {
                                            (cp_raw + 65536) as u32
                                        } else {
                                            cp_raw as u32
                                        };
                                        if let Some(ch) = char::from_u32(cp) {
                                            out.push(ch);
                                        }
                                        skip_chars_after_unicode = state.uc;
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    _ => {
                        i += 1;
                    }
                }
            }
            _ => {
                if let Some(ch) = input[i..].chars().next() {
                    if !state.skip {
                        if skip_chars_after_unicode > 0 {
                            skip_chars_after_unicode -= 1;
                        } else {
                            out.push(ch);
                        }
                    }
                    i += ch.len_utf8();
                } else {
                    break;
                }
            }
        }
    }

    // Collapse excessive blank lines cleanly
    let mut cleaned = String::with_capacity(out.len());
    let mut blank_run = 0usize;
    for line in out.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !cleaned.is_empty() {
                cleaned.push('\n');
            }
        } else {
            blank_run = 0;
            cleaned.push_str(trimmed);
            cleaned.push('\n');
        }
    }
    cleaned.trim().to_string()
}

// ── LaTeX `.tex` / `.latex` Converter (Zero-Regex Structural FSM) ────────────

struct LatexConverter;
impl DocumentConverter for LatexConverter {
    fn id(&self) -> &'static str { "latex" }
    fn supports(&self, ext: &str, _bytes: &[u8]) -> bool {
        matches!(ext, "tex" | "latex")
    }
    fn convert(&self, _filename: Option<&str>, _ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let raw = String::from_utf8_lossy(bytes);
        let (title, md) = latex_to_markdown(&raw);
        Ok(RawConversion {
            converter: self.id(),
            format: "tex".into(),
            title,
            metadata: BTreeMap::new(),
            markdown: md,
        })
    }
}

fn latex_to_markdown(raw: &str) -> (Option<String>, String) {
    // 1. Strip unescaped `%` comments line-by-line
    let mut uncommented = String::with_capacity(raw.len());
    for line in raw.lines() {
        let bytes = line.as_bytes();
        let mut cut = bytes.len();
        for (idx, &b) in bytes.iter().enumerate() {
            if b == b'%' && (idx == 0 || bytes[idx - 1] != b'\\') {
                cut = idx;
                break;
            }
        }
        uncommented.push_str(&line[..cut]);
        uncommented.push('\n');
    }

    // Extract optional `\title{...}` from preamble before slicing `\begin{document}`
    let title = extract_latex_cmd_arg(&uncommented, "\\title");
    let body = if let Some(start) = uncommented.find("\\begin{document}") {
        let after = &uncommented[start + "\\begin{document}".len()..];
        match after.find("\\end{document}") {
            Some(end) => &after[..end],
            None => after,
        }
    } else {
        uncommented.as_str()
    };

    let mut out = String::with_capacity(body.len());
    if let Some(ref t) = title {
        out.push_str(&format!("# {t}\n\n"));
    }

    let bytes = body.as_bytes();
    let mut i = 0usize;
    let mut list_stack: Vec<&str> = Vec::new();
    let mut enum_counter = 0usize;
    let mut in_verbatim: Option<&str> = None;

    while i < bytes.len() {
        if let Some(end_marker) = in_verbatim {
            if let Some(end_rel) = body[i..].find(end_marker) {
                out.push_str(body[i..i + end_rel].trim_matches('\n'));
                out.push_str("\n```\n\n");
                i += end_rel + end_marker.len();
                in_verbatim = None;
            } else {
                out.push_str(&body[i..]);
                out.push_str("\n```\n");
                break;
            }
            continue;
        }

        if bytes[i] == b'\\' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                out.push('\n');
                i += 2;
                continue;
            }
            if i + 1 < bytes.len()
                && matches!(bytes[i + 1], b'%' | b'&' | b'$' | b'#' | b'_' | b'{' | b'}')
            {
                out.push(bytes[i + 1] as char);
                i += 2;
                continue;
            }
            let cmd_start = i + 1;
            let mut j = cmd_start;
            while j < bytes.len() && (bytes[j].is_ascii_alphabetic() || bytes[j] == b'*') {
                j += 1;
            }
            let cmd = &body[cmd_start..j];
            let cmd_base = cmd.trim_end_matches('*');
            i = j;

            // Skip optional `[...]` parameter after command
            let mut probe = i;
            while probe < bytes.len() && bytes[probe].is_ascii_whitespace() {
                probe += 1;
            }
            if probe < bytes.len() && bytes[probe] == b'['
                && let Some(end_sq) = body[probe..].find(']')
            {
                i = probe + end_sq + 1;
            }

            match cmd_base {
                "begin" => {
                    if let Some((env, next_i)) = read_brace_group(body, i) {
                        i = next_i;
                        match env.as_str() {
                            "itemize" => {
                                list_stack.push("ul");
                                out.push('\n');
                            }
                            "enumerate" => {
                                list_stack.push("ol");
                                enum_counter = 0;
                                out.push('\n');
                            }
                            "verbatim" => {
                                out.push_str("\n```\n");
                                in_verbatim = Some("\\end{verbatim}");
                            }
                            "lstlisting" => {
                                out.push_str("\n```\n");
                                in_verbatim = Some("\\end{lstlisting}");
                            }
                            "quote" | "quotation" => {
                                out.push_str("\n> ");
                            }
                            _ => {}
                        }
                    }
                }
                "end" => {
                    if let Some((env, next_i)) = read_brace_group(body, i) {
                        i = next_i;
                        if matches!(env.as_str(), "itemize" | "enumerate") {
                            list_stack.pop();
                            out.push('\n');
                        } else if matches!(env.as_str(), "quote" | "quotation") {
                            out.push_str("\n\n");
                        }
                    }
                }
                "section" | "subsection" | "subsubsection" | "chapter" => {
                    if let Some((arg, next_i)) = read_brace_group(body, i) {
                        i = next_i;
                        let hashes = match cmd_base {
                            "chapter" => "#",
                            "section" => "##",
                            "subsection" => "###",
                            _ => "####",
                        };
                        let inner = latex_inline_clean(&arg);
                        out.push_str(&format!("\n\n{hashes} {inner}\n\n"));
                    }
                }
                "textbf" => {
                    if let Some((arg, next_i)) = read_brace_group(body, i) {
                        i = next_i;
                        out.push_str(&format!("**{}**", latex_inline_clean(&arg)));
                    }
                }
                "textit" | "emph" => {
                    if let Some((arg, next_i)) = read_brace_group(body, i) {
                        i = next_i;
                        out.push_str(&format!("*{}*", latex_inline_clean(&arg)));
                    }
                }
                "texttt" => {
                    if let Some((arg, next_i)) = read_brace_group(body, i) {
                        i = next_i;
                        out.push_str(&format!("`{arg}`"));
                    }
                }
                "href" => {
                    if let Some((url, next1)) = read_brace_group(body, i)
                        && let Some((label, next2)) = read_brace_group(body, next1)
                    {
                        i = next2;
                        out.push_str(&format!("[{}]({url})", latex_inline_clean(&label)));
                    }
                }
                "url" => {
                    if let Some((url, next_i)) = read_brace_group(body, i) {
                        i = next_i;
                        out.push_str(&format!("[{url}]({url})"));
                    }
                }
                "item" => {
                    while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
                        i += 1;
                    }
                    out.push('\n');
                    match list_stack.last().copied() {
                        Some("ol") => {
                            enum_counter += 1;
                            out.push_str(&format!("{enum_counter}. "));
                        }
                        _ => out.push_str("- "),
                    }
                }
                "par" => out.push_str("\n\n"),
                "maketitle" | "tableofcontents" | "newpage" | "clearpage" => {}
                "label" | "cite" | "ref" | "usepackage" | "documentclass" => {
                    if let Some((_, next_i)) = read_brace_group(body, i) {
                        i = next_i;
                    }
                }
                _ => {
                    // Preserve content inside unknown formatting commands like `\textsc{...}`
                    if let Some((arg, next_i)) = read_brace_group(body, i) {
                        i = next_i;
                        out.push_str(&latex_inline_clean(&arg));
                    }
                }
            }
            continue;
        }

        if let Some(ch) = body[i..].chars().next() {
            if !matches!(ch, '{' | '}') {
                out.push(ch);
            }
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    let mut normalized = String::with_capacity(out.len());
    let mut blanks = 0usize;
    for line in out.lines() {
        let t = line.trim();
        if t.is_empty() {
            blanks += 1;
            if blanks <= 1 && !normalized.is_empty() {
                normalized.push('\n');
            }
        } else {
            blanks = 0;
            normalized.push_str(t);
            normalized.push('\n');
        }
    }
    (title, normalized.trim().to_string())
}

fn read_brace_group(s: &str, start: usize) -> Option<(String, usize)> {
    let bytes = s.as_bytes();
    let mut i = start;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] != b'{' {
        return None;
    }
    i += 1;
    let content_start = i;
    let mut depth = 1usize;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i = (i + 2).min(bytes.len());
            continue;
        }
        if bytes[i] == b'{' {
            depth += 1;
        } else if bytes[i] == b'}' {
            depth -= 1;
            if depth == 0 {
                return Some((s[content_start..i].to_string(), i + 1));
            }
        }
        i += 1;
    }
    None
}

fn extract_latex_cmd_arg(src: &str, cmd: &str) -> Option<String> {
    let idx = src.find(cmd)?;
    read_brace_group(src, idx + cmd.len()).map(|(a, _)| latex_inline_clean(&a))
}

fn latex_inline_clean(s: &str) -> String {
    s.replace("\\&", "&")
        .replace("\\%", "%")
        .replace("\\_", "_")
        .replace("\\$", "$")
        .trim()
        .to_string()
}

struct XlsxConverter;
impl DocumentConverter for XlsxConverter {
    fn id(&self) -> &'static str { "xlsx" }
    fn supports(&self, ext: &str, _bytes: &[u8]) -> bool { ext == "xlsx" }
    fn convert(&self, _filename: Option<&str>, _ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let md = xlsx_to_markdown(bytes)?;
        Ok(RawConversion {
            converter: self.id(),
            format: "xlsx".into(),
            title: None,
            metadata: BTreeMap::new(),
            markdown: md,
        })
    }
}

// ── OpenDocument Spreadsheet `.ods` Converter (Zero-Regex XML FSM) ───────────

struct OdsConverter;
impl DocumentConverter for OdsConverter {
    fn id(&self) -> &'static str { "ods" }
    fn supports(&self, ext: &str, _bytes: &[u8]) -> bool { ext == "ods" }
    fn convert(&self, _filename: Option<&str>, _ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let archive = OoxmlArchiveView::from_bytes(bytes)?;
        let xml = archive.read_entry_utf8("content.xml").map_err(|_| {
            ZCraftError::format(
                "invalid ODS spreadsheet: missing `content.xml`",
                "Verify the file is a valid OpenDocument `.ods` spreadsheet.",
            )
        })?;

        let mut sheets: Vec<(String, Vec<Vec<String>>)> = Vec::new();
        let mut cur_sheet_name = String::new();
        let mut cur_rows: Vec<Vec<String>> = Vec::new();
        let mut in_table = false;
        let mut in_row = false;
        let mut cur_row: Vec<String> = Vec::new();
        let mut cur_row_repeat = 1usize;
        let mut in_cell = false;
        let mut in_text_p = false;
        let mut cur_cell_text = String::new();
        let mut cur_cell_office_val: Option<String> = None;
        let mut cur_cell_repeat = 1usize;

        for ev in scan_xml_events(&xml) {
            match ev {
                XmlEvent::StartTag { name, attrs_raw } => match local_name(name) {
                    "table" => {
                        in_table = true;
                        cur_sheet_name = extract_xml_attr(attrs_raw, "table:name")
                            .or_else(|| extract_xml_attr(attrs_raw, "name"))
                            .unwrap_or_else(|| format!("Sheet{}", sheets.len() + 1));
                        cur_rows.clear();
                    }
                    "table-row" if in_table => {
                        in_row = true;
                        cur_row.clear();
                        cur_row_repeat = extract_xml_attr(attrs_raw, "table:number-rows-repeated")
                            .or_else(|| extract_xml_attr(attrs_raw, "number-rows-repeated"))
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(1)
                            .clamp(1, 256);
                    }
                    "table-cell" | "covered-table-cell" if in_row => {
                        in_cell = true;
                        cur_cell_text.clear();
                        cur_cell_office_val = extract_xml_attr(attrs_raw, "office:value")
                            .or_else(|| extract_xml_attr(attrs_raw, "value"));
                        cur_cell_repeat =
                            extract_xml_attr(attrs_raw, "table:number-columns-repeated")
                                .or_else(|| extract_xml_attr(attrs_raw, "number-columns-repeated"))
                                .and_then(|s| s.parse::<usize>().ok())
                                .unwrap_or(1)
                                .clamp(1, 64);
                    }
                    "p" if in_cell => {
                        in_text_p = true;
                        if !cur_cell_text.is_empty() {
                            cur_cell_text.push(' ');
                        }
                    }
                    _ => {}
                },
                XmlEvent::EmptyTag { name, attrs_raw } => match local_name(name) {
                    "table-cell" | "covered-table-cell" if in_row => {
                        let repeat = extract_xml_attr(attrs_raw, "table:number-columns-repeated")
                            .or_else(|| extract_xml_attr(attrs_raw, "number-columns-repeated"))
                            .and_then(|s| s.parse::<usize>().ok())
                            .unwrap_or(1)
                            .clamp(1, 64);
                        let val = extract_xml_attr(attrs_raw, "office:value")
                            .or_else(|| extract_xml_attr(attrs_raw, "value"))
                            .unwrap_or_default();
                        for _ in 0..repeat {
                            cur_row.push(val.clone());
                        }
                    }
                    _ => {}
                },
                XmlEvent::Text(raw) if in_cell && in_text_p => {
                    cur_cell_text.push_str(&decode_xml_entities(raw));
                }
                XmlEvent::Text(_) => {}
                XmlEvent::EndTag { name } => match local_name(name) {
                    "p" => in_text_p = false,
                    "table-cell" | "covered-table-cell" if in_cell => {
                        in_cell = false;
                        let val = if !cur_cell_text.trim().is_empty() {
                            cur_cell_text.trim().to_string()
                        } else {
                            cur_cell_office_val.take().unwrap_or_default()
                        };
                        for _ in 0..cur_cell_repeat {
                            cur_row.push(val.clone());
                        }
                    }
                    "table-row" if in_row => {
                        in_row = false;
                        while cur_row.last().is_some_and(|c| c.is_empty()) {
                            cur_row.pop();
                        }
                        if !cur_row.is_empty() {
                            for _ in 0..cur_row_repeat {
                                cur_rows.push(cur_row.clone());
                            }
                        }
                    }
                    "table" if in_table => {
                        in_table = false;
                        sheets.push((
                            std::mem::take(&mut cur_sheet_name),
                            std::mem::take(&mut cur_rows),
                        ));
                    }
                    _ => {}
                },
            }
        }

        let mut md = String::new();
        let mut total_rows = 0usize;
        for (name, rows) in &sheets {
            total_rows += rows.len();
            md.push_str(&format!("# {name}\n\n"));
            if rows.is_empty() {
                continue;
            }
            let width = rows.iter().map(Vec::len).max().unwrap_or(0);
            if width == 0 {
                continue;
            }
            let pad = |r: &[String]| -> Vec<String> {
                (0..width)
                    .map(|i| r.get(i).cloned().unwrap_or_default().replace('|', "\\|"))
                    .collect()
            };
            md.push_str("| ");
            md.push_str(&pad(&rows[0]).join(" | "));
            md.push_str(" |\n| ");
            md.push_str(&vec!["---"; width].join(" | "));
            md.push_str(" |\n");
            for r in &rows[1..] {
                md.push_str("| ");
                md.push_str(&pad(r).join(" | "));
                md.push_str(" |\n");
            }
            md.push('\n');
        }

        let mut metadata = BTreeMap::new();
        metadata.insert("sheets".into(), sheets.len().to_string());
        metadata.insert("rows".into(), total_rows.to_string());
        Ok(RawConversion {
            converter: self.id(),
            format: "ods".into(),
            title: sheets.first().map(|(n, _)| n.clone()),
            metadata,
            markdown: md.trim().to_string(),
        })
    }
}

struct PptxConverter;
impl DocumentConverter for PptxConverter {
    fn id(&self) -> &'static str { "pptx" }
    fn supports(&self, ext: &str, _bytes: &[u8]) -> bool { ext == "pptx" }
    fn convert(&self, _filename: Option<&str>, _ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let md = pptx_to_markdown(bytes)?;
        Ok(RawConversion {
            converter: self.id(),
            format: "pptx".into(),
            title: None,
            metadata: BTreeMap::new(),
            markdown: md,
        })
    }
}

struct CsvConverter;
impl DocumentConverter for CsvConverter {
    fn id(&self) -> &'static str { "csv" }
    fn supports(&self, ext: &str, _bytes: &[u8]) -> bool { ext == "csv" }
    fn convert(&self, _filename: Option<&str>, _ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let rows = parse_csv(&String::from_utf8_lossy(bytes));
        let mut md = String::new();
        if let Some((hdr, body)) = rows.split_first() {
            md.push_str("| ");
            md.push_str(&hdr.join(" | "));
            md.push_str(" |\n| ");
            md.push_str(&vec!["---"; hdr.len()].join(" | "));
            md.push_str(" |\n");
            for r in body {
                md.push_str("| ");
                md.push_str(&r.join(" | "));
                md.push_str(" |\n");
            }
        }
        let mut metadata = BTreeMap::new();
        metadata.insert("rows".into(), rows.len().to_string());
        Ok(RawConversion {
            converter: self.id(),
            format: "csv".into(),
            title: None,
            metadata,
            markdown: md,
        })
    }
}

// ── EPUB E-Book Converter (Reuses OoxmlArchive + OPF Spine) ──────────────────

struct EpubConverter;
impl DocumentConverter for EpubConverter {
    fn id(&self) -> &'static str { "epub" }
    fn supports(&self, ext: &str, _bytes: &[u8]) -> bool { ext == "epub" }
    fn convert(&self, _filename: Option<&str>, _ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let archive = OoxmlArchiveView::from_bytes(bytes)?;
        let mut opf_path: Option<String> = None;

        if let Ok(container_xml) = archive.read_entry_utf8("META-INF/container.xml") {
            for ev in scan_xml_events(&container_xml) {
                if let XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } = ev
                    && local_name(name) == "rootfile"
                    && let Some(fp) = extract_xml_attr(attrs_raw, "full-path")
                {
                    opf_path = Some(fp.trim_start_matches('/').to_string());
                    break;
                }
            }
        }
        let opf_path = opf_path.or_else(|| {
            archive
                .entry_names()
                .into_iter()
                .find(|n| n.ends_with(".opf"))
                .cloned()
        });

        let mut title: Option<String> = None;
        let mut author: Option<String> = None;
        let mut chapter_paths: Vec<String> = Vec::new();

        if let Some(ref opf) = opf_path
            && let Ok(opf_xml) = archive.read_entry_utf8(opf)
        {
            let opf_dir = match opf.rsplit_once('/') {
                Some((d, _)) => format!("{d}/"),
                None => String::new(),
            };
            let mut manifest: HashMap<String, String> = HashMap::new();
            let mut spine_ids: Vec<String> = Vec::new();
            let mut active_tag = "";

            for ev in scan_xml_events(&opf_xml) {
                match ev {
                    XmlEvent::StartTag { name, attrs_raw } | XmlEvent::EmptyTag { name, attrs_raw } => {
                        let ln = local_name(name);
                        active_tag = ln;
                        match ln {
                            "item" => {
                                if let (Some(id), Some(href)) = (
                                    extract_xml_attr(attrs_raw, "id"),
                                    extract_xml_attr(attrs_raw, "href"),
                                ) {
                                    manifest.insert(
                                        id,
                                        format!("{opf_dir}{}", href.trim_start_matches('/')),
                                    );
                                }
                            }
                            "itemref" => {
                                if let Some(idref) = extract_xml_attr(attrs_raw, "idref") {
                                    spine_ids.push(idref);
                                }
                            }
                            _ => {}
                        }
                    }
                    XmlEvent::Text(raw) => {
                        let text = decode_xml_entities(raw).trim().to_string();
                        if !text.is_empty() {
                            match active_tag {
                                "title" if title.is_none() => title = Some(text),
                                "creator" if author.is_none() => author = Some(text),
                                _ => {}
                            }
                        }
                    }
                    XmlEvent::EndTag { .. } => active_tag = "",
                }
            }

            for idref in spine_ids {
                if let Some(href) = manifest.get(&idref) {
                    chapter_paths.push(href.clone());
                }
            }
        }

        // Fallback if spine was missing: iterate sorted XHTML/HTML entries
        if chapter_paths.is_empty() {
            chapter_paths = archive
                .entry_names()
                .into_iter()
                .filter(|n| {
                    let l = n.to_ascii_lowercase();
                    l.ends_with(".xhtml") || l.ends_with(".html") || l.ends_with(".htm")
                })
                .cloned()
                .collect();
            chapter_paths.sort();
        }

        let mut md = String::new();
        if let Some(ref t) = title {
            md.push_str(&format!("# {t}\n\n"));
        }
        if let Some(ref a) = author {
            md.push_str(&format!("*By {a}*\n\n"));
        }

        let mut chapters_read = 0usize;
        for ch_path in &chapter_paths {
            if let Ok(xhtml) = archive.read_entry_utf8(ch_path) {
                let converted = html_to_markdown(&xhtml);
                if !converted.trim().is_empty() {
                    if chapters_read > 0 {
                        md.push_str("\n---\n\n");
                    }
                    md.push_str(converted.trim());
                    md.push_str("\n\n");
                    chapters_read += 1;
                }
            }
        }

        let mut metadata = BTreeMap::new();
        metadata.insert("chapters".into(), chapters_read.to_string());
        if let Some(ref a) = author {
            metadata.insert("author".into(), a.clone());
        }
        Ok(RawConversion {
            converter: self.id(),
            format: "epub".into(),
            title,
            metadata,
            markdown: md.trim().to_string(),
        })
    }
}

// ── ZIP Archive Converter ────────────────────────────────────────────────────

struct ZipConverter;
impl DocumentConverter for ZipConverter {
    fn id(&self) -> &'static str { "zip" }
    fn supports(&self, ext: &str, bytes: &[u8]) -> bool {
        ext == "zip" || (ext.is_empty() && bytes.starts_with(b"PK\x03\x04"))
    }
    fn convert(&self, _filename: Option<&str>, _ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let digest = digest_zip_archive_bytes(bytes, Some(3))?;
        let mut md = format!(
            "# Archive Digest ({} files, {} nested archives)\n\n",
            digest.total_files, digest.nested_archives
        );
        for entry in &digest.entries {
            md.push_str(&format!(
                "## `{}` (`{}`, {} bytes)\n\n{}\n\n",
                entry.path, entry.format, entry.bytes, entry.preview
            ));
        }
        let mut metadata = BTreeMap::new();
        metadata.insert("total_files".into(), digest.total_files.to_string());
        metadata.insert("nested_archives".into(), digest.nested_archives.to_string());
        Ok(RawConversion {
            converter: self.id(),
            format: "zip".into(),
            title: Some("ZIP Archive Digest".into()),
            metadata,
            markdown: md.trim().to_string(),
        })
    }
}

// ── Jupyter Notebook `.ipynb` Converter ──────────────────────────────────────

struct IpynbConverter;
impl DocumentConverter for IpynbConverter {
    fn id(&self) -> &'static str { "ipynb" }
    fn supports(&self, ext: &str, _bytes: &[u8]) -> bool { ext == "ipynb" }
    fn convert(&self, _filename: Option<&str>, _ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let root: Value = serde_json::from_slice(bytes).map_err(|e| {
            ZCraftError::format(
                format!("invalid Jupyter `.ipynb` JSON: {e}"),
                "Verify the notebook file is valid JSON following the nbformat schema.",
            )
        })?;
        let lang = root
            .pointer("/metadata/kernelspec/language")
            .or_else(|| root.pointer("/metadata/language_info/name"))
            .and_then(Value::as_str)
            .unwrap_or("python");
        let cells = root
            .get("cells")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut md = String::new();
        let mut code_cells = 0usize;
        let mut markdown_cells = 0usize;

        for (idx, cell) in cells.iter().enumerate() {
            let cell_type = cell
                .get("cell_type")
                .and_then(Value::as_str)
                .unwrap_or("raw");
            let source = join_json_lines(cell.get("source"));
            if source.trim().is_empty() {
                continue;
            }
            match cell_type {
                "markdown" => {
                    markdown_cells += 1;
                    md.push_str(source.trim());
                    md.push_str("\n\n");
                }
                "code" => {
                    code_cells += 1;
                    md.push_str(&format!("```{lang}\n{}\n```\n\n", source.trim_end()));
                    if let Some(outputs) = cell.get("outputs").and_then(Value::as_array) {
                        let mut out_buf = String::new();
                        for out in outputs {
                            if let Some(txt) = out.get("text") {
                                out_buf.push_str(&join_json_lines(Some(txt)));
                            } else if let Some(plain) = out
                                .get("data")
                                .and_then(|d| d.get("text/plain"))
                            {
                                out_buf.push_str(&join_json_lines(Some(plain)));
                                out_buf.push('\n');
                            } else if let Some(ename) = out.get("ename").and_then(Value::as_str) {
                                let evalue = out.get("evalue").and_then(Value::as_str).unwrap_or("");
                                out_buf.push_str(&format!("Error ({ename}): {evalue}\n"));
                            }
                        }
                        let trimmed_out = out_buf.trim();
                        if !trimmed_out.is_empty() {
                            let clipped: String = trimmed_out.chars().take(1200).collect();
                            md.push_str(&format!(
                                "Output (cell {}):\n```text\n{clipped}\n```\n\n",
                                idx + 1
                            ));
                        }
                    }
                }
                _ => {
                    md.push_str(&format!("```text\n{}\n```\n\n", source.trim_end()));
                }
            }
        }

        let mut metadata = BTreeMap::new();
        metadata.insert("language".into(), lang.to_string());
        metadata.insert("code_cells".into(), code_cells.to_string());
        metadata.insert("markdown_cells".into(), markdown_cells.to_string());
        Ok(RawConversion {
            converter: self.id(),
            format: "ipynb".into(),
            title: None,
            metadata,
            markdown: md.trim().to_string(),
        })
    }
}

fn join_json_lines(val: Option<&Value>) -> String {
    match val {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

// ── RFC-5322 Email `.eml` Converter ──────────────────────────────────────────

struct EmlConverter;
impl DocumentConverter for EmlConverter {
    fn id(&self) -> &'static str { "eml" }
    fn supports(&self, ext: &str, _bytes: &[u8]) -> bool { ext == "eml" }
    fn convert(&self, _filename: Option<&str>, _ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let raw = String::from_utf8_lossy(bytes);
        let normalized = raw.replace("\r\n", "\n");
        let (header_block, body_block) = normalized
            .split_once("\n\n")
            .unwrap_or((normalized.as_str(), ""));

        // Unfold RFC-5322 folded headers (continuation lines starting with space/tab)
        let mut headers: BTreeMap<String, String> = BTreeMap::new();
        let mut last_key: Option<String> = None;
        for line in header_block.lines() {
            if (line.starts_with(' ') || line.starts_with('\t'))
                && let Some(ref k) = last_key
            {
                if let Some(slot) = headers.get_mut(k) {
                    slot.push(' ');
                    slot.push_str(line.trim());
                }
            } else if let Some((k, v)) = line.split_once(':') {
                let key = k.trim().to_ascii_lowercase();
                headers.insert(key.clone(), v.trim().to_string());
                last_key = Some(key);
            }
        }

        let subject = headers.get("subject").cloned();
        let from = headers.get("from").cloned().unwrap_or_default();
        let to = headers.get("to").cloned().unwrap_or_default();
        let date = headers.get("date").cloned().unwrap_or_default();
        let content_type = headers
            .get("content-type")
            .cloned()
            .unwrap_or_else(|| "text/plain".into());
        let cte = headers
            .get("content-transfer-encoding")
            .cloned()
            .unwrap_or_default();

        let body_md = extract_mime_body(body_block, &content_type, &cte);

        let mut md = String::new();
        if let Some(ref s) = subject {
            md.push_str(&format!("# {s}\n\n"));
        }
        if !from.is_empty() {
            md.push_str(&format!("- **From:** {from}\n"));
        }
        if !to.is_empty() {
            md.push_str(&format!("- **To:** {to}\n"));
        }
        if !date.is_empty() {
            md.push_str(&format!("- **Date:** {date}\n"));
        }
        md.push_str("\n");
        md.push_str(body_md.trim());

        let mut metadata = BTreeMap::new();
        if !from.is_empty() {
            metadata.insert("from".into(), from);
        }
        if !to.is_empty() {
            metadata.insert("to".into(), to);
        }
        if !date.is_empty() {
            metadata.insert("date".into(), date);
        }

        Ok(RawConversion {
            converter: self.id(),
            format: "eml".into(),
            title: subject,
            metadata,
            markdown: md.trim().to_string(),
        })
    }
}

fn extract_mime_body(body: &str, content_type: &str, cte: &str) -> String {
    let ct_low = content_type.to_ascii_lowercase();
    if ct_low.contains("multipart/")
        && let Some(boundary) = extract_mime_boundary(content_type)
    {
        let delim = format!("--{boundary}");
        let mut plain_part: Option<String> = None;
        let mut html_part: Option<String> = None;

        for chunk in body.split(&delim).skip(1) {
            let trimmed = chunk.trim_start_matches('\n');
            if trimmed.starts_with("--") {
                break;
            }
            let Some((p_hdrs, p_body)) = trimmed.split_once("\n\n") else {
                continue;
            };
            let mut p_ct = "text/plain".to_string();
            let mut p_cte = String::new();
            for line in p_hdrs.lines() {
                if let Some((k, v)) = line.split_once(':') {
                    match k.trim().to_ascii_lowercase().as_str() {
                        "content-type" => p_ct = v.trim().to_string(),
                        "content-transfer-encoding" => p_cte = v.trim().to_string(),
                        _ => {}
                    }
                }
            }
            let p_ct_low = p_ct.to_ascii_lowercase();
            match (
                p_ct_low.contains("multipart/"),
                p_ct_low.contains("text/plain"),
                p_ct_low.contains("text/html"),
            ) {
                (true, _, _) => {
                    let nested = extract_mime_body(p_body, &p_ct, &p_cte);
                    if !nested.trim().is_empty() && plain_part.is_none() {
                        plain_part = Some(nested);
                    }
                }
                (false, true, _) if plain_part.is_none() => {
                    plain_part = Some(decode_mime_transfer(p_body, &p_cte));
                }
                (false, false, true) if html_part.is_none() => {
                    html_part = Some(html_to_markdown(&decode_mime_transfer(p_body, &p_cte)));
                }
                _ => {}
            }
        }
        if let Some(p) = plain_part {
            return p;
        }
        if let Some(h) = html_part {
            return h;
        }
    }

    let decoded = decode_mime_transfer(body, cte);
    if ct_low.contains("text/html") {
        html_to_markdown(&decoded)
    } else {
        decoded
    }
}

fn extract_mime_boundary(content_type: &str) -> Option<String> {
    let low = content_type.to_ascii_lowercase();
    let idx = low.find("boundary=")?;
    let rest = content_type[idx + "boundary=".len()..].trim();
    if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"')?;
        Some(quoted[..end].to_string())
    } else {
        let end = rest.find(';').unwrap_or(rest.len());
        Some(rest[..end].trim().to_string())
    }
}

fn decode_mime_transfer(raw: &str, cte: &str) -> String {
    match cte.trim().to_ascii_lowercase().as_str() {
        "quoted-printable" => decode_quoted_printable(raw),
        "base64" => {
            let compact: String = raw.chars().filter(|c| !c.is_ascii_whitespace()).collect();
            decode_base64_simple(&compact)
                .map(|b| String::from_utf8_lossy(&b).into_owned())
                .unwrap_or_else(|| raw.to_string())
        }
        _ => raw.to_string(),
    }
}

fn decode_quoted_printable(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'=' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 2;
                continue;
            }
            if i + 2 < bytes.len()
                && let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2]))
            {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Compile-time O(1) RFC-4648 Base64 decode LUT (`-1` = invalid/skip, `-2` = `=` padding).
const BASE64_DECODE_LUT: [i8; 128] = {
    let mut lut = [-1i8; 128];
    let mut i = 0usize;
    while i < 26 {
        lut[b'A' as usize + i] = i as i8;
        lut[b'a' as usize + i] = (26 + i) as i8;
        i += 1;
    }
    let mut d = 0usize;
    while d < 10 {
        lut[b'0' as usize + d] = (52 + d) as i8;
        d += 1;
    }
    lut[b'+' as usize] = 62;
    lut[b'/' as usize] = 63;
    lut[b'=' as usize] = -2;
    lut
};

fn decode_base64_simple(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;
    for b in s.bytes() {
        let code = BASE64_DECODE_LUT.get(usize::from(b)).copied().unwrap_or(-1);
        match code {
            -2 => break,
            c if c < 0 => continue,
            val => {
                buf = (buf << 6) | (val as u32);
                bits += 6;
                if bits >= 8 {
                    bits -= 8;
                    out.push(((buf >> bits) & 0xFF) as u8);
                }
            }
        }
    }
    Some(out)
}

// ── HTML / XHTML / RSS / Atom Zero-Regex Stack FSM Converter ─────────────────

struct FeedAndHtmlConverter;
impl DocumentConverter for FeedAndHtmlConverter {
    fn id(&self) -> &'static str { "html_feed" }
    fn supports(&self, ext: &str, bytes: &[u8]) -> bool {
        if matches!(ext, "html" | "htm" | "xhtml" | "rss" | "atom" | "xml") {
            return true;
        }
        let head = String::from_utf8_lossy(&bytes[..bytes.len().min(256)]).to_ascii_lowercase();
        head.contains("<html") || head.contains("<!doctype html") || head.contains("<rss") || head.contains("<feed")
    }
    fn convert(&self, _filename: Option<&str>, ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let raw = String::from_utf8_lossy(bytes);
        let head = raw.chars().take(512).collect::<String>().to_ascii_lowercase();
        let is_feed = matches!(ext, "rss" | "atom")
            || head.contains("<rss")
            || head.contains("<feed")
            || head.contains("<channel>");

        if is_feed {
            let (title, count, md) = feed_xml_to_markdown(&raw);
            let mut metadata = BTreeMap::new();
            metadata.insert("items".into(), count.to_string());
            return Ok(RawConversion {
                converter: "rss_atom",
                format: if head.contains("<feed") { "atom" } else { "rss" }.into(),
                title,
                metadata,
                markdown: md,
            });
        }

        let title = extract_html_title(&raw);
        let md = html_to_markdown(&raw);
        Ok(RawConversion {
            converter: "html",
            format: "html".into(),
            title,
            metadata: BTreeMap::new(),
            markdown: md,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FeedField {
    None,
    Title,
    Link,
    Date,
    Description,
}

fn feed_xml_to_markdown(xml: &str) -> (Option<String>, usize, String) {
    let mut feed_title: Option<String> = None;
    let mut in_item = false;
    let mut cur_field = FeedField::None;
    let mut item_title = String::new();
    let mut item_link = String::new();
    let mut item_date = String::new();
    let mut item_desc = String::new();
    let mut items: Vec<(String, String, String, String)> = Vec::new();

    for ev in scan_xml_events(xml) {
        match ev {
            XmlEvent::StartTag { name, attrs_raw } => {
                let ln = local_name(name).to_ascii_lowercase();
                match ln.as_str() {
                    "item" | "entry" => {
                        in_item = true;
                        item_title.clear();
                        item_link.clear();
                        item_date.clear();
                        item_desc.clear();
                    }
                    "link" => {
                        if in_item && let Some(href) = extract_xml_attr(attrs_raw, "href") {
                            item_link = href;
                        }
                        cur_field = FeedField::Link;
                    }
                    "title" => cur_field = FeedField::Title,
                    "pubdate" | "published" | "updated" => cur_field = FeedField::Date,
                    "description" | "summary" | "content" => cur_field = FeedField::Description,
                    _ => cur_field = FeedField::None,
                }
            }
            XmlEvent::EmptyTag { name, attrs_raw } => {
                if in_item
                    && local_name(name).eq_ignore_ascii_case("link")
                    && let Some(href) = extract_xml_attr(attrs_raw, "href")
                {
                    item_link = href;
                }
            }
            XmlEvent::Text(raw) => {
                let decoded = decode_xml_entities(raw);
                match (in_item, cur_field) {
                    (true, FeedField::Title) => item_title.push_str(&decoded),
                    (true, FeedField::Link) if item_link.is_empty() => {
                        item_link.push_str(decoded.trim());
                    }
                    (true, FeedField::Date) => item_date.push_str(decoded.trim()),
                    (true, FeedField::Description) => item_desc.push_str(&decoded),
                    (false, FeedField::Title) if feed_title.is_none() => {
                        let t = decoded.trim().to_string();
                        if !t.is_empty() {
                            feed_title = Some(t);
                        }
                    }
                    _ => {}
                }
            }
            XmlEvent::EndTag { name } => {
                if matches!(local_name(name).to_ascii_lowercase().as_str(), "item" | "entry")
                    && in_item
                {
                    in_item = false;
                    items.push((
                        item_title.trim().to_string(),
                        item_link.trim().to_string(),
                        item_date.trim().to_string(),
                        html_to_markdown(&item_desc),
                    ));
                }
                cur_field = FeedField::None;
            }
        }
    }

    let mut md = String::new();
    if let Some(ref ft) = feed_title {
        md.push_str(&format!("# {ft}\n\n"));
    }
    for (t, link, dt, desc) in &items {
        if !link.is_empty() {
            md.push_str(&format!("## [{t}]({link})\n"));
        } else {
            md.push_str(&format!("## {t}\n"));
        }
        if !dt.is_empty() {
            md.push_str(&format!("*{dt}*\n"));
        }
        if !desc.trim().is_empty() {
            md.push_str(&format!("\n{}\n\n", desc.trim()));
        } else {
            md.push('\n');
        }
    }
    (feed_title, items.len(), md.trim().to_string())
}

fn extract_html_title(html: &str) -> Option<String> {
    let mut in_title = false;
    let mut buf = String::new();
    for ev in scan_xml_events(html) {
        match ev {
            XmlEvent::StartTag { name, .. } if local_name(name).eq_ignore_ascii_case("title") => {
                in_title = true;
            }
            XmlEvent::EndTag { name } if local_name(name).eq_ignore_ascii_case("title") => break,
            XmlEvent::Text(raw) if in_title => buf.push_str(&decode_xml_entities(raw)),
            _ => {}
        }
    }
    let clean = collapse_inline_ws(&buf);
    (!clean.is_empty()).then_some(clean)
}

/// Deterministic zero-regex HTML/XHTML -> Clean Markdown converter built over `scan_xml_events`.
pub fn html_to_markdown(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 2);
    let mut skip_depth = 0usize;
    let mut in_pre = false;
    let mut in_code = false;
    let mut in_blockquote = false;
    let mut ol_counter: Option<usize> = None;
    let mut pending_href: Option<String> = None;
    let mut link_buf = String::new();
    let mut in_table = false;
    let mut table_rows: Vec<Vec<String>> = Vec::new();
    let mut cur_row: Vec<String> = Vec::new();
    let mut cur_cell = String::new();
    let mut in_cell = false;

    for ev in scan_xml_events(html) {
        match ev {
            XmlEvent::StartTag { name, attrs_raw } => {
                let tag = local_name(name).to_ascii_lowercase();
                if matches!(tag.as_str(), "script" | "style" | "noscript" | "head" | "svg") {
                    skip_depth += 1;
                    continue;
                }
                if skip_depth > 0 {
                    continue;
                }
                match tag.as_str() {
                    "h1" => push_block_prefix(&mut out, "# "),
                    "h2" => push_block_prefix(&mut out, "## "),
                    "h3" => push_block_prefix(&mut out, "### "),
                    "h4" => push_block_prefix(&mut out, "#### "),
                    "h5" => push_block_prefix(&mut out, "##### "),
                    "h6" => push_block_prefix(&mut out, "###### "),
                    "p" | "div" | "section" | "article" => ensure_blank_line(&mut out),
                    "br" => out.push('\n'),
                    "hr" => {
                        ensure_blank_line(&mut out);
                        out.push_str("---\n\n");
                    }
                    "blockquote" => {
                        in_blockquote = true;
                        ensure_blank_line(&mut out);
                        out.push_str("> ");
                    }
                    "ul" => {
                        ol_counter = None;
                        ensure_blank_line(&mut out);
                    }
                    "ol" => {
                        ol_counter = Some(0);
                        ensure_blank_line(&mut out);
                    }
                    "li" => {
                        if !out.ends_with('\n') && !out.is_empty() {
                            out.push('\n');
                        }
                        if let Some(ref mut c) = ol_counter {
                            *c += 1;
                            out.push_str(&format!("{c}. "));
                        } else {
                            out.push_str("- ");
                        }
                    }
                    "pre" => {
                        in_pre = true;
                        ensure_blank_line(&mut out);
                        out.push_str("```\n");
                    }
                    "code" if !in_pre => {
                        in_code = true;
                        if in_cell {
                            cur_cell.push('`');
                        } else {
                            out.push('`');
                        }
                    }
                    "strong" | "b" => {
                        if !in_cell {
                            out.push_str("**");
                        }
                    }
                    "em" | "i" => {
                        if !in_cell {
                            out.push('*');
                        }
                    }
                    "a" => {
                        pending_href = extract_xml_attr(attrs_raw, "href");
                        link_buf.clear();
                    }
                    "table" => {
                        in_table = true;
                        table_rows.clear();
                    }
                    "tr" if in_table => cur_row.clear(),
                    "td" | "th" if in_table => {
                        in_cell = true;
                        cur_cell.clear();
                    }
                    _ => {}
                }
            }
            XmlEvent::EmptyTag { name, .. } => {
                if skip_depth > 0 {
                    continue;
                }
                match local_name(name).to_ascii_lowercase().as_str() {
                    "br" => out.push('\n'),
                    "hr" => {
                        ensure_blank_line(&mut out);
                        out.push_str("---\n\n");
                    }
                    _ => {}
                }
            }
            XmlEvent::Text(raw) => {
                if skip_depth > 0 {
                    continue;
                }
                let decoded = decode_xml_entities(raw);
                if in_pre {
                    out.push_str(&decoded);
                } else {
                    let clean = collapse_inline_ws(&decoded);
                    if clean.is_empty() {
                        continue;
                    }
                    if pending_href.is_some() {
                        if !link_buf.is_empty() {
                            link_buf.push(' ');
                        }
                        link_buf.push_str(&clean);
                    } else if in_cell {
                        if !cur_cell.is_empty() {
                            cur_cell.push(' ');
                        }
                        cur_cell.push_str(&clean);
                    } else {
                        if !out.is_empty()
                            && !out.ends_with('\n')
                            && !out.ends_with(' ')
                            && !out.ends_with('`')
                            && !out.ends_with('*')
                            && !out.ends_with('(')
                        {
                            out.push(' ');
                        }
                        out.push_str(&clean);
                    }
                }
            }
            XmlEvent::EndTag { name } => {
                let tag = local_name(name).to_ascii_lowercase();
                if matches!(tag.as_str(), "script" | "style" | "noscript" | "head" | "svg") {
                    skip_depth = skip_depth.saturating_sub(1);
                    continue;
                }
                if skip_depth > 0 {
                    continue;
                }
                match tag.as_str() {
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "p" => {
                        out.push_str("\n\n");
                    }
                    "blockquote" => {
                        in_blockquote = false;
                        out.push_str("\n\n");
                    }
                    "ul" | "ol" => {
                        ol_counter = None;
                        out.push('\n');
                    }
                    "li" => {
                        if !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                    "pre" => {
                        in_pre = false;
                        if !out.ends_with('\n') {
                            out.push('\n');
                        }
                        out.push_str("```\n\n");
                    }
                    "code" if in_code => {
                        in_code = false;
                        if in_cell {
                            cur_cell.push('`');
                        } else {
                            out.push('`');
                        }
                    }
                    "strong" | "b" => {
                        if !in_cell {
                            out.push_str("**");
                        }
                    }
                    "em" | "i" => {
                        if !in_cell {
                            out.push('*');
                        }
                    }
                    "a" => {
                        let href = pending_href.take();
                        let label = link_buf.trim().to_string();
                        link_buf.clear();
                        let rendered = match (label.is_empty(), href) {
                            (false, Some(h)) if !h.trim().is_empty() && !h.starts_with("javascript:") => {
                                format!("[{label}]({})", h.trim())
                            }
                            (false, _) => label,
                            (true, _) => String::new(),
                        };
                        if !rendered.is_empty() {
                            if in_cell {
                                if !cur_cell.is_empty() {
                                    cur_cell.push(' ');
                                }
                                cur_cell.push_str(&rendered);
                            } else {
                                if !out.is_empty() && !out.ends_with('\n') && !out.ends_with(' ') {
                                    out.push(' ');
                                }
                                out.push_str(&rendered);
                            }
                        }
                    }
                    "td" | "th" if in_cell => {
                        in_cell = false;
                        cur_row.push(cur_cell.trim().replace('|', "\\|"));
                        cur_cell.clear();
                    }
                    "tr" if in_table => {
                        if !cur_row.is_empty() {
                            table_rows.push(std::mem::take(&mut cur_row));
                        }
                    }
                    "table" if in_table => {
                        in_table = false;
                        if let Some((hdr, body)) = table_rows.split_first() {
                            ensure_blank_line(&mut out);
                            out.push_str("| ");
                            out.push_str(&hdr.join(" | "));
                            out.push_str(" |\n| ");
                            out.push_str(&vec!["---"; hdr.len()].join(" | "));
                            out.push_str(" |\n");
                            for r in body {
                                out.push_str("| ");
                                out.push_str(&r.join(" | "));
                                out.push_str(" |\n");
                            }
                            out.push('\n');
                        }
                        table_rows.clear();
                    }
                    _ => {}
                }
            }
        }
    }
    let _ = in_blockquote;
    normalize_markdown_newlines(&out)
}

fn push_block_prefix(out: &mut String, prefix: &str) {
    ensure_blank_line(out);
    out.push_str(prefix);
}

fn ensure_blank_line(out: &mut String) {
    if out.is_empty() {
        return;
    }
    if out.ends_with("\n\n") {
        return;
    }
    if out.ends_with('\n') {
        out.push('\n');
    } else {
        out.push_str("\n\n");
    }
}

fn collapse_inline_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = true;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out.trim().to_string()
}

fn normalize_markdown_newlines(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut blank_run = 0usize;
    for line in raw.lines() {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            blank_run += 1;
            if blank_run <= 1 && !out.is_empty() {
                out.push('\n');
            }
        } else {
            blank_run = 0;
            out.push_str(trimmed);
            out.push('\n');
        }
    }
    out.trim().to_string()
}

// ── Pure-Rust Binary Image Header & EXIF Metadata Extractor ──────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ImageMagicFormat {
    Png,
    Jpeg,
    Webp,
    Gif,
}

impl ImageMagicFormat {
    fn detect(bytes: &[u8]) -> Option<Self> {
        match bytes {
            b if b.starts_with(b"\x89PNG\r\n\x1a\n") => Some(Self::Png),
            b if b.starts_with(&[0xFF, 0xD8, 0xFF]) => Some(Self::Jpeg),
            b if b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" => Some(Self::Webp),
            b if b.starts_with(b"GIF8") => Some(Self::Gif),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpeg",
            Self::Webp => "webp",
            Self::Gif => "gif",
        }
    }
}

struct ImageMetadataConverter;
impl DocumentConverter for ImageMetadataConverter {
    fn id(&self) -> &'static str { "image_meta" }
    fn supports(&self, ext: &str, bytes: &[u8]) -> bool {
        matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "gif")
            || ImageMagicFormat::detect(bytes).is_some()
    }
    fn convert(&self, filename: Option<&str>, ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let mut metadata = BTreeMap::new();
        metadata.insert("bytes".into(), bytes.len().to_string());

        let fmt = match ImageMagicFormat::detect(bytes) {
            Some(ImageMagicFormat::Png) => {
                extract_png_meta(bytes, &mut metadata);
                ImageMagicFormat::Png.as_str()
            }
            Some(ImageMagicFormat::Jpeg) => {
                extract_jpeg_exif_meta(bytes, &mut metadata);
                ImageMagicFormat::Jpeg.as_str()
            }
            Some(ImageMagicFormat::Webp) => {
                extract_webp_meta(bytes, &mut metadata);
                ImageMagicFormat::Webp.as_str()
            }
            Some(ImageMagicFormat::Gif) => {
                if bytes.len() >= 10 {
                    metadata.insert(
                        "width_px".into(),
                        u16::from_le_bytes([bytes[6], bytes[7]]).to_string(),
                    );
                    metadata.insert(
                        "height_px".into(),
                        u16::from_le_bytes([bytes[8], bytes[9]]).to_string(),
                    );
                }
                ImageMagicFormat::Gif.as_str()
            }
            None => ext,
        };

        let label = filename.unwrap_or("image");
        let mut md = format!("# Image Metadata: `{label}` ({})\n\n", fmt.to_ascii_uppercase());
        for (k, v) in &metadata {
            md.push_str(&format!("- **{k}:** {v}\n"));
        }

        Ok(RawConversion {
            converter: self.id(),
            format: fmt.to_string(),
            title: Some(format!("Image Metadata ({})", fmt.to_ascii_uppercase())),
            metadata,
            markdown: md.trim().to_string(),
        })
    }
}

fn extract_png_meta(bytes: &[u8], out: &mut BTreeMap<String, String>) {
    if bytes.len() >= 24 && &bytes[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        out.insert("width_px".into(), w.to_string());
        out.insert("height_px".into(), h.to_string());
        if bytes.len() >= 26 {
            out.insert("bit_depth".into(), bytes[24].to_string());
            out.insert("color_type".into(), bytes[25].to_string());
        }
    }
    // Walk PNG chunks to harvest `tEXt` metadata entries cleanly
    let mut pos = 8usize;
    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(len);
        if data_end + 4 > bytes.len() {
            break;
        }
        if kind == b"tEXt" {
            let payload = &bytes[data_start..data_end];
            if let Some(nul) = payload.iter().position(|&b| b == 0) {
                let k = String::from_utf8_lossy(&payload[..nul]).trim().to_string();
                let v = String::from_utf8_lossy(&payload[nul + 1..]).trim().to_string();
                if !k.is_empty() && !v.is_empty() {
                    out.insert(format!("png_{}", k.to_ascii_lowercase()), v);
                }
            }
        } else if kind == b"IEND" {
            break;
        }
        pos = data_end + 4;
    }
}

fn extract_jpeg_exif_meta(bytes: &[u8], out: &mut BTreeMap<String, String>) {
    let mut pos = 2usize;
    while pos + 4 <= bytes.len() {
        if bytes[pos] != 0xFF {
            pos += 1;
            continue;
        }
        while pos < bytes.len() && bytes[pos] == 0xFF {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let marker = bytes[pos];
        pos += 1;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if pos + 2 > bytes.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]) as usize;
        if seg_len < 2 || pos + seg_len > bytes.len() {
            break;
        }
        let seg = &bytes[pos + 2..pos + seg_len];

        // SOF0 / SOF1 / SOF2 frame dimensions
        if matches!(marker, 0xC0 | 0xC1 | 0xC2) && seg.len() >= 5 {
            let h = u16::from_be_bytes([seg[1], seg[2]]);
            let w = u16::from_be_bytes([seg[3], seg[4]]);
            out.insert("width_px".into(), w.to_string());
            out.insert("height_px".into(), h.to_string());
        }
        // APP1 EXIF TIFF IFD0
        if marker == 0xE1 && seg.len() > 14 && &seg[0..6] == b"Exif\0\0" {
            parse_tiff_ifd0(&seg[6..], out);
        }
        pos += seg_len;
    }
}

fn parse_tiff_ifd0(tiff: &[u8], out: &mut BTreeMap<String, String>) {
    if tiff.len() < 8 {
        return;
    }
    let little = match &tiff[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return,
    };
    let read_u16 = |off: usize| -> Option<u16> {
        let s = tiff.get(off..off + 2)?;
        Some(if little {
            u16::from_le_bytes([s[0], s[1]])
        } else {
            u16::from_be_bytes([s[0], s[1]])
        })
    };
    let read_u32 = |off: usize| -> Option<u32> {
        let s = tiff.get(off..off + 4)?;
        Some(if little {
            u32::from_le_bytes([s[0], s[1], s[2], s[3]])
        } else {
            u32::from_be_bytes([s[0], s[1], s[2], s[3]])
        })
    };

    let Some(ifd_off) = read_u32(4).map(|v| v as usize) else { return };
    let Some(entry_count) = read_u16(ifd_off).map(usize::from) else { return };

    for idx in 0..entry_count.min(64) {
        let e_off = ifd_off + 2 + idx * 12;
        let (Some(tag), Some(dtype), Some(count)) = (
            read_u16(e_off),
            read_u16(e_off + 2),
            read_u32(e_off + 4).map(|v| v as usize),
        ) else {
            break;
        };

        let Some(key) = lookup_exif_ifd0_tag(tag) else {
            continue;
        };

        match dtype {
            2 if count > 0 => {
                // ASCII string
                let val_slice = if count <= 4 {
                    tiff.get(e_off + 8..e_off + 8 + count)
                } else {
                    read_u32(e_off + 8)
                        .map(|o| o as usize)
                        .and_then(|o| tiff.get(o..o + count))
                };
                if let Some(raw_bytes) = val_slice {
                    let s = String::from_utf8_lossy(raw_bytes)
                        .trim_matches('\0')
                        .trim()
                        .to_string();
                    if !s.is_empty() {
                        out.insert(key.into(), s);
                    }
                }
            }
            3 => {
                if let Some(v) = read_u16(e_off + 8) {
                    out.insert(key.into(), v.to_string());
                }
            }
            _ => {}
        }
    }
}

fn extract_webp_meta(bytes: &[u8], out: &mut BTreeMap<String, String>) {
    if bytes.len() >= 30 && &bytes[12..16] == b"VP8X" {
        let w = 1 + (u32::from(bytes[24]) | (u32::from(bytes[25]) << 8) | (u32::from(bytes[26]) << 16));
        let h = 1 + (u32::from(bytes[27]) | (u32::from(bytes[28]) << 8) | (u32::from(bytes[29]) << 16));
        out.insert("width_px".into(), w.to_string());
        out.insert("height_px".into(), h.to_string());
    }
}

// ── Plain Text / Structured Fallback Converter ───────────────────────────────

struct PlainTextConverter;
impl DocumentConverter for PlainTextConverter {
    fn id(&self) -> &'static str { "plain_text" }
    fn supports(&self, _ext: &str, _bytes: &[u8]) -> bool { true }
    fn convert(&self, _filename: Option<&str>, ext: &str, bytes: &[u8]) -> ZCraftResult<RawConversion> {
        let text = String::from_utf8_lossy(bytes).into_owned();
        let fmt = if ext.is_empty() { "txt" } else { ext }.to_string();
        Ok(RawConversion {
            converter: self.id(),
            format: fmt,
            title: None,
            metadata: BTreeMap::new(),
            markdown: text,
        })
    }
}
