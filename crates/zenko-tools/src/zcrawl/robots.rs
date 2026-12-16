//! Zero-regex RFC 9309 `robots.txt` parser, `Sitemap:` extractor, and XML/Gzip
//! `sitemap.xml` / `sitemap_index.xml` seeder for `zcrawl` (`searchxyz` parity).

use crate::html_md::decode_html_entities;
use crate::web::{read_bounded_response_bytes, verify_url_safe};
use flate2::read::GzDecoder;
use reqwest::Client;
use std::collections::HashSet;
use std::io::Read;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use zenko_core::{
    DEFAULT_WEB_FETCH_USER_AGENT, ZCRAWL_MAX_ROBOTS_BYTES, ZCRAWL_MAX_SITEMAP_BYTES,
    ZCRAWL_MAX_SITEMAP_CHILDREN, ZCRAWL_MAX_SITEMAP_URLS,
};
use zenko_memory::SqliteStore;

#[derive(Debug, Clone, Default)]
pub struct RobotsRules {
    rules: Vec<RobotsRule>,
    pub crawl_delay_ms: Option<u64>,
    pub sitemaps: Vec<String>,
}

#[derive(Debug, Clone)]
struct RobotsRule {
    allow: bool,
    pattern: String,
}

impl RobotsRules {
    /// Parses `robots.txt` selecting the most specific matching group (`zenko` > `*`)
    /// while preserving all global `Sitemap:` URLs.
    pub fn parse(raw: &str) -> Self {
        let mut specific = Self::default();
        let mut wildcard = Self::default();
        let mut sitemaps: Vec<String> = Vec::new();
        let mut in_specific = false;
        let mut in_wildcard = false;
        let mut seen_rule_in_block = false;

        for raw_line in raw.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let Some((k_raw, v_raw)) = line.split_once(':') else {
                continue;
            };
            let key = k_raw.trim().to_ascii_lowercase();
            let val = v_raw.trim();

            match key.as_str() {
                "user-agent" => {
                    if seen_rule_in_block {
                        in_specific = false;
                        in_wildcard = false;
                        seen_rule_in_block = false;
                    }
                    let ua = val.to_ascii_lowercase();
                    match ua.as_str() {
                        "*" => in_wildcard = true,
                        other if other.contains("zenko") => in_specific = true,
                        _ => {}
                    }
                }
                "allow" | "disallow" => {
                    seen_rule_in_block = true;
                    if val.is_empty() {
                        continue;
                    }
                    let rule = RobotsRule {
                        allow: key == "allow",
                        pattern: val.to_string(),
                    };
                    if in_specific {
                        specific.rules.push(rule.clone());
                    }
                    if in_wildcard {
                        wildcard.rules.push(rule);
                    }
                }
                "crawl-delay" => {
                    seen_rule_in_block = true;
                    if let Ok(secs) = val.parse::<f64>()
                        && secs.is_finite()
                        && secs >= 0.0
                    {
                        let ms = (secs.min(10.0) * 1000.0) as u64;
                        if in_specific {
                            specific.crawl_delay_ms = Some(ms);
                        }
                        if in_wildcard {
                            wildcard.crawl_delay_ms = Some(ms);
                        }
                    }
                }
                "sitemap" => {
                    if (val.starts_with("http://") || val.starts_with("https://"))
                        && sitemaps.len() < ZCRAWL_MAX_SITEMAP_CHILDREN * 2
                        && !sitemaps.iter().any(|s| s == val)
                    {
                        sitemaps.push(val.to_string());
                    }
                }
                _ => {}
            }
        }

        let mut chosen = match specific.rules.is_empty() && specific.crawl_delay_ms.is_none() {
            true => wildcard,
            false => specific,
        };
        chosen.sitemaps = sitemaps;
        chosen
    }

    /// Evaluates whether a path+query (e.g. `/docs/getting-started`) is allowed per RFC 9309
    /// longest-match precedence (ties broken in favor of `Allow`).
    pub fn is_allowed(&self, path_and_query: &str) -> bool {
        let path = match path_and_query.starts_with('/') {
            true => path_and_query,
            false => "/",
        };
        let mut best: Option<(usize, bool)> = None;
        for rule in &self.rules {
            if robots_pattern_matches(&rule.pattern, path) {
                let len = rule.pattern.len();
                let replace = match best {
                    None => true,
                    Some((prev_len, prev_allow)) => {
                        len > prev_len || (len == prev_len && rule.allow && !prev_allow)
                    }
                };
                if replace {
                    best = Some((len, rule.allow));
                }
            }
        }
        best.map(|(_, allow)| allow).unwrap_or(true)
    }
}

/// Deterministic zero-regex robots.txt pattern matcher supporting `*` wildcards and `$` end anchor.
fn robots_pattern_matches(pattern: &str, text: &str) -> bool {
    let (anchored_end, pat) = match pattern.strip_suffix('$') {
        Some(p) => (true, p),
        None => (false, pattern),
    };
    let p_bytes = pat.as_bytes();
    let t_bytes = text.as_bytes();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_pi: Option<usize> = None;
    let mut star_ti = 0usize;

    while ti < t_bytes.len() {
        match (p_bytes.get(pi).copied(), star_pi) {
            (Some(b'*'), _) => {
                star_pi = Some(pi);
                pi += 1;
                star_ti = ti;
            }
            (Some(pb), _) if pb == t_bytes[ti] => {
                pi += 1;
                ti += 1;
            }
            (_, Some(sp)) => {
                pi = sp + 1;
                star_ti += 1;
                ti = star_ti;
            }
            (None, None) if !anchored_end => return true,
            _ => return false,
        }
    }
    while pi < p_bytes.len() && p_bytes[pi] == b'*' {
        pi += 1;
    }
    pi == p_bytes.len() && (!anchored_end || ti == t_bytes.len())
}

#[derive(Debug, Clone, Default)]
pub struct SitemapParsed {
    pub urls: Vec<String>,
    pub child_sitemaps: Vec<String>,
}

/// Decompresses `.xml.gz` (gzip magic `1F 8B`) bounded to `ZCRAWL_MAX_SITEMAP_BYTES`, or reads UTF-8 XML.
pub fn decode_sitemap_bytes(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
        let mut dec = GzDecoder::new(bytes);
        let mut out = Vec::with_capacity(bytes.len().min(64 * 1024));
        let mut buf = [0u8; 8192];
        while out.len() < ZCRAWL_MAX_SITEMAP_BYTES {
            match dec.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    let take = n.min(ZCRAWL_MAX_SITEMAP_BYTES.saturating_sub(out.len()));
                    out.extend_from_slice(&buf[..take]);
                }
            }
        }
        return String::from_utf8_lossy(&out).into_owned();
    }
    let cap = bytes.len().min(ZCRAWL_MAX_SITEMAP_BYTES);
    String::from_utf8_lossy(&bytes[..cap]).into_owned()
}

/// Pure-Rust zero-regex XML sitemap parser supporting `<urlset>` and `<sitemapindex>`.
pub fn parse_sitemap_xml(xml: &str) -> SitemapParsed {
    let lower = xml.to_ascii_lowercase();
    let is_index = lower.contains("<sitemapindex");
    let mut out = SitemapParsed::default();
    let mut seen: HashSet<String> = HashSet::new();
    let mut pos = 0usize;

    while pos < lower.len() {
        let Some(rel_open) = lower[pos..].find("<loc") else {
            break;
        };
        let open = pos + rel_open;
        let Some(rel_gt) = xml[open..].find('>') else {
            break;
        };
        let val_start = open + rel_gt + 1;
        let Some(rel_close) = lower[val_start..].find("</loc") else {
            break;
        };
        let raw_loc = xml[val_start..val_start + rel_close].trim();
        let unwrapped = raw_loc
            .strip_prefix("<![CDATA[")
            .and_then(|s| s.strip_suffix("]]>"))
            .unwrap_or(raw_loc)
            .trim();
        let decoded = decode_html_entities(unwrapped);
        if (decoded.starts_with("http://") || decoded.starts_with("https://"))
            && seen.insert(decoded.clone())
        {
            match is_index {
                true if out.child_sitemaps.len() < ZCRAWL_MAX_SITEMAP_CHILDREN => {
                    out.child_sitemaps.push(decoded);
                }
                false if out.urls.len() < ZCRAWL_MAX_SITEMAP_URLS => {
                    out.urls.push(decoded);
                }
                _ => {}
            }
        }
        pos = val_start + rel_close + 5;
    }
    out
}

/// Discovers page URLs from `robots.txt` `Sitemap:` entries (or `{origin}/sitemap.xml`),
/// following bounded `<sitemapindex>` children safely with SSRF checks.
pub async fn discover_sitemap_urls(
    client: &Client,
    origin: &str,
    robots_sitemaps: &[String],
    cancel: &CancellationToken,
) -> Vec<String> {
    let mut queue: Vec<String> = match robots_sitemaps.is_empty() {
        true => vec![format!("{}/sitemap.xml", origin.trim_end_matches('/'))],
        false => robots_sitemaps
            .iter()
            .take(ZCRAWL_MAX_SITEMAP_CHILDREN)
            .cloned()
            .collect(),
    };
    let mut visited_sitemaps: HashSet<String> = HashSet::new();
    let mut urls: Vec<String> = Vec::new();
    let mut seen_urls: HashSet<String> = HashSet::new();
    let mut fetches = 0usize;

    while let Some(sm_url) = queue.pop() {
        if fetches >= ZCRAWL_MAX_SITEMAP_CHILDREN + 1
            || urls.len() >= ZCRAWL_MAX_SITEMAP_URLS
            || cancel.is_cancelled()
        {
            break;
        }
        if !visited_sitemaps.insert(sm_url.clone()) {
            continue;
        }
        if verify_url_safe(&sm_url).await.is_err() {
            continue;
        }
        fetches += 1;
        let req = client
            .get(&sm_url)
            .header(reqwest::header::USER_AGENT, DEFAULT_WEB_FETCH_USER_AGENT)
            .timeout(Duration::from_secs(6))
            .send();
        let resp = tokio::select! {
            _ = cancel.cancelled() => break,
            r = req => match r {
                Ok(resp) if resp.status().is_success() => resp,
                _ => continue,
            }
        };
        let Ok(bytes) = read_bounded_response_bytes(resp, ZCRAWL_MAX_SITEMAP_BYTES).await else {
            continue;
        };
        let xml = decode_sitemap_bytes(&bytes);
        let parsed = parse_sitemap_xml(&xml);
        for child in parsed.child_sitemaps {
            if !visited_sitemaps.contains(&child) {
                queue.push(child);
            }
        }
        for u in parsed.urls {
            if urls.len() >= ZCRAWL_MAX_SITEMAP_URLS {
                break;
            }
            if seen_urls.insert(u.clone()) {
                urls.push(u);
            }
        }
    }
    urls
}

/// Fetches or loads cached `/robots.txt` for an origin (e.g. `https://docs.rs`).
pub async fn load_robots_rules(
    client: &Client,
    store: Option<&SqliteStore>,
    origin: &str,
    cancel: &CancellationToken,
) -> RobotsRules {
    if let Some(db) = store
        && let Ok(Some(cached)) = db.get_cached_robots_txt(origin)
    {
        return RobotsRules::parse(&cached);
    }

    let robots_url = format!("{}/robots.txt", origin.trim_end_matches('/'));
    if verify_url_safe(&robots_url).await.is_err() {
        return RobotsRules::default();
    }

    let req = client
        .get(&robots_url)
        .header(reqwest::header::USER_AGENT, DEFAULT_WEB_FETCH_USER_AGENT)
        .timeout(Duration::from_secs(5))
        .send();

    let resp = tokio::select! {
        _ = cancel.cancelled() => return RobotsRules::default(),
        r = req => match r {
            Ok(resp) => resp,
            Err(_) => return RobotsRules::default(),
        }
    };

    let body = match resp.status().is_success() {
        true => match read_bounded_response_bytes(resp, ZCRAWL_MAX_ROBOTS_BYTES).await {
            Ok(b) => String::from_utf8_lossy(&b).into_owned(),
            Err(_) => String::new(),
        },
        false => String::new(),
    };
    if let Some(db) = store {
        let _ = db.put_cached_robots_txt(origin, &body);
    }
    RobotsRules::parse(&body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use std::io::Write;

    #[test]
    fn robots_parser_handles_longest_match_wildcards_crawl_delay_and_sitemaps() {
        let raw = r#"
        User-agent: *
        Disallow: /private/
        Disallow: /docs/*.pdf$
        Allow: /private/public-guide
        Crawl-delay: 0.5
        Sitemap: https://docs.zenko.dev/sitemap.xml
        Sitemap: https://docs.zenko.dev/sitemap-api.xml.gz
        "#;
        let rules = RobotsRules::parse(raw);
        assert!(!rules.is_allowed("/private/secret"));
        assert!(rules.is_allowed("/private/public-guide"));
        assert!(!rules.is_allowed("/docs/spec.pdf"));
        assert!(rules.is_allowed("/docs/spec.html"));
        assert_eq!(rules.crawl_delay_ms, Some(500));
        assert_eq!(
            rules.sitemaps,
            vec![
                "https://docs.zenko.dev/sitemap.xml".to_string(),
                "https://docs.zenko.dev/sitemap-api.xml.gz".to_string(),
            ]
        );
    }

    #[test]
    fn sitemap_parser_handles_urlset_sitemap_index_and_gzip() {
        let index_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <sitemapindex xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
          <sitemap><loc>https://docs.zenko.dev/sitemap-docs.xml</loc></sitemap>
          <sitemap><loc>https://docs.zenko.dev/sitemap-blog.xml</loc></sitemap>
        </sitemapindex>"#;
        let parsed_idx = parse_sitemap_xml(index_xml);
        assert_eq!(parsed_idx.child_sitemaps.len(), 2);
        assert!(parsed_idx.urls.is_empty());

        let urlset_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
        <urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
          <url><loc>https://docs.zenko.dev/docs/getting-started</loc></url>
          <url><loc><![CDATA[https://docs.zenko.dev/docs/api?v=2&fmt=json]]></loc></url>
        </urlset>"#;
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(urlset_xml.as_bytes()).expect("gz");
        let gz_bytes = gz.finish().expect("finish");
        let decoded = decode_sitemap_bytes(&gz_bytes);
        let parsed_urls = parse_sitemap_xml(&decoded);
        assert_eq!(
            parsed_urls.urls,
            vec![
                "https://docs.zenko.dev/docs/getting-started".to_string(),
                "https://docs.zenko.dev/docs/api?v=2&fmt=json".to_string(),
            ]
        );
    }
}
