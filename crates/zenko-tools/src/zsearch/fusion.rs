//! Deterministic URL canonicalization, domain fencing, and Weighted Reciprocal Rank Fusion
//! (RRF) with multi-engine consensus boosting (zero regex, zero hardcoding).

use crate::web::parse_http_url;
use std::collections::HashMap;
use zenko_core::{
    WebSearchResultItem, ZSEARCH_CONSENSUS_BONUS, ZSEARCH_DECOY_GUARD_STOPWORDS,
    ZSEARCH_DEFAULT_SNIPPET_CHARS, ZSEARCH_RRF_K, ZSEARCH_TRACKING_QUERY_PARAMS,
    sanitize_untrusted_markup, scrub_secrets,
};

/// One engine's ranked result batch feeding into Weighted RRF.
#[derive(Debug, Clone)]
pub struct EngineBatch {
    pub engine_id: &'static str,
    pub weight: f32,
    pub items: Vec<WebSearchResultItem>,
}

/// Deterministic zero-regex URL canonicalizer for cross-engine deduplication and cache keys.
/// Strips fragments, tracking query parameters (`utm_*`, `fbclid`, `gclid`, etc.), `www.`,
/// and trailing path slashes while preserving meaningful query parameters sorted canonically.
pub fn canonicalize_search_url(raw: &str) -> String {
    let trimmed = raw.trim();
    let without_frag = trimmed.split('#').next().unwrap_or(trimmed);
    let Ok(parsed) = parse_http_url(without_frag) else {
        return without_frag.trim_end_matches('/').to_ascii_lowercase();
    };
    let host = parsed
        .host
        .trim_start_matches("www.")
        .trim_end_matches('.')
        .to_ascii_lowercase();

    let (path_raw, query_raw) = without_frag
        .split_once("://")
        .and_then(|(_, rest)| rest.split_once('/'))
        .map(|(_, pq)| match pq.split_once('?') {
            Some((p, q)) => (p, Some(q)),
            None => (pq, None),
        })
        .unwrap_or(("", None));

    let clean_path = path_raw.trim_end_matches('/');
    let mut kept_params: Vec<&str> = query_raw
        .map(|q| {
            q.split('&')
                .filter(|pair| !pair.is_empty())
                .filter(|pair| {
                    let key = pair.split('=').next().unwrap_or("").to_ascii_lowercase();
                    !ZSEARCH_TRACKING_QUERY_PARAMS
                        .iter()
                        .any(|drop_k| *drop_k == key)
                })
                .collect()
        })
        .unwrap_or_default();
    kept_params.sort_unstable();

    let mut out = format!("{}://{host}", parsed.scheme);
    if !clean_path.is_empty() {
        out.push('/');
        out.push_str(clean_path);
    }
    if !kept_params.is_empty() {
        out.push('?');
        out.push_str(&kept_params.join("&"));
    }
    out
}

pub fn url_host_matches_domain(url: &str, domain: &str) -> bool {
    let Ok(parsed) = parse_http_url(url) else {
        return false;
    };
    let host = parsed
        .host
        .trim_start_matches("www.")
        .trim_end_matches('.')
        .to_ascii_lowercase();
    host == domain || host.ends_with(&format!(".{domain}"))
}

pub fn strip_tracking_from_display_url(raw: &str) -> String {
    let trimmed = raw.trim();
    let Some((base, query_and_frag)) = trimmed.split_once('?') else {
        return trimmed.to_string();
    };
    let (query, frag) = match query_and_frag.split_once('#') {
        Some((q, f)) => (q, Some(f)),
        None => (query_and_frag, None),
    };
    let kept: Vec<&str> = query
        .split('&')
        .filter(|pair| !pair.is_empty())
        .filter(|pair| {
            let key = pair.split('=').next().unwrap_or("").to_ascii_lowercase();
            !ZSEARCH_TRACKING_QUERY_PARAMS
                .iter()
                .any(|drop_k| *drop_k == key)
        })
        .collect();
    let mut out = base.to_string();
    if !kept.is_empty() {
        out.push('?');
        out.push_str(&kept.join("&"));
    }
    if let Some(f) = frag
        && !f.is_empty()
    {
        out.push('#');
        out.push_str(f);
    }
    out
}

struct FusedEntry {
    item: WebSearchResultItem,
    rrf_score: f32,
    engine_count: usize,
}

/// Extracts meaningful lowercase topic tokens used by the `GeneralWeb` anti-bot decoy filter.
fn extract_decoy_guard_terms(query: &str) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for raw in query.split(|c: char| !c.is_ascii_alphanumeric()) {
        let lower = raw.to_ascii_lowercase();
        if lower.len() >= 3 && seen.insert(lower.clone()) {
            all.push(lower);
        }
    }
    let meaningful: Vec<String> = all
        .iter()
        .filter(|t| !ZSEARCH_DECOY_GUARD_STOPWORDS.contains(&t.as_str()))
        .cloned()
        .collect();
    match meaningful.is_empty() {
        true => all,
        false => meaningful,
    }
}

/// Rejects zero-overlap anti-bot decoy results (e.g. trending `WhatsApp` / `Instagram` / `Snapchat`
/// pages injected by web search engines) while keeping any result mentioning at least one
/// meaningful topic token in its title, URL, or snippet.
fn is_general_web_decoy(engine_id: &str, guard_terms: &[String], item: &WebSearchResultItem) -> bool {
    if !matches!(engine_id, "bing_web" | "duckduckgo") || guard_terms.is_empty() {
        return false;
    }
    let hay = format!(
        "{} {} {}",
        item.title.to_ascii_lowercase(),
        item.url.to_ascii_lowercase(),
        item.snippet.to_ascii_lowercase()
    );
    !guard_terms.iter().any(|tok| hay.contains(tok.as_str()))
}

/// Fuses multiple parallel search engine result lists using Weighted Reciprocal Rank Fusion
/// (`score += weight / (ZSEARCH_RRF_K + rank + 1)`), drops zero-overlap `GeneralWeb` anti-bot
/// decoys, adds a deterministic multi-engine consensus bonus when independent engines agree on
/// a URL, enforces domain allow/deny fencing, sanitizes untrusted markup, and scrubs Vault secrets.
pub fn fuse_ranked_results(
    query: &str,
    batches: Vec<EngineBatch>,
    allowed_domains: &[String],
    blocked_domains: &[String],
    limit: usize,
    secrets: &[String],
) -> Vec<WebSearchResultItem> {
    let mut merged: HashMap<String, FusedEntry> = HashMap::new();
    let guard_terms = extract_decoy_guard_terms(query);

    for batch in batches {
        let mut seen_in_engine: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut effective_rank = 0usize;

        for raw_item in batch.items {
            if is_general_web_decoy(batch.engine_id, &guard_terms, &raw_item) {
                continue;
            }
            if !allowed_domains.is_empty()
                && !allowed_domains
                    .iter()
                    .any(|d| url_host_matches_domain(&raw_item.url, d))
            {
                continue;
            }
            if blocked_domains
                .iter()
                .any(|d| url_host_matches_domain(&raw_item.url, d))
            {
                continue;
            }
            let canon = canonicalize_search_url(&raw_item.url);
            if canon.is_empty() || !seen_in_engine.insert(canon.clone()) {
                continue;
            }
            let contrib = batch.weight / (ZSEARCH_RRF_K + (effective_rank as f32) + 1.0);
            effective_rank += 1;

            let clean_url = strip_tracking_from_display_url(&raw_item.url);
            let safe_title = scrub_secrets(&sanitize_untrusted_markup(raw_item.title.trim()), secrets);
            let safe_snippet = truncate_chars(
                &scrub_secrets(&sanitize_untrusted_markup(raw_item.snippet.trim()), secrets),
                ZSEARCH_DEFAULT_SNIPPET_CHARS,
            );
            let safe_pub = raw_item
                .published
                .map(|p| scrub_secrets(&sanitize_untrusted_markup(p.trim()), secrets))
                .filter(|p| !p.is_empty());

            match merged.get_mut(&canon) {
                Some(existing) => {
                    existing.rrf_score += contrib;
                    if !existing.item.engines.iter().any(|e| e == batch.engine_id) {
                        existing.item.engines.push(batch.engine_id.to_string());
                        existing.engine_count += 1;
                    }
                    if safe_title.len() > existing.item.title.len() {
                        existing.item.title = safe_title;
                    }
                    if safe_snippet.len() > existing.item.snippet.len() {
                        existing.item.snippet = safe_snippet;
                    }
                    if existing.item.published.is_none() {
                        existing.item.published = safe_pub;
                    }
                }
                None => {
                    let engines = vec![batch.engine_id.to_string()];
                    merged.insert(
                        canon,
                        FusedEntry {
                            item: WebSearchResultItem {
                                title: safe_title,
                                url: clean_url,
                                snippet: safe_snippet,
                                source: Some(batch.engine_id.to_string()),
                                score: contrib,
                                engines,
                                published: safe_pub,
                                excerpt: None,
                            },
                            rrf_score: contrib,
                            engine_count: 1,
                        },
                    );
                }
            }
        }
    }

    let mut ranked: Vec<WebSearchResultItem> = merged
        .into_values()
        .map(|mut entry| {
            let consensus =
                ZSEARCH_CONSENSUS_BONUS * (entry.engine_count.saturating_sub(1) as f32);
            entry.item.score = entry.rrf_score + consensus;
            entry.item
        })
        .collect();

    ranked.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.engines.len().cmp(&a.engines.len()))
            .then_with(|| a.url.cmp(&b.url))
    });
    ranked.truncate(limit);
    ranked
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}
