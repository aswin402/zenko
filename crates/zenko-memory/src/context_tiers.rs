//! Deterministic zero-LLM, zero-regex L0 / L1 / L2 progressive context tier synthesizer.
//! Projects any Markdown document or `zenko://` directory into:
//! - **L0 (Abstract):** ~60-100 token single-paragraph summary for fast filtering & search
//! - **L1 (Overview):** ~400-800 token structural outline (headings + lead lines + links + children + relations)
//! - **L2 (Full Detail):** Raw full content loaded strictly on demand

use std::collections::BTreeSet;
use zenko_core::{
    CONTEXT_TIER_L0_MAX_CHARS, CONTEXT_TIER_L1_MAX_CHARS, CONTEXT_TIER_L1_MAX_LINKS,
    CONTEXT_TIER_L1_MAX_SECTIONS, CONTEXT_URI_SCHEME, ContextChildEntry, ContextRelation,
    ContextTier,
};

fn truncate_chars_clean(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    match trimmed.chars().count() <= max_chars {
        true => trimmed.to_string(),
        false => {
            let cut: String = trimmed.chars().take(max_chars.saturating_sub(3)).collect();
            format!("{}...", cut.trim_end())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrontmatterState {
    Start,
    InFrontmatter,
    Body,
}

/// Deterministic line-FSM YAML frontmatter splitter extracting `summary`/`description`/`tldr`.
fn split_frontmatter_summary<'a>(raw: &'a str) -> (Option<String>, Vec<&'a str>) {
    let mut state = FrontmatterState::Start;
    let mut summary: Option<String> = None;
    let mut body_lines: Vec<&'a str> = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        match (state, trimmed == "---") {
            (FrontmatterState::Start, true) => {
                state = FrontmatterState::InFrontmatter;
            }
            (FrontmatterState::Start, false) => {
                state = FrontmatterState::Body;
                body_lines.push(line);
            }
            (FrontmatterState::InFrontmatter, true) => {
                state = FrontmatterState::Body;
            }
            (FrontmatterState::InFrontmatter, false) => {
                if summary.is_none()
                    && let Some((k, v)) = trimmed.split_once(':')
                {
                    let key = k.trim().to_ascii_lowercase();
                    let val = v.trim().trim_matches('"').trim_matches('\'').trim();
                    match (key.as_str(), val.is_empty()) {
                        ("summary" | "description" | "tldr" | "abstract", false) => {
                            summary = Some(val.to_string());
                        }
                        _ => {}
                    }
                }
            }
            (FrontmatterState::Body, _) => {
                body_lines.push(line);
            }
        }
    }

    (summary, body_lines)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FenceState {
    Normal,
    InFence,
}

/// Zero-regex deterministic extractor for `[[wikilinks]]` and `zenko://...` references.
pub fn extract_context_links(text: &str, max_links: usize) -> Vec<String> {
    let mut links = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let bytes = text.as_bytes();
    let scheme_bytes = CONTEXT_URI_SCHEME.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() && links.len() < max_links {
        if i + 2 < bytes.len() && bytes[i] == b'[' && bytes[i + 1] == b'[' {
            let start = i + 2;
            let mut end = start;
            while end + 1 < bytes.len()
                && !(bytes[end] == b']' && bytes[end + 1] == b']')
                && bytes[end] != b'\n'
            {
                end += 1;
            }
            if end + 1 < bytes.len() && bytes[end] == b']' && bytes[end + 1] == b']' {
                if let Ok(inner) = std::str::from_utf8(&bytes[start..end]) {
                    let raw_target = inner.split('|').next().unwrap_or("").trim();
                    if !raw_target.is_empty() && seen.insert(raw_target.to_ascii_lowercase()) {
                        links.push(format!("[[{raw_target}]]"));
                    }
                }
                i = end + 2;
                continue;
            }
        }

        if bytes[i..].starts_with(scheme_bytes) {
            let start = i;
            let mut end = i + scheme_bytes.len();
            while end < bytes.len() {
                let b = bytes[end];
                let allowed = b.is_ascii_alphanumeric()
                    || matches!(b, b'/' | b'-' | b'_' | b'.' | b':' | b'#');
                match allowed {
                    true => end += 1,
                    false => break,
                }
            }
            if let Ok(raw_uri) = std::str::from_utf8(&bytes[start..end]) {
                let uri = raw_uri.trim_end_matches(['.', ',', ':', ';', ')']);
                if uri.len() > CONTEXT_URI_SCHEME.len() && seen.insert(uri.to_ascii_lowercase()) {
                    links.push(uri.to_string());
                }
            }
            i = end;
            continue;
        }
        i += 1;
    }

    links
}

/// Synthesizes a compact **L0 Abstract** (~60-100 tokens) with zero LLM calls and zero regex.
pub fn synthesize_l0_abstract(title: &str, raw_markdown: &str, child_count: usize) -> String {
    let (fm_summary, body_lines) = split_frontmatter_summary(raw_markdown);

    let lead = match fm_summary {
        Some(s) => s,
        None => {
            let mut fence = FenceState::Normal;
            let mut first_prose: Option<String> = None;
            let mut first_heading: Option<String> = None;
            for raw in &body_lines {
                let t = raw.trim();
                if t.starts_with("```") {
                    fence = match fence {
                        FenceState::Normal => FenceState::InFence,
                        FenceState::InFence => FenceState::Normal,
                    };
                    continue;
                }
                if fence == FenceState::InFence || t.is_empty() || t.starts_with("<!--") {
                    continue;
                }
                if let Some(h) = t.strip_prefix('#') {
                    let clean_h = h.trim_start_matches('#').trim();
                    if first_heading.is_none() && !clean_h.is_empty() {
                        first_heading = Some(clean_h.to_string());
                    }
                    continue;
                }
                let cleaned = t
                    .trim_start_matches(['-', '*', '>', ' '])
                    .trim();
                if cleaned.chars().count() >= 12 {
                    first_prose = Some(cleaned.to_string());
                    break;
                }
            }
            first_prose
                .or(first_heading)
                .unwrap_or_else(|| title.trim().to_string())
        }
    };

    let suffix = match child_count {
        0 => String::new(),
        1 => " [1 child]".to_string(),
        n => format!(" [{n} children]"),
    };
    let clean_lead = truncate_chars_clean(&lead, CONTEXT_TIER_L0_MAX_CHARS.saturating_sub(suffix.len()));
    format!("{clean_lead}{suffix}")
}

/// Synthesizes a structured **L1 Overview** (~400-800 tokens): L0 lead + section tree with
/// lead points + inline links + optional directory child manifest + cross-store relations.
pub fn synthesize_l1_overview(
    title: &str,
    raw_markdown: &str,
    children: &[ContextChildEntry],
    relations: &[ContextRelation],
) -> String {
    let (_, body_lines) = split_frontmatter_summary(raw_markdown);
    let l0 = synthesize_l0_abstract(title, raw_markdown, children.len());

    let mut out = String::with_capacity(1024);
    out.push_str(&format!("# {title} [L1 Overview]\n"));
    out.push_str(&format!("Summary: {l0}\n"));

    let mut fence = FenceState::Normal;
    let mut sections: Vec<(usize, String, Option<String>)> = Vec::new();
    for raw in &body_lines {
        let t = raw.trim();
        if t.starts_with("```") {
            fence = match fence {
                FenceState::Normal => FenceState::InFence,
                FenceState::InFence => FenceState::Normal,
            };
            continue;
        }
        if fence == FenceState::InFence || t.is_empty() || t.starts_with("<!--") {
            continue;
        }
        if t.starts_with('#') {
            let level = t.bytes().take_while(|&b| b == b'#').count().clamp(1, 3);
            let heading = t[level..].trim();
            if !heading.is_empty() && sections.len() < CONTEXT_TIER_L1_MAX_SECTIONS {
                sections.push((level, heading.to_string(), None));
            }
            continue;
        }
        if let Some(last) = sections.last_mut()
            && last.2.is_none()
        {
            let cleaned = t.trim_start_matches(['-', '*', '>', ' ']).trim();
            if !cleaned.is_empty() {
                last.2 = Some(truncate_chars_clean(cleaned, 140));
            }
        }
    }

    if !sections.is_empty() {
        out.push_str("\n## Structure\n");
        for (level, heading, snippet) in sections {
            let indent = match level {
                1 => "",
                2 => "  ",
                _ => "    ",
            };
            match snippet {
                Some(s) => out.push_str(&format!("{indent}- {heading}: {s}\n")),
                None => out.push_str(&format!("{indent}- {heading}\n")),
            }
        }
    }

    if !children.is_empty() {
        out.push_str("\n## Entries\n");
        for child in children.iter().take(24) {
            let kind_tag = match child.is_dir {
                true => "dir",
                false => "item",
            };
            out.push_str(&format!(
                "- `{}` [{kind_tag}] ({}): {}\n",
                child.uri,
                child.title,
                truncate_chars_clean(&child.summary_l0, 120)
            ));
        }
        if children.len() > 24 {
            out.push_str(&format!("- ... (+{} more entries)\n", children.len() - 24));
        }
    }

    let links = extract_context_links(raw_markdown, CONTEXT_TIER_L1_MAX_LINKS);
    if !links.is_empty() {
        out.push_str(&format!("\n## Inline References\n{}\n", links.join(", ")));
    }

    if !relations.is_empty() {
        out.push_str("\n## Cross-Store Relations\n");
        for rel in relations.iter().take(12) {
            let note = match rel.reason.trim().is_empty() {
                true => String::new(),
                false => format!(" ({})", truncate_chars_clean(&rel.reason, 80)),
            };
            out.push_str(&format!(
                "- `{}` --[{}]--> `{}`{note}\n",
                rel.from_uri,
                rel.kind.as_str(),
                rel.to_uri
            ));
        }
    }

    truncate_chars_clean(&out, CONTEXT_TIER_L1_MAX_CHARS)
}

/// Renders content at the requested progressive `ContextTier` (`L0`, `L1`, or full `L2`).
pub fn render_context_tier(
    title: &str,
    raw_markdown: &str,
    tier: ContextTier,
    children: &[ContextChildEntry],
    relations: &[ContextRelation],
) -> String {
    match tier {
        ContextTier::L0 => synthesize_l0_abstract(title, raw_markdown, children.len()),
        ContextTier::L1 => synthesize_l1_overview(title, raw_markdown, children, relations),
        ContextTier::L2 => match raw_markdown.trim().is_empty() && !children.is_empty() {
            true => synthesize_l1_overview(title, raw_markdown, children, relations),
            false => raw_markdown.to_string(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthesizes_l0_abstract_and_l1_overview_without_regex_or_llm() {
        let doc = "\
---
title: Auth Architecture
summary: HMAC-SHA256 stateless tokens with 15m TTL and SQLite revocation list.
---

# Auth Architecture

## Token Flow
- Tokens are signed with HS256 and verified in middleware.
- See [[session-store]] and zenko://skills/auth-hardening for runbook.

```rust
// code fences must not pollute L1 headings
# not a heading
```

## Revocation
- Revoked JTIs live in SQLite WAL with automatic expiry pruning.
";
        let l0 = synthesize_l0_abstract("Auth Architecture", doc, 0);
        assert!(l0.contains("HMAC-SHA256 stateless tokens"));
        assert!(l0.chars().count() <= CONTEXT_TIER_L0_MAX_CHARS);

        let l1 = synthesize_l1_overview("Auth Architecture", doc, &[], &[]);
        assert!(l1.contains("## Structure"));
        assert!(l1.contains("Token Flow"));
        assert!(l1.contains("Revocation"));
        assert!(!l1.contains("not a heading"));
        assert!(l1.contains("[[session-store]]"));
        assert!(l1.contains("zenko://skills/auth-hardening"));
        assert!(l1.chars().count() <= CONTEXT_TIER_L1_MAX_CHARS);
    }
}
