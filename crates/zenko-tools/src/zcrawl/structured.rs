//! Zero-regex HTML structured data & hyperlink extractor inspired by Lightpanda (`--dump structured_data`).
//! Extracts JSON-LD (`application/ld+json`), OpenGraph, Twitter Cards, canonical/feed links,
//! HTML tables, and normalized outbound `<a href>` URLs in a single deterministic scan.

use crate::html_md::{decode_html_entities, resolve_href, strip_html_tags_text_only};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use zenko_core::{
    ExtractedHtmlTable, ExtractedMediaItem, StructuredPageData, ZCRAWL_MAX_LINKS_PER_PAGE,
    ZCRAWL_MAX_MEDIA_ITEMS, ZCRAWL_MAX_STRUCTURED_ITEMS, ZCRAWL_MAX_TABLE_ROWS, ZCRAWL_MAX_TABLES,
    ZCRAWL_MEDIA_NOISE_CUES, ZCRAWL_SKIP_EXTENSIONS,
};

/// Extracts Schema.org JSON-LD, OpenGraph, Twitter Card, meta fields, RSS/Atom feeds,
/// and structured HTML tables from raw HTML without regex.
pub fn extract_structured_data(
    html: &str,
    origin: Option<&str>,
    base_dir: Option<&str>,
) -> StructuredPageData {
    let mut out = StructuredPageData::default();
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let lower_bytes = lower.as_bytes();
    let mut pos = 0usize;

    while pos < bytes.len() {
        let Some(rel_lt) = lower[pos..].find('<') else {
            break;
        };
        let tag_start = pos + rel_lt;
        let Some(rel_gt) = find_tag_end(bytes, tag_start) else {
            break;
        };
        let tag_end = rel_gt;
        let inner = &html[tag_start + 1..tag_end];
        let trimmed = inner.trim_start();
        if trimmed.is_empty() || trimmed.starts_with('!') || trimmed.starts_with('/') {
            pos = tag_end + 1;
            continue;
        }

        let name_end = trimmed
            .bytes()
            .position(|b| b.is_ascii_whitespace() || b == b'/')
            .unwrap_or(trimmed.len());
        let tag_name = trimmed[..name_end].to_ascii_lowercase();
        let attr_str = &trimmed[name_end..];

        match tag_name.as_str() {
            "title" => {
                if out.title.is_none()
                    && let Some(close) = find_closing_tag(&lower, tag_end + 1, "</title")
                {
                    let raw = decode_html_entities(html[tag_end + 1..close].trim());
                    let clean = collapse_whitespace(&raw);
                    if !clean.is_empty() {
                        out.title = Some(clean);
                    }
                    pos = close;
                    continue;
                }
            }
            "meta" => {
                let attrs = parse_tag_attrs(attr_str);
                let content = attrs
                    .get("content")
                    .map(|v| collapse_whitespace(&decode_html_entities(v)))
                    .filter(|s| !s.is_empty());
                if let Some(val) = content {
                    if let Some(prop) = attrs.get("property").map(|s| s.to_ascii_lowercase()) {
                        match prop.strip_prefix("og:") {
                            Some(og_key) => {
                                out.open_graph.entry(og_key.to_string()).or_insert(val.clone());
                            }
                            None => match prop.as_str() {
                                "article:published_time" if out.published_at.is_none() => {
                                    out.published_at = Some(val.clone());
                                }
                                "article:author" if out.author.is_none() => {
                                    out.author = Some(val.clone());
                                }
                                _ => {}
                            },
                        }
                    }
                    if let Some(name) = attrs.get("name").map(|s| s.to_ascii_lowercase()) {
                        if let Some(tw_key) = name.strip_prefix("twitter:") {
                            out.twitter_card
                                .entry(tw_key.to_string())
                                .or_insert(val.clone());
                        } else {
                            match name.as_str() {
                                "description" if out.description.is_none() => {
                                    out.description = Some(val);
                                }
                                "author" if out.author.is_none() => {
                                    out.author = Some(val);
                                }
                                "pubdate" | "publish_date" | "date"
                                    if out.published_at.is_none() =>
                                {
                                    out.published_at = Some(val);
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            "link" => {
                let attrs = parse_tag_attrs(attr_str);
                let rel = attrs
                    .get("rel")
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                let href = attrs
                    .get("href")
                    .map(|h| decode_html_entities(h.trim()))
                    .filter(|h| !h.is_empty());
                if let Some(raw_href) = href {
                    let resolved = resolve_href_opt(&raw_href, origin, base_dir);
                    if rel.split_ascii_whitespace().any(|r| r == "canonical")
                        && out.canonical_url.is_none()
                    {
                        out.canonical_url = Some(resolved.clone());
                    } else if rel.split_ascii_whitespace().any(|r| r == "alternate")
                        && let Some(ty) = attrs.get("type").map(|s| s.to_ascii_lowercase())
                        && (ty.contains("rss") || ty.contains("atom") || ty.contains("feed+json"))
                        && out.feeds.len() < 8
                        && !out.feeds.contains(&resolved)
                    {
                        out.feeds.push(resolved);
                    }
                }
            }
            "script" => {
                let attrs = parse_tag_attrs(attr_str);
                let ty = attrs
                    .get("type")
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                if let Some(close) = find_closing_tag(&lower, tag_end + 1, "</script") {
                    if ty.contains("ld+json") && out.json_ld.len() < ZCRAWL_MAX_STRUCTURED_ITEMS {
                        let raw_json = html[tag_end + 1..close].trim();
                        if let Ok(parsed) = serde_json::from_str::<Value>(raw_json) {
                            collect_json_ld(&mut out.json_ld, parsed);
                        }
                    }
                    pos = close;
                    continue;
                }
            }
            "table" => {
                if out.tables.len() < ZCRAWL_MAX_TABLES
                    && let Some(close) = find_matching_table_close(&lower, tag_end + 1)
                {
                    let inner_table = &html[tag_end + 1..close];
                    if let Some(tbl) = parse_html_table(inner_table) {
                        out.tables.push(tbl);
                    }
                    pos = close;
                    continue;
                }
            }
            "img" | "video" | "source" => {
                let attrs = parse_tag_attrs(attr_str);
                let raw_src = attrs
                    .get("src")
                    .or_else(|| attrs.get("data-src"))
                    .or_else(|| attrs.get("poster"))
                    .map(|s| decode_html_entities(s.trim()))
                    .filter(|s| !s.is_empty() && !s.starts_with("data:"));
                if let Some(raw_src) = raw_src {
                    let resolved = resolve_href_opt(&raw_src, origin, base_dir);
                    if (resolved.starts_with("http://") || resolved.starts_with("https://"))
                        && !out.media.iter().any(|m| m.src == resolved)
                    {
                        let kind = match tag_name.as_str() {
                            "img" => "image",
                            _ => "video",
                        };
                        let alt = attrs
                            .get("alt")
                            .or_else(|| attrs.get("title"))
                            .or_else(|| attrs.get("aria-label"))
                            .map(|s| collapse_whitespace(&decode_html_entities(s)))
                            .unwrap_or_default();
                        let width = attrs.get("width").and_then(|s| parse_px_dim(s));
                        let height = attrs.get("height").and_then(|s| parse_px_dim(s));
                        let score = score_media_item(kind, &resolved, &alt, width, height);
                        if score >= 0.15 {
                            out.media.push(ExtractedMediaItem {
                                kind: kind.to_string(),
                                src: resolved,
                                alt,
                                width,
                                height,
                                score,
                            });
                        }
                    }
                }
            }
            _ => {
                // Fast skip raw style blocks so CSS text never triggers false tag scans.
                if tag_name == "style"
                    && let Some(close) = find_closing_tag(&lower, tag_end + 1, "</style")
                {
                    pos = close;
                    continue;
                }
            }
        }
        let _ = lower_bytes;
        pos = tag_end + 1;
    }

    out.media.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    out.media.truncate(ZCRAWL_MAX_MEDIA_ITEMS);

    // Backfill description/title from OpenGraph if standard tags were absent.
    if out.title.is_none() {
        out.title = out.open_graph.get("title").cloned();
    }
    if out.description.is_none() {
        out.description = out.open_graph.get("description").cloned();
    }
    out
}

/// Extracts normalized HTTP(S) outbound links (`<a href="...">`) from HTML without regex.
pub fn extract_html_links(html: &str, origin: &str, base_dir: &str) -> Vec<String> {
    extract_html_links_with_anchors(html, origin, base_dir)
        .into_iter()
        .map(|(url, _)| url)
        .collect()
}

/// Extracts normalized HTTP(S) outbound links together with cleaned anchor text `(url, anchor_text)`
/// in a single zero-regex pass (powers Crawl4AI-style `BestFirst` `KeywordRelevanceScorer`).
pub fn extract_html_links_with_anchors(
    html: &str,
    origin: &str,
    base_dir: &str,
) -> Vec<(String, String)> {
    let lower = html.to_ascii_lowercase();
    let bytes = html.as_bytes();
    let mut links = Vec::new();
    let mut seen = HashSet::new();
    let mut pos = 0usize;

    while pos < bytes.len() && links.len() < ZCRAWL_MAX_LINKS_PER_PAGE {
        let Some(rel_lt) = lower[pos..].find('<') else {
            break;
        };
        let tag_start = pos + rel_lt;
        let Some(tag_end) = find_tag_end(bytes, tag_start) else {
            break;
        };
        let inner = html[tag_start + 1..tag_end].trim_start();
        if let Some(after_a) = inner
            .strip_prefix('a')
            .or_else(|| inner.strip_prefix('A'))
            && after_a
                .bytes()
                .next()
                .is_some_and(|b| b.is_ascii_whitespace())
        {
            let attrs = parse_tag_attrs(after_a);
            if let Some(raw_href) = attrs.get("href") {
                let decoded = decode_html_entities(raw_href.trim());
                if let Some(clean_url) = normalize_crawl_candidate(&decoded, origin, base_dir)
                    && seen.insert(clean_url.clone())
                {
                    let anchor_end = find_closing_tag(&lower, tag_end + 1, "</a")
                        .unwrap_or((tag_end + 1 + 240).min(html.len()));
                    let slice_end = anchor_end.min((tag_end + 1 + 512).min(html.len()));
                    let raw_anchor = if slice_end > tag_end + 1 {
                        collapse_whitespace(&strip_html_tags_text_only(
                            &html[tag_end + 1..slice_end],
                        ))
                    } else {
                        String::new()
                    };
                    let title_hint = attrs
                        .get("title")
                        .or_else(|| attrs.get("aria-label"))
                        .map(|s| collapse_whitespace(&decode_html_entities(s)))
                        .unwrap_or_default();
                    let anchor = match raw_anchor.is_empty() {
                        true => title_hint,
                        false => raw_anchor,
                    };
                    let clipped_anchor = match anchor.len() > 120 {
                        true => anchor[..anchor.floor_char_boundary(120)].to_string(),
                        false => anchor,
                    };
                    links.push((clean_url, clipped_anchor));
                }
            }
        }
        pos = tag_end + 1;
    }
    links
}

/// Formats `StructuredPageData` into compact LLM-friendly Markdown.
pub fn format_structured_markdown(data: &StructuredPageData) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut meta_lines: Vec<String> = Vec::new();
    if let Some(ref t) = data.title {
        meta_lines.push(format!("- **Title:** {t}"));
    }
    if let Some(ref d) = data.description {
        meta_lines.push(format!("- **Description:** {d}"));
    }
    if let Some(ref c) = data.canonical_url {
        meta_lines.push(format!("- **Canonical:** {c}"));
    }
    if let Some(ref a) = data.author {
        meta_lines.push(format!("- **Author:** {a}"));
    }
    if let Some(ref p) = data.published_at {
        meta_lines.push(format!("- **Published:** {p}"));
    }
    if !data.feeds.is_empty() {
        meta_lines.push(format!("- **Feeds:** {}", data.feeds.join(", ")));
    }
    if !meta_lines.is_empty() {
        parts.push(format!("### Metadata\n{}", meta_lines.join("\n")));
    }

    if !data.open_graph.is_empty() {
        let og_lines: Vec<String> = data
            .open_graph
            .iter()
            .take(10)
            .map(|(k, v)| format!("- `og:{k}`: {v}"))
            .collect();
        parts.push(format!("### OpenGraph\n{}", og_lines.join("\n")));
    }

    if !data.json_ld.is_empty() {
        let mut ld_lines: Vec<String> = Vec::new();
        for item in data.json_ld.iter().take(6) {
            let ty = item
                .get("@type")
                .and_then(|v| v.as_str().map(String::from).or_else(|| Some(v.to_string())))
                .unwrap_or_else(|| "Thing".into());
            let compact = serde_json::to_string(item).unwrap_or_default();
            let clipped = match compact.len() > 600 {
                true => format!("{}…", &compact[..compact.floor_char_boundary(599)]),
                false => compact,
            };
            ld_lines.push(format!("- **{ty}:** `{clipped}`"));
        }
        parts.push(format!("### Schema.org JSON-LD\n{}", ld_lines.join("\n")));
    }

    for (idx, tbl) in data.tables.iter().enumerate() {
        let mut t_lines: Vec<String> = Vec::new();
        let heading = match &tbl.caption {
            Some(c) if !c.is_empty() => format!("### Table {}: {c}", idx + 1),
            _ => format!("### Table {}", idx + 1),
        };
        t_lines.push(heading);
        if !tbl.headers.is_empty() {
            t_lines.push(format!("| {} |", tbl.headers.join(" | ")));
            let sep: Vec<&str> = tbl.headers.iter().map(|_| "---").collect();
            t_lines.push(format!("| {} |", sep.join(" | ")));
        }
        for row in &tbl.rows {
            t_lines.push(format!("| {} |", row.join(" | ")));
        }
        parts.push(t_lines.join("\n"));
    }

    if !data.media.is_empty() {
        let mut m_lines: Vec<String> = Vec::new();
        for item in data.media.iter().take(10) {
            let dims = match (item.width, item.height) {
                (Some(w), Some(h)) => format!(" ({w}x{h})"),
                _ => String::new(),
            };
            let alt = match item.alt.is_empty() {
                true => String::new(),
                false => format!(" -- \"{}\"", item.alt),
            };
            m_lines.push(format!(
                "- [{}] score={:.2}{dims}: {}{alt}",
                item.kind, item.score, item.src
            ));
        }
        parts.push(format!("### Scored Media\n{}", m_lines.join("\n")));
    }

    parts.join("\n\n")
}

/// Converts extracted HTML tables into RFC 4180 CSV text.
pub fn tables_to_csv(tables: &[ExtractedHtmlTable]) -> String {
    let mut out = String::new();
    for (idx, tbl) in tables.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        if !tbl.headers.is_empty() {
            out.push_str(&format_csv_row(&tbl.headers));
            out.push('\n');
        }
        for row in &tbl.rows {
            out.push_str(&format_csv_row(row));
            out.push('\n');
        }
    }
    out
}

/// Flattens a slice of JSON object records into RFC 4180 CSV with deterministic sorted headers.
pub fn records_to_csv(records: &[Value]) -> String {
    let mut cols: BTreeSet<String> = BTreeSet::new();
    for rec in records {
        if let Some(obj) = rec.as_object() {
            for k in obj.keys() {
                cols.insert(k.clone());
            }
        }
    }
    if cols.is_empty() {
        return String::new();
    }
    let headers: Vec<String> = cols.into_iter().collect();
    let mut out = format_csv_row(&headers);
    out.push('\n');
    for rec in records {
        let row: Vec<String> = headers
            .iter()
            .map(|h| match rec.get(h) {
                None | Some(Value::Null) => String::new(),
                Some(Value::String(s)) => s.clone(),
                Some(Value::Bool(b)) => b.to_string(),
                Some(Value::Number(n)) => n.to_string(),
                Some(other) => serde_json::to_string(other).unwrap_or_default(),
            })
            .collect();
        out.push_str(&format_csv_row(&row));
        out.push('\n');
    }
    out
}

pub fn format_csv_row(cells: &[String]) -> String {
    cells
        .iter()
        .map(|c| escape_csv_field(c))
        .collect::<Vec<_>>()
        .join(",")
}

pub fn escape_csv_field(raw: &str) -> String {
    let needs_quote = raw.bytes().any(|b| matches!(b, b',' | b'"' | b'\n' | b'\r'));
    match needs_quote {
        true => format!("\"{}\"", raw.replace('"', "\"\"")),
        false => raw.to_string(),
    }
}

fn parse_px_dim(raw: &str) -> Option<u32> {
    let digits: String = raw
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect();
    digits.parse::<u32>().ok().filter(|&n| n > 0 && n <= 16_384)
}

fn score_media_item(
    kind: &str,
    src: &str,
    alt: &str,
    width: Option<u32>,
    height: Option<u32>,
) -> f32 {
    let mut score = 0.35f32;
    let lower_src = src.to_ascii_lowercase();
    if ZCRAWL_MEDIA_NOISE_CUES
        .iter()
        .any(|cue| lower_src.contains(cue))
    {
        score -= 0.45;
    }
    if lower_src.ends_with(".svg") || lower_src.ends_with(".ico") {
        score -= 0.15;
    }
    if kind == "video" {
        score += 0.15;
    }
    if !alt.trim().is_empty() {
        score += match alt.len() >= 12 {
            true => 0.22,
            false => 0.10,
        };
    }
    if let (Some(w), Some(h)) = (width, height) {
        if w <= 32 || h <= 32 {
            score -= 0.40;
        } else {
            let area = (w as f32) * (h as f32);
            let bonus = (area / 250_000.0).min(1.0) * 0.33;
            score += bonus;
        }
    }
    (score.clamp(0.0, 1.0) * 100.0).round() / 100.0
}

fn collect_json_ld(out: &mut Vec<Value>, val: Value) {
    if out.len() >= ZCRAWL_MAX_STRUCTURED_ITEMS {
        return;
    }
    match val {
        Value::Array(arr) => {
            for item in arr {
                collect_json_ld(out, item);
            }
        }
        Value::Object(mut map) => {
            if let Some(Value::Array(graph)) = map.remove("@graph") {
                for node in graph {
                    collect_json_ld(out, node);
                }
            } else {
                out.push(Value::Object(map));
            }
        }
        _ => {}
    }
}

fn parse_html_table(inner: &str) -> Option<ExtractedHtmlTable> {
    let lower = inner.to_ascii_lowercase();
    let mut table = ExtractedHtmlTable::default();
    if let Some(cap_open) = lower.find("<caption")
        && let Some(cap_gt) = find_tag_end(inner.as_bytes(), cap_open)
        && let Some(cap_close) = find_closing_tag(&lower, cap_gt + 1, "</caption")
    {
        let cap = collapse_whitespace(&strip_html_tags_text_only(&inner[cap_gt + 1..cap_close]));
        if !cap.is_empty() {
            table.caption = Some(cap);
        }
    }

    let mut pos = 0usize;
    while pos < lower.len() && table.rows.len() < ZCRAWL_MAX_TABLE_ROWS {
        let Some(rel_tr) = lower[pos..].find("<tr") else {
            break;
        };
        let tr_start = pos + rel_tr;
        let Some(tr_gt) = find_tag_end(inner.as_bytes(), tr_start) else {
            break;
        };
        let tr_end = find_closing_tag(&lower, tr_gt + 1, "</tr")
            .or_else(|| lower[tr_gt + 1..].find("<tr").map(|i| tr_gt + 1 + i))
            .unwrap_or(inner.len());
        let row_html = &inner[tr_gt + 1..tr_end];
        let (is_header_row, cells) = parse_table_cells(row_html);
        if !cells.is_empty() {
            if is_header_row && table.headers.is_empty() {
                table.headers = cells;
            } else {
                table.rows.push(cells);
            }
        }
        pos = tr_end.saturating_add(1);
    }

    match table.headers.is_empty() && table.rows.is_empty() {
        true => None,
        false => Some(table),
    }
}

fn parse_table_cells(row_html: &str) -> (bool, Vec<String>) {
    let lower = row_html.to_ascii_lowercase();
    let mut cells = Vec::new();
    let mut th_count = 0usize;
    let mut td_count = 0usize;
    let mut pos = 0usize;

    while pos < lower.len() && cells.len() < 16 {
        let next_th = lower[pos..].find("<th").map(|i| (pos + i, true));
        let next_td = lower[pos..].find("<td").map(|i| (pos + i, false));
        let chosen = match (next_th, next_td) {
            (Some(a), Some(b)) => match a.0 <= b.0 {
                true => Some(a),
                false => Some(b),
            },
            (Some(a), None) => Some(a),
            (None, Some(b)) => Some(b),
            (None, None) => None,
        };
        let Some((cell_start, is_th)) = chosen else {
            break;
        };
        let Some(gt) = find_tag_end(row_html.as_bytes(), cell_start) else {
            break;
        };
        let close_pat = match is_th {
            true => "</th",
            false => "</td",
        };
        let cell_end = find_closing_tag(&lower, gt + 1, close_pat).unwrap_or(row_html.len());
        let text = collapse_whitespace(&strip_html_tags_text_only(&row_html[gt + 1..cell_end]))
            .replace('|', "\\|");
        cells.push(text);
        if is_th {
            th_count += 1;
        } else {
            td_count += 1;
        }
        pos = cell_end.saturating_add(1);
    }
    (th_count > 0 && td_count == 0, cells)
}

fn normalize_crawl_candidate(raw_href: &str, origin: &str, base_dir: &str) -> Option<String> {
    let trimmed = raw_href.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.starts_with("javascript:")
        || trimmed.starts_with("mailto:")
        || trimmed.starts_with("tel:")
        || trimmed.starts_with("data:")
    {
        return None;
    }
    let resolved = resolve_href(Some(origin), Some(base_dir), trimmed)?;
    let no_frag = resolved.split('#').next().unwrap_or(&resolved).trim();
    if !(no_frag.starts_with("http://") || no_frag.starts_with("https://")) {
        return None;
    }
    let path_part = no_frag.split('?').next().unwrap_or(no_frag).to_ascii_lowercase();
    if ZCRAWL_SKIP_EXTENSIONS.iter().any(|ext| path_part.ends_with(ext)) {
        return None;
    }
    Some(no_frag.to_string())
}

fn resolve_href_opt(raw_href: &str, origin: Option<&str>, base_dir: Option<&str>) -> String {
    resolve_href(origin, base_dir, raw_href).unwrap_or_else(|| raw_href.to_string())
}

fn find_tag_end(bytes: &[u8], start: usize) -> Option<usize> {
    let mut quote: Option<u8> = None;
    let mut i = start + 1;
    while i < bytes.len() {
        let b = bytes[i];
        match quote {
            Some(q) if b == q => quote = None,
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(i),
            _ => {}
        }
        i += 1;
    }
    None
}

fn find_closing_tag(lower: &str, start: usize, needle: &str) -> Option<usize> {
    lower[start..].find(needle).map(|rel| start + rel)
}

fn find_matching_table_close(lower: &str, start: usize) -> Option<usize> {
    let mut depth = 1usize;
    let mut pos = start;
    while pos < lower.len() {
        let next_open = lower[pos..].find("<table").map(|i| pos + i);
        let next_close = lower[pos..].find("</table").map(|i| pos + i);
        match (next_open, next_close) {
            (Some(o), Some(c)) if o < c => {
                depth += 1;
                pos = o + 6;
            }
            (_, Some(c)) => {
                depth -= 1;
                if depth == 0 {
                    return Some(c);
                }
                pos = c + 7;
            }
            _ => return None,
        }
    }
    None
}

fn parse_tag_attrs(src: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    let bytes = src.as_bytes();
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
        if i == name_start {
            break;
        }
        let name = src[name_start..i].to_ascii_lowercase();
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'=' {
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let val = if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let v_start = i;
                while i < bytes.len() && bytes[i] != q {
                    i += 1;
                }
                let s = src[v_start..i].to_string();
                if i < bytes.len() {
                    i += 1;
                }
                s
            } else {
                let v_start = i;
                while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                    i += 1;
                }
                src[v_start..i].to_string()
            };
            map.insert(name, val);
        } else {
            map.insert(name, String::new());
        }
    }
    map
}

fn collapse_whitespace(s: &str) -> String {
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
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_json_ld_open_graph_tables_feeds_and_links_without_regex() {
        let html = r#"
        <html><head>
          <title>Zenko Docs &amp; Benchmarks</title>
          <meta name="description" content="Native Rust agent stack">
          <meta property="og:title" content="Zenko OG">
          <meta property="og:type" content="article">
          <link rel="canonical" href="/docs/intro">
          <link rel="alternate" type="application/rss+xml" href="/feed.xml">
          <script type="application/ld+json">
            {"@context":"https://schema.org","@type":"SoftwareApplication","name":"Zenko","version":"0.0.66"}
          </script>
        </head><body>
          <table>
            <caption>Engine Comparison</caption>
            <tr><th>Engine</th><th>Mode</th></tr>
            <tr><td>ZSearch</td><td>Static + FTS5</td></tr>
            <tr><td>ZBrowser</td><td>CDP + WebKit2GTK</td></tr>
          </table>
          <a href="/docs/api#section">API</a>
          <a href="/assets/logo.png">Logo</a>
          <a href="mailto:hi@example.com">Mail</a>
          <a href="https://example.com/guide">Guide</a>
        </body></html>"#;

        let data = extract_structured_data(html, Some("https://zenko.dev"), Some("https://zenko.dev/"));
        assert_eq!(data.title.as_deref(), Some("Zenko Docs & Benchmarks"));
        assert_eq!(data.description.as_deref(), Some("Native Rust agent stack"));
        assert_eq!(data.canonical_url.as_deref(), Some("https://zenko.dev/docs/intro"));
        assert_eq!(data.feeds, vec!["https://zenko.dev/feed.xml"]);
        assert_eq!(data.open_graph.get("type").map(String::as_str), Some("article"));
        assert_eq!(data.json_ld.len(), 1);
        assert_eq!(data.json_ld[0]["name"], "Zenko");
        assert_eq!(data.tables.len(), 1);
        assert_eq!(data.tables[0].caption.as_deref(), Some("Engine Comparison"));
        assert_eq!(data.tables[0].headers, vec!["Engine", "Mode"]);
        assert_eq!(data.tables[0].rows.len(), 2);

        let links = extract_html_links(html, "https://zenko.dev", "https://zenko.dev/");
        assert_eq!(
            links,
            vec![
                "https://zenko.dev/docs/api".to_string(),
                "https://example.com/guide".to_string(),
            ]
        );

        let md = format_structured_markdown(&data);
        assert!(md.contains("Schema.org JSON-LD"));
        assert!(md.contains("Engine Comparison"));
    }

    #[test]
    fn scores_media_quality_and_exports_rfc4180_csv_for_tables_and_records() {
        let html = r#"
        <html><body>
          <img src="/img/pixel-spacer.gif" width="1" height="1" alt="">
          <img src="/img/architecture-diagram.png" width="1200" height="800" alt="Zenko native architecture diagram">
          <video src="https://cdn.zenko.dev/demo.mp4" width="1280" height="720" title="Live demo"></video>
        </body></html>"#;
        let data = extract_structured_data(html, Some("https://zenko.dev"), Some("https://zenko.dev/"));
        assert_eq!(data.media.len(), 2, "1x1 tracker spacer should be filtered out");
        assert!(data.media[0].score >= 0.80);
        assert!(data.media.iter().any(|m| m.kind == "video" && m.src == "https://cdn.zenko.dev/demo.mp4"));

        let tbl = ExtractedHtmlTable {
            caption: Some("Pricing".into()),
            headers: vec!["Plan".into(), "Notes, Quotes".into()],
            rows: vec![vec!["Pro".into(), "Fast, \"native\" Rust".into()]],
        };
        let csv = tables_to_csv(&[tbl]);
        assert!(csv.contains("Plan,\"Notes, Quotes\"\n"));
        assert!(csv.contains("Pro,\"Fast, \"\"native\"\" Rust\"\n"));

        let recs = vec![
            serde_json::json!({"name": "Zenko", "price": 0, "note": "zero,regex"}),
        ];
        let rec_csv = records_to_csv(&recs);
        assert!(rec_csv.starts_with("name,note,price\n"));
        assert!(rec_csv.contains("Zenko,\"zero,regex\",0\n"));
    }
}
