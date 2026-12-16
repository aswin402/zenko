//! Pure-Rust, zero-regex finite-state HTML-to-Markdown converter and HTML entity decoder.
//! Preserves headings, fenced/inline code, links, lists, blockquotes, and table rows for
//! high-signal LLM comprehension without pulling heavy DOM parser dependencies.

#[derive(Clone, Copy, PartialEq, Eq)]
enum SkipElement {
    Script,
    Style,
    NoScript,
    Svg,
    Template,
}

impl SkipElement {
    fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "script" => Some(Self::Script),
            "style" => Some(Self::Style),
            "noscript" => Some(Self::NoScript),
            "svg" => Some(Self::Svg),
            "template" => Some(Self::Template),
            _ => None,
        }
    }

    fn close_marker(self) -> &'static [u8] {
        match self {
            Self::Script => b"</script>",
            Self::Style => b"</style>",
            Self::NoScript => b"</noscript>",
            Self::Svg => b"</svg>",
            Self::Template => b"</template>",
        }
    }
}

/// Declarative HTML entity lookup table (zero regex, zero `if/else` ladders).
const NAMED_ENTITIES: &[(&str, &str)] = &[
    ("amp", "&"),
    ("lt", "<"),
    ("gt", ">"),
    ("quot", "\""),
    ("apos", "'"),
    ("nbsp", " "),
    ("mdash", "—"),
    ("ndash", "–"),
    ("hellip", "..."),
    ("copy", "©"),
    ("reg", "®"),
    ("trade", "™"),
    ("lsquo", "‘"),
    ("rsquo", "’"),
    ("ldquo", "“"),
    ("rdquo", "”"),
    ("bull", "•"),
    ("rarr", "→"),
    ("larr", "←"),
];

const HTML_SNIFF_MARKERS: &[&str] = &[
    "<!doctype html",
    "<html",
    "<head",
    "<body",
    "<div",
    "<p>",
    "<p ",
    "<h1",
    "<h2",
    "<article",
    "<main",
    "<section",
    "<ul",
    "<ol",
    "<table",
    "<pre",
];

/// Determines whether a fetched response body should be parsed as HTML based on `Content-Type`
/// or structural HTML tag sniffing (never mangles plain text, Markdown, JSON, or source code).
pub fn should_parse_as_html(content_type: Option<&str>, body: &str) -> bool {
    if let Some(ct) = content_type {
        let mime = ct
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if mime == "text/html" || mime == "application/xhtml+xml" {
            return true;
        }
        if mime.starts_with("application/json")
            || mime.starts_with("text/plain")
            || mime.starts_with("text/markdown")
            || mime.starts_with("application/xml")
            || mime.starts_with("text/xml")
            || mime.starts_with("text/csv")
        {
            return false;
        }
    }
    let prefix_len = body.floor_char_boundary(body.len().min(2048));
    let sample = body[..prefix_len].to_ascii_lowercase();
    HTML_SNIFF_MARKERS.iter().any(|m| sample.contains(m))
}

/// Decodes standard named, decimal (`&#39;`), and hexadecimal (`&#x27;`) HTML entities deterministically.
pub fn decode_html_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] == b'&'
            && let Some(rel_semi) = bytes[i + 1..bytes.len().min(i + 14)]
                .iter()
                .position(|&b| b == b';')
        {
            let entity = &input[i + 1..i + 1 + rel_semi];
            if let Some(decoded) = resolve_entity(entity) {
                out.push_str(&decoded);
                i += rel_semi + 2;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn resolve_entity(entity: &str) -> Option<String> {
    if let Some(num) = entity.strip_prefix('#') {
        let code_point = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => num.parse::<u32>().ok(),
        }?;
        return char::from_u32(code_point).map(|c| c.to_string());
    }
    let lower = entity.to_ascii_lowercase();
    NAMED_ENTITIES
        .iter()
        .find(|(k, _)| *k == lower)
        .map(|(_, v)| (*v).to_string())
}

struct ParsedTag {
    name: String,
    is_closing: bool,
    is_self_closing: bool,
    href: Option<String>,
}

fn parse_tag_inner(inner: &str) -> Option<ParsedTag> {
    let trimmed = inner.trim();
    if trimmed.is_empty() || trimmed.starts_with('!') || trimmed.starts_with('?') {
        return None;
    }
    let (is_closing, after_slash) = match trimmed.strip_prefix('/') {
        Some(rest) => (true, rest.trim_start()),
        None => (false, trimmed),
    };
    let is_self_closing = !is_closing && after_slash.ends_with('/');
    let body = after_slash.trim_end_matches('/').trim();

    let name_end = body
        .find(|c: char| c.is_ascii_whitespace() || c == '/')
        .unwrap_or(body.len());
    let name = body[..name_end].to_ascii_lowercase();
    if name.is_empty() {
        return None;
    }
    let attrs = &body[name_end..];
    let href = match !is_closing && name == "a" {
        true => extract_attr(attrs, "href"),
        false => None,
    };
    Some(ParsedTag {
        name,
        is_closing,
        is_self_closing,
        href,
    })
}

fn extract_attr(attrs: &str, target: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let needle = target.as_bytes();
    let mut i = 0usize;

    while i + needle.len() < bytes.len() {
        let boundary_ok = i == 0 || bytes[i - 1].is_ascii_whitespace();
        if boundary_ok && &bytes[i..i + needle.len()] == needle {
            let mut j = i + needle.len();
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
                while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j >= attrs.len() {
                    return None;
                }
                let val_slice = &attrs[j..];
                let raw_val = match val_slice.as_bytes().first().copied() {
                    Some(q @ (b'"' | b'\'')) => {
                        let rest = &val_slice[1..];
                        let end = rest.find(q as char).unwrap_or(rest.len());
                        &rest[..end]
                    }
                    Some(_) => {
                        let end = val_slice
                            .find(|c: char| c.is_ascii_whitespace() || c == '>')
                            .unwrap_or(val_slice.len());
                        &val_slice[..end]
                    }
                    None => "",
                };
                let decoded = decode_html_entities(raw_val.trim());
                return match decoded.is_empty() {
                    true => None,
                    false => Some(decoded),
                };
            }
        }
        i += 1;
    }
    None
}

fn has_explicit_non_http_scheme(lower: &str) -> bool {
    let Some(colon) = lower.find(':') else {
        return false;
    };
    if colon == 0 {
        return false;
    }
    let before = &lower[..colon];
    if before.contains(['/', '?', '#']) {
        return false;
    }
    let bytes = before.as_bytes();
    let is_valid_scheme = bytes[0].is_ascii_alphabetic()
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
    is_valid_scheme && !matches!(before, "http" | "https")
}

pub(crate) fn resolve_href(base_origin: Option<&str>, base_dir: Option<&str>, href: &str) -> Option<String> {
    let trimmed = href.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if has_explicit_non_http_scheme(&lower) {
        return None;
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Some(trimmed.to_string());
    }
    let origin = base_origin?;
    match (trimmed.starts_with("//"), trimmed.starts_with('/')) {
        (true, _) => {
            let scheme = origin.split("://").next().unwrap_or("https");
            Some(format!("{scheme}:{trimmed}"))
        }
        (false, true) => Some(format!("{origin}{}", normalize_dot_segments(trimmed))),
        (false, false) => {
            let dir = base_dir.unwrap_or("/");
            let joined = format!("{dir}{trimmed}");
            Some(format!("{origin}{}", normalize_dot_segments(&joined)))
        }
    }
}

/// RFC 3986 stack-based dot-segment collapse (`.`, `..`) preserving query/fragment suffix.
fn normalize_dot_segments(path_and_suffix: &str) -> String {
    let split_idx = path_and_suffix
        .find(['?', '#'])
        .unwrap_or(path_and_suffix.len());
    let (raw_path, suffix) = path_and_suffix.split_at(split_idx);
    let trailing_slash = raw_path.ends_with('/') || raw_path.ends_with("/.") || raw_path.ends_with("/..");
    let mut stack: Vec<&str> = Vec::new();
    for seg in raw_path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                stack.pop();
            }
            other => stack.push(other),
        }
    }
    let mut out = String::from("/");
    out.push_str(&stack.join("/"));
    if trailing_slash && !out.ends_with('/') {
        out.push('/');
    }
    out.push_str(suffix);
    out
}

fn ensure_newlines(out: &mut String, count: usize) {
    if out.is_empty() {
        return;
    }
    let trailing = out.bytes().rev().take_while(|&b| b == b'\n').count();
    for _ in trailing..count {
        out.push('\n');
    }
}

fn push_text_fragment(dest: &mut String, text: &str, preserve_ws: bool) {
    if text.is_empty() {
        return;
    }
    let decoded = decode_html_entities(text);
    if preserve_ws {
        dest.push_str(&decoded);
        return;
    }
    let mut prev_ws = dest.chars().last().is_some_and(char::is_whitespace);
    for ch in decoded.chars() {
        match ch.is_whitespace() {
            true => {
                if !prev_ws && !dest.is_empty() {
                    dest.push(' ');
                    prev_ws = true;
                }
            }
            false => {
                dest.push(ch);
                prev_ws = false;
            }
        }
    }
}

/// Converts HTML into clean, structured Markdown preserving headings, fenced/inline code,
/// links, lists, blockquotes, and table rows (zero regex).
pub fn html_to_markdown(
    html: &str,
    base_origin: Option<&str>,
    base_dir: Option<&str>,
) -> String {
    let mut out = String::with_capacity(html.len().min(32_768));
    let lower = html.to_ascii_lowercase();
    let lower_bytes = lower.as_bytes();
    let raw_bytes = html.as_bytes();
    let mut i = 0usize;
    let mut skip: Option<SkipElement> = None;
    let mut in_pre = false;
    let mut in_inline_code = false;
    let mut list_depth = 0usize;
    let mut active_link: Option<(Option<String>, String)> = None;
    let mut text_start = 0usize;

    while i < raw_bytes.len() {
        if let Some(el) = skip {
            let marker = el.close_marker();
            if lower_bytes[i..].starts_with(marker) {
                i += marker.len();
                text_start = i;
                skip = None;
            } else {
                i += 1;
            }
            continue;
        }

        if raw_bytes[i] != b'<' {
            i += 1;
            continue;
        }

        if i > text_start {
            let slice = &html[text_start..i];
            match active_link.as_mut() {
                Some((_, buf)) => push_text_fragment(buf, slice, in_pre),
                None => push_text_fragment(&mut out, slice, in_pre),
            }
        }

        if raw_bytes[i..].starts_with(b"<!--") {
            match html[i + 4..].find("-->") {
                Some(rel) => i += 4 + rel + 3,
                None => i = raw_bytes.len(),
            }
            text_start = i;
            continue;
        }

        let mut j = i + 1;
        let mut quote: Option<u8> = None;
        while j < raw_bytes.len() {
            let b = raw_bytes[j];
            match (quote, b) {
                (Some(q), c) if c == q => quote = None,
                (None, c @ (b'"' | b'\'')) => quote = Some(c),
                (None, b'>') => break,
                _ => {}
            }
            j += 1;
        }
        if j >= raw_bytes.len() {
            let slice = &html[i..];
            match active_link.as_mut() {
                Some((_, buf)) => push_text_fragment(buf, slice, in_pre),
                None => push_text_fragment(&mut out, slice, in_pre),
            }
            text_start = raw_bytes.len();
            break;
        }

        let inner = &html[i + 1..j];
        i = j + 1;
        text_start = i;

        let Some(tag) = parse_tag_inner(inner) else {
            continue;
        };

        if !tag.is_closing
            && !tag.is_self_closing
            && let Some(skip_el) = SkipElement::from_tag(&tag.name)
        {
            skip = Some(skip_el);
            continue;
        }

        match (tag.name.as_str(), tag.is_closing) {
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", false) => {
                let level = tag.name.as_bytes()[1].saturating_sub(b'0') as usize;
                ensure_newlines(&mut out, 2);
                for _ in 0..level {
                    out.push('#');
                }
                out.push(' ');
            }
            ("h1" | "h2" | "h3" | "h4" | "h5" | "h6", true) => {
                ensure_newlines(&mut out, 2);
            }
            ("p" | "div" | "section" | "article" | "header" | "footer" | "main", false) => {
                if !in_pre {
                    ensure_newlines(&mut out, 2);
                }
            }
            ("p" | "section" | "article", true) => {
                if !in_pre {
                    ensure_newlines(&mut out, 2);
                }
            }
            ("br", false) => {
                out.push('\n');
            }
            ("hr", false) => {
                ensure_newlines(&mut out, 2);
                out.push_str("---\n\n");
            }
            ("pre", false) => {
                ensure_newlines(&mut out, 2);
                out.push_str("```\n");
                in_pre = true;
            }
            ("pre", true) => {
                if in_pre {
                    if !out.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push_str("```\n\n");
                    in_pre = false;
                }
            }
            ("code", false) if !in_pre => {
                in_inline_code = true;
                match active_link.as_mut() {
                    Some((_, buf)) => buf.push('`'),
                    None => out.push('`'),
                }
            }
            ("code", true) if !in_pre && in_inline_code => {
                in_inline_code = false;
                match active_link.as_mut() {
                    Some((_, buf)) => buf.push('`'),
                    None => out.push('`'),
                }
            }
            ("ul" | "ol", false) => {
                list_depth = list_depth.saturating_add(1);
                ensure_newlines(&mut out, 1);
            }
            ("ul" | "ol", true) => {
                list_depth = list_depth.saturating_sub(1);
                ensure_newlines(&mut out, 2);
            }
            ("li", false) => {
                ensure_newlines(&mut out, 1);
                let indent = list_depth.saturating_sub(1).min(4);
                for _ in 0..indent {
                    out.push_str("  ");
                }
                out.push_str("- ");
            }
            ("blockquote", false) => {
                ensure_newlines(&mut out, 2);
                out.push_str("> ");
            }
            ("blockquote", true) => {
                ensure_newlines(&mut out, 2);
            }
            ("tr", false) => {
                ensure_newlines(&mut out, 1);
            }
            ("td" | "th", true) => {
                if !out.ends_with(" | ") && !out.ends_with('\n') {
                    out.push_str(" | ");
                }
            }
            ("a", false) if !tag.is_self_closing => {
                let resolved = tag
                    .href
                    .as_deref()
                    .and_then(|h| resolve_href(base_origin, base_dir, h));
                active_link = Some((resolved, String::new()));
            }
            ("a", true) => {
                if let Some((href_opt, label)) = active_link.take() {
                    let clean_label = label.trim();
                    match (clean_label.is_empty(), href_opt) {
                        (false, Some(url)) => {
                            out.push('[');
                            out.push_str(clean_label);
                            out.push_str("](");
                            out.push_str(&url);
                            out.push(')');
                        }
                        (false, None) => out.push_str(clean_label),
                        (true, Some(url)) => out.push_str(&url),
                        (true, None) => {}
                    }
                }
            }
            _ => {}
        }
    }

    if text_start < raw_bytes.len() && skip.is_none() {
        let slice = &html[text_start..];
        match active_link.as_mut() {
            Some((_, buf)) => push_text_fragment(buf, slice, in_pre),
            None => push_text_fragment(&mut out, slice, in_pre),
        }
    }
    if let Some((_, label)) = active_link.take() {
        out.push_str(label.trim());
    }
    if in_pre {
        out.push_str("\n```\n");
    }

    normalize_markdown_whitespace(&out)
}

/// Converts HTML into compact flat plain text (for `format = "text"`).
pub fn html_to_plain_text(html: &str) -> String {
    let md = html_to_markdown(html, None, None);
    md.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != "```")
        .collect::<Vec<_>>()
        .join("\n")
}

/// Deterministic zero-regex tag stripper emitting pure decoded text without expanding anchor `href` URLs
/// (ideal for RSS/Atom `<description>` snippets where embedded redirect links add pure noise).
pub fn strip_html_tags_text_only(html: &str) -> String {
    let bytes = html.as_bytes();
    let mut out = String::with_capacity(html.len().min(4_096));
    let mut i = 0usize;
    let mut in_tag = false;
    let mut quote: Option<u8> = None;
    let mut text_start = 0usize;

    while i < bytes.len() {
        if in_tag {
            match (quote, bytes[i]) {
                (Some(q), c) if c == q => quote = None,
                (None, c @ (b'"' | b'\'')) => quote = Some(c),
                (None, b'>') => {
                    in_tag = false;
                    text_start = i + 1;
                    if !out.ends_with(' ') && !out.is_empty() {
                        out.push(' ');
                    }
                }
                _ => {}
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'<' {
            if i > text_start {
                out.push_str(&decode_html_entities(&html[text_start..i]));
            }
            in_tag = true;
            quote = None;
            i += 1;
            continue;
        }
        i += 1;
    }
    if !in_tag && text_start < bytes.len() {
        out.push_str(&decode_html_entities(&html[text_start..]));
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Extracts `<title>...</title>` deterministically (zero regex).
pub fn extract_html_title(html: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let start = lower.find("<title")?;
    let open_end = html[start..].find('>')? + start + 1;
    let close = lower[open_end..].find("</title>")? + open_end;
    let decoded = decode_html_entities(&html[open_end..close]);
    let clean = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    match clean.is_empty() {
        true => None,
        false => Some(clean),
    }
}

/// Readability-focused zero-regex HTML-to-Markdown extractor for `zsearch`.
/// 1. Extracts page `<title>`.
/// 2. Prioritizes `<article>` or `<main>` region when it contains substantial content.
/// 3. Strips declarative boilerplate subtrees (`<nav>`, `<footer>`, `<aside>`, `<form>`, etc.
///    plus elements whose `class` or `id` contains noise tokens from `ZSEARCH_READABILITY_NOISE_TOKENS`).
/// 4. Prunes link-heavy navigation lines (`link_chars / total_chars > ZSEARCH_LINK_DENSITY_MAX_RATIO`).
pub fn html_to_readable_markdown(
    html: &str,
    base_origin: Option<&str>,
    base_dir: Option<&str>,
) -> (Option<String>, String) {
    let title = extract_html_title(html);
    let primary = extract_primary_content_region(html).unwrap_or(html);
    let pruned_html = strip_boilerplate_subtrees(primary);
    let md = html_to_markdown(&pruned_html, base_origin, base_dir);
    let filtered = prune_high_link_density_lines(&md);
    let final_md = match filtered.trim().len() >= 80 {
        true => filtered,
        false => html_to_markdown(html, base_origin, base_dir),
    };
    (title, final_md)
}

fn extract_primary_content_region(html: &str) -> Option<&str> {
    if let Some(main_region) = find_largest_tag_region(html, "main")
        && main_region.len() >= 240
    {
        return Some(main_region);
    }
    let articles = find_all_tag_regions(html, "article");
    if articles.is_empty() {
        return None;
    }
    let total_len: usize = articles.iter().map(|s| s.len()).sum();
    let largest = articles.into_iter().max_by_key(|s| s.len())?;
    // Only isolate a single `<article>` when it is genuinely the sole/dominant article on the page
    // (>= 70% of all article markup); never drop sibling cards on catalogs, feeds, or search grids.
    if largest.len() >= 240 && largest.len().saturating_mul(10) >= total_len.saturating_mul(7) {
        return Some(largest);
    }
    None
}

fn find_largest_tag_region<'a>(html: &'a str, tag: &str) -> Option<&'a str> {
    find_all_tag_regions(html, tag)
        .into_iter()
        .max_by_key(|s| s.len())
}

fn find_all_tag_regions<'a>(html: &'a str, tag: &str) -> Vec<&'a str> {
    let lower = html.to_ascii_lowercase();
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let mut regions: Vec<&'a str> = Vec::new();
    let mut cursor = 0usize;

    while let Some(rel) = lower[cursor..].find(&open_pat) {
        let start = cursor + rel;
        let after = start + open_pat.len();
        let boundary = lower
            .as_bytes()
            .get(after)
            .is_some_and(|&b| matches!(b, b'>' | b' ' | b'\t' | b'\r' | b'\n'));
        if !boundary {
            cursor = after;
            continue;
        }
        let Some(open_end_rel) = lower[start..].find('>') else {
            break;
        };
        let body_start = start + open_end_rel + 1;
        let mut depth = 1usize;
        let mut scan = body_start;
        let mut found_end: Option<usize> = None;

        while scan < lower.len() && depth > 0 {
            let next_open = lower[scan..].find(&open_pat).map(|p| scan + p);
            let next_close = lower[scan..].find(&close_pat).map(|p| scan + p);
            match (next_open, next_close) {
                (Some(o), Some(c)) if o < c => {
                    let ok = lower
                        .as_bytes()
                        .get(o + open_pat.len())
                        .is_some_and(|&b| matches!(b, b'>' | b' ' | b'\t' | b'\r' | b'\n'));
                    if ok {
                        depth += 1;
                    }
                    scan = o + open_pat.len();
                }
                (_, Some(c)) => {
                    depth -= 1;
                    if depth == 0 {
                        found_end = Some(c);
                    }
                    scan = c + close_pat.len();
                }
                _ => break,
            }
        }

        if let Some(end) = found_end {
            regions.push(&html[body_start..end]);
            cursor = end + close_pat.len();
        } else {
            cursor = body_start;
        }
    }
    regions
}

fn strip_boilerplate_subtrees(html: &str) -> String {
    let raw = html.as_bytes();
    let mut out = String::with_capacity(html.len().min(65_536));
    let mut i = 0usize;
    let mut skip_stack: Vec<String> = Vec::new();

    while i < raw.len() {
        if raw[i] != b'<' {
            let next_lt = html[i..].find('<').map(|p| i + p).unwrap_or(raw.len());
            if skip_stack.is_empty() {
                out.push_str(&html[i..next_lt]);
            }
            i = next_lt;
            continue;
        }
        if raw[i..].starts_with(b"<!--") {
            match html[i + 4..].find("-->") {
                Some(rel) => i += 4 + rel + 3,
                None => i = raw.len(),
            }
            continue;
        }
        let mut j = i + 1;
        let mut quote: Option<u8> = None;
        while j < raw.len() {
            match (quote, raw[j]) {
                (Some(q), c) if c == q => quote = None,
                (None, c @ (b'"' | b'\'')) => quote = Some(c),
                (None, b'>') => break,
                _ => {}
            }
            j += 1;
        }
        if j >= raw.len() {
            if skip_stack.is_empty() {
                out.push_str(&html[i..]);
            }
            break;
        }
        let tag_slice = &html[i..=j];
        let inner = html[i + 1..j].trim();
        i = j + 1;

        if inner.is_empty() || inner.starts_with('!') || inner.starts_with('?') {
            continue;
        }
        let (is_closing, rest) = match inner.strip_prefix('/') {
            Some(r) => (true, r.trim_start()),
            None => (false, inner),
        };
        let is_self_closing = !is_closing && rest.ends_with('/');
        let body = rest.trim_end_matches('/').trim();
        let name_end = body
            .find(|c: char| c.is_ascii_whitespace() || c == '/')
            .unwrap_or(body.len());
        let name = body[..name_end].to_ascii_lowercase();
        let attrs = &body[name_end..];

        if let Some(active_skip) = skip_stack.last() {
            match (is_closing, name == *active_skip, is_self_closing) {
                (true, true, _) => {
                    skip_stack.pop();
                }
                (false, true, false) => {
                    skip_stack.push(name);
                }
                _ => {}
            }
            continue;
        }

        if !is_closing
            && !is_self_closing
            && is_boilerplate_element(&name, attrs)
        {
            skip_stack.push(name);
            continue;
        }

        out.push_str(tag_slice);
    }
    out
}

fn is_boilerplate_element(tag_name: &str, attrs: &str) -> bool {
    if zenko_core::ZSEARCH_READABILITY_SKIP_TAGS.contains(&tag_name) {
        return true;
    }
    if !matches!(tag_name, "div" | "section" | "header" | "ul" | "ol") {
        return false;
    }
    let class_val = extract_attr(attrs, "class")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let id_val = extract_attr(attrs, "id")
        .unwrap_or_default()
        .to_ascii_lowercase();
    let role_val = extract_attr(attrs, "role")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if matches!(role_val.as_str(), "navigation" | "banner" | "contentinfo" | "complementary") {
        return true;
    }
    zenko_core::ZSEARCH_READABILITY_NOISE_TOKENS
        .iter()
        .any(|tok| class_val.contains(tok) || id_val.contains(tok))
}

fn prune_high_link_density_lines(md: &str) -> String {
    let mut kept = Vec::new();
    let mut in_fence = false;

    for line in md.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            kept.push(line);
            continue;
        }
        if in_fence || trimmed.is_empty() || trimmed.starts_with('#') {
            kept.push(line);
            continue;
        }
        if trimmed.len() >= zenko_core::ZSEARCH_LINK_DENSITY_MIN_CHARS
            && markdown_link_density(trimmed) > zenko_core::ZSEARCH_LINK_DENSITY_MAX_RATIO
        {
            continue;
        }
        kept.push(line);
    }
    normalize_markdown_whitespace(&kept.join("\n"))
}

fn markdown_link_density(line: &str) -> f32 {
    let mut link_chars = 0usize;
    let mut i = 0usize;
    let bytes = line.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'['
            && let Some(rel_close) = line[i + 1..].find("](")
        {
            let paren_start = i + 1 + rel_close + 2;
            if let Some(rel_end) = line[paren_start..].find(')') {
                let end = paren_start + rel_end + 1;
                link_chars += end - i;
                i = end;
                continue;
            }
        }
        i += 1;
    }
    (link_chars as f32) / (line.len().max(1) as f32)
}

fn normalize_markdown_whitespace(raw: &str) -> String {
    let mut lines_out: Vec<String> = Vec::new();
    let mut in_fence = false;
    let mut consecutive_blanks = 0usize;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            consecutive_blanks = 0;
            lines_out.push(trimmed.to_string());
            continue;
        }
        if in_fence {
            lines_out.push(line.to_string());
            continue;
        }
        let cleaned = line.trim_end().trim_end_matches(" |").trim_end();
        if cleaned.trim().is_empty() {
            if !lines_out.is_empty() && consecutive_blanks == 0 {
                lines_out.push(String::new());
                consecutive_blanks = 1;
            }
        } else {
            consecutive_blanks = 0;
            lines_out.push(cleaned.to_string());
        }
    }
    while lines_out.last().is_some_and(String::is_empty) {
        lines_out.pop();
    }
    lines_out.join("\n")
}

#[derive(Debug, Clone)]
enum MdBlockKind {
    Heading,
    CodeOrTable,
    Content,
}

#[derive(Debug, Clone)]
struct MdBlock {
    kind: MdBlockKind,
    text: String,
    score: f32,
}

/// Crawl4AI-inspired pure-Rust `PruningContentFilter` (`fit_markdown`):
/// evaluates Markdown blocks by visible word density, link ratio, sentence punctuation,
/// and boilerplate cues while preserving code blocks, tables, and headings with surviving content.
pub fn prune_to_fit_markdown(markdown: &str, threshold: f32) -> String {
    let trimmed = markdown.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let min_score = threshold.clamp(0.10, 0.90);
    let blocks = split_markdown_blocks(trimmed);
    if blocks.is_empty() {
        return trimmed.to_string();
    }

    let keep_flags: Vec<bool> = blocks
        .iter()
        .map(|b| match b.kind {
            MdBlockKind::CodeOrTable => true,
            MdBlockKind::Heading => false, // Resolved in second pass if followed by kept content
            MdBlockKind::Content => b.score >= min_score,
        })
        .collect();

    // Retain any heading that introduces at least one kept block before the next same-or-higher heading.
    let mut final_keep = keep_flags;
    for i in 0..blocks.len() {
        if !matches!(blocks[i].kind, MdBlockKind::Heading) {
            continue;
        }
        let has_kept_follower = blocks
            .iter()
            .enumerate()
            .skip(i + 1)
            .take_while(|(_, b)| !matches!(b.kind, MdBlockKind::Heading))
            .any(|(j, _)| final_keep[j]);
        if has_kept_follower {
            final_keep[i] = true;
        }
    }

    let kept_parts: Vec<&str> = blocks
        .iter()
        .enumerate()
        .filter(|&(i, _)| final_keep[i])
        .map(|(_, b)| b.text.as_str())
        .collect();
    let pruned = normalize_markdown_whitespace(&kept_parts.join("\n\n"));

    // Safety fallback: never wipe a short clean document down to empty.
    if pruned.len() < 120 && trimmed.len() >= 120 && pruned.len() * 6 < trimmed.len() {
        return trimmed.to_string();
    }
    pruned
}

fn split_markdown_blocks(markdown: &str) -> Vec<MdBlock> {
    let mut blocks: Vec<MdBlock> = Vec::new();
    let mut buf: Vec<&str> = Vec::new();
    let mut in_fence = false;

    let flush_buf = |blocks: &mut Vec<MdBlock>, buf: &mut Vec<&str>, force_code: bool| {
        if buf.is_empty() {
            return;
        }
        let text = buf.join("\n");
        buf.clear();
        let is_table = text
            .lines()
            .filter(|l| l.trim().starts_with('|') && l.trim().ends_with('|'))
            .count()
            >= 2;
        if force_code || is_table {
            blocks.push(MdBlock {
                kind: MdBlockKind::CodeOrTable,
                text,
                score: 1.0,
            });
        } else {
            let score = score_markdown_content_block(&text);
            blocks.push(MdBlock {
                kind: MdBlockKind::Content,
                text,
                score,
            });
        }
    };

    for line in markdown.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("```") {
            if in_fence {
                buf.push(line);
                flush_buf(&mut blocks, &mut buf, true);
                in_fence = false;
            } else {
                flush_buf(&mut blocks, &mut buf, false);
                buf.push(line);
                in_fence = true;
            }
            continue;
        }
        if in_fence {
            buf.push(line);
            continue;
        }
        if trimmed.is_empty() {
            flush_buf(&mut blocks, &mut buf, false);
            continue;
        }
        if is_markdown_heading_line(trimmed) {
            flush_buf(&mut blocks, &mut buf, false);
            blocks.push(MdBlock {
                kind: MdBlockKind::Heading,
                text: trimmed.to_string(),
                score: 1.0,
            });
            continue;
        }
        buf.push(line);
    }
    flush_buf(&mut blocks, &mut buf, in_fence);
    blocks
}

fn is_markdown_heading_line(trimmed: &str) -> bool {
    let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
    (1..=6).contains(&hashes) && trimmed[hashes..].starts_with(' ')
}

fn score_markdown_content_block(block: &str) -> f32 {
    let visible = strip_markdown_link_targets(block);
    let visible_words = visible.split_ascii_whitespace().count();
    if visible_words == 0 {
        return 0.0;
    }
    let link_density = markdown_link_density(block);
    let length_score = ((visible_words as f32) / 14.0).clamp(0.0, 1.0) * 0.52;
    let clean_ratio = (1.0 - link_density).clamp(0.0, 1.0) * 0.34;
    let has_sentence_punct = visible.contains(". ")
        || visible.ends_with('.')
        || visible.contains('?')
        || visible.contains('!')
        || visible.contains(':')
        || visible.contains(';');
    let punct_bonus = match has_sentence_punct {
        true => 0.16,
        false => 0.0,
    };
    let lower = visible.to_ascii_lowercase();
    let boilerplate_penalty = match visible_words <= 14
        && zenko_core::ZCRAWL_FIT_BOILERPLATE_CUES
            .iter()
            .any(|cue| lower.contains(cue))
    {
        true => 0.40,
        false => 0.0,
    };
    (length_score + clean_ratio + punct_bonus - boilerplate_penalty).clamp(0.0, 1.0)
}

fn strip_markdown_link_targets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'['
            && let Some(rel_mid) = input[i + 1..].find("](")
        {
            let label = &input[i + 1..i + 1 + rel_mid];
            let url_start = i + 1 + rel_mid + 2;
            if let Some(rel_end) = input[url_start..].find(')') {
                out.push_str(label);
                i = url_start + rel_end + 1;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Crawl4AI-inspired `markdown_with_citations`: converts inline `[label](https://...)`
/// links into numbered footnotes (`label [1]`) plus a deduplicated `## References` footer
/// while skipping fenced code blocks and inline backtick code spans (zero regex).
pub fn markdown_with_citations(markdown: &str) -> String {
    let mut refs: Vec<String> = Vec::new();
    let mut ref_index: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut out_lines: Vec<String> = Vec::new();
    let mut in_fence = false;

    for line in markdown.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            out_lines.push(line.to_string());
            continue;
        }
        if in_fence {
            out_lines.push(line.to_string());
            continue;
        }
        out_lines.push(convert_line_links_to_citations(line, &mut refs, &mut ref_index));
    }

    let mut rendered = out_lines.join("\n");
    if !refs.is_empty() {
        rendered.push_str("\n\n## References\n");
        for (idx, url) in refs.iter().enumerate() {
            rendered.push_str(&format!("[{}] {url}\n", idx + 1));
        }
        if rendered.ends_with('\n') {
            rendered.pop();
        }
    }
    rendered
}

fn convert_line_links_to_citations(
    line: &str,
    refs: &mut Vec<String>,
    ref_index: &mut std::collections::HashMap<String, usize>,
) -> String {
    let mut out = String::with_capacity(line.len());
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut in_code = false;

    while i < bytes.len() {
        if bytes[i] == b'`' {
            in_code = !in_code;
            out.push('`');
            i += 1;
            continue;
        }
        let is_img = i > 0 && bytes[i - 1] == b'!';
        if !in_code
            && !is_img
            && bytes[i] == b'['
            && let Some(rel_mid) = line[i + 1..].find("](")
        {
            let label = &line[i + 1..i + 1 + rel_mid];
            let url_start = i + 1 + rel_mid + 2;
            if let Some(rel_end) = line[url_start..].find(')') {
                let url = line[url_start..url_start + rel_end].trim();
                if (url.starts_with("http://") || url.starts_with("https://"))
                    && !label.contains('\n')
                {
                    let num = match ref_index.get(url) {
                        Some(&existing) => existing,
                        None => {
                            let next = refs.len() + 1;
                            refs.push(url.to_string());
                            ref_index.insert(url.to_string(), next);
                            next
                        }
                    };
                    if label.trim().is_empty() || label.trim() == url {
                        out.push_str(&format!("[{num}]"));
                    } else {
                        out.push_str(label.trim());
                        out.push_str(&format!(" [{num}]"));
                    }
                    i = url_start + rel_end + 1;
                    continue;
                }
            }
        }
        let ch = line[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_structured_html_to_clean_markdown_with_links_code_and_entities() {
        let html = r#"
        <!doctype html>
        <html>
          <head><title>Ignored</title><style>body { color: red; }</style></head>
          <body>
            <h1>Zenko &amp; Rust</h1>
            <p>Read the <a href="/docs/guide">Guide &rarr;</a> and call <code>hash_edit()</code>.</p>
            <script>window.evil = 1;</script>
            <ul>
              <li>Fast &amp; safe</li>
              <li>Zero regex</li>
            </ul>
            <pre><code>fn main() {
    println!("hi");
}</code></pre>
          </body>
        </html>
        "#;
        let md = html_to_markdown(html, Some("https://zenko.dev"), Some("/"));
        assert!(md.contains("# Zenko & Rust"), "md={md}");
        assert!(
            md.contains("[Guide →](https://zenko.dev/docs/guide)"),
            "md={md}"
        );
        assert!(md.contains("`hash_edit()`"), "md={md}");
        assert!(md.contains("- Fast & safe"), "md={md}");
        assert!(
            md.contains("```\nfn main() {\n    println!(\"hi\");\n}\n```"),
            "md={md}"
        );
        assert!(!md.contains("window.evil"), "script must be stripped");
        assert!(!md.contains("color: red"), "style must be stripped");
        assert_eq!(
            resolve_href(Some("https://industmt.com"), Some("/"), "tel:+919242777777"),
            None,
            "tel: links must never be prefixed with base origin"
        );
        assert_eq!(
            resolve_href(Some("https://industmt.com"), Some("/"), "sms:+919242777777"),
            None
        );
        assert_eq!(
            resolve_href(Some("https://industmt.com"), Some("/"), "/quotes"),
            Some("https://industmt.com/quotes".into())
        );
    }

    #[test]
    fn skips_html_parsing_for_json_and_source_code() {
        assert!(!should_parse_as_html(
            Some("application/json; charset=utf-8"),
            "{\"html\":\"<div>ok</div>\"}"
        ));
        assert!(!should_parse_as_html(
            Some("text/plain"),
            "fn foo<T>(v: Vec<String>) -> Result<T> { todo!() }"
        ));
        assert!(should_parse_as_html(
            Some("text/html; charset=utf-8"),
            "plain body"
        ));
        assert!(should_parse_as_html(
            None,
            "<html><body><h1>Hi</h1></body></html>"
        ));
    }

    #[test]
    fn decodes_numeric_and_named_entities() {
        assert_eq!(
            decode_html_entities("A &amp; B &#39;ok&#x21; &lt;tag&gt;"),
            "A & B 'ok! <tag>"
        );
    }

    #[test]
    fn readable_markdown_preserves_multi_article_catalogs_and_collapses_dot_segments() {
        let html = r#"
        <html><head><title>Science Catalog</title></head><body>
          <section>
            <article class="product_pod"><h3><a href="../../../book-a/index.html">Book Alpha</a></h3><p>£42.96</p><p>In stock</p><p>Detailed description padding to exceed two hundred and forty bytes so naive single-article isolation would have dropped siblings.</p></article>
            <article class="product_pod"><h3><a href="../../../book-b/index.html">Book Beta</a></h3><p>£57.36</p><p>In stock</p><p>Second catalog card description padding to exceed two hundred and forty bytes cleanly.</p></article>
            <article class="product_pod"><h3><a href="../../../book-c/index.html">Book Gamma</a></h3><p>£19.99</p><p>In stock</p><p>Third catalog card description padding to exceed two hundred and forty bytes cleanly.</p></article>
          </section>
        </body></html>"#;
        let (title, md) = html_to_readable_markdown(
            html,
            Some("https://books.toscrape.com"),
            Some("/catalogue/category/books/science_22/"),
        );
        assert_eq!(title.as_deref(), Some("Science Catalog"));
        assert!(md.contains("Book Alpha") && md.contains("£42.96"), "md={md}");
        assert!(md.contains("Book Beta") && md.contains("£57.36"), "md={md}");
        assert!(md.contains("Book Gamma") && md.contains("£19.99"), "md={md}");
        assert!(
            md.contains("https://books.toscrape.com/catalogue/book-a/index.html"),
            "dot segments must collapse cleanly: {md}"
        );
    }

    #[test]
    fn fit_markdown_prunes_boilerplate_and_citations_number_deduplicated_links() {
        let raw = "\
# Zenko Architecture

Zenko compiles to a single native Rust binary with zero Node.js runtime overhead. Read the [Architecture Guide](https://zenko.dev/docs/arch) and [API Spec](https://zenko.dev/docs/api) or revisit the [Guide](https://zenko.dev/docs/arch).

```rust
let example = \"[not a link](https://example.com/code)\";
```

## Footer Links

[Home](https://zenko.dev/) [Pricing](https://zenko.dev/pricing) [Login](https://zenko.dev/login)

Accept all cookies and privacy policy";

        let fit = prune_to_fit_markdown(raw, 0.42);
        assert!(fit.contains("# Zenko Architecture"), "fit={fit}");
        assert!(fit.contains("single native Rust binary"), "fit={fit}");
        assert!(fit.contains("let example ="), "code block must survive: {fit}");
        assert!(!fit.contains("Accept all cookies"), "cookie line must be pruned: {fit}");
        assert!(!fit.contains("## Footer Links"), "orphan boilerplate heading must be pruned: {fit}");

        let cited = markdown_with_citations(&fit);
        assert!(cited.contains("Architecture Guide [1]"), "cited={cited}");
        assert!(cited.contains("API Spec [2]"), "cited={cited}");
        assert!(cited.contains("Guide [1]"), "duplicate URL must reuse [1]: {cited}");
        assert!(
            cited.contains("let example = \"[not a link](https://example.com/code)\";"),
            "fenced code must not be rewritten: {cited}"
        );
        assert!(cited.contains("## References\n[1] https://zenko.dev/docs/arch\n[2] https://zenko.dev/docs/api"), "cited={cited}");
    }
}
