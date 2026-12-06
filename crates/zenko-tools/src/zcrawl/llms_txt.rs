//! Deterministic, zero-regex `/llms-full.txt` & `/llms.txt` fast-path discovery and FSM parser.
//!
//! Probes `zenko_core::LLMS_TXT_PROBE_PATHS` against a site's origin with SSRF verification and
//! strict byte bounds (`LLMS_TXT_MAX_BYTES`), rejecting HTML fallback pages so `zcrawl`,
//! `web_fetch`, and `skill_compile` ingest modern documentation sites up to 10x faster.

use crate::html_md::should_parse_as_html;
use crate::web::{parse_http_url, resolve_redirect_url, verify_url_safe};
use crate::zsearch::extract::read_capped_bytes;
use reqwest::Client;
use std::collections::HashSet;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    DEFAULT_WEB_FETCH_USER_AGENT, LLMS_TXT_MAX_BYTES, LLMS_TXT_MAX_LINKS, LLMS_TXT_PROBE_PATHS,
    ZSEARCH_PAGE_TIMEOUT_SECS,
};

#[derive(Debug, Clone)]
pub struct LlmsTxtLink {
    pub title: String,
    pub url: String,
    pub description: String,
    pub section: String,
}

#[derive(Debug, Clone)]
pub struct LlmsTxtDocument {
    pub url: String,
    pub is_full_bundle: bool,
    pub title: String,
    pub summary: String,
    pub body: String,
    pub links: Vec<LlmsTxtLink>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

/// Deterministic zero-regex line FSM parser for `llms.txt` / `llms-full.txt` documents.
pub fn parse_llms_txt(source_url: &str, body: &str) -> LlmsTxtDocument {
    let mut title = String::new();
    let mut summary = String::new();
    let mut current_section = String::new();
    let mut links = Vec::new();
    let mut seen_urls = HashSet::new();

    let parsed_source = parse_http_url(source_url).ok();
    for raw in body.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if title.is_empty() && let Some(h1) = line.strip_prefix("# ") {
            title = h1.trim().to_string();
            continue;
        }
        if summary.is_empty() && let Some(q) = line.strip_prefix("> ") {
            summary = q.trim().to_string();
            continue;
        }
        if let Some(h2) = line.strip_prefix("## ") {
            current_section = h2.trim().to_string();
            continue;
        }
        if links.len() >= LLMS_TXT_MAX_LINKS {
            continue;
        }
        if let Some((link_title, raw_href, desc)) = parse_markdown_link_line(line) {
            let resolved = match parsed_source.as_ref() {
                Some(base) => resolve_redirect_url(base, raw_href),
                None => raw_href.to_string(),
            };
            if (resolved.starts_with("http://") || resolved.starts_with("https://"))
                && seen_urls.insert(resolved.clone())
            {
                links.push(LlmsTxtLink {
                    title: link_title.to_string(),
                    url: resolved,
                    description: desc.to_string(),
                    section: current_section.clone(),
                });
            }
        }
    }

    let is_full_bundle = source_url.to_ascii_lowercase().contains("llms-full.txt")
        || (body.len() >= 6_000 && links.len() <= 8);

    LlmsTxtDocument {
        url: source_url.to_string(),
        is_full_bundle,
        title,
        summary,
        body: body.to_string(),
        links,
        etag: None,
        last_modified: None,
    }
}

/// Extracts `- [Title](URL): description` or `[Title](URL)` from a single line without regex.
fn parse_markdown_link_line(line: &str) -> Option<(&str, &str, &str)> {
    let trimmed = line
        .trim_start_matches(['-', '*', '+', ' '])
        .trim_start();
    let after_open = trimmed.strip_prefix('[')?;
    let close_bracket = after_open.find("](")?;
    let title = after_open[..close_bracket].trim();
    let after_paren = &after_open[close_bracket + 2..];
    let close_paren = after_paren.find(')')?;
    let href = after_paren[..close_paren].trim();
    if title.is_empty() || href.is_empty() {
        return None;
    }
    let tail = after_paren[close_paren + 1..]
        .trim()
        .trim_start_matches([':', '-', '—', ' '])
        .trim();
    Some((title, href, tail))
}

fn looks_like_valid_llms_txt(content_type: Option<&str>, body: &str) -> bool {
    let trimmed = body.trim();
    if trimmed.len() < 40 {
        return false;
    }
    if should_parse_as_html(content_type, trimmed) {
        return false;
    }
    let low = trimmed[..trimmed.len().min(512)].to_ascii_lowercase();
    if low.contains("<!doctype html") || low.contains("<html") {
        return false;
    }
    // Must contain at least a markdown heading or markdown link to avoid plain error text.
    trimmed.contains("# ") || trimmed.contains("](")
}

/// Probes `LLMS_TXT_PROBE_PATHS` on `seed_url`'s origin, returning the first valid `llms-full.txt`
/// or `llms.txt` document (SSRF-verified, byte-capped, cancellation-aware).
pub async fn probe_llms_txt(
    client: &Client,
    seed_url: &str,
    prefer_full: bool,
    cancel: &CancellationToken,
) -> Option<LlmsTxtDocument> {
    let parsed = parse_http_url(seed_url).ok()?;
    let ordered_paths: Vec<&str> = match prefer_full {
        true => LLMS_TXT_PROBE_PATHS.to_vec(),
        false => {
            let mut v: Vec<&str> = LLMS_TXT_PROBE_PATHS
                .iter()
                .copied()
                .filter(|p| !p.contains("full"))
                .collect();
            for p in LLMS_TXT_PROBE_PATHS {
                if !v.contains(p) {
                    v.push(p);
                }
            }
            v
        }
    };

    for suffix in ordered_paths {
        if cancel.is_cancelled() {
            return None;
        }
        let candidate = format!("{}{}", parsed.origin.trim_end_matches('/'), suffix);
        if verify_url_safe(&candidate).await.is_err() {
            continue;
        }
        let req = client
            .get(&candidate)
            .header(reqwest::header::USER_AGENT, DEFAULT_WEB_FETCH_USER_AGENT)
            .header(reqwest::header::ACCEPT, "text/markdown, text/plain;q=0.9")
            .timeout(Duration::from_secs(ZSEARCH_PAGE_TIMEOUT_SECS.min(8)));
        let Ok(resp) = tokio::select!(
            _ = cancel.cancelled() => return None,
            r = req.send() => r,
        ) else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(String::from);
        let etag = resp
            .headers()
            .get(reqwest::header::ETAG)
            .and_then(|v| v.to_str().ok())
            .map(String::from);
        let last_modified = resp
            .headers()
            .get(reqwest::header::LAST_MODIFIED)
            .and_then(|v| v.to_str().ok())
            .map(String::from);
        let Ok(raw_bytes) = tokio::select!(
            _ = cancel.cancelled() => return None,
            r = read_capped_bytes(resp, LLMS_TXT_MAX_BYTES) => r,
        ) else {
            continue;
        };
        let body = String::from_utf8_lossy(&raw_bytes).into_owned();
        if !looks_like_valid_llms_txt(content_type.as_deref(), &body) {
            continue;
        }
        let mut doc = parse_llms_txt(&candidate, &body);
        doc.etag = etag;
        doc.last_modified = last_modified;
        return Some(doc);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_llms_txt_links_sections_and_rejects_html() {
        let sample = "# Zenko Docs\n> Native Rust autonomous agent.\n\n## Core\n- [Architecture](/docs/arch.md): Core crates overview\n- [Skills](https://docs.zenko.dev/skills.md) - Skill engine\n";
        let doc = parse_llms_txt("https://docs.zenko.dev/llms.txt", sample);
        assert_eq!(doc.title, "Zenko Docs");
        assert_eq!(doc.summary, "Native Rust autonomous agent.");
        assert_eq!(doc.links.len(), 2);
        assert_eq!(doc.links[0].section, "Core");
        assert_eq!(doc.links[0].url, "https://docs.zenko.dev/docs/arch.md");
        assert_eq!(doc.links[0].description, "Core crates overview");
        assert!(!looks_like_valid_llms_txt(
            Some("text/html"),
            "<!DOCTYPE html><html><body>Not found</body></html>"
        ));
        assert!(looks_like_valid_llms_txt(Some("text/plain"), sample));
    }
}
