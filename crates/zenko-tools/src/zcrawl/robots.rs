//! Zero-regex RFC 9309 `robots.txt` parser & SQLite-cached fetcher for polite `zcrawl` runs.

use crate::web::verify_url_safe;
use reqwest::Client;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use zenko_core::{DEFAULT_WEB_FETCH_USER_AGENT, ZCRAWL_MAX_ROBOTS_BYTES};
use zenko_memory::SqliteStore;

#[derive(Debug, Clone, Default)]
pub struct RobotsRules {
    rules: Vec<RobotsRule>,
    pub crawl_delay_ms: Option<u64>,
}

#[derive(Debug, Clone)]
struct RobotsRule {
    allow: bool,
    pattern: String,
}

impl RobotsRules {
    /// Parses `robots.txt` selecting the most specific matching group (`zenko` > `*`).
    pub fn parse(raw: &str) -> Self {
        let mut specific = Self::default();
        let mut wildcard = Self::default();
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
                    if ua == "*" {
                        in_wildcard = true;
                    } else if ua.contains("zenko") {
                        in_specific = true;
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
                _ => {}
            }
        }

        match specific.rules.is_empty() && specific.crawl_delay_ms.is_none() {
            true => wildcard,
            false => specific,
        }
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
        if pi < p_bytes.len() && p_bytes[pi] == b'*' {
            star_pi = Some(pi);
            pi += 1;
            star_ti = ti;
        } else if pi < p_bytes.len() && p_bytes[pi] == t_bytes[ti] {
            pi += 1;
            ti += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else if !anchored_end && pi == p_bytes.len() {
            return true;
        } else {
            return false;
        }
    }
    while pi < p_bytes.len() && p_bytes[pi] == b'*' {
        pi += 1;
    }
    pi == p_bytes.len() && (!anchored_end || ti == t_bytes.len())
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
        true => match resp.bytes().await {
            Ok(b) => {
                let cap = b.len().min(ZCRAWL_MAX_ROBOTS_BYTES);
                String::from_utf8_lossy(&b[..cap]).into_owned()
            }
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

    #[test]
    fn robots_parser_handles_longest_match_wildcards_and_crawl_delay() {
        let raw = r#"
        User-agent: *
        Disallow: /private/
        Disallow: /docs/*.pdf$
        Allow: /private/public-guide
        Crawl-delay: 0.5
        "#;
        let rules = RobotsRules::parse(raw);
        assert!(!rules.is_allowed("/private/secret"));
        assert!(rules.is_allowed("/private/public-guide"));
        assert!(!rules.is_allowed("/docs/spec.pdf"));
        assert!(rules.is_allowed("/docs/spec.html"));
        assert_eq!(rules.crawl_delay_ms, Some(500));
    }
}
