//! Pure-Rust, zero-regex finite-state XML / RSS / Atom / TimedText parser for `zsearch`.
//! Parses Google News RSS, Bing News RSS, arXiv Atom feeds, and YouTube caption XML
//! with deterministic O(N) byte scanning, CDATA handling, and entity decoding.

use crate::html_md::{decode_html_entities, strip_html_tags_text_only};

#[derive(Debug, Clone, Default)]
pub struct FeedEntry {
    pub title: String,
    pub link: String,
    pub summary: String,
    pub published: Option<String>,
    pub source_name: Option<String>,
    pub authors: Vec<String>,
}

/// Deterministic zero-regex RSS 2.0 `<item>` parser (Google News RSS, Bing News RSS, standard feeds).
pub fn parse_rss_items(xml: &str, limit: usize) -> Vec<FeedEntry> {
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while out.len() < limit {
        let Some((body, next)) = next_element_body(xml, cursor, "item") else {
            break;
        };
        cursor = next;
        let title = clean_xml_text(&first_child_text(body, "title").unwrap_or_default());
        let raw_link = clean_xml_text(&first_child_text(body, "link").unwrap_or_default());
        let link = unwrap_feed_redirect(&raw_link);
        if title.is_empty() || link.is_empty() {
            continue;
        }
        let raw_desc = first_child_text(body, "description").unwrap_or_default();
        let desc_decoded = decode_cdata_and_entities(&raw_desc);
        let summary = strip_html_tags_text_only(&desc_decoded);
        let published = first_child_text(body, "pubDate")
            .or_else(|| first_child_text(body, "dc:date"))
            .map(|s| clean_xml_text(&s))
            .filter(|s| !s.is_empty());
        let source_name = first_child_text(body, "source")
            .or_else(|| first_child_text(body, "News:Source"))
            .map(|s| clean_xml_text(&s))
            .filter(|s| !s.is_empty());
        out.push(FeedEntry {
            title,
            link,
            summary,
            published,
            source_name,
            authors: Vec::new(),
        });
    }
    out
}

/// Deterministic zero-regex Atom 1.0 `<entry>` parser (arXiv API & Atom feeds).
pub fn parse_atom_entries(xml: &str, limit: usize) -> Vec<FeedEntry> {
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while out.len() < limit {
        let Some((body, next)) = next_element_body(xml, cursor, "entry") else {
            break;
        };
        cursor = next;
        let title = clean_xml_text(&first_child_text(body, "title").unwrap_or_default());
        let link = extract_atom_link(body)
            .or_else(|| first_child_text(body, "id").map(|s| clean_xml_text(&s)))
            .unwrap_or_default();
        if title.is_empty() || link.is_empty() {
            continue;
        }
        let summary = clean_xml_text(
            &first_child_text(body, "summary")
                .or_else(|| first_child_text(body, "content"))
                .unwrap_or_default(),
        );
        let published = first_child_text(body, "published")
            .or_else(|| first_child_text(body, "updated"))
            .map(|s| clean_xml_text(&s))
            .filter(|s| !s.is_empty());

        let mut authors = Vec::new();
        let mut a_cur = 0usize;
        while authors.len() < 4 {
            let Some((author_body, a_next)) = next_element_body(body, a_cur, "author") else {
                break;
            };
            a_cur = a_next;
            if let Some(name) = first_child_text(author_body, "name") {
                let clean = clean_xml_text(&name);
                if !clean.is_empty() {
                    authors.push(clean);
                }
            }
        }
        out.push(FeedEntry {
            title,
            link,
            summary,
            published,
            source_name: Some("arXiv".into()),
            authors,
        });
    }
    out
}

/// Deterministic zero-regex parser for YouTube TimedText XML (`<text start="...">...</text>`).
pub fn parse_timedtext_captions(xml: &str, max_chars: usize) -> String {
    let mut out = String::new();
    let mut cursor = 0usize;
    while out.len() < max_chars {
        let Some((body, next)) = next_element_body(xml, cursor, "text") else {
            break;
        };
        cursor = next;
        let piece = clean_xml_text(body);
        if piece.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&piece);
    }
    if out.len() > max_chars {
        let end = out.floor_char_boundary(max_chars);
        out.truncate(end);
    }
    out
}

fn next_element_body<'a>(xml: &'a str, from: usize, tag: &str) -> Option<(&'a str, usize)> {
    let bytes = xml.as_bytes();
    let open_prefix = format!("<{tag}");
    let close_marker = format!("</{tag}>");
    let mut pos = from;

    while pos < bytes.len() {
        let rel = find_ascii_case_insensitive(&xml[pos..], &open_prefix)?;
        let start = pos + rel;
        let after_name = start + open_prefix.len();
        if after_name >= bytes.len() {
            return None;
        }
        let next_b = bytes[after_name];
        if !matches!(next_b, b'>' | b' ' | b'\t' | b'\r' | b'\n' | b'/') {
            pos = after_name;
            continue;
        }
        let open_end = find_tag_close(xml, start)?;
        if bytes[open_end.saturating_sub(1)] == b'/' {
            pos = open_end + 1;
            continue;
        }
        let content_start = open_end + 1;
        let close_rel = find_ascii_case_insensitive(&xml[content_start..], &close_marker)?;
        let content_end = content_start + close_rel;
        let next_cursor = content_end + close_marker.len();
        return Some((&xml[content_start..content_end], next_cursor));
    }
    None
}

fn first_child_text(xml: &str, tag: &str) -> Option<String> {
    next_element_body(xml, 0, tag).map(|(body, _)| body.to_string())
}

fn extract_atom_link(entry_xml: &str) -> Option<String> {
    let mut pos = 0usize;
    let mut fallback: Option<String> = None;
    while pos < entry_xml.len() {
        let rel = find_ascii_case_insensitive(&entry_xml[pos..], "<link")?;
        let start = pos + rel;
        let end = find_tag_close(entry_xml, start)?;
        let tag_slice = &entry_xml[start + 5..end];
        let href = extract_xml_attr(tag_slice, "href");
        let rel_attr = extract_xml_attr(tag_slice, "rel").unwrap_or_default();
        if let Some(h) = href {
            let decoded = decode_html_entities(&h);
            if rel_attr.eq_ignore_ascii_case("alternate") || rel_attr.is_empty() {
                return Some(decoded);
            }
            if fallback.is_none() {
                fallback = Some(decoded);
            }
        }
        pos = end + 1;
    }
    fallback
}

fn extract_xml_attr(attrs: &str, want: &str) -> Option<String> {
    let bytes = attrs.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            i += 1;
        }
        let name_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let name = &attrs[name_start..i];
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'=' {
            i += 1;
            continue;
        }
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let (val, next_i) = match bytes[i] {
            q @ (b'"' | b'\'') => {
                let s = i + 1;
                let e = attrs[s..].find(q as char).map(|p| s + p).unwrap_or(attrs.len());
                (&attrs[s..e], (e + 1).min(attrs.len()))
            }
            _ => {
                let s = i;
                let e = attrs[s..]
                    .find(|c: char| c.is_ascii_whitespace() || c == '/')
                    .map(|p| s + p)
                    .unwrap_or(attrs.len());
                (&attrs[s..e], e)
            }
        };
        if name.eq_ignore_ascii_case(want) {
            return Some(val.to_string());
        }
        i = next_i;
    }
    None
}

fn find_tag_close(xml: &str, open_lt: usize) -> Option<usize> {
    let bytes = xml.as_bytes();
    let mut i = open_lt + 1;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        match (quote, bytes[i]) {
            (Some(q), c) if c == q => quote = None,
            (None, c @ (b'"' | b'\'')) => quote = Some(c),
            (None, b'>') => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_ascii_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || nb.len() > hb.len() {
        return None;
    }
    hb.windows(nb.len())
        .position(|win| win.eq_ignore_ascii_case(nb))
}

fn decode_cdata_and_entities(raw: &str) -> String {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix("<![CDATA[")
        .and_then(|s| s.strip_suffix("]]>"))
        .unwrap_or(trimmed);
    decode_html_entities(stripped)
}

fn clean_xml_text(raw: &str) -> String {
    collapse_ws(&decode_cdata_and_entities(raw))
}

fn collapse_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Unwraps Bing News RSS (`bing.com/news/apiclick.aspx?...&url=...`) and Bing Web HTML click
/// (`bing.com/ck/a?...&u=a1<base64url>`) redirect wrappers into the direct publisher URL so
/// deduplication & readability extraction work cleanly (zero regex, zero external crates).
pub fn unwrap_feed_redirect(raw: &str) -> String {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    if let Some((_, query)) = trimmed.split_once('?') {
        match (
            lower.contains(zenko_core::BING_NEWS_APICLICK_MARKER),
            lower.contains(zenko_core::BING_CK_A_MARKER),
        ) {
            (true, _) => {
                for pair in query.split('&') {
                    if let Some(encoded) = pair.strip_prefix("url=") {
                        let decoded = percent_decode_url(encoded);
                        if decoded.starts_with("http://") || decoded.starts_with("https://") {
                            return decoded;
                        }
                    }
                }
            }
            (false, true) => {
                for pair in query.split('&') {
                    if let Some(encoded) = pair.strip_prefix("u=") {
                        let unescaped = percent_decode_url(encoded);
                        if let Some(b64) = unescaped.strip_prefix("a1")
                            && let Some(bytes) = decode_base64_url(b64)
                            && let Ok(decoded) = String::from_utf8(bytes)
                            && (decoded.starts_with("http://") || decoded.starts_with("https://"))
                        {
                            return decoded;
                        }
                    }
                }
            }
            (false, false) => {}
        }
    }
    trimmed.to_string()
}

/// Deterministic zero-dependency RFC 4648 base64 / base64url decoder (tolerates missing `=` padding).
pub fn decode_base64_url(input: &str) -> Option<Vec<u8>> {
    let mut vals: Vec<u8> = Vec::with_capacity(input.len());
    for b in input.bytes() {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => return None,
        };
        vals.push(v);
    }
    let mut out = Vec::with_capacity((vals.len() * 3) / 4);
    let mut i = 0usize;
    while i + 1 < vals.len() {
        let a = vals[i];
        let b = vals[i + 1];
        out.push((a << 2) | (b >> 4));
        if i + 2 < vals.len() {
            let c = vals[i + 2];
            out.push((b << 4) | (c >> 2));
            if i + 3 < vals.len() {
                let d = vals[i + 3];
                out.push((c << 6) | d);
            }
        }
        i += 4;
    }
    Some(out)
}

pub fn percent_decode_url(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                    continue;
                }
                out.push(b'%');
                i += 1;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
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
