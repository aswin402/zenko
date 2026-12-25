//! Pure-Rust, zero-regex structured local document extractors dispatched via
//! `zenko_core::DOC_FORMAT_REGISTRY`.
//!
//! Supported formats (zero external Python/Node/C dependencies):
//! - `.pdf` (reuses `crate::zsearch::pdf::extract_pdf_text`)
//! - `.ipynb` (Jupyter Notebook markdown, fenced code & bounded text outputs)
//! - `.docx`, `.pptx`, `.xlsx`, `.epub` (bounded pure-Rust ZIP reader via `flate2` + XML FSM)
//! - OpenAPI / Swagger `.json`, `.yaml`, `.yml` (returns `Ok(None)` for ordinary non-OpenAPI files)

use crate::html_md::html_to_readable_markdown;
use crate::zsearch::pdf::{extract_pdf_text, is_pdf_payload};
use flate2::read::DeflateDecoder;
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;
use zenko_core::{
    DOC_EXTRACT_MAX_ENTRY_UNCOMPRESSED_BYTES, DOC_EXTRACT_MAX_FILE_BYTES,
    DOC_EXTRACT_MAX_OUTPUT_CHARS, DOC_EXTRACT_MAX_ZIP_ENTRIES, Result, StructuredDocFormat,
    ZenkoError, detect_doc_format_by_extension,
};
use zenko_memory::{
    DocumentModalSummary, PageIndexConfig, PageIndexTree, extract_all_modalities,
};

#[derive(Debug, Clone)]
pub struct ExtractedLocalDocument {
    pub format: StructuredDocFormat,
    pub format_label: &'static str,
    pub markdown: String,
    pub bytes_read: usize,
    pub truncated: bool,
    pub page_index_toc: Option<String>,
    pub modal_summary: Option<DocumentModalSummary>,
}

/// Builds a `PageIndex` v2 hierarchical tree from extracted document Markdown.
pub fn build_document_page_index(title: &str, markdown: &str) -> PageIndexTree {
    let (tree, _) = PageIndexTree::from_markdown_with_config(
        title,
        markdown,
        &PageIndexConfig::default(),
    );
    tree
}

/// Extracts `RAG-Anything` tables (with numeric stats + CSV), LaTeX equations, and diagrams/figures
/// with `±1` surrounding narrative context from extracted document Markdown.
pub fn extract_document_modalities(markdown: &str) -> DocumentModalSummary {
    extract_all_modalities(markdown)
}

/// Attempts to extract structured Markdown from a local document path using `DOC_FORMAT_REGISTRY`.
/// Returns `Ok(None)` when the file should be read as ordinary source/text (including plain JSON/YAML
/// files that are not OpenAPI/Swagger specifications).
pub fn try_extract_local_document(
    path: &Path,
    bytes: &[u8],
    max_chars: usize,
) -> Result<Option<ExtractedLocalDocument>> {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return Ok(None);
    };
    let Some(desc) = detect_doc_format_by_extension(ext) else {
        return Ok(None);
    };
    if (bytes.len() as u64) > DOC_EXTRACT_MAX_FILE_BYTES {
        return Err(ZenkoError::Tool(format!(
            "document `{}` exceeds max extraction limit ({} bytes > {} bytes)",
            path.display(),
            bytes.len(),
            DOC_EXTRACT_MAX_FILE_BYTES
        )));
    }
    let cap = max_chars.clamp(512, DOC_EXTRACT_MAX_OUTPUT_CHARS);

    let extracted = match desc.format {
        StructuredDocFormat::Pdf => {
            if !is_pdf_payload(Some("application/pdf"), path.to_str().unwrap_or(""), bytes) {
                return Ok(None);
            }
            extract_pdf_text(bytes, cap)
        }
        StructuredDocFormat::JupyterNotebook => Some(extract_ipynb_markdown(bytes, cap)?),
        StructuredDocFormat::Docx => Some(extract_docx_markdown(bytes, cap)?),
        StructuredDocFormat::Pptx => Some(extract_pptx_markdown(bytes, cap)?),
        StructuredDocFormat::Xlsx => Some(extract_xlsx_markdown(bytes, cap)?),
        StructuredDocFormat::Epub => Some(extract_epub_markdown(bytes, cap)?),
        StructuredDocFormat::OpenApiJson => extract_openapi_json_markdown(bytes, cap)?,
        StructuredDocFormat::OpenApiYaml => extract_openapi_yaml_markdown(bytes, cap),
    };

    let Some(raw_md) = extracted else {
        return Ok(None);
    };
    let doc_title = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(desc.label);
    let tree = build_document_page_index(doc_title, &raw_md);
    let page_index_toc = match tree.nodes.len() >= 2 {
        true => Some(tree.render_toc(32)),
        false => None,
    };
    let modals = extract_document_modalities(&raw_md);
    let modal_digest = modals.render_compact_summary();
    let modal_summary = match modals.is_empty() {
        true => None,
        false => Some(modals),
    };

    let (mut markdown, truncated) = clamp_chars(&raw_md, cap);
    if truncated {
        let mut addendum = String::from("\n\n---\n<!-- PageIndex v2 & Modal Digest -->\n");
        if let Some(ref toc) = page_index_toc {
            addendum.push_str(toc);
        }
        if !modal_digest.is_empty() {
            addendum.push('\n');
            addendum.push_str(&modal_digest);
        }
        markdown.push_str(&addendum);
    }

    Ok(Some(ExtractedLocalDocument {
        format: desc.format,
        format_label: desc.label,
        markdown,
        bytes_read: bytes.len(),
        truncated,
        page_index_toc,
        modal_summary,
    }))
}

/// Returns true when `path` is a binary structured container (`.pdf`, `.docx`, `.pptx`, `.xlsx`, `.epub`)
/// or notebook (`.ipynb`) that should automatically route through `doc_extract` inside `read_file`.
pub fn should_auto_extract_in_read_file(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let Some(desc) = detect_doc_format_by_extension(ext) else {
        return false;
    };
    desc.binary_container || desc.format == StructuredDocFormat::JupyterNotebook
}

fn clamp_chars(text: &str, max_chars: usize) -> (String, bool) {
    let mut out = String::new();
    let mut count = 0usize;
    for ch in text.chars() {
        if count >= max_chars {
            return (out, true);
        }
        out.push(ch);
        count += 1;
    }
    (out, false)
}

// ─── Pure-Rust Bounded ZIP Container Reader (Stored + Deflate via `flate2`) ───

#[derive(Debug)]
struct ZipEntry {
    name: String,
    compression_method: u16,
    compressed_size: usize,
    uncompressed_size: usize,
    local_header_offset: usize,
}

fn read_le_u16(bytes: &[u8], off: usize) -> Option<u16> {
    let slice = bytes.get(off..off.checked_add(2)?)?;
    Some(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_le_u32(bytes: &[u8], off: usize) -> Option<u32> {
    let slice = bytes.get(off..off.checked_add(4)?)?;
    Some(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn read_zip_entries(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>> {
    if bytes.len() < 22 {
        return Err(ZenkoError::Tool("invalid ZIP archive: too small".into()));
    }
    // Locate End of Central Directory (PK\x05\x06) scanning backwards in the last 66 KiB.
    let min_eocd = bytes.len().saturating_sub(65_557);
    let mut eocd_pos = None;
    let mut pos = bytes.len() - 22;
    loop {
        if bytes.get(pos..pos + 4) == Some(b"PK\x05\x06") {
            eocd_pos = Some(pos);
            break;
        }
        if pos <= min_eocd {
            break;
        }
        pos -= 1;
    }
    let eocd = eocd_pos
        .ok_or_else(|| ZenkoError::Tool("invalid ZIP archive: missing EOCD signature".into()))?;
    let total_entries = read_le_u16(bytes, eocd + 10).unwrap_or(0) as usize;
    let cd_size = read_le_u32(bytes, eocd + 12).unwrap_or(0) as usize;
    let cd_offset = read_le_u32(bytes, eocd + 16).unwrap_or(0) as usize;
    let cd_end = cd_offset
        .checked_add(cd_size)
        .filter(|&end| end <= bytes.len())
        .ok_or_else(|| ZenkoError::Tool("invalid ZIP central directory bounds".into()))?;

    let mut entries = Vec::with_capacity(total_entries.min(DOC_EXTRACT_MAX_ZIP_ENTRIES));
    let mut cursor = cd_offset;
    while cursor + 46 <= cd_end && entries.len() < DOC_EXTRACT_MAX_ZIP_ENTRIES {
        if bytes.get(cursor..cursor + 4) != Some(b"PK\x01\x02") {
            break;
        }
        let method = read_le_u16(bytes, cursor + 10).unwrap_or(0);
        let comp_size = read_le_u32(bytes, cursor + 20).unwrap_or(0) as usize;
        let uncomp_size = read_le_u32(bytes, cursor + 24).unwrap_or(0) as usize;
        let name_len = read_le_u16(bytes, cursor + 28).unwrap_or(0) as usize;
        let extra_len = read_le_u16(bytes, cursor + 30).unwrap_or(0) as usize;
        let comment_len = read_le_u16(bytes, cursor + 32).unwrap_or(0) as usize;
        let local_off = read_le_u32(bytes, cursor + 42).unwrap_or(0) as usize;

        let name_start = cursor + 46;
        let Some(name_bytes) = bytes.get(name_start..name_start.saturating_add(name_len)) else {
            break;
        };
        let name = String::from_utf8_lossy(name_bytes).into_owned();
        if !name.ends_with('/')
            && !name.contains("..")
            && uncomp_size <= DOC_EXTRACT_MAX_ENTRY_UNCOMPRESSED_BYTES
        {
            entries.push(ZipEntry {
                name,
                compression_method: method,
                compressed_size: comp_size,
                uncompressed_size: uncomp_size,
                local_header_offset: local_off,
            });
        }
        let step = 46usize
            .saturating_add(name_len)
            .saturating_add(extra_len)
            .saturating_add(comment_len);
        if step == 0 {
            break;
        }
        cursor = cursor.saturating_add(step);
    }

    let mut out = BTreeMap::new();
    for entry in entries {
        let off = entry.local_header_offset;
        if bytes.get(off..off + 4) != Some(b"PK\x03\x04") {
            continue;
        }
        let l_name_len = read_le_u16(bytes, off + 26).unwrap_or(0) as usize;
        let l_extra_len = read_le_u16(bytes, off + 28).unwrap_or(0) as usize;
        let data_start = off
            .saturating_add(30)
            .saturating_add(l_name_len)
            .saturating_add(l_extra_len);
        let Some(comp_slice) = bytes.get(data_start..data_start.saturating_add(entry.compressed_size))
        else {
            continue;
        };
        let decoded = match entry.compression_method {
            0 => comp_slice.to_vec(),
            8 => {
                let mut decoder = DeflateDecoder::new(comp_slice);
                let mut buf = Vec::with_capacity(entry.uncompressed_size.min(64 * 1024));
                let cap = DOC_EXTRACT_MAX_ENTRY_UNCOMPRESSED_BYTES as u64;
                if decoder.by_ref().take(cap + 1).read_to_end(&mut buf).is_err() {
                    continue;
                }
                if buf.len() > DOC_EXTRACT_MAX_ENTRY_UNCOMPRESSED_BYTES {
                    buf.truncate(DOC_EXTRACT_MAX_ENTRY_UNCOMPRESSED_BYTES);
                }
                buf
            }
            _ => continue,
        };
        out.insert(entry.name, decoded);
    }
    Ok(out)
}

// ─── Zero-Regex XML Token FSM for OOXML (DOCX / PPTX / XLSX) ─────────────────

#[derive(Debug)]
enum XmlToken<'a> {
    StartTag {
        name: &'a str,
        attrs: &'a str,
        self_closing: bool,
    },
    EndTag(&'a str),
    Text(&'a str),
}

fn scan_xml_tokens(xml: &str) -> Vec<XmlToken<'_>> {
    let mut tokens = Vec::new();
    let bytes = xml.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            if xml[i..].starts_with("<!--") {
                if let Some(end) = xml[i + 4..].find("-->") {
                    i += 4 + end + 3;
                    continue;
                }
                break;
            }
            if xml[i..].starts_with("<![CDATA[") {
                if let Some(end) = xml[i + 9..].find("]]>") {
                    tokens.push(XmlToken::Text(&xml[i + 9..i + 9 + end]));
                    i += 9 + end + 3;
                    continue;
                }
                break;
            }
            let Some(rel_end) = xml[i + 1..].find('>') else {
                break;
            };
            let raw = xml[i + 1..i + 1 + rel_end].trim();
            i += 1 + rel_end + 1;
            if raw.is_empty() || raw.starts_with('?') || raw.starts_with('!') {
                continue;
            }
            if let Some(name) = raw.strip_prefix('/') {
                tokens.push(XmlToken::EndTag(name.trim()));
            } else {
                let (inner, self_closing) = match raw.strip_suffix('/') {
                    Some(s) => (s.trim_end(), true),
                    None => (raw, false),
                };
                let (name, attrs) = match inner.find(|c: char| c.is_ascii_whitespace()) {
                    Some(sp) => (&inner[..sp], inner[sp..].trim()),
                    None => (inner, ""),
                };
                tokens.push(XmlToken::StartTag {
                    name,
                    attrs,
                    self_closing,
                });
            }
        } else {
            let next_lt = xml[i..].find('<').map(|p| i + p).unwrap_or(bytes.len());
            let txt = &xml[i..next_lt];
            if !txt.is_empty() {
                tokens.push(XmlToken::Text(txt));
            }
            i = next_lt;
        }
    }
    tokens
}

fn xml_attr<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    let mut rest = attrs;
    while let Some(pos) = rest.find(key) {
        let after = &rest[pos + key.len()..];
        let boundary_ok = pos == 0
            || rest.as_bytes()[pos - 1].is_ascii_whitespace()
            || rest.as_bytes()[pos - 1] == b':';
        if boundary_ok && let Some(eq_rest) = after.trim_start().strip_prefix('=') {
            let trimmed = eq_rest.trim_start();
            let quote = trimmed.as_bytes().first().copied()?;
            if quote == b'"' || quote == b'\'' {
                let inner = &trimmed[1..];
                let end = inner.find(quote as char)?;
                return Some(&inner[..end]);
            }
        }
        rest = &rest[pos + key.len()..];
    }
    None
}

fn unescape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            let ent = &after[..semi];
            match ent {
                "amp" => out.push('&'),
                "lt" => out.push('<'),
                "gt" => out.push('>'),
                "quot" => out.push('"'),
                "apos" => out.push('\''),
                num if num.starts_with("#x") || num.starts_with("#X") => {
                    if let Ok(code) = u32::from_str_radix(&num[2..], 16)
                        && let Some(ch) = char::from_u32(code)
                    {
                        out.push(ch);
                    }
                }
                num if num.starts_with('#') => {
                    if let Ok(code) = num[1..].parse::<u32>()
                        && let Some(ch) = char::from_u32(code)
                    {
                        out.push(ch);
                    }
                }
                _ => {
                    out.push('&');
                    out.push_str(ent);
                    out.push(';');
                }
            }
            rest = &after[semi + 1..];
        } else {
            out.push_str(&rest[amp..]);
            break;
        }
    }
    out.push_str(rest);
    out
}

fn local_xml_name(tag: &str) -> &str {
    tag.rsplit_once(':').map(|(_, n)| n).unwrap_or(tag)
}

// ─── Format Extractors ───────────────────────────────────────────────────────

fn extract_ipynb_markdown(bytes: &[u8], max_chars: usize) -> Result<String> {
    let doc: Value = serde_json::from_slice(bytes)
        .map_err(|e| ZenkoError::Tool(format!("invalid Jupyter `.ipynb` JSON: {e}")))?;
    let lang = doc
        .pointer("/metadata/kernelspec/language")
        .and_then(Value::as_str)
        .or_else(|| {
            doc.pointer("/metadata/language_info/name")
                .and_then(Value::as_str)
        })
        .unwrap_or("python");
    let cells = doc
        .get("cells")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = format!("# Jupyter Notebook ({} cells, language: `{lang}`)\n\n", cells.len());
    for (idx, cell) in cells.iter().enumerate() {
        if out.len() >= max_chars {
            break;
        }
        let cell_type = cell.get("cell_type").and_then(Value::as_str).unwrap_or("raw");
        let source = json_lines_to_string(cell.get("source"));
        if source.trim().is_empty() {
            continue;
        }
        match cell_type {
            "markdown" => {
                out.push_str(source.trim());
                out.push_str("\n\n");
            }
            "code" => {
                out.push_str(&format!("<!-- cell {} -->\n```{lang}\n{}\n```\n", idx + 1, source.trim_end()));
                if let Some(outputs) = cell.get("outputs").and_then(Value::as_array) {
                    let mut text_parts = Vec::new();
                    for o in outputs.iter().take(4) {
                        let txt = json_lines_to_string(o.get("text"))
                            .if_empty_then(|| json_lines_to_string(o.pointer("/data/text/plain")));
                        if !txt.trim().is_empty() {
                            text_parts.push(txt.trim().to_string());
                        }
                    }
                    if !text_parts.is_empty() {
                        let joined = text_parts.join("\n");
                        let (preview, _) = clamp_chars(&joined, 600);
                        out.push_str(&format!("Output:\n```text\n{preview}\n```\n"));
                    }
                }
                out.push('\n');
            }
            _ => {
                out.push_str("```text\n");
                out.push_str(source.trim_end());
                out.push_str("\n```\n\n");
            }
        }
    }
    Ok(out)
}

trait EmptyStringExt {
    fn if_empty_then<F: FnOnce() -> String>(self, f: F) -> String;
}

impl EmptyStringExt for String {
    fn if_empty_then<F: FnOnce() -> String>(self, f: F) -> String {
        match self.trim().is_empty() {
            true => f(),
            false => self,
        }
    }
}

fn json_lines_to_string(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

fn extract_docx_markdown(bytes: &[u8], max_chars: usize) -> Result<String> {
    let entries = read_zip_entries(bytes)?;
    let Some(doc_xml_bytes) = entries.get("word/document.xml") else {
        return Err(ZenkoError::Tool(
            "invalid `.docx`: missing `word/document.xml`".into(),
        ));
    };
    let xml = String::from_utf8_lossy(doc_xml_bytes);
    let mut out = String::new();
    let mut in_text = false;
    let mut in_table = false;
    let mut current_row: Vec<String> = Vec::new();
    let mut current_cell = String::new();
    let mut current_para = String::new();
    let mut heading_level: usize = 0;
    let mut table_row_idx: usize = 0;

    for tok in scan_xml_tokens(&xml) {
        if out.len() >= max_chars {
            break;
        }
        match tok {
            XmlToken::StartTag {
                name,
                attrs,
                self_closing,
            } => match local_xml_name(name) {
                "tbl" => {
                    in_table = true;
                    table_row_idx = 0;
                }
                "tr" if in_table => current_row.clear(),
                "tc" if in_table => current_cell.clear(),
                "p" => {
                    current_para.clear();
                    heading_level = 0;
                }
                "pStyle" => {
                    if let Some(val) = xml_attr(attrs, "val") {
                        let low = val.to_ascii_lowercase();
                        if let Some(rest) = low.strip_prefix("heading") {
                            heading_level = rest.trim().parse::<usize>().unwrap_or(1).clamp(1, 6);
                        } else if low == "title" {
                            heading_level = 1;
                        }
                    }
                }
                "t" if !self_closing => in_text = true,
                "br" => {
                    if in_table {
                        current_cell.push(' ');
                    } else {
                        current_para.push('\n');
                    }
                }
                "tab" => {
                    if in_table {
                        current_cell.push(' ');
                    } else {
                        current_para.push('\t');
                    }
                }
                _ => {}
            },
            XmlToken::EndTag(name) => match local_xml_name(name) {
                "t" => in_text = false,
                "p" => {
                    let trimmed = current_para.trim();
                    if !trimmed.is_empty() {
                        if in_table {
                            if !current_cell.is_empty() {
                                current_cell.push(' ');
                            }
                            current_cell.push_str(trimmed);
                        } else {
                            if heading_level > 0 {
                                out.push_str(&"#".repeat(heading_level));
                                out.push(' ');
                            }
                            out.push_str(trimmed);
                            out.push_str("\n\n");
                        }
                    }
                    current_para.clear();
                }
                "tc" if in_table => {
                    current_row.push(current_cell.trim().replace('|', "\\|"));
                    current_cell.clear();
                }
                "tr" if in_table => {
                    if !current_row.is_empty() {
                        out.push_str("| ");
                        out.push_str(&current_row.join(" | "));
                        out.push_str(" |\n");
                        if table_row_idx == 0 {
                            out.push_str("| ");
                            out.push_str(
                                &current_row
                                    .iter()
                                    .map(|_| "---")
                                    .collect::<Vec<_>>()
                                    .join(" | "),
                            );
                            out.push_str(" |\n");
                        }
                        table_row_idx += 1;
                    }
                    current_row.clear();
                }
                "tbl" => {
                    in_table = false;
                    out.push('\n');
                }
                _ => {}
            },
            XmlToken::Text(t) if in_text => {
                current_para.push_str(&unescape_xml(t));
            }
            XmlToken::Text(_) => {}
        }
    }
    Ok(out.trim().to_string())
}

fn extract_pptx_markdown(bytes: &[u8], max_chars: usize) -> Result<String> {
    let entries = read_zip_entries(bytes)?;
    let mut slides: Vec<(usize, &Vec<u8>)> = entries
        .iter()
        .filter_map(|(name, data)| {
            let rest = name.strip_prefix("ppt/slides/slide")?;
            let num = rest.strip_suffix(".xml")?.parse::<usize>().ok()?;
            Some((num, data))
        })
        .collect();
    slides.sort_by_key(|(n, _)| *n);
    if slides.is_empty() {
        return Err(ZenkoError::Tool(
            "invalid `.pptx`: no `ppt/slides/slide*.xml` entries found".into(),
        ));
    }
    let mut out = String::new();
    for (num, data) in slides {
        if out.len() >= max_chars {
            break;
        }
        let xml = String::from_utf8_lossy(data);
        let mut lines = Vec::new();
        let mut para = String::new();
        let mut in_text = false;
        for tok in scan_xml_tokens(&xml) {
            match tok {
                XmlToken::StartTag {
                    name, self_closing, ..
                } => match local_xml_name(name) {
                    "t" if !self_closing => in_text = true,
                    "p" => para.clear(),
                    _ => {}
                },
                XmlToken::EndTag(name) => match local_xml_name(name) {
                    "t" => in_text = false,
                    "p" => {
                        let trimmed = para.trim();
                        if !trimmed.is_empty() {
                            lines.push(trimmed.to_string());
                        }
                        para.clear();
                    }
                    _ => {}
                },
                XmlToken::Text(t) if in_text => para.push_str(&unescape_xml(t)),
                XmlToken::Text(_) => {}
            }
        }
        out.push_str(&format!("## Slide {num}\n"));
        for line in lines {
            out.push_str("- ");
            out.push_str(&line);
            out.push('\n');
        }
        out.push('\n');
    }
    Ok(out.trim().to_string())
}

fn extract_xlsx_markdown(bytes: &[u8], max_chars: usize) -> Result<String> {
    let entries = read_zip_entries(bytes)?;
    let mut shared_strings: Vec<String> = Vec::new();
    if let Some(ss_bytes) = entries.get("xl/sharedStrings.xml") {
        let xml = String::from_utf8_lossy(ss_bytes);
        let mut cur = String::new();
        let mut in_t = false;
        for tok in scan_xml_tokens(&xml) {
            match tok {
                XmlToken::StartTag {
                    name, self_closing, ..
                } => match local_xml_name(name) {
                    "si" => cur.clear(),
                    "t" if !self_closing => in_t = true,
                    _ => {}
                },
                XmlToken::EndTag(name) => match local_xml_name(name) {
                    "t" => in_t = false,
                    "si" => {
                        shared_strings.push(cur.clone());
                        cur.clear();
                    }
                    _ => {}
                },
                XmlToken::Text(t) if in_t => cur.push_str(&unescape_xml(t)),
                XmlToken::Text(_) => {}
            }
        }
    }

    let mut sheets: Vec<(usize, &Vec<u8>)> = entries
        .iter()
        .filter_map(|(name, data)| {
            let rest = name.strip_prefix("xl/worksheets/sheet")?;
            let num = rest.strip_suffix(".xml")?.parse::<usize>().ok()?;
            Some((num, data))
        })
        .collect();
    sheets.sort_by_key(|(n, _)| *n);
    if sheets.is_empty() {
        return Err(ZenkoError::Tool(
            "invalid `.xlsx`: no `xl/worksheets/sheet*.xml` entries found".into(),
        ));
    }

    let mut out = String::new();
    for (num, data) in sheets {
        if out.len() >= max_chars {
            break;
        }
        out.push_str(&format!("## Sheet {num}\n\n"));
        let xml = String::from_utf8_lossy(data);
        let mut row: Vec<String> = Vec::new();
        let mut cell_is_shared = false;
        let mut cell_val = String::new();
        let mut in_v_or_t = false;
        let mut row_idx = 0usize;
        for tok in scan_xml_tokens(&xml) {
            if out.len() >= max_chars {
                break;
            }
            match tok {
                XmlToken::StartTag {
                    name,
                    attrs,
                    self_closing,
                } => match local_xml_name(name) {
                    "row" => row.clear(),
                    "c" => {
                        cell_val.clear();
                        cell_is_shared = xml_attr(attrs, "t") == Some("s");
                    }
                    "v" | "t" if !self_closing => in_v_or_t = true,
                    _ => {}
                },
                XmlToken::EndTag(name) => match local_xml_name(name) {
                    "v" | "t" => in_v_or_t = false,
                    "c" => {
                        let resolved = match cell_is_shared {
                            true => cell_val
                                .trim()
                                .parse::<usize>()
                                .ok()
                                .and_then(|i| shared_strings.get(i))
                                .cloned()
                                .unwrap_or_default(),
                            false => cell_val.trim().to_string(),
                        };
                        row.push(resolved.replace('|', "\\|").replace('\n', " "));
                        cell_val.clear();
                    }
                    "row" => {
                        if row.iter().any(|c| !c.is_empty()) {
                            out.push_str("| ");
                            out.push_str(&row.join(" | "));
                            out.push_str(" |\n");
                            if row_idx == 0 {
                                out.push_str("| ");
                                out.push_str(
                                    &row.iter().map(|_| "---").collect::<Vec<_>>().join(" | "),
                                );
                                out.push_str(" |\n");
                            }
                            row_idx += 1;
                        }
                        row.clear();
                    }
                    _ => {}
                },
                XmlToken::Text(t) if in_v_or_t => cell_val.push_str(&unescape_xml(t)),
                XmlToken::Text(_) => {}
            }
        }
        out.push('\n');
    }
    Ok(out.trim().to_string())
}

fn extract_epub_markdown(bytes: &[u8], max_chars: usize) -> Result<String> {
    let entries = read_zip_entries(bytes)?;
    let mut chapters: Vec<(&String, &Vec<u8>)> = entries
        .iter()
        .filter(|(name, _)| {
            let low = name.to_ascii_lowercase();
            low.ends_with(".xhtml") || low.ends_with(".html") || low.ends_with(".htm")
        })
        .collect();
    chapters.sort_by(|a, b| a.0.cmp(b.0));
    if chapters.is_empty() {
        return Err(ZenkoError::Tool(
            "invalid `.epub`: no XHTML/HTML chapters found".into(),
        ));
    }
    let mut out = String::new();
    for (name, data) in chapters {
        if out.len() >= max_chars {
            break;
        }
        let html = String::from_utf8_lossy(data);
        let (_, md) = html_to_readable_markdown(&html, None, None);
        if md.trim().is_empty() {
            continue;
        }
        out.push_str(&format!("<!-- chapter: {name} -->\n{}\n\n", md.trim()));
    }
    Ok(out.trim().to_string())
}

fn extract_openapi_json_markdown(bytes: &[u8], max_chars: usize) -> Result<Option<String>> {
    let Ok(doc) = serde_json::from_slice::<Value>(bytes) else {
        return Ok(None);
    };
    let version = doc
        .get("openapi")
        .or_else(|| doc.get("swagger"))
        .and_then(Value::as_str);
    let Some(spec_ver) = version else {
        return Ok(None);
    };
    let Some(paths) = doc.get("paths").and_then(Value::as_object) else {
        return Ok(None);
    };
    let title = doc
        .pointer("/info/title")
        .and_then(Value::as_str)
        .unwrap_or("API Specification");
    let api_ver = doc
        .pointer("/info/version")
        .and_then(Value::as_str)
        .unwrap_or("unknown");
    let mut out = format!("# {title} (OpenAPI {spec_ver} / v{api_ver})\n\n");
    if let Some(desc) = doc.pointer("/info/description").and_then(Value::as_str) {
        let (preview, _) = clamp_chars(desc.trim(), 500);
        out.push_str(&preview);
        out.push_str("\n\n");
    }
    if let Some(servers) = doc.get("servers").and_then(Value::as_array) {
        let urls: Vec<&str> = servers
            .iter()
            .filter_map(|s| s.get("url").and_then(Value::as_str))
            .collect();
        if !urls.is_empty() {
            out.push_str("## Servers\n");
            for u in urls {
                out.push_str(&format!("- `{u}`\n"));
            }
            out.push('\n');
        }
    }
    out.push_str("## Endpoints\n\n| Method | Path | Summary | Parameters |\n| --- | --- | --- | --- |\n");
    const HTTP_METHODS: &[&str] = &["get", "post", "put", "patch", "delete", "head", "options"];
    for (route, methods_val) in paths {
        if out.len() >= max_chars {
            break;
        }
        let Some(methods_obj) = methods_val.as_object() else {
            continue;
        };
        for method in HTTP_METHODS {
            let Some(op) = methods_obj.get(*method).and_then(Value::as_object) else {
                continue;
            };
            let summary = op
                .get("summary")
                .or_else(|| op.get("operationId"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .replace('|', "\\|");
            let params: Vec<String> = op
                .get("parameters")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|p| p.get("name").and_then(Value::as_str))
                        .map(|n| format!("`{n}`"))
                        .collect()
                })
                .unwrap_or_default();
            out.push_str(&format!(
                "| `{}` | `{}` | {} | {} |\n",
                method.to_ascii_uppercase(),
                route,
                summary,
                params.join(", ")
            ));
        }
    }
    if let Some(schemas) = doc
        .pointer("/components/schemas")
        .or_else(|| doc.get("definitions"))
        .and_then(Value::as_object)
    {
        out.push_str("\n## Schemas\n");
        for (name, schema) in schemas.iter().take(64) {
            if out.len() >= max_chars {
                break;
            }
            let props: Vec<&str> = schema
                .get("properties")
                .and_then(Value::as_object)
                .map(|m| m.keys().map(String::as_str).take(10).collect())
                .unwrap_or_default();
            out.push_str(&format!("- `{name}`: {}\n", props.join(", ")));
        }
    }
    Ok(Some(out))
}

/// Zero-regex indentation-FSM OpenAPI YAML summary extractor (returns `None` for non-OpenAPI YAML).
fn extract_openapi_yaml_markdown(bytes: &[u8], max_chars: usize) -> Option<String> {
    let text = std::str::from_utf8(bytes).ok()?;
    let mut is_openapi = false;
    let mut title = String::new();
    let mut version = String::new();
    let mut section = "";
    let mut current_path = String::new();
    let mut endpoints: Vec<(String, String, String)> = Vec::new();
    let mut schemas: Vec<String> = Vec::new();

    for raw_line in text.lines() {
        let trimmed_end = raw_line.trim_end();
        let trimmed = trimmed_end.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = trimmed_end.len().saturating_sub(trimmed.len());
        if indent == 0 {
            if let Some((k, v)) = trimmed.split_once(':') {
                let key = k.trim();
                let val = v.trim().trim_matches(['"', '\'']);
                match key {
                    "openapi" | "swagger" if !val.is_empty() => is_openapi = true,
                    "info" => section = "info",
                    "paths" => section = "paths",
                    "components" | "definitions" => section = "schemas",
                    _ => section = "",
                }
            }
            continue;
        }
        match section {
            "info" if indent == 2 => {
                if let Some((k, v)) = trimmed.split_once(':') {
                    let val = v.trim().trim_matches(['"', '\'']);
                    match k.trim() {
                        "title" => title = val.to_string(),
                        "version" => version = val.to_string(),
                        _ => {}
                    }
                }
            }
            "paths" => {
                if indent == 2 && trimmed.starts_with('/') && trimmed.ends_with(':') {
                    current_path = trimmed.trim_end_matches(':').trim_matches(['"', '\'']).to_string();
                } else if indent == 4 && !current_path.is_empty() {
                    let key = trimmed.trim_end_matches(':').to_ascii_lowercase();
                    if matches!(
                        key.as_str(),
                        "get" | "post" | "put" | "patch" | "delete" | "head" | "options"
                    ) {
                        endpoints.push((key.to_ascii_uppercase(), current_path.clone(), String::new()));
                    }
                } else if indent == 6
                    && let Some((k, v)) = trimmed.split_once(':')
                    && matches!(k.trim(), "summary" | "operationId")
                    && let Some(last) = endpoints.last_mut()
                    && last.2.is_empty()
                {
                    last.2 = v.trim().trim_matches(['"', '\'']).replace('|', "\\|");
                }
            }
            "schemas" => {
                if (indent == 4 || indent == 2)
                    && trimmed.ends_with(':')
                    && trimmed != "schemas:"
                    && schemas.len() < 64
                {
                    schemas.push(trimmed.trim_end_matches(':').to_string());
                }
            }
            _ => {}
        }
    }

    if !is_openapi || endpoints.is_empty() {
        return None;
    }
    let heading = match title.is_empty() {
        true => "OpenAPI Specification".to_string(),
        false => format!("{title} (v{})", match version.is_empty() {
            true => "unknown",
            false => &version,
        }),
    };
    let mut out = format!("# {heading}\n\n## Endpoints\n\n| Method | Path | Summary |\n| --- | --- | --- |\n");
    for (m, p, s) in endpoints {
        if out.len() >= max_chars {
            break;
        }
        out.push_str(&format!("| `{m}` | `{p}` | {s} |\n"));
    }
    if !schemas.is_empty() {
        out.push_str("\n## Schemas\n");
        for sc in schemas {
            out.push_str(&format!("- `{sc}`\n"));
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::DeflateEncoder;
    use std::io::Write;

    /// Builds a minimal valid Stored/Deflate ZIP archive in-memory for deterministic unit tests.
    fn build_test_zip(files: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for &(name, data, deflate) in files {
            let local_off = out.len() as u32;
            let (method, payload): (u16, Vec<u8>) = match deflate {
                true => {
                    let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
                    let _ = enc.write_all(data);
                    (8, enc.finish().unwrap_or_default())
                }
                false => (0, data.to_vec()),
            };
            let name_b = name.as_bytes();
            // Local file header
            out.extend_from_slice(b"PK\x03\x04");
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name_b);
            out.extend_from_slice(&payload);

            // Central directory header
            central.extend_from_slice(b"PK\x01\x02");
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&method.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&local_off.to_le_bytes());
            central.extend_from_slice(name_b);
        }
        let cd_off = out.len() as u32;
        let cd_len = central.len() as u32;
        out.extend_from_slice(&central);
        // EOCD
        out.extend_from_slice(b"PK\x05\x06");
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_len.to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn extracts_ipynb_docx_pptx_xlsx_and_openapi_without_regex() {
        let ipynb = br##"{"metadata":{"kernelspec":{"language":"rust"}},"cells":[{"cell_type":"markdown","source":["# Intro"]},{"cell_type":"code","source":["fn main() { println!(\"hi\"); }"],"outputs":[{"text":["hi\n"]}]}]}"##;
        let nb = try_extract_local_document(Path::new("demo.ipynb"), ipynb, 8000)
            .expect("ok")
            .expect("ipynb");
        assert!(nb.markdown.contains("# Intro"));
        assert!(nb.markdown.contains("```rust"));
        assert!(nb.markdown.contains("hi"));

        let docx_xml = br#"<w:document><w:body><w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Architecture &amp; Design</w:t></w:r></w:p><w:p><w:r><w:t>Native Rust</w:t></w:r></w:p></w:body></w:document>"#;
        let docx_zip = build_test_zip(&[("word/document.xml", docx_xml, true)]);
        let docx = try_extract_local_document(Path::new("spec.docx"), &docx_zip, 8000)
            .expect("ok")
            .expect("docx");
        assert!(docx.markdown.contains("# Architecture & Design"));
        assert!(docx.markdown.contains("Native Rust"));

        let xlsx_ss = br#"<sst><si><t>Metric</t></si><si><t>Score</t></si></sst>"#;
        let xlsx_sh = br#"<worksheet><sheetData><row><c t="s"><v>0</v></c><c t="s"><v>1</v></c></row><row><c t="inlineStr"><is><t>Lift</t></is></c><c><v>94</v></c></row></sheetData></worksheet>"#;
        let xlsx_zip = build_test_zip(&[
            ("xl/sharedStrings.xml", xlsx_ss, true),
            ("xl/worksheets/sheet1.xml", xlsx_sh, false),
        ]);
        let xlsx = try_extract_local_document(Path::new("metrics.xlsx"), &xlsx_zip, 8000)
            .expect("ok")
            .expect("xlsx");
        assert!(xlsx.markdown.contains("| Metric | Score |"));
        assert!(xlsx.markdown.contains("| Lift | 94 |"));
        let modals = xlsx.modal_summary.expect("xlsx table modality");
        assert_eq!(modals.tables.len(), 1);
        assert!(modals.tables[0].numeric_stats.contains_key("Score"));
        assert!(xlsx.page_index_toc.as_deref().unwrap_or("").contains("Sheet 1"));

        let openapi_yaml = b"openapi: 3.1.0\ninfo:\n  title: Zenko API\n  version: 1.2.0\npaths:\n  /v1/skills:\n    get:\n      summary: List active skills\n";
        let oa = try_extract_local_document(Path::new("api.yaml"), openapi_yaml, 8000)
            .expect("ok")
            .expect("openapi");
        assert!(oa.markdown.contains("Zenko API"));
        assert!(oa.markdown.contains("| `GET` | `/v1/skills` | List active skills |"));

        // Plain non-OpenAPI JSON/YAML returns None so source files stay verbatim.
        assert!(
            try_extract_local_document(Path::new("package.json"), br#"{"name":"zenko"}"#, 8000)
                .expect("ok")
                .is_none()
        );
    }
}
