//! Pure-Rust Word Tracked Changes (`<w:ins>` / `<w:del>`) accept/reject engine & margin comment
//! manager (inspired by `wordcraft`, zero regex, zero `.unwrap()`, zero new crates).
//!
//! Operates directly over `OoxmlArchive` with stack-based XML byte-span rewriting, preserving all
//! untouched parts (images, charts, styles, headers/footers, themes) byte-for-byte intact.

use crate::constants::DOCX_REVIEW_MODES;
use crate::error::{ZCraftError, ZCraftResult};
use crate::ooxml::{OoxmlArchive, XmlEvent, decode_xml_entities, scan_xml_events};
use crate::word::inspect::{extract_xml_attr, local_name};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DocxReviewMode {
    List,
    AcceptAll,
    RejectAll,
    AcceptByAuthor,
    RejectByAuthor,
}

impl DocxReviewMode {
    pub fn parse(raw: &str) -> ZCraftResult<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "list" | "inspect" => Ok(Self::List),
            "accept_all" | "accept" => Ok(Self::AcceptAll),
            "reject_all" | "reject" => Ok(Self::RejectAll),
            "accept_by_author" => Ok(Self::AcceptByAuthor),
            "reject_by_author" => Ok(Self::RejectByAuthor),
            other => Err(ZCraftError::invalid_arg(
                format!("unsupported review_docx mode `{other}`"),
                format!("Valid modes: {}", DOCX_REVIEW_MODES.join(", ")),
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::List => "list",
            Self::AcceptAll => "accept_all",
            Self::RejectAll => "reject_all",
            Self::AcceptByAuthor => "accept_by_author",
            Self::RejectByAuthor => "reject_by_author",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DocxReviewRequest {
    /// Review operation: `list` | `accept_all` | `reject_all` | `accept_by_author` | `reject_by_author`
    #[serde(default = "default_list")]
    pub mode: String,
    /// Required when `mode` is `accept_by_author` or `reject_by_author` (case-insensitive match)
    #[serde(default)]
    pub author: Option<String>,
    /// Remove all Word margin comments when true
    #[serde(default)]
    pub remove_comments: bool,
    /// Optional specific comment IDs to remove/resolve (e.g. `["1", "2"]`)
    #[serde(default)]
    pub resolve_comment_ids: Vec<String>,
}

fn default_list() -> String {
    "list".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackedChangeInfo {
    pub id: String,
    pub kind: String,
    pub author: String,
    pub date: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WordCommentInfo {
    pub id: String,
    pub author: String,
    pub date: String,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocxReviewReceipt {
    pub bytes: usize,
    pub mode: String,
    pub insertions_found: usize,
    pub deletions_found: usize,
    pub insertions_accepted: usize,
    pub insertions_rejected: usize,
    pub deletions_accepted: usize,
    pub deletions_rejected: usize,
    pub comments_removed: usize,
    pub remaining_insertions: usize,
    pub remaining_deletions: usize,
    pub remaining_comments: usize,
    pub tracked_changes: Vec<TrackedChangeInfo>,
    pub comments: Vec<WordCommentInfo>,
    pub untouched_parts_preserved: usize,
}

/// Lists, accepts, or rejects Word Tracked Changes (`<w:ins>` / `<w:del>`) and manages margin
/// comments (`word/comments.xml`) deterministically while preserving untouched OOXML parts!
pub fn review_docx_bytes(
    source_bytes: &[u8],
    req: &DocxReviewRequest,
) -> ZCraftResult<(Vec<u8>, DocxReviewReceipt)> {
    let mode = DocxReviewMode::parse(&req.mode)?;
    let author_filter = req
        .author
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if matches!(
        mode,
        DocxReviewMode::AcceptByAuthor | DocxReviewMode::RejectByAuthor
    ) && author_filter.is_none()
    {
        return Err(ZCraftError::invalid_arg(
            format!("mode `{}` requires non-empty `author`", mode.as_str()),
            "Pass `author: \"Legal\"` alongside `accept_by_author` or `reject_by_author`.",
        ));
    }

    let mut archive = OoxmlArchive::from_bytes(source_bytes)?;
    let total_parts = archive.entry_names().len();
    let xml_parts = collect_reviewable_parts(&archive);
    if xml_parts.is_empty() {
        return Err(ZCraftError::format(
            "invalid DOCX package: missing `word/document.xml`",
            "Verify the file is a valid `.docx` document.",
        ));
    }

    // 1. Collect tracked changes across document + headers/footers
    let mut tracked_changes = Vec::new();
    for part in &xml_parts {
        if let Ok(xml) = archive.read_entry_utf8(part) {
            tracked_changes.extend(scan_tracked_changes(&xml));
        }
    }
    let insertions_found = tracked_changes
        .iter()
        .filter(|c| c.kind == "insertion")
        .count();
    let deletions_found = tracked_changes
        .iter()
        .filter(|c| c.kind == "deletion")
        .count();

    let comments_before = if archive.contains("word/comments.xml")
        && let Ok(cxml) = archive.read_entry_utf8("word/comments.xml")
    {
        scan_word_comments(&cxml)
    } else {
        Vec::new()
    };

    let mut parts_touched = 0usize;
    let mut ins_acc = 0usize;
    let mut ins_rej = 0usize;
    let mut del_acc = 0usize;
    let mut del_rej = 0usize;
    let mut comments_removed = 0usize;

    // 2. Rewrite tracked changes when mode != List
    if mode != DocxReviewMode::List {
        for part in &xml_parts {
            let xml = archive.read_entry_utf8(part)?;
            let (rewritten, stats) = rewrite_tracked_changes_xml(&xml, mode, author_filter);
            if stats.changed() {
                archive.write_entry(part, rewritten.as_bytes())?;
                parts_touched += 1;
                ins_acc += stats.ins_accepted;
                ins_rej += stats.ins_rejected;
                del_acc += stats.del_accepted;
                del_rej += stats.del_rejected;
            }
        }
    }

    // 3. Remove/resolve comments if requested
    let remove_ids: HashSet<String> = if req.remove_comments {
        comments_before.iter().map(|c| c.id.clone()).collect()
    } else {
        req.resolve_comment_ids
            .iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    };

    if !remove_ids.is_empty() {
        if archive.contains("word/comments.xml") {
            let cxml = archive.read_entry_utf8("word/comments.xml")?;
            let (new_cxml, removed) = strip_comments_from_xml(&cxml, &remove_ids);
            if removed > 0 {
                archive.write_entry("word/comments.xml", new_cxml.as_bytes())?;
                parts_touched += 1;
                comments_removed = removed;
            }
        }
        for part in &xml_parts {
            let xml = archive.read_entry_utf8(part)?;
            let (cleaned, refs_removed) = strip_comment_markers_from_xml(&xml, &remove_ids);
            if refs_removed > 0 {
                archive.write_entry(part, cleaned.as_bytes())?;
                parts_touched += 1;
            }
        }
    }

    // 4. Re-scan remaining tracked changes & comments for accurate final receipt
    let mut remaining_changes = Vec::new();
    for part in &xml_parts {
        if let Ok(xml) = archive.read_entry_utf8(part) {
            remaining_changes.extend(scan_tracked_changes(&xml));
        }
    }
    let remaining_comments_list = if archive.contains("word/comments.xml")
        && let Ok(cxml) = archive.read_entry_utf8("word/comments.xml")
    {
        scan_word_comments(&cxml)
    } else {
        Vec::new()
    };

    let remaining_insertions = remaining_changes
        .iter()
        .filter(|c| c.kind == "insertion")
        .count();
    let remaining_deletions = remaining_changes
        .iter()
        .filter(|c| c.kind == "deletion")
        .count();

    let bytes = match parts_touched == 0 {
        true => source_bytes.to_vec(),
        false => archive.to_bytes()?,
    };
    let byte_len = bytes.len();

    Ok((
        bytes,
        DocxReviewReceipt {
            bytes: byte_len,
            mode: mode.as_str().to_string(),
            insertions_found,
            deletions_found,
            insertions_accepted: ins_acc,
            insertions_rejected: ins_rej,
            deletions_accepted: del_acc,
            deletions_rejected: del_rej,
            comments_removed,
            remaining_insertions,
            remaining_deletions,
            remaining_comments: remaining_comments_list.len(),
            tracked_changes: match mode == DocxReviewMode::List {
                true => tracked_changes,
                false => remaining_changes,
            },
            comments: match req.remove_comments || !req.resolve_comment_ids.is_empty() {
                true => remaining_comments_list,
                false => comments_before,
            },
            untouched_parts_preserved: total_parts.saturating_sub(parts_touched),
        },
    ))
}

fn collect_reviewable_parts(archive: &OoxmlArchive) -> Vec<String> {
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

fn scan_tracked_changes(xml: &str) -> Vec<TrackedChangeInfo> {
    let mut out = Vec::new();
    let mut active: Option<TrackedChangeInfo> = None;
    let mut depth = 0usize;
    let mut in_text = false;

    for ev in scan_xml_events(xml) {
        match ev {
            XmlEvent::StartTag { name, attrs_raw } => {
                let loc = local_name(name);
                if matches!(loc, "ins" | "del") && active.is_none() {
                    active = Some(TrackedChangeInfo {
                        id: extract_xml_attr(attrs_raw, "w:id")
                            .or_else(|| extract_xml_attr(attrs_raw, "id"))
                            .unwrap_or_default(),
                        kind: match loc {
                            "ins" => "insertion".to_string(),
                            _ => "deletion".to_string(),
                        },
                        author: extract_xml_attr(attrs_raw, "w:author")
                            .or_else(|| extract_xml_attr(attrs_raw, "author"))
                            .unwrap_or_default(),
                        date: extract_xml_attr(attrs_raw, "w:date")
                            .or_else(|| extract_xml_attr(attrs_raw, "date"))
                            .unwrap_or_default(),
                        text: String::new(),
                    });
                    depth = 1;
                } else if active.is_some() {
                    if matches!(loc, "ins" | "del") {
                        depth += 1;
                    } else if matches!(loc, "t" | "delText") {
                        in_text = true;
                    }
                }
            }
            XmlEvent::Text(raw) if active.is_some() && in_text => {
                if let Some(ref mut info) = active {
                    info.text.push_str(&decode_xml_entities(raw));
                }
            }
            XmlEvent::EndTag { name } => {
                let loc = local_name(name);
                if matches!(loc, "t" | "delText") {
                    in_text = false;
                } else if matches!(loc, "ins" | "del") && active.is_some() {
                    depth = depth.saturating_sub(1);
                    if depth == 0
                        && let Some(info) = active.take()
                    {
                        out.push(info);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn scan_word_comments(cxml: &str) -> Vec<WordCommentInfo> {
    let mut out = Vec::new();
    let mut active: Option<WordCommentInfo> = None;
    let mut in_t = false;

    for ev in scan_xml_events(cxml) {
        match ev {
            XmlEvent::StartTag { name, attrs_raw } => match local_name(name) {
                "comment" => {
                    active = Some(WordCommentInfo {
                        id: extract_xml_attr(attrs_raw, "w:id")
                            .or_else(|| extract_xml_attr(attrs_raw, "id"))
                            .unwrap_or_default(),
                        author: extract_xml_attr(attrs_raw, "w:author")
                            .or_else(|| extract_xml_attr(attrs_raw, "author"))
                            .unwrap_or_default(),
                        date: extract_xml_attr(attrs_raw, "w:date")
                            .or_else(|| extract_xml_attr(attrs_raw, "date"))
                            .unwrap_or_default(),
                        text: String::new(),
                    });
                }
                "t" if active.is_some() => in_t = true,
                _ => {}
            },
            XmlEvent::Text(raw) if active.is_some() && in_t => {
                if let Some(ref mut c) = active {
                    c.text.push_str(&decode_xml_entities(raw));
                }
            }
            XmlEvent::EndTag { name } => match local_name(name) {
                "t" => in_t = false,
                "comment" => {
                    if let Some(c) = active.take() {
                        out.push(c);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    out
}

#[derive(Default)]
struct RewriteStats {
    ins_accepted: usize,
    ins_rejected: usize,
    del_accepted: usize,
    del_rejected: usize,
}

impl RewriteStats {
    fn changed(&self) -> bool {
        (self.ins_accepted + self.ins_rejected + self.del_accepted + self.del_rejected) > 0
    }
}

/// Pure-Rust zero-regex byte-span XML rewriter for `<w:ins>` and `<w:del>`.
fn rewrite_tracked_changes_xml(
    xml: &str,
    mode: DocxReviewMode,
    author_filter: Option<&str>,
) -> (String, RewriteStats) {
    let mut stats = RewriteStats::default();
    let mut out = String::with_capacity(xml.len());
    let bytes = xml.as_bytes();
    let mut pos = 0usize;

    while pos < bytes.len() {
        let Some(lt_rel) = bytes[pos..].iter().position(|&b| b == b'<') else {
            out.push_str(&xml[pos..]);
            break;
        };
        let lt = pos + lt_rel;
        out.push_str(&xml[pos..lt]);

        if xml[lt..].starts_with("<!--") {
            let end = xml[lt + 4..]
                .find("-->")
                .map_or(bytes.len(), |r| lt + 4 + r + 3);
            out.push_str(&xml[lt..end]);
            pos = end;
            continue;
        }
        let Some(gt_rel) = find_gt_outside_quotes(&bytes[lt + 1..]) else {
            out.push_str(&xml[lt..]);
            break;
        };
        let gt = lt + 1 + gt_rel;
        let inside = xml[lt + 1..gt].trim();
        let after_open = gt + 1;

        if inside.starts_with('/') || inside.ends_with('/') || inside.starts_with('?') || inside.starts_with('!') {
            out.push_str(&xml[lt..after_open]);
            pos = after_open;
            continue;
        }

        let (raw_name, attrs_raw) = split_tag_name_attrs(inside);
        let loc = local_name(raw_name);
        if matches!(loc, "ins" | "del")
            && let Some((inner_end, close_end)) = find_matching_close(xml, after_open, loc)
        {
            let rev_author = extract_xml_attr(attrs_raw, "w:author")
                .or_else(|| extract_xml_attr(attrs_raw, "author"))
                .unwrap_or_default();
            let author_matches = match author_filter {
                Some(want) => rev_author.trim().eq_ignore_ascii_case(want),
                None => true,
            };
            let is_accept = matches!(
                mode,
                DocxReviewMode::AcceptAll | DocxReviewMode::AcceptByAuthor
            );
            let is_reject = matches!(
                mode,
                DocxReviewMode::RejectAll | DocxReviewMode::RejectByAuthor
            );

            if author_matches && (is_accept || is_reject) {
                let inner_xml = &xml[after_open..inner_end];
                match (loc, is_accept) {
                    ("ins", true) => {
                        // Accept insertion: unwrap inner runs into main paragraph flow
                        stats.ins_accepted += 1;
                        out.push_str(inner_xml);
                    }
                    ("ins", false) => {
                        // Reject insertion: remove entire `<w:ins>...</w:ins>` subtree
                        stats.ins_rejected += 1;
                    }
                    ("del", true) => {
                        // Accept deletion: remove entire `<w:del>...</w:del>` subtree
                        stats.del_accepted += 1;
                    }
                    ("del", false) => {
                        // Reject deletion: restore deleted runs & rename `<w:delText>` -> `<w:t>`!
                        stats.del_rejected += 1;
                        let restored = convert_del_text_to_t(inner_xml);
                        out.push_str(&restored);
                    }
                    _ => {}
                }
                pos = close_end;
                continue;
            }
        }

        out.push_str(&xml[lt..after_open]);
        pos = after_open;
    }

    (out, stats)
}

fn convert_del_text_to_t(xml: &str) -> String {
    xml.replace("<w:delText", "<w:t")
        .replace("</w:delText>", "</w:t>")
        .replace("<delText", "<t")
        .replace("</delText>", "</t>")
}

fn strip_comments_from_xml(cxml: &str, remove_ids: &HashSet<String>) -> (String, usize) {
    let mut out = String::with_capacity(cxml.len());
    let bytes = cxml.as_bytes();
    let mut pos = 0usize;
    let mut removed = 0usize;

    while pos < bytes.len() {
        let Some(lt_rel) = bytes[pos..].iter().position(|&b| b == b'<') else {
            out.push_str(&cxml[pos..]);
            break;
        };
        let lt = pos + lt_rel;
        out.push_str(&cxml[pos..lt]);
        let Some(gt_rel) = find_gt_outside_quotes(&bytes[lt + 1..]) else {
            out.push_str(&cxml[lt..]);
            break;
        };
        let gt = lt + 1 + gt_rel;
        let inside = cxml[lt + 1..gt].trim();
        let after_open = gt + 1;
        if !inside.starts_with('/') && !inside.ends_with('/') {
            let (raw_name, attrs_raw) = split_tag_name_attrs(inside);
            if local_name(raw_name) == "comment"
                && let Some(id) = extract_xml_attr(attrs_raw, "w:id")
                    .or_else(|| extract_xml_attr(attrs_raw, "id"))
                && remove_ids.contains(id.trim())
                && let Some((_, close_end)) = find_matching_close(cxml, after_open, "comment")
            {
                removed += 1;
                pos = close_end;
                continue;
            }
        }
        out.push_str(&cxml[lt..after_open]);
        pos = after_open;
    }
    (out, removed)
}

fn strip_comment_markers_from_xml(xml: &str, remove_ids: &HashSet<String>) -> (String, usize) {
    let mut out = String::with_capacity(xml.len());
    let bytes = xml.as_bytes();
    let mut pos = 0usize;
    let mut removed = 0usize;

    while pos < bytes.len() {
        let Some(lt_rel) = bytes[pos..].iter().position(|&b| b == b'<') else {
            out.push_str(&xml[pos..]);
            break;
        };
        let lt = pos + lt_rel;
        out.push_str(&xml[pos..lt]);
        let Some(gt_rel) = find_gt_outside_quotes(&bytes[lt + 1..]) else {
            out.push_str(&xml[lt..]);
            break;
        };
        let gt = lt + 1 + gt_rel;
        let inside = xml[lt + 1..gt].trim();
        let after_open = gt + 1;
        let is_empty = inside.ends_with('/');
        let (raw_name, attrs_raw) = split_tag_name_attrs(inside.trim_end_matches('/'));
        let loc = local_name(raw_name);
        if is_empty
            && matches!(loc, "commentRangeStart" | "commentRangeEnd" | "commentReference")
            && let Some(id) = extract_xml_attr(attrs_raw, "w:id")
                .or_else(|| extract_xml_attr(attrs_raw, "id"))
            && remove_ids.contains(id.trim())
        {
            removed += 1;
            pos = after_open;
            continue;
        }
        out.push_str(&xml[lt..after_open]);
        pos = after_open;
    }
    (out, removed)
}

fn split_tag_name_attrs(inside: &str) -> (&str, &str) {
    match inside.find(|c: char| c.is_ascii_whitespace()) {
        Some(idx) => (&inside[..idx], inside[idx..].trim()),
        None => (inside, ""),
    }
}

fn find_matching_close(xml: &str, start_after_open: usize, tag_local: &str) -> Option<(usize, usize)> {
    let bytes = xml.as_bytes();
    let mut pos = start_after_open;
    let mut depth = 1usize;

    while pos < bytes.len() {
        let lt_rel = bytes[pos..].iter().position(|&b| b == b'<')?;
        let lt = pos + lt_rel;
        if xml[lt..].starts_with("<!--") {
            pos = xml[lt + 4..]
                .find("-->")
                .map_or(bytes.len(), |r| lt + 4 + r + 3);
            continue;
        }
        let gt_rel = find_gt_outside_quotes(&bytes[lt + 1..])?;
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
        if !is_empty && local_name(raw_name) == tag_local {
            if is_end {
                depth -= 1;
                if depth == 0 {
                    return Some((lt, after));
                }
            } else {
                depth += 1;
            }
        }
        pos = after;
    }
    None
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
