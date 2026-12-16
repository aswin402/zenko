//! Deterministic URL canonicalization, domain fencing, and Weighted Reciprocal Rank Fusion
//! (RRF) with multi-engine consensus boosting (zero regex, zero hardcoding).

use crate::web::parse_http_url;
use std::collections::HashMap;
use zenko_core::{
    WebSearchResultItem, ZSEARCH_ADULT_DECOY_DOMAINS, ZSEARCH_ADULT_DECOY_TITLE_MARKERS,
    ZSEARCH_ADULT_QUERY_TERMS, ZSEARCH_CONSENSUS_BONUS, ZSEARCH_DECOY_GUARD_STOPWORDS,
    ZSEARCH_DEFAULT_SNIPPET_CHARS, ZSEARCH_POISONED_BATCH_DECOY_DEN,
    ZSEARCH_POISONED_BATCH_DECOY_NUM, ZSEARCH_POISONED_BATCH_MIN_ITEMS,
    ZSEARCH_PRIMARY_AUTHORITY_HOST_PREFIXES, ZSEARCH_PRIMARY_AUTHORITY_TLD_SUFFIXES,
    ZSEARCH_PRIMARY_DOCS_DOMAINS, ZSEARCH_PRIMARY_DOCS_MULTIPLIER,
    ZSEARCH_PRIMARY_LOW_STAR_GITHUB_PENALTY, ZSEARCH_PRIMARY_LOW_STAR_THRESHOLD,
    ZSEARCH_PRIMARY_REPO_MULTIPLIER, ZSEARCH_PRIMARY_REPO_REGISTRY_DOMAINS, ZSEARCH_RRF_K,
    ZSEARCH_SECONDARY_BLOG_FARM_DOMAINS, ZSEARCH_SECONDARY_BLOG_FARM_MULTIPLIER,
    ZSEARCH_TRACKING_QUERY_PARAMS, ZSEARCH_URL_BOILERPLATE_TOKENS, sanitize_untrusted_markup,
    scrub_secrets,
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
    for word in query.split_whitespace() {
        let lower_word = word.to_ascii_lowercase();
        let stripped = lower_word
            .strip_prefix("https://")
            .or_else(|| lower_word.strip_prefix("http://"))
            .unwrap_or(lower_word.as_str());
        for raw in stripped.split(|c: char| !c.is_ascii_alphanumeric()) {
            if raw.len() >= 3 && seen.insert(raw.to_string()) {
                all.push(raw.to_string());
            }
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

/// Extracts exact lowercase alphanumeric word tokens for word-boundary matching (zero regex).
fn extract_word_tokens(text: &str) -> std::collections::HashSet<String> {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| w.len() >= 2)
        .map(|w| w.to_ascii_lowercase())
        .collect()
}

fn is_ascii_query(query: &str) -> bool {
    let total = query.chars().filter(|c| !c.is_whitespace()).count();
    if total == 0 {
        return true;
    }
    let ascii = query
        .chars()
        .filter(|c| !c.is_whitespace() && c.is_ascii())
        .count();
    ascii * 10 >= total * 9
}

fn is_predominantly_non_ascii(title: &str) -> bool {
    let total = title.chars().filter(|c| !c.is_whitespace()).count();
    if total < 4 {
        return false;
    }
    let non_ascii = title
        .chars()
        .filter(|c| !c.is_whitespace() && !c.is_ascii())
        .count();
    non_ascii * 10 >= total * 4
}

/// Extracts explicit domain stems (e.g. `industmt.com` or `https://industmt.com/blog` -> `industmt`)
/// so general-web anti-bot decoys cannot match merely on `.com` or generic filler terms.
fn extract_query_domain_stems(query: &str) -> Vec<String> {
    let mut stems = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for raw in query.split_whitespace() {
        let trimmed = raw.trim_matches(|c: char| {
            matches!(c, '"' | '\'' | '(' | ')' | '[' | ']' | ',' | ';' | '`' | '<' | '>')
        });
        let no_prefix = trimmed
            .strip_prefix("site:")
            .or_else(|| trimmed.strip_prefix("SITE:"))
            .unwrap_or(trimmed);
        let no_scheme = no_prefix
            .split_once("://")
            .map(|(_, rest)| rest)
            .unwrap_or(no_prefix);
        let host_part = no_scheme
            .split(['/', '?', '#', ':'])
            .next()
            .unwrap_or("")
            .trim_end_matches('.');
        let lower_host = host_part.to_ascii_lowercase();
        let parts: Vec<&str> = lower_host.split('.').filter(|s| !s.is_empty()).collect();
        if parts.len() < 2 {
            continue;
        }
        let Some(&tld) = parts.last() else {
            continue;
        };
        if !ZSEARCH_URL_BOILERPLATE_TOKENS.contains(&tld) {
            continue;
        }
        let candidate = parts[parts.len() - 2];
        let stem = match ZSEARCH_URL_BOILERPLATE_TOKENS.contains(&candidate) && parts.len() >= 3 {
            true => parts[parts.len() - 3],
            false => candidate,
        };
        if stem.len() >= 3
            && stem.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !ZSEARCH_URL_BOILERPLATE_TOKENS.contains(&stem)
            && !ZSEARCH_DECOY_GUARD_STOPWORDS.contains(&stem)
            && seen.insert(stem.to_string())
        {
            stems.push(stem.to_string());
        }
    }
    stems
}

fn query_has_adult_intent(query: &str) -> bool {
    extract_word_tokens(query)
        .iter()
        .any(|tok| ZSEARCH_ADULT_QUERY_TERMS.contains(&tok.as_str()))
}

fn is_adult_decoy_item(item: &WebSearchResultItem) -> bool {
    if let Some(host) = extract_normalized_host(&item.url)
        && ZSEARCH_ADULT_DECOY_DOMAINS
            .iter()
            .any(|d| host == *d || host.ends_with(&format!(".{d}")))
    {
        return true;
    }
    let title_lo = item.title.to_ascii_lowercase();
    ZSEARCH_ADULT_DECOY_TITLE_MARKERS
        .iter()
        .any(|m| title_lo.contains(m))
}

fn build_item_hay_tokens(item: &WebSearchResultItem) -> std::collections::HashSet<String> {
    let mut hay_tokens = extract_word_tokens(&item.title);
    hay_tokens.extend(
        extract_word_tokens(&item.url)
            .into_iter()
            .filter(|t| !ZSEARCH_URL_BOILERPLATE_TOKENS.contains(&t.as_str())),
    );
    hay_tokens.extend(extract_word_tokens(&item.snippet));
    hay_tokens
}

fn token_matches_hay(hay_tokens: &std::collections::HashSet<String>, tok: &str) -> bool {
    hay_tokens.contains(tok)
        || (tok.len() >= 5
            && hay_tokens
                .iter()
                .any(|ht| ht.starts_with(tok) && ht.len() <= tok.len() + 3))
}

fn domain_stem_matches_item(
    item: &WebSearchResultItem,
    hay_tokens: &std::collections::HashSet<String>,
    stem: &str,
) -> bool {
    if !stem.contains('-') {
        return token_matches_hay(hay_tokens, stem);
    }
    if extract_normalized_host(&item.url).is_some_and(|h| h.contains(stem)) {
        return true;
    }
    let parts: Vec<&str> = stem.split('-').filter(|p| p.len() >= 2).collect();
    !parts.is_empty() && parts.iter().all(|part| token_matches_hay(hay_tokens, part))
}

fn count_matched_guard_terms_with_hay(
    guard_terms: &[String],
    hay_tokens: &std::collections::HashSet<String>,
) -> usize {
    if guard_terms.is_empty() {
        return 0;
    }
    guard_terms
        .iter()
        .filter(|tok| token_matches_hay(hay_tokens, tok.as_str()))
        .count()
}

/// Rejects zero-overlap anti-bot decoy & fuzzy-mismatched results (e.g. Zhihu/WhatsApp/adult spam on
/// `bing_web` where `"net"` or `".com"` matched boilerplate, or `yahoo_finance` fuzzy mismatches
/// like `"Warrior Met Coal"` for `"Warren Buffett"`) using exact word-boundary token matching.
#[allow(clippy::too_many_arguments)]
fn is_off_topic_decoy(
    engine_id: &str,
    query_is_ascii: bool,
    query_is_adult: bool,
    safesearch_enabled: bool,
    guard_terms: &[String],
    domain_stems: &[String],
    item: &WebSearchResultItem,
    hay_tokens: &std::collections::HashSet<String>,
    matched_terms: usize,
) -> bool {
    if guard_terms.is_empty() && domain_stems.is_empty() {
        return false;
    }
    match engine_id {
        "bing_web" | "duckduckgo" => {
            if safesearch_enabled && !query_is_adult && is_adult_decoy_item(item) {
                return true;
            }
            if matched_terms == 0 {
                return true;
            }
            if !domain_stems.is_empty()
                && !domain_stems
                    .iter()
                    .any(|stem| domain_stem_matches_item(item, hay_tokens, stem.as_str()))
            {
                return true;
            }
            if query_is_ascii && is_predominantly_non_ascii(&item.title) && matched_terms < 2 {
                return true;
            }
            false
        }
        "yahoo_finance" => matched_terms == 0,
        _ => false,
    }
}

/// Smooth deterministic lexical overlap multiplier so single-word coincidences (e.g.
/// `Greg - Wikipedia` or `Maya Angelou` matching 1 of 7 terms) never outrank multi-term matches.
fn lexical_relevance_multiplier(guard_terms: &[String], matched_terms: usize) -> f32 {
    if guard_terms.len() < 3 {
        return 1.0;
    }
    let denom = guard_terms.len().min(6) as f32;
    let ratio = (matched_terms as f32 / denom).min(1.0);
    let base = 0.40 + 0.60 * ratio;
    if matched_terms <= 1 && guard_terms.len() >= 4 {
        base * 0.45
    } else {
        base
    }
}

/// Extracts the normalized registrable host (`www.` stripped, lowercase) for diversity & authority checks.
pub fn extract_normalized_host(url: &str) -> Option<String> {
    let parsed = parse_http_url(url).ok()?;
    let host = parsed
        .host
        .trim_start_matches("www.")
        .trim_end_matches('.')
        .to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

/// Counts distinct domains across a fused search result list for honest evidence diversity telemetry.
pub fn count_unique_domains(items: &[WebSearchResultItem]) -> usize {
    let mut hosts = std::collections::HashSet::new();
    for item in items {
        if let Some(h) = extract_normalized_host(&item.url) {
            hosts.insert(h);
        }
    }
    hosts.len()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AuthorityClass {
    OfficialDocs,
    CodeRegistry,
    BlogFarm,
    Neutral,
}

fn host_matches_domain_table(host: &str, domains: &[&str]) -> bool {
    domains
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

fn classify_authority_host(host: &str) -> AuthorityClass {
    let is_docs = host_matches_domain_table(host, ZSEARCH_PRIMARY_DOCS_DOMAINS)
        || ZSEARCH_PRIMARY_AUTHORITY_HOST_PREFIXES
            .iter()
            .any(|p| host.starts_with(p))
        || ZSEARCH_PRIMARY_AUTHORITY_TLD_SUFFIXES
            .iter()
            .any(|tld| host.ends_with(tld));
    match is_docs {
        true => AuthorityClass::OfficialDocs,
        false => match host_matches_domain_table(host, ZSEARCH_PRIMARY_REPO_REGISTRY_DOMAINS) {
            true => AuthorityClass::CodeRegistry,
            false => match host_matches_domain_table(host, ZSEARCH_SECONDARY_BLOG_FARM_DOMAINS) {
                true => AuthorityClass::BlogFarm,
                false => AuthorityClass::Neutral,
            },
        },
    }
}

/// Deterministic zero-regex parser for leading GitHub star badges (`★42 ...`).
fn parse_leading_star_count(snippet: &str) -> Option<u64> {
    let rest = snippet.trim_start().strip_prefix('★')?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok()
}

/// Authority multiplier for `source_tier = "primary"` (Matt Pocock primary-sources-only pattern):
/// ranks official documentation/specs (`1.75x`) clearly above code registries (`1.25x`),
/// penalizes ultra-low-star hobby repos (`★0..4`) below official docs, and demotes blog farms (`0.40x`).
fn primary_source_multiplier(url: &str, snippet: &str, primary_only: bool) -> f32 {
    if !primary_only {
        return 1.0;
    }
    let Some(host) = extract_normalized_host(url) else {
        return 1.0;
    };
    match classify_authority_host(&host) {
        AuthorityClass::OfficialDocs => ZSEARCH_PRIMARY_DOCS_MULTIPLIER,
        AuthorityClass::CodeRegistry => match parse_leading_star_count(snippet) {
            Some(stars) if stars < ZSEARCH_PRIMARY_LOW_STAR_THRESHOLD => {
                ZSEARCH_PRIMARY_LOW_STAR_GITHUB_PENALTY
            }
            _ => ZSEARCH_PRIMARY_REPO_MULTIPLIER,
        },
        AuthorityClass::BlogFarm => ZSEARCH_SECONDARY_BLOG_FARM_MULTIPLIER,
        AuthorityClass::Neutral => 1.0,
    }
}

/// Fuses multiple parallel search engine result lists using Weighted Reciprocal Rank Fusion
/// (`score += weight / (ZSEARCH_RRF_K + rank + 1)`), drops zero-overlap `GeneralWeb`/`yahoo_finance`
/// decoys using word-boundary token matching, scales RRF by lexical relevance, adds a deterministic
/// multi-engine consensus bonus when independent engines agree on a URL, enforces domain allow/deny
/// fencing, sanitizes untrusted markup, and scrubs Vault secrets.
pub fn fuse_ranked_results(
    query: &str,
    batches: Vec<EngineBatch>,
    allowed_domains: &[String],
    blocked_domains: &[String],
    limit: usize,
    secrets: &[String],
) -> Vec<WebSearchResultItem> {
    fuse_ranked_results_with_tier(
        query,
        batches,
        allowed_domains,
        blocked_domains,
        limit,
        secrets,
        false,
    )
}

pub fn fuse_ranked_results_with_tier(
    query: &str,
    batches: Vec<EngineBatch>,
    allowed_domains: &[String],
    blocked_domains: &[String],
    limit: usize,
    secrets: &[String],
    primary_only: bool,
) -> Vec<WebSearchResultItem> {
    fuse_ranked_results_with_safesearch(
        query,
        batches,
        allowed_domains,
        blocked_domains,
        limit,
        secrets,
        primary_only,
        true,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn fuse_ranked_results_with_safesearch(
    query: &str,
    batches: Vec<EngineBatch>,
    allowed_domains: &[String],
    blocked_domains: &[String],
    limit: usize,
    secrets: &[String],
    primary_only: bool,
    safesearch_enabled: bool,
) -> Vec<WebSearchResultItem> {
    let mut merged: HashMap<String, FusedEntry> = HashMap::new();
    let guard_terms = extract_decoy_guard_terms(query);
    let domain_stems = extract_query_domain_stems(query);
    let query_is_ascii = is_ascii_query(query);
    let query_is_adult = query_has_adult_intent(query);

    for batch in batches {
        let mut seen_in_engine: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut effective_rank = 0usize;

        let batch_total = batch.items.len();
        let mut accepted: Vec<(WebSearchResultItem, usize)> = Vec::with_capacity(batch_total);
        let mut decoy_count = 0usize;
        for raw_item in batch.items {
            let hay_tokens = build_item_hay_tokens(&raw_item);
            let matched_terms = count_matched_guard_terms_with_hay(&guard_terms, &hay_tokens);
            if is_off_topic_decoy(
                batch.engine_id,
                query_is_ascii,
                query_is_adult,
                safesearch_enabled,
                &guard_terms,
                &domain_stems,
                &raw_item,
                &hay_tokens,
                matched_terms,
            ) {
                decoy_count += 1;
                continue;
            }
            accepted.push((raw_item, matched_terms));
        }

        // Poisoned SERP trap guard: if >= 80% of a Bing/DDG batch (>= 3 items) are decoys,
        // discard the entire poisoned SERP batch instead of letting one lucky coincidence leak.
        if matches!(batch.engine_id, "bing_web" | "duckduckgo")
            && batch_total >= ZSEARCH_POISONED_BATCH_MIN_ITEMS
            && decoy_count.saturating_mul(ZSEARCH_POISONED_BATCH_DECOY_DEN)
                >= batch_total.saturating_mul(ZSEARCH_POISONED_BATCH_DECOY_NUM)
        {
            continue;
        }

        for (raw_item, matched_terms) in accepted {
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
            let lex_mult = lexical_relevance_multiplier(&guard_terms, matched_terms);
            let auth_mult =
                primary_source_multiplier(&raw_item.url, &raw_item.snippet, primary_only);
            let contrib = (batch.weight * lex_mult * auth_mult)
                / (ZSEARCH_RRF_K + (effective_rank as f32) + 1.0);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_boundary_decoy_guard_rejects_internet_substring_and_yahoo_fuzzy_mismatch() {
        let batches = vec![
            EngineBatch {
                engine_id: "bing_web",
                weight: 1.15,
                items: vec![
                    WebSearchResultItem::basic(
                        "Internet Download Manager 正版更新版本是否永久免费? - 知乎",
                        "https://www.zhihu.com/question/19928574/answers/updated",
                        "",
                        Some("bing_web".into()),
                    ),
                    WebSearchResultItem::basic(
                        "Warren Buffett Net Worth & Berkshire Hathaway Succession",
                        "https://example.com/warren-buffett-net-worth",
                        "Warren Buffett Berkshire Hathaway CEO successor details",
                        Some("bing_web".into()),
                    ),
                ],
            },
            EngineBatch {
                engine_id: "yahoo_finance",
                weight: 1.25,
                items: vec![WebSearchResultItem::basic(
                    "Warrior Met Coal, Inc. (HCC)",
                    "https://finance.yahoo.com/quote/HCC/",
                    "Price: USD 84.16 NYSE Coking Coal",
                    Some("yahoo_finance".into()),
                )],
            },
        ];
        let fused = fuse_ranked_results(
            "Warren Buffett Berkshire Hathaway CEO successor net worth 2026",
            batches,
            &[],
            &[],
            8,
            &[],
        );
        assert_eq!(fused.len(), 1);
        assert!(fused[0].url.contains("warren-buffett"));
    }

    #[test]
    fn lexical_relevance_demotes_single_word_greg_wikipedia_below_multi_term_match() {
        let batches = vec![
            EngineBatch {
                engine_id: "bing_web",
                weight: 1.15,
                items: vec![WebSearchResultItem::basic(
                    "Greg - Wikipedia",
                    "https://en.wikipedia.org/wiki/Greg",
                    "Greg is a masculine given name",
                    Some("bing_web".into()),
                )],
            },
            EngineBatch {
                engine_id: "bing_news",
                weight: 1.0,
                items: vec![WebSearchResultItem::basic(
                    "Greg Abel takes over as Berkshire Hathaway CEO in Buffett succession",
                    "https://reuters.com/business/greg-abel-berkshire-hathaway-ceo",
                    "Greg Abel succeeded Warren Buffett at Berkshire Hathaway in January 2026",
                    Some("bing_news".into()),
                )],
            },
        ];
        let fused = fuse_ranked_results(
            "Greg Abel Berkshire Hathaway CEO took over January 2026 Buffett succession",
            batches,
            &[],
            &[],
            8,
            &[],
        );
        assert_eq!(fused.len(), 2);
        assert!(fused[0].url.contains("greg-abel-berkshire"));
    }

    #[test]
    fn primary_source_tier_boosts_official_docs_above_blog_farms() {
        let batches = vec![EngineBatch {
            engine_id: "bing_web",
            weight: 1.0,
            items: vec![
                WebSearchResultItem::basic(
                    "Tokio Rust Async Guide Tutorial",
                    "https://medium.com/some-blog/tokio-rust-async-guide",
                    "Tokio Rust async guide tutorial",
                    Some("bing_web".into()),
                ),
                WebSearchResultItem::basic(
                    "Tokio Rust Async Guide Documentation",
                    "https://docs.rs/tokio/latest/tokio/",
                    "Tokio Rust async guide documentation",
                    Some("bing_web".into()),
                ),
            ],
        }];
        let fused = fuse_ranked_results_with_tier(
            "Tokio Rust async guide",
            batches,
            &[],
            &[],
            5,
            &[],
            true,
        );
        assert_eq!(fused.len(), 2);
        assert!(fused[0].url.contains("docs.rs/tokio"));
        assert_eq!(count_unique_domains(&fused), 2);
    }

    #[test]
    fn primary_source_tier_ranks_official_docs_above_zero_star_github_repos() {
        let batches = vec![
            EngineBatch {
                engine_id: "github",
                weight: 1.18,
                items: vec![WebSearchResultItem::basic(
                    "user/weighted-mpsc",
                    "https://github.com/user/weighted-mpsc",
                    "★0 · Rust — Tokio mpsc channel",
                    Some("github".into()),
                )],
            },
            EngineBatch {
                engine_id: "duckduckgo",
                weight: 1.0,
                items: vec![WebSearchResultItem::basic(
                    "tokio::sync::mpsc - Rust - Docs.rs",
                    "https://docs.rs/tokio/latest/tokio/sync/mpsc/",
                    "Bounded Tokio mpsc channel in Rust",
                    Some("duckduckgo".into()),
                )],
            },
        ];
        let fused = fuse_ranked_results_with_tier(
            "tokio mpsc channel rust",
            batches,
            &[],
            &[],
            5,
            &[],
            true,
        );
        assert_eq!(fused.len(), 2);
        assert!(fused[0].url.contains("docs.rs/tokio/latest/tokio/sync/mpsc"));
    }

    #[test]
    fn decoy_guard_blocks_dot_com_adult_and_support_spam_for_domain_queries() {
        // Reproduces session 01M9ZNB9GGTDWEYAEYMKKPR2H9: Bing anti-bot decoy returned `.com`
        // adult links for `industmt.com` and `support.google.com` porn threads for
        // `industmt.com SEO analysis` — TLD `.com` must NEVER pass the decoy guard!
        let adult_batch = vec![EngineBatch {
            engine_id: "bing_web",
            weight: 1.0,
            items: vec![
                WebSearchResultItem::basic(
                    "Free Porn Videos - HD & VR Sex Videos - PORN.COM Porn Tube",
                    "https://www.porn.com/",
                    "Free porn videos",
                    Some("bing_web".into()),
                ),
                WebSearchResultItem::basic(
                    "Pornhub - Free HD Porn Videos",
                    "https://en-pornhub.com/",
                    "Online sex movies",
                    Some("bing_web".into()),
                ),
                WebSearchResultItem::basic(
                    "Tube8: Free Porn Videos",
                    "https://www.tube8.com/",
                    "HD porno tube",
                    Some("bing_web".into()),
                ),
            ],
        }];
        let res1 = fuse_ranked_results("industmt.com", adult_batch, &[], &[], 8, &[]);
        assert!(
            res1.is_empty(),
            "adult .com decoys must be completely rejected for domain query, got: {res1:?}"
        );

        let support_batch = vec![EngineBatch {
            engine_id: "bing_web",
            weight: 1.0,
            items: vec![
                WebSearchResultItem::basic(
                    "Thumbnails policy - YouTube Help",
                    "https://support.google.com/youtube/answer/9229980?hl=en",
                    "Analysis of thumbnail policy violations",
                    Some("bing_web".into()),
                ),
                WebSearchResultItem::basic(
                    "Why is google not allowing me to search for porn",
                    "https://support.google.com/websearch/thread/8784960",
                    "Google Search Community thread",
                    Some("bing_web".into()),
                ),
            ],
        }];
        let res2 = fuse_ranked_results("industmt.com SEO analysis", support_batch, &[], &[], 8, &[]);
        assert!(
            res2.is_empty(),
            "support.google.com decoys missing domain stem `industmt` must be rejected, got: {res2:?}"
        );

        let genuine_batch = vec![EngineBatch {
            engine_id: "bing_web",
            weight: 1.0,
            items: vec![WebSearchResultItem::basic(
                "Indus TMT — Best Steel Company in India",
                "https://industmt.com/",
                "Fe 550D TMT steel bars manufacturer",
                Some("bing_web".into()),
            )],
        }];
        let res3 = fuse_ranked_results("industmt.com", genuine_batch, &[], &[], 8, &[]);
        assert_eq!(res3.len(), 1);
        assert_eq!(res3[0].url, "https://industmt.com/");

        // Hyphenated domains (`rust-lang.org`) and multi-part TLDs (`bbc.co.uk`) must still pass.
        let hyphen_batch = vec![EngineBatch {
            engine_id: "bing_web",
            weight: 1.0,
            items: vec![WebSearchResultItem::basic(
                "Rust Programming Language",
                "https://www.rust-lang.org/",
                "A language empowering everyone to build reliable software.",
                Some("bing_web".into()),
            )],
        }];
        let res4 = fuse_ranked_results("rust-lang.org", hyphen_batch, &[], &[], 8, &[]);
        assert_eq!(res4.len(), 1);
        assert_eq!(res4[0].url, "https://www.rust-lang.org/");

        let cctld_batch = vec![EngineBatch {
            engine_id: "bing_web",
            weight: 1.0,
            items: vec![
                WebSearchResultItem::basic(
                    "BBC News Home",
                    "https://www.bbc.co.uk/news",
                    "Breaking news and analysis",
                    Some("bing_web".into()),
                ),
                WebSearchResultItem::basic(
                    "Random UK news portal",
                    "https://example.co.uk/news",
                    "Unrelated news summary",
                    Some("bing_web".into()),
                ),
            ],
        }];
        let res5 = fuse_ranked_results("bbc.co.uk news", cctld_batch, &[], &[], 8, &[]);
        assert_eq!(res5.len(), 1);
        assert_eq!(res5[0].url, "https://www.bbc.co.uk/news");
    }
}
