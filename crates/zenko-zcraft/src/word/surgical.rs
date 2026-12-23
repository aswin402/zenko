//! Surgical lossless `.docx` editor, cross-run XML coalescer, native Word Tracked Changes
//! (`<w:ins>`/`<w:del>` + `<w:comment>`), lossless template filler, and pure-Rust DOCX -> PDF/MD.
//!
//! Zero regex, zero `.unwrap()`, untouched OOXML parts (images, charts, styles, themes)
//! survive round-trips byte-for-byte intact.

use crate::error::{ZCraftError, ZCraftResult};
use crate::ir::{NodeSelector, ZCraftBlock, parse_node_selector};
use crate::ooxml::{OoxmlArchive, XmlEvent, decode_xml_entities, escape_xml, scan_xml_events};
use crate::pdf::{PdfBuildReceipt, PdfCreateSpec, build_pdf_bytes};
use crate::template::render_template;
use crate::word::inspect::{
    extract_xml_attr, inspect_docx_bytes, inspect_docx_with_media, local_name,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use similar::{ChangeTag, TextDiff};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DocxEditRequest {
    /// Optional path selector (`p[N]` or `table[T].r[R].c[C]`)
    #[serde(default)]
    pub selector: Option<String>,
    /// New text when using `selector` (or appending when `append: true`)
    #[serde(default)]
    pub text: Option<String>,
    /// Exact literal text to search across coalesced runs (body + tables + headers/footers)
    #[serde(default)]
    pub find: Option<String>,
    /// Replacement text when using `find`
    #[serde(default)]
    pub replace: Option<String>,
    /// Append new paragraph(s) at end of document when `selector` and `find` are omitted
    #[serde(default)]
    pub append_paragraph: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocxEditReceipt {
    pub bytes: usize,
    pub paragraphs_modified: usize,
    pub replacements: usize,
    pub parts_touched: Vec<String>,
    pub untouched_parts_preserved: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocxRedlineRequest {
    #[serde(default)]
    pub selector: Option<String>,
    #[serde(default)]
    pub find: Option<String>,
    pub replace: String,
    #[serde(default = "default_author")]
    pub author: String,
    #[serde(default)]
    pub timestamp_iso: Option<String>,
    #[serde(default)]
    pub comment: Option<String>,
}

fn default_author() -> String {
    "Zenko".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocxRedlineReceipt {
    pub bytes: usize,
    pub paragraphs_redlined: usize,
    pub insertions: usize,
    pub deletions: usize,
    pub comments_added: usize,
    pub author: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocxTemplateReceipt {
    pub bytes: usize,
    pub substitutions: usize,
    pub parts_touched: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unresolved_keys: Vec<String>,
}

// ── 1. Surgical Path-Addressed & Cross-Run Coalesced Editing ─────────────────

pub fn edit_docx_bytes(
    source_bytes: &[u8],
    req: &DocxEditRequest,
) -> ZCraftResult<(Vec<u8>, DocxEditReceipt)> {
    let mut archive = OoxmlArchive::from_bytes(source_bytes)?;
    let total_parts = archive.entry_names().len();
    let mut parts_touched = Vec::new();
    let mut paragraphs_modified = 0usize;
    let mut replacements = 0usize;

    if let Some(ref sel_raw) = req.selector {
        let selector = parse_node_selector(sel_raw)?;
        let new_text = req.text.as_deref().ok_or_else(|| {
            ZCraftError::invalid_arg(
                "missing `text` for selector-based `edit_docx`",
                "Provide `text` alongside `selector` (e.g. `p[0]` or `table[0].r[1].c[2]`).",
            )
        })?;
        let doc_xml = archive.read_entry_utf8("word/document.xml")?;
        let (updated, changed) = match selector {
            NodeSelector::Paragraph(idx) => replace_paragraph_by_index(&doc_xml, idx, new_text)?,
            NodeSelector::TableCell { table, row, col } => {
                replace_table_cell(&doc_xml, table, row, col, new_text)?
            }
            other => {
                return Err(ZCraftError::invalid_arg(
                    format!("selector `{other:?}` is not supported for DOCX editing"),
                    "Use `p[N]` for paragraphs or `table[T].r[R].c[C]` for table cells.",
                ));
            }
        };
        if changed {
            archive.write_entry("word/document.xml", updated.as_bytes())?;
            parts_touched.push("word/document.xml".to_string());
            paragraphs_modified += 1;
            replacements += 1;
        }
    } else if let Some(ref find) = req.find {
        if find.is_empty() {
            return Err(ZCraftError::invalid_arg(
                "`find` cannot be empty",
                "Provide a non-empty literal substring to replace.",
            ));
        }
        let replace_with = req.replace.as_deref().unwrap_or("");
        let xml_targets = collect_editable_xml_parts(&archive);
        for part in xml_targets {
            let xml = archive.read_entry_utf8(&part)?;
            let (updated, p_mod, reps) =
                rewrite_paragraphs_in_xml(&xml, |plain| {
                    let count = plain.matches(find.as_str()).count();
                    if count == 0 {
                        None
                    } else {
                        Some((plain.replace(find.as_str(), replace_with), count))
                    }
                });
            if p_mod > 0 {
                archive.write_entry(&part, updated.as_bytes())?;
                parts_touched.push(part);
                paragraphs_modified += p_mod;
                replacements += reps;
            }
        }
    } else if let Some(ref append_text) = req.append_paragraph {
        let doc_xml = archive.read_entry_utf8("word/document.xml")?;
        let updated = append_paragraph_to_body(&doc_xml, append_text)?;
        archive.write_entry("word/document.xml", updated.as_bytes())?;
        parts_touched.push("word/document.xml".to_string());
        paragraphs_modified += 1;
        replacements += 1;
    } else {
        return Err(ZCraftError::invalid_arg(
            "edit_docx requires `selector`+`text`, `find`+`replace`, or `append_paragraph`",
            "Specify a target selector (`p[0]` / `table[0].r[1].c[2]`), a literal `find`/`replace`, or `append_paragraph`.",
        ));
    }

    let bytes = archive.to_bytes()?;
    let receipt = DocxEditReceipt {
        bytes: bytes.len(),
        paragraphs_modified,
        replacements,
        untouched_parts_preserved: total_parts.saturating_sub(parts_touched.len()),
        parts_touched,
    };
    Ok((bytes, receipt))
}

// ── 2. Native Word Tracked Changes (<w:ins>/<w:del>) & Comments (<w:comment>) ─

pub fn redline_docx_bytes(
    source_bytes: &[u8],
    req: &DocxRedlineRequest,
) -> ZCraftResult<(Vec<u8>, DocxRedlineReceipt)> {
    let mut archive = OoxmlArchive::from_bytes(source_bytes)?;
    let doc_xml = archive.read_entry_utf8("word/document.xml")?;
    let author = match req.author.trim().is_empty() {
        true => "Zenko".to_string(),
        false => req.author.trim().to_string(),
    };
    let date_iso = req
        .timestamp_iso
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("2026-01-01T00:00:00Z")
        .to_string();

    let mut next_rev_id = find_max_w_id(&doc_xml) + 1;
    let mut next_comment_id = if archive.contains("word/comments.xml")
        && let Ok(cxml) = archive.read_entry_utf8("word/comments.xml")
    {
        find_max_w_id(&cxml) + 1
    } else {
        1
    };

    let mut paragraphs_redlined = 0usize;
    let mut insertions = 0usize;
    let mut deletions = 0usize;
    let mut pending_comments: Vec<(u32, String)> = Vec::new();

    let target_para_idx = match req.selector.as_deref() {
        Some(sel) => match parse_node_selector(sel)? {
            NodeSelector::Paragraph(idx) => Some(idx),
            other => {
                return Err(ZCraftError::invalid_arg(
                    format!("redline selector `{other:?}` must target a paragraph `p[N]`"),
                    "Pass `selector: \"p[N]\"` or use `find` + `replace`.",
                ));
            }
        },
        None => None,
    };

    if target_para_idx.is_none() && req.find.as_deref().is_none_or(str::is_empty) {
        return Err(ZCraftError::invalid_arg(
            "redline_docx requires `find` or `selector` (`p[N]`)",
            "Provide `find` + `replace` (or `selector: \"p[N]\"` + `replace`) to emit Tracked Changes.",
        ));
    }

    let spans = locate_paragraph_spans(&doc_xml);
    let mut out = String::with_capacity(doc_xml.len() + 512);
    let mut last = 0usize;
    let mut body_para_counter = 0usize;

    for span in spans {
        let para_xml = &doc_xml[span.start..span.end];
        let plain = extract_paragraph_plain_text(para_xml);
        let is_non_empty_body = !span.in_table && !plain.trim().is_empty();
        let current_body_idx = body_para_counter;
        if is_non_empty_body {
            body_para_counter += 1;
        }

        let new_plain_opt = if let Some(want_idx) = target_para_idx {
            if is_non_empty_body && current_body_idx == want_idx {
                Some(req.replace.clone())
            } else {
                None
            }
        } else if let Some(find) = req.find.as_deref() {
            if plain.contains(find) {
                Some(plain.replace(find, &req.replace))
            } else {
                None
            }
        } else {
            None
        };

        if let Some(new_plain) = new_plain_opt
            && new_plain != plain
        {
            out.push_str(&doc_xml[last..span.start]);
            let comment_id_opt = req
                .comment
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|c| {
                    let cid = next_comment_id;
                    next_comment_id += 1;
                    pending_comments.push((cid, c.to_string()));
                    cid
                });
            let (redlined_p, ins, del) = build_redlined_paragraph_xml(
                para_xml,
                &plain,
                &new_plain,
                &author,
                &date_iso,
                &mut next_rev_id,
                comment_id_opt,
            );
            out.push_str(&redlined_p);
            last = span.end;
            paragraphs_redlined += 1;
            insertions += ins;
            deletions += del;
        }
    }
    out.push_str(&doc_xml[last..]);

    if paragraphs_redlined > 0 {
        archive.write_entry("word/document.xml", out.as_bytes())?;
    }
    let comments_added = pending_comments.len();
    if !pending_comments.is_empty() {
        append_word_comments(&mut archive, &pending_comments, &author, &date_iso)?;
    }

    let bytes = archive.to_bytes()?;
    let receipt = DocxRedlineReceipt {
        bytes: bytes.len(),
        paragraphs_redlined,
        insertions,
        deletions,
        comments_added,
        author,
    };
    Ok((bytes, receipt))
}

// ── 3. Lossless Template Filling Across Coalesced Runs ───────────────────────

pub fn fill_docx_template_bytes(
    source_bytes: &[u8],
    variables: &Value,
) -> ZCraftResult<(Vec<u8>, DocxTemplateReceipt)> {
    let mut archive = OoxmlArchive::from_bytes(source_bytes)?;
    let xml_targets = collect_editable_xml_parts(&archive);
    let mut total_subs = 0usize;
    let mut parts_touched = Vec::new();
    let mut unresolved_keys = Vec::new();

    for part in xml_targets {
        let xml = archive.read_entry_utf8(&part)?;
        if !xml.contains("{{") && !plain_has_braces(&xml) {
            continue;
        }
        let mut part_unresolved = Vec::new();
        let (updated, p_mod, subs) = rewrite_paragraphs_in_xml(&xml, |plain| {
            if !plain.contains("{{") {
                return None;
            }
            let res = render_template(plain, variables);
            for k in res.unresolved_keys {
                if !part_unresolved.contains(&k) {
                    part_unresolved.push(k);
                }
            }
            if res.substitutions > 0 && res.rendered != plain {
                Some((res.rendered, res.substitutions))
            } else {
                None
            }
        });
        for k in part_unresolved {
            if !unresolved_keys.contains(&k) {
                unresolved_keys.push(k);
            }
        }
        if p_mod > 0 {
            archive.write_entry(&part, updated.as_bytes())?;
            parts_touched.push(part);
            total_subs += subs;
        }
    }

    let bytes = archive.to_bytes()?;
    let receipt = DocxTemplateReceipt {
        bytes: bytes.len(),
        substitutions: total_subs,
        parts_touched,
        unresolved_keys,
    };
    Ok((bytes, receipt))
}

// ── 4. Pure-Rust DOCX -> PDF (via krilla) & DOCX -> Markdown ─────────────────

pub fn docx_to_pdf_bytes(
    docx_bytes: &[u8],
    theme: Option<&str>,
    page_size: Option<&str>,
) -> ZCraftResult<(Vec<u8>, PdfBuildReceipt)> {
    let (summary, embedded_media) = inspect_docx_with_media(docx_bytes, None)?;
    let resolved_theme = theme
        .map(ToOwned::to_owned)
        .or_else(|| summary.detected_theme.clone());
    let mut blocks = summary.doc.blocks;
    // `word/create.rs` emits both `<dc:title>` and a leading `<w:pStyle w:val="Title"/>` heading;
    // drop the redundant leading heading when `PdfCreateSpec.title` already renders the cover banner.
    if let Some(doc_title) = summary.doc.metadata.title.as_deref()
        && let Some(ZCraftBlock::Heading { level: 1, text }) = blocks.first()
        && text.trim().eq_ignore_ascii_case(doc_title.trim())
    {
        blocks.remove(0);
    }
    let spec = PdfCreateSpec {
        title: summary.doc.metadata.title.clone(),
        subtitle: None,
        author: summary.doc.metadata.author.clone(),
        subject: summary.doc.metadata.subject.clone(),
        header_text: summary.doc.metadata.title.clone(),
        theme: resolved_theme,
        page_size: page_size.map(ToOwned::to_owned),
        margin_pt: None,
        page_numbers: true,
        watermark: None,
        markdown: None,
        blocks,
        embedded_media,
        ..Default::default()
    };
    build_pdf_bytes(&spec)
}

pub fn docx_to_markdown(docx_bytes: &[u8]) -> ZCraftResult<String> {
    let summary = inspect_docx_bytes(docx_bytes, None)?;
    let mut md = String::new();
    append_blocks_markdown(&mut md, &summary.doc.blocks);
    Ok(md)
}

fn append_blocks_markdown(md: &mut String, blocks: &[ZCraftBlock]) {
    for block in blocks {
        match block {
            ZCraftBlock::Heading { level, text } => {
                md.push_str(&"#".repeat((*level).clamp(1, 6) as usize));
                md.push(' ');
                md.push_str(text);
                md.push_str("\n\n");
            }
            ZCraftBlock::Paragraph { text, .. } => {
                md.push_str(text);
                md.push_str("\n\n");
            }
            ZCraftBlock::BulletList { items } => {
                for item in items {
                    md.push_str("- ");
                    md.push_str(item);
                    md.push('\n');
                }
                md.push('\n');
            }
            ZCraftBlock::OrderedList { items } => {
                for (i, item) in items.iter().enumerate() {
                    md.push_str(&format!("{}. {item}\n", i + 1));
                }
                md.push('\n');
            }
            ZCraftBlock::TaskList { items } => {
                for item in items {
                    md.push_str(if item.checked { "- [x] " } else { "- [ ] " });
                    md.push_str(&item.text);
                    md.push('\n');
                }
                md.push('\n');
            }
            ZCraftBlock::Table { headers, rows, .. } => {
                if !headers.is_empty() {
                    md.push_str("| ");
                    md.push_str(&headers.join(" | "));
                    md.push_str(" |\n| ");
                    md.push_str(&vec!["---"; headers.len()].join(" | "));
                    md.push_str(" |\n");
                }
                for row in rows {
                    md.push_str("| ");
                    md.push_str(&row.join(" | "));
                    md.push_str(" |\n");
                }
                md.push('\n');
            }
            ZCraftBlock::Callout { title, text } => {
                if let Some(t) = title {
                    md.push_str(&format!("> **{t}:** {text}\n\n"));
                } else {
                    md.push_str(&format!("> {text}\n\n"));
                }
            }
            ZCraftBlock::CodeBlock { language, code } => {
                md.push_str("```");
                if let Some(l) = language {
                    md.push_str(l);
                }
                md.push('\n');
                md.push_str(code);
                md.push_str("\n```\n\n");
            }
            ZCraftBlock::Divider => md.push_str("---\n\n"),
            ZCraftBlock::PageBreak => md.push_str("\n<!-- pagebreak -->\n\n"),
            ZCraftBlock::KeyValue { pairs } => {
                for (k, v) in pairs {
                    md.push_str(&format!("- **{k}:** {v}\n"));
                }
                md.push('\n');
            }
            ZCraftBlock::Image { path, caption, .. } => {
                md.push_str(&format!("![{}]({path})\n\n", caption.as_deref().unwrap_or("")));
            }
            ZCraftBlock::Chart { chart } => {
                if let Some(ref t) = chart.title {
                    md.push_str(&format!("### Chart: {t} ({})\n\n", chart.kind.as_str()));
                }
            }
            ZCraftBlock::QrCode { data, label, .. } => {
                if let Some(lbl) = label {
                    md.push_str(&format!("[QR: {lbl} — {data}]\n\n"));
                } else {
                    md.push_str(&format!("[QR: {data}]\n\n"));
                }
            }
            ZCraftBlock::Card {
                title,
                subtitle,
                blocks: inner,
                ..
            } => {
                if let Some(t) = title {
                    md.push_str(&format!("### {t}\n\n"));
                }
                if let Some(sub) = subtitle {
                    md.push_str(&format!("*{sub}*\n\n"));
                }
                append_blocks_markdown(md, inner);
            }
            ZCraftBlock::Columns { columns, .. } => {
                for col in columns {
                    append_blocks_markdown(md, col);
                }
            }
            ZCraftBlock::Equation { latex, .. } => {
                md.push_str("$$\n");
                md.push_str(latex);
                md.push_str("\n$$\n\n");
            }
        }
    }
}

// ── Zero-Regex Paragraph Span Scanner & XML Rewriters ────────────────────────

#[derive(Debug, Clone, Copy)]
struct ParagraphSpan {
    start: usize,
    end: usize,
    in_table: bool,
}

fn collect_editable_xml_parts(archive: &OoxmlArchive) -> Vec<String> {
    let mut parts = Vec::new();
    if archive.contains("word/document.xml") {
        parts.push("word/document.xml".to_string());
    }
    for name in archive.entry_names() {
        if (name.starts_with("word/header") || name.starts_with("word/footer"))
            && name.ends_with(".xml")
        {
            parts.push(name.clone());
        }
    }
    parts
}

fn plain_has_braces(xml: &str) -> bool {
    xml.contains('{') && xml.contains('}')
}

/// Deterministically locates every `<w:p ...>...</w:p>` byte span (tracking table context cleanly).
fn locate_paragraph_spans(xml: &str) -> Vec<ParagraphSpan> {
    let mut spans = Vec::new();
    let bytes = xml.as_bytes();
    let mut pos = 0usize;
    let mut tbl_depth = 0usize;
    let mut p_depth = 0usize;
    let mut p_start = 0usize;
    let mut p_in_table = false;

    while pos < bytes.len() {
        let Some(lt_rel) = bytes[pos..].iter().position(|&b| b == b'<') else {
            break;
        };
        let lt = pos + lt_rel;
        if xml[lt..].starts_with("<!--") {
            pos = xml[lt + 4..]
                .find("-->")
                .map_or(bytes.len(), |r| lt + 4 + r + 3);
            continue;
        }
        let Some(gt_rel) = find_gt_outside_quotes(&bytes[lt + 1..]) else {
            break;
        };
        let gt = lt + 1 + gt_rel;
        let inside = xml[lt + 1..gt].trim();
        let after = gt + 1;

        if inside.starts_with('?') || inside.starts_with('!') {
            pos = after;
            continue;
        }
        let is_end = inside.starts_with('/');
        let is_empty = !is_end && inside.ends_with('/');
        let raw_name = inside
            .trim_start_matches('/')
            .trim_end_matches('/')
            .split(|c: char| c.is_ascii_whitespace())
            .next()
            .unwrap_or("");
        let loc = local_name(raw_name);

        if !is_empty {
            match (loc, is_end) {
                ("tbl", false) => tbl_depth += 1,
                ("tbl", true) => tbl_depth = tbl_depth.saturating_sub(1),
                ("p", false) => {
                    if p_depth == 0 {
                        p_start = lt;
                        p_in_table = tbl_depth > 0;
                    }
                    p_depth += 1;
                }
                ("p", true) => {
                    if p_depth > 0 {
                        p_depth -= 1;
                        if p_depth == 0 {
                            spans.push(ParagraphSpan {
                                start: p_start,
                                end: after,
                                in_table: p_in_table,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        pos = after;
    }
    spans
}

fn find_gt_outside_quotes(bytes: &[u8]) -> Option<usize> {
    let mut q: Option<u8> = None;
    for (idx, &b) in bytes.iter().enumerate() {
        match q {
            Some(c) if b == c => q = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => q = Some(b),
            None if b == b'>' => return Some(idx),
            None => {}
        }
    }
    None
}

fn extract_paragraph_plain_text(para_xml: &str) -> String {
    let mut text = String::new();
    let mut in_t = false;
    let mut del_depth = 0usize;
    for ev in scan_xml_events(para_xml) {
        match ev {
            XmlEvent::StartTag { name, .. } => match local_name(name) {
                "del" => del_depth += 1,
                "t" if del_depth == 0 => in_t = true,
                _ => {}
            },
            XmlEvent::EndTag { name } => match local_name(name) {
                "t" => in_t = false,
                "del" => del_depth = del_depth.saturating_sub(1),
                _ => {}
            },
            XmlEvent::EmptyTag { name, .. } if del_depth == 0 => match local_name(name) {
                "tab" => text.push('\t'),
                "br" => text.push('\n'),
                _ => {}
            },
            XmlEvent::Text(raw) if in_t && del_depth == 0 => {
                text.push_str(&decode_xml_entities(raw));
            }
            _ => {}
        }
    }
    text
}

/// Extracts exact opening `<w:p ...>`, preserved `<w:pPr>...</w:pPr>`, and first `<w:rPr>...</w:rPr>`.
fn extract_paragraph_chrome(para_xml: &str) -> (String, String, String) {
    let open_end = find_gt_outside_quotes(&para_xml.as_bytes()[1..]).map_or(0, |r| r + 2);
    let open_tag = match open_end > 0 && open_end <= para_xml.len() {
        true => para_xml[..open_end].to_string(),
        false => "<w:p>".to_string(),
    };
    let ppr = extract_first_element_slice(para_xml, "pPr").unwrap_or_default();
    let rpr = extract_first_element_slice(para_xml, "rPr").unwrap_or_default();
    (open_tag, ppr, rpr)
}

fn extract_first_element_slice(xml: &str, target_local: &str) -> Option<String> {
    let bytes = xml.as_bytes();
    let mut pos = 0usize;
    let mut depth = 0usize;
    let mut start = 0usize;

    while pos < bytes.len() {
        let lt_rel = bytes[pos..].iter().position(|&b| b == b'<')?;
        let lt = pos + lt_rel;
        let gt_rel = find_gt_outside_quotes(&bytes[lt + 1..])?;
        let gt = lt + 1 + gt_rel;
        let inside = xml[lt + 1..gt].trim();
        let after = gt + 1;

        let is_end = inside.starts_with('/');
        let is_empty = !is_end && inside.ends_with('/');
        let raw_name = inside
            .trim_start_matches('/')
            .trim_end_matches('/')
            .split(|c: char| c.is_ascii_whitespace())
            .next()
            .unwrap_or("");
        if local_name(raw_name) == target_local {
            if is_empty && depth == 0 {
                return Some(xml[lt..after].to_string());
            } else if !is_end {
                if depth == 0 {
                    start = lt;
                }
                depth += 1;
            } else if depth > 0 {
                depth -= 1;
                if depth == 0 {
                    return Some(xml[start..after].to_string());
                }
            }
        }
        pos = after;
    }
    None
}

fn rebuild_coalesced_paragraph(para_xml: &str, new_text: &str) -> String {
    let (open_tag, ppr, rpr) = extract_paragraph_chrome(para_xml);
    format!(
        r#"{open_tag}{ppr}<w:r>{rpr}<w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
        escape_xml(new_text)
    )
}

fn rewrite_paragraphs_in_xml<F>(xml: &str, mut transform: F) -> (String, usize, usize)
where
    F: FnMut(&str) -> Option<(String, usize)>,
{
    let spans = locate_paragraph_spans(xml);
    let mut out = String::with_capacity(xml.len());
    let mut last = 0usize;
    let mut p_modified = 0usize;
    let mut total_ops = 0usize;

    for span in spans {
        let para_xml = &xml[span.start..span.end];
        let plain = extract_paragraph_plain_text(para_xml);
        if let Some((new_plain, count)) = transform(&plain) {
            out.push_str(&xml[last..span.start]);
            out.push_str(&rebuild_coalesced_paragraph(para_xml, &new_plain));
            last = span.end;
            p_modified += 1;
            total_ops += count;
        }
    }
    out.push_str(&xml[last..]);
    (out, p_modified, total_ops)
}

fn replace_paragraph_by_index(
    doc_xml: &str,
    target_idx: usize,
    new_text: &str,
) -> ZCraftResult<(String, bool)> {
    let spans = locate_paragraph_spans(doc_xml);
    let mut body_idx = 0usize;
    for span in spans {
        if span.in_table {
            continue;
        }
        let para_xml = &doc_xml[span.start..span.end];
        if extract_paragraph_plain_text(para_xml).trim().is_empty() {
            continue;
        }
        if body_idx == target_idx {
            let mut out = String::with_capacity(doc_xml.len() + new_text.len());
            out.push_str(&doc_xml[..span.start]);
            out.push_str(&rebuild_coalesced_paragraph(para_xml, new_text));
            out.push_str(&doc_xml[span.end..]);
            return Ok((out, true));
        }
        body_idx += 1;
    }
    Err(ZCraftError::invalid_arg(
        format!("paragraph `p[{target_idx}]` out of range (document has {body_idx} non-empty body paragraph(s))"),
        format!("Run `inspect` first or pick an index within 0..{}.", body_idx.saturating_sub(1)),
    ))
}

fn replace_table_cell(
    doc_xml: &str,
    target_table: usize,
    target_row: usize,
    target_col: usize,
    new_text: &str,
) -> ZCraftResult<(String, bool)> {
    // Walk exact byte spans of `<w:tbl>`, `<w:tr>`, `<w:tc>`, and first `<w:p>` inside the matching cell
    let bytes = doc_xml.as_bytes();
    let mut pos = 0usize;
    let mut tbl_depth = 0usize;
    let mut tbl_idx = 0usize;
    let mut row_idx = 0usize;
    let mut col_idx = 0usize;
    let mut in_target_cell = false;
    let mut cell_start = 0usize;

    while pos < bytes.len() {
        let Some(lt_rel) = bytes[pos..].iter().position(|&b| b == b'<') else {
            break;
        };
        let lt = pos + lt_rel;
        let Some(gt_rel) = find_gt_outside_quotes(&bytes[lt + 1..]) else {
            break;
        };
        let gt = lt + 1 + gt_rel;
        let inside = doc_xml[lt + 1..gt].trim();
        let after = gt + 1;
        let is_end = inside.starts_with('/');
        let is_empty = !is_end && inside.ends_with('/');
        let raw_name = inside
            .trim_start_matches('/')
            .trim_end_matches('/')
            .split(|c: char| c.is_ascii_whitespace())
            .next()
            .unwrap_or("");
        let loc = local_name(raw_name);

        if !is_empty {
            match (loc, is_end) {
                ("tbl", false) => {
                    tbl_depth += 1;
                    if tbl_depth == 1 {
                        row_idx = 0;
                    }
                }
                ("tbl", true) => {
                    if tbl_depth == 1 {
                        tbl_idx += 1;
                    }
                    tbl_depth = tbl_depth.saturating_sub(1);
                }
                ("tr", false) if tbl_depth == 1 => {
                    col_idx = 0;
                }
                ("tr", true) if tbl_depth == 1 => {
                    row_idx += 1;
                }
                ("tc", false) if tbl_depth == 1 => {
                    if tbl_idx == target_table && row_idx == target_row && col_idx == target_col {
                        in_target_cell = true;
                        cell_start = lt;
                    }
                }
                ("tc", true) if tbl_depth == 1 => {
                    if in_target_cell {
                        let cell_xml = &doc_xml[cell_start..after];
                        let cell_spans = locate_paragraph_spans(cell_xml);
                        let replaced_cell = if let Some(first_p) = cell_spans.first() {
                            let mut c = String::with_capacity(cell_xml.len() + new_text.len());
                            c.push_str(&cell_xml[..first_p.start]);
                            c.push_str(&rebuild_coalesced_paragraph(
                                &cell_xml[first_p.start..first_p.end],
                                new_text,
                            ));
                            c.push_str(&cell_xml[first_p.end..]);
                            c
                        } else {
                            format!(
                                r#"<w:tc><w:p><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p></w:tc>"#,
                                escape_xml(new_text)
                            )
                        };
                        let mut out = String::with_capacity(doc_xml.len() + new_text.len());
                        out.push_str(&doc_xml[..cell_start]);
                        out.push_str(&replaced_cell);
                        out.push_str(&doc_xml[after..]);
                        return Ok((out, true));
                    }
                    col_idx += 1;
                }
                _ => {}
            }
        }
        pos = after;
    }

    Err(ZCraftError::invalid_arg(
        format!("table cell `table[{target_table}].r[{target_row}].c[{target_col}]` not found"),
        "Run `inspect` to verify the exact 0-based table, row, and column indices.",
    ))
}

fn append_paragraph_to_body(doc_xml: &str, text: &str) -> ZCraftResult<String> {
    let para = format!(
        r#"<w:p><w:pPr><w:spacing w:after="140"/></w:pPr><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
        escape_xml(text)
    );
    if let Some(pos) = doc_xml.rfind("<w:sectPr") {
        let mut out = String::with_capacity(doc_xml.len() + para.len());
        out.push_str(&doc_xml[..pos]);
        out.push_str(&para);
        out.push_str(&doc_xml[pos..]);
        return Ok(out);
    }
    if let Some(pos) = doc_xml.rfind("</w:body>") {
        let mut out = String::with_capacity(doc_xml.len() + para.len());
        out.push_str(&doc_xml[..pos]);
        out.push_str(&para);
        out.push_str(&doc_xml[pos..]);
        return Ok(out);
    }
    Err(ZCraftError::format(
        "invalid DOCX `word/document.xml`: missing `</w:body>`",
        "Verify the document is a valid `.docx` file.",
    ))
}

fn build_redlined_paragraph_xml(
    para_xml: &str,
    old_plain: &str,
    new_plain: &str,
    author: &str,
    date_iso: &str,
    next_rev_id: &mut u32,
    comment_id: Option<u32>,
) -> (String, usize, usize) {
    let (open_tag, ppr, rpr) = extract_paragraph_chrome(para_xml);
    let author_esc = escape_xml(author);
    let date_esc = escape_xml(date_iso);
    let diff = TextDiff::from_words(old_plain, new_plain);

    let mut body = String::new();
    let mut ins_count = 0usize;
    let mut del_count = 0usize;

    if let Some(cid) = comment_id {
        body.push_str(&format!(r#"<w:commentRangeStart w:id="{cid}"/>"#));
    }

    for change in diff.iter_all_changes() {
        let val = escape_xml(change.value());
        match change.tag() {
            ChangeTag::Equal => {
                body.push_str(&format!(
                    r#"<w:r>{rpr}<w:t xml:space="preserve">{val}</w:t></w:r>"#
                ));
            }
            ChangeTag::Delete => {
                let id = *next_rev_id;
                *next_rev_id += 1;
                del_count += 1;
                body.push_str(&format!(
                    r#"<w:del w:id="{id}" w:author="{author_esc}" w:date="{date_esc}"><w:r>{rpr}<w:delText xml:space="preserve">{val}</w:delText></w:r></w:del>"#
                ));
            }
            ChangeTag::Insert => {
                let id = *next_rev_id;
                *next_rev_id += 1;
                ins_count += 1;
                body.push_str(&format!(
                    r#"<w:ins w:id="{id}" w:author="{author_esc}" w:date="{date_esc}"><w:r>{rpr}<w:t xml:space="preserve">{val}</w:t></w:r></w:ins>"#
                ));
            }
        }
    }

    if let Some(cid) = comment_id {
        body.push_str(&format!(
            r#"<w:commentRangeEnd w:id="{cid}"/><w:r><w:commentReference w:id="{cid}"/></w:r>"#
        ));
    }

    (format!("{open_tag}{ppr}{body}</w:p>"), ins_count, del_count)
}

fn find_max_w_id(xml: &str) -> u32 {
    let mut max_id = 0u32;
    for ev in scan_xml_events(xml) {
        if let XmlEvent::StartTag { attrs_raw, .. } | XmlEvent::EmptyTag { attrs_raw, .. } = ev
            && let Some(raw) = extract_xml_attr(attrs_raw, "w:id")
            && let Ok(n) = raw.parse::<u32>()
        {
            max_id = max_id.max(n);
        }
    }
    max_id
}

fn append_word_comments(
    archive: &mut OoxmlArchive,
    comments: &[(u32, String)],
    author: &str,
    date_iso: &str,
) -> ZCraftResult<()> {
    let author_esc = escape_xml(author);
    let date_esc = escape_xml(date_iso);
    let mut entries_xml = String::new();
    for (cid, text) in comments {
        entries_xml.push_str(&format!(
            r#"<w:comment w:id="{cid}" w:author="{author_esc}" w:date="{date_esc}" w:initials="ZK"><w:p><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p></w:comment>"#,
            escape_xml(text)
        ));
    }

    let updated_comments = if archive.contains("word/comments.xml") {
        let existing = archive.read_entry_utf8("word/comments.xml")?;
        if let Some(pos) = existing.rfind("</w:comments>") {
            let mut s = String::with_capacity(existing.len() + entries_xml.len());
            s.push_str(&existing[..pos]);
            s.push_str(&entries_xml);
            s.push_str(&existing[pos..]);
            s
        } else {
            format!(
                r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{entries_xml}</w:comments>"#
            )
        }
    } else {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:comments xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">{entries_xml}</w:comments>"#
        )
    };
    archive.write_entry("word/comments.xml", updated_comments.as_bytes())?;

    // Register comments override in `[Content_Types].xml` if absent
    if archive.contains("[Content_Types].xml") {
        let ct = archive.read_entry_utf8("[Content_Types].xml")?;
        if !ct.contains("/word/comments.xml")
            && let Some(pos) = ct.rfind("</Types>")
        {
            let override_el = r#"<Override PartName="/word/comments.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.comments+xml"/>"#;
            let mut s = String::with_capacity(ct.len() + override_el.len());
            s.push_str(&ct[..pos]);
            s.push_str(override_el);
            s.push_str(&ct[pos..]);
            archive.write_entry("[Content_Types].xml", s.as_bytes())?;
        }
    }

    // Register comments relationship in `word/_rels/document.xml.rels` if absent
    let rels_path = "word/_rels/document.xml.rels";
    if archive.contains(rels_path) {
        let rels = archive.read_entry_utf8(rels_path)?;
        if !rels.contains("comments.xml")
            && let Some(pos) = rels.rfind("</Relationships>")
        {
            let rel_el = r#"<Relationship Id="rIdZCraftComments" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/comments" Target="comments.xml"/>"#;
            let mut s = String::with_capacity(rels.len() + rel_el.len());
            s.push_str(&rels[..pos]);
            s.push_str(rel_el);
            s.push_str(&rels[pos..]);
            archive.write_entry(rels_path, s.as_bytes())?;
        }
    }
    Ok(())
}
